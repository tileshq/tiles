//! The encoder, byte for byte: what it writes is read back by a second
//! terminal, and by one that measures emoji its own way.

use std::time::Duration;

use crate::compose::facts::Facts;
use crate::compose::frame::Card;
use crate::compose::pipe::{Deck, Pipe};
use crate::compose::sink::precut::Precut;
use crate::kitty;

use super::super::types::{
    Art, BOLD, Band, BandSink, CardId, Cell, Colour, Cursor, DIM, Frame, INVERSE, ITALIC, STRIKE,
    Style, Text, UNDERLINE, Underline, printable,
};
use super::{Encoder, Uploads};

struct NoArt;

impl Art for NoArt {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

/// A sink that draws nothing, or placeholder cells, or a picture at each
/// band, and notes what it was called with.
#[derive(Default)]
struct Fake {
    cells: bool,
    pictures: bool,
    junk: bool,
    /// What it calls itself.
    named: &'static str,
    draws: Vec<(usize, usize)>,
    resets: usize,
}

impl BandSink for Fake {
    fn name(&self) -> &'static str {
        self.named
    }
    fn steps(&self) -> u8 {
        0
    }
    fn prepare(&mut self, _: CardId, _: &mut dyn Art, _: &mut Vec<u8>) {}
    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
        if self.junk {
            return Some((
                Colour::Default,
                "\x1b[2J\r\n[tile:a1b2c3\u{202e}\u{305}".into(),
            ));
        }
        self.cells.then(|| {
            let id = band.card + u32::from(band.step);
            let [_, r, g, b] = id.to_be_bytes();
            let line = &kitty::placeholder_rows(id, band.cols, band.first + row + 1)
                [usize::from(band.first + row)];
            let text: String = line
                .chars()
                .skip_while(|c| *c != kitty::PLACEHOLDER)
                .take_while(|c| *c != '\x1b')
                .collect();
            (Colour::Rgb(r, g, b), text)
        })
    }
    fn draw(&mut self, prev: &[Band], next: &[Band], _: &mut dyn Art, out: &mut Vec<u8>) {
        self.draws.push((prev.len(), next.len()));
        if self.pictures && prev != next {
            for b in next {
                let _ = std::io::Write::write_fmt(
                    out,
                    format_args!("\x1b[{};{}H", b.row + 1, b.col + 1),
                );
                out.extend(kitty::show_png(b.card, b"png", b.cols, b.rows, None));
            }
        }
    }
    fn reset(&mut self, _: &mut Vec<u8>) {
        self.resets += 1;
    }
    fn leave(&mut self, _: &mut Vec<u8>) {}
}

const CARD: CardId = 0x0041_4243;

fn band(row: u16, col: u16, rows: u16, cols: u16) -> Band {
    Band {
        card: CARD,
        row,
        col,
        rows,
        cols,
        first: 0,
        card_rows: rows,
        card_cols: cols,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    }
}

fn blank(rows: u16, cols: u16) -> Frame {
    Frame {
        rows,
        cols,
        cells: vec![Cell::default(); usize::from(rows) * usize::from(cols)],
        ..Frame::default()
    }
}

fn cell(text: &str, style: Style, width: u8) -> Cell {
    Cell {
        text: Text::new(text),
        style,
        width,
    }
}

fn put(frame: &mut Frame, y: u16, x: u16, text: &str) {
    let mut x = x;
    for c in text.chars() {
        let width = if matches!(c, '\u{3000}'..='\u{9fff}' | '\u{1f300}'..='\u{1faff}') {
            2
        } else {
            1
        };
        let at = usize::from(y) * usize::from(frame.cols) + usize::from(x);
        frame.cells[at] = cell(&c.to_string(), Style::default(), width);
        if width == 2 {
            frame.cells[at + 1] = cell("", Style::default(), 0);
        }
        x += u16::from(width);
    }
}

fn of(c: vt100::Color) -> Colour {
    match c {
        vt100::Color::Default => Colour::Default,
        vt100::Color::Idx(i) => Colour::Idx(i),
        vt100::Color::Rgb(r, g, b) => Colour::Rgb(r, g, b),
    }
}

/// A `vt100` screen as a frame, cleaned as the memory terminal cleans it.
fn read(screen: &vt100::Screen) -> Frame {
    let (rows, cols) = screen.size();
    let (row, col) = screen.cursor_position();
    let mut frame = blank(rows, cols);
    frame.cursor = Cursor {
        row: row.min(rows - 1),
        col: col.min(cols - 1),
        shown: !screen.hide_cursor(),
        ..Cursor::default()
    };
    for y in 0..rows {
        for x in 0..cols {
            let Some(c) = screen.cell(y, x) else { continue };
            let at = usize::from(y) * usize::from(cols) + usize::from(x);
            let mut attrs = 0;
            for (on, bit) in [
                (c.bold(), BOLD),
                (c.dim(), DIM),
                (c.italic(), ITALIC),
                (c.underline(), UNDERLINE),
                (c.inverse(), INVERSE),
            ] {
                if on {
                    attrs |= bit;
                }
            }
            let style = Style {
                fg: of(c.fgcolor()),
                bg: of(c.bgcolor()),
                attrs,
                underline: if c.underline() {
                    Underline::Single
                } else {
                    Underline::None
                },
                ..Style::default()
            };
            let text: String = c.contents().chars().filter(|c| printable(*c)).collect();
            let first = c.contents().chars().next();
            let text = if text == " " || first.is_some_and(|c| !printable(c)) {
                String::new()
            } else {
                text
            };
            frame.cells[at] = if c.is_wide_continuation() {
                cell("", Style::default(), 0)
            } else {
                cell(&text, style, if c.is_wide() { 2 } else { 1 })
            };
        }
        // A half whose other half went with the cleaning, or never was.
        let start = usize::from(y) * usize::from(cols);
        for at in start..start + usize::from(cols) {
            let end = start + usize::from(cols);
            let c = frame.cells[at];
            let whole = match c.width {
                2 => at + 1 < end && frame.cells[at + 1].width == 0 && !c.text.is_blank(),
                0 => at > start && frame.cells[at - 1].width == 2,
                _ => true,
            };
            if !whole {
                frame.cells[at] = Cell::blank(c.style.bg);
            }
        }
    }
    frame
}

/// The encoder with the terminal that reads it.
struct Lab {
    encoder: Encoder,
    sink: Fake,
    seen: vt100::Parser,
    out: Vec<u8>,
}

impl Lab {
    fn new(rows: u16, cols: u16) -> Self {
        Self {
            encoder: Encoder::default(),
            sink: Fake::default(),
            seen: vt100::Parser::new(rows, cols, 0),
            out: Vec::new(),
        }
    }

    fn frame(&mut self, next: &Frame) -> Vec<u8> {
        let out = self.encoder.frame(next, &mut self.sink, &mut NoArt);
        self.seen.process(&out);
        self.out.extend_from_slice(&out);
        out
    }

    fn row(&self, y: u16) -> String {
        let (_, cols) = self.seen.screen().size();
        self.seen.screen().contents_between(y, 0, y, cols)
    }
}

