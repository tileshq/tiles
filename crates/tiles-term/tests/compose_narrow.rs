//! A window narrowed with a chart on screen, on the cut-picture route: the
//! card is laid out narrower at once, and its picture drawn for the new
//! width comes a little later. Until then the terminal has only the picture
//! drawn for the old width. The narrowings are replayed from recordings
//! under `fixtures/compose` through the pre-cut sink as Tiles runs it, with
//! its thread that makes pictures, and the card drawn again for the width
//! it is shown at as `tiles run` draws it. The terminal is read as the kitty
//! graphics protocol describes it: a placement sized in cells scales the
//! part of its picture it shows to them, the screen's clear takes every
//! placement away, and a picture shows once the terminal has decoded it.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Made, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// How long the terminal takes to decode a card's picture before it shows
/// it.
const DECODE: Duration = Duration::from_millis(100);

/// How long after a window's last change of size the card drawn for the
/// width it is shown at comes: the owner's frames showed the old picture
/// for 83 ms after a narrowing.
const REDRAWN: Duration = Duration::from_millis(83);

/// How long after a narrowing the card is watched.
const WATCH: Duration = Duration::from_secs(1);

/// How long the maker thread takes for one picture (ADR-199).
const MAKE: Duration = Duration::from_millis(27);

/// A picture's pixels a column and a row.
const PX: (u32, u32) = (10, 20);

fn fixtures() -> String {
    format!("{}/../../fixtures/compose", env!("CARGO_MANIFEST_DIR"))
}

/// A 24-byte PNG header naming a picture `cols` columns wide and `count`
/// card rows tall.
fn png_header(cols: u16, count: u16) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&(u32::from(cols) * PX.0).to_be_bytes());
    png.extend_from_slice(&(u32::from(count) * PX.1).to_be_bytes());
    png
}

/// The recording's cards, each drawn for its own columns until it is drawn
/// again for the columns it is shown at, as `tiles run`'s cards are, its
/// entrance frames of its own columns still: each picture names its card
/// after its header.
#[derive(Default)]
struct Cards {
    /// Each card's own columns and rows.
    known: BTreeMap<CardId, (u16, u16)>,
    /// The columns a card was drawn again for.
    fitted: BTreeMap<CardId, u16>,
    fresh: Vec<CardId>,
}

