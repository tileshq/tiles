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
    b"\x1b[?2026l\x1b[?1016l\x1b[?1006l\x1b[?1003l\x1b_Ga=d,d=A,q=2\x1b\\\x1b[?25h\x1b[?1049l";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/pane/{name}"))
}

fn has(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}

/// One pane at a time: each draws a whole dashboard, and several at once
/// on a loaded machine outrun the deadlines.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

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
        Self::start_in(name, fixture, env, (ROWS, COLS), None)
    }

    /// [`Pane::start`] in a terminal `size` rows and columns, in folder
    /// `cwd` when one is given.
    fn start_in(
        name: &str,
        fixture: &Path,
        env: &[(&str, &str)],
        size: (u16, u16),
        cwd: Option<&Path>,
    ) -> Self {
        Self::start_with(name, &[fixture.as_os_str()], env, size, cwd)
    }

    /// [`Pane::start_in`] with `args` after `pane`, before `--trace`.
    fn start_with(
        name: &str,
        args: &[&std::ffi::OsStr],
        env: &[(&str, &str)],
        size: (u16, u16),
        cwd: Option<&Path>,
    ) -> Self {
        let (rows, cols) = size;
        let turn = ONE_AT_A_TIME
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let trace = dir.join("trace.txt");
        let (pty, pts) = pty_process::blocking::open().unwrap();
        pty.resize(pty_process::Size::new_with_pixel(
            rows,
            cols,
            cols * CELL.0,
            rows * CELL.1,
        ))
        .unwrap();
        let cache = env
            .iter()
            .find(|(k, _)| *k == "TILES_CACHE_DIR")
            .map_or_else(|| dir.join("cache"), |(_, v)| PathBuf::from(v));
        let mut cmd = pty_process::blocking::Command::new(TILES)
            .arg("pane")
            .args(args)
            .arg("--trace")
            .arg(&trace)
            .env("TILES_CACHE_DIR", cache)
            .env("TILES_THEME", tiles_engine::Theme::default().name())
            .env("TERM", "xterm-256color")
            .env_remove("TERM_PROGRAM")
            .env_remove("TILES_SCALE")
            .env_remove("TMUX");
        for (k, v) in env.iter().filter(|(k, _)| *k != "TILES_CACHE_DIR") {
            cmd = cmd.env(k, v);
        }
        if let Some(cwd) = cwd {
            cmd = cmd.current_dir(cwd);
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

    fn finish(mut self) -> (std::process::ExitStatus, Vec<u8>, String) {
        let status = self.child.wait().unwrap();
        while let Ok(chunk) = self.chunks.recv_timeout(Duration::from_millis(300)) {
            self.seen.extend_from_slice(&chunk);
        }
        let trace = self.trace();
        let _ = std::fs::remove_dir_all(&self.dir);
        (status, self.seen, trace)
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
        let refuse = |_: tiles_mcp::card::Query<'_>, _: Instant| -> Result<_, String> {
            Err("the fixture holds its rows".into())
        };
        Self::fetched(json, &refuse)
    }

    /// [`Dashboard::of`] with the rows `fetch` gives.
    fn fetched(json: &str, fetch: &tiles_mcp::card::Fetch<'_>) -> Self {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let call = tiles_mcp::card::Call::read(json, &painter, fetch).unwrap();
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
        has(&out, b"1 value focused, 4 cards"),
        "the status line counts the selection"
    );
    assert!(
        !has(&outside_pictures(&out), b"Germany"),
        "and names no label from the rows: the heading's chip shows it"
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
            let focused = "1 value focused";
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
                assert!(
                    !has(&says, format!("{name} = ").as_bytes()),
                    "{form}, click {n} on {value} named the value"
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

// On a terminal that places pictures again, a stress grid scroll still
// sends only the rows in view: each step is a new picture, so the rows out
// of view would never be shown.
#[cfg(debug_assertions)]
#[test]
fn a_stress_grid_scroll_sends_only_the_rows_in_view_where_pictures_are_placed_again() {
    const SHORT_ROWS: u16 = 24;
    let mut pane = Pane::start_in(
        "stress-place",
        &fixture("table-stress.json"),
        GHOSTTY,
        (SHORT_ROWS, COLS),
        None,
    );
    let from = pane.first_frame();
    pane.send(DOWN);
    let scrolled = pane.wait_from(from, "rows 2–41 of 120".as_bytes());
    let end = pane.wait_from(scrolled, b"\x1b[?2026l");
    let step = pane.seen[from..end].to_vec();
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        !has(&step, b"\x1b_Ga=t,"),
        "the whole grid sent to be placed in part"
    );
    let shown = b"\x1b_Ga=T,f=32,o=z,t=d,q=2,C=1,";
    let at = step
        .windows(shown.len())
        .position(|w| w == shown)
        .expect("the step shows a picture");
    let head = String::from_utf8_lossy(&step[at..(at + 200).min(step.len())]).into_owned();
    let height: u32 = head
        .split([',', ';'])
        .find_map(|f| f.strip_prefix("v="))
        .and_then(|v| v.parse().ok())
        .expect("the picture's height");
    let view = u32::from(SHORT_ROWS - 1) * u32::from(CELL.1);
    assert!(height <= view, "{height} px sent for a {view} px view");
}

/// Sends the pane SIGWINCH, as a terminal does when its window changes,
/// whether or not the size did.
fn winch(pane: &Pane) {
    use rustix::process::{Pid, Signal, kill_process};
    kill_process(Pid::from_child(&pane.child), Signal::WINCH).unwrap();
}

/// The times, in milliseconds from the pane's start, of the trace lines
/// whose event is `event` and that hold `with`.
fn times(trace: &str, event: &str, with: &str) -> Vec<f64> {
    trace
        .lines()
        .filter(|l| l.split(' ').nth(1) == Some(event) && l.contains(with))
        .filter_map(|l| l.split(' ').next()?.parse().ok())
        .collect()
}

/// Resizes the pane's terminal to `rows`, `COLS`, which sends SIGWINCH.
fn resize_to(pane: &Pane, rows: u16) {
    pane.pty
        .resize(pty_process::Size::new_with_pixel(
            rows,
            COLS,
            COLS * CELL.0,
            rows * CELL.1,
        ))
        .unwrap();
}

// A SIGWINCH with no change of size draws the pane again: a terminal can
// lose pictures as it resizes, after the pane drew for the new size.
#[test]
fn a_resize_signal_draws_the_pane_again_even_at_the_same_size() {
    let mut pane = Pane::start("winch-same", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    winch(&pane);
    pane.wait_trace("kind=resize bytes", 1);
    let trace = pane.trace();
    assert_eq!(
        times(&trace, "winch", &format!("size={ROWS}x{COLS}")).len(),
        1,
        "{trace}"
    );
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
}

// With `TILES_TRACE_RAW` set, the first resize update's bytes go to that
// file exactly as the pane wrote them, and the trace says which update.
#[test]
fn a_raw_file_holds_the_first_resize_update_as_written() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-raw-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("resize.bin");
    let mut pane = Pane::start(
        "raw-file",
        &fixture("dashboard.json"),
        &[("TILES_TRACE_RAW", raw.to_str().unwrap())],
    );
    let from = pane.first_frame();
    assert_eq!(
        std::fs::read(&raw).unwrap_or_default(),
        b"",
        "the first frame is not a resize"
    );
    resize_to(&pane, ROWS - 20);
    pane.wait_trace("raw update=", 1);
    let end = pane.wait_from(from, b"\x1b[?2026l");
    resize_to(&pane, ROWS);
    pane.wait_trace("kind=resize bytes", 2);
    let trace = pane.trace();
    let bytes = std::fs::read(&raw).unwrap();
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&raw).unwrap().permissions());
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert_eq!(mode & 0o777, 0o600, "the raw file is its owner's alone");
    let update = trace
        .lines()
        .find(|l| l.contains(" write ") && l.contains("kind=resize"))
        .and_then(|l| l.split(' ').find_map(|w| w.strip_prefix("update=")))
        .unwrap();
    assert!(
        trace.contains(&format!(" raw update={update} bytes={}\n", bytes.len())),
        "{trace}"
    );
    assert_eq!(trace.matches(" raw ").count(), 1, "{trace}");
    assert!(bytes.ends_with(b"\x1b[?2026l"), "a whole update");
    assert_eq!(
        out[from..end]
            .windows(bytes.len())
            .filter(|w| *w == bytes)
            .count(),
        1
    );
}

