//! A terminal that answers the first round late, as kitty does as the first
//! command in a weston output at `--scale=2` on a host under load (3687 ms
//! measured): on every way Tiles leaves the terminal, its answers are read
//! and used, and none of them reaches the screen as text or the harness as
//! keys (ADR-109).

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// kitty 0.32.2's answers in a weston output at `--scale=2`, byte for byte,
/// as it sent them 1172 ms after the questions.
const KITTY_2X: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\
    \x1b]11;rgb:1010/1414/1818\x1b\\\
    \x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\
    \x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\
    \x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";

/// kitty 0.32.2's answers under X11 at 96 dpi, a 1x display, as recorded.
const KITTY_1X: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;18;9t\
    \x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\
    \x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\
    \x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";

/// How long after the questions the terminal answers: the slowest of 44
/// fresh kitty windows measured under load (3687 ms), past the 600 ms Tiles
/// waited and past the 3 s it waited next.
const LATE: Duration = Duration::from_millis(3700);

/// Pieces of the answers that are never Tiles' own text: the screen shows
/// them only when the terminal's answers are echoed back to it.
const ECHOED: [&[u8]; 7] = [
    b"Gi=31;OK",
    b"P>|kitty",
    b";36;18t",
    b";18;9t",
    b"rgb:1010",
    b"0+r6b69",
    b"1+r6b69",
];

/// A fake `codex`: answers `--version` as Codex 0.163.0 does and otherwise
/// takes its terminal raw half a second after it starts, as every harness
/// does once it has loaded (Node in tenths of a second), waits 3 s for its
/// first prompt, keeps every byte it reads in the file `"$READ"`, whatever
/// it ends with, and the keys typed to it up to Enter in the file
/// `"$KEYS"`.
const CODEX: &str = r#"#!/usr/bin/python3
import os, select, sys, termios, time, tty
if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0")
    sys.exit(0)
time.sleep(0.5)
saved = termios.tcgetattr(0)
tty.setraw(0, termios.TCSADRAIN)
got, end = b"", time.time() + 3
read = open(os.environ["READ"], "ab", buffering=0)
while not got.endswith(b"\r") and select.select([0], [], [], max(0, end - time.time()))[0]:
    b = os.read(0, 1024)
    if not b:
        break
    read.write(b)
    got += b
termios.tcsetattr(0, termios.TCSADRAIN, saved)
if got.endswith(b"\r"):
    open(os.environ["KEYS"], "wb").write(got[:-1])
"#;

/// What the shell prints once Tiles has ended.
const DONE: &[u8] = b"tiles-done";

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What the screen showed, what Tiles wrote to the file `report`, every
/// byte the harness read and the line it was typed, how long after its
/// questions Tiles gave the terminal its line settings back, and how long
/// after them Tiles ended.
struct Seen {
    screen: Vec<u8>,
    report: String,
    read: Vec<u8>,
    keys: Option<String>,
    let_go: Option<Duration>,
    took: Option<Duration>,
}

