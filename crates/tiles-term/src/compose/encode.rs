//! Composed frames as terminal bytes: the one place the invisible screen's
//! text is drawn from. Its grammar is closed: cursor moves (`CUP`, `CHA`),
//! SGR from a fixed set, cleaned cell text, placeholder cells, the cursor
//! shown or hidden, autowrap off, one clear, and the `2026` pair around a
//! frame. No line feed is ever part of a frame.

use std::collections::VecDeque;
use std::ops::Range;

use crate::diacritics::DIACRITICS;
use crate::kitty;

use super::bubble::Layer;
use super::types::{
    Art, BLINK, BOLD, Band, BandSink, CardId, Cell, Colour, DIM, Frame, INVERSE, ITALIC, OVERLINE,
    STRIKE, Style, Text, UNDERLINE, Underline, printable,
};

/// Unchanged cells between two changed ones written again rather than
/// stepped over with a cursor move.
const GAP: usize = 5;

/// The colours and attributes the terminal draws with. Links and underline
/// styles are not in it: a cell that differs only there needs no SGR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Pen {
    fg: Colour,
    bg: Colour,
    attrs: u16,
}

impl Pen {
    fn of(style: Style) -> Self {
        let mut attrs = style.attrs;
        // Every style of underline is drawn as one line.
        if style.underline != Underline::None {
            attrs |= UNDERLINE;
        }
        Self {
            fg: style.fg,
            bg: style.bg,
            attrs,
        }
    }
}

fn number(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(n.to_string().as_bytes());
}

fn cup(out: &mut Vec<u8>, y: u16, x: u16) {
    out.extend_from_slice(b"\x1b[");
    number(out, u32::from(y) + 1);
    out.push(b';');
    number(out, u32::from(x) + 1);
    out.push(b'H');
}

fn cha(out: &mut Vec<u8>, x: u16) {
    out.extend_from_slice(b"\x1b[");
    number(out, u32::from(x) + 1);
    out.push(b'G');
}

fn colour(out: &mut Vec<u8>, c: Colour, base: u32) {
    match c {
        Colour::Default => number(out, base + 9),
        Colour::Idx(i) if i < 8 => number(out, base + u32::from(i)),
        Colour::Idx(i) if i < 16 => number(out, base + 52 + u32::from(i)),
        Colour::Idx(i) => {
            number(out, base + 8);
            out.extend_from_slice(b";5;");
            number(out, u32::from(i));
        }
        Colour::Rgb(r, g, b) => {
            number(out, base + 8);
            out.extend_from_slice(b";2");
            for v in [r, g, b] {
                out.push(b';');
                number(out, u32::from(v));
            }
        }
    }
}

/// The SGR that turns `from` into `to`, nothing when they agree.
fn sgr(out: &mut Vec<u8>, from: Pen, to: Pen) {
    if from == to {
        return;
    }
    out.extend_from_slice(b"\x1b[");
    let mut from = from;
    let mut first = true;
    let mut sep = |out: &mut Vec<u8>| {
        if !std::mem::take(&mut first) {
            out.push(b';');
        }
    };
    if from.attrs & !to.attrs != 0 {
        sep(out);
        out.push(b'0');
        from = Pen::default();
    }
    for (bit, code) in [
        (BOLD, 1),
        (DIM, 2),
        (ITALIC, 3),
        (UNDERLINE, 4),
        (BLINK, 5),
        (INVERSE, 7),
        (STRIKE, 9),
        (OVERLINE, 53),
    ] {
        if to.attrs & bit != 0 && from.attrs & bit == 0 {
            sep(out);
            number(out, code);
        }
    }
    if from.fg != to.fg {
        sep(out);
        colour(out, to.fg, 30);
    }
    if from.bg != to.bg {
        sep(out);
        colour(out, to.bg, 40);
    }
    out.push(b'm');
}

