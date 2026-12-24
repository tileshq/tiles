//! `tiles pane` through a real pseudo-terminal (ADR-063, ADR-065): the test
//! answers the pane's probe as a terminal with pixel mouse reports does,
//! moves the pointer onto a mark or a legend entry it finds with the same
//! layout code, clicks it or presses a key, and reads every byte the pane
//! writes and the trace it keeps. The panic and the stress grid exist only
//! with debug assertions on.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");
const ROWS: u16 = 60;
const COLS: u16 = 200;
const CELL: (u16, u16) = (16, 32);
const PROBE_REPLY: &[u8] = b"\x1b[?1016;2$y\x1b[6;32;16t\x1b[?62;22c";
const LEAVE: &[u8] =
    b"\x1b[?2026l\x1b[?1016l\x1b[?1006l\x1b[?1003l\x1b[?1004l\x1b_Ga=d,d=A,q=2\x1b\\\x1b[?25h\x1b[?1049l";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/pane/{name}"))
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

fn size(rows: u16, cols: u16) -> pty_process::Size {
    pty_process::Size::new_with_pixel(rows, cols, cols * CELL.0, rows * CELL.1)
}

/// One pane at a time: each draws a whole dashboard, and several at once
/// on a loaded machine outrun the deadlines.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// How long a pane may take to end once a test has asked it to.
const ENDS_WITHIN: Duration = Duration::from_secs(120);

/// How long a pane may take to say the next thing on its line.
#[cfg(debug_assertions)]
const SAYS_WITHIN: Duration = Duration::from_secs(120);

struct Pane {
    _turn: std::sync::MutexGuard<'static, ()>,
    pty: pty_process::blocking::Pty,
    child: std::process::Child,
    chunks: mpsc::Receiver<Vec<u8>>,
    seen: Vec<u8>,
    trace: PathBuf,
    dir: PathBuf,
}

