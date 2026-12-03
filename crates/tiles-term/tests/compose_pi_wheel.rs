//! A wheel in a hold under Pi: Pi 1.7.0 with a scripted model, recorded in
//! kitty 0.32.2 (`fixtures/compose/wheel/pi.txt`: Pi's setup, the first
//! chart's card, then from Pi's repaint after a drag to the second chart's
//! card). The person wheels up 3 and down 6 while the second chart's block of
//! 43 rows is typed; Pi's view stays scrolled, with its own scrollbar in the
//! screen's last column and 'Jump to latest message' under the conversation,
//! until Ctrl+End. Every row of a block that Pi shows in its scrolled view is
//! on our screen as the card's, as Pi has it, and never blank; a row Pi draws
//! its own line over, as 'Jump to latest message', shows that line.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::{block, kitty};

/// What Pi writes under a scrolled view.
const SCROLLED: &str = "Jump to latest message";
/// The longest a row of a block in Pi's scrolled view may be off our
/// screen: the scene's own wait for a scroll (100 ms) and a frame or two.
const MOST: Duration = Duration::from_millis(300);

fn log_text() -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/wheel/pi.txt",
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

/// Each block row on Pi's own screen: its card, its screen row, and what
/// stands on it but the token.
fn token_rows(agent: &vt100::Parser) -> Vec<(CardId, u16, String)> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for (y, row) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let end = (at + block::TOKEN_LEN).min(row.len());
        let rest = format!("{}{:w$}{}", &row[..at], "", &row[end..], w = end - at);
        if let (Ok(id), Ok(y)) = (u64::from_str_radix(id, 16), u16::try_from(y)) {
            out.push((kitty::image_id(id), y, rest.trim_end().to_string()));
        }
    }
    out
}

/// Whether `c` is one of the box-drawing characters a scrollbar is made of.
fn lines(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

/// The text of row `y` of our frame.
fn ours(f: &Frame, y: u16) -> String {
    let cells = f.row(y).iter().filter(|c| c.width > 0);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    row.trim_end().to_string()
}

/// A stretch of frames in which a block row Pi shows in its scrolled view
/// was not its card's on our screen.
#[derive(Debug, Default, Clone, Copy)]
struct Hole {
    from: Duration,
    to: Duration,
    rows: usize,
}

impl Hole {
    fn long(&self) -> Duration {
        self.to.saturating_sub(self.from)
    }
}

/// The replay, and every hole.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    open: Option<Hole>,
    holes: Vec<Hole>,
    /// Frames drawn while Pi's view was scrolled.
    scrolled: usize,
    now: Duration,
}

impl Lab {
    /// Every frame due before `until`; none before the last record fed.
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

    /// Our frame at `now` against Pi's screen.
    fn look(&mut self, now: Duration) {
        let scrolled = self.agent.screen().contents().contains(SCROLLED);
        let Some(f) = self.pipe.shown() else {
            return;
        };
        let covered = |card: CardId, y: u16| {
            f.bands
                .iter()
                .any(|b| b.card == card && (b.row..b.row + b.rows).contains(&y))
        };
        // The card's, or the line Pi drew over it, as Pi has it; its
        // scrollbar alone is no line.
        let words = |rest: &str| rest.chars().any(|c| !c.is_whitespace() && !lines(c));
        let shown = |(card, y, rest): &(CardId, u16, String)| {
            covered(*card, *y) || (words(rest) && ours(f, *y) == *rest)
        };
        let missing = token_rows(&self.agent).iter().filter(|r| !shown(r)).count();
        self.scrolled += usize::from(scrolled);
        if scrolled && missing > 0 {
            let hole = self.open.get_or_insert(Hole {
                from: now,
                to: now,
                rows: 0,
            });
            hole.to = now;
            hole.rows = hole.rows.max(missing);
        } else if let Some(mut hole) = self.open.take() {
            hole.to = now;
            self.holes.push(hole);
        }
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink: how many
/// frames were drawn while Pi's view was scrolled, and every hole.
fn replay(bytes: &[u8]) -> (usize, Vec<Hole>) {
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
        open: None,
        holes: Vec::new(),
        scrolled: 0,
        now: Duration::ZERO,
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
    if let Some(mut hole) = lab.open.take() {
        hole.to = end;
        lab.holes.push(hole);
    }
    (lab.scrolled, lab.holes)
}

/// The longest hole.
fn worst(holes: &[Hole]) -> Hole {
    holes
        .iter()
        .copied()
        .max_by_key(Hole::long)
        .unwrap_or_default()
}

#[test]
fn a_block_in_pi_s_scrolled_view_is_never_blank() {
    let (scrolled, holes) = replay(&log_text());
    // The recording is the scene: Pi's view was scrolled in many frames.
    assert!(scrolled > 20, "{scrolled}");
    let worst = worst(&holes);
    assert!(
        worst.long() <= MOST,
        "block rows Pi shows were not the card's on our screen for {:?} \
         (up to {} rows, from {:?}); every hole: {holes:?}",
        worst.long(),
        worst.rows,
        worst.from,
    );
}

/// The same on recorded runs of Pi: `TILES_PI_WHEEL` names their logs, a
/// `:` between, as `tiles run` writes them or as text.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_pi_run_shows_its_scrolled_blocks() {
    let paths = std::env::var("TILES_PI_WHEEL").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let (scrolled, holes) = replay(&bytes);
        let worst = worst(&holes);
        println!(
            "{path}: {scrolled} frames scrolled, worst hole {:?} ({} rows, from {:?}), {} holes",
            worst.long(),
            worst.rows,
            worst.from,
            holes.len()
        );
        if worst.long() > MOST {
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
