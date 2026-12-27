//! The harness's job leader: Tiles leads the harness's pseudo-terminal
//! session, as a shell leads a window's, so that the harness's process
//! group has a parent in its session and a Ctrl-Z stops it (ADR-118).
//! The invisible screen starts every harness under it.
//!
//! The leader and the agent on its way are two starts of Tiles itself, one
//! after the other. They are started while the terminal is asked its
//! questions ([`Standby`]), before Tiles knows what the agent is to run,
//! and the agent is sent that once it is known: a start waits for neither.

use std::io::{self, BufRead as _, Read, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt as _;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError, TryLockError};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{
    Pid, Signal, WaitOptions, getpid, kill_current_process_group, kill_process, kill_process_group,
    waitpid,
};
use signal_hook::consts::{SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU};

/// How long a stop may take to reach every thread.
const STOPPING: Duration = Duration::from_millis(150);

/// The exit code of a session a signal ended, as the shell reports one.
#[must_use]
pub fn signal_code(signal: i32) -> i32 {
    128 + signal
}

/// The argument of `tiles run` that makes it the agent's job leader.
pub const JOB: &str = "__job";

/// The argument of `tiles run` that the job leader starts the agent with:
/// Tiles itself, in the agent's process group, until it has been sent what
/// to run and that group has the terminal, and then the agent's program in
/// its place.
pub const AGENT: &str = "__agent";

/// Most bytes of the line that tells the agent what to run: more than any
/// system takes as one program's arguments and environment, written out
/// as the line writes them.
const MAX_ORDERS: u64 = 16 * 1024 * 1024;

/// How long a job leader that was sent nothing has to leave once its
/// terminal is gone, before it is killed.
const GONE: Duration = Duration::from_millis(500);

/// What the agent on its way is sent, as one line: the program to become,
/// its arguments, and the variables added to its environment.
#[derive(Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Orders {
    program: String,
    args: Vec<String>,
    env: Vec<(String, String)>,
}

impl Orders {
    /// The orders as the line they are sent as.
    ///
    /// # Errors
    ///
    /// When the line is past [`MAX_ORDERS`], which the agent would not
    /// read: nothing is sent, and the caller says why.
    fn line(&self) -> io::Result<Vec<u8>> {
        let mut line = serde_json::to_vec(self).map_err(io::Error::other)?;
        line.push(b'\n');
        if u64::try_from(line.len()).map_or(true, |n| n > MAX_ORDERS) {
            return Err(io::Error::other(
                "its arguments and environment are too long",
            ));
        }
        Ok(line)
    }

    /// The orders `from` holds: its first line, whole. `None` when the
    /// line was cut, as when Tiles went before it sent any, is not one, or
    /// is past [`MAX_ORDERS`].
    fn read(from: impl io::BufRead) -> Option<Self> {
        let mut line = Vec::new();
        from.take(MAX_ORDERS).read_until(b'\n', &mut line).ok()?;
        serde_json::from_slice(line.strip_suffix(b"\n")?).ok()
    }
}

/// The agent's job leader and the agent on its way, on a pseudo-terminal
/// of their own, started before Tiles knows what the agent is to run: while
/// the terminal is asked its questions, on a thread of its own, so that a
/// start waits for neither of the two starts of Tiles they are.
///
/// The agent runs nothing until [`Held::launch`] sends it its orders.
/// One dropped instead was sent none: the agent on its way ends, its
/// leader with it, and both are waited for, so that no process of a run
/// that never started is left behind.
pub struct Standby(Option<std::thread::JoinHandle<io::Result<Waiting>>>);

/// The pseudo-terminal the agent will run on and the pipe its orders come
/// on, opened and nothing started on them yet ([`Standby::open`]).
pub struct Opened {
    pty: pty_process::blocking::Pty,
    pts: pty_process::blocking::Pts,
    /// The agent's terminal, to set before the agent runs.
    own: OwnedFd,
    read: io::PipeReader,
    write: io::PipeWriter,
}

/// This process's standby, where a stop that unwinds nothing can let it go
/// ([`let_go`]).
static HELD: Mutex<Option<Standby>> = Mutex::new(None);

/// This process's standby ([`Opened::hold`]): launched, or let go when
/// dropped.
pub struct Held(());

