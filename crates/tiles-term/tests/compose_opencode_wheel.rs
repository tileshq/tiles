//! A wheel in a hold under `OpenCode`: `OpenCode` 1.19.6 with a scripted model,
//! recorded in foot 1.16.2 (`fixtures/compose/foot/opencode-wheel*.txt`, two
//! runs) and Konsole 23.08.5 (`fixtures/compose/konsole/opencode-wheel.txt`,
//! its first wheel 0.09 s into the block): `OpenCode`'s setup, then from its
//! whole screen drawn anew after the last resize to the next chart's card,
//! paths written over. `OpenCode` asks for the mouse,
//! so the wheel is its own: the person wheels up 3 and down 6 while the
//! second chart's block is typed and held, and `OpenCode` moves its view. The
//! card comes whole, with its entrance, with its block's last row: never cut
//! as far as its block is typed, never growing row by row, never settled at
//! its first showing.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The runs, under `fixtures/compose`.
const SCENES: [&str; 3] = [
    "foot/opencode-wheel.txt",
    "foot/opencode-wheel-2.txt",
    "konsole/opencode-wheel.txt",
];
/// `OpenCode`'s session sidebar: shown above 120 columns, 42 wide.
const PANEL: (u16, u16) = (120, 42);
/// The longest the card may come after its block's last row: a frame or
/// two.
const MOST: Duration = Duration::from_millis(300);
/// A wheel step's rows are on `OpenCode`'s screen by then.
const MOVED: Duration = Duration::from_millis(200);

fn log_text(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{name}",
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

/// Each block row on `OpenCode`'s own screen: its card, its screen row, and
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

/// The text of row `y` of our frame, `cols` columns.
fn text(f: &Frame, y: u16, cols: usize) -> String {
    let cells = f.row(y).iter().filter(|c| c.width > 0).take(cols);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    row.trim_end().to_string()
}

/// The replay, and what it saw.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    /// When `OpenCode` first showed a row of each card's block that was not
    /// its last: the block is typed in the recording.
    typed: BTreeMap<CardId, Duration>,
    /// When `OpenCode` first showed each card's last row.
    last_row: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, and its entrance's step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// When the person's wheel went to `OpenCode`.
    wheel: Vec<Duration>,
    /// Frames drawn while a block was held after the wheel moved `OpenCode`'s
    /// view.
    scrolled: usize,
    /// What went wrong, frame by frame.
    faults: Vec<String>,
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

    /// Our frame at `now` against `OpenCode`'s screen: a card of a block typed
    /// here shows on ours only once `OpenCode` shows its block's last row.
    fn look(&mut self, now: Duration) {
        for (card, _, last) in token_rows(&self.agent) {
            if last {
                self.last_row.entry(card).or_insert(now);
            } else if !self.last_row.contains_key(&card) {
                self.typed.entry(card).or_insert(now);
            }
        }
        let Some(f) = self.pipe.shown() else {
            return;
        };
        // While the block is held after a wheel, our rows are OpenCode's,
        // left of its panel, and its block's rows blank where it has them.
        let typing = self
            .typed
            .iter()
            .filter(|(c, _)| !self.last_row.contains_key(c))
            .map(|(_, from)| *from)
            .min();
        let wheeled = typing.is_some_and(|from| {
            let mut wheels = self.wheel.iter().filter(|w| **w >= from);
            wheels.any(|w| now >= *w + MOVED)
        });
        if wheeled && f.held {
            self.scrolled += 1;
            let cols = self.agent.screen().size().1;
            let edge = usize::from(cols.saturating_sub(PANEL.1));
            for (y, theirs) in self.agent.screen().rows(0, cols).enumerate() {
                let theirs: String = theirs.chars().take(edge).collect();
                let want = if theirs.contains("[tile:") {
                    String::new()
                } else {
                    theirs.trim_end().to_string()
                };
                let ours = text(f, u16::try_from(y).unwrap_or(u16::MAX), edge);
                if ours != want {
                    self.faults.push(format!(
                        "{now:?}: held after the wheel, row {y} is {ours:?}, OpenCode's {want:?}"
                    ));
                    break;
                }
            }
        }
        for b in &f.bands {
            self.first_band.entry(b.card).or_insert((now, b.step));
            let typed = self.typed.contains_key(&b.card);
            if typed && !self.last_row.contains_key(&b.card) {
                self.faults.push(format!(
                    "{now:?}: card {} shown at step {} of {}, rows {}..{} of its {}, before its block's last row",
                    b.card,
                    b.step,
                    b.steps,
                    b.first,
                    b.first + b.rows,
                    b.card_rows
                ));
            }
        }
    }
}

