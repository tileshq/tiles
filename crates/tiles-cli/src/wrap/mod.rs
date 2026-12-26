//! What `tiles run` needs of the terminal before and around the composed
//! screen ([`compose`]): the session's first questions and the keys typed
//! meanwhile ([`Session`]), the harness's launch, and the card cache's
//! reader ([`pictures`]).

#[cfg(test)]
mod differential;
pub mod job;
pub mod pictures;

use std::io::{self, Read, Write};
use std::os::fd::{AsFd, BorrowedFd};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tiles_term::detect::{Replies, Route};

/// How long the second round of questions waits for the terminal's answers
/// (the invisible screen's): a terminal asked it answered the first round.
pub const QUERY_WAIT: Duration = Duration::from_millis(600);

/// How long the first round of questions waits for the device attributes
/// reply, which ends the answers, from a terminal Tiles cannot name
/// (ADR-109). A terminal answers in tens of milliseconds, but a kitty that
/// has just started on a busy host answered 3687 ms late, and a remote one
/// answers a round trip later: its answers are read and used however every
/// path goes on, so none reaches the screen as text or the harness as keys.
/// Only a terminal that never answers device attributes waits it out.
pub const ANSWER_WAIT: Duration = Duration::from_secs(3);

/// [`ANSWER_WAIT`] for a terminal its environment or its XTVERSION names
/// ([`tiles_term::detect::names`]): every terminal Tiles knows answers
/// device attributes, so the wait ends at its answer, however slow.
pub const NAMED_WAIT: Duration = Duration::from_secs(10);

/// What the wrapper runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// The harness program.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// Variables added to its environment.
    pub env: Vec<(String, String)>,
}

/// What the composed screen knows of the session beyond the route.
#[derive(Debug, Clone, Copy, Default)]
pub struct Motion {
    /// The run's token: only cards carrying it are drawn or sent ahead.
    pub session: u64,
    /// The harness's side panel ([`crate::harness::Harness::side_panel`]):
    /// no card draws over it.
    pub panel: Option<(u16, u16)>,
    /// Variables detection did not count, and why
    /// ([`tiles_term::detect::Detected::ignored`]): the trace's session line
    /// says so.
    pub ignored: Option<&'static str>,
}

/// Writes the conversation's width in a terminal `cols` wide, and the
/// terminal's `rows`, to the file the MCP server of session `session` reads
/// on every call ([`conversation_file`]), so a card made after a resize fits.
fn note_size(
    cache_dir: &std::path::Path,
    session: u64,
    panel: Option<(u16, u16)>,
    (rows, cols): (u16, u16),
) {
    let width = conversation_cols(panel, cols);
    let _ = std::fs::write(
        conversation_file(cache_dir, session),
        format!("{width} {rows}"),
    );
}

/// Columns left of a harness's side `panel`
/// ([`crate::harness::Harness::side_panel`]) in a terminal `cols` wide:
/// where its conversation ends.
#[must_use]
pub fn conversation_cols(panel: Option<(u16, u16)>, cols: u16) -> u16 {
    match panel {
        Some((above, width)) if cols > above => cols.saturating_sub(width),
        _ => cols,
    }
}

/// The file holding session `session`'s conversation width in columns and
/// the terminal's height in rows.
#[must_use]
pub fn conversation_file(cache_dir: &std::path::Path, session: u64) -> std::path::PathBuf {
    cache_dir.join(format!("cols-{session:016x}"))
}

/// Held while the session's end puts the line settings back (`RawGuard`'s
/// drop): a forced end holds it until the process is gone, so that does
/// not turn its output on again. `RawGuard::enter`, `TimedReads::start`
/// and `TimedReads`' drop set the line settings without it.
static SETTINGS: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// [`SETTINGS`], held.
fn settings() -> std::sync::MutexGuard<'static, ()> {
    SETTINGS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Puts the user's terminal back as it was, however the wrapper ends.
struct RawGuard(Option<rustix::termios::Termios>);

impl RawGuard {
    fn enter() -> Self {
        let stdin = rustix::stdio::stdin();
        let Ok(saved) = rustix::termios::tcgetattr(stdin) else {
            return Self(None);
        };
        let mut raw = saved.clone();
        raw.make_raw();
        let _ = rustix::termios::tcsetattr(stdin, rustix::termios::OptionalActions::Now, &raw);
        Self(Some(saved))
    }

    /// Leaves the line settings as they are now.
    fn disarm(mut self) {
        self.0 = None;
    }
}

impl Drop for RawGuard {
    fn drop(&mut self) {
        if let Some(saved) = &self.0 {
            let _settings = settings();
            let _ = rustix::termios::tcsetattr(
                rustix::stdio::stdin(),
                rustix::termios::OptionalActions::Now,
                saved,
            );
        }
    }
}

/// Takes the echo, the signal keys, the line editing and Enter's turn into
/// a newline out of the input of the harness's terminal `pts`, before the
/// harness starts, when keys were `kept` for it (ADR-109): the kept keys then
/// reach the harness byte for byte, and are not shown a second time, the
/// person's terminal having echoed those typed before Tiles took it. Every
/// harness takes its terminal raw itself; the output modes stay.
///
/// # Errors
///
/// When the terminal's modes cannot be read or set.
pub(crate) fn keys_input(pts: &impl AsFd, kept: bool) -> io::Result<()> {
    use rustix::termios::{InputModes, LocalModes, OptionalActions, SpecialCodeIndex};
    if !kept {
        return Ok(());
    }
    let mut modes = rustix::termios::tcgetattr(pts)?;
    modes.input_modes -= InputModes::IGNBRK
        | InputModes::BRKINT
        | InputModes::PARMRK
        | InputModes::ISTRIP
        | InputModes::INLCR
        | InputModes::IGNCR
        | InputModes::ICRNL
        | InputModes::IXON;
    modes.local_modes -= LocalModes::ECHO
        | LocalModes::ECHONL
        | LocalModes::ICANON
        | LocalModes::ISIG
        | LocalModes::IEXTEN;
    modes.special_codes[SpecialCodeIndex::VMIN] = 1;
    modes.special_codes[SpecialCodeIndex::VTIME] = 0;
    rustix::termios::tcsetattr(pts, OptionalActions::Now, &modes)?;
    Ok(())
}

