//! foot's own runs, replayed through everything `tiles run` puts between the
//! model's chart and the terminal: the plan's environment for the server,
//! the cards the server draws under it, the card cache as the wrapper reads
//! it, and the pipe on the sixel sink. `OpenCode` with a scripted model in
//! foot 1.16.2 on a 1x display, to its first chart's card (the scratch path
//! written over). The lab's own cards draw any frame they are asked for;
//! these are the server's, so a frame the server never drew cannot show.
//! Judged by each sixel's bytes: each is named by the painter's frame whose
//! own sixel it is, made apart from the painter's files, and each of those
//! frames shows what main's frame shows (`entrance_tests::judge`).
//!
//! Two runs: one recorded before ADR-108, when every card was drawn at scale
//! 2, and one recorded on ADR-108's cure, where `tiles run` tells the server
//! foot's scale 1 and the server draws the card and its entrance at 1x.
//! Both were recorded before a single chart in `OpenCode`'s conversation was
//! held to 16 rows, so their blocks are their cards' whole height, and their
//! replay's server holds a chart to none (`recorded_look`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{self, EnginePainter, Fetched, Query};
use tiles_mcp::source::Reach;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::log;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, Band, CardId, Rec};
use tiles_term::detect::{Replies, Route, detect};
use tiles_term::image::Rgba;

use super::art::{Cards, card_id};
use crate::harness::{self, Harness, Setup};
use crate::motion::Motion;
use crate::run::{Screen, look_env};
use crate::wrap::entrance_tests::{Painted, frame_px, judge, mains as mains_moments, read};
use crate::wrap::pictures::CachePictures;

/// The engine frame step a settled card shows.
const SETTLED: u8 = u8::MAX;
/// A sixel that is no frame of the painter's.
const UNNAMED: u8 = 0;

/// The chart the model asked for in both runs, as the runs' own caches kept
/// it. Its card is as many cells in the plain theme as in the one a run drew.
const CHART: &str = r#"{"claim":{"kind":"change","tone":"bad"},"data":{"rows":[{"signups":412,"week":"W1"},{"signups":431,"week":"W2"},{"signups":298,"week":"W3"},{"signups":447,"week":"W4"},{"signups":463,"week":"W5"},{"signups":489,"week":"W6"}]},"fields":{"x":"week","y":"signups"},"form":"column","highlight":["W3"],"title":"Signups dipped in W3","v":1}"#;

/// One of foot's recorded runs.
struct Run {
    /// Its log, in `fixtures/compose/foot`.
    file: &'static str,
    /// Its cards: each id as its block names it, and the chart the model
    /// asked for.
    charts: &'static [(&'static str, &'static str)],
    /// Its session token, as its cards' geometry names it.
    session: u64,
    /// Whether its replay's server is told the scale `tiles run` proves for
    /// foot, as the server of a run on the cure is; otherwise it is told
    /// none and draws at 2, as the server of a run before ADR-108 was.
    keep_scale: bool,
}

/// foot's run recorded before ADR-108: a 9x18 cell on a 1x display, its
/// card drawn at scale 2 (63x41 cells). Its replay judges the scale-2 world,
/// which the cure still makes when the scale comes from `TILES_SCALE` or the
/// cell comes late.
const AT_2X: Run = Run {
    file: "opencode-live.txt",
    charts: &[("269d1f", CHART)],
    session: 0x3d6d_a78d_9628_4804,
    keep_scale: false,
};

/// foot's run recorded on ADR-108's cure, in the same terminal at the same
/// 9x18 cell: `tiles run` told the server scale 1, so its card is drawn at
/// 1x (61x21 cells) and its entrance frames at half the scale-2 ones'.
const AT_1X: Run = Run {
    file: "opencode-live-1x.txt",
    charts: &[("108889", CHART)],
    session: 0x1c07_24a4_b3d5_4a5a,
    keep_scale: true,
};

/// `run`'s log's records, as written.
fn log(run: &Run) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/compose/foot")
        .join(run.file);
    log::from_text(&std::fs::read(path).unwrap()).unwrap()
}