/// Whether `input` is a turn of the wheel, as SGR mouse reports it.
fn wheel(input: &[u8]) -> bool {
    input.starts_with(b"\x1b[<64;") || input.starts_with(b"\x1b[<65;")
}

/// A log through the pipe, as the session's loop runs it.
fn replay(bytes: &[u8]) -> Lab {
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .expect("facts");
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let made = sink::make(Sink::PlaceholderKitty, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, Some(PANEL));
    pipe.scene.entrance(Some((10, 50)), steps);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        typed: BTreeMap::new(),
        last_row: BTreeMap::new(),
        first_band: BTreeMap::new(),
        wheel: Vec::new(),
        scrolled: 0,
        faults: Vec::new(),
        now: Duration::ZERO,
    };
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::In(input) => {
                // OpenCode asked for the mouse: the wheel is its own, and
                // the person's input touches the scene as it goes by, the
                // wheel told as the session's input does.
                if wheel(input) {
                    assert!(!lab.pipe.owns_mouse(), "the wheel is ours");
                    lab.wheel.push(*at);
                    lab.pipe.wheel(*at);
                }
                if lab.pipe.touched(*at) {
                    lab.pipe.frame(&mut lab.cards, *at);
                    lab.look(*at);
                }
            }
            Rec::Resize { rows, cols } => {
                if lab.pipe.resize(rows, cols, *at) {
                    lab.look(*at);
                }
                lab.agent.screen_mut().set_size(rows, cols);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                lab.agent.process(b);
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

/// The cards of blocks typed in the recording: each with when its block's
/// first and last rows came.
fn typed(lab: &Lab) -> Vec<(CardId, Duration, Duration)> {
    lab.typed
        .iter()
        .filter_map(|(card, from)| Some((*card, *from, *lab.last_row.get(card)?)))
        .filter(|(_, from, last)| from < last)
        .collect()
}

/// What is wrong with a typed block's card: it came early, late or without
/// its entrance.
fn entrance(lab: &Lab, card: CardId, last: Duration) -> Option<String> {
    match lab.first_band.get(&card) {
        None => Some(format!("card {card} never came; its last row at {last:?}")),
        Some(&(first, _)) if first < last || first > last + MOST => Some(format!(
            "card {card} first at {first:?}, its last row at {last:?}"
        )),
        Some(&(_, step)) if step != 1 => Some(format!("card {card} came at step {step}")),
        Some(_) => None,
    }
}

#[test]
fn a_block_under_opencode_s_own_wheel_comes_whole_with_its_entrance() {
    for name in SCENES {
        let lab = replay(&log_text(name));
        // The recording is the scene: a block typed here, and the wheel in
        // OpenCode's view while it was.
        let typed = typed(&lab);
        assert_eq!(typed.len(), 1, "{name}: {:?} {:?}", lab.typed, lab.last_row);
        let (card, from, last) = typed[0];
        let wheeled = lab.wheel.iter().filter(|w| (from..last).contains(w));
        assert_eq!(wheeled.count(), 9, "{name}: {:?}", lab.wheel);
        assert!(lab.faults.is_empty(), "{name}: {:#?}", lab.faults);
        assert_eq!(entrance(&lab, card, last), None, "{name}");
        // Held, as `OpenCode` has its view, while the wheel moved it.
        assert!(lab.scrolled > 10, "{name}: {}", lab.scrolled);
    }
}

/// The same on recorded runs of `OpenCode` with its side panel:
/// `TILES_OC_WHEEL` names their logs, a `:` between, as `tiles run` writes
/// them or as text. Every block typed in a run is judged, wheeled or not.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_opencode_run_brings_its_cards_whole() {
    let paths = std::env::var("TILES_OC_WHEEL").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let lab = replay(&bytes);
        let typed = typed(&lab);
        let wrong: Vec<_> = typed
            .iter()
            .filter_map(|(card, _, last)| entrance(&lab, *card, *last))
            .collect();
        let wheeled = typed.iter().map(|(_, from, last)| {
            lab.wheel
                .iter()
                .filter(|w| (*from..*last).contains(w))
                .count()
        });
        for (card, from, last) in &typed {
            let first = lab.first_band.get(card);
            println!("{path}: card {card} typed {from:?}..{last:?}, first frame {first:?}");
        }
        println!(
            "{path}: {} blocks typed, wheels in each {:?}, {} frames held after a wheel, {} faults {:?}, {wrong:?}",
            typed.len(),
            wheeled.collect::<Vec<_>>(),
            lab.scrolled,
            lab.faults.len(),
            lab.faults.first()
        );
        if typed.is_empty() || !lab.faults.is_empty() || !wrong.is_empty() {
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