fn size() -> (u16, u16) {
    rustix::termios::tcgetwinsize(rustix::stdio::stdout())
        .ok()
        .filter(|w| w.ws_row > 0 && w.ws_col > 0)
        .map_or((24, 80), |w| (w.ws_row, w.ws_col))
}

/// The pixel size of one cell, from the window size when the terminal
/// reports it.
#[must_use]
pub fn winsize_cell_px() -> Option<(u16, u16)> {
    cell_px_of(rustix::stdio::stdout())
}

/// The pixel size of one cell of the terminal `fd`, from its window size.
#[must_use]
pub fn cell_px_of(fd: impl AsFd) -> Option<(u16, u16)> {
    let w = rustix::termios::tcgetwinsize(fd).ok()?;
    (w.ws_xpixel > 0 && w.ws_ypixel > 0 && w.ws_col > 0 && w.ws_row > 0)
        .then(|| (w.ws_xpixel / w.ws_col, w.ws_ypixel / w.ws_row))
}

/// Starts reading the user's keys into a channel. Only the wrapper reads
/// them this way, once the startup query is over, so a harness launched
/// directly is the only reader of its terminal.
fn read_keys() -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        keys_from(&mut Keys, ours, READ_AGAIN, |bytes| tx.send(bytes).is_ok());
    });
    rx
}

/// How long a read of the keys that failed waits before the next, and a
/// wait for the terminal to be this group's again between two looks.
const READ_AGAIN: Duration = Duration::from_millis(20);

/// The person's keys on standard input, read only while the terminal is
/// not another process group's: a read there stops the whole process
/// (SIGTTIN), and a stop while the shell's terminal goes away may never be
/// ended. So keys are waited for first, and read in the foreground.
struct Keys;

impl Read for Keys {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        use rustix::event::{PollFd, PollFlags, poll};
        let stdin = rustix::stdio::stdin();
        loop {
            match poll(&mut [PollFd::from_borrowed_fd(stdin, PollFlags::IN)], None) {
                Ok(_) => {}
                Err(rustix::io::Errno::INTR) => continue,
                Err(e) => return Err(e.into()),
            }
            if ours() == Some(false) {
                std::thread::sleep(READ_AGAIN);
                continue;
            }
            return Ok(rustix::io::read(stdin, buf)?);
        }
    }
}

/// Whether the terminal is this process group's: `None` when that cannot
/// be told.
fn ours() -> Option<bool> {
    let foreground = rustix::termios::tcgetpgrp(rustix::stdio::stdin()).ok()?;
    Some(foreground == rustix::process::getpgrp())
}

/// Reads of the keys that may fail or end in a row, the terminal this
/// process group's, before the terminal counts as gone.
const FAILS: u32 = 5;

