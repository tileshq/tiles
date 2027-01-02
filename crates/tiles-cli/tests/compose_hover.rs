//! The value under a resting pointer, through a real pseudo-terminal and
//! the real binary (ADR-173): an agent on its main screen that asks for no
//! mouse, as Claude Code's default layout, and one that asks for every
//! report on its own screen, as Codex and Pi do. The pointer's
//! reports are written as kitty writes them; what the agent read is logged
//! by the agent itself.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tiles_term::compose::buttons::{MARGIN, PAD, TARGET, pill_width};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// An agent that makes one card, prints "Here is the chart." and the
/// card's block from screen row 3, column 3, and logs every byte it reads
/// to `$SEEN` until it reads `Q`. With `ALT` set it draws on its own screen
/// and asks for every mouse report first.
const AGENT: &str = r#"#!/usr/bin/env python3
import sys
if sys.argv[1:2] in (["--version"], ["--help"]):
    print("1.19.6")
    sys.exit()
import json, os, subprocess, termios, tty
old = termios.tcgetattr(0)
tty.setraw(0)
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
text = "".join(c.get("text", "") for c in ask(2, "tools/call", dict(name="chart", arguments=json.load(open(os.environ["INTENT"]))))["result"]["content"])
block = [l.strip()[:19] for l in text.splitlines() if l.strip().startswith("[tile:")]
s = ""
if os.environ.get("ALT"):
    s += "\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h"
s += "\x1b[2J\x1b[1;1HHere is the chart."
for i, l in enumerate(block):
    s += "\x1b[%d;3H%s" % (3 + i, l)
s += "\x1b[%d;1H> box" % (4 + len(block))
os.write(1, s.encode())
seen = open(os.environ["SEEN"], "wb", buffering=0)
while True:
    typed = os.read(0, 4096)
    seen.write(typed)
    if b"Q" in typed:
        break
termios.tcsetattr(0, termios.TCSADRAIN, old)
if os.environ.get("ALT"):
    os.write(1, b"\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l\x1b[?1049l")
server.terminate()
"#;

type Out = Arc<Mutex<Vec<u8>>>;