// A raw file already there is someone's: the pane says so and stops
// before it draws, and leaves the file as it was.
#[test]
fn a_raw_file_that_is_already_there_is_refused_and_kept() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-raw-kept-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let raw = dir.join("resize.bin");
    std::fs::write(&raw, b"kept").unwrap();
    let mut pane = Pane::start(
        "raw-there",
        &fixture("dashboard.json"),
        &[("TILES_TRACE_RAW", raw.to_str().unwrap())],
    );
    pane.wait_for(b"cannot create the raw file");
    let (status, out, _) = pane.finish();
    let kept = std::fs::read(&raw).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!status.success(), "{status:?}");
    assert!(!has(&out, b"\x1b[?1049h"), "nothing is drawn");
    assert_eq!(kept, b"kept");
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
    pane.pty
        .resize(pty_process::Size::new_with_pixel(
            ROWS,
            COLS - 40,
            (COLS - 40) * CELL.0,
            ROWS * CELL.1,
        ))
        .unwrap();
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
    pane.wait_from(first, b"that series is the last on its card");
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

/// `out` with every kitty graphics command taken out: the text the
/// terminal shows, keeps and can be asked for.
fn outside_pictures(out: &[u8]) -> Vec<u8> {
    let mut rest = out;
    let mut text = Vec::new();
    while let Some(at) = rest.windows(3).position(|w| w == b"\x1b_G") {
        text.extend_from_slice(&rest[..at]);
        let command = &rest[at..];
        rest = command
            .windows(2)
            .position(|w| w == b"\x1b\\")
            .map_or(&[][..], |end| &command[end + 2..]);
    }
    text.extend_from_slice(rest);
    text
}

/// A window shorter than the tall dashboard, and the rows of it the cards
/// may cover, all but the status line.
const SHORT: u16 = 40;
const VIEW: u16 = SHORT - 1;
/// A terminal that honours a placement's source rectangle, so a scroll
/// places the pictures it holds again.
const GHOSTTY: &[(&str, &str)] = &[("TERM_PROGRAM", "ghostty")];
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const PAGE_DOWN: &[u8] = b"\x1b[6~";
const PAGE_UP: &[u8] = b"\x1b[5~";
const HOME: &[u8] = b"\x1b[H";
const END: &[u8] = b"\x1b[F";

/// The tall dashboard fixture, eight cards a row each, as the pane lays it
/// out, and the rows its page covers.
fn tall() -> (Dashboard, u16) {
    let board = Dashboard::of(&std::fs::read_to_string(fixture("tall-dashboard.json")).unwrap());
    let rows = board
        .laid
        .cards
        .iter()
        .map(|c| c.at.1 + c.cells.1)
        .max()
        .unwrap();
    assert_eq!(board.call.intents.len(), 8);
    assert!(rows > 2 * VIEW, "the page is two screens and more: {rows}");
    (board, rows)
}

/// The start of the command that places card `i` of `board`, picture
/// `7000000 + 2i` as first sent, where the page `offset` rows down shows
/// it, in a view `VIEW` rows tall: at its first row in view, from its first
/// row there; `None` when no row of it is in view.
fn placed(board: &Dashboard, i: usize, offset: u16) -> Option<Vec<u8>> {
    placed_in(board, i, offset, VIEW)
}

/// [`placed`] in a view `view` rows tall.
fn placed_in(board: &Dashboard, i: usize, offset: u16, view: u16) -> Option<Vec<u8>> {
    let card = &board.laid.cards[i];
    let (top, foot) = (card.at.1, card.at.1 + card.cells.1);
    let (from, to) = (top.max(offset), foot.min(offset + view));
    (from < to).then(|| {
        format!(
            "\x1b[{};{}H\x1b_Ga=p,q=2,C=1,i={},p=1,x=0,y={},w=",
            from - offset + 1,
            card.at.0 + 1,
            7_000_000 + 2 * i,
            u32::from(from - top) * u32::from(CELL.1)
        )
        .into_bytes()
    })
}

/// The card and the mark under page pixel `x`, `y` of `board`, from its
/// layout alone.
fn laid_hit(board: &Dashboard, x: u32, y: u32) -> Option<(usize, usize)> {
    let (cw, ch) = (u32::from(CELL.0), u32::from(CELL.1));
    board.laid.cards.iter().enumerate().find_map(|(i, c)| {
        let (left, top) = (u32::from(c.at.0) * cw, u32::from(c.at.1) * ch);
        let inside = (left..left + u32::from(c.cells.0) * cw).contains(&x)
            && (top..top + u32::from(c.cells.1) * ch).contains(&y);
        if !inside {
            return None;
        }
        let hits = tiles_engine::hit::hit_map(&c.scene, board.look.scale);
        let (dx, dy) = (
            i32::try_from(x - left).unwrap(),
            i32::try_from(y - top).unwrap(),
        );
        let found = tiles_engine::hit::hit_at(&hits, dx, dy)?;
        Some((i, hits.iter().position(|h| std::ptr::eq(h, found))?))
    })
}

/// The slot index of the card drawn as `form`.
fn slot_of(board: &Dashboard, form: &str) -> usize {
    let (_, card) = board.card(form);
    board
        .laid
        .cards
        .iter()
        .position(|c| std::ptr::eq(c, card))
        .unwrap()
}

