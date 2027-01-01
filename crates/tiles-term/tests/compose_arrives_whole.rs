//! A chart arrives whole as soon as its tool returns (ADR-238).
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
//! - the frames on which a line of the conversation on the agent's screen
//!   is missing between lines that are shown: a card over text;
//! - the frames, while it is the latest card, that show a line of the
//!   agent's more often than the agent does: a row moved ahead twice;
//! - the frames, a second after its block's last row is on the agent's
//!   screen, with a line of the agent's off the row the agent has it on:
//!   the conversation Tiles moved ahead not where the agent put it;
//! - the frames on which the card moves and the line of the conversation
//!   over it does not, or by other rows: a card that jumps;
//! - the frames, before its block is typed whole, on which the line over it
//!   is one that stood over the line it first stood under: a card out of
//!   its place, as under the last line of a view wheeled up.
//!
//! Scripted `OpenCode` sessions add what no recording has: two chart tools
//! that return in one turn, a turn that ends with no block before the next
//! chart, and the person wheeling the view between a tool's return and its
//! block: with more than a screen written while the view is up, with text
//! typed or the window resized while it is up, and back by a click on
//! `OpenCode` 2's mark (ADR-242). Each scripted `OpenCode` session is
//! replayed again with a prompt queued on every screen (`queued/`), its
//! queued-prompt dock between the conversation and the box.
//!
//! `TILES_ARRIVE_TABLE=1` prints the measures as a table; `TILES_ARRIVE_LOGS`
//! adds recorded sessions from outside the tree, `harness=path` separated by
//! `:`.

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::time::Duration;

use tiles_term::block;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, Band, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};

/// The limit: the whole card in view this long after its tool
/// returned.
const WHOLE: Duration = Duration::from_millis(500);

/// A real model's wait between the tool's return and its block: time to
/// its first token and the words before the block (SAI-515: 7 to 10 s on
/// `OpenCode`).
const SLOW: Duration = Duration::from_secs(7);

/// How long after its block's last row the conversation may still stand
/// off the agent's rows: the hold after the last row and the agent's own
/// redraw.
const SETTLE: Duration = Duration::from_millis(1000);

/// How often `tiles run` looks for a new card in the cache while the agent
/// writes nothing.
const POLL: Duration = tiles_term::compose::pipe::POLL;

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
    /// `TILES_ARRIVE_WHEN` says (`never`, `default`, `always`, `main`).
    fn when(self) -> When {
        match std::env::var("TILES_ARRIVE_WHEN").as_deref() {
            Ok("always") => When::Always,
            // As main had it before ADR-238: `OpenCode` held, the rest shown
            // from the block's second row.
            Ok("default") => When::ByDefault,
            Ok("main") if self != Self::OpenCode => When::ByDefault,
            // `tiles run`'s: every card ahead, a block refused that held to
            // its last row (`never`).
            _ => When::Never,
        }
    }

    /// The side panel `tiles run` gives the pipe for this harness.
    fn panel(self) -> Option<(u16, u16)> {
        (self == Self::OpenCode).then_some(OPENCODE_PANEL)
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

/// Where a card stood on a frame: its first row's place, the line over it
/// and that line's row, and the lines between them.
type Stood = (i32, Option<(String, i32)>, usize);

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
    /// Each frame with any of it: when, its rows, its top row, and whether
    /// its first rows are above the view.
    samples: Vec<(Duration, u16, u16, bool)>,
    /// Its block's rows on the agent's screen at the last frame, with the
    /// number of each.
    seen: BTreeMap<u16, u16>,
    /// Where it stood on the frame before: its first row's place, the line
    /// over it, and the lines between them.
    place: Option<Stood>,
    /// Frames on which it moved and the line over it did not, or by other
    /// rows: a card that jumps.
    jumps: usize,
    first_jump: Option<String>,
    /// Frames, while it is the latest card, with a line of the agent's
    /// twice.
    twice: usize,
    first_twice: Option<String>,
    /// The first frame with its block's last row on the agent's screen.
    landed: Option<Duration>,
    /// The fewest last rows of its blocks on the agent's screen since its
    /// tool returned: a block of the same card from before is not this
    /// one landing.
    ended_before: Option<usize>,
    /// Frames, [`SETTLE`] after its block landed and while it is the latest
    /// card, with a line of the agent's off its row.
    drift: usize,
    first_drift: Option<String>,
    /// Frames on which it covered a line of text.
    over: usize,
    first_over: Option<String>,
    /// The line it first stood under, and that line's row on the frame,
    /// followed as the frame's lines move.
    stood: Option<(String, i32)>,
    /// Frames, before its block is typed whole, on which it stood under
    /// a line over that one: by place, not by words, as the model may
    /// write the same words again.
    astray: usize,
    first_astray: Option<String>,
    /// The lines it stood under before its block was typed whole.
    unders: HashSet<String>,
    /// Whether a row of its block has been on the agent's screen.
    typed_seen: bool,
    /// Frames on which it stood while its block, seen before, was on the
    /// agent's screen no more: a card away from its block.
    away: usize,
    first_away: Option<String>,
    /// Frames, after its first, with none of it.
    gone: Vec<Duration>,
    /// Each frame with any of it: when, the entrance step it shows (the
    /// least of its bands') and the settled card's step.
    steps: Vec<(Duration, u8, u8)>,
    /// The frames after it first showed, before a row of its block was on
    /// the agent's screen, that show none of it.
    left: Vec<Duration>,
    /// When a row of its block was first on the agent's screen: the text
    /// over the block is in place then.
    typed_at: Option<Duration>,
    /// Its first frame, if that came before any row of its block was on
    /// the agent's screen: shown out of reading order.
    early: Option<String>,
    /// The line it first stood under, and its first row's place below
    /// that line, as long as the line is on the frame once.
    kept: Option<(String, i32)>,
    /// Frames on which it stood at another place below that line: moved by
    /// text written over it, or by a place told again.
    slid: usize,
    first_slid: Option<String>,
    /// The first frame since its record whose bytes place a kitty picture
    /// (`a=T` or `a=p`): a session of one card, its picture.
    pictured: Option<Duration>,
}

impl Arrival {
    fn to_whole(&self) -> Option<Duration> {
        Some(self.whole?.saturating_sub(self.made))
    }

    /// It shows as `bands` at `now`: its first frame, and the step shown;
    /// out of reading order if no row of its block has been typed yet.
    fn shown(&mut self, bands: &[&Band], now: Duration) {
        if self.first.is_none() && !self.typed_seen {
            self.early = Some(format!(
                "{} ms, {} ms after its tool returned, its block not yet typed",
                now.as_millis(),
                now.saturating_sub(self.made).as_millis()
            ));
        }
        self.first.get_or_insert(now);
        let step = bands.iter().map(|b| b.step).min().unwrap_or(0);
        let settled = bands.iter().map(|b| b.steps).max().unwrap_or(0);
        self.steps.push((now, step, settled));
    }

    /// Its entrance as shown from its first frame with any of it: the
    /// card's states on the way, the settled one included, and how long
    /// after that first frame it settled; `None` for never.
    fn entrance(&self) -> (usize, Option<Duration>) {
        let Some(&(since, ..)) = self.steps.first() else {
            return (0, None);
        };
        let mut states = 0;
        let mut last = None;
        for &(at, step, settled) in &self.steps {
            if last != Some(step) {
                states += 1;
                last = Some(step);
            }
            if step >= settled {
                return (states, Some(at.saturating_sub(since)));
            }
        }
        (states, None)
    }
}

thread_local! {
    /// The harness's side panel, as `tiles run` gives it the pipe
    /// (`Harness::side_panel`): where a session's conversation ends.
    static PANEL: std::cell::Cell<Option<(u16, u16)>> = const { std::cell::Cell::new(None) };
}

/// `OpenCode`'s side panel: shown over 120 columns, 42 wide.
const OPENCODE_PANEL: (u16, u16) = (120, 42);

/// The conversation's columns in a screen `cols` wide: left of the panel.
fn edge(cols: u16) -> u16 {
    match PANEL.get() {
        Some((above, takes)) if cols > above => cols.saturating_sub(takes),
        _ => cols,
    }
}

/// Whether `r`, a row of the agent's trimmed, is a line of the
/// conversation: no token or piece of one, fence, or Claude Code's word for the fence,
/// which Tiles blanks over a card's block.
fn line(r: &str) -> bool {
    r.chars().count() >= 4 && !r.contains("tile:") && !r.starts_with("```") && r != "tiles"
}