/// Whether `c` joins the cell before it: such a character never starts a
/// cell, least of all beside a placeholder, whose place it would change.
fn joins(c: char) -> bool {
    matches!(c, '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
        || (c >= '\u{300}' && DIACRITICS.binary_search(&c).is_ok())
        || matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}')
}

/// Whether `c` is a skin tone, which a terminal joins to the emoji before
/// it, wherever the cursor was moved between them.
fn tone(c: char) -> bool {
    matches!(c, '\u{1f3fb}'..='\u{1f3ff}')
}

/// Whether terminals disagree on how many columns the text takes: an emoji,
/// or what a variation selector or a joiner makes one.
fn doubtful(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{200d}' | '\u{fe0f}') || c >= '\u{1f000}')
}

/// How many columns past its own a terminal may draw the cell over: one for
/// an emoji it makes two wide, two for each character it does not join.
fn spill(cell: &Cell) -> usize {
    let text = cell.text.as_str();
    match cell.width {
        1 if doubtful(text) => 1,
        // Each character a joiner joins, and a skin tone, may stand apart.
        2 => {
            2 * text
                .chars()
                .filter(|c| *c == '\u{200d}' || tone(*c))
                .count()
        }
        _ => 0,
    }
}

/// One cell's text as it may be written: empty for a blank, and empty when
/// its first character may not be, so its marks never join another cell.
fn clean(text: Text) -> Text {
    let s = text.as_str();
    if let [b'!'..=b'~'] = s.as_bytes() {
        return text;
    }
    if s.chars().next().is_none_or(|c| !printable(c) || joins(c)) {
        return Text::default();
    }
    let mut out = Text::default();
    for c in s.chars().filter(|c| printable(*c)) {
        if !out.push(c) {
            break;
        }
    }
    if out.is_blank() { Text::default() } else { out }
}

/// One row of one band as text cells.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mark {
    col: usize,
    cols: usize,
    pen: Pen,
    text: String,
    /// Cells in `text`; fewer than `cols` leaves the rest blank.
    cells: usize,
}

impl Mark {
    fn holds(&self, x: usize) -> bool {
        (self.col..self.col + self.cols).contains(&x)
    }

    /// `text` as one-column characters, at most `cols` of them, for the
    /// text sink, as [`super::sink::text::narrow`] writes them.
    fn plain(col: usize, cols: usize, pen: Pen, text: &str) -> Self {
        let kept: String = text
            .chars()
            .take(cols)
            .map(super::sink::text::narrow)
            .collect();
        Self {
            col,
            cols,
            pen,
            cells: kept.chars().count(),
            text: kept,
        }
    }

    /// `text` as placeholder cells and their marks, at most `cols` of them:
    /// whatever else a sink returned is not written. `short` leaves out the
    /// marks of a cell that follows the one before it.
    fn new(col: usize, cols: usize, pen: Pen, text: &str, short: bool) -> Self {
        let mut kept = String::with_capacity(text.len());
        let mut cells = 0;
        let mut before: Vec<usize> = Vec::new();
        let place = |c: char| DIACRITICS.binary_search(&c).ok();
        for cell in text.split(kitty::PLACEHOLDER).skip(1).take(cols) {
            let at: Vec<usize> = cell.chars().filter_map(place).collect();
            cells += 1;
            kept.push(kitty::PLACEHOLDER);
            let follows = matches!((before.as_slice(), at.as_slice()),
                ([r, c], [row, col]) if r == row && c + 1 == *col);
            if !(short && follows) {
                kept.extend(at.iter().filter_map(|n| DIACRITICS.get(*n)));
            }
            before = at;
        }
        Self {
            col,
            cols,
            pen,
            text: kept,
            cells,
        }
    }
}

