//! A board taller than the screen, cut, on foot under Claude Code on its
//! main screen: Claude Code 2.1.333 with a scripted model, recorded in foot
//! 1.16.2 at scale 1 (`fixtures/compose/foot/claude-board-cut.txt`: Claude's
//! setup, a card, then the before/after board of 85 rows to its settling;
//! the scratch path written over byte for byte). On foot each step is a
//! whole sixel. Live, the board's reveal was made in its own frame, for its
//! place came with the write that revealed it: the agent's next write came
//! 16 ms later, while it was made, and showed only after it (ADR-114).
//!
//! The agent's text never waits for a picture (ADR-144): `tiles run` makes
//! every picture on a thread of its own, a frame's text goes at once, and a
//! picture not made yet goes when it is, its entrance waiting for it. Here
//! the loop and that one maker run on the log's clock, each picture taking
//! as long to make as the live taps timed a board's at scale 1. The log's
//! own writes seldom fall while a picture is owed, so the same replay is run
//! again with a write of the agent's every few milliseconds, and each of
//! those must reach the screen as soon as it would were pictures free.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, FLOOR, GAP, Made, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, Band, CardId, Rec, Source};
use tiles_term::compose::{log, sink};
use tiles_term::image::Rgba;
use tiles_term::kitty;

/// How long a picture takes to make on foot at scale 1, as the live taps
/// timed a board's: a frame's PNG read, fit, laid on its colour, encoded.
const MAKE: Duration = Duration::from_millis(30);
/// How often the agent writes in the probed replay: a few times in each
/// picture's make.
const PROBE: Duration = Duration::from_millis(5);
/// Main's frame.
const STEP: Duration = Duration::from_millis(50);
/// How many lines the agent writes after the log, scrolling the board.
const LINES: u8 = 12;
/// One frame of a 60 Hz screen: how far a step may be from main's 50 ms.
const ONE_FRAME: Duration = Duration::from_micros(16_667);

fn log_text(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/foot/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// Cards that draw any frame asked for, at their own size, and count each
/// picture's pixels as they are had, wherever that is, by its card.
#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    /// The cards in the order they came.
    order: Vec<CardId>,
    fresh: Vec<CardId>,
    made: Arc<Mutex<Vec<CardId>>>,
}

/// `card`'s rows of frame `step`, 9 by 18 pixels a cell.
fn pixels(
    made: &Mutex<Vec<CardId>>,
    card: CardId,
    cols: u16,
    count: u16,
    step: u8,
) -> Option<Rgba> {
    made.lock().unwrap().push(card);
    let (w, h) = (u32::from(cols) * 9, u32::from(count) * 18);
    let px = [step.min(200), 90, 160, 255].repeat(usize::try_from(w * h).ok()?);
    Rgba::new(w, h, px)
}

impl Cards {
    fn made(&self) -> usize {
        self.made.lock().unwrap().len()
    }