/// Sends `bytes`, waits for scroll update number `n` and returns its bytes.
fn scrolled(pane: &mut Pane, from: &mut usize, bytes: &[u8], n: usize) -> Vec<u8> {
    pane.send(bytes);
    pane.wait_trace("kind=scroll bytes", n);
    let begin = pane.wait_from(*from, b"\x1b[?2026h") - b"\x1b[?2026h".len();
    let end = pane.wait_from(begin, b"\x1b[?2026l");
    *from = end;
    pane.seen[begin..end].to_vec()
}

// A dashboard taller than the pane scrolls: a wheel step three rows, an
// arrow one, a page key a view less one row, End to its foot and Home to
// its top, each card in view placed again where the page now puts it,
// cut from its top, the heading with it.
#[test]
fn a_tall_dashboard_scrolls_by_wheel_and_page_keys() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let mut pane = Pane::start_in(
        "tall-scroll",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    // At the top the foot of the page is out of view: the last card is
    // sent but not placed.
    let last = board.laid.cards.len() - 1;
    assert!(placed(&board, last, 0).is_none());
    assert!(has(
        &pane.seen[..from],
        b"\x1b_Ga=t,f=32,o=z,t=d,q=2,i=7000016,"
    ));
    let screen = isize::try_from(VIEW - 1).unwrap();
    let wheel_down = report(65, 1, 1, 'M');
    let wheel_up = report(64, 1, 1, 'M');
    let steps: [(&[u8], isize); 8] = [
        (wheel_down.as_slice(), 3),
        (PAGE_DOWN, screen),
        (DOWN, 1),
        (PAGE_UP, -screen),
        (UP, -1),
        (wheel_up.as_slice(), -3),
        (END, isize::MAX),
        (HOME, isize::MIN),
    ];
    let mut offset = 0u16;
    for (n, (bytes, by)) in steps.into_iter().enumerate() {
        let update = scrolled(&mut pane, &mut from, bytes, n + 1);
        let before = offset;
        let next = i64::from(offset).saturating_add(i64::try_from(by).unwrap());
        offset = u16::try_from(next.clamp(0, i64::from(most))).unwrap();
        assert_ne!(offset, before, "step {n} moves the page");
        for i in 0..board.laid.cards.len() {
            match placed(&board, i, offset) {
                Some(p) => assert!(has(&update, &p), "step {n}: card {i} at offset {offset}"),
                None if placed(&board, i, before).is_some() => assert!(
                    has(
                        &update,
                        format!("\x1b_Ga=d,d=i,q=2,i={},p=1\x1b\\", 7_000_000 + 2 * i).as_bytes()
                    ),
                    "step {n}: card {i} leaves the view"
                ),
                None => {}
            }
        }
    }
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let scrolls = updates(&trace, "scroll");
    assert_eq!(scrolls.len(), 8, "{trace}");
    assert!(scrolls.iter().all(|l| l.ends_with("cards=0")), "{trace}");
}

// After a scroll a click lands on the mark drawn under the pointer, not on
// the one the layout put at that place on the screen at the top.
#[test]
fn a_click_after_scrolling_hits_the_mark_under_the_pointer() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let lollipop = slot_of(&board, "lollipop");
    let card = &board.laid.cards[lollipop];
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    let (x, page_y) = on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    );
    let y = page_y - u32::from(most) * u32::from(CELL.1);
    assert!(
        y < u32::from(VIEW) * u32::from(CELL.1),
        "in view at the foot"
    );
    assert_eq!(laid_hit(&board, x, page_y), Some((lollipop, 0)));
    assert_ne!(
        laid_hit(&board, x, y).map(|h| h.0),
        Some(lollipop),
        "at the top another card is there"
    );
    let mut pane = Pane::start_in(
        "tall-click",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    let clicked = pane.wait_from(from, b"1 value focused");
    pane.wait_from(clicked, b"\x1b[?2026l");
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let click = updates(&trace, "click");
    assert!(
        !click[0].ends_with("cards=0"),
        "the click focused a value: {trace}"
    );
}

// Kitty frees every picture left with no placement when it frees one with
// `d=I`, not only the one named (its `filter_refs` drops each image whose
// placements are gone). A click at the foot frees the cards it draws
// again, so the cards out of view then are gone: Home sends each again
// before placing it, else kitty shows a blank page with no heading.
#[test]
fn a_card_out_of_view_when_a_picture_is_freed_is_sent_again_when_scrolled_back() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let lollipop = slot_of(&board, "lollipop");
    let card = &board.laid.cards[lollipop];
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    let (x, page_y) = on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    );
    let y = page_y - u32::from(most) * u32::from(CELL.1);
    let mut pane = Pane::start_in(
        "tall-freed",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    let clicked = pane.wait_from(from, b"1 value focused");
    let click_end = pane.wait_from(clicked, b"\x1b[?2026l");
    assert!(
        has(&pane.seen[from..click_end], b"\x1b_Ga=d,d=I,"),
        "the click frees a picture"
    );
    from = click_end;
    let home = scrolled(&mut pane, &mut from, HOME, 2);
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let mut sent_again = 0;
    for i in 0..board.laid.cards.len() {
        if placed(&board, i, most).is_some() || placed(&board, i, 0).is_none() {
            continue;
        }
        let first = 7_000_000 + 2 * u32::try_from(i).unwrap();
        let ids = [first, first + 1];
        let id = ids
            .into_iter()
            .find(|id| has(&home, format!("\x1b_Ga=p,q=2,C=1,i={id},p=1,").as_bytes()))
            .unwrap_or_else(|| panic!("card {i} placed at the top"));
        assert!(
            has(
                &home,
                format!("\x1b_Ga=t,f=32,o=z,t=d,q=2,i={id},").as_bytes()
            ),
            "card {i}, out of view when a picture was freed, sent again as {id}"
        );
        sent_again += 1;
    }
    assert!(sent_again > 0, "the heading at least was out of view");
    let scroll = updates(&trace, "scroll");
    let n = scroll[1]
        .split(' ')
        .find_map(|w| w.strip_prefix("update="))
        .unwrap();
    let drawn = trace
        .lines()
        .filter(|l| l.contains(&format!(" draw update={n} kind=scroll card=")))
        .filter(|l| !l.ends_with("card=overlay"))
        .count();
    assert_eq!(drawn, sent_again, "{trace}");
    assert!(
        scroll[1].ends_with(&format!("cards={sent_again}")),
        "{trace}"
    );
}

