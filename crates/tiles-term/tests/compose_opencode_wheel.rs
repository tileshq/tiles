//! A wheel in a hold under `OpenCode`: `OpenCode` 1.19.6 with a scripted model,
//! recorded in foot 1.16.2 (`fixtures/compose/foot/opencode-wheel*.txt`, two
//! runs) and Konsole 23.08.5 (`fixtures/compose/konsole/opencode-wheel.txt`,
//! its first wheel 0.09 s into the block): `OpenCode`'s setup, then from its
//! whole screen drawn anew after the last resize to the next chart's card;
//! and in kitty 0.32.2 (`fixtures/compose/kitty/opencode-wheel.txt`, a whole
//! session, `OpenCode` showing its turn going on under the block when its
//! last row lands); paths written over. `OpenCode` asks for the mouse,
//! so the wheel is its own: the person wheels up 3 and down 6 while the
//! second chart's block is typed and held, and `OpenCode` moves its view. The
//! card comes whole, with its entrance, with its block's last row: never cut
//! as far as its block is typed, never growing row by row, never settled at
//! its first showing, every step of main's entrance in order and whole in
//! each. Every card's row stands on its own row of its block, at the
//! token's column, and a whole card stays shown while a block is held.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe, SYNC_WAIT};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::TURN;
use tiles_term::compose::types::{Art, Band, CardId, Frame, Rec};
use tiles_term::compose::{card_id, log, logged_ids, sink};

/// The runs, under `fixtures/compose`, each with the wheel reports the
/// person sent while its block was typed.
const SCENES: [(&str, usize); 4] = [
    ("foot/opencode-wheel.txt", 9),
    ("foot/opencode-wheel-2.txt", 9),
    ("konsole/opencode-wheel.txt", 9),
    ("kitty/opencode-wheel.txt", 8),
];
/// `OpenCode`'s session sidebar: shown above 120 columns, 42 wide.
const PANEL: (u16, u16) = (120, 42);
/// The longest the card may come after its block's last row, and the
/// longest our screen may stand apart from `OpenCode`'s while no block is
/// typed: a frame or two.
const MOST: Duration = Duration::from_millis(300);
/// The longest an entering card may stand out of its place while no block
/// is typed: one of main's frames, as `OpenCode`'s screen read in the
/// middle of its redraw may be a row or two off ours. More is a card the
/// person sees arrive in the wrong place.
const PLACE: Duration = Duration::from_millis(60);
/// What `OpenCode` shows under the conversation while its turn goes on.
const WORKING: &str = "esc interrupt";
/// A wheel step's rows are on `OpenCode`'s screen by then.
const MOVED: Duration = Duration::from_millis(200);