    /// The cards of the pictures had since `from`.
    fn made_since(&self, from: usize) -> Vec<CardId> {
        self.made.lock().unwrap()[from..].to_vec()
    }
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
    }
    fn rgba(&mut self, card: CardId, step: u8, _: u16, count: u16) -> Option<Rgba> {
        let (cols, _) = *self.known.get(&card)?;
        pixels(&self.made, card, cols, count, step)
    }
    /// Had when the source is called, as `tiles run`'s cards read and
    /// decode their file then.
    fn source(&mut self, card: CardId, step: u8, _: u16, count: u16) -> Option<Source> {
        let (cols, _) = *self.known.get(&card)?;
        let made = Arc::clone(&self.made);
        Some(Box::new(move || pixels(&made, card, cols, count, step)))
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

/// foot's screen as the bytes leave it: each cell text, or a part of a
/// sixel drawn for a card. Text written over a picture's cell takes it.
struct Screen {
    rows: u16,
    cols: u16,
    cell: (u16, u16),
    cells: Vec<Option<CardId>>,
    at: (u16, u16),
}

impl Screen {
    fn new((rows, cols): (u16, u16), cell: (u16, u16)) -> Self {
        Self {
            rows,
            cols,
            cell,
            cells: vec![None; usize::from(rows) * usize::from(cols)],
            at: (0, 0),
        }
    }

    fn text(&mut self) {
        let (y, x) = self.at;
        if y < self.rows && x < self.cols {
            self.cells[usize::from(y) * usize::from(self.cols) + usize::from(x)] = None;
        }
        self.at.1 = x.saturating_add(1);
    }

    /// Reads one frame's bytes; `card_at` names the card whose band starts
    /// at a cell, for a sixel drawn there. Each sixel: its card, row and
    /// column.
    fn read(
        &mut self,
        bytes: &[u8],
        card_at: &dyn Fn(u16, u16) -> Option<CardId>,
    ) -> Vec<(Option<CardId>, u16, u16)> {
        let mut sixels = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let byte = bytes[at];
            if byte == 0x1b && bytes.get(at + 1) == Some(&b'[') {
                let mut end = at + 2;
                while end < bytes.len() && !(0x40..=0x7e).contains(&bytes[end]) {
                    end += 1;
                }
                let args = std::str::from_utf8(&bytes[at + 2..end]).unwrap_or("");
                let nums: Vec<u16> = args.split(';').filter_map(|a| a.parse().ok()).collect();
                match bytes.get(end) {
                    Some(b'H') => {
                        let row = nums.first().copied().unwrap_or(1).max(1) - 1;
                        let col = nums.get(1).copied().unwrap_or(1).max(1) - 1;
                        self.at = (row, col);
                    }
                    Some(b'G') => self.at.1 = nums.first().copied().unwrap_or(1).max(1) - 1,
                    Some(b'J') if args == "2" => self.cells.fill(None),
                    _ => {}
                }
                at = end + 1;
            } else if byte == 0x1b && bytes.get(at + 1) == Some(&b'P') {
                let end = find(bytes, at, b"\x1b\\").expect("a whole sixel");
                let body = &bytes[at..end];
                let raster = find(body, 0, b"\"1;1;").expect("its raster size");
                let size: Vec<u32> = std::str::from_utf8(&body[raster + 5..])
                    .unwrap()
                    .split(|c: char| !c.is_ascii_digit())
                    .take(2)
                    .map(|v| v.parse().unwrap())
                    .collect();
                let (y, x) = self.at;
                let card = card_at(y, x);
                sixels.push((card, y, x));
                let rows = size[1].div_ceil(u32::from(self.cell.1));
                let cols = size[0].div_ceil(u32::from(self.cell.0));
                for dy in 0..u16::try_from(rows).unwrap() {
                    for dx in 0..u16::try_from(cols).unwrap() {
                        let (row, col) = (y + dy, x + dx);
                        if row < self.rows && col < self.cols {
                            let idx = usize::from(row) * usize::from(self.cols) + usize::from(col);
                            // A picture drawn where no band starts is no card's.
                            self.cells[idx] = Some(card.unwrap_or(CardId::MAX));
                        }
                    }
                }
                at = end + 2;
            } else if byte == 0x1b {
                at += 2;
            } else if byte < 0x20 {
                at += 1;
            } else {
                self.text();
                let len = match byte {
                    0xf0.. => 4,
                    0xe0.. => 3,
                    0xc0.. => 2,
                    _ => 1,
                };
                at += len;
            }
        }
        sixels
    }
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// The loop and its one maker on the log's clock, as `tiles run` runs
/// them: an event when one comes, a frame when one is due, and a picture
/// handed to the maker when it is idle. Only pictures take time: one made
/// on the loop holds it, one made by the maker comes back as an event.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    screen: Screen,
    /// How long a picture of each card takes to make, by the order they
    /// came: the last for every card after.
    make: Vec<Duration>,
    /// Whether pictures are made away, as `tiles run` has it.
    owing: bool,
    /// The loop is busy until then.
    now: Duration,
    /// The maker's picture, when it is done, its card, and when the maker
    /// took it.
    making: Option<(Duration, Made, Option<CardId>, Duration)>,
    /// When each frame was made, and whether it wrote to the terminal.
    frames: Vec<(Duration, bool)>,
    /// Each card's band, its cut, and since when it is so.
    band_since: BTreeMap<CardId, (Shape, Duration)>,
    /// Each picture a frame made where ADR-144 has the maker make it: the
    /// card had not waited one make of its own, or the maker was making
    /// that card's picture as its band is.
    loop_made: Vec<String>,
    /// Each write of the agent's that came while the loop made a picture:
    /// when it came, and when the loop was free to show it.
    waited: Vec<(Duration, Duration)>,
    /// Frames that made a picture of their own: when, and how many.
    made_in_frame: Vec<(Duration, usize)>,
    /// Each sixel written for a card: when, and its step.
    sixels: Vec<(Duration, CardId, u8)>,
    /// Each card's step on screen, and since when.
    showing: BTreeMap<CardId, (u8, Duration)>,
    /// How long each card's step was on screen, each time it was.
    shown_for: Vec<(CardId, u8, Duration)>,
    /// A picture standing where no band of its card is: when, and where.
    stray: Vec<(Duration, u16, u16)>,
    /// Each probe of the agent's: when it was written, and when the first
    /// frame after it was.
    probes: Vec<(Duration, Option<Duration>)>,
    /// Each card whose band stands without its picture, since when.
    blank_since: BTreeMap<CardId, Duration>,
    /// Each time a band stood without its picture: from, to.
    blank: Vec<(Duration, Duration)>,
    /// Each card whose band stands without its picture, since the making
    /// of the frame that left it so.
    bare_since: BTreeMap<CardId, Duration>,
    /// Each time a band stood without its picture, from the making of the
    /// frame that left it so: since when, and for how long until the making
    /// of the frame that wrote it.
    bare: Vec<(Duration, Duration)>,
    /// When each of the agent's lines that scrolled the screen came.
    lines: Vec<Duration>,
    /// Each picture the maker took: its card, when it took it, and when it
    /// handed it back.
    taken: Vec<(CardId, Duration, Duration)>,
    /// Each time a band stood without its picture, from the making of the
    /// frame that left it so: since when, and how long after that the maker
    /// took the picture that ended it, none where its frame made it.
    started: Vec<(Duration, Option<Duration>)>,
}