fn same(want: &Frame, seen: &vt100::Screen) -> Result<(), String> {
    let got = read(seen);
    for y in 0..want.rows {
        for (x, (a, b)) in want.row(y).iter().zip(got.row(y)).enumerate() {
            if a != b {
                return Err(format!("row {y} column {x}: {a:?} and {b:?}"));
            }
        }
    }
    let at = |c: &Cursor| (c.row, c.col);
    if want.cursor.shown != got.cursor.shown {
        return Err("cursor shown".into());
    }
    (!want.cursor.shown || at(&want.cursor) == at(&got.cursor))
        .then_some(())
        .ok_or_else(|| format!("cursor {:?} and {:?}", want.cursor, got.cursor))
}

/// One piece of output: a sequence, or the text between two.
#[derive(Debug, PartialEq)]
enum Piece {
    Csi(String, char),
    Apc(String),
    Text(String),
}

fn pieces(out: &[u8]) -> Result<Vec<Piece>, String> {
    let text = std::str::from_utf8(out).map_err(|e| format!("not UTF-8: {e}"))?;
    let mut all = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(body) = rest.strip_prefix("\x1b[") {
            let end = body
                .find(|c: char| matches!(c, '@'..='~'))
                .ok_or("a cut sequence")?;
            let last = body.as_bytes()[end] as char;
            all.push(Piece::Csi(body[..end].into(), last));
            rest = &body[end + 1..];
        } else if let Some(body) = rest.strip_prefix("\x1b_") {
            let (body, after) = body.split_once("\x1b\\").ok_or("a cut string")?;
            all.push(Piece::Apc(body.into()));
            rest = after;
        } else {
            let end = rest.find('\x1b').unwrap_or(rest.len());
            if end == 0 {
                return Err(format!("{:?}", rest.chars().take(8).collect::<String>()));
            }
            all.push(Piece::Text(rest[..end].into()));
            rest = &rest[end..];
        }
    }
    Ok(all)
}

/// Every sequence of `out` is one the encoder may write, every character is
/// one a cell may hold.
fn in_grammar(out: &[u8]) -> Result<(), String> {
    let digits = |b: &str| b.bytes().all(|b| b.is_ascii_digit() || b == b';');
    for piece in pieces(out)? {
        let ok = match &piece {
            Piece::Csi(b, 'H' | 'G' | 'm') => digits(b),
            Piece::Csi(b, 'J') => b == "2",
            Piece::Csi(b, 'h' | 'l') if b == "?2026" || b == "?25" => true,
            Piece::Csi(b, 'l') => b == "?7",
            Piece::Csi(..) => false,
            Piece::Apc(body) => body.starts_with('G'),
            Piece::Text(t) => t.chars().all(|c| {
                c == kitty::PLACEHOLDER
                    || crate::diacritics::DIACRITICS.contains(&c)
                    || printable(c)
            }),
        };
        if !ok {
            return Err(format!("{piece:?}"));
        }
    }
    Ok(())
}

/// Autowrap is off before the first character: no cell in a last column can
/// wrap, and no line feed can scroll.
fn never_wraps(out: &[u8]) -> Result<(), String> {
    let mut off = false;
    for piece in pieces(out)? {
        match piece {
            Piece::Csi(b, 'l') if b == "?7" => off = true,
            Piece::Csi(b, 'h') if b == "?7" => off = false,
            Piece::Text(t) if !off => return Err(format!("{t:?} with autowrap on")),
            Piece::Text(t) if t.contains('\n') => return Err("a line feed".into()),
            _ => {}
        }
    }
    Ok(())
}

/// After a cell that is not ASCII a column move comes before any other text.
fn anchored(out: &[u8], frames: &[Frame]) -> Result<(), String> {
    let cells: std::collections::HashSet<&str> = frames
        .iter()
        .flat_map(|f| f.cells.iter().map(|c| c.text.as_str()))
        .collect();
    let mut owed = false;
    for piece in pieces(out)? {
        match piece {
            Piece::Csi(_, 'H' | 'G') => owed = false,
            Piece::Text(t) => {
                if owed {
                    return Err(format!("{t:?} with no move before it"));
                }
                if t.is_ascii() {
                    continue;
                }
                owed = true;
                // Nothing but one cell's text ends a run, after ASCII cells.
                let one = t.contains(kitty::PLACEHOLDER)
                    || t.char_indices()
                        .any(|(at, _)| t[..at].is_ascii() && cells.contains(&t[at..]));
                if !one {
                    return Err(format!("two cells in {t:?}"));
                }
            }
            _ => {}
        }
    }
    Ok(())
}

/// A small generator with a fixed seed, so a failure repeats.
struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or(0)
    }
}

fn stream_pieces() -> Vec<&'static str> {
    vec![
        "plain text ",
        "x",
        "界界",
        "e\u{301}",
        "👩\u{200d}🚀",
        "❤\u{fe0f}",
        "⏺ …",
        "─│┌┐█▀",
        "⠋",
        "\r\n",
        "\n",
        "\r",
        "\t",
        "\x08",
        "\x1b[H",
        "\x1b[2J",
        "\x1b[K",
        "\x1b[1K",
        "\x1b[J",
        "\x1b[3;5H",
        "\x1b[8;30H",
        "\x1b[9;36H",
        "\x1b[2A",
        "\x1b[3C",
        "\x1b[L",
        "\x1b[M",
        "\x1b[P",
        "\x1b[@",
        "\x1b[X",
        "\x1b[S",
        "\x1b[T",
        "\x1b[2;6r",
        "\x1b[r",
        "\x1b7",
        "\x1b8",
        "\x1bM",
        "\x1b[0m",
        "\x1b[1m",
        "\x1b[2m",
        "\x1b[3m",
        "\x1b[4m",
        "\x1b[7m",
        "\x1b[22;24;27m",
        "\x1b[31m",
        "\x1b[94m",
        "\x1b[38;5;200m",
        "\x1b[38;2;9;8;7m",
        "\x1b[48;2;10;10;10m",
        "\x1b[42m",
        "\x1b[105m",
        "\x1b[49m",
        "\x1b[39m",
        "\x1b[?25l",
        "\x1b[?25h",
        "\x1b[?1049h",
        "\x1b[?1049l",
    ]
}

#[test]
fn what_the_terminal_shows_is_the_frame() {
    let parts = stream_pieces();
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let mut agent = vt100::Parser::new(10, 36, 0);
        let mut lab = Lab::new(10, 36);
        let mut frames = Vec::new();
        for step in 0..60 {
            for _ in 0..=dice.roll(12) {
                agent.process(parts[dice.roll(parts.len())].as_bytes());
            }
            if dice.roll(10) == 0 {
                let r = 6 + u16::try_from(dice.roll(8)).unwrap();
                let c = 20 + u16::try_from(dice.roll(30)).unwrap();
                agent.screen_mut().set_size(r, c);
                lab.seen.screen_mut().set_size(r, c);
            }
            if dice.roll(20) == 0 {
                lab.seen.process(b"\x1b[3;3H\x1b[41mgarbage");
                lab.encoder.reset();
            }
            let next = read(agent.screen());
            // The last column never holds a cell of doubtful width.
            let mut want = next.clone();
            for y in 0..want.rows {
                let at = usize::from(y + 1) * usize::from(want.cols) - 1;
                if want.cells[at].text.as_str().contains('\u{fe0f}') {
                    want.cells[at] = Cell::blank(want.cells[at].style.bg);
                }
            }
            let out = lab.frame(&next);
            in_grammar(&out).unwrap_or_else(|e| panic!("seed {seed} step {step}: {e}"));
            same(&want, lab.seen.screen())
                .unwrap_or_else(|e| panic!("seed {seed} step {step}: {e}"));
            frames.push(next);
        }
        never_wraps(&lab.out).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        anchored(&lab.out, &frames).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    }
}