/// Row `r`'s words: its runs of printable ASCII, one space between. A
/// symbol the agent's own screen reader and Tiles' draw apart (`⚙`, `·`,
/// a box's border) is left out of both.
fn words(r: &str) -> String {
    r.split(|c: char| !c.is_ascii_graphic())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The conversation's lines on the agent's own screen, top first: no
/// block, fence or blank row.
fn talk(agent: &vt100::Parser) -> Vec<String> {
    let cols = edge(agent.screen().size().1);
    agent
        .screen()
        .rows(0, cols)
        .map(|r| words(&r))
        .filter(|r| line(r))
        .collect()
}

/// The rows of card `card`'s block on the agent's screen with text of
/// the agent's beside the token.
fn texted_rows(agent: &vt100::Parser, card: CardId) -> u16 {
    let cols = edge(agent.screen().size().1);
    let n = agent
        .screen()
        .rows(0, cols)
        .filter(|r| {
            let Some(at) = r.find("[tile:") else {
                return false;
            };
            let token = &r[at..];
            let ours = token
                .get(6..12)
                .is_some_and(|id| tiles_term::compose::types::logged_ids(id).any(|c| c == card));
            ours && token.get(19..).is_some_and(|rest| !rest.trim().is_empty())
        })
        .count();
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// Each row of the agent's screen with a token of card `card`, and its
/// number.
fn token_rows(agent: &vt100::Parser, card: CardId) -> BTreeMap<u16, u16> {
    let cols = edge(agent.screen().size().1);
    let mut out = BTreeMap::new();
    for (y, r) in agent.screen().rows(0, cols).enumerate() {
        let Some(at) = r.find("[tile:") else {
            continue;
        };
        let token = &r[at..];
        let ours = token
            .get(6..12)
            .is_some_and(|id| tiles_term::compose::types::logged_ids(id).any(|c| c == card));
        let n = token.get(13..15).and_then(|n| n.parse::<u16>().ok());
        if let (true, Some(n), Ok(y)) = (ours, n, u16::try_from(y)) {
            out.insert(y, n);
        }
    }
    out
}

/// The lines of the conversation on a frame's rows `from` to `to`, both
/// left out.
fn lines_between(text: &[String], from: usize, to: u16) -> usize {
    text.iter()
        .take(usize::from(to))
        .skip(from + 1)
        .filter(|t| line(t))
        .count()
}

/// The rows of a frame, as text.
fn frame_text(f: &Frame) -> Vec<String> {
    let cols = usize::from(edge(f.cols));
    (0..f.rows)
        .map(|y| {
            let row = f
                .row(y)
                .iter()
                .take(cols)
                .map(|c| {
                    if c.text.is_blank() {
                        " "
                    } else {
                        c.text.as_str()
                    }
                })
                .collect::<String>();
            words(&row)
        })
        .collect()
}

impl Arrival {
    /// Card `card` of `rows`, its tool returned `made`.
    fn new(card: CardId, rows: u16, made: Duration) -> Self {
        Self {
            card,
            rows,
            made,
            first: None,
            whole: None,
            partial: 0,
            first_partial: None,
            samples: Vec::new(),
            seen: BTreeMap::new(),
            twice: 0,
            first_twice: None,
            place: None,
            jumps: 0,
            first_jump: None,
            landed: None,
            ended_before: None,
            drift: 0,
            first_drift: None,
            over: 0,
            first_over: None,
            stood: None,
            unders: HashSet::new(),
            typed_seen: false,
            away: 0,
            first_away: None,
            gone: Vec::new(),
            steps: Vec::new(),
            left: Vec::new(),
            astray: 0,
            first_astray: None,
            typed_at: None,
            early: None,
            kept: None,
            slid: 0,
            first_slid: None,
            pictured: None,
        }
    }

    /// Where it stands at `now`, its first row's place `head` on a frame of
    /// rows `text`, `over` the line nearest over it: the same place below
    /// the line it first stood under as on its first frame, or it slid.
    fn keeps(&mut self, text: &[String], head: i32, over: Option<&(String, i32)>, now: Duration) {
        let Some((line, below)) = &self.kept else {
            self.kept = over.map(|(l, y)| (l.clone(), head - y));
            return;
        };
        let mut at = text.iter().enumerate().filter(|(_, t)| *t == line);
        let (Some((y, _)), None) = (at.next(), at.next()) else {
            return;
        };
        let now_below = head - i32::try_from(y).unwrap_or(0);
        if now_below != *below {
            self.slid += 1;
            self.first_slid.get_or_insert_with(|| {
                format!(
                    "{} ms: {now_below} rows under {line:?}, first {below}",
                    now.as_millis()
                )
            });
        }
    }

    /// The faults of a frame at `now` while it is the latest card: a line
    /// `twice`, and one off its row (`drift`) once its block landed and
    /// settled on the `agent`'s screen.
    fn count(
        &mut self,
        agent: &vt100::Parser,
        twice: Option<&str>,
        drift: Option<&str>,
        now: Duration,
    ) {
        if let Some(l) = twice {
            self.twice += 1;
            self.first_twice
                .get_or_insert_with(|| format!("{} ms: {l:?}", now.as_millis()));
        }
        let ended = token_rows(agent, self.card)
            .values()
            .filter(|n| **n == self.rows)
            .count();
        let before = *self.ended_before.get_or_insert(ended);
        self.ended_before = Some(before.min(ended));
        if ended > before {
            self.landed.get_or_insert(now);
        }
        if let (Some(d), Some(landed)) = (drift, self.landed)
            && now >= landed + SETTLE
        {
            self.drift += 1;
            self.first_drift
                .get_or_insert_with(|| format!("{} ms: {d}", now.as_millis()));
        }
    }

    /// The conversation only grows under a card: the line over it at `now`,
    /// `over` and its row, is the one it first stood under or one under
    /// that, until a row of its block is on the `agent`'s screen (from
    /// then on the card's place is its block's, which the drift and away
    /// counts judge).
    ///
    /// Where it stands is also judged against the line it first stood
    /// under, its first row at `head` on a frame of rows `text`
    /// ([`Arrival::keeps`]).
    fn stands(
        &mut self,
        agent: &vt100::Parser,
        over: Option<&(String, i32)>,
        (text, head): (&[String], i32),
        now: Duration,
    ) {
        self.keeps(text, head, over, now);
        let over = over.map(|(l, y)| (l.as_str(), *y));
        let typed = !token_rows(agent, self.card).is_empty();
        let Some((l, y)) = over.filter(|_| !typed) else {
            return;
        };
        self.unders.insert(l.to_owned());
        match &self.stood {
            None => self.stood = Some((l.to_owned(), y)),
            Some((first, row)) if y < *row => {
                self.astray += 1;
                self.first_astray.get_or_insert_with(|| {
                    format!(
                        "{} ms: under {l:?} at row {y}, first under {first:?}, now at row {row}",
                        now.as_millis()
                    )
                });
            }
            Some(_) => {}
        }
    }

    /// It stands over the agent's `line` at `now`, if any.
    fn covers(&mut self, line: Option<&str>, now: Duration) {
        if let Some(line) = line {
            self.over += 1;
            self.first_over
                .get_or_insert_with(|| format!("{} ms: {line:?}", now.as_millis()));
        }
    }

    /// Whether a row of its block is on the `agent`'s screen now; and
    /// whether one has been, since.
    fn saw(&mut self, agent: &vt100::Parser, now: Duration) -> bool {
        let on = !token_rows(agent, self.card).is_empty();
        self.typed_seen |= on;
        if on {
            self.typed_at.get_or_insert(now);
        }
        on
    }

    /// It stands in `bands` at `now`: away from its block, if a row of the
    /// block was on the agent's screen before and none is (`on_agent`).
    fn away(&mut self, on_agent: bool, bands: &[&Band], now: Duration) {
        if !self.typed_seen || on_agent {
            return;
        }
        self.away += 1;
        self.first_away.get_or_insert_with(|| {
            let rows: u16 = bands.iter().map(|b| b.rows).sum();
            let top = bands.iter().map(|b| b.row).min().unwrap_or(0);
            format!("{} ms: {rows} rows from row {top}", now.as_millis())
        });
    }

    /// It shows none of its rows at `now`, a row of its block on the
    /// agent's screen or not (`on_agent`): gone, if it showed before; and
    /// left before its block, if no row of the block has been on the screen.
    fn off(&mut self, on_agent: bool, now: Duration) {
        self.gone.extend(self.first.map(|_| now));
        if !on_agent && !self.typed_seen {
            self.left.extend(self.first.map(|_| now));
        }
    }

    /// When it first stood whole, and the frames before or after with it
    /// in part.
    fn judge(&mut self) {
        let most = self.rows;
        for &(at, rows, top, cut) in &self.samples {
            if rows >= most || cut {
                self.whole.get_or_insert(at);
            } else {
                self.partial += 1;
                self.first_partial.get_or_insert_with(|| {
                    format!(
                        "{} ms: {rows} of {most} rows from row {top}",
                        at.as_millis()
                    )
                });
            }
        }
    }
}

/// What is wrong on a frame, whatever card it shows: a line of the agent's
/// covered, one shown twice, one off its row.
struct Faults {
    covered: Option<String>,
    twice: Option<String>,
    drift: Option<String>,
}

struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: vt100::Parser,
    arrivals: Vec<Arrival>,
    /// The conversation's lines on the agent's screen at the look before:
    /// a line it shows at one look alone, in the middle of drawing its
    /// screen anew, is not judged.
    talk_before: HashSet<String>,
    /// The frame's rows at the look before, to follow lines as they move.
    text_before: Vec<String>,
    now: Duration,
}

impl Lab {
    fn run(&mut self, until: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < until) {
            self.now = self.now.max(due);
            let out = self.pipe.frame(&mut self.cards, self.now);
            if places(&out) {
                for a in &mut self.arrivals {
                    if self.now >= a.made {
                        a.pictured.get_or_insert(self.now);
                    }
                }
            }
            self.look(self.now);
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }

    /// With `TILES_ARRIVE_DUMP=<ms>`, the frame `f` (its rows `text`) and
    /// the agent's screen side by side, within `TILES_ARRIVE_SPAN` ms (300
    /// unless set) of that time.
    fn dump(&self, f: &Frame, text: &[String], now: Duration) {
        if let Ok(at) = std::env::var("TILES_ARRIVE_DUMP") {
            let at: u128 = at.parse().unwrap_or(0);
            let span: u128 = std::env::var("TILES_ARRIVE_SPAN")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(300);
            if now.as_millis() + span >= at && now.as_millis() <= at + span {
                let cols = edge(self.agent.screen().size().1);
                let theirs: Vec<String> = self.agent.screen().rows(0, cols).collect();
                println!("=== {} ms", now.as_millis());
                for (y, t) in text.iter().enumerate() {
                    let y16 = u16::try_from(y).unwrap_or(0);
                    let band = f
                        .bands
                        .iter()
                        .find(|b| (b.row..b.row + b.rows).contains(&y16));
                    let mark = band.map_or(' ', |_| '#');
                    let a: String = theirs
                        .get(y)
                        .map(|r| r.chars().take(60).collect())
                        .unwrap_or_default();
                    let o: String = t.chars().take(60).collect();
                    println!("{y:3}{mark}{o:<60} | {a}");
                }
            }
        }
    }

    /// The lines of the frame `f` (its rows `text`), and what is wrong on
    /// it whatever card it shows.
    fn faults(&self, f: &Frame, text: &[String]) -> Faults {
        let shown: HashSet<String> = text.iter().filter(|t| !t.is_empty()).cloned().collect();
        // Lines on the agent's screen at this look and the one before: one
        // of them missing between two that show is covered.
        let lines = talk(&self.agent);
        let at: Vec<bool> = lines.iter().map(|l| shown.contains(l)).collect();
        let mut covered = None;
        // A line the agent shows once and the frame once: where it shows,
        // it is the same line.
        let once = |l: &String| {
            lines.iter().filter(|o| *o == l).count() == 1
                && text.iter().filter(|t| *t == l).count() <= 1
        };
        let sure: Vec<bool> = lines.iter().zip(&at).map(|(l, a)| *a && once(l)).collect();
        for (i, l) in lines.iter().enumerate() {
            let above = sure[..i].iter().any(|a| *a);
            let below = sure[i + 1..].iter().any(|a| *a);
            if !at[i] && above && below && once(l) && self.talk_before.contains(l) {
                covered = Some(l.clone());
                break;
            }
        }
        // Lines moved off the view's top ahead of the agent while the
        // view's top rows stand blank: text gone for no room. A harness
        // leaves at most three blank rows between its lines.
        let first_shown = at.iter().position(|a| *a);
        let pushed = first_shown.is_some_and(|i| i > 0);
        let banded = |y: usize| {
            f.bands
                .iter()
                .any(|b| (usize::from(b.row)..usize::from(b.row + b.rows)).contains(&y))
        };
        let blank_top = (0..text.len())
            .take_while(|y| text[*y].is_empty() && !banded(*y))
            .count();
        if covered.is_none() && pushed && blank_top > 3 && !f.bands.is_empty() {
            covered = Some(format!(
                "{} (moved off the top over {blank_top} blank rows)",
                lines[0]
            ));
        }
        // A line of the agent's shown more often than the agent shows it.
        let mut twice = None;
        for l in lines.iter().collect::<HashSet<_>>() {
            let theirs = lines.iter().filter(|o| *o == l).count();
            let ours = text.iter().filter(|t| *t == l).count();
            if ours > theirs {
                twice = Some(l.clone());
                break;
            }
        }
        // Each of the agent's lines on its own row of the frame: the
        // conversation where the agent has it, every row.
        let rows_now: Vec<String> = conversation(&self.agent).iter().map(|r| words(r)).collect();
        let drift = rows_now.iter().enumerate().find_map(|(y, r)| {
            (line(r) && text.get(y) != Some(r))
                .then(|| format!("row {y} {r:?}, the frame has {:?}", text.get(y)))
        });
        Faults {
            covered,
            twice,
            drift,
        }
    }

    /// With `TILES_ARRIVE_NOTES` set, what the scene noted since the look
    /// before, as `ahead: no input box`.
    fn notes(&mut self, now: Duration) {
        if std::env::var_os("TILES_ARRIVE_NOTES").is_some() {
            for n in self.pipe.scene.notes() {
                println!("{} ms note: {n}", now.as_millis());
            }
        }
    }

    fn look(&mut self, now: Duration) {
        self.notes(now);
        let Some(f) = self.pipe.shown() else {
            return;
        };
        let text = frame_text(f);
        self.dump(f, &text, now);
        follow(&mut self.arrivals, &self.text_before, &text);
        let Faults {
            covered,
            twice,
            drift,
        } = self.faults(f, &text);
        let latest = self.arrivals.iter().rposition(|a| now >= a.made);
        for (i, a) in self.arrivals.iter_mut().enumerate() {
            if now < a.made {
                continue;
            }
            if Some(i) == latest {
                a.count(&self.agent, twice.as_deref(), drift.as_deref(), now);
            }
            let on_agent = a.saw(&self.agent, now);
            let bands: Vec<_> = f.bands.iter().filter(|b| b.card == a.card).collect();
            let rows: u16 = bands.iter().map(|b| b.rows).sum();
            if rows == 0 {
                a.off(on_agent, now);
                continue;
            }
            a.away(on_agent, &bands, now);
            a.shown(&bands, now);
            let top = bands.iter().map(|b| b.row).min().unwrap_or(0);
            // Its first rows above the view, or its last under the view's
            // foot as a shrink or the agent's own scrolled view leaves it: as
            // many as the view holds.
            // The block's first row on the agent's own screen: its rows over
            // it are above the agent's view, or under a prompt it pins there.
            let agent_first = token_rows(&self.agent, a.card).into_iter().next();
            let screen = conversation(&self.agent);
            let scrolled = screen
                .iter()
                .any(|r| r.contains("Jump to bottom") || r.contains("Back to bottom"));
            let cut_above = bands.iter().min_by_key(|b| b.row).is_some_and(|b| {
                b.first > 0 && (b.row == 0 || agent_first == Some((b.row, b.first + 1)))
            }) || bands.iter().max_by_key(|b| b.row).is_some_and(|b| {
                b.first + b.rows < b.card_rows && (b.row + b.rows == f.rows || scrolled)
            });
            // A token row with the agent's own text beside it is that text's
            // row, never the card's (ADR-100): the card is whole without it.
            let texted = texted_rows(&self.agent, a.card);
            // The agent's own box drawn over rows of the block it typed, as
            // `OpenCode`'s command list: the card stops at its border and
            // shows again when the box goes (ADR-100). Typing only adds rows
            // under a block, never puts text over one that stays in place.
            let now_rows = token_rows(&self.agent, a.card);
            let stays = now_rows.iter().any(|(y, n)| a.seen.get(y) == Some(n));
            let boxed: Vec<(u16, u16)> = a
                .seen
                .iter()
                .filter(|(y, _)| !now_rows.contains_key(y))
                .filter(|(y, _)| {
                    screen
                        .get(usize::from(**y))
                        .is_some_and(|r| !r.trim().is_empty())
                })
                .map(|(y, n)| (*y, *n))
                .collect();
            let boxed = if stays { boxed } else { Vec::new() };
            a.seen = now_rows;
            a.seen.extend(boxed.iter().copied());
            let boxed = u16::try_from(boxed.len()).unwrap_or(0);
            a.samples.push((now, rows + texted + boxed, top, cut_above));
            // Where the card's first row would be, its rows above the view
            // counted, and the line of the conversation nearest over it.
            let head = bands
                .iter()
                .map(|b| i32::from(b.row) - i32::from(b.first))
                .min()
                .unwrap_or(0);
            // A card whose first row is above the view has no line over it
            // on screen but what the agent pins at the view's top.
            let anchor = (0..usize::from(top))
                .filter(|_| head >= 0)
                .rev()
                .find(|y| line(&text[*y]) && text.iter().filter(|t| **t == text[*y]).count() == 1)
                .map(|y| (text[y].clone(), i32::try_from(y).unwrap_or(0)));
            if let (Some((was_head, Some((was_line, was_y)), was_between)), Some((_, _))) =
                (&a.place, &anchor)
            {
                // The same line, where it is now: the card moves with it, or
                // away from it by lines the agent put between, or towards it
                // by lines it took away.
                let now_y = text.iter().position(|t| t == was_line);
                if let Some(now_y) = now_y {
                    let moved = i32::try_from(now_y).unwrap_or(0) - was_y;
                    let between = lines_between(&text, now_y, top);
                    let gap = head - was_head - moved;
                    let explained =
                        (gap > 0 && between > *was_between) || (gap < 0 && between < *was_between);
                    if gap != 0 && !explained {
                        a.jumps += 1;
                        a.first_jump.get_or_insert_with(|| {
                            format!(
                                "{} ms: from row {was_head} to {head}, its line {was_line:?} moved {moved}",
                                now.as_millis()
                            )
                        });
                    }
                }
            }
            let between = anchor.as_ref().map_or(0, |(_, y)| {
                lines_between(&text, usize::try_from(*y).unwrap_or(0), top)
            });
            a.stands(&self.agent, anchor.as_ref(), (&text, head), now);
            a.place = Some((head, anchor, between));
            a.covers(covered.as_deref(), now);
        }
        self.talk_before = talk(&self.agent).into_iter().collect();
        self.text_before = text;
    }
}

/// Whether a frame's bytes place a kitty picture: a graphics command
/// whose keys hold `a=T` (sent and placed) or `a=p` (placed).
fn places(out: &[u8]) -> bool {
    out.windows(3)
        .enumerate()
        .filter(|(_, w)| *w == b"\x1b_G")
        .any(|(i, _)| {
            let keys = &out[i + 3..];
            let end = keys
                .iter()
                .position(|b| *b == b';' || *b == 0x1b)
                .unwrap_or(keys.len());
            keys[..end]
                .split(|b| *b == b',')
                .any(|k| k == b"a=T" || k == b"a=p")
        })
}

/// Moves the row each of `arrivals` first stood under with the frame's
/// lines, from `before` to `now`: with that line itself where it stands
/// once on both, else with the most of them. Lines that stay put, the box's
/// and `OpenCode`'s queued-prompt dock, can outnumber the few of the
/// conversation left over cards made ahead.
fn follow(arrivals: &mut [Arrival], before: &[String], now: &[String]) {
    let moved = shift(before, now);
    let once = |v: &[String], l: &str| {
        let mut at = v
            .iter()
            .enumerate()
            .filter(|(_, t)| *t == l)
            .map(|(y, _)| y);
        at.next()
            .filter(|_| at.next().is_none())
            .and_then(|y| i32::try_from(y).ok())
    };
    for a in arrivals {
        let own = a.stood.as_ref().and_then(|(l, _)| {
            let was = once(before, l)?;
            Some(was - once(now, l)?)
        });
        match own.or(moved) {
            Some(moved) => {
                if let Some((_, row)) = &mut a.stood {
                    *row -= moved;
                }
            }
            // The frame before and this one share too few lines to tell
            // where the line went, so the next line over the card is taken
            // as its first.
            None => a.stood = None,
        }
    }
}

/// How many rows a frame's lines moved up from `before` to `now`, down when
/// less than nought: the move that puts the most lines of the
/// conversation on the rows they had, the least move of those; none when
/// under two lines are on both, as one line can be the same words written
/// on another turn.
fn shift(before: &[String], now: &[String]) -> Option<i32> {
    let n = i32::try_from(before.len().min(now.len())).unwrap_or(0);
    let at = |v: &[String], y: i32| usize::try_from(y).ok().and_then(|y| v.get(y).cloned());
    let mut best: (usize, i32) = (0, 0);
    for k in 1 - n..n {
        let same = (0..n)
            .filter(|&y| {
                let line_now = at(now, y);
                line_now.as_deref().is_some_and(line) && line_now == at(before, y + k)
            })
            .count();
        if same > best.0 || (same == best.0 && k.abs() < best.1.abs()) {
            best = (same, k);
        }
    }
    (best.0 >= 2).then_some(best.1)
}

/// The agent's rows left of its conversation's edge.
fn conversation(agent: &vt100::Parser) -> Vec<String> {
    let cols = edge(agent.screen().size().1);
    agent.screen().rows(0, cols).collect()
}

/// Records with each card's at its tool's return. A hand-made session
/// records its cards before the agent's first output; the tool returned
/// just before the agent wrote the first row of its block there, so the
/// card's record moves to 1 ms before that output.
fn returned(mut recs: Vec<(u64, Rec<'_>)>) -> Vec<(u64, Rec<'_>)> {
    let first_out = recs.iter().position(|(_, r)| matches!(r, Rec::Out(_)));
    let Some(first_out) = first_out else {
        return recs;
    };
    let early: Vec<usize> = (0..first_out)
        .filter(|i| matches!(recs[*i].1, Rec::Card { .. }))
        .collect();
    for i in early.into_iter().rev() {
        let card = recs.remove(i);
        let Rec::Card { id, .. } = card.1 else {
            unreachable!()
        };
        let ours = |b: &[u8]| {
            b.windows(12).any(|w| {
                w.starts_with(b"[tile:")
                    && std::str::from_utf8(&w[6..]).is_ok_and(|hex| {
                        tiles_term::compose::types::logged_ids(hex).any(|c| c == id)
                    })
            })
        };
        let block = recs
            .iter()
            .position(|(_, r)| matches!(r, Rec::Out(b) if ours(b)));
        let at = block.unwrap_or(i);
        let us = recs
            .get(at)
            .map_or(card.0, |(us, _)| us.saturating_sub(1000));
        recs.insert(at, (us, card.1));
    }
    recs
}

/// `bytes` through the pipe, every record after each card's own put off by
/// `slow`: the model's wait before it types the block.
fn replay(bytes: &[u8], when: When, slow: Duration, panel: Option<(u16, u16)>) -> Vec<Arrival> {
    let reading = std::env::var("TILES_ARRIVE_READING").as_deref() == Ok("1");
    replay_on(bytes, when, slow, panel, (Sink::PlaceholderKitty, reading))
}

/// [`replay`], drawn by `sink`, its cards placed in reading order or not
/// (`Scene::reading_order`).
fn replay_on(
    bytes: &[u8],
    when: When,
    slow: Duration,
    panel: Option<(u16, u16)>,
    (sink, reading): (Sink, bool),
) -> Vec<Arrival> {
    PANEL.set(panel);
    let mut late = Duration::ZERO;
    let mut recs: Vec<(Duration, Rec<'_>)> = Vec::new();
    for (us, r) in returned(log::read(bytes).collect()) {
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
        .unwrap_or_default();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let made = sink::make(sink, 10, &facts);
    let (entrance, steps) = sink::entrance(made.as_ref(), Some((10, 50)));
    let mut pipe = Pipe::new(size, facts, made, panel);
    pipe.scene.entrance(entrance, steps);
    pipe.scene.early(when);
    pipe.scene
        .ahead_cards(std::env::var("TILES_ARRIVE_AHEAD").as_deref() != Ok("0"));
    pipe.scene.reading_order(reading);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        arrivals: Vec::new(),
        talk_before: HashSet::new(),
        text_before: Vec::new(),
        now: Duration::ZERO,
    };
    // `tiles run` looks at the cache every [`POLL`] (`Pipe::look`): a card
    // is found then, though the agent writes nothing. Its first look after
    // the card's record is at most a `POLL` on; this looks then.
    let mut polls: Vec<Duration> = recs
        .iter()
        .filter(|(_, r)| matches!(r, Rec::Card { .. }))
        .map(|(at, _)| *at + POLL)
        .collect();
    for (at, rec) in &recs {
        while let Some(p) = polls.first().copied().filter(|p| p <= at) {
            polls.remove(0);
            lab.run(p);
            lab.now = lab.now.max(p);
            lab.pipe.look(&mut lab.cards);
            lab.run(p + Duration::from_millis(1));
        }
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
                lab.arrivals.push(Arrival::new(id, rows, *at));
            }
            Rec::Out(b) => {
                lab.agent.process(b);
                let _ = lab.pipe.feed(b, *at);
            }
            // The agent asked for the mouse: the person's wheel is its own.
            // `OpenCode`'s scroll keys are its wheel too, as `tiles run`
            // tells them (the one harness with a panel).
            Rec::In(b) if wheel(b) || (panel.is_some() && OPENCODE_SCROLL_KEYS.contains(&b)) => {
                lab.pipe.wheel(*at);
            }
            // A key or a click goes to the agent, and the scene is told,
            // as `tiles run` tells it of what it passes on.
            Rec::In(b) if b.first().is_some_and(|c| *c != 0x1b) || b.starts_with(b"\x1b[<0;") => {
                lab.pipe.touched(*at);
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(2);
    lab.run(end);
    for a in &mut lab.arrivals {
        a.judge();
    }
    lab.arrivals
}

/// Two of `OpenCode`'s scroll keys, as the scripted sessions press them;
/// `tiles run` tells every one of them (its input tests list them all).
const OPENCODE_SCROLL_KEYS: [&[u8]; 2] = [b"\x1b\x02", b"\x1b\x07"];

/// Whether `input` holds a wheel report, up or down.
fn wheel(input: &[u8]) -> bool {
    input
        .windows(6)
        .any(|w| w == b"\x1b[<64;" || w == b"\x1b[<65;")
}

/// A record of a scripted session.
enum Made {
    Out(Vec<u8>),
    In(&'static [u8]),
    Card(CardId, u16),
    Resize(u16, u16),
}

/// A scripted `OpenCode` session in a window of [`TALL`] rows and [`WIDE`]
/// columns, drawn as `OpenCode` draws its screen: the conversation's last
/// lines over its input box, the whole screen in one synchronized update at
/// each change; under the message it writes its line with its mark and
/// agent, timed once the turn ends, and "esc interrupt" under the box while
/// it works. The wheel moves its view three lines a notch; while the view
/// is up, what the agent writes comes under it and the view stays, as
/// `OpenCode`'s does. `OpenCode` 1 shows no mark of it; `OpenCode` 2
/// (`mark`) writes "Jump to latest ↓" at the right of the row over its box
/// a moment after the view leaves the end, and blanks it when it is back.
struct Script {
    recs: Vec<(u64, Made)>,
    /// Milliseconds since the start.
    at: u64,
    lines: Vec<String>,
    working: bool,
    turns: u64,
    /// The view's first line while it is up; `None` at the end.
    top: Option<usize>,
    /// Drawn as Claude Code draws its full screen instead: its spinner and
    /// tip over its box while it works, the box under the conversation.
    claude: bool,
    /// `OpenCode` 2's mark of a view that is up, whether it is drawn;
    /// `None` for `OpenCode` 1, which draws none.
    mark: Option<bool>,
    /// `OpenCode`'s list item open over its mark's row, if any.
    list: Option<String>,
    /// Whether prompts are queued and `OpenCode`'s dock stands over its box.
    queued: bool,
    /// The person's text in the box, a line a row.
    typed: Vec<String>,
    /// The command `OpenCode` asks the person to allow, while it asks: its
    /// ask stands on the rows of its input box until it is answered.
    asking: Option<&'static str>,
    /// The window's rows and columns.
    tall: usize,
    wide: usize,
    /// When the view was last back at the conversation's end, in ms.
    back: Option<u64>,
}

const TALL: usize = 40;
const WIDE: usize = 80;

thread_local! {
    /// Whether the `OpenCode` scripts made on this thread have a prompt
    /// queued on every screen ([`queued`]).
    static QUEUED: Cell<bool> = const { Cell::new(false) };
}

/// What `make` gives with a prompt queued on every screen of the `OpenCode`
/// scripts it makes: `OpenCode`'s queued-prompt dock stands between the
/// conversation and the box all along.
fn queued<T>(make: impl FnOnce() -> T) -> T {
    QUEUED.with(|q| q.set(true));
    let out = make();
    QUEUED.with(|q| q.set(false));
    out
}

/// A scripted session: its harness, its name and what makes its log.
type Scripted = (Harness, &'static str, fn() -> Vec<u8>);

impl Script {
    /// A long chat: six exchanges before, the last turn ended.
    fn new() -> Self {
        Self::of(false)
    }

    /// The same chat in Claude Code.
    fn claude() -> Self {
        Self::of(true)
    }

    /// The same chat in `OpenCode` 2, which marks a view that is up.
    fn marked() -> Self {
        let mut s = Self::of(false);
        s.mark = Some(false);
        s
    }

    fn of(claude: bool) -> Self {
        let mut s = Self {
            recs: Vec::new(),
            at: 100,
            lines: Vec::new(),
            working: false,
            turns: 0,
            top: None,
            claude,
            mark: None,
            list: None,
            queued: !claude && QUEUED.with(Cell::get),
            typed: Vec::new(),
            asking: None,
            tall: TALL,
            wide: WIDE,
            back: None,
        };
        for n in 1..=6 {
            s.lines.push(s.asked(&format!("earlier question {n}")));
            s.lines.push(String::new());
            for k in 1..=4 {
                let said = s.said(&format!("Earlier answer {n}, its line {k} of four."));
                s.lines.push(said);
            }
            s.ended();
        }
        s.draw();
        s
    }

    /// The person's `question` as the agent shows it.
    fn asked(&self, question: &str) -> String {
        if self.claude {
            format!("> {question}")
        } else {
            format!("     > {question}")
        }
    }

    /// The model's `line` as the agent shows it.
    fn said(&self, line: &str) -> String {
        if self.claude {
            format!("● {line}")
        } else {
            format!("     {line}")
        }
    }

    /// A row of a block as the agent shows it.
    fn typed(&self, row: &str) -> String {
        let indent = if self.claude { "  " } else { "     " };
        format!("{indent}{}", row.trim_end())
    }

    fn wait(&mut self, ms: u64) {
        self.at += ms;
    }

    /// The conversation's lines, the agent's line under the message it
    /// writes among them while it works.
    fn all(&self) -> Vec<String> {
        let mut all = self.lines.clone();
        if self.working {
            all.extend([String::new(), "     ▣  Build · scripted".into()]);
        }
        all
    }

    /// Rows the conversation takes over the box.
    fn area(&self) -> usize {
        self.tall - 7 - self.typed.len().saturating_sub(1) - if self.queued { 4 } else { 0 }
    }

    /// The view's first line.
    fn start(&self) -> usize {
        self.top
            .unwrap_or_else(|| self.all().len().saturating_sub(self.area()))
    }

    /// Moves the view to start at `start`: at the end once it shows the
    /// last line.
    fn view_from(&mut self, start: usize) {
        if start + self.area() >= self.all().len() {
            if self.top.is_some() {
                self.back = Some(self.at);
            }
            self.top = None;
        } else {
            self.top = Some(start);
        }
    }

    fn draw(&mut self) {
        if self.claude {
            self.draw_claude();
            return;
        }
        // `OpenCode` 2 draws its mark a moment after the view moved.
        let up = self.top.is_some();
        if self.mark == Some(false) && up {
            self.screen();
            self.at += 20;
        }
        self.mark = self.mark.map(|_| up);
        self.screen();
    }

    /// `OpenCode`'s screen as it stands, its mark as last drawn.
    fn screen(&mut self) {
        let (tall, wide) = (self.tall, self.wide);
        let all = self.all();
        let start = self.start();
        let end = (start + self.area()).min(all.len());
        let mut rows = all[start..end].to_vec();
        rows.resize(self.area(), String::new());
        rows.push(if let Some(item) = &self.list {
            format!("  ┃ {item:<w$}┃", w = wide - 7)
        } else if self.mark == Some(true) {
            format!("{:>w$}", "Jump to latest ↓", w = wide - 2)
        } else {
            String::new()
        });
        if self.queued {
            rows.extend(["  ┃", "  ┃  1 queued · and one of costs", "  ┃", ""].map(String::from));
        }
        if let Some(command) = self.asking {
            rows.extend(ask(command));
            rows.truncate(tall - 1);
            rows.push(String::new());
            self.frame(&rows, tall);
            return;
        }
        rows.push("  ┃".into());
        if self.typed.is_empty() {
            rows.push("  ┃".into());
        }
        rows.extend(self.typed.iter().map(|t| format!("  ┃  {t}")));
        rows.push("  ┃  Build · scripted loop".into());
        rows.push(format!("  ╹{}", "▀".repeat(wide - 5)));
        rows.push(if self.working { "   esc interrupt" } else { "" }.into());
        rows.push(String::new());
        self.frame(&rows, tall);
    }

    /// `rows` drawn as the screen in one synchronized update, the cursor in
    /// the box's rows of a screen `tall` rows high.
    fn frame(&mut self, rows: &[String], tall: usize) {
        let mut out = String::new();
        if self.recs.is_empty() {
            out.push_str("\x1b[?1049h");
        }
        out.push_str("\x1b[?2026h");
        for (y, row) in rows.iter().enumerate() {
            let _ = write!(out, "\x1b[{};1H\x1b[K{row}", y + 1);
        }
        let _ = write!(out, "\x1b[{};6H\x1b[?2026l", tall - 3);
        self.recs.push((self.at, Made::Out(out.into_bytes())));
    }

    /// Claude Code's full screen: the conversation's last lines, its
    /// spinner and tip (written with a no-break space, as Claude Code
    /// writes it) while it works, then its box between two rules and its
    /// hint, the cursor in the box.
    fn draw_claude(&mut self) {
        let mut all = self.lines.clone();
        if self.working {
            all.extend([
                String::new(),
                "✽ Burrowing… (3s · esc to interrupt)".into(),
                "  ⎿ \u{a0}Tip: Use /feedback to share what you think".into(),
            ]);
        }
        let end = all.len();
        let mut rows = all[end.saturating_sub(TALL - 5)..end].to_vec();
        rows.resize(TALL - 5, String::new());
        let rule = "─".repeat(WIDE);
        rows.extend([
            String::new(),
            rule.clone(),
            "❯ ".into(),
            rule,
            "  ? for shortcuts".into(),
        ]);
        let mut out = String::new();
        if self.recs.is_empty() {
            out.push_str("\x1b[?1049h");
        }
        out.push_str("\x1b[?2026h");
        for (y, row) in rows.iter().enumerate() {
            let _ = write!(out, "\x1b[{};1H\x1b[K{row}", y + 1);
        }
        let _ = write!(out, "\x1b[{};3H\x1b[?2026l", TALL - 2);
        self.recs.push((self.at, Made::Out(out.into_bytes())));
    }

    /// The model writes `line`.
    fn say(&mut self, line: &str) {
        self.wait(40);
        self.lines.push(String::new());
        let said = self.said(line);
        self.lines.push(said);
        self.draw();
    }

    /// The person asks `question`: the agent's turn begins.
    fn ask(&mut self, question: &str) {
        self.wait(300);
        self.top = None;
        self.typed.clear();
        self.lines.push(String::new());
        let asked = self.asked(question);
        self.lines.push(asked);
        self.working = true;
        self.draw();
    }

    /// The chart tool returned card `id` of `rows` rows.
    fn card(&mut self, id: CardId, rows: u16) {
        self.recs.push((self.at, Made::Card(id, rows)));
    }

    /// The model types card `id`'s block of `rows` rows, a row every 40 ms
    /// after a blank row.
    fn block(&mut self, id: CardId, rows: u16) {
        self.part(id, rows, usize::from(rows));
    }

    /// The model types the first `n` rows of card `id`'s block of `rows`,
    /// and no more. Claude Code writes the fence's word, `tiles`, on the
    /// row over the block's first, as recorded.
    fn part(&mut self, id: CardId, rows: u16, n: usize) {
        self.wait(40);
        self.lines.push(String::new());
        if self.claude {
            self.lines.push("  tiles".into());
        }
        self.draw();
        for row in block::lines(&format!("{id:06x}"), rows, "", 60)
            .into_iter()
            .take(n)
        {
            self.wait(40);
            let typed = self.typed(&row);
            self.lines.push(typed);
            self.draw();
        }
    }

    /// The model asks to run a shell command: `OpenCode` writes its tool
    /// in a bordered block and asks the person to allow it on the rows of
    /// its box; the person answers `ms` later and the tool runs.
    fn ask_to_run(&mut self, ms: u64) {
        self.wait(200);
        self.lines.push(String::new());
        self.lines
            .extend(["  ┃", "  ┃  ⠼ echo hello", "  ┃"].map(String::from));
        self.asking = Some("echo hello");
        self.draw();
        self.wait(ms);
        self.asking = None;
        let at = self.lines.len() - 2;
        self.lines[at] = "  ┃  $ echo hello".into();
        self.lines.insert(at + 1, "  ┃  hello".into());
        self.draw();
    }

    /// The person stops the turn: `OpenCode` writes its line, the turn
    /// interrupted.
    fn stop(&mut self) {
        self.wait(200);
        self.working = false;
        self.lines.push(String::new());
        self.lines.push("     ▣  Build · interrupted".into());
        self.draw();
    }

    /// The agent's turn ends: its line under the message timed.
    fn ended(&mut self) {
        self.turns += 1;
        self.working = false;
        if self.claude {
            return;
        }
        self.lines.push(String::new());
        self.lines.push(format!(
            "     ▣  Build · scripted · {}.{}s",
            self.turns + 1,
            self.turns
        ));
    }

    fn end(&mut self) {
        self.wait(40);
        self.ended();
        self.draw();
    }

    /// The person wheels `notches` up, or down when negative; the agent
    /// moves its view 150 ms after each.
    fn wheel(&mut self, notches: i32) {
        for _ in 0..notches.unsigned_abs() {
            let report: &'static [u8] = if notches > 0 {
                b"\x1b[<64;34;17M"
            } else {
                b"\x1b[<65;34;17M"
            };
            self.recs.push((self.at, Made::In(report)));
            self.wait(150);
            let start = self.start();
            if notches > 0 {
                self.top = Some(start.saturating_sub(3));
            } else {
                self.view_from(start + 3);
            }
            self.draw();
            self.wait(180);
        }
    }

    /// The person wheels down until the view is back at the end, and no
    /// notch more.
    fn wheel_to_end(&mut self) {
        while self.top.is_some() {
            self.wheel(-1);
        }
    }

    /// The person types `text` in the box while the view is up: it wraps
    /// to a row a line, and the box grows up into the conversation's rows,
    /// the view's first line where it was.
    fn type_in(&mut self, text: &[&str]) {
        self.wait(200);
        self.recs.push((self.at, Made::In(b"w")));
        self.wait(30);
        self.typed = text.iter().map(|t| (*t).to_owned()).collect();
        self.draw();
    }

    /// The person opens `OpenCode`'s list with `key` (`/` or `@`), which
    /// draws over its mark's row while the typed key stands in the box.
    fn open_list(&mut self, key: &str) {
        self.wait(200);
        self.recs.push((
            self.at,
            Made::In(Box::leak(key.to_owned().into_boxed_str()).as_bytes()),
        ));
        self.wait(30);
        self.typed = vec![key.to_owned()];
        self.list = Some(if key.starts_with('/') {
            "/compact    Compact session".to_owned()
        } else {
            "notes.md".to_owned()
        });
        self.draw();
    }

    /// The person closes `OpenCode`'s list with Escape.
    fn close_list(&mut self) {
        self.wait(200);
        self.recs.push((self.at, Made::In(b"\x1b")));
        self.wait(30);
        self.typed.clear();
        self.list = None;
        self.draw();
    }

    /// The window is resized to `rows` and `cols`: the agent draws its
    /// screen for the new size 110 ms after, the view's first line where it
    /// was.
    fn resize(&mut self, rows: usize, cols: usize) {
        self.wait(200);
        let (r, c) = (
            u16::try_from(rows).unwrap_or(0),
            u16::try_from(cols).unwrap_or(0),
        );
        self.recs.push((self.at, Made::Resize(r, c)));
        (self.tall, self.wide) = (rows, cols);
        self.wait(110);
        self.draw();
    }

    /// The person clicks `OpenCode` 2's mark: it takes the mark off at once
    /// and moves the view to the end 50 ms after.
    fn click_mark(&mut self) {
        self.wait(200);
        self.recs
            .push((self.at, Made::In(b"\x1b[<0;70;34M\x1b[<0;70;34m")));
        self.wait(5);
        self.mark = Some(false);
        self.screen();
        self.wait(50);
        self.view_from(usize::MAX / 2);
        self.draw();
    }

    /// The person presses one of `OpenCode`'s scroll keys, `key`, that
    /// moves its view a page up (`up`) or back to the end; the agent moves
    /// its view 150 ms after.
    fn key(&mut self, key: &'static [u8], up: bool) {
        self.recs.push((self.at, Made::In(key)));
        self.wait(150);
        if up {
            self.top = Some(self.start().saturating_sub(16));
        } else {
            self.view_from(usize::MAX / 2);
        }
        self.draw();
        self.wait(180);
    }

    fn log(mut self) -> Vec<u8> {
        self.wait(2000);
        let mut bytes = Vec::new();
        let mut w = log::Writer::new(&mut bytes).expect("a log");
        let size = Rec::Resize {
            rows: u16::try_from(TALL).unwrap_or(0),
            cols: u16::try_from(WIDE).unwrap_or(0),
        };
        w.write(0, &size).expect("written");
        for (ms, rec) in &self.recs {
            let rec = match rec {
                Made::Out(b) => Rec::Out(b),
                Made::In(b) => Rec::In(b),
                Made::Card(id, rows) => Rec::Card {
                    id: *id,
                    cols: 56,
                    rows: *rows,
                },
                Made::Resize(rows, cols) => Rec::Resize {
                    rows: *rows,
                    cols: *cols,
                },
            };
            w.write(ms * 1000, &rec).expect("written");
        }
        w.write(self.at * 1000, &Rec::In(b"")).expect("written");
        bytes
    }
}

/// Two chart tools return in one turn, the one with the higher id first;
/// the model then types both blocks.
fn two_in_one_turn() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart 3 and 4");
    s.say("Fetching both.");
    s.card(0x00ee_0003, 12);
    s.wait(30);
    s.card(0x0000_0d04, 10);
    s.wait(400);
    s.say("Here are both charts.");
    s.block(0x00ee_0003, 12);
    s.say("And the second:");
    s.block(0x0000_0d04, 10);
    s.say("Both are above.");
    s.end();
    s.log()
}

/// `OpenCode`'s ask to allow `command`, as recorded (2.6.6): its side down
/// to the screen's last rows, no foot under it, over the box's rows.
fn ask(command: &str) -> [String; 6] {
    [
        "  ┃".into(),
        "  ┃  △ Permission required".into(),
        format!("  ┃  $ {command}"),
        "  ┃".into(),
        "  ┃   Allow once   Always allow   Reject".into(),
        "  ┃".into(),
    ]
}

/// After the chart tool returned, the model asks three times to run a shell
/// command, and `OpenCode`'s ask takes its box's rows until the person
/// answers, 2.1, 0.7 and 0.6 s later, as the person whose card and room
/// went away and came back three times saw it.
fn asked_to_run_after_the_card() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it and look at the data");
    s.say("Let me chart it.");
    s.card(0x00a5_0001, 12);
    s.wait(400);
    for ms in [2100, 700, 600] {
        s.ask_to_run(ms);
        s.wait(300);
    }
    s.say("Here is the chart.");
    s.block(0x00a5_0001, 12);
    s.say("Signups rose.");
    s.end();
    s.log()
}

/// The session whose model asks to run a tool after its card is made.
const ASKED_TO_RUN: &str = "scripted/asked-to-run-after-the-card";

/// A turn ends with no block, its card made; the next turn charts again.
fn turn_without_block() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it");
    s.say("Let me chart it.");
    s.card(0x00b1_0001, 12);
    s.wait(300);
    s.say("I could not finish the chart.");
    s.end();
    s.wait(3000);
    s.ask("chart the other one");
    s.say("Here it is.");
    s.card(0x00b1_0002, 10);
    s.wait(300);
    s.say("The chart:");
    s.block(0x00b1_0002, 10);
    s.say("Done.");
    s.end();
    s.log()
}

/// The person wheels the view up and back down between the tool's return
/// and the block.
fn wheeled_before_block() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00c1_0001, 12);
    s.wait(300);
    s.wheel(3);
    s.wait(500);
    s.wheel(-3);
    s.wait(300);
    s.say("The chart:");
    s.block(0x00c1_0001, 12);
    s.say("Done.");
    s.end();
    s.log()
}

