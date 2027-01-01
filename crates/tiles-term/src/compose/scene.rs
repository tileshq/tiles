//! Hold and reveal, the card shown ahead, and the entrance clock.
//!
//! While a block is typed the conversation stands still: the block's rows
//! are taken out of the grid's, and the rows that leaves free are filled
//! from the snapshot, the last grid shown. When its
//! last row is in, the agent's own grid shows, with the card in its rows at
//! the entrance's first frame. Pure: grids and a clock in, a grid out.

use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use crate::block;

use super::ahead::{self as made_ahead, Anchor, Due, Lay, Near, Refuse, Says};
use super::frame::{Block, Card, Look, Read, Row, Show, boxed_at, is_box};
use super::predict::{self, Plan};
use super::region;
use super::types::{CardId, Cell, Colour, Grid, chars};

/// A hold's length when the block's rows stop: past it the block's rows
/// show blank, the card's place, and the card with the last of them. A
/// block as tall as the conversation's view, or taller, is held instead
/// until its last row or a stall ([`STALL`]): its place would be a blank
/// screen, and as far as it is typed it would come a row at a time.
pub const MOST: Duration = Duration::from_secs(4);
/// Past [`MOST`] a hold goes on while the block's last row came less than
/// this long ago: the conversation stands until the card's first frame.
pub const STEADY: Duration = Duration::from_secs(1);
/// A hold's whole length, however steadily the rows come, but for a block
/// as tall as the conversation's view.
pub const LONGEST: Duration = Duration::from_secs(16);
/// A block as tall as the conversation's view is held until its last row,
/// however long it is typed, or until its rows have not grown for this
/// long: a stall, and it shows as far as it is typed. Agents pause inside
/// a block: up to 4.9 s in the recorded runs.
pub const STALL: Duration = Duration::from_secs(6);
/// A block that has not grown for this long after the person sent Esc or
/// Ctrl-C is given up and shown cut.
pub const INTERRUPTED: Duration = Duration::from_millis(300);
/// The same with one unchanged line of new text right under the block.
pub const TEXT_UNDER: Duration = Duration::from_millis(500);
/// How long after its last row a block is still held, so the lines the
/// agent adds under it at once are in the reveal's own frame: until the
/// conversation under it has not changed for the first, at most the second.
/// Spinners and the agent's box do not count as a change. Nothing but
/// tokens is hidden but these lines, and a key, a paste or a click of the
/// person's ends the wait at once ([`Scene::touched`]).
pub const SETTLE: (Duration, Duration) = (Duration::from_millis(130), Duration::from_millis(200));
/// How long after its last row a block is held at most while the agent
/// shows that its turn goes on, so that the end of its reply is in the
/// reveal's own frame.
pub const TURN: Duration = Duration::from_secs(1);
/// How long an agent shows no sign of its turn going on before a due card
/// whose block never came stays under the line it stands under (ADR-238):
/// `OpenCode` lays its last rows out anew without "esc interrupt" for a
/// frame.
const TURN_IDLE: Duration = Duration::from_secs(1);
/// What an agent shows below the conversation while its turn goes on:
/// `OpenCode`'s "esc interrupt", Claude Code's and Codex's "esc to
/// interrupt", Pi's "escape interrupt".
const WORKING: [&str; 3] = ["esc interrupt", "esc to interrupt", "escape interrupt"];
/// What Pi shows after its spinner, a braille character, while its turn
/// goes on: the end of a wheeled block's turn is read from it
/// ([`Scene::turn_over`]). Not from [`WORKING`]: `OpenCode` lays its last
/// rows out anew while its turn goes on, without its "esc interrupt" for a
/// frame.
const SPINNING: &str = " Working";
/// Pi's spinner gone for this long ends its turn: Pi turns it every 80 ms
/// while the turn goes on, and a read may end in the middle of its redraw.
pub const IDLE: Duration = Duration::from_millis(200);
/// Rows of a held block missing for this long: the person wheeled the
/// agent's own view. The hold goes on, shown as the agent has its view.
pub const SCROLLED: Duration = Duration::from_millis(100);
/// Rows of a held block missing from this soon after the person's wheel
/// went to the agent are that wheel at once ([`Scene::wheel`]): the agent
/// moves its view in about 150 ms.
pub const FOLLOWS: Duration = Duration::from_millis(500);

/// Whether `t` is at most [`FOLLOWS`] after the person's `wheel`.
fn follows(wheel: Option<Duration>, t: Duration) -> bool {
    wheel.is_some_and(|w| w <= t && t <= w + FOLLOWS)
}

/// How long one card's entrance lasts at main's frames, reveal to settled
/// card: eight moving frames 50 ms apart (ADR-030).
pub const ENTRANCE: Duration = Duration::from_millis(400);
/// How long a card shown ahead stays where it stood after the window changed
/// size, while the agent's screen shows its box at the foot but no plan can
/// be made from it and the agent has not moved the block, if the agent types
/// on: past it, the block's next row lays the card out from that screen.
/// While the box is not at the new size's foot, the agent has not drawn its
/// screen for the new size, and nothing it writes on its old screen moves
/// the card: it stays until the agent draws, or until the stall: [`MOST`]
/// after the block's last row it is given up as any block that stops.
/// `OpenCode` draws its own in about 110 ms. A held screen is made
/// again from the agent's for as long after a resize ([`Scene::redrawn`]),
/// and a hold begun as long after one is held as one it came in.
pub const REDRAW: Duration = Duration::from_millis(500);
/// Blank stretches looked at for the space an agent opened.
const RUNS: usize = 4;
/// Most rows of the agent's screen over the block kept across a resize.
const TOP: u16 = 8;
/// Longest the space an agent opens for an expected card's block is kept
/// off the screen: `OpenCode` opens it, moving its view, before the block's
/// first row, which mostly comes within this. Past it the screen shows as
/// the agent has it, so a slow model's view moves with the agent's.
pub const SPACE: Duration = Duration::from_millis(250);
/// Most card ids remembered as shown: the oldest is forgotten, and at worst
/// its card enters once more.
const REMEMBERED: usize = 512;
/// Most characters of the person's line kept: the box echoes its end.
const LINE: usize = 512;
/// Most states of the person's line kept from before the edits that took
/// text off it: the agent's box may not have drawn those edits yet.
const EDITS: usize = 8;

/// Whose cards are shown at their block's first row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum When {
    /// Nobody's: every block is held.
    #[default]
    Never,
    /// The agents' it is proved for; every other agent's card stands in
    /// its block's own place from the block's second row (ADR-137).
    ByDefault,
    /// Every agent's whose screen can be told; the rest as by default.
    Always,
}

/// A grid made ahead, and its read.
#[derive(Debug)]
struct MadeRead {
    grid: Grid,
    read: Read,
    /// The agent's row under each row, `None` for a row made ahead.
    under: Vec<Option<u16>>,
    /// What each row was made of, from the grid it was made from.
    rows: Vec<made_ahead::From>,
    /// What its rows made ahead are drawn with.
    drawn: made_ahead::Drawn,
}

/// The lines a card stands under from this frame on, `ended` the lines its
/// place was made under where the agent's turn ended with no block, `kept`
/// those it stood under and since when, `anchored` whether it stays under
/// them by now. Once the turn has ended so for [`TURN_IDLE`], the card stays
/// under the line it stands under (decision D1 of ADR-238).
fn still_kept(
    ended: Option<Anchor>,
    kept: Option<(Anchor, Duration)>,
    anchored: bool,
    now: Duration,
) -> Option<(Anchor, Duration)> {
    match (ended, kept) {
        (Some(ended), Some((was, since))) if ended == was || anchored => Some((was, since)),
        (Some(ended), _) => Some((ended, now)),
        (None, _) if !anchored => None,
        (None, kept) => kept,
    }
}

impl MadeRead {
    /// What each row says, the agent's saying `said` ([`made_ahead::says`]):
    /// a row made ahead says nothing.
    fn says(&self, said: &[Says]) -> Vec<Says> {
        (0..usize::from(self.grid.rows))
            .map(|y| self.under.get(y).copied().flatten())
            .map(|y| y.map_or_else(Says::default, |y| said[usize::from(y)]))
            .collect()
    }
}

/// Grids made ahead kept to make the next in.
const SPARE: usize = 4;

/// `m`, a grid made from `on`, read where its rows differ from those of
/// `on` (whose read is `on_read`) and of `last`, the grid made in its turn
/// the frame before; `before` is the agent's row under each row of `on`,
/// `None` when `on` is the agent's grid.
fn read_made(
    m: made_ahead::Made,
    (on, on_read, before): (&Grid, &Read, Option<&[Option<u16>]>),
    last: Option<&MadeRead>,
    card: &mut dyn FnMut(&str) -> Option<Card>,
) -> MadeRead {
    let under: Vec<Option<u16>> = match before {
        None => m.order.clone(),
        Some(before) => m
            .order
            .iter()
            .map(|r| r.and_then(|r| before.get(usize::from(r)).copied().flatten()))
            .collect(),
    };
    let made = (&m.grid, m.rows.as_slice(), &m.drawn);
    let same = same_rows((on, on_read), made, last);
    let read = Read::of_same(&m.grid, m.drawn.edge, card, &same);
    MadeRead {
        grid: m.grid,
        read,
        under,
        rows: m.rows,
        drawn: m.drawn,
    }
}

/// For each row of `made`, a grid made from `on` (whose read is `on_read`)
/// with each row made as `rows` says and drawn with `drawn`: a read and
/// its row that are the same row, so that it is not read again. Left of the
/// edge a row copied is the row of `on` it is copied from, and a row made
/// ahead is one of `last`'s, the grid made in its turn the frame before,
/// made alike and drawn with the same: the one after the last found, else
/// any. Right of it, each is looked at.
fn same_rows<'a>(
    (on, on_read): (&Grid, &'a Read),
    (made, rows, drawn): (&Grid, &[made_ahead::From], &made_ahead::Drawn),
    last: Option<&'a MadeRead>,
) -> Vec<Option<(&'a Read, u16)>> {
    use made_ahead::From;
    let at = usize::from(drawn.edge.min(made.cols));
    let right = |grid: &Grid, x: u16, y: u16| {
        grid.cols == made.cols && x < grid.rows && grid.row(x)[at..] == made.row(y)[at..]
    };
    let last = last.filter(|l| l.drawn == *drawn);
    let theirs: Vec<(u16, From)> = last
        .into_iter()
        .flat_map(|l| (0..).zip(l.rows.iter().copied()))
        .filter(|(_, f)| !matches!(f, From::Live(_)))
        .collect();
    let mut next = 0;
    (0..made.rows)
        .zip(
            rows.iter()
                .copied()
                .map(Some)
                .chain(std::iter::repeat(None)),
        )
        .map(|(y, row)| match row? {
            From::Live(x) => {
                let same = right(on, x, y);
                debug_assert!(!same || on.row(x) == made.row(y));
                same.then_some((on_read, x))
            }
            made_as => {
                let last = last?;
                let alike = |k: usize| theirs[k].1 == made_as && right(&last.grid, theirs[k].0, y);
                let k = (next..theirs.len())
                    .chain(0..next.min(theirs.len()))
                    .find(|k| alike(*k))?;
                next = k + 1;
                debug_assert_eq!(last.grid.row(theirs[k].0), made.row(y));
                Some((&last.read, theirs[k].0))
            }
        })
        .collect()
}

/// The agent's grid of a frame, kept so that the next reads only the rows
/// that changed ([`Scene::ahead`]).
#[derive(Debug, Default)]
struct Seen {
    /// The grid, in cells kept from frame to frame.
    grid: Grid,
    /// The conversation's last column it was read left of.
    edge: u16,
    /// Its read, once the frame that showed it gave it back.
    read: Option<Read>,
    /// What each of its rows says.
    said: Vec<Says>,
}

/// What [`Scene::ahead`] made of a frame's grid.
pub(super) struct MadeAhead {
    /// The grid made ahead; `None` for the agent's own.
    pub grid: Option<Grid>,
    /// The read of the grid to show, where it was made on the way.
    pub read: Option<Read>,
}

/// What [`Scene::arrange`] shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Arranged {
    /// The grid to show in place of the agent's, made of its rows and the
    /// snapshot's, the growing block's taken out; `None` for the agent's
    /// own.
    pub grid: Option<Grid>,
    /// A block is being typed.
    pub held: bool,
    /// When a frame is due though nothing changed: a stall or the next
    /// entrance step, on the clock `now` is on.
    pub next: Option<Duration>,
}

/// Where a row of the shown grid comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    /// A row of the agent's grid.
    Live(u16),
    /// A row of the snapshot.
    Kept(u16),
    /// Neither: blank on the page.
    Page,
}

/// A block being typed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Growing {
    /// Its card id; empty while its first token is typed.
    id: String,
    /// Its last whole row, from 1; 0 for none.
    typed: u16,
    /// What its last row reads: any other is growth.
    end: u64,
    /// That with the blanks at its end left off: a width alone changes
    /// none of it.
    text: u64,
    /// It ends in half a token or half a fence, which nothing but typing
    /// leaves.
    half: bool,
    /// Its last row is in: when it is revealed.
    whole: Option<Duration>,
    /// The grid rows it takes, fences and half-typed rows with it.
    from: u16,
    to: u16,
    /// All its rows, typed or not, as its tokens tell; 0 while unknown.
    total: u16,
}

/// What a row reads, as a [`Growing`] keeps it.
fn hashed(text: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    text.hash(&mut hash);
    hash.finish()
}

impl Growing {
    /// Blank rows, as a block that has no row yet.
    fn space(from: u16, to: u16) -> Self {
        Self {
            id: String::new(),
            typed: 0,
            end: 0,
            text: 0,
            half: false,
            whole: None,
            from,
            to,
            total: 0,
        }
    }
}

/// How a held grid differs from the snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Fit {
    /// Rows at the top that stay where they are: a pinned header.
    head: u16,
    /// Rows the conversation above the block has moved up.
    up: u16,
    /// Rows above the block that are the snapshot's own.
    above: usize,
    /// The first row below the block that stays where it is.
    foot: u16,
    /// Rows that what stands between the block and `foot` has moved down.
    down: u16,
    /// Rows it has moved up instead: blank rows the agent opened under the
    /// block and took back, as its rows came.
    rise: u16,
    /// Rows the conversation above the block has moved down: the same over
    /// it, when nothing under it has moved down.
    sink: u16,
    /// The conversation moved down so, but over a line where the block now
    /// is that went: it shows where the agent has it, the block's rows
    /// blank, with no row of it twice.
    went: bool,
    /// A row from `foot` on stands where it stood: the view ends there. In
    /// a bare stream nothing under the block does, and `foot` is only the
    /// block's own end.
    stands: bool,
    /// The first row from `foot` on that holds text where it held text: the
    /// harness's own under the conversation, as a box pinned to the foot or
    /// a working line whose spinner turns in its place; the screen's rows
    /// when there is none. Blank rows between the block and it are the
    /// view's still.
    floor: u16,
}

/// The conversation held still.
#[derive(Debug)]
struct Still {
    id: String,
    typed: u16,
    end: u64,
    /// Half a token or fence was seen.
    half: bool,
    /// When the hold began, and when the block last grew.
    began: Duration,
    grew: Duration,
    /// Its furthest whole row, and when it came: a block as tall as the
    /// view stalls when no row past it has come for [`STALL`]. A row it
    /// had already, typed again or back in view, is no growth.
    furthest: u16,
    rose: Duration,
    /// The person asked for a stop at this time.
    stop: Option<Duration>,
    /// Its most rows in view, and since when there are fewer.
    peak: u16,
    fewer: Option<Duration>,
    /// The person has wheeled the agent's view in this hold: it shows as
    /// the agent has it from then on.
    wheeled: bool,
    /// The window changed size: fewer rows are no wheel.
    resized: bool,
    /// Whether the agent may be drawing its screen for a new size.
    drawing: Drawing,
    /// After a resize, the rows kept at the top of the screen made again,
    /// found once the agent has drawn for the new size.
    pin: Option<u16>,
    /// The agent's rows over the block, up to [`TOP`], as the last look
    /// before the resize had them, or since the agent drew for the new size.
    top: Vec<Vec<char>>,
    /// The rows the held screen last made again kept at its top.
    made: u16,
    /// Its card, once its block was in view.
    card: Option<CardId>,
    /// The line right under the block that is the agent's new text, by its
    /// key, and since when.
    under: Option<(u64, Duration)>,
    /// Since when text stands under the block that the agent drew in this
    /// hold: a question, as like as not, and a key of the person's answers
    /// it ([`Still::ask`]).
    asked: Option<Duration>,
    /// Since when the block is whole, what stood under it then, and since
    /// when.
    whole: Option<(Duration, u64, Duration)>,
    /// When the agent last showed its turn going on while the block settled.
    working: Option<Duration>,
    /// The fit of the last held grid, and how many rows the block had.
    fit: Fit,
    rows: u16,
    /// When the hold ends, as the last held grid had it.
    until: Option<Duration>,
    /// The screen row the last held grid showed the agent's box on.
    shown: Option<u16>,
}

/// Whether the agent may be drawing its screen for the window's new size
/// while a block is held ([`Scene::redrawn`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawing {
    /// The hold has not looked since the window changed size: how wide it
    /// was before, where that is known.
    Sized(Option<u16>),
    /// The block as the last look had it: its rows, half a row and its last
    /// row's text (a width alone changes none of it); [`REDRAW`] after the
    /// first look at the new size, before which its growth may be the
    /// agent's old screen's; whether the agent was on its alternate screen
    /// at that first look; and whether the window's width changed.
    As((u16, bool, u64), Duration, bool, bool),
    /// The block has changed since, or the window never changed size.
    Done,
}

/// A block the person wheeled in its hold ([`Still::wheel`]): the agent's
/// view may keep its last rows out of view after its turn is over.
#[derive(Debug)]
struct Wheeled {
    id: String,
    /// The agent has shown its turn going on since.
    busy: bool,
    /// Since when it has not, after it did.
    idle: Option<Duration>,
}

/// What a hold's rows in view tell of the person's wheel ([`Still::wheel`]).
struct Wheel {
    /// When fewer rows will have been missing long enough to be a wheel.
    due: Option<Duration>,
    /// The agent's view is wheeled: it shows as the agent has it.
    scrolled: bool,
    /// It was so at the last frame already.
    was: bool,
    /// After a resize, when fewer rows end the hold: they are the window's.
    shrunk: Option<Duration>,
}

impl Still {
    /// Whether the place of `g`, on a screen `rows` high, would be the
    /// conversation's whole view, as the last held grid has it: it opens at
    /// the view's top, or it is as tall as the view.
    fn fills(&self, g: &Growing, rows: u16) -> bool {
        g.from <= self.fit.head || self.tall(g, rows)
    }

    /// Whether all of `g`'s rows, as its tokens tell, are as many as the
    /// conversation's view on a screen `rows` high, as the last held grid
    /// has it: the rows from those pinned at the top to the first row under
    /// the block that stands still, or to the screen's foot when nothing
    /// under it does, as in a bare stream: the harness's first row there
    /// ([`Fit::floor`]). Blank rows between the block and it are the view's,
    /// but for the last: the blank row a harness keeps over its own, as it
    /// does when the conversation fills the view.
    fn tall(&self, g: &Growing, rows: u16) -> bool {
        let fit = &self.fit;
        let view = if fit.stands && fit.floor > fit.head {
            fit.floor - fit.head - u16::from(fit.floor > fit.foot)
        } else {
            rows.saturating_sub(fit.head)
        };
        g.total >= view
    }

    /// The rows above the block the hold keeps: the agent's pinned top rows
    /// after a resize stay there, and the page opens under them.
    fn hold_head(&self, grid: &Grid, fit: &mut Fit) -> u16 {
        if let Some(pin) = self.pin
            && grid.alternate
        {
            // The rows a resize's screen opened under what is pinned at
            // its top stay the page: what the agent shows there is not
            // the conversation they stood for.
            fit.head = fit.head.min(pin);
        }
        // The block's rows open under what a resize's screen kept at its top.
        if grid.alternate {
            self.made.max(fit.head)
        } else {
            fit.head
        }
    }

    /// Takes in `g` as typed at `now`: any change to its rows in view or to
    /// what its last row reads is a change of the block ([`Still::grew`]);
    /// only a row past its furthest is growth ([`Still::rose`]).
    fn seen(&mut self, g: &Growing, now: Duration) {
        if self.id != g.id || self.typed != g.typed || self.end != g.end {
            if self.id != g.id {
                self.furthest = 0;
            }
            (self.id, self.typed, self.end) = (g.id.clone(), g.typed, g.end);
            self.grew = now;
            self.under = None;
        }
        if g.typed > self.furthest {
            (self.furthest, self.rose) = (g.typed, now);
        }
    }

    /// When the hold of `g` ends unless its last row comes first, and
    /// whether the block is as tall as the view: past [`MOST`] while its
    /// rows keep coming, [`LONGEST`] at most; a block as tall as the view
    /// until no row past its furthest has come for [`STALL`], as its place
    /// would be a blank screen and, as far as it is typed, it would come a
    /// row at a time. Its last row rewritten, or fewer rows in view, is no
    /// growth: such a hold lasts its rows' count of stalls at most.
    fn end(&self, g: &Growing, rows: u16) -> (Duration, bool) {
        if self.tall(g, rows) {
            return (self.rose + STALL, true);
        }
        let most = (self.grew + STEADY).clamp(self.began + MOST, self.began + LONGEST);
        (most, false)
    }

    /// Takes in what stands under the block at `now`, `from` the first row
    /// under it: the line right under it that is the agent's new text
    /// ([`Still::under`]), and whether the hold is asked. It is when a row
    /// from `from` down holds text the snapshot has nowhere, by its key or
    /// its first word: the agent drew it in this hold, and a spinner that
    /// turns, a number that counts, or the person's line as the agent's
    /// box echoes it, as it is (`line`) or as it `was` before, is none.
    /// The snapshot holds new text from its second frame on, so the mark
    /// stays for the rest of the hold.
    fn ask(
        &mut self,
        word: &Words,
        keys: (&Keys, &Keys),
        from: u16,
        (line, was): (&[char], &VecDeque<Vec<char>>),
        now: Duration,
    ) {
        self.under = match (self.under, keys.0.at(from)) {
            (Some((k, since)), Some(key)) if k == key => Some((k, since)),
            _ => keys.0.new_text(from, keys.1).map(|key| (key, now)),
        };
        let echo = |y: u16| word.echoes(y, line) || was.iter().any(|l| word.echoes(y, l));
        let new = |y: u16| keys.0.at(y).is_some() && !word.stood(keys, y, 0) && !echo(y);
        if self.asked.is_none() && (from..word.grid.rows).any(new) {
            self.asked = Some(now);
        }
    }

    /// When the person answered what the hold was asked: their `key`, at
    /// or after the text came. The person answers nothing that is not on
    /// screen, so the hold ends there.
    fn answered(&self, key: Option<Duration>) -> Option<Duration> {
        key.filter(|t| self.asked.is_some_and(|a| *t >= a))
    }

    /// The earliest of the ways the hold is given up before its length:
    /// the person's stop, the agent's line right under the block (`under`),
    /// or the person's answer (`answered`).
    fn given_up(
        &self,
        under: Option<(u64, Duration)>,
        answered: Option<Duration>,
    ) -> Option<Duration> {
        let ways = [
            self.stop.map(|t| t.max(self.grew) + INTERRUPTED),
            under.map(|(_, t)| t.max(self.grew) + TEXT_UNDER),
            answered,
        ];
        ways.into_iter().flatten().min()
    }

    /// The hold's block has `typed` rows in view at `now`. Fewer than it had
    /// for `SCROLLED`: the person wheels the agent's own view; a frame
    /// caught half drawn is not that. Fewer from at most `FOLLOWS` after
    /// the person's `wheel` went to the agent: that wheel, at once. Once
    /// wheeled, more rows in view need not be its end, as the block may
    /// grow under the view: it stays wheeled for the rest of the hold.
    fn wheel(&mut self, typed: u16, now: Duration, wheel: Option<Duration>) -> Wheel {
        self.peak = self.peak.max(typed);
        self.fewer = (typed < self.peak).then(|| self.fewer.unwrap_or(now));
        let wait = |t: Duration| if follows(wheel, t) { t } else { t + SCROLLED };
        let due = self.fewer.filter(|_| !self.resized).map(wait);
        let scrolled = self.wheeled || due.is_some_and(|t| now >= t);
        Wheel {
            due,
            scrolled,
            was: std::mem::replace(&mut self.wheeled, scrolled),
            shrunk: self.fewer.filter(|_| self.resized).map(|t| t + SCROLLED),
        }
    }
}

