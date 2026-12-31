//! `card-relay`: the cards MCP servers save (`tiles_mcp::cache::Cache`) on
//! their way to the wrapper that draws them (`src/wrap/pictures.rs`,
//! `CachePictures`, which `tiles run` asks for new cards each frame).
//!
//! Servers save cards one file at a time, as a chart call does: the
//! picture, its entrance frames, the call, and the geometry last. A theme
//! switch draws a saved card again: its picture renamed over the old one,
//! its frames removed, its geometry written again. Some cards are this
//! session's, some another's. tear runs the scheduler, the clocks and the
//! file system: which save takes its next step, when the wrapper looks,
//! how coarse the file system's clock is (a nanosecond, 4 ms, 10 ms, a
//! whole second, two), and when the wall clock moves or is set back, as a
//! time server does. The wrapper's own clock only moves on.
//!
//! The wrapper must list each of this session's cards as new once, never
//! twice and never another session's; a card it lists can be drawn; a card
//! drawn again is told as drawn again and never as new; and once the
//! wrapper has looked for a while with nothing written, no card whose
//! geometry is in place is left unlisted, and no card drawn again untold,
//! of those the wrapper's gate is bound to list by then: a set back can
//! have the folder stamped with a time the gate has settled on, which it
//! lists at the look that finds the wall clock set back, and after it from
//! when a look finds the wall clock at or past that time.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{File, FileTimes};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Sent, Test, TestInfo, World, g};
use tiles_mcp::cache::Cache;

use crate::cover;
use crate::pictures::{CachePictures, Pictures as _, SET_BACK};

/// The host's name in the test.
const HOST: &str = "relay";
/// The wrapper's session, and another `tiles run`'s.
const OURS: u64 = 0x5e55_10a1;
const THEIRS: u64 = 0x5e55_10b2;
/// The file system clock's steps a trial may draw, in nanoseconds: ext4
/// and APFS keep nanoseconds, a coarse kernel clock moves in 4 ms, exFAT
/// in 10 ms, ext3 and HFS+ in whole seconds, FAT in two.
const STEPS_NS: [u64; 5] = [1, 4_000_000, 10_000_000, 1_000_000_000, 2_000_000_000];
/// The wall clock when a trial starts.
const WALL_START: Duration = Duration::from_hours(500_000);
/// How often the wrapper looks while it settles, and for how long: past
/// the longest the folder is listed under one time (2.1 s).
const FRAME: Duration = Duration::from_millis(16);
const SETTLE: Duration = Duration::from_millis(2500);
/// The longest tick, and the furthest the wall clock is set back or on.
const MAX_TICK: i64 = 3000;
const MAX_JUMP: i64 = 5000;
/// The shapes the pinned fault of this model needs, each required of a
/// share of the passing trials (tear's `cover`): a save stamped with the
/// wall clock set back, a card so saved told new, and a settle whose check
/// held a card of this session bound to be listed. Each share is about half
/// what the pull request's 300 trials from seed 1 reach (ADR-208).
const COVER: &[(&str, f64)] = &[
    ("stamped-set-back", 20.0),
    ("told-new-after-a-set-back", 5.0),
    ("settled-with-a-card", 15.0),
];

/// One file step of a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Put {
    /// The new card's picture, linked into place.
    Picture,
    /// Entrance frame `.0`.
    Frame(usize),
    /// The call, beside the card.
    Call,
    /// The geometry, written last.
    Geometry,
    /// A card drawn again: its picture renamed over the old one.
    Repicture,
    /// Its entrance frames removed.
    Unframe,
}

/// A save in progress.
#[derive(Clone, Debug)]
struct Save {
    id: String,
    ours: bool,
    frames: usize,
    /// Whether it draws a saved card again.
    again: bool,
    left: VecDeque<Put>,
}

/// One step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RelayAction {
    /// The trial's file system keeps times in steps of `STEPS_NS[step]`.
    Clock { step: usize },
    /// A server starts saving a new card with `frames` entrance frames,
    /// this session's or another's.
    Chart { ours: bool, frames: usize },
    /// A server starts drawing saved card `card` (by its order among the
    /// cards whose geometry is in place) again, as a theme switch does.
    Again { card: usize },
    /// Save `save` (of those in progress, in order) takes its next step.
    Put { save: usize },
    /// Both clocks move on `ms`.
    Tick { ms: u64 },
    /// The wall clock alone is set `ms` on, or back where negative.
    Jump { ms: i64 },
    /// The wrapper asks for new and redrawn cards.
    Look,
    /// The wrapper looks every frame for a while, with nothing written.
    Settle,
}