/// Reads `from` and gives each read to `to`, until `to` refuses one or the
/// terminal is gone.
///
/// A read can fail, or end, though the terminal is not gone: macOS fails
/// the read under way when Ctrl-Z stops Tiles and the shell takes the
/// terminal, and Tiles sees the failure only after `fg`. So a read that
/// fails is made again: at once when it was interrupted, after `wait`
/// while `ours` says the terminal is another group's (the shell's, or
/// Tiles' own in the background), counted while it is this group's. The
/// terminal is gone at [`FAILS`] in a row, or when `ours` cannot tell.
fn keys_from(
    from: &mut impl Read,
    mut ours: impl FnMut() -> Option<bool>,
    wait: Duration,
    mut to: impl FnMut(Vec<u8>) -> bool,
) {
    let mut buf = [0u8; 4096];
    let mut failed = 0;
    loop {
        match from.read(&mut buf) {
            Ok(n) if n > 0 => {
                failed = 0;
                if !to(buf[..n].to_vec()) {
                    return;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Ok(_) | Err(_) => {
                match ours() {
                    Some(false) => {}
                    Some(true) => {
                        failed += 1;
                        if failed >= FAILS {
                            return;
                        }
                    }
                    None => return,
                }
                std::thread::sleep(wait);
            }
        }
    }
}

/// The user's terminal while Tiles owns it, in raw mode.
pub struct Session {
    raw: RawGuard,
    /// Keys typed while Tiles waited for the terminal's answers, for the
    /// harness before any typed later.
    typed: Vec<u8>,
    /// What the terminal sent after those answers that Tiles read while it
    /// asked where the cursor is, the answer taken out: keys the harness
    /// gets once it has started, as it would have had them unread, with no
    /// hand-over of kept keys ([`keys_input`]).
    unread: Vec<u8>,
}

/// Keys kept that no harness took, the session gone (`tiles run` stopped
/// before a harness started): lost, as `tiles doctor`'s are, and the person
/// is told so once the terminal has its line settings back (ADR-109).
impl Drop for Session {
    fn drop(&mut self) {
        drop(std::mem::replace(&mut self.raw, RawGuard(None)));
        if !self.typed.is_empty() || !self.unread.is_empty() {
            eprintln!("{}", crate::KEYS_NOT_KEPT);
        }
    }
}

impl Session {
    /// Whether standard input and output are a terminal, which
    /// [`Session::start`] takes.
    #[must_use]
    pub fn terminal() -> bool {
        let tty = |fd| rustix::termios::isatty(fd);
        tty(rustix::stdio::stdin()) && tty(rustix::stdio::stdout())
    }

    /// Takes the terminal, when standard input and output are one.
    #[must_use]
    pub fn start() -> Option<Self> {
        if !Self::terminal() {
            return None;
        }
        Some(Self {
            raw: RawGuard::enter(),
            typed: Vec::new(),
            unread: Vec::new(),
        })
    }

    /// The terminal's saved line settings and the kept keys, for a way on
    /// that gives the keys to the harness. Keys left [`Session::unread`]
    /// follow them: only the wrapper's [`run`] passes those on apart.
    fn into_parts(mut self) -> (RawGuard, Vec<u8>) {
        let raw = std::mem::replace(&mut self.raw, RawGuard(None));
        let mut typed = std::mem::take(&mut self.typed);
        typed.append(&mut self.unread);
        (raw, typed)
    }

    /// Gives the terminal back with no harness to take the kept keys:
    /// whether keys were kept, now lost. The caller says so ([`Drop`]
    /// would, at once).
    #[must_use]
    pub fn let_go(self) -> bool {
        let (raw, typed) = self.into_parts();
        drop(raw);
        !typed.is_empty()
    }

    /// Asks the terminal what it is with `questions`
    /// ([`tiles_term::detect::questions`]), waiting longer where it is
    /// `named` ([`collect_replies`]). What the terminal sent before the
    /// questions is read first ([`typed_ahead`]). Keys sent after the replies
    /// stay unread for the harness, and keys typed ahead or among them are
    /// kept for it.
    pub fn query(&mut self, questions: &str, named: bool) -> Replies {
        let (keys, cut) = typed_ahead(rustix::stdio::stdin());
        self.typed.extend(keys);
        let mut out = io::stdout();
        if out
            .write_all(questions.as_bytes())
            .and_then(|()| out.flush())
            .is_err()
        {
            return Replies::default();
        }
        let (replies, typed) = collect_replies(rustix::stdio::stdin(), named, cut);
        self.typed.extend(typed);
        replies
    }
}

/// The controlling terminal, `/dev/tty`, in raw mode until dropped, for
/// `tiles check` and `tiles doctor` when their output goes to a pipe.
pub struct Tty {
    file: std::fs::File,
    saved: Option<rustix::termios::Termios>,
    /// Keys typed while Tiles waited for the terminal's answers.
    typed: Vec<u8>,
}

impl Tty {
    /// The controlling terminal.
    pub const PATH: &str = "/dev/tty";

    /// Opens `path` and puts it in raw mode.
    ///
    /// # Errors
    ///
    /// When it cannot be opened or is not a terminal.
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let shown = || tiles_term::sanitize::line(&path.display().to_string(), 200);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| format!("{} cannot be opened: {e}", shown()))?;
        if !rustix::termios::isatty(&file) {
            return Err(format!("{} is not a terminal", shown()));
        }
        let saved = rustix::termios::tcgetattr(&file).ok();
        if let Some(saved) = &saved {
            let mut raw = saved.clone();
            raw.make_raw();
            let _ = rustix::termios::tcsetattr(&file, rustix::termios::OptionalActions::Now, &raw);
        }
        Ok(Self {
            file,
            saved,
            typed: Vec::new(),
        })
    }

    /// Asks the terminal what it is, as [`Session::query`] does.
    pub fn query(&mut self, questions: &str, named: bool) -> Replies {
        let (keys, cut) = typed_ahead(self.file.as_fd());
        self.typed.extend(keys);
        if self
            .file
            .write_all(questions.as_bytes())
            .and_then(|()| self.file.flush())
            .is_err()
        {
            return Replies::default();
        }
        let (replies, typed) = collect_replies(self.file.as_fd(), named, cut);
        self.typed.extend(typed);
        replies
    }

    /// The terminal itself, for its window size.
    #[must_use]
    pub fn fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        if let Some(saved) = &self.saved {
            let _ = rustix::termios::tcsetattr(
                &self.file,
                rustix::termios::OptionalActions::Now,
                saved,
            );
        }
    }
}

/// The terminal `tiles check` and `tiles doctor` ask: standard input and
/// output when both are one, else `/dev/tty` when one of them is, so a
/// report piped into a file still describes the terminal it ran in, and
/// none when neither is. `tiles run` keeps [`Session`], since the wrapper
/// owns standard input and output.
pub enum Probe {
    /// Standard input and output.
    Stdio(Session),
    /// The controlling terminal.
    Tty(Tty),
}

impl Probe {
    /// The terminal to ask.
    ///
    /// # Errors
    ///
    /// Why neither standard input and output nor `/dev/tty` can be asked.
    pub fn open() -> Result<Self, String> {
        Self::open_at(std::path::Path::new(Tty::PATH))
    }

    /// [`Probe::open`] with `tty` as the controlling terminal.
    ///
    /// # Errors
    ///
    /// As [`Probe::open`].
    pub fn open_at(tty: &std::path::Path) -> Result<Self, String> {
        if let Some(s) = Session::start() {
            return Ok(Self::Stdio(s));
        }
        let terminal = |fd| rustix::termios::isatty(fd);
        let stdio = (
            terminal(rustix::stdio::stdin()),
            terminal(rustix::stdio::stdout()),
        );
        Self::beside(stdio, tty)
    }

    /// `tty` when one of standard input and output (`stdio`) is a
    /// terminal: a report piped from a shell (`tiles check | tee`) still
    /// describes the terminal it ran in, while a run with neither, such as
    /// an agent's, asks no terminal and writes nothing to one.
    fn beside(stdio: (bool, bool), tty: &std::path::Path) -> Result<Self, String> {
        if stdio == (false, false) {
            return Err("stdin and stdout are not terminals".to_string());
        }
        Tty::open(tty)
            .map(Self::Tty)
            .map_err(|e| format!("stdin or stdout is not a terminal and {e}"))
    }

    /// Asks the terminal what it is, as [`Session::query`] does.
    pub fn query(&mut self, questions: &str, named: bool) -> Replies {
        match self {
            Self::Stdio(s) => s.query(questions, named),
            Self::Tty(t) => t.query(questions, named),
        }
    }

    /// The keys typed while Tiles waited for the terminal's answers: meant
    /// for the shell, which cannot have them back (ADR-109).
    pub fn take_typed(&mut self) -> Vec<u8> {
        match self {
            Self::Stdio(s) => std::mem::take(&mut s.typed),
            Self::Tty(t) => std::mem::take(&mut t.typed),
        }
    }

    /// The terminal's rows and columns, when it reports them.
    #[must_use]
    pub fn rows_cols(&self) -> Option<(u16, u16)> {
        rustix::termios::tcgetwinsize(self.fd())
            .ok()
            .filter(|w| w.ws_row > 0 && w.ws_col > 0)
            .map(|w| (w.ws_row, w.ws_col))
    }

