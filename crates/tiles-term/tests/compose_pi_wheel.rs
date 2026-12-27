//! A wheel in a hold under Pi: Pi 1.7.0 with a scripted model, recorded in
//! kitty 0.32.2 (`fixtures/compose/wheel/pi.txt`: Pi's setup, the first
//! chart's card, then from Pi's repaint after a drag to the second chart's
//! card). The person wheels up 3 and down 6 while the second chart's block of
//! 43 rows is typed; Pi's view stays scrolled, with its own scrollbar in the
//! screen's last column and 'Jump to latest message' under the conversation,
//! until Ctrl+End. In Pi's scrolled view the block grows row by row, and
//! Pi's turn ends ('Working' gone) with the block's last rows still out of
//! its view, until Ctrl+End shows them. While it is typed, the rows Pi shows
//! of it are blank on our screen, with Pi's own lines and scrollbar on them;
//! its card comes whole when the block is: with its last row, or when Pi's
//! turn ends with the block in its view, entering, every step of main's
//! entrance in order and whole in each. Every row Pi shows of a whole block
//! is on our screen as the card's own row of it, at the token's column, as
//! Pi has it, and never blank; a row Pi draws its own line over, as 'Jump to
//! latest message', shows that line. Pi's screen is judged as a terminal
//! shows it: an update Pi has begun, at its end.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe, SYNC_WAIT};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, Band, CardId, Frame, Rec};
use tiles_term::compose::{card_id, log, logged_ids, sink};

/// What Pi writes under a scrolled view.
const SCROLLED: &str = "Jump to latest message";
/// What Pi shows after its spinner while its turn goes on.
const WORKING: &str = "Working";
/// How often Pi turns its spinner while its turn goes on. Its sign gone for
/// no longer is a read that ended in the middle of its redraw, not the end
/// of its turn.
const TICK: Duration = Duration::from_millis(80);
/// The longest a row of a block Pi shows may be off our screen or out of
/// its place, in Pi's scrolled view or while no block is typed or held: the
/// scene's own wait for a scroll (100 ms) and a frame or two.
const MOST: Duration = Duration::from_millis(300);
/// The longest an entering card may stand out of its place, in the frames
/// judged: one of main's frames, as Pi's screen read in the middle of its
/// redraw may be a row or two off ours. More is a card the person sees
/// arrive in the wrong place.
const PLACE: Duration = Duration::from_millis(60);

/// Pi 1.7.0 in kitty 0.51.1, a held card's block whole on Pi's screen: at
/// 39.414 s Pi begins an update that moves the block two rows up, and its
/// bytes come in three reads over 100 ms; the card enters at 39.464 s, in
/// the middle of them, and a second update moves the block two rows more.
/// Cut from a recorded session: its cards, and 36.65 s to 39.70 s, which
/// begins with an update in which Pi draws its whole screen.
const IN_UPDATE: &str = "kitty/pi-entry-in-update.txt";