/// What a step led to.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RelayReply {
    /// Cards the wrapper was told are new.
    fresh: Vec<String>,
    /// Cards it was told were drawn again.
    redrawn: Vec<String>,
}

/// A card whose geometry is in place.
#[derive(Clone, Debug)]
struct Saved {
    ours: bool,
}

/// When the wrapper's gate (`Gate` in `src/wrap/pictures.rs`) is bound to
/// list a card of this session: at once at a look that finds the folder's
/// time other than the last look read it, or the wall clock set back, else
/// as below.
#[derive(Clone, Copy, Debug)]
enum Due {
    /// Once a look finds the wall clock at or past the folder's time: a set
    /// back can have stamped it with the time the gate has settled on.
    Waits,
    /// From the look that found it so.
    Now,
    /// Not bound until the folder is written again or a look finds the wall
    /// clock set back: it was stamped with the wall clock set back, and the
    /// next look did not find it set back.
    Unseen,
}

/// What the wrapper was told at one look.
#[derive(Default)]
struct Told {
    fresh: Vec<String>,
    redrawn: Vec<String>,
    /// Cards told new that it cannot draw.
    undrawable: Vec<String>,
}

/// The wrapper's reader on a thread of its own, as `tiles run` keeps it on
/// one. Each look reads the wall clock and the steady clock the trial gives.
struct Reader {
    ask: Option<mpsc::Sender<(SystemTime, Instant)>>,
    told: mpsc::Receiver<Told>,
    thread: Option<JoinHandle<()>>,
}

