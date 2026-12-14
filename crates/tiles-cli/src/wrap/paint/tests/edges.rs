//! Pre-cut: a card that moves, read by a terminal that keeps each picture by
//! its image id, placement id, stacking order and cells, and knows which card
//! row each of its rows shows. At no instant a terminal may draw, between two
//! writes or at a point of one outside a synchronized update, may a row of a
//! card show anywhere but where its block now stands (ADR-158).

use std::collections::HashMap;

use super::*;
use crate::wrap::escape::Tracker;
use crate::wrap::paint::Swap;

/// The conversation's colour, as the terminal reported its default.
const BG: (u8, u8, u8) = (13, 17, 21);

/// What a picture shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shows {
    /// Card rows from `first`, from 1, down its rows; an entrance frame
    /// when `faded`.
    Card { first: u16, faded: bool },
    /// One colour.
    Flat,
}

/// One placement of an image.
#[derive(Debug, Clone)]
struct Placed {
    image: u32,
    placement: u32,
    z: i32,
    /// The order it was placed in, for pictures of one stacking order.
    order: usize,
    top: i32,
    col: u16,
    cols: u16,
    rows: u16,
}

/// How a terminal takes a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Takes {
    /// Draws one as soon as it has it, and moves a placement placed again
    /// under its id, as kitty's protocol has it; Rex draws a new picture at
    /// once, as its recording shows. Not known to draw a synchronized update
    /// whole, so the painter covers a replaced picture until it goes
    /// ([`Swap::Covered`]).
    Draws,
    /// As [`Takes::Draws`], and drawing a synchronized update whole: a
    /// terminal a measured row of the swap table would name, for which the
    /// painter deletes a replaced picture in the update that places its
    /// replacement ([`Swap::AtOnce`]). No terminal is measured to yet.
    Swaps,
    /// Draws a PNG only some time after its data came, as it decodes it,
    /// and a flat colour, which needs no decoding, at once; keeps the old
    /// copy of a placement placed again, as Warp did (ADR-044, ADR-011).
    Late,
}

/// A terminal with pictures.
struct Term {
    cells: vt100::Parser,
    tracker: Tracker,
    seq: Vec<u8>,
    /// Inside a synchronized update.
    sync: bool,
    takes: Takes,
    /// Each image held: what it shows, and from when it can be drawn.
    images: HashMap<u32, (Shows, u64)>,
    /// Chunks of a command not ended yet: its keys and payload so far.
    partial: Option<(String, Vec<u8>)>,
    placed: Vec<Placed>,
    order: usize,
    ms: u64,
    /// Rows of the card: its first and last are its shadow's margin and
    /// rounded corners, through which what lies under them shows.
    card: u16,
}

/// The fake's pictures by their bytes: the whole card, a band of it, an
/// entrance frame or a band of one, or a flat colour.
fn shows(png: &[u8], keys: &str) -> Shows {
    if keys.split(',').any(|kv| kv == "f=32") {
        return Shows::Flat;
    }
    let text = String::from_utf8_lossy(png);
    let words: Vec<&str> = text.split_whitespace().collect();
    let faded = words.first() == Some(&"frame") || png.starts_with(b"\x89PNG\r\n");
    let first = match words.as_slice() {
        ["band", first, ..] | ["frame", _, "band", first, ..] => first.parse::<u16>().unwrap() + 1,
        _ => 1,
    };
    Shows::Card { first, faded }
}

fn unbase64(text: &[u8]) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let bits: Vec<u8> = text.iter().filter_map(|c| value(*c)).collect();
    bits.chunks(4)
        .flat_map(|q| {
            let n = q
                .iter()
                .enumerate()
                .fold(0u32, |n, (i, v)| n | u32::from(*v) << (18 - 6 * i));
            let bytes = n.to_be_bytes();
            bytes[1..q.len()].to_vec()
        })
        .collect()
}

impl Term {
    fn new(rows: u16, cols: u16, takes: Takes, card: u16) -> Self {
        Self {
            cells: vt100::Parser::new(rows, cols, 0),
            tracker: Tracker::default(),
            seq: Vec::new(),
            sync: false,
            takes,
            images: HashMap::new(),
            partial: None,
            placed: Vec::new(),
            order: 0,
            ms: 0,
            card,
        }
    }