    /// One cell from the terminal's window size, when it reports one.
    #[must_use]
    pub fn cell_px(&self) -> Option<(u16, u16)> {
        cell_px_of(self.fd())
    }

    fn fd(&self) -> BorrowedFd<'_> {
        match self {
            Self::Stdio(_) => rustix::stdio::stdout(),
            Self::Tty(t) => t.fd(),
        }
    }
}

/// What `poll` says of the terminal within the time left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ready {
    /// A byte can be read.
    Byte,
    /// Nothing came in time, or the poll failed.
    Nothing,
    /// The terminal cannot be watched: macOS's `poll` refuses devices, so
    /// `/dev/tty` there is reported invalid (`POLLNVAL`) at once.
    Unwatched,
}

/// Whether `input` has a byte to read within `left`.
fn ready(input: BorrowedFd<'_>, left: &rustix::event::Timespec) -> Ready {
    use rustix::event::{PollFd, PollFlags, poll};
    let mut fds = [PollFd::from_borrowed_fd(input, PollFlags::IN)];
    match poll(&mut fds, Some(left)) {
        Ok(0) | Err(_) => Ready::Nothing,
        Ok(_) if fds[0].revents().contains(PollFlags::NVAL) => Ready::Unwatched,
        Ok(_) => Ready::Byte,
    }
}

/// Reads one byte at a time and stops at the device attributes reply, so
/// keys that arrive in the same write as it are left for the next reader,
/// or with none after [`NAMED_WAIT`] where the terminal is `named` or its
/// XTVERSION names it, else after [`ANSWER_WAIT`]. Returns the answers, and
/// the keys typed among them, in order.
///
/// A device attributes reply that comes before any other answer is held
/// for [`LEADING_GRACE`]: an answer to this round within it shows the
/// reply was an earlier command's, late, and it is dropped and the read
/// goes on; with none, it ends the answers, a terminal's that answers
/// device attributes alone (ADR-149).
///
/// The read starts with `cut`: what an answer cut by the end of what came
/// before the questions had sent ([`typed_ahead`]).
fn collect_replies(input: BorrowedFd<'_>, named: bool, cut: Vec<u8>) -> (Replies, Vec<u8>) {
    collect_replies_by(input, named, cut, ready)
}

/// How long a device attributes reply that comes before any other answer
/// is held for this round's first answer, which shows it was an earlier
/// command's (ADR-149). A terminal answers its questions in order, so its
/// own answers follow a late reply as soon as it reads the questions; a
/// terminal that answers device attributes alone, GNU screen and the Linux
/// console among them, waits this much longer at each start.
pub const LEADING_GRACE: Duration = Duration::from_millis(200);

/// The terminal's line settings while it is read with a timeout, where
/// `poll` cannot watch it: each read returns what came within a tenth of a
/// second, or nothing. The settings it found are put back when it is
/// dropped, however the wait ends.
struct TimedReads<'a> {
    input: BorrowedFd<'a>,
    saved: rustix::termios::Termios,
}

impl<'a> TimedReads<'a> {
    /// Times `input`'s reads, or `None` when it is no terminal in raw mode,
    /// where a read with a timeout cannot be had.
    fn start(input: BorrowedFd<'a>) -> Option<Self> {
        use rustix::termios::{
            LocalModes, OptionalActions, SpecialCodeIndex, tcgetattr, tcsetattr,
        };
        let saved = tcgetattr(input).ok()?;
        if saved.local_modes.contains(LocalModes::ICANON) {
            return None;
        }
        let mut timed = saved.clone();
        timed.special_codes[SpecialCodeIndex::VMIN] = 0;
        timed.special_codes[SpecialCodeIndex::VTIME] = 1;
        tcsetattr(input, OptionalActions::Now, &timed).ok()?;
        Some(Self { input, saved })
    }
}

impl Drop for TimedReads<'_> {
    fn drop(&mut self) {
        let _ = rustix::termios::tcsetattr(
            self.input,
            rustix::termios::OptionalActions::Now,
            &self.saved,
        );
    }
}

/// The most read of what the terminal sent before the questions: an
/// earlier command's late answers are a few hundred bytes, and a paste typed
/// ahead past this is left for the wait, which keeps its keys too (ADR-149).
const AHEAD_MAX: usize = 64 * 1024;

/// What `input` holds already, read before Tiles asks its questions: the
/// keys in it, with the answers among them dropped, and an answer cut by
/// its end, which the read of this round's answers starts with
/// ([`tiles_term::detect::typed_ahead`]). An earlier command that stopped
/// reading before a slow terminal's device attributes reply left that reply
/// on the terminal, and read with the new answers it ended them before the
/// first of them came, which then reached the screen as text or the
/// harness as keys (ADR-149).
///
/// It is read with no wait (`VMIN` 0, `VTIME` 0), which `poll` cannot give
/// on macOS's `/dev/tty` ([`Ready::Unwatched`]). Nothing is read where the
/// terminal is not raw.
fn typed_ahead(input: BorrowedFd<'_>) -> (Vec<u8>, Vec<u8>) {
    use rustix::termios::{LocalModes, OptionalActions, SpecialCodeIndex, tcgetattr, tcsetattr};
    let Ok(saved) = tcgetattr(input) else {
        return (Vec::new(), Vec::new());
    };
    if saved.local_modes.contains(LocalModes::ICANON) {
        return (Vec::new(), Vec::new());
    }
    let mut now = saved.clone();
    now.special_codes[SpecialCodeIndex::VMIN] = 0;
    now.special_codes[SpecialCodeIndex::VTIME] = 0;
    if tcsetattr(input, OptionalActions::Now, &now).is_err() {
        return (Vec::new(), Vec::new());
    }
    let mut ahead = Vec::new();
    let mut buf = [0u8; 1024];
    while ahead.len() < AHEAD_MAX {
        let want = buf.len().min(AHEAD_MAX - ahead.len());
        match rustix::io::read(input, &mut buf[..want]) {
            Ok(n) if n > 0 => ahead.extend_from_slice(&buf[..n]),
            _ => break,
        }
    }
    let _ = tcsetattr(input, OptionalActions::Now, &saved);
    tiles_term::detect::typed_ahead(&ahead)
}

