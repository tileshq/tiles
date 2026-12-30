//! A terminal that answers `CSI 16 t` in points, as iTerm2 does on a Retina
//! display, while its window reports device pixels: every card is drawn for
//! the device pixels, the same rows as in a terminal that answers them,
//! whether the answer comes with the first round, late, or after the font
//! changed.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// An agent that calls `chart` once each of the files `c1`, `c2` and
/// `c3` is there, noting each card's columns, as the cache keeps them, and
/// its block's rows (or that it was refused), and reads everything typed at
/// it.
const AGENT: &str = r#"#!/usr/bin/env python3
import sys
if sys.argv[1:2] in (["--version"], ["--help"]):
    print("1.19.6")
    sys.exit()
import json, os, select, subprocess, termios, time, tty
lab = os.environ["LAB"]
def note(line):
    with open(lab + "/notes", "a") as f:
        f.write(line + "\n")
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
def chart(n):
    intent = json.load(open(os.environ["INTENT"]))
    intent["title"] += " %d" % n
    text = "".join(c.get("text", "") for c in ask(n + 1, "tools/call", dict(name="chart", arguments=intent))["result"]["content"])
    cells = "refused"
    if "[tile:" in text:
        card, rows = text.split("[tile:")[1].split(" ")[0], text.split("[tile:")[1].split("/")[1].split("]")[0]
        cols = json.load(open(os.path.join(env["TILES_CACHE_DIR"], "cards", card + ".json")))["cols"]
        cells = "%dx%s" % (cols, rows)
    note("card %d %s" % (n, cells))
def typed(until, limit):
    end = time.time() + limit
    while time.time() < end and not until():
        if select.select([0], [], [], 0.02)[0]:
            os.read(0, 4096)
for n in (1, 2, 3):
    typed(lambda: os.path.exists(lab + "/c%d" % n), 120)
    chart(n)
termios.tcsetattr(0, termios.TCSADRAIN, old)
os.write(1, b"\x1b[?1049l")
"#;

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// How the terminal answers `CSI 16 t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    /// In points, as live iTerm2 3.7.9 on a Retina Mac.
    Points,
    /// In device pixels, as kitty and Ghostty.
    Pixels,
}

/// When the terminal answers `CSI 16 t` first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// In the first round, before its device attributes.
    First,
    /// Once the first card is made.
    Late,
}

/// The longest any one event is waited for: a hung session, not a slow one.
const SAFETY: Duration = Duration::from_secs(60);

/// The window at the start, 40 rows of 120 cells of 14 by 26 device px, and
/// after the font changed, 32 rows of 105 cells of 16 by 32: the window as
/// live iTerm2 reported it on the Mac, then at a larger font.
const START: (u16, u16, u16, u16) = (40, 120, 1680, 1040);
const FONT: (u16, u16, u16, u16) = (32, 105, 1680, 1024);

/// The terminal's answer for a cell of `(w, h)` device px.
fn answer(unit: Unit, (w, h): (u16, u16)) -> Vec<u8> {
    let (w, h) = match unit {
        Unit::Points => (w / 2, h / 2),
        Unit::Pixels => (w, h),
    };
    format!("\x1b[6;{h};{w}t").into_bytes()
}

/// Waits until `done`, or fails the session after [`SAFETY`].
fn wait(what: &str, done: impl Fn() -> bool) {
    let at = Instant::now();
    while !done() {
        assert!(at.elapsed() < SAFETY, "no {what} in {SAFETY:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The cell the session's file tells the server, if any.
fn told(cache: &Path) -> Option<String> {
    std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("cols-"))
        .find_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            text.split_whitespace()
                .nth(2)
                .filter(|c| c.contains('x'))
                .map(str::to_string)
        })
}

/// Each card's columns and rows ("refused" when it was) and the cells the
/// server was told, in order. A single chart in this agent's conversation is
/// held to 16 rows, so a card drawn for another cell shows in its columns.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    cards: [String; 3],
    told: Vec<String>,
}

