//! A window widened with a chart on screen, on the cut-picture route of a
//! terminal that cuts a placed picture to its source rectangle (ADR-245), as
//! Rex takes it: a copy the terminal holds is placed again (ADR-248). The
//! widen is replayed from recordings under `fixtures/compose`, `OpenCode`'s
//! screen drawn again at the new width, through the pre-cut sink as Tiles
//! runs it, with its thread that makes pictures. The terminal is read as
//! the kitty graphics protocol describes it: the screen's clear takes every
//! placement away, a picture shows once the terminal has decoded it, and the
//! same image and placement placed again moves it without a flicker.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Made, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, Band, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// How long the terminal takes to decode a card's picture before it shows
/// it: a Mac recording in Rex showed a card blank for 109 ms after a widen.
const DECODE: Duration = Duration::from_millis(100);

/// How long after a widen the card is watched.
const WATCH: Duration = Duration::from_secs(1);

/// How long the maker thread takes for one picture (ADR-199).
const MAKE: Duration = Duration::from_millis(27);

fn fixtures() -> String {
    format!("{}/../../fixtures/compose", env!("CARGO_MANIFEST_DIR"))
}

/// A 24-byte PNG header naming a picture `cols` columns wide and `count`
/// card rows tall, 10 pixels a column and 20 a row.
fn png_header(cols: u16, count: u16) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend_from_slice(&(u32::from(cols) * 10).to_be_bytes());
    png.extend_from_slice(&(u32::from(count) * 20).to_be_bytes());
    png
}

/// The recording's cards, each picture naming its card after its header.
#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let (cols, rows) = *self.known.get(&card)?;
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

/// A picture's first chunk: its keys, the cursor then, and its data.
type Sending = (BTreeMap<String, String>, (u16, u16), Vec<u8>);

/// When a write was read, and each card the last frame shows with when the
/// terminal shows it from.
type Seen = (Duration, Vec<(CardId, Option<Duration>)>);

/// A terminal as the kitty graphics protocol describes it, with a decode:
/// each image's picture shows from [`DECODE`] after its bytes came; `CSI 2J`
/// takes every placement away; a placement of an image and placement id it
/// already has replaces that one; `d=i` takes placements away and keeps the
/// image, `d=I` frees it and, as kitty does, every image left unplaced.
#[derive(Default)]
struct Term {
    at: (u16, u16),
    /// Each image's card and when its picture can show.
    images: BTreeMap<u32, (CardId, Duration)>,
    /// Placements by image and placement id (a placement of id 0 gets an
    /// id of its own): where each is.
    placed: BTreeMap<(u32, u32), (u16, u16)>,
    /// Placements of id 0 made so far.
    anonymous: u32,
    /// A picture sent in chunks: its first chunk's keys and cursor.
    sending: Option<Sending>,
    /// What an open synchronized update holds back.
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
            self.images.insert(id, (card, now + DECODE));
        }
        if matches!(action, "T" | "p") && self.images.contains_key(&id) {
            let p = num("p").unwrap_or(0);
            let p = if p == 0 {
                self.anonymous += 1;
                u32::MAX - self.anonymous
            } else {
                p
            };
            self.placed.insert((id, p), at);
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

    /// Each placement of a picture the terminal has: its card and its cell.
    fn placements(&self) -> Vec<(CardId, (u16, u16))> {
        self.placed
            .iter()
            .filter_map(|((i, _), at)| Some((self.images.get(i)?.0, *at)))
            .collect()
    }

    /// When card `card` shows from, as it stands: the earliest of its
    /// placed pictures to be decoded; `None` with none placed.
    fn shows(&self, card: CardId) -> Option<Duration> {
        self.placed
            .keys()
            .filter_map(|(i, _)| self.images.get(i))
            .filter(|(c, _)| *c == card)
            .map(|(_, ready)| *ready)
            .min()
    }
}

/// When a write was read, and each picture of a card the last frame shows
/// placed at a cell no band of its card covers: its card and its cell.
type Astray = (Duration, Vec<(CardId, (u16, u16))>);

/// What the route knows of the terminal, as `route::source_rect` and
/// `route::places_again` tell it.
#[derive(Clone, Copy)]
struct Route {
    /// The terminal cuts a placed picture to its source rectangle.
    source_rect: bool,
    /// The terminal moves a placement placed again under the same ids.
    places_again: bool,
    /// The screen between takes a placement away with `d=i`, keeping its
    /// picture, as herdr's does.
    unplaces: bool,
}

/// Rex with nothing between (ADR-248).
const REX: Route = Route {
    source_rect: true,
    places_again: true,
    unplaces: false,
};

