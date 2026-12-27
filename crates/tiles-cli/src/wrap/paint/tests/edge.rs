//! Pre-cut: a card moved or cut on screen, read by a model terminal that
//! keeps each picture by its image id, stacking order and cells, and knows
//! which card rows each shows. Three judges, at every point a terminal may
//! draw (at ground, outside a synchronized update):
//!
//! - no picture of the card shows on a screen row outside its block's place,
//!   over the harness's text (the stale edge a replaced picture left);
//! - in a terminal that draws a picture only once it has decoded it, as Warp
//!   does, no row of the card's body that showed a picture loses it while
//!   the card is still there (ADR-044's blank);
//! - once the card has shown, its block on screen is never left with no
//!   picture of it, between one placement and the next.
//!
//! A delete that frees an image's data (`d=I`) frees too, as kitty 0.32.2
//! does, every image that has no placement, such as an entrance's frames
//! sent ahead.
//!
//! The terminal moves a picture with the lines of its text, as the kitty
//! graphics protocol asks of a scroll: a full-screen scroll takes every
//! picture with it; a scroll inside the margins (a line feed at the bottom
//! margin, a reverse index at the top one, `CSI S` or `T`) takes only the
//! pictures wholly inside them, deletes one moved wholly out of them and
//! clips one moved partly out; an insert or delete of lines (`CSI L`, `M`)
//! moves the lines from the cursor's to the bottom margin the same way, as
//! a terminal that keeps a picture on its cells does (`WezTerm`, VS Code's
//! xterm.js; kitty itself leaves its pictures where they are there); and a
//! reset (`ESC c`) clears every picture.
//!
//! ADR-161, ADR-194.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::wrap::escape::Tracker;
use crate::wrap::paint::{GONE, MOVES_KEPT};

/// What a picture shows: card rows from `first`, from 1, `count` of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shows {
    first: u16,
    count: u16,
}

/// One placement of an image.
#[derive(Debug, Clone)]
struct Placed {
    image: u32,
    top: i32,
    rows: u16,
    /// Rows of the image clipped off its top by a scroll inside the
    /// margins.
    clipped: u16,
    /// When a later placement first went up over any of its screen rows.
    under: Option<u64>,
}

/// A terminal with pictures.
struct Term {
    cells: vt100::Parser,
    tracker: Tracker,
    seq: Vec<u8>,
    /// Inside a synchronized update.
    sync: bool,
    /// How long after its data came a picture can be drawn: 0 for one that
    /// draws it at once, as Rex and `WezTerm`; some time for one that decodes
    /// it first, as Warp (ADR-044).
    decode_ms: u64,
    /// Each image held: what it shows, and from when it can be drawn.
    images: HashMap<u32, (Shows, u64)>,
    /// Every image id sent.
    sent: HashSet<u32>,
    /// A command not ended yet: its keys and payload so far.
    partial: Option<(String, String)>,
    placed: Vec<Placed>,
    /// The scroll margins, from 0, when set.
    margins: Option<(u16, u16)>,
    /// Each move of lines so far, for the judges to follow the rows they
    /// saw.
    moves: Vec<Lines>,
    /// Synchronized updates ended.
    ends: usize,
    ms: u64,
    /// The card's rows.
    card: u16,
}

/// What the fake's picture `png` shows, of a card of `card` rows: the whole
/// card, a band of it, an entrance frame or a band of one.
fn shows(png: &[u8], card: u16) -> Shows {
    let text = String::from_utf8_lossy(png);
    let words: Vec<&str> = text.split_whitespace().collect();
    match words.as_slice() {
        ["band", first, count] | ["frame", _, "band", first, count] => Shows {
            first: first.parse::<u16>().unwrap() + 1,
            count: count.parse().unwrap(),
        },
        _ => Shows {
            first: 1,
            count: card,
        },
    }
}

fn unbase64(text: &str) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let bits: Vec<u8> = text.bytes().filter_map(value).collect();
    bits.chunks(4)
        .flat_map(|q| {
            let n = q
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, v)| n | (u32::from(*v) << (18 - 6 * i)));
            n.to_be_bytes()[1..q.len()].to_vec()
        })
        .collect()
}

/// Where each card row of `id` stands on the harness's screen: the screen
/// row of its first row, above the screen when negative, if any of its
/// tokens is on screen.
fn block_top(screen: &vt100::Screen, id: &str) -> Option<i32> {
    let (rows, cols) = screen.size();
    let key = format!("[tile:{id} ");
    (0..rows).find_map(|y| {
        let text = screen.contents_between(y, 0, y, cols);
        let at = text.find(&key)? + key.len();
        let row: i32 = text.get(at..at + 2)?.parse().ok()?;
        Some(i32::from(y) - row + 1)
    })
}

impl Term {
    fn new(rows: u16, cols: u16, decode_ms: u64, card: u16) -> Self {
        Self {
            cells: vt100::Parser::new(rows, cols, 0),
            tracker: Tracker::default(),
            seq: Vec::new(),
            sync: false,
            decode_ms,
            images: HashMap::new(),
            sent: HashSet::new(),
            partial: None,
            placed: Vec::new(),
            margins: None,
            moves: Vec::new(),
            ends: 0,
            ms: 0,
            card,
        }
    }