/// `tiles run` of the agent in `lab`, in a pty of the window [`START`],
/// named iTerm2.
fn spawn(lab: &Path, intent: &Path) -> (pty_process::blocking::Pty, std::process::Child) {
    let (pty, pts) = pty_process::blocking::open().unwrap();
    let (rows, cols, x, y) = START;
    pty.resize(pty_process::Size::new_with_pixel(rows, cols, x, y))
        .unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let child = pty_process::blocking::Command::new(TILES)
        .args(["run", "--terminal", "iterm2", "opencode"])
        .env("PATH", format!("{}:{path}", lab.join("bin").display()))
        .env("HOME", lab)
        .env("LAB", lab)
        .env("INTENT", intent)
        .env("TILES_CACHE_DIR", lab.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TERM", "xterm-256color")
        .env_remove("TILES_CELL_PX")
        .env_remove("TILES_SCALE")
        .env_remove("TERM_PROGRAM")
        .env_remove("ITERM_SESSION_ID")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    (pty, child)
}

/// A session in a window of device pixels whose terminal answers in `unit`,
/// first `when`.
fn session(unit: Unit, when: When) -> Seen {
    let dir = std::env::temp_dir().join(format!(
        "tiles-points-{unit:?}-{when:?}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let agent = lab.0.join("bin/opencode");
    std::fs::write(&agent, AGENT).unwrap();
    std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let (mut pty, mut child) = spawn(&lab.0, &intent);
    let cache = lab.0.join("cache");
    let mut first = b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\".to_vec();
    if when == When::First {
        first.extend(answer(unit, (14, 26)));
    }
    // The first round's device attributes, then the second round's answers.
    first.extend_from_slice(b"\x1b[?62;4c\x1b[?0u\x1b[?62;4c");
    let early = asked::first_questions(&mut pty);
    pty.write_all(&first).unwrap();
    let out = Arc::new(Mutex::new(early));
    let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
    let read = {
        let out = Arc::clone(&out);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                out.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        })
    };
    let notes = || std::fs::read_to_string(lab.0.join("notes")).unwrap_or_default();
    let asked = || {
        String::from_utf8_lossy(&out.lock().unwrap())
            .matches("\x1b[16t")
            .count()
    };
    let mut seen_told = Vec::new();
    let card = |n: u8| {
        std::fs::write(lab.0.join(format!("c{n}")), "").unwrap();
        wait(&format!("card {n}"), || {
            notes().contains(&format!("card {n} "))
        });
    };
    wait("agent", || {
        String::from_utf8_lossy(&out.lock().unwrap()).contains("AGENT-UP")
    });
    card(1);
    if when == When::Late {
        pty.write_all(&answer(unit, (14, 26))).unwrap();
        wait("late cell told", || told(&cache).is_some());
    }
    seen_told.extend(told(&cache));
    card(2);
    // Another font: the window's cell changes and Tiles asks again.
    let before = (asked(), told(&cache));
    let (rows, cols, x, y) = FONT;
    pty.resize(pty_process::Size::new_with_pixel(rows, cols, x, y))
        .unwrap();
    wait("question after the font changed", || asked() > before.0);
    pty.write_all(&answer(unit, (16, 32))).unwrap();
    wait("new cell told", || {
        told(&cache).is_some_and(|c| Some(&c) != before.1.as_ref())
    });
    seen_told.extend(told(&cache));
    card(3);
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let notes = notes();
    let rows = |n: u8| -> String {
        notes
            .lines()
            .find_map(|l| l.strip_prefix(&format!("card {n} ")))
            .unwrap_or("none")
            .to_string()
    };
    Seen {
        cards: [rows(1), rows(2), rows(3)],
        told: seen_told,
    }
}

#[test]
fn a_cell_answered_in_points_draws_the_cards_of_its_device_pixels() {
    let runs = [
        (Unit::Points, When::First),
        (Unit::Pixels, When::First),
        (Unit::Points, When::Late),
        (Unit::Pixels, When::Late),
    ]
    .map(|(unit, when)| (unit, when, std::thread::spawn(move || session(unit, when))))
    .map(|(unit, when, s)| (unit, when, s.join().unwrap()));
    for (unit, when, seen) in &runs {
        eprintln!("{unit:?} {when:?}: {seen:?}");
        assert!(
            seen.cards.iter().all(|c| c
                .split_once('x')
                .is_some_and(
                    |(cols, rows)| cols.parse::<u16>().is_ok() && rows.parse::<u16>().is_ok()
                )),
            "{unit:?} {when:?}: every card drawn, none refused: {seen:?}"
        );
    }
    for pair in runs.chunks(2) {
        let [(_, when, points), (_, _, pixels)] = pair else {
            unreachable!()
        };
        assert_eq!(
            points, pixels,
            "{when:?}: answered in points, the same cards and cells as in device pixels"
        );
    }
    // The server is told the device pixels: after the late answer, and after
    // the font changed.
    let (_, _, late) = &runs[2];
    assert_eq!(late.told, ["14x26", "16x32"]);
}