impl Lab {
    /// How long a picture of `card` takes to make.
    fn make_of(&self, card: CardId) -> Duration {
        let at = self
            .cards
            .order
            .iter()
            .position(|c| *c == card)
            .unwrap_or(0);
        self.make[at.min(self.make.len() - 1)]
    }

    /// How long the pictures had since `from` took to make.
    fn took(&self, from: usize) -> Duration {
        self.cards
            .made_since(from)
            .iter()
            .map(|c| self.make_of(*c))
            .sum()
    }

    /// Frames, the maker's pictures and pictures to make until `until`,
    /// when the agent writes next. As `tiles run`'s loop, a maker come free
    /// is given its next picture before a frame is made.
    fn run(&mut self, until: Duration) {
        loop {
            if let Some((done, ..)) = &self.making
                && *done <= self.now
            {
                let (_, made, ..) = self.making.take().unwrap();
                self.pipe.made(made);
                continue;
            }
            if self.making.is_none() {
                let before = self.cards.made();
                let job = self.pipe.ahead(&mut self.cards);
                // Made here: on the loop.
                self.now += self.took(before);
                if let Some(job) = job {
                    let before = self.cards.made();
                    let made = job.run();
                    let card = self.cards.made_since(before).first().copied();
                    let took = self.took(before);
                    if let Some(card) = card {
                        self.taken.push((card, self.now, self.now + took));
                    }
                    // As `tiles run`'s maker tells how long it took.
                    self.making = Some((self.now + took, made.took(took), card, self.now));
                    continue;
                }
                if self.cards.made() > before {
                    continue;
                }
            }
            let due = self.pipe.due();
            if let Some(due) = due.filter(|d| *d <= self.now) {
                self.frame(due);
                continue;
            }
            let next = [due, self.making.as_ref().map(|(t, ..)| *t)]
                .into_iter()
                .flatten()
                .min();
            match next {
                Some(t) if t < until => self.now = self.now.max(t),
                _ => break,
            }
        }
    }

