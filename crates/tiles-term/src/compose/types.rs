//! The four frozen types every part of the invisible screen meets on:
//! [`Grid`], [`Frame`], [`BandSink`] and the log's [`Rec`]. Plain data: no
//! memory terminal's own type and no picture protocol crosses this file.

use std::time::Duration;

/// A cell colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Colour {
    /// The terminal's own.
    #[default]
    Default,
    /// One of the 256.
    Idx(u8),
    /// A colour by its channels.
    Rgb(u8, u8, u8),
}

/// Bold.
pub const BOLD: u16 = 1;
/// Dim.
pub const DIM: u16 = 2;
/// Italic.
pub const ITALIC: u16 = 4;
/// Underlined.
pub const UNDERLINE: u16 = 8;
/// Inverse.
pub const INVERSE: u16 = 16;
/// Struck through. Set by no memory terminal tonight.
pub const STRIKE: u16 = 32;
/// Overlined. Set by no memory terminal tonight.
pub const OVERLINE: u16 = 64;
/// Blinking. Set by no memory terminal tonight.
pub const BLINK: u16 = 128;

/// How a cell is underlined.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Underline {
    /// Not.
    #[default]
    None,
    /// One line, also when a style is not known.
    Single,
    /// Two lines.
    Double,
    /// A wave.
    Curly,
    /// Dots.
    Dotted,
    /// Dashes.
    Dashed,
}

/// A cell's look.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    /// Foreground.
    pub fg: Colour,
    /// Background.
    pub bg: Colour,
    /// [`BOLD`] to [`BLINK`].
    pub attrs: u16,
    /// [`Underline::Single`] when [`UNDERLINE`] is set and no style is known.
    pub underline: Underline,
    /// The underline's colour.
    pub underline_colour: Colour,
    /// 0 for none, else one more than the place in [`Grid::links`].
    pub link: u16,
}

/// Most bytes one cell's text holds.
pub const TEXT_MAX: usize = 23;

/// One cell's text, inline, at most [`TEXT_MAX`] bytes of UTF-8 (`vt100`
/// holds 22).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Text {
    len: u8,
    bytes: [u8; TEXT_MAX],
}

impl Default for Text {
    fn default() -> Self {
        Self {
            len: 0,
            bytes: [0; TEXT_MAX],
        }
    }
}

impl std::fmt::Debug for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}", self.as_str())
    }
}

impl Text {
    /// `text`, cut at the last whole character that fits. It is not cleaned:
    /// the memory terminal drops what no cell may hold ([`printable`]).
    #[must_use]
    pub fn new(text: &str) -> Self {
        let mut out = Self::default();
        for c in text.chars() {
            if !out.push(c) {
                break;
            }
        }
        out
    }

    /// Adds `c`; `false`, and unchanged, when it does not fit.
    pub fn push(&mut self, c: char) -> bool {
        let at = usize::from(self.len);
        let Some(room) = self.bytes.get_mut(at..at + c.len_utf8()) else {
            return false;
        };
        c.encode_utf8(room);
        self.len += u8::try_from(c.len_utf8()).unwrap_or(0);
        true
    }

    /// The text; empty for a blank cell.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..usize::from(self.len)]).unwrap_or("")
    }

    /// Whether the text is `text`, which is not empty: as `as_str() == text`,
    /// with no check that the bytes are UTF-8.
    #[must_use]
    pub fn is(&self, text: &str) -> bool {
        debug_assert_ne!(text, "");
        &self.bytes[..usize::from(self.len)] == text.as_bytes()
    }

    /// Whether the cell is blank: no text, or one space.
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.len == 0 || (self.len == 1 && self.bytes[0] == b' ')
    }
}

/// Whether `c` may be a cell's text: no control, no bidi or invisible format
/// character Tiles refuses elsewhere, and never the kitty placeholder, which
/// would show a picture by its id.
#[must_use]
pub fn printable(c: char) -> bool {
    c != crate::kitty::PLACEHOLDER && (c == '\u{200d}' || !tiles_intent::text::is_unsafe_char(c))
}

