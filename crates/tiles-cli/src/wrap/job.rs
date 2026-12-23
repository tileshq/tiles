//! The harness's job leader: Tiles leads the harness's pseudo-terminal
//! session, as a shell leads a window's, so that the harness's process
//! group has a parent in its session and a Ctrl-Z stops it (ADR-118).
//! The invisible screen and the relay start every harness under it.

use std::io::{self, Read};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt as _;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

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
/// Tiles itself, in the agent's process group, until that group has the
/// terminal, and then the agent's program in its place.
pub const AGENT: &str = "__agent";

/// How often [`agent`] looks whether its group has the terminal yet.
const LOOK: Duration = Duration::from_millis(2);

/// What `tiles run <first>` does when Tiles started it as a harness's job
/// leader, or as the harness on its way.
#[must_use]
pub fn helper(first: &str, rest: &[String]) -> Option<ExitCode> {
    match first {
        JOB => Some(job(rest)),
        AGENT => Some(agent(rest)),
        _ => None,
    }
}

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