impl Pane {
    fn start(name: &str, fixture: &Path, env: &[(&str, &str)]) -> Self {
        let turn = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let trace = dir.join("trace.txt");
        let (pty, pts) = pty_process::blocking::open().unwrap();
        let (rows, cols) = env
            .iter()
            .find(|(k, _)| *k == "TILES_TEST_SIZE")
            .and_then(|(_, v)| v.split_once('x'))
            .map_or((ROWS, COLS), |(r, c)| {
                (r.parse().unwrap(), c.parse().unwrap())
            });
        pty.resize(size(rows, cols)).unwrap();
        let cache = env
            .iter()
            .find(|(k, _)| *k == "TILES_CACHE_DIR")
            .map_or_else(|| dir.join("cache"), |(_, v)| PathBuf::from(v));
        // The line to a `tiles mcp` session, as its command gives it.
        let agent = env
            .iter()
            .find(|(k, _)| *k == "TILES_TEST_AGENT")
            .map(|(_, v)| *v);
        let linked = env.iter().any(|(k, _)| *k == "TILES_PANE_LINE");
        let mut cmd = pty_process::blocking::Command::new(TILES)
            .args(["pane", fixture.to_str().unwrap(), "--trace"])
            .arg(&trace)
            .args(agent.iter().flat_map(|a| ["--agent", *a]))
            .args(linked.then_some("--linked"))
            .env("TILES_CACHE_DIR", cache)
            .env("TILES_THEME", tiles_engine::Theme::default().name())
            .env("TERM", "xterm-256color")
            .env_remove("TERM_PROGRAM")
            .env_remove("TILES_SCALE")
            .env_remove("TMUX")
            .env_remove("STY")
            .env_remove("HERDR_PANE_ID")
            .env_remove("HERDR_SESSION");
        if let Some((_, cwd)) = env.iter().find(|(k, _)| *k == "TILES_TEST_CWD") {
            cmd = cmd.current_dir(cwd);
        }
        for (k, v) in env.iter().filter(|(k, _)| *k != "TILES_CACHE_DIR") {
            cmd = cmd.env(k, v);
        }
        let child = cmd.spawn(pts).unwrap();
        let reader = std::os::fd::AsFd::as_fd(&pty).try_clone_to_owned().unwrap();
        let (tx, chunks) = mpsc::channel();
        std::thread::spawn(move || {
            let mut from = std::fs::File::from(reader);
            let mut buf = vec![0u8; 1 << 16];
            while let Ok(n) = from.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        Self {
            _turn: turn,
            pty,
            child,
            chunks,
            seen: Vec::new(),
            trace,
            dir,
        }
    }

    /// Reads until `needle` has arrived, answering the probe on the way.
    fn wait_for(&mut self, needle: &[u8]) {
        self.wait_from(0, needle);
    }

    /// Reads until `needle` has arrived at or after byte `from`, and
    /// returns where it ends.
    fn wait_from(&mut self, from: usize, needle: &[u8]) -> usize {
        let deadline = Instant::now() + Duration::from_secs(120);
        let mut answered = has(&self.seen, b"\x1b[c");
        let found = |seen: &[u8]| {
            seen.get(from..)
                .and_then(|s| s.windows(needle.len()).position(|w| w == needle))
                .map(|at| from + at + needle.len())
        };
        loop {
            if let Some(end) = found(&self.seen) {
                return end;
            }
            assert!(
                Instant::now() < deadline,
                "no {:?} in {} bytes, ending {:?}",
                String::from_utf8_lossy(needle),
                self.seen.len(),
                String::from_utf8_lossy(&self.seen[self.seen.len().saturating_sub(300)..])
            );
            if let Ok(chunk) = self.chunks.recv_timeout(Duration::from_millis(100)) {
                self.seen.extend_from_slice(&chunk);
            }
            if !answered && has(&self.seen, b"\x1b[c") {
                self.pty.write_all(PROBE_REPLY).unwrap();
                answered = true;
            }
        }
    }

    /// Answers the probe, and waits for nothing after it.
    #[cfg(debug_assertions)]
    fn answer(&mut self) {
        self.wait_for(b"\x1b[c");
        self.send(PROBE_REPLY);
    }

    /// Waits for the first frame, ended by the status line and the end of
    /// its update, and returns where it ends.
    fn first_frame(&mut self) -> usize {
        let status = self.wait_from(0, b" quit");
        self.wait_from(status, b"\x1b[?2026l")
    }

    fn send(&mut self, bytes: &[u8]) {
        self.pty.write_all(bytes).unwrap();
    }

    fn trace(&self) -> String {
        std::fs::read_to_string(&self.trace).unwrap_or_default()
    }

    /// Waits for the trace to hold `n` lines naming `what`.
    fn wait_trace(&mut self, what: &str, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(120);
        while self.trace().matches(what).count() < n {
            assert!(Instant::now() < deadline, "no {what} in:\n{}", self.trace());
            if let Ok(chunk) = self.chunks.recv_timeout(Duration::from_millis(100)) {
                self.seen.extend_from_slice(&chunk);
            }
        }
    }

    /// Waits for the pane to end. One still running after [`ENDS_WITHIN`]
    /// is killed, and the test fails with its trace: a hang must not hold
    /// [`ONE_AT_A_TIME`] until the job's own limit.
    fn exit(&mut self) -> std::process::ExitStatus {
        let ends = Instant::now() + ENDS_WITHIN;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                return status;
            }
            if Instant::now() >= ends {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!(
                    "the pane did not end within {ENDS_WITHIN:?}:\n{}",
                    self.trace()
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Writes `bytes` while the pane reads nothing, as far as the terminal
    /// keeps them, and fails if it keeps less: a blocking write would wait
    /// for the pane for ever.
    fn send_unread(&mut self, bytes: &[u8]) {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let ends = Instant::now() + Duration::from_secs(10);
        for (at, byte) in bytes.iter().enumerate() {
            loop {
                let mut fds = [PollFd::new(&self.pty, PollFlags::OUT)];
                let soon = Timespec::try_from(Duration::from_millis(50)).unwrap();
                if matches!(poll(&mut fds, Some(&soon)), Ok(n) if n > 0) {
                    break;
                }
                assert!(
                    Instant::now() < ends,
                    "the terminal kept {at} of {} bytes the pane did not read",
                    bytes.len()
                );
            }
            self.pty.write_all(std::slice::from_ref(byte)).unwrap();
        }
    }

    fn finish(mut self) -> (std::process::ExitStatus, Vec<u8>, String) {
        let status = self.exit();
        while let Ok(chunk) = self.chunks.recv_timeout(Duration::from_millis(300)) {
            self.seen.extend_from_slice(&chunk);
        }
        let trace = self.trace();
        (status, std::mem::take(&mut self.seen), trace)
    }
}

/// A test that fails with its pane still running ends it, so the next one
/// runs alone.
impl Drop for Pane {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The dashboard fixture laid out as the pane lays it out for this
/// terminal.
struct Dashboard {
    painter: tiles_mcp::card::EnginePainter,
    call: tiles_mcp::card::Call,
    look: tiles_mcp::card::Look,
    laid: tiles_mcp::card::Laid,
    order: Vec<usize>,
}

impl Dashboard {
    fn new() -> Self {
        Self::of(&std::fs::read_to_string(fixture("dashboard.json")).unwrap())
    }

    /// The call `json` laid out as the pane lays it out for this terminal.
    fn of(json: &str) -> Self {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: Instant| -> Result<_, String> {
            Err("the fixture holds its rows".into())
        };
        let call = tiles_mcp::card::Call::read(json, &painter, &refuse).unwrap();
        let look = tiles_mcp::card::Look {
            theme: tiles_engine::Theme::default(),
            term_cols: COLS,
            cell_px: (f32::from(CELL.0), f32::from(CELL.1)),
            ..tiles_mcp::card::Look::default()
        };
        let (laid, order) = call.lay_out_pane(&call.intents, &painter, &look).unwrap();
        Self {
            painter,
            call,
            look,
            laid,
            order,
        }
    }

    /// The intent of the card drawn as `form`, and the card.
    fn card(&self, form: &str) -> (&tiles_intent::Intent, &tiles_mcp::card::LaidCard) {
        let k = self
            .call
            .intents
            .iter()
            .position(|i| i.form == form)
            .unwrap();
        let card = self
            .laid
            .cards
            .iter()
            .filter(|c| c.align.is_some())
            .zip(&self.order)
            .find(|(_, i)| **i == k)
            .unwrap()
            .0;
        (&self.call.intents[k], card)
    }
}

/// Device pixel `x`, `y` of `card` on the pane.
fn on_pane(card: &tiles_mcp::card::LaidCard, x: i32, y: i32) -> (u32, u32) {
    (
        u32::from(card.at.0) * u32::from(CELL.0) + u32::try_from(x).unwrap(),
        u32::from(card.at.1) * u32::from(CELL.1) + u32::try_from(y).unwrap(),
    )
}

/// The middle of the bar chart's first bar, in device pixels, laid out as
/// the pane lays it out for this terminal.
fn first_bar() -> (u32, u32) {
    let board = Dashboard::new();
    let (_, card) = board.card("bar");
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    )
}

/// The middle of the first mark of the card drawn as `form`, in device
/// pixels on the pane.
fn first_mark(board: &Dashboard, form: &str) -> (u32, u32) {
    let (_, card) = board.card(form);
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    )
}

/// The update lines of kind `kind` in a trace.
fn updates<'a>(trace: &'a str, kind: &str) -> Vec<&'a str> {
    let needle = format!("kind={kind} bytes=");
    trace.lines().filter(|l| l.contains(&needle)).collect()
}

/// A pointer an SGR pixel report places at `x`, `y`; the report is 1-based.
fn report(button: u8, x: u32, y: u32, end: char) -> Vec<u8> {
    format!("\x1b[<{button};{};{}{end}", x + 1, y + 1).into_bytes()
}

#[test]
fn a_hover_sends_only_the_overlay_and_a_click_sends_only_the_cards_it_focuses() {
    let (x, y) = first_bar();
    let mut pane = Pane::start("dashboard", &fixture("dashboard.json"), &[]);
    let first_frame = pane.first_frame();
    // SGR pixel reports are 1-based.
    pane.send(format!("\x1b[<35;{};{}M", x + 1, y + 1).as_bytes());
    let hovered = pane.wait_from(first_frame, b"\x1b[?2026l");
    let hover = pane.seen[first_frame..hovered].to_vec();
    pane.send(format!("\x1b[<0;{};{}M\x1b[<0;{};{}m", x + 1, y + 1, x + 1, y + 1).as_bytes());
    pane.wait_trace("kind=click bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        out.starts_with(b"\x1b[?1049h"),
        "the pane takes the alternate screen"
    );
    assert!(
        has(&out, b"\x1b[?1003h\x1b[?1006h\x1b[?1016h"),
        "every motion, in pixels"
    );
    assert!(out.ends_with(LEAVE), "the screen comes back last");
    // The first frame sends nine pictures: the heading and eight cards.
    assert!(trace.contains("kind=first bytes="), "{trace}");
    assert!(trace.contains("cards=9"), "{trace}");
    // The hover sends one picture, the overlay, above the cards, and no card.
    assert!(has(&hover, b"i=6999990,p=1,"), "the overlay is sent");
    assert!(!has(&hover, b"i=700"), "no card is sent again on hover");
    assert!(has(&hover, b",z=2,"));
    let line = trace
        .lines()
        .find(|l| l.contains("kind=hover bytes"))
        .unwrap();
    let bytes: usize = line
        .split("bytes=")
        .nth(1)
        .unwrap()
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(bytes < 64 * 1024, "{line}");
    // The first frame lays the page colour under everything, below the
    // text: the middle of three by three pixels, so kitty's filtering
    // fades no edge of the window.
    assert!(
        has(
            &out,
            b"i=6999980,p=1,s=3,v=3,x=1,y=1,w=1,h=1,c=200,r=60,z=-1073741825"
        ),
        "the page"
    );
    // Clicking Germany's bar focuses Germany: the lollipop, which named
    // Spain, now names Germany; the bar, the columns and the lines, which
    // already named it, take the focus ring and dim their other marks; and
    // the heading takes the chip. The stacked bars colour by method and the
    // scorecards hold no region: they stay.
    let click = trace
        .lines()
        .find(|l| l.contains("kind=click bytes"))
        .unwrap();
    assert!(click.ends_with("cards=5"), "{click}");
    assert!(
        has(&out, "region = Germany".as_bytes()),
        "the status line names the selection"
    );
    for kind in [
        "rss kb=",
        "cpu ms=",
        "read bytes=",
        "begin update=1 kind=first",
    ] {
        assert!(trace.contains(kind), "{kind} in {trace}");
    }
}

#[test]
fn a_click_keeps_the_tooltip_on_the_mark_still_under_the_pointer() {
    let (x, y) = first_bar();
    let mut pane = Pane::start("click-tooltip", &fixture("dashboard.json"), &[]);
    let first_frame = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let hovered = pane.wait_from(first_frame, b"\x1b[?2026l");
    // Click without moving: Germany is focused and the bar under the
    // pointer keeps its tooltip, whose hint now says a click clears it.
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    let clicked = pane.wait_from(hovered, b"\x1b[?2026l");
    let click = pane.seen[hovered..clicked].to_vec();
    // Click again: the focus clears and the tooltip stays.
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    let cleared = pane.wait_from(clicked, b"\x1b[?2026l");
    let clear = pane.seen[clicked..cleared].to_vec();
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");

    let clicks: Vec<&str> = trace
        .lines()
        .filter(|l| l.contains("kind=click bytes"))
        .collect();
    assert_eq!(clicks.len(), 2, "{trace}");
    // Focusing and clearing change the same cards back and forth.
    assert!(clicks[0].ends_with("cards=5"), "{}", clicks[0]);
    assert!(clicks[1].ends_with("cards=5"), "{}", clicks[1]);

    // The first click places the bar's tooltip again, as the other overlay
    // id, above the cards, and deletes the one the hover placed.
    assert!(
        has(&click, b"i=6999991,p=1,"),
        "the tooltip is placed again"
    );
    assert!(has(&click, b",z=2,"));
    assert!(has(&click, b"\x1b_Ga=d,d=I,q=2,i=6999990\x1b\\"));
    let placed = click
        .windows(b"i=6999991,p=1,".len())
        .position(|w| w == b"i=6999991,p=1,")
        .unwrap();
    let last_card = click
        .windows(b"i=700".len())
        .rposition(|w| w == b"i=700")
        .unwrap();
    assert!(last_card < placed, "the tooltip goes above the new cards");
    // The second places it back under the first id.
    assert!(has(&clear, b"i=6999990,p=1,"));
    assert!(has(&clear, b"\x1b_Ga=d,d=I,q=2,i=6999991\x1b\\"));
    assert_eq!(
        trace.matches("kind=click card=overlay").count(),
        2,
        "each click draws the tooltip again: {trace}"
    );
}

#[test]
fn a_click_on_the_focused_value_on_another_card_clears_the_focus() {
    let board = Dashboard::new();
    let (column, card) = board.card("column");
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    let x = column.column("x").unwrap();
    assert_eq!(column.table.rows[hit.row.unwrap()][x].label(), "Germany");
    let (cx, cy) = first_mark(&board, "column");
    let (bx, by) = first_bar();
    let mut pane = Pane::start("focus-elsewhere", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    // Focus Germany on the bar chart, then click Germany on the columns.
    pane.send(&[report(0, bx, by, 'M'), report(0, bx, by, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    pane.send(&[report(0, cx, cy, 'M'), report(0, cx, cy, 'm')].concat());
    pane.wait_trace("kind=click bytes", 2);
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let clicks = updates(&trace, "click");
    assert_eq!(clicks.len(), 2, "{trace}");
    // The second click clears the focus: the four cards and the heading go
    // back, as a second click on the bar itself does.
    assert!(clicks[0].ends_with("cards=5"), "{}", clicks[0]);
    assert!(clicks[1].ends_with("cards=5"), "{}", clicks[1]);
}

/// A dumbbell and a 100% bar, whose rows each follow a highlight, under the
/// fixture's scorecards. Every first dot of the dumbbell stands at one value
/// and the bar's rows part at opposite ends, so a row that moved would put
/// another value under the pointer: a click on empty space clears a focus
/// too, and would hide the fault.
fn ordered_by_highlight() -> String {
    let text = std::fs::read_to_string(fixture("dashboard.json")).unwrap();
    let mut call: serde_json::Value = serde_json::from_str(&text).unwrap();
    call["rows"] = serde_json::json!([[
        {
            "v": 1, "form": "dumbbell", "title": "Refunds got slower",
            "claim": { "kind": "compare", "tone": "bad" },
            "fields": { "x": "queue", "lo": "before", "hi": "after" }, "highlight": ["Refunds"],
            "data": { "rows": [
                { "queue": "Billing", "before": 20, "after": 2 },
                { "queue": "Refunds", "before": 20, "after": 35 },
                { "queue": "Access", "before": 20, "after": 36 },
                { "queue": "Orders", "before": 20, "after": 8 },
            ] },
        },
        {
            "v": 1, "form": "stacked-100-bar", "title": "Chat takes over",
            "claim": { "kind": "share", "tone": "good" },
            "fields": { "x": "team", "y": "tickets", "series": "channel" },
            "data": { "rows": [
                { "team": "North", "channel": "Chat", "tickets": 9 },
                { "team": "North", "channel": "Mail", "tickets": 1 },
                { "team": "South", "channel": "Chat", "tickets": 1 },
                { "team": "South", "channel": "Mail", "tickets": 9 },
                { "team": "West", "channel": "Chat", "tickets": 4 },
                { "team": "West", "channel": "Mail", "tickets": 6 },
            ] },
        },
    ]]);
    call.to_string()
}

// ADR-078: a focus moves no row, so a second click at the same pixel hits the
// focused mark and clears it, on every mark of a card whose call orders its
// rows by what it names.
#[test]
fn a_second_click_without_moving_clears_the_focus_on_a_dumbbell_and_a_100_bar() {
    let json = ordered_by_highlight();
    let board = Dashboard::of(&json);
    let dir = std::env::temp_dir().join(format!("tiles-pane-ordered-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let call = dir.join("call.json");
    std::fs::write(&call, &json).unwrap();
    let mut pane = Pane::start("second-click", &call, &[]);
    let mut at = pane.first_frame();
    let mut clicks = 0;
    for (form, role) in [("dumbbell", "x"), ("stacked-100-bar", "series")] {
        let (intent, card) = board.card(form);
        let name = &intent.fields[role];
        let column = intent.column(role).unwrap();
        for hit in tiles_engine::hit::hit_map(&card.scene, board.look.scale) {
            let value = intent.table.rows[hit.row.unwrap()][column].label();
            let (x, y) = on_pane(
                card,
                i32::midpoint(hit.left, hit.right),
                i32::midpoint(hit.top, hit.bottom),
            );
            let click = [report(0, x, y, 'M'), report(0, x, y, 'm')].concat();
            let focused = format!("{name} = {value}");
            pane.send(&report(35, x, y, 'M'));
            at = pane.wait_from(at, b"\x1b[?2026l");
            for (n, shown) in [(1, true), (2, false)] {
                pane.send(&click);
                clicks += 1;
                pane.wait_trace("kind=click bytes", clicks);
                let end = pane.wait_from(at, b"\x1b[?2026l");
                let says = pane.seen[at..end].to_vec();
                at = end;
                assert_eq!(
                    has(&says, focused.as_bytes()),
                    shown,
                    "{form}, click {n} on {value}"
                );
                assert_eq!(
                    has(&says, format!("{name} = ").as_bytes()),
                    shown,
                    "{form}, click {n} on {value} focused another"
                );
                // The mark is still under the pointer, so its tooltip is
                // placed again.
                assert_eq!(
                    pane.trace().matches("kind=click card=overlay").count(),
                    clicks,
                    "{form}, click {n} on {value} left the mark"
                );
            }
        }
    }
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert_eq!(clicks, 2 * (4 * 2 + 3 * 2), "{trace}");
    for click in updates(&trace, "click") {
        assert!(
            click.ends_with("cards=2"),
            "its card and the heading: {click}"
        );
    }
}

#[test]
fn sigint_gives_the_screen_back() {
    let mut pane = Pane::start("sigint", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    let pid = pane.child.id().to_string();
    let killed = std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status()
        .unwrap();
    assert!(killed.success());
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
}

#[cfg(debug_assertions)]
#[test]
fn a_panic_gives_the_screen_back_before_its_message() {
    let mut pane = Pane::start(
        "panic",
        &fixture("dashboard.json"),
        &[("TILES_PANE_TEST_PANIC", "1")],
    );
    pane.wait_for(b"panicked");
    let (status, out, _) = pane.finish();
    assert!(!status.success());
    let leave = out.windows(LEAVE.len()).position(|w| w == LEAVE).unwrap();
    let panic = out.windows(8).position(|w| w == b"panicked").unwrap();
    assert!(
        leave < panic,
        "the screen comes back before the message prints"
    );
    assert_eq!(
        out.windows(LEAVE.len()).filter(|w| *w == LEAVE).count(),
        1,
        "and only once"
    );
}

#[cfg(debug_assertions)]
#[test]
fn the_stress_grid_redraws_one_picture_per_scroll_step() {
    let mut pane = Pane::start("stress", &fixture("table-stress.json"), &[]);
    pane.first_frame();
    pane.send(b"\x1b[<65;20;20M");
    pane.wait_trace("kind=scroll bytes", 1);
    pane.send(b"\x1b[B");
    pane.wait_trace("kind=scroll bytes", 2);
    pane.send(b"\x03");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    assert_eq!(trace.matches("kind=scroll bytes").count(), 2, "{trace}");
    assert!(
        trace
            .lines()
            .filter(|l| l.contains("kind=scroll bytes"))
            .all(|l| l.ends_with("cards=1"))
    );
    assert!(has(&out, "rows 3–42 of 120".as_bytes()));
}

#[test]
fn without_a_terminal_the_pane_refuses_and_writes_nothing() {
    let out = std::process::Command::new(TILES)
        .args(["pane", fixture("dashboard.json").to_str().unwrap()])
        .env(
            "TILES_CACHE_DIR",
            std::env::temp_dir().join("tiles-pane-noterm"),
        )
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(out.stdout, b"");
    assert!(String::from_utf8_lossy(&out.stderr).contains("needs a terminal"));
}

#[test]
fn a_resize_lays_every_card_out_again_and_draws_it_from_nothing() {
    let mut pane = Pane::start("resize", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    pane.pty.resize(size(ROWS, COLS - 40)).unwrap();
    pane.wait_trace("kind=resize bytes", 1);
    let cleared = pane.wait_from(first, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[2J");
    pane.wait_from(cleared, b"\x1b[?2026l");
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let resize = trace
        .lines()
        .find(|l| l.contains("kind=resize bytes"))
        .unwrap();
    assert!(resize.ends_with("cards=9"), "{resize}");
}

/// How long the first frame waited for the split's size, as the trace says.
#[cfg(debug_assertions)]
fn waited_ms(trace: &str) -> f64 {
    trace
        .lines()
        .find_map(|l| l.split(" size waited_ms=").nth(1)?.split(' ').next())
        .unwrap_or_else(|| panic!("no size line in:\n{trace}"))
        .parse()
        .unwrap()
}

// ADR-073: Rex starts a split at 24 rows of 80 columns and tells its real
// size about 400 ms later, in two steps 42 ms apart (size.rs's tests keep that
// timing). Here the steps are 20 ms apart: two resizes on a Mac take some
// 12 ms more than the sleep between them. The pane draws once the size has
// stayed for 60 ms, so a try whose steps still came 50 ms or more apart told
// two sizes, and the pane rightly drew the first: such a try proves nothing
// and is made again.
#[cfg(debug_assertions)]
#[test]
fn a_split_told_its_size_late_is_first_drawn_at_that_size() {
    /// The pane's 60 ms, less what a signal may take to arrive.
    const APART: Duration = Duration::from_millis(50);
    let mut gaps = Vec::new();
    for _ in 0..5 {
        let line = Line::new();
        let mut pane = Pane::start(
            "late-size",
            &fixture("dashboard.json"),
            &[
                ("TILES_TEST_AGENT", line.address.as_str()),
                ("TILES_TEST_SIZE", "24x80"),
            ],
        );
        pane.answer();
        std::thread::sleep(Duration::from_millis(300));
        while let Ok(chunk) = pane.chunks.try_recv() {
            pane.seen.extend_from_slice(&chunk);
        }
        assert!(
            !has(&pane.seen, b"i=700"),
            "a card drawn at a size not told"
        );
        let told = Instant::now();
        pane.pty.resize(size(50, 100)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
        pane.pty.resize(size(ROWS, 120)).unwrap();
        let gap = told.elapsed();
        pane.first_frame();
        pane.send(b"q");
        let (status, out, trace) = pane.finish();
        assert!(status.success(), "{status:?}");
        if gap >= APART {
            gaps.push(gap);
            continue;
        }
        assert!(has(&out, b"\x1b[60;1H\x1b[2K"), "the status line's row");
        for row in [24, 50] {
            let at = format!("\x1b[{row};1H\x1b[2K");
            assert!(
                !has(&out, at.as_bytes()),
                "a frame {row} rows tall, the sizes told {gap:?} apart:\n{trace}"
            );
        }
        assert!(updates(&trace, "resize").is_empty(), "{trace}");
        return;
    }
    panic!("no try told both sizes within {APART:?}: {gaps:?}");
}

// A terminal that never says another size is drawn at once, unless the pane
// is in a split and the size is the one a terminal starts with.
#[cfg(debug_assertions)]
#[test]
fn a_pane_never_resized_waits_for_its_size_only_in_a_split_of_the_first_size() {
    let first = Line::new();
    let second = Line::new();
    for (name, env, waits) in [
        (
            "told",
            vec![("TILES_TEST_AGENT", first.address.as_str())],
            false,
        ),
        ("window", vec![("TILES_TEST_SIZE", "24x80")], false),
        (
            "untold",
            vec![
                ("TILES_TEST_AGENT", second.address.as_str()),
                ("TILES_TEST_SIZE", "24x80"),
            ],
            true,
        ),
    ] {
        let mut pane = Pane::start(name, &fixture("dashboard.json"), &env);
        pane.wait_for(b"\x1b[?2026l");
        pane.send(b"q");
        let (status, _, trace) = pane.finish();
        assert!(status.success(), "{status:?}");
        let waited = waited_ms(&trace);
        if waits {
            assert!((590.0..1200.0).contains(&waited), "{name}: {waited}");
        } else {
            assert!(waited < 5.0, "{name}: {waited}");
        }
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_pane_that_waits_for_its_size_still_ends_on_a_signal() {
    let line = Line::new();
    let mut pane = Pane::start(
        "late-size-term",
        &fixture("dashboard.json"),
        &[
            ("TILES_TEST_AGENT", line.address.as_str()),
            ("TILES_TEST_SIZE", "24x80"),
        ],
    );
    pane.answer();
    std::thread::sleep(Duration::from_millis(50));
    let pid = pane.child.id().to_string();
    let killed = std::process::Command::new("kill")
        .args(["-TERM", &pid])
        .status()
        .unwrap();
    assert!(killed.success());
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    assert!(!has(&out, b"i=700"), "nothing is drawn on the way out");
}

/// The text of the status line in the last update of `out`, its colours left
/// out.
fn status_line(out: &[u8]) -> String {
    let text = String::from_utf8_lossy(out);
    let Some(at) = text.rfind("tiles pane") else {
        return String::new();
    };
    let mut plain = String::new();
    let mut rest = text[at..].chars();
    while let Some(c) = rest.next() {
        if c != '\x1b' {
            plain.push(c);
        } else if rest.next() == Some('[')
            && rest.by_ref().find(char::is_ascii_alphabetic) == Some('l')
        {
            break;
        }
    }
    plain
}

// A click that hit no mark, and one that only gave the pane the keyboard, say
// so; neither claims a pick, and one that did both picks.
#[test]
fn a_click_that_picked_nothing_says_why_on_the_status_line() {
    let (x, y) = first_bar();
    let mut pane = Pane::start("no-mark", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    assert!(has(&pane.seen[..first], b"\x1b[?1004h"), "focus reports");
    let line = status_line(&pane.seen);
    assert!(line.contains("click a mark to focus it"), "{line}");
    pane.send(&[report(0, 1, 1, 'M'), report(0, 1, 1, 'm')].concat());
    let missed = pane.wait_from(first, b"\x1b[?2026l");
    let line = status_line(&pane.seen[first..missed]);
    assert!(line.contains("no mark there"), "{line}");
    assert!(!line.contains("focused"), "{line}");
    // Away, and back: where no terminal keeps a press, that is not news,
    // and the line stays as it was (review round 3, item 11).
    pane.send(b"\x1b[O");
    pane.send(b"\x1b[I");
    let back = missed;
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    let picked = pane.wait_from(back, b"\x1b[?2026l");
    let line = status_line(&pane.seen[back..picked]);
    assert!(line.contains("region = Germany"), "{line}");
    assert!(!line.contains("keyboard now"), "{line}");
    // Empty space takes the focus off and says both.
    pane.send(&[report(0, 1, 1, 'M'), report(0, 1, 1, 'm')].concat());
    let cleared = pane.wait_from(picked, b"\x1b[?2026l");
    let line = status_line(&pane.seen[picked..cleared]);
    assert!(line.contains("no mark there, focus cleared"), "{line}");
    // A press that reached the pane as it took the keyboard, whichever came
    // first, is a pick and nothing else.
    for batch in [
        [b"\x1b[O\x1b[I".to_vec(), report(0, x, y, 'M')].concat(),
        [b"\x1b[O".to_vec(), report(0, x, y, 'M'), b"\x1b[I".to_vec()].concat(),
    ] {
        let from = pane.seen.len();
        pane.send(&batch);
        pane.wait_from(from, b"\x1b[?2026l");
        std::thread::sleep(Duration::from_millis(100));
        while let Ok(chunk) = pane.chunks.try_recv() {
            pane.seen.extend_from_slice(&chunk);
        }
        let line = status_line(&pane.seen[from..]);
        assert!(!line.contains("keyboard now"), "{line}");
    }
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(updates(&trace, "click").len(), 5, "{trace}");
}

// Rex keeps a press on an unfocused split to itself, so the pane says what a
// click will do there before it is made, in the line and in the tooltip.
#[test]
fn in_rex_an_unfocused_pane_says_its_first_click_only_reaches_the_pane() {
    let (x, y) = first_bar();
    let mut pane = Pane::start(
        "rex-focus",
        &fixture("dashboard.json"),
        &[("TERM_PROGRAM", "rex")],
    );
    let first = pane.first_frame();
    let line = status_line(&pane.seen);
    assert!(
        line.contains("click a mark to focus it, again if nothing happens"),
        "{line}"
    );
    pane.send(b"\x1b[O");
    let away = pane.wait_from(first, b"\x1b[?2026l");
    let line = status_line(&pane.seen[first..away]);
    assert!(
        line.contains("click the pane, then click a mark to focus it"),
        "{line}"
    );
    pane.send(&report(35, x, y, 'M'));
    let hovered = pane.wait_from(away, b"\x1b[?2026l");
    assert!(has(&pane.seen[away..hovered], b"i=6999990,p=1,"));
    // The press goes to Rex; the pane hears only that it has the keyboard.
    pane.send(b"\x1b[I");
    let here = pane.wait_from(hovered, b"\x1b[?2026l");
    let line = status_line(&pane.seen[hovered..here]);
    assert!(line.contains("the pane has the keyboard now"), "{line}");
    assert!(
        has(&pane.seen[hovered..here], b"i=6999991,p=1,"),
        "the tooltip says what a click does now"
    );
    pane.send(&report(0, x, y, 'M'));
    let picked = pane.wait_from(here, b"\x1b[?2026l");
    let line = status_line(&pane.seen[here..picked]);
    assert!(line.contains("region = Germany"), "{line}");
    // Away again with a pick: the line keeps the pick and says the same.
    pane.send(b"\x1b[O");
    let away = pane.wait_from(picked, b"\x1b[?2026l");
    let line = status_line(&pane.seen[picked..away]);
    assert!(
        line.contains("region = Germany") && line.contains("click the pane"),
        "{line}"
    );
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
}

// ADR-065: a click on a legend entry hides its series on that card only,
// and `r` shows it again.
#[test]
fn a_legend_click_hides_its_series_and_r_brings_it_back() {
    let board = Dashboard::new();
    let (stacked, card) = board.card("stacked-bar");
    let legend = board.painter.engine().legend(&card.scene, board.look.scale);
    let entry = legend
        .iter()
        .find(|l| l.label == "Card")
        .unwrap_or_else(|| panic!("a legend entry for Card in {legend:?}"));
    let method = stacked.table.index("method").unwrap();
    assert!(
        stacked
            .table
            .rows
            .iter()
            .any(|r| r[method].label() == "Card")
    );
    let (x, y) = on_pane(
        card,
        i32::midpoint(entry.left, entry.right),
        i32::midpoint(entry.top, entry.bottom),
    );
    let mut pane = Pane::start("legend", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    pane.send(b"r");
    pane.wait_trace("kind=reset bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let clicks = updates(&trace, "click");
    assert!(
        clicks[0].ends_with("cards=1"),
        "only the stacked bars: {trace}"
    );
    assert!(has(&out, b"1 hidden"), "the status line counts it");
    assert!(updates(&trace, "reset")[0].ends_with("cards=1"), "{trace}");
}

// ADR-065 and ADR-152: a click on the one series a card shows is refused
// on the status line and sends no card, though nothing was hidden on that
// card yet; the pane stays up, and its state checks (on in a debug build)
// hold on the redraws after it.
#[test]
fn a_click_on_a_cards_only_series_is_refused_and_the_pane_goes_on() {
    // The dashboard fixture with its stacked bars paid by card alone.
    let mut call: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let stacked = call["rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|r| r.as_array_mut().unwrap().iter_mut())
        .find(|c| c["form"] == "stacked-bar")
        .unwrap();
    stacked["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["method"] == "Card");
    let json = call.to_string();
    let board = Dashboard::of(&json);
    let (_, card) = board.card("stacked-bar");
    let legend = board.painter.engine().legend(&card.scene, board.look.scale);
    let entry = legend
        .iter()
        .find(|l| l.label == "Card")
        .unwrap_or_else(|| panic!("a legend entry for Card in {legend:?}"));
    let (x, y) = on_pane(
        card,
        i32::midpoint(entry.left, entry.right),
        i32::midpoint(entry.top, entry.bottom),
    );
    let dir = std::env::temp_dir().join(format!(
        "tiles-pane-call-only-series-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("call.json");
    std::fs::write(&path, &json).unwrap();
    let mut pane = Pane::start("only-series", &path, &[]);
    let first = pane.first_frame();
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    pane.wait_from(first, b"Card is the last series on its card");
    // A second refusal, then a sort of the same card, both on the state
    // the refusal left.
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 2);
    pane.send(b"s");
    pane.wait_trace("kind=sort bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}: {trace}");
    let clicks = updates(&trace, "click");
    assert_eq!(clicks.len(), 2, "{trace}");
    assert!(
        clicks.iter().all(|c| c.ends_with("cards=0")),
        "a refusal sends no card: {trace}"
    );
    assert!(!has(&out, b"hidden"), "nothing is counted hidden");
    assert!(!has(&out, b"panicked"), "no state check failed");
}

// ADR-065: `s` steps the order of the card under the pointer, sending that
// card alone; a card that ranks itself says so and sends nothing.
#[test]
fn s_sorts_the_card_under_the_pointer_and_a_ranked_card_says_it_keeps_its_order() {
    let board = Dashboard::new();
    let column = first_mark(&board, "column");
    let bar = first_mark(&board, "bar");
    let mut pane = Pane::start("sort", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    pane.send(&report(35, column.0, column.1, 'M'));
    let hovered = pane.wait_from(first, b"\x1b[?2026l");
    pane.send(b"s");
    pane.wait_trace("kind=sort bytes", 1);
    // The fixture's columns stand largest first already, so the first step
    // is smallest first.
    let sorted = pane.wait_from(hovered, b"smallest first");
    pane.send(&report(35, bar.0, bar.1, 'M'));
    pane.wait_from(sorted, b"\x1b[?2026l");
    pane.send(b"s");
    pane.wait_trace("kind=sort bytes", 2);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let sorts = updates(&trace, "sort");
    assert!(sorts[0].ends_with("cards=1"), "{trace}");
    assert!(sorts[1].ends_with("cards=0"), "{trace}");
    assert!(has(&out, b"a bar keeps its own order"));
}

// ADR-065: `d` on a card whose rows came with the call names what a drill
// needs and asks no source.
#[test]
fn d_on_a_card_with_rows_of_its_own_says_what_a_drill_needs() {
    let board = Dashboard::new();
    let (x, y) = first_mark(&board, "column");
    let mut pane = Pane::start("drill", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    pane.wait_from(first, b"\x1b[?2026l");
    pane.send(b"d");
    pane.wait_trace("kind=drill bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(updates(&trace, "drill")[0].ends_with("cards=0"), "{trace}");
    assert!(has(&out, b"Omni date field"));
}

// ADR-065: a card id opens the call the chart tool drew it from.
#[test]
fn a_card_id_opens_the_call_its_card_was_drawn_from() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-saved-card-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let call = dir.join("call.json");
    std::fs::write(
        &call,
        r#"{"v":1,"form":"column","title":"Germany places the most orders",
        "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
        "highlight":["Germany"],"data":{"rows":[{"region":"Germany","orders":5},
        {"region":"France","orders":3},{"region":"Spain","orders":2}]}}"#,
    )
    .unwrap();
    let drawn = std::process::Command::new(TILES)
        .args(["card", call.to_str().unwrap()])
        .env("TILES_CACHE_DIR", &cache)
        .env_remove("TILES_OMNI_URL")
        .env_remove("TILES_OMNI_API_KEY")
        .env_remove("OMNI_BASE_URL")
        .env_remove("OMNI_API_TOKEN")
        .output()
        .unwrap();
    assert!(drawn.status.success(), "{drawn:?}");
    let reply: serde_json::Value = serde_json::from_slice(&drawn.stdout).unwrap();
    let id = reply["card"].as_str().unwrap().to_string();
    let cache = cache.to_str().unwrap().to_string();
    let mut pane = Pane::start(
        "card-id",
        Path::new(&id),
        &[("TILES_CACHE_DIR", cache.as_str())],
    );
    pane.first_frame();
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(has(&out, format!("card {id}").as_bytes()));
    assert!(trace.contains("kind=first bytes="), "{trace}");
    assert!(trace.contains("cards=1"), "{trace}");
}
// ADR-135: the status line says when the pane read a waterfall's last row
// as its closing total, for a file and for a card the chart tool saved; a
// closing row the call names, or `false`, is read from nothing and says
// nothing.
#[test]
fn the_status_line_says_when_the_pane_read_a_closing_total() {
    const READ: &[u8] = b"Tiles drew the last row as the closing total";
    let dir = std::env::temp_dir().join(format!("tiles-pane-closing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let bridge = |total: Option<serde_json::Value>| {
        let mut call = serde_json::json!({
            "v": 1, "form": "waterfall", "title": "The bill rose to $153,000",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "step", "y": "usd" }, "unit": "usd",
            "data": { "rows": [
                { "step": "Last month", "usd": 120_000 }, { "step": "Compute", "usd": 41_000 },
                { "step": "Storage", "usd": 9_000 }, { "step": "Reserved", "usd": -12_000 },
                { "step": "Egress", "usd": -5_000 }, { "step": "This month", "usd": 153_000 } ] }
        });
        if let Some(t) = total {
            call["total"] = t;
        }
        call.to_string()
    };
    // The first frame ends with the status line; a note that leaves the
    // keys no room drops them (ADR-070), so wait for the line itself.
    let first_frame = |name: &str, input: &Path, env: &[(&str, &str)]| {
        let mut pane = Pane::start(name, input, env);
        let status = pane.wait_from(0, b"tiles pane\x1b[0m");
        pane.wait_from(status, b"\x1b[?2026l");
        pane.send(b"q");
        let (status, out, _) = pane.finish();
        assert!(status.success(), "{name}: {status:?}");
        out
    };
    for (name, total, says) in [
        ("closing-read", None, true),
        (
            "closing-named",
            Some(serde_json::json!("This month")),
            false,
        ),
        ("closing-steps", Some(serde_json::json!(false)), false),
    ] {
        let file = dir.join(format!("{name}.json"));
        std::fs::write(&file, bridge(total)).unwrap();
        let out = first_frame(name, &file, &[]);
        assert_eq!(has(&out, READ), says, "{name}");
    }
    // The same call drawn by the chart tool, then opened by its card id.
    let call = dir.join("card.json");
    std::fs::write(&call, bridge(None)).unwrap();
    let drawn = std::process::Command::new(TILES)
        .args(["card", call.to_str().unwrap()])
        .env("TILES_CACHE_DIR", &cache)
        .env_remove("TILES_OMNI_URL")
        .env_remove("TILES_OMNI_API_KEY")
        .env_remove("OMNI_BASE_URL")
        .env_remove("OMNI_API_TOKEN")
        .output()
        .unwrap();
    assert!(drawn.status.success(), "{drawn:?}");
    let reply: serde_json::Value = serde_json::from_slice(&drawn.stdout).unwrap();
    let id = reply["card"].as_str().unwrap().to_string();
    let cache = cache.to_str().unwrap().to_string();
    let out = first_frame(
        "closing-card",
        Path::new(&id),
        &[("TILES_CACHE_DIR", cache.as_str())],
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(has(&out, format!("card {id}").as_bytes()));
    assert!(has(&out, READ), "a saved card says it too");
}

#[test]
fn a_missing_card_id_is_refused_in_one_line() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-no-card-{}", std::process::id()));
    let out = std::process::Command::new(TILES)
        .args(["pane", "abc123"])
        .env("TILES_CACHE_DIR", &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "tiles pane: no card abc123 in the cache, or it was drawn before Tiles kept calls\n"
    );
}

// Definition of done 20: a refusal before the pane takes the screen goes
// to stderr in one clean line, whatever hostile text it echoes.
#[test]
fn a_refusal_that_echoes_hostile_text_is_one_clean_line() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-hostile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let corpus: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hostile/text.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let call = dir.join("call.json");
    // A NUL can be neither an argument nor a path.
    for e in corpus["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
        .filter(|e| !e.contains('\0'))
    {
        std::fs::write(
            &call,
            serde_json::json!({
                "v": 1, "form": "column", "title": "Orders by region",
                "fields": {"x": e, "y": "orders"},
                "data": {"rows": [{"region": "Germany", "orders": 5}]}
            })
            .to_string(),
        )
        .unwrap();
        let flag = format!("-{e}");
        for arg in [e, flag.as_str(), call.to_str().unwrap()] {
            let out = std::process::Command::new(TILES)
                .args(["pane", arg])
                .env("TILES_CACHE_DIR", dir.join("cache"))
                .env_remove("TILES_OMNI_URL")
                .env_remove("TILES_OMNI_API_KEY")
                .env_remove("OMNI_BASE_URL")
                .env_remove("OMNI_API_TOKEN")
                .stdin(std::process::Stdio::null())
                .output()
                .unwrap();
            let err = String::from_utf8_lossy(&out.stderr);
            assert_eq!(out.stdout, b"", "{e:?} {arg:?}");
            // A flag the pane has none of is a usage error: one reason line,
            // then where the help is, exit 2. Anything else is a refusal of
            // the call it names, one line, exit 1.
            let reason = if arg == flag {
                assert_eq!(out.status.code(), Some(2), "{e:?} {arg:?}: {err:?}");
                assert!(err.starts_with("tiles: "), "{e:?} {arg:?}: {err:?}");
                err.strip_suffix("\nSee tiles pane --help.\n")
                    .unwrap_or_else(|| panic!("{e:?} {arg:?}: {err:?}"))
            } else {
                assert_eq!(out.status.code(), Some(1), "{e:?} {arg:?}: {err:?}");
                assert!(err.starts_with("tiles pane: "), "{e:?} {arg:?}: {err:?}");
                err.strip_suffix('\n')
                    .unwrap_or_else(|| panic!("{e:?} {arg:?}: {err:?}"))
            };
            assert!(!reason.contains('\n'), "{e:?} {arg:?}: {err:?}");
            assert!(
                !reason.chars().any(tiles_intent::forbidden),
                "{e:?} {arg:?}: {err:?}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `tiles mcp` session in a terminal nothing can split, so opening a pane
/// starts no program; every other variable of this process is left out.
#[cfg(debug_assertions)]
struct Session {
    child: std::process::Child,
    replies: std::process::ChildStdout,
    heard: Vec<u8>,
    next: u64,
}

#[cfg(debug_assertions)]
impl Session {
    fn start(cache: &Path, omni_values: bool) -> Self {
        Self::start_with(
            cache,
            if omni_values {
                &[("TILES_OMNI_VALUES_TO_MODEL", "1")]
            } else {
                &[]
            },
        )
    }

    fn start_with(cache: &Path, env: &[(&str, &str)]) -> Self {
        let mut cmd = std::process::Command::new(TILES);
        cmd.arg("mcp")
            .env_clear()
            .env("HOME", cache.parent().unwrap())
            .env("TERM_PROGRAM", "vscode")
            .env("TILES_CACHE_DIR", cache)
            .env("TILES_COLS", COLS.to_string())
            .env("TILES_THEME", tiles_engine::Theme::default().name())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .envs(env.iter().copied());
        let mut child = cmd.spawn().unwrap();
        let replies = child.stdout.take().unwrap();
        Self {
            child,
            replies,
            heard: Vec::new(),
            next: 1,
        }
    }

    /// Calls `tool` and returns its text.
    fn call(&mut self, tool: &str, args: &serde_json::Value) -> String {
        self.ask(tool, args);
        self.reply()
    }

    /// Calls `tool`, whose text [`Self::reply`] reads.
    fn ask(&mut self, tool: &str, args: &serde_json::Value) {
        let request = serde_json::json!({
            "jsonrpc": "2.0", "id": self.next, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        });
        self.next += 1;
        let mut to = self.child.stdin.as_ref().unwrap();
        writeln!(to, "{request}").unwrap();
    }

    /// The text of the call asked last. A server that says nothing more
    /// within [`SAYS_WITHIN`] fails the test, with what it said so far.
    fn reply(&mut self) -> String {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let ends = Instant::now() + SAYS_WITHIN;
        let line = loop {
            if let Some(end) = self.heard.iter().position(|&b| b == b'\n') {
                break self.heard.drain(..=end).collect::<Vec<_>>();
            }
            let mut fds = [PollFd::new(&self.replies, PollFlags::IN)];
            let soon = Timespec::try_from(Duration::from_millis(50)).unwrap();
            if matches!(poll(&mut fds, Some(&soon)), Ok(n) if n > 0) {
                let mut chunk = [0; 1 << 12];
                let n = self.replies.read(&mut chunk).unwrap();
                assert!(
                    n > 0,
                    "the server ended, after {:?}",
                    String::from_utf8_lossy(&self.heard)
                );
                self.heard.extend_from_slice(&chunk[..n]);
                continue;
            }
            assert!(
                Instant::now() < ends,
                "the server said nothing more within {SAYS_WITHIN:?}, after {:?}",
                String::from_utf8_lossy(&self.heard)
            );
        };
        let reply: serde_json::Value = serde_json::from_slice(&line).unwrap();
        reply["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{reply}"))
            .to_string()
    }

    /// Draws the dashboard fixture and opens the pane on it; the pane, run
    /// as the user runs the command the result holds, in the directory `cwd`
    /// makes of the card's id.
    fn open_in(
        &mut self,
        name: &str,
        cache: &Path,
        cwd: impl FnOnce(&str) -> PathBuf,
    ) -> (Pane, String) {
        let fixture: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap())
                .unwrap();
        let drawn = self.call("chart", &fixture);
        let id = drawn
            .split("(id ")
            .nth(1)
            .unwrap_or_else(|| panic!("no card in {drawn}"))[..6]
            .to_string();
        let opened = self.call("pane_open", &serde_json::json!({ "card": id }));
        assert!(
            opened.starts_with("Tiles could not split VS Code"),
            "{opened}"
        );
        let line = opened.lines().find(|l| l.contains(" pane ")).unwrap();
        // Asked before the pane starts: from then on this test is its
        // terminal and owes it an answer to its probe, which no wait for the
        // server may hold up.
        let said = self.call("pane_state", &serde_json::json!({}));
        assert!(said.contains("has not started"), "{said}");
        let agent = line.rsplit(' ').next().unwrap();
        assert!(
            line.ends_with(&format!(" pane {id} --agent {agent}")),
            "{line}"
        );
        let pane = Pane::start(
            name,
            Path::new(&id),
            &[
                ("TILES_CACHE_DIR", cache.to_str().unwrap()),
                ("TILES_TEST_AGENT", agent),
                ("TILES_TEST_CWD", cwd(&id).to_str().unwrap()),
            ],
        );
        (pane, id)
    }

    fn open(&mut self, name: &str, cache: &Path) -> (Pane, String) {
        self.open_in(name, cache, |_| cache.parent().unwrap().to_path_buf())
    }
}

#[cfg(debug_assertions)]
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ADR-073: the agent opens the pane on a card it drew and reads what the
// user clicked there: the card, the column and the rows it sent itself, and
// none of the labels, with or without the opt-in for Omni's values.
#[cfg(debug_assertions)]
#[test]
fn the_agent_reads_a_click_by_its_rows_and_never_by_its_label() {
    let (x, y) = first_bar();
    for omni_values in [false, true] {
        let name = format!("agent-{omni_values}");
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("cache");
        let mut session = Session::start(&cache, omni_values);
        let nothing = serde_json::json!({});
        let said = session.call("pane_state", &nothing);
        assert!(
            said.starts_with("This session has opened no pane"),
            "{said}"
        );
        let (mut pane, id) = session.open(&name, &cache);
        pane.first_frame();
        let said = session.call("pane_state", &nothing);
        assert!(said.ends_with("The user has picked nothing."), "{said}");
        let before = files(&dir);
        pane.send(
            &[
                report(35, x, y, 'M'),
                report(0, x, y, 'M'),
                report(0, x, y, 'm'),
            ]
            .concat(),
        );
        pane.wait_trace("kind=click bytes", 1);
        let said = session.call("pane_state", &nothing);
        assert!(said.contains(&format!("card {id}")), "{said}");
        assert!(said.contains(": focused a mark by region, row"), "{said}");
        for label in ["Germany", "France", "Spain", "Italy"] {
            let titles = said.matches('"').count();
            assert!(titles > 0);
            let unquoted: String = said.split('"').step_by(2).collect();
            assert!(!unquoted.contains(label), "{label} in {said}");
        }
        // Inbox 001: the same read by the card's id ends with the picks as
        // JSON keyed by that id, with no label in it either.
        let said = session.call("pane_state", &serde_json::json!({ "card": id }));
        let Some((_, json)) = said.rsplit_once("\nAs JSON: ") else {
            panic!("{said}");
        };
        let read: serde_json::Value = serde_json::from_str(json).unwrap();
        let card = &read[&id];
        assert_eq!(
            card.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["cards", "drill", "focus", "hidden", "sort", "title"]
        );
        assert_eq!(card["focus"]["column"], "region", "{json}");
        assert!(
            !card["focus"]["rows"].as_array().unwrap().is_empty(),
            "{json}"
        );
        assert_eq!(card["focus"]["labels"], serde_json::json!([]), "{json}");
        // The titles are the model's own words; nothing else names a region.
        let mut untitled = card.clone();
        untitled["title"] = serde_json::Value::Null;
        untitled["focus"]["title"] = serde_json::Value::Null;
        for label in ["Germany", "France", "Spain", "Italy"] {
            assert!(!untitled.to_string().contains(label), "{label} in {json}");
        }
        let other = session.call("pane_state", &serde_json::json!({ "card": "ffffff" }));
        assert!(other.contains("not card ffffff"), "{other}");
        assert!(files(&dir) == before, "a pick reached the disk");
        pane.send(b"q");
        let (status, _, trace) = pane.finish();
        assert!(status.success(), "{status:?}");
        // Being read writes nothing to the terminal and draws nothing.
        assert_eq!(updates(&trace, "agent").len(), 0, "{trace}");
        let said = session.call("pane_state", &nothing);
        assert!(said.starts_with("The user closed the pane"), "{said}");
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ADR-073: the server runs no program in tmux, whatever terminal that is in,
// and writes no file; the command it gives instead is the linked pane on that
// card, whose picks it reads.
#[cfg(debug_assertions)]
#[test]
fn in_tmux_the_server_opens_nothing_and_reads_the_pane_run_outside_it() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-pane-tmux-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (bin, cache) = (dir.join("bin"), dir.join("cache"));
    std::fs::create_dir_all(&bin).unwrap();
    let ran = dir.join("ran");
    for program in ["tmux", "kitten", "herdr", "rex", "wezterm", "ps"] {
        let path = bin.join(program);
        std::fs::write(&path, format!("#!/bin/sh\n: > '{}'\n", ran.display())).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut session = Session::start_with(
        &cache,
        &[
            ("PATH", bin.to_str().unwrap()),
            ("TERM", "screen-256color"),
            ("TERM_PROGRAM", "herdr"),
            ("HERDR_PANE_ID", "w1:p1"),
            ("KITTY_WINDOW_ID", "1"),
            ("KITTY_LISTEN_ON", "unix:/k"),
            ("TMUX", "/tmp/t,1,0"),
            ("TMUX_PANE", "%1"),
        ],
    );
    let chart: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let drawn = session.call("chart", &chart);
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    let before = files(&dir);
    let said = session.call("pane_open", &serde_json::json!({ "card": id }));
    let (reason, rest) = said.split_once("\n\n").unwrap();
    assert!(
        reason.starts_with("Tiles could not split tmux: tmux shows no pictures"),
        "{said}"
    );
    let line = rest.lines().next().unwrap();
    let agent = line.rsplit(' ').next().unwrap();
    assert!(
        line.ends_with(&format!(" pane {id} --agent {agent}")),
        "{line}"
    );
    assert!(files(&dir) == before, "a file was made, or a program run");
    assert!(!ran.exists());
    let mut pane = Pane::start(
        "tmux-outside",
        Path::new(&id),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", agent),
        ],
    );
    pane.first_frame();
    let (x, y) = first_bar();
    pane.send(
        &[
            report(35, x, y, 'M'),
            report(0, x, y, 'M'),
            report(0, x, y, 'm'),
        ]
        .concat(),
    );
    pane.wait_trace("kind=click bytes", 1);
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(said.contains(": focused a mark by region, row"), "{said}");
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(said.starts_with("The user closed the pane"), "{said}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-073, Grok b27: a terminal whose split command does not answer in time
// may have split all the same (iTerm2 did, behind a sheet of its own). The
// pane that starts in that split is what says so: the agent is told it is
// open, and is not given a command for a second one.
#[cfg(debug_assertions)]
#[test]
fn a_split_whose_command_never_answers_is_open_once_its_pane_starts() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-pane-unanswereds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (bin, cache) = (dir.join("bin"), dir.join("cache"));
    std::fs::create_dir_all(&bin).unwrap();
    let asked = dir.join("asked");
    // Rex, which splits, says what it was asked to run in the split, and
    // never answers.
    let rex = bin.join("rex");
    std::fs::write(
        &rex,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.part'\nmv '{0}.part' '{0}'\nexec sleep 60\n",
            asked.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&rex, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut session = Session::start_with(
        &cache,
        &[
            ("PATH", "/usr/bin:/bin"),
            ("TERM_PROGRAM", "rex"),
            ("REX_BLOCK", "b1"),
            ("REX_BIN_DIR", bin.to_str().unwrap()),
        ],
    );
    let chart: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let drawn = session.call("chart", &chart);
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    session.ask("pane_open", &serde_json::json!({ "card": id }));
    let start = Instant::now();
    let words = loop {
        if let Ok(words) = std::fs::read_to_string(&asked) {
            break words;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "rex was never run"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let words: Vec<&str> = words.lines().collect();
    assert_eq!(
        words[..6],
        ["split", "--block", "b1", "--split", "right", "--"]
    );
    let [.., "pane", card, "--agent", agent] = words[..] else {
        panic!("{words:?}");
    };
    assert_eq!(card, id);
    let mut pane = Pane::start(
        "unanswered",
        Path::new(&id),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", agent),
            ("TILES_TEST_CWD", dir.to_str().unwrap()),
        ],
    );
    pane.first_frame();
    let said = session.reply();
    assert_eq!(
        said,
        format!("The pane is open on card {id}, in a split to the right in Rex.")
    );
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(said.starts_with("The user closed the pane"), "{said}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-073: the pane shows the card the session drew, whatever stands under
// that card's id in the directory the split starts in.
#[cfg(debug_assertions)]
#[test]
fn a_file_named_like_the_card_is_not_shown_in_its_place() {
    for folder in [false, true] {
        let name = format!("shadow-{folder}");
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cwd = dir.join("project");
        std::fs::create_dir_all(&cwd).unwrap();
        let cache = dir.join("cache");
        let mut session = Session::start(&cache, false);
        let (mut pane, id) = session.open_in(&name, &cache, |id| {
            if folder {
                std::fs::create_dir(cwd.join(id)).unwrap();
            } else {
                std::fs::copy(fixture("table-stress.json"), cwd.join(id)).unwrap();
            }
            cwd.clone()
        });
        pane.first_frame();
        let said = session.call("pane_state", &serde_json::json!({}));
        let drawn: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap())
                .unwrap();
        let title = drawn["dashboard"]["title"].as_str().unwrap();
        assert!(
            said.starts_with(&format!("The pane is open on card {id}, \"{title}\"")),
            "{said}"
        );
        pane.send(b"q");
        let (status, _, _) = pane.finish();
        assert!(status.success(), "{status:?}");
        drop(session);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ADR-073: the open pane takes another card itself, in one update and with no
// other process, and what was picked on the one before is told as that one's.
#[cfg(debug_assertions)]
#[test]
fn opening_another_card_shows_it_in_the_same_pane() {
    let (x, y) = first_bar();
    let dir = std::env::temp_dir().join(format!("tiles-pane-replaceds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let mut session = Session::start(&cache, false);
    let (mut pane, old) = session.open("replaced", &cache);
    pane.first_frame();
    pane.send(&report(0, x, y, 'M'));
    pane.wait_trace("kind=click bytes", 1);
    let chart = serde_json::json!({
        "v": 1, "form": "column", "title": "Orders by week",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "week", "y": "orders" },
        "data": { "rows": [
            { "week": "W1", "orders": 4 }, { "week": "W2", "orders": 9 },
            { "week": "W3", "orders": 6 },
        ] },
    });
    let drawn = session.call("chart", &chart);
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    while let Ok(chunk) = pane.chunks.try_recv() {
        pane.seen.extend_from_slice(&chunk);
    }
    let from = pane.seen.len();
    let before = files(&dir);
    // This test is the pane's terminal, so it answers while the server waits.
    let opened = session.call("pane_open", &serde_json::json!({ "card": id }));
    assert!(
        opened.starts_with(&format!(
            "The pane now shows card {id}, in place of card {old}."
        )),
        "{opened}"
    );
    assert!(
        opened.contains(&format!("On card {old}, "))
            && opened.contains(": focused a mark by region, row"),
        "{opened}"
    );
    assert!(files(&dir) == before, "a file was made");
    let end = pane.wait_from(from, b"\x1b[?2026l");
    let update = pane.seen[from..end].to_vec();
    assert!(update.starts_with(b"\x1b[?2026h"), "one update");
    assert!(!has(&update, b"\x1b[2J"), "nothing is cleared first");
    let placed = update.windows(6).position(|w| w == b",p=1,s").unwrap();
    let dropped = update
        .windows(b"a=d,d=I,q=2,i=700".len())
        .position(|w| w == b"a=d,d=I,q=2,i=700")
        .unwrap();
    assert!(
        placed < dropped,
        "the new card is there before the old goes"
    );
    let line = status_line(&update);
    assert!(line.contains(&format!("card {id}")), "{line}");
    assert!(!line.contains("Germany"), "{line}");
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(
        said.starts_with(&format!(
            "The pane is open on card {id}, \"Orders by week\" (1 card). The user has picked \
             nothing."
        )),
        "{said}"
    );
    assert!(pane.child.try_wait().unwrap().is_none(), "the same process");
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    let said = session.call("pane_state", &serde_json::json!({}));
    assert_eq!(said, format!("The user closed the pane on card {id}."));
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(debug_assertions)]
impl Line {
    fn ask(&mut self, ask: &serde_json::Value) {
        writeln!(self.master, "{ask}").unwrap();
    }

    /// Whether the pane says something `wanted` takes within `within`.
    fn hears(&mut self, within: Duration, wanted: impl Fn(&serde_json::Value) -> bool) -> bool {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let start = Instant::now();
        while let Some(left) = within.checked_sub(start.elapsed()) {
            let left = Timespec::try_from(left).unwrap();
            let mut fds = [PollFd::new(&self.master, PollFlags::IN)];
            if poll(&mut fds, Some(&left)).unwrap() > 0 && wanted(&self.hear()) {
                return true;
            }
        }
        false
    }
}

// Review round 2: input that came with the order to show another card is
// read as the card is put in place, and the pane waits for no more of it
// before it answers the server again.
#[cfg(debug_assertions)]
#[test]
fn input_read_as_another_card_is_put_in_place_leaves_the_pane_answering() {
    use rustix::process::{Pid, Signal, WaitOptions, kill_process, waitpid};
    let (x, y) = first_bar();
    let dir = std::env::temp_dir().join(format!("tiles-pane-draineds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("config")).unwrap();
    let cache = dir.join("cache");
    let mut session = Session::start(&cache, false);
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let first = session.call("chart", &fixture);
    let first = first.split("(id ").nth(1).unwrap()[..6].to_string();
    let chart = serde_json::json!({
        "v": 1, "form": "column", "title": "Orders by week",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "week", "y": "orders" },
        "data": { "rows": [ { "week": "W1", "orders": 4 }, { "week": "W2", "orders": 9 } ] },
    });
    let next = session.call("chart", &chart);
    let next = next.split("(id ").nth(1).unwrap()[..6].to_string();
    drop(session);
    let mut line = Line::new();
    let mut pane = Pane::start(
        "drained",
        Path::new(&first),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", line.address.as_str()),
            ("TILES_TEST_CWD", dir.to_str().unwrap()),
            ("HOME", dir.to_str().unwrap()),
            ("XDG_CONFIG_HOME", dir.join("config").to_str().unwrap()),
        ],
    );
    pane.first_frame();
    let soon = Duration::from_secs(30);
    assert!(line.hears(soon, |s| s["say"] == "ready"), "no first frame");
    let pid = Pid::from_raw(i32::try_from(pane.child.id()).unwrap()).unwrap();
    kill_process(pid, Signal::STOP).unwrap();
    // Stopped, not just told to stop: what follows arrives together.
    waitpid(Some(pid), WaitOptions::UNTRACED).unwrap();
    pane.send(&report(35, x, y, 'M'));
    line.ask(&serde_json::json!({ "ask": "show", "n": 1, "card": next }));
    std::thread::sleep(Duration::from_millis(300));
    kill_process(pid, Signal::CONT).unwrap();
    assert!(
        line.hears(soon, |s| s["say"] == "shown" && s["n"] == 1),
        "card {next} was not shown"
    );
    line.ask(&serde_json::json!({ "ask": "state", "n": 2, "shared": [] }));
    let answered = line.hears(Duration::from_secs(10), |s| {
        s["say"] == "state" && s["n"] == 2 && s["card"] == next.as_str()
    });
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(answered, "the pane waited for input before it answered");
    assert!(status.success(), "{status:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every file under `dir` with its contents.
#[cfg(debug_assertions)]
fn files(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let path = e.path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            out.insert(path.clone(), std::fs::read(&path).unwrap_or_default());
        }
    }
    out
}

// ADR-073: a pane outlives the session that opened it and then idles: the
// line's end draws nothing and never spins it.
#[cfg(debug_assertions)]
#[test]
fn a_pane_whose_session_ends_stays_open_and_idle() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-orphans-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let mut session = Session::start(&cache, false);
    let (mut pane, _) = session.open("orphan", &cache);
    pane.first_frame();
    let began = pane.trace().matches(" begin ").count();
    let samples = |trace: &str| -> Vec<f64> {
        trace
            .lines()
            .filter_map(|l| l.split("cpu ms=").nth(1)?.parse().ok())
            .collect()
    };
    drop(session);
    // The first sample after it may hold the work of seeing it go.
    let before = samples(&pane.trace()).len();
    pane.wait_trace("cpu ms=", before + 3);
    let cpu = samples(&pane.trace());
    let idled = cpu[before + 2] - cpu[before];
    assert!(idled < 400.0, "the pane spun: {cpu:?}");
    assert_eq!(
        pane.trace().matches(" begin ").count(),
        began,
        "no more updates"
    );
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
}

#[test]
fn a_pane_given_a_line_that_is_gone_opens_without_one() {
    let mut pane = Pane::start(
        "no-agent",
        &fixture("dashboard.json"),
        &[("TILES_TEST_AGENT", "/dev/null:0000000000000001")],
    );
    pane.first_frame();
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(has(&out, b"line to the agent is gone"));
}

/// A server's end of a line, as ADR-073 gives it: a raw pseudo-terminal whose
/// window size is the token in its address.
#[cfg(debug_assertions)]
struct Line {
    master: std::fs::File,
    _slave: std::os::fd::OwnedFd,
    address: String,
}

#[cfg(debug_assertions)]
impl Line {
    fn new() -> Self {
        use rustix::fs::{Mode, OFlags};
        use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
        use rustix::termios::{OptionalActions, Winsize, tcgetattr, tcsetattr, tcsetwinsize};
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let path = ptsname(&master, Vec::new()).unwrap().into_string().unwrap();
        let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
        let slave = rustix::fs::open(path.as_str(), flags, Mode::empty()).unwrap();
        let mut raw = tcgetattr(&slave).unwrap();
        raw.make_raw();
        tcsetattr(&slave, OptionalActions::Now, &raw).unwrap();
        let size = Winsize {
            ws_row: 0x0102,
            ws_col: 0x0304,
            ws_xpixel: 0x0506,
            ws_ypixel: 0x0708,
        };
        tcsetwinsize(&slave, size).unwrap();
        Self {
            master: std::fs::File::from(master),
            _slave: slave,
            address: format!("{path}:0102030405060708"),
        }
    }

    /// Whether no pane took it: its window size is still its token.
    fn waits(&self) -> bool {
        let size = rustix::termios::tcgetwinsize(&self.master).unwrap();
        [size.ws_row, size.ws_col, size.ws_xpixel, size.ws_ypixel]
            == [0x0102, 0x0304, 0x0506, 0x0708]
    }

    /// The next thing the pane says. A pane that says nothing more within
    /// [`SAYS_WITHIN`] fails the test: the line is never closed, so a read
    /// would wait for it for ever.
    fn hear(&mut self) -> serde_json::Value {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let ends = Instant::now() + SAYS_WITHIN;
        let mut line = Vec::new();
        let mut byte = [0];
        loop {
            loop {
                let mut fds = [PollFd::new(&self.master, PollFlags::IN)];
                let soon = Timespec::try_from(Duration::from_millis(50)).unwrap();
                if matches!(poll(&mut fds, Some(&soon)), Ok(n) if n > 0) {
                    break;
                }
                assert!(
                    Instant::now() < ends,
                    "the pane said nothing more within {SAYS_WITHIN:?}, after {:?}",
                    String::from_utf8_lossy(&line)
                );
            }
            if self.master.read(&mut byte).unwrap() != 1 || byte == *b"\n" {
                break;
            }
            line.push(byte[0]);
        }
        serde_json::from_slice(&line).unwrap()
    }
}

// ADR-073: what Ghostty types into a split names no line; the split's
// environment does, and no program the pane starts gets it from there.
#[cfg(debug_assertions)]
#[test]
fn a_linked_pane_takes_the_line_in_its_environment_and_hands_it_to_no_child() {
    let mut line = Line::new();
    let mut pane = Pane::start(
        "linked",
        &fixture("dashboard.json"),
        &[("TILES_PANE_LINE", line.address.as_str())],
    );
    pane.first_frame();
    let hello = line.hear();
    assert!(!line.waits());
    assert!(
        hello.to_string().contains(&pane.child.id().to_string()),
        "{hello}"
    );
    #[cfg(target_os = "linux")]
    {
        let environ = std::fs::read(format!("/proc/{}/environ", pane.child.id())).unwrap();
        assert!(has(&environ, b"TILES_CACHE_DIR="));
        assert!(!has(&environ, b"0102030405060708"));
        assert!(!has(&environ, b"TILES_PANE_LINE"));
    }
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(!has(&out, b"line to the agent is gone"));
}

#[cfg(debug_assertions)]
#[test]
fn a_linked_pane_without_its_own_line_is_refused_and_takes_no_other() {
    let other = Line::new();
    let path = other.address.rsplit_once(':').unwrap().0;
    let stale = format!("{path}:0102030405060709");
    let shown = |flags: &[&str], address: Option<&str>| {
        let mut cmd = std::process::Command::new(TILES);
        cmd.arg("pane")
            .arg(fixture("dashboard.json"))
            .args(flags)
            .env_remove("TILES_PANE_LINE")
            .stdin(std::process::Stdio::null());
        if let Some(address) = address {
            cmd.env("TILES_PANE_LINE", address);
        }
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{address:?}");
        assert_eq!(out.stdout, b"", "{address:?}");
        String::from_utf8(out.stderr).unwrap()
    };
    for address in [
        None,
        Some(""),
        Some("/dev/null:0000000000000001"),
        Some("--trace"),
        Some(path),
        Some(stale.as_str()),
    ] {
        assert_eq!(
            shown(&["--linked"], address),
            "tiles pane: this pane's line to the agent is gone\n",
            "{address:?}"
        );
    }
    // The command's own address comes before the variable's, and without the
    // flag the variable names nothing.
    let own = ["--linked", "--agent", "/dev/null:0000000000000001"];
    assert_eq!(
        shown(&own, Some(&other.address)),
        "tiles pane: this pane's line to the agent is gone\n"
    );
    let unlinked = shown(&[], Some(&other.address));
    assert!(!unlinked.contains("line to the agent"), "{unlinked}");
    assert!(other.waits());
}

// ADR-013: neither the Omni host nor a digest of it is in a result.
#[cfg(debug_assertions)]
#[test]
fn no_pane_result_tells_the_sessions_omni_from_another() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-marks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut session = Session::start_with(
        &dir.join("cache"),
        &[
            ("TILES_OMNI_URL", "https://acme.omniapp.co"),
            ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
            (
                "TILES_OMNI_MODEL_ID",
                "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01",
            ),
        ],
    );
    let call: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let drawn = session.call("chart", &call);
    let id = &drawn.split("(id ").nth(1).unwrap()[..6];
    let opened = session.call("pane_open", &serde_json::json!({ "card": id }));
    let state = session.call("pane_state", &serde_json::json!({}));
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
    for said in [opened, state] {
        assert!(
            !said.contains("acme") && !said.contains("omniapp"),
            "{said}"
        );
        assert!(!said.contains("omni_planted"), "{said}");
        assert!(!said.contains("4f8c2a1e"), "{said}");
        assert!(
            said.split(|c: char| !c.is_ascii_hexdigit())
                .all(|run| run.len() < 32),
            "{said}"
        );
    }
}

/// A pane on a card with rows of its own that was asked for one of Omni's,
/// which never answers: the pane, its line, the Omni and the directory of its
/// cards.
#[cfg(debug_assertions)]
fn loading(name: &str) -> (Pane, Line, std::net::TcpListener, PathBuf) {
    let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cards = dir.join("cache");
    let cache = tiles_mcp::cache::Cache::open(&cards).unwrap();
    for (id, data) in [
        (
            "a1b2c3",
            r#"{"rows":[{"o.region":"Germany","o.revenue":5},{"o.region":"France","o.revenue":3}]}"#,
        ),
        (
            "d4e5f6",
            r#"{"omni":{"topic":"orders","fields":["o.region","o.revenue"]}}"#,
        ),
    ] {
        let data: serde_json::Value = serde_json::from_str(data).unwrap();
        let call = serde_json::json!({
            "v": 1, "form": "bar", "title": "Revenue by region",
            "claim": { "kind": "rank", "tone": "neutral" },
            "fields": { "x": "o.region", "y": "o.revenue" },
            "data": data,
        });
        cache
            .write_call(id, &serde_json::json!({ "call": call }))
            .unwrap();
    }
    // Connections wait in its backlog.
    let omni = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://127.0.0.1:{}", omni.local_addr().unwrap().port());
    let mut line = Line::new();
    let address = line.address.clone();
    let mut pane = Pane::start(
        name,
        Path::new("a1b2c3"),
        &[
            ("TILES_CACHE_DIR", cards.to_str().unwrap()),
            ("TILES_TEST_AGENT", &address),
            ("TILES_OMNI_URL", &url),
            ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
            ("TILES_OMNI_MODEL_ID", ""),
        ],
    );
    pane.first_frame();
    assert_eq!(line.hear()["say"], "hello");
    assert_eq!(line.hear()["say"], "ready");
    writeln!(
        line.master,
        r#"{{"ask":"omni","url":"{url}/api","model":null}}"#
    )
    .unwrap();
    writeln!(line.master, r#"{{"ask":"show","n":1,"card":"d4e5f6"}}"#).unwrap();
    assert_eq!(line.hear(), serde_json::json!({ "say": "taken", "n": 1 }));
    pane.wait_for("opening card d4e5f6…".as_bytes());
    (pane, line, omni, dir)
}

// ADR-073: a card that loads takes none of the ways out from the user.
#[cfg(debug_assertions)]
#[test]
fn while_another_card_loads_the_pane_ends_at_once_when_asked() {
    for way in ["q", "TERM", "HUP", "gone"] {
        let (mut pane, line, omni, dir) = loading(&format!("loading-{way}"));
        let asked = Instant::now();
        match way {
            "q" => pane.send(b"q"),
            "gone" => drop(line),
            signal => {
                let killed = std::process::Command::new("kill")
                    .args([format!("-{signal}"), pane.child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(killed.success());
            }
        }
        if way == "gone" {
            // Its server went, which leaves the pane to the user.
            std::thread::sleep(Duration::from_millis(300));
            assert!(pane.child.try_wait().unwrap().is_none());
            pane.send(b"q");
        }
        let status = pane.exit();
        let waited = asked.elapsed();
        assert!(status.success(), "{way}: {status:?}");
        assert!(waited < Duration::from_millis(1300), "{way}: {waited:?}");
        let (_, out, _) = pane.finish();
        assert!(out.ends_with(LEAVE), "{way}");
        drop(omni);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// The card on screen answers as before, its picks are the agent's to read, and
// a query that failed is not one another pane would do better.
#[cfg(debug_assertions)]
#[test]
fn while_another_card_loads_the_one_on_screen_answers() {
    let (mut pane, mut line, omni, dir) = loading("loading-live");
    let picked = |line: &mut Line, n: u32| {
        writeln!(line.master, r#"{{"ask":"state","n":{n},"shared":[]}}"#).unwrap();
        let said = line.hear();
        assert_eq!(
            (&said["say"], &said["card"]),
            (&"state".into(), &"a1b2c3".into())
        );
        said["report"]["picks"].as_array().unwrap().len()
    };
    assert_eq!(picked(&mut line, 2), 0);
    // Along the middle of the card until a bar was clicked.
    let mut n = 3;
    for y in (40..1200).step_by(24) {
        pane.send(&report(0, 900, y, 'M'));
        std::thread::sleep(Duration::from_millis(60));
        n += 1;
        if picked(&mut line, n) == 1 {
            break;
        }
    }
    assert_eq!(picked(&mut line, n + 1), 1, "no bar was clicked");
    pane.pty.resize(size(ROWS, COLS - 40)).unwrap();
    pane.wait_trace("kind=resize bytes", 1);
    let mut from = pane.seen.len();
    pane.send(&report(0, 4, 4, 'M'));
    from = pane.wait_from(from, "opening card d4e5f6…".as_bytes());
    // A second one is not asked for beside it.
    writeln!(
        line.master,
        r#"{{"ask":"show","n":{},"card":"a1b2c3"}}"#,
        n + 2
    )
    .unwrap();
    assert_eq!(line.hear()["say"], "taken");
    let refused = line.hear();
    assert_eq!(
        (&refused["say"], &refused["why"]),
        (&"kept".into(), &"another card is loading".into())
    );
    drop(omni);
    let kept = line.hear();
    assert_eq!(
        kept,
        serde_json::json!({
            "say": "kept", "n": 1, "elsewhere": false,
            "why": "its rows could not be fetched or drawn; draw the chart again with \
                    the chart tool to read why",
        })
    );
    pane.wait_from(from, b"not opened");
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    assert!(trace.contains("kind=click bytes"), "{trace}");
    let _ = std::fs::remove_dir_all(&dir);
}

// What the terminal sent before the pane left is not the shell's to read.
#[test]
fn a_report_on_its_way_as_the_pane_ends_is_typed_into_nothing() {
    use rustix::fs::{Mode, OFlags};
    use rustix::termios::{OptionalActions, tcgetattr, tcsetattr};
    let mut pane = Pane::start("in-flight", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    let path = rustix::pty::ptsname(&pane.pty, Vec::new())
        .unwrap()
        .into_string()
        .unwrap();
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::NONBLOCK;
    let next = rustix::fs::open(path.as_str(), flags, Mode::empty()).unwrap();
    // More than one read takes, so some of it is there as `q` is acted on.
    // A write that large reaches the terminal in parts, and one that came
    // after the pane threw its input away would be left: so all of it is
    // written while the pane is stopped, and only then does it go on.
    let mut sent = b"q".to_vec();
    // macOS keeps at most 1024 bytes (TTYHOG) of input not read yet, and
    // the pane is stopped, so the whole write must fit in that.
    let reports = if cfg!(target_os = "macos") { 300 } else { 1800 };
    sent.extend(b"\x1b[I".repeat(reports));
    let pid = pane.child.id().to_string();
    let signal = |name: &str| {
        let sent = std::process::Command::new("kill")
            .args([format!("-{name}"), pid.clone()])
            .status()
            .unwrap();
        assert!(sent.success());
    };
    signal("STOP");
    let stopped = Instant::now() + Duration::from_secs(10);
    while !std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid])
        .output()
        .is_ok_and(|ps| String::from_utf8_lossy(&ps.stdout).trim().starts_with('T'))
    {
        assert!(Instant::now() < stopped, "the pane did not stop");
        std::thread::sleep(Duration::from_millis(10));
    }
    pane.send_unread(&sent);
    signal("CONT");
    let status = pane.exit();
    assert!(status.success(), "{status:?}");
    // macOS revokes a session leader's terminal when it exits, so `next`
    // is no terminal any more there and what is left cannot be read: the
    // discard is checked off macOS only. The pane's trace does not record it.
    if !cfg!(target_os = "macos") {
        let mut raw = tcgetattr(&next).unwrap();
        raw.make_raw();
        tcsetattr(&next, OptionalActions::Now, &raw).unwrap();
        let mut left = [0u8; 256];
        assert_eq!(
            rustix::io::read(&next, &mut left),
            Err(rustix::io::Errno::AGAIN),
            "left for the next reader"
        );
    }
    let (_, out, _) = pane.finish();
    assert!(out.ends_with(LEAVE));
}

// A stopped pane's terminal is the shell's: no report reaches it as typed
// text, and the pane is drawn again when it goes on.
#[test]
fn a_stopped_pane_gives_the_screen_back_and_takes_it_again() {
    let mut pane = Pane::start("stopped", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    let signal = |pane: &Pane, name: &str| {
        let sent = std::process::Command::new("kill")
            .args([format!("-{name}"), pane.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    };
    signal(&pane, "TSTP");
    let left = pane.wait_from(first, LEAVE);
    std::thread::sleep(Duration::from_millis(200));
    let pid = pane.child.id().to_string();
    let ps = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid])
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&ps.stdout).trim().starts_with('T'),
        "{ps:?}"
    );
    assert!(
        !has(&pane.seen[left..], b"\x1b[?10"),
        "nothing is turned on while it is stopped"
    );
    signal(&pane, "CONT");
    for on in [
        &b"\x1b[?1049h"[..],
        b"\x1b[?1004h",
        b"\x1b[?1003h",
        b"\x1b[?1016h",
        b" quit",
        b"\x1b[?2026l",
    ] {
        pane.wait_from(left, on);
    }
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    assert_eq!(out.windows(LEAVE.len()).filter(|w| *w == LEAVE).count(), 2);
    assert_eq!(updates(&trace, "resize").len(), 1, "{trace}");
}

// ADR-013: a refusal of a fetched card may quote a row, so the server is told
// only that there was one; the user reads the rest on the pane's terminal.
#[cfg(debug_assertions)]
#[test]
fn a_fetched_cards_refusal_reaches_the_server_without_its_words() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-refusals-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, data, why) in [
        (
            "refused-omni",
            r#"{"omni":{"topic":"orders","fields":["o.region","o.revenue"]}}"#,
            &b"could not connect to Omni"[..],
        ),
        (
            "refused-warehouse",
            r#"{"warehouse":{"sql":"SELECT 1 FROM {{ ref('fct') }}","target":"dev"}}"#,
            b"no warehouse is configured",
        ),
    ] {
        let card = dir.join(format!("{name}.json"));
        let call = format!(
            r#"{{"v":1,"form":"column","title":"Revenue by region",
              "claim":{{"kind":"rank","tone":"good"}},
              "fields":{{"x":"o.region","y":"o.revenue"}},"data":{data}}}"#
        );
        std::fs::write(&card, call).unwrap();
        let mut line = Line::new();
        writeln!(
            line.master,
            r#"{{"ask":"omni","url":"https://127.0.0.1:9/api","model":null}}"#
        )
        .unwrap();
        let address = line.address.clone();
        let pane = Pane::start(
            name,
            &card,
            &[
                ("TILES_TEST_AGENT", &address),
                ("TILES_OMNI_URL", "https://127.0.0.1:9"),
                ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
                ("TILES_OMNI_MODEL_ID", ""),
            ],
        );
        assert_eq!(line.hear()["say"], "hello");
        assert_eq!(
            line.hear(),
            serde_json::json!({
                "say": "failed",
                "why": "its rows could not be fetched or drawn; draw the chart again with \
                        the chart tool to read why",
            })
        );
        let (status, out, _) = pane.finish();
        assert!(!status.success(), "{status:?}");
        assert!(has(&out, why), "{}", String::from_utf8_lossy(&out));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-073: a pane an agent opened reaches Omni only as its session does, and
// says which of the two is wrong, on its own terminal and to the server.
#[cfg(debug_assertions)]
#[test]
fn a_split_without_the_sessions_omni_login_says_so_to_the_agent() {
    const KEY: &str = "omni_planted_key_7Yq2xL9vR4";
    const MODEL: &str = "4f8c2a1e-0b7d-4c55-9a3e-2d1f6b8e9c01";
    const OTHER_MODEL: &str = "the Omni model limit in this split's environment is not the \
        agent's session's; set TILES_OMNI_MODEL_ID where the terminal starts to what the \
        session has, or unset it if the session has none";
    let dir = std::env::temp_dir().join(format!("tiles-pane-logins-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let card = dir.join("omni.json");
    std::fs::write(
        &card,
        r#"{"v":1,"form":"column","title":"Revenue by region",
          "claim":{"kind":"rank","tone":"good"},
          "fields":{"x":"orders.region","y":"orders.revenue"},
          "data":{"omni":{"topic":"orders","fields":["orders.region","orders.revenue"]}}}"#,
    )
    .unwrap();
    let said = r#"{"ask":"omni","url":"https://acme.omniapp.co/api","model":null}"#;
    let limited = &said.replace("null", &format!("\"{MODEL}\""));
    let mut cases = vec![
        (
            "no-limit",
            limited.as_str(),
            ["https://acme.omniapp.co", KEY, ""],
            OTHER_MODEL,
        ),
        (
            "own-limit",
            said,
            ["https://acme.omniapp.co", KEY, MODEL],
            OTHER_MODEL,
        ),
        (
            "other-login",
            said,
            ["https://other.omniapp.co", KEY, ""],
            "the Omni login in this split's environment is for another Omni URL than the agent's \
             session uses; export the session's login where the terminal starts",
        ),
        (
            "no-session",
            "",
            ["https://acme.omniapp.co", KEY, ""],
            "this pane's line to the agent's session is gone, so which Omni URL the session uses \
             is not known; ask the agent to open the pane again, or run tiles pane <card id> on \
             its own",
        ),
        (
            "without-omni",
            said,
            ["https://acme.omniapp.co", KEY, ""],
            "tiles run started this session without Omni, so Omni stays off in it; set Omni up \
             where tiles run sees it (docs/omni.md) and start the session again",
        ),
    ];
    // A Mac's login Keychain may hold a login of its own.
    if !cfg!(target_os = "macos") {
        let why = "no Omni login in this split's environment; export it where the terminal \
                   starts, or run tiles omni set-key <your Omni URL>";
        cases.extend(["uncounted-cli-login", "no-login"].map(|n| (n, said, [""; 3], why)));
    }
    for (name, said, [url, key, model], why) in cases {
        // `TILES_RUN_OMNI` and the Omni CLI's pair.
        let [run, cli_url, cli_token] = match name {
            "without-omni" => ["0", "", ""],
            "uncounted-cli-login" => ["", "https://acme.omniapp.co", KEY],
            _ => ["1", "", ""],
        };
        let mut line = Line::new();
        writeln!(line.master, "{said}").unwrap();
        let address = line.address.clone();
        let pane = Pane::start(
            name,
            &card,
            &[
                ("TILES_TEST_AGENT", &address),
                ("TILES_RUN_OMNI", run),
                ("TILES_OMNI_URL", url),
                ("TILES_OMNI_API_KEY", key),
                ("TILES_OMNI_MODEL_ID", model),
                ("OMNI_BASE_URL", cli_url),
                ("OMNI_API_TOKEN", cli_token),
            ],
        );
        assert_eq!(line.hear()["say"], "hello");
        assert_eq!(
            line.hear(),
            serde_json::json!({ "say": "failed", "why": why })
        );
        let (status, out, _) = pane.finish();
        assert!(!status.success(), "{status:?}");
        assert!(has(&out, &why.as_bytes()[..40]));
        assert!(!has(&out, KEY.as_bytes()));
        assert!(!has(&out, b"omniapp"));
        assert!(!has(&out, MODEL.as_bytes()));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
