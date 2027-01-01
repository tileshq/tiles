//! Main's entrance on the picture routes, over the card the server's own
//! painter draws: kitty's placeholder cells and its own animation, the
//! placeholder cells that name a picture a step (Ghostty at 60 fps, iTerm2
//! at main's 50 ms) and the cut pictures placed by the clock (Warp), each at
//! 1x and at 2x, full and reduced. The terminal's bytes are read back to
//! the picture each cell shows at each moment, and each picture is named by
//! the painter's frame whose pixels it carries: the frames shown are main's,
//! at main's times (ADR-030, ADR-104), and each of them shows what main's
//! frame shows (`entrance_tests::judge`). foot's sixel route is judged the
//! same way over its live runs (`foot_tests`).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use tiles_term::b64;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::image::Rgba;
use tiles_term::kitty;

use super::art::{Cards, card_id};
use crate::motion::Motion;
use crate::wrap::entrance_tests::{CHART, Painted, frame_px, judge, mains, painted_into};
use crate::wrap::pictures::{CachePictures, decode};

const ROWS: u16 = 60;
const COLS: u16 = 100;
/// The step and picture name of the settled card.
const SETTLED: u8 = u8::MAX;
/// The name of a picture that is no frame of the painter's, or its frame 0,
/// the card at no opacity: neither is ever shown.
const UNNAMED: u8 = 0;
/// The session the cards are made for.
const SESSION: u64 = 0x5e55_1015;

/// The session's cards, through the wrapper's own [`Cards`], each picture
/// it hands a sink named by the painter's frame whose pixels it carries
/// (`SETTLED` for the crisp card, `UNNAMED` for none), read from the
/// painter's files apart.
struct Named {
    cards: Cards<CachePictures>,
    painted: Painted,
    rows: u16,
    /// Each picture handed out, as base64 as a kitty command carries it.
    names: HashMap<String, u8>,
}

impl Named {
    /// The painter's frame `png`, rows `first` to `first + count` of the
    /// card, is: by its pixels, against each frame and the crisp card cut
    /// the same way.
    fn name(&self, png: &[u8], first: u16, count: u16) -> u8 {
        let Some(got) = decode(png) else {
            return UNNAMED;
        };
        let count = count.min(self.rows.saturating_sub(first));
        let cut = |whole: &Rgba| {
            let per_row = whole.height / u32::from(self.rows.max(1));
            if first == 0 && count >= self.rows {
                whole.clone()
            } else {
                whole.rows(u32::from(first) * per_row, u32::from(count) * per_row)
            }
        };
        if cut(&self.painted.crisp) == got {
            return SETTLED;
        }
        // Frames that draw the same pixels are one picture to a person: the
        // first of them names it.
        self.painted
            .frames
            .iter()
            .position(|f| cut(f) == got)
            .and_then(|j| u8::try_from(j).ok())
            .unwrap_or(UNNAMED)
    }
}

impl Art for Named {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let png = self.cards.png(card, step, first, count)?;
        let data = b64::encode(&png);
        if !self.names.contains_key(&data) {
            let name = self.name(&png, first, count);
            self.names.insert(data, name);
        }
        Some(png)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.cards.size(card)
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.cards.frames(card)
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        self.cards.rgba(card, step, first, count)
    }
}

impl Deck for Named {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.cards.card(id)
    }
    fn missing(&mut self) -> bool {
        self.cards.missing()
    }
    fn fresh(&mut self) -> Vec<CardId> {
        self.cards.fresh()
    }
}

/// One terminal as its bytes say: each picture it holds, by the painter's
/// frame each of its frames carries, which of them shows, and its cells.
struct Reader {
    /// A transmission whose chunks are still coming: its keys and payload.
    pending: Option<(String, String)>,
    /// Each picture id's frames, in order: the painter's frame each carries.
    frames: HashMap<u32, Vec<u8>>,
    /// An animated picture's frame shown, from 1.
    current: HashMap<u32, usize>,
    /// The picture placed last at the card's cells, not through
    /// placeholders.
    placed: Option<u32>,
    screen: vt100::Parser,
}

/// A kitty command's value for key `k`.
fn key<'a>(keys: &'a str, k: &str) -> Option<&'a str> {
    keys.split(',')
        .find_map(|kv| kv.strip_prefix(k).and_then(|v| v.strip_prefix('=')))
}

