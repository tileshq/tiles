//! The compositor prototype through a real pseudo-terminal: what reaches
//! the terminal is composed, and the terminal comes back on every exit.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A fake `codex` that makes a card, sets modes and prints its block.
fn lab(name: &str, script: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-compose-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let fake = dir.join("bin/codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'codex-cli 0.163.0'; exit 0; }}\n\
             printf 'before\\n\\033[?1049h\\033[?1003h\\033[?2004h\\033[>1u\\033_Ga=d\\033\\\\'\n\
             '{TILES}' card '{}' | tr ',' '\\n' | grep -o '\\[tile:[^]]*\\]' | sort -u\n{script}\n",
            intent.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    dir
}

/// Runs it, writing SIGTERM to `tiles` after `term` when set; what it wrote,
/// its exit code and how long it took after the signal.
fn run(dir: &Path, term: Option<Duration>) -> (Vec<u8>, Option<i32>, Duration) {
    run_with(dir, term, &[])
}

/// [`run`] with more environment.
fn run_with(
    dir: &Path,
    term: Option<Duration>,
    env: &[(&str, &str)],
) -> (Vec<u8>, Option<i32>, Duration) {
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(50, 120)).unwrap();
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "kitty", "codex"])
        .env("PATH", path)
        .env("HOME", dir)
        .envs(env.iter().copied())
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
    let early = asked::first_questions(&mut pty);
    pty.write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
        .unwrap();
    let at = Instant::now();
    let pid = rustix::process::Pid::from_child(&child);
    if let Some(after) = term {
        std::thread::spawn(move || {
            std::thread::sleep(after);
            let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
        });
    }
    let mut out = early;
    let mut buf = vec![0u8; 65536];
    while at.elapsed() < Duration::from_secs(30) {
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
        }
    }
    let code = child.wait().unwrap().code();
    (
        out,
        code,
        at.elapsed().saturating_sub(term.unwrap_or_default()),
    )
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

#[test]
fn the_terminal_receives_the_card_and_none_of_the_harnesss_bytes() {
    let dir = lab("card", "sleep 1");
    let (out, code, _) = run(&dir, None);
    let out = text(&out);
    assert_eq!(code, Some(0));
    assert!(out.contains("U=1,i="), "the card is sent");
    assert!(out.contains('\u{10EEEE}'), "and drawn");
    assert!(!out.contains("[tile:"), "no token reaches the terminal");
    assert_eq!(out.matches("\x1b[?1049h").count(), 1, "one screen taken");
    assert_eq!(out.matches("\x1b[?1049l").count(), 1, "and given back");
    let (_, after) = out.split_once("\x1b[?1049l").unwrap();
    assert!(
        after.contains("before\r\n") && after.ends_with("\x1b[?7h\x1b[?2026l"),
        "the main screen's text stays, autowrap on, in the leave's update: {after:?}"
    );
    for mode in [
        "\x1b[?1003l",
        "\x1b[?2004l",
        "\x1b[<1u",
        "\x1b[?25h",
        "\x1b[?7h",
    ] {
        assert!(out.contains(mode), "{mode:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_killed_session_gives_the_terminal_back() {
    for (name, script, term) in [
        ("term", "sleep 20", Some(Duration::from_secs(3))),
        ("harness", "sleep 1; kill -9 $$", None),
    ] {
        let dir = lab(name, script);
        let (out, code, took) = run(&dir, term);
        let out = text(&out);
        assert_ne!(code, Some(0), "{name}");
        assert!(took < Duration::from_secs(12), "{name}: {took:?}");
        for part in ["\x1b[?1003l", "\x1b[?2004l", "\x1b[<1u", "\x1b[?1049l"] {
            assert!(out.contains(part), "{name}: {part:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_screen_that_gives_up_passes_the_session_through_and_says_so() {
    let dir = lab(
        "over",
        "printf '\\005'; sleep 1; printf '\\033[2J\\033[Hstill here'; sleep 1; exit 7",
    );
    let trace = dir.join("trace");
    let (out, code, _) = run_with(
        &dir,
        None,
        &[
            ("TILES_COMPOSE_FAIL", "1"),
            ("TILES_TRACE", trace.to_str().unwrap()),
        ],
    );
    let out = text(&out);
    assert_eq!(code, Some(7), "the harness's own exit");
    let written = std::fs::read_to_string(&trace).unwrap_or_default();
    assert!(
        written
            .lines()
            .any(|l| l == "compose: gave up, a test asked for it"),
        "{written:?}"
    );
    let (_, after) = out
        .rsplit_once("\x1b[H\x1b[2J")
        .expect("the screen is cleared for the harness");
    // The harness's own bytes, untouched.
    assert!(after.contains("\x1b[2J\x1b[Hstill here"), "{after:?}");
    assert!(
        after.contains("the invisible screen gave up (a test asked for it)"),
        "{after:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// After a give-up the harness's bytes reach the terminal untouched, so a
/// later chart's block would show as raw `[tile:` rows: the session's next
/// chart takes the text route instead, its result saying why (ADR-230).
/// What told the server goes with the session.
#[test]
fn a_chart_after_a_give_up_puts_no_token_on_the_screen() {
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let dir = lab(
        "over-card",
        &format!(
            "printf '\\005'; sleep 1\n'{TILES}' card '{}' | tr ',' '\\n' \
             | grep -o -e '\\[tile:[^]]*\\]' -e 'stopped drawing cards' | sort -u\n\
             printf 'chart made\\n'; sleep 1; exit 7",
            intent.display()
        ),
    );
    let (out, code, _) = run_with(&dir, None, &[("TILES_COMPOSE_FAIL", "1")]);
    let out = text(&out);
    assert_eq!(code, Some(7), "the harness's own exit");
    let (_, after) = out
        .rsplit_once("\x1b[H\x1b[2J")
        .expect("the screen is cleared for the harness");
    assert!(after.contains("chart made"), "{after:?}");
    assert!(!after.contains("[tile:"), "{after:?}");
    assert!(after.contains("stopped drawing cards"), "{after:?}");
    let left = std::fs::read_dir(dir.join("cache"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with("gave-up-"))
        .count();
    assert_eq!(left, 0, "the session's mark is removed as it ends");
    let _ = std::fs::remove_dir_all(&dir);
}
