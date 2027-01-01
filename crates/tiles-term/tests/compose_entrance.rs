//! The composed screen plays main's entrance (ADR-030, variant C) on every
//! route: read back from the bytes each sink writes, the engine frame a
//! person sees at each moment is the one main's painter shows at that
//! moment. Main's clock: frame `floor(elapsed / 50 ms)`, started one frame
//! before the card's first showing, so the first showing is frame 1, each
//! later frame 50 ms after the one before, and the settled card once the
//! entrance's moving frames have each had their 50 ms; frame 0 never shows.

use std::collections::HashMap;
use std::time::Duration;

use tiles_term::b64;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId, Source};
use tiles_term::image::Rgba;
use tiles_term::kitty;

const ROWS: u16 = 24;
const COLS: u16 = 80;
const CARD_COLS: u16 = 40;
const CARD_ROWS: u16 = 9;
/// What the fake art draws for the settled card.
const SETTLED: u8 = u8::MAX;
/// The cell, in pixels, of the terminals that draw sixel here.
const CELL: (u16, u16) = (10, 20);

/// The colour a sixel of card `index` (of the deck's ids) at engine frame
/// `step` is drawn in: a colour of the sixel encoder's cube of its own, red
/// and green telling the frame (none for the settled card), blue the card.
/// Frames 1 to 17; never a grey, which the encoder puts on another ramp.
fn colour_of(index: usize, step: u8) -> [u8; 4] {
    let k = if step == SETTLED { 0 } else { step };
    let b = 3 + u8::try_from(index).unwrap();
    [51 * (k / 6), 51 * (k % 6), 51 * b, 255]
}

/// The card index and engine frame of a sixel drawn in one colour of
/// [`colour_of`], by its first colour register.
fn of_colour(sixel: &str) -> Option<(usize, u8)> {
    let reg: u16 = sixel.split('#').nth(1)?.split(';').next()?.parse().ok()?;
    let (r, g, b) = (reg / 36, reg / 6 % 6, reg % 6);
    let index = usize::from(b.checked_sub(3)?);
    let k = u8::try_from(r * 6 + g).ok()?;
    Some((index, if k == 0 { SETTLED } else { k }))
}

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

/// Cards whose every picture says which engine frame it is, and which rows.
struct Frames {
    ids: Vec<&'static str>,
    fresh: Vec<CardId>,
    /// Cards with an entrance of their own length, as a dashboard's.
    own: Vec<(&'static str, u16)>,
}

impl Art for Frames {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        Some(format!("F{card}:{step}:{first}:{count}").into_bytes())
    }
    fn rgba(&mut self, card: CardId, step: u8, _first: u16, count: u16) -> Option<Rgba> {
        let index = self.ids.iter().position(|id| image(id) == card)?;
        let w = u32::from(CARD_COLS) * u32::from(CELL.0);
        let h = u32::from(count) * u32::from(CELL.1);
        let px = colour_of(index, step).repeat(usize::try_from(w * h).unwrap());
        Rgba::new(w, h, px)
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.own
            .iter()
            .find_map(|(id, n)| (image(id) == card).then_some(*n))
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.ids
            .iter()
            .any(|id| image(id) == card)
            .then_some((CARD_COLS, CARD_ROWS))
    }
}