/// A fresh folder of this call's own: two tests replaying the same motion
/// at once each have theirs.
fn scratch(name: &str) -> PathBuf {
    static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "tiles-foot-live-{name}-{}-{call}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The environment `tiles run opencode` gives the tiles server in foot,
/// composed, with `motion`, foot having answered as `facts` say: the plan's
/// own, and what `OpenCode`'s config hands its MCP server; for `run`, whose
/// server was told no scale where it was recorded before ADR-108.
fn server_env(
    run: &Run,
    motion: Motion,
    facts: &Facts,
    (rows, cols): (u16, u16),
) -> BTreeMap<String, String> {
    let replies = Replies {
        kitty_graphics: false,
        xtversion: facts.version.clone(),
        sixel: facts.sixel,
        cell_px: facts.cell_px,
        background: facts.colours[1],
        complete: true,
        ..Replies::default()
    };
    let term = |k: &str| (k == "TERM").then(|| "foot".to_string());
    let detected = detect(&term, Some(&replies)).unwrap();
    assert_eq!(detected.route, Route::Sixel, "{detected}");
    let none = |_: &str| None;
    let screen = Screen {
        size: (rows, cols),
        window: facts.cell_px,
        displays: crate::displays::none,
    };
    let mut look = look_env(
        Some(&replies),
        &none,
        Path::new("/c"),
        Harness::OpenCode,
        &detected,
        screen,
    );
    // foot answers its cell in points and the window gives the same: a 1x
    // display, so `tiles run` now tells the server scale 1 (ADR-108). A run
    // recorded before that had its server told no scale, drawing at 2; its
    // blocks are that size, so its replay's server is told none.
    let told = look.iter().position(|(k, _)| k == "TILES_SCALE");
    let told = if run.keep_scale {
        told.map(|i| look[i].1.clone())
    } else {
        told.map(|i| look.remove(i).1)
    };
    assert_eq!(
        told.as_deref(),
        Some("1"),
        "foot's 1x display proves scale 1"
    );
    look.extend(tiles_mcp::block_env(true, false, &none));
    let setup = Setup {
        tiles: PathBuf::from("/opt/tiles"),
        addons: PathBuf::from("/c/addons"),
        cache: PathBuf::from("/c"),
        home: None,
        detected,
        reach: Reach::default(),
        codex_env_vars: None,
        allow: Vec::new(),
        settings: None,
        look_env: look,
        opener_env: Vec::new(),
        composed: true,
        session: run.session,
        opencode: None,
        motion,
        companion: false,
        split: 1,
    };
    let plan = harness::plan(Harness::OpenCode, &setup, &[]).unwrap();
    let mut env: BTreeMap<String, String> = plan.launch.env.iter().cloned().collect();
    let config = env.get("OPENCODE_CONFIG_CONTENT").cloned().unwrap();
    let config: serde_json::Value = serde_json::from_str(&config).unwrap();
    for (k, v) in config["mcp"]["tiles"]["environment"].as_object().unwrap() {
        env.insert(k.clone(), v.as_str().unwrap().to_string());
    }
    if run.keep_scale {
        assert_eq!(
            env.get("TILES_SCALE").map(String::as_str),
            Some("1"),
            "OpenCode hands its tiles server the scale tiles run proved"
        );
    }
    env
}

/// The geometry the runs' server drew their cards with: what `env` gives
/// today's, which holds a single chart in `OpenCode`'s conversation to 16
/// rows, with that taken off. Both runs were recorded before it, a chart of
/// 41 rows and one of 21, and each log's blocks name those rows.
fn recorded_look(env: &BTreeMap<String, String>) -> card::Look {
    let mut look = tiles_mcp::look_from_env(&|k| env.get(k).cloned());
    assert_eq!(
        look.chart_rows,
        Some(card::CHART_ROWS),
        "the server `tiles run opencode` starts in foot holds a single chart to rows"
    );
    look.chart_rows = None;
    look
}

/// `run`'s charts drawn by the server under `env` into the cache at `dir`,
/// each under the id its block names.
fn made(run: &Run, env: &BTreeMap<String, String>, dir: &Path) {
    let look = recorded_look(env);
    let painter = EnginePainter::new().unwrap();
    let fetch = |_: Query<'_>, _: Instant| -> Result<Fetched, String> { Err("no fetch".into()) };
    let drawn = dir.join("drawn");
    let cache = Cache::open(&drawn).unwrap();
    let cards = dir.join("cards");
    std::fs::create_dir_all(&cards).unwrap();
    for (id, chart) in run.charts {
        let made = card::make(chart, &painter, &fetch, &cache, &look).unwrap();
        for entry in std::fs::read_dir(drawn.join("cards")).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if let Some(rest) = name.strip_prefix(&made.id) {
                std::fs::rename(
                    drawn.join("cards").join(&name),
                    cards.join(format!("{id}{rest}")),
                )
                .unwrap();
            }
        }
    }
}