fn log_text(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{name}",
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

/// A block row on `OpenCode`'s own screen.
struct Token {
    /// Its card.
    card: CardId,
    /// Its screen row.
    y: u16,
    /// The token's column: the card's left edge.
    col: u16,
    /// What stands on the row left of the panel but the token.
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

/// The columns left of `OpenCode`'s panel on a screen `cols` wide.
fn edge(cols: u16) -> usize {
    usize::from(cols.saturating_sub(PANEL.1))
}

/// The card a token's `id` names: as the log recorded it, before or since
/// cards had ids of their own ([`logged_ids`]), or, while it is not known
/// yet, as this build names it.
fn card_of(id: &str, known: &BTreeMap<CardId, (u16, u16)>) -> Option<CardId> {
    logged_ids(id)
        .find(|c| known.contains_key(c))
        .or_else(|| card_id(id))
}

/// Each block row on `OpenCode`'s own screen.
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
        let rest: String = rest.chars().take(edge(cols)).collect();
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

/// Whether `c` is one of the box-drawing characters `OpenCode`'s borders
/// are made of.
fn lines(c: char) -> bool {
    ('\u{2500}'..='\u{259f}').contains(&c)
}

/// Whether `rest` holds words, not only `OpenCode`'s borders.
fn words(rest: &str) -> bool {
    rest.chars().any(|c| !c.is_whitespace() && !lines(c))
}

/// Whether band `b` stands on `t`: its card's own row of the block, at the
/// token's column.
fn on(b: &Band, t: &Token) -> bool {
    b.card == t.card
        && (b.row..b.row + b.rows).contains(&t.y)
        && b.col == t.col
        && (t.n == 0 || b.first + (t.y - b.row) + 1 == t.n)
}

/// A stretch of frames in which our screen was not `OpenCode`'s as it should
/// be: a whole block's row not its card's row in its place, a typed block's
/// not blank, or a card's row where `OpenCode` has none of its block.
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

/// The text of row `y` of our frame, `cols` columns.
fn text(f: &Frame, y: u16, cols: usize) -> String {
    let cells = f.row(y).iter().filter(|c| c.width > 0).take(cols);
    let row: String = cells
        .map(|c| match c.text.as_str() {
            t if t.trim().is_empty() => " ".to_string(),
            t => t.to_string(),
        })
        .collect();
    row.trim_end().to_string()
}

/// `OpenCode`'s screen as its terminal shows it. Its bytes are read at
/// once, but what it writes in a synchronized update shows when the update
/// ends, or once the update has been open [`SYNC_WAIT`], as the pipe does:
/// till then the screen from before the update stands.
struct Agent {
    parser: vt100::Parser,
    /// When the open update began.
    since: Option<Duration>,
    /// The screen shown while the update is open, till [`SYNC_WAIT`].
    shown: Option<vt100::Screen>,
    /// The last bytes read: a mark may be cut between two reads.
    tail: Vec<u8>,
}

impl Agent {
    const BEGIN: &[u8] = b"\x1b[?2026h";
    const END: &[u8] = b"\x1b[?2026l";

    fn new(rows: u16, cols: u16) -> Self {
        Self {
            parser: vt100::Parser::new(rows, cols, 0),
            since: None,
            shown: None,
            tail: Vec::new(),
        }
    }

    /// The screen shown.
    fn screen(&self) -> &vt100::Screen {
        self.shown.as_ref().unwrap_or_else(|| self.parser.screen())
    }

    fn resize(&mut self, rows: u16, cols: u16) {
        self.parser.screen_mut().set_size(rows, cols);
        if let Some(shown) = &mut self.shown {
            shown.set_size(rows, cols);
        }
    }

    /// When the open update stops holding the screen, if it does.
    fn due(&self) -> Option<Duration> {
        self.shown.as_ref().and(self.since).map(|t| t + SYNC_WAIT)
    }

    /// Past [`Agent::due`]: what is written shows as it comes.
    fn waited(&mut self) {
        self.shown = None;
    }

    /// `bytes` read at `at`, each mark acted on where it ends.
    fn process(&mut self, bytes: &[u8], at: Duration) {
        let cut = self.tail.len();
        let joined = [self.tail.as_slice(), bytes].concat();
        let marks: Vec<(usize, bool)> = (0..joined.len())
            .filter_map(|i| {
                let rest = &joined[i..];
                let begin = rest.starts_with(Self::BEGIN);
                let end = i + Self::BEGIN.len();
                (end > cut && (begin || rest.starts_with(Self::END))).then_some((end - cut, begin))
            })
            .collect();
        let mut from = 0;
        for (to, begin) in marks {
            self.parser.process(&bytes[from..to]);
            from = to;
            if !begin {
                self.since = None;
                self.shown = None;
            } else if self.since.is_none() {
                self.since = Some(at);
                self.shown = Some(self.parser.screen().clone());
            }
        }
        self.parser.process(&bytes[from..]);
        let keep = joined.len().saturating_sub(Self::BEGIN.len() - 1);
        self.tail = joined[keep..].to_vec();
    }
}

/// The replay, and what it saw.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    agent: Agent,
    /// When `OpenCode` first showed a row of each card's block that was not
    /// its last: the block is typed in the recording.
    typed: BTreeMap<CardId, Duration>,
    /// When `OpenCode` first showed each card's last row.
    last_row: BTreeMap<CardId, Duration>,
    /// When `OpenCode`'s turn ended after each card's last row: the first of its
    /// screens with no [`WORKING`] on it.
    turn_end: BTreeMap<CardId, Duration>,
    /// When each card was first on our screen, and its entrance's step.
    first_band: BTreeMap<CardId, (Duration, u8)>,
    /// The entrance steps each card showed, in order, each once, and its
    /// settled step. A frame's step is the lowest of the card's copies: a
    /// chart written twice has a settled copy beside the entering one.
    steps: BTreeMap<CardId, (Vec<u8>, u8)>,
    /// The stretch of frames now wrong, and every one before.
    open: Option<Hole>,
    holes: Vec<Hole>,
    /// The stretch of frames now showing an entering card out of its place,
    /// and every one before.
    away: Option<Hole>,
    misplaced: Vec<Hole>,
    /// When the person's wheel went to `OpenCode`.
    wheel: Vec<Duration>,
    /// Frames drawn while a block was held after the wheel moved `OpenCode`'s
    /// view.
    scrolled: usize,
    /// What went wrong, frame by frame.
    faults: Vec<String>,
    now: Duration,
    /// The fault put into each frame read, and how many it changed.
    tamper: Tamper,
    tampered: usize,
}

impl Lab {
    /// The turn of `OpenCode` is over at `at` for each block whose last row has
    /// come, once its screen shows no [`WORKING`].
    fn turn(&mut self, at: Duration) {
        if self.agent.screen().contents().contains(WORKING) {
            return;
        }
        for t in token_rows(self.agent.screen(), &self.cards.known)
            .iter()
            .filter(|t| t.last)
        {
            self.turn_end.entry(t.card).or_insert(at);
        }
        for card in self.last_row.keys() {
            self.turn_end.entry(*card).or_insert(at);
        }
    }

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

    /// Each card's first frame, and a typed block's card shown before its
    /// block's last row.
    fn early(&mut self, f: &Frame, now: Duration) {
        for b in &f.bands {
            self.first_band.entry(b.card).or_insert((now, b.step));
            let typed = self.typed.contains_key(&b.card);
            if typed && !self.last_row.contains_key(&b.card) {
                self.faults.push(format!(
                    "{now:?}: card {} shown at step {} of {}, rows {}..{} of its {}, before its block's last row",
                    b.card,
                    b.step,
                    b.steps,
                    b.first,
                    b.first + b.rows,
                    b.card_rows
                ));
            }
        }
    }

    /// A card comes whole: in each frame of its entrance it shows as many
    /// of its rows as `OpenCode` shows of its block.
    fn whole(&mut self, f: &Frame, rows: &[Token], now: Duration) {
        let mut entering: Vec<CardId> = f
            .bands
            .iter()
            .filter(|b| b.step < b.steps || !self.first_band.contains_key(&b.card))
            .map(|b| b.card)
            .collect();
        entering.sort_unstable();
        entering.dedup();
        for card in entering {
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
                    "{now:?}: card {card} came cut, {has} rows of the {} OpenCode shows",
                    of.len()
                ));
            }
        }
    }

    /// Our frame at `now` against `OpenCode`'s screen: a card of a block typed
    /// here shows on ours only once `OpenCode` shows its block's last row,
    /// whole and in its place.
    fn look(&mut self, now: Duration) {
        let rows = token_rows(self.agent.screen(), &self.cards.known);
        for t in &rows {
            if t.last {
                self.last_row.entry(t.card).or_insert(now);
            } else if !self.last_row.contains_key(&t.card) {
                self.typed.entry(t.card).or_insert(now);
            }
        }
        let Some(shown) = self.pipe.shown() else {
            return;
        };
        let mut f = shown.clone();
        let typed = |c: CardId| {
            let last = self.last_row.get(&c);
            self.typed
                .get(&c)
                .is_some_and(|from| last.is_some_and(|l| from < l))
        };
        let typing = self.typed.keys().any(|c| !self.last_row.contains_key(c));
        self.tampered += usize::from(self.tamper.put(&mut f, typed, typing));
        let f = &f;
        let cols = self.agent.screen().size().1;
        let edge = edge(cols);
        // The card's, or the line `OpenCode` drew over it, as it has it.
        let shown = |t: &Token| {
            f.bands.iter().any(|b| on(b, t)) || (words(&t.rest) && text(f, t.y, edge) == t.rest)
        };
        // A whole block's rows are the card's, in their place; a typed
        // block's are blank, and no card's row stands where `OpenCode` has
        // none of its block.
        let right = |t: &Token| {
            if self.last_row.contains_key(&t.card) {
                shown(t)
            } else {
                text(f, t.y, edge).is_empty() && !f.bands.iter().any(|b| b.card == t.card)
            }
        };
        let stray = off(f.bands.iter(), &rows);
        let missing = rows.iter().filter(|t| !right(t)).count() + stray;
        // While the block is held after a wheel, our rows are OpenCode's,
        // left of its panel, its block's rows blank where it has them and a
        // whole block's its card's.
        let from = self
            .typed
            .iter()
            .filter(|(c, _)| !self.last_row.contains_key(c))
            .map(|(_, from)| *from)
            .min();
        let wheeled = from.is_some_and(|from| {
            let mut wheels = self.wheel.iter().filter(|w| **w >= from);
            wheels.any(|w| now >= *w + MOVED)
        });
        if wheeled && f.held {
            self.scrolled += 1;
            for (y, theirs) in self.agent.screen().rows(0, cols).enumerate() {
                let theirs: String = theirs.chars().take(edge).collect();
                let want = if theirs.contains("[tile:") {
                    String::new()
                } else {
                    theirs.trim_end().to_string()
                };
                let ours = text(f, u16::try_from(y).unwrap_or(u16::MAX), edge);
                if ours != want {
                    self.faults.push(format!(
                        "{now:?}: held after the wheel, row {y} is {ours:?}, OpenCode's {want:?}"
                    ));
                    break;
                }
            }
            if missing > 0 {
                self.faults.push(format!(
                    "{now:?}: held after the wheel, {missing} rows not as OpenCode has its blocks"
                ));
            }
        }
        // Judged in every frame no block is typed in or waited for: while
        // one is, our conversation holds still as `OpenCode`'s moves up, and
        // after a wheel the held frame is judged above. A block whose last
        // row has come is waited for while `OpenCode`'s turn goes on, TURN
        // at most ([`waited`]); its turn's end is known by then.
        let waiting = self
            .last_row
            .iter()
            .any(|(c, last)| now < waited(self, *c, *last));
        let judged = !(typing || waiting);
        stretch(
            &mut self.open,
            &mut self.holes,
            judged.then_some(missing),
            now,
        );
        // An entering card stands in its place in each frame judged, each
        // of its rows on its own row of the block: a card a row off for a
        // few steps of its entrance is no hole a frame or two long.
        let entering = |c: CardId| {
            !self.first_band.contains_key(&c)
                || f.bands.iter().any(|b| b.card == c && b.step < b.steps)
        };
        let off = off(f.bands.iter().filter(|b| entering(b.card)), &rows);
        stretch(
            &mut self.away,
            &mut self.misplaced,
            judged.then_some(off),
            now,
        );
        self.step(f);
        self.whole(f, &rows, now);
        self.early(f, now);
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

/// Whether `input` is a turn of the wheel, as SGR mouse reports it.
fn wheel(input: &[u8]) -> bool {
    input.starts_with(b"\x1b[<64;") || input.starts_with(b"\x1b[<65;")
}

/// A log through the pipe, as the session's loop runs it, each frame read
/// with `tamper` put into it.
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
    let mut pipe = Pipe::new(size, facts, made, Some(PANEL));
    pipe.scene.entrance(Some((10, 50)), steps);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        agent: Agent::new(size.0, size.1),
        typed: BTreeMap::new(),
        last_row: BTreeMap::new(),
        turn_end: BTreeMap::new(),
        first_band: BTreeMap::new(),
        steps: BTreeMap::new(),
        open: None,
        holes: Vec::new(),
        away: None,
        misplaced: Vec::new(),
        wheel: Vec::new(),
        scrolled: 0,
        faults: Vec::new(),
        now: Duration::ZERO,
        tamper,
        tampered: 0,
    };
    for (at, rec) in &recs {
        if let Some(due) = lab.agent.due().filter(|t| t <= at) {
            lab.run(due);
            lab.agent.waited();
        }
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::In(input) => {
                // OpenCode asked for the mouse: the wheel is its own, and
                // the person's input touches the scene as it goes by, the
                // wheel told as the session's input does.
                if wheel(input) {
                    assert!(!lab.pipe.owns_mouse(), "the wheel is ours");
                    lab.wheel.push(*at);
                    lab.pipe.wheel(*at);
                }
                if lab.pipe.touched(*at) {
                    lab.pipe.frame(&mut lab.cards, *at);
                    lab.look(*at);
                }
            }
            Rec::Resize { rows, cols } => {
                if lab.pipe.resize(rows, cols, *at) {
                    lab.look(*at);
                }
                lab.agent.resize(rows, cols);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                lab.agent.process(b, *at);
                lab.turn(*at);
                let _ = lab.pipe.feed(b, *at);
                // As the session's loop does after each read.
                let _ = lab.pipe.mouse();
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
    if let Some(due) = lab.agent.due().filter(|t| *t <= end) {
        lab.run(due);
        lab.agent.waited();
    }
    lab.run(end);
    stretch(&mut lab.open, &mut lab.holes, None, end);
    stretch(&mut lab.away, &mut lab.misplaced, None, end);
    lab
}

/// The cards of blocks typed in the recording: each with when its block's
/// first and last rows came.
fn typed(lab: &Lab) -> Vec<(CardId, Duration, Duration)> {
    lab.typed
        .iter()
        .filter_map(|(card, from)| Some((*card, *from, *lab.last_row.get(card)?)))
        .filter(|(_, from, last)| from < last)
        .collect()
}

/// Until when the card of `card`'s block may be waited for after its last
/// row at `last`: under the wheel, not at all; while `OpenCode` shows its
/// turn going on under it, until the turn has ended, [`TURN`] at most.
fn waited(lab: &Lab, card: CardId, last: Duration) -> Duration {
    let from = lab.typed.get(&card).copied().unwrap_or(last);
    if lab.wheel.iter().any(|w| (from..last).contains(w)) {
        return last;
    }
    let ended = lab.turn_end.get(&card).copied().unwrap_or(last + TURN);
    ended.clamp(last, last + TURN)
}

/// What is wrong with a typed block's card: it came early, late, or
/// without its whole entrance, every step of it in order.
fn entrance(lab: &Lab, card: CardId, last: Duration) -> Option<String> {
    match lab.first_band.get(&card) {
        None => Some(format!("card {card} never came; its last row at {last:?}")),
        // Never before its block's last row, and a frame or two after the
        // wait for the turn's end, if any ([`waited`]).
        Some(&(first, _)) if first < last || first > waited(lab, card, last) + MOST => {
            Some(format!(
                "card {card} first at {first:?}, its last row at {last:?}, the turn's end at {:?}",
                lab.turn_end.get(&card)
            ))
        }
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
        .filter_map(|(card, _, last)| entrance(lab, card, last))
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
            "block rows OpenCode shows were not as it has them on our screen for {:?} \
             (up to {} rows, from {:?}); every hole: {:?}",
            worst.long(),
            worst.rows,
            worst.from,
            lab.holes
        ));
    }
    Ok(())
}

