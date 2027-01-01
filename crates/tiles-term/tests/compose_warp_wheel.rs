//! The wheel over Claude Code's main screen on the cut-picture route
//! (Warp): the person wheels up to see the charts above and back down.
//! Claude Code 2.1.333 with a scripted model, recorded in kitty 0.51.1
//! (`fixtures/compose/kitty/claude-wheel-051.txt`), replayed through the
//! pre-cut sink. The wheel is Tiles' own on Claude's main screen, so each
//! step moves every card on our screen. What the terminal is told is read
//! back from the bytes: each picture's placements, kept until a delete.
//! Every recording under `fixtures/compose` goes through the same sink too,
//! its resizes with it.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Made, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// The recordings' folder.
fn fixtures() -> String {
    format!("{}/../../fixtures/compose", env!("CARGO_MANIFEST_DIR"))
}

fn log_text(path: &str) -> Vec<u8> {
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// How long a picture is in the terminal before it is surely shown: Warp
/// shows no card until it has decoded the picture, 33 to 100 ms, and a
/// picture replaced a tick (50 ms) after its replacement left no frame
/// without the card in 312 (ADR-044).
const TICK: Duration = Duration::from_millis(50);

/// The longest the terminal may show a card where an earlier frame had it:
/// a copy replaced at its place with the same card rows stays under its
/// replacement until that has been in the terminal a tick, counted from
/// when a slow terminal took it in (ADR-122). A card that moves goes up in
/// the frame that moves it, under a new id: nothing waits for a picture
/// sent ahead.
const LAG: Duration = Duration::from_millis(200);

/// A 24-byte PNG header naming a picture `cols` columns wide and `count`
/// card rows tall, 10 pixels a column and 20 a row.
fn png_header(cols: u16, count: u16) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&(u32::from(cols) * 10).to_be_bytes());
    png.extend_from_slice(&(u32::from(count) * 20).to_be_bytes());
    png
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let (cols, rows) = *self.known.get(&card)?;
        // A picture's bytes name what it shows, and weigh what a card's do.
        let mut png = png_header(cols, count);
        let mut text = format!("{card}:{step}:{first}:{count}:").into_bytes();
        text.resize(usize::from(cols) * usize::from(count.min(rows)) * 60, b'.');
        png.extend(text);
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

/// One placement the terminal shows: screen row, column, rows, columns.
type Spot = (u16, u16, u16, u16);

/// A card row in sight: card, card row, screen row, first column and the
/// column after the last.
type Seg = (CardId, u16, u16, u16, u16);

/// Where a frame shows a card: card, screen row, column, rows, columns and
/// the first card row.
type Put = (CardId, u16, u16, u16, u16, u16);

/// Card rows, each with the screen rows it is in sight at.
type Rows = BTreeMap<u16, BTreeSet<u16>>;

/// Where a frame shows a card: its bands' rows and columns, and each of its
/// rows' screen rows.
#[derive(Default)]
struct Layout {
    spots: BTreeSet<(u16, u16)>,
    rows: Rows,
}

/// Warp's pictures as the bytes leave them. Warp keeps the old copy of an
/// image placed again (ADR-004, ADR-011, ADR-030): a placement adds one,
/// `d=i` takes none away, and only `d=I` or the image sent again under its
/// id does. A terminal that cuts a placed picture to its source rectangle
/// (Rex, `WezTerm`, VS Code) reads the kitty protocol's placement ids: an
/// image placed again under a placement id it has moves that placement.
#[derive(Default)]
struct Term {
    /// Placing an image again under a placement id it has moves that one.
    replaces: bool,
    /// Each placement's placement id, by image and the order it came in.
    pids: BTreeMap<(u32, u32), u32>,
    /// Row and column of the cursor, from 0.
    at: (u16, u16),
    /// Each image's placements by the order they came in.
    placed: BTreeMap<u32, BTreeMap<u32, Spot>>,
    /// Placements made so far.
    count: u32,
    /// The card each image shows, read from its bytes.
    card_of: BTreeMap<u32, CardId>,
    /// When each image was first placed.
    born: BTreeMap<u32, Duration>,
    /// The clock of the write being read.
    now: Duration,
    /// A picture sent in chunks: its first chunk's keys and the cursor
    /// then, until its last chunk.
    sending: Option<(BTreeMap<String, String>, (u16, u16))>,
    /// Inside a synchronized update: the terminal shows it whole at its end.
    in_update: bool,
    /// Each placement's stacking order, by image and placement id.
    z: BTreeMap<(u32, u32), i32>,
    /// The card row each picture starts at, read from its bytes.
    first: BTreeMap<u32, u16>,
    /// The first card row each placement shows, from its picture's own
    /// first and its source rectangle's row offset.
    placed_first: BTreeMap<(u32, u32), u16>,
    /// When each picture's bytes came.
    sent: BTreeMap<u32, Duration>,
}

impl Term {
    fn feed(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"\x1b_G") {
                let end = find(&bytes[i..], b"\x1b\\").map_or(bytes.len(), |e| i + e);
                self.command(&bytes[i + 3..end]);
                i = end + 2;
            } else if bytes[i..].starts_with(b"\x1b[") {
                let mut j = i + 2;
                while j < bytes.len() && !(0x40..=0x7e).contains(&bytes[j]) {
                    j += 1;
                }
                if bytes.get(j) == Some(&b'H') {
                    let args = String::from_utf8_lossy(&bytes[i + 2..j]).to_string();
                    let mut it = args.split(';').map(|n| n.parse::<u16>().unwrap_or(1));
                    let row = it.next().unwrap_or(1).max(1) - 1;
                    let col = it.next().unwrap_or(1).max(1) - 1;
                    self.at = (row, col);
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }

    fn command(&mut self, body: &[u8]) {
        let (keys, data) = match find(body, b";") {
            Some(at) => (&body[..at], &body[at + 1..]),
            None => (body, &b""[..]),
        };
        let mut keys: BTreeMap<String, String> = String::from_utf8_lossy(keys)
            .split(',')
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let more = keys.get("m").is_some_and(|m| m == "1");
        let mut at = self.at;
        // A chunk after the first carries no keys but `m`.
        if let Some((first, then)) = self.sending.take().filter(|_| !keys.contains_key("i")) {
            keys = first;
            at = then;
        }
        if more {
            if keys.contains_key("i") && !data.is_empty() {
                self.name(&keys, data);
            }
            self.sending = Some((keys, at));
            return;
        }
        if !data.is_empty() {
            self.name(&keys, data);
        }
        let num = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok());
        let Some(id) = num("i") else { return };
        let action = keys.get("a").map_or("t", String::as_str);
        if matches!(action, "t" | "T") {
            self.sent.insert(id, self.now);
            self.placed.remove(&id);
            self.placed_first.retain(|(i, _), _| *i != id);
            self.born.remove(&id);
        }
        if matches!(action, "T" | "p") {
            let spot = (
                at.0,
                at.1,
                u16::try_from(num("r").unwrap_or(0)).unwrap_or(0),
                u16::try_from(num("c").unwrap_or(0)).unwrap_or(0),
            );
            let pid = num("p").unwrap_or(0);
            if self.replaces && pid != 0 {
                let again: Vec<u32> = self
                    .pids
                    .iter()
                    .filter(|((i, _), p)| *i == id && **p == pid)
                    .map(|((_, order), _)| *order)
                    .collect();
                for order in again {
                    if let Some(spots) = self.placed.get_mut(&id) {
                        spots.remove(&order);
                    }
                    self.pids.remove(&(id, order));
                    self.placed_first.remove(&(id, order));
                    self.z.remove(&(id, order));
                }
            }
            self.count += 1;
            self.placed.entry(id).or_default().insert(self.count, spot);
            self.pids.insert((id, self.count), pid);
            let y = num("y").unwrap_or(0);
            let first = self.first.get(&id).copied().unwrap_or(0);
            let first = first.saturating_add(u16::try_from(y / 20).unwrap_or(u16::MAX));
            self.placed_first.insert((id, self.count), first);
            let z = keys.get("z").and_then(|v| v.parse::<i32>().ok());
            self.z.insert((id, self.count), z.unwrap_or(0));
            self.born.entry(id).or_insert(self.now);
        }
        if action == "d" {
            match keys.get("d").map(String::as_str) {
                Some("i") => {}
                Some("I") => {
                    self.placed.remove(&id);
                    self.placed_first.retain(|(i, _), _| *i != id);
                }
                _ => panic!("a delete this test does not read: {keys:?}"),
            }
        }
    }

