//! A terminal's answer that arrives after the command that asked has
//! stopped reading stays queued on the terminal, and the next command finds
//! it there: iTerm2 just launched answered device attributes late on the
//! Mac pass of 14 December, and the next `tiles doctor` took that reply for
//! the end of its own answers, reported `kitty graphics no, sixel yes`
//! where iTerm2 does kitty graphics, and its own answers then reached the
//! screen as text. Input queued before Tiles asks is read first: the
//! answers in it are dropped, the keys in it kept (ADR-149).

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// iTerm2 3.7.9's answers to the first round, as the Mac pass's window
/// showed them echoed, its device attributes last.
const ITERM2: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[6;17;7t\
    \x1b]11;rgb:158e/193a/1e75\x1b\\\
    \x1bP0+r6B697474792D71756572792D6470695F78\x1b\\\
    \x1bP0+r6B697474792D71756572792D6F735F6E616D65\x1b\\\
    \x1bP0+r6B697474792D71756572792D666F6E745F73697A65\x1b\\\
    \x1b]1337;ReportCellSize=17.0;7.0;2.0\x1b\\\x1b[?64;1;2;4;6;17;18;21;22;52c";

/// iTerm2's device attributes reply alone: the one an earlier command
/// stopped reading before.
const ITERM2_DA1: &[u8] = b"\x1b[?64;1;2;4;6;17;18;21;22;52c";

/// kitty 0.32.2's answers in a weston output at `--scale=2`.
const KITTY_2X: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\
    \x1b]11;rgb:1010/1414/1818\x1b\\\
    \x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\
    \x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\
    \x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";

/// kitty's device attributes reply alone.
const KITTY_DA1: &[u8] = b"\x1b[?62;c";

/// A terminal Tiles cannot name that answers the cell size and background
/// and, last, device attributes with no sixel; and the same terminal's
/// device attributes as it answered an earlier command, with sixel.
const PLAIN_FIRST: &[u8] = b"\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\";
const PLAIN_DA1: &[u8] = b"\x1b[?62;22c";
const PLAIN_STALE_DA1: &[u8] = b"\x1b[?62;4c";

/// Pieces of the answers that are never Tiles' own text: the screen shows
/// them only when the terminal's answers are echoed back to it.
const ECHOED: [&[u8]; 9] = [
    b"Gi=31;OK",
    b"P>|",
    b";17;7t",
    b";36;18t",
    b";18;9t",
    b"rgb:",
    b"+r6",
    b"ReportCellSize=",
    b"[?6",
];

/// A fake `codex`, as in `late_answers.rs`: it takes its terminal raw half
/// a second after it starts, keeps every byte it reads in `"$READ"` and the
/// keys typed to it up to Enter in `"$KEYS"`.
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

/// What the shell prints once the commands have ended, and once its
/// terminal no longer echoes, so a byte written then waits unseen.
const DONE: &[u8] = b"tiles-done";
const QUIET: &[u8] = b"tiles-quiet";

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// When a write is made: once the screen shows `QUIET`, or once Tiles has
/// asked its questions the given number of times.
#[derive(Clone, Copy)]
enum When {
    Quiet,
    Asked(usize),
}

/// The terminal a session runs in.
#[derive(Clone, Copy)]
enum Term {
    Iterm2,
    Kitty,
    Unnamed,
    Screen,
    Linux,
    Apple,
}

