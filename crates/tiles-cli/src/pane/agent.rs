//! The MCP server's side of the pane (ADR-073): opens it beside the agent
//! through [`super::open`], and reads what the user picked over
//! [`super::link`]. One pane at a time belongs to a session.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tiles_mcp::card::Asks;
use tiles_mcp::server::Panes;
use tiles_mcp::{cache, settings};

use super::link::Host;
use super::open::{self, Cmd, Opened, Place, Start};
use super::session::Sessions;
pub use super::wire::Omni;
use super::wire::{Ask, Report, Say};
use crate::harness::RUN_OMNI_ENV;

/// The variable that sets the scale cards are drawn at.
const SCALE_ENV: &str = "TILES_SCALE";

/// How long opening waits for the pane to start.
const START_WAIT: Duration = Duration::from_secs(5);
/// How long it then waits for the first frame; a card whose rows are
/// fetched may take longer, and is said to be loading.
const READY_WAIT: Duration = Duration::from_secs(3);
/// How long the pane has to answer: it answers at once unless it is waiting
/// for rows. One that does not take another card by then is replaced by a
/// new one.
const ANSWER_WAIT: Duration = Duration::from_secs(1);

#[cfg(test)]
thread_local! {
    /// The [`ANSWER_WAIT`] a unit test set for its own thread, if any.
    static TEST_ANSWER_WAIT: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

/// [`ANSWER_WAIT`], or in a unit test the wait it set for its own thread.
fn answer_wait() -> Duration {
    #[cfg(test)]
    if let Some(wait) = TEST_ANSWER_WAIT.get() {
        return wait;
    }
    ANSWER_WAIT
}
/// How often a wait for the pane looks whether its process still runs.
const LOOK: Duration = Duration::from_millis(100);
/// How long a terminal's command may take.
const RUN_WAIT: Duration = Duration::from_secs(8);
/// Most output kept from a terminal's command.
const RUN_OUTPUT: u64 = 1 << 20;

/// The pane that shows card `id` on the line at `address`, as a split is
/// given it; [`by_hand`] is what the user is given to run. Its variables
/// make the pane read the cards and settings this process does, wherever the
/// split's own environment would put them, and use Omni or not as it does
/// (ADR-071). None holds a secret or tells one Omni from another, since the
/// model reads the command where the user runs it.
fn start(tiles: &str, id: &str, address: &str, env: &dyn Fn(&str) -> Option<String>) -> Start {
    let dir = |dir: Option<PathBuf>| {
        let dir = std::path::absolute(dir?).ok()?;
        Some(dir.to_str()?.to_string())
    };
    let config = settings::path(env).and_then(|p| p.parent().map(PathBuf::from));
    let vars = [
        (cache::ENV_CACHE_DIR, dir(cache::default_dir(env))),
        (settings::ENV_CONFIG_DIR, dir(config)),
        ("TILES_THEME", env("TILES_THEME")),
        (SCALE_ENV, env(SCALE_ENV)),
        (RUN_OMNI_ENV, env(RUN_OMNI_ENV)),
    ];
    Start {
        vars: vars
            .into_iter()
            .filter_map(|(k, v)| Some(format!("{k}={}", v.filter(|v| !v.is_empty())?)))
            .collect(),
        program: [tiles, "pane", id].map(String::from).into(),
        address: address.to_string(),
    }
}

/// Whether a shell whose `PATH` is `path` runs `this` as `tiles`: the first
/// file of that name it can run is the same file, such as Homebrew's link to
/// it. A folder named from where the shell stands says nothing here.
fn runs_as_tiles(path: &str, this: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    let id = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    for dir in std::env::split_paths(path) {
        if !dir.is_absolute() {
            return false;
        }
        let named = dir.join("tiles");
        if crate::shell::runnable(&named) {
            return id(this).is_some_and(|here| id(&named) == Some(here));
        }
    }
    false
}

/// `start`, [`start`]'s command for `tiles`, as the user is given it to run
/// by hand: the shortest that starts the same pane from a shell of their
/// own, where a typed line wraps and is retyped by eye (ADR-203). `tiles`
/// goes by its name where this process's `PATH` leads to it first. A
/// variable is left out only where a pane started without it does the same
/// from any shell: [`RUN_OMNI_ENV`] at `0`, since a session started without
/// Omni draws no card whose rows come from Omni and tells its pane none to
/// ask (ADR-071). The session's scale always stays, at 2 as well: a pane
/// started without one finds its own as `tiles run` does (ADR-179), from
/// the terminal it is started in, the Mac's displays and the saved setting,
/// and this process cannot vouch that it finds the session's.
/// The cache and settings directories always stay, whatever their value:
/// Codex starts its MCP servers with a trimmed environment, so this process
/// cannot vouch that the user's shell would find the same `XDG_*`
/// directories. The line's address always stays too: nothing else names
/// this session's line, and its token is what lets a pane take it
/// ([`super::link`]). A split keeps the whole command, since a terminal
/// starts it in an environment of its own.
fn by_hand(start: &Start, tiles: &Path, env: &dyn Fn(&str) -> Option<String>) -> Start {
    let says_something = |var: &String| match var.split_once('=') {
        Some((RUN_OMNI_ENV, value)) => value != "0",
        _ => true,
    };
    let mut program = start.program.clone();
    if let Some(first) = program.first_mut()
        && env("PATH").is_some_and(|path| runs_as_tiles(&path, tiles))
    {
        *first = "tiles".to_string();
    }
    Start {
        vars: start
            .vars
            .iter()
            .filter(|v| says_something(v))
            .cloned()
            .collect(),
        program,
        address: start.address.clone(),
    }
}

/// Runs `cmd` with nothing on its standard input, within [`RUN_WAIT`].
pub fn run(cmd: &Cmd) -> Result<String, String> {
    use std::io::Read as _;
    let name =
        tiles_term::sanitize::line(cmd.program.rsplit('/').next().unwrap_or(&cmd.program), 40);
    let mut child = Command::new(&cmd.program)
        .args(&cmd.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| format!("{name} could not be run"))?;
    // Read on threads, so a command that says much never fills its pipe and
    // one that leaves a child holding it never holds this process.
    let (tx, rx) = std::sync::mpsc::channel();
    if let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) {
        let keep = |which: bool, from: Box<dyn std::io::Read + Send>| {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let _ = from.take(RUN_OUTPUT).read_to_end(&mut text);
                let _ = tx.send((which, text));
            });
        };
        keep(true, Box::new(out));
        keep(false, Box::new(err));
    }
    drop(tx);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < RUN_WAIT => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} {}", open::NO_ANSWER));
            }
        }
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok((true, text)) => out = text,
            Ok((false, text)) => err = text,
            Err(_) => break,
        }
    }
    if status.success() {
        return Ok(String::from_utf8_lossy(&out).into_owned());
    }
    let said = tiles_term::sanitize::line(String::from_utf8_lossy(&err).trim(), 200);
    Err(if said.is_empty() {
        format!("{name} failed")
    } else {
        format!("{name} failed: {said}")
    })
}

