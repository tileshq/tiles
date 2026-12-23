//! A card once shown stays: a frame of the screen's end drawn from a whole
//! screen shows every card the session has shown (the frame model's
//! `CardStays`, verify/formal/pipe).
#![cfg(feature = "compose")]
#![allow(clippy::format_push_string, clippy::format_collect)]

use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

const ROWS: u16 = 24;
const COLS: u16 = 80;

/// The one card, `a1b2c3`, new at the first frame.
struct Deck1(bool);

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

impl Art for Deck1 {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        (card == image("a1b2c3")).then_some((40, 9))
    }
}

impl Deck for Deck1 {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "a1b2c3").then(|| Card {
            id: image(id),
            cols: 40,
            rows: 9,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.0)
            .then(|| image("a1b2c3"))
            .into_iter()
            .collect()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn placed(p: &vt100::Parser) -> usize {
    let (h, w) = p.screen().size();
    (0..h)
        .flat_map(|y| (0..w).map(move |x| (y, x)))
        .filter(|&(y, x)| {
            p.screen()
                .cell(y, x)
                .is_some_and(|c| c.contents().contains(kitty::PLACEHOLDER))
        })
        .count()
}

fn rows(id: &str, n: u16) -> String {
    (1..=n)
        .map(|r| format!("  [tile:{id} {r:02}/09]\r\n"))
        .collect()
}

/// Frames every 20 ms for `by`, each frame's placeholder cells in `log`.
fn run(
    pipe: &mut Pipe,
    deck: &mut Deck1,
    seen: &mut vt100::Parser,
    now: &mut Duration,
    by: u64,
    log: &mut Vec<usize>,
) {
    let end = *now + ms(by);
    while *now < end {
        *now += ms(20);
        if pipe.due().is_some_and(|d| d <= *now) {
            let bytes = pipe.frame(deck, *now);
            seen.process(&bytes);
            log.push(placed(seen));
        }
    }
}

const START: &str =
    "\x1b[?1049h\x1b[2J\x1b[H\x1b[22;1H────────\r\n› ask\r\n  status\x1b[Hline 1\r\nline 2\r\n";

/// A whole block, a line under it and the next block's first row come
/// between two frames: the hold on the next block shows the conversation
/// above it as it stands, the first block's card with it. TLC's trace of
/// `CardStays` in `Two.cfg` held the next block over the snapshot taken
/// before the first was there: the model was corrected, not the code.
#[test]
fn a_card_stays_when_the_next_block_begins_in_the_same_frame() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.feed(START.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    let burst = format!("{}  done.\r\n  [tile:d4e5f6 01/09]\r\n", rows("a1b2c3", 9));
    pipe.feed(burst.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 600, &mut log);
    pipe.feed(b"  [tile:d4e5f6 02/09]\r\n", now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 3000, &mut log);
    let first = log.iter().position(|n| *n > 0).expect("the card is shown");
    assert!(
        log[first..].iter().all(|n| *n > 0),
        "the card stays: {log:?}"
    );
}

/// The person's view is a line up, over the agent's box, while the agent
/// types a block's first row; then a key brings the view back to its end,
/// where the block is held until it is whole. Its card is not shown in the
/// view above either, so no card shown is taken away. The frame model of
/// the pipe found it (`CardStays`, finding F4 of ADR-026).
#[test]
fn a_block_typed_while_the_view_is_up_shows_no_card_until_whole() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut start = String::from("\x1b[2J\x1b[H");
    for i in 0..40 {
        start.push_str(&format!("line {i}\r\n"));
    }
    start.push_str("────────\r\n› ask\r\n  status");
    pipe.feed(start.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    pipe.scroll(1);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    // The block's first row over the box, which moves down a line.
    pipe.feed(
        "\x1b[2A\r  [tile:a1b2c3 01/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K"
            .as_bytes(),
        now,
    );
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    assert!(
        log.iter().all(|n| *n == 0),
        "no card while it is typed: {log:?}"
    );
    pipe.typed();
    run(&mut pipe, &mut deck, &mut seen, &mut now, 1000, &mut log);
    assert!(log.iter().all(|n| *n == 0), "none at the end: {log:?}");
    // Whole, its card enters and stays.
    let rest: String = (2..=9).map(|r| format!("\x1b[2A\r  [tile:a1b2c3 {r:02}/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K")).collect();
    pipe.feed(rest.as_bytes(), now);
    let from = log.len();
    run(&mut pipe, &mut deck, &mut seen, &mut now, 3000, &mut log);
    let first = from
        + log[from..]
            .iter()
            .position(|n| *n > 0)
            .expect("its card, whole");
    assert!(
        log[first..].iter().all(|n| *n > 0),
        "the card stays: {log:?}"
    );
}

/// A resumed conversation comes in one chunk: a whole block and the lines
/// after it pass the screen's end before any frame is drawn, so the block
/// is never shown whole there. The person scrolls up over it, a line at a
/// time: its card shows while its last row is in view, and stays as the
/// view's bottom edge cuts the block, for it is whole and nothing types it.
#[test]
fn a_whole_block_cut_by_the_view_s_edge_keeps_its_card() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut resumed = String::from("\x1b[2J\x1b[H");
    for i in 0..30 {
        resumed.push_str(&format!("line {i}\r\n"));
    }
    resumed.push_str(&rows("a1b2c3", 9));
    for i in 30..60 {
        resumed.push_str(&format!("line {i}\r\n"));
    }
    resumed.push_str("────────\r\n› ask\r\n  status");
    pipe.feed(resumed.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    // 72 lines, the screen's 24 the last: the block is lines 30 to 38, in
    // view from 10 lines up, whole there from 18 to 33, and its first row
    // is the last over the line that says how far up the view is at 40.
    for _ in 0..40 {
        pipe.scroll(1);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    }
    let first = log.iter().position(|n| *n > 0).expect("its card, in view");
    assert!(
        log[first..].iter().all(|n| *n > 0),
        "the card stays while the block is in view: {log:?}"
    );
}

/// The view is a line up while the agent types a block's first row; in
/// the same read it opens a synchronized update and erases the block and
/// its box to draw them again. The frame drawn inside that update shows
/// the screen read as the update began, with the block being typed: its
/// card stays blank there, though the agent's own screen no longer has
/// it, and when the update ends with the block as it was, still blank.
#[test]
fn a_block_typed_stays_blank_through_an_update_that_redraws_it() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut start = String::from("\x1b[2J\x1b[H");
    for i in 0..40 {
        start.push_str(&format!("line {i}\r\n"));
    }
    start.push_str("────────\r\n› ask\r\n  status");
    pipe.feed(start.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    pipe.scroll(1);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    let typed =
        "\x1b[2A\r  [tile:a1b2c3 01/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K";
    pipe.feed(format!("{typed}\x1b[?2026h\x1b[3A\r\x1b[J").as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 500, &mut log);
    pipe.feed(
        "  [tile:a1b2c3 01/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K\x1b[?2026l"
            .as_bytes(),
        now,
    );
    run(&mut pipe, &mut deck, &mut seen, &mut now, 1000, &mut log);
    assert!(
        log.iter().all(|n| *n == 0),
        "no card while it is typed: {log:?}"
    );
}

/// [`Deck1`] whose card is known only once `ready`.
struct Late {
    deck: Deck1,
    ready: bool,
}

impl Art for Late {
    fn png(&mut self, card: CardId, frame: u8, cols: u16, rows: u16) -> Option<Vec<u8>> {
        self.deck.png(card, frame, cols, rows)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.deck.size(card)
    }
}

impl Deck for Late {
    fn card(&mut self, id: &str) -> Option<Card> {
        if self.ready { self.deck.card(id) } else { None }
    }
    fn missing(&mut self) -> bool {
        !self.ready
    }
    fn fresh(&mut self) -> Vec<CardId> {
        if self.ready {
            self.deck.fresh()
        } else {
            Vec::new()
        }
    }
}

/// What [`made_whole_while_up`] saw: each frame's placeholder cells, how
/// many were drawn while the view was up, and whether a hold stood on the
/// block's first rows before the person scrolled.
struct Seen {
    log: Vec<usize>,
    up: usize,
    held: bool,
}

/// The agent types a block's first rows at the screen's end, a half-typed
/// token under them when `half`, its card known only once it comes when
/// `late`; the person scrolls up a line, the card comes and the agent types
/// the rest, so the block is whole in the view above; after `wait` a key
/// brings the view back to its end.
fn made_whole_while_up(late: bool, half: bool, wait: u64) -> Seen {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Late {
        deck: Deck1(true),
        ready: !late,
    };
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    let mut held = false;
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut start = String::from("\x1b[2J\x1b[H");
    for i in 0..40 {
        start.push_str(&format!("line {i}\r\n"));
    }
    start.push_str("────────\r\n› ask\r\n  status");
    let line = |up: u8, text: &str| {
        format!("\x1b[{up}A\r  {text}\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K")
    };
    let row = |r: u16| line(2, &format!("[tile:a1b2c3 {r:02}/09]"));
    let mut step = |pipe: &mut Pipe,
                    deck: &mut Late,
                    now: &mut Duration,
                    log: &mut Vec<usize>,
                    held: &mut bool,
                    by: u64| {
        let end = *now + ms(by);
        while *now < end {
            *now += ms(20);
            if pipe.due().is_some_and(|d| d <= *now) {
                let bytes = pipe.frame(deck, *now);
                seen.process(&bytes);
                log.push(placed(&seen));
                *held |= pipe.scene.held_view().is_some();
            }
        }
    };
    pipe.feed(start.as_bytes(), now);
    step(&mut pipe, &mut deck, &mut now, &mut log, &mut held, 200);
    held = false;
    let mut first: String = (1..=4).map(row).collect();
    if half {
        first.push_str(&line(2, "[tile:a1b2c3 0"));
    }
    pipe.feed(first.as_bytes(), now);
    step(&mut pipe, &mut deck, &mut now, &mut log, &mut held, 200);
    let was_held = held;
    pipe.scroll(1);
    step(&mut pipe, &mut deck, &mut now, &mut log, &mut held, 100);
    deck.ready = true;
    let mut rest = String::new();
    if half {
        rest.push_str(&line(3, "[tile:a1b2c3 05/09]"));
    }
    let from = if half { 6 } else { 5 };
    rest.extend((from..=9).map(row));
    pipe.feed(rest.as_bytes(), now);
    step(&mut pipe, &mut deck, &mut now, &mut log, &mut held, wait);
    let up = log.len();
    pipe.typed();
    pipe.touched(now);
    step(&mut pipe, &mut deck, &mut now, &mut log, &mut held, 3000);
    Seen {
        log,
        up,
        held: was_held,
    }
}

/// The agent types a block's first rows at the screen's end; the person
/// scrolls up a line, the card comes and the agent types the rest, so the
/// block is whole in the view above and its card shows there; a key brings
/// the view back to its end, at once or later. TLC's trace of `CardStays`
/// in `Two.cfg` held the block while its card was not yet known, and took
/// the card away there, the end's hold still settling. Whole token rows
/// under a block whose card is not known are not held (`Scene::growing`:
/// "not known here"); with the card known from the start the block is held
/// at the end, the person's wheel moves the held view, and the card stays
/// too. Either way the card shows by the end (ADR-100: a whole block's
/// card shows once its settle ends after the key).
#[test]
fn a_block_made_whole_while_the_view_is_up_keeps_its_card_back_at_the_end() {
    for (late, wait) in [false, true]
        .into_iter()
        .flat_map(|l| [20, 60, 140, 400].map(|w| (l, w)))
    {
        let Seen { log, up, .. } = made_whole_while_up(late, false, wait);
        // The trace's own case: the card came while the view was up, and
        // was shown there.
        assert!(
            !late || log[..up].iter().any(|n| *n > 0),
            "late={late} wait={wait}: shown while up: {log:?}"
        );
        let first = log.iter().position(|n| *n > 0);
        assert!(
            first.is_some_and(|f| log[f..].iter().all(|n| *n > 0)),
            "late={late} wait={wait}: the card shows and stays: {log:?}"
        );
    }
}

/// The test above with a half-typed token under the block's first rows,
/// as a model streams token by token: the block is typed, not cut by the
/// conversation's edge, so it is held at the screen's end though its card
/// is not known yet (`Scene::growing`). The person's wheel moves the held
/// screen, not the agent's view; the card that comes enters once what is
/// under the block settles, and stays when a key brings the view back, at
/// once or later.
#[test]
fn a_block_held_before_its_card_is_known_keeps_its_card_back_at_the_end() {
    for (late, wait) in [false, true]
        .into_iter()
        .flat_map(|l| [20, 60, 140, 400].map(|w| (l, w)))
    {
        let Seen { log, held, .. } = made_whole_while_up(late, true, wait);
        assert!(held, "late={late} wait={wait}: held at the end: {log:?}");
        let first = log.iter().position(|n| *n > 0);
        assert!(
            first.is_some_and(|f| log[f..].iter().all(|n| *n > 0)),
            "late={late} wait={wait}: the card shows and stays: {log:?}"
        );
    }
}

/// The agent types a block's first rows at the screen's end, held; it then
/// draws text over the whole conversation above them, as a dialog, so the
/// hold stands on the agent's own grid, its rows blank; the person scrolls
/// up a line, which moves the agent's own view as no held screen stands;
/// the conversation comes back, the agent types the rest, and the person
/// scrolls down until the whole block is in view, a line up; a key brings
/// the view back to its end, at once or later. The block is still held at
/// the end, where what comes under it settles before its card enters: a
/// card shown above would be taken away there, so none shows above, and
/// the card, once shown, stays (ADR-100: a card once shown stays).
#[test]
fn a_block_held_under_a_dialog_shows_no_card_above_until_its_reveal() {
    for wait in [20, 100, 400] {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
        let mut seen = vt100::Parser::new(ROWS, COLS, 0);
        let mut deck = Deck1(true);
        let mut now = Duration::ZERO;
        let mut log = Vec::new();
        pipe.scene.entrance(Some((10, 26)), 8);
        let mut start = String::from("\x1b[2J\x1b[H");
        for i in 0..40 {
            start.push_str(&format!("line {i}\r\n"));
        }
        start.push_str("────────\r\n› ask\r\n  status");
        let row = |r: u16| {
            format!(
                "\x1b[2A\r  [tile:a1b2c3 {r:02}/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K"
            )
        };
        let over = |text: &dyn Fn(u16) -> String| {
            let rows: String = (1..=17)
                .map(|y| format!("\x1b[{y};1H{}\x1b[K", text(y)))
                .collect();
            format!("\x1b7{rows}\x1b8")
        };
        pipe.feed(start.as_bytes(), now);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
        let first: String = (1..=4).map(row).collect();
        pipe.feed(first.as_bytes(), now);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
        assert!(pipe.scene.held_view().is_some(), "held at the end");
        pipe.feed(over(&|y| format!("dialog {y}")).as_bytes(), now);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
        assert!(pipe.scene.held_view().is_none(), "the agent's grid shows");
        pipe.scroll(1);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
        let mut rest = over(&|y| format!("line {}", y + 18));
        rest.extend((5..=9).map(row));
        pipe.feed(rest.as_bytes(), now);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
        pipe.scroll(-5);
        run(&mut pipe, &mut deck, &mut seen, &mut now, wait, &mut log);
        assert!(
            seen.screen().contents().contains("1 line up"),
            "the whole block in view, a line up: {}",
            seen.screen().contents()
        );
        pipe.typed();
        pipe.touched(now);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 3000, &mut log);
        let first = log.iter().position(|n| *n > 0);
        assert!(
            first.is_some_and(|f| log[f..].iter().all(|n| *n > 0)),
            "wait={wait}: the card shows and stays: {log:?}"
        );
    }
}