    fn kitty(&mut self, body: &str) {
        let (keys, payload) = body.split_once(';').unwrap_or((body, ""));
        let (keys, mut data) = match self.partial.take() {
            Some((first, data)) => (first, data),
            None => (keys.to_string(), Vec::new()),
        };
        data.extend_from_slice(payload.as_bytes());
        let more = body.split_once(';').map_or(body, |(k, _)| k);
        if more.split(',').any(|kv| kv == "m=1") {
            self.partial = Some((keys, data));
            return;
        }
        let get = |k: &str| {
            keys.split(',')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
        };
        let num = |k: &str| get(k).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        let image = u32::try_from(num("i")).unwrap();
        let placement = u32::try_from(num("p")).unwrap();
        if matches!(get("a"), Some("t" | "T")) {
            let what = shows(&unbase64(&data), &keys);
            let late = if self.takes == Takes::Late && what != Shows::Flat {
                40
            } else {
                0
            };
            self.images.insert(image, (what, self.ms + late));
        }
        match get("a") {
            Some("T" | "p") if self.images.contains_key(&image) => {
                if placement != 0 && self.takes != Takes::Late {
                    self.placed
                        .retain(|p| p.image != image || p.placement != placement);
                }
                let (y, x) = self.cells.screen().cursor_position();
                self.order += 1;
                self.placed.push(Placed {
                    image,
                    placement,
                    z: i32::try_from(num("z")).unwrap(),
                    order: self.order,
                    top: i32::from(y),
                    col: x,
                    cols: u16::try_from(num("c")).unwrap(),
                    rows: u16::try_from(num("r")).unwrap(),
                });
            }
            Some("d") => {
                let one = get("d") == Some("i") && placement != 0;
                self.placed
                    .retain(|p| p.image != image || (one && p.placement != placement));
                if get("d") == Some("I") {
                    self.images.remove(&image);
                }
            }
            _ => {}
        }
    }

