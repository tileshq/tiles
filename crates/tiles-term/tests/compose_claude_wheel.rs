//! A wheel in a hold under Claude Code on its main screen: Claude Code
//! 2.1.333 with a scripted model, recorded in kitty 0.32.2 and 0.51.1
//! (`fixtures/compose/kitty/claude-wheel-*.txt`: Claude's setup, the first
//! chart's card, then from Claude's repaint after a drag to just before the
//! next prompt). Claude asks for no mouse on its main screen, so the wheel is
//! Tiles' own: it scrolls our view over the lines kept above the screen, and
//! the agent never hears it. The person wheels up 3 and down 6 while the
//! second chart's block of 43 rows is typed and held. Our view moves over
//! the held screen the person looks at, never blank and with no piece of
//! the card; and the card comes whole, with its entrance, with its block's
//! last row, or, while Claude shows its turn going on under it, once the
//! turn has ended, a second at most after the last row.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::TURN;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// Each recording, and the wheel's reports as the terminal sent them, on
/// the log's clock (ms): lines our view moves, up first, three to a notch.
const SCENES: [(&str, [(u64, i32); 9]); 2] = [
    (
        "claude-wheel-032.txt",
        [
            (26_378, 3),
            (27_228, 3),
            (27_628, 3),
            (28_699, -3),
            (29_097, -3),
            (29_375, -3),
            (29_711, -3),
            (30_056, -3),
            (30_388, -3),
        ],
    ),
    (
        "claude-wheel-051.txt",
        [
            (23_909, 3),
            (24_244, 3),
            (24_660, 3),
            (25_711, -3),
            (26_103, -3),
            (26_375, -3),
            (26_711, -3),
            (27_053, -3),
            (27_385, -3),
        ],
    ),
];
/// The longest the card may come after its block's last row, past the
/// wait for Claude's turn ([`TURN`] at most): a frame or two.
const MOST: Duration = Duration::from_millis(300);

/// What Claude shows under the conversation while its turn goes on.
const WORKING: &str = "esc to interrupt";

fn log_text(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/kitty/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let id = kitty::image_id(u64::from_str_radix(id, 16).ok()?);
        let (cols, rows) = *self.known.get(&id)?;
        Some(Card { id, cols, rows })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// Each block row on Claude's own screen: its card, its screen row, and
/// whether it is the block's last.
fn token_rows(agent: &vt100::Parser) -> Vec<(CardId, u16, bool)> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for (y, row) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let count = row.get(at + 13..at + 18).unwrap_or_default();
        let last = count.split_once('/').is_some_and(|(n, of)| n == of);
        if let (Ok(id), Ok(y)) = (u64::from_str_radix(id, 16), u16::try_from(y)) {
            out.push((kitty::image_id(id), y, last));
        }
    }
    out
}

/// How far up our view is, by the line it says so on.
fn up(f: &Frame) -> u16 {
    let cells = f.row(f.rows - 1).iter().filter(|c| c.width > 0);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    match row.split_once(" up · any key returns") {
        Some((n, _)) => n
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(0),
        None => 0,
    }
}

/// The text of row `y` of our frame.
fn text(f: &Frame, y: u16) -> String {
    let cells = f.row(y).iter().filter(|c| c.width > 0);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    row.trim_end().to_string()
}

/// A card on our screen: its card, top row, rows and first card row.
type Placed = (CardId, u16, u16, u16);

/// The replay, and what it saw.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    /// Our last frame at the view's end while a block was held: the screen
    /// the person looks at.
    held: Option<(Vec<String>, Vec<Placed>)>,
    /// When Claude first showed each card's last row.
    last_row: BTreeMap<CardId, Duration>,
    /// When Claude's turn ended after each card's last row: the first of
    /// its screens with no [`WORKING`] on it.
    turn_end: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, and its entrance's step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// Frames drawn while our view was up over a held screen.
    scrolled: usize,
    /// What went wrong, frame by frame.
    faults: Vec<String>,
    /// Each frame: when, how far up, and whether a block was held.
    frames: Vec<(Duration, u16, bool)>,
    now: Duration,
}