/// A row as it is written: cleaned, no half of a wide cell without its other
/// half, and blank under a mark.
fn prepare(out: &mut Vec<Cell>, row: &[Cell], cols: usize, marks: &[Mark]) {
    let under = |x: usize| marks.iter().any(|m| m.holds(x));
    out.clear();
    for x in 0..cols {
        let cell = row.get(x).copied().unwrap_or_default();
        let blank = Cell::blank(cell.style.bg);
        out.push(if under(x) {
            Cell::default()
        } else if cell.width == 0 {
            match out.last() {
                // The leading cell draws both columns in its own style.
                Some(lead) if lead.width == 2 => Cell {
                    width: 0,
                    ..Cell::default()
                },
                _ => blank,
            }
        } else {
            let text = clean(cell.text);
            let right = row.get(x + 1).is_some_and(|c| c.width == 0) && !under(x + 1);
            let wide = cell.width == 2;
            if wide && (text.is_blank() || !right || x + 1 >= cols) {
                blank
            } else if !wide && x + 1 == cols && doubtful(text.as_str()) {
                // Drawn two columns wide here, it would move a column left.
                blank
            } else {
                Cell {
                    text,
                    width: if wide { 2 } else { 1 },
                    ..cell
                }
            }
        });
        join_tone(out);
    }
}

/// The memory terminal gives a skin tone two columns of its own after its
/// emoji. It is written with the emoji, or a terminal would join it to
/// whatever stands there, and its columns are blank.
fn join_tone(row: &mut [Cell]) {
    let [.., lead, _, last] = row else { return };
    let Some(c) = last.text.as_str().chars().next().filter(|c| tone(*c)) else {
        return;
    };
    let bg = last.style.bg;
    *last = Cell::blank(bg);
    if lead.width == 2 && doubtful(lead.text.as_str()) && !lead.text.as_str().contains(tone) {
        lead.text.push(c);
    }
}

/// Writes frames as differences, remembering what the terminal shows and
/// where its pen and cursor were left.
#[derive(Default)]
pub struct Encoder {
    pen: Pen,
    /// The terminal's cursor: its row, and its column when that is certain.
    /// `None` when a whole move is owed.
    at: Option<(u16, Option<u16>)>,
    visible: Option<bool>,
    /// A frame was written, so a clear is news to the sink.
    written: bool,
    /// What the terminal shows; `None` before the first frame and after
    /// [`Encoder::reset`].
    shown: Option<Shown>,
    /// The hover bubble, written in each frame's update (ADR-173).
    layer: Layer,
    /// The Copy and Download buttons over a card, written after the bubble (ADR-247).
    buttons: super::buttons::Layer,
}

#[derive(Default)]
struct Shown {
    rows: u16,
    cols: u16,
    /// The frame's cells, to see by a plain compare which rows changed.
    cells: Vec<Cell>,
    /// The same as [`prepare`] made them: what was written.
    written: Vec<Cell>,
    marks: Vec<Vec<Mark>>,
    bands: Vec<Band>,
}

/// Each row's marks, for the bands a sink draws as text cells. A band past
/// the screen's edge is cut, one over another is left out.
///
/// kitty reads a cell with no marks as the one after its left neighbour of
/// the same colour, which halves a card's bytes; whether every terminal of
/// the other placeholder sink does is not known, so there each cell says its
/// place. A band's row is always written whole, from a cell that does.
fn marks(frame: &Frame, sink: &dyn BandSink) -> Vec<Vec<Mark>> {
    let short = sink.name() == "placeholder-kitty";
    let plain = sink.name() == "text";
    let mut out: Vec<Vec<Mark>> = vec![Vec::new(); usize::from(frame.rows)];
    for band in &frame.bands {
        let col = usize::from(band.col);
        let cols = usize::from(band.cols).min(usize::from(frame.cols).saturating_sub(col));
        if cols == 0 {
            continue;
        }
        for n in 0..band.rows {
            let y = usize::from(band.row) + usize::from(n);
            let Some(row) = out.get_mut(y) else { break };
            if row
                .iter()
                .any(|m| col < m.col + m.cols && m.col < col + cols)
            {
                continue;
            }
            if let Some((fg, text)) = sink.cells(band, n) {
                let pen = Pen {
                    fg,
                    bg: band.surround,
                    attrs: 0,
                };
                row.push(if plain {
                    Mark::plain(col, cols, pen, &text)
                } else {
                    Mark::new(col, cols, pen, &text, short)
                });
            }
        }
    }
    out
}

