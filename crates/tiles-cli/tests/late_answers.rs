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
if "MODES" in os.environ:
    open(os.environ["MODES"], "w").write("isig" if saved[3] & termios.ISIG else "kept")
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
/// questions Tiles ended, when the session's last line came, what the
/// test saw of the terminal's line settings ([`Polls`]) and when it wrote
/// each of its writes. `modes` is what the harness found its terminal set
/// to: `"isig"` as a terminal is, `"kept"` set to take kept keys.
struct Seen {
    screen: Vec<u8>,
    report: String,
    read: Vec<u8>,
    keys: Option<String>,
    modes: Option<String>,
    took: Option<Duration>,
    done: Option<Instant>,
    polls: Polls,
    wrote: Vec<Wrote>,
}

/// Each look at the terminal's line settings, from before Tiles starts
/// until the session ends: when, and whether the terminal was raw (no line
/// editing). Tiles holds the terminal raw from just before its questions
/// until its wait ends, then puts its line settings back: the first time it
/// is raw is Tiles' wait. A look 5 ms after the last unless this process is
/// held up: on a busy runner the test can stand still for seconds while
/// Tiles, another process, goes on (a 23 Dec macOS run saw a named terminal
/// waited for 5.7 s, PR 271's Intel release dry run 0.0 s, the test having
/// seen the questions only once Tiles had ended).
type Polls = Vec<(Instant, bool)>;

/// One of a session's writes to the terminal: how long after the questions
/// it was due, and when it began.
struct Wrote {
    due: Duration,
    began: Instant,
}

/// Tiles' first hold of the terminal raw, as far as the looks can tell: at
/// least from the first look that saw it raw to the last, at most from the
/// look before to the look after.
struct Held {
    least: Duration,
    /// `None`: the terminal was still raw at the last look.
    most: Option<Duration>,
    /// The last look before Tiles took it, and the first that saw it
    /// given back.
    before: Option<Instant>,
    back: Option<Instant>,
}

/// How many times a session the test could not see is run, at most: each
/// is a whole session, a second run on a runner that stood the test still
/// for seconds once.
const TRIES: usize = 3;

/// The longest the test may stand still between two looks at the terminal
/// and still be sure when Tiles ended.
const STILL: Duration = Duration::from_millis(500);

/// [`Held`] from `polls`. Where no look saw the terminal raw, Tiles held
/// it at most for the longest time between two looks.
fn held(polls: &[(Instant, bool)]) -> Held {
    let Some(first) = polls.iter().position(|(_, raw)| *raw) else {
        let most = polls
            .windows(2)
            .map(|w| w[1].0 - w[0].0)
            .max()
            .unwrap_or_default();
        return Held {
            least: Duration::ZERO,
            most: Some(most),
            before: None,
            back: None,
        };
    };
    let end = polls[first..]
        .iter()
        .position(|(_, raw)| !*raw)
        .map(|n| first + n);
    let last = end.map_or(polls.len() - 1, |e| e - 1);
    let before = first.checked_sub(1).map_or(polls[first].0, |b| polls[b].0);
    Held {
        least: polls[last].0 - polls[first].0,
        most: end.map(|e| polls[e].0 - before),
        before: Some(before),
        back: end.map(|e| polls[e].0),
    }
}

/// The longest the test stood still between two looks from `from` to `to`.
fn stood_still(polls: &[(Instant, bool)], from: Instant, to: Instant) -> Duration {
    polls
        .windows(2)
        .filter(|w| w[1].0 >= from && w[0].0 <= to)
        .map(|w| w[1].0 - w[0].0)
        .max()
        .unwrap_or_default()
}

/// How late after it was due a write may begin and still come while Tiles
/// waits: every write is due 6 s after the questions or sooner, and Tiles
/// waits 10 s for kitty, the terminal every session with writes runs in.
const LEEWAY: Duration = Duration::from_secs(2);