    fn kitty(&mut self, body: &str) {
        let (keys, payload) = body.split_once(';').unwrap_or((body, ""));
        let more = keys.split(',').any(|kv| kv == "m=1");
        let (keys, mut data) = match self.partial.take() {
            Some((first, data)) => (first, data),
            None => (keys.to_string(), String::new()),
        };
        data.push_str(payload);
        if more {
            self.partial = Some((keys, data));
            return;
        }
        let get = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
        };
        let num = |k: &str| get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let image = u32::try_from(num("i")).unwrap();
        if matches!(get("a"), Some("t" | "T")) {
            self.sent.insert(image);
            let what = shows(&unbase64(&data), self.card);
            self.images.insert(image, (what, self.ms + self.decode_ms));
        }
        match get("a") {
            Some("T" | "p") if self.images.contains_key(&image) => {
                let (y, _) = self.cells.screen().cursor_position();
                let (top, rows) = (i32::from(y), u16::try_from(num("r")).unwrap());
                for p in &mut self.placed {
                    if p.under.is_none()
                        && p.top < top + i32::from(rows)
                        && top < p.top + i32::from(p.rows)
                    {
                        p.under = Some(self.ms);
                    }
                }
                self.placed.push(Placed {
                    image,
                    top,
                    rows,
                    clipped: 0,
                    under: None,
                });
            }
            Some("d") => {
                let placement = num("p");
                let one = get("d") == Some("i") && placement != 0;
                self.placed.retain(|p| p.image != image || one);
                if get("d") == Some("I") {
                    // As kitty 0.32.2 does: the delete frees, with the image
                    // named, every image that has no placement, so an
                    // entrance's frames sent ahead go too.
                    let placed = &self.placed;
                    self.images
                        .retain(|id, _| *id != image && placed.iter().any(|p| p.image == *id));
                }
            }
            _ => {}
        }
    }

    /// Reads `bytes`, calling `check` at each point the terminal may draw:
    /// at ground, outside a synchronized update.
    fn process(&mut self, bytes: &[u8], mut check: impl FnMut(&Self)) {
        for &b in bytes {
            let ground = self.tracker.ground();
            let (y0, x0) = self.cells.screen().cursor_position();
            let cols = self.cells.screen().size().1;
            let (top, bottom) = self.region();
            self.tracker.feed(&[b]);
            self.cells.process(&[b]);
            if ground && b != 0x1b {
                // A line feed on the bottom margin, or a character written
                // there past its last column, which wraps, scrolls the
                // pictures with the text.
                let wraps = (0x20..0x7f).contains(&b) && x0 >= cols;
                if (matches!(b, 0x0a..=0x0c) || wraps) && y0 == bottom {
                    self.lines(top, 1);
                }
            } else {
                self.seq.push(b);
                if self.tracker.ground() {
                    let seq = String::from_utf8_lossy(&std::mem::take(&mut self.seq)).into_owned();
                    self.moved(&seq, y0, (top, bottom));
                    if let Some(body) = seq.strip_prefix("\x1b_G") {
                        self.kitty(body.trim_end_matches("\x1b\\"));
                    } else if seq == "\x1b[?2026h" {
                        self.sync = true;
                    } else if seq == "\x1b[?2026l" {
                        self.sync = false;
                        self.ends += 1;
                    }
                }
            }
            if self.tracker.ground() && !self.sync {
                check(self);
            }
        }
    }

    /// The scroll margins, from 0: the screen's edges when none are set.
    fn region(&self) -> (u16, u16) {
        let rows = self.cells.screen().size().0;
        self.margins.unwrap_or((0, rows.saturating_sub(1)))
    }

    /// Follows the sequence `seq`, just read with the cursor on row `y`
    /// and the margins `(top, bottom)`, where it moves lines or sets the
    /// margins.
    fn moved(&mut self, seq: &str, y: u16, (top, bottom): (u16, u16)) {
        match seq {
            "\x1bD" | "\x1bE" if y == bottom => self.lines(top, 1),
            "\x1bM" if y == top => self.lines(top, -1),
            "\x1bc" => {
                self.margins = None;
                self.placed.clear();
                self.moves.push(Lines::Cleared);
            }
            _ => {
                let Some(body) = seq.strip_prefix("\x1b[") else {
                    return;
                };
                let Some(last) = body.chars().last() else {
                    return;
                };
                let params = &body[..body.len() - last.len_utf8()];
                if !params.bytes().all(|c| c.is_ascii_digit() || c == b';') {
                    return;
                }
                let mut each = params.split(';').map(|p| p.parse::<i32>().unwrap_or(0));
                let n = each.next().unwrap_or(0).max(1);
                let inside = (top..=bottom).contains(&y);
                match last {
                    'S' => self.lines(top, n),
                    'T' => self.lines(top, -n),
                    'L' if inside => self.lines(y, -n),
                    'M' if inside => self.lines(y, n),
                    'r' => {
                        let rows = self.cells.screen().size().0;
                        let t = u16::try_from(n - 1).unwrap_or(0);
                        let b = each
                            .next()
                            .filter(|b| *b > 0)
                            .map_or(rows - 1, |b| u16::try_from(b - 1).unwrap_or(rows - 1));
                        self.margins = (t < b && !(t == 0 && b + 1 >= rows)).then_some((t, b));
                    }
                    _ => {}
                }
            }
        }
    }

    /// Moves the lines from `top` to the bottom margin up `up` lines (down
    /// when negative), and the pictures on them: with the margins at the
    /// screen's edges every picture moves, one in the scrollback staying
    /// there on a move down; inside other margins only those wholly inside
    /// them move, and one moved out of them is deleted, or clipped where
    /// it is partly out.
    fn lines(&mut self, top: u16, up: i32) {
        let rows = self.cells.screen().size().0;
        let bottom = self.region().1;
        let whole = top == 0 && bottom + 1 >= rows;
        let (t, b) = (i32::from(top), i32::from(bottom));
        self.moves.push(Lines::Moved {
            top: t,
            bottom: b,
            up,
            whole,
        });
        self.placed.retain_mut(|p| {
            let end = p.top + i32::from(p.rows) - 1;
            if whole {
                if up > 0 || end >= 0 {
                    p.top -= up;
                }
                return true;
            }
            if p.top < t || end > b {
                return true;
            }
            p.top -= up;
            let end = p.top + i32::from(p.rows) - 1;
            if end < t || p.top > b {
                return false;
            }
            if p.top < t {
                let cut = u16::try_from(t - p.top).unwrap();
                p.clipped += cut;
                p.rows -= cut;
                p.top = t;
            }
            if end > b {
                p.rows -= u16::try_from(end - b).unwrap();
            }
            true
        });
    }

    /// Each screen row a picture the terminal draws now covers, with the
    /// card row it shows there.
    fn drawn(&self) -> Vec<(i32, u16)> {
        let rows = i32::from(self.cells.screen().size().0);
        self.placed
            .iter()
            .filter_map(|p| {
                let (what, from) = self.images.get(&p.image)?;
                (self.ms >= *from).then_some((p, *what))
            })
            .flat_map(|(p, what)| {
                let shown = what.count.saturating_sub(p.clipped);
                (0..p.rows.min(shown))
                    .map(move |i| (p.top + i32::from(i), what.first + p.clipped + i))
            })
            .filter(|(y, _)| (0..rows).contains(y))
            .collect()
    }
}

