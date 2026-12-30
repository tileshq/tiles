//! The final layout from a block's first row ([`super::scene::When`]),
//! which `tiles run` no longer turns on: its cards stand at their tools'
//! return (ADR-238).
//!
//! The first row of a block names how many there are, and a harness makes
//! room for the rest in one way: what stands under the block moves down into
//! the free rows over its input box, then the conversation moves up. [`plan`]
//! reads that way from the grid with the first row; [`Plan::show`] gives the
//! grid as it will be, the missing rows written as tokens, and checks at
//! every row that the harness does what the plan says. What is not sure is
//! refused, and the scene holds and reveals. The growth is read twice, from
//! the empty rows here and from the input box's shape ([`region`]).

use super::frame::{Block, Look, Row, is_box, page_of};
use super::region::{self, Shape};
use super::types::{Cell, Colour, Grid, Text};
use crate::block;

/// Why a block's layout is not shown ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refuse {
    /// No block with a whole row and rows to come.
    NoBlock,
    /// Another block is being typed.
    Two,
    /// The card is on screen twice.
    Copy,
    /// The card is not known, or of another height.
    NoCard,
    /// The block's first row is not on screen, or it is folded.
    Cut,
    /// The harness has a side panel.
    Panel,
    /// The view is scrolled up.
    Scrolled,
    /// Which rows the block's growth moves can not be told.
    Region,
    /// The card's top row would leave the screen, where Codex draws the
    /// turn's prompt over it.
    Clipped,
    /// Which prompt Codex will have pinned over the top row can not be told.
    Pin,
    /// Claude: its reply may come in the same update as the block's last
    /// row, and no one can tell at the first.
    Agent,
    /// The screen changed size.
    Resized,
    /// The harness did not do as planned.
    Changed,
}

impl Refuse {
    /// Whether the block still stands whole in view, one of its kind, its
    /// card known: then the card is drawn in the block's own place as the
    /// agent lays it out, with no plan ([`super::scene`]), and not held.
    /// Beside a side panel the block is held as before.
    #[must_use]
    pub fn in_place(self) -> bool {
        match self {
            Self::Region | Self::Clipped | Self::Pin | Self::Agent | Self::Changed => true,
            Self::Panel
            | Self::NoBlock
            | Self::Two
            | Self::Copy
            | Self::NoCard
            | Self::Cut
            | Self::Scrolled
            | Self::Resized => false,
        }
    }

    /// Its name in the trace.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NoBlock => "early: no block",
            Self::Two => "early: two blocks",
            Self::Copy => "early: a copy",
            Self::NoCard => "early: no card",
            Self::Cut => "early: cut",
            Self::Panel => "early: panel",
            Self::Scrolled => "early: scrolled",
            Self::Region => "early: region",
            Self::Clipped => "early: clipped",
            Self::Pin => "early: a pinned prompt",
            Self::Agent => "early: this agent",
            Self::Resized => "early: resized",
            Self::Changed => "early: changed",
        }
    }
}

/// What the block's growth will do, as its first row told it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// Whose screen it is.
    shape: Shape,
    id: String,
    col: u16,
    total: u16,
    size: (u16, u16),
    /// The screen row of the block's first row when the plan was made.
    start: i32,
    /// Rows the block took then, a half-typed one with them.
    had: u16,
    /// The first row of the input box, and the rows over it that the block
    /// may take; `None` when it takes none.
    room: Option<(u16, u16)>,
    /// The prompt of the turn, which Codex keeps over the top row once it
    /// has scrolled away: what its row showed, for it draws the row a step
    /// late while it passes.
    head: Option<Vec<Cell>>,
    /// The input box: its first row.
    foot: u16,
    /// The rows over the block, and its first row, as they were.
    above: Vec<Vec<Cell>>,
}

/// The final layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Early {
    /// The grid to show: the agent's rows where they will be, and the rows
    /// to come as tokens.
    pub grid: Grid,
    /// The agent's row under each shown row; `None` for a row to come.
    pub order: Vec<Option<u16>>,
    /// The block's card, as typed.
    pub id: String,
    /// The screen row of the card's first row; negative when clipped above.
    pub row: i32,
}

/// A block on a grid that is being typed.
struct Typed<'a> {
    block: &'a Block,
    /// Rows it takes, a half-typed one with them.
    has: u16,
    /// The grid row under it.
    below: u16,
}