// A click at the foot draws again the cards it focuses, the heading with
// its chip among them: one with no row in view is not sent, since the same
// update frees it, and a scroll back sends it then. The trace counts and
// names as drawn only the cards whose pictures the click sent.
#[test]
fn a_click_sends_no_picture_for_a_card_out_of_view() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let lollipop = slot_of(&board, "lollipop");
    let card = &board.laid.cards[lollipop];
    let hit = &tiles_engine::hit::hit_map(&card.scene, board.look.scale)[0];
    let (x, page_y) = on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    );
    let y = page_y - u32::from(most) * u32::from(CELL.1);
    assert!(placed(&board, 0, most).is_none(), "the heading out of view");
    let mut pane = Pane::start_in(
        "tall-click-out",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    let clicked = pane.wait_from(from, b"1 value focused");
    let click_end = pane.wait_from(clicked, b"\x1b[?2026l");
    let click = pane.seen[from..click_end].to_vec();
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        has(&click, b"\x1b_Ga=d,d=I,q=2,i=7000000\x1b\\"),
        "the click draws the heading again"
    );
    let mut sent = 0;
    for i in 0..board.laid.cards.len() {
        let first = 7_000_000 + 2 * u32::try_from(i).unwrap();
        let picture = [first, first + 1].into_iter().any(|id| {
            has(
                &click,
                format!("\x1b_Ga=t,f=32,o=z,t=d,q=2,i={id},").as_bytes(),
            )
        });
        let drawn = trace.contains(&format!("kind=click card={i}\n"));
        assert_eq!(drawn, picture, "card {i} traced as drawn: {trace}");
        if placed(&board, i, most).is_none() {
            assert!(!picture, "card {i}, with no row in view, sent");
        }
        sent += usize::from(picture);
    }
    assert!(sent > 0, "the click sends the cards in view it focuses");
    let click_line = updates(&trace, "click");
    assert!(click_line[0].ends_with(&format!("cards={sent}")), "{trace}");
}

