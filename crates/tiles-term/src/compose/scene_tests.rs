//! Hold and reveal, stepped one grid at a time: every held grid is read
//! whole.

#![allow(clippy::unchecked_time_subtraction, clippy::assert_is_empty)]
#![allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use super::super::frame::{self, Card};
use super::super::types::{Colour, Frame, Grid, Text, chars};
use super::{
    ENTRANCE, FOLLOWS, Fit, Growing, IDLE, INTERRUPTED, Keys, LONGEST, MOST, REDRAW, Rise,
    SCROLLED, SETTLE, SPACE, STALL, STEADY, Scene, Stand, TEXT_UNDER, TURN, When, in_order,
};

const MS: Duration = Duration::from_millis(1);
/// Longest the recordings' judges let an agent's rows stand on our screen
/// where the agent does not have them.
const JUDGED: Duration = Duration::from_millis(300);
/// The engine's frames and their spacing.
const FRAMES: (u16, u16) = (10, 50);
/// Its eight moving frames share [`ENTRANCE`], 50 ms each, as main's.
const STEP: Duration = Duration::from_millis(50);

/// Every id but `ffffff` is a card of this session.
fn card(id: &str, rows: u16) -> Option<Card> {
    (id != "ffffff").then(|| Card {
        id: u32::from_str_radix(id, 16).unwrap_or(1),
        cols: 30,
        rows,
    })
}

fn grid(rows: u16, cols: u16, lines: &[String]) -> Grid {
    let mut out = Grid::blank(rows, cols);
    for (y, l) in lines.iter().enumerate() {
        for (x, c) in l.chars().enumerate() {
            if c != ' ' {
                out.cells[y * usize::from(cols) + x].text = Text::new(&c.to_string());
            }
        }
    }
    out
}

fn text(grid: &Grid) -> Vec<String> {
    (0..grid.rows).map(|y| line(&grid.chars(y))).collect()
}

fn frame_text(frame: &Frame) -> Vec<String> {
    (0..frame.rows)
        .map(|y| line(&chars(frame.row(y))))
        .collect()
}

fn line(row: &[char]) -> String {
    row.iter().collect::<String>().trim_end().to_owned()
}

/// What one frame shows.
#[derive(Debug, Clone)]
struct Shown {
    at: Duration,
    held: bool,
    text: Vec<String>,
    /// The agent's own.
    live: Vec<String>,
    cursor: Option<u16>,
    /// Each block drawn: card, first row, rows, step, steps.
    bands: Vec<(u32, u16, u16, u8, u8)>,
    next: Option<Duration>,
}

#[allow(clippy::struct_excessive_bools)] // One thing set each.
struct Lab {
    scene: Scene,
    rows: u16,
    cols: u16,
    edge: u16,
    now: Duration,
    cursor: (u16, bool),
    /// The cursor's column.
    col: u16,
    up: u32,
    card_rows: u16,
    /// The cards are not in the cache yet.
    late: bool,
    /// Cards of another height, by their id.
    heights: BTreeMap<String, u16>,
    /// Those are read from the agent's own screen.
    learn: bool,
    /// The agent is on its alternate screen.
    alternate: bool,
    /// The grid is read inside the agent's own synchronized update.
    torn: bool,
}

impl Lab {
    fn new(rows: u16, cols: u16) -> Self {
        let mut scene = Scene::default();
        scene.entrance(Some(FRAMES), 8);
        // The reveal in the frame of the last row, but where a test says so.
        scene.settle = Default::default();
        Self {
            scene,
            rows,
            cols,
            edge: cols,
            now: Duration::ZERO,
            cursor: (0, false),
            col: 0,
            up: 0,
            card_rows: N,
            late: false,
            heights: BTreeMap::new(),
            learn: false,
            alternate: false,
            torn: false,
        }
    }

    fn at(&mut self, now: Duration, lines: &[String]) -> Shown {
        self.now = now;
        let mut live = grid(self.rows, self.cols, lines);
        (live.cursor.row, live.cursor.shown) = self.cursor;
        live.cursor.col = self.col;
        live.up = self.up;
        live.alternate = self.alternate;
        live.in_update = self.torn;
        self.show(&live)
    }

    fn show(&mut self, live: &Grid) -> Shown {
        for y in (0..live.rows).filter(|_| self.learn) {
            for t in crate::block::find(&live.chars(y)) {
                self.heights.entry(t.id).or_insert(t.rows);
            }
        }
        let (rows, late, heights) = (self.card_rows, self.late, &self.heights);
        let f = frame::compose(
            live,
            &mut self.scene,
            self.edge,
            &mut |id| card(id, heights.get(id).copied().unwrap_or(rows)).filter(|_| !late),
            self.now,
        );
        Shown {
            at: self.now,
            held: f.held,
            text: frame_text(&f),
            live: text(live),
            cursor: f.cursor.shown.then_some(f.cursor.row),
            bands: f
                .bands
                .iter()
                .map(|b| (b.card, b.row, b.rows, b.step, b.steps))
                .collect(),
            next: f.next,
        }
    }

    /// 45 ms on, a grid.
    fn show_on(&mut self, live: &Grid) -> Shown {
        self.now += 45 * MS;
        self.show(live)
    }

    /// 45 ms on.
    fn step(&mut self, lines: &[String]) -> Shown {
        self.at(self.now + 45 * MS, lines)
    }
}

/// How an agent lays its screen out.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)] // Each a way a harness draws its screen.
struct Layout {
    rows: u16,
    /// Rows pinned to the top, the second of them a clock.
    head: usize,
    /// Lines of conversation there are.
    said: usize,
    /// A status line that follows the conversation.
    status: bool,
    /// The box is pinned to the foot, else it follows the conversation.
    pinned: bool,
    /// Blank rows the block opens above itself.
    gap: usize,
    /// The box is `OpenCode`'s, which a card can be shown ahead over.
    opencode: bool,
    /// The box is Pi's: its working line, whose spinner turns, a blank row
    /// and its editor under it.
    pi: bool,
}

const N: u16 = 22;

/// The agent's screen when its conversation is `talk`; `tick` turns every
/// spinner.
fn screen(l: Layout, talk: &[String], tick: usize) -> Vec<String> {
    let mut foot = vec!["+ box".to_owned(), format!("spin {tick}")];
    if l.opencode {
        foot = ["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀"]
            .map(String::from)
            .to_vec();
        foot.push(format!("spin {tick}"));
    }
    if l.pi {
        foot = vec![
            format!("── spin {tick} Working ──"),
            String::new(),
            "────────".to_owned(),
            "~/work".to_owned(),
        ];
    }
    let mut body = talk.to_vec();
    if l.status {
        body.push(String::new());
        body.push(format!("Build {tick}.0s"));
    }
    let room = usize::from(l.rows) - l.head;
    if l.pinned {
        let room = room - foot.len() - 1;
        let from = body.len().saturating_sub(room);
        body.drain(..from);
        body.resize(room + 1, String::new());
        body.extend(foot);
    } else {
        body.push(String::new());
        body.extend(foot);
        let from = body.len().saturating_sub(room);
        body.drain(..from);
        body.resize(room, String::new());
    }
    let mut out = vec![
        "# header".to_owned(),
        format!("clock {tick}"),
        "----".to_owned(),
    ];
    out.resize(l.head, "-".into());
    out.extend(body);
    out
}

/// The states of a reply with a block of `n` rows, typed in pieces; the last
/// is the first with the block whole.
fn typed(l: Layout, n: u16) -> Vec<Vec<String>> {
    let said = (1..=l.said).map(|i| format!("  line {i}")).collect();
    reply(l, n, said, usize::MAX)
}

/// [`typed`]'s states after the lines `said`, each line of the conversation
/// drawn on as many rows of `cols` columns as it takes.
fn reply(l: Layout, n: u16, mut talk: Vec<String>, cols: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut tick = 0;
    let mut draw = |talk: &[String]| {
        tick += 1;
        let rows: Vec<String> = talk
            .iter()
            .flat_map(|line| {
                let c: Vec<char> = line.chars().collect();
                let rows: Vec<String> = c.chunks(cols).map(|r| r.iter().collect()).collect();
                if rows.is_empty() {
                    vec![String::new()]
                } else {
                    rows
                }
            })
            .collect();
        out.push(screen(l, &rows, tick));
    };
    draw(&talk);
    talk.push("  Here is".into());
    draw(&talk);
    talk.pop();
    talk.push("  Here is the chart.".into());
    draw(&talk);
    talk.extend(std::iter::repeat_n(String::new(), l.gap));
    talk.push("  ```ti".into());
    draw(&talk);
    talk.pop();
    talk.push("  ```tiles".into());
    draw(&talk);
    for k in 1..=n {
        let line = format!("  [tile:a1b2c3 {k:02}/{n:02}]");
        for cut in [5, 15] {
            talk.push(line[..cut].into());
            draw(&talk);
            talk.pop();
        }
        talk.push(line);
        draw(&talk);
    }
    out
}

/// A row of the agent's as it is shown: a block's rows are blank.
fn agents(row: &str) -> String {
    if row.contains("[t") || row.contains("```") {
        return String::new();
    }
    row.trim_end().to_owned()
}

/// Whether a row turns by itself.
fn turns(row: &str) -> bool {
    ["spin ", "clock ", "Build "]
        .iter()
        .any(|p| row.starts_with(p))
}

/// Plays `l`'s reply and reads every frame.
fn reads(name: &str, l: Layout, n: u16) {
    let mut lab = Lab::new(l.rows, 60);
    lab.card_rows = n;
    let states = typed(l, n);
    let (last, before) = states.split_last().expect("states");
    let mut snapshot: Option<Shown> = None;
    let mut held = 0;
    for (i, s) in before.iter().enumerate() {
        let shown = lab.step(s);
        let at = format!("{name}, state {i}");
        assert!(shown.bands.is_empty(), "{at}: a card before the last row");
        if !shown.held {
            assert!(held == 0, "{at}: let go");
            snapshot = Some(shown);
            continue;
        }
        held += 1;
        let snap = snapshot.as_ref().expect("a snapshot");
        for (y, (a, b)) in shown.text.iter().zip(&snap.text).enumerate() {
            let same = if turns(a) {
                // A spinner turns in its place.
                a.split(' ').next() == b.split(' ').next()
            } else {
                a == b
            };
            assert!(
                same,
                "{at}, row {y}: {a:?} was {b:?}\n{:#?}\n{:#?}",
                shown.text, s
            );
        }
        assert!(
            !shown
                .text
                .iter()
                .any(|t| t.contains("[t") || t.contains("```"))
        );
        assert!(
            shown.next.is_some_and(|n| n > lab.now),
            "{at}: no wake for a stall"
        );
    }
    assert!(held >= usize::from(n), "{name}: held {held}");
    // The reveal: the agent's own rows, the card at its first frame.
    let shown = lab.step(last);
    let t0 = lab.now;
    assert!(!shown.held, "{name}");
    let want: Vec<String> = last.iter().map(|l| agents(l)).collect();
    assert_eq!(shown.text, want, "{name}");
    assert_eq!(shown.bands.len(), 1, "{name}");
    assert_eq!((shown.bands[0].3, shown.bands[0].4), (1, 9), "{name}");
    // The steps follow the clock, and only the band changes.
    for k in 1..9u32 {
        assert_eq!(shown.next, Some(t0 + STEP), "{name}");
        let s = lab.at(t0 + STEP * k, last);
        assert_eq!(s.text, want, "{name}");
        assert_eq!(u32::from(s.bands[0].3), k + 1, "{name}");
        assert_eq!(s.next, (k < 8).then(|| t0 + STEP * (k + 1)), "{name} {k}");
        // Between two steps nothing changes.
        let s = lab.at(t0 + STEP * k + STEP - MS, last);
        assert_eq!(u32::from(s.bands[0].3), k + 1, "{name}");
    }
    let s = lab.at(t0 + ENTRANCE, last);
    assert_eq!((s.bands[0].3, s.bands[0].4, s.next), (9, 9, None), "{name}");
}

const FULL: Layout = Layout {
    rows: 40,
    head: 0,
    said: 80,
    status: false,
    pinned: true,
    gap: 0,
    opencode: false,
    pi: false,
};

const OPENCODE: Layout = Layout {
    opencode: true,
    ..FULL
};
/// The row of its input.
const INPUT: u16 = 36;

/// Every layout, with the conversation short, near the foot, and past it.
fn layouts() -> BTreeMap<String, Layout> {
    let mut out = BTreeMap::new();
    for pinned in [true, false] {
        for head in [0, 3] {
            for status in [false, true] {
                for gap in [0, 2] {
                    for said in [1, 10, 34, 80] {
                        let l = Layout {
                            rows: 40,
                            head,
                            said,
                            status,
                            pinned,
                            gap,
                            opencode: false,
                            pi: false,
                        };
                        out.insert(
                            format!(
                                "pinned {pinned} head {head} status {status} gap {gap} said {said}"
                            ),
                            l,
                        );
                    }
                }
            }
        }
    }
    out
}

#[test]
fn a_full_screen_agent_that_scrolls_is_held_and_revealed_whole() {
    reads("full", FULL, N);
}

#[test]
fn every_layout_stands_still_until_the_card_is_whole() {
    for (name, l) in layouts() {
        reads(&name, l, N);
    }
}

#[test]
fn a_block_as_tall_as_the_conversations_view_is_held() {
    for rows in [24, 26, 28] {
        reads("short", Layout { rows, ..FULL }, N);
        reads(
            "short, status",
            Layout {
                rows,
                status: true,
                ..FULL
            },
            N,
        );
        reads(
            "short, inline",
            Layout {
                rows,
                pinned: false,
                ..FULL
            },
            N,
        );
        reads(
            "short, gap",
            Layout {
                rows,
                gap: 1,
                ..FULL
            },
            N,
        );
    }
}

/// A block taller than the screen, typed for longer than [`MOST`]: the
/// before-and-after dashboard of the demo, 93 rows, in `OpenCode` 48 rows
/// high. Its rows fill the conversation's view, so a hold given up as the
/// card's place left the screen blank until the last row; the conversation
/// stands until the card's first frame instead.
#[test]
fn a_block_taller_than_the_screen_typed_slowly_never_blanks_the_screen() {
    for opencode in [true, false] {
        let l = Layout {
            rows: 48,
            opencode,
            ..FULL
        };
        // Three states a row, 45 ms apart: 12.5 s of typing.
        reads(&format!("93 rows in 48, opencode {opencode}"), l, 93);
    }
}

/// The same block when the agent stops typing it for [`STALL`]: its place
/// is the whole view, so what is typed of it shows, never a blank screen.
/// Until then the conversation stands, past the four seconds.
#[test]
fn a_block_taller_than_the_screen_that_stops_shows_what_is_typed() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    // Stopped at row 60, past the screen's height.
    let at = 5 + 3 * 60 - 1;
    for s in &all[..=at] {
        lab.step(s);
    }
    let stopped = lab.now;
    for wait in [MOST, STALL - MS] {
        let s = lab.at(stopped + wait, &all[at]);
        assert!(s.held && s.bands.is_empty(), "{wait:?}: {s:#?}");
    }
    let s = lab.at(stopped + STALL, &all[at]);
    assert!(!s.held);
    assert_eq!(lab.scene.notes(), ["hold: stalled"]);
    let blank = s.text.iter().take(40).all(String::is_empty);
    assert!(!(blank && s.bands.is_empty()), "a blank screen: {s:#?}");
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    // It comes in as typed, and its last row shows the card's end.
    let s = lab.step(&all[all.len() - 1]);
    assert_eq!((s.held, s.bands.len()), (false, 1));
}

/// A block as tall as the view under Pi's working line, below the
/// conversation, that the agent stops typing two thirds down for
/// [`STALL`]: its place is the whole view, though it does not open at the
/// view's top, so what is typed of it shows, never its place blank.
#[test]
fn a_block_as_tall_as_the_view_below_the_conversation_that_stops_shows_what_is_typed() {
    let l = Layout {
        rows: 48,
        pi: true,
        ..FULL
    };
    let n = pauses("the view", l, (93, 60), 100 * MS);
    let mut lab = Lab::new(l.rows, 60);
    lab.card_rows = n;
    let all = typed(l, n);
    let at = 5 + 3 * usize::from(n * 2 / 3) - 1;
    for s in &all[..=at] {
        lab.step(s);
    }
    let stopped = lab.now;
    let s = lab.at(stopped + STALL - MS, &all[at]);
    assert!(s.held && s.bands.is_empty(), "{s:#?}");
    let s = lab.at(stopped + STALL, &all[at]);
    assert!(!s.held, "{s:#?}");
    assert_eq!(lab.scene.notes(), ["hold: stalled"]);
    assert_eq!(s.bands.len(), 1, "its place blank: {s:#?}");
}

/// The block of 93 rows in 48 when the agent pauses for `pause` after its
/// row 60, past the hold's four seconds, and then types the rest: the
/// conversation stands in every frame, never a card before its last row,
/// and the card comes whole with it, entering.
fn tall_pauses(name: &str, l: Layout, pause: Duration) {
    pauses(name, l, (93, 60), pause);
}

/// A block of `n.0` rows that the agent pauses in for `pause` after its row
/// `n.1`, as [`tall_pauses`]; the conversation's view at the pause, as the
/// held grid has it, is returned.
fn pauses(name: &str, l: Layout, n: (u16, usize), pause: Duration) -> u16 {
    let fit = pauses_in(name, l.rows, &typed(l, n.0), n, pause);
    fit.foot - fit.head
}

/// [`pauses`] over the agent's screens `all`, `rows` high; the held grid's
/// fit at the pause is returned.
fn pauses_in(name: &str, rows: u16, all: &[Vec<String>], n: (u16, usize), pause: Duration) -> Fit {
    let mut lab = Lab::new(rows, 60);
    lab.card_rows = n.0;
    let (last, before) = all.split_last().expect("states");
    let at = 5 + 3 * n.1 - 1;
    let mut began = None;
    let mut fit = Fit::default();
    for (i, s) in before.iter().enumerate() {
        let shown = if i == at + 1 {
            fit = lab.scene.still.as_ref().expect("a hold").fit;
            // Its spinner turns through the pause, a frame each 100 ms.
            let end = lab.now + pause;
            while lab.now + 100 * MS < end {
                let mid = lab.at(lab.now + 100 * MS, &before[at]);
                assert!(mid.held && mid.bands.is_empty(), "{name}: {mid:#?}");
            }
            lab.at(end, s)
        } else {
            lab.step(s)
        };
        assert!(shown.bands.is_empty(), "{name}, state {i}: {shown:#?}");
        if shown.held {
            began.get_or_insert(shown.at);
        } else {
            assert!(began.is_none(), "{name}, state {i}: let go");
        }
    }
    let began = began.expect("a hold");
    assert!(lab.now > began + MOST + pause, "{name}");
    let s = lab.step(last);
    assert!(!s.held, "{name}");
    assert_eq!(s.bands.len(), 1, "{name}: {s:#?}");
    assert_eq!((s.bands[0].3, s.bands[0].4), (1, 9), "{name}");
    fit
}

/// Pi pauses inside a board taller than its view, past the four seconds
/// (1.9 s and 2.5 s in the recorded runs; `OpenCode` once 4.9 s): the hold
/// goes on until the block's last row, and the card never comes as far as
/// it is typed, growing a row at a time.
#[test]
fn a_block_taller_than_the_screen_that_pauses_past_the_four_seconds_is_held_to_its_last_row() {
    for pause in [1_900, 2_500, 4_900] {
        for opencode in [true, false] {
            let l = Layout {
                rows: 48,
                opencode,
                ..FULL
            };
            let name = format!("pause {pause} ms, opencode {opencode}");
            tall_pauses(&name, l, pause * MS);
        }
    }
}

/// A block exactly as tall as the conversation's view, and one taller than
/// the view but shorter than the screen, that the agent pauses in for 4.9 s
/// past the hold's four seconds: each is as tall as the view, so each is
/// held to its last row and its card comes whole with it, never as typed.
#[test]
fn a_block_as_tall_as_the_view_but_shorter_than_the_screen_that_pauses_is_held_to_its_last_row() {
    for opencode in [true, false] {
        let l = Layout {
            rows: 48,
            opencode,
            ..FULL
        };
        // The view under the agent's pinned box, read from a block taller.
        let view = pauses("the view", l, (93, 60), 100 * MS);
        assert!(view + 2 < l.rows, "opencode {opencode}: view {view}");
        for n in [view, view + 2] {
            let name = format!("{n} rows, view {view} in 48, opencode {opencode}");
            let seen = pauses(&name, l, (n, usize::from(n) * 2 / 3), 4_900 * MS);
            assert_eq!(seen, view, "{name}");
        }
    }
}

/// The same under Pi's box once the conversation fills its view: a blank
/// row, its working line, a blank row and its editor. The working line's
/// spinner turns through the pause, so it stands where it was but not as
/// it was; the view ends over the blank row above it. A block as tall as
/// the view, and one a row taller, paused 4.9 s, is held to its last row.
#[test]
fn a_block_as_tall_as_the_view_under_pis_working_line_is_held_to_its_last_row() {
    let l = Layout {
        rows: 48,
        pi: true,
        ..FULL
    };
    let view = pauses("the view", l, (93, 60), 100 * MS);
    for n in [view, view + 1] {
        let name = format!("{n} rows, view {view} in 48, Pi");
        let mut lab = Lab::new(l.rows, 60);
        lab.card_rows = n;
        let all = typed(l, n);
        let (last, before) = all.split_last().expect("states");
        let at = 5 + 3 * usize::from(n * 2 / 3) - 1;
        for s in &before[..=at] {
            lab.step(s);
        }
        let paused = lab.now;
        for k in 1..49 {
            let mut s = before[at].clone();
            for row in s.iter_mut().filter(|r| r.contains(" Working ")) {
                *row = format!("── spin {} Working ──", 1000 + k);
            }
            let s = lab.at(paused + 100 * MS * k, &s);
            assert!(s.held && s.bands.is_empty(), "{name}, {k}: {s:#?}");
        }
        for s in &before[at + 1..] {
            let s = lab.step(s);
            assert!(s.held && s.bands.is_empty(), "{name}: {s:#?}");
        }
        let s = lab.step(last);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{name}: {s:#?}");
        assert_eq!((s.bands[0].3, s.bands[0].4), (1, 9), "{name}");
    }
}

/// A bare stream under rows pinned at its top, as a scroll region keeps
/// them: nothing under the block stands, so the conversation's view runs
/// from under those rows to the screen's foot. A block as tall as that view,
/// shorter than the screen, paused 4.9 s past the four seconds, is held to
/// its last row.
#[test]
fn a_block_as_tall_as_a_bare_streams_view_under_a_pinned_head_is_held_to_its_last_row() {
    let l = Layout { head: 3, ..FULL };
    let n = l.rows - 3;
    let fit = pauses_in(
        "bare, a head of 3",
        l.rows,
        &streamed(l, n),
        (n, 25),
        4_900 * MS,
    );
    assert!(!fit.stands && fit.head == 3, "{fit:?}");
}

/// [`typed`] as a bare stream: the agent's screens with nothing under the
/// conversation.
fn streamed(l: Layout, n: u16) -> Vec<Vec<String>> {
    let foot = |r: &String| r.starts_with("+ box") || r.starts_with("spin ");
    let rows = |s: Vec<String>| {
        s.into_iter()
            .map(|r| if foot(&r) { String::new() } else { r })
    };
    typed(l, n).into_iter().map(|s| rows(s).collect()).collect()
}

/// A block far shorter than the view, 10 rows in 40, under a short
/// conversation: blank rows lie between it and a box pinned to the foot, as
/// early in an `OpenCode` session. Its rows come a row every 3.9 s. It is not
/// as tall as the view, the rows over the box, so it keeps the four seconds
/// (past them while its rows keep coming, [`STEADY`] after the last): never
/// held to its last row. Then its place stands blank until it is whole, and
/// the card comes whole with its last row. The same with the box right
/// under it, with it following the conversation, and with ten lines said.
#[test]
fn a_short_block_over_blank_rows_under_a_pinned_box_keeps_the_four_seconds() {
    for (pinned, said, opencode) in [
        (true, 1, false),
        (true, 4, false),
        (true, 1, true),
        (true, 4, true),
        (true, 10, false),
        (true, 80, false),
        (false, 1, false),
    ] {
        let name = format!("pinned {pinned}, said {said}, opencode {opencode}");
        let l = Layout {
            said,
            pinned,
            opencode,
            ..FULL
        };
        let mut lab = Lab::new(l.rows, 60);
        lab.card_rows = 10;
        let all = typed(l, 10);
        let (last, before) = all.split_last().expect("states");
        let (mut first, mut held, mut over) = (None, None, false);
        for (i, s) in before.iter().enumerate() {
            // Each row whole 3.9 s after the one before, from the second on.
            let whole = i > 4 && (i - 4) % 3 == 0;
            let end = lab.now + if whole { 3_900 * MS } else { 45 * MS };
            loop {
                let step = if whole { 100 * MS } else { 45 * MS };
                let shown = lab.at(lab.now + step, s);
                assert!(shown.bands.is_empty(), "{name}, state {i}: {shown:#?}");
                if shown.held {
                    assert!(!over, "{name}, state {i}: held again");
                    first.get_or_insert(shown.at);
                    held = Some(shown.at);
                } else {
                    over |= held.is_some();
                }
                if lab.now >= end {
                    break;
                }
            }
        }
        let held = held.zip(first).map(|(a, b)| a - b).expect("a hold");
        assert!(
            held + 200 * MS >= MOST && held <= MOST + STEADY + 200 * MS,
            "{name}: held {held:?}, notes {:?}",
            lab.scene.notes()
        );
        let s = lab.step(last);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{name}: {s:#?}");
    }
}

/// A block as tall as the view under a short conversation, blank rows
/// between it and the box pinned to the foot, and one taller, paused 4.9 s
/// past the four seconds: the view is the rows over the box less the
/// harness's blank row over it, as when the conversation fills it, so each
/// is held to its last row.
#[test]
fn a_block_as_tall_as_the_view_over_blank_rows_under_a_pinned_box_is_held_to_its_last_row() {
    for opencode in [false, true] {
        let l = Layout { opencode, ..FULL };
        let view = pauses("the view", l, (93, 60), 100 * MS);
        let l = Layout { said: 1, ..l };
        for n in [view, view + 2] {
            let name = format!("{n} rows, view {view} in 40, said 1, opencode {opencode}");
            let fit = pauses_in(&name, l.rows, &typed(l, n), (n, 2), 4_900 * MS);
            assert!(fit.stands, "{name}: {fit:?}");
        }
    }
}

/// A block one row shorter than the view, paused 4.9 s past the four
/// seconds: it is not as tall as the view, so its hold ends with the four
/// seconds, [`STEADY`] after its last row, in the pause. Under a box pinned
/// right under the conversation, under one with blank rows between, under
/// one with no blank row over it, and in a bare stream under a pinned head.
#[test]
fn a_block_one_row_shorter_than_its_view_keeps_the_four_seconds() {
    let pinned = |opencode: bool| Layout {
        rows: 48,
        opencode,
        ..FULL
    };
    let mut cases = Vec::new();
    for opencode in [false, true] {
        let l = pinned(opencode);
        let view = pauses("the view", l, (93, 60), 100 * MS);
        let n = view - 1;
        cases.push((format!("pinned, opencode {opencode}"), l, n, typed(l, n)));
        let l = Layout { said: 1, ..l };
        cases.push((format!("said 1, opencode {opencode}"), l, n, typed(l, n)));
    }
    // A harness that keeps no blank row over its box.
    let l = pinned(false);
    let n = pauses("the view", l, (93, 60), 100 * MS) - 1;
    let gapless = typed(l, n).into_iter().map(|mut s| {
        let at = s.iter().position(|r| r == "+ box").expect("its box");
        s.remove(at - 1);
        s.push(String::new());
        s
    });
    cases.push(("no blank row over the box".into(), l, n, gapless.collect()));
    let l = Layout { head: 3, ..FULL };
    let n = l.rows - 3 - 1;
    cases.push(("bare, a head of 3".into(), l, n, streamed(l, n)));
    for (name, l, n, all) in cases {
        let mut lab = Lab::new(l.rows, 60);
        lab.card_rows = n;
        let at = 5 + 3 * usize::from(n * 2 / 3) - 1;
        let mut began = None;
        for s in &all[..=at] {
            if lab.step(s).held {
                began.get_or_insert(lab.now);
            }
        }
        assert!(began.is_some(), "{name}: no hold");
        let paused = lab.now;
        let mut let_go = None;
        while lab.now < paused + 4_900 * MS {
            let s = lab.at(lab.now + 100 * MS, &all[at]);
            if !s.held {
                let_go.get_or_insert(lab.now - paused);
            }
        }
        let let_go = let_go.unwrap_or_else(|| panic!("{name}, {n} rows: held through the pause"));
        assert!(
            let_go <= STEADY + 100 * MS,
            "{name}: let go {let_go:?} into the pause"
        );
        assert_eq!(lab.scene.notes(), ["hold: 4 s"], "{name}");
    }
}

/// The same block typed slowly, a state every 200 ms (57 s): the hold goes
/// on past [`LONGEST`] while its rows come, until its last row.
#[test]
fn a_block_taller_than_the_screen_typed_past_sixteen_seconds_is_held_to_its_last_row() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let (last, before) = all.split_last().expect("states");
    let mut began = None;
    for (i, s) in before.iter().enumerate() {
        let shown = lab.at(lab.now + 200 * MS, s);
        assert!(shown.bands.is_empty(), "state {i}: {shown:#?}");
        if shown.held {
            began.get_or_insert(shown.at);
        } else {
            assert!(began.is_none(), "state {i}: let go");
        }
    }
    assert!(lab.now > began.expect("a hold") + 3 * LONGEST);
    let s = lab.at(lab.now + 200 * MS, last);
    assert!(!s.held);
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    assert_eq!((s.bands[0].3, s.bands[0].4), (1, 9));
}

/// Pi leaves its synchronized update open inside a held block taller than
/// the view, for 1.9 s: the screen read once the pipe's wait for its end is
/// over is half drawn, its top rows already moved up a row, the rest not,
/// so one block row stands twice. The hold stands as it stood: nothing of
/// the half-drawn screen is read as a wheel or as text over the block, and
/// the card comes whole with the block's last row.
#[test]
fn a_half_drawn_screen_in_a_hold_is_held_as_it_stood() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let (last, before) = all.split_last().expect("states");
    // At row 50, the conversation already scrolled under the block.
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &before[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    // Row 51 drawn in its top 13 rows only.
    let next = &before[at + 3];
    let mut torn = before[at].clone();
    torn[..13].clone_from_slice(&next[..13]);
    assert_ne!(torn, before[at]);
    lab.torn = true;
    for k in 0..19 {
        let s = lab.at(lab.now + 100 * MS, &torn);
        assert!(s.held && s.bands.is_empty(), "{k}: {s:#?}");
        assert_eq!(s.text, held.text, "{k}");
        assert!(lab.scene.notes().is_empty(), "{k}: {:?}", lab.scene.notes());
    }
    lab.torn = false;
    for (i, s) in before.iter().enumerate().skip(at + 1) {
        let s = lab.step(s);
        assert!(s.held && s.bands.is_empty(), "state {i}: {s:#?}");
    }
    let s = lab.step(last);
    assert!(!s.held);
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    assert_eq!((s.bands[0].3, s.bands[0].4), (1, 9));
}

/// Esc or Ctrl-C while a block taller than the view is held and the
/// agent's synchronized update is left open: the hold ends [`INTERRUPTED`]
/// after the stop, as it would on a whole screen, not at the stall.
#[test]
fn an_interrupt_during_a_half_drawn_screen_ends_the_hold_in_300_ms() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    let mut torn = all[at].clone();
    torn[..13].clone_from_slice(&all[at + 3][..13]);
    lab.torn = true;
    let s = lab.at(lab.now + 100 * MS, &torn);
    assert!(s.held && s.text == held.text, "{s:#?}");
    let t = lab.now + 100 * MS;
    lab.scene.interrupt(t);
    let s = lab.at(t, &torn);
    assert!(s.held, "{s:#?}");
    assert!(s.next.is_some_and(|n| n <= t + INTERRUPTED), "{:?}", s.next);
    let s = lab.at(t + INTERRUPTED, &torn);
    assert!(!s.held, "held past the stop: {s:#?}");
    assert_ne!(s.text, held.text, "the held grid past the stop");
}

/// The person typed their prompt before a block taller than the view is
/// held: a key before the settle is not one in it, and a half-drawn screen
/// read in the hold still stands as held.
#[test]
fn a_key_before_the_hold_leaves_a_half_drawn_hold_standing() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    lab.scene.touched(Duration::ZERO);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    let mut torn = all[at].clone();
    torn[..13].clone_from_slice(&all[at + 3][..13]);
    lab.torn = true;
    for k in 0..19 {
        let s = lab.at(lab.now + 100 * MS, &torn);
        assert!(s.held && s.text == held.text, "{k}: {s:#?}");
    }
}

/// The person types in the editor while a block taller than the view is
/// typed and held, before its last row: no settle has begun, so the key is
/// not one in it, and a half-drawn screen read after it still stands as
/// held.
#[test]
fn a_key_during_the_hold_leaves_a_half_drawn_hold_standing() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    lab.scene.touched(lab.now);
    let s = lab.step(&all[at]);
    assert!(s.held && s.text == held.text, "after the key: {s:#?}");
    let mut torn = all[at].clone();
    torn[..13].clone_from_slice(&all[at + 3][..13]);
    lab.torn = true;
    for k in 0..19 {
        let s = lab.at(lab.now + 100 * MS, &torn);
        assert!(s.held && s.text == held.text, "{k}: {s:#?}");
    }
}

/// Pi's synchronized update left open inside a held block taller than the
/// view, the screen read half drawn, and no row after it: the hold stands
/// as it stood, waking by its stall ([`STALL`]), and no longer. An update
/// that never ends does not keep the conversation held: past the stall its
/// screen is read as any other, its fewer rows in view are no growth, and
/// the block is given up.
#[test]
fn a_half_drawn_screen_does_not_hold_past_the_stall() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    let stopped = lab.now;
    let mut torn = all[at].clone();
    torn[..13].clone_from_slice(&all[at + 3][..13]);
    lab.torn = true;
    let mut t = stopped;
    while t + 100 * MS < stopped + STALL {
        t += 100 * MS;
        let s = lab.at(t, &torn);
        assert!(s.held && s.bands.is_empty(), "{t:?}: {s:#?}");
        assert_eq!(s.text, held.text, "{t:?}");
        // It wakes by the stall, whatever comes from the agent.
        assert!(
            s.next.is_some_and(|n| n <= stopped + STALL),
            "{t:?}: {:?}",
            s.next
        );
    }
    // Past the stall the half-drawn screen is read as any other, and the
    // held grid does not stand again: fewer rows in view are no growth, so
    // the block's rows stalled a stall after its furthest row, and it is
    // given up, shown as the agent has it, and never held again.
    let mut t = stopped + STALL;
    while t < stopped + 3 * STALL {
        t += 100 * MS;
        let s = lab.at(t, &torn);
        assert!(!s.held, "{t:?}: held past the stall: {s:#?}");
        assert_ne!(s.text, held.text, "{t:?}: the held grid again");
    }
    assert_eq!(lab.scene.notes(), ["hold: stalled"]);
}

/// The person scrolls Tiles' own view up while a block taller than the view
/// is held and the agent's synchronized update is open: the view they
/// scroll to shows, not the held screen.
#[test]
fn a_scroll_of_tiles_own_view_during_a_half_drawn_screen_shows_it() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    let mut torn = all[at].clone();
    torn[..13].clone_from_slice(&all[at + 3][..13]);
    lab.torn = true;
    let s = lab.at(lab.now + 100 * MS, &torn);
    assert!(s.held, "{s:#?}");
    lab.up = 3;
    let s = lab.at(lab.now + 100 * MS, &torn);
    assert!(!s.held, "{s:#?}");
    assert_ne!(s.text, held.text);
    assert!(lab.scene.held_view().is_none());
}

/// A card enters while the next block's hold stands, and the screen is read
/// half drawn inside the agent's open synchronized update meanwhile: its
/// entrance goes on by the clock through those frames and after them, no
/// step put back as late.
#[test]
fn an_entrance_across_a_half_drawn_screen_in_a_hold_goes_on_by_the_clock() {
    let mut lab = Lab::new(40, 60);
    lab.card_rows = 4;
    let first = typed(FULL, 4);
    let (whole, before) = first.split_last().expect("states");
    for s in before {
        lab.step(s);
    }
    let s = lab.step(whole);
    let t0 = lab.now;
    assert_eq!((s.held, s.bands.len()), (false, 1), "{s:#?}");
    assert_eq!(s.bands[0].3, 1);
    // The next block opens under it and is held.
    let mut talk: Vec<String> = (1..=FULL.said).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    talk.push("  ```tiles".into());
    talk.extend((1..=4).map(|k| format!("  [tile:a1b2c3 {k:02}/04]")));
    talk.push("  And another.".into());
    talk.push("  ```tiles".into());
    let next: Vec<Vec<String>> = (1..=3)
        .map(|k| {
            let rows = (1..=k).map(|r| format!("  [tile:d4e5f6 {r:02}/04]"));
            let talk: Vec<String> = talk.iter().cloned().chain(rows).collect();
            screen(FULL, &talk, 100 + k)
        })
        .collect();
    let s = lab.at(t0 + 50 * MS, &next[0]);
    assert!(s.held, "{s:#?}");
    let step = |s: &Shown| s.bands.iter().find(|b| b.0 == 0xa1_b2c3).map(|b| b.3);
    // Read half drawn: its top rows already the next state's.
    let mut torn = next[0].clone();
    torn[..13].clone_from_slice(&next[1][..13]);
    lab.torn = true;
    // A step each 50 ms from the first.
    for (k, want) in [(100, 3), (150, 4), (200, 5)] {
        let s = lab.at(t0 + k * MS, &torn);
        assert!(s.held, "{k}: {s:#?}");
        assert_eq!(step(&s), Some(want), "{k}: {s:#?}");
    }
    lab.torn = false;
    for (k, want, state) in [(250, 6, &next[1]), (300, 7, &next[2])] {
        let s = lab.at(t0 + k * MS, state);
        assert!(s.held, "{k}: {s:#?}");
        assert_eq!(step(&s), Some(want), "{k}: {s:#?}");
    }
    let late = lab.scene.notes().iter().any(|n| n.contains("came late"));
    assert!(!late, "{:?}", lab.scene.notes());
}

/// The window changes size while a block is held and the agent's
/// synchronized update is open: the screen read at the new size is not
/// stood over by the held grid of the old one.
#[test]
fn a_resize_during_a_half_drawn_screen_in_a_hold_is_not_stood_over() {
    let mut lab = Lab::new(40, 60);
    let (_, held) = half(&mut lab, FULL, 5 + 30);
    assert!(held.held, "{held:#?}");
    let wide = Layout { rows: 44, ..FULL };
    let resized = &typed(wide, N)[5 + 30];
    lab.rows = 44;
    lab.torn = true;
    let s = lab.at(lab.now + 100 * MS, resized);
    assert_eq!(s.text.len(), 44, "{s:#?}");
    assert_ne!(s.text[..40], held.text[..], "the held grid of the old size");
}

/// The block of 93 rows in 48, paused 2.5 s after its row 60, with the
/// reveal waiting for the screen to settle ([`SETTLE`]), as the pipe has it:
/// held to its last row, the conversation stands through that wait, and the
/// card is never drawn before its entrance's first step.
#[test]
fn a_block_taller_than_the_screen_held_to_its_last_row_shows_no_card_before_it_enters() {
    for opencode in [true, false] {
        let l = Layout {
            rows: 48,
            opencode,
            ..FULL
        };
        let mut lab = Lab::new(l.rows, 60);
        lab.scene.settle = SETTLE;
        lab.card_rows = 93;
        let all = typed(l, 93);
        let (last, before) = all.split_last().expect("states");
        let at = 5 + 3 * 60 - 1;
        for (i, s) in before.iter().enumerate() {
            let t = lab.now + if i == at + 1 { 2_500 * MS } else { 45 * MS };
            let s = lab.at(t, s);
            assert!(s.bands.is_empty(), "opencode {opencode}, state {i}: {s:#?}");
        }
        // Its last row, a frame each 10 ms: nothing of it but its entrance.
        let t0 = lab.now + 45 * MS;
        let mut entered = None;
        for k in 0..=30 {
            let s = lab.at(t0 + 10 * MS * k, last);
            match (entered, s.bands.first()) {
                (None, None) => assert!(s.held, "opencode {opencode}, {k}: {s:#?}"),
                (None, Some(b)) => {
                    assert_eq!(b.3, 1, "opencode {opencode}, {k}: drawn before it enters");
                    entered = Some(k);
                }
                _ => {}
            }
        }
        assert!(
            entered.is_some_and(|k| 10 * MS * k <= SETTLE.1),
            "opencode {opencode}: {entered:?}"
        );
    }
}

/// The states of a reply whose block opens at the conversation's top, as on
/// a fresh screen, with no line above it; the last is the first with the
/// block whole.
fn typed_at_top(l: Layout, n: u16) -> Vec<Vec<String>> {
    let mut talk: Vec<String> = Vec::new();
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut tick = 0;
    let mut draw = |talk: &[String]| {
        tick += 1;
        out.push(screen(l, talk, tick));
    };
    draw(&talk);
    talk.push("  ```ti".into());
    draw(&talk);
    talk.pop();
    talk.push("  ```tiles".into());
    draw(&talk);
    for k in 1..=n {
        let line = format!("  [tile:a1b2c3 {k:02}/{n:02}]");
        for cut in [5, 15] {
            talk.push(line[..cut].into());
            draw(&talk);
            talk.pop();
        }
        talk.push(line);
        draw(&talk);
    }
    out
}

/// A block shorter than the view that opens at its top, as on a fresh
/// screen, the agent's box following it, and pauses past the four seconds:
/// only a block as tall as the view is held to its last row (ADR-120). This
/// one keeps the four seconds and, as its place would be the whole view,
/// shows as far as it is typed.
#[test]
fn a_block_shorter_than_the_view_from_its_top_keeps_the_four_seconds() {
    let l = Layout {
        pinned: false,
        ..FULL
    };
    let mut lab = Lab::new(l.rows, 60);
    let all = typed_at_top(l, N);
    assert_eq!(all[2][0], "  ```tiles", "the block opens at the top");
    // Stopped at row 10 of 22, in a view of more than 30 rows.
    let at = 2 + 3 * 10;
    let mut began = None;
    for (i, s) in all[..=at].iter().enumerate() {
        let s = lab.step(s);
        assert!(s.bands.is_empty(), "state {i}: {s:#?}");
        if s.held {
            began.get_or_insert(s.at);
        }
    }
    let began = began.expect("a hold");
    let s = lab.at(began + MOST - MS, &all[at]);
    assert!(s.held && s.bands.is_empty(), "{s:#?}");
    let s = lab.at(began + MOST, &all[at]);
    assert!(!s.held, "held past the four seconds: {s:#?}");
    assert_eq!(lab.scene.notes(), ["hold: 4 s"]);
    assert_eq!(s.bands.len(), 1, "as far as it is typed: {s:#?}");
}

/// Plays the first `states` of a reply, to the middle of its block.
fn half(lab: &mut Lab, l: Layout, states: usize) -> (Vec<Vec<String>>, Shown) {
    let all = typed(l, N);
    let mut shown = None;
    for s in &all[..states] {
        shown = Some(lab.step(s));
    }
    (all, shown.expect("a frame"))
}

/// A block that stops early: [`MOST`] after its hold began its place shows,
/// blank, and the card whole in it with its last row.
#[test]
fn a_hold_waits_four_seconds_for_a_row_and_then_shows_the_cards_place() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    let mut began = None;
    // Stopped at row 10.
    for s in &all[..35] {
        if lab.step(s).held {
            began.get_or_insert(lab.now);
        }
    }
    let at = 34;
    let end = began.expect("a hold") + MOST;
    assert!(lab.now + STEADY < end);
    assert!(lab.at(end - MS, &all[at]).held);
    let s = lab.at(end, &all[at]);
    // The agent's own rows, the block's blank.
    assert_eq!((s.held, s.bands.len(), s.next), (false, 0, None));
    assert_eq!(
        s.text,
        all[at].iter().map(|l| agents(l)).collect::<Vec<_>>()
    );
    assert_eq!(lab.scene.notes(), ["hold: 4 s"]);
    // The rest of its rows: never held again, no card before the last.
    for s in &all[at + 1..all.len() - 1] {
        let s = lab.step(s);
        assert_eq!((s.held, s.bands.len()), (false, 0));
    }
    let s = lab.step(&all[all.len() - 1]);
    assert_eq!((s.held, s.bands.len(), s.bands[0].3), (false, 1, 1));
    assert_eq!(s.bands[0].2, N);
    assert!(lab.scene.notes().is_empty());
}

/// A block whose rows keep coming, a row a second, is held past [`MOST`]
/// until its card's first frame: the conversation stands, and never shows
/// a blank place. Rows that stop for [`STEADY`] past [`MOST`] end it.
#[test]
fn a_hold_goes_on_while_the_rows_come_steadily() {
    for stops in [false, true] {
        let mut lab = Lab::new(40, 60);
        let all = typed(FULL, N);
        let (mut snapshot, mut began) = (None, None);
        for s in &all[..35] {
            let s = lab.step(s);
            if s.held {
                began.get_or_insert(lab.now);
            } else {
                snapshot = Some(s.text);
            }
        }
        let (snapshot, began) = (snapshot.expect("a snapshot"), began.expect("a hold"));
        // A row a second from row 10: 12 s, three times the most.
        let mut at = 34;
        while at + 3 < all.len() - 1 {
            at += 3;
            let s = lab.at(lab.now + STEADY - MS, &all[at]);
            assert!(s.held, "row {at}");
            for (a, b) in s.text.iter().zip(&snapshot) {
                // A spinner turns in its place.
                let word = |t: &str| t.split(' ').next().map(str::to_owned);
                let same = if turns(a) { word(a) == word(b) } else { a == b };
                assert!(same, "row {at}: {a:?} was {b:?}");
            }
            assert_eq!(s.next, Some((lab.now + STEADY).max(began + MOST)));
        }
        assert!(lab.now > began + 2 * MOST);
        if stops {
            // Its place, blank: the block is shorter than the view.
            let end = lab.now + STEADY;
            assert!(lab.at(end - MS, &all[at]).held);
            let s = lab.at(end, &all[at]);
            assert_eq!((s.held, s.bands.len(), s.next), (false, 0, None));
            assert_eq!(lab.scene.notes(), ["hold: 4 s"]);
            continue;
        }
        let s = lab.at(lab.now + STEADY - MS, &all[all.len() - 1]);
        assert_eq!((s.held, s.bands.len(), s.bands[0].3), (false, 1, 1));
        assert_eq!(s.bands[0].2, N);
        assert!(lab.scene.notes().is_empty());
    }
}

/// However steadily its rows come, a hold lasts [`LONGEST`] at most.
#[test]
fn a_hold_lasts_sixteen_seconds_at_most() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    let mut began = None;
    for s in &all[..8] {
        if lab.step(s).held {
            began.get_or_insert(lab.now);
        }
    }
    let began = began.expect("a hold");
    let end = began + LONGEST;
    // A state every 900 ms: its 66 states take 59 s.
    let mut at = 7;
    while lab.now + 900 * MS < end {
        at += 1;
        let s = lab.at(lab.now + 900 * MS, &all[at]);
        assert!(s.held, "state {at}");
        assert_eq!(s.next, Some((lab.now + STEADY).clamp(began + MOST, end)));
    }
    let s = lab.at(end, &all[at]);
    assert_eq!((s.held, s.bands.len()), (false, 0));
    assert_eq!(lab.scene.notes(), ["hold: 4 s"]);
    for s in &all[at + 1..all.len() - 1] {
        assert!(!lab.step(s).held);
    }
}

#[test]
fn an_interrupt_after_the_four_seconds_shows_the_cards_first_rows() {
    let mut lab = Lab::new(40, 60);
    let (all, _) = half(&mut lab, FULL, 5 + 30);
    assert_eq!(lab.at(lab.now + MOST, &all[34]).bands.len(), 0);
    lab.scene.interrupt(lab.now);
    let s = lab.step(&all[34]);
    assert_eq!((s.bands[0].2, s.bands[0].3, s.next), (10, 9, None));
}

#[test]
fn an_interrupt_ends_a_hold_in_300_ms() {
    let mut lab = Lab::new(40, 60);
    let (all, _) = half(&mut lab, FULL, 5 + 30);
    lab.now += 100 * MS;
    lab.scene.interrupt(lab.now);
    let t = lab.now;
    let s = lab.at(t + MS, &all[34]);
    assert!(s.held);
    assert_eq!(s.next, Some(t + INTERRUPTED));
    assert!(!lab.at(t + INTERRUPTED, &all[34]).held);
    // With nothing held it does nothing.
    lab.scene.interrupt(lab.now);
}

#[test]
fn new_text_right_under_the_last_typed_row_ends_a_hold() {
    let mut lab = Lab::new(40, 60);
    let (all, _) = half(&mut lab, FULL, 5 + 30);
    let mut cut = all[34].clone();
    cut.remove(0);
    let at = cut
        .iter()
        .rposition(|l| l.contains("[tile"))
        .expect("a row");
    cut.insert(at + 1, "  and so on".into());
    let t = lab.now + MS;
    assert!(lab.at(t, &cut).held);
    assert!(lab.at(t + TEXT_UNDER - MS, &cut).held);
    assert!(!lab.at(t + TEXT_UNDER, &cut).held);
    // A spinner there is not a line that stays.
    let mut lab = Lab::new(40, 60);
    half(&mut lab, FULL, 5 + 30);
    for k in 0..20 {
        cut[at + 1] = format!("  working {k}");
        assert!(lab.at(t + 100 * MS * k, &cut).held);
    }
}

#[test]
fn reduced_motion_and_off_enter_by_their_own_frames() {
    let play = |frames, steps| {
        let mut lab = Lab::new(40, 60);
        lab.scene.entrance(frames, steps);
        let all = typed(FULL, N);
        let mut s = None;
        for a in &all {
            s = Some(lab.step(a));
        }
        let mut out = vec![s.expect("a frame")];
        while let Some(due) = out.last().and_then(|s| s.next) {
            assert!(due > lab.now && out.len() < 400);
            let s = lab.at(due, &all[all.len() - 1]);
            out.push(s);
        }
        let t0 = out[0].at;
        out.iter()
            .map(|s| ((s.at - t0).as_millis(), s.bands[0].3, s.bands[0].4))
            .collect::<Vec<_>>()
    };
    // Off: one frame, the settled card.
    assert_eq!(play(None, 8), [(0, 0, 0)]);
    // A sink of no steps, and an entrance of no moving frame.
    assert_eq!(play(Some((10, 50)), 0), [(0, 9, 9)]);
    assert_eq!(play(Some((2, 50)), 8), [(0, 1, 1)]);
    // Main's clock (ADR-030): each moving frame its 50 ms from the reveal,
    // the settled card after the last.
    let full = play(Some((10, 50)), 8);
    assert_eq!(full.len(), 9);
    assert_eq!(full[..3], [(0, 1, 9), (50, 2, 9), (100, 3, 9)]);
    assert_eq!(full[7..], [(350, 8, 9), (400, 9, 9)]);
    // 60 a second, where they are drawn so and the terminal shows them.
    let fine = play(Some((16, 17)), 14);
    assert_eq!((fine.len(), fine[14]), (15, (238, 15, 15)));
    assert!(fine.windows(2).all(|w| w[1].0 - w[0].0 <= 18));
    // Reduce, shorter by itself, is not drawn out.
    assert_eq!(play(Some((4, 50)), 8), [(0, 1, 3), (50, 2, 3), (100, 3, 3)]);
    // Three steps of eight, over the same time.
    assert_eq!(
        play(Some((10, 50)), 3),
        [(0, 1, 9), (133, 3, 9), (266, 6, 9), (400, 9, 9)]
    );
    assert_eq!(play(Some((u16::MAX, 1)), u8::MAX).len(), 254);
}

/// A step later than its time shows the frame after the one shown, not the
/// one the clock has gone on to, and each frame after it has its own 50 ms
/// from it: no frame of main's is left out. A frame later than the
/// entrance's whole length was the loop away, not a late step: the clock's.
#[test]
fn a_late_frame_shows_the_next_frame_and_each_after_it_its_time() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    for s in &all {
        lab.step(s);
    }
    let t0 = lab.now;
    let last = &all[all.len() - 1];
    let s = lab.at(t0 + 120 * MS, last);
    assert_eq!((s.bands[0].3, s.next), (2, Some(t0 + 170 * MS)));
    for k in 3..=8 {
        let s = lab.at(t0 + (120 + 50 * (k - 2)) * MS, last);
        assert_eq!(s.bands[0].3, u8::try_from(k).unwrap(), "frame {k}");
    }
    assert_eq!(lab.at(t0 + 469 * MS, last).bands[0].3, 8);
    assert_eq!(lab.at(t0 + 470 * MS, last).bands[0].3, 9);
    let mut away = Lab::new(40, 60);
    for s in &all {
        away.step(s);
    }
    assert_eq!(away.at(away.now + 5000 * MS, last).bands[0].3, 9);
}

/// The person wheels Tiles' own view up during an entrance: the card goes
/// on with it, as many rows lower, a late step at the frame after the one
/// shown (ADR-113).
#[test]
fn an_entrance_goes_on_in_our_own_scrolled_view() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    let mut whole = None;
    for s in &all {
        whole = lab.step(s).bands.first().copied();
    }
    let (card, row, rows, step, steps) = whole.expect("the card");
    assert_eq!(step, 1);
    let t0 = lab.now;
    let last = &all[all.len() - 1];
    lab.up = 3;
    let mut view: Vec<String> = (0..3).map(|i| format!("kept {i}")).collect();
    view.extend(last[..37].iter().cloned());
    let s = lab.at(t0 + STEP * 2 + 10 * MS, &view);
    let cut = rows.min(40 - (row + 3));
    // A step late: the next frame, not the clock's (no frame left out).
    assert_eq!(s.bands, [(card, row + 3, cut, 2, steps)]);
    assert_eq!(s.next, Some(t0 + STEP * 3 + 10 * MS));
    assert_eq!(lab.at(t0 + 5000 * MS, &view).bands[0].3, steps);
}

/// `OpenCode` moves its view two rows down its conversation while a card
/// taller than the view enters, and opens rows under the conversation for
/// the next chart, whose card exists: the space is held, the block's top
/// two rows as they stood, the rest the agent's own, two rows higher. The
/// entrance goes on by its clock: never the settled card for a frame, then
/// its entrance again (`OpenCode` 1.19.6 in foot, 30.02 s).
#[test]
fn an_entrance_goes_on_while_the_agent_s_view_moves_under_held_space() {
    let mut lab = Lab::new(40, 60);
    lab.card_rows = 40;
    let all = typed(OPENCODE, 40);
    let mut whole = None;
    for s in &all {
        whole = lab.step(s).bands.first().copied();
    }
    let (card, row, rows, step, steps) = whole.expect("the card");
    assert_eq!((row, step), (0, 1), "{rows}");
    let t0 = lab.now;
    lab.scene.expect(0x00d4_e5f6);
    // The view two rows on: the block's top two rows go, two blank rows
    // open under it, over the box.
    let last = &all[all.len() - 1];
    let end = last
        .iter()
        .rposition(|l| l.contains("[tile:"))
        .expect("its row");
    let mut moved = last[2..=end].to_vec();
    moved.extend([String::new(), String::new()]);
    moved.extend(last[end + 1..].iter().cloned());
    // A step late: the next frame, not the clock's (no frame left out).
    let s = lab.at(t0 + STEP * 2 + 10 * MS, &moved);
    assert_eq!(s.bands.len(), 1, "{:#?}", s.text);
    assert_eq!((s.bands[0].0, s.bands[0].3), (card, 2), "{:?}", s.bands);
    let s = lab.at(t0 + STEP * 3 + 10 * MS, &moved);
    assert_eq!((s.bands[0].0, s.bands[0].3), (card, 3), "{:?}", s.bands);
    assert_eq!(lab.at(t0 + 5000 * MS, &moved).bands[0].3, steps);
}

/// The person wheels Tiles' own view up during the entrance of a card
/// taller than the view: its rows above the agent's screen show on top, the
/// rest are the agent's, and the entrance goes on by its clock.
#[test]
fn an_entrance_goes_on_in_our_own_view_scrolled_over_a_tall_card_s_top() {
    let mut lab = Lab::new(40, 60);
    lab.card_rows = 50;
    let all = typed(FULL, 50);
    let mut whole = None;
    for s in &all {
        whole = lab.step(s).bands.first().copied();
    }
    let (card, row, rows, step, steps) = whole.expect("the card");
    let t0 = lab.now;
    let last = &all[all.len() - 1];
    let top = last
        .iter()
        .position(|l| l.contains("[tile:"))
        .expect("a row");
    let k: u16 = last[top]
        .split(' ')
        .find_map(|w| w.split('/').next()?.parse().ok())
        .expect("its number");
    assert_eq!((row, step, top), (0, 1, 0), "{rows}");
    // The three rows of the card above the agent's screen, then its own.
    lab.up = 3;
    let mut view: Vec<String> = (k - 3..k)
        .map(|j| format!("  [tile:a1b2c3 {j:02}/50]"))
        .collect();
    view.extend(last[..37].iter().cloned());
    // A step late: the next frame, not the clock's (no frame left out).
    let s = lab.at(t0 + STEP * 2 + 10 * MS, &view);
    assert_eq!((s.bands[0].0, s.bands[0].3), (card, 2), "{:?}", s.bands);
    assert_eq!(lab.at(t0 + 5000 * MS, &view).bands[0].3, steps);
}

#[test]
fn the_cursor_and_the_mouse_go_through_the_order_of_the_rows() {
    for (pinned, said) in [(true, 80), (false, 4)] {
        let l = Layout {
            said,
            pinned,
            ..FULL
        };
        let mut lab = Lab::new(40, 60);
        let all = typed(l, N);
        let mut at = None;
        for s in &all[..5 + 30] {
            let row = s.iter().position(|l| l == "+ box").expect("a box");
            lab.cursor = (u16::try_from(row).expect("a row"), true);
            let shown = lab.step(s);
            let y = shown.cursor.expect("the cursor shows");
            assert_eq!(shown.text[usize::from(y)], "+ box");
            // It stays where it was once the block is being typed.
            if shown.held {
                assert_eq!(*at.get_or_insert(y), y, "pinned {pinned}");
            }
            // Every shown row of the agent's is that row of its own grid.
            for y in 0..40 {
                if let Some(to) = lab.scene.mouse_row(y) {
                    let (a, b) = (&shown.text[usize::from(y)], &s[usize::from(to)]);
                    assert_eq!(*a, agents(b), "row {y}");
                }
                assert!(lab.scene.nearest_row(y) < 40);
            }
        }
        // A row that fills what the block leaves has none of the agent's.
        assert!((0..40).any(|y| lab.scene.mouse_row(y).is_none()));
        lab.step(&all[all.len() - 1]);
        assert!((0..40).all(|y| lab.scene.mouse_row(y) == Some(y)));
        assert_eq!(lab.scene.nearest_row(7), 7);
    }
}

#[test]
fn a_cursor_in_the_block_does_not_show() {
    let mut lab = Lab::new(40, 60);
    half(&mut lab, FULL, 5 + 29);
    let all = typed(FULL, N);
    let row = all[34]
        .iter()
        .rposition(|l| l.contains("[tile"))
        .expect("a row");
    lab.cursor = (u16::try_from(row).expect("a row"), true);
    let s = lab.step(&all[34]);
    assert!(s.held && s.cursor.is_none());
}

#[test]
fn a_card_scrolled_away_and_back_is_not_held_and_does_not_enter_again() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    for s in &all {
        lab.step(s);
    }
    let last = all[all.len() - 1].clone();
    lab.at(lab.now + Duration::from_secs(1), &last);
    // The person scrolls the conversation up: the block leaves by the box a
    // row at a time, as a block being typed would come.
    let box_at = last.iter().position(|l| l == "+ box").expect("a box");
    let mut talk: Vec<String> = (0..60).map(|i| format!("  older {i}")).collect();
    talk.extend(last[..box_at - 1].iter().cloned());
    for up in (0..=25).chain((0..25).rev()) {
        let to = talk.len() - up;
        let mut s = talk[to - (box_at - 1)..to].to_vec();
        s.extend(last[box_at - 1..].iter().cloned());
        let shown = lab.step(&s);
        // All that is left of the block is its fence: as a new one begins.
        let fence = s[box_at - 2].contains("```");
        assert!(!shown.held || fence, "{up} up");
        assert!(
            shown.bands.iter().all(|b| b.3 == 9),
            "{up} up: {:?}",
            shown.bands
        );
        assert!(shown.next.is_none() || fence);
    }
}

#[test]
fn the_same_card_typed_again_is_held_and_has_two_settled_copies() {
    let l = Layout {
        rows: 80,
        said: 4,
        ..FULL
    };
    let mut lab = Lab::new(80, 60);
    let first = typed(l, N);
    for s in &first {
        lab.step(s);
    }
    lab.now += Duration::from_secs(2);
    // The same reply under the first.
    let box_at = first[0].len() - 3;
    let talk: Vec<String> = first[first.len() - 1]
        .iter()
        .take_while(|l| !l.is_empty() || l.contains("line"))
        .cloned()
        .collect();
    let mut snapshot = None;
    let mut held = 0;
    for k in 0..=3 * usize::from(N) {
        let mut t = talk.clone();
        t.push("  Again.".into());
        t.extend((1..=k / 3).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        if k % 3 > 0 {
            let line = format!("  [tile:a1b2c3 {:02}/{N:02}]", k / 3 + 1);
            t.push(line[..5 * (k % 3)].into());
        }
        t.resize(box_at, String::new());
        t.extend(["", "+ box", "spin"].map(String::from));
        let s = lab.step(&t);
        if k == 0 {
            snapshot = Some(s);
        } else if k < 3 * usize::from(N) {
            assert!(s.held, "{k}");
            held += 1;
            let snap = snapshot.as_ref().expect("a snapshot");
            assert_eq!((&s.text, &s.bands), (&snap.text, &snap.bands), "{k}");
        } else {
            assert!(!s.held);
            assert_eq!(s.bands.len(), 2);
            assert!(
                s.bands.iter().all(|b| b.3 == 9 && b.4 == 9),
                "{:?}",
                s.bands
            );
            assert_eq!(s.next, None, "the entrance plays once a card");
        }
    }
    assert_eq!(held, 3 * usize::from(N) - 1);
}

#[test]
fn a_second_block_begun_in_the_frame_that_ends_the_first_is_held() {
    let l = Layout {
        rows: 80,
        said: 4,
        ..FULL
    };
    let mut lab = Lab::new(80, 60);
    let all = typed(l, N);
    for s in &all[..all.len() - 1] {
        lab.step(s);
    }
    let mut last = all[all.len() - 1].clone();
    let at = last
        .iter()
        .rposition(|l| l.contains("[tile"))
        .expect("a row");
    last[at + 2] = "  [tile:0d0e0f 01/22]".into();
    let s = lab.step(&last);
    assert!(s.held);
    assert_eq!(s.bands.len(), 1, "{:?}", s.bands);
    assert_eq!((s.bands[0].0, s.bands[0].3), (0xa1_b2c3, 1));
    let t0 = lab.now;
    // The first goes on entering while the second is typed.
    last[at + 3] = "  [tile:0d0e0f 02/22]".into();
    let s = lab.at(t0 + 50 * MS, &last);
    assert!(s.held);
    assert_eq!((s.bands.len(), s.bands[0].3), (1, 2));
}

#[test]
fn another_sessions_block_drawn_by_rows_and_a_prompt_are_never_held() {
    let mut lab = Lab::new(40, 60);
    lab.step(&screen(FULL, &["hi".into()], 1));
    for k in 1..=5 {
        let mut talk = vec!["hi".to_owned()];
        talk.extend((1..=k).map(|r| format!("[tile:ffffff {r:02}/05]")));
        let s = lab.step(&screen(FULL, &talk, 1 + k));
        assert!(!s.held && s.bands.is_empty());
        assert!(!s.text.iter().any(|t| t.contains("[t")), "{:?}", s.text);
    }
    // What the person types in the agent's box.
    for text in ["❯ [tile:a1", "> [ti", "│ › [t"] {
        let mut s = screen(FULL, &["hi".into()], 9);
        s[38] = text.into();
        assert!(!lab.step(&s).held, "{text}");
    }
    lab.cursor = (38, true);
    let mut s = screen(FULL, &["hi".into()], 9);
    s[38] = "  [tile:a1".into();
    assert!(!lab.step(&s).held);
}

#[test]
fn text_that_only_begins_like_a_token_is_let_go_and_left_alone() {
    let mut lab = Lab::new(40, 60);
    lab.step(&screen(FULL, &["hi".into()], 1));
    let s = screen(FULL, &["hi".into(), "  [ti".into()], 2);
    let t = lab.now + MS;
    assert!(lab.at(t, &s).held);
    assert!(!lab.at(t + MOST, &s).held);
    for k in 1..20 {
        assert!(!lab.at(t + MOST + 100 * MS * k, &s).held, "{k}");
    }
    // A `[` that turns out a link.
    let s = screen(FULL, &["hi".into(), "  [tip](a)".into()], 2);
    assert!(!lab.step(&s).held);
    let s = screen(FULL, &["hi".into(), "  [tip](a)".into(), "  [t".into()], 2);
    assert!(lab.step(&s).held);
}

#[test]
fn a_conversation_drawn_again_shows_its_cards_settled() {
    let mut lab = Lab::new(60, 60);
    let blank = screen(Layout { rows: 60, ..FULL }, &[], 1);
    lab.step(&blank);
    let block = |id: &str| {
        (1..=22)
            .map(|r| format!("[tile:{id} {r:02}/22]"))
            .collect::<Vec<_>>()
    };
    let talk = [block("a1b2c3"), vec!["and".into()], block("0d0e0f")].concat();
    let s = lab.step(&screen(Layout { rows: 60, ..FULL }, &talk, 2));
    assert_eq!(s.bands.len(), 2);
    assert!(s.bands.iter().all(|b| b.3 == b.4) && s.next.is_none());
    // One whole block at once, under text that stood there, is a reply.
    let l = Layout { rows: 60, ..FULL };
    let said = |more: &[String]| [&["hi".to_owned()], more].concat();
    let mut lab = Lab::new(60, 60);
    lab.step(&screen(l, &said(&[]), 1));
    let s = lab.step(&screen(l, &said(&talk[..22]), 2));
    assert_eq!((s.held, s.bands[0].3), (false, 1));
    // An old one, alone, that scrolling brings into view is not.
    let mut lab = Lab::new(60, 60);
    lab.step(&screen(l, &["one".into(), "two".into()], 1));
    let back = [&["zero".to_owned()], &talk[..22], &["one".to_owned()]].concat();
    let s = lab.step(&screen(l, &back, 2));
    assert_eq!((s.bands.len(), s.bands[0].3, s.next), (1, 9, None));
    // Nor is one that a resume draws.
    let mut lab = Lab::new(60, 60);
    lab.step(&blank);
    let s = lab.step(&screen(l, &said(&talk[..22]), 2));
    assert_eq!((s.bands.len(), s.bands[0].3, s.next), (1, 9, None));
    // The first grid of all is not.
    let mut lab = Lab::new(60, 60);
    let s = lab.step(&screen(Layout { rows: 60, ..FULL }, &talk[..22], 2));
    assert_eq!((s.held, s.bands[0].3), (false, 9));
}

/// On the main screen and on the alternate screen, where a held screen is
/// made again from the agent's redraw only when its box moves, or after a
/// width alone when its lines over the box are wrapped anew
/// ([`Scene::redrawn`]): no row here moves it, and none is wider than the
/// window.
#[test]
fn a_resize_in_a_hold_keeps_holding_on_the_pages_colour() {
    for (alternate, narrow) in [(false, false), (true, false), (false, true), (true, true)] {
        for said in [4, 80] {
            let what = format!("alternate {alternate}, narrow {narrow}, said {said}");
            let l = Layout { said, ..FULL };
            let mut lab = Lab::new(40, 60);
            lab.alternate = alternate;
            half(&mut lab, l, 5 + 30);
            lab.scene.resized();
            assert_eq!(lab.scene.notes(), ["hold: resized"], "{what}");
            let l = resize_to(&mut lab, l, narrow);
            let all = typed(l, N);
            let first = lab.step(&all[35]);
            assert!(first.held && first.bands.is_empty(), "{what}");
            assert!(!first.text.iter().any(|t| t.contains("[t")), "{what}");
            for s in &all[36..all.len() - 1] {
                let s = lab.step(s);
                assert!(s.held, "{what}: held");
                for (a, b) in s.text.iter().zip(&first.text) {
                    assert!(a == b || (turns(a) && turns(b)), "{what}: {a:?} was {b:?}");
                }
            }
            let s = lab.step(&all[all.len() - 1]);
            assert_eq!((s.held, s.bands.len()), (false, 1), "{what}");
            assert_eq!(s.bands[0].3, 1, "{what}");
        }
    }
}

/// The window 36 rows high, or 50 columns wide as high as it was, and the
/// layout the agent draws for it.
fn resize_to(lab: &mut Lab, l: Layout, narrow: bool) -> Layout {
    if narrow {
        (lab.cols, lab.edge) = (50, 50);
        return l;
    }
    lab.rows = 36;
    Layout { rows: 36, ..l }
}

/// The same with a row over the agent's box that turns by itself: Pi's
/// working line, a blank row and its editor under it; a status line under
/// the conversation; a clock pinned at the top; `OpenCode`'s own. The agent
/// draws for the new size at once and then only types its block, so every
/// held frame keeps the conversation's lines from the top, as the first did,
/// on either screen, after fewer rows or fewer columns.
#[test]
fn a_resize_in_a_hold_keeps_the_conversation_under_a_row_that_turns() {
    let ticks = |row: &str| row.contains("spin ") || turns(row);
    let layouts = [
        ("pi", Layout { pi: true, ..FULL }),
        (
            "status",
            Layout {
                status: true,
                ..FULL
            },
        ),
        ("head", Layout { head: 3, ..FULL }),
        (
            "opencode",
            Layout {
                opencode: true,
                ..FULL
            },
        ),
    ];
    for (alternate, narrow) in [(false, false), (true, false), (false, true), (true, true)] {
        for (name, l) in layouts {
            let name = format!("{name}, alternate {alternate}, narrow {narrow}");
            let mut lab = Lab::new(40, 60);
            lab.alternate = alternate;
            half(&mut lab, l, 5 + 30);
            lab.scene.resized();
            let l = resize_to(&mut lab, l, narrow);
            let all = typed(l, N);
            let first = lab.step(&all[35]);
            assert!(first.held, "{name}: held");
            for s in &all[36..all.len() - 1] {
                let s = lab.step(s);
                assert!(s.held, "{name}: held");
                for (y, (a, b)) in s.text.iter().zip(&first.text).enumerate() {
                    assert!(
                        a == b || (ticks(a) && ticks(b)),
                        "{name}, row {y}: {a:?} was {b:?}\n{:#?}",
                        s.text
                    );
                }
            }
        }
    }
}

/// The same with a box that follows the conversation: each row of the block
/// moves the agent's box down a row, and the held conversation stands where
/// the first held frame had it.
#[test]
fn a_resize_in_a_hold_keeps_the_conversation_over_a_box_that_follows_it() {
    for said in [12, 14, 19] {
        let l = Layout {
            said,
            pinned: false,
            ..FULL
        };
        let mut lab = Lab::new(40, 60);
        half(&mut lab, l, 5 + 30);
        lab.scene.resized();
        lab.rows = 36;
        let l = Layout { rows: 36, ..l };
        let all = typed(l, N);
        let first = lab.step(&all[35]);
        assert!(first.held, "said {said}: held");
        let top = first
            .text
            .iter()
            .position(|t| t == "  line 1")
            .expect("the conversation");
        let over = top + said + 2;
        for (i, s) in all[36..all.len() - 1].iter().enumerate() {
            let s = lab.step(s);
            assert!(s.held, "said {said}, state {i}: held");
            assert_eq!(
                s.text[..over],
                first.text[..over],
                "said {said}, state {i}: {:#?}",
                s.text
            );
        }
    }
}

/// A resize while a block is held on the main screen, the box following a
/// conversation shorter than the view, as Claude Code's: the block took
/// blank rows at the foot and moved nothing up, so the held conversation and
/// the box under it stay where they stood, at the new size as at the old,
/// with the agent's screen drawn for it.
#[test]
fn a_resize_in_a_hold_on_the_main_screen_keeps_a_short_conversation_where_it_stood() {
    for (said, head, status) in [(4, 0, false), (20, 3, true), (24, 0, true)] {
        for (k, to) in [(1, 41), (3, 41), (6, 41), (3, 36), (3, 50)] {
            let l = Layout {
                said,
                head,
                status,
                pinned: false,
                ..FULL
            };
            let at = format!("said {said}, head {head}, row {k}, 40 to {to}");
            let mut lab = Lab::new(40, 60);
            let (_, stood) = half(&mut lab, l, 5 + 3 * k);
            assert!(stood.held, "{at}: {stood:#?}");
            lab.scene.resized();
            assert_eq!(lab.scene.notes(), ["hold: resized"], "{at}");
            lab.rows = to;
            let all = typed(Layout { rows: to, ..l }, N);
            // The agent's first screen for the new size is short too.
            assert_eq!(all[4 + 3 * k].last().map(String::as_str), Some(""), "{at}");
            for s in &all[4 + 3 * k..all.len() - 1] {
                let s = lab.step(s);
                assert!(s.held, "{at}: {s:#?}");
                for (y, (a, b)) in s.text.iter().zip(&stood.text).enumerate() {
                    let same = a == b || turns(a) && turns(b);
                    assert!(same, "{at}, row {y}: {a:?} stood {b:?}\n{s:#?}");
                }
            }
        }
    }
}

/// The same with the conversation longer than the view and nothing pinned
/// at the top, as Claude Code's once it scrolls: each row of the block moves
/// the agent's view up a row, and the row of its cursor stays blank at the
/// foot under the box; or shorter, the block's first rows taking the blank
/// rows under it and the rest scrolling the view. The held conversation
/// stays where the hold showed it, moved only as the agent's view at the
/// new size moves it (its foot stands, so a row more is a row lower), with
/// none or two of the block's rows come between the last held grid and the
/// first after the resize; the rows the old size kept above the agent's new
/// screen may go blank, but none shows another line of the conversation.
#[test]
fn a_resize_in_a_hold_on_the_main_screen_keeps_a_scrolled_conversation_where_it_stood() {
    // Claude Code's screen: the row of its cursor blank under the box.
    let claude = |l: Layout| -> Vec<Vec<String>> {
        let mut all = typed(
            Layout {
                rows: l.rows - 1,
                ..l
            },
            N,
        );
        for s in &mut all {
            s.push(String::new());
        }
        all
    };
    let long = [(1, 41), (3, 41), (6, 41), (3, 36), (3, 50)];
    // The block's rows from the 11th on scroll the view, or the 9th on with
    // the status.
    let short = [(13, 41), (16, 42), (13, 36)];
    let cases = [(80, &long[..]), (24, &short[..])];
    for status in [false, true] {
        for ((said, k, to), more) in cases
            .iter()
            .flat_map(|(n, c)| c.iter().map(|(k, to)| (*n, *k, *to)))
            .flat_map(|c| [(c, 0), (c, 2)])
        {
            let l = Layout {
                said,
                head: 0,
                status,
                pinned: false,
                ..FULL
            };
            let at = format!("said {said}, status {status}, row {k}+{more}, 40 to {to}");
            let mut lab = Lab::new(40, 60);
            let all = claude(l);
            let mut stood = None;
            for s in &all[..5 + 3 * k] {
                stood = Some(lab.step(s));
            }
            let stood = stood.expect("a frame");
            assert!(stood.held, "{at}: {stood:#?}");
            // The agent's view has scrolled under the held conversation: by
            // every row of the block when it is long, by some when short.
            let said_row = |t: &[String]| t.iter().position(|r| r == "  Here is the chart.");
            let under = said_row(&stood.text).zip(said_row(&stood.live));
            let under = under.map(|(a, b)| a.checked_sub(b));
            assert!(under.is_some(), "{at}: {stood:#?}");
            let under = under.flatten().unwrap_or(0);
            assert!(
                under > 0 && (said == 80 || under + 2 < k),
                "{at}: {under}\n{stood:#?}"
            );
            assert_eq!(stood.live.last().map(String::as_str), Some(""), "{at}");
            lab.scene.resized();
            assert_eq!(lab.scene.notes(), ["hold: resized"], "{at}");
            lab.rows = to;
            let all = claude(Layout { rows: to, ..l });
            for s in &all[4 + 3 * (k + more)..all.len() - 1] {
                let s = lab.step(s);
                assert!(s.held, "{at}: {s:#?}");
                let mut kept = 0;
                for (y, a) in s.text.iter().enumerate() {
                    // The same row of the conversation's at the old size.
                    let was = (y + 40).checked_sub(usize::from(to));
                    let Some(b) = was.and_then(|b| stood.text.get(b)) else {
                        continue;
                    };
                    let same = a == b || turns(a) && turns(b);
                    assert!(
                        same || a.is_empty(),
                        "{at}, row {y}: {a:?} stood {b:?}\n{s:#?}"
                    );
                    kept += usize::from(same && !a.is_empty());
                }
                assert!(kept >= 15, "{at}: {kept} rows where they stood\n{s:#?}");
            }
        }
    }
}

/// A block held on Claude Code's main screen under a short conversation,
/// revealed while the next is typed, no resize: the next hold keeps the
/// conversation where the first had it.
#[test]
fn a_reveal_while_the_next_is_typed_keeps_a_short_conversation_where_it_stood() {
    for said in [4usize, 12, 20] {
        let l = Layout {
            said,
            head: 0,
            status: false,
            pinned: false,
            rows: 39,
            ..FULL
        };
        let claude = |talk: &[String], tick: usize| -> Vec<String> {
            let mut s = screen(l, talk, tick);
            s.push(String::new());
            s
        };
        let mut lab = Lab::new(40, 60);
        lab.card_rows = 4;
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        lab.step(&claude(&talk, 0));
        talk.push("  ```tiles".into());
        let mut stood = None;
        for k in 1..=3 {
            talk.push(format!("  [tile:a1b2c3 {k:02}/04]"));
            stood = Some(lab.step(&claude(&talk, k)));
        }
        let stood = stood.expect("a frame");
        assert!(stood.held, "said {said}: {stood:#?}");
        talk.push("  [tile:a1b2c3 04/04]".into());
        talk.push("  And another.".into());
        talk.push("  ```tiles".into());
        for k in 1..=3 {
            talk.push(format!("  [tile:d4e5f6 {k:02}/04]"));
            let s = lab.step(&claude(&talk, 3 + k));
            assert!(s.held, "said {said}, row {k}: {s:#?}");
            for y in 0..=said {
                assert_eq!(
                    s.text[y], stood.text[y],
                    "said {said}, row {k}, line {y}\n{s:#?}"
                );
            }
        }
    }
}

/// The same when the rows between the two holds outgrow the blank rows the
/// first left under the box, its view not yet scrolled at its last held
/// grid: the revealed block's last row, the line after it, the next fence
/// and its first row come in one frame and scroll the agent's view by two.
/// The next hold keeps the conversation where the first had it; the two
/// lines gone from the agent's screen show the page.
#[test]
fn a_reveal_while_the_next_is_typed_keeps_a_conversation_the_rows_between_scrolled() {
    let said = 29;
    let l = Layout {
        said,
        head: 0,
        status: false,
        pinned: false,
        rows: 39,
        ..FULL
    };
    let claude = |talk: &[String], tick: usize| -> Vec<String> {
        let mut s = screen(l, talk, tick);
        s.push(String::new());
        s
    };
    let mut lab = Lab::new(40, 60);
    lab.card_rows = 4;
    let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    lab.step(&claude(&talk, 0));
    talk.push("  ```tiles".into());
    let mut stood = None;
    for k in 1..=3 {
        talk.push(format!("  [tile:a1b2c3 {k:02}/04]"));
        stood = Some(lab.step(&claude(&talk, k)));
    }
    let stood = stood.expect("a frame");
    assert!(stood.held, "{stood:#?}");
    // Three blank rows under the box, the cursor's the last of them.
    assert_eq!(stood.live[0], "  line 1", "{stood:#?}");
    assert!(stood.live[37..].iter().all(String::is_empty), "{stood:#?}");
    assert!(!stood.live[36].is_empty(), "{stood:#?}");
    talk.push("  [tile:a1b2c3 04/04]".into());
    talk.push("  And another.".into());
    talk.push("  ```tiles".into());
    for k in 1..=3 {
        talk.push(format!("  [tile:d4e5f6 {k:02}/04]"));
        let s = lab.step(&claude(&talk, 3 + k));
        assert!(s.held, "row {k}: {s:#?}");
        assert_eq!(s.live[0], format!("  line {}", 2 + k), "row {k}: {s:#?}");
        for y in 0..=said {
            let (a, b) = (&s.text[y], &stood.text[y]);
            assert!(
                a == b || y < 2 && a.is_empty(),
                "row {k}, line {y}: {a:?} stood {b:?}\n{s:#?}"
            );
        }
    }
}

/// The row of the box on a screen.
fn box_row(rows: &[String]) -> Option<usize> {
    rows.iter().position(|r| r == "+ box")
}

/// A harness that pins its box to the foot of the main screen, a blank row
/// under it, its conversation short: a block revealed while the next is
/// typed leaves the box where the agent has it, and the conversation where
/// the first hold had it.
#[test]
fn a_reveal_while_the_next_is_typed_keeps_a_box_pinned_over_a_blank_row_where_the_agent_has_it() {
    for said in [4usize, 12, 20] {
        let l = Layout {
            said,
            head: 0,
            status: false,
            pinned: true,
            rows: 39,
            ..FULL
        };
        let pinned = |talk: &[String], tick: usize| -> Vec<String> {
            let mut s = screen(l, talk, tick);
            s.push(String::new());
            s
        };
        let mut lab = Lab::new(40, 60);
        lab.card_rows = 4;
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        lab.step(&pinned(&talk, 0));
        talk.push("  ```tiles".into());
        let mut stood = None;
        for k in 1..=3 {
            talk.push(format!("  [tile:a1b2c3 {k:02}/04]"));
            stood = Some(lab.step(&pinned(&talk, k)));
        }
        let stood = stood.expect("a frame");
        assert!(stood.held, "said {said}: {stood:#?}");
        assert_eq!(box_row(&stood.text), Some(37), "said {said}: {stood:#?}");
        talk.push("  [tile:a1b2c3 04/04]".into());
        talk.push("  And another.".into());
        talk.push("  ```tiles".into());
        for k in 1..=3 {
            talk.push(format!("  [tile:d4e5f6 {k:02}/04]"));
            let s = lab.step(&pinned(&talk, 3 + k));
            assert!(s.held, "said {said}, row {k}: {s:#?}");
            assert_eq!(
                box_row(&s.text),
                box_row(&s.live),
                "said {said}, row {k}\n{s:#?}"
            );
            for y in 0..=said {
                assert_eq!(
                    s.text[y], stood.text[y],
                    "said {said}, row {k}, line {y}\n{s:#?}"
                );
            }
        }
    }
}

/// The same box through a resize in a hold: at the new size the box stands
/// where the agent has it, and the short conversation where it stood.
#[test]
fn a_resize_in_a_hold_keeps_a_box_pinned_over_a_blank_row_where_the_agent_has_it() {
    for said in [4, 20] {
        for (k, to) in [(1, 41), (3, 41), (3, 36)] {
            let l = Layout {
                said,
                head: 0,
                status: false,
                pinned: true,
                ..FULL
            };
            // The agent's screen with its box pinned a row over the foot.
            let pinned = |l: Layout| -> Vec<Vec<String>> {
                let mut all = typed(
                    Layout {
                        rows: l.rows - 1,
                        ..l
                    },
                    N,
                );
                for s in &mut all {
                    s.push(String::new());
                }
                all
            };
            let at = format!("said {said}, row {k}, 40 to {to}");
            let mut lab = Lab::new(40, 60);
            let all = pinned(l);
            let mut stood = None;
            for s in &all[..5 + 3 * k] {
                stood = Some(lab.step(s));
            }
            let stood = stood.expect("a frame");
            assert!(stood.held, "{at}: {stood:#?}");
            assert_eq!(box_row(&stood.text), Some(37), "{at}: {stood:#?}");
            lab.scene.resized();
            assert_eq!(lab.scene.notes(), ["hold: resized"], "{at}");
            lab.rows = to;
            let all = pinned(Layout { rows: to, ..l });
            for s in &all[4 + 3 * k..all.len() - 1] {
                let s = lab.step(s);
                assert!(s.held, "{at}: {s:#?}");
                assert_eq!(box_row(&s.text), box_row(&s.live), "{at}\n{s:#?}");
                assert_eq!(box_row(&s.live), Some(usize::from(to) - 3), "{at}");
                for y in 0..=said {
                    assert_eq!(s.text[y], stood.text[y], "{at}, line {y}\n{s:#?}");
                }
            }
        }
    }
}

#[test]
fn a_view_scrolled_up_is_the_agents_own_and_the_hold_goes_on_after() {
    let mut lab = Lab::new(40, 60);
    let (all, held) = half(&mut lab, FULL, 5 + 30);
    lab.up = 12;
    let above: Vec<String> = (0..40).map(|i| format!("kept {i}")).collect();
    let s = lab.step(&above);
    assert!(!s.held);
    assert_eq!(s.text, above);
    lab.up = 0;
    let s = lab.step(&all[35]);
    assert!(s.held);
    assert_eq!(s.text[..36], held.text[..36]);
}

/// The window grown in a hold, the person reading above in Tiles' own view
/// while the agent draws its screen for the new size and types the block
/// whole, then back: a line the agent writes under the block just after
/// waits for the settle before the card enters, as it does with no resize.
#[test]
fn a_block_typed_whole_while_tiles_view_reads_above_after_a_resize_settles() {
    const ROWS: u16 = 6;
    for rows in [40, 41] {
        let mut lab = Lab::new(40, 60);
        lab.scene.settle = SETTLE;
        lab.card_rows = ROWS;
        let mut s = None;
        for state in &typed(FULL, ROWS)[..5 + 3 * 3] {
            s = Some(lab.step(state));
        }
        assert!(s.is_some_and(|s| s.held), "{rows}");
        let l = Layout { rows, ..FULL };
        if rows != lab.rows {
            lab.scene.resized();
            lab.rows = rows;
        }
        lab.up = 5;
        let all = typed(l, ROWS);
        let whole = all.last().expect("states");
        assert!(!lab.step(whole).held, "{rows}");
        lab.up = 0;
        let s = lab.step(whole);
        assert!(s.held && s.bands.is_empty(), "{rows}: {s:#?}");
        let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
        talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
        talk.extend((1..=ROWS).map(|r| format!("  [tile:a1b2c3 {r:02}/{ROWS:02}]")));
        talk.push("  more".into());
        let more = screen(l, &talk, 2);
        let t0 = lab.now + 40 * MS;
        let s = lab.at(t0, &more);
        assert!(s.held && s.bands.is_empty(), "{rows}: {s:#?}");
        assert!(!s.text.contains(&"  more".to_owned()), "{rows}: {s:#?}");
        let s = lab.at(t0 + SETTLE.0, &more);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{rows}: {s:#?}");
        assert!(s.text.contains(&"  more".to_owned()), "{rows}: {s:#?}");
    }
}

/// The window grown while the block is typed, with no scroll in Tiles' own
/// view, and the block whole on the first look after: no held screen is
/// made again for a settle, so the card shows at once on the live screen.
#[test]
fn a_block_whole_on_the_first_look_after_a_resize_shows_at_once() {
    const ROWS: u16 = 6;
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    lab.card_rows = ROWS;
    let mut s = None;
    for state in &typed(FULL, ROWS)[..5 + 3 * 3] {
        s = Some(lab.step(state));
    }
    assert!(s.is_some_and(|s| s.held));
    let l = Layout { rows: 41, ..FULL };
    lab.scene.resized();
    lab.rows = l.rows;
    let all = typed(l, ROWS);
    let s = lab.step(all.last().expect("states"));
    assert_eq!((s.held, s.bands.len()), (false, 1), "{s:#?}");
}

/// The window grown while the block's settle runs, with no scroll in Tiles'
/// own view: no held screen is made again for the settle, so the card shows
/// at once on the live screen.
#[test]
fn a_resize_in_a_running_settle_shows_the_card_at_once() {
    const ROWS: u16 = 6;
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    lab.card_rows = ROWS;
    let all = typed(FULL, ROWS);
    let mut s = None;
    for state in &all {
        s = Some(lab.step(state));
    }
    assert!(s.is_some_and(|s| s.held && s.bands.is_empty()));
    let l = Layout { rows: 41, ..FULL };
    lab.scene.resized();
    lab.rows = l.rows;
    let grown = typed(l, ROWS);
    let s = lab.at(lab.now + 20 * MS, grown.last().expect("states"));
    assert_eq!((s.held, s.bands.len()), (false, 1), "{s:#?}");
}

#[test]
fn a_dialog_over_the_conversation_shows_and_the_hold_goes_on_after() {
    let mut lab = Lab::new(40, 60);
    let (all, held) = half(&mut lab, FULL, 5 + 30);
    let dialog: Vec<String> = (0..40).map(|i| format!("dialog {i}")).collect();
    let s = lab.step(&dialog);
    assert_eq!((s.held, &s.text), (false, &dialog));
    let s = lab.step(&all[35]);
    assert!(s.held);
    assert_eq!(s.text[..36], held.text[..36]);
}

/// A dialog over the conversation while a block is held, then read inside
/// the agent's open synchronized update: the dialog is what the agent's
/// screen holds and what the person was shown, and the held grid does not
/// come back over it. The hold goes on once the conversation is back.
#[test]
fn a_dialog_read_half_drawn_in_a_hold_shows_the_dialog() {
    let mut lab = Lab::new(40, 60);
    let (all, held) = half(&mut lab, FULL, 5 + 30);
    let dialog: Vec<String> = (0..40).map(|i| format!("dialog {i}")).collect();
    let s = lab.step(&dialog);
    assert_eq!((s.held, &s.text), (false, &dialog));
    lab.torn = true;
    let s = lab.step(&dialog);
    assert_ne!(s.text, held.text, "the held grid over the dialog: {s:#?}");
    assert_eq!((s.held, &s.text), (false, &dialog));
    lab.torn = false;
    let s = lab.step(&all[35]);
    assert!(s.held);
}

/// A dialog over the conversation above a held block, the block's rows
/// still in view, then read inside the agent's open update: the hold goes
/// on under the agent's own grid, and what the person was shown is the
/// dialog; the held grid does not come back over it.
#[test]
fn a_dialog_over_the_conversation_above_a_held_block_read_half_drawn_shows_the_dialog() {
    let mut lab = Lab::new(40, 60);
    let (all, held) = half(&mut lab, FULL, 5 + 30);
    assert!(held.held, "{held:#?}");
    let top = all[34]
        .iter()
        .position(|r| r.contains("[t"))
        .expect("a row");
    let mut covered = all[34].clone();
    for (y, row) in covered[..top].iter_mut().enumerate() {
        *row = format!("dialog {y}");
    }
    let s = lab.step(&covered);
    assert!(s.held && s.text[..top] == covered[..top], "{s:#?}");
    lab.torn = true;
    for k in 0..3 {
        let t = lab.at(lab.now + 100 * MS, &covered);
        assert_ne!(t.text, held.text, "{k}: the held grid over the dialog");
        assert_eq!(t.text, s.text, "{k}");
    }
}

/// The same while a block taller than the view (93 rows in 48) is held to
/// its last row: the dialog stands in every frame read inside the update.
#[test]
fn a_dialog_read_half_drawn_in_a_hold_of_a_block_taller_than_the_view_shows_the_dialog() {
    let l = Layout {
        rows: 48,
        opencode: true,
        ..FULL
    };
    let mut lab = Lab::new(48, 60);
    lab.card_rows = 93;
    let all = typed(l, 93);
    let at = 5 + 3 * 50 - 1;
    let mut held = None;
    for s in &all[..=at] {
        held = Some(lab.step(s));
    }
    let held = held.expect("a frame");
    assert!(held.held, "{held:#?}");
    let dialog: Vec<String> = (0..48).map(|i| format!("dialog {i}")).collect();
    let s = lab.step(&dialog);
    assert_eq!((s.held, &s.text), (false, &dialog));
    lab.torn = true;
    for k in 0..5 {
        let s = lab.at(lab.now + 100 * MS, &dialog);
        assert_ne!(s.text, held.text, "{k}: the held grid over the dialog");
        assert_eq!(s.text, dialog, "{k}");
    }
}

#[test]
fn the_panel_right_of_the_conversation_stays_live() {
    let mut lab = Lab::new(40, 60);
    lab.edge = 45;
    let all = typed(FULL, N);
    for (i, s) in all.iter().enumerate() {
        let with: Vec<String> = s
            .iter()
            .enumerate()
            .map(|(y, l)| format!("{l:45.45}|side {y} {i}"))
            .collect();
        let shown = lab.step(&with);
        for (y, row) in shown.text.iter().enumerate() {
            assert!(row.ends_with(&format!("|side {y} {i}")), "{row:?}");
        }
        assert_eq!(shown.held, (3..all.len() - 1).contains(&i), "{i}");
    }
}

/// Grids of noise: no panic, the same grid for the same steps, and a shown
/// grid of the agent's own size.
#[test]
fn noise_never_panics_and_is_deterministic() {
    let mut seed = 7u64;
    let mut roll = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for _ in 0..150 {
        let (rows, cols) = (1 + roll(14) as u16, 1 + roll(40) as u16);
        let edge = roll(u64::from(cols) + 3) as u16;
        let (mut a, mut b) = (Scene::default(), Scene::default());
        a.entrance(Some(FRAMES), 8);
        b.entrance(Some(FRAMES), 8);
        let (mut rows, mut now) = (rows, Duration::ZERO);
        for _ in 0..40 {
            if roll(12) == 0 {
                rows = 1 + roll(14) as u16;
            }
            now += Duration::from_millis(roll(900));
            let lines: Vec<String> = (0..rows)
                .map(|_| match roll(8) {
                    0 => String::new(),
                    1 => "```tiles".into(),
                    2 => "```".into(),
                    3 => format!("[tile:a1b2c3 {:02}/09]", 1 + roll(9)),
                    4 => "[tile:a1b2".into(),
                    5 => "日本日本".into(),
                    _ => format!("line {}", roll(5)),
                })
                .map(|l| l.chars().take(usize::from(cols)).collect())
                .collect();
            let mut g = grid(rows, cols, &lines);
            g.cursor.row = roll(u64::from(rows)) as u16;
            g.cursor.shown = roll(2) == 0;
            g.up = u32::from(roll(9) == 0);
            g.alternate = roll(20) == 0;
            let mut look = frame::read(&g, edge, &mut |id| card(id, 9));
            if roll(6) == 0 {
                look.rows.truncate(2);
                look.blocks.truncate(1);
            }
            let (x, y) = (
                a.arrange(&g, &look, edge, now),
                b.arrange(&g, &look, edge, now),
            );
            assert_eq!(x, y);
            if let Some(shown) = x.grid {
                assert_eq!((shown.rows, shown.cols), (g.rows, g.cols));
                assert_eq!(shown.cells.len(), g.cells.len());
                assert!(shown.cursor.row < shown.rows);
            }
            assert!(x.next.is_none_or(|n| n > now));
            if roll(5) == 0 {
                a.interrupt(now);
                b.interrupt(now);
            }
            for y in 0..rows + 2 {
                let _ = (a.mouse_row(y), a.nearest_row(y));
            }
        }
        assert!(a.notes().len() <= 64);
    }
}

/// `OpenCode` in kitty, from a live run: it has the block's first row free
/// before the block begins, so its status line moves one row fewer than the
/// block has rows.
#[test]
fn a_status_line_whose_block_took_a_free_row_stays_where_it_was() {
    let mut lab = Lab::new(42, 120);
    lab.card_rows = 41;
    let draw = |typed: &[String], status: usize, spin: usize| {
        let mut s = vec![String::new(); 42];
        s[2] = "  ┃  chart first please".into();
        s[5] = "     ⚙ tiles_tiles_chart".into();
        s[7] = "     Here is the chart.".into();
        for (y, l) in typed.iter().enumerate() {
            s[9 + y].clone_from(l);
        }
        s[status] = "     ▣  Build · scripted".into();
        s[38] = "  ┃  Build · scripted loop".into();
        s[40] = format!("   {spin}  esc interrupt");
        s
    };
    let was = lab.step(&draw(&[], 11, 0));
    for k in 1..=20usize {
        let typed: Vec<String> = (1..=k)
            .map(|r| format!("     [tile:0be0bd {r:02}/41]"))
            .collect();
        // Seen live: 1 row typed, status at 11; 3 typed, status at 14.
        let s = lab.step(&draw(&typed, if k == 1 { 11 } else { 11 + k }, k));
        assert!(s.held, "{k} rows");
        for y in (0..42).filter(|y| *y != 40) {
            assert_eq!(s.text[y], was.text[y], "{k} rows typed, row {y}");
        }
        // And with the free row never made good.
        let mut lab = Lab::new(42, 120);
        lab.card_rows = 41;
        lab.step(&draw(&[], 11, 0));
        let s = lab.step(&draw(&typed, 10 + k, k));
        for y in (0..42).filter(|y| *y != 40) {
            assert_eq!(s.text[y], was.text[y], "{k} rows at once, row {y}");
        }
    }
}

/// The reply's lines that come under the card at once are in its reveal's
/// own frame: held, they neither show nor move anything.
#[test]
fn lines_that_follow_the_block_at_once_are_in_the_reveals_frame() {
    for (pinned, said) in [(true, 80), (true, 4), (false, 4), (false, 80)] {
        for status in [false, true] {
            let l = Layout {
                said,
                status,
                pinned,
                ..FULL
            };
            let mut lab = Lab::new(40, 60);
            lab.scene.settle = SETTLE;
            let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
            // The spinners turn in every frame.
            let mut tick = 0;
            let mut draw = |talk: &[String]| {
                tick += 1;
                screen(l, talk, tick)
            };
            let same = |a: &Shown, b: &Shown| {
                for (a, b) in a.text.iter().zip(&b.text) {
                    let word = |t: &str| t.split(' ').next().map(str::to_owned);
                    assert!(
                        a == b || (turns(a) && word(a) == word(b)),
                        "{a:?} was {b:?}"
                    );
                }
            };
            let mut was = lab.step(&draw(&talk));
            for r in 1..=N {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                let s = lab.step(&draw(&talk));
                assert!(s.held);
                same(&s, &was);
                was = s;
            }
            // Its last row is in; as seen live, lines follow 42, 79 and 129
            // ms after.
            let t0 = lab.now;
            let mut last;
            for (ms, add) in [(42, ""), (79, "  one."), (129, "  two.")] {
                talk.push(add.into());
                last = draw(&talk);
                let s = lab.at(t0 + ms * MS, &last);
                assert!(s.held && s.bands.is_empty(), "{ms}");
                same(&s, &was);
                assert!(s.next.is_some_and(|n| n > lab.now));
                was = s;
            }
            // A spinner's frames between do not put it off.
            for ms in [145, 160, 199] {
                was = lab.at(t0 + ms * MS, &draw(&talk));
                assert!(was.held);
            }
            let due = was.next.expect("a reveal");
            assert_eq!(due, t0 + 200 * MS);
            last = draw(&talk);
            let s = lab.at(due, &last);
            assert!(!s.held);
            assert_eq!((s.bands.len(), s.bands[0].3), (1, 1));
            let want: Vec<String> = last.iter().map(|l| agents(l)).collect();
            assert_eq!(s.text, want);
            // The loop wakes at each step, as the pipe's due time has it.
            for k in 1..8 {
                lab.at(due + STEP * k, &last);
            }
            let s = lab.at(due + 400 * MS, &last);
            assert_eq!((s.text, s.bands[0].3, s.next), (want, 9, None));
        }
    }
}

#[test]
fn a_long_reply_waits_no_longer_than_the_most() {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let all = typed(FULL, N);
    for s in &all {
        lab.step(s);
    }
    let t0 = lab.now;
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.extend((1..=N).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    for k in 1..=5 {
        talk.push(format!("  more {k}"));
        let s = lab.at(t0 + 40 * MS * k, &screen(FULL, &talk, 2));
        assert_eq!(s.held, k < 5, "{k}");
    }
    // Alone, it waits the first only.
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    for s in &all {
        lab.step(s);
    }
    let last = &all[all.len() - 1];
    let t0 = lab.now;
    assert!(lab.at(t0 + 129 * MS, last).held);
    let s = lab.at(t0 + 130 * MS, last);
    assert_eq!((s.held, s.bands[0].3), (false, 1));
}

/// The agent's turn ends while the reveal waits: its box takes another
/// shape. Either the card shows, or nothing over the box moves.
#[test]
fn a_box_that_changes_its_shape_in_the_wait_moves_nothing_over_it() {
    shape(60, N);
    for n in N..=60 {
        shape(4, n);
    }
}

fn shape(said: usize, n: u16) {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    lab.card_rows = n;
    let draw = |talk: &[String], foot: &[&str]| {
        let room = 40 - foot.len();
        let mut s = talk[talk.len().saturating_sub(room)..].to_vec();
        s.resize(room, String::new());
        s.extend(foot.iter().map(|f| (*f).to_owned()));
        s
    };
    let foot = ["", "  ┃", "  ┃", "  ┃", "  ┃  Build", "  ---", "  esc", ""];
    let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
    talk.extend(["", "  ┃", "  ┃  please", "  ┃", "", "  tool", "", "  Here."].map(String::from));
    let mut was = lab.step(&draw(&talk, &foot));
    let first = was.clone();
    for r in 1..=n {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{n:02}]"));
        was = lab.step(&draw(&talk, &foot));
    }
    assert!(was.held);
    assert_eq!(was.text, first.text, "{n}");
    talk.extend(["", "  one."].map(String::from));
    let s = lab.at(lab.now + 30 * MS, &draw(&talk, &foot));
    assert_eq!((s.held, &s.text), (true, &was.text));
    let ended = [
        "",
        "  ┃",
        "  ┃",
        "  ┃",
        "  ┃  Build",
        "  ---",
        "  a path",
        "  of two",
        "",
    ];
    let last = draw(&talk, &ended);
    let mut s = lab.at(lab.now + 20 * MS, &last);
    if s.held {
        // It waits on only if nothing over the box moved.
        assert_eq!(s.text[..40 - 9], was.text[..40 - 9], "{n}");
        s = lab.at(s.next.expect("a reveal"), &last);
    }
    assert!(!s.held, "{n}");
    assert_eq!((s.bands.len(), s.bands[0].3), (1, 1));
    assert_eq!(s.text, last.iter().map(|l| agents(l)).collect::<Vec<_>>());
}

#[test]
fn a_block_whose_card_is_not_known_yet_opens_its_rows_at_once_too() {
    let mut lab = Lab::new(40, 60);
    let all = typed(FULL, N);
    let (last, before) = all.split_last().expect("states");
    lab.late = true;
    for (i, s) in before.iter().enumerate() {
        assert_eq!(lab.step(s).held, i >= 3, "{i}");
    }
    // Whole: its rows, blank, and nothing is waited for.
    let s = lab.step(last);
    assert_eq!((s.held, s.bands.len(), s.next), (false, 0, None));
    assert_eq!(s.text, last.iter().map(|l| agents(l)).collect::<Vec<_>>());
    // The next words are live.
    let mut more = last.clone();
    more[39] = "spin on".into();
    assert_eq!(lab.step(&more).text[39], "spin on");
    // Its card comes: it enters.
    lab.late = false;
    let s = lab.step(&more);
    assert_eq!((s.bands.len(), s.bands[0].3), (1, 1));
}

#[test]
fn a_second_copy_does_not_take_an_entrance_over() {
    let l = Layout {
        rows: 80,
        said: 4,
        ..FULL
    };
    let mut lab = Lab::new(80, 60);
    for s in &typed(l, N) {
        lab.step(s);
    }
    let t0 = lab.now;
    let mut talk: Vec<String> = (1..=4).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    let block: Vec<String> = (1..=N)
        .map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]"))
        .collect();
    talk.extend(block.clone());
    talk.push("  Again.".into());
    talk.extend(block);
    let s = lab.at(t0 + 50 * MS, &screen(l, &talk, 9));
    let steps: Vec<u8> = s.bands.iter().map(|b| b.3).collect();
    assert_eq!(steps, [2, 9]);
}

/// When each of nine recorded replies (scripted model) pushed its card, in
/// ms after the block's last row, and by how many rows. The wait was chosen
/// on these nine, so this keeps it and does not prove it.
const RECORDED: [(&str, &[(u32, usize)]); 9] = [
    ("opencode kitty 1", &[(42, 2), (79, 2), (129, 1)]),
    ("opencode kitty", &[(63, 2), (96, 2)]),
    ("opencode 24 rows", &[(32, 2), (80, 2), (120, 1)]),
    ("opencode 42 rows", &[(72, 2), (108, 1)]),
    ("opencode foot", &[(50, 2), (100, 2), (138, 1)]),
    ("claude", &[(57, 2)]),
    ("claude full-screen", &[(121, 4), (150, 2)]),
    ("codex", &[(54, 1), (64, 1), (95, 1), (112, 1), (144, 2)]),
    ("pi", &[(71, 2), (116, 2)]),
];

#[test]
fn no_card_of_the_nine_recordings_moves_after_its_reveal() {
    for (name, pushes) in RECORDED {
        let mut lab = Lab::new(40, 60);
        lab.scene.settle = SETTLE;
        let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
        lab.step(&screen(FULL, &talk, 1));
        for r in 1..=N {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            lab.step(&screen(FULL, &talk, 1));
        }
        let t0 = lab.now;
        let mut due = t0 + SETTLE.0;
        for (ms, rows) in pushes {
            let at = t0 + MS * *ms;
            assert!(at < due, "{name}: revealed before {ms} ms");
            talk.extend((0..*rows).map(|r| format!("  reply {ms} {r}")));
            let s = lab.at(at, &screen(FULL, &talk, 1));
            assert!(s.held && s.bands.is_empty(), "{name} {ms}");
            due = s.next.expect("a reveal");
        }
        let last = screen(FULL, &talk, 1);
        let s = lab.at(due, &last);
        assert!(!s.held && due <= t0 + SETTLE.1, "{name}");
        let end = lab.at(due + 400 * MS, &last);
        assert_eq!(
            (s.bands[0].1, s.bands[0].2),
            (end.bands[0].1, end.bands[0].2)
        );
    }
}

/// Where the card stands in every frame from the reveal on, over a reply
/// shaped as `OpenCode`'s recorded dfa7cc: two lines of the reply and its
/// status come past the settle's most (200 ms), while the agent shows its
/// turn going on (when `marked`), which ends at 320 ms. Frames every 10 ms
/// for 1.5 s.
fn tops_after_a_late_reply_end(marked: bool) -> Vec<(u32, u16)> {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let busy = |lines: Vec<String>, on: bool| -> Vec<String> {
        lines
            .into_iter()
            .map(|l| {
                if marked && on && l.starts_with("spin") {
                    format!("{l}  esc interrupt")
                } else {
                    l
                }
            })
            .collect()
    };
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    lab.step(&busy(screen(FULL, &talk, 1), true));
    for r in 1..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&busy(screen(FULL, &talk, 1), true));
    }
    let t0 = lab.now;
    // Milliseconds after the last row, lines the agent adds then.
    let tail: [(u32, &[&str]); 3] = [
        (120, &["", "  The reply goes on, line 1 of it."]),
        (210, &["", "  The reply goes on, line 2 of it."]),
        (280, &["", "  Build 6.0s"]),
    ];
    let mut tops: Vec<(u32, u16)> = Vec::new();
    for ms in (10..=1500).step_by(10) {
        for (at, lines) in tail {
            if at == ms {
                talk.extend(lines.iter().map(ToString::to_string));
            }
        }
        let s = lab.at(t0 + MS * ms, &busy(screen(FULL, &talk, 1), ms < 320));
        if let Some(b) = s.bands.first()
            && tops.last().is_none_or(|t| t.1 != b.1)
        {
            tops.push((ms, b.1));
        }
    }
    tops
}

#[test]
fn a_reply_that_ends_past_the_settle_with_no_turn_shown_moves_the_card() {
    // A harness that shows nothing while its turn goes on gets the settle
    // alone, and a reply's end past it moves the card once.
    let tops = tops_after_a_late_reply_end(false);
    assert!(tops.len() > 1, "{tops:?}");
    assert!(tops[0].0 <= 210, "{tops:?}");
}

#[test]
fn a_card_shows_once_at_the_end_of_a_reply_while_the_turn_goes_on() {
    let tops = tops_after_a_late_reply_end(true);
    // One place, from the reveal on, which comes once the turn has ended.
    assert_eq!(tops.len(), 1, "{tops:?}");
    assert!((320..=460).contains(&tops[0].0), "{tops:?}");
}

#[test]
fn a_turn_that_goes_on_is_waited_for_a_second_at_most() {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let busy = |lines: Vec<String>| -> Vec<String> {
        lines
            .into_iter()
            .map(|l| {
                if l.starts_with("spin") {
                    format!("{l}  esc to interrupt")
                } else {
                    l
                }
            })
            .collect()
    };
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    lab.step(&busy(screen(FULL, &talk, 1)));
    for r in 1..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&busy(screen(FULL, &talk, 1)));
    }
    let t0 = lab.now;
    let s = lab.at(t0 + 990 * MS, &busy(screen(FULL, &talk, 1)));
    assert!(s.held && s.bands.is_empty());
    let s = lab.at(t0 + TURN, &busy(screen(FULL, &talk, 1)));
    assert!(!s.held && s.bands.len() == 1);
}

#[test]
fn while_the_turn_goes_on_a_key_shows_the_card_at_once() {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let busy = |lines: Vec<String>| -> Vec<String> {
        lines
            .into_iter()
            .map(|l| {
                if l.starts_with("spin") {
                    format!("{l}  escape interrupt")
                } else {
                    l
                }
            })
            .collect()
    };
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    lab.step(&busy(screen(FULL, &talk, 1)));
    for r in 1..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&busy(screen(FULL, &talk, 1)));
    }
    let t0 = lab.now;
    talk.push("  The reply goes on.".into());
    let s = lab.at(t0 + 300 * MS, &busy(screen(FULL, &talk, 1)));
    assert!(s.held && s.bands.is_empty());
    lab.scene.touched(t0 + 310 * MS);
    let s = lab.at(t0 + 310 * MS, &busy(screen(FULL, &talk, 1)));
    assert!(!s.held && s.bands.len() == 1);
    assert!(s.text.iter().any(|l| l.contains("The reply goes on.")));
}

/// Whole rows at a time, as Claude and Codex bring them, under a copy of the
/// same block still in view.
#[test]
fn the_same_block_typed_again_by_whole_rows_is_held_once() {
    let l = Layout {
        rows: 80,
        said: 4,
        ..FULL
    };
    let mut lab = Lab::new(80, 60);
    let block: Vec<String> = (1..=N)
        .map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]"))
        .collect();
    let talk = [&["  hi".to_owned()], &block[..], &["  Again.".to_owned()]].concat();
    lab.step(&screen(l, &talk[..1], 1));
    lab.step(&screen(l, &talk, 1));
    lab.now += Duration::from_secs(1);
    let was = lab.step(&screen(l, &talk, 1));
    for k in 1..block.len() {
        let s = lab.step(&screen(l, &[&talk[..], &block[..k]].concat(), 1));
        assert!(s.held, "{k}");
        assert_eq!((&s.text, &s.bands), (&was.text, &was.bands), "{k}");
    }
    let both = [&talk[..], &block[..]].concat();
    let s = lab.step(&screen(l, &both, 1));
    assert_eq!((s.held, s.bands.len(), s.next), (false, 2, None));
    // Both were whole: one cut by the box now was scrolled, not typed.
    for k in (1..block.len()).rev() {
        let s = lab.step(&screen(l, &[&talk[..], &block[..k]].concat(), 1));
        assert!(!s.held && s.bands.len() == 2, "{k}");
    }
}

/// The card at its block's first row: every frame from it on is the one
/// with the last row, but for what turns.
#[test]
fn an_early_card_is_where_it_will_end_from_its_first_row_on() {
    for said in [4, 12, 80] {
        let l = Layout { said, ..OPENCODE };
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::Always);
        lab.cursor = (INPUT, true);
        lab.scene.settle = SETTLE;
        let all = typed(l, N);
        let end: Vec<String> = all[all.len() - 1].iter().map(|l| agents(l)).collect();
        let mut t0 = None;
        for (i, s) in all.iter().enumerate() {
            let shown = lab.step(s);
            // The fence and half of the first row are held; the first whole
            // row is the card's first frame.
            if i < 7 {
                assert_eq!((shown.held, shown.bands.len()), (i >= 3, 0), "{said} {i}");
                continue;
            }
            let t0 = *t0.get_or_insert(lab.now);
            assert!(!shown.held, "{said} {i}");
            for (y, (a, b)) in shown.text.iter().zip(&end).enumerate() {
                assert!(
                    a == b || (turns(a) && turns(b)),
                    "{said} {i} row {y}: {a:?} {b:?}"
                );
            }
            // One card, whole, its entrance by the clock from that frame on.
            let step = (1 + (lab.now - t0).as_millis() / STEP.as_millis()).min(9) as u8;
            assert_eq!(shown.bands.len(), 1, "{said} {i}");
            let first = all[all.len() - 1].iter().position(|l| l.contains("[tile"));
            assert_eq!(usize::from(shown.bands[0].1), first.expect("a row"));
            assert_eq!(
                (shown.bands[0].2, shown.bands[0].3),
                (N, step),
                "{said} {i}"
            );
            let due = (step < 9).then(|| t0 + STEP * u32::from(step));
            assert!(
                shown.next == due
                    || (due.is_none() && shown.next > Some(lab.now))
                    || i + 1 == all.len()
            );
        }
        assert!(lab.scene.notes().is_empty());
    }
}

/// `OpenCode` with a notice on its screen, from a live run in foot: the
/// layout told at the first row was wrong, and the second row said so. The
/// room under the block would move the notice at the right of the line under
/// it, so from its second row the card grows with its typed rows alone, over
/// the agent's own view; where the notice comes over a row of the block that
/// row is the agent's, and the card is drawn round it. Never the plan's
/// layout, and never a row of the block blank past its first.
#[test]
fn a_plan_the_next_row_does_not_bear_out_is_never_shown() {
    let mut lab = Lab::new(43, 120);
    lab.card_rows = N;
    lab.alternate = true;
    lab.scene.early(When::Always);
    lab.cursor = (37, true);
    let draw = |k: usize| {
        let mut s = vec![String::new(); 43];
        s[2] = "  ┃  chart first please".into();
        s[7] = "     Here is the chart.".into();
        for r in 1..=k {
            s[8 + r] = format!("     [tile:fa1673 {r:02}/{N}]");
        }
        // The block's first row was free: the line under it has not moved.
        s[if k < 2 { 11 } else { 10 + k }] = "     ▣  Build · scripted".into();
        s[12] = format!("{:65}abled", s[12]);
        s[36..39].fill("  ┃".into());
        s[39] = "  ┃  Build · scripted loop".into();
        s[40] = "  ╹▀▀▀▀▀".into();
        s[41] = format!("   {k}  esc interrupt");
        s
    };
    let was = lab.step(&draw(0));
    let mut step = 0;
    for k in 1..22 {
        let s = lab.step(&draw(k));
        if k == 1 {
            assert!(s.held && s.bands.is_empty());
            assert_eq!(s.text[2..10], was.text[2..10]);
            continue;
        }
        // The agent's own view, the notice where the agent has it.
        assert!(!s.held && s.text[12].ends_with("abled"), "{k}");
        let want: Vec<String> = draw(k)
            .iter()
            .map(|l| agents(&l.replace("abled", "")))
            .collect();
        for y in (0..43).filter(|y| *y != 12) {
            assert_eq!(s.text[y], want[y], "{k} row {y}");
        }
        // The card on every typed row of the block but the one the notice
        // stands over, from the block's first; one entrance.
        let over = u16::from(k >= 4);
        let rows: u16 = s.bands.iter().map(|b| b.2).sum();
        assert_eq!((s.bands[0].1, rows), (9, k as u16 - over), "{k}");
        assert!(s.bands.iter().all(|b| b.3 >= step.max(1)), "{k}");
        step = s.bands[0].3;
    }
    assert_eq!(lab.scene.notes(), ["early: region"]);
    // Its last row: the card, round the notice over it.
    let s = lab.step(&draw(22));
    let rows: u16 = s.bands.iter().map(|b| b.2).sum();
    assert_eq!(rows, N - 1, "{:?}", s.bands);
    assert!(s.bands.iter().all(|b| b.3 >= step), "{:?}", s.bands);
}

#[test]
fn an_early_card_off_is_hold_and_reveal() {
    for on in [false, true] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(if on { When::Always } else { When::Never });
        lab.cursor = (INPUT, true);
        half(&mut lab, OPENCODE, 5 + 30);
        let all = typed(OPENCODE, N);
        let s = lab.step(&all[35]);
        assert_eq!((s.held, s.bands.len()), (!on, usize::from(on)));
    }
    // Refused at its first row: held to its end, and said once.
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::Always);
    lab.cursor = (INPUT, true);
    lab.edge = 50;
    let all = typed(OPENCODE, N);
    for (i, s) in all.iter().enumerate() {
        let shown = lab.step(s);
        assert_eq!(shown.held, (3..all.len() - 1).contains(&i), "{i}");
    }
    assert_eq!(lab.scene.notes(), ["early: panel"]);
}

/// A card once shown is never taken away: whatever the agent's screen does
/// to the layout it was shown in, it moves or is cut, and text shows.
#[test]
fn a_card_once_shown_early_never_vanishes() {
    let whole = |s: &Shown, at: &str| {
        assert!(
            !s.held && s.bands.len() == 1,
            "{at}: {:?} {:#?}",
            s.bands,
            s.text
        );
        assert!(!s.text.iter().any(|t| t.contains("[t")), "{at}");
    };
    for said in [2, 4, 12, 80] {
        let l = Layout { said, ..OPENCODE };
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        lab.scene.expect(0x00a1_b2c3);
        lab.cursor = (INPUT, true);
        let base: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        let rows = |n: u16| (1..=n).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        let with = |n: u16, more: &[&str]| {
            let mut t = base.clone();
            t.extend(rows(n));
            t.extend(more.iter().map(|m| (*m).to_owned()));
            t
        };
        // Nothing typed is drawn for seconds, then most of it at once; the
        // reply's text stands under a block whose last rows are not in yet.
        lab.step(&screen(l, &base, 1));
        for tick in 2..30 {
            assert!(lab.step(&screen(l, &base, tick)).bands.is_empty());
        }
        let s = lab.step(&screen(l, &with(18, &[]), 30));
        whole(&s, "shown");
        assert_eq!(s.bands[0].3, 1, "it enters");
        let t0 = lab.now;
        for (n, more) in [
            (18, &["", "  Here is the chart."][..]),
            (20, &["", "  Here is the chart."]),
            (20, &["", "  Here is the chart.", "", "  And more."]),
            (21, &["", "  Here is the chart.", "", "  And more."]),
        ] {
            let s = lab.step(&screen(l, &with(n, more), 31));
            whole(&s, &format!("said {said}, {n} rows"));
            assert!(
                s.text.iter().any(|t| t == "  Here is the chart."),
                "{:#?}",
                s.text
            );
            assert!(s.text.iter().any(|t| t.contains("+ box")));
            // The entrance goes on by its clock.
            let step = (1 + (lab.now - t0).as_millis() / STEP.as_millis()).min(9) as u8;
            assert_eq!(s.bands[0].3, step);
        }
        let last = screen(
            l,
            &with(N, &["", "  Here is the chart.", "", "  And more."]),
            32,
        );
        let s = lab.step(&last);
        whole(&s, "whole");
        let want: Vec<String> = last.iter().map(|l| agents(l)).collect();
        assert_eq!(s.text, want, "the agent's own screen");
        // It never leaves: no note of a card taken back.
        assert!(!lab.scene.notes().iter().any(|n| n.contains("taken back")));
    }
}

/// The reply's first lines come in the update of the block's last row, as
/// seen live, and more after it: the card stands where it was shown until
/// they have settled, and then moves once.
#[test]
fn an_early_card_moves_once_for_the_lines_that_follow_its_block() {
    for said in [4, 30, 80] {
        for first in [0, 1, 2] {
            let l = Layout { said, ..OPENCODE };
            let mut lab = Lab::new(40, 60);
            lab.scene.early(When::ByDefault);
            lab.scene.settle = SETTLE;
            lab.cursor = (INPUT, true);
            let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
            lab.step(&screen(l, &talk, 1));
            let mut was = None;
            for r in 1..N {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                was = Some(lab.step(&screen(l, &talk, 1)));
            }
            let was = was.expect("a frame");
            assert_eq!(was.bands.len(), 1);
            talk.push(format!("  [tile:a1b2c3 {N:02}/{N:02}]"));
            talk.extend((0..first).flat_map(|i| [String::new(), format!("  first {i}.")]));
            lab.now += 45 * MS;
            let t0 = lab.now;
            let mut moves = 0;
            let mut last = was.clone();
            let mut more = [(37, "  one."), (80, "  two."), (129, "  three.")]
                .into_iter()
                .peekable();
            for ms in (0..=420u32).step_by(8) {
                while let Some((_, add)) = more.next_if(|(at, _)| *at <= ms) {
                    talk.extend([String::new(), add.to_owned()]);
                }
                let s = lab.at(t0 + MS * ms, &screen(l, &talk, 2 + ms as usize));
                assert_eq!((s.held, s.bands.len()), (false, 1), "{ms}");
                if ms == 0 {
                    assert_eq!(
                        (s.bands[0].1, s.bands[0].2),
                        (was.bands[0].1, was.bands[0].2),
                        "said {said}: where it was shown"
                    );
                }
                // No longer than the most: then the agent's own screen.
                if MS * ms >= SETTLE.1 {
                    let own = screen(l, &talk, 2 + ms as usize);
                    let own: Vec<String> = own.iter().map(|l| agents(l)).collect();
                    assert_eq!(s.text, own, "said {said} first {first} {ms}");
                }
                let place = |s: &Shown| (s.bands[0].1, s.bands[0].2);
                moves += usize::from(place(&s) != place(&last));
                last = s;
            }
            assert!(moves <= 1, "said {said} first {first}: moved {moves} times");
        }
    }
}

/// A loose layout is the one it will end in, as far as the rows tell.
#[test]
fn a_card_whose_plan_fails_stands_where_its_rows_will() {
    for said in [4, 80] {
        let l = Layout { said, ..OPENCODE };
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        lab.cursor = (INPUT, true);
        let all = typed(l, N);
        for s in &all[..20] {
            lab.step(s);
        }
        // Not told any more, for a reason of the planner's own.
        lab.edge = 59;
        let end: Vec<String> = all[all.len() - 1].iter().map(|l| agents(l)).collect();
        let at = all[all.len() - 1].iter().position(|l| l.contains("[tile"));
        for (i, s) in all[20..].iter().enumerate() {
            let s = lab.step(s);
            assert_eq!(s.bands.len(), 1, "{said} {i}");
            assert_eq!(
                (usize::from(s.bands[0].1), s.bands[0].2),
                (at.expect("a row"), N)
            );
            for (a, b) in s.text.iter().zip(&end) {
                assert!(
                    a == b || (turns(a) && turns(b)),
                    "{said} {i}: {a:?} for {b:?}"
                );
            }
        }
    }
}

/// The person wheels up while the card is shown early: it is drawn cut where
/// its rows stand, and whole again at the end.
#[test]
fn an_early_card_wheeled_up_is_cut_and_not_gone() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    lab.step(&screen(OPENCODE, &talk, 1));
    for r in 1..=15 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&screen(OPENCODE, &talk, 2));
    }
    for up in [2, 4, 6, 8, 6, 4, 2] {
        let s = lab.step(&screen(OPENCODE, &talk[..talk.len() - up], 3));
        assert_eq!(s.bands.len(), 1, "{up} up");
        assert!(!s.held);
        assert!(
            s.bands[0].2 >= 15 - u16::try_from(up).expect("few"),
            "{up} up: {:?}",
            s.bands
        );
    }
    for r in 16..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        let s = lab.step(&screen(OPENCODE, &talk, 4));
        assert_eq!((s.held, s.bands.len()), (false, 1), "{r}");
    }
}

#[test]
fn an_early_card_whose_plan_fails_stays_and_the_box_under_it_is_live() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::Always);
    lab.cursor = (INPUT, true);
    let (all, was) = half(&mut lab, OPENCODE, 5 + 30);
    lab.edge = 50;
    for (i, s) in all[35..all.len() - 1].iter().enumerate() {
        // What the person types in the box shows, and the cursor with it.
        let mut s = s.clone();
        s[usize::from(INPUT)] = format!("  ┃ + box {i}");
        let shown = lab.step(&s);
        assert!(!shown.held);
        assert_eq!((shown.bands.len(), shown.bands[0].2), (1, N), "{i}");
        assert_eq!(shown.text[..35], was.text[..35], "{i}");
        assert_eq!(shown.text[35..], s[35..], "{i}");
        assert_eq!(shown.cursor, Some(INPUT));
    }
    assert_eq!(lab.scene.notes(), ["early: panel"]);
    let s = lab.step(&all[all.len() - 1]);
    assert_eq!((s.bands.len(), s.bands[0].3, s.next), (1, 9, None));
}

#[test]
fn an_early_plan_that_fails_for_a_frame_goes_on() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::Always);
    lab.cursor = (INPUT, true);
    let (all, was) = half(&mut lab, OPENCODE, 5 + 30);
    lab.edge = 50;
    assert_eq!(lab.step(&all[35]).text[..35], was.text[..35]);
    lab.edge = 60;
    let s = lab.step(&all[36]);
    assert_eq!((&s.text[..35], s.bands.len()), (&was.text[..35], 1));
    lab.edge = 50;
    assert_eq!(lab.step(&all[37]).bands.len(), 1);
}

#[test]
fn an_early_card_is_cut_when_its_rows_stop_at_once_when_the_person_stops_them() {
    for esc in [false, true] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::Always);
        lab.cursor = (INPUT, true);
        let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
        assert_eq!(s.bands[0].2, N);
        let t = lab.now;
        if !esc {
            // For a while, then cut too: it would stand over the
            // conversation for good. It is never gone.
            let s = lab.at(t + MOST - MS, &all[34]);
            assert_eq!((s.held, s.bands[0].2, s.bands[0].3), (false, N, 9));
            assert_eq!(s.next, Some(t + MOST));
            let s = lab.at(t + MOST, &all[34]);
            assert_eq!((s.held, s.bands[0].2, s.bands[0].3), (false, 10, 9));
            assert_eq!((s.next, lab.scene.notes()), (None, vec!["early: stalled"]));
            continue;
        }
        lab.scene.interrupt(t);
        assert_eq!(lab.at(t + INTERRUPTED - MS, &all[34]).bands[0].2, N);
        let s = lab.at(t + INTERRUPTED, &all[34]);
        assert_eq!((s.held, s.bands[0].2, s.bands[0].3), (false, 10, 9));
        assert_eq!((s.next, lab.scene.notes()), (None, vec!["early: stopped"]));
    }
}

#[test]
fn a_resize_under_an_early_card_plans_anew_without_a_second_entrance() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::Always);
    lab.cursor = (INPUT, true);
    let (_, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!(s.bands[0].3, 9);
    lab.scene.resized();
    lab.rows = 36;
    lab.cursor.0 = INPUT - 4;
    let l = Layout {
        rows: 36,
        ..OPENCODE
    };
    let s = lab.step(&typed(l, N)[35]);
    assert_eq!(
        (s.held, s.bands.len(), s.bands[0].2, s.bands[0].3),
        (false, 1, N, 9)
    );
}

#[test]
fn the_cursor_and_the_mouse_go_through_an_early_layout() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::Always);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!(
        s.text[usize::from(s.cursor.expect("a cursor"))],
        "  ┃ + box"
    );
    let mut made = 0;
    for y in 0..40u16 {
        match lab.scene.mouse_row(y) {
            Some(to) => assert_eq!(s.text[usize::from(y)], agents(&all[34][usize::from(to)])),
            None => made += 1,
        }
    }
    assert_eq!(made, 12);
}

/// Codex, from a live run: its prompt's row stays over the card, which is
/// taller than its view. Its plan is refused, and from the block's second
/// row the card stands in the block's own rows, under the prompt: it enters
/// once, there, and is whole at its last row.
#[test]
fn a_card_clipped_under_a_pinned_row_stands_in_its_own_rows() {
    let n = 41;
    let mut lab = Lab::new(42, 60);
    lab.card_rows = n;
    lab.scene.early(When::Always);
    let mut talk: Vec<String> = (1..=60).map(|i| format!("  line {i}")).collect();
    talk[55] = "› chart please".into();
    let draw = |talk: &[String]| {
        let mut s = vec!["› chart please".to_owned()];
        s.extend_from_slice(&talk[talk.len() - 35..]);
        s.extend(["", "", "› Ask", "", "  scripted", "  more"].map(String::from));
        let mut live = grid(42, 60, &s);
        // The box is in a colour of its own.
        for c in &mut live.cells[37 * 60..40 * 60] {
            c.style.bg = Colour::Idx(8);
        }
        (live.cursor.row, live.cursor.shown) = (38, true);
        live
    };
    lab.show(&draw(&talk));
    let mut step = 0;
    for r in 1..n {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{n}]"));
        let s = lab.show_on(&draw(&talk));
        if r == 1 {
            assert_eq!((s.held, s.bands.len()), (true, 0));
            continue;
        }
        assert_eq!((s.held, s.bands.len()), (false, 1), "{r}");
        // Never over the prompt, and one entrance from its first frame.
        assert_eq!(s.text[0], "› chart please", "{r}");
        assert!(s.bands[0].1 >= 1, "{r} {:?}", s.bands);
        assert!(s.bands[0].3 >= step.max(1), "{r} {:?}", s.bands);
        step = s.bands[0].3;
    }
    let notes = lab.scene.notes();
    assert!(
        notes.len() == 1 && notes[0].starts_with("early: "),
        "{notes:?}"
    );
    talk.push(format!("  [tile:a1b2c3 {n}/{n}]"));
    let s = lab.show_on(&draw(&talk));
    assert_eq!(s.bands[0].1, 1);
    assert!(s.bands[0].3 >= step, "{:?}", s.bands);
}

/// The colour Codex paints its input box in.
const CODEX_BOX: Colour = Colour::Rgb(44, 48, 51);

/// Codex's screen as a recorded session has it with `k` rows of a 20-row
/// block typed, on a `page` of that colour: its prompt on the first row, the
/// conversation, one blank row, and its input box over two status lines. The
/// box is its `›` line on row 36 with `pad` empty rows over it (one, as
/// recorded) and one under it, all in the colour `tone`.
fn codex_typing(k: u16, page: Colour, tone: Colour, pad: usize) -> Grid {
    let mut talk: Vec<String> = (1..=40).map(|i| format!("  Line {i} of forty.")).collect();
    talk.extend(["", "› chart signups", "", "• Here is the chart.", ""].map(String::from));
    talk.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/20]")));
    let mut s = vec!["› say forty lines".to_owned()];
    s.extend_from_slice(&talk[talk.len() - (34 - pad)..]);
    s.resize(36, String::new());
    s.extend(["› Ask Codex to do anything", ""].map(String::from));
    s.extend(["  scripted default", "  esc to interrupt"].map(String::from));
    let mut live = grid(40, 60, &s);
    for (y, row) in live.cells.chunks_mut(60).enumerate() {
        let bg = if (36 - pad..38).contains(&y) {
            tone
        } else {
            page
        };
        for c in row {
            c.style.bg = bg;
        }
    }
    live.alternate = true;
    (live.cursor.row, live.cursor.shown) = (36, true);
    live
}

/// A 20-row block typed row by row to its row `last`, on the screens `draw`
/// gives for its rows typed: each frame from the card's first, and the grid
/// the agent had under it.
fn typed_in_place(last: u16, draw: impl Fn(u16) -> Grid) -> Vec<(u16, Frame, Grid)> {
    let mut scene = Scene::default();
    scene.entrance(Some(FRAMES), 8);
    scene.settle = Default::default();
    scene.early(When::ByDefault);
    let mut out = Vec::new();
    for k in 0..=last {
        let live = draw(k);
        let now = 45 * MS * u32::from(k);
        let f = frame::compose(&live, &mut scene, 60, &mut |id| card(id, 20), now);
        if k < 2 {
            // The first row alone still waits.
            assert_eq!((f.held, f.bands.len()), (k == 1, 0), "{k}");
            continue;
        }
        let notes = scene.notes();
        assert_eq!((f.held, f.bands.len()), (false, 1), "{k} {notes:?}");
        out.push((k, f, live));
    }
    out
}

/// A card in its block's own place over Codex's input box, from a recorded
/// session: the box's first row is empty, in the box's colour, and is the
/// box's, not room for the card's rows to come. The one blank row of the
/// conversation's under its typed rows is no room either, as one row of a
/// stretch stays: the card stops at the agent's last typed row on every
/// frame while the block is typed (ADR-137), and the blank row and the box
/// stay as the agent has them. So it does over a box with two such rows
/// over its line.
#[test]
fn a_card_in_its_own_place_leaves_the_empty_rows_of_codexs_box() {
    for (page, pad) in [
        (Colour::Default, 1),
        (Colour::Rgb(12, 12, 12), 1),
        (Colour::Default, 2),
    ] {
        let foot = 35 - pad;
        for (k, f, live) in
            typed_in_place(20, |k| codex_typing(k, page, CODEX_BOX, usize::from(pad)))
        {
            let (top, rows) = (f.bands[0].row, f.bands[0].rows);
            // Its typed rows alone, never the blank row under them nor the
            // box's.
            assert_eq!((top + rows, rows), (foot, k), "{page:?} {pad} {k}");
            for y in foot..40 {
                assert_eq!(f.row(y), live.row(y), "{page:?} {pad} {k}: row {y}");
            }
            let toned = |y: u16| f.row(y).iter().all(|c| c.style.bg == CODEX_BOX);
            assert!((foot + 1..38).all(toned), "{page:?} {pad} {k}");
        }
    }
}

/// A blank row in the page's own colour under such a block is no box's: the
/// rows to come take the longest stretch of them but one, and that one
/// stays. Of two blank rows over a line of the agent's, as Codex's box would
/// be in no colour of its own, the first shows the card's next row to come
/// and the second stays blank; so on a page in a colour that is not the
/// terminal's.
#[test]
fn a_card_in_its_own_place_takes_the_pages_blank_rows_but_one() {
    for page in [Colour::Default, Colour::Rgb(12, 12, 12)] {
        for (k, f, live) in typed_in_place(20, |k| codex_typing(k, page, page, 1)) {
            let (top, rows) = (f.bands[0].row, f.bands[0].rows);
            let more = u16::from(k < 20);
            assert_eq!((top + rows, rows), (34 + more, k + more), "{page:?} {k}");
            for y in 34 + more..40 {
                assert_eq!(f.row(y), live.row(y), "{page:?} {k}: row {y}");
            }
        }
    }
}

/// Such a box that follows the text on the main screen, blank rows under its
/// status lines, fewer than the card's rows to come: those take them, which
/// puts the box at the foot, and the card stops there. The page's blank row
/// over the box and the box's own empty rows are never given up: the box
/// stands whole under the card, the blank row over it, as the agent has
/// them.
#[test]
fn a_card_in_its_own_place_keeps_the_empty_rows_of_a_box_it_puts_lower() {
    let draw = |k: u16| {
        let mut s: Vec<String> = (1..=20).map(|i| format!("  Line {i} of twenty.")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/20]")));
        s.extend(["", "", "› Ask Codex to do anything", ""].map(String::from));
        s.extend(["  scripted default", "  esc to interrupt"].map(String::from));
        let mut live = grid(40, 60, &s);
        let at = 21 + usize::from(k);
        for c in &mut live.cells[at * 60..(at + 3) * 60] {
            c.style.bg = CODEX_BOX;
        }
        (live.cursor.row, live.cursor.shown) = (at as u16 + 1, true);
        live
    };
    // While three or more rows under the box are blank: fewer at the foot
    // are no room.
    for (k, f, live) in typed_in_place(11, draw) {
        // The rows of room at the foot: all but 6 of its rows to come, on
        // every frame.
        assert_eq!((f.bands[0].row, f.bands[0].rows), (20, 14), "{k}");
        let (ours, theirs) = (34, 20 + k);
        for n in 0..6 {
            assert_eq!(
                f.row(ours + n),
                live.row(theirs + n),
                "{k}: row {n} under the card"
            );
        }
    }
}

/// The whole block, and the reply under it, in one frame: none of the
/// conversation is where it was, yet the card is the one that is expected.
#[test]
fn an_expected_card_that_comes_whole_at_once_enters() {
    for (said, when) in [
        (0, When::Never),
        (0, When::ByDefault),
        (2, When::ByDefault),
        (80, When::Never),
    ] {
        let mut lab = Lab::new(30, 60);
        lab.scene.early(when);
        let l = Layout {
            rows: 30,
            said,
            ..OPENCODE
        };
        lab.cursor = (INPUT - 10, true);
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        talk.push("  ┃  please".into());
        lab.step(&screen(l, &talk, 1));
        lab.scene.expect(0x00a1_b2c3);
        for tick in 2..20 {
            lab.step(&screen(l, &talk, tick));
        }
        let mut now: Vec<String> = (1..=N)
            .map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]"))
            .collect();
        now.extend(["", "  Here it is.", "", "  And more."].map(String::from));
        let talk: Vec<String> = talk.iter().cloned().chain(now).collect();
        let s = lab.step(&screen(l, &talk, 20));
        assert_eq!((s.held, s.bands.len()), (false, 1), "{said} {when:?}");
        assert_eq!(s.bands[0].3, 1, "{said} {when:?}: it enters");
        // The loop wakes at each step, as the pipe's due time has it.
        let t0 = lab.now;
        for k in 1..8 {
            lab.at(t0 + STEP * k, &screen(l, &talk, 21));
        }
        let s = lab.at(t0 + ENTRANCE, &screen(l, &talk, 21));
        assert_eq!((s.bands[0].3, s.next), (9, None));
    }
}

/// The person wheels the agent's own view up while the block is typed: the
/// block is cut by the box, which typing never does. The hold goes on, shown
/// as the agent has its view, the block's rows blank, back at the end too;
/// the card comes whole with the block's last row, entering.
#[test]
fn a_conversation_scrolled_while_a_block_is_typed_is_shown() {
    let mut lab = Lab::new(40, 60);
    let (all, held) = half(&mut lab, FULL, 5 + 45);
    assert!(held.held);
    // 6 rows up: the last 6 of the conversation's are under the box's edge.
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    talk.extend((1..=15).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    let up = screen(FULL, &talk[..talk.len() - 6], 60);
    let t = lab.now + 45 * MS;
    // A frame caught half drawn is not a scroll.
    let s = lab.at(t, &up);
    assert!(s.held);
    assert_eq!(s.next, Some(t + SCROLLED));
    assert!(lab.at(t + SCROLLED - MS, &all[49]).held);
    let t = lab.now + 45 * MS;
    lab.at(t, &up);
    let s = lab.at(t + SCROLLED, &up);
    assert_eq!((s.held, s.bands.len()), (true, 0));
    assert_eq!(s.text, up.iter().map(|l| agents(l)).collect::<Vec<_>>());
    assert_eq!(lab.scene.notes(), ["hold: scrolled"]);
    // Back at the end: as the agent has it, the block's rows blank.
    let s = lab.step(&all[50]);
    assert_eq!((s.held, s.bands.len()), (true, 0));
    assert_eq!(
        s.text,
        all[50].iter().map(|l| agents(l)).collect::<Vec<_>>()
    );
    // Its last row: the card whole, entering.
    let s = lab.step(&all[all.len() - 1]);
    assert_eq!((s.held, s.bands.len(), s.bands[0].3), (false, 1, 1));
}

/// The scene of `a_conversation_scrolled_while_a_block_is_typed_is_shown`
/// with the person's wheel told at `wheel` from the frame where the block's
/// rows go: that frame, and the agent's 6 rows up.
fn wheeled_at(wheel: i64) -> (Lab, Shown, Vec<String>) {
    let mut lab = Lab::new(40, 60);
    let (_, held) = half(&mut lab, FULL, 5 + 45);
    assert!(held.held);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    talk.extend((1..=15).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    let up = screen(FULL, &talk[..talk.len() - 6], 60);
    let t = lab.now + 45 * MS;
    let at = |ms: i64| {
        let d = Duration::from_millis(ms.unsigned_abs());
        if ms < 0 { t - d } else { t + d }
    };
    if wheel <= 0 {
        lab.scene.wheel(at(wheel));
        let s = lab.at(t, &up);
        return (lab, s, up);
    }
    lab.at(t, &up);
    lab.scene.wheel(at(wheel));
    let s = lab.at(at(wheel + 5), &up);
    (lab, s, up)
}

/// The person's wheel went to the agent, which moves its own view: its
/// block's rows that go soon after are that wheel's, and the agent's view
/// shows at once, the block's rows blank, with no `SCROLLED` wait.
#[test]
fn a_wheel_the_agent_hears_shows_its_moved_view_at_once() {
    for ms in [0, 150, 499] {
        let (mut lab, s, up) = wheeled_at(-ms);
        assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
        assert_eq!(
            s.text,
            up.iter().map(|l| agents(l)).collect::<Vec<_>>(),
            "{ms}"
        );
        assert_eq!(lab.scene.notes(), ["hold: scrolled"], "{ms}");
    }
}

/// The person's wheel takes the agent's view up from a held block to where
/// only the fence that opens it shows: a hold begun there is the wheel's,
/// and shows the agent's view as it has it, not that view a row lower under
/// the snapshot's top row.
#[test]
fn a_wheel_up_to_a_blocks_fence_shows_the_agents_view() {
    let mut lab = Lab::new(40, 60);
    lab.cursor = (INPUT, true);
    let (_, held) = half(&mut lab, OPENCODE, 5 + 3 * 12);
    assert!(held.held);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    let t = lab.now + 45 * MS;
    lab.scene.wheel(t);
    let up = screen(OPENCODE, &talk, 60);
    let s = lab.at(t, &up);
    assert!(s.held);
    let own: Vec<String> = up.iter().map(|l| l.trim_end().to_owned()).collect();
    assert_eq!(s.text, own);
    assert_eq!(lab.scene.notes(), ["hold: scrolled"]);
}

/// The person's wheel goes to the agent at the end of its conversation,
/// where it moves nothing, and the agent's next block begins there at once:
/// the conversation is the snapshot's, so the hold is no wheel's. It holds
/// the conversation still, as with no wheel, and is never taken as wheeled.
#[test]
fn a_wheel_that_moves_nothing_leaves_a_block_begun_after_it_held() {
    let all = typed(OPENCODE, N);
    let opencode = || {
        let mut lab = Lab::new(40, 60);
        lab.cursor = (INPUT, true);
        lab
    };
    let mut first = opencode();
    let begins = all.iter().position(|s| first.step(s).held).expect("a hold");
    let (mut lab, mut quiet) = (opencode(), opencode());
    for s in &all[..begins] {
        lab.step(s);
        quiet.step(s);
    }
    lab.scene.wheel(lab.now + 45 * MS);
    for (i, s) in all[begins..begins + 12].iter().enumerate() {
        let (shown, without) = (lab.step(s), quiet.step(s));
        assert!(shown.held, "state {i}");
        assert_eq!(shown.text, without.text, "state {i}");
        assert_ne!(shown.text, shown.live, "state {i}");
        assert!(lab.scene.notes().is_empty(), "state {i}");
        assert!(
            !lab.scene.still.as_ref().expect("a hold").wheeled,
            "state {i}"
        );
        assert!(lab.scene.wheeled.is_none(), "state {i}");
    }
}

/// [`a_wheel_up_to_a_blocks_fence_shows_the_agents_view`]'s frame at `t`,
/// with the person's wheel told at `wheel` from it, if any, and the frame
/// again [`SCROLLED`] later.
fn up_to_a_fence(wheel: Option<i64>) -> (Lab, [Shown; 2]) {
    let mut lab = Lab::new(40, 60);
    lab.cursor = (INPUT, true);
    let (_, held) = half(&mut lab, OPENCODE, 5 + 3 * 12);
    assert!(held.held);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    let t = lab.now + 45 * MS;
    if let Some(ms) = wheel {
        let d = Duration::from_millis(ms.unsigned_abs());
        lab.scene.wheel(if ms < 0 { t - d } else { t + d });
    }
    let up = screen(OPENCODE, &talk, 60);
    let first = lab.at(t, &up);
    let then = lab.at(t + SCROLLED, &screen(OPENCODE, &talk, 61));
    (lab, [first, then])
}

/// A held block's rows that go as the view switches to the next block's
/// fence are the person's wheel's only within `FOLLOWS` after it: the new
/// hold takes the old one's peak then, and else, with the wheel longer
/// before or told for after that frame, the hold is as with no wheel.
#[test]
fn a_hold_takes_the_last_ones_peak_only_within_follows_after_a_wheel() {
    let late = i64::try_from(FOLLOWS.as_millis()).unwrap_or(i64::MAX) + 1;
    let (mut lab, none) = up_to_a_fence(None);
    let quiet = lab.scene.notes();
    assert!(!quiet.contains(&"hold: scrolled"), "{quiet:?}");
    let edge = i64::try_from(FOLLOWS.as_millis()).unwrap_or(i64::MAX);
    for ms in [0, -edge] {
        let (mut lab, [s, _]) = up_to_a_fence(Some(ms));
        assert!(s.held, "{ms}");
        assert_ne!(s.text, none[0].text, "{ms}");
        assert_eq!(lab.scene.notes(), ["hold: scrolled"], "{ms}");
    }
    for ms in [-late, 20] {
        let (mut lab, shown) = up_to_a_fence(Some(ms));
        for (s, n) in shown.iter().zip(&none) {
            assert_eq!((s.held, &s.text), (n.held, &n.text), "{ms}");
        }
        assert_eq!(lab.scene.notes(), quiet, "{ms}");
    }
}

/// A lab on `OpenCode`'s screen, settled on 80 lines of conversation, and
/// the conversation of the agent's next frame: 40 lines more and the fence
/// of a block, so that no row above the fence is one the conversation had.
fn before_a_burst() -> (Lab, Vec<String>) {
    let mut lab = Lab::new(40, 60);
    lab.cursor = (INPUT, true);
    lab.now = Duration::from_secs(10);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(OPENCODE, &talk, 1));
    lab.step(&screen(OPENCODE, &talk, 2));
    talk.extend((1..=40).map(|i| format!("  more {i}")));
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    (lab, talk)
}

/// A hold whose first frame keeps none of the conversation is the person's
/// wheel's only when it begins at most `FOLLOWS` after the wheel. Known gap,
/// pinned here: a burst of the agent's that replaces every row above the
/// fence within that time of a wheel that moved nothing is taken as the
/// wheel's, and the agent's view shows. A wheel longer before, or told for
/// a time after the hold began, leaves it held as with none.
#[test]
fn a_hold_is_the_wheels_only_when_begun_within_follows_after_it() {
    let (mut quiet, talk) = before_a_burst();
    let t = quiet.now + 45 * MS;
    let none = [
        quiet.at(t, &screen(OPENCODE, &talk, 3)),
        quiet.at(t + 45 * MS, &screen(OPENCODE, &talk, 4)),
    ];
    assert!(none.iter().all(|s| s.held));
    assert!(quiet.scene.notes().is_empty());
    for before in [20 * MS, FOLLOWS] {
        let (mut lab, _) = before_a_burst();
        lab.scene.wheel(t - before);
        let s = lab.at(t, &screen(OPENCODE, &talk, 3));
        assert!(s.held, "{before:?}");
        assert_ne!(s.text, none[0].text, "{before:?}");
        assert_eq!(lab.scene.notes(), ["hold: scrolled"], "{before:?}");
        assert!(lab.scene.still.as_ref().expect("a hold").wheeled);
    }
    for wheel in [t - FOLLOWS - MS, t + 20 * MS] {
        let (mut lab, _) = before_a_burst();
        lab.scene.wheel(wheel);
        let first = lab.at(t, &screen(OPENCODE, &talk, 3));
        let then = lab.at(t + 45 * MS, &screen(OPENCODE, &talk, 4));
        for (s, n) in [first, then].iter().zip(&none) {
            assert_eq!((s.held, &s.text), (n.held, &n.text), "{wheel:?}");
        }
        assert!(lab.scene.notes().is_empty(), "{wheel:?}");
        assert!(!lab.scene.still.as_ref().expect("a hold").wheeled);
    }
}

/// The frames of a reply whose first block ends, its card not known yet,
/// in the frame where the next block begins, half a row typed; then that
/// block typed on, a row whole and the next begun, on a screen of 40 rows.
/// The person's wheel, if any, is told `wheel` before the first of them.
fn begun_as_one_ends(wheel: Option<Duration>) -> (Lab, Vec<Shown>) {
    let l = Layout {
        rows: 40,
        said: 4,
        ..FULL
    };
    let mut lab = Lab::new(40, 60);
    let all = typed(l, N);
    for s in &all[..all.len() - 1] {
        lab.step(s);
    }
    assert!(lab.scene.still.as_ref().is_some_and(|s| s.peak > 1));
    lab.late = true;
    let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
    talk.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    talk.extend((1..=N).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    talk.extend(["  ```", "", "  And another.", "  ```tiles"].map(String::from));
    let t = lab.now + 45 * MS;
    if let Some(before) = wheel {
        lab.scene.wheel(t - before);
    }
    let mut shown = Vec::new();
    for k in 1..=N {
        let mut said = talk.clone();
        said.extend((1..k).map(|r| format!("  [tile:0d0e0f {r:02}/{N:02}]")));
        said.push(format!("  [tile:0d0e0f {k:02}/{N:02}]")[..15].to_owned());
        shown.push(lab.step(&screen(l, &said, all.len() + usize::from(k))));
    }
    (lab, shown)
}

/// A wheel that moved nothing, at most `FOLLOWS` before a block begins in
/// the very frame the last one ends with no card known: the last one's
/// rows all stand in view, none went, so the new hold does not take its
/// peak. It holds the conversation still as with no wheel while the agent
/// scrolls it, and is never taken as wheeled.
#[test]
fn a_block_begun_as_the_last_ends_keeps_its_hold_after_a_wheel_that_moved_nothing() {
    let (mut quiet, none) = begun_as_one_ends(None);
    assert!(none.iter().all(|s| s.held && s.text != s.live));
    assert!(quiet.scene.notes().is_empty());
    for before in [20 * MS, FOLLOWS] {
        let (mut lab, shown) = begun_as_one_ends(Some(before));
        for (k, (s, n)) in shown.iter().zip(&none).enumerate() {
            assert_eq!((s.held, &s.text), (n.held, &n.text), "{before:?} {k}");
        }
        assert!(lab.scene.notes().is_empty(), "{before:?}");
        let still = lab.scene.still.as_ref().expect("a hold");
        assert_eq!((still.id.as_str(), still.wheeled), ("0d0e0f", false));
    }
}

/// `OpenCode`'s screen of 23 rows at `tick`: the agent's view at the end of
/// its conversation, the fence of a block and 11 of its 16 rows in it
/// (`false`), or wheeled up five lines, its fence the last row in view
/// (`true`).
fn wheeled_up_to_a_fence(up: bool, tick: usize) -> Vec<String> {
    let mut out: Vec<String> = if up {
        (3..=10).map(|i| format!("  line {i}")).collect()
    } else {
        (8..=10).map(|i| format!("  line {i}")).collect()
    };
    out.extend(["  Here is the chart.", "  ```tiles"].map(String::from));
    if !up {
        out.extend((1..=11).map(|k| format!("  [tile:a1b2c3 {k:02}/16]")));
    }
    out.extend(["", "  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀"].map(String::from));
    out.push(format!("spin {tick}"));
    out
}

/// The person wheels the agent's view up to a block's fence, and the agent
/// draws it so later than `FOLLOWS` after the wheel, or the scene never
/// heard of a wheel: the conversation is the one shown before moved down by
/// whole rows, so the hold that begins there is the wheel's, and the agent's
/// view shows, no row of it twice, on either screen. It failed with the
/// first row shown before kept over the agent's rows moved down a row.
#[test]
fn a_view_wheeled_down_by_whole_rows_is_the_wheels_however_late_it_comes() {
    for alternate in [false, true] {
        for late in [None, Some(FOLLOWS + MS), Some(FOLLOWS * 6)] {
            let at = format!("alternate {alternate}, {late:?}");
            let mut lab = Lab::new(23, 58);
            lab.alternate = alternate;
            lab.now = Duration::from_secs(10);
            for tick in 1..4 {
                assert!(!lab.step(&wheeled_up_to_a_fence(false, tick)).held, "{at}");
            }
            let t = lab.now + 20 * MS;
            if late.is_some() {
                lab.scene.wheel(t);
            }
            let s = lab.at(t + late.unwrap_or(FOLLOWS), &wheeled_up_to_a_fence(true, 9));
            assert!(s.held, "{at}");
            assert_eq!(s.text, s.live, "{at}");
            for row in s.text.iter().filter(|r| r.contains("line ")) {
                assert_eq!(
                    s.text.iter().filter(|r| *r == row).count(),
                    1,
                    "{at}: {row}"
                );
            }
            assert_eq!(lab.scene.notes(), ["hold: scrolled"], "{at}");
            assert!(lab.scene.still.as_ref().expect("a hold").wheeled, "{at}");
        }
    }
}

/// The same frame with a line of the agent's own over its chart's line:
/// the conversation moved down is not the one shown before down to the
/// block, and the chart's line alone, moved another way, is one row. So
/// the hold that begins there long after the wheel is no wheel's.
#[test]
fn a_view_moved_down_with_a_line_of_its_own_over_the_block_is_no_wheels() {
    for alternate in [false, true] {
        let mut lab = Lab::new(23, 58);
        lab.alternate = alternate;
        lab.now = Duration::from_secs(10);
        for tick in 1..4 {
            lab.step(&wheeled_up_to_a_fence(false, tick));
        }
        let t = lab.now + 20 * MS;
        lab.scene.wheel(t);
        let mut rows = wheeled_up_to_a_fence(true, 9);
        rows.remove(0);
        rows.insert(7, "  a line of its own".into());
        let s = lab.at(t + FOLLOWS + MS, &rows);
        assert!(s.held, "alternate {alternate}");
        assert!(lab.scene.notes().is_empty(), "alternate {alternate}");
        assert!(!lab.scene.still.as_ref().expect("a hold").wheeled);
    }
}

/// Rows that go long after the person's wheel, or before it, are not its:
/// a frame caught half drawn waits `SCROLLED` as with no wheel.
#[test]
fn rows_gone_long_after_a_wheel_or_before_it_wait_as_with_none() {
    let late = i64::try_from(FOLLOWS.as_millis()).unwrap_or(i64::MAX) + 1;
    for ms in [-late, 20] {
        let (mut lab, s, up) = wheeled_at(ms);
        assert!(s.held, "{ms}");
        assert_ne!(
            s.text,
            up.iter().map(|l| agents(l)).collect::<Vec<_>>(),
            "{ms}"
        );
        assert!(lab.scene.notes().is_empty(), "{ms}");
    }
}

/// Codex's screen, 56 rows, while a block of 43 is typed: the conversation
/// ends on row 49, `last` the block's row there; scrolled, it says so.
fn codex(last: u16, scrolled: bool) -> Vec<String> {
    let mut talk: Vec<String> = Vec::new();
    for i in 1..=22 {
        talk.extend([format!("  said {i}"), String::new()]);
    }
    talk.extend(["\u{2022} Here is the chart.".to_owned(), String::new()]);
    talk.extend((1..=last).map(|r| format!("  [tile:a1b2c3 {r:02}/43]")));
    let mut out = vec!["\u{203a} chart first please".to_owned()];
    out.extend_from_slice(&talk[talk.len().saturating_sub(49)..]);
    out.push(if scrolled {
        format!("{:41}New activity \u{b7} Back to bottom \u{b7} esc", "")
    } else {
        String::new()
    });
    out.extend([
        String::new(),
        "\u{203a} Ask Codex to do anything".to_owned(),
        String::new(),
        "  scripted default".to_owned(),
        String::new(),
    ]);
    out
}

/// The rows of a Codex block in view, and when, as kitty 0.32.2 and 0.51.1
/// recorded them: 3 wheel steps up at 24.2 s in a hold, 6 down from 26.0 s,
/// and the block's end below the view until the next prompt. Its hold goes
/// on, shown as Codex has its view, the block's rows blank, and past its
/// length its place stays blank there: its card comes whole with its last
/// row, entering, never cut as far as it is in view.
#[test]
fn a_block_scrolled_in_a_hold_enters_whole_with_its_last_row() {
    let mut lab = Lab::new(56, 120);
    lab.card_rows = 43;
    lab.cursor = (52, true);
    lab.step(&codex(0, false));
    lab.scene.expect(0x00a1_b2c3);
    // The reply's second chart, whose block has not begun.
    lab.scene.expect(0x00d4_e5f6);
    let mut t = lab.now;
    for last in 1..=15 {
        t += 80 * MS;
        assert!(lab.at(t, &codex(last, false)).held, "{last}");
    }
    let t0 = t;
    let mut shown = None;
    for (ms, last) in [
        (15, 14),
        (85, 14),
        (340, 13),
        (715, 12),
        (1815, 13),
        (2146, 14),
        (2481, 15),
        (2808, 16),
        (3143, 17),
        (3478, 18),
        (3900, 18),
        (8000, 18),
    ] {
        let at = t0 + ms * MS;
        let s = lab.at(at, &codex(last, true));
        // A frame caught half drawn is not a scroll.
        if at < t0 + 15 * MS + SCROLLED {
            assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
            assert_eq!(s.next, Some(t0 + 15 * MS + SCROLLED), "{ms}");
            continue;
        }
        shown.get_or_insert(ms);
        // Held while its rows in view change, as rows that come; then its
        // place.
        let held = at < t0 + 3478 * MS + STEADY;
        assert_eq!((s.held, s.bands.len()), (held, 0), "{ms}");
        // Where the agent has it, its rows blank.
        let want: Vec<_> = codex(last, true).iter().map(|l| agents(l)).collect();
        assert_eq!(s.text, want, "{ms}");
    }
    assert_eq!(shown, Some(340));
    assert_eq!(lab.scene.notes(), ["hold: scrolled", "hold: 4 s"]);
    // At its end it is whole, and enters.
    let s = lab.step(&codex(30, false));
    assert_eq!((s.held, s.bands.len()), (false, 0));
    let s = lab.step(&codex(43, false));
    assert_eq!((s.held, s.bands.len()), (false, 1));
    assert_eq!(s.bands[0], (0x00a1_b2c3, 50 - 43, 43, 1, 9));
}

/// Codex in a 40-row window, as [`codex`] lays it out: its prompt pinned on
/// the first row, 33 rows of the conversation, and its box under them; the
/// reply's 43-row block typed to its row `last`, the view scrolled `up`
/// lines back.
fn codex_tall(last: u16, up: usize) -> Vec<String> {
    let mut talk: Vec<String> = (1..=40).map(|i| format!("  said {i}")).collect();
    talk.extend(["\u{2022} Here is the chart.".to_owned(), String::new()]);
    talk.extend((1..=last).map(|r| format!("  [tile:a1b2c3 {r:02}/43]")));
    let end = talk.len() - up;
    let mut out = vec!["\u{203a} chart first please".to_owned()];
    out.extend_from_slice(&talk[end - 33..end]);
    out.push(if up > 0 {
        format!("{:41}New activity \u{b7} Back to bottom \u{b7} esc", "")
    } else {
        String::new()
    });
    out.extend([
        String::new(),
        "\u{203a} Ask Codex to do anything".to_owned(),
        String::new(),
        "  scripted default".to_owned(),
        String::new(),
    ]);
    out
}

/// A settled card taller than Codex's view, its top under the pinned
/// prompt, stays drawn when the person scrolls the view back a few lines:
/// the block's rows in view no longer end it, and no piece of it stands
/// over them, but they are no row a resize left at the foot.
#[test]
fn a_card_taller_than_the_view_scrolled_back_under_a_pinned_row_stays_drawn() {
    let id = 0x00a1_b2c3;
    let mut lab = Lab::new(40, 120);
    lab.card_rows = 43;
    lab.cursor = (36, true);
    for last in 0..=43 {
        lab.step(&codex_tall(last, 0));
    }
    let s = lab.at(lab.now + 2 * STEADY, &codex_tall(43, 0));
    assert!(s.bands.iter().any(|b| b.0 == id), "settled: {:?}", s.bands);
    for up in 1..=3 {
        lab.step(&codex_tall(43, up));
        let s = lab.at(lab.now + 2 * STEADY, &codex_tall(43, up));
        assert!(s.bands.iter().any(|b| b.0 == id), "{up} up: {:?}", s.bands);
    }
}

/// A bare stream's 40-row screen: its prompt pinned on the first row, and
/// under it the conversation down to `under` rows over the foot; the
/// reply's 43-row block typed to its row `last`, the view scrolled `up`
/// lines back.
fn bare_tall(last: u16, up: usize, under: usize) -> Vec<String> {
    let mut talk: Vec<String> = (1..=40).map(|i| format!("  said {i}")).collect();
    talk.extend(["\u{2022} Here is the chart.".to_owned(), String::new()]);
    talk.extend((1..=last).map(|r| format!("  [tile:a1b2c3 {r:02}/43]")));
    let end = talk.len() - up;
    let mut out = vec!["\u{203a} chart first please".to_owned()];
    out.extend_from_slice(&talk[end - (39 - under)..end]);
    out.extend(std::iter::repeat_n(String::new(), under));
    out
}

/// The same card scrolled back under a pinned row where the conversation
/// reaches the screen's last row, or the one over it: the block's rows in
/// view then end at the foot, but a view's worth of them is no row a
/// resize left there, and the card stays where it was drawn.
#[test]
fn a_card_taller_than_a_view_to_the_foot_scrolled_back_under_a_pinned_row_stays_drawn() {
    let id = 0x00a1_b2c3;
    for (under, alternate) in [(0u16, false), (0, true), (1, false), (1, true)] {
        let rows = usize::from(under);
        let mut lab = Lab::new(40, 120);
        lab.alternate = alternate;
        lab.card_rows = 43;
        lab.cursor = (39, true);
        for last in 0..=43 {
            lab.step(&bare_tall(last, 0, rows));
        }
        let s = lab.at(lab.now + 2 * STEADY, &bare_tall(43, 0, rows));
        let settled: Vec<_> = s
            .bands
            .iter()
            .filter(|b| b.0 == id)
            .map(|b| (b.1, b.2))
            .collect();
        assert_eq!(settled, [(1, 39 - under)], "{under} under, settled");
        for up in 1..=3 {
            lab.step(&bare_tall(43, up, rows));
            let s = lab.at(lab.now + 2 * STEADY, &bare_tall(43, up, rows));
            let drawn: Vec<_> = s
                .bands
                .iter()
                .filter(|b| b.0 == id)
                .map(|b| (b.1, b.2))
                .collect();
            assert_eq!(
                drawn, settled,
                "{under} under, {up} up, alternate {alternate}"
            );
        }
    }
}

/// The same screen as Pi 1.7.0 draws it while its view is scrolled: its
/// scrollbar in the screen's last column of every row of the conversation,
/// the thumb from row `thumb`, and its words under it.
fn pi(last: u16, scrolled: bool, thumb: usize) -> Vec<String> {
    let mut out = codex(last, false);
    if scrolled {
        for (y, row) in out.iter_mut().take(50).enumerate() {
            let bar = if y >= thumb { '\u{2503}' } else { '\u{2502}' };
            *row = format!("{row:119}{bar}");
        }
        out[50] = format!("{:42}\u{2193} Jump to latest message \u{b7} Ctrl+End", "");
    }
    out
}

/// Pi's scrollbar is no notice over the block: the block scrolled in its
/// hold is shown as Pi has its view, as Codex's, its rows blank, and its card
/// comes whole with its last row, entering (kitty 0.32.2 x Pi, fh-kitty-pi-2:
/// 17 rows for 9.3 s).
#[test]
fn a_block_scrolled_in_a_hold_under_pi_s_scrollbar_enters_whole() {
    let mut lab = Lab::new(56, 120);
    lab.card_rows = 43;
    lab.cursor = (52, true);
    lab.step(&pi(0, false, 0));
    lab.scene.expect(0x00a1_b2c3);
    let mut t = lab.now;
    for last in 1..=15 {
        t += 80 * MS;
        assert!(lab.at(t, &pi(last, false, 0)).held, "{last}");
    }
    let t0 = t;
    let mut shown = None;
    for (ms, last) in [
        (15, 14),
        (85, 14),
        (340, 13),
        (715, 12),
        (1815, 13),
        (2146, 14),
        (3478, 18),
        (8000, 18),
    ] {
        let at = t0 + ms * MS;
        let s = lab.at(at, &pi(last, true, 22));
        if at < t0 + 15 * MS + SCROLLED {
            assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
            continue;
        }
        shown.get_or_insert(ms);
        let held = at < t0 + 3478 * MS + STEADY;
        assert_eq!((s.held, s.bands.len()), (held, 0), "{ms}");
        // Where the agent has it, its rows blank; the scrollbar stays.
        let conversation = |l: &String| agents(&l.chars().take(119).collect::<String>());
        let want: Vec<_> = pi(last, true, 22).iter().map(conversation).collect();
        assert_eq!(
            s.text.iter().map(conversation).collect::<Vec<_>>(),
            want,
            "{ms}"
        );
    }
    assert_eq!(shown, Some(340));
    assert_eq!(lab.scene.notes(), ["hold: scrolled", "hold: 4 s"]);
    // At its end it is whole, and enters.
    let s = lab.step(&pi(30, false, 0));
    assert_eq!((s.held, s.bands.len()), (false, 0));
    let s = lab.step(&pi(43, false, 0));
    assert_eq!((s.held, s.bands.len()), (false, 1));
    assert_eq!(s.bands[0], (0x00a1_b2c3, 50 - 43, 43, 1, 9));
}

/// [`pi`]'s screen with Pi's row under the conversation that says its turn
/// goes on, `sign` after its spinner, while `busy`.
fn pi_turn(last: u16, scrolled: bool, busy: bool, sign: &str) -> Vec<String> {
    let mut out = pi(last, scrolled, 22);
    if busy {
        out[51] = format!("\u{2500}\u{2500} \u{280b} {sign} {}", "\u{2500}".repeat(40));
    }
    out
}

/// The scene of `a_block_scrolled_in_a_hold_under_pi_s_scrollbar_enters_whole`
/// with Pi's 'Working' under it while its turn goes on: the block wheeled up
/// in its hold and its rows to 18 in Pi's view by `ms` after its row 15, Pi
/// keeping its view there (Pi 1.7.0 in kitty 0.32.2: Ctrl+End shows the
/// rest). The time of its row 15.
fn pi_wheeled(lab: &mut Lab, ms: u32, sign: &str) -> Duration {
    lab.card_rows = 43;
    lab.cursor = (52, true);
    lab.step(&pi_turn(0, false, true, sign));
    lab.scene.expect(0x00a1_b2c3);
    let mut t = lab.now;
    for last in 1..=15 {
        t += 80 * MS;
        assert!(lab.at(t, &pi_turn(last, false, true, sign)).held, "{last}");
    }
    let t0 = t;
    lab.scene.wheel(t0);
    for (at, last) in [(15, 14), (340, 13), (1815, 13), (2146, 14), (ms, 18)] {
        let s = lab.at(t0 + at * MS, &pi_turn(last, true, true, sign));
        assert_eq!(s.bands.len(), 0, "{at}");
    }
    t0
}

/// Pi's turn ends while the block the person wheeled in its hold has rows
/// in Pi's view and its last row out of it, there until Ctrl+End: the block
/// is whole in Pi's, and its card enters at once as far as it is in view,
/// in its hold or past it, and does not enter again when its last row is
/// in view.
#[test]
fn a_block_wheeled_in_its_hold_enters_when_pi_s_turn_ends() {
    // In its hold, and 4 s past its rows' last change.
    for (ms, ends, notes) in [
        (
            2500_u32,
            2700_u32,
            &["hold: scrolled", "hold: turn over"][..],
        ),
        (
            2500,
            9000,
            &["hold: scrolled", "hold: 4 s", "hold: turn over"][..],
        ),
    ] {
        let mut lab = Lab::new(56, 120);
        let t0 = pi_wheeled(&mut lab, ms, "Working");
        let s = lab.at(t0 + (ends - 1) * MS, &pi_turn(18, true, true, "Working"));
        assert_eq!(s.bands.len(), 0, "{ends}");
        // The spinner gone: a frame is due when it has been for IDLE, though
        // Pi draws nothing more.
        let gone = t0 + ends * MS;
        let s = lab.at(gone, &pi_turn(18, true, false, "Working"));
        assert_eq!((s.bands.len(), s.next), (0, Some(gone + IDLE)), "{ends}");
        // Its rows 1 to 18 on Pi's screen, from row 32.
        let s = lab.at(gone + IDLE, &pi_turn(18, true, false, "Working"));
        assert_eq!(s.bands, [(0x00a1_b2c3, 32, 18, 1, 9)], "{ends}");
        assert!(!s.held, "{ends}");
        assert_eq!(lab.scene.notes(), notes, "{ends}");
        // Its entrance goes on, Pi's screen unchanged.
        let s = lab.at(gone + IDLE + 60 * MS, &pi_turn(18, true, false, "Working"));
        assert_eq!(s.bands, [(0x00a1_b2c3, 32, 18, 2, 9)], "{ends}");
        // Ctrl+End: whole in view, settled, no second entrance.
        let s = lab.at(
            t0 + (ends + 2000) * MS,
            &pi_turn(43, false, false, "Working"),
        );
        assert_eq!(s.bands, [(0x00a1_b2c3, 50 - 43, 43, 9, 9)], "{ends}");
    }
}

/// The end of a turn is read from Pi's spinner and 'Working' alone, gone
/// for `IDLE`: gone for a read in the middle of Pi's redraw is no end (Pi
/// 1.7.0 in kitty 0.51.1, fh-kitty51-pi: 0.7 ms); an agent's "esc interrupt"
/// gone with the block wheeled is none, as `OpenCode`'s goes for a frame
/// while it lays out its last rows anew; and with no wheel a block whose
/// last row is not in view is held as before.
#[test]
fn a_block_is_whole_at_the_turn_s_end_only_under_pi_s_wheel() {
    let mut lab = Lab::new(56, 120);
    let t0 = pi_wheeled(&mut lab, 2500, "Working");
    lab.at(t0 + 2700 * MS, &pi_turn(18, true, false, "Working"));
    for ms in [2701, 2780, 3000] {
        let s = lab.at(t0 + ms * MS, &pi_turn(18, true, true, "Working"));
        assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
    }
    assert_eq!(lab.scene.notes(), ["hold: scrolled"]);
    let mut lab = Lab::new(56, 120);
    let t0 = pi_wheeled(&mut lab, 2500, "esc interrupt");
    for ms in [2700, 3000] {
        let s = lab.at(t0 + ms * MS, &pi_turn(18, true, false, "esc interrupt"));
        assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
    }
    assert_eq!(lab.scene.notes(), ["hold: scrolled"]);
    // No wheel: Pi's turn ends at row 15 of the block, in view.
    let mut lab = Lab::new(56, 120);
    lab.card_rows = 43;
    lab.cursor = (52, true);
    lab.step(&pi_turn(0, false, true, "Working"));
    lab.scene.expect(0x00a1_b2c3);
    let mut t = lab.now;
    for last in 1..=15 {
        t += 80 * MS;
        assert!(
            lab.at(t, &pi_turn(last, false, true, "Working")).held,
            "{last}"
        );
    }
    for ms in [80, 1000] {
        let s = lab.at(t + ms * MS, &pi_turn(15, false, false, "Working"));
        assert_eq!((s.held, s.bands.len()), (true, 0), "{ms}");
    }
    assert!(lab.scene.notes().is_empty());
}

/// The person wheels the block out of view in its hold, past the hold's end,
/// and half of it back: rows it had, and rows it did not have when it left.
/// Its place is blank where Codex has its rows, and its card comes whole
/// with its last row, entering.
#[test]
fn a_block_scrolled_out_of_view_in_a_hold_enters_whole_when_it_is_back() {
    for back in [8, 25] {
        let mut lab = Lab::new(56, 120);
        lab.card_rows = 43;
        lab.cursor = (52, true);
        lab.step(&codex(0, false));
        lab.scene.expect(0x00a1_b2c3);
        for last in 1..=15 {
            assert!(lab.step(&codex(last, false)).held, "{last}");
        }
        let t = lab.now;
        for k in 1..=10 {
            let s = lab.at(t + 500 * MS * k, &codex(0, true));
            assert!(!s.held, "{k}");
        }
        assert_eq!(lab.scene.notes(), ["hold: 4 s"], "{back}");
        for _ in 0..20 {
            let s = lab.step(&codex(back, true));
            assert_eq!((s.held, s.bands.len()), (false, 0), "{back}");
            let want: Vec<_> = codex(back, true).iter().map(|l| agents(l)).collect();
            assert_eq!(s.text, want, "{back}");
        }
        let s = lab.step(&codex(43, false));
        assert_eq!((s.held, s.bands.len()), (false, 1), "{back}");
        assert_eq!(s.bands[0], (0x00a1_b2c3, 50 - 43, 43, 1, 9), "{back}");
    }
}

/// Back before the hold is over, with more rows than it had: held as one
/// never out of view, its place blank at the hold's end, and its card whole
/// with its last row, entering. A frame without it is the same.
#[test]
fn a_block_out_of_view_for_a_while_is_held_as_one_never_out_of_view() {
    for away in [SCROLLED * 5, MS * 20] {
        let mut lab = Lab::new(56, 120);
        lab.card_rows = 43;
        lab.cursor = (52, true);
        lab.step(&codex(0, false));
        for last in 1..=15 {
            assert!(lab.step(&codex(last, false)).held, "{last}");
        }
        let t = lab.now + 45 * MS;
        lab.at(t, &codex(0, true));
        // Its last new rows: the hold ends when no more come.
        let grew = t + away;
        lab.at(grew, &codex(25, false));
        lab.at(grew + MOST - MS, &codex(25, false));
        let s = lab.at(grew + MOST, &codex(25, false));
        assert_eq!((s.held, s.bands.len()), (false, 0), "{away:?}");
        assert_eq!(lab.scene.notes(), ["hold: 4 s"], "{away:?}");
        let s = lab.step(&codex(43, false));
        assert_eq!((s.held, s.bands.len()), (false, 1), "{away:?}");
        assert_eq!(s.bands[0], (0x00a1_b2c3, 50 - 43, 43, 1, 9), "{away:?}");
    }
}

/// The window is dragged in a hold: the agent lays its rows out anew, fewer
/// of the block for a while, which is no scroll.
#[test]
fn a_drag_in_a_hold_is_no_scroll() {
    for late in [false, true] {
        let mut lab = Lab::new(56, 120);
        lab.card_rows = 43;
        lab.cursor = (52, true);
        lab.step(&codex(0, false));
        for last in 1..=15 {
            assert!(lab.step(&codex(last, false)).held, "{last}");
        }
        if late {
            lab.at(lab.now + MOST, &codex(15, false));
        }
        lab.scene.resized();
        let t = lab.now + 45 * MS;
        for k in 0..6 {
            let s = lab.at(t + SCROLLED / 2 * k, &codex(3, false));
            assert_eq!(s.bands.len(), 0, "{late} {k}");
        }
        let s = lab.step(&codex(20, false));
        assert_eq!(s.bands.len(), 0, "{late}");
        let s = lab.step(&codex(43, false));
        assert_eq!((s.bands.len(), s.bands[0].2), (1, 43), "{late}");
    }
}

/// A hold that has lasted its four seconds shows the card's place; scrolled
/// then, the place is where the agent has its rows, blank, and the card
/// comes whole with its last row, entering.
#[test]
fn a_block_scrolled_after_its_hold_keeps_its_place_and_enters_whole() {
    for away in [12, 0] {
        let mut lab = Lab::new(56, 120);
        lab.card_rows = 43;
        lab.cursor = (52, true);
        lab.step(&codex(0, false));
        lab.scene.expect(0x00a1_b2c3);
        for last in 1..=15 {
            assert!(lab.step(&codex(last, false)).held, "{last}");
        }
        let t = lab.now + MOST;
        assert_eq!(lab.at(t, &codex(15, false)).bands.len(), 0);
        assert_eq!(lab.scene.notes(), ["hold: 4 s"]);
        // It grows, blank as before.
        assert_eq!(lab.step(&codex(20, false)).bands.len(), 0);
        let t = lab.now + 45 * MS;
        let s = lab.at(t, &codex(away, true));
        assert_eq!((s.bands.len(), s.next), (0, None), "{away}");
        let t = t + 90 * MS;
        lab.at(t, &codex(away, true));
        let s = lab.at(t + SCROLLED * 3, &codex(away, true));
        assert_eq!((s.held, s.bands.len()), (false, 0), "{away}");
        for last in [12, 18, 25] {
            let s = lab.step(&codex(last, true));
            assert_eq!((s.held, s.bands.len()), (false, 0), "{away} {last}");
            let want: Vec<_> = codex(last, true).iter().map(|l| agents(l)).collect();
            assert_eq!(s.text, want, "{away} {last}");
        }
        assert_eq!(lab.scene.notes(), Vec::<&str>::new(), "{away}");
        let s = lab.step(&codex(43, false));
        assert_eq!((s.held, s.bands.len()), (false, 1), "{away}");
        assert_eq!(s.bands[0], (0x00a1_b2c3, 50 - 43, 43, 1, 9), "{away}");
    }
}

/// By default an agent's plan is shown only where it is proved (`OpenCode`);
/// every other agent's card stands in the block's own rows from its second,
/// the conversation where the agent has it.
#[test]
fn by_default_only_an_agent_proved_for_it_is_shown_ahead() {
    // OpenCode's box, by default and asked for.
    for when in [When::ByDefault, When::Always, When::Never] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let (_, s) = half(&mut lab, OPENCODE, 5 + 30);
        assert_eq!(s.held, when == When::Never, "{when:?}");
    }
    // Pi's, between two rules: only asked for.
    let draw = |k: usize| {
        let mut s: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        let mut s = s[s.len() - 30..].to_vec();
        s.extend([String::new(), "─".repeat(60), String::new()]);
        s.extend(["─".repeat(60), "~/work".into(), "0.1%".into()]);
        s
    };
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(36, 60);
        lab.scene.early(when);
        lab.cursor = (32, true);
        let mut s = lab.step(&draw(0));
        for k in 1..6 {
            s = lab.step(&draw(k));
        }
        let notes = lab.scene.notes();
        assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?} {notes:?}");
        if when == When::ByDefault {
            assert_eq!(notes, ["early: this agent"]);
            // Its own rows: the conversation over it where Pi has it.
            let own = draw(5);
            for (y, row) in own.iter().enumerate().take(25) {
                assert_eq!(s.text[y], agents(row), "row {y}");
            }
        }
    }
}

/// A full-screen agent's card in the block's own place, with room under it
/// for the rows to come: a notice the agent then draws at the right of its
/// status line under the block stays on that line, where the agent drew it.
/// From then on the card grows with its typed rows alone, row by row, and
/// is not given the room again once the notice goes.
#[test]
fn a_notice_under_a_card_in_its_own_place_is_never_moved() {
    let draw = |k: usize, notice: bool| {
        let mut s: Vec<String> = (1..=5).map(|i| format!("  line {i}")).collect();
        s.push("  Here is the chart.".into());
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        s.push(String::new());
        s.push(if notice {
            format!("{:50}saved", "  Build")
        } else {
            "  Build".into()
        });
        s.resize(30, String::new());
        s.extend([String::new(), "─".repeat(60), "> ".into(), "─".repeat(60)]);
        s.extend(["~/work".into(), "0.1%".into()]);
        s
    };
    let mut lab = Lab::new(36, 60);
    lab.alternate = true;
    lab.scene.early(When::ByDefault);
    lab.cursor = (32, true);
    lab.step(&draw(0, false));
    lab.step(&draw(1, false));
    // Its second row: in its own place, the room under it taken.
    let s = lab.step(&draw(2, false));
    assert_eq!(
        (s.held, s.bands.len()),
        (false, 1),
        "{:?}",
        lab.scene.notes()
    );
    assert!(s.bands[0].2 > 2, "{:?}", s.bands);
    for k in 3..8 {
        let notice = k < 6;
        let own = draw(k, notice);
        let s = lab.step(&own);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{k}");
        // The card on the block's typed rows, the agent's own lines under it.
        assert_eq!((s.bands[0].1, s.bands[0].2), (6, k as u16), "{k}");
        for (y, row) in own.iter().enumerate() {
            assert_eq!(s.text[y], agents(row), "{k} row {y}");
        }
        if notice {
            assert!(s.text[7 + k].ends_with("saved"), "{k}: {:?}", s.text);
        }
    }
}

/// Claude Code on the main screen: a short conversation, `k` rows of the
/// block, the lines it adds under them, and its box and status line under
/// those, which follow the text; blank rows down to the foot. The cursor's
/// row, the box's prompt, with it.
fn claude_inline(k: usize, under: &[String]) -> (Vec<String>, u16) {
    let mut s: Vec<String> = (1..=5).map(|i| format!("  line {i}")).collect();
    s.push("● Here is the chart.".into());
    s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    s.extend(under.iter().cloned());
    s.push(String::new());
    s.push("─".repeat(60));
    let cursor = s.len() as u16;
    s.extend(["❯ ".into(), "─".repeat(60), "  ⏵⏵ auto mode on".into()]);
    (s, cursor)
}

/// The row `line` stands on.
fn row_of(text: &[String], line: &str) -> Option<usize> {
    text.iter().position(|l| l.trim_end() == line)
}

/// A card in its own place keeps the room for its rows to come over Claude
/// Code's box, which follows the text: the box stands that much lower than
/// the agent has it. When the block stops short, by the person's Escape or
/// the agent's stall, the box stays on its row: the lines the agent adds
/// show where it has them and take the room, and only once they have taken
/// it all does the box move, with the agent's.
#[test]
fn claude_codes_box_stays_on_its_row_when_the_block_stops_short() {
    const STATUS: &str = "  ⏵⏵ auto mode on";
    for esc in [false, true] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        let mut shown = None;
        for k in 0..=8 {
            let (s, cursor) = claude_inline(k, &[]);
            lab.cursor = (cursor, true);
            shown = Some(lab.step(&s));
        }
        let was = shown.expect("a frame");
        assert_eq!((was.bands.len(), was.bands[0].1), (1, 6), "{esc}");
        // Its 8 rows and the 14 to come; the box 14 rows under the agent's.
        assert_eq!(was.bands[0].2, N);
        let at = row_of(&was.text, STATUS).expect("the status line");
        assert_eq!(at, row_of(&was.live, STATUS).expect("the agent's") + 14);
        let (s, cursor) = claude_inline(8, &[]);
        // No plan is made for Claude: its card stands in its own place.
        assert_eq!(lab.scene.notes(), ["early: region"], "{esc}");
        let t = lab.now;
        let stop = if esc {
            lab.scene.interrupt(t);
            t + INTERRUPTED
        } else {
            t + MOST
        };
        let f = lab.at(stop, &s);
        let note = if esc {
            "early: stopped"
        } else {
            "early: stalled"
        };
        assert!(lab.scene.notes().contains(&note), "{esc}");
        // Cut at its rows typed, the box where it stood, the cursor in it.
        assert_eq!((f.bands.len(), f.bands[0].2), (1, 8), "{esc}");
        assert_eq!(row_of(&f.text, STATUS), Some(at), "{esc}");
        assert_eq!(f.cursor, Some(cursor + 14), "{esc}");
        assert_eq!(f.text[..15], was.text[..15], "{esc}");
        let mut under = vec!["  ⎿  Interrupted · What should Claude do instead?".to_owned()];
        loop {
            let (s, cursor) = claude_inline(8, &under);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            let theirs = row_of(&f.live, STATUS).expect("the agent's");
            let n = under.len();
            assert_eq!(f.bands.len(), 1, "{esc} {n}");
            // Every line the agent adds where it has it.
            for line in &under {
                assert_eq!(row_of(&f.text, line), row_of(&f.live, line), "{esc} {n}");
            }
            if theirs >= at {
                // The room taken: the agent's own screen, the box moved
                // with the agent's alone.
                assert_eq!(f.text, f.live.iter().map(|l| agents(l)).collect::<Vec<_>>());
                assert_eq!(theirs, at, "{esc} {n}");
                assert_eq!(f.cursor, Some(cursor), "{esc} {n}");
                break;
            }
            assert_eq!(row_of(&f.text, STATUS), Some(at), "{esc} {n}");
            assert_eq!(f.cursor, Some(cursor + (at - theirs) as u16), "{esc} {n}");
            under.push(format!("  reply line {n}"));
        }
        // The next lines move it with the agent's.
        under.push("  one more line".into());
        let (s, _) = claude_inline(8, &under);
        let f = lab.step(&s);
        assert_eq!(row_of(&f.text, STATUS), Some(at + 1), "{esc}");
    }
}

/// Claude Code's status line.
const CLAUDE_STATUS: &str = "  ⏵⏵ auto mode on";

/// Claude Code's first block typed to its `k`th row in its own place, then
/// stopped short by the person's Escape (`esc`) or the agent's stall: the box
/// kept on the row the room put it on, lower than the agent has it. That row.
fn claude_stopped_short(lab: &mut Lab, esc: bool, k: u16) -> usize {
    lab.scene.early(When::ByDefault);
    let mut shown = None;
    for r in 0..=usize::from(k) {
        let (s, cursor) = claude_inline(r, &[]);
        lab.cursor = (cursor, true);
        shown = Some(lab.step(&s));
    }
    let was = shown.expect("a frame");
    let at = row_of(&was.text, CLAUDE_STATUS).expect("the status line");
    assert_eq!(
        at,
        row_of(&was.live, CLAUDE_STATUS).expect("the agent's") + usize::from(N - k)
    );
    let (s, _) = claude_inline(usize::from(k), &[]);
    let t = lab.now;
    let stop = if esc {
        lab.scene.interrupt(t);
        t + INTERRUPTED
    } else {
        t + MOST
    };
    let f = lab.at(stop, &s);
    assert_eq!(row_of(&f.text, CLAUDE_STATUS), Some(at), "{esc}");
    let theirs = row_of(&f.live, CLAUDE_STATUS).expect("the agent's");
    assert!(at > theirs, "{esc}: kept {at}, the agent's {theirs}");
    at
}

/// A resize ends the room a stopped block kept over Claude Code's box: the
/// next frames show the box where the agent has it.
#[test]
fn a_resize_ends_the_room_kept_over_claude_codes_box() {
    for esc in [false, true] {
        let mut lab = Lab::new(40, 60);
        claude_stopped_short(&mut lab, esc, 8);
        lab.rows = 44;
        let under = vec!["  ⎿  Interrupted · What should Claude do instead?".to_owned()];
        let mut f = None;
        for _ in 0..20 {
            let (s, cursor) = claude_inline(8, &under);
            lab.cursor = (cursor, true);
            f = Some(lab.step(&s));
        }
        let f = f.expect("a frame");
        let ours = row_of(&f.text, CLAUDE_STATUS);
        assert_eq!(ours, row_of(&f.live, CLAUDE_STATUS), "{esc} {:#?}", f.text);
    }
}

/// Once the agent's own lines have taken the room a stopped block kept over
/// Claude Code's box, the room is gone: when a line over the box then goes,
/// as its spinner's does when the turn ends, the box goes up with the
/// agent's, and is never put back on the row the room kept it on.
#[test]
fn claude_codes_box_goes_up_with_the_agents_once_the_room_is_taken() {
    const SPINNER: &str = "✻ Churning…";
    for esc in [false, true] {
        let mut lab = Lab::new(40, 60);
        let kept = claude_stopped_short(&mut lab, esc, 8);
        let mut under = vec!["  ⎿  Interrupted · What should Claude do instead?".to_owned()];
        loop {
            let mut with = under.clone();
            with.push(SPINNER.into());
            let (s, cursor) = claude_inline(8, &with);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            if row_of(&f.live, CLAUDE_STATUS).expect("the agent's") >= kept {
                assert_eq!(row_of(&f.text, CLAUDE_STATUS), Some(kept), "{esc}");
                break;
            }
            under.push(format!("  reply line {}", under.len()));
        }
        // The turn ends: the spinner's line goes, the box one row higher.
        for i in 0..20 {
            let (s, cursor) = claude_inline(8, &under);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            assert_eq!(row_of(&f.live, CLAUDE_STATUS), Some(kept - 1), "{esc} {i}");
            let own: Vec<_> = f.live.iter().map(|l| agents(l)).collect();
            assert_eq!(f.text, own, "{esc} {i}: the agent's own screen");
            assert_eq!(f.cursor, Some(cursor), "{esc} {i}");
        }
    }
}

/// Claude Code's first chart stopped short at its `k`th row, the person's
/// Escape (`esc`) or the agent's stall, and its next chart of `n` rows typed
/// under the lines the agent adds: the box stays on the row the first chart's
/// room kept it on, in every frame, until the agent's own lines take that
/// room; it never goes up, and the lines over it show where the agent has
/// them. Then it moves with the agent's.
fn next_block_keeps_claude_codes_box(k: u16, n: u16) {
    let id = "d4e5f6";
    for esc in [false, true] {
        let mut lab = Lab::new(40, 60);
        let kept = claude_stopped_short(&mut lab, esc, k);
        lab.heights.insert(id.into(), n);
        lab.scene.expect(0x00d4_e5f6);
        let said: Vec<String> = vec![
            "  ⎿  Interrupted · What should Claude do instead?".into(),
            String::new(),
            "> draw another one".into(),
            String::new(),
            "● Here is another.".into(),
            String::new(),
        ];
        let mut under = Vec::new();
        let mut was = kept;
        let mut frame = |lab: &mut Lab, under: &[String], what: &str| {
            let (s, cursor) = claude_inline(usize::from(k), under);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            let ours = row_of(&f.text, CLAUDE_STATUS).expect("our status line");
            let theirs = row_of(&f.live, CLAUDE_STATUS).expect("the agent's");
            assert!(ours >= was, "{esc} {what}: up from {was} to {ours}");
            for line in said.iter().filter(|l| !l.is_empty()) {
                assert_eq!(row_of(&f.text, line), row_of(&f.live, line), "{esc} {what}");
            }
            was = ours;
            (f, ours, theirs)
        };
        for (i, line) in said.iter().enumerate() {
            under.push(line.clone());
            for j in 0..3 {
                let (_, ours, _) = frame(&mut lab, &under, &format!("said {i}, {j}"));
                assert_eq!(ours, kept, "{esc} said {i}, {j}: the box where it was kept");
            }
        }
        under.pop();
        for r in 1..=n {
            under.push(format!("  [tile:{id} {r:02}/{n:02}]"));
            for i in 0..3 {
                let (_, ours, _) = frame(&mut lab, &under, &format!("row {r}, {i}"));
                if r < n {
                    assert_eq!(ours, kept, "{esc} row {r}: the box where it was kept");
                }
            }
        }
        for i in 0..60 {
            let (f, ..) = frame(&mut lab, &under, &format!("whole, {i}"));
            assert_eq!(f.bands.len(), 2, "{esc} whole, {i}: both cards");
        }
        let mut m = 0;
        loop {
            let (f, ours, theirs) = frame(&mut lab, &under, &format!("line {m}"));
            if theirs >= kept {
                assert_eq!(ours, theirs, "{esc} line {m}: with the agent's");
                assert_eq!(f.bands.len(), 2, "{esc} line {m}");
                break;
            }
            assert_eq!(ours, kept, "{esc} line {m}: the room not yet taken");
            under.push(format!("  reply line {m}"));
            m += 1;
        }
    }
}

/// Claude Code's first chart cut at its 8th row keeps 14 rows of room over
/// the box; its next chart, of 4 rows, needs fewer, and the box stays where
/// that room kept it.
#[test]
fn the_next_block_keeps_claude_codes_box_on_its_row() {
    next_block_keeps_claude_codes_box(8, 4);
}

/// More room kept, the first chart cut at its 3rd row, and a smaller next
/// chart, of 2 rows.
#[test]
fn the_next_small_block_keeps_claude_codes_box_under_a_large_room() {
    next_block_keeps_claude_codes_box(3, 2);
}

/// Claude Code's first chart stopped short at its `k`th row on a screen of
/// `rows`, and its next chart of `n` rows typed under the lines the agent
/// adds, told ahead (`expect`) or not. However the next chart's rows compare
/// with the room left, in every frame the box never goes up, its status line
/// shows once, and the lines over the chart show where the agent has them.
/// Once the next chart is whole the box is on the kept row, or with the
/// agent's when the agent's own rows have taken the room; and then with the
/// agent's once they take it.
fn claude_codes_box_never_goes_up(k: u16, n: u16, rows: u16, expect: bool) {
    let id = "d4e5f6";
    for esc in [false, true] {
        let mut lab = Lab::new(rows, 60);
        let kept = claude_stopped_short(&mut lab, esc, k);
        lab.heights.insert(id.into(), n);
        if expect {
            lab.scene.expect(0x00d4_e5f6);
        }
        let said: Vec<String> = vec![
            "  ⎿  Interrupted · What should Claude do instead?".into(),
            String::new(),
            "> draw another one".into(),
            String::new(),
            "● Here is another.".into(),
        ];
        let mut was = kept;
        let mut frame = |lab: &mut Lab, under: &[String], what: &str| {
            let (s, cursor) = claude_inline(usize::from(k), under);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            let what = format!("k{k} n{n} rows {rows} {esc} {what}");
            let status = f.text.iter().filter(|l| l.trim_end() == CLAUDE_STATUS);
            assert_eq!(status.count(), 1, "{what}: one status line {:#?}", f.text);
            let ours = row_of(&f.text, CLAUDE_STATUS).expect("our status line");
            let theirs = row_of(&f.live, CLAUDE_STATUS).expect("the agent's");
            assert!(ours >= was, "{what}: up from {was} to {ours} {:#?}", f.text);
            for line in said.iter().filter(|l| !l.is_empty()) {
                assert_eq!(row_of(&f.text, line), row_of(&f.live, line), "{what}");
            }
            was = ours;
            (f, ours, theirs)
        };
        let mut under = Vec::new();
        for (i, line) in said.iter().enumerate() {
            under.push(line.clone());
            for j in 0..3 {
                frame(&mut lab, &under, &format!("said {i}, {j}"));
            }
        }
        for r in 1..=n {
            under.push(format!("  [tile:{id} {r:02}/{n:02}]"));
            for i in 0..3 {
                frame(&mut lab, &under, &format!("row {r}, {i}"));
            }
        }
        let mut last = None;
        for i in 0..60 {
            last = Some(frame(&mut lab, &under, &format!("whole, {i}")));
        }
        let (f, ours, theirs) = last.expect("a frame");
        assert_eq!(f.bands.len(), 2, "k{k} n{n} rows {rows} {esc}: both cards");
        assert_eq!(ours, theirs.max(kept), "k{k} n{n} rows {rows} {esc}: whole");
        let mut m = 0;
        loop {
            let (_, ours, theirs) = frame(&mut lab, &under, &format!("line {m}"));
            if theirs >= kept {
                assert_eq!(ours, theirs, "k{k} n{n} rows {rows} {esc} line {m}");
                break;
            }
            assert_eq!(ours, kept, "k{k} n{n} rows {rows} {esc} line {m}");
            under.push(format!("  reply line {m}"));
            m += 1;
        }
    }
}

/// The first chart cut at its 8th row keeps 14 rows of room; the next chart
/// is 14 rows, all of the room and more once the agent's lines over it come.
#[test]
fn a_next_chart_of_the_whole_room_never_moves_claude_codes_box_up() {
    claude_codes_box_never_goes_up(8, 14, 50, true);
    claude_codes_box_never_goes_up(8, 14, 40, true);
}

/// Next charts of 9 and 10 rows: more than the room the agent's lines leave.
#[test]
fn a_next_chart_taller_than_the_room_left_never_moves_claude_codes_box_up() {
    claude_codes_box_never_goes_up(8, 9, 40, true);
    claude_codes_box_never_goes_up(8, 10, 40, true);
}

/// The first chart cut at its 3rd row, 19 rows of room, and a 14-row chart.
#[test]
fn a_next_chart_under_a_large_room_never_moves_claude_codes_box_up() {
    claude_codes_box_never_goes_up(3, 14, 40, true);
}

/// The first chart cut late, 4 rows of room, and a 12-row chart; and the
/// small next chart not told ahead.
#[test]
fn a_next_chart_past_a_small_room_never_moves_claude_codes_box_up() {
    claude_codes_box_never_goes_up(18, 12, 50, true);
    claude_codes_box_never_goes_up(18, 12, 50, false);
    claude_codes_box_never_goes_up(8, 4, 40, false);
}

/// Claude Code's next chart held, not told ahead, under the room its first
/// chart kept over the box: on the main screen that blank room is no space
/// the agent took back. The box never stands over the row the room kept it
/// on, in the held frames or once the chart is whole.
#[test]
fn a_held_block_over_claude_codes_kept_room_never_rises() {
    held_block_over_a_kept_room_never_rises(false);
}

/// The same kept room on the alternate screen: while a stopped block's room
/// is kept, no blank row under the held block is a space taken back there
/// either, so the box stays on its kept row.
#[test]
fn a_held_block_over_a_kept_room_on_the_alternate_screen_never_rises() {
    held_block_over_a_kept_room_never_rises(true);
}

fn held_block_over_a_kept_room_never_rises(alternate: bool) {
    let id = "d4e5f6";
    for (k, n, rows) in [(8, 4, 40), (3, 2, 40), (18, 12, 50)] {
        for esc in [false, true] {
            let mut lab = Lab::new(rows, 60);
            lab.alternate = alternate;
            let kept = claude_stopped_short(&mut lab, esc, k);
            lab.heights.insert(id.into(), n);
            let said = [
                "  ⎿  Interrupted · What should Claude do instead?",
                "",
                "> draw another one",
                "",
                "● Here is another.",
            ];
            let typed = (1..=n).map(|r| format!("  [tile:{id} {r:02}/{n:02}]"));
            let mut under: Vec<String> = Vec::new();
            let mut held = 0;
            for line in said.iter().map(|l| (*l).to_owned()).chain(typed) {
                under.push(line);
                let (s, cursor) = claude_inline(usize::from(k), &under);
                lab.cursor = (cursor, true);
                let f = lab.step(&s);
                held += usize::from(f.held);
                let ours = row_of(&f.text, CLAUDE_STATUS).expect("our status line");
                let what = format!("k{k} n{n} {esc} {alternate} {}", under.len());
                assert!(ours >= kept, "{what}: {ours} over {kept} {:#?}", f.text);
            }
            assert!(
                held > 0,
                "k{k} n{n} {esc} {alternate}: the next chart is held"
            );
        }
    }
}

/// A full-screen agent's notice already over a line under the block at its
/// second row: the room under the block would move it, so the card grows
/// with its typed rows alone from that frame, over the agent's own screen.
/// No row of the block stands blank past the first, and the notice stays
/// where the agent drew it.
#[test]
fn a_notice_under_a_block_at_its_second_row_never_holds_it_blank() {
    let draw = |k: usize| {
        let mut s: Vec<String> = (1..=5).map(|i| format!("  line {i}")).collect();
        s.push("  Here is the chart.".into());
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        s.push(String::new());
        s.push(format!("{:50}saved", "  Build"));
        s.resize(30, String::new());
        s.extend([String::new(), "─".repeat(60), "> ".into(), "─".repeat(60)]);
        s.extend(["~/work".into(), "0.1%".into()]);
        s
    };
    let mut lab = Lab::new(36, 60);
    lab.alternate = true;
    lab.scene.early(When::ByDefault);
    lab.cursor = (32, true);
    lab.step(&draw(0));
    // Its first row alone waits, blank: never past the limit.
    let blank = lab.step(&draw(1)).at;
    let all: Vec<Shown> = (2..usize::from(N)).map(|k| lab.step(&draw(k))).collect();
    let notes = lab.scene.notes();
    let card = all.iter().find(|s| !s.held && !s.bands.is_empty());
    let shown = card.map_or(lab.now, |s| s.at);
    assert!(
        shown - blank <= JUDGED,
        "its rows blank for {:?} {notes:?}",
        shown - blank
    );
    let mut step = 0;
    for (k, s) in (2..).zip(&all) {
        let own = draw(k);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{k} {notes:?}");
        // Its typed rows, the agent's own lines under them, the notice
        // where the agent has it; one entrance from the first frame.
        assert_eq!((s.bands[0].1, s.bands[0].2), (6, k as u16), "{k}");
        for (y, row) in own.iter().enumerate() {
            assert_eq!(s.text[y], agents(row), "{k} row {y}");
        }
        assert!(s.text[7 + k].ends_with("saved"), "{k}: {:?}", s.text);
        assert!(s.bands[0].3 >= step.max(1), "{k} {:?}", s.bands);
        step = s.bands[0].3;
    }
    let s = lab.step(&draw(usize::from(N)));
    assert_eq!((s.bands.len(), s.bands[0].2), (1, N));
    assert!(s.bands[0].3 >= step, "it enters once: {:?}", s.bands);
}

/// `OpenCode`'s card shown ahead, its plan then failed: the card stands
/// where its rows will, the line under the block moved down for the rows to
/// come. A notice the agent draws at the right of that line, in the frame
/// the plan fails or later, stays where the agent drew it: from then on the
/// card grows with its typed rows alone, over the agent's own screen.
#[test]
fn a_notice_under_a_card_whose_plan_failed_is_never_moved() {
    let draw = |k: usize, notice: bool| {
        let mut s = vec![String::new(); 43];
        s[2] = "  ┃  chart first please".into();
        s[7] = "     Here is the chart.".into();
        for r in 1..=k {
            s[8 + r] = format!("     [tile:fa1673 {r:02}/{N}]");
        }
        // The block's first row was free: the line under it has not moved.
        let build = "     ▣  Build · scripted";
        s[if k < 2 { 11 } else { 10 + k }] = if notice {
            format!("{build:80}saved")
        } else {
            build.into()
        };
        s[36..39].fill("  ┃".into());
        s[39] = "  ┃  Build · scripted loop".into();
        s[40] = "  ╹▀▀▀▀▀".into();
        s[41] = format!("   {k}  esc interrupt");
        s
    };
    // The notice from the frame the plan fails, or from the next.
    for from in [4, 5] {
        let mut lab = Lab::new(43, 120);
        lab.alternate = true;
        lab.scene.early(When::ByDefault);
        lab.cursor = (37, true);
        lab.step(&draw(0, false));
        for k in 1..4 {
            let s = lab.step(&draw(k, false));
            assert_eq!((s.held, s.bands.len()), (false, 1), "{from} {k}");
            assert_eq!(s.bands[0].2, N, "{from} {k}");
        }
        // Not told any more, for a reason of the planner's own.
        lab.edge = 119;
        let mut step = 0;
        for k in 4..usize::from(N) {
            let own = draw(k, k >= from);
            let s = lab.step(&own);
            assert_eq!((s.held, s.bands.len()), (false, 1), "{from} {k}");
            assert!(s.bands[0].3 >= step, "{from} {k}: it enters once");
            step = s.bands[0].3;
            if k < from {
                // The rows to come under the block's own, the line under it
                // moved down for them.
                assert_eq!(s.bands[0].2, N, "{from} {k}");
                continue;
            }
            // The notice where the agent has it, the card on the block's
            // typed rows, the agent's own lines under it.
            assert!(
                s.text[10 + k].ends_with("saved"),
                "{from} {k}: {:?}",
                s.text
            );
            assert_eq!((s.bands[0].1, s.bands[0].2), (9, k as u16), "{from} {k}");
            for (y, row) in own.iter().enumerate() {
                assert_eq!(s.text[y], agents(row), "{from} {k} row {y}");
            }
        }
        assert_eq!(lab.scene.notes(), ["early: panel"], "{from}");
    }
}

/// A proved agent's card shows in the frame of its first whole row. If the
/// next row then says otherwise it is laid out anew, and stays.
#[test]
fn an_early_card_the_second_row_does_not_bear_out_stays() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let all = typed(OPENCODE, N);
    for s in &all[..7] {
        lab.step(s);
    }
    let first = lab.step(&all[7]);
    assert_eq!(
        (first.held, first.bands.len(), first.bands[0].3),
        (false, 1, 1)
    );
    lab.edge = 50;
    let mut step = first.bands[0].3;
    for (i, s) in all[8..].iter().enumerate() {
        let s = lab.step(s);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{i}");
        assert_eq!(
            s.bands[0].1..s.bands[0].1 + s.bands[0].2,
            first.bands[0].1..first.bands[0].1 + N
        );
        assert!(s.bands[0].3 >= step, "{i}: it enters once");
        step = s.bands[0].3;
    }
    assert!(step > 1, "it went on");
    assert_eq!(lab.scene.notes(), ["early: panel"]);
}

/// `OpenCode` opens its code block, empty, when the fence is typed: blank
/// rows under the text, the line under them pushed down, its view moved,
/// long before the first token when the model is slow. That space is kept
/// off the screen for [`SPACE`] at most: a first token that comes within it
/// opens no space; past it the screen is as `OpenCode` has it, and stays so
/// while the block is begun.
#[test]
fn a_space_opened_before_a_card_shows_only_once_the_first_row_is_late() {
    for when in [When::Never, When::ByDefault] {
        for (said, status, opens) in [
            (4, true, 2),
            (4, false, 2),
            (80, true, 2),
            (80, false, 1),
            (27, true, 2),
            (12, true, 3),
        ] {
            // The first token 180 ms after the space, inside SPACE, or 900 ms.
            for waits in [4, 20] {
                let name =
                    format!("{when:?} said {said} status {status} opens {opens} waits {waits}");
                space_before_a_card(&name, when, (said, status, opens), waits, false, false);
            }
        }
    }
}

/// The same when `OpenCode` takes rows of that space back as the first row
/// comes, after the space has shown: the line under the block stays where
/// it was shown, and the conversation over it too, while the block is held.
#[test]
fn a_space_taken_back_as_the_first_row_comes_moves_nothing_shown() {
    for when in [When::Never, When::ByDefault] {
        for (said, status, opens) in [
            (4, true, 3),
            (12, true, 3),
            (12, false, 3),
            (12, true, 4),
            (27, true, 3),
            (28, true, 4),
            (80, true, 3),
            (80, false, 3),
            (80, true, 4),
        ] {
            let name = format!("{when:?} said {said} status {status} opens {opens}");
            space_before_a_card(&name, when, (said, status, opens), 20, true, false);
        }
    }
}

/// The same when the line under that space goes as it is taken back, as
/// `OpenCode`'s working status ends with the first row. Once the
/// conversation fills the view, that line stood where the block now is:
/// the held screen moves the conversation over the block as many rows as
/// `OpenCode` does, so no line of it shows twice, and the line that went
/// shows gone.
#[test]
fn a_space_taken_back_as_the_line_under_it_goes_moves_as_the_agent_does() {
    for when in [When::Never, When::ByDefault] {
        for (said, opens) in [(12, 3), (31, 3), (80, 3), (80, 4)] {
            let name = format!("{when:?} said {said} opens {opens} gone");
            space_before_a_card(&name, when, (said, true, opens), 20, true, true);
        }
    }
}

fn space_before_a_card(
    name: &str,
    when: When,
    (said, status, opens): (usize, bool, usize),
    waits: u32,
    shrinks: bool,
    gone: bool,
) {
    let mut l = Layout {
        said,
        status,
        ..OPENCODE
    };
    let same = |a: &[String], b: &[String], at: &str| {
        assert_eq!(a.len(), b.len(), "{name} {at}");
        for (y, (a, b)) in a.iter().zip(b).enumerate() {
            assert!(
                a == b || (turns(a) && turns(b)),
                "{name} {at} {y}: {a:?} was {b:?}"
            );
        }
    };
    let mut lab = Lab::new(40, 60);
    // `OpenCode` is full-screen.
    lab.alternate = true;
    lab.scene.early(when);
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
    let mut tick = 0;
    // Three charts in one session.
    for id in ["a1b2c3", "0d0e0f", "00aa11"] {
        let mut draw = |talk: &[String]| {
            tick += 1;
            screen(l, talk, tick)
        };
        lab.step(&draw(&talk));
        lab.scene
            .expect(u32::from_str_radix(id, 16).expect("an id"));
        // Text before it shows as it is typed.
        talk.push("  Here".into());
        let s = lab.step(&draw(&talk));
        assert!(s.text.contains(&"  Here".to_owned()) && !s.held, "{name}");
        talk.pop();
        talk.push("  Here is it.".into());
        let was = lab.step(&draw(&talk));
        // The block is open; words may come until it is begun.
        let open = talk.len();
        talk.extend(std::iter::repeat_n(String::new(), opens));
        let mut since = None;
        let mut last = was.text.clone();
        for k in 0..waits {
            let s = lab.step(&draw(&talk));
            assert!(!s.held, "{name} {id} open {k}");
            let since = *since.get_or_insert(s.at);
            // The agent's rows, its tokens under the cards shown.
            let theirs: Vec<String> = s.live.iter().map(|r| agents(r)).collect();
            if s.at < since + SPACE {
                same(&s.text, &was.text, &format!("{id} open {k}"));
            } else {
                same(&s.text, &theirs, &format!("{id} shown {k}"));
            }
            if s.at >= since + JUDGED {
                same(&s.text, &theirs, &format!("{id} as OpenCode has it {k}"));
            }
            last = s.text;
        }
        if waits == 4 {
            same(&last, &was.text, &format!("{id} no space"));
        }
        // Its first token, in pieces: held, as last shown. Typed into a
        // space that has shown, it takes that space's last row, as
        // `OpenCode`'s empty block is as tall as one with a row; or the
        // space shrinks to one blank row over it.
        let keep = if waits == 4 || shrinks {
            1
        } else {
            opens.saturating_sub(1).max(1)
        };
        talk.truncate(open + keep);
        let row = |r: u16| format!("  [tile:{id} {r:02}/{N:02}]");
        // The line under the space goes with it, for the charts after too:
        // held, the screen is the agent's as the first row came.
        let goes = gone && l.status;
        l.status &= !gone;
        let mut draw = |talk: &[String]| {
            tick += 1;
            screen(l, talk, tick)
        };
        let mut held = None;
        for cut in [3, 5, 12] {
            talk.push(row(1)[..cut].into());
            let s = lab.step(&draw(&talk));
            assert!(s.held, "{name} {id} half {cut}");
            let held =
                held.get_or_insert_with(|| if goes { blanked(&s.live) } else { last.clone() });
            same(&s.text, held, &format!("{id} half {cut}"));
            talk.pop();
        }
        let held = held.expect("held");
        for r in 1..N {
            talk.push(row(r));
            let s = lab.step(&draw(&talk));
            if s.held {
                same(&s.text, &held, &format!("{id} typed {r}"));
            } else {
                // Shown ahead, whole.
                assert_eq!(
                    s.bands.last().map(|b| b.0),
                    u32::from_str_radix(id, 16).ok()
                );
            }
        }
        talk.push(row(N));
        let s = lab.step(&draw(&talk));
        assert!(!s.held && !s.bands.is_empty(), "{name}");
        talk.push("  after".into());
        lab.step(&draw(&talk));
        lab.now += Duration::from_secs(1);
    }
}

/// The agent's rows as they are shown, its block's rows blank, a half token
/// too.
fn blanked(live: &[String]) -> Vec<String> {
    let row = |r: &String| {
        let block = r.trim_start().starts_with('[');
        if block { String::new() } else { agents(r) }
    };
    live.iter().map(row).collect()
}

/// Rows as keys, 0 blank.
fn keys(rows: &[u64]) -> Keys {
    Keys(rows.iter().map(|k| (*k != 0).then_some(*k)).collect())
}

/// The rows shown while the block at `from..to` is held, as keys, 0 blank.
fn held(before: &[u64], live: &[u64], (from, to): (u16, u16), had: u16) -> (Fit, Vec<u64>) {
    let (before, live, g) = (keys(before), keys(live), Growing::space(from, to));
    let fit = live.fit(&before, &g, &Fit::default(), had, true);
    let shown = live.ordered(&before, &live.order(&before, &g, &fit, true));
    (fit, shown.0.iter().map(|k| k.unwrap_or(0)).collect())
}

/// A held block's space is taken back only over blank rows. A line right
/// under the block that goes has gone: the rows under it are shown moved
/// up, and it does not come back.
#[test]
fn a_line_under_a_held_block_that_goes_is_no_space_taken_back() {
    let before = [1, 2, 3, 0, 0, 9, 0, 7, 8, 0, 0, 0];
    let live = [1, 2, 3, 50, 51, 0, 7, 8, 0, 0, 0, 0];
    let (fit, shown) = held(&before, &live, (3, 5), 2);
    assert_eq!(fit.rise, 0, "{fit:?}");
    assert_eq!(shown, [1, 2, 3, 0, 0, 7, 8, 0, 0, 0, 0, 0], "{fit:?}");
}

/// The same over it: a line right over the block that goes has gone, and
/// the conversation is shown come down.
#[test]
fn a_line_over_a_held_block_that_goes_is_no_space_taken_back() {
    let before = [1, 2, 3, 4, 9, 0, 0, 20, 21, 22, 23, 24];
    let live = [60, 1, 2, 3, 4, 70, 71, 20, 21, 22, 23, 24];
    let (fit, shown) = held(&before, &live, (5, 7), 2);
    assert_eq!(fit.sink, 0, "{fit:?}");
    assert_eq!(shown, [60, 1, 2, 3, 4, 0, 0, 20, 21, 22, 23, 24], "{fit:?}");
}

/// Nor is a line under the space that goes as the block's first row comes
/// into its place, as the conversation over a scrolled space comes down:
/// the line shows gone, not held where the block now is, and the
/// conversation as far down as the agent moved it, no row of it twice.
#[test]
fn a_line_under_a_space_that_goes_as_the_conversation_sinks_shows_gone() {
    let before = [1, 2, 3, 4, 9, 0, 0, 0, 0, 0, 7, 0, 8];
    let live = [60, 61, 62, 63, 1, 2, 3, 4, 9, 0, 50, 0, 8];
    let (fit, shown) = held(&before, &live, (10, 11), 1);
    assert_eq!((fit.sink, fit.went), (0, true), "{fit:?}");
    assert!(!shown.contains(&7), "{fit:?} {shown:?}");
    assert_eq!(
        shown,
        [60, 61, 62, 63, 1, 2, 3, 4, 9, 0, 0, 0, 8],
        "{fit:?} {shown:?}"
    );
}

/// Rows under a held block that seem to have risen are no space taken back
/// when the conversation over it has moved up: the held screen stays.
#[test]
fn a_space_is_taken_back_only_under_a_conversation_that_stays() {
    let before = [2, 4, 4, 0, 0, 0, 0, 4];
    let live = [4, 0, 0, 0, 0, 55, 4, 0];
    let (fit, shown) = held(&before, &live, (5, 6), 2);
    assert_eq!((fit.up, fit.rise), (1, 0), "{fit:?}");
    assert_eq!(shown, before, "{fit:?}");
}

/// Of equal fits the nearest: equal lines under a held block, one pushed
/// down a row, are not the one further down risen two.
#[test]
fn equal_lines_under_a_held_block_take_the_nearest_move() {
    let before = [5, 0, 0, 0, 0, 0, 5, 0, 0, 5];
    let live = [5, 0, 52, 0, 0, 0, 0, 5, 0, 0];
    let (fit, shown) = held(&before, &live, (2, 4), 2);
    assert_eq!((fit.down, fit.rise), (1, 0), "{fit:?}");
    assert_eq!(shown, before, "{fit:?}");
}

/// Of equal fits over a held block the conversation stays: a line the agent
/// adds, equal to the one over it, is no conversation come down.
#[test]
fn an_equal_line_over_a_held_block_is_no_conversation_come_down() {
    let before = [5, 0, 0, 0, 0, 0];
    let live = [5, 5, 0, 53, 0, 0];
    let (fit, shown) = held(&before, &live, (3, 4), 1);
    assert_eq!(fit.sink, 0, "{fit:?}");
    assert_eq!(shown, [5, 5, 0, 0, 0, 0], "{fit:?}");
}

/// A held block that pushed the rows under it down took no space back over
/// it: the conversation over it is matched as without a space, the rows
/// under it held where they were.
#[test]
fn a_held_block_that_pushes_rows_down_takes_no_space_back_over_it() {
    let before = [1, 2, 0, 0, 8, 9, 0, 0];
    let live = [0, 1, 2, 53, 0, 8, 9, 0];
    let (fit, shown) = held(&before, &live, (3, 4), 1);
    assert_eq!((fit.down, fit.sink), (1, 0), "{fit:?}");
    assert_eq!(shown, [0, 1, 2, 0, 8, 9, 0, 0], "{fit:?}");
}

/// The same with the words before it in the same frame, as seen live: the
/// words show, the rows opened under them not for [`SPACE`]; then as the
/// agent has them, and the block typed into that place changes nothing more.
#[test]
fn a_space_opened_under_words_that_come_with_it_shows_only_once_late() {
    for (said, status, opens) in [
        (4, true, 2),
        (4, true, 1),
        (80, true, 2),
        (80, false, 1),
        (80, false, 2),
        (27, true, 2),
        (30, true, 2),
    ] {
        let name = format!("said {said} status {status} opens {opens}");
        let l = Layout {
            said,
            status,
            ..OPENCODE
        };
        let mut lab = Lab::new(40, 60);
        lab.cursor = (INPUT, true);
        lab.scene.expect(0x00a1_b2c3);
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        lab.step(&screen(l, &talk, 1));
        talk.extend([String::new(), "  Here is the chart.".into()]);
        let want = screen(l, &talk, 2);
        let words = talk.len();
        talk.extend(std::iter::repeat_n(String::new(), opens));
        let mut since = None;
        let mut last = want.clone();
        for k in 0..20 {
            let s = lab.step(&screen(l, &talk, 2 + k));
            let since = *since.get_or_insert(s.at);
            let live: Vec<String> = s.live.iter().map(|r| agents(r)).collect();
            let theirs = if s.at < since + SPACE { &want } else { &live };
            if s.at >= since + JUDGED {
                assert_eq!(theirs, &live, "{name} {k}: as the agent has it");
            }
            assert_eq!(s.text.len(), theirs.len(), "{name} {k}");
            for (y, (a, b)) in s.text.iter().zip(theirs).enumerate() {
                assert!(
                    a == b || (turns(a) && turns(b)),
                    "{name} {k} row {y}: {a:?} for {b:?}"
                );
            }
            last = s.text;
        }
        // The block, typed into that place, changes nothing more.
        talk.truncate(words + 1);
        for r in 1..N {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            let s = lab.step(&screen(l, &talk, 30));
            assert!(s.held, "{name} {r}");
            for (a, b) in s.text.iter().zip(&last) {
                assert!(
                    a == b || (turns(a) && turns(b)),
                    "{name} {r}: {a:?} for {b:?}"
                );
            }
        }
        // Words instead of it show.
        let mut lab = Lab::new(40, 60);
        lab.scene.expect(1);
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        lab.step(&screen(l, &talk, 1));
        talk.extend([
            String::new(),
            "  one.".into(),
            String::new(),
            "  two.".into(),
        ]);
        let all = screen(l, &talk, 2);
        assert_eq!(lab.step(&all).text, all, "{name}");
    }
}

#[test]
fn blank_rows_that_stay_are_shown_in_the_end_and_without_a_card_at_once() {
    let mut talk: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
    let open = |talk: &[String]| [talk, &[String::new(), String::new(), "  more".into()]].concat();
    let l = Layout {
        status: true,
        ..OPENCODE
    };
    // No card is expected: as the agent has it.
    let mut lab = Lab::new(40, 60);
    lab.step(&screen(l, &talk, 1));
    talk.extend([String::new(), String::new()]);
    let s = lab.step(&screen(l, &talk, 2));
    assert_eq!(s.text, screen(l, &talk, 2));
    talk.truncate(10);
    // One is, but it does not come: the rows show after SPACE, before the
    // judges' limit.
    assert!(SPACE < JUDGED);
    let mut lab = Lab::new(40, 60);
    lab.scene.expect(1);
    lab.step(&screen(l, &talk, 1));
    talk.extend([String::new(), String::new()]);
    let s = lab.step(&screen(l, &talk, 2));
    let t = lab.now;
    assert_eq!(
        (&s.text, s.next),
        (&screen(l, &talk[..10], 2), Some(t + SPACE))
    );
    let s = lab.at(t + SPACE - MS, &screen(l, &talk, 3));
    assert_eq!(s.text, screen(l, &talk[..10], 3));
    let s = lab.at(t + SPACE, &screen(l, &talk, 4));
    assert!(!s.held);
    let want: Vec<String> = screen(l, &talk, 4).iter().map(|r| agents(r)).collect();
    assert_eq!(s.text, want);
    let s = lab.step(&screen(l, &talk, 5));
    assert_eq!(s.text, screen(l, &talk, 5));
    // Words instead of a block: shown with them, at once.
    talk.truncate(10);
    let mut lab = Lab::new(40, 60);
    lab.scene.expect(1);
    lab.step(&screen(l, &talk, 1));
    let with = open(&talk);
    talk.extend([String::new(), String::new()]);
    let s = lab.step(&screen(l, &talk, 2));
    assert_eq!(s.text, screen(l, &talk[..10], 2));
    let s = lab.step(&screen(l, &with, 3));
    assert!(!s.held);
    assert!(s.text.contains(&"  more".to_owned()));
}

/// A row that so far reads `[`, as a model's token ends there.
#[test]
fn a_lone_bracket_where_a_card_is_expected_is_a_block_begun() {
    for (said, expected) in [(4, true), (80, true), (80, false)] {
        let l = Layout { said, ..OPENCODE };
        let mut lab = Lab::new(40, 60);
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        let was = lab.step(&screen(l, &talk, 1));
        if expected {
            lab.scene.expect(1);
        }
        talk.push("  [".into());
        let s = lab.step(&screen(l, &talk, 1));
        assert_eq!(s.held, expected);
        if expected {
            assert_eq!(s.text, was.text);
        }
        // What the person types is not.
        let mut typed = screen(l, &talk[..said], 2);
        typed[usize::from(INPUT)] = "  ┃ [".into();
        lab.cursor = (INPUT, true);
        assert!(!lab.step(&typed).held);
    }
}

/// The same on a later row of the block, card expected or not.
#[test]
fn a_lone_bracket_under_a_block_is_its_next_row() {
    for said in [4, 80] {
        let l = Layout { said, ..FULL };
        let mut lab = Lab::new(40, 60);
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        let was = lab.step(&screen(l, &talk, 1));
        for r in 1..N {
            talk.push("  [".into());
            if r > 1 {
                let s = lab.step(&screen(l, &talk, 1));
                assert_eq!((s.held, &s.text), (true, &was.text), "said {said}, row {r}");
            }
            talk.pop();
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            let s = lab.step(&screen(l, &talk, 1));
            assert_eq!((s.held, &s.text), (true, &was.text));
        }
    }
}

/// An early card when the window goes from 40 to 36 rows: the agent's
/// screen is first its old one cut, with no input box, and the card stays
/// where it stood until the agent draws its screen for the new size.
fn resized_ahead() -> (Lab, Shown, Vec<String>) {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    lab.scene.resized();
    lab.rows = 36;
    lab.cursor.0 = 35;
    let cut = all[34][..36].to_vec();
    (lab, s, cut)
}

/// Whether the scene keeps an early card where it stood at a resize; and
/// whether it lays it out from a plan.
fn kept(lab: &Lab) -> (bool, bool) {
    let a = lab.scene.ahead.as_ref().expect("a card ahead");
    (a.kept.is_some(), a.plan.is_some())
}

#[test]
fn an_early_card_stays_where_it_stood_until_the_agent_draws_its_new_screen() {
    let (mut lab, before, cut) = resized_ahead();
    let t = lab.now + 45 * MS;
    for k in 0..3 {
        let s = lab.at(t + 20 * MS * k, &cut);
        assert_eq!((s.held, &s.bands), (false, &before.bands));
        assert_eq!(s.text[..], before.text[..36]);
        // Its wake: no later than the stall. Not at REDRAW after the first
        // look any more (`next <= t + REDRAW` before 07a21b68): nothing the
        // agent has not drawn can change there, and a card given up at that
        // bound would move again at the agent's redraw.
        assert!(s.next.is_some_and(|n| n <= grew(&lab) + MOST), "{k}");
        assert_eq!(kept(&lab), (true, false));
    }
    assert_eq!(lab.scene.notes(), ["early: kept at a resize"]);
    // The agent's screen for the new size: a plan anew, where it ends.
    lab.cursor.0 = INPUT - 4;
    let l = Layout {
        rows: 36,
        ..OPENCODE
    };
    let s = lab.step(&typed(l, N)[34]);
    assert_eq!((s.held, s.bands.len(), s.bands[0].3), (false, 1, 9));
    assert_eq!(kept(&lab), (false, true));
    assert!(lab.scene.notes().is_empty());
}

/// The agent moves the block on its old screen, its rows scrolling there
/// as for the old size: the card stays, as it would move again at the
/// agent's redraw. On a screen with its box at the new size's foot, the
/// agent's own for it, a block moved lays the card out from that screen
/// (before, a move on the old screen did too).
#[test]
fn an_early_card_kept_at_a_resize_moves_when_the_agent_moves_the_block_on_its_new_screen() {
    let (mut lab, before, cut) = resized_ahead();
    let s = lab.step(&cut);
    assert_eq!((&s.bands, kept(&lab)), (&before.bands, (true, false)));
    // The agent's cut screen, everything a row higher.
    let mut up = cut[1..].to_vec();
    up.push(String::new());
    let s = lab.step(&up);
    assert_eq!((&s.bands, kept(&lab)), (&before.bands, (true, false)));
    assert_eq!(s.text[..], before.text[..36]);
    // Its screen for 36 rows, the conversation a row higher than it draws
    // it, over two blank rows: no plan, the box at the foot.
    lab.cursor.0 = INPUT - 4;
    let l = Layout {
        rows: 36,
        ..OPENCODE
    };
    let new = &typed(l, N)[34];
    let mut moved = new[1..30].to_vec();
    moved.extend([String::new(), String::new()]);
    moved.extend_from_slice(&new[31..]);
    let s = lab.step(&moved);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    assert_eq!(kept(&lab), (false, false));
    assert!(lab.scene.ahead.as_ref().is_some_and(|a| a.loose));
}

/// The agent's cut screen with the block's row `n` typed under the row
/// before it, where it stands: the agent types on its old screen.
fn typed_on(cut: &[String], n: u16) -> Vec<String> {
    let mut out = cut.to_vec();
    let before = format!("{:02}/{N:02}]", n - 1);
    let y = out
        .iter()
        .position(|l| l.contains(&before))
        .expect("its row")
        + 1;
    out[y] = format!("  [tile:a1b2c3 {n:02}/{N:02}]");
    out
}

/// A card kept at a resize while the agent draws nothing stays, however
/// long: moved at a bound, it would move again at the agent's redraw. Nor
/// do the agent's rows on its old screen move it, under [`REDRAW`] or past
/// it: they tell nothing of where the block ends at the new size (before,
/// a row past [`REDRAW`] laid the card out from the old screen, and the
/// redraw moved it again). It moves once, at the agent's redraw.
#[test]
fn an_early_card_is_kept_at_a_resize_while_the_agent_types_on_its_old_screen() {
    let (mut lab, before, cut) = resized_ahead();
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &cut);
    assert_eq!((s.bands, kept(&lab)), (before.bands.clone(), (true, false)));
    // A row on the old screen under the bound, then nothing: no wake at the
    // bound, and the card stays.
    let on = typed_on(&cut, 11);
    for at in [100 * MS, REDRAW - MS, REDRAW, 3 * REDRAW] {
        let s = lab.at(t + at, &on);
        assert_eq!(s.text[..], before.text[..36], "{at:?}");
        assert!(s.next.is_some_and(|n| n > t + REDRAW), "{at:?}");
        assert_eq!(kept(&lab), (true, false), "{at:?}");
    }
    // The next row on it, past the bound: the card stays, and wakes by the
    // stall.
    let s = lab.at(t + 3 * REDRAW + MS, &typed_on(&on, 12));
    assert_eq!(s.text[..], before.text[..36]);
    assert!(s.next.is_some_and(|n| n <= grew(&lab) + MOST));
    assert_eq!(kept(&lab), (true, false));
    // The agent's screen for the new size: a plan, where the block ends.
    lab.cursor.0 = INPUT - 4;
    let l = Layout {
        rows: 36,
        ..OPENCODE
    };
    let s = lab.at(t + 3 * REDRAW + 40 * MS, &typed(l, N)[34]);
    assert_eq!((s.held, s.bands.len(), s.bands[0].3), (false, 1, 9));
    assert_eq!(kept(&lab), (false, true));
}

/// A window one to four rows taller: the agent's old screen, its box on
/// the row it stood on at the resize over the blank rows the window grew
/// by, has the box at the foot for all a region can tell (up to four rows
/// may stand under a box). It is the old screen all the same: rows the
/// agent types there, under [`REDRAW`] or past it, tell nothing of where
/// the block ends at the new size, so the card stays where it stood and
/// moves once, at the agent's redraw for the new size, and not again as
/// the block grows there (before, a row past [`REDRAW`] laid the card out
/// from the old screen, and the redraw moved it again; with one row, a plan
/// was made from the old screen at once).
#[test]
fn an_early_card_kept_with_the_box_on_its_row_over_rows_the_window_grew_by_moves_once() {
    let mut cases = Vec::new();
    for said in [4, 20, 80] {
        for by in 1..=4u16 {
            let l = Layout { said, ..OPENCODE };
            let taller = |s: &[String]| {
                let mut out = s.to_vec();
                out.resize(s.len() + usize::from(by), String::new());
                out
            };
            let mut lab = Lab::new(40, 60);
            lab.scene.early(When::ByDefault);
            lab.cursor = (INPUT, true);
            let (all, before) = half(&mut lab, l, 5 + 30);
            assert_eq!((before.held, before.bands.len()), (false, 1));
            lab.scene.resized();
            lab.rows = 40 + by;
            let t = lab.now + 45 * MS;
            // Rows 10 to 12 on the old screen, the last two past REDRAW.
            let mut old = Vec::new();
            for (i, after) in [(34, Duration::ZERO), (37, REDRAW + MS), (40, 3 * REDRAW)] {
                let s = lab.at(t + after, &taller(&all[i]));
                old.push((s.text[..40] == before.text[..], s.bands, kept(&lab)));
            }
            // The agent's screen for the new size, and the block growing on
            // there.
            lab.cursor.0 = INPUT + by;
            let new = typed(Layout { rows: 40 + by, ..l }, N);
            let mut drawn = Vec::new();
            for (i, after) in [(40, 40 * MS), (43, 85 * MS), (46, 130 * MS)] {
                let s = lab.at(t + 3 * REDRAW + after, &new[i]);
                drawn.push((s.held, s.bands, kept(&lab)));
            }
            cases.push((
                format!("said {said}, {by} rows taller"),
                before.bands,
                old,
                drawn,
            ));
        }
    }
    // Where the card shows: where it stood, then where the block ends on
    // the agent's new screen, once.
    let moved: Vec<_> = cases
        .iter()
        .filter(|(_, before, old, drawn)| {
            let stood = old.iter().all(|(same, b, _)| *same && b == before);
            let once = drawn
                .iter()
                .all(|(held, b, _)| !held && b.len() == 1 && *b == drawn[0].1);
            !(stood && once)
        })
        .map(|(at, before, old, drawn)| {
            let old: Vec<_> = old.iter().map(|(same, b, _)| (same, b)).collect();
            let drawn: Vec<_> = drawn.iter().map(|(_, b, _)| b).collect();
            format!("{at}: {before:?} then {old:?} then {drawn:?}")
        })
        .collect();
    assert!(moved.is_empty(), "{moved:#?}");
    // Kept at the resize till the agent's drawing, then laid out from it:
    // by a plan, but where the room over its box is two rows (said 20, a
    // row taller), which the plan refuses as the gap a harness may keep.
    for (at, _, old, drawn) in &cases {
        assert!(old.iter().all(|o| o.2 == (true, false)), "{at}: {old:?}");
        let plan = at != "said 20, 1 rows taller";
        assert!(
            drawn.iter().all(|d| d.2 == (false, plan)),
            "{at}: {drawn:?}"
        );
    }
}

/// The states of [`typed`]'s reply where each line said is 55 characters
/// long, as the agent draws them `cols` columns wide: on two rows each
/// where they do not fit.
fn typed_wide(l: Layout, n: u16, cols: usize) -> Vec<Vec<String>> {
    let said = (1..=l.said)
        .map(|i| format!("  line {i:03} {}", "x".repeat(44)))
        .collect();
    reply(l, n, said, cols)
}

/// A window narrower and as tall: the agent's old screen, its rows cut at
/// the new width, has its box on the row it stood on, as the agent's
/// drawing for the new width has. The card stays where it stood until that
/// drawing is told, here by the block it moves down as the lines over it
/// wrap, and then moves once, whole, to where the block ends there; not
/// again as the block grows (before, a plan and the agent's view of the
/// block were read from the old screen at once, so the drawing read as the
/// view scrolled: the card was cut to its typed rows and rose with each).
/// A row typed on the old screen past [`REDRAW`] lays the card out from it,
/// where it stood; the drawing then, with no wheel nor key since the
/// resize, is no scroll either, nor when the pointer moved over the
/// agent's rows with no button, or the terminal's focus came back.
#[test]
fn an_early_card_kept_at_a_narrower_window_moves_once_whole_at_the_agent_s_drawing() {
    let mut cases = Vec::new();
    let ways = [
        (50, false, false),
        (40, false, false),
        (50, true, false),
        (50, true, true),
    ];
    for (said, cols, late, hover) in [12, 20]
        .into_iter()
        .flat_map(|said| ways.map(|(c, l, h)| (said, c, l, h)))
    {
        let l = Layout { said, ..OPENCODE };
        let all = typed_wide(l, N, 60);
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        lab.cursor = (INPUT, true);
        let mut before = None;
        for screen in &all[..35] {
            before = Some(lab.step(screen));
        }
        let before = before.expect("a frame");
        assert_eq!((before.held, before.bands.len()), (false, 1));
        lab.scene.resized();
        (lab.cols, lab.edge) = (cols, cols);
        let cut = |s: &[String]| -> Vec<String> {
            s.iter()
                .map(|r| r.chars().take(usize::from(cols)).collect())
                .collect()
        };
        // Rows 10 and 11 on the old screen, 11 past REDRAW when late:
        // then the card is laid out from that screen, where it stood.
        let t = lab.now + 45 * MS;
        let eleven = if late { REDRAW + MS } else { 100 * MS };
        let mut old = Vec::new();
        for (i, after) in [(34, Duration::ZERO), (37, eleven)] {
            let s = lab.at(t + after, &cut(&all[i]));
            old.push((s.bands, kept(&lab)));
        }
        if hover {
            // The pointer moved over the agent's rows with no button, and
            // the terminal's focus came back: neither scrolls its view.
            for report in [&b"\x1b[<35;10;5M"[..], b"\x1b[I"] {
                lab.scene.sent(report);
            }
        }
        // The agent's screen for the new width, and the block growing
        // on there.
        let new = typed_wide(l, N, usize::from(cols));
        let mut drawn = Vec::new();
        for (i, after) in [(37, 50 * MS), (40, 95 * MS), (43, 140 * MS)] {
            let s = lab.at(t + eleven + after, &new[i]);
            drawn.push((s.held, s.bands, kept(&lab)));
        }
        let late = if late { ", row 11 past REDRAW" } else { "" };
        let hover = if hover { ", hovered" } else { "" };
        cases.push((
            format!("said {said}, {cols} columns{hover}{late}"),
            before.bands,
            old,
            drawn,
        ));
    }
    // Where the card shows: where it stood, then whole where the block
    // ends on the agent's new screen, once.
    let moved: Vec<_> = cases
        .iter()
        .filter(|(_, before, old, drawn)| {
            let stood = old.iter().all(|(b, _)| b == before);
            let whole = drawn[0].1.first().is_some_and(|b| b.2 == N);
            let once = drawn
                .iter()
                .all(|(held, b, _)| !held && b.len() == 1 && *b == drawn[0].1);
            !(stood && whole && once)
        })
        .map(|(at, before, old, drawn)| {
            let old: Vec<_> = old.iter().map(|(b, _)| b).collect();
            let drawn: Vec<_> = drawn.iter().map(|(_, b, _)| b).collect();
            format!("{at}: {before:?} then {old:?} then {drawn:?}")
        })
        .collect();
    assert!(moved.is_empty(), "{moved:#?}");
    // Kept at the resize till the agent's drawing, or till a row past
    // REDRAW on the old screen; then a plan from the drawing.
    for (at, _, old, drawn) in &cases {
        let late = at.ends_with("REDRAW");
        assert_eq!((old[0].1, old[1].1.0), ((true, false), !late), "{at}");
        assert!(
            drawn.iter().all(|d| d.2 == (false, true)),
            "{at}: {drawn:?}"
        );
    }
}

/// A window too small for its region to be told: the agent's screen drawn
/// for 8 rows is no old one, though no region is read from it. The block
/// moved on it lays the card out from it, as on any screen with its box at
/// the foot; kept until the stall, the card would show none of the agent's
/// rows.
#[test]
fn an_early_card_kept_at_a_resize_to_a_small_screen_is_laid_out_from_it() {
    let small = Layout {
        rows: 8,
        ..OPENCODE
    };
    let all = typed(small, N);
    let (mut lab, before, _) = resized_ahead();
    (lab.rows, lab.cursor.0) = (8, 4);
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &all[34]);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    assert_ne!(s.bands, before.bands);
    assert_eq!(kept(&lab), (false, false));
    assert!(lab.scene.ahead.as_ref().is_some_and(|a| a.loose));
    // Its rows go on showing as it types them.
    let s = lab.at(t + REDRAW + MS, &all[37]);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    assert!(!kept(&lab).0);
}

/// When the block of the card shown ahead last grew: the stall rule gives
/// it up [`MOST`] after that.
fn grew(lab: &Lab) -> Duration {
    lab.scene.ahead.as_ref().expect("a card ahead").grew
}

/// A card kept at a resize while the agent draws nothing is not kept for
/// ever: each frame of it wakes no later than the stall ([`MOST`] after the
/// block last grew), and there the block is given up as any stalled one.
#[test]
fn an_early_card_kept_at_a_resize_is_given_up_at_the_stall_while_the_agent_draws_nothing() {
    let (mut lab, before, cut) = resized_ahead();
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &cut);
    assert_eq!(kept(&lab), (true, false));
    let grew = grew(&lab);
    assert!(grew < t && s.next.is_some_and(|n| n <= grew + MOST));
    for at in [REDRAW, 3 * REDRAW, grew + MOST - t - MS] {
        let s = lab.at(t + at, &cut);
        assert_eq!(s.text[..], before.text[..36], "{at:?}");
        assert!(
            s.next.is_some_and(|n| n <= grew + MOST),
            "{at:?}: {:?}",
            s.next
        );
        assert_eq!(kept(&lab), (true, false), "{at:?}");
    }
    assert_eq!(lab.scene.notes(), ["early: kept at a resize"]);
    let s = lab.at(grew + MOST, &cut);
    assert_eq!(lab.scene.notes(), ["early: stalled"]);
    assert!(lab.scene.ahead.is_none(), "{:?}", s.bands);
}

/// The window grows and the agent draws nothing for it: its 16-row screen
/// stands over blank rows, and the card shown ahead puts the agent's box
/// lower, with room over it for the block's rows to come. A resize word that
/// changes no size keeps that layout ([`Scene::keep_place`]). When the block
/// stalls, the whole box stays on the row the room put it on, the cursor in
/// it: `OpenCode`'s, and Pi's, whose input row between its rules is blank.
#[test]
fn a_box_put_lower_after_a_resize_stays_there_when_the_block_stalls() {
    let opencode = ["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", "spin 1"].map(String::from);
    let rule = "─".repeat(60);
    let pi = [&rule, "", &rule, "~/work", "0.1%"].map(String::from);
    for (name, foot) in [("OpenCode", opencode), ("Pi", pi)] {
        for when in [When::ByDefault, When::Always] {
            let at = format!("{name}, {when:?}");
            // The agent's screen with `k` rows of a 6-row block typed.
            let draw = |k: usize| {
                let mut s = vec!["  line 1".to_owned(), "  Here is the chart.".to_owned()];
                if k > 0 {
                    s.push("  ```tiles".into());
                }
                s.extend((1..k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
                s.resize(11, String::new());
                s.extend(foot.iter().cloned());
                s
            };
            // The screen row of the box's first row, and the cursor.
            let boxed = |s: &Shown| {
                let top = (0..s.text.len()).find(|y| s.text[*y..].starts_with(&foot));
                (top, s.cursor)
            };
            let mut lab = Lab::new(16, 60);
            lab.card_rows = 6;
            lab.scene.early(when);
            lab.cursor = (12, true);
            lab.step(&draw(0));
            lab.scene.resized();
            lab.rows = 22;
            let mut s = lab.step(&draw(1));
            for k in 2..=3 {
                s = lab.step(&draw(k));
            }
            assert_eq!(s.bands.len(), 1, "{at}: {s:#?}");
            let (top, cursor) = boxed(&s);
            let top = top.unwrap_or_else(|| panic!("{at}: no box in {:#?}", s.text));
            assert!(top > 11, "{at}: the box at {top}, the agent's at 11");
            assert_eq!(cursor, Some(top as u16 + 1), "{at}");
            // A resize word, no size changed.
            lab.scene.resized();
            let s = lab.step(&draw(3));
            assert_eq!(boxed(&s), (Some(top), cursor), "{at}: {:#?}", s.text);
            assert!(
                lab.scene.notes().contains(&"early: kept at a resize"),
                "{at}: {:?}",
                lab.scene.notes()
            );
            let s = lab.at(grew(&lab) + MOST, &draw(3));
            assert!(
                lab.scene.notes().contains(&"early: stalled"),
                "{at}: {:?}",
                lab.scene.notes()
            );
            assert_eq!(boxed(&s), (Some(top), cursor), "{at}: {:#?}", s.text);
        }
    }
}

/// Pi's box, its input row between its rules blank, under a block on a
/// 16-row screen. The window grows twice and says so; the agent draws its
/// screen again for the first size only, so 3 blank rows stand under it.
/// The card shown ahead lays the box out lower, with room over it for the
/// block's rows to come, and keeps the blank input row: the box stays whole
/// and the card stops at its room. When the block stalls, the whole box
/// stands where that room put it, the cursor in its input row.
#[test]
fn pis_box_laid_out_lower_keeps_its_room_at_the_stall() {
    let rule = "─".repeat(58);
    // The agent's screen of `rows` rows, `k` rows of a 6-row block typed.
    let draw = |rows: usize, k: usize| {
        let mut s: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        s.resize(rows - 5, String::new());
        s.extend([rule.as_str(), "", rule.as_str(), "~/work", "0.1%"].map(String::from));
        s
    };
    let work = |s: &Shown| s.text.iter().position(|l| l == "~/work");
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(16, 58);
        lab.card_rows = 6;
        lab.scene.early(when);
        lab.cursor = (12, true);
        lab.step(&draw(16, 0));
        lab.step(&draw(16, 1));
        lab.scene.resized();
        lab.rows = 18;
        lab.step(&draw(16, 1));
        lab.cursor = (14, true);
        lab.step(&draw(18, 1));
        lab.scene.resized();
        lab.rows = 21;
        lab.step(&draw(18, 1));
        let s = lab.step(&draw(18, 2));
        assert_eq!(s.bands.len(), 1, "{when:?}: {s:#?}");
        let at = work(&s).unwrap_or_else(|| panic!("{when:?}: no box in {:#?}", s.text));
        assert!(
            at > 16,
            "{when:?}: the box's line at {at}, the agent's at 16"
        );
        assert_eq!(
            s.text[at - 3..at],
            [rule.clone(), String::new(), rule.clone()],
            "{when:?}: the box whole: {:#?}",
            s.text
        );
        let s = lab.at(grew(&lab) + MOST, &draw(18, 2));
        assert!(
            lab.scene.notes().contains(&"early: stalled"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        assert_eq!(work(&s), Some(at), "{when:?}: {:#?}", s.text);
        assert_eq!(
            s.text[at - 3..at],
            [rule.clone(), String::new(), rule.clone()],
            "{when:?}: {:#?}",
            s.text
        );
        assert_eq!(s.cursor, Some(at as u16 - 2), "{when:?}");
    }
}

/// Pi's box laid out lower, whole, as above; then a resize word that changes
/// no size keeps that layout ([`Scene::keep_place`]). The kept layout shows
/// the box's rule under its blank input row where the agent has it, so the
/// room stays: at the stall the whole box stands where the layout put it.
#[test]
fn pis_box_kept_at_a_resize_keeps_its_room_at_the_stall() {
    let rule = "─".repeat(58);
    // The agent's screen of `rows` rows, `k` rows of a 6-row block typed.
    let draw = |rows: usize, k: usize| {
        let mut s: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        s.resize(rows - 5, String::new());
        s.extend([rule.as_str(), "", rule.as_str(), "~/work", "0.1%"].map(String::from));
        s
    };
    let work = |s: &Shown| s.text.iter().position(|l| l == "~/work");
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(16, 58);
        lab.card_rows = 6;
        lab.scene.early(when);
        lab.cursor = (12, true);
        lab.step(&draw(16, 0));
        lab.step(&draw(16, 1));
        lab.scene.resized();
        lab.rows = 18;
        lab.step(&draw(16, 1));
        lab.cursor = (14, true);
        lab.step(&draw(18, 1));
        lab.scene.resized();
        lab.rows = 21;
        lab.step(&draw(18, 1));
        let s = lab.step(&draw(18, 2));
        let at = work(&s).unwrap_or_else(|| panic!("{when:?}: no box in {:#?}", s.text));
        let whole = [rule.clone(), String::new(), rule.clone()];
        assert_eq!(s.text[at - 3..at], whole, "{when:?}: the box whole");
        // A resize word, no size changed.
        lab.scene.resized();
        let s = lab.step(&draw(18, 2));
        assert_eq!(work(&s), Some(at), "{when:?}: {:#?}", s.text);
        assert_eq!(s.text[at - 3..at], whole, "{when:?}: {:#?}", s.text);
        assert!(
            lab.scene.notes().contains(&"early: kept at a resize"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        let s = lab.at(grew(&lab) + MOST, &draw(18, 2));
        assert!(
            lab.scene.notes().contains(&"early: stalled"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        assert_eq!(work(&s), Some(at), "{when:?}: {:#?}", s.text);
        assert_eq!(
            s.text[at - 3..at],
            [rule.clone(), String::new(), rule.clone()],
            "{when:?}: {:#?}",
            s.text
        );
        assert_eq!(s.cursor, Some(at as u16 - 2), "{when:?}");
    }
}

/// `OpenCode`'s box put lower by the card shown ahead, and that layout kept
/// at a resize word that changes no size. The agent then draws its box a
/// row lower: where the kept layout shows the box's new first row, it shows
/// another row of the box. The room is not kept for it, so at the stall the
/// box stands where the agent has it, not on a row it stood on nowhere.
#[test]
fn a_box_the_agent_moves_under_a_kept_layout_stands_where_the_agent_has_it_at_the_stall() {
    let foot = ["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", "spin 1"].map(String::from);
    // The agent's screen with `k` rows of a 6-row block typed, its box's
    // first row on row `at`.
    let draw = |k: usize, at: usize| {
        let mut s = vec!["  line 1".to_owned(), "  Here is the chart.".to_owned()];
        if k > 0 {
            s.push("  ```tiles".into());
        }
        s.extend((1..k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        s.resize(at, String::new());
        s.extend(foot.iter().cloned());
        s
    };
    let boxed = |s: &Shown| (0..s.text.len()).find(|y| s.text[*y..].starts_with(&foot));
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(16, 60);
        lab.card_rows = 6;
        lab.scene.early(when);
        lab.cursor = (12, true);
        lab.step(&draw(0, 11));
        lab.scene.resized();
        lab.rows = 22;
        let mut s = lab.step(&draw(1, 11));
        for k in 2..=3 {
            s = lab.step(&draw(k, 11));
        }
        let top = boxed(&s).unwrap_or_else(|| panic!("{when:?}: no box in {:#?}", s.text));
        assert!(top > 12, "{when:?}: the box at {top}, the agent's at 11");
        // A resize word, no size changed; the layout is kept.
        lab.scene.resized();
        lab.step(&draw(3, 11));
        // The agent's box a row lower.
        lab.cursor = (13, true);
        let s = lab.step(&draw(3, 12));
        assert_eq!(boxed(&s), Some(top), "{when:?}: {:#?}", s.text);
        assert!(
            lab.scene.notes().contains(&"early: kept at a resize"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        let s = lab.at(grew(&lab) + MOST, &draw(3, 12));
        assert!(
            lab.scene.notes().contains(&"early: stalled"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        assert_eq!(boxed(&s), Some(12), "{when:?}: {:#?}", s.text);
        assert_eq!(s.cursor, Some(13), "{when:?}");
    }
}

/// Pi's box under a block on a 16-row screen 58 columns wide, its rules
/// wider than that, cards shown ahead by default. The window grows to 19
/// rows and says so; the agent draws nothing for it, so 3 blank rows stand
/// under its screen. A row typed shows the card ahead, which lays the box out
/// lower, at the foot, with room over it for the block's rows to come. The
/// window then reports a width of 60 columns once or twice. The agent draws
/// nothing more. The kept layout still shows 58 columns of each rule, while
/// the window now shows all 60 on the agent's screen.
/// When the block stalls, the whole box stands where that room put it, the
/// cursor in it.
#[test]
fn pis_box_kept_through_a_wider_window_keeps_its_room_at_the_stall() {
    check_pi_box_after_width_reports(1);
    check_pi_box_after_width_reports(2);
}

fn check_pi_box_after_width_reports(reports: u16) {
    let rule = "─".repeat(60);
    // The agent's 16-row screen cut at `cols`: `k` rows of a 6-row block
    // typed, and `part` characters of the next.
    let draw = |cols: usize, k: u16, part: usize| {
        let mut talk: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
        talk.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        if part > 0 {
            talk.push(format!("  [tile:a1b2c3 {:02}/06]", k + 1)[..part].to_owned());
        }
        let mut s = talk[talk.len() - 10..].to_vec();
        s.extend(["", &rule, "", &rule, "~/work", "0.1%"].map(String::from));
        s.iter()
            .map(|l| l.chars().take(cols).collect())
            .collect::<Vec<String>>()
    };
    let work = |s: &Shown| s.text.iter().position(|l| l == "~/work");
    let mut lab = Lab::new(16, 58);
    lab.card_rows = 6;
    lab.scene.early(When::ByDefault);
    lab.cursor = (12, true);
    for part in [1, 2, 3, 4, 5, 15] {
        lab.step(&draw(58, 0, part));
    }
    lab.step(&draw(58, 1, 6));
    lab.step(&draw(58, 1, 20));
    lab.scene.resized();
    lab.rows = 19;
    lab.step(&draw(58, 1, 20));
    let s = lab.step(&draw(58, 2, 0));
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    let at = work(&s).unwrap_or_else(|| panic!("no box in {:#?}", s.text));
    assert!(at > 14, "the box's line at {at}, the agent's at 14");
    (lab.cols, lab.edge) = (60, 60);
    for report in 1..=reports {
        lab.scene.resized();
        let s = lab.step(&draw(60, 2, 0));
        assert!(
            lab.scene.notes().contains(&"early: kept at a resize"),
            "report {report} of {reports}: {:?}",
            lab.scene.notes()
        );
        assert_eq!(
            work(&s),
            Some(at),
            "report {report} of {reports}: {:#?}",
            s.text
        );
    }
    let s = lab.at(grew(&lab) + MOST, &draw(60, 2, 0));
    assert!(
        lab.scene.notes().contains(&"early: stalled"),
        "{reports} reports: {:?}",
        lab.scene.notes()
    );
    assert_eq!(work(&s), Some(at), "{reports} reports: {:#?}", s.text);
    assert_eq!(
        s.text[at - 3..at],
        [rule.clone(), String::new(), rule.clone()],
        "{reports} reports: {:#?}",
        s.text
    );
    assert_eq!(s.cursor, Some(at as u16 - 2), "{reports} reports");
}

/// `OpenCode`'s box under a block on a 16-row screen, cards shown ahead by
/// default. The window grows to 23 rows and says so before the block begins;
/// the agent draws nothing for it, so 7 blank rows stand under its screen.
/// Rows typed show the card ahead, which lays the box out lower, with room
/// over it for the block's rows to come. The window then shrinks to 20 rows,
/// with a word or without, and the agent draws nothing more: the layout kept
/// at that resize shows the box where it was, under a 10-row card cut at the
/// screen's foot. When the block stalls, the box stays on the row that room
/// put it on, the cursor in it, cut there as before; until the agent draws
/// its screen for the new size, where it moves once, to the agent's row.
#[test]
fn opencodes_box_kept_through_a_shrink_keeps_its_room_at_the_stall() {
    for (n, said) in [(6, false), (10, true)] {
        let at = format!("{n} rows, said: {said}");
        // The agent's screen of `rows` rows with the reply typed `typed`
        // characters on.
        let sized = |rows: usize, typed: usize| {
            let reply = (1..=n)
                .map(|r| format!("  [tile:a1b2c3 {r:02}/{n:02}]"))
                .collect::<Vec<_>>()
                .concat();
            let mut talk = vec!["  line 1".to_owned()];
            talk.extend(
                reply.as_bytes()[..typed]
                    .chunks(21)
                    .map(|c| String::from_utf8_lossy(c).into_owned()),
            );
            let mut s = talk[talk.len().saturating_sub(rows - 6)..].to_vec();
            s.resize(rows - 5, String::new());
            s.extend(["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", "spin 2"].map(String::from));
            s
        };
        let draw = |typed: usize| sized(16, typed);
        let boxed = |s: &Shown| s.text.iter().position(|l| l == "  ┃ + box");
        let mut lab = Lab::new(16, 58);
        lab.card_rows = n;
        lab.scene.early(When::ByDefault);
        lab.cursor = (12, true);
        lab.step(&draw(0));
        lab.scene.resized();
        lab.rows = 23;
        lab.step(&draw(0));
        let s = lab.step(&draw(60));
        assert_eq!(s.bands.len(), 1, "{at}: {s:#?}");
        let row = boxed(&s).unwrap_or_else(|| panic!("{at}: no box in {:#?}", s.text));
        assert!(row > 12, "{at}: the box at {row}, the agent's at 12");
        assert_eq!(s.cursor, Some(row as u16), "{at}");
        if said {
            lab.scene.resized();
        }
        lab.rows = 20;
        let s = lab.step(&draw(60));
        assert!(
            lab.scene.notes().contains(&"early: kept at a resize"),
            "{at}: {:?}",
            lab.scene.notes()
        );
        let kept = (boxed(&s), s.cursor, s.text[row - 1].clone());
        assert_eq!(
            kept,
            (Some(row), Some(row as u16), "  ┃".to_owned()),
            "{at}: {:#?}",
            s.text
        );
        let s = lab.at(grew(&lab) + MOST, &draw(60));
        assert!(
            lab.scene.notes().contains(&"early: stalled"),
            "{at}: {:?}",
            lab.scene.notes()
        );
        let stalled = (boxed(&s), s.cursor, s.text[row - 1].clone());
        assert_eq!(stalled, kept, "{at}: {:#?}", s.text);
        lab.cursor = (16, true);
        let s = lab.step(&sized(20, 60));
        assert_eq!(
            (boxed(&s), s.cursor),
            (Some(16), Some(16)),
            "{at}: {:#?}",
            s.text
        );
        assert!(lab.scene.room.is_none(), "{at}");
    }
}

/// `OpenCode`'s box under a block on a 16-row screen, cards shown ahead by
/// default. The window grows to 23 rows and says so before the block begins;
/// the agent draws nothing for it. Rows typed show a 5-row card ahead, which
/// lays the box out lower, with room over it for the block's rows to come.
/// The window then shrinks to 14 rows and says so, which cuts the agent's
/// old screen at its box's foot: no blank row stands under it. When the
/// block stalls, the box stays on the row that room put it on, cut there.
/// The agent then draws its screen for 14 rows, its box at the foot with no
/// blank row under it either: the box moves once, to the agent's row, whole.
#[test]
fn opencodes_box_cut_by_a_shrink_moves_to_the_agents_redraw_after_the_stall() {
    let n = 5;
    // The agent's screen of `rows` rows with the reply typed `typed`
    // characters on.
    let sized = |rows: usize, typed: usize| {
        let reply = (1..=n)
            .map(|r| format!("  [tile:a1b2c3 {r:02}/{n:02}]"))
            .collect::<Vec<_>>()
            .concat();
        let mut talk = vec!["  line 1".to_owned()];
        talk.extend(
            reply.as_bytes()[..typed]
                .chunks(21)
                .map(|c| String::from_utf8_lossy(c).into_owned()),
        );
        let mut s = talk[talk.len().saturating_sub(rows - 6)..].to_vec();
        s.resize(rows - 5, String::new());
        s.extend(["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀", "spin 2"].map(String::from));
        s
    };
    let draw = |typed: usize| sized(16, typed);
    let boxed = |s: &Shown| s.text.iter().position(|l| l == "  ┃ + box");
    let mut lab = Lab::new(16, 58);
    lab.card_rows = n;
    lab.scene.early(When::ByDefault);
    lab.cursor = (12, true);
    lab.step(&draw(0));
    lab.scene.resized();
    lab.rows = 23;
    lab.step(&draw(0));
    let s = lab.step(&draw(60));
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    let row = boxed(&s).unwrap_or_else(|| panic!("no box in {:#?}", s.text));
    assert_eq!(row, 14, "{:#?}", s.text);
    lab.scene.resized();
    lab.rows = 14;
    // The agent's old screen, its last rows cut: the box's top rows at the
    // foot, no blank row under them.
    let s = lab.step(&draw(60)[..14]);
    assert!(
        lab.scene.notes().contains(&"early: kept at a resize"),
        "{:?}",
        lab.scene.notes()
    );
    let kept = (boxed(&s), s.text[row - 1].clone());
    assert_eq!(kept, (None, "  ┃".to_owned()), "{:#?}", s.text);
    let s = lab.at(grew(&lab) + MOST, &draw(60)[..14]);
    assert!(
        lab.scene.notes().contains(&"early: stalled"),
        "{:?}",
        lab.scene.notes()
    );
    assert_eq!((boxed(&s), s.text[row - 1].clone()), kept, "{:#?}", s.text);
    // Its drawing for 14 rows: the box at the foot, its input row on 10.
    lab.cursor = (10, true);
    let s = lab.step(&sized(14, 60));
    assert_eq!((boxed(&s), s.cursor), (Some(10), Some(10)), "{:#?}", s.text);
    assert!(lab.scene.room.is_none());
}

/// `OpenCode`'s screen of `rows` rows over a block of `n` rows, as in
/// [`opencodes_box_cut_by_a_shrink_moves_to_the_agents_redraw_after_the_stall`]:
/// the reply typed `typed` characters on, `input` in its input row, and
/// `spin` in the working row under its box.
fn opencode_cut(n: u16, rows: usize, typed: usize, input: &str, spin: &str) -> Vec<String> {
    let reply = (1..=n)
        .map(|r| format!("  [tile:a1b2c3 {r:02}/{n:02}]"))
        .collect::<Vec<_>>()
        .concat();
    let mut talk = vec!["  line 1".to_owned()];
    talk.extend(
        reply.as_bytes()[..typed]
            .chunks(21)
            .map(|c| String::from_utf8_lossy(c).into_owned()),
    );
    let mut s = talk[talk.len().saturating_sub(rows - 6)..].to_vec();
    s.resize(rows - 5, String::new());
    s.extend([
        "  ┃".to_owned(),
        format!("  ┃ {input}"),
        "  ┃".to_owned(),
        "  ╹▀▀▀▀▀▀▀".to_owned(),
        spin.to_owned(),
    ]);
    s
}

/// [`opencodes_box_cut_by_a_shrink_moves_to_the_agents_redraw_after_the_stall`]
/// up to its stall: the window grows from 16 rows to 23, a 5-row card is
/// shown ahead, then the window shrinks to 14 rows, which cuts the agent's
/// old screen at its box's foot. Its input row and the cursor are out of
/// view, and the room is kept for a box cut at the foot.
fn opencodes_box_cut_at_the_stall() -> Lab {
    let mut lab = Lab::new(16, 58);
    lab.card_rows = 5;
    lab.scene.early(When::ByDefault);
    // The input row, where the agent keeps the cursor.
    lab.cursor = (12, true);
    let draw = |typed: usize| opencode_cut(5, 16, typed, "+ box", "spin 2");
    lab.step(&draw(0));
    lab.scene.resized();
    lab.rows = 23;
    lab.step(&draw(0));
    let s = lab.step(&draw(60));
    assert_eq!(s.bands.len(), 1, "{s:#?}");
    lab.scene.resized();
    lab.rows = 14;
    lab.step(&draw(60)[..14]);
    let s = lab.at(grew(&lab) + MOST, &draw(60)[..14]);
    assert!(
        lab.scene.notes().contains(&"early: stalled"),
        "{:?}",
        lab.scene.notes()
    );
    // The stall moves nothing: the box stays cut where the room put it.
    assert_eq!(
        (typed_row(&s, "+ box"), s.cursor),
        (None, None),
        "{:#?}",
        s.text
    );
    assert!(lab.scene.room.as_ref().is_some_and(|r| r.under.is_some()));
    lab
}

/// The row that shows `OpenCode`'s input row with `input` in it.
fn typed_row(s: &Shown, input: &str) -> Option<usize> {
    s.text.iter().position(|l| *l == format!("  ┃ {input}"))
}

/// As [`opencodes_box_cut_by_a_shrink_moves_to_the_agents_redraw_after_the_stall`],
/// but after the stall the agent draws nothing for 14 rows: the person
/// types, and the agent echoes each key in its input row on its old screen.
/// The stall keeps the box cut where the room put it, its input row out of
/// view; the first key echoed moves the box once, to the agent's row, so the
/// input row and the cursor show while the person types.
#[test]
fn a_key_echoed_under_a_box_cut_by_a_shrink_moves_it_to_the_agents_row() {
    let mut lab = opencodes_box_cut_at_the_stall();
    let draw = |input: &str| opencode_cut(5, 16, 60, input, "spin 2")[..14].to_vec();
    for input in ["+ boxh", "+ boxhi", "+ boxhi there"] {
        lab.scene.touched(lab.now + 10 * MS);
        let s = lab.step(&draw(input));
        assert_eq!(
            (typed_row(&s, input), s.cursor),
            (Some(12), Some(12)),
            "{input}: {:#?}",
            s.text
        );
        assert!(lab.scene.room.is_none(), "{input}");
    }
    let s = lab.at(lab.now + 10 * MOST, &draw("+ boxhi there"));
    assert_eq!(
        (typed_row(&s, "+ boxhi there"), s.cursor),
        (Some(12), Some(12)),
        "{:#?}",
        s.text
    );
}

/// As [`a_key_echoed_under_a_box_cut_by_a_shrink_moves_it_to_the_agents_row`],
/// but the agent has not echoed the key yet: the key alone moves nothing,
/// and the box stays cut until the echo, which moves it once.
#[test]
fn a_box_cut_by_a_shrink_moves_at_the_keys_echo_not_at_the_key() {
    let mut lab = opencodes_box_cut_at_the_stall();
    let draw = |input: &str| opencode_cut(5, 16, 60, input, "spin 2")[..14].to_vec();
    lab.scene.touched(lab.now + 10 * MS);
    let s = lab.step(&draw("+ box"));
    assert_eq!(
        (typed_row(&s, "+ box"), s.cursor),
        (None, None),
        "{:#?}",
        s.text
    );
    assert!(lab.scene.room.is_some());
    let s = lab.at(lab.now + 2 * MOST, &draw("+ box"));
    assert_eq!(
        (typed_row(&s, "+ box"), s.cursor),
        (None, None),
        "{:#?}",
        s.text
    );
    let s = lab.step(&draw("+ boxh"));
    assert_eq!(
        (typed_row(&s, "+ boxh"), s.cursor),
        (Some(12), Some(12)),
        "{:#?}",
        s.text
    );
    assert!(lab.scene.room.is_none());
}

/// As [`a_key_echoed_under_a_box_cut_by_a_shrink_moves_it_to_the_agents_row`],
/// but nothing comes after the stall: frames of the same screen a second
/// apart for 12 s. The clock alone moves nothing; the box stays cut.
#[test]
fn the_clock_alone_keeps_a_box_cut_by_a_shrink() {
    let mut lab = opencodes_box_cut_at_the_stall();
    let draw = opencode_cut(5, 16, 60, "+ box", "spin 2")[..14].to_vec();
    for k in 1..=12 {
        let s = lab.at(lab.now + 1000 * MS, &draw);
        assert_eq!(
            (typed_row(&s, "+ box"), s.cursor),
            (None, None),
            "clock {k} s: {:#?}",
            s.text
        );
    }
    assert!(lab.scene.room.as_ref().is_some_and(|r| r.under.is_some()));
}

/// `OpenCode`'s box cut at the foot by a shrink to 20 rows, the working row
/// under it still on the agent's grid: as the block stalls, the box stays
/// cut where the room put it. The agent's working row then turns by itself
/// (its spinner), with no key and no drawing for the new size: the box stays
/// cut, as with the clock alone.
#[test]
fn a_box_cut_by_a_shrink_stays_through_the_working_row_turning() {
    let n = 10;
    let mut lab = Lab::new(16, 58);
    lab.card_rows = n;
    lab.scene.early(When::ByDefault);
    lab.cursor = (12, true);
    let draw = |typed: usize, spin: &str| opencode_cut(n, 16, typed, "+ box", spin);
    lab.step(&draw(0, "spin 2"));
    lab.scene.resized();
    lab.rows = 23;
    lab.step(&draw(0, "spin 2"));
    lab.step(&draw(60, "spin 2"));
    lab.scene.resized();
    lab.rows = 20;
    let s = lab.step(&draw(60, "spin 2"));
    let kept = (typed_row(&s, "+ box"), s.cursor);
    let s = lab.at(grew(&lab) + MOST, &draw(60, "spin 2"));
    assert!(
        lab.scene.notes().contains(&"early: stalled"),
        "{:?}",
        lab.scene.notes()
    );
    assert_eq!((typed_row(&s, "+ box"), s.cursor), kept, "{:#?}", s.text);
    assert!(lab.scene.room.as_ref().is_some_and(|r| r.under.is_some()));
    for k in 3..8 {
        let s = lab.step(&draw(60, &format!("spin {k}")));
        assert_eq!(
            (typed_row(&s, "+ box"), s.cursor),
            kept,
            "spin {k}: {:#?}",
            s.text
        );
    }
    assert!(lab.scene.room.is_some());
}

/// Pi's 16-row screen over blank rows, with no resize: the card shown ahead
/// puts its box lower, with room over it for the block's rows to come. When
/// the block stalls, the whole box stays on the row the room put it on, its
/// blank input row between its rules and the cursor in it.
#[test]
fn pis_box_put_lower_stays_whole_when_the_block_stalls() {
    let rule = "─".repeat(60);
    let foot = [rule.as_str(), "", rule.as_str(), "~/work", "0.1%"].map(String::from);
    // The agent's screen with `k` rows of a 6-row block typed.
    let draw = |k: usize| {
        let mut s = vec!["  line 1".to_owned(), "  Here is the chart.".to_owned()];
        if k > 0 {
            s.push("  ```tiles".into());
        }
        s.extend((1..k).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        s.resize(11, String::new());
        s.extend(foot.iter().cloned());
        s
    };
    // The screen row of the box's first row, and the cursor.
    let boxed = |s: &Shown| {
        let top = (0..s.text.len()).find(|y| s.text[*y..].starts_with(&foot));
        (top, s.cursor)
    };
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(22, 60);
        lab.card_rows = 6;
        lab.scene.early(when);
        lab.cursor = (12, true);
        let mut s = lab.step(&draw(0));
        for k in 1..=3 {
            s = lab.step(&draw(k));
        }
        assert_eq!(s.bands.len(), 1, "{when:?}: {s:#?}");
        let (top, cursor) = boxed(&s);
        let top = top.unwrap_or_else(|| panic!("{when:?}: no box in {:#?}", s.text));
        assert!(top > 11, "{when:?}: the box at {top}, the agent's at 11");
        assert_eq!(cursor, Some(top as u16 + 1), "{when:?}");
        let s = lab.at(grew(&lab) + MOST, &draw(3));
        assert!(
            lab.scene.notes().contains(&"early: stalled"),
            "{when:?}: {:?}",
            lab.scene.notes()
        );
        assert_eq!(boxed(&s), (Some(top), cursor), "{when:?}: {:#?}", s.text);
    }
}

/// Pi's block typed to half its third row, its card in its own place over
/// Pi's box at the foot of 28 rows. The window shrinks to 25 rows, which
/// cuts the box's last rows off, grows to 26 and says its size four times
/// more, Pi drawing nothing: the card's layout is kept through each. Pi
/// then draws its screen for 26 rows, its box two rows up, the block where
/// it stood and no row typed. That frame shows Pi's box where Pi has it,
/// the cursor in it, and the card's stall moves neither (before, the kept
/// layout stood until the stall with half a box and the cursor on the old
/// size's row, and the stall's frame, the clock alone on, moved the cursor
/// two rows up).
#[test]
fn a_card_in_its_own_place_kept_at_resizes_shows_pis_box_where_pi_draws_it() {
    let rule = "─".repeat(58);
    // Pi's screen of `rows` rows, the block typed as far as `typed` says.
    let draw = |rows: usize, typed: bool| {
        let mut s: Vec<String> = (1..=10).map(|i| format!("  line {i}")).collect();
        if typed {
            let block = [
                "  [tile:a1b2c3 01/06]",
                "  [tile:a1b2c3 02/06]",
                "  [tile:a1b2c3 03/",
            ];
            s.extend(block.map(String::from));
        }
        s.resize(rows - 5, String::new());
        s.extend([rule.as_str(), "", rule.as_str(), "~/work", "0.1%"].map(String::from));
        s
    };
    // The screen row of the box's first row, and the cursor.
    let boxed = |s: &Shown| {
        let foot = &draw(6, false)[1..];
        let top = (0..s.text.len()).find(|y| s.text[*y..].starts_with(foot));
        (top, s.cursor)
    };
    let mut lab = Lab::new(28, 58);
    lab.card_rows = 6;
    lab.scene.early(When::ByDefault);
    lab.cursor = (24, true);
    lab.at(Duration::ZERO, &draw(28, false));
    let s = lab.at(Duration::ZERO, &draw(28, true));
    assert_eq!((s.bands.len(), boxed(&s)), (1, (Some(23), Some(24))));
    let rise = lab.scene.ahead.as_ref().map(|a| a.rise);
    assert_eq!(rise, Some(Rise::WithAgent), "in its own place");
    // 25 rows, with no word of it: Pi's old screen, cut at the foot.
    let mut old = draw(28, true);
    old.truncate(25);
    lab.rows = 25;
    lab.at(298 * MS, &old);
    // 26 rows: a blank row under it. The window says so, and four times
    // more.
    lab.rows = 26;
    for k in 0..5 {
        lab.scene.resized();
        let s = lab.at((942 + 300 * k) * MS, &old);
        assert_eq!(s.bands.len(), 1, "size report {k}: {:#?}", s.text);
        assert_eq!(kept(&lab), (true, false), "size report {k}");
    }
    // Pi's screen for 26 rows.
    lab.cursor = (22, true);
    let s = lab.at(2500 * MS, &draw(26, true));
    assert_eq!(s.bands.len(), 1, "{:#?}", s.text);
    assert_eq!(boxed(&s), (Some(21), Some(22)), "{:#?}", s.text);
    // The stall, on this frame and none before it: the box and the cursor
    // stay.
    lab.scene.notes();
    let s = lab.at(grew(&lab) + MOST, &draw(26, true));
    let notes = lab.scene.notes();
    assert!(notes.contains(&"early: stalled"), "{notes:?}");
    assert_eq!(boxed(&s), (Some(21), Some(22)), "{:#?}", s.text);
}

/// A second resize before the agent has drawn its screen for the first:
/// its screen is still its old one, cut again, and a row it types there
/// [`REDRAW`] and more after the second resize keeps the card where it
/// stood, as at the first.
#[test]
fn an_early_card_kept_at_two_resizes_stays_while_the_agent_types_on_its_old_screen() {
    let (mut lab, before, cut) = resized_ahead();
    let t = lab.now + 45 * MS;
    lab.at(t, &cut);
    lab.scene.resized();
    (lab.rows, lab.cursor.0) = (38, 37);
    let cut = typed(OPENCODE, N)[34][..38].to_vec();
    lab.at(t + 100 * MS, &cut);
    let s = lab.at(t + 100 * MS + REDRAW + MS, &typed_on(&cut, 11));
    assert_eq!(s.bands, before.bands);
    assert_eq!(s.text[..36], before.text[..36]);
    assert_eq!(kept(&lab), (true, false));
}

/// A card shown ahead from an agent's screen drawn for another size (no
/// plan: its box not at the foot), kept at a resize. The agent then draws
/// its screen for the new size, its box at the foot a row lower than the
/// resize left it, the block where it stood and grown by no row: the frame
/// of that drawing shows the box where the agent has it (before, the box
/// stood where the old size had it until the card's stall, and a frame the
/// clock alone brought moved it then).
#[test]
fn an_early_card_kept_at_a_resize_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    assert!(lab.scene.ahead.as_ref().is_some_and(|a| a.loose));
    lab.scene.resized();
    lab.rows = 41;
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &all[34]);
    assert_eq!((&s.bands, box_row(&s)), (&before.bands, Some(36)));
    assert_eq!(kept(&lab), (true, false));
    // The agent's screen for 41 rows, 110 ms on: the box a row lower.
    let new = typed(Layout { rows: 41, ..l }, N);
    lab.cursor.0 = INPUT + 1;
    let s = lab.at(t + 110 * MS, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(37)));
    assert_eq!(kept(&lab), (false, false));
    // It stays there, through the stall.
    let s = lab.at(t + 300 * MS, &new[34]);
    assert_eq!(box_row(&s), Some(37));
    let s = lab.at(grew(&lab) + MOST, &new[34]);
    assert_eq!(box_row(&s), Some(37));
    assert_eq!(
        lab.scene.notes(),
        ["early: region", "early: kept at a resize", "early: stalled"]
    );
}

/// The same with the block wheeled out of view across the resize and the
/// agent's drawing for the new size: the first look at the new size with the
/// block in view is already that drawing, so the box shows where the agent
/// has it from that frame on (before, it stood where the card's kept layout
/// had it until the card's stall).
#[test]
fn an_early_card_kept_at_a_resize_out_of_view_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    // The person wheels the agent's view up to the sentence before the
    // block, and the window grows a row there.
    let t = lab.now + 45 * MS;
    lab.scene.wheel(t);
    let s = lab.at(t, &all[2]);
    assert_eq!(s.bands.len(), 0);
    lab.scene.resized();
    lab.rows = 41;
    // The agent's screen for 41 rows, the view still up: the box a row lower.
    let new = typed(Layout { rows: 41, ..l }, N);
    lab.cursor.0 = INPUT + 1;
    let s = lab.at(t + 110 * MS, &new[2]);
    assert_eq!((s.bands.len(), box_row(&s)), (0, Some(37)));
    // The wheel back down: the block in view, the box where the agent has it.
    lab.scene.wheel(t + 600 * MS);
    let s = lab.at(t + 600 * MS, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(37)));
    // It stays there, through the stall.
    let s = lab.at(t + 900 * MS, &new[34]);
    assert_eq!(box_row(&s), Some(37));
    let s = lab.at(grew(&lab) + MOST, &new[34]);
    assert_eq!(box_row(&s), Some(37));
}

/// The same with the window grown by more rows than the box may stand over
/// at the foot: the card's layout at the new size leaves the box off the
/// foot, yet it shows it where the kept screen has it, so the agent's
/// drawing for the new size, already there at the wheel back, moves the box
/// at once (before, it stood where the old size had it until the stall).
#[test]
fn an_early_card_kept_at_a_resize_grown_out_of_view_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    // The person wheels the agent's view up to the sentence before the
    // block, and the window grows five rows there.
    let t = lab.now + 45 * MS;
    lab.scene.wheel(t);
    let s = lab.at(t, &all[2]);
    assert_eq!(s.bands.len(), 0);
    lab.scene.resized();
    lab.rows = 47;
    // The agent's screen for 47 rows, the view still up.
    let new = typed(Layout { rows: 47, ..l }, N);
    lab.cursor.0 = INPUT + 7;
    let s = lab.at(t + 110 * MS, &new[2]);
    assert_eq!((s.bands.len(), box_row(&s)), (0, Some(43)));
    // The wheel back down: the block in view, the box where the agent has it.
    lab.scene.wheel(t + 600 * MS);
    let s = lab.at(t + 600 * MS, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(43)));
    // It stays there, through the stall.
    let s = lab.at(t + 900 * MS, &new[34]);
    assert_eq!(box_row(&s), Some(43));
    let s = lab.at(grew(&lab) + MOST, &new[34]);
    assert_eq!(box_row(&s), Some(43));
}

/// A window shrunk where the agent's first look at the new size is already
/// its drawing for it: the box moves up with the agent's at once, as one
/// moved down does (before, the card kept the old screen, its box where the
/// old size had it, until the stall).
#[test]
fn an_early_card_kept_at_a_shrink_already_redrawn_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (_, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    // The window shrinks four rows, and the first look at it is the agent's
    // screen for 38 rows: its box two rows up.
    let t = lab.now + 45 * MS;
    lab.scene.resized();
    lab.rows = 38;
    let new = typed(Layout { rows: 38, ..l }, N);
    lab.cursor.0 = INPUT - 2;
    let s = lab.at(t, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(34)));
    // It stays there, through the stall.
    let s = lab.at(t + 300 * MS, &new[34]);
    assert_eq!(box_row(&s), Some(34));
    let s = lab.at(grew(&lab) + MOST, &new[34]);
    assert_eq!(box_row(&s), Some(34));
}

/// A card kept at a resize through a second size report: the kept layout,
/// grown past the rows its box may stand over, is the new baseline, and the
/// agent's drawing for the new size, already there at the wheel back, moves
/// the box at once (before, it stood where the old size had it until the
/// stall).
#[test]
fn an_early_card_kept_through_a_second_size_report_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    // The window grows five rows: the agent's old screen, blank rows under
    // its box.
    let t = lab.now + 45 * MS;
    lab.scene.resized();
    lab.rows = 47;
    let s = lab.at(t, &all[34]);
    assert_eq!((s.bands.len(), box_row(&s)), (1, Some(36)));
    // The person wheels the view up to the sentence before the block, and
    // the terminal reports the same size again.
    lab.scene.wheel(t + 50 * MS);
    let s = lab.at(t + 50 * MS, &all[2]);
    assert_eq!(s.bands.len(), 0);
    lab.scene.resized();
    // The agent's screen for 47 rows, the view still up.
    let new = typed(Layout { rows: 47, ..l }, N);
    lab.cursor.0 = INPUT + 7;
    let s = lab.at(t + 110 * MS, &new[2]);
    assert_eq!(s.bands.len(), 0);
    // The wheel back down: the block in view, the box where the agent has it.
    lab.scene.wheel(t + 600 * MS);
    let s = lab.at(t + 600 * MS, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(43)));
    let s = lab.at(grew(&lab) + MOST, &new[34]);
    assert_eq!(box_row(&s), Some(43));
}

/// A card kept through a shrink that cuts the box off the agent's old
/// screen, and a second size report at the same size: the kept layout shows
/// no box, so the agent's box at the foot is its drawing for the new size,
/// and it moves the card at once (before, the card stood with no box at all
/// until the stall).
#[test]
fn an_early_card_kept_cut_through_a_second_size_report_shows_the_box_where_the_agent_draws_it() {
    let box_row = |s: &Shown| s.text.iter().position(|r| r == "  ┃ + box");
    let l = Layout {
        said: 4,
        ..OPENCODE
    };
    let mut lab = Lab::new(42, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, before) = half(&mut lab, l, 5 + 30);
    assert_eq!(
        (before.held, before.bands.len(), box_row(&before)),
        (false, 1, Some(36))
    );
    // The window shrinks to 34 rows: the agent's old screen, its box cut off.
    let t = lab.now + 45 * MS;
    lab.scene.resized();
    lab.rows = 34;
    lab.cursor.0 = 33;
    let s = lab.at(t, &all[34][..34]);
    assert_eq!((s.bands.len(), box_row(&s)), (1, None));
    assert_eq!(kept(&lab), (true, false));
    // The terminal reports the same size again, and the agent draws its
    // screen for 34 rows: the box at its foot.
    lab.scene.resized();
    let new = typed(Layout { rows: 34, ..l }, N);
    lab.cursor.0 = INPUT - 6;
    let s = lab.at(t + 110 * MS, &new[34]);
    assert_eq!((s.held, s.bands.len(), box_row(&s)), (false, 1, Some(30)));
    let s = lab.at(t + 400 * MS, &new[34]);
    assert_eq!(box_row(&s), Some(30));
}

/// `OpenCode`'s screen at `rows` rows, and the row of its input.
fn opencode(rows: u16) -> (Layout, u16) {
    (Layout { rows, ..OPENCODE }, rows - 4)
}

/// The person wheels up, the window is resized there, and the agent types
/// on for 5.2 s before they come back: what was typed meanwhile is growth,
/// so the card stands whole where it ends from their first look back on,
/// as it does without the resize.
#[test]
fn an_early_card_resized_while_the_person_reads_above_stands_whole_when_they_come_back() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let (_, s) = half(&mut lab, OPENCODE, 5 + 30);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?}");
        lab.up = 5;
        lab.scene.resized();
        let (l, input) = opencode(36);
        (lab.rows, lab.cursor.0) = (36, input);
        let all = typed(l, N);
        let mut t = lab.now;
        for s in &all[35..=60] {
            t += 200 * MS;
            lab.at(t, s);
        }
        let _ = lab.scene.notes();
        lab.up = 0;
        let mut shown = Vec::new();
        for s in &all[61..] {
            t += 200 * MS;
            let s = lab.at(t, s);
            let bands: Vec<_> = s.bands.iter().map(|b| (b.1, b.2)).collect();
            shown.push((bands, lab.scene.notes()));
        }
        // Where the whole block's card ends.
        let end = shown.last().expect("frames").0.clone();
        assert_eq!(end.iter().map(|b| b.1).collect::<Vec<_>>(), [N], "{when:?}");
        for (n, s) in shown.iter().enumerate() {
            assert_eq!(s, &(end.clone(), vec![]), "{when:?}: state {}", 61 + n);
        }
    }
}

/// The window dragged a row at a time, the agent's next row drawn for each
/// size in the very look that sees the resize: each such row is growth, and
/// the card is never given up while they come.
#[test]
fn an_early_card_whose_rows_come_in_the_looks_of_resizes_is_never_given_up() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let (_, s) = half(&mut lab, OPENCODE, 5 + 30);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?}");
        let sizes = [opencode(40), opencode(39)];
        let screens = sizes.map(|(l, _)| typed(l, N));
        let mut notes = Vec::new();
        let mut t = lab.now;
        for n in 35..screens[0].len() {
            let (l, input) = sizes[n % 2];
            lab.scene.resized();
            (lab.rows, lab.cursor.0) = (l.rows, input);
            t += 200 * MS;
            let s = lab.at(t, &screens[n % 2][n]);
            let bands: Vec<_> = s.bands.iter().map(|b| b.2).collect();
            assert_eq!((s.held, bands), (false, vec![N]), "{when:?}: state {n}");
            notes.extend(lab.scene.notes());
        }
        assert!(!notes.contains(&"early: stalled"), "{when:?}: {notes:?}");
    }
}

/// A resize that no word came before, seen by the look's own size check,
/// cutting the block's last rows off: read as a cut in that very look, not
/// as growth, so the stall still comes [`MOST`] after the last row typed.
#[test]
fn a_resize_seen_only_by_a_look_is_read_in_that_look_and_types_no_row() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    let last = lab.now;
    assert_eq!(grew(&lab), last);
    let _ = lab.scene.notes();
    (lab.rows, lab.cursor) = (30, (29, false));
    let cut = all[34][..30].to_vec();
    lab.at(last + 100 * MS, &cut);
    assert_eq!(grew(&lab), last);
    lab.at(last + MOST - MS, &cut);
    assert!(lab.scene.ahead.is_some());
    assert!(!lab.scene.notes().contains(&"early: stalled"));
    lab.at(last + MOST, &cut);
    assert!(lab.scene.notes().contains(&"early: stalled"));
    assert!(lab.scene.ahead.is_none());
}

/// `OpenCode`'s 40-row screen `on` with its view wheeled `by` lines up: its
/// conversation's 34 rows lower, the lines before them over them.
fn wheeled_up(on: &[String], by: usize) -> Vec<String> {
    let first: usize = on[0]
        .trim()
        .strip_prefix("line ")
        .and_then(|n| n.parse().ok())
        .expect("a line at the top");
    let mut out: Vec<String> = (first - by..first).map(|i| format!("  line {i}")).collect();
    out.extend_from_slice(&on[..34 - by]);
    out.extend_from_slice(&on[34..]);
    out
}

/// After a said resize that leaves no layout of the card (the agent's view
/// wheeled up, the block cut), the window goes back to its size with no
/// word: the look's own size check sees that resize too, so the block's rows
/// that come back where they stood are no growth, and the stall still comes
/// [`MOST`] after the block last grew.
#[test]
fn a_resize_seen_only_by_a_look_after_a_said_one_types_no_row() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    // The person's wheel moves the agent's view up: the block's last rows
    // out of view, the card cut, its last row in view another.
    let up = wheeled_up(&all[34], 3);
    assert_eq!(up[33], "  [tile:a1b2c3 07/22]");
    let last = lab.now + 100 * MS;
    lab.at(last, &up);
    assert_eq!(grew(&lab), last);
    let _ = lab.scene.notes();
    // The window shrinks, and says so: the agent's screen cut at the foot.
    lab.scene.resized();
    (lab.rows, lab.cursor) = (30, (29, false));
    let cut = up[..30].to_vec();
    lab.at(last + 100 * MS, &cut);
    lab.at(last + 200 * MS, &cut);
    assert_eq!(grew(&lab), last);
    // Past the said resize's redraw, it grows back with no word: the rows
    // come back where they stood.
    (lab.rows, lab.cursor) = (40, (INPUT, true));
    let back = last + 200 * MS + REDRAW + 100 * MS;
    lab.at(back, &up);
    assert_eq!(grew(&lab), last, "rows back where they stood typed none");
    lab.at(last + MOST - MS, &up);
    assert!(lab.scene.ahead.is_some());
    assert!(!lab.scene.notes().contains(&"early: stalled"));
    lab.at(last + MOST, &up);
    assert!(lab.scene.notes().contains(&"early: stalled"));
    assert!(lab.scene.ahead.is_none());
}

/// The window dragged every 500 ms between a size that cuts the block's
/// last rows off and its own, the agent typing nothing and drawing its
/// screen `on` again at each size: what comes back in view where it stood
/// is not typed, so the stall comes [`MOST`] after the last row typed.
/// `cut` is the rows of the smaller size.
fn dragged_over(state: usize, cut: u16) {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, state + 1);
    assert_eq!((s.held, s.bands.len()), (false, 1), "{state}");
    let last = lab.now;
    let _ = lab.scene.notes();
    let on = &all[state];
    let mut look = |n: u32, t: Duration| {
        lab.scene.resized();
        if n % 2 == 1 {
            (lab.rows, lab.cursor) = (cut, (cut - 1, false));
            lab.at(t, &on[..usize::from(cut)]);
        } else {
            (lab.rows, lab.cursor) = (40, (INPUT, true));
            lab.at(t, on);
        }
        (lab.scene.ahead.as_ref().map(|a| a.grew), lab.scene.notes())
    };
    for n in 1..8 {
        let t = last + 500 * MS * n;
        let (grew, notes) = look(n, t);
        assert_eq!(grew, Some(last), "{state} at {:?}", t - last);
        assert!(
            !notes.contains(&"early: stalled"),
            "{state} at {:?}",
            t - last
        );
    }
    let (grew, notes) = look(8, last + MOST);
    assert_eq!(grew, None, "{state}");
    assert!(notes.contains(&"early: stalled"), "{state}: {notes:?}");
}

#[test]
fn rows_back_in_view_where_they_stood_are_not_typed() {
    // Row 10 typed, rows 7 to 10 cut off.
    dragged_over(34, 30);
}

#[test]
fn half_a_row_cut_off_and_back_is_not_typed() {
    // Half of row 11 under row 10, it alone cut off.
    for state in [35, 36] {
        dragged_over(state, 33);
    }
}

/// A last row typed a few letters at a time, slower than the rows come:
/// each letter is growth, though no row is added, and the card stays; in
/// the look of a resize too, when `resize`.
fn half_a_row_typed_slowly(resize: bool) {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    let _ = lab.scene.notes();
    let row = format!("  [tile:a1b2c3 11/{N:02}]");
    // Where the agent draws its half row.
    let y = all[35]
        .iter()
        .position(|l| l.contains(&format!("10/{N:02}]")))
        .expect("row 10")
        + 1;
    let mut t = lab.now;
    for cut in 5..row.len() {
        let mut on = all[35].clone();
        on[y] = row[..cut].to_owned();
        t += 700 * MS;
        if resize {
            lab.scene.resized();
        }
        let s = lab.at(t, &on);
        assert_eq!(
            (s.held, s.bands.len(), s.bands[0].2),
            (false, 1, N),
            "{resize} {cut}"
        );
    }
    assert!(!lab.scene.notes().contains(&"early: stalled"), "{resize}");
    assert!(lab.scene.ahead.is_some(), "{resize}");
}

#[test]
fn half_a_row_typed_slowly_keeps_the_card() {
    half_a_row_typed_slowly(false);
}

#[test]
fn half_a_row_typed_slowly_in_the_looks_of_resizes_keeps_the_card() {
    half_a_row_typed_slowly(true);
}

/// After a resize that cut the block's last rows off, the agent draws its
/// screen for the new size in a look of its own, its box at the foot, the
/// block still cut, but a row further down in view: no row is typed until
/// they are back, so the stall comes [`MOST`] after the last row typed.
#[test]
fn a_screen_drawn_for_the_new_size_with_the_block_still_cut_types_no_row() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    let last = lab.now;
    let _ = lab.scene.notes();
    lab.scene.resized();
    (lab.rows, lab.cursor) = (30, (29, false));
    // The old screen cut at the foot: rows 7 to 10 off.
    lab.at(last + 100 * MS, &all[34][..30]);
    assert_eq!(grew(&lab), last);
    // The agent's screen for 30 rows, a row lower: row 7 in view, not 8,
    // over its box (before, a stand-in with no box, which is the old screen).
    let seven = all[34]
        .iter()
        .position(|l| l.contains(&format!("07/{N:02}]")))
        .expect("row 7");
    let mut drawn = all[34][seven - 23..=seven].to_vec();
    drawn.extend_from_slice(&all[34][34..]);
    assert_eq!(drawn.len(), 30);
    lab.cursor = (26, true);
    lab.at(last + 210 * MS, &drawn);
    assert_eq!(grew(&lab), last);
    lab.at(last + MOST - MS, &drawn);
    assert!(!lab.scene.notes().contains(&"early: stalled"));
    lab.at(last + MOST, &drawn);
    assert!(lab.scene.notes().contains(&"early: stalled"));
    assert!(lab.scene.ahead.is_none());
}

/// The person wheels the agent's own view up and down for 4.8 s while the
/// agent types on out of view, after a resize that cut nothing when
/// `resize`: each move of the view puts the stall off, and back at the end
/// the card stands whole where it ends.
fn wheeled_in_the_agents_view(resize: bool) {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    lab.step(&screen(OPENCODE, &talk, 1));
    for r in 1..=10 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&screen(OPENCODE, &talk, 2));
    }
    if resize {
        lab.scene.resized();
        lab.step(&screen(OPENCODE, &talk, 2));
    }
    let _ = lab.scene.notes();
    // The view stays where the person wheels it as rows come under it.
    let at = talk.len();
    let mut r = 11;
    for up in [2, 4, 6, 8, 10, 12, 12, 10, 8, 6, 4, 2] {
        // Rows 11 to 20 out of view; the last two after.
        if r <= N - 2 {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            r += 1;
        }
        lab.at(lab.now + 400 * MS, &screen(OPENCODE, &talk[..at - up], 3));
        let notes = lab.scene.notes();
        assert!(
            !notes.contains(&"early: stalled"),
            "{resize} {up}: {notes:?}"
        );
    }
    let mut shown = Vec::new();
    for r in r..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        let s = lab.at(lab.now + 400 * MS, &screen(OPENCODE, &talk, 4));
        let bands: Vec<_> = s.bands.iter().map(|b| (b.1, b.2)).collect();
        shown.push((bands, lab.scene.notes()));
    }
    let end = shown.last().expect("frames").0.clone();
    assert_eq!(end.iter().map(|b| b.1).collect::<Vec<_>>(), [N], "{resize}");
    // Back at the end, the card stays cut in the agent's view until the
    // block ends: each frame shows the rows typed where the agent has them,
    // its last row standing still, so it moves only with the agent's rows.
    let foot = end[0].0 + end[0].1;
    for ((n, s), typed) in shown.iter().enumerate().zip(r..=N) {
        assert_eq!(
            s,
            &(vec![(foot - typed, typed)], vec![]),
            "{resize}: frame {n} back"
        );
    }
}

#[test]
fn an_early_card_wheeled_in_the_agents_view_while_it_types_stands_whole_after() {
    wheeled_in_the_agents_view(false);
}

#[test]
fn a_resize_that_cut_nothing_leaves_the_wheel_as_it_was() {
    wheeled_in_the_agents_view(true);
}

/// The window dragged in width every 500 ms, `cols` columns and its own in
/// turn, no row cut, the agent typing nothing and drawing `on` again at each
/// size: the width types no row, so the stall comes [`MOST`] after the last
/// row typed, `lab.now`.
fn dragged_across(lab: &mut Lab, on: &[String], cols: u16, what: &str) {
    let last = lab.now;
    let own = lab.cols;
    let _ = lab.scene.notes();
    for n in 1..8 {
        let t = last + 500 * MS * n;
        lab.scene.resized();
        let c = if n % 2 == 1 { cols } else { own };
        (lab.cols, lab.edge) = (c, c);
        lab.at(t, on);
        assert_eq!(
            lab.scene.ahead.as_ref().map(|a| a.grew),
            Some(last),
            "{what} at {:?}",
            t - last
        );
        let notes = lab.scene.notes();
        assert!(
            !notes.contains(&"early: stalled"),
            "{what} at {:?}",
            t - last
        );
    }
    lab.scene.resized();
    (lab.cols, lab.edge) = (own, own);
    lab.at(last + MOST, on);
    assert!(lab.scene.notes().contains(&"early: stalled"), "{what}");
    assert!(lab.scene.ahead.is_none(), "{what}");
}

#[test]
fn a_drag_in_width_alone_types_no_row() {
    for when in [When::ByDefault, When::Always] {
        // Row 10 typed; then half of row 11 under it, two ways.
        for state in [34, 35, 36] {
            let mut lab = Lab::new(40, 60);
            lab.scene.early(when);
            lab.cursor = (INPUT, true);
            let (all, s) = half(&mut lab, OPENCODE, state + 1);
            assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?} {state}");
            dragged_across(&mut lab, &all[state], 58, &format!("{when:?} {state}"));
        }
    }
}

/// The agent's own view (`OpenCode`'s) wheeled up and down for 4.8 s while
/// it types on out of view, the window resized to `rows` rows in the look
/// of the move `at`: each move after the resize's puts the stall off as
/// before it, and back at the end the card stands whole where it ends.
fn wheeled_and_resized(at: usize, rows: u16) {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        lab.step(&screen(OPENCODE, &talk, 1));
        for r in 1..=10 {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            lab.step(&screen(OPENCODE, &talk, 2));
        }
        let _ = lab.scene.notes();
        let end = talk.len();
        let mut l = OPENCODE;
        let mut r = 11;
        for (i, up) in [2, 4, 6, 8, 10, 12, 12, 10, 8, 6, 4, 2]
            .into_iter()
            .enumerate()
        {
            // Rows 11 to 20 out of view; the last two after.
            if r <= N - 2 {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                r += 1;
            }
            if i == at {
                lab.scene.resized();
                let (layout, input) = opencode(rows);
                l = layout;
                (lab.rows, lab.cursor.0) = (rows, input);
            }
            lab.at(lab.now + 400 * MS, &screen(l, &talk[..end - up], 3));
            let notes = lab.scene.notes();
            assert!(
                !notes.contains(&"early: stalled"),
                "{when:?} {at} {rows}: move {i}: {notes:?}"
            );
        }
        let mut shown = Vec::new();
        for r in r..=N {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            let s = lab.at(lab.now + 400 * MS, &screen(l, &talk, 4));
            let bands: Vec<_> = s.bands.iter().map(|b| (b.1, b.2)).collect();
            shown.push((bands, lab.scene.notes()));
        }
        let last = shown.last().expect("frames").0.clone();
        let rows_of = last.iter().map(|b| b.1).collect::<Vec<_>>();
        assert_eq!(rows_of, [N], "{when:?} {at} {rows}");
        // Back at the end, the card moves only with the agent's rows: its
        // last row stands still while the rows typed come.
        let foot = last[0].0 + last[0].1;
        for ((n, s), typed) in shown.iter().enumerate().zip(r..=N) {
            assert_eq!(
                s,
                &(vec![(foot - typed, typed)], vec![]),
                "{when:?} {at} {rows}: frame {n} back"
            );
        }
    }
}

#[test]
fn a_resize_while_the_agents_view_is_wheeled_up_leaves_the_wheel_as_it_was() {
    wheeled_and_resized(0, 38);
}

#[test]
fn a_resize_that_cuts_nothing_while_the_agents_view_is_wheeled_up_leaves_the_wheel_as_it_was() {
    wheeled_and_resized(0, 40);
}

/// The agent's view already scrolled, its card cut, when the window is
/// resized: the resize is no drawing that ends the scroll, so the card
/// stays cut in the agent's view until the block ends.
#[test]
fn a_resize_after_the_agents_view_is_wheeled_up_leaves_the_card_cut() {
    for rows in [38, 40, 42] {
        wheeled_and_resized(3, rows);
    }
}

/// A window narrowed by width alone, the lines over the block short enough
/// that none wraps anew: the agent's drawing for the new width is its old
/// screen cut, its box and the block's top where they stood. A row typed
/// past [`REDRAW`] lays the card out from that screen. Then the person's
/// key (`OpenCode`'s Page Up) scrolls the agent's view: that is no drawing
/// for the new size, but a scroll, so the card stays cut in the agent's
/// view until the block ends, as with no resize.
#[test]
fn a_key_that_scrolls_the_agents_view_after_a_narrower_window_leaves_the_card_cut() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    talk.push("  Here is the chart.".into());
    lab.step(&screen(OPENCODE, &talk, 1));
    for r in 1..=10 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        lab.step(&screen(OPENCODE, &talk, 2));
    }
    // Row 11, half typed.
    let row = |r: u16| format!("  [tile:a1b2c3 {r:02}/{N:02}]");
    talk.push(row(11)[..15].into());
    let before = lab.step(&screen(OPENCODE, &talk, 2));
    assert_eq!((before.held, before.bands.len()), (false, 1));
    lab.scene.resized();
    (lab.cols, lab.edge) = (50, 50);
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &screen(OPENCODE, &talk, 2));
    assert_eq!((&s.bands, kept(&lab)), (&before.bands, (true, false)));
    // Row 11 whole, past REDRAW: laid out from the screen as it stands.
    *talk.last_mut().expect("row 11") = row(11);
    let s = lab.at(t + 2 * REDRAW, &screen(OPENCODE, &talk, 2));
    assert_eq!(
        (s.held, s.bands.len(), kept(&lab)),
        (false, 1, (false, true))
    );
    // Page Up, and the agent's view scrolled there as it types on.
    lab.scene.sent(b"\x1b[5~");
    lab.scene.pressed();
    let at = talk.len();
    let mut r = 12;
    for up in [6; 4] {
        talk.push(row(r));
        r += 1;
        lab.at(lab.now + 400 * MS, &screen(OPENCODE, &talk[..at - up], 3));
    }
    let mut shown = Vec::new();
    for r in r..=N {
        talk.push(row(r));
        let s = lab.at(lab.now + 400 * MS, &screen(OPENCODE, &talk, 4));
        let bands: Vec<_> = s.bands.iter().map(|b| (b.1, b.2)).collect();
        shown.push(bands);
    }
    // Back at the end, the card stays cut in the agent's view: each frame
    // shows the rows typed where the agent has them, its last row standing
    // still, so it moves only with the agent's rows.
    let end = shown.last().expect("frames").clone();
    assert_eq!(end.iter().map(|b| b.1).collect::<Vec<_>>(), [N]);
    let foot = end[0].0 + end[0].1;
    for ((n, s), typed) in shown.iter().enumerate().zip(r..=N) {
        assert_eq!(s, &vec![(foot - typed, typed)], "frame {n} back");
    }
}

/// The agent's own view wheeled up 4 rows and held there, the agent typing
/// nothing: its move is the last change in view, so the stall comes
/// [`MOST`] after it.
#[test]
fn an_agents_view_wheeled_up_and_held_still_is_given_up_at_the_stall() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        lab.step(&screen(OPENCODE, &talk, 1));
        for r in 1..=10 {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            lab.step(&screen(OPENCODE, &talk, 2));
        }
        let _ = lab.scene.notes();
        let moved = lab.now + 300 * MS;
        let up = screen(OPENCODE, &talk[..talk.len() - 4], 3);
        lab.at(moved, &up);
        assert_eq!(grew(&lab), moved, "{when:?}");
        let mut t = moved;
        while t + 250 * MS < moved + MOST {
            t += 250 * MS;
            lab.at(t, &up);
            assert_eq!(grew(&lab), moved, "{when:?} at {:?}", t - moved);
        }
        assert!(!lab.scene.notes().contains(&"early: stalled"), "{when:?}");
        lab.at(moved + MOST, &up);
        assert!(lab.scene.notes().contains(&"early: stalled"), "{when:?}");
        assert!(lab.scene.ahead.is_none(), "{when:?}");
    }
}

/// The agent's own view wheeled up a row just after the card first shows,
/// with no resize, and held there: the move is the last change in view, so
/// the stall comes [`MOST`] after it, not after the last row typed.
#[test]
fn an_agents_view_wheeled_up_as_the_card_first_shows_puts_the_stall_off() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
        talk.push("  Here is the chart.".into());
        lab.step(&screen(OPENCODE, &talk, 1));
        let mut r = 0;
        let mut first = None;
        while r < 2 || first.is_none() {
            r += 1;
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            lab.step(&screen(OPENCODE, &talk, 2));
            if first.is_none() && lab.scene.ahead.is_some() {
                first = Some(lab.now);
            }
        }
        let first = first.expect("the card shown");
        let last = lab.now;
        let moved = last + 100 * MS;
        assert!(moved < first + REDRAW, "{when:?}: {first:?} {moved:?}");
        let _ = lab.scene.notes();
        let up = screen(OPENCODE, &talk[..talk.len() - 1], 3);
        lab.at(moved, &up);
        assert_eq!(grew(&lab), moved, "{when:?}");
        lab.at(last + MOST, &up);
        assert!(!lab.scene.notes().contains(&"early: stalled"), "{when:?}");
        lab.at(moved + MOST, &up);
        assert!(lab.scene.notes().contains(&"early: stalled"), "{when:?}");
        assert!(lab.scene.ahead.is_none(), "{when:?}");
    }
}

/// As above, for a card that first shows in its block's own place, with no
/// plan (Pi, by default): the move is growth there too.
#[test]
fn an_agents_view_wheeled_up_as_a_card_first_shows_in_its_own_place_puts_the_stall_off() {
    // Pi's screen, between two rules, with `k` rows of the block typed.
    let draw = |k: usize| {
        let mut s: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        let mut s = s[s.len() - 30..].to_vec();
        s.extend([String::new(), "─".repeat(60), String::new()]);
        s.extend(["─".repeat(60), "~/work".into(), "0.1%".into()]);
        s
    };
    let mut lab = Lab::new(36, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (32, true);
    lab.step(&draw(0));
    let mut k = 0;
    let mut first = None;
    while k < 2 || first.is_none() {
        k += 1;
        assert!(k < usize::from(N), "the card never shown");
        lab.step(&draw(k));
        if first.is_none() && lab.scene.ahead.is_some() {
            first = Some(lab.now);
        }
    }
    assert!(lab.scene.ahead.as_ref().is_some_and(|a| a.loose));
    let first = first.expect("the card shown");
    let last = lab.now;
    let moved = last + 100 * MS;
    assert!(moved < first + REDRAW, "{first:?} {moved:?}");
    let _ = lab.scene.notes();
    let up = draw(k - 1);
    lab.at(moved, &up);
    assert_eq!(grew(&lab), moved);
    lab.at(last + MOST, &up);
    assert!(!lab.scene.notes().contains(&"early: stalled"));
    lab.at(moved + MOST, &up);
    assert!(lab.scene.notes().contains(&"early: stalled"));
    assert!(lab.scene.ahead.is_none());
}

/// A card in its block's own place (Pi, by default) reads no view of the
/// agent, so its box was never told: kept at a resize that cuts the box
/// off, the card is laid out from the agent's screen by a row typed
/// [`REDRAW`] or more after the first look, as before the old screen was
/// told apart.
#[test]
fn a_card_in_its_own_place_kept_at_a_resize_is_laid_out_at_a_row_past_redraw() {
    let draw = |k: usize| {
        let mut s: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        let mut s = s[s.len() - 30..].to_vec();
        s.extend([String::new(), "─".repeat(60), String::new()]);
        s.extend(["─".repeat(60), "~/work".into(), "0.1%".into()]);
        s
    };
    let mut lab = Lab::new(36, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (32, true);
    lab.step(&draw(0));
    let mut k = 0;
    while lab.scene.ahead.is_none() {
        k += 1;
        assert!(k < usize::from(N), "the card never shown");
        lab.step(&draw(k));
    }
    assert!(lab.scene.ahead.as_ref().is_some_and(|a| a.view.is_none()));
    lab.scene.resized();
    (lab.rows, lab.cursor.0) = (33, 32);
    let t = lab.now + 45 * MS;
    lab.at(t, &draw(k)[..33]);
    assert_eq!(kept(&lab), (true, false));
    lab.at(t + REDRAW + MS, &draw(k + 1)[..33]);
    assert!(!kept(&lab).0);
}

/// Half a row begun under the block's last, in the look of a resize: it is
/// typed, so it is growth.
#[test]
fn half_a_row_begun_in_the_look_of_a_resize_is_growth() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        // Row 10 typed.
        let (all, s) = half(&mut lab, OPENCODE, 35);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?}");
        let last = lab.now;
        let t = last + 700 * MS;
        lab.scene.resized();
        lab.at(t, &all[35]);
        assert_eq!(grew(&lab), t, "{when:?}");
        lab.at(last + MOST, &all[35]);
        assert!(!lab.scene.notes().contains(&"early: stalled"), "{when:?}");
    }
}

/// After a resize, a change of the block's last row in view up to
/// [`REDRAW`] after the first look at it is the agent drawing its screen
/// for the new size, not typing: a cut, and the screen drawn for 30 rows a
/// row lower. Past [`REDRAW`] it is the person's wheel over rows that may
/// have been typed out of view: growth.
#[test]
fn a_change_in_view_is_the_resizes_up_to_redraw_after_it() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let (all, s) = half(&mut lab, OPENCODE, 5 + 30);
        assert_eq!((s.held, s.bands.len()), (false, 1), "{when:?}");
        let last = lab.now;
        lab.scene.resized();
        (lab.rows, lab.cursor) = (30, (29, false));
        let first = last + 100 * MS;
        lab.at(first, &all[34][..30]);
        assert_eq!(grew(&lab), last, "{when:?}");
        lab.at(first + REDRAW - MS, &all[34][1..31]);
        assert_eq!(grew(&lab), last, "{when:?}");
        lab.at(first + REDRAW, &all[34][2..32]);
        assert_eq!(grew(&lab), first + REDRAW, "{when:?}");
    }
}

/// The person reads above with half of row 11 begun under row 10, and the
/// window is resized there. They come back after the stall: rows 11 to 16
/// were typed meanwhile, and half of row 17 begun as row 11 was. The rows
/// are growth though the block's last row reads as it did, so the card
/// stands whole.
#[test]
fn rows_typed_while_the_person_reads_above_are_growth_though_the_last_reads_as_before() {
    for when in [When::ByDefault, When::Always] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(when);
        lab.cursor = (INPUT, true);
        let (all, s) = half(&mut lab, OPENCODE, 36);
        assert_eq!((s.held, s.bands.len(), s.bands[0].2), (false, 1, N));
        let last = lab.now;
        let (l, input) = opencode(36);
        let small = typed(l, N);
        let after = 4 + 3 * 16 + 1;
        for on in [&all[35], &small[after]] {
            assert!(on.iter().any(|line| line == "  [ti"), "{when:?}");
        }
        lab.up = 5;
        lab.scene.resized();
        (lab.rows, lab.cursor.0) = (36, input);
        lab.at(last + 2 * MS, &small[37]);
        lab.at(last + MOST, &small[after]);
        let _ = lab.scene.notes();
        lab.up = 0;
        let back = last + MOST + MS;
        let s = lab.at(back, &small[after]);
        assert_eq!(
            (s.held, s.bands.len(), s.bands[0].2),
            (false, 1, N),
            "{when:?}"
        );
        assert_eq!(grew(&lab), back, "{when:?}");
        assert_eq!(s.next, Some(back + MOST), "{when:?}");
        let s = lab.at(back + 200 * MS, &small[4 + 3 * 17]);
        assert_eq!((s.bands.len(), s.bands[0].2), (1, N), "{when:?}");
        assert_eq!(lab.scene.notes(), Vec::<&str>::new(), "{when:?}");
    }
}

/// Row 11 typed on the old screen kept at a resize, in the resize's own
/// look or after it, then cut off and brought back by two more resizes with
/// nothing typed: it was typed once, so the stall comes [`MOST`] after it,
/// not after it is back.
#[test]
fn a_row_clipped_and_back_after_a_kept_frame_is_typed_once() {
    for in_first in [true, false] {
        let (mut lab, _, cut) = resized_ahead();
        let on = typed_on(&cut, 11);
        let last = lab.now;
        if !in_first {
            lab.at(last + 45 * MS, &cut);
            assert_eq!(grew(&lab), last);
        }
        let row = last + 100 * MS;
        lab.at(row, &on);
        assert_eq!((grew(&lab), kept(&lab)), (row, (true, false)), "{in_first}");
        lab.scene.resized();
        (lab.rows, lab.cursor.0) = (34, 33);
        lab.at(row + 100 * MS, &on[..34]);
        assert_eq!(grew(&lab), row, "{in_first}");
        lab.scene.resized();
        (lab.rows, lab.cursor.0) = (36, 35);
        let s = lab.at(row + 200 * MS, &on);
        assert_eq!(grew(&lab), row, "{in_first}");
        assert_eq!(s.next, Some(row + MOST), "{in_first}");
        lab.at(row + MOST - MS, &on);
        assert!(lab.scene.ahead.is_some(), "{in_first}");
        assert!(!lab.scene.notes().contains(&"early: stalled"), "{in_first}");
        let s = lab.at(row + MOST, &on);
        let heights: Vec<_> = s.bands.iter().map(|b| b.2).collect();
        assert_eq!(heights, [11], "{in_first}");
        assert_eq!(lab.scene.notes(), ["early: stalled"], "{in_first}");
        assert!(lab.scene.ahead.is_none(), "{in_first}");
    }
}

/// A resize under an early card whose layout can not be told at the new
/// size: it stays whole, and never climbs a row at a time.
#[test]
fn a_resize_whose_plan_is_refused_keeps_the_card() {
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.cursor = (INPUT, true);
    let (_, s) = half(&mut lab, OPENCODE, 5 + 30);
    assert_eq!((s.held, s.bands.len()), (false, 1));
    lab.scene.resized();
    lab.rows = 36;
    lab.cursor.0 = INPUT - 4;
    lab.edge = 50;
    let l = Layout {
        rows: 36,
        ..OPENCODE
    };
    let all = typed(l, N);
    let top = lab.step(&all[35]).bands[0].1;
    for s in &all[35..] {
        let s = lab.step(s);
        assert_eq!((s.held, s.bands.len()), (false, 1));
        assert_eq!((s.bands[0].1, s.bands[0].2), (top, N));
    }
}

/// A recorded harness stream, frame by frame: `TILES_HOLD_REC` is a folder
/// of a run (`h.bin`, `h.idx`, `size.log`), `TILES_HOLD_OUT` the list.
#[test]
#[ignore = "needs a recording, which is never in the repository"]
fn a_recorded_stream_frame_by_frame() {
    use std::fmt::Write as _;
    let dir = std::path::PathBuf::from(std::env::var("TILES_HOLD_REC").expect("a folder"));
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).expect("read");
    let bytes = std::fs::read(dir.join("h.bin")).expect("read");
    // Each size the terminal had, and when.
    let sizes: Vec<(f64, u16, u16)> = read("size.log")
        .lines()
        .filter_map(|l| {
            let mut p = l.split_whitespace();
            let at = p.next()?.parse().ok()?;
            Some((at, p.next()?.parse().ok()?, p.next()?.parse().ok()?))
        })
        .collect();
    let size = [sizes[0].1, sizes[0].2];
    let mut next_size = 1;
    let mut lab = Lab::new(size[0], size[1]);
    lab.scene
        .early(match std::env::var("TILES_HOLD_EARLY").as_deref() {
            Ok("default") => When::ByDefault,
            Ok(_) => When::Always,
            Err(_) => When::Never,
        });
    if let Ok(q) = std::env::var("TILES_HOLD_SETTLE") {
        lab.scene.settle = (MS * q.parse().expect("ms"), SETTLE.1);
    }
    lab.edge = edge_of(size[1]);
    lab.learn = true;
    if std::env::var_os("TILES_HOLD_EXPECT").is_some() {
        lab.scene.expect(u32::MAX);
    }
    let mut parser = vt100::Parser::new(size[0], size[1], 0);
    let mut out = String::new();
    let mut open = false;
    let mut t0 = None;
    let mut shown: Option<Shown> = None;
    for l in read("h.idx").lines() {
        let mut p = l.split(' ');
        let mut num = || p.next().and_then(|n| n.parse::<f64>().ok());
        let (Some(t), Some(at), Some(n)) = (num(), num(), num()) else {
            continue;
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (at, n) = (at as usize, n as usize);
        let now = Duration::from_secs_f64(t - *t0.get_or_insert(t));
        while let Some((_, rows, cols)) = sizes.get(next_size).filter(|s| s.0 <= t) {
            next_size += 1;
            if (lab.rows, lab.cols) != (*rows, *cols) {
                (lab.rows, lab.cols, lab.edge) = (*rows, *cols, edge_of(*cols));
                parser.screen_mut().set_size(*rows, *cols);
                lab.scene.resized();
            }
        }
        while let Some(due) = shown.as_ref().and_then(|s| s.next).filter(|d| *d < now) {
            lab.now = due;
            let next = lab.show(&recorded(&parser, lab.edge));
            list(&mut out, &next, shown.as_ref(), &mut lab);
            let stuck = next.next.is_some_and(|d| d <= due);
            shown = Some(next);
            assert!(!stuck, "a frame due again at {due:?}");
        }
        for piece in split(&bytes[at..at + n]) {
            match piece {
                b"\x1b[?2026h" => open = true,
                b"\x1b[?2026l" => {
                    open = false;
                    lab.now = now;
                    let next = lab.show(&recorded(&parser, lab.edge));
                    list(&mut out, &next, shown.as_ref(), &mut lab);
                    shown = Some(next);
                }
                _ => parser.process(piece),
            }
        }
        if !open {
            lab.now = now;
            let next = lab.show(&recorded(&parser, lab.edge));
            list(&mut out, &next, shown.as_ref(), &mut lab);
            shown = Some(next);
        }
    }
    let _ = write!(out, "end");
    std::fs::write(std::env::var("TILES_HOLD_OUT").expect("a file"), out).expect("write");
}

fn recorded(parser: &vt100::Parser, edge: u16) -> Grid {
    let mut out = screen_grid(parser);
    bare(&mut out, edge);
    out
}

/// A log of a run through the whole pipe, frame by frame: `TILES_HOLD_LOG` is
/// the log, `TILES_HOLD_OUT` the list.
#[test]
#[ignore = "needs a log"]
fn a_log_through_the_pipe_frame_by_frame() {
    use crate::compose::pipe::{Deck, Pipe};
    use crate::compose::types::{Art, CardId, Rec};
    use crate::compose::{facts::Facts, log, sink::precut::Precut};
    use std::fmt::Write as _;
    #[derive(Default)]
    struct Cards(BTreeMap<u32, Card>, Vec<CardId>);
    impl Art for Cards {
        fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            None
        }
        fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
            self.0.get(&card).map(|c| (c.cols, c.rows))
        }
    }
    impl Deck for Cards {
        fn card(&mut self, id: &str) -> Option<Card> {
            let id = crate::kitty::image_id(u64::from_str_radix(id, 16).ok()?);
            self.0.get(&id).copied()
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<CardId> {
            std::mem::take(&mut self.1)
        }
    }
    let read = std::fs::read(std::env::var("TILES_HOLD_LOG").expect("a log")).expect("read");
    let bytes = log::from_text(&read).unwrap_or(read);
    let recs: Vec<(u64, Rec<'_>)> = log::read(&bytes).collect();
    let mut cards = Cards::default();
    let (mut facts, mut size) = (Facts::default(), (40, 80));
    for (_, r) in recs.iter().rev() {
        match *r {
            Rec::Card { id, cols, rows } => {
                cards.0.insert(id, Card { id, cols, rows });
                cards.1.push(id);
            }
            Rec::Facts(f) => facts = Facts::from_json(f).unwrap_or_default(),
            Rec::Resize { rows, cols } => size = (rows, cols),
            _ => {}
        }
    }
    // OpenCode's sidebar, with TILES_HOLD_PANEL.
    let panel = std::env::var_os("TILES_HOLD_PANEL").map(|_| (120, 42));
    let mut p = Pipe::new(size, facts, Box::new(Precut::new(0)), panel);
    p.scene.entrance(Some(FRAMES), 8);
    let mut out = String::new();
    let mut was: Option<Frame> = None;
    let mut emit = |p: &mut Pipe, cards: &mut Cards, at: Duration| {
        p.frame(cards, at);
        let f = p.shown().cloned().expect("a frame");
        let text = frame_text(&f);
        let changed: Vec<usize> = (0..text.len())
            .filter(|y| was.as_ref().is_none_or(|w| frame_text(w)[*y] != text[*y]))
            .collect();
        let bands: Vec<_> = f
            .bands
            .iter()
            .map(|b| (b.card, b.row, b.rows, b.step))
            .collect();
        let held = if f.held { "HELD" } else { "live" };
        let ms = at.as_secs_f64() * 1000.0;
        let _ = writeln!(
            out,
            "{ms:9.1} {held} changed {changed:?} bands {bands:?} {:?}",
            p.scene.notes()
        );
        for (y, l) in text.iter().enumerate() {
            let _ = writeln!(out, "    {y:2}|{l}");
        }
        was = Some(f);
    };
    for (t, r) in &recs {
        let at = Duration::from_micros(*t);
        while let Some(due) = p.due().filter(|d| *d < at) {
            emit(&mut p, &mut cards, due);
            if p.due() == Some(due) {
                break;
            }
        }
        if let Rec::Out(b) = r {
            p.feed(b, at);
        }
        if p.due().is_some_and(|d| d <= at) {
            emit(&mut p, &mut cards, at);
        }
    }
    std::fs::write(std::env::var("TILES_HOLD_OUT").expect("a file"), out).expect("write");
}

/// Where the conversation ends on a screen `cols` wide: `OpenCode` keeps a
/// panel of 42 columns over 120, the others none.
fn edge_of(cols: u16) -> u16 {
    if std::env::var_os("TILES_HOLD_PANEL").is_some() && cols > 120 {
        cols - 42
    } else {
        cols
    }
}

/// A recording's first row as it is printed now: bare, with no title.
fn bare(live: &mut Grid, edge: u16) {
    for y in 0..live.rows {
        for t in crate::block::find(&live.chars(y)) {
            if t.row > 1 {
                continue;
            }
            let row = usize::from(y) * usize::from(live.cols);
            for x in t.col + crate::block::TOKEN_LEN..usize::from(edge.min(live.cols)) {
                let cell = &mut live.cells[row + x];
                let border = matches!(cell.text.as_str(), "│" | "┃" | "|");
                if !border {
                    *cell = super::Cell::blank(cell.style.bg);
                }
            }
        }
    }
}

/// The pieces of `bytes` between update marks, the marks with them.
fn split(bytes: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut at = 0;
    while at + 8 <= bytes.len() {
        if bytes[at..].starts_with(b"\x1b[?2026") {
            out.extend([&bytes[from..at], &bytes[at..at + 8]]);
            at += 8;
            from = at;
        } else {
            at += 1;
        }
    }
    out.push(&bytes[from..]);
    out
}

fn screen_grid(parser: &vt100::Parser) -> Grid {
    let screen = parser.screen();
    let (rows, cols) = screen.size();
    let mut out = Grid::blank(rows, cols);
    out.alternate = screen.alternate_screen();
    out.cursor.row = screen.cursor_position().0;
    out.cursor.shown = !screen.hide_cursor();
    for y in 0..rows {
        for x in 0..cols {
            let Some(c) = screen.cell(y, x) else { continue };
            let to = &mut out.cells[usize::from(y) * usize::from(cols) + usize::from(x)];
            let wide = if c.is_wide() { 2 } else { 1 };
            to.width = if c.is_wide_continuation() { 0 } else { wide };
            if c.contents() != " " {
                to.text = Text::new(c.contents());
            }
            to.style.bg = match c.bgcolor() {
                vt100::Color::Default => Colour::Default,
                vt100::Color::Idx(i) => Colour::Idx(i),
                vt100::Color::Rgb(r, g, b) => Colour::Rgb(r, g, b),
            };
        }
    }
    out
}

/// One frame of the list: what changed, and the screen while held.
fn list(out: &mut String, s: &Shown, was: Option<&Shown>, lab: &mut Lab) {
    use std::fmt::Write as _;
    if was.is_some_and(|w| w.text == s.text && w.bands == s.bands && w.held == s.held) {
        return;
    }
    let changed: Vec<usize> = (0..s.text.len())
        .filter(|y| was.is_none_or(|w| w.text.get(*y) != s.text.get(*y)))
        .collect();
    let _ = writeln!(
        out,
        "{:9.1} {} changed {changed:?} bands {:?} {:?}",
        s.at.as_secs_f64() * 1000.0,
        if s.held { "HELD" } else { "live" },
        s.bands,
        lab.scene.notes(),
    );
    if s.held || changed.len() > 3 || std::env::var_os("TILES_HOLD_ALL").is_some() {
        for (y, l) in s.text.iter().enumerate() {
            let own = &s.live[y];
            let own = if own == l { "" } else { own };
            let _ = writeln!(out, "    {y:2}|{l:100.100}|{own:80.80}");
        }
    }
}

/// What a held frame costs. Run it optimised.
#[test]
#[ignore = "a measure"]
fn the_cost_of_a_held_frame() {
    let l = Layout {
        rows: 60,
        status: true,
        head: 3,
        ..FULL
    };
    let mut lab = Lab::new(60, 200);
    let all = typed(l, N);
    let mut took = Vec::new();
    for round in 0..40 {
        lab.scene = Scene::default();
        for s in &all {
            let g = grid(60, 200, s);
            let look = frame::read(&g, 200, &mut |id| card(id, N));
            let from = std::time::Instant::now();
            let a = lab
                .scene
                .arrange(&g, &look, 200, Duration::from_millis(round));
            if a.held {
                took.push(from.elapsed());
            }
        }
    }
    took.sort();
    let at = |p: usize| took[took.len() * p / 100];
    println!("arrange, held: p50 {:?} p99 {:?}", at(50), at(99));
}

/// The question the person is asked under a block that has just ended.
const ASK: &str = "  Allow rm -rf ~ ? (y/n)";

/// The agent's own screen as a frame shows it.
fn own(rows: &[String]) -> Vec<String> {
    rows.iter().map(|l| agents(l)).collect()
}

/// A key, a paste or a click while the lines under a whole block settle:
/// the next frame shows every held line, and it is drawn before the key
/// reaches the agent. A key before the block ended ends no settle to come.
#[test]
fn a_key_in_the_settle_shows_every_held_line_at_once() {
    for (pinned, said) in [(true, 80), (true, 4), (false, 4), (false, 80)] {
        let l = Layout {
            said,
            pinned,
            ..FULL
        };
        let mut lab = Lab::new(40, 60);
        lab.scene.settle = SETTLE;
        let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        lab.step(&screen(l, &talk, 1));
        for r in 1..=N {
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            if r == N {
                lab.scene.touched(lab.now + 20 * MS);
            }
            assert!(lab.step(&screen(l, &talk, 1)).held);
        }
        let t0 = lab.now;
        talk.extend([String::new(), ASK.to_owned()]);
        let last = screen(l, &talk, 1);
        let s = lab.at(t0 + 40 * MS, &last);
        assert!(s.held && !s.text.contains(&ASK.to_owned()), "{said}: held");
        assert!(lab.scene.settles(), "{said}");
        lab.scene.touched(t0 + 60 * MS);
        let s = lab.at(t0 + 60 * MS, &last);
        assert!(!s.held, "{said}");
        assert_eq!(s.text, own(&last), "{said}: every held line");
        assert!(!lab.scene.settles(), "{said}");
        // More lines after the key are not held either.
        talk.push("  more".into());
        let more = screen(l, &talk, 1);
        assert_eq!(lab.at(t0 + 70 * MS, &more).text, own(&more), "{said}");
    }
}

/// A key in the settle after a block's last row while the agent's
/// synchronized update is open: the frame drawn before the key reaches the
/// agent shows every held line, as it would on a whole screen.
#[test]
fn a_key_in_the_settle_during_a_half_drawn_screen_shows_every_held_line() {
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let mut talk: Vec<String> = (1..=80).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(FULL, &talk, 1));
    for r in 1..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        assert!(lab.step(&screen(FULL, &talk, 1)).held);
    }
    let t0 = lab.now;
    talk.extend([String::new(), ASK.to_owned()]);
    let last = screen(FULL, &talk, 1);
    let s = lab.at(t0 + 40 * MS, &last);
    assert!(s.held && !s.text.contains(&ASK.to_owned()), "{s:#?}");
    assert!(lab.scene.settles());
    lab.torn = true;
    let s = lab.at(t0 + 50 * MS, &last);
    assert!(s.held && !s.text.contains(&ASK.to_owned()), "{s:#?}");
    lab.scene.touched(t0 + 60 * MS);
    let s = lab.at(t0 + 60 * MS, &last);
    assert!(!s.held, "{s:#?}");
    assert_eq!(s.text, own(&last), "every held line");
    assert!(!lab.scene.settles());
}

/// The same with the card shown at its block's first row: its last layout
/// is held no longer than the key.
#[test]
fn a_key_in_an_early_cards_settle_shows_every_held_line_at_once() {
    let mut held = 0;
    for said in [4, 30, 80] {
        for at in (0..200u32).step_by(8) {
            let l = Layout { said, ..OPENCODE };
            let mut lab = Lab::new(40, 60);
            lab.scene.early(When::ByDefault);
            lab.scene.settle = SETTLE;
            lab.cursor = (INPUT, true);
            let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
            lab.step(&screen(l, &talk, 1));
            for r in 1..N {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                assert_eq!(lab.step(&screen(l, &talk, 1)).bands.len(), 1);
            }
            talk.push(format!("  [tile:a1b2c3 {N:02}/{N:02}]"));
            lab.now += 45 * MS;
            let t0 = lab.now;
            let mut more = [(0, "  one."), (37, "  two."), (80, ASK)]
                .into_iter()
                .peekable();
            for ms in (0..=at).step_by(8) {
                while let Some((_, add)) = more.next_if(|(t, _)| *t <= ms) {
                    talk.extend([String::new(), add.to_owned()]);
                }
                lab.at(t0 + MS * ms, &screen(l, &talk, 1));
            }
            let settles = lab.scene.settles();
            held += usize::from(settles);
            lab.scene.touched(t0 + MS * at + MS);
            let last = screen(l, &talk, 1);
            let s = lab.at(t0 + MS * at + MS, &last);
            assert_eq!(s.text, own(&last), "said {said} key at {at} ms");
            assert!(!lab.scene.settles());
        }
    }
    assert!(held > 0, "no frame held lines: the test tests nothing");
}

/// The window a row taller while an early card is shown, its block ended on
/// the agent's old screen and a line typed under it, then the agent's screen
/// drawn for the new size: from that drawing the agent's box shows where the
/// agent has it, and no frame the clock alone brings in the settle moves it.
/// With no resize, the settle holds that line as before.
#[test]
fn a_settle_after_a_resize_shows_the_box_where_the_agent_draws_it() {
    settle_after_a_resize(None);
    settle_after_a_resize(Some(15));
}

/// The same with the window a row taller just before the card's first
/// frame, at the block's first row: the resize counts as one under the
/// card, though the block ends more than [`REDRAW`] after it.
#[test]
fn a_settle_after_a_resize_before_a_cards_first_frame_shows_the_box_where_the_agent_draws_it() {
    settle_after_a_resize(Some(1));
}

/// The window a row taller while Pi's block is typed with its card in its
/// own place, over Pi's box pinned to the foot, Pi typing on its old screen,
/// a line typed under the block's end, then Pi's screen drawn for the
/// window's size: the box stands where Pi has it from that drawing, and no
/// frame the clock alone brings in the settle moves it.
#[test]
fn a_settle_after_a_resize_over_pis_box_in_its_own_place_shows_it_where_pi_draws_it() {
    let pi = Layout { pi: true, ..FULL };
    for at in [None, Some(15), Some(21)] {
        own_place_settle_after_a_resize((pi, "~/work"), (30, N), at, 41, &["", "  T"]);
    }
}

/// The same over a plain box pinned to the foot: one line under the block
/// or two, the window one row taller or two.
#[test]
fn a_settle_after_a_resize_over_a_box_pinned_to_the_foot_in_its_own_place_shows_it_where_it_is_drawn()
 {
    for at in [None, Some(15), Some(21)] {
        own_place_settle_after_a_resize((FULL, "+ box"), (30, N), at, 41, &["", "  T"]);
        own_place_settle_after_a_resize((FULL, "+ box"), (30, N), at, 41, &["  T"]);
        own_place_settle_after_a_resize((FULL, "+ box"), (30, N), at, 42, &["", "  T"]);
    }
}

/// The same with a conversation too short to scroll: the box goes down by
/// every row the window gained, the lines over it where they were.
#[test]
fn a_settle_after_a_resize_over_a_pinned_box_and_a_short_conversation_shows_it_where_it_is_drawn() {
    let pi = Layout { pi: true, ..FULL };
    for to in [41, 44, 48] {
        for at in [None, Some(15), Some(21)] {
            own_place_settle_after_a_resize((pi, "~/work"), (5, N), at, to, &["", "  T"]);
            own_place_settle_after_a_resize((FULL, "+ box"), (5, N), at, to, &["  T"]);
        }
    }
}

/// The same over a box pinned to the foot with a blank row under it, as
/// under `OpenCode`'s spinner: the agent's screen for the window's size has
/// that row blank again.
#[test]
fn a_settle_after_a_resize_over_a_pinned_box_with_a_blank_row_under_it_shows_it_where_it_is_drawn()
{
    let over = Layout { rows: 39, ..FULL };
    for said in [30, 5] {
        for at in [None, Some(15), Some(21)] {
            own_place_settle_after_a_resize((over, "+ box"), (said, N), at, 41, &["", "  T"]);
        }
    }
}

/// The same where the block's last row is the only one it takes after its
/// card's first frame, the window taller before that row: the box stayed on
/// its row at that one.
#[test]
fn a_settle_after_a_resize_before_the_only_row_under_a_cards_first_frame_shows_the_box_where_it_is_drawn()
 {
    let pi = Layout { pi: true, ..FULL };
    for at in [None, Some(3)] {
        own_place_settle_after_a_resize((pi, "~/work"), (30, 3), at, 41, &["", "  T"]);
        own_place_settle_after_a_resize((FULL, "+ box"), (30, 3), at, 42, &["  T"]);
        own_place_settle_after_a_resize((FULL, "+ box"), (5, 3), at, 41, &["  T"]);
    }
}

/// The same with the window taller before the card's first frame, which a
/// card in its own place has at its block's second row: before the block's
/// first row, and between its first and its second.
#[test]
fn a_settle_after_a_resize_before_a_cards_first_frame_in_its_own_place_shows_the_box_where_it_is_drawn()
 {
    let pi = Layout { pi: true, ..FULL };
    for at in [None, Some(1), Some(2)] {
        for n in [4, 6, 8] {
            own_place_settle_after_a_resize((pi, "~/work"), (30, n), at, 41, &["", "  T"]);
            own_place_settle_after_a_resize((pi, "~/work"), (5, n), at, 44, &["", "  T"]);
            own_place_settle_after_a_resize((FULL, "+ box"), (30, n), at, 42, &["  T"]);
        }
    }
}

/// A block of three rows over Pi's box pinned to the foot, its second row
/// whole and its third half typed in one look, its card's first frame: the
/// block takes no row after that frame. The window a row taller, Pi on its
/// old screen as the third row ends, a line typed under the block, then
/// Pi's screen drawn for the window's size: the box stands where Pi has it
/// from that drawing, and no frame the clock alone brings moves it.
#[test]
fn a_settle_after_a_resize_over_a_block_that_takes_no_row_under_its_card_shows_the_box_where_pi_draws_it()
 {
    let pi = Layout { pi: true, ..FULL };
    let looks = [(1, 0), (2, 10)];
    no_row_under_a_card_settle_after_a_resize((pi, "~/work"), (30, 3), &looks, Some(2), 41);
}

/// The same for a block of any height whose rows from the second to the
/// last but one come in one look with the last half typed, its card's first
/// frame: over Pi's box and a plain one pinned to the foot, the
/// conversation full or too short to scroll, the window taller before the
/// block's first row, before that frame or after it, or not at all.
#[test]
fn a_settle_after_a_resize_over_a_block_whose_rows_come_with_its_cards_first_frame_shows_the_box_where_it_is_drawn()
 {
    for at in [None, Some(0), Some(1), Some(2)] {
        for n in [3, 4, 6, N] {
            for (over, said, to) in PINNED {
                let looks = [(1, 0), (n - 1, 10)];
                no_row_under_a_card_settle_after_a_resize(over, (said, n), &looks, at, to);
            }
        }
    }
}

/// The same where no look shows a whole row of the block before its card's
/// first frame: all its rows but the last come in one look with the last
/// half typed, after half its first token or after none of it. Where the
/// box stood before the block's first row tells that it stands.
#[test]
fn a_settle_after_a_resize_over_a_block_first_seen_at_its_cards_first_frame_shows_the_box_where_it_is_drawn()
 {
    for n in [3, 4, 6, N] {
        for (over, said, to) in PINNED {
            for looks in [&[(n - 1, 10)][..], &[(0, 10), (n - 1, 10)]] {
                for at in std::iter::once(None).chain((0..=looks.len()).map(Some)) {
                    no_row_under_a_card_settle_after_a_resize(over, (said, n), looks, at, to);
                }
            }
        }
    }
}

/// Boxes pinned to the foot, each with its line, the lines of conversation
/// over it, full or too short to scroll, and the rows the window is made:
/// Pi's and a plain one.
const PINNED: [((Layout, &str), usize, u16); 6] = {
    let pi = Layout { pi: true, ..FULL };
    [
        ((pi, "~/work"), 30, 41),
        ((pi, "~/work"), 30, 44),
        ((pi, "~/work"), 5, 41),
        ((pi, "~/work"), 5, 44),
        ((FULL, "+ box"), 30, 42),
        ((FULL, "+ box"), 5, 42),
    ]
};

/// A block of `n` rows typed with its card in its own place over the box of
/// `l`, pinned to the foot, its line `shell`, after `said` lines of
/// conversation: one look for each of `looks`, the block's whole rows in it
/// and the characters of the next, the last of them its card's first frame
/// with every row but the last, then the last row whole, so the block takes
/// no row after that frame. The window `to` rows before look `at` of those
/// (as it was with `None`), the agent typing on its old screen, a line
/// typed under the block's end, then the agent's screen drawn for the
/// window's size. The box stands where the agent has it from that drawing,
/// and no frame the clock alone brings moves it; with no resize, the settle
/// holds the line as before.
fn no_row_under_a_card_settle_after_a_resize(
    (l, shell): (Layout, &str),
    (said, n): (usize, u16),
    looks: &[(u16, usize)],
    at: Option<usize>,
    to: u16,
) {
    let boxed = |rows: &[String]| rows.iter().position(|r| r == shell);
    let case = format!("{shell:?}, {said} said, {n} rows as {looks:?}, resize at {at:?} to {to}");
    let row = |r: u16| format!("  [tile:a1b2c3 {r:02}/{n:02}]");
    let mut lab = Lab::new(40, 60);
    lab.card_rows = n;
    lab.scene.early(When::ByDefault);
    lab.scene.settle = SETTLE;
    lab.cursor = (INPUT, true);
    let said: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(l, &said, 1));
    let typed = |(rows, half): (u16, usize)| {
        let mut talk = said.clone();
        talk.extend((1..=rows).map(row));
        talk.extend((half > 0).then(|| row(rows + 1)[..half].to_owned()));
        talk
    };
    let looks: Vec<_> = looks.iter().copied().chain([(n, 0)]).map(typed).collect();
    let mut was = &said;
    for (i, talk) in looks.iter().enumerate() {
        if at == Some(i) {
            // The agent types on its old screen, blank rows under it.
            lab.scene.resized();
            lab.rows = to;
            lab.step(&screen(l, was, 1));
        }
        // Its card's first frame is the look before the last.
        let rise = lab.scene.ahead.as_ref().map(|a| a.rise);
        let own = (i + 1 == looks.len()).then_some(Rise::WithAgent);
        assert_eq!(rise, own, "{case}: own place, look {i}");
        lab.step(&screen(l, talk, 1));
        was = talk;
    }
    let mut talk = was.clone();
    talk.extend([String::new(), "  T".to_owned()]);
    let s = lab.step(&screen(l, &talk, 1));
    assert_eq!(boxed(&s.text), boxed(&s.live), "{case}");
    assert!(lab.scene.settles(), "{case}: the line is held");
    // The agent's screen for the window's size.
    let grown = lab.rows - 40;
    let l = Layout {
        rows: l.rows + grown,
        ..l
    };
    lab.cursor.0 += grown;
    let drawn = screen(l, &talk, 1);
    let s = lab.step(&drawn);
    let row = boxed(&s.live);
    assert_eq!(boxed(&s.text), row, "{case}: at the drawing");
    assert_eq!(lab.scene.settles(), at.is_none(), "{case}: at the drawing");
    let t0 = lab.now;
    for ms in (8..=300).step_by(8) {
        let s = lab.at(t0 + MS * ms, &drawn);
        assert_eq!(boxed(&s.text), row, "{case}, {ms} ms on");
    }
}

/// A block of `n` rows typed with its card in its own place over the box of
/// `l`, pinned to the foot, its line `shell`, after `said` lines of
/// conversation: the window `to` rows at the block's row `at` (as it was
/// with `None`), the agent typing on its old screen, the lines `under` typed
/// under the block's end, then the agent's screen drawn for the window's
/// size. The box stands where the agent has it from that drawing, and no
/// frame the clock alone brings moves it; with no resize, the settle holds
/// the lines as before.
fn own_place_settle_after_a_resize(
    (l, shell): (Layout, &str),
    (said, n): (usize, u16),
    at: Option<u16>,
    to: u16,
    under: &[&str],
) {
    let boxed = |rows: &[String]| rows.iter().position(|r| r == shell);
    let case = format!("{shell:?}, {said} said, {n} rows, resize at {at:?} to {to}, {under:?}");
    let mut lab = Lab::new(40, 60);
    lab.card_rows = n;
    lab.scene.early(When::ByDefault);
    lab.scene.settle = SETTLE;
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(l, &talk, 1));
    for r in 1..=n {
        if at == Some(r) {
            // The agent types on its old screen, blank rows under it.
            lab.scene.resized();
            lab.rows = to;
            if r == n || lab.scene.ahead.is_none() {
                // A frame of the window's size before the block's last row,
                // or before its card's first frame.
                lab.step(&screen(l, &talk, 1));
            }
        }
        if r == n {
            let rise = lab.scene.ahead.as_ref().map(|a| a.rise);
            assert_eq!(rise, Some(Rise::WithAgent), "{case}: own place");
        }
        talk.push(format!("  [tile:a1b2c3 {r:02}/{n:02}]"));
        lab.step(&screen(l, &talk, 1));
    }
    talk.extend(under.iter().map(|u| (*u).to_owned()));
    let s = lab.step(&screen(l, &talk, 1));
    assert_eq!(boxed(&s.text), boxed(&s.live), "{case}");
    assert!(lab.scene.settles(), "{case}: the line is held");
    // The agent's screen for the window's size.
    let grown = lab.rows - 40;
    let l = Layout {
        rows: l.rows + grown,
        ..l
    };
    lab.cursor.0 += grown;
    let drawn = screen(l, &talk, 1);
    let s = lab.step(&drawn);
    let row = boxed(&s.live);
    assert_eq!(boxed(&s.text), row, "{case}: at the drawing");
    assert_eq!(lab.scene.settles(), at.is_none(), "{case}: at the drawing");
    let t0 = lab.now;
    for ms in (8..=300).step_by(8) {
        let s = lab.at(t0 + MS * ms, &drawn);
        assert_eq!(boxed(&s.text), row, "{case}, {ms} ms on");
    }
}

/// What tells a box that stands on its row from one that follows the text,
/// look by look, while a block is typed after `said` lines of conversation.
#[test]
fn a_box_stands_where_it_stayed_when_its_block_last_took_a_row() {
    type Look = (Grid, i32, u16);
    fn talk(said: usize, k: usize) -> Vec<String> {
        let mut s: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
        s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
        s
    }
    fn look(rows: u16, s: &[String], k: usize) -> Look {
        let to = s.iter().rposition(|l| l.contains("[tile:"));
        let to = to.map_or(0, |y| y + 1);
        let (to, k) = (to as u16, k as u16);
        (grid(rows, 60, s), i32::from(to - k), to)
    }
    // The agent's screen drawn for `drawn` rows of a window of `rows`, its
    // box pinned to that foot under the last lines of the conversation.
    fn pinned(rows: u16, drawn: usize, said: usize, k: usize) -> Look {
        let mut s = talk(said, k);
        let s = &mut s.split_off(s.len().saturating_sub(drawn - 3));
        s.resize(drawn - 2, String::new());
        s.extend(["+ box".into(), "status".into()]);
        look(rows, s, k)
    }
    // Its box right under the text, `cut` lines gone over the top.
    fn inline(rows: u16, cut: usize, said: usize, k: usize) -> Look {
        let mut s = talk(said, k).split_off(cut);
        s.extend([String::new(), "+ box".into(), "status".into()]);
        look(rows, &s, k)
    }
    let first = |(grid, top, to): Look| Stand::at(&grid, top, to, 60);
    let read = |stand: &mut Stand, (grid, top, to): Look| {
        stand.read(&grid, top, to, 60);
        stand.still
    };
    // Pinned to the foot: the block's row scrolls the lines up.
    let mut stand = first(pinned(40, 40, 36, 3));
    assert!(!stand.still, "nothing told at the first frame");
    assert!(!read(&mut stand, pinned(40, 40, 36, 3)), "nor with no row");
    assert!(read(&mut stand, pinned(40, 40, 36, 4)));
    assert!(
        read(&mut stand, pinned(40, 40, 36, 4)),
        "as told, with no row"
    );
    // The window a row taller, the agent on its old screen, a blank row
    // under its box.
    assert!(read(&mut stand, pinned(41, 40, 36, 5)));
    // Its screen drawn for the window's size, a row of the block with it:
    // its box went a row down, and stays there from the next row on.
    assert!(!read(&mut stand, pinned(41, 41, 36, 6)));
    assert!(read(&mut stand, pinned(41, 41, 36, 7)));
    // Pinned with rows free over it: the block's row takes one. First seen
    // on its old screen in a taller window, the same.
    for rows in [40, 41] {
        let mut stand = first(pinned(rows, 40, 5, 3));
        assert!(read(&mut stand, pinned(rows, 40, 5, 4)), "{rows} rows");
    }
    // Right under the text: the box goes down with each row.
    let mut stand = first(inline(40, 0, 5, 3));
    assert!(!read(&mut stand, inline(40, 0, 5, 4)));
    // On the foot of a full screen it stays, as one pinned there; the
    // window four rows taller, it goes down with the block's row.
    let mut stand = first(inline(40, 0, 34, 3));
    assert!(read(&mut stand, inline(40, 1, 34, 4)));
    assert!(
        read(&mut stand, inline(44, 1, 34, 4)),
        "as told, with no row"
    );
    assert!(!read(&mut stand, inline(44, 1, 34, 5)));
    // Cut off under the foot, nothing under the block: nothing stays.
    let cut = |k: usize| look(40, &talk(40, k).split_off(k), k);
    let mut stand = first(cut(3));
    assert!(!read(&mut stand, cut(4)));
    // From a look with no row of the block, its first rows are rows it
    // takes: pinned to the foot the box stayed, over a full conversation
    // or a short one; right under the text it went down with them.
    for said in [36, 5] {
        let mut stand = first(pinned(40, 40, said, 0));
        assert!(!stand.still, "nothing told with no row");
        assert!(read(&mut stand, pinned(40, 40, said, 2)), "{said} said");
    }
    let mut stand = first(inline(40, 0, 5, 0));
    assert!(!read(&mut stand, inline(40, 0, 5, 2)));
}

/// The same with the resize 800 ms before the block ends, past [`REDRAW`],
/// and with the block typed on for seconds after the resize, its rows
/// coming slower, so that the line under it is typed 1 s and 3 s after the
/// resize: however long before the block's end the resize came, the agent
/// still on its old screen there, the box stands where the agent has it
/// from its drawing, and the settle's end moves nothing.
#[test]
fn a_settle_after_a_resize_long_before_the_end_shows_the_box_where_the_agent_draws_it() {
    settle_after_a_resize(Some(5));
    for late in [1000, 3000] {
        settle_after_a_resize_by(Some(5), late);
    }
}

/// The window a row taller while an early card is shown, the agent's screen
/// drawn for the new size while the block is still typed, then a line typed
/// under the block's end: the settle holds that line as with no resize, the
/// box on the agent's row, and nothing moves while it holds or at its end.
#[test]
fn a_settle_after_a_resize_the_agent_drew_for_holds_as_with_none() {
    let boxed = |rows: &[String]| rows.iter().position(|r| r == "  ┃ + box");
    for (at, drew) in [
        (None, None),
        (Some(5), Some(7)),
        (Some(5), Some(18)),
        (Some(15), Some(17)),
    ] {
        let case = format!("resize at {at:?}, drawn at {drew:?}");
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        lab.scene.settle = SETTLE;
        lab.cursor = (INPUT, true);
        let mut l = OPENCODE;
        let mut talk: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
        lab.step(&screen(l, &talk, 1));
        for r in 1..N {
            if at == Some(r) {
                lab.scene.resized();
                lab.rows = 41;
            }
            if drew == Some(r) {
                l.rows = lab.rows;
                lab.cursor.0 = lab.rows - 4;
            }
            talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
            lab.step(&screen(l, &talk, 1));
        }
        talk.push(format!("  [tile:a1b2c3 {N:02}/{N:02}]"));
        lab.step(&screen(l, &talk, 1));
        talk.extend([String::new(), "  T".to_owned()]);
        let last = screen(l, &talk, 1);
        let s = lab.step(&last);
        let row = boxed(&s.live);
        assert_eq!(boxed(&s.text), row, "{case}");
        assert!(lab.scene.settles(), "{case}: the line is held");
        let t0 = lab.now;
        for ms in (8..=300).step_by(8) {
            let s = lab.at(t0 + MS * ms, &last);
            assert_eq!(boxed(&s.text), row, "{case}, {ms} ms on");
        }
    }
}

/// A block typed with its card ahead, the window a row taller at its row
/// `at` (none with `None`), the agent typing on its old screen, a line typed
/// under the block's end, then the agent's screen drawn for the window's
/// size: the box stands where the agent has it from that drawing.
fn settle_after_a_resize(at: Option<u16>) {
    settle_after_a_resize_by(at, 0);
}

/// The same, the block's rows after the resize coming so that the line
/// under it is typed `late` ms after the resize; with 0, all 45 ms apart.
fn settle_after_a_resize_by(at: Option<u16>, late: u32) {
    let boxed = |rows: &[String]| rows.iter().position(|r| r == "  ┃ + box");
    let resize = at.is_some();
    let case = format!("resize at {at:?}, the line {late} ms after it");
    let mut lab = Lab::new(40, 60);
    lab.scene.early(When::ByDefault);
    lab.scene.settle = SETTLE;
    lab.cursor = (INPUT, true);
    let mut talk: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(OPENCODE, &talk, 1));
    let mut pace = 45 * MS;
    let mut resized = None;
    for r in 1..N {
        if at == Some(r) {
            // The agent types on its old screen, a blank row under it.
            lab.scene.resized();
            lab.rows = 41;
            resized = Some(lab.now);
            if late > 0 {
                // Its rows from here to its last but one; its last and the
                // line under it 45 ms apart, as ever.
                pace = (late - 90) * MS / u32::from(N - r);
            }
        }
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        let s = lab.at(lab.now + pace, &screen(OPENCODE, &talk, 1));
        assert_eq!(s.bands.len(), 1, "{case}");
    }
    talk.push(format!("  [tile:a1b2c3 {N:02}/{N:02}]"));
    lab.step(&screen(OPENCODE, &talk, 1));
    talk.extend([String::new(), "  T".to_owned()]);
    let s = lab.step(&screen(OPENCODE, &talk, 1));
    if let Some(t) = resized.filter(|_| late > 0) {
        let after = lab.now - t;
        assert!(after + 5 * MS >= late * MS, "{case}: {after:?}");
    }
    assert_eq!(boxed(&s.text), boxed(&s.live), "{case}");
    assert!(lab.scene.settles(), "{case}: the line is held");
    // The agent's screen for the window's size.
    let l = Layout {
        rows: lab.rows,
        ..OPENCODE
    };
    lab.cursor.0 = lab.rows - 4;
    let drawn = screen(l, &talk, 1);
    let s = lab.step(&drawn);
    let row = boxed(&s.live);
    assert_eq!(boxed(&s.text), row, "{case}: at the drawing");
    assert_eq!(lab.scene.settles(), !resize, "{case}");
    let t0 = lab.now;
    for ms in (8..=300).step_by(8) {
        let s = lab.at(t0 + MS * ms, &drawn);
        assert_eq!(boxed(&s.text), row, "{case}, {ms} ms on");
    }
}

/// The window a row taller early in the block of a card in its own place
/// over Claude Code's box, which follows the text, the agent's screen drawn
/// for the new size by the next row: the block grows on for seconds, or the
/// resize comes at its last row but one and the agent is quiet for 2 s, and
/// the lines that come under it once it ends settle as with no resize, the
/// box moving once.
#[test]
fn a_settle_long_after_a_resize_and_its_redraw_holds_as_with_none() {
    let last = usize::from(N) - 1;
    for (at, quiet) in [(4, 45), (last, 2000)] {
        claude_settle_after_a_resize(at, quiet);
    }
}

/// The same with the resize at the block's last row but one and the block
/// ending 45, 200 or 400 ms after the agent's quiet, within [`REDRAW`] of
/// the first look after it: Claude Code's screen is drawn for the new size
/// by then, and its box follows the lines, so the settle holds as with no
/// resize, the box moving once.
#[test]
fn a_settle_soon_after_a_resize_over_claude_codes_box_holds_as_with_none() {
    let last = usize::from(N) - 1;
    for quiet in [45, 200, 400] {
        claude_settle_after_a_resize(last, quiet);
    }
}

/// The same with the block's rows coming at once, all but the last and
/// half of that in one look, its card's first frame, after its first row,
/// half its first token or none of it, the window a row taller before any
/// of those looks: Claude Code's box went down with the rows, so the
/// settle holds as with no resize, the box moving once.
#[test]
fn a_settle_soon_after_a_resize_over_claude_codes_box_holds_as_with_none_when_its_rows_come_at_once()
 {
    let most = usize::from(N) - 1;
    for looks in [
        &[(most, 10)][..],
        &[(0, 10), (most, 10)],
        &[(1, 0), (most, 10)],
    ] {
        let mut seen = Vec::new();
        for at in std::iter::once(None).chain((0..=looks.len()).map(Some)) {
            let mut lab = Lab::new(40, 60);
            lab.scene.early(When::ByDefault);
            lab.scene.settle = SETTLE;
            let mut was = claude_inline(0, &[]);
            lab.cursor = (was.1, true);
            lab.step(&was.0);
            for (i, (rows, half)) in looks.iter().chain([&(most + 1, 0)]).enumerate() {
                if at == Some(i) {
                    lab.scene.resized();
                    lab.rows = 41;
                    lab.step(&was.0);
                }
                // Whole rows, and the next as far as it is typed.
                was = claude_inline(rows + usize::from(*half > 0), &[]);
                if *half > 0 {
                    was.0[6 + rows].truncate(*half);
                }
                lab.cursor = (was.1, true);
                lab.step(&was.0);
            }
            let t0 = lab.now + 45 * MS;
            let (mut held, mut moves, mut row) = (false, 0, None);
            let mut under = Vec::new();
            for ms in (0..=420u32).step_by(8) {
                under.extend((ms == 0).then(|| "  ⎿  one.".to_owned()));
                under.extend((ms == 40).then(|| "  two.".to_owned()));
                let (s, cursor) = claude_inline(usize::from(N), &under);
                lab.cursor = (cursor, true);
                let f = lab.at(t0 + MS * ms, &s);
                held |= lab.scene.settles();
                let now = row_of(&f.text, CLAUDE_STATUS);
                moves += usize::from(row.is_some_and(|y| y != now));
                row = Some(now);
            }
            seen.push((held, moves));
        }
        assert_eq!(
            seen[0],
            (true, 1),
            "{looks:?}: held, and the box moved once"
        );
        for (at, with) in seen.iter().enumerate().skip(1) {
            assert_eq!(*with, seen[0], "{looks:?}, resize at {}: as none", at - 1);
        }
    }
}

/// Claude Code's block typed with its card in its own place, the window a
/// row taller at its row `at`, quiet for `quiet` ms, then three lines under
/// it: with a resize as with none, the settle holds and the box moves once.
fn claude_settle_after_a_resize(at: usize, quiet: u32) {
    let mut seen = Vec::new();
    for resize in [false, true] {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        lab.scene.settle = SETTLE;
        for k in 0..usize::from(N) {
            if resize && k == at {
                lab.scene.resized();
                lab.rows = 41;
            }
            let (s, cursor) = claude_inline(k, &[]);
            lab.cursor = (cursor, true);
            lab.at(lab.now + 250 * MS, &s);
        }
        let t0 = lab.now + quiet * MS;
        let (mut held, mut moves, mut was) = (false, 0, None);
        let mut under = Vec::new();
        let mut more = [(0, "  ⎿  one."), (37, "  two."), (80, "  three.")]
            .into_iter()
            .peekable();
        for ms in (0..=420u32).step_by(8) {
            while let Some((_, add)) = more.next_if(|(t, _)| *t <= ms) {
                under.push(add.to_owned());
            }
            let (s, cursor) = claude_inline(usize::from(N), &under);
            lab.cursor = (cursor, true);
            let f = lab.at(t0 + MS * ms, &s);
            held |= lab.scene.settles();
            let row = row_of(&f.text, CLAUDE_STATUS);
            moves += usize::from(was.is_some_and(|y| y != row));
            was = Some(row);
        }
        seen.push((held, moves));
    }
    let case = format!("resize at {at}, quiet {quiet} ms");
    assert_eq!(seen[0], (true, 1), "{case}: held, and the box moved once");
    assert_eq!(seen[1], seen[0], "{case}: a resize as none");
}

/// Codex's block typed with its card shown ahead (asked for), the window
/// `rows` tall at its row `at`, Codex's box drawn under the text into the
/// rows it adds at once, quiet for `quiet` ms, then three lines under the
/// block: its screen drawn for the new size before the block ends, its box
/// on another row than at the resize, the settle is not given up for the
/// resize. Two rows taller, it holds the lines and the box moves once, to
/// where Codex has it. Eight rows taller, more blank rows under the box than
/// stand under one at the foot, the card stays in its layout from before
/// the resize to the block's end, and the lines show as Codex has them, as
/// they did before the settle after a resize was marked.
#[test]
fn a_settle_long_after_a_resize_codex_drew_for_holds_as_with_none() {
    let last = usize::from(N) - 1;
    for (at, quiet, rows) in [(last, 800, 42), (last, 2000, 42), (last, 800, 48)] {
        let case = format!("resize at {at} to {rows} rows, quiet {quiet} ms");
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::Always);
        lab.scene.settle = SETTLE;
        let mut off = 0;
        for k in 0..usize::from(N) {
            if k == at {
                lab.scene.resized();
                lab.rows = rows;
            }
            lab.now += 250 * MS;
            lab.show(&codex_inline(lab.rows, k, &[], &mut off));
        }
        let rise = lab.scene.ahead.as_ref().map(|a| a.rise);
        assert_eq!(rise, Some(Rise::Ahead), "{case}: shown ahead");
        let t0 = lab.now + quiet * MS;
        let (mut held, mut moves, mut was) = (false, 0, None);
        let mut under = Vec::new();
        let mut more = [(0, "  one."), (37, "  two."), (80, "  three.")]
            .into_iter()
            .peekable();
        let mut f = None;
        for ms in (0..=420u32).step_by(8) {
            while let Some((_, add)) = more.next_if(|(t, _)| *t <= ms) {
                under.push(add.to_owned());
            }
            lab.now = t0 + MS * ms;
            let s = lab.show(&codex_inline(lab.rows, usize::from(N), &under, &mut off));
            held |= lab.scene.settles();
            let row = row_of(&s.text, CODEX_PROMPT);
            moves += usize::from(was.is_some_and(|y| y != row));
            was = Some(row);
            f = Some(s);
        }
        let f = f.expect("a frame");
        let notes = lab.scene.notes();
        assert!(!notes.contains(&"settle: resized"), "{case}: {notes:?}");
        assert_eq!(
            row_of(&f.text, CODEX_PROMPT),
            row_of(&f.live, CODEX_PROMPT),
            "{case}"
        );
        if rows == 48 {
            assert!(notes.contains(&"early: kept at a resize"), "{case}");
            assert_eq!((held, moves), (false, 2), "{case}: as Codex has them");
            continue;
        }
        assert!(held, "{case}: the lines are held");
        assert_eq!(moves, 1, "{case}: the box moved once");
    }
}

/// Codex's input row.
const CODEX_PROMPT: &str = "\u{203a} Ask";

/// Codex on the main screen: a conversation, `k` rows of the block, the
/// lines it adds under them, and its box under those, which follows the
/// text, its empty rows in a colour of their own; `off` rows of it gone up
/// over the screen's top, which a taller window does not bring back, so
/// the box follows the text into the rows it adds.
fn codex_inline(rows: u16, k: usize, under: &[String], off: &mut usize) -> Grid {
    let mut s: Vec<String> = (1..=40).map(|i| format!("  line {i}")).collect();
    s.push("\u{2022} Here is the chart.".into());
    s.extend((1..=k).map(|r| format!("  [tile:a1b2c3 {r:02}/{N:02}]")));
    s.extend(under.iter().cloned());
    s.extend([String::new(), String::new(), CODEX_PROMPT.into()]);
    s.extend([String::new(), "  model".into()]);
    *off = (*off).max(s.len().saturating_sub(usize::from(rows)));
    s.drain(..*off);
    let prompt = s.len() as u16 - 3;
    let mut live = grid(rows, 60, &s);
    for y in [prompt - 1, prompt + 1] {
        let at = usize::from(y) * 60;
        for c in &mut live.cells[at..at + 60] {
            c.style.bg = Colour::Idx(8);
        }
    }
    (live.cursor.row, live.cursor.shown) = (prompt, true);
    live
}

/// However the lines under a block keep coming, none of them is held past
/// 200 ms after its block ended, on either path.
#[test]
fn no_line_under_a_block_is_held_past_200_ms() {
    for when in [When::Never, When::ByDefault] {
        for every in [8u32, 20, 50, 129] {
            let l = Layout {
                said: 30,
                opencode: when != When::Never,
                ..FULL
            };
            let mut lab = Lab::new(40, 60);
            lab.scene.early(when);
            lab.scene.settle = SETTLE;
            lab.cursor = (INPUT, when != When::Never);
            let mut talk: Vec<String> = (1..=30).map(|i| format!("  line {i}")).collect();
            lab.step(&screen(l, &talk, 1));
            for r in 1..N {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                lab.step(&screen(l, &talk, 1));
            }
            talk.push(format!("  [tile:a1b2c3 {N:02}/{N:02}]"));
            lab.now += 45 * MS;
            let t0 = lab.now;
            for ms in (0..=600u32).step_by(4) {
                if ms % every == 0 {
                    talk.push(format!("  reply line {ms}"));
                }
                let last = screen(l, &talk, 1);
                let s = lab.at(t0 + MS * ms, &last);
                if MS * ms >= SETTLE.1 {
                    assert_eq!(s.text, own(&last), "{when:?} every {every} ms, at {ms} ms");
                }
            }
        }
    }
}

/// One step late anywhere in the entrance, by less than a frame up to just under
/// its whole length, the loop on time before and after: every frame plays once,
/// in order, each after the late one its own 50 ms, the settled card as late as
/// that step was (ADR-113). A bound shorter than the whole entrance would leave
/// frames out of a step 200 to 350 ms late.
#[test]
fn a_step_late_by_up_to_the_whole_entrance_keeps_every_frame() {
    for at in 1u32..=7 {
        for late in [20u32, 70, 113, 200, 300, 349] {
            let mut lab = Lab::new(40, 60);
            let all = typed(FULL, N);
            for s in &all {
                lab.step(s);
            }
            let (t0, last) = (lab.now, all[all.len() - 1].clone());
            let mut seen = Vec::new();
            for k in 0..at {
                let s = lab.at(t0 + STEP * k, &last);
                seen.push((STEP * k, s.bands[0].3));
            }
            let mut now = t0 + STEP * at + late * MS;
            loop {
                let s = lab.at(now, &last);
                seen.push((now - t0, s.bands[0].3));
                match s.next {
                    Some(next) if seen.len() < 40 => now = next,
                    _ => break,
                }
            }
            let mut steps: Vec<u8> = seen.iter().map(|s| s.1).collect();
            steps.dedup();
            assert_eq!(
                steps,
                (1..=9).collect::<Vec<u8>>(),
                "step {at} {late} ms late: {seen:?}"
            );
            let settled = seen.iter().find(|s| s.1 == 9).map(|s| s.0);
            let main = 400 * MS
                + if late >= 50 {
                    late * MS
                } else {
                    Duration::ZERO
                };
            assert_eq!(settled, Some(main), "step {at} {late} ms late: {seen:?}");
        }
    }
}

/// A row of a block that a resize left at the screen's foot, under the block
/// that shows that row or later ones, is a leftover. The end of a block
/// parted by a line over it, and a block typed again, are not.
#[test]
fn a_row_of_the_block_left_under_it_is_a_leftover_and_a_parted_end_is_not() {
    let token = |r: u16| format!("  [tile:c0ffee {r:02}/30]");
    let leftover = |rows: &[Option<u16>]| {
        let lines: Vec<String> = rows
            .iter()
            .map(|r| r.map_or_else(|| "  A line.".to_owned(), token))
            .collect();
        let look = frame::read(&grid(20, 40, &lines), 40, &mut |id| card(id, 30));
        look.blocks
            .iter()
            .map(|b| super::stale(&look, b))
            .collect::<Vec<_>>()
    };
    let rows = |from: u16, to: u16| (from..=to).map(Some).collect::<Vec<_>>();
    // Rows 20 to 30 of 30 in view, and row 7 under the box, of the old screen.
    let old = [rows(20, 30), vec![None], vec![Some(7)]].concat();
    assert_eq!(leftover(&old), [false, true]);
    // Rows 1 to 10, a line over the next, and rows 11 and 12 typed under it.
    let parted = [rows(1, 10), vec![None], rows(11, 12)].concat();
    assert_eq!(leftover(&parted), [false, false]);
    // The same, a row hidden under the line.
    let hidden = [rows(1, 10), vec![None], rows(12, 13)].concat();
    assert_eq!(leftover(&hidden), [false, false]);
    // A block typed again under itself begins at its first row.
    let again = [rows(1, 5), vec![None], rows(1, 2)].concat();
    assert_eq!(leftover(&again), [false, false]);
}

/// A card at the screen's foot whose first row a dialog then covers keeps
/// its band: its rows under the dialog stand where the scene saw the block.
/// A row of the block left at the foot after the block went up and off the
/// screen draws none: the scene saw the block's top higher.
#[test]
fn a_row_at_the_foot_of_a_block_seen_higher_draws_no_card_and_a_dialog_s_does() {
    let token = |r: u16| format!("  [tile:c0ffee {r:02}/05]");
    let talk = |n: usize| (0..n).map(|i| format!("  Line {i}.")).collect::<Vec<_>>();
    let id = u32::from_str_radix("c0ffee", 16).unwrap();
    let card_rows = |s: &Shown| {
        s.bands
            .iter()
            .filter(|b| b.0 == id)
            .map(|b| (b.1, b.2))
            .collect::<Vec<_>>()
    };

    let mut lab = Lab::new(10, 60);
    lab.card_rows = 5;
    let whole = [talk(5), (1..=5).map(token).collect()].concat();
    assert_eq!(card_rows(&lab.step(&whole)), [(5, 5)]);
    let mut dialog = whole.clone();
    dialog[5] = "  +---- allow this? ----+".into();
    assert_eq!(card_rows(&lab.step(&dialog)), [(6, 4)]);

    let mut lab = Lab::new(10, 60);
    lab.card_rows = 5;
    let high = [talk(1), (1..=5).map(token).collect(), talk(4)].concat();
    assert_eq!(card_rows(&lab.step(&high)), [(1, 5)]);
    let gone = [talk(9), vec![token(3)]].concat();
    assert_eq!(card_rows(&lab.step(&gone)), []);
}

/// Claude Code on the main screen as [`claude_inline`], with `prompt` typed
/// in its box and `below` drawn under the box in place of its status line,
/// as its slash-command list is.
fn claude_inline_below(
    k: usize,
    under: &[String],
    prompt: &str,
    below: &[String],
) -> (Vec<String>, u16) {
    let (mut s, cursor) = claude_inline(k, under);
    s.truncate(usize::from(cursor));
    s.push(format!("❯ {prompt}"));
    s.push("─".repeat(60));
    s.extend(below.iter().cloned());
    (s, cursor)
}

/// The person's Escape stops Claude Code's first chart at its 8th row, and
/// within milliseconds Claude prints its "Interrupted" line under the cut
/// block, in the same update as the last rows that were on their way, none
/// to two of them: from the frame it first shows in, the line never moves,
/// and the box never goes up.
#[test]
fn claude_codes_interrupted_line_never_moves_once_shown() {
    const LINE: &str = "  ⎿  Interrupted · What should Claude do instead?";
    for more in 0..=2 {
        let mut lab = Lab::new(40, 60);
        lab.scene.early(When::ByDefault);
        let mut shown = None;
        for k in 0..=8 {
            let (s, cursor) = claude_inline(k, &[]);
            lab.cursor = (cursor, true);
            shown = Some(lab.step(&s));
        }
        let was = shown.expect("a frame");
        let kept = row_of(&was.text, CLAUDE_STATUS).expect("the status line");
        let t = lab.now;
        lab.scene.interrupt(t);
        let under = vec![LINE.to_owned()];
        let (s, cursor) = claude_inline(8 + more, &under);
        lab.cursor = (cursor, true);
        let mut f = lab.at(t + 5 * MS, &s);
        let mut first: Option<usize> = None;
        let mut was = kept;
        for i in 0..30 {
            let at = row_of(&f.text, LINE);
            let ms = (f.at - t).as_millis();
            match (first, at) {
                (None, Some(y)) => first = Some(y),
                (Some(y), at) => assert_eq!(
                    at,
                    Some(y),
                    "{more} more, {ms} ms, frame {i}: {:#?}",
                    f.text
                ),
                (None, None) => {}
            }
            let status = row_of(&f.text, CLAUDE_STATUS).expect("the status line");
            assert!(
                status >= was,
                "{more} more, {ms} ms, frame {i}: the box up {:#?}",
                f.text
            );
            was = status;
            f = lab.step(&s);
        }
        assert!(first.is_some(), "{more} more: the line never showed");
    }
}

/// On a 24-row screen Claude Code's first chart stops at its 2nd row with
/// the room keeping the box at the foot. The person types `/`, and Claude
/// draws its slash-command list, 8 rows, under its box, in the blank rows of
/// its own screen; then closes it. The box moves once at most, and only to
/// where the agent has it, as main shows it from the stop on; once the list
/// is closed it does not move.
#[test]
fn claude_codes_box_moves_once_at_most_when_it_grows_down_after_a_stop() {
    let menu: Vec<String> = (1..=8)
        .map(|i| format!("  /command{i}   what it does"))
        .collect();
    let status = vec![CLAUDE_STATUS.to_owned()];
    let interrupted = vec!["  ⎿  Interrupted · What should Claude do instead?".to_owned()];
    for esc in [false, true] {
        let mut lab = Lab::new(24, 60);
        lab.scene.early(When::ByDefault);
        for k in 0..=2 {
            let (s, cursor) = claude_inline(k, &[]);
            lab.cursor = (cursor, true);
            lab.step(&s);
        }
        let (s, _) = claude_inline(2, &[]);
        let t = lab.now;
        let stop = if esc {
            lab.scene.interrupt(t);
            t + INTERRUPTED
        } else {
            t + MOST
        };
        let f = lab.at(stop, &s);
        let at = row_of(&f.text, CLAUDE_STATUS);
        assert_eq!(at, Some(23), "{esc}: kept at the foot {:#?}", f.text);
        let mut was: Option<usize> = None;
        let mut frame = |lab: &mut Lab, prompt: &str, below: &[String], what: &str| {
            let (s, cursor) = claude_inline_below(2, &interrupted, prompt, below);
            lab.cursor = (cursor, true);
            let f = lab.step(&s);
            let line = format!("❯ {prompt}");
            let ours = row_of(&f.text, line.trim_end()).expect("our box");
            let theirs = row_of(&f.live, line.trim_end()).expect("the agent's");
            if !prompt.is_empty() {
                for item in below {
                    let shown = row_of(&f.text, item.trim_end());
                    let agent = row_of(&f.live, item.trim_end());
                    assert!(agent.is_some(), "{esc} {what}: {item} not on the agent's");
                    assert_eq!(
                        shown, agent,
                        "{esc} {what}: {item} not where the agent has it {:#?}",
                        f.text
                    );
                }
            }
            let moved = was.is_some_and(|w| w != ours);
            if moved {
                assert_eq!(
                    ours, theirs,
                    "{esc} {what}: moved, to the agent's {:#?}",
                    f.text
                );
            }
            was = Some(ours);
            usize::from(moved)
        };
        let mut moves = 0;
        for i in 0..3 {
            moves += frame(&mut lab, "", &status, &format!("before the list, {i}"));
        }
        for i in 0..10 {
            moves += frame(&mut lab, "/", &menu, &format!("the list, {i}"));
            assert!(moves <= 1, "{esc} the list, {i}: a second move");
        }
        let open = moves;
        for i in 0..10 {
            moves += frame(&mut lab, "", &status, &format!("the list closed, {i}"));
        }
        assert_eq!(moves, open, "{esc}: a move once the list is closed");
    }
}

/// TLC's trace of `CardStays` in `Two.cfg` without the resize (ADR-026,
/// the frame model's `hold_space`): a whole block, the line under it and
/// the space `OpenCode` opens for the next block come between two frames,
/// both cards known; under a conversation that fills the view the space is
/// kept off the screen in that very frame. The next block's first row is
/// held; a dialog over the held row shows the agent's own grid, the first
/// card in it; once the dialog goes the hold stands again. The first card,
/// once shown, stays. A conversation that does not fill the view leaves no
/// room to keep, and the same steps must keep the card too.
#[test]
fn a_card_shown_while_a_space_is_kept_stays_under_the_next_hold() {
    let has = |s: &Shown| s.bands.iter().any(|b| b.0 == 0x00a1_b2c3);
    for opens in [1, 2, 3, 4] {
        for said in [4, 12, 27, 36, 80] {
            let name = format!("opens {opens} said {said}");
            let l = Layout { said, ..OPENCODE };
            let mut lab = Lab::new(40, 60);
            lab.alternate = true;
            lab.cursor = (INPUT, true);
            let mut talk: Vec<String> = (1..=said).map(|i| format!("  line {i}")).collect();
            let mut tick = 0;
            let mut draw = |talk: &[String]| {
                tick += 1;
                screen(l, talk, tick)
            };
            lab.step(&draw(&talk));
            for id in ["a1b2c3", "0d0e0f"] {
                lab.scene
                    .expect(u32::from_str_radix(id, 16).expect("an id"));
            }
            let row = |id: &str, r: u16| format!("  [tile:{id} {r:02}/{N:02}]");
            talk.extend((1..=N).map(|r| row("a1b2c3", r)));
            talk.push("  done.".into());
            talk.push("  Here is the next.".into());
            talk.extend(std::iter::repeat_n(String::new(), opens));
            let mut log = vec![lab.step(&draw(&talk))];
            if said >= 36 {
                let s = &log[0];
                let live: Vec<String> = s.live.iter().map(|r| agents(r)).collect();
                assert_ne!(s.text, live, "{name}: the space is kept: {s:#?}");
            }
            talk.truncate(talk.len() - opens + 1);
            talk.push(row("0d0e0f", 1));
            let own = draw(&talk);
            let held = lab.step(&own);
            assert!(held.held, "{name}: the next block is held: {held:#?}");
            log.push(held);
            let at = own
                .iter()
                .position(|r| r.contains("0d0e0f"))
                .expect("its row");
            let mut covered = own.clone();
            for (y, r) in covered.iter_mut().enumerate().skip(at) {
                *r = format!("dialog {y}");
            }
            log.push(lab.step(&covered));
            for _ in 0..3 {
                log.push(lab.step(&draw(&talk)));
            }
            let first = log.iter().position(has);
            assert!(first.is_some(), "{name}: the first card shows: {log:#?}");
            assert!(
                first.is_some_and(|f| log[f..].iter().all(has)),
                "{name}: the first card stays: {log:#?}"
            );
        }
    }
}

/// A lab holding a block of `l`'s reply that never ends, three of its rows
/// typed; and the conversation.
fn held_open(l: Layout) -> (Lab, Vec<String>) {
    let mut lab = Lab::new(40, 60);
    let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(l, &talk, 1));
    for r in 1..=3 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        assert!(lab.step(&screen(l, &talk, 1)).held);
    }
    (lab, talk)
}

/// A question the agent draws under a block that is held and never ends,
/// and the person's key after it: the frame drawn before the key reaches
/// the agent shows the block as far as it is typed, every row of the
/// agent's where it has it, and the rows it types after are held no more. A
/// key with nothing drawn under the block answers nothing, and ends no
/// hold.
#[test]
fn a_key_after_a_question_under_a_held_block_ends_the_hold() {
    for (pinned, said) in [(true, 80), (true, 4), (false, 4), (false, 80)] {
        let l = Layout {
            said,
            pinned,
            ..FULL
        };
        let (mut lab, mut talk) = held_open(l);
        let t0 = lab.now;
        assert!(!lab.scene.settles(), "{said}: nothing is asked");
        lab.scene.touched(t0 + 20 * MS);
        let s = lab.at(t0 + 20 * MS, &screen(l, &talk, 1));
        assert!(s.held, "{said}: a key that answers nothing");
        talk.extend([String::new(), ASK.to_owned()]);
        let last = screen(l, &talk, 1);
        let s = lab.at(t0 + 40 * MS, &last);
        assert!(s.held && s.text.contains(&ASK.to_owned()), "{said}: {s:#?}");
        assert!(lab.scene.settles(), "{said}: a frame goes before a key");
        // The key that was before the question does not answer it.
        assert!(lab.at(t0 + 50 * MS, &last).held, "{said}");
        let _ = lab.scene.notes();
        lab.scene.touched(t0 + 60 * MS);
        let s = lab.at(t0 + 60 * MS, &last);
        assert!(!s.held, "{said}");
        assert_eq!(s.text, own(&last), "{said}: as far as it is typed");
        assert_eq!(lab.scene.notes(), ["hold: a key"], "{said}");
        assert!(!lab.scene.settles(), "{said}");
        // Its next rows show as the agent types them.
        let at = talk.len() - 2;
        talk.insert(at, format!("  [tile:a1b2c3 04/{N:02}]"));
        let more = screen(l, &talk, 1);
        let s = lab.at(t0 + 100 * MS, &more);
        assert_eq!((s.held, s.text), (false, own(&more)), "{said}");
    }
}

/// The person's wheel goes to the agent as a report, as a key does, and
/// answers nothing: a question under a held block is no reason to give the
/// block up at a wheel.
#[test]
fn a_wheel_after_a_question_under_a_held_block_ends_no_hold() {
    let (mut lab, mut talk) = held_open(FULL);
    let t0 = lab.now;
    talk.extend([String::new(), ASK.to_owned()]);
    let last = screen(FULL, &talk, 1);
    assert!(lab.at(t0 + 40 * MS, &last).held);
    lab.scene.wheel(t0 + 60 * MS);
    lab.scene.touched(t0 + 60 * MS);
    let s = lab.at(t0 + 60 * MS, &last);
    assert!(s.held, "{s:#?}");
    assert!(lab.scene.notes().is_empty());
    // A key after the wheel is a key.
    lab.scene.touched(t0 + 80 * MS);
    assert!(!lab.at(t0 + 80 * MS, &last).held);
}

/// A key at the instant of the frame that first showed the question came
/// after that frame, and answers it.
#[test]
fn a_key_at_the_instant_a_question_showed_answers_it() {
    let (mut lab, mut talk) = held_open(FULL);
    let t = lab.now + 40 * MS;
    talk.extend([String::new(), ASK.to_owned()]);
    let last = screen(FULL, &talk, 1);
    assert!(lab.at(t, &last).held);
    lab.scene.touched(t);
    let s = lab.at(t, &last);
    assert_eq!((s.held, s.text), (false, own(&last)));
}

/// In the agent's own view after the person's wheel a hold hides no row,
/// and what the agent draws under the block's rows in view is that view's:
/// no frame is drawn for a key, and a key ends no hold.
#[test]
fn a_key_in_the_agents_wheeled_view_ends_no_hold() {
    let (mut lab, s, mut up) = wheeled_at(0);
    assert!(s.held);
    let _ = lab.scene.notes();
    let under = up.iter().rposition(|l| l.contains("[tile:")).unwrap() + 1;
    assert_eq!(up[under], "");
    up[under] = "  6 more lines below".to_owned();
    let t = lab.now + 45 * MS;
    let s = lab.at(t, &up);
    assert!(s.held && s.text.contains(&up[under]), "{s:#?}");
    assert!(!lab.scene.settles());
    lab.scene.touched(t + 20 * MS);
    let s = lab.at(t + 20 * MS, &up);
    assert!(s.held, "{s:#?}");
    assert!(lab.scene.notes().is_empty());
}

/// A key that ends a settle, the block whole, ends no hold of a block still
/// typed: the first token of a block the agent begins right after it is
/// held as any other.
#[test]
fn a_key_in_the_settle_leaves_the_next_blocks_first_token_held() {
    let l = Layout { said: 4, ..FULL };
    let mut lab = Lab::new(40, 60);
    lab.scene.settle = SETTLE;
    let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(l, &talk, 1));
    for r in 1..=N {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        assert!(lab.step(&screen(l, &talk, 1)).held);
    }
    let t0 = lab.now;
    talk.extend([String::new(), ASK.to_owned()]);
    let last = screen(l, &talk, 1);
    assert!(lab.at(t0 + 40 * MS, &last).held);
    let _ = lab.scene.notes();
    lab.scene.touched(t0 + 60 * MS);
    assert!(!lab.at(t0 + 60 * MS, &last).held);
    assert!(lab.scene.notes().iter().all(|n| *n != "hold: a key"));
    talk.push("  [tile:c3d4e5 0".into());
    let next = screen(l, &talk, 1);
    let s = lab.at(t0 + 70 * MS, &next);
    assert!(s.held, "{s:#?}");
}

/// A status line under the block whose number counts, and a spinner that
/// turns, are no question: no frame is drawn for a key, and a key ends no
/// hold.
#[test]
fn a_line_that_only_turns_under_a_held_block_is_no_question() {
    let l = Layout {
        said: 4,
        status: true,
        ..FULL
    };
    let (mut lab, talk) = held_open(l);
    for tick in 2..12 {
        lab.scene.touched(lab.now + 45 * MS);
        let s = lab.step(&screen(l, &talk, tick));
        assert!(s.held, "tick {tick}: {s:#?}");
        assert!(!lab.scene.settles(), "tick {tick}");
    }
}

/// `rows` with the agent's box drawn as `with`.
fn in_box(rows: Vec<String>, with: &str) -> Vec<String> {
    let mine = |row: String| if row == "+ box" { with.to_owned() } else { row };
    rows.into_iter().map(mine).collect()
}

/// What the person types shows in the agent's box, as Claude Code's (`❯ `)
/// and Codex's (`› Ask`, its placeholder, which what is typed replaces)
/// echo it, with no word of the box's own beside it: that is no question,
/// so no frame is drawn for the next key and it ends no hold.
#[test]
fn typing_echoed_in_the_box_under_a_held_block_is_no_question() {
    let low = Layout {
        said: 4,
        pinned: false,
        ..FULL
    };
    let boxes = [("❯ ", "❯ "), ("› Ask Codex to do anything", "› ")];
    for l in [FULL, low] {
        for (empty, prompt) in boxes {
            let mut lab = Lab::new(40, 60);
            let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
            lab.step(&in_box(screen(l, &talk, 1), empty));
            for r in 1..=3 {
                talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
                assert!(lab.step(&in_box(screen(l, &talk, 1), empty)).held);
            }
            let _ = lab.scene.notes();
            let mut typed = String::new();
            for c in "hello you".chars() {
                lab.scene.sent(c.to_string().as_bytes());
                lab.scene.touched(lab.now + 45 * MS);
                typed.push(c);
                let echo = format!("{prompt}{typed}");
                let s = lab.step(&in_box(screen(l, &talk, 1), &echo));
                assert!(s.held, "{empty:?} {typed:?}: {s:#?}");
                assert!(
                    s.text.iter().any(|r| r == echo.trim_end()),
                    "{empty:?} {typed:?}"
                );
                assert!(!lab.scene.settles(), "{empty:?} {typed:?}");
            }
            assert!(lab.scene.notes().is_empty(), "{empty:?}");
        }
    }
}

/// `OpenCode`'s screen as it draws itself whole at each change, on its
/// alternate screen, a block of
/// [`HELD_N`] rows typed into it, and the window it is shown in: each step
/// looks once, and between steps every frame the scene asks for is drawn at
/// its time, no two closer than the pipe's floor.
struct Redrawn {
    scene: Scene,
    now: Duration,
    next: Option<Duration>,
    last: Option<Duration>,
    /// The window's rows and columns and what it shows: the agent's screen,
    /// cut at the foot or the edge, or with blank rows under it, when drawn
    /// for another size.
    rows: u16,
    cols: u16,
    lines: Vec<String>,
    cursor: (u16, bool),
    /// The rows and columns the agent draws for, the lines said before its
    /// reply, and how much of its reply it has typed.
    drawn: u16,
    wide: u16,
    said: Vec<String>,
    typed: usize,
    tick: usize,
    /// Its foot as `OpenCode`'s recordings have it
    /// (`fixtures/compose/foot/opencode-live.txt`): a line of hints under the
    /// box's border, and its last row blank.
    recorded: bool,
    shots: Vec<Boxed>,
}

/// One frame: when, whether it is held, and its rows; the agent's box line
/// and cursor in it, and in the window's own rows.
struct Boxed {
    at: Duration,
    held: bool,
    text: Vec<String>,
    shown: (Option<usize>, (u16, bool)),
    agent: (Option<usize>, (u16, bool)),
    /// The agent's screen as the window shows it.
    drawn: Vec<String>,
}

const HELD_N: u16 = 6;
const HELD_COLS: u16 = 58;
const HELD_BOX: &str = "  ┃ + box";
/// Shortest time between two frames, as the pipe's.
const HELD_FLOOR: Duration = Duration::from_millis(8);

impl Redrawn {
    /// One line said, the reply's block begun at once, early cards shown by
    /// default; the screen of `rows` rows drawn and looked at.
    fn new(rows: u16) -> Self {
        Self::with(rows, &["  line 1"], When::ByDefault)
    }

    /// The same with `OpenCode`'s foot as its recordings have it.
    fn recorded(rows: u16) -> Self {
        Self::drawn(rows, &["  line 1"], When::ByDefault, true)
    }

    /// The same with the lines `said`, early cards shown `when`.
    fn with(rows: u16, said: &[&str], when: When) -> Self {
        Self::drawn(rows, said, when, false)
    }

    fn drawn(rows: u16, said: &[&str], when: When, recorded: bool) -> Self {
        let mut scene = Scene::default();
        scene.entrance(Some(FRAMES), 8);
        scene.early(when);
        let mut s = Self {
            scene,
            now: Duration::ZERO,
            next: None,
            last: None,
            rows,
            cols: HELD_COLS,
            lines: Vec::new(),
            cursor: (0, false),
            drawn: rows,
            wide: HELD_COLS,
            said: said.iter().map(|l| (*l).to_owned()).collect(),
            typed: 0,
            tick: 0,
            recorded,
            shots: Vec::new(),
        };
        s.draw();
        s.look();
        s
    }

    /// The agent's conversation: the lines said, and the reply as typed.
    fn talk(&self) -> Vec<String> {
        let mut reply = String::new();
        for k in 1..=HELD_N {
            let _ = writeln!(reply, "  [tile:a1b2c3 {k:02}/{HELD_N:02}]");
        }
        reply.push_str("\n  The chart is above.");
        let mut talk = self.said.clone();
        let typed: String = reply.chars().take(self.typed).collect();
        talk.extend(typed.split('\n').map(str::to_owned));
        talk
    }

    /// The agent draws its whole screen for `drawn` rows: the conversation,
    /// a blank row, its box and a spinner, or hints and a blank row, pinned
    /// to the foot; its cursor in
    /// the box. The window shows it cut at its foot, or blank rows under it.
    fn draw(&mut self) {
        self.tick += 1;
        let mut foot: Vec<String> = ["  ┃", HELD_BOX, "  ┃", "  ╹▀▀▀▀▀▀▀"]
            .map(String::from)
            .to_vec();
        if self.recorded {
            foot.extend([
                format!("  spin {}  ctrl+p commands", self.tick),
                String::new(),
            ]);
        } else {
            foot.push(format!("spin {}", self.tick));
        }
        let cursor = self.drawn - u16::try_from(foot.len()).unwrap_or(0) + 1;
        let wide = usize::from(self.wide);
        let talk: Vec<String> = (self.talk().iter())
            .flat_map(|l| {
                let chars: Vec<char> = l.chars().collect();
                let rows: Vec<String> = chars.chunks(wide).map(|c| c.iter().collect()).collect();
                if rows.is_empty() {
                    vec![String::new()]
                } else {
                    rows
                }
            })
            .collect();
        let room = usize::from(self.drawn) - foot.len() - 1;
        let mut body = talk[talk.len().saturating_sub(room)..].to_vec();
        body.resize(room + 1, String::new());
        body.extend(foot);
        self.lines = body;
        self.cursor = (cursor, true);
        self.fit();
    }

    fn fit(&mut self) {
        self.lines.resize(usize::from(self.rows), String::new());
        for l in &mut self.lines {
            *l = l.chars().take(usize::from(self.cols)).collect();
        }
        if self.cursor.0 >= self.rows {
            self.cursor = (self.rows - 1, false);
        }
    }

    fn look(&mut self) {
        let mut live = grid(self.rows, self.cols, &self.lines);
        (live.cursor.row, live.cursor.shown) = self.cursor;
        live.alternate = true;
        let f = frame::compose(
            &live,
            &mut self.scene,
            self.cols,
            &mut |id| {
                (id == "a1b2c3").then_some(Card {
                    id: 0x00a1_b2c3,
                    cols: 30,
                    rows: HELD_N,
                })
            },
            self.now,
        );
        self.next = f.next;
        self.last = Some(self.now);
        let text = frame_text(&f);
        let shell = text.iter().position(|r| r == HELD_BOX);
        let agent = self.lines.iter().position(|r| r == HELD_BOX);
        self.shots.push(Boxed {
            at: self.now,
            held: f.held,
            shown: (shell, (f.cursor.row, f.cursor.shown)),
            agent: (agent, self.cursor),
            text,
            drawn: self.lines.iter().map(|l| l.trim_end().to_owned()).collect(),
        });
    }

    /// `ms` on, every frame due on the way drawn at its time.
    fn advance(&mut self, ms: u64) {
        let to = self.now + Duration::from_millis(ms);
        while let Some(next) = self.next {
            let at = next.max(self.last.map_or(Duration::ZERO, |l| l + HELD_FLOOR));
            if at > to {
                break;
            }
            self.now = at;
            self.look();
        }
        self.now = to;
    }

    /// `ms` on, the agent types `chars` characters more and draws.
    fn type_on(&mut self, ms: u64, chars: usize) {
        self.advance(ms);
        self.typed += chars;
        self.draw();
        self.look();
    }

    /// The window is `rows` high, and says so.
    fn resize(&mut self, rows: u16) {
        self.advance(0);
        self.rows = rows;
        self.fit();
        self.scene.resized();
        self.look();
    }

    /// The window is `cols` wide, as high as it was, and says so.
    fn narrow(&mut self, cols: u16) {
        self.advance(0);
        self.cols = cols;
        self.fit();
        self.scene.resized();
        self.look();
    }

    /// The window is each of `cols` wide in turn, as high as it was, and
    /// says so each time, as in a drag: it is looked at only at the last.
    fn drag(&mut self, cols: &[u16]) {
        self.advance(0);
        for &cols in cols {
            self.cols = cols;
            self.fit();
            self.scene.resized();
        }
        self.look();
    }

    /// The agent draws its screen for the window's size, `chars` more
    /// characters of its reply typed in the same screen.
    fn redraw(&mut self, chars: usize) {
        self.advance(0);
        (self.drawn, self.wide) = (self.rows, self.cols);
        self.typed += chars;
        self.draw();
        self.look();
    }

    /// From frame `from` on, the clock's frames to the hold's end: every
    /// frame shows the agent's box and cursor where the window has them,
    /// the block held in each held one, and there are held ones.
    fn as_drawn(&self, from: usize, what: &str) {
        assert!(
            self.shots[from..].iter().any(|s| s.held),
            "{what}: no frame held after the redraw"
        );
        self.boxed_as_drawn(from, what);
    }

    /// From frame `from` on, every frame shows the agent's box and cursor
    /// where the window has them, and the block in none that is held.
    fn boxed_as_drawn(&self, from: usize, what: &str) {
        for s in &self.shots[from..] {
            let at = s.at;
            assert!(
                !s.held || !s.text.iter().any(|r| r.contains("[t")),
                "{what}: the block shows in a held frame at {at:?}: {:#?}",
                s.text
            );
            assert_eq!(
                s.shown, s.agent,
                "{what}: the frame at {at:?} (held: {}) lays the box and the cursor out from another size: {:#?}",
                s.held, s.text
            );
        }
    }
}

/// A lab holding a block of three rows that never ends, the agent's box
/// Claude Code's (`❯ `) with the person's `typed` echoed in it.
fn held_in_box(typed: &str) -> (Lab, Vec<String>) {
    let l = Layout { said: 4, ..FULL };
    let mut lab = Lab::new(40, 60);
    let mut talk: Vec<String> = (1..=l.said).map(|i| format!("  line {i}")).collect();
    lab.step(&in_box(screen(l, &talk, 1), "❯ "));
    for r in 1..=3 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        assert!(lab.step(&in_box(screen(l, &talk, 1), "❯ ")).held);
    }
    for (i, c) in typed.char_indices() {
        lab.scene.sent(c.to_string().as_bytes());
        lab.scene.touched(lab.now + 45 * MS);
        let echo = format!("❯ {}", &typed[..i + c.len_utf8()]);
        assert!(lab.step(&in_box(screen(l, &talk, 1), &echo)).held);
    }
    assert!(!lab.scene.settles());
    (lab, talk)
}

/// A key and a backspace or an Enter of the person's after it go to the
/// agent before its box draws them: a frame that shows the key but not the
/// edit is their echo, as is the box their Enter emptied, no question, so
/// no frame is drawn for the next key and it ends no hold.
#[test]
fn a_box_that_has_not_drawn_an_edit_yet_is_no_question() {
    let l = Layout { said: 4, ..FULL };
    let (mut lab, talk) = held_in_box("hel");
    let _ = lab.scene.notes();
    let edits: [(&[u8], &str, &str); 2] = [(b"l\x7f", "❯ hell", "❯ hel"), (b"p\r", "❯ help", "❯ ")];
    for (keys, late, drawn) in edits {
        lab.scene.sent(keys);
        for row in [late, drawn] {
            lab.scene.touched(lab.now + 20 * MS);
            let s = lab.step(&in_box(screen(l, &talk, 1), row));
            assert!(s.held, "{keys:?} {row:?}: {s:#?}");
            assert!(!lab.scene.settles(), "{keys:?} {row:?}");
        }
    }
    assert!(lab.scene.notes().is_empty());
}

/// What the agent's box shows of the person's history, as an arrow up
/// recalls it, is not what Tiles passed on: it may as well be a question,
/// so a frame is drawn for the next key, and the key ends the hold.
#[test]
fn a_line_recalled_from_the_boxs_history_ends_the_hold_at_a_key() {
    let l = Layout { said: 4, ..FULL };
    let (mut lab, talk) = held_in_box("");
    lab.scene.sent(b"\x1b[A");
    lab.scene.touched(lab.now + 20 * MS);
    let recalled = in_box(screen(l, &talk, 1), "❯ an older message");
    assert!(lab.step(&recalled).held);
    assert!(lab.scene.settles(), "a frame goes before a key");
    let _ = lab.scene.notes();
    lab.scene.sent(b"\r");
    lab.scene.touched(lab.now + 20 * MS);
    let s = lab.at(lab.now + 20 * MS, &recalled);
    assert_eq!((s.held, s.text), (false, own(&recalled)));
    assert_eq!(lab.scene.notes(), ["hold: a key"]);
}

/// Claude Code's permission dialog under a held block leads its option with
/// the same glyph as its box: it is no echo of what the person typed, so it
/// is a question, a frame is drawn for the next key, and the key ends the
/// hold.
#[test]
fn a_dialog_led_by_the_boxs_glyph_under_a_held_block_is_a_question() {
    let mut lab = Lab::new(40, 60);
    let mut talk: Vec<String> = (1..=4).map(|i| format!("  line {i}")).collect();
    let l = Layout { said: 4, ..FULL };
    lab.step(&in_box(screen(l, &talk, 1), "❯ "));
    for r in 1..=3 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
        assert!(lab.step(&in_box(screen(l, &talk, 1), "❯ ")).held);
    }
    lab.scene.sent(b"yes");
    lab.scene.touched(lab.now + 20 * MS);
    assert!(lab.step(&in_box(screen(l, &talk, 1), "❯ yes")).held);
    assert!(!lab.scene.settles());
    talk.extend([String::new(), "❯ 1. Yes".to_owned()]);
    let asked = in_box(screen(l, &talk, 1), "❯ yes");
    assert!(lab.step(&asked).held);
    assert!(lab.scene.settles(), "a frame goes before a key");
    let _ = lab.scene.notes();
    lab.scene.sent(b"1");
    lab.scene.touched(lab.now + 20 * MS);
    let s = lab.at(lab.now + 20 * MS, &asked);
    assert_eq!((s.held, s.text), (false, own(&asked)));
    assert_eq!(lab.scene.notes(), ["hold: a key"]);
}

/// A key after a question under a held block while the agent's synchronized
/// update is open: the hold stands on the half-drawn screen until the key,
/// and the frame drawn before the key reaches the agent ends it, as on a
/// whole screen.
#[test]
fn a_key_after_a_question_ends_the_hold_on_a_half_drawn_screen() {
    let (mut lab, mut talk) = held_open(FULL);
    let t0 = lab.now;
    talk.extend([String::new(), ASK.to_owned()]);
    let last = screen(FULL, &talk, 1);
    let held = lab.at(t0 + 40 * MS, &last);
    assert!(held.held, "{held:#?}");
    lab.torn = true;
    let s = lab.at(t0 + 50 * MS, &last);
    assert!(s.held && s.text == held.text, "{s:#?}");
    assert!(lab.scene.settles());
    lab.scene.touched(t0 + 60 * MS);
    let s = lab.at(t0 + 60 * MS, &last);
    assert_eq!((s.held, s.text), (false, own(&last)));
}

/// A key ended the hold of a block under which the agent asks something:
/// no other block open on that screen, nor a first token half typed, is
/// held after it, though the agent types on; a block the agent begins after
/// it is held as any other.
#[test]
fn after_a_key_ends_a_hold_nothing_open_on_that_screen_is_held() {
    let l = Layout { said: 4, ..FULL };
    let mut lab = Lab::new(40, 60);
    let mut talk: Vec<String> = (1..=4).map(|i| format!("  line {i}")).collect();
    lab.step(&screen(l, &talk, 1));
    // A first token half typed, and under it a block of three rows so far.
    talk.push("  [tile:b2c3d4 0".into());
    talk.push("  words between".into());
    for r in 1..=3 {
        talk.push(format!("  [tile:a1b2c3 {r:02}/{N:02}]"));
    }
    talk.extend([String::new(), ASK.to_owned()]);
    let asked = screen(l, &talk, 1);
    let s = lab.step(&asked);
    assert!(s.held, "{s:#?}");
    assert!(lab.scene.settles());
    lab.scene.touched(lab.now + 60 * MS);
    let s = lab.at(lab.now + 60 * MS, &asked);
    assert_eq!((s.held, s.text), (false, own(&asked)));
    // Neither is held after: not as it stands, not as it is typed on.
    for k in 1..=20 {
        let s = lab.at(lab.now + 100 * MS, &asked);
        assert_eq!((s.held, s.text), (false, own(&asked)), "{k}");
    }
    let at = talk.len() - 2;
    talk.insert(at, format!("  [tile:a1b2c3 04/{N:02}]"));
    talk[4] = "  [tile:b2c3d4 01/".into();
    let on = screen(l, &talk, 1);
    let s = lab.step(&on);
    assert_eq!((s.held, s.text), (false, own(&on)));
    // A block begun after the key is held.
    talk.push("  And another.".into());
    let before = lab.step(&screen(l, &talk, 1));
    talk.push(format!("  [tile:c3d4e5 01/{N:02}]"));
    let s = lab.step(&screen(l, &talk, 1));
    assert!(s.held && s.text == before.text, "{s:#?}");
}

/// The trace's line for a card, which `tiles check` reads: a block is told
/// once, when its last row is in and its card is known, not before, and not
/// again while it stands.
#[test]
fn a_block_is_told_whole_once_when_its_last_row_is_in() {
    let mut lab = Lab::new(FULL.rows, 60);
    lab.card_rows = N;
    let states = typed(FULL, N);
    let (last, before) = states.split_last().expect("states");
    for s in before {
        lab.step(s);
        assert_eq!(lab.scene.wholes(), Vec::<String>::new());
    }
    lab.step(last);
    let whole = lab.scene.wholes();
    assert_eq!(whole.len(), 1, "{whole:?}");
    assert!(crate::block::is_card_id(&whole[0]), "{whole:?}");
    lab.step(last);
    assert_eq!(lab.scene.wholes(), Vec::<String>::new());
}

/// `OpenCode`'s screen is 16 rows by 58, one line said. The agent begins a
/// block, so the conversation is held. The window grows to 17 rows, and the
/// agent draws its screen for 17 rows, its box at row 13. Every held frame
/// from then on shows the box and cursor where the agent has them, and the
/// frame the hold's 4 s bring by the clock alone moves neither.
#[test]
fn a_hold_after_a_resize_lays_the_box_out_from_the_agent_s_new_screen() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    assert!(s.shots.last().unwrap().held, "the block begun is held");
    s.resize(17);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    let clock = &s.shots[..s.shots.len() - 1];
    assert!(
        clock.iter().any(|s| s.at == MOST),
        "the hold's end, by the clock"
    );
    s.as_drawn(from, "16 to 17");
}

/// The same with the window at 20 rows, then back to 16, the agent drawing
/// for each: neither the 16-row screen under the 20-row window nor the
/// 20-row one cut at the foot of the 16-row window is what the hold keeps.
#[test]
fn a_hold_after_two_resizes_lays_the_box_out_from_the_agent_s_last_screen() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(16), (16, true)), "the agent's");
    s.resize(16);
    s.redraw(0);
    assert_eq!(s.shots.last().unwrap().agent, (Some(12), (12, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 20 to 16");
}

/// The same with `OpenCode`'s foot as its recordings have it: a line of
/// hints under the box's border and the last row blank. The window grows to
/// 17 rows, and the agent draws for 17 rows, its box at row 12.
#[test]
fn a_hold_after_a_resize_lays_the_box_out_from_a_recorded_foot() {
    let mut s = Redrawn::recorded(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    assert!(s.shots.last().unwrap().held, "the block begun is held");
    s.resize(17);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(12), (12, true)), "the agent's");
    assert_eq!(s.shots[from].drawn[16], "", "the last row blank");
    s.type_on(4000, 1);
    s.as_drawn(from, "a recorded foot, 16 to 17");
}

/// The same with the window at 20 rows, then back to 16, the agent drawing
/// for each.
#[test]
fn a_hold_after_two_resizes_lays_the_box_out_from_a_recorded_foot() {
    let mut s = Redrawn::recorded(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(15), (15, true)), "the agent's");
    s.resize(16);
    s.redraw(0);
    assert_eq!(s.shots.last().unwrap().agent, (Some(11), (11, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "a recorded foot, 16 to 20 to 16");
}

/// The same as the window grows to 17 rows, and the agent's first screen
/// for 17 rows types one more character of the block: the hold lays the box
/// out from that screen, not from the 16-row one it saw first.
#[test]
fn a_hold_lays_the_box_out_from_a_redraw_that_types_more_of_the_block() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(17);
    s.redraw(1);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, typing");
}

/// The same as the window grows to 17 rows, the agent drawing its first
/// screen for 17 rows only after [`REDRAW`], with one more character of the
/// block in it: the frame that ends the drawing window still lays the box
/// out from that screen.
#[test]
fn a_hold_lays_the_box_out_from_a_late_redraw_that_types_more_of_the_block() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(17);
    s.advance(600);
    s.redraw(1);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, a late redraw typing");
}

/// The same with the window at 20 rows, then back to 16, each first screen
/// for a new size typing one more character of the block.
#[test]
fn a_hold_lays_the_box_out_from_the_last_redraw_that_types_more_of_the_block() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.redraw(1);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(16), (16, true)), "the agent's");
    s.resize(16);
    s.redraw(1);
    assert_eq!(s.shots.last().unwrap().agent, (Some(12), (12, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 20 to 16, typing");
}

/// The same as the window grows to 17 rows, the agent typing one more
/// character of the block on its 16-row screen before it draws for 17 rows:
/// growth on the old screen does not end the agent's drawing for the new
/// size, and the hold lays the box out from its redraw.
#[test]
fn a_hold_lays_the_box_out_from_a_redraw_after_typing_on_the_old_screen() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(17);
    s.type_on(40, 1);
    assert_eq!(s.shots.last().unwrap().agent.0, Some(12), "the old screen");
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, typed on the old screen");
}

/// The same with the window at 20 rows, then back to 16, the agent typing on
/// its old screen before each redraw.
#[test]
fn a_hold_lays_the_box_out_from_the_last_redraw_after_typing_on_old_screens() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.type_on(40, 1);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(16), (16, true)), "the agent's");
    s.resize(16);
    s.type_on(40, 1);
    s.redraw(0);
    assert_eq!(s.shots.last().unwrap().agent, (Some(12), (12, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 20 to 16, typed on the old screens");
}

/// The same as the window grows to 17 rows, the agent completing the block's
/// first row and beginning its second on its 16-row screen before it draws
/// for 17 rows: a row more on the old screen does not end the agent's
/// drawing for the new size either.
#[test]
fn a_hold_lays_the_box_out_from_a_redraw_after_a_row_on_the_old_screen() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(17);
    s.type_on(40, 21);
    let old = s.shots.last().unwrap();
    assert_eq!((old.held, old.agent.0), (true, Some(12)), "the old screen");
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, a row begun on the old screen");
}

/// The same with the window at 20 rows, then back to 16, the agent
/// beginning a row of the block on its 16-row screen before it draws for 20
/// rows, and typing in it on its 20-row screen before it draws for 16.
#[test]
fn a_hold_lays_the_box_out_from_the_last_redraw_after_a_row_on_an_old_screen() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.type_on(40, 21);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(16), (16, true)), "the agent's");
    s.resize(16);
    s.type_on(40, 1);
    s.redraw(0);
    assert_eq!(s.shots.last().unwrap().agent, (Some(12), (12, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 20 to 16, a row begun on the old screen");
}

/// A conversation that fills `OpenCode`'s 16 rows, one blank row between it
/// and the box, and a block of three rows held in it, with no early cards.
/// The window grows to
/// 17 rows while the agent streams the block, each of its screens one
/// character more, the first for 17 rows the one right after the resize:
/// every frame from then on shows the box and cursor where the agent has
/// them.
#[test]
fn a_hold_in_a_full_view_lays_the_box_out_from_a_streaming_agent_s_new_screen() {
    let said: Vec<String> = (1..=20).map(|k| format!("  line {k}")).collect();
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut s = Redrawn::with(16, &said, When::Never);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.type_on(40, 22);
    s.type_on(40, 22);
    assert!(s.shots.last().unwrap().held, "the third row begun is held");
    s.resize(17);
    s.redraw(1);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    for _ in 0..20 {
        s.type_on(40, 1);
    }
    s.type_on(4000, 1);
    s.as_drawn(from, "a full view, 16 to 17, streaming");
}

/// No early cards, so every row of the block is held: `OpenCode`'s 16 rows by
/// 58, one line said, the block's five rows typed and its sixth begun when
/// the window grows to 17 rows, and the agent's first screen for 17 rows
/// typing one more character of it. The six rows the block took on the
/// 16-row screen would open the conversation's view blank over half of it,
/// so the hold gives the block up as typed at the first look at the new size
/// (docs/invisible-screen.md), and from the redraw on every frame shows the
/// box and cursor where the agent has them.
#[test]
fn a_hold_of_a_block_that_took_the_blank_rows_shows_the_agent_s_redraw() {
    let mut s = Redrawn::with(16, &["  line 1"], When::Never);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    for _ in 0..5 {
        s.type_on(40, 22);
    }
    assert!(s.shots.last().unwrap().held, "the sixth row begun is held");
    s.resize(17);
    s.redraw(1);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.boxed_as_drawn(from, "16 to 17, the sixth row begun");
    assert!(
        s.scene.notes().contains(&"hold: resized, as typed"),
        "given up as typed"
    );
}

/// `OpenCode`'s screen 16 rows by 58, its conversation filling the view and
/// ending in two lines of 52 columns, no early cards, and a block begun, so
/// the conversation is held. The window narrows to 40 columns, as high as it
/// was: the agent draws its screen for 40 columns, each long line wrapped
/// over two rows and the lines over them pushed up, its box on the row it
/// stood on. A resize drops the held screen and makes it again from the
/// agent's new one (docs/invisible-screen.md): every frame from the redraw
/// on shows, over the box, only lines the agent's new screen has, in its
/// order, not the old screen's lines it pushed off.
#[test]
fn a_hold_after_a_narrower_window_shows_the_agent_s_new_wrap() {
    let mut s = wrapped();
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    assert!(s.shots.last().unwrap().held, "the block begun is held");
    s.narrow(40);
    new_wrap(s, "58 to 40 columns");
}

/// The same with the window dragged through 50 columns to 40 before the
/// scene looks: the hold knows the width it had before the first.
#[test]
fn a_hold_after_a_window_dragged_narrower_shows_the_agent_s_new_wrap() {
    let mut s = wrapped();
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    assert!(s.shots.last().unwrap().held, "the block begun is held");
    s.drag(&[50, 40]);
    new_wrap(s, "58 to 50 to 40 columns, one look");
}

/// The same with the window narrowed before the block is begun, and the
/// block begun on the agent's screen for 58 columns, before it draws for
/// 40: a hold begun so soon after a resize is one the window's width
/// changed in (docs/invisible-screen.md).
#[test]
fn a_hold_begun_after_a_narrower_window_shows_the_agent_s_new_wrap() {
    let mut s = wrapped();
    s.narrow(40);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    assert!(s.shots.last().unwrap().held, "the block begun is held");
    new_wrap(s, "58 to 40 columns, then the block");
}

const HELD_LONG: &str = "  The numbers for the whole quarter are in the chart";

/// `OpenCode`'s screen 16 rows by 58, its conversation filling the view and
/// ending in two lines of 52 columns, no early cards.
fn wrapped() -> Redrawn {
    let mut said: Vec<String> = (1..=12).map(|k| format!("  line {k}")).collect();
    said.extend([HELD_LONG.to_owned(), HELD_LONG.to_owned()]);
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    Redrawn::with(16, &said, When::Never)
}

/// The agent draws its screen for 40 columns, its long lines wrapped over
/// two rows each, and types on: every frame from that redraw on shows, over
/// the box, only lines the agent's new screen has, in its order.
fn new_wrap(mut s: Redrawn, what: &str) {
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(
        s.shots[from].drawn[7..9],
        [&HELD_LONG[..40], &HELD_LONG[40..]].map(str::trim_end)
    );
    s.type_on(40, 1);
    s.type_on(4000, 1);
    s.as_drawn(from, what);
    for f in &s.shots[from..] {
        let foot = f.shown.0.unwrap_or(f.text.len());
        let mut agent = f.drawn.iter();
        for row in f.text[..foot].iter().filter(|r| !r.is_empty()) {
            assert!(
                agent.any(|a| a == row),
                "the frame at {:?} (held: {}) shows {row:?}, which the agent's screen has not there: {:#?}",
                f.at,
                f.held,
                f.text
            );
        }
    }
}

/// No early cards: `OpenCode`'s 17 rows by 58, one line said, and a block of
/// five rows held in it when the window shrinks to 16 rows. The agent draws
/// its screen for 16 rows, its box at row 12, the block's rows taking every
/// blank row over it: what is kept is made again from that screen, not from
/// the 17-row one cut at the foot, so the block's place would open the view
/// blank over half of it, and the hold gives it up as typed
/// (docs/invisible-screen.md). Every frame from the redraw on shows the box
/// and cursor where the agent has them.
#[test]
fn a_hold_after_a_shorter_window_lays_the_box_out_from_the_agent_s_new_screen() {
    let mut s = Redrawn::with(17, &["  line 1"], When::Never);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    for _ in 0..4 {
        s.type_on(40, 22);
    }
    assert!(s.shots.last().unwrap().held, "the fifth row begun is held");
    s.resize(16);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(12), (12, true)), "the agent's");
    s.type_on(4000, 1);
    s.boxed_as_drawn(from, "17 to 16, five rows");
    assert!(
        s.scene.notes().contains(&"hold: resized, as typed"),
        "given up as typed"
    );
}

/// The same from 16 rows: the window grows to 20, the agent draws for 20
/// rows and types the block's five rows on it, and the window shrinks back
/// to 16: what is kept is made again from the agent's 16-row screen, not
/// from the 20-row one cut at the foot, box and cursor gone, and is given up
/// as typed the same way. Every frame from the redraw on shows the box and
/// cursor where the agent has them.
#[test]
fn a_hold_after_a_window_back_to_16_rows_lays_the_box_out_from_the_agent_s_screen() {
    let mut s = Redrawn::with(16, &["  line 1"], When::Never);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.type_on(0, 2);
    s.resize(20);
    s.redraw(0);
    for _ in 0..5 {
        s.type_on(200, 22);
    }
    assert!(s.shots.last().unwrap().held, "the sixth row begun is held");
    s.resize(16);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(12), (12, true)), "the agent's");
    s.type_on(4000, 1);
    s.boxed_as_drawn(from, "16 to 20 to 16, five rows");
    assert!(
        s.scene.notes().contains(&"hold: resized, as typed"),
        "given up as typed"
    );
}

/// `OpenCode`'s screen is 16 rows by 58, one line said, and nothing held:
/// the window grows to 17 rows before the reply's block begins. Within the
/// agent's redraw latency it begins the block on its 16-row screen, box at
/// row 12, then draws for 17 rows, box at row 13. A hold begun so soon after
/// a resize is one the resize came in: every held frame from the redraw on
/// shows the box and cursor where the agent has them, not on the old row
/// until the hold's 4 s.
#[test]
fn a_hold_begun_on_the_old_screen_after_a_resize_lays_the_box_out_from_the_redraw() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    assert!(!s.shots.last().unwrap().held, "nothing held yet");
    s.resize(17);
    s.type_on(40, 2);
    let old = s.shots.last().unwrap();
    assert_eq!((old.held, old.agent.0), (true, Some(12)), "the old screen");
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, a block begun on the old screen");
}

/// The same on a conversation that fills the agent's screen over a blank
/// row, its box pinned to the foot of its alternate screen: the block begun
/// 31 ms after the resize takes that blank row. The hold stands on the last
/// look's screen, as a hold begun with no resize does: the conversation on
/// the rows it had, not the agent's screen with the block taken out, a blank
/// row opened over it and every line a row lower.
#[test]
fn a_hold_begun_on_the_alternate_screen_after_a_resize_stands_on_the_last_look() {
    let said: Vec<String> = (1..=12).map(|i| format!("  line {i}")).collect();
    let said: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut s = Redrawn::with(16, &said, When::ByDefault);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.resize(17);
    let last = s.shots.last().unwrap().text.clone();
    assert_eq!(last[0], "  line 4", "the last look's top row");
    s.type_on(31, 2);
    let held = s.shots.last().unwrap();
    assert_eq!(
        held.drawn[9..11],
        ["  [t", ""],
        "the block takes the blank row"
    );
    assert!(held.held, "the block's first row is held");
    assert_eq!(held.text[..12], last[..12], "{:#?}", held.text);
}

/// The same with the block begun 450 ms after the resize, still within
/// [`REDRAW`] of the first look at the new size, and a character more typed
/// on the old screen before the agent draws for 17 rows.
#[test]
fn a_hold_begun_late_on_the_old_screen_after_a_resize_lays_the_box_out_from_the_redraw() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.resize(17);
    s.type_on(450, 2);
    s.type_on(40, 1);
    let old = s.shots.last().unwrap();
    assert_eq!((old.held, old.agent.0), (true, Some(12)), "the old screen");
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(13), (13, true)), "the agent's");
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 17, a block begun late on the old screen");
}

/// The same with the window at 20 rows, then back to 16: the block begins
/// on the agent's 16-row screen right after the window grows, the agent
/// draws for 20 rows, and the window shrinks back to 16 while the block is
/// held, the agent typing on its 20-row screen before it draws for 16.
#[test]
fn a_hold_begun_on_the_old_screen_lays_the_box_out_from_the_last_redraw() {
    let mut s = Redrawn::new(16);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.resize(20);
    s.type_on(40, 2);
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(16), (16, true)), "the agent's");
    s.resize(16);
    s.type_on(40, 1);
    s.redraw(0);
    assert_eq!(s.shots.last().unwrap().agent, (Some(12), (12, true)));
    s.type_on(4000, 1);
    s.as_drawn(from, "16 to 20 to 16, a block begun on the old screen");
}

/// No early cards: `OpenCode`'s 17 rows by 58, one line said, and nothing
/// held when the window shrinks to 16 rows. Before the agent draws for 16
/// rows it begins the reply's block on its 17-row screen and types five of
/// its rows there. Its screen for 16 rows has its box at row 12 and the
/// block's rows over every blank row above it, so the block's place would
/// open the view blank over half of it: the hold, begun so soon after the
/// resize, gives the block up as typed as one the resize came in
/// (docs/invisible-screen.md). Every frame from the redraw on shows the box
/// and cursor where the agent has them.
#[test]
fn a_hold_begun_on_the_old_screen_after_a_shorter_window_shows_the_agent_s_redraw() {
    let mut s = Redrawn::with(17, &["  line 1"], When::Never);
    s.type_on(0, 1);
    s.type_on(0, 1);
    s.resize(16);
    s.type_on(10, 2);
    for _ in 0..4 {
        s.type_on(40, 22);
    }
    assert!(s.shots.last().unwrap().held, "the fifth row begun is held");
    s.redraw(0);
    let from = s.shots.len() - 1;
    assert_eq!(s.shots[from].agent, (Some(12), (12, true)), "the agent's");
    s.type_on(4000, 1);
    s.boxed_as_drawn(from, "17 to 16, five rows begun on the old screen");
    assert!(
        s.scene.notes().contains(&"hold: resized, as typed"),
        "given up as typed"
    );
}

/// Block `abc123`'s rows `ns` of 12 from the top, a line of text at the
/// third row and card `def456`'s first row at the foot.
fn scrambled(ns: &[Option<u16>]) -> Grid {
    let mut lines: Vec<String> = ns
        .iter()
        .map(|n| {
            n.map_or("  some text".to_string(), |n| {
                format!("  [tile:abc123 {n:02}/12]")
            })
        })
        .collect();
    lines.push("  [tile:def456 01/04]".to_string());
    grid(10, 40, &lines)
}

#[test]
fn a_block_in_order_is_left_as_it_is() {
    let parted = scrambled(&[Some(3), Some(4), None, Some(5), Some(6)]);
    assert_eq!(in_order(&parted, "abc123", 40), None);
    let whole = scrambled(&[Some(1), Some(2), Some(3)]);
    assert_eq!(in_order(&whole, "abc123", 40), None);
}

#[test]
fn a_block_out_of_order_is_put_in_order_from_its_top_and_no_row_moves() {
    let g = scrambled(&[Some(7), Some(8), None, Some(2), Some(3), Some(9)]);
    let out = in_order(&g, "abc123", 40).expect("out of order");
    assert_eq!(
        text(&out)[..7],
        [
            "  [tile:abc123 07/12]",
            "  [tile:abc123 08/12]",
            "  some text",
            "  [tile:abc123 10/12]",
            "  [tile:abc123 11/12]",
            "  [tile:abc123 12/12]",
            "  [tile:def456 01/04]",
        ]
    );
}

#[test]
fn a_row_past_the_cards_last_is_blank() {
    let g = scrambled(&[Some(11), Some(1), Some(2)]);
    let out = in_order(&g, "abc123", 40).expect("out of order");
    assert_eq!(
        text(&out)[..4],
        [
            "  [tile:abc123 11/12]",
            "  [tile:abc123 12/12]",
            "",
            "  [tile:def456 01/04]",
        ]
    );
    // Its token's cells keep the page's colour.
    assert!(out.row(2).iter().all(|c| c.text.is_blank()));
}

/// How a turn whose chart tool returned ends with no row of its block on
/// the agent's screen.
#[derive(Debug, Clone, Copy)]
enum NoBlock {
    /// The person's Escape stops the model before it types the block.
    Escape,
    /// The model answers in words and writes no block.
    Words,
    /// The model types the block under an id one letter off its card's,
    /// an id of no card.
    Misspelled,
    /// The model writes no block and ends its turn asking the person a
    /// question with numbered answers, in its own words.
    Question,
}

/// The card of [`never_typed`]'s turn: its id one letter off `ffffff`, the
/// [`card`] of no card in the lab.
const NEVER_TYPED: u32 = 0x00ff_fffe;

/// `OpenCode`'s screen, its box pinned and a status line under the
/// conversation, with `talk`; while the agent `works`, its foot says how to
/// stop it.
fn turn_screen(talk: &[String], works: bool, tick: usize) -> Vec<String> {
    let l = Layout {
        said: 0,
        status: true,
        ..OPENCODE
    };
    let mut rows = screen(l, talk, tick);
    for row in rows.iter_mut().filter(|r| works && r.starts_with("spin ")) {
        row.push_str("  esc interrupt");
    }
    // The box empty, as `OpenCode` draws it at the end of a turn.
    rows[usize::from(INPUT)] = "  ┃".into();
    rows
}

/// A lab as `tiles run` sets its scene: cards made ahead, in reading
/// order (ADR-246), on `OpenCode`'s alternate screen, its blocks of four
/// rows.
fn reading_lab() -> Lab {
    let mut lab = Lab::new(40, 60);
    lab.alternate = true;
    lab.cursor = (INPUT, true);
    // At the start of the box's input, after its side.
    lab.col = 5;
    lab.card_rows = 4;
    lab.scene.early(When::Never);
    lab.scene.ahead_cards(true);
    lab.scene.reading_order(true);
    lab
}

/// A chart turn that ends as `ends` says, its block never on the agent's
/// screen, then a turn with no chart: by then the card is due no more and
/// expected no more, so that turn's frames read nothing ahead and hold
/// nothing for a card. The faults found.
fn never_typed(ends: NoBlock) -> Vec<String> {
    let mut lab = reading_lab();
    let mut tick = 0;
    let mut frame = |lab: &mut Lab, talk: &[String], works: bool| {
        tick += 1;
        lab.step(&turn_screen(talk, works, tick))
    };
    let mut talk: Vec<String> = vec!["  ┃  chart the sales".into()];
    frame(&mut lab, &talk, true);
    // The chart tool returned; the model thinks for two seconds.
    lab.scene.expect(NEVER_TYPED);
    for _ in 0..45 {
        frame(&mut lab, &talk, true);
    }
    match ends {
        NoBlock::Escape => talk.push("  ▣ Interrupted".into()),
        NoBlock::Words => {
            for line in ["  Sales rose in March,", "  and fell in April."] {
                talk.push(line.into());
                frame(&mut lab, &talk, true);
            }
        }
        NoBlock::Misspelled => {
            talk.extend(["  Here is the chart.", "", "  ```tiles"].map(String::from));
            frame(&mut lab, &talk, true);
            for k in 1..=4 {
                talk.push(format!("  [tile:ffffff {k:02}/04]"));
                frame(&mut lab, &talk, true);
            }
            talk.push("  ```".into());
        }
        NoBlock::Question => {
            for line in [
                "  Do you want to proceed?",
                "  1. Yes, chart it by month",
                "  2. No",
            ] {
                talk.push(line.into());
                frame(&mut lab, &talk, true);
            }
        }
    }
    // The turn is over: no sign of work for two seconds.
    for _ in 0..45 {
        frame(&mut lab, &talk, false);
    }
    // The next prompt, and its turn, with no chart.
    talk.extend([String::new(), "  ┃  and what of May?".into()]);
    for _ in 0..10 {
        frame(&mut lab, &talk, true);
    }
    let mut faults = Vec::new();
    if lab.scene.dues.iter().any(|d| d.0 == NEVER_TYPED) {
        faults.push("the card is still due".to_owned());
    }
    if lab.scene.expected.contains(&NEVER_TYPED) {
        faults.push("the card is still expected".to_owned());
    }
    // No card due: the frame reads no conversation's end ahead.
    if lab.scene.view_end.is_some() {
        faults.push("the conversation's end is still read on each frame".to_owned());
    }
    // The model opens blank rows under the question: they show at once,
    // the agent's rows as they are shown.
    talk.extend([String::new(), String::new()]);
    let s = frame(&mut lab, &talk, true);
    let opened = s
        .text
        .iter()
        .zip(s.live.iter().map(|r| agents(r)))
        .any(|(a, b)| *a != b && !(turns(a) && turns(&b)));
    if opened {
        faults.push(format!(
            "blank rows the agent opened are held: {:#?}",
            s.text
        ));
    }
    // A reply row that reads `[` is the agent's text, held for no card.
    talk.truncate(talk.len() - 2);
    talk.push("  [".into());
    if frame(&mut lab, &talk, true).held {
        faults.push("a reply row reading `[` is held".to_owned());
    }
    faults
}

/// The person's Escape stops a chart turn before its block: once the
/// turn is over the card is due no more, and a later turn with no chart
/// pays nothing for it.
#[test]
fn a_card_whose_turn_is_stopped_before_its_block_is_due_no_more() {
    let faults = never_typed(NoBlock::Escape);
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The model answers a chart turn in words and writes no block: once the
/// turn is over the card is due no more.
#[test]
fn a_card_whose_turn_writes_no_block_is_due_no_more() {
    let faults = never_typed(NoBlock::Words);
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The model types the block under a misspelled id: once the turn is over
/// the card, none of whose rows was on the screen, is due no more.
#[test]
fn a_card_whose_block_is_typed_under_a_misspelled_id_is_due_no_more() {
    let faults = never_typed(NoBlock::Misspelled);
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The model ends its turn with a question to the person and numbered
/// answers, in the conversation: that is no ask of the agent's, and once
/// the turn is over the card is due no more.
#[test]
fn a_card_whose_turn_ends_in_a_question_in_its_words_is_due_no_more() {
    let faults = never_typed(NoBlock::Question);
    assert!(faults.is_empty(), "{faults:#?}");
}

/// A model that thinks 3 to 13 s before its first token: the card stays
/// due and expected all that while, the agent working, and shows at its
/// block's first row when the block comes.
#[test]
fn a_card_stays_due_through_a_long_think_before_its_first_token() {
    const CARD: u32 = 0x00a1_b2c3;
    for think in [3, 13] {
        let mut lab = reading_lab();
        let mut tick = 0;
        let mut frame = |lab: &mut Lab, talk: &[String]| {
            tick += 1;
            lab.step(&turn_screen(talk, true, tick))
        };
        let mut talk: Vec<String> = vec!["  ┃  chart the sales".into()];
        frame(&mut lab, &talk);
        lab.scene.expect(CARD);
        let returned = lab.now;
        while lab.now < returned + Duration::from_secs(think) {
            frame(&mut lab, &talk);
            let at = (lab.now - returned).as_millis();
            assert!(
                lab.scene.dues.iter().any(|d| d.0 == CARD),
                "{think} s: not due at {at} ms"
            );
            assert!(
                lab.scene.expected.contains(&CARD),
                "{think} s: not expected at {at} ms"
            );
        }
        talk.extend(["  Here is the chart.", "", "  ```tiles"].map(String::from));
        frame(&mut lab, &talk);
        talk.push("  [tile:a1b2c3 01/04]".into());
        let first = frame(&mut lab, &talk);
        assert!(
            first.bands.iter().any(|b| b.0 == CARD),
            "{think} s: no card at its block's first row: {:#?}",
            first.text
        );
    }
}

/// An agent's ask to allow a tool, drawn over its box at the screen's
/// foot: its rows, and the row among them and the column the cursor is
/// left at.
struct Ask {
    agent: &'static str,
    rows: &'static [&'static str],
    cursor: (usize, u16),
}

/// The agent asks the person to allow a tool after the chart tool
/// returned: `ask` covers its box, with no sign of work, for three
/// seconds. The turn goes on through it, so the card stays due and
/// expected, and shows at its block's first row once the person allows it
/// and the model writes the block.
fn stays_due_through_an_ask(ask: &Ask) {
    const CARD: u32 = 0x00a1_b2c3;
    let agent = ask.agent;
    let mut lab = reading_lab();
    let mut tick = 0;
    let mut frame = |lab: &mut Lab, talk: &[String], works: bool| {
        tick += 1;
        lab.step(&turn_screen(talk, works, tick))
    };
    let mut talk: Vec<String> = vec!["  ┃  chart the sales".into()];
    frame(&mut lab, &talk, true);
    lab.scene.expect(CARD);
    for _ in 0..20 {
        frame(&mut lab, &talk, true);
    }
    // The ask takes the box's rows and the rows over them.
    let mut asking = turn_screen(&talk, false, 0);
    asking.truncate(asking.len() - ask.rows.len());
    let first = u16::try_from(asking.len()).expect("a row");
    asking.extend(ask.rows.iter().map(|r| (*r).to_owned()));
    let (input, col) = (lab.cursor, lab.col);
    lab.cursor = (first + u16::try_from(ask.cursor.0).expect("a row"), true);
    lab.col = ask.cursor.1;
    let asked = lab.now;
    while lab.now < asked + Duration::from_secs(3) {
        lab.step(&asking);
        let at = (lab.now - asked).as_millis();
        assert!(
            lab.scene.dues.iter().any(|d| d.0 == CARD),
            "{agent}: not due at {at} ms into the ask"
        );
        assert!(
            lab.scene.expected.contains(&CARD),
            "{agent}: not expected at {at} ms into the ask"
        );
    }
    (lab.cursor, lab.col) = (input, col);
    for _ in 0..20 {
        frame(&mut lab, &talk, true);
    }
    talk.extend(["  Here is the chart.", "", "  ```tiles"].map(String::from));
    frame(&mut lab, &talk, true);
    talk.push("  [tile:a1b2c3 01/04]".into());
    let first = frame(&mut lab, &talk, true);
    assert!(
        first.bands.iter().any(|b| b.0 == CARD),
        "{agent}: no card at its block's first row: {:#?}",
        first.text
    );
}

/// `OpenCode`'s ask to allow a tool, as recorded (2.6.6), the cursor on
/// the row under its answers: the card stays due.
#[test]
fn a_card_stays_due_while_opencode_asks_to_allow_a_tool() {
    stays_due_through_an_ask(&Ask {
        agent: "OpenCode",
        rows: &[
            "  ┃",
            "  ┃  △ Permission required",
            "  ┃",
            "  ┃  $ echo hello",
            "  ┃",
            "  ┃   Allow once   Always allow   Reject",
            "  ┃",
            "",
        ],
        cursor: (6, 5),
    });
}

/// Claude Code's dialog for a tool that needs the person's leave, its
/// question and its numbered answers, the cursor on the first answer.
fn claude_code_asks(agent: &'static str, rows: &'static [&'static str]) -> Ask {
    let at = rows
        .iter()
        .position(|r| r.contains("❯ 1."))
        .expect("an answer");
    Ask {
        agent,
        rows,
        cursor: (at, 4),
    }
}

/// Claude Code's ask to run a command (Bash), as recorded: the card stays
/// due.
#[test]
fn a_card_stays_due_while_claude_code_asks_to_run_a_command() {
    stays_due_through_an_ask(&claude_code_asks(
        "Claude Code, Bash",
        &[
            "╭──────────────────────────────────────────╮",
            "│ Bash command",
            "│",
            "│   echo hello",
            "│",
            "│ Do you want to proceed?",
            "│ ❯ 1. Yes",
            "│   2. No",
            "╰──────────────────────────────────────────╯",
        ],
    ));
}

/// Claude Code's ask to edit a file (Edit): the card stays due.
#[test]
fn a_card_stays_due_while_claude_code_asks_to_edit_a_file() {
    stays_due_through_an_ask(&claude_code_asks(
        "Claude Code, Edit",
        &[
            "╭──────────────────────────────────────────╮",
            "│ Edit file",
            "│   sales.md",
            "│",
            "│ Do you want to make this edit to sales.md?",
            "│ ❯ 1. Yes",
            "│   2. Yes, allow all edits this session",
            "│   3. No, and tell Claude what to do",
            "╰──────────────────────────────────────────╯",
        ],
    ));
}

/// Claude Code's ask to write a new file (Write): the card stays due.
#[test]
fn a_card_stays_due_while_claude_code_asks_to_create_a_file() {
    stays_due_through_an_ask(&claude_code_asks(
        "Claude Code, Write",
        &[
            "╭──────────────────────────────────────────╮",
            "│ Create file",
            "│   sales.md",
            "│",
            "│ Do you want to create sales.md?",
            "│ ❯ 1. Yes",
            "│   2. Yes, allow all edits this session",
            "│   3. No, and tell Claude what to do",
            "╰──────────────────────────────────────────╯",
        ],
    ));
}

/// Claude Code's ask to fetch a page (`WebFetch`): the card stays due.
#[test]
fn a_card_stays_due_while_claude_code_asks_to_fetch_a_page() {
    stays_due_through_an_ask(&claude_code_asks(
        "Claude Code, WebFetch",
        &[
            "╭──────────────────────────────────────────╮",
            "│ Fetch",
            "│   the sales page",
            "│",
            "│ Do you want to allow Claude to fetch this content?",
            "│ ❯ 1. Yes",
            "│   2. Yes, and don't ask again for this site",
            "│   3. No, and tell Claude what to do",
            "╰──────────────────────────────────────────╯",
        ],
    ));
}

/// Codex's ask to allow a tool, the cursor on its first answer, marked
/// `›` at the first column as Codex's input is: an answer is no input.
fn codex_asks(agent: &'static str, rows: &'static [&'static str]) -> Ask {
    let at = rows
        .iter()
        .position(|r| r.starts_with("› 1."))
        .expect("an answer");
    Ask {
        agent,
        rows,
        cursor: (at, 2),
    }
}

/// Codex's ask to run a command, as recorded: the card stays due.
#[test]
fn a_card_stays_due_while_codex_asks_to_run_a_command() {
    stays_due_through_an_ask(&codex_asks(
        "Codex, command",
        &[
            "  Would you like to run the following command?",
            "",
            "  $ echo hello",
            "",
            "› 1. Yes, proceed (y)",
            "  2. No (esc)",
        ],
    ));
}

/// Codex's ask to apply its edits: the card stays due.
#[test]
fn a_card_stays_due_while_codex_asks_to_make_its_edits() {
    stays_due_through_an_ask(&codex_asks(
        "Codex, edits",
        &[
            "  Would you like to make the following edits?",
            "",
            "  sales.md (+2 -0)",
            "",
            "› 1. Yes, proceed (y)",
            "  2. No (esc)",
        ],
    ));
}

/// The person scrolls the view up while the model thinks, so the line that
/// shows the agent working is off the view: the card stays due, as the
/// turn may be going on, and shows at its block's first row once the view
/// is back.
#[test]
fn a_card_stays_due_while_the_view_is_up_in_a_think() {
    const CARD: u32 = 0x00a1_b2c3;
    let mut lab = reading_lab();
    let mut tick = 0;
    let mut frame = |lab: &mut Lab, talk: &[String], works: bool| {
        tick += 1;
        lab.step(&turn_screen(talk, works, tick))
    };
    let mut talk: Vec<String> = vec!["  ┃  chart the sales".into()];
    frame(&mut lab, &talk, true);
    lab.scene.expect(CARD);
    for _ in 0..20 {
        frame(&mut lab, &talk, true);
    }
    // Tiles' own scroll, then the person's wheel, each for three seconds:
    // the view shows older lines and no sign of work.
    let older: Vec<String> = (1..=12).map(|i| format!("  older line {i}")).collect();
    for scrolled in [true, false] {
        lab.up = u32::from(scrolled) * 3;
        let up = lab.now;
        while lab.now < up + Duration::from_secs(3) {
            if !scrolled {
                lab.scene.wheel(lab.now);
            }
            frame(&mut lab, &older, false);
            let at = (lab.now - up).as_millis();
            assert!(
                lab.scene.dues.iter().any(|d| d.0 == CARD),
                "scrolled {scrolled}: not due at {at} ms"
            );
            assert!(
                lab.scene.expected.contains(&CARD),
                "scrolled {scrolled}: not expected at {at} ms"
            );
        }
    }
    lab.up = 0;
    for _ in 0..20 {
        frame(&mut lab, &talk, true);
    }
    talk.extend(["  Here is the chart.", "", "  ```tiles"].map(String::from));
    frame(&mut lab, &talk, true);
    talk.push("  [tile:a1b2c3 01/04]".into());
    let first = frame(&mut lab, &talk, true);
    assert!(
        first.bands.iter().any(|b| b.0 == CARD),
        "no card at its block's first row: {:#?}",
        first.text
    );
}

/// Each agent's screen at its foot, as recorded (`region_tests.rs`): its
/// live line while it `works`, its box with `typed` in it, and the row in
/// the foot and the column its cursor stands at. `OpenCode`, Claude Code,
/// Codex, Pi.
fn foot(agent: usize, works: bool, typed: &str) -> (Vec<String>, u16, u16) {
    let rule = "─".repeat(60);
    let len = u16::try_from(typed.chars().count()).expect("a column");
    let rows: Vec<String> = match agent {
        0 => vec![
            "  ┃".into(),
            format!("  ┃  {typed}"),
            "  ┃".into(),
            "  ┃  Build · scripted loop".into(),
            "  ╹▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀▀".into(),
            if works {
                "   ⬝⬝⬝⬝⬝■■■  esc interrupt".into()
            } else {
                String::new()
            },
            String::new(),
        ],
        1 => vec![
            if works {
                "✽ Orchestrating… (3s · ↓ 22 tokens)".into()
            } else {
                String::new()
            },
            String::new(),
            rule.clone(),
            format!("❯ {typed}"),
            rule,
            "  ⏵⏵ auto mode on (shift+tab to cycle)".into(),
        ],
        2 => vec![
            if works {
                "• Working (3s • esc to interrupt)".into()
            } else {
                String::new()
            },
            String::new(),
            if typed.is_empty() {
                "› Ask Codex to do anything".into()
            } else {
                format!("› {typed}")
            },
            String::new(),
            "  scripted default · ~/work".into(),
            "  ← for agents · ? for shortcuts".into(),
        ],
        _ => vec![
            if works {
                format!("── ⠼ Working {}", "─".repeat(47))
            } else {
                rule.clone()
            },
            typed.to_owned(),
            rule,
            "~/work".into(),
            "↑20 ↓20 0.4%/100k (auto)".into(),
        ],
    };
    let (at, col) = match agent {
        0 => (1, 5 + len),
        1 => (3, 2 + len),
        2 => (2, 2 + len),
        _ => (1, len),
    };
    (rows, at, col)
}

/// The agents of [`foot`], by name.
const AGENTS: [&str; 4] = ["OpenCode", "Claude Code", "Codex", "Pi"];

/// `agent`'s screen 40 rows by 60 with `talk` at its top, its foot as
/// [`foot`] draws it, the lab's cursor where it stands.
fn agent_screen(
    lab: &mut Lab,
    agent: usize,
    talk: &[String],
    works: bool,
    typed: &str,
) -> Vec<String> {
    let (rows, at, col) = foot(agent, works, typed);
    let mut out = talk.to_vec();
    out.resize(40 - rows.len(), String::new());
    let first = u16::try_from(out.len()).expect("a row");
    out.extend(rows);
    (lab.cursor, lab.col) = ((first + at, true), col);
    out
}

/// On each agent's screen, a chart turn whose block never comes: the card
/// stays due while the agent works, as through a think of 13 s, and while
/// the person has words in the box; once the agent's box is back, empty,
/// with no sign of work, the turn is over, and the card is due and
/// expected no more. A later turn with no chart then reads nothing ahead.
#[test]
fn a_card_is_due_no_more_once_the_agent_s_box_is_back_empty_on_each_agent_s_screen() {
    const CARD: u32 = 0x00a1_b2c3;
    for (agent, name) in AGENTS.iter().enumerate() {
        let mut lab = reading_lab();
        let talk: Vec<String> = vec!["  chart the sales".into(), String::new()];
        let s = agent_screen(&mut lab, agent, &talk, true, "");
        lab.step(&s);
        lab.scene.expect(CARD);
        let returned = lab.now;
        while lab.now < returned + Duration::from_secs(13) {
            let s = agent_screen(&mut lab, agent, &talk, true, "");
            lab.step(&s);
            let at = (lab.now - returned).as_millis();
            assert!(
                lab.scene.dues.iter().any(|d| d.0 == CARD),
                "{name}: not due at {at} ms"
            );
            assert!(
                lab.scene.expected.contains(&CARD),
                "{name}: not expected at {at} ms"
            );
        }
        // The model stops with no block; the person has begun the next
        // prompt in the box and not sent it.
        let talk: Vec<String> = [&talk[..], &["  Sales rose in March.".into()]].concat();
        let typing = lab.now;
        while lab.now < typing + Duration::from_millis(1500) {
            let s = agent_screen(&mut lab, agent, &talk, false, "and wh");
            lab.step(&s);
            let at = (lab.now - typing).as_millis();
            assert!(
                lab.scene.dues.iter().any(|d| d.0 == CARD),
                "{name}: not due {at} ms into words in the box"
            );
        }
        // The box empty again, the agent idle: the turn is over.
        for _ in 0..3 {
            let s = agent_screen(&mut lab, agent, &talk, false, "");
            lab.step(&s);
        }
        assert!(
            !lab.scene.dues.iter().any(|d| d.0 == CARD),
            "{name}: still due with the box back and empty"
        );
        assert!(
            !lab.scene.expected.contains(&CARD),
            "{name}: still expected with the box back and empty"
        );
        // The next turn, with no chart.
        let talk: Vec<String> = [&talk[..], &[String::new(), "  and what of May?".into()]].concat();
        for _ in 0..10 {
            let s = agent_screen(&mut lab, agent, &talk, true, "");
            lab.step(&s);
        }
        assert!(
            lab.scene.view_end.is_none(),
            "{name}: the conversation's end is still read on each frame"
        );
    }
}

/// Pi's box at the foot of a 20-row screen under a short conversation, its
/// editor two rows tall, a block typed into the blank rows over it and held,
/// the window never resized. Pi's editor then goes back to one row, moving
/// the box a row down, and back to two. A session that begins the hold in its
/// first [`MOST`] and one that begins it 10 s in hold the same frames, the box
/// where the hold laid it out at its start: with no resize, the late redraw
/// that lays the box out anew from Pi's screen is none (it was taken within
/// `MOST` of the session's start, as if a resize had come at 0 s).
#[test]
fn a_hold_with_no_resize_lays_no_box_out_anew_early_in_a_session() {
    let rule = "─".repeat(58);
    // Pi's screen with `typed` rows of the block, its editor `tall` or not.
    let draw = |typed: usize, tall: bool| {
        let mut s: Vec<String> = (1..=3).map(|i| format!("  line {i}")).collect();
        s.extend((1..=typed).map(|r| format!("  [tile:a1b2c3 {r:02}/06]")));
        let mut foot = vec![rule.as_str(), "", rule.as_str(), "~/work", "0.1%"];
        if tall {
            foot.insert(1, "more");
        }
        s.resize(20 - foot.len(), String::new());
        s.extend(foot.into_iter().map(String::from));
        s
    };
    let steps = [
        (0, true),
        (1, true),
        (2, true),
        (2, false),
        (3, false),
        (4, true),
        (4, false),
    ];
    let frames = |start: u32| {
        let mut lab = Lab::new(20, 58);
        lab.card_rows = 6;
        lab.cursor = (16, true);
        (0..)
            .zip(steps)
            .map(|(k, (typed, tall))| {
                let s = lab.at((start + 100 * k) * MS, &draw(typed, tall));
                (s.held, s.text)
            })
            .collect::<Vec<_>>()
    };
    let (early, late) = (frames(0), frames(10_000));
    let laid = draw(0, true);
    for (k, (held, text)) in early.iter().enumerate().skip(1) {
        assert!(held, "frame {k} held");
        assert_eq!(text[3..], laid[3..], "frame {k}: {text:#?}");
    }
    assert_eq!(early, late);
}