/// The one block being typed on `grid`; `Err` when there is none or more.
fn typed<'a>(
    grid: &Grid,
    look: &'a Look,
    edge: u16,
    id: Option<&str>,
) -> Result<Typed<'a>, Refuse> {
    let cells = usize::from(grid.rows) * usize::from(grid.cols);
    if look.rows.len() != usize::from(grid.rows) || grid.cells.len() != cells {
        return Err(Refuse::Resized);
    }
    if edge < grid.cols {
        return Err(Refuse::Panel);
    }
    if grid.up > 0 {
        return Err(Refuse::Scrolled);
    }
    let mut growing = look.blocks.iter().filter(|b| match id {
        Some(id) => b.id == id && !b.ends(),
        None => !b.ends(),
    });
    let block = growing.next().ok_or(Refuse::NoBlock)?;
    if look.blocks.iter().filter(|b| b.id == block.id).count() > 1 {
        return Err(Refuse::Copy);
    }
    if look.blocks.iter().filter(|b| !b.ends()).count() > 1 {
        return Err(Refuse::Two);
    }
    if block.card.is_none() {
        return Err(Refuse::NoCard);
    }
    let end = block.y.checked_add(block.count).ok_or(Refuse::Cut)?;
    if block.folded || end > grid.rows {
        return Err(Refuse::Cut);
    }
    let kind = |y: u16| look.rows.get(usize::from(y));
    let half = kind(end) == Some(&Row::Typing);
    let others = look.rows.iter().filter(|r| **r == Row::Typing).count();
    if others > usize::from(half) {
        return Err(Refuse::Two);
    }
    Ok(Typed {
        block,
        has: block.first + block.count + u16::from(half),
        below: end + u16::from(half),
    })
}

/// Whether the page's columns can be told from a panel's beside them: no
/// three rows under `from` are blank and not the page's alone.
fn clear(grid: &Grid, from: u16, page: Colour) -> bool {
    let mut odd = 0;
    (from..grid.rows).all(|y| {
        let blank = grid.row(y).iter().all(|c| c.text.is_blank());
        odd = if blank && !empty(grid.row(y), page) {
            odd + 1
        } else {
            0
        };
        odd < 3
    })
}

/// Whether `row` shows nothing but the page: an empty row of an input box
/// in a colour of its own is the box's.
pub(super) fn empty(row: &[Cell], page: Colour) -> bool {
    let page = |bg: Colour| bg == page || bg == Colour::Default;
    row.iter().all(|c| c.text.is_blank() && page(c.style.bg))
}

/// How many empty rows stand right over row `end`, down to `from`.
fn empty_over(grid: &Grid, from: u16, end: u16, page: Colour) -> u16 {
    let run = (from..end).rev().take_while(|y| empty(grid.row(*y), page));
    u16::try_from(run.count()).unwrap_or(u16::MAX)
}

/// The plan for the block being typed on `grid`. Asked once a block, at the
/// first frame with a whole row of it: a refusal stands until its end.
///
/// # Errors
///
/// When the final layout can not be told for sure.
pub fn plan(grid: &Grid, look: &Look, edge: u16) -> Result<Plan, Refuse> {
    let t = typed(grid, look, edge, None)?;
    if t.block.first > 0 {
        return Err(Refuse::Cut);
    }
    let page = page_of(&grid.cells);
    // A box that is not at the foot follows the text.
    if empty_over(grid, t.below, grid.rows, page) > 1 {
        return Err(Refuse::Region);
    }
    let foot = grid.rows - empty_over(grid, t.below, grid.rows, page);
    if t.below >= foot || !clear(grid, t.below, page) {
        return Err(Refuse::Region);
    }
    // The one stretch of empty rows is the room over the box, and one row
    // of it stays. Two rows may be a gap the harness always keeps.
    let mut room = None;
    let mut y = t.below;
    while y < foot {
        let run = (y..foot).take_while(|y| empty(grid.row(*y), page)).count();
        let run = u16::try_from(run).unwrap_or(u16::MAX);
        if run == 2 || (run > 2 && room.is_some()) {
            return Err(Refuse::Region);
        }
        if run > 2 {
            room = Some((y + run, run - 1));
        }
        y += run.max(1);
    }
    let more = t.block.total.saturating_sub(t.has);
    let down = more.min(room.map_or(0, |(_, rows)| rows));
    let up = more - down;
    // Read a second way, by the shape of the agent's input box: a plan is
    // made only where both say the same.
    let region = region::region(grid).map_err(|_| Refuse::Region)?;
    let last = t.below.checked_sub(1).ok_or(Refuse::Region)?;
    let tail = region.tail(grid, t.below).map_err(|_| Refuse::Region)?;
    if region.grow(last, tail, more) != (down, up) {
        return Err(Refuse::Region);
    }
    if region.shape == Shape::Rules && claude(grid, region.foot) {
        return Err(Refuse::Agent);
    }
    let pin = region.pin(grid, up).map_err(|_| Refuse::Pin)?;
    if region.shape == Shape::Codex && t.block.y < up && pin.is_none() {
        // A card cut at its top is under a prompt, and none is in view.
        return Err(Refuse::Clipped);
    }
    // What lies over the conversation would move with it.
    let moves = if up > 0 {
        0..t.below + tail
    } else {
        t.below..t.below + tail
    };
    if moves.into_iter().any(|y| over(grid, t.block, y, page)) {
        return Err(Refuse::Region);
    }
    let plan = Plan {
        shape: region.shape,
        head: pin.map(|y| grid.row(y).to_vec()),
        foot: region.foot,
        above: (0..=t.block.y).map(|y| grid.row(y).to_vec()).collect(),
        id: t.block.id.clone(),
        col: t.block.col,
        total: t.block.total,
        size: (grid.rows, grid.cols),
        start: i32::from(t.block.y),
        had: t.has,
        room,
    };
    // What the plan would give up at its own first row is no plan.
    plan.show(grid, look, edge)?;
    Ok(plan)
}

