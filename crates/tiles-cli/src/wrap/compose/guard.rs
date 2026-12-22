//! Gives the terminal back when `tiles` cannot: `kill -9`, or an abort.
//!
//! A second `tiles` process in a session of its own waits on a pipe. When
//! the pipe closes without the "all undone" byte, it writes one fixed
//! string and puts the saved line settings back. It is started from the
//! same program and not forked: a fork of a process with threads is unsafe
//! code, which this workspace forbids.

use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use rustix::termios::{
    ControlModes, InputModes, LocalModes, OptionalActions, OutputModes, SpecialCodeIndex, Termios,
    tcgetattr, tcgetwinsize, tcsetattr, tcsetwinsize,
};
use tiles_term::compose::mirror::{RESTORE, SCROLL_OFF};

/// The argument of `tiles run` that makes it the guard.
pub const ARG: &str = "__guard";
/// The byte that says the terminal is already as it was.
const CLEAN: u8 = b'Q';
/// The last argument where the terminal had alternate scroll off.
const OFF: &str = "scroll-off";
/// The byte the guard sends once it stands in a session of its own.
const STANDS: u8 = b'S';
/// Longest that byte is waited for. The guard starts in a few milliseconds
/// and beside the agent, so a person waits for neither.
const START: Duration = Duration::from_secs(1);
/// Written before [`RESTORE`]: ends a picture or a title the kill cut in two,
/// which would swallow what follows. Nothing on its own.
const UNCUT: &[u8] = b"\x18\x1b\\";

/// How long the other size stands for the shell to see.
const SEEN: Duration = Duration::from_millis(80);

/// Longest the guard waits for the session's process to be gone before it
/// writes: a terminal that takes no bytes may hold that end for good.
const GONE: Duration = Duration::from_secs(1);

/// How often the guard looks whether the session's process is gone.
const LOOK: Duration = Duration::from_millis(2);

/// The running guard, held by the session.
#[derive(Debug)]
pub struct Guard {
    child: Child,
}

impl Guard {
    /// Starts the guard, which is given the terminal's line settings from
    /// before Tiles changed them. Without one (`None`) the session is as it
    /// would be: nothing else depends on it. `scroll_off` says the terminal
    /// had alternate scroll off.
    #[must_use]
    pub fn start(saved: &Termios, scroll_off: bool) -> Option<Self> {
        let child = Command::new(std::env::current_exe().ok()?)
            .args(["run", ARG])
            .args(words(saved))
            .args(scroll_off.then_some(OFF))
            // It holds no folder, and its error output is the pipe it says
            // it stands on.
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::inherit())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        Some(Self { child })
    }

    /// Waits, not for long, until the guard is out of this session's
    /// process group: a session this process leads ends with a hangup of
    /// that group, the guard with it. Before anything is set on the
    /// terminal.
    pub fn stands(&mut self) -> bool {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let Some(mut said) = self.child.stderr.take() else {
            return false;
        };
        let wait = Timespec::try_from(START).ok();
        let mut fds = [PollFd::new(&said, PollFlags::IN)];
        let mut byte = [0u8; 1];
        matches!(poll(&mut fds, wait.as_ref()), Ok(1))
            && matches!(said.read(&mut byte), Ok(1))
            && byte[0] == STANDS
    }

    /// The terminal is as it was: the guard ends and writes nothing.
    pub fn clean(mut self) {
        if let Some(mut pipe) = self.child.stdin.take() {
            let _ = pipe.write_all(&[CLEAN]);
        }
        // Not waited for: a stopped guard must not keep the session.
    }
}

/// The settings raw mode changes, as arguments.
fn words(t: &Termios) -> [String; 6] {
    [
        t.input_modes.bits().to_string(),
        t.output_modes.bits().to_string(),
        t.control_modes.bits().to_string(),
        t.local_modes.bits().to_string(),
        t.special_codes[SpecialCodeIndex::VMIN].to_string(),
        t.special_codes[SpecialCodeIndex::VTIME].to_string(),
    ]
}

