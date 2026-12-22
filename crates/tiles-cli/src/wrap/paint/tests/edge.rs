//! Pre-cut: a card moved or cut on screen, read by a model terminal that
//! keeps each picture by its image id, stacking order and cells, and knows
//! which card rows each shows. Two judges, at every point a terminal may
//! draw (at ground, outside a synchronized update):
//!
//! - no picture of the card shows on a screen row outside its block's place,
//!   over the harness's text (the stale edge a replaced picture left);
//! - in a terminal that draws a picture only once it has decoded it, as Warp
//!   does, no row of the card's body that showed a picture loses it while
//!   the card is still there (ADR-044's blank).
//!
//! ADR-161.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::wrap::escape::Tracker;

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
    /// Lines the screen has scrolled up by.
    scrolled: i32,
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
            scrolled: 0,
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
                    under: None,
                });
            }
            Some("d") => {
                let placement = num("p");
                let one = get("d") == Some("i") && placement != 0;
                self.placed.retain(|p| p.image != image || one);
                if get("d") == Some("I") {
                    self.images.remove(&image);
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
            let (rows, cols) = self.cells.screen().size();
            self.tracker.feed(&[b]);
            self.cells.process(&[b]);
            if ground && b != 0x1b {
                // A line feed on the last row, or a character written there
                // past its last column, which wraps, scrolls the pictures
                // with the text.
                let wraps = (0x20..0x7f).contains(&b) && x0 >= cols;
                if (b == b'\n' || wraps) && y0 + 1 == rows {
                    self.scrolled += 1;
                    for p in &mut self.placed {
                        p.top -= 1;
                    }
                }
            } else {
                self.seq.push(b);
                if self.tracker.ground() {
                    let seq = String::from_utf8_lossy(&std::mem::take(&mut self.seq)).into_owned();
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
                (0..p.rows.min(what.count)).map(move |i| (p.top + i32::from(i), what.first + i))
            })
            .filter(|(y, _)| (0..rows).contains(y))
            .collect()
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
    /// The longest a placement stayed up after a later one went up over
    /// its rows, in ms.
    buried_ms: u64,
    /// Points checked.
    points: usize,
    /// Image ids sent over the run.
    ids: usize,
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
    // lines the screen had scrolled by then.
    let mut before: HashMap<i32, u16> = HashMap::new();
    let mut scrolled = 0;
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
                    let body = |y: i32| {
                        place.is_some_and(|top| {
                            let row = y - top + 1;
                            row > 1 && row < i32::from(card)
                        })
                    };
                    let up = term.scrolled - scrolled;
                    let lost = before
                        .keys()
                        .map(|y| y - up)
                        .any(|y| y >= 0 && body(y) && !shown.contains_key(&y));
                    if lost {
                        found.blank_points += 1;
                    }
                    scrolled = term.scrolled;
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
            found.blank_points, 0,
            "decoding in {decode_ms} ms: {found:?}"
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
            found.blank_points, 0,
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