    /// Checks each picture the frame made at `at` had since `from`, of the
    /// cards whose bands it shows, against ADR-144's rule.
    fn check_made(&mut self, at: Duration, from: usize, bands: &[Band]) {
        for b in bands {
            let shape = (b.step, b.first, b.rows, b.cols);
            if self
                .band_since
                .get(&b.card)
                .is_none_or(|(was, _)| *was != shape)
            {
                self.band_since.insert(b.card, (shape, at));
            }
        }
        // A picture this frame made: only of a card that has waited one
        // make of its own since its band stood without its picture, and not
        // while the maker made this card's picture as its band is.
        for card in self.cards.made_since(from) {
            if !self.owing {
                continue;
            }
            let waited = self
                .bare_since
                .get(&card)
                .is_some_and(|since| at >= *since + self.make_of(card));
            let now_since = self.band_since.get(&card).map(|(_, t)| *t);
            let begun = self.making.as_ref().is_some_and(|(_, _, of, taken)| {
                *of == Some(card) && now_since.is_some_and(|t| *taken > t)
            });
            if !waited || begun {
                self.loop_made.push(format!(
                        "the frame at {at:?} made {card:x}'s picture, its band without one since {:?}, the maker {}",
                        self.bare_since.get(&card),
                        match &self.making {
                            Some((done, _, of, taken)) => format!(
                                "making {of:x?}'s from {taken:?} to {done:?}"
                            ),
                            None => "free".into(),
                        }
                    ));
            }
        }
    }

    fn frame(&mut self, due: Duration) {
        self.now = self.now.max(due);
        let at = self.now;
        let before = self.cards.made();
        let bytes = self.pipe.frame(&mut self.cards, at);
        self.frames.push((at, !bytes.is_empty()));
        let made = self.cards.made() - before;
        self.now += self.took(before);
        self.pipe.drawn(self.now);
        for probe in &mut self.probes {
            if probe.1.is_none() && probe.0 <= at {
                probe.1 = Some(self.now);
            }
        }
        self.pipe.landed(self.now);
        if made > 0 {
            self.made_in_frame.push((at, made));
        }
        let bands = self
            .pipe
            .shown()
            .map(|f| f.bands.clone())
            .unwrap_or_default();
        let card_at = |y: u16, x: u16| {
            bands
                .iter()
                .find(|b| b.row == y && b.col == x)
                .map(|b| b.card)
        };
        for (card, y, x) in self.screen.read(&bytes, &card_at) {
            let step = bands
                .iter()
                .find(|b| (b.row, b.col) == (y, x))
                .map_or(0, |b| b.step);
            self.sixels
                .push((self.now, card.unwrap_or(CardId::MAX), step));
        }
        self.check_made(at, before, &bands);
        // Each band without its picture, and for how long.
        for b in &bands {
            if b.rows == 0 || b.cols == 0 || b.row >= self.screen.rows || b.col >= self.screen.cols
            {
                continue;
            }
            let i = usize::from(b.row) * usize::from(self.screen.cols) + usize::from(b.col);
            if self.screen.cells[i] == Some(b.card) {
                if let Some(since) = self.blank_since.remove(&b.card) {
                    self.blank.push((since, self.now));
                }
                if let Some(since) = self.bare_since.remove(&b.card) {
                    self.bare.push((since, at.saturating_sub(since)));
                    // Made in this frame, or by the maker: the last picture of
                    // this card it handed back, taken when.
                    let taken = if self.cards.made_since(before).contains(&b.card) {
                        None
                    } else {
                        self.taken
                            .iter()
                            .rev()
                            .find(|t| t.0 == b.card && t.2 <= at)
                            .map(|t| t.1.saturating_sub(since))
                    };
                    self.started.push((since, taken));
                }
            } else {
                self.blank_since.entry(b.card).or_insert(self.now);
                self.bare_since.entry(b.card).or_insert(at);
            }
        }
        // Every picture on screen stands in a band of its own card.
        let cols = usize::from(self.screen.cols);
        for (i, cell) in self.screen.cells.iter().enumerate() {
            let Some(card) = cell else { continue };
            let (y, x) = (
                u16::try_from(i / cols).unwrap(),
                u16::try_from(i % cols).unwrap(),
            );
            let inside = bands.iter().any(|b| {
                b.card == *card
                    && (b.row..b.row + b.rows).contains(&y)
                    && (b.col..b.col + b.cols).contains(&x)
            });
            if !inside {
                self.stray.push((self.now, y, x));
            }
        }
        // Which step of each card the screen shows from now: its last
        // picture's, while any cell holds one of its pictures.
        for &card in self.cards.known.keys() {
            let on = self.screen.cells.contains(&Some(card));
            let step = self.sixels.iter().rev().find(|s| s.1 == card).map(|s| s.2);
            let now = (on.then_some(step).flatten()).map(|s| (s, self.now));
            let was = self.showing.get(&card).copied();
            if was.map(|w| w.0) == now.map(|n| n.0) {
                continue;
            }
            if let Some((step, since)) = was {
                self.shown_for
                    .push((card, step, self.now.saturating_sub(since)));
            }
            match now {
                Some(n) => self.showing.insert(card, n),
                None => self.showing.remove(&card),
            };
        }
    }
}