impl Reader {
    /// The reader of the cache at `dir`, started as the wrapper starts it,
    /// with the wall clock reading `wall` at `now`: what is in the cache now
    /// is known by this first listing.
    fn start(dir: PathBuf, wall: SystemTime, now: Instant) -> Result<Self, Failure> {
        let (ask, asks) = mpsc::channel::<(SystemTime, Instant)>();
        let (tell, told) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut pictures = CachePictures::new_at(&dir, OURS, wall, now);
            if tell.send(Told::default()).is_err() {
                return;
            }
            for (wall, now) in asks {
                let fresh = pictures.fresh_at(wall, now);
                let redrawn = pictures.redrawn();
                let undrawable = fresh
                    .iter()
                    .filter(|id| pictures.card(id).is_none())
                    .cloned()
                    .collect();
                let told = Told {
                    fresh,
                    redrawn,
                    undrawable,
                };
                if tell.send(told).is_err() {
                    return;
                }
            }
        });
        let reader = Self {
            ask: Some(ask),
            told,
            thread: Some(thread),
        };
        reader.answer()?;
        Ok(reader)
    }

    fn answer(&self) -> Result<Told, Failure> {
        self.told
            .recv()
            .map_err(|_| Failure::assert("no-crash", "the wrapper's reader ended"))
    }

    /// The wrapper looks once, with the wall clock reading `wall` at `now`
    /// on its steady clock.
    fn look(&self, wall: SystemTime, now: Instant) -> Result<Told, Failure> {
        if let Some(ask) = &self.ask {
            ask.send((wall, now))
                .map_err(|_| Failure::assert("no-crash", "the wrapper's reader ended"))?;
        }
        self.answer()
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.ask.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// One trial: the cache, the wrapper's reader, the saves and the clocks.
pub struct Relay {
    root: PathBuf,
    cache: Cache,
    pictures: Option<Reader>,
    /// The wrapper's steady clock at the trial's start.
    base: Instant,
    /// The steady clock since `base`.
    steady: Duration,
    /// The wall clock, which the file system stamps from.
    wall: Duration,
    /// The file system clock's step; none until the trial draws one.
    step_ns: Option<u64>,
    saves: Vec<Save>,
    cards: u32,
    /// Cards whose geometry is in place, in order.
    saved: BTreeMap<String, Saved>,
    order: Vec<String>,
    /// Cards the wrapper was told are new.
    listed: BTreeSet<String>,
    /// Cards a put stamped with the wall clock set back.
    set_back: BTreeSet<String>,
    /// This session's cards drawn again since they were listed, not yet
    /// told.
    untold: BTreeSet<String>,
    /// When the gate is bound to list each of this session's cards, as of
    /// its last geometry.
    due: BTreeMap<String, Due>,
    /// The wall clock and the steady clock as the wrapper last read them.
    looked: (Duration, Duration),
    /// The folder's time now, and as the wrapper's last look read it.
    folder: SystemTime,
    read: SystemTime,
    /// Whether a put since that look stamped the folder with the wall clock
    /// set back from what the look leads the gate to expect.
    put_back: bool,
    /// A small picture each save writes.
    png: Vec<u8>,
    /// What this step reached, as labels for tear's coverage report.
    labels: Vec<&'static str>,
}

/// A small real picture `w` by `h`.
fn picture(w: i32, h: i32) -> Result<Vec<u8>, Failure> {
    let rgba = [40u8, 90, 160, 255].repeat(usize::try_from(w * h).unwrap_or(0));
    tiles_engine::frame_png(&tiles_engine::Frame {
        width: w,
        height: h,
        rgba,
    })
    .ok_or_else(|| Failure::assert("open", "cannot make a picture"))
}

/// Sets `path`'s modified time to `at`, as the file system's clock would
/// have.
fn stamp(path: &Path, at: SystemTime) {
    if let Ok(file) = File::open(path) {
        let _ = file.set_times(FileTimes::new().set_modified(at));
    }
}

impl Relay {
    fn open(ctx: &HostCtx) -> Result<Self, Failure> {
        let root = PathBuf::from(&ctx.data_dir).join("relay");
        let _ = std::fs::remove_dir_all(&root);
        let cache = Cache::open(&root.join("cache"))
            .map_err(|e| Failure::assert("open", format!("cannot open the cache: {e}")))?;
        Ok(Self {
            root,
            cache,
            pictures: None,
            base: Instant::now(),
            steady: Duration::ZERO,
            wall: WALL_START,
            step_ns: None,
            saves: Vec::new(),
            cards: 0,
            saved: BTreeMap::new(),
            order: Vec::new(),
            listed: BTreeSet::new(),
            set_back: BTreeSet::new(),
            untold: BTreeSet::new(),
            due: BTreeMap::new(),
            looked: (WALL_START, Duration::ZERO),
            folder: SystemTime::UNIX_EPOCH,
            read: SystemTime::UNIX_EPOCH,
            put_back: false,
            png: picture(8, 20)?,
            labels: Vec::new(),
        })
    }

    fn cards_dir(&self) -> PathBuf {
        self.root.join("cache").join("cards")
    }

    /// The wall clock's time now.
    fn wall_now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + self.wall
    }

    /// How far the wall clock reads behind what the wrapper's last look
    /// leads its gate to expect.
    fn behind(&self) -> Duration {
        let (wall, steady) = self.looked;
        (wall + self.steady.saturating_sub(steady)).saturating_sub(self.wall)
    }

    /// The file system clock's time now: the wall clock, cut to its step.
    fn fs_now(&self) -> SystemTime {
        let step = u128::from(self.step_ns.unwrap_or(1).max(1));
        let ns = self.wall.as_nanos() / step * step;
        SystemTime::UNIX_EPOCH + Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
    }

    /// Starts the trial's clock: the wrapper starts, with a card of another
    /// session already in the cache.
    fn clock(&mut self, step: usize) -> Result<(), Failure> {
        let step_ns = *STEPS_NS
            .get(step)
            .ok_or_else(|| Failure::assert("clock", format!("no clock step {step}")))?;
        self.step_ns = Some(step_ns);
        let id = self.next_id();
        let mut save = Save {
            id,
            ours: false,
            frames: 0,
            again: false,
            left: [Put::Picture, Put::Call, Put::Geometry].into(),
        };
        while !save.left.is_empty() {
            self.put(&mut save)?;
        }
        self.base = Instant::now();
        let reader = Reader::start(self.root.join("cache"), self.wall_now(), self.base)?;
        self.pictures = Some(reader);
        self.read = self.folder;
        Ok(())
    }

    fn next_id(&mut self) -> String {
        self.cards += 1;
        format!("{:06x}", 0x00c0_0000 + self.cards)
    }

    /// Takes `save`'s next step, then stamps what changed with the file
    /// system clock.
    fn put(&mut self, save: &mut Save) -> Result<(), Failure> {
        let Some(put) = save.left.pop_front() else {
            return Ok(());
        };
        let id = save.id.clone();
        let failed = |e: tiles_mcp::failure::Failure| {
            Failure::assert("put", format!("{put:?} of {id}: {e}"))
        };
        let touched = match put {
            Put::Picture => {
                self.cache.add_card(&id, &self.png).map_err(failed)?;
                Some(self.cache.card_path(&id))
            }
            Put::Frame(n) => {
                let frames: Vec<Vec<u8>> = (0..=n).map(|_| self.png.clone()).collect();
                // As a save writes them: from the first, so those before
                // this one are written again, the same.
                self.cache.write_frames(&id, &frames).map_err(failed)?;
                Some(self.cache.frame_path(&id, n))
            }
            Put::Call => {
                self.cache
                    .write_call(&id, &json!({ "call": { "title": "t", "form": "column" } }))
                    .map_err(failed)?;
                Some(self.cache.call_path(&id))
            }
            Put::Geometry => {
                let session = if save.ours { OURS } else { THEIRS };
                let frames = if save.again { 0 } else { save.frames };
                self.cache
                    .write_meta(
                        &id,
                        &json!({
                            "cols": 4, "rows": 2, "title": "t",
                            "frames": frames, "frame_ms": 50,
                            "session": format!("{session:016x}"),
                            "theme": if save.again { "light" } else { "dark" },
                        }),
                    )
                    .map_err(failed)?;
                Some(self.cache.meta_path(&id))
            }
            Put::Repicture => {
                self.cache.write_card(&id, &self.png).map_err(failed)?;
                Some(self.cache.card_path(&id))
            }
            Put::Unframe => {
                self.cache.remove_frames(&id);
                None
            }
        };
        let at = self.fs_now();
        if let Some(path) = touched {
            stamp(&path, at);
        }
        stamp(&self.cards_dir(), at);
        self.folder = at;
        if self.behind() > SET_BACK {
            self.put_back = true;
            self.set_back.insert(id.clone());
            self.labels.push("stamped-set-back");
        }
        for due in self.due.values_mut() {
            if matches!(due, Due::Unseen) {
                *due = Due::Waits;
            }
        }
        if put == Put::Geometry {
            if save.ours {
                self.due.insert(id.clone(), Due::Waits);
            }
            let new = !self.saved.contains_key(&id);
            let redrawn = save.again && save.ours && self.listed.contains(&id);
            if new {
                self.order.push(id.clone());
            }
            self.saved.insert(id.clone(), Saved { ours: save.ours });
            if redrawn {
                self.untold.insert(id);
            }
        }
        Ok(())
    }

    /// The wrapper looks once, at both clocks' times now.
    fn look(&mut self, reply: &mut RelayReply) -> Result<(), Failure> {
        let now = self.base + self.steady;
        let Some(pictures) = self.pictures.as_ref() else {
            return Ok(());
        };
        let Told {
            fresh,
            redrawn,
            undrawable,
        } = pictures.look(self.wall_now(), now)?;
        let changed = self.folder != self.read;
        let jumped = self.behind() > SET_BACK;
        let unseen = self.put_back && !jumped;
        let reached = self.wall_now() >= self.folder;
        for due in self.due.values_mut() {
            *due = match *due {
                Due::Now => Due::Now,
                _ if changed || jumped => Due::Now,
                Due::Waits if unseen => Due::Unseen,
                Due::Waits if reached => Due::Now,
                other => other,
            };
        }
        self.looked = (self.wall, self.steady);
        self.read = self.folder;
        self.put_back = false;
        for id in &fresh {
            if !self.listed.insert(id.clone()) {
                return Err(Failure::assert(
                    "new-once",
                    format!("card {id} told new again"),
                ));
            }
            match self.saved.get(id) {
                Some(s) if s.ours => {}
                Some(_) => {
                    return Err(Failure::assert(
                        "only-this-session",
                        format!("card {id} of another session told new"),
                    ));
                }
                None => {
                    return Err(Failure::assert(
                        "new-once-whole",
                        format!("card {id} told new before its geometry is in place"),
                    ));
                }
            }
            if undrawable.contains(id) {
                return Err(Failure::assert(
                    "new-can-be-drawn",
                    format!("card {id} told new cannot be drawn"),
                ));
            }
        }
        for id in &redrawn {
            if fresh.contains(id) {
                return Err(Failure::assert(
                    "again-not-new",
                    format!("card {id} told new and drawn again at once"),
                ));
            }
            if !self.listed.contains(id) || !self.saved.get(id).is_some_and(|s| s.ours) {
                return Err(Failure::assert(
                    "again-only-listed",
                    format!("card {id} told drawn again, never told new"),
                ));
            }
            self.untold.remove(id);
        }
        reply.fresh.extend(fresh);
        reply.redrawn.extend(redrawn);
        Ok(())
    }

    fn tick(&mut self, by: Duration) {
        self.steady += by;
        self.wall += by;
    }

    fn act(&mut self, action: &RelayAction) -> Result<RelayReply, Failure> {
        let mut reply = RelayReply::default();
        self.labels.clear();
        match *action {
            RelayAction::Clock { step } => self.clock(step)?,
            RelayAction::Chart { ours, frames } => {
                let id = self.next_id();
                let mut left: VecDeque<Put> = [Put::Picture].into();
                left.extend((0..frames.min(2)).map(Put::Frame));
                left.extend([Put::Call, Put::Geometry]);
                self.saves.push(Save {
                    id,
                    ours,
                    frames: frames.min(2),
                    again: false,
                    left,
                });
            }
            RelayAction::Again { card } => {
                let busy: BTreeSet<&str> = self.saves.iter().map(|s| s.id.as_str()).collect();
                let free: Vec<&String> = self
                    .order
                    .iter()
                    .filter(|id| !busy.contains(id.as_str()))
                    .collect();
                if let Some(id) = free.get(card % free.len().max(1)) {
                    let ours = self.saved[*id].ours;
                    self.saves.push(Save {
                        id: (*id).clone(),
                        ours,
                        frames: 0,
                        again: true,
                        left: [Put::Repicture, Put::Unframe, Put::Geometry].into(),
                    });
                }
            }
            RelayAction::Put { save } => {
                if !self.saves.is_empty() {
                    let at = save % self.saves.len();
                    let mut s = self.saves.remove(at);
                    self.put(&mut s)?;
                    if !s.left.is_empty() {
                        self.saves.insert(at, s);
                    }
                }
            }
            RelayAction::Tick { ms } => self.tick(Duration::from_millis(ms)),
            RelayAction::Jump { ms } => {
                let by = Duration::from_millis(ms.unsigned_abs());
                self.wall = if ms < 0 {
                    self.wall.saturating_sub(by)
                } else {
                    self.wall + by
                };
            }
            RelayAction::Look => self.look(&mut reply)?,
            RelayAction::Settle => {
                let mut waited = Duration::ZERO;
                while waited < SETTLE {
                    self.tick(FRAME);
                    waited += FRAME;
                    self.look(&mut reply)?;
                }
                self.settled()?;
                // Only a settle whose check had a card of this session to
                // hold to: one in place, bound to be listed by now.
                if self
                    .saved
                    .iter()
                    .any(|(id, s)| s.ours && matches!(self.due.get(id), Some(Due::Now)))
                {
                    self.labels.push("settled-with-a-card");
                }
            }
        }
        if reply.fresh.iter().any(|id| self.set_back.contains(id)) {
            self.labels.push("told-new-after-a-set-back");
        }
        Ok(reply)
    }

    /// After a quiet while: no card of this session whose geometry is in
    /// place is unlisted, and none drawn again is untold, of those the gate
    /// is bound to list by now, the wall clock set back or not.
    fn settled(&self) -> Result<(), Failure> {
        let bound = |id: &String| matches!(self.due.get(id), Some(Due::Now));
        let unlisted: Vec<&String> = self
            .saved
            .iter()
            .filter(|(id, s)| s.ours && !self.listed.contains(*id) && bound(id))
            .map(|(id, _)| id)
            .collect();
        if !unlisted.is_empty() {
            return Err(Failure::assert(
                "none-lost",
                format!("cards {unlisted:?} are in place and never told new"),
            ));
        }
        let untold: Vec<&String> = self.untold.iter().filter(|id| bound(id)).collect();
        if !untold.is_empty() {
            return Err(Failure::assert(
                "again-told",
                format!("cards {untold:?} were drawn again and never told"),
            ));
        }
        Ok(())
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// The cache and the wrapper's reader, opened fresh for each trial.
pub struct RelayHost;

impl Host for RelayHost {
    type App = Relay;
    type Action = RelayAction;
    type Reply = RelayReply;
    type Snap = Value;

    fn open(&self, ctx: &HostCtx) -> Result<Relay, Failure> {
        Relay::open(ctx)
    }

    fn act(
        &self,
        app: &mut Relay,
        action: RelayAction,
        _ctx: &HostCtx,
    ) -> Result<RelayReply, Failure> {
        app.act(&action)
    }

    fn observe(&self, app: &Relay, _ctx: &HostCtx) -> Option<Value> {
        let saves: Vec<String> = app
            .saves
            .iter()
            .map(|s| format!("{} {:?}", s.id, s.left))
            .collect();
        Some(json!({
            "steadyMs": app.steady.as_millis(),
            "wallMs": app.wall.saturating_sub(WALL_START).as_millis(),
            "stepNs": app.step_ns,
            "saves": saves,
            "saved": app.order,
            "listed": app.listed,
            "untold": app.untold,
        }))
    }
}

/// The test.
pub struct RelayTest;

impl Test for RelayTest {
    type State = ();
    type Action = RelayAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "card-relay".to_owned(),
            description: Some(
                "cards saved a file at a time, read by the wrapper under coarse and moving clocks"
                    .to_owned(),
            ),
            max_steps: Some(40),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            concurrency: None,
            allow_pending: None,
            processes: None,
            cover: Some(cover(COVER)),
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, RelayHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<RelayAction>> {
        let app = w.app::<Relay>(HOST);
        if app.step_ns.is_none() {
            return vec![Choice::generated(
                "clock",
                g::object([
                    ("kind", g::constant("clock")),
                    (
                        "step",
                        g::int(0, i64::try_from(STEPS_NS.len() - 1).unwrap_or(0)),
                    ),
                ]),
            )];
        }
        let mut choices = vec![
            Choice::generated(
                "chart",
                g::object([
                    ("kind", g::constant("chart")),
                    ("ours", g::boolean()),
                    ("frames", g::int(0, 2)),
                ]),
            )
            .weight(3),
            Choice::generated(
                "tick",
                g::object([("kind", g::constant("tick")), ("ms", g::int(1, MAX_TICK))]),
            )
            .weight(2),
            Choice::generated(
                "jump",
                g::object([
                    ("kind", g::constant("jump")),
                    ("ms", g::int(-MAX_JUMP, MAX_JUMP)),
                ]),
            ),
            Choice::exact(RelayAction::Look).weight(3),
            Choice::exact(RelayAction::Settle),
        ];
        if !app.order.is_empty() {
            choices.push(Choice::generated(
                "again",
                g::object([("kind", g::constant("again")), ("card", g::int(0, 7))]),
            ));
        }
        if !app.saves.is_empty() {
            choices.push(
                Choice::generated(
                    "put",
                    g::object([("kind", g::constant("put")), ("save", g::int(0, 3))]),
                )
                .weight(6),
            );
        }
        choices
    }

    fn act(&self, w: &mut World<'_, ()>, action: RelayAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }

    fn reply(&self, _w: &mut World<'_, ()>, _sent: &Sent, _reply: Value) -> Result<(), Failure> {
        Ok(())
    }

    /// The facts are held in the host's step; the check only reports what
    /// the step reached.
    fn check(&self, w: &World<'_, ()>) -> Result<(), Failure> {
        for tag in &w.app::<Relay>(HOST).labels {
            w.collect(*tag);
        }
        Ok(())
    }
}