/// The person wheels the view up while the model fetches the data, the
/// tool returns, and the person wheels back down.
fn wheeled_up_before_return() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it");
    s.say("Let me fetch the data.");
    s.wait(300);
    s.wheel(1);
    s.wait(200);
    s.card(0x00c2_0001, 12);
    s.wait(100);
    s.wheel(-1);
    s.wait(300);
    s.say("Here it is.");
    s.block(0x00c2_0001, 12);
    s.say("Done.");
    s.end();
    s.log()
}

/// A block stopped by the person after 5 of its 12 rows, then a long talk
/// that takes the stopped block off the view's top.
fn stopped_then_long_talk() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00e5_0001, 12);
    s.wait(300);
    s.say("The chart:");
    s.part(0x00e5_0001, 12, 5);
    s.stop();
    s.wait(3000);
    for q in 1..=4 {
        s.ask(&format!("later question {q}"));
        for k in 1..=8 {
            s.say(&format!("Later answer {q}, its line {k} of eight."));
        }
        s.end();
        s.wait(1500);
    }
    s.log()
}

/// Claude Code works with its spinner and tip over its box between the
/// tool's return and the block.
fn claude_with_a_tip() -> Vec<u8> {
    let mut s = Script::claude();
    s.ask("chart it");
    s.say("Let me fetch the data.");
    s.card(0x00d4_0001, 12);
    s.wait(400);
    s.say("Here is the chart.");
    s.block(0x00d4_0001, 12);
    s.say("Done.");
    s.end();
    s.log()
}

