//! A terminal on a 1x display whose cell size comes only after the MCP
//! server has started: the scale its answers prove reaches the server with
//! the cell, so its card is the one an answer in time draws (ADR-108,
//! ADR-140).
#![cfg(feature = "compose")]

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// An agent that calls `tiles_chart` once the file `ask` is there and notes
/// the block's row count.
const AGENT: &str = r#"#!/usr/bin/env python3
import sys
if sys.argv[1:2] in (["--version"], ["--help"]):
    print("1.19.6")
    sys.exit()
import json, os, subprocess, termios, time, tty
lab = os.environ["LAB"]
old = termios.tcgetattr(0)
tty.setraw(0)
os.write(1, b"\x1b[?1049hAGENT-UP")
tiles = json.loads(os.environ["OPENCODE_CONFIG_CONTENT"])["mcp"]["tiles"]
server = subprocess.Popen(tiles["command"], env={**os.environ, **tiles.get("environment", {})}, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
def ask(n, method, params):
    server.stdin.write((json.dumps(dict(jsonrpc="2.0", id=n, method=method, params=params)) + "\n").encode())
    server.stdin.flush()
    while True:
        answer = json.loads(server.stdout.readline())
        if answer.get("id") == n:
            return answer
ask(1, "initialize", dict(protocolVersion="2025-06-18", capabilities={}, clientInfo=dict(name="opencode", version="1")))
while not os.path.exists(lab + "/ask"):
    time.sleep(0.02)
intent = json.load(open(os.environ["INTENT"]))
text = "".join(c.get("text", "") for c in ask(2, "tools/call", dict(name="tiles_chart", arguments=intent))["result"]["content"])
with open(lab + "/notes", "a") as f:
    f.write("card %s\n" % text.split("[tile:")[1].split("/")[1][:2])
termios.tcsetattr(0, termios.TCSADRAIN, old)
os.write(1, b"\x1b[?1049l")
"#;

/// kitty 0.32.2's first round under X11 at 96 dpi, a 1x display, as recorded
/// (ADR-108), up to its cell size.
const KITTY_1X_HEAD: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\";

/// Its cell size, 9 by 18 device px.
const KITTY_1X_CELL: &[u8] = b"\x1b[6;18;9t";

/// The rest of its first round: no dots per inch, its font size, 11 pt,
/// and the device attributes that end it.
const KITTY_1X_TAIL: &[u8] = b"\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\
    \x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\
    \x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c";

/// The longest any one event is waited for: a hung session, not a slow one.
const SAFETY: Duration = Duration::from_secs(60);

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The first card's rows, and the session's file for the server.
struct Seen {
    rows: u16,
    noted: String,
}

fn wait(name: &str, what: &str, done: impl Fn() -> bool) {
    let at = Instant::now();
    while !done() {
        assert!(at.elapsed() < SAFETY, "{name}: no {what} in {SAFETY:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The session's file for the server.
fn noted(cache: &Path) -> String {
    std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("cols-"))
        .and_then(|e| std::fs::read_to_string(e.path()).ok())
        .unwrap_or_default()
}

/// A kitty session on a 1x display, 120 by 42 cells of 9 by 18 px, whose
/// terminal answers `answers`, both rounds, at once.
fn session(name: &str, answers: &[u8]) -> Seen {
    let dir = std::env::temp_dir().join(format!("tiles-late-scale-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let agent = lab.0.join("bin/opencode");
    std::fs::write(&agent, AGENT).unwrap();
    std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new_with_pixel(42, 120, 1080, 756))
        .unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let cache = lab.0.join("cache");
    let mut child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "kitty", "opencode"])
        .env("PATH", format!("{}:{path}", lab.0.join("bin").display()))
        .env("HOME", &lab.0)
        .env("LAB", &lab.0)
        .env("INTENT", intent)
        .env("TILES_COMPOSE", "1")
        .env("TILES_CACHE_DIR", &cache)
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TILES_CELL_PX")
        .env_remove("TILES_SCALE")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    pty.write_all(answers).unwrap();
    let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let read = std::thread::spawn(move || {
        let mut buf = vec![0u8; 65536];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
    });
    let notes = || std::fs::read_to_string(lab.0.join("notes")).unwrap_or_default();
    wait(name, "cell noted for the server", || {
        noted(&cache)
            .split_whitespace()
            .nth(2)
            .is_none_or(|c| c.contains('x'))
            && !noted(&cache).is_empty()
    });
    let at_card = noted(&cache);
    std::fs::write(lab.0.join("ask"), "").unwrap();
    wait(name, "first card", || notes().contains("card "));
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let rows = notes()
        .lines()
        .find_map(|l| l.strip_prefix("card "))
        .and_then(|r| r.trim().parse().ok())
        .unwrap_or(0);
    Seen {
        rows,
        noted: at_card,
    }
}

#[test]
fn a_cell_answered_late_on_a_1x_display_draws_the_card_an_answer_in_time_draws() {
    // In time: the cell with the first round, which the server is started
    // with, scale and all (ADR-108).
    let in_time: Vec<u8> = [KITTY_1X_HEAD, KITTY_1X_CELL, KITTY_1X_TAIL].concat();
    // Late: the first round without it, the cell only with the second.
    let late: Vec<u8> = [
        KITTY_1X_HEAD,
        KITTY_1X_TAIL,
        b"\x1b[?0u",
        KITTY_1X_CELL,
        b"\x1b[?62;c",
    ]
    .concat();
    let [in_time, late] = [("in-time", in_time), ("late", late)]
        .map(|(name, answers)| std::thread::spawn(move || session(name, &answers)))
        .map(|s| s.join().unwrap());
    assert!(
        in_time.rows > 0 && late.rows > 0,
        "{} {}",
        in_time.rows,
        late.rows
    );
    assert_eq!(
        late.rows, in_time.rows,
        "a 1x kitty whose cell came late drew {} rows (server told {:?}); its cell in time drew {} \
         (server told {:?})",
        late.rows, late.noted, in_time.rows, in_time.noted
    );
}