impl Cards {
    fn drawn(&self, card: CardId) -> Option<(u16, u16)> {
        let (cols, rows) = *self.known.get(&card)?;
        Some((self.fitted.get(&card).copied().unwrap_or(cols), rows))
    }
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let (cols, rows) = if step == u8::MAX {
            self.drawn(card)?
        } else {
            *self.known.get(&card)?
        };
        let count = count.min(rows.checked_sub(first)?);
        let mut png = png_header(cols, count);
        let mut text = format!("{card}:{step}:{first}:{count}:").into_bytes();
        text.resize(usize::from(cols) * usize::from(count) * 60, b'.');
        png.extend(text);
        Some(png)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.drawn(card)
    }
    /// Each is drawn again for the columns it is shown at.
    fn settles_at(&mut self, card: CardId, _: u16) -> bool {
        self.known.contains_key(&card)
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

/// The first bytes of base64 `data`, decoded.
fn base64_head(data: &[u8]) -> Vec<u8> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in data.iter().take(160) {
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

/// A picture the terminal holds: its card, its size in pixels, and when it
/// can show.
#[derive(Clone, Copy, Debug)]
struct Image {
    card: CardId,
    px: (u32, u32),
    ready: Duration,
}

/// A placement: its cell, the cells it is sized to, and the part of its
/// picture it shows, in pixels.
#[derive(Clone, Copy, Debug)]
struct Placement {
    at: (u16, u16),
    cells: (u32, u32),
    source: (u32, u32),
}

impl Placement {
    /// Whether the terminal scales its picture to show it: the part it
    /// shows is not as many pixels as its cells hold at the card's own
    /// scale, less than a cell apart.
    fn scaled(&self) -> bool {
        self.source.0.abs_diff(self.cells.0 * PX.0) >= PX.0
            || self.source.1.abs_diff(self.cells.1 * PX.1) >= PX.1
    }
}

/// A picture's first chunk: its keys, the cursor then, and its data.
type Sending = (BTreeMap<String, String>, (u16, u16), Vec<u8>);

/// How a card stands after a write: each placement of it, with when its
/// picture can show, the placement and the columns its picture was drawn
/// for.
type Stands = Vec<(Duration, Placement, u32)>;

/// A terminal as the kitty graphics protocol describes it, with a decode:
/// each image's picture shows from [`DECODE`] after its bytes came; a
/// placement sized in cells (`c`, `r`) scales the part of its picture it
/// shows (`x`, `y`, `w`, `h`, the whole picture without them) to its cells;
/// `CSI 2J` takes every placement away; a placement of an image and
/// placement id it already has replaces that one; `d=i` takes placements
/// away and keeps the image, `d=I` frees it and, as kitty does, every image
/// left unplaced. A terminal that ignores source rectangles, as Warp does,
/// shows the whole picture in every placement.
#[derive(Default)]
struct Term {
    /// It ignores source rectangles.
    no_rects: bool,
    /// The screen's columns: a placement is cut at its right edge.
    cols: u16,
    at: (u16, u16),
    images: BTreeMap<u32, Image>,
    placed: BTreeMap<(u32, u32), Placement>,
    /// Placements of id 0 made so far.
    anonymous: u32,
    sending: Option<Sending>,
    held: Vec<u8>,
    in_update: bool,
}

impl Term {
    /// Reads `bytes` at `now`: what a synchronized update holds takes
    /// effect at its end.
    fn write(&mut self, bytes: &[u8], now: Duration) {
        let mut i = 0;
        while i < bytes.len() {
            let rest = &bytes[i..];
            if self.in_update {
                let Some(end) = find(rest, b"\x1b[?2026l") else {
                    self.held.extend_from_slice(rest);
                    return;
                };
                self.held.extend_from_slice(&rest[..end]);
                let held = std::mem::take(&mut self.held);
                self.apply(&held, now);
                self.in_update = false;
                i += end + 8;
            } else {
                let Some(start) = find(rest, b"\x1b[?2026h") else {
                    self.apply(rest, now);
                    return;
                };
                self.apply(&rest[..start], now);
                self.in_update = true;
                i += start + 8;
            }
        }
    }

    fn apply(&mut self, bytes: &[u8], now: Duration) {
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i..].starts_with(b"\x1b_G") {
                let end = find(&bytes[i..], b"\x1b\\").map_or(bytes.len(), |e| i + e);
                self.command(&bytes[i + 3..end], now);
                i = end + 2;
            } else if bytes[i..].starts_with(b"\x1b[") {
                let mut j = i + 2;
                while j < bytes.len() && !(0x40..=0x7e).contains(&bytes[j]) {
                    j += 1;
                }
                let args = String::from_utf8_lossy(&bytes[i + 2..j.min(bytes.len())]).to_string();
                match bytes.get(j) {
                    Some(b'H') => {
                        let mut it = args.split(';').map(|n| n.parse::<u16>().unwrap_or(1));
                        let row = it.next().unwrap_or(1).max(1) - 1;
                        let col = it.next().unwrap_or(1).max(1) - 1;
                        self.at = (row, col);
                    }
                    Some(b'J') if args == "2" => self.placed.clear(),
                    _ => {}
                }
                i = j + 1;
            } else {
                i += 1;
            }
        }
    }

    fn command(&mut self, body: &[u8], now: Duration) {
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
        let mut head = data.to_vec();
        if let Some((first, then, start)) = self.sending.take().filter(|_| !keys.contains_key("i"))
        {
            keys = first;
            at = then;
            head = start;
        }
        if more {
            self.sending = Some((keys, at, head));
            return;
        }
        let num = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok());
        let Some(id) = num("i") else { return };
        let action = keys.get("a").map_or("t", String::as_str);
        if matches!(action, "t" | "T") {
            let bytes = base64_head(&head);
            let px = |at: usize| {
                bytes
                    .get(at..at + 4)
                    .and_then(|b| <[u8; 4]>::try_from(b).ok())
                    .map_or(0, u32::from_be_bytes)
            };
            let text = bytes
                .get(24..)
                .map(String::from_utf8_lossy)
                .unwrap_or_default();
            let card = text
                .split(':')
                .next()
                .and_then(|c| c.parse().ok())
                .unwrap_or(0);
            self.placed.retain(|(i, _), _| *i != id);
            self.images.insert(
                id,
                Image {
                    card,
                    px: (px(16), px(20)),
                    ready: now + DECODE,
                },
            );
        }
        if matches!(action, "T" | "p")
            && let Some(image) = self.images.get(&id).copied()
        {
            let placement = match num("p").unwrap_or(0) {
                0 => {
                    self.anonymous += 1;
                    u32::MAX - self.anonymous
                }
                given => given,
            };
            let rect = |k: &str| num(k).filter(|_| !self.no_rects);
            let left = rect("x").unwrap_or(0).min(image.px.0);
            let top = rect("y").unwrap_or(0).min(image.px.1);
            let wide = rect("w").unwrap_or(image.px.0 - left);
            let high = rect("h").unwrap_or(image.px.1 - top);
            let cells = (
                num("c").unwrap_or_else(|| wide.div_ceil(PX.0)),
                num("r").unwrap_or_else(|| high.div_ceil(PX.1)),
            );
            self.placed.insert(
                (id, placement),
                Placement {
                    at,
                    cells,
                    source: (wide, high),
                },
            );
        }
        if action == "d" {
            let p = num("p");
            match keys.get("d").map(String::as_str) {
                Some("i") => self
                    .placed
                    .retain(|(i, q), _| *i != id || p.is_some_and(|p| p != *q)),
                Some("I") => {
                    self.placed.retain(|(i, _), _| *i != id);
                    self.images.remove(&id);
                    let placed: Vec<u32> = self.placed.keys().map(|(i, _)| *i).collect();
                    self.images.retain(|i, _| placed.contains(i));
                }
                _ => {}
            }
        }
    }

    /// Card `card`'s placements as the terminal stands.
    fn stands(&self, card: CardId) -> Stands {
        self.placed
            .iter()
            .filter_map(|((i, _), p)| {
                let image = self.images.get(i)?;
                (image.card == card).then_some((image.ready, *p, image.px.0 / PX.0))
            })
            .collect()
    }

    /// The columns placement `p` shows: its cells, cut at the screen's
    /// right edge.
    fn shows_cols(&self, p: &Placement) -> u32 {
        p.cells.0.min(u32::from(self.cols.saturating_sub(p.at.1)))
    }
}