/// `now` with the settings of [`words`]; `None` when they are not that.
fn settings(args: &[String], now: &Termios) -> Option<Termios> {
    let [input, output, control, local, vmin, vtime] = args else {
        return None;
    };
    let mut t = now.clone();
    t.input_modes = InputModes::from_bits_retain(input.parse().ok()?);
    t.output_modes = OutputModes::from_bits_retain(output.parse().ok()?);
    t.control_modes = ControlModes::from_bits_retain(control.parse().ok()?);
    t.local_modes = LocalModes::from_bits_retain(local.parse().ok()?);
    t.special_codes[SpecialCodeIndex::VMIN] = vmin.parse().ok()?;
    t.special_codes[SpecialCodeIndex::VTIME] = vtime.parse().ok()?;
    Some(t)
}

/// Whether the line is still as Tiles set it. A shell that has its prompt
/// back may have set its own by now, and those are not touched.
fn is_raw(t: &Termios) -> bool {
    let mut raw = t.clone();
    raw.make_raw();
    words(&raw) == words(t)
}

/// What the guard does with its arguments after [`ARG`]: waits for the
/// session's end and gives the terminal back if the session did not.
#[must_use]
pub fn main(args: &[String]) -> std::process::ExitCode {
    // A session of its own: the shell's signals, the terminal's hangup and
    // job control are the killed session's, and this outlives it.
    if cfg!(debug_assertions) && std::env::var_os("TILES_GUARD_SLOW").is_some() {
        std::thread::sleep(Duration::from_millis(400));
    }
    let session = rustix::process::getppid();
    let path = rustix::termios::ttyname(rustix::stdio::stdout(), Vec::new()).ok();
    // The terminal is opened when there is something to give back, and held
    // by nobody here meanwhile: a session's leader whose terminal takes no
    // bytes ends only once no other process holds it (macOS).
    if path.is_some()
        && let Ok(nothing) = rustix::fs::open(
            "/dev/null",
            rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        )
    {
        let _ = rustix::stdio::dup2_stdout(&nothing);
    }
    let _ = rustix::process::setsid();
    // The session may have stopped listening, which changes nothing here.
    let _ = io::stderr().write_all(&[STANDS]);
    wait(
        &mut io::stdin(),
        || rustix::process::getppid() != session,
        &mut io::stdout(),
        rustix::stdio::stdout(),
        || again(path.as_deref()),
        args,
    );
    std::process::ExitCode::SUCCESS
}

/// The terminal at `path`, opened again: not as this process's own.
fn again(path: Option<&std::ffi::CStr>) -> io::Result<std::fs::File> {
    use rustix::fs::{Mode, OFlags};
    let path = path.ok_or(io::ErrorKind::NotFound)?;
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
    Ok(rustix::fs::open(path, flags, Mode::empty())?.into())
}