// The hover overlay is placed again with the page: one row up when the
// page goes one row down and the same mark is under the pointer.
#[test]
fn the_hover_overlay_moves_with_the_scroll() {
    let (board, _) = tall();
    let column = slot_of(&board, "column");
    let card = &board.laid.cards[column];
    let hits = tiles_engine::hit::hit_map(&card.scene, board.look.scale);
    // The tallest column, so the pointer is still on it a row lower.
    let (h, hit) = hits
        .iter()
        .enumerate()
        .max_by_key(|(_, h)| h.bottom - h.top)
        .unwrap();
    let (x, y) = on_pane(
        card,
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    );
    let ch = u32::from(CELL.1);
    assert!(y < u32::from(VIEW) * ch, "in view at the top");
    assert_eq!(laid_hit(&board, x, y), Some((column, h)));
    assert_eq!(
        laid_hit(&board, x, y + ch),
        Some((column, h)),
        "still on it"
    );
    let cue = tiles_engine::pane::Cue {
        pointer_x: None,
        hint: None,
        focused: false,
    };
    let ring = board
        .painter
        .engine()
        .hover(&card.scene, hit, board.look.scale, cue)
        .ring;
    let (cw, ch) = (i64::from(CELL.0), i64::from(CELL.1));
    let left = i64::from(card.at.0) * cw + i64::from(ring.left);
    let ring_at = |offset: i64, id: u32| {
        let top = (i64::from(card.at.1) - offset) * ch + i64::from(ring.top);
        format!(
            "\x1b[{};{}H\x1b_Ga=T,f=32,o=z,t=d,q=2,C=1,i={id},p=1,",
            top.div_euclid(ch) + 1,
            left.div_euclid(cw) + 1
        )
        .into_bytes()
    };
    let mut pane = Pane::start_in(
        "tall-hover",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let mut from = pane.wait_from(first, b"\x1b[?2026l");
    let hover = pane.seen[first..from].to_vec();
    assert!(
        has(&hover, &ring_at(0, 6_999_990)),
        "the ring over the column"
    );
    let update = scrolled(&mut pane, &mut from, DOWN, 1);
    assert!(
        has(&update, &ring_at(1, 6_999_991)),
        "the ring a row up, as the other overlay id"
    );
    assert!(has(&update, b"\x1b_Ga=d,d=I,q=2,i=6999990\x1b\\"));
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
}

/// Each overlay picture `update` shows: its image id, and its top and
/// bottom on the pane in device pixels.
fn overlay_spans(update: &[u8]) -> Vec<(u32, i64, i64)> {
    let ch = i64::from(CELL.1);
    let text = String::from_utf8_lossy(update);
    let mut spans = Vec::new();
    for (at, _) in text.match_indices("\x1b_Ga=T,") {
        let head = &text[at..];
        let head = &head[..head.find(';').unwrap_or(head.len())];
        let key = |k: &str| -> i64 {
            head.split([',', '_'])
                .find_map(|kv| kv.strip_prefix(k))
                .and_then(|v| v.parse().ok())
                .unwrap_or(0)
        };
        let id = u32::try_from(key("i=")).unwrap();
        if !(6_999_990..=6_999_993).contains(&id) {
            continue;
        }
        let before = &text[..at];
        let mv = before.rfind("\x1b[").unwrap();
        let row: i64 = before[mv + 2..].split(';').next().unwrap().parse().unwrap();
        let top = (row - 1) * ch + key("Y=");
        spans.push((id, top, top + key("v=")));
    }
    spans
}

// A hovered mark that runs past the foot of the view: its ring stops at
// the status line, cut like the card, and its tooltip still shows, inside
// the view.
#[test]
fn a_hover_at_the_view_foot_stays_above_the_status_line() {
    let board = Dashboard::of(&std::fs::read_to_string(fixture("tall-dashboard.json")).unwrap());
    let column = slot_of(&board, "column");
    let card = &board.laid.cards[column];
    let hits = tiles_engine::hit::hit_map(&card.scene, board.look.scale);
    let (h, hit) = hits
        .iter()
        .enumerate()
        .max_by_key(|(_, h)| h.bottom - h.top)
        .unwrap();
    let x = on_pane(card, i32::midpoint(hit.left, hit.right), hit.top).0;
    let (_, y) = on_pane(card, hit.left, hit.top + 8);
    let (_, foot) = on_pane(card, hit.left, hit.bottom);
    let ch = u32::from(CELL.1);
    // The view ends two rows under the pointer, above the column's foot.
    let view = u16::try_from(y / ch + 2).unwrap();
    assert!(foot > u32::from(view) * ch, "the column runs past the view");
    assert_eq!(laid_hit(&board, x, y), Some((column, h)));
    let mut pane = Pane::start_in(
        "tall-foot",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (view + 1, COLS),
        None,
    );
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let to = pane.wait_from(first, b"\x1b[?2026l");
    let spans = overlay_spans(&pane.seen[first..to]);
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    let bottom = i64::from(view) * i64::from(ch);
    for &(id, top, end) in &spans {
        assert!(
            0 <= top && top < end && end <= bottom,
            "overlay {id} spans {top}..{end}, the view 0..{bottom}"
        );
    }
    let ids: Vec<u32> = spans.iter().map(|s| s.0).collect();
    assert_eq!(ids, [6_999_990, 6_999_992], "the ring and its tooltip");
}

// A scroll under a still pointer moves the hover with the page or takes
// it away: a tooltip kept at the foot of the view would stay where it was
// while the mark it reads goes up a row.
#[test]
fn a_scroll_under_a_still_pointer_moves_the_tooltip_or_clears_it() {
    let board = Dashboard::of(&std::fs::read_to_string(fixture("tall-dashboard.json")).unwrap());
    let column = slot_of(&board, "column");
    let card = &board.laid.cards[column];
    let hits = tiles_engine::hit::hit_map(&card.scene, board.look.scale);
    let (h, hit) = hits
        .iter()
        .enumerate()
        .max_by_key(|(_, h)| h.bottom - h.top)
        .unwrap();
    let x = on_pane(card, i32::midpoint(hit.left, hit.right), hit.top).0;
    let (_, y) = on_pane(card, hit.left, hit.top + 8);
    let ch = u32::from(CELL.1);
    let view = u16::try_from(y / ch + 2).unwrap();
    // A row down, the same mark is under the pointer.
    assert_eq!(laid_hit(&board, x, y + ch), Some((column, h)));
    let mut pane = Pane::start_in(
        "tall-foot-scroll",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (view + 1, COLS),
        None,
    );
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let mut from = pane.wait_from(first, b"\x1b[?2026l");
    let hover = overlay_spans(&pane.seen[first..from]);
    let tip = hover
        .iter()
        .find(|s| s.0 == 6_999_992)
        .expect("a tooltip")
        .1;
    let update = scrolled(&mut pane, &mut from, DOWN, 1);
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    for old in [6_999_990, 6_999_992] {
        let gone = format!("\x1b_Ga=d,d=I,q=2,i={old}\x1b\\");
        assert!(has(&update, gone.as_bytes()), "overlay {old} taken away");
    }
    let spans = overlay_spans(&update);
    match spans.iter().find(|s| s.0 == 6_999_993) {
        Some(&(_, top, _)) => assert_eq!(
            top,
            tip - i64::from(CELL.1),
            "the tooltip goes a row up with its mark: {spans:?}"
        ),
        None => assert!(spans.is_empty(), "no ring without its tooltip: {spans:?}"),
    }
}

/// The tall dashboard `up` rows above its foot, a hover at device pixel
/// `x`, `y` and one Down under the still pointer: the hover's overlay
/// spans and the Down's update.
fn hover_then_down(name: &str, up: usize, x: u32, y: u32) -> (Vec<(u32, i64, i64)>, Vec<u8>) {
    let (board, rows) = tall();
    let offset = rows - VIEW - u16::try_from(up).unwrap();
    let at = |o: u16| u32::from(o) * u32::from(CELL.1);
    let mark = laid_hit(&board, x, y + at(offset));
    assert!(mark.is_some(), "the pointer is on a mark");
    assert!(y < at(VIEW), "in view");
    assert_eq!(
        laid_hit(&board, x, y + at(offset + 1)),
        mark,
        "a row down, the same mark is under the pointer"
    );
    let mut pane = Pane::start_in(
        name,
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    for n in 0..up {
        scrolled(&mut pane, &mut from, UP, n + 2);
    }
    pane.send(&report(35, x, y, 'M'));
    let to = pane.wait_from(from, b"\x1b[?2026l");
    let hover = overlay_spans(&pane.seen[from..to]);
    from = to;
    let update = scrolled(&mut pane, &mut from, DOWN, up + 2);
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    (hover, update)
}

/// The Down's `update` after a `hover` with a tooltip: the old overlay
/// taken away, and either nothing placed or the tooltip a row up, exactly
/// as its mark goes.
fn assert_tip_went_with_the_page(hover: &[(u32, i64, i64)], update: &[u8]) {
    let ring = hover
        .iter()
        .map(|s| s.0)
        .min()
        .expect("the hover places an overlay");
    let tip = hover
        .iter()
        .find(|s| s.0 == ring + 2)
        .expect("the hover shows a tooltip")
        .1;
    for old in [ring, ring + 2] {
        let gone = format!("\x1b_Ga=d,d=I,q=2,i={old}\x1b\\");
        assert!(has(update, gone.as_bytes()), "overlay {old} taken away");
    }
    // The other overlay id, and its tooltip's.
    let other = if ring == 6_999_990 {
        6_999_991
    } else {
        6_999_990
    };
    let spans = overlay_spans(update);
    match spans.iter().find(|s| s.0 == other + 2) {
        Some(&(_, top, _)) => assert_eq!(
            top,
            tip - i64::from(CELL.1),
            "the tooltip moves with the page as its mark does: hover {hover:?}, after {spans:?}"
        ),
        None => assert!(spans.is_empty(), "no ring without its tooltip: {spans:?}"),
    }
}

// The mark under a still pointer stays the same through a Down: its
// tooltip, held at the view's foot by the hover, goes a row up with it or
// goes, never only a few pixels (Netherlands' PayPal segment, the page
// nine rows above its foot).
#[test]
fn a_tooltip_held_at_the_foot_goes_up_with_its_mark_on_a_down() {
    let (hover, update) = hover_then_down("tall-held-down", 9, 816, 972);
    assert_tip_went_with_the_page(&hover, &update);
}

// A tooltip above its mark stays above it through a Down, or goes; it
// never flips below the mark (Germany's Card segment, the page six rows
// above its foot).
#[test]
fn a_tooltip_above_its_mark_never_flips_below_it_on_a_down() {
    let (hover, update) = hover_then_down("tall-flip-down", 6, 243, 1068);
    assert_tip_went_with_the_page(&hover, &update);
}

// Up, Home and Page Up at the top, and Down, End and Page Down at the
// foot, move nothing and send nothing; End puts the last card's foot on
// the view's last row.
#[test]
fn scrolling_stops_at_both_ends() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let last = board.laid.cards.len() - 1;
    let card = &board.laid.cards[last];
    assert_eq!(
        card.at.1 + card.cells.1,
        rows,
        "the last card ends the page"
    );
    let mut pane = Pane::start_in(
        "tall-ends",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    let wheel_up = report(64, 1, 1, 'M');
    let wheel_down = report(65, 1, 1, 'M');
    let at_foot = scrolled(
        &mut pane,
        &mut from,
        &[UP, HOME, PAGE_UP, wheel_up.as_slice(), END].concat(),
        1,
    );
    assert!(has(&at_foot, &placed(&board, last, most).unwrap()));
    let at_top = scrolled(
        &mut pane,
        &mut from,
        &[DOWN, END, PAGE_DOWN, wheel_down.as_slice(), HOME].concat(),
        2,
    );
    assert!(has(&at_top, &placed(&board, 0, 0).unwrap()), "the heading");
    pane.send(UP);
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(updates(&trace, "scroll").len(), 2, "{trace}");
    let begun = trace
        .lines()
        .filter(|l| l.contains("begin update=") && l.ends_with("kind=scroll"))
        .count();
    assert_eq!(begun, 2, "no other key began a scroll: {trace}");
}

// A resize keeps the page in range: at the foot of a short window, a
// taller one draws everything again with the last card's foot still on the
// view's last row, and one taller than the page draws it from its top.
#[test]
fn a_resize_keeps_the_scroll_in_range() {
    let (board, rows) = tall();
    let last = board.laid.cards.len() - 1;
    let mut pane = Pane::start_in(
        "tall-resize",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    let resized = |pane: &mut Pane, from: &mut usize, to: u16, n: usize| {
        pane.pty
            .resize(pty_process::Size::new_with_pixel(
                to,
                COLS,
                COLS * CELL.0,
                to * CELL.1,
            ))
            .unwrap();
        pane.wait_trace("kind=resize bytes", n);
        let begin = pane.wait_from(*from, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[2J");
        let end = pane.wait_from(begin, b"\x1b[?2026l");
        *from = end;
        pane.seen[begin..end].to_vec()
    };
    // Twenty rows taller: the foot stays on the last row of the view.
    let taller = SHORT + 20;
    let most = rows - (taller - 1);
    let card = &board.laid.cards[last];
    let foot = format!(
        "\x1b[{};{}H\x1b_Ga=p,q=2,C=1,i={},p=1,x=0,y=0,w=",
        card.at.1 - most + 1,
        card.at.0 + 1,
        7_000_000 + 2 * last
    );
    let update = resized(&mut pane, &mut from, taller, 1);
    assert!(has(&update, foot.as_bytes()), "the foot stays at the foot");
    // Taller than the page: from its top.
    let update = resized(&mut pane, &mut from, rows + 5, 2);
    let heading = &board.laid.cards[0];
    assert!(has(
        &update,
        format!(
            "\x1b[1;{}H\x1b_Ga=p,q=2,C=1,i=7000000,p=1,x=0,y=0,w=",
            heading.at.0 + 1
        )
        .as_bytes()
    ));
    // Nothing is left to scroll.
    pane.send(&[DOWN, END, HOME].concat());
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(updates(&trace, "scroll").len(), 1, "{trace}");
}

// On a terminal that sends each card's rows in view again, a resize at the
// foot of a tall page sends only the cards with a row in view, and the
// trace counts and names as drawn exactly those.
#[test]
fn a_resize_at_the_foot_traces_only_the_cards_it_sends() {
    let (board, rows) = tall();
    let most = rows - VIEW;
    let in_view = (0..board.laid.cards.len())
        .filter(|&i| placed(&board, i, most).is_some())
        .count();
    assert!(in_view < board.laid.cards.len(), "some cards out of view");
    let mut pane = Pane::start_in(
        "tall-resize-trace",
        &fixture("tall-dashboard.json"),
        &[],
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    winch(&pane);
    pane.wait_trace("kind=resize bytes", 1);
    let begin = pane.wait_from(from, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[2J");
    let end = pane.wait_from(begin, b"\x1b[?2026l");
    let update = pane.seen[begin..end].to_vec();
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let card = b"\x1b_Ga=T,f=32,o=z,";
    let pictures = update
        .windows(card.len())
        .filter(|w| *w == &card[..])
        .count();
    assert_eq!(pictures, in_view, "one picture a card in view");
    let resize = updates(&trace, "resize");
    let n = resize[0]
        .split(' ')
        .find_map(|w| w.strip_prefix("update="))
        .unwrap();
    let drawn = trace
        .matches(&format!(" draw update={n} kind=resize card="))
        .count();
    assert_eq!(drawn, in_view, "{trace}");
    assert!(resize[0].ends_with(&format!("cards={in_view}")), "{trace}");
}

// A window shrunk at the foot of the page keeps the foot there: the last
// card's last row on the row above the status line, every card in view
// placed where the page at its new foot puts it, so no band of empty rows
// above them, and End then has nothing left to scroll.
#[test]
fn a_shrink_at_the_foot_keeps_the_last_row_above_the_status_line() {
    let (board, rows) = tall();
    let last = board.laid.cards.len() - 1;
    let short = SHORT / 2;
    let view = short - 1;
    let most = rows - view;
    let card = &board.laid.cards[last];
    assert_eq!(
        card.at.1 + card.cells.1 - most,
        view,
        "the foot on the view's last row"
    );
    let mut pane = Pane::start_in(
        "tall-shrink",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    scrolled(&mut pane, &mut from, END, 1);
    pane.pty
        .resize(pty_process::Size::new_with_pixel(
            short,
            COLS,
            COLS * CELL.0,
            short * CELL.1,
        ))
        .unwrap();
    pane.wait_trace("kind=resize bytes", 1);
    let begin = pane.wait_from(from, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[2J");
    let end = pane.wait_from(begin, b"\x1b[?2026l");
    let update = pane.seen[begin..end].to_vec();
    let mut shown = 0;
    for i in 0..board.laid.cards.len() {
        if let Some(at) = placed_in(&board, i, most, view) {
            assert!(
                has(&update, &at),
                "card {i} placed for the page at its foot: {:?}",
                String::from_utf8_lossy(&at)
            );
            shown += 1;
        }
    }
    assert!(shown > 1, "the last card and the one above it");
    pane.send(END);
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(
        updates(&trace, "scroll").len(),
        1,
        "End found the foot: {trace}"
    );
}

// Every update leaves the cursor at the start of the pane's last row, so a
// window that shrinks next finds it there: Ghostty 1.4.0 showed nothing
// after a shrink that came with the cursor higher up, where the last
// placement at the page's foot had left it.
#[test]
fn every_update_leaves_the_cursor_on_the_last_row() {
    let (board, _) = tall();
    let short = SHORT / 2;
    let (x, y) = board
        .laid
        .cards
        .iter()
        .find_map(|c| {
            let hit = tiles_engine::hit::hit_map(&c.scene, board.look.scale)
                .into_iter()
                .next()?;
            let at = on_pane(
                c,
                i32::midpoint(hit.left, hit.right),
                i32::midpoint(hit.top, hit.bottom),
            );
            (at.1 < u32::from(VIEW) * u32::from(CELL.1)).then_some(at)
        })
        .expect("a mark in the first view");
    let mut pane = Pane::start_in(
        "tall-park",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let mut from = pane.wait_from(first, b"\x1b[?2026l");
    // A click focuses the mark, `d` says what a drill needs (the card has
    // rows of its own), and `r` clears the focus: each writes the status
    // line last.
    for (bytes, kind) in [
        (
            [report(0, x, y, 'M'), report(0, x, y, 'm')].concat(),
            "click",
        ),
        (b"d".to_vec(), "drill"),
        (b"r".to_vec(), "reset"),
    ] {
        pane.send(&bytes);
        pane.wait_trace(&format!("kind={kind} bytes"), 1);
        from = pane.wait_from(from, b"\x1b[?2026l");
    }
    scrolled(&mut pane, &mut from, END, 1);
    scrolled(&mut pane, &mut from, UP, 2);
    resize_to(&pane, short);
    pane.wait_trace("kind=resize bytes", 1);
    from = pane.wait_from(from, b"\x1b[?2026l");
    scrolled(&mut pane, &mut from, DOWN, 3);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    for kind in ["hover", "click", "drill", "reset"] {
        assert_eq!(updates(&trace, kind).len(), 1, "one {kind} drew: {trace}");
    }
    let (begin, end) = (&b"\x1b[?2026h"[..], &b"\x1b[?2026l"[..]);
    let mut rows = SHORT;
    let mut seen = 0;
    let mut at = 0;
    while let Some(start) = out[at..].windows(begin.len()).position(|w| w == begin) {
        let start = at + start;
        let Some(stop) = out[start..].windows(end.len()).position(|w| w == end) else {
            break;
        };
        let update = &out[start..start + stop + end.len()];
        at = start + stop + end.len();
        if seen > 0 && has(update, b"\x1b_Ga=d,d=A,q=2\x1b\\\x1b[2J") {
            rows = short;
        }
        let park = format!("\x1b[{rows};1H\x1b[?2026l");
        assert!(
            update.ends_with(park.as_bytes()),
            "update {seen} ends with the cursor on row {rows}: {:?}",
            String::from_utf8_lossy(&update[update.len().saturating_sub(120)..])
        );
        seen += 1;
    }
    assert_eq!(rows, short, "the resize update was read");
    assert_eq!(seen, 9, "first, hover, click, d, r, End, Up, resize, Down");
}

// A scroll step costs no pixels where the terminal places a picture again
// by its source rectangle: it moves placements and sends no picture. Where
// the pane cannot count on that, each moved card's rows in view go again.
#[test]
fn a_scroll_step_sends_no_new_picture_data() {
    let (_, _) = tall();
    let wheel = report(65, 1, 1, 'M');
    let steps: [&[u8]; 3] = [PAGE_DOWN, DOWN, wheel.as_slice()];
    let mut pane = Pane::start_in(
        "tall-cost",
        &fixture("tall-dashboard.json"),
        GHOSTTY,
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    for (n, step) in steps.iter().enumerate() {
        let update = scrolled(&mut pane, &mut from, step, n + 1);
        assert!(!has(&update, b"\x1b_Ga=T"), "step {n} sends no picture");
        assert!(!has(&update, b"\x1b_Ga=t"), "step {n} sends no picture");
        // Every graphics command is keys alone, with no payload after a `;`.
        let commands = update
            .split(|&b| b == 0x1b)
            .filter(|c| c.starts_with(b"_G"));
        for c in commands {
            assert!(
                !c.contains(&b';'),
                "step {n}: {:?}",
                String::from_utf8_lossy(c)
            );
        }
        assert!(update.len() < 4096, "step {n}: {} bytes", update.len());
    }
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        updates(&trace, "scroll")
            .iter()
            .all(|l| l.ends_with("cards=0")),
        "{trace}"
    );
    // A terminal not known to honour it gets the moved cards' rows again.
    let mut pane = Pane::start_in(
        "tall-cost-recut",
        &fixture("tall-dashboard.json"),
        &[],
        (SHORT, COLS),
        None,
    );
    let mut from = pane.first_frame();
    let first = sent_rgba(&pane.seen[..from], 7_000_000).expect("the heading, whole");
    let update = scrolled(&mut pane, &mut from, DOWN, 1);
    assert!(
        has(&update, b"\x1b_Ga=T,f=32,o=z"),
        "rows in view sent again"
    );
    // One row down, the heading sent again holds its rows from the second
    // on: the first frame's picture less its top cell row, not its top.
    let (width, height, rows) = sent_rgba(&update, 7_000_001).expect("the heading again");
    assert_eq!(width, first.0);
    let skip = usize::try_from(u32::from(CELL.1) * width * 4).unwrap();
    assert!(
        rows[..] == first.2[skip..skip + rows.len()],
        "the heading's rows in view, {height} px from its second row"
    );
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        !updates(&trace, "scroll")[0].ends_with("cards=0"),
        "{trace}"
    );
}

/// The width, height and RGBA rows of picture `id` as `out` sends it with
/// `a=T`, zlib-compressed raw pixels in base64 chunks; `None` when not sent.
fn sent_rgba(out: &[u8], id: u32) -> Option<(u32, u32, Vec<u8>)> {
    let keys: &[u8] = b"\x1b_Ga=T,f=32,o=z,";
    let id_key = format!(",i={id},");
    let mut rest = out;
    while let Some(at) = rest.windows(keys.len()).position(|w| w == keys) {
        rest = &rest[at..];
        let end = rest.windows(2).position(|w| w == b"\x1b\\")?;
        let head = String::from_utf8_lossy(&rest[..end]).into_owned();
        if !head.contains(&id_key) {
            rest = &rest[end..];
            continue;
        }
        let key = |k: &str| -> u32 {
            head.split([',', ';'])
                .find_map(|kv| kv.strip_prefix(k))
                .unwrap()
                .parse()
                .unwrap()
        };
        let (width, height) = (key("s="), key("v="));
        let mut b64 = Vec::new();
        for command in rest.split(|&b| b == 0x1b).filter(|c| c.starts_with(b"_G")) {
            let semi = command.iter().position(|&b| b == b';')?;
            b64.extend_from_slice(&command[semi + 1..]);
            if command[..semi].ends_with(b"m=0") {
                break;
            }
        }
        let mut rgba = Vec::new();
        flate2::read::ZlibDecoder::new(&base64(&b64)[..])
            .read_to_end(&mut rgba)
            .unwrap();
        assert_eq!(rgba.len(), usize::try_from(width * height * 4).unwrap());
        return Some((width, height, rgba));
    }
    None
}

/// Standard base64 with padding, decoded.
fn base64(text: &[u8]) -> Vec<u8> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    for quad in text.chunks(4) {
        let n = quad.iter().take_while(|&&c| c != b'=').count();
        let bits = quad[..n]
            .iter()
            .fold(0u32, |acc, &c| (acc << 6) | u32::from(value(c)))
            << (6 * (4 - n));
        out.extend_from_slice(&bits.to_be_bytes()[1..n]);
    }
    out
}

/// Labels that exist only in the rows a card fetches from a file: each
/// must reach the screen as pixels alone.
const FETCHED: [&str; 4] = ["Zqorvane", "Lisbonzq", "Tapzq", "Onlyzq"];

/// A dashboard in `dir` whose three cards read their rows from JSON files
/// beside it, with labels no fixture holds, and the call's JSON and path.
fn file_call(dir: &Path) -> (String, PathBuf) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let regions = serde_json::json!([
        {"region": "Zqorvane", "revenue": 500},
        {"region": "Lisbonzq", "revenue": 300},
        {"region": "Porto", "revenue": 200}
    ]);
    let methods = serde_json::json!([
        {"region": "Zqorvane", "method": "Tapzq", "revenue": 300},
        {"region": "Zqorvane", "method": "Cash", "revenue": 200},
        {"region": "Lisbonzq", "method": "Tapzq", "revenue": 200},
        {"region": "Lisbonzq", "method": "Cash", "revenue": 100}
    ]);
    let only = serde_json::json!([
        {"region": "Zqorvane", "method": "Onlyzq", "revenue": 5},
        {"region": "Lisbonzq", "method": "Onlyzq", "revenue": 3}
    ]);
    for (name, rows) in [
        ("regions", &regions),
        ("methods", &methods),
        ("only", &only),
    ] {
        std::fs::write(dir.join(format!("{name}.json")), rows.to_string()).unwrap();
    }
    let card = |form: &str, title: &str, series: bool, file: &str| {
        let mut fields = serde_json::json!({"x": "region", "y": "revenue"});
        if series {
            fields["series"] = "method".into();
        }
        serde_json::json!({
            "v": 1, "form": form, "title": title,
            "claim": {"kind": "rank", "tone": "neutral"},
            "fields": fields, "data": {"file": {"path": format!("{file}.json")}}
        })
    };
    let mut call = card("bar", "One region leads revenue", false, "regions");
    call["dashboard"] = serde_json::json!({"title": "Revenue from a file"});
    call["rows"] = serde_json::json!([[
        card(
            "grouped-bar",
            "Tapzq leads in both regions",
            true,
            "methods"
        ),
        card("stacked-bar", "One method pays everywhere", true, "only")
    ]]);
    let json = call.to_string();
    let path = dir.join("call.json");
    std::fs::write(&path, &json).unwrap();
    (json, path)
}

// A label from fetched rows is never terminal text: not when the card
// draws, its mark is hovered, clicked, sorted or drilled, its last series
// is refused, nor when its title names a series. Only kitty picture
// payloads carry it.
#[test]
fn no_fetched_label_reaches_terminal_text() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-rows-{}", std::process::id()));
    let (json, path) = file_call(&dir);
    let read = |q: tiles_mcp::card::Query<'_>, _: Instant| match q {
        tiles_mcp::card::Query::File(f) => {
            let bytes = std::fs::read(dir.join(&f.path)).map_err(|e| e.to_string())?;
            let table =
                tiles_intent::source::read_rows(&bytes, tiles_intent::source::FileFormat::Json)
                    .map_err(|e| e.to_string())?;
            Ok(tiles_mcp::card::Fetched {
                table,
                origin: "file".into(),
                notes: Vec::new(),
                label: None,
            })
        }
        _ => Err("files only".to_string()),
    };
    let board = Dashboard::fetched(&json, &read);
    let bar = first_mark(&board, "bar");
    let (_, stacked) = board.card("stacked-bar");
    let legend = board
        .painter
        .engine()
        .legend(&stacked.scene, board.look.scale);
    let entry = legend.iter().find(|l| l.label == "Onlyzq").unwrap();
    let only_series = on_pane(
        stacked,
        i32::midpoint(entry.left, entry.right),
        i32::midpoint(entry.top, entry.bottom),
    );
    let mut pane = Pane::start_in("fetched", &path, &[], (ROWS, COLS), Some(&dir));
    let first = pane.first_frame();
    pane.send(&report(35, bar.0, bar.1, 'M'));
    pane.wait_from(first, b"\x1b[?2026l");
    pane.send(&[report(0, bar.0, bar.1, 'M'), report(0, bar.0, bar.1, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    pane.send(b"s");
    pane.wait_trace("kind=sort bytes", 1);
    pane.send(b"d");
    pane.wait_trace("kind=drill bytes", 1);
    let (lx, ly) = only_series;
    pane.send(&[report(0, lx, ly, 'M'), report(0, lx, ly, 'm')].concat());
    pane.wait_trace("kind=click bytes", 2);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(has(&out, b"1 value focused"), "the click focused the bar");
    assert!(has(&out, b"that series is the last on its card"));
    let text = outside_pictures(&out);
    for label in FETCHED {
        assert!(
            !has(&text, label.as_bytes()),
            "{label} as text in {:?}",
            String::from_utf8_lossy(&text)
        );
        assert!(!trace.contains(label), "{label} in the trace");
    }
    // The pictures carry them, as pixels: the cards were drawn.
    assert!(has(&out, b"\x1b_Ga=T,f=32,o=z"));
}

// ADR-198: a dashboard saved with `--save`, a series hidden on it before
// `q`, opens again from its file with the same cards and the series still
// hidden; the file is its owner's alone.
#[test]
fn a_saved_dashboard_reopens_to_the_same_cards() {
    use std::os::unix::fs::PermissionsExt as _;

    let board = Dashboard::new();
    let (_, card) = board.card("stacked-bar");
    let legend = board.painter.engine().legend(&card.scene, board.look.scale);
    let entry = legend.iter().find(|l| l.label == "Card").unwrap();
    let (x, y) = on_pane(
        card,
        i32::midpoint(entry.left, entry.right),
        i32::midpoint(entry.top, entry.bottom),
    );
    let dir = std::env::temp_dir().join(format!("tiles-pane-saved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("board.json");
    let fixture = fixture("dashboard.json");
    let mut pane = Pane::start_with(
        "save",
        &[fixture.as_os_str(), "--save".as_ref(), file.as_os_str()],
        &[],
        (ROWS, COLS),
        None,
    );
    pane.first_frame();
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        has(&out, b"saved the dashboard to"),
        "{}",
        String::from_utf8_lossy(&out)
    );
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "{mode:o}");
    let text = std::fs::read_to_string(&file).unwrap();
    let doc = tiles_intent::document::Document::read(&text).unwrap();
    assert_eq!(doc.cards.len(), 8);
    assert_eq!(doc.view.hidden.get("c7"), Some(&vec!["Card".to_string()]));
    let first = updates(&trace, "first")[0].to_string();

    let mut again = Pane::start("reopen", &file, &[]);
    again.first_frame();
    again.send(b"q");
    let (status, out, trace) = again.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(has(&out, b"board.json"), "the status line names the file");
    assert!(has(&out, b"1 hidden"), "the series is still hidden");
    let reopened = updates(&trace, "first")[0];
    assert_eq!(
        first.rsplit(' ').next(),
        reopened.rsplit(' ').next(),
        "the same cards: {first} against {reopened}"
    );
}

// ADR-198: a card that reads a file names a path, so a dashboard holding
// one is refused before the screen is taken, and no file is written.
#[test]
fn a_dashboard_with_a_file_card_is_refused_on_save() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-save-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("orders.csv"),
        "region,orders\nGermany,5\nFrance,3\n",
    )
    .unwrap();
    let call = dir.join("call.json");
    std::fs::write(
        &call,
        r#"{"v":1,"form":"column","title":"Germany places the most orders",
        "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
        "data":{"file":{"path":"orders.csv"}}}"#,
    )
    .unwrap();
    let file = dir.join("board.json");
    let out = std::process::Command::new(TILES)
        .args(["pane", "call.json", "--save", "board.json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let exists = file.exists();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("reads its rows from a file"), "{err}");
    assert!(err.contains("cannot be saved"), "{err}");
    assert!(!exists, "nothing is written");
}