/// How a card the last frame shows stands after a write: its placements,
/// the columns any of them shows past the band at its cell (the screen's
/// right edge cuts them), and whether the frame lays the card out narrower
/// than its picture was drawn.
type Standing = (CardId, Stands, u32, bool);

/// When a write was read, and how each card the last frame shows stands.
type Seen = (Duration, Vec<Standing>);

/// A recording replayed on the cut-picture route.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    term: Term,
    now: Duration,
    making: Option<(Duration, Made)>,
    /// When the cards shown are drawn again for the columns they are
    /// shown at.
    redraw: Option<Duration>,
    seen: Vec<Seen>,
}

impl Lab {
    /// `recs` replayed where the terminal cuts a placed picture to its
    /// source rectangle (`source_rect`, as Rex, `WezTerm` and VS Code) or not (as
    /// Warp).
    fn new(recs: &[(Duration, Rec<'_>)], source_rect: bool) -> Self {
        let mut facts = recs
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Facts(j) => Facts::from_json(j),
                _ => None,
            })
            .expect("facts");
        facts.source_rect = source_rect;
        facts.places_again = source_rect;
        let size = recs
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Resize { rows, cols } => Some((*rows, *cols)),
                _ => None,
            })
            .unwrap_or((56, 120));
        let made = sink::make(Sink::Precut, 10, &facts);
        let cols = size.1;
        let steps = made.steps();
        let mut pipe = Pipe::new(size, facts, made, None);
        pipe.scene.entrance(Some((10, 50)), steps);
        pipe.owing(true);
        Self {
            pipe,
            cards: Cards::default(),
            term: Term {
                no_rects: !source_rect,
                cols,
                ..Term::default()
            },
            now: Duration::ZERO,
            making: None,
            redraw: None,
            seen: Vec::new(),
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.term.write(bytes, self.now);
        let mut state: Vec<Standing> = Vec::new();
        let bands = self
            .pipe
            .shown()
            .map(|f| f.bands.clone())
            .unwrap_or_default();
        let bands: Vec<_> = bands
            .into_iter()
            .filter(|b| b.rows > 0 && b.cols > 0)
            .collect();
        for b in &bands {
            if state.iter().any(|(c, ..)| *c == b.card) {
                continue;
            }
            let stands = self.term.stands(b.card);
            let past = stands
                .iter()
                .filter_map(|(_, p, _)| {
                    let under = bands
                        .iter()
                        .find(|o| o.card == b.card && (o.row, o.col) == p.at)?;
                    Some(
                        self.term
                            .shows_cols(p)
                            .saturating_sub(u32::from(under.cols)),
                    )
                })
                .max()
                .unwrap_or(0);
            let narrower = self
                .cards
                .drawn(b.card)
                .is_some_and(|(cols, _)| cols > b.card_cols);
            state.push((b.card, stands, past, narrower));
        }
        self.seen.push((self.now, state));
    }

    /// Each card shown drawn again for the columns it is shown at, as
    /// `tiles run` draws it once the window has stood still.
    fn redrawn(&mut self) {
        for (card, cols, _) in self.pipe.wanted() {
            if self.cards.drawn(card).map(|d| d.0) != Some(cols) {
                self.cards.fitted.insert(card, cols);
                self.cards.fresh.push(card);
                self.pipe.again();
            }
        }
    }

    /// Every frame due before `until`, the maker's pictures, the cards
    /// drawn again and the pictures sent between frames, as the session's
    /// loop has them.
    fn run(&mut self, until: Duration) {
        loop {
            while let Some(piece) = self.pipe.upload() {
                self.write(&piece);
            }
            if self.making.is_none()
                && self.pipe.making().is_some()
                && let Some(job) = self.pipe.ahead(&mut self.cards)
            {
                self.making = Some((self.now + MAKE, job.run().took(MAKE)));
            }
            let due = self.pipe.due().filter(|d| *d < until);
            let ready = self.making.as_ref().map(|m| m.0).filter(|r| *r < until);
            let redraw = self.redraw.filter(|r| *r < until);
            let next = [due, ready, redraw].into_iter().flatten().min();
            let Some(next) = next else {
                break;
            };
            self.now = self.now.max(next);
            if redraw == Some(next) {
                self.redraw = None;
                self.redrawn();
                continue;
            }
            if ready == Some(next) {
                if let Some((_, made)) = self.making.take() {
                    self.pipe.made(made);
                }
                continue;
            }
            let bytes = self.pipe.frame(&mut self.cards, self.now);
            self.write(&bytes);
            self.pipe.landed(self.now);
            if self.pipe.due() == Some(next) {
                break;
            }
        }
    }
}