/// A band's step, first row of its card, rows and columns.
type Shape = (u8, u16, u16, u16);

/// What the replay is fed: a record of the log, the agent's probe, or a
/// line of the agent's that scrolls its screen.
enum Fed<'a> {
    Rec(&'a Rec<'a>),
    Probe(Vec<u8>),
    Line(Vec<u8>),
}

/// The log's records, and where `probed`, a write of the agent's every
/// [`PROBE`] from the board's card to the end: one letter at the foot of the
/// screen, in Claude Code's own lines below the conversation, the cursor
/// put back.
fn fed<'a>(
    recs: &'a [(Duration, Rec<'a>)],
    size: (u16, u16),
    probed: bool,
) -> Vec<(Duration, Fed<'a>)> {
    let mut out: Vec<(Duration, Fed<'a>)> = recs.iter().map(|(at, r)| (*at, Fed::Rec(r))).collect();
    if !probed {
        return out;
    }
    let from = recs
        .iter()
        .filter(|(_, r)| matches!(r, Rec::Card { .. }))
        .map(|(at, _)| *at)
        .next_back()
        .expect("the board");
    let end = recs.last().expect("records").0;
    let mut at = from;
    let mut n = 0u8;
    while at < end {
        let letter = char::from(b'a' + n % 26);
        let bytes = format!("\x1b7\x1b[{};{}H{letter}\x1b8", size.0, size.1 - 1).into_bytes();
        out.push((at, Fed::Probe(bytes)));
        at += PROBE;
        n = n.wrapping_add(1);
    }
    // At one time, the log's record first.
    out.sort_by_key(|(at, f)| (*at, matches!(f, Fed::Probe(_))));
    out
}

/// The log's records and, a second after its end, [`LINES`] lines of the
/// agent's, one every `every`, each scrolling its screen a row: the board,
/// settled and cut at the screen's top, is cut anew each time.
fn scrolled<'a>(
    recs: &'a [(Duration, Rec<'a>)],
    size: (u16, u16),
    every: Duration,
) -> Vec<(Duration, Fed<'a>)> {
    let mut out: Vec<(Duration, Fed<'a>)> = recs.iter().map(|(at, r)| (*at, Fed::Rec(r))).collect();
    let mut at = recs.last().expect("records").0 + Duration::from_secs(1);
    for n in 0..LINES {
        let letter = char::from(b'a' + n % 26);
        let bytes = format!("\x1b[{};1H\r\n{letter}", size.0).into_bytes();
        out.push((at, Fed::Line(bytes)));
        at += every;
    }
    out
}

fn replay(name: &str) -> Lab {
    replay_with(name, &[MAKE], true, Writes::None)
}

/// What the agent writes besides the log.
#[derive(Clone, Copy)]
enum Writes {
    None,
    /// A write every [`PROBE`] from the board's card on.
    Probed,
    /// A line every so often, scrolling the screen, in a quiet spell.
    Lines(Duration),
}

/// The log replayed with pictures that take `make` to make, each card's by
/// the order they came, the last for every card after, made away from the
/// loop where `owing`, and the agent's `writes` besides.
fn replay_with(name: &str, make: &[Duration], owing: bool, writes: Writes) -> Lab {
    let bytes = log_text(name);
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
    let cell = facts.cell_px.expect("foot's cell");
    let sixel = sink::make(Sink::Sixel, 10, &facts);
    let (entrance, steps) = sink::entrance(sixel.as_ref(), Some((10, 50)));
    let mut pipe = Pipe::new(size, facts, sixel, None);
    pipe.scene.entrance(entrance, steps);
    // As `tiles run` has it: pictures are made by its maker.
    pipe.owing(owing);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        screen: Screen::new(size, cell),
        make: make.to_vec(),
        owing,
        now: Duration::ZERO,
        making: None,
        frames: Vec::new(),
        band_since: BTreeMap::new(),
        loop_made: Vec::new(),
        waited: Vec::new(),
        made_in_frame: Vec::new(),
        sixels: Vec::new(),
        stray: Vec::new(),
        showing: BTreeMap::new(),
        shown_for: Vec::new(),
        probes: Vec::new(),
        blank_since: BTreeMap::new(),
        blank: Vec::new(),
        bare_since: BTreeMap::new(),
        bare: Vec::new(),
        lines: Vec::new(),
        taken: Vec::new(),
        started: Vec::new(),
    };
    let feed = match writes {
        Writes::None => fed(&recs, size, false),
        Writes::Probed => fed(&recs, size, true),
        Writes::Lines(every) => scrolled(&recs, size, every),
    };
    let end = feed.last().expect("records").0 + Duration::from_secs(1);
    for (at, fed) in feed {
        lab.run(at);
        let rec = match fed {
            Fed::Rec(rec) => rec,
            Fed::Probe(bytes) => {
                lab.now = lab.now.max(at);
                lab.probes.push((at, None));
                let _ = lab.pipe.feed(&bytes, lab.now);
                continue;
            }
            Fed::Line(bytes) => {
                lab.now = lab.now.max(at);
                lab.lines.push(at);
                let _ = lab.pipe.feed(&bytes, lab.now);
                continue;
            }
        };
        if lab.now > at && matches!(rec, Rec::Out(_)) {
            lab.waited.push((at, lab.now));
        }
        lab.now = lab.now.max(at);
        let now = lab.now;
        match *rec {
            Rec::Resize { rows, cols } => {
                let _ = lab.pipe.resize(rows, cols, now);
                lab.screen = Screen::new((rows, cols), cell);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.order.push(id);
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, now);
            }
            _ => {}
        }
    }
    lab.run(end);
    lab
}

