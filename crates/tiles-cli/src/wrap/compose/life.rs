//! The session's life: the size, the signals, and the order in which the
//! terminal is given back.

use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGWINCH};
use tiles_term::compose::MAX_SIZE;

use crate::wrap::job::signal_code;

/// How long a signal's orderly end may take. Past it the process ends as it
/// is and the guard gives the terminal back: a terminal that takes no bytes
/// must not keep a killed session alive.
const ORDERLY: Duration = Duration::from_secs(2);

/// What a signal asks of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The terminal changed size.
    Resize,
    /// End, as signal `n` would have ended it.
    Quit(i32),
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
/// settings are held from then on (see `SETTINGS` for what that covers).
fn force_after(wait: Duration, code: i32) {
    arm(wait, move || {
        unsent_dropped();
        std::process::exit(code);
    });
}

/// [`force_after`]'s timer, with its `end` given. It stands apart only for
/// the test of which mark the forced end sets: the real end ends the
/// process.
fn arm(wait: Duration, end: impl FnOnce() + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(wait);
        end_forced(&FORCED, end);
    })
}

/// The forced end: with the line settings held, marks the end `forced`,
/// then runs `end`, which throws away what the terminal has not taken and
/// ends the process.
fn end_forced(forced: &AtomicBool, end: impl FnOnce()) {
    let _settings = super::super::settings();
    forced.store(true, Ordering::SeqCst);
    end();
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
    if rustix::process::getsid(None) != Ok(rustix::process::getpid()) {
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
    /// Answered after the server's start, width first, with the display's
    /// scale where the answers prove it (ADR-140): the server was started
    /// with no cell, so with no scale either.
    Late(u16, u16, Option<u8>),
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
            Self::Late(w, h, None) => format!("{cols} {rows} {w}x{h}"),
            Self::Late(w, h, Some(scale)) => format!("{cols} {rows} {w}x{h} {scale}"),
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

    /// The forced end marks itself forced before it throws anything away,
    /// with the line settings held: from then on the terminal is never
    /// taken, whatever it took.
    #[test]
    fn a_forced_end_marks_itself_forced_before_it_ends() {
        let (_pty, pts) = pty_process::blocking::open().unwrap();
        let forced = AtomicBool::new(false);
        let mut ended = false;
        end_forced(&forced, || {
            assert!(forced.load(Ordering::SeqCst), "ended before it was marked");
            assert!(
                super::super::super::SETTINGS.try_lock().is_err(),
                "ended without the line settings held"
            );
            ended = true;
        });
        assert!(ended);
        assert!(!taken_on(&pts, &forced));
    }

    /// The end `force_after` arms sets the mark [`taken`] reads, and no
    /// other. The mark is the whole process's, so it is set in a child copy
    /// of this test binary.
    #[test]
    fn the_armed_end_sets_the_mark_taken_reads() {
        const CHILD: &str = "TILES_TEST_ARMED_END";
        if std::env::var_os(CHILD).is_some() {
            let (_pty, pts) = pty_process::blocking::open().unwrap();
            assert!(taken_on(&pts, &FORCED), "forced before the end was armed");
            arm(Duration::ZERO, || {}).join().unwrap();
            assert!(!taken_on(&pts, &FORCED), "the armed end set another mark");
            return;
        }
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "wrap::compose::life::tests::the_armed_end_sets_the_mark_taken_reads",
                "--exact",
            ])
            .env(CHILD, "1")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success(), "{out}");
        assert!(out.contains("1 passed"), "{out}");
    }
}
