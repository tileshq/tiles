//! The session's life: the size, the signals, and the order in which the
//! terminal is given back.

use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt as _;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use rustix::process::{
    Pid, Signal, WaitOptions, getpid, kill_current_process_group, kill_process, kill_process_group,
    waitpid,
};
use signal_hook::consts::{
    SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU, SIGWINCH,
};
use tiles_term::compose::MAX_SIZE;

/// How long a signal's orderly end may take. Past it the process ends as it
/// is and the guard gives the terminal back: a terminal that takes no bytes
/// must not keep a killed session alive.
const ORDERLY: Duration = Duration::from_secs(2);

/// How long a stop may take to reach every thread.
const STOPPING: Duration = Duration::from_millis(150);

/// What a signal asks of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The terminal changed size.
    Resize,
    /// End, as signal `n` would have ended it.
    Quit(i32),
}

/// The exit code of a session a signal ended, as the shell reports one.
#[must_use]
pub fn signal_code(signal: i32) -> i32 {
    128 + signal
}

/// The argument of `tiles run` that makes it the agent's job leader.
pub const JOB: &str = "__job";

/// The argument of `tiles run` that the job leader starts the agent with:
/// Tiles itself, in the agent's process group, until that group has the
/// terminal, and then the agent's program in its place.
pub const AGENT: &str = "__agent";

/// How often [`agent`] looks whether its group has the terminal yet.
const LOOK: Duration = Duration::from_millis(2);