/// Reads `pipe` to its end; then, with no [`CLEAN`] byte, writes the fixed
/// string to `out` and puts the line settings of `terminal` back. `gone`
/// says the session's process has ended; `again` opens the terminal anew.
fn wait<F: Write + AsFd>(
    pipe: &mut impl Read,
    mut gone: impl FnMut() -> bool,
    out: &mut impl Write,
    terminal: impl AsFd,
    again: impl FnOnce() -> io::Result<F>,
    args: &[String],
) {
    let mut byte = [0u8; 1];
    loop {
        match pipe.read(&mut byte) {
            Ok(0) => break,
            Ok(_) if byte[0] == CLEAN => return,
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    if cfg!(debug_assertions) && std::env::var_os("TILES_GUARD_LATE").is_some() {
        std::thread::sleep(Duration::from_millis(400));
    }
    // A session's leader that ends has its terminal drained and then taken
    // from every process that has it open, on macOS as on every BSD: what
    // was written before that may be thrown away. So after the end.
    let at = Instant::now();
    while !gone() && at.elapsed() < GONE {
        std::thread::sleep(LOOK);
    }
    // First of all the screen: the shell is about to write its prompt.
    let (args, off) = match args.split_last() {
        Some((last, rest)) if last == OFF => (rest, SCROLL_OFF),
        _ => (args, &[][..]),
    };
    let bytes = [UNCUT, RESTORE, off].concat();
    output_on(&terminal);
    let wrote = out.write_all(&bytes).and_then(|()| out.flush()).is_ok();
    if wrote && tcgetattr(&terminal).is_ok() {
        give_line(&terminal, args);
        return;
    }
    // Taken: the terminal itself is still there, opened again.
    if let Ok(mut fresh) = again() {
        output_on(&fresh);
        let _ = fresh.write_all(&bytes).and_then(|()| fresh.flush());
        give_line(&fresh, args);
    }
}

/// Turns output on again where a forced end of Tiles turned it off
/// (`FLUSHO`): until then every byte written to the terminal is dropped.
/// A defence: after the end of a session's leader macOS takes the terminal,
/// and the fresh open finds it reset, so only a write before that needs it.
fn output_on(terminal: impl AsFd) {
    if let Ok(mut t) = tcgetattr(&terminal)
        && t.local_modes.contains(LocalModes::FLUSHO)
    {
        t.local_modes.remove(LocalModes::FLUSHO);
        let _ = tcsetattr(&terminal, OptionalActions::Now, &t);
    }
}

/// Puts the line settings of [`words`] in `args` back on a line still as
/// Tiles set it, and has the shell draw its prompt again.
fn give_line(terminal: impl AsFd, args: &[String]) {
    if let Ok(now) = tcgetattr(&terminal)
        && is_raw(&now)
        && let Some(t) = settings(args, &now)
    {
        let _ = tcsetattr(&terminal, OptionalActions::Now, &t);
    }
    redraw(&terminal);
}

/// Has the program in front, the shell, draw its prompt again: one written
/// before the screen was given back went with the other screen. A change of
/// size and back is the signal it redraws on, and the kernel sends it to
/// the group in front, which a process of another session cannot name.
fn redraw(terminal: impl AsFd) {
    let Ok(size) = tcgetwinsize(&terminal) else {
        return;
    };
    let mut other = size;
    other.ws_row = if size.ws_row > 1 { size.ws_row - 1 } else { 2 };
    let _ = tcsetwinsize(&terminal, other);
    // A shell that looks and finds the same size draws nothing.
    std::thread::sleep(SEEN);
    let _ = tcsetwinsize(&terminal, size);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No terminal to open again.
    fn none() -> io::Result<std::fs::File> {
        Err(io::ErrorKind::NotFound.into())
    }

    /// What the terminal behind `pty` was sent, read until it rests.
    fn sent_to(pty: &pty_process::blocking::Pty) -> Vec<u8> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let mut got = Vec::new();
        let rest = Timespec::try_from(Duration::from_millis(300)).ok();
        loop {
            let mut fds = [PollFd::new(pty, PollFlags::IN)];
            if !matches!(poll(&mut fds, rest.as_ref()), Ok(1)) {
                return got;
            }
            let mut buf = [0u8; 4096];
            match rustix::io::read(pty, &mut buf) {
                Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                _ => return got,
            }
        }
    }

    /// A session's leader that ends takes its terminal from every process
    /// that has it open, on macOS as on every BSD (revoke): the guard's own
    /// descriptor then neither writes nor sets the line. The terminal is
    /// still there, opened again by its path.
    #[test]
    fn a_terminal_taken_from_the_guard_is_given_back_through_its_path() {
        // Taken as the bytes went, or after: the line could not be set.
        for wrote in [false, true] {
            let (pty, pts) = pty_process::blocking::open().unwrap();
            let before = tcgetattr(&pty).unwrap();
            let mut raw = before.clone();
            raw.make_raw();
            tcsetattr(&pty, OptionalActions::Now, &raw).unwrap();
            let path = rustix::termios::ttyname(&pts, Vec::new()).unwrap();
            // The descriptor the guard had, taken: no terminal.
            let (taken, other) = std::os::unix::net::UnixStream::pair().unwrap();
            let kept = wrote.then_some(other);
            let mut out = &taken;
            let opened = || again(Some(&path));
            wait(
                &mut &b""[..],
                || true,
                &mut out,
                &taken,
                opened,
                &words(&before),
            );
            assert_eq!(sent_to(&pty), [UNCUT, RESTORE].concat(), "{wrote}");
            assert_eq!(
                chosen(&tcgetattr(&pty).unwrap()),
                chosen(&before),
                "{wrote}"
            );
            drop(kept);
        }
    }

    /// Before the session's process is gone its terminal may still be
    /// taken, and what was written to it lost: the guard waits for that end.
    #[test]
    fn the_guard_writes_once_the_session_is_gone() {
        /// Notes, at each write, how often `gone` was asked.
        struct At<'a>(&'a std::cell::Cell<u32>, Vec<u32>);
        impl Write for At<'_> {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.1.push(self.0.get());
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let looks = std::cell::Cell::new(0);
        let gone = || {
            looks.set(looks.get() + 1);
            looks.get() >= 3
        };
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let mut out = At(&looks, Vec::new());
        wait(&mut &b""[..], gone, &mut out, &pty, none, &[]);
        assert_eq!(out.1, [3]);
    }

    /// A session whose end its terminal holds (one that takes no bytes) is
    /// waited for a moment only.
    #[test]
    fn a_session_that_never_goes_is_waited_for_a_moment() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let at = std::time::Instant::now();
        let mut out = Vec::new();
        wait(&mut &b""[..], || false, &mut out, &pty, none, &[]);
        assert!(at.elapsed() < Duration::from_secs(3), "{:?}", at.elapsed());
        assert_eq!(out, [UNCUT, RESTORE].concat());
    }

    /// A forced end of a session's leader turns the terminal's output off
    /// (`FLUSHO`) so that its end is not held; the guard's bytes would be
    /// dropped then, so output is on again before the first of them.
    #[test]
    fn output_a_forced_end_turned_off_is_on_before_the_guard_writes() {
        /// Notes, at each write, whether the terminal drops output.
        struct Dropping<'a>(&'a pty_process::blocking::Pty, Vec<bool>);
        impl Write for Dropping<'_> {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                let now = tcgetattr(self.0)?;
                self.1.push(now.local_modes.contains(LocalModes::FLUSHO));
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let before = tcgetattr(&pty).unwrap();
        let mut raw = before.clone();
        raw.make_raw();
        raw.local_modes |= LocalModes::FLUSHO;
        tcsetattr(&pty, OptionalActions::Now, &raw).unwrap();
        let mut out = Dropping(&pty, Vec::new());
        wait(
            &mut &b""[..],
            || true,
            &mut out,
            &pty,
            none,
            &words(&before),
        );
        assert_eq!(out.1, [false]);
        let after = tcgetattr(&pty).unwrap();
        assert!(!after.local_modes.contains(LocalModes::FLUSHO));
    }

    /// A pseudo-terminal whose line is raw, its settings from before, and
    /// what the guard wrote.
    fn run(sent: &[u8], change: impl Fn(&mut Termios)) -> (Termios, Termios, Vec<u8>) {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let before = tcgetattr(&pty).unwrap();
        let mut raw = before.clone();
        raw.make_raw();
        change(&mut raw);
        tcsetattr(&pty, OptionalActions::Now, &raw).unwrap();
        let mut out = Vec::new();
        wait(
            &mut &sent[..],
            || true,
            &mut out,
            &pty,
            none,
            &words(&before),
        );
        (before, tcgetattr(&pty).unwrap(), out)
    }

    /// The local flag the kernel sets for itself and reports beside the
    /// settings: macOS sets `PENDIN` on each switch back to canonical input
    /// and keeps it through `tcsetattr`; Linux never sets it (ADR-110).
    const KERNELS: LocalModes = LocalModes::PENDIN;

    /// The line settings a person or a program chose, as [`words`] gives
    /// them: all but the kernel's own [`KERNELS`].
    fn chosen(t: &Termios) -> [String; 6] {
        let mut t = t.clone();
        t.local_modes.remove(KERNELS);
        words(&t)
    }

    #[test]
    fn a_pipe_that_closes_unsaid_gives_the_terminal_back() {
        let (before, after, out) = run(b"", |_| {});
        assert_eq!(out, [UNCUT, RESTORE].concat());
        assert_eq!(chosen(&after), chosen(&before));
    }

    #[test]
    fn alternate_scroll_stays_off_where_it_was() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let before = tcgetattr(&pty).unwrap();
        let mut raw = before.clone();
        raw.make_raw();
        tcsetattr(&pty, OptionalActions::Now, &raw).unwrap();
        let mut args = words(&before).to_vec();
        args.push(OFF.to_string());
        let mut out = Vec::new();
        wait(&mut &b""[..], || true, &mut out, &pty, none, &args);
        assert!(out.ends_with(b"\x1b[?1049l\x1b[?1007l"));
        assert_eq!(chosen(&tcgetattr(&pty).unwrap()), chosen(&before));
    }

    /// macOS answers `tcgetattr` after the guard's `tcsetattr` with the
    /// saved local flags and `PENDIN`, which its kernel sets on the switch
    /// back to canonical input (CI on 2 December: 536872395 for 1483). The
    /// line is given back as it was found.
    #[test]
    fn a_bit_the_kernel_sets_on_the_switch_back_is_not_a_setting() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let before = tcgetattr(&pty).unwrap();
        let mut macos = before.clone();
        macos.local_modes |= LocalModes::PENDIN;
        assert_eq!(chosen(&macos), chosen(&before));
    }

    /// Every other flag of the line, and every other word, still counts.
    #[test]
    fn every_other_flag_still_counts() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let before = tcgetattr(&pty).unwrap();
        let width = 8 * std::mem::size_of_val(&before.local_modes.bits());
        for bit in 0..width {
            let flag = LocalModes::from_bits_retain(1 << bit);
            if flag == LocalModes::PENDIN {
                continue;
            }
            let mut other = before.clone();
            other.local_modes.toggle(flag);
            assert_ne!(chosen(&other), chosen(&before), "local bit {bit}");
        }
        let changes: [fn(&mut Termios); 5] = [
            |t| t.input_modes.toggle(InputModes::ICRNL),
            |t| t.output_modes.toggle(OutputModes::OPOST),
            |t| t.control_modes.toggle(ControlModes::CREAD),
            |t| t.special_codes[SpecialCodeIndex::VMIN] ^= 1,
            |t| t.special_codes[SpecialCodeIndex::VTIME] ^= 1,
        ];
        for (n, change) in changes.iter().enumerate() {
            let mut other = before.clone();
            change(&mut other);
            assert_ne!(chosen(&other), chosen(&before), "word {n}");
        }
    }

    #[test]
    fn a_clean_end_writes_nothing() {
        let (before, after, out) = run(b"Q", |_| {});
        assert_eq!(out, b"");
        assert_ne!(words(&after), words(&before), "the line is the session's");
    }

    #[test]
    fn a_shell_that_set_its_own_line_keeps_it() {
        let (_, after, out) = run(b"", |t| t.local_modes |= LocalModes::ISIG);
        assert_eq!(out, [UNCUT, RESTORE].concat());
        assert!(after.local_modes.contains(LocalModes::ISIG));
        assert!(!after.local_modes.contains(LocalModes::ICANON));
    }

    #[test]
    fn arguments_that_are_not_settings_change_nothing() {
        let (pty, _pts) = pty_process::blocking::open().unwrap();
        let now = tcgetattr(&pty).unwrap();
        for bad in [
            &[][..],
            &["x"; 6],
            &["1"; 5],
            &["1", "1", "1", "1", "999", "1"],
        ] {
            let args: Vec<String> = bad.iter().map(ToString::to_string).collect();
            assert!(settings(&args, &now).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn the_fixed_string_undoes_every_mode_and_ends_on_the_main_screen() {
        let text = std::str::from_utf8(RESTORE).unwrap();
        for n in [1, 9, 1000, 1002, 1003, 1004, 1005, 1006, 1016, 2004, 2026] {
            assert!(text.contains(&format!("\x1b[?{n}l")), "{n}");
        }
        let at = |s: &str| text.find(s).unwrap();
        assert!(at("\x1b[<16u") < at("\x1b[?1049l"), "flags are per screen");
        assert!(text.ends_with("\x1b[?1049l"));
    }
}