/// Every sixel in `bytes`, with the screen row, from 0, of the cursor move
/// before it.
fn sixels(bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(start) = find(&bytes[at..], b"\x1bP").map(|i| at + i) {
        let Some(end) = find(&bytes[start..], b"\x1b\\").map(|i| start + i + 2) else {
            break;
        };
        let before = &bytes[..start];
        let row = find_last(before, b"\x1b[")
            .and_then(|cup| {
                let text = std::str::from_utf8(&before[cup + 2..]).ok()?;
                text.strip_suffix('H')?
                    .split(';')
                    .next()?
                    .parse::<u16>()
                    .ok()
            })
            .map_or(u16::MAX, |r| r - 1);
        if bytes[start..end].contains(&b'q') {
            out.push((row, bytes[start..end].to_vec()));
        }
        at = end;
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn find_last(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// What foot is sent of one card: each sixel's time and bytes, and the
/// painter's frame whose own sixel at that place, made apart by a sink of
/// its own from the painter's files, it is (`SETTLED` the crisp card);
/// `None` for none.
type Sent = BTreeMap<CardId, Vec<(Duration, Vec<u8>, Option<u8>)>>;

/// The painter's pictures of the run's cards as its files hold them, not
/// through the wrapper's cards: engine frame `step` is the painter's frame
/// of that number, the crisp card from its last on.
struct Files(BTreeMap<CardId, Painted>);

impl Art for Files {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    /// The sixel sink draws by the band it is given and never asks.
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let p = self.0.get(&card)?;
        let rows = u16::try_from(p.rows).ok()?;
        let count = count.min(rows.checked_sub(first)?);
        let whole = if usize::from(step) + 1 < p.frames.len() {
            &p.frames[usize::from(step)]
        } else {
            &p.crisp
        };
        let per_row = whole.height / u32::from(rows.max(1));
        Some(if first == 0 && count >= rows {
            whole.clone()
        } else {
            whole.rows(u32::from(first) * per_row, u32::from(count) * per_row)
        })
    }
}

/// The session's cards, counting the pictures asked of them.
struct Counted<'a> {
    deck: &'a mut Cards<CachePictures>,
    asked: usize,
}

impl Art for Counted<'_> {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        self.asked += 1;
        self.deck.png(card, step, first, count)
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.deck.size(card)
    }
    fn frames(&mut self, card: CardId) -> Option<u16> {
        self.deck.frames(card)
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        self.asked += 1;
        self.deck.rgba(card, step, first, count)
    }
}

impl Deck for Counted<'_> {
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

/// The pipe as `tiles run` sets it up on foot, over the cards the server
/// drew, and what foot is sent.
struct Lab {
    run: &'static Run,
    pipe: Pipe,
    deck: Cards<CachePictures>,
    facts: Facts,
    steps: u8,
    screen: (u16, u16),
    now: Duration,
    /// Where the server drew the cards, and the session's own cache.
    made: PathBuf,
    cache: PathBuf,
    sent: Sent,
    /// Whether pictures are made ahead between frames, as `tiles run`'s
    /// loop makes them (ADR-114).
    ahead: bool,
    /// For each sixel sent, how many pictures the frame that sent it asked
    /// the cards for.
    asked: Vec<usize>,
    /// The painter's own pictures, and each frame's sixel made from them at
    /// a band's place.
    files: Files,
    own: BTreeMap<String, Vec<u8>>,
}