/// Each row's cells, start and end, under a band of `was` that `next` has
/// not in the same place: a sink whose pictures only text erases leaves
/// them there until they are written again.
fn left(was: &[Band], next: &Frame) -> Vec<Vec<(usize, usize)>> {
    let place = |b: &Band| (b.card, b.row, b.col, b.rows, b.cols, b.first);
    let mut out = vec![Vec::new(); usize::from(next.rows)];
    let width = usize::from(next.cols);
    for band in was {
        if next.bands.iter().any(|b| place(b) == place(band)) {
            continue;
        }
        let start = usize::from(band.col).min(width);
        let end = (start + usize::from(band.cols)).min(width);
        let rows = usize::from(band.row)..usize::from(band.row) + usize::from(band.rows);
        for row in out.iter_mut().take(rows.end).skip(rows.start) {
            if start < end {
                row.push((start, end));
            }
        }
    }
    out
}

impl Encoder {
    /// The terminal's screen is no longer known: the next frame is written
    /// whole.
    pub fn reset(&mut self) {
        self.shown = None;
    }

    /// The hover bubble's layer (ADR-173).
    pub fn layer(&mut self) -> &mut Layer {
        &mut self.layer
    }

    /// The hover bubble's layer, to read.
    #[must_use]
    pub fn layer_ref(&self) -> &Layer {
        &self.layer
    }

    /// The buttons' layer.
    pub fn buttons(&mut self) -> &mut super::buttons::Layer {
        &mut self.buttons
    }

    /// The buttons' layer, to read.
    #[must_use]
    pub fn buttons_ref(&self) -> &super::buttons::Layer {
        &self.buttons
    }

    /// The bytes that turn what the terminal shows into `next`, in one
    /// synchronized update; nothing when it shows it already. The sink's
    /// pictures are drawn after the text, before the cursor.
    pub fn frame(&mut self, next: &Frame, sink: &mut dyn BandSink, art: &mut dyn Art) -> Vec<u8> {
        if next.rows == 0 || next.cols == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        let cols = usize::from(next.cols);
        let cells = usize::from(next.rows) * cols;
        let old = self
            .shown
            .take()
            .filter(|s| s.rows == next.rows && s.cols == next.cols);
        let whole = old.is_none();
        if whole {
            self.pen = Pen::default();
            self.visible = None;
            // Autowrap is off, so no cell in the last column can wrap or
            // scroll, whatever size the terminal has come to since.
            out.extend_from_slice(b"\x1b[?7l\x1b[m\x1b[H\x1b[2J");
            self.at = Some((0, Some(0)));
            // The clear takes a placed picture off in kitty: the bubble is
            // asked again, never assumed to stand.
            self.layer.cleared(&mut out);
            self.buttons.cleared(&mut out);
            if std::mem::replace(&mut self.written, true) {
                let before = out.len();
                sink.reset(&mut out);
                if out.len() > before {
                    self.at = None;
                }
            }
        }
        let new_marks = marks(next, sink);
        let left = match &old {
            Some(old) if sink.erased_by_text() => left(&old.bands, next),
            _ => vec![Vec::new(); usize::from(next.rows)],
        };
        let mut shown = old.unwrap_or_else(|| Shown {
            rows: next.rows,
            cols: next.cols,
            cells: Vec::new(),
            written: vec![Cell::default(); cells],
            marks: vec![Vec::new(); usize::from(next.rows)],
            bands: Vec::new(),
        });
        let mut new = Vec::with_capacity(cols);
        for (y, (((written, was), now), left)) in (0..next.rows).zip(
            shown
                .written
                .chunks_mut(cols)
                .zip(&shown.marks)
                .zip(&new_marks)
                .zip(&left),
        ) {
            let row = next.row(y);
            let at = usize::from(y) * cols;
            if !whole
                && was == now
                && left.is_empty()
                && shown.cells.get(at..at + cols) == Some(row)
            {
                continue;
            }
            prepare(&mut new, row, cols, now);
            self.row(&mut out, y, written, (was, left), &new, now);
            written.copy_from_slice(&new);
        }
        let mut pictures = Vec::new();
        sink.draw(&shown.bands, &next.bands, art, &mut pictures);
        // A cleared screen holds no picture's cells.
        let bare = sink.bare();
        if !whole {
            for (y, from, to) in bare {
                let at = usize::from(y) * cols;
                let Some(row) = shown.written.get(at..at + cols) else {
                    continue;
                };
                self.again(&mut out, y, row, usize::from(from)..usize::from(to));
            }
        }
        let drawn = out.len();
        out.extend(pictures);
        self.layer.draw(&next.bands, &mut out);
        self.buttons.draw(&next.bands, &mut out);
        if out.len() > drawn {
            self.at = None;
        }
        let drew = !out.is_empty();
        self.cursor(&mut out, next, drew);
        shown.cells.clone_from(&next.cells);
        shown.marks = new_marks;
        shown.bands.clone_from(&next.bands);
        self.shown = Some(shown);
        if !drew {
            return out;
        }
        let mut all = Vec::with_capacity(out.len() + 16);
        all.extend_from_slice(b"\x1b[?2026h");
        all.extend_from_slice(&out);
        all.extend_from_slice(b"\x1b[?2026l");
        all
    }