impl Deck for Frames {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.ids.contains(&id).then(|| Card {
            id: image(id),
            cols: CARD_COLS,
            rows: CARD_ROWS,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// A picture as the fake art drew it: its card and engine frame.
type Drawn = (CardId, u8);

/// One terminal, as the bytes say: which card and engine frame each picture
/// is, and which one shows.
struct Reader {
    /// Each picture's payload, decoded once.
    payloads: HashMap<String, Drawn>,
    /// The picture sent whole as each id; an animation's frames in order.
    frames: HashMap<u32, Vec<Drawn>>,
    /// An animated picture's frame shown, from 1.
    current: HashMap<u32, usize>,
    /// The picture placed last at a cell of each card, not through
    /// placeholders.
    placed: HashMap<CardId, u32>,
    /// The engine frame of the sixel drawn last of each card.
    sixels: HashMap<CardId, u8>,
    /// The deck's cards, in order, as a sixel's colour counts them.
    cards: Vec<CardId>,
    screen: vt100::Parser,
}

impl Reader {
    fn new(ids: &[&str]) -> Self {
        let mut payloads = HashMap::new();
        for id in ids {
            let card = image(id);
            for step in 0..=u8::MAX {
                for first in 0..=CARD_ROWS {
                    for count in 0..=CARD_ROWS {
                        let png = format!("F{card}:{step}:{first}:{count}");
                        payloads.insert(b64::encode(png.as_bytes()), (card, step));
                    }
                }
            }
        }
        Self {
            payloads,
            frames: HashMap::new(),
            current: HashMap::new(),
            placed: HashMap::new(),
            sixels: HashMap::new(),
            cards: ids.iter().map(|id| image(id)).collect(),
            screen: vt100::Parser::new(ROWS, COLS, 0),
        }
    }

    fn read(&mut self, bytes: &[u8]) {
        self.screen.process(bytes);
        let text = String::from_utf8_lossy(bytes);
        for (at, _) in text.match_indices("\x1bP0;1;0q") {
            if let Some((index, step)) = of_colour(&text[at..])
                && let Some(card) = self.cards.get(index)
            {
                self.sixels.insert(*card, step);
            }
        }
        let mut rest = text.as_ref();
        while let Some(at) = rest.find("\x1b_G") {
            rest = &rest[at + 3..];
            let Some(end) = rest.find("\x1b\\") else {
                break;
            };
            let command = &rest[..end];
            rest = &rest[end..];
            let (keys, payload) = command.split_once(';').unwrap_or((command, ""));
            let key = |k: &str| {
                keys.split(',')
                    .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
            };
            let Some(id) = key("i").and_then(|v| v.parse::<u32>().ok()) else {
                continue;
            };
            let virtual_ = key("U") == Some("1");
            let drawn = self.payloads.get(payload).copied();
            match key("a") {
                Some("t" | "T") => {
                    if let Some(d) = drawn {
                        self.frames.insert(id, vec![d]);
                        self.current.insert(id, 1);
                    }
                    if key("a") == Some("T") && !virtual_ {
                        self.place(id);
                    }
                }
                Some("f") => {
                    if let Some(d) = drawn {
                        self.frames.entry(id).or_default().push(d);
                    }
                }
                Some("a") => {
                    if let Some(c) = key("c").and_then(|v| v.parse::<usize>().ok()) {
                        self.current.insert(id, c);
                    }
                }
                Some("p") if !virtual_ => self.place(id),
                Some("d") if key("d") == Some("I") => self.placed.retain(|_, p| *p != id),
                _ => {}
            }
        }
    }

    fn place(&mut self, id: u32) {
        if let Some((card, _)) = self.of(id) {
            self.placed.insert(card, id);
        }
    }

    /// The card and engine frame of picture `id` as it shows now.
    fn of(&self, id: u32) -> Option<Drawn> {
        let frames = self.frames.get(&id)?;
        let at = self.current.get(&id).copied().unwrap_or(1);
        frames.get(at.checked_sub(1)?).copied()
    }

    /// The engine frame card `card` shows: by its placeholder cells'
    /// colour, else by the picture placed last at its cells.
    fn shown(&self, card: CardId) -> Option<u8> {
        let screen = self.screen.screen();
        for y in 0..ROWS {
            for x in 0..COLS {
                let Some(cell) = screen.cell(y, x) else {
                    continue;
                };
                if !cell.contents().contains(kitty::PLACEHOLDER) {
                    continue;
                }
                if let vt100::Color::Rgb(r, g, b) = cell.fgcolor()
                    && let Some((of, step)) = self.of(u32::from_be_bytes([0, r, g, b]))
                    && of == card
                {
                    return Some(step);
                }
            }
        }
        if let Some(placed) = self.placed.get(&card) {
            return self.of(*placed).map(|(_, step)| step);
        }
        self.sixels.get(&card).copied()
    }
}

/// The frames shown, from the card's first showing: milliseconds since it
/// and the engine frame, `SETTLED` for the settled card.
type Seen = Vec<(u64, u8)>;

/// The pipe as `tiles run` sets it up for `which` on a terminal of `facts`,
/// for an entrance of `frames` engine frames `frame_ms` apart.
fn pipe(which: Sink, facts: &Facts, frames: u16, frame_ms: u16) -> Pipe {
    let count = u8::try_from(frames).unwrap();
    let sink = sink::make_for(which, count, 0, facts);
    let (entrance, steps) = sink::entrance(sink.as_ref(), Some((frames, frame_ms)));
    let mut pipe = Pipe::new((ROWS, COLS), facts.clone(), sink, None);
    pipe.scene.entrance(entrance, steps);
    pipe
}

/// A chart's block as a composed run asks for it, bare tokens, typed whole
/// in one read.
fn block(id: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for row in 1..=CARD_ROWS {
        out.extend(format!("[tile:{id} {row:02}/{CARD_ROWS:02}]\r\n").into_bytes());
    }
    out
}

/// Plays card `id` in `pipe` from `at`: its block typed, then the clock run
/// for a second, every frame read.
fn play(pipe: &mut Pipe, deck: &mut Frames, reader: &mut Reader, id: &str, at: u64) -> Seen {
    play_from(pipe, deck, reader, id, at, false)
}

/// [`play`], the terminal taking in every picture sent ahead before the
/// block is typed when `ahead`, as it does live: the tool returns a second
/// or more before the block's last row.
fn play_from(
    pipe: &mut Pipe,
    deck: &mut Frames,
    reader: &mut Reader,
    id: &str,
    at: u64,
    ahead: bool,
) -> Seen {
    deck.fresh.push(image(id));
    let mut now = Duration::from_millis(at);
    let bytes = pipe.frame(deck, now);
    reader.read(&bytes);
    while ahead && let Some(picture) = pipe.upload() {
        reader.read(&picture);
    }
    pipe.feed(&block(id), now);
    let mut seen: Vec<(u64, u8)> = Vec::new();
    let mut first = None;
    let card = image(id);
    let mut last = reader.shown(card);
    let end = now + Duration::from_secs(1);
    while now < end {
        // As the run loop: a frame when one is due, else a picture waiting.
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(deck, now);
            reader.read(&bytes);
            let shown = reader.shown(card);
            if shown != last
                && let Some(step) = shown
            {
                let t = u64::try_from(now.as_millis()).unwrap();
                let since = *first.get_or_insert(t);
                seen.push((t - since, step));
            }
            last = shown;
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        now += Duration::from_millis(1);
    }
    seen
}

/// [`play`] on a terminal that reads `per_ms` bytes a millisecond: the loop
/// waits for each frame's write, as `tiles run`'s does, and a frame counts
/// as shown once written.
fn play_slow(
    pipe: &mut Pipe,
    deck: &mut Frames,
    reader: &mut Reader,
    id: &str,
    per_ms: usize,
) -> Seen {
    deck.fresh.push(image(id));
    let mut now = Duration::ZERO;
    let bytes = pipe.frame(deck, now);
    reader.read(&bytes);
    while let Some(picture) = pipe.upload() {
        reader.read(&picture);
    }
    pipe.feed(&block(id), now);
    let mut seen: Vec<(u64, u8)> = Vec::new();
    let mut first = None;
    let card = image(id);
    let mut last = reader.shown(card);
    let end = now + Duration::from_secs(1);
    while now < end {
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(deck, now);
            let took = u64::try_from(bytes.len() / per_ms).unwrap();
            now += Duration::from_millis(took);
            pipe.landed(now);
            reader.read(&bytes);
            let shown = reader.shown(card);
            if shown != last
                && let Some(step) = shown
            {
                let t = u64::try_from(now.as_millis()).unwrap();
                let since = *first.get_or_insert(t);
                seen.push((t - since, step));
            }
            last = shown;
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        now += Duration::from_millis(1);
    }
    seen
}

/// Main's frames for one card of `frames` engine frames `frame_ms` apart
/// (ADR-030; the older painter's `Entrance::frame_at` and `Reel::frame_at`,
/// removed by ADR-201).
fn mains(frames: u8, frame_ms: u64) -> Seen {
    let moving = frames - 2;
    let mut out: Seen = (1..=moving)
        .map(|k| (u64::from(k - 1) * frame_ms, k))
        .collect();
    out.push((u64::from(moving) * frame_ms, SETTLED));
    out
}

fn facts(version: Option<&str>) -> Facts {
    Facts {
        version: version.map(str::to_string),
        ..Facts::default()
    }
}

/// Every route that draws by pictures, as `make_for` picks its sink.
fn routes() -> Vec<(&'static str, Sink, Facts)> {
    vec![
        (
            "kitty",
            Sink::PlaceholderKitty,
            facts(Some("kitty(0.51.1)")),
        ),
        (
            "Ghostty",
            Sink::PlaceholderSteps,
            facts(Some("ghostty 1.2.0")),
        ),
        (
            "iTerm2",
            Sink::PlaceholderSteps,
            facts(Some("iTerm2 3.5.0")),
        ),
        ("Warp", Sink::Precut, facts(None)),
        (
            "foot",
            Sink::Sixel,
            Facts {
                cell_px: Some(CELL),
                colours: [None, Some((16, 20, 24)), None],
                sixel: true,
                ..facts(Some("foot(1.16.2)"))
            },
        ),
    ]
}

/// The routes [`sink::split`] may pace at 60 fps (ADR-104). foot's sixel
/// sink draws each frame whole at its step, nothing sent ahead, and keeps
/// main's 50 ms (ADR-105): it is never paced.
fn paceable() -> Vec<(&'static str, Sink, Facts)> {
    routes()
        .into_iter()
        .filter(|(_, which, _)| !matches!(which, Sink::Sixel))
        .collect()
}

#[test]
fn every_route_plays_mains_ten_frames_at_mains_times() {
    for (name, which, facts) in routes() {
        let mut pipe = pipe(which, &facts, 10, 50);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play(&mut pipe, &mut deck, &mut reader, "a1b2c3", 0);
        assert_eq!(seen, mains(10, 50), "{name}: frames from the first showing");
    }
}

#[test]
fn reduce_motion_plays_mains_four_frames_on_every_route() {
    for (name, which, facts) in routes() {
        let mut pipe = pipe(which, &facts, 4, 50);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play(&mut pipe, &mut deck, &mut reader, "a1b2c3", 0);
        assert_eq!(seen, mains(4, 50), "{name}: reduce motion");
    }
}

#[test]
fn a_second_chart_plays_the_whole_entrance_too() {
    for (name, which, facts) in routes() {
        let mut pipe = pipe(which, &facts, 10, 50);
        let mut deck = Frames {
            ids: vec!["a1b2c3", "d4e5f6"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let first = play(&mut pipe, &mut deck, &mut reader, "a1b2c3", 0);
        assert_eq!(first, mains(10, 50), "{name}: the first chart");
        // Typed under the first, which stays on screen, settled.
        let second = play(&mut pipe, &mut deck, &mut reader, "d4e5f6", 2000);
        assert_eq!(second, mains(10, 50), "{name}: the second chart");
        assert_eq!(reader.shown(image("a1b2c3")), Some(SETTLED), "{name}");
    }
}

/// On the cut-picture route a whole card's frames are the ones sent ahead,
/// placed by the clock: no frame is sent while it plays, and the crisp
/// settled card, sent ahead with them, ends it (ADR-030, ADR-115).
#[test]
fn the_cut_picture_route_places_frames_sent_ahead() {
    let mut pipe = pipe(Sink::Precut, &facts(None), 10, 50);
    let mut deck = Frames {
        ids: vec!["a1b2c3"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut ahead = pipe.frame(&mut deck, Duration::ZERO);
    while let Some(picture) = pipe.upload() {
        ahead.extend(picture);
    }
    let count = |bytes: &[u8], what: &str| {
        String::from_utf8_lossy(bytes)
            .matches(&format!("\x1b_G{what}"))
            .count()
    };
    assert_eq!(
        count(&ahead, "a=t,"),
        9,
        "frames 1 to 8 and the settled card go ahead"
    );
    pipe.feed(&block("a1b2c3"), Duration::ZERO);
    let mut during = Vec::new();
    for ms in 0..1000 {
        let now = Duration::from_millis(ms);
        if pipe.due().is_some_and(|d| d <= now) {
            during.extend(pipe.frame(&mut deck, now));
        }
        while let Some(picture) = pipe.upload() {
            during.extend(picture);
        }
    }
    assert_eq!(
        count(&during, "a=p,"),
        9,
        "each frame placed once, then the settled card"
    );
    assert_eq!(count(&during, "a=T,"), 0, "nothing is sent while it plays");
    assert_eq!(count(&during, "a=t,"), 0);
}

/// A dashboard's entrance is longer than one card's, its cards staggered:
/// main plays every one of its own frames 50 ms apart, and so does every
/// route, beside a one-card chart that plays its ten.
#[test]
fn a_dashboard_plays_its_own_frames_at_mains_times() {
    for (name, which, facts) in routes() {
        // Four cards, 150 ms of stagger: 13 frames; nine, 200 ms: 14.
        for own in [13, 14] {
            let mut pipe = pipe(which, &facts, 10, 50);
            let mut deck = Frames {
                ids: vec!["b0a4d0", "a1b2c3"],
                fresh: Vec::new(),
                own: vec![("b0a4d0", own)],
            };
            let mut reader = Reader::new(&deck.ids);
            let board = play(&mut pipe, &mut deck, &mut reader, "b0a4d0", 0);
            let want = mains(u8::try_from(own).unwrap(), 50);
            assert_eq!(board, want, "{name}: a board of {own} frames");
            let one = play(&mut pipe, &mut deck, &mut reader, "a1b2c3", 2000);
            assert_eq!(one, mains(10, 50), "{name}: a chart after it");
        }
    }
}

/// Main's clock counts from the card's first showing (ADR-030): on a
/// terminal that reads 200 bytes a millisecond the reveal frame, its rows
/// written, lands later than a step does where a step is a few bytes (kitty
/// names a frame, the cut route places one), and still shows its first
/// frame for 50 ms; where each step writes the card's cells again (Ghostty,
/// iTerm2) every frame lands as late. Seen live in a loaded kitty: 11.5 KB
/// took 20 to 35 ms, and frame 1 showed for 25 to 36 ms where main's
/// showed for 46.
#[test]
fn a_slow_reveal_write_keeps_the_first_frame_its_50_ms() {
    for (name, which, facts) in routes() {
        let mut pipe = pipe(which, &facts, 10, 50);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play_slow(&mut pipe, &mut deck, &mut reader, "a1b2c3", 200);
        assert_eq!(seen, mains(10, 50), "{name}: from the reveal as written");
    }
}

/// The pipe as `tiles run` sets it up for an entrance drawn `split` frames
/// to each of main's 50 ms (ADR-104): `frames` engine frames, the settled
/// one included.
fn paced(which: Sink, facts: &Facts, frames: u16, split: u8) -> Pipe {
    let count = u8::try_from(frames).unwrap();
    let sink = sink::make_paced(which, count, split, 0, facts);
    let (entrance, steps) = sink::entrance(sink.as_ref(), Some((frames, 50)));
    let mut pipe = Pipe::new((ROWS, COLS), facts.clone(), sink, None);
    pipe.scene.entrance(entrance, steps);
    pipe.scene.paced(split);
    pipe
}

/// The engine frames drawn at 60 fps for an entrance main draws in `main`:
/// three to each of main's 50 ms, over main's time.
fn sixty(main: u8) -> u8 {
    (main - 1) * 3 + 1
}

/// Every frame of an entrance of `frames` engine frames drawn 50/3 ms
/// apart, from the first showing, each at the first millisecond the clock
/// has reached it; the settled card after the last.
fn sixties(frames: u8) -> Seen {
    let moving = u64::from(frames - 2);
    let at = |j: u64| (j * 50).div_ceil(3);
    let mut out: Seen = (0..moving)
        .map(|j| (at(j), u8::try_from(j + 1).unwrap()))
        .collect();
    out.push((at(moving), SETTLED));
    out
}

/// Main's frames, picked from an entrance drawn at 60 fps: main's frame
/// `k` is the engine's frame `3k`, at main's times.
fn mains_in_sixty(main: u8) -> Seen {
    mains(main, 50)
        .into_iter()
        .map(|(t, k)| (t, if k == SETTLED { k } else { k * 3 }))
        .collect()
}

/// The engine frames of card `card` sent whole in `bytes`, in order; the
/// settled card left out.
fn sent(reader: &Reader, card: CardId, bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for command in text.split("\x1b_G").skip(1) {
        let command = command.split("\x1b\\").next().unwrap_or_default();
        let (keys, payload) = command.split_once(';').unwrap_or((command, ""));
        let sends = keys
            .split(',')
            .any(|kv| matches!(kv, "a=t" | "a=T" | "a=f"));
        if let (true, Some((of, step))) = (sends, reader.payloads.get(payload).copied())
            && of == card
            && step != SETTLED
        {
            out.push(step);
        }
    }
    out
}

/// At 60 fps (ADR-104) every route plays every frame drawn, 50/3 ms apart
/// from the first showing, over main's time: a chart's, reduce motion's
/// and a dashboard's alike.
#[test]
fn an_entrance_drawn_at_60_fps_plays_every_frame_a_sixtieth_apart() {
    for (name, which, facts) in paceable() {
        for (main, own) in [(10, None), (4, None), (10, Some(13)), (10, Some(14))] {
            let mut pipe = paced(which, &facts, u16::from(sixty(main)), 3);
            let mut deck = Frames {
                ids: vec!["a1b2c3"],
                fresh: Vec::new(),
                own: own
                    .map(|n: u8| vec![("a1b2c3", u16::from(sixty(n)))])
                    .unwrap_or_default(),
            };
            let mut reader = Reader::new(&deck.ids);
            let seen = play_from(&mut pipe, &mut deck, &mut reader, "a1b2c3", 0, true);
            let want = sixties(sixty(own.unwrap_or(main)));
            assert_eq!(seen, want, "{name}: main's {main} frames, own {own:?}");
        }
    }
}

/// Main's frames go to the terminal first: the engine's every third frame,
/// main's own picture; the frames between them after (ADR-104).
#[test]
fn mains_frames_go_ahead_before_the_ones_between() {
    for (name, which, facts) in paceable() {
        let mut pipe = paced(which, &facts, u16::from(sixty(10)), 3);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: vec![image("a1b2c3")],
            own: Vec::new(),
        };
        let reader = Reader::new(&deck.ids);
        let mut ahead = pipe.frame(&mut deck, Duration::ZERO);
        while let Some(picture) = pipe.upload() {
            ahead.extend(picture);
        }
        let mains: Vec<u8> = (1..=8).map(|k| k * 3).collect();
        let between: Vec<u8> = (1..=26).filter(|f| f % 3 != 0).collect();
        let want: Vec<u8> = mains.into_iter().chain(between).collect();
        assert_eq!(sent(&reader, image("a1b2c3"), &ahead), want, "{name}");
    }
}

/// A card whose frames between main's are not all in the terminal by its
/// reveal plays main's frames at main's times, and its frames between are
/// never sent, with the reveal or after: the reveal waits for nothing main's
/// would not (ADR-104).
#[test]
fn frames_not_in_by_the_reveal_leave_mains_entrance_and_are_never_sent() {
    for (name, which, facts) in paceable() {
        let mut pipe = paced(which, &facts, u16::from(sixty(10)), 3);
        let card = image("a1b2c3");
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: vec![card],
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let mut now = Duration::ZERO;
        let bytes = pipe.frame(&mut deck, now);
        reader.read(&bytes);
        // The terminal takes pictures in until main's frames are all there.
        let mut ahead = Vec::new();
        while !(1..=8).all(|k| ahead.contains(&(k * 3))) {
            let picture = pipe.upload().expect("main's frames are sent");
            ahead.extend(sent(&reader, card, &picture));
            reader.read(&picture);
        }
        pipe.feed(&block("a1b2c3"), now);
        let mut seen: Seen = Vec::new();
        let mut first = None;
        let mut after = Vec::new();
        let mut last = reader.shown(card);
        let end = now + Duration::from_secs(1);
        while now < end {
            if pipe.due().is_some_and(|d| d <= now) {
                let bytes = pipe.frame(&mut deck, now);
                after.extend_from_slice(&bytes);
                reader.read(&bytes);
                let shown = reader.shown(card);
                if shown != last
                    && let Some(step) = shown
                {
                    let t = u64::try_from(now.as_millis()).unwrap();
                    let since = *first.get_or_insert(t);
                    seen.push((t - since, step));
                }
                last = shown;
            }
            // Nothing more is taken in before the card shows.
            while first.is_some()
                && let Some(picture) = pipe.upload()
            {
                after.extend_from_slice(&picture);
                reader.read(&picture);
            }
            now += Duration::from_millis(1);
        }
        assert_eq!(seen, mains_in_sixty(10), "{name}: main's frames");
        let between: Vec<u8> = sent(&reader, card, &after)
            .into_iter()
            .filter(|f| f % 3 != 0)
            .collect();
        assert_eq!(between, Vec::<u8>::new(), "{name}: frames between sent");
    }
}

/// The terminal's answers pick the pace (ADR-104): kitty names an animation
/// frame a step, and Ghostty takes a step's cells as fast as it draws, so
/// both play 60 fps; iTerm2 lowers its own frame rate under a stream of
/// output, Warp decodes a placed picture in 33 to 100 ms, and an unnamed
/// terminal is not known to keep up: main's 50 ms frames.
#[test]
fn kitty_and_ghostty_take_60_fps_and_the_rest_keep_mains_50_ms() {
    let cases = [
        (Sink::PlaceholderKitty, Some("kitty(0.32.2)"), 3),
        (Sink::PlaceholderKitty, Some("kitty(0.51.1)"), 3),
        (Sink::PlaceholderSteps, Some("ghostty 1.4.0"), 3),
        (Sink::PlaceholderSteps, Some("iTerm2 3.5.0"), 1),
        (Sink::PlaceholderSteps, None, 1),
        (Sink::Precut, None, 1),
        (Sink::Precut, Some("WezTerm 20240203-110809-5046fc22"), 1),
        (Sink::Sixel, Some("foot(1.16.2)"), 1),
        (Sink::Text, None, 1),
    ];
    for (which, version, want) in cases {
        assert_eq!(
            sink::split(which, &facts(version)),
            want,
            "{which:?} {version:?}"
        );
    }
}

/// At 60 fps a reveal a slow terminal takes in later than a frame's time
/// still shows its first frame for that frame's time, and every frame after
/// it its own, as main's first keeps its 50 ms (ADR-104): the moving frames
/// count from the reveal as it landed, up to main's frame late, where a
/// step is a few bytes (kitty names a frame, the cut route places one); the
/// settled card, a write as large as the reveal, comes after the last frame
/// has had its time. Live, a loaded kitty took a reveal in 20 to 35 ms after
/// it was made.
#[test]
fn a_slow_reveal_at_60_fps_keeps_every_frame_its_sixtieth() {
    for (name, which, facts) in paceable() {
        if matches!(which, Sink::PlaceholderSteps) {
            // Every step writes the card's cells: it lands as late.
            continue;
        }
        let mut pipe = paced(which, &facts, u16::from(sixty(10)), 3);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play_slow(&mut pipe, &mut deck, &mut reader, "a1b2c3", 60);
        let want = sixties(sixty(10));
        let moving = want.len() - 1;
        assert_eq!(seen.len(), want.len(), "{name}: {seen:?}");
        // Each frame on time, to the millisecond its own few bytes take.
        let on_time = seen[..moving]
            .iter()
            .zip(&want[..moving])
            .all(|((t, f), (w, g))| f == g && (*w..=*w + 1).contains(t));
        assert!(on_time, "{name}: from the reveal as written: {seen:?}");
        let (last, settled) = (seen[moving - 1].0, seen[moving]);
        assert_eq!(settled.1, SETTLED, "{name}");
        assert!(
            settled.0 >= last + 16,
            "{name}: the last frame's time: {seen:?}"
        );
    }
}

/// [`play`] on a loop held after the `n`-th picture of the entrance it
/// shows (from 1) for `held(n)` ms: a step that took the loop longer than a
/// frame's time to make and write, as `tiles run`'s does under load or with
/// a large picture. A frame counts as shown when it is made; the loop is
/// told when its write ended, as `tiles run` tells it.
fn play_held(
    pipe: &mut Pipe,
    deck: &mut Frames,
    reader: &mut Reader,
    id: &str,
    held: &dyn Fn(usize) -> u64,
) -> Seen {
    deck.fresh.push(image(id));
    let mut now = Duration::ZERO;
    let bytes = pipe.frame(deck, now);
    reader.read(&bytes);
    while let Some(picture) = pipe.upload() {
        reader.read(&picture);
    }
    pipe.feed(&block(id), now);
    let mut seen: Seen = Vec::new();
    let mut first = None;
    let card = image(id);
    let mut last = reader.shown(card);
    let end = now + Duration::from_secs(3);
    while now < end {
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(deck, now);
            reader.read(&bytes);
            let shown = reader.shown(card);
            if shown != last
                && let Some(step) = shown
            {
                let t = u64::try_from(now.as_millis()).unwrap();
                let since = *first.get_or_insert(t);
                seen.push((t - since, step));
                now += Duration::from_millis(held(seen.len()));
            }
            pipe.landed(now);
            last = shown;
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        now += Duration::from_millis(1);
    }
    seen
}

/// The loop held as foot's live runs recorded it, by the sixels' times in
/// the bytes foot was sent (`tiles run`, `OpenCode` and Claude Code with a
/// scripted model, foot 1.16.2 in weston): `stalled` a design-pack release
/// build on a quiet host, the before/after board's second frame followed
/// 113 ms later by its fourth, its third never sent; `slow` a debug build
/// under load, a card's steps 71 to 84 ms apart, seven sixels where main's
/// has nine. The milliseconds the loop is held after each picture.
const STALLED: fn(usize) -> u64 = |n| if n == 2 { 118 } else { 0 };
const SLOW: fn(usize) -> u64 = |n| [79, 84, 78, 74, 71, 84][(n - 1) % 6];

/// Whether `seen` plays each of `want`'s frames, in order, the settled card
/// last, and none sooner than main shows it; frames between main's, at 60
/// fps, may be left out (ADR-104).
fn keeps_mains(seen: &Seen, want: &Seen) -> bool {
    let mut at = seen.iter();
    let kept = want.iter().all(|(w, f)| at.any(|(t, g)| g == f && t >= w));
    kept && seen.last().map(|(_, f)| *f) == Some(SETTLED)
}

/// A late frame never costs the entrance a frame: when a step comes later
/// than its time, the next shows the frame after the one shown, not the one
/// the clock has gone on to, so every one of main's frames plays, in order,
/// none sooner than main's time: main's entrance, frame for frame, in
/// every terminal.
#[test]
fn a_late_frame_keeps_every_one_of_mains_frames() {
    let mut bad = Vec::new();
    for (name, which, facts) in routes() {
        for (case, held, own) in [("board", STALLED, Some(12)), ("card", SLOW, None)] {
            let mut pipe = pipe(which, &facts, 10, 50);
            let mut deck = Frames {
                ids: vec!["a1b2c3"],
                fresh: Vec::new(),
                own: own.map(|n| vec![("a1b2c3", n)]).unwrap_or_default(),
            };
            let mut reader = Reader::new(&deck.ids);
            let seen = play_held(&mut pipe, &mut deck, &mut reader, "a1b2c3", &held);
            let want = mains(u8::try_from(own.unwrap_or(10)).unwrap(), 50);
            if !keeps_mains(&seen, &want) || seen.len() != want.len() {
                bad.push(format!("{name}, {case}: {seen:?}, main's {want:?}"));
            }
        }
    }
    for (name, which, facts) in paceable() {
        for (case, held, own) in [("board", STALLED, Some(12)), ("card", SLOW, None)] {
            let main = own.unwrap_or(10);
            let mut pipe = paced(which, &facts, u16::from(sixty(10)), 3);
            let mut deck = Frames {
                ids: vec!["a1b2c3"],
                fresh: Vec::new(),
                own: own
                    .map(|n| vec![("a1b2c3", u16::from(sixty(n)))])
                    .unwrap_or_default(),
            };
            let mut reader = Reader::new(&deck.ids);
            let seen = play_held(&mut pipe, &mut deck, &mut reader, "a1b2c3", &held);
            let want = mains_in_sixty(main);
            if !keeps_mains(&seen, &want) {
                bad.push(format!(
                    "{name} at 60 fps, {case}: {seen:?}, main's {want:?}"
                ));
            }
        }
    }
    assert!(bad.is_empty(), "frames left out:\n{}", bad.join("\n"));
}

/// At 60 fps a loop late at every step goes on to the next of main's frames,
/// not the next sixtieth: once main's first frame shows, every frame shown is
/// one of main's (ADR-113, the frames between may be skipped as ADR-104 says).
/// Keeping every sixtieth would play a card held 71 to 84 ms a step over two
/// seconds.
#[test]
fn a_loop_late_at_every_step_at_60_fps_shows_mains_frames_not_each_sixtieth() {
    let mut bad = Vec::new();
    for (name, which, facts) in paceable() {
        let mut pipe = paced(which, &facts, u16::from(sixty(10)), 3);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play_held(&mut pipe, &mut deck, &mut reader, "a1b2c3", &SLOW);
        let want = mains_in_sixty(10);
        let first = want[0].1;
        let after: Vec<u8> = seen
            .iter()
            .map(|s| s.1)
            .skip_while(|f| *f != first)
            .collect();
        let mains: Vec<u8> = want.iter().map(|w| w.1).collect();
        if after != mains {
            bad.push(format!("{name}: {seen:?}, main's {want:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "sixtieths between main's frames played:\n{}",
        bad.join("\n")
    );
}

/// [`Frames`] whose pictures take the loop's own time to make, as
/// `tiles run`'s do: each picture a sink asks for costs `cost(frame)` ms, by
/// its engine frame (`SETTLED` for the settled card).
struct Costly<'a> {
    deck: &'a mut Frames,
    cost: &'a dyn Fn(u8) -> u64,
    /// What the pictures made since it was last set to 0 took, in ms.
    spent: u64,
}

impl Art for Costly<'_> {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.deck.png(card, step, first, count)
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        self.spent += (self.cost)(step);
        self.deck.rgba(card, step, first, count)
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.deck.frames(card)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.deck.size(card)
    }
}

impl Deck for Costly<'_> {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.deck.card(id)
    }
    fn missing(&mut self) -> bool {
        self.deck.missing()
    }
    fn fresh(&mut self) -> Vec<CardId> {
        self.deck.fresh()
    }
}

/// [`play`] on a loop that makes each picture in its own time, as
/// `tiles run`'s does, each costing `cost`: the block comes `hold` ms after
/// the tool returned, in the frame that finds the card for 0. Between frames the loop makes
/// a picture ahead where the pipe has one waiting, as `tiles run`'s does:
/// the next step's at once, a later one only where the last make fits before
/// the next frame is due. A frame counts as shown once written; the loop
/// tells the pipe when it was made and when written, as `tiles run` does.
fn play_made(
    pipe: &mut Pipe,
    deck: &mut Frames,
    reader: &mut Reader,
    id: &str,
    hold: u64,
    cost: &dyn Fn(u8) -> u64,
) -> Seen {
    let card = image(id);
    let ms = Duration::from_millis;
    let mut now = Duration::ZERO;
    if hold == 0 {
        // The session's first frame, then the card and its block at once.
        reader.read(&pipe.frame(deck, now));
        now += ms(1);
        pipe.feed(&block(id), now);
    }
    deck.fresh.push(card);
    let mut art = Costly {
        deck,
        cost,
        spent: 0,
    };
    let mut fed = hold == 0;
    let mut seen: Seen = Vec::new();
    let mut first = None;
    let mut last = None;
    let mut made = 0;
    let end = ms(hold) + Duration::from_secs(2);
    while now < end {
        if !fed && now >= ms(hold) {
            // The tool returned `hold` ms ago; its block comes now.
            pipe.feed(&block(id), now);
            fed = true;
        }
        let due = pipe.due();
        if due.is_some_and(|d| d <= now) {
            art.spent = 0;
            let bytes = pipe.frame(&mut art, now);
            now += ms(art.spent);
            // Made; its write takes no time here.
            pipe.drawn(now);
            pipe.landed(now);
            reader.read(&bytes);
            let shown = reader.shown(card);
            if shown != last
                && let Some(step) = shown
            {
                let t = u64::try_from(now.as_millis()).unwrap();
                let since = *first.get_or_insert(t);
                seen.push((t - since, step));
            }
            last = shown;
            continue;
        }
        let room = due.is_none_or(|d| d > now + ms(made));
        if pipe.making().is_some_and(|next| next || room) {
            art.spent = 0;
            if let Some(job) = pipe.ahead(&mut art) {
                pipe.made(job.run());
            }
            made = art.spent;
            now += ms(made);
            continue;
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        now += ms(1);
    }
    seen
}

/// The pictures' make, as foot's live runs recorded it by the sixels' times
/// in the bytes foot was sent (`tiles run` 9885f396, `OpenCode` and Claude
/// Code with a scripted model, foot 1.16.2 in weston, a design-pack release
/// build on a quiet host; the agent wrote nothing during the entrance):
/// `stalled` a before/after board whose fourth picture came 177 ms after
/// the third; `uneven` a card whose second picture came 41 ms after its
/// first and its third 7.5 ms after that, the reveal's picture made in the
/// frame that showed it.
const MADE_STALLED: fn(u8) -> u64 = |f| if f == 4 { 130 } else { 20 };
const MADE_UNEVEN: fn(u8) -> u64 = |f| match f {
    1 => 60,
    2 => 51,
    3 => 8,
    SETTLED => 25,
    _ => 30,
};

/// One case: its name, how long the tool returned before its block, the
/// pictures' make, and a dashboard's own frame count.
type Made = (&'static str, u64, fn(u8) -> u64, Option<u16>);

/// One frame of a 60 Hz screen: how far a step may be from main's 50 ms.
const ONE_FRAME: u64 = 17;

/// foot's entrance is main's entrance, every frame on time, however long a
/// picture takes to make (ADR-114): the pictures are made ahead, between
/// frames, so a step is only a write, and a reveal whose picture was made in
/// its own frame puts its entrance back by as late as it landed. Every one of
/// main's frames shows, each main's 50 ms after the one before, give or take
/// a frame of the screen; none shows for less.
#[test]
fn foots_steps_are_on_time_however_long_a_picture_takes_to_make() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let mut bad = Vec::new();
    let cases: [Made; 3] = [
        (
            "board, the tool a second before its block",
            1000,
            MADE_STALLED,
            Some(12),
        ),
        (
            "card, the tool a second before its block",
            1000,
            MADE_STALLED,
            None,
        ),
        ("card, its block in the tool's frame", 0, MADE_UNEVEN, None),
    ];
    for (case, hold, cost, own) in cases {
        let mut pipe = pipe(which, &facts, 10, 50);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: Vec::new(),
            own: own.map(|n| vec![("a1b2c3", n)]).unwrap_or_default(),
        };
        let mut reader = Reader::new(&deck.ids);
        let seen = play_made(&mut pipe, &mut deck, &mut reader, "a1b2c3", hold, &cost);
        let want = mains(u8::try_from(own.unwrap_or(10)).unwrap(), 50);
        let frames = |s: &Seen| s.iter().map(|(_, f)| *f).collect::<Vec<_>>();
        let on_time = seen
            .windows(2)
            .all(|w| (50 - ONE_FRAME..=50 + ONE_FRAME).contains(&(w[1].0 - w[0].0)));
        if frames(&seen) != frames(&want) || !on_time {
            bad.push(format!("{case}: {seen:?}, main's {want:?}"));
        }
    }
    assert!(bad.is_empty(), "foot off main's time:\n{}", bad.join("\n"));
}

/// Foot makes its pictures ahead between frames (ADR-114), and the cut
/// route the bands that are not a whole card (ADR-199): a card not shown
/// yet has its second-row band made, in case it shows from there. Shown
/// whole from its first row, it is the cached picture as it is, sent ahead
/// as before, so the band made goes unused; every other route makes
/// nothing, and on every route the bytes are as they were.
#[test]
fn only_foot_makes_pictures_ahead() {
    for (name, which, facts) in routes() {
        let mut pipe = pipe(which, &facts, 10, 50);
        // A thread makes pictures, though none runs while the frames play:
        // foot's would be owed each frame, which the tests of its own below
        // play.
        pipe.owing(!matches!(which, Sink::Sixel));
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: vec![image("a1b2c3")],
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        reader.read(&pipe.frame(&mut deck, Duration::ZERO));
        let ahead = matches!(which, Sink::Sixel | Sink::Precut);
        assert_eq!(
            pipe.making().is_some(),
            ahead,
            "{name}: once the card exists"
        );
        while pipe.making().is_some() {
            if let Some(job) = pipe.ahead(&mut deck) {
                pipe.made(job.run());
            }
        }
        let seen = play(&mut pipe, &mut deck, &mut reader, "a1b2c3", 1000);
        assert_eq!(seen, mains(10, 50), "{name}");
        assert_eq!(pipe.making(), None, "{name}: settled");
    }
}

/// [`Frames`] whose every picture panics as it is made.
struct Broken<'a>(&'a mut Frames);

impl Art for Broken<'_> {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.0.png(card, step, first, count)
    }
    fn rgba(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Rgba> {
        panic!("a picture that cannot be made")
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.0.frames(card)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.0.size(card)
    }
}

impl Deck for Broken<'_> {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.0.card(id)
    }
    fn missing(&mut self) -> bool {
        self.0.missing()
    }
    fn fresh(&mut self) -> Vec<CardId> {
        self.0.fresh()
    }
}