/// Another card the pane was asked to show.
struct Turn {
    /// The question's number.
    n: u64,
    card: String,
    /// The pane read the question.
    taken: bool,
}

/// A card the pane could not show.
struct Kept {
    card: String,
    why: String,
    /// The reason is the pane's own, so another one may show it.
    elsewhere: bool,
}

impl Kept {
    /// What a read tells of it, saying the pane stays on card `stays` where
    /// that is this session's.
    fn note(&self, stays: Option<&str>) -> String {
        let stays = stays
            .map(|card| format!(", so the pane stays on card {card}"))
            .unwrap_or_default();
        let elsewhere = if self.elsewhere {
            format!(
                "; {} opens it in a pane of its own",
                tiles_mcp::pane::OPEN_TOOL
            )
        } else {
            String::new()
        };
        format!(
            "Card {} could not be shown{stays}: {}{elsewhere}",
            self.card, self.why
        )
    }
}

/// What was picked on a card that is no longer shown.
struct Past {
    card: String,
    report: Report,
    /// The pane gave it as the card went; else it is what was read last
    /// before that.
    whole: bool,
    /// The card it was is the one shown again in its place.
    again: bool,
    /// The agent was told it.
    told: bool,
}

impl Past {
    /// One part of what is told once, its first line naming the card, or
    /// nothing where nothing was picked.
    fn words(&self) -> Option<String> {
        let (card, picked) = (&self.card, self.report.picked());
        match (picked, self.whole) {
            (true, true) => Some(self.report.words_before(card, self.again)),
            (true, false) => Some(format!(
                "{}\nWhat they picked on it since could not be read; ask them.",
                self.report.words_before(card, self.again)
            )),
            (false, false) => Some(format!(
                "What the user picked on card {card} could not be read; ask them."
            )),
            (false, true) => None,
        }
    }
}

/// How the open pane took another card.
enum Turned {
    /// The agent is told this, and nothing has to be opened.
    Done(String),
    /// There is no pane.
    NoPane,
    /// It stays on its own card for this reason, which a new pane may not
    /// have.
    Elsewhere(String),
}

/// The pane this session opened.
#[allow(clippy::struct_excessive_bools)] // Four facts, none of them a step of another.
struct Open {
    host: Host,
    /// The card it shows.
    card: String,
    /// The card it was asked to show instead, until it says how that went.
    turn: Option<Turn>,
    /// A card it could not show, until the agent is told.
    kept: Option<Kept>,
    /// The card it said only another pane may show, and why.
    cannot: Option<(String, String)>,
    /// It knows the Omni the session uses.
    knows_omni: bool,
    /// What was picked on the card it shows, as last read.
    seen: Option<Report>,
    /// What was picked on the card it showed before, until another takes
    /// its place.
    past: Option<Past>,
    /// The question it last gave [`Open::past`] with.
    past_at: u64,
    /// The same of the cards before that one.
    owed: Vec<String>,
    /// What was picked on it was told as it goes, for another to take its
    /// place.
    parted: bool,
    /// The pane's process, once it said hello.
    pid: Option<u32>,
    /// Whether the first frame is up.
    ready: bool,
    /// What it last said of itself; once it ended, that stays.
    stands: Standing,
    /// The last question's number.
    asked: u64,
    /// It was asked to close, for another card.
    closing: bool,
    /// It was opened by an earlier session, which asked it its questions up
    /// to this one: nothing of it is told, and it is this session's once it
    /// shows a card this session asked for.
    earlier: Option<u64>,
}

/// How a pane stands once what it said was read.
#[derive(Clone)]
enum Standing {
    /// It runs, as far as its line says.
    On,
    /// It ended; why, when it was an error.
    Over(Option<String>),
}