    /// Where the cursor is and whether it shows; its shape and colour are
    /// the router's to mirror. A hidden cursor is placed only in a frame
    /// that draws, where an input method reads it.
    fn cursor(&mut self, out: &mut Vec<u8>, next: &Frame, drew: bool) {
        let shown = next.cursor.shown;
        if self.visible != Some(shown) {
            self.visible = Some(shown);
            out.extend_from_slice(if shown { b"\x1b[?25h" } else { b"\x1b[?25l" });
        }
        let y = next.cursor.row.min(next.rows - 1);
        let x = next.cursor.col.min(next.cols - 1);
        if shown || drew {
            self.go(out, y, x);
        }
    }

    /// Moves the cursor where it is not already.
    fn go(&mut self, out: &mut Vec<u8>, y: u16, x: u16) {
        if self.at == Some((y, Some(x))) {
            return;
        }
        match self.at {
            Some((row, _)) if row == y => cha(out, x),
            _ => cup(out, y, x),
        }
        self.at = Some((y, Some(x)));
    }

    fn pen(&mut self, out: &mut Vec<u8>, to: Pen) {
        sgr(out, self.pen, to);
        self.pen = to;
    }

    /// Row `y`: the spans of changed cells and of the cells a picture
    /// left (`left`, start and end), then the marks that changed.
    fn row(
        &mut self,
        out: &mut Vec<u8>,
        y: u16,
        old: &[Cell],
        (was, left): (&[Mark], &[(usize, usize)]),
        new: &[Cell],
        now: &[Mark],
    ) {
        let mut dirty: Vec<bool> = old.iter().zip(new).map(|(o, n)| o != n).collect();
        for (start, end) in left {
            for d in dirty.iter_mut().take(*end).skip(*start) {
                *d = true;
            }
        }
        for gone in was.iter().filter(|m| !now.contains(m)) {
            for d in dirty.iter_mut().skip(gone.col).take(gone.cols) {
                *d = true;
            }
        }
        let under: Vec<bool> = (0..new.len())
            .map(|x| now.iter().any(|m| m.holds(x)))
            .collect();
        let mut again: Vec<bool> = now.iter().map(|m| !was.contains(m)).collect();
        for x in 0..new.len() {
            if under[x] {
                dirty[x] = false;
            } else if dirty[x] {
                // Wider in this terminal than here, the text draws over the
                // cells after it: those are written again.
                let after = x + usize::from(new[x].width);
                for over in after..after + spill(&new[x]) {
                    if let Some(d) = dirty.get_mut(over) {
                        *d = true;
                    }
                    if let Some(at) = now.iter().position(|m| m.col == over) {
                        again[at] = true;
                    }
                }
            }
        }
        // Neither half of a wide cell changes without the other, so no span
        // starts or ends inside one.
        let mut x = 0;
        while x < new.len() {
            if !dirty[x] {
                x += 1;
                continue;
            }
            let mut end = x + 1;
            for i in x + 1..new.len() {
                if under[i] || i - end > GAP {
                    break;
                }
                if dirty[i] {
                    end = i + 1;
                }
            }
            for (i, cell) in new.iter().enumerate().take(end).skip(x) {
                self.cell(out, y, i, cell, new.len());
            }
            x = end;
        }
        for (mark, _) in now.iter().zip(again).filter(|(_, a)| *a) {
            self.mark(out, y, mark, new.len());
        }
    }