/// What the job leader does with its arguments after [`JOB`], the agent's
/// program and its own: starts it in a process group of its own, gives
/// that group the terminal, and goes the way the agent goes.
///
/// It leads the pseudo-terminal's session, as a shell leads a window's.
/// Without it the agent would, and the kernel ignores Ctrl-Z in a group
/// with no parent in its session: an agent that stops itself so waits for
/// a SIGCONT that never comes, on a screen it has given up.
///
/// The agent never runs without the terminal: it starts as [`AGENT`],
/// which becomes the agent's program only once its group has it. A resize,
/// a Ctrl-Z or a Ctrl-C from then on is the agent's group's.
///
/// The session's end reaches the agent through it: the hangup and any
/// other end it is sent, and a stop typed before the agent's group has the
/// terminal, go on to the agent's group, and it leaves when the agent does.
#[must_use]
pub fn job(args: &[String]) -> ExitCode {
    let Some(program) = args.first() else {
        return ExitCode::from(2);
    };
    // Before the agent starts: an end in between would take this process
    // by its default and leave the agent untold.
    let ends = Ends::caught();
    let child = std::env::current_exe().and_then(|tiles| {
        std::process::Command::new(tiles)
            .args(["run", AGENT])
            .args(args)
            .process_group(0)
            .spawn()
    });
    let child = match child {
        Ok(child) => child,
        Err(e) => {
            eprintln!(
                "tiles: cannot start {}: {e}",
                tiles_term::sanitize::line(program, 80)
            );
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

/// What [`AGENT`] does with the agent's program and its arguments: waits
/// until its process group has the terminal, or there is no terminal, and
/// then becomes that program. It ends instead if its job leader is gone:
/// an agent never runs on with no session.
#[must_use]
pub fn agent(args: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt as _;
    let Some((program, rest)) = args.split_first() else {
        return ExitCode::from(2);
    };
    let leader = rustix::process::getppid();
    let own = rustix::process::getpgrp();
    while !may_start(rustix::termios::tcgetpgrp(rustix::stdio::stdin()), own) {
        if rustix::process::getppid() != leader {
            return ExitCode::from(u8::try_from(signal_code(SIGHUP)).unwrap_or(1));
        }
        std::thread::sleep(LOOK);
    }
    let e = std::process::Command::new(program).args(rest).exec();
    eprintln!(
        "tiles: cannot start {}: {e}",
        tiles_term::sanitize::line(program, 80)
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
/// exit code as main's wrapper does, 1 for a signal. `stopped` is called
/// with the signal each time one stops it.
pub fn follow(pid: Pid, mut stopped: impl FnMut(i32)) -> i32 {
    loop {
        match waitpid(Some(pid), WaitOptions::UNTRACED) {
            Ok(Some((_, status))) => match (status.stopping_signal(), status.exit_status()) {
                (Some(signal), _) => stopped(signal),
                (_, Some(code)) => return code,
                _ => return 1,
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

/// The signal the session is told to end by, from its handler on; 0 before.
static ENDING: LazyLock<Arc<AtomicUsize>> = LazyLock::new(Arc::default);

/// The signal the session is told to end by, from the moment it comes:
/// before [`watch`] tells of it, and whatever thread runs or waits.
#[must_use]
pub fn ending() -> Option<i32> {
    match ENDING.load(Ordering::SeqCst) {
        0 => None,
        signal => i32::try_from(signal).ok(),
    }
}

/// Tells `tell` of each signal, from a thread that waits with no timer,
/// until it answers `false`. A signal that ends the session is
/// [`ending`] at once.
///
/// # Errors
///
/// When a handler cannot be set.
pub fn watch(mut tell: impl FnMut(Told) -> bool + Send + 'static) -> io::Result<()> {
    let (mut read, write) = UnixStream::pair()?;
    let mut flags = Vec::new();
    for signal in [SIGWINCH, SIGHUP, SIGINT, SIGQUIT, SIGTERM] {
        if signal != SIGWINCH {
            let n = usize::try_from(signal).unwrap_or(1);
            signal_hook::flag::register_usize(signal, Arc::clone(&ENDING), n)?;
        }
        let flag = Arc::new(AtomicBool::new(false));
        // The flag first: handlers run in this order, so it is set by the
        // time the byte wakes the thread.
        signal_hook::flag::register(signal, Arc::clone(&flag))?;
        signal_hook::low_level::pipe::register(signal, write.try_clone()?)?;
        flags.push((signal, flag));
    }
    std::thread::spawn(move || {
        let mut woken = [0u8; 64];
        while matches!(read.read(&mut woken), Ok(n) if n > 0) {
            for (signal, flag) in &flags {
                if !flag.swap(false, Ordering::SeqCst) {
                    continue;
                }
                let told = if *signal == SIGWINCH {
                    Told::Resize
                } else {
                    // Before the loop is told: it may be in a write that
                    // never returns, and its channel full.
                    force_after(ORDERLY, signal_code(*signal));
                    Told::Quit(*signal)
                };
                if !tell(told) {
                    return;
                }
            }
        }
    });
    Ok(())
}

/// Set once the end is forced: from then on what was written to the
/// terminal may be thrown away, so the guard is not told it is as it was.
static FORCED: AtomicBool = AtomicBool::new(false);

/// Ends the process with `code` if it still runs after `wait`. The line
/// settings are held from then on: nothing may turn output on again.
fn force_after(wait: Duration, code: i32) {
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        let _settings = super::super::settings();
        FORCED.store(true, Ordering::SeqCst);
        unsent_dropped();
        std::process::exit(code);
    });
}

/// Whether the terminal has taken every byte written to it, and the end
/// was not forced (which may have thrown them away instead).
#[must_use]
pub fn taken() -> bool {
    taken_on(rustix::stdio::stdout(), &FORCED)
}

/// [`taken`] for `terminal`, with `forced` for the forced end.
fn taken_on(terminal: impl AsFd, forced: &AtomicBool) -> bool {
    rustix::termios::tcdrain(terminal).is_ok() && !forced.load(Ordering::SeqCst)
}

/// Where Tiles leads its session, the kernel of macOS, as of every BSD,
/// holds its end until the terminal has taken every byte written to it,
/// for good when the terminal takes none. A write under way, woken by each
/// throw-away, fills the terminal again until the process is gone; so the
/// terminal is first told to drop all output (`FLUSHO`, which every later
/// write obeys at once), then what it has not taken is thrown away. Its
/// descriptor is not replaced: macOS's `dup2` waits for that write. The
/// guard turns output on again and gives the terminal back.
fn unsent_dropped() {
    use rustix::termios::{LocalModes, OptionalActions, QueueSelector, tcflush, tcsetattr};
    if rustix::process::getsid(None) != Ok(getpid()) {
        return;
    }
    let terminal = rustix::stdio::stdout();
    if let Ok(mut t) = rustix::termios::tcgetattr(terminal) {
        t.local_modes |= LocalModes::FLUSHO;
        let _ = tcsetattr(terminal, OptionalActions::Now, &t);
    }
    let _ = tcflush(terminal, QueueSelector::OFlush);
}

/// The size composed for a terminal of `real` rows and columns.
#[must_use]
pub fn fit(real: (u16, u16)) -> (u16, u16) {
    (real.0.clamp(1, MAX_SIZE.0), real.1.clamp(1, MAX_SIZE.1))
}

/// Gives the agent's pseudo-terminal and, through `memory`, the memory
/// terminal the size the terminal has now, in one step: no byte of the
/// agent's is read between them. The new size when it is not `at`.
pub fn resize(
    pty: impl AsFd,
    at: &mut (u16, u16),
    real: (u16, u16),
    memory: impl FnOnce(u16, u16),
) -> Option<(u16, u16)> {
    let to = fit(real);
    if to == *at {
        return None;
    }
    *at = to;
    size_pty(&pty, to);
    memory(to.0, to.1);
    Some(to)
}

/// The cell's size, for the file the MCP server reads on every call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CellSize {
    /// The server has it from its start.
    Given,
    /// The terminal has not answered; whether it was asked a second time.
    Asked(bool),
    /// Answered after the server's start, width first.
    Late(u16, u16),
}

/// When the terminal is asked its cell's size a second time, once: before
/// anybody has asked for a card and long after the first wait is over.
pub const ASK_AGAIN: Duration = Duration::from_secs(1);

impl CellSize {
    /// The file's text for a conversation `cols` wide in `rows` rows.
    #[must_use]
    pub fn text(self, cols: u16, rows: u16) -> String {
        match self {
            Self::Given => format!("{cols} {rows}"),
            Self::Asked(_) => format!("{cols} {rows} ?"),
            Self::Late(w, h) => format!("{cols} {rows} {w}x{h}"),
        }
    }
}

/// Asks the agent to draw everything again, by a resize of one row and back.
pub fn nudge(pty: impl AsFd, (rows, cols): (u16, u16)) {
    let other = if rows > 1 { rows - 1 } else { 2 };
    size_pty(&pty, (other, cols));
    size_pty(&pty, (rows, cols));
}

fn size_pty(pty: &impl AsFd, (rows, cols): (u16, u16)) {
    let size = rustix::termios::Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let _ = rustix::termios::tcsetwinsize(pty, size);
}

/// Gives the terminal back. The order is the rule: what `leave` undoes,
/// then the saved line settings (`raw`), and only then, once the terminal
/// has `taken` the bytes, is the guard told there is nothing left for it
/// to do (`clean`). If the bytes did not all reach the terminal the guard
/// is not told, and writes its own: a forced end may throw away bytes
/// written but not yet taken.
pub fn give_back<R>(
    out: &mut impl Write,
    leave: &[u8],
    raw: R,
    clean: Option<impl FnOnce()>,
    taken: impl FnOnce() -> bool,
) -> bool {
    let wrote = out.write_all(leave).and_then(|()| out.flush()).is_ok();
    drop(raw);
    if wrote
        && taken()
        && let Some(clean) = clean
    {
        clean();
    }
    wrote
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pty_size(pty: &impl AsFd) -> (u16, u16) {
        let w = rustix::termios::tcgetwinsize(pty).unwrap();
        (w.ws_row, w.ws_col)
    }

    #[test]
    fn a_resize_reaches_the_pty_and_the_memory_in_one_step() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let (mut at, mut sizes) = ((24, 80), Vec::new());
        let mut to = |real, pty: &pty_process::blocking::Pty| {
            let got = resize(pty, &mut at, real, |r, c| sizes.push((r, c)));
            (got, pty_size(&pty))
        };
        assert_eq!(to((30, 100), &pty), (Some((30, 100)), (30, 100)));
        // The same size again is no work, and no signal to the agent.
        assert_eq!(to((30, 100), &pty), (None, (30, 100)));
        // A terminal past what is composed, or of no size.
        assert_eq!(to((u16::MAX, u16::MAX), &pty), (Some(MAX_SIZE), MAX_SIZE));
        assert_eq!(to((0, 0), &pty), (Some((1, 1)), (1, 1)));
        assert_eq!(sizes, [(30, 100), MAX_SIZE, (1, 1)]);
    }

    #[test]
    fn a_nudge_leaves_the_size_as_it_was() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        for size in [(24, 80), (1, 80)] {
            nudge(&pty, size);
            assert_eq!(pty_size(&pty), size);
        }
    }

    #[test]
    fn the_agent_starts_once_its_group_has_the_terminal_or_there_is_none() {
        let own = getpid();
        let leader = Pid::from_raw(1).unwrap();
        assert!(may_start(Ok(own), own));
        assert!(!may_start(Ok(leader), own));
        assert!(may_start(Err(rustix::io::Errno::NOTTY), own));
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
        assert_eq!(run("kill -9 $$"), 1);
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

    /// Notes its drop, to hold the order.
    struct Raw<'a>(&'a std::cell::RefCell<Vec<&'static str>>);
    impl Drop for Raw<'_> {
        fn drop(&mut self) {
            self.0.borrow_mut().push("raw");
        }
    }
    struct Out<'a>(&'a std::cell::RefCell<Vec<&'static str>>, bool);
    impl Write for Out<'_> {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.0.borrow_mut().push("bytes");
            if self.1 {
                Ok(b.len())
            } else {
                Err(io::ErrorKind::BrokenPipe.into())
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_line_settings_come_back_after_the_bytes_and_whatever_they_did() {
        for works in [true, false] {
            let seen: std::cell::RefCell<Vec<&'static str>> = std::cell::RefCell::default();
            let taken = || {
                seen.borrow_mut().push("taken");
                true
            };
            let clean = || seen.borrow_mut().push("clean");
            let wrote = give_back(&mut Out(&seen, works), b"x", Raw(&seen), Some(clean), taken);
            assert_eq!(wrote, works);
            let order: &[&str] = if works {
                &["bytes", "raw", "taken", "clean"]
            } else {
                &["bytes", "raw"]
            };
            assert_eq!(*seen.borrow(), order);
        }
    }

    /// Bytes written but not yet taken may still be thrown away (a forced
    /// end): the guard is told the terminal is as it was only once they
    /// are taken.
    #[test]
    fn the_guard_is_told_only_once_the_terminal_has_taken_the_bytes() {
        let seen: std::cell::RefCell<Vec<&'static str>> = std::cell::RefCell::default();
        let clean = || seen.borrow_mut().push("clean");
        let wrote = give_back(&mut Out(&seen, true), b"x", Raw(&seen), Some(clean), || {
            false
        });
        assert!(wrote);
        assert_eq!(*seen.borrow(), ["bytes", "raw"]);
    }

    /// A terminal that has taken every byte counts as taken, unless the end
    /// was forced.
    #[test]
    fn a_forced_end_is_never_taken() {
        let (_pty, pts) = pty_process::blocking::open().unwrap();
        assert!(taken_on(&pts, &AtomicBool::new(false)));
        assert!(!taken_on(&pts, &AtomicBool::new(true)));
    }
}
