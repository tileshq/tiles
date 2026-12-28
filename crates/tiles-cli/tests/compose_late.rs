//! A terminal that answers the question for its cell size late, or never:
//! the next card is drawn for it, the agent is told nothing and waits for
//! nothing.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// An agent that calls `chart` once the file `ask` is there, again once
/// the file `go` is, and a third time once its own window has another size.
/// It notes each card's columns, as the cache keeps them, with its block's
/// row count, and every byte typed at it.
const AGENT: &str = r#"#!/usr/bin/env python3
import sys
if sys.argv[1:2] in (["--version"], ["--help"]):
    print("1.19.6")
    sys.exit()
import fcntl, json, os, select, struct, subprocess, termios, time, tty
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
    t = time.time()
    text = "".join(c.get("text", "") for c in ask(n + 1, "tools/call", dict(name="chart", arguments=intent))["result"]["content"])
    card, rows = text.split("[tile:")[1].split(" ")[0], text.split("[tile:")[1].split("/")[1][:2]
    cols = json.load(open(os.path.join(env["TILES_CACHE_DIR"], "cards", card + ".json")))["cols"]
    note("card %d %dx%s %.3f %.3f" % (n, cols, rows, t, time.time()))
def typed(until, limit):
    end = time.time() + limit
    while time.time() < end and not until():
        if select.select([0], [], [], 0.02)[0]:
            note("typed %r" % os.read(0, 4096))
size = lambda: fcntl.ioctl(0, termios.TIOCGWINSZ, b"\0" * 8)[:4]
first = size()
# Past the test's SAFETY: a slow event fails as a hang, never as a card.
LONG = 120
typed(lambda: os.path.exists(lab + "/ask"), LONG)
chart(1)
typed(lambda: os.path.exists(lab + "/go"), LONG)
typed(lambda: False, 0.5)
chart(2)
note("second")
typed(lambda: size() != first, LONG)
typed(lambda: False, 0.5)
chart(3)
termios.tcsetattr(0, termios.TCSADRAIN, old)
os.write(1, b"\x1b[?1049l")
"#;

struct Lab(PathBuf);

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// When the terminal answers `CSI 16 t`: after what, never by the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    Never,
    /// With its other answers, so as the first card is asked for or before.
    AtOnce,
    /// Before the first card is asked for, once Tiles has told the server.
    BeforeTheFirstCard,
    /// Once the first card is made.
    AfterTheFirstCard,
    /// Once the first card is made and the terminal was asked again.
    AfterTheSecondQuestion,
}

/// The longest any one event is waited for: a hung session, not a slow one.
const SAFETY: Duration = Duration::from_secs(60);

/// The terminal's answer: a window of 9 by 18, read as points.
const CELL: &[u8] = b"\x1b[6;18;9t";

/// What one session gave: each card's columns and rows, what the agent was
/// typed, the terminal's bytes.
struct Seen {
    cells: [(u16, u16); 3],
    typed: String,
    out: String,
}

