//! Blocks on the agent's screen to bands over blank cells.
//!
//! [`read`] says which rows of a grid are block rows and which are the fence
//! beside one: the order the scene holds and reveals by. [`place`] turns
//! each block the scene shows into [`Band`]s and blanks what a block's own
//! format prints, so no frame holds marker text.
//!
//! An agent writes every row, and a person reads them before they say yes to
//! a command. So nothing but that format is ever blanked: a whole token's 19
//! cells, whatever its numbers say; from `[tile:` and a card id's six digits,
//! the cells that still fit a token's shape, at most 19 and never a
//! character outside it, each cell read by the letter it is drawn with, so a
//! mark over one hides none; a row that is nothing but the fence beside a
//! block, Claude's dim word for that fence over a known card's block, a row
//! that is nothing but the beginning of a token, which can be no command,
//! and the beginning of the block's own next token where a harness drew a
//! line of its own over the rest. Nothing after a token ever is, a title
//! neither: an agent chooses its card's title. A row with any other text is
//! no block row: it draws no card, and all of it but the token stays. A box
//! a harness draws over the conversation past a gap, as `OpenCode`'s notice
//! after a copy, is no text of the row: the card stops at its border and the
//! box stays whole.

use std::time::Duration;

use std::collections::HashMap;

use super::MAX_COPIES;
use super::predict::GAP;
use super::scene::Scene;
use super::types::{Band, CardId, Cell, Colour, DIM, Frame, Grid, Text};
use crate::block::{self, Token};

/// The narrowest a card is drawn, in columns (`tiles_mcp`'s `CARD_COLS`).
const LEAST_COLS: u16 = 30;

/// Most card ids asked for in one frame; a screen of more is no conversation.
const MAX_IDS: usize = 256;

/// A card of this session, in the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    /// Its picture's id.
    pub id: CardId,
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

/// One run of consecutive block rows on a grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// The card id as typed, six hex digits.
    pub id: String,
    /// `None`: another session's, not in the cache, or of another height.
    pub card: Option<Card>,
    /// Its column.
    pub col: u16,
    /// Its first grid row.
    pub y: u16,
    /// How many grid rows.
    pub count: u16,
    /// The block row at `y`, from 0.
    pub first: u16,
    /// The block's rows.
    pub total: u16,
    /// The harness folded it.
    pub folded: bool,
}

impl Block {
    /// Whether the block's last row is on the grid.
    #[must_use]
    pub fn ends(&self) -> bool {
        self.first + self.count >= self.total
    }

    /// The grid row under its last one.
    fn end(&self) -> u16 {
        self.y + self.count
    }
}

/// Whether `b` is a leftover of the piece of the same block nearest over it
/// in `blocks`, on a grid of `rows` rows: it stands on the grid's last row,
/// begins inside the block, and that piece already shows its rows or later
/// ones, as a row of the old screen that a resize left at the foot. No card
/// is drawn on it.
pub(super) fn leftover(blocks: &[Block], rows: usize, b: &Block) -> bool {
    let over = blocks
        .iter()
        .filter(|o| o.id == b.id && o.y < b.y)
        .max_by_key(|o| o.y);
    usize::from(b.end()) == rows && b.first > 0 && over.is_some_and(|o| o.first + o.count > b.first)
}

/// What a grid row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row {
    /// Text, or nothing.
    Text,
    /// A row of the block at this place in [`Look::blocks`].
    Block(usize),
    /// The fence, or Claude's `tiles` label, beside that block.
    Fence(usize),
    /// A half-typed token or fence with no token under it yet.
    Typing,
}

/// The order of a grid's rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Look {
    /// One a grid row.
    pub rows: Vec<Row>,
    /// Top to bottom.
    pub blocks: Vec<Block>,
}

/// How a block is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Blank rows.
    Blank,
    /// Its card, at this entrance frame of these.
    Band {
        /// See [`super::Band::step`].
        step: u8,
        /// See [`super::Band::steps`].
        steps: u8,
    },
}

/// Reads the order of `grid`'s rows left of column `edge`, the
/// conversation's last; `card` finds a card by its id as typed.
pub fn read(grid: &Grid, edge: u16, card: &mut dyn FnMut(&str) -> Option<Card>) -> Look {
    Read::of(grid, edge, card).look()
}

impl Read {
    pub(super) fn look(&self) -> Look {
        let read = self;
        let mut rows = vec![Row::Text; read.rows.len()];
        for (y, n, _) in &read.fences {
            set(&mut rows, *y, Row::Fence(*n));
        }
        for y in &read.typing {
            set(&mut rows, *y, Row::Typing);
        }
        for (n, b) in read.blocks.iter().enumerate().rev() {
            for y in b.y..b.end() {
                set(&mut rows, y, Row::Block(n));
            }
        }
        Look {
            rows,
            blocks: read.blocks.clone(),
        }
    }
}

fn set(rows: &mut [Row], y: u16, row: Row) {
    if let Some(r) = rows.get_mut(usize::from(y)) {
        *r = row;
    }
}

