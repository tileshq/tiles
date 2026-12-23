//! A build with the invisible screen starts the agent at once: nothing waits
//! for the agent's own `--version`, nor for its `--help` once that was
//! answered.
#![cfg(feature = "compose")]

use std::io::{Read as _, Write as _};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");
/// How long the stand-in takes over the question it is slow on.
const SLOW: f64 = 2.0;

struct Lab(PathBuf);

impl Lab {
    /// A stand-in `name` that runs `answers` first and notes its arguments
    /// and that it started, then runs for `secs`.
    fn new(test: &str, name: &str, answers: &str, secs: f64) -> Self {
        let dir = std::env::temp_dir().join(format!("tiles-start-{test}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let lab = Self(dir);
        lab.agent(name, answers, secs);
        lab
    }

    fn agent(&self, name: &str, answers: &str, secs: f64) {
        let fake = self.0.join("bin").join(name);
        let asked = self.0.join("asked").display().to_string();
        let args = self.0.join("args").display().to_string();
        let script = format!(
            "#!/bin/sh\ncase \"$1\" in --help|--version) echo \"$1\" >> '{asked}';; esac\n\
             {answers}\necho \"$@\" >> '{args}'\nprintf 'AGENT-UP'\nsleep {secs}\n"
        );
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, PermissionsExt::from_mode(0o755)).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.0.join(name)).unwrap_or_default()
    }

