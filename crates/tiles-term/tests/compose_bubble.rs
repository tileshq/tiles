//! The hover bubble over every recorded session (ADR-173): each recording
//! under `fixtures/compose`, and Claude Code's wheel over its charts on its
//! main screen, replayed through the cut-picture sink (Rex) and kitty's
//! placeholder sink, with a pointer that rests on a card whenever one has
//! settled. The bubble is asked for the band of the frame shown, as the
//! drawing thread answers it a frame or more later. What the terminal is
//! told is read back from the bytes, a bubble's placements kept until its
//! `d=i`, as kitty and Rex take it.
//!
//! The judge, after every write: one bubble at most stands, and each of its
//! pieces lies inside a band of its own card in the frame just written, in
//! the rows that frame shows, a frame before it; every bubble command is
//! inside a synchronized update.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tiles_term::compose::bubble::{Bubble, Piece, Told};
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, Band, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The bubble's image ids ([`tiles_term::compose::bubble`]).
const BUBBLE: [u32; 4] = [0x004f_ff00, 0x004f_ff02, 0x004f_ff04, 0x004f_ff06];

fn fixtures() -> String {
    format!("{}/../../fixtures/compose", env!("CARGO_MANIFEST_DIR"))
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let (cols, rows) = *self.known.get(&card)?;
        let mut png = format!("{card}:{step}:{first}:{count}:").into_bytes();
        png.resize(usize::from(cols) * usize::from(count.min(rows)) * 8, b'.');
        Some(png)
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

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// One standing bubble piece: screen row, column, rows, columns, and the
/// card it was asked over.
type Spot = (u16, u16, u16, u16);

/// The bubble's placements as the bytes leave them.
#[derive(Default)]
struct Term {
    at: (u16, u16),
    in_update: bool,
    /// Each bubble image's placement.
    placed: BTreeMap<u32, Spot>,
    /// Bubble commands seen outside an update.
    loose: usize,
}

impl Term {
    fn feed(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            let rest = &bytes[i..];
            if rest.starts_with(b"\x1b[?2026h") {
                self.in_update = true;
                i += 8;
            } else if rest.starts_with(b"\x1b[?2026l") {
                self.in_update = false;
                i += 8;
            } else if rest.starts_with(b"\x1b_G") {
                let end = find(rest, b"\x1b\\").unwrap_or(rest.len());
                self.command(&rest[3..end]);
                i += end + 2;
            } else if rest.starts_with(b"\x1b[") {
                let mut j = 2;
                while j < rest.len() && !(0x40..=0x7e).contains(&rest[j]) {
                    j += 1;
                }
                if rest.get(j) == Some(&b'H') {
                    let args = String::from_utf8_lossy(&rest[2..j]).to_string();
                    let mut it = args.split(';').map(|n| n.parse::<u16>().unwrap_or(1));
                    let row = it.next().unwrap_or(1).max(1) - 1;
                    let col = it.next().unwrap_or(1).max(1) - 1;
                    self.at = (row, col);
                }
                i += j + 1;
            } else {
                i += 1;
            }
        }
    }

    fn command(&mut self, body: &[u8]) {
        let keys = match find(body, b";") {
            Some(at) => &body[..at],
            None => body,
        };
        let keys: BTreeMap<String, String> = String::from_utf8_lossy(keys)
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let num = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok());
        let Some(id) = num("i").filter(|i| BUBBLE.contains(i)) else {
            return;
        };
        if !self.in_update {
            self.loose += 1;
        }
        match keys.get("a").map(String::as_str) {
            Some("T") => {
                let (w, h) = (num("s").unwrap_or(0), num("v").unwrap_or(0));
                // The judge's cells are 10 by 20 px.
                let cols = u16::try_from((num("X").unwrap_or(0) + w).div_ceil(10)).unwrap();
                let rows = u16::try_from((num("Y").unwrap_or(0) + h).div_ceil(20)).unwrap();
                self.placed.insert(id, (self.at.0, self.at.1, rows, cols));
            }
            Some("d") => {
                self.placed.remove(&id);
            }
            other => panic!("a bubble command this judge does not read: {other:?}"),
        }
    }
}