impl Open {
    /// Reads what the pane said, waiting up to `within` for the first of
    /// it, and returns how it stands and the answer to the last question.
    fn hear(&mut self, within: Duration) -> (Standing, Option<Report>) {
        if matches!(self.stands, Standing::Over(_)) {
            return (self.stands.clone(), None);
        }
        let mut answer = None;
        for say in self.host.listen(within) {
            match say {
                Say::Hello { pid, token, card } => {
                    if self.pid.is_none() && token == self.host.token() && card == self.card {
                        self.pid = Some(pid);
                    }
                }
                _ if self.pid.is_none() => {}
                Say::Ready => self.ready = true,
                Say::State { n, card, report } if n == self.asked && card == self.card => {
                    // It gives the card before only where something was
                    // picked on it.
                    if self.past_at != n
                        && let Some(past) = self.past.as_mut()
                    {
                        past.report.picks.clear();
                        past.report.left_out = 0;
                        past.whole = true;
                    }
                    self.seen = Some(report.clone());
                    answer = Some(report);
                }
                Say::Before { n, card, report } if n == self.asked => {
                    if let Some(past) = self.past.as_mut().filter(|p| p.card == card) {
                        past.report = report;
                        past.whole = true;
                        self.past_at = n;
                    }
                }
                Say::Taken { n } => {
                    if let Some(turn) = self.turn.as_mut().filter(|t| t.n == n) {
                        turn.taken = true;
                    }
                }
                Say::Shown { n } => {
                    if let Some(turn) = self.turn.take_if(|t| t.n == n) {
                        if let Some(last) = self.earlier {
                            self.card = turn.card;
                            self.seen = None;
                            self.earlier = (n <= last).then_some(last);
                            continue;
                        }
                        let past = self.past.take().filter(|p| !p.told);
                        self.owed.extend(past.and_then(|p| p.words()));
                        let again = turn.card == self.card;
                        self.past = Some(Past {
                            card: std::mem::replace(&mut self.card, turn.card),
                            report: self.seen.take().unwrap_or_default(),
                            whole: false,
                            again,
                            told: false,
                        });
                    }
                }
                Say::Kept { n, why, elsewhere } => {
                    if let Some(turn) = self.turn.take_if(|t| t.n == n)
                        && self.earlier.is_none_or(|last| n > last)
                    {
                        let why = tiles_term::sanitize::line(&why, 400);
                        self.cannot = elsewhere.then(|| (turn.card.clone(), why.clone()));
                        self.kept = Some(Kept {
                            card: turn.card,
                            why,
                            elsewhere,
                        });
                    }
                }
                Say::State { .. } | Say::Before { .. } => {}
                Say::Failed { why } => {
                    self.stands = Standing::Over(Some(tiles_term::sanitize::line(&why, 400)));
                }
                Say::Closed => self.stands = Standing::Over(None),
            }
        }
        match self.stands {
            Standing::On => (Standing::On, answer),
            Standing::Over(_) => (self.stands.clone(), None),
        }
    }

    /// Hears the pane until `done`, its end, or `within`.
    fn hear_until(&mut self, within: Duration, done: impl Fn(&Self) -> bool) -> Standing {
        let start = Instant::now();
        loop {
            if let (Standing::Over(why), _) = self.hear(Duration::ZERO) {
                return Standing::Over(why);
            }
            let Some(left) = within.checked_sub(start.elapsed()) else {
                return Standing::On;
            };
            if done(self) {
                return Standing::On;
            }
            if let (Standing::Over(why), _) = self.hear(left.min(LOOK)) {
                return Standing::Over(why);
            }
        }
    }

    /// Asks the pane what the user picked; `None` when it does not answer in
    /// [`ANSWER_WAIT`].
    fn read(&mut self, shared: &[String]) -> (Standing, Option<Report>) {
        let start = Instant::now();
        self.asked += 1;
        self.host.ask(&Ask::State {
            n: self.asked,
            shared: shared.to_vec(),
        });
        while let Some(left) = answer_wait().checked_sub(start.elapsed()) {
            let (now, answer) = self.hear(left);
            if answer.is_some() || matches!(now, Standing::Over(_)) {
                return (now, answer);
            }
        }
        (Standing::On, None)
    }

    /// What was picked on the cards shown before this one, the first time.
    fn tell(&mut self) -> Vec<String> {
        if let Some(past) = self.past.as_mut().filter(|p| !p.told) {
            past.told = true;
            self.owed.extend(past.words());
        }
        std::mem::take(&mut self.owed)
    }

    /// Whether card `card` is the one it shows or the one it showed before,
    /// for this session.
    fn shows(&self, card: &str) -> bool {
        self.earlier.is_none()
            && (self.card == card || self.past.as_ref().is_some_and(|p| p.card == card))
    }

    /// The card it shows, where this session opened it or had it shown.
    fn mine(&self) -> Option<&str> {
        self.earlier.is_none().then_some(self.card.as_str())
    }

    /// Where the pane is said to be: on the card it shows, or before, where
    /// an earlier session opened it.
    fn on(&self) -> String {
        self.mine()
            .map_or_else(|| " before".into(), |card| format!(" on card {card}"))
    }

