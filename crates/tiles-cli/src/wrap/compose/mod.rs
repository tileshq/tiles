//! The invisible screen: the harness draws on a screen only Tiles sees, and
//! the terminal receives finished frames, cards included. Every session in
//! a terminal runs on it; [`route`] picks only the sink.
//!
//! No byte of the harness's reaches the terminal: [`Pipe`] builds every one.
//! This file is the part that cannot be pure: the pseudo-terminal, the
//! threads, the clock and the way out.

pub mod art;
pub mod guard;
pub mod input;
pub mod life;
pub mod refit;

use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};
use tiles_term::compose::facts::{Facts, QUERIES};
use tiles_term::compose::log::Writer;
use tiles_term::compose::pipe::{Deck, Job, Made, Pipe};
use tiles_term::compose::route::{Choice, Sink, route};
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::types::{CardId, Rec};
use tiles_term::detect::{Detected, Replies, Route, Terminal};

use self::art::Cards;
use self::guard::Guard;
use self::input::Input;
use self::life::{CellSize, Told};
use self::refit::Refit;
use super::job;
use super::pictures::CachePictures;
use super::{
    Launch, Motion, RawGuard, Session, note_size, open_trace, read_keys, size, winsize_cell_px,
};
use crate::harness::Harness;

/// Most bytes of the answers read.
const MAX_REPLY: usize = 4096;
/// Most reply bytes waiting for the harness to read them.
const MAX_PENDING: usize = 64 * 1024;
/// Chunks of harness output waiting for the loop.
const BACKLOG: usize = 256;
/// Longest one batch of output is taken in before a frame.
const BATCH: Duration = Duration::from_millis(8);
/// How long a harness's last output is waited for once it has exited.
const LAST_WORDS: Duration = Duration::from_millis(150);
/// How long a harness has to exit once its terminal is gone.
const GRACE: Duration = Duration::from_millis(250);

/// How a composed run draws.
#[derive(Debug, Clone)]
pub struct Composed {
    facts: Facts,
    sink: Sink,
    /// What is known of the cell's size.
    cell: CellSize,
    /// Whether a card stands whole where its block will, its rows laid ahead
    /// of the typed ones (ADR-238), from the block's first row (ADR-246).
    ahead: bool,
    /// The harness stops at a second Escape only, as `OpenCode`.
    twice: bool,
    /// The terminal, and its first round of answers, which with a cell
    /// answered late prove the display's scale ([`Composed::late_scale`]).
    terminal: Terminal,
    first: Replies,
    /// The first round proved the scale, so the server has it from its start.
    proven: bool,
    /// The scale the server draws at, where the terminal gives its cell in
    /// CSS pixels (VS Code), so that a cell it answers late is read at it.
    css_scale: Option<f32>,
    /// Why cards in the chat stay still under the pointer; `None` where
    /// they show the value under it (ADR-173).
    hover_off: Option<String>,
}

impl Composed {
    /// Whether each card is drawn as text, in a terminal that shows no
    /// picture.
    #[must_use]
    pub fn as_text(&self) -> bool {
        self.sink == Sink::Text
    }

    /// Whether a card in the chat can take a click here: hover is on, so its
    /// Copy and Download pill may show over its title (ADR-247).
    #[must_use]
    pub fn buttons(&self) -> bool {
        self.hover_off.is_none()
    }

    /// The display's scale, a whole number, that the first round's answers
    /// prove with the terminal's late answer `reply` to `CSI 16 t`, in a
    /// window of `window` px a cell ([`tiles_term::detect::scale`]); `None`
    /// where they prove none, and where the server has one from its start:
    /// the first round's, or the person's `TILES_SCALE`.
    fn late_scale(&self, reply: (u16, u16), window: Option<(u16, u16)>) -> Option<u8> {
        if self.proven || std::env::var_os("TILES_SCALE").is_some() {
            return None;
        }
        let replies = Replies {
            cell_px: Some(reply),
            ..self.first.clone()
        };
        let (scale, _) = tiles_term::detect::scale(self.terminal, Some(&replies), window)?;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A whole 1 to 4.
        let scale = scale as u8;
        Some(scale)
    }

    /// The cell the server is told of when the terminal answers `reply` to
    /// `CSI 16 t` after its start, in a window of `window` px a cell: the
    /// cell drawn for ([`input::drawn_cell`]), and the scale `told` before,
    /// else the one it proves. The scale is worked out once, as the first
    /// round's is: kitty's font size, which proves it with the cell, is the
    /// one it started with, not one zoomed to since.
    fn late(&self, reply: (u16, u16), window: Option<(u16, u16)>, told: Option<u8>) -> CellSize {
        let (w, h) = match self.css_scale {
            Some(scale) => tiles_term::detect::cell_px(self.terminal, Some(reply), window, scale)
                .map_or(reply, |(c, _)| c),
            None => input::drawn_cell(reply, window),
        };
        CellSize::Late(w, h, told.or_else(|| self.late_scale(reply, window)))
    }

    /// The entrance's frames drawn to each of main's on this terminal: 3
    /// for 60 fps where it keeps up, else 1 (ADR-104).
    #[must_use]
    pub fn split(&self) -> u8 {
        sink::split(self.sink, &self.facts)
    }
}

/// How the run is composed: by the sink [`route`] takes for the harness in
/// the terminal that answered `replies`. Only a terminal shown pictures is
/// asked the second round of questions: others may print them. Keys typed
/// while it answers are kept in `session` with the first round's: an
/// answer the first round's wait cut is read again with this round's, so
/// its rest, there, makes it whole. Why a terminal is drawn as text goes
/// to the trace only.
pub fn choose(
    session: &mut Session,
    harness: Harness,
    detected: &Detected,
    replies: Option<&Replies>,
) -> Composed {
    let mut facts = known(replies);
    // The person's own size, or the first round's, is in the server's
    // environment already.
    let given =
        std::env::var_os("TILES_CELL_PX").is_some() || replies.is_some_and(|r| r.cell_px.is_some());
    let cell = if given {
        CellSize::Given
    } else {
        CellSize::Asked(false)
    };
    let mut late = None;
    let mut choice = route(harness.name(), detected, &facts);
    if matches!(choice, Choice::Compose(_)) {
        // Where the router says only: a terminal Tiles does not know is
        // asked nothing main does not ask it.
        let second = tiles_term::compose::route::ask(harness.name(), detected, replies);
        let answers = if second.is_some() {
            ask(&mut facts, replies)
        } else {
            Vec::new()
        };
        session.kept.read(&answers, tiles_term::detect::Wait::Live);
        if let (false, Some(answer)) = (given, input::cell_of(&answers)) {
            facts.cell_px = Some(answer);
            late = Some(answer);
        }
        choice = route(harness.name(), detected, &facts);
    }
    if let Choice::Text(why) = choice
        && let Some(mut file) = super::trace_file()
    {
        let _ = writeln!(file, "compose: as text, {why}");
    }
    facts.source_rect = tiles_term::compose::route::source_rect(detected);
    let mut composed = Composed {
        facts,
        sink: choice.sink(),
        cell,
        ahead: ahead_of(std::env::var("TILES_COMPOSE_EARLY").ok().as_deref()),
        twice: harness == Harness::OpenCode,
        terminal: detected.terminal,
        first: replies.cloned().unwrap_or_default(),
        proven: tiles_term::detect::scale(detected.terminal, replies, winsize_cell_px()).is_some(),
        css_scale: (detected.terminal == Terminal::Vscode).then(|| {
            let env = |k: &str| std::env::var(k).ok();
            crate::run::scale(
                replies,
                &env,
                detected.terminal,
                winsize_cell_px(),
                crate::displays::scale,
            )
            .map_or_else(|| tiles_mcp::look_from_env(&env).scale, |(s, _)| s)
        }),
        hover_off: crate::hover::off_because(
            detected.terminal,
            detected.multiplexer,
            choice.sink(),
            &|k| std::env::var(k).ok(),
        ),
    };
    if let Some(answer) = late {
        composed.cell = composed.late(answer, winsize_cell_px(), None);
    }
    composed
}

/// What the run needs beyond the terminal.
#[derive(Debug, Clone, Copy)]
pub struct Run<'a> {
    /// What is started.
    pub launch: &'a Launch,
    /// The route detected, for the trace and the hand-over.
    pub route: Route,
    /// The session's token, the panel and, for the hand-over, main's motion.
    pub motion: Motion,
    /// The card cache.
    pub cache: &'a std::path::Path,
    /// One card's entrance frames and the milliseconds between two; `None`
    /// when motion is off.
    pub frames: Option<(u16, u16)>,
    /// The server draws `split` frames to each of those: 3 for 60 fps
    /// (ADR-104), else 1.
    pub split: u8,
}

/// Whether cards stand whole where their blocks will, their rows laid ahead
/// (ADR-238), as `TILES_COMPOSE_EARLY` says: 0 holds every block to its
/// last row instead, to enter whole there, as before; anything else, unset
/// too, is the default. A block whose place can not be made ahead is held
/// to its last row either way: no card grows row by row.
fn ahead_of(value: Option<&str>) -> bool {
    value != Some("0")
}

/// What `tiles run <first>` does when Tiles started it as the invisible
/// screen's guard.
#[must_use]
pub fn helper(first: &str, rest: &[String]) -> Option<ExitCode> {
    match first {
        guard::ARG => Some(guard::main(rest)),
        _ => None,
    }
}

enum Event {
    Output(Vec<u8>),
    Resize,
    /// Keys wait in their own channel.
    Keys,
    /// A card was drawn again.
    Drawn,
    /// The harness closed its terminal.
    Closed,
    /// The harness exited, with its code.
    Exited(i32),
    /// The harness stopped itself (Ctrl-Z).
    Stopped,
    Signal(i32),
    /// The maker made a picture (ADR-144).
    Made(Made),
    /// The hover thread laid a card out or drew a bubble (ADR-173).
    Hover(crate::hover::Done),
}

/// Asks the terminal the second round and reads its answers into `facts`,
/// one byte at a time up to the device attributes reply, so later keys stay
/// unread. Every byte read, keys typed meanwhile among them.
fn ask(facts: &mut Facts, replies: Option<&Replies>) -> Vec<u8> {
    let mut answers = Vec::new();
    // A terminal that did not finish the first round is not asked again.
    if replies.is_none_or(|r| !r.complete) {
        return answers;
    }
    let mut out = io::stdout();
    if out
        .write_all(QUERIES.as_bytes())
        .and_then(|()| out.flush())
        .is_err()
    {
        return answers;
    }
    let start = Instant::now();
    let input = rustix::stdio::stdin();
    let mut byte = [0u8; 1];
    while answers.len() < MAX_REPLY {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let Some(left) = super::QUERY_WAIT.checked_sub(start.elapsed()) else {
            break;
        };
        let Ok(left) = Timespec::try_from(left) else {
            break;
        };
        match poll(
            &mut [PollFd::from_borrowed_fd(input, PollFlags::IN)],
            Some(&left),
        ) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        match rustix::io::read(input, &mut byte) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        answers.push(byte[0]);
        // Every answer ends in one of these.
        if matches!(byte[0], b'a'..=b'z' | b'A'..=b'Z' | b'\\' | 0x07) && facts.read(&answers) {
            break;
        }
    }
    answers
}