/// A card shown at its block's first row, where it will end.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // One thing each.
struct Ahead {
    id: String,
    card: CardId,
    /// `None` after a resize, to be made anew, and once it failed.
    plan: Option<Plan>,
    /// The plan failed: the card is laid out from the agent's own rows.
    loose: bool,
    /// Whether the conversation may go up for its rows to come.
    rise: Rise,
    /// Its last frame was a layout of ours, not cut in the agent's view.
    laid: bool,
    /// The most rows of it that were in view.
    peak: u16,
    /// The most of the block typed: its rows, and half a row under them;
    /// and what the last of them read there, its end's blanks left off.
    typed: (u16, bool),
    last: u64,
    /// What its last row in view read, since when it grew, and a stop asked
    /// for.
    end: u64,
    grew: Duration,
    stop: Option<Duration>,
    /// The block's top on the agent's grid at its last layout.
    top: i32,
    /// The layout it stood in when the window changed size.
    kept: Option<Kept>,
    /// The window changed size since the last look at the block.
    resized: bool,
    /// The first row of the agent's box when the window last changed size
    /// while it was shown, or at its first frame after a resize seen within
    /// [`REDRAW`] before it, where it was told: while the box stands there,
    /// the agent's screen is its old one ([`Scene::ahead_over`]).
    sized: Option<u16>,
    /// The screen row its last layout showed the agent's box on, when the
    /// room for the rows to come stood over it and put it lower than the
    /// agent has it ([`pinned`]).
    pin: Option<u16>,
    /// Until when the agent may be drawing its screen for a new size:
    /// [`REDRAW`] after the first look at a resize, one seen before the
    /// card's first frame included ([`Scene::sized_until`]). A resize cuts
    /// rows off, or brings them back where they stood, and types none; until
    /// then only rows past the most, or other text in the last of them, are
    /// growth.
    redraw: Duration,
    /// The agent's view of the block, where it could be told; never for a
    /// card in its own place.
    view: Option<View>,
    /// The agent has scrolled its view since: its own grid shows, the card
    /// cut in it, until the block ends.
    scrolled: bool,
    /// The window changed size under a kept layout of the card, and neither
    /// the person's wheel, nor a key, paste or mouse press of theirs
    /// ([`Scene::pressed`]), nor the agent's drawing for the new size has
    /// been told since: a view of the block first seen lower than typing
    /// puts it is that drawing, the lines over the block wrapped anew, and
    /// no scroll ([`Scene::show_ahead`]). A card cut at the resize stays
    /// cut.
    owed: bool,
    /// Whether the agent's box stands while the block takes its rows.
    stand: Stand,
}

/// Whether the agent's box under a block stands on its row while the block
/// is typed, as one the agent pins to the foot, or follows the text.
#[derive(Debug, Clone, Copy, Default)]
struct Stand {
    /// The block's top and the row under its rows on the agent's grid at
    /// the last look, and the row under the last with text there: the foot
    /// of the agent's box, where it is under `to`.
    top: i32,
    to: u16,
    foot: u16,
    /// The box stayed on its row when the block last took one, its first
    /// included, so a line typed under the block does not move it either.
    /// Not so before the block takes a row, nor where the box went down
    /// with it onto rows free under it: there it follows the text, as
    /// Claude Code's does.
    still: bool,
}

impl Stand {
    /// At a first look: nothing is told yet. With no row of a block typed,
    /// `to` is 0, and the block's first row is one it takes.
    fn at(grid: &Grid, top: i32, to: u16, edge: usize) -> Self {
        Self {
            top,
            to,
            foot: grid.rows - blank_up(grid, edge),
            still: false,
        }
    }

    /// A look at the block, its top on row `top` and the row under its rows
    /// `to`. Where the block took a row since the last look, further down
    /// or by the conversation going up, the box stayed or went with it.
    fn read(&mut self, grid: &Grid, top: i32, to: u16, edge: usize) {
        let was = std::mem::replace(self, Self::at(grid, top, to, edge));
        let took = to > was.to || top < was.top;
        let stayed = self.foot > to && self.foot == was.foot;
        self.still = if took { stayed } else { was.still };
    }
}

/// The agent's view of a block: its input box, the screen row of the
/// block's first row, the row under the block and the rows that stand
/// under it with it.
#[derive(Debug, Clone, Copy)]
struct View {
    region: region::Region,
    top: i32,
    below: u16,
    tail: u16,
}

/// The agent's view of `block`, the row under it `below`; `None` where it
/// cannot be told, as with a dialog or a list in the view.
fn view(grid: &Grid, block: &Block, below: u16) -> Option<View> {
    let region = region::region(grid).ok()?;
    let tail = region.tail(grid, below).ok()?;
    Some(View {
        region,
        top: top_of(block, block.y),
        below,
        tail,
    })
}

/// The first row of the agent's box on `grid`, at the foot or with blank
/// rows under it; `None` where none is told.
fn box_top(grid: &Grid) -> Option<u16> {
    match region::region(grid) {
        Ok(r) => Some(r.foot),
        Err(region::Refuse::Loose) => region::input(grid).map(|(top, _)| top),
        Err(_) => None,
    }
}

impl View {
    /// Whether `now`, over the same box, has the block lower than its rows
    /// typed since could have put it: typing moves a block up by the rows
    /// that no longer fit over the box, or leaves it where it is.
    fn scrolled(&self, now: &Self) -> bool {
        let rows = |v: &Self| i32::from(v.below) - v.top;
        let more = u16::try_from(rows(now) - rows(self)).unwrap_or(0);
        let last = self.below.saturating_sub(1);
        let (_, up) = self.region.grow(last, self.tail, more);
        now.region.foot == self.region.foot && now.top > self.top - i32::from(up)
    }
}

impl Ahead {
    /// Reads the agent's view of `block`, the row under it `below`. Lower
    /// over the same box than typing puts it, the view is scrolled. Once
    /// the block has grown under it, such a view has as many rows of it as
    /// before; no layout of ours is made of it, nor when the view is back
    /// at its end, which would move every row. A card in its own place
    /// lays out nothing ahead: it is left as it is.
    fn read_view(&mut self, grid: &Grid, block: &Block, below: u16) {
        if !self.scrolled
            && self.rise == Rise::Ahead
            && let Some(seen) = view(grid, block, below)
        {
            self.scrolled = self.view.is_some_and(|v| v.scrolled(&seen));
            self.view = Some(seen);
        }
    }

    /// The layout of a card no plan is shown for, its rows to come where it
    /// may `rise` for them ([`loose`]); `None` once that would move a notice
    /// of the agent's from the line the agent drew it over, on this frame or
    /// any before: the card then grows with its typed rows alone, over the
    /// agent's own screen, and is not given the room again.
    fn loose_layout(
        &mut self,
        grid: &Grid,
        block: &Block,
        edge: usize,
    ) -> Option<(Grid, Vec<Option<u16>>)> {
        if self.rise == Rise::Typed {
            return None;
        }
        let layout = loose(grid, block, edge, self.rise);
        if moves_notice(grid, &layout.1, edge) {
            self.rise = Rise::Typed;
            return None;
        }
        Some(layout)
    }
}

/// A size change of the window that a card not yet shown is to know of: its
/// first frame takes it ([`Scene::sized_until`]).
#[derive(Debug, Clone, Copy)]
enum Sized {
    /// Told of, and not looked at yet.
    Told,
    /// Until when the agent may be drawing its screen for the new size:
    /// [`REDRAW`] after the first look at it.
    Until(Duration),
}

/// Whether the conversation over a card goes up for the rows still to come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rise {
    /// Ahead of the agent, as a plan of the block's end told it.
    Ahead,
    /// Only with the agent's own scroll: no plan foretold where the block
    /// ends, as for a card shown in its own place from its first frame.
    WithAgent,
    /// Not at all: the room for its rows to come would move a notice of the
    /// agent's, so the card grows with its typed rows alone from then on.
    Typed,
}

/// The last layout of a card shown ahead when the window changed size: shown
/// at the new size until the agent's screen is drawn for it.
#[derive(Debug)]
struct Kept {
    grid: Grid,
    order: Vec<Option<u16>>,
    /// Columns still copied from the original layout. After another resize,
    /// `grid` may include padding from [`fitted`] that [`kept_pin`] must skip.
    cols: u16,
    /// Since when it is shown at the new size.
    since: Option<Duration>,
    /// The agent's box was told at the foot of its screen before: until it
    /// is at the new size's, the agent's screen is its old one.
    boxed: bool,
    /// The row the kept layout shows the agent's box on, read at the first
    /// look at the new size; `None` when it shows none. The agent's box at
    /// the foot on another row, or with the layout showing none, is its
    /// screen drawn for the new size, even when that first look already saw
    /// it.
    foot: Option<u16>,
}

impl Kept {
    /// Whether `grid` is the agent's old screen ([`Scene::keep_place`]): its
    /// box cut off at the foot or following the text, or, in a window grown
    /// by fewer rows than may stand under a box, still on the row it stood on
    /// at the resize (`sized`) over the rows the window grew by, blank. And
    /// whether it is its screen drawn for the new size: its box at the foot
    /// on another row than the kept layout shows it.
    fn read(&self, grid: &Grid, sized: Option<u16>) -> (bool, bool) {
        let at = region::region(grid);
        let foot = at.as_ref().ok().map(|r| r.foot);
        let stood = foot.is_some_and(|f| sized == Some(f))
            && grid.rows > self.grid.rows
            && (self.grid.rows..grid.rows).all(|y| blank(grid.row(y)));
        let old = self.boxed
            && (stood || matches!(at, Err(region::Refuse::NoFoot | region::Refuse::Loose)));
        (old, foot.is_some() && foot != self.foot)
    }
}

/// A block shown ahead that has just ended, while the lines the agent adds
/// under it settle.
#[derive(Debug)]
struct Tail {
    id: String,
    since: Duration,
    /// What stood under it, and since when.
    mark: u64,
    at: Duration,
    /// Its card was shown ahead ([`Rise::Ahead`]), the window changed size
    /// while it was ([`Ahead::sized`]), however long before the block ended,
    /// and the agent's screen was still its old one there: the agent may
    /// draw its screen for the new size while the lines settle, its box on
    /// another row. A screen the agent drew for the new size before the
    /// block ended, its box on another row than at the resize, is not
    /// marked, blank rows under the box or not: over a box pinned to the
    /// foot, the settle keeps it on its row; over a box that follows the
    /// text, as Codex's on a screen that is not full, or Claude Code's, each
    /// line under the block moves the box. A card in its own place is
    /// marked only over a box that stays on its row ([`Stand::still`]), as
    /// one the agent pins to the foot, when its block ends within
    /// [`REDRAW`] of the first look after a resize ([`Ahead::redraw`]): over
    /// a box that follows the text, as Claude Code's, each line under the
    /// block moves the box on a screen already drawn for the new size.
    sized: bool,
}

/// The room a card shown in its own place kept for its rows to come, after
/// its block stopped short of them: the person's Escape, or the agent's
/// stall. The agent's box stays on the row the room put it on, and the
/// agent's own lines take the room as they come ([`Scene::keep_room`]).
#[derive(Debug)]
struct Room {
    id: String,
    /// The screen row the box's first row stands on.
    pin: u16,
    /// Whether it is on the alternate screen.
    alternate: bool,
    /// The blank rows under the agent's box when the block stalled, the row
    /// the agent had the box on, and what its box's rows from there down read
    /// ([`read_from`]), where a layout kept at a resize showed the box lower
    /// than those rows let it go (a shrink cut it at the screen's foot):
    /// while the agent's screen is that one, its box on that row with as
    /// many blank rows under it and the same text in its box's rows, the box
    /// stays there, cut as it stood. A key the agent echoes in its input row
    /// changes that text, so the box moves to where the agent has it, its
    /// input row in view; a row it turns by itself under the box does not.
    under: Option<(u16, u16, u64)>,
}

/// The agent's box a hold the clock ended showed higher than the agent has
/// it: its rows stay where the hold showed it.
#[derive(Debug)]
struct Stays {
    /// The screen row the hold showed the box's first row on, over `foot`.
    pin: u16,
    /// The box's first row on the agent's grid at the hold's end.
    foot: u16,
    /// The grid's rows then, and what the box's rows read.
    rows: u16,
    read: u64,
}

/// A card's entrance.
#[derive(Debug)]
struct Entering {
    card: CardId,
    since: Duration,
    /// Its own clock: see [`Clock`].
    clock: Clock,
    /// How much later than `since` its first frame reached the terminal.
    late: Duration,
    /// The pick of [`step_at`] shown last, 0 for the first showing.
    shown: u8,
    /// How far its frames after the first were put back, each time a step
    /// came so late that the clock would have gone past one that must show
    /// ([`Scene::keep_pace`]).
    behind: Duration,
    /// The grid row of the copy that enters, and of its card's first row:
    /// text over it may part it in pieces.
    y: u16,
    top: i32,
}

impl Entering {
    /// What [`step_at`] counts its frames from: its first showing, the
    /// frames after it put back by [`Entering::behind`], and how late that
    /// first showing reached the terminal.
    fn times(&self) -> (Duration, Duration) {
        (self.since + self.behind, self.late)
    }
}

/// One entrance's clock.
#[derive(Debug, Clone, Copy)]
struct Clock {
    /// Engine frames, the settled one included.
    frames: u8,
    /// From the reveal to the settled card.
    lasts: Duration,
    /// The most of its moving frames shown.
    picks: u8,
    /// 1, or every this many: an entrance drawn at 60 fps that plays main's
    /// frames, every third (ADR-104).
    stride: u8,
}

/// One snapshot of the last grid before a block began, and one entrance
/// clock per card.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // One thing set each.
pub struct Scene {
    /// [`SETTLE`].
    settle: (Duration, Duration),
    /// Engine frames, the settled one included; under 3 for no entrance.
    frames: u8,
    /// From the reveal to the settled card.
    lasts: Duration,
    /// Most of them shown.
    picks: u8,
    /// Between two engine frames.
    frame: Duration,
    /// Between two of main's frames (ADR-030).
    main: Duration,
    /// Engine frames drawn to each of main's (ADR-104).
    split: u8,
    /// Cards with pictures not yet in the terminal.
    unready: Vec<CardId>,
    /// Cards whose entrance has a length of its own, a dashboard's: their
    /// engine frames, the settled one included.
    own: VecDeque<(CardId, u8)>,
    /// The snapshot: the last grid shown, live or held.
    before: Option<Grid>,
    /// The size of the last grid arranged live, until a resize: what a look
    /// checks its own size against, for a resize it is not told of. Not the
    /// snapshot's, which a card shown ahead may leave unset.
    size: Option<(u16, u16)>,
    /// Its rows' keys left of this column, when they are known.
    keys: Option<(usize, Keys)>,
    still: Option<Still>,
    /// Whether cards are shown at their block's first row.
    when: When,
    ahead: Option<Ahead>,
    /// The window's last size change, for the card that first shows after
    /// it: a block typed on the agent's old screen settles as one whose
    /// card was up at the resize.
    sized: Option<Sized>,
    /// How wide the window was before its last size change, as the last
    /// grid shown or arranged live had it: resizes no look saw between are
    /// one change.
    wide: Option<u16>,
    /// Where the agent's box stood at the last look, under the block being
    /// typed or with none ([`Scene::stand`]): a card's first frame goes on
    /// from there, as its block may take no row after it.
    stood: Stand,
    tail: Option<Tail>,
    room: Option<Room>,
    /// The agent's box a hold the clock ended showed higher.
    stays: Option<Stays>,
    /// Cards whose block has not been seen.
    expected: VecDeque<CardId>,
    /// Whether a card's place is made when its tool returns (ADR-238).
    ahead_on: bool,
    /// Whether a due card waits for its block's first row on the agent's
    /// screen before its place is made: the words over the block are in
    /// place then, so the card shows in reading order (ADR-246).
    read_first: bool,
    /// Cards whose tool returned and whose block is not yet whole, in the
    /// order their tools returned, each with its place made ahead under the
    /// one before it; with the lines each stands under since the agent's
    /// turn ended with no block, and since when; and whether its block's
    /// rows have been on the agent's screen.
    dues: VecDeque<DueCard>,
    /// The agent's row under each row of the grid made ahead; empty when
    /// the agent's own grid was arranged.
    made: Vec<Option<u16>>,
    /// Grids made ahead before, their cells to make the next in.
    spare: Vec<Grid>,
    /// The grids made ahead in the last frame, in turn, the one it showed
    /// last ([`Scene::shown_ahead`]).
    last_made: Vec<MadeRead>,
    /// How the grid [`Scene::ahead`] gave last was made, till it comes
    /// back ([`Scene::shown_ahead`]).
    shown_made: Option<(Vec<made_ahead::From>, made_ahead::Drawn)>,
    /// The agent's grid as the last place made ahead read it.
    seen: Option<Seen>,
    /// The agent's own grid of the frame before, where that frame showed a
    /// grid made ahead and this one shows the agent's.
    unmade: Option<Grid>,
    /// What a hold laid out when the window was resized under it, for the
    /// hold to go on from while the agent's screen is its old one.
    resize_held: Option<Grid>,
    /// How this agent lays a block out, from its last block seen.
    lay: Option<Lay>,
    /// Cards whose place could not be made ahead, already in the trace.
    ahead_refused: VecDeque<CardId>,
    /// The line the conversation ended with when a place was last made
    /// with the agent's view at its end.
    at_end: Option<Anchor>,
    /// The person wheeled the agent's view, and since then neither has the
    /// line [`Scene::at_end`] names been on it again, nor has the view's
    /// end moved but with a wheel.
    ahead_wheeled: bool,
    /// The line the agent's view ended with on the frame before.
    view_end: Option<Anchor>,
    /// The row of the agent's box and the screen's size on the frame
    /// before: a view's end that moves with its box, as the person's text
    /// wraps, is not one the agent wrote at.
    view_box: Option<(Option<u16>, u16, u16)>,
    /// The agent marks its view off the conversation's end on its own
    /// screen (`OpenCode`'s "Jump to latest ↓", [`made_ahead::view_mark`]):
    /// seen once, the mark alone tells whether the view is off the end.
    view_marks: bool,
    /// The agent's mark of its view stood on the last frame that told.
    view_marked: bool,
    /// When the view is told again with no frame of the agent's: a mark
    /// gone within [`FOLLOWS`] of the person's key or wheel.
    view_wake: Option<Duration>,
    /// Since when rows that are only blank are held back.
    opening: Option<Duration>,
    /// A plan not yet borne out by the block's growth: its id, and the rows
    /// it was made at.
    trial: Option<(String, u16, Plan)>,
    /// The block that cannot be.
    refused: Option<String>,
    entering: Vec<Entering>,
    /// Ids of blocks shown whole, oldest first.
    done: VecDeque<String>,
    /// Those of which two copies were whole at once.
    twice: VecDeque<String>,
    /// Ids of blocks given up with rows missing, until they are whole.
    cut: VecDeque<String>,
    /// Ids of blocks held for as long as may be: blank until whole.
    reserved: VecDeque<String>,
    /// Cards whose entrance has played or never will.
    entered: VecDeque<CardId>,
    /// A first token that never came was given up, and still stands.
    stuck: bool,
    /// Each shown row's row of the agent's grid; empty when they are the
    /// same.
    order: Vec<Option<u16>>,
    /// The block not to draw: it is being typed, in view as the agent has it.
    hidden: Option<String>,
    /// When the person last pressed a key, pasted or clicked: no settle
    /// that began by then goes on.
    touched: Option<Duration>,
    /// When the person's wheel last went to the agent.
    wheel: Option<Duration>,
    /// The line the person types for the agent, which its box echoes
    /// ([`Scene::sent`]).
    line: Vec<char>,
    /// The line as it stood before the last edits that took text off it,
    /// the newest last: the agent's box may still show it.
    was: VecDeque<Vec<char>>,
    /// The last block the person wheeled in its hold.
    wheeled: Option<Wheeled>,
    /// The last frame held lines under a block that has just ended, or a
    /// block under which the agent drew text in its hold.
    settles: bool,
    /// The person's key ended a hold in this frame: they act on the screen
    /// as it stands, and no block open on it is held after.
    keyed: bool,
    /// The last arrangement was a held grid: the snapshot is what it shows.
    standing: bool,
    /// Until when the agent may be drawing its screen for the window's last
    /// size: [`REDRAW`] after the first look at it. A hold begun before then
    /// is one the window changed size in ([`Scene::begin`]). `None` before
    /// the first resize.
    redraw: Option<Duration>,
    /// Each step writes a whole picture, as on foot: a step later than the
    /// whole entrance is no loop away but a busy host's ([`Scene::keep_pace`]).
    whole_steps: bool,
    /// The session was suspended since the last arrangement.
    suspended: bool,
    /// How far Tiles' own view of the grid just arranged is scrolled up.
    up: u16,
    /// The block the agent is typing at the end of its own screen while
    /// the view is up.
    typing: Option<String>,
    /// The blocks on the agent's own screen while the view is up.
    live: Vec<String>,
    /// Where the agent's screen last had each block's top, by the piece of
    /// it being typed. A piece of one or two rows at or over the screen's
    /// foot whose block was seen higher, with none of it over that piece,
    /// is a row of the old screen that a resize left there after the block
    /// went up and away: what [`Scene::left`] holds.
    tops: VecDeque<(String, i32)>,
    /// The pieces of the grid just arranged that are such rows, by id and
    /// top: no card is drawn on them, and none is typed.
    left: Vec<(String, i32)>,
    notes: Vec<&'static str>,
    /// The blocks first seen whole with their card since
    /// [`Scene::wholes`] was last asked.
    wholes: Vec<String>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            settle: SETTLE,
            frames: 0,
            lasts: Duration::ZERO,
            picks: 0,
            frame: Duration::ZERO,
            main: Duration::ZERO,
            split: 1,
            unready: Vec::new(),
            own: VecDeque::new(),
            before: None,
            size: None,
            keys: None,
            still: None,
            when: When::Never,
            ahead: None,
            sized: None,
            wide: None,
            stood: Stand::default(),
            tail: None,
            room: None,
            stays: None,
            expected: VecDeque::new(),
            ahead_on: false,
            read_first: false,
            dues: VecDeque::new(),
            made: Vec::new(),
            spare: Vec::new(),
            last_made: Vec::new(),
            shown_made: None,
            seen: None,
            unmade: None,
            resize_held: None,
            lay: None,
            ahead_refused: VecDeque::new(),
            at_end: None,
            ahead_wheeled: false,
            view_end: None,
            view_box: None,
            view_marks: false,
            view_marked: false,
            view_wake: None,
            opening: None,
            trial: None,
            refused: None,
            entering: Vec::new(),
            done: VecDeque::new(),
            twice: VecDeque::new(),
            cut: VecDeque::new(),
            reserved: VecDeque::new(),
            entered: VecDeque::new(),
            stuck: false,
            order: Vec::new(),
            hidden: None,
            touched: None,
            wheel: None,
            line: Vec::new(),
            was: VecDeque::new(),
            wheeled: None,
            settles: false,
            keyed: false,
            standing: false,
            redraw: None,
            whole_steps: false,
            suspended: false,
            up: 0,
            typing: None,
            live: Vec::new(),
            tops: VecDeque::new(),
            left: Vec::new(),
            notes: Vec::new(),
            wholes: Vec::new(),
        }
    }
}

impl Scene {
    /// Cards enter by `frames` (the engine's frame count, the settled one
    /// included, and milliseconds between two; `None` for off), in at most
    /// `sink_steps` steps. Once at the start.
    pub fn entrance(&mut self, frames: Option<(u16, u16)>, sink_steps: u8) {
        let (count, ms) = frames.unwrap_or_default();
        self.frames = u8::try_from(count).unwrap_or(u8::MAX);
        // Main's clock (ADR-030): each moving frame has its own `ms`, the
        // first at the reveal, the settled card after the last.
        self.main = Duration::from_millis(u64::from(ms));
        self.frame = self.main / u32::from(self.split);
        self.lasts = self.frame * u32::from(self.frames.saturating_sub(2));
        // Frame 0 is blank and the last is the settled card.
        self.picks = sink_steps.min(self.frames.saturating_sub(2));
    }

    /// The engine's frames are drawn `split` to each of main's (ADR-104),
    /// `frames` of [`Scene::entrance`] counting them all: 3 for 60 fps. Once
    /// at the start, after [`Scene::entrance`].
    pub fn paced(&mut self, split: u8) {
        self.split = split.max(1);
        self.frame = self.main / u32::from(self.split);
        self.lasts = self.frame * u32::from(self.frames.saturating_sub(2));
    }

    /// The cards with a picture still on its way: one revealed now plays
    /// main's frames, which went first, and not the ones between (ADR-104).
    pub fn unready(&mut self, cards: &[CardId]) {
        self.unready.clear();
        self.unready.extend_from_slice(cards);
    }

    /// Card `card`'s entrance has `frames` engine frames of its own, the
    /// settled one included: a dashboard's is longer than one card's, its
    /// cards staggered, and main plays every one of them (ADR-030). `None`
    /// for the session's.
    pub fn frames_of(&mut self, card: CardId, frames: Option<u16>) {
        self.own.retain(|(c, _)| *c != card);
        if let Some(n) = frames {
            if self.own.len() >= REMEMBERED {
                self.own.pop_front();
            }
            let n = u8::try_from(n).unwrap_or(u8::MAX);
            self.own.push_back((card, n));
        }
    }

