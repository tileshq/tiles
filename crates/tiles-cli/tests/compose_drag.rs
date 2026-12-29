//! A window dragged with a card on screen: the card follows at once, a
//! fresh picture replaces it once the size stands, and the window as it was
//! restores it. A split opened beside the chat is the same in one step: a
//! card wider than the chat is left shows whole in it, never cut at its
//! edge, and is drawn again for it, one drawn from fetched rows by the
//! server that holds them.

use std::io::{Read as _, Write as _};
use std::os::fd::AsFd as _;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod asked;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A full-screen agent that makes one card, types its block at once and
/// draws its screen again at every size, until it is told to quit: `H`
/// shows no more than its first rows, `R` the rest, `S` scrolls it out of
/// view and `B` back. With `STILL` it draws nothing at a new size. With
/// `INLINE` it writes its lines once on the main screen, as an inline
/// harness does, and `M` writes sixty more under them. `WORK` is the folder
/// its server runs in, and `E` ends that server and says so.
const AGENT: &str = r#"#!/usr/bin/env python3
import sys
if sys.argv[1:2] in (["--version"], ["--help"]):
    print("1.19.6")
    sys.exit()
import fcntl, json, os, select, signal, struct, subprocess, termios, tty
old = termios.tcgetattr(0)
tty.setraw(0)
if os.environ.get("WORK"):
    os.chdir(os.environ["WORK"])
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
shown = 0 if os.environ.get("HALF") else 99
away = False
ended = False
inline = os.environ.get("INLINE")
def draw():
    rows, cols = struct.unpack("HHHH", fcntl.ioctl(0, termios.TIOCGWINSZ, b"\0" * 8))[:2]
    s = "\x1b[?2026h\x1b[2J\x1b[1;1HHere is the chart." + (" Its server ended." if ended else "")
    for i, l in enumerate(block[:shown]):
        if 3 + i < rows and not away:
            s += "\x1b[%d;3H%s" % (3 + i, l)
    os.write(1, (s + "\x1b[%d;1H> box\x1b[?2026l" % rows).encode())
woken, wake = os.pipe()
os.set_blocking(wake, False)
signal.set_wakeup_fd(wake, warn_on_full_buffer=False)
signal.signal(signal.SIGWINCH, lambda *a: None)
if inline:
    os.write(1, ("Here is the chart.\r\n\r\n" + "".join("  %s\r\n" % l for l in block) + "\r\n> box").encode())
else:
    os.write(1, b"\x1b[?1049h")
    draw()
while True:
    ready = select.select([0, woken], [], [])[0]
    if woken in ready:
        os.read(woken, 64)
        if not inline and not os.environ.get("STILL"):
            draw()
    if 0 in ready:
        typed = os.read(0, 4096)
        if b"Q" in typed:
            break
        if inline:
            if b"M" in typed:
                os.write(1, ("".join("\r\nline %d" % i for i in range(60)) + "\r\n> box").encode())
            continue
        if b"H" in typed:
            shown = 5
        if b"R" in typed:
            shown = 99
        if b"S" in typed:
            away = True
        if b"B" in typed:
            away = False
        if b"E" in typed:
            server.terminate()
            server.wait()
            ended = True
        draw()
termios.tcsetattr(0, termios.TCSADRAIN, old)
if not inline:
    os.write(1, b"\x1b[?1049l")
server.terminate()
"#;

type Out = Arc<Mutex<Vec<(Duration, Vec<u8>)>>>;

struct Session {
    dir: PathBuf,
    pty: pty_process::blocking::Pty,
    child: std::process::Child,
    out: Out,
    at: Instant,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A cell is 9 by 18.
fn size(rows: u16, cols: u16) -> pty_process::Size {
    pty_process::Size::new_with_pixel(rows, cols, cols * 9, rows * 18)
}

/// Session `name`'s folder: its home, removed when it ends.
fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("tiles-drag-{name}-{}", std::process::id()))
}

impl Session {
    fn start(name: &str, rows: u16, cols: u16) -> Self {
        Self::start_with(name, rows, cols, &[])
    }