/// `grid` as a frame: whole tokens always blank, each block as `show` says.
/// `held` is false and `next` is `None`.
pub fn place(
    grid: &Grid,
    edge: u16,
    card: &mut dyn FnMut(&str) -> Option<Card>,
    show: &mut dyn FnMut(&Block) -> Show,
) -> Frame {
    let read = Read::of(grid, edge, card);
    put(read.mended(grid).as_ref().unwrap_or(grid), &read, show)
}

fn put(grid: &Grid, read: &Read, show: &mut dyn FnMut(&Block) -> Show) -> Frame {
    let mut frame = text_of(grid);
    if !read.marked.contains(&true) {
        return frame;
    }
    let page = page_of(&frame.cells);
    let wipes: Vec<(u16, usize, usize, Colour)> = read
        .spans()
        .into_iter()
        .map(|(y, x, len)| (y, x, len, surround(&frame, y, x, len, page)))
        .collect();
    let mut bands: Vec<Band> = Vec::new();
    let drawn = |b: &&Block| !b.folded && !leftover(&read.blocks, usize::from(grid.rows), b);
    for b in read.blocks.iter().filter(drawn) {
        let Some(card) = b.card else { continue };
        let Show::Band { step, steps } = show(b) else {
            continue;
        };
        read.bands(
            b,
            card,
            (step, steps),
            &mut |y, x, w| surround(&frame, y, x, w, page),
            &mut bands,
        );
    }
    bands.sort_by_key(|b| (b.row, b.col));
    // The lowest of too many: the conversation's end is what is read.
    let over = bands.len().saturating_sub(MAX_COPIES);
    bands.drain(..over);
    for (y, x, len, bg) in wipes {
        wipe(&mut frame, y, x, len, bg);
    }
    for b in &bands {
        for y in b.row..b.row + b.rows {
            wipe(
                &mut frame,
                y,
                usize::from(b.col),
                usize::from(b.cols),
                b.surround,
            );
        }
    }
    frame.bands = bands;
    frame
}

/// The frame for `grid` at `now`: [`read`], [`Scene::arrange`], then
/// [`place`] of what it shows with [`Scene::show`]. The agent's own grid is
/// read once, and a grid made from it ahead only where its rows differ.
pub fn compose(
    grid: &Grid,
    scene: &mut Scene,
    edge: u16,
    card: &mut dyn FnMut(&str) -> Option<Card>,
    now: Duration,
) -> Frame {
    // A card whose tool returned stands where its block will (ADR-238).
    let ahead = scene.ahead(grid, edge, card, now);
    let shown = ahead.grid.as_ref().unwrap_or(grid);
    let Some(read) = ahead.read else {
        return composed(shown, &Read::of(shown, edge, card), scene, edge, card, now);
    };
    let frame = composed(shown, &read, scene, edge, card, now);
    // The next frame's grid is made in its cells, and reads again only the
    // rows that differ.
    scene.shown_ahead(ahead.grid, read);
    frame
}

/// [`compose`] of `grid`, what is shown, and its `read`.
fn composed(
    grid: &Grid,
    read: &Read,
    scene: &mut Scene,
    edge: u16,
    card: &mut dyn FnMut(&str) -> Option<Card>,
    now: Duration,
) -> Frame {
    // A cut row stands on its own once the scene holds the block's rows.
    let mended = read.mended(grid);
    let grid = mended.as_ref().unwrap_or(grid);
    let shown = scene.arrange(grid, &read.look(), edge, now);
    let show = &mut |block: &Block| scene.show(block, now);
    let mut frame = match &shown.grid {
        Some(held) => place(held, edge, card, show),
        None => put(grid, read, show),
    };
    frame.held = shown.held;
    frame.next = shown.next;
    frame
}

/// What a grid's rows say.
#[derive(Debug)]
pub(super) struct Read {
    /// Each row as one character a column; empty where no block can be or
    /// touch.
    rows: Vec<Vec<char>>,
    /// The rows that hold a `[`.
    marked: Vec<bool>,
    /// The rows that hold a `[`, a backtick or a label: rows a block or
    /// its fences can be near.
    hot: Vec<bool>,
    /// Every whole token, with its row.
    tokens: Vec<(u16, Token)>,
    /// Whether each of them stands alone on its row, a border aside.
    owns: Vec<bool>,
    /// Text that begins like a token and is none ([`broken`]): the row, its
    /// column and width. Blanked, and in no block.
    broken: Vec<(u16, usize, usize)>,
    /// Rows that are a half-typed token: the row, its column and width.
    halves: Vec<(u16, usize, usize)>,
    /// What is left of tokens another line was drawn over: the row, its
    /// column and width.
    cuts: Vec<(u16, usize, usize)>,
    /// Top to bottom.
    blocks: Vec<Block>,
    /// Fence rows: the row, its block, and the column and width blanked.
    fences: Vec<(u16, usize, (usize, usize))>,
    typing: Vec<u16>,
    edge: usize,
}