    /// The card a picture's first bytes name.
    fn name(&mut self, keys: &BTreeMap<String, String>, data: &[u8]) {
        let Some(id) = keys.get("i").and_then(|v| v.parse::<u32>().ok()) else {
            return;
        };
        if self.card_of.contains_key(&id) {
            return;
        }
        let bytes = base64_head(data);
        let bytes = if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            &bytes[24..]
        } else {
            &bytes[..]
        };
        let text = String::from_utf8_lossy(bytes);
        let mut parts = text.split(':');
        if let Some(card) = parts.next().and_then(|c| c.parse().ok()) {
            self.card_of.insert(id, card);
        }
        if let Some(first) = parts.nth(1).and_then(|f| f.parse().ok()) {
            self.first.insert(id, first);
        }
    }

    /// The first card row placement `(image, order)` shows.
    fn first_at(&self, image: u32, order: u32) -> u16 {
        self.placed_first
            .get(&(image, order))
            .copied()
            .unwrap_or_else(|| self.first.get(&image).copied().unwrap_or(0))
    }

    /// Each card's placements on screen.
    fn cards(&self) -> BTreeMap<CardId, Vec<Spot>> {
        let mut out: BTreeMap<CardId, Vec<Spot>> = BTreeMap::new();
        for (image, spots) in &self.placed {
            let card = self.card_of.get(image).copied().unwrap_or(0);
            out.entry(card).or_default().extend(spots.values().copied());
        }
        out
    }

    /// Each card's rows in sight at two screen rows or more, and those
    /// screen rows: at each cell the placement stacked highest shows, and a
    /// placement at screen row `r` shows its picture's first card row there.
    fn twice(&self) -> BTreeMap<CardId, Rows> {
        let card = |i: &u32| self.card_of.get(i).copied().unwrap_or(0);
        let mut all: Vec<(i32, u32, Spot, u16)> = Vec::new();
        for (image, spots) in &self.placed {
            for (p, spot) in spots {
                let z = self.z.get(&(*image, *p)).copied().unwrap_or(0);
                all.push((z, *image, *spot, self.first_at(*image, *p)));
            }
        }
        let mut count: BTreeMap<CardId, usize> = BTreeMap::new();
        for (_, image, _, _) in &all {
            *count.entry(card(image)).or_default() += 1;
        }
        let over = |z: i32, image: u32, y: u16, x: u16| {
            all.iter().any(|(z2, i2, (r, c, rows, cols), _)| {
                (*z2, *i2) > (z, image)
                    && (*r..r + rows).contains(&y)
                    && (*c..c + cols).contains(&x)
            })
        };
        let mut out = BTreeMap::new();
        for (c, _) in count.into_iter().filter(|(_, n)| *n > 1) {
            let mut at: BTreeMap<u16, BTreeSet<u16>> = BTreeMap::new();
            for (z, image, (r, col, rows, cols), first) in all.iter().filter(|a| card(&a.1) == c) {
                for y in *r..r + rows {
                    if (*col..col + cols).any(|x| !over(*z, *image, y, x)) {
                        at.entry(*first + (y - r)).or_default().insert(y);
                    }
                }
            }
            at.retain(|_, rows| rows.len() > 1);
            if !at.is_empty() {
                out.insert(c, at);
            }
        }
        out
    }

    /// When the oldest of each card's pictures on screen was placed.
    fn since(&self) -> BTreeMap<CardId, Duration> {
        let mut out: BTreeMap<CardId, Duration> = BTreeMap::new();
        for (image, _) in self.placed.iter().filter(|(_, p)| !p.is_empty()) {
            let card = self.card_of.get(image).copied().unwrap_or(0);
            let born = self.born.get(image).copied().unwrap_or_default();
            let at = out.entry(card).or_insert(born);
            *at = (*at).min(born);
        }
        out
    }

    /// Each card row in sight, as the placement stacked highest at each
    /// cell shows it: a placement at screen row `r` shows its picture's
    /// first card row there.
    fn visible(&self) -> Vec<Seg> {
        let mut all: Vec<(i32, u32, Spot, u16)> = Vec::new();
        for (image, spots) in &self.placed {
            for (p, spot) in spots {
                let z = self.z.get(&(*image, *p)).copied().unwrap_or(0);
                all.push((z, *image, *spot, self.first_at(*image, *p)));
            }
        }
        let mut out = Vec::new();
        for (z, image, (r, col, rows, cols), first) in &all {
            let card = self.card_of.get(image).copied().unwrap_or(0);
            for y in *r..r + rows {
                // The columns of this row no placement stacked higher hides.
                let mut open = vec![(*col, col + cols)];
                for (z2, i2, (r2, c2, rows2, cols2), _) in &all {
                    if (*z2, *i2) <= (*z, *image) || !(*r2..r2 + rows2).contains(&y) {
                        continue;
                    }
                    let (a, b) = (*c2, c2 + cols2);
                    open = open
                        .into_iter()
                        .flat_map(|(x0, x1)| {
                            [(x0, x1.min(a)), (x0.max(b), x1)]
                                .into_iter()
                                .filter(|(p, q)| p < q)
                        })
                        .collect();
                }
                for (x0, x1) in open {
                    out.push((card, *first + (y - r), y, x0, x1));
                }
            }
        }
        out
    }

    /// Each placement on screen, by its image.
    fn pics(&self) -> Vec<(u32, Spot, u16)> {
        let mut out = Vec::new();
        for (image, spots) in &self.placed {
            for (p, spot) in spots {
                out.push((*image, *spot, self.first_at(*image, *p)));
            }
        }
        out
    }

    /// The images placed somewhere, with the row and column of each
    /// placement.
    fn shown(&self) -> BTreeMap<u32, BTreeSet<(u16, u16)>> {
        let placed = self.placed.iter().filter(|(_, p)| !p.is_empty());
        let at = |p: &BTreeMap<u32, Spot>| p.values().map(|s| (s.0, s.1)).collect();
        placed.map(|(i, p)| (*i, at(p))).collect()
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// The bytes of `bytes`' picture commands.
fn picture_bytes(bytes: &[u8]) -> usize {
    let mut total = 0;
    let mut rest = bytes;
    while let Some(at) = find(rest, b"\x1b_G") {
        let end = find(&rest[at..], b"\x1b\\").map_or(rest.len(), |e| at + e + 2);
        total += end - at;
        rest = &rest[end..];
    }
    total
}

/// The median and the 95th percentile of `all`.
fn spread<T: Ord + Copy + Default>(mut all: Vec<T>) -> (T, T) {
    all.sort_unstable();
    let at = |p: usize| {
        let n = all.len().saturating_sub(1) * p / 100;
        all.get(n).copied().unwrap_or_default()
    };
    (at(50), at(95))
}

/// What a wheel step costs: the steps, the blank of a card's rows a step
/// with a decode of 33 and of 100 ms, and the picture bytes a step, each
/// as its median and 95th percentile.
struct Cost {
    steps: usize,
    blank_33: (Duration, Duration),
    blank_100: (Duration, Duration),
    bytes: (usize, usize),
}

impl Cost {
    fn of(lab: &Lab, until: Duration) -> Self {
        let (blank_33, bytes) = lab.steps(Duration::from_millis(33), until);
        let (blank_100, _) = lab.steps(Duration::from_millis(100), until);
        Self {
            steps: bytes.len(),
            blank_33: spread(blank_33),
            blank_100: spread(blank_100),
            bytes: spread(bytes),
        }
    }
}

/// The first bytes of a base64 payload, decoded.
fn base64_head(data: &[u8]) -> Vec<u8> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in data.iter().take(256) {
        let Some(v) = ABC.iter().position(|&a| a == c) else {
            break;
        };
        acc = (acc << 6) | u32::try_from(v).unwrap_or(0);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or(0));
        }
    }
    out
}