/// On foot the agent's text never waits for a picture, the cut board's
/// reveal too: no write of the agent's comes while the loop makes one, no
/// frame makes one, no picture stands where its card is not, and every
/// card's entrance shows each of its steps on main's time: every moving
/// step on screen 50 ms, give or take a frame of the screen, however often
/// the card moved or was re-cut meanwhile, its picture sent again there.
#[test]
fn on_foot_the_agents_text_never_waits_for_a_picture() {
    let lab = replay("claude-board-cut.txt");
    let ids: Vec<CardId> = lab.cards.known.keys().copied().collect();
    assert_eq!(ids.len(), 2, "the card and the board");
    let mut bad = kept_to_the_rule(&lab);
    for (came, free) in &lab.waited {
        bad.push(format!(
            "a write at {came:?} waited {:?} for a picture",
            free.saturating_sub(*came)
        ));
    }
    for (at, n) in &lab.made_in_frame {
        bad.push(format!("the frame at {at:?} made {n} pictures"));
    }
    if let Some((at, y, x)) = lab.stray.first() {
        bad.push(format!(
            "{} cells of pictures where no band of their card is, the first at {at:?} on row {y} column {x}",
            lab.stray.len()
        ));
    }
    for id in ids {
        let mine: Vec<_> = lab.sixels.iter().filter(|s| s.1 == id).collect();
        let last = mine.iter().map(|s| s.2).max().unwrap_or(0);
        for step in 1..=last {
            if !mine.iter().any(|s| s.2 == step) {
                bad.push(format!("{id:x}: step {step} never shown"));
            }
        }
        for step in 1..last {
            let on: Duration = lab
                .shown_for
                .iter()
                .filter(|s| (s.0, s.1) == (id, step))
                .map(|s| s.2)
                .sum();
            if on + ONE_FRAME < STEP || on > STEP + ONE_FRAME {
                bad.push(format!("{id:x}: step {step} on screen {on:?}"));
            }
        }
        if last < 2 {
            bad.push(format!("{id:x}: steps up to {last}"));
        }
    }
    // The agent writes every few milliseconds: each write is on screen in
    // the first frame it would be in were pictures free (none owed, none
    // taking any time), give or take the floor between two frames, which a
    // frame writing a picture once made may have moved.
    let probed = replay_with("claude-board-cut.txt", &[MAKE], true, Writes::Probed);
    let free = replay_with(
        "claude-board-cut.txt",
        &[Duration::ZERO],
        false,
        Writes::Probed,
    );
    let owed = probed
        .probes
        .iter()
        .filter(|(at, _)| probed.blank.iter().any(|(from, to)| from <= at && at < to))
        .count();
    if owed == 0 {
        bad.push("no write of the agent's came while a band stood without its picture".into());
    }
    assert_eq!(probed.probes.len(), free.probes.len());
    let late: Vec<String> = probed
        .probes
        .iter()
        .zip(&free.probes)
        .filter_map(|((at, shown), (_, free))| match (shown, free) {
            (Some(shown), Some(free)) if *shown <= *free + FLOOR => None,
            _ => Some(format!(
                "a write at {at:?} on screen at {shown:?}, with pictures free at {free:?}"
            )),
        })
        .collect();
    if let Some(first) = late.first() {
        bad.push(format!(
            "{} of {} writes ({owed} while a picture was owed) later than with pictures free; {first}",
            late.len(),
            probed.probes.len()
        ));
    }
    assert!(bad.is_empty(), "on foot:\n{}", bad.join("\n"));
}