/// The cards asked for in one frame, each once.
struct Asked<'a> {
    card: &'a mut dyn FnMut(&str) -> Option<Card>,
    known: HashMap<String, Option<Card>>,
}

impl Asked<'_> {
    fn card(&mut self, id: &str) -> Option<Card> {
        if let Some(known) = self.known.get(id) {
            return *known;
        }
        if self.known.len() >= MAX_IDS {
            return None;
        }
        let card = (self.card)(id);
        self.known.insert(id.to_string(), card);
        card
    }
}

impl Read {
    pub(super) fn of(grid: &Grid, edge: u16, card: &mut dyn FnMut(&str) -> Option<Card>) -> Self {
        Self::of_same(grid, edge, card, &[])
    }

    /// The read of `grid`, left of `edge`, where `same` gives for any of
    /// its rows a read and its row that is the same row, read left of the
    /// same column: what such a row holds is taken from that read, not
    /// read again. The rest of the read is as [`Read::of`] makes it.
    pub(super) fn of_same(
        grid: &Grid,
        edge: u16,
        card: &mut dyn FnMut(&str) -> Option<Card>,
        same: &[Option<(&Read, u16)>],
    ) -> Self {
        let edge = usize::from(edge.min(grid.cols));
        let sames: Vec<Option<(&Read, u16)>> = (0..grid.rows)
            .map(|y| same.get(usize::from(y)).copied().flatten())
            .map(|s| s.filter(|(read, x)| read.edge == edge && usize::from(*x) < read.rows.len()))
            .collect();
        let (marked, hot, near) = marks(grid, &sames);
        // A row read near a block before is taken whole: its characters, its
        // tokens and what only begins like one.
        let taken = |y: u16| {
            sames[usize::from(y)]
                .filter(|(read, x)| !read.rows[usize::from(*x)].is_empty())
                .filter(|_| near[usize::from(y)])
        };
        let rows = (0..grid.rows)
            .zip(&near)
            .map(|(y, near)| match taken(y) {
                Some((read, x)) => read.rows[usize::from(x)].clone(),
                None if *near => chars(grid.row(y)),
                None => Vec::new(),
            })
            .collect();
        let mut out = Self {
            rows,
            marked,
            hot,
            tokens: Vec::new(),
            owns: Vec::new(),
            broken: Vec::new(),
            halves: Vec::new(),
            cuts: Vec::new(),
            blocks: Vec::new(),
            fences: Vec::new(),
            typing: Vec::new(),
            edge,
        };
        let mut asked = Asked {
            card,
            known: HashMap::new(),
        };
        for (y, row) in (0..grid.rows).zip(&out.rows) {
            if let Some((read, x)) = taken(y) {
                let tokens = read.tokens.partition_point(|(v, _)| *v < x);
                let n = read.tokens[tokens..].partition_point(|(v, _)| *v == x);
                let on = tokens..tokens + n;
                out.tokens
                    .extend(read.tokens[on.clone()].iter().map(|(_, t)| (y, t.clone())));
                out.owns.extend_from_slice(&read.owns[on]);
                let broken = read.broken.partition_point(|(v, _, _)| *v < x);
                let broken = read.broken[broken..].iter();
                let broken = broken.take_while(|(v, _, _)| *v == x);
                out.broken.extend(broken.map(|(_, at, len)| (y, *at, *len)));
                continue;
            }
            for t in block::find(row) {
                out.owns.push(own(row, &t, edge));
                out.tokens.push((y, t));
            }
            let faces: Vec<char> = if row.is_empty() {
                Vec::new()
            } else {
                grid.row(y).iter().map(face).collect()
            };
            out.broken
                .extend(broken(row, &faces).into_iter().map(|(x, len)| (y, x, len)));
        }
        out.group(&mut asked);
        for n in 0..out.blocks.len() {
            out.beside(grid, n);
        }
        out.begun(grid);
        out.cut(grid);
        for y in 0..grid.rows {
            if let Some((read, x)) = taken(y) {
                let at = read.halves.partition_point(|(v, _, _)| *v < x);
                let halves = read.halves[at..].iter().take_while(|(v, _, _)| *v == x);
                out.halves.extend(halves.map(|(_, at, len)| (y, *at, *len)));
            } else if out.marked[usize::from(y)] {
                // Half a token begins with a `[`.
                out.halves
                    .extend(half(out.left(y)).map(|(x, len)| (y, x, len)));
            }
        }
        out
    }