/// A piece over `band`'s card cell (`col`, `row`), from 0 on the card,
/// reaching `cols` by `rows` cells.
fn piece(col: u16, row: u16, cols: u16, rows: u16) -> Piece {
    Piece {
        col,
        row,
        x_px: 3,
        y_px: 5,
        cols,
        rows,
        width: u32::from(cols) * 10 - 3,
        height: u32::from(rows) * 20 - 5,
        zlib: Arc::new(vec![7; 32]),
    }
}

/// A small generator, fixed, so a failure is the same every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }
}

struct Lab {
    pipe: Pipe,
    cards: Cards,
    term: Term,
    now: Duration,
    dice: Dice,
    serial: u64,
    /// The band each bubble was asked for, by serial.
    asked: BTreeMap<u64, Band>,
    /// The bubble asked and not yet shown: the band the frame showed.
    due: Option<Band>,
    /// The bubble the pipe says it placed and has not taken away.
    standing: Option<u64>,
    /// Bubbles placed, writes judged.
    placed: usize,
    writes: usize,
    name: String,
}

impl Lab {
    fn write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.term.feed(bytes);
        self.writes += 1;
        if self.term.in_update {
            return;
        }
        let shown = self
            .pipe
            .shown()
            .map(|f| f.bands.clone())
            .unwrap_or_default();
        assert!(
            self.term.placed.len() <= 2,
            "{}: two bubbles at once: {:?}",
            self.name,
            self.term.placed
        );
        for told in self.pipe.hover_told() {
            match told {
                Told::Placed { serial, .. } => self.standing = Some(serial),
                Told::Gone { serial, .. } if self.standing == Some(serial) => self.standing = None,
                Told::Gone { .. } => {}
            }
        }
        if self.term.placed.is_empty() {
            return;
        }
        let Some((serial, band)) = self.standing.and_then(|s| Some((s, *self.asked.get(&s)?)))
        else {
            panic!(
                "{}: a bubble stands that the pipe took away: {:?}",
                self.name, self.term.placed
            );
        };
        assert!(
            shown.contains(&band),
            "{}: bubble {serial} stands over card {} where the frame just written no longer \
             shows its band {band:?}: {shown:?}",
            self.name,
            band.card
        );
        for (id, (r, c, rows, cols)) in &self.term.placed {
            assert!(
                *r >= band.row
                    && r + rows <= band.row + band.rows
                    && *c >= band.col
                    && c + cols <= band.col + band.cols,
                "{}: bubble {id} at {:?} reaches past its card's band {band:?}",
                self.name,
                (r, c, rows, cols)
            );
        }
    }

    /// The pointer rests on a settled card now and then, as the frame just
    /// written shows it; the bubble asked a frame ago goes up now, as the
    /// drawing thread answers.
    fn point(&mut self) {
        if let Some(band) = self.due.take() {
            self.serial += 1;
            self.asked.insert(self.serial, band);
            let (c, r) = (
                u16::try_from(self.dice.roll(u64::from(band.cols))).unwrap(),
                band.first + u16::try_from(self.dice.roll(u64::from(band.rows))).unwrap(),
            );
            let cols = (band.cols - c).min(3);
            let rows = (band.first + band.rows - r).min(2);
            let mut pieces = vec![piece(c, r, 1, 1)];
            if self.dice.roll(2) == 0 {
                pieces.push(piece(c, r, cols, rows));
            }
            self.pipe.hover(Some(Bubble {
                serial: self.serial,
                band,
                pieces,
            }));
        }
        match self.dice.roll(8) {
            0 => self.pipe.hover(None),
            1..=3 => {
                let bands = self
                    .pipe
                    .shown()
                    .map(|f| f.bands.clone())
                    .unwrap_or_default();
                let settled: Vec<Band> = bands.into_iter().filter(|b| b.step >= b.steps).collect();
                if !settled.is_empty() {
                    let at = usize::try_from(self.dice.roll(settled.len() as u64)).unwrap();
                    self.due = Some(settled[at]);
                }
            }
            _ => {}
        }
    }

    fn run(&mut self, until: Duration) {
        loop {
            while let Some(piece) = self.pipe.upload() {
                self.write(&piece);
            }
            let Some(due) = self.pipe.due().filter(|d| *d < until) else {
                break;
            };
            self.now = self.now.max(due);
            let bytes = self.pipe.frame(&mut self.cards, self.now);
            let placed = self.term.placed.len();
            self.write(&bytes);
            if self.term.placed.len() > placed || find(&bytes, b"o=z").is_some() {
                self.placed += 1;
            }
            self.pipe.landed(self.now);
            self.point();
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }
}

