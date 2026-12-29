//! A chart arrives whole as soon as its tool returns (ADR-235).
//!
//! The chart server writes the card and returns; the composed screen sees
//! the card then (its `c` record), seconds before the model types the
//! card's block. Every recorded session is replayed through the real pipe
//! with each harness's default, once as recorded and once with the model
//! slow to type the block after the tool returned, as real models are. Per
//! card it measures:
//!
//! - the time from the card's record to the first frame with the whole
//!   card, every row of it, or as many as the view holds;
//! - the frames on which the card shows fewer of its rows, not cut by the
//!   view's top: a card that grows or stands in part;
//! - the frames on which a line of the conversation shown on the frame
//!   before, and still on the agent's screen, is missing between lines that
//!   are shown: a card over text.
//!
//! `TILES_ARRIVE_TABLE=1` prints the measures as a table; `TILES_ARRIVE_LOGS`
//! adds recorded sessions from outside the tree, `harness=path` separated by
//! `:`.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};

/// The owner's limit: the whole card in view this long after its tool
/// returned.
const WHOLE: Duration = Duration::from_millis(500);

/// A real model's wait between the tool's return and its block: time to
/// its first token and the words before the block (SAI-515: 7 to 10 s on
/// `OpenCode`).
const SLOW: Duration = Duration::from_secs(7);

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
        let id = tiles_term::compose::types::logged_ids(id).find(|c| self.known.contains_key(c))?;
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

/// Whose session it is, for its default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Harness {
    OpenCode,
    Claude,
    Codex,
    Pi,
}

impl Harness {
    /// As `tiles run` sets it with `TILES_COMPOSE_EARLY` unset, or as
    /// `TILES_ARRIVE_WHEN` says (`never`, `default`, `always`).
    fn when(self) -> When {
        match std::env::var("TILES_ARRIVE_WHEN").as_deref() {
            Ok("never") => When::Never,
            Ok("default") => When::ByDefault,
            Ok("always") => When::Always,
            _ => tiles_term::compose::scene::default_when(self == Self::OpenCode),
        }
    }

    fn of(name: &str) -> Self {
        match name {
            "opencode" => Self::OpenCode,
            "claude" => Self::Claude,
            "codex" => Self::Codex,
            "pi" => Self::Pi,
            other => panic!("no harness {other}"),
        }
    }
}

/// One card, as it came.
#[derive(Debug, Clone)]
struct Arrival {
    card: CardId,
    rows: u16,
    /// Its record: the tool returned.
    made: Duration,
    /// Its first frame with any row of it.
    first: Option<Duration>,
    /// Its first frame with the whole card.
    whole: Option<Duration>,
    /// Frames on which it stood in part.
    partial: usize,
    first_partial: Option<String>,
    /// Frames on which it covered a line of text.
    over: usize,
    first_over: Option<String>,
}

impl Arrival {
    fn to_whole(&self) -> Option<Duration> {
        Some(self.whole?.saturating_sub(self.made))
    }
}

/// The conversation's lines on the agent's own screen, top first: no
/// block, fence or blank row.
fn talk(agent: &vt100::Parser) -> Vec<String> {
    let cols = agent.screen().size().1;
    agent
        .screen()
        .rows(0, cols)
        .map(|r| r.trim().to_string())
        .filter(|r| r.chars().count() >= 4 && !r.contains("[tile:") && !r.starts_with("```"))
        .collect()
}

/// The rows of a frame, as text.
fn frame_text(f: &Frame) -> Vec<String> {
    (0..f.rows)
        .map(|y| f.row(y).iter().map(|c| c.text.as_str()).collect::<String>().trim().to_string())
        .collect()
}

struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    arrivals: Vec<Arrival>,
    /// Lines on the frame before.
    before: HashSet<String>,
    now: Duration,
}

impl Lab {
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

    fn look(&mut self, now: Duration) {
        let Some(f) = self.pipe.shown() else {
            return;
        };
        let text = frame_text(f);
        let shown: HashSet<String> = text.iter().filter(|t| !t.is_empty()).cloned().collect();
        // Lines on the agent's screen that were on our frame before: one of
        // them missing between two that show is covered.
        let lines = talk(&self.agent);
        let at: Vec<bool> = lines.iter().map(|l| shown.contains(l)).collect();
        let mut covered = None;
        for (i, l) in lines.iter().enumerate() {
            let above = at[..i].iter().any(|a| *a);
            let below = at[i + 1..].iter().any(|a| *a);
            let uniq = lines.iter().filter(|o| *o == l).count() == 1;
            if !at[i] && above && below && uniq && self.before.contains(l) {
                covered = Some(l.clone());
                break;
            }
        }
        for a in &mut self.arrivals {
            if now < a.made {
                continue;
            }
            let bands: Vec<_> = f.bands.iter().filter(|b| b.card == a.card).collect();
            let rows: u16 = bands.iter().map(|b| b.rows).sum();
            if rows == 0 {
                continue;
            }
            a.first.get_or_insert(now);
            let top = bands.iter().map(|b| b.row).min().unwrap_or(0);
            let cut_above = top == 0 && rows < a.rows;
            if rows >= a.rows || cut_above {
                a.whole.get_or_insert(now);
            } else {
                a.partial += 1;
                a.first_partial.get_or_insert_with(|| {
                    format!("{} ms: {rows} of {} rows from row {top}", now.as_millis(), a.rows)
                });
            }
            if let Some(line) = &covered {
                a.over += 1;
                a.first_over.get_or_insert_with(|| format!("{} ms: {line:?}", now.as_millis()));
            }
        }
        self.before = shown;
    }
}