    fn start_with(name: &str, rows: u16, cols: u16, env: &[(&str, &str)]) -> Self {
        let dir = folder(name);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let agent = dir.join("bin/opencode");
        std::fs::write(&agent, AGENT).unwrap();
        std::fs::set_permissions(&agent, PermissionsExt::from_mode(0o755)).unwrap();
        let intent =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
        let (mut pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(size(rows, cols)).unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let at = Instant::now();
        let child = pty_process::blocking::Command::new(TILES)
            .args(["run", "--terminal", "kitty", "opencode"])
            .env("PATH", format!("{}:{path}", dir.join("bin").display()))
            .env("HOME", &dir)
            .env("INTENT", intent)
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
        let out = Out::default();
        out.lock().unwrap().push((at.elapsed(), early));
        let to = Arc::clone(&out);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 1 << 18];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                to.lock().unwrap().push((at.elapsed(), buf[..n].to_vec()));
            }
        });
        Self {
            dir,
            pty,
            child,
            out,
            at,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let out = self.out.lock().unwrap();
        out.iter().flat_map(|(_, b)| b.clone()).collect()
    }

    /// Waits until the bytes are quiet for `quiet`.
    fn settle(&self, quiet: Duration) {
        let end = Instant::now() + Duration::from_secs(20);
        let mut len = 0;
        let mut since = Instant::now();
        while Instant::now() < end && since.elapsed() < quiet {
            std::thread::sleep(Duration::from_millis(20));
            let now = self.out.lock().unwrap().len();
            if now != len {
                (len, since) = (now, Instant::now());
            }
        }
    }

    fn until(&self, what: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end && !String::from_utf8_lossy(&self.bytes()).contains(what) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits until `done` holds of the bytes, and fails after a minute
    /// without it.
    fn wait(&self, what: &str, done: impl Fn(&[u8]) -> bool) {
        let end = Instant::now() + Duration::from_secs(60);
        while !done(&self.bytes()) {
            assert!(Instant::now() < end, "{what} never came");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn key(&mut self, key: &[u8]) {
        self.pty.write_all(key).unwrap();
    }

    /// The size in pixels of the last whole picture sent, from its PNG.
    fn last_picture(&self) -> (u32, u32) {
        let bytes = self.bytes();
        let text = String::from_utf8_lossy(&bytes);
        let sent = text
            .rsplit("\x1b_Ga=")
            .find(|p| (p.starts_with("t,") || p.starts_with("T,")) && p.contains(';'))
            .unwrap_or_default();
        let data = sent.split_once(';').map_or("", |p| p.1);
        // The header's first bytes are all in the first piece.
        let head: Vec<u8> = data
            .bytes()
            .take(44)
            .map(|b| match b {
                b'A'..=b'Z' => b - b'A',
                b'a'..=b'z' => b - b'a' + 26,
                b'0'..=b'9' => b - b'0' + 52,
                b'+' => 62,
                _ => 63,
            })
            .collect();
        let png: Vec<u8> = head
            .chunks(4)
            .flat_map(|c| {
                let n = c.iter().fold(0u32, |n, v| (n << 6) | u32::from(*v));
                n.to_be_bytes()[1..].to_vec()
            })
            .collect();
        let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
        (at(16), at(20))
    }

    fn resize(&self, rows: u16, cols: u16) {
        self.pty.resize(size(rows, cols)).unwrap();
    }
}

/// How many placeholder cells each row of the bytes' last frame has, the
/// widest row's, by cells written since the last whole repaint.
fn widest(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    let last = text
        .rsplit("\x1b[2J")
        .next()
        .unwrap_or_default()
        .to_string();
    let mut most = 0;
    for part in last.split("\x1b[").map(|p| p.matches('\u{10EEEE}').count()) {
        most = most.max(part);
    }
    most
}

/// The columns the last placement of a card's picture names: those the
/// terminal fits the whole picture to. A card cut at an edge has fewer
/// cells in a row than these.
fn placed(bytes: &[u8]) -> Option<usize> {
    let text = String::from_utf8_lossy(bytes);
    let keys = text
        .rsplit("\x1b_G")
        .map(|sent| sent.split(['\x1b', ';']).next().unwrap_or_default())
        .find(|keys| keys.split(',').any(|key| key == "U=1"))?;
    let cols = keys.split(',').find_map(|key| key.strip_prefix("c="))?;
    cols.parse().ok()
}

/// Pictures sent whole in `bytes`.
fn pictures(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.matches("\x1b_Ga=t,").count() + text.matches("\x1b_Ga=T,").count()
}

/// Longest a drag goes on without a fresh picture, as Tiles draws them.
const EVERY: Duration = Duration::from_millis(250);
/// How long a size stands still before Tiles draws for it.
const STILL: Duration = Duration::from_millis(100);

/// The most pictures a drag may draw whose steps came at `steps`:
/// `ceil(measured / EVERY) + 1`, plus one for each gap of [`STILL`] or more
/// between two steps. That is one every [`EVERY`] at the most from its first
/// step to its last and one when it stands at its end; a runner that holds
/// the drag for [`STILL`] lets the window stand there too, and Tiles draws
/// for a window that stands that long, so each such pause is one more.
fn most_for(steps: &[Duration]) -> usize {
    let (Some(first), Some(last)) = (steps.first(), steps.last()) else {
        return 0;
    };
    let every = last
        .saturating_sub(*first)
        .as_nanos()
        .div_ceil(EVERY.as_nanos());
    let stood = steps
        .windows(2)
        .filter(|w| w[1].saturating_sub(w[0]) >= STILL)
        .count();
    usize::try_from(every).unwrap() + 1 + stood
}

#[test]
fn a_drag_is_allowed_a_picture_for_each_250_ms_its_pauses_and_its_end() {
    let ms = |n: u64| Duration::from_millis(n);
    let every = |gap: u64, n: u64| (0..n).map(|i| ms(i * gap)).collect::<Vec<_>>();
    assert_eq!(most_for(&[]), 0);
    assert_eq!(most_for(&[ms(5)]), 1);
    assert_eq!(most_for(&every(20, 13)), 2, "240 ms");
    assert_eq!(most_for(&every(25, 11)), 2, "250 ms");
    assert_eq!(most_for(&every(20, 72)), 7, "1.42 s");
    assert_eq!(most_for(&every(30, 72)), 10, "2.13 s");
    // A runner that stops the drag for 100 ms lets it stand there.
    assert_eq!(most_for(&[ms(0), ms(20), ms(120), ms(140)]), 3);
    assert_eq!(most_for(&[ms(0), ms(20), ms(119), ms(139)]), 2);
}

#[test]
fn a_dragged_windows_card_follows_and_is_drawn_again_when_it_stands() {
    let s = Session::start("follow", 42, 120);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    let first = s.bytes();
    let (before, wide) = (pictures(&first), widest(&first));
    assert!(wide >= 50, "{wide} columns");
    // A drag from 120 to 48 columns, a step every 20 ms: 1.4 s where the
    // machine keeps time, longer where it does not. It is judged by when its
    // steps came.
    let mut steps = Vec::new();
    for cols in (48..120).rev() {
        s.resize(42, cols);
        steps.push(s.at.elapsed());
        std::thread::sleep(Duration::from_millis(20));
    }
    let (began, stopped) = (steps[0], steps[steps.len() - 1]);
    let longest = steps
        .windows(2)
        .map(|w| w[1].saturating_sub(w[0]))
        .max()
        .unwrap();
    s.settle(Duration::from_millis(900));
    let all = s.bytes();
    let narrow = widest(&all);
    assert!((30..=46).contains(&narrow), "{narrow} columns in 48");
    // Every 250 ms at the most, and once it stands.
    let drawn = pictures(&all) - before;
    let most = most_for(&steps);
    let out = s.out.lock().unwrap().clone();
    let times: Vec<_> = out
        .iter()
        .filter(|(t, b)| *t >= began && pictures(b) > 0)
        .map(|(t, _)| t.saturating_sub(began))
        .collect();
    let drag = stopped.saturating_sub(began);
    eprintln!(
        "{drawn} pictures in a drag of {drag:?} (its longest step {longest:?}), {most} at the most, at {times:?}"
    );
    assert!(
        (1..=most).contains(&drawn),
        "{drawn} pictures for a drag of {drag:?} (its longest step {longest:?}), at {times:?}: one every {EVERY:?}, one where it stood and one at its end make {most}"
    );
    let last = out
        .iter()
        .filter(|(_, b)| pictures(b) > 0)
        .map(|(t, _)| *t)
        .max()
        .unwrap();
    let after = last.saturating_sub(stopped);
    eprintln!("the last picture {after:?} after the drag");
    assert!(after < Duration::from_secs(3), "{after:?}");
    // Wide again: the card has its width back, drawn for it.
    s.resize(42, 120);
    s.settle(Duration::from_millis(900));
    let end = s.bytes();
    assert_eq!(widest(&end), wide);
    assert!(pictures(&end) > pictures(&all), "drawn for it");
    assert!(!String::from_utf8_lossy(&end).contains("[tile:"));
}

#[test]
fn no_frame_of_a_drag_is_without_the_card() {
    let s = Session::start("blank", 42, 110);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    let from = s.bytes().len();
    // Fast, narrower, wider, narrower.
    for cols in [100, 90, 80, 70, 60, 75, 90, 105, 118, 100, 80, 60] {
        s.resize(42, cols);
        std::thread::sleep(Duration::from_millis(60));
    }
    s.settle(Duration::from_millis(900));
    let all = s.bytes();
    let text = String::from_utf8_lossy(&all[from..]).into_owned();
    // A whole repaint clears the screen: each must bring the card back in
    // the same update.
    let mut repaints = 0;
    for update in text.split("\x1b[?2026h").filter(|u| u.contains("\x1b[2J")) {
        let update = update.split("\x1b[?2026l").next().unwrap_or_default();
        repaints += 1;
        assert!(update.contains('\u{10EEEE}'), "a repaint without the card");
    }
    assert!(repaints >= 6, "{repaints}");
    assert!(!text.contains("[tile:"));
}

#[test]
fn a_window_back_where_it_was_is_not_drawn_for() {
    let s = Session::start("back", 42, 120);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    let before = pictures(&s.bytes());
    s.resize(42, 100);
    std::thread::sleep(Duration::from_millis(30));
    s.resize(42, 120);
    s.settle(Duration::from_millis(900));
    assert_eq!(pictures(&s.bytes()), before);
}

#[test]
fn a_block_revealed_after_a_resize_is_drawn_for_the_window() {
    let mut s = Session::start_with(
        "held",
        42,
        120,
        &[("HALF", "1"), ("TILES_COMPOSE_EARLY", "0")],
    );
    s.until("> box");
    s.settle(Duration::from_millis(500));
    s.key(b"H");
    s.settle(Duration::from_millis(300));
    assert_eq!(widest(&s.bytes()), 0, "held");
    s.resize(42, 48);
    s.settle(Duration::from_millis(500));
    s.key(b"R");
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(900));
    let bytes = s.bytes();
    let (cols, (w, _)) = (widest(&bytes), s.last_picture());
    let narrow = u32::try_from(cols).unwrap();
    assert!((30..=46).contains(&cols), "{cols} columns in 48");
    assert_eq!(w, narrow * 18, "drawn for its {cols} columns");
}

#[test]
fn a_card_scrolled_away_and_back_is_drawn_for_the_window() {
    let mut s = Session::start("away", 42, 120);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    s.key(b"S");
    s.settle(Duration::from_millis(300));
    s.resize(42, 48);
    s.settle(Duration::from_millis(600));
    let before = pictures(&s.bytes());
    s.key(b"B");
    s.settle(Duration::from_millis(900));
    let bytes = s.bytes();
    let cols = u32::try_from(widest(&bytes)).unwrap();
    assert!(pictures(&bytes) > before, "drawn again");
    assert_eq!(s.last_picture().0, cols * 18, "for its {cols} columns");
}

#[test]
fn a_window_only_widened_draws_nothing() {
    let s = Session::start("widened", 42, 120);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    let before = pictures(&s.bytes());
    s.resize(42, 200);
    s.settle(Duration::from_millis(900));
    assert_eq!(
        pictures(&s.bytes()),
        before,
        "its own columns are its widest"
    );
}

#[test]
fn a_cell_of_another_size_is_drawn_for() {
    let s = Session::start("cell", 42, 120);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    let before = pictures(&s.bytes());
    // The same rows and columns on half the pixels, as on another monitor.
    let half = pty_process::Size::new_with_pixel(42, 120, 120 * 4, 42 * 9);
    s.pty.resize(half).unwrap();
    s.settle(Duration::from_millis(900));
    assert!(pictures(&s.bytes()) > before);
}

#[test]
fn a_still_window_draws_a_card_once() {
    let s = Session::start("once", 42, 60);
    s.until("\u{10EEEE}");
    s.settle(Duration::from_millis(600));
    s.resize(42, 48);
    s.settle(Duration::from_millis(900));
    let after = pictures(&s.bytes());
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(pictures(&s.bytes()), after, "nothing more is drawn");
}

/// The window's columns before a split, and the chat's beside one.
const WINDOW: u16 = 116;
const CHAT: u16 = 77;

/// A chart wider than the chat a split leaves: a column pair for each of six
/// months under a line.
fn wide_chart() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tiles-engine/tests/intents/bar-line.json")
        .display()
        .to_string()
}