impl Plan {
    /// Whether a layout ahead is shown unasked: only for an agent whose
    /// recorded blocks all ended as planned.
    #[must_use]
    pub fn by_default(&self) -> bool {
        self.shape == Shape::OpenCode
    }

    /// The final layout, from the grid as it stands now.
    ///
    /// # Errors
    ///
    /// When the harness did something else than planned.
    pub fn show(&self, grid: &Grid, look: &Look, edge: u16) -> Result<Early, Refuse> {
        if (grid.rows, grid.cols) != self.size {
            return Err(Refuse::Resized);
        }
        let t = typed(grid, look, edge, Some(&self.id))?;
        let b = t.block;
        if (b.col, b.total) != (self.col, self.total) {
            return Err(Refuse::Changed);
        }
        let grown = t.has.checked_sub(self.had).ok_or(Refuse::Changed)?;
        let room = self.room.map_or(0, |(_, rows)| rows);
        let down = grown.min(room);
        let top = i32::from(b.y) - i32::from(b.first);
        if top != self.start - i32::from(grown - down) {
            return Err(Refuse::Changed);
        }
        let page = page_of(&grid.cells);
        // A notice over the block's rows would move with them.
        if (b.y..b.y + b.count).any(|y| over(grid, b, y, page)) {
            return Err(Refuse::Changed);
        }
        // A dialog in the box's place, or the cursor in one.
        let now = region::region(grid).map_err(|_| Refuse::Changed)?;
        if (now.shape, now.foot) != (self.shape, self.foot) {
            return Err(Refuse::Changed);
        }
        self.unchanged(grid, &t, grown - down)?;
        // The room left, and the row under it that the box begins at.
        let (over, left) = match self.room {
            Some((over, _)) if empty(grid.row(over), page) => return Err(Refuse::Changed),
            Some((over, _)) => (over, empty_over(grid, t.below, over, page)),
            None => (t.below, 1),
        };
        if left != room - down + 1 {
            return Err(Refuse::Changed);
        }
        let more = self.total.saturating_sub(t.has);
        let down = more.min(left - 1);
        let up = more - down;
        let mut order: Vec<From> = (0..b.y + b.count).map(From::Live).collect();
        order.extend((b.first + b.count + 1..=self.total).map(From::Token));
        let shrunk = if self.room.is_some() {
            over - left
        } else {
            over
        };
        order.extend((t.below..shrunk).map(From::Live));
        order.extend((shrunk + down..grid.rows).map(From::Live));
        order.drain(..usize::from(up).min(order.len()));
        if let (Some(_), Some(first)) = (&self.head, order.first_mut()) {
            *first = From::Head;
        }
        Ok(Early {
            grid: build(grid, b, &order, self.head.as_deref()),
            order: order
                .iter()
                .map(|f| match f {
                    From::Live(y) => Some(*y),
                    From::Token(_) | From::Head => None,
                })
                .collect(),
            id: self.id.clone(),
            row: top - i32::from(up),
        })
    }
}

/// Whether the box that begins at row `foot` is Claude's, by its prompt:
/// Pi's is two rules as well.
fn claude(grid: &Grid, foot: u16) -> bool {
    (foot..grid.rows).any(|y| grid.row(y).first().is_some_and(|c| c.text.as_str() == "❯"))
}

impl Plan {
    /// Whether the conversation over the block is the plan's, `up` rows
    /// higher, with nothing over it or over the block's rows.
    fn unchanged(&self, grid: &Grid, t: &Typed<'_>, up: u16) -> Result<(), Refuse> {
        let b = t.block;
        // Codex' top row is a prompt's, or an empty one while it passes.
        let from = u16::from(self.shape == Shape::Codex && up > 0);
        let same = (from..=b.y).all(|y| {
            if y == b.y && b.first > 0 {
                return true;
            }
            let was = self.above.get(usize::from(y) + usize::from(up));
            was.is_some_and(|was| same_text(was, grid.row(y)))
        });
        // The block's own rows hold nothing but tokens, or they are no rows
        // of it (`frame`).
        same.then_some(()).ok_or(Refuse::Changed)
    }
}