/// The person reads above with `OpenCode`'s Ctrl+Alt+B and comes back
/// with Ctrl+Alt+G between the tool's return and the block.
fn scroll_keys_before_block() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00c3_0001, 12);
    s.wait(300);
    s.key(b"\x1b\x02", true);
    s.wait(600);
    s.key(b"\x1b\x07", false);
    s.wait(300);
    s.say("The chart:");
    s.block(0x00c3_0001, 12);
    s.say("Done.");
    s.end();
    s.log()
}

/// `OpenCode` 2: the tool returns, the person wheels up, the model writes
/// more than a screen under the view and then thinks for 3 s, and the
/// person wheels back down to the end in that time, no notch more, or two
/// notches past the end (`overshoot`), as a wheel or a trackpad's inertia
/// runs on. With the time the view was back at the end, in ms.
fn long_output_while_up(overshoot: bool) -> (Vec<u8>, u64) {
    let mut s = Script::marked();
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00f1_0001, 12);
    s.wait(300);
    s.wheel(2);
    for k in 1..=25 {
        s.say(&format!("Before the chart, line {k} of it."));
    }
    s.wait(500);
    s.wheel_to_end();
    let back = s.back.expect("back at the end");
    if overshoot {
        s.wheel(-2);
    }
    s.wait(3000);
    s.say("The chart:");
    s.block(0x00f1_0001, 12);
    s.say("Done.");
    s.end();
    (s.log(), back)
}

