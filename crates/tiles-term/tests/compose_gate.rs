//! The gate for the early card: in each log, where the card stands in the
//! last frame before its block's last row, against where the agent then has
//! it, whether it is ever away, whether in every frame from its first it
//! stood where the agent's screen had the block and moved only with it, and
//! whether from the last row on it went onto the agent's rows of the block
//! and stayed with them. The logs are not in the repository.
#![allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::format_push_string
)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let (cols, rows) = *self.known.get(&image(id))?;
        Some(Card {
            id: image(id),
            cols,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

#[derive(Debug, Default)]
struct Judged {
    total: u16,
    first: Option<Duration>,
    last: Option<Duration>,
    /// When the card's top row changed, and to what; `None` for away.
    shown: Vec<(Duration, Option<i32>)>,
    /// The same of the block's on the agent's own screen.
    agent: Vec<(Duration, i32, u16)>,
    notes: Vec<String>,
    /// The rows from the block's last one to the agent's status line, in the
    /// last whole screens: before its last row and with it.
    under: Vec<usize>,
    /// What the agent's screen shows of it, at each change, when it is never
    /// whole.
    rows: Vec<(Duration, usize, i32)>,
    /// Frames more than [`STALL`] after its last row typed, its block not
    /// whole, that miss a line the agent has over it; and the first of them.
    covered: usize,
    cover: String,
    /// When the window changed size.
    resized: Vec<Duration>,
    /// What the agent's screen showed of it when its own output last
    /// changed that, as in [`rows`](Self::rows): the stall clock runs from
    /// the rows typed, and a resize types none.
    typed: Option<(Duration, usize, i32)>,
    /// The card's top row in every frame from its first, `None` for away.
    frames: Vec<(Duration, Option<i32>)>,
    /// What each screen this reader read said of the block: the agent's
    /// after each of its outputs, and its own at each resize.
    screens: Vec<Screen>,
    /// The block's top on the agent's screen after its last row, to
    /// [`AFTER`] past it, when it changed; `None` where it shows none.
    after: Vec<(Duration, Option<i32>)>,
}

/// What one screen says of a block not yet whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Screen {
    at: Duration,
    /// Its top row on the screen, from its first row shown; `None` where it
    /// shows none of its rows.
    top: Option<i32>,
    /// Where its top will stand once it is whole, as the screen lays it
    /// out: the rows still to come take the free rows over the input box,
    /// then move the conversation up. `None` where no input box stands
    /// under it, as on a screen a resize cut before the agent drew again.
    end: Option<i32>,
    /// The view is held off the foot (the person's wheel): the block runs
    /// on past its last row shown, with nothing of the conversation under
    /// it.
    held: bool,
    /// Its last row shown, by its own row number: how far it came.
    last: Option<i32>,
}

/// The rows `OpenCode` keeps empty over its input box.
const PAD: usize = 1;

/// What the screen `lines` says of block `id` at `at`; `None` where it
/// shows no row of it.
fn read_end(lines: &[String], id: &str, at: Duration) -> Option<Screen> {
    let mut rows = lines.iter().enumerate().flat_map(|(y, l)| {
        let chars: Vec<char> = l.chars().collect();
        block::find(&chars)
            .into_iter()
            .filter(|t| t.id == id)
            .map(move |t| (y, t))
    });
    let (y, first) = rows.next()?;
    let (end_y, end) = rows.last().unwrap_or((y, first.clone()));
    let top = i32::try_from(y).unwrap() + 1 - i32::from(first.row);
    let mut screen = Screen {
        at,
        top: Some(top),
        end: None,
        held: false,
        last: Some(i32::from(end.row)),
    };
    let Some(input) = lines.iter().skip(end_y + 1).position(|l| l.contains('┃')) else {
        return Some(screen);
    };
    let under = &lines[end_y + 1..end_y + 1 + input];
    let text = under.iter().rposition(|l| !l.trim().is_empty());
    let free = input - text.map_or(0, |n| n + 1);
    let to_come = i32::from(end.rows) - i32::from(end.row);
    let free = i32::try_from(free.saturating_sub(PAD)).unwrap();
    screen.end = Some(top - (to_come - free).max(0));
    screen.held = text.is_none() && end.row < end.rows;
    Some(screen)
}

/// How long an abandoned block may keep the conversation from showing.
const STALL: Duration = Duration::from_millis(4500);

/// Whether the card stood where the agent's screen had the block's top in
/// every frame to its last row's, that one's too, in a block a resize came
/// in while it was typed: shown as far as it was typed, which is no plan.
/// Where no resize took away what a plan stands on, a card off its plan is
/// a plan wrong. At a resize the block's place is read from this reader's
/// own screen at the new size ([`look`]), and how many of its rows that
/// screen shows ([`seen`]): where it shows none, as after a resize that cut
/// them off, the card is away, and anywhere else it stands at their top. No
/// frame goes unjudged.
fn along(j: &Judged, last: Duration) -> bool {
    let agent = |t: Duration| j.agent.iter().rev().find(|a| a.0 <= t).map(|a| a.1);
    let shows = |t: Duration| {
        j.rows
            .iter()
            .rev()
            .find(|r| r.0 <= t)
            .is_none_or(|r| r.1 > 0)
    };
    let frames = upto(&j.frames, last);
    resized_in(j, last)
        && frames.iter().any(|f| f.1.is_some())
        && frames.iter().all(|f| match f.1 {
            Some(top) => shows(f.0) && Some(top) == agent(f.0),
            None => !shows(f.0),
        })
}

/// Whether the window changed size while the block was typed, after its
/// first row and up to its last.
fn resized_in(j: &Judged, last: Duration) -> bool {
    let first = j.first.unwrap_or(last);
    j.resized.iter().any(|r| first < *r && *r <= last)
}

/// The frames to the last row's, that one's too: the first at or after it.
fn upto(frames: &[(Duration, Option<i32>)], last: Duration) -> &[(Duration, Option<i32>)] {
    let n = frames
        .iter()
        .position(|f| f.0 >= last)
        .map_or(frames.len(), |n| n + 1);
    &frames[..n]
}

/// Where this reader's own screen has the top of each block not yet whole,
/// at `now`: read at a resize, as the screen then stands, which is what
/// Tiles' own terminal reads then too.
fn look(screen: &vt100::Screen, out: &mut BTreeMap<String, Judged>, now: Duration) {
    let (h, w) = screen.size();
    for (y, row) in screen.rows(0, w).enumerate().take(usize::from(h)) {
        let chars: Vec<char> = row.chars().collect();
        for t in block::find(&chars) {
            let top = i32::try_from(y).unwrap() + 1 - i32::from(t.row);
            if let Some(j) = out.get_mut(&t.id).filter(|j| j.last.is_none()) {
                match j.agent.last_mut() {
                    Some(a) if a.0 == now => a.2 = t.row,
                    _ => j.agent.push((now, top, t.row)),
                }
            }
        }
    }
}

/// What the agent's screen, `lines`, shows of block `id` at `now`: how many
/// rows, and the first, when it changed.
fn seen(j: &mut Judged, id: &str, lines: &[String], now: Duration) {
    let mine: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.contains(&format!("[tile:{id}")))
        .map(|(y, _)| y)
        .collect();
    let top = mine.first().map_or(-99, |y| i32::try_from(*y).unwrap());
    if j.rows
        .last()
        .is_none_or(|r| (r.1, r.2) != (mine.len(), top))
    {
        j.rows.push((now, mine.len(), top));
    }
}

/// What the agent's screen showed of a block not yet whole when the stall
/// clock started, as in [`Judged::rows`]: `None` while it shows none.
fn stall(j: &Judged) -> Option<(Duration, usize, i32)> {
    j.typed.filter(|r| r.1 > 0)
}

/// How long the block may stand still before the card may leave its
/// place for the agent's own rows: a model that stalls.
const GIVE: Duration = Duration::from_secs(1);

/// The place a card may stand at by its plan at screen `n` of `j`: where
/// that screen has the block end; on a screen with no input box under the
/// block (a resize cut it, and the agent has not drawn again), where the
/// screen before it had the block end. A card that goes on to where the
/// agent will draw it is ahead of the agent.
fn plans(j: &Judged, n: usize) -> Vec<i32> {
    j.screens[..=n]
        .iter()
        .rev()
        .find_map(|s| s.end)
        .into_iter()
        .collect()
}

/// The first frame, from the card's first to the last before the block's
/// last row (all of them where it never comes), where the card is not
/// where the block is, or moved other than with it; with what it did.
///
/// In every frame the card stands where the agent's latest screen has the
/// block end (its plan, [`plans`]), or on the agent's own rows of it. It
/// moves only with the block: to the plan's new place where the plan
/// moved, with the rows where they moved. It goes from its plan onto the
/// rows only on a screen the wheel has just moved to and holds, on a cut
/// screen, or where the block stood still for [`GIVE`]; it comes onto
/// the rows from nowhere (its first frame, or after away) for the same, or
/// once a resize came in after its first frame (shown as typed). It goes
/// back to a plan only where the agent's screen moved it since its frame
/// before: on a screen the wheel has just moved to and holds, where the
/// plan moved, or where the block types again straight out of a stall.
fn moved(j: &Judged, last: Option<Duration>) -> Option<String> {
    let first = j.first?;
    // The frame before: the card's top, at its plan, on the rows, the
    // screen it was read on, and whether the block had stalled by then.
    let mut was: Option<(i32, bool, bool, usize, bool)> = None;
    for &(at, card) in &j.frames {
        if last.is_some_and(|l| at >= l) {
            break;
        }
        let ms = at.as_millis();
        let Some(card) = card else {
            was = None;
            continue;
        };
        let Some(n) = j.screens.iter().rposition(|s| s.at <= at) else {
            return Some(format!("{ms} ms: card {card} before the block was read"));
        };
        let s = j.screens[n];
        let plans = plans(j, n);
        let (planned, typed) = (plans.contains(&card), Some(card) == s.top);
        if !planned && !typed {
            return Some(format!(
                "{ms} ms: card {card}, the block's rows at {:?} and to end at {plans:?}",
                s.top
            ));
        }
        // The block stood still since the first of the reads running up
        // to this one that read it as this one does.
        let still = j.screens[..=n]
            .iter()
            .rev()
            .take_while(|r| (r.top, r.end, r.held, r.last) == (s.top, s.end, s.held, s.last))
            .last()
            .map_or(s.at, |r| r.at);
        let stalled = at.saturating_sub(still) >= GIVE;
        let cut = s.end.is_none();
        let ok = match was {
            None => {
                planned
                    || s.held
                    || cut
                    || stalled
                    || j.resized.iter().any(|r| first < *r && *r <= at)
            }
            Some((_, at_plan, on_rows, m, was_stalled)) => {
                // What the agent drew since the frame before reads other
                // than then: the wheel moved the view, or the block.
                let w = j.screens[m];
                let changed = (w.top, w.end, w.held) != (s.top, s.end, s.held);
                // The block came on since the frame before: a row more, or
                // moved.
                let typed_on = changed || w.last != s.last;
                // With the plan, where it stays or moves.
                (at_plan && planned)
                    // With the rows.
                    || (on_rows && typed)
                    // Onto the rows.
                    || (at_plan && typed && (s.held && changed || cut || stalled))
                    // Back to a plan: where the wheel just moved the view,
                    // the plan moved since the frame before, or the block
                    // types again out of a stall.
                    || (on_rows
                        && planned
                        && (s.held && changed
                            || plans.first() != crate::plans(j, m).first()
                            || was_stalled && typed_on))
            }
        };
        if !ok {
            let before = was.map_or_else(|| "nowhere".to_string(), |w| w.0.to_string());
            return Some(format!(
                "{ms} ms: card {before} to {card}, a move the agent did not make (rows {:?}, plan {plans:?})",
                s.top
            ));
        }
        was = Some((card, planned, typed, n, stalled));
    }
    None
}