/// The judge reads `OpenCode`'s screen as its terminal shows it: an update
/// whole when it ends, the screen from before it till then, a mark cut
/// between two reads as one; bytes read at once, so a resize inside an
/// update cuts what was written for the old size; past [`SYNC_WAIT`] what
/// is written shows as it comes, till the update ends.
#[test]
fn the_judge_reads_a_synchronized_update_whole() {
    let ms = |n: u64| Duration::from_millis(n);
    let rows = |a: &Agent| {
        a.screen()
            .rows(0, 20)
            .map(|r| r.trim_end().to_owned())
            .collect::<Vec<_>>()
    };
    let mut a = Agent::new(3, 20);
    a.process(b"one\r\nline", ms(0));
    assert_eq!(rows(&a), ["one", "line", ""]);
    a.process(b"\x1b[?2026h\x1b[H\x1b[2Ktw", ms(10));
    assert_eq!(
        (rows(&a), a.due()),
        (
            vec!["one".into(), "line".into(), String::new()],
            Some(ms(10) + SYNC_WAIT)
        )
    );
    a.process(b"o\x1b[?20", ms(20));
    assert_eq!(rows(&a)[0], "one");
    a.process(b"26l", ms(30));
    assert_eq!(
        (rows(&a), a.due()),
        (vec!["two".into(), "line".into(), String::new()], None)
    );
    // Resized inside an update: the rows written before it are cut.
    a.process(b"\x1b[?2026h\x1b[3;1Hthree", ms(40));
    a.resize(2, 20);
    assert_eq!(rows(&a), ["two", "line"]);
    a.process(b"\x1b[?2026l", ms(50));
    assert_eq!(rows(&a), ["two", "line"]);
    // An update open past SYNC_WAIT: shown as it comes, a second begin in it
    // no new hold.
    a.process(b"\x1b[?2026h\x1b[H\x1b[2Kfive", ms(60));
    assert_eq!(rows(&a)[0], "two");
    a.waited();
    assert_eq!((rows(&a)[0].as_str(), a.due()), ("five", None));
    a.process(b"\x1b[?2026h\x1b[H\x1b[2Ksix", ms(70) + SYNC_WAIT);
    assert_eq!((rows(&a)[0].as_str(), a.due()), ("six", None));
    a.process(
        b"\x1b[?2026l\x1b[?2026h\x1b[H\x1b[2Kseven",
        ms(80) + SYNC_WAIT,
    );
    assert_eq!(
        (rows(&a)[0].as_str(), a.due()),
        ("six", Some(ms(80) + SYNC_WAIT * 2))
    );
}