/// What the replay saw.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    term: Term,
    now: Duration,
    /// After each write: when, each card's placements, and where the last
    /// frame shows each card.
    states: Vec<State>,
    /// Where the last frame written shows each card.
    want: BTreeMap<CardId, Vec<Spot>>,
    /// Bytes written after `wheel_from`.
    wheel_bytes: usize,
    wheel_from: Duration,
    /// How fast the terminal takes bytes in, per second: the loop waits for
    /// each write.
    rate: u64,
    /// After each write: each card's images on screen, and when each was
    /// first placed.
    images: Vec<(Duration, Images)>,
    /// Deletes written outside a synchronized update, and when.
    loose: Vec<Duration>,
    /// Pictures of a card taken away while every copy of it left at their
    /// place had been placed less than a tick before, in an earlier update:
    /// when, how long the newest there had been placed, what.
    early: Vec<(Duration, Duration, String)>,
    /// Pictures taken away in the update that places what replaces them,
    /// at their place or where their card moved (ADR-115's swap; whether
    /// Warp blinks then is the Mac's).
    swaps: usize,
    /// Of those, the ones whose replacement came less than a tick before:
    /// ADR-044's blink, if Warp has not decoded it.
    cold: usize,
    /// After each write, as [`Lab::states`]: each card's rows in sight at
    /// two screen rows, and when its oldest picture on screen was placed.
    twice: Vec<(BTreeMap<CardId, Rows>, BTreeMap<CardId, Duration>)>,
    /// Each frame written: when the terminal had read it, and where it
    /// shows each card.
    layouts: Vec<(Duration, BTreeMap<CardId, Layout>)>,
    /// After each write, as [`Lab::states`]: each card row in sight, and
    /// where the last frame written shows each card.
    sights: Vec<(Vec<Seg>, Vec<Put>)>,
    /// Where the last frame written shows each card.
    puts: Vec<Put>,
    /// After each write, as [`Lab::states`]: each placement on screen, and
    /// the first card row it shows.
    pics: Vec<Vec<(u32, Spot, u16)>>,
    /// Each frame written, as [`Lab::layouts`]: the bytes of its picture
    /// commands.
    frame_pics: Vec<usize>,
    /// How long the maker thread takes for a picture, where the session
    /// has one, as the product does (ADR-199): one picture at a time.
    make: Option<Duration>,
    /// The picture the maker is making, and when it is made.
    making: Option<(Duration, Made)>,
}

/// Each card's images on screen, and when each was first placed.
type Images = BTreeMap<CardId, Vec<(u32, Duration)>>;

/// After a write: when, each card's placements, where the last frame shows
/// each card.
type State = (
    Duration,
    BTreeMap<CardId, Vec<Spot>>,
    BTreeMap<CardId, Vec<Spot>>,
);