    /// Runs it: how long until it was up, how long in all, what was written.
    fn run(&self, name: &str) -> (Duration, Duration, String) {
        let (mut pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(pty_process::Size::new(40, 120)).unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let at = Instant::now();
        let mut child = pty_process::blocking::Command::new(TILES)
            .args(["run", "--terminal", "kitty", name])
            .env("PATH", format!("{}:{path}", self.0.join("bin").display()))
            .env("HOME", &self.0)
            .env("TILES_COMPOSE", "1")
            .env("TILES_CACHE_DIR", self.0.join("cache"))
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
        let early = asked::first_questions(&mut pty);
        pty.write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
            .unwrap();
        let (mut out, mut up) = (early, None);
        let mut buf = vec![0u8; 65536];
        while at.elapsed() < Duration::from_secs(30) {
            match pty.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
            }
            if up.is_none() && String::from_utf8_lossy(&out).contains("AGENT-UP") {
                up = Some(at.elapsed());
            }
        }
        child.wait().unwrap();
        let out = String::from_utf8_lossy(&out).into_owned();
        (up.unwrap_or(Duration::MAX), at.elapsed(), out)
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn kept(lab: &Lab) -> PathBuf {
    Path::new(&lab.0).join("cache").join("agents.json")
}

/// Waits until `done`; a hung run fails after a minute, a slow one does not.
fn wait(what: &str, done: impl Fn() -> bool) {
    let at = Instant::now();
    while !done() {
        assert!(at.elapsed() < Duration::from_secs(60), "no {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Runs of [`a_slow_version_answer_holds_neither_the_start_nor_the_exit`]
/// that may show nothing before one must show the answer.
const RUNS: usize = 12;

/// Whether the FIFO `reader` was opened on still has a writer: the
/// `--version` stand-in holds it while it lives, and its end, at any
/// signal, closes it. Read at once, never waited for.
fn held(reader: &rustix::fd::OwnedFd) -> bool {
    rustix::io::read(reader, &mut [0u8; 1]) == Err(rustix::io::Errno::AGAIN)
}

#[test]
fn a_slow_version_answer_holds_neither_the_start_nor_the_exit() {
    // The `--version` stand-in holds a FIFO while it lives and answers only
    // once it is let, which is once the session is over; the agent ends only
    // once it holds the FIFO. A start or exit that waited for the answer
    // would come only once `ask_with`'s patience had killed it, so the
    // session would end without it. A session that outlives that patience
    // has it killed too, as it should, and shows nothing: it is run again.
    for run in 0..RUNS {
        let lab = Lab::new(&format!("version{run}"), "codex", "", 0.2);
        let (fifo, holding) = (lab.0.join("fifo"), lab.0.join("holding"));
        let (go, answered) = (lab.0.join("go"), lab.0.join("answered"));
        let made = std::process::Command::new("mkfifo").arg(&fifo).status();
        assert!(made.unwrap().success(), "mkfifo");
        // Open before the run, so the stand-in's open never waits.
        let reader = rustix::fs::open(
            &fifo,
            rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        )
        .unwrap();
        let slow = format!(
            "[ \"$1\" = --version ] && {{ trap '' HUP; exec 3>'{}'; echo > '{}'; n=0; \
             while [ ! -e '{}' ] && [ $n -lt 1200 ]; do sleep 0.05 3>&-; n=$((n+1)); done; \
             echo 'codex-cli 9.9.9'; echo yes > '{}'; exit 0; }}\n\
             n=0; while [ ! -e '{}' ] && [ $n -lt 2400 ]; do sleep 0.05; n=$((n+1)); done",
            fifo.display(),
            holding.display(),
            go.display(),
            answered.display(),
            holding.display(),
        );
        lab.agent("codex", &slow, 0.2);
        let (up, _, _) = lab.run("codex");
        assert!(up < Duration::MAX, "the agent never came up");
        assert!(
            holding.exists(),
            "the session ended before --version was asked"
        );
        // Tiles is gone, so nothing kills the stand-in from here on.
        if !held(&reader) {
            eprintln!("run {run}: its --version was gone by the exit; run again");
            continue;
        }
        assert!(!answered.exists(), "answered before it was let");
        std::fs::write(&go, "").unwrap();
        wait("answer once let", || answered.exists());
        return;
    }
    panic!(
        "in {RUNS} runs no session ended while its --version was still asked: \
         a start or exit waits for it (or every session outlived ask_with's patience)"
    );
}

#[test]
fn an_unproved_version_is_named_after_the_session_and_not_before() {
    let quick = "[ \"$1\" = --version ] && { echo 'codex-cli 9.9.9'; exit 0; }";
    let lab = Lab::new("line", "codex", quick, 1.5);
    let (_, _, out) = lab.run("codex");
    let line = "this is 9.9.9";
    assert_eq!(out.matches(line).count(), 1, "{out:?}");
    let (before, after) = out.split_once("\x1b[?1049l").unwrap();
    assert!(!before.contains(line) && after.contains(line), "{out:?}");
}

/// `tiles` itself under the agent's name: a program of its own, not a
/// script, which says an unknown flag is one.
fn native(lab: &Lab, folder: &str) -> PathBuf {
    let dir = lab.0.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let program = dir.join("opencode");
    std::fs::copy(TILES, &program).unwrap();
    program
}

/// The kept answer turned round, so a run that uses it shows.
fn turn(lab: &Lab) {
    let text = std::fs::read_to_string(kept(lab)).unwrap();
    assert!(text.contains("\"launcher\":false"), "{text}");
    let text = text.replace("\"launcher\":false", "\"launcher\":true");
    std::fs::write(kept(lab), text).unwrap();
}

const FLAG: &str = "unknown command \"--standalone\"";

#[test]
fn a_program_of_its_own_is_asked_once_until_it_changes() {
    let lab = Lab::new("native", "codex", "", 0.1);
    let program = native(&lab, "bin");
    let (_, _, out) = lab.run("opencode");
    assert!(!out.contains(FLAG), "{out:?}");
    let mode = std::fs::metadata(kept(&lab)).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(std::fs::metadata(kept(&lab)).unwrap().len() < 1024);
    turn(&lab);
    let (_, _, out) = lab.run("opencode");
    assert!(out.contains(FLAG), "the kept answer is used: {out:?}");
    // Changed, by its time alone: what is kept is another program's.
    let file = std::fs::File::options()
        .append(true)
        .open(&program)
        .unwrap();
    file.set_modified(std::time::SystemTime::now() - Duration::from_secs(90))
        .unwrap();
    let (_, _, out) = lab.run("opencode");
    assert!(!out.contains(FLAG), "a changed program is asked: {out:?}");
}

#[test]
fn what_may_start_another_program_is_never_kept() {
    // A link to a program of another name, as mise and volta make, and one
    // in a manager's folder.
    for (name, folder, target) in [("link", "real", "mise"), ("folder", "shims", "opencode")] {
        let lab = Lab::new(name, "codex", "", 0.1);
        let program = native(&lab, folder);
        let target = lab.0.join(folder).join(target);
        if target != program {
            std::fs::rename(&program, &target).unwrap();
        }
        std::os::unix::fs::symlink(&target, lab.0.join("bin/opencode")).unwrap();
        lab.run("opencode");
        assert!(!kept(&lab).exists(), "{name}");
    }
}

#[test]
fn a_shims_changed_program_is_never_started_on_the_old_answer() {
    let lab = Lab::new("shim", "real", "", 0.3);
    let real = |help: &str| {
        let answers = format!(
            "[ \"$1\" = --help ] && {{ echo '{help}'; exit 0; }}\n\
             [ \"$1\" = --version ] && {{ echo 'opencode v2.0.32'; exit 0; }}"
        );
        lab.agent("real", &answers, 0.3);
    };
    let shim = lab.0.join("bin/opencode");
    let to = lab.0.join("bin/real").display().to_string();
    std::fs::write(&shim, format!("#!/bin/sh\nexec '{to}' \"$@\"\n")).unwrap();
    std::fs::set_permissions(&shim, PermissionsExt::from_mode(0o755)).unwrap();
    for (help, flags) in [("plain", 0), ("  --standalone", 1), ("plain", 1)] {
        real(help);
        lab.run("opencode");
        let args = lab.read("args");
        assert_eq!(
            args.matches("--standalone").count(),
            flags,
            "{help}: {args}"
        );
    }
    assert!(!kept(&lab).exists());
}

#[test]
fn a_scripts_help_is_waited_for_every_time() {
    let slow = format!(
        "[ \"$1\" = --help ] && {{ sleep {SLOW}; echo '  --standalone  a private server'; exit 0; }}\n\
         [ \"$1\" = --version ] && {{ echo 'opencode v2.0.32'; exit 0; }}"
    );
    let lab = Lab::new("help", "opencode", &slow, 0.3);
    for _ in 0..2 {
        let (up, _, _) = lab.run("opencode");
        assert!(up.as_secs_f64() >= SLOW, "up after {up:?}");
    }
    assert_eq!(lab.read("args").matches("--standalone").count(), 2);
}

#[test]
fn a_file_that_is_not_ours_or_not_whole_is_no_answer() {
    for (name, text) in [
        ("cut", "{\"agents\":["),
        ("kind", "[1,2]"),
        ("flag", "{\"/x\":{\"cli\":\"--server=x\"}}"),
    ] {
        let lab = Lab::new(name, "codex", "", 0.1);
        native(&lab, "bin");
        std::fs::create_dir_all(lab.0.join("cache")).unwrap();
        std::fs::write(kept(&lab), text).unwrap();
        let (_, _, out) = lab.run("opencode");
        assert!(out.contains("usage: tiles"), "{name}: {out:?}");
        assert!(!out.contains(FLAG), "{name}");
        let now = std::fs::read_to_string(kept(&lab)).unwrap();
        assert!(now.contains("\"launcher\":false"), "{name}: {now}");
    }
}