    /// Forgets all it knows of what was picked, for a new session.
    fn forget(&mut self) {
        self.earlier = Some(self.asked);
        self.seen = None;
        self.past = None;
        self.owed.clear();
        self.kept = None;
        self.cannot = None;
    }

    /// What was picked on card `card`, where it is the one it shows, as `now`
    /// says, or the one it showed before: the words not said of it yet, and
    /// the picks as JSON.
    fn asked(
        &mut self,
        card: Option<&str>,
        now: &Report,
    ) -> Option<(Option<String>, serde_json::Value)> {
        let card = card.filter(|_| self.earlier.is_none())?;
        if card == self.card {
            return Some((None, now.by_card(card)));
        }
        let past = self.past.as_mut().filter(|p| p.card == card)?;
        past.told = true;
        let words = if past.report.picked() {
            past.words()
        } else {
            Some(format!(
                "Nothing was picked on card {card}, shown before it."
            ))
        };
        Some((words, past.report.by_card(card)))
    }

    /// The same as the pane goes, and what was picked on the card it shows,
    /// as just read where `read` says so. Nothing where it never showed one.
    fn part(&mut self, read: bool) -> Vec<String> {
        if std::mem::replace(&mut self.parted, true) || !self.ready || self.earlier.is_some() {
            return Vec::new();
        }
        let mut out = self.tell();
        let last = Past {
            card: self.card.clone(),
            report: self.seen.take().unwrap_or_default(),
            whole: read,
            again: false,
            told: false,
        };
        out.extend(last.words());
        out
    }

    /// Whether it ended, or its process did, or its command was never run.
    fn gone(&mut self) -> bool {
        matches!(self.hear(Duration::ZERO).0, Standing::Over(_)) || !self.runs()
    }

    /// What the agent is told of the pane, whether it is over, and the picks
    /// on card `card` as JSON where it shows or showed it. What is told only
    /// once goes on `told`, one part each.
    fn said(
        &mut self,
        shared: &[String],
        card: Option<&str>,
        told: &mut Vec<String>,
    ) -> (String, bool, Option<serde_json::Value>) {
        let mut stands = self.hear(Duration::ZERO).0;
        if matches!(stands, Standing::On) && self.ready {
            let (now, answer) = self.read(shared);
            if let Some(report) = answer {
                let (words, json) = self.asked(card, &report).unzip();
                if let Some(kept) = self.kept.take() {
                    told.push(kept.note(Some(&self.card)));
                }
                told.extend(self.tell());
                told.extend(words.flatten());
                return (report.words(&self.card), false, json);
            }
            stands = now;
        }
        let gone = matches!(stands, Standing::Over(_)) || !self.runs();
        let untold = if gone { self.tell() } else { Vec::new() };
        let card = &self.card;
        match stands {
            Standing::Over(Some(why)) => {
                told.push(format!("The pane on card {card} closed: {why}"));
                told.extend(untold);
                (String::new(), true, None)
            }
            Standing::Over(None) => {
                told.push(format!("The user closed the pane on card {card}."));
                told.extend(untold);
                (String::new(), true, None)
            }
            Standing::On if self.pid.is_none() => (
                format!(
                    "The pane on card {card} has not started; the user has not run its command yet."
                ),
                false,
                None,
            ),
            Standing::On if !gone && !self.ready => (
                format!(
                    "The pane on card {card} is still loading its rows; ask again in a moment."
                ),
                false,
                None,
            ),
            Standing::On if !gone => (
                match self.turn.as_ref().filter(|t| t.taken) {
                    Some(next) => format!(
                        "The pane is loading card {}, and shows card {card} until it is drawn; ask \
                         again in a moment.",
                        next.card
                    ),
                    None => format!(
                        "The pane on card {card} is busy, perhaps waiting for rows; ask again in a \
                         moment."
                    ),
                },
                false,
                None,
            ),
            Standing::On => {
                told.push(format!("The pane on card {card} is gone."));
                told.extend(untold);
                (String::new(), true, None)
            }
        }
    }

    /// Whether the pane's process still runs.
    fn runs(&self) -> bool {
        self.pid
            .and_then(|p| i32::try_from(p).ok())
            .and_then(rustix::process::Pid::from_raw)
            .is_some_and(|p| rustix::process::test_kill_process(p).is_ok())
    }
}

/// A session's pane. It outlives the session, since it is the user's, who
/// closes it; it sees its line go and stops answering.
pub struct Agent<'a> {
    env: &'a dyn Fn(&str) -> Option<String>,
    run: &'a open::Run<'a>,
    tiles: PathBuf,
    omni: Option<Omni>,
    open: RefCell<Option<Open>>,
    /// The pane before it, until it is closed: not before the new one's line
    /// is up, so a card the user asked for never costs the one they have.
    old: RefCell<Option<Open>>,
    /// What was picked on panes that went, until the agent is told: one
    /// part each, a card's picks or a note, its first line naming its card.
    owed: RefCell<Vec<String>>,
}

impl<'a> Agent<'a> {
    /// A session with no pane yet, which reads `env`, runs a terminal's
    /// commands through `run` and uses the Omni `omni`, if any.
    pub fn new(
        env: &'a dyn Fn(&str) -> Option<String>,
        run: &'a open::Run<'a>,
        tiles: PathBuf,
        omni: Option<Omni>,
    ) -> Self {
        Self {
            env,
            run,
            tiles,
            omni,
            open: RefCell::new(None),
            old: RefCell::new(None),
            owed: RefCell::default(),
        }
    }