    /// Card `card`'s entrance clock. A sink that plays every engine frame
    /// plays a card's own count on main's clock; one that picks a few of
    /// them, the session's. Drawn at 60 fps, a card whose pictures are not
    /// all in the terminal plays main's frames at main's times (ADR-104).
    fn clock(&self, card: CardId) -> Clock {
        let session = Clock {
            frames: self.frames,
            lasts: self.lasts,
            picks: self.picks,
            stride: 1,
        };
        let every = self.picks > 0 && self.picks == self.frames.saturating_sub(2);
        let own = self.own.iter().find(|(c, _)| *c == card).map(|(_, n)| *n);
        let clock = match own {
            Some(n) if every => {
                let moving = n.saturating_sub(2).min(u8::MAX - 2);
                Clock {
                    frames: moving + 2,
                    lasts: self.frame * u32::from(moving),
                    picks: moving,
                    stride: 1,
                }
            }
            _ => session,
        };
        if self.split < 2 || !every || !self.unready.contains(&card) {
            return clock;
        }
        // Main's moving frames are every `split`-th of the engine's.
        let mains = (clock.frames.saturating_sub(1) / self.split).saturating_sub(1);
        Clock {
            lasts: self.main * u32::from(mains),
            picks: mains,
            stride: self.split,
            ..clock
        }
    }

    /// The frame made at `made` reached the terminal by `at`. Main's clock
    /// counts from a card's first showing (ADR-030): an entrance that frame
    /// began shows its moving frames from `at`, so its first has its whole
    /// time, and its settled card, as large a write as the reveal, is made
    /// as early as the reveal landed late. Less than one frame's time. The
    /// next step's due time before and after.
    pub fn landed(&mut self, made: Duration, at: Duration) -> (Option<Duration>, Option<Duration>) {
        let before = self.step_due(made);
        for e in &mut self.entering {
            let Clock { lasts, picks, .. } = e.clock;
            if e.since != made || picks == 0 {
                continue;
            }
            let late = at.saturating_sub(made);
            // Up to main's frame late (ADR-030), at 60 fps too: a reveal
            // that lands later than a sixtieth still shows its first frame
            // for a sixtieth (ADR-104).
            let most = self.main.max(lasts / u32::from(picks));
            e.late = late.min(most.saturating_sub(Duration::from_millis(1)));
        }
        (before, self.step_due(made))
    }

    /// The frame made at `made`, which wrote a step's picture or the
    /// reveal's of each of `wrote`, each a whole picture, was held from
    /// `from` until `until`, in its making or until its write landed. The
    /// terminal showed the step before until then: the entrances of
    /// `wrote` wait as long, the settled card too. Any other entrance begun
    /// by then, whose step the terminal showed all along, waits only as far
    /// as the hold ran past its next step, however far that is, and an
    /// `owed` card's not at all, which waits from `made` ([`Scene::wait`]).
    /// A late step is no loop away ([`Scene::keep_pace`]). The next step's
    /// due time before and after.
    pub fn stalled(
        &mut self,
        made: Duration,
        (from, until): (Duration, Duration),
        wrote: &[CardId],
        owed: &[CardId],
    ) -> (Option<Duration>, Option<Duration>) {
        let before = self.step_due(made);
        for e in &mut self.entering {
            if e.since > made || e.clock.picks == 0 || owed.contains(&e.card) {
                continue;
            }
            e.behind += if wrote.contains(&e.card) {
                until.saturating_sub(from)
            } else {
                let next = e.shown.saturating_add(1).min(e.clock.picks);
                until.saturating_sub(due_at(e.clock, next, e.times()))
            };
        }
        (before, self.step_due(made))
    }

    /// Each step writes a whole picture, as the reveal does, when `whole`
    /// ([`super::types::BandSink::whole_late`]). Once at the start.
    pub fn whole_steps(&mut self, whole: bool) {
        self.whole_steps = whole;
    }

    /// The session was suspended: the terminal was the shell's, and the
    /// next frame goes on by the clock ([`Scene::keep_pace`]).
    pub fn suspend(&mut self) {
        self.suspended = true;
    }

    /// Whether card `card` is entering: a picture of it is a step's, or
    /// the reveal's.
    #[must_use]
    pub fn entering(&self, card: CardId) -> bool {
        self.entering.iter().any(|e| e.card == card)
    }

    /// Card `card`'s picture is not on screen though its frames show it: a
    /// sink whose pictures are made away from the loop writes it once made
    /// (ADR-144). Its entrance waits `late` more, the settled card too.
    pub fn wait(&mut self, card: CardId, late: Duration) {
        self.note("picture: owed, the frame's text went first");
        for e in self.entering.iter_mut().filter(|e| e.card == card) {
            e.behind += late;
        }
    }

    /// When a card is shown whole at its block's first row, where it will
    /// end, if that can be told; else a block is held. Never at first.
    pub fn early(&mut self, when: When) {
        self.when = when;
    }

    /// The block the agent is typing at the end of its own screen, its last
    /// row not yet written, while the view is up; `None` for none. `live`
    /// are the blocks on that screen.
    pub fn typing(&mut self, id: Option<String>, live: &[String]) {
        self.typing = id;
        self.live.clear();
        self.live.extend_from_slice(live);
    }

    /// The person pressed a key, pasted or clicked: the lines a settle holds
    /// show in the next frame, which goes before the key reaches the agent,
    /// and so does a held block under which the agent drew text in its hold,
    /// as far as it is typed.
    pub fn touched(&mut self, now: Duration) {
        self.touched = Some(now);
    }

    /// The person's `bytes` for the agent: the line they type, which the
    /// agent's box echoes under a held block, and which is no question
    /// ([`Words::echoes`]). Enter, Ctrl-C and Ctrl-U begin it anew, a
    /// backspace takes its last character off, and an escape sequence, as
    /// an arrow's, is none of it. The line as it stood before such an edit
    /// is kept a while ([`EDITS`]), for the box that has not drawn it yet.
    pub fn sent(&mut self, bytes: &[u8]) {
        let mut esc = None;
        for c in String::from_utf8_lossy(bytes).chars() {
            esc = match (esc, c) {
                (None, '\x1b') => Some(false),
                (Some(false), '[' | 'O') => Some(true),
                (Some(true), c) if !('@'..='~').contains(&c) => Some(true),
                (Some(_), _) => None,
                (None, '\r' | '\n' | '\x03' | '\x15' | '\x7f' | '\x08') => {
                    if !self.line.is_empty() {
                        if self.was.len() == EDITS {
                            self.was.pop_front();
                        }
                        self.was.push_back(self.line.clone());
                    }
                    if matches!(c, '\x7f' | '\x08') {
                        self.line.pop();
                    } else {
                        self.line.clear();
                    }
                    None
                }
                (None, c) => {
                    if !c.is_control() {
                        self.line.push(c);
                    }
                    None
                }
            };
        }
        let over = self.line.len().saturating_sub(LINE);
        self.line.drain(..over);
    }

    /// The person pressed a key, pasted, or pressed or dragged the mouse
    /// for the agent: like the wheel, any may scroll the agent's view, so a
    /// card shown ahead no longer waits for the agent's drawing for a new
    /// size. Pointer motion with no button, a focus report and a key's
    /// release are none of it.
    pub fn pressed(&mut self) {
        if let Some(a) = &mut self.ahead {
            a.owed = false;
        }
    }

    /// When the person last pressed a key, pasted or clicked. Their wheel,
    /// which goes to the agent as a report too, answers nothing: it moves
    /// the agent's view, and a held block shows as the agent has it
    /// ([`Still::wheel`]).
    fn key(&self) -> Option<Duration> {
        self.touched.filter(|t| self.wheel != Some(*t))
    }

    /// The person's wheel went to the agent, which has its own view: rows
    /// of a held block that go soon after are that wheel's, and the agent's
    /// view shows at once ([`FOLLOWS`]).
    pub fn wheel(&mut self, now: Duration) {
        self.wheel = Some(now);
        self.ahead_wheeled = true;
        if let Some(a) = &mut self.ahead {
            a.owed = false;
        }
    }

    /// The person wheeled the agent's view at `now`, its `grid` as it stood
    /// before the agent moved it, its conversation left of `edge`: the
    /// conversation's end then is the line a card stands under until the
    /// view is back. Frames with no card due and no wheel take no end
    /// ([`Scene::make_ahead`]); this takes it.
    pub fn wheel_over(&mut self, grid: &Grid, edge: u16, now: Duration) {
        if self.ahead_on && !self.ahead_wheeled {
            let end = made_ahead::end_of(grid, edge);
            self.view_end.clone_from(&end);
            self.at_end = end;
        }
        self.wheel(now);
    }

    /// Whether the last frame held lines under a block that has just ended
    /// ([`SETTLE`]), or a block under which the agent drew text in its hold,
    /// a question as like as not: one is drawn before a key goes to the
    /// agent.
    #[must_use]
    pub fn settles(&self) -> bool {
        self.settles
    }

    /// A card exists and its block has not been seen: the tool returned.
    pub fn expect(&mut self, card: CardId) {
        if !self.entered.contains(&card) {
            remember(&mut self.expected, card);
            if self.ahead_on && self.dues.iter().all(|(c, _, _)| *c != card) {
                if self.dues.len() >= REMEMBERED {
                    self.dues.pop_front();
                }
                self.dues.push_back((card, None, Typed::Not));
            }
        }
    }

    /// Whether a card's place is made when its tool returns, before its
    /// block is typed (ADR-238). Off at first.
    pub fn ahead_cards(&mut self, on: bool) {
        self.ahead_on = on;
        if !on {
            self.dues.clear();
        }
    }

    /// Whether a due card's place waits for its block's first row on the
    /// agent's screen, so that it shows once the words over the block are
    /// written and never moves as they land (ADR-246). Off at first: the
    /// place is made at the tool's return, as ADR-238 has it.
    pub fn reading_order(&mut self, on: bool) {
        self.read_first = on;
    }

    /// The grid to read in place of the agent's `grid`, whose conversation
    /// ends left of `edge`: the agent's rows as they will stand once the
    /// blocks of the cards whose tools returned are whole, their rows to
    /// come as tokens, each card's under the one before it in the order
    /// their tools returned (ADR-238). `None` for the agent's own: no card
    /// is due, or where the first will stand can not be told. `card` finds
    /// a card by its id as typed.
    pub fn make_ahead(
        &mut self,
        grid: &Grid,
        edge: u16,
        card: &mut dyn FnMut(&str) -> Option<Card>,
        now: Duration,
    ) -> Option<Grid> {
        self.ahead(grid, edge, card, now).grid
    }

    /// [`Scene::make_ahead`], with the read of the grid to show where it
    /// was made on the way: the agent's grid is read once, and each grid
    /// made from it only where its rows differ. The grid made is in cells
    /// of a frame before, given back with [`Scene::shown_ahead`].
    pub(super) fn ahead(
        &mut self,
        grid: &Grid,
        edge: u16,
        card: &mut dyn FnMut(&str) -> Option<Card>,
        now: Duration,
    ) -> MadeAhead {
        self.made.clear();
        self.unmade = None;
        let none = MadeAhead {
            grid: None,
            read: None,
        };
        if !self.ahead_on {
            return none;
        }
        // No card due and the view not wheeled: nothing to follow, and no
        // cost on the frames of a session with no chart. A wheel takes the
        // conversation's end itself ([`Scene::wheel_over`]).
        if self.dues.is_empty() && !self.ahead_wheeled && !follows(self.wheel, now) {
            self.at_end = None;
            self.view_end = None;
            return none;
        }
        let wheeled = self.follow_end(grid, edge, now);
        if self.dues.is_empty() {
            return none;
        }
        let (read, said, same) = self.read_agent(grid, edge, card);
        let look = read.look();
        self.learn(grid, &look);
        let held = wheeled || grid.up > 0 || said.iter().any(|s| s.scrolled);
        let turn_over = !made_ahead::working(&said) && made_ahead::box_back(grid, edge);
        // The grids made in turn, the last made so far; and its rows.
        let mut chain: Vec<MadeRead> = Vec::new();
        let mut made_look = None;
        let mut after = None;
        let mut i = 0;
        while let Some((due, mut kept, _)) = self.dues.get(i).cloned() {
            let id = format!("{due:06x}");
            let Some(found) = card(&id) else {
                self.dues.remove(i);
                continue;
            };
            let due = Due {
                card: found.id,
                id,
                rows: found.rows,
            };
            let on = look
                .blocks
                .iter()
                .any(|b| b.card.is_some_and(|c| c.id == due.card));
            match self.off_with_its_rows(i, on, held, turn_over, now) {
                Some(true) => {
                    i += 1;
                    continue;
                }
                Some(false) => continue,
                None => {}
            }
            // A row made ahead says nothing; the agent's say what they did.
            let made_said: Vec<Says>;
            let (on, on_read, on_look, on_said) = match (chain.last(), &made_look) {
                (Some(m), Some(l)) => {
                    made_said = m.says(&said);
                    (&m.grid, &m.read, l, made_said.as_slice())
                }
                _ => (grid, &read, &look, said.as_slice()),
            };
            let near = Near {
                lay: self.lay,
                anchor: None,
                after,
                wheeled,
            };
            let (placed, anchored) =
                self.place_due(&mut kept, (on, on_look, on_said), edge, &due, near, now);
            match placed {
                Ok(Some(mut m)) => {
                    self.dues[i].1 = still_kept(m.ended.take(), kept, anchored, now);
                    after = m.end;
                    let before = chain.last().map(|c| c.under.as_slice());
                    let last = self.last_made.get(chain.len());
                    let next = read_made(m, (on, on_read, before), last, card);
                    made_look = Some(next.read.look());
                    chain.push(next);
                    i += 1;
                }
                Ok(None) | Err(Refuse::Gone) => {
                    self.dues.remove(i);
                }
                Err(Refuse::Away) => i += 1,
                Err(why) => {
                    if !self.ahead_refused.contains(&due.card) {
                        remember(&mut self.ahead_refused, due.card);
                        self.note(why.name());
                    }
                    break;
                }
            }
        }
        // A hold that begins as a card is dropped stands on the agent's own
        // screen of the frame before, not on the grid made for the card.
        if chain.is_empty()
            && !self.last_made.is_empty()
            && let Some(seen) = &self.seen
            && (seen.grid.rows, seen.grid.cols, seen.grid.alternate)
                == (grid.rows, grid.cols, grid.alternate)
        {
            self.unmade = Some(seen.grid.clone());
        }
        self.saw(grid, same);
        self.made_ahead(chain, read)
    }

    /// What [`Scene::ahead`] gives: the last grid of `chain`, the grids made
    /// in turn this frame, and its read; else none, and `read`, the agent's.
    fn made_ahead(&mut self, mut chain: Vec<MadeRead>, read: Read) -> MadeAhead {
        // The grids made in their turn the frame before have been read from.
        for was in std::mem::take(&mut self.last_made) {
            self.keep(was.grid);
        }
        let Some(MadeRead {
            grid: made,
            read: read_made,
            under: order,
            rows,
            drawn,
        }) = chain.pop()
        else {
            // The agent's own grid shows: it is read already, and given
            // back with the frame ([`Scene::shown_ahead`]).
            return MadeAhead {
                grid: None,
                read: Some(read),
            };
        };
        // The one shown comes back with the frame.
        self.last_made = chain;
        self.made = order;
        self.shown_made = Some((rows, drawn));
        if let Some(seen) = &mut self.seen {
            seen.read = Some(read);
        }
        MadeAhead {
            grid: Some(made),
            read: Some(read_made),
        }
    }

    /// The agent's `grid` read left of `edge`, and what each of its rows
    /// says: a row the same as in the grid of the frame before is not read
    /// again. The third value is which rows are the same, where only the
    /// changed rows are to be copied into the kept grid ([`Scene::saw`]),
    /// `None` where the whole grid is.
    fn read_agent(
        &mut self,
        grid: &Grid,
        edge: u16,
        card: &mut dyn FnMut(&str) -> Option<Card>,
    ) -> (Read, Vec<Says>, Option<Vec<bool>>) {
        let mut seen = self.seen.take().unwrap_or_default();
        let before = seen.read.take().filter(|_| {
            (seen.edge, seen.grid.rows, seen.grid.cols) == (edge, grid.rows, grid.cols)
        });
        let same: Vec<bool> = (0..grid.rows)
            .map(|y| before.is_some() && seen.grid.row(y) == grid.row(y))
            .collect();
        let said: Vec<Says> = (0..grid.rows)
            .map(|y| match seen.said.get(usize::from(y)) {
                Some(s) if same[usize::from(y)] => *s,
                _ => made_ahead::says(grid, y, edge),
            })
            .collect();
        let rows: Vec<_> = same
            .iter()
            .zip(0..)
            .map(|(same, y)| before.as_ref().filter(|_| *same).map(|r| (r, y)))
            .collect();
        let read = Read::of_same(grid, edge, card, &rows);
        let same = (before.is_some() && seen.grid.cells.len() == grid.cells.len()).then_some(same);
        seen.edge = edge;
        seen.said.clone_from(&said);
        self.seen = Some(seen);
        (read, said, same)
    }

    /// Copies `grid` into the kept agent's grid: the rows whose `same` is
    /// false where `same` tells which are the same, or the whole grid; with
    /// no kept grid, nothing.
    fn saw(&mut self, grid: &Grid, same: Option<Vec<bool>>) {
        let Some(seen) = &mut self.seen else {
            return;
        };
        match same {
            Some(same) => {
                let cols = usize::from(grid.cols);
                for y in (0..grid.rows).filter(|y| !same[usize::from(*y)]) {
                    let at = usize::from(y) * cols;
                    seen.grid.cells[at..at + cols].copy_from_slice(grid.row(y));
                }
                made_ahead::fields(grid, &mut seen.grid);
            }
            None => made_ahead::copy(grid, &mut seen.grid),
        }
    }

    /// The grid [`Scene::ahead`] made that a frame showed, or none, and the
    /// read [`Scene::ahead`] gave of what it showed: the next frame's grid
    /// is made in its cells, and rows the same as its are not read again.
    pub(super) fn shown_ahead(&mut self, made: Option<Grid>, read: Read) {
        match made {
            Some(made) => {
                let (rows, drawn) = self.shown_made.take().unwrap_or_default();
                self.last_made.push(MadeRead {
                    grid: made,
                    read,
                    under: self.made.clone(),
                    rows,
                    drawn,
                });
            }
            None => {
                if let Some(seen) = &mut self.seen {
                    seen.read = Some(read);
                }
            }
        }
    }

    /// Takes back a grid [`Scene::ahead`] made, its cells for the next.
    fn keep(&mut self, grid: Grid) {
        if self.spare.len() < SPARE {
            self.spare.push(grid);
        }
    }

    /// The place made for `due` on `on`, read as `look` and `said`, and
    /// whether it stands under the line it is kept under (`kept`), as it
    /// does once it has stood so for [`TURN_IDLE`]. That line not found as
    /// it was but written on, the agent's turn went on: `kept` is dropped
    /// and the card follows the conversation's end again. Looked for only
    /// then, so a frame whose card stands under its line costs no more.
    fn place_due(
        &mut self,
        kept: &mut Option<(Anchor, Duration)>,
        (on, look, said): (&Grid, &Look, &[Says]),
        edge: u16,
        due: &Due,
        near: Near<'_>,
        now: Duration,
    ) -> (Result<Option<made_ahead::Made>, Refuse>, bool) {
        if let Some((anchor, _)) = kept.as_ref().filter(|(_, since)| now >= *since + TURN_IDLE) {
            let into = self.spare.pop().unwrap_or_default();
            let near = Near {
                anchor: Some(anchor),
                ..near
            };
            let made = made_ahead::make_in(on, (look, said), edge, due, near, into);
            let lost = matches!(made, Err(Refuse::Gone | Refuse::Away));
            if !lost || !made_ahead::written_on(on, edge, anchor) {
                return (made, true);
            }
            *kept = None;
        }
        let into = self.spare.pop().unwrap_or_default();
        (
            made_ahead::make_in(on, (look, said), edge, due, near, into),
            false,
        )
    }

    /// Due card `i`, its block's rows on the agent's screen or not (`on`):
    /// a card whose rows have been seen stands only with them, never again
    /// at the conversation's end. With none on the screen (a block stopped
    /// part-way, its rows gone off the top) it is off the view with them,
    /// `Some(true)`; gone for [`TURN_IDLE`] with nothing that holds the
    /// view off the conversation's end and could bring them back (`held`:
    /// the person's wheel, Tiles' own scroll, the agent's scrolled mark),
    /// it is due no more, taken out, `Some(false)`. In reading order a card
    /// none of whose rows has been on the screen yet waits, `Some(true)`,
    /// until the agent's turn is over (`turn_over`: no sign of work and its
    /// input box back, empty), the view neither `held` nor just wheeled.
    /// Then it is due no more, taken out of the cards due and the cards
    /// expected (ADR-246).
    fn off_with_its_rows(
        &mut self,
        i: usize,
        on: bool,
        held: bool,
        turn_over: bool,
        now: Duration,
    ) -> Option<bool> {
        let typed = match (on, self.dues[i].2) {
            (true, _) => Typed::On,
            (false, Typed::On) => Typed::Off(now),
            (false, typed) => typed,
        };
        self.dues[i].2 = typed;
        // In reading order no place is made before a row of the block has
        // been on the agent's screen, and the card is due no more once the
        // agent's turn is over and the view is not held off the
        // conversation's end (ADR-246).
        if self.read_first
            && let Typed::Not = typed
        {
            // A held view treats the card as while the agent works, since
            // the line that shows it working may be off the view.
            if !turn_over || held || follows(self.wheel, now) {
                return Some(true);
            }
            let card = self.dues[i].0;
            self.dues.remove(i);
            self.expected.retain(|c| *c != card);
            return Some(false);
        }
        let Typed::Off(since) = typed else {
            return None;
        };
        if !held && !follows(self.wheel, now) && now >= since + TURN_IDLE {
            self.dues.remove(i);
            return Some(false);
        }
        Some(true)
    }

    /// Follows the conversation's end on the agent's `grid`, left of
    /// `edge`, at `now`: whether the view is off it. An agent that marks
    /// its view off the end (`OpenCode` from 2.0 on, [`Scene::follow_mark`])
    /// says so itself. With no such mark seen, after the person's wheel the
    /// view's last line is not the conversation's end until the line the
    /// conversation ended with is on the view again, or the agent writes at
    /// the view's end: its end moves with no wheel, the agent not drawing
    /// for a new size, and its box on its row.
    fn follow_end(&mut self, grid: &Grid, edge: u16, now: Duration) -> bool {
        let top = made_ahead::box_row(grid, edge);
        let end = top.and_then(|top| made_ahead::end_at(grid, edge, top));
        let boxed = (top, grid.rows, grid.cols);
        let mark = made_ahead::view_mark(grid, edge);
        self.view_marks |= mark == Some(true);
        let drawing =
            matches!(self.sized, Some(Sized::Told)) || self.redraw.is_some_and(|r| now < r);
        let back = !self.ahead_wheeled
            || self.at_end.as_ref().is_none_or(|end| {
                top.is_some_and(|top| made_ahead::shows_at(grid, edge, top, end))
            });
        let off = if self.view_marks {
            self.follow_mark(mark, back, drawing, now)
        } else {
            let written = end != self.view_end && self.view_box == Some(boxed) && !drawing;
            if (back || written) && !follows(self.wheel, now) {
                self.ahead_wheeled = false;
            }
            self.ahead_wheeled && !back
        };
        self.view_end.clone_from(&end);
        self.view_box = Some(boxed);
        if !self.ahead_wheeled {
            self.at_end = end;
        }
        off
    }

    /// Follows the agent's own `mark` of its view ([`made_ahead::view_mark`])
    /// at `now`: whether the view is off the conversation's end. The mark
    /// shown, it is, whatever the person types or the window's size. Where
    /// it stood, its row blank is the view back at the end: at once, as the
    /// person's wheel takes the view back down, or once [`FOLLOWS`] is past
    /// the person's key or click (`OpenCode` takes its mark off at a click
    /// on it, or at Enter, and moves its view after); no frame tells it
    /// while the agent may still be `drawing` for a new size, or its list
    /// or a dialog stands over that row. A wheel for which no mark came is
    /// off the end only once the line the conversation ended with at the
    /// wheel is off the view (not `back`): a notch past the end moves
    /// nothing. Past [`FOLLOWS`] from it, as the agent has drawn its mark
    /// by then where its view went up, the row blank is the view at the
    /// end, whatever the person types; a list over the row tells nothing,
    /// and the card waits for it to close.
    fn follow_mark(
        &mut self,
        mark: Option<bool>,
        back: bool,
        drawing: bool,
        now: Duration,
    ) -> bool {
        self.view_wake = None;
        let wake = |t: Duration| Some(t + FOLLOWS + Duration::from_millis(1));
        if mark == Some(true) {
            (self.ahead_wheeled, self.view_marked) = (true, true);
        } else if !self.view_marked {
            match self.wheel.filter(|w| follows(Some(*w), now)) {
                Some(w) if self.ahead_wheeled => self.view_wake = wake(w),
                _ if mark == Some(false) => self.ahead_wheeled = false,
                _ => {}
            }
        } else if mark == Some(false) && !drawing {
            if let Some(k) = self.key().filter(|k| follows(Some(*k), now)) {
                self.view_wake = wake(k);
            } else {
                (self.ahead_wheeled, self.view_marked) = (false, false);
            }
        }
        self.ahead_wheeled && (self.view_marked || !back)
    }