/// What a narrowing showed of a card that was in sight before it.
#[derive(Debug, Default)]
struct Narrowed {
    /// How long a picture of it showed scaled, and the first such
    /// placement: when, its cells, the part of its picture it showed and
    /// the columns that picture was drawn for.
    scaled: Duration,
    first: Option<(Duration, Placement, u32)>,
    /// Its longest blank: how long, and from when.
    blank: (Duration, Duration),
    /// The most columns a placement of it showed past its band.
    past: u32,
    /// A frame laid it out narrower than its picture was drawn.
    narrower: bool,
}

/// What cards that showed before `from` showed from `from` to `to`.
fn narrowed(seen: &[Seen], from: Duration, to: Duration) -> Option<Narrowed> {
    let before: Vec<CardId> = seen
        .iter()
        .take_while(|(t, _)| *t < from)
        .last()
        .map(|(_, cards)| {
            cards
                .iter()
                .filter(|(_, s, ..)| s.iter().any(|(ready, ..)| *ready < from))
                .map(|(c, ..)| *c)
                .collect()
        })
        .unwrap_or_default();
    if before.is_empty() {
        return None;
    }
    let mut out = Narrowed::default();
    let mut runs: BTreeMap<CardId, (Duration, Duration)> = BTreeMap::new();
    for (k, (t, cards)) in seen.iter().enumerate() {
        if *t < from || *t > to {
            continue;
        }
        let next = seen.get(k + 1).map_or(to, |s| s.0).min(to);
        for (card, stands, past, narrower) in cards {
            if !before.contains(card) {
                continue;
            }
            out.past = out.past.max(*past);
            out.narrower |= *narrower;
            // Scaled: a placement whose picture shows in this span.
            for (ready, p, drawn) in stands.iter().filter(|(_, p, _)| p.scaled()) {
                let since = (*ready).max(*t);
                if since < next {
                    out.scaled += next.saturating_sub(since);
                    out.first
                        .get_or_insert((since.saturating_sub(from), *p, *drawn));
                }
            }
            // Blank: no placement whose picture shows.
            let shows = stands.iter().map(|(ready, ..)| *ready).min();
            let until = shows.map_or(next, |s| s.clamp(*t, next));
            if until <= *t {
                runs.remove(card);
                continue;
            }
            let run = runs.entry(*card).or_insert((*t, *t));
            if run.1 < *t {
                *run = (*t, *t);
            }
            run.1 = until;
            let long = run.1.saturating_sub(run.0);
            if long > out.blank.0 {
                out.blank = (long, run.0.saturating_sub(from));
            }
        }
    }
    Some(out)
}