/// Whether each of the session's writes came as it was meant to, while
/// Tiles waited: began within [`LEEWAY`] of when it was due, counted from
/// the last look before Tiles took the terminal raw, just before its
/// questions; or after Tiles had let the terminal go sooner than the write
/// was due, which is Tiles' fault and the test's assertions say so.
/// Otherwise the test stood still past the moment and the session shows
/// nothing: why, as an error.
fn writes_in_time(seen: &Seen) -> Result<(), String> {
    let held = held(&seen.polls);
    for w in &seen.wrote {
        let late = held
            .before
            .map(|before| w.began.saturating_duration_since(before));
        let in_time = late.is_some_and(|late| late <= w.due + LEEWAY);
        let let_go_sooner = held.most.is_some_and(|most| most < w.due);
        if !in_time && !let_go_sooner {
            let late = late.map_or("an unseen time".to_string(), |l| {
                format!("{:.1} s", l.as_secs_f32())
            });
            return Err(format!(
                "a write due {:.1} s after the questions began {late} after Tiles took the \
                 terminal",
                w.due.as_secs_f32()
            ));
        }
    }
    Ok(())
}

/// Runs `session` until `sure` is sure of what the test saw, at most
/// [`TRIES`] times, saying why it ran it again.
fn surely(
    name: &str,
    session: impl Fn() -> Seen,
    sure: impl Fn(&Seen) -> Result<(), String>,
) -> Seen {
    let mut why = Vec::new();
    for _ in 0..TRIES {
        let seen = session();
        match sure(&seen) {
            Ok(()) => return seen,
            Err(e) => {
                eprintln!("{name}: run again: {e}");
                why.push(e);
            }
        }
    }
    panic!(
        "{name}: the test stood still on each of {TRIES} runs, so it saw nothing: {}",
        why.join("; ")
    );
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

/// Looks at the terminal `tty`'s line settings every 5 ms until `ended`
/// ([`Polls`]).
fn watch_raw(tty: std::os::fd::OwnedFd, ended: Arc<AtomicBool>) -> std::thread::JoinHandle<Polls> {
    std::thread::spawn(move || {
        let mut polls = Vec::new();
        loop {
            let over = ended.load(Ordering::SeqCst);
            let cooked = rustix::termios::tcgetattr(&tty)
                .is_ok_and(|t| t.local_modes.contains(rustix::termios::LocalModes::ICANON));
            polls.push((Instant::now(), !cooked));
            if over {
                return polls;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })
}

/// Reads what the terminal `reader` shows into `screen`, noting in `done`
/// when the session's last line came.
fn read_screen(
    mut reader: std::fs::File,
    screen: Arc<Mutex<Vec<u8>>>,
    done: Arc<Mutex<Option<Instant>>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut screen = screen.lock().unwrap();
            screen.extend_from_slice(&buf[..n]);
            let mut done = done.lock().unwrap();
            if done.is_none() && has(&screen, DONE) {
                *done = Some(Instant::now());
            }
        }
    })
}

