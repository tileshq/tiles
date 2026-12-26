//! The memory terminal: the agent's drawing on a `vt100` screen, read out as
//! a [`Grid`]. No `vt100` type leaves this file, so another terminal in its
//! place is a change here alone.
//!
//! `vt100` panics on a screen of one row or one column and on a wide
//! character cut by a narrowing resize. All three are headed off: the screen
//! inside is never smaller than 2 by 2, and a resize blanks the cut halves.
//! Any other panic is caught, and the screen is made again at its size.
//!
//! The kept lines are held here and not by `vt100`, which spends 32 bytes on
//! every column of each: its own scrollback is a stage the lines that left
//! the screen are read from, and a line is stored without its blank end.

use std::collections::{BTreeMap, VecDeque};
use std::panic::{self, AssertUnwindSafe};

use super::types::{
    BOLD, Cell, Colour, Cursor, DIM, Grid, INVERSE, ITALIC, Memory, Style, Text, UNDERLINE,
    Underline, printable,
};
use super::{MAX_SIZE, contained};

#[path = "short.rs"]
pub(super) mod short;
#[path = "widths.rs"]
mod widths;

use widths::Stand;
pub use widths::Widths;

/// Lines kept above the main screen.
pub const KEPT: usize = 10_000;
/// Lines `vt100` holds for the kept lines to be read from: more than one
/// [`PIECE`] of text or one sequence scrolls off.
const STAGE: usize = 512;
/// Most bytes of text drawn before the lines that left the screen are read.
/// A byte scrolls at most one line off.
const PIECE: usize = 500;
/// Smallest screen `vt100` takes without a panic on a wrap or a wide
/// character.
const MIN_SIDE: u16 = 2;

/// What `vt100` hands back because it does not apply it.
#[derive(Debug, Default)]
struct Unheld {
    /// Attributes asked for that the model cannot hold, with how often.
    lost: BTreeMap<&'static str, u64>,
    /// The names lost in the sequence being read, and how many are counted.
    /// `vt100` calls once per part it does not apply, each time with the
    /// whole sequence.
    names: Vec<Option<&'static str>>,
    read: usize,
    /// The agent dropped the lines above its screen.
    forget: bool,
}

/// The name of each part of an SGR that `vt100` hands back, in its order;
/// `None` for one that loses nothing.
fn unheld_parts(params: &[&[u16]]) -> Vec<Option<&'static str>> {
    let mut out = Vec::new();
    let mut i = 0;
    // Parts still to come that belong to an underline colour.
    let mut of_colour = 0;
    while let Some(part) = params.get(i) {
        i += 1;
        let named = of_colour == 0;
        of_colour = if named { 0 } else { of_colour - 1 };
        let name = match part {
            [0..=4 | 7 | 22..=24 | 27 | 30..=37 | 39..=47 | 49 | 90..=97 | 100..=107]
            | [38 | 48, 2, _, _, _]
            | [38 | 48, 5, _] => continue,
            [38 | 48] => {
                i += match params.get(i) {
                    Some([2]) => 4,
                    Some([5]) => 2,
                    // vt100 reads no further.
                    _ => {
                        out.push(named.then_some("other"));
                        break;
                    }
                };
                continue;
            }
            [58] => {
                of_colour = match params.get(i) {
                    Some([2]) => 4,
                    Some([5]) => 2,
                    _ => 0,
                };
                "underline colour"
            }
            [58, ..] => "underline colour",
            [4, 0] | [25 | 28 | 29 | 54 | 55 | 59 | 65 | 75] => {
                out.push(None);
                continue;
            }
            [4, ..] => "underline style",
            [5 | 6] => "blink",
            [8] => "conceal",
            [9] => "strikethrough",
            [21] => "double underline",
            [53] => "overline",
            _ => "other",
        };
        out.push(named.then_some(name));
    }
    out
}

impl vt100::Callbacks for Unheld {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        _second: Option<u8>,
        params: &[&[u16]],
        end: char,
    ) {
        match (first, end) {
            (None, 'm') => {
                if self.read >= self.names.len() {
                    self.names = unheld_parts(params);
                    self.read = 0;
                }
                if let Some(Some(name)) = self.names.get(self.read) {
                    *self.lost.entry(name).or_default() += 1;
                }
                self.read += 1;
            }
            (None, 'J') if params.first().is_some_and(|p| p.first() == Some(&3)) => {
                self.forget |= !screen.alternate_screen();
            }
            _ => {}
        }
    }
}

