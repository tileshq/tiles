//! The terminal while `tiles pane` holds it (ADR-063): raw mode and the
//! alternate screen, given back on every way out, the start-up probe, and
//! the signals that end the pane or resize it.
//!
//! Raw mode turns Control-C into a byte, so the terminal sends no SIGINT;
//! a signal from elsewhere (`kill`, a closed window) arrives through a
//! self-pipe ([`Signals`]) and ends the loop like `q`. A panic gives the
//! screen back from its hook before the message prints. Only SIGKILL leaves
//! the screen as it was, since nothing can run after it.
//!
//! Bracketed paste (mode 2004) is on from the moment the pane takes the
//! screen, so text pasted into it is never read as keys, and off again on
//! every way out.
//!
//! The settings come back with the input not read yet discarded, so a
//! mouse report the terminal sent as the pane went does not reach the shell
//! as text. A report that arrives after that flush still does. SIGTSTP gives
//! the screen back and stops the pane; SIGCONT takes it again and the pane
//! draws every card. A SIGSTOP from outside cannot be caught, so the screen
//! stays held while the pane is stopped, until SIGCONT draws it again.
//!
//! While the pane's own thread asks a warehouse, another reads the terminal
//! and the signals that end the pane ([`Signals::watched`], ADR-220): the
//! pane is closed there and then, the warehouse not waited for.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tiles_term::input::{Event, Parser};
use tiles_term::pane;

/// The terminal's settings before the pane, for every way out.
static SAVED: OnceLock<Option<rustix::termios::Termios>> = OnceLock::new();
/// Whether the screen was given back already.
static GIVEN_BACK: AtomicBool = AtomicBool::new(false);

/// Gives the screen back once: every mode the pane turned on off, its
/// pictures deleted, the alternate screen left and the terminal's settings
/// restored. Later calls do nothing.
pub fn give_back() {
    if GIVEN_BACK.swap(true, Ordering::SeqCst) {
        return;
    }
    leave();
}

/// Every mode off, the alternate screen left, and the settings restored
/// with the input not read yet thrown away.
///
/// `tcflush`, and not the settings' own flush: on Linux that one empties
/// only the line discipline, and what the terminal sent past it comes
/// through a moment later.
fn leave() {
    let mut out = std::io::stdout();
    let _ = out.write_all(pane::LEAVE.as_bytes());
    let _ = out.flush();
    if let Some(Some(saved)) = SAVED.get() {
        let _ = rustix::termios::tcsetattr(
            rustix::stdio::stdin(),
            rustix::termios::OptionalActions::Now,
            saved,
        );
    }
    let _ = rustix::termios::tcflush(
        rustix::stdio::stdin(),
        rustix::termios::QueueSelector::IFlush,
    );
}

/// Raw mode and the alternate screen again, with `modes` turned on, after
/// a stop. Nothing where the screen was given back for good.
///
/// # Errors
///
/// When the terminal is gone.
pub fn take_again(modes: &str) -> Result<(), String> {
    if GIVEN_BACK.load(Ordering::SeqCst) {
        return Ok(());
    }
    if let Some(Some(saved)) = SAVED.get() {
        let mut raw = saved.clone();
        raw.make_raw();
        let _ = rustix::termios::tcsetattr(
            rustix::stdio::stdin(),
            rustix::termios::OptionalActions::Now,
            &raw,
        );
    }
    write(
        [pane::ENTER, pane::PASTE, pane::FOCUS, modes]
            .concat()
            .as_bytes(),
    )
}

/// The terminal, held until dropped.
pub struct Screen(());

/// What the start-up probe learned.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Probed {
    /// The terminal knows pixel mouse reports (mode 1016).
    pub pixels: bool,
    /// One cell in pixels, from `CSI 16 t`.
    pub cell: Option<(u16, u16)>,
    /// Whether the pane has the keyboard, where the terminal said so as it
    /// was asked for focus reports (mode 1004).
    pub focus: Option<bool>,
    /// It sent its device attributes, so a later one answers another
    /// question.
    pub answered: bool,
}

