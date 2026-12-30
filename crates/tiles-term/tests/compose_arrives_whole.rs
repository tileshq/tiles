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
//! block.
//!
//! `TILES_ARRIVE_TABLE=1` prints the measures as a table; `TILES_ARRIVE_LOGS`
//! adds recorded sessions from outside the tree, `harness=path` separated by
//! `:`.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::time::Duration;

use tiles_term::block;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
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
    /// The line it first stood under, and the agent's lines then.
    stood: Option<(String, HashSet<String>)>,
    /// Frames, before its block is typed whole, on which it stood under
    /// one of those lines over that one.
    astray: usize,
    first_astray: Option<String>,
    /// The lines it stood under before its block was typed whole.
    unders: HashSet<String>,
}

impl Arrival {
    fn to_whole(&self) -> Option<Duration> {
        Some(self.whole?.saturating_sub(self.made))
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
            astray: 0,
            first_astray: None,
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
    /// `over`, is the one it first stood under or one written since, until
    /// its block is typed whole on the `agent`'s screen.
    fn stands(&mut self, agent: &vt100::Parser, over: Option<&str>, now: Duration) {
        let typed = token_rows(agent, self.card)
            .values()
            .any(|n| *n == self.rows);
        let Some(l) = over.filter(|_| !typed) else {
            return;
        };
        self.unders.insert(l.to_owned());
        match &self.stood {
            None => {
                let lines = talk(agent).into_iter().collect();
                self.stood = Some((l.to_owned(), lines));
            }
            Some((first, lines)) if l != first && lines.contains(l) => {
                self.astray += 1;
                self.first_astray.get_or_insert_with(|| {
                    format!("{} ms: under {l:?}, first under {first:?}", now.as_millis())
                });
            }
            Some(_) => {}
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
            let bands: Vec<_> = f.bands.iter().filter(|b| b.card == a.card).collect();
            let rows: u16 = bands.iter().map(|b| b.rows).sum();
            if rows == 0 {
                continue;
            }
            a.first.get_or_insert(now);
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
            a.stands(&self.agent, anchor.as_ref().map(|(l, _)| l.as_str()), now);
            a.place = Some((head, anchor, between));
            if let Some(line) = &covered {
                a.over += 1;
                a.first_over
                    .get_or_insert_with(|| format!("{} ms: {line:?}", now.as_millis()));
            }
        }
        self.talk_before = talk(&self.agent).into_iter().collect();
    }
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
    let made = sink::make(Sink::PlaceholderKitty, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, panel);
    pipe.scene.entrance(Some((10, 50)), steps);
    pipe.scene.early(when);
    pipe.scene
        .ahead_cards(std::env::var("TILES_ARRIVE_AHEAD").as_deref() != Ok("0"));
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: vt100::Parser::new(size.0, size.1, 0),
        arrivals: Vec::new(),
        talk_before: HashSet::new(),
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
            Rec::In(b) if wheel(b) => lab.pipe.wheel(*at),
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
}

/// A scripted `OpenCode` session in a window of [`TALL`] rows and [`WIDE`]
/// columns, drawn as `OpenCode` draws its screen: the conversation's last
/// lines over its input box, the whole screen in one synchronized update at
/// each change; under the message it writes its line with its mark and
/// agent, timed once the turn ends, and "esc interrupt" under the box while
/// it works. The wheel moves its view three lines a notch, with no mark of
/// it.
struct Script {
    recs: Vec<(u64, Made)>,
    /// Milliseconds since the start.
    at: u64,
    lines: Vec<String>,
    working: bool,
    turns: u64,
    /// Lines the view is up from the conversation's end.
    scroll: usize,
}

const TALL: usize = 40;
const WIDE: usize = 80;

impl Script {
    /// A long chat: six exchanges before, the last turn ended.
    fn new() -> Self {
        let mut s = Self {
            recs: Vec::new(),
            at: 100,
            lines: Vec::new(),
            working: false,
            turns: 0,
            scroll: 0,
        };
        for n in 1..=6 {
            s.lines.push(format!("     > earlier question {n}"));
            s.lines.push(String::new());
            for k in 1..=4 {
                s.lines
                    .push(format!("     Earlier answer {n}, its line {k} of four."));
            }
            s.ended();
        }
        s.draw();
        s
    }