/// A board cut at the screen's top, scrolled a row by a line of the agent's
/// faster than a picture is made, Claude Code's lines every 16 ms: each
/// picture made away is of a cut the board no longer shows by the time it
/// comes. A maker come free takes the cut the board shows then, the
/// newest, and the board waits for that one; a board still without its
/// picture one make of its own after the frame that left it so, as `tiles
/// run`'s maker measured it, has its frame make it. Either way the board
/// stands without its picture no longer than one make after the maker's
/// start, and that start is never later than the floor between two frames:
/// one make and the floor at most, 38 ms on foot, counted from the making
/// of the frame that left it so to the making of the one that writes it.
#[test]
fn on_foot_a_cut_card_scrolled_faster_than_a_make_waits_one_make_after_the_maker_starts() {
    let lab = replay_with(
        "claude-board-cut.txt",
        &[MAKE],
        true,
        Writes::Lines(Duration::from_millis(16)),
    );
    let bare = scrolling(&lab);
    let mut bad = kept_to_the_rule(&lab);
    if let Some((since, _)) = lab.bare_since.first_key_value() {
        bad.push(format!("a band still without its picture since {since:?}"));
    }
    let long: Vec<_> = bare.iter().filter(|b| **b > MAKE + FLOOR).collect();
    if !long.is_empty() {
        bad.push(format!(
            "{} of {} times a band stood without its picture longer than a make and the floor: {long:?}",
            long.len(),
            bare.len()
        ));
    }
    // The maker's start: how long after the frame that left the board
    // without its picture the maker took the picture that ended that wait.
    let started: Vec<Option<Duration>> = lab
        .started
        .iter()
        .filter(|(since, _)| *since >= lab.lines[0])
        .map(|(_, taken)| *taken)
        .collect();
    let by_maker: Vec<Duration> = started.iter().flatten().copied().collect();
    if by_maker.is_empty() {
        bad.push(format!(
            "no wait of {} ended by a picture the maker made",
            started.len()
        ));
    }
    let slow: Vec<_> = by_maker.iter().filter(|s| **s > FLOOR).collect();
    if !slow.is_empty() {
        bad.push(format!(
            "{} of {} pictures the maker made to end a wait taken longer than the floor after it: {slow:?}",
            slow.len(),
            by_maker.len()
        ));
    }
    if bare.len() < 2 {
        bad.push(format!("the board cut anew {} times", bare.len()));
    }
    if let Some((at, y, x)) = lab.stray.first() {
        bad.push(format!(
            "{} cells of pictures where no band of their card is, the first at {at:?} on row {y} column {x}",
            lab.stray.len()
        ));
    }
    assert!(bad.is_empty(), "on foot:\n{}", bad.join("\n"));
}