/// What the screen showed, what Tiles wrote to `"$REPORT"`, and every byte
/// the harness read and the keys it was typed.
struct Seen {
    screen: Vec<u8>,
    report: String,
    read: Vec<u8>,
    keys: Option<String>,
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// The tail every first-round question list ends with, full or plain.
const QUESTIONS_END: &[u8] = b"\x1b]1337;ReportCellSize\x1b\\\x1b[c";

/// Where the `n`th time Tiles asked its questions ends on `screen`.
fn after_asked(screen: &[u8], n: usize) -> Option<usize> {
    let mut from = 0;
    for _ in 0..n {
        let at = screen[from..]
            .windows(QUESTIONS_END.len())
            .position(|w| w == QUESTIONS_END)?;
        from += at + QUESTIONS_END.len();
    }
    Some(from)
}

/// Runs `sh -c '<script>; echo tiles-done; sleep 2'` in a pseudo-terminal
/// of `term`, `"$TILES"` the binary, and makes each of `writes` once its
/// moment has come, a pause after it: the terminal's answers, late or on
/// time, or keys the person types.
fn session(name: &str, script: &str, term: Term, writes: &[(When, Duration, &[u8])]) -> Seen {
    let dir =
        std::env::temp_dir().join(format!("tiles-stale-answers-{name}-{}", std::process::id()));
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
    let mut command = pty_process::blocking::Command::new("/bin/sh")
        .args(["-c", &format!("{script}; echo tiles-done; sleep 2")])
        .env_clear()
        .env("TILES", TILES)
        .env("REPORT", &report)
        .env("FIRST", lab.0.join("first"))
        .env("READ", &read_by)
        .env("KEYS", &keys)
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", lab.0.join("bin").display()),
        )
        .env("HOME", &lab.0)
        .env("TILES_CACHE_DIR", lab.0.join("cache"))
        .env("TILES_UPDATE_CHECK", "off");
    command = match term {
        Term::Iterm2 => command
            .env("TERM", "xterm-256color")
            .env("TERM_PROGRAM", "iTerm.app"),
        Term::Kitty => command
            .env("TERM", "xterm-kitty")
            .env("KITTY_WINDOW_ID", "1"),
        Term::Unnamed => command.env("TERM", "xterm-256color"),
        Term::Screen => command.env("TERM", "screen").env("STY", "1.a"),
        Term::Linux => command.env("TERM", "linux"),
        Term::Apple => command
            .env("TERM", "xterm-256color")
            .env("TERM_PROGRAM", "Apple_Terminal"),
    };
    let mut child = command.spawn(pts).unwrap();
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
    let deadline = Instant::now() + Duration::from_secs(30);
    for (when, pause, bytes) in writes {
        loop {
            let s = screen.lock().unwrap();
            let come = match when {
                When::Quiet => has(&s, QUIET),
                When::Asked(n) => after_asked(&s, *n).is_some(),
            };
            drop(s);
            if come {
                break;
            }
            assert!(Instant::now() < deadline, "{name}: never came to a write");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(*pause);
        pty.write_all(bytes).unwrap();
    }
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let screen = screen.lock().unwrap().clone();
    assert!(has(&screen, DONE), "{name}: the session never ended");
    Seen {
        screen,
        report: std::fs::read_to_string(&report).unwrap_or_default(),
        read: std::fs::read(&read_by).unwrap_or_default(),
        keys: std::fs::read_to_string(&keys).ok(),
    }
}

/// What of the answers reached the screen after the `n`th time Tiles
/// asked, as a fault's words.
fn echoed_after(name: &str, seen: &Seen, n: usize) -> Option<String> {
    let from = after_asked(&seen.screen, n).expect("Tiles asked");
    let shown = &seen.screen[from..];
    let piece = ECHOED.iter().find(|p| has(shown, p))?;
    Some(format!(
        "{name}: the terminal's answers reached the screen as text ({:?}): {:?}",
        String::from_utf8_lossy(piece),
        String::from_utf8_lossy(shown)
    ))
}

/// The shell turns its terminal's echo off, says so, waits while the
/// stale reply is queued unseen, and turns echo back on before Tiles
/// starts: the reply waits on the terminal as the Mac pass's did.
fn planted(command: &str) -> String {
    format!("stty -echo; echo tiles-quiet; sleep 1; stty echo; \"$TILES\" {command}")
}

#[test]
fn a_device_attributes_reply_queued_before_the_questions_never_ends_the_answers() {
    let seen = session(
        "doctor",
        &planted("doctor > \"$REPORT\" 2>&1"),
        Term::Iterm2,
        &[
            (When::Quiet, Duration::from_millis(100), ITERM2_DA1),
            (When::Asked(1), Duration::from_millis(50), ITERM2),
        ],
    );
    assert_eq!(echoed_after("doctor", &seen, 1), None);
    for line in [
        "XTVERSION iTerm2 3.7.9",
        "kitty graphics yes",
        "sixel yes",
        "cell 7x17 px",
    ] {
        assert!(
            seen.report.contains(line),
            "doctor: no {line:?} in\n{}",
            seen.report
        );
    }
    // Only the stale reply was queued: no key, so nothing was lost.
    assert!(
        !seen.report.contains("were not kept"),
        "doctor: a stale reply was taken for keys:\n{}",
        seen.report
    );
}

#[test]
fn a_reply_after_the_wait_never_reaches_the_next_command() {
    // A terminal Tiles cannot name answers all but device attributes at
    // once and that 3.5 s on, past the 3 s it is waited for. The next
    // command, a second later, asks again: the stale reply, sixel yes, is
    // not its answer, and none of its own answers reaches the screen.
    let seen = session(
        "next",
        "\"$TILES\" doctor > \"$FIRST\" 2>&1; sleep 1; \"$TILES\" doctor > \"$REPORT\" 2>&1",
        Term::Unnamed,
        &[
            (When::Asked(1), Duration::from_millis(50), PLAIN_FIRST),
            (When::Asked(1), Duration::from_millis(3450), PLAIN_STALE_DA1),
            (When::Asked(2), Duration::from_millis(50), PLAIN_FIRST),
            (When::Asked(2), Duration::ZERO, PLAIN_DA1),
        ],
    );
    assert_eq!(echoed_after("next", &seen, 2), None);
    for line in ["sixel no", "cell 9x18 px", "dark background"] {
        assert!(
            seen.report.contains(line),
            "next: no {line:?} in\n{}",
            seen.report
        );
    }
}

#[test]
fn keys_queued_with_a_stale_reply_reach_the_agent_and_no_answer_does() {
    // The person typed `ab` and `c` ahead, a stale reply between them, and
    // Enter after Tiles asked: the agent reads the keys, in order, and
    // none of the answers, stale or its own.
    let mut queued = b"ab".to_vec();
    queued.extend_from_slice(KITTY_DA1);
    queued.push(b'c');
    let queued: &'static [u8] = queued.leak();
    let seen = session(
        "keys",
        &planted("run --terminal kitty codex"),
        Term::Kitty,
        &[
            (When::Quiet, Duration::from_millis(100), queued),
            (When::Asked(1), Duration::from_millis(50), KITTY_2X),
            (When::Asked(1), Duration::from_millis(1500), b"\r"),
        ],
    );
    assert_eq!(echoed_after("keys", &seen, 1), None);
    let piece = ECHOED.iter().find(|p| has(&seen.read, p));
    assert_eq!(
        piece,
        None,
        "keys: the terminal's answers reached the harness as keys: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
    assert_eq!(
        seen.keys.as_deref(),
        Some("abc"),
        "keys: the keys typed ahead did not all reach the agent, in order: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
}

#[test]
fn a_late_reply_sent_after_the_next_command_asked_never_ends_its_answers() {
    // The terminal answers in order: still owing an earlier command its
    // device attributes, it sends that reply first, once the next command
    // has asked, then that command's own answers. The Mac pass's window.
    let seen = session(
        "in-order",
        "\"$TILES\" doctor > \"$REPORT\" 2>&1",
        Term::Iterm2,
        &[
            (When::Asked(1), Duration::from_millis(50), ITERM2_DA1),
            (When::Asked(1), Duration::from_millis(20), ITERM2),
        ],
    );
    assert_eq!(echoed_after("in-order", &seen, 1), None);
    for line in [
        "XTVERSION iTerm2 3.7.9",
        "kitty graphics yes",
        "sixel yes",
        "cell 7x17 px",
    ] {
        assert!(
            seen.report.contains(line),
            "in-order: no {line:?} in\n{}",
            seen.report
        );
    }
}

#[test]
fn back_to_back_commands_each_read_their_own_answers() {
    // The first command's device attributes reply comes past its wait,
    // once the second has asked, ahead of the second's own answers.
    let seen = session(
        "back-to-back",
        "\"$TILES\" doctor > \"$FIRST\" 2>&1; \"$TILES\" doctor > \"$REPORT\" 2>&1",
        Term::Unnamed,
        &[
            (When::Asked(1), Duration::from_millis(50), PLAIN_FIRST),
            (When::Asked(2), Duration::from_millis(50), PLAIN_STALE_DA1),
            (When::Asked(2), Duration::from_millis(20), PLAIN_FIRST),
            (When::Asked(2), Duration::ZERO, PLAIN_DA1),
        ],
    );
    assert_eq!(echoed_after("back-to-back", &seen, 2), None);
    for line in ["sixel no", "cell 9x18 px", "dark background"] {
        assert!(
            seen.report.contains(line),
            "back-to-back: no {line:?} in\n{}",
            seen.report
        );
    }
}

#[test]
fn keys_typed_around_a_late_reply_after_the_questions_reach_the_agent() {
    // Typed while Tiles waits: `a` and `b` before the late reply, `c`
    // between it and this round's answers, then Enter once the agent runs.
    let mut sent = b"ab".to_vec();
    sent.extend_from_slice(b"\x1b[?62;4c");
    sent.push(b'c');
    sent.extend_from_slice(KITTY_2X);
    let sent: &'static [u8] = sent.leak();
    let seen = session(
        "keys-in-order",
        "\"$TILES\" run --terminal kitty codex",
        Term::Kitty,
        &[
            (When::Asked(1), Duration::from_millis(50), sent),
            (When::Asked(1), Duration::from_millis(1500), b"d\r"),
        ],
    );
    assert_eq!(echoed_after("keys-in-order", &seen, 1), None);
    let piece = ECHOED.iter().find(|p| has(&seen.read, p));
    assert_eq!(
        piece,
        None,
        "keys-in-order: the terminal's answers reached the harness as keys: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
    assert_eq!(
        seen.keys.as_deref(),
        Some("abcd"),
        "keys-in-order: the keys did not all reach the agent, in order: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
}

#[test]
fn a_whole_round_answered_after_its_wait_never_reaches_the_next_command() {
    // The terminal answers nothing within the first command's wait, then
    // all of it between the commands: the late answers wait on the
    // terminal, device attributes last, and none of them is the next
    // command's.
    let mut late = PLAIN_FIRST.to_vec();
    late.extend_from_slice(PLAIN_STALE_DA1);
    let late: &'static [u8] = late.leak();
    let seen = session(
        "whole-round",
        "\"$TILES\" doctor > \"$FIRST\" 2>&1; sleep 1; \"$TILES\" doctor > \"$REPORT\" 2>&1",
        Term::Unnamed,
        &[
            (When::Asked(1), Duration::from_millis(3500), late),
            (When::Asked(2), Duration::from_millis(50), PLAIN_FIRST),
            (When::Asked(2), Duration::ZERO, PLAIN_DA1),
        ],
    );
    assert_eq!(echoed_after("whole-round", &seen, 2), None);
    for line in ["sixel no", "cell 9x18 px", "dark background"] {
        assert!(
            seen.report.contains(line),
            "whole-round: no {line:?} in\n{}",
            seen.report
        );
    }
}

#[test]
fn a_cut_late_reply_before_the_questions_is_not_handed_to_the_agent() {
    // An earlier command's late device attributes reply cut by the end of
    // what the terminal held before Tiles asked: Session::query starts the
    // read of this round's answers with that cut piece, so its rest
    // completes the late reply (held and dropped) rather than reaching the
    // agent as keys.
    let mut rest = b"4c".to_vec();
    rest.extend_from_slice(KITTY_2X);
    let rest: &'static [u8] = rest.leak();
    let seen = session(
        "cut-session",
        &planted("run --terminal kitty codex"),
        Term::Kitty,
        &[
            (When::Quiet, Duration::from_millis(100), b"a\x1b[?62;"),
            (When::Asked(1), Duration::from_millis(50), rest),
            (When::Asked(1), Duration::from_millis(1500), b"b\r"),
        ],
    );
    assert_eq!(echoed_after("cut-session", &seen, 1), None);
    let piece = ECHOED.iter().find(|p| has(&seen.read, p));
    assert_eq!(
        piece,
        None,
        "cut-session: the terminal's answers reached the harness as keys: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
    assert_eq!(
        seen.keys.as_deref(),
        Some("ab"),
        "cut-session: the cut reply's rest reached the agent or a key was lost: {:?}",
        String::from_utf8_lossy(&seen.read)
    );
}

#[test]
fn a_cut_late_reply_on_dev_tty_is_not_taken_for_keys() {
    // Same cut late reply through Tty::query (/dev/tty, stdout redirected):
    // the rest completes the late reply and is dropped, so no stray bytes
    // are reported as keys that were not kept.
    let mut rest = b";4;6;17;18;21;22;52c".to_vec();
    rest.extend_from_slice(ITERM2);
    let rest: &'static [u8] = rest.leak();
    let seen = session(
        "cut-tty",
        &planted("doctor > \"$REPORT\" 2>&1"),
        Term::Iterm2,
        &[
            (When::Quiet, Duration::from_millis(100), b"\x1b[?64;1;2"),
            (When::Asked(1), Duration::from_millis(50), rest),
        ],
    );
    assert_eq!(echoed_after("cut-tty", &seen, 1), None);
    for line in [
        "XTVERSION iTerm2 3.7.9",
        "kitty graphics yes",
        "sixel yes",
        "cell 7x17 px",
    ] {
        assert!(
            seen.report.contains(line),
            "cut-tty: no {line:?} in\n{}",
            seen.report
        );
    }
    assert!(
        !seen.report.contains("were not kept"),
        "cut-tty: the cut reply's rest was taken for keys:\n{}",
        seen.report
    );
}

#[test]
fn gnu_screen_and_the_linux_console_skip_the_leading_da1_hold() {
    // GNU screen and the Linux console are recorded in detect::plain as
    // answering DA1 alone: a key sent straight after DA1 stays unread for the
    // next reader instead of being read during LEADING_GRACE, on both
    // Tty::query (doctor redirected) and Session::query (run --dry-run).
    for (name, term) in [("screen", Term::Screen), ("linux", Term::Linux)] {
        let seen = session(
            &format!("da1-alone-doctor-{name}"),
            "\"$TILES\" doctor > \"$REPORT\" 2>&1",
            term,
            &[(When::Asked(1), Duration::from_millis(20), b"\x1b[?6cZ")],
        );
        assert!(
            !seen.report.contains("were not kept"),
            "{name} doctor held DA1 and read the trailing key:\n{}",
            seen.report
        );
        let seen = session(
            &format!("da1-alone-run-{name}"),
            "\"$TILES\" run --dry-run codex 2> \"$REPORT\"",
            term,
            &[(When::Asked(1), Duration::from_millis(20), b"\x1b[?6cZ")],
        );
        assert!(
            !seen.report.contains("were not kept"),
            "{name} run held DA1 and read the trailing key:\n{}",
            seen.report
        );
    }
    // Terminal.app answers OSC 11 before DA1, so it is not on the DA1-alone
    // list and still holds a leading late DA1 reply.
    let seen = session(
        "apple-holds-late-da1",
        "\"$TILES\" doctor > \"$REPORT\" 2>&1",
        Term::Apple,
        &[
            (When::Asked(1), Duration::from_millis(20), b"\x1b[?1;2c"),
            (
                When::Asked(1),
                Duration::from_millis(20),
                b"\x1b]11;rgb:ffff/ffff/ffff\x1b\\\x1b[?1;2c",
            ),
        ],
    );
    assert_eq!(echoed_after("apple-holds-late-da1", &seen, 1), None);
    assert!(
        seen.report.contains("light background"),
        "apple-holds-late-da1: late DA1 ended the read:\n{}",
        seen.report
    );
}