    /// Tokens right under one another into blocks, in the order of their
    /// first rows.
    fn group(&mut self, asked: &mut Asked<'_>) {
        let mut blocks: Vec<Block> = Vec::new();
        // The block that ends on the row above.
        let mut open: Option<usize> = None;
        for (i, ((y, t), own)) in self.tokens.iter().zip(&self.owns).enumerate() {
            let col = u16::try_from(t.col).unwrap_or(u16::MAX);
            let above = open.filter(|n| {
                let b = &blocks[*n];
                (b.end(), b.col, b.total) == (*y, col, t.rows)
                    && b.first + b.count + 1 == t.row
                    && b.id == t.id
            });
            // What a narrower frame wrapped to the row's start, whatever it
            // is, where the agent never draws again, stands beside the card:
            // the row is still its.
            if !own && !stray_left(self.left(*y), t, self.edge) {
                continue;
            }
            if let Some(n) = above {
                blocks[n].count += 1;
                continue;
            }
            if !self.anchored(i) {
                continue;
            }
            open = Some(blocks.len());
            blocks.push(Block {
                id: t.id.clone(),
                card: asked.card(&t.id).filter(|c| c.rows == t.rows),
                col,
                y: *y,
                count: 1,
                first: t.row.saturating_sub(1),
                total: t.rows,
                folded: false,
            });
        }
        for b in &mut blocks {
            b.folded = !b.ends() && folded(self.left(b.end()));
        }
        self.blocks = blocks;
    }

    /// Whether token `i`, or one in the run of its block's next rows right
    /// under it with such text beside each, is the agent's own.
    fn anchored(&self, mut i: usize) -> bool {
        loop {
            let (y, t) = &self.tokens[i];
            if self.owns[i] {
                return true;
            }
            if !stray_left(self.left(*y), t, self.edge) {
                return false;
            }
            let next = self.tokens.iter().position(|(v, u)| {
                v.checked_sub(1) == Some(*y)
                    && (u.col, u.rows, u.row) == (t.col, t.rows, t.row + 1)
                    && u.id == t.id
            });
            let Some(n) = next else { return false };
            i = n;
        }
    }

    /// Row `y` left of the edge; empty when there is none.
    fn left(&self, y: u16) -> &[char] {
        let row = self.rows.get(usize::from(y)).map_or(&[][..], Vec::as_slice);
        left_of(row, self.edge)
    }

    /// Where row `y` is a fence that starts no further right than `col`.
    fn fence(&self, y: u16, col: u16, which: Fence) -> Option<(usize, usize)> {
        fence(self.left(y), which).filter(|(x, _)| *x <= usize::from(col))
    }

    /// The fence and half-typed rows beside block `n`.
    fn beside(&mut self, grid: &Grid, n: usize) {
        let b = self.blocks[n].clone();
        if b.first == 0
            && let Some(above) = b.y.checked_sub(1)
        {
            // Claude shows the fence's word over the block, dim, in its
            // place; a plain word is a person's or a command.
            let word = label(self.left(above)).filter(|_| b.card.is_some());
            if let Some(at) = word.filter(|at| dim(grid, above, *at)) {
                self.fences.push((above, n, at));
                let over = above.checked_sub(1);
                let over = over.and_then(|y| Some((y, n, self.fence(y, b.col, Fence::Open)?)));
                self.fences.extend(over);
            } else if let Some(at) = self.fence(above, b.col, Fence::Open) {
                self.fences.push((above, n, at));
            }
        }
        let mut below = b.end();
        if !b.ends() && half(self.left(below)).is_some_and(|(x, _)| x == usize::from(b.col)) {
            self.typing.push(below);
            below += 1;
        }
        // Pi draws the closing fence under the last row typed so far.
        if let Some(at) = self.fence(below, b.col, Fence::Close) {
            self.fences.push((below, n, at));
        } else if self.fence(below, b.col, Fence::Half).is_some() {
            self.typing.push(below);
        }
    }

    /// The rows of a block with no whole token yet: its fence, Claude's
    /// label, its first half token. What stands at the cursor is the
    /// person's own typing.
    fn begun(&mut self, grid: &Grid) {
        let mut taken = vec![false; self.rows.len()];
        let own = self.tokens.iter().map(|(y, _)| *y);
        let own = own.chain(self.fences.iter().map(|(y, _, _)| *y));
        for y in own.chain(self.typing.iter().copied()) {
            if let Some(t) = taken.get_mut(usize::from(y)) {
                *t = true;
            }
        }
        let free = |y: u16| taken.get(usize::from(y)) == Some(&false);
        let mut typing = Vec::new();
        let mut y = 0;
        while y < grid.rows {
            let at = y;
            y += 1;
            let row = self.left(at);
            if !row.iter().any(|c| matches!(c, '[' | '`' | 't'))
                || at == grid.cursor.row
                || !free(at)
            {
                continue;
            }
            if half(row).is_some() {
                let above = at.checked_sub(1).filter(|y| free(*y));
                let above = above.filter(|y| {
                    label(self.left(*y)).is_some() || fence(self.left(*y), Fence::Open).is_some()
                });
                typing.extend(above);
            } else if opening(row) {
                let pi = blank(self.left(y)) && fence(self.left(y + 1), Fence::Close).is_some();
                if pi && y + 1 < grid.rows {
                    typing.push(y);
                    typing.push(y + 1);
                }
            } else if !self.begins(grid, at) {
                continue;
            }
            typing.push(at);
            // Pi's closing fence under the first half token.
            if half(row).is_some() && free(y) && fence(self.left(y), Fence::Close).is_some() {
                typing.push(y);
            }
        }
        self.typing.extend(typing);
    }