/// How long after the block's last row its card is judged; the replay
/// keeps its frames that long.
const AFTER: Duration = Duration::from_secs(2);

/// How long after its last row the product may hold the block's screen as
/// it stood, the card with it, while the agent shows that its turn goes on
/// (scene.rs `TURN`): the end of the reply comes in the reveal's frame.
const HELD: Duration = Duration::from_secs(1);

/// How long the card may still stand where the agent had the block, once
/// the agent moved it: a frame late.
const LATE: Duration = Duration::from_millis(100);

/// The first moment, from the block's last row to [`AFTER`] after it,
/// where the card is not on the agent's rows of the block, nor where they
/// stood [`LATE`] before, nor, while the product may still hold the screen
/// ([`HELD`]), where it stood in the last frame before the last row
/// (`top`) or where the agent had the block since: away where the agent
/// shows rows of it, or on another row. Only to the first resize after the
/// last row: the agent's screen is not read at a new size once its block
/// is whole.
fn left(j: &Judged, last: Duration, top: Option<i32>) -> Option<String> {
    let end = j
        .resized
        .iter()
        .find(|r| **r > last)
        .map_or(last + AFTER, |r| (*r).min(last + AFTER));
    // The agent's top at `t`, from the last row's own update on.
    let agent = |t: Duration| {
        j.after
            .iter()
            .rev()
            .find(|a| a.0 <= t)
            .map_or_else(|| j.agent.last().map(|a| a.1), |a| a.1)
    };
    // The card's top at `t`: as its latest frame drew it.
    let card = |t: Duration| j.frames.iter().rev().find(|f| f.0 <= t).and_then(|f| f.1);
    let mut times: Vec<Duration> = j
        .frames
        .iter()
        .map(|f| f.0)
        .chain(j.after.iter().map(|a| a.0 + LATE))
        .chain([last, last + HELD + LATE])
        .filter(|t| last <= *t && *t < end)
        .collect();
    times.sort();
    times.into_iter().find_map(|t| {
        let c = card(t);
        // Held: as the screen stood at the last row or since.
        let kept = t < last + HELD + LATE
            && (c == top || c == agent(last) || j.after.iter().any(|a| a.0 <= t && a.1 == c));
        (!kept && c != agent(t) && c != agent(t.saturating_sub(LATE))).then(|| {
            format!(
                "{} ms, {} ms after the last row: card {c:?}, the agent's rows at {:?}",
                t.as_millis(),
                t.saturating_sub(last).as_millis(),
                agent(t)
            )
        })
    })
}

fn review(path: &Path, when: When, panel: bool) -> BTreeMap<String, Judged> {
    let read = std::fs::read(path).unwrap();
    let bytes = log::from_text(&read).unwrap_or(read);
    replay(&bytes, when, panel)
}

/// Each block of the replay log `bytes`, judged.
fn replay(bytes: &[u8], when: When, panel: bool) -> BTreeMap<String, Judged> {
    let mut out: BTreeMap<String, Judged> = BTreeMap::new();
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let panel = panel.then_some((120, 42));
    let mut pipe = Pipe::new(size, f0, made, panel);
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(when);
    // `tiles run`'s own: each card's place made from its record, its
    // tool's return (ADR-238).
    if std::env::var_os("TILES_GATE_AHEAD").is_some() {
        pipe.scene.early(When::Never);
        pipe.scene.ahead_cards(true);
    }
    let mut deck = Cards::default();
    let mut direct = vt100::Parser::new(size.0, size.1, 0);
    let mut inside = false;
    let mut resized = Vec::new();
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(3), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                // A resize that changes nothing takes nothing away.
                if direct.screen().size() != (*rows, *cols) {
                    resized.push(*now);
                }
                pipe.resize(*rows, *cols, *now);
                direct.screen_mut().set_size(*rows, *cols);
                look(direct.screen(), &mut out, *now);
                let w = direct.screen().size().1;
                let lines: Vec<String> = direct.screen().rows(0, w).collect();
                // A screen cut shorter loses the rows under its new foot at
                // once: how many of each block's the agent shows is read
                // again.
                if !inside {
                    for (id, j) in &mut out {
                        seen(j, id, &lines, *now);
                    }
                }
                for (id, j) in &mut out {
                    if j.first.is_some() && j.last.is_none() {
                        let s = read_end(&lines, id, *now).unwrap_or(Screen {
                            at: *now,
                            top: None,
                            end: None,
                            held: false,
                            last: None,
                        });
                        j.screens.push(s);
                    }
                }
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, *now);
                direct.process(b);
                for at in 0..b.len() {
                    if b[at..].starts_with(b"\x1b[?2026h") {
                        inside = true;
                    } else if b[at..].starts_with(b"\x1b[?2026l") {
                        inside = false;
                    }
                }
                if !inside {
                    let (h, w) = direct.screen().size();
                    let lines: Vec<String> = direct.screen().rows(0, w).collect();
                    for (id, j) in &mut out {
                        seen(j, id, &lines, *now);
                        j.typed = j.rows.last().copied();
                    }
                    for (y, row) in direct.screen().rows(0, w).enumerate().take(usize::from(h)) {
                        let chars: Vec<char> = row.chars().collect();
                        for t in block::find(&chars) {
                            let top = i32::try_from(y).unwrap() + 1 - i32::from(t.row);
                            let j = out.entry(t.id.clone()).or_default();
                            j.total = t.rows;
                            j.first.get_or_insert(*now);
                            if j.last.is_none() {
                                if t.row == t.rows {
                                    j.last = Some(*now);
                                }
                                let tail: Vec<&String> = lines[y + 1..]
                                    .iter()
                                    .take_while(|l| !l.contains('┃'))
                                    .collect();
                                let text = tail.iter().rposition(|l| !l.trim().is_empty());
                                let text = text.map_or(0, |n| n + 1);
                                let status = lines[y..].iter().position(|l| l.contains("▣"));
                                let status = status.or(Some(text));
                                let next = lines.get(y + 1).map_or("", String::as_str);
                                if !next.contains("[tile:") {
                                    j.under.push(status.unwrap_or(0));
                                }
                                match j.agent.last_mut() {
                                    Some(a) if a.0 == *now => a.2 = t.row,
                                    _ => j.agent.push((*now, top, t.row)),
                                }
                            }
                        }
                    }
                    for (id, j) in &mut out {
                        if j.first.is_some()
                            && j.last.is_none_or(|l| l == *now)
                            && let Some(s) = read_end(&lines, id, *now)
                        {
                            j.screens.push(s);
                        }
                        if j.last.is_some_and(|l| l < *now && *now <= l + AFTER) {
                            let top = read_end(&lines, id, *now).and_then(|s| s.top);
                            if j.after.last().map(|a| a.1) != Some(top) {
                                j.after.push((*now, top));
                            }
                        }
                    }
                }
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        let mut turns = 0;
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            turns += 1;
            if turns > 2000 {
                break;
            }
            let notes = pipe.scene.notes();
            let f = pipe.shown().unwrap();
            for (id, j) in &mut out {
                if j.first.is_none() || j.last.is_some_and(|l| due > l + AFTER) {
                    continue;
                }
                j.notes.extend(notes.iter().map(ToString::to_string));
                let typed = stall(j);
                if j.last.is_none()
                    && let Some(r) = typed.filter(|r| due > r.0 + STALL)
                {
                    let (_, w) = direct.screen().size();
                    let shown: Vec<String> = (0..f.rows)
                        .map(|y| {
                            let cells = f.row(y).iter().filter(|c| c.width > 0);
                            cells
                                .map(|c| {
                                    if c.text.is_blank() {
                                        " "
                                    } else {
                                        c.text.as_str()
                                    }
                                })
                                .collect::<String>()
                        })
                        .collect();
                    let over = usize::try_from(r.2).unwrap_or(0);
                    let lost = direct
                        .screen()
                        .rows(0, w)
                        .take(over)
                        .map(|l| l.trim().to_string())
                        .find(|l| l.len() > 8 && !shown.iter().any(|s| s.contains(l.as_str())));
                    if let Some(lost) = lost {
                        j.covered += 1;
                        if j.cover.is_empty() {
                            j.cover = format!("{} ms: {lost:?}", due.as_millis());
                        }
                    }
                }
                let band = f.bands.iter().find(|b| b.card == image(id));
                let top = band.map(|b| i32::from(b.row) - i32::from(b.first));
                if j.shown.last().map(|s| s.1) != Some(top)
                    && (top.is_some() || !j.shown.is_empty())
                {
                    j.shown.push((due, top));
                }
                if top.is_some() || !j.frames.is_empty() {
                    j.frames.push((due, top));
                }
            }
        }
    }
    for j in out.values_mut() {
        j.resized.clone_from(&resized);
    }
    out
}

/// What a block whose card was shown before its last row is counted as.
#[derive(Debug, PartialEq, Eq)]
enum Class {
    Pushed,
    Exact,
    Typed,
    Followed,
    Wrong,
}

/// The gate's verdict on a block whose last row came at `last`.
#[derive(Debug)]
struct Verdict {
    class: Class,
    /// The card's top in the last frame before the last row; `None` for
    /// away.
    top: Option<i32>,
    /// The agent's top at the last row.
    agent: i32,
    /// Away while the agent's screen had rows of it.
    gone: bool,
    /// Rows of the reply that came in the last row's own update.
    grew: i32,
    /// The first frame where the card was not where the block is, or
    /// moved other than with it ([`moved`]).
    moved: Option<String>,
    /// The first moment after the last row where the card was not on the
    /// agent's rows of the block ([`left`]).
    left: Option<String>,
}