impl Lab {
    /// Every frame due before `until`, and between them the pictures made
    /// ahead, here in none of the log's time.
    fn run(&mut self, until: Duration) {
        loop {
            let due = self.pipe.due().filter(|d| *d < until);
            if self.ahead && due.is_none_or(|d| d > self.now) && self.pipe.making().is_some() {
                if let Some(job) = self.pipe.ahead(&mut self.deck) {
                    self.pipe.made(job.run());
                }
                continue;
            }
            let Some(due) = due else { break };
            self.now = self.now.max(due);
            let mut deck = Counted {
                deck: &mut self.deck,
                asked: 0,
            };
            let out = self.pipe.frame(&mut deck, self.now);
            let asked = deck.asked;
            self.note(&out, asked);
        }
    }

    /// The sixels in `out`, each named by the frame whose own sixel at its
    /// place it is: each of the band's steps and the settled card drawn
    /// from the painter's files by a sink that never drew it before; the
    /// frame that sent them asked the cards for `asked` pictures.
    fn note(&mut self, out: &[u8], asked: usize) {
        let Some(shown) = self.pipe.shown() else {
            return;
        };
        let shown = shown.clone();
        for (row, bytes) in sixels(out) {
            let Some(band) = shown.bands.iter().find(|b| b.row == row) else {
                continue;
            };
            let name = (1..band.steps)
                .chain([band.steps])
                .find(|step| self.own(band, *step) == bytes)
                .map(|step| if step == band.steps { SETTLED } else { step });
            self.sent
                .entry(band.card)
                .or_default()
                .push((self.now, bytes, name));
            self.asked.push(asked);
        }
    }

    /// The card a log's record of `logged` is, by the id this session
    /// knows it by: a log made before ADR-130 recorded the folded one.
    fn live(&self, logged: CardId) -> CardId {
        let (hex, _) = self
            .run
            .charts
            .iter()
            .find(|(hex, _)| tiles_term::compose::logged_ids(hex).any(|c| c == logged))
            .unwrap();
        card_id(hex)
    }

    /// Step `step` of `band` as a sixel sink of its own draws it from the
    /// painter's files, made once a place.
    fn own(&mut self, band: &Band, step: u8) -> Vec<u8> {
        let band = Band { step, ..*band };
        let key = format!("{band:?} {:?}", self.screen);
        if let Some(bytes) = self.own.get(&key) {
            return bytes.clone();
        }
        let mut own = sink::make_for(Sink::Sixel, self.steps, self.run.session, &self.facts);
        own.screen(self.screen.0, self.screen.1, self.facts.cell_px);
        let mut alone = Vec::new();
        own.draw(&[], &[band], &mut self.files, &mut alone);
        let bytes = sixels(&alone)
            .into_iter()
            .next()
            .map(|(_, b)| b)
            .unwrap_or_default();
        self.own.insert(key, bytes.clone());
        bytes
    }

    /// Card `id` reaches the cache as the server writes it: its geometry
    /// last.
    fn arrive(&mut self, id: CardId) {
        let (hex, _) = self
            .run
            .charts
            .iter()
            .find(|(hex, _)| card_id(hex) == id)
            .unwrap();
        self.files.0.insert(id, read(&self.made, hex));
        let mut names: Vec<String> = std::fs::read_dir(&self.made)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.starts_with(hex) && *n != format!("{hex}.call.json"))
            .collect();
        names.sort_by_key(|n| *n == format!("{hex}.json"));
        for name in names {
            std::fs::copy(self.made.join(&name), self.cache.join(&name)).unwrap();
        }
    }
}

/// Each card's cells: as the live run's log names them, and as the replay's
/// server drew them.
type Cells = BTreeMap<CardId, ((u16, u16), Option<(u16, u16)>)>;

/// What a replay gives: what foot is sent, each card's cells, the painter's
/// own frames of each card, and the server's look.
struct Replayed {
    sent: Sent,
    cells: Cells,
    painted: BTreeMap<CardId, Painted>,
    look: tiles_mcp::card::Look,
}