    /// How the agent laid out the block typed from its first row on
    /// `grid`: its column, the rows between it and the line over it, and a
    /// closing fence under it. Nothing is learned where the line over it
    /// would be the screen's top row, blank or not: that may be no line of
    /// the conversation but the agent's own title (`OpenCode`'s), or the
    /// rows over it may have gone off the top.
    fn learn(&mut self, grid: &Grid, look: &Look) {
        let Some(b) = look.blocks.iter().rev().find(|b| b.first == 0 && b.y > 0) else {
            return;
        };
        let mut over = 0;
        let mut y = b.y;
        while y > 0 {
            y -= 1;
            let kind = look.rows.get(usize::from(y));
            let blank = grid.row(y).iter().all(|c| c.text.is_blank());
            if blank || matches!(kind, Some(Row::Fence(_))) {
                over += 1;
            } else {
                break;
            }
        }
        if y == 0 {
            return;
        }
        let under = if b.ends() {
            let next = b.y + b.count;
            u16::from(matches!(
                look.rows.get(usize::from(next)),
                Some(Row::Fence(_))
            ))
        } else {
            self.lay.map_or(0, |l| l.under)
        };
        self.lay = Some(Lay {
            col: b.col,
            over,
            under,
        });
    }

    /// What to show of `grid`, whose rows are `look`; right of `edge` stays
    /// live.
    pub fn arrange(&mut self, grid: &Grid, look: &Look, edge: u16, now: Duration) -> Arranged {
        if let Some(held) = self.torn(grid, now) {
            return held;
        }
        let edge = usize::from(edge.min(grid.cols));
        let (order, stays) = (std::mem::take(&mut self.order), self.stays.take());
        self.hidden = None;
        self.settles = false;
        self.standing = false;
        let back = self.up > 0 && grid.up == 0;
        self.up = u16::try_from(grid.up).unwrap_or(u16::MAX);
        self.keep_pace(now);
        self.entering
            .retain(|e| step_at(e.clock, now, e.times()).is_some());
        if grid.up > 0 {
            // The person reads above: nothing is typed in view, and the
            // snapshot stays the live screen's. A hold a resize came in lets
            // its snapshot go, to make it again from the agent's screen when
            // the person is back.
            if self.still.as_ref().is_some_and(|s| s.resized) {
                self.before = None;
                self.keys = None;
            }
            self.locate(look);
            return self.live(now);
        }
        if self
            .before
            .as_ref()
            .is_some_and(|b| b.alternate != grid.alternate)
        {
            self.before = None;
            self.size = None;
            self.keys = None;
            self.still = None;
        }
        if self.size.is_some_and(|size| size != (grid.rows, grid.cols)) {
            // Seen by this look alone: the rows of the agent's the last
            // layout showed are what a card kept at the resize stands on.
            self.order = order;
            self.resized();
        }
        self.size = Some((grid.rows, grid.cols));
        if matches!(self.sized, Some(Sized::Told)) {
            self.sized = Some(Sized::Until(now + REDRAW));
            self.redraw = Some(now + REDRAW);
        }
        self.track(look);
        self.copies(look);
        self.seen(look);
        self.turn_over(grid, look, now);
        let growing = self
            .growing(grid, look, edge)
            .or_else(|| self.settling(grid, look, edge, now, back));
        let mut revealed = self.reveal((grid, look, edge), growing.as_ref(), now);
        self.locate(look);
        self.ahead_over((grid, look, edge), growing.as_ref(), now);
        self.ahead_away(grid, look);
        self.stand(grid, look, growing.as_ref(), edge);
        if growing.is_none()
            && let Some(shown) = self.hold_tail((grid, look, edge), now)
        {
            return shown;
        }
        if let Some(g) = &growing
            && let Some(shown) = self.show_ahead((grid, look, edge), g, now)
        {
            return self.ordered(grid, shown, edge);
        }
        // An early card just given up is not held instead.
        let held = growing.filter(|g| !self.let_go(&g.id));
        if let Some(g) = held {
            if revealed {
                // A block is revealed while the next is typed: the snapshot
                // is this grid without that one.
                let up = self.unscrolled(grid, look, &g, edge).then_some(0);
                self.still = None;
                self.before = Some(without(grid, &g, edge, up, 0).0);
                self.unmade = None;
                self.keys = None;
            }
            if let Some(shown) = self.hold((grid, look, edge), &g, now) {
                self.held_box(grid, &g, edge, shown.grid.is_some());
                return shown;
            }
            self.show_typed(look);
            if g.whole.is_some() {
                revealed = self.reveal((grid, look, edge), None, now);
                self.locate(look);
            }
        }
        self.seen(look);
        if !revealed
            && !self.unfinished(look)
            && let Some(shown) = self.hold_space(grid, edge, now)
        {
            return shown;
        }
        let away = self.away(look, revealed, now);
        if revealed || !away {
            self.still = None;
            self.keys = None;
            match &mut self.before {
                Some(b) => b.clone_from(grid),
                none => *none = Some(grid.clone()),
            }
        }
        self.keep_room((grid, look, edge), now)
            .or_else(|| self.keep_stays(stays, grid, edge, now))
            .unwrap_or_else(|| self.live(now))
    }

    /// Sets the screen row the held grid shows the agent's box on, where it
    /// is laid out (`laid`), for the hold's end.
    fn held_box(&mut self, grid: &Grid, g: &Growing, edge: usize, laid: bool) {
        let shown = laid
            .then(|| boxed(grid, g.to, edge))
            .flatten()
            .and_then(|foot| {
                let at = self.order.iter().position(|r| *r == Some(foot))?;
                u16::try_from(at).ok()
            });
        if let Some(still) = self.still.as_mut() {
            still.shown = shown;
        }
    }

    /// Keeps the agent's box on the row a hold the clock ended showed it on,
    /// where the agent has it lower and the rows between them are blank.
    fn stay(&mut self, shown: Option<u16>, grid: &Grid, from: u16, edge: usize) {
        let Some(pin) = shown else {
            return;
        };
        let Some(foot) = boxed(grid, from, edge) else {
            return;
        };
        // Only the agent's own input box: any other last text on its screen
        // shows where the agent has it once the screen is still.
        let input = region::input(grid).is_some_and(|(top, end)| top <= foot && foot <= end);
        if pin < foot && input {
            self.stays = Some(Stays {
                pin,
                foot,
                rows: grid.rows,
                read: read_from(grid, foot, edge),
            });
        }
    }

    /// The agent's grid with the box a hold the clock ended showed higher
    /// kept on that row ([`Stays`]): the blank rows over it taken out, and
    /// the page at the screen's foot. `None` once the agent has moved its
    /// box, changed the text in it, or written on those blank rows.
    fn keep_stays(
        &mut self,
        kept: Option<Stays>,
        grid: &Grid,
        edge: usize,
        now: Duration,
    ) -> Option<Arranged> {
        let stays = self.stays.take().or(kept)?;
        if stays.rows != grid.rows
            || boxed(grid, stays.foot, edge) != Some(stays.foot)
            || read_from(grid, stays.foot, edge) != stays.read
        {
            return None;
        }
        if !(stays.pin..stays.foot).all(|y| blank(&grid.row(y)[..edge])) {
            return None;
        }
        let mut order: Vec<From> = (0..stays.pin).map(From::Live).collect();
        order.extend((stays.foot..grid.rows).map(From::Live));
        order.extend((0..stays.foot - stays.pin).map(|_| From::Page));
        let shown = build(grid, grid, &order, edge);
        self.order = rows_of(&order);
        self.before = Some(shown.clone());
        self.keys = None;
        self.stays = Some(stays);
        Some(Arranged {
            grid: Some(shown),
            held: false,
            next: self.step_due(now),
        })
    }

    /// The pieces of `look` that are rows of the old screen left in its last
    /// two rows, reaching its foot or the row over it, under no piece of
    /// their block, by where their block was last seen;
    /// then where each block's typed piece has its top.
    fn track(&mut self, look: &Look) {
        let rows = look.rows.len();
        let tops = &self.tops;
        self.left = look
            .blocks
            .iter()
            .filter(|b| {
                let over = look.blocks.iter().any(|o| o.id == b.id && o.y < b.y);
                let higher = tops
                    .iter()
                    .any(|(id, t)| *id == b.id && *t < top_of(b, b.y));
                let cut = usize::from(b.y + b.count) + 1 >= rows;
                // A shrink leaves one or two rows at the foot; a view's
                // worth of a card scrolled back is no such leftover.
                let cut = cut && usize::from(b.y) + 2 >= rows;
                b.y > 0 && b.first > 0 && cut && !over && higher
            })
            .map(|b| (b.id.clone(), top_of(b, b.y)))
            .collect();
        for (i, b) in look.blocks.iter().enumerate() {
            if look.blocks[..i].iter().any(|o| o.id == b.id) {
                continue;
            }
            let Some(top) = self.typed_piece(look, &b.id).map(|t| top_of(t, t.y)) else {
                continue;
            };
            self.tops.retain(|(id, _)| *id != b.id);
            if self.tops.len() >= REMEMBERED {
                self.tops.pop_front();
            }
            self.tops.push_back((b.id.clone(), top));
        }
    }

    /// Whether `b` is a row of the old screen that a resize left: a leftover
    /// of the block over it on any row ([`stale`]), or one of
    /// [`Scene::left`].
    fn stale(&self, look: &Look, b: &Block) -> bool {
        stale(look, b)
            || self
                .left
                .iter()
                .any(|(id, t)| *id == b.id && *t == top_of(b, b.y))
    }

