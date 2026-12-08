//! A block taller than the view, typed past the hold's four seconds: Pi
//! 1.7.0 with a scripted model types a board of 85 rows in a screen of 56,
//! and pauses inside it, 1.9 s after its row 55 in kitty 0.32.2
//! (`fixtures/compose/tall/pi-kitty.txt`) and 2.5 s after its row 67 in
//! kitty 0.51.1 (`pi-kitty51.txt`), each time past the four seconds. Each
//! fixture is cut from a recorded run: its first write after Pi's setup is
//! Pi's screen at the cut as one write (the `vt100` crate's
//! `state_formatted` of it), every write after it is Pi's own.
//!
//! The conversation stands as held while the block is typed, never blank,
//! and the card comes whole with its block's last row, entering: it never
//! comes as far as its block is typed, growing a row at a time.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{card_id, log, logged_ids, sink};

/// The latest a card may first show after its block's last row: the
/// scene's wait for what comes under it (200 ms at most) and a frame.
const LATE: Duration = Duration::from_millis(300);

fn log_text(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/tall/{name}",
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
        logged_ids(id).find_map(|id| {
            let (cols, rows) = *self.known.get(&id)?;
            Some(Card { id, cols, rows })
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// The card a token's `id` names: as the log recorded it, before or since
/// cards had ids of their own ([`logged_ids`]), or, while it is not known
/// yet, as this build names it.
fn card_of(id: &str, known: &BTreeMap<CardId, (u16, u16)>) -> Option<CardId> {
    logged_ids(id)
        .find(|c| known.contains_key(c))
        .or_else(|| card_id(id))
}

/// Each block row on Pi's own screen: its card, its number in the block
/// and whether it is the block's last.
fn token_rows(
    agent: &vt100::Parser,
    known: &BTreeMap<CardId, (u16, u16)>,
) -> Vec<(CardId, u16, bool)> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for row in agent.screen().rows(0, cols) {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let count = row
            .get(at + 13..(at + block::TOKEN_LEN).min(row.len()))
            .unwrap_or_default();
        let (n, of) = count.split_once('/').unwrap_or_default();
        let of = of.trim_end_matches(']');
        if let (Some(card), Ok(n)) = (card_of(id, known), n.parse()) {
            out.push((card, n, n == of.parse().unwrap_or(0)));
        }
    }
    out
}

/// The replay, and what it saw.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    now: Duration,
    /// When Pi first showed a row of each card's block that was not its
    /// last, and when it first showed its last.
    first_row: BTreeMap<CardId, Duration>,
    last_row: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, at which step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// The furthest entrance step each card reached, and its settled step.
    reached: BTreeMap<CardId, (u8, u8)>,
    /// Each card's furthest row Pi showed, and since when.
    grew: BTreeMap<CardId, Vec<(Duration, u16)>>,
    faults: Vec<String>,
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

    /// Whether `card` is taller than the screen: the scene judged.
    fn tall(&self, card: CardId) -> bool {
        let rows = self.agent.screen().size().0;
        self.cards.known.get(&card).is_some_and(|c| c.1 > rows)
    }

    /// Our frame at `now` against Pi's screen, for each card taller than
    /// the screen.
    fn look(&mut self, now: Duration) {
        let rows = token_rows(&self.agent, &self.cards.known);
        for &(card, n, last) in &rows {
            let grew = self.grew.entry(card).or_default();
            if grew.last().is_none_or(|(_, m)| n > *m) {
                grew.push((now, n));
            }
            if last {
                self.last_row.entry(card).or_insert(now);
            } else if !self.last_row.contains_key(&card) {
                self.first_row.entry(card).or_insert(now);
            }
        }
        let Some(f) = self.pipe.shown() else {
            return;
        };
        let typed: Vec<CardId> = self
            .first_row
            .keys()
            .filter(|c| !self.last_row.contains_key(c) && self.tall(**c))
            .copied()
            .collect();
        for card in &typed {
            // The conversation stands while the block is typed.
            if !f.held {
                self.faults.push(format!(
                    "{now:?}: not held while card {card}'s block is typed"
                ));
            }
        }
        let bands: Vec<_> = f.bands.iter().filter(|b| self.tall(b.card)).collect();
        for b in bands {
            if typed.contains(&b.card) {
                self.faults.push(format!(
                    "{now:?}: card {} at step {}, its rows {}..{}, before its block's last row",
                    b.card,
                    b.step,
                    b.first,
                    b.first + b.rows
                ));
            }
            if let Entry::Vacant(first) = self.first_band.entry(b.card) {
                first.insert((now, b.step));
                // It comes whole: as many of its rows as Pi shows.
                let pi = rows.iter().filter(|r| r.0 == b.card).count();
                let has: usize = f
                    .bands
                    .iter()
                    .filter(|o| o.card == b.card)
                    .map(|o| usize::from(o.rows))
                    .sum();
                if has < pi {
                    self.faults.push(format!(
                        "{now:?}: card {} came cut, {has} rows of the {pi} Pi shows",
                        b.card
                    ));
                }
            }
            let reached = self.reached.entry(b.card).or_insert((b.step, b.steps));
            reached.0 = reached.0.max(b.step);
        }
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink.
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
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        now: Duration::ZERO,
        first_row: BTreeMap::new(),
        last_row: BTreeMap::new(),
        first_band: BTreeMap::new(),
        reached: BTreeMap::new(),
        grew: BTreeMap::new(),
        faults: Vec::new(),
    };
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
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
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    lab.run(end);
    lab
}

/// Every fault of the replay, with each typed block's card taller than the
/// screen: early, late, not at its entrance's first step, or its entrance
/// cut short.
fn judge(lab: &Lab) -> Vec<String> {
    let mut faults = lab.faults.clone();
    for (card, from) in lab.first_row.iter().filter(|(c, _)| lab.tall(**c)) {
        let Some(&last) = lab.last_row.get(card) else {
            faults.push(format!("card {card}'s block never ends"));
            continue;
        };
        if *from >= last {
            continue;
        }
        match lab.first_band.get(card) {
            None => faults.push(format!("card {card} never came; its last row at {last:?}")),
            Some(&(first, _)) if first < last || first > last + LATE => faults.push(format!(
                "card {card} first at {first:?}, its last row at {last:?}"
            )),
            Some(&(_, step)) if step != 1 => {
                faults.push(format!("card {card} came at step {step}"));
            }
            Some(_) => {}
        }
        if let Some(&(reached, steps)) = lab.reached.get(card)
            && reached < steps
        {
            faults.push(format!(
                "card {card}'s entrance stopped at step {reached} of {steps}"
            ));
        }
    }
    faults
}

#[test]
fn a_tall_board_pi_pauses_in_is_held_to_its_last_row() {
    let mut red = Vec::new();
    for (name, pause) in [("pi-kitty.txt", 1_800), ("pi-kitty51.txt", 2_400)] {
        let pause = Duration::from_millis(pause);
        let lab = replay(&log_text(name));
        // The recording is the scene: one block typed, taller than the
        // screen, its rows coming for longer than the hold's four seconds
        // with a pause in them.
        let typed: Vec<_> = lab
            .first_row
            .iter()
            .filter(|(c, from)| lab.last_row.get(c).is_some_and(|l| l > from))
            .map(|(c, from)| (*c, lab.last_row[c].saturating_sub(*from)))
            .collect();
        assert_eq!(typed.len(), 1, "{name}: {typed:?}");
        let (card, long) = typed[0];
        assert!(long > Duration::from_secs(5), "{name}: {long:?}");
        let (_, rows) = lab.cards.known[&card];
        assert!(rows > lab.agent.screen().size().0, "{name}: {rows} rows");
        // Pi paused across the four seconds or past them, longer than a
        // second.
        let grew = &lab.grew[&card];
        let from = lab.first_row[&card];
        let paused = grew
            .windows(2)
            .filter(|w| w[1].0 >= from + Duration::from_secs(4))
            .map(|w| w[1].0.saturating_sub(w[0].0))
            .max();
        assert!(paused.is_some_and(|p| p >= pause), "{name}: {grew:?}");
        let faults = judge(&lab);
        if !faults.is_empty() {
            red.push((name, faults));
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}

/// The same on recorded runs: `TILES_PI_TALL` names their logs, a `:`
/// between, as `tiles run` writes them or as text.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_tall_block_is_held_to_its_last_row() {
    let paths = std::env::var("TILES_PI_TALL").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let lab = replay(&bytes);
        let faults = judge(&lab);
        println!("{path}: {} faults", faults.len());
        for fault in &faults {
            println!("  {fault}");
        }
        if !faults.is_empty() {
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