/// One kept line: its cells up to the last that is not blank, and their
/// looks by run.
struct Line {
    /// A cell is one ASCII byte, or [`NARROW`] or [`WIDE`] with the length of
    /// the text that follows.
    cells: Box<[u8]>,
    /// How many columns each look covers, in order.
    looks: Box<[(u16, Style)]>,
}

const NARROW: u8 = 0x80;
const WIDE: u8 = 0xc0;
const LENGTH: u8 = 0x1f;

impl Line {
    fn of(row: &[Cell]) -> Self {
        let end = row
            .iter()
            .rposition(|c| *c != Cell::default())
            .map_or(0, |x| x + 1);
        let mut cells = Vec::with_capacity(end);
        let mut looks: Vec<(u16, Style)> = Vec::new();
        for c in &row[..end] {
            match looks.last_mut() {
                Some((n, style)) if *style == c.style => *n += 1,
                _ => looks.push((1, c.style)),
            }
            match c.text.as_str().as_bytes() {
                _ if c.width == 0 => {}
                [] => cells.push(b' '),
                [b] => cells.push(*b),
                text => {
                    let len = u8::try_from(text.len()).unwrap_or(0) & LENGTH;
                    cells.push(len | if c.width == 2 { WIDE } else { NARROW });
                    cells.extend_from_slice(&text[..usize::from(len)]);
                }
            }
        }
        Self {
            cells: cells.into(),
            looks: looks.into(),
        }
    }

    /// The line of a row that is ASCII on the terminal's own colours from
    /// its first column; `None` for any other.
    fn plain(row: &[u8], cols: u16) -> Option<Self> {
        if row.len() > usize::from(cols) || !row.iter().all(|b| matches!(b, b' '..=b'~')) {
            return None;
        }
        let cells = row.trim_ascii_end();
        let looks = u16::try_from(cells.len())
            .ok()
            .filter(|n| *n > 0)
            .map(|n| (n, Style::default()));
        Some(Self {
            cells: cells.into(),
            looks: looks.into_iter().collect(),
        })
    }

    /// The line's cells on a row of `cols`, cut or filled with blanks.
    fn push(&self, cols: u16, out: &mut Vec<Cell>) {
        let end = out.len() + usize::from(cols);
        let mut looks = self
            .looks
            .iter()
            .flat_map(|(n, style)| std::iter::repeat_n(*style, usize::from(*n)));
        let mut rest = &*self.cells;
        while let [head, tail @ ..] = rest {
            if out.len() == end {
                break;
            }
            rest = tail;
            let mut cell = Cell {
                style: looks.next().unwrap_or_default(),
                ..Cell::default()
            };
            if *head < NARROW {
                if *head != b' ' {
                    cell.text.push(char::from(*head));
                }
                out.push(cell);
                continue;
            }
            let (text, after) = rest.split_at(usize::from(head & LENGTH).min(rest.len()));
            rest = after;
            let wide = head & WIDE == WIDE;
            if wide && out.len() + 1 == end {
                // Its right half is past the row's end.
                out.push(cell);
                break;
            }
            cell.text = Text::new(std::str::from_utf8(text).unwrap_or(""));
            cell.width = 1 + u8::from(wide);
            out.push(cell);
            if wide {
                out.push(Cell {
                    text: Text::default(),
                    style: looks.next().unwrap_or_default(),
                    width: 0,
                });
            }
        }
        out.resize(end, Cell::default());
    }
}

/// The lines above the main screen, and how far up the view is.
#[derive(Default)]
struct Kept {
    lines: VecDeque<Line>,
    up: usize,
    /// Lines let go off the front, or forgotten: the first kept line's
    /// number.
    gone: u64,
}

impl Kept {
    fn push(&mut self, line: Line) {
        if self.lines.len() == KEPT {
            self.lines.pop_front();
            self.gone += 1;
        }
        self.lines.push_back(line);
        if self.up > 0 {
            // The view stays on the lines it shows.
            self.up = self.lines.len().min(self.up + 1);
        }
    }
}