    /// The piece of block `id` that is being typed: the lowest that is no
    /// row a resize left at or over the foot.
    fn typed_piece<'a>(&self, look: &'a Look, id: &str) -> Option<&'a Block> {
        look.blocks
            .iter()
            .rfind(|b| b.id == id && !self.stale(look, b))
    }

    /// Remembers each block whole twice in `look`. A screen holds few
    /// copies; one full of tokens is not searched whole.
    fn copies(&mut self, look: &Look) {
        let copies = look.blocks.iter().enumerate().take(super::MAX_COPIES);
        for (i, b) in copies.filter(|(_, b)| b.ends()) {
            let other = |o: &Block| o.id == b.id && o.ends();
            if look.blocks.iter().take(i).any(other) {
                remember(&mut self.twice, b.id.clone());
            }
        }
    }

    /// The held grid again for `grid`, read inside the agent's own
    /// synchronized update once the pipe's wait for its end was over: a
    /// half-drawn screen, its rows partly the next screen's and partly the
    /// last's. A hold that stands is not given up on what it reads, as the
    /// person's wheel or as text over the block: it stands as it stood until
    /// the update ends or the hold does, its entrances going on by the
    /// clock, when the last frame was the hold's. Once the person sent Esc
    /// or Ctrl-C, pressed a key in a settle, or answered text the agent drew
    /// under the block, the screen is judged as any other, and the hold ends
    /// as on a whole screen. When the last frame
    /// was the agent's own, as a dialog over the conversation, that is what
    /// the person was shown, and the held grid does not come back over it.
    /// `None` for anything else.
    fn torn(&mut self, grid: &Grid, now: Duration) -> Option<Arranged> {
        let still = self.still.as_ref()?;
        let until = still.until?;
        let touched = still
            .whole
            .is_some_and(|(since, ..)| self.touched.is_some_and(|t| t >= since));
        let acted = still.stop.is_some() || touched || still.answered(self.key()).is_some();
        let held = self
            .before
            .as_ref()
            .filter(|b| (b.rows, b.cols, b.alternate) == (grid.rows, grid.cols, grid.alternate))?;
        if !grid.in_update || !self.standing || grid.up > 0 || acted || now >= until {
            return None;
        }
        let held = held.clone();
        self.keep_pace(now);
        self.entering
            .retain(|e| step_at(e.clock, now, e.times()).is_some());
        let next = [Some(until), self.step_due(now)]
            .into_iter()
            .flatten()
            .min();
        Some(Arranged {
            grid: Some(held),
            held: true,
            next,
        })
    }

    /// The held grid the last arrangement gave, while a block is held: the
    /// screen the person looks at. `None` when the agent's own grid shows.
    #[must_use]
    pub fn held_view(&self) -> Option<&Grid> {
        self.standing.then_some(self.before.as_ref()).flatten()
    }

    /// How a block of the grid just arranged is shown: blank when it draws
    /// nothing, the settled card, or a step of its entrance.
    #[must_use]
    pub fn show(&self, block: &Block, now: Duration) -> Show {
        self.show_moved(block, self.up, now)
    }

    /// [`show`](Self::show) for a block of a grid whose rows are those of the
    /// grid just arranged, `rows` lower: a view scrolled up over it, the
    /// lines above it on top.
    #[must_use]
    pub fn show_moved(&self, block: &Block, rows: u16, now: Duration) -> Show {
        let Some(card) = block.card.filter(|_| !block.folded) else {
            return Show::Blank;
        };
        let own = top_of(block, block.y) - i32::from(rows);
        if self.left.iter().any(|(id, t)| *id == block.id && *t == own) {
            return Show::Blank;
        }
        // Text over one of its rows, as a notice, parts a block: no piece of
        // the one being typed is drawn.
        let typed = self.still.as_ref().is_some_and(|s| s.id == block.id);
        let hidden = self.hidden.as_ref() == Some(&block.id);
        // In a view the person scrolled up, the block the agent is typing at
        // its screen's end has no hold on it there, but will have one at the
        // screen's end, so its card is not shown above either; nor is the
        // block held there, whole or not, while it is on the agent's
        // screen, which is revealed there.
        let ahead = self.ahead.as_ref().is_some_and(|a| a.id == block.id);
        let typing = self.up > 0
            && self.typing.as_ref() == Some(&block.id)
            && !ahead
            && !self.done.contains(&block.id)
            && !self.let_go(&block.id);
        let waits = typed || hidden || typing || self.reserved.contains(&block.id);
        // The block held in the agent's own view is not drawn, whole or not,
        // while what comes under it settles: its card enters at the reveal.
        let held = typed && self.live.contains(&block.id);
        if hidden || self.up > 0 && held || !block.ends() && waits {
            return Show::Blank;
        }
        let steps = self.clock(card.id).frames.saturating_sub(1);
        // Its rows in the grid just arranged, from the first in view.
        let above = rows.saturating_sub(block.y);
        let first = block.first.saturating_add(above);
        let at = block.y.saturating_add(above) - rows;
        // Where the agent has its card's first row, read from the first of
        // its rows that is the agent's own: a held grid may keep rows as
        // they stood while the agent's view moves under them.
        let top = (0..block.count.saturating_sub(above)).find_map(|i| {
            let y = self.grid_row(at.checked_add(i)?)?;
            Some(i32::from(y) - i32::from(first.saturating_add(i)))
        });
        let step = self
            .entering
            .iter()
            .find(|e| {
                // A card ahead is on screen once: there is no other copy.
                let ahead = self.ahead.as_ref().is_some_and(|a| a.card == e.card);
                // So is a due card, which had no entrance before it was due,
                // wherever its place is made ahead: its rows made ahead are
                // no row of the agent's to match.
                let due = self.dues.iter().any(|(c, _, _)| *c == e.card);
                e.card == card.id && (ahead || due || top == Some(e.top))
            })
            .and_then(|e| step_at(e.clock, now, e.times()))
            .map_or(steps, |(step, _)| step);
        Show::Band { step, steps }
    }

    /// The person sent Esc or Ctrl-C.
    pub fn interrupt(&mut self, now: Duration) {
        if let Some(s) = &mut self.still {
            s.stop.get_or_insert(now);
        }
        if let Some(a) = &mut self.ahead {
            a.stop.get_or_insert(now);
        }
        // Nothing more will come: what was typed shows.
        for id in std::mem::take(&mut self.reserved) {
            remember(&mut self.cut, id);
        }
    }

    /// The terminal changed size: what is kept does not fit any more.
    pub fn resized(&mut self) {
        self.room = None;
        self.sized = Some(Sized::Told);
        self.wide = (self.before.as_ref().map(|b| b.cols))
            .or(self.size.map(|(_, cols)| cols))
            .or(self.wide);
        self.resize_held = self
            .still
            .as_ref()
            .and(self.before.clone().or_else(|| self.resize_held.take()));
        if let Some(s) = &mut self.still {
            (s.resized, s.drawing) = (true, Drawing::Sized(self.wide));
            s.pin = None;
            self.note("hold: resized");
        }
        if let Some(a) = &mut self.ahead {
            // A second resize before the agent drew for the first: its
            // screen is the old one still.
            let kept = a.kept.as_ref().is_some_and(|k| k.boxed);
            let cols = a.kept.as_ref().map(|k| k.cols);
            let view = std::mem::take(&mut a.view);
            let boxed = view.is_some() || kept;
            a.sized = view.map(|v| v.region.foot).or(a.sized.filter(|_| kept));
            a.plan = None;
            a.resized = true;
            // Where its card stood, until the agent's screen is drawn for
            // the new size.
            let laid = self.before.take().filter(|_| a.laid);
            a.kept = laid.map(|grid| Kept {
                cols: cols.map_or(grid.cols, |c| c.min(grid.cols)),
                grid,
                order: std::mem::take(&mut self.order),
                since: None,
                boxed,
                foot: None,
            });
            a.owed = a.kept.is_some();
        }
        self.before = None;
        self.size = None;
        self.keys = None;
        self.order.clear();
    }

    /// The agent's row under a screen row of the last arranged grid; `None`
    /// for a held one.
    #[must_use]
    pub fn mouse_row(&self, row: u16) -> Option<u16> {
        self.grid_row(row)
    }

    /// The agent's row nearest to a screen row.
    #[must_use]
    pub fn nearest_row(&self, row: u16) -> u16 {
        let n = u16::try_from(self.order.len()).unwrap_or(u16::MAX);
        (0..n)
            .filter_map(|y| Some((y.abs_diff(row), self.grid_row(y)?)))
            .min()
            .map_or(row, |(_, y)| y)
    }

    /// Lines for the trace since the last call, such as `hold: stalled`.
    pub fn notes(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.notes)
    }

    /// The ids of the blocks first seen whole, last row in, with a card of
    /// this session to draw in their place, since the last call: what the
    /// trace says of a card, and `tiles check` reads.
    pub fn wholes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.wholes)
    }

    fn note(&mut self, line: &'static str) {
        if self.notes.len() < 64 {
            self.notes.push(line);
        }
    }

    fn grid_row(&self, row: u16) -> Option<u16> {
        let row = if self.order.is_empty() {
            Some(row)
        } else {
            self.order.get(usize::from(row)).copied().flatten()
        }?;
        if self.made.is_empty() {
            return Some(row);
        }
        self.made.get(usize::from(row)).copied().flatten()
    }

    /// The agent's own grid.
    fn live(&self, now: Duration) -> Arranged {
        Arranged {
            grid: None,
            held: false,
            next: self.step_due(now),
        }
    }

    /// Whether a block that was let go and is not whole is in view: it grows
    /// there, or was scrolled, and what moves under it opens no space.
    fn unfinished(&self, look: &Look) -> bool {
        let open = |b: &Block| !b.ends() && self.let_go(&b.id);
        look.blocks.iter().any(open)
    }

    /// Whether the held block is only out of view for a moment, behind a
    /// dialog or scrolled away, and still being typed.
    fn away(&mut self, look: &Look, revealed: bool, now: Duration) -> bool {
        let Some(s) = self.still.as_ref().filter(|s| !s.id.is_empty()) else {
            return false;
        };
        let unknown = |b: &Block| b.id == s.id && b.ends() && b.card.is_none();
        let in_time = now.saturating_sub(s.grew) < MOST;
        if in_time && !look.blocks.iter().any(unknown) {
            return true;
        }
        if !in_time && !revealed && !look.blocks.iter().any(|b| b.id == s.id) {
            // Out of view till its hold was over, as a scrolled block's
            // rows may be: back, its place is blank until it is whole, and
            // its card enters then, as with a hold that ran its length.
            let (id, card) = (s.id.clone(), s.card);
            self.note("hold: 4 s");
            remember(&mut self.reserved, id);
            self.expected.retain(|c| Some(*c) != card);
        }
        false
    }

    /// The agent's turn is over with the block the person wheeled in its
    /// hold in view and its last row not: the agent keeps its view where
    /// the person left it, and the block is whole there, below the view.
    /// Its card enters as far as it is in view, and it is held no more.
    fn turn_over(&mut self, grid: &Grid, look: &Look, now: Duration) {
        let Some(w) = &mut self.wheeled else {
            return;
        };
        let held = self.still.as_ref().is_some_and(|s| s.id == w.id);
        let Some(b) = look.blocks.iter().rfind(|b| b.id == w.id) else {
            return;
        };
        if b.ends() || (!held && !self.reserved.contains(&w.id)) {
            // Whole in view, or not held: it shows as any other.
            self.wheeled = None;
            return;
        }
        if spinning(grid, b.y + b.count) {
            (w.busy, w.idle) = (true, None);
            return;
        }
        if !w.busy || now < *w.idle.get_or_insert(now) + IDLE {
            return;
        }
        if held {
            self.still = None;
        }
        self.wheeled = None;
        self.reserved.retain(|id| *id != b.id);
        self.note("hold: turn over");
        self.give_up(&b.id);
        if let Some(card) = b.card {
            self.enter(card.id, now);
        }
    }

    /// Whether the block `id` is not whole and is not held any more.
    fn let_go(&self, id: &str) -> bool {
        self.cut.iter().chain(&self.reserved).any(|i| i == id)
    }

    /// A block whose hold is over has been seen: no space that opens is its.
    fn seen(&mut self, look: &Look) {
        let open = look.blocks.iter().filter(|b| !b.ends());
        for (b, card) in open.filter_map(|b| Some((b, b.card?.id))) {
            if let Some(s) = self.still.as_mut().filter(|s| s.id == b.id) {
                s.card = Some(card);
            }
            if self.let_go(&b.id) {
                self.expected.retain(|c| *c != card);
            }
        }
    }

    /// The copy of each entering card that enters: the lowest at first, then
    /// the one that can be it, never one that came under it. Its place is
    /// in the agent's own rows, however far up Tiles' view is.
    fn locate(&mut self, look: &Look) {
        let up = self.up;
        for e in &mut self.entering {
            let copy = |b: &&Block| b.card.is_some_and(|c| c.id == e.card);
            let mut copies = look.blocks.iter().filter(copy);
            let found = copies.clone().rfind(|b| b.y.saturating_sub(up) <= e.y);
            if let Some(b) = found.or_else(|| copies.next()) {
                (e.y, e.top) = (b.y.saturating_sub(up), top_of(b, b.y) - i32::from(up));
            }
        }
    }

    /// A step that came later than its time never costs an entrance a frame
    /// (ADR-113: main's entrance frame for frame in every terminal): the
    /// clock goes on no further than the next frame that must show, the
    /// next of main's ([`kept`]), and the rest of the entrance is put back
    /// by as much, each frame after it keeping its own time from it. A frame
    /// later than the entrance's whole length was no late step: the loop
    /// was away, and the entrance goes on by the clock, main's late tick
    /// (ADR-030). Where each step is a whole picture, the loop is away only
    /// while the session is suspended ([`Scene::suspend`]): a busy host that
    /// woke it late, however late, loses no step (ADR-144). Before anything
    /// is arranged at `now`.
    fn keep_pace(&mut self, now: Duration) {
        let mut put_back = false;
        let suspended = std::mem::take(&mut self.suspended);
        let busy = self.whole_steps && !suspended;
        for e in &mut self.entering {
            let (clock, times) = (e.clock, e.times());
            let due = (0..=clock.picks)
                .rev()
                .find(|j| due_at(clock, *j, times) <= now)
                .unwrap_or(0);
            let next = kept(clock, e.shown, self.split);
            let over = now.saturating_sub(due_at(clock, next, times));
            if due > next && (over < clock.lasts || busy) {
                e.behind += over;
                put_back = true;
                e.shown = next;
                continue;
            }
            e.shown = e.shown.max(due);
        }
        if put_back {
            self.note("entrance: a step came late, the frames after it put back");
        }
    }

    /// When the next entrance step is due, the end of the turn of a block
    /// the person wheeled ([`IDLE`]), or the agent's view is told again
    /// ([`Scene::follow_mark`]).
    fn step_due(&self, now: Duration) -> Option<Duration> {
        let idle = self.wheeled.as_ref().and_then(|w| w.idle);
        self.entering
            .iter()
            .filter_map(|e| step_at(e.clock, now, e.times()))
            .map(|(_, next)| next)
            .chain(idle.map(|t| t + IDLE).filter(|t| *t > now))
            .chain(self.view_wake.filter(|t| *t > now))
            .min()
    }

    /// Whether `b`, whose rows are cut at the end, is a copy of a block that
    /// stands whole above it and never did twice: it is typed again.
    fn again(&self, look: &Look, b: &Block) -> bool {
        let whole = |o: &Block| o.id == b.id && o.y < b.y && o.ends();
        b.first == 0 && !self.twice.contains(&b.id) && look.blocks.iter().any(whole)
    }

    /// Whether text stands over one of `b`'s rows, as a notice, or a
    /// harness's box beside its token, and no card shown ahead is its: what
    /// stands there must show, and nothing is held that it parts or stands
    /// over.
    fn shows_over(&self, grid: &Grid, look: &Look, b: &Block, edge: usize) -> bool {
        let boxed = (b.y..b.y + b.count).any(|y| boxed_at(grid, b, y, edge));
        (parted(look, b) || boxed) && self.ahead.as_ref().is_none_or(|a| a.id != b.id)
    }

    /// Whether row `y` reads `[` and a card is expected: new, and not the
    /// person's.
    fn bracket(&self, grid: &Grid, y: u16, edge: usize) -> bool {
        !self.expected.is_empty() && lone_bracket(grid, y, edge) && !prompt(grid, y, edge)
    }

    /// The lowest block that is being typed.
    fn growing(&mut self, grid: &Grid, look: &Look, edge: usize) -> Option<Growing> {
        let kind = |y: u16| look.rows.get(usize::from(y)).copied().unwrap_or(Row::Text);
        let mut lowest = None;
        let mut start = false;
        let mut y = 0;
        while y < grid.rows {
            if kind(y) == Row::Text {
                // A model's token may end after a block's first character.
                if lowest.is_none() && !self.stuck && self.bracket(grid, y, edge) {
                    lowest = Some(Growing {
                        end: 1,
                        text: 1,
                        half: true,
                        ..Growing::space(y, y + 1)
                    });
                }
                start |= lowest.as_ref().is_some_and(|g| g.from == y);
                y += 1;
                continue;
            }
            let from = y;
            let mut typing = None;
            let mut last = None;
            // One group: rows of one block and what stands beside them.
            while y < grid.rows {
                match kind(y) {
                    Row::Text => break,
                    Row::Typing => typing = Some(y),
                    Row::Fence(i) => {
                        let half = last == Some(i) && half_typed(grid, y, edge);
                        typing = if half { Some(y) } else { typing };
                    }
                    Row::Block(i) => {
                        if last.is_some_and(|l| l != i) {
                            break;
                        }
                        (last, typing) = (Some(i), None);
                    }
                }
                y += 1;
            }
            // A model's token may end after a row's first character.
            let begun = last.and_then(|i| look.blocks.get(i));
            if begun.is_some_and(|b| !b.ends()) && y < grid.rows && lone_bracket(grid, y, edge) {
                typing = Some(y);
                y += 1;
            }
            let mut to = y;
            let found = last.and_then(|i| look.blocks.get(i));
            let (id, typed) = match found {
                Some(b) if b.folded || b.ends() => continue,
                // Given up: it grows as the agent has it.
                Some(b) if self.let_go(&b.id) => continue,
                // A row of the old screen that a resize left at or over the
                // foot, under its block or after its block went away: not
                // typed.
                Some(b) if self.stale(look, b) => continue,
                // The top of a block whose end stands lower down, text over a
                // row between, as a notice: whole, not typed.
                Some(b) if ends_under(look, b) => continue,
                // Text stands over one of its rows, as a notice: it must show,
                // and nothing is held that it parts.
                Some(b) if self.shows_over(grid, look, b, edge) => {
                    let id = b.id.clone();
                    self.note("hold: text over it");
                    remember(&mut self.reserved, id);
                    self.still = None;
                    continue;
                }
                Some(b) => (b.id.clone(), b.first + b.count),
                None if typing.is_none_or(|y| prompt(grid, y, edge)) => continue,
                None => (String::new(), 0),
            };
            if id.is_empty() {
                start = true;
                if self.stuck {
                    continue;
                }
                // Pi draws the closing fence before any row is typed.
                if to + 1 < grid.rows
                    && blank(&grid.row(to)[..edge])
                    && closing(&grid.chars(to + 1)[..edge])
                {
                    to += 2;
                }
            } else if typing.is_none()
                && (self.done.contains(&id) || found.is_some_and(|b| b.card.is_none()))
                && !found.is_some_and(|b| self.again(look, b))
                && self
                    .still
                    .as_ref()
                    .is_none_or(|s| s.id != id && !(s.id.is_empty() && s.half))
            {
                // Shown before, or not known here: cut by the conversation's
                // edge, not typed.
                continue;
            }
            let text = |y: u16| chars(&grid.row(y)[..edge]).iter().collect::<String>();
            let last = text(typing.unwrap_or(to - 1));
            lowest = Some(Growing {
                id,
                typed,
                end: hashed(&last),
                text: hashed(last.trim_end()),
                half: typing.is_some_and(|y| text(y).trim() != "```tiles"),
                whole: None,
                from,
                to,
                total: found.map_or(0, |b| b.total),
            });
        }
        self.stuck &= start;
        lowest
    }

    /// The last grid shown, while all that has changed since is blank rows
    /// under the conversation and a card is expected: an agent opens the
    /// block's place before its first token. [`SPACE`] at most.
    fn hold_space(&mut self, grid: &Grid, edge: usize, now: Duration) -> Option<Arranged> {
        let since = self.opening.take();
        if self.expected.is_empty()
            || self.still.is_some()
            || since.is_some_and(|t| now >= t + SPACE)
        {
            return None;
        }
        let before = self.before.as_ref()?;
        let then = self.keys.take().filter(|(e, _)| *e == edge);
        let then = then.map_or_else(|| Keys::of(before, edge), |(_, keys)| keys);
        let own = Keys::of(grid, edge);
        if own.0 == then.0 {
            return None;
        }
        // The lowest runs of blank rows with text over them.
        let mut runs: Vec<(u16, u16)> = Vec::new();
        let mut y = grid.rows;
        while y > 0 && runs.len() < RUNS {
            y -= 1;
            if own.at(y).is_some() {
                continue;
            }
            let to = y + 1;
            while y > 0 && own.at(y - 1).is_none() {
                y -= 1;
            }
            if y > 0 {
                runs.push((y, to));
            }
        }
        let word = Words { grid, before, edge };
        let keys = (&own, &then);
        let still = runs.iter().find_map(|run| word.still(keys, *run));
        let order = still.or_else(|| runs.iter().find_map(|run| word.trimmed(keys, *run)))?;
        if carried(grid, before, &order, edge) {
            return None;
        }
        let shown = own.ordered(&then, &order);
        let since = since.unwrap_or(now);
        self.opening = Some(since);
        let grid = build(grid, before, &order, edge);
        self.keys = Some((edge, shown));
        self.order = rows_of(&order);
        self.before = Some(grid.clone());
        let due = since + SPACE;
        Some(Arranged {
            grid: Some(grid),
            // No block is being typed yet, and words may come.
            held: false,
            next: Some(self.step_due(now).map_or(due, |s| s.min(due))),
        })
    }

    /// The held block, whole, while what the agent adds under it settles.
    /// The lines that are new there are held with it.
    fn settling(
        &mut self,
        grid: &Grid,
        look: &Look,
        edge: usize,
        now: Duration,
        back: bool,
    ) -> Option<Growing> {
        let (quiet, most) = self.settle;
        let still = self.still.as_ref().filter(|_| !most.is_zero())?;
        let done = &self.done;
        let (i, b) = look.blocks.iter().enumerate().rev().find(|(_, b)| {
            let open = b.card.is_some() && b.ends() && !b.folded;
            open && (still.id == b.id || (still.id.is_empty() && !done.contains(&b.id)))
        })?;
        let resized = still.resized;
        let beside = |y: u16| {
            let row = look.rows.get(usize::from(y));
            matches!(row, Some(Row::Block(n) | Row::Fence(n)) if *n == i)
                || row == Some(&Row::Typing)
        };
        let (mut from, mut to) = (b.y, b.y + b.count);
        while from > 0 && beside(from - 1) {
            from -= 1;
        }
        while beside(to) {
            to += 1;
        }
        // The person is back from Tiles' own scroll: the block may have been
        // typed whole while they read above, so make the snapshot again from
        // the agent's screen for the settle before the card shows.
        if resized && back && self.before.is_none() {
            let space = Growing::space(from, to);
            self.before = Some(without(grid, &space, edge, self.scrolled(&space), 0).0);
            self.keys = None;
        }
        let before = self.before.as_ref().filter(|b| b.rows == grid.rows)?;
        let still = self.still.as_mut()?;
        // Down to the first line under it that was there before.
        let (own, then) = (Keys::of(grid, edge), Keys::of(before, edge));
        // That is below the conversation's last line in the snapshot.
        let zone = from.saturating_add(still.fit.up).min(grid.rows);
        let words = Words { grid, before, edge };
        let kept = (to..grid.rows).find(|y| words.stood((&own, &then), *y, zone))?;
        let new = (to..kept).rev().find(|y| own.at(*y).is_some());
        let mut hash = DefaultHasher::new();
        own.0
            .get(usize::from(to)..usize::from(kept))
            .hash(&mut hash);
        let mark = hash.finish();
        let (since, at) = match still.whole {
            Some((since, m, at)) if m == mark => (since, at),
            Some((since, ..)) => (since, now),
            None => (now, now),
        };
        still.whole = Some((since, mark, at));
        // The person answers nothing that is not on screen.
        if self.touched.is_some_and(|t| t >= since) {
            return None;
        }
        // While the agent shows its turn going on, the end of its reply is
        // waited for, [`TURN`] at most; once it is over, until what is under
        // the block is quiet.
        if working(grid, to) {
            still.working = Some(now);
        }
        let due = match still.working {
            Some(seen) if seen == now => since + TURN,
            Some(_) => (since + TURN).min(at + quiet),
            None => (since + most).min(at + quiet),
        };
        let due = due.min(still.grew + MOST);
        self.settles = now < due;
        (now < due).then(|| Growing {
            id: b.id.clone(),
            typed: b.total,
            end: mark,
            text: mark,
            half: false,
            whole: Some(due),
            from,
            to: new.map_or(to, |y| y + 1),
            total: b.total,
        })
    }

    /// Starts the entrance of a block whose last row is in. Whether one was
    /// revealed.
    fn reveal(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        growing: Option<&Growing>,
        now: Duration,
    ) -> bool {
        let held = self.still.as_ref().map(|s| s.id.clone());
        let mut fresh: Vec<(String, CardId, bool, u16)> = Vec::new();
        for b in look.blocks.iter().rev() {
            let Some(card) = b.card.filter(|_| b.ends() && !b.folded) else {
                continue;
            };
            if growing.is_some_and(|g| g.whole.is_some() && g.id == b.id) {
                continue;
            }
            let known = self.done.contains(&b.id);
            let reserved = self.reserved.contains(&b.id);
            let was_held = reserved
                || held.as_ref().is_some_and(|h| match growing {
                    Some(g) => !h.is_empty() && *h == b.id && g.id != b.id,
                    None => *h == b.id || (h.is_empty() && !known),
                });
            if (known && !was_held) || fresh.iter().any(|(id, ..)| *id == b.id) {
                continue;
            }
            fresh.push((b.id.clone(), card.id, was_held, b.y));
        }
        // Several whole at once are a conversation drawn again, not a reply.
        // Neither is one whose conversation above is new: it was scrolled to.
        let one = match (&self.before, &fresh[..]) {
            (Some(before), [(_, _, false, y)]) => stood(grid, before, *y, edge),
            _ => false,
        };
        let mut revealed = false;
        for (id, card, was_held, _) in fresh {
            let cut = self.cut.contains(&id);
            self.cut.retain(|c| *c != id);
            self.reserved.retain(|c| *c != id);
            if !self.done.contains(&id) && self.wholes.len() < 64 {
                self.wholes.push(id.clone());
            }
            remember(&mut self.done, id);
            revealed |= was_held;
            if self.entered.contains(&card) {
                continue;
            }
            remember(&mut self.entered, card);
            // This session's tool made it and its block was not seen: it is
            // the reply's, however it came.
            let reply = self.before.is_some() && self.expected.contains(&card);
            self.expected.retain(|c| *c != card);
            let clock = self.clock(card);
            if (one || was_held || reply) && !cut && clock.picks > 0 {
                self.entering.push(Entering {
                    card,
                    since: now,
                    clock,
                    late: Duration::ZERO,
                    shown: 0,
                    behind: Duration::ZERO,
                    y: u16::MAX,
                    top: 0,
                });
            }
        }
        revealed
    }

    /// Starts a card's entrance, once.
    fn enter(&mut self, card: CardId, now: Duration) {
        if self.entered.contains(&card) {
            return;
        }
        remember(&mut self.entered, card);
        self.expected.retain(|c| *c != card);
        let clock = self.clock(card);
        if clock.picks > 0 {
            let y = u16::MAX;
            self.entering.push(Entering {
                card,
                since: now,
                clock,
                late: Duration::ZERO,
                shown: 0,
                behind: Duration::ZERO,
                y,
                top: 0,
            });
        }
    }

    /// The plan for the block on `grid`, when its agent's are shown.
    fn plan(&self, grid: &Grid, look: &Look, edge: u16) -> Result<Plan, predict::Refuse> {
        let plan = predict::plan(grid, look, edge)?;
        match self.when {
            When::ByDefault if !plan.by_default() => Err(predict::Refuse::Agent),
            _ => Ok(plan),
        }
    }

    /// The final layout while `g` is typed, its card whole; `None` when it
    /// cannot be told. A card once shown stays: it moves, or is cut where the
    /// person has scrolled it, and is never taken away.
    fn show_ahead(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        g: &Growing,
        now: Duration,
    ) -> Option<Arranged> {
        if self.when == When::Never || g.typed == 0 || self.refused.as_ref() == Some(&g.id) {
            return None;
        }
        let block = self.typed_piece(look, &g.id)?;
        block.card?;
        let col = u16::try_from(edge).unwrap_or(u16::MAX);
        let Some(mut ahead) = self.ahead.take() else {
            return self.first_ahead((grid, look, col), g, block, now);
        };
        // Typed: a row past the most there were, half a row more under
        // them, or other text in the last of them (a width alone changes
        // none). Else any other last row in view is growth, as the person's
        // wheel moves it over rows typed out of view; but not while the
        // agent may be drawing its screen for a new size.
        if std::mem::take(&mut ahead.resized) {
            ahead.redraw = now + REDRAW;
        }
        let mark = (g.typed, g.half);
        let typed = mark > ahead.typed || (mark == ahead.typed && g.text != ahead.last);
        if typed || (now >= ahead.redraw && g.text != ahead.end) {
            ahead.grew = now;
        }
        if mark >= ahead.typed {
            (ahead.typed, ahead.last) = (mark, g.text);
        }
        ahead.end = g.text;
        let stopped = ahead.stop.map(|t| t.max(ahead.grew) + INTERRUPTED);
        // After the person's stop, a line the agent writes right under the
        // block is its answer to the stop: the block is given up at once, so
        // that line shows where the agent has it from its first frame.
        let answered = ahead.stop.is_some()
            && g.to < grid.rows
            && !blank(&grid.row(g.to)[..edge.min(usize::from(grid.cols))]);
        let stopped = stopped.map(|t| if answered { now.min(t) } else { t });
        let due = ahead.grew + MOST;
        let due = stopped.map_or(due, |t| t.min(due));
        if now >= due {
            // Stopped by the person, or given up by the model: the rows that
            // were typed, and the conversation the rest of it stood over.
            let person = stopped.is_some_and(|t| now >= t);
            self.note(if person {
                "early: stopped"
            } else {
                "early: stalled"
            });
            self.give_up(&g.id);
            // The box the room put lower stays there.
            self.room = stalled_room(&ahead, grid, g, edge);
            return None;
        }
        let top = top_of(block, block.y);
        ahead.stand.read(grid, top, g.to, edge);
        if let Some(shown) = self.keep_place(&mut ahead, grid, top, now) {
            // Where the kept layout shows the agent's box as the agent has
            // it, lower: the room over it stays at the stall.
            let cols = ahead.kept.as_ref().map_or(grid.cols, |k| k.cols);
            ahead.pin = kept_pin((&shown, cols), grid, &self.order, g.to, edge);
            let next = self.step_due(now).map_or(due, |n| n.min(due));
            self.ahead = Some(ahead);
            return Some(Arranged {
                grid: Some(shown),
                held: false,
                next: Some(next),
            });
        }
        if !ahead.loose && ahead.plan.is_none() {
            // After a resize: a plan anew from the agent's new screen, once
            // it is drawn for the new size; none from its old one, which
            // the kept layout stands for.
            ahead.plan = self.plan(grid, look, col).ok();
        }
        ahead.loose |= ahead.plan.is_none();
        ahead.top = top;
        let was = ahead.scrolled;
        ahead.read_view(grid, block, g.to);
        if !was && ahead.scrolled && std::mem::take(&mut ahead.owed) {
            // The agent's drawing for the new size, after a layout from its
            // old screen: the lines over the block wrapped anew moved it,
            // as no wheel, key nor press has since the resize: a plan from
            // it.
            ahead.scrolled = false;
            ahead.plan = self.plan(grid, look, col).ok();
            ahead.loose = ahead.plan.is_none();
        }
        // Fewer rows in view than were, or text over one: the person has
        // scrolled it, or something covers it. Cut, where its rows stand.
        let cut = ahead.scrolled || g.typed < ahead.peak || parted(look, block);
        ahead.peak = ahead.peak.max(g.typed);
        let planned = ahead.plan.as_ref().filter(|_| !cut && !ahead.loose);
        let shown = planned.map(|p| p.show(grid, look, col));
        let layout = match shown {
            Some(Ok(early)) => Some((early.grid, early.order)),
            Some(Err(why)) => {
                self.note(why.name());
                (ahead.plan, ahead.loose) = (None, true);
                ahead.loose_layout(grid, block, edge)
            }
            None if cut => None,
            None => ahead.loose_layout(grid, block, edge),
        };
        ahead.laid = layout.is_some();
        ahead.pin = layout
            .as_ref()
            .and_then(|(_, order)| pinned(grid, order, g.to, edge));
        self.ahead = Some(ahead);
        let next = self.step_due(now);
        let next = Some(next.map_or(due, |n| n.min(due)));
        let grid = layout.map(|(grid, order)| {
            self.order = order;
            self.before = Some(grid.clone());
            self.keys = None;
            grid
        });
        Some(Arranged {
            grid,
            held: false,
            next,
        })
    }

    /// `shown`, the arrangement of a card shown ahead, with its block's
    /// rows in order where the screen has them out of order ([`in_order`]).
    fn ordered(&self, grid: &Grid, shown: Arranged, edge: usize) -> Arranged {
        let Some(a) = &self.ahead else {
            return shown;
        };
        match in_order(shown.grid.as_ref().unwrap_or(grid), &a.id, edge) {
            Some(grid) => Arranged {
                grid: Some(grid),
                ..shown
            },
            None => shown,
        }
    }

    /// A card shown ahead is so until its block ends or another begins;
    /// out of view for a while, it comes back as it was. Its settle is
    /// marked ([`Tail::sized`]) where the window changed size under it and
    /// the agent's screen is still its old one: its box cut off at the foot,
    /// or still on the row it stood on at the resize, blank rows under it or
    /// not. In its own place, where the box stands ([`Stand::still`]) and
    /// the block ends soon after a resize.
    fn ahead_over(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        growing: Option<&Growing>,
        now: Duration,
    ) {
        let over = self.ahead.as_mut().is_some_and(|a| {
            let ended = |b: &&Block| b.id == a.id && b.ends();
            let other = |g: &Growing| !g.id.is_empty() && g.id != a.id;
            let ended = look.blocks.iter().find(ended);
            if let Some(b) = ended {
                // Its last row took a row as any other.
                a.stand.read(grid, top_of(b, b.y), b.y + b.count, edge);
            }
            ended.is_some() || growing.is_some_and(other)
        });
        if over {
            let a = self.ahead.take();
            // Its last layout is the snapshot.
            self.tail = a.filter(|a| a.laid).map(|a| {
                let old = a.sized.is_some_and(|foot| match region::region(grid) {
                    Ok(r) => r.foot == foot,
                    Err(region::Refuse::Loose) => {
                        region::input(grid).is_some_and(|(top, _)| top == foot)
                    }
                    Err(why) => why == region::Refuse::NoFoot,
                });
                // The layout kept at the resize is its last, the agent's
                // screen drawn for the new size since, unseen: in Tiles' own
                // scroll, no look lays a card out.
                let drawn = a.kept.as_ref().is_some_and(|k| {
                    let (old, redrawn) = k.read(grid, a.sized);
                    k.since.is_some() && !old && redrawn
                });
                let sized = if a.rise == Rise::Ahead {
                    old || drawn
                } else {
                    a.stand.still && (a.resized || now < a.redraw)
                };
                Tail {
                    id: a.id,
                    since: now,
                    mark: 0,
                    at: now,
                    sized,
                }
            });
        }
    }

    /// Out of view over the same box, the block shown ahead is scrolled
    /// away; back in view it may stand where it stood though it has grown.
    fn ahead_away(&mut self, grid: &Grid, look: &Look) {
        if let Some(a) = self.ahead.as_mut().filter(|a| !a.scrolled)
            && let Some(v) = a.view
            && !look.blocks.iter().any(|b| b.id == a.id)
        {
            a.scrolled = region::region(grid).is_ok_and(|r| r.foot == v.region.foot);
        }
    }

    /// The first frame of a card shown ahead.
    fn first_ahead(
        &mut self,
        (grid, look, col): (&Grid, &Look, u16),
        g: &Growing,
        block: &Block,
        now: Duration,
    ) -> Option<Arranged> {
        let card = block.card?.id;
        let rows = g.to - g.from;
        let trial = self.trial.take().filter(|(id, ..)| *id == g.id);
        let plan = match &trial {
            Some((_, _, plan)) => Ok(plan.clone()),
            None => self.plan(grid, look, col),
        };
        let early = plan.and_then(|p| p.show(grid, look, col).map(|early| (p, early)));
        let (plan, early) = match early {
            Ok(both) => both,
            Err(why) if why.in_place() => {
                // A first row can still take text beside its token, which
                // parts it from the block: the card waits for the second.
                if g.typed < 2 {
                    return None;
                }
                self.note(why.name());
                return self.first_loose((grid, usize::from(col)), g, block, now);
            }
            Err(why) => {
                self.note(why.name());
                self.refused = Some(g.id.clone());
                return None;
            }
        };
        // A plan is shown once the block has grown as it says; one of an
        // agent it is proved for, at once.
        if !plan.by_default() {
            let at = trial.map_or(rows, |(_, at, _)| at);
            if rows <= at {
                self.trial = Some((g.id.clone(), at, plan));
                return None;
            }
        }
        let top = look
            .blocks
            .iter()
            .rev()
            .find(|b| b.id == g.id)
            .map_or(0, |b| top_of(b, b.y));
        self.still = None;
        self.keys = None;
        self.enter(card, now);
        let pin = pinned(grid, &early.order, g.to, usize::from(col));
        self.order = early.order;
        self.before = Some(early.grid.clone());
        let redraw = self.sized_until(now);
        // A resize seen just before this frame is one under the card: the
        // agent's box where it stands here, as at a resize while it shows.
        let sized = (redraw > now).then(|| box_top(grid)).flatten();
        self.ahead = Some(Ahead {
            id: g.id.clone(),
            card,
            plan: Some(plan),
            loose: false,
            rise: Rise::Ahead,
            laid: true,
            peak: g.typed,
            typed: (g.typed, g.half),
            last: g.text,
            end: g.text,
            grew: now,
            stop: None,
            top,
            kept: None,
            resized: false,
            sized,
            pin,
            redraw,
            view: view(grid, block, g.to),
            scrolled: false,
            owed: false,
            stand: self.stood,
        });
        let due = now + MOST;
        Some(Arranged {
            grid: Some(early.grid),
            held: false,
            next: Some(self.step_due(now).map_or(due, |n| n.min(due))),
        })
    }

    /// Where the agent's box stands is read at every look as under a card
    /// ([`Stand::read`]), from the last look with no row of a block typed
    /// on. A block that takes no row after its card's first frame has taken
    /// them all by then, in these looks. The lines that settle under a block
    /// that has ended are read as its rows: the box stays under them, or
    /// goes down with them, as under those.
    fn stand(&mut self, grid: &Grid, look: &Look, growing: Option<&Growing>, edge: usize) {
        match growing.and_then(|g| Some((self.typed_piece(look, &g.id)?, g.to))) {
            Some((b, to)) => self.stood.read(grid, top_of(b, b.y), to, edge),
            None => self.stood = Stand::at(grid, 0, 0, edge),
        }
    }

    /// Until when the agent may be drawing its screen for a size change
    /// seen before a card's first frame, which takes it here: `now` with
    /// none, or with one whose [`REDRAW`] is over.
    fn sized_until(&mut self, now: Duration) -> Duration {
        match self.sized.take() {
            Some(Sized::Until(t)) if t > now => t,
            _ => now,
        }
    }

    /// The first frame of a card no plan is shown for: in its block's own
    /// place as the agent lays it out, its rows to come in the blank room
    /// under it ([`loose`]), or on its typed rows alone where that room
    /// would move a notice of the agent's ([`Ahead::loose_layout`]). Nothing
    /// is foretold, so nothing is put right later. The card enters here,
    /// once.
    fn first_loose(
        &mut self,
        (grid, edge): (&Grid, usize),
        g: &Growing,
        block: &Block,
        now: Duration,
    ) -> Option<Arranged> {
        let card = block.card?.id;
        let mut ahead = Ahead {
            id: g.id.clone(),
            card,
            plan: None,
            loose: true,
            rise: Rise::WithAgent,
            laid: true,
            peak: g.typed,
            typed: (g.typed, g.half),
            last: g.text,
            end: g.text,
            grew: now,
            stop: None,
            top: top_of(block, block.y),
            kept: None,
            resized: false,
            sized: None,
            pin: None,
            redraw: self.sized_until(now),
            // In its own place: nothing is laid out ahead, and its view is
            // never read, so a scroll leaves it as it is.
            view: None,
            scrolled: false,
            owed: false,
            stand: self.stood,
        };
        // Where the rows to come would move a notice of the agent's, the card
        // grows with its typed rows alone from this frame, over the agent's
        // own screen: never held blank for it.
        let layout = ahead.loose_layout(grid, block, edge);
        ahead.laid = layout.is_some();
        ahead.pin = layout
            .as_ref()
            .and_then(|(_, order)| pinned(grid, order, g.to, edge));
        self.still = None;
        self.keys = None;
        self.enter(card, now);
        let shown = layout.map(|(shown, order)| {
            self.order = order;
            shown
        });
        self.before = Some(shown.clone().unwrap_or_else(|| grid.clone()));
        self.ahead = Some(ahead);
        let due = now + MOST;
        Some(Arranged {
            grid: shown,
            held: false,
            next: Some(self.step_due(now).map_or(due, |n| n.min(due))),
        })
    }

    /// After a resize, the layout the card shown ahead stood in, at the new
    /// size: while the agent has not drawn its screen for the new size,
    /// which is no screen to lay the card out from, nor to plan from. With
    /// the agent's box at the new size's foot (not `old`), the card moves
    /// once the agent moves the block or its box, or the block grows
    /// [`REDRAW`] or more after the first look at it; a plan is made from
    /// the screen then. On its `old` screen, cut, with room under it, or
    /// with its box on the row it stood on at the resize over the blank rows
    /// the window grew by, none of that does: the agent's rows scroll and
    /// grow there as for the old size, and the card would move again at its
    /// redraw.
    /// [`REDRAW`] passing alone never moves it. The one time that ends it is
    /// the stall, [`MOST`] after the block last grew, which `show_ahead`
    /// reads before this: the block is given up there as any that stops,
    /// and each kept frame wakes by then.
    fn keep_place(
        &mut self,
        ahead: &mut Ahead,
        grid: &Grid,
        top: i32,
        now: Duration,
    ) -> Option<Grid> {
        let kept = ahead.kept.as_mut()?;
        let first = kept.since.is_none();
        if first {
            // Where the kept layout shows the box: where the kept grid has
            // it at its own size, blank rows under it or not. The agent's
            // screen may already be its drawing for the new size, so its
            // own row is no baseline; a kept layout with no box (cut off at
            // a smaller size) has none.
            kept.foot = region::input(&kept.grid).map(|(top, _)| top);
        }
        let bound = *kept.since.get_or_insert(now) + REDRAW;
        // The agent's screen is its old one: what the agent writes there
        // tells nothing of where the block ends. A window grown by fewer
        // rows than may stand under a box: the box still on the row it stood
        // on at the resize, over the rows the window grew by, blank, is on
        // that screen, though a region reads it at the foot. Or the agent
        // has drawn its screen for the new size: its box stands at the foot,
        // on another row than the kept layout shows it.
        let (old, redrawn) = kept.read(grid, ahead.sized);
        let told = !old && (redrawn || top != ahead.top);
        ahead.owed &= !told;
        let drawn = told || (!old && ahead.grew >= bound);
        if drawn {
            ahead.kept = None;
            return None;
        }
        if first {
            self.note("early: kept at a resize");
        }
        let (shown, order) = fitted(&kept.grid, &kept.order, grid);
        ahead.laid = true;
        self.order = order;
        self.before = Some(shown.clone());
        self.keys = None;
        Some(shown)
    }

    /// The last layout of a card shown ahead, while the lines that came under
    /// its block settle: then they show, and it moves once.
    fn hold_tail(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        now: Duration,
    ) -> Option<Arranged> {
        let mut tail = self.tail.take()?;
        let (quiet, most) = self.settle;
        if now >= tail.since + most || self.touched.is_some_and(|t| t >= tail.since) {
            return None;
        }
        let ended = |b: &&Block| b.id == tail.id && b.ends() && !b.folded;
        let b = look.blocks.iter().rfind(ended)?;
        let before = self.before.as_ref().filter(|b| b.rows == grid.rows)?;
        let then = Keys::of(before, edge);
        let own = Keys::of(grid, edge);
        // Below the card, in the layout and in the grid.
        let token = |y: &u16| {
            block::find(&before.chars(*y))
                .iter()
                .any(|t| t.id == tail.id)
        };
        let zone = (0..grid.rows).rfind(token).map_or(0, |y| y + 1);
        let mut to = b.y + b.count;
        while matches!(
            look.rows.get(usize::from(to)),
            Some(Row::Fence(_) | Row::Typing)
        ) {
            to += 1;
        }
        let words = Words { grid, before, edge };
        let kept = (to..grid.rows).find(|y| words.stood((&own, &then), *y, zone))?;
        let Some(new) = (to..kept).rev().find(|y| own.at(*y).is_some()) else {
            // Nothing has come yet.
            self.tail = Some(tail);
            return None;
        };
        let mut hash = DefaultHasher::new();
        own.0
            .get(usize::from(to)..usize::from(kept))
            .hash(&mut hash);
        if tail.mark != hash.finish() {
            (tail.mark, tail.at) = (hash.finish(), now);
        }
        let due = (tail.since + most).min(tail.at + quiet);
        if now >= due {
            return None;
        }
        let g = Growing::space(to, new + 1);
        let fit = own.fit(&then, &g, &Fit::default(), 0, false);
        let order = own.order(&then, &g, &fit, true);
        let shown = own.ordered(&then, &order);
        let moved = (0..grid.rows).any(|y| {
            let empty = shown.at(y).is_some() != then.at(y).is_some();
            empty || (y < fit.foot && words.changed(&order, (&shown, &then), y))
        });
        // After a resize the agent may draw its screen for the new size, its
        // box on another row, while the lines settle: the layout kept from
        // before that drawing would show the box where the old size had it
        // and move it when the settle ends, the clock alone on. The agent's
        // own screen shows from its drawing instead.
        let foot = boxed(grid, new + 1, edge);
        let shifted = foot.is_some_and(|f| rows_of(&order).get(usize::from(f)) != Some(&Some(f)));
        if tail.sized && shifted {
            self.note("settle: resized");
            return None;
        }
        if moved || carried(grid, before, &order, edge) {
            return None;
        }
        self.tail = Some(tail);
        self.settles = true;
        let grid = build(grid, before, &order, edge);
        self.order = rows_of(&order);
        self.keys = Some((edge, shown));
        self.before = Some(grid.clone());
        Some(Arranged {
            grid: Some(grid),
            held: false,
            next: Some(self.step_due(now).map_or(due, |s| s.min(due))),
        })
    }

    /// The agent's grid with the box of a block that stopped short on the
    /// row the card's room put it on ([`Room`]): the rows over the box are
    /// the agent's own, where it has them, and the room between them and
    /// the box is blank. The agent's own lines take the room as they come,
    /// and the box moves only once they have taken it all, with the agent's.
    /// `None` while another block is shown ahead or held, and once the room
    /// is gone, the block is out of view, or the screen is another.
    fn keep_room(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        now: Duration,
    ) -> Option<Arranged> {
        if self.ahead.is_some() || self.still.is_some() {
            return None;
        }
        let end = self.room.as_ref().and_then(|room| {
            let b = self.typed_piece(look, &room.id)?;
            let mut end = b.y + b.count;
            while matches!(
                look.rows.get(usize::from(end)),
                Some(Row::Fence(_) | Row::Typing)
            ) {
                end += 1;
            }
            Some(end)
        });
        let Some(end) = end else {
            self.room = None;
            return None;
        };
        let order: Vec<_> = (0..grid.rows).map(Some).collect();
        let (shown, order) = self.keep_box(grid, (grid, &order), end, edge)?;
        self.order = order;
        self.before = Some(shown.clone());
        self.keys = None;
        Some(Arranged {
            grid: Some(shown),
            held: false,
            next: self.step_due(now),
        })
    }

    /// A layout of `grid`, `shown` with each row's row of the agent's, with
    /// the agent's box under the rows that end over row `from` no higher
    /// than the room kept it ([`Room`]): blank rows over it, as many as the
    /// blank rows under it allow, or as many as the room wants for a box a
    /// shrink cut at the foot ([`Room::under`]). `None` when the layout is to
    /// stand as it is: no room is kept, or it does not show the box; and once
    /// the box stands on that row or under it, the room is gone.
    fn keep_box(
        &mut self,
        grid: &Grid,
        (shown, order): (&Grid, &[Option<u16>]),
        from: u16,
        edge: usize,
    ) -> Option<(Grid, Vec<Option<u16>>)> {
        let room = self.room.as_mut()?;
        let Some(foot) = boxed(grid, from, edge).filter(|_| room.alternate == grid.alternate)
        else {
            self.room = None;
            return None;
        };
        let at = order.iter().position(|r| *r == Some(foot))?;
        let at = u16::try_from(at).ok()?;
        let want = room.pin.saturating_sub(at);
        // Cut at the foot as the kept layout showed it, while the agent's
        // screen is the one it was at the stall.
        let stood = room
            .under
            .is_some_and(|cut| cut == (blank_up(grid, edge), foot, read_from(grid, foot, edge)));
        let by = if stood {
            want
        } else {
            want.min(blank_up(shown, edge))
        };
        if by == 0 || by < want {
            // The room is taken, or the box grows down into the blank rows
            // it stood on (a list, a dialog, more lines typed): the agent's
            // own rows show, the box where the agent has it.
            self.room = None;
            return None;
        }
        room.pin = at + by;
        let mut moved: Vec<From> = (0..at).map(From::Live).collect();
        moved.extend((0..by).map(|_| From::Page));
        moved.extend((at..shown.rows - by).map(From::Live));
        let rows = rows_of(&moved)
            .into_iter()
            .map(|y| y.and_then(|y| order.get(usize::from(y)).copied().flatten()))
            .collect();
        Some((build(shown, shown, &moved, edge), rows))
    }

    /// How many rows the conversation over `g` has moved up as the agent's
    /// view scrolled under the hold: as many as in its last held grid, which
    /// laid rows of the block out, and once the view scrolled there, each
    /// row of the block's that came since too. `None` without such a grid.
    fn scrolled(&self, g: &Growing) -> Option<u16> {
        let s = self.still.as_ref().filter(|s| s.rows > 0)?;
        let since = (g.to - g.from).saturating_sub(s.rows);
        Some(if s.fit.up == 0 {
            0
        } else {
            s.fit.up.saturating_add(since)
        })
    }

    /// Whether the agent's view has scrolled none under the conversation
    /// since the last held grid of the block just revealed, as `g` is typed
    /// under it: that hold saw none scroll, and every line over the block
    /// stands where that grid has it.
    fn unscrolled(&self, grid: &Grid, look: &Look, g: &Growing, edge: usize) -> bool {
        let Some((s, before)) = self.still.as_ref().zip(self.before.as_ref()) else {
            return false;
        };
        let above = |b: &&Block| b.id == s.id && b.ends() && b.y + b.count <= g.from;
        let Some(b) = look.blocks.iter().rfind(above) else {
            return false;
        };
        let (now, then) = (Keys::of(grid, edge), Keys::of(before, edge));
        let text =
            |y: &u16| look.rows.get(usize::from(*y)) == Some(&Row::Text) && now.at(*y).is_some();
        let mut lines = (0..b.y).filter(text).peekable();
        s.rows > 0
            && s.fit.up == 0
            && lines.peek().is_some()
            && lines.all(|y| now.at(y) == then.at(y))
    }

    /// The block shows as far as it is typed, and is not held again.
    fn give_up(&mut self, id: &str) {
        if id.is_empty() {
            // A `[` that never became a token is only text.
            self.stuck = true;
        } else {
            remember(&mut self.cut, id.to_owned());
        }
    }

    /// A hold the window was resized under goes on from what it laid out,
    /// on the main screen, while the agent's box stands on the row it
    /// showed it on: the agent's screen is its old one, and its box, pinned
    /// under the block's rows, did not move with them. After a width change,
    /// only while the rows over the block read as they did: no new wrap.
    fn kept_at_resize(
        &mut self,
        grid: &Grid,
        g: &Growing,
        edge: usize,
        same: bool,
    ) -> Option<Grid> {
        let text = |grid: &Grid, y: u16| {
            let row: String = grid.chars(y).into_iter().collect();
            row.trim_end().to_owned()
        };
        self.resize_held.take().filter(|_| same).and_then(|s| {
            let laid = fitted(&s, &[], grid).0;
            let stands =
                boxed(&laid, g.from, edge).is_some_and(|b| boxed(grid, g.to, edge) == Some(b));
            let wrap = s.cols == grid.cols || (0..g.from).all(|y| text(&s, y) == text(grid, y));
            (stands && wrap).then_some(laid)
        })
    }

    /// Begins a hold for `g`, or goes on with it, the kept screen made again
    /// after a resize as [`Scene::redrawn`] says. Whether there is something
    /// to stand still on. A hold begun [`REDRAW`] after the first look at a
    /// resize or sooner may stand on the agent's screen for the old size, as
    /// one the resize came in ([`Scene::redrawn`]).
    fn begin(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        g: &Growing,
        now: Duration,
    ) -> bool {
        let same = self
            .still
            .as_ref()
            .is_some_and(|s| s.id == g.id || s.id.is_empty());
        if !same {
            // A card dropped this frame: stand on the agent's own screen.
            if let Some(own) = self.unmade.take() {
                self.before = Some(own);
                self.keys = None;
            }
            // Nothing to stand still on: what a session starts with.
            if self.before.is_none() {
                self.give_up(&g.id);
                return false;
            }
            // A held block's rows that go right after the person's wheel, as
            // the view switches from it to the next block's fence, are that
            // wheel's: the new hold takes the old one's peak. Only when some
            // of them went: a block that begins in the very frame another
            // ends with no card known, all its rows in view, is no wheel's.
            let held = self.still.as_ref().map_or(0, |s| s.peak);
            let shown = self.still.as_ref().map_or(0, |s| {
                let old = look.blocks.iter().filter(|b| b.id == s.id);
                old.map(|b| b.first + b.count).max().unwrap_or(0)
            });
            let peak = if follows(self.wheel, now) && shown < held {
                held.max(g.typed)
            } else {
                g.typed
            };
            let sized = self.redraw.is_some_and(|r| now < r);
            if sized && !grid.alternate {
                // Begun while the agent may still be drawing for a new size,
                // on the main screen: the last look's screen may be the old
                // one, cut and grown back blank where the agent has since
                // written its box. The hold stands on the agent's screen as
                // it is now. The alternate screen keeps the last look's
                // screen, as before.
                self.before = None;
                self.keys = None;
            }
            self.still = Some(Still {
                id: g.id.clone(),
                typed: g.typed,
                end: g.end,
                half: false,
                began: now,
                grew: now,
                furthest: g.typed,
                rose: now,
                stop: None,
                peak,
                fewer: None,
                wheeled: false,
                resized: sized,
                drawing: if sized {
                    Drawing::Sized(self.wide)
                } else {
                    Drawing::Done
                },
                pin: None,
                top: Vec::new(),
                made: 0,
                card: None,
                under: None,
                asked: None,
                whole: None,
                working: None,
                fit: Fit::default(),
                rows: 0,
                until: None,
                shown: None,
            });
        }
        let kept_held = self.kept_at_resize(grid, g, edge, same);
        if self.before.is_none() {
            if let Some(laid) = kept_held.filter(|_| !grid.alternate) {
                self.before = Some(laid);
            } else {
                let (pin, drawn) = self.still.as_ref().map_or((0, false), |s| {
                    pinned_head(grid, &s.top, s.pin, g.from, edge)
                });
                let (made, kept) = without(grid, g, edge, self.scrolled(g), pin);
                self.before = Some(made);
                if let Some(s) = self.still.as_mut() {
                    s.made = kept;
                    if s.resized && drawn {
                        s.pin = Some(pin);
                    }
                }
            }
            self.keys = None;
        }
        self.redrawn(grid, g, edge, now);
        if let Some(s) = self.still.as_mut()
            && (!s.resized || s.pin.is_some())
        {
            let cols = edge.min(usize::from(grid.cols));
            s.top = (0..g.from.min(TOP))
                .map(|y| {
                    let row = grid.row(y);
                    chars(&row[..cols.min(row.len())])
                })
                .collect();
        }
        true
    }

    /// The block `id` is held as the agent has its view: the person's wheel,
    /// as `w` tells, is noted, and the block remembered ([`Wheeled`]).
    fn wheeled(&mut self, id: &str, w: &Wheel) {
        if w.scrolled && !w.was {
            self.note("hold: scrolled");
        }
        let other = self.wheeled.as_ref().is_none_or(|w| w.id != id);
        if w.scrolled && other && !id.is_empty() {
            self.wheeled = Some(Wheeled {
                id: id.to_owned(),
                busy: false,
                idle: None,
            });
        }
    }

    /// The hold of `g` on `grid` is over: `over` its length, or the person's
    /// key answered text under it ([`Scene::keyed`]), and `clock` when the
    /// clock alone ended it. The person's wheel in the agent's own view
    /// changes nothing of it: a block scrolled in its hold is held, blank or
    /// revealed as one never scrolled, its card whole and entering with its
    /// last row.
    fn hold_over(
        &mut self,
        (grid, edge): (&Grid, usize),
        g: &Growing,
        (over, clock): (bool, bool),
        note: &'static str,
    ) {
        let Some(still) = self.still.take() else {
            return;
        };
        // The box stays on the row the hold showed it on.
        if clock {
            self.stay(still.shown, grid, g.to, edge);
        }
        let rows = grid.rows;
        // Its place would be the conversation's whole view.
        let fills = still.fills(g, rows);
        if !over || g.id.is_empty() {
            // The person's key answered text the agent drew under it, or
            // it was given up another way: it shows as far as it is typed,
            // its bullet and the harness's label over it with it.
            self.note(if self.keyed {
                "hold: a key"
            } else {
                "hold: stalled"
            });
            self.give_up(&g.id);
            return;
        }
        self.note(note);
        if fills {
            // Its rows stalled, or the hold's four seconds are over, and a
            // blank place would be a blank screen: it shows as far as it is
            // typed.
            self.give_up(&g.id);
            return;
        }
        remember(&mut self.reserved, g.id.clone());
    }

    /// After a key ended a hold: the person answered the screen as it
    /// stands, and what is open on it, a first token half typed too, shows
    /// as far as it is typed. A block the agent begins after it is held as
    /// any other.
    fn show_typed(&mut self, look: &Look) {
        if !std::mem::take(&mut self.keyed) {
            return;
        }
        self.give_up("");
        for b in look.blocks.iter().filter(|b| !b.ends()) {
            self.give_up(&b.id);
        }
    }

    /// After a resize the screen kept is the agent's own as the hold first
    /// saw it, as at the hold's first frame. Until [`REDRAW`] after that
    /// first look, as the early card's place is kept ([`Scene::keep_place`]),
    /// and after it until the block `g` changes, the agent may still be
    /// drawing its screen for the new size, with more of the block or with
    /// its old screen's more first. When the agent was on its alternate
    /// screen at that first look, or its screen keeps its box at the foot of
    /// the main screen, apart from the block (Pi's), what is kept is made
    /// again from each of its screens that has its box on another row than
    /// what is kept, and the hold goes on from the last. There a block that
    /// outgrows the blank rows under it moves no box: the conversation it
    /// pushes down or off the screen is the block's growth the hold keeps
    /// still, and so is a row that turns by itself over the box. On the main
    /// screen a box that follows the conversation (Claude Code's) moves with
    /// the block's growth, and what is kept stays as it would without a
    /// resize. On the alternate screen a width alone moves no box: after
    /// one, what is kept is made again from each screen that has a line over
    /// the box higher than what is kept has it, where the agent's new wrap
    /// pushed it up, so the lines that wrap pushed off its screen go with the
    /// old one ([`rewrapped`]). Rows the block pushed off the screen are not
    /// in it to make again: a place that would open blank over half of the
    /// view or more is given up as typed ([`Scene::hold`]).
    fn redrawn(&mut self, grid: &Grid, g: &Growing, edge: usize, now: Duration) {
        let (before, roomless, redraw) = (self.before.as_ref(), self.room.is_none(), self.redraw);
        let kept = || before.map(|b| boxed(b, g.from, edge));
        let Some(still) = self.still.as_mut() else {
            return;
        };
        let mark = (g.typed, g.half, g.text);
        let (drawing, alternate, wide) = match still.drawing {
            // Past the drawing window, a box at the foot of the main screen
            // that moves is the agent's drawing for a new size all the same,
            // in a hold a resize came in or begun up to `MOST` after one's
            // window: a row typed on its old screen first ends no window
            // there. Not under the room a stopped block kept ([`Room`]).
            Drawing::Done
                if grid.alternate
                    || !roomless
                    || !(still.resized || redraw.is_some_and(|r| still.began < r + MOST))
                    || kept() == Some(boxed(grid, g.to, edge)) =>
            {
                return;
            }
            Drawing::Done => (Drawing::Done, false, false),
            Drawing::Sized(was) => {
                let wide = was.is_some_and(|cols| cols != grid.cols);
                let alt = grid.alternate;
                (Drawing::As(mark, now + REDRAW, alt, wide), alt, wide)
            }
            Drawing::As(m, bound, alt, wide) if m == mark || now < bound => {
                (Drawing::As(mark, bound, alt, wide), alt, wide)
            }
            Drawing::As(.., alt, wide) => (Drawing::Done, alt, wide),
        };
        still.drawing = drawing;
        // On the main screen, a box the agent keeps at the foot apart from
        // the block is laid out anew as on the alternate screen: `OpenCode`'s,
        // or one with a blank row over its gap (Pi's under a short
        // conversation). Not one at the foot of a full view, as Claude
        // Code's, whose box follows the text. `OpenCode`'s box under a
        // conversation shorter than the screen stands over more blank rows
        // than a region reads at the foot: apart from the block all the same.
        let foot = !alternate
            && match region::region(grid) {
                Ok(r) => {
                    let over = r.foot - r.gap;
                    r.foot > g.to
                        && (r.shape == region::Shape::OpenCode
                            || over > g.to && blank(&grid.row(over - 1)[..edge]))
                }
                Err(region::Refuse::Loose) => {
                    region::shape(grid) == Some(region::Shape::OpenCode)
                        && region::input(grid).is_some_and(|(top, _)| top > g.to)
                }
                Err(_) => false,
            };
        if !alternate && !foot {
            return;
        }
        let (pin, drawn) = if alternate {
            pinned_head(grid, &still.top, still.pin, g.from, edge)
        } else {
            (0, false)
        };
        let (made, rows_kept) = without(grid, g, edge, None, pin);
        let at = boxed(&made, g.from, edge);
        let remake = self.before.as_ref().is_none_or(|kept| {
            boxed(kept, g.from, edge) != at
                || (alternate && wide && rewrapped(kept, &made, at, edge))
        });
        if remake {
            self.before = Some(made);
            if alternate {
                still.pin = still.pin.or(drawn.then_some(pin));
                still.made = rows_kept;
            }
            self.keys = None;
        }
    }

    /// The still grid while `g` is typed; `None` when the agent's own shows.
    fn hold(
        &mut self,
        (grid, look, edge): (&Grid, &Look, usize),
        g: &Growing,
        now: Duration,
    ) -> Option<Arranged> {
        if !self.begin((grid, look, edge), g, now) {
            return None;
        }
        let before = self.before.take()?;
        let then = self.keys.take().filter(|(e, _)| *e == edge);
        let then = then.map_or_else(|| Keys::of(&before, edge), |(_, keys)| keys);
        let keys = (Keys::of(grid, edge), then);
        let entrance = self.step_due(now);
        let (wheel, key) = (self.wheel, self.key());
        let still = self.still.as_mut()?;
        still.half |= g.half;
        still.seen(g, now);
        let word = Words {
            grid,
            before: &before,
            edge,
        };
        let lines = (self.line.as_slice(), &self.was);
        still.ask(&word, (&keys.0, &keys.1), g.to, lines, now);
        let (most, long) = still.end(g, grid.rows);
        let mut w = still.wheel(g.typed, now, wheel);
        // The earliest of the other ways a block is given up; a wheel is
        // none, and in the agent's wheeled view what stands under the rows
        // in view is the view's: a notice, or more of the block.
        let under = still.under.filter(|_| !w.scrolled);
        let asked = still.asked.is_some() && !w.scrolled;
        let answered = still.answered(key).filter(|_| asked);
        let other = still.given_up(under, answered);
        let ends = [other, w.shrunk]
            .into_iter()
            .flatten()
            .fold(most, Duration::min);
        let due = g.whole.unwrap_or(ends);
        if now >= due {
            // The person's key ends it before its length, as typed.
            self.keyed = g.whole.is_none() && answered.is_some_and(|t| now >= t);
            // Past its length, and not given up another way.
            let shrunk = w.shrunk.is_some_and(|t| now >= t);
            let past = shrunk || now >= most;
            let over = g.whole.is_none() && past && other.is_none_or(|o| now < o);
            let note = match (shrunk, long) {
                (true, _) => "hold: scrolled",
                (false, true) => "hold: stalled",
                (false, false) => "hold: 4 s",
            };
            self.hold_over((grid, edge), g, (over, over && !shrunk), note);
            return None;
        }
        // A space taken back is a full-screen agent's, as `OpenCode`'s view:
        // on the main screen blank rows under the block are no space, and
        // neither is the room a stopped block kept over the agent's box
        // ([`Room`]) on either screen.
        let taken = grid.alternate && self.room.is_none();
        let mut fit = keys.0.fit(&keys.1, g, &still.fit, still.rows, taken);
        let head = still.hold_head(grid, &mut fit);
        let soon = [entrance, w.due.filter(|_| !w.scrolled)];
        let next = Some(soon.into_iter().flatten().fold(due, Duration::min));
        let order = keys.0.order(&keys.1, g, &fit, true);
        let shown = keys.0.ordered(&keys.1, &order);
        // While a reveal waits only a spinner's row changes over the part
        // that is pinned to the foot: an agent that lays its screen out anew
        // has ended its turn.
        let moved = (0..grid.rows).any(|y| {
            let blank = shown.at(y).is_some() != keys.1.at(y).is_some();
            blank || (y < fit.foot && word.changed(&order, (&shown, &keys.1), y))
        });
        if g.whole.is_some() && moved {
            self.before = Some(before);
            return None;
        }
        let covered = fit.above == 0 && keys.0.texts(fit.head..g.from) >= 3;
        // A hold begun at most FOLLOWS after the person's wheel, with none
        // of its block's rows held yet and none of the conversation above it
        // the snapshot's, is that wheel's: the view moved under it. So is
        // one whose conversation is the snapshot's moved down by whole rows,
        // as a wheel up moves it, however late the agent drew it. Known
        // narrow gap: a burst of the agent's that replaces every row above
        // the fence matches nothing either, so within FOLLOWS of a wheel
        // that moved nothing it loses its hold (shown as the agent has it;
        // nothing tears).
        let sank = || keys.0.sank(&keys.1, g);
        if covered && still.rows == 0 && (follows(wheel, still.began) || sank()) {
            (still.wheeled, w.scrolled) = (true, true);
        }
        let covered = covered && still.rows > 0;
        if w.scrolled || covered || carried(grid, &before, &order, edge) {
            // The person wheeled the agent's view, or none of the
            // conversation is what it was: they scrolled it, or a dialog
            // covers it; or a notice of the harness's stands over rows the
            // hold would move. The agent's grid shows, the block's rows
            // blank where it has them, until it is back; the card comes
            // whole with the block's last row.
            self.wheeled(&g.id, &w);
            self.before = Some(before);
            self.keys = Some((edge, keys.1));
            self.hidden = Some(g.id.clone());
            self.settles |= asked;
            return Some(Arranged {
                grid: None,
                held: true,
                next,
            });
        }
        let keys_shown = shown;
        let mut shown = build(grid, &before, &order, edge);
        // The conversation's view, under what is pinned at its top.
        let view = if fit.foot > fit.head {
            fit.foot - fit.head
        } else {
            grid.rows - fit.head
        };
        if still.resized && blank_from(&shown, head, edge) * 2 >= view {
            // What stood went with the old size: the rows over the agent's
            // new screen are not known, and the block's would open blank at
            // the top of the view, half of it or more. It shows as far as it
            // is typed.
            self.still = None;
            self.note("hold: resized, as typed");
            self.give_up(&g.id);
            return None;
        }
        (still.fit, still.rows, still.until) = (fit, g.to - g.from, Some(due));
        // What the hold lays out is what the next held grid must not move: a
        // line typed with the block's first row is in it, and may leave the
        // agent's own grid while the block grows. The box a stopped block's
        // room kept lower is shown there, and the hold goes on from its own.
        let kept = self.keep_box(grid, (&shown, &rows_of(&order)), g.to, edge);
        self.keys = Some((edge, keys_shown));
        self.before = Some(shown.clone());
        (shown, self.order) = kept.unwrap_or_else(|| (shown, rows_of(&order)));
        (self.standing, self.settles) = (true, self.settles || asked);
        Some(Arranged {
            grid: Some(shown),
            held: true,
            next,
        })
    }
}