impl Screen {
    /// Takes the terminal: raw mode, the alternate screen with bracketed
    /// paste on, and a panic hook that gives them back.
    ///
    /// # Errors
    ///
    /// When standard input or output is not a terminal, or the pane ran
    /// once already in this process.
    pub fn take() -> Result<Self, String> {
        let tty = |fd| rustix::termios::isatty(fd);
        if !tty(rustix::stdio::stdin()) || !tty(rustix::stdio::stdout()) {
            return Err("tiles pane needs a terminal on standard input and output".into());
        }
        let saved = rustix::termios::tcgetattr(rustix::stdio::stdin()).ok();
        if SAVED.set(saved.clone()).is_err() {
            return Err("the pane holds the terminal already".into());
        }
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            give_back();
            hook(info);
        }));
        if let Some(saved) = &saved {
            let mut raw = saved.clone();
            raw.make_raw();
            let _ = rustix::termios::tcsetattr(
                rustix::stdio::stdin(),
                rustix::termios::OptionalActions::Now,
                &raw,
            );
        }
        write([pane::ENTER, pane::PASTE].concat().as_bytes())?;
        Ok(Self(()))
    }

    /// Turns focus reports on, asks the terminal about pixel mouse reports
    /// and its cell size, and reads replies until its device attributes
    /// arrive or `wait` passes. `parser` is the one the pane reads with
    /// afterwards: a paste or a report the wait cut in two ends there.
    #[allow(clippy::unused_self)] // Holding the screen proves raw mode is on.
    pub fn probe(&self, wait: Duration, parser: &mut Parser) -> Probed {
        let mut probed = Probed::default();
        if write([pane::FOCUS, pane::PROBE].concat().as_bytes()).is_err() {
            return probed;
        }
        let start = Instant::now();
        while let Some(left) = wait.checked_sub(start.elapsed()) {
            if !readable(left) {
                break;
            }
            let Ok(Some(bytes)) = read() else { break };
            for event in parser.parse(&bytes) {
                match event {
                    Event::PixelMouse(on) => probed.pixels = on,
                    Event::CellSize { width, height } => probed.cell = Some((width, height)),
                    Event::Focus(on) => probed.focus = Some(on),
                    Event::DeviceAttributes => {
                        probed.answered = true;
                        return probed;
                    }
                    _ => {}
                }
            }
        }
        probed
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        give_back();
    }
}

/// Writes and flushes `bytes` to the terminal.
///
/// # Errors
///
/// When the terminal is gone.
pub fn write(bytes: &[u8]) -> Result<(), String> {
    let mut out = std::io::stdout().lock();
    out.write_all(bytes)
        .and_then(|()| out.flush())
        .map_err(|e| format!("cannot write to the terminal: {e}"))
}

/// Reads what the terminal sent; `None` at the end of input.
///
/// # Errors
///
/// When reading fails.
pub fn read() -> Result<Option<Vec<u8>>, String> {
    let mut buf = vec![0u8; 1 << 16];
    let read = std::io::stdin().lock().read(&mut buf);
    match read {
        Ok(0) => Ok(None),
        Ok(n) => {
            buf.truncate(n);
            Ok(Some(buf))
        }
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Ok(Some(Vec::new())),
        Err(e) => Err(format!("cannot read the terminal: {e}")),
    }
}

/// Input that came already.
#[derive(Debug, PartialEq, Eq)]
pub enum Waiting {
    /// None.
    Nothing,
    /// The end of input.
    End,
    /// These bytes.
    Input(Vec<u8>),
}

/// The terminal as the pane's updates use it.
pub trait Tty {
    /// Writes and flushes `bytes`.
    ///
    /// # Errors
    ///
    /// When the terminal is gone.
    fn write(&self, bytes: &[u8]) -> Result<(), String>;
    /// Reads what the terminal sent already, and waits for nothing.
    ///
    /// # Errors
    ///
    /// When reading fails.
    fn waiting(&self) -> Result<Waiting, String>;
    /// Its rows and columns now, where it says.
    fn size(&self) -> Option<(u16, u16)>;
}