/// A multiplexer between that passes kitty graphics on, in Rex: the
/// terminal cuts to a source rectangle, and a placement placed again is
/// not known to move (ADR-249).
const BETWEEN_IN_REX: Route = Route {
    source_rect: true,
    places_again: false,
    unplaces: true,
};

/// The same multiplexer in a terminal Tiles does not know behind it: cut
/// bands made away from the loop (ADR-199, ADR-249).
const BETWEEN: Route = Route {
    source_rect: false,
    places_again: false,
    unplaces: true,
};

/// A recording replayed on the cut-picture route.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    term: Term,
    now: Duration,
    making: Option<(Duration, Made)>,
    /// After each write: when, and each card the last frame shows with
    /// when the terminal shows it from.
    seen: Vec<Seen>,
    /// After each write: when, and each picture of a card the last frame
    /// shows that is placed at a cell no band of its card covers.
    astray: Vec<Astray>,
}

impl Lab {
    fn new(recs: &[(Duration, Rec<'_>)], route: Route) -> Self {
        let mut facts = recs
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Facts(j) => Facts::from_json(j),
                _ => None,
            })
            .expect("facts");
        facts.source_rect = route.source_rect;
        facts.places_again = route.places_again;
        facts.unplaces = route.unplaces;
        let size = recs
            .iter()
            .find_map(|(_, r)| match r {
                Rec::Resize { rows, cols } => Some((*rows, *cols)),
                _ => None,
            })
            .unwrap_or((56, 120));
        let made = sink::make(Sink::Precut, 10, &facts);
        let steps = made.steps();
        let mut pipe = Pipe::new(size, facts, made, None);
        pipe.scene.entrance(Some((10, 50)), steps);
        pipe.owing(true);
        Self {
            pipe,
            cards: Cards::default(),
            term: Term::default(),
            now: Duration::ZERO,
            making: None,
            seen: Vec::new(),
            astray: Vec::new(),
        }
    }

    fn write(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.term.write(bytes, self.now);
        let bands: Vec<Band> = self
            .pipe
            .shown()
            .iter()
            .flat_map(|f| f.bands.iter())
            .filter(|b| b.rows > 0 && b.cols > 0)
            .copied()
            .collect();
        let inside = |card: CardId, (row, col): (u16, u16)| {
            bands.iter().any(|b| {
                b.card == card
                    && b.col == col
                    && (b.row..b.row.saturating_add(b.rows)).contains(&row)
            })
        };
        let astray: Vec<(CardId, (u16, u16))> = self
            .term
            .placements()
            .into_iter()
            .filter(|(card, _)| bands.iter().any(|b| b.card == *card))
            .filter(|(card, at)| !inside(*card, *at))
            .collect();
        self.astray.push((self.now, astray));
        let cards: Vec<CardId> = bands.iter().map(|b| b.card).collect();
        let mut state: Vec<(CardId, Option<Duration>)> = Vec::new();
        for card in cards {
            if !state.iter().any(|(c, _)| *c == card) {
                state.push((card, self.term.shows(card)));
            }
        }
        self.seen.push((self.now, state));
    }

    /// Every frame due before `until`, the maker's pictures and the
    /// pictures sent between frames, as the session's loop has them.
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
            if let Some(ready) = ready
                && due.is_none_or(|d| ready <= d)
            {
                self.now = self.now.max(ready);
                if let Some((_, made)) = self.making.take() {
                    self.pipe.made(made);
                }
                continue;
            }
            let Some(due) = due else {
                break;
            };
            self.now = self.now.max(due);
            let bytes = self.pipe.frame(&mut self.cards, self.now);
            self.write(&bytes);
            self.pipe.landed(self.now);
            if self.pipe.due() == Some(due) {
                break;
            }
        }
    }

    /// The longest a card that showed before `from` is without its picture
    /// in sight while a frame shows it, from `from` to `to`, and when that
    /// began: the frames one after another that leave it blank count as one.
    /// `None` when no card showed before `from`.
    fn blank(&self, from: Duration, to: Duration) -> Option<(Duration, Duration)> {
        let before: Vec<CardId> = self
            .seen
            .iter()
            .take_while(|(t, _)| *t < from)
            .last()
            .map(|(_, cards)| {
                cards
                    .iter()
                    .filter(|(_, s)| s.is_some_and(|s| s < from))
                    .map(|(c, _)| *c)
                    .collect()
            })
            .unwrap_or_default();
        if before.is_empty() {
            return None;
        }
        let mut worst = (Duration::ZERO, Duration::ZERO);
        // Each card's blank under way: since when, until when.
        let mut runs: BTreeMap<CardId, (Duration, Duration)> = BTreeMap::new();
        for (k, (t, cards)) in self.seen.iter().enumerate() {
            if *t < from || *t > to {
                continue;
            }
            let next = self.seen.get(k + 1).map_or(to, |s| s.0).min(to);
            for (card, shows) in cards {
                if !before.contains(card) {
                    continue;
                }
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
                if long > worst.0 {
                    worst = (long, run.0);
                }
            }
        }
        Some(worst)
    }
}