/// The engine frame an entrance that began at `since` shows, and when the
/// next is due; `None` once it has settled. Its moving frames after the first
/// come `late` later, as its first did ([`Scene::landed`]); the settled card,
/// as large a write as the reveal, is made as early as the reveal was late,
/// but no sooner than [`super::pipe::FLOOR`] after its last frame was due.
fn step_at(
    clock: Clock,
    now: Duration,
    (since, late): (Duration, Duration),
) -> Option<(u8, Duration)> {
    let Clock {
        frames,
        picks,
        stride,
        ..
    } = clock;
    let moving = frames.checked_sub(2).filter(|m| *m > 0 && picks > 0)?;
    // The frames shown are spread evenly, over the entrance and in time;
    // main's, of an entrance drawn at 60 fps, are every `stride`-th.
    let pick = |j: u8| match stride {
        0 | 1 => u16::from(j) * u16::from(moving) / u16::from(picks),
        _ => (u16::from(j) + 1) * u16::from(stride) - 1,
    };
    let at = |j: u8| due_at(clock, j, (since, late));
    let j = (0..picks).rev().find(|j| *j == 0 || at(*j) <= now)?;
    let next = at(j + 1);
    (now < next).then(|| (1 + u8::try_from(pick(j)).unwrap_or(u8::MAX - 1), next))
}