/// The terminal [`Screen`] holds.
pub struct Held;

impl Tty for Held {
    fn write(&self, bytes: &[u8]) -> Result<(), String> {
        write(bytes)
    }

    fn waiting(&self) -> Result<Waiting, String> {
        if !readable(Duration::ZERO) {
            return Ok(Waiting::Nothing);
        }
        Ok(read()?.map_or(Waiting::End, Waiting::Input))
    }

    fn size(&self) -> Option<(u16, u16)> {
        Some(size())
    }
}

/// Whether input arrives within `wait`.
fn readable(wait: Duration) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let Ok(wait) = Timespec::try_from(wait) else {
        return false;
    };
    let stdin = rustix::stdio::stdin();
    matches!(
        poll(&mut [PollFd::from_borrowed_fd(stdin, PollFlags::IN)], Some(&wait)),
        Ok(n) if n > 0
    )
}

/// The size a terminal gives a split before it has laid it out, and
/// [`size`]'s answer when it does not say.
pub const FIRST_SIZE: (u16, u16) = (24, 80);

/// The terminal's rows and columns, [`FIRST_SIZE`] when it does not say.
#[must_use]
pub fn size() -> (u16, u16) {
    rustix::termios::tcgetwinsize(rustix::stdio::stdout())
        .ok()
        .filter(|w| w.ws_row > 0 && w.ws_col > 0)
        .map_or(FIRST_SIZE, |w| (w.ws_row, w.ws_col))
}

/// One cell's size from the window size, when the terminal reports pixels.
#[must_use]
pub fn window_cell() -> Option<(u16, u16)> {
    crate::wrap::cell_px_of(rustix::stdio::stdout())
}

/// What woke the loop.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // Independent wake-ups, any of them together.
pub struct Ready {
    /// A signal asked the pane to end.
    pub quit: bool,
    /// The window changed size.
    pub resize: bool,
    /// The terminal sent input.
    pub input: bool,
    /// The MCP server that opened the pane asked something, or went.
    pub agent: bool,
    /// The card being loaded is here, or is not to be had.
    pub loaded: bool,
    /// SIGTSTP: give the screen back and stop.
    pub stop: bool,
    /// SIGCONT: the pane runs again and takes the screen.
    pub cont: bool,
    /// The time the wait was given passed with none of the above.
    pub quiet: bool,
}

/// The self-pipes SIGINT, SIGTERM, SIGHUP and SIGQUIT (`quit`), SIGWINCH
/// (`resize`), SIGTSTP (`stop`) and SIGCONT (`cont`) write to.
pub struct Signals {
    quit: std::io::PipeReader,
    resize: std::io::PipeReader,
    stop: std::io::PipeReader,
    cont: std::io::PipeReader,
}

impl Signals {
    /// Routes the signals to their pipes.
    ///
    /// # Errors
    ///
    /// When a pipe or a handler cannot be made.
    pub fn register() -> Result<Self, String> {
        use signal_hook::consts::{SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGWINCH};
        let failed = |e: std::io::Error| format!("cannot route signals: {e}");
        let (quit, quit_tx) = std::io::pipe().map_err(failed)?;
        for signal in [SIGINT, SIGTERM, SIGHUP, SIGQUIT] {
            signal_hook::low_level::pipe::register(signal, quit_tx.try_clone().map_err(failed)?)
                .map_err(failed)?;
        }
        let (resize, resize_tx) = std::io::pipe().map_err(failed)?;
        signal_hook::low_level::pipe::register(SIGWINCH, resize_tx).map_err(failed)?;
        let (stop, stop_tx) = std::io::pipe().map_err(failed)?;
        signal_hook::low_level::pipe::register(SIGTSTP, stop_tx).map_err(failed)?;
        let (cont, cont_tx) = std::io::pipe().map_err(failed)?;
        signal_hook::low_level::pipe::register(SIGCONT, cont_tx).map_err(failed)?;
        Ok(Self {
            quit,
            resize,
            stop,
            cont,
        })
    }