    /// Whether row `y` is Claude's label over a block with no row yet: the
    /// dim word alone, with nothing above or below. A listing's last line
    /// has a line above it; what stood over the top row is not known, so it
    /// begins nothing.
    fn begins(&self, grid: &Grid, y: u16) -> bool {
        let Some((x, len)) = label(self.left(y)) else {
            return false;
        };
        let dim = dim(grid, y, (x, len));
        dim && blank(self.left(y + 1)) && y.checked_sub(1).is_some_and(|y| blank(self.left(y)))
    }

    /// The rows whose token a harness drew a line of its own over, as Claude
    /// Code does its 'Jump to bottom': right under a block's row, in its
    /// column, the beginning of the very token that comes next, or of a
    /// first one right under its fence or dim label. Then a blank cell on
    /// another background, where the line begins: text that runs on, or is
    /// in one look, is the agent's own words.
    fn cut(&mut self, grid: &Grid) {
        let mut cuts = Vec::new();
        for b in self.blocks.iter().filter(|b| !b.ends()) {
            let next = b.first + b.count + 1;
            let next = format!("[tile:{} {next:02}/{:02}]", b.id, b.total);
            let next: Vec<char> = next.chars().collect();
            let x = usize::from(b.col);
            let len = self.under(grid, b.end(), x).filter(|len| {
                let row = self.left(b.end());
                row.get(x..x + len) == next.get(..*len)
            });
            cuts.extend(len.map(|len| (b.end(), x, len)));
        }
        for y in 1..grid.rows {
            let Some(x) = self.left(y).iter().position(|c| !is_space(*c)) else {
                continue;
            };
            let above = self.left(y - 1);
            let begun = fence(above, Fence::Open).is_some_and(|(at, _)| at <= x)
                || label(above).is_some_and(|at| at.0 <= x && dim(grid, y - 1, at));
            if !begun {
                continue;
            }
            let len = self.under(grid, y, x).filter(|len| {
                let token = &self.left(y)[x..x + len];
                let number = token.iter().skip(13).take(2);
                block::partial(token) == Some(0) && number.zip("01".chars()).all(|(a, b)| *a == b)
            });
            cuts.extend(len.map(|len| (y, x, len)));
        }
        self.cuts = cuts;
    }

    /// How many cells of row `y` stand from column `x` in one look before a
    /// line in another begins with a blank: more than one, fewer than a
    /// token's, nothing but a border left of them.
    fn under(&self, grid: &Grid, y: u16, x: usize) -> Option<usize> {
        let row = self.left(y);
        let cells = grid.row(y).get(x..row.len())?;
        let bg = cells.first()?.style.bg;
        let len = cells.iter().position(|c| c.style.bg != bg)?;
        let is = (2..block::TOKEN_LEN).contains(&len) && cells[len].text.is_blank();
        (is && row[x] == '[' && blank(&row[..x])).then_some(len)
    }

    /// `grid` without the beginnings of cut tokens; `None` when it has none.
    fn mended(&self, grid: &Grid) -> Option<Grid> {
        if self.cuts.is_empty() {
            return None;
        }
        let mut out = grid.clone();
        let cols = usize::from(grid.cols);
        for (y, x, len) in &self.cuts {
            let at = usize::from(*y) * cols + x;
            for cell in out.cells.iter_mut().skip(at).take(*len) {
                *cell = Cell::blank(cell.style.bg);
            }
        }
        Some(out)
    }

    /// What is blanked whether or not a card covers it: see the module.
    fn spans(&self) -> Vec<(u16, usize, usize)> {
        let tokens = self.tokens.iter();
        let tokens = tokens.map(|(y, t)| (*y, t.col, block::TOKEN_LEN));
        let tokens = tokens.chain(self.broken.iter().copied());
        let fences = self.fences.iter().map(|(y, _, (x, len))| (*y, *x, *len));
        let fences = fences.chain(self.halves.iter().copied());
        tokens.chain(fences).collect()
    }

    /// The bands of block `b`: one, or one for each run of rows that are
    /// equally free of other text.
    fn bands(
        &self,
        b: &Block,
        card: Card,
        (step, steps): (u8, u8),
        ground: &mut dyn FnMut(u16, usize, usize) -> Colour,
        out: &mut Vec<Band>,
    ) {
        let from = out.len();
        let mut last = 0;
        // A window too narrow for the card shows it whole and smaller: as
        // wide as its block's rows are free, a notice over some of them
        // aside. Narrower than any card is drawn, its left part.
        let room = (0..b.count).map(|n| self.free(b, b.y + n)).max();
        let room = u16::try_from(room.unwrap_or(0)).unwrap_or(u16::MAX);
        let fit = card.cols.min(room.max(LEAST_COLS));
        for n in 0..b.count {
            let y = b.y + n;
            let width = u16::try_from(self.free(b, y)).unwrap_or(u16::MAX);
            let width = width.min(fit);
            match out[from..].last_mut() {
                Some(above) if width == last && width > 0 => above.rows += 1,
                _ if width > 0 => out.push(Band {
                    card: card.id,
                    row: y,
                    col: b.col,
                    rows: 1,
                    cols: width,
                    first: b.first + n,
                    card_rows: card.rows,
                    card_cols: fit,
                    step,
                    steps,
                    // One colour for the whole card, however it is cut.
                    surround: ground(b.y, usize::from(b.col), usize::from(card.cols)),
                }),
                _ => {}
            }
            last = width;
        }
    }