/// [`session_of`] with each of `env` set in the session too, run again
/// where the test stood still past a write's moment ([`writes_in_time`]).
fn session_in(
    name: &str,
    args: &str,
    terminal: Named,
    env: &[(&str, &str)],
    writes: &[(Duration, &'static [u8])],
) -> Seen {
    surely(
        name,
        || session_once(name, args, terminal, env, writes),
        writes_in_time,
    )
}

/// One run of [`session_in`].
fn session_once(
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
    let modes = lab.0.join("modes");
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
        .env("MODES", &modes)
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
    let ended = Arc::new(AtomicBool::new(false));
    let polls = watch_raw(
        pty.as_fd().try_clone_to_owned().unwrap(),
        Arc::clone(&ended),
    );
    let mut child = command.spawn(pts).unwrap();
    let screen = Arc::new(Mutex::new(Vec::new()));
    let done = Arc::new(Mutex::new(None));
    let reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let read = read_screen(reader, Arc::clone(&screen), Arc::clone(&done));
    let questions = questions_of(args, terminal, env);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !has(&screen.lock().unwrap(), questions) {
        assert!(Instant::now() < deadline, "{name}: Tiles asked nothing");
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = Instant::now();
    let mut wrote = Vec::new();
    for (at, bytes) in writes {
        std::thread::sleep(at.saturating_sub(asked.elapsed()));
        wrote.push(Wrote {
            due: *at,
            began: Instant::now(),
        });
        pty.write_all(bytes).unwrap();
    }
    child.wait().unwrap();
    ended.store(true, Ordering::SeqCst);
    let polls = polls.join().unwrap();
    drop(pty);
    read.join().unwrap();
    let screen = screen.lock().unwrap().clone();
    let done = *done.lock().unwrap();
    Seen {
        screen,
        report: std::fs::read_to_string(&report).unwrap_or_default(),
        read: std::fs::read(&read_by).unwrap_or_default(),
        keys: std::fs::read_to_string(&keys).ok(),
        modes: std::fs::read_to_string(&modes).ok(),
        took: done.map(|at| at - asked),
        done,
        polls,
        wrote,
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
    // The wait alone is timed: how long Tiles holds the terminal raw, from
    // just before its questions until it gives the terminal its line
    // settings back. What `tiles check` does after it (asking each harness
    // on the path for its version: the fake `codex`, a Python start) is not:
    // timed to `tiles-done` instead, every run on a loaded Mac (load 16 to
    // 21) came to 13.2 to 13.3 s, past the ceiling. The bounds are for the
    // wait alone: up to 3 s past it for Tiles woken late on a busy host.
    let bounds = [
        ("a named terminal", "silent-kitty", Named::Kitty, 9.5, 13.0),
        (
            "a terminal Tiles cannot name",
            "silent",
            Named::Unnamed,
            2.5,
            6.0,
        ),
    ];
    let runs: Vec<_> = bounds
        .into_iter()
        .map(|(name, lab, terminal, least, most)| {
            let run = std::thread::spawn(move || {
                surely(
                    lab,
                    || session_of(lab, check, terminal, &[]),
                    |seen| sure_of_wait(seen, least, most),
                )
            });
            (name, run, least, most)
        })
        .collect();
    for (name, run, least, most) in runs {
        let seen = run.join().unwrap();
        let held = held(&seen.polls);
        let took = seen.took.expect("Tiles never ended").as_secs_f32();
        let at_most = held
            .most
            .unwrap_or_else(|| panic!("{name}: Tiles never gave the terminal back"))
            .as_secs_f32();
        let at_least = held.least.as_secs_f32();
        assert!(
            least <= at_least && at_most < most,
            "{name} that never answers was held raw {at_least:.1} to {at_most:.1} s, not \
             {least} to {most} (Tiles ended {took:.1} s after its questions)"
        );
        // What follows the wait (each harness's version, the report) stays
        // bounded, loosely, so a stall there still fails: it took 3.2 s on a
        // Mac at load 16 to 21, and 0.05 to 1.4 s on Linux at load 21 to 23.
        let after = after_wait(&seen).as_secs_f32();
        assert!(
            after < AFTER.as_secs_f32(),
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

/// How long after its wait `tiles check` may take to end.
const AFTER: Duration = Duration::from_secs(8);

/// From the first look that saw the terminal given back to the session's
/// last line.
fn after_wait(seen: &Seen) -> Duration {
    match (held(&seen.polls).back, seen.done) {
        (Some(back), Some(done)) => done.saturating_duration_since(back),
        _ => Duration::ZERO,
    }
}

/// Whether the test saw enough of a session's wait to say it was or was
/// not `least` to `most` seconds long, and Tiles ended within [`AFTER`] of
/// it: sure where the looks bound the hold within the bounds, or outside
/// them however long the test stood still, and where Tiles ended in time or
/// the test did not stand still meanwhile. Else why not, as an error.
fn sure_of_wait(seen: &Seen, least: f32, most: f32) -> Result<(), String> {
    let held = held(&seen.polls);
    let at_least = held.least.as_secs_f32();
    let at_most = held.most.map_or(f32::INFINITY, |m| m.as_secs_f32());
    let inside = least <= at_least && at_most < most;
    // Never given back is sure: Tiles ended with the terminal raw.
    let outside = held.most.is_none() || at_most < least || most <= at_least;
    if !inside && !outside {
        return Err(format!(
            "Tiles held the terminal raw {at_least:.1} to {at_most:.1} s, as far as the test \
             saw between its looks"
        ));
    }
    let after = after_wait(seen);
    if let (Some(back), Some(done)) = (held.back, seen.done) {
        let still = stood_still(&seen.polls, back, done);
        if after >= AFTER && still > STILL {
            return Err(format!(
                "Tiles ended {:.1} s after its wait, while the test stood still {:.1} s",
                after.as_secs_f32(),
                still.as_secs_f32()
            ));
        }
    }
    Ok(())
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

/// The start of a device attributes answer, the last answer Tiles
/// waits for: cut, its rest never sent, it ends a terminal's wait.
const CUT: &[u8] = b"\x1b[?62;";

#[test]
fn a_cut_answer_alone_at_the_end_of_the_wait_is_no_key_typed() {
    // A terminal Tiles cannot name sends only the start of an answer and
    // nothing more, so the 3 s wait ends inside it; no way says keys were
    // not kept, while `tiles run` sets the harness's terminal to take the kept bytes the composed screen's input sends it, so none is echoed.
    for (name, args) in [
        ("cut-doctor", DOCTOR),
        ("cut-check", "check > \"$REPORT\" 2>&1"),
        ("cut-dry-run", "run --dry-run codex 2> \"$REPORT\""),
        ("cut-missing", "run claude 2> \"$REPORT\""),
        ("cut-run", "run codex 2> \"$REPORT\""),
    ] {
        let seen = session_of(
            name,
            args,
            Named::Unnamed,
            &[(Duration::from_millis(100), CUT)],
        );
        assert!(
            !seen.report.contains("were not kept"),
            "{name}: the report says keys were not kept:\n{}",
            seen.report
        );
        if name == "cut-run" {
            assert_eq!(
                seen.modes.as_deref(),
                Some("kept"),
                "cut-run: the harness's terminal was not set to take the kept bytes"
            );
            // The cut answer reaches the agent, its rest never sent
            // (ADR-109).
            assert_eq!(
                seen.read,
                CUT,
                "cut-run: the harness read {:?}",
                String::from_utf8_lossy(&seen.read)
            );
            assert!(
                !has(&seen.screen, b"?62;"),
                "cut-run: the harness's terminal echoed the cut answer: {:?}",
                String::from_utf8_lossy(&seen.screen)
            );
        }
    }
}

#[test]
fn keys_typed_before_a_cut_answer_are_still_kept_and_said_lost() {
    // The same, with a key typed before the cut answer.
    for (name, args) in [
        ("keys-cut-doctor", DOCTOR),
        ("keys-cut-check", "check > \"$REPORT\" 2>&1"),
        ("keys-cut-dry-run", "run --dry-run codex 2> \"$REPORT\""),
        ("keys-cut-missing", "run claude 2> \"$REPORT\""),
        ("keys-cut-run", "run codex 2> \"$REPORT\""),
    ] {
        let seen = session_of(
            name,
            args,
            Named::Unnamed,
            &[
                (Duration::from_millis(100), b"l"),
                (Duration::from_millis(300), CUT),
            ],
        );
        if name == "keys-cut-run" {
            assert_eq!(
                seen.modes.as_deref(),
                Some("kept"),
                "the harness's terminal was not set to take the kept key"
            );
            assert!(
                seen.read.contains(&b'l'),
                "{name}: the key typed before the cut answer did not reach the harness: {:?}",
                seen.read
            );
        } else {
            assert!(
                seen.report.contains(
                    "tiles: the keys typed while Tiles asked the terminal were not kept; type them again"
                ),
                "{name}: the report does not say the keys were not kept:\n{}",
                seen.report
            );
        }
    }
}

#[test]
fn an_escape_typed_before_the_answers_is_kept_and_said_lost() {
    // An Escape pressed while Tiles waits, the terminal's answers
    // after it: not the last byte of the wait, so a key, not an
    // answer cut by its end.
    for (name, args) in [
        ("esc-doctor", DOCTOR),
        ("esc-check", "check > \"$REPORT\" 2>&1"),
        ("esc-dry-run", "run --dry-run codex 2> \"$REPORT\""),
        ("esc-missing", "run --terminal kitty claude 2> \"$REPORT\""),
        ("esc-run", "run codex 2> \"$REPORT\""),
    ] {
        let seen = session_of(
            name,
            args,
            Named::Kitty,
            &[
                (Duration::from_millis(100), b"\x1b"),
                (Duration::from_secs(1), KITTY_2X),
            ],
        );
        assert_eq!(echoed(name, &seen), None);
        if name == "esc-run" {
            assert_eq!(
                seen.modes.as_deref(),
                Some("kept"),
                "esc-run: the harness's terminal was not set to take the kept Escape"
            );
            assert!(
                seen.read.contains(&0x1b),
                "esc-run: the Escape did not reach the harness: {:?}",
                seen.read
            );
            assert_eq!(typed_in(name, &seen), None);
            assert!(
                !has(&seen.screen, b"^["),
                "esc-run: the harness's terminal echoed the Escape: {:?}",
                String::from_utf8_lossy(&seen.screen)
            );
        } else {
            assert!(
                seen.report.contains(
                    "tiles: the keys typed while Tiles asked the terminal were not kept; type them again"
                ),
                "{name}: the report does not say the Escape was not kept:\n{}",
                seen.report
            );
        }
    }
}

#[test]
fn an_escape_pressed_last_as_the_wait_ends_reaches_the_agent() {
    // A terminal Tiles cannot name sends nothing; the person presses
    // Escape and the 3 s wait ends with it. `tiles run` gives it to the
    // agent, not echoed; it may be a cut answer, so `tiles doctor` does
    // not say it was lost (ADR-109).
    for (name, args) in [
        ("esc-last-run", "run codex 2> \"$REPORT\""),
        ("esc-last-doctor", DOCTOR),
    ] {
        let seen = session_of(
            name,
            args,
            Named::Unnamed,
            &[(Duration::from_millis(100), b"\x1b")],
        );
        if name == "esc-last-run" {
            assert_eq!(
                seen.read,
                b"\x1b",
                "esc-last-run: the harness read {:?}",
                String::from_utf8_lossy(&seen.read)
            );
            assert_eq!(
                seen.modes.as_deref(),
                Some("kept"),
                "esc-last-run: the harness's terminal was not set to take the kept Escape"
            );
            assert!(
                !has(&seen.screen, b"^["),
                "esc-last-run: the harness's terminal echoed the Escape: {:?}",
                String::from_utf8_lossy(&seen.screen)
            );
        } else {
            assert!(
                !seen.report.contains("were not kept"),
                "esc-last-doctor: the report says keys were not kept:\n{}",
                seen.report
            );
        }
    }
}

#[test]
fn a_harness_not_on_the_path_is_said_before_the_invisible_screen_asks_the_terminal_more() {
    // `claude` is not on the path. Keys typed during the first round are
    // lost and said to be; the second round, whose own wait would take any
    // typed next with nothing said, is never asked.
    let seen = session_in(
        "missing-composed",
        "run --terminal kitty claude 2> \"$REPORT\"",
        Named::Kitty,
        &[],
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