    /// Reads `bytes`, calling `check` at each point the terminal may draw:
    /// at ground, outside a synchronized update, with the bytes read so far.
    fn process(&mut self, bytes: &[u8], mut check: impl FnMut(&Self, usize)) {
        for (i, &b) in bytes.iter().enumerate() {
            let ground = self.tracker.ground();
            let (y0, _) = self.cells.screen().cursor_position();
            let rows = self.cells.screen().size().0;
            self.tracker.feed(&[b]);
            self.cells.process(&[b]);
            if ground && b != 0x1b {
                if b == b'\n' && y0 + 1 == rows {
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
                    }
                }
            }
            if self.tracker.ground() && !self.sync {
                check(self, i + 1);
            }
        }
    }

    /// The pictures seen at a cell, from the top down to the first one
    /// nothing shows through, each with the card row it shows there.
    fn seen_at(&self, y: u16, x: u16) -> Vec<(i32, Option<i32>)> {
        let mut over: Vec<(&Placed, Shows)> = self
            .placed
            .iter()
            .filter(|p| {
                let y = i32::from(y);
                (p.top..p.top + i32::from(p.rows)).contains(&y)
                    && (p.col..p.col.saturating_add(p.cols)).contains(&x)
            })
            .filter_map(|p| {
                let (what, from) = self.images.get(&p.image)?;
                (self.ms >= *from).then_some((p, *what))
            })
            .collect();
        over.sort_by_key(|(p, _)| std::cmp::Reverse((p.z, p.order)));
        let mut seen = Vec::new();
        for (p, what) in over {
            let Shows::Card { first, faded } = what else {
                seen.push((p.top, None));
                break;
            };
            let row = i32::from(first) + i32::from(y) - p.top;
            seen.push((p.top, Some(row)));
            if !faded && row != 1 && row != i32::from(self.card) {
                break;
            }
        }
        seen
    }

    /// The rows where a card row shows outside `place`, where the block now
    /// stands (its first row's screen row and its column), `cols` wide.
    fn astray(&self, place: Option<(i32, u16)>, cols: u16) -> Vec<u16> {
        let (rows, width) = self.cells.screen().size();
        (0..rows)
            .filter(|y| {
                (0..width).any(|x| {
                    let rows = self.seen_at(*y, x).into_iter().filter_map(|(_, r)| r);
                    rows.into_iter().any(|row| {
                        place.is_none_or(|(top, col)| {
                            top + row - 1 != i32::from(*y) || !(col..col + cols).contains(&x)
                        })
                    })
                })
            })
            .collect()
    }

    /// The rows of `place` on screen where the card's own row does not show
    /// at its first column: hidden, missing or another row.
    fn missing(&self, (top, col): (i32, u16)) -> Vec<u16> {
        let rows = self.cells.screen().size().0;
        (0..self.card)
            .filter_map(|r| u16::try_from(top + i32::from(r)).ok())
            .filter(|y| *y < rows)
            .filter(|y| {
                let want = i32::from(*y) - top + 1;
                !self.seen_at(*y, col).iter().any(|(_, r)| *r == Some(want))
            })
            .collect()
    }

    /// Flat pictures still placed.
    fn flats(&self) -> usize {
        let flat = |p: &&Placed| matches!(self.images.get(&p.image), Some((Shows::Flat, _)));
        self.placed.iter().filter(flat).count()
    }

    /// Whether any card row shows anywhere.
    fn any_card(&self) -> bool {
        let (rows, width) = self.cells.screen().size();
        (0..rows).any(|y| (0..width).any(|x| self.seen_at(y, x).iter().any(|(_, r)| r.is_some())))
    }

    /// The cells where an entrance frame shows over another picture of the
    /// card, which the frame's fade lets through.
    fn doubled(&self) -> usize {
        let (rows, width) = self.cells.screen().size();
        (0..rows)
            .flat_map(|y| (0..width).map(move |x| (y, x)))
            .filter(|(y, x)| {
                let seen = self.seen_at(*y, *x);
                seen.len() > 1 && seen.iter().filter(|(_, r)| r.is_some()).count() > 1
            })
            .count()
    }
}

/// Where card a1b2c3's block stands on `screen`: its first row's screen row
/// and its column.
fn block_at(screen: &vt100::Screen) -> Option<(i32, u16)> {
    let (rows, cols) = screen.size();
    for (y, line) in screen.rows(0, cols).enumerate().take(usize::from(rows)) {
        if let Some(at) = line.find("[tile:a1b2c3 ") {
            let row: i32 = line[at + 13..at + 15].parse().ok()?;
            let col = u16::try_from(line[..at].chars().count()).ok()?;
            return Some((i32::try_from(y).ok()? - row + 1, col));
        }
    }
    None
}

/// The harness, its painter and the terminal.
struct Rig {
    painter: Painter<Fake>,
    harness: vt100::Parser,
    term: Term,
    ms: u64,
    cols: u16,
    /// The card has shown once.
    seen: bool,
    /// Rows a card row showed astray on, at any instant, with the time.
    astray: Vec<(u64, Vec<u16>)>,
    /// Times no card showed once one had.
    blank: Vec<u64>,
    /// Times an entrance frame or a card's edge showed over another
    /// picture of the card.
    doubled: Vec<u64>,
    /// Where the block stood before its last move.
    was: Option<(i32, u16)>,
}

impl Rig {
    fn new(takes: Takes, (rows, cols): (u16, u16), fake: Fake, bg: Option<(u8, u8, u8)>) -> Self {
        let (card, card_rows) = (fake.cols, fake.rows);
        Self {
            painter: Painter::new(rows, cols, Route::KittyPrecut, fake)
                .with_motion(bg)
                .with_swap(match takes {
                    Takes::Draws => Swap::Covered,
                    Takes::Swaps => Swap::AtOnce,
                    Takes::Late => Swap::Late,
                }),
            harness: vt100::Parser::new(rows, cols, 0),
            term: Term::new(rows, cols, takes, card_rows),
            ms: 0,
            cols: card,
            seen: false,
            astray: Vec::new(),
            blank: Vec::new(),
            doubled: Vec::new(),
            was: None,
        }
    }