impl Lab {
    /// Writes `bytes`, which the terminal reads at [`Lab::rate`]: what
    /// a synchronized update holds shows once its end is read, and each
    /// picture command outside one once its own last byte is.
    fn write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if self.now >= self.wheel_from {
            self.wheel_bytes += bytes.len();
        }
        let mut from = 0;
        while from < bytes.len() {
            let rest = &bytes[from..];
            let outside = !self.term.in_update;
            let end = if self.term.in_update {
                find(rest, b"\x1b[?2026l").map(|at| {
                    self.term.in_update = false;
                    at + 8
                })
            } else {
                let begin = find(rest, b"\x1b[?2026h");
                let apc = find(rest, b"\x1b\\").map(|at| at + 2);
                match (begin, apc) {
                    (Some(b), Some(a)) if a <= b => Some(a),
                    (Some(b), _) => {
                        self.term.in_update = true;
                        Some(b + 8)
                    }
                    (None, a) => a,
                }
            }
            .unwrap_or(rest.len());
            let piece = &rest[..end];
            from += end;
            let begin = find(piece, b"\x1b[?2026h").unwrap_or(piece.len());
            if outside && find(&piece[..begin], b"\x1b_Ga=d").is_some() {
                self.loose.push(self.now);
            }
            let took = u64::try_from(piece.len()).unwrap_or(u64::MAX) * 1_000_000 / self.rate;
            self.now += Duration::from_micros(took);
            self.term.now = self.now;
            let before = self.term.shown();
            self.term.feed(piece);
            if self.term.in_update {
                continue;
            }
            self.commit(&before);
            let mut images: BTreeMap<CardId, Vec<(u32, Duration)>> = BTreeMap::new();
            for image in self
                .term
                .placed
                .iter()
                .filter(|(_, p)| !p.is_empty())
                .map(|(i, _)| *i)
            {
                let card = self.term.card_of.get(&image).copied().unwrap_or(0);
                let born = self.term.born.get(&image).copied().unwrap_or_default();
                images.entry(card).or_default().push((image, born));
            }
            self.images.push((self.now, images));
        }
    }

    /// The longest a replaced picture stayed on screen after the one that
    /// replaces it was placed, and when.
    fn lingers(&self, until: Duration) -> (Duration, Duration, String) {
        let mut worst = (Duration::ZERO, Duration::ZERO, String::new());
        for (k, (_, cards)) in self.images.iter().enumerate() {
            let next = self.images.get(k + 1).map_or(until, |s| s.0);
            for (card, images) in cards {
                if images.len() < 2 {
                    continue;
                }
                let newest = images.iter().map(|i| i.1).max().unwrap_or_default();
                let long = next.saturating_sub(newest);
                if long > worst.0 {
                    worst = (long, newest, format!("card {card}: {images:?}"));
                }
            }
        }
        worst
    }

    /// Every frame due before `until`, and the pictures sent between them,
    /// as the session's loop writes them.
    fn run(&mut self, until: Duration) {
        loop {
            while let Some(piece) = self.pipe.upload() {
                self.write(&piece);
            }
            self.start_make();
            let due = self.pipe.due().filter(|d| *d < until);
            let ready = self.making.as_ref().map(|m| m.0).filter(|r| *r < until);
            if let Some(ready) = ready
                && due.is_none_or(|d| ready <= d)
            {
                self.land_make(ready);
                continue;
            }
            let Some(due) = due else {
                break;
            };
            self.now = self.now.max(due);
            let bytes = self.pipe.frame(&mut self.cards, self.now);
            let mark = self.states.len();
            self.write(&bytes);
            self.shown(mark);
            self.frame_pics.push(picture_bytes(&bytes));
            self.pipe.landed(self.now);
            if self.pipe.due() == Some(due) {
                // Only a picture made can move a frame the loop keeps.
                match self.making.as_ref().map(|m| m.0).filter(|r| *r < until) {
                    Some(ready) => self.land_make(ready),
                    None => break,
                }
            }
        }
    }

    /// The maker takes the next picture the sink asks for, if it is idle.
    fn start_make(&mut self) {
        let Some(make) = self.make else {
            return;
        };
        if self.making.is_some() || self.pipe.making().is_none() {
            return;
        }
        if let Some(job) = self.pipe.ahead(&mut self.cards) {
            self.making = Some((self.now + make, job.run().took(make)));
        }
    }

    /// The picture the maker made by `ready` goes to the sink.
    fn land_make(&mut self, ready: Duration) {
        if let Some((_, made)) = self.making.take() {
            self.now = self.now.max(ready);
            self.pipe.made(made);
        }
    }

    /// What one update's end, or one picture command outside an update,
    /// leaves on screen, read against `before`, the images placed before
    /// it and where: each picture taken away while every copy of its card
    /// left at its place had been placed less than a tick before, in an
    /// earlier update; the swaps; and the state.
    fn commit(&mut self, before: &BTreeMap<u32, BTreeSet<(u16, u16)>>) {
        let now = self.now;
        let after = self.term.shown();
        let card_of = |i: &u32| self.term.card_of.get(i).copied().unwrap_or(0);
        let born = |i: &u32| self.term.born.get(i).copied().unwrap_or_default();
        for (gone, spots) in before.iter().filter(|(i, _)| !after.contains_key(i)) {
            let card = card_of(gone);
            let mine: Vec<(&u32, &BTreeSet<(u16, u16)>)> =
                after.iter().filter(|(i, _)| card_of(i) == card).collect();
            let here: Vec<Duration> = mine
                .iter()
                .filter(|(_, at)| !at.is_disjoint(spots))
                .map(|(i, _)| born(i))
                .collect();
            // A copy at its place a tick old or more still covers it.
            if here.iter().any(|b| now.saturating_sub(*b) >= TICK) {
                continue;
            }
            // Its replacement placed in the same update, there or where
            // the card moved: ADR-115's swap, whether Warp shows it at once
            // is the Mac's to see.
            let swapped = mine.iter().any(|(i, _)| born(i) == now);
            let sent = |i: &u32| self.term.sent.get(i).copied().unwrap_or_default();
            let cold = mine
                .iter()
                .any(|(i, _)| born(i) == now && now.saturating_sub(sent(i)) < TICK);
            if here.is_empty() || here.contains(&now) {
                // With nothing of its card left at its place and none
                // placed now, the card left that place: nothing waits.
                self.swaps += usize::from(swapped);
                self.cold += usize::from(swapped && cold);
                continue;
            }
            let age = here.iter().map(|b| now.saturating_sub(*b)).min();
            let age = age.unwrap_or_default();
            self.early
                .push((now, age, format!("card {card}: image {gone} taken away")));
        }
        self.states
            .push((now, self.term.cards(), self.want.clone()));
        self.twice.push((self.term.twice(), self.term.since()));
        self.sights.push((self.term.visible(), self.puts.clone()));
        self.pics.push(self.term.pics());
    }

    /// After a frame written from state `mark` on: where it shows each
    /// card, from the end of its last update.
    fn shown(&mut self, mark: usize) {
        let mut want: BTreeMap<CardId, Vec<Spot>> = BTreeMap::new();
        let mut layout: BTreeMap<CardId, Layout> = BTreeMap::new();
        let mut puts = Vec::new();
        for b in self.pipe.shown().iter().flat_map(|f| f.bands.iter()) {
            if b.rows > 0 && b.cols > 0 {
                puts.push((b.card, b.row, b.col, b.rows, b.cols, b.first));
                want.entry(b.card)
                    .or_default()
                    .push((b.row, b.col, b.rows, b.cols));
                let card = layout.entry(b.card).or_default();
                card.spots.insert((b.row, b.col));
                for y in b.row..b.row + b.rows {
                    let row = b.first + (y - b.row);
                    card.rows.entry(row).or_default().insert(y);
                }
            }
        }
        self.layouts.push((self.now, layout));
        self.want = want;
        self.puts = puts;
        let wrote = self.states.len() > mark;
        if let Some(last) = self.states.last_mut().filter(|_| wrote) {
            last.2 = self.want.clone();
            if let Some(sight) = self.sights.last_mut() {
                sight.1.clone_from(&self.puts);
            }
        } else {
            let state = (self.now, self.term.cards(), self.want.clone());
            self.states.push(state);
            self.twice.push((self.term.twice(), self.term.since()));
            self.sights.push((self.term.visible(), self.puts.clone()));
            self.pics.push(self.term.pics());
        }
    }

    /// Whether one frame written from [`LAG`] before card `card`'s oldest
    /// picture on screen in state `k` was placed, up to that state, shows
    /// the card as `fits` says: the terminal shows it as the agent's screen
    /// had it, a little late at most.
    fn one_frame(&self, k: usize, card: CardId, fits: impl Fn(&Layout) -> bool) -> bool {
        let at = self.states[k].0;
        let Some(since) = self.twice[k].1.get(&card) else {
            return true;
        };
        let from = since.saturating_sub(LAG);
        self.layouts
            .iter()
            .filter(|(end, _)| (from..=at).contains(end))
            .any(|(_, cards)| cards.get(&card).is_some_and(&fits))
    }

    /// The longest a card stood at more than one place at once, by row and
    /// column, where no one frame showed it at all of them: two frames'
    /// copies of it, not a frame's a little late; and when.
    fn two_places(&self, until: Duration) -> (Duration, Duration, String) {
        let spots = |s: &[Spot]| s.iter().map(|s| (s.0, s.1)).collect::<BTreeSet<_>>();
        self.longest(until, |k, cards, card| {
            cards.get(&card).is_some_and(|c| {
                let have = spots(c);
                have.len() > 1 && !self.one_frame(k, card, |l| have.is_subset(&l.spots))
            })
        })
    }

    /// The longest one row of a card was in sight at two screen rows where
    /// no one frame showed it at both, and when: an agent may show a row of
    /// its card twice itself.
    fn doubled(&self, until: Duration) -> (Duration, Duration, String) {
        let mut worst = (Duration::ZERO, Duration::ZERO, String::new());
        let mut since: BTreeMap<CardId, Duration> = BTreeMap::new();
        for (k, (at, cards, want)) in self.states.iter().enumerate() {
            let next = self.states.get(k + 1).map_or(until, |s| s.0);
            let twice: BTreeSet<CardId> = self.twice[k]
                .0
                .iter()
                .filter(|(card, rows)| {
                    !self.one_frame(k, **card, |l| {
                        rows.iter()
                            .all(|(r, ys)| l.rows.get(r).is_some_and(|at| at.is_superset(ys)))
                    })
                })
                .map(|(card, _)| *card)
                .collect();
            since.retain(|card, _| twice.contains(card));
            for card in &twice {
                let from = *since.entry(*card).or_insert(*at);
                if next.saturating_sub(from) > worst.0 {
                    let (have, shown) = (cards.get(card), want.get(card));
                    worst = (
                        next.saturating_sub(from),
                        from,
                        format!("card {card}: {have:?}, shown {shown:?}"),
                    );
                }
            }
        }
        worst
    }

    /// The longest a card the last frame shows had no picture up, and when.
    fn blank(&self, until: Duration) -> (Duration, Duration, String) {
        self.longest(until, |k, cards, card| {
            let want = &self.states[k].2;
            want.get(&card).is_some_and(|w| !w.is_empty())
                && cards.get(&card).is_none_or(Vec::is_empty)
        })
    }

    /// Each card's rows in sight in state `k` at a screen row or column
    /// where the last frame written does not show that card row: the card
    /// standing over text that is no longer its own.
    fn astray(&self, k: usize) -> BTreeMap<CardId, Vec<Seg>> {
        let (segs, puts) = &self.sights[k];
        let mut out: BTreeMap<CardId, Vec<Seg>> = BTreeMap::new();
        for seg in segs {
            let (card, row, y, x0, x1) = *seg;
            let fits = puts.iter().any(|(c, r, col, rows, cols, first)| {
                *c == card
                    && (*r..r + rows).contains(&y)
                    && first + (y - r) == row
                    && *col <= x0
                    && x1 <= col + cols
            });
            if !fits {
                out.entry(card).or_default().push(*seg);
            }
        }
        out
    }

    /// The longest a card stood, even in part, over screen rows where the
    /// last frame written shows other text, and when: how many writes in a
    /// row, and what was in sight against what the frame shows.
    fn stale(&self, until: Duration) -> (Duration, Duration, String) {
        let mut worst = (Duration::ZERO, Duration::ZERO, String::new());
        let mut since: BTreeMap<CardId, (Duration, usize)> = BTreeMap::new();
        for k in 0..self.states.len() {
            let at = self.states[k].0;
            let next = self.states.get(k + 1).map_or(until, |s| s.0);
            let astray = self.astray(k);
            since.retain(|card, _| astray.contains_key(card));
            for (card, segs) in &astray {
                let (from, writes) = since.entry(*card).or_insert((at, 0));
                *writes += 1;
                let long = next.saturating_sub(*from);
                if long > worst.0 {
                    let rows: BTreeSet<(u16, u16)> = segs.iter().map(|s| (s.2, s.1)).collect();
                    let puts: Vec<&Put> =
                        self.sights[k].1.iter().filter(|p| p.0 == *card).collect();
                    worst = (
                        long,
                        *from,
                        format!(
                            "card {card}, {writes} write(s): (screen row, card row) astray {rows:?}; the frame shows it at (card, row, col, rows, cols, first) {puts:?}"
                        ),
                    );
                }
            }
        }
        worst
    }

    /// When picture `image` shows on a terminal that shows one only once it
    /// has decoded it, `decode` after its bytes came, and never before it
    /// is placed.
    fn decoded(&self, image: u32, decode: Duration) -> Duration {
        let born = self.term.born.get(&image).copied().unwrap_or_default();
        let sent = self.term.sent.get(&image).copied().unwrap_or_default();
        born.max(sent + decode)
    }

    /// How long from `t`, when a frame moved card `card`'s rows to `want`,
    /// before every one of them is in sight at its screen row from a
    /// picture shown by then, pictures shown as [`Lab::decoded`] says; at
    /// most until `next`, when the card's rows change again.
    fn blank_from(
        &self,
        (t, next): (Duration, Duration),
        card: CardId,
        want: &Rows,
        decode: Duration,
    ) -> Duration {
        let card_of = |i: &u32| self.term.card_of.get(i).copied().unwrap_or(0);
        let from = self.states.partition_point(|s| s.0 < t);
        for k in from..self.states.len() {
            let start = self.states[k].0.max(t);
            if start >= next {
                break;
            }
            let end = self.states.get(k + 1).map_or(next, |s| s.0).min(next);
            let rows = want
                .iter()
                .flat_map(|(row, ys)| ys.iter().map(|y| (*row, *y)));
            let ready = rows
                .map(|(row, y)| {
                    self.pics[k]
                        .iter()
                        .filter(|(i, (r, _, n, _), first)| {
                            card_of(i) == card
                                && (*r..r + n).contains(&y)
                                && *first + (y - r) == row
                        })
                        .map(|(i, _, _)| self.decoded(*i, decode))
                        .min()
                })
                .try_fold(Duration::ZERO, |all, one| one.map(|one| all.max(one)));
            if let Some(at) = ready.map(|r| r.max(start)).filter(|at| *at < end) {
                return at.saturating_sub(t);
            }
        }
        next.saturating_sub(t)
    }

    /// Each wheel step, a frame that moves a card's rows: how long each
    /// card it moves has rows not in sight, its pictures shown as
    /// [`Lab::decoded`] says, and the bytes of the frame's picture
    /// commands.
    fn steps(&self, decode: Duration, until: Duration) -> (Vec<Duration>, Vec<usize>) {
        let (mut blank, mut bytes) = (Vec::new(), Vec::new());
        for i in 1..self.layouts.len() {
            let (t, now) = &self.layouts[i];
            let was = &self.layouts[i - 1].1;
            let moved: Vec<CardId> = now
                .iter()
                .filter(|(c, l)| was.get(c).is_some_and(|w| w.rows != l.rows))
                .map(|(c, _)| *c)
                .collect();
            if moved.is_empty() {
                continue;
            }
            bytes.push(self.frame_pics[i]);
            for card in moved {
                let want = &now[&card].rows;
                let next = self.layouts[i + 1..]
                    .iter()
                    .find(|(_, l)| l.get(&card).map(|c| &c.rows) != Some(want))
                    .map_or(until, |l| l.0);
                blank.push(self.blank_from((*t, next), card, want, decode));
            }
        }
        (blank, bytes)
    }

    /// The longest any frame that moved a card's rows left one of those
    /// rows with no picture of it in sight, at a terminal that shows a
    /// picture as soon as it is placed, and when that frame came: the
    /// card blinking as it scrolls or as text streams under it.
    fn rows_blank(&self, until: Duration) -> (Duration, String) {
        let mut worst = (Duration::ZERO, String::new());
        for i in 1..self.layouts.len() {
            let (t, now) = &self.layouts[i];
            let was = &self.layouts[i - 1].1;
            for (card, layout) in now {
                if was.get(card).is_none_or(|w| w.rows == layout.rows) {
                    continue;
                }
                let next = self.layouts[i + 1..]
                    .iter()
                    .find(|(_, l)| l.get(card).map(|c| &c.rows) != Some(&layout.rows))
                    .map_or(until, |l| l.0);
                let long = self.blank_from((*t, next), *card, &layout.rows, Duration::ZERO);
                if long > worst.0 {
                    worst = (long, format!("card {card}, the frame at {t:?}"));
                }
            }
        }
        worst
    }

    /// The longest `wrong` held for one card without a break, from the
    /// state it started at to the next state where it does not, and when.
    fn longest(
        &self,
        until: Duration,
        wrong: impl Fn(usize, &BTreeMap<CardId, Vec<Spot>>, CardId) -> bool,
    ) -> (Duration, Duration, String) {
        let mut worst = (Duration::ZERO, Duration::ZERO, String::new());
        let mut since: BTreeMap<CardId, Duration> = BTreeMap::new();
        for (k, (at, cards, want)) in self.states.iter().enumerate() {
            let next = self.states.get(k + 1).map_or(until, |s| s.0);
            let all: BTreeSet<CardId> = cards.keys().chain(want.keys()).copied().collect();
            for card in all {
                if wrong(k, cards, card) {
                    let from = *since.entry(card).or_insert(*at);
                    let long = next.saturating_sub(from);
                    if long > worst.0 {
                        let (have, shown) = (cards.get(&card), want.get(&card));
                        worst = (
                            long,
                            from,
                            format!("card {card}: {have:?}, shown {shown:?}"),
                        );
                    }
                } else {
                    since.remove(&card);
                }
            }
        }
        worst
    }
}