/// What a widen left: the widen, the longest blank of a card shown before
/// it in the [`WATCH`] after it and when that began, and each picture of a
/// card the frame shows placed at a cell no band of its card covers, with
/// when.
type Widen = (
    String,
    Duration,
    Duration,
    Vec<(Duration, CardId, (u16, u16))>,
);

/// Recording `path` replayed on `route`: each widen in it with a card shown
/// before it, and what it left.
fn widens(path: &str, route: Route) -> Vec<Widen> {
    let text = std::fs::read(format!("{}/{path}", fixtures())).expect("the recording");
    let bytes = log::from_text(&text).expect("a text log");
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let mut lab = Lab::new(&recs, route);
    let mut size = None;
    let mut wider = Vec::new();
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } => {
                if let Some((r, c)) = size.replace((rows, cols))
                    && cols > c
                {
                    wider.push((lab.now, format!("{r}x{c} to {rows}x{cols}")));
                }
                let _ = lab.pipe.resize(rows, cols, lab.now);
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
    wider
        .into_iter()
        .filter_map(|(at, what)| {
            let (long, when) = lab.blank(at, at + WATCH)?;
            let astray = lab
                .astray
                .iter()
                .filter(|(t, _)| *t >= at && *t <= at + WATCH)
                .flat_map(|(t, cards)| cards.iter().map(|(c, p)| (t.saturating_sub(at), *c, *p)))
                .collect();
            Some((what, long, when.saturating_sub(at), astray))
        })
        .collect()
}

/// The recordings with a window widened while a chart is on screen.
const WIDENED: [&str; 3] = [
    "konsole/opencode.txt",
    "foot/opencode.txt",
    "kitty/opencode-drag-scramble.txt",
];

/// A window widened with a chart on screen, as when Rex's sidebar is
/// hidden: while the frame drawn at the new size, and the agent's screen
/// drawn again for it, lay the card out anew, the card's picture stays in
/// sight. The terminal has the card's picture decoded already; sending it
/// again would leave the card blank until a new copy is decoded.
#[test]
fn a_widened_window_never_leaves_a_shown_card_blank() {
    let mut bad = Vec::new();
    let mut seen = 0;
    for path in WIDENED {
        for (what, long, after, _) in widens(path, REX) {
            seen += 1;
            if long > Duration::ZERO {
                bad.push(format!(
                    "{path}, {what}: blank for {long:?}, {after:?} after the widen"
                ));
            }
        }
    }
    assert!(seen >= 2, "the widens with a card shown: {seen}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A pane widened with a chart on screen behind a multiplexer that passes
/// kitty graphics on, as herdr does, in Rex and in a terminal Tiles does not
/// know: the copy the terminal holds stays in sight while the frame drawn
/// at the new size, and the agent's screen drawn again for it, lay the card
/// out anew, until what replaces it is decoded. It stands only inside a
/// band of its card, never over text that moved. In the terminal Tiles does
/// not know, the dragged recording is left out: there the card scrolls past
/// the view's top edge as the window grows, and a card cut so is blank until
/// its new cut is made (ADR-237, ADR-249).
#[test]
fn a_widened_pane_behind_a_multiplexer_never_leaves_a_shown_card_blank() {
    let mut bad = Vec::new();
    let mut seen = 0;
    for (name, route, paths) in [
        ("in Rex", BETWEEN_IN_REX, &WIDENED[..]),
        ("in another terminal", BETWEEN, &WIDENED[..2]),
    ] {
        for path in paths {
            for (what, long, after, astray) in widens(path, route) {
                seen += 1;
                if long > Duration::ZERO {
                    bad.push(format!(
                        "{name}, {path}, {what}: blank for {long:?}, {after:?} after the widen"
                    ));
                }
                if let Some((t, card, at)) = astray.first() {
                    bad.push(format!(
                        "{name}, {path}, {what}: card {card} placed at {at:?}, outside its bands, {t:?} after the widen"
                    ));
                }
            }
        }
    }
    assert!(seen >= 4, "the widens with a card shown: {seen}");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