fn fixture_at(name: &str) -> String {
    let path = format!(
        "{}/../../fixtures/compose/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).expect("the fixture")
}

fn fixture() -> String {
    fixture_at("wheel/pi.txt")
}

fn log_text() -> Vec<u8> {
    log::from_text(fixture().as_bytes()).expect("a text log")
}

fn in_update() -> Vec<u8> {
    log::from_text(fixture_at(IN_UPDATE).as_bytes()).expect("a text log")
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

/// A block row on Pi's own screen.
struct Token {
    /// Its card.
    card: CardId,
    /// Its screen row.
    y: u16,
    /// The token's column: the card's left edge.
    col: u16,
    /// What stands on the row but the token.
    rest: String,
    /// Its number in the block, from 1; 0 when it reads none.
    n: u16,
    /// Whether it is the block's last.
    last: bool,
}

/// The column of the token on row `y` of `screen`.
fn column(screen: &vt100::Screen, y: u16) -> Option<u16> {
    let cols = screen.size().1;
    (0..cols).find(|x| {
        "[tile:".chars().zip(*x..).all(|(want, x)| {
            screen
                .cell(y, x)
                .is_some_and(|c| c.contents() == want.to_string())
        })
    })
}

/// The card a token's `id` names: as the log recorded it, before or since
/// cards had ids of their own ([`logged_ids`]), or, while it is not known
/// yet, as this build names it.
fn card_of(id: &str, known: &BTreeMap<CardId, (u16, u16)>) -> Option<CardId> {
    logged_ids(id)
        .find(|c| known.contains_key(c))
        .or_else(|| card_id(id))
}

/// Pi's screen as a terminal shows it: an update Pi has begun shows whole
/// at its end, the screen it found till then, as our pipe reads it; one
/// open [`SYNC_WAIT`] shows as it stands.
#[derive(Default)]
struct Shown {
    /// When the bytes being read came.
    at: Duration,
    /// The screen Pi's open update found, and when it began.
    before: Option<(vt100::Screen, Duration)>,
}

impl vt100::Callbacks for Shown {
    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        i1: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        c: char,
    ) {
        if i1 != Some(b'?') || !params.contains(&&[2026][..]) {
            return;
        }
        match c {
            'h' => {
                let at = self.at;
                self.before.get_or_insert_with(|| (screen.clone(), at));
            }
            'l' => self.before = None,
            _ => {}
        }
    }
}

/// Pi's screen at `now`, as a terminal shows it.
fn seen(agent: &vt100::Parser<Shown>, now: Duration) -> &vt100::Screen {
    match &agent.callbacks().before {
        Some((screen, since)) if now.saturating_sub(*since) < SYNC_WAIT => screen,
        _ => agent.screen(),
    }
}

/// Each block row on Pi's `screen`.
fn token_rows(screen: &vt100::Screen, known: &BTreeMap<CardId, (u16, u16)>) -> Vec<Token> {
    let cols = screen.size().1;
    let mut out = Vec::new();
    for (y, row) in screen.rows(0, cols).enumerate() {
        let Some(at) = row.find("[tile:") else {
            continue;
        };
        let id = row.get(at + 6..at + 12).unwrap_or_default();
        let end = (at + block::TOKEN_LEN).min(row.len());
        let rest = format!("{}{:w$}{}", &row[..at], "", &row[end..], w = end - at);
        let count = row.get(at + 13..at + 18).unwrap_or_default();
        let (n, of) = count.split_once('/').unwrap_or_default();
        let Ok(y) = u16::try_from(y) else {
            continue;
        };
        if let (Some(card), Some(col)) = (card_of(id, known), column(screen, y)) {
            out.push(Token {
                card,
                y,
                col,
                rest: rest.trim_end().to_string(),
                n: n.parse().unwrap_or(0),
                last: !n.is_empty() && n == of,
            });
        }
    }
    out
}

/// Whether `c` is one of the box-drawing characters a scrollbar is made of.
fn lines(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

/// Whether band `b` stands on `t`: its card's own row of the block, at the
/// token's column.
fn on(b: &Band, t: &Token) -> bool {
    b.card == t.card
        && (b.row..b.row + b.rows).contains(&t.y)
        && b.col == t.col
        && (t.n == 0 || b.first + (t.y - b.row) + 1 == t.n)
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

/// A stretch of frames in which a block row Pi shows was not on our screen
/// as it should be: a whole block's as its card's row in its place, a typed
/// block's blank; or a card's row stood where Pi has none of its block.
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
    agent: vt100::Parser<Shown>,
    open: Option<Hole>,
    holes: Vec<Hole>,
    /// The stretch of frames now showing an entering card out of its place,
    /// and every one before.
    away: Option<Hole>,
    misplaced: Vec<Hole>,
    /// Frames drawn while Pi's view was scrolled.
    scrolled: usize,
    /// When Pi first showed a row of each card's block that was not its
    /// last: the block is typed in the recording.
    typed: BTreeMap<CardId, Duration>,
    /// When Pi first showed each card's last row.
    last_row: BTreeMap<CardId, Duration>,
    /// When Pi last showed its turn going on.
    working: Option<Duration>,
    /// Each stretch Pi's sign of its turn going on was gone ([`gaps`]).
    gaps: Vec<(Duration, Duration)>,
    /// When Pi's turn was over with rows of each card's block in its view
    /// and its last row not: the block is whole in Pi's, out of its view.
    over: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, and its entrance's step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// The entrance steps each card showed, in order, each once, and its
    /// settled step. A frame's step is the lowest of the card's copies: a
    /// chart written twice has a settled copy beside the entering one.
    steps: BTreeMap<CardId, (Vec<u8>, u8)>,
    /// A typed block's card on our screen before its last row, or a card
    /// that came cut.
    faults: Vec<String>,
    now: Duration,
    /// The fault put into each frame read, and how many it changed.
    tamper: Tamper,
    tampered: usize,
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

    /// Each card's entrance step in frame `f`.
    fn step(&mut self, f: &Frame) {
        for b in &f.bands {
            let step = f
                .bands
                .iter()
                .filter(|o| o.card == b.card)
                .map(|o| o.step)
                .min();
            let (seen, _) = self
                .steps
                .entry(b.card)
                .or_insert_with(|| (Vec::new(), b.steps));
            if seen.last() != step.as_ref() {
                seen.extend(step);
            }
        }
    }

    /// Pi's turn is over at `now`, its sign gone for longer than a
    /// [`TICK`], with its view `scrolled`: each block of `rows` it showed
    /// going on since it was first typed is whole, its last row in view or
    /// not. Its sign is read from Pi's live screen, not the one shown, as
    /// [`gaps`] reads it read by read, so the sign is gone here exactly
    /// inside a gap; the rows and the view are the ones shown.
    fn turn(&mut self, rows: &[Token], now: Duration, scrolled: bool) {
        let over = |(from, to): &(Duration, Duration)| {
            (*from..*to).contains(&now) && to.saturating_sub(*from) > TICK
        };
        if working(self.agent.screen()) {
            self.working = Some(now);
        } else if let Some(seen) = self
            .working
            .filter(|_| scrolled && self.gaps.iter().any(over))
        {
            for t in rows {
                let since = self.typed.get(&t.card).is_some_and(|from| *from <= seen);
                if since && !self.last_row.contains_key(&t.card) {
                    self.over.entry(t.card).or_insert(now);
                }
            }
        }
    }

    /// Our frame at `now` against Pi's screen.
    fn look(&mut self, now: Duration) {
        let screen = seen(&self.agent, now);
        let scrolled = screen.contents().contains(SCROLLED);
        let rows = token_rows(screen, &self.cards.known);
        for t in &rows {
            if t.last {
                self.last_row.entry(t.card).or_insert(now);
            } else if !self.last_row.contains_key(&t.card) {
                self.typed.entry(t.card).or_insert(now);
            }
        }
        self.turn(&rows, now, scrolled);
        let (last_row, over) = (&self.last_row.clone(), &self.over.clone());
        let Some(shown) = self.pipe.shown() else {
            return;
        };
        let mut f = shown.clone();
        let typed = |c: CardId| {
            let last = done(last_row, over, c);
            self.typed
                .get(&c)
                .is_some_and(|from| last.is_some_and(|l| *from < l))
        };
        let typing = self
            .typed
            .keys()
            .any(|c| done(last_row, over, *c).is_none());
        self.tampered += usize::from(self.tamper.put(&mut f, typed, typing));
        let f = &f;
        self.step(f);
        // A card is whole in each frame of its entrance, the first too.
        let mut entering: Vec<CardId> = f
            .bands
            .iter()
            .filter(|b| b.step < b.steps || !self.first_band.contains_key(&b.card))
            .map(|b| b.card)
            .collect();
        entering.sort_unstable();
        entering.dedup();
        for b in &f.bands {
            self.first_band.entry(b.card).or_insert((now, b.step));
            if self.typed.contains_key(&b.card) && done(last_row, over, b.card).is_none() {
                self.faults.push(format!(
                    "{now:?}: card {} at step {}, rows {}..{}, before its block was whole{}",
                    b.card,
                    b.step,
                    b.first,
                    b.first + b.rows,
                    if scrolled { ", Pi's view scrolled" } else { "" }
                ));
            }
        }
        // The card's own row of the block, at the token's column, or the
        // line Pi drew over it, as Pi has it; its scrollbar alone is no
        // line.
        let words = |rest: &str| rest.chars().any(|c| !c.is_whitespace() && !lines(c));
        let shown = |t: &Token| {
            f.bands.iter().any(|b| on(b, t)) || (words(&t.rest) && ours(f, t.y) == t.rest)
        };
        // A whole block's rows are the card's; a typed block's are blank
        // where the token stands, Pi's own lines kept.
        let right = |t: &Token| {
            if done(last_row, over, t.card).is_some() {
                shown(t)
            } else {
                ours(f, t.y) == t.rest
            }
        };
        // A card comes whole: in each frame of its entrance it shows as
        // many of its rows as Pi shows of its block but under Pi's own
        // lines. Pi's screen may be read in the middle of its redraw, a row
        // or two off ours, so rows are counted here, and a row out of place
        // is a hole, which may last a frame or two.
        for &card in &entering {
            let mut of: Vec<u16> = rows
                .iter()
                .filter(|t| t.card == card && !words(&t.rest))
                .map(|t| t.n)
                .collect();
            of.sort_unstable();
            of.dedup();
            let has: u16 = f
                .bands
                .iter()
                .filter(|b| b.card == card)
                .map(|b| b.rows)
                .sum();
            if usize::from(has) < of.len() {
                self.faults.push(format!(
                    "{now:?}: card {card} came cut, {has} rows of the {} Pi shows",
                    of.len()
                ));
            }
        }
        // No card's row stands where Pi has none of its block.
        let stray = off(f.bands.iter(), &rows);
        // Judged while Pi's view is scrolled, and in Pi's own view
        // whenever no block is typed or held: while one is, our
        // conversation holds still as Pi's moves up, from the block's
        // opening line on, before any row of it.
        let missing = rows.iter().filter(|t| !right(t)).count() + stray;
        self.scrolled += usize::from(scrolled);
        let judged = scrolled || !(typing || f.held);
        stretch(
            &mut self.open,
            &mut self.holes,
            judged.then_some(missing),
            now,
        );
        // An entering card stands in its place in each frame judged, each
        // of its rows on its own row of the block: a card a row off for a
        // few steps of its entrance is no hole a frame or two long.
        let off = off(f.bands.iter().filter(|b| entering.contains(&b.card)), &rows);
        stretch(
            &mut self.away,
            &mut self.misplaced,
            judged.then_some(off),
            now,
        );
    }
}

/// How many rows of `bands` stand where the agent has no row of their
/// block: each must stand on its own row of it, at the token's column.
fn off<'a>(bands: impl Iterator<Item = &'a Band>, rows: &[Token]) -> usize {
    bands
        .map(|b| {
            (b.row..b.row + b.rows)
                .filter(|y| !rows.iter().any(|t| t.y == *y && on(b, t)))
                .count()
        })
        .sum()
}

/// Carries the stretch of frames `open` on with `wrong` rows at `now`, or
/// closes it into `done` when the frame is right or not judged (`None`).
fn stretch(open: &mut Option<Hole>, done: &mut Vec<Hole>, wrong: Option<usize>, now: Duration) {
    match wrong.filter(|n| *n > 0) {
        Some(n) => {
            let hole = open.get_or_insert(Hole {
                from: now,
                to: now,
                rows: 0,
            });
            hole.to = now;
            hole.rows = hole.rows.max(n);
        }
        None => {
            if let Some(mut hole) = open.take() {
                hole.to = now;
                done.push(hole);
            }
        }
    }
}

/// `bytes`, a log, through the pipe on the kitty placeholder sink, each
/// frame read with `tamper` put into it.
fn replay(bytes: &[u8], tamper: Tamper) -> Lab {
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
        agent: vt100::Parser::new_with_callbacks(size.0, size.1, 0, Shown::default()),
        open: None,
        holes: Vec::new(),
        away: None,
        misplaced: Vec::new(),
        scrolled: 0,
        typed: BTreeMap::new(),
        last_row: BTreeMap::new(),
        working: None,
        gaps: gaps(&recs, size),
        over: BTreeMap::new(),
        first_band: BTreeMap::new(),
        steps: BTreeMap::new(),
        faults: Vec::new(),
        now: Duration::ZERO,
        tamper,
        tampered: 0,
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
                lab.agent.callbacks_mut().at = *at;
                lab.agent.process(b);
                let _ = lab.pipe.feed(b, *at);
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    lab.run(end);
    stretch(&mut lab.open, &mut lab.holes, None, end);
    stretch(&mut lab.away, &mut lab.misplaced, None, end);
    lab
}

/// When the block of `card` was whole: Pi showed its last row, or its turn
/// was over with the block in its view.
fn done(
    last_row: &BTreeMap<CardId, Duration>,
    over: &BTreeMap<CardId, Duration>,
    card: CardId,
) -> Option<Duration> {
    [last_row.get(&card), over.get(&card)]
        .into_iter()
        .flatten()
        .copied()
        .min()
}

/// Each stretch Pi's sign of its turn going on was gone in `recs`, a log
/// on a screen of `size`: from the read that took it away to the one that
/// brought it back, or for good.
fn gaps(recs: &[(Duration, Rec<'_>)], size: (u16, u16)) -> Vec<(Duration, Duration)> {
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let (mut on, mut gone, mut out) = (false, None, Vec::new());
    for (at, rec) in recs {
        match *rec {
            Rec::Resize { rows, cols } => agent.screen_mut().set_size(rows, cols),
            Rec::Out(b) => agent.process(b),
            _ => continue,
        }
        let now_on = working(agent.screen());
        if on && !now_on {
            gone = Some(*at);
        } else if let (true, Some(from)) = (now_on, gone) {
            out.push((from, *at));
            gone = None;
        }
        on = now_on;
    }
    out.extend(gone.map(|from| (from, Duration::MAX)));
    out
}

/// Whether Pi shows its turn going on: its spinner, then "Working".
fn working(screen: &vt100::Screen) -> bool {
    let cols = screen.size().1;
    screen.rows(0, cols).any(|row| {
        row.char_indices().any(|(i, c)| {
            let after = &row[i + c.len_utf8()..];
            ('\u{2800}'..='\u{28ff}').contains(&c) && after.starts_with(&format!(" {WORKING}"))
        })
    })
}

/// The cards of blocks typed in the recording, each with the time its
/// block was whole.
fn typed(lab: &Lab) -> Vec<(CardId, Duration)> {
    lab.typed
        .iter()
        .filter_map(|(card, from)| Some((*card, *from, done(&lab.last_row, &lab.over, *card)?)))
        .filter(|(_, from, last)| from < last)
        .map(|(card, _, last)| (card, last))
        .collect()
}

/// What is wrong with a typed block's card: it came early, late, or
/// without its whole entrance, every step of it in order.
fn entrance(lab: &Lab, card: CardId, last: Duration) -> Option<String> {
    match lab.first_band.get(&card) {
        None => Some(format!(
            "card {card} never came; its block whole at {last:?}"
        )),
        Some(&(first, _)) if first < last || first > last + MOST => Some(format!(
            "card {card} first at {first:?}, its block whole at {last:?}"
        )),
        Some(&(_, step)) if step != 1 => Some(format!("card {card} came at step {step}")),
        Some(_) => {
            let (seen, steps) = lab.steps.get(&card)?;
            let skip = seen.windows(2).find_map(|w| match *w {
                [from, to] if to != from + 1 => Some((from, to)),
                _ => None,
            });
            if let Some((from, to)) = skip {
                Some(format!(
                    "card {card}'s entrance went from step {from} to {to}: {seen:?}"
                ))
            } else {
                let reached = seen.last().copied().unwrap_or_default();
                (reached != *steps)
                    .then(|| format!("card {card}'s entrance stopped at step {reached} of {steps}"))
            }
        }
    }
}

/// A fault put into every frame the judge reads, as a product with it would
/// draw that frame: the judge must fail each. The typed block's card is the
/// one each moves or cuts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tamper {
    /// The frame as the product drew it.
    None,
    /// The card a row off.
    Row,
    /// The card a column off.
    Col,
    /// Its entrance goes from its first step straight to settled.
    SkipMid,
    /// Its entrance stops a step short of settled.
    StopShort,
    /// Its first frame shows half its rows.
    CutFirst,
    /// It comes four rows a step until settled.
    RowsIn,
    /// Whole at its first step, then half its rows until settled.
    CutMid,
    /// Every other card is hidden while a block is typed.
    HideWhole,
    /// A row off in its first four steps only, about 200 ms of its entrance.
    HalfEnterRow,
    /// A card whose block came whole in one read shows settled for one step
    /// in the middle of its entrance.
    FlashWhole,
}

impl Tamper {
    /// Puts the fault into `f`, `typed` telling the card of a block typed
    /// in the recording whose last row has come, `typing` whether a block
    /// is being typed; whether it changed the frame.
    fn put(self, f: &mut Frame, typed: impl Fn(CardId) -> bool, typing: bool) -> bool {
        let before = f.bands.clone();
        if self == Self::HideWhole && typing {
            f.bands.retain(|b| typed(b.card));
        }
        let (rows, cols) = (f.rows, f.cols);
        for b in f.bands.iter_mut().filter(|b| !typed(b.card)) {
            if self == Self::FlashWhole && b.step == 5 && b.steps > 5 {
                b.step = b.steps;
            }
        }
        for b in f.bands.iter_mut().filter(|b| typed(b.card)) {
            match self {
                Self::Row if b.row > 0 => b.row -= 1,
                Self::Row if b.row + b.rows < rows => b.row += 1,
                Self::Col if b.col > 0 => b.col -= 1,
                Self::Col if b.col + b.cols < cols => b.col += 1,
                Self::SkipMid if b.step > 1 => b.step = b.steps,
                Self::StopShort if b.step == b.steps && b.steps > 1 => b.step -= 1,
                Self::CutFirst if b.step == 1 => b.rows = b.rows.div_ceil(2),
                Self::RowsIn if b.step < b.steps => b.rows = b.rows.min(u16::from(b.step) * 4),
                Self::CutMid if b.step > 1 && b.step < b.steps => b.rows = b.rows.div_ceil(2),
                Self::HalfEnterRow if b.step <= 4 && b.row > 0 => b.row -= 1,
                Self::HalfEnterRow if b.step <= 4 && b.row + b.rows < rows => b.row += 1,
                _ => {}
            }
        }
        f.bands != before
    }
}

/// The longest hole.
fn worst(holes: &[Hole]) -> Hole {
    holes
        .iter()
        .copied()
        .max_by_key(Hole::long)
        .unwrap_or_default()
}

/// What the judge finds wrong in a replay: a fault, a typed block's card
/// that came wrong, or a hole longer than `MOST`.
fn judge(lab: &Lab) -> Result<(), String> {
    if !lab.faults.is_empty() {
        return Err(format!("{:#?}", lab.faults));
    }
    let wrong: Vec<String> = typed(lab)
        .into_iter()
        .filter_map(|(card, last)| entrance(lab, card, last))
        .collect();
    if !wrong.is_empty() {
        return Err(format!("{wrong:?}"));
    }
    // Every other card that entered plays its steps in order too.
    let typed: Vec<CardId> = typed(lab).into_iter().map(|t| t.0).collect();
    let order: Vec<String> = lab
        .steps
        .iter()
        .filter(|(card, (seen, _))| seen.first() == Some(&1) && !typed.contains(card))
        .filter_map(|(card, (seen, _))| {
            let skip = seen.windows(2).any(|w| w[1] != w[0] + 1);
            skip.then(|| format!("card {card}'s entrance went {seen:?}"))
        })
        .collect();
    if !order.is_empty() {
        return Err(format!("{order:?}"));
    }
    let off = worst(&lab.misplaced);
    if off.long() > PLACE {
        return Err(format!(
            "an entering card stood out of its place for {:?} \
             (up to {} rows, from {:?}); every such stretch: {:?}",
            off.long(),
            off.rows,
            off.from,
            lab.misplaced
        ));
    }
    let worst = worst(&lab.holes);
    if worst.long() > MOST {
        return Err(format!(
            "block rows Pi shows were not the card's on our screen for {:?} \
             (up to {} rows, from {:?}); every hole: {:?}",
            worst.long(),
            worst.rows,
            worst.from,
            lab.holes
        ));
    }
    Ok(())
}

#[test]
fn a_block_in_pi_s_scrolled_view_enters_whole_when_pi_s_turn_ends() {
    let lab = replay(&log_text(), Tamper::None);
    // The recording is the scene: Pi's view was scrolled in many frames,
    // one block typed in it, and Pi's turn ended before its last row was in
    // view.
    assert!(lab.scrolled > 20, "{}", lab.scrolled);
    let typed = typed(&lab);
    assert_eq!(typed.len(), 1, "{:?} {:?}", lab.typed, lab.last_row);
    let (card, whole) = typed[0];
    assert_eq!(lab.over.get(&card), Some(&whole), "{:?}", lab.last_row);
    assert_eq!(judge(&lab), Ok(()));
}

/// The scene with Pi's sign gone for 40 ms while its turn goes on, as when
/// a read ends in the middle of its redraw: its turn ends where it did, and
/// the card enters then.
#[test]
fn pi_s_sign_gone_for_less_than_a_tick_mid_turn_does_not_end_it() {
    let text = fixture();
    let at = text.find("\no 28413238 ").expect("Pi's sign mid-turn") + 1;
    let line = &text[at..at + text[at..].find('\n').expect("a line")];
    let sign = line.splitn(3, ' ').nth(2).expect("its bytes");
    let gone = format!("{line}\no 28414000 \\1b[52;1H\\1b[2K\no 28454000 {sign}");
    let text = text.replacen(line, &gone, 1);
    let lab = replay(
        &log::from_text(text.as_bytes()).expect("a text log"),
        Tamper::None,
    );
    let gaps: Vec<_> = lab
        .gaps
        .iter()
        .filter(|g| g.1.saturating_sub(g.0) <= TICK)
        .collect();
    assert_eq!(gaps.len(), 1, "{:?}", lab.gaps);
    let typed = typed(&lab);
    assert_eq!(typed.len(), 1, "{:?} {:?}", lab.typed, lab.last_row);
    assert_eq!(typed[0].1, Duration::from_micros(28_638_846));
    assert_eq!(judge(&lab), Ok(()));
}

#[test]
fn pi_s_sign_gone_for_a_read_is_a_gap_too_short_to_end_its_turn() {
    let ms = Duration::from_millis;
    let recs = [
        (ms(0), Rec::Out("\x1b[1;1H\u{280b} Working".as_bytes())),
        (ms(80), Rec::Out(b"\x1b[1;1H\x1b[2K")),
        (ms(81), Rec::Out("\x1b[1;1H\u{2819} Working".as_bytes())),
        (ms(2000), Rec::Out(b"\x1b[1;1H\x1b[2K")),
    ];
    let gaps = gaps(&recs, (5, 20));
    assert_eq!(gaps, [(ms(80), ms(81)), (ms(2000), Duration::MAX)]);
    assert!(gaps[0].1.saturating_sub(gaps[0].0) <= TICK);
}

/// The card that enters while Pi's update is half read stands where Pi's
/// finished screen has its block's rows: where the update found them, then,
/// at each update's end, where it left them.
#[test]
fn a_card_entering_in_pi_s_update_stands_where_pi_s_screen_shows_its_block() {
    let lab = replay(&in_update(), Tamper::None);
    // The recording is the scene: the block's card entered at 39.464 s, in
    // the middle of Pi's update.
    let card = card_of("4668ff", &lab.cards.known).expect("the block's card");
    assert_eq!(
        lab.first_band.get(&card),
        Some(&(Duration::from_micros(39_464_227), 1))
    );
    assert_eq!(judge(&lab), Ok(()));
}

/// The judge reads Pi's screen as a terminal shows it: in the middle of
/// Pi's update at 39.414 s, the screen the update found; the update's own
/// once it has been open [`SYNC_WAIT`]; at its end, the screen it left.
#[test]
fn the_judge_reads_pi_s_update_whole_at_its_end() {
    let bytes = in_update();
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let (rows, cols) = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let mut agent = vt100::Parser::new_with_callbacks(rows, cols, 0, Shown::default());
    let mut known = BTreeMap::new();
    // The block's rows Pi's screen shows at `now`, each row's number in
    // the block from its top row down.
    let block = |agent: &vt100::Parser<Shown>, known: &_, now| {
        let rows = token_rows(seen(agent, now), known);
        let top = rows.first().map(|t| t.y);
        (top, rows.iter().map(|t| t.n).collect::<Vec<u16>>())
    };
    let whole = |top: u16| (Some(top), (1..=41).collect::<Vec<u16>>());
    let begun = Duration::from_micros(39_414_032);
    let mut read = 0;
    for (at, rec) in &recs {
        match *rec {
            Rec::Card { id, cols, rows } => {
                known.insert(id, (cols, rows));
            }
            Rec::Out(b) => {
                agent.callbacks_mut().at = *at;
                agent.process(b);
            }
            _ => {}
        }
        if *at == begun {
            assert_eq!(block(&agent, &known, *at), whole(8));
            read += 1;
        }
        if *at == Duration::from_micros(39_510_501) {
            // Two of its three reads: the screen the update found, until it
            // has been open SYNC_WAIT, and not a microsecond less.
            assert_eq!(block(&agent, &known, *at), whole(8));
            let just_before = (begun + SYNC_WAIT)
                .checked_sub(Duration::from_micros(1))
                .expect("a wait");
            assert_eq!(block(&agent, &known, just_before), whole(8));
            let (top, half) = block(&agent, &known, begun + SYNC_WAIT);
            assert_eq!(top, Some(6));
            assert_ne!(half, whole(6).1, "the update half written");
            read += 1;
        }
        if *at == Duration::from_micros(39_515_849) {
            assert_eq!(block(&agent, &known, *at), whole(6));
            read += 1;
        }
    }
    assert_eq!(read, 3, "each of the update's reads");
    assert_eq!(block(&agent, &known, Duration::MAX), whole(4));
}

/// The judge fails the scene with `tamper` put into every frame it reads.
fn bites(tamper: Tamper) {
    let lab = replay(&log_text(), tamper);
    assert!(lab.tampered > 0, "{tamper:?} changed no frame");
    let verdict = judge(&lab);
    println!(
        "typed {:?}, last rows {:?}, {} frames changed",
        lab.typed, lab.last_row, lab.tampered
    );
    println!("{tamper:?}: {verdict:?}");
    assert!(verdict.is_err(), "the judge passes {tamper:?}");
}

#[test]
fn the_judge_fails_a_card_a_row_off() {
    bites(Tamper::Row);
}

#[test]
fn the_judge_fails_a_card_a_column_off() {
    bites(Tamper::Col);
}

#[test]
fn the_judge_fails_an_entrance_that_skips_its_middle() {
    bites(Tamper::SkipMid);
}

#[test]
fn the_judge_fails_an_entrance_that_stops_short() {
    bites(Tamper::StopShort);
}

#[test]
fn the_judge_fails_a_first_frame_cut() {
    bites(Tamper::CutFirst);
}

#[test]
fn the_judge_fails_a_card_that_comes_row_by_row() {
    bites(Tamper::RowsIn);
}

#[test]
fn the_judge_fails_a_card_cut_after_its_first_frame() {
    bites(Tamper::CutMid);
}

#[test]
fn the_judge_fails_a_whole_card_hidden_in_a_hold() {
    bites(Tamper::HideWhole);
}

#[test]
fn the_judge_fails_a_card_a_row_off_for_its_first_steps() {
    bites(Tamper::HalfEnterRow);
}

#[test]
fn the_judge_fails_a_whole_block_s_card_that_flashes_settled() {
    bites(Tamper::FlashWhole);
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
        let lab = replay(&bytes, Tamper::None);
        let worst = worst(&lab.holes);
        let late: Vec<_> = typed(&lab)
            .into_iter()
            .filter_map(|(card, last)| entrance(&lab, card, last))
            .collect();
        println!(
            "{path}: {} frames scrolled, worst hole {:?} ({} rows, from {:?}), {} holes, {} faults, {late:?}",
            lab.scrolled,
            worst.long(),
            worst.rows,
            worst.from,
            lab.holes.len(),
            lab.faults.len()
        );
        for fault in &lab.faults {
            println!("  {fault}");
        }
        // Why it is red, whatever the reason: a hole, a card out of its
        // place or an entrance gone wrong.
        if let Err(why) = judge(&lab) {
            println!("  red: {why}");
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