/// When pick `j` of an entrance that began at `since` is due, `picks` the
/// settled card ([`step_at`]): its moving frames after the first `late`
/// later, as its first was; the settled card as early as the reveal was
/// late, but no sooner than [`super::pipe::FLOOR`] after its last frame.
fn due_at(
    Clock { lasts, picks, .. }: Clock,
    j: u8,
    (since, late): (Duration, Duration),
) -> Duration {
    let picks = picks.max(1);
    let frame = lasts / u32::from(picks);
    let t = since + lasts * u32::from(j) / u32::from(picks);
    match j {
        0 => t,
        _ if j == picks => t + late.saturating_sub(frame.saturating_sub(super::pipe::FLOOR)),
        _ => t + late,
    }
}

/// The pick after `shown` an entrance may not go past ([`Scene::keep_pace`]):
/// the next of main's frames. Each frame played is main's at 50 ms, and so
/// is each of a card that plays main's frames alone at 60 fps (a `stride`);
/// where every frame drawn `split` to each of main's plays, main's frame `k`
/// is the engine's `split * k`, pick `split * k - 1` (ADR-104). The settled
/// card ends every entrance.
fn kept(
    Clock {
        frames,
        picks,
        stride,
        ..
    }: Clock,
    shown: u8,
    split: u8,
) -> u8 {
    let every = stride <= 1 && split > 1 && picks == frames.saturating_sub(2);
    let after = shown.saturating_add(1);
    let next = if every {
        (after..picks)
            .find(|j| (u16::from(*j) + 1) % u16::from(split) == 0)
            .unwrap_or(picks)
    } else {
        after
    };
    next.min(picks)
}

/// A due card: its id, the line it stands under since the agent's turn
/// ended with no block and since when, and whether its block's rows have
/// been on the agent's screen.
type DueCard = (CardId, Option<(Anchor, Duration)>, Typed);

/// Whether the rows of a due card's block have been on the agent's screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Typed {
    /// Not yet.
    Not,
    /// They are now.
    On,
    /// They were, and none has been since then.
    Off(Duration),
}

/// Adds `item`, at most [`REMEMBERED`] of them.
fn remember<T: PartialEq>(list: &mut VecDeque<T>, item: T) {
    if list.contains(&item) {
        return;
    }
    if list.len() >= REMEMBERED {
        list.pop_front();
    }
    list.push_back(item);
}

/// Whether a row from `from` down shows the agent's turn going on.
fn working(grid: &Grid, from: u16) -> bool {
    (from..grid.rows).any(|y| {
        let row: String = grid.chars(y).into_iter().collect();
        WORKING.iter().any(|w| row.contains(w))
    })
}

/// Whether a row from `from` down shows Pi's spinner and [`SPINNING`].
fn spinning(grid: &Grid, from: u16) -> bool {
    (from..grid.rows).any(|y| {
        let row: String = grid.chars(y).into_iter().collect();
        row.char_indices().any(|(i, c)| {
            let after = &row[i + c.len_utf8()..];
            ('\u{2800}'..='\u{28ff}').contains(&c) && after.starts_with(SPINNING)
        })
    })
}

fn blank(row: &[Cell]) -> bool {
    row.iter().all(|c| c.text.is_blank())
}

/// The blank rows of `grid` from row `y` down, left of `edge`.
fn blank_from(grid: &Grid, y: u16, edge: usize) -> u16 {
    let rows = (y..grid.rows).take_while(|y| blank(&grid.row(*y)[..edge]));
    u16::try_from(rows.count()).unwrap_or(u16::MAX)
}

/// The blank rows of `grid` at its foot, left of `edge`.
fn blank_up(grid: &Grid, edge: usize) -> u16 {
    let rows = (0..grid.rows)
        .rev()
        .take_while(|y| blank(&grid.row(*y)[..edge]));
    u16::try_from(rows.count()).unwrap_or(u16::MAX)
}

/// The agent's box under a block whose rows end over row `from`: the first
/// row of the last stretch of rows with text, left of `edge`, at `from` or
/// under it; or, when that stretch begins inside the agent's input box, as
/// under Pi's, whose input row between its rules is blank, the box's first
/// row. `None` when there is no such stretch.
fn boxed(grid: &Grid, from: u16, edge: usize) -> Option<u16> {
    boxed_rows(grid, from, edge).map(|(top, _)| top)
}

/// [`boxed`], and the first row of that last stretch: the row a layout of
/// the agent's screen shows, where it may leave out blank rows inside the
/// box above it (Pi's input row).
fn boxed_rows(grid: &Grid, from: u16, edge: usize) -> Option<(u16, u16)> {
    let text = |y: &u16| !blank(&grid.row(*y)[..edge]);
    let last = (from..grid.rows).rfind(text)?;
    let first = (from..=last).rev().take_while(text).last()?;
    let top = match region::input(grid) {
        Some((top, end)) if from <= top && top < first && first <= end => top,
        _ => first,
    };
    Some((top, first))
}

/// Whether the agent's screen `made`, its block taken out, has a line over
/// its box at `at` (over its foot with none) higher than the screen `kept`
/// has it: after a width alone, its drawing for the new width, where lines
/// wrapped anew push those over them up. The block's growth leaves every
/// line with text where it stood, the blank rows of the block's place over
/// it, or moves it down with the rows pinned at the top, and a row that
/// turns by itself stays on its row.
fn rewrapped(kept: &Grid, made: &Grid, at: Option<u16>, edge: usize) -> bool {
    fn text(g: &Grid, y: u16, edge: usize) -> Option<&[Cell]> {
        g.row(y).get(..edge).filter(|r| !blank(r))
    }
    let over = at.unwrap_or(made.rows).min(kept.rows);
    let text = |g, y| text(g, y, edge);
    (0..over).any(|y| {
        text(made, y).is_some_and(|row| {
            let lower = |k: u16| text(kept, k).is_some_and(|k| same_text(row, k));
            text(kept, y).is_none_or(|k| !same_text(row, k)) && (y + 1..over).any(lower)
        })
    })
}

/// Whether two rows have the same text, whatever its style.
fn same_text(a: &[Cell], b: &[Cell]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.text == b.text)
}

/// The screen row a layout of `order` shows the agent's box under a block
/// that ends over row `from` on: when it is lower than the agent has it,
/// the room over it for the block's rows to come put it there.
///
/// Read from where the layout shows the stretch's first row, so that a
/// layout that leaves out a blank row inside the box (Pi's input row)
/// gives the row the whole box stands on under it.
fn pinned(grid: &Grid, order: &[Option<u16>], from: u16, edge: usize) -> Option<u16> {
    let (top, first) = boxed_rows(grid, from, edge)?;
    let at = order.iter().position(|r| *r == Some(first))?;
    let at = u16::try_from(at).ok()?.checked_sub(first - top)?;
    (at > top).then_some(at)
}

/// The room a card shown ahead keeps for its block's rows at its stall
/// ([`Room`]), where its layout put the agent's box lower; with the blank
/// rows under the box, the agent's row of it and what its rows read, where a
/// layout kept at a resize put it lower than those rows let it go.
fn stalled_room(ahead: &Ahead, grid: &Grid, g: &Growing, edge: usize) -> Option<Room> {
    let pin = ahead.pin?;
    let under = blank_up(grid, edge);
    let cut = boxed(grid, g.to, edge)
        .filter(|foot| ahead.kept.is_some() && pin.saturating_sub(*foot) > under);
    Some(Room {
        id: g.id.clone(),
        pin,
        alternate: grid.alternate,
        under: cut.map(|foot| (under, foot, read_from(grid, foot, edge))),
    })
}

/// What `grid`'s rows from row `y` down read, left of `edge`: to the end of
/// the agent's input box ([`region::input`]) where `y` is in it, so a row
/// the harness turns by itself under the box (`OpenCode`'s working row) is
/// not read.
fn read_from(grid: &Grid, y: u16, edge: usize) -> u64 {
    let mut hash = DefaultHasher::new();
    let last = region::input(grid)
        .filter(|(top, end)| *top <= y && y <= *end)
        .map_or(grid.rows, |(_, end)| end + 1);
    for y in y..last {
        grid.chars(y).get(..edge).hash(&mut hash);
    }
    hash.finish()
}

/// [`pinned`] for a layout kept from before a resize ([`Scene::keep_place`]):
/// only where `shown` has, on that row, the agent's box row as the agent has
/// it now. A layout of an old screen may show other rows there. It was laid
/// out `cols` wide: where the window is wider now, it shows the agent's rows
/// as the old width cut them (Pi's rules), so only those columns are read.
fn kept_pin(
    (shown, cols): (&Grid, u16),
    grid: &Grid,
    order: &[Option<u16>],
    from: u16,
    edge: usize,
) -> Option<u16> {
    let at = pinned(grid, order, from, edge)?;
    let (top, first) = boxed_rows(grid, from, edge)?;
    let on = at + (first - top);
    let cut = edge.min(usize::from(cols));
    (on < shown.rows && shown.row(on)[..cut] == grid.row(first)[..cut]).then_some(at)
}

/// Whether half the lines over row `end` are the snapshot's, in their place
/// or moved up.
fn stood(grid: &Grid, before: &Grid, end: u16, edge: usize) -> bool {
    let (own, then) = (Keys::of(grid, edge), Keys::of(before, edge));
    let texts = own.texts(0..end);
    let held = |y: &u16| {
        let key = own.at(*y);
        key.is_some() && (*y..then.rows()).any(|t| then.at(t) == key)
    };
    texts > 0 && (0..end).filter(held).count() * 2 >= texts
}

/// Whether some row of the agent's is shown in another place.
fn placed(order: &[From]) -> bool {
    order.iter().enumerate().any(|(y, f)| match f {
        From::Live(from) => usize::from(*from) != y,
        From::Kept(_) | From::Page => false,
    })
}

/// Each row's row of the agent's grid.
fn rows_of(order: &[From]) -> Vec<Option<u16>> {
    let live = |f: &From| match f {
        From::Live(y) => Some(*y),
        From::Kept(_) | From::Page => None,
    };
    order.iter().map(live).collect()
}

/// Two grids, to tell a spinner's row from one that changed.
struct Words<'a> {
    grid: &'a Grid,
    before: &'a Grid,
    edge: usize,
}

impl Words<'_> {
    /// Whether row `y` stood in the snapshot, on row `zone` or under it, its
    /// spinner and numbers not counted.
    fn stood(&self, keys: (&Keys, &Keys), y: u16, zone: u16) -> bool {
        let (own, then) = keys;
        let key = own.at(y);
        let word = first_word(&self.grid.row(y)[..self.edge]);
        key.is_some()
            && (zone..self.grid.rows).any(|z| {
                then.at(z) == key
                    || (word.is_some() && word == first_word(&self.before.row(z)[..self.edge]))
            })
    }

    /// Whether row `y` is the person's `line` as the agent's box echoes it:
    /// within the box's border and after its prompt, a run of what they
    /// typed, spaces aside, as a wide character's right half is one; or the
    /// prompt alone, their line emptied.
    fn echoes(&self, y: u16, line: &[char]) -> bool {
        let border = |c: &char| matches!(c, '│' | '┃' | '|');
        let row = chars(&self.grid.row(y)[..self.edge]);
        let row: Vec<char> = row.into_iter().filter(|c| *c != ' ').collect();
        let end = row.iter().rposition(|c| !border(c)).map_or(0, |e| e + 1);
        let at = row[..end].iter().position(|c| !border(c)).unwrap_or(end);
        let line: Vec<char> = line.iter().filter(|c| **c != ' ').copied().collect();
        let run = |text: &[char]| !text.is_empty() && line.windows(text.len()).any(|w| w == text);
        match &row[at..end] {
            ['>' | '❯' | '›', rest @ ..] => rest.is_empty() || run(rest),
            text => run(text),
        }
    }

    /// The rows with the blank ones of `run` taken out, when that is the
    /// grid that was shown.
    fn still(&self, keys: (&Keys, &Keys), (from, to): (u16, u16)) -> Option<Vec<From>> {
        let (own, then) = keys;
        let g = Growing::space(from, to);
        let fit = own.fit(then, &g, &Fit::default(), 0, false);
        let order = own.order(then, &g, &fit, true);
        let shown = own.ordered(then, &order);
        let cursor = order
            .iter()
            .position(|f| *f == From::Live(self.grid.cursor.row));
        let moved = (0..self.grid.rows)
            .any(|y| Some(usize::from(y)) != cursor && self.changed(&order, (&shown, then), y));
        (placed(&order) && !moved).then_some(order)
    }

    /// The same for the rows of `run` that its gap has grown by, when words
    /// have come with them: the words show. What stands under the gap is the
    /// row under the longest stretch that is as it was.
    fn trimmed(&self, keys: (&Keys, &Keys), (from, to): (u16, u16)) -> Option<Vec<From>> {
        let (own, then) = keys;
        let rows = self.grid.rows;
        let word = |grid: &Grid, y: u16| first_word(&grid.row(y)[..self.edge]);
        let alike = |y: u16, t: u16| match (own.at(y), then.at(t)) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a == b || word(self.grid, y).is_some_and(|w| Some(w) == word(self.before, t))
            }
            _ => false,
        };
        let length = |t: u16| {
            let run =
                (0..rows).take_while(|i| to + i < rows && t + i < rows && alike(to + i, t + i));
            run.count()
        };
        let under = (0..rows)
            .filter(|t| to < rows && then.at(*t).is_some() && length(*t) > 0)
            .max_by_key(|t| (length(*t), *t))?;
        let gap = (0..under)
            .rev()
            .take_while(|t| then.at(*t).is_none())
            .count();
        let more = (to - from).checked_sub(u16::try_from(gap).ok()?)?;
        if more == 0 || gap == usize::from(under) {
            return None;
        }
        let g = Growing::space(to - more, to);
        let fit = own.fit(then, &g, &Fit::default(), 0, false);
        let order = own.order(then, &g, &fit, false);
        // The conversation over it is the one that was shown.
        (fit.above > 0 && placed(&order)).then_some(order)
    }

    /// Whether row `y` of the grid built in `order`, whose rows' keys are
    /// the first of `keys`, shows another thing than it did.
    fn changed(&self, order: &[From], keys: (&Keys, &Keys), y: u16) -> bool {
        let (a, b) = (keys.0.at(y), keys.1.at(y));
        let word = |grid: &Grid, y: u16| first_word(&grid.row(y)[..self.edge]);
        let now = match order.get(usize::from(y)) {
            Some(From::Live(y)) => word(self.grid, *y),
            Some(From::Kept(y)) => word(self.before, *y),
            _ => None,
        };
        a != b && (a.is_none() || b.is_none() || now.is_none() || now != word(self.before, y))
    }
}

/// A row's first word of letters and where it starts: what stays of a
/// status line whose spinner and numbers turn.
fn first_word(row: &[Cell]) -> Option<(usize, String)> {
    let row = chars(row);
    let at = row.iter().position(|c| c.is_alphabetic())?;
    let word: String = row[at..].iter().take_while(|c| c.is_alphabetic()).collect();
    (word.chars().count() >= 3).then_some((at, word))
}

/// Where the card's first row is when `b`'s is on row `y`.
fn top_of(b: &Block, y: u16) -> i32 {
    i32::from(y) - i32::from(b.first)
}

/// The layout `kept`, of another size, at `grid`'s: the rows and columns both
/// have, the rest the page's colour; and each shown row's row of the agent's.
fn fitted(kept: &Grid, order: &[Option<u16>], grid: &Grid) -> (Grid, Vec<Option<u16>>) {
    let mut out = grid.clone();
    let blank = Cell::blank(page(kept, usize::from(kept.cols)));
    let (rows, cols) = (kept.rows.min(grid.rows), kept.cols.min(grid.cols));
    let width = usize::from(grid.cols);
    for (y, to) in (0..grid.rows).zip(out.cells.chunks_mut(width)) {
        let from = if y < rows {
            &kept.row(y)[..usize::from(cols)]
        } else {
            &[]
        };
        for (x, cell) in to.iter_mut().enumerate() {
            *cell = from.get(x).copied().unwrap_or(blank);
        }
        mend(to, usize::from(cols));
    }
    out.cursor = kept.cursor;
    if kept.cursor.row >= grid.rows || kept.cursor.col >= grid.cols {
        out.cursor.row = kept.cursor.row.min(grid.rows - 1);
        out.cursor.col = kept.cursor.col.min(grid.cols - 1);
        out.cursor.shown = false;
    }
    let order = if order.is_empty() {
        (0..kept.rows).map(Some).collect()
    } else {
        order.to_vec()
    };
    let order = (0..usize::from(grid.rows))
        .map(|y| order.get(y).copied().flatten().filter(|r| *r < grid.rows))
        .collect();
    (out, order)
}

/// `grid` with the rows of `b` that are to come put in under those it has,
/// and each row's row of the agent's. They take the longest stretch of blank
/// rows under it but one. Where it may `rise` ahead, what stands over them
/// goes up for the rest; where only with the agent, nothing goes up before
/// the agent takes it there, and the rest of its rows are cut: it stops at
/// that room, and no other row is given up. A blank row is one that shows
/// nothing but the page: an empty row in a colour of its own, as over the
/// line of Codex's input box, is the box's, and is never taken.
fn loose(grid: &Grid, b: &Block, edge: usize, rise: Rise) -> (Grid, Vec<Option<u16>>) {
    let end = b.y + b.count;
    let half = end < grid.rows && half_typed(grid, end, edge);
    let below = end + u16::from(half);
    let more = b.total.saturating_sub(b.first + b.count);
    let mut made = Grid::blank(more, grid.cols);
    for n in 0..more {
        let row = token_row(grid, b, b.first + b.count + 1 + n);
        let at = usize::from(n) * usize::from(grid.cols);
        if let Some(to) = made.cells.get_mut(at..at + row.len()) {
            to.copy_from_slice(&row);
        }
    }
    let need = more.saturating_sub(below - end);
    let page = super::frame::page_of(&grid.cells);
    let blank = |y: u16| predict::empty(&grid.row(y)[..edge], page);
    // The longest blank stretch under it: one row of it stays, unless it is
    // the screen's own foot.
    let mut best = (0, below);
    let mut y = below;
    while y < grid.rows {
        let run = (y..grid.rows).take_while(|y| blank(*y)).count();
        let run = u16::try_from(run).unwrap_or(u16::MAX);
        let room = match (y + run == grid.rows, run) {
            (true, 0..=2) | (_, 0) => 0,
            (true, _) => run,
            (false, _) => run - 1,
        };
        if room > best.0 {
            best = (room, y);
        }
        y += run.max(1);
    }
    let take = need.min(best.0);
    if rise == Rise::Ahead {
        let up = usize::from(need - take);
        let mut order: Vec<From> = (0..end).map(From::Live).collect();
        order.extend((0..more).map(From::Kept));
        order.extend((below..best.1).map(From::Live));
        order.extend((best.1 + take..grid.rows).map(From::Live));
        order.drain(..up.min(order.len()));
        order.truncate(usize::from(grid.rows));
        let rows = rows_of(&order);
        return (build(grid, &made, &order, edge), rows);
    }
    // A row typed in part is one of them too.
    let mut order: Vec<From> = (0..end).map(From::Live).collect();
    order.extend((0..more - need + take).map(From::Kept));
    order.extend((below..best.1).map(From::Live));
    order.extend((best.1 + take..grid.rows).map(From::Live));
    order.truncate(usize::from(grid.rows));
    let rows = rows_of(&order);
    (build(grid, &made, &order, edge), rows)
}

