//! A board taller than the screen, cut, on foot under Claude Code on its
//! main screen: Claude Code 2.1.333 with a scripted model, recorded in foot
//! 1.16.2 at scale 1 (`fixtures/compose/foot/claude-board-cut.txt`: Claude's
//! setup, a card, then the before/after board of 85 rows to its settling;
//! the scratch path written over byte for byte). On foot each step is a
//! whole sixel. Live, the board's reveal was made in its own frame, for its
//! place came with the write that revealed it: the agent's next write came
//! 16 ms later, while it was made, and showed only after it (ADR-114).
//!
//! The agent's text never waits for a picture (ADR-142): `tiles run` makes
//! every picture on a thread of its own, a frame's text goes at once, and a
//! picture not made yet goes when it is, its entrance waiting for it. Here
//! the loop and that one maker run on the log's clock, each picture taking
//! as long to make as the live taps timed a board's at scale 1. The log's
//! own writes seldom fall while a picture is owed, so the same replay is run
//! again with a write of the agent's every few milliseconds, and each of
//! those must reach the screen as soon as it would were pictures free.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, FLOOR, Made, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec, Source};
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
/// picture's pixels as they are had, wherever that is.
#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
    made: Arc<AtomicUsize>,
}

/// A card's rows of frame `step`, 9 by 18 pixels a cell.
fn pixels(made: &AtomicUsize, cols: u16, count: u16, step: u8) -> Option<Rgba> {
    made.fetch_add(1, Ordering::SeqCst);
    let (w, h) = (u32::from(cols) * 9, u32::from(count) * 18);
    let px = [step.min(200), 90, 160, 255].repeat(usize::try_from(w * h).ok()?);
    Rgba::new(w, h, px)
}

impl Cards {
    fn made(&self) -> usize {
        self.made.load(Ordering::SeqCst)
    }
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
    }
    fn rgba(&mut self, card: CardId, step: u8, _: u16, count: u16) -> Option<Rgba> {
        let (cols, _) = *self.known.get(&card)?;
        pixels(&self.made, cols, count, step)
    }
    /// Had when the source is called, as `tiles run`'s cards read and
    /// decode their file then.
    fn source(&mut self, card: CardId, step: u8, _: u16, count: u16) -> Option<Source> {
        let (cols, _) = *self.known.get(&card)?;
        let made = self.made.clone();
        Some(Box::new(move || pixels(&made, cols, count, step)))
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
    /// How long a picture takes to make.
    make: Duration,
    /// The loop is busy until then.
    now: Duration,
    /// The maker's picture and when it is done.
    making: Option<(Duration, Made)>,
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
}

impl Lab {
    /// Frames, the maker's pictures and pictures to make until `until`,
    /// when the agent writes next.
    fn run(&mut self, until: Duration) {
        loop {
            if let Some((done, _)) = &self.making
                && *done <= self.now
            {
                let (_, made) = self.making.take().unwrap();
                self.pipe.made(made);
                continue;
            }
            let due = self.pipe.due();
            if let Some(due) = due.filter(|d| *d <= self.now) {
                self.frame(due);
                continue;
            }
            if self.making.is_none() {
                let before = self.cards.made();
                let job = self.pipe.ahead(&mut self.cards);
                // Made here: on the loop.
                self.now += self.make * u32::try_from(self.cards.made() - before).unwrap();
                if let Some(job) = job {
                    let before = self.cards.made();
                    let made = job.run();
                    let took = self.make * u32::try_from(self.cards.made() - before).unwrap();
                    self.making = Some((self.now + took, made));
                    continue;
                }
                if self.cards.made() > before {
                    continue;
                }
            }
            let next = [due, self.making.as_ref().map(|(t, _)| *t)]
                .into_iter()
                .flatten()
                .min();
            match next {
                Some(t) if t < until => self.now = self.now.max(t),
                _ => break,
            }
        }
    }

    fn frame(&mut self, due: Duration) {
        self.now = self.now.max(due);
        let at = self.now;
        let before = self.cards.made();
        let bytes = self.pipe.frame(&mut self.cards, at);
        let made = self.cards.made() - before;
        self.now += self.make * u32::try_from(made).unwrap();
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
            } else {
                self.blank_since.entry(b.card).or_insert(self.now);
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

/// What the replay is fed: a record of the log, or the agent's probe.
enum Fed<'a> {
    Rec(&'a Rec<'a>),
    Probe(Vec<u8>),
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

fn replay(name: &str) -> Lab {
    replay_with(name, MAKE, true, false)
}

/// The log replayed with pictures that take `make` to make, made away from
/// the loop where `owing`, and probed with the agent's writes where
/// `probed`.
fn replay_with(name: &str, make: Duration, owing: bool, probed: bool) -> Lab {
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
        make,
        now: Duration::ZERO,
        making: None,
        waited: Vec::new(),
        made_in_frame: Vec::new(),
        sixels: Vec::new(),
        stray: Vec::new(),
        showing: BTreeMap::new(),
        shown_for: Vec::new(),
        probes: Vec::new(),
        blank_since: BTreeMap::new(),
        blank: Vec::new(),
    };
    for (at, fed) in fed(&recs, size, probed) {
        lab.run(at);
        let rec = match fed {
            Fed::Rec(rec) => rec,
            Fed::Probe(bytes) => {
                lab.now = lab.now.max(at);
                lab.probes.push((at, None));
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
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, now);
            }
            _ => {}
        }
    }
    let end = recs.last().expect("records").0 + Duration::from_secs(1);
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
    let mut bad = Vec::new();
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
    let probed = replay_with("claude-board-cut.txt", MAKE, true, true);
    let free = replay_with("claude-board-cut.txt", Duration::ZERO, false, true);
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