/// `OpenCode` 2 (`marks`) or 1: the tool returns, the person wheels up and
/// types words that wrap the box onto three rows, or the window is made
/// shorter (`resize`), while the model thinks; they wheel back down before
/// it types the block.
fn changed_while_up(marks: bool, resize: bool) -> Vec<u8> {
    let mut s = if marks {
        Script::marked()
    } else {
        Script::new()
    };
    let id = 0x00f2_0001 + u32::from(marks) * 2 + u32::from(resize);
    s.ask("chart it");
    s.say("Here it is.");
    s.card(id, 12);
    s.wait(300);
    s.wheel(2);
    s.wait(700);
    if resize {
        s.resize(TALL - 4, WIDE);
    } else {
        s.type_in(&[
            "words typed while the view is up, long enough",
            "to wrap the box onto a second row and a third",
            "row of it",
        ]);
    }
    s.wait(2000);
    s.wheel_to_end();
    s.wait(500);
    s.say("The chart:");
    s.block(id, 12);
    s.say("Done.");
    s.end();
    s.log()
}

/// `OpenCode` 2: the person wheels up after the tool returns, and comes
/// back with a click on its mark, which goes at once while the view moves
/// 50 ms after; the model thinks for 3 s more. With the time the view was
/// back at the end, in ms.
fn clicked_back() -> (Vec<u8>, u64) {
    let mut s = Script::marked();
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00f4_0001, 12);
    s.wait(300);
    s.wheel(3);
    s.wait(1500);
    s.click_mark();
    let back = s.back.expect("back at the end");
    s.wait(3000);
    s.say("The chart:");
    s.block(0x00f4_0001, 12);
    s.say("Done.");
    s.end();
    (s.log(), back)
}

