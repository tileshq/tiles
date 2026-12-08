//! A card at its block's first row, for every agent. While a block is typed,
//! no row the agent shows as that block stands blank on our screen: from the
//! frame that has its first row, the card is drawn in its place, as far as it
//! is typed or as far as the room under it goes. Measured as the matrix does
//! ('SPACE'): the rows the agent shows as the block while our frame has them
//! blank, from its first row to its card.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The longest a stretch of two or more blank block rows may last: the
/// owner's limit as recommended (red over 0.3 s).
const MOST: Duration = Duration::from_millis(300);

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

/// The block rows on the agent's own screen: card and screen row.
fn token_rows(agent: &vt100::Parser) -> Vec<(CardId, u16)> {
    let cols = agent.screen().size().1;
    let mut out = Vec::new();
    for (y, row) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        if let (Ok(id), Ok(y)) = (u64::from_str_radix(id, 16), u16::try_from(y)) {
            out.push((kitty::image_id(id), y));
        }
    }
    out
}

/// Whether row `y` of our frame shows nothing: no text and no card.
fn blank(f: &Frame, y: u16) -> bool {
    let band = f.bands.iter().any(|b| (b.row..b.row + b.rows).contains(&y));
    !band && f.row(y).iter().all(|c| c.text.as_str().trim().is_empty())
}

/// One block's space before its card.
#[derive(Debug, Default, Clone, Copy)]
struct Space {
    card: CardId,
    /// When its first row was on the agent's screen.
    first: Option<Duration>,
    /// When our frame first had its card.
    shown: Option<Duration>,
    /// The longest stretch with two or more of its rows blank, and the most
    /// rows in it.
    long: Duration,
    rows: usize,
    /// The stretch open now.
    open: Option<(Duration, usize)>,
}

impl Space {
    fn first_to_card(&self) -> Option<Duration> {
        Some(self.shown?.saturating_sub(self.first?))
    }
}

struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    blocks: BTreeMap<CardId, Space>,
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

    /// Our frame at `now` against the agent's screen.
    fn look(&mut self, now: Duration) {
        let rows = token_rows(&self.agent);
        for (card, _) in &rows {
            let s = self.blocks.entry(*card).or_insert(Space {
                card: *card,
                ..Space::default()
            });
            s.first.get_or_insert(now);
        }
        let Some(f) = self.pipe.shown() else {
            return;
        };
        for s in self.blocks.values_mut().filter(|s| s.shown.is_none()) {
            if f.bands.iter().any(|b| b.card == s.card) {
                s.shown = Some(now);
                if let Some((from, n)) = s.open.take() {
                    close(s, from, now, n);
                }
                continue;
            }
            let n = rows
                .iter()
                .filter(|(c, y)| *c == s.card && blank(f, *y))
                .count();
            match (n >= 2, s.open) {
                (true, None) => s.open = Some((now, n)),
                (true, Some((from, most))) => s.open = Some((from, most.max(n))),
                (false, Some((from, most))) => {
                    s.open = None;
                    close(s, from, now, most);
                }
                (false, None) => {}
            }
        }
    }
}

fn close(s: &mut Space, from: Duration, to: Duration, rows: usize) {
    if to.saturating_sub(from) >= s.long {
        s.long = to.saturating_sub(from);
        s.rows = s.rows.max(rows);
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink with the
/// cards shown at their first row as `when` says: each block's space.
fn replay(bytes: &[u8], when: When) -> Vec<Space> {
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
    pipe.scene.early(when);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        blocks: BTreeMap::new(),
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
    let mut out: Vec<Space> = lab.blocks.into_values().collect();
    for s in &mut out {
        if let Some((from, n)) = s.open.take() {
            close(s, from, end, n);
        }
    }
    out.sort_by_key(|s| s.first);
    out
}

/// What `TILES_FIRST_ROW_EARLY` says, as `tiles run` reads
/// `TILES_COMPOSE_EARLY`: unset is the default.
fn when() -> When {
    match std::env::var("TILES_FIRST_ROW_EARLY").as_deref() {
        Ok("1") => When::Always,
        Ok("0") => When::Never,
        _ => When::ByDefault,
    }
}

/// A recorded first chart under `fixtures/compose/first-row/`: the agent's
/// setup and its first chart, the person's input left out and every path
/// blanked. Recorded in kitty with a scripted model, on 2 December 2026.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/first-row/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// The first chart of `name` with the cards as `tiles run` shows them when
/// `TILES_COMPOSE_EARLY` is unset: its card from the frame with its first
/// row, and never two of its rows blank for longer than [`MOST`].
fn first_chart_has_no_space(name: &str) {
    let spaces = replay(&fixture(name), When::ByDefault);
    let s = spaces.first().expect("a block");
    assert!(s.shown.is_some(), "{name}: the card never showed: {s:?}");
    assert!(
        s.long <= MOST,
        "{name}: {} rows of the block blank on our screen for {:?} before its card \
         (first row to card {:?})",
        s.rows,
        s.long,
        s.first_to_card(),
    );
}

/// Claude Code 2.1.333 on the main screen, kitty 0.51.1: a 41-row card
/// in a 40-row window. Held, its longest stretch with two or more of its
/// rows blank was 35 rows for 1.39 s.
#[test]
fn claude_inline_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("claude-inline");
}

/// Claude Code 2.1.333 on the alternate screen, kitty 0.32.2. Held, its
/// longest stretch with two or more of its rows blank was 39 rows for
/// 1.45 s.
#[test]
fn claude_full_screen_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("claude-full");
}

/// Codex, kitty 0.51.1. Held, its longest stretch with two or more of its
/// rows blank was 33 rows for 1.40 s.
#[test]
fn codex_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("codex");
}

/// Pi 1.7.0, kitty 0.32.2. Held, its longest stretch with two or more of
/// its rows blank was 37 rows for 1.43 s.
#[test]
fn pi_draws_its_first_card_at_the_first_row() {
    first_chart_has_no_space("pi");
}

/// Recorded runs of any agent: `TILES_FIRST_ROW` names their logs, a `:`
/// between, as `tiles run` writes them or as text. Each block's space and
/// its first row to card are printed; none may have two or more rows blank
/// for longer than [`MOST`].
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_run_draws_its_card_at_the_first_row() {
    let paths = std::env::var("TILES_FIRST_ROW").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let spaces = replay(&bytes, when());
        for (n, s) in spaces.iter().enumerate() {
            println!(
                "{path}: chart {}: {} rows blank for {:?}; first row to card {:?}",
                n + 1,
                s.rows,
                s.long,
                s.first_to_card(),
            );
            if s.long > MOST || s.shown.is_none() {
                red.push(format!("{path} chart {}", n + 1));
            }
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}