impl Lab {
    /// Every frame due before `until`.
    fn run(&mut self, until: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < until) {
            self.now = self.now.max(due);
            self.pipe.frame(&mut self.cards, self.now);
            self.look(self.now);
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }

    /// Our frame at `now` against Claude's screen. While a block is held
    /// and our view is up, what shows under the lines above is the held
    /// screen, moved down as far as the view is up: Claude's held screen
    /// stands still, so it is our last one at the view's end. A card first
    /// shows with its entrance's first step, once Claude shows its block's
    /// last row.
    fn look(&mut self, now: Duration) {
        let tokens = token_rows(&self.agent);
        for (card, _, last) in &tokens {
            if *last {
                self.last_row.entry(*card).or_insert(now);
            }
        }
        // A block Claude is typing: some of its rows, not its last.
        let typing = tokens
            .iter()
            .any(|(card, _, _)| !self.last_row.contains_key(card));
        let Some(f) = self.pipe.shown() else {
            return;
        };
        for b in &f.bands {
            self.first_band.entry(b.card).or_insert((now, b.step));
        }
        let up = up(f);
        self.frames.push((now, up, f.held));
        let rows: Vec<String> = (0..f.rows).map(|y| text(f, y)).collect();
        let bands: Vec<_> = f
            .bands
            .iter()
            .map(|b| (b.card, b.row, b.rows, b.first))
            .collect();
        if up == 0 {
            self.held = f.held.then_some((rows, bands));
            return;
        }
        if !typing {
            return;
        }
        self.scrolled += 1;
        let Some((held, held_bands)) = &self.held else {
            self.faults.push(format!(
                "{now:?}: up {up} while a block is typed, never held"
            ));
            return;
        };
        let foot = f.rows - 1;
        // The lines above the held screen join it: a card that reaches over
        // them is one piece, each of its rows one row under the last.
        for &(card, row, _, first) in &bands {
            let piece = i32::from(first) - i32::from(row);
            let other = bands
                .iter()
                .any(|&(c, r, _, fst)| c == card && i32::from(fst) - i32::from(r) != piece);
            if other {
                self.faults.push(format!(
                    "{now:?}: up {up}, card {card} in pieces: {bands:?}"
                ));
                break;
            }
        }
        // The held screen's cards, moved down with it and cut by our last
        // row: each card row where it was, as many rows lower. A card may
        // reach on above, over the lines above the held screen.
        for &(card, row, rows, first) in held_bands {
            for y in row..row + rows {
                let at = y + up;
                let card_row = first + (y - row);
                let shown = bands.iter().any(|&(c, r, n, fst)| {
                    c == card && (r..r + n).contains(&at) && fst + (at - r) == card_row
                });
                if at < foot && !shown {
                    self.faults.push(format!(
                        "{now:?}: up {up}, card {card}'s row {card_row} not at row {at}: {bands:?}"
                    ));
                    break;
                }
            }
        }
        let foot = usize::from(foot);
        let up = usize::from(up);
        for y in up.min(foot)..foot {
            if rows[y] != held[y - up] {
                self.faults.push(format!(
                    "{now:?}: up {up}, row {y} is {:?}, the held screen's {} is {:?}",
                    rows[y],
                    y - up,
                    held[y - up]
                ));
                break;
            }
        }
    }
}