/// The recording through the pipe on the cut-picture route, then the
/// wheel: `(ms after the recording's end, lines up)`.
fn replay(
    path: &str,
    size: Option<(u16, u16)>,
    wheel: &[(u64, i32)],
    rate: u64,
    maker: Option<Duration>,
    rex: bool,
) -> Lab {
    let bytes = log_text(path);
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
    facts.source_rect = rex;
    // The screen the recording starts with, else the wheel's.
    let first = recs.iter().find_map(|(_, r)| match r {
        Rec::Resize { rows, cols } => Some((*rows, *cols)),
        _ => None,
    });
    let size = size.or(first).unwrap_or((56, 120));
    let made = sink::make(Sink::Precut, 10, &facts);
    let steps = made.steps();
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.entrance(Some((10, 50)), steps);
    pipe.owing(maker.is_some());
    let end = recs.last().expect("records").0 + Duration::from_secs(2);
    let mut lab = Lab {
        pipe,
        cards: Cards::default(),
        term: Term {
            replaces: rex,
            ..Term::default()
        },
        now: Duration::ZERO,
        states: Vec::new(),
        want: BTreeMap::new(),
        wheel_bytes: 0,
        wheel_from: end,
        rate,
        images: Vec::new(),
        loose: Vec::new(),
        early: Vec::new(),
        swaps: 0,
        cold: 0,
        twice: Vec::new(),
        layouts: Vec::new(),
        sights: Vec::new(),
        puts: Vec::new(),
        pics: Vec::new(),
        frame_pics: Vec::new(),
        make: maker,
        making: None,
    };
    for (at, rec) in &recs {
        lab.run(*at);
        // A slow terminal keeps the loop writing past the agent's next read.
        lab.now = lab.now.max(*at);
        let at = lab.now;
        match *rec {
            Rec::Resize { rows, cols } => {
                let _ = lab.pipe.resize(rows, cols, at);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, at);
                let _ = lab.pipe.mouse();
            }
            _ => {}
        }
    }
    lab.run(end);
    for &(ms, lines) in wheel {
        let at = end + Duration::from_millis(ms);
        lab.run(at);
        lab.now = lab.now.max(at);
        if lines == ARRIVES {
            let id = kitty::image_id(0x00c0_ffee);
            lab.cards.known.insert(id, (72, 20));
            lab.cards.fresh.push(id);
            continue;
        }
        assert!(lab.pipe.owns_mouse(), "the wheel goes to the agent");
        lab.pipe.scroll(lines);
    }
    let last = end + Duration::from_millis(wheel.last().map_or(0, |w| w.0) + 2_000);
    lab.run(last);
    lab
}