/// The rendition each screen's saved cursor holds, as SGR, main screen
/// first. `vt100` keeps one for both screens, so a save made on one came
/// back on the other with that one's colours; xterm keeps a save for each
/// screen, and a screen with none of its own restores normal rendition.
///
/// And where the alternate screen's own save stands, if it made one.
/// `vt100` puts that save, and the cursor, home on every `?1049h`; xterm
/// keeps the save from one visit to the next, and through a reset, and a
/// second `?1049h` on the alternate screen leaves the cursor in place and
/// saves it there.
struct Saved([Vec<u8>; 2], Option<(u16, u16)>);

impl Default for Saved {
    fn default() -> Self {
        Self([b"\x1b[m".to_vec(), b"\x1b[m".to_vec()], None)
    }
}

impl Saved {
    /// Follows `piece`, just drawn, that may save or restore the cursor;
    /// `was_at` is where the cursor stood before it.
    fn follow(
        &mut self,
        parser: &mut vt100::Parser<Unheld>,
        piece: &[u8],
        was_alternate: bool,
        was_at: (u16, u16),
    ) {
        let on = usize::from(parser.screen().alternate_screen());
        match piece {
            b"\x1b7" => {
                self.0[on] = parser.screen().attributes_formatted();
                if on == 1 {
                    self.1 = Some(was_at);
                }
            }
            // Saved on the screen it leaves.
            b"\x1b[?1049h" => {
                self.0[usize::from(was_alternate)] = parser.screen().attributes_formatted();
                if was_alternate {
                    self.1 = Some(was_at);
                }
                if let Some((row, col)) = self.1 {
                    // `vt100` has just cleared the screen's region and origin
                    // mode, so each move is to the screen's own row.
                    let (y, x) = if was_alternate {
                        was_at
                    } else {
                        parser.screen().cursor_position()
                    };
                    parser.process(
                        format!(
                            "\x1b[{};{}H\x1b7\x1b[{};{}H",
                            row + 1,
                            col + 1,
                            y + 1,
                            x + 1
                        )
                        .as_bytes(),
                    );
                }
            }
            b"\x1b8" | b"\x1b[?1049l" => parser.process(&self.0[on]),
            // A reset drops the main screen's save; xterm keeps the
            // alternate screen's.
            b"\x1bc" => self.0[0] = b"\x1b[m".to_vec(),
            _ => {}
        }
    }
}

/// Draws `bytes` and keeps each line that leaves the main screen; whether any
/// of them was drawn on, or to or from, the main screen.
fn draw(
    parser: &mut vt100::Parser<Unheld>,
    kept: &mut Kept,
    stand: &mut Stand,
    saved: &mut Saved,
    bytes: &[u8],
) -> bool {
    let mut main = false;
    let mut rest = bytes;
    let mut row = Vec::new();
    while !rest.is_empty() {
        let (piece, after) = rest.split_at(piece_len(rest));
        rest = after;
        let screen = parser.screen_mut();
        let was_alternate = screen.alternate_screen();
        let was_at = screen.cursor_position();
        // vt100 does not say how many lines left. A view one line up moves
        // up by one with each.
        screen.set_scrollback(1);
        let staged = screen.scrollback() == 1;
        if piece[0] == 0x1b {
            stand.apart();
            parser.process(piece);
            saved.follow(parser, piece, was_alternate, was_at);
        } else {
            let screen = parser.screen();
            let room = screen.size().1.saturating_sub(screen.cursor_position().1);
            match stand.text(piece, room) {
                Some(drawn) => parser.process(&drawn),
                None => parser.process(piece),
            }
        }
        if std::mem::take(&mut parser.callbacks_mut().forget) || piece == b"\x1bc" {
            // The count goes on, so that a line's number stays its own.
            let gone = kept.gone + kept.lines.len() as u64;
            *kept = Kept {
                gone,
                ..Kept::default()
            };
        }
        let screen = parser.screen_mut();
        main |= !(was_alternate && screen.alternate_screen());
        if was_alternate || screen.alternate_screen() {
            if !was_alternate {
                kept.up = 0;
            }
            screen.set_scrollback(0);
            continue;
        }
        if !staged {
            screen.set_scrollback(usize::MAX);
        }
        let mut left = screen.scrollback().saturating_sub(usize::from(staged));
        let (rows, cols) = screen.size();
        while left > 0 {
            screen.set_scrollback(left);
            let seen = u16::try_from(left).unwrap_or(rows).min(rows);
            for (y, bytes) in (0..seen).zip(screen.rows_formatted(0, cols)) {
                // Most lines of a flood are plain, and asking for a row's
                // cells one by one costs more than drawing it did.
                kept.push(Line::plain(&bytes, cols).unwrap_or_else(|| {
                    row.clear();
                    push_row(screen, stand, y, cols, &mut row);
                    Line::of(&row)
                }));
            }
            left -= usize::from(seen);
        }
        screen.set_scrollback(0);
    }
    main
}