    /// The free columns from block `b`'s column on its row `y`: up to the
    /// edge, or the border right of it.
    fn free(&self, b: &Block, y: u16) -> usize {
        let row = self.left(y);
        let col = usize::from(b.col);
        let start = col + block::TOKEN_LEN;
        let tail = row.get(start..).unwrap_or(&[]);
        let end = tail
            .iter()
            .position(|c| *c != ' ')
            .map_or(row.len(), |n| start + n);
        end.saturating_sub(col)
    }
}

/// Cells of `[tile:` and a card id's six digits.
const ID_END: usize = 12;

/// Where a row holds text that begins like a token, `[tile:` and a card id's
/// six digits, and is none [`block::find`] takes in `row`: its column, and
/// how many cells from there still fit a token's shape, 12 to 19, read in
/// `faces`, the row's [`face`]s. Numbered 00 or past its count,
/// `[tile:a1b2c3 01/3]`, two run together, a mark drawn over a letter: the
/// agent's copy of a block gone wrong, or text that only begins like one.
/// Its text is never shown, as a token's is not; what stands outside the
/// shape stays.
fn broken(row: &[char], faces: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut x = 0;
    while x < faces.len() {
        let len = fitting(&faces[x..]);
        if len < ID_END {
            x += 1;
            continue;
        }
        if block::find(&row[x..x + len]).is_empty() {
            out.push((x, len));
        }
        x += len;
    }
    out
}

/// How many of `cells`' first cells fit a token's shape,
/// `[tile:hhhhhh dd/dd]`: at most [`block::TOKEN_LEN`].
fn fitting(cells: &[char]) -> usize {
    const SHAPE: &str = "[tile:hhhhhh dd/dd]";
    let fits = |c: char, s: char| match s {
        'h' => c.is_ascii_digit() || ('a'..='f').contains(&c),
        'd' => c.is_ascii_digit(),
        s => c == s,
    };
    let pairs = cells.iter().zip(SHAPE.chars());
    pairs.take_while(|(c, s)| fits(**c, *s)).count()
}

/// `row` left of `edge`, or all of it when its text runs over the edge: what
/// is cut there does not stand alone.
fn left_of(row: &[char], edge: usize) -> &[char] {
    let text = |x: usize| row.get(x).is_some_and(|c| !is_space(*c));
    let over = edge > 0 && text(edge - 1) && text(edge);
    row.get(..edge).filter(|_| !over).unwrap_or(row)
}

/// Whether `t` stands alone on its row left of `edge`, a border aside.
fn own(row: &[char], t: &Token, edge: usize) -> bool {
    let end = t.col + block::TOKEN_LEN;
    if end > edge {
        return false;
    }
    let row = left_of(row, edge);
    let (Some(before), Some(after)) = (row.get(..t.col), row.get(end..)) else {
        return false;
    };
    let empty = after.iter().all(|c| *c == ' ');
    let bullet = t.row == 1 && after_bullet(row) == Some(t.col) && empty;
    (blank(before) && (blank(after) || boxed(after))) || bullet
}

/// Whether `t`, right under its block, continues it though text stands left
/// of it: nothing right of it but a harness's box, as for its own row, and
/// left of it what a line the agent drew for a wider window leaves at the
/// row's start once it wraps, whatever it is, and never draws over.
fn stray_left(row: &[char], t: &Token, edge: usize) -> bool {
    let end = t.col + block::TOKEN_LEN;
    end <= edge && row.get(end..).is_some_and(|a| blank(a) || boxed(a))
}

/// Whether what stands right of a token is a gap and then a box a harness
/// drew over the conversation, as `OpenCode`'s notice after a copy: what is
/// in it is the harness's, not the row's. A card's band stops at its border
/// ([`Read::free`]), and the scene holds no block it stands over, so all of
/// it stays. A line alone in the last column is no box: Pi draws its
/// scrollbar there on every row while its view is scrolled.
fn boxed(after: &[char]) -> bool {
    let start = after.iter().position(|c| *c != ' ');
    start.is_some_and(|x| x >= GAP && is_box(after[x]) && x + 1 < after.len())
}

/// Whether a harness's box stands right of block `b`'s token on grid row
/// `y`, left of `edge` ([`boxed`]).
pub(super) fn boxed_at(grid: &Grid, b: &Block, y: u16, edge: usize) -> bool {
    let row = chars(grid.row(y));
    let row = left_of(&row, edge.min(usize::from(grid.cols)));
    row.get(usize::from(b.col) + block::TOKEN_LEN..)
        .is_some_and(boxed)
}