/// What the first round of questions told, the background included: a
/// terminal Tiles does not know is asked no second round, so its agent is
/// answered from this one.
fn known(replies: Option<&Replies>) -> Facts {
    let mut facts = replies.map(Facts::from_replies).unwrap_or_default();
    facts.cell_px = facts.cell_px.or_else(winsize_cell_px);
    facts
}

/// The replay log, written only when `TILES_COMPOSE_RECORD` names a file
/// that is not there yet. It holds the conversation, so only its owner may
/// read it.
#[derive(Clone)]
struct Recorder(
    Option<Arc<Mutex<Writer<std::fs::File>>>>,
    Instant,
    /// Why nothing is recorded though it was asked for.
    Option<String>,
);

impl Recorder {
    fn open() -> Self {
        use std::os::unix::fs::OpenOptionsExt as _;
        let mut why = None;
        let file = std::env::var_os("TILES_COMPOSE_RECORD").and_then(|path| {
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(path)
                .and_then(Writer::new)
                .map_err(|e| why = Some(e.to_string()))
                .ok()
        });
        Self(file.map(|l| Arc::new(Mutex::new(l))), Instant::now(), why)
    }

    fn write(&self, rec: &Rec<'_>) {
        if let Some(log) = &self.0
            && let Ok(mut log) = log.lock()
        {
            let micros = u64::try_from(self.1.elapsed().as_micros()).unwrap_or(u64::MAX);
            let _ = log.write(micros, rec);
        }
    }
}

/// Puts the terminal back however the loop ends, a panic included.
struct Screen<'a> {
    pipe: Pipe,
    out: io::StdoutLock<'a>,
    raw: Option<RawGuard>,
    guard: Option<Guard>,
}

impl Screen<'_> {
    fn write(&mut self, bytes: &[u8]) -> bool {
        in_slices(&mut self.out, bytes, &mut || true)
    }
}

/// Most bytes written to the terminal in one piece.
const SLICE: usize = 8 * 1024;

/// Writes `bytes` a slice at a time, calling `between` after each but the
/// last; `false` when a write fails or `between` says to stop.
fn in_slices(out: &mut impl Write, bytes: &[u8], between: &mut dyn FnMut() -> bool) -> bool {
    let mut slices = bytes.chunks(SLICE).peekable();
    while let Some(slice) = slices.next() {
        if out.write_all(slice).and_then(|()| out.flush()).is_err() {
            return false;
        }
        if slices.peek().is_some() && !between() {
            return false;
        }
    }
    true
}

impl Screen<'_> {
    /// Gives the terminal to the shell until the person comes back, and
    /// takes it again then; the signal the session is told to end by
    /// meanwhile, if one is, and then the terminal stays the shell's.
    fn stop(&mut self) -> Option<i32> {
        let bytes = self.pipe.suspend();
        self.write(&bytes);
        drop(self.raw.take());
        let _ = job::stop();
        // Continued in the background (`bg`, or the HUP and CONT a shell
        // sends its stopped jobs as its terminal goes): the terminal is
        // another group's, and setting it would stop Tiles again, maybe
        // for good. Until `fg` gives it back, or the end comes.
        while super::ours() == Some(false) && life::ending().is_none() {
            std::thread::sleep(super::READ_AGAIN);
        }
        if let Some(signal) = life::ending() {
            return Some(signal);
        }
        self.raw = Some(RawGuard::enter());
        let bytes = self.pipe.resume();
        self.write(&bytes);
        None
    }
}

impl Drop for Screen<'_> {
    fn drop(&mut self) {
        // A terminal another group has (a shell that took it back as it
        // ends) is neither written nor set: either would stop Tiles, maybe
        // for good. The guard, not told, puts back lines still raw.
        if super::ours() == Some(false) {
            if let Some(raw) = self.raw.take() {
                raw.disarm();
            }
            return;
        }
        let bytes = self.pipe.leave();
        life::give_back(
            &mut self.out,
            &bytes,
            self.raw.take(),
            self.guard.take().map(|guard| move || guard.clean()),
            life::taken,
        );
    }
}

/// One writer for the agent's input, so a reply never lands inside a key.
struct ToAgent {
    tx: mpsc::Sender<(Vec<u8>, bool)>,
    pending: Arc<AtomicUsize>,
}

impl ToAgent {
    fn start(pty: std::os::fd::OwnedFd, recorder: Recorder) -> Self {
        let (tx, rx) = mpsc::channel::<(Vec<u8>, bool)>();
        let pending = Arc::new(AtomicUsize::new(0));
        let left = Arc::clone(&pending);
        std::thread::spawn(move || {
            let mut pty = std::fs::File::from(pty);
            for (bytes, reply) in rx {
                recorder.write(&Rec::In(&bytes));
                let wrote = pty.write_all(&bytes);
                if reply {
                    left.fetch_sub(bytes.len(), Ordering::SeqCst);
                }
                if wrote.is_err() {
                    break;
                }
            }
        });
        Self { tx, pending }
    }

    fn key(&self, bytes: Vec<u8>) -> bool {
        self.tx.send((bytes, false)).is_ok()
    }

    /// Queues a reply, unless the agent is not reading them.
    fn reply(&self, bytes: Vec<u8>) -> bool {
        let n = bytes.len();
        if n == 0 {
            return true;
        }
        if self.pending.fetch_add(n, Ordering::SeqCst) + n > MAX_PENDING {
            self.pending.fetch_sub(n, Ordering::SeqCst);
            return false;
        }
        self.tx.send((bytes, true)).is_ok()
    }
}