/// ADR-115's steps: up a notch at a time to the charts above, then down.
fn notches() -> Vec<(u64, i32)> {
    let up = (0..6).map(|n| (n * 120, 3));
    let down = (0..6).map(|n| (1_500 + n * 120, -3));
    up.chain(down).collect()
}

/// A wheel step of no lines: a new chart's pictures come, to go ahead of
/// its block.
const ARRIVES: i32 = 0;

/// [`notches`], with a new chart's pictures coming as the wheel turns.
fn notches_as_a_chart_comes() -> Vec<(u64, i32)> {
    let mut out = notches();
    out.insert(1, (60, ARRIVES));
    out
}

/// A trackpad's wheel: a line at a time, 16 ms apart, up and then down.
fn smooth() -> Vec<(u64, i32)> {
    let up = (0..24).map(|n| (n * 16, 1));
    let down = (0..24).map(|n| (1_000 + n * 16, -1));
    up.chain(down).collect()
}

/// How fast the terminal takes bytes in: at once, a busy Warp, a Warp on
/// a loaded machine.
const RATES: [u64; 3] = [1_000_000_000, 4_000_000, 1_000_000];

/// What a judge reads of one replay.
type Worst = (Duration, Duration, String);

/// One replay, read: a wheel's scene or a recording.
struct Seen {
    name: String,
    /// A wheel's scene over the wheel's recording.
    wheel: bool,
    two_places: Worst,
    /// One row of a card in sight twice.
    doubled: Worst,
    blank: Worst,
    /// A card over text that is no longer its own.
    stale: Worst,
    lingers: Worst,
    /// The longest a frame that moved a card's rows left one of them out
    /// of sight, pictures shown as soon as they are placed, and which.
    rows_blank: (Duration, String),
    early: Vec<(Duration, Duration, String)>,
    loose: Vec<Duration>,
    swaps: usize,
    cold: usize,
    /// At the end: each card's placements, and where the last frame shows
    /// it.
    ends: (BTreeMap<CardId, Vec<Spot>>, BTreeMap<CardId, Vec<Spot>>),
    cost: Cost,
}

impl Seen {
    fn of(name: String, wheel: bool, lab: &Lab) -> Self {
        let until = lab.now + Duration::from_secs(1);
        let shown = lab.pipe.shown().expect("a frame");
        let mut want: BTreeMap<CardId, Vec<Spot>> = BTreeMap::new();
        for b in &shown.bands {
            want.entry(b.card)
                .or_default()
                .push((b.row, b.col, b.rows, b.cols));
        }
        let mut have = lab.term.cards();
        for spots in have.values_mut() {
            spots.sort_unstable();
        }
        have.retain(|_, s| !s.is_empty());
        Self {
            name,
            wheel,
            two_places: lab.two_places(until),
            doubled: lab.doubled(until),
            blank: lab.blank(until),
            stale: lab.stale(until),
            lingers: lab.lingers(until),
            rows_blank: lab.rows_blank(until),
            early: lab.early.clone(),
            loose: lab.loose.clone(),
            swaps: lab.swaps,
            cold: lab.cold,
            ends: (have, want),
            cost: Cost::of(lab, until),
        }
    }
}

/// A replay to make: name, recording, screen, wheel, rate.
type Job = (String, String, Option<(u16, u16)>, Vec<(u64, i32)>, u64);