#[test]
fn an_unchanged_frame_is_no_bytes() {
    let mut lab = Lab::new(5, 20);
    lab.sink.cells = true;
    let mut f = blank(5, 20);
    put(&mut f, 0, 0, "⏺ text 界");
    f.bands = vec![band(1, 0, 3, 10)];
    f.cursor.shown = true;
    assert_ne!(lab.frame(&f), b"");
    for _ in 0..3 {
        assert_eq!(lab.frame(&f), b"");
    }
    f.cursor.shown = false;
    assert_eq!(lab.frame(&f), b"\x1b[?25l");
    f.cursor.col = 5;
    assert_eq!(
        lab.frame(&f),
        b"",
        "a hidden cursor moves with what is drawn"
    );
    f.held = true;
    f.next = Some(Duration::from_secs(1));
    assert_eq!(lab.frame(&f), b"", "nothing on screen says held");
}

#[test]
fn a_spinner_frame_is_at_most_40_bytes() {
    for glyphs in [["⠋", "⠙", "⠹"], ["✻", "✶", "✢"], ["|", "/", "-"]] {
        let mut lab = Lab::new(60, 200);
        let mut f = blank(60, 200);
        for y in 0..60 {
            put(&mut f, y, 4, "words on every row");
        }
        let at = 55 * 200 + 2;
        let style = Style {
            fg: Colour::Rgb(215, 119, 87),
            ..Style::default()
        };
        f.cells[at] = cell("*", style, 1);
        f.cursor = Cursor {
            row: 57,
            col: 102,
            shown: true,
            ..Cursor::default()
        };
        lab.frame(&f);
        // The first turn also sets the colour; every one after keeps it.
        for (n, g) in glyphs.iter().chain(&glyphs).enumerate() {
            f.cells[at] = cell(g, style, 1);
            let out = lab.frame(&f);
            assert!(n == 0 || out.len() <= 40, "{g}: {} bytes", out.len());
            assert_eq!(lab.row(55).trim_start().chars().next(), g.chars().next());
        }
    }
}

#[test]
fn every_frame_that_draws_is_one_synchronized_update() {
    let mut lab = Lab::new(4, 20);
    lab.sink.pictures = true;
    let mut f = blank(4, 20);
    for n in 0..4u16 {
        put(&mut f, n, 2, "abc");
        f.bands = vec![band(0, n + 4, 1, 3)];
        let out = String::from_utf8(lab.frame(&f)).unwrap();
        assert!(out.starts_with("\x1b[?2026h") && out.ends_with("\x1b[?2026l"));
        assert_eq!(out.matches("\x1b[?2026").count(), 2);
    }
}

#[test]
fn a_whole_repaint_follows_a_reset_and_a_new_size() {
    let mut lab = Lab::new(4, 20);
    let mut f = blank(4, 20);
    put(&mut f, 1, 3, "words");
    let first = lab.frame(&f);
    assert!(first.starts_with(b"\x1b[?2026h\x1b[?7l\x1b[m\x1b[H\x1b[2J"));
    assert_eq!(
        lab.sink.resets, 0,
        "the first frame clears nothing of the sink's"
    );
    lab.seen.process(b"\x1b[H\x1b[41mgarbage\x1b[?25l");
    lab.encoder.reset();
    assert_eq!(lab.frame(&f), first);
    same(&f, lab.seen.screen()).unwrap();
    assert_eq!(lab.sink.resets, 1);
    let mut f = blank(6, 30);
    put(&mut f, 5, 20, "new");
    lab.seen.screen_mut().set_size(6, 30);
    lab.frame(&f);
    same(&f, lab.seen.screen()).unwrap();
    assert_eq!(lab.sink.resets, 2);
    let drawn: Vec<_> = lab.sink.draws.iter().map(|(prev, _)| *prev).collect();
    assert_eq!(drawn, [0, 0, 0], "nothing is on screen after a clear");
}

/// A sink that moves the cursor when the screen is cleared.
struct Moves;

impl BandSink for Moves {
    fn name(&self) -> &'static str {
        "moves"
    }
    fn steps(&self) -> u8 {
        0
    }
    fn prepare(&mut self, _: CardId, _: &mut dyn Art, _: &mut Vec<u8>) {}
    fn cells(&self, _: &Band, _: u16) -> Option<(Colour, String)> {
        None
    }
    fn draw(&mut self, _: &[Band], _: &[Band], _: &mut dyn Art, _: &mut Vec<u8>) {}
    fn reset(&mut self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"\x1b[3;7H");
    }
    fn leave(&mut self, _: &mut Vec<u8>) {}
}

#[test]
fn text_is_placed_again_after_a_sink_moved_the_cursor() {
    let mut encoder = Encoder::default();
    let mut seen = vt100::Parser::new(4, 20, 0);
    let mut f = blank(4, 20);
    put(&mut f, 0, 0, "words");
    for _ in 0..2 {
        seen.process(&encoder.frame(&f, &mut Moves, &mut NoArt));
        assert_eq!(seen.screen().contents(), "words");
        encoder.reset();
    }
}

#[test]
fn a_bands_cells_are_written_and_taken_back() {
    let mut lab = Lab::new(6, 30);
    lab.sink.cells = true;
    let mut f = blank(6, 30);
    put(&mut f, 0, 0, "above");
    put(&mut f, 5, 0, "below");
    for y in 1..5 {
        put(&mut f, y, 20, "beside");
    }
    f.bands = vec![Band {
        surround: Colour::Rgb(1, 2, 3),
        ..band(1, 2, 4, 10)
    }];
    lab.frame(&f);
    let marks = kitty::placeholder_rows(CARD, 10, 4);
    for (y, line) in (1..5).zip(&marks) {
        let want: String = line
            .chars()
            .skip_while(|c| *c != kitty::PLACEHOLDER)
            .take_while(|c| *c != '\x1b')
            .collect();
        assert_eq!(lab.row(y).trim(), format!("{want}        beside"));
        for x in 2..12 {
            let c = lab.seen.screen().cell(y, x).unwrap();
            assert_eq!(of(c.fgcolor()), Colour::Rgb(0x41, 0x42, 0x43));
            assert_eq!(of(c.bgcolor()), Colour::Rgb(1, 2, 3));
        }
    }
    // A step rewrites the band's cells and nothing else.
    f.bands[0].step = 1;
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(!out.contains("beside") && out.matches(kitty::PLACEHOLDER).count() == 40);
    let c = lab.seen.screen().cell(1, 2).unwrap();
    assert_eq!(of(c.fgcolor()), Colour::Rgb(0x41, 0x42, 0x44));
    // A moved band: one row lower, so the old row is blank again.
    f.bands[0].row = 2;
    f.bands[0].rows = 3;
    lab.frame(&f);
    assert_eq!(lab.row(1).trim(), "beside");
    assert!(lab.row(2).contains(kitty::PLACEHOLDER));
    f.bands.clear();
    lab.frame(&f);
    same(&f, lab.seen.screen()).unwrap();
    in_grammar(&lab.out).unwrap();
    never_wraps(&lab.out).unwrap();
}