    /// Cells `span` of row `y`, written as they stand in `row`, from the
    /// start of a wide cell the span begins inside.
    fn again(&mut self, out: &mut Vec<u8>, y: u16, row: &[Cell], span: Range<usize>) {
        let end = span.end.min(row.len());
        let mut x = span.start.min(end);
        while x > 0 && row.get(x).is_some_and(|c| c.width == 0) {
            x -= 1;
        }
        for (i, cell) in row.iter().enumerate().take(end).skip(x) {
            self.cell(out, y, i, cell, row.len());
        }
    }

    /// One cell at its place. After any text a terminal could measure
    /// another way the column is taken as unknown, so a move follows; after
    /// the last column the row is, too.
    fn cell(&mut self, out: &mut Vec<u8>, y: u16, x: usize, cell: &Cell, cols: usize) {
        if cell.width == 0 {
            return;
        }
        let text = cell.text.as_str();
        let col = u16::try_from(x).unwrap_or(u16::MAX);
        self.go(out, y, col);
        self.pen(out, Pen::of(cell.style));
        if cell.width == 2 && doubtful(text) {
            // Drawn one column wide, it would leave the second as it was.
            out.extend_from_slice(b"  ");
            cha(out, col);
        }
        out.extend_from_slice(if text.is_empty() {
            b" "
        } else {
            text.as_bytes()
        });
        let after = x + usize::from(cell.width);
        self.at = if after >= cols {
            None
        } else if text.is_ascii() {
            Some((y, Some(col.saturating_add(1))))
        } else {
            Some((y, None))
        };
    }

    fn mark(&mut self, out: &mut Vec<u8>, y: u16, mark: &Mark, cols: usize) {
        let col = |x: usize| u16::try_from(x).unwrap_or(u16::MAX);
        if mark.cells > 0 {
            self.go(out, y, col(mark.col));
            self.pen(out, mark.pen);
            out.extend_from_slice(mark.text.as_bytes());
            self.at = (mark.col + mark.cells < cols).then_some((y, None));
        }
        let blank = Cell::blank(mark.pen.bg);
        for x in mark.col + mark.cells..mark.col + mark.cols {
            self.cell(out, y, x, &blank, cols);
        }
    }

