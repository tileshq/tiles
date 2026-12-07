//! An entrance under `OpenCode`'s moving view: `OpenCode` 1.19.6 with a
//! scripted model, recorded in foot 1.16.2
//! (`fixtures/compose/foot/opencode-moved.txt`: `OpenCode`'s setup, then from
//! its whole screen drawn anew after the last resize to the next chart's
//! card). A block of 41 rows, taller than the view, is typed while the person
//! wheels `OpenCode`'s own view up 3 and down 6; its card enters with its
//! last row. As it enters, the next chart's card exists and `OpenCode` moves
//! its view two rows on, opening rows under its conversation. Every entrance
//! plays main's frames in order, each step after the one before: never the
//! settled card for a frame and its entrance again after it.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// `OpenCode`'s session sidebar: shown above 120 columns, 42 wide.
const PANEL: (u16, u16) = (120, 42);

fn log_text() -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/foot/opencode-moved.txt",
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

/// The replay, and the steps each card was shown at, frame by frame.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    /// Each card's steps, each with the frame's time, one a frame.
    steps: BTreeMap<CardId, Vec<(Duration, u8, u8)>>,
}

impl Lab {
    /// Every frame due before `until`.
    fn run(&mut self, now: &mut Duration, until: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < until) {
            *now = (*now).max(due);
            self.frame(*now);
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }

    fn frame(&mut self, now: Duration) {
        self.pipe.frame(&mut self.cards, now);
        self.look(now);
    }

    fn look(&mut self, now: Duration) {
        let Some(f) = self.pipe.shown() else {
            return;
        };
        for b in &f.bands {
            let seen = self.steps.entry(b.card).or_default();
            // A card shown twice in a frame is one step.
            if seen.last().is_none_or(|(t, _, _)| *t != now) {
                seen.push((now, b.step, b.steps));
            }
        }
    }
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
        steps: BTreeMap::new(),
    };
    let mut now = Duration::ZERO;
    for (at, rec) in &recs {
        lab.run(&mut now, *at);
        now = now.max(*at);
        match *rec {
            Rec::In(_) => {
                // OpenCode asked for the mouse: the wheel is its own.
                if lab.pipe.touched(*at) {
                    lab.frame(*at);
                }
            }
            Rec::Resize { rows, cols } => {
                if lab.pipe.resize(rows, cols, *at) {
                    lab.look(*at);
                }
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, *at);
                // As the session's loop does after each read.
                let _ = lab.pipe.mouse();
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    lab.run(&mut now, end);
    lab
}

/// Each entrance in the replay, a card's steps from its first at step 1,
/// and what is wrong with it: a step shown after a later one, or one left
/// out.
fn entrances(lab: &Lab) -> Vec<(CardId, Vec<u8>, Option<String>)> {
    let mut out = Vec::new();
    for (card, seen) in &lab.steps {
        let Some(from) = seen.iter().position(|(_, step, _)| *step == 1) else {
            continue;
        };
        let mut steps: Vec<u8> = Vec::new();
        let mut wrong = None;
        for (at, step, _) in &seen[from..] {
            if let Some(&was) = steps.last()
                && was != *step
                && *step != was + 1
                && wrong.is_none()
            {
                wrong = Some(format!("{at:?}: card {card} from step {was} to {step}"));
            }
            if steps.last() != Some(step) {
                steps.push(*step);
            }
        }
        let settled = seen[from].2;
        if steps.last() != Some(&settled) && wrong.is_none() {
            wrong = Some(format!("card {card} never settled: {steps:?}"));
        }
        out.push((*card, steps, wrong));
    }
    out
}

#[test]
fn an_entrance_under_opencode_s_moving_view_plays_its_frames_in_order() {
    let lab = replay(&log_text());
    let all = entrances(&lab);
    // The next chart's card enters in the recording, whatever the wheel did
    // to the one before.
    assert!(!all.is_empty(), "{:?}", lab.steps.keys());
    for (card, steps, wrong) in &all {
        assert_eq!(*wrong, None, "card {card}: {steps:?}");
    }
}

/// The same on recorded runs of `OpenCode`: `TILES_OC_MOVED` names their
/// logs, a `:` between, as `tiles run` writes them or as text.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_opencode_run_plays_its_entrances_in_order() {
    let paths = std::env::var("TILES_OC_MOVED").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let all = entrances(&replay(&bytes));
        let wrong: Vec<_> = all.iter().filter_map(|(_, _, w)| w.clone()).collect();
        println!("{path}: {} entrances, {wrong:?}", all.len());
        if !wrong.is_empty() {
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