impl Standby {
    /// Opens the agent's pseudo-terminal and the pipe of its orders, on
    /// the caller's thread. Called before this process has a thread that
    /// starts a program: some systems open each without the mark that
    /// keeps it out of a program started meanwhile, and one that held the
    /// terminal's other end would keep a leader let go from its hangup.
    ///
    /// # Errors
    ///
    /// When either cannot be opened.
    pub fn open() -> io::Result<Opened> {
        let (pty, pts) = pty_process::blocking::open().map_err(io::Error::other)?;
        let own = pts.as_fd().try_clone_to_owned()?;
        let (read, write) = io::pipe()?;
        Ok(Opened {
            pty,
            pts,
            own,
            read,
            write,
        })
    }

    /// Starts `leader` on `opened`, on a thread of its own.
    fn of(opened: Opened, leader: pty_process::blocking::Command) -> io::Result<Self> {
        std::thread::Builder::new()
            .name("standby".into())
            .spawn(move || opened.start(leader))
            .map(|thread| Self(Some(thread)))
    }

    /// This standby as the process's own. One held before it is let go.
    fn held(self) -> Held {
        let before = HELD
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(self);
        drop(before);
        Held(())
    }

    /// Sends the agent what to run ([`Held::launch`]).
    fn launch(
        mut self,
        launch: &super::Launch,
        size: (u16, u16),
        kept: bool,
    ) -> io::Result<(pty_process::blocking::Pty, std::process::Child)> {
        let waiting = self.0.take().map(std::thread::JoinHandle::join);
        let Some(Ok(waiting)) = waiting else {
            return Err(io::Error::other("its job leader's thread ended"));
        };
        waiting?.launch(launch, size, kept)
    }
}

impl Drop for Standby {
    fn drop(&mut self) {
        // Joined, so that what the thread started is let go here and not
        // left to a process that takes this one's place.
        drop(self.0.take().map(std::thread::JoinHandle::join));
    }
}

impl Opened {
    /// Starts the job leader, which starts the agent on its way, on a
    /// thread of its own, and holds the two as this process's standby.
    ///
    /// # Errors
    ///
    /// When no thread can be started for it. A leader that cannot be
    /// started is [`Held::launch`]'s error.
    pub fn hold(self) -> io::Result<Held> {
        let tiles = std::env::current_exe()?;
        let leader = pty_process::blocking::Command::new(tiles).args(["run", JOB]);
        Ok(Standby::of(self, leader)?.held())
    }

    /// Starts `leader` on the pseudo-terminal, its input the pipe the
    /// orders come on: the agent it starts inherits that.
    fn start(self, leader: pty_process::blocking::Command) -> io::Result<Waiting> {
        let child = leader
            .stdin(self.read)
            .spawn(self.pts)
            .map_err(io::Error::other)?;
        Ok(Waiting {
            pty: Some(self.pty),
            pts: Some(self.own),
            child: Some(child),
            orders: Some(self.write),
            gone: GONE,
        })
    }
}

impl Held {
    /// Sends the agent what to run, on a terminal of `size` rows and
    /// columns, its input as [`super::keys_input`] leaves it for `kept`
    /// keys. Gives the pseudo-terminal and the job leader.
    ///
    /// # Errors
    ///
    /// When the job leader could not be started, cannot be sent to, or
    /// left first: then with what it said of why.
    #[allow(clippy::unused_self)] // Taken: a standby is launched once.
    pub fn launch(
        self,
        launch: &super::Launch,
        size: (u16, u16),
        kept: bool,
    ) -> io::Result<(pty_process::blocking::Pty, std::process::Child)> {
        let standby = HELD.lock().unwrap_or_else(PoisonError::into_inner).take();
        standby
            .ok_or_else(|| io::Error::other("its job leader was let go"))?
            .launch(launch, size, kept)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let_go();
    }
}

/// Lets this process's standby go, when it holds one: the agent on its way
/// was sent nothing and ends, its leader with it, and both are waited for.
/// For a stop that drops nothing, as a panic's hook that puts the harness
/// in this process's place: the harness would have the leader for a child
/// it never started. It waits on no lock, and so does nothing where the
/// thread it is called on is the one that holds it.
pub fn let_go() {
    let held = match HELD.try_lock() {
        Ok(mut held) => held.take(),
        Err(TryLockError::Poisoned(held)) => held.into_inner().take(),
        Err(TryLockError::WouldBlock) => None,
    };
    drop(held);
}