/// `grid` with the rows of block `id` in order, where they are not: for a
/// moment while its window is dragged, an agent's screen is its old one cut
/// and written over at the new size, and a block's rows stand as 27, 9, 21.
/// Each row the agent gives the block is the card's row that many rows
/// under its topmost one, so the card stands from the block's top as the
/// agent has it, in order, over every row the agent gives it. A row past
/// the card's last is blank. No row moves. `None` when its rows are in
/// order. Only for a block no other copy of stands on the screen: a card
/// ahead.
fn in_order(grid: &Grid, id: &str, edge: usize) -> Option<Grid> {
    let mut rows: Vec<(u16, block::Token)> = Vec::new();
    for y in 0..grid.rows {
        let row = grid.row(y);
        let left = chars(row.get(..edge).unwrap_or(row));
        let mine = block::find(&left).into_iter().filter(|t| t.id == id);
        rows.extend(mine.map(|t| (y, t)));
    }
    if rows.windows(2).all(|w| w[0].1.row < w[1].1.row) {
        return None;
    }
    let (y0, t0) = rows.first()?;
    let top = i32::from(*y0) - i32::from(t0.row);
    let mut out = grid.clone();
    let cols = usize::from(grid.cols);
    for (y, t) in &rows {
        let at = usize::from(*y) * cols + t.col;
        let Some(cells) = out.cells.get_mut(at..at + block::TOKEN_LEN) else {
            continue;
        };
        let style = cells[0].style;
        let n = u16::try_from(i32::from(*y) - top)
            .ok()
            .filter(|n| *n <= t.rows);
        let token = n.map(|n| format!("[tile:{id} {n:02}/{:02}]", t.rows));
        let mut text = token.as_deref().unwrap_or("").chars();
        for cell in cells {
            *cell = Cell::blank(style.bg);
            if let Some(c) = text.next() {
                cell.style = style;
                cell.text = super::types::Text::new(c.encode_utf8(&mut [0; 4]));
            }
        }
    }
    Some(out)
}

/// Whether a layout of `order` moves a row of `grid` that something lies
/// over at its right, as a full-screen harness's notice. On the main screen
/// a line's text moves with it, as the terminal scrolls whole lines: a
/// status line's right half is its own. A rule across the row, as an input
/// box's, moves with it too and does not count.
fn moves_notice(grid: &Grid, order: &[Option<u16>], edge: usize) -> bool {
    if !grid.alternate {
        return false;
    }
    let page = super::frame::page_of(&grid.cells);
    order.iter().zip(0..).any(|(from, y)| match from {
        Some(at) if *at != y => grid
            .row(*at)
            .get(..edge)
            .is_some_and(|row| predict::noticed(row, page, false)),
        _ => false,
    })
}

/// Row `n` of block `b`, from 1, as the agent draws those it has typed.
fn token_row(grid: &Grid, b: &Block, n: u16) -> Vec<Cell> {
    let mut row = grid.row(b.y + b.count.max(1) - 1).to_vec();
    let col = usize::from(b.col);
    let style = row.get(col).map(|c| c.style).unwrap_or_default();
    let border = |c: &Cell| matches!(c.text.as_str(), "│" | "┃" | "|");
    // A bullet stands before the first row alone; a border before each.
    for cell in row.iter_mut().take(col) {
        if !cell.text.as_str().starts_with(is_box) {
            *cell = Cell::blank(cell.style.bg);
        }
    }
    for cell in row.iter_mut().skip(col + block::TOKEN_LEN) {
        if !border(cell) {
            *cell = Cell::blank(cell.style.bg);
        }
    }
    let token = format!("[tile:{} {n:02}/{:02}]", b.id, b.total);
    for (cell, c) in row.iter_mut().skip(col).zip(token.chars()) {
        *cell = Cell::blank(style.bg);
        cell.style = style;
        if c != ' ' {
            cell.text = super::types::Text::new(c.encode_utf8(&mut [0; 4]));
        }
    }
    row
}

/// Whether `b` is a leftover of the block over it: it begins inside the
/// block, and a piece of the same block higher up already shows its rows or
/// later ones, as a row of the old screen that a resize left at the foot.
fn stale(look: &Look, b: &Block) -> bool {
    let over = |o: &Block| o.id == b.id && o.y < b.y && o.first + o.count > b.first;
    b.first > 0 && look.blocks.iter().any(over)
}

/// Whether an upper piece of the block that `b` is the end of stands over
/// it, one row or more between.
fn parted(look: &Look, b: &Block) -> bool {
    let upper = |o: &Block| o.id == b.id && o.y < b.y && !o.ends() && o.first + o.count <= b.first;
    b.first > 0 && look.blocks.iter().any(upper)
}

/// Whether a lower piece of the block that `b` is the top of ends it, one row
/// or more between.
fn ends_under(look: &Look, b: &Block) -> bool {
    let lower = |o: &Block| o.id == b.id && o.y > b.y && o.ends() && b.first + b.count <= o.first;
    look.blocks.iter().any(lower)
}

/// Whether row `y` reads `[` and no more.
fn lone_bracket(grid: &Grid, y: u16, edge: usize) -> bool {
    let row = &grid.row(y)[..edge];
    let mut text = row.iter().filter(|c| !c.text.is_blank());
    matches!((text.next(), text.next()), (Some(c), None) if c.text.as_str() == "[")
}

/// Whether row `y` ends in a half-typed token.
fn half_typed(grid: &Grid, y: u16, edge: usize) -> bool {
    let row = chars(&grid.row(y)[..edge]);
    block::partial(&row).is_some()
}

/// Whether what is half typed on row `y` is the person's, in the agent's
/// box: the cursor's row, or one that begins with a prompt.
fn prompt(grid: &Grid, y: u16, edge: usize) -> bool {
    let row = chars(&grid.row(y)[..edge]);
    let first = row.iter().find(|c| !matches!(c, ' ' | '│' | '┃' | '|'));
    (grid.cursor.shown && grid.cursor.row == y) || matches!(first, Some('>' | '❯' | '›'))
}

/// Whether a row is a bare code fence.
fn closing(row: &[char]) -> bool {
    let text: String = row.iter().collect();
    let text = text.trim();
    text.len() >= 3 && text.bytes().all(|b| b == b'`')
}

/// A quick hash: an agent that makes two rows equal in it moves only its own
/// rows.
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u8(*b);
        }
        self.write_u8(0xff);
    }

    fn write_u8(&mut self, b: u8) {
        let mixed = self.0.rotate_left(5) ^ u64::from(b);
        self.0 = mixed.wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

/// A grid's rows as keys: equal rows have equal keys.
#[derive(Debug)]
struct Keys(Vec<Option<u64>>);

impl Keys {
    /// Left of `edge`; a blank row has none.
    fn of(grid: &Grid, edge: usize) -> Self {
        let key = |y: u16| {
            let row = &grid.row(y)[..edge];
            if blank(row) {
                return None;
            }
            let mut hash = Mix(0);
            for c in row {
                let s = &c.style;
                if c.text.is_blank() {
                    hash.write_u8(c.width);
                } else {
                    hash.write(c.text.as_str().as_bytes());
                }
                // Nearly every cell of a conversation.
                if (s.fg, s.bg, s.attrs) != (Colour::Default, Colour::Default, 0) {
                    (s.fg, s.bg, s.attrs).hash(&mut hash);
                }
            }
            Some(hash.finish())
        };
        Self((0..grid.rows).map(key).collect())
    }

    /// Those of the grid built in `order`.
    fn ordered(&self, before: &Keys, order: &[From]) -> Self {
        let key = |f: &From| match f {
            From::Live(y) => self.at(*y),
            From::Kept(y) => before.at(*y),
            From::Page => None,
        };
        Self(order.iter().map(key).collect())
    }

    fn rows(&self) -> u16 {
        u16::try_from(self.0.len()).unwrap_or(u16::MAX)
    }

    fn at(&self, y: u16) -> Option<u64> {
        self.0.get(usize::from(y)).copied().flatten()
    }

    fn texts(&self, rows: std::ops::Range<u16>) -> usize {
        rows.filter(|y| self.at(*y).is_some()).count()
    }

    /// How alike row `y` is to row `then` of `before`: equal text, or text
    /// on both. A spinner's row changes and stays in its place.
    fn alike(&self, y: u16, before: &Keys, then: Option<u16>) -> (usize, usize) {
        match (self.at(y), then.and_then(|t| before.at(t))) {
            (Some(a), Some(b)) if a == b => (1, 1),
            (Some(_), Some(_)) => (0, 1),
            _ => (0, 0),
        }
    }

    /// Whether the conversation over `g` is the snapshot's moved down by
    /// whole rows, as the person's wheel up in the agent's own view moves
    /// it: from the first of its rows that is the snapshot's so many rows
    /// up, every row down to the block is, two of them text or more. Rows
    /// over that first one are new to the view, or pinned at its top.
    fn sank(&self, before: &Keys, g: &Growing) -> bool {
        (1..g.from).any(|d| {
            let moved = |y: u16| before.at(y - d);
            let own = |y: &u16| self.at(*y).is_some() && self.at(*y) == moved(*y);
            (d..g.from).find(own).is_some_and(|first| {
                (first..g.from).all(|y| self.at(y) == moved(y)) && self.texts(first..g.from) >= 2
            })
        })
    }

    /// The key of row `y` when it is text the snapshot does not have.
    fn new_text(&self, y: u16, before: &Keys) -> Option<u64> {
        self.at(y).filter(|k| !before.0.contains(&Some(*k)))
    }

    /// What has moved since the snapshot, by the most rows that are still
    /// its own. Equal fits go to the one nearest the last, grown by as many
    /// rows as the block. With `taken`, while a block is held on the
    /// alternate screen and no stopped block's room is kept, blank rows the
    /// agent opened beside it may have gone.
    fn fit(&self, before: &Keys, g: &Growing, last: &Fit, had: u16, taken: bool) -> Fit {
        let rows = self.rows();
        let add = |a: (usize, usize), b: (usize, usize)| (a.0 + b.0, a.1 + b.1);
        let mut fit = Fit::default();
        // Above: rows up to `head` stay, those under it have moved up. Only
        // equal rows tell; text under text is everywhere in a conversation.
        let guess = last.up + (g.to - g.from).saturating_sub(had);
        let mut best = (0, 0);
        for up in 0..rows {
            let stay = |y: u16| self.alike(y, before, Some(y)).0;
            let moved = |y: u16| self.alike(y, before, y.checked_add(up)).0;
            // Some row under the head has moved, or nothing has.
            let mut left: usize = (0..g.from).map(moved).sum();
            let mut score = left;
            let mut top = (score, 0);
            // Every row since that head is text the snapshot has nowhere.
            let mut fresh = true;
            for y in 0..if up == 0 { 0 } else { g.from } {
                left -= moved(y);
                score = score + stay(y) - moved(y);
                fresh &= self.new_text(y, before).is_some();
                // An equal score that keeps such a row where it stands: the
                // snapshot's row in its place would hide what the agent
                // shows, as a line the harness draws over a row of its box.
                if left > 0 && (score > top.0 || score == top.0 && fresh) {
                    top = (score, y + 1);
                    fresh = true;
                }
            }
            let near = usize::from(rows) - usize::from(up.abs_diff(guess).min(rows));
            if top.0 > 0 && (top.0, near) > best {
                best = (top.0, near);
                (fit.up, fit.head, fit.above) = (up, top.1, top.0);
            }
        }
        // Moved down instead, as many as the blank rows over the block that
        // have gone: a space the agent opened and took back as the block's
        // rows came. Rows up to `head` stay, those `sink` under it are new.
        // The snapshot's rows where the block now is show again, so they
        // must be blank too; when a line there went, the conversation is
        // shown moved down as the agent moved it, and the line gone.
        let mut sunk = Fit::default();
        let went = (g.from..g.to).any(|y| before.at(y).is_some());
        for sink in 1..=if taken { g.from } else { 0 } {
            if (g.from - sink..g.from).any(|y| before.at(y).is_some()) {
                break;
            }
            let stay = |y: u16| self.alike(y, before, Some(y)).0;
            let moved = |y: u16| self.alike(y, before, y.checked_sub(sink)).0;
            let mut score: usize = (sink..g.from).map(moved).sum();
            let mut top = (score, 0);
            for head in 1..=g.from - sink {
                score = score + stay(head - 1) - moved(head - 1 + sink);
                if score > top.0 {
                    top = (score, head);
                }
            }
            if top.0 > sunk.above.max(fit.above) {
                (sunk.head, sunk.above, sunk.sink, sunk.went) = (top.1, top.0, sink, went);
            }
        }
        // Rows equal at the top are left where they are.
        while fit.up > 0
            && fit.head < g.from
            && self.at(fit.head).is_some()
            && self.at(fit.head) == before.at(fit.head)
        {
            fit.head += 1;
        }
        // Only blank rows are left above: they moved as the rest did.
        if fit.above == 0 && had > 0 && self.texts(0..g.from) == 0 {
            fit.up = guess;
        }
        // Below: rows up to `foot` have moved down, those from it stay; or
        // up, when the agent took back blank rows it opened under the block.
        // Equal fits go to the nearest.
        let stay = |y: u16| self.alike(y, before, Some(y));
        let all = (g.to..rows).map(stay).fold((0, 0), add);
        let (mut best, mut foot, mut down, mut rise) = (all, g.to, 0, 0);
        for d in 1..=g.to.max(rows - g.to) {
            if d <= g.to {
                let mut score = all;
                for y in g.to..rows {
                    let (s, m) = (stay(y), self.alike(y, before, y.checked_sub(d)));
                    score = (score.0 + m.0 - s.0, score.1 + m.1 - s.1);
                    if score > best {
                        (best, foot, down, rise) = (score, y + 1, d, 0);
                    }
                }
            }
            // Only blank rows can go: the snapshot's under the block, and the
            // agent's that came over what stays; and only when what is over
            // the block stays or has moved down.
            let fixed = taken && (fit.up == 0 && fit.above > 0 || sunk.sink > 0);
            if !fixed || g.to + d >= rows || (g.to..g.to + d).any(|y| before.at(y).is_some()) {
                continue;
            }
            let mut score = all;
            for y in g.to..rows - d {
                let (s, m) = (stay(y), self.alike(y, before, Some(y + d)));
                score = (score.0 + m.0 - s.0, score.1 + m.1 - s.1);
                if score > best && self.texts(y + 1..y + 1 + d) == 0 {
                    (best, foot, down, rise) = (score, y + 1, 0, d);
                }
            }
        }
        // All of it, when nothing after is where it was.
        if down > 0 && !(foot..rows).any(|y| stay(y).0 > 0) {
            foot = rows;
        }
        fit.stands = (foot..rows).any(|y| stay(y).0 > 0);
        fit.floor = (foot..rows).find(|y| stay(*y).1 > 0).unwrap_or(rows);
        (fit.foot, fit.down, fit.rise) = (foot, down, rise);
        // The conversation over the block has moved down only when nothing
        // under it has.
        if sunk.sink > 0 && down == 0 {
            (fit.up, fit.head, fit.above, fit.sink) = (0, sunk.head, sunk.above, sunk.sink);
            if sunk.went {
                (fit.sink, fit.went) = (0, true);
            }
        }
        fit
    }

    /// The held grid's rows.
    fn order(&self, before: &Keys, g: &Growing, fit: &Fit, beside: bool) -> Vec<From> {
        let rows = self.rows();
        let typed = g.to - g.from;
        // Blank rows the agent opened beside the block go with it, as many
        // as it took to move what stands around it this far.
        let extra = if beside {
            (fit.up + fit.down).saturating_sub(typed)
        } else {
            0
        };
        let gap = (fit.head..g.from)
            .rev()
            .take_while(|y| self.at(*y).is_none());
        let over = u16::try_from(gap.count()).unwrap_or(0).min(extra);
        let gap = (g.to..rows).take_while(|y| self.at(*y).is_none());
        let under = u16::try_from(gap.count()).unwrap_or(0).min(extra - over);
        let foot = fit.foot.max(g.to + under);
        let out = typed + over + under;
        let up = if fit.above > 0 {
            fit.up.min(out)
        } else {
            // Nothing above tells. Where the block stands was free, so
            // nothing made room for it; else the conversation did.
            let vacant = (g.from..g.to).all(|y| before.at(y).is_none());
            let none = vacant && self.texts(fit.head..g.from) > 0;
            if none {
                0
            } else {
                out.saturating_sub(fit.down)
            }
        };
        let down = fit.down.min(out - up);
        // Rows that stood free where the block now is, and those of a space
        // taken back under it: they are the snapshot's again.
        let free = out - up - down + fit.rise + fit.sink;
        // Rows the conversation moved for another reason are shown moved.
        let shift = if fit.above > 0 { fit.up - up } else { 0 };
        let kept = |y: u16| {
            if y < before.rows() {
                From::Kept(y)
            } else {
                From::Page
            }
        };
        // Those of a line that went are blank.
        let free_row = |y: u16| if fit.went { From::Page } else { kept(y) };
        let mut order: Vec<From> = (0..fit.head).map(From::Live).collect();
        order.extend((fit.head..fit.head + up).map(|y| kept(y + shift)));
        // Above the first row that is the snapshot's own, the conversation
        // is the snapshot's: what stands there now is new, such as a prompt
        // pinned once it has scrolled away.
        let own = |y: &u16| self.at(*y).is_some() && self.at(*y) == before.at(y + fit.up);
        let until = g.from - over;
        let first = (fit.head..until).find(own).unwrap_or(fit.head);
        let first = if up > 0 { first } else { fit.head };
        order.extend((fit.head..first).map(|y| kept(y + fit.up)));
        order.extend((first + fit.sink..until).map(From::Live));
        let at = u16::try_from(order.len()).unwrap_or(u16::MAX);
        order.extend((at..at.saturating_add(free)).map(free_row));
        order.extend((g.to + under..foot).map(From::Live));
        order.extend((foot - down..foot).map(kept));
        order.extend((foot + fit.rise..rows).map(From::Live));
        order
    }
}

/// A snapshot where there is none that fits, as after a resize: the grid
/// with the block's rows taken out, what that frees on the page's colour.
/// With `up`, the rows the hold saw the agent's view scroll under the
/// conversation, on the main screen with a blank row at its foot, as Claude
/// Code's: the block pushed what is under it down and scrolled the view by
/// those rows, so the conversation stays as many rows under the agent's, on
/// the page's colour over it, and what is under the block moves up by the
/// rest. A blank foot alone tells nothing: Claude Code keeps its cursor's
/// row blank there once its conversation scrolls too. Nor does `up` count
/// where more blank rows stand right under the block than it has rows: the
/// block took blank rows and moved nothing, so the blank rows close up
/// under the conversation and what stands under them, as a box pinned to
/// the foot over a blank row, stays where the agent has it.
fn without(grid: &Grid, g: &Growing, edge: usize, up: Option<u16>, pin: u16) -> (Grid, u16) {
    let out = g.to - g.from;
    let blank_at = |y: &u16| blank(&grid.row(*y)[..edge]);
    let bare = (g.to..grid.rows).next_back().is_some_and(|y| blank_at(&y));
    let free = (g.to..grid.rows).take_while(blank_at).count();
    if let Some(up) = up.filter(|_| !grid.alternate && bare && free <= usize::from(out)) {
        let up = usize::from(up.min(out));
        let mut order = vec![From::Page; up];
        order.extend((0..g.from).map(From::Live));
        order.extend((g.to..grid.rows).map(From::Live));
        order.extend(std::iter::repeat_n(From::Page, usize::from(out) - up));
        return (build(grid, grid, &order, edge), 0);
    }
    let free = (g.to..grid.rows).take_while(blank_at).count();
    let (head, foot) = if free > usize::from(out) {
        (0, u16::try_from(free).unwrap_or(0))
    } else {
        (out, 0)
    };
    let pin = if grid.alternate && head > 0 {
        pin.min(g.from)
    } else {
        0
    };
    let mut order: Vec<From> = (0..pin).map(From::Live).collect();
    order.extend(std::iter::repeat_n(From::Page, usize::from(head)));
    order.extend((pin..g.from).map(From::Live));
    order.extend((g.to..g.to + foot).map(From::Live));
    if head == 0 {
        order.extend(std::iter::repeat_n(From::Page, usize::from(out)));
    }
    order.extend((g.to + foot..grid.rows).map(From::Live));
    (build(grid, grid, &order, edge), pin)
}

/// The colour most rows begin on.
fn page(grid: &Grid, edge: usize) -> Colour {
    let mut counts: Vec<(Colour, usize)> = Vec::new();
    for y in 0..grid.rows {
        let Some(bg) = grid.row(y).first().filter(|_| edge > 0).map(|c| c.style.bg) else {
            continue;
        };
        match counts.iter_mut().find(|(c, _)| *c == bg) {
            Some((_, n)) => *n += 1,
            None => counts.push((bg, 1)),
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map_or(Colour::Default, |(c, _)| c)
}

/// `grid` with its rows left of `edge` in `order`, and its cursor with them.
fn build(grid: &Grid, before: &Grid, order: &[From], edge: usize) -> Grid {
    let mut out = grid.clone();
    let page = Cell::blank(page(grid, edge));
    let cols = usize::from(grid.cols);
    let empty = vec![page; edge];
    for (y, from) in order.iter().enumerate() {
        let row = match from {
            From::Live(y) => grid.row(*y),
            From::Kept(y) => before.row(*y),
            From::Page => &empty,
        };
        let Some(to) = out.cells.get_mut(y * cols..(y + 1) * cols) else {
            break;
        };
        if let Some(row) = row.get(..edge) {
            to[..edge].copy_from_slice(row);
        }
        mend(to, edge);
    }
    let at = order.iter().position(|f| *f == From::Live(grid.cursor.row));
    match at.and_then(|y| u16::try_from(y).ok()) {
        Some(y) => out.cursor.row = y,
        None => out.cursor.shown = false,
    }
    out
}

/// Whether rows in `order` would carry a box the harness keeps at its place
/// on the screen, as `OpenCode`'s notice after a copy: moved with a row of
/// `grid` under it, or kept from the snapshot `before` after it has gone.
fn carried(grid: &Grid, before: &Grid, order: &[From], edge: usize) -> bool {
    order.iter().zip(0..).any(|(from, y)| match from {
        From::Live(at) => *at != y && grid.row(*at).get(..edge).is_some_and(notice),
        From::Kept(at) => before.row(*at).get(..edge).is_some_and(notice),
        From::Page => false,
    })
}

/// The rows to keep at the top of a screen made again after a resize, and
/// whether the agent has drawn for the new size.
fn pinned_head(
    grid: &Grid,
    top: &[Vec<char>],
    had: Option<u16>,
    from: u16,
    edge: usize,
) -> (u16, bool) {
    if let Some(n) = had {
        return (n.min(from), true);
    }
    if top.is_empty() {
        return (0, false);
    }
    let cols = usize::from(grid.cols).min(edge);
    let cut = |row: &[char]| -> Vec<char> { row[..row.len().min(cols)].to_vec() };
    let text = |row: &[char]| -> String {
        let at = row
            .iter()
            .position(|c| c.is_alphanumeric())
            .unwrap_or(row.len());
        row[at..].iter().collect::<String>().trim_end().to_owned()
    };
    let rows = from.min(u16::try_from(top.len()).unwrap_or(u16::MAX));
    let same = (0..rows).all(|y| {
        let live = cut(&grid.chars(y));
        let old = cut(&top[usize::from(y)]);
        text(&live) == text(&old)
    });
    if same {
        return (rows.min(1), false);
    }
    let words = |row: &[char]| -> Option<Vec<String>> {
        let at = row.iter().position(|c| c.is_alphabetic())?;
        let text: String = row[at..].iter().collect();
        Some(text.split_whitespace().map(str::to_owned).collect())
    };
    let n = (0..rows)
        .take_while(|y| {
            let live = cut(&grid.chars(*y));
            let old = cut(&top[usize::from(*y)]);
            let (Some(a), Some(b)) = (words(&live), words(&old)) else {
                return false;
            };
            a.starts_with(&b) || b.starts_with(&a)
        })
        .count();
    (u16::try_from(n).unwrap_or(u16::MAX), true)
}

/// Whether a harness's box stands over `row` at its right, past a gap after
/// the conversation's own line, as `OpenCode`'s notice after a copy. A line
/// in the last column is none: Pi's scrollbar, on every row of a scrolled
/// view.
fn notice(row: &[Cell]) -> bool {
    let half = row.len() / 2;
    let mut gap = 0;
    for (x, c) in row.iter().enumerate() {
        if c.text.is_blank() {
            gap += 1;
            continue;
        }
        let boxed = c.text.as_str().starts_with(is_box) && x + 1 < row.len();
        if x >= half && gap >= predict::GAP && boxed {
            return true;
        }
        gap = 0;
    }
    false
}

/// Empties half of a wide character cut at `edge`.
fn mend(row: &mut [Cell], edge: usize) {
    let half = |c: Option<&Cell>| c.is_some_and(|c| c.width == 0);
    if edge == 0 || edge >= row.len() {
        return;
    }
    if row[edge - 1].width == 2 && !half(row.get(edge)) {
        row[edge - 1] = Cell::blank(row[edge - 1].style.bg);
    }
    if half(row.get(edge)) && row[edge - 1].width != 2 {
        row[edge] = Cell::blank(row[edge].style.bg);
    }
}

#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;