    fn read(&mut self, out: &[u8], before: Option<(i32, u16)>, after: Option<(i32, u16)>) {
        // The harness's own update ends where its block moves.
        let end = out
            .windows(8)
            .position(|w| w == b"\x1b[?2026l")
            .map_or(0, |at| at + 8);
        let (cols, ms, was) = (self.cols, self.ms, self.was);
        let (mut astray, mut blank, mut seen) = (Vec::new(), false, self.seen);
        let mut doubled = false;
        self.term.process(out, |term, at| {
            let place = if at < end { before } else { after };
            let rows = term.astray(place, cols);
            if !rows.is_empty() {
                astray.push(rows);
            }
            let any = term.any_card();
            // A terminal that draws at once shows every row of the card
            // where it stands; one that draws late may lag, showing the
            // whole card where it stood, never a part of it or none.
            blank |= seen
                && place.is_some_and(|at| {
                    !term.missing(at).is_empty()
                        && (term.takes != Takes::Late
                            || was.is_none_or(|w| !term.missing(w).is_empty()))
                });
            seen |= any;
            doubled |= term.doubled() > 0;
        });
        if doubled {
            self.doubled.push(ms);
        }
        self.seen = seen;
        self.astray.extend(astray.into_iter().map(|r| (ms, r)));
        if blank {
            self.blank.push(ms);
        }
    }

    /// The harness writes `chunk`, 10 ms on.
    fn write(&mut self, chunk: &[u8]) {
        self.at(self.ms + 10);
        let before = block_at(self.harness.screen());
        self.harness.process(chunk);
        let after = block_at(self.harness.screen());
        if before.is_some() && before != after {
            self.was = before;
        }
        let out = self.painter.feed(chunk);
        self.read(&out, before, after);
    }

    /// The terminal changes size to `rows` by `cols`, reflowing its text and
    /// moving every picture `shift` rows with it, as Rex did on a width
    /// change; the harness's screen keeps its rows until it draws again.
    fn resize(&mut self, (rows, cols): (u16, u16), shift: i32) {
        let out = self.painter.resize(rows, cols);
        self.harness.screen_mut().set_size(rows, cols);
        self.term.cells.screen_mut().set_size(rows, cols);
        for p in &mut self.term.placed {
            p.top += shift;
        }
        let place = block_at(self.harness.screen());
        self.read(&out, place, place);
    }

    /// The clock moves on to `ms`, ticking every 50 ms on the way.
    fn at(&mut self, ms: u64) {
        while (self.ms / 50 + 1) * 50 <= ms {
            self.ms = (self.ms / 50 + 1) * 50;
            self.term.ms = self.ms;
            let out = self.painter.tick(Duration::from_millis(self.ms));
            let place = block_at(self.harness.screen());
            self.read(&out, place, place);
        }
        self.ms = ms;
        self.term.ms = ms;
        self.painter.set_now(Duration::from_millis(ms));
    }
}

/// Claude Code's screen with the block's first row at `top`: a prompt,
/// `above` blank rows, the block, `gap` blank rows, the reply's next line,
/// and its input box at the foot, every row drawn again in one synchronized
/// update, as its renderer does while a reply streams below a block.
fn frame(rows: u16, (top, above): (u16, u16), card: u16, gap: u16) -> Vec<u8> {
    let mut lines = vec![String::new(); usize::from(rows)];
    if top > above {
        lines[usize::from(top - above) - 1] = "> chart signups".into();
    }
    for row in 1..=card {
        let title = if row == 1 { " Signups dipped" } else { "" };
        lines[usize::from(top + row - 1)] = format!("  [tile:a1b2c3 {row:02}/{card:02}]{title}");
    }
    let reply = usize::from(top + card + gap);
    if reply < usize::from(rows) - 2 {
        lines[reply] = "  W3 dipped after the change.".into();
    }
    lines[usize::from(rows) - 2] = "\u{2500}".repeat(40);
    lines[usize::from(rows) - 1] = "\u{276f} ".into();
    let mut s = String::from("\x1b[?2026h");
    for (y, l) in lines.iter().enumerate() {
        let _ = write!(s, "\x1b[{};1H\x1b[2K{l}", y + 1);
    }
    s.push_str("\x1b[?2026l");
    s.into_bytes()
}