/// A turn as `OpenCode`'s models write it: the chart tool returns, the
/// model takes its time to its first token, then streams its words over
/// the block a line at a time, then the block, then words under it. The
/// words over the block come only after the tool returned, so where the
/// block will stand is not known before them.
fn text_lands_above() -> Vec<u8> {
    let mut s = Script::new();
    s.ask("chart weekly signups, with a few words before and after");
    s.card(0x00a1_d7e8, 12);
    s.wait(2500);
    s.lines.push(String::new());
    for line in [
        "I'll chart weekly signups over eight weeks, paid against organic,",
        "so the pace of each and the gap between them read at a glance.",
        "The paid line starts lower and climbs faster.",
    ] {
        s.wait(150);
        let said = s.said(line);
        s.lines.push(said);
        s.draw();
    }
    s.wait(100);
    s.block(0x00a1_d7e8, 12);
    s.say("Paid signups climbed steadily through the period.");
    s.say("Organic grew more slowly, so paid overtook it by week six.");
    s.end();
    s.log()
}

/// A recorded session under `fixtures/compose/`.
fn fixture(path: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{path}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// Every session measured: its harness, its name and its log.
#[allow(clippy::too_many_lines)] // One entry per session.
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
    let scripted: [Scripted; 15] = [
        (
            Harness::OpenCode,
            "scripted/two-in-one-turn",
            two_in_one_turn,
        ),
        (
            Harness::OpenCode,
            "scripted/turn-without-block",
            turn_without_block,
        ),
        (Harness::OpenCode, ASKED_TO_RUN, asked_to_run_after_the_card),
        (
            Harness::OpenCode,
            "scripted/wheeled-before-block",
            wheeled_before_block,
        ),
        (
            Harness::OpenCode,
            WHEELED_UP_BEFORE_RETURN,
            wheeled_up_before_return,
        ),
        (
            Harness::OpenCode,
            "scripted/stopped-then-long-talk",
            stopped_then_long_talk,
        ),
        (
            Harness::Claude,
            "scripted/claude-with-a-tip",
            claude_with_a_tip,
        ),
        (
            Harness::OpenCode,
            "scripted/scroll-keys-before-block",
            scroll_keys_before_block,
        ),
        (Harness::OpenCode, "scripted/long-output-while-up", || {
            long_output_while_up(false).0
        }),
        (Harness::OpenCode, "scripted/wheeled-past-the-end", || {
            long_output_while_up(true).0
        }),
        (Harness::OpenCode, "scripted/typed-while-up", || {
            changed_while_up(true, false)
        }),
        (Harness::OpenCode, "scripted/resized-while-up", || {
            changed_while_up(true, true)
        }),
        (
            Harness::OpenCode,
            "scripted/typed-while-up-opencode-1",
            || changed_while_up(false, false),
        ),
        (
            Harness::OpenCode,
            "scripted/resized-while-up-opencode-1",
            || changed_while_up(false, true),
        ),
        (Harness::OpenCode, "scripted/clicked-back", || {
            clicked_back().0
        }),
    ];
    for (h, name, make) in scripted {
        out.push((h, name.to_string(), make()));
    }
    // Again with a prompt queued on every `OpenCode` screen.
    for (h, name, make) in scripted {
        if h == Harness::OpenCode {
            out.push((h, format!("queued/{name}"), queued(make)));
        }
    }
    if let Ok(only) = std::env::var("TILES_ARRIVE_ONLY") {
        out.retain(|(_, name, _)| name == &only);
    }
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

/// The session whose view is up when its tool returns: its person wheels
/// down within [`WHOLE`] of the tool's return.
const WHEELED_UP_BEFORE_RETURN: &str = "scripted/wheeled-up-before-return";

/// Every card of every session, as recorded and slow.
fn measured() -> Vec<(String, Duration, Arrival)> {
    let mut out = Vec::new();
    for (h, name, bytes) in sessions() {
        for slow in [Duration::ZERO, SLOW] {
            // The model's wait put after the card would put the person's
            // wheel back down off with it.
            if name.ends_with(WHEELED_UP_BEFORE_RETURN) && slow > Duration::ZERO {
                continue;
            }
            if std::env::var("TILES_ARRIVE_SLOW").is_ok_and(|w| w != slow.as_secs().to_string()) {
                continue;
            }
            for a in replay(&bytes, h.when(), slow, h.panel()) {
                out.push((name.clone(), slow, a));
            }
        }
    }
    if std::env::var("TILES_ARRIVE_TABLE").as_deref() == Ok("1") {
        println!(
            "| session | model wait | card rows | record to whole | partial frames | over text | a line twice | off its row after settle | jumps | out of place | away from its block |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|---|");
        for (name, slow, a) in &out {
            println!(
                "| {name} | {} s | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                slow.as_secs(),
                a.rows,
                a.to_whole()
                    .map_or("never".to_string(), |d| format!("{} ms", d.as_millis())),
                a.partial,
                a.over,
                a.twice,
                a.drift,
                a.jumps,
                a.astray,
                a.away,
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
                "{name} (model wait {} s): card {:06x} returned at {} ms, first shown at {:?}, whole after {:?}",
                slow.as_secs(),
                a.card,
                a.made.as_millis(),
                a.first.map(|f| f.as_millis()),
                a.to_whole()
            )
        })
        .collect();
    assert!(
        late.is_empty(),
        "{} cards late:\n{}",
        late.len(),
        late.join("\n")
    );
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
    assert!(
        grew.is_empty(),
        "{} cards in part:\n{}",
        grew.len(),
        grew.join("\n")
    );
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
    assert!(
        over.is_empty(),
        "{} cards over text:\n{}",
        over.len(),
        over.join("\n")
    );
}

#[test]
fn no_line_of_the_conversation_shows_twice() {
    let twice: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.twice > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x}, a line twice on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.twice,
                a.first_twice.unwrap_or_default()
            )
        })
        .collect();
    assert!(
        twice.is_empty(),
        "{} cards:\n{}",
        twice.len(),
        twice.join("\n")
    );
}