/// `run`'s log through the pipe as `tiles run` sets it up on foot with
/// `motion`, over the cards the server drew for it.
fn replay(run: &'static Run, motion: Motion) -> Replayed {
    replay_ahead(run, motion, false).0
}

/// [`replay`], with pictures made ahead between frames where `ahead`; and
/// for each sixel sent, how many pictures the frame that sent it asked for.
fn replay_ahead(run: &'static Run, motion: Motion, ahead: bool) -> (Replayed, Vec<usize>) {
    let bytes = log(run);
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .unwrap();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    let dir = scratch(&format!("{}-{}", run.file, motion.name()));
    let env = server_env(run, motion, &facts, size);
    let look = recorded_look(&env);
    made(run, &env, &dir.join("made"));
    let cache = dir.join("session");
    std::fs::create_dir_all(cache.join("cards")).unwrap();
    let frames = motion.frames();
    let steps = frames.map_or(0, |(n, _)| u8::try_from(n).unwrap());
    let sink = sink::make_for(Sink::Sixel, steps, run.session, &facts);
    let (entrance, sink_steps) = sink::entrance(sink.as_ref(), frames);
    let mut pipe = Pipe::new(size, facts.clone(), sink, Harness::OpenCode.side_panel());
    pipe.scene.entrance(entrance, sink_steps);
    let mut lab = Lab {
        run,
        pipe,
        deck: Cards::new(CachePictures::new(&cache, run.session), &cache, run.session),
        facts,
        steps,
        screen: size,
        now: Duration::ZERO,
        made: dir.join("made").join("cards"),
        cache: cache.join("cards"),
        sent: Sent::new(),
        ahead,
        asked: Vec::new(),
        files: Files(BTreeMap::new()),
        own: BTreeMap::new(),
    };
    let mut cells = Cells::new();
    for (at, rec) in &recs {
        lab.run(*at);
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } if (rows, cols) != lab.screen => {
                lab.screen = (rows, cols);
                lab.pipe.resize(rows, cols, *at);
            }
            Rec::Card { id, cols, rows } => {
                let id = lab.live(id);
                lab.arrive(id);
                cells.insert(id, ((cols, rows), None));
            }
            Rec::Out(b) => {
                let effects = lab.pipe.feed(b, *at);
                lab.note(&effects.to_terminal, 0);
            }
            _ => {}
        }
    }
    lab.run(recs.last().unwrap().0 + Duration::from_secs(2));
    for (id, (_, drawn)) in &mut cells {
        *drawn = lab.deck.size(*id);
    }
    let _ = std::fs::remove_dir_all(&dir);
    (
        Replayed {
            sent: lab.sent,
            cells,
            painted: lab.files.0,
            look,
        },
        lab.asked,
    )
}

/// Each entrance one card played, by its sixels' bytes: from its first
/// sixel to the first that is the settled card, each picture as it changed,
/// named by the painter's frame it is (`UNNAMED` for none), `SETTLED` for
/// the settled card, in milliseconds from the first.
fn played(sent: &[(Duration, Vec<u8>, Option<u8>)]) -> Vec<(u64, u8)> {
    let Some((first, ..)) = sent.first() else {
        return Vec::new();
    };
    let mut out: Vec<(u64, u8)> = Vec::new();
    let mut last: Option<&[u8]> = None;
    for (at, bytes, name) in sent {
        let ms = u64::try_from(at.saturating_sub(*first).as_millis()).unwrap();
        if last == Some(bytes.as_slice()) {
            continue;
        }
        last = Some(bytes);
        let name = name.unwrap_or(UNNAMED);
        out.push((ms, name));
        if name == SETTLED {
            break;
        }
    }
    out
}

/// Each of `replayed`'s cards' painter frames shows what main's frame
/// shows, read from its pixels.
fn judged(replayed: &Replayed, motion: Motion) -> Vec<String> {
    let moments = mains_moments(motion.entrance().unwrap(), replayed.look.split);
    let px = frame_px(replayed.look.scale);
    replayed
        .painted
        .iter()
        .flat_map(|(card, painted)| {
            judge(&painted.frames, &moments, px)
                .into_iter()
                .map(move |f| format!("card {card:?}: {f}"))
        })
        .collect()
}