/// The same board scrolled by a line a little slower than a make, every 40
/// ms: each line leaves it at most one make without its picture, and that
/// picture is made away, none in a frame, the agent's text never waiting.
#[test]
fn on_foot_a_cut_card_scrolled_a_little_slower_than_a_make_is_empty_a_make_a_line() {
    let lab = replay_with(
        "claude-board-cut.txt",
        &[MAKE],
        true,
        Writes::Lines(Duration::from_millis(40)),
    );
    let bare = scrolling(&lab);
    let mut bad = kept_to_the_rule(&lab);
    let long: Vec<_> = bare.iter().filter(|b| **b > MAKE).collect();
    if !long.is_empty() {
        bad.push(format!(
            "{} of {} times a band stood without its picture longer than a make: {long:?}",
            long.len(),
            bare.len()
        ));
    }
    if bare.len() > lab.lines.len() {
        bad.push(format!(
            "{} times without its picture for {} lines",
            bare.len(),
            lab.lines.len()
        ));
    }
    if bare.len() < 2 {
        bad.push(format!("the board cut anew {} times", bare.len()));
    }
    for (at, n) in lab
        .made_in_frame
        .iter()
        .filter(|(at, _)| *at >= lab.lines[0])
    {
        bad.push(format!("the frame at {at:?} made {n} pictures"));
    }
    assert!(bad.is_empty(), "on foot:\n{}", bad.join("\n"));
}

/// The card's pictures before the board's quick, about 3 ms each, the
/// board's 30 ms: the board owed waits one make of its own, not the
/// card's, before a frame makes its picture, and none while the maker makes
/// it as its band shows it.
#[test]
fn on_foot_a_card_waits_for_the_maker_one_make_of_its_own() {
    let lab = replay_with(
        "claude-board-cut.txt",
        &[Duration::from_millis(3), MAKE],
        true,
        Writes::Probed,
    );
    let bad = kept_to_the_rule(&lab);
    assert!(lab.frames.len() > 100, "{} frames", lab.frames.len());
    assert!(bad.is_empty(), "on foot:\n{}", bad.join("\n"));
}

/// What ADR-144 has the loop do while pictures are made away: a frame makes
/// a picture only of a card that has waited one make of its own, not one
/// the maker has begun as its band shows it, and no frame that writes comes
/// sooner than the floor after the last that wrote, nor any sooner than the
/// gap after the one before.
fn kept_to_the_rule(lab: &Lab) -> Vec<String> {
    let mut bad = lab.loop_made.clone();
    for pair in lab.frames.windows(2) {
        if pair[1].0 < pair[0].0 + GAP {
            bad.push(format!(
                "a frame at {:?}, {:?} after the one before",
                pair[1].0,
                pair[1].0.saturating_sub(pair[0].0)
            ));
        }
    }
    let wrote: Vec<Duration> = lab.frames.iter().filter(|f| f.1).map(|f| f.0).collect();
    for pair in wrote.windows(2) {
        if pair[1] < pair[0] + FLOOR {
            bad.push(format!(
                "a frame that wrote at {:?}, {:?} after the last that wrote",
                pair[1],
                pair[1].saturating_sub(pair[0])
            ));
        }
    }
    bad
}

/// How long the board stood without its picture each time it did once the
/// agent's lines began.
fn scrolling(lab: &Lab) -> Vec<Duration> {
    assert_eq!(lab.lines.len(), usize::from(LINES), "every line written");
    lab.bare
        .iter()
        .filter(|(since, _)| *since >= lab.lines[0])
        .map(|(_, long)| *long)
        .collect()
}