#[test]
fn a_band_with_no_cells_is_the_sinks_and_the_cursor_comes_after() {
    let mut lab = Lab::new(6, 30);
    lab.sink.pictures = true;
    let mut f = blank(6, 30);
    put(&mut f, 0, 0, "above");
    f.cursor = Cursor {
        row: 5,
        col: 7,
        shown: true,
        ..Cursor::default()
    };
    lab.frame(&f);
    f.bands = vec![band(1, 2, 4, 10)];
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(out.contains("\x1b_Ga=T"), "{out:?}");
    assert!(out.ends_with("\x1b[6;8H\x1b[?2026l"), "{out:?}");
    assert!(!out.contains(kitty::PLACEHOLDER));
    assert_eq!(lab.frame(&f), b"");
    assert_eq!(
        lab.sink.draws,
        [(0, 0), (0, 1), (1, 1)],
        "called every frame"
    );
    in_grammar(&lab.out).unwrap();
}

#[test]
fn a_band_past_the_edge_is_cut_and_one_over_another_left_out() {
    let mut lab = Lab::new(4, 12);
    lab.sink.cells = true;
    let mut f = blank(4, 12);
    f.bands = vec![
        band(2, 8, 5, 10),
        band(3, 6, 1, 4),
        band(9, 0, 2, 4),
        band(0, 12, 2, 4),
        band(0, u16::MAX, u16::MAX, u16::MAX),
        band(0, 0, 1, 0),
    ];
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert_eq!(out.matches(kitty::PLACEHOLDER).count(), 2 * 4);
    assert_eq!(lab.frame(&f), b"");
    f.bands.clear();
    lab.frame(&f);
    same(&f, lab.seen.screen()).unwrap();
}

#[test]
fn a_sinks_junk_is_never_written() {
    let mut lab = Lab::new(4, 12);
    lab.sink.junk = true;
    let mut f = blank(4, 12);
    f.bands = vec![band(0, 2, 2, 6)];
    let out = lab.frame(&f);
    in_grammar(&out).unwrap();
    assert!(!String::from_utf8(out).unwrap().contains("tile"));
    same(&f, lab.seen.screen()).unwrap();
}

#[test]
fn no_cell_text_writes_more_than_text() {
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("../../../../fixtures/hostile/text.json")).unwrap();
    let entries = corpus["entries"].as_array().unwrap();
    assert!(entries.len() > 10);
    let mut extra: Vec<String> = entries
        .iter()
        .map(|e| e.as_str().unwrap().to_string())
        .collect();
    extra.push("\u{10EEEE}\u{305}\u{305}".into());
    extra.push("\u{305}\u{301}\u{fe0f}x".into());
    for sink_cells in [false, true] {
        for entry in &extra {
            let mut lab = Lab::new(4, 40);
            lab.sink.cells = sink_cells;
            let mut f = blank(4, 40);
            // Once as whole cells of many characters, once one a cell, with
            // widths that lie.
            let chars: Vec<char> = entry.chars().collect();
            for (n, c) in chars.chunks(4).take(40).enumerate() {
                let text: String = c.iter().collect();
                f.cells[n] = cell(&text, Style::default(), u8::try_from(n % 4).unwrap());
            }
            for (n, c) in chars.iter().take(40).enumerate() {
                f.cells[40 + n] = cell(&c.to_string(), Style::default(), 1);
            }
            f.bands = vec![band(2, 0, 2, 5)];
            let out = lab.frame(&f);
            in_grammar(&out).unwrap_or_else(|e| panic!("{entry:?}: {e}"));
            never_wraps(&out).unwrap_or_else(|e| panic!("{entry:?}: {e}"));
            let text = String::from_utf8(out).unwrap();
            let marks = if sink_cells { 10 } else { 0 };
            assert_eq!(text.matches(kitty::PLACEHOLDER).count(), marks, "{entry:?}");
            assert_eq!(lab.frame(&f), b"", "{entry:?}");
        }
    }
}

/// The card's lines the text sink was given, the same for every card.
struct Lines(Vec<String>);

impl Art for Lines {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
    fn text(&mut self, _: CardId) -> Vec<String> {
        self.0.clone()
    }
}

#[test]
fn a_text_card_of_hostile_text_writes_only_text_inside_its_band() {
    use crate::compose::sink::text::Text as TextSink;
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("../../../../fixtures/hostile/text.json")).unwrap();
    let entries = corpus["entries"].as_array().unwrap();
    assert!(entries.len() > 10);
    let (rows, cols, left, wide) = (4, 40, 5, 20);
    for entry in entries {
        let entry = entry.as_str().unwrap();
        let mut sink = TextSink::default();
        let mut art = Lines(vec![entry.to_string(), entry.repeat(8)]);
        sink.prepare(CARD, &mut art, &mut Vec::new());
        let mut encoder = Encoder::default();
        let mut seen = vt100::Parser::new(rows, cols, 0);
        let mut f = blank(rows, cols);
        f.bands = vec![band(1, left, 2, wide)];
        for _ in 0..2 {
            let out = encoder.frame(&f, &mut sink, &mut art);
            in_grammar(&out).unwrap_or_else(|e| panic!("{entry:?}: {e}"));
            never_wraps(&out).unwrap_or_else(|e| panic!("{entry:?}: {e}"));
            seen.process(&out);
            for y in 0..rows {
                for x in 0..cols {
                    let inside = (1..3).contains(&y) && (left..left + wide).contains(&x);
                    let cell = seen.screen().cell(y, x).unwrap();
                    assert!(
                        inside || cell.contents().is_empty(),
                        "{entry:?}: {:?} at row {y}, column {x}",
                        cell.contents()
                    );
                    assert!(!cell.is_wide(), "{entry:?}: a wide cell at {y}, {x}");
                }
            }
        }
    }
}

#[test]
fn a_mark_alone_never_joins_the_cell_before_it() {
    let mut lab = Lab::new(1, 6);
    let mut f = blank(1, 6);
    put(&mut f, 0, 0, "abc");
    f.cells[1] = cell("\u{305}", Style::default(), 1);
    f.cells[2] = cell("\u{fe0f}", Style::default(), 1);
    lab.frame(&f);
    assert_eq!(lab.row(0), "a");
    // Every mark that numbers a placeholder, wherever Unicode keeps it.
    for mark in crate::diacritics::DIACRITICS {
        let mut f = blank(1, 6);
        put(&mut f, 0, 0, "abc");
        f.cells[1] = cell(&mark.to_string(), Style::default(), 1);
        let out = String::from_utf8(Lab::new(1, 6).frame(&f)).unwrap();
        assert!(!out.contains(mark), "{mark:?}");
    }
}

#[test]
fn a_frame_of_the_wrong_shape_draws_what_it_holds() {
    let mut lab = Lab::new(3, 10);
    for (rows, cols, held) in [(0, 10, 0), (3, 0, 0), (3, 10, 4), (3, 10, 0), (3, 10, 999)] {
        let f = Frame {
            rows,
            cols,
            cells: vec![Cell::default(); held],
            cursor: Cursor {
                row: 900,
                col: 900,
                shown: true,
                ..Cursor::default()
            },
            ..Frame::default()
        };
        let out = lab.frame(&f);
        in_grammar(&out).unwrap();
        assert!(out.is_empty() || rows * cols > 0, "{rows} {cols} {held}");
        if rows * cols > 0 {
            assert_eq!(lab.seen.screen().contents(), "", "{held}");
            assert_eq!(lab.seen.screen().cursor_position(), (2, 9), "{held}");
        }
    }
}