/// How many bytes of `bytes` to draw at once: one escape sequence, or text
/// up to the next, never cut inside a character.
fn piece_len(bytes: &[u8]) -> usize {
    let ends = |from: usize, last: std::ops::RangeInclusive<u8>| {
        bytes[from..]
            .iter()
            .position(|b| last.contains(b) || *b == 0x1b)
            .map_or(bytes.len(), |n| {
                let at = from + n;
                if bytes[at] == 0x1b { at } else { at + 1 }
            })
    };
    match bytes {
        [0x1b, b'[', ..] => ends(2, 0x40..=0x7e),
        [0x1b, ..] => ends(1, 0x30..=0x7e),
        _ => {
            let text = ends(0, 0x1b..=0x1b);
            if text <= PIECE {
                return text;
            }
            // A character holds at most three bytes after its first.
            (PIECE - 3..=PIECE)
                .rev()
                .find(|at| bytes[*at] & 0xc0 != 0x80)
                .unwrap_or(PIECE)
        }
    }
}

/// The memory terminal on `vt100`.
pub struct Vt100Memory {
    parser: vt100::Parser<Unheld>,
    kept: Kept,
    stand: Stand,
    saved: Saved,
    /// The size the agent was told.
    size: (u16, u16),
    seq: u64,
    rebuilds: u32,
    /// The start of a character or a sequence whose end has not come. `vte`
    /// drops the letter after a character cut between two reads, so it never
    /// sees one; and a cursor save or restore is followed only when whole.
    cut: Vec<u8>,
    /// [`Vt100Memory::end`] as last read, until the main screen changes.
    end: Option<u64>,
    /// Attributes it cannot hold, with how often each was asked for.
    pub lost: BTreeMap<&'static str, u64>,
}

/// Most bytes of a sequence held for its end.
const OPEN_MAX: usize = 32;

/// How many bytes at the end of `bytes` start a character, or a short escape
/// sequence, without ending it.
pub(super) fn cut_len(bytes: &[u8]) -> usize {
    let from = bytes.len().saturating_sub(3);
    let character = (from..bytes.len())
        .find(|&at| {
            std::str::from_utf8(&bytes[at..])
                .is_err_and(|e| e.valid_up_to() == 0 && e.error_len().is_none())
        })
        .map_or(0, |at| bytes.len() - at);
    let Some(at) = bytes.iter().rposition(|b| *b == 0x1b) else {
        return character;
    };
    let ended = match &bytes[at..] {
        [_] => false,
        [_, b'[', rest @ ..] => rest.iter().any(|b| (0x40..=0x7e).contains(b)),
        [_, rest @ ..] => rest.iter().any(|b| (0x30..=0x7e).contains(b)),
        [] => true,
    };
    let open = bytes.len() - at;
    if ended || open > OPEN_MAX {
        character
    } else {
        open
    }
}

/// The screen `vt100` is given for a terminal of `size`.
fn inner((rows, cols): (u16, u16)) -> (u16, u16) {
    (rows.max(MIN_SIDE), cols.max(MIN_SIDE))
}

fn fresh(size: (u16, u16)) -> vt100::Parser<Unheld> {
    let (rows, cols) = inner(size);
    vt100::Parser::new_with_callbacks(rows, cols, STAGE, Unheld::default())
}

fn clamped(rows: u16, cols: u16) -> (u16, u16) {
    (rows.clamp(1, MAX_SIZE.0), cols.clamp(1, MAX_SIZE.1))
}

impl Vt100Memory {
    /// A blank screen of `rows` by `cols`, at most [`MAX_SIZE`].
    #[must_use]
    pub fn new(rows: u16, cols: u16) -> Self {
        let size = clamped(rows, cols);
        Self {
            parser: fresh(size),
            kept: Kept::default(),
            stand: Stand::default(),
            saved: Saved::default(),
            size,
            seq: 1,
            rebuilds: 0,
            cut: Vec::new(),
            end: None,
            lost: BTreeMap::new(),
        }
    }