fn card(rows: u16) -> Fake {
    Fake {
        rows,
        cols: 24,
        ..Fake::default()
    }
}

/// The block drawn at each of `tops` in turn, 400 ms apart, with `above`
/// blank rows over it and `gap` under it.
fn moved(takes: Takes, tops: &[u16], (above, gap): (u16, u16)) -> Rig {
    let mut rig = Rig::new(takes, (30, 60), card(6), Some(BG));
    for (i, top) in tops.iter().enumerate() {
        rig.at(400 * u64::try_from(i).unwrap());
        rig.write(&frame(30, (*top, above), 6, gap));
    }
    rig.at(400 * u64::try_from(tops.len()).unwrap());
    assert_eq!(rig.term.flats(), 0, "every cover goes with its pictures");
    rig
}

#[test]
fn precut_a_card_moved_up_shows_no_old_row_below_it() {
    // Up a row, two, three: as Claude Code's reply grew under the first
    // card in Rex. Blank rows under the block, so every row the old picture
    // leaves holds nothing.
    for takes in [Takes::Draws, Takes::Swaps] {
        let rig = moved(takes, &[20, 19, 17, 14], (0, 4));
        assert!(rig.seen);
        assert_eq!(rig.astray, Vec::new(), "{takes:?}");
        assert_eq!(rig.blank, Vec::<u64>::new(), "{takes:?}");
    }
}

#[test]
fn precut_a_card_moved_down_shows_no_old_row_above_it() {
    // Down a row, two, three, under blank rows: a line put in above it.
    for takes in [Takes::Draws, Takes::Swaps] {
        let rig = moved(takes, &[10, 11, 13, 16], (4, 4));
        assert_eq!(rig.astray, Vec::new(), "{takes:?}");
        assert_eq!(rig.blank, Vec::<u64>::new(), "{takes:?}");
    }
}

#[test]
fn precut_a_card_scrolled_up_with_its_text_shows_no_old_row() {
    // The terminal moves the pictures with the text when the harness
    // scrolls: nothing was left there before, nor now.
    let mut rig = Rig::new(Takes::Draws, (30, 60), card(6), Some(BG));
    rig.write(&frame(30, (20, 0), 6, 4));
    for n in 0..3u64 {
        rig.at(400 * (n + 1));
        rig.write(b"\x1b[30;1H\n\x1b[29;1H\x1b[2K\xe2\x9d\xaf ");
    }
    rig.at(2000);
    assert_eq!(rig.astray, Vec::new());
    assert_eq!(rig.blank, Vec::<u64>::new());
}

#[test]
fn precut_a_terminal_that_draws_late_never_goes_without_the_card_on_a_move() {
    // Warp shows a new picture only once it has decoded it, so the old one
    // stays whole until then: the card lags its text for that time, never
    // blank or cut. A cover needs no decoding and would show first, over
    // the old card, so none goes up; nor on a move longer than the card,
    // where the old card and the new one share no row.
    let rig = moved(Takes::Late, &[20, 19, 17, 14, 10, 11], (0, 4));
    assert!(rig.seen);
    assert_eq!(rig.blank, Vec::<u64>::new());
    let rig = moved(Takes::Late, &[20, 10, 22], (0, 0));
    assert!(rig.seen);
    assert_eq!(rig.blank, Vec::<u64>::new());
}

#[test]
fn precut_with_no_colour_for_the_conversation_a_moved_card_is_as_before() {
    // Not knowing the conversation's colour, nothing covers the old rows:
    // the old picture shows below the moved card and through its edge
    // until the next tick.
    let mut rig = Rig::new(Takes::Draws, (30, 60), card(6), None);
    rig.write(&frame(30, (20, 0), 6, 4));
    rig.at(400);
    rig.write(&frame(30, (19, 0), 6, 4));
    rig.at(800);
    assert_eq!(rig.astray, [(410, vec![24, 25])]);
}