/// A move of the terminal's lines.
#[derive(Debug, Clone, Copy)]
enum Lines {
    /// Lines `top` to `bottom` moved up `up` lines (down when negative);
    /// `whole` when they are the screen's, so that a line moved off the
    /// top goes to the scrollback rather than away.
    Moved {
        top: i32,
        bottom: i32,
        up: i32,
        whole: bool,
    },
    /// A reset cleared the screen.
    Cleared,
}

impl Lines {
    /// Where a row at `y` stands after this move: `None` once it is no
    /// longer on screen or in the scrollback.
    fn follow(self, y: i32) -> Option<i32> {
        match self {
            Lines::Moved {
                top,
                bottom,
                up,
                whole,
            } => {
                if !(top..=bottom).contains(&y) {
                    return Some(y);
                }
                let to = y - up;
                (whole && to < top || (top..=bottom).contains(&to)).then_some(to)
            }
            Lines::Cleared => None,
        }
    }
}

/// A screen of `rows` by `cols` the harness draws whole, as `OpenCode` does
/// under the wheel: lines of the reply, with card `a1b2c3`'s block of
/// `card` rows from screen row `top` (above the screen when negative), in
/// one synchronized update.
fn screen(rows: u16, card: u16, top: i32) -> Vec<u8> {
    let mut out = String::from("\x1b[?2026h");
    for y in 0..rows {
        let _ = write!(out, "\x1b[{};1H", y + 1);
        let row = i32::from(y) - top + 1;
        if (1..=i32::from(card)).contains(&row) {
            let _ = write!(out, "[tile:a1b2c3 {row:02}/{card:02}]");
        } else {
            let _ = write!(out, "reply line {}", i32::from(y) - top);
        }
        out.push_str("\x1b[K");
    }
    out.push_str("\x1b[?2026l");
    out.into_bytes()
}

/// [`screen`]'s screen of 60 columns with the block's tokens from column
/// `col` (from 0) and, when `panel` is given, a panel's text from that
/// column on every row, which bounds the card's width there.
fn screen_beside(card: u16, top: i32, col: u16, panel: Option<u16>) -> Vec<u8> {
    let mut out = String::from("\x1b[?2026h");
    for y in 0..24u16 {
        let row = i32::from(y) - top + 1;
        let _ = write!(out, "\x1b[{};1H\x1b[K", y + 1);
        if (1..=i32::from(card)).contains(&row) {
            let _ = write!(
                out,
                "\x1b[{};{}H[tile:a1b2c3 {row:02}/{card:02}]",
                y + 1,
                col + 1
            );
        } else {
            let _ = write!(out, "reply line {}", i32::from(y) - top);
        }
        if let Some(x) = panel {
            let _ = write!(out, "\x1b[{};{}H| panel", y + 1, x + 1);
        }
    }
    out.push_str("\x1b[?2026l");
    out.into_bytes()
}