/// Reads the pseudo-terminal, is told when the terminal changes size, waits
/// for the agent and for signals, each into `tx`.
fn watch(
    pty: &pty_process::blocking::Pty,
    child: &std::process::Child,
    tx: &mpsc::SyncSender<Event>,
) -> io::Result<()> {
    let reader = pty.as_fd().try_clone_to_owned()?;
    let out = tx.clone();
    std::thread::spawn(move || {
        let mut from = std::fs::File::from(reader);
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match from.read(&mut buf) {
                Ok(0) | Err(_) => {
                    let _ = out.send(Event::Closed);
                    break;
                }
                Ok(n) => {
                    if out.send(Event::Output(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let exited = tx.clone();
    let pid = Pid::from_child(child);
    std::thread::spawn(move || {
        let code = job::follow(pid, |_| {
            let _ = exited.send(Event::Stopped);
        });
        let _ = exited.send(Event::Exited(code));
    });
    let told = tx.clone();
    life::watch(move |what| {
        let event = match what {
            Told::Resize => Event::Resize,
            Told::Quit(signal) => Event::Signal(signal),
        };
        told.send(event).is_ok()
    })
}

/// Runs the harness on a screen of its own and returns its exit code.
///
/// # Errors
///
/// When the harness cannot start, or its pseudo-terminal cannot be read.
#[allow(clippy::too_many_lines)] // One loop, read in one go.
pub fn run(
    session: Session,
    standby: job::Held,
    composed: &Composed,
    run: &Run<'_>,
) -> io::Result<i32> {
    let (raw, kept) = session.into_parts();
    let Run {
        launch,
        route,
        motion,
        cache,
        frames,
        split,
    } = *run;
    // Every frame the server drew: main's, and at 60 fps two between each
    // two of them (ADR-104).
    let frames = frames.map(|(n, ms)| (sink::drawn(n, split), ms));
    let mut at = life::fit(size());
    // Before the harness starts, so every card it makes counts as this run's.
    let mut cards = Cards::new(
        CachePictures::new(cache, motion.session).for_text(composed.as_text()),
        cache,
        motion.session,
    );
    // The harness first: its job leader has stood by since the terminal
    // was asked, and it starts while the guard does.
    let (pty, child) = standby.launch(launch, at, !kept.is_empty()).map_err(|e| {
        io::Error::other(format!(
            "cannot start {}: {e}",
            tiles_term::sanitize::line(&launch.program, 80)
        ))
    })?;
    // Nothing is set on the terminal before it stands.
    let scroll_off = composed.facts.alternate_scroll == Some(false);
    let guard = raw.0.as_ref().and_then(|t| Guard::start(t, scroll_off));
    let recorder = Recorder::open();
    recorder.write(&Rec::Facts(&composed.facts.to_json()));
    recorder.write(&Rec::Resize {
        rows: at.0,
        cols: at.1,
    });
    let to_agent = ToAgent::start(pty.as_fd().try_clone_to_owned()?, recorder.clone());
    let (tx, rx) = mpsc::sync_channel(BACKLOG);
    let keys = keys(&tx);
    let agent = Pid::from_child(&child);
    watch(&pty, &child, &tx)?;
    let began = window_of(at);
    let mut window = refit::Clock::new(began);
    let mut drawer = {
        let woke = tx.clone();
        Refit::start(cache.to_path_buf(), move || {
            let _ = woke.try_send(Event::Drawn);
        })
    };
    let maker = maker(tx.clone());
    let mut hover = composed.hover_off.is_none().then(|| {
        let woke = tx.clone();
        crate::hover::Hover::start(
            cache,
            std::env::var_os("TILES_TRACE").is_some(),
            move |done| woke.send(Event::Hover(done)).is_ok(),
        )
    });
    drop(tx);
    let mut cell = composed.cell;
    // The person's own size stands, whatever the window does.
    let own_cell = std::env::var_os("TILES_CELL_PX").is_some();
    let mut cell_window = winsize_cell_px();
    note(run, at, cell);
    let mut trace = open_trace(&motion, route, at);
    if let (Some(file), Some(why)) = (&mut trace, &recorder.2) {
        let _ = writeln!(
            file,
            "compose: not recorded, {}",
            tiles_term::sanitize::line(why, 200)
        );
    }
    let steps = frames.map_or(0, |(n, _)| u8::try_from(n).unwrap_or(u8::MAX));
    let sink = sink::make_paced(composed.sink, steps, split, motion.session, &composed.facts);
    if let Some(file) = &mut trace {
        let _ = writeln!(file, "compose: drawn by the {} sink", sink.name());
        // The text sink plays no frame, so it says nothing of an entrance.
        if let Some((n, ms)) = frames.filter(|_| sink.name() != "text") {
            let fps = if split > 1 { 60 } else { 20 };
            let _ = writeln!(
                file,
                "compose: entrance {n} frames, {:.1} ms apart ({fps} fps)",
                f64::from(ms) / f64::from(split.max(1))
            );
        }
    }
    if let Some(file) = &mut trace {
        let _ = match &composed.hover_off {
            None => writeln!(file, "hover: on"),
            Some(why) => writeln!(file, "hover: off because {why}"),
        };
    }
    let (entrance, sink_steps) = sink::entrance(sink.as_ref(), frames);
    let mut screen = Screen {
        pipe: Pipe::new(at, composed.facts.clone(), sink, motion.panel),
        out: io::stdout().lock(),
        guard,
        raw: Some(raw),
    };
    // Before the first byte there is anything to undo.
    if let Some(guard) = &mut screen.guard {
        guard.stands();
    }
    // Tiles' own mouse asks motion and focus too, before it is first taken.
    screen.pipe.router.ledger.hover(hover.is_some());
    let mut input = if composed.twice {
        Input::twice()
    } else {
        Input::default()
    };
    // The keys typed while the first round was answered, then the second's.
    let early = input.take(&kept, &mut screen.pipe, Duration::ZERO);
    if !early.is_empty() {
        to_agent.key(early);
    }
    screen.pipe.scene.entrance(entrance, sink_steps);
    screen.pipe.scene.paced(split);
    // The maker makes the pictures, and the agent's text waits for none; a
    // frame makes one only for a card that has waited one make of its own,
    // unless the maker has begun that very picture (ADR-144).
    screen.pipe.owing(maker.is_some());
    screen.pipe.scene.early(When::Never);
    screen.pipe.scene.ahead_cards(composed.ahead);
    screen.pipe.scene.reading_order(true);
    let enter = screen.pipe.enter();
    screen.write(&enter);
    let mut known = std::collections::HashSet::new();
    // For the hand-over's test only, in no optimised build: the harness asks
    // for a failure by ENQ.
    let made = cfg!(debug_assertions) && std::env::var_os("TILES_COMPOSE_FAIL").is_some();
    let started = Instant::now();
    let mut code = None;
    let mut until: Option<Instant> = None;
    let mut closed = false;
    let mut over: Option<GiveUp> = None;
    let mut stopping: Option<Instant> = None;
    // The maker is making a picture.
    let mut busy = false;
    // When the cache is next looked at for a card made while the agent
    // writes nothing (ADR-238).
    let mut next_look = composed.ahead.then_some(Duration::ZERO);
    'run: loop {
        let wake = screen
            .pipe
            .due()
            .map(|d| d.saturating_sub(started.elapsed()));
        // A picture on its way goes at once, between two frames.
        let wake = if screen.pipe.sending() {
            Some(Duration::ZERO)
        } else {
            wake
        };
        let left = until
            .into_iter()
            .chain(stopping)
            .min()
            .map(|u| u.saturating_duration_since(Instant::now()));
        let asking = (cell == CellSize::Asked(false)).then_some(life::ASK_AGAIN);
        let cut = input
            .due()
            .into_iter()
            .chain(asking)
            .chain(window.due())
            .chain(screen.pipe.router.due())
            .chain(next_look)
            .chain(
                hover
                    .as_ref()
                    .and_then(|h| h.due().into_iter().chain(h.buttons_due()).min())
                    .map(|end| started.elapsed() + end.saturating_duration_since(Instant::now())),
            )
            .min()
            .map(|d| d.saturating_sub(started.elapsed()));
        let event = match wake.into_iter().chain(left).chain(cut).min() {
            Some(wait) => match rx.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            },
            None => match rx.recv() {
                Ok(e) => Some(e),
                Err(_) => break,
            },
        };
        let batch = Instant::now();
        let mut sized = false;
        let mut next = event;
        while let Some(event) = next {
            let now = started.elapsed();
            let show = Some((
                &mut screen.out as &mut dyn Write,
                &mut cards as &mut dyn Deck,
            ));
            if !typed(
                &keys,
                &mut input,
                &mut screen.pipe,
                &mut |b| to_agent.key(b),
                now,
                show,
            ) {
                break 'run;
            }
            match event {
                Event::Output(chunk) => {
                    recorder.write(&Rec::Out(&chunk));
                    let effects = screen.pipe.feed(&chunk, now);
                    if !to_agent.reply(effects.to_agent) {
                        screen.pipe.router.drop_named("replies past 64 KB");
                    }
                    if !screen.write(&effects.to_terminal) {
                        break 'run;
                    }
                    if screen.pipe.failed() {
                        over = Some(GiveUp::Model);
                        break 'run;
                    }
                    if made && chunk.contains(&0x05) {
                        over = Some(GiveUp::Asked);
                        break 'run;
                    }
                    if effects.redraw {
                        life::nudge(&pty, at);
                    }
                }
                // The size is read below.
                Event::Resize => sized = true,
                Event::Keys | Event::Drawn => {}
                Event::Closed => {
                    closed = true;
                    until.get_or_insert(Instant::now() + GRACE);
                }
                Event::Exited(c) => {
                    code = Some(c);
                    until = Some(Instant::now() + LAST_WORDS);
                }
                // What it wrote before it stopped may still be on its way.
                Event::Stopped => stopping = Some(Instant::now() + LAST_WORDS),
                Event::Signal(s) => {
                    code = Some(job::signal_code(s));
                    break 'run;
                }
                Event::Made(made) => {
                    busy = false;
                    screen.pipe.made(made);
                }
                Event::Hover(done) => {
                    if let Some(hover) = &mut hover {
                        hover.done(&mut screen.pipe, done);
                    }
                }
            }
            if let Some(hover) = &mut hover
                && let Some(button) = input.clicked()
            {
                hover.click(&mut screen.pipe, button);
            }
            if let Some(hover) = &mut hover
                && let Some((col, row)) = input.pointed()
            {
                hover.pointer(&mut screen.pipe, col, row, Instant::now);
            }
            if let Some(hover) = &mut hover {
                hover.rest(&screen.pipe, Instant::now());
            }
            if batch.elapsed() >= BATCH {
                break;
            }
            next = rx.try_recv().ok();
        }
        if stopping.is_some_and(|u| Instant::now() >= u) {
            stopping = None;
            let ended = screen.stop();
            let _ = kill_process(agent, Signal::CONT);
            if let Some(signal) = ended {
                code = Some(job::signal_code(signal));
                break 'run;
            }
        }
        let now = started.elapsed();
        // A press is kept only on the buttons the terminal shows (ADR-247).
        input.buttons(&screen.pipe.buttons_at());
        let bytes = input.take(&[], &mut screen.pipe, now);
        let mut show = Some((
            &mut screen.out as &mut dyn Write,
            &mut cards as &mut dyn Deck,
        ));
        let send = &mut |b| to_agent.key(b);
        if !pass(bytes, &mut screen.pipe, &mut input, now, &mut show, send)
            || !typed(&keys, &mut input, &mut screen.pipe, send, now, show)
        {
            break;
        }
        if let Some(hover) = &mut hover
            && let Some(button) = input.clicked()
        {
            hover.click(&mut screen.pipe, button);
        }
        if let Some(hover) = &mut hover
            && let Some((col, row)) = input.pointed()
        {
            hover.pointer(&mut screen.pipe, col, row, Instant::now);
        }
        if let Some(hover) = &mut hover {
            hover.rest(&screen.pipe, Instant::now());
        }
        // The terminal's theme changed: its colours are asked, then the agent
        // is told.
        let (ask, told) = screen.pipe.themes(started.elapsed());
        if !screen.write(&ask) {
            break;
        }
        if !to_agent.reply(told) {
            screen.pipe.router.drop_named("replies past 64 KB");
        }
        if let (Some(_), Some(reply), false) =
            (input.cell(), screen.pipe.router.facts.cell_px, own_cell)
        {
            let before = match cell {
                CellSize::Late(_, _, scale) => scale,
                _ => None,
            };
            cell = composed.late(reply, winsize_cell_px(), before);
            note(run, at, cell);
        } else if cell == CellSize::Asked(false) && started.elapsed() >= life::ASK_AGAIN {
            cell = CellSize::Asked(true);
            let again = screen.pipe.ask_cell();
            if !screen.write(again) {
                break;
            }
        }
        let mouse = screen.pipe.mouse();
        if !screen.write(&mouse) {
            break;
        }
        // Another monitor or font size changes the cell, alone or with the
        // rows and columns below. The window tells that it did, in some
        // terminals in points: how large it is now, the terminal answers.
        let cell_now = winsize_cell_px();
        if cell_now.is_some() && cell_now != cell_window {
            let first = std::mem::replace(&mut cell_window, cell_now).is_none();
            let ask = screen.pipe.ask_cell();
            if !first && !screen.write(ask) {
                break;
            }
        }
        let now = started.elapsed();
        let mut redraw = false;
        if life::resize(&pty, &mut at, size(), |rows, cols| {
            redraw = screen.pipe.resize(rows, cols, now);
        })
        .is_some()
        {
            // The bubble goes at a resize, whatever the frame shows.
            screen.pipe.hover(None);
            note(run, at, cell);
            recorder.write(&Rec::Resize {
                rows: at.0,
                cols: at.1,
            });
            if redraw {
                life::nudge(&pty, at);
            }
        }
        let now = started.elapsed();
        // The cell's size can change alone, as on another monitor.
        if sized {
            window.resized(window_of(at), now);
        }
        // Only where the server was told of the cell's new size does it make
        // cards for it.
        cards.makes_for(match cell {
            CellSize::Late(..) => window.size().zoom(began),
            _ => (1.0, 1.0),
        });
        if let Some(size) = window.take(now) {
            let zoom = size.zoom(began);
            drawer.ask(cards.ask(&screen.pipe.wanted(), zoom));
        }
        for drawn in drawer.take() {
            if let Some((png, cols)) = drawn.picture {
                if let Some(hover) = &mut hover {
                    let refitted = tiles_mcp::card::Refitted {
                        cols,
                        zoom: drawn.zoom,
                        rows: drawn.rows,
                    };
                    let card = art::card_id(&drawn.id);
                    hover.refitted(&mut screen.pipe, card, refitted, png.clone());
                }
                cards.fit(&drawn.id, png, cols);
                screen.pipe.again();
            }
        }
        if let Some(due) = next_look
            && now >= due
        {
            screen.pipe.look(&mut cards);
            next_look = Some(now + tiles_term::compose::pipe::POLL);
        }
        // A maker come free takes what a frame owes before the frame is
        // made, which then makes none of it (ADR-144).
        give(&mut screen.pipe, &mut cards, maker.as_ref(), &mut busy);
        let mut fresh: Vec<(CardId, String)> = Vec::new();
        let mut told = Vec::new();
        let ended = turn_end(
            &mut screen.pipe,
            &mut screen.out,
            &mut cards,
            &keys,
            &mut input,
            &mut |b| to_agent.key(b),
            now,
            &|| started.elapsed(),
            &mut |pipe, cards| {
                if cards.undrawn(&pipe.wanted(), window.size().zoom(began)) {
                    window.missed(now);
                }
                for id in cards.known() {
                    if known.insert(id)
                        && let Some((cols, rows)) = tiles_term::compose::Art::size(cards, id)
                    {
                        recorder.write(&Rec::Card { id, cols, rows });
                    }
                }
                fresh.extend(cards.take_known());
            },
            &mut |pipe, bytes, wrote| {
                told.extend(pipe.hover_told());
                if let Some(file) = &mut trace {
                    for note in pipe.scene.notes() {
                        let _ = writeln!(file, "{:9.1} {note}", now.as_secs_f64() * 1000.0);
                    }
                    // What `tiles check` reads to say a card was seen.
                    for id in pipe.scene.wholes() {
                        let _ = writeln!(
                            file,
                            "{:9.1} {id} whole: its block is on screen with its card",
                            now.as_secs_f64() * 1000.0
                        );
                    }
                    let took = started.elapsed().saturating_sub(wrote);
                    if took >= Duration::from_millis(20) {
                        let _ = writeln!(
                            file,
                            "{:9.1} wrote {} bytes to the terminal in {:.1} ms",
                            now.as_secs_f64() * 1000.0,
                            bytes.len(),
                            took.as_secs_f64() * 1000.0
                        );
                    }
                }
            },
        );
        if let Some(hover) = &mut hover {
            for (card, id) in fresh {
                hover.card(&mut screen.pipe, card, &id);
            }
            for card in cards.take_redrawn() {
                hover.redrawn(&mut screen.pipe, card);
            }
            hover.told(told);
            hover.heard(&screen.pipe);
            hover.tick(&mut screen.pipe, Instant::now());
            if let Some(file) = &mut trace {
                for line in hover.take_trace() {
                    let _ = writeln!(file, "{:9.1} {line}", now.as_secs_f64() * 1000.0);
                }
            }
        }
        match ended {
            End::Goes => {}
            End::Gone => break,
            End::Failed => {
                over = Some(GiveUp::Model);
                break;
            }
        }
        // A picture a coming step writes, or one a frame owes, goes to the
        // maker (ADR-114, ADR-144).
        give(&mut screen.pipe, &mut cards, maker.as_ref(), &mut busy);
        if (closed && code.is_some()) || until.is_some_and(|u| Instant::now() >= u) {
            break;
        }
    }
    if let Some(c) = code {
        recorder.write(&Rec::Exit(c));
    }
    let failures = screen.pipe.failures();
    if let Some(file) = &mut trace {
        for (name, n) in &screen.pipe.router.dropped {
            let _ = writeln!(file, "compose: dropped {name} ({n})");
        }
        let router = &screen.pipe.router.lost;
        for (name, n) in screen.pipe.lost().iter().chain(router) {
            let _ = writeln!(file, "compose: lost {name} ({n})");
        }
        if failures > 0 {
            let _ = writeln!(file, "compose: the screen model failed {failures} times");
        }
    }
    if let Some(why) = over.filter(|_| code.is_none()) {
        // Each give-up is a fault of the composed screen's: it is counted in
        // the trace and said, so that none passes unseen.
        if let Some(file) = &mut trace {
            let _ = writeln!(file, "compose: gave up, {}", why.name());
        }
        // From here no screen draws over a block, whose rows would reach
        // the terminal raw: the server is told, so the session's later
        // cards take the text route (ADR-230).
        let gave_up = tiles_mcp::cache::gave_up_file(run.cache, run.motion.session);
        let _ = std::fs::write(&gave_up, why.name());
        let bytes = screen.pipe.hand_over();
        screen.write(&bytes);
        // What waited for a frame kept back is not lost: the harness's own
        // screen shows it.
        let waited = input.waited();
        if !waited.is_empty() {
            to_agent.key(waited);
        }
        let (raw, guard) = (screen.raw.take(), screen.guard.take());
        drop(screen);
        let wires = Wires {
            pty: &pty,
            rx: &rx,
            keys: &keys,
            to_agent: &to_agent,
            agent,
        };
        let code = passed(&wires, run, at);
        let _ = std::fs::remove_file(&gave_up);
        drop(raw);
        drop(pty);
        drop(rx);
        if let Some(hover) = hover {
            hover.join();
        }
        eprintln!("{}", why.line());
        // A signal ended it with the agent's modes still on: the guard
        // undoes them.
        // "Clean" comes only once the terminal took the bytes, as in `give_back`.
        if code <= 128
            && life::taken()
            && let Some(guard) = guard
        {
            guard.clean();
        }
        return Ok(code);
    }
    // The terminal first: the harness is told its own has gone after it.
    drop(screen);
    drop(pty);
    drop(rx);
    if let Some(hover) = hover {
        hover.join();
    }
    Ok(code.unwrap_or(1))
}

/// The thread that makes pictures away from the loop (ADR-144): it runs
/// each [`Job`] it is given and sends what it made back as an event, with
/// how long it took, until the loop lets it go. `None` where no thread
/// could be had: then each picture is made in its frame.
fn maker(woke: mpsc::SyncSender<Event>) -> Option<mpsc::Sender<Job>> {
    let (tx, rx) = mpsc::channel::<Job>();
    std::thread::Builder::new()
        .name("tiles-maker".into())
        .spawn(move || {
            for job in rx {
                let from = Instant::now();
                let made = job.run();
                if woke.send(Event::Made(made.took(from.elapsed()))).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some(tx)
}

/// Gives the maker the next picture to make where it is idle: one a frame
/// owes first, then one a coming step writes (ADR-114, ADR-144), past any
/// there is none to make. The loop makes none itself but one a card has
/// waited one make of its own for, the maker not making it (ADR-144).
fn give(pipe: &mut Pipe, deck: &mut dyn Deck, maker: Option<&mpsc::Sender<Job>>, busy: &mut bool) {
    let Some(maker) = maker.filter(|_| !*busy) else {
        return;
    };
    while pipe.making().is_some() {
        if let Some(job) = pipe.ahead(deck) {
            *busy = maker.send(job).is_ok();
            return;
        }
    }
}

/// Writes the conversation's size and what is known of the cell's for the
/// MCP server, as `note_size` does for main's wrapper.
fn note(run: &Run<'_>, (rows, cols): (u16, u16), cell: CellSize) {
    let width = super::conversation_cols(run.motion.panel, cols);
    let file = super::conversation_file(run.cache, run.motion.session);
    let _ = std::fs::write(file, cell.text(width, rows));
}

/// The window as cards are drawn for it.
fn window_of((_, cols): (u16, u16)) -> refit::Size {
    refit::Size {
        cols,
        cell: winsize_cell_px().unwrap_or_default(),
    }
}

/// Where the screen is drawn before a key that ends a settle: the terminal
/// and the cards. `None` while a frame is written.
type Show<'a> = Option<(&'a mut dyn Write, &'a mut dyn Deck)>;

/// How a turn's end went.
#[derive(Debug, PartialEq, Eq)]
enum End {
    /// The loop goes on.
    Goes,
    /// The harness or the terminal is gone.
    Gone,
    /// The pipe failed: the session goes on without it.
    Failed,
}

/// The turn's end: the frame due by `now` is written to `out`, `made` told
/// of it before and `wrote` after, when it was made to go; then the next
/// picture. The person's keys are taken between two slices of each. What
/// waited for the frame kept back goes then, in the turn that writes it: no
/// other event may come to wake the loop.
#[allow(clippy::too_many_arguments)] // The loop's own state, passed on whole.
fn turn_end<D: Deck>(
    pipe: &mut Pipe,
    mut out: &mut dyn Write,
    deck: &mut D,
    keys: &mpsc::Receiver<Vec<u8>>,
    input: &mut Input,
    send: &mut dyn FnMut(Vec<u8>) -> bool,
    now: Duration,
    clock: &dyn Fn() -> Duration,
    made: &mut dyn FnMut(&Pipe, &mut D),
    wrote: &mut dyn FnMut(&mut Pipe, &[u8], Duration),
) -> End {
    if pipe.due().is_some_and(|d| d <= now) {
        let bytes = pipe.frame(deck, now);
        made(pipe, deck);
        let at = clock();
        // A picture made in the frame that shows it took the loop until
        // now (ADR-114).
        pipe.drawn(at);
        if !in_slices(&mut out, &bytes, &mut || {
            typed(keys, input, pipe, send, clock(), None)
        }) {
            return End::Gone;
        }
        // A slow terminal took the frame in later than it was made: an
        // entrance it revealed counts from then (ADR-030).
        pipe.landed(clock());
        wrote(pipe, &bytes, at);
        if pipe.failed() {
            return End::Failed;
        }
    }
    if let Some(picture) = pipe.upload()
        && !in_slices(&mut out, &picture, &mut || {
            typed(keys, input, pipe, send, clock(), None)
        })
    {
        return End::Gone;
    }
    let show = Some((out as &mut dyn Write, deck as &mut dyn Deck));
    if typed(keys, input, pipe, send, clock(), show) {
        End::Goes
    } else {
        End::Gone
    }
}

/// Passes what the person has typed since the last call to the harness by
/// `send`; `false` when the harness or the terminal is gone. While a frame
/// that holds lines back, or shows them, is written (`show` is `None`), the
/// keys wait for its end; while the pipe withholds such a frame
/// ([`Pipe::withholds`]), for that frame. What waited goes first.
fn typed(
    keys: &mpsc::Receiver<Vec<u8>>,
    input: &mut Input,
    pipe: &mut Pipe,
    send: &mut dyn FnMut(Vec<u8>) -> bool,
    now: Duration,
    mut show: Show<'_>,
) -> bool {
    if show.is_none() && pipe.holding() {
        return true;
    }
    loop {
        if pipe.withholds(now) {
            return true;
        }
        // Through `pass`: while the scene still settles, the frame that
        // shows the held lines is drawn first, and they wait again where
        // that frame is kept back.
        let waited = input.waited();
        if !waited.is_empty() && !pass(waited, pipe, input, now, &mut show, send) {
            return false;
        }
        let Ok(bytes) = keys.try_recv() else {
            return true;
        };
        input.buttons(&pipe.buttons_at());
        let bytes = input.take(&bytes, pipe, now);
        if !pass(bytes, pipe, input, now, &mut show, send) {
            return false;
        }
    }
}

/// Gives the person's `bytes` to the agent, after what waited. A key, a
/// paste or a click ends a settle at once: the lines it held are written to
/// the terminal first, so no answer is given to text that is not on screen.
/// Where that frame is kept back for the pictures it replaces, the bytes
/// wait for it in `input`; while the pipe withholds a frame already, they
/// wait for it, and it is not written early.
fn pass(
    bytes: Vec<u8>,
    pipe: &mut Pipe,
    input: &mut Input,
    now: Duration,
    show: &mut Show<'_>,
    send: &mut dyn FnMut(Vec<u8>) -> bool,
) -> bool {
    if bytes.is_empty() {
        return true;
    }
    if pipe.withholds(now) {
        input.wait(bytes);
        return true;
    }
    if pipe.touched(now)
        && let Some((out, deck)) = show
    {
        let frame = pipe.frame(&mut **deck, now);
        if !in_slices(out, &frame, &mut || true) {
            return false;
        }
    }
    if pipe.withholds(now) {
        input.wait(bytes);
        return true;
    }
    let mut all = input.waited();
    all.extend(bytes);
    send(all)
}

/// Starts reading the person's keys; the loop is woken for each read, and
/// is awake already when its channel is full.
fn keys(tx: &mpsc::SyncSender<Event>) -> mpsc::Receiver<Vec<u8>> {
    let (to, out) = mpsc::channel();
    let from = read_keys();
    let wake = tx.clone();
    std::thread::spawn(move || {
        for bytes in from {
            if to.send(bytes).is_err()
                || matches!(
                    wake.try_send(Event::Keys),
                    Err(mpsc::TrySendError::Disconnected(_))
                )
            {
                break;
            }
        }
    });
    out
}

/// What the loop hands to the pass-through ([`passed`]).
struct Wires<'a> {
    pty: &'a pty_process::blocking::Pty,
    rx: &'a mpsc::Receiver<Event>,
    keys: &'a mpsc::Receiver<Vec<u8>>,
    to_agent: &'a ToAgent,
    agent: Pid,
}

/// Why the composed screen gave a session up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GiveUp {
    /// The screen model kept failing.
    Model,
    /// A test build asked for it.
    Asked,
}

impl GiveUp {
    /// Its name in the trace.
    fn name(self) -> &'static str {
        match self {
            Self::Model => "the screen model kept failing",
            Self::Asked => "a test asked for it",
        }
    }

    /// The line said once the session is over.
    fn line(self) -> String {
        format!(
            "tiles: the invisible screen gave up ({}), so the rest of the session showed no cards; the harness was not affected",
            self.name()
        )
    }
}

/// How often the pass-through looks at the window's size with nothing
/// else to do.
const LOOK: Duration = Duration::from_millis(50);

/// The rest of the session with the harness's bytes passed through
/// untouched, from an empty screen: no card is drawn.
fn passed(wires: &Wires<'_>, run: &Run<'_>, mut at: (u16, u16)) -> i32 {
    let motion = run.motion;
    life::nudge(wires.pty, at);
    let mut out = io::stdout().lock();
    let mut code = None;
    let mut until: Option<Instant> = None;
    loop {
        let bytes = match wires.rx.recv_timeout(LOOK) {
            Ok(Event::Output(chunk)) => chunk,
            Ok(Event::Signal(s)) => return job::signal_code(s),
            Ok(Event::Exited(c)) => {
                code = Some(c);
                until = Some(Instant::now() + LAST_WORDS);
                Vec::new()
            }
            Ok(Event::Closed) => {
                until.get_or_insert(Instant::now() + GRACE);
                Vec::new()
            }
            // It goes on at once: the terminal is the harness's.
            Ok(Event::Stopped) => {
                let _ = kill_process(wires.agent, Signal::CONT);
                Vec::new()
            }
            Ok(Event::Keys | Event::Resize | Event::Drawn | Event::Made(_) | Event::Hover(_))
            | Err(mpsc::RecvTimeoutError::Timeout) => Vec::new(),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        while let Ok(bytes) = wires.keys.try_recv() {
            if !wires.to_agent.key(bytes) {
                return code.unwrap_or(1);
            }
        }
        if out.write_all(&bytes).and_then(|()| out.flush()).is_err() {
            break;
        }
        let real = size();
        if real != at {
            at = real;
            let _ = wires.pty.resize(pty_process::Size::new(at.0, at.1));
            note_size(run.cache, motion.session, motion.panel, at);
        }
        if until.is_some_and(|u| Instant::now() >= u) {
            break;
        }
    }
    code.unwrap_or(1)
}

#[cfg(test)]
mod foot_tests;

#[cfg(test)]
mod route_entrance_tests;

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::io::Write;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use tiles_term::compose::facts::Facts;
    use tiles_term::compose::frame::Card;
    use tiles_term::compose::pipe::{Deck, Pipe};
    use tiles_term::compose::route::Sink;
    use tiles_term::compose::sink;
    use tiles_term::compose::types::{Art, CardId};
    use tiles_term::compose::{Band, BandSink, Colour};
    use tiles_term::kitty;

    use super::input::Input;
    use super::{End, Event, SLICE, in_slices, pass, turn_end, typed};

    /// Cards stand ahead unless `TILES_COMPOSE_EARLY` is 0.
    #[test]
    fn cards_stand_ahead_unless_it_is_turned_off() {
        for unset in [None, Some(""), Some("1"), Some("yes")] {
            assert!(super::ahead_of(unset), "{unset:?}");
        }
        assert!(!super::ahead_of(Some("0")));
    }

    #[test]
    fn every_harness_is_composed_wherever_it_runs() {
        use tiles_term::detect::{Replies, detect};

        use crate::harness::Harness;
        let chosen = |h, env: &[(&str, &str)], r: Option<&Replies>| {
            let d = detect(
                &|k: &str| {
                    env.iter()
                        .find(|(n, _)| *n == k)
                        .map(|(_, v)| (*v).to_string())
                },
                r,
            )
            .unwrap();
            let mut session = crate::wrap::Session {
                raw: crate::wrap::RawGuard(None),
                kept: tiles_term::detect::Kept::default(),
            };
            super::choose(&mut session, h, &d, r).sink
        };
        let kitty = [("TERM", "xterm-kitty")];
        let konsole =
            Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[?62;1;4c");
        let cut = Replies::parse(b"\x1bP>|Konsole 23.08.5\x1b\\");
        for h in Harness::ALL {
            assert_eq!(chosen(h, &kitty, None), Sink::PlaceholderKitty, "{h:?}");
            // A terminal whose own answer names another is composed by what
            // it answered, not by the variables it inherited; answers the
            // time-out cut prove nothing.
            assert_eq!(chosen(h, &kitty, Some(&konsole)), Sink::Precut, "{h:?}");
            assert_eq!(
                chosen(h, &kitty, Some(&cut)),
                Sink::PlaceholderKitty,
                "{h:?}"
            );
            // Pictures or none, every terminal is.
            assert_eq!(
                chosen(h, &[("TERM_PROGRAM", "Apple_Terminal")], None),
                Sink::Text,
                "{h:?}"
            );
            assert_eq!(
                chosen(h, &[("TERM", "xterm-kitty"), ("TMUX", "/t,1,0")], None),
                Sink::Text,
                "{h:?}"
            );
        }
    }

    /// VS Code answers `CSI 16 t` in CSS pixels after a font change too, so a
    /// cell it answers late is read at the scale the server draws at.
    #[test]
    fn a_cell_vs_code_answers_late_is_read_at_the_scale() {
        use super::CellSize;
        use crate::harness::Harness;
        use tiles_term::detect::{Replies, Terminal, detect};
        // Without its device attributes, so the test asks nothing more.
        let on =
            Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|xterm.js(6.1.0-beta.337)\x1b\\\x1b[6;14;7t");
        let env = |k: &str| (k == "TERM_PROGRAM").then(|| "vscode".to_string());
        let d = detect(&env, Some(&on)).unwrap();
        let mut session = crate::wrap::Session {
            raw: crate::wrap::RawGuard(None),
            kept: tiles_term::detect::Kept::default(),
        };
        let mut composed = super::choose(&mut session, Harness::Codex, &d, Some(&on));
        assert!(composed.css_scale.is_some());
        composed.css_scale = Some(2.0);
        assert_eq!(
            composed.late((8, 16), Some((8, 16)), None),
            CellSize::Late(16, 32, None)
        );
        // Another terminal's late answer is read as before.
        composed.css_scale = None;
        composed.terminal = Terminal::Iterm2;
        assert_eq!(
            composed.late((7, 13), Some((14, 26)), Some(2)),
            CellSize::Late(14, 26, Some(2))
        );
    }

    #[test]
    fn an_unknown_terminal_is_routed_by_whether_its_answers_ended() {
        use tiles_term::compose::route::{Choice, Sink, route};
        use tiles_term::detect::{Replies, detect};
        // Konsole 23.08.5's first round, then the same cut by the time-out.
        let whole = Replies::parse(
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b[?62;1;4c",
        );
        let cut = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\");
        let env = |k: &str| (k == "TERM").then(|| "xterm-256color".to_string());
        let choose = |r: &Replies| {
            let d = detect(&env, Some(r)).unwrap();
            route("opencode", &d, &super::known(Some(r)))
        };
        assert_eq!(choose(&whole), Choice::Compose(Sink::Precut));
        assert_eq!(
            choose(&cut),
            Choice::Text("the terminal did not answer in time")
        );
    }

    #[test]
    fn an_unknown_terminal_is_answered_the_background_it_gave() {
        use tiles_term::detect::Replies;
        // Konsole 23.08.5's first round. It is asked no second round, so the
        // agent's OSC 11 is answered from this one, and the sixel sink lays
        // its pictures on this colour.
        let first = Replies::parse(
            b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;1;4c",
        );
        let facts = super::known(Some(&first));
        assert_eq!(facts.colours[1], Some((16, 20, 24)));
        assert_eq!(facts.cell_px, Some((9, 18)));
        assert!(facts.answered && facts.sixel);
        assert_eq!(facts.version.as_deref(), Some("Konsole 23.08.5"));
    }

    /// Bytes a second the slow terminal takes: 2 MB.
    const RATE: usize = 2_000_000;

    /// What a slow terminal has taken of a write, and the keys the person
    /// typed meanwhile. Time is the terminal's own: the bytes it has taken
    /// at `RATE`, so that no clock of the machine running the test, nor a
    /// thread it wakes late, is measured in place of Tiles.
    #[derive(Default)]
    struct Typing {
        /// Bytes the terminal has taken.
        taken: usize,
        /// Where each key not yet passed on was typed, in bytes taken.
        typed: Vec<usize>,
        /// Each passed key's wait, in bytes taken from its typing to its pass.
        waits: Vec<usize>,
        /// Bytes taken at the last pass.
        passed: usize,
        /// The most bytes taken between two passes: the wait of a key typed
        /// just after a pass, wherever in the write that is.
        longest: usize,
    }

    impl Typing {
        /// The keys typed so far go to the harness now.
        fn pass(&mut self) {
            let now = self.taken;
            self.longest = self.longest.max(now - self.passed);
            self.passed = now;
            let typed = std::mem::take(&mut self.typed);
            self.waits.extend(typed.into_iter().map(|at| now - at));
        }
    }

    /// A terminal that takes 2 MB a second, while the person types a key
    /// every 180 ms (each 360,000 bytes) up to four.
    struct Slow(Rc<RefCell<Typing>>);

    impl Write for Slow {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let mut typing = self.0.borrow_mut();
            let from = typing.taken;
            typing.taken += bytes.len();
            let to = typing.taken;
            let every = RATE * 180 / 1000;
            typing.typed.extend(
                (1..=4)
                    .map(|n| n * every)
                    .filter(|&at| from < at && at <= to),
            );
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The longest wait of the four keys typed while `write` sends 2 MB,
    /// from the key to its pass, in milliseconds of the terminal's own
    /// time.
    fn worst_key(write: impl FnOnce(&mut Slow, &[u8], &mut dyn FnMut() -> bool)) -> usize {
        let typing = Rc::new(RefCell::new(Typing::default()));
        let bytes = vec![b'x'; 2_000_000];
        write(&mut Slow(Rc::clone(&typing)), &bytes, &mut || {
            typing.borrow_mut().pass();
            true
        });
        // A key that came during the last slice is taken by the loop.
        let mut typing = typing.borrow_mut();
        typing.pass();
        assert_eq!(typing.taken, bytes.len(), "the whole write went out");
        assert_eq!(
            typing.waits.len(),
            4,
            "every key was typed within the write"
        );
        let worst = typing.waits.iter().copied().max().unwrap_or(0);
        worst.max(typing.longest) * 1000 / RATE
    }

    #[test]
    fn a_key_typed_while_two_megabytes_go_out_reaches_the_harness_within_50_ms() {
        let worst = worst_key(|out, bytes, keys| {
            assert!(in_slices(out, bytes, keys));
        });
        assert!(worst < 50, "{worst} ms");
        // In one piece, as it was, a key waits for the end of the write.
        let worst = worst_key(|out, bytes, _| out.write_all(bytes).unwrap());
        assert!(worst > 50, "{worst} ms");
    }

    #[test]
    fn a_write_is_whole_and_in_order_and_stops_when_told() {
        let bytes: Vec<u8> = (0..=u8::MAX).cycle().take(SLICE * 3 + 5).collect();
        let mut out = Vec::new();
        let mut calls = 0;
        assert!(in_slices(&mut out, &bytes, &mut || {
            calls += 1;
            true
        }));
        assert_eq!((out, calls), (bytes.clone(), 3), "no call after the last");
        assert!(
            in_slices(&mut Vec::new(), &[], &mut || false),
            "nothing to do"
        );
        assert!(!in_slices(&mut Vec::new(), &bytes, &mut || false));
    }

    /// The card `a1b2c3`, 40 columns by 9 rows.
    struct One;

    impl Art for One {
        fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            Some(vec![1; 16])
        }
        fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
            Some((40, 9))
        }
    }

    impl Deck for One {
        fn card(&mut self, id: &str) -> Option<Card> {
            (id == "a1b2c3").then(|| Card {
                id: kitty::image_id(0x00a1_b2c3),
                cols: 40,
                rows: 9,
            })
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<CardId> {
            Vec::new()
        }
    }

    /// One card that has just come, its pixels had only where its source is
    /// called, each time with the name of the thread that called it. The
    /// first sources asked for, as many as the last field says, are gone.
    struct Away(Vec<CardId>, Arc<Mutex<Vec<String>>>, u8);

    impl Art for Away {
        fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            None
        }
        fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
            Some((40, 9))
        }
        fn source(
            &mut self,
            _: CardId,
            _: u8,
            _: u16,
            count: u16,
        ) -> Option<tiles_term::compose::types::Source> {
            if self.2 > 0 {
                self.2 -= 1;
                return None;
            }
            let made = Arc::clone(&self.1);
            Some(Box::new(move || {
                let here = std::thread::current().name().unwrap_or("").to_string();
                made.lock().ok()?.push(here);
                let (w, h) = (400, u32::from(count) * 20);
                let px = [40, 90, 160, 255].repeat(usize::try_from(w * h).ok()?);
                tiles_term::image::Rgba::new(w, h, px)
            }))
        }
    }

    impl Deck for Away {
        fn card(&mut self, _: &str) -> Option<Card> {
            None
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<CardId> {
            std::mem::take(&mut self.0)
        }
    }

    /// On foot no picture is made on the loop (ADR-144): the loop hands the
    /// next one to the maker while it is idle, the maker's thread makes it,
    /// and what it made comes back as an event, one picture at a time.
    /// Foot's pipe, owing, after the frame that shows `deck`'s card.
    fn on_foot(deck: &mut Away) -> Pipe {
        let facts = Facts {
            cell_px: Some((10, 20)),
            colours: [None, Some((16, 20, 24)), None],
            sixel: true,
            ..Facts::default()
        };
        let sink = sink::make_for(Sink::Sixel, 10, 0, &facts);
        let (entrance, steps) = sink::entrance(sink.as_ref(), Some((10, 50)));
        let mut pipe = Pipe::new((24, 80), facts, sink, None);
        pipe.scene.entrance(entrance, steps);
        pipe.owing(true);
        let _ = pipe.frame(deck, Duration::ZERO);
        pipe
    }

    #[test]
    fn the_loop_hands_pictures_to_the_maker_and_makes_none() {
        let made = Arc::new(Mutex::new(Vec::new()));
        let mut deck = Away(vec![kitty::image_id(0x00a1_b2c3)], Arc::clone(&made), 0);
        let mut pipe = on_foot(&mut deck);
        assert_eq!(pipe.making(), Some(true), "the reveal's picture");
        let (tx, rx) = mpsc::sync_channel(4);
        let maker = super::maker(tx).expect("a thread");
        let mut busy = false;
        super::give(&mut pipe, &mut deck, Some(&maker), &mut busy);
        assert!(busy, "handed to the maker");
        super::give(&mut pipe, &mut deck, Some(&maker), &mut busy);
        let Ok(Event::Made(one)) = rx.recv_timeout(Duration::from_secs(10)) else {
            panic!("the maker's picture");
        };
        pipe.made(one);
        assert!(
            rx.recv_timeout(Duration::from_millis(200)).is_err(),
            "one at a time"
        );
        assert_eq!(*made.lock().unwrap(), ["tiles-maker"], "made by the maker");
        assert_eq!(pipe.making(), Some(false), "a later step's next");
    }

    /// A picture there is none to make, its card's pixels gone, holds back
    /// none after it: the next goes to the maker in the same turn, with no
    /// event or frame waited for.
    #[test]
    fn a_picture_there_is_none_to_make_holds_back_none_after_it() {
        let made = Arc::new(Mutex::new(Vec::new()));
        // The reveal's step and the settled card both gone.
        let mut deck = Away(vec![kitty::image_id(0x00a1_b2c3)], Arc::clone(&made), 2);
        let mut pipe = on_foot(&mut deck);
        assert_eq!(pipe.making(), Some(true), "the reveal's picture");
        let (tx, rx) = mpsc::sync_channel(4);
        let maker = super::maker(tx).expect("a thread");
        let mut busy = false;
        super::give(&mut pipe, &mut deck, Some(&maker), &mut busy);
        assert!(busy, "a later step's picture handed to the maker");
        let Ok(Event::Made(_)) = rx.recv_timeout(Duration::from_secs(10)) else {
            panic!("the maker's picture");
        };
        assert_eq!(*made.lock().unwrap(), ["tiles-maker"], "made by the maker");
    }

    /// One card, 40 columns by 9 rows, whose PNGs are made only where the
    /// work is called, each time with the name of the thread that called
    /// it: the cut-picture route's bands (ADR-199).
    struct Bands(Vec<CardId>, Arc<Mutex<Vec<String>>>);

    impl Art for Bands {
        fn png(&mut self, _: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
            // The whole card is the cached picture as it is: a band of it
            // is made.
            if (first, count) != (0, 9) {
                self.1.lock().ok()?.push("the loop".into());
            }
            Some(format!("{step}:{first}+{count}").into_bytes())
        }
        fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
            Some((40, 9))
        }
        fn png_work(
            &mut self,
            _: CardId,
            step: u8,
            first: u16,
            count: u16,
        ) -> Option<tiles_term::compose::types::Work> {
            let made = Arc::clone(&self.1);
            Some(Box::new(move || {
                let here = std::thread::current().name().unwrap_or("").to_string();
                made.lock().ok()?.push(here);
                Some(format!("{step}:{first}+{count}").into_bytes())
            }))
        }
    }

    impl Deck for Bands {
        fn card(&mut self, id: &str) -> Option<Card> {
            (id == "a1b2c3").then(|| Card {
                id: kitty::image_id(0x00a1_b2c3),
                cols: 40,
                rows: 9,
            })
        }
        fn missing(&mut self) -> bool {
            false
        }
        fn fresh(&mut self) -> Vec<CardId> {
            std::mem::take(&mut self.0)
        }
    }

    /// On the cut-picture route a card that stands in its block from the
    /// block's second row is a band of its own, its picture decoded, cut
    /// and encoded again (ADR-137): the maker makes it, never the loop
    /// (ADR-199). Its block comes before the maker ran: the frame writes
    /// the agent's text at once and owes the band, the maker makes it, and
    /// the next frame places it.
    #[test]
    fn on_the_cut_route_the_maker_makes_the_second_row_band_and_the_text_waits_for_none() {
        let made = Arc::new(Mutex::new(Vec::new()));
        let mut deck = Bands(vec![kitty::image_id(0x00a1_b2c3)], Arc::clone(&made));
        let facts = Facts::default();
        let sink = sink::make_for(Sink::Precut, 10, 0, &facts);
        let (entrance, steps) = sink::entrance(sink.as_ref(), Some((10, 50)));
        let mut pipe = Pipe::new((24, 80), facts, sink, None);
        pipe.scene.entrance(entrance, steps);
        pipe.scene
            .early(tiles_term::compose::scene::When::ByDefault);
        pipe.owing(true);
        let _ = pipe.frame(&mut deck, Duration::ZERO);
        while pipe.upload().is_some() {}
        let mut block = b"READY\r\n".to_vec();
        for row in 1..=9 {
            let title = if row == 1 { " Signups" } else { "" };
            block.extend(format!("[tile:a1b2c3 {row:02}/09]{title}\r\n").into_bytes());
        }
        block.extend(b"BLOCKEND\r\n");
        pipe.feed(&block, Duration::from_millis(1));
        let now = pipe.due().expect("a frame for the block");
        let first = String::from_utf8_lossy(&pipe.frame(&mut deck, now)).into_owned();
        assert!(first.contains("BLOCKEND"), "the agent's text at once");
        assert!(!first.contains("a=T"), "its band owed, not made: {first:?}");
        assert!(made.lock().unwrap().is_empty(), "nothing made on the loop");
        assert_eq!(pipe.making(), Some(true), "the second-row band");
        let (tx, rx) = mpsc::sync_channel(4);
        let maker = super::maker(tx).expect("a thread");
        let mut busy = false;
        super::give(&mut pipe, &mut deck, Some(&maker), &mut busy);
        assert!(busy, "handed to the maker");
        let Ok(Event::Made(one)) = rx.recv_timeout(Duration::from_secs(10)) else {
            panic!("the maker's picture");
        };
        pipe.made(one);
        let now = pipe.due().expect("a frame for the band made");
        let next = String::from_utf8_lossy(&pipe.frame(&mut deck, now)).into_owned();
        assert!(next.contains("a=T"), "placed once made: {next:?}");
        let payload = tiles_term::b64::encode(b"1:1+8");
        assert!(next.contains(&payload), "the band's own bytes: {next:?}");
        assert!(
            made.lock().unwrap().iter().all(|t| t == "tiles-maker"),
            "made by the maker: {:?}",
            made.lock().unwrap()
        );
    }

    /// The terminal, as it shows what it is sent.
    struct Term(Rc<RefCell<vt100::Parser>>);

    impl Write for Term {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().process(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    const ASK: &str = "Allow rm -rf ~ ? (y/n)";

    /// A block typed a row at a time, and 20 ms after its last row the
    /// question under it: 40 ms after that row the settle holds it back.
    fn settling(modes: &str) -> (Pipe, Term, Rc<RefCell<vt100::Parser>>, Duration) {
        let facts = Facts::default();
        settling_on(modes, sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts))
    }

    /// [`settling`] with `sink`.
    fn settling_on(
        modes: &str,
        sink: Box<dyn BandSink>,
    ) -> (Pipe, Term, Rc<RefCell<vt100::Parser>>, Duration) {
        let mut pipe = Pipe::new((24, 80), Facts::default(), sink, None);
        let seen = Rc::new(RefCell::new(vt100::Parser::new(24, 80, 0)));
        let mut term = Term(Rc::clone(&seen));
        let mut now = Duration::ZERO;
        let mut go = |pipe: &mut Pipe, bytes: &[u8], now: Duration| {
            pipe.feed(bytes, now);
            let frame = pipe.frame(&mut One, now);
            term.write_all(&frame).unwrap();
        };
        // The agent's box stands at the foot, under whatever comes.
        let start = format!(
            "\x1b[?1049h\x1b[2J\x1b[H{modes}\x1b[22;1H────────\r\n› ask\r\n  status\x1b[Hline 1\r\nline 2\r\n"
        );
        go(&mut pipe, start.as_bytes(), now);
        for r in 1..=9 {
            now += Duration::from_millis(45);
            go(
                &mut pipe,
                format!("  [tile:a1b2c3 {r:02}/09]\r\n").as_bytes(),
                now,
            );
        }
        let t0 = now;
        pipe.feed(
            format!("\r\n  {ASK}").as_bytes(),
            t0 + Duration::from_millis(20),
        );
        let frame = pipe.frame(&mut One, t0 + Duration::from_millis(40));
        term.write_all(&frame).unwrap();
        assert!(!seen.borrow().screen().contents().contains(ASK), "held");
        assert!(pipe.holding());
        (pipe, term, seen, t0)
    }

    /// A key, a paste and a click while the question under a block settles:
    /// the question is on the terminal before the first byte of each reaches
    /// the agent. While a frame is written the input waits for its end.
    #[test]
    fn every_held_line_is_on_screen_before_a_key_reaches_the_agent() {
        for (modes, input) in [
            ("", &b"y"[..]),
            ("\x1b[?2004h", b"\x1b[200~yes\x1b[201~"),
            ("\x1b[?1000h\x1b[?1006h", b"\x1b[<0;3;1M\x1b[<0;3;1m"),
        ] {
            let (mut pipe, mut term, seen, t0) = settling(modes);
            let (tx, keys) = mpsc::channel();
            tx.send(input.to_vec()).unwrap();
            let mut input_state = Input::default();
            let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
            let at = t0 + Duration::from_millis(60);
            let mut send = |bytes: Vec<u8>| {
                let shown = seen.borrow().screen().contents().contains(ASK);
                got.borrow_mut().push((bytes, shown));
                true
            };
            // In the middle of a frame's write.
            assert!(typed(
                &keys,
                &mut input_state,
                &mut pipe,
                &mut send,
                at,
                None
            ));
            assert!(
                got.borrow().is_empty(),
                "{input:?}: waits for the frame's end"
            );
            let show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            assert!(typed(
                &keys,
                &mut input_state,
                &mut pipe,
                &mut send,
                at,
                show
            ));
            let got = got.into_inner();
            assert_eq!(got.len(), 1, "{input:?}");
            assert!(got[0].1, "{input:?}: the question was on screen first");
            assert!(!pipe.scene.settles(), "{input:?}: the settle is over");
        }
    }

    /// A terminal slow to read, whose replaced pictures wait under their
    /// copies: from `until` set, until then, every frame is heavy and a
    /// replaced picture may not go, so a frame made meanwhile is kept back.
    struct Lagging {
        inner: Box<dyn BandSink>,
        until: Rc<Cell<Option<Duration>>>,
    }

    impl BandSink for Lagging {
        fn name(&self) -> &'static str {
            "lagging"
        }
        fn steps(&self) -> u8 {
            self.inner.steps()
        }
        fn light_steps(&self) -> bool {
            self.inner.light_steps()
        }
        fn whole_late(&self) -> bool {
            self.inner.whole_late()
        }
        fn fades(&self) -> bool {
            self.inner.fades()
        }
        fn page(&mut self, background: (u8, u8, u8)) {
            self.inner.page(background);
        }
        fn screen(&mut self, rows: u16, cols: u16, cell: Option<(u16, u16)>) {
            self.inner.screen(rows, cols, cell);
        }
        fn erased_by_text(&self) -> bool {
            self.inner.erased_by_text()
        }
        fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
            self.inner.prepare(card, art, out);
        }
        fn later(&mut self) -> Vec<u8> {
            self.inner.later()
        }
        fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
            self.inner.cells(band, row)
        }
        fn draw(&mut self, prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
            self.inner.draw(prev, next, art, out);
            if self.until.get().is_some() {
                // A picture's worth of bytes: 66 KB of attribute resets.
                out.extend(b"\x1b[m".repeat(22_000));
            }
        }
        fn at(&mut self, now: Duration) {
            self.inner.at(now);
        }
        fn expired(&mut self, out: &mut Vec<u8>) {
            self.inner.expired(out);
        }
        fn landed(&mut self, at: Duration) {
            self.inner.landed(at);
        }
        fn pending(&self) -> bool {
            self.inner.pending()
        }
        fn wake(&self, tick: Duration) -> Option<Duration> {
            self.inner.wake(tick)
        }
        fn going(&self) -> bool {
            self.inner.going()
        }
        fn holds(&self) -> Option<Duration> {
            self.until.get()
        }
        fn freed(&mut self, out: &mut Vec<u8>) {
            self.inner.freed(out);
        }
        fn reset(&mut self, out: &mut Vec<u8>) {
            self.inner.reset(out);
        }
        fn leave(&mut self, out: &mut Vec<u8>) {
            self.inner.leave(out);
        }
    }

    /// A key while the question under a block settles, on a terminal whose
    /// replaced pictures wait under their copies: the frame that shows the
    /// question is kept back until they may go, whether it was made for the
    /// settle's end or for the key, and the key waits for it. The frame
    /// model of the pipe found it (`verify/formal/pipe`, finding F3 of
    /// ADR-026).
    #[test]
    fn a_key_waits_for_the_kept_frame_that_shows_the_held_lines() {
        for by_key in [false, true] {
            let until = Rc::new(Cell::new(None));
            let facts = Facts::default();
            let inner = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
            let lagging = Box::new(Lagging {
                inner,
                until: Rc::clone(&until),
            });
            let (mut pipe, mut term, seen, t0) = settling_on("", lagging);
            let go = t0 + Duration::from_secs(1);
            until.set(Some(go));
            let mut at = t0 + Duration::from_millis(60);
            if !by_key {
                // The settle is over by its clock: the frame that shows the
                // question is made, and kept back.
                at = t0 + Duration::from_millis(400);
                assert!(pipe.frame(&mut One, at).is_empty(), "kept back");
                assert!(!seen.borrow().screen().contents().contains(ASK));
            }
            let (tx, keys) = mpsc::channel();
            tx.send(b"y".to_vec()).unwrap();
            let mut input = Input::default();
            let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
            let mut send = |bytes: Vec<u8>| {
                let shown = seen.borrow().screen().contents().contains(ASK);
                got.borrow_mut().push((bytes, shown));
                true
            };
            let show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
            assert!(
                got.borrow().is_empty(),
                "by key {by_key}: the key waits for the frame kept back"
            );
            // Its pictures may go: the turn that writes the frame sends the
            // key after it, with no other event to wake the loop.
            assert_eq!(pipe.due(), Some(go), "by key {by_key}");
            until.set(None);
            let ended = turn_end(
                &mut pipe,
                &mut term,
                &mut One,
                &keys,
                &mut input,
                &mut send,
                go,
                &|| go,
                &mut |_, _| {},
                &mut |_, _, _| {},
            );
            assert_eq!(ended, End::Goes, "by key {by_key}");
            assert_eq!(got.into_inner(), [(b"y".to_vec(), true)], "by key {by_key}");
        }
    }

    /// The settle under a block ends by its clock, and the frame that shows
    /// the question is kept back for its replaced pictures; then the harness
    /// stops itself (Ctrl-Z), and the kept frame is dropped with the rest.
    /// After `fg`, a key waits for the first frame, which shows the
    /// question; kept back again, it waits for that frame to go.
    #[test]
    fn a_key_after_fg_waits_for_the_held_lines_the_stop_dropped() {
        let until = Rc::new(Cell::new(None));
        let facts = Facts::default();
        let inner = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let lagging = Box::new(Lagging {
            inner,
            until: Rc::clone(&until),
        });
        let (mut pipe, mut term, seen, t0) = settling_on("", lagging);
        let at = t0 + Duration::from_millis(400);
        until.set(Some(at + Duration::from_millis(10)));
        assert!(pipe.frame(&mut One, at).is_empty(), "kept back");
        // Ctrl-Z, then `fg`.
        term.write_all(&pipe.suspend()).unwrap();
        let at = t0 + Duration::from_secs(2);
        term.write_all(&pipe.resume()).unwrap();
        assert!(!seen.borrow().screen().contents().contains(ASK));
        let go = at + Duration::from_secs(1);
        until.set(Some(go));
        let (tx, keys) = mpsc::channel();
        tx.send(b"y".to_vec()).unwrap();
        let mut input = Input::default();
        let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
        let mut send = |bytes: Vec<u8>| {
            let shown = seen.borrow().screen().contents().contains(ASK);
            got.borrow_mut().push((bytes, shown));
            true
        };
        let show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
        assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
        assert!(
            got.borrow().is_empty(),
            "the key waits for the frame kept back"
        );
        assert_eq!(pipe.due(), Some(go));
        until.set(None);
        let ended = turn_end(
            &mut pipe,
            &mut term,
            &mut One,
            &keys,
            &mut input,
            &mut send,
            go,
            &|| go,
            &mut |_, _| {},
            &mut |_, _, _| {},
        );
        assert_eq!(ended, End::Goes);
        assert_eq!(got.into_inner(), [(b"y".to_vec(), true)]);
    }

    /// A frame made while the question under a block settles is kept back
    /// for its replaced pictures, and still holds the question; then a byte
    /// taken at the turn's end, as a lone Esc is. The kept frame is not
    /// written early for it: the byte waits, and goes in the turn that
    /// writes that frame, after the frame that shows the question.
    #[test]
    fn a_key_at_the_turns_end_waits_for_a_frame_kept_while_lines_are_held() {
        let until = Rc::new(Cell::new(None));
        let facts = Facts::default();
        let inner = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let lagging = Box::new(Lagging {
            inner,
            until: Rc::clone(&until),
        });
        let (mut pipe, mut term, seen, t0) = settling_on("", lagging);
        let go = t0 + Duration::from_secs(1);
        until.set(Some(go));
        let at = t0 + Duration::from_millis(50);
        pipe.feed(b"\x1b[24;3Hstatus 2", at);
        let at = t0 + Duration::from_millis(60);
        assert!(pipe.frame(&mut One, at).is_empty(), "kept back");
        assert!(pipe.holding(), "the question is still held");
        let (_tx, keys) = mpsc::channel();
        let mut input = Input::default();
        let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
        let mut send = |bytes: Vec<u8>| {
            let shown = seen.borrow().screen().contents().contains(ASK);
            got.borrow_mut().push((bytes, shown));
            true
        };
        let at = t0 + Duration::from_millis(70);
        let mut show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
        assert!(pass(
            b"\x1b".to_vec(),
            &mut pipe,
            &mut input,
            at,
            &mut show,
            &mut send
        ));
        assert!(got.borrow().is_empty(), "the key waits for the frame kept");
        assert_eq!(pipe.due(), Some(go), "the frame is still kept back");
        until.set(None);
        let ended = turn_end(
            &mut pipe,
            &mut term,
            &mut One,
            &keys,
            &mut input,
            &mut send,
            go,
            &|| go,
            &mut |_, _| {},
            &mut |_, _, _| {},
        );
        assert_eq!(ended, End::Goes);
        assert_eq!(got.into_inner(), [(b"\x1b".to_vec(), true)]);
    }

    /// A key while the question under a block settles, after a resize that
    /// came inside the harness's update: no frame is drawn for the new size
    /// until that update ends, so the key waits for it, and the question is
    /// on screen first. Whether the key was read while the update held the
    /// screen, or taken at the turn's end, as a lone Esc is, and waited.
    #[test]
    fn a_key_waits_for_the_update_that_holds_a_resized_screen() {
        for at_turns_end in [false, true] {
            let (mut pipe, mut term, seen, t0) = settling("");
            let at = t0 + Duration::from_millis(50);
            pipe.feed(b"\x1b[?2026h", at);
            pipe.resize(24, 100, at);
            let (tx, keys) = mpsc::channel();
            let mut input = Input::default();
            let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
            let mut send = |bytes: Vec<u8>| {
                let shown = seen.borrow().screen().contents().contains(ASK);
                got.borrow_mut().push((bytes, shown));
                true
            };
            let at = t0 + Duration::from_millis(60);
            let mut show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            if at_turns_end {
                let key = b"\x1b".to_vec();
                assert!(pass(key, &mut pipe, &mut input, at, &mut show, &mut send));
            } else {
                tx.send(b"\x1b".to_vec()).unwrap();
                assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
            }
            assert!(
                got.borrow().is_empty(),
                "turn's end {at_turns_end}: the key waits for the update's end"
            );
            // The update ends, and the next keys pass draws the frame for
            // the new size, which shows the question, before the key goes.
            let at = t0 + Duration::from_millis(70);
            pipe.feed(b"\x1b[?2026l", at);
            seen.borrow_mut().screen_mut().set_size(24, 100);
            assert!(!seen.borrow().screen().contents().contains(ASK));
            let show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
            assert_eq!(
                got.into_inner(),
                [(b"\x1b".to_vec(), true)],
                "turn's end {at_turns_end}"
            );
        }
    }

    /// A key while the question under a block settles, after the window
    /// narrowed and the harness drew its late frame for the old width, its
    /// cursor past the new last column: no frame is drawn from its screen
    /// for a second at most, so the key waits for that too, and the question
    /// is on screen before it reaches the agent. Whether the key was read
    /// while the screen was held, or taken at the turn's end, as a lone Esc
    /// is, and waited.
    #[test]
    fn a_key_waits_for_a_screen_held_for_the_old_width() {
        for at_turns_end in [false, true] {
            let (mut pipe, mut term, seen, t0) = settling("");
            let at = t0 + Duration::from_millis(50);
            pipe.resize(24, 70, at);
            seen.borrow_mut().screen_mut().set_size(24, 70);
            // The harness's late frame for 80 columns.
            pipe.feed(b"\x1b[24;75H", at + Duration::from_millis(5));
            let (tx, keys) = mpsc::channel();
            let mut input = Input::default();
            let got: RefCell<Vec<(Vec<u8>, bool)>> = RefCell::new(Vec::new());
            let mut send = |bytes: Vec<u8>| {
                let shown = seen.borrow().screen().contents().contains(ASK);
                got.borrow_mut().push((bytes, shown));
                true
            };
            let at = t0 + Duration::from_millis(60);
            let mut show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            if at_turns_end {
                let key = b"\x1b".to_vec();
                assert!(pass(key, &mut pipe, &mut input, at, &mut show, &mut send));
            } else {
                tx.send(b"\x1b".to_vec()).unwrap();
                assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
            }
            assert!(
                !seen.borrow().screen().contents().contains(ASK),
                "turn's end {at_turns_end}: the screen is held"
            );
            assert!(
                got.borrow().is_empty(),
                "turn's end {at_turns_end}: the key waits for the held screen"
            );
            // A second after the late frame the hold ends: the frame then
            // shows the question, and the key goes after it.
            let at = t0 + Duration::from_millis(55) + tiles_term::compose::pipe::SYNC_WAIT;
            if pipe.due().is_some_and(|d| d <= at) {
                let frame = pipe.frame(&mut One, at);
                term.write_all(&frame).unwrap();
            }
            let show = Some((&mut term as &mut dyn Write, &mut One as &mut dyn Deck));
            assert!(typed(&keys, &mut input, &mut pipe, &mut send, at, show));
            assert_eq!(
                got.into_inner(),
                [(b"\x1b".to_vec(), true)],
                "turn's end {at_turns_end}"
            );
        }
    }

    /// Nothing is drawn for a key when no settle holds a line.
    #[test]
    fn a_key_with_nothing_held_goes_at_once_and_draws_nothing() {
        let (mut pipe, mut term, seen, t0) = settling("");
        let mut drawn = Term(Rc::new(RefCell::new(vt100::Parser::new(24, 80, 0))));
        let frame = pipe.frame(&mut One, t0 + Duration::from_millis(400));
        term.write_all(&frame).unwrap();
        assert!(seen.borrow().screen().contents().contains(ASK));
        let mut sent = Vec::new();
        let mut show = Some((&mut drawn as &mut dyn Write, &mut One as &mut dyn Deck));
        let at = t0 + Duration::from_millis(410);
        let mut input = Input::default();
        assert!(pass(
            b"y".to_vec(),
            &mut pipe,
            &mut input,
            at,
            &mut show,
            &mut |b| {
                sent.push(b);
                true
            }
        ));
        assert_eq!(sent, [b"y".to_vec()]);
        assert_eq!(drawn.0.borrow().screen().contents(), "", "no frame");
    }

    /// A pipe on kitty's placeholder route, 8x16 px cells, whose agent asked
    /// every mouse report on its own screen, showing [`One`]'s card settled
    /// in a frame written, with its Download button wanted inside the card
    /// plate's top right: the band, the button's first screen cell (column,
    /// row) and the time.
    fn download_wanted() -> (Pipe, Band, (u16, u16), Duration) {
        use tiles_term::compose::buttons::{Button, Buttons, lay};
        let facts = Facts {
            cell_px: Some((8, 16)),
            ..Facts::default()
        };
        let mut pipe = Pipe::new(
            (24, 80),
            facts.clone(),
            sink::make(Sink::PlaceholderKitty, 0, &facts),
            None,
        );
        let mut text =
            b"\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h\x1b[2J\x1b[HHere it is.\r\n"
                .to_vec();
        for n in 1..=9 {
            text.extend(format!("[tile:a1b2c3 {n:02}/09]\r\n").into_bytes());
        }
        let mut now = Duration::ZERO;
        pipe.feed(&text, now);
        let band = (0..300)
            .find_map(|_| {
                pipe.frame(&mut One, now);
                while pipe.upload().is_some() {}
                now += Duration::from_millis(10);
                pipe.shown()
                    .and_then(|f| f.bands.first().copied())
                    .filter(|b| b.step >= b.steps && !pipe.sending())
            })
            .expect("the card settles");
        // The engine's margins at scale 1: 10 px at the sides, 6 at the top.
        let plate = (
            10,
            6,
            i64::from(band.cols) * 8 - 10,
            i64::from(band.rows) * 16,
        );
        let laid = lay(&band, 80, (8, 16), 1.0, plate, &[Button::Save])
            .expect("Download fits on the card");
        let (col, row) = (laid.targets[0].col, laid.targets[0].row);
        pipe.buttons(Some(Buttons {
            band,
            laid,
            zlib: Arc::new(vec![1]),
        }));
        (pipe, band, (col, row), now)
    }

    /// The turn's end at `now`: what reached the agent.
    fn turn_end_with(
        pipe: &mut Pipe,
        input: &mut Input,
        read: &[u8],
        now: Duration,
    ) -> Vec<Vec<u8>> {
        let (tx, keys) = mpsc::channel();
        tx.send(read.to_vec()).unwrap();
        let mut sent = Vec::new();
        let ended = turn_end(
            pipe,
            &mut Vec::new(),
            &mut One,
            &keys,
            input,
            &mut |b| {
                sent.push(b);
                true
            },
            now,
            &|| now,
            &mut |_, _| {},
            &mut |_, _, _| {},
        );
        assert_eq!(ended, End::Goes);
        sent
    }

    /// The buttons are placed by the frame the turn's end writes, after the
    /// loop handed the input those shown before it, none: a press on
    /// Download read next is kept from the agent and told as Download's
    /// (ADR-247).
    #[test]
    fn a_press_on_a_button_the_frame_just_placed_is_kept_and_told() {
        use tiles_term::compose::buttons::Button;
        let (mut pipe, _, (col, row), now) = download_wanted();
        let mut input = Input::default();
        input.buttons(&pipe.buttons_at());
        assert_eq!(pipe.buttons_at(), [], "not placed before the frame");
        let press = format!(
            "\x1b[<0;{};{}M\x1b[<0;{};{}m",
            col + 1,
            row + 1,
            col + 1,
            row + 1
        );
        let sent = turn_end_with(&mut pipe, &mut input, press.as_bytes(), now);
        let placed: Vec<_> = pipe
            .buttons_at()
            .iter()
            .map(|t| (t.button, t.col, t.row))
            .collect();
        assert_eq!(placed, [(Button::Save, col, row)], "placed");
        assert_eq!(sent, Vec::<Vec<u8>>::new(), "the agent reads none of it");
        assert_eq!(input.clicked(), Some(Button::Save));
    }

    /// Download's pill, y 10 to 32 px into the card on 16 px rows, covers 6
    /// px of the card's first row: a left press there, at Download's
    /// column, reaches the agent, one in the row below is kept.
    #[test]
    fn a_press_in_a_row_the_pill_barely_covers_reaches_the_agent() {
        use tiles_term::compose::buttons::Button;
        let (mut pipe, band, (col, row), now) = download_wanted();
        let now = pipe.due().map_or(now, |d| d.max(now));
        pipe.frame(&mut One, now);
        assert_eq!(row, band.row + 1, "the second row alone");
        let mut input = Input::default();
        input.buttons(&pipe.buttons_at());
        let press = |r: u16| {
            format!(
                "\x1b[<0;{};{}M\x1b[<0;{};{}m",
                col + 1,
                r + 1,
                col + 1,
                r + 1
            )
        };
        let above = press(band.row);
        let sent = turn_end_with(&mut pipe, &mut input, above.as_bytes(), now);
        assert_eq!(sent.concat(), above.as_bytes(), "the agent reads it all");
        assert_eq!(input.clicked(), None);
        let on = press(row);
        let sent = turn_end_with(&mut pipe, &mut input, on.as_bytes(), now);
        assert_eq!(sent, Vec::<Vec<u8>>::new(), "the agent reads none of it");
        assert_eq!(input.clicked(), Some(Button::Save));
    }

    /// Download shows, and the input was handed it; then the agent moves the
    /// card, and the frame the turn's end writes takes the button away: a
    /// left press where it was reaches the agent, and presses nothing.
    #[test]
    fn a_press_where_a_button_was_before_the_frame_took_it_away_reaches_the_agent() {
        let (mut pipe, band, (col, row), now) = download_wanted();
        let now = pipe.due().map_or(now, |d| d.max(now));
        pipe.frame(&mut One, now);
        let mut input = Input::default();
        input.buttons(&pipe.buttons_at());
        assert_eq!(pipe.buttons_at().len(), 1, "shown");
        // A line above the card: it moves a row down.
        pipe.feed(b"\x1b[H\x1b[L", now);
        let now = now + Duration::from_secs(1);
        let press = format!(
            "\x1b[<0;{};{}M\x1b[<0;{};{}m",
            col + 1,
            row + 1,
            col + 1,
            row + 1
        );
        let sent = turn_end_with(&mut pipe, &mut input, press.as_bytes(), now);
        assert!(
            pipe.shown().is_some_and(|f| !f.bands.contains(&band)),
            "the card moved"
        );
        assert_eq!(pipe.buttons_at(), [], "taken away");
        assert_eq!(sent.concat(), press.as_bytes(), "the agent reads it all");
        assert_eq!(input.clicked(), None);
    }
}