    /// Counts emoji of several characters as this terminal does.
    pub fn widths(&mut self, widths: Widths) {
        self.stand.widths = widths;
    }

    /// The agent's own cursor, whatever the view shows, and whether it is on
    /// its alternate screen: what an answer needs, without the cells.
    #[must_use]
    pub fn place(&self) -> (Cursor, bool) {
        let screen = self.parser.screen();
        let (y, x) = screen.cursor_position();
        let cursor = Cursor {
            row: y.min(self.size.0 - 1),
            col: x.min(self.size.1 - 1),
            shown: !screen.hide_cursor(),
            ..Cursor::default()
        };
        (cursor, screen.alternate_screen())
    }

    /// Runs `f` on the parser; a panic makes a fresh screen in its place.
    fn run<R>(&mut self, f: impl FnOnce(&mut vt100::Parser<Unheld>) -> R) -> Option<R> {
        let parser = &mut self.parser;
        let out = contained(|| f(parser));
        if out.is_none() {
            self.rebuild();
        }
        out
    }

    /// A blank screen of the current size, on the alternate screen if the
    /// agent was. The kept lines stay, and what was counted.
    fn rebuild(&mut self) {
        let alternate = contained(|| self.parser.screen().alternate_screen()) == Some(true);
        self.rebuilds = self.rebuilds.saturating_add(1);
        self.seq += 1;
        self.end = None;
        self.parser = fresh(self.size);
        self.saved = Saved::default();
        self.cut.clear();
        self.stand.apart();
        if alternate {
            self.parser.process(b"\x1b[?1049h");
        }
    }
}

/// Runs `f` on a parser at ground that holds `parser`'s screen, so bytes of
/// Tiles' own never land inside a sequence or character the agent has half
/// written.
fn aside<R>(parser: &mut vt100::Parser<Unheld>, f: impl FnOnce(&mut vt100::Parser) -> R) -> R {
    let mut at_ground = vt100::Parser::new(MIN_SIDE, MIN_SIDE, 0);
    std::mem::swap(at_ground.screen_mut(), parser.screen_mut());
    // The screen goes back even out of a panic, so the rebuild after it can
    // read which screen the agent was on.
    let out = panic::catch_unwind(AssertUnwindSafe(|| f(&mut at_ground)));
    std::mem::swap(at_ground.screen_mut(), parser.screen_mut());
    out.unwrap_or_else(|fault| panic::resume_unwind(fault))
}

/// After a resize: no scroll region, as in the terminals, and no wide
/// character without its right half in the last column, where `vt100` panics
/// on the next write over it. Both screens, each cursor left in its place.
fn mend_screen(parser: &mut vt100::Parser) {
    let alternate = parser.screen().alternate_screen();
    mend_one(parser);
    parser.process(if alternate {
        b"\x1b[?47l"
    } else {
        b"\x1b[?47h"
    });
    mend_one(parser);
    parser.process(if alternate {
        b"\x1b[?47h"
    } else {
        b"\x1b[?47l"
    });
}

fn mend_one(parser: &mut vt100::Parser) {
    let (rows, cols) = parser.screen().size();
    let (y, x) = parser.screen().cursor_position();
    // With the whole screen as its region, a cursor move names the same row
    // whether or not the agent asked for moves relative to the region.
    let mut bytes = b"\x1b[r".to_vec();
    for row in 0..rows {
        let cut = parser.screen().cell(row, cols - 1);
        if cut.is_some_and(vt100::Cell::is_wide) {
            // A blank put in the last column pushes the cut half off the
            // row; erasing or writing over it is what panics.
            bytes.extend(format!("\x1b[{};{cols}H\x1b[@", row + 1).bytes());
        }
    }
    bytes.extend(format!("\x1b[{};{}H", y + 1, x.min(cols - 1) + 1).bytes());
    parser.process(&bytes);
}

fn colour(c: vt100::Color) -> Colour {
    match c {
        vt100::Color::Default => Colour::Default,
        vt100::Color::Idx(i) => Colour::Idx(i),
        vt100::Color::Rgb(r, g, b) => Colour::Rgb(r, g, b),
    }
}

