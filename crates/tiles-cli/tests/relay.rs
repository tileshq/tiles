//! A harness Tiles launches directly, when keys were typed while Tiles
//! waited for the terminal's answers: the keys reach it first, in order,
//! then every byte passes both ways unchanged (mouse, bracketed paste,
//! Ctrl-C and Ctrl-Z, every byte value), the window's size follows, its
//! exit code is `tiles run`'s, and the terminal is left as it was. With no
//! key typed, the harness has the terminal itself (ADR-109).

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A fake `codex` that answers `--version` and otherwise notes its terminal
/// in `"$HLOG"`, takes its terminal raw `"$HSLOW"` seconds later (half a
/// second unless set: every harness loads before it does, Node in tenths
/// of a second), notes each size it is given, writes its output, and keeps
/// every byte it reads in `"$HKEYS"` until `QUIT`, then gives its terminal
/// its modes back, as a harness does, and exits 7.
const HARNESS: &str = r#"#!/usr/bin/python3
import fcntl, os, signal, struct, sys, termios, time, tty
if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0")
    sys.exit(0)
log = open(os.environ["HLOG"], "ab", buffering=0)
def size(*_):
    log.write(b"size %d %d %d %d\n" % struct.unpack("HHHH", fcntl.ioctl(0, termios.TIOCGWINSZ, b"\0" * 8)))
log.write(b"tty %s\n" % os.ttyname(0).encode())
time.sleep(float(os.environ.get("HSLOW", "0.5")))
saved = termios.tcgetattr(0)
# As libuv takes it raw for Node (Claude Code, Pi): no pending key flushed.
tty.setraw(0, termios.TCSADRAIN)
size()
signal.signal(signal.SIGWINCH, size)
os.write(1, b"\x1b[?1000h\x1b[?1006h\x1b[?2004h" + bytes(range(256)) + b"harness-out")
got = b""
while not got.endswith(b"QUIT"):
    b = os.read(0, 4096)
    if not b:
        break
    got += b
open(os.environ["HKEYS"], "wb").write(got)
termios.tcsetattr(0, termios.TCSADRAIN, saved)
sys.exit(7)
"#;

/// What the person types once the harness runs: a mouse click, a bracketed
/// paste, Ctrl-C, Ctrl-Z, and every byte value.
fn later_keys() -> Vec<u8> {
    let mut keys = b"\x1b[<0;10;5M\x1b[<0;10;5m\x1b[200~pasted\x1b[201~\x03\x1a".to_vec();
    keys.extend(0u8..=255);
    keys
}

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The questions Terminal.app is sent, which `--terminal apple-terminal`
/// names: none it would print.
fn apple_questions() -> &'static [u8] {
    tiles_term::detect::questions(&|k| {
        (k == "TILES_TERMINAL").then(|| "apple-terminal".to_string())
    })
    .as_bytes()
}