    /// `first`, what is owed, and `then`, each on a line of its own, in a
    /// result's `room` characters ([`tiles_mcp::pane::room`]). What is owed
    /// is told once, so it is never cut: where it does not fit, what is held
    /// back stays owed and the words say the next read tells it. It comes
    /// ahead of `then`, the words of the shown card, which keep their room
    /// unless they need more than half of it; then what is owed has that
    /// half, so each answer tells some of it.
    fn with_owed(&self, first: &str, then: &str, room: usize) -> String {
        let owed = self.owed.take();
        let whole = lines(first, &owed, then);
        if whole.chars().count() <= room {
            return whole;
        }
        let more = format!(
            "(The rest comes with the next {}.)",
            tiles_mcp::pane::STATE_TOOL
        );
        let marks = more.chars().count() + tiles_mcp::pane::CUT.chars().count() + 1;
        let room = room.saturating_sub(first.chars().count() + marks);
        let budget = room.saturating_sub(then.chars().count() + 1).max(room / 2);
        let (mut told, held) = split(owed, budget);
        if !held.is_empty() {
            told.push(more);
        }
        *self.owed.borrow_mut() = held;
        lines(first, &told, then)
    }

    /// Drops a pane that ended or whose command was never run, and takes the
    /// one before it for the session's where that one is still there.
    fn tidy(&self) {
        let (mut open, mut old) = (self.open.borrow_mut(), self.old.borrow_mut());
        if open.as_mut().is_some_and(Open::gone)
            && let Some(mut pane) = open.take()
        {
            let mut out = pane.tell();
            if let (false, None, Standing::Over(Some(why))) =
                (pane.ready, pane.earlier, &pane.stands)
            {
                out.push(format!("The pane on card {} closed: {why}.", pane.card));
            }
            self.owed.borrow_mut().extend(out);
        }
        if old.as_mut().is_some_and(Open::gone)
            && let Some(mut pane) = old.take()
        {
            self.owed.borrow_mut().extend(pane.part(false));
        }
        if open.is_none() {
            *open = old.take();
        }
    }

    /// Closes the pane before the open one once its picks were read, and says
    /// where it does not go at once. Where `asked` names a card it shows or
    /// showed, that card's picks as JSON go in its place.
    fn close_old(
        &self,
        shared: &[String],
        asked: Option<(&str, &mut Option<serde_json::Value>)>,
    ) -> Option<String> {
        let mut slot = self.old.borrow_mut();
        let old = slot.as_mut()?;
        let mut over = old.gone();
        if !over {
            if !old.closing {
                // A card it took too late is shown first, and then says what
                // was picked on the one before.
                if old.turn.as_ref().is_some_and(|t| t.taken) {
                    old.hear_until(answer_wait(), |p| p.turn.is_none() || !p.runs());
                }
                let now = if old.ready { old.read(shared).1 } else { None };
                let (card, json) = asked.unzip();
                let (words, read) = now.as_ref().and_then(|now| old.asked(card, now)).unzip();
                let mut owed = self.owed.borrow_mut();
                owed.extend(old.part(now.is_some()));
                owed.extend(words.flatten());
                drop(owed);
                if let Some(json) = json {
                    *json = read;
                }
                old.closing = old.host.ask(&Ask::Close);
            }
            let stands = old.hear_until(answer_wait(), |p| !p.runs());
            over = matches!(stands, Standing::Over(_)) || !old.runs();
        }
        if over {
            self.owed.borrow_mut().extend(old.part(false));
            *slot = None;
            return None;
        }
        Some(format!(
            "the pane{} is busy and {}",
            old.on(),
            if old.closing {
                "will close by itself once it is free"
            } else {
                "did not close; ask the user to close it with q"
            }
        ))
    }

    /// Lets go of the pane before the open one, which shows its card by then;
    /// one that does not, after [`READY_WAIT`], stands in the way of a third.
    fn one_pane(&self, shared: &[String]) -> Result<(), String> {
        if self.old.borrow().is_none() {
            return Ok(());
        }
        if let Some(pane) = self.open.borrow_mut().as_mut() {
            pane.hear_until(READY_WAIT, |p| p.ready || !p.runs());
        }
        self.tidy();
        let Some(old) = self.old.borrow().as_ref().map(Open::on) else {
            return Ok(());
        };
        if let Some(pane) = self.open.borrow().as_ref().filter(|p| !p.ready) {
            let card = pane
                .mine()
                .map(|c| format!(" card {c}"))
                .unwrap_or_default();
            return Err(format!(
                "the pane is still loading{card}, and the one{old} stays open until it is drawn; \
                 try again in a moment"
            ));
        }
        self.close_old(shared, None);
        Ok(())
    }

