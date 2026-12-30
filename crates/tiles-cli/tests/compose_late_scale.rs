//! A terminal on a 1x display whose cell size comes only after the MCP
//! server has started: the scale its answers prove reaches the server with
//! the cell, so its card is the one an answer in time draws (ADR-108,
//! ADR-140), unless the person set `TILES_SCALE`, and the scale is worked
//! out once.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// An agent that calls `tiles_chart` once the file `ask` is there and notes
/// the card's columns, as the cache keeps them, with its block's row count.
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
env = {**os.environ, **tiles.get("environment", {})}
server = subprocess.Popen(tiles["command"], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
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
card, rows = text.split("[tile:")[1].split(" ")[0], text.split("[tile:")[1].split("/")[1][:2]
cols = json.load(open(os.path.join(env["TILES_CACHE_DIR"], "cards", card + ".json")))["cols"]
with open(lab + "/notes", "a") as f:
    f.write("card %dx%s\n" % (cols, rows))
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

/// The first card's columns and rows, and the session's file for the server.
/// A single chart in this agent's conversation is held to 16 rows, so a
/// card drawn for another cell or scale shows in its columns.
struct Seen {
    cells: (u16, u16),
    noted: String,
}

/// What the session is run with beyond the terminal's answers.
#[derive(Clone, Copy, Default)]
struct With {
    /// The person's `TILES_SCALE`.
    scale: Option<&'static str>,
    /// Before the card, the font zoomed to twice its size: the window's
    /// cell, then the terminal's answer, 18 by 36 px.
    zoom: bool,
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
fn session(name: &str, answers: &[u8], with: With) -> Seen {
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
    let mut command = pty_process::blocking::Command::new(TILES);
    if let Some(scale) = with.scale {
        command = command.env("TILES_SCALE", scale);
    } else {
        command = command.env_remove("TILES_SCALE");
    }
    let mut child = command
        .args(["run", "--terminal", "kitty", "opencode"])
        .env("PATH", format!("{}:{path}", lab.0.join("bin").display()))
        .env("HOME", &lab.0)
        .env("LAB", &lab.0)
        .env("INTENT", intent)
        .env("TILES_CACHE_DIR", &cache)
        .env("TILES_UPDATE_CHECK", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TILES_CELL_PX")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    let early = asked::first_questions(&mut pty);
    pty.write_all(answers).unwrap();
    let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let shown = Arc::new(Mutex::new(early));
    let read = std::thread::spawn({
        let shown = Arc::clone(&shown);
        move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                shown.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        }
    });
    let asked = || {
        String::from_utf8_lossy(&shown.lock().unwrap())
            .matches("\x1b[16t")
            .count()
    };
    let notes = || std::fs::read_to_string(lab.0.join("notes")).unwrap_or_default();
    wait(name, "cell noted for the server", || {
        noted(&cache)
            .split_whitespace()
            .nth(2)
            .is_none_or(|c| c.contains('x'))
            && !noted(&cache).is_empty()
    });
    if with.zoom {
        let before = asked();
        pty.resize(pty_process::Size::new_with_pixel(42, 120, 2160, 1512))
            .unwrap();
        wait(name, "the cell asked after the zoom", || asked() > before);
        pty.write_all(b"\x1b[6;36;18t").unwrap();
        wait(name, "the zoomed cell noted", || {
            noted(&cache).split_whitespace().nth(2) == Some("18x36")
        });
    }
    let at_card = noted(&cache);
    std::fs::write(lab.0.join("ask"), "").unwrap();
    wait(name, "first card", || notes().contains("card "));
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let notes = notes();
    let cells = notes
        .lines()
        .find_map(|l| l.strip_prefix("card "))
        .and_then(|c| c.trim().split_once('x'))
        .and_then(|(cols, rows)| cols.parse().ok().zip(rows.parse().ok()))
        .unwrap_or((0, 0));
    Seen {
        cells,
        noted: at_card,
    }
}

/// In time: the cell with the first round, which the server is started with,
/// scale and all (ADR-108).
fn in_time() -> Vec<u8> {
    [KITTY_1X_HEAD, KITTY_1X_CELL, KITTY_1X_TAIL].concat()
}

/// Late: the first round without the cell, the cell only with the second.
fn late() -> Vec<u8> {
    [
        KITTY_1X_HEAD,
        KITTY_1X_TAIL,
        b"\x1b[?0u",
        KITTY_1X_CELL,
        b"\x1b[?62;c",
    ]
    .concat()
}

/// The two sessions, `in_time` and `late`'s, run side by side.
fn both(name: &str, with: With) -> [Seen; 2] {
    [("in-time", in_time()), ("late", late())]
        .map(|(how, answers)| {
            let name = format!("{name}-{how}");
            std::thread::spawn(move || session(&name, &answers, with))
        })
        .map(|s| s.join().unwrap())
}

#[test]
fn a_cell_answered_late_on_a_1x_display_draws_the_card_an_answer_in_time_draws() {
    let [in_time, late] = both("proved", With::default());
    assert!(
        in_time.cells.1 > 0 && late.cells.1 > 0,
        "{:?} {:?}",
        in_time.cells,
        late.cells
    );
    assert_eq!(
        late.cells, in_time.cells,
        "a 1x kitty whose cell came late drew {:?} cells (server told {:?}); its cell in time \
         drew {:?} (server told {:?})",
        late.cells, late.noted, in_time.cells, in_time.noted
    );
}

#[test]
fn a_cell_answered_late_keeps_the_scale_the_person_set() {
    // The person's 2 on a display the answers prove 1x: the server has it
    // from its start, and the late cell brings no scale to override it.
    let [in_time, late] = both(
        "set",
        With {
            scale: Some("2"),
            ..With::default()
        },
    );
    assert_eq!(
        late.noted.split_whitespace().count(),
        3,
        "a late cell told the server a scale over the person's TILES_SCALE: {:?}",
        late.noted
    );
    assert!(late.cells.1 > 0, "{:?}", late.cells);
    assert_eq!(
        late.cells, in_time.cells,
        "with TILES_SCALE=2 a kitty whose cell came late drew {:?} cells (server told {:?}); \
         its cell in time drew {:?} (server told {:?})",
        late.cells, late.noted, in_time.cells, in_time.noted
    );
}

#[test]
fn a_later_cell_keeps_the_scale_told_with_the_first_late_cell() {
    // The font zoomed to twice its size after the late cell: kitty still
    // answers the font size it started with, against which the new cell
    // would prove 2. The scale stays the one told first.
    let late = session(
        "zoom",
        &late(),
        With {
            zoom: true,
            ..With::default()
        },
    );
    assert_eq!(
        late.noted.split_whitespace().skip(2).collect::<Vec<_>>(),
        ["18x36", "1"],
        "server told {:?}",
        late.noted
    );
    assert!(late.cells.1 > 0, "{:?}", late.cells);
}