#[test]
fn a_block_under_opencode_s_own_wheel_comes_whole_with_its_entrance() {
    for (name, wheels) in SCENES {
        let lab = replay(&log_text(name), Tamper::None);
        // The recording is the scene: one block typed here with the wheel
        // in OpenCode's view while it was.
        let counts: Vec<usize> = typed(&lab)
            .into_iter()
            .map(|(_, from, last)| {
                let wheeled = lab.wheel.iter().filter(|w| (from..last).contains(w));
                wheeled.count()
            })
            .filter(|n| *n > 0)
            .collect();
        assert_eq!(counts, [wheels], "{name}: {:?} {:?}", lab.typed, lab.wheel);
        assert_eq!(judge(&lab), Ok(()), "{name}");
        // Held, as `OpenCode` has its view, while the wheel moved it.
        assert!(lab.scrolled > 10, "{name}: {}", lab.scrolled);
    }
}

/// The judge fails every scene `tamper` put into any frame it reads, and
/// the tamper changes a frame of one scene at least: some scenes have no
/// card it can reach.
fn bites(tamper: Tamper) {
    let mut changed = 0;
    for (name, _) in SCENES {
        let lab = replay(&log_text(name), tamper);
        if lab.tampered == 0 {
            continue;
        }
        changed += 1;
        let verdict = judge(&lab);
        println!(
            "typed {:?}, last rows {:?}, {} frames changed",
            lab.typed, lab.last_row, lab.tampered
        );
        println!("{name}: {tamper:?}: {verdict:?}");
        assert!(verdict.is_err(), "{name}: the judge passes {tamper:?}");
    }
    assert!(changed > 0, "{tamper:?} changed no frame");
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

/// The same on recorded runs of `OpenCode` with its side panel:
/// `TILES_OC_WHEEL` names their logs, a `:` between, as `tiles run` writes
/// them or as text. Every block typed in a run is judged, wheeled or not.
#[test]
#[ignore = "needs recordings, which are never in the repository"]
fn every_recorded_opencode_run_brings_its_cards_whole() {
    let paths = std::env::var("TILES_OC_WHEEL").expect("logs");
    let mut red = Vec::new();
    for path in paths.split(':') {
        let file = std::fs::read(path).expect("a log");
        let bytes = log::from_text(&file).unwrap_or(file);
        let lab = replay(&bytes, Tamper::None);
        let typed = typed(&lab);
        let wrong: Vec<_> = typed
            .iter()
            .filter_map(|(card, _, last)| entrance(&lab, *card, *last))
            .collect();
        let wheeled = typed.iter().map(|(_, from, last)| {
            lab.wheel
                .iter()
                .filter(|w| (*from..*last).contains(w))
                .count()
        });
        for (card, from, last) in &typed {
            let first = lab.first_band.get(card);
            println!("{path}: card {card} typed {from:?}..{last:?}, first frame {first:?}");
        }
        println!(
            "{path}: {} blocks typed, wheels in each {:?}, {} frames held after a wheel, {} faults {:?}, {wrong:?}",
            typed.len(),
            wheeled.collect::<Vec<_>>(),
            lab.scrolled,
            lab.faults.len(),
            lab.faults.first()
        );
        // Why it is red, whatever the reason: a hole, a card out of its
        // place or an entrance gone wrong.
        let verdict = if typed.is_empty() {
            Err("no block typed".to_string())
        } else {
            judge(&lab)
        };
        if let Err(why) = verdict {
            println!("  red: {why}");
            red.push(path);
        }
    }
    assert!(red.is_empty(), "{red:?}");
}