/// What the judges found over a run.
#[derive(Debug, Default)]
struct Found {
    /// Points at which a picture of the card showed on a row outside its
    /// block's place, and the most such rows at one point.
    stale_points: usize,
    stale_rows: usize,
    /// Points at which a row of the card's body that showed a picture lost
    /// it while its block was still there.
    blank_points: usize,
    /// Points at which, once the card had shown, no picture of it showed
    /// on any row of its block on screen, and the longest such stretch in
    /// ms.
    empty_points: usize,
    empty_ms: u64,
    /// The longest a placement stayed up after a later one went up over
    /// its rows, in ms.
    buried_ms: u64,
    /// Points checked.
    points: usize,
    /// Image ids sent over the run.
    ids: usize,
    /// The block's rows that showed a picture at the last point.
    shown_at_end: usize,
}

/// Feeds `steps` (a write of the harness, at a time in ms) through a
/// pre-cut painter with a `card`-row card into a terminal that decodes a
/// picture in `decode_ms`, ticking every [`TICK`], and judges every point.
/// The cutter makes what it was asked within a tick, as a release build
/// does, so the points do not hang on the test machine's load.
fn run(
    mut p: Painter<Fake>,
    rows: u16,
    cols: u16,
    card: u16,
    decode_ms: u64,
    steps: &[(u64, Vec<u8>)],
) -> Found {
    let mut term = Term::new(rows, cols, decode_ms, card);
    let mut harness = vt100::Parser::new(rows, cols, 0);
    let mut found = Found::default();
    // The card rows each screen row of the card's body (not its first or
    // last row, its shadow's margins) showed at the last point, and the
    // terminal's moves of lines by then.
    let mut before: HashMap<i32, u16> = HashMap::new();
    let mut seen = 0;
    // Whether the card has shown in its block, and since when its block
    // on screen has shown no picture of it.
    let mut shown_once = false;
    let mut empty_since: Option<u64> = None;
    let end = steps.last().map_or(0, |(t, _)| *t) + 200;
    let mut feeds = steps.iter().peekable();
    let mut t = 0;
    while t <= end {
        let now = Duration::from_millis(t);
        term.ms = t;
        let mut writes = Vec::new();
        if t % 50 == 0 {
            p.settle_cuts();
            writes.push((p.tick(now), vec![block_top(harness.screen(), "a1b2c3")]));
        }
        loop {
            for (out, places) in writes.drain(..) {
                let ends = term.ends;
                term.process(&out, |term| {
                    // The block's place as of the harness's updates the
                    // terminal has ended so far in this write.
                    let place: Option<i32> = places[(term.ends - ends).min(places.len() - 1)];
                    found.points += 1;
                    let buried = term.placed.iter().filter_map(|p| p.under);
                    found.buried_ms = buried
                        .map(|at| term.ms - at)
                        .fold(found.buried_ms, u64::max);
                    let drawn = term.drawn();
                    let inside =
                        |y: i32| place.is_some_and(|top| (top..top + i32::from(card)).contains(&y));
                    let mut outside: Vec<i32> = drawn
                        .iter()
                        .map(|(y, _)| *y)
                        .filter(|y| !inside(*y))
                        .collect();
                    outside.sort_unstable();
                    outside.dedup();
                    if !outside.is_empty() {
                        found.stale_points += 1;
                        found.stale_rows = found.stale_rows.max(outside.len());
                    }
                    let shown: HashMap<i32, u16> = drawn.iter().copied().collect();
                    found.shown_at_end = shown.keys().filter(|y| inside(**y)).count();
                    let body = |y: i32| {
                        place.is_some_and(|top| {
                            let row = y - top + 1;
                            row > 1 && row < i32::from(card)
                        })
                    };
                    let moves = &term.moves[seen..];
                    let lost = before
                        .keys()
                        .filter_map(|&y| moves.iter().try_fold(y, |y, m| m.follow(y)))
                        .any(|y| y >= 0 && body(y) && !shown.contains_key(&y));
                    if lost {
                        found.blank_points += 1;
                    }
                    let rows = i32::from(term.cells.screen().size().0);
                    let on_screen = (0..rows).any(inside);
                    let any = drawn.iter().any(|(y, _)| inside(*y));
                    shown_once |= any;
                    if shown_once && on_screen && !any {
                        found.empty_points += 1;
                        let since = *empty_since.get_or_insert(term.ms);
                        found.empty_ms = found.empty_ms.max(term.ms - since);
                    } else {
                        empty_since = None;
                    }
                    seen = term.moves.len();
                    before = shown.into_iter().filter(|(y, _)| body(*y)).collect();
                });
            }
            match feeds.peek() {
                Some((at, bytes)) if *at <= t => {
                    p.set_now(now);
                    // The place before the write, then after each update
                    // in it that ends, then after all of it.
                    let mut places = vec![block_top(harness.screen(), "a1b2c3")];
                    let end = b"\x1b[?2026l";
                    let mut rest = bytes.as_slice();
                    while let Some(at) = rest.windows(end.len()).position(|w| w == end) {
                        harness.process(&rest[..at + end.len()]);
                        places.push(block_top(harness.screen(), "a1b2c3"));
                        rest = &rest[at + end.len()..];
                    }
                    harness.process(rest);
                    places.push(block_top(harness.screen(), "a1b2c3"));
                    writes.push((p.feed(bytes), places));
                    feeds.next();
                }
                _ => break,
            }
        }
        t += 10;
    }
    found.ids = term.sent.len();
    found
}