/// One cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    /// Empty for a blank. One blank has one form: a memory terminal writes a
    /// lone space as empty text.
    pub text: Text,
    /// Its look.
    pub style: Style,
    /// 1, 2 for wide, or 0 for the right half of a wide cell.
    pub width: u8,
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank(Colour::Default)
    }
}

impl Cell {
    /// An empty cell on `bg`.
    #[must_use]
    pub fn blank(bg: Colour) -> Self {
        Self {
            text: Text::default(),
            style: Style {
                bg,
                ..Style::default()
            },
            width: 1,
        }
    }
}

/// The cursor's shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CursorShape {
    /// The terminal's own.
    #[default]
    Default,
    /// A block.
    Block,
    /// A line under the cell.
    Underline,
    /// A line left of the cell.
    Bar,
}

/// The cursor.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Cursor {
    /// Its row.
    pub row: u16,
    /// Its column.
    pub col: u16,
    /// Whether it shows.
    pub shown: bool,
    /// Its shape.
    pub shape: CursorShape,
    /// Whether it blinks.
    pub blink: bool,
    /// The agent's `OSC 12`.
    pub colour: Option<(u8, u8, u8)>,
}

/// The agent's screen as plain data.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Grid {
    /// Rows.
    pub rows: u16,
    /// Columns.
    pub cols: u16,
    /// `rows * cols` cells, row by row.
    pub cells: Vec<Cell>,
    /// The cursor, inside the screen.
    pub cursor: Cursor,
    /// The agent is on its alternate screen.
    pub alternate: bool,
    /// Lines held above the screen; 0 on the alternate screen.
    pub kept: u32,
    /// How far the view is scrolled up; 0 is live.
    pub up: u32,
    /// `OSC 8` targets, cleaned; empty tonight.
    pub links: Vec<String>,
    /// The agent is inside its own synchronized update.
    pub in_update: bool,
    /// Grows on every change.
    pub seq: u64,
}

impl Grid {
    /// A blank screen.
    #[must_use]
    pub fn blank(rows: u16, cols: u16) -> Self {
        Self {
            rows,
            cols,
            cells: vec![Cell::default(); usize::from(rows) * usize::from(cols)],
            ..Self::default()
        }
    }

    /// Row `y`; empty when there is none.
    #[must_use]
    pub fn row(&self, y: u16) -> &[Cell] {
        row(&self.cells, self.cols, y)
    }

    /// Row `y` as one character a column, as [`crate::block::find`] reads it.
    #[must_use]
    pub fn chars(&self, y: u16) -> Vec<char> {
        chars(self.row(y))
    }
}

fn row(cells: &[Cell], cols: u16, y: u16) -> &[Cell] {
    let w = usize::from(cols);
    let at = usize::from(y) * w;
    cells.get(at..at + w).unwrap_or_default()
}

/// Cells as one character a column: a space for a blank or the right half of
/// a wide cell, NUL for a cell of several characters.
#[must_use]
pub fn chars(cells: &[Cell]) -> Vec<char> {
    cells
        .iter()
        .map(|c| {
            let mut chars = c.text.as_str().chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) if c.width != 0 => ch,
                (Some(_), Some(_)) => '\0',
                _ => ' ',
            }
        })
        .collect()
}

/// The memory terminal behind [`Grid`].
pub trait Memory {
    /// Draws what the router passed as drawing. A sequence arrives whole and
    /// on its own (`CSI 3 J` can be told by equality); text may be cut
    /// inside a character.
    fn feed(&mut self, drawing: &[u8]);
    /// Follows the terminal's size.
    fn resize(&mut self, rows: u16, cols: u16);
    /// Scrolls the view, up first, clamped.
    fn scroll(&mut self, lines: i32);
    /// Writes the screen into `out`. Never panics: on a caught panic it
    /// rebuilds and returns a blank screen.
    fn grid(&mut self, out: &mut Grid);
    /// Main-screen rows down to the cursor, for the print at exit.
    fn tail(&mut self, max: u16) -> Vec<Vec<Cell>>;
    /// Times it was made again after a panic.
    fn rebuilds(&self) -> u32;
}

/// A card this session's server made, by its id.
pub type CardId = u32;

