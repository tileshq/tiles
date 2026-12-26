//! A harness that stops itself on Ctrl-Z, under `tiles run` in a
//! terminal that shows no picture: the job stops at the shell's prompt and
//! `fg` brings it back, with every key typed before the stop kept
//! (ADR-109).

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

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