/// Whether two rows have the same text. Not their colours: `OpenCode` lights
/// the message that scrolls under the mouse.
fn same_text(a: &[Cell], b: &[Cell]) -> bool {
    let same = |(a, b): (&Cell, &Cell)| a.text == b.text || a.text.is_blank() && b.text.is_blank();
    a.len() == b.len() && a.iter().zip(b).all(same)
}

/// Columns a gap has before what stands right of it is no part of the
/// conversation's own line.
pub(super) const GAP: usize = 8;

/// Whether something may lie over row `y`: text past the block's own on one
/// of its rows; elsewhere text in the right half past a gap, a border there,
/// or a colour that begins right of where the conversation does. A harness
/// draws a notice or a list so, and it would not move with the row.
fn over(grid: &Grid, b: &Block, y: u16, page: Colour) -> bool {
    let row = grid.row(y);
    let token = (b.y..b.y + b.count).contains(&y);
    if token && y > b.y {
        let after = usize::from(b.col) + block::TOKEN_LEN;
        let past = row.iter().skip(after);
        let edge = row.len().saturating_sub(1);
        return past
            .enumerate()
            .any(|(n, c)| !c.text.is_blank() && after + n < edge);
    }
    noticed(row, page, true)
}

/// Whether something lies over `row` that would not move with it: text in
/// its right half past a gap, a colour that begins right of where the
/// conversation does, as a harness draws a notice or a list, and with
/// `edges` a border there met with no gap.
pub(super) fn noticed(row: &[Cell], page: Colour, edges: bool) -> bool {
    let half = row.len() / 2;
    let mut gap = 0;
    let mut own = Colour::Default;
    for (x, c) in row.iter().enumerate() {
        let bg = c.style.bg;
        let toned = bg != page && bg != Colour::Default;
        if x < GAP {
            own = bg;
        } else if toned && bg != own {
            return true;
        }
        if c.text.is_blank() {
            gap += 1;
            continue;
        }
        let edge = edges && c.text.as_str().starts_with(is_box) && x > GAP && x + 1 < row.len();
        if x >= half && (gap >= GAP || edge) {
            return true;
        }
        gap = 0;
    }
    false
}

/// Where a row of the layout comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// A row of the agent's grid.
    Live(u16),
    /// A row of the block that is to come, from 1.
    Token(u16),
    /// The prompt pinned over the top row.
    Head,
}

/// `grid` with its rows in `order` and its cursor with them.
fn build(grid: &Grid, b: &Block, order: &[From], head: Option<&[Cell]>) -> Grid {
    let mut out = grid.clone();
    out.cells.clear();
    for from in order {
        match from {
            From::Live(y) => out.cells.extend_from_slice(grid.row(*y)),
            From::Token(n) => out.cells.extend(token_row(grid, b, *n)),
            From::Head => out.cells.extend_from_slice(head.unwrap_or_default()),
        }
    }
    let cells = usize::from(grid.rows) * usize::from(grid.cols);
    out.cells.resize(cells, Cell::default());
    let at = order
        .iter()
        .position(|f| *f == From::Live(grid.cursor.row))
        .and_then(|y| u16::try_from(y).ok());
    match at {
        Some(y) => out.cursor.row = y,
        None => out.cursor.shown = false,
    }
    out
}

/// Row `n` of block `b` as the harness draws the rows it has typed.
fn token_row(grid: &Grid, b: &Block, n: u16) -> Vec<Cell> {
    let mut row = grid.row(b.y + b.count - 1).to_vec();
    let col = usize::from(b.col);
    let style = row.get(col).map(|c| c.style).unwrap_or_default();
    // A bullet stands before the first row alone; a border before each.
    for cell in row.iter_mut().take(col) {
        if !cell.text.as_str().starts_with(is_box) {
            *cell = Cell::blank(cell.style.bg);
        }
    }
    // The first row's title is not the others'; a border is.
    for cell in row.iter_mut().skip(col + block::TOKEN_LEN) {
        if !cell.text.as_str().starts_with(is_box) {
            *cell = Cell::blank(cell.style.bg);
        }
    }
    let token = format!("[tile:{} {n:02}/{:02}]", b.id, b.total);
    for (cell, c) in row.iter_mut().skip(col).zip(token.chars()) {
        *cell = Cell::blank(style.bg);
        cell.style = style;
        if c != ' ' {
            cell.text = Text::new(c.encode_utf8(&mut [0; 4]));
        }
    }
    row
}

#[cfg(test)]
#[path = "predict_tests.rs"]
mod tests;
