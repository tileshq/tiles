//! A first chart's block that stops before its last row: the person's Escape,
//! or the agent's stall. Every recorded first chart under
//! `fixtures/compose/` is cut at 30, 60 and 90 % of its typing, then Escape
//! is pressed twice, or nothing more comes. From the card's first frame on,
//! Tiles moves no line the agent leaves where it is, hides none the agent
//! shows, and keeps the card: Claude Code's input box and status line stay
//! where the card's room put them.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

const MS: Duration = Duration::from_millis(1);
/// How long after the cut the frames are looked at: past the stall of
/// `scene::MOST`, and Escape's, by far.
const AFTER: Duration = Duration::from_secs(8);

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

/// A recorded log under `fixtures/compose/`.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// The agent's screen as text, a row each.
fn agent_rows(agent: &vt100::Parser) -> Vec<String> {
    let cols = agent.screen().size().1;
    agent.screen().rows(0, cols).collect()
}

/// When the agent first showed its first block's first row, and its last, or
/// its highest when it draws no last one: the block's typing.
fn typing(recs: &[(Duration, Rec<'_>)], size: (u16, u16)) -> (Duration, Duration) {
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let (mut id, mut first, mut last, mut top) = (None, None, None, (0, Duration::ZERO));
    for (at, rec) in recs {
        match rec {
            Rec::Resize { rows, cols } => agent.screen_mut().set_size(*rows, *cols),
            Rec::Out(b) => agent.process(b),
            _ => continue,
        }
        for row in agent_rows(&agent) {
            for t in block::find(&row.chars().collect::<Vec<_>>()) {
                let id = id.get_or_insert_with(|| t.id.clone());
                if t.id != *id {
                    continue;
                }
                if t.row == 1 {
                    first.get_or_insert(*at);
                }
                if t.row > top.0 {
                    top = (t.row, *at);
                }
                if t.row == t.rows {
                    last.get_or_insert(*at);
                }
            }
        }
    }
    let first = first.expect("a first row");
    (first, last.unwrap_or(top.1))
}

/// The text of each row of our frame.
fn rows(f: &Frame) -> Vec<String> {
    (0..f.rows)
        .map(|y| {
            let cells = f.row(y).iter().filter(|c| c.width > 0);
            let cell = |c: &str| if c.trim().is_empty() { " " } else { c }.to_string();
            cells.map(|c| cell(c.text.as_str())).collect::<String>()
        })
        .collect()
}

/// The one row that reads `line`, trimmed; `None` for none or more.
fn one(rows: &[String], line: &str) -> Option<usize> {
    let mut at = rows.iter().enumerate().filter(|(_, r)| r.trim() == line);
    let first = at.next().map(|(y, _)| y);
    first.filter(|_| at.next().is_none())
}

/// A line the judge follows: long enough to be told apart, and no token.
fn followed(line: &str) -> bool {
    let t = line.trim();
    t.chars().count() > 8 && !t.contains("[tile:")
}

/// What went wrong in one cut, each with its time.
#[derive(Debug, Default)]
struct Wrong {
    /// Lines that moved on our screen while the agent kept them in place.
    moved: Vec<String>,
    /// Lines the agent showed and our frame did not.
    hidden: Vec<String>,
    /// Frames without the card once it showed.
    away: Vec<String>,
    /// Frames looked at.
    frames: usize,
}

impl Wrong {
    fn none(&self) -> bool {
        self.moved.is_empty() && self.hidden.is_empty() && self.away.is_empty()
    }
}

/// One cut through the pipe, every frame looked at.
struct Run {
    pipe: Pipe,
    deck: Cards,
    agent: vt100::Parser,
    card: Option<CardId>,
    now: Duration,
    wrong: Wrong,
    /// Our rows and the agent's at the last frame looked at.
    was: Option<(Vec<String>, Vec<String>)>,
}

impl Run {
    /// Every frame due before `until`.
    fn until(&mut self, until: Duration) {
        let mut turns = 0;
        while let Some(due) = self.pipe.due().map(|t| t.max(self.now)) {
            if due >= until || turns > 2000 {
                break;
            }
            self.now = due;
            self.pipe.frame(&mut self.deck, due);
            self.look(due);
            turns += 1;
        }
        self.now = self.now.max(until);
    }

    /// Our frame against the agent's screen, from the card's first frame.
    fn look(&mut self, at: Duration) {
        let (Some(f), Some(card)) = (self.pipe.shown(), self.card) else {
            return;
        };
        let has = f.bands.iter().any(|b| b.card == card);
        if !has && self.was.is_none() {
            return;
        }
        let (ms, w) = (at.as_millis(), &mut self.wrong);
        w.frames += 1;
        let (ours, theirs) = (rows(f), agent_rows(&self.agent));
        if !has {
            w.away.push(format!("{ms} ms"));
        }
        if let Some(l) = theirs
            .iter()
            .filter(|l| followed(l))
            .find(|l| !ours.iter().any(|o| o.trim() == l.trim()))
        {
            w.hidden.push(format!("{ms} ms {:?}", l.trim()));
        }
        if let Some((ours_was, theirs_was)) = &self.was {
            for line in ours_was.iter().map(|l| l.trim()).filter(|l| followed(l)) {
                if let (Some(a), Some(b)) = (one(ours_was, line), one(&ours, line))
                    && a != b
                    && one(theirs_was, line) == one(&theirs, line)
                {
                    let short: String = line.chars().take(24).collect();
                    w.moved.push(format!("{ms} ms {short:?} {a} > {b}"));
                }
            }
        }
        self.was = Some((ours, theirs));
    }
}

/// `name` cut at `frac` % of its first block's typing; with `esc` the person
/// presses Escape twice there, 50 ms apart, else the agent only stops.
fn stopped(name: &str, frac: u32, esc: bool) -> Wrong {
    let bytes = fixture(name);
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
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
    let (first, last) = typing(&recs, size);
    let cut = first + last.saturating_sub(first) * frac / 100;
    let made = sink::make(Sink::PlaceholderKitty, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    pipe.scene.early(When::ByDefault);
    let mut run = Run {
        pipe,
        deck: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        card: None,
        now: Duration::ZERO,
        wrong: Wrong::default(),
        was: None,
    };
    for (at, rec) in recs.iter().filter(|(at, _)| *at <= cut) {
        run.until(*at);
        match *rec {
            Rec::Resize { rows, cols } => {
                run.pipe.resize(rows, cols, *at);
                run.agent.screen_mut().set_size(rows, cols);
            }
            Rec::Card { id, cols, rows } => {
                run.deck.known.insert(id, (cols, rows));
                run.deck.fresh.push(id);
                run.card = Some(id);
            }
            Rec::Out(b) => {
                run.agent.process(b);
                let _ = run.pipe.feed(b, *at);
            }
            _ => {}
        }
    }
    // As `tiles run` hands Escape on: the scene told, then a frame first.
    for key in [cut + MS / 1000, cut + 50 * MS].iter().filter(|_| esc) {
        run.until(*key);
        run.pipe.scene.interrupt(*key);
        run.pipe.touched(*key);
    }
    run.until(cut + AFTER);
    run.wrong
}

/// Every cut of `names`: none goes wrong.
fn every_cut_keeps_its_place(names: &[&str]) {
    let mut red = Vec::new();
    for name in names {
        for frac in [30, 60, 90] {
            for esc in [true, false] {
                let kind = if esc { "esc" } else { "stall" };
                let w = stopped(name, frac, esc);
                assert!(w.frames > 0, "{name} {kind}{frac}: the card never showed");
                if !w.none() {
                    red.push(format!("{name} {kind}{frac}: {w:?}"));
                }
            }
        }
    }
    assert!(red.is_empty(), "{red:#?}");
}

/// Claude Code inline keeps its input box and status line under the
/// conversation: the card's room moves them down while it is typed, and
/// they stay there when the block stops short.
#[test]
fn claude_codes_box_stays_where_it_is_after_an_escape_or_a_stall() {
    every_cut_keeps_its_place(&["claude", "first-row/claude-inline", "first-row/claude-full"]);
}

#[test]
fn codex_moves_no_row_after_an_escape_or_a_stall() {
    every_cut_keeps_its_place(&["codex", "first-row/codex"]);
}

#[test]
fn pi_moves_no_row_after_an_escape_or_a_stall() {
    every_cut_keeps_its_place(&["pi", "first-row/pi"]);
}