/// A session whose card is on screen in the whole window, with the columns
/// it shows at: more than the chat will have.
fn before_a_split(name: &str, env: &[(&str, &str)]) -> (Session, usize) {
    let chart = wide_chart();
    let mut all = vec![("INTENT", chart.as_str())];
    all.extend_from_slice(env);
    let s = Session::start_with(name, 42, WINDOW, &all);
    s.wait("the card", |b| widest(b) > 0);
    s.settle(Duration::from_millis(600));
    let bytes = s.bytes();
    let own = widest(&bytes);
    assert!(own > usize::from(CHAT), "{own} columns fit the chat");
    assert_eq!(placed(&bytes), Some(own));
    (s, own)
}

/// What stands once the next picture after `before` of them has come: the
/// columns the card shows at. They are no more than `room`, the picture is
/// placed over all of them and no further, so the card is whole in its
/// cells, and the picture is drawn for them; no token shows.
fn drawn_again(s: &Session, before: usize, room: usize) -> usize {
    s.wait("a picture for the columns the card shows at", |b| {
        pictures(b) > before
    });
    s.settle(Duration::from_millis(400));
    let bytes = s.bytes();
    let cols = widest(&bytes);
    assert!(
        (room.saturating_sub(15)..=room).contains(&cols),
        "{cols} columns in {room}"
    );
    assert_eq!(placed(&bytes), Some(cols), "whole in its cells");
    let px = u32::try_from(cols).unwrap() * 18;
    assert_eq!(s.last_picture().0, px, "drawn for its {cols} columns");
    assert!(!String::from_utf8_lossy(&bytes).contains("[tile:"));
    cols
}