/// The agent types a block whole at the screen's end, held while what
/// comes under it settles; before its reveal more output scrolls it off
/// the top of the agent's own screen, so no reveal there will come. The
/// person wheels up, which moves the agent's own view as no held screen
/// stands, until the whole block is in view: its card shows there and
/// stays, as a whole block's does, while the view is up (ADR-100: a card
/// once shown stays).
#[test]
fn a_held_block_scrolled_off_the_screen_shows_its_card_above() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut start = String::from("\x1b[2J\x1b[H");
    for i in 0..40 {
        start.push_str(&format!("line {i}\r\n"));
    }
    start.push_str("────────\r\n› ask\r\n  status");
    let line = |text: &str| {
        format!("\x1b[2A\r  {text}\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K")
    };
    let row = |r: u16| line(&format!("[tile:a1b2c3 {r:02}/09]"));
    pipe.feed(start.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    let first: String = (1..=4).map(row).collect();
    pipe.feed(first.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    assert!(pipe.scene.held_view().is_some(), "held at the end");
    let rest: String = (5..=9).map(row).collect();
    pipe.feed(rest.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 40, &mut log);
    assert!(pipe.scene.held_view().is_some(), "held while it settles");
    let after: String = (0..30).map(|i| line(&format!("output {i}"))).collect();
    pipe.feed(after.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    // The block's last row is 31 lines over the box: whole in view from
    // 18 lines up to 32.
    let from = log.len();
    for _ in 0..25 {
        pipe.scroll(1);
        run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    }
    run(&mut pipe, &mut deck, &mut seen, &mut now, 5000, &mut log);
    assert!(
        seen.screen().contents().contains("25 lines up"),
        "the view up: {}",
        seen.screen().contents()
    );
    let first = log[from..].iter().position(|n| *n > 0).map(|f| from + f);
    assert!(
        first.is_some_and(|f| log[f..].iter().all(|n| *n > 0)),
        "the card shows and stays: {log:?}"
    );
}

/// One block whole and a line under it, then the next block's first row,
/// a half-typed token under it, come before any frame, no card known: the
/// next block is held, its card not known, over the screen as it stood
/// before the first. The first block's card comes and enters while the
/// hold goes on. TLC's trace of `CardStays` in `Two.cfg` showed that card
/// and then stood again on the screen from before it, without it. The
/// code's held grid shows the conversation above the held block as it
/// stands, its rows taken from the live grid where they fit, so the card
/// stays: the model was corrected, not the code.
#[test]
fn a_card_that_comes_while_the_next_block_is_held_stays() {
    for half in [true, false] {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
        pipe.scene.entrance(Some((10, 26)), 8);
        let mut seen = vt100::Parser::new(ROWS, COLS, 0);
        let mut deck = Late {
            deck: Deck1(true),
            ready: false,
        };
        let mut now = Duration::ZERO;
        let mut log = Vec::new();
        let mut held = false;
        let mut frames = |pipe: &mut Pipe,
                          deck: &mut Late,
                          now: &mut Duration,
                          by: u64,
                          log: &mut Vec<usize>,
                          held: &mut bool| {
            let end = *now + ms(by);
            while *now < end {
                *now += ms(20);
                if pipe.due().is_some_and(|d| d <= *now) {
                    let bytes = pipe.frame(deck, *now);
                    seen.process(&bytes);
                    log.push(placed(&seen));
                    *held |= pipe.scene.held_view().is_some();
                }
            }
        };
        pipe.feed(START.as_bytes(), now);
        frames(&mut pipe, &mut deck, &mut now, 200, &mut log, &mut held);
        let mut burst = format!("{}  done.\r\n  [tile:d4e5f6 01/09]\r\n", rows("a1b2c3", 9));
        if half {
            burst.push_str("  [tile:d4e5f6 0");
        }
        pipe.feed(burst.as_bytes(), now);
        frames(&mut pipe, &mut deck, &mut now, 200, &mut log, &mut held);
        let before = held;
        deck.ready = true;
        frames(&mut pipe, &mut deck, &mut now, 3000, &mut log, &mut held);
        // With the half-typed token the next block is held before the card
        // comes: the trace's case.
        assert_eq!(before, half, "half={half}: held before the card: {log:?}");
        let first = log.iter().position(|n| *n > 0);
        assert!(
            first.is_some_and(|f| log[f..].iter().all(|n| *n > 0)),
            "half={half}: the first card shows and stays: {log:?}"
        );
    }
}

/// TLC's trace of `HoldEnds` in `verify/formal/pipe/LiveWheel.cfg`: the
/// agent types a block's first rows at the screen's end, held; a dialog
/// over the conversation leaves the hold on the agent's own grid; the
/// person scrolls up a line, which moves the agent's own view, the agent
/// types the rest, and the person scrolls until the whole block is in view
/// and stays there. Every hold ends ([`LONGEST`] at most, its settle after
/// it), so the whole block's card shows in that view in the end. It does
/// not yet: `Scene::arrange` leaves the hold as it is while the view is up,
/// and the block stays blank there for as long as the person reads above
/// (finding F5 of ADR-026, open).
///
/// [`LONGEST`]: tiles_term::compose::scene::LONGEST
#[test]
#[ignore = "F5 of ADR-026, open: a hold stands while the view is up"]
fn a_hold_ends_while_the_view_stays_up() {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new((ROWS, COLS), facts, sink, None);
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1(true);
    let mut now = Duration::ZERO;
    let mut log = Vec::new();
    pipe.scene.entrance(Some((10, 26)), 8);
    let mut start = String::from("\x1b[2J\x1b[H");
    for i in 0..40 {
        start.push_str(&format!("line {i}\r\n"));
    }
    start.push_str("────────\r\n› ask\r\n  status");
    let row = |r: u16| {
        format!(
            "\x1b[2A\r  [tile:a1b2c3 {r:02}/09]\x1b[K\r\n────────\x1b[K\r\n› ask\x1b[K\r\n  status\x1b[K"
        )
    };
    let over = |text: &dyn Fn(u16) -> String| {
        let rows: String = (1..=17)
            .map(|y| format!("\x1b[{y};1H{}\x1b[K", text(y)))
            .collect();
        format!("\x1b7{rows}\x1b8")
    };
    pipe.feed(start.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    let first: String = (1..=4).map(row).collect();
    pipe.feed(first.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 200, &mut log);
    pipe.feed(over(&|y| format!("dialog {y}")).as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    pipe.scroll(1);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    let mut rest = over(&|y| format!("line {}", y + 18));
    rest.extend((5..=9).map(row));
    pipe.feed(rest.as_bytes(), now);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 100, &mut log);
    pipe.scroll(-5);
    run(&mut pipe, &mut deck, &mut seen, &mut now, 30_000, &mut log);
    assert!(
        seen.screen().contents().contains("1 line up"),
        "the whole block in view, a line up: {}",
        seen.screen().contents()
    );
    assert!(placed(&seen) > 0, "the hold has ended: {log:?}");
}