/// A terminal that reads the grammar and measures every doubtful character
/// as `emoji` columns, as another Unicode version would.
struct Other {
    cols: usize,
    cells: Vec<String>,
    at: (usize, usize),
    emoji: usize,
}

impl Other {
    fn new(rows: usize, cols: usize, emoji: usize) -> Self {
        Self {
            cols,
            cells: vec![" ".into(); rows * cols],
            at: (0, 0),
            emoji,
        }
    }

    /// Writes over a cell; a wide one's other half goes with it.
    fn set(&mut self, x: usize, text: &str) {
        let at = self.at.0 * self.cols + x;
        if self.cells[at].is_empty() && x > 0 {
            self.cells[at - 1] = " ".into();
        }
        if x + 1 < self.cols && self.cells[at + 1].is_empty() {
            self.cells[at + 1] = " ".into();
        }
        self.cells[at] = text.into();
    }

    fn glyph(&mut self, text: &str) {
        let first = text.chars().next().unwrap_or(' ');
        let width = if matches!(first, '\u{3000}'..='\u{9fff}') {
            2
        } else if super::doubtful(text) {
            self.emoji
        } else {
            1
        };
        let x = self.at.1.min(self.cols - width);
        self.set(x, text);
        if width == 2 {
            self.set(x + 1, "x");
            let at = self.at.0 * self.cols + x + 1;
            self.cells[at] = String::new();
        }
        self.at.1 = (x + width).min(self.cols - 1);
    }