struct Session {
    dir: PathBuf,
    pty: pty_process::blocking::Pty,
    child: std::process::Child,
    out: Out,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Session {
    fn start(name: &str, env: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("tiles-hover-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let agent = dir.join("bin/opencode");
        std::fs::write(&agent, AGENT).unwrap();
        std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
        let intent =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
        let (mut pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(pty_process::Size::new_with_pixel(
            40,
            120,
            120 * 18,
            40 * 36,
        ))
        .unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let child = pty_process::blocking::Command::new(TILES)
            .args(["run", "--terminal", "kitty", "opencode"])
            .env("PATH", format!("{}:{path}", dir.join("bin").display()))
            .env("HOME", &dir)
            .env("INTENT", intent)
            .env("SEEN", dir.join("seen"))
            .env("TILES_TRACE", dir.join("trace.txt"))
            .env("TILES_CONFIG_DIR", dir.join("config"))
            .envs(env.iter().copied())
            .env("TILES_MOTION", "off")
            .env("TILES_CACHE_DIR", dir.join("cache"))
            .env("TILES_UPDATE_CHECK", "off")
            .env("TILES_DISPLAYS", "off")
            .env("TERM", "xterm-256color")
            .env("TILES_CELL_PX", "18x36")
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
        let mut reader = std::fs::File::from(pty.as_fd().try_clone_to_owned().unwrap());
        let out = Out::new(Mutex::new(early));
        let to = Arc::clone(&out);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 1 << 18];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                to.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Self {
            dir,
            pty,
            child,
            out,
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.out.lock().unwrap()).into_owned()
    }

    fn len(&self) -> usize {
        self.out.lock().unwrap().len()
    }

    /// Waits up to 20 s for `what` in the bytes written from `from` on.
    fn until(&self, from: usize, what: &str) -> bool {
        self.until_for(from, what, Duration::from_secs(20))
    }

    /// Waits up to `wait` for `what` in the bytes written from `from` on.
    fn until_for(&self, from: usize, what: &str, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        while Instant::now() < end {
            let out = self.out.lock().unwrap();
            if String::from_utf8_lossy(&out[from.min(out.len())..]).contains(what) {
                return true;
            }
            drop(out);
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn send(&mut self, bytes: &[u8]) {
        self.pty.write_all(bytes).unwrap();
    }

    /// What the agent read.
    fn seen(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("seen")).unwrap_or_default()
    }

    fn trace(&self) -> String {
        std::fs::read_to_string(self.dir.join("trace.txt")).unwrap_or_default()
    }

    /// Waits until the agent has read its log's opening and the card is
    /// laid out to answer the pointer, or 20 s.
    fn ready(&self, answers: bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end {
            let laid = !answers || self.trace().contains("answers the pointer");
            if laid && self.dir.join("seen").exists() && self.text().contains('\u{10EEEE}') {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(300));
    }

    /// Moves the pointer over the card, a cell at a time, resting on each
    /// until a bubble goes up, as kitty reports a move with no button: the
    /// reports sent, and the shortest time from the last report to the
    /// bubble seen, if one went up.
    fn rest_on_a_mark(&mut self) -> (Vec<u8>, Option<Duration>) {
        let mut sent = Vec::new();
        for row in 4..14 {
            for col in (4..60).step_by(3) {
                let from = self.len();
                let report = format!("\x1b[<35;{col};{row}M");
                let at = std::time::Instant::now();
                self.send(report.as_bytes());
                sent.extend(report.into_bytes());
                // The bubble, not the pill.
                while at.elapsed() < Duration::from_millis(600) {
                    if String::from_utf8_lossy(&self.out.lock().unwrap()[from..]).contains(BUBBLE) {
                        return (sent, Some(at.elapsed()));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
        (sent, None)
    }
}

/// The first bubble image id (`tiles_term::compose::bubble`).
const BUBBLE: &str = "i=5242624,";

#[test]
fn on_the_main_screen_tiles_asks_motion_and_focus_and_the_agent_reads_none_of_it() {
    let mut s = Session::start("main", &[]);
    s.ready(true);
    let text = s.text();
    assert!(
        text.contains("\x1b[?1000h\x1b[?1003h\x1b[?1004h\x1b[?1006h"),
        "Tiles' own mouse asks motion and focus"
    );
    let (sent, waited) = s.rest_on_a_mark();
    assert!(
        s.text().contains(BUBBLE),
        "a bubble goes up over the card: {}",
        s.trace()
    );
    // Only once the pointer rested (150 ms): the first bubble waits.
    let waited = waited.unwrap();
    assert!(waited >= Duration::from_millis(150), "{waited:?}");
    // Focus out and in: Tiles' own, and the bubble goes.
    let from = s.len();
    s.send(b"\x1b[O\x1b[I");
    assert!(s.until(from, "a=d,d=i,q=2,i=524262"), "focus takes it away");
    s.rest_on_a_mark();
    let from = s.len();
    s.send(b"x");
    assert!(s.until(from, "a=d,d=i,q=2,i=524262"), "a key takes it away");
    std::thread::sleep(Duration::from_millis(300));
    let seen = s.seen();
    assert_ne!(sent, b"", "reports were sent");
    assert_eq!(
        seen, b"x",
        "the agent read the key and nothing of the pointer"
    );
    let trace = s.trace();
    assert!(trace.contains("hover: on"), "{trace}");
    assert!(trace.contains("ms after the report"), "{trace}");
    assert!(!trace.contains("no card answers"), "{trace}");
    s.send(b"Q");
    let from = s.len();
    assert!(
        s.until(from, "\x1b[?1003l"),
        "motion goes with Tiles' mouse"
    );
}

#[test]
fn an_agent_that_asked_for_the_mouse_reads_every_report_as_before_with_the_bubble() {
    let mut s = Session::start("alt", &[("ALT", "1")]);
    s.ready(true);
    let (sent, _) = s.rest_on_a_mark();
    assert!(s.text().contains(BUBBLE), "a bubble: {}", s.trace());
    let from = s.len();
    s.send(b"\x1b[<64;10;10M");
    assert!(
        s.until(from, "a=d,d=i,q=2,i=524262"),
        "the wheel takes it away"
    );
    std::thread::sleep(Duration::from_millis(300));
    let mut want = sent;
    want.extend_from_slice(b"\x1b[<64;10;10M");
    assert_eq!(
        String::from_utf8_lossy(&s.seen()),
        String::from_utf8_lossy(&want),
        "every report reached the agent, byte for byte"
    );
    assert!(!s.trace().contains("no card answers"), "{}", s.trace());
    s.send(b"Q");
}

#[test]
fn with_hover_off_no_mode_is_asked_and_no_bubble_goes_up() {
    // `tiles hover off`, saved before a session starts.
    let dir = std::env::temp_dir().join(format!("tiles-hover-saved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let config = dir.join("config");
    let out = std::process::Command::new(TILES)
        .args(["hover", "off"])
        .env("TILES_CONFIG_DIR", &config)
        .env("HOME", &dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let config = config.display().to_string();
    for (name, env, why) in [
        (
            "off-env",
            ("TILES_HOVER", "off"),
            "hover: off because TILES_HOVER=off",
        ),
        (
            "off-saved",
            ("TILES_CONFIG_DIR", config.as_str()),
            "hover: off because the saved setting is off",
        ),
    ] {
        let mut s = Session::start(name, &[env]);
        s.ready(false);
        s.rest_on_a_mark();
        let text = s.text();
        assert!(
            !text.contains("\x1b[?1003h") && !text.contains("\x1b[?1004h"),
            "{name}"
        );
        assert!(!text.contains("o=z"), "{name}: no bubble");
        let trace = s.trace();
        assert!(trace.contains(why), "{name}: {trace}");
        assert_eq!(s.seen(), b"", "{name}: Tiles' own reports reach nobody");
        s.send(b"Q");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Copy and Download pill's image id (`tiles_term::compose::buttons`).
const PILL: &str = "i=5242632,";

/// The session's cell in device pixels (`TILES_CELL_PX`).
const CELL: (u32, u32) = (18, 36);

/// The screen cell, column then row from 1, under the middle of Download in
/// the last placement of the pill in `text`: from the cursor move written
/// just before it, its pixel offsets into that cell and its size.
/// Download is the pill's last target, from the pill's own sizes: the
/// picture is [`MARGIN`] round a pill of one or two targets, at the scale
/// its width gives.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn download_at(text: &str) -> Option<(u32, u32)> {
    let at = text.rfind(PILL)?;
    let start = text[..at].rfind("\x1b_G")?;
    let keys = text[start + 3..].split([';', '\x1b']).next()?;
    let key = |k: &str| -> Option<u32> {
        keys.split(',')
            .find_map(|kv| kv.strip_prefix(k))
            .and_then(|v| v.parse().ok())
    };
    let (w, h, x, y) = (key("s=")?, key("v=")?, key("X=")?, key("Y=")?);
    let cup = text[..start].strip_suffix('H')?;
    let open = cup.rfind("\x1b[")?;
    let (row, col) = cup[open + 2..].split_once(';')?;
    let (col, row): (u32, u32) = (col.parse().ok()?, row.parse().ok()?);
    // Two targets make a picture well over 1.5 times as wide as it is tall
    // (60 by 26 to 32 CSS pixels), one about square (32 by the same).
    let targets = if 2 * w > 3 * h { 2 } else { 1 };
    let scale = w as f32 / (2.0 * MARGIN + pill_width(targets));
    let last = (MARGIN + PAD + TARGET / 2.0) * scale;
    let middle = x + w - last.round() as u32;
    Some((col + middle / CELL.0, row + (y + h / 2) / CELL.1))
}

#[test]
fn a_click_on_download_saves_the_card_and_the_agent_reads_no_byte_of_it() {
    for (name, env) in [("click-main", &[][..]), ("click-alt", &[("ALT", "1")][..])] {
        let mut s = Session::start(name, env);
        s.ready(false);
        // The pointer over the card's block, a cell at a time as kitty
        // reports a move, resting on each, until the pill shows inside its
        // plate's top right: it waits for a 150 ms rest.
        let mut moved = Vec::new();
        'over: for row in 3..14 {
            for col in (4..60).step_by(3) {
                let from = s.len();
                let report = format!("\x1b[<35;{col};{row}M");
                s.send(report.as_bytes());
                moved.extend(report.into_bytes());
                if s.until_for(from, PILL, Duration::from_millis(400)) {
                    break 'over;
                }
            }
        }
        assert!(
            s.text().contains(PILL),
            "{name}: the pill shows: {}",
            s.trace()
        );
        let (col, row) = download_at(&s.text()).expect("the pill placed at a cell");
        // Press and release on Download, a drag between.
        let click = format!(
            "\x1b[<0;{col};{row}M\x1b[<32;{};{row}M\x1b[<0;{};{row}m",
            col + 1,
            col + 1
        );
        s.send(click.as_bytes());
        let downloads = s.dir.join("Downloads");
        let end = Instant::now() + Duration::from_secs(20);
        let saved = loop {
            let found = std::fs::read_dir(&downloads)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .find(|p| p.extension().is_some_and(|e| e == "png"));
            if let Some(found) = found {
                break Some(found);
            }
            if Instant::now() > end {
                break None;
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let saved = saved.unwrap_or_else(|| panic!("{name}: nothing in Downloads: {}", s.trace()));
        let id = saved
            .file_stem()
            .and_then(|n| n.to_str())
            .and_then(|n| n.rsplit('-').next())
            .unwrap()
            .to_string();
        assert_eq!(
            std::fs::read(&saved).unwrap(),
            std::fs::read(s.dir.join("cache").join("cards").join(format!("{id}.png"))).unwrap(),
            "{name}: the card's own PNG"
        );
        std::thread::sleep(Duration::from_millis(300));
        let trace = s.trace();
        assert!(
            trace.contains(&format!("hover: {id} saved: Saved card {id} to ")),
            "{name}: {trace}"
        );
        // A press elsewhere still reaches an agent that asked for the mouse.
        s.send(b"\x1b[<0;2;1M\x1b[<0;2;1m");
        std::thread::sleep(Duration::from_millis(300));
        let seen = s.seen();
        let want = if env.is_empty() {
            Vec::new()
        } else {
            let mut want = moved;
            want.extend_from_slice(b"\x1b[<0;2;1M\x1b[<0;2;1m");
            want
        };
        assert_eq!(
            String::from_utf8_lossy(&seen),
            String::from_utf8_lossy(&want),
            "{name}: the agent read no byte of the click"
        );
        s.send(b"Q");
    }
}
