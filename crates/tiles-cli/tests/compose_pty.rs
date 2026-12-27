//! The compositor prototype through a real pseudo-terminal: what reaches
//! the terminal is composed, and the terminal comes back on every exit.
#![cfg(feature = "compose")]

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
        .env("TILES_COMPOSE", "1")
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
fn a_failed_screen_is_handed_to_the_painter_and_the_harness_goes_on() {
    let dir = lab(
        "over",
        "printf '\\005'; sleep 1; printf '\\033[2J\\033[Hstill here'; sleep 1; exit 7",
    );
    let (out, code, _) = run_with(&dir, None, &[("TILES_COMPOSE_FAIL", "1")]);
    let out = text(&out);
    assert_eq!(code, Some(7), "the harness's own exit");
    let (_, after) = out
        .rsplit_once("\x1b[H\x1b[2J")
        .expect("the screen is cleared for the painter");
    assert!(after.contains("still here"), "{after:?}");
    assert!(after.contains("the invisible screen failed"), "{after:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The rows of `out` that placeholder cells of card row 0 were written on,
/// in order: each from the cursor position (`CUP`) it was written after.
fn card_row_zero_rows(out: &[u8]) -> Vec<u16> {
    let text = String::from_utf8_lossy(out);
    let mut rows = Vec::new();
    let mut at = None;
    let mut rest = text.as_ref();
    while let Some(i) = rest.find(['\x1b', '\u{10EEEE}']) {
        rest = &rest[i..];
        if let Some(seq) = rest.strip_prefix("\x1b[") {
            let end = seq
                .find(|c: char| c.is_ascii_alphabetic())
                .unwrap_or(seq.len());
            if seq[end..].starts_with('H') {
                at = seq[..end]
                    .split(';')
                    .next()
                    .and_then(|r| r.parse::<u16>().ok());
            }
            rest = &seq[end.min(seq.len())..];
        } else if let Some(after) = rest.strip_prefix('\u{10EEEE}') {
            if after.starts_with('\u{0305}')
                && let Some(row) = at.take()
            {
                rows.push(row);
            }
            rest = after;
        } else {
            rest = &rest[1..];
        }
    }
    rows
}

/// Starts `tiles run --terminal <terminal>` in a 40x120 pseudo-terminal on
/// a fake `codex` in `dir` that fails the invisible screen, prints 60 lines,
/// a reply and its card's block, then waits for file `go` and writes once
/// more; what it wrote so far, filled in as it writes.
fn handed_over(
    terminal: &str,
    dir: &Path,
    go: &Path,
) -> (
    pty_process::blocking::Pty,
    std::process::Child,
    std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
) {
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let fake = dir.join("bin/codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'codex-cli 0.163.0'; exit 0; }}\n\
             printf '\\005'; sleep 1\nseq 1 60\necho reply\n\
             '{TILES}' card '{}' | tr ',' '\\n' | grep -o '\\[tile:[^]]*\\]' | sort -u\n\
             echo done\n\
             i=0; while [ ! -e '{}' ] && [ $i -lt 400 ]; do sleep 0.05; i=$((i+1)); done\n\
             printf '\\033[?25h'; sleep 0.5\n",
            intent.display(),
            go.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", terminal, "codex"])
        .env("PATH", path)
        .env("HOME", dir)
        .env("TILES_COMPOSE", "1")
        .env("TILES_COMPOSE_FAIL", "1")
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
    let out = std::sync::Arc::new(std::sync::Mutex::new(early));
    let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
    let into = std::sync::Arc::clone(&out);
    std::thread::spawn(move || {
        let mut from = std::fs::File::from(reader);
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            into.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });
    (pty, child, out)
}

/// Waits until `seen` holds, or 20 s; whether it held.
fn waited(seen: &dyn Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !seen() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    seen()
}

/// Whether the session's size file in `cache` says the terminal has `rows`
/// rows: it is written as a resize is taken.
fn sized(cache: &Path, rows: u16) -> bool {
    std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("cols-"))
        .any(|e| std::fs::read_to_string(e.path()).is_ok_and(|s| s.ends_with(&format!(" {rows}"))))
}

/// A split opens below an inline harness on a full screen's last row, then
/// closes, after the invisible screen failed and the painter took over.
/// Told the terminal is Ghostty, which pulls rows back from its scrollback
/// as the screen grows with the cursor on its last row, the painter pulls
/// back the rows the split pushed off its top and draws the card where it
/// was before the split, at the harness's next write; in kitty, which
/// takes blank rows at the foot, it draws it where the split moved it.
#[test]
fn a_painter_handed_the_session_pulls_back_rows_in_ghostty_and_not_in_kitty() {
    for (terminal, pulls) in [("ghostty", true), ("kitty", false)] {
        let dir = std::env::temp_dir().join(format!(
            "tiles-compose-pull-{terminal}-{}",
            std::process::id()
        ));
        let go = dir.join("go");
        let (pty, mut child, out) = handed_over(terminal, &dir, &go);
        let drawn = || card_row_zero_rows(&out.lock().unwrap());
        assert!(
            waited(&|| !drawn().is_empty()),
            "{terminal}: the card is drawn"
        );
        // The card stands where the harness's last line left it once no
        // draw has come for half a second.
        let mut seen = drawn().len();
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let now = drawn().len();
            if now == seen {
                break;
            }
            seen = now;
        }
        let first = *drawn().last().unwrap();
        let cache = dir.join("cache");
        pty.resize(pty_process::Size::new(34, 120)).unwrap();
        assert!(waited(&|| sized(&cache, 34)), "{terminal}: the split");
        pty.resize(pty_process::Size::new(40, 120)).unwrap();
        assert!(waited(&|| sized(&cache, 40)), "{terminal}: the close");
        let n = drawn().len();
        std::fs::write(&go, "").unwrap();
        let _ = child.wait();
        std::thread::sleep(Duration::from_millis(200));
        let rows = drawn();
        assert!(
            rows.len() > n,
            "{terminal}: drawn again after the close: {rows:?}"
        );
        // The split pushed 6 rows off the top; Ghostty pulled them back.
        let expected = if pulls { first } else { first - 6 };
        assert_eq!(*rows.last().unwrap(), expected, "{terminal}: {rows:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