/// `bytes` through the pipe, every record after each card's own put off by
/// `slow`: the model's wait before it types the block.
fn replay(bytes: &[u8], when: When, slow: Duration) -> Vec<Arrival> {
    let mut late = Duration::ZERO;
    let mut recs: Vec<(Duration, Rec<'_>)> = Vec::new();
    for (us, r) in log::read(bytes) {
        let at = Duration::from_micros(us) + late;
        recs.push((at, r));
        if matches!(r, Rec::Card { .. }) {
            late += slow;
        }
    }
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
        arrivals: Vec::new(),
        before: HashSet::new(),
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
                lab.arrivals.push(Arrival {
                    card: id,
                    rows,
                    made: *at,
                    first: None,
                    whole: None,
                    partial: 0,
                    first_partial: None,
                    over: 0,
                    first_over: None,
                });
            }
            Rec::Out(b) => {
                lab.agent.process(b);
                let _ = lab.pipe.feed(b, *at);
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(2);
    lab.run(end);
    lab.arrivals
}

/// A recorded session under `fixtures/compose/`.
fn fixture(path: &str) -> Vec<u8> {
    let path = format!("{}/../../fixtures/compose/{path}.txt", env!("CARGO_MANIFEST_DIR"));
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// Every session measured: its harness, its name and its log.
fn sessions() -> Vec<(Harness, String, Vec<u8>)> {
    let mut out: Vec<(Harness, String, Vec<u8>)> = [
        (Harness::OpenCode, "opencode"),
        (Harness::OpenCode, "foot/opencode-live"),
        (Harness::OpenCode, "konsole/opencode"),
        (Harness::Claude, "claude"),
        (Harness::Claude, "first-row/claude-inline"),
        (Harness::Claude, "first-row/claude-full"),
        (Harness::Codex, "codex"),
        (Harness::Codex, "first-row/codex"),
        (Harness::Pi, "pi"),
        (Harness::Pi, "first-row/pi"),
    ]
    .into_iter()
    .map(|(h, n)| (h, n.to_string(), fixture(n)))
    .collect();
    if let Ok(more) = std::env::var("TILES_ARRIVE_LOGS") {
        for item in more.split(':').filter(|s| !s.is_empty()) {
            let (h, path) = item.split_once('=').expect("harness=path");
            let raw = std::fs::read(path).expect("the log");
            let bytes = if raw.starts_with(b"TILESLOG 1 text") {
                log::from_text(&raw).expect("a text log")
            } else {
                raw
            };
            out.push((Harness::of(h), path.to_string(), bytes));
        }
    }
    out
}

/// Every card of every session, as recorded and slow.
fn measured() -> Vec<(String, Duration, Arrival)> {
    let mut out = Vec::new();
    for (h, name, bytes) in sessions() {
        for slow in [Duration::ZERO, SLOW] {
            for a in replay(&bytes, h.when(), slow) {
                out.push((name.clone(), slow, a));
            }
        }
    }
    if std::env::var("TILES_ARRIVE_TABLE").as_deref() == Ok("1") {
        println!("| session | model wait | card rows | record to whole | partial frames | over text |");
        println!("|---|---|---|---|---|---|");
        for (name, slow, a) in &out {
            println!(
                "| {name} | {} s | {} | {} | {} | {} |",
                slow.as_secs(),
                a.rows,
                a.to_whole().map_or("never".to_string(), |d| format!("{} ms", d.as_millis())),
                a.partial,
                a.over,
            );
        }
    }
    out
}

#[test]
fn every_card_is_whole_within_half_a_second_of_its_tool_returning() {
    let late: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.to_whole().is_none_or(|d| d > WHOLE))
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x} whole after {:?}",
                slow.as_secs(),
                a.card,
                a.to_whole()
            )
        })
        .collect();
    assert!(late.is_empty(), "{} cards late:\n{}", late.len(), late.join("\n"));
}

#[test]
fn no_card_shows_in_part_or_grows() {
    let grew: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.partial > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x} in part on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.partial,
                a.first_partial.unwrap_or_default()
            )
        })
        .collect();
    assert!(grew.is_empty(), "{} cards in part:\n{}", grew.len(), grew.join("\n"));
}

#[test]
fn no_card_covers_a_line_of_text() {
    let over: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.over > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x} over text on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.over,
                a.first_over.unwrap_or_default()
            )
        })
        .collect();
    assert!(over.is_empty(), "{} cards over text:\n{}", over.len(), over.join("\n"));
}