    /// Has the open pane show card `id` in place of its own. One card at a
    /// time is asked for, and only of a pane that just said what was picked on
    /// the one it shows: a card overtaken by the next would take the picks on
    /// the one before it along, and the reason it did not come.
    fn turn(&self, id: &str, asks: Asks, shared: &[String]) -> Result<Turned, String> {
        let mut slot = self.open.borrow_mut();
        let Some(pane) = slot.as_mut() else {
            return Ok(Turned::NoPane);
        };
        let went = |slot: &mut Option<Open>| {
            // Closed by the user, or killed, as it changed.
            if let Some(mut pane) = slot.take() {
                self.owed.borrow_mut().extend(pane.part(false));
            }
            Ok(Turned::NoPane)
        };
        let loading = |pane: &Open| {
            let next = pane.turn.as_ref().filter(|t| t.taken)?;
            let card = if pane.earlier.is_none_or(|last| next.n > last) {
                format!(" card {}", next.card)
            } else {
                String::new()
            };
            Some(Err(format!(
                "the pane is still loading{card}; try again in a moment"
            )))
        };
        if loading(pane).is_some() {
            pane.hear_until(READY_WAIT, |p| p.turn.is_none() || !p.runs());
            if pane.gone() {
                return went(&mut slot);
            }
            if let Some(refused) = loading(pane) {
                return refused;
            }
        }
        if let Some(kept) = pane.kept.take_if(|k| k.card != id) {
            self.owed.borrow_mut().push(format!(
                "Card {} could not be shown: {}.",
                kept.card, kept.why
            ));
        }
        if let Some((_, why)) = pane.cannot.as_ref().filter(|(card, _)| card == id) {
            pane.kept = None;
            return Ok(Turned::Elsewhere(why.clone()));
        }
        let busy = || Ok(Turned::Elsewhere("it did not answer".into()));
        if pane.read(shared).1.is_none() {
            return if pane.gone() { went(&mut slot) } else { busy() };
        }
        if let Some(refused) = loading(pane) {
            return refused;
        }
        // One it never took was dropped, since it answered after it.
        pane.turn = None;
        let old = pane.card.clone();
        let before = pane.earlier.is_none().then_some(old.as_str());
        if let Some(omni) = self.omni.as_ref().filter(|_| asks.omni)
            && !pane.knows_omni
        {
            pane.knows_omni = pane.host.ask(&Ask::Omni(omni.clone()));
        }
        pane.kept = None;
        pane.asked += 1;
        pane.turn = Some(Turn {
            n: pane.asked,
            card: id.to_string(),
            taken: false,
        });
        pane.host.ask(&Ask::Show {
            n: pane.asked,
            card: id.to_string(),
        });
        pane.hear_until(answer_wait(), |p| {
            p.turn.as_ref().is_none_or(|t| t.taken) || !p.runs()
        });
        pane.hear_until(READY_WAIT, |p| {
            p.turn.as_ref().is_none_or(|t| !t.taken) || !p.runs()
        });
        if pane.gone() {
            return went(&mut slot);
        }
        match &pane.turn {
            Some(turn) if turn.taken => {
                self.owed.borrow_mut().extend(pane.tell());
                return Ok(Turned::Done(took(id, before, true)));
            }
            Some(_) => return busy(),
            None => {}
        }
        if let Some(kept) = pane.kept.take() {
            if kept.elsewhere {
                return Ok(Turned::Elsewhere(kept.why));
            }
            let stays = before
                .map(|old| format!(", so the pane stays on card {old}"))
                .unwrap_or_default();
            return Err(format!("card {id} could not be shown{stays}: {}", kept.why));
        }
        let text = took(id, before, false);
        if pane.read(shared).1.is_some() {
            self.owed.borrow_mut().extend(pane.tell());
        }
        Ok(Turned::Done(text))
    }

    /// Opens a new pane on card `id`: the pane, and where it is or what the
    /// user has to run.
    fn start(&self, place: Place, id: &str, asks: Asks) -> Result<(Open, String), String> {
        let host = Host::new()?;
        let tiles = self.tiles.to_str().ok_or("tiles is at no plain path")?;
        let start = start(tiles, id, &host.address(), self.env);
        // The split's whole command is checked, so one that cannot be a
        // line is refused as before; the user's is never longer.
        let line = tiles_term::shell::line(&start.words())
            .and_then(|_| tiles_term::shell::line(&by_hand(&start, &self.tiles, self.env).words()))
            .ok_or("the path of tiles or its cache holds a character no command line can")?;
        let omni = self.omni.clone().filter(|_| asks.omni);
        let knows_omni = omni.is_some();
        if let Some(omni) = omni
            && !host.ask(&Ask::Omni(omni))
        {
            return Err("the line to the pane took nothing".into());
        }
        let mut pane = Open {
            host,
            card: id.to_string(),
            turn: None,
            kept: None,
            cannot: None,
            knows_omni,
            seen: None,
            past: None,
            past_at: 0,
            owed: Vec::new(),
            parted: false,
            pid: None,
            ready: false,
            stands: Standing::On,
            asked: 0,
            closing: false,
            earlier: None,
        };
        let name = place.name();
        let at = place.beside();
        let by_hand = place.by_hand();
        let text = match open::open(place, &start, self.env, self.run, std::process::id()) {
            Opened::ByHand(why) => format!(
                "Tiles could not split {name}: {}. Ask the user to open {by_hand} and run this \
                 command there, exactly as written:\n\n{line}\n\nOnce it runs, {} reads what \
                 they pick.",
                tiles_term::sanitize::line(&why, 300),
                tiles_mcp::pane::STATE_TOOL,
            ),
            opened @ (Opened::Split | Opened::Kept(_) | Opened::Unanswered) => {
                // Ghostty keeps its split open after the pane, so the pane
                // closes it as it ends, and is told here which one it is in.
                if let Opened::Kept(kept) = &opened {
                    pane.host.ask(&Ask::Split {
                        ghostty: kept.ghostty,
                        terminal: kept.terminal.clone(),
                    });
                }
                let mut stands = pane.hear_until(START_WAIT, |p| p.pid.is_some());
                if pane.pid.is_some() && matches!(stands, Standing::On) {
                    stands = pane.hear_until(READY_WAIT, |p| p.ready || !p.runs());
                }
                match stands {
                    Standing::Over(why) => {
                        return Err(format!(
                            "the pane closed: {}",
                            why.unwrap_or_else(|| "it was closed as it opened".into())
                        ));
                    }
                    Standing::On if pane.pid.is_some() && !pane.runs() => {
                        return Err("the pane closed: it ended as it opened".into());
                    }
                    Standing::On if pane.ready => {
                        format!("The pane is open on card {id}, {at} in {name}.")
                    }
                    Standing::On if pane.pid.is_some() => format!(
                        "The pane is open on card {id}, {at} in {name}, and is still loading its \
                         rows."
                    ),
                    Standing::On if opened == Opened::Unanswered => format!(
                        "Tiles asked {name} for a split, and it did not answer in time, so a \
                         split may have opened with no pane started in it yet. If the user sees \
                         no pane {at}, ask them to open {by_hand} and run this command there, \
                         exactly as written:\n\n{line}\n\nOnce it runs, {} reads what they \
                         pick.",
                        tiles_mcp::pane::STATE_TOOL,
                    ),
                    Standing::On => format!(
                        "{name} opened a split, and the pane in it has not started yet. If the \
                         user sees none, ask them to run this command in a split, exactly as \
                         written:\n\n{line}\n\nOnce it runs, {} reads what they pick.",
                        tiles_mcp::pane::STATE_TOOL,
                    ),
                }
            }
        };
        Ok((pane, text))
    }