/// Replays the recording at `path` through `kind`, the wheel's notches
/// after it on a recording that has Tiles' own mouse.
fn replay(path: &str, kind: Sink, wheel: &[(u64, i32)], seed: u64) -> Lab {
    let bytes = log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log");
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let mut facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .expect("facts");
    facts.cell_px = Some((10, 20));
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap_or((56, 120));
    let made = sink::make(kind, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.router.ledger.hover(true);
    pipe.scene.entrance(Some((10, 50)), steps);
    let end = recs.last().expect("records").0 + Duration::from_secs(2);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        term: Term::default(),
        now: Duration::ZERO,
        dice: Dice(seed | 1),
        serial: 0,
        asked: BTreeMap::new(),
        due: None,
        standing: None,
        placed: 0,
        writes: 0,
        name: format!("{path} through {kind:?}"),
    };
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        let at = lab.now;
        match *rec {
            Rec::Resize { rows, cols } => {
                // As the loop does at a resize.
                lab.pipe.hover(None);
                let _ = lab.pipe.resize(rows, cols, at);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, at);
                let mouse = lab.pipe.mouse();
                lab.write(&mouse);
            }
            _ => {}
        }
    }
    lab.run(end);
    for &(ms, lines) in wheel {
        let at = end + Duration::from_millis(ms);
        lab.run(at);
        lab.now = lab.now.max(at);
        if lab.pipe.owns_mouse() {
            // The wheel is a drop event: the input takes the bubble away.
            lab.pipe.hover(None);
            lab.pipe.scroll(lines);
        }
    }
    let last = end + Duration::from_secs(3);
    lab.run(last);
    let out = lab.pipe.leave();
    lab.write(&out);
    assert!(
        lab.term.placed.is_empty(),
        "{}: a bubble left at the end",
        lab.name
    );
    assert_eq!(
        lab.term.loose, 0,
        "{}: a bubble command outside an update",
        lab.name
    );
    lab
}

fn recordings() -> Vec<String> {
    let mut paths = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(fixtures())];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("the fixtures").flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                paths.push(path.to_string_lossy().to_string());
            }
        }
    }
    paths.sort();
    assert!(paths.len() >= 15, "the recordings: {paths:?}");
    paths
}

/// Up a notch at a time to the charts above, then down.
fn notches() -> Vec<(u64, i32)> {
    let up = (0..6).map(|n| (n * 120, 3));
    let down = (0..6).map(|n| (1_500 + n * 120, -3));
    up.chain(down).collect()
}

#[test]
fn a_bubble_stands_only_over_its_card_as_the_frame_just_written_shows_it() {
    let mut placed = 0;
    let mut writes = 0;
    for kind in [Sink::Precut, Sink::PlaceholderKitty] {
        for (n, path) in recordings().iter().enumerate() {
            // One seed a recording, the pointer's pace alternating.
            let seed = 0x9e37_79b9_u64 ^ ((n as u64 & 1) * 0x2545_f491);
            let lab = replay(path, kind, &[], seed.wrapping_add(n as u64));
            placed += lab.placed;
            writes += lab.writes;
        }
        let wheel = format!("{}/kitty/claude-wheel-051.txt", fixtures());
        for seed in 1..=2u64 {
            let lab = replay(&wheel, kind, &notches(), seed * 0x1000_0001);
            assert!(lab.placed > 0, "{}: no bubble went up", lab.name);
            placed += lab.placed;
            writes += lab.writes;
        }
    }
    println!("{placed} bubbles placed over {writes} writes");
    assert!(placed > 100, "the judge judged little: {placed} bubbles");
}