/// A 10-row card typed whole at screen row 4 and left there 200 ms, then
/// moved by the harness drawing its screen again, three rows a step, every
/// 20 ms: up past the screen's top, so it is cut, and back down.
fn wheel() -> Vec<(u64, Vec<u8>)> {
    let tops = [4, 1, -2, -5, -2, 1, 4, 7, 10, 7, 4];
    let mut steps = vec![(100, screen(24, 10, 4))];
    steps.extend(
        tops.iter()
            .enumerate()
            .map(|(i, top)| (300 + 20 * i as u64, screen(24, 10, *top))),
    );
    steps
}

fn wheel_painter(frames: u16) -> Painter<Fake> {
    let fake = Fake {
        rows: 10,
        frames,
        ..Fake::default()
    };
    let mut p = Painter::new(24, 60, Route::KittyPrecut, fake);
    if frames > 0 {
        p.pictures.fresh = vec!["a1b2c3".into()];
        p.with_motion(None)
    } else {
        p
    }
}

#[test]
fn precut_a_moved_card_leaves_no_picture_over_the_text() {
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(0), 24, 60, 10, decode_ms, &wheel());
        assert!(found.points > 0);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
    }
}

#[test]
fn precut_a_moved_card_is_never_blank_where_it_was_drawn() {
    let found = run(wheel_painter(0), 24, 60, 10, 40, &wheel());
    assert!(found.points > 0);
    assert_eq!(found.blank_points, 0, "{found:?}");
}

#[test]
fn precut_a_card_moved_during_its_entrance_leaves_no_picture_over_the_text() {
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(6), 24, 60, 10, decode_ms, &wheel());
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
        assert_eq!(
            (found.empty_points, found.blank_points),
            (0, 0),
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// A 10-row card typed whole at screen row 4 and left there while its
/// entrance plays: each frame goes up over the last, which goes a tick
/// later. Deleting it with `d=I`, as the painter did, freed in kitty every
/// frame still sent ahead, so each placement after found no image and the
/// block stood empty until the crisp card.
#[test]
fn precut_an_entrance_never_leaves_its_block_empty_between_frames() {
    let steps = vec![(100, screen(24, 10, 4)), (800, screen(24, 10, 4))];
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(6), 24, 60, 10, decode_ms, &steps);
        assert!(found.points > 0);
        assert_eq!(
            (found.empty_points, found.blank_points),
            (0, 0),
            "decoding in {decode_ms} ms, the block stood empty up to {} ms: {found:?}",
            found.empty_ms
        );
    }
}