/// The split opens: the window is the chat's columns in one step. The card
/// is drawn again for them, whole.
fn open_a_split(s: &Session) -> usize {
    let before = pictures(&s.bytes());
    s.resize(42, CHAT);
    // The block stands two columns in.
    drawn_again(s, before, usize::from(CHAT) - 2)
}

#[test]
fn a_split_beside_a_card_wider_than_the_chat_draws_it_again_whole_for_the_chat() {
    let (s, own) = before_a_split("split", &[]);
    let cols = open_a_split(&s);
    assert!(cols < own, "{cols} of {own} columns");
    // The split closes: the card has its own columns back, drawn for them.
    let before = pictures(&s.bytes());
    s.resize(42, WINDOW);
    assert_eq!(drawn_again(&s, before, own), own);
}

#[test]
fn a_card_its_harness_never_writes_again_is_drawn_again_for_the_chat_too() {
    // A full-screen harness that draws nothing at the new size, and an
    // inline one whose lines stand where it wrote them.
    for (name, how) in [("split-still", "STILL"), ("split-inline", "INLINE")] {
        let (s, own) = before_a_split(name, &[(how, "1")]);
        let cols = open_a_split(&s);
        assert!(cols < own, "{how}: {cols} of {own} columns");
    }
}

#[test]
fn a_card_scrolled_out_of_view_before_a_split_is_drawn_for_the_chat_when_scrolled_back() {
    let (mut s, _) = before_a_split("split-kept", &[("INLINE", "1")]);
    s.key(b"M");
    s.wait("the lines under the card", |b| {
        String::from_utf8_lossy(b).contains("line 59")
    });
    s.settle(Duration::from_millis(300));
    s.resize(42, CHAT);
    s.settle(Duration::from_millis(600));
    let before = pictures(&s.bytes());
    // The wheel, up to the conversation's first line.
    for _ in 0..30 {
        s.key(b"\x1b[<64;10;10M");
    }
    drawn_again(&s, before, usize::from(CHAT) - 2);
}

