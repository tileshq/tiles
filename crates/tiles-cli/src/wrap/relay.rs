//! The pass-through relay (ADR-109): a harness Tiles launches directly runs
//! one pseudo-terminal away from the person's terminal only when keys were
//! typed while Tiles waited for the terminal's answers. Those keys reach it
//! first, in order; then every byte passes both ways unchanged, and the
//! window's size, its pixels included, follows the person's terminal. The
//! harness runs under its job leader, as on the invisible screen
//! ([`job::job`]): a Ctrl-Z it stops itself with stops `tiles run` as the
//! shell's job, and `fg` brings both back.

use std::io::{self, Read as _, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process};

use super::{Launch, RawGuard, Session, job};

/// How often the keys are looked for and the size compared, so both
/// threads stop soon after the harness ends.
const LOOK: Duration = Duration::from_millis(50);

/// How long what the harness wrote before it stopped is waited for before
/// Tiles gives the terminal back: the modes it undid on its way out.
const LAST_WORDS: Duration = Duration::from_millis(150);

/// Runs `launch` behind the relay, writing `session`'s kept keys to it
/// first, and returns its exit code.
///
/// # Errors
///
/// When the pseudo-terminal cannot be opened or the harness's job leader
/// cannot start.
pub fn run(session: Session, launch: &Launch) -> io::Result<i32> {
    let (raw, typed) = session.into_parts();
    let (pty, pts) = pty_process::blocking::open().map_err(io::Error::other)?;
    let outer = rustix::termios::tcgetwinsize(rustix::stdio::stdout()).ok();
    if let Some(ws) = outer {
        rustix::termios::tcsetwinsize(&pty, ws)?;
    }
    super::keys_input(&pts, true)?;
    let child = pty_process::blocking::Command::new(std::env::current_exe()?)
        .args(["run", job::JOB, &launch.program])
        .args(&launch.args)
        .envs(launch.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .spawn(pts)
        .map_err(|e| {
            io::Error::other(format!(
                "cannot start {}: {e}",
                tiles_term::sanitize::line(&launch.program, 80)
            ))
        })?;
    let leader = Pid::from_child(&child);
    let (stopped, stops) = mpsc::channel();
    let ended = std::thread::spawn(move || {
        job::follow(leader, |_| {
            let _ = stopped.send(());
        })
    });
    let done = Arc::new(AtomicBool::new(false));
    let keys = forward_keys(typed, pty.as_fd().try_clone_to_owned()?, Arc::clone(&done));
    let size = follow_size(outer, pty.as_fd().try_clone_to_owned()?, Arc::clone(&done));
    let raw = pass_out(pty.as_fd().try_clone_to_owned()?, raw, &stops, || {
        let _ = kill_process(leader, Signal::CONT);
    });
    let code = ended.join().unwrap_or(1);
    done.store(true, Ordering::SeqCst);
    let _ = keys.join();
    let _ = size.join();
    drop(raw);
    Ok(code)
}

/// Writes everything the harness writes to its pseudo-terminal `pty` to the
/// person's terminal until it has no writer left. Each time the harness's
/// job stops (a message on `stops`), once what it wrote before has come,
/// the person's terminal is given back as `raw` found it and Tiles stops as
/// the shell's job; when the person comes back, the terminal is taken raw
/// again and `go_on` continues the job. Returns the terminal's guard.
fn pass_out(
    pty: OwnedFd,
    raw: RawGuard,
    stops: &mpsc::Receiver<()>,
    mut go_on: impl FnMut(),
) -> RawGuard {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut raw = Some(raw);
    let mut from_child = std::fs::File::from(pty);
    let mut stdout = io::stdout().lock();
    let mut buf = vec![0u8; 64 * 1024];
    let look = Timespec::try_from(LOOK).ok();
    let mut stopping: Option<Instant> = None;
    loop {
        if stops.try_recv().is_ok() {
            stopping.get_or_insert(Instant::now() + LAST_WORDS);
        }
        if stopping.is_some_and(|at| Instant::now() >= at) {
            stopping = None;
            drop(raw.take());
            let _ = job::stop();
            // Continued in the background (`bg`): the terminal is the
            // shell's, and taking it would stop Tiles again. Until `fg`.
            while super::ours() == Some(false) {
                std::thread::sleep(super::READ_AGAIN);
            }
            raw = Some(RawGuard::enter());
            go_on();
        }
        match poll(
            &mut [PollFd::new(&from_child, PollFlags::IN)],
            look.as_ref(),
        ) {
            Ok(0) | Err(rustix::io::Errno::INTR) => continue,
            Ok(_) => {}
            Err(_) => break,
        }
        match from_child.read(&mut buf) {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if stdout
                    .write_all(&buf[..n])
                    .and_then(|()| stdout.flush())
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    raw.unwrap_or(RawGuard(None))
}

/// Writes `typed` to the harness's pseudo-terminal `pty`, then every key the
/// person types, until `done`: it reads only what is there, and only while
/// the terminal is Tiles', so a key typed after the harness ended, or while
/// it is stopped, stays for the shell. A read that fails or ends is made
/// again as the wrapper's is ([`super::keys_from`]).
fn forward_keys(
    typed: Vec<u8>,
    pty: OwnedFd,
    done: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut to_child = std::fs::File::from(pty);
        if to_child.write_all(&typed).is_err() {
            return;
        }
        let ours = || {
            if done.load(Ordering::SeqCst) {
                None
            } else {
                super::ours()
            }
        };
        super::keys_from(&mut Keys(&done), ours, LOOK, |bytes| {
            to_child.write_all(&bytes).is_ok()
        });
    })
}

/// The person's keys on standard input until `.0`, when a read ends: read
/// only once there are some, while the terminal is not another group's.
struct Keys<'a>(&'a AtomicBool);

impl io::Read for Keys<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let stdin = rustix::stdio::stdin();
        let look = Timespec::try_from(LOOK).unwrap_or(Timespec {
            tv_sec: 0,
            tv_nsec: 50_000_000,
        });
        while !self.0.load(Ordering::SeqCst) {
            match poll(
                &mut [PollFd::from_borrowed_fd(stdin, PollFlags::IN)],
                Some(&look),
            ) {
                // A signal (the SIGCONT of `fg`) only woke it.
                Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                Ok(_) => {}
                Err(e) => return Err(e.into()),
            }
            // A read while the shell has the terminal would stop Tiles.
            if super::ours() == Some(false) {
                std::thread::sleep(LOOK);
                continue;
            }
            return Ok(rustix::io::read(stdin, buf)?);
        }
        Ok(0)
    }
}

/// Gives the harness's pseudo-terminal `pty` the person's window size,
/// rows, columns and pixels, each time it changes from `start`, until
/// `done`.
fn follow_size(
    start: Option<rustix::termios::Winsize>,
    pty: OwnedFd,
    done: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let same = |a: &rustix::termios::Winsize, b: &rustix::termios::Winsize| {
            (a.ws_row, a.ws_col, a.ws_xpixel, a.ws_ypixel)
                == (b.ws_row, b.ws_col, b.ws_xpixel, b.ws_ypixel)
        };
        let mut last = start;
        while !done.load(Ordering::SeqCst) {
            std::thread::sleep(LOOK);
            let Ok(now) = rustix::termios::tcgetwinsize(rustix::stdio::stdout()) else {
                continue;
            };
            if last.as_ref().is_none_or(|l| !same(l, &now)) {
                let _ = rustix::termios::tcsetwinsize(&pty, now);
                last = Some(now);
            }
        }
    })
}