/// Where the text after a harness's own bullet begins: one of these signs at
/// the row's very start, then spaces. Codex and Claude put one before a
/// reply, and a reply may begin with its block. It is a border, and stays on
/// screen as one does; any other sign, or a second, is text.
fn after_bullet(row: &[char]) -> Option<usize> {
    let mut signs = row.iter();
    let bullet = matches!(signs.next(), Some('•' | '●' | '⏺'));
    if !bullet || signs.next() != Some(&' ') {
        return None;
    }
    row.iter().skip(1).position(|c| *c != ' ').map(|n| n + 1)
}

/// Whether a word on row `y` is in a look of its own.
fn dim(grid: &Grid, y: u16, (x, len): (usize, usize)) -> bool {
    let word = grid.row(y).iter().skip(x).take(len);
    word.clone().count() == len
        && word
            .into_iter()
            .all(|c| c.style.attrs & DIM != 0 || c.style.fg != Colour::Default)
}

/// The grid's text as a frame, with as many cells as it says.
fn text_of(grid: &Grid) -> Frame {
    let mut frame = Frame {
        rows: grid.rows,
        cols: grid.cols,
        cells: grid.cells.clone(),
        cursor: grid.cursor,
        ..Frame::default()
    };
    frame.cells.resize(
        usize::from(grid.rows) * usize::from(grid.cols),
        Cell::default(),
    );
    frame.cursor.row = frame.cursor.row.min(grid.rows.saturating_sub(1));
    frame.cursor.col = frame.cursor.col.min(grid.cols.saturating_sub(1));
    // The cursor stands in the live view, which is not the one shown.
    frame.cursor.shown &= grid.up == 0;
    frame
}

/// Blanks `len` cells of row `y` from column `x`, and the half a cut wide
/// character leaves on either side.
fn wipe(frame: &mut Frame, y: u16, x: usize, len: usize, bg: Colour) {
    let w = usize::from(frame.cols);
    let at = usize::from(y) * w;
    let Some(row) = frame.cells.get_mut(at..at + w) else {
        return;
    };
    let end = (x + len).min(w);
    for cell in row.iter_mut().take(end).skip(x) {
        *cell = Cell::blank(bg);
    }
    if let Some(cell) = row.get_mut(end).filter(|c| c.width == 0) {
        *cell = Cell::blank(cell.style.bg);
    }
    if let Some(cell) = x
        .checked_sub(1)
        .and_then(|x| row.get_mut(x))
        .filter(|c| c.width == 2)
    {
        *cell = Cell::blank(cell.style.bg);
    }
}

/// Whether a row's text could be [`label`]'s: it ends soon after it starts.
fn may_label(row: &[Cell]) -> bool {
    let t = Text::new("t");
    let text = |c: &Cell| !c.text.is_blank();
    let Some(start) = row.iter().position(|c| c.text == t) else {
        return false;
    };
    row[..start].iter().filter(|c| text(c)).count() <= 2
        && row[start..].iter().filter(|c| text(c)).take(8).count() < 8
}

/// For each row of `grid`, whether it holds a `[`, whether it is hot (a
/// `[`, a backtick or a label), and whether a block can be near it; a row
/// the same as one read before (`sames`) is not looked at again.
fn marks(grid: &Grid, sames: &[Option<(&Read, u16)>]) -> (Vec<bool>, Vec<bool>, Vec<bool>) {
    let tick = Text::new("`");
    let mut marked = Vec::with_capacity(usize::from(grid.rows));
    let mut hot = Vec::with_capacity(usize::from(grid.rows));
    let mut near = vec![false; usize::from(grid.rows)];
    for (y, row) in (0..grid.rows).map(|y| grid.row(y)).enumerate() {
        let read =
            |(read, x): (&Read, u16)| (read.marked[usize::from(x)], read.hot[usize::from(x)]);
        let (mark, warm) = sames[y].map_or_else(
            || {
                let mark = row.iter().any(|c| face(c) == '[');
                let warm = mark || row.iter().any(|c| c.text == tick) || may_label(row);
                (mark, warm)
            },
            read,
        );
        marked.push(mark);
        hot.push(warm);
        if warm {
            // A block's fences are at most two rows from it.
            let end = (y + 3).min(near.len());
            near[y.saturating_sub(2)..end].fill(true);
        }
    }
    (marked, hot, near)
}

/// The character a terminal draws `cell` with: its first, which any mark
/// after it is drawn over; a space for a blank. Text that begins like a
/// token is read so ([`broken`]).
fn face(cell: &Cell) -> char {
    cell.text.as_str().chars().next().unwrap_or(' ')
}

/// Cells as one character a column: a space for a blank, NUL for the right
/// half of a wide cell and for a cell of several characters, which are text
/// but never a token's.
fn chars(cells: &[Cell]) -> Vec<char> {
    cells
        .iter()
        .map(|c| {
            let mut chars = c.text.as_str().chars();
            match (chars.next(), chars.next()) {
                _ if c.width == 0 => '\0',
                (Some(ch), None) => ch,
                (Some(_), Some(_)) => '\0',
                (None, _) => ' ',
            }
        })
        .collect()
}