fn style(cell: &vt100::Cell) -> Style {
    let mut attrs = 0;
    for (on, bit) in [
        (cell.bold(), BOLD),
        (cell.dim(), DIM),
        (cell.italic(), ITALIC),
        (cell.underline(), UNDERLINE),
        (cell.inverse(), INVERSE),
    ] {
        if on {
            attrs |= bit;
        }
    }
    Style {
        fg: colour(cell.fgcolor()),
        bg: colour(cell.bgcolor()),
        attrs,
        underline: if cell.underline() {
            Underline::Single
        } else {
            Underline::None
        },
        ..Style::default()
    }
}

/// One cell, cleaned. A space is the blank it looks like.
fn cell_of(cell: &vt100::Cell, stand: &Stand) -> Cell {
    let mut out = Cell {
        style: style(cell),
        ..Cell::default()
    };
    if cell.is_wide_continuation() {
        out.width = 0;
        return out;
    }
    // Most of a screen is blank, and reading a cell's text costs a check of
    // its UTF-8.
    if !cell.has_contents() {
        return out;
    }
    let text = cell.contents();
    match text.as_bytes() {
        b" " => return out,
        [b'!'..=b'~'] => {
            out.text = Text::new(text);
            return out;
        }
        _ => {}
    }
    let first = text.chars().next();
    let full = first.and_then(|c| Some([stand.shows(c)?, &text[c.len_utf8()..]].concat()));
    let text = full.as_deref().unwrap_or(text);
    // The base character first: a cell whose base goes is blank, so its
    // marks never join the cell before it.
    if !text.starts_with(printable) {
        return out;
    }
    if cell.is_wide() {
        out.width = 2;
    }
    if text.chars().all(printable) {
        out.text = Text::new(text);
    } else {
        let clean: String = text.chars().filter(|c| printable(*c)).collect();
        out.text = Text::new(&clean);
    }
    out
}

/// The `cols` cells of row `y` of the view, each half of a wide character
/// whose other half is gone left blank.
fn push_row(screen: &vt100::Screen, stand: &Stand, y: u16, cols: u16, out: &mut Vec<Cell>) {
    let start = out.len();
    out.extend((0..cols).map(|x| {
        screen
            .cell(y, x)
            .map_or_else(Cell::default, |c| cell_of(c, stand))
    }));
    let row = &mut out[start..];
    for x in 0..row.len() {
        match row[x].width {
            2 if row.get(x + 1).is_none_or(|c| c.width != 0) => {
                row[x].text = Text::default();
                row[x].width = 1;
            }
            // The left half was mended first, so it says whether it stands.
            0 if x == 0 || row[x - 1].width != 2 => row[x].width = 1,
            // vt100 leaves the right half on the default colours.
            0 => row[x].style = row[x - 1].style,
            _ => {}
        }
    }
}

/// `rows` with their short block rows written whole, as [`Memory::grid`]'s.
fn whole_rows(rows: &[Vec<Cell>], cols: usize) -> Vec<Vec<Cell>> {
    let mut cells = rows.concat();
    short::expand(&mut cells, cols);
    cells.chunks(cols).map(<[Cell]>::to_vec).collect()
}

impl Memory for Vt100Memory {
    fn feed(&mut self, drawing: &[u8]) {
        if drawing.is_empty() {
            return;
        }
        self.seq += 1;
        let joined;
        let mut bytes = drawing;
        if !self.cut.is_empty() {
            self.cut.extend_from_slice(drawing);
            joined = std::mem::take(&mut self.cut);
            bytes = &joined;
        }
        let (whole, cut) = bytes.split_at(bytes.len() - cut_len(bytes));
        self.cut = cut.to_vec();
        let (parser, kept, stand, saved) = (
            &mut self.parser,
            &mut self.kept,
            &mut self.stand,
            &mut self.saved,
        );
        match contained(|| draw(parser, kept, stand, saved, whole)) {
            Some(false) => {}
            Some(true) => self.end = None,
            None => self.rebuild(),
        }
        for (name, n) in std::mem::take(&mut self.parser.callbacks_mut().lost) {
            *self.lost.entry(name).or_default() += n;
        }
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        let size = clamped(rows, cols);
        if size == self.size {
            return;
        }
        self.size = size;
        self.seq += 1;
        self.end = None;
        let (rows, cols) = inner(size);
        self.run(|parser| {
            aside(parser, |parser| {
                parser.screen_mut().set_size(rows, cols);
                mend_screen(parser);
            });
        });
    }