/// The card `id` names, as its block's token writes it: six hex digits,
/// every one of them kept, so two cards are never one. The picture a
/// terminal shows it by is the sink's to name (ADR-130).
#[must_use]
pub fn card_id(id: &str) -> Option<CardId> {
    u32::from_str_radix(id, 16)
        .ok()
        .filter(|n| *n <= 0x00ff_ffff)
}

/// The ids a session's log may have recorded card `id` under: [`card_id`]'s,
/// then the one folded by `kitty::image_id` that logs made before
/// ADR-130 recorded, so those replay as they were.
pub fn logged_ids(id: &str) -> impl Iterator<Item = CardId> {
    let folded = u64::from_str_radix(id, 16).ok().map(crate::kitty::image_id);
    card_id(id).into_iter().chain(folded)
}

/// A rectangle of one card on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Band {
    /// The card.
    pub card: CardId,
    /// Its top row on screen.
    pub row: u16,
    /// Its left column on screen.
    pub col: u16,
    /// Rows covered on screen.
    pub rows: u16,
    /// Columns covered on screen.
    pub cols: u16,
    /// The first card row shown, from 0: more for a clipped block.
    pub first: u16,
    /// The whole card's rows.
    pub card_rows: u16,
    /// The whole card's columns.
    pub card_cols: u16,
    /// The engine's entrance frame shown, its number from 0; frame 0 is
    /// blank and never shown, so a reveal starts at 1.
    pub step: u8,
    /// The last frame's number: `step == steps` is the settled card.
    pub steps: u8,
    /// The colour it sits on.
    pub surround: Colour,
}

/// What the real terminal must show.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Frame {
    /// Rows.
    pub rows: u16,
    /// Columns.
    pub cols: u16,
    /// The text layer.
    pub cells: Vec<Cell>,
    /// The cursor.
    pub cursor: Cursor,
    /// The cards, top to bottom.
    pub bands: Vec<Band>,
    /// A block is being typed; the conversation is still.
    pub held: bool,
    /// An entrance or a stall runs: when the next frame is due, on the clock
    /// `compose` was given.
    pub next: Option<Duration>,
}

impl Frame {
    /// Row `y`; empty when there is none.
    #[must_use]
    pub fn row(&self, y: u16) -> &[Cell] {
        row(&self.cells, self.cols, y)
    }
}