/// [`Frames`] whose every picture panics as it is made away from the loop.
struct Unmade<'a>(&'a mut Frames);

impl Art for Unmade<'_> {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.0.png(card, step, first, count)
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        self.0.rgba(card, step, first, count)
    }
    fn source(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Source> {
        Some(Box::new(|| panic!("a picture that cannot be made")))
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.0.frames(card)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.0.size(card)
    }
}

impl Deck for Unmade<'_> {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.0.card(id)
    }
    fn missing(&mut self) -> bool {
        self.0.missing()
    }
    fn fresh(&mut self) -> Vec<CardId> {
        self.0.fresh()
    }
}

/// On foot every picture is made away from the loop (ADR-144): a card shown
/// before its picture was made has its text written and no picture. One
/// that panics as it is made is counted, none is made away again, and the
/// frame after it makes the card's picture itself, as before ADR-144.
#[test]
fn a_picture_that_panics_as_it_is_made_away_is_made_in_its_frame() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let mut pipe = pipe(which, &facts, 10, 50);
    pipe.owing(true);
    let mut deck = Frames {
        ids: vec!["a1b2c3"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut now = Duration::ZERO;
    let mut sent = pipe.frame(&mut Unmade(&mut deck), now);
    pipe.feed(&block("a1b2c3"), now);
    while pipe.shown().is_none_or(|f| f.bands.is_empty()) && now < Duration::from_secs(2) {
        now = pipe
            .due()
            .unwrap_or(now + Duration::from_millis(10))
            .max(now);
        sent.extend(pipe.frame(&mut Unmade(&mut deck), now));
    }
    assert!(pipe.shown().is_some_and(|f| !f.bands.is_empty()), "shown");
    assert!(!has_sixel(&sent), "no picture made in a frame");
    let job = pipe
        .ahead(&mut Unmade(&mut deck))
        .expect("the owed picture");
    pipe.made(job.run());
    assert_eq!(pipe.failures(), 1);
    assert_eq!(pipe.making(), None);
    assert!(pipe.ahead(&mut deck).is_none(), "none made away again");
    assert!(pipe.due().is_some(), "a frame is due");
    now = pipe.due().unwrap().max(now);
    assert!(has_sixel(&pipe.frame(&mut deck, now)), "made in its frame");
}

/// A picture a frame owed makes the next frame due as it comes back, at
/// the loop's floor, not at the entrance's next step: its card waits for it.
#[test]
fn an_owed_picture_made_away_makes_a_frame_due_at_once() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let mut pipe = pipe(which, &facts, 10, 50);
    pipe.owing(true);
    let mut deck = Frames {
        ids: vec!["a1b2c3"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut now = Duration::ZERO;
    pipe.frame(&mut deck, now);
    pipe.feed(&block("a1b2c3"), now);
    while pipe.shown().is_none_or(|f| f.bands.is_empty()) && now < Duration::from_secs(2) {
        now = pipe
            .due()
            .unwrap_or(now + Duration::from_millis(10))
            .max(now);
        assert!(
            !has_sixel(&pipe.frame(&mut deck, now)),
            "none made in a frame"
        );
    }
    let job = pipe.ahead(&mut deck).expect("the owed picture");
    pipe.made(job.run());
    let due = pipe.due().expect("a frame is due");
    assert!(
        due <= now + Duration::from_millis(8),
        "due at {due:?}, shown at {now:?}"
    );
    assert!(has_sixel(&pipe.frame(&mut deck, due.max(now))), "written");
}

/// While one card's picture is owed (ADR-144) only its own entrance waits:
/// another card entering beside it, whose pictures were made ahead, keeps
/// main's times, and the owed card plays its whole entrance from when its
/// picture is written.
#[test]
fn an_owed_picture_puts_back_its_own_cards_entrance_alone() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let mut pipe = pipe(which, &facts, 10, 50);
    pipe.owing(true);
    let mut deck = Frames {
        ids: vec!["a1b2c3", "d4e5f6"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut reader = Reader::new(&deck.ids);
    let ms = Duration::from_millis;
    let mut now = Duration::ZERO;
    reader.read(&pipe.frame(&mut deck, now));
    // The first card's tool returned before its block: all made ahead.
    while pipe.making().is_some() {
        if let Some(job) = pipe.ahead(&mut deck) {
            pipe.made(job.run());
        }
    }
    // Both blocks come in one read; the second card is known only then.
    deck.fresh.push(image("d4e5f6"));
    let mut both = block("a1b2c3");
    both.extend(block("d4e5f6"));
    pipe.feed(&both, now);
    let (a, b) = (image("a1b2c3"), image("d4e5f6"));
    let mut seen: HashMap<CardId, Seen> = HashMap::new();
    let mut first: HashMap<CardId, u64> = HashMap::new();
    let mut last: HashMap<CardId, Option<u8>> = HashMap::new();
    // The maker takes 100 ms for the first picture, the owed one, and
    // 20 ms for each after it.
    let mut makes = 0u64;
    let mut making: Option<(Duration, tiles_term::compose::pipe::Made)> = None;
    let end = now + Duration::from_secs(2);
    while now < end {
        if making.as_ref().is_some_and(|(done, _)| *done <= now) {
            let (_, made) = making.take().unwrap();
            pipe.made(made);
        }
        if pipe.due().is_some_and(|d| d <= now) {
            reader.read(&pipe.frame(&mut deck, now));
            for card in [a, b] {
                let shown = reader.shown(card);
                if shown != last.get(&card).copied().flatten()
                    && let Some(step) = shown
                {
                    let t = u64::try_from(now.as_millis()).unwrap();
                    let since = *first.entry(card).or_insert(t);
                    seen.entry(card).or_default().push((t - since, step));
                }
                last.insert(card, shown);
            }
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        if making.is_none()
            && let Some(job) = pipe.ahead(&mut deck)
        {
            makes += 1;
            let took = if makes == 1 { 100 } else { 20 };
            making = Some((now + ms(took), job.run()));
        }
        now += ms(1);
    }
    assert_eq!(seen.get(&a), Some(&mains(10, 50)), "the card made ahead");
    assert_eq!(
        seen.get(&b),
        Some(&mains(10, 50)),
        "the card whose picture was owed"
    );
    assert!(
        first[&b] >= first[&a] + 100,
        "the owed card shows once its picture is made: {first:?}"
    );
}

/// A frame held in its making while another card's picture is owed puts
/// back the entrances it held, not the owed card's (ADR-144): that card
/// waits from each frame's making already (`Scene::wait`), and a stall
/// counted on top of it would count the same making twice. Two cards enter
/// at once, the first made ahead, the second's picture owed for `owed` ms;
/// the frame that writes the first card's second step is held `held` ms in
/// its making. The first card's later steps come that much later, and the
/// owed card plays main's whole entrance from when its picture is written.
/// A stall puts an entrance it did not write back only as far as the hold
/// ran past that entrance's next step, and the owed card's next step is
/// one of main's frames after the held frame's making: the short holds
/// end before it, the long ones after it, where a stall counted for the
/// owed card would put its entrance back. Every long hold ends before the
/// owed picture is made, and each pair is chosen so that the two cards'
/// steps stay more than a floor apart: steps due within a floor of each
/// other are written a floor apart, and the later card's frames after it
/// put back (`Scene::keep_pace`), however the stall is counted.
#[test]
fn an_owed_cards_entrance_is_not_put_back_by_another_cards_held_step() {
    let (a, b) = (image("a1b2c3"), image("d4e5f6"));
    let mut bad = Vec::new();
    let pairs = [
        (100, 10),
        (100, 20),
        (100, 30),
        (100, 40),
        (200, 70),
        (200, 80),
        (200, 120),
        (200, 130),
    ];
    for (owed, held) in pairs {
        let (seen, first, stalled) = held_while_owed(owed, held);
        let Some(end) = stalled else {
            panic!(
                "owed {owed} ms, held {held} ms: the first card's second step was not written while owed"
            );
        };
        // A long hold ends past the owed card's next step, and still
        // before its picture is made.
        if held > 50 {
            assert!(
                first.get(&b).is_some_and(|t| *t > end),
                "owed {owed} ms, held {held} ms: the hold ended at {end} ms, after the owed card's picture: {first:?}"
            );
        }
        let want_a: Seen = mains(10, 50)
            .into_iter()
            .map(|(t, f)| (if f >= 2 { t + held } else { t }, f))
            .collect();
        for (card, name, want) in [(a, "made ahead", want_a), (b, "owed", mains(10, 50))] {
            if seen.get(&card) != Some(&want) {
                let got = seen.get(&card);
                bad.push(format!(
                    "owed {owed} ms, held {held} ms, the {name} card: {got:?}, want {want:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "a step held while a card's picture is owed:\n{}",
        bad.join("\n")
    );
}

/// Plays [`an_owed_cards_entrance_is_not_put_back_by_another_cards_held_step`]
/// on foot, the second card's picture owed `owed` ms and the frame that
/// writes the first card's second step held `held` ms: the frames each card
/// showed, when each first showed, and when the hold ended, if it came.
fn held_while_owed(
    owed: u64,
    held: u64,
) -> (HashMap<CardId, Seen>, HashMap<CardId, u64>, Option<u64>) {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let mut pipe = pipe(which, &facts, 10, 50);
    pipe.owing(true);
    let mut deck = Frames {
        ids: vec!["a1b2c3", "d4e5f6"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut reader = Reader::new(&deck.ids);
    let mut now = Duration::ZERO;
    reader.read(&pipe.frame(&mut deck, now));
    // The first card's tool returned before its block: all made ahead.
    while pipe.making().is_some() {
        if let Some(job) = pipe.ahead(&mut deck) {
            pipe.made(job.run());
        }
    }
    // Both blocks come in one read; the second card is known only then.
    deck.fresh.push(image("d4e5f6"));
    let mut both = block("a1b2c3");
    both.extend(block("d4e5f6"));
    pipe.feed(&both, now);
    let (a, b) = (image("a1b2c3"), image("d4e5f6"));
    let mut seen: HashMap<CardId, Seen> = HashMap::new();
    let mut first: HashMap<CardId, u64> = HashMap::new();
    let mut last: HashMap<CardId, Option<u8>> = HashMap::new();
    let mut stalled = None;
    // The maker takes `owed` ms for the first picture, the owed one, and
    // 5 ms for each after it: no step of the owed card is owed itself.
    let mut makes = 0u64;
    let mut making: Option<(Duration, tiles_term::compose::pipe::Made)> = None;
    let end = now + Duration::from_secs(2);
    while now < end {
        if making.as_ref().is_some_and(|(done, _)| *done <= now) {
            let (_, made) = making.take().unwrap();
            pipe.made(made);
        }
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            // The frame that writes the first card's second step, the
            // second card's picture still owed, is held in its making.
            if stalled.is_none()
                && reader.shown(a) == Some(1)
                && reader.shown(b).is_none()
                && has_sixel(&bytes)
            {
                now += ms(held);
                stalled = Some(u64::try_from(now.as_millis()).unwrap());
            }
            pipe.drawn(now);
            pipe.landed(now);
            reader.read(&bytes);
            for card in [a, b] {
                let shown = reader.shown(card);
                if shown != last.get(&card).copied().flatten()
                    && let Some(step) = shown
                {
                    let t = u64::try_from(now.as_millis()).unwrap();
                    let since = *first.entry(card).or_insert(t);
                    seen.entry(card).or_default().push((t - since, step));
                }
                last.insert(card, shown);
            }
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture);
        }
        if making.is_none()
            && let Some(job) = pipe.ahead(&mut deck)
        {
            makes += 1;
            let took = if makes == 1 { owed } else { 5 };
            making = Some((now + ms(took), job.run()));
        }
        now += ms(1);
    }
    (seen, first, stalled)
}

/// An owed picture's wait counts from each frame's making, not its write
/// (ADR-144): on a loaded machine a frame that owed the first step's
/// picture took 66 ms to make, and the next frame put the entrance back by
/// only what came after its write, so the clock passed the first step and
/// its picture was never written. Here every frame that owes the picture,
/// the reveal's too, takes `took` ms to make, or its write as long to land,
/// while the picture is made, 150 ms: every step still shows, each main's
/// 50 ms, from when the first is written, and no wait is counted twice.
#[test]
fn an_owed_picture_waits_from_each_frames_making_however_long_it_takes() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let mut bad = Vec::new();
    for (took, landing) in [0, 8, 30, 66]
        .into_iter()
        .flat_map(|t| [(t, false), (t, true)])
    {
        let mut pipe = pipe(which, &facts, 10, 50);
        pipe.owing(true);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: vec![image("a1b2c3")],
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let card = image("a1b2c3");
        // The card and its block in one frame: nothing was made ahead.
        let mut now = Duration::ZERO;
        reader.read(&pipe.frame(&mut deck, now));
        pipe.feed(&block("a1b2c3"), now);
        let (mut seen, mut first, mut last): (Seen, Option<u64>, Option<u8>) =
            (Vec::new(), None, None);
        let mut makes = 0u64;
        let mut making: Option<(Duration, tiles_term::compose::pipe::Made)> = None;
        let end = now + Duration::from_secs(3);
        while now < end {
            if making.as_ref().is_some_and(|(done, _)| *done <= now) {
                let (_, made) = making.take().unwrap();
                pipe.made(made);
            }
            if pipe.due().is_some_and(|d| d <= now) {
                let bytes = pipe.frame(&mut deck, now);
                // Each frame owing the picture, the reveal's too, is made,
                // or lands, on a busy machine.
                let slow = first.is_none() && !has_sixel(&bytes);
                if slow && !landing {
                    now += ms(took);
                }
                pipe.drawn(now);
                if slow && landing {
                    now += ms(took);
                }
                pipe.landed(now);
                reader.read(&bytes);
                let shown = reader.shown(card);
                if shown != last
                    && let Some(step) = shown
                {
                    let t = u64::try_from(now.as_millis()).unwrap();
                    let since = *first.get_or_insert(t);
                    seen.push((t - since, step));
                }
                last = shown;
                continue;
            }
            if making.is_none()
                && let Some(job) = pipe.ahead(&mut deck)
            {
                makes += 1;
                let cost = if makes == 1 { 150 } else { 20 };
                making = Some((now + ms(cost), job.run()));
            }
            now += ms(1);
        }
        let want = mains(10, 50);
        if seen != want {
            let how = if landing { "landing" } else { "made" };
            bad.push(format!("frames {how} in {took} ms: {seen:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "main's {:?}; an owed card's entrance:\n{}",
        mains(10, 50),
        bad.join("\n")
    );
}

/// On foot each step writes a whole picture, and foot may take one in
/// slowly: on a loaded machine a step's 11 KB sixel reached the terminal
/// 466 ms after its write began, longer than the whole entrance, and the
/// next frame took it for the loop away (ADR-113): the clock went on to the
/// settled card and steps 4 to 8 were never written. A write that lands
/// late is no loop away: the entrance waits for it, and every step shows,
/// each 50 ms after the one before reached the terminal.
#[test]
fn on_foot_a_step_that_lands_late_puts_the_entrance_back_and_none_is_lost() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let mut bad = Vec::new();
    for stall in [100, 300, 466, 1500] {
        let mut pipe = pipe(which, &facts, 10, 50);
        pipe.owing(true);
        let mut deck = Frames {
            ids: vec!["a1b2c3"],
            fresh: vec![image("a1b2c3")],
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let card = image("a1b2c3");
        let mut now = Duration::ZERO;
        reader.read(&pipe.frame(&mut deck, now));
        // The tool returned before its block: every picture made ahead.
        while pipe.making().is_some() {
            if let Some(job) = pipe.ahead(&mut deck) {
                pipe.made(job.run());
            }
        }
        pipe.feed(&block("a1b2c3"), now);
        let (mut seen, mut first, mut last): (Seen, Option<u64>, Option<u8>) =
            (Vec::new(), None, None);
        let end = now + Duration::from_secs(4);
        while now < end {
            if pipe.due().is_some_and(|d| d <= now) {
                let bytes = pipe.frame(&mut deck, now);
                pipe.drawn(now);
                // The third step's write reaches the terminal `stall` late.
                if reader.shown(card) == Some(2) && has_sixel(&bytes) {
                    now += ms(stall);
                }
                pipe.landed(now);
                reader.read(&bytes);
                let shown = reader.shown(card);
                if shown != last
                    && let Some(step) = shown
                {
                    let t = u64::try_from(now.as_millis()).unwrap();
                    let since = *first.get_or_insert(t);
                    seen.push((t - since, step));
                }
                last = shown;
            }
            // Each is made at once, between frames.
            while let Some(job) = pipe.ahead(&mut deck) {
                pipe.made(job.run());
            }
            now += ms(1);
        }
        let want: Seen = mains(10, 50)
            .into_iter()
            .map(|(t, f)| (if f >= 3 { t + stall } else { t }, f))
            .collect();
        if seen != want {
            bad.push(format!("{stall} ms late: {seen:?}, want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "a late step's write:\n{}", bad.join("\n"));
}

/// Live, `tiles run` in a pseudo-terminal as foot at a host load of 22 to
/// 25: the loop began a frame that wrote a step and was held 429 to 511 ms
/// before its bytes were made, no picture made in it; the next frame took
/// the step for the loop away (ADR-113) and went on to the settled card,
/// the steps after it never written. A frame held in its making is no loop
/// away: the screen showed the step before it until its write landed, as
/// for a write that lands late, and every step shows, each 50 ms after the
/// one before reached the terminal. The reveal's frame too.
#[test]
fn on_foot_a_frame_held_in_its_making_puts_the_entrance_back_and_none_is_lost() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let mut bad = Vec::new();
    for held in [None, Some(2)] {
        for stall in [100, 300, 433, 1500] {
            let mut pipe = pipe(which, &facts, 10, 50);
            pipe.owing(true);
            let mut deck = Frames {
                ids: vec!["a1b2c3"],
                fresh: vec![image("a1b2c3")],
                own: Vec::new(),
            };
            let mut reader = Reader::new(&deck.ids);
            let card = image("a1b2c3");
            let mut now = Duration::ZERO;
            reader.read(&pipe.frame(&mut deck, now));
            // The tool returned before its block: every picture made ahead.
            while pipe.making().is_some() {
                if let Some(job) = pipe.ahead(&mut deck) {
                    pipe.made(job.run());
                }
            }
            pipe.feed(&block("a1b2c3"), now);
            let (mut seen, mut first, mut last): (Seen, Option<u64>, Option<u8>) =
                (Vec::new(), None, None);
            let end = now + Duration::from_secs(4);
            while now < end {
                if pipe.due().is_some_and(|d| d <= now) {
                    let bytes = pipe.frame(&mut deck, now);
                    // The frame that writes the reveal, or the third step,
                    // has its bytes made `stall` after it began.
                    if reader.shown(card) == held && has_sixel(&bytes) {
                        now += ms(stall);
                    }
                    pipe.drawn(now);
                    pipe.landed(now);
                    reader.read(&bytes);
                    let shown = reader.shown(card);
                    if shown != last
                        && let Some(step) = shown
                    {
                        let t = u64::try_from(now.as_millis()).unwrap();
                        let since = *first.get_or_insert(t);
                        seen.push((t - since, step));
                    }
                    last = shown;
                }
                // Each is made at once, between frames.
                while let Some(job) = pipe.ahead(&mut deck) {
                    pipe.made(job.run());
                }
                now += ms(1);
            }
            // The reveal's wait is before its first frame shows.
            let shift = if held.is_some() { stall } else { 0 };
            let want: Seen = mains(10, 50)
                .into_iter()
                .map(|(t, f)| (if f >= 3 { t + shift } else { t }, f))
                .collect();
            if seen != want {
                bad.push(format!(
                    "frame of step {held:?} held {stall} ms: {seen:?}, want {want:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "a frame held in its making:\n{}",
        bad.join("\n")
    );
}

fn has_sixel(bytes: &[u8]) -> bool {
    bytes.windows(2).any(|w| w == b"\x1bP")
}

fn has(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

/// What the agent does at one millisecond of [`on_foot`]: told the step on
/// screen and how long since it showed, it may feed the pipe, or run it, and
/// gives the milliseconds that took.
type Agent<'a> = &'a mut dyn FnMut(&mut Pipe, &mut Frames, Option<u8>, u64, Duration) -> u64;

/// Card `a1b2c3` played on foot as the run loop does, every picture made
/// ahead: a frame when one is due, its making and then its landing taking
/// the milliseconds `cost` gives for its bytes, and `agent` at every
/// millisecond. The steps as the terminal shows them.
fn on_foot(agent: Agent<'_>, cost: &mut dyn FnMut(&[u8]) -> (u64, u64)) -> Seen {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let mut pipe = pipe(which, &facts, 10, 50);
    pipe.owing(true);
    let mut deck = Frames {
        ids: vec!["a1b2c3"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let mut reader = Reader::new(&deck.ids);
    let card = image("a1b2c3");
    let mut now = Duration::ZERO;
    reader.read(&pipe.frame(&mut deck, now));
    // The tool returned before its block: every picture made ahead.
    while pipe.making().is_some() {
        if let Some(job) = pipe.ahead(&mut deck) {
            pipe.made(job.run());
        }
    }
    pipe.feed(&block("a1b2c3"), now);
    let (mut seen, mut first, mut last, mut since): (Seen, Option<u64>, Option<u8>, u64) =
        (Vec::new(), None, None, 0);
    let millis = |t: Duration| u64::try_from(t.as_millis()).unwrap();
    let end = now + Duration::from_secs(2);
    while now < end {
        now += ms(agent(&mut pipe, &mut deck, last, millis(now) - since, now));
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            let (making, landing) = cost(&bytes);
            now += ms(making);
            pipe.drawn(now);
            now += ms(landing);
            pipe.landed(now);
            reader.read(&bytes);
            let shown = reader.shown(card);
            if shown != last
                && let Some(step) = shown
            {
                since = millis(now);
                let at = *first.get_or_insert(since);
                seen.push((since - at, step));
            }
            last = shown;
        }
        while let Some(job) = pipe.ahead(&mut deck) {
            pipe.made(job.run());
        }
        now += ms(1);
    }
    seen
}

/// The line the agent writes in [`on_foot`]'s text frames, over the last.
fn line(n: u64) -> Vec<u8> {
    format!("\r\x1b[Kthe agent writes, {n} tokens").into_bytes()
}

/// A frame that writes no step's picture is no step held: on foot at a host
/// load of 17 a frame of the agent's text, made 10 ms after a step, was
/// held 40 ms in its making, and the entrance waited as long, that step on
/// screen 90 ms (ADR-144). Only a frame that writes a step's picture, or
/// the reveal, puts the entrance back: the agent writes a line 2 ms into
/// a step, the frame that writes it, no picture in it, takes tens of ms to
/// make and to land, and every step still shows at main's times.
#[test]
fn on_foot_a_slow_frame_of_the_agents_text_puts_no_step_back() {
    let mut bad = Vec::new();
    for step in [1, 3, 7] {
        for (making, landing) in [(20, 0), (0, 20), (15, 15), (20, 20)] {
            let mut wrote = false;
            let seen = on_foot(
                &mut |pipe, _, shown, since, now| {
                    if shown == Some(step) && since == 2 && !wrote {
                        wrote = true;
                        pipe.feed(&line(1), now);
                    }
                    0
                },
                &mut |bytes| {
                    if !has(bytes, "the agent writes") {
                        return (0, 0);
                    }
                    assert!(!has_sixel(bytes), "the line's frame writes no picture");
                    (making, landing)
                },
            );
            if seen != mains(10, 50) {
                bad.push(format!(
                    "a line in step {step}, its frame {making} ms in its making \
                     and {landing} ms landing: {seen:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "main's {:?}; a slow frame of text:\n{}",
        mains(10, 50),
        bad.join("\n")
    );
}

/// A frame that only sends again the step on screen, its card moved, is no
/// step held: the terminal showed that step all along (ADR-144). The agent
/// opens a line above the block 2 ms into a step, the card moves down a
/// row, and the frame that writes it there, the same picture, takes tens
/// of ms to make and to land: every step still shows at main's times.
#[test]
fn on_foot_a_slow_frame_that_moves_the_card_puts_no_step_back() {
    let mut bad = Vec::new();
    for step in [1, 3, 7] {
        for (making, landing) in [(20, 0), (0, 20), (15, 15), (20, 20)] {
            let moved = std::cell::Cell::new(None::<bool>);
            let seen = on_foot(
                &mut |pipe, _, shown, since, now| {
                    if shown == Some(step) && since == 2 && moved.get().is_none() {
                        moved.set(Some(false));
                        pipe.feed(b"\x1b[H\x1b[L\x1b[11;1H", now);
                    }
                    0
                },
                &mut |bytes| {
                    if moved.get() != Some(false) {
                        return (0, 0);
                    }
                    moved.set(Some(true));
                    assert!(has_sixel(bytes), "the moved card's picture is sent again");
                    (making, landing)
                },
            );
            assert_eq!(moved.get(), Some(true), "the card moved in step {step}");
            if seen != mains(10, 50) {
                bad.push(format!(
                    "the card moved in step {step}, its frame {making} ms in its \
                     making and {landing} ms landing: {seen:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "main's {:?}; a slow frame that moves the card:\n{}",
        mains(10, 50),
        bad.join("\n")
    );
}

/// Whether `bytes` write a sixel of card `index` of the deck's ids.
fn has_sixel_of(bytes: &[u8], index: usize) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.match_indices("\x1bP0;1;0q")
        .any(|(at, _)| of_colour(&text[at..]).is_some_and(|(i, _)| i == index))
}

/// Makes, one after another, every picture the pipe has to make now, as
/// the maker does between frames: a picture asked for again and again,
/// past the most made ahead, fails.
fn make_all(pipe: &mut Pipe, deck: &mut Frames) {
    for _ in 0..64 {
        let Some(job) = pipe.ahead(deck) else {
            return;
        };
        pipe.made(job.run());
    }
    panic!("a picture is asked for again and again");
}

/// A new picture of a card that is not entering is no step held (ADR-144):
/// only a step's picture, or the reveal's, puts the entrance back. A first
/// card has settled at the top of the screen and a second enters below it;
/// the agent writes a line at the foot 2 ms into a step, the screen scrolls
/// a row, and the first card, its top row gone, is cut anew. The frame
/// that writes its new picture, once made, takes tens of ms to make and to
/// land, all before the next step is due: every step of the second card
/// still shows at main's times.
#[test]
fn on_foot_a_slow_frame_that_cuts_a_settled_card_anew_puts_no_step_back() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let millis = |t: Duration| u64::try_from(t.as_millis()).unwrap();
    let mut bad = Vec::new();
    for step in [1, 3, 7] {
        for (making, landing) in [(20, 0), (0, 20), (15, 15), (10, 20)] {
            let mut pipe = pipe(which, &facts, 10, 50);
            pipe.owing(true);
            let mut deck = Frames {
                ids: vec!["a1b2c3", "d4e5f6"],
                fresh: Vec::new(),
                own: Vec::new(),
            };
            let mut reader = Reader::new(&deck.ids);
            let (a, b) = (image("a1b2c3"), image("d4e5f6"));
            let mut now = Duration::ZERO;
            // Each card's tool returned before its block: all made ahead.
            for (id, card) in [("a1b2c3", a), ("d4e5f6", b)] {
                deck.fresh.push(card);
                reader.read(&pipe.frame(&mut deck, now));
                make_all(&mut pipe, &mut deck);
                pipe.feed(&block(id), now);
                if card == b {
                    break;
                }
                // The first card plays its whole entrance and settles.
                let end = now + Duration::from_secs(1);
                while now < end {
                    if pipe.due().is_some_and(|d| d <= now) {
                        let bytes = pipe.frame(&mut deck, now);
                        pipe.drawn(now);
                        pipe.landed(now);
                        reader.read(&bytes);
                    }
                    make_all(&mut pipe, &mut deck);
                    now += ms(1);
                }
                assert_eq!(reader.shown(a), Some(SETTLED), "the first card settled");
            }
            let (mut seen, mut first, mut last, mut since): (Seen, Option<u64>, Option<u8>, u64) =
                (Vec::new(), None, None, 0);
            // None, the line not written yet; then whether the first card's
            // new picture was written.
            let mut cut = None::<bool>;
            let end = now + Duration::from_secs(2);
            while now < end {
                if last == Some(step) && millis(now) - since == 2 && cut.is_none() {
                    cut = Some(false);
                    pipe.feed(b"\x1b[24;1H\r\nthe agent writes", now);
                }
                if pipe.due().is_some_and(|d| d <= now) {
                    let bytes = pipe.frame(&mut deck, now);
                    let slow = cut == Some(false) && has_sixel_of(&bytes, 0);
                    if slow {
                        cut = Some(true);
                        assert!(
                            !has_sixel_of(&bytes, 1),
                            "the frame that cuts the settled card anew writes no step"
                        );
                        now += ms(making);
                    }
                    pipe.drawn(now);
                    if slow {
                        now += ms(landing);
                    }
                    pipe.landed(now);
                    reader.read(&bytes);
                    let shown = reader.shown(b);
                    if shown != last
                        && let Some(s) = shown
                    {
                        since = millis(now);
                        let at = *first.get_or_insert(since);
                        seen.push((since - at, s));
                    }
                    last = shown;
                }
                make_all(&mut pipe, &mut deck);
                now += ms(1);
            }
            assert_eq!(
                cut,
                Some(true),
                "the settled card was cut anew in step {step}"
            );
            if seen != mains(10, 50) {
                bad.push(format!(
                    "the settled card cut anew in step {step}, its frame {making} ms \
                     in its making and {landing} ms landing: {seen:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "main's {:?}; a slow frame that cuts a settled card anew:\n{}",
        mains(10, 50),
        bad.join("\n")
    );
}

/// The agent streams its answer while a card enters: a frame of its text
/// every 8 ms, the loop's floor, until 10 ms before each step is due, each
/// taking 1 ms to make and 1 to land, no picture in any. None of them puts
/// the entrance back (ADR-144): it does not drift, every step at main's
/// times.
#[test]
fn on_foot_the_agent_streaming_at_the_floor_does_not_make_the_entrance_drift() {
    let mut n = 0;
    let seen = on_foot(
        &mut |pipe, _, shown, since, now| {
            if shown.is_some_and(|s| s != SETTLED) && since < 40 {
                n += 1;
                pipe.feed(&line(n), now);
            }
            0
        },
        &mut |bytes| {
            if !has(bytes, "the agent writes") {
                return (0, 0);
            }
            assert!(!has_sixel(bytes), "a frame of text writes no picture");
            (1, 1)
        },
    );
    assert!(n > 0, "the agent wrote");
    assert_eq!(seen, mains(10, 50), "the agent streaming at the floor");
}

/// A call for a frame while the agent's update is open after a resize makes
/// none (ADR-144): it writes nothing, and the loop telling it was written
/// and landed, 10 and 20 ms on, moves no step. The update ends at once
/// after, the screen is drawn at its new size, and every step shows at
/// main's times.
#[test]
fn on_foot_no_frame_made_puts_no_step_back() {
    let ms = Duration::from_millis;
    let mut stage = 0;
    let seen = on_foot(
        &mut |pipe, deck, shown, since, now| {
            if shown != Some(3) {
                return 0;
            }
            match (stage, since) {
                (0, 2) => {
                    pipe.feed(b"\x1b[?2026h", now);
                    let _ = pipe.resize(ROWS + 1, COLS, now);
                }
                (1, _) => {
                    assert!(pipe.frame(deck, now).is_empty(), "no frame is made");
                    pipe.drawn(now + ms(10));
                    pipe.landed(now + ms(20));
                    stage += 1;
                    return 20;
                }
                (2, _) => {
                    pipe.feed(b"\x1b[?2026l", now);
                }
                _ => return 0,
            }
            stage += 1;
            0
        },
        &mut |_| (0, 0),
    );
    assert_eq!(
        stage, 3,
        "the update opened, a frame asked for, the update closed"
    );
    assert_eq!(seen, mains(10, 50), "no frame made");
}

/// Two cards enter apart, as two tool blocks the agent writes in different
/// reads, every picture made ahead: the second's block comes 20 ms after
/// the first's. The frame that writes the second card's second step, and
/// none of the first's, is held `held` ms in its making. The terminal
/// showed the first card's step all that while (ADR-144): its entrance
/// waits only as far as the hold ran past its next step, which shows once
/// the loop is free, each step after it main's 50 ms on; a hold over
/// before that step was due moves none of its steps. The second card's
/// steps from the held one come as much later.
#[test]
fn on_foot_another_cards_held_step_puts_an_entrance_back_only_past_its_next_step() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let ms = Duration::from_millis;
    let millis = |t: Duration| u64::try_from(t.as_millis()).unwrap();
    let mut bad = Vec::new();
    for held in [10, 20, 40, 400] {
        let mut pipe = pipe(which, &facts, 10, 50);
        pipe.owing(true);
        let (a, b) = (image("a1b2c3"), image("d4e5f6"));
        let mut deck = Frames {
            ids: vec!["a1b2c3", "d4e5f6"],
            fresh: vec![a, b],
            own: Vec::new(),
        };
        let mut reader = Reader::new(&deck.ids);
        let mut now = Duration::ZERO;
        reader.read(&pipe.frame(&mut deck, now));
        // Both tools returned before their blocks: all made ahead.
        while pipe.making().is_some() {
            if let Some(job) = pipe.ahead(&mut deck) {
                pipe.made(job.run());
            }
        }
        pipe.feed(&block("a1b2c3"), now);
        let mut seen: HashMap<CardId, Seen> = HashMap::new();
        let mut first: HashMap<CardId, u64> = HashMap::new();
        let mut last: HashMap<CardId, Option<u8>> = HashMap::new();
        let mut hold = None;
        let end = now + Duration::from_secs(2);
        while now < end {
            if now == ms(20) {
                pipe.feed(&block("d4e5f6"), now);
            }
            if pipe.due().is_some_and(|d| d <= now) {
                let bytes = pipe.frame(&mut deck, now);
                let holds = hold.is_none()
                    && reader.shown(b) == Some(1)
                    && has_sixel_of(&bytes, 1)
                    && !has_sixel_of(&bytes, 0);
                if holds {
                    let from = millis(now);
                    now += ms(held);
                    hold = Some((from, millis(now)));
                }
                pipe.drawn(now);
                pipe.landed(now);
                reader.read(&bytes);
                for card in [a, b] {
                    let shown = reader.shown(card);
                    if shown != last.get(&card).copied().flatten()
                        && let Some(step) = shown
                    {
                        let t = millis(now);
                        let since = *first.entry(card).or_insert(t);
                        seen.entry(card).or_default().push((t - since, step));
                    }
                    last.insert(card, shown);
                }
                // Free again, the loop looks for a frame due at once.
                if holds {
                    continue;
                }
            }
            while let Some(job) = pipe.ahead(&mut deck) {
                pipe.made(job.run());
            }
            now += ms(1);
        }
        let Some((from, freed)) = hold else {
            bad.push(format!(
                "held {held} ms: the second card's step was never held"
            ));
            continue;
        };
        let a0 = first.get(&a).copied().unwrap_or_default();
        let want_a = past_a_hold(a0, from, freed);
        let want_b: Seen = mains(10, 50)
            .into_iter()
            .map(|(t, f)| (if f >= 2 { t + held } else { t }, f))
            .collect();
        for (card, name, want) in [(a, "first", want_a), (b, "second", want_b)] {
            if seen.get(&card) != Some(&want) {
                let got = seen.get(&card);
                bad.push(format!(
                    "held {held} ms, the {name} card: {got:?}, want {want:?}"
                ));
            }
        }
    }
    assert!(
        bad.is_empty(),
        "another card's step held:\n{}",
        bad.join("\n")
    );
}

/// Main's frames of a card first shown at `a0`, the loop held from `from`
/// to `freed`: a step due while it was held shows once it is free, and each
/// after it its 50 ms.
fn past_a_hold(a0: u64, from: u64, freed: u64) -> Seen {
    let mut want: Seen = Vec::new();
    for (t, f) in mains(10, 50) {
        let after = want.last().map_or(t, |(p, _)| p + 50);
        let at = if a0 + after > from {
            after.max(freed - a0)
        } else {
            after
        };
        want.push((at, f));
    }
    want
}

/// On a busy host the loop may wake late between frames, no frame made
/// meanwhile: live, at a load of 22 to 25, it was held 429 and 511 ms. A
/// late wake is no loop away (ADR-144): the step it finds due shows then,
/// each after it main's 50 ms on, and none is lost, however late.
#[test]
fn on_foot_a_loop_that_wakes_late_between_frames_loses_no_step() {
    for late in [100, 500, 1500] {
        let mut woke = false;
        let seen = on_foot(
            &mut |_, _, shown, since, _| {
                if !woke && shown == Some(3) && since == 2 {
                    woke = true;
                    return late;
                }
                0
            },
            &mut |_| (0, 0),
        );
        assert!(woke, "the loop woke late");
        // Step 4 was due at 150 ms; the loop woke at 102 + `late`.
        let shift = (102 + late).saturating_sub(150);
        let want: Seen = mains(10, 50)
            .into_iter()
            .map(|(t, f)| (if f >= 4 { t + shift } else { t }, f))
            .collect();
        assert_eq!(seen, want, "the loop woke {late} ms late");
    }
}

/// A session suspended is the loop away (ADR-113): no step showed while
/// the terminal was the shell's, and once resumed the entrance goes on by
/// the clock, its card settled after its whole length.
#[test]
fn on_foot_a_session_suspended_goes_on_by_the_clock() {
    let mut away = false;
    let seen = on_foot(
        &mut |pipe, _, shown, since, _| {
            if !away && shown == Some(3) && since == 2 {
                away = true;
                let _ = pipe.suspend();
                let _ = pipe.resume();
                return 500;
            }
            0
        },
        &mut |_| (0, 0),
    );
    assert!(away, "the session was suspended");
    let steps: Vec<u8> = seen.iter().map(|(_, f)| *f).collect();
    assert_eq!(steps, [1, 2, 3, SETTLED], "suspended 500 ms: {seen:?}");
    assert!(seen[3].0 >= 602, "settled once resumed: {seen:?}");
}

/// A picture made ahead that panics is counted, and none is made ahead
/// again: the loop never wakes for one it cannot make.
#[test]
fn a_picture_that_panics_as_it_is_made_ahead_stops_the_making() {
    let (_, which, facts) = routes()
        .into_iter()
        .find(|(name, ..)| *name == "foot")
        .unwrap();
    let mut pipe = pipe(which, &facts, 10, 50);
    let mut deck = Frames {
        ids: vec!["a1b2c3"],
        fresh: vec![image("a1b2c3")],
        own: Vec::new(),
    };
    let _ = pipe.frame(&mut deck, Duration::ZERO);
    assert_eq!(pipe.making(), Some(true));
    pipe.ahead(&mut Broken(&mut deck));
    assert_eq!(pipe.failures(), 1);
    assert_eq!(pipe.making(), None);
}