impl Reader {
    fn new() -> Self {
        Self {
            pending: None,
            frames: HashMap::new(),
            current: HashMap::new(),
            placed: None,
            screen: vt100::Parser::new(ROWS, COLS, 0),
        }
    }

    fn read(&mut self, bytes: &[u8], names: &HashMap<String, u8>) {
        self.screen.process(bytes);
        let text = String::from_utf8_lossy(bytes);
        let mut rest = text.as_ref();
        while let Some(at) = rest.find("\x1b_G") {
            rest = &rest[at + 3..];
            let Some(end) = rest.find("\x1b\\") else {
                break;
            };
            let command = &rest[..end];
            rest = &rest[end..];
            let (keys, payload) = command.split_once(';').unwrap_or((command, ""));
            let more = key(keys, "m") == Some("1");
            // A chunk after the first carries only `m`.
            let (keys, payload) = match self.pending.take() {
                Some((first, mut data)) if key(keys, "a").is_none() && key(keys, "i").is_none() => {
                    data.push_str(payload);
                    (first, data)
                }
                _ => (keys.to_string(), payload.to_string()),
            };
            if more {
                self.pending = Some((keys, payload));
                continue;
            }
            self.command(&keys, &payload, names);
        }
    }

    fn command(&mut self, keys: &str, payload: &str, names: &HashMap<String, u8>) {
        let Some(id) = key(keys, "i").and_then(|v| v.parse::<u32>().ok()) else {
            return;
        };
        let virtual_ = key(keys, "U") == Some("1");
        // Only a picture the cards handed out: a backing or a blank is no
        // picture of the card.
        let drawn = || names.get(payload).copied();
        match key(keys, "a") {
            Some(a @ ("t" | "T")) => {
                if let Some(d) = drawn() {
                    self.frames.insert(id, vec![d]);
                    self.current.insert(id, 1);
                }
                if a == "T" && !virtual_ {
                    self.placed = Some(id);
                }
            }
            Some("f") => {
                if let Some(d) = drawn() {
                    self.frames.entry(id).or_default().push(d);
                }
            }
            Some("a") => {
                if let Some(c) = key(keys, "c").and_then(|v| v.parse::<usize>().ok()) {
                    self.current.insert(id, c);
                }
            }
            Some("p") if !virtual_ => self.placed = Some(id),
            Some("d") if key(keys, "d") == Some("I") => {
                if self.placed == Some(id) {
                    self.placed = None;
                }
                self.frames.remove(&id);
            }
            _ => {}
        }
    }

    /// The painter's frame picture `id` shows now.
    fn of(&self, id: u32) -> Option<u8> {
        let frames = self.frames.get(&id)?;
        let at = self.current.get(&id).copied().unwrap_or(1);
        frames.get(at.checked_sub(1)?).copied()
    }

    /// What the card shows: by its placeholder cells' colour, else by the
    /// picture placed last at its cells.
    fn shown(&self) -> Option<u8> {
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
                    && let Some(d) = self.of(u32::from_be_bytes([0, r, g, b]))
                {
                    return Some(d);
                }
            }
        }
        self.placed.and_then(|id| self.of(id))
    }
}

/// The painter's frames shown, from the card's first showing: milliseconds
/// since it and the frame, `SETTLED` for the crisp card, `UNNAMED` for a
/// picture that is no frame of the painter's.
type Seen = Vec<(u64, u8)>;

/// Main's frames for an entrance of `frames` engine frames drawn `split` to
/// each of main's 50 ms, from the first showing: frame `j` at
/// `(j - 1) x 50 / split` ms, the first millisecond the clock has reached
/// it, the settled card after the last (ADR-030, ADR-104). A frame that
/// draws the same pixels as the one before shows no change, and frames of
/// the same pixels go by the first's number, as the reader names them.
fn mains_seen(painted: &Painted, split: u8) -> Seen {
    let frames = u64::try_from(painted.frames.len()).unwrap();
    let moving = frames - 2;
    let split = u64::from(split);
    let at = |j: u64| (j * 50).div_ceil(split);
    let same = |j: usize| {
        painted
            .frames
            .iter()
            .position(|f| *f == painted.frames[j])
            .map_or(UNNAMED, |k| u8::try_from(k).unwrap())
    };
    let mut out: Seen = Vec::new();
    for j in 0..moving {
        let name = same(usize::try_from(j + 1).unwrap());
        if out.last().is_none_or(|(_, last)| *last != name) {
            out.push((at(j), name));
        }
    }
    out.push((at(moving), SETTLED));
    out
}

