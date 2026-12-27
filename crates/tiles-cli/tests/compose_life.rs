//! Input and life of a composed session through a real pseudo-terminal: the
//! wheel, the size, the signals, the exit codes and `kill -9`.
#![cfg(unix)]

use std::collections::BTreeSet;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::process::{Signal, kill_process};
use rustix::termios::{LocalModes, Termios, Winsize, tcgetattr, tcsetwinsize};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");
const WAIT: Duration = Duration::from_secs(20);
/// Longest a session may live. One that outlives it names its test and
/// ends this binary: a hang must not take the CI job's whole time and
/// leave no test's words behind.
const LIMIT: Duration = Duration::from_secs(180);
/// How long the terminal must have had no process on it before its output
/// counts as ended: after a session's end the guard opens it again to give
/// it back, and macOS leaves it with none in between.
const QUIET: Duration = Duration::from_secs(2);
/// How long a read of the terminal waits for bytes before it looks again
/// whether the terminal is paused.
const LOOK: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 10_000_000,
};

/// A folder with a fake `codex` that runs `script`, the folder as `$D`.
fn lab(name: &str, script: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-life-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let fake = dir.join("bin/codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'codex-cli 0.163.0'; exit 0; }}\n\
             D='{}'\n{script}\n",
            dir.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    dir
}

/// A running session and everything it wrote to the terminal.
struct Session {
    dir: PathBuf,
    pty: std::fs::File,
    child: Child,
    out: Arc<Mutex<Vec<u8>>>,
    /// The reader has every byte: no process holds the terminal any more.
    ended: Arc<AtomicBool>,
    /// A reader has been started.
    reading: AtomicBool,
    /// The terminal reads nothing while it is set.
    paused: Arc<AtomicBool>,
    /// Until the session is dropped: its time limit runs.
    alive: Arc<AtomicBool>,
    before: Termios,
}

impl Session {
    fn start(name: &str, script: &str, read: bool) -> Self {
        Self::under(name, script, read, "exec \"$T\" run --terminal kitty codex")
    }

    /// Runs `shell`, a shell's script that starts `$T`.
    fn under(name: &str, script: &str, read: bool, shell: &str) -> Self {
        let answers = b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c";
        Self::answered(name, script, read, shell, answers)
    }

    /// The terminal's `answers`, written once Tiles has asked its first
    /// round (none asked for where there are none).
    fn answered(name: &str, script: &str, read: bool, shell: &str, answers: &[u8]) -> Self {
        let dir = lab(name, script);
        let (pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(pty_process::Size::new(24, 80)).unwrap();
        let before = tcgetattr(&pty).unwrap();
        let path = format!(
            "{}:{}",
            dir.join("bin").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let child = pty_process::blocking::Command::new("/bin/sh")
            .args(["-c", shell])
            .env("T", TILES)
            .env("PATH", path)
            .env("HOME", &dir)
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_CELL_PX", "16x32")
            .env("TILES_UPDATE_CHECK", "off")
            .env("TILES_DISPLAYS", "off")
            .env("TERM", "xterm-256color")
            .env_remove("TERM_PROGRAM")
            .env_remove("TMUX")
            .env_remove("STY")
            .env_remove("HERDR_PANE_ID")
            .env_remove("HERDR_SESSION")
            .spawn(pts)
            .unwrap();
        let mut pty = std::fs::File::from(rustix::io::dup(&pty).unwrap());
        let early = if answers.is_empty() {
            Vec::new()
        } else {
            asked::first_questions(&mut pty)
        };
        pty.write_all(answers).unwrap();
        let s = Self {
            dir,
            pty,
            child,
            out: Arc::new(Mutex::new(early)),
            ended: Arc::default(),
            reading: AtomicBool::new(false),
            paused: Arc::default(),
            alive: Arc::new(AtomicBool::new(true)),
            before,
        };
        let running = std::thread::current().name().unwrap_or("?").to_owned();
        let out = Arc::clone(&s.out);
        let name = name.to_owned();
        time_limit(LIMIT, Arc::clone(&s.alive), move || {
            let text = out
                .try_lock()
                .map(|o| String::from_utf8_lossy(&o).into_owned())
                .unwrap_or_default();
            let skip = text.chars().count().saturating_sub(2000);
            let tail: String = text.chars().skip(skip).collect();
            // Not captured: the binary ends before the test could print it.
            let _ = writeln!(
                std::io::stderr(),
                "{running}: session {name:?} still runs after {LIMIT:?}; the terminal's last \
                 bytes: {tail:?}"
            );
            std::process::exit(101);
        });
        if read {
            s.read();
        }
        s
    }

    fn read(&self) {
        self.reader(None);
    }

    /// Reads as `read` does, but keeps every byte after the first `after`
    /// out of the text until the terminal's output has ended and the
    /// returned flag is set: a reader as far behind as a loaded host's.
    fn read_holding(&self, after: &str) -> Arc<AtomicBool> {
        let release = Arc::new(AtomicBool::new(false));
        self.reader(Some((after.as_bytes().to_vec(), Arc::clone(&release))));
        release
    }

    fn reader(&self, holding: Option<(Vec<u8>, Arc<AtomicBool>)>) {
        self.reading.store(true, Ordering::SeqCst);
        let mut from = self.pty.try_clone().unwrap();
        let out = Arc::clone(&self.out);
        let ended = Arc::clone(&self.ended);
        let paused = Arc::clone(&self.paused);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            // What came after `after`, while it is held.
            let mut kept: Option<Vec<u8>> = None;
            // Since when no process has held the terminal.
            let mut none: Option<Instant> = None;
            loop {
                if paused.load(Ordering::SeqCst) {
                    none = None;
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                // A read waits only while something is there to read: one
                // under way when the terminal is paused would take the next
                // bytes all the same.
                let mut fds = [PollFd::new(&from, PollFlags::IN)];
                if matches!(poll(&mut fds, Some(&LOOK)), Ok(0)) {
                    if none.is_some_and(|at| at.elapsed() >= QUIET) {
                        break;
                    }
                    continue;
                }
                // Paused while it waited: the bytes stay where they are.
                if paused.load(Ordering::SeqCst) {
                    continue;
                }
                // The end: every process that held the terminal is gone, and
                // none has come back for it.
                let n = match from.read(&mut buf) {
                    Ok(n) if n > 0 => n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    _ => {
                        if none.get_or_insert_with(Instant::now).elapsed() >= QUIET {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                };
                none = None;
                let mut text = out.lock().unwrap();
                if let Some(rest) = &mut kept {
                    rest.extend_from_slice(&buf[..n]);
                    continue;
                }
                text.extend_from_slice(&buf[..n]);
                if let Some((after, _)) = &holding
                    && let Some(at) = text.windows(after.len()).position(|w| w == after)
                {
                    kept = Some(text.split_off(at + after.len()));
                }
            }
            if let Some((_, release)) = holding {
                while !release.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(5));
                }
                out.lock().unwrap().extend(kept.unwrap_or_default());
            }
            ended.store(true, Ordering::SeqCst);
        });
    }

    /// The terminal stops reading, as one that hangs does.
    fn pause(&self) {
        self.paused.store(true, Ordering::SeqCst);
    }

    /// The terminal reads again.
    fn resume(&self) {
        self.paused.store(false, Ordering::SeqCst);
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }

    /// Every byte the session wrote: what the reader has once no process
    /// holds the terminal any more, so no later byte can change a verdict.
    fn all(&self) -> String {
        self.wait("the end of the terminal's output", || {
            self.ended.load(Ordering::SeqCst)
        });
        self.text()
    }

    /// Waits until `what` is in what was written after `from` bytes.
    fn until(&self, from: usize, what: &str) {
        self.wait(what, || {
            self.text().get(from..).is_some_and(|t| t.contains(what))
        });
    }

    /// Waits until the screen a terminal would show has `what`.
    fn shows(&self, what: &str) {
        self.wait(what, || {
            let mut terminal = vt100::Parser::new(24, 80, 0);
            terminal.process(&self.out.lock().unwrap());
            terminal.screen().contents().contains(what)
        });
    }

    /// Waits until a terminal of `rows` and `cols` shows `what`, read from
    /// the last whole repaint after `from` bytes: a repaint of the screen
    /// before, at the new size, is not the next frame.
    fn shows_at(&self, from: usize, rows: u16, cols: u16, what: &str) {
        self.wait(what, || {
            let out = self.out.lock().unwrap();
            let tail = out.get(from..).unwrap_or_default();
            let Some(at) = tail.windows(4).rposition(|w| w == b"\x1b[2J") else {
                return false;
            };
            let mut terminal = vt100::Parser::new(rows, cols, 0);
            terminal.process(&tail[at..]);
            terminal.screen().contents().contains(what)
        });
    }

    fn wait(&self, what: &str, mut done: impl FnMut() -> bool) {
        let at = Instant::now();
        while !done() {
            assert!(
                at.elapsed() < WAIT,
                "no {what:?} in {:?}\nthe terminal's output {}; the session's processes:\n{}",
                self.text(),
                if self.ended.load(Ordering::SeqCst) {
                    "had ended"
                } else {
                    "had not ended"
                },
                processes(self.child.id())
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn file(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }

    fn signal(&self, signal: Signal) {
        kill_process(rustix::process::Pid::from_child(&self.child), signal).unwrap();
    }

    fn exit(&mut self) -> ExitStatus {
        let at = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            assert!(
                at.elapsed() < WAIT,
                "still running: {:?}\nthe session's processes:\n{}",
                self.text(),
                processes(self.child.id())
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The terminal has its own screen, modes and line settings again,
    /// judged on every byte the session wrote: an earlier `1049l`, such as
    /// the one written at the agent's stop, is no restore.
    fn is_restored(&self, name: &str) {
        self.restored(name, true);
    }

    /// [`Self::is_restored`] for a terminal that took no bytes: a forced end
    /// threw away what it had not taken, the keyboard flags' push among it,
    /// so the pop is judged after the push only where the push reached it.
    fn is_restored_taking_nothing(&self, name: &str) {
        self.restored(name, false);
    }

    fn restored(&self, name: &str, whole: bool) {
        let text = self.all();
        self.wait("the line settings", || {
            given_back(&self.before, &tcgetattr(&self.pty).unwrap())
        });
        assert_eq!(left_on(&text), BTreeSet::new(), "{name}: {text:?}");
        let keys = |s: &str| text.rfind(s).unwrap_or_else(|| panic!("{name}: no {s:?}"));
        let popped = keys("\x1b[<");
        let pushed = if whole {
            Some(keys("\x1b[>1u"))
        } else {
            text.rfind("\x1b[>1u")
        };
        assert!(pushed.is_none_or(|p| popped > p), "{name}: keyboard flags");
        assert!(
            keys("\x1b[?25h") > text.rfind("\x1b[?25l").unwrap_or(0),
            "{name}"
        );
        assert!(
            keys("\x1b[?7h") > text.rfind("\x1b[?7l").unwrap_or(0),
            "{name}"
        );
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        self.resume();
        // macOS holds the exit of a session's leader until its terminal has
        // taken every byte, and a kill does not end that wait: the terminal
        // is read before the leader is waited for.
        if !self.reading.load(Ordering::SeqCst) {
            self.read();
        }
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
        self.alive.store(false, Ordering::SeqCst);
    }
}

/// Calls `hung` if `alive` is still set `after` from now.
fn time_limit(after: Duration, alive: Arc<AtomicBool>, hung: impl FnOnce() + Send + 'static) {
    std::thread::spawn(move || {
        let at = Instant::now();
        while alive.load(Ordering::SeqCst) {
            if at.elapsed() >= after {
                hung();
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
}

#[test]
fn a_session_past_its_time_limit_is_named_and_one_dropped_in_time_is_not() {
    let (tx, rx) = std::sync::mpsc::channel();
    let hung = |n| {
        let tx = tx.clone();
        move || tx.send(n).unwrap()
    };
    let alive = Arc::new(AtomicBool::new(true));
    time_limit(Duration::from_millis(50), Arc::clone(&alive), hung(1));
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(1));
    let dropped = Arc::new(AtomicBool::new(true));
    time_limit(Duration::from_millis(300), Arc::clone(&dropped), hung(2));
    dropped.store(false, Ordering::SeqCst);
    assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
}

/// Whether the line settings `now` are those of `before`, all but the
/// `PENDIN` macOS's kernel sets on the switch back to canonical input and
/// keeps through `tcsetattr`: no setting of anyone's (ADR-110).
fn given_back(before: &Termios, now: &Termios) -> bool {
    let chosen = |t: &Termios| t.local_modes - LocalModes::PENDIN;
    chosen(now) == chosen(before)
        && now.input_modes == before.input_modes
        && now.output_modes == before.output_modes
}

/// macOS reports `PENDIN` beside the local flags once the line is back in
/// canonical input (CI on 2 December: 536872395 for 1483): the line is
/// given back as it was found. Every other flag still counts.
#[test]
fn the_kernels_pendin_is_not_a_setting_the_session_left() {
    let (pty, _pts) = pty_process::blocking::open().unwrap();
    let before = tcgetattr(&pty).unwrap();
    let mut macos = before.clone();
    macos.local_modes |= LocalModes::PENDIN;
    assert!(given_back(&before, &macos));
    for flag in [LocalModes::ECHO, LocalModes::ICANON, LocalModes::ISIG] {
        let mut other = macos.clone();
        other.local_modes.toggle(flag);
        assert!(!given_back(&before, &other), "{flag:?}");
    }
}

/// Private modes `text` turns on and never off again, but the two the
/// terminal has on by itself.
fn left_on(text: &str) -> BTreeSet<u16> {
    let mut on = BTreeSet::new();
    for part in text.split("\x1b[?").skip(1) {
        let Some(end) = part.find(|c: char| !(c.is_ascii_digit() || c == ';')) else {
            continue;
        };
        for n in part[..end].split(';').filter_map(|n| n.parse().ok()) {
            match part.as_bytes()[end] {
                b'h' if ![7, 25, 1007].contains(&n) => drop(on.insert(n)),
                b'l' => drop(on.remove(&n)),
                _ => {}
            }
        }
    }
    on
}

/// An agent on its alternate screen with every mode it can set.
const FULL: &str = "printf '\\033[?1049h\\033[?1003h\\033[?1006h\\033[?1004h\\033[?2004h\\033[?1h\\033[>1u\\033[5 qhello'\n";

#[test]
fn the_wheel_scrolls_tiles_view_and_the_agent_sees_no_byte_of_it() {
    // It resets the mouse as it starts, as harnesses do.
    let mut s = Session::start(
        "wheel",
        "stty raw -echo\nprintf '\\033[?1000l\\033[?1006l'\n\
         i=100; while [ $i -lt 200 ]; do printf 'line %d\\r\\n' $i; i=$((i+1)); done\n\
         printf 'ready'; head -c 4 >\"$D/seen\"; printf 'got it'; sleep 0.3; exit 7",
        true,
    );
    s.until(0, "ready");
    // Tiles' own reports are on, after the agent's reset of them.
    s.wait("own mouse", || left_on(&s.text()).contains(&1000));
    s.wait("own encoding", || left_on(&s.text()).contains(&1006));
    s.shows("line 177\n");
    s.pty.write_all(b"\x1b[<64;5;5M\x1b[<64;5;5M").unwrap();
    s.shows("6 lines up");
    s.shows("line 171\n");
    // A click and a drag are Tiles' too.
    s.pty
        .write_all(b"\x1b[<0;5;5M\x1b[<32;6;5M\x1b[<0;6;5m")
        .unwrap();
    s.pty.write_all(b"\x1b[<65;5;5M").unwrap();
    s.shows("3 lines up");
    // A key goes back to the end and on to the agent, alone.
    s.pty.write_all(b"wxyz").unwrap();
    s.shows("readygot it");
    assert_eq!(s.file("seen"), "wxyz");
    assert_eq!(s.exit().code(), Some(7), "the agent's own code");
}

#[test]
fn an_agent_that_asked_for_the_mouse_gets_it_untouched() {
    let mut s = Session::start(
        "mouse",
        "stty raw -echo\nprintf '\\033[?1000h\\033[?1006hready'\nhead -c 12 >\"$D/seen\"; exit 0",
        true,
    );
    // Its modes are the terminal's as they are read, before the frame that
    // draws what came after them: Tiles' own reports, on from the start,
    // say nothing of the agent's.
    s.until(0, "ready");
    s.pty.write_all(b"\x1b[<64;15;5Mq").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), "\x1b[<64;15;5Mq");
}

#[test]
fn a_resize_reaches_the_agent_and_the_next_frame() {
    let s = Session::start(
        "resize",
        "trap 'stty size >\"$D/size\"; printf \"\\033[2J\\033[Hnow %s\" \"$(stty size)\"' WINCH\n\
         printf ready; while :; do sleep 0.05; done",
        true,
    );
    s.until(0, "ready");
    for (rows, cols) in [(30, 100), (10, 40), (1, 20), (40, 120)] {
        let from = s.text().len();
        let size = Winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&s.pty, size).unwrap();
        let told = format!("{rows} {cols}");
        s.wait(&told, || s.file("size").trim() == told);
        // Tiles repaints the screen it has at the new size first: the next
        // frame is the agent's, of the new size.
        s.shows_at(from, rows, cols, &format!("now {told}"));
    }
}

#[test]
fn every_signal_leaves_every_mode_off() {
    for (signal, code) in [
        (Signal::TERM, 143),
        (Signal::HUP, 129),
        (Signal::INT, 130),
        (Signal::QUIT, 131),
    ] {
        let name = format!("{signal:?}");
        let mut s = Session::start("signal", &format!("{FULL}sleep 30"), true);
        s.until(0, "hello");
        let at = Instant::now();
        s.signal(signal);
        assert_eq!(s.exit().code(), Some(code), "{name}");
        assert!(
            at.elapsed() < Duration::from_secs(2),
            "{name}: {:?}",
            at.elapsed()
        );
        s.is_restored(&name);
        // Once: the guard had nothing left to do.
        assert_eq!(s.all().matches("\x1b[?1049l").count(), 1, "{name}");
    }
}

#[test]
fn kill_9_leaves_the_terminal_restored_by_the_guard() {
    let mut s = Session::start("kill", &format!("{FULL}sleep 30"), true);
    s.until(0, "hello");
    assert!(left_on(&s.text()).contains(&1003), "the modes are on");
    s.signal(Signal::KILL);
    assert_eq!(s.exit().code(), None);
    s.is_restored("kill -9");
}

#[test]
fn kill_9_is_undone_though_the_guard_was_slow_to_start() {
    // Tiles leads this session, so its death hangs up the foreground group,
    // which the guard was started in.
    let mut s = Session::under(
        "slow",
        &format!("{FULL}sleep 30"),
        true,
        "TILES_GUARD_SLOW=1 exec \"$T\" run --terminal kitty codex",
    );
    s.until(0, "hello");
    s.signal(Signal::KILL);
    s.exit();
    s.is_restored("slow guard");
}

// The agent's job leader and the agent on its way are two starts of Tiles
// itself, one after the other, and came only after the terminal's answers:
// a start waited for both with nothing else left to do. They start while
// the terminal is asked, and the agent runs once Tiles knows what to run.
// The first round is left unanswered here, which Tiles waits seconds for:
// the agent is on its way before Tiles has written anything more.
#[test]
fn the_agent_is_on_its_way_while_the_terminal_is_asked_and_runs_once_it_has_answered() {
    let mut s = Session::answered(
        "standby",
        "echo $$ >\"$D/started\"\nprintf ' ready'\nexit 0",
        false,
        "exec \"$T\" run --terminal kitty codex",
        &[],
    );
    let first = s.child.id();
    let mut pty = s.pty.try_clone().unwrap();
    let mut seen = asked::first_questions(&mut pty);
    s.wait("the agent on its way", || below(first, "__agent").is_some());
    // What Tiles wrote meanwhile, a moment given for it.
    let mut buf = [0u8; 4096];
    let moment = Timespec {
        tv_sec: 0,
        tv_nsec: 100_000_000,
    };
    while matches!(
        poll(&mut [PollFd::new(&pty, PollFlags::IN)], Some(&moment)),
        Ok(1)
    ) {
        match pty.read(&mut buf) {
            Ok(n) if n > 0 => seen.extend_from_slice(&buf[..n]),
            // The session is over already.
            _ => break,
        }
    }
    let text = String::from_utf8_lossy(&seen).into_owned();
    assert!(
        !text.contains("\x1b[?1049h") && !text.contains("\x1b[?u"),
        "the agent was on its way only once the terminal's answers were waited out: {text:?}"
    );
    assert_eq!(s.file("started"), "", "the agent ran before it was told to");
    s.out.lock().unwrap().extend_from_slice(&seen);
    pty.write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
        .unwrap();
    s.read();
    s.wait("the agent", || !s.file("started").is_empty());
    assert_eq!(s.exit().code(), Some(0), "{:?}", s.text());
}

// The job leader gives the terminal to the agent's group, and a session
// that ends before then hangs up the leader's own group: the agent heard
// nothing, ran on with no terminal, and kept its MCP server.
#[test]
fn an_agent_the_session_ended_before_it_had_the_terminal_is_told() {
    for (name, signal) in [("TERM", Signal::TERM), ("kill -9", Signal::KILL)] {
        let mut s = Session::under(
            "early",
            "trap 'echo $$ >\"$D/told\"; exit 0' HUP TERM\necho $$ >\"$D/started\"\n\
             while :; do sleep 0.05; done",
            true,
            "TILES_JOB_SLOW=1 exec \"$T\" run --terminal kitty codex",
        );
        s.wait("the agent", || !s.file("started").is_empty());
        s.signal(signal);
        s.exit();
        let agent =
            rustix::process::Pid::from_raw(s.file("started").trim().parse().unwrap()).unwrap();
        let at = Instant::now();
        while s.file("told").is_empty() && rustix::process::test_kill_process(agent).is_ok() {
            if at.elapsed() > Duration::from_secs(2) {
                let _ = kill_process(agent, Signal::KILL);
                panic!("{name}: the agent runs on, untold, after the session ended");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// A shell a person's `tiles run` is a job of.
struct JobShell {
    path: &'static str,
    /// Interactive, as a person's is, and with no startup file.
    flags: &'static str,
}

impl JobShell {
    fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }

    /// `script` run by this shell, as a person's shell runs `tiles run`.
    fn runs(&self, script: &str) -> String {
        format!("exec {} {} -c 'set -m\n{script}'", self.path, self.flags)
    }
}

/// The shells a person's `tiles run` is a job of, where they are: dash as
/// `/bin/sh` on Debian and Ubuntu, bash, and zsh, macOS's own. Each is
/// interactive, as a person's is: on GitHub's macOS runners a shell that is
/// not, its job control set on with `set -m`, never sees a job stop, whatever
/// the job (bash 3.2), or never runs one as a job of its own (zsh).
/// An interactive bash or zsh puts back its own saved line settings when a
/// job stops, so under them a test cannot see raw mode left on at the stop:
/// only dash, `/bin/sh` on Debian and Ubuntu, checks the stop's line
/// settings, and no macOS run does, its `/bin/sh` being bash.
fn job_shells() -> Vec<JobShell> {
    [
        JobShell {
            path: "/bin/sh",
            flags: "-i",
        },
        JobShell {
            path: "/bin/bash",
            flags: "--norc --noprofile -i",
        },
        JobShell {
            path: "/bin/zsh",
            flags: "-f -i",
        },
    ]
    .into_iter()
    .filter(|sh| Path::new(sh.path).exists())
    .collect()
}

/// `script` run as a job of `shell`, the agent's job leader `slow` ms to
/// give it the terminal.
fn as_job(shell: &JobShell, slow: u32, script: &str) -> String {
    shell.runs(&format!("TILES_JOB_SLOW={slow} {script}"))
}

/// What `echo "stopped $?"` prints for a job a stop signal stopped: 128 and
/// the number of SIGTSTP, which is 20 on Linux and 18 on macOS.
fn stopped() -> String {
    format!("stopped {}", 128 + Signal::TSTP.as_raw())
}

/// Whether `jobs` in `text` says a job ended with `code`: dash's
/// `Done(129)`, bash's `Exit 129` (macOS's `/bin/sh` is bash), zsh's
/// `exit 129`.
fn ended(text: &str, code: i32) -> bool {
    text.contains(&format!("Done({code})"))
        || text.contains(&format!("Exit {code}"))
        || text.contains(&format!("exit {code}"))
}

// The agent's group is given the terminal by its job leader. While the
// leader's own group had it, a resize and a typed Ctrl-Z went to the
// leader's group: the agent ran on at the old size, and the stop was lost.
// Agents that wait for a Ctrl-C wait in short sleeps: dash acts on a SIGINT
// it caught only once the child it waits for has ended. An agent a Ctrl-C
// ends waits in one `sleep 30`, which the SIGINT always finds running: bash,
// macOS's `/bin/sh`, lets a loop of short sleeps live on when the SIGINT
// comes as a sleep ends by itself, an INT trap or not.
#[test]
fn a_resize_typed_as_the_agent_starts_reaches_it() {
    let s = Session::under(
        "early-size",
        "trap 'stty size >\"$D/size\"' WINCH\necho $$ >\"$D/started\"\n\
         while :; do sleep 0.05; done",
        true,
        "TILES_JOB_SLOW=1 exec \"$T\" run --terminal kitty codex",
    );
    s.wait("the agent", || !s.file("started").is_empty());
    let size = Winsize {
        ws_row: 30,
        ws_col: 100,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    tcsetwinsize(&s.pty, size).unwrap();
    s.wait("30 100", || s.file("size").trim() == "30 100");
}

#[test]
fn a_ctrl_z_typed_as_the_agent_starts_stops_it_and_fg_brings_it_back() {
    for shell in job_shells() {
        let name = format!("early-stop-{}", shell.name());
        let mut s = Session::under(
            &name,
            &format!(
                "echo $$ >\"$D/started\"\n{FULL}printf \" ready\"\nread -r line\n\
                 printf \" heard %s.\" \"$line\"\nsleep 30"
            ),
            true,
            &as_job(
                &shell,
                400,
                "\"$T\" run --terminal kitty codex\necho \"stopped $?\"; read -r x\nfg\necho \"done $?\"",
            ),
        );
        s.wait("the agent", || !s.file("started").is_empty());
        s.pty.write_all(b"\x1a").unwrap();
        s.until(0, &stopped());
        let at = s.text().find(&stopped()).unwrap();
        // The shell's line, then fg: the agent goes on where it stopped.
        // A raw line left on would hold `read -r x` under dash only, as
        // bash and zsh put back their own line settings (`job_shells`).
        s.pty.write_all(b"\r").unwrap();
        s.until(at, "ready");
        s.pty.write_all(b"x\r").unwrap();
        s.until(at, "heard x.");
        s.pty.write_all(b"\x03").unwrap();
        s.until(at, "done 1");
        assert_eq!(s.exit().code(), Some(0), "{}", shell.name());
        s.is_restored(&name);
    }
}

#[test]
fn a_ctrl_c_typed_as_the_agent_starts_reaches_it_once() {
    let mut s = Session::under(
        "early-int",
        "trap 'echo int >>\"$D/int\"' INT\necho $$ >\"$D/started\"\n\
         while :; do sleep 0.05; done",
        true,
        "TILES_JOB_SLOW=1 exec \"$T\" run --terminal kitty codex",
    );
    s.wait("the agent", || !s.file("started").is_empty());
    s.pty.write_all(b"\x03").unwrap();
    s.wait("the agent's trap", || !s.file("int").is_empty());
    std::thread::sleep(Duration::from_millis(600));
    assert_eq!(s.file("int"), "int\n");
}

/// The process below `ancestor`, by at most four parents, with `arg` among
/// its arguments; `None` also where processes cannot be listed.
fn below(ancestor: u32, arg: &str) -> Option<u32> {
    if Path::new("/proc/self/task").exists() {
        below_in_proc(ancestor, arg)
    } else {
        below_listed(ancestor, arg)
    }
}

/// [`below`] from `ps`, where there is no `/proc` (macOS).
fn below_listed(ancestor: u32, arg: &str) -> Option<u32> {
    let out = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=", "-o", "ppid=", "-o", "args="])
        .output()
        .ok()?;
    let listed = String::from_utf8_lossy(&out.stdout).into_owned();
    let rows: Vec<(u32, u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse().ok()?;
            let parent = words.next()?.parse().ok()?;
            let at = line.find(words.next()?)?;
            Some((pid, parent, &line[at..]))
        })
        .collect();
    let mut now = vec![ancestor];
    for _ in 0..4 {
        let next: Vec<u32> = rows
            .iter()
            .filter(|row| now.contains(&row.1))
            .map(|row| row.0)
            .collect();
        let named = rows
            .iter()
            .find(|row| next.contains(&row.0) && row.2.split_whitespace().any(|w| w == arg));
        if let Some(row) = named {
            return Some(row.0);
        }
        now = next;
    }
    None
}

/// The processes below `top`, and `top`, as `ps` lists them, with their
/// state and where each waits: what a test that waited in vain shows.
fn processes(top: u32) -> String {
    let Ok(out) = std::process::Command::new("ps")
        .args([
            "-A", "-o", "pid=", "-o", "ppid=", "-o", "pgid=", "-o", "tpgid=",
        ])
        .args(["-o", "stat=", "-o", "wchan=", "-o", "args="])
        .output()
    else {
        return "(no ps)".to_owned();
    };
    let listed = String::from_utf8_lossy(&out.stdout).into_owned();
    let rows: Vec<(u32, u32, &str)> = listed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((
                words.next()?.parse().ok()?,
                words.next()?.parse().ok()?,
                line,
            ))
        })
        .collect();
    let mut kept = vec![top];
    let mut i = 0;
    while i < kept.len() {
        let parent = kept[i];
        kept.extend(rows.iter().filter(|r| r.1 == parent).map(|r| r.0));
        i += 1;
    }
    let shown: Vec<&str> = rows
        .iter()
        .filter(|r| kept.contains(&r.0))
        .map(|r| r.2)
        .collect();
    format!(
        "  pid ppid pgid tpgid stat wchan args\n{}",
        shown.join("\n")
    )
}

/// [`below`] from `/proc`.
fn below_in_proc(ancestor: u32, arg: &str) -> Option<u32> {
    let named = format!("{arg}\0");
    let mut now = vec![ancestor];
    for _ in 0..4 {
        let mut next = Vec::new();
        for pid in now {
            // Each thread's children: Tiles starts its own from several.
            let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
                continue;
            };
            for task in tasks.filter_map(Result::ok) {
                let list =
                    std::fs::read_to_string(task.path().join("children")).unwrap_or_default();
                next.extend(
                    list.split_whitespace()
                        .filter_map(|c| c.parse::<u32>().ok()),
                );
            }
        }
        for &pid in &next {
            let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
            if cmdline.windows(named.len()).any(|w| w == named.as_bytes()) {
                return Some(pid);
            }
        }
        now = next;
    }
    None
}

#[test]
fn a_process_below_is_found_with_and_without_proc() {
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "sleep 5; :", "__below"])
        .spawn()
        .unwrap();
    let pid = Some(child.id());
    let at = Instant::now();
    while below_listed(std::process::id(), "__below") != pid && at.elapsed() < WAIT {
        std::thread::sleep(Duration::from_millis(20));
    }
    let listed = below_listed(std::process::id(), "__below");
    let in_proc = Path::new("/proc/self/task")
        .exists()
        .then(|| below_in_proc(std::process::id(), "__below"));
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(listed, pid);
    assert!(in_proc.is_none_or(|p| p == pid), "{in_proc:?}");
}

// Before its group has the terminal the agent does not run yet; a Ctrl-Z
// typed then went to the job leader's own group, which the kernel does not
// stop, and was lost. The size it starts at is the window's last. The
// hand-over is held 2 s, so that the keys come before it on a loaded host.
#[test]
fn a_resize_and_a_ctrl_z_typed_before_the_agent_runs_reach_it() {
    for shell in job_shells() {
        let name = format!("before-stop-{}", shell.name());
        let mut s = Session::under(
            &name,
            &format!(
                "stty size >\"$D/size\"\n{FULL}printf \" ready\"\nread -r line\n\
                 printf \" heard %s.\" \"$line\"\nsleep 30"
            ),
            true,
            &as_job(
                &shell,
                2000,
                "\"$T\" run --terminal kitty codex\necho \"stopped $?\"; read -r x\nfg\necho \"done $?\"",
            ),
        );
        let first = s.child.id();
        s.wait("the agent on its way", || below(first, "__agent").is_some());
        let size = Winsize {
            ws_row: 30,
            ws_col: 100,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&s.pty, size).unwrap();
        s.pty.write_all(b"\x1a").unwrap();
        s.until(0, &stopped());
        assert_eq!(
            s.file("size"),
            "",
            "{}: the agent ran before fg",
            shell.name()
        );
        let at = s.text().find(&stopped()).unwrap();
        // A raw line left on would hold `read -r x` under dash only, as
        // bash and zsh put back their own line settings (`job_shells`).
        s.pty.write_all(b"\r").unwrap();
        s.until(at, "ready");
        assert_eq!(s.file("size").trim(), "30 100", "{}", shell.name());
        s.pty.write_all(b"x\r").unwrap();
        s.until(at, "heard x.");
        s.pty.write_all(b"\x03").unwrap();
        s.until(at, "done 1");
        assert_eq!(s.exit().code(), Some(0), "{}", shell.name());
        s.is_restored(&name);
    }
}

/// Whether process `pid` has ended: gone, or dead and not yet waited for.
fn has_ended(pid: u32) -> bool {
    let state = if Path::new("/proc/self/stat").exists() {
        std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .unwrap_or_default()
            .rsplit(") ")
            .next()
            .and_then(|s| s.chars().next())
    } else {
        std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .ok()
            .and_then(|out| String::from_utf8_lossy(&out.stdout).trim().chars().next())
    };
    state.is_none_or(|state| state == 'Z')
}

// The job leader passes every end it is sent on to the agent's group, but
// the sessions above send it only the hangup: an INT, a QUIT or a TERM sent
// to its pid alone, as `kill` sends one, must end the agent too. Each is
// sent before the agent's group has the terminal, while the agent is still
// Tiles waiting for it: nothing else tells the agent then. The hand-over is
// held 2 s, so that the end comes before it on a loaded host.
#[test]
fn an_end_sent_to_the_job_leader_before_the_agent_runs_ends_the_agent() {
    for (name, signal) in [
        ("INT", Signal::INT),
        ("QUIT", Signal::QUIT),
        ("TERM", Signal::TERM),
    ] {
        let mut s = Session::under(
            &format!("job-{name}"),
            "echo $$ >\"$D/started\"\nwhile :; do sleep 0.05; done",
            true,
            // No core file for the QUIT.
            "ulimit -c 0\nTILES_JOB_SLOW=2000 exec \"$T\" run --terminal kitty codex",
        );
        let first = s.child.id();
        let mut found = None;
        s.wait("the job leader and the agent on its way", || {
            found = below(first, "__job").zip(below(first, "__agent"));
            found.is_some()
        });
        let (job, agent) = found.unwrap();
        assert!(
            below(first, "__agent") == Some(agent) && s.file("started").is_empty(),
            "{name}: the agent ran before its end was sent"
        );
        let pid = |n: u32| rustix::process::Pid::from_raw(i32::try_from(n).unwrap()).unwrap();
        kill_process(pid(job), signal).unwrap();
        let at = Instant::now();
        while !has_ended(agent) {
            if at.elapsed() > Duration::from_secs(2) {
                let _ = kill_process(pid(agent), Signal::KILL);
                panic!("{name}: the agent runs on, untold, after its job leader was sent {name}");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        s.exit();
        assert_eq!(s.file("started"), "", "{name}: the agent ran after its end");
    }
}

#[test]
fn a_prompt_the_guard_came_too_late_for_is_drawn_again() {
    if !Path::new("/bin/bash").exists() {
        return;
    }
    // The shell's prompt comes first, onto the screen the guard leaves.
    let mut s = Session::answered(
        "prompt",
        &format!("{FULL}sleep 30"),
        true,
        "TILES_GUARD_LATE=1 PS1='prompt> ' exec /bin/bash --norc --noprofile -i",
        b"",
    );
    s.until(0, "prompt> ");
    s.pty
        .write_all(b"sh -c 'echo $$ >\"$HOME/pid\"; exec \"$T\" run --terminal kitty codex'\r")
        .unwrap();
    s.until(0, "\x1b[16t");
    s.pty
        .write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
        .unwrap();
    s.until(0, "hello");
    let pid: i32 = s.file("pid").trim().parse().unwrap();
    kill_process(rustix::process::Pid::from_raw(pid).unwrap(), Signal::KILL).unwrap();
    s.until(0, "\x1b[?1049l");
    s.wait("the prompt", || {
        let mut terminal = vt100::Parser::new(24, 80, 0);
        terminal.process(&s.out.lock().unwrap());
        let shown = terminal.screen().contents();
        shown
            .lines()
            .rfind(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_end() == "prompt>")
    });
    s.wait("the size it had", || {
        let size = rustix::termios::tcgetwinsize(&s.pty).unwrap();
        (size.ws_row, size.ws_col) == (24, 80)
    });
}

#[test]
fn a_terminal_that_takes_no_bytes_does_not_keep_a_killed_session() {
    let mut s = Session::start(
        "stuck",
        &format!(
            "{FULL}while :; do printf '%s\\r\\n' 'a row of words that fills the terminal'; done"
        ),
        false,
    );
    // Long enough for the session to fill the terminal and wait on it.
    std::thread::sleep(Duration::from_secs(3));
    let at = Instant::now();
    s.signal(Signal::TERM);
    assert_eq!(s.exit().code(), Some(143));
    assert!(at.elapsed() < Duration::from_secs(5), "{:?}", at.elapsed());
    // The guard waited for the terminal and gave it back.
    s.read();
    s.is_restored_taking_nothing("stuck");
}

/// A terminal that stops reading as the session is killed, with room left
/// for the bytes that give it back: the session's orderly end writes them,
/// but they are not taken, and macOS holds the end of the session's leader
/// until they are. So they count as given back only once the terminal took
/// them, and the forced end, not the orderly one, ends the session.
#[test]
fn a_terminal_that_stops_reading_does_not_keep_a_killed_session() {
    let mut s = Session::start("stops", &format!("{FULL}sleep 30"), true);
    s.until(0, "hello");
    // Nothing more is drawn for a quiet agent.
    std::thread::sleep(Duration::from_millis(500));
    s.pause();
    // Long enough for a read under way to see the pause.
    std::thread::sleep(Duration::from_millis(50));
    let at = Instant::now();
    s.signal(Signal::TERM);
    assert_eq!(s.exit().code(), Some(143));
    assert!(at.elapsed() < Duration::from_secs(5), "{:?}", at.elapsed());
    s.resume();
    s.is_restored("stops");
}

#[test]
fn the_agents_exit_is_mains_and_gives_the_terminal_back() {
    for (name, script, code) in [
        ("zero", "exit 0", 0),
        ("seven", "exit 7", 7),
        ("killed", "kill -9 $$", 137),
    ] {
        let mut s = Session::start(name, &format!("{FULL}sleep 0.5; {script}"), true);
        assert_eq!(s.exit().code(), Some(code), "{name}");
        s.is_restored(name);
        assert_eq!(s.all().matches("\x1b[?1049l").count(), 1, "{name}");
    }
}

#[test]
fn the_guard_ends_with_the_session() {
    let mut s = Session::start("guard", &format!("{FULL}sleep 1"), true);
    s.until(0, "hello");
    // The processes the session started, where they can be listed.
    let parent = s.child.id().to_string();
    let guard = || {
        let all = std::fs::read_dir("/proc").ok()?;
        all.filter_map(|p| p.ok().map(|p| p.path())).find(|p| {
            let read = |f: &str| std::fs::read(p.join(f)).unwrap_or_default();
            let stat = String::from_utf8_lossy(&read("stat")).into_owned();
            let of = stat
                .rsplit(')')
                .next()
                .and_then(|s| s.split_whitespace().nth(1));
            of == Some(&parent) && read("cmdline").windows(8).any(|w| w == b"__guard\0")
        })
    };
    let listed = Path::new("/proc/self/stat").exists();
    let mut found = None;
    s.wait("a guard", || {
        found = guard();
        found.is_some() || !listed
    });
    assert_eq!(s.exit().code(), Some(0));
    s.is_restored("guard");
    if let Some(path) = found {
        s.wait("the guard's end", || !path.exists());
    }
}

#[test]
fn a_paste_of_64_kb_reaches_the_agent_whole() {
    let line = "a row of a paste \x1b[<64;1;1M \x03 that is not typed\r";
    let body = line.repeat(64 * 1024 / line.len() + 1);
    let paste = format!("\x1b[200~{body}\x1b[201~");
    let mut s = Session::start(
        "paste",
        &format!(
            "stty raw -echo\nprintf '\\033[?2004hready'\nhead -c {} >\"$D/seen\"; printf 'got it'; sleep 0.3",
            paste.len()
        ),
        true,
    );
    s.until(0, "ready");
    s.pty.write_all(paste.as_bytes()).unwrap();
    s.shows("got it");
    assert!(s.file("seen") == paste, "the paste changed on its way");
    assert_eq!(s.exit().code(), Some(0));
}

#[test]
fn twenty_sizes_in_two_seconds_end_on_the_last_one() {
    // It draws its whole screen at each size, with a block being typed.
    let s = Session::start(
        "drag",
        "trap 'stty size >\"$D/size\"' WINCH\n\
         while :; do printf '\\033[?2026h\\033[2J\\033[H%s\\r\\n```tiles\\r\\n[tile:abcdef 01/09]\\r\\n[tile:ab\\033[?2026l' \"$(stty size)\"; sleep 0.03; done",
        true,
    );
    s.until(0, "24 80");
    let mut last = (24, 80);
    for i in 0..20u16 {
        last = (8 + i * 7 % 40, 30 + i * 13 % 110);
        let size = Winsize {
            ws_row: last.0,
            ws_col: last.1,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&s.pty, size).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    let told = format!("{} {}", last.0, last.1);
    s.wait(&told, || s.file("size").trim() == told);
    // What a terminal of the last size shows, from the last whole repaint:
    // the agent may draw after it, and then only what changed is written.
    s.wait("the last size's frame", || {
        let out = s.out.lock().unwrap().clone();
        let from = out.windows(4).rposition(|w| w == b"\x1b[2J");
        let mut terminal = vt100::Parser::new(last.0, last.1, 0);
        terminal.process(&out[from.unwrap_or(0)..]);
        terminal.screen().contents().starts_with(&told)
    });
    assert!(!s.text().contains("[tile:"), "marker text on the terminal");
}

#[test]
fn ctrl_z_gives_the_shell_the_terminal_and_fg_takes_it_again() {
    // The agent undoes its modes and stops itself, as harnesses do on
    // Ctrl-Z, and sets them again when it goes on.
    for shell in job_shells() {
        let name = format!("stop-{}", shell.name());
        let mut s = Session::under(
            &name,
            &format!(
                "{FULL}head -c 1 >/dev/null\n\
                 printf '\\033[?1003l\\033[?1006l\\033[?1004l\\033[?2004l\\033[?1l\\033[<u\\033[?1049l'\n\
                 kill -TSTP $$\n{FULL}printf 'and back'\nhead -c 1 >/dev/null\nexit 5"
            ),
            true,
            &shell.runs(
                "\"$T\" run --terminal kitty codex\necho \"stopped $?\"; stty -a >\"$HOME/line\"; \
                 read -r x\nfg\necho \"done $?\"",
            ),
        );
        stops_and_comes_back(&mut s, &name);
    }
}

fn stops_and_comes_back(s: &mut Session, name: &str) {
    s.until(0, "hello");
    s.pty.write_all(b"\r").unwrap();
    // The shell has its terminal back, in its own modes.
    s.until(0, &stopped());
    let text = s.text();
    let at = text.find(&stopped()).unwrap();
    assert_eq!(left_on(&text[..at]), BTreeSet::new(), "{text:?}");
    assert_eq!(text.matches("\x1b[?1049l").count(), 1);
    // A canonical line: checked under dash only, as bash and zsh put back
    // their own line settings at the stop (`job_shells`).
    s.wait("the line settings", || s.file("line").contains(" icanon"));
    // Back: taken again, drawn whole, and the agent hears keys.
    s.pty.write_all(b"\r").unwrap();
    s.until(at, "\x1b[?1049h");
    s.until(at, "helloand back");
    s.pty.write_all(b"\r").unwrap();
    s.until(at, "done 5");
    assert_eq!(s.exit().code(), Some(0), "{name}");
    s.is_restored(name);
}

#[test]
fn ctrl_z_typed_then_fg_and_a_key_and_ctrl_c_reach_the_agent() {
    // The Mac's steps (Ghostty and iTerm2, every agent): Ctrl-Z typed
    // stops the agent's whole group, the shell has the terminal, fg; then
    // a line and Ctrl-C reach the agent. Its line settings stop it on
    // Ctrl-Z and end it on Ctrl-C, as the terminal's own would.
    for shell in job_shells() {
        let name = format!("typed-stop-{}", shell.name());
        let mut s = Session::under(
            &name,
            &format!(
                "{FULL}printf ' ready'\nread -r line\nprintf ' heard %s.' \"$line\"\nsleep 30"
            ),
            true,
            &shell.runs(
                "\"$T\" run --terminal kitty codex\necho \"stopped $?\"; read -r x\nfg\n\
                 echo \"done $?\"",
            ),
        );
        typed_stop_then_fg(&mut s, &name);
    }
}

fn typed_stop_then_fg(s: &mut Session, name: &str) {
    s.until(0, "ready");
    s.pty.write_all(b"\x1a").unwrap();
    s.until(0, &stopped());
    let at = s.text().find(&stopped()).unwrap();
    // The shell's line, then fg. A raw line left on would hold `read -r x`
    // under dash only, as bash and zsh put back their own line settings
    // (`job_shells`).
    s.pty.write_all(b"\r").unwrap();
    s.until(at, "\x1b[?1049h");
    s.pty.write_all(b"x\r").unwrap();
    s.until(at, "heard x.");
    s.pty.write_all(b"\x03").unwrap();
    s.until(at, "done 1");
    assert_eq!(s.exit().code(), Some(0), "{name}");
    s.is_restored(name);
}

#[test]
fn a_stopped_session_sent_hup_and_cont_ends_while_the_shell_has_the_terminal() {
    // A shell whose terminal goes away sends its stopped jobs HUP and CONT,
    // and holds the terminal until it has ended. Tiles, continued in the
    // background, ends: it does not stop again on a terminal it cannot
    // have, a stop nobody may ever end (the matrix: kitty x Codex, the
    // window closed, a stopped tiles and its agent 20 s on).
    // The agent stops itself once the session is up, at a line typed: a
    // stop before the job leader continues it would be undone.
    // macOS's `/bin/sh` is bash: each shell that runs jobs.
    for shell in job_shells() {
        let shell_name = shell.name();
        let mut s = Session::under(
            &format!("hup-stopped-{shell_name}"),
            &format!("{FULL}read -r line\nkill -TSTP $$\nsleep 30"),
            true,
            &shell.runs(
                "\"$T\" run --terminal kitty codex\n\
                 echo \"stopped $?\"\nkill -HUP %1; kill -CONT %1\nsleep 3\njobs\n\
                 kill -KILL %1 2>/dev/null\necho over",
            ),
        );
        s.until(0, "hello");
        s.pty.write_all(b"\r").unwrap();
        s.until(0, "over");
        let text = s.text();
        let at = text
            .find(&stopped())
            .unwrap_or_else(|| panic!("{shell_name}: {text:?}"));
        assert!(ended(&text[at..], 129), "{shell_name}: {:?}", &text[at..]);
    }
}

#[test]
fn a_session_ends_on_hup_when_the_shell_has_taken_the_terminal() {
    // A shell told HUP sends it on to its jobs, takes its terminal back and
    // ends. Tiles, told after the terminal is no longer its own, ends: it
    // neither writes to the terminal nor sets its lines, which would stop
    // it; the guard gives the lines back.
    if !Path::new("/usr/bin/perl").exists() {
        return;
    }
    let s = Session::under(
        "hup-taken",
        &format!("{FULL}: >\"$D/up\"\nsleep 30"),
        true,
        "set -m\n\
         (while [ ! -e \"$HOME/up\" ]; do sleep 0.05; done; sleep 0.2; \
           exec perl -MPOSIX -e '$SIG{TTOU} = \"IGNORE\"; \
           POSIX::tcsetpgrp(0, getpgrp()) or die; open(my $f, \"<\", \"$ENV{HOME}/pid\") or die; \
           kill \"HUP\", 0 + <$f>; sleep 2') &\n\
         sh -c 'echo $$ >\"$HOME/pid\"; exec \"$T\" run --terminal kitty codex'\n\
         echo \"ended $?\"\nkill -KILL \"$(cat \"$HOME/pid\")\" 2>/dev/null\nwait\necho over",
    );
    s.until(0, "over");
    let text = s.text();
    assert!(text.contains("ended 129"), "{text:?}");
    s.wait("the line settings", || {
        let now = tcgetattr(&s.pty).unwrap();
        now.local_modes == s.before.local_modes && now.input_modes == s.before.input_modes
    });
}

#[test]
fn an_agent_that_stops_with_no_shell_to_take_the_terminal_goes_on() {
    // It stops at a line typed: a stop before the job leader continues it
    // would be undone, and the session would never leave its screen.
    let mut s = Session::start(
        "alone",
        &format!("{FULL}read -r line\nkill -TSTP $$; printf 'and on'; sleep 0.3; exit 4"),
        true,
    );
    s.until(0, "hello");
    s.pty.write_all(b"\r").unwrap();
    s.until(0, "and on");
    assert_eq!(s.exit().code(), Some(4));
    s.is_restored("alone");
    // Left at the stop, and at the end.
    assert_eq!(s.all().matches("\x1b[?1049l").count(), 2);
}

// A reader behind the terminal, as on a loaded host (2 of 240 runs at
// load 16): it has the `1049l` written at the agent's stop and the
// screen taken again, and not yet the restore at the session's end. The
// agent stops at a line typed: a stop before the job leader continues it
// would be undone.
#[test]
fn a_restore_is_judged_on_every_byte_the_session_wrote() {
    let mut s = Session::start(
        "behind",
        &format!("{FULL}read -r line\nkill -TSTP $$; printf 'and on'; sleep 0.3; exit 4"),
        false,
    );
    let release = s.read_holding("and on");
    s.until(0, "hello");
    s.pty.write_all(b"\r").unwrap();
    s.until(0, "and on");
    assert_eq!(s.exit().code(), Some(4));
    std::thread::scope(|scope| {
        let judge = scope.spawn(|| s.is_restored("behind"));
        // The restore stays held while the judge looks.
        std::thread::sleep(Duration::from_millis(500));
        release.store(true, Ordering::SeqCst);
        if let Err(failed) = judge.join() {
            std::panic::resume_unwind(failed);
        }
    });
}

#[test]
fn keys_typed_while_the_terminal_is_asked_reach_the_agent_in_order() {
    let typed = "ab\x1b[Ac\u{e9}\x1b[200~x\x1b[201~d";
    let answers = "\x1b_Gi=31;OK\x1b\\\x1b[?62;4cab\x1b[?0u\x1b[Ac\x1b]11;rgb:0000/0000/0000\x1b\\\u{e9}\
        \x1b[?2026;2$y\x1b[200~x\x1b[201~\x1b[>1;4000;32cd\x1b[?62;4c";
    let mut s = Session::answered(
        "typed",
        &format!(
            "stty raw -echo\nprintf ready\nhead -c {} >\"$D/seen\"; exit 0",
            typed.len() + 1
        ),
        true,
        "exec \"$T\" run --terminal kitty codex",
        answers.as_bytes(),
    );
    s.until(0, "ready");
    std::thread::sleep(Duration::from_millis(200));
    s.pty.write_all(b"!").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), format!("{typed}!"));
}

#[test]
fn keys_typed_among_the_first_rounds_answers_reach_the_agent_first() {
    // Typed while the first round was answered, then while the second was.
    let answers = "k1\x1b_Gi=31;OK\x1b\\2\x1b[?62;4cab\x1b[?0u\x1b[?62;4c";
    let mut s = Session::answered(
        "typed-first",
        "stty raw -echo\nprintf ready\nhead -c 6 >\"$D/seen\"; exit 0",
        true,
        "exec \"$T\" run --terminal kitty codex",
        answers.as_bytes(),
    );
    s.until(0, "ready");
    std::thread::sleep(Duration::from_millis(200));
    s.pty.write_all(b"!").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), "k12ab!");
}

#[test]
fn keys_typed_only_while_the_second_round_is_answered_are_said_lost_when_no_agent_starts() {
    // A file stands where the run's add-ons go, so `tiles run` stops once
    // the second round is answered, with no agent to give its keys to
    // (ADR-109: any stop before a harness starts says it).
    let answers = "\x1b_Gi=31;OK\x1b\\\x1b[?62;4cab\x1b[?0u\x1b[?62;4c";
    let mut s = Session::answered(
        "typed-second-lost",
        "printf started > \"$D/started\"; exit 0",
        true,
        "mkdir -p \"$HOME/cache\" && : > \"$HOME/cache/run\" && \
         exec \"$T\" run --terminal kitty codex",
        answers.as_bytes(),
    );
    assert_ne!(s.exit().code(), Some(0), "{:?}", s.text());
    let text = s.all();
    assert_eq!(s.file("started"), "", "an agent started: {text:?}");
    let said = text
        .find("tiles: the keys typed while Tiles asked the terminal were not kept; type them again")
        .unwrap_or_else(|| panic!("the keys were not said to be lost: {text:?}"));
    let failed = text
        .find("cannot create")
        .unwrap_or_else(|| panic!("no early error: {text:?}"));
    assert!(
        said < failed,
        "the keys' line comes after the error: {text:?}"
    );
}

#[test]
fn keys_typed_while_the_terminal_is_asked_are_not_echoed_by_an_agent_slow_to_start() {
    // An agent that takes its terminal raw a moment after it starts, as
    // every harness does (Node in tenths of a second).
    let typed = "zq\x1b[Awk";
    let answers = "\x1b_Gi=31;OK\x1b\\\x1b[?62;4czq\x1b[?0u\x1b]11;rgb:0000/0000/0000\x1b\\\
        \x1b[?2026;2$y\x1b[Awk\x1b[>1;4000;32c\x1b[?62;4c";
    let mut s = Session::answered(
        "slow-agent",
        &format!(
            "sleep 0.5\nstty raw -echo\nprintf ready\nhead -c {} >\"$D/seen\"; exit 0",
            typed.len() + 1
        ),
        true,
        "exec \"$T\" run --terminal kitty codex",
        answers.as_bytes(),
    );
    s.until(0, "ready");
    std::thread::sleep(Duration::from_millis(200));
    s.pty.write_all(b"!").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), format!("{typed}!"));
    // What this test typed ahead of Tiles, its terminal echoed before
    // Tiles' questions; from the last of them on, the kept keys are not
    // shown (an echoed Escape shows as `^[`).
    let text = s.text();
    let after = text.rfind("\x1b[c").map_or(&text[..], |at| &text[at..]);
    for key in ["zq", "wk", "^["] {
        assert!(
            !after.contains(key),
            "the kept key {key:?} was echoed on the screen: {after:?}"
        );
    }
}

#[test]
fn with_a_key_kept_ctrl_c_and_ctrl_z_typed_as_the_agent_starts_reach_it_as_keys() {
    // Once a key is kept, the agent's terminal takes every key as typed
    // until the agent sets its own modes: a Ctrl-C or Ctrl-Z typed then
    // follows the kept keys in, as the byte it is, and neither ends nor
    // stops the agent before it has read them (ADR-109). With no key kept,
    // they are the agent's signals (ADR-118).
    let answers = "\x1b_Gi=31;OK\x1b\\\x1b[?62;4czq\x1b[?0u\x1b]11;rgb:0000/0000/0000\x1b\\\
        \x1b[?2026;2$y\x1b[>1;4000;32c\x1b[?62;4c";
    let mut s = Session::answered(
        "kept-signals",
        "printf started\nsleep 2\nstty raw -echo\nprintf ready\nhead -c 5 >\"$D/seen\"; exit 0",
        true,
        "exec \"$T\" run --terminal kitty codex",
        answers.as_bytes(),
    );
    s.until(0, "started");
    s.pty.write_all(b"\x03\x1a").unwrap();
    s.until(0, "ready");
    std::thread::sleep(Duration::from_millis(200));
    s.pty.write_all(b"!").unwrap();
    assert_eq!(s.exit().code(), Some(0), "{:?}", s.text());
    assert_eq!(s.file("seen"), "zq\x03\x1a!");
}

#[test]
fn a_terminal_that_is_not_composed_is_not_asked_the_second_round() {
    for (terminal, asked) in [("kitty", true), ("apple-terminal", false), ("xterm", false)] {
        let mut s = Session::under(
            terminal,
            "printf ready; sleep 0.2; exit 0",
            true,
            &format!("exec \"$T\" run --terminal {terminal} codex"),
        );
        s.until(0, "ready");
        assert_eq!(s.exit().code(), Some(0), "{terminal}");
        assert_eq!(s.all().contains("\x1b[?2027$p"), asked, "{terminal}");
    }
}

#[test]
fn a_late_cell_size_counts_for_the_next_card_and_is_no_key() {
    let mut s = Session::answered(
        "cell",
        "stty raw -echo\nprintf ready\nhead -c 1 >\"$D/seen\"; exit 0",
        true,
        "unset TILES_CELL_PX; exec \"$T\" run --terminal kitty codex",
        b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c",
    );
    s.until(0, "ready");
    let noted = |s: &Session| {
        let file = std::fs::read_dir(s.dir.join("cache"))
            .unwrap()
            .filter_map(|f| Some(f.ok()?.path()))
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("cols-"))
            });
        file.map(|f| std::fs::read_to_string(f).unwrap())
            .unwrap_or_default()
    };
    s.wait("the note", || noted(&s).ends_with("24 ?"));
    // Asked a second time, once.
    s.wait("the question", || s.text().matches("\x1b[16t").count() == 2);
    s.pty.write_all(b"\x1b[6;18;9t").unwrap();
    s.wait("the answer", || noted(&s).ends_with("24 9x18"));
    // Time for a third question to come, were one asked.
    std::thread::sleep(Duration::from_millis(1200));
    s.pty.write_all(b"k").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), "k");
    assert_eq!(s.all().matches("\x1b[16t").count(), 2);
}