    /// Gives the screen back and stops the pane, as SIGTSTP would have
    /// without its handler, and returns once it runs again. The SIGCONT
    /// that runs it wakes the loop as any does, and that takes the screen
    /// again: its handler may run on another thread, after this returns.
    pub fn stop(&self) {
        drain(&self.stop);
        leave();
        let _ =
            rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::STOP);
    }

    /// Blocks until a signal, input or something on `agent`, the line to
    /// the MCP server that opened the pane, arrives, or `loading` ends. With
    /// no `within` there is no timer: an idle pane wakes for nothing. With
    /// one, the wait ends after it with nothing ready.
    pub fn wait(
        &self,
        agent: Option<std::os::fd::BorrowedFd<'_>>,
        loading: Option<std::os::fd::BorrowedFd<'_>>,
        within: Option<Duration>,
    ) -> Ready {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let stdin = rustix::stdio::stdin();
        let on = |fd| PollFd::from_borrowed_fd(fd, PollFlags::IN);
        // Each descriptor once: macOS gives an event to only the last entry
        // of a descriptor listed twice.
        let mut fds = vec![
            on(self.quit.as_fd()),
            on(self.resize.as_fd()),
            on(self.stop.as_fd()),
            on(self.cont.as_fd()),
            on(stdin),
        ];
        fds.extend(agent.map(on));
        fds.extend(loading.map(on));
        // A wait too long to tell the system is no shorter than none.
        let within = within.and_then(|w| Timespec::try_from(w).ok());
        let Ok(woken) = poll(&mut fds, within.as_ref()) else {
            return Ready::default();
        };
        let hit = |fd: &PollFd<'_>| !fd.revents().is_empty();
        let ready = Ready {
            quit: hit(&fds[0]),
            resize: hit(&fds[1]),
            stop: hit(&fds[2]),
            cont: hit(&fds[3]),
            input: hit(&fds[4]),
            agent: agent.is_some() && hit(&fds[5]),
            loaded: loading.is_some() && fds.last().is_some_and(hit),
            quiet: woken == 0,
        };
        if ready.resize {
            drain(&self.resize);
        }
        if ready.cont {
            drain(&self.cont);
        }
        ready
    }

    /// Runs `ask` on this thread while another reads the terminal with
    /// `parser`: for a source that may take long to answer and cannot be
    /// asked from another thread (ADR-220). A key that closes the pane, the
    /// end of input or a signal that ends it gives the screen back and ends
    /// the process there, as `q` ends the pane, without waiting for `ask`,
    /// and prints `ending` once the screen is back, the lines the pane ends
    /// with; `q` itself only as `q` says, since the keys `?` shows and a name
    /// being typed take it as their own. Returns what else the terminal
    /// sent meanwhile, in the order it came, for the pane to act on. A
    /// resize, a stop and the line to the server wait for `ask`. Where no
    /// thread can be started `ask` runs unwatched.
    pub fn watched(
        &self,
        parser: &mut Parser,
        q: super::OnQ,
        ending: &[String],
        ask: &mut dyn FnMut(),
    ) -> Vec<Event> {
        let Ok((asked, done)) = std::io::pipe() else {
            ask();
            return Vec::new();
        };
        std::thread::scope(|scope| {
            let watch = std::thread::Builder::new()
                .spawn_scoped(scope, || self.watch(&asked, parser, q, ending));
            ask();
            // The thread that watches ends once nothing can write here.
            drop(done);
            match watch.map(std::thread::ScopedJoinHandle::join) {
                Ok(Ok(sent)) => sent,
                Ok(Err(panic)) => std::panic::resume_unwind(panic),
                Err(_) => Vec::new(),
            }
        })
    }

    /// Reads the terminal with `parser` until `asked` ends, and returns
    /// what it sent; ends the process at what closes the pane, a `q` as `q`
    /// says, with `ending` printed. An ESC with nothing after it is the Escape
    /// key after [`super::ESCAPE_WAIT`], as in the pane's own loop, and is
    /// taken by `q` like any other key, so a `q` typed after it is a `q`.
    fn watch(
        &self,
        asked: &std::io::PipeReader,
        parser: &mut Parser,
        mut q: super::OnQ,
        ending: &[String],
    ) -> Vec<Event> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let on = |fd| PollFd::from_borrowed_fd(fd, PollFlags::IN);
        let mut sent = Vec::new();
        // When the ESC that began nothing yet was read.
        let mut lone: Option<Instant> = None;
        loop {
            lone = parser
                .escape_waits()
                .then(|| lone.unwrap_or_else(Instant::now));
            let within = lone
                .map(|at| super::ESCAPE_WAIT.saturating_sub(at.elapsed()))
                .and_then(|wait| Timespec::try_from(wait).ok());
            let mut fds = [
                on(self.quit.as_fd()),
                on(rustix::stdio::stdin()),
                on(asked.as_fd()),
            ];
            let from = sent.len();
            match poll(&mut fds, within.as_ref()) {
                Ok(0) => parser.quiet(&mut sent),
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(_) => return sent,
            }
            let [quit, input, done] = fds.map(|fd| !fd.revents().is_empty());
            if quit {
                end(ending);
            }
            if input {
                match read() {
                    Ok(Some(bytes)) => parser.feed(&bytes, &mut sent),
                    Ok(None) => end(ending),
                    Err(_) => return sent,
                }
            }
            for event in &sent[from..] {
                let (ends, next) = q.takes(event);
                if ends {
                    end(ending);
                }
                q = next;
            }
            if done {
                return sent;
            }
        }
    }

    /// Waits up to `within` for a signal alone, and leaves input and the line
    /// to the server unread.
    pub fn wait_signal(&self, within: Duration) -> Ready {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let on = |fd| PollFd::from_borrowed_fd(fd, PollFlags::IN);
        let mut fds = [on(self.quit.as_fd()), on(self.resize.as_fd())];
        let Ok(within) = Timespec::try_from(within) else {
            return Ready::default();
        };
        if !matches!(poll(&mut fds, Some(&within)), Ok(n) if n > 0) {
            return Ready::default();
        }
        let ready = Ready {
            quit: !fds[0].revents().is_empty(),
            resize: !fds[1].revents().is_empty(),
            ..Ready::default()
        };
        if ready.resize {
            drain(&self.resize);
        }
        ready
    }
}

/// Gives the screen back, takes [`super::DRAWS`] for good so no thread is in
/// the drawing library as the process ends, prints `ending` and ends the
/// process with success, as `q` ends the pane: from the thread that watches
/// the terminal while the pane's own waits for a source, which cannot be
/// told to stop. The pane's thread holds the lock only while it is in the
/// library, so this waits for it to leave, never for the source.
fn end(ending: &[String]) -> ! {
    give_back();
    let _ends = std::mem::ManuallyDrop::new(super::draws());
    let mut out = std::io::stdout().lock();
    for line in ending {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
    std::process::exit(0)
}

/// Reads what a signal wrote to its pipe, which poll said is readable.
fn drain(pipe: &std::io::PipeReader) {
    if pending(pipe) {
        let mut drain = [0u8; 64];
        let _ = (&*pipe).read(&mut drain);
    }
}

/// Whether a signal wrote to `pipe`, waiting for nothing.
fn pending(pipe: &std::io::PipeReader) -> bool {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let mut fds = [PollFd::from_borrowed_fd(pipe.as_fd(), PollFlags::IN)];
    matches!(poll(&mut fds, Some(&Timespec::default())), Ok(n) if n > 0)
}