/// [`collect_replies`], asking `ready` whether a byte has come. Where it
/// cannot tell ([`Ready::Unwatched`]), the terminal is read with a timeout
/// instead ([`TimedReads`]), so the wait still ends by its time (ADR-109).
fn collect_replies_by(
    input: BorrowedFd<'_>,
    named: bool,
    mut seen: Vec<u8>,
    ready: impl Fn(BorrowedFd<'_>, &rustix::event::Timespec) -> Ready,
) -> (Replies, Vec<u8>) {
    use rustix::event::Timespec;
    use tiles_term::detect::{answered_from, leading_device_attributes};
    let start = Instant::now();
    let mut byte = [0u8; 1];
    let mut wait = if named { NAMED_WAIT } else { ANSWER_WAIT };
    let mut timed = None;
    // Since when a device attributes reply that came first has been held.
    let mut held: Option<Instant> = None;
    loop {
        let end = held.map_or(start + wait, |at| (start + wait).min(at + LEADING_GRACE));
        let Some(left) = end.checked_duration_since(Instant::now()) else {
            break;
        };
        let Ok(left) = Timespec::try_from(left) else {
            break;
        };
        if timed.is_none() {
            match ready(input, &left) {
                Ready::Byte => {}
                Ready::Nothing => break,
                Ready::Unwatched => match TimedReads::start(input) {
                    Some(t) => timed = Some(t),
                    None => break,
                },
            }
        }
        match rustix::io::read(input, &mut byte) {
            // A tenth of a second with nothing: the time left decides.
            Ok(0) if timed.is_some() => {}
            Ok(0) | Err(_) => break,
            Ok(_) => {
                seen.push(byte[0]);
                if held.is_some()
                    && let Some(late) = leading_device_attributes(&seen)
                    && answered_from(&seen, late.end)
                {
                    // This round's answers came after it: an earlier
                    // command's reply, late.
                    seen.drain(late);
                    held = None;
                }
                if held.is_none() && leading_device_attributes(&seen).is_some() {
                    held = Some(Instant::now());
                    continue;
                }
                let replies = Replies::parse(&seen);
                if replies.complete && held.is_none() {
                    break;
                }
                if wait < NAMED_WAIT && tiles_term::detect::names(&|_| None, Some(&replies)) {
                    wait = NAMED_WAIT;
                }
            }
        }
    }
    drop(timed);
    (
        Replies::parse(&seen),
        tiles_term::detect::typed(&seen, tiles_term::detect::Wait::First),
    )
}

/// The line that starts a session in the `TILES_TRACE` file, which `tiles
/// check` finds the last session and its cards by, ending in what detection
/// `ignored`, if anything.
#[must_use]
pub fn trace_header(
    session: u64,
    route: Route,
    (rows, cols): (u16, u16),
    ignored: Option<&str>,
) -> String {
    let mut line = format!(
        "{TRACE_SESSION}{session:016x} on the {} route, {rows} rows by {cols} columns",
        route.name()
    );
    if let Some(why) = ignored {
        line.push_str("; ");
        line.push_str(why);
    }
    line
}

/// What [`trace_header`] starts with, before the session's token.
pub const TRACE_SESSION: &str = "tiles session ";

/// The `TILES_TRACE` file opened for appending; `None` when unset or it
/// cannot be opened ([`append_private`]).
pub(crate) fn trace_file() -> Option<std::fs::File> {
    append_private(std::path::Path::new(&std::env::var_os("TILES_TRACE")?))
}

/// The file at `path` opened for appending, made when it is not there. The
/// trace holds the session's token ([`trace_header`]), which is what lets a
/// card file be drawn by this session, so a file made here is readable and
/// writable by its owner alone whatever the umask, as the card cache is.
/// One already there keeps the mode its owner gave it. A link at `path` is
/// not followed, and only a regular file is written to: `None` for
/// anything else there, a FIFO nobody reads included, which is not waited
/// for.
fn append_private(path: &std::path::Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt as _;
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(flags.bits().cast_signed())
        .open(path)
        .ok()?;
    file.metadata().ok()?.is_file().then_some(file)
}

/// The `TILES_TRACE` file opened for appending, with this session's
/// [`trace_header`] written; `None` when unset or it cannot be opened.
fn open_trace(motion: &Motion, route: Route, size: (u16, u16)) -> Option<std::fs::File> {
    let mut file = trace_file()?;
    let _ = writeln!(
        file,
        "{}",
        trace_header(motion.session, route, size, motion.ignored)
    );
    Some(file)
}

/// The exit code of a harness that ended with `status`: its own, or for a
/// signal the one a shell gives ([`job::signal_code`]).
#[must_use]
pub fn exit_code(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt as _;
    status
        .code()
        .or_else(|| status.signal().map(job::signal_code))
        .unwrap_or(1)
}

pub mod compose;

#[cfg(test)]
pub(crate) mod entrance_tests;

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::os::fd::AsFd as _;

    use super::collect_replies;

    /// Measured on the branch before this: a new trace file was made with
    /// the umask's mode (0664 here) and through a link at its name, and its
    /// second line is the session's token.
    #[test]
    fn a_new_trace_file_is_its_owners_alone_and_no_link_is_followed() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("tiles-trace-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        // Whatever the umask leaves on: a file made the usual way here.
        let usual = dir.join("usual");
        std::fs::write(&usual, "").unwrap();
        let new = dir.join("trace.txt");
        let mut file = super::append_private(&new).expect("a new file opens");
        writeln!(file, "one").unwrap();
        assert_eq!(
            mode(&new),
            0o600,
            "the usual mode here is {:o}",
            mode(&usual)
        );
        // Opened again, it is added to.
        let mut file = super::append_private(&new).expect("an old file opens");
        writeln!(file, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "one\ntwo\n");
        // One its owner made wider stays as it is.
        std::fs::set_permissions(&usual, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(super::append_private(&usual).is_some());
        assert_eq!(mode(&usual), 0o644);
        // A link is not followed, to a file that is there or to none.
        let target = dir.join("target");
        std::fs::write(&target, "theirs\n").unwrap();
        for (name, to) in [("to-file", &target), ("to-none", &dir.join("none"))] {
            let link = dir.join(name);
            std::os::unix::fs::symlink(to, &link).unwrap();
            assert!(super::append_private(&link).is_none(), "{name}");
        }
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "theirs\n");
        assert!(!dir.join("none").exists());
        // Nor is a folder, or a FIFO nobody reads, which is not waited for.
        assert!(super::append_private(&dir).is_none());
        let fifo = dir.join("fifo");
        let mkfifo = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(mkfifo.is_ok_and(|s| s.success()), "mkfifo");
        assert!(super::append_private(&fifo).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_session_line_says_what_detection_ignored() {
        use tiles_term::detect::{Route, STRAY_HERDR};
        let plain = super::trace_header(0xab, Route::KittyPlaceholders, (40, 120), None);
        assert_eq!(
            plain,
            "tiles session 00000000000000ab on the kitty-placeholders route, 40 rows by 120 columns"
        );
        assert_eq!(
            super::trace_header(0xab, Route::KittyPlaceholders, (40, 120), Some(STRAY_HERDR)),
            format!("{plain}; {STRAY_HERDR}")
        );
    }

    #[test]
    fn keys_sent_with_the_reply_stay_for_the_next_reader() {
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"\x1b_Gi=31;OK\x1b\\").unwrap();
        writer.write_all(b"\x1b[?62;4cls\r").unwrap();
        let replies = collect_replies(reader.as_fd(), false, Vec::new()).0;
        assert!(replies.kitty_graphics && replies.sixel && replies.complete);
        drop(writer);
        let mut later = Vec::new();
        reader.read_to_end(&mut later).unwrap();
        assert_eq!(later, b"ls\r");
    }

    #[test]
    fn a_probe_with_no_terminal_names_dev_tty_and_why() {
        let file = std::env::temp_dir().join(format!("tiles-not-a-tty-{}", std::process::id()));
        std::fs::write(&file, b"").unwrap();
        let err = super::Tty::open(&file).err().unwrap();
        assert!(err.ends_with("is not a terminal"), "{err}");
        let gone = std::path::Path::new("/nonexistent/tiles-tty");
        let err = super::Tty::open(gone).err().unwrap();
        assert!(
            err.starts_with("/nonexistent/tiles-tty cannot be opened: "),
            "{err}"
        );
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn dev_tty_is_asked_only_beside_a_terminal() {
        let gone = std::path::Path::new("/nonexistent/tiles-tty");
        // An agent's run: neither is a terminal, and nothing is opened.
        let err = super::Probe::beside((false, false), gone).err().unwrap();
        assert_eq!(err, "stdin and stdout are not terminals");
        // A report piped from a shell, or read from a file in one.
        for stdio in [(true, false), (false, true)] {
            let err = super::Probe::beside(stdio, gone).err().unwrap();
            assert!(
                err.starts_with(
                    "stdin or stdout is not a terminal and /nonexistent/tiles-tty cannot be opened: "
                ),
                "{stdio:?}: {err}"
            );
        }
    }

    /// A terminal in raw mode, as Tiles holds it while it asks, and the
    /// side that writes to it as the person's terminal does.
    fn raw_terminal() -> (pty_process::blocking::Pty, pty_process::blocking::Pts) {
        let (pty, pts) = pty_process::blocking::open().unwrap();
        let mut raw = rustix::termios::tcgetattr(&pts).unwrap();
        raw.make_raw();
        rustix::termios::tcsetattr(&pts, rustix::termios::OptionalActions::Now, &raw).unwrap();
        (pty, pts)
    }

    /// Writes `bytes` to the terminal `pty` and waits until its other side
    /// `pts` can read them all: a write to a pseudo-terminal reaches the
    /// other side a moment later.
    fn sent(pty: &mut pty_process::blocking::Pty, pts: &pty_process::blocking::Pts, bytes: &[u8]) {
        let before = rustix::io::ioctl_fionread(pts).unwrap();
        pty.write_all(bytes).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while rustix::io::ioctl_fionread(pts).unwrap() < before + bytes.len() as u64 {
            assert!(
                std::time::Instant::now() < end,
                "the terminal never had {bytes:?}"
            );
            std::thread::yield_now();
        }
    }

    #[test]
    fn what_the_terminal_sent_before_the_questions_is_read_first() {
        // An earlier command's late device attributes reply, and keys typed
        // ahead around it: the keys are kept in order, the reply is gone,
        // and the answers asked next are read whole (ADR-149).
        let (mut pty, pts) = raw_terminal();
        let before = rustix::termios::tcgetattr(&pts).unwrap();
        sent(&mut pty, &pts, b"ab\x1b[?64;1;2;4;6;17;18;21;22;52cc");
        assert_eq!(
            super::typed_ahead(pts.as_fd()),
            (b"abc".to_vec(), Vec::new())
        );
        // Nothing is left, and the read returns at once.
        let start = std::time::Instant::now();
        assert_eq!(super::typed_ahead(pts.as_fd()), (Vec::new(), Vec::new()));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
        // A reply cut by the end of what is there is handed on, not kept as
        // keys: the read of this round's answers starts with it.
        sent(&mut pty, &pts, b"z\x1b[?64;1;2;4");
        let (keys, cut) = super::typed_ahead(pts.as_fd());
        assert_eq!(
            (keys.as_slice(), cut.as_slice()),
            (&b"z"[..], &b"\x1b[?64;1;2;4"[..])
        );
        // Its rest comes, then this round's answers: the late reply, made
        // whole, is not this round's end.
        let mut rest = b";6;17;18;21;22;52c".to_vec();
        rest.extend_from_slice(LATE_KITTY);
        sent(&mut pty, &pts, &rest);
        let (replies, typed) = super::collect_replies(pts.as_fd(), true, cut);
        assert!(replies.complete && replies.kitty_graphics && !replies.sixel);
        assert_eq!(typed, b"");
        let after = rustix::termios::tcgetattr(&pts).unwrap();
        for i in [
            rustix::termios::SpecialCodeIndex::VMIN,
            rustix::termios::SpecialCodeIndex::VTIME,
        ] {
            assert_eq!(after.special_codes[i], before.special_codes[i]);
        }
        // A terminal not in raw mode is not read.
        let (mut pty, pts) = pty_process::blocking::open().unwrap();
        pty.write_all(b"ls\n").unwrap();
        assert_eq!(super::typed_ahead(pts.as_fd()), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_late_device_attributes_reply_before_this_rounds_answers_is_passed_over() {
        // The terminal answers in order: an earlier command's late DA1
        // reply (sixel), then this round's answers (no sixel), all there
        // before the read, so no timing decides it (ADR-149).
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"k\x1b[?62;4c").unwrap();
        writer.write_all(LATE_KITTY).unwrap();
        writer.write_all(b"ls").unwrap();
        drop(writer);
        let (replies, typed) = collect_replies(reader.as_fd(), true, Vec::new());
        assert!(replies.complete && replies.kitty_graphics, "{replies:?}");
        assert!(!replies.sixel, "the late reply was taken for this round's");
        assert_eq!(replies.cell_px, Some((18, 36)));
        // The key typed before it is kept; the keys after the answers are
        // left for the next reader.
        assert_eq!(typed, b"k");
        let mut later = Vec::new();
        let mut reader = reader;
        reader.read_to_end(&mut later).unwrap();
        assert_eq!(later, b"ls");
    }

    #[test]
    fn a_terminal_that_answers_device_attributes_alone_ends_its_answers_after_the_grace() {
        for (answers, sixel) in [
            // Its own reply alone.
            (&b"\x1b[?62;4c"[..], true),
            // An earlier command's reply, late, then its own.
            (b"\x1b[?62;4c\x1b[?62;22c", false),
        ] {
            let (reader, mut writer) = std::io::pipe().unwrap();
            writer.write_all(answers).unwrap();
            let start = std::time::Instant::now();
            let (replies, typed) = collect_replies(reader.as_fd(), true, Vec::new());
            let took = start.elapsed();
            assert!(replies.complete, "{answers:?}");
            assert_eq!(replies.sixel, sixel, "{answers:?}");
            assert_eq!(typed, b"");
            assert!(
                took >= super::LEADING_GRACE
                    && took < super::LEADING_GRACE + std::time::Duration::from_millis(500),
                "{answers:?}: {took:?}"
            );
            drop(writer);
        }
        // A reply after another answer ends the answers at once: what comes
        // after it is not read.
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"\x1b[6;18;9t\x1b[?62cZ").unwrap();
        drop(writer);
        assert!(collect_replies(reader.as_fd(), true, Vec::new()).0.complete);
        let mut later = Vec::new();
        reader.read_to_end(&mut later).unwrap();
        assert_eq!(later, b"Z");
    }

    #[test]
    fn a_terminal_poll_cannot_watch_is_waited_for_no_longer_than_one_it_can() {
        // macOS's poll reports `/dev/tty` invalid at once: the wait must
        // still end by its time, and the answers still be read.
        let unwatched =
            |_: std::os::fd::BorrowedFd<'_>, _: &rustix::event::Timespec| super::Ready::Unwatched;
        for (answers, named, most) in [
            (None, false, super::ANSWER_WAIT),
            (None, true, super::NAMED_WAIT),
            (Some(LATE_KITTY), false, super::ANSWER_WAIT),
        ] {
            let (mut pty, pts) = raw_terminal();
            let before = rustix::termios::tcgetattr(&pts).unwrap();
            let (tx, rx) = std::sync::mpsc::channel();
            let reader = std::thread::spawn(move || {
                let start = std::time::Instant::now();
                let got = super::collect_replies_by(pts.as_fd(), named, Vec::new(), unwatched);
                let after = rustix::termios::tcgetattr(&pts).unwrap();
                tx.send((got, start.elapsed(), after)).unwrap();
            });
            if let Some(answers) = answers {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                pty.write_all(b"k").unwrap();
                pty.write_all(answers).unwrap();
            }
            let Ok(((replies, typed), took, after)) =
                rx.recv_timeout(most + std::time::Duration::from_secs(2))
            else {
                panic!("named {named}: the wait on a terminal poll cannot watch never ended");
            };
            reader.join().unwrap();
            assert!(
                took < most + std::time::Duration::from_millis(500),
                "{took:?}"
            );
            assert_eq!(replies.complete, answers.is_some(), "named {named}");
            assert_eq!(typed, if answers.is_some() { &b"k"[..] } else { b"" });
            // The terminal's line settings are as they were.
            for i in [
                rustix::termios::SpecialCodeIndex::VMIN,
                rustix::termios::SpecialCodeIndex::VTIME,
            ] {
                assert_eq!(after.special_codes[i], before.special_codes[i]);
            }
        }
    }

    #[test]
    fn a_silent_terminal_times_out() {
        let (reader, _writer) = std::io::pipe().unwrap();
        let start = std::time::Instant::now();
        assert!(
            !collect_replies(reader.as_fd(), false, Vec::new())
                .0
                .complete
        );
        let took = start.elapsed();
        assert!(
            took >= super::ANSWER_WAIT && took < super::NAMED_WAIT,
            "{took:?}"
        );
    }

    #[test]
    fn a_named_terminal_and_one_its_xtversion_names_are_waited_for_past_3_s() {
        for (named, first) in [
            (true, &b""[..]),
            (false, &b"\x1bP>|kitty(0.32.2)\x1b\\"[..]),
        ] {
            let (reader, mut writer) = std::io::pipe().unwrap();
            writer.write_all(first).unwrap();
            let terminal = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(3700));
                writer.write_all(LATE_KITTY).unwrap();
            });
            let (replies, typed) = collect_replies(reader.as_fd(), named, Vec::new());
            terminal.join().unwrap();
            assert!(
                replies.complete,
                "named {named}: the answers 3.7 s late were not read"
            );
            assert_eq!(typed, b"");
        }
    }

    #[test]
    fn keys_typed_during_the_wait_are_kept_in_order() {
        let (reader, mut writer) = std::io::pipe().unwrap();
        let terminal = std::thread::spawn(move || {
            for (at, bytes) in [(100, &b"a"[..]), (1000, b"\x1b[A"), (1500, LATE_KITTY)] {
                std::thread::sleep(std::time::Duration::from_millis(at));
                writer.write_all(bytes).unwrap();
            }
        });
        let (replies, typed) = collect_replies(reader.as_fd(), true, Vec::new());
        terminal.join().unwrap();
        assert!(replies.complete);
        assert_eq!(typed, b"a\x1b[A");
    }

    /// kitty 0.32.2's answers to the first round, byte for byte, as it sent
    /// them 1172 ms after the questions: its first command in a weston
    /// output at `--scale=2` on a host under load.
    const LATE_KITTY: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\
        \x1b]11;rgb:1010/1414/1818\x1b\\\
        \x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\
        \x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\
        \x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";

    #[test]
    fn answers_later_than_600_ms_are_read_and_used() {
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        let terminal = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1200));
            writer.write_all(LATE_KITTY).unwrap();
            writer.write_all(b"ls\r").unwrap();
        });
        let replies = collect_replies(reader.as_fd(), false, Vec::new()).0;
        terminal.join().unwrap();
        assert!(replies.complete, "the device attributes reply was not read");
        assert!(replies.kitty_graphics);
        assert_eq!(replies.cell_px, Some((18, 36)));
        assert_eq!(replies.font_tenths, Some(110));
        // Nothing of the answers is left for the next reader, or the screen.
        let mut later = Vec::new();
        reader.read_to_end(&mut later).unwrap();
        assert_eq!(String::from_utf8_lossy(&later), "ls\r");
    }

    #[test]
    fn keys_typed_after_the_query_reach_the_next_reader() {
        let (mut reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"\x1b[?62c").unwrap();
        assert!(
            collect_replies(reader.as_fd(), false, Vec::new())
                .0
                .complete
        );
        writer.write_all(b"hello").unwrap();
        drop(writer);
        let mut later = Vec::new();
        reader.read_to_end(&mut later).unwrap();
        assert_eq!(later, b"hello");
    }

    /// One read of a terminal, as it goes.
    enum Step {
        Keys(&'static [u8]),
        Fails(std::io::Error),
    }

    /// The terminal's error when the shell has it: what a read under way
    /// through Ctrl-Z returns on macOS, where the process stops in it.
    fn eio() -> Step {
        Step::Fails(rustix::io::Errno::IO.into())
    }

    /// A terminal read as `steps` say, and then at its end; how many reads.
    struct Script(std::collections::VecDeque<Step>, usize);

    impl std::io::Read for Script {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.1 += 1;
            match self.0.pop_front() {
                Some(Step::Keys(keys)) => {
                    buf[..keys.len()].copy_from_slice(keys);
                    Ok(keys.len())
                }
                Some(Step::Fails(e)) => Err(e),
                None => Ok(0),
            }
        }
    }

    /// The keys `steps` give the agent, with the terminal's group as `ours`
    /// says each time it is asked, and the reads made.
    fn heard(steps: Vec<Step>, ours: impl FnMut() -> Option<bool>) -> (Vec<Vec<u8>>, usize) {
        let mut from = Script(steps.into(), 0);
        let mut got = Vec::new();
        super::keys_from(&mut from, ours, std::time::Duration::ZERO, |keys| {
            got.push(keys);
            true
        });
        (got, from.1)
    }

    #[test]
    fn keys_reach_the_agent_after_a_read_that_ctrl_z_failed() {
        // The Mac (Ghostty, iTerm2 x every agent): Ctrl-Z, the shell, fg;
        // the read the stop went through gives the terminal's error once
        // Tiles runs again, the terminal Tiles' by then. Then a key, Ctrl-C.
        let (got, _) = heard(
            vec![
                Step::Keys(b"a"),
                eio(),
                Step::Keys(b"x"),
                Step::Keys(b"\x03"),
            ],
            || Some(true),
        );
        assert_eq!(got, [&b"a"[..], b"x", b"\x03"]);
    }

    #[test]
    fn keys_reach_the_agent_after_reads_failed_while_the_shell_had_the_terminal() {
        // Ctrl-Z, `bg`: every read fails until `fg`; none of them counts.
        let mut asked = 0;
        let steps = (0..20).map(|_| eio()).chain([Step::Keys(b"x")]).collect();
        let (got, _) = heard(steps, || {
            asked += 1;
            Some(asked > 20)
        });
        assert_eq!(got, [b"x"]);
    }

    #[test]
    fn an_interrupted_read_is_read_again() {
        let interrupted = Step::Fails(std::io::ErrorKind::Interrupted.into());
        let (got, _) = heard(
            vec![Step::Keys(b"a"), interrupted, Step::Keys(b"b")],
            || Some(true),
        );
        assert_eq!(got, [b"a", b"b"]);
    }

    #[test]
    fn a_terminal_that_is_gone_ends_the_keys_after_a_few_reads() {
        // Its reads fail, or end, every time while it is Tiles'.
        for end in [true, false] {
            let steps = if end {
                Vec::new()
            } else {
                (0..100).map(|_| eio()).collect()
            };
            let (got, reads) = heard(steps, || Some(true));
            assert_eq!((got.len(), reads), (0, 5), "end {end}");
        }
        // No terminal to ask: the first failure ends them.
        let (got, reads) = heard(vec![eio(), Step::Keys(b"x")], || None);
        assert_eq!((got.len(), reads), (0, 1));
    }

    #[test]
    fn keys_nobody_takes_end_the_reading() {
        let mut from = Script(vec![Step::Keys(b"a"), Step::Keys(b"b")].into(), 0);
        super::keys_from(
            &mut from,
            || Some(true),
            std::time::Duration::ZERO,
            |_| false,
        );
        assert_eq!(from.1, 1);
    }
}