/// The cards' pictures.
pub trait Art {
    /// Card rows `first` to `first + count` of the engine's entrance frame
    /// `step` as PNG, the settled card for a step at or past its last
    /// (`u8::MAX` always is). `count` is clamped to the card.
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>>;
    /// Columns and rows.
    fn size(&mut self, card: CardId) -> Option<(u16, u16)>;
    /// Card `card` as lines of text, for a terminal that shows no picture:
    /// its title and where it is, one line wrapped (ADR-244). Empty where
    /// none can be had.
    fn text(&mut self, _card: CardId) -> Vec<String> {
        Vec::new()
    }
    /// Engine frames of card `card`'s own entrance, the settled one
    /// included, where it has a count of its own: a dashboard's is longer
    /// than one card's, its cards staggered. `None` for the session's.
    fn frames(&mut self, _card: CardId) -> Option<u16> {
        None
    }
    /// The rows [`Art::png`] gives, as pixels, for a protocol that sends
    /// pixels: `None` where none can be had.
    fn rgba(
        &mut self,
        card: CardId,
        step: u8,
        first: u16,
        count: u16,
    ) -> Option<crate::image::Rgba> {
        let _ = (card, step, first, count);
        None
    }
    /// [`Art::rgba`]'s pixels for another thread to have: fetched where that
    /// is cheap, read and decoded by whoever calls the source (ADR-144).
    /// Here they are had at once.
    fn source(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Source> {
        let img = self.rgba(card, step, first, count)?;
        Some(Box::new(move || Some(img)))
    }
    /// [`Art::png`]'s bytes for another thread to make, the same bytes:
    /// what is cheap had now (which file, which rows), the reading,
    /// decoding, cutting and encoding left to whoever calls the work
    /// (ADR-199). Here they are had at once.
    fn png_work(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Work> {
        let png = self.png(card, step, first, count)?;
        Some(Box::new(move || Some(png)))
    }
}

/// Pixels any thread can have: see [`Art::source`].
pub type Source = Box<dyn FnOnce() -> Option<crate::image::Rgba> + Send>;

/// A picture's making, for any thread: its sixel, or none.
pub type Work = Box<dyn FnOnce() -> Option<Vec<u8>> + Send>;

/// One picture protocol.
pub trait BandSink {
    /// Its name.
    fn name(&self) -> &'static str;
    /// Entrance steps this terminal can show before the settled card; 0 for
    /// one frame. The scene picks that many of the frames between the blank
    /// first and the settled last.
    fn steps(&self) -> u8;
    /// Whether a step of its entrance is a few bytes, a frame named or a
    /// picture placed, where the reveal and the settled card write the
    /// card's cells: a terminal slow to read takes those two later than a
    /// step.
    fn light_steps(&self) -> bool {
        false
    }
    /// Whether each step writes a whole picture, as the reveal does: the
    /// terminal shows the step before until the write of a frame that
    /// writes a step's picture, or the reveal's, lands, so the time that
    /// frame took to make and to land puts the entrance of each card it
    /// wrote such a picture of back by as much, the settled card too, and
    /// every other entrance begun as far as it ran past its next step
    /// ([`BandSink::wrote`]); a loop woken late is no loop away (ADR-114,
    /// ADR-144).
    fn whole_late(&self) -> bool {
        false
    }
    /// Whether this sink fades a settled card in by itself, one step of the
    /// page's colour a screen refresh, and needs no engine frame a step.
    fn fades(&self) -> bool {
        false
    }
    /// The terminal's default background is this now: its theme changed.
    fn page(&mut self, _background: (u8, u8, u8)) {}
    /// The screen's rows and columns, and one cell in pixels where known,
    /// told before each frame.
    fn screen(&mut self, _rows: u16, _cols: u16, _cell: Option<(u16, u16)>) {}
    /// Whether a hover bubble can be placed over this sink's cards: a
    /// kitty picture at a cell with pixel offsets, above the card
    /// ([`super::bubble`], ADR-173).
    fn bubbles(&self) -> bool {
        false
    }
    /// Whether this sink's pictures go only where text is written over
    /// them: then the encoder writes again every cell a band left.
    fn erased_by_text(&self) -> bool {
        false
    }
    /// The cells that pictures the last draw deleted leave with no picture
    /// over them, a span a row: row, first column, end. A terminal that
    /// keeps a picture a cell (xterm.js) shows a deleted one's cells as a
    /// pattern until text is written there, so the encoder writes them
    /// again, as the screen stands, in the same update and before the
    /// draw's pictures. None where the terminal drops a deleted picture.
    fn bare(&mut self) -> Vec<(u16, u16, u16)> {
        Vec::new()
    }
    /// The card exists: the tool returned. Upload ahead, outside any frame,
    /// after the alternate screen is taken. Called once a card, and again
    /// after the card was drawn anew.
    fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>);
    /// What the last [`BandSink::prepare`] left to send after what it wrote:
    /// a card's entrance frames between main's at 60 fps (ADR-104), sent
    /// while no frame is due and never once the card shows.
    fn later(&mut self) -> Vec<u8> {
        Vec::new()
    }
    /// Row `row` of `band`, from 0, where this protocol draws by text: the
    /// foreground and placeholder characters only, 3 a cell, no SGR, for
    /// `band.cols` cells on `band.surround`. Then the encoder writes it and
    /// [`BandSink::draw`] writes no picture for it.
    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)>;
    /// Inside the frame's update, after the text, before the cursor.
    fn draw(&mut self, prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>);
    /// The loop's clock, told before each frame and each [`BandSink::prepare`].
    fn at(&mut self, now: Duration) {
        let _ = now;
    }
    /// Whether a picture waits to be made, ahead so that the step that
    /// writes it is only a write (ADR-114), or owed by a frame (ADR-144):
    /// `Some(true)` where a frame owes it or the next step of its entrance
    /// writes it, `Some(false)` a later one's.
    fn making(&self) -> Option<bool> {
        None
    }
    /// The making of the first picture [`BandSink::making`] names, for any
    /// thread to run, and its key for [`BandSink::made`] (ADR-144). `ground`
    /// is the colour most of the screen is on: where a card not yet shown
    /// will likely sit.
    fn ahead(&mut self, art: &mut dyn Art, ground: Colour) -> Option<(u64, Work)> {
        let _ = (art, ground);
        None
    }
    /// The making keyed `key` took `make`, before [`BandSink::made`] is
    /// told what it gave.
    fn took(&mut self, key: u64, make: Duration) {
        let _ = (key, make);
    }
    /// What the making keyed `key` gave. `true` where a band on screen has
    /// its picture now, and a frame writes it.
    fn made(&mut self, key: u64, bytes: Option<Vec<u8>>) -> bool {
        let _ = (key, bytes);
        false
    }
    /// Whether a frame leaves a band whose picture is not made yet for a
    /// later frame, its text written now (ADR-144), where it would make the
    /// picture before its write.
    fn owing(&mut self, on: bool) {
        let _ = on;
    }
    /// The cards on screen whose picture a frame owes.
    fn owed(&self) -> Vec<CardId> {
        Vec::new()
    }
    /// The cards a new picture of which was written since this was last
    /// asked: a step's, the reveal's, the settled card's or a new cut's,
    /// not the one last written of it sent again where its card moved.
    fn wrote(&mut self) -> Vec<CardId> {
        Vec::new()
    }
    /// What goes before the frame at the clock's time, outside its update:
    /// replaced pictures whose time is up, which a slow terminal then reads
    /// before the frame's own pictures.
    fn expired(&mut self, out: &mut Vec<u8>) {
        let _ = out;
    }
    /// The terminal took the last frame's bytes in by `at`, on the loop's
    /// clock: a slow one reads a frame well after it was made.
    fn landed(&mut self, at: Duration) {
        let _ = at;
    }
    /// Whether a picture is still to be taken away though no frame changes:
    /// the loop calls for one more frame 50 ms later.
    fn pending(&self) -> bool {
        false
    }
    /// When the loop owes the sink that draw: `tick`, 50 ms after the last
    /// frame, unless a picture's own time comes sooner or later; `None`
    /// while nothing is owed.
    fn wake(&self, tick: Duration) -> Option<Duration> {
        self.pending().then_some(tick)
    }
    /// Whether a replaced picture waits to be taken away: no picture goes
    /// up between two frames meanwhile, since a slow terminal reads that
    /// delete only after it.
    fn going(&self) -> bool {
        false
    }
    /// When every replaced picture on screen may be taken away; `None`
    /// when none waits. A heavy frame made before then waits for it, since
    /// a slow terminal would read their deletes only after it.
    fn holds(&self) -> Option<Duration> {
        None
    }
    /// A frame kept for [`BandSink::holds`] is written now: the pictures
    /// its draw takes away that may go by now go first.
    fn freed(&mut self, out: &mut Vec<u8>) {
        let _ = out;
    }
    /// The screen was cleared, by the encoder's own whole repaint: called
    /// by the encoder only.
    fn reset(&mut self, out: &mut Vec<u8>);
    /// Deletes every picture this sink made.
    fn leave(&mut self, out: &mut Vec<u8>);
}

/// A log's first line.
pub const LOG_HEAD: &[u8] = b"TILESLOG 1\n";

/// One record of a log. The file is [`LOG_HEAD`], then records: kind as one
/// byte, microseconds since the start as `u64` little-endian, length as `u32`
/// little-endian, and that many bytes. Mode 0600; it never leaves the
/// machine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rec<'a> {
    /// `f`: what the terminal answered at start, as JSON.
    Facts(&'a [u8]),
    /// `o`: one read from the agent's pty.
    Out(&'a [u8]),
    /// `i`: bytes Tiles wrote to the agent, keys and answers.
    In(&'a [u8]),
    /// `r`: the terminal's new size.
    Resize {
        /// Rows.
        rows: u16,
        /// Columns.
        cols: u16,
    },
    /// `c`: a card became known; no pixels.
    Card {
        /// The card.
        id: CardId,
        /// Columns.
        cols: u16,
        /// Rows.
        rows: u16,
    },
    /// `x`: the agent exited.
    Exit(i32),
}
