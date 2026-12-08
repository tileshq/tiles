//! The pass-through relay (ADR-109): a harness Tiles launches directly runs
//! one pseudo-terminal away from the person's terminal only when keys were
//! typed while Tiles waited for the terminal's answers. Those keys reach it
//! first, in order; then every byte passes both ways unchanged, and the
//! window's size, its pixels included, follows the person's terminal.

use std::io::{self, Read as _, Write as _};
use std::os::fd::{AsFd as _, OwnedFd};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{Launch, Session};

/// How often the keys are looked for and the size compared, so both
/// threads stop soon after the harness ends.
const LOOK: Duration = Duration::from_millis(50);

/// Runs `launch` behind the relay, writing `session`'s kept keys to it
/// first, and returns its exit code.
///
/// # Errors
///
/// When the pseudo-terminal cannot be opened or the harness cannot start.
pub fn run(session: Session, launch: &Launch) -> io::Result<i32> {
    let Session { raw, typed } = session;
    let (pty, pts) = pty_process::blocking::open().map_err(io::Error::other)?;
    let outer = rustix::termios::tcgetwinsize(rustix::stdio::stdout()).ok();
    if let Some(ws) = outer {
        rustix::termios::tcsetwinsize(&pty, ws)?;
    }
    super::keys_input(&pts, true)?;
    let mut child = pty_process::blocking::Command::new(&launch.program)
        .args(&launch.args)
        .envs(launch.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .spawn(pts)
        .map_err(|e| {
            io::Error::other(format!(
                "cannot start {}: {e}",
                tiles_term::sanitize::line(&launch.program, 80)
            ))
        })?;
    let done = Arc::new(AtomicBool::new(false));
    let keys = forward_keys(typed, pty.as_fd().try_clone_to_owned()?, Arc::clone(&done));
    let size = follow_size(outer, pty.as_fd().try_clone_to_owned()?, Arc::clone(&done));
    let mut from_child = std::fs::File::from(pty.as_fd().try_clone_to_owned()?);
    let mut stdout = io::stdout().lock();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match from_child.read(&mut buf) {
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
    let status = child.wait()?;
    done.store(true, Ordering::SeqCst);
    let _ = keys.join();
    let _ = size.join();
    drop(raw);
    Ok(status.code().unwrap_or(1))
}

/// Writes `typed` to the harness's pseudo-terminal `pty`, then every key the
/// person types, until `done`: it reads only what is there, so a key typed
/// after the harness ended stays for the shell.
fn forward_keys(
    typed: Vec<u8>,
    pty: OwnedFd,
    done: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    std::thread::spawn(move || {
        let mut to_child = std::fs::File::from(pty);
        if to_child.write_all(&typed).is_err() {
            return;
        }
        let stdin = rustix::stdio::stdin();
        let look = Timespec::try_from(LOOK).unwrap_or(Timespec {
            tv_sec: 0,
            tv_nsec: 50_000_000,
        });
        let mut buf = [0u8; 4096];
        while !done.load(Ordering::SeqCst) {
            match poll(
                &mut [PollFd::from_borrowed_fd(stdin, PollFlags::IN)],
                Some(&look),
            ) {
                Ok(0) => continue,
                Ok(_) => {}
                Err(_) => break,
            }
            match rustix::io::read(stdin, &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if to_child.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
    })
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