#[test]
fn a_light_or_dark_switch_reaches_the_agent_after_its_new_colours() {
    let mut s = Session::answered(
        "theme",
        "stty raw -echo\nprintf '\\033[?2031hready'\nhead -c 9 >\"$D/told\"\n\
         printf '\\033]11;?\\033\\\\'; head -c 25 >\"$D/colour\"\n\
         printf asked; head -c 4 >\"$D/status\"; exit 0",
        true,
        "exec \"$T\" run --terminal kitty codex",
        b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b]11;rgb:1010/1010/1010\x1b\\\x1b[?0u\x1b[?62;4c",
    );
    s.until(0, "\x1b[?2031h");
    s.until(0, "ready");
    let from = s.text().len();
    s.pty.write_all(b"\x1b[?997;2n").unwrap();
    // Its colours first: the agent asks for them as soon as it is told.
    s.until(from, "\x1b]11;?\x1b\\");
    s.until(from, "\x1b[5n");
    assert_eq!(s.file("told"), "");
    s.pty
        .write_all(b"\x1b]11;rgb:fafa/fafa/fafa\x1b\\\x1b[0n")
        .unwrap();
    s.until(from, "asked");
    assert_eq!(s.file("told"), "\x1b[?997;2n");
    assert_eq!(s.file("colour"), "\x1b]11;rgb:fafa/fafa/fafa\x1b\\");
    // A status nobody of Tiles' asked for is the agent's, as before.
    s.pty.write_all(b"\x1b[0n").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("status"), "\x1b[0n");
}