    fn scroll(&mut self, lines: i32) {
        if self.parser.screen().alternate_screen() {
            return;
        }
        let was = self.kept.up;
        let by = usize::try_from(lines.unsigned_abs()).unwrap_or(usize::MAX);
        self.kept.up = if lines < 0 {
            was.saturating_sub(by)
        } else {
            was.saturating_add(by).min(self.kept.lines.len())
        };
        if self.kept.up != was {
            self.seq += 1;
        }
    }

    fn grid(&mut self, out: &mut Grid) {
        if self.fill(out).is_none() {
            // The rebuilt screen is blank, so this fill has nothing in it to
            // panic on; if it does all the same, the cells are set by hand.
            if self.fill(out).is_none() {
                let (rows, cols) = self.size;
                (out.rows, out.cols) = self.size;
                out.cells.clear();
                out.cells
                    .resize(usize::from(rows) * usize::from(cols), Cell::default());
                (out.cursor.row, out.cursor.col, out.cursor.shown) = (0, 0, false);
                (out.alternate, out.kept, out.up) = (false, 0, 0);
            }
        }
        short::expand(&mut out.cells, usize::from(out.cols));
        out.links.clear();
        out.seq = self.seq;
    }

    fn tail(&mut self, max: u16) -> Vec<Vec<Cell>> {
        self.rows_from(0, max).1
    }

    fn rebuilds(&self) -> u32 {
        self.rebuilds
    }
}

impl Vt100Memory {
    /// [`Memory::tail`] from the screen's row `first` on, with the number of
    /// the first row's line, by [`lines`](Self::lines)' count.
    fn rows_from(&mut self, first: u16, max: u16) -> (u64, Vec<Vec<Cell>>) {
        let (rows, cols) = self.size;
        let lines = self.lines();
        let stand = std::mem::take(&mut self.stand);
        let tail = self
            .run(|parser| {
                aside(parser, |parser| {
                    let alternate = parser.screen().alternate_screen();
                    if alternate {
                        parser.process(b"\x1b[?47l");
                    }
                    let screen = parser.screen();
                    let last = screen.cursor_position().0;
                    let mut out: Vec<Vec<Cell>> = (first..=last)
                        .map(|y| {
                            let mut row = Vec::with_capacity(usize::from(cols));
                            push_row(screen, &stand, y, cols, &mut row);
                            row
                        })
                        .collect();
                    if alternate {
                        parser.process(b"\x1b[?47h");
                    }
                    // The cursor's own row is where the prompt comes, unless
                    // the agent wrote on it. Blank rows above it are its own.
                    let blank = |r: &Vec<Cell>| r.iter().all(|c| c.text.is_blank());
                    if out.last().is_some_and(blank) {
                        out.pop();
                    }
                    if out.iter().all(blank) {
                        out.clear();
                    }
                    // The inner screen may hold a row more than the terminal.
                    let keep = usize::from(max.min(rows)).min(out.len());
                    let skipped = out.len() - keep;
                    (u64::from(first) + skipped as u64, out.split_off(skipped))
                })
            })
            .map(|(at, rows)| (lines + at, whole_rows(&rows, usize::from(cols))))
            .unwrap_or_default();
        self.stand = stand;
        tail
    }

    /// [`Memory::tail`], with the number of its first row's line, by
    /// [`lines`](Self::lines)' count.
    pub fn numbered_tail(&mut self, max: u16) -> (u64, Vec<Vec<Cell>>) {
        self.rows_from(0, max)
    }

    /// The number of the line under the main screen's lowest row with text,
    /// by [`lines`](Self::lines)' count, on whichever screen the agent is:
    /// where what it writes on its main screen from now on begins.
    pub fn end(&mut self) -> u64 {
        if let Some(end) = self.end {
            return end;
        }
        let below = |screen: &vt100::Screen| {
            let (rows, cols) = screen.size();
            let text = |y| {
                (0..cols).any(|x| {
                    screen
                        .cell(y, x)
                        .is_some_and(|c| !c.contents().trim().is_empty())
                })
            };
            (0..rows).rev().find(|&y| text(y)).map_or(0, |y| y + 1)
        };
        let below = if self.parser.screen().alternate_screen() {
            self.run(|parser| {
                aside(parser, |parser| {
                    parser.process(b"\x1b[?47l");
                    let below = below(parser.screen());
                    parser.process(b"\x1b[?47h");
                    below
                })
            })
            .unwrap_or(0)
        } else {
            below(self.parser.screen())
        };
        let end = self.lines() + u64::from(below);
        self.end = Some(end);
        end
    }