    /// Opens a new pane on card `id` beside the one that stays on its own card
    /// for the reason `why`, which is closed once the new one shows its card.
    fn replace(
        &self,
        place: Place,
        id: &str,
        asks: Asks,
        shared: &[String],
        why: &str,
    ) -> Result<String, String> {
        // Two at most: one that does not go stands in the way of a third.
        if let Some(busy) = self.close_old(shared, None) {
            return Err(format!("{busy}; try again then"));
        }
        let open = self.open.borrow();
        let on = open.as_ref().map(Open::on).unwrap_or_default();
        let stays = open.as_ref().and_then(Open::mine).map_or_else(
            || "the pane before stays open".into(),
            |old| format!("the pane stays on card {old}"),
        );
        drop(open);
        let (pane, text) = self.start(place, id, asks).map_err(|e| {
            format!(
                "the open pane could not take card {id} ({why}), nor could a new one ({e}); \
                 {stays}"
            )
        })?;
        let ready = pane.ready;
        let was = self.open.replace(Some(pane));
        self.old.replace(was);
        let mut out = format!("The open pane could not take card {id}: {why}. {text}");
        if ready {
            let went = match self.close_old(shared, None) {
                None => format!(" The pane{on} was closed."),
                Some(busy) => format!(" But {busy}."),
            };
            out.push_str(&went);
        } else {
            let stays = format!("\n\nThe pane{on} stays open until that one starts.");
            out.push_str(&stays);
        }
        Ok(out)
    }
}

/// A new session of the add-on whose pane this is is told nothing of what
/// was picked on the panes before it, nor which cards they show, and its
/// first card takes the split of the one open.
impl Sessions for Agent<'_> {
    fn forget(&self) {
        self.owed.take();
        for slot in [&self.open, &self.old] {
            if let Some(pane) = slot.borrow_mut().as_mut() {
                pane.forget();
            }
        }
    }
}