/// The terminal a session runs in: kitty, named by its environment, or one
/// Tiles cannot name.
#[derive(Clone, Copy)]
enum Named {
    Kitty,
    Unnamed,
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// [`session_of`] in kitty, answering Tiles' questions with `answers`,
/// [`LATE`].
fn session(name: &str, args: &str, answers: &'static [u8]) -> Seen {
    session_of(name, args, Named::Kitty, &[(LATE, answers)])
}

/// Runs `sh -c '<tiles> <args>; echo tiles-done; sleep 2'` in a
/// pseudo-terminal of `terminal`, as a person's shell runs a command and
/// waits for the next one, and writes each of `writes` to it that long after
/// Tiles' questions: the terminal's answers, or keys the person types.
/// `args` may send the output to `"$REPORT"`, as a report piped to a file
/// asks the terminal still.
fn session_of(
    name: &str,
    args: &str,
    terminal: Named,
    writes: &[(Duration, &'static [u8])],
) -> Seen {
    session_in(name, args, terminal, &[], writes)
}

/// The questions Tiles sends a session of `terminal` run with `args` and
/// `env`: fewer where `--terminal` or the environment names a terminal
/// that would print some of them.
fn questions_of(args: &str, terminal: Named, env: &[(&str, &str)]) -> &'static [u8] {
    let forced = args
        .split_whitespace()
        .skip_while(|a| *a != "--terminal")
        .nth(1);
    let lookup = |k: &str| {
        let set = env
            .iter()
            .rev()
            .find(|(e, _)| *e == k)
            .map(|(_, v)| (*v).to_string());
        let own = match (k, terminal) {
            ("TERM", Named::Kitty) => Some("xterm-kitty"),
            ("KITTY_WINDOW_ID", Named::Kitty) => Some("1"),
            ("TERM", Named::Unnamed) => Some("xterm-256color"),
            ("TILES_TERMINAL", _) => forced,
            _ => None,
        };
        match k {
            "TILES_TERMINAL" => own.map(str::to_string).or(set),
            _ => set.or_else(|| own.map(str::to_string)),
        }
    };
    tiles_term::detect::questions(&lookup).as_bytes()
}

/// Watches the terminal `tty` until Tiles gives it its line settings back,
/// and returns that moment, or nothing if `done` or `ended` comes first while
/// the terminal is still raw. Tiles holds the terminal raw from before its
/// questions until its wait ends, then puts its line settings back: the first
/// moment it is no longer raw is the end of the wait, before any work that
/// follows.
fn watch_let_go(
    tty: std::os::fd::OwnedFd,
    done: Arc<Mutex<Option<Instant>>>,
    ended: Arc<AtomicBool>,
) -> std::thread::JoinHandle<Option<Instant>> {
    std::thread::spawn(move || {
        loop {
            let over = ended.load(Ordering::SeqCst) || done.lock().unwrap().is_some();
            let cooked = rustix::termios::tcgetattr(&tty)
                .is_ok_and(|t| t.local_modes.contains(rustix::termios::LocalModes::ICANON));
            if cooked {
                return Some(Instant::now());
            }
            if over {
                return None;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })
}

/// Reads what the terminal `reader` shows into `screen`, noting in `done`
/// when the session's last line came, and answers on `answers` where its
/// cursor is each time the wrapper asks, just before the harness starts, as
/// a terminal does: then device attributes.
fn read_answering(
    mut reader: std::fs::File,
    mut answers: std::fs::File,
    screen: Arc<Mutex<Vec<u8>>>,
    done: Arc<Mutex<Option<Instant>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let (mut shown, mut reported) = (vt100::Parser::new(38, 111, 0), 0);
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut screen = screen.lock().unwrap();
            screen.extend_from_slice(&buf[..n]);
            shown.process(&buf[..n]);
            let asked = screen.windows(4).filter(|w| *w == b"\x1b[6n").count();
            while reported < asked {
                reported += 1;
                let (y, x) = shown.screen().cursor_position();
                let answer = format!("\x1b[{};{}R\x1b[?62;c", y + 1, x + 1);
                let _ = answers.write_all(answer.as_bytes());
            }
            let mut done = done.lock().unwrap();
            if done.is_none() && has(&screen, DONE) {
                *done = Some(Instant::now());
            }
        }
    })
}

/// [`session_of`] with each of `env` set in the session too.
fn session_in(
    name: &str,
    args: &str,
    terminal: Named,
    env: &[(&str, &str)],
    writes: &[(Duration, &'static [u8])],
) -> Seen {
    let dir =
        std::env::temp_dir().join(format!("tiles-late-answers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let codex = lab.0.join("bin/codex");
    std::fs::write(&codex, CODEX).unwrap();
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let report = lab.0.join("report");
    let read_by = lab.0.join("read");
    let keys = lab.0.join("keys");
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(38, 111)).unwrap();
    // Only what the session sets: nothing of the machine's own terminal.
    let mut command = pty_process::blocking::Command::new("/bin/sh")
        .args([
            "-c",
            &format!("\"$TILES\" {args}; echo tiles-done; sleep 2"),
        ])
        .env_clear()
        .env("TILES", TILES)
        .env("REPORT", &report)
        .env("READ", &read_by)
        .env("KEYS", &keys)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", lab.0.join("bin").display()),
        )
        .env("HOME", &lab.0)
        .env("TILES_CACHE_DIR", lab.0.join("cache"))
        .env("TILES_UPDATE_CHECK", "off");
    command = match terminal {
        Named::Kitty => command
            .env("TERM", "xterm-kitty")
            .env("KITTY_WINDOW_ID", "1"),
        Named::Unnamed => command.env("TERM", "xterm-256color"),
    };
    for (k, v) in env {
        command = command.env(k, v);
    }
    let mut child = command.spawn(pts).unwrap();
    let screen = Arc::new(Mutex::new(Vec::new()));
    let done = Arc::new(Mutex::new(None));
    let reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let read = read_answering(
        reader,
        std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap()),
        Arc::clone(&screen),
        Arc::clone(&done),
    );
    let questions = questions_of(args, terminal, env);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !has(&screen.lock().unwrap(), questions) {
        assert!(Instant::now() < deadline, "{name}: Tiles asked nothing");
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = Instant::now();
    let ended = Arc::new(AtomicBool::new(false));
    let let_go = watch_let_go(
        pty.as_fd().try_clone_to_owned().unwrap(),
        Arc::clone(&done),
        Arc::clone(&ended),
    );
    for (at, bytes) in writes {
        std::thread::sleep(at.saturating_sub(asked.elapsed()));
        pty.write_all(bytes).unwrap();
    }
    child.wait().unwrap();
    ended.store(true, Ordering::SeqCst);
    let let_go = let_go.join().unwrap().map(|at| at - asked);
    drop(pty);
    read.join().unwrap();
    let screen = screen.lock().unwrap().clone();
    let took = done.lock().unwrap().map(|at| at - asked);
    Seen {
        screen,
        report: std::fs::read_to_string(&report).unwrap_or_default(),
        read: std::fs::read(&read_by).unwrap_or_default(),
        keys: std::fs::read_to_string(&keys).ok(),
        let_go,
        took,
    }
}

/// What of the answers is on the screen, as a fault's words.
fn echoed(name: &str, seen: &Seen) -> Option<String> {
    let piece = ECHOED.iter().find(|p| has(&seen.screen, p))?;
    Some(format!(
        "{name}: the terminal's answers reached the screen as text ({:?}): {:?}",
        String::from_utf8_lossy(piece),
        String::from_utf8_lossy(&seen.screen)
    ))
}

/// What of the answers the harness read, as a fault's words: typed into
/// the agent as keys, whether or not its terminal showed them.
fn typed_in(name: &str, seen: &Seen) -> Option<String> {
    let piece = ECHOED.iter().find(|p| has(&seen.read, p))?;
    Some(format!(
        "{name}: the terminal's answers reached the harness as keys ({:?}): {:?}",
        String::from_utf8_lossy(piece),
        String::from_utf8_lossy(&seen.read)
    ))
}

/// The report `tiles doctor` writes to the file `"$REPORT"`.
const DOCTOR: &str = "doctor > \"$REPORT\" 2>&1";

#[test]
fn late_answers_never_reach_the_screen_or_the_harness_on_any_way_out() {
    let ways = [
        ("doctor", DOCTOR),
        ("check", "check > \"$REPORT\" 2>&1"),
        ("dry-run", "run --dry-run codex"),
        ("wrapped", "run --terminal kitty codex"),
        ("direct", "run --terminal apple-terminal codex"),
    ];
    let runs: Vec<_> = ways
        .into_iter()
        .map(|(name, args)| {
            (
                name,
                std::thread::spawn(move || session(name, args, KITTY_2X)),
            )
        })
        .collect();
    let faults: Vec<String> = runs
        .into_iter()
        .flat_map(|(name, run)| {
            let seen = run
                .join()
                .unwrap_or_else(|_| panic!("{name}: the session failed"));
            [echoed(name, &seen), typed_in(name, &seen)]
        })
        .flatten()
        .collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
fn late_answers_are_read_and_prove_the_scale() {
    for (name, answers, cell, scale) in [
        (
            "2x",
            KITTY_2X,
            "cell 18x36 px",
            "scale: 2 device px a CSS px, from kitty's cell height",
        ),
        (
            "1x",
            KITTY_1X,
            "cell 9x18 px",
            "scale: 1 device px a CSS px, from kitty's cell height",
        ),
    ] {
        let seen = session(name, DOCTOR, answers);
        assert_eq!(echoed(name, &seen), None);
        for line in [
            "kitty graphics yes",
            "XTVERSION kitty(0.32.2)",
            cell,
            "font 11.0 pt",
            scale,
        ] {
            assert!(
                seen.report.contains(line),
                "{name}: no {line:?} in\n{}",
                seen.report
            );
        }
    }
}

#[test]
fn keys_typed_while_tiles_waits_reach_the_agent_in_order() {
    // Typed 0.1, 1 and 5 s into the wait; the terminal answers at 6 s.
    let seen = session_of(
        "keys",
        "run --terminal kitty codex",
        Named::Kitty,
        &[
            (Duration::from_millis(100), b"a"),
            (Duration::from_secs(1), b"b"),
            (Duration::from_secs(5), b"c\r"),
            (Duration::from_secs(6), KITTY_2X),
        ],
    );
    assert_eq!(echoed("keys", &seen), None);
    // Typed while Tiles held the terminal, they were never shown: the
    // harness's terminal does not echo them either.
    let questions = tiles_term::detect::QUERIES.as_bytes();
    let asked = seen
        .screen
        .windows(questions.len())
        .position(|w| w == questions)
        .map_or(0, |at| at + questions.len());
    assert!(
        !has(&seen.screen[asked..], b"abc"),
        "the kept keys were echoed on the screen: {:?}",
        String::from_utf8_lossy(&seen.screen[asked..])
    );
    assert_eq!(
        seen.keys.as_deref(),
        Some("abc"),
        "the keys typed while Tiles waited did not all reach the agent, in order: {:?}",
        String::from_utf8_lossy(&seen.screen)
    );
}

#[test]
fn a_terminal_that_never_answers_is_waited_for_as_long_as_its_name_allows() {
    // `tiles check`: the wait, then its report (each harness's version),
    // which is bounded apart from the wait below.
    let check = "check > \"$REPORT\" 2>&1";
    let named = std::thread::spawn(move || session_of("silent-kitty", check, Named::Kitty, &[]));
    let unnamed = session_of("silent", check, Named::Unnamed, &[]);
    let named = named.join().unwrap();
    // The wait alone is timed, from the questions to the moment Tiles gives
    // the terminal its line settings back. What `tiles check` does after it
    // (asking each harness on the path for its version: the fake `codex`, a
    // Python start) is not: timed to `tiles-done` instead, every run on a
    // loaded Mac (load 16 to 21) came to 13.2 to 13.3 s, past the ceiling.
    // The bounds are for the wait alone: up to 3 s past it for a thread
    // woken late on a busy host.
    for (name, seen, least, most) in [
        ("a named terminal", &named, 9.5, 13.0),
        ("a terminal Tiles cannot name", &unnamed, 2.5, 6.0),
    ] {
        let took = seen.took.expect("Tiles never ended").as_secs_f32();
        let waited = seen
            .let_go
            .unwrap_or_else(|| panic!("{name}: Tiles never gave the terminal back"))
            .as_secs_f32();
        assert!(
            (least..most).contains(&waited),
            "{name} that never answers was waited for {waited:.1} s, not {least} to {most} \
             (Tiles ended {took:.1} s after its questions)"
        );
        // What follows the wait (each harness's version, the report) stays
        // bounded, loosely, so a stall there still fails: it took 3.2 s on a
        // Mac at load 16 to 21, and 0.05 to 1.4 s on Linux at load 21 to 23.
        let after = took - waited;
        assert!(
            after < 8.0,
            "{name}: Tiles ended {after:.1} s after its wait, not within 8 s"
        );
        // Nothing but the questions reaches the screen while Tiles waits.
        let end = seen
            .screen
            .windows(DONE.len())
            .position(|w| w == DONE)
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&seen.screen[..end]).trim_end(),
            tiles_term::detect::QUERIES,
            "{name}: the screen showed more than the questions while Tiles waited"
        );
    }
}

#[test]
fn every_way_that_starts_no_harness_says_the_keys_typed_during_its_wait_were_not_kept() {
    // `tiles run` with no harness to give them to, its own lines to the
    // file: a dry run, and a harness that is not there (`claude`: only the
    // fake `codex` is on the path).
    for (name, args) in [
        ("doctor-keys", DOCTOR),
        ("check-keys", "check > \"$REPORT\" 2>&1"),
        ("dry-run-keys", "run --dry-run codex 2> \"$REPORT\""),
        ("missing-keys", "run --terminal kitty claude 2> \"$REPORT\""),
    ] {
        let seen = session_of(
            name,
            args,
            Named::Kitty,
            &[
                (Duration::from_millis(100), b"l"),
                (Duration::from_secs(1), b"s"),
                (Duration::from_secs(2), KITTY_2X),
            ],
        );
        assert_eq!(echoed(name, &seen), None);
        assert!(
            seen.report
                .contains("tiles: the keys typed while Tiles asked the terminal were not kept; type them again"),
            "{name}: the report does not say the keys were not kept:\n{}",
            seen.report
        );
    }
}

#[cfg(feature = "compose")]
#[test]
fn a_harness_not_on_the_path_is_said_before_the_invisible_screen_asks_the_terminal_more() {
    // `claude` is not on the path. Keys typed during the first round are
    // lost and said to be; the second round, whose own wait would take any
    // typed next with nothing said, is never asked.
    let seen = session_in(
        "missing-composed",
        "run --terminal kitty claude 2> \"$REPORT\"",
        Named::Kitty,
        &[("TILES_COMPOSE", "1")],
        &[
            (Duration::from_millis(100), b"l"),
            (Duration::from_secs(1), KITTY_2X),
        ],
    );
    assert_eq!(echoed("missing-composed", &seen), None);
    assert!(
        seen.report.contains("cannot start claude: not found"),
        "no early error for the missing harness:\n{}",
        seen.report
    );
    assert!(
        seen.report.contains(
            "tiles: the keys typed while Tiles asked the terminal were not kept; type them again"
        ),
        "the report does not say the keys were not kept:\n{}",
        seen.report
    );
    let second = tiles_term::compose::facts::QUERIES.as_bytes();
    assert!(
        !has(&seen.screen, second),
        "the terminal was asked a second round for a harness that is not there: {:?}",
        String::from_utf8_lossy(&seen.screen)
    );
}
