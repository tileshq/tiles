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
use std::time::Duration;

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
    let _ = rustix::process::setsid();
    // The session may have stopped listening, which changes nothing here.
    let _ = io::stderr().write_all(&[STANDS]);
    wait(
        &mut io::stdin(),
        &mut io::stdout(),
        rustix::stdio::stdout(),
        args,
    );
    std::process::ExitCode::SUCCESS
}

/// Reads `pipe` to its end; then, with no [`CLEAN`] byte, writes the fixed
/// string and puts the line settings back.
fn wait(pipe: &mut impl Read, out: &mut impl Write, terminal: impl AsFd, args: &[String]) {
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
    // First of all the screen: the shell is about to write its prompt.
    let (args, off) = match args.split_last() {
        Some((last, rest)) if last == OFF => (rest, SCROLL_OFF),
        _ => (args, &[][..]),
    };
    let _ = out
        .write_all(&[UNCUT, RESTORE, off].concat())
        .and_then(|()| out.flush());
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
        wait(&mut &sent[..], &mut out, &pty, &words(&before));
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
        wait(&mut &b""[..], &mut out, &pty, &args);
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