/// The wide chart's rows as a CSV in `work`, and the chart naming that file
/// in place of them (ADR-170).
fn chart_of_a_files_rows(work: &Path) -> String {
    let chart = std::fs::read_to_string(wide_chart()).unwrap();
    let mut chart: serde_json::Value = serde_json::from_str(&chart).unwrap();
    let rows = chart["data"]["rows"].take();
    let names = ["month", "measure", "people", "trial rate"];
    let mut csv = names.join(",") + "\n";
    for row in rows.as_array().unwrap() {
        let cells = names.map(|name| match &row[name] {
            serde_json::Value::Null => String::new(),
            serde_json::Value::String(text) => text.clone(),
            number => number.to_string(),
        });
        csv += &(cells.join(",") + "\n");
    }
    std::fs::create_dir_all(work).unwrap();
    std::fs::write(work.join("trials.csv"), csv).unwrap();
    chart["data"] = serde_json::json!({ "file": { "path": "trials.csv" } });
    let intent = work.join("chart.json");
    std::fs::write(&intent, chart.to_string()).unwrap();
    intent.display().to_string()
}

/// The files `tiles run` and the server pass what is asked of a card and
/// its picture in, of those in `s`'s cache.
fn asked_files(s: &Session) -> Vec<String> {
    let cards = std::fs::read_dir(s.dir.join("cache/cards")).unwrap();
    cards
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.contains(".fit."))
        .collect()
}