    fn wait(&mut self, ms: u64) {
        self.at += ms;
    }

    fn draw(&mut self) {
        let mut all = self.lines.clone();
        if self.working {
            all.extend([String::new(), "     ▣  Build · scripted".into()]);
        }
        let end = all.len().saturating_sub(self.scroll);
        let mut rows = all[end.saturating_sub(TALL - 7)..end].to_vec();
        rows.resize(TALL - 6, String::new());
        rows.extend(["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from));
        rows.push(format!("  ╹{}", "▀".repeat(WIDE - 5)));
        rows.push(if self.working { "   esc interrupt" } else { "" }.into());
        rows.push(String::new());
        let mut out = String::new();
        if self.recs.is_empty() {
            out.push_str("\x1b[?1049h");
        }
        out.push_str("\x1b[?2026h");
        for (y, row) in rows.iter().enumerate() {
            let _ = write!(out, "\x1b[{};1H\x1b[K{row}", y + 1);
        }
        let _ = write!(out, "\x1b[{};6H\x1b[?2026l", TALL - 3);
        self.recs.push((self.at, Made::Out(out.into_bytes())));
    }

    /// The model writes `line`.
    fn say(&mut self, line: &str) {
        self.wait(40);
        self.lines.push(String::new());
        self.lines.push(format!("     {line}"));
        self.draw();
    }

    /// The person asks `question`: the agent's turn begins.
    fn ask(&mut self, question: &str) {
        self.wait(300);
        self.scroll = 0;
        self.lines.push(String::new());
        self.lines.push(format!("     > {question}"));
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
        self.wait(40);
        self.lines.push(String::new());
        self.draw();
        for row in block::lines(&format!("{id:06x}"), rows, "", 60) {
            self.wait(40);
            self.lines.push(format!("     {}", row.trim_end()));
            self.draw();
        }
    }

    /// The agent's turn ends: its line under the message timed.
    fn ended(&mut self) {
        self.turns += 1;
        self.working = false;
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
            let most = self.lines.len().saturating_sub(TALL - 7);
            self.scroll = if notches > 0 {
                (self.scroll + 3).min(most)
            } else {
                self.scroll.saturating_sub(3)
            };
            self.draw();
            self.wait(180);
        }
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

/// A recorded session under `fixtures/compose/`.
fn fixture(path: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{path}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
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
    .chain([
        (
            Harness::OpenCode,
            "scripted/two-in-one-turn".to_string(),
            two_in_one_turn(),
        ),
        (
            Harness::OpenCode,
            "scripted/turn-without-block".to_string(),
            turn_without_block(),
        ),
        (
            Harness::OpenCode,
            "scripted/wheeled-before-block".to_string(),
            wheeled_before_block(),
        ),
        (
            Harness::OpenCode,
            WHEELED_UP_BEFORE_RETURN.to_string(),
            wheeled_up_before_return(),
        ),
    ])
    .collect();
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
            if name == WHEELED_UP_BEFORE_RETURN && slow > Duration::ZERO {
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
            "| session | model wait | card rows | record to whole | partial frames | over text | a line twice | off its row after settle | jumps | out of place |"
        );
        println!("|---|---|---|---|---|---|---|---|---|---|");
        for (name, slow, a) in &out {
            println!(
                "| {name} | {} s | {} | {} | {} | {} | {} | {} | {} | {} |",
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

/// A card whose tool returned while the person read above stands under
/// none of the lines of the earlier talk that the view showed then: only
/// under what the model wrote in its turn, once the view is back at the
/// bottom.
#[test]
fn a_card_due_while_the_view_is_up_stands_under_no_old_message() {
    let h = Harness::OpenCode;
    let arrivals = replay(
        &wheeled_up_before_return(),
        h.when(),
        Duration::ZERO,
        h.panel(),
    );
    assert_eq!(arrivals.len(), 1);
    let said = HashSet::from([
        "Let me fetch the data.".to_string(),
        "Here it is.".to_string(),
    ]);
    for a in arrivals {
        assert!(a.first.is_some(), "card {:06x} never shown", a.card);
        let old: Vec<&String> = a.unders.iter().filter(|l| !said.contains(*l)).collect();
        assert!(old.is_empty(), "card {:06x} under {old:?}", a.card);
    }
}
