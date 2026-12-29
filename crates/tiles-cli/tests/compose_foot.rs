//! `tiles run` composed on foot, through a real pseudo-terminal that
//! answers as foot does: every picture is a sixel, made on a thread of its
//! own (ADR-144), and each step of a card's entrance is one.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// foot's answers: the page's colour and device attributes with sixel, to
/// the first round of questions and to the second.
const ANSWERS: &[u8] = b"\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;4;22c\
\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;4;22c";

/// Longest the test waits for what it waits for: pictures are made by a
/// debug build, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(30);

/// What the fake agent writes as it scrolls, under the scrolled block.
const SCROLLED: &[u8] = b"scrolled-on-by-the-agent";

/// A fake `codex` that, once the file `go` is there, makes a card and
/// prints its block, short rows included, in the card's order; once
/// `scroll` is there it scrolls half the block off the screen's top and
/// writes [`SCROLLED`] in the same write, and once `end` is there it ends.
fn lab(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-foot-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let fake = dir.join("bin/codex");
    std::fs::write(
        &fake,
        format!(
            "#!/bin/sh\n[ \"$1\" = --version ] && {{ echo 'codex-cli 0.163.0'; exit 0; }}\n\
             printf '\\033[?1049h'\n\
             while [ ! -e '{go}' ]; do sleep 0.05; done\n\
             B=$('{TILES}' card '{intent}' | tr ',' '\\n' | grep -oE '\\[t(ile:[^]]*|[0-9][0-9])\\]' | awk '!seen[$0]++')\n\
             printf '%s\\n' \"$B\"\n\
             while [ ! -e '{scroll}' ]; do sleep 0.05; done\n\
             printf '\\033[40;1H'\n\
             n=$(($(printf '%s\\n' \"$B\" | wc -l) / 2)); s=''; while [ $n -gt 0 ]; do s=\"$s\\n\"; n=$((n - 1)); done\n\
             printf \"${{s}}{scrolled}\"\n\
             while [ ! -e '{end}' ]; do sleep 0.05; done\n",
            intent = intent.display(),
            go = dir.join("go").display(),
            scroll = dir.join("scroll").display(),
            end = dir.join("end").display(),
            scrolled = String::from_utf8_lossy(SCROLLED),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    dir
}

/// Each different sixel picture sent, whole, in the order first sent.
fn sixels(out: &[u8]) -> Vec<&[u8]> {
    let mut found: Vec<&[u8]> = Vec::new();
    let mut at = 0;
    while let Some(start) = find(out, at, b"\x1bP0;1;0q") {
        let Some(end) = find(out, start, b"\x1b\\") else {
            break;
        };
        if !found.contains(&&out[start..end]) {
            found.push(&out[start..end]);
        }
        at = end;
    }
    found
}

/// Each synchronized update that begins at `from` or after: where it
/// begins, and its bytes.
fn updates(out: &[u8], from: usize) -> Vec<(usize, &[u8])> {
    let mut found = Vec::new();
    let mut at = from;
    while let Some(start) = find(out, at, b"\x1b[?2026h") {
        let Some(end) = find(out, start, b"\x1b[?2026l") else {
            break;
        };
        found.push((start, &out[start..end]));
        at = end;
    }
    found
}

/// Whether the first synchronized update from `from` on to carry `text`
/// holds no sixel, and the first sixel from `from` on comes after it.
fn text_first(out: &[u8], from: usize, text: &[u8]) -> bool {
    let Some((at, update)) = updates(out, from)
        .into_iter()
        .find(|(_, update)| find(update, 0, text).is_some())
    else {
        return false;
    };
    find(update, 0, b"\x1bP").is_none()
        && find(out, from, b"\x1bP0;1;0q").is_some_and(|picture| picture > at)
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// The entrance's frame count, as the session's trace names it.
fn frames(trace: &str) -> Option<usize> {
    trace.lines().find_map(|l| {
        l.strip_prefix("compose: entrance ")?
            .split_once(" frames")?
            .0
            .parse()
            .ok()
    })
}

/// Every step of a card's entrance reaches foot, each a picture of its own:
/// engine frames 1 to the last but one, then the settled card. Each is made
/// on the maker's thread, which is given the next picture once it handed
/// the last one back. Scrolled half off the screen, the card is cut anew:
/// its picture is owed, and the terminal gets the agent's text first, in an
/// update with no picture, and the cut card's picture after (ADR-144).
#[test]
fn on_foot_every_picture_is_made_away_from_the_loop_and_none_held_text() {
    let dir = lab("steps");
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(40, 120)).unwrap();
    let path = format!(
        "{}:{}",
        dir.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let trace = dir.join("trace.txt");
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "foot", "codex"])
        .env("PATH", path)
        .env("HOME", &dir)
        .env("TILES_MOTION", "on")
        .env("TILES_TRACE", &trace)
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CELL_PX", "10x20")
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "foot")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let early = asked::first_questions(&mut pty);
    pty.write_all(ANSWERS).unwrap();
    let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
    let (chunks, read) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut file = std::fs::File::from(reader);
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = file.read(&mut buf) {
            if n == 0 || chunks.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut out = early;
    // Reads until `done` holds of what reached the terminal, or PATIENCE.
    let until = |out: &mut Vec<u8>, done: &dyn Fn(&[u8]) -> bool| {
        let at = Instant::now();
        while !done(out) && at.elapsed() < PATIENCE {
            if let Ok(chunk) = read.recv_timeout(Duration::from_millis(100)) {
                out.extend(chunk);
            }
        }
        done(out)
    };
    let entrance = |out: &[u8]| {
        let n = frames(&std::fs::read_to_string(&trace).unwrap_or_default());
        n.is_some_and(|n| sixels(out).len() >= n - 1)
    };
    // The card comes once Tiles composes the screen: one on screen at its
    // first frame is an old one, shown settled.
    let composing = until(&mut out, &|out: &[u8]| {
        find(out, 0, b"\x1b[?2026h").is_some()
    });
    std::fs::write(dir.join("go"), b"").unwrap();
    let whole = composing && until(&mut out, &entrance);
    let before = sixels(&out).len();
    let scrolled = out.len();
    std::fs::write(dir.join("scroll"), b"").unwrap();
    let cut = whole && until(&mut out, &|out: &[u8]| sixels(out).len() > before);
    std::fs::write(dir.join("end"), b"").unwrap();
    if !cut {
        let _ = rustix::process::kill_process(
            rustix::process::Pid::from_child(&child),
            rustix::process::Signal::TERM,
        );
    }
    // To the end of the session.
    while let Ok(chunk) = read.recv_timeout(PATIENCE) {
        out.extend(chunk);
    }
    let code = child.wait().unwrap().code();
    std::fs::write(dir.join("out.bin"), &out).unwrap();
    let trace = std::fs::read_to_string(&trace).unwrap_or_default();
    let n = frames(&trace).unwrap_or_else(|| panic!("an entrance in the trace: {trace}"));
    assert!(trace.contains("drawn by the sixel sink"), "{trace}");
    assert!(
        n > 3 && whole,
        "{} different pictures for an entrance of {n} frames",
        sixels(&out).len()
    );
    assert!(cut, "no picture of the card cut anew: {trace}");
    assert!(
        text_first(&out, scrolled, SCROLLED),
        "the agent's text did not reach the terminal first, alone: {trace}"
    );
    assert!(
        trace.contains("picture: owed, the frame's text went first"),
        "the cut card's picture was made in its frame: {trace}"
    );
    assert_eq!(code, Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}