    /// `rows` as plain lines for the person's own screen, once it is back.
    /// They are written with autowrap off, so a line as wide as the screen
    /// ends where it ends.
    #[must_use]
    pub fn lines(rows: &[Vec<Cell>]) -> Vec<u8> {
        if rows.is_empty() {
            return Vec::new();
        }
        let mut out = b"\x1b[m\x1b[?7l".to_vec();
        let mut line = Vec::new();
        for row in rows {
            let width = row.len();
            prepare(&mut line, row, width, &[]);
            let row = &line;
            let end = row
                .iter()
                .rposition(|c| *c != Cell::default())
                .map_or(0, |e| e + 1);
            // One row, at whatever height: only columns are ever moved to.
            let mut encoder = Encoder {
                at: Some((0, Some(0))),
                ..Encoder::default()
            };
            for (x, cell) in row.iter().enumerate().take(end) {
                encoder.cell(&mut out, 0, x, cell, usize::MAX);
            }
            encoder.pen(&mut out, Pen::default());
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(b"\x1b[?7h");
        out
    }
}

/// Pictures on their way to the terminal, outside any frame, one at a time:
/// a frame that is due goes between two of them and waits for one at most.
/// A picture is never cut: until its last chunk the protocol lets no other
/// graphics command in, and a frame may hold one.
#[derive(Debug, Default)]
pub struct Uploads {
    /// The card, the picture, and whether it may be left unsent
    /// ([`BandSink::later`]).
    waiting: VecDeque<(CardId, Vec<u8>, bool)>,
    /// Cards whose pictures that may be left unsent were dropped, newest
    /// last, at most [`DROPPED`].
    dropped: VecDeque<CardId>,
}

/// Cards remembered with pictures dropped.
const DROPPED: usize = 64;

impl Uploads {
    /// Takes what [`BandSink::prepare`] wrote for `card`, behind what waits;
    /// `later` for what [`BandSink::later`] gave, which is never sent once
    /// the card shows (ADR-104).
    pub fn push(&mut self, card: CardId, bytes: &[u8], later: bool) {
        for piece in pictures(bytes) {
            self.waiting.push_back((card, piece.to_vec(), later));
        }
    }

    /// The next picture to write while no frame is due.
    pub fn piece(&mut self) -> Option<Vec<u8>> {
        self.waiting.pop_front().map(|(_, bytes, _)| bytes)
    }

    /// The cards with a picture not in the terminal: one still waiting, or
    /// one dropped unsent.
    #[must_use]
    pub fn cards(&self) -> Vec<CardId> {
        let mut out: Vec<CardId> = Vec::new();
        for card in self
            .waiting
            .iter()
            .map(|(card, ..)| card)
            .chain(&self.dropped)
        {
            if !out.contains(card) {
                out.push(*card);
            }
        }
        out
    }

    /// Whether any waits.
    #[must_use]
    pub fn waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// What still waits for the cards of `bands`, in order: a frame that
    /// shows a card is written after its pictures. Empty when they went
    /// ahead, which is the rule. What may be left unsent is dropped: the
    /// card plays without it (ADR-104).
    pub fn of(&mut self, bands: &[Band]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dropped = Vec::new();
        self.waiting.retain(|(card, bytes, later)| {
            let shown = bands.iter().any(|b| b.card == *card);
            if shown && !later {
                out.extend_from_slice(bytes);
            } else if shown {
                dropped.push(*card);
            }
            !shown
        });
        for card in dropped {
            self.dropped.retain(|c| *c != card);
            if self.dropped.len() >= DROPPED {
                self.dropped.pop_front();
            }
            self.dropped.push_back(card);
        }
        out
    }

    /// Nothing more is sent: the sink took its pictures away.
    pub fn clear(&mut self) {
        self.waiting.clear();
        self.dropped.clear();
    }
}

/// Short commands after a picture that go with it.
const SHORT: usize = 256;

/// `bytes` cut after each whole picture, the short commands that follow one
/// (its placement, a delete) left with it.
fn pictures(bytes: &[u8]) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    let (mut start, mut at, mut open) = (0, 0, false);
    while at < bytes.len() {
        let rest = &bytes[at..];
        let len = rest
            .windows(2)
            .position(|w| w == b"\x1b\\")
            .map_or(rest.len(), |end| end + 2);
        let keys = rest[..len].split(|b| *b == b';').next().unwrap_or_default();
        let more = keys.ends_with(b"m=1");
        if !open && start < at && (more || len > SHORT) {
            out.push(&bytes[start..at]);
            start = at;
        }
        open = more;
        at += len;
    }
    if start < at {
        out.push(&bytes[start..at]);
    }
    out
}

#[cfg(test)]
#[path = "encode_tests.rs"]
mod tests;