#[test]
fn precut_with_the_swap_set_a_card_moved_over_a_line_of_text_shows_no_old_row() {
    // The reply's line right under the block: moved up a row, the row the
    // old card leaves holds that line, which no cover may hide. With the
    // swap set, as for a terminal measured to draw an update whole, the old
    // card goes in the update that places the new one (ADR-158); a move
    // down under the prompt's line the same.
    let rig = moved(Takes::Swaps, &[20, 19], (0, 0));
    assert_eq!(rig.astray, Vec::new());
    let rig = moved(Takes::Swaps, &[10, 11, 13], (0, 4));
    assert_eq!(rig.astray, Vec::new());
    assert_eq!(rig.blank, Vec::<u64>::new());
}

#[test]
fn precut_with_the_swap_set_no_old_row_shows_after_a_width_change() {
    // The terminal moves the card's picture a row with its text on a width
    // change, to a row the painter cannot know; the harness then draws its
    // screen again. The old picture goes by its id in the update that
    // places the card again, wherever it is.
    for shift in [1, -1] {
        let mut rig = Rig::new(Takes::Swaps, (30, 60), card(6), Some(BG));
        rig.write(&frame(30, (20, 0), 6, 4));
        rig.at(400);
        rig.resize((30, 50), shift);
        rig.write(&frame(30, (20, 0), 6, 4));
        rig.at(800);
        assert!(rig.seen);
        assert_eq!(rig.astray, Vec::new(), "{shift}");
        assert_eq!(rig.blank, Vec::<u64>::new(), "{shift}");
    }
}

#[test]
fn precut_an_entrance_frame_never_shows_over_the_one_before() {
    // Each frame fades in over the conversation, not over the frame before
    // it, which stays a tick: the fade, lift and scale as drawn.
    for takes in [Takes::Draws, Takes::Swaps] {
        let fake = Fake {
            frames: 8,
            ..card(6)
        };
        let mut rig = Rig::new(takes, (30, 60), fake, Some(BG));
        rig.painter.pictures.fresh = vec!["a1b2c3".into()];
        rig.at(300);
        rig.write(&frame(30, (10, 0), 6, 4));
        rig.at(1000);
        assert!(rig.seen);
        assert_eq!(rig.term.flats(), 0);
        assert_eq!(rig.doubled, Vec::<u64>::new(), "{takes:?}");
        assert_eq!(rig.astray, Vec::new(), "{takes:?}");
    }
}

#[test]
fn precut_a_moved_card_shows_no_old_card_through_its_edge() {
    // Under the new card's shadow and corners the old one, a row lower,
    // showed: the edge's row of the new card is see-through.
    for takes in [Takes::Draws, Takes::Swaps] {
        let rig = moved(takes, &[20, 19], (0, 4));
        assert_eq!(rig.doubled, Vec::<u64>::new(), "{takes:?}");
    }
}

#[test]
fn precut_a_cover_never_hides_another_card() {
    // Card b0b0b0, whole, over card a1b2c3, of which one row is typed and
    // whose picture reaches the empty rows its block will take. Both move up
    // three rows in one redraw: b0b0b0's old rows meet a1b2c3's empty ones,
    // which a cover over them would hide from a1b2c3's own picture.
    let two = |top: u16| {
        let mut s = String::from("\x1b[?2026h\x1b[H\x1b[2J");
        for row in 1..=6u16 {
            let _ = write!(s, "\x1b[{};1H  [tile:{SECOND} {row:02}/06]", top + row);
        }
        let _ = write!(s, "\x1b[{};1H  [tile:a1b2c3 01/06] Signups", top + 8);
        s.push_str("\x1b[?2026l");
        s.into_bytes()
    };
    let mut rig = Rig::new(Takes::Draws, (30, 60), card(6), Some(BG));
    rig.write(&two(4));
    rig.at(400);
    rig.write(&two(1));
    rig.at(800);
    assert!(rig.seen);
    assert_eq!(rig.blank, Vec::<u64>::new());
    assert_eq!(rig.term.flats(), 0);
}