    /// The main screen's rows from line `line` on, by
    /// [`lines`](Self::lines)' count, as [`Memory::tail`] gives them: at
    /// most the screen's, none above it; with the number of the first one's
    /// line.
    pub fn since(&mut self, line: u64, max: u16) -> (u64, Vec<Vec<Cell>>) {
        let first = line.saturating_sub(self.lines());
        let first = u16::try_from(first).unwrap_or(u16::MAX);
        self.rows_from(first, max)
    }

    /// How many lines have left the main screen since it began: the number
    /// the next one gets.
    #[must_use]
    pub fn lines(&self) -> u64 {
        self.kept.gone + self.kept.lines.len() as u64
    }

    /// How many lines are kept above the main screen now: [`KEPT`] at most.
    #[must_use]
    pub fn kept(&self) -> usize {
        self.kept.lines.len()
    }

    /// The `count` lines that left the main screen before line `end`, by
    /// [`lines`](Self::lines)' count, as rows of the screen's width: blank
    /// where a line is no longer kept.
    #[must_use]
    pub fn above(&self, end: u64, count: u16) -> Vec<Cell> {
        let cols = self.size.1;
        let mut out = Vec::with_capacity(usize::from(count) * usize::from(cols));
        for n in end.saturating_sub(u64::from(count))..end {
            let at = n
                .checked_sub(self.kept.gone)
                .and_then(|i| usize::try_from(i).ok());
            match at.and_then(|i| self.kept.lines.get(i)) {
                Some(line) => line.push(cols, &mut out),
                None => out.resize(out.len() + usize::from(cols), Cell::default()),
            }
        }
        let missing = usize::from(count) * usize::from(cols) - out.len();
        out.splice(0..0, std::iter::repeat_n(Cell::default(), missing));
        out
    }

    /// The agent's own screen into `out`, however far up the view is.
    pub fn screen(&mut self, out: &mut Grid) {
        let up = std::mem::take(&mut self.kept.up);
        self.grid(out);
        self.kept.up = up;
    }

    /// Fills `out` from the screen; `None` if the screen had to be made
    /// again.
    fn fill(&mut self, out: &mut Grid) -> Option<()> {
        let (rows, cols) = self.size;
        let (parser, kept, stand) = (&self.parser, &self.kept, &self.stand);
        let filled = contained(|| {
            let screen = parser.screen();
            let alternate = screen.alternate_screen();
            let (held, up) = if alternate {
                (0, 0)
            } else {
                (kept.lines.len(), kept.up)
            };
            let (y, x) = screen.cursor_position();
            // A one-row terminal on a two-row screen shows the cursor's row.
            let top = if up == 0 && y >= rows {
                y - rows + 1
            } else {
                0
            };
            out.rows = rows;
            out.cols = cols;
            out.cells.clear();
            out.cells.reserve(usize::from(rows) * usize::from(cols));
            let above = u16::try_from(up).unwrap_or(rows).min(rows);
            for line in kept.lines.range(held - up..).take(usize::from(above)) {
                line.push(cols, &mut out.cells);
            }
            for row in top..top + (rows - above) {
                push_row(screen, stand, row, cols, &mut out.cells);
            }
            let y = usize::from(y - top).saturating_add(up);
            let seen = y < usize::from(rows);
            out.cursor.row = u16::try_from(y).unwrap_or(u16::MAX).min(rows - 1);
            out.cursor.col = x.min(cols - 1);
            out.cursor.shown = seen && !screen.hide_cursor();
            out.alternate = alternate;
            out.kept = u32::try_from(held).unwrap_or(u32::MAX);
            out.up = u32::try_from(up).unwrap_or(u32::MAX);
        });
        if filled.is_none() {
            self.rebuild();
        }
        filled
    }
}

#[cfg(test)]
#[path = "resize_tests.rs"]
mod resize_tests;
#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