/// Recording `path` replayed: each narrowing in it with a card shown
/// before it, and what the card showed in the [`WATCH`] after it.
fn narrowings(path: &str, source_rect: bool) -> Vec<(String, Narrowed)> {
    let text = std::fs::read(format!("{}/{path}", fixtures())).expect("the recording");
    let bytes = log::from_text(&text).expect("a text log");
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let mut lab = Lab::new(&recs, source_rect);
    let mut size = None;
    let mut narrower = Vec::new();
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } => {
                lab.term.cols = cols;
                if let Some((r, c)) = size.replace((rows, cols))
                    && cols < c
                {
                    narrower.push((lab.now, format!("{r}x{c} to {rows}x{cols}")));
                }
                let _ = lab.pipe.resize(rows, cols, lab.now);
                lab.redraw = Some(lab.now + REDRAWN);
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, lab.now);
                let _ = lab.pipe.mouse();
            }
            _ => {}
        }
    }
    let end = lab.now + Duration::from_secs(2);
    lab.run(end);
    narrower
        .into_iter()
        .filter_map(|(at, what)| Some((what, narrowed(&lab.seen, at, at + WATCH)?)))
        .collect()
}

/// Every recording, for the report.
const ALL: [&str; 31] = [
    "claude.txt",
    "codex.txt",
    "first-row/claude-full.txt",
    "first-row/claude-inline.txt",
    "first-row/codex.txt",
    "first-row/pi.txt",
    "foot/claude-board-cut.txt",
    "foot/opencode-live-1x.txt",
    "foot/opencode-live.txt",
    "foot/opencode-moved.txt",
    "foot/opencode-wheel-2.txt",
    "foot/opencode-wheel.txt",
    "foot/opencode.txt",
    "ghostty/opencode-late-wide-frame.txt",
    "kitty/claude-wheel-032.txt",
    "kitty/claude-wheel-051.txt",
    "kitty/opencode-drag-scramble.txt",
    "kitty/opencode-resize-ahead-a.txt",
    "kitty/opencode-resize-ahead-b.txt",
    "kitty/opencode-resize-in-update.txt",
    "kitty/opencode-wheel.txt",
    "kitty/pi-entry-in-update.txt",
    "konsole/opencode-wheel.txt",
    "konsole/opencode.txt",
    "opencode-bare.txt",
    "opencode.txt",
    "pi.txt",
    "tall/pi-kitty.txt",
    "tall/pi-kitty51.txt",
    "wezterm/pi-moved.txt",
    "wheel/pi.txt",
];