/// A job leader started, its agent sent nothing yet.
struct Waiting {
    pty: Option<pty_process::blocking::Pty>,
    /// The agent's terminal, to set before the agent runs.
    pts: Option<OwnedFd>,
    child: Option<std::process::Child>,
    /// Where the agent's orders are written.
    orders: Option<io::PipeWriter>,
    /// How long the leader has to leave once it is let go ([`GONE`]).
    gone: Duration,
}

impl Waiting {
    fn launch(
        mut self,
        launch: &super::Launch,
        size: (u16, u16),
        kept: bool,
    ) -> io::Result<(pty_process::blocking::Pty, std::process::Child)> {
        let gone = || io::Error::other("its job leader is gone");
        let pty = self.pty.as_ref().ok_or_else(gone)?;
        pty.resize(pty_process::Size::new(size.0, size.1))
            .map_err(io::Error::other)?;
        // Before the agent runs and before a key is written to it.
        let pts = self.pts.take().ok_or_else(gone)?;
        super::keys_input(&pts, kept)?;
        let line = Orders {
            program: launch.program.clone(),
            args: launch.args.clone(),
            env: launch.env.clone(),
        }
        .line()?;
        // The agent reads as it comes; an agent that is gone ends the
        // write with an error, and never with a signal: Rust ignores the
        // broken pipe's. Its leader then said why, on the terminal still
        // held open here, and left.
        let mut orders = self.orders.take().ok_or_else(gone)?;
        if let Err(e) = orders.write_all(&line) {
            return Err(self.said().map_or(e, io::Error::other));
        }
        // This process holds the agent's terminal open no longer: its end
        // is the agent's alone to tell.
        drop((orders, pts));
        self.pty.take().zip(self.child.take()).ok_or_else(gone)
    }