/// Main's frames for one card of `frames` engine frames 50 ms apart, from
/// its first showing (ADR-030): frame k at (k - 1) x 50 ms, the settled card
/// after the last moving frame has had its 50 ms; frame 0 never shows.
fn mains(frames: u16) -> Vec<(u64, u8)> {
    let moving = u8::try_from(frames - 2).unwrap();
    let mut out: Vec<(u64, u8)> = (1..=moving).map(|k| (u64::from(k - 1) * 50, k)).collect();
    out.push((u64::from(moving) * 50, SETTLED));
    out
}

#[test]
fn foots_live_run_plays_mains_entrance_on_the_cards_its_server_drew() {
    for motion in [Motion::On, Motion::Reduce] {
        let (frames, _) = motion.frames().unwrap();
        let replayed = replay(&AT_2X, motion);
        let sent = &replayed.sent;
        assert_eq!(
            replayed.painted.len(),
            AT_2X.charts.len(),
            "{}: the server drew every chart",
            motion.name()
        );
        let faults = judged(&replayed, motion);
        assert!(faults.is_empty(), "{}: {faults:#?}", motion.name());
        assert_eq!(
            sent.len(),
            AT_2X.charts.len(),
            "{}: every chart shows",
            motion.name()
        );
        for (hex, _) in AT_2X.charts {
            let card = sent.get(&card_id(hex)).unwrap();
            assert_eq!(
                played(card),
                mains(frames),
                "{}: card {hex}, its sixels from the first showing",
                motion.name()
            );
        }
    }
}

/// foot's live run on the cure, at 1x: the server is told the scale 1
/// `tiles run` proves, draws each card as many cells as the live run's did,
/// and its entrance plays as main's.
#[test]
fn foots_live_run_at_1x_plays_mains_entrance_on_the_cards_its_server_drew_at_scale_1() {
    for motion in [Motion::On, Motion::Reduce] {
        let (frames, _) = motion.frames().unwrap();
        let replayed = replay(&AT_1X, motion);
        let (sent, cells) = (&replayed.sent, &replayed.cells);
        assert_eq!(
            replayed.painted.len(),
            AT_1X.charts.len(),
            "{}: the server drew every chart",
            motion.name()
        );
        let faults = judged(&replayed, motion);
        assert!(faults.is_empty(), "{}: {faults:#?}", motion.name());
        assert_eq!(
            cells.len(),
            AT_1X.charts.len(),
            "{}: the live run's log names every chart's card",
            motion.name()
        );
        for (id, (live, drawn)) in cells {
            assert_eq!(
                *drawn,
                Some(*live),
                "{}: card {id:?} is drawn as many cells as the live run's server drew it",
                motion.name()
            );
        }
        assert_eq!(
            sent.len(),
            AT_1X.charts.len(),
            "{}: every chart shows",
            motion.name()
        );
        for (hex, _) in AT_1X.charts {
            let card = sent.get(&card_id(hex)).unwrap();
            assert_eq!(
                played(card),
                mains(frames),
                "{}: card {hex}, its sixels from the first showing",
                motion.name()
            );
        }
    }
}

/// foot's live run with its pictures made ahead between frames, as `tiles
/// run`'s loop makes them (ADR-114): every picture of the entrance, the
/// reveal's and the settled card's too, was made before its frame, on the
/// place and colour guessed for the card before it showed, so each step is
/// only a write; and foot is sent the very sixels, at the very times, that
/// it is sent where each is made in its own frame.
#[test]
fn foots_live_run_makes_every_picture_ahead_and_sends_the_same_sixels() {
    for motion in [Motion::On, Motion::Reduce] {
        let (with, asked) = replay_ahead(&AT_2X, motion, true);
        let without = replay(&AT_2X, motion);
        assert_eq!(
            with.sent,
            without.sent,
            "{}: the same sixels",
            motion.name()
        );
        assert!(!asked.is_empty(), "{}: a sixel is sent", motion.name());
        assert!(
            asked.iter().all(|n| *n == 0),
            "{}: pictures made in their frames: {asked:?}",
            motion.name()
        );
    }
}