/// Each narrowing of every recording with a card shown, on both terminals.
#[test]
#[ignore = "a report: cargo test --test compose_narrow -- --ignored --nocapture"]
fn zz_report() {
    for source_rect in [false, true] {
        let term = if source_rect { "Rex" } else { "Warp" };
        for path in ALL {
            for (what, n) in narrowings(path, source_rect) {
                println!(
                    "{term} {path} {what}: narrower {} scaled {:?} first {:?}; past {}; blank {:?} at {:?}",
                    n.narrower, n.scaled, n.first, n.past, n.blank.0, n.blank.1
                );
            }
        }
    }
}

/// The recordings with a window narrowed while a chart is on screen, and
/// the longest blank each narrowing left a card on main, where the screen's
/// clear takes its copy away and its picture goes up again, on a terminal
/// that cuts a placed picture to its source rectangle and on one that does
/// not: no narrowing may leave one blank longer.
const NARROWED: [(&str, &str, u64, u64); 8] = [
    ("first-row/claude-inline.txt", "56x120 to 56x110", 158, 158),
    ("first-row/claude-inline.txt", "56x110 to 54x90", 158, 158),
    ("foot/opencode.txt", "60x137 to 57x122", 100, 127),
    (
        "kitty/opencode-resize-in-update.txt",
        "31x90 to 25x72",
        108,
        108,
    ),
    ("konsole/opencode.txt", "56x120 to 54x109", 184, 184),
    ("konsole/opencode.txt", "54x109 to 52x89", 184, 184),
    ("konsole/opencode.txt", "52x89 to 48x69", 184, 184),
    ("konsole/opencode.txt", "44x59 to 40x49", 113, 127),
];