/// The verdict on a block, `None` where its card was not shown before its
/// last row. A card away in the last frame before it is a verdict too:
/// away where the agent then shows rows of it, else a plan wrong. Where
/// the last row's own update is the agent's first screen at a new size,
/// the card is judged in that update's frame: exact on the agent's top.
fn verdict(j: &Judged, last: Duration) -> Option<Verdict> {
    let at = j.shown.iter().rev().find(|s| s.0 < last)?;
    let top = at.1;
    let agent = j.agent.last().map_or(-99, |a| a.1);
    // Away while the agent's screen has rows of it.
    let there = |t: Duration| {
        j.rows
            .iter()
            .rev()
            .find(|r| r.0 <= t)
            .is_some_and(|r| r.1 > 0)
    };
    let gone = j
        .shown
        .iter()
        .any(|s| s.1.is_none() && s.0 <= last && there(s.0));
    let n = j.under.len();
    let grew = j
        .under
        .last()
        .zip(j.under.get(n.saturating_sub(2)))
        .map_or(0, |(a, b)| {
            i32::try_from(*a).unwrap() - i32::try_from(*b).unwrap()
        });
    let moved = moved(j, Some(last));
    let left = left(j, last, top);
    // The last row's own update is the agent's first screen since the
    // window last changed size: till then the card rightly kept to the cut
    // screen, so it is judged in the frame at that update.
    let first_at_size = j
        .resized
        .iter()
        .rev()
        .find(|r| **r < last)
        .is_some_and(|r| !j.screens.iter().any(|s| *r < s.at && s.at < last));
    let landed = first_at_size && j.frames.iter().any(|f| f.0 == last && f.1 == Some(agent));
    // The agent's top in its last update before the last row.
    let own = j.agent.iter().rev().find(|a| a.0 < last).map(|a| a.1);
    // The person's wheel moved the view off its foot before the last row,
    // after the card was first shown: the card takes the view as it
    // stands in its first frame, the screen of that same update with it,
    // so a wheel up to that screen scrolled nothing under it. A held screen
    // is moved there where it has the block lower than the screen before,
    // or level with one not held, whose view the typing moves up; a view
    // held before and kept, or going higher, scrolled nothing under it.
    // Both screens show rows of the block, with no resize from the one
    // before to this one: a view cut off, or laid out again at a new size,
    // is no wheel. A frame that types m >= 2 rows over the box and wheels
    // fewer than m rows is not counted as a wheel.
    let shown_at = j.frames.iter().find(|f| f.1.is_some()).map(|f| f.0);
    let wheeled = j.screens.windows(2).any(|w| {
        let (was, s) = (w[0], w[1]);
        let (Some(before), Some(now)) = (was.top, s.top) else {
            return false;
        };
        s.held
            && s.at < last
            && shown_at.is_some_and(|f| f < s.at)
            && !j.resized.iter().any(|r| was.at <= *r && *r <= s.at)
            && (now > before || now == before && !was.held)
    });
    let class = match top {
        _ if moved.is_some() || left.is_some() => Class::Wrong,
        _ if landed && !gone => Class::Exact,
        Some(top) if top != agent && !gone && grew > 0 && top - agent == grew => Class::Pushed,
        Some(top) if top == agent && !gone => Class::Exact,
        Some(_) if !gone && along(j, last) => Class::Typed,
        // The person's wheel brought the last row into a scrolled view:
        // the card stood at the agent's own place till then, and the
        // agent's own update moved it. With no held view the wheel moved
        // after the card's first frame (`wheeled`), nothing scrolled the
        // view: a card a frame behind is wrong.
        Some(top) if !gone && wheeled && own == Some(top) => Class::Followed,
        _ => Class::Wrong,
    };
    Some(Verdict {
        class,
        top,
        agent,
        gone,
        grew,
        moved,
        left,
    })
}

#[test]
#[ignore = "logs are not in the repository: TILES_GATE=<logs, : between>, TILES_GATE_AHEAD for tiles run's own"]
fn the_early_card_at_every_last_row() {
    let always = std::env::var("TILES_GATE_ALWAYS").is_ok();
    let when = if always {
        When::Always
    } else {
        When::ByDefault
    };
    let (mut blocks, mut early, mut exact, mut away, mut pushed, mut never, mut covered) =
        (0, 0, 0, 0, 0, 0, 0);
    let (mut typed, mut moves, mut followed, mut lefts) = (0, 0, 0, 0);
    for path in std::env::var("TILES_GATE").unwrap().split(':') {
        for (id, j) in review(Path::new(path), when, true) {
            blocks += 1;
            if j.covered > 0 {
                covered += 1;
                println!(
                    "COVERED {path} {id}: {} frames, first at {}",
                    j.covered, j.cover
                );
            }
            let Some(last) = j.last else {
                let there = |t: Duration| {
                    j.rows
                        .iter()
                        .rev()
                        .find(|r| r.0 <= t)
                        .is_some_and(|r| r.1 > 0)
                };
                let gone = j
                    .shown
                    .iter()
                    .filter(|s| s.1.is_none() && there(s.0))
                    .count();
                away += usize::from(gone > 0);
                if !j.shown.is_empty() {
                    never += 1;
                }
                if let Some(m) = moved(&j, None) {
                    moves += 1;
                    println!("MOVED {path} {id}, never whole: {m}");
                }
                if !j.shown.is_empty() {
                    println!(
                        "   agent's rows (ms, how many, first on row) {:?}",
                        j.rows
                            .iter()
                            .map(|r| (r.0.as_millis(), r.1, r.2))
                            .collect::<Vec<_>>()
                    );
                    early += 1;
                    println!(
                        "NEVER WHOLE {path} {id} {:?} {gone} away, {:?}",
                        j.shown, j.notes
                    );
                }
                continue;
            };
            let Some(v) = verdict(&j, last) else { continue };
            early += 1;
            let (agent, gone) = (v.agent, v.gone);
            // The card's top in the last frame before the last row.
            let top = v.top.map_or_else(|| "away".to_string(), |t| t.to_string());
            away += usize::from(gone);
            match v.class {
                Class::Pushed => {
                    pushed += 1;
                    println!(
                        "PUSHED {path} {id}: {} rows of the reply in the last row's update",
                        v.grew
                    );
                    continue;
                }
                Class::Exact => {
                    exact += 1;
                    continue;
                }
                Class::Typed => {
                    typed += 1;
                    println!("TYPED {path} {id}: at the agent's own top in every frame");
                    continue;
                }
                Class::Followed => {
                    followed += 1;
                    println!(
                        "FOLLOWED {path} {id}: the agent's own view, {top} > {agent} by its update"
                    );
                    continue;
                }
                Class::Wrong => {}
            }
            if let Some(m) = &v.moved {
                moves += 1;
                println!("MOVED {path} {id}: {m}");
            }
            if let Some(m) = &v.left {
                lefts += 1;
                println!("LEFT {path} {id}, after its last row: {m}");
            }
            println!(
                "{} {path} {id} of {}: card {top}, agent {agent} at the last row, rows to the status line {:?}{}",
                if v.top == Some(agent) {
                    "AWAY "
                } else {
                    "WRONG"
                },
                j.total,
                &j.under[j.under.len().saturating_sub(3)..],
                if gone { ", AWAY" } else { "" }
            );
            let ms = |d: Duration| d.as_millis();
            let near = last.saturating_sub(Duration::from_millis(1500));
            println!(
                "   last row at {}; card {:?}",
                ms(last),
                j.shown.iter().map(|s| (ms(s.0), s.1)).collect::<Vec<_>>()
            );
            let mut tops: Vec<(u128, i32, u16)> = Vec::new();
            for a in j.agent.iter().filter(|a| a.0 >= near) {
                if tops.last().is_none_or(|t| t.1 != a.1) || a.2 == j.total {
                    tops.push((ms(a.0), a.1, a.2));
                }
            }
            println!("   agent (ms, top, row) {tops:?} notes {:?}", j.notes);
        }
    }
    println!(
        "{blocks} blocks, {early} early: {exact} exact, {pushed} pushed by the reply in the last row's own update, {followed} at the agent's own place in a scrolled view, {never} never whole, {typed} shown as typed, {away} away, {covered} keep the conversation covered after a stall, {moves} moved other than with the block, {lefts} left off the agent's rows after the last row"
    );
    if std::env::var("TILES_GATE_HOLDS").is_ok() {
        assert_eq!(
            exact + pushed + followed + never + typed,
            early,
            "a plan was wrong"
        );
        assert_eq!((away, covered, moves, lefts), (0, 0, 0, 0));
    }
}