/// Main's frames at main's times, each the painter's frame drawn at 60 fps
/// that is main's: what a card shows whose pictures are not all in the
/// terminal at its first showing, drawn `split` to each of main's 50 ms
/// (ADR-104), as a card placed at its tool's return is, on the frame its
/// pictures are made for.
fn mains_first(painted: &Painted, split: u8) -> Seen {
    let split = usize::from(split.max(1));
    let moving = (painted.frames.len() - 1) / split - 1;
    let same = |j: usize| {
        painted
            .frames
            .iter()
            .position(|f| *f == painted.frames[j])
            .map_or(UNNAMED, |k| u8::try_from(k).unwrap())
    };
    let at = |j: usize| u64::try_from(j * 50).unwrap();
    let mut out: Seen = Vec::new();
    for j in 0..moving {
        let name = same((j + 1) * split);
        if out.last().is_none_or(|(_, last)| *last != name) {
            out.push((at(j), name));
        }
    }
    out.push((at(moving), SETTLED));
    out
}

/// A route that draws by pictures, as `make_for` picks its sink.
struct Route {
    name: &'static str,
    sink: Sink,
    facts: Facts,
}

fn routes() -> Vec<Route> {
    let version = |v: Option<&str>| Facts {
        version: v.map(str::to_string),
        ..Facts::default()
    };
    vec![
        Route {
            name: "kitty",
            sink: Sink::PlaceholderKitty,
            facts: version(Some("kitty(0.51.1)")),
        },
        Route {
            name: "Ghostty",
            sink: Sink::PlaceholderSteps,
            facts: version(Some("ghostty 1.2.0")),
        },
        Route {
            name: "iTerm2",
            sink: Sink::PlaceholderSteps,
            facts: version(Some("iTerm2 3.5.0")),
        },
        Route {
            name: "Warp",
            sink: Sink::Precut,
            facts: version(None),
        },
    ]
}

/// A fresh folder of this test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tiles-route-entrance-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The environment `tiles run` gives the server on `route` at `scale` with
/// `motion`: one card's frames, and 60 fps where the route keeps up.
fn server_env(scale: u8, motion: Motion, split: u8) -> BTreeMap<String, String> {
    let (frames, _) = motion.frames().unwrap();
    let cell = if scale == 1 { "9x18" } else { "18x36" };
    let mut env: BTreeMap<String, String> = [
        ("TILES_COLS", "80".to_string()),
        ("TILES_CELL_PX", cell.to_string()),
        ("TILES_SCALE", scale.to_string()),
        ("TILES_FRAMES", frames.to_string()),
        ("TILES_MOTION", motion.name().to_string()),
        ("TILES_SESSION", format!("{SESSION:x}")),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    if split == 3 {
        env.insert(tiles_mcp::FPS_ENV.to_string(), "60".to_string());
    }
    env.extend(tiles_mcp::block_env(true, false, &|_| None));
    env
}

/// Copies card `id`'s files from `made` into the session's cache at
/// `cache`, its geometry last, as the server writes them.
fn arrive(made: &Path, cache: &Path, id: &str) {
    let mut names: Vec<String> = std::fs::read_dir(made)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.starts_with(id) && *n != format!("{id}.call.json"))
        .collect();
    names.sort_by_key(|n| *n == format!("{id}.json"));
    for name in names {
        std::fs::copy(made.join(&name), cache.join(&name)).unwrap();
    }
}

/// The card's block as a composed run asks for it, bare tokens, typed
/// whole in one read.
fn block(id: &str, rows: u16) -> Vec<u8> {
    let mut out = Vec::new();
    for row in 1..=rows {
        out.extend(format!("[tile:{id} {row:02}/{rows:02}]\r\n").into_bytes());
    }
    out
}