/// The scenes: the recording, then each wheel, at each rate.
fn scenes() -> Vec<Job> {
    let mut out = Vec::new();
    for rate in RATES {
        for (name, wheel) in [
            ("notches", notches()),
            ("smooth", smooth()),
            ("notches as a chart comes", notches_as_a_chart_comes()),
        ] {
            let path = format!("{}/kitty/claude-wheel-051.txt", fixtures());
            let name = format!("{name} at {rate} bytes/s");
            out.push((name, path, Some((56, 120)), wheel, rate));
        }
    }
    out
}

/// Every recording under `fixtures/compose`, each at each rate, as it was
/// recorded: its resizes, its cards, no wheel.
fn recordings() -> Vec<Job> {
    let mut paths = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(fixtures())];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("the fixtures").flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                paths.push(path);
            }
        }
    }
    paths.sort();
    assert!(paths.len() >= 15, "the recordings: {paths:?}");
    let mut out = Vec::new();
    for rate in RATES {
        for path in &paths {
            let name = path.strip_prefix(fixtures()).unwrap_or(path).display();
            let name = format!("{name} at {rate} bytes/s");
            out.push((
                name,
                path.to_string_lossy().to_string(),
                None,
                Vec::new(),
                rate,
            ));
        }
    }
    out
}

/// How long the maker thread takes for one picture in the replays that
/// have one: about what one real chart's make costs (ADR-199).
const MAKE: Duration = Duration::from_millis(27);