/// A window narrowed with a chart on screen: the card is laid out narrower
/// at once, and until its picture drawn for the new width comes, the
/// terminal has only the one drawn for the old width. On Rex, `WezTerm` and
/// VS Code no frame shows that picture scaled into the narrower cells: it
/// shows at its own size, cut to the card's cells by a source rectangle.
/// Warp ignores source rectangles and keeps main's placement. On both, no
/// placement shows past the card's cells and the card is never blank
/// longer than on main.
#[test]
fn a_narrowed_window_never_shows_a_card_squeezed_where_a_source_rect_cuts_it() {
    let mut bad = Vec::new();
    let mut narrower = 0;
    for source_rect in [true, false] {
        let term = if source_rect { "Rex" } else { "Warp" };
        let paths: Vec<&str> = NARROWED.iter().map(|n| n.0).fold(Vec::new(), |mut v, p| {
            if !v.contains(&p) {
                v.push(p);
            }
            v
        });
        for path in paths {
            for (what, n) in narrowings(path, source_rect) {
                narrower += usize::from(n.narrower);
                if source_rect && n.scaled > Duration::ZERO {
                    bad.push(format!(
                        "{term} {path}, {what}: a picture scaled for {:?}, first {:?}",
                        n.scaled, n.first
                    ));
                }
                if n.past > 0 {
                    bad.push(format!(
                        "{term} {path}, {what}: {} columns past the card's cells",
                        n.past
                    ));
                }
                let main = NARROWED
                    .iter()
                    .find(|m| m.0 == path && m.1 == what)
                    .map(|m| if source_rect { m.2 } else { m.3 });
                match main {
                    Some(ms) if n.blank.0 > Duration::from_millis(ms) => bad.push(format!(
                        "{term} {path}, {what}: blank {:?} at {:?}, main's {ms} ms",
                        n.blank.0, n.blank.1
                    )),
                    None => bad.push(format!("{term} {path}, {what}: not a known narrowing")),
                    _ => {}
                }
            }
        }
    }
    assert!(
        narrower >= 8,
        "narrowings that lay a card out narrower: {narrower}"
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A card 60 columns wide and 9 rows tall whose settled picture is drawn
/// `cols` wide, its entrance frames 60 wide still, as `tiles run` draws a
/// card again for the window; `redrawn` says whether it is, or will be,
/// drawn for the columns it is laid out, as a card drawn from Omni rows is
/// not.
struct Wide {
    cols: u16,
    redrawn: bool,
}

impl Wide {
    /// Drawn 60 columns wide and on its way narrower.
    fn new() -> Self {
        Self {
            cols: 60,
            redrawn: true,
        }
    }
}

impl Art for Wide {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let count = count.min(9u16.checked_sub(first)?);
        let cols = if step == u8::MAX { self.cols } else { 60 };
        let mut png = png_header(cols, count);
        png.extend(format!("{card}:{step}:{first}:{count}:").into_bytes());
        Some(png)
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((self.cols, 9))
    }
    fn settles_at(&mut self, _: CardId, cols: u16) -> bool {
        self.redrawn || cols == self.cols
    }
}

const CARD: CardId = 7;

/// The card's band at screen row 2, column `col`, laid out `cols` wide,
/// whole or at entrance step `step` of 3.
fn laid_out(col: u16, cols: u16, step: u8) -> tiles_term::compose::types::Band {
    tiles_term::compose::types::Band {
        card: CARD,
        row: 2,
        col,
        rows: 9,
        cols,
        first: 0,
        card_rows: 9,
        card_cols: cols,
        step,
        steps: if step == 0 { 0 } else { 3 },
        surround: tiles_term::compose::types::Colour::Default,
    }
}

/// The keys of each placement in `out`, in order: `a=T` and `a=p`.
fn placements(out: &[u8]) -> Vec<BTreeMap<String, String>> {
    let text = String::from_utf8_lossy(out);
    text.split("\x1b_G")
        .skip(1)
        .map(|c| c.split([';', '\x1b']).next().unwrap_or(""))
        .map(|keys| {
            keys.split(',')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>()
        })
        .filter(|k| k.get("a").is_some_and(|a| a == "T" || a == "p"))
        .collect()
}

/// The pre-cut sink on a screen `cols` wide, on a terminal that cuts a
/// placed picture to its source rectangle or not, with entrances of
/// `steps` frames sent ahead.
fn precut(
    source_rect: bool,
    cols: u16,
    steps: u8,
) -> Box<dyn tiles_term::compose::types::BandSink> {
    let facts = Facts {
        source_rect,
        ..Facts::default()
    };
    let mut sink = sink::make(Sink::Precut, steps + 2, &facts);
    sink.screen(30, cols, None);
    sink
}

/// What the sink places for the card laid out by `band`, drawn as `art`,
/// its entrance sent ahead or not.
fn placed_as(
    source_rect: bool,
    screen: u16,
    band: tiles_term::compose::types::Band,
    mut art: Wide,
    ahead: bool,
) -> Vec<BTreeMap<String, String>> {
    let steps = if band.steps == 0 || !ahead { 0 } else { 3 };
    let mut sink = precut(source_rect, screen, steps);
    let mut out = Vec::new();
    sink.prepare(CARD, &mut art, &mut out);
    let mut out = Vec::new();
    sink.draw(&[], &[band], &mut art, &mut out);
    placements(&out)
}

/// What the sink places for the card laid out by `band`, its picture drawn
/// 60 columns wide and on its way narrower.
fn placed(
    source_rect: bool,
    screen: u16,
    band: tiles_term::compose::types::Band,
) -> Vec<BTreeMap<String, String>> {
    placed_as(source_rect, screen, band, Wide::new(), true)
}

/// The part of its picture placement `p` shows: `x`, `y`, `w` and `h`, the
/// whole picture `whole` pixels without them.
fn source(p: &BTreeMap<String, String>, whole: (u32, u32)) -> (u32, u32, u32, u32) {
    (
        key(p, "x").unwrap_or(0),
        key(p, "y").unwrap_or(0),
        key(p, "w").unwrap_or(whole.0),
        key(p, "h").unwrap_or(whole.1),
    )
}

fn key(p: &BTreeMap<String, String>, k: &str) -> Option<u32> {
    p.get(k).and_then(|v| v.parse().ok())
}

/// On Rex, `WezTerm` and VS Code a card laid out 50 columns wide whose
/// picture was drawn 60 wide shows its left 50 columns at its own scale:
/// 500 of its 600 pixels over its 50 cells, not all 600 squeezed into them.
#[test]
fn on_rex_a_card_laid_out_narrower_than_its_picture_shows_its_left_part_at_its_own_scale() {
    for step in [0, 1] {
        let p = placed(true, 50, laid_out(0, 50, step));
        assert_eq!(p.len(), 1, "step {step}: {p:?}");
        let p = &p[0];
        assert_eq!(
            (key(p, "c"), key(p, "r")),
            (Some(50), Some(9)),
            "step {step}: {p:?}"
        );
        assert_eq!(
            (
                key(p, "x").unwrap_or(0),
                key(p, "y").unwrap_or(0),
                key(p, "w"),
                key(p, "h")
            ),
            (0, 0, Some(500), Some(180)),
            "step {step}: {p:?}"
        );
    }
}

/// On Warp, which ignores source rectangles, a card laid out narrower than
/// its picture is placed over its cells as on main, at the screen's right
/// edge or short of it: never over more columns than it is laid out.
#[test]
fn on_warp_a_card_laid_out_narrower_than_its_picture_keeps_its_cells() {
    for (screen, col) in [(52, 2), (80, 0)] {
        for step in [0, 1] {
            let p = placed(false, screen, laid_out(col, 50, step));
            assert_eq!(p.len(), 1, "step {step}: {p:?}");
            assert_eq!(
                (key(&p[0], "c"), key(&p[0], "r")),
                (Some(50), Some(9)),
                "{screen} columns, step {step}: {p:?}"
            );
        }
    }
}

/// Once the card is drawn for the columns it is laid out, its picture goes
/// up whole over them, as on main.
#[test]
fn a_card_drawn_again_for_its_new_width_is_placed_whole() {
    for source_rect in [true, false] {
        let mut sink = precut(source_rect, 50, 0);
        let mut art = Wide::new();
        sink.prepare(CARD, &mut art, &mut Vec::new());
        let band = laid_out(0, 50, 0);
        sink.draw(&[], &[band], &mut art, &mut Vec::new());
        art.cols = 50;
        sink.prepare(CARD, &mut art, &mut Vec::new());
        let mut out = Vec::new();
        sink.draw(&[band], &[band], &mut art, &mut out);
        let p = placements(&out);
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(
            (key(&p[0], "c"), key(&p[0], "r")),
            (Some(50), Some(9)),
            "{p:?}"
        );
        if let Some(w) = key(&p[0], "w") {
            assert_eq!(w, 500, "{p:?}");
        }
    }
}

/// A card that is never drawn for the columns it is laid out, as one drawn
/// from Omni rows, or whose drawing did not fit or failed, shows its whole
/// picture scaled into its cells on every terminal, as on main: all 600 of
/// its pixels over its 50 cells, its right part never out of sight.
#[test]
fn a_card_never_drawn_again_shows_its_whole_picture_in_its_cells() {
    for source_rect in [true, false] {
        for (step, ahead) in [(0, false), (1, true), (1, false)] {
            let art = Wide {
                cols: 60,
                redrawn: false,
            };
            let p = placed_as(source_rect, 50, laid_out(0, 50, step), art, ahead);
            let what = format!("source rect {source_rect}, step {step}, ahead {ahead}: {p:?}");
            assert_eq!(p.len(), 1, "{what}");
            assert_eq!(
                (key(&p[0], "c"), key(&p[0], "r")),
                (Some(50), Some(9)),
                "{what}"
            );
            assert_eq!(source(&p[0], (600, 180)), (0, 0, 600, 180), "{what}");
        }
    }
}

/// Once the card is drawn again 50 columns wide its entrance frames are
/// still of its own 60: on Rex, `WezTerm` and VS Code each shows its left 50
/// columns at its own scale, 500 of its 600 pixels over its 50 cells, sent
/// ahead or not; Warp places it over its cells as on main.
#[test]
fn an_entrance_frame_wider_than_a_card_drawn_again_shows_at_its_own_scale() {
    for source_rect in [true, false] {
        for ahead in [true, false] {
            let art = Wide {
                cols: 50,
                redrawn: true,
            };
            let p = placed_as(source_rect, 50, laid_out(0, 50, 1), art, ahead);
            let what = format!("source rect {source_rect}, ahead {ahead}: {p:?}");
            assert_eq!(p.len(), 1, "{what}");
            assert_eq!(
                (key(&p[0], "c"), key(&p[0], "r")),
                (Some(50), Some(9)),
                "{what}"
            );
            if source_rect {
                assert_eq!(source(&p[0], (600, 180)), (0, 0, 500, 180), "{what}");
            }
        }
    }
}