/// `OpenCode`'s screen of 40 rows, the conversation `lines` over its box.
fn screen(lines: &[String]) -> Vec<u8> {
    let mut all = lines.to_vec();
    all.extend([String::new(), "     ▣  Build · scripted".into()]);
    let from = all.len().saturating_sub(33);
    let mut rows = all[from..].to_vec();
    rows.resize(34, String::new());
    rows.extend(["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from));
    rows.push(format!("  ╹{}", "▀".repeat(75)));
    rows.push("   esc interrupt".into());
    let mut out = "\x1b[?2026h".to_string();
    for (y, row) in rows.iter().enumerate() {
        out += &format!("\x1b[{};1H\x1b[48;2;10;10;10m\x1b[K{row}", y + 1);
    }
    out += "\x1b[36;6H\x1b[?2026l";
    out.into_bytes()
}

/// A model that stops in mid-block, with no key of the person's: what the
/// agent has over the block is back on screen.
#[test]
fn a_block_the_model_gives_up_does_not_cover_the_conversation() {
    for said in [2, 6, 12] {
        let f0 = Facts::default();
        let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
        let mut pipe = Pipe::new((40, 80), f0, made, None);
        pipe.scene.entrance(Some((10, 50)), 8);
        pipe.scene.early(When::ByDefault);
        let mut deck = Cards::default();
        let mut now = Duration::ZERO;
        let mut lines: Vec<String> = (0..said)
            .map(|n| format!("     Line {n} of the talk."))
            .collect();
        pipe.feed(b"\x1b[?1049h", now);
        pipe.feed(&screen(&lines), now);
        pipe.frame(&mut deck, now);
        deck.known.insert(image("c0ffee"), (56, 30));
        deck.fresh.push(image("c0ffee"));
        lines.push(String::new());
        for row in block::lines("c0ffee", 30, "", 60).iter().take(5) {
            now += Duration::from_millis(100);
            lines.push(format!("     {}", row.trim_end()));
            pipe.feed(&screen(&lines), now);
            pipe.frame(&mut deck, now);
        }
        assert!(!pipe.shown().unwrap().bands.is_empty(), "shown early");
        let end = now + Duration::from_secs(8);
        while let Some(due) = pipe.due().map(|d| d.max(now)).filter(|d| *d < end) {
            pipe.frame(&mut deck, due);
            now = due + Duration::from_millis(1);
        }
        let f = pipe.shown().unwrap();
        let text: String = f.cells.iter().map(|c| c.text.as_str()).collect();
        for n in 0..said {
            let line: String = format!("Line{n}ofthetalk.");
            assert!(
                text.replace(' ', "").contains(&line),
                "{said} lines: line {n} is covered"
            );
        }
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A block given up and shown as typed follows the agent's rows: no plan,
/// so no plan is wrong. One shown ahead that stands still while the agent's
/// rows move is not that. The numbers are a recorded block's, 43 rows in a
/// window resized while they came.
#[test]
fn a_card_shown_as_typed_is_not_taken_for_a_plan() {
    let typed = [
        (21358, Some(18)),
        (21368, Some(-4)),
        (21414, Some(-5)),
        (21471, Some(-2)),
        (21676, Some(-4)),
        (21825, Some(-27)),
        (21833, Some(-28)),
        (21850, Some(-9)),
        (21987, Some(-27)),
        (22024, Some(-28)),
    ];
    assert!(along(&judged(&TOPS, &typed, &[21840]), ms(22024)));
    // Right after a resize it stands where this reader's screen then has
    // the block's rows; after the agent's next screen, where that has them.
    let mut agent = TOPS.to_vec();
    agent.insert(7, (21840, -5));
    let mut frames = typed.to_vec();
    frames.insert(7, (21845, Some(-5)));
    assert!(along(&judged(&agent, &frames, &[21840]), ms(22024)));
    frames[7].0 = 21855;
    assert!(!along(&judged(&agent, &frames, &[21840]), ms(22024)));
    // A frame where it stood elsewhere, or was away.
    let mut moved = typed.to_vec();
    moved[4].1 = Some(-3);
    let mut gone = typed.to_vec();
    gone[2].1 = None;
    // Ahead: where it will end, from its first frame.
    let ahead = vec![(21358, Some(-27))];
    for frames in [moved, gone, ahead, Vec::new()] {
        assert!(
            !along(&judged(&TOPS, &frames, &[21840]), ms(22024)),
            "{frames:?}"
        );
    }
}

/// The recorded block's tops on the agent's screen, as in
/// [`a_card_shown_as_typed_is_not_taken_for_a_plan`].
const TOPS: [(u64, i32); 10] = [
    (21258, 18),
    (21368, -4),
    (21414, -5),
    (21471, -2),
    (21672, -4),
    (21825, -27),
    (21833, -28),
    (21850, -9),
    (21987, -27),
    (22024, -28),
];

/// A block judged from its tops on the agent's screen and the card's in
/// each frame, the window resized at `resized`.
fn judged(agent: &[(u64, i32)], frames: &[(u64, Option<i32>)], resized: &[u64]) -> Judged {
    let mut shown: Vec<(Duration, Option<i32>)> = Vec::new();
    for (t, top) in frames {
        if shown.last().map(|s| s.1) != Some(*top) {
            shown.push((ms(*t), *top));
        }
    }
    Judged {
        first: agent.first().map(|a| ms(a.0)),
        agent: agent.iter().map(|(t, top)| (ms(*t), *top, 1)).collect(),
        shown,
        resized: resized.iter().map(|t| ms(*t)).collect(),
        frames: frames.iter().map(|(t, top)| (ms(*t), *top)).collect(),
        // Each top as a screen that lays out no end.
        screens: agent
            .iter()
            .map(|(t, top)| Screen {
                at: ms(*t),
                top: Some(*top),
                end: None,
                held: false,
                last: None,
            })
            .collect(),
        ..Judged::default()
    }
}

/// A card that stays on the row it first stood on while the agent's rows
/// move under it is left behind, in every frame after the first: no card
/// shown as typed.
#[test]
fn a_card_left_standing_while_its_rows_move_is_not_typed() {
    let frames: Vec<(u64, Option<i32>)> = TOPS.iter().map(|(t, _)| (*t + 1, Some(18))).collect();
    assert!(!along(&judged(&TOPS, &frames, &[21840]), ms(22024)));
    // Moved with them until the last row, and left a row off by it.
    let mut frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    frames[9].1 = Some(-27);
    assert!(!along(&judged(&TOPS, &frames, &[21840]), ms(22024)));
}

/// A card that follows the agent's rows where no resize took away what a
/// plan stands on is a plan not made: the gate's old verdict, wrong.
#[test]
fn a_block_no_resize_came_in_is_not_typed() {
    let frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    assert!(along(&judged(&TOPS, &frames, &[21840]), ms(22024)));
    // The first size, before the block, is no resize in it.
    assert!(!along(&judged(&TOPS, &frames, &[0]), ms(22024)));
    assert!(!along(&judged(&TOPS, &frames, &[]), ms(22024)));
}

/// Right after a resize the card stands where the reader's own screen has
/// the block's rows, not anywhere: a card off them, with no rows of the
/// block on that screen to hold it to, is not shown as typed.
#[test]
fn a_card_away_from_its_rows_right_after_a_resize_is_not_typed() {
    let mut frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    frames.insert(7, (21845, Some(-5)));
    assert!(!along(&judged(&TOPS, &frames, &[21840]), ms(22024)));
}

/// A block judged from `typed`, the card's top in each frame, with the
/// agent's screen showing `rows` of it from each time on, resized at
/// `resized`.
fn cut(frames: &[(u64, Option<i32>)], rows: &[(u64, usize)], resized: &[u64]) -> Judged {
    let mut j = judged(&TOPS, frames, resized);
    j.rows = rows.iter().map(|(t, n)| (ms(*t), *n, 0)).collect();
    j
}

/// The recorded block's card at the agent's top in every frame, as
/// [`TOPS`]; the window cut to 21 rows at 21300 ms took all of its rows off
/// the agent's screen until the agent's next screen, at 21368 ms.
fn cut_typed() -> Vec<(u64, Option<i32>)> {
    let mut frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    frames.insert(1, (21305, None));
    frames
}

const CUT: [(u64, usize); 3] = [(21258, 5), (21300, 0), (21368, 15)];

/// Where a resize cut every row of the block off the agent's screen the
/// card is rightly away, and the block is still shown as typed; a card
/// drawn there anyway, at the place the agent had before the cut, is not.
#[test]
fn a_card_where_a_resize_cut_its_rows_off_is_away() {
    assert!(along(&cut(&cut_typed(), &CUT, &[21300]), ms(22024)));
    let mut drawn = cut_typed();
    drawn[1].1 = Some(18);
    assert!(!along(&cut(&drawn, &CUT, &[21300]), ms(22024)));
    // Away while the agent still shows its rows is away.
    let early = [(21258, 5), (21310, 0), (21368, 15)];
    assert!(!along(&cut(&cut_typed(), &early, &[21300]), ms(22024)));
}

/// A card away in the last frame before its block's last row, while the
/// agent shows rows of it, is judged: away, not left out of the count.
#[test]
fn a_card_away_at_its_last_row_is_judged() {
    let mut frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    frames[8].1 = None;
    let mut j = cut(&frames, &[(21258, 15)], &[21840]);
    j.last = Some(ms(22024));
    let v = verdict(&j, ms(22024)).expect("judged");
    assert!(v.gone, "{v:?}");
    assert_eq!(v.class, Class::Wrong);
}

/// A block a resize came in is held to the agent's place in every frame to
/// its last row: a card three rows off in one frame early in it is wrong,
/// though it stands at the agent's own place at the last row.
#[test]
fn a_resized_block_is_judged_in_every_frame() {
    let mut frames: Vec<(u64, Option<i32>)> =
        TOPS.iter().map(|(t, top)| (*t + 1, Some(*top))).collect();
    let v = verdict(&judged(&TOPS, &frames, &[21840]), ms(22024)).expect("judged");
    assert_eq!(v.class, Class::Typed, "{v:?}");
    frames.insert(2, (21380, Some(-1)));
    let v = verdict(&judged(&TOPS, &frames, &[21840]), ms(22024)).expect("judged");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// A resize that cuts the screen shorter than where a block's rows stand
/// takes them off the agent's screen at once: the reader counts none of
/// them from the resize, not from the agent's next screen.
#[test]
fn a_resize_that_cuts_a_blocks_rows_off_is_read() {
    let mut bytes = Vec::new();
    let mut w = log::Writer::new(&mut bytes).unwrap();
    w.write(0, &Rec::Resize { rows: 40, cols: 80 }).unwrap();
    let mut talk = String::from("\x1b[2J\x1b[H");
    for n in 0..20 {
        talk += &format!("     Line {n} of the talk.\r\n");
    }
    for row in block::lines("c0ffee", 30, "", 60).iter().take(5) {
        talk += &format!("     {row}\r\n");
    }
    w.write(100_000, &Rec::Out(talk.as_bytes())).unwrap();
    // The reader counts a block's rows from the screen after the one that
    // first showed it.
    w.write(150_000, &Rec::Out(b"\x1b[26;1H")).unwrap();
    w.write(200_000, &Rec::Resize { rows: 15, cols: 80 })
        .unwrap();
    let out = replay(&bytes, When::ByDefault, true);
    let j = &out["c0ffee"];
    assert_eq!(
        j.rows.first().map(|r| (r.1, r.2)),
        Some((5, 20)),
        "{:?}",
        j.rows
    );
    assert_eq!(
        j.rows.last().map(|r| (r.0, r.1)),
        Some((ms(200), 0)),
        "{:?}",
        j.rows
    );
}

/// A resize types no row: the stall clock of a block stays at the agent's
/// last output that changed what it shows of it, though the resize cut its
/// rows off.
#[test]
fn a_resize_does_not_restart_the_stall_clock() {
    let mut bytes = Vec::new();
    let mut w = log::Writer::new(&mut bytes).unwrap();
    w.write(0, &Rec::Resize { rows: 40, cols: 80 }).unwrap();
    let mut talk = String::from("\x1b[2J\x1b[H");
    for n in 0..20 {
        talk += &format!("     Line {n} of the talk.\r\n");
    }
    for row in block::lines("c0ffee", 30, "", 60).iter().take(5) {
        talk += &format!("     {row}\r\n");
    }
    w.write(100_000, &Rec::Out(talk.as_bytes())).unwrap();
    w.write(150_000, &Rec::Out(b"\x1b[26;1H")).unwrap();
    w.write(200_000, &Rec::Resize { rows: 23, cols: 80 })
        .unwrap();
    let out = replay(&bytes, When::ByDefault, true);
    let j = &out["c0ffee"];
    assert_eq!(
        j.rows.last().map(|r| (r.0, r.1)),
        Some((ms(200), 3)),
        "{:?}",
        j.rows
    );
    assert_eq!(
        stall(j).map(|r| (r.0, r.1)),
        Some((ms(150), 5)),
        "{:?}",
        j.rows
    );
}

/// A log of 12 lines of talk and a block of 30 rows typed to 5 by 600 ms,
/// then nothing from the agent; the window dragged between 15 and 16 rows
/// every second from 3 s to 12 s, each size cutting the block's rows off at
/// the foot. The last record, a cursor move at 12 s, changes nothing.
fn drag_log() -> Vec<u8> {
    let mut bytes = Vec::new();
    write_drag(&mut log::Writer::new(&mut bytes).unwrap());
    bytes
}

/// The records of [`drag_log`].
fn write_drag(w: &mut log::Writer<&mut Vec<u8>>) {
    w.write(0, &Rec::Resize { rows: 40, cols: 80 }).unwrap();
    let card = Rec::Card {
        id: image("c0ffee"),
        cols: 56,
        rows: 30,
    };
    w.write(1_000, &card).unwrap();
    let mut lines: Vec<String> = (0..12)
        .map(|n| format!("     Line {n} of the talk, long enough."))
        .collect();
    let mut t = 100_000;
    w.write(t, &Rec::Out(b"\x1b[?1049h")).unwrap();
    w.write(t, &Rec::Out(&screen(&lines))).unwrap();
    lines.push(String::new());
    for row in block::lines("c0ffee", 30, "", 60).iter().take(5) {
        t += 100_000;
        lines.push(format!("     {}", row.trim_end()));
        w.write(t, &Rec::Out(&screen(&lines))).unwrap();
    }
    for n in 0..10_u16 {
        let at = 3_000_000 + u64::from(n) * 1_000_000;
        let rows = 15 + n % 2;
        w.write(at, &Rec::Resize { rows, cols: 80 }).unwrap();
    }
    w.write(12_000_000, &Rec::Out(b"\x1b[36;6H")).unwrap();
}

/// A block the model gives up while the window is dragged: a resize that
/// cuts the block's rows off types none, so the stall still comes 4 s after
/// its last row, and from then on the card shown ahead keeps none of the
/// conversation over it covered.
#[test]
fn a_drag_after_the_block_stalls_does_not_cover_the_conversation() {
    for when in [When::ByDefault, When::Always] {
        let out = replay(&drag_log(), when, true);
        let j = &out["c0ffee"];
        assert!(!j.shown.is_empty(), "{when:?}: shown early");
        assert_eq!(
            (j.covered, j.cover.as_str()),
            (0, ""),
            "{when:?}: card {:?}, notes {:?}",
            j.shown,
            j.notes
        );
    }
}

/// `OpenCode`'s screen of `h` rows: the conversation `lines`, from `from`
/// when the person's wheel holds the view off its foot, over its box.
fn talk_screen(lines: &[String], h: usize, from: Option<usize>) -> Vec<u8> {
    let mut all = lines.to_vec();
    all.extend([String::new(), "     ▣  Build · scripted".into()]);
    let foot = all.len().saturating_sub(h - 7);
    let from = from.map_or(foot, |f| f.min(foot));
    let mut rows: Vec<String> = all[from..].iter().take(h - 7).cloned().collect();
    rows.resize(h - 6, String::new());
    rows.extend(["  ┃", "  ┃", "  ┃  Build · scripted loop"].map(String::from));
    rows.push(format!("  ╹{}", "▀".repeat(75)));
    rows.push("   esc interrupt".into());
    // Every row written, as an agent redraws: none left from before.
    rows.push(String::new());
    let mut out = "\x1b[?2026h".to_string();
    for (y, row) in rows.iter().enumerate() {
        out += &format!("\x1b[{};1H\x1b[48;2;10;10;10m\x1b[K{row}", y + 1);
    }
    out += &format!("\x1b[{};6H\x1b[?2026l", h - 4);
    out.into_bytes()
}

/// How a made-up `OpenCode` session goes, for [`talk_log`].
#[derive(Default)]
struct Talk {
    /// Resizes: when (ms), to how many rows.
    sizes: Vec<(u64, u16)>,
    /// How long after the last of a run of resizes the agent draws again
    /// at the new size; it is silent until then.
    redraw: u64,
    /// From when two lines of the agent's stand under the block.
    under: Option<u64>,
    /// The person's wheel: when (ms), and how many rows the view goes up
    /// (down where less than 0); back at its foot it follows the talk.
    wheel: Vec<(u64, i32)>,
    /// The model stops: from when (ms), for how long, no row comes.
    pause: Option<(u64, u64)>,
    /// Through the pause the agent draws its screen again, unchanged,
    /// every 100 ms.
    idle: bool,
}

/// A log of a made-up `OpenCode` session on 80 columns: 12 lines of talk,
/// then block c0ffee of 30 rows typed one every 40 ms from 200 ms, as
/// `talk` has it (read5's and read6's synthetic logs).
fn talk_log(talk: &Talk) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut w = log::Writer::new(&mut bytes).unwrap();
    w.write(0, &Rec::Resize { rows: 40, cols: 80 }).unwrap();
    let mut lines: Vec<String> = (0..12)
        .map(|n| format!("     Line {n} of the talk."))
        .collect();
    let mut h = 40usize;
    let mut out = b"\x1b[?1049h".to_vec();
    out.extend(talk_screen(&lines, h, None));
    w.write(100_000, &Rec::Out(&out)).unwrap();
    w.write(
        150_000,
        &Rec::Card {
            id: image("c0ffee"),
            cols: 56,
            rows: 30,
        },
    )
    .unwrap();
    lines.push(String::new());
    let rows = block::lines("c0ffee", 30, "", 60);
    let mut sizes = talk.sizes.clone();
    let mut wheel = talk.wheel.clone();
    let mut due: Option<(u64, usize)> = None;
    let mut from: Option<usize> = None;
    let shown = |lines: &[String], t: u64| -> Vec<String> {
        let mut s = lines.to_vec();
        if talk.under.is_some_and(|e| t >= e) {
            s.push("     ~ working".into());
            s.push("     ~ still working".into());
        }
        s
    };
    let n = rows.len() as u64;
    let paused = |t: u64| t + talk.pause.filter(|p| t >= p.0).map_or(0, |p| p.1);
    for k in 0..=n {
        let t = paused(200 + 40 * k);
        // The first row the pause holds back: the agent's same screen
        // through the pause, where it draws.
        let held_back = |p: &(u64, u64)| (p.0..p.0 + 40).contains(&(200 + 40 * k));
        if let Some((p, long)) = talk.pause.filter(|p| talk.idle && held_back(p)) {
            for at in (p + 100..p + long).step_by(100) {
                w.write(
                    at * 1000,
                    &Rec::Out(&talk_screen(&shown(&lines, at), h, from)),
                )
                .unwrap();
            }
        }
        while let Some(&(at, r)) = sizes.first().filter(|s| s.0 <= t) {
            w.write(at * 1000, &Rec::Resize { rows: r, cols: 80 })
                .unwrap();
            due = Some((at + talk.redraw, usize::from(r)));
            sizes.remove(0);
        }
        if let Some((_, size)) = due.filter(|d| d.0 <= t) {
            h = size;
            due = None;
        }
        if let Some(row) = rows.get(usize::try_from(k).unwrap()) {
            lines.push(format!("     {}", row.trim_end()));
        } else {
            lines.push(String::new());
            lines.push("     The chart is above.".into());
        }
        let all = shown(&lines, t);
        while let Some(&(_, up)) = wheel.first().filter(|s| s.0 <= t) {
            let foot = (all.len() + 2).saturating_sub(h - 7);
            let to = i64::try_from(from.unwrap_or(foot)).unwrap() - i64::from(up);
            from = usize::try_from(to).ok().filter(|f| *f < foot);
            wheel.remove(0);
        }
        if due.is_none() {
            w.write(t * 1000, &Rec::Out(&talk_screen(&all, h, from)))
                .unwrap();
        }
    }
    let t = paused(200 + 40 * n) + 3000;
    if let Some((_, size)) = due {
        h = size;
    }
    w.write(
        t * 1000,
        &Rec::Out(&talk_screen(&shown(&lines, t), h, None)),
    )
    .unwrap();
    bytes
}

/// Block c0ffee of the made-up session `talk`, as the product shows it in
/// either mode.
fn replayed(talk: &Talk, when: When) -> Judged {
    let mut out = replay(&talk_log(talk), when, true);
    out.remove("c0ffee").expect("the block")
}

/// `j` with its card's top in each frame put by `to` (ms, top), the
/// product's own frames otherwise: a mutant of the product's place, as
/// the gate reads it.
fn recast(j: &Judged, to: impl Fn(u64, Option<i32>) -> Option<i32>) -> Judged {
    let frames: Vec<(Duration, Option<i32>)> = j
        .frames
        .iter()
        .map(|f| (f.0, to(u64::try_from(f.0.as_millis()).unwrap(), f.1)))
        .collect();
    let mut shown: Vec<(Duration, Option<i32>)> = Vec::new();
    for f in &frames {
        if shown.last().map(|s| s.1) != Some(f.1) && (f.1.is_some() || !shown.is_empty()) {
            shown.push(*f);
        }
    }
    Judged {
        total: j.total,
        first: j.first,
        last: j.last,
        shown,
        agent: j.agent.clone(),
        under: j.under.clone(),
        rows: j.rows.clone(),
        resized: j.resized.clone(),
        typed: j.typed,
        frames,
        screens: j.screens.clone(),
        after: j.after.clone(),
        ..Judged::default()
    }
}

/// `j` with the card at its plan in every frame it is shown before the
/// block's last row, as Tiles drew it under the wheel before it kept the
/// card in the agent's scrolled view: the frames the cases under the wheel
/// are made from. From the last row on the block is whole, with no plan:
/// the product's own frames.
fn planned(j: &Judged) -> Judged {
    recast(j, |t, top| {
        if j.last.is_some_and(|l| ms(t) >= l) {
            return top;
        }
        let n = j.screens.iter().rposition(|s| s.at <= ms(t));
        top.and(n.and_then(|n| plans(j, n).first().copied()))
            .or(top)
    })
}

/// `j` with a frame more at each of `at` (ms), the card where it stood in
/// the frame before: frames a product may draw while the agent is silent.
fn framed(j: &Judged, at: &[u64]) -> Judged {
    let mut out = recast(j, |_, top| top);
    for t in at {
        let place = out.frames.iter().rev().find(|f| f.0 < ms(*t)).map(|f| f.1);
        if let Some(place) = place {
            let n = out.frames.partition_point(|f| f.0 < ms(*t));
            out.frames.insert(n, (ms(*t), place));
        }
    }
    recast(&out, |_, top| top)
}

/// `j` with its card `k` rows lower in every frame shown from `from` to
/// before `to` (ms): read4's at-off mutant.
fn bent(j: &Judged, from: u64, to: u64, k: i32) -> Judged {
    recast(j, |t, top| {
        top.map(|top| {
            if (from..to).contains(&t) {
                top + k
            } else {
                top
            }
        })
    })
}

/// Made-up sessions where the product's card is right in every frame:
/// read5's and read6's synthetic logs, and the person's wheel.
fn right_talks() -> Vec<(&'static str, Talk)> {
    let sized = |sizes: &[(u64, u16)], redraw: u64| Talk {
        sizes: sizes.to_vec(),
        redraw,
        ..Talk::default()
    };
    vec![
        ("none", Talk::default()),
        ("one resize", sized(&[(605, 34)], 100)),
        ("one that changes nothing", sized(&[(605, 40)], 100)),
        (
            "three that change nothing",
            sized(&[(605, 40), (805, 40), (1005, 40)], 100),
        ),
        ("three", sized(&[(605, 36), (805, 32), (1005, 38)], 100)),
        (
            "two, a redraw after each",
            sized(&[(605, 34), (1005, 40)], 100),
        ),
        ("two down", sized(&[(605, 36), (1005, 32)], 100)),
        ("down and back", sized(&[(605, 34), (905, 40)], 300)),
        ("down and back fast", sized(&[(605, 34), (705, 40)], 200)),
        (
            "a drag down and back",
            sized(
                &[(605, 38), (635, 36), (665, 34), (695, 36), (725, 40)],
                100,
            ),
        ),
        ("a drag", sized(&[(605, 38), (635, 36), (665, 34)], 100)),
        ("silent 450 ms after a resize", sized(&[(605, 34)], 450)),
        // The agent's first screen at the new size is the one with the
        // block's last row (1360 ms), or comes after it.
        (
            "a resize, the redraw with the last row",
            sized(&[(1250, 34)], 100),
        ),
        (
            "a resize, the redraw soon with the last row",
            sized(&[(1300, 34)], 50),
        ),
        (
            "a resize up, the redraw with the last row",
            sized(&[(1300, 46)], 50),
        ),
        (
            "a resize just before the last row",
            sized(&[(1330, 34)], 100),
        ),
        (
            "a resize, the redraw after the last row",
            sized(&[(1300, 34)], 200),
        ),
        ("cut", sized(&[(605, 12)], 100)),
        ("cut to 20", sized(&[(605, 20)], 100)),
        ("cut and back", sized(&[(605, 12), (905, 40)], 300)),
        (
            "two lines under it",
            Talk {
                under: Some(600),
                ..Talk::default()
            },
        ),
        (
            "two lines under it after a resize",
            Talk {
                under: Some(900),
                ..sized(&[(605, 34)], 100)
            },
        ),
        (
            "a stall of 2 s",
            Talk {
                pause: Some((600, 2000)),
                ..Talk::default()
            },
        ),
        (
            "a stall of 2 s, the agent drawing",
            Talk {
                pause: Some((600, 2000)),
                idle: true,
                ..Talk::default()
            },
        ),
        (
            "the wheel",
            Talk {
                wheel: vec![(900, 3), (1000, 3), (1150, -3), (1250, -99)],
                ..Talk::default()
            },
        ),
        (
            "the wheel after a resize",
            Talk {
                wheel: vec![(900, 3), (1200, -99)],
                ..sized(&[(605, 34)], 100)
            },
        ),
        (
            "the wheel over two lines under it",
            Talk {
                under: Some(600),
                wheel: vec![(1000, 3), (1200, -99)],
                ..Talk::default()
            },
        ),
    ]
}

/// A card the product shows right in every frame is exact, in either
/// mode: through resizes that change nothing or a size, a drag, a cut,
/// lines the agent writes under the block, and the person's wheel. Where
/// the wheel scrolled the agent's view, the product keeps the card there
/// till the block ends: followed; at its plan in every frame, exact.
#[test]
fn a_card_right_in_every_frame_is_exact() {
    let scrolled = [
        "the wheel",
        "the wheel after a resize",
        "the wheel over two lines under it",
    ];
    for (name, talk) in right_talks() {
        for when in [When::ByDefault, When::Always] {
            let j = replayed(&talk, when);
            let last = j.last.expect("whole");
            let v = verdict(&j, last).expect("shown early");
            if scrolled.contains(&name) {
                assert_eq!(v.class, Class::Followed, "{name} {when:?}: {v:?}");
                let p = verdict(&planned(&j), last).expect("shown early");
                assert_eq!(p.class, Class::Exact, "{name} at its plan {when:?}: {p:?}");
            } else {
                assert_eq!(
                    v.class,
                    Class::Exact,
                    "{name} {when:?}: {v:?} {:?}",
                    j.shown
                );
            }
        }
    }
}

/// A card at the agent's own place in the agent's update before the last
/// row, which that update moves: the view the person's wheel scrolled,
/// the card kept in it, as in three recorded sessions. With no screen
/// held off its foot before the last row, nothing scrolled the view: the
/// same card is wrong. So is one the update did not move, left where it
/// stood after the last row.
#[test]
fn a_card_at_the_agents_own_place_till_its_update_moved_it_is_followed() {
    let mut j = judged(
        &[(0, 12), (400, 12), (500, 9)],
        &[(1, Some(12)), (401, Some(12)), (501, Some(9))],
        &[],
    );
    let v = verdict(&j, ms(500)).expect("shown early");
    assert_eq!(v.class, Class::Wrong, "no wheel: {v:?}");
    j.screens[1].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert_eq!(v.class, Class::Followed, "{v:?}");
    let kept = recast(&j, |t, top| if t == 501 { Some(12) } else { top });
    let v = verdict(&kept, ms(500)).expect("shown early");
    assert_eq!(v.class, Class::Wrong, "left after the last row: {v:?}");
    assert!(v.left.is_some(), "{v:?}");
    // Held only at the last row's own update: not scrolled before it.
    j.screens[1].held = false;
    j.screens[2].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert_eq!(v.class, Class::Wrong, "held at the last row: {v:?}");
    // The same, the last row's update having the block lower.
    let mut j = judged(
        &[(0, 12), (400, 12), (500, 13)],
        &[(1, Some(12)), (401, Some(12)), (501, Some(13))],
        &[],
    );
    j.screens[2].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.left.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "held lower at the last row: {v:?}");
}

/// A block judged as in [`judged`], each screen laying its end out at the
/// card's plan `end` and none held: no wheel in it.
fn unheld(agent: &[(u64, i32, i32)], frames: &[(u64, Option<i32>)]) -> Judged {
    let tops: Vec<(u64, i32)> = agent.iter().map(|a| (a.0, a.1)).collect();
    let mut j = judged(&tops, frames, &[]);
    for (s, a) in j.screens.iter_mut().zip(agent) {
        s.end = Some(a.2);
    }
    j
}

/// No wheel: a card at its plan in every frame, and the agent's update at
/// the last row puts the block three rows higher than that plan, not by a
/// reply under it. The plan was wrong, though the card stood at the
/// agent's own top the update before.
#[test]
fn a_plan_wrong_at_the_last_row_with_no_wheel_is_wrong() {
    let j = unheld(
        &[(0, 12, 9), (400, 9, 9), (500, 6, 6)],
        &[(1, Some(9)), (401, Some(9)), (501, Some(6))],
    );
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// No wheel: the block stalls, the card goes onto its rows, the block
/// types again and the card stays on them, one update behind at the last
/// row. Once it typed again the card had to go back to its plan.
#[test]
fn a_card_left_on_its_rows_after_a_stall_with_no_wheel_is_wrong() {
    let j = unheld(
        &[(0, 12, 9), (1500, 10, 9), (1600, 9, 9)],
        &[
            (1, Some(9)),
            (1100, Some(12)),
            (1501, Some(10)),
            (1601, Some(9)),
        ],
    );
    let v = verdict(&j, ms(1600)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The wheel held the view only on the block's first screen, the one the
/// card was first shown on, at its own time as the replay stamps it: the
/// card takes the view as it then stands, so nothing scrolled it. A plan
/// wrong at the last row is wrong.
#[test]
fn a_plan_wrong_at_the_last_row_after_a_wheel_before_the_card_is_wrong() {
    let mut j = unheld(
        &[(0, 12, 9), (400, 9, 9), (500, 6, 6)],
        &[(0, Some(9)), (401, Some(9)), (501, Some(6))],
    );
    j.screens[0].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The wheel held the view only on the block's first screen, the one the
/// card was first shown on; then the block stalls, the card goes onto its
/// rows, the block types again and the card stays on them, one update
/// behind at the last row: wrong.
#[test]
fn a_card_left_on_its_rows_after_a_stall_and_a_wheel_before_the_card_is_wrong() {
    let mut j = unheld(
        &[(0, 12, 9), (1500, 10, 9), (1600, 9, 9)],
        &[
            (0, Some(9)),
            (1100, Some(12)),
            (1501, Some(10)),
            (1601, Some(9)),
        ],
    );
    j.screens[0].held = true;
    let v = verdict(&j, ms(1600)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The card left off the agent's rows after the block's last row is wrong,
/// whatever it was by the last row: exact, pushed by the reply in the last
/// row's own update, or followed in the view the wheel scrolled. Three rows
/// lower, or away while the agent shows the block, from the last row's own
/// frame for 400 ms; or left where it stood in the last frame before the
/// last row, past the agent's update that moved the block after it (the
/// two lines the agent writes under it, or the wheel's view back at its
/// foot). Frames are put in from the last row on, the card where it stood,
/// which alone change nothing.
#[test]
fn a_card_left_off_its_rows_after_the_last_row_is_wrong() {
    let talks = right_talks();
    let talk = |name: &str| &talks.iter().find(|t| t.0 == name).unwrap().1;
    let pushed = Talk {
        under: Some(1360),
        ..Talk::default()
    };
    for when in [When::ByDefault, When::Always] {
        let put_in = |j: &Judged| {
            let l = u64::try_from(j.last.unwrap().as_millis()).unwrap();
            framed(j, &[l + 100, l + 200, l + 300, l + 500, l + 1200])
        };
        let exact = put_in(&replayed(talk("none"), when));
        let followed = put_in(&replayed(talk("the wheel"), when));
        let j = put_in(&replayed(&pushed, when));
        let last = j.last.unwrap();
        let before = j.frames.iter().rev().find(|f| f.0 < last).unwrap().1;
        let pushed = recast(&j, |t, top| if ms(t) == last { before } else { top });
        for (name, j, class) in [
            ("exact", exact, Class::Exact),
            ("pushed", pushed, Class::Pushed),
            ("followed", followed, Class::Followed),
        ] {
            let last = j.last.unwrap();
            let v = verdict(&j, last).expect("shown early");
            assert_eq!(v.class, class, "{name} {when:?}: {v:?}");
            let l = u64::try_from(last.as_millis()).unwrap();
            let off = recast(&j, |t, top| {
                if (l..l + 400).contains(&t) {
                    top.map(|top| top + 3)
                } else {
                    top
                }
            });
            let away = recast(
                &j,
                |t, top| if (l..l + 400).contains(&t) { None } else { top },
            );
            let stood = recast(&j, |t, top| if t >= l { v.top } else { top });
            for (how, k) in [
                ("three rows off", off),
                ("away", away),
                ("where it stood", stood),
            ] {
                assert!(
                    k.frames.iter().filter(|f| f.0 >= last).count() >= 4,
                    "{name} {how} {when:?}: {:?}",
                    k.frames
                );
                let v = verdict(&k, last).expect("shown early");
                assert_eq!(v.class, Class::Wrong, "{name} {how} {when:?}: {v:?}");
            }
        }
    }
}

/// The wheel held the view before the card was first shown, and the view
/// stays held after it, the block going no lower: nothing scrolled the
/// view under the card. A plan wrong at the last row is wrong. Where the
/// wheel takes the held view lower after the card's first frame, it
/// scrolled the view under it: the card at the agent's own place till the
/// agent's update moved it is followed.
#[test]
fn a_view_held_before_the_card_and_kept_is_no_wheel_under_it() {
    let mut j = unheld(
        &[(0, 12, 9), (400, 9, 9), (500, 6, 6)],
        &[(0, Some(9)), (401, Some(9)), (501, Some(6))],
    );
    j.screens[0].held = true;
    j.screens[1].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "held and higher: {v:?}");
    // Held and level: the view stayed put.
    let mut j = unheld(
        &[(0, 12, 9), (400, 12, 9), (500, 9, 9)],
        &[(0, Some(12)), (401, Some(12)), (501, Some(9))],
    );
    j.screens[0].held = true;
    j.screens[1].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert!(v.left.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "held and level: {v:?}");
    // Held and lower: the wheel scrolled it.
    let mut j = unheld(
        &[(0, 12, 9), (400, 13, 9), (500, 9, 9)],
        &[(0, Some(12)), (401, Some(13)), (501, Some(9))],
    );
    j.screens[0].held = true;
    j.screens[1].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert!(v.left.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Followed, "held and lower: {v:?}");
}

/// The wheel held the view before the card was first shown; a resize then
/// cut the block off the agent's screen, and the agent's next screen shows
/// it again, the view still held. Nothing scrolled the view under the
/// card: a plan wrong at the last row is wrong.
#[test]
fn a_held_view_shown_again_after_a_resize_cut_it_is_no_wheel_under_it() {
    let mut j = unheld(
        &[(0, 12, 9), (400, 9, 9), (500, 6, 6)],
        &[(0, Some(9)), (401, Some(9)), (501, Some(6))],
    );
    j.screens.insert(
        1,
        Screen {
            at: ms(300),
            top: None,
            end: None,
            held: false,
            last: None,
        },
    );
    j.resized = vec![ms(300)];
    j.screens[0].held = true;
    j.screens[2].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The wheel held the view before the card was first shown; a resize then
/// laid the block out again at the new size, still on the agent's screen,
/// and the agent's next screen has it lower, the view still held. The
/// view changed with the size, not under the wheel: a plan wrong at the
/// last row is wrong.
#[test]
fn a_held_view_lower_after_a_resize_is_no_wheel_under_it() {
    let mut j = unheld(
        &[(0, 12, 9), (300, 12, 9), (400, 13, 9), (500, 9, 9)],
        &[
            (0, Some(9)),
            (301, Some(9)),
            (401, Some(13)),
            (501, Some(9)),
        ],
    );
    j.resized = vec![ms(300)];
    j.screens[0].held = true;
    j.screens[1].held = true;
    j.screens[2].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert!(v.left.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The wheel moved the view off its foot on the screen the card was first
/// shown on, a later one than the block's first: the card takes the view
/// as it then stands, so nothing scrolled it. A plan wrong at the last row
/// is wrong.
#[test]
fn a_wheel_on_the_screen_the_card_is_first_shown_on_is_no_wheel_under_it() {
    let mut j = unheld(
        &[(0, 12, 9), (100, 12, 9), (400, 9, 9), (500, 6, 6)],
        &[(100, Some(9)), (401, Some(9)), (501, Some(6))],
    );
    j.screens[1].held = true;
    let v = verdict(&j, ms(500)).expect("shown early");
    assert!(v.moved.is_none(), "{v:?}");
    assert_eq!(v.class, Class::Wrong, "{v:?}");
}

/// The card three rows off in some frames, and right in its last before
/// the last row: wrong, whatever puts it right, a resize that changes
/// nothing or a size, the wheel, or nothing at all (read6's t1 to t8 and
/// till-resize, read4's at-off, gate-g3's mid-block).
#[test]
fn a_card_off_in_any_frame_is_wrong_whatever_puts_it_right() {
    let talks = right_talks();
    let talk = |name: &str| &talks.iter().find(|t| t.0 == name).unwrap().1;
    let cases: [(&str, u64, u64); 9] = [
        ("one that changes nothing", 0, 605),
        ("three that change nothing", 0, 605),
        ("three that change nothing", 605, 1005),
        ("three that change nothing", 805, 1005),
        ("three", 0, 605),
        ("one resize", 0, 605),
        ("none", 600, 900),
        ("the wheel", 0, 900),
        ("two lines under it", 0, 600),
    ];
    for (name, from, to) in cases {
        for when in [When::ByDefault, When::Always] {
            let j = bent(&replayed(talk(name), when), from, to, 3);
            let v = verdict(&j, j.last.unwrap()).expect("shown early");
            assert_eq!(v.class, Class::Wrong, "{name} {from}..{to} {when:?}: {v:?}");
        }
    }
}

/// The agent's own rows of the block at `t` (ms), as the latest screen
/// the reader read then has them; after the last row, as the agent's
/// latest update since has them.
fn rows_at(j: &Judged, t: u64) -> Option<i32> {
    if let Some(a) = j.after.iter().rev().find(|a| a.0 <= ms(t)) {
        return a.1;
    }
    let s = j.screens.iter().rev().find(|s| s.at <= ms(t))?;
    s.top
}

/// The card moves only with the block: one that leaves its place for
/// another right one with nothing moved is wrong (read5's flick, read6's
/// J1), as is one at a third place while the agent has not drawn for a
/// new size (P1, P1′), or one a frame ahead of the agent (read6's K1).
#[test]
fn a_card_that_moves_other_than_with_the_block_is_wrong() {
    let talks = right_talks();
    let talk = |name: &str| &talks.iter().find(|t| t.0 == name).unwrap().1;
    for when in [When::ByDefault, When::Always] {
        let mut cases: Vec<(&str, Judged)> = Vec::new();
        // The view at its foot: the card onto the agent's rows and back to
        // its plan, nothing held, nothing resized.
        let j = replayed(talk("none"), when);
        cases.push((
            "onto the rows in typing",
            recast(&j, |t, top| {
                if (600..700).contains(&t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        // On a 48-row screen the block's top and plan stand still from
        // 200 ms to 1240 ms while it types: no stall, its rows still come.
        let high = Talk {
            sizes: vec![(150, 48)],
            redraw: 0,
            ..Talk::default()
        };
        let j = framed(&replayed(&high, when), &[1210]);
        cases.push((
            "onto the rows while it types, its top and plan unmoved a second",
            recast(&j, |t, top| if t == 1210 { rows_at(&j, t) } else { top }),
        ));
        // First shown on the agent's rows, away from its plan: no wheel,
        // resize, cut or stall took it there. It goes to the plan the two
        // lines under the block make at 600 ms, which alone would be right.
        let j = replayed(talk("two lines under it"), when);
        let old = j.frames.iter().rev().find(|f| f.0 < ms(520)).unwrap().1;
        cases.push((
            "first shown on the rows, then to the new plan",
            recast(&j, |t, top| match t {
                ..520 => None,
                _ if t < 600 || top == old => rows_at(&j, t),
                _ => top,
            }),
        ));
        // From its plan onto the agent's rows with no wheel, cut or stall,
        // then to the plan the lines under the block make at 600 ms.
        cases.push((
            "onto the rows with no reason, then to the new plan",
            recast(&j, |t, top| match t {
                520..600 => rows_at(&j, t),
                600.. if top == old => rows_at(&j, t),
                _ => top,
            }),
        ));
        // A resize down and back before the agent draws: onto the rows on
        // the first look, back where it stood on the next: a flick, not a
        // move of the block's.
        let j = framed(&replayed(talk("down and back fast"), when), &[650, 750]);
        let kept = j.frames.iter().rev().find(|f| f.0 < ms(605)).unwrap().1;
        cases.push((
            "the rows on one look, back where it stood on the next",
            recast(&j, |t, top| match t {
                605..705 => rows_at(&j, t),
                705..905 => kept,
                _ => top,
            }),
        ));
        // A resize cuts the block's rows off; the card away a frame, three
        // rows off its place a frame, away, then back where it stood.
        let j = framed(&replayed(talk("cut"), when), &[640, 650, 660, 670]);
        let before = j.frames.iter().rev().find(|f| f.0 < ms(605)).unwrap().1;
        cases.push((
            "off its place between two away frames on a cut screen",
            recast(&j, |t, top| match t {
                640..650 | 660..670 => None,
                650..660 => before.map(|b| b + 3),
                _ => top,
            }),
        ));
        // A resize, the agent silent 450 ms: before it draws, a third place
        // (P1′), the look's rows and back (J1), the new place and back
        // (read5's flick).
        // The agent draws again 450 ms after the resize; the product shows
        // no frame while it is silent, so three are put in, the card where
        // it stood: still right.
        let j = framed(
            &replayed(talk("silent 450 ms after a resize"), when),
            &[650, 750, 850, 950],
        );
        let v = verdict(&j, j.last.unwrap()).unwrap();
        assert_eq!(v.class, Class::Exact, "framed {when:?}: {v:?}");
        let end = v.top;
        let kept = j.frames.iter().rev().find(|f| f.0 < ms(605)).unwrap().1;
        cases.push((
            "a third place before the agent draws",
            bent(&j, 650, 1000, 2),
        ));
        cases.push((
            "the look's rows, then back where it stood",
            recast(&j, |t, top| match t {
                605..700 => rows_at(&j, t),
                700..1000 => kept,
                _ => top,
            }),
        ));
        cases.push((
            "its new place, then back where it stood",
            recast(&j, |t, top| match t {
                700..800 => kept,
                605..1000 => end,
                _ => top,
            }),
        ));
        // Two lines under the block at 600 ms: the card to its new end a
        // frame before the agent wrote them.
        let j = replayed(talk("two lines under it"), when);
        let end = verdict(&j, j.last.unwrap()).unwrap().top;
        cases.push((
            "ahead of the agent",
            recast(&j, |t, top| if (560..600).contains(&t) { end } else { top }),
        ));
        // The wheel: on its rows a row off, or onto them a frame late.
        let j = planned(&replayed(talk("the wheel"), when));
        cases.push(("a row off the wheel's rows", bent(&j, 900, 1250, 1)));
        // The wheel moves the block, and the card with it, at frame `w`;
        // a frame is put in 5 ms later, on the same screen.
        let w = j
            .frames
            .windows(2)
            .find(|f| f[1].0 >= ms(900) && f[1].1 != f[0].1)
            .map(|f| u64::try_from(f[1].0.as_millis()).unwrap())
            .unwrap();
        let k = framed(&j, &[w + 5]);
        cases.push((
            "onto the rows a frame after the wheel",
            recast(&k, |t, top| if t == w + 5 { rows_at(&k, t) } else { top }),
        ));
        cases.push((
            "onto the wheel's rows and back on the same screen",
            recast(&k, |t, top| if t == w { rows_at(&k, t) } else { top }),
        ));
        // The agent's next screen after the wheel's reads as that one did:
        // nothing moved, though the agent drew. The card's first frame on
        // it, the frame before on the wheel's screen, goes onto the rows.
        let read = j.screens.iter().find(|s| s.at > ms(w)).unwrap();
        let wheel = j.screens.iter().rev().find(|s| s.at <= ms(w)).unwrap();
        assert!(read.held, "{when:?}");
        assert_eq!(
            (read.top, read.end, read.held),
            (wheel.top, wheel.end, wheel.held),
            "{when:?}"
        );
        let next = j.frames.iter().find(|f| f.0 >= read.at).unwrap().0;
        assert!(
            j.frames.iter().any(|f| ms(w) <= f.0 && f.0 < read.at),
            "{when:?}"
        );
        let next = u64::try_from(next.as_millis()).unwrap();
        cases.push((
            "onto the wheel's rows a screen after it moved them",
            recast(&j, |t, top| if t == next { rows_at(&j, t) } else { top }),
        ));
        let on_held = |t: u64| {
            j.screens
                .iter()
                .rev()
                .find(|s| s.at <= ms(t))
                .is_some_and(|s| s.held)
        };
        // The same, then with the rows till the view is back at its foot.
        cases.push((
            "onto the wheel's rows a screen after it moved them, with them till its foot",
            recast(&j, |t, top| {
                if t >= next && on_held(t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        // With the wheel's rows from where it moved them, but a screen
        // behind them where the wheel moves them again (1000 ms).
        let again = j
            .frames
            .windows(2)
            .find(|f| {
                let t = |n: usize| u64::try_from(f[n].0.as_millis()).unwrap();
                f[1].0 >= ms(1000) && on_held(t(0)) && rows_at(&j, t(1)) != rows_at(&j, t(0))
            })
            .map(|f| {
                let t = |n: usize| u64::try_from(f[n].0.as_millis()).unwrap();
                (t(0), t(1))
            })
            .unwrap();
        cases.push((
            "with the wheel's rows, a screen behind them where it moves them again",
            recast(&j, |t, top| match t {
                _ if t == again.1 => rows_at(&j, again.0),
                _ if t >= w && on_held(t) => rows_at(&j, t),
                _ => top,
            }),
        ));
        // Onto the wheel's rows as it moves them, then back to the plan on
        // the agent's next screen, which reads the same: a flick with
        // nothing moved, one unchanged screen between.
        let r = u64::try_from(read.at.as_millis()).unwrap();
        cases.push((
            "onto the wheel's rows, back on the agent's next screen, which reads the same",
            recast(&j, |t, top| {
                if (w..r).contains(&t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        // The same flick from nowhere: first shown on the wheel's rows,
        // then on the plan on the agent's next screen, which reads the same.
        cases.push((
            "first shown on the wheel's rows, back on the agent's next screen",
            recast(&k, |t, top| match t {
                _ if t < w => None,
                _ if t <= w + 5 => rows_at(&k, t),
                _ => top,
            }),
        ));
        // On the agent's rows from the screen a resize cut, still there
        // when the agent draws the new size (705 ms) and on, then to the
        // plan at 905 ms, where the plan stood still since that redraw: a
        // move the block did not make.
        let j = framed(&replayed(talk("one resize"), when), &[650]);
        cases.push((
            "on the rows while cut and after the redraw, to the plan later",
            recast(&j, |t, top| {
                if (605..905).contains(&t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        // Onto the rows after a second's stall, still there when it types
        // again (2600 ms), then to the plan at 3000 ms, which stood still
        // all that time.
        let j = framed(&replayed(talk("a stall of 2 s"), when), &[1700]);
        cases.push((
            "onto the rows after a stall, to the plan long after it types again",
            recast(&j, |t, top| match t {
                1700..3000 => rows_at(&j, t),
                _ => top,
            }),
        ));
        // Left behind: a resize at 605 ms, the agent's first screen at the
        // new size at 720 ms; the card at the old plan to 800 ms, two of
        // the agent's screens late. (To 720 ms it is right: below.)
        let j = framed(&replayed(talk("one resize"), when), &[650]);
        let kept = j.frames.iter().rev().find(|f| f.0 < ms(605)).unwrap().1;
        cases.push((
            "at the old plan after the agent drew the new size",
            recast(
                &j,
                |t, top| if (605..800).contains(&t) { kept } else { top },
            ),
        ));
        let kept_to_redraw = recast(
            &j,
            |t, top| if (605..720).contains(&t) { kept } else { top },
        );
        // The two lines under the block at 600 ms move its plan; the card
        // at the old plan a screen late.
        let j = replayed(talk("two lines under it"), when);
        let old = j.frames.iter().rev().find(|f| f.0 < ms(600)).unwrap().1;
        cases.push((
            "at the old plan a screen after the lines under it moved it",
            recast(&j, |t, top| if (600..640).contains(&t) { old } else { top }),
        ));
        // On 34 rows, onto the rows after a stall; when it types again at
        // the foot its rows move, and the card stays on the old rows a
        // screen.
        let low = Talk {
            sizes: vec![(150, 34)],
            pause: Some((900, 2000)),
            ..Talk::default()
        };
        let j = framed(&replayed(&low, when), &[2000]);
        cases.push((
            "on the rows after a stall, a screen behind them as they move",
            recast(&j, |t, top| match t {
                2000..2900 => rows_at(&j, t),
                2900..2940 => rows_at(&j, 2899),
                _ => top,
            }),
        ));
        // Onto the rows 0.61 s into a stall: the block stood still less
        // than a second.
        let j = framed(&replayed(talk("a stall of 2 s"), when), &[1210]);
        cases.push((
            "onto the rows before the block stood still a second",
            recast(&j, |t, top| match t {
                1210..2600 => rows_at(&j, t),
                _ => top,
            }),
        ));
        // Right, each a move the rule allows: on the agent's rows on the
        // screen a resize cut, then to the block's new end when the agent
        // draws it at the new size; onto the rows after the block stood
        // still a second, back when it types again, the agent silent or
        // drawing the same screen; first shown there; onto the rows of a
        // screen the wheel just moved, or first shown there, with them
        // till the view is back at its foot.
        let mut rights: Vec<(&str, Judged)> = Vec::new();
        rights.push((
            "at the old plan till the agent draws the new size",
            kept_to_redraw,
        ));
        let j = framed(&replayed(talk("one resize"), when), &[650]);
        rights.push((
            "on the rows while cut, to the new end at the redraw",
            recast(&j, |t, top| {
                if (605..705).contains(&t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        let j = framed(&replayed(talk("a stall of 2 s"), when), &[1700]);
        rights.push((
            "onto the rows after a second's stall, back when it types again",
            recast(&j, |t, top| match t {
                1700..2600 => rows_at(&j, t),
                _ => top,
            }),
        ));
        rights.push((
            "first shown on the rows after a second's stall",
            recast(&j, |t, top| match t {
                ..1700 => None,
                1700..2600 => rows_at(&j, t),
                _ => top,
            }),
        ));
        let idle = framed(
            &replayed(talk("a stall of 2 s, the agent drawing"), when),
            &[1700],
        );
        rights.push((
            "onto the rows after a second's stall while the agent draws, back when it types",
            recast(&idle, |t, top| match t {
                1700..2600 => rows_at(&idle, t),
                _ => top,
            }),
        ));
        let held = |t: u64| {
            k.screens
                .iter()
                .rev()
                .find(|s| s.at <= ms(t))
                .is_some_and(|s| s.held)
        };
        let onto = recast(&k, |t, top| {
            if t >= w && held(t) {
                rows_at(&k, t)
            } else {
                top
            }
        });
        // Not the product's own frames: the card leaves its plan here.
        assert_ne!(onto.frames, k.frames, "{when:?}");
        rights.push((
            "onto the wheel's rows as it moves them, with them till its foot",
            onto,
        ));
        rights.push((
            "first shown on the wheel's rows, with them till its foot",
            recast(&k, |t, top| match t {
                _ if t < w => None,
                _ if held(t) => rows_at(&k, t),
                _ => top,
            }),
        ));
        rights.push((
            "onto the wheel's rows as it moves them, back to the plan as it moves them again",
            recast(&k, |t, top| {
                if t >= w && t < again.1 && held(t) {
                    rows_at(&k, t)
                } else {
                    top
                }
            }),
        ));
        for (name, j) in rights {
            let v = verdict(&j, j.last.unwrap()).expect("shown early");
            assert_eq!(v.class, Class::Exact, "{name} {when:?}: {v:?}");
        }
        // Two lines of the reply come in the last row's own update and
        // push the block up; in the frame at that update the card is
        // still where the frame before had it, a frame late (as recorded
        // in two real sessions): the verdict's push, not a move of its own.
        let pushed = Talk {
            under: Some(1360),
            ..Talk::default()
        };
        let j = replayed(&pushed, when);
        let last = j.last.unwrap();
        let before = j.frames.iter().rev().find(|f| f.0 < last).unwrap().1;
        let late = recast(&j, |t, top| if ms(t) == last { before } else { top });
        assert!(late.frames.iter().any(|f| f.0 == last), "{when:?}");
        let v = verdict(&late, last).expect("shown early");
        assert_eq!(
            v.class,
            Class::Pushed,
            "a frame late in the last row's update {when:?}: {v:?}"
        );
        // A resize, the agent silent till its screen with the block's last
        // row: the card must land on the agent's top in that update's own
        // frame; a frame late there is no push, nothing came under it.
        let j = replayed(talk("a resize, the redraw with the last row"), when);
        let last = j.last.unwrap();
        let before = j.frames.iter().rev().find(|f| f.0 < last).unwrap().1;
        let late = recast(&j, |t, top| if ms(t) == last { before } else { top });
        assert!(late.frames.iter().any(|f| f.0 == last), "{when:?}");
        cases.push((
            "a frame late in the last row's update, the agent's first at a new size",
            late,
        ));
        // The same log, the card away from the resize while the cut
        // screen still shows rows of the block, then on the agent's top in
        // the last row's update.
        let back = recast(
            &j,
            |t, top| if (1250..1360).contains(&t) { None } else { top },
        );
        cases.push((
            "away while the agent shows its rows, then on its top in the last row's update",
            back,
        ));
        // Onto the rows after a second's stall, back to the plan while it
        // still stands still: a flick with nothing moved.
        let j = framed(&replayed(talk("a stall of 2 s"), when), &[1700, 2000]);
        cases.push((
            "onto the rows after a stall, back to the plan within the stall",
            recast(&j, |t, top| match t {
                1700..2000 => rows_at(&j, t),
                _ => top,
            }),
        ));
        // Cut to 20 rows at 605 ms and back to 40 at 905 ms, the agent
        // drawing again at 1205 ms where the block ends where it did: on
        // the rows the cut screen keeps, then back to the plan that never
        // moved.
        let cut_back = Talk {
            sizes: vec![(605, 20), (905, 40)],
            redraw: 300,
            ..Talk::default()
        };
        let j = framed(&replayed(&cut_back, when), &[650, 950]);
        let drawn = j.screens.iter().find(|s| s.at > ms(905) && s.end.is_some());
        let drawn = u64::try_from(drawn.unwrap().at.as_millis()).unwrap();
        cases.push((
            "on the rows while cut, back to the unmoved plan when the agent draws again",
            recast(&j, |t, top| {
                if (605..drawn).contains(&t) {
                    rows_at(&j, t)
                } else {
                    top
                }
            }),
        ));
        // First shown on the agent's rows once a resize came in, and with
        // them to the last row: shown as typed (no plan), no move of its
        // own.
        let j = replayed(talk("one resize"), when);
        let drawn = j.screens.iter().find(|s| s.at > ms(605) && s.end.is_some());
        let drawn = drawn.unwrap().at;
        let mut typed = recast(&j, |t, _| {
            (ms(t) >= drawn).then(|| rows_at(&j, t)).flatten()
        });
        let shown = typed.frames.iter().position(|f| f.1.is_some()).unwrap();
        typed.frames.drain(..shown);
        let v = verdict(&typed, typed.last.unwrap()).expect("shown early");
        assert_eq!(
            v.class,
            Class::Typed,
            "first shown on the rows after a resize {when:?}: {v:?}"
        );
        // A resize before the block's first row takes nothing of it away:
        // first shown on its rows, off its plan, is a plan wrong, though a
        // stall then takes the card to its plan as it types again.
        let before = Talk {
            sizes: vec![(150, 38)],
            pause: Some((600, 2000)),
            ..Talk::default()
        };
        let j = framed(&replayed(&before, when), &[1700]);
        cases.push((
            "first shown on the rows after a resize before the block's first row",
            recast(&j, |t, top| match t {
                ..400 => None,
                400..2600 => rows_at(&j, t),
                _ => top,
            }),
        ));
        // The same after a resize that changes nothing: it takes away
        // nothing a plan stands on, so the card off its plan is a plan
        // wrong, as with no resize at all.
        let j = replayed(talk("one that changes nothing"), when);
        let mut same = recast(&j, |t, _| (t >= 720).then(|| rows_at(&j, t)).flatten());
        let shown = same.frames.iter().position(|f| f.1.is_some()).unwrap();
        same.frames.drain(..shown);
        cases.push((
            "first shown on the rows after a resize that changes nothing",
            same,
        ));
        for (name, j) in cases {
            let v = verdict(&j, j.last.unwrap()).expect("shown early");
            assert_eq!(
                v.class,
                Class::Wrong,
                "{name} {when:?}: {v:?} {:?}",
                j.shown
            );
        }
    }
}