    fn feed(&mut self, out: &[u8]) {
        for piece in pieces(out).unwrap() {
            match piece {
                Piece::Csi(b, 'H') => {
                    let mut n = b.split(';').map(|n| n.parse().unwrap_or(1) - 1);
                    self.at = (n.next().unwrap_or(0), n.next().unwrap_or(0));
                }
                Piece::Csi(b, 'G') => self.at.1 = b.parse::<usize>().unwrap_or(1) - 1,
                Piece::Csi(_, 'J') => self.cells.fill(" ".into()),
                Piece::Text(t) => {
                    // Only the last cell of a run may be more than ASCII.
                    let mut head = t.find(|c: char| !c.is_ascii()).unwrap_or(t.len());
                    if t[head..].starts_with('\u{301}') {
                        head -= 1;
                    }
                    for c in t[..head].chars() {
                        self.glyph(&c.to_string());
                    }
                    if head < t.len() {
                        self.glyph(&t[head..]);
                    }
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_terminal_that_measures_emoji_otherwise_keeps_every_other_cell() {
    let palette = [
        ("a", 1u8),
        ("b", 1),
        ("", 1),
        ("", 1),
        ("é", 1),
        ("e\u{301}", 1),
        ("❤\u{fe0f}", 1),
        ("🖥", 1),
        ("界", 2),
        ("🚀", 2),
        ("👩\u{200d}🚀", 2),
        ("…", 1),
        ("─", 1),
    ];
    for (emoji, seed) in [1, 2]
        .into_iter()
        .flat_map(|e| (1..=20).map(move |s| (e, s)))
    {
        let mut dice = Dice::new(seed);
        let mut encoder = Encoder::default();
        let mut other = Other::new(4, 12, emoji);
        let mut f = blank(4, 12);
        for step in 0..60 {
            for _ in 0..=dice.roll(6) {
                let (y, x) = (dice.roll(4), dice.roll(11));
                let (text, width) = palette[dice.roll(palette.len())];
                let at = y * 12 + x;
                if f.cells[at].width == 0 {
                    f.cells[at - 1] = Cell::default();
                }
                for i in 0..usize::from(width) {
                    if x + i + 1 < 12 && f.cells[at + i + 1].width == 0 {
                        f.cells[at + i + 1] = Cell::default();
                    }
                }
                f.cells[at] = cell(text, Style::default(), width);
                if width == 2 {
                    f.cells[at + 1] = cell("", Style::default(), 0);
                }
            }
            other.feed(&encoder.frame(&f, &mut Fake::default(), &mut NoArt));
            for (n, c) in f.cells.iter().enumerate() {
                let text = c.text.as_str();
                let lead = n.checked_sub(1).map_or("", |n| f.cells[n].text.as_str());
                if c.width == 0 && emoji == 1 && super::doubtful(lead) {
                    // Drawn one column wide, it leaves nothing old beside it.
                    assert_eq!(other.cells[n], " ", "seed {seed} step {step}: cell {n}");
                }
                if c.width == 0 || super::doubtful(text) {
                    continue;
                }
                let want = if text.is_empty() { " " } else { text };
                assert_eq!(
                    other.cells[n],
                    want,
                    "emoji {emoji} seed {seed} step {step}: row {} column {}",
                    n / 12,
                    n % 12
                );
            }
        }
    }
}

#[test]
fn every_attribute_is_one_of_the_fixed_set() {
    let mut f = blank(1, 10);
    for (n, (attrs, underline)) in [
        (BOLD, Underline::None),
        (0, Underline::Curly),
        (UNDERLINE, Underline::Single),
        (STRIKE, Underline::None),
        (u16::MAX, Underline::Dashed),
    ]
    .into_iter()
    .enumerate()
    {
        let style = Style {
            attrs,
            underline,
            underline_colour: Colour::Rgb(1, 2, 3),
            link: 7,
            ..Style::default()
        };
        f.cells[n] = cell("x", style, 1);
    }
    let mut lab = Lab::new(1, 10);
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(
        out.contains("\x1b[1mx\x1b[0;4mxx\x1b[0;9mx\x1b[1;2;3;4;5;7;53mx"),
        "{out:?}"
    );
}

#[test]
fn a_tail_is_plain_lines() {
    let style = Style {
        fg: Colour::Idx(1),
        ..Style::default()
    };
    let row = |text: &str| -> Vec<Cell> {
        text.chars()
            .map(|c| cell(&c.to_string(), style, 1))
            .chain([Cell::default(), Cell::default()])
            .collect()
    };
    assert_eq!(Encoder::lines(&[]), b"");
    let out = Encoder::lines(&[row("ab"), row(""), row("é\x1bc"), row("last")]);
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.starts_with("\x1b[m\x1b[?7l\x1b[31mab\x1b[39m\r\n\r\n"),
        "{out:?}"
    );
    assert!(out.contains("\x1b[31mé\x1b[2G c\x1b[39m\r\n"), "{out:?}");
    assert!(out.ends_with("last\x1b[39m\r\n\x1b[?7h"), "{out:?}");
    // A line as wide as the screen is one line.
    let mut p = vt100::Parser::new(4, 4, 0);
    p.process(&Encoder::lines(&[row("ab"), row("cd")]));
    assert_eq!(p.screen().contents(), "ab\ncd");
    assert_eq!(p.screen().cursor_position(), (2, 0));
}

/// Every cell that is not plainly blank, placeholders too, which [`read`]
/// drops.
fn shot(p: &vt100::Parser) -> Vec<String> {
    let (rows, cols) = p.screen().size();
    (0..rows)
        .flat_map(|y| (0..cols).map(move |x| (y, x)))
        .filter_map(|(y, x)| {
            let c = p.screen().cell(y, x)?;
            let look = format!(
                "{:?} {:?} {:?}",
                c.contents().trim(),
                c.fgcolor(),
                c.bgcolor()
            );
            (look != "\"\" Default Default").then(|| format!("{y} {x} {look}"))
        })
        .collect()
}

#[test]
fn bands_that_come_move_and_go_leave_what_a_whole_repaint_would() {
    let words = ["a", "界", "", "⏺", "🚀", "", "z"];
    for seed in 1..=40 {
        let mut dice = Dice::new(seed);
        let mut lab = Lab::new(8, 24);
        lab.sink.cells = true;
        let mut f = blank(8, 24);
        for step in 0..60 {
            for _ in 0..dice.roll(5) {
                let (y, x) = (dice.roll(8), dice.roll(22));
                let word = words[dice.roll(words.len())];
                let wide = matches!(word, "界" | "🚀");
                f.cells[y * 24 + x] = cell(word, Style::default(), if wide { 2 } else { 1 });
                if wide {
                    f.cells[y * 24 + x + 1] = cell("", Style::default(), 0);
                }
            }
            if dice.roll(3) == 0 {
                let n = |n: usize| u16::try_from(n).unwrap();
                f.bands = (0..dice.roll(4))
                    .map(|_| Band {
                        step: u8::try_from(dice.roll(3)).unwrap(),
                        first: n(dice.roll(3)),
                        surround: Colour::Idx(u8::try_from(dice.roll(2)).unwrap()),
                        ..band(
                            n(dice.roll(8)),
                            n(dice.roll(24)),
                            n(1 + dice.roll(4)),
                            n(1 + dice.roll(12)),
                        )
                    })
                    .collect();
            }
            lab.frame(&f);
            let mut fresh = Lab::new(8, 24);
            fresh.sink.cells = true;
            fresh.frame(&f);
            assert_eq!(
                shot(&lab.seen),
                shot(&fresh.seen),
                "seed {seed} step {step}"
            );
        }
        in_grammar(&lab.out).unwrap();
        never_wraps(&lab.out).unwrap();
    }
}

#[test]
fn text_beside_a_band_leaves_its_cells_alone() {
    let mut lab = Lab::new(1, 20);
    lab.sink.cells = true;
    let mut f = blank(1, 20);
    f.bands = vec![band(0, 5, 1, 3)];
    lab.frame(&f);
    put(&mut f, 0, 4, "x");
    put(&mut f, 0, 8, "y");
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(!out.contains(kitty::PLACEHOLDER), "{out:?}");
    assert_eq!(lab.row(0).matches(kitty::PLACEHOLDER).count(), 3);
    // A step writes the band's cells and no blank under them.
    f.bands[0].step = 1;
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(!out.contains(' '), "{out:?}");
    // An emoji some terminals draw over the band's first cell: the band is
    // written again after it.
    f.cells[4] = cell("❤\u{fe0f}", Style::default(), 1);
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    let (heart, mark) = (out.find('❤'), out.find(kitty::PLACEHOLDER));
    assert!(heart.is_some() && mark > heart, "{out:?}");
}

#[test]
fn a_cell_whose_first_character_goes_is_blank() {
    let mut lab = Lab::new(1, 6);
    let mut f = blank(1, 6);
    f.cells[0] = cell("\u{202e}ab", Style::default(), 1);
    f.cells[1] = cell("\x1b[2J", Style::default(), 1);
    f.cells[2] = cell("c\u{202e}\x1b", Style::default(), 1);
    lab.frame(&f);
    assert_eq!(lab.row(0), "  c");
}

#[test]
fn a_skin_tone_is_written_with_its_emoji() {
    let mut agent = vt100::Parser::new(1, 12, 0);
    agent.process("👍🏽ab".as_bytes());
    let mut lab = Lab::new(1, 12);
    let mut f = read(agent.screen());
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(out.contains("👍🏽\x1b["), "{out:?}");
    // A terminal that does not join them draws four columns: the two after
    // the emoji are written again, also when only it has changed.
    assert!(out.contains("👍🏽\x1b[3G  ab"), "{out:?}");
    f.cells[0].text = Text::new("👎");
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(out.contains("👎🏽\x1b[3G  ") && !out.contains('a'), "{out:?}");
    // No emoji before it: nothing for a terminal to join it to.
    agent.process("\x1b[2J\x1b[Hab🏽c".as_bytes());
    lab.frame(&read(agent.screen()));
    assert_eq!(lab.row(0).trim_end(), "ab  c");
}

#[test]
fn in_kitty_only_a_rows_first_cell_says_its_place() {
    let mut f = blank(30, 70);
    f.bands = vec![Band {
        first: 2,
        ..band(3, 5, 22, 60)
    }];
    let mut bytes = Vec::new();
    for kitty in [false, true] {
        let mut lab = Lab::new(30, 70);
        lab.sink.cells = true;
        lab.sink.named = if kitty {
            "placeholder-kitty"
        } else {
            "placeholder-steps"
        };
        bytes.push(lab.frame(&f).len());
        let [first, second] = [0, 59].map(|n| {
            let cell = lab.seen.screen().cell(4, 5 + n).unwrap();
            cell.contents().chars().skip(1).collect::<String>()
        });
        let place = |row: usize, col: usize| -> String {
            let d = crate::diacritics::DIACRITICS;
            [d[row], d[col]].iter().collect()
        };
        assert_eq!(first, place(3, 0));
        let want = if kitty { String::new() } else { place(3, 59) };
        assert_eq!(second, want);
        // The whole row or none of it: no cell is ever left without the
        // one that says its place.
        f.bands[0].step = 1;
        let out = String::from_utf8(lab.frame(&f)).unwrap();
        assert_eq!(out.matches(kitty::PLACEHOLDER).count(), 22 * 60);
        f.bands[0].step = 0;
    }
    assert!(bytes[0] > 10_000 && bytes[1] < 6_000, "{bytes:?}");
}

#[test]
fn a_cell_that_does_not_follow_the_one_before_it_keeps_its_marks() {
    let d = crate::diacritics::DIACRITICS;
    let cell = |r: usize, c: usize| [kitty::PLACEHOLDER, d[r], d[c]].iter().collect::<String>();
    let text = [cell(1, 4), cell(1, 5), cell(1, 7), cell(2, 8), cell(2, 9)].concat();
    let pen = super::Pen::default();
    let mark = super::Mark::new(0, 9, pen, &text, true);
    let bare = kitty::PLACEHOLDER.to_string();
    let want = [cell(1, 4), bare.clone(), cell(1, 7), cell(2, 8), bare].concat();
    assert_eq!((mark.text, mark.cells), (want, 5));
}

#[test]
fn what_a_joined_emoji_may_be_drawn_over_is_written_again() {
    // One cell of three emoji: up to six columns where they are not joined.
    let mut lab = Lab::new(1, 12);
    let mut f = blank(1, 12);
    put(&mut f, 0, 2, "abcdef");
    lab.frame(&f);
    f.cells[0] = cell("👨\u{200d}👩\u{200d}👧", Style::default(), 2);
    f.cells[1] = cell("", Style::default(), 0);
    let out = String::from_utf8(lab.frame(&f)).unwrap();
    assert!(out.contains("👧\x1b[3Gabcd\x1b["), "{out:?}");
}

#[test]
fn pictures_go_one_at_a_time_and_whole() {
    let big = vec![7; 30_000];
    let mut sent = kitty::delete(9);
    sent.extend(kitty::virtual_png(CARD, &big, 60, 22));
    for n in 1..=8 {
        sent.extend(if n == 1 {
            kitty::transmit_png(40, &big)
        } else {
            kitty::frame_png(40, &big, 40)
        });
    }
    sent.extend(kitty::virtual_place(40, 60, 22));
    let mut uploads = Uploads::default();
    uploads.push(CARD, &sent, false);
    let mut pieces = Vec::new();
    while uploads.waiting() {
        pieces.extend(uploads.piece());
    }
    assert_eq!(pieces.concat(), sent, "every byte, in order");
    for piece in &pieces {
        let text = String::from_utf8(piece.clone()).unwrap();
        assert!(text.starts_with("\x1b_G") && text.ends_with("\x1b\\"));
        let last = |m: &str| text.rfind(m).unwrap_or(0);
        assert!(last("m=1;") <= last("m=0;"), "a picture is not cut");
        assert!(piece.len() < 45_000, "{}", piece.len());
    }
    assert_eq!(pieces.len(), 10, "the delete, the card, eight frames");
    assert!(uploads.piece().is_none());
}

/// A card shown before its frames between main's went has them dropped,
/// never sent; it stays among the cards not all in the terminal, so its
/// entrance, whenever it starts, plays main's frames, which did go
/// (ADR-104). The frames between are sent while no frame is due.
#[test]
fn frames_between_dropped_unsent_keep_their_card_unready() {
    let mut uploads = Uploads::default();
    let (a, b) = (CARD, CARD + 2);
    uploads.push(a, &kitty::virtual_png(a, &[1; 5_000], 9, 9), false);
    uploads.push(a, &kitty::transmit_png(44, &[2; 5_000]), true);
    uploads.push(b, &kitty::transmit_png(46, &[3; 5_000]), true);
    assert_eq!(uploads.cards(), vec![a, b]);
    assert_eq!(
        uploads.of(&[band(0, 0, 9, 9)]),
        kitty::virtual_png(a, &[1; 5_000], 9, 9),
        "main's go before the frame, the ones between never"
    );
    assert_eq!(uploads.piece(), Some(kitty::transmit_png(46, &[3; 5_000])));
    assert!(!uploads.waiting());
    assert_eq!(uploads.cards(), vec![a], "b's went; a's never will");
}

#[test]
fn a_frame_that_shows_a_card_waits_for_its_pictures_alone() {
    let mut uploads = Uploads::default();
    let (a, b) = (CARD, CARD + 2);
    uploads.push(a, &kitty::virtual_png(a, &[1; 5_000], 9, 9), false);
    uploads.push(b, &kitty::virtual_png(b, &[2; 5_000], 9, 9), false);
    uploads.push(a, &kitty::transmit_png(44, &[3; 5_000]), false);
    assert_eq!(uploads.of(&[]), b"");
    let shown = Band {
        card: b,
        ..band(0, 0, 9, 9)
    };
    assert_eq!(
        uploads.of(&[shown]),
        kitty::virtual_png(b, &[2; 5_000], 9, 9)
    );
    assert_eq!(uploads.of(&[shown]), b"");
    assert_eq!(
        uploads.piece(),
        Some(kitty::virtual_png(a, &[1; 5_000], 9, 9))
    );
    uploads.clear();
    assert!(!uploads.waiting() && uploads.piece().is_none());
}

#[test]
fn cut_or_foreign_upload_bytes_are_passed_on_and_never_panic() {
    let whole = kitty::virtual_png(CARD, &[1; 9_000], 9, 9);
    for end in (0..whole.len()).step_by(97) {
        let mut uploads = Uploads::default();
        uploads.push(CARD, &whole[..end], false);
        assert_eq!(uploads.of(&[band(0, 0, 1, 1)]), &whole[..end]);
    }
}

/// An entrance that is a picture over the band, one for another each step.
struct Veil(Option<u32>);

impl BandSink for Veil {
    fn name(&self) -> &'static str {
        "placeholder-steps"
    }
    fn steps(&self) -> u8 {
        14
    }
    fn prepare(&mut self, _: CardId, _: &mut dyn Art, _: &mut Vec<u8>) {}
    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
        Fake {
            cells: true,
            ..Fake::default()
        }
        .cells(&Band { step: 0, ..*band }, row)
    }
    fn draw(&mut self, prev: &[Band], next: &[Band], _: &mut dyn Art, out: &mut Vec<u8>) {
        if prev == next {
            return;
        }
        let old = self.0.take();
        for b in next.iter().filter(|b| b.step < b.steps) {
            let id = 0x10_0000 + u32::from(b.step);
            out.extend(format!("\x1b[{};{}H", b.row + 1, b.col + 1).bytes());
            out.extend(kitty::place(id, 1, b.cols, b.rows, 1, None));
            self.0 = Some(id);
        }
        if let Some(old) = old.filter(|o| self.0 != Some(*o)) {
            out.extend(kitty::delete_placement(old, 1));
        }
    }
    fn reset(&mut self, _: &mut Vec<u8>) {}
    fn leave(&mut self, _: &mut Vec<u8>) {}
}

#[test]
fn a_fades_step_is_one_small_update_that_rewrites_no_cell() {
    let (mut encoder, mut veil) = (Encoder::default(), Veil(None));
    let mut f = blank(42, 120);
    put(&mut f, 1, 2, "text above");
    put(&mut f, 40, 2, "> the input box");
    f.cursor = Cursor {
        row: 40,
        col: 4,
        shown: true,
        ..Cursor::default()
    };
    f.bands = vec![Band {
        steps: 14,
        ..band(10, 4, 22, 60)
    }];
    encoder.frame(&f, &mut veil, &mut NoArt);
    for step in 1..=14 {
        f.bands[0].step = step;
        let out = encoder.frame(&f, &mut veil, &mut NoArt);
        assert!(out.len() <= 130, "step {step}: {} bytes", out.len());
        let text = String::from_utf8(out.clone()).unwrap();
        assert!(text.starts_with("\x1b[?2026h") && text.ends_with("\x1b[41;5H\x1b[?2026l"));
        assert_eq!(text.matches("\x1b[?2026").count(), 2);
        let written = pieces(&out)
            .unwrap()
            .into_iter()
            .any(|p| matches!(p, Piece::Text(_)));
        assert!(!written, "step {step} writes a cell: {text:?}");
    }
    assert_eq!(encoder.frame(&f, &mut veil, &mut NoArt), b"");
}

#[test]
fn a_scroll_in_a_fade_moves_cells_and_veil_in_one_update() {
    let (mut encoder, mut veil) = (Encoder::default(), Veil(None));
    let mut f = blank(42, 120);
    f.bands = vec![Band {
        steps: 14,
        step: 3,
        ..band(10, 4, 22, 60)
    }];
    encoder.frame(&f, &mut veil, &mut NoArt);
    f.bands[0].row = 9;
    f.bands[0].step = 4;
    let text = String::from_utf8(encoder.frame(&f, &mut veil, &mut NoArt)).unwrap();
    assert_eq!(text.matches("\x1b[?2026").count(), 2);
    let cells = text.rfind(kitty::PLACEHOLDER).unwrap();
    let veil = text.find("\x1b[10;5H\x1b_Ga=p").unwrap();
    assert!(cells < veil, "{text:?}");
    assert_eq!(text.matches(kitty::PLACEHOLDER).count(), 22 * 60);
}

#[test]
fn the_marks_are_in_order_so_they_can_be_searched() {
    assert!(crate::diacritics::DIACRITICS.is_sorted());
}

/// `cargo test --release -- --ignored --nocapture frame_time`.
#[test]
#[ignore = "a measure, not a check"]
fn frame_time() {
    let mut base = blank(60, 200);
    for y in 0..60 {
        put(
            &mut base,
            y,
            0,
            &format!("{y} {}", "words on a row ".repeat(12)),
        );
    }
    base.cursor.shown = true;
    let mut scenes: Vec<(&str, Frame)> = vec![("unchanged", base.clone())];
    let mut add = |what, change: &dyn Fn(&mut Frame)| {
        let mut f = base.clone();
        change(&mut f);
        scenes.push((what, f));
    };
    add("spinner", &|f| put(f, 55, 2, "⠋"));
    add("a typed character", &|f| {
        put(f, 58, 190, "x");
        f.cursor.col = 191;
    });
    add("a typed line", &|f| {
        put(f, 58, 0, &"typed text ".repeat(17));
    });
    add("scroll by one", &|f| {
        f.cells.copy_within(200.., 0);
    });
    add("a page", &|f| {
        for c in f.cells.iter_mut().filter(|c| !c.text.is_blank()) {
            c.text = Text::new("y");
        }
    });
    add("a card of 22 by 60", &|f| {
        f.bands = vec![band(10, 2, 22, 60)];
    });
    for (what, other) in scenes {
        for whole in [false, true] {
            if whole && what != "unchanged" {
                continue;
            }
            let mut lab = Lab::new(60, 200);
            lab.sink.cells = true;
            let mut times = Vec::new();
            let mut bytes = 0;
            for n in 0..400 {
                let next = if n % 2 == 0 { &base } else { &other };
                if whole {
                    lab.encoder.reset();
                }
                let start = std::time::Instant::now();
                let out = lab.encoder.frame(next, &mut lab.sink, &mut NoArt);
                times.push(start.elapsed());
                bytes = bytes.max(if n > 1 { out.len() } else { 0 });
            }
            times.sort();
            let what = if whole { "a resize (whole)" } else { what };
            println!(
                "{what}: p50 {:?} p99 {:?}, {bytes} bytes",
                times[200], times[396]
            );
        }
    }
}

/// No card is this session's.
struct NoCards;

impl Art for NoCards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

impl Deck for NoCards {
    fn card(&mut self, _: &str) -> Option<Card> {
        None
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        Vec::new()
    }
}

/// Writes, for every `<name>.in` of the folder `TILES_AB` names, what the
/// agent wrote up to a few places (`<name>.<n>.s`) and what the pipe writes
/// for it (`<name>.<n>.c`), for a real terminal to draw one after the other.
#[test]
#[ignore = "writes files for a real terminal to draw"]
fn ab_streams() {
    let dir = std::path::PathBuf::from(std::env::var_os("TILES_AB").expect("TILES_AB"));
    let (rows, cols) = (42, 120);
    // The terminal's own name, for what it takes a cluster to be wide.
    let facts = Facts {
        version: std::env::var("TILES_AB_VERSION").ok(),
        ..Facts::default()
    };
    let mut names: Vec<_> = std::fs::read_dir(dir.join("in"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    for path in names {
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let synthetic = name.starts_with("synth");
        for (n, part) in [35, 65, 90, 100].into_iter().enumerate() {
            if synthetic && part < 100 {
                continue;
            }
            let mut end = bytes.len() * part / 100;
            // Between two sequences, at the end of an update where one is
            // near.
            let update = bytes[end..]
                .windows(8)
                .take(20_000)
                .position(|w| w == b"\x1b[?2026l");
            end = match update {
                Some(at) => end + at + 8,
                None => bytes[end..]
                    .windows(2)
                    .position(|w| w == b"\x1b[")
                    .map_or(bytes.len(), |at| end + at),
            };
            let cut = &bytes[..end];
            let mut pipe = Pipe::new((rows, cols), facts.clone(), Box::new(Precut::new(0)), None);
            let mut out = pipe.enter();
            let mut now = Duration::ZERO;
            for chunk in cut.chunks(1024) {
                now += Duration::from_millis(10);
                out.extend(pipe.feed(chunk, now).to_terminal);
                out.extend(pipe.frame(&mut NoCards, now));
            }
            now += Duration::from_secs(20);
            out.extend(pipe.frame(&mut NoCards, now));
            std::fs::write(dir.join(format!("out/{name}.{n}.s")), cut).unwrap();
            std::fs::write(dir.join(format!("out/{name}.{n}.c")), out).unwrap();
        }
    }
}

/// Any card's picture, as bytes.
struct AnyArt;

impl Art for AnyArt {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(card.to_be_bytes().to_vec())
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

/// In a terminal that keeps a picture a cell (xterm.js), the cells a card's
/// picture leaves when it goes are written again as the screen stands, in
/// the update that deletes it and before that update's pictures: the next
/// card's picture over some of them keeps them. Elsewhere none is, nor in
/// a frame written whole, whose clear took every cell's picture.
#[test]
fn a_deleted_pictures_cells_are_written_again_before_the_new_pictures() {
    let old = Band {
        card: CARD,
        ..band(1, 0, 3, 10)
    };
    let new = Band {
        card: CARD + 2,
        ..band(2, 5, 3, 10)
    };
    let mut f = blank(6, 20);
    put(&mut f, 1, 0, "ab");
    let mut first = f.clone();
    first.bands = vec![old];
    let mut then = f;
    then.bands = vec![new];
    let whole: Vec<Vec<u8>> = [true, false]
        .into_iter()
        .map(|per_cell| {
            let mut encoder = Encoder::default();
            let mut sink = Precut::new(0).per_cell(per_cell);
            encoder.frame(&first, &mut sink, &mut AnyArt);
            encoder.reset();
            encoder.frame(&then, &mut sink, &mut AnyArt)
        })
        .collect();
    assert_eq!(whole[0], whole[1], "a frame written whole");
    for per_cell in [true, false] {
        let mut encoder = Encoder::default();
        let mut sink = Precut::new(0).per_cell(per_cell);
        encoder.frame(&first, &mut sink, &mut AnyArt);
        let out =
            String::from_utf8_lossy(&encoder.frame(&then, &mut sink, &mut AnyArt)).into_owned();
        let placed = out.find("a=T").expect("the new card's picture");
        let deleted = out.find("a=d").expect("the old card's goes");
        assert!(placed < deleted, "{out:?}");
        if !per_cell {
            assert!(!out.contains("ab"), "no cell written again: {out:?}");
            continue;
        }
        // Rows 2 to 4, the old picture's, written up to the new one's
        // column on the rows it covers, from what the screen holds.
        let rows = [
            ("\x1b[2;1Hab", "        "),
            ("\x1b[3;1H", "     "),
            ("\x1b[4;1H", "     "),
        ];
        let mut from = 0;
        for (at, cells) in rows {
            let write = format!("{at}{cells}");
            let found = out[from..].find(&write).map(|i| i + from);
            let found = found.unwrap_or_else(|| panic!("{write:?} in {out:?}"));
            assert!(found < placed, "before the pictures: {out:?}");
            from = found + write.len();
        }
        assert!(
            !out[from..placed].contains(' '),
            "no cell under the new picture: {out:?}"
        );
    }
}