impl Panes for Agent<'_> {
    fn open(&self, id: &str, asks: Asks, shared: &[String]) -> Result<String, String> {
        if !tiles_term::block::is_card_id(id) {
            return Err("not a card id".into());
        }
        let place = Place::of(self.env)?;
        self.tidy();
        self.one_pane(shared)?;
        let text = match self.turn(id, asks, shared)? {
            Turned::Done(text) => text,
            Turned::Elsewhere(why) => self.replace(place, id, asks, shared, &why)?,
            Turned::NoPane => {
                let (pane, text) = self.start(place, id, asks)?;
                self.open.replace(Some(pane));
                text
            }
        };
        Ok(self.with_owed(&text, "", tiles_mcp::pane::room(None)))
    }

    fn shows(&self, id: &str) -> bool {
        // A pane that said hello is up, whether it shows the card yet or is
        // still loading it; one whose command the user has yet to run, or
        // whose split has not started, is not.
        self.open.borrow().as_ref().is_some_and(|pane| {
            let takes = pane.turn.as_ref().is_some_and(|t| t.taken && t.card == id);
            (pane.card == id || takes) && pane.pid.is_some() && pane.runs()
        })
    }

    fn state(
        &self,
        card: Option<&str>,
        shared: &[String],
    ) -> Result<(String, Option<serde_json::Value>), String> {
        // A pane an earlier session opened is none of this one's, but for a
        // card this one asked it to show.
        let earlier = self.open.borrow_mut().as_mut().and_then(|p| {
            p.hear(Duration::ZERO);
            let last = p.earlier?;
            if let Some(kept) = p.kept.take() {
                return Some(kept.note(None));
            }
            let next = p
                .turn
                .as_ref()
                .filter(|t| t.n > last && t.taken && p.runs());
            Some(next.map_or_else(none_opened, |t| {
                format!(
                    "The pane is loading card {}; ask again in a moment.",
                    t.card
                )
            }))
        });
        if let Some(text) = earlier {
            return Ok((self.with_owed(&text, "", tiles_mcp::pane::room(None)), None));
        }
        if let Some(card) = card {
            let shows =
                |p: &RefCell<Option<Open>>| p.borrow().as_ref().is_some_and(|p| p.shows(card));
            if !shows(&self.open)
                && !shows(&self.old)
                && let Some(now) = self.open.borrow().as_ref().map(|p| p.card.clone())
            {
                return Err(format!("the pane shows card {now}, not card {card}"));
            }
        }
        // The pane before this one is let go once this one shows its card.
        let up = self.open.borrow_mut().as_mut().is_some_and(|p| {
            p.hear(Duration::ZERO);
            p.ready && p.runs()
        });
        let mut json = None;
        if up {
            self.close_old(shared, card.map(|c| (c, &mut json)));
        }
        let mut slot = self.open.borrow_mut();
        let Some(pane) = slot.as_mut() else {
            let room = tiles_mcp::pane::room(json.as_ref());
            return Ok((self.with_owed(&none_opened(), "", room), json));
        };
        let (mut text, over, asked) = pane.said(shared, card, &mut self.owed.borrow_mut());
        json = asked.or(json);
        if over {
            *slot = None;
        }
        // While this one has not started, or has ended, the one before it is
        // what the user sees.
        let old = (!up)
            .then(|| self.old.borrow_mut().take_if(|p| p.earlier.is_none()))
            .flatten();
        if let Some(mut old) = old {
            let (said, gone, asked) = old.said(shared, card, &mut self.owed.borrow_mut());
            json = json.or(asked);
            if !text.is_empty() && !said.is_empty() {
                text.push('\n');
            }
            text.push_str(&said);
            match (gone, slot.is_some()) {
                (true, _) => {}
                (false, true) => *self.old.borrow_mut() = Some(old),
                (false, false) => *slot = Some(old),
            }
        }
        let room = tiles_mcp::pane::room(json.as_ref());
        Ok((self.with_owed("", &text, room), json))
    }
}

/// What the agent is told as the open pane takes card `id`, still `loading`
/// it or not, in place of card `before`, which is none where an earlier
/// session opened that pane.
fn took(id: &str, before: Option<&str>, loading: bool) -> String {
    match (before, loading) {
        (None, true) => format!("The pane is loading card {id}."),
        (Some(old), true) => {
            format!("The pane is loading card {id}, and shows card {old} until it is drawn.")
        }
        (None, false) => format!("The pane now shows card {id}."),
        (Some(old), false) if old == id => {
            format!("The pane now shows card {id} again, with nothing picked.")
        }
        (Some(old), false) => format!("The pane now shows card {id}, in place of card {old}."),
    }
}

/// What reading the pane says where this session opened none.
fn none_opened() -> String {
    format!(
        "This session has opened no pane; {} opens one.",
        tiles_mcp::pane::OPEN_TOOL,
    )
}

/// `first`, `parts` and `then`, each on a line of its own where there is one.
fn lines(first: &str, parts: &[String], then: &str) -> String {
    std::iter::once(first)
        .chain(parts.iter().map(String::as_str))
        .chain(std::iter::once(then))
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// `parts`, each on a line of its own, split where `budget` characters end:
/// whole parts only, but for a first part longer than that, which is split
/// between its lines, or where not one fits, inside the line after its first.
/// The first line, which names its card, is never cut: what of a part is held
/// back starts with it again, and a part where it and a character of the next
/// line do not fit is held whole.
fn split(parts: Vec<String>, budget: usize) -> (Vec<String>, Vec<String>) {
    let mut told = Vec::new();
    let mut left = budget;
    let mut parts = parts.into_iter();
    while let Some(part) = parts.next() {
        let len = part.chars().count() + 1;
        if len <= left {
            left -= len;
            told.push(part);
            continue;
        }
        if !told.is_empty() {
            return (told, std::iter::once(part).chain(parts).collect());
        }
        let (head, body) = part.split_once('\n').unwrap_or((&part, ""));
        let body: Vec<&str> = body.lines().collect();
        let mut said = head.to_string();
        let mut taken = 0;
        while let Some(line) = body.get(taken)
            && said.chars().count() + line.chars().count() + 2 <= left
        {
            said.push('\n');
            said.push_str(line);
            taken += 1;
        }
        let owed = if taken > 0 {
            told.push(said);
            std::iter::once(head)
                .chain(body[taken..].iter().copied())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            let room = left.saturating_sub(head.chars().count() + 2);
            let Some(line) = body.first().filter(|_| room > 0) else {
                return (told, std::iter::once(part).chain(parts).collect());
            };
            let (cut, rest): (String, String) = (
                line.chars().take(room).collect(),
                line.chars().skip(room).collect(),
            );
            told.push(format!("{head}\n{cut}"));
            [head, rest.as_str()]
                .into_iter()
                .chain(body[1..].iter().copied())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let owed = (owed != head).then_some(owed);
        return (told, owed.into_iter().chain(parts).collect());
    }
    (told, Vec::new())
}

#[cfg(test)]
mod tests;