#[test]
fn a_card_drawn_from_a_files_rows_is_drawn_again_for_the_chat_by_the_server_that_read_them() {
    let name = "split-rows";
    let work = folder(name).join("work");
    let chart = chart_of_a_files_rows(&work);
    let rows = work.join("trials.csv");
    let work = work.display().to_string();
    let (s, own) = before_a_split(name, &[("INTENT", chart.as_str()), ("WORK", work.as_str())]);
    // The rows stay with the server that read them (ADR-027): it draws the
    // card for the chat from those, and reads no file for it.
    std::fs::remove_file(rows).unwrap();
    let cols = open_a_split(&s);
    assert!(cols < own, "{cols} of {own} columns");
    // The split closes: the card has its own columns back, drawn for them.
    let before = pictures(&s.bytes());
    s.resize(42, WINDOW);
    assert_eq!(drawn_again(&s, before, own), own);
    assert_eq!(asked_files(&s), [""; 0], "nothing asked is left");
}

#[test]
fn a_card_whose_server_ended_keeps_its_picture_whole_in_the_chat() {
    let name = "split-rows-ended";
    let work = folder(name).join("work");
    let chart = chart_of_a_files_rows(&work);
    let work = work.display().to_string();
    let (mut s, own) = before_a_split(name, &[("INTENT", chart.as_str()), ("WORK", work.as_str())]);
    s.key(b"E");
    s.wait("its server's end", |b| {
        String::from_utf8_lossy(b).contains("Its server ended.")
    });
    s.settle(Duration::from_millis(300));
    let before = pictures(&s.bytes());
    s.resize(42, CHAT);
    s.wait("the card in the chat's columns", |b| {
        placed(b).is_some_and(|cols| cols < own)
    });
    s.settle(Duration::from_millis(900));
    let bytes = s.bytes();
    let cols = widest(&bytes);
    assert_eq!(cols, usize::from(CHAT) - 2);
    // The terminal fits the picture it has to those columns: none is cut
    // off at the chat's edge.
    assert_eq!(placed(&bytes), Some(cols), "whole in its cells");
    // The rows went with the server that read them (ADR-027), so nobody
    // has any to draw the card from.
    assert_eq!(pictures(&bytes), before, "no picture is drawn");
    assert!(!String::from_utf8_lossy(&bytes).contains("[tile:"));
}