#[test]
fn a_block_under_a_wheel_on_claude_s_main_screen_is_never_blank() {
    for (name, wheel) in SCENES {
        let lab = replay(name, &wheel);
        // The recording is the scene: our view was up over a held screen.
        assert!(lab.scrolled > 3, "{name}: {}", lab.scrolled);
        assert!(lab.faults.is_empty(), "{name}: {:#?}", lab.faults);
        // Each chart's card: with its entrance's first step; never before
        // its block's last row, nor before Claude's turn has ended within a
        // second of it; and a second and a frame or two after it at most.
        assert_eq!(lab.last_row.len(), 2, "{name}: {:?}", lab.last_row);
        for (card, last) in &lab.last_row {
            let Some(&(first, step)) = lab.first_band.get(card) else {
                panic!("{name}: card {card} never came; its last row at {last:?}");
            };
            let ended = lab.turn_end.get(card).copied().unwrap_or(*last + TURN);
            let waited = ended.clamp(*last, *last + TURN);
            assert!(
                first >= waited && first <= *last + TURN + MOST,
                "{name}: card {card} first at {first:?}, its last row at {last:?}, \
                 Claude's turn ended at {ended:?}"
            );
            assert_eq!(step, 1, "{name}: card {card} came without its entrance");
        }
    }
}

/// A key while our view is up over a held screen takes it back to the held
/// screen, and the hold goes on.
#[test]
fn a_key_over_a_held_screen_takes_the_view_back_to_it() {
    let name = SCENES[0].0;
    let lab = replay(name, &[(26_378, 3), (26_600, 0)]);
    assert!(lab.faults.is_empty(), "{name}: {:#?}", lab.faults);
    let key = Duration::from_millis(26_600);
    let before = lab.frames.iter().filter(|f| f.0 < key);
    assert!(
        before.clone().any(|f| f.1 > 0 && f.2),
        "{name}: never up over it"
    );
    let after: Vec<_> = lab.frames.iter().filter(|f| f.0 >= key && f.2).collect();
    assert!(after.len() > 3, "{name}: {after:?}");
    assert!(after.iter().all(|f| f.1 == 0), "{name}: {after:?}");
}

/// The recording `name` through the pipe, with the wheel's `steps`, in
/// milliseconds and lines up; 0 lines is a key.
fn replay(name: &str, steps: &[(u64, i32)]) -> Lab {
    let bytes = log_text(name);
    let mut recs: Vec<(Duration, Option<Rec<'_>>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), Some(r)))
        .collect();
    recs.extend(
        steps
            .iter()
            .map(|(ms, _)| (Duration::from_millis(*ms), None)),
    );
    recs.sort_by_key(|(at, _)| *at);
    let mut wheel = steps.iter().map(|(_, lines)| *lines);
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Some(Rec::Facts(j)) => Facts::from_json(j),
            _ => None,
        })
        .expect("facts");
    let size = (56, 120);
    let made = sink::make(Sink::PlaceholderKitty, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        held: None,
        last_row: BTreeMap::new(),
        turn_end: BTreeMap::new(),
        first_band: BTreeMap::new(),
        scrolled: 0,
        faults: Vec::new(),
        frames: Vec::new(),
        now: Duration::ZERO,
    };
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            None => {
                // Claude's main screen asked for no mouse: the wheel is ours.
                assert!(lab.pipe.owns_mouse(), "the wheel goes to the agent");
                match wheel.next().expect("a wheel step") {
                    // A key.
                    0 => lab.pipe.typed(),
                    lines => lab.pipe.scroll(lines),
                }
            }
            Some(Rec::Resize { rows, cols }) => {
                if lab.pipe.resize(rows, cols, *at) {
                    lab.look(*at);
                }
                lab.agent.screen_mut().set_size(rows, cols);
            }
            Some(Rec::Card { id, cols, rows }) => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Some(Rec::Out(b)) => {
                lab.agent.process(b);
                if !lab.agent.screen().contents().contains(WORKING) {
                    for (card, _, last) in token_rows(&lab.agent) {
                        if last {
                            lab.turn_end.entry(card).or_insert(*at);
                        }
                    }
                    for card in lab.last_row.keys() {
                        lab.turn_end.entry(*card).or_insert(*at);
                    }
                }
                let _ = lab.pipe.feed(b, *at);
                // As the session's loop does after each read.
                let _ = lab.pipe.mouse();
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    lab.run(end);
    lab
}