/// The colour most cells are on.
pub(super) fn page_of(cells: &[Cell]) -> Colour {
    let mut counts: Vec<(Colour, usize)> = Vec::new();
    // Cells come in runs of one colour: the last one counted is looked at
    // first.
    let mut last = 0;
    for c in cells {
        let bg = c.style.bg;
        if let Some((_, n)) = counts.get_mut(last).filter(|(b, _)| *b == bg) {
            *n += 1;
        } else if let Some(at) = counts.iter().position(|(b, _)| *b == bg) {
            counts[at].1 += 1;
            last = at;
        } else if counts.len() < 64 {
            last = counts.len();
            counts.push((bg, 1));
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map_or(Colour::Default, |(c, _)| c)
}

/// The colour a card or a blank at column `x` sits on: the cell's left of
/// it, at column 0 the one right of it, and the page's for a default, which
/// `OpenCode` leaves inside a fence on its own dark page.
fn surround(frame: &Frame, y: u16, x: usize, width: usize, page: Colour) -> Colour {
    let row = frame.row(y);
    let cell = match x.checked_sub(1) {
        Some(left) => row.get(left),
        None => row.get(width),
    };
    match cell.map_or(Colour::Default, |c| c.style.bg) {
        Colour::Default => page,
        bg => bg,
    }
}

/// A line, corner or block of a harness's own frame.
pub(super) fn is_box(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

fn is_space(c: char) -> bool {
    c == ' ' || is_box(c)
}

fn blank(row: &[char]) -> bool {
    row.iter().all(|c| is_space(*c))
}

/// The first column and width of a row's text inside a harness's border.
fn inside(row: &[char]) -> Option<(usize, usize)> {
    let start = row.iter().position(|c| !is_space(*c))?;
    let end = row.iter().rposition(|c| !is_space(*c))? + 1;
    Some((start, end - start))
}

/// Which fence line a row is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fence {
    /// Three or more backticks, with the block's word or no word.
    Open,
    /// Three or more backticks.
    Close,
    /// One or two, the closing one being typed.
    Half,
}

/// Where `row` is nothing but the fence `which`, a border aside.
fn fence(row: &[char], which: Fence) -> Option<(usize, usize)> {
    let (start, len) = inside(row)?;
    let text = &row[start..start + len];
    let ticks = text.iter().take_while(|c| **c == '`').count();
    let word = &text[ticks..];
    let is = match which {
        Fence::Open => ticks >= 3 && (word.is_empty() || word.iter().copied().eq("tiles".chars())),
        Fence::Close => ticks >= 3 && word.is_empty(),
        Fence::Half => ticks < 3 && word.is_empty(),
    };
    is.then_some((start, len))
}

/// Where `row` holds only the block's language, as Claude Code labels it,
/// a border or its bullet aside.
fn label(row: &[char]) -> Option<(usize, usize)> {
    let is = |(x, len): &(usize, usize)| row[*x..x + len].iter().copied().eq("tiles".chars());
    inside(row).filter(is).or_else(|| bulleted(row).filter(is))
}

/// The column and width of what stands after a harness's bullet.
fn bulleted(row: &[char]) -> Option<(usize, usize)> {
    let x = after_bullet(row)?;
    let end = row.iter().rposition(|c| *c != ' ')? + 1;
    Some((x, end - x))
}

/// Whether `row` is a block's opening fence, whole or half typed.
fn opening(row: &[char]) -> bool {
    inside(row).is_some_and(|(x, len)| {
        let text = &row[x..x + len];
        len > 3 && len <= 8 && text.iter().copied().eq("```tiles".chars().take(len))
    })
}

/// The column and width of a half-typed token that is all its row holds, a
/// border aside.
fn half(row: &[char]) -> Option<(usize, usize)> {
    let alone = |(x, len): &(usize, usize)| block::partial(&row[..x + len]) == Some(*x);
    // After a bullet a block begins: its row, where it says one, is 01.
    let first = |(x, len): &(usize, usize)| {
        let row = row[*x..x + len].iter().skip(13);
        row.zip("01".chars()).all(|(a, b)| *a == b)
    };
    let bullet = || bulleted(row).filter(alone).filter(first);
    inside(row).filter(alone).or_else(bullet)
}

/// Whether a row says the harness folded the lines above it.
fn folded(row: &[char]) -> bool {
    if !row.contains(&'…') && !row.windows(3).any(|w| w == ['.', '.', '.']) {
        return false;
    }
    let text: String = row.iter().collect::<String>().to_lowercase();
    let Some(at) = text.find('…').or_else(|| text.find("...")) else {
        return false;
    };
    let rest = text[at..].trim_start_matches(['…', '.', ' ', '(', '+']);
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let rest = rest[digits..].trim_start();
    digits > 0
        && rest
            .strip_prefix("more ")
            .unwrap_or(rest)
            .starts_with("line")
}

#[cfg(test)]
#[path = "frame_tests.rs"]
mod tests;