#[test]
fn the_conversation_stands_on_the_agents_rows_once_a_block_lands() {
    let drift: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.drift > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x}, off its row on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.drift,
                a.first_drift.unwrap_or_default()
            )
        })
        .collect();
    assert!(
        drift.is_empty(),
        "{} cards:\n{}",
        drift.len(),
        drift.join("\n")
    );
}

#[test]
fn no_card_jumps() {
    let jumps: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.jumps > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x} jumps on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.jumps,
                a.first_jump.unwrap_or_default()
            )
        })
        .collect();
    assert!(
        jumps.is_empty(),
        "{} cards:\n{}",
        jumps.len(),
        jumps.join("\n")
    );
}

#[test]
fn no_card_stands_under_a_line_over_the_one_it_first_stood_under() {
    let astray: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.astray > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} (model wait {} s): card {:06x} out of its place on {} frames, first at {}",
                slow.as_secs(),
                a.card,
                a.astray,
                a.first_astray.unwrap_or_default()
            )
        })
        .collect();
    assert!(
        astray.is_empty(),
        "{} cards:\n{}",
        astray.len(),
        astray.join("\n")
    );
}

/// A card stands with its block: once a row of the block has been on the
/// agent's screen, the card is not shown while none is (a block the person
/// stopped part-way, whose rows went off the top, takes its card with it).
#[test]
fn no_card_stands_away_from_its_block() {
    let away: Vec<String> = measured()
        .into_iter()
        .filter(|(_, _, a)| a.away > 0)
        .map(|(name, slow, a)| {
            format!(
                "{name} ({} s): card {:06x} away on {} frames, first {}",
                slow.as_secs(),
                a.card,
                a.away,
                a.first_away.unwrap_or_default()
            )
        })
        .collect();
    assert!(
        away.is_empty(),
        "{} cards away from their blocks:\n{}",
        away.len(),
        away.join("\n")
    );
}

/// A card whose tool returned while the person read above stands under
/// none of the lines of the earlier talk that the view showed then: only
/// under what the model wrote in its turn, once the view is back at the
/// bottom; nor under `OpenCode`'s queued-prompt dock, with a prompt queued.
#[test]
fn a_card_due_while_the_view_is_up_stands_under_no_old_message() {
    stands_under_no_old_message(
        "wheeled up before the return",
        &wheeled_up_before_return(),
        &["Let me fetch the data.", "Here it is."],
    );
    stands_under_no_old_message(
        "wheeled up before the return, a prompt queued",
        &queued(wheeled_up_before_return),
        &["Let me fetch the data.", "Here it is."],
    );
}

/// While the person reads above, their text wraps in the box, or the window
/// is resized: the view's last line changes with nothing written, and the
/// card is never put under it, on `OpenCode` 2, which marks the view that is
/// up, or 1, which does not. Nor after more than a screen written while up.
/// Nor under `OpenCode`'s queued-prompt dock, with a prompt queued.
#[test]
fn a_box_grown_or_a_resize_while_the_view_is_up_puts_no_card_under_an_old_message() {
    let lines: Vec<String> = (1..=25)
        .map(|k| format!("Before the chart, line {k} of it."))
        .collect();
    let mut long: Vec<&str> = lines.iter().map(String::as_str).collect();
    long.extend(["Here it is.", "The chart:"]);
    for q in [false, true] {
        let make = |f: &dyn Fn() -> Vec<u8>| if q { queued(f) } else { f() };
        let queue = if q { ", a prompt queued" } else { "" };
        for marks in [true, false] {
            for resize in [false, true] {
                let name = format!(
                    "OpenCode {}, resize {resize}{queue}",
                    if marks { 2 } else { 1 }
                );
                let bytes = make(&|| changed_while_up(marks, resize));
                stands_under_no_old_message(&name, &bytes, &["Here it is.", "The chart:"]);
            }
        }
        let bytes = make(&|| long_output_while_up(false).0);
        stands_under_no_old_message(&format!("long output{queue}"), &bytes, &long);
        let bytes = make(&|| long_output_while_up(true).0);
        stands_under_no_old_message(&format!("past the end{queue}"), &bytes, &long);
    }
}

/// Every card of `OpenCode` session `bytes` stands under none but the
/// lines in `said` before its block is typed.
fn stands_under_no_old_message(name: &str, bytes: &[u8], said: &[&str]) {
    let h = Harness::OpenCode;
    let arrivals = replay(bytes, h.when(), Duration::ZERO, h.panel());
    assert_eq!(arrivals.len(), 1, "{name}");
    let said: HashSet<String> = said.iter().map(|l| (*l).to_owned()).collect();
    for a in arrivals {
        assert!(a.first.is_some(), "{name}: card {:06x} never shown", a.card);
        let old: Vec<&String> = a.unders.iter().filter(|l| !said.contains(*l)).collect();
        assert!(old.is_empty(), "{name}: card {:06x} under {old:?}", a.card);
    }
}