/// Waits until `done`, or fails the session after [`SAFETY`].
fn wait(when: When, what: &str, done: impl Fn() -> bool) {
    let at = Instant::now();
    while !done() {
        assert!(at.elapsed() < SAFETY, "{when:?}: no {what} in {SAFETY:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether the session's file for the server holds the cell's size.
fn noted(cache: &Path) -> bool {
    std::fs::read_dir(cache)
        .into_iter()
        .flatten()
        .flatten()
        .any(|e| {
            e.file_name().to_string_lossy().starts_with("cols-")
                && std::fs::read_to_string(e.path())
                    .is_ok_and(|t| t.split_whitespace().nth(2).is_some_and(|c| c.contains('x')))
        })
}

/// A session whose terminal answers `CSI 16 t` `when`.
fn session(when: When) -> Seen {
    let dir = std::env::temp_dir().join(format!("tiles-late-{when:?}-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    let lab = Lab(dir);
    let agent = lab.0.join("bin/opencode");
    std::fs::write(&agent, AGENT).unwrap();
    std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    // A cell of 9 by 18 by the window too, which is read as points.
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
        .env("TILES_CACHE_DIR", &cache)
        .envs([("TILES_UPDATE_CHECK", "off"), ("TILES_DISPLAYS", "off")])
        .env("TERM", "xterm-256color")
        .env_remove("TILES_CELL_PX")
        .env_remove("TERM_PROGRAM")
        .env_remove("TMUX")
        .env_remove("STY")
        .env_remove("HERDR_PANE_ID")
        .env_remove("HERDR_SESSION")
        .spawn(pts)
        .unwrap();
    // Every answer but the cell's, once asked.
    let early = asked::first_questions(&mut pty);
    pty.write_all(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c\x1b[?0u\x1b[?62;4c")
        .unwrap();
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
    let told = || noted(&cache);
    match when {
        When::AtOnce => pty.write_all(CELL).unwrap(),
        When::BeforeTheFirstCard => {
            pty.write_all(CELL).unwrap();
            wait(when, "cell noted for the server", told);
        }
        _ => {}
    }
    std::fs::write(lab.0.join("ask"), "").unwrap();
    wait(when, "first card", || notes().contains("card 1"));
    if when == When::AfterTheSecondQuestion {
        wait(when, "second question", || asked() >= 2);
    }
    if matches!(when, When::AfterTheFirstCard | When::AfterTheSecondQuestion) {
        pty.write_all(CELL).unwrap();
    }
    // The next card is asked for once the answer is the server's to read.
    if when != When::Never {
        wait(when, "cell noted for the server", told);
    }
    std::fs::write(lab.0.join("go"), "").unwrap();
    wait(when, "second card", || notes().contains("second"));
    pty.resize(pty_process::Size::new_with_pixel(40, 110, 990, 720))
        .unwrap();
    child.wait().unwrap();
    drop(pty);
    read.join().unwrap();
    let out = String::from_utf8_lossy(&out.lock().unwrap()).into_owned();
    let notes = notes();
    let cells = |card: usize| -> (u16, u16) {
        let line = notes
            .lines()
            .find(|l| l.starts_with(&format!("card {card} ")));
        let (cols, rows) = line
            .and_then(|l| l.split(' ').nth(2))
            .and_then(|c| c.split_once('x'))
            .unwrap_or(("0", "0"));
        (cols.parse().unwrap(), rows.parse().unwrap())
    };
    Seen {
        cells: [1, 2, 3].map(cells),
        typed: notes
            .lines()
            .filter(|l| l.starts_with("typed"))
            .collect::<String>(),
        out,
    }
}

/// What holds whenever the answer comes.
fn sound(when: When, seen: &Seen) {
    assert!(
        seen.cells.iter().all(|(cols, rows)| *cols > 0 && *rows > 0),
        "{when:?}: {:?}",
        seen.cells
    );
    assert_eq!(seen.typed, "", "{when:?}: the agent is told nothing");
    assert!(!seen.out.contains("[tile:"), "{when:?}");
    assert_eq!(seen.out.matches("\x1b[?1049l").count(), 1, "{when:?}");
    let asked = seen.out.matches("\x1b[16t").count();
    assert!(asked <= 2, "{when:?}: asked {asked} times");
}

#[test]
fn a_late_cell_size_counts_for_the_next_card() {
    let seen = [
        When::Never,
        When::AtOnce,
        When::BeforeTheFirstCard,
        When::AfterTheFirstCard,
        When::AfterTheSecondQuestion,
    ]
    .map(|when| (when, std::thread::spawn(move || session(when))))
    .map(|(when, session)| (when, session.join().unwrap()));
    for (when, seen) in &seen {
        sound(*when, seen);
    }
    let [(_, never), answered @ ..] = &seen;
    let guess = never.cells[0];
    assert_eq!(never.cells, [guess; 3], "never: one guess throughout");
    for (when, seen) in answered {
        let [first, second, third] = seen.cells;
        eprintln!("{when:?}: {:?}; a guess is {guess:?}", seen.cells);
        // The window's 9 by 18 read as points is a cell twice as tall, so a
        // card of half the rows. A single chart in this agent's conversation
        // is held to 16 rows, which both are over: each is painted smaller
        // for them, the answer's taller card the more so, on fewer columns.
        assert!(
            second.0 < guess.0 && second.1 <= guess.1,
            "{when:?}: {:?} against {guess:?}",
            seen.cells
        );
        assert_eq!(second, third, "{when:?}: a resize changes nothing");
        // Made before the answer it is a guess, and once the server was told
        // never one; asked for as it comes it may be either.
        match when {
            When::BeforeTheFirstCard => assert_eq!(first, second, "{when:?}"),
            When::AfterTheFirstCard | When::AfterTheSecondQuestion => {
                assert_eq!(first, guess, "{when:?}");
            }
            _ => assert!([guess, second].contains(&first), "{when:?}: {first:?}"),
        }
    }
}