    /// The last line a leader that left wrote on its terminal: why it
    /// left. `None` while it runs on, and when it wrote none.
    fn said(&mut self) -> Option<String> {
        /// The most of its words kept: a few hundred bytes hold its line.
        const MOST: usize = 1024;
        let child = self.child.as_mut()?;
        let pty = self.pty.as_mut()?;
        let until = Instant::now() + self.gone;
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let moment = Timespec {
            tv_sec: 0,
            tv_nsec: 1_000_000,
        };
        let mut text = Vec::new();
        let mut some = [0u8; 256];
        // Read while it leaves, and once more when it has: on macOS a
        // session's leader does not finish leaving while what it wrote on
        // its terminal is unread.
        loop {
            let left = !matches!(child.try_wait(), Ok(None));
            while matches!(
                poll(&mut [PollFd::new(&*pty, PollFlags::IN)], Some(&now)),
                Ok(n) if n > 0
            ) {
                match pty.read(&mut some) {
                    Ok(n) if n > 0 => text.extend_from_slice(&some[..n]),
                    _ => break,
                }
                // The last of them: its reason is the last line.
                let over = text.len().saturating_sub(MOST);
                text.drain(..over);
            }
            if left {
                break;
            }
            if Instant::now() >= until {
                return None;
            }
            // Till it writes more, or a moment: its leaving is looked
            // for again.
            let _ = poll(&mut [PollFd::new(&*pty, PollFlags::IN)], Some(&moment));
        }
        let text = String::from_utf8_lossy(&text);
        let line = text.lines().map(str::trim).rfind(|l| !l.is_empty())?;
        let line = line.strip_prefix("tiles: ").unwrap_or(line);
        Some(tiles_term::sanitize::line(line, 200))
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        // No orders: the agent on its way ends. Its terminal gone too, the
        // leader is hung up, and leaves when the agent has.
        self.orders = None;
        self.pts = None;
        self.pty = None;
        let until = Instant::now() + self.gone;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() >= until {
                let _ = child.kill();
                let _ = child.wait();
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// How often [`agent`] looks whether its group has the terminal yet.
const LOOK: Duration = Duration::from_millis(2);

/// What `tiles run <first>` does when Tiles started it as a harness's job
/// leader, or as the harness on its way.
#[must_use]
pub fn helper(first: &str) -> Option<ExitCode> {
    match first {
        JOB => Some(job()),
        AGENT => Some(agent()),
        _ => None,
    }
}

/// What the job leader does: starts the agent on its way in a process
/// group of its own, gives that group the terminal, and goes the way the
/// agent goes. Its input is the pipe the agent's orders come on, which the
/// agent inherits; its own is its terminal again once the agent has it.
///
/// It leads the pseudo-terminal's session, as a shell leads a window's.
/// Without it the agent would, and the kernel ignores Ctrl-Z in a group
/// with no parent in its session: an agent that stops itself so waits for
/// a SIGCONT that never comes, on a screen it has given up.
///
/// The agent never runs without the terminal: it starts as [`AGENT`],
/// which becomes the agent's program only once its group has it, and it
/// has been sent what to run. A resize, a Ctrl-Z or a Ctrl-C from then on
/// is the agent's group's.
///
/// The session's end reaches the agent through it: the hangup and any
/// other end it is sent, and a stop typed before the agent's group has the
/// terminal, go on to the agent's group, and it leaves when the agent does.
#[must_use]
pub fn job() -> ExitCode {
    // Before the agent starts: an end in between would take this process
    // by its default and leave the agent untold.
    let ends = Ends::caught();
    let child = std::env::current_exe().and_then(|tiles| {
        std::process::Command::new(tiles)
            .args(["run", AGENT])
            .process_group(0)
            .spawn()
    });
    // The orders are the agent's to read: this process holds the pipe no
    // longer, and its input is its terminal, as its output is.
    let _ = rustix::stdio::dup2_stdin(rustix::stdio::stdout());
    let child = match child {
        Ok(child) => child,
        Err(e) => {
            eprintln!("tiles: cannot start the harness: {e}");
            return ExitCode::from(127);
        }
    };
    let pid = Pid::from_child(&child);
    if let Ok(ends) = ends {
        ends.pass_to(pid);
    }
    // For the tests only, in no optimised build: the hand-over held 400 ms,
    // or the milliseconds given.
    if cfg!(debug_assertions)
        && let Ok(slow) = std::env::var("TILES_JOB_SLOW")
    {
        let ms = slow.parse().ok().filter(|&ms| ms > 1).unwrap_or(400);
        std::thread::sleep(Duration::from_millis(ms));
    }
    // No SIGCONT after it: a stop typed by then is the person's, and one
    // the terminal's own rules made is continued by `follow`'s below.
    let _ = rustix::termios::tcsetpgrp(rustix::stdio::stdin(), pid);
    let code = follow(pid, |signal| {
        if signal != SIGTTIN && signal != SIGTTOU {
            // Told to Tiles, whose child this is, by stopping too; Tiles
            // continues this one when the person comes back.
            let _ = kill_process(getpid(), Signal::STOP);
        }
        let _ = kill_process_group(pid, Signal::CONT);
    });
    ExitCode::from(u8::try_from(code & 0xff).unwrap_or(1))
}

/// What [`AGENT`] does: reads its orders from its input, the agent's
/// program with its arguments and environment ([`Held::launch`]), makes
/// its terminal its input again, waits until its process group has the
/// terminal, or there is no terminal, and then becomes that program. It
/// ends instead if it was sent no orders, as when Tiles stopped before it
/// had any, or if its job leader is gone: an agent never runs on with no
/// session.
#[must_use]
pub fn agent() -> ExitCode {
    let hung_up = || ExitCode::from(u8::try_from(signal_code(SIGHUP)).unwrap_or(1));
    let leader = rustix::process::getppid();
    let own = rustix::process::getpgrp();
    let Some(orders) = Orders::read(io::stdin().lock()) else {
        return hung_up();
    };
    // The agent's input is its terminal, as its output is: the pipe its
    // orders came on is closed with this, and the agent inherits none.
    if rustix::stdio::dup2_stdin(rustix::stdio::stdout()).is_err() {
        return hung_up();
    }
    while !may_start(rustix::termios::tcgetpgrp(rustix::stdio::stdin()), own) {
        if rustix::process::getppid() != leader {
            return hung_up();
        }
        std::thread::sleep(LOOK);
    }
    if rustix::process::getppid() != leader {
        return hung_up();
    }
    let e = std::process::Command::new(&orders.program)
        .args(&orders.args)
        .envs(orders.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .exec();
    eprintln!(
        "tiles: cannot start {}: {e}",
        tiles_term::sanitize::line(&orders.program, 80)
    );
    ExitCode::from(127)
}

/// Whether the agent may start, the terminal's group being `foreground`:
/// when that is its own group `own`, or there is no terminal to wait for.
fn may_start(foreground: rustix::io::Result<Pid>, own: Pid) -> bool {
    !matches!(foreground, Ok(group) if group != own)
}

/// The signals that end a session, each with the one the agent's group is
/// sent for it: itself.
const ENDS: [(i32, Signal); 4] = [
    (SIGHUP, Signal::HUP),
    (SIGINT, Signal::INT),
    (SIGQUIT, Signal::QUIT),
    (SIGTERM, Signal::TERM),
];

/// A stop typed while the job leader's own group has the terminal, before
/// the agent's does: the kernel drops it for a group with no parent in its
/// session, so it is passed on, alone, as the person's.
const STOP: (i32, Signal) = (SIGTSTP, Signal::TSTP);

/// The session's end and an early stop, caught: a byte on the stream for
/// each signal of [`ENDS`] and [`STOP`], with its flag set.
struct Ends {
    read: UnixStream,
    flags: Vec<(Arc<AtomicBool>, Signal)>,
}

impl Ends {
    /// Catches every signal of [`ENDS`] and [`STOP`] from now on.
    fn caught() -> io::Result<Self> {
        let (read, write) = UnixStream::pair()?;
        let mut flags = Vec::new();
        for (raw, signal) in ENDS.into_iter().chain([STOP]) {
            let flag = Arc::new(AtomicBool::new(false));
            // The flag first: handlers run in this order.
            signal_hook::flag::register(raw, Arc::clone(&flag))?;
            signal_hook::low_level::pipe::register(raw, write.try_clone()?)?;
            flags.push((flag, signal));
        }
        Ok(Self { read, flags })
    }

    /// Passes each signal caught, those before now included, to the process
    /// group `pid` leads, from a thread that waits with no timer: an end
    /// with a SIGCONT, so that a stopped group hears it too.
    fn pass_to(self, pid: Pid) {
        let Self { mut read, flags } = self;
        std::thread::spawn(move || {
            let mut woken = [0u8; 64];
            while matches!(read.read(&mut woken), Ok(n) if n > 0) {
                for (flag, signal) in &flags {
                    if flag.swap(false, Ordering::SeqCst) {
                        let _ = kill_process_group(pid, *signal);
                        if *signal != STOP.1 {
                            let _ = kill_process_group(pid, Signal::CONT);
                        }
                    }
                }
            }
        });
    }
}

/// Waits for the process `pid`, a child of this one, to end and gives its
/// exit code as main's wrapper does ([`super::exit_code`]): its own, or
/// for a signal the shell's. `stopped` is called with the signal each time
/// one stops it.
pub fn follow(pid: Pid, mut stopped: impl FnMut(i32)) -> i32 {
    loop {
        match waitpid(Some(pid), WaitOptions::UNTRACED) {
            Ok(Some((_, status))) => match (status.stopping_signal(), status.exit_status()) {
                (Some(signal), _) => stopped(signal),
                (_, Some(code)) => return code,
                _ => return status.terminating_signal().map_or(1, signal_code),
            },
            Err(rustix::io::Errno::INTR) | Ok(None) => {}
            Err(_) => return 1,
        }
    }
}

/// Stops Tiles and what was started with it, as Ctrl-Z in the shell would,
/// and returns when the person comes back: `fg`. The terminal is given
/// back before, and taken again after. At once where no shell's job
/// control runs Tiles: the kernel ignores the stop.
///
/// # Errors
///
/// When the return cannot be waited for; nothing is stopped then.
pub fn stop() -> io::Result<()> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let (read, write) = UnixStream::pair()?;
    let id = signal_hook::low_level::pipe::register(SIGCONT, write)?;
    let _ = kill_current_process_group(Signal::TSTP);
    // Another thread may take the signal, so this one may run on for a
    // moment before the whole process stops: not into the code that takes
    // the terminal.
    let moment = Timespec::try_from(STOPPING).ok();
    let mut fds = [PollFd::new(&read, PollFlags::IN)];
    let _ = poll(&mut fds, moment.as_ref());
    signal_hook::low_level::unregister(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_starts_once_its_group_has_the_terminal_or_there_is_none() {
        let own = getpid();
        let leader = Pid::from_raw(1).unwrap();
        assert!(may_start(Ok(own), own));
        assert!(!may_start(Ok(leader), own));
        assert!(may_start(Err(rustix::io::Errno::NOTTY), own));
    }

    fn orders() -> Orders {
        Orders {
            program: "codex".into(),
            args: vec!["-c".into(), "a=\"b\"\nc".into()],
            env: vec![("TILES_COLS".into(), "80".into())],
        }
    }

    #[test]
    fn orders_are_one_whole_line_or_none() {
        let line = orders().line().unwrap();
        assert_eq!(line.iter().position(|&b| b == b'\n'), Some(line.len() - 1));
        assert_eq!(Orders::read(&line[..]), Some(orders()));
        // What follows the line is not the agent's to read.
        let mut more = line.clone();
        more.extend_from_slice(b"{\"program\":\"other\"}\n");
        assert_eq!(Orders::read(&more[..]), Some(orders()));
        // Tiles went before it sent any, or all of it.
        assert_eq!(Orders::read(&b""[..]), None);
        assert_eq!(Orders::read(&line[..line.len() - 1]), None);
        assert_eq!(Orders::read(&line[..line.len() / 2]), None);
        // Not orders.
        assert_eq!(Orders::read(&b"\n"[..]), None);
        assert_eq!(Orders::read(&b"{\"program\":7}\n"[..]), None);
    }

    #[test]
    fn orders_past_the_most_are_not_sent_and_not_read() {
        let mut long = orders();
        long.args = vec!["x".repeat(usize::try_from(MAX_ORDERS).unwrap())];
        assert_eq!(
            long.line().unwrap_err().to_string(),
            "its arguments and environment are too long"
        );
        let mut line = serde_json::to_vec(&long).unwrap();
        line.push(b'\n');
        assert_eq!(Orders::read(&line[..]), None);
    }

    /// A folder of this test's own.
    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-job-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A stand-in for the job leader and its agent: `script`, its input the
    /// orders' pipe.
    fn stand_in(script: &str) -> Waiting {
        Standby::open().unwrap().start(leader(script)).unwrap()
    }

    fn leader(script: &str) -> pty_process::blocking::Command {
        pty_process::blocking::Command::new("/bin/sh").args(["-c", script])
    }

    fn launch() -> crate::wrap::Launch {
        crate::wrap::Launch {
            program: "codex".into(),
            args: vec!["-c".into(), "a=\"b\"\nc".into()],
            env: vec![("TILES_COLS".into(), "80".into())],
        }
    }

    /// [`stand_in`] that takes no hangup, once it says so in `dir`: one
    /// that came before would end it by the signal's default.
    fn deaf_stand_in(dir: &std::path::Path, script: &str) -> Waiting {
        let waiting = stand_in(&format!(
            "trap '' HUP; : >'{}/deaf'; {script}",
            dir.display()
        ));
        let at = Instant::now();
        while !dir.join("deaf").exists() {
            assert!(at.elapsed() < Duration::from_secs(20), "no stand-in");
            std::thread::sleep(Duration::from_millis(2));
        }
        waiting
    }

    #[test]
    fn a_launch_sends_the_orders_on_a_terminal_of_the_size_given() {
        let dir = folder("launch");
        let waiting = stand_in(&format!(
            "IFS= read -r line; printf '%s\\n' \"$line\" >'{0}/line'; stty size <&1 >'{0}/size'",
            dir.display()
        ));
        let (pty, mut child) = waiting.launch(&launch(), (31, 97), false).unwrap();
        assert!(child.wait().unwrap().success());
        drop(pty);
        let line = std::fs::read(dir.join("line")).unwrap();
        assert_eq!(Orders::read(&line[..]), Some(orders()));
        assert_eq!(
            std::fs::read_to_string(dir.join("size")).unwrap().trim(),
            "31 97"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_leader_let_go_is_sent_nothing_and_is_waited_for() {
        let dir = folder("let-go");
        // It reads to the end of what it is sent, and says what that was.
        let script = format!("cat >'{0}/sent'; : >'{0}/ended'", dir.display());
        let mut waiting = deaf_stand_in(&dir, &script);
        // Long enough for a loaded machine: it is left to end, not killed.
        waiting.gone = Duration::from_secs(60);
        let pid = Pid::from_child(waiting.child.as_ref().unwrap());
        drop(waiting);
        assert_eq!(std::fs::read(dir.join("sent")).unwrap(), b"");
        assert!(dir.join("ended").exists(), "it was killed, not left to end");
        // Waited for: no process of that id is this one's child any more.
        assert!(waitpid(Some(pid), WaitOptions::NOHANG).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Orders longer than a pipe holds: their write ends only when the
    /// agent read them, or when nothing reads the pipe any more, whoever
    /// held it open till then, as a child of another test not yet run.
    fn long_orders() -> crate::wrap::Launch {
        let mut launch = launch();
        launch.args.push("x".repeat(1 << 20));
        launch
    }

    #[test]
    fn a_leader_that_left_before_its_orders_says_why() {
        // It shuts the pipe of its orders, then says why and leaves. Not
        // waited for until it is gone, which on macOS it is only once its
        // words are read.
        let mut waiting =
            stand_in("exec <&-; echo 'tiles: cannot start the harness: none left'; exit 127");
        // Long enough for a loaded machine: its words are waited for.
        waiting.gone = Duration::from_secs(60);
        let e = waiting.launch(&long_orders(), (24, 80), false);
        assert_eq!(
            e.err().map(|e| e.to_string()).as_deref(),
            Some("cannot start the harness: none left")
        );
    }

    #[test]
    fn a_leader_that_says_much_before_it_leaves_gives_its_last_line() {
        // More than is kept of its words, and more than a terminal holds
        // unread: it leaves only as they are read.
        let mut waiting = stand_in(
            "exec <&-; i=0; while [ $i -lt 1000 ]; do \
             echo 'a line of no use to anybody, as long as a row of the terminal is'; i=$((i+1)); done; \
             echo 'tiles: cannot start the harness: none left'; exit 127",
        );
        // Long enough for a loaded machine to read them all.
        waiting.gone = Duration::from_secs(60);
        let e = waiting.launch(&long_orders(), (24, 80), false);
        assert_eq!(
            e.err().map(|e| e.to_string()).as_deref(),
            Some("cannot start the harness: none left")
        );
    }

    #[test]
    fn a_standby_held_is_let_go_with_nothing_dropped() {
        let dir = folder("held");
        let script = format!(
            "trap '' HUP; echo $$ >'{0}/pid'; : >'{0}/deaf'; cat",
            dir.display()
        );
        let held = Standby::of(Standby::open().unwrap(), leader(&script))
            .unwrap()
            .held();
        let at = Instant::now();
        while !dir.join("deaf").exists() {
            assert!(at.elapsed() < Duration::from_secs(20), "no stand-in");
            std::thread::sleep(Duration::from_millis(2));
        }
        let pid = std::fs::read_to_string(dir.join("pid")).unwrap();
        let pid = Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
        // As a panic's hook does, with `held` still standing.
        let_go();
        assert!(HELD.lock().unwrap().is_none());
        // Waited for: there is no such process any more.
        assert!(rustix::process::test_kill_process(pid).is_err());
        // Nothing is left to launch.
        let e = held.launch(&launch(), (24, 80), false).err().unwrap();
        assert_eq!(e.to_string(), "its job leader was let go");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_leader_that_does_not_leave_is_killed() {
        let dir = folder("stays");
        let waiting = deaf_stand_in(&dir, "while :; do sleep 1; done");
        let pid = Pid::from_child(waiting.child.as_ref().unwrap());
        let at = Instant::now();
        drop(waiting);
        assert!(at.elapsed() >= GONE);
        assert!(waitpid(Some(pid), WaitOptions::NOHANG).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[allow(clippy::zombie_processes)] // `follow` waits for them.
    fn exit_codes_are_mains() {
        let run = |script: &str| {
            let child = std::process::Command::new("/bin/sh")
                .args(["-c", script])
                .spawn()
                .unwrap();
            follow(Pid::from_child(&child), |_| {})
        };
        assert_eq!(run("exit 0"), 0);
        assert_eq!(run("exit 7"), 7);
        assert_eq!(run("kill -9 $$"), 137);
        assert_eq!(run("kill -TERM $$"), 143);
        assert_eq!(signal_code(SIGTERM), 143);
        assert_eq!(signal_code(SIGHUP), 129);
    }

    #[test]
    #[allow(clippy::zombie_processes)] // `follow` waits for it.
    fn a_child_that_stops_is_told_each_time_and_its_end_once() {
        let child = std::process::Command::new("/bin/sh")
            .args(["-c", "kill -STOP $$; kill -STOP $$; exit 3"])
            .spawn()
            .unwrap();
        let pid = Pid::from_child(&child);
        let mut stops = 0;
        let code = follow(pid, |_| {
            stops += 1;
            kill_process(pid, Signal::CONT).unwrap();
        });
        assert_eq!((stops, code), (2, 3));
    }
}