/// `OpenCode`'s screen as its chart tool returns, drawn as `OpenCode` draws
/// it, in one synchronized update: the person's question, the tool's line
/// and the agent's under it, its box at the screen's foot while it works.
/// The card's place is made there before its block is typed (ADR-238).
fn opencode() -> Vec<u8> {
    let mut rows: Vec<String> = Vec::new();
    for n in 1..=3 {
        rows.extend([
            String::new(),
            format!("     > earlier question {n}"),
            String::new(),
            format!("     Earlier answer {n}."),
            String::new(),
            "     ▣  Build · scripted · 2.1s".to_string(),
        ]);
    }
    rows.extend([
        String::new(),
        "     > chart it".to_string(),
        String::new(),
        "     Fetching it.".to_string(),
        String::new(),
        "     ▣  Build · scripted".to_string(),
    ]);
    let area = usize::from(ROWS) - 7;
    rows.resize(area, String::new());
    rows.extend([
        String::new(),
        "  ┃".to_string(),
        "  ┃".to_string(),
        "  ┃  Build · scripted loop".to_string(),
        format!("  ╹{}", "▀".repeat(usize::from(COLS) - 5)),
        "   esc interrupt".to_string(),
        String::new(),
    ]);
    let mut out = String::from("\x1b[?1049h\x1b[?2026h");
    for (y, row) in rows.iter().enumerate() {
        let _ = write!(out, "\x1b[{};1H\x1b[K{row}", y + 1);
    }
    let _ = write!(out, "\x1b[{};6H\x1b[?2026l", ROWS - 3);
    out.into_bytes()
}

/// What one route shows of the server's card at `scale` with `motion`: the
/// frames it played and when, the painter's frames, and its split.
struct Played {
    seen: Seen,
    painted: Painted,
    split: u8,
}

/// `CHART` drawn by the server as `tiles run` asks on `route`, its block
/// typed, the clock run for a second and every picture read back.
fn play(route: &Route, scale: u8, motion: Motion) -> Played {
    play_on(route, scale, motion, false)
}

/// [`play`], or when `ahead`, with `OpenCode`'s screen drawn before the tool
/// returns and the card's place made at its return, as `tiles run` makes it
/// (ADR-238): its block is not typed within the second.
fn play_on(route: &Route, scale: u8, motion: Motion, ahead: bool) -> Played {
    let split = sink::split(route.sink, &route.facts);
    let (main, ms) = motion.frames().unwrap();
    let frames = sink::drawn(main, split);
    // Its own folder: the tests run at once.
    let place = if ahead { "ahead" } else { "reveal" };
    let dir = scratch(&format!("{}-{scale}-{}-{place}", route.name, motion.name()));
    let made = dir.join("made");
    let (id, painted) = painted_into(CHART, &server_env(scale, motion, split), &made);
    let rows = u16::try_from(painted.rows).unwrap();
    let cache = dir.join("session");
    std::fs::create_dir_all(cache.join("cards")).unwrap();
    let steps = u8::try_from(frames).unwrap();
    let sink = sink::make_paced(route.sink, steps, split, SESSION, &route.facts);
    let (entrance, sink_steps) = sink::entrance(sink.as_ref(), Some((frames, ms)));
    let mut pipe = Pipe::new((ROWS, COLS), route.facts.clone(), sink, None);
    pipe.scene.entrance(entrance, sink_steps);
    pipe.scene.paced(split);
    let mut deck = Named {
        cards: Cards::new(CachePictures::new(&cache, SESSION), &cache, SESSION),
        painted: painted.clone(),
        rows,
        names: HashMap::new(),
    };
    let mut reader = Reader::new();
    let mut now = Duration::ZERO;
    if ahead {
        pipe.scene.early(When::Never);
        pipe.scene.ahead_cards(true);
        let effects = pipe.feed(&opencode(), now);
        reader.read(&effects.to_terminal, &deck.names);
    }
    let bytes = pipe.frame(&mut deck, now);
    reader.read(&bytes, &deck.names);
    // The tool returns a second or more before the block's last row: the
    // terminal takes in every picture sent ahead first, as it does live.
    arrive(&made.join("cards"), &cache.join("cards"), &id);
    now += Duration::from_millis(1);
    let bytes = pipe.frame(&mut deck, now);
    reader.read(&bytes, &deck.names);
    while let Some(picture) = pipe.upload() {
        reader.read(&picture, &deck.names);
    }
    if !ahead {
        let effects = pipe.feed(&block(&id, rows), now);
        reader.read(&effects.to_terminal, &deck.names);
    }
    let mut seen: Seen = Vec::new();
    let mut first = None;
    // A card placed at its tool's return shows from that frame on.
    let last = reader.shown();
    if let Some(frame) = last {
        first = Some(u64::try_from(now.as_millis()).unwrap());
        seen.push((0, frame));
    }
    let mut last = last;
    let end = now + Duration::from_secs(1);
    while now < end {
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            reader.read(&bytes, &deck.names);
            let shown = reader.shown();
            if shown != last
                && let Some(frame) = shown
            {
                let t = u64::try_from(now.as_millis()).unwrap();
                let since = *first.get_or_insert(t);
                seen.push((t - since, frame));
            }
            last = shown;
        }
        while let Some(picture) = pipe.upload() {
            reader.read(&picture, &deck.names);
        }
        now += Duration::from_millis(1);
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        painted.frames.len(),
        usize::from(frames),
        "the server drew every frame the route plays"
    );
    Played {
        seen,
        painted,
        split,
    }
}