/// Waits up to 20 s for `file` to hold `text`.
fn wait_for(file: &Path, text: &str, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !std::fs::read_to_string(file).is_ok_and(|s| s.contains(text)) {
        assert!(
            Instant::now() < deadline,
            "{what}: no {text:?} in {}",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

struct Seen {
    screen: Vec<u8>,
    log: String,
    keys: Vec<u8>,
    after: String,
}

/// `tiles run --terminal apple-terminal codex` in a shell in a
/// pseudo-terminal: `early` typed 0.1 and 1 s into Tiles' wait, Apple
/// Terminal's answer at 2 s, `starting` typed once the harness runs and
/// before it takes its terminal raw, then, once it has, the window resized
/// and [`later_keys`] and `QUIT` typed.
fn session(name: &str, early: &[&'static [u8]], starting: &[u8]) -> Seen {
    let dir = std::env::temp_dir().join(format!("tiles-relay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let codex = lab.0.join("bin/codex");
    std::fs::write(&codex, HARNESS).unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (log, keys, after) = (lab.0.join("log"), lab.0.join("keys"), lab.0.join("after"));
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    let ws = |rows, cols, x, y| rustix::termios::Winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: x,
        ws_ypixel: y,
    };
    rustix::termios::tcsetwinsize(&pty, ws(38, 111, 999, 722)).unwrap();
    let mut child = pty_process::blocking::Command::new("/bin/sh")
        .args([
            "-c",
            "\"$TILES\" run --terminal apple-terminal codex; echo \"exit $?\"; \
             { tty; stty -a; } > \"$AFTER\"; echo tiles-done; sleep 1",
        ])
        .env_clear()
        .env("TILES", TILES)
        .env("HLOG", &log)
        // Time enough to type `starting` before the harness takes its
        // terminal, on a loaded host.
        .env("HSLOW", if starting.is_empty() { "0.5" } else { "2" })
        .env("HKEYS", &keys)
        .env("AFTER", &after)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", lab.0.join("bin").display()),
        )
        .env("HOME", &lab.0)
        .env("TILES_CACHE_DIR", lab.0.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .spawn(pts)
        .unwrap();
    let screen = Arc::new(Mutex::new(Vec::new()));
    let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let read = {
        let screen = Arc::clone(&screen);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                screen.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        })
    };
    let questions = apple_questions();
    let deadline = Instant::now() + Duration::from_secs(20);
    while !has(&screen.lock().unwrap(), questions) {
        assert!(Instant::now() < deadline, "{name}: Tiles asked nothing");
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = Instant::now();
    for (at, key) in [100, 1000].into_iter().zip(early) {
        std::thread::sleep(Duration::from_millis(at).saturating_sub(asked.elapsed()));
        pty.write_all(key).unwrap();
    }
    std::thread::sleep(Duration::from_secs(2).saturating_sub(asked.elapsed()));
    // Apple Terminal answers device attributes alone.
    pty.write_all(b"\x1b[?1;2c").unwrap();
    if !starting.is_empty() {
        wait_for(&log, "tty ", name);
        pty.write_all(starting).unwrap();
    }
    wait_for(&log, "size 38 111 999 722", name);
    rustix::termios::tcsetwinsize(&pty, ws(30, 100, 1000, 600)).unwrap();
    wait_for(&log, "size 30 100 1000 600", name);
    pty.write_all(&later_keys()).unwrap();
    pty.write_all(b"QUIT").unwrap();
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let screen = screen.lock().unwrap().clone();
    Seen {
        screen,
        log: std::fs::read_to_string(&log).unwrap_or_default(),
        keys: std::fs::read(&keys).unwrap_or_default(),
        after: std::fs::read_to_string(&after).unwrap_or_default(),
    }
}

/// The harness's terminal, from its log.
fn harness_tty(seen: &Seen) -> &str {
    seen.log
        .lines()
        .find_map(|l| l.strip_prefix("tty "))
        .unwrap_or_default()
}

/// Checks what both sessions share: every byte both ways, the size, the
/// exit code, and the terminal left cooked.
fn passes_through(name: &str, seen: &Seen, early: &[u8]) {
    let mut want = early.to_vec();
    want.extend(later_keys());
    want.extend(b"QUIT");
    assert_eq!(
        String::from_utf8_lossy(&seen.keys),
        String::from_utf8_lossy(&want),
        "{name}: the harness did not read every key, in order"
    );
    let mut out = b"\x1b[?1000h\x1b[?1006h\x1b[?2004h".to_vec();
    out.extend(0u8..=255);
    out.extend(b"harness-out");
    assert!(
        has(&seen.screen, &out),
        "{name}: the harness's output did not reach the screen unchanged"
    );
    assert!(
        has(&seen.screen, b"exit 7"),
        "{name}: tiles run did not exit with the harness's code"
    );
    let stty = seen.after.lines().skip(1).collect::<Vec<_>>().join(" ");
    for mode in [" icanon", " echo ", " isig", " icrnl", " opost"] {
        assert!(
            stty.contains(mode),
            "{name}: the terminal was left without{mode}: {stty}"
        );
    }
}

#[test]
fn keys_typed_while_tiles_waits_reach_a_harness_it_launches_directly() {
    // Enter, Ctrl-C, Ctrl-U and DEL among them: keys, not line editing or a
    // signal, before the harness has taken its terminal; Ctrl-S, Ctrl-Q and
    // Ctrl-V too: keys, not flow control or a literal-next.
    let seen = session("kept", &[b"zq\r", b"\x03\x15\x7fwk\x13\x11\x16"], b"");
    passes_through("kept", &seen, b"zq\r\x03\x15\x7fwk\x13\x11\x16");
    // The harness ran one pseudo-terminal away, behind the relay.
    let outer = seen.after.lines().next().unwrap_or_default();
    assert_ne!(harness_tty(&seen), outer);
    // Typed while Tiles held the terminal, they were never shown: the
    // harness's terminal does not echo them either.
    let questions = apple_questions();
    let asked = seen
        .screen
        .windows(questions.len())
        .position(|w| w == questions)
        .map_or(0, |at| at + questions.len());
    let shown = seen.screen[asked..]
        .windows(8)
        .position(|w| w == b"\x1b[?1000h")
        .map_or(&seen.screen[asked..], |at| &seen.screen[asked..asked + at]);
    for key in [&b"zq"[..], b"wk", b"^C"] {
        assert!(
            !has(shown, key),
            "the kept key {:?} was echoed on the screen: {:?}",
            String::from_utf8_lossy(key),
            String::from_utf8_lossy(shown)
        );
    }
}

#[test]
fn with_a_key_kept_ctrl_c_and_ctrl_z_typed_as_the_harness_starts_reach_it_as_keys() {
    // Once a key is kept, the harness's terminal takes every key as typed
    // until the harness sets its own modes: a Ctrl-C or Ctrl-Z typed then
    // follows the kept keys in, as the byte it is, and neither ends nor
    // stops the harness before it has read them (ADR-109).
    let seen = session("kept-signals", &[b"zq"], b"\x03\x1a");
    passes_through("kept-signals", &seen, b"zq\x03\x1a");
}

#[test]
fn with_no_key_typed_the_harness_has_the_terminal_itself() {
    let seen = session("none", &[], b"");
    passes_through("none", &seen, b"");
    let outer = seen.after.lines().next().unwrap_or_default();
    assert_eq!(harness_tty(&seen), outer);
}

/// A fake `codex` that stops itself on Ctrl-Z, as Claude Code and Pi do
/// (`process.kill(0, "SIGTSTP")` once they have given the terminal its
/// modes back): it takes its terminal raw and says `ready`; at Ctrl-Z it
/// gives the modes back, stops its group and waits for SIGCONT, 15 s at
/// most (then says `never continued` and exits 9), takes the terminal raw
/// again and says `and back`; it exits 5 at `QUIT`.
const STOPS: &str = r#"#!/usr/bin/python3
import os, signal, sys, termios, time, tty
if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0")
    sys.exit(0)
saved = termios.tcgetattr(0)
tty.setraw(0, termios.TCSADRAIN)
os.write(1, b" ready")
got = b""
while not got.endswith(b"QUIT"):
    b = os.read(0, 1)
    if not b:
        break
    if b == b"\x1a":
        termios.tcsetattr(0, termios.TCSADRAIN, saved)
        continued = []
        signal.signal(signal.SIGCONT, lambda *_: continued.append(1))
        os.kill(0, signal.SIGTSTP)
        until = time.monotonic() + 15
        while not continued and time.monotonic() < until:
            time.sleep(0.05)
        if not continued:
            os.write(1, b" never continued")
            sys.exit(9)
        tty.setraw(0, termios.TCSADRAIN)
        os.write(1, b" and back")
        continue
    got += b
termios.tcsetattr(0, termios.TCSADRAIN, saved)
sys.exit(5)
"#;

/// A shell a person's `tiles run` is a job of.
struct JobShell {
    path: &'static str,
    /// Interactive, as a person's is, and with no startup file.
    flags: &'static [&'static str],
}

impl JobShell {
    fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

/// The shells a person's `tiles run` is a job of, where they are: dash as
/// `/bin/sh` on Debian and Ubuntu, bash, and zsh, macOS's own. Each is
/// interactive, as a person's is: on GitHub's macOS runners a shell that is
/// not, its job control set on with `set -m`, never sees a job stop (ADR-132).
/// An interactive bash or zsh puts back its own saved line settings when a
/// job stops, so only under dash, `/bin/sh` on Debian and Ubuntu, would a raw
/// line left on at the stop hold the shell's `read -r x`.
fn job_shells() -> Vec<JobShell> {
    [
        JobShell {
            path: "/bin/sh",
            flags: &["-i"],
        },
        JobShell {
            path: "/bin/bash",
            flags: &["--norc", "--noprofile", "-i"],
        },
        JobShell {
            path: "/bin/zsh",
            flags: &["-f", "-i"],
        },
    ]
    .into_iter()
    .filter(|sh| Path::new(sh.path).exists())
    .collect()
}

/// What `echo "stopped $?"` prints for a job a stop signal stopped: 128 and
/// the number of SIGTSTP, which is 20 on Linux and 18 on macOS.
fn stopped() -> String {
    format!("stopped {}", 128 + rustix::process::Signal::TSTP.as_raw())
}

/// `tiles run --terminal apple-terminal` with [`STOPS`] as `codex`, a job
/// of `shell` with job control on: `early` typed during Tiles' wait, then
/// Ctrl-Z once the harness is ready, the shell's line, `fg`, and `QUIT`.
/// What the screen showed, or why the job did not stop and come back.
fn stopped_and_back(shell: &JobShell, name: &str, early: &[u8]) -> Result<String, String> {
    let dir = std::env::temp_dir().join(format!("tiles-relay-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let codex = lab.0.join("bin/codex");
    std::fs::write(&codex, STOPS).unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(38, 111)).unwrap();
    let mut child = pty_process::blocking::Command::new(shell.path)
        .args(shell.flags)
        .args([
            "-c",
            "set -m\n\"$TILES\" run --terminal apple-terminal codex\necho \"stopped $?\"; \
             read -r x\nfg\necho \"done $?\"",
        ])
        .env_clear()
        .env("TILES", TILES)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", lab.0.join("bin").display()),
        )
        .env("HOME", &lab.0)
        .env("TILES_CACHE_DIR", lab.0.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .spawn(pts)
        .unwrap();
    let screen = Arc::new(Mutex::new(Vec::new()));
    let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    {
        let screen = Arc::clone(&screen);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                screen.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
    }
    let text = || String::from_utf8_lossy(&screen.lock().unwrap()).into_owned();
    let until = |what: &[u8], secs: u64| {
        let deadline = Instant::now() + Duration::from_secs(secs);
        while !has(&screen.lock().unwrap(), what) {
            if Instant::now() > deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        true
    };
    let questions = apple_questions();
    assert!(until(questions, 20), "{name}: Tiles asked nothing");
    std::thread::sleep(Duration::from_millis(100));
    pty.write_all(early).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    // Apple Terminal answers device attributes alone.
    pty.write_all(b"\x1b[?1;2c").unwrap();
    assert!(until(b"ready", 20), "{name}: the harness never started");
    pty.write_all(b"\x1a").unwrap();
    let verdict = if until(stopped().as_bytes(), 8) {
        // The shell's line, then fg: the harness goes on where it stopped.
        // A raw line left on would hold `read -r x` under dash only, as
        // bash and zsh put back their own line settings (`job_shells`).
        pty.write_all(b"\r").unwrap();
        if until(b"and back", 10) {
            pty.write_all(b"QUIT").unwrap();
            if until(b"done 5", 10) {
                Ok(text())
            } else {
                Err(format!("{name}: no 'done 5': {:?}", text()))
            }
        } else {
            Err(format!("{name}: fg did not bring it back: {:?}", text()))
        }
    } else {
        Err(format!("{name}: Ctrl-Z did not stop the job: {:?}", text()))
    };
    // Whatever happened, everything ends: the harness ends itself 15 s
    // after a stop it was never continued from, and the shell's read takes
    // a line.
    let deadline = Instant::now() + Duration::from_secs(30);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        let _ = pty.write_all(b"\rQUIT\r");
        std::thread::sleep(Duration::from_millis(500));
    }
    verdict
}

#[test]
fn a_harness_that_stops_itself_on_ctrl_z_stops_the_job_and_fg_brings_it_back() {
    for shell in job_shells() {
        let sh = shell.name();
        // With no key typed the harness has the terminal itself; with one,
        // it runs behind the relay, and stops and comes back the same.
        for (name, early) in [("none", &b""[..]), ("kept", b"zq")] {
            let name = format!("stop-{name}-{sh}");
            let screen = stopped_and_back(&shell, &name, early).unwrap_or_else(|e| panic!("{e}"));
            assert!(
                !screen.contains("never continued"),
                "{name}: the harness was never continued: {screen:?}"
            );
        }
    }
}