/// Back at the conversation's end by `OpenCode` 2's mark, with nothing more
/// written and more than a screen written while the view was up, the card
/// due stands whole within [`WHOLE`] of the frame the view is back, by the
/// wheel or by a click on the mark, not at the model's next line seconds
/// later, and is on every frame from then on, notches past the end or not.
#[test]
fn back_at_the_end_the_card_due_stands_whole_at_once() {
    let h = Harness::OpenCode;
    for (name, (bytes, back)) in [
        ("long output", long_output_while_up(false)),
        ("wheeled past the end", long_output_while_up(true)),
        ("clicked back", clicked_back()),
    ] {
        let back = Duration::from_millis(back);
        let arrivals = replay(&bytes, h.when(), Duration::ZERO, h.panel());
        assert_eq!(arrivals.len(), 1, "{name}");
        let a = &arrivals[0];
        let whole = a
            .samples
            .iter()
            .find(|(at, rows, _, cut)| *at >= back && (*rows >= a.rows || *cut))
            .map(|(at, ..)| *at);
        assert!(
            whole.is_some_and(|at| at <= back + WHOLE),
            "{name}: back at {} ms, card {:06x} whole at {:?}",
            back.as_millis(),
            a.card,
            whole.map(|w| w.as_millis())
        );
        let gone: Vec<u128> = a
            .gone
            .iter()
            .filter(|at| whole.is_some_and(|w| **at > w))
            .map(Duration::as_millis)
            .collect();
        assert!(
            gone.is_empty(),
            "{name}: card {:06x} off at {gone:?} ms",
            a.card
        );
    }
}

/// A list open over a bordered message while the view is up shows no card:
/// `OpenCode`'s list rows carry a right border too, over the box's first
/// row, and the card stays off the view until the list closes and the view
/// is back at the end.
#[test]
fn a_list_open_over_a_bordered_message_while_the_view_is_up_shows_no_card() {
    let h = Harness::OpenCode;
    for key in ["/comp", "@notes"] {
        let mut s = Script::marked();
        s.ask("chart it");
        s.say("Here it is.");
        let n = s.all().len() - 6;
        s.lines[n - 4..n]
            .clone_from_slice(&["", "  ┃", "  ┃  Earlier question", "  ┃"].map(str::to_owned));
        s.draw();
        s.wait(300);
        s.wheel(2);
        s.wait(800);
        s.open_list(key);
        let listed = s.at;
        s.card(0x00f1_0001, 12);
        s.wait(2000);
        let closed = s.at;
        s.close_list();
        s.wheel_to_end();
        s.wait(1000);
        s.say("The chart:");
        s.block(0x00f1_0001, 12);
        s.say("Done.");
        s.end();
        let arrivals = replay(&s.log(), h.when(), Duration::ZERO, h.panel());
        let a = &arrivals[0];
        let wrong: Vec<_> = a
            .samples
            .iter()
            .filter(|(at, ..)| {
                u64::try_from(at.as_millis()).is_ok_and(|ms| (listed..closed).contains(&ms))
            })
            .collect();
        assert!(wrong.is_empty(), "{key}: {wrong:?} {:?}", a.unders);
    }
}

/// Prompts queued, the first frame after a wheel up shows no card while the
/// view is up, before `OpenCode`'s mark is drawn.
#[test]
fn the_first_frame_after_a_wheel_over_queued_prompts_shows_no_card() {
    let h = Harness::OpenCode;
    let mut s = Script::marked();
    s.queued = true;
    s.ask("chart it");
    s.say("Here it is.");
    s.card(0x00f1_0001, 12);
    s.wait(300);
    let moved = s.at + 150;
    s.wheel(2);
    s.wait(1000);
    s.wheel_to_end();
    let back = s.back.unwrap();
    s.wait(3000);
    s.say("The chart:");
    s.block(0x00f1_0001, 12);
    s.say("Done.");
    s.end();
    let arrivals = replay(&s.log(), h.when(), Duration::ZERO, h.panel());
    let a = &arrivals[0];
    let wrong: Vec<_> = a
        .samples
        .iter()
        .filter(|(at, ..)| {
            u64::try_from(at.as_millis()).is_ok_and(|ms| (moved..back).contains(&ms))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:?} {:?}", a.unders);
}

/// The sessions whose cards come while the view is at the conversation's
/// end: each card is a reply's, seen first as it arrives.
const ENTERS: [&str; 5] = [
    "opencode",
    "scripted/two-in-one-turn",
    "scripted/turn-without-block",
    "scripted/stopped-then-long-talk",
    "scripted/claude-with-a-tip",
];

/// The fewest states of a card an entrance shows, the settled one included.
const STATES: usize = 5;

/// How long after its first pixel a card settles: main's entrance of ten
/// frames 50 ms apart (ADR-030), with a frame's slack either side.
const ENTRANCE: std::ops::RangeInclusive<Duration> =
    Duration::from_millis(300)..=Duration::from_millis(500);

/// Every card a reply brings plays its entrance where it is first shown,
/// placed when its tool returns as much as revealed at its block, on every
/// picture sink: from its first pixel, at least [`STATES`] states of the
/// card, settled within [`ENTRANCE`].
#[test]
fn every_card_plays_its_entrance_from_its_first_pixel_on_every_picture_sink() {
    let mut faults = Vec::new();
    let mut judged = 0;
    for which in [
        Sink::PlaceholderKitty,
        Sink::PlaceholderSteps,
        Sink::Precut,
        Sink::Sixel,
    ] {
        for (h, name, bytes) in sessions() {
            if !ENTERS.contains(&name.as_str()) {
                continue;
            }
            for (slow, reading) in [
                (Duration::ZERO, false),
                (SLOW, false),
                (Duration::ZERO, true),
                (SLOW, true),
            ] {
                // In reading order a turn with no block shows no card
                // (ADR-246), so it has no entrance to judge.
                if reading && name == "scripted/turn-without-block" {
                    continue;
                }
                for a in replay_on(&bytes, h.when(), slow, h.panel(), (which, reading)) {
                    judged += 1;
                    let (states, settled) = a.entrance();
                    if states < STATES || settled.is_none_or(|s| !ENTRANCE.contains(&s)) {
                        faults.push(format!(
                            "{which:?} {name} (model wait {} s, reading order {reading}): card {:06x} first shown at {:?} ms, {states} states, settled after {:?}",
                            slow.as_secs(),
                            a.card,
                            a.first.map(|f| f.as_millis()),
                            settled.map(|s| s.as_millis()),
                        ));
                    }
                }
            }
        }
    }
    assert!(judged > 0, "no card judged");
    assert!(
        faults.is_empty(),
        "{} of {judged} cards with no entrance:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// Reading order (F5): a card shows once the words over its block are in
/// place, at its block's first row, whole, and never moves under the line
/// it first stood under; on every picture sink, Rex's pre-cut one included.
#[test]
fn a_card_shows_in_reading_order_and_never_moves_under_its_text() {
    let mut faults = Vec::new();
    for sink in [
        Sink::PlaceholderKitty,
        Sink::PlaceholderSteps,
        Sink::Precut,
        Sink::Sixel,
    ] {
        let h = Harness::OpenCode;
        for a in replay_on(
            &text_lands_above(),
            h.when(),
            Duration::ZERO,
            h.panel(),
            (sink, true),
        ) {
            let card = format!("{sink:?}: card {:06x}", a.card);
            if let Some(early) = &a.early {
                faults.push(format!("{card} shown at {early}"));
            }
            if a.slid > 0 {
                faults.push(format!(
                    "{card} moved under its text on {} frames, first at {}",
                    a.slid,
                    a.first_slid.clone().unwrap_or_default()
                ));
            }
            match (a.typed_at, a.whole) {
                (Some(typed), Some(whole)) if whole <= typed + 2 * POLL => {}
                (typed, whole) => faults.push(format!(
                    "{card}: its block's first row typed at {:?} ms, the card whole at {:?} ms",
                    typed.map(|t| t.as_millis()),
                    whole.map(|w| w.as_millis())
                )),
            }
            // The pre-cut sink (Rex, Warp, WezTerm, VS Code) places each
            // picture itself: none before the words over the block.
            if sink == Sink::Precut {
                match (a.typed_at, a.pictured) {
                    (Some(typed), Some(at)) if at >= typed => {}
                    (typed, at) => faults.push(format!(
                        "{card}: its block's first row typed at {:?} ms, its picture first placed at {:?} ms",
                        typed.map(|t| t.as_millis()),
                        at.map(|p| p.as_millis())
                    )),
                }
            }
            if a.partial > 0 {
                faults.push(format!(
                    "{card} in part on {} frames, first at {}",
                    a.partial,
                    a.first_partial.clone().unwrap_or_default()
                ));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A card made ahead stays on every frame until its block is typed while
/// `OpenCode` asks the person to allow a tool, as it does when the model
/// runs a shell command after its chart: the ask stands on the rows of the
/// box, and the card and its room stay where they stood (F4).
#[test]
fn a_card_stays_while_the_agent_asks_to_run_a_tool() {
    let h = Harness::OpenCode;
    for slow in [Duration::ZERO, SLOW] {
        let arrivals = replay(&asked_to_run_after_the_card(), h.when(), slow, h.panel());
        assert_eq!(arrivals.len(), 1);
        let a = &arrivals[0];
        assert!(a.first.is_some(), "card {:06x} never shown", a.card);
        let left: Vec<u128> = a.left.iter().map(Duration::as_millis).collect();
        assert!(
            left.is_empty(),
            "{ASKED_TO_RUN} (model wait {} s): card {:06x} shown at {:?} ms, off before its block at {left:?} ms",
            slow.as_secs(),
            a.card,
            a.first.map(|f| f.as_millis())
        );
    }
}