#[test]
fn a_cell_that_changes_size_alone_counts_for_the_next_card() {
    // Another monitor or font size: the same rows and columns, other pixels.
    let mut s = Session::answered(
        "pixels",
        "stty raw -echo\nprintf ready\nhead -c 1 >/dev/null; printf '\\033[16t'; head -c 10 >\"$D/seen\"; exit 0",
        true,
        "unset TILES_CELL_PX; exec \"$T\" run --terminal kitty codex",
        b"\x1b_Gi=31;OK\x1b\\\x1b[6;18;9t\x1b[?62;4c\x1b[?0u\x1b[?62;4c",
    );
    s.until(0, "ready");
    // Tiles' questions after the agent's first frame, by place, not by when
    // they were read: the first round's are all before it.
    let ready = s.text().find("ready").unwrap();
    let asked = |text: &str| text[ready..].matches("\x1b[16t").count();
    let pixels = |w: u16, h: u16| Winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: w * 80,
        ws_ypixel: h * 24,
    };
    let noted = |s: &Session| {
        std::fs::read_dir(s.dir.join("cache"))
            .unwrap()
            .filter_map(|f| Some(f.ok()?.path()))
            .find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("cols-"))
            })
            .map(|f| std::fs::read_to_string(f).unwrap())
            .unwrap_or_default()
    };
    // The window told no pixels before: these are what the answer was for.
    tcsetwinsize(&s.pty, pixels(9, 18)).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(noted(&s), "80 24");
    tcsetwinsize(&s.pty, pixels(18, 36)).unwrap();
    s.wait("the question", || asked(&s.text()) >= 1);
    s.pty.write_all(b"\x1b[6;36;18t").unwrap();
    s.wait("the note", || noted(&s) == "80 24 18x36");
    // And the agent's own question is answered with it.
    s.pty.write_all(b"k").unwrap();
    assert_eq!(s.exit().code(), Some(0));
    assert_eq!(s.file("seen"), "\x1b[6;36;18t");
    // One question in all: none for the pixels the answer was for.
    assert_eq!(asked(&s.all()), 1);
}

#[test]
fn alternate_scroll_is_left_as_it_was_by_a_quit_and_by_kill_9() {
    let last = |text: &str| {
        let at = |m: &str| text.rfind(m).map_or(-1, |n| i64::try_from(n).unwrap());
        at("\x1b[?1007h").cmp(&at("\x1b[?1007l"))
    };
    for (answer, ends) in [
        ("2", std::cmp::Ordering::Less),
        ("1", std::cmp::Ordering::Greater),
    ] {
        for kill in [false, true] {
            let set = if answer == "2" { "h" } else { "l" };
            let mut s = Session::answered(
                "scroll",
                &format!("{FULL}printf '\\033[?1007{set}'; sleep 1; exit 0"),
                true,
                "exec \"$T\" run --terminal kitty codex",
                format!("\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?1007;{answer}$y\x1b[?62;4c")
                    .as_bytes(),
            );
            s.until(0, &format!("\x1b[?1007{set}"));
            s.until(0, "hello");
            if kill {
                s.signal(Signal::KILL);
            }
            s.exit();
            s.is_restored("scroll");
            s.wait("1007 as it was", || last(&s.text()) == ends);
        }
    }
}