/// A 23-row block typed a row every 20 ms at the foot of a full screen, so
/// each row scrolls the screen and the card up a row while its entrance
/// plays, then a reply streamed under it, a line every 20 ms.
#[test]
fn precut_a_card_typed_and_streamed_under_leaves_no_picture_over_the_text() {
    for decode_ms in [0, 40] {
        let fake = Fake {
            rows: 23,
            frames: 6,
            ..Fake::default()
        };
        let p = Painter::new(30, 40, Route::KittyPrecut, fake).with_motion(None);
        let mut steps = vec![(0, b"\r\n".repeat(29))];
        for row in 1..=23u64 {
            steps.push((
                20 * row,
                format!("[tile:a1b2c3 {row:02}/23]\r\n").into_bytes(),
            ));
        }
        for line in 0..30u64 {
            steps.push((480 + 20 * line, format!("reply {line}\r\n").into_bytes()));
        }
        let found = run(p, 30, 40, 23, decode_ms, &steps);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
        assert_eq!(
            (found.empty_points, found.blank_points),
            (0, 0),
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// The wheel's steps reaching the wrapper two and three to a read, as
/// `OpenCode`'s did: each update is painted before its end, and no update's
/// end shows a picture of the card off its place.
#[test]
fn precut_a_card_moved_in_reads_of_several_updates_leaves_no_picture_over_the_text() {
    let steps = wheel();
    let mut reads: Vec<(u64, Vec<u8>)> = vec![steps[0].clone()];
    for group in steps[1..].chunks(3) {
        reads.push((
            group[0].0,
            group.iter().flat_map(|(_, b)| b.clone()).collect(),
        ));
    }
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(0), 24, 60, 10, decode_ms, &reads);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// A 10-row card typed whole at screen row 11, the cursor put on the last
/// row's first column once the card has shown, then a reply line written
/// there, 150 characters on a 60-column screen: it wraps past the last
/// column twice, so the screen and the card scroll up two rows with no line
/// feed, and the card is placed again where its rows now stand.
#[test]
fn precut_a_card_scrolled_by_a_wrapping_line_is_never_blank_where_it_was_drawn() {
    let steps = vec![
        (100, screen(24, 10, 10)),
        (200, b"\x1b[24;1H".to_vec()),
        (300, "w".repeat(150).into_bytes()),
    ];
    let found = run(wheel_painter(0), 24, 60, 10, 40, &steps);
    assert!(found.points > 0);
    assert_eq!(found.blank_points, 0, "{found:?}");
    assert_eq!(found.stale_points, 0, "{found:?}");
}

/// A 10-row card on an 80-column screen at screen row 5, then a rule of 80
/// `─` (U+2500, three bytes each) drawn on the last row: it fills the row
/// to its last column and wraps nothing, so nothing scrolls. The card then
/// moves up three rows; its old bottom rows, which nothing covers, go in
/// the update that places it.
#[test]
fn precut_a_full_width_rule_on_the_last_row_leaves_no_picture_over_the_text() {
    let steps = vec![
        (100, screen(24, 10, 4)),
        (200, format!("\x1b[24;1H{}", "─".repeat(80)).into_bytes()),
        (300, screen(24, 10, 1)),
    ];
    for decode_ms in [0, 40] {
        let p = Painter::new(
            24,
            80,
            Route::KittyPrecut,
            Fake {
                rows: 10,
                ..Fake::default()
            },
        );
        let found = run(p, 24, 80, 10, decode_ms, &steps);
        assert!(found.points > 0);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// A 10-row card of 40 columns typed whole at screen row 4 from column 0,
/// then placed again where it stands 30 columns wide, a panel's text from
/// column 30 bounding it; then 40 wide from column 6; then three rows up,
/// 30 wide from column 2. Each old row a body row of the new picture
/// overlaps stays under it a tick, so a terminal that draws a picture only
/// once it has decoded it never loses a body row, and it goes at the
/// tick's paint. Deleting the old rows not inside the new picture's
/// columns at once, as the painter did, left the card blank in Warp.
#[test]
fn precut_a_card_placed_again_narrower_or_at_another_column_is_never_blank() {
    let steps = vec![
        (100, screen_beside(10, 4, 0, None)),
        (300, screen_beside(10, 4, 0, Some(30))),
        (400, screen_beside(10, 4, 6, None)),
        (500, screen_beside(10, 1, 2, Some(32))),
    ];
    for decode_ms in [0, 40] {
        let fake = Fake {
            rows: 10,
            cols: 40,
            ..Fake::default()
        };
        let p = Painter::new(24, 60, Route::KittyPrecut, fake);
        let found = run(p, 24, 60, 10, decode_ms, &steps);
        assert!(found.points > 0);
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
        assert!(
            found.buried_ms <= 50,
            "decoding in {decode_ms} ms, an old row stayed over a tick: {found:?}"
        );
    }
}

/// The wheel turned for six seconds, 300 steps of three rows: the card,
/// placed again at every step, a picture a row, takes again the ids of the
/// rows it deleted on screen, so the run sends no more than 40 ids, four
/// times the card's rows (32 when this was written), where taking a new id
/// for each row placed sent 2730, and each id the session spends is one an
/// earlier session's card in Warp's scrollback may hold (ADR-044). No
/// picture shows off its place or leaves a row blank meanwhile.
#[test]
fn precut_a_long_scroll_of_a_moved_card_takes_a_bounded_run_of_ids() {
    let tops = [4, 1, -2, -5, -2, 1, 4, 7, 10, 7];
    let mut steps = vec![(100, screen(24, 10, 4))];
    steps.extend(
        tops.iter()
            .cycle()
            .take(300)
            .enumerate()
            .map(|(i, top)| (300 + 20 * i as u64, screen(24, 10, *top))),
    );
    for decode_ms in [0, 40] {
        let p = wheel_painter(0).with_session(0x1111);
        let found = run(p, 24, 60, 10, decode_ms, &steps);
        assert!(found.ids <= 40, "decoding in {decode_ms} ms: {found:?}");
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// The wheel turned for six seconds, 300 steps of ten rows, taking the
/// card off the screen's top and foot and back 75 times: a card that
/// leaves the screen gives back the ids of the rows it deleted there, so
/// the run sends no more than 40 ids, four times the card's rows (20 when
/// this was written), where spending them sent 538. No picture shows off
/// its place or leaves a row blank meanwhile.
#[test]
fn precut_a_card_scrolled_off_and_back_takes_a_bounded_run_of_ids() {
    let tops = [4, -6, -16, -6, 4, 14, 24, 14];
    let mut steps = vec![(100, screen(24, 10, 4))];
    steps.extend(
        tops.iter()
            .cycle()
            .take(300)
            .enumerate()
            .map(|(i, top)| (300 + 20 * i as u64, screen(24, 10, *top))),
    );
    for decode_ms in [0, 40] {
        let p = wheel_painter(0).with_session(0x1111);
        let found = run(p, 24, 60, 10, decode_ms, &steps);
        assert!(found.ids <= 40, "decoding in {decode_ms} ms: {found:?}");
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// A move of the lines the painter follows (ADR-194): a harness's bytes,
/// with the margins it sets first, that move a 10-row card's block typed
/// at screen row `from` (from 0) to row `to`.
struct LineMove {
    name: &'static str,
    margins: &'static str,
    from: i32,
    bytes: &'static str,
    to: i32,
}

/// Each move [`LineMove`] names: a scroll inside margins of rows 1 to 20
/// by line feeds at the bottom margin, `CSI S`, a reverse index at the top
/// margin and `CSI T`; an insert and a delete of lines over the block's
/// head; the reverse index and `CSI T` with no margins set.
const LINE_MOVES: [LineMove; 8] = [
    LineMove {
        name: "line feeds at the bottom margin",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[20;1H\n\n\n",
        to: 1,
    },
    LineMove {
        name: "CSI S inside the margins",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[3S",
        to: 1,
    },
    LineMove {
        name: "reverse indexes at the top margin",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[1;1H\x1bM\x1bM\x1bM",
        to: 7,
    },
    LineMove {
        name: "CSI T inside the margins",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[3T",
        to: 7,
    },
    LineMove {
        name: "CSI L over the block",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[2;1H\x1b[3L",
        to: 7,
    },
    LineMove {
        name: "CSI M over the block",
        margins: "\x1b[1;20r",
        from: 4,
        bytes: "\x1b[2;1H\x1b[3M",
        to: 1,
    },
    LineMove {
        name: "a reverse index with no margins",
        margins: "",
        from: 4,
        bytes: "\x1b[1;1H\x1bM\x1bM\x1bM",
        to: 7,
    },
    LineMove {
        name: "CSI T with no margins",
        margins: "",
        from: 4,
        bytes: "\x1b[3T",
        to: 7,
    },
];

/// A 10-row card typed whole, moved by each of [`LINE_MOVES`], whose
/// pictures the terminal takes with its lines, then drawn again by the
/// harness 20 ms later six rows away, within the tick: the picture the
/// painter placed again over the moved block, which the second placement
/// replaces, leaves no row over the text, since the painter knows where
/// each of its rows went. Before ADR-194 every row replaced after one of
/// these moves waited a tick, and showed over the text.
#[test]
fn precut_a_card_moved_inside_the_margins_leaves_no_picture_over_the_text() {
    let mut faults = Vec::new();
    for m in &LINE_MOVES {
        let again = if m.to < m.from { m.to + 6 } else { m.to - 6 };
        let steps = vec![
            (
                100,
                [m.margins.as_bytes(), &screen(24, 10, m.from)].concat(),
            ),
            (300, m.bytes.as_bytes().to_vec()),
            (320, screen(24, 10, again)),
        ];
        for decode_ms in [0, 40] {
            let found = run(wheel_painter(0), 24, 60, 10, decode_ms, &steps);
            assert!(found.points > 0);
            if found.stale_points > 0 || found.blank_points > 0 || found.shown_at_end != 10 {
                faults.push(format!("{}, decoding in {decode_ms} ms: {found:?}", m.name));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// A 10-row card typed whole above margins of rows 15 to 24, a log line
/// scrolled into them under it, so the card stays where it is, then the
/// card drawn again three rows lower: its old rows the new picture leaves
/// bare go in the update that places it. Before ADR-194 a scroll inside
/// the margins left the place of every picture up before it unknown, so
/// they all waited a tick over the text.
#[test]
fn precut_a_card_moved_after_a_scroll_under_it_leaves_no_picture_over_the_text() {
    let steps = vec![
        (
            100,
            [b"\x1b[15;24r".as_slice(), &screen(24, 10, 2)].concat(),
        ),
        (200, b"\x1b[24;1H\nlog line".to_vec()),
        (300, screen(24, 10, 5)),
    ];
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(0), 24, 60, 10, decode_ms, &steps);
        assert!(found.points > 0);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms, up to {} rows of the card showed off its place: {found:?}",
            found.stale_rows
        );
        assert_eq!(
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// A 10-row card typed whole, then `ESC c` and the same screen drawn
/// again in one read: a reset clears every picture, so the card goes up
/// again where it stands.
#[test]
fn precut_a_card_drawn_again_after_a_reset_shows_again() {
    let steps = vec![
        (100, screen(24, 10, 4)),
        (300, [b"\x1bc".as_slice(), &screen(24, 10, 4)].concat()),
        // A move of the cursor, a point once the picture has decoded.
        (400, b"\x1b[24;1H".to_vec()),
    ];
    for decode_ms in [0, 40] {
        let found = run(wheel_painter(0), 24, 60, 10, decode_ms, &steps);
        assert!(found.points > 0);
        assert_eq!(
            found.stale_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
        );
        assert_eq!(
            found.shown_at_end, 10,
            "decoding in {decode_ms} ms: {found:?}"
        );
    }
}

/// Where a picture's row the painter placed stands after each move of
/// lines it follows (ADR-194), from its record of them: inside margins of
/// rows 5 to 14 a row moves with its text and leaves with it, a row
/// outside them stays; over the whole screen a reverse index leaves the
/// scrollback where it is; an insert or delete of lines moves the lines
/// from the cursor's to the bottom margin, and none when the cursor is
/// outside the margins; a reset clears every row.
#[test]
fn precut_follows_each_move_of_lines_to_where_a_row_stands() {
    // The harness's bytes, then each row (from 0) and where it stands after
    // them: `None` when not known, `GONE` when off the screen for good.
    type Case = (&'static [u8], &'static [(u16, Option<i64>)]);
    let cases: [Case; 9] = [
        (
            b"\x1b[6;15r\x1b[15;1H\n",
            &[
                (3, Some(3)),
                (5, Some(GONE)),
                (10, Some(9)),
                (14, Some(13)),
                (20, Some(20)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[2S",
            &[(4, Some(4)), (6, Some(GONE)), (7, Some(5)), (15, Some(15))],
        ),
        (
            b"\x1b[6;15r\x1b[6;1H\x1bM",
            &[
                (5, Some(6)),
                (13, Some(14)),
                (14, Some(GONE)),
                (16, Some(16)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[3T",
            &[(5, Some(8)), (12, Some(GONE)), (2, Some(2))],
        ),
        (
            b"\x1b[6;15r\x1b[9;1H\x1b[2L",
            &[
                (7, Some(7)),
                (8, Some(10)),
                (13, Some(GONE)),
                (15, Some(15)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[9;1H\x1b[2M",
            &[
                (7, Some(7)),
                (8, Some(GONE)),
                (9, Some(GONE)),
                (10, Some(8)),
                (15, Some(15)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[3;1H\x1b[2L\x1b[18;1H\x1b[2M",
            &[(2, Some(2)), (8, Some(8)), (17, Some(17))],
        ),
        (
            b"\x1b[24;1H\n\n\x1b[H\x1bM",
            &[(1, Some(-1)), (5, Some(4)), (22, Some(21)), (23, Some(22))],
        ),
        (b"\x1b[6;15r\x1bc", &[(3, Some(GONE)), (10, Some(GONE))]),
    ];
    for (bytes, rows) in cases {
        let mut p = Painter::new(24, 60, Route::KittyPrecut, Fake::default());
        let stamp = p.stamp();
        let _ = p.feed(bytes);
        for &(y, at) in rows {
            assert_eq!(
                p.now_at(y, stamp),
                at,
                "{:?}: the row at {y}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}

/// The painter keeps only the newest [`MOVES_KEPT`] moves of lines: a
/// picture up before the oldest of them stands where is not known, so its
/// replaced rows wait a tick, as after a move not followed.
#[test]
fn precut_keeps_a_bounded_record_of_moves_of_lines() {
    let mut p = Painter::new(24, 60, Route::KittyPrecut, Fake::default());
    let _ = p.feed(b"\x1b[6;15r\x1b[15;1H");
    let stamp = p.stamp();
    let _ = p.feed(&b"\n".repeat(MOVES_KEPT + 500));
    assert_eq!(p.moves.len(), MOVES_KEPT);
    assert_eq!(p.now_at(3, stamp), None);
    assert_eq!(p.now_at(3, p.stamp()), Some(3));
    let _ = p.resize(24, 60);
    assert_eq!(p.now_at(3, p.stamp()), Some(3), "placed since the resize");
}

/// What the painter does with moves of lines at their edges, each checked
/// against what ECMA-48 and xterm do with the sequence: a count past the
/// region's height scrolls every line in it out, and leaves the lines
/// outside it alone; a line feed below the bottom margin, or a reverse index
/// above the top one, moves nothing; a sequence with a private marker
/// (`CSI > 1 T`, xterm's title-mode reset) or an intermediate byte
/// (`CSI 2 SP T`) is another control function and moves nothing; `CSI 0 S`
/// scrolls one line, as with no parameter.
#[test]
fn precut_follows_moves_of_lines_at_their_edges() {
    type Case = (&'static [u8], &'static [(u16, Option<i64>)]);
    let cases: [Case; 7] = [
        (
            b"\x1b[6;15r\x1b[70000S",
            &[
                (4, Some(4)),
                (5, Some(GONE)),
                (14, Some(GONE)),
                (15, Some(15)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[300T",
            &[
                (4, Some(4)),
                (5, Some(GONE)),
                (14, Some(GONE)),
                (15, Some(15)),
            ],
        ),
        (
            b"\x1b[6;15r\x1b[24;1H\n\n",
            &[(3, Some(3)), (10, Some(10)), (23, Some(23))],
        ),
        (
            b"\x1b[6;15r\x1b[1;1H\x1bM",
            &[(0, Some(0)), (5, Some(5)), (10, Some(10))],
        ),
        (b"\x1b[>1T", &[(0, Some(0)), (10, Some(10)), (23, Some(23))]),
        (b"\x1b[2 T", &[(0, Some(0)), (10, Some(10)), (23, Some(23))]),
        (
            b"\x1b[6;15r\x1b[0S",
            &[(5, Some(GONE)), (6, Some(5)), (14, Some(13))],
        ),
    ];
    for (bytes, rows) in cases {
        let mut p = Painter::new(24, 60, Route::KittyPrecut, Fake::default());
        let stamp = p.stamp();
        let _ = p.feed(bytes);
        for &(y, at) in rows {
            assert_eq!(
                p.now_at(y, stamp),
                at,
                "{:?}: the row at {y}",
                String::from_utf8_lossy(bytes)
            );
        }
    }
}