/// Each of `jobs` replayed and read, a few at a time, with a maker taking
/// `make` for a picture where there is one; the first `wheel` are the
/// wheel's scenes.
fn read_all(jobs: Vec<Job>, wheel: usize, make: Option<Duration>, rex: bool) -> Vec<Seen> {
    let jobs: Vec<(usize, Job)> = jobs.into_iter().enumerate().collect();
    let ways = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let mut out: Vec<(usize, Seen)> = std::thread::scope(|scope| {
        let mine = jobs.chunks(jobs.len().div_ceil(ways));
        let handles: Vec<_> = mine
            .map(|part| {
                scope.spawn(move || {
                    let read = part.iter().map(|(n, (name, path, size, turns, rate))| {
                        let lab = replay(path, *size, turns, *rate, make, rex);
                        (*n, Seen::of(name.clone(), *n < wheel, &lab))
                    });
                    read.collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a replay"))
            .collect()
    });
    out.sort_by_key(|(n, _)| *n);
    out.into_iter().map(|(_, s)| s).collect()
}

/// The wheel's scenes and every recording, each replayed once for every
/// judge, a few at a time, every picture made in its frame.
fn seen() -> &'static [Seen] {
    static SEEN: std::sync::OnceLock<Vec<Seen>> = std::sync::OnceLock::new();
    SEEN.get_or_init(|| {
        let wheel = scenes().len();
        read_all(
            scenes().into_iter().chain(recordings()).collect(),
            wheel,
            None,
            false,
        )
    })
}

/// The same at an instant terminal, with a maker thread as the session
/// runs one (`Pipe::owing`): a band whose picture is not made yet is owed
/// to it (ADR-199, ADR-237).
fn seen_made() -> &'static [Seen] {
    static SEEN: std::sync::OnceLock<Vec<Seen>> = std::sync::OnceLock::new();
    SEEN.get_or_init(|| {
        let fast = |j: &Job| j.4 == RATES[0];
        let wheel: Vec<Job> = scenes().into_iter().filter(fast).collect();
        let n = wheel.len();
        let jobs = wheel
            .into_iter()
            .chain(recordings().into_iter().filter(fast));
        read_all(jobs.collect(), n, Some(MAKE), false)
    })
}

/// The same on Rex, where a terminal cuts a placed picture to its source
/// rectangle: a band is its card's whole picture placed with one, nothing is
/// made and nothing is owed (ADR-245).
fn seen_rex() -> &'static [Seen] {
    static SEEN: std::sync::OnceLock<Vec<Seen>> = std::sync::OnceLock::new();
    SEEN.get_or_init(|| {
        let fast = |j: &Job| j.4 == RATES[0];
        let wheel: Vec<Job> = scenes().into_iter().filter(fast).collect();
        let n = wheel.len();
        let jobs = wheel
            .into_iter()
            .chain(recordings().into_iter().filter(fast));
        read_all(jobs.collect(), n, Some(MAKE), true)
    })
}

/// With a maker, as the session runs, a chart still never stands over text
/// that moved, is never at two places or in two pieces, and nothing is
/// taken away outside a synchronized update: a band owed is blank until its
/// picture is made, under the wheel and in every recording.
#[test]
fn with_a_maker_a_card_never_stands_over_text_that_moved() {
    for s in seen_made() {
        for (judge, (long, at, what)) in [
            ("over moved text", &s.stale),
            ("at two places", &s.two_places),
            ("a row twice", &s.doubled),
        ] {
            assert_eq!(
                *long,
                Duration::ZERO,
                "{}: {judge} at {at:?}, {what}",
                s.name
            );
        }
        assert_eq!(s.loose, Vec::<Duration>::new(), "{}", s.name);
    }
}

/// With a maker, as the session runs, a chart never blinks: no frame that
/// moves a card's rows, a wheel step at the view's edge or a line streamed
/// under it, leaves one of the rows it shows without its picture, nor a
/// card the frame shows with no picture at all, at a terminal that shows a
/// picture once placed. Rex, `WezTerm` and VS Code cut a placed picture to
/// a source rectangle, so the card's picture goes up cut to its rows in the
/// frame that moves them, nothing made (ADR-245).
#[test]
fn with_a_maker_a_card_the_frame_shows_never_blinks() {
    for s in seen_rex() {
        let (long, what) = &s.rows_blank;
        assert_eq!(
            *long,
            Duration::ZERO,
            "{}: rows out of sight, {what}",
            s.name
        );
        let (long, at, what) = &s.blank;
        assert_eq!(
            *long,
            Duration::ZERO,
            "{}: no picture at {at:?}, {what}",
            s.name
        );
    }
}

/// On Rex, which cuts a placed picture to its source rectangle, a chart with
/// a maker still never stands over text that moved, is never at two places or
/// in two pieces, and nothing is taken away outside a synchronized update
/// (ADR-245).
#[test]
fn on_rex_with_a_maker_a_card_never_stands_over_text_that_moved() {
    for s in seen_rex() {
        for (judge, (long, at, what)) in [
            ("over moved text", &s.stale),
            ("at two places", &s.two_places),
            ("a row twice", &s.doubled),
        ] {
            assert_eq!(
                *long,
                Duration::ZERO,
                "{}: {judge} at {at:?}, {what}",
                s.name
            );
        }
        assert_eq!(s.loose, Vec::<Duration>::new(), "{}", s.name);
    }
}

/// A chart is never shown in two places: no write leaves one card's
/// pictures at more places, by row and column, than the frame shows it at,
/// even for a moment; under the wheel, and in every recording, its resizes
/// too.
#[test]
fn a_card_is_never_at_two_places_at_once() {
    for s in seen() {
        let (long, at, what) = &s.two_places;
        assert_eq!(*long, Duration::ZERO, "{}: at {at:?}, {what}", s.name);
    }
}

/// A chart is never shown in two pieces: no write leaves one of a card's
/// rows in sight at two screen rows at once, the picture stacked highest at
/// each cell counted, under the wheel or in any recording. A copy replaced
/// at its place by a shorter one, as a card leaves past the top edge, would
/// show its lower rows below the new one, over the text that moved up.
#[test]
fn a_card_never_shows_one_of_its_rows_twice() {
    for s in seen() {
        let (long, at, what) = &s.doubled;
        assert_eq!(*long, Duration::ZERO, "{}: at {at:?}, {what}", s.name);
    }
}

/// A chart is never gone for a moment: no write leaves a card the frame
/// shows with no picture of it up, under the wheel or in any recording, a
/// resize too.
#[test]
fn a_card_the_frame_shows_is_never_without_its_picture() {
    for s in seen() {
        let (long, at, what) = &s.blank;
        assert_eq!(*long, Duration::ZERO, "{}: at {at:?}, {what}", s.name);
    }
}

/// A chart never stands over text that moved: every write leaves each
/// card's rows in sight only where the last frame written shows them, so a
/// redraw that moves the agent's text moves or takes away the card's
/// picture in the same update, under the wheel and in every recording,
/// `OpenCode`'s own scrolling too.
#[test]
fn a_card_never_stands_over_text_that_moved() {
    for s in seen() {
        let (long, at, what) = &s.stale;
        assert_eq!(*long, Duration::ZERO, "{}: at {at:?}, {what}", s.name);
    }
}

/// A picture is taken away only while a copy of its card at its place
/// placed a tick ago or more is left, or in the update that places what
/// replaces it, or once its card left that place: never while every copy
/// of it there came in an earlier update less than a tick ago, which Warp
/// may not have decoded yet (ADR-044's blink).
#[test]
fn a_picture_is_taken_away_only_once_what_replaces_it_was_up_a_tick() {
    for s in seen() {
        assert_eq!(s.early, Vec::new(), "{}", s.name);
    }
}

/// A picture replaced at its place goes within 100 ms of the one that
/// replaces it, however slowly the terminal takes the bytes in: nothing is
/// sent between the two but the frame that takes it away.
#[test]
fn a_replaced_picture_goes_within_100_ms_however_slow_the_terminal() {
    for s in seen().iter().filter(|s| s.wheel) {
        let (long, at, what) = &s.lingers;
        assert!(
            *long <= Duration::from_millis(100),
            "{}: {long:?} from {at:?}, {what}",
            s.name
        );
    }
}

/// A picture taken away goes in a synchronized update, which ends at once:
/// a terminal that holds what it reads until an update ends, and the Mac's
/// frames tool, which looks at each end, see it gone when it is read, and
/// a tick that changes nothing else still writes one.
#[test]
fn a_picture_taken_away_goes_in_a_synchronized_update() {
    for s in seen() {
        assert_eq!(s.loose, Vec::<Duration>::new(), "{}", s.name);
    }
}

/// Once the wheel stops, each card stands where our frame shows it, and
/// nowhere else.
#[test]
fn a_card_ends_on_its_rows_after_the_wheel() {
    for s in seen().iter().filter(|s| s.wheel) {
        let (have, want) = &s.ends;
        assert_eq!(have, want, "{}", s.name);
    }
}

/// What each replay measures, for a person reading a change: run with
/// `--ignored --nocapture`.
#[test]
#[ignore = "a report, not a check"]
fn zz_report() {
    let made = seen_made().iter().map(|s| (s, " with a maker"));
    let rex = seen_rex().iter().map(|s| (s, " with a maker on Rex"));
    for (s, how) in seen().iter().map(|s| (s, "")).chain(made).chain(rex) {
        println!(
            "{}{how} | two {:?} | twice {:?} | blank {:?} | stale {:?} | linger {:?} | early {} (least {:?}) | loose {} | swaps {} (cold {}) | steps {} | step blank at 33 ms {:?}/{:?} | at 100 ms {:?}/{:?} | step picture bytes {}/{} (median/p95)",
            s.name,
            s.two_places.0,
            s.doubled.0,
            s.blank.0,
            s.stale.0,
            s.lingers.0,
            s.early.len(),
            s.early.iter().map(|e| e.1).min(),
            s.loose.len(),
            s.swaps,
            s.cold,
            s.cost.steps,
            s.cost.blank_33.0,
            s.cost.blank_33.1,
            s.cost.blank_100.0,
            s.cost.blank_100.1,
            s.cost.bytes.0,
            s.cost.bytes.1
        );
    }
}

/// Each card row run in sight, as `screen rows -> card rows`.
fn runs(segs: &[(u16, u16)]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut it = segs.iter().copied();
    let Some(mut start) = it.next() else {
        return "none".into();
    };
    let mut last = start;
    for s in it.chain([(u16::MAX, u16::MAX)]) {
        if s.0 == last.0 + 1 && s.1 == last.1 + 1 {
            last = s;
            continue;
        }
        out.push(format!(
            "screen {}-{} = card {}-{}",
            start.0, last.0, start.1, last.1
        ));
        start = s;
        last = s;
    }
    out.join(", ")
}

/// The writes of every `OpenCode` recording at once a second's rate in
/// which a card stands over text that moved, frame by frame: what is in
/// sight against where the frame shows the card. For a person reading the
/// fault: `TILES_STALE_LOGS=foot/opencode-wheel.txt,...` picks recordings.
#[test]
#[ignore = "a report, not a check"]
fn zz_stale_frames() {
    let pick = std::env::var("TILES_STALE_LOGS").unwrap_or_else(|_| {
        "foot/opencode-wheel.txt,foot/opencode-wheel-2.txt,foot/opencode-moved.txt,kitty/opencode-wheel.txt,konsole/opencode-wheel.txt".into()
    });
    for name in pick.split(',') {
        let path = format!("{}/{name}", fixtures());
        let lab = replay(&path, None, &[], RATES[0], None, false);
        let mut episodes = 0;
        let mut writes = 0;
        let mut was = false;
        println!("== {name}: {} writes", lab.states.len());
        for k in 0..lab.states.len() {
            let astray = lab.astray(k);
            if astray.is_empty() {
                was = false;
                continue;
            }
            writes += 1;
            if !was {
                episodes += 1;
            }
            was = true;
            let at = lab.states[k].0;
            for (card, segs) in &astray {
                let mut all: Vec<(u16, u16)> = lab.sights[k]
                    .0
                    .iter()
                    .filter(|s| s.0 == *card)
                    .map(|s| (s.2, s.1))
                    .collect();
                all.sort_unstable();
                all.dedup();
                let mut off: Vec<(u16, u16)> = segs.iter().map(|s| (s.2, s.1)).collect();
                off.sort_unstable();
                off.dedup();
                let mut puts: Vec<(u16, u16)> = Vec::new();
                for (c, r, _, rows, _, first) in &lab.sights[k].1 {
                    if c == card {
                        puts.extend((0..*rows).map(|n| (r + n, first + n)));
                    }
                }
                puts.sort_unstable();
                println!(
                    "  {:>9.1} ms card {card}: picture in sight {} | frame shows {} | astray {}",
                    at.as_secs_f64() * 1000.0,
                    runs(&all),
                    runs(&puts),
                    runs(&off)
                );
            }
        }
        println!("== {name}: {episodes} episode(s), {writes} write(s) with a card over moved text");
    }
}