/// Every picture route plays main's entrance over the server's own card,
/// at 1x and 2x, full and reduced: each picture the terminal shows is the
/// painter's frame main shows at that moment, the crisp card last, and
/// each of those frames shows what main's frame shows.
#[test]
fn every_picture_route_shows_mains_entrance_frame_for_frame_on_the_servers_card() {
    for route in routes() {
        for scale in [1, 2] {
            for motion in [Motion::On, Motion::Reduce] {
                let name = format!("{} at {scale}x, {}", route.name, motion.name());
                let played = play(&route, scale, motion);
                assert_eq!(
                    played.seen,
                    mains_seen(&played.painted, played.split),
                    "{name}: the painter's frames shown, from the first showing"
                );
                let faults = judge(
                    &played.painted.frames,
                    &mains(motion.entrance().unwrap(), played.split),
                    frame_px(f32::from(scale)),
                );
                assert!(faults.is_empty(), "{name}: {faults:#?}");
            }
        }
    }
}

/// The same on `OpenCode`'s screen, the card's place made at its tool's
/// return and its block not yet typed (ADR-238): the entrance plays from
/// the card's first showing there, on every picture route, main's frames
/// at main's times as its pictures are made on that frame (ADR-104).
#[test]
fn every_picture_route_shows_mains_entrance_on_a_card_placed_at_its_tools_return() {
    let mut faults = Vec::new();
    for route in routes() {
        for motion in [Motion::On, Motion::Reduce] {
            let played = play_on(&route, 1, motion, true);
            let mains = mains_first(&played.painted, played.split);
            if played.seen != mains {
                faults.push(format!(
                    "{} at 1x, {}, placed ahead: showed {:?}, main's {mains:?}",
                    route.name,
                    motion.name(),
                    played.seen
                ));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

/// The reader's naming itself: each picture the wrapper's cards hand out,
/// whole or a band of rows, is named by the painter's frame it is.
#[test]
fn the_reader_names_the_servers_frames_by_their_pixels() {
    let route = &routes()[0];
    let dir = scratch("names");
    let (id, painted) = painted_into(CHART, &server_env(1, Motion::On, 1), &dir.join("made"));
    let rows = u16::try_from(painted.rows).unwrap();
    let mut deck = Named {
        cards: Cards::new(
            CachePictures::new(&dir.join("made"), SESSION),
            &dir.join("made"),
            SESSION,
        ),
        painted,
        rows,
        names: HashMap::new(),
    };
    let card = deck.card(&id).map(|c| c.id);
    assert_eq!(card, Some(card_id(&id)), "{}", route.name);
    let card = card.unwrap();
    let n = deck.painted.frames.len();
    for k in 0..n - 1 {
        let k = u8::try_from(k).unwrap();
        let png = deck.png(card, k, 0, rows).unwrap();
        assert_eq!(deck.names[&b64::encode(&png)], k, "frame {k}, whole");
        let png = deck.png(card, k, 2, 5).unwrap();
        assert_eq!(deck.names[&b64::encode(&png)], k, "frame {k}, rows 2 to 7");
    }
    let png = deck.png(card, SETTLED, 0, rows).unwrap();
    assert_eq!(deck.names[&b64::encode(&png)], SETTLED, "the crisp card");
    let _ = std::fs::remove_dir_all(&dir);
}
