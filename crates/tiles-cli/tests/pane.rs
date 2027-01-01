//! `tiles pane` through a real pseudo-terminal (ADR-063, ADR-065): the test
//! answers the pane's probe as a terminal with pixel mouse reports does,
//! moves the pointer onto a mark or a legend entry it finds with the same
//! layout code, clicks it or presses a key, and reads every byte the pane
//! writes and the trace it keeps. The panic, the stress grid and the settle
//! window a test sets exist only with debug assertions on; the rest runs
//! wherever the pane is built, a nightly build included (ADR-197).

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
    b"\x1b[?2026l\x1b[?1016l\x1b[?1006l\x1b[?1003l\x1b[?1004l\x1b[?2004l\x1b_Ga=d,d=A,q=2\x1b\\\x1b[?25h\x1b[?1049l";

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

/// This test's turn to run a pane, once every other has ended.
fn turn() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How long a pane may take to end once a test has asked it to.
const ENDS_WITHIN: Duration = Duration::from_secs(120);

/// How long a pane may take to say the next thing on its line.
#[cfg(any(debug_assertions, feature = "nightly"))]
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
        Self::start_on(turn(), name, fixture, env, size, cwd)
    }

    /// [`Pane::start_in`] on a `turn` taken already.
    fn start_on(
        turn: std::sync::MutexGuard<'static, ()>,
        name: &str,
        fixture: &Path,
        env: &[(&str, &str)],
        size: (u16, u16),
        cwd: Option<&Path>,
    ) -> Self {
        Self::start_args(turn, name, &[fixture.as_os_str()], env, size, cwd)
    }

    /// [`Pane::start_in`] with `args` after `pane`, before `--trace`.
    fn start_with(
        name: &str,
        args: &[&std::ffi::OsStr],
        env: &[(&str, &str)],
        size: (u16, u16),
        cwd: Option<&Path>,
    ) -> Self {
        Self::start_args(turn(), name, args, env, size, cwd)
    }

    /// [`Pane::start_with`] on a `turn` taken already.
    fn start_args(
        turn: std::sync::MutexGuard<'static, ()>,
        name: &str,
        args: &[&std::ffi::OsStr],
        env: &[(&str, &str)],
        size: (u16, u16),
        cwd: Option<&Path>,
    ) -> Self {
        let (rows, cols) = size;
        let dir = std::env::temp_dir().join(format!("tiles-pane-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let trace = dir.join("trace.txt");
        let (pty, pts) = pty_process::blocking::open().unwrap();
        // `TILES_TEST_SIZE` (rows`x`columns) overrides `size`.
        let (rows, cols) = env
            .iter()
            .find(|(k, _)| *k == "TILES_TEST_SIZE")
            .and_then(|(_, v)| v.split_once('x'))
            .map_or((rows, cols), |(r, c)| {
                (r.parse().unwrap(), c.parse().unwrap())
            });
        pty.resize(self::size(rows, cols)).unwrap();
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
        // With no scale set a pane finds its own (ADR-179), so each draws at
        // 2 on any machine only with the displays left unasked and, where
        // the test names no settings of its own, with none saved to read.
        let settings = env
            .iter()
            .any(|(k, _)| ["TILES_CONFIG_DIR", "XDG_CONFIG_HOME", "HOME"].contains(k));
        let mut cmd = pty_process::blocking::Command::new(TILES)
            .arg("pane")
            .args(args)
            .arg("--trace")
            .arg(&trace)
            .args(agent.iter().flat_map(|a| ["--agent", *a]))
            .args(linked.then_some("--linked"))
            .env("TILES_CACHE_DIR", cache)
            // What a save notes stays in the test's own folder.
            .env("TILES_STATE_DIR", dir.join("state"))
            .env("TILES_THEME", tiles_engine::Theme::default().name())
            .env("TILES_DISPLAYS", "off")
            .env("TERM", "xterm-256color")
            .env_remove("TERM_PROGRAM")
            .env_remove("TILES_SCALE")
            .env_remove("TMUX")
            .env_remove("STY")
            .env_remove("HERDR_PANE_ID")
            .env_remove("HERDR_SESSION");
        if !settings {
            cmd = cmd.env("TILES_CONFIG_DIR", dir.join("config"));
        }
        if let Some((_, cwd)) = env.iter().find(|(k, _)| *k == "TILES_TEST_CWD") {
            cmd = cmd.current_dir(cwd);
        }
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

    /// Answers the probe, and waits for nothing after it.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    fn answer(&mut self) {
        self.wait_for(b"\x1b[c");
        self.send(PROBE_REPLY);
    }

    /// Waits for the first frame, ended by the status line and the end of
    /// its update, and returns where it ends.
    fn first_frame(&mut self) -> usize {
        let status = self.wait_from(0, b" close");
        self.wait_from(status, b"\x1b[?2026l")
    }

    /// Waits, from byte `from`, until a pane whose call names a source has
    /// drawn its cards in place of the waiting ones (ADR-220), and answers
    /// the question that update ends with, which fences the input meant
    /// for the waiting cards. Returns where the update ends.
    fn cards_in_place(&mut self, from: usize) -> usize {
        let end = self.wait_from(from, b"\x1b[?2026l\x1b[c");
        self.send(b"\x1b[?62;22c");
        end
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

    /// [`Pane::wait_trace`], failing at once when the pane ends first.
    fn wait_trace_alive(&mut self, what: &str, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(120);
        while self.trace().matches(what).count() < n {
            let ended = self.child.try_wait().unwrap();
            assert!(
                ended.is_none(),
                "the pane ended ({ended:?}) before {what}:\n{}",
                self.trace()
            );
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
        Self::in_view(json, Some(ROWS - 1))
    }

    /// The call `json` laid out for a pane whose page has `view` rows, or
    /// with `None` as its cards stand before any page is fitted to its
    /// pane: how a pane far shorter than the page shows it.
    fn in_view(json: &str, view: Option<u16>) -> Self {
        let refuse = |_: tiles_mcp::card::Query<'_>, _: Instant| -> Result<_, String> {
            Err("the fixture holds its rows".into())
        };
        Self::read(json, &refuse, view, None)
    }

    /// [`Dashboard::of`] with the rows `fetch` gives, under the note the
    /// pane writes for fetched rows (ADR-220): `from`, where they came
    /// from, and the time it asked, here a stand-in as long as any.
    fn fetched(json: &str, fetch: &tiles_mcp::card::Fetch<'_>, from: &str) -> Self {
        let note = format!("{from} · asked at 00:00");
        Self::read(json, fetch, Some(ROWS - 1), Some(note))
    }

    fn read(
        json: &str,
        fetch: &tiles_mcp::card::Fetch<'_>,
        view: Option<u16>,
        note: Option<String>,
    ) -> Self {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let mut call = tiles_mcp::card::Call::read(json, &painter, fetch).unwrap();
        if let (Some(note), Some(heading)) = (note, call.heading.as_mut()) {
            heading.note = Some(match heading.note.take() {
                Some(written) => format!("{written} · {note}"),
                None => note,
            });
        }
        let look = tiles_mcp::card::Look {
            theme: tiles_engine::Theme::default(),
            term_cols: COLS,
            cell_px: (f32::from(CELL.0), f32::from(CELL.1)),
            ..tiles_mcp::card::Look::default()
        };
        let (laid, order) = call
            .lay_out_pane(&call.intents, &painter, &look, view)
            .unwrap();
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
        has(&out, b"1 value highlighted, 4 cards"),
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

// ADR-222: the tooltip goes when the pane loses the keyboard and when the
// terminal reports that the pointer left the window (kitty's report, bit 8
// of its first number), and the pointer's next report has it again.
#[test]
fn a_pane_that_loses_the_keyboard_or_the_pointer_takes_its_tooltip_away() {
    const SHOWN: &[u8] = b"i=6999990,p=1,";
    const FREED: [&[u8]; 2] = [b"a=d,d=I,q=2,i=6999990\x1b", b"a=d,d=I,q=2,i=6999992\x1b"];
    let (x, y) = first_bar();
    let mut pane = Pane::start("tooltip-goes", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    pane.send(&report(35, x, y, 'M'));
    let hovered = pane.wait_from(first, b"\x1b[?2026l");
    assert!(has(&pane.seen[first..hovered], SHOWN), "a tooltip");
    // The keyboard goes: the ring and the tooltip are freed, nothing placed.
    pane.send(b"\x1b[O");
    let away = pane.wait_from(hovered, b"\x1b[?2026l");
    for freed in FREED {
        assert!(
            has(&pane.seen[hovered..away], freed),
            "freed with the keyboard"
        );
    }
    assert!(!has(&pane.seen[hovered..away], b",p=1,"));
    pane.send(&report(35, x, y, 'M'));
    let back = pane.wait_from(away, b"\x1b[?2026l");
    assert!(has(&pane.seen[away..back], SHOWN), "back with the pointer");
    // The pointer leaves the window, as kitty reports it.
    pane.send(b"\x1b[<288;1;1M");
    let left = pane.wait_from(back, b"\x1b[?2026l");
    for freed in FREED {
        assert!(has(&pane.seen[back..left], freed), "freed with the pointer");
    }
    assert!(!has(&pane.seen[back..left], b",p=1,"));
    pane.send(&report(35, x, y, 'M'));
    let again = pane.wait_from(left, b"\x1b[?2026l");
    assert!(has(&pane.seen[left..again], SHOWN), "back once more");
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(updates(&trace, "focus").len(), 1, "{trace}");
    assert_eq!(updates(&trace, "leave").len(), 1, "{trace}");
    assert_eq!(updates(&trace, "hover").len(), 3, "{trace}");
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
            let focused = "1 value highlighted";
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

/// A pane started with no `TILES_SCALE` draws at the scale `tiles run`
/// finds (ADR-179): here the one saved with `tiles setup --scale`, since
/// these tests leave the displays unasked. A scale that is set wins over
/// it, and with neither the pane draws at 2.
#[test]
fn a_pane_given_no_scale_draws_at_the_saved_one_and_a_scale_that_is_set_wins() {
    let dir = std::env::temp_dir().join(format!("tiles-scale-settings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("config.json"), r#"{"scale": 1}"#).unwrap();
    let saved = ("TILES_CONFIG_DIR", dir.to_str().unwrap());
    for (name, env, scale) in [
        ("scale-saved", &[saved][..], "1"),
        ("scale-set", &[saved, ("TILES_SCALE", "2")], "2"),
        ("scale-none", &[], "2"),
    ] {
        let mut pane = Pane::start(name, &fixture("dashboard.json"), env);
        pane.first_frame();
        pane.send(b"q");
        let (status, _, trace) = pane.finish();
        assert!(status.success(), "{name}: {status:?}");
        let start = trace.lines().find(|l| l.contains(" start ")).unwrap();
        assert!(
            start.ends_with(&format!(" scale={scale}")),
            "{name}: {start}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
// timing). Here the steps are 20 ms apart. The pane is told to wait for the
// size to stay 300 ms, not its own 60 ms: two resizes on a loaded Mac runner
// take up to some 85 ms more than the sleep between them, so a 60 ms window
// cannot be judged there. A try whose steps still came 290 ms or more apart
// told two sizes, and the pane rightly drew the first: such a try proves
// nothing and is made again. So does a try whose second step came as the
// pane's 600 ms wait for its size ran out: the pane rightly drew what it had
// been told by then, and the cap, not the window, decided the frame.
#[cfg(debug_assertions)]
#[test]
fn a_split_told_its_size_late_is_first_drawn_at_that_size() {
    /// The window the pane is given, in milliseconds.
    const QUIET: &str = "300";
    /// That window, less what a signal may take to arrive.
    const APART: Duration = Duration::from_millis(290);
    /// The pane's longest wait for its size. It mirrors `size::WAIT` in
    /// src/pane/size.rs, which this test cannot reach, and must change with it.
    const CAP: Duration = Duration::from_millis(600);
    /// The cap, less what a signal may take to arrive.
    const BEFORE_CAP: Duration = CAP.saturating_sub(Duration::from_millis(10));
    let mut void = Vec::new();
    for _ in 0..5 {
        let line = Line::new();
        let mut pane = Pane::start(
            "late-size",
            &fixture("dashboard.json"),
            &[
                ("TILES_TEST_AGENT", line.address.as_str()),
                ("TILES_TEST_SIZE", "24x80"),
                ("TILES_TEST_QUIET", QUIET),
            ],
        );
        pane.answer();
        let answered = Instant::now();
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
        let last = answered.elapsed();
        pane.first_frame();
        pane.send(b"q");
        let (status, out, trace) = pane.finish();
        assert!(status.success(), "{status:?}");
        if gap >= APART || last >= BEFORE_CAP {
            void.push((gap, last));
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
    panic!(
        "no try told both sizes within {APART:?} of each other and the last \
         within {BEFORE_CAP:?} of the answer; (apart, last after the answer): {void:?}"
    );
}

// A terminal that never says another size is drawn at once, unless the pane
// is in a split and the size is the one a terminal starts with.
#[cfg(any(debug_assertions, feature = "nightly"))]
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

#[cfg(any(debug_assertions, feature = "nightly"))]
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
    // The line opens by erasing its row, which nothing else does.
    let Some(at) = text.rfind("\x1b[2K") else {
        return String::new();
    };
    let mut plain = String::new();
    let mut rest = text[at + 4..].chars();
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
    assert!(
        line.contains("click a value to highlight it on every chart"),
        "{line}"
    );
    // ADR-205: plain words, and no name of a file or a card.
    assert!(
        !line.contains("tiles pane") && !line.contains("dashboard.json"),
        "{line}"
    );
    assert!(line.ends_with(" q  close  "), "{line:?}");
    pane.send(&[report(0, 1, 1, 'M'), report(0, 1, 1, 'm')].concat());
    let missed = pane.wait_from(first, b"\x1b[?2026l");
    let line = status_line(&pane.seen[first..missed]);
    assert!(line.contains("no value there"), "{line}");
    assert!(!line.contains("highlighted"), "{line}");
    // Away, and back: where no terminal keeps a press, that is not news,
    // and the line stays as it was (review round 3, item 11).
    pane.send(b"\x1b[O");
    pane.send(b"\x1b[I");
    let back = missed;
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    let picked = pane.wait_from(back, b"\x1b[?2026l");
    let line = status_line(&pane.seen[back..picked]);
    // The pick, never its value: that is only drawn, in the heading's chip.
    assert!(line.contains("1 value highlighted"), "{line}");
    assert!(!line.contains("Germany"), "{line}");
    assert!(!line.contains("keyboard now"), "{line}");
    // Empty space takes the focus off and says both.
    pane.send(&[report(0, 1, 1, 'M'), report(0, 1, 1, 'm')].concat());
    let cleared = pane.wait_from(picked, b"\x1b[?2026l");
    let line = status_line(&pane.seen[picked..cleared]);
    assert!(line.contains("no value there, highlight cleared"), "{line}");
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
        line.contains("click a value to highlight it, again if nothing happens"),
        "{line}"
    );
    pane.send(b"\x1b[O");
    let away = pane.wait_from(first, b"\x1b[?2026l");
    let line = status_line(&pane.seen[first..away]);
    assert!(
        line.contains("click the pane, then click a value to highlight it"),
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
    assert!(line.contains("1 value highlighted"), "{line}");
    assert!(!line.contains("Germany"), "{line}");
    // Away again with a pick: the line keeps the pick and says the same.
    pane.send(b"\x1b[O");
    let away = pane.wait_from(picked, b"\x1b[?2026l");
    let line = status_line(&pane.seen[picked..away]);
    assert!(
        line.contains("1 value highlighted") && line.contains("click the pane"),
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

/// The middle of the stacked bars' legend entry for Card, in device pixels
/// on the pane.
fn card_entry(board: &Dashboard) -> (u32, u32) {
    let (_, card) = board.card("stacked-bar");
    let legend = board.painter.engine().legend(&card.scene, board.look.scale);
    let entry = legend
        .iter()
        .find(|l| l.label == "Card")
        .unwrap_or_else(|| panic!("a legend entry for Card in {legend:?}"));
    on_pane(
        card,
        i32::midpoint(entry.left, entry.right),
        i32::midpoint(entry.top, entry.bottom),
    )
}

/// The kind of every update the pane wrote, in order.
fn kinds(trace: &str) -> Vec<&str> {
    trace
        .lines()
        .filter(|l| l.contains(" write update="))
        .filter_map(|l| l.split("kind=").nth(1)?.split(' ').next())
        .collect()
}

// ADR-210: text pasted into the pane comes between the bracketed paste
// markers (mode 2004) and is no key: a pasted `q` closes nothing, a pasted `r` resets
// nothing and nothing is drawn for it, whatever it holds; the keys typed
// after it act as they did.
#[test]
fn pasted_text_is_read_as_no_key() {
    let board = Dashboard::new();
    let (x, y) = card_entry(&board);
    let (bar_x, bar_y) = first_mark(&board, "bar");
    let mut pane = Pane::start("paste", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    // Something for a pasted `r` to reset: Card's series hidden.
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 1);
    // Every key the pane acts on, a line break, Control-C and Control-D.
    let pasted = b"r resets, s sorts, d drills, u goes up\r\nq quits\x03\x04";
    pane.send(&[b"\x1b[200~", &pasted[..], b"\x1b[201~"].concat());
    // The pointer on a bar: only a pane still there draws its hover, and
    // only once it read the paste.
    pane.send(&report(35, bar_x, bar_y, 'M'));
    pane.wait_trace_alive("kind=hover bytes", 1);
    assert_eq!(kinds(&pane.trace()), ["first", "click", "hover"]);
    pane.send(b"r");
    pane.wait_trace_alive("kind=reset bytes", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(kinds(&trace), ["first", "click", "hover", "reset"]);
    assert!(
        trace.contains(&format!(" paste bytes={} cut=no", pasted.len())),
        "one paste, dropped whole: {trace}"
    );
    assert!(
        has(&out[..first], b"\x1b[?2004h"),
        "bracketed paste is on by the first frame"
    );
    assert!(out.ends_with(LEAVE), "the screen comes back last");
    assert!(has(LEAVE, b"\x1b[?2004l"), "with bracketed paste off");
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
    // The card is on screen and its id is not (ADR-205).
    assert!(has(&out, b"click a value to highlight it"));
    assert!(!has(&out, id.as_bytes()), "the pane names no card");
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
        let status = pane.wait_from(0, b"\x1b[2K");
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
    assert!(!has(&out, id.as_bytes()), "the pane names no card");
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
/// starts no program; every other variable of this process is left out. Or
/// the session of an add-on with no server ([`Session::without_a_server`]).
#[cfg(any(debug_assertions, feature = "nightly"))]
struct Session {
    child: std::process::Child,
    replies: std::process::ChildStdout,
    heard: Vec<u8>,
    next: u64,
    /// What a session with no server keeps itself.
    own: Option<Own>,
    /// Whether the call answered last was refused, where the session has no
    /// server.
    refused: bool,
}

/// What Pi's extension keeps for its session (ADR-213): the cards its chart
/// tool drew, each with `tiles card`, whose ids go with every call.
#[cfg(any(debug_assertions, feature = "nightly"))]
struct Own {
    cache: PathBuf,
    drew: Vec<String>,
    /// The text of a chart drawn and not yet read.
    drawn: Option<String>,
}

#[cfg(any(debug_assertions, feature = "nightly"))]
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
        let mut cmd = Self::tiles(&["mcp"], cache);
        cmd.envs(env.iter().copied());
        Self::started(cmd, None)
    }

    /// The session of an add-on with no server (ADR-213), as Pi's extension
    /// keeps it: its chart tool is `tiles card`, and `tiles pane --session`
    /// answers the pane's tools, in the same terminal.
    fn without_a_server(cache: &Path) -> Self {
        let own = Own {
            cache: cache.to_path_buf(),
            drew: Vec::new(),
            drawn: None,
        };
        Self::started(Self::tiles(&["pane", "--session"], cache), Some(own))
    }

    /// `tiles <words>` as a session runs it, with the cache `cache`.
    fn tiles(words: &[&str], cache: &Path) -> std::process::Command {
        let mut cmd = std::process::Command::new(TILES);
        cmd.args(words)
            .env_clear()
            .env("HOME", cache.parent().unwrap())
            .env("TERM_PROGRAM", "vscode")
            .env("TILES_CACHE_DIR", cache)
            .env("TILES_COLS", COLS.to_string())
            .env("TILES_THEME", tiles_engine::Theme::default().name())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        cmd
    }

    fn started(mut cmd: std::process::Command, own: Option<Own>) -> Self {
        let mut child = cmd.spawn().unwrap();
        let replies = child.stdout.take().unwrap();
        Self {
            child,
            replies,
            heard: Vec::new(),
            next: 1,
            own,
            refused: false,
        }
    }

    /// Begins another session of the add-on as Pi's extension does: it
    /// forgets the cards it drew, and sends the line
    /// `fixtures/pi/pane.json` holds, which is not answered.
    fn begin_again(&mut self) {
        let pi: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/pi/pane.json"
            ))
            .unwrap(),
        )
        .unwrap();
        self.own.as_mut().unwrap().drew.clear();
        let mut to = self.child.stdin.as_ref().unwrap();
        writeln!(to, "{}", pi["newSession"]).unwrap();
    }

    /// Calls `tool` and returns its text.
    fn call(&mut self, tool: &str, args: &serde_json::Value) -> String {
        self.ask(tool, args);
        self.reply()
    }

    /// Calls `tool`, whose text [`Self::reply`] reads.
    fn ask(&mut self, tool: &str, args: &serde_json::Value) {
        let request = match &mut self.own {
            None => serde_json::json!({
                "jsonrpc": "2.0", "id": self.next, "method": "tools/call",
                "params": { "name": tool, "arguments": args },
            }),
            Some(own) if tool == "chart" => {
                let (id, text) = card_of(&own.cache, args);
                own.drew.push(id);
                own.drawn = Some(text);
                return;
            }
            Some(own) => serde_json::json!({
                "n": self.next, "tool": tool, "arguments": args, "drew": own.drew,
            }),
        };
        self.next += 1;
        let mut to = self.child.stdin.as_ref().unwrap();
        writeln!(to, "{request}").unwrap();
    }

    /// The text of the call asked last. A server that says nothing more
    /// within [`SAYS_WITHIN`] fails the test, with what it said so far.
    fn reply(&mut self) -> String {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        if let Some(drawn) = self.own.as_mut().and_then(|own| own.drawn.take()) {
            return drawn;
        }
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
        let text = if self.own.is_some() {
            // One line a call, with the call's number.
            assert_eq!(reply["n"], self.next - 1, "{reply}");
            self.refused = reply["isError"]
                .as_bool()
                .unwrap_or_else(|| panic!("{reply}"));
            &reply["text"]
        } else {
            &reply["result"]["content"][0]["text"]
        };
        text.as_str()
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

/// Draws `call` with `tiles card -`, as Pi's extension does, into `cache`:
/// the card's id and the text the model reads.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn card_of(cache: &Path, call: &serde_json::Value) -> (String, String) {
    let mut child = Session::tiles(&["card", "-"], cache).spawn().unwrap();
    write!(child.stdin.take().unwrap(), "{call}").unwrap();
    let out = child.wait_with_output().unwrap();
    let said: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {:?}", String::from_utf8_lossy(&out.stdout)));
    assert_eq!(said["ok"], true, "{said}");
    (
        said["card"].as_str().unwrap().to_string(),
        said["text"].as_str().unwrap().to_string(),
    )
}

#[cfg(any(debug_assertions, feature = "nightly"))]
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ADR-073: the agent opens the pane on a card it drew and reads what the
// user clicked there: the card, the column and the rows it sent itself, and
// none of the labels, with or without the opt-in for Omni's values.
#[cfg(any(debug_assertions, feature = "nightly"))]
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
        assert!(
            said.contains(": highlighted a value by region, row"),
            "{said}"
        );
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
            ["cards", "drill", "hidden", "highlight", "sort", "title"]
        );
        assert_eq!(card["highlight"]["column"], "region", "{json}");
        assert!(
            !card["highlight"]["rows"].as_array().unwrap().is_empty(),
            "{json}"
        );
        assert_eq!(card["highlight"]["labels"], serde_json::json!([]), "{json}");
        // The titles are the model's own words; nothing else names a region.
        let mut untitled = card.clone();
        untitled["title"] = serde_json::Value::Null;
        untitled["highlight"]["title"] = serde_json::Value::Null;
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

// ADR-213: a session whose add-on has no server, as Pi's, opens the pane on
// a card its chart tool drew with `tiles card` and reads what the user
// clicked there, through `tiles pane --session`, in the words and by the
// rules of the server's two tools: only a card the session drew, the command
// where nothing can be split, the rows by position and no label.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_session_with_no_server_opens_the_pane_on_its_card_and_reads_a_click() {
    let (x, y) = first_bar();
    let name = "no-server";
    let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let mut session = Session::without_a_server(&cache);
    let nothing = serde_json::json!({});
    let said = session.call("pane_state", &nothing);
    assert!(
        said.starts_with("This session has opened no pane"),
        "{said}"
    );
    assert!(!session.refused, "{said}");
    // The cache holds every session's cards: one this session did not draw
    // is refused, and opens nothing.
    let column = serde_json::json!({
        "v": 1, "form": "column", "title": "Signups dipped in W3",
        "fields": { "x": "week", "y": "signups" },
        "data": { "rows": [ { "week": "W1", "signups": 412 }, { "week": "W3", "signups": 298 } ] },
    });
    let (another, _) = card_of(&cache, &column);
    let said = session.call("pane_open", &serde_json::json!({ "card": another }));
    assert_eq!(
        said,
        format!(
            "Tiles' pane_open refused: no card {another} drawn in this session; draw it with \
             the chart tool and pass that result's card id"
        )
    );
    assert!(session.refused);
    let said = session.call("pane_state", &nothing);
    assert!(
        said.starts_with("This session has opened no pane"),
        "{said}"
    );
    // Its own card opens as the server's does: here, by the command.
    let (mut pane, id) = session.open(name, &cache);
    assert_ne!(id, another);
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
    assert!(
        said.contains(": highlighted a value by region, row"),
        "{said}"
    );
    let unquoted: String = said.split('"').step_by(2).collect();
    for label in ["Germany", "France", "Spain", "Italy"] {
        assert!(!unquoted.contains(label), "{label} in {said}");
    }
    let said = session.call("pane_state", &serde_json::json!({ "card": id }));
    let Some((_, json)) = said.rsplit_once("\nAs JSON: ") else {
        panic!("{said}");
    };
    let read: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(read[&id]["highlight"]["column"], "region", "{json}");
    assert_eq!(
        read[&id]["highlight"]["labels"],
        serde_json::json!([]),
        "{json}"
    );
    assert!(!session.refused, "{said}");
    let other = session.call("pane_state", &serde_json::json!({ "card": "ffffff" }));
    assert!(other.contains("not card ffffff"), "{other}");
    assert!(session.refused, "{other}");
    assert!(files(&dir) == before, "a pick reached the disk");
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(updates(&trace, "agent").len(), 0, "{trace}");
    let said = session.call("pane_state", &nothing);
    assert!(said.starts_with("The user closed the pane"), "{said}");
    // It ends when its input does, as it does when Pi ends.
    drop(session.child.stdin.take());
    let ends = Instant::now() + ENDS_WITHIN;
    let status = loop {
        if let Some(status) = session.child.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < ends, "the session's command did not end");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(status.success(), "{status:?}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-213: Pi's next session keeps the same command. It reads no pane and
// nothing the user clicked on the one the session before opened, and its
// first card is shown in that same pane, with no other one asked for; a
// click there is read as that card's.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_new_session_reads_no_pane_and_shows_its_first_card_in_the_one_before() {
    let (x, y) = first_bar();
    let name = "new-session";
    let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    let mut session = Session::without_a_server(&cache);
    let nothing = serde_json::json!({});
    let (mut pane, old) = session.open(name, &cache);
    pane.first_frame();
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
    assert!(
        said.contains(": highlighted a value by region, row"),
        "{said}"
    );
    session.begin_again();
    for args in [nothing.clone(), serde_json::json!({ "card": old })] {
        let said = session.call("pane_state", &args);
        assert_eq!(
            said,
            "This session has opened no pane; pane_open opens one."
        );
        assert!(!session.refused, "{said}");
    }
    let said = session.call("pane_open", &serde_json::json!({ "card": old }));
    assert!(
        said.contains(&format!("no card {old} drawn in this session")),
        "{said}"
    );
    // Its own card, another dashboard.
    let mut next: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    next["dashboard"]["title"] = "Orders this quarter".into();
    let drawn = session.call("chart", &next);
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    assert_ne!(id, old);
    while let Ok(chunk) = pane.chunks.try_recv() {
        pane.seen.extend_from_slice(&chunk);
    }
    let from = pane.seen.len();
    // This test is the pane's terminal, so it answers while the command
    // waits. A pane slow to draw the card is said to be loading it; either
    // way the answer names this session's card and no other.
    let opened = session.call("pane_open", &serde_json::json!({ "card": id }));
    assert!(
        [
            format!("The pane now shows card {id}."),
            format!("The pane is loading card {id}."),
        ]
        .contains(&opened),
        "{opened}"
    );
    assert!(!session.refused);
    // The card's update ends with the pane's question to its terminal, and
    // a press that comes before the answer is taken as meant for the card
    // before: this test answers as a terminal does, so its click counts
    // however soon it comes.
    pane.wait_from(from, b"\x1b[?2026l\x1b[c");
    pane.send(b"\x1b[?62;22c");
    assert!(pane.child.try_wait().unwrap().is_none(), "the same process");
    let said = session.call("pane_state", &nothing);
    assert!(
        said.starts_with(&format!(
            "The pane is open on card {id}, \"Orders this quarter\""
        )),
        "{said}"
    );
    assert!(said.ends_with("The user has picked nothing."), "{said}");
    let (x, y) = first_mark(&Dashboard::of(&next.to_string()), "bar");
    pane.send(&[report(0, x, y, 'M'), report(0, x, y, 'm')].concat());
    pane.wait_trace("kind=click bytes", 2);
    let said = session.call("pane_state", &serde_json::json!({ "card": id }));
    assert!(said.contains(&format!("card {id}")), "{said}");
    assert!(!said.contains(&old), "{said}");
    let Some((_, json)) = said.rsplit_once("\nAs JSON: ") else {
        panic!("{said}");
    };
    let read: serde_json::Value = serde_json::from_str(json).unwrap();
    assert_eq!(read[&id]["highlight"]["column"], "region", "{json}");
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-213: the session's side takes no word after its flag, and says so as
// any misuse is said.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_sessions_side_of_the_pane_takes_no_arguments() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-session-words-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = Session::tiles(&["pane", "--session", "a1b2c3"], &dir.join("cache"))
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(out.stdout, b"");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "tiles: pane --session takes no arguments\nSee tiles pane --help.\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-073: the server runs no program in tmux, whatever terminal that is in,
// and writes no file; the command it gives instead is the linked pane on that
// card, whose picks it reads.
#[cfg(any(debug_assertions, feature = "nightly"))]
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
    assert!(
        said.contains(": highlighted a value by region, row"),
        "{said}"
    );
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(said.starts_with("The user closed the pane"), "{said}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A session's variables in a kitty whose `kitten` is the first on `path`
/// and whose remote control listens on `socket`. kitty sets no
/// `TERM_PROGRAM` of its own.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn kitty_env<'a>(path: &'a str, socket: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("PATH", path),
        ("TERM_PROGRAM", ""),
        ("TERM", "xterm-kitty"),
        ("KITTY_WINDOW_ID", "1"),
        ("KITTY_LISTEN_ON", socket),
    ]
}

// ADR-073: a terminal whose split command does not answer in time
// may have split all the same (iTerm2 did, behind a sheet of its own). The
// pane that starts in that split is what says so: the agent is told it is
// open, and is not given a command for a second one. kitty stands for such
// a terminal here: its command is found on PATH.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_split_whose_command_never_answers_is_open_once_its_pane_starts() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-pane-unanswereds-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (bin, cache) = (dir.join("bin"), dir.join("cache"));
    std::fs::create_dir_all(&bin).unwrap();
    let asked = dir.join("asked");
    // kitty, which splits, says what it was asked to run in the split, and
    // never answers.
    let kitten = bin.join("kitten");
    std::fs::write(
        &kitten,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.part'\nmv '{0}.part' '{0}'\nexec sleep 60\n",
            asked.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&kitten, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut session = Session::start_with(&cache, &kitty_env(&path, "unix:/tmp/kitty-unanswered"));
    let chart: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    let drawn = session.call("chart", &chart);
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    // The tool waits a while for the pane to start: the turn is taken
    // first, so the pane does not wait for other tests' panes meanwhile.
    let turn = turn();
    session.ask("pane_open", &serde_json::json!({ "card": id }));
    let start = Instant::now();
    let words = loop {
        if let Ok(words) = std::fs::read_to_string(&asked) {
            break words;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "kitten was never run"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let words: Vec<&str> = words.lines().collect();
    assert_eq!(
        words[..11],
        [
            "@",
            "--to",
            "unix:/tmp/kitty-unanswered",
            "launch",
            "--match",
            "window_id:1",
            "--next-to",
            "id:1",
            "--location=vsplit",
            "--keep-focus",
            "--"
        ]
    );
    let [.., "pane", card, "--agent", agent] = words[..] else {
        panic!("{words:?}");
    };
    assert_eq!(card, id);
    let mut pane = Pane::start_on(
        turn,
        "unanswered",
        Path::new(&id),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", agent),
            ("TILES_TEST_CWD", dir.to_str().unwrap()),
        ],
        (ROWS, COLS),
        None,
    );
    pane.first_frame();
    let said = session.reply();
    assert_eq!(
        said,
        format!("The pane is open on card {id}, in a window beside this one in kitty.")
    );
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    let said = session.call("pane_state", &serde_json::json!({}));
    assert!(said.starts_with("The user closed the pane"), "{said}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `tiles run` sets for its server, so the card of a chart call is the
/// session's and has an entrance: what the wrapper sends ahead and draws.
/// The harness it names makes the chart call's `pane` key the server's.
#[cfg(any(debug_assertions, feature = "nightly"))]
const RUN: [(&str, &str); 4] = [
    ("TILES_SESSION", "0000000000000007"),
    ("TILES_FRAMES", "10"),
    ("TILES_DRAW", "block"),
    ("TILES_HARNESS", "claude"),
];

/// The dashboard fixture as a chart call that asks for the pane (ADR-203).
#[cfg(any(debug_assertions, feature = "nightly"))]
fn dashboard_for_the_pane() -> serde_json::Value {
    let mut chart: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture("dashboard.json")).unwrap()).unwrap();
    chart["pane"] = true.into();
    chart
}

/// The files in `cache` that hold an entrance frame of a card.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn frames_in(cache: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(cache.join("cards"))
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter(|n| n.contains("-anim-"))
        .collect();
    found.sort();
    found
}

// ADR-203: a dashboard asked for the pane is drawn there and nowhere in the
// conversation. Its result gives the model no block to copy and no surface
// a picture to draw, and its card is not the session's, so the wrapper
// sends nothing ahead. The pane's tools still take its id.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_dashboard_asked_for_the_pane_opens_there_with_nothing_drawn_inline() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = std::env::temp_dir().join(format!("tiles-chart-pane-opens-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (bin, cache) = (dir.join("bin"), dir.join("cache"));
    std::fs::create_dir_all(&bin).unwrap();
    let asked = dir.join("asked");
    // kitty, which splits, says what it was asked to run in the split.
    let kitten = bin.join("kitten");
    std::fs::write(
        &kitten,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{0}.part'\nmv '{0}.part' '{0}'\nexec sleep 60\n",
            asked.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&kitten, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let mut env = kitty_env(&path, "unix:/tmp/kitty-direct").to_vec();
    env.extend(RUN);
    let mut session = Session::start_with(&cache, &env);
    // The tool waits for the pane to start: the turn is taken first, so the
    // pane does not wait for other tests' panes meanwhile.
    let turn = turn();
    session.ask("chart", &dashboard_for_the_pane());
    let start = Instant::now();
    let words = loop {
        if let Ok(words) = std::fs::read_to_string(&asked) {
            break words;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "kitten was never run"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let words: Vec<&str> = words.lines().collect();
    let [.., "pane", id, "--agent", agent] = words[..] else {
        panic!("{words:?}");
    };
    let mut pane = Pane::start_on(
        turn,
        "direct",
        Path::new(id),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", agent),
            ("TILES_TEST_CWD", dir.to_str().unwrap()),
        ],
        (ROWS, COLS),
        None,
    );
    pane.first_frame();
    let said = session.reply();
    assert!(
        said.starts_with(&format!(
            "Tiles opened the dashboard \"Payments, Q2 2026\" of 8 cards in the pane beside \
             this terminal (card {id}): "
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "\nThe pane is open on card {id}, in a window beside this one in kitty.\n"
        )),
        "{said}"
    );
    // Nothing a surface draws a card from, and nothing for the model to
    // copy into its reply.
    for drawn in ["[tile:", "```", "PNG: ", " cells)", "(id "] {
        assert!(!said.contains(drawn), "{drawn:?} in {said}");
    }
    assert!(
        said.ends_with("in the pane.\nIt is beside this terminal."),
        "{said}"
    );
    // The one card in the cache is no session's and has no entrance: the
    // wrapper draws and sends ahead only its own session's cards.
    let cards = tiles_mcp::cache::Cache::open(&cache).unwrap();
    let meta = cards.read_meta(id).unwrap();
    assert_eq!(meta["session"], serde_json::Value::Null, "{meta}");
    assert_eq!(meta["frames"], 0, "{meta}");
    assert_eq!(cards.session_cards(7), Vec::<String>::new());
    assert_eq!(frames_in(&cache), Vec::<String>::new());
    // The pane's tools take the card as one this session drew.
    let again = session.call("pane_open", &serde_json::json!({ "card": id }));
    assert!(again.contains(&format!("card {id}")), "{again}");
    // On the block route, opening a card the pane shows tells the model to
    // keep that card's block out of its reply (ADR-203).
    assert!(
        again.ends_with(&format!(
            "\nCard {id} now shows in the pane: leave its [tile:] block out of your reply."
        )),
        "{again}"
    );
    let state = session.call("pane_state", &serde_json::json!({}));
    assert!(state.contains(&format!("card {id}")), "{state}");
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-203: where nothing can be split, the dashboard asked for the pane is
// drawn in the conversation once, as the session's card, and its result
// says why with the command that opens the pane by hand. That command
// still opens it.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_dashboard_asked_for_the_pane_where_nothing_splits_is_drawn_inline_with_the_command() {
    let dir = std::env::temp_dir().join(format!("tiles-chart-pane-inline-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    // VS Code's terminal, which Tiles cannot split.
    let mut session = Session::start_with(&cache, &RUN);
    let said = session.call("chart", &dashboard_for_the_pane());
    assert!(
        said.starts_with("Tiles drew a dashboard \"Payments, Q2 2026\" of 8 cards"),
        "{said}"
    );
    let id = said.split("(id ").nth(1).unwrap()[..6].to_string();
    // One block, whole, and the reason in a paragraph of its own before
    // the reply note.
    let cells = said.split(&format!("(id {id}, ")).nth(1).unwrap();
    let rows: usize = cells[..cells.find(" cells)").unwrap()]
        .split('x')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(said.matches("[tile:").count(), rows, "{said}");
    let why = "\n\nNo pane came up beside this terminal, so Tiles drew this here instead.\n\
               Tiles could not split VS Code";
    assert_eq!(said.matches(why).count(), 1, "{said}");
    assert!(
        said.find(why) < said.find("\n\nReply after the chart"),
        "{said}"
    );
    let line = said
        .lines()
        .find(|l| l.contains(&format!(" pane {id} --agent ")))
        .unwrap_or_else(|| panic!("no command in {said}"));
    let agent = line.rsplit(' ').next().unwrap();
    // The person reads both only in the reply, so its note asks for the
    // reason and for that command, which the result finds in the pane's own
    // words.
    assert!(
        said.contains(
            "\nReply after the chart: 1-2 own lines, none of its numbers; then tell the user in \
             plain words why it is not in the pane, and give them the command to run in a \
             split, on a line of its own, exactly as written above\n"
        ),
        "{said}"
    );
    assert!(!said.contains("Tell them so"), "{said}");
    // The card is the session's, so the wrapper draws it, and it is the
    // only one: the call was not drawn twice.
    let cards = tiles_mcp::cache::Cache::open(&cache).unwrap();
    let meta = cards.read_meta(&id).unwrap();
    assert_eq!(meta["session"], "0000000000000007", "{meta}");
    assert_eq!(meta["frames"], 0, "{meta}");
    assert_eq!(cards.session_cards(7), std::slice::from_ref(&id));
    assert_eq!(frames_in(&cache), Vec::<String>::new());
    // Asked before the pane starts: from then on this test is its
    // terminal and owes it an answer to its probe.
    let state = session.call("pane_state", &serde_json::json!({}));
    assert!(state.contains("has not started"), "{state}");
    let mut pane = Pane::start(
        "fallback",
        Path::new(&id),
        &[
            ("TILES_CACHE_DIR", cache.to_str().unwrap()),
            ("TILES_TEST_AGENT", agent),
            ("TILES_TEST_CWD", dir.to_str().unwrap()),
        ],
    );
    pane.first_frame();
    pane.send(b"q");
    let (status, _, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    drop(session);
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-073: the pane shows the card the session drew, whatever stands under
// that card's id in the directory the split starts in.
#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
            && opened.contains(": highlighted a value by region, row"),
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
    assert!(!line.contains(&id) && !line.contains(&old), "{line}");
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

#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
struct Line {
    master: std::fs::File,
    _slave: std::os::fd::OwnedFd,
    address: String,
}

#[cfg(any(debug_assertions, feature = "nightly"))]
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

// ADR-073, ADR-224: the command a Ghostty split is given names no line; the
// split's environment does, and no program the pane starts gets it from there.
#[cfg(any(debug_assertions, feature = "nightly"))]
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

#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
#[cfg(any(debug_assertions, feature = "nightly"))]
fn loading(name: &str) -> (Pane, Line, std::net::TcpListener, PathBuf) {
    loading_with(name, &[])
}

/// [`loading`] with `more` in the pane's environment.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn loading_with(name: &str, more: &[(&str, &str)]) -> (Pane, Line, std::net::TcpListener, PathBuf) {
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
    let mut env = vec![
        ("TILES_CACHE_DIR", cards.to_str().unwrap()),
        ("TILES_TEST_AGENT", address.as_str()),
        ("TILES_OMNI_URL", url.as_str()),
        ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
        ("TILES_OMNI_MODEL_ID", ""),
    ];
    env.extend_from_slice(more);
    let mut pane = Pane::start(name, Path::new("a1b2c3"), &env);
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
    pane.wait_for("opening another card…".as_bytes());
    (pane, line, omni, dir)
}

// ADR-073: a card that loads takes none of the ways out from the user.
#[cfg(any(debug_assertions, feature = "nightly"))]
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

/// A library that holds the process it is loaded into for 300 ms as that
/// process ends, after everything its program frees for the whole process on
/// the way out was freed.
#[cfg(all(debug_assertions, target_os = "linux"))]
const EXIT_HOLD: &str = "\
#include <time.h>
__attribute__((destructor)) static void hold(void) {
    struct timespec wait = {0, 300 * 1000000L};
    nanosleep(&wait, 0);
}
";

/// [`EXIT_HOLD`], built in `dir`. A process ends within microseconds of
/// freeing what it kept, so a thread that still reads it is seen once in
/// hundreds of runs; held there, it is seen every time.
#[cfg(all(debug_assertions, target_os = "linux"))]
fn exit_hold(dir: &Path) -> PathBuf {
    let source = dir.join("hold.c");
    let lib = dir.join("hold.so");
    std::fs::write(&source, EXIT_HOLD).unwrap();
    let built = std::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(&lib)
        .arg(&source)
        .output()
        .expect("this test builds a library with the C compiler `cc`");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    lib
}

// The drawing library frees its font reader for the whole process as the
// process ends. The thread that fetches another card's rows loads its fonts
// first, and one still loading them then read what was freed: the pane died
// of a segmentation fault after it had given the screen back.
#[cfg(all(debug_assertions, target_os = "linux"))]
#[test]
fn while_another_card_loads_a_pane_held_as_its_process_ends_still_ends_whole() {
    let built = std::env::temp_dir().join(format!("tiles-pane-exit-hold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&built);
    std::fs::create_dir_all(&built).unwrap();
    let hold = exit_hold(&built);
    for way in ["q", "TERM", "HUP"] {
        let (mut pane, line, omni, dir) = loading_with(
            &format!("held-{way}"),
            &[("LD_PRELOAD", hold.to_str().unwrap())],
        );
        match way {
            "q" => pane.send(b"q"),
            signal => {
                let killed = std::process::Command::new("kill")
                    .args([format!("-{signal}"), pane.child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(killed.success());
            }
        }
        let status = pane.exit();
        assert!(status.success(), "{way}: {status:?}");
        let (_, out, _) = pane.finish();
        assert!(out.ends_with(LEAVE), "{way}");
        drop((line, omni));
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&built);
}

// The card on screen answers as before, its picks are the agent's to read, and
// a query that failed is not one another pane would do better.
#[cfg(any(debug_assertions, feature = "nightly"))]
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
    from = pane.wait_from(from, "opening another card…".as_bytes());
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

/// How long a pane may take to draw its first frame while its rows are
/// still being asked for: far under the time the stand-in's Omni is left
/// unanswered, and far over a loaded machine's start.
#[cfg(debug_assertions)]
const FRAME_WITHIN: Duration = Duration::from_secs(20);

/// A pane a person started on a call whose one card's rows are Omni's,
/// which never answers: the pane, the Omni and the folder of its call.
#[cfg(debug_assertions)]
fn first_load(name: &str) -> (Pane, std::net::TcpListener, PathBuf) {
    first_load_with(name, &[])
}

/// [`first_load`] with `more` in the pane's environment.
#[cfg(debug_assertions)]
fn first_load_with(name: &str, more: &[(&str, &str)]) -> (Pane, std::net::TcpListener, PathBuf) {
    let (omni, url, dir) = omni_call(name);
    let mut env = vec![
        ("TILES_OMNI_URL", url.as_str()),
        ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
        ("TILES_OMNI_MODEL_ID", ""),
    ];
    env.extend_from_slice(more);
    let mut pane = Pane::start(name, &dir.join("call.json"), &env);
    pane.yes();
    (pane, omni, dir)
}

/// A folder for test `name` that holds `call.json`, a call whose one card's
/// rows are Omni's: an Omni that never answers, its address and the folder.
#[cfg(debug_assertions)]
fn omni_call(name: &str) -> (std::net::TcpListener, String, PathBuf) {
    let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let call = serde_json::json!({
        "v": 1, "form": "bar", "title": "Revenue by region",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "o.region", "y": "o.revenue" },
        "data": { "omni": { "topic": "orders", "fields": ["o.region", "o.revenue"] } },
    });
    let file = dir.join("call.json");
    std::fs::write(&file, call.to_string()).unwrap();
    // Connections wait in its backlog.
    let omni = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://127.0.0.1:{}", omni.local_addr().unwrap().port());
    (omni, url, dir)
}

impl Pane {
    /// Answers yes to the question a call file that names Omni or a
    /// warehouse is opened with (ADR-198), which is asked in the shell,
    /// before the screen is taken.
    #[cfg(debug_assertions)]
    fn yes(&mut self) {
        self.wait_for(b"Open it and ask for these rows? [y/N] ");
        self.send(b"y\r");
    }

    /// Whether `needle` arrives within `limit`, answering the probe on the
    /// way: for what a pane that waits for its rows may never write.
    #[cfg(debug_assertions)]
    fn sees_within(&mut self, needle: &[u8], limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut answered = has(&self.seen, b"\x1b[c");
        while !has(&self.seen, needle) {
            if Instant::now() >= deadline {
                return false;
            }
            if let Ok(chunk) = self.chunks.recv_timeout(Duration::from_millis(100)) {
                self.seen.extend_from_slice(&chunk);
            }
            if !answered && has(&self.seen, b"\x1b[c") {
                self.pty.write_all(PROBE_REPLY).unwrap();
                answered = true;
            }
        }
        true
    }
}

// The pane takes the screen and draws its frame before any row is here: the
// card says it waits for its rows, the status line says so too, and the pane
// reads its keys.
#[cfg(debug_assertions)]
#[test]
fn the_first_frame_comes_before_the_rows() {
    let (mut pane, omni, dir) = first_load("frame-first");
    assert!(
        pane.sees_within(b" close", FRAME_WITHIN),
        "no frame while Omni had not answered:\n{}",
        pane.trace()
    );
    pane.first_frame();
    let said = status_line(&pane.seen);
    assert!(said.contains("loading the rows…"), "{said:?}");
    // The frame is on the screen before the pane has written that it sent
    // it, and that it asks for the rows.
    pane.wait_trace(" load ", 1);
    let trace = pane.trace();
    let first = updates(&trace, "first");
    assert_eq!(first.len(), 1, "{trace}");
    assert!(first[0].contains(" cards=1"), "one waiting card: {trace}");
    assert!(trace.contains(" load "), "the rows are asked for: {trace}");
    assert!(!trace.contains(" loaded "), "no row is here: {trace}");
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    drop(omni);
    let _ = std::fs::remove_dir_all(&dir);
}

// A first card that loads takes none of the ways out from the user.
#[cfg(debug_assertions)]
#[test]
fn q_during_a_load_ends_at_once() {
    for way in ["q", "control-c", "INT", "TERM", "HUP"] {
        let (mut pane, omni, dir) = first_load(&format!("first-{way}"));
        assert!(
            pane.sees_within(b" close", FRAME_WITHIN),
            "{way}: no frame while Omni had not answered:\n{}",
            pane.trace()
        );
        pane.first_frame();
        let asked = Instant::now();
        match way {
            "q" => pane.send(b"q"),
            "control-c" => pane.send(b"\x03"),
            signal => {
                let killed = std::process::Command::new("kill")
                    .args([format!("-{signal}"), pane.child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(killed.success());
            }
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

// The drawing library frees its font reader for the whole process as the
// process ends. The thread that asks for a first card's rows loads its fonts
// before it asks, here 100 ms after the pane was closed, and one that did so
// as the process ended read what was freed: the pane died of a segmentation
// fault after it had given the screen back.
#[cfg(all(debug_assertions, target_os = "linux"))]
#[test]
fn a_first_load_in_a_pane_held_as_its_process_ends_still_ends_whole() {
    let built = std::env::temp_dir().join(format!("tiles-pane-first-hold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&built);
    std::fs::create_dir_all(&built).unwrap();
    let hold = exit_hold(&built);
    for way in ["q", "TERM", "HUP"] {
        let (mut pane, omni, dir) = first_load_with(
            &format!("held-first-{way}"),
            &[
                ("LD_PRELOAD", hold.to_str().unwrap()),
                ("TILES_TEST_ROWS_WAIT", "100"),
            ],
        );
        assert!(
            pane.sees_within(b" close", FRAME_WITHIN),
            "{way}: no frame while Omni had not answered:\n{}",
            pane.trace()
        );
        pane.first_frame();
        match way {
            "q" => pane.send(b"q"),
            signal => {
                let killed = std::process::Command::new("kill")
                    .args([format!("-{signal}"), pane.child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(killed.success());
            }
        }
        let status = pane.exit();
        assert!(status.success(), "{way}: {status:?}");
        let (_, out, _) = pane.finish();
        assert!(out.ends_with(LEAVE), "{way}");
        drop(omni);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let _ = std::fs::remove_dir_all(&built);
}

/// A pane a person started on a call whose one card's rows are a
/// warehouse's, which answers `wait` milliseconds after it is asked
/// (`TILES_TEST_WAREHOUSE_WAIT`): the pane and the folder of its call.
#[cfg(debug_assertions)]
fn warehouse_load(name: &str, wait: &str) -> (Pane, PathBuf) {
    warehouse_load_with(name, &[("TILES_TEST_WAREHOUSE_WAIT", wait)])
}

/// [`warehouse_load`] with the environment `env`.
#[cfg(debug_assertions)]
fn warehouse_load_with(name: &str, env: &[(&str, &str)]) -> (Pane, PathBuf) {
    let dir = std::env::temp_dir().join(format!("tiles-pane-{name}s-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let call = serde_json::json!({
        "v": 1, "form": "bar", "title": "Tuesday had the most orders",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "day", "y": "orders" },
        "data": { "warehouse": { "sql": "SELECT day, orders FROM orders_by_day" } },
    });
    let file = dir.join("call.json");
    std::fs::write(&file, call.to_string()).unwrap();
    let mut pane = Pane::start(name, &file, env);
    pane.yes();
    (pane, dir)
}

// ADR-220: a warehouse is asked on the pane's own thread, and the pane is
// closed all the same while it is: `q`, Control-C, Control-D and each signal
// that ends a pane end this one at once, with the screen given back, and not
// only once the warehouse answered, here six seconds later. A `q` typed
// after the Escape key is a `q` there too, and so is one typed after the
// Escape key closed the keys a `?` showed during the wait.
#[cfg(debug_assertions)]
#[test]
fn q_during_a_warehouse_load_ends_at_once() {
    let ways = [
        "q",
        "control-c",
        "control-d",
        "escape, q",
        "keys, escape, q",
        "INT",
        "TERM",
        "HUP",
        "QUIT",
    ];
    for way in ways {
        let name = format!("warehouse-{}", way.replace(", ", "-"));
        let (mut pane, dir) = warehouse_load(&name, "6000");
        assert!(
            pane.sees_within(b" close", FRAME_WITHIN),
            "{way}: no frame while the warehouse had not answered:\n{}",
            pane.trace()
        );
        pane.first_frame();
        pane.wait_trace_alive(" load what=first", 1);
        let asked = Instant::now();
        match way {
            "q" => pane.send(b"q"),
            "control-c" => pane.send(b"\x03"),
            "control-d" => pane.send(b"\x04"),
            "escape, q" => {
                pane.send(b"\x1b");
                std::thread::sleep(Duration::from_millis(300));
                pane.send(b"q");
            }
            "keys, escape, q" => {
                pane.send(b"?");
                std::thread::sleep(Duration::from_millis(100));
                pane.send(b"\x1b");
                std::thread::sleep(Duration::from_millis(300));
                pane.send(b"q");
            }
            signal => {
                let killed = std::process::Command::new("kill")
                    .args([format!("-{signal}"), pane.child.id().to_string()])
                    .status()
                    .unwrap();
                assert!(killed.success());
            }
        }
        let status = pane.exit();
        let waited = asked.elapsed();
        assert!(status.success(), "{way}: {status:?}");
        assert!(waited < Duration::from_millis(1300), "{way}: {waited:?}");
        let (_, out, trace) = pane.finish();
        assert!(out.ends_with(LEAVE), "{way}");
        assert!(
            !trace.contains(" loaded "),
            "{way}: no row was here: {trace}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ADR-220: the thread that ends a pane during a warehouse wait takes the
// drawing library's lock first, which the pane's own thread holds while it
// reads the warehouse's answer, so a pane closed then ends once that read is
// done and not in the middle of it. Here the read is held two seconds
// (`TILES_TEST_READ_WAIT`) and `q` typed during it ends the pane after it,
// with the screen given back.
#[cfg(debug_assertions)]
#[test]
fn q_while_a_warehouse_answer_is_read_ends_after_the_read() {
    let (mut pane, dir) = warehouse_load_with(
        "warehouse-read",
        &[
            ("TILES_TEST_WAREHOUSE_WAIT", "200"),
            ("TILES_TEST_READ_WAIT", "2000"),
        ],
    );
    pane.first_frame();
    pane.wait_trace_alive(" read wait=2000", 1);
    let typed = Instant::now();
    pane.send(b"q");
    let status = pane.exit();
    let waited = typed.elapsed();
    assert!(status.success(), "{status:?}");
    assert!(
        waited >= Duration::from_millis(1000),
        "ended while the answer was read: {waited:?}"
    );
    let (_, out, _) = pane.finish();
    assert!(out.ends_with(LEAVE));
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-220: what the terminal sends while a warehouse is asked is read then
// and acted on once it answered: here a key that closes nothing and a focus
// report, 300 ms into a wait of 900 ms. The pane stays, the card takes its
// waiting card's place in one update, and `q` closes it.
#[cfg(debug_assertions)]
#[test]
fn a_slow_warehouse_card_takes_the_place_of_its_waiting_card() {
    let (mut pane, dir) = warehouse_load("warehouse-load", "900");
    let frame = pane.first_frame();
    let waiting = status_line(&pane.seen[..frame]);
    assert!(waiting.contains("loading the rows…"), "{waiting:?}");
    pane.wait_trace_alive(" load what=first", 1);
    std::thread::sleep(Duration::from_millis(300));
    pane.send(b"s\x1b[O");
    pane.cards_in_place(frame);
    let said = status_line(&pane.seen);
    assert!(!said.contains("loading"), "{said:?}");
    let trace = pane.trace();
    let at = |what: &str| {
        trace
            .find(what)
            .unwrap_or_else(|| panic!("no {what:?} in:\n{trace}"))
    };
    // The key and the report were read while the warehouse was asked, and
    // acted on before its card was drawn.
    let order = [
        at("kind=first bytes="),
        at(" load what=first"),
        at(" held events=2"),
        at(" loaded what=first ok=yes"),
        at("kind=show bytes="),
    ];
    assert!(order.is_sorted(), "{order:?}:\n{trace}");
    assert_eq!(updates(&trace, "show").len(), 1, "{trace}");
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-220: a card whose rows come from a file waits on screen while they
// are read, here held back 700 ms, and is drawn in its waiting card's place
// in one update once they are: the frame, the asking, the rows and the card,
// in that order.
#[cfg(debug_assertions)]
#[test]
fn a_slowed_file_card_takes_the_place_of_its_waiting_card() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-file-loads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = serde_json::json!([
        { "region": "North", "revenue": 4 },
        { "region": "South", "revenue": 3 },
        { "region": "West", "revenue": 2 },
    ]);
    std::fs::write(dir.join("rows.json"), rows.to_string()).unwrap();
    let call = serde_json::json!({
        "v": 1, "form": "bar", "title": "The north leads revenue",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "region", "y": "revenue" },
        "data": { "file": { "path": "rows.json" } },
    });
    let file = dir.join("call.json");
    std::fs::write(&file, call.to_string()).unwrap();
    let mut pane = Pane::start_in(
        "file-load",
        &file,
        &[("TILES_TEST_ROWS_WAIT", "700")],
        (ROWS, COLS),
        Some(&dir),
    );
    let frame = pane.first_frame();
    let waiting = status_line(&pane.seen[..frame]);
    assert!(waiting.contains("loading the rows…"), "{waiting:?}");
    pane.cards_in_place(frame);
    let said = status_line(&pane.seen);
    assert!(!said.contains("loading"), "{said:?}");
    let trace = pane.trace();
    let at = |what: &str| {
        trace
            .find(what)
            .unwrap_or_else(|| panic!("no {what:?} in:\n{trace}"))
    };
    let order = [
        at("kind=first bytes="),
        at(" load what=first"),
        at(" loaded what=first ok=yes"),
        at("kind=show bytes="),
    ];
    assert!(order.is_sorted(), "{order:?}:\n{trace}");
    assert_eq!(updates(&trace, "show").len(), 1, "{trace}");
    let waited: f64 = trace[order[2]..]
        .split("ms=")
        .nth(1)
        .and_then(|ms| ms.lines().next())
        .and_then(|ms| ms.trim().parse().ok())
        .unwrap();
    assert!(waited >= 700.0, "the rows came after {waited} ms:\n{trace}");
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    let _ = std::fs::remove_dir_all(&dir);
}

// ADR-220: a call that breaks a rule is one line in the shell and takes no
// screen, though one of its cards reads its rows from a source: here the
// card that holds its rows names a column they do not have.
#[test]
fn a_call_whose_own_rows_break_a_rule_takes_no_screen() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-own-rows-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows = serde_json::json!([
        { "region": "North", "revenue": 4 },
        { "region": "South", "revenue": 3 },
    ]);
    std::fs::write(dir.join("rows.json"), rows.to_string()).unwrap();
    let card = |title: &str, x: &str, data: serde_json::Value| {
        serde_json::json!({
            "v": 1, "form": "bar", "title": title,
            "claim": { "kind": "rank", "tone": "neutral" },
            "fields": { "x": x, "y": "revenue" },
            "data": data,
        })
    };
    let mut call = card(
        "The north leads in the file",
        "region",
        serde_json::json!({ "file": { "path": "rows.json" } }),
    );
    call["dashboard"] = serde_json::json!({ "title": "Revenue by region" });
    call["row"] = serde_json::json!([card(
        "The north leads in the call",
        "city",
        serde_json::json!({ "rows": rows }),
    )]);
    let file = dir.join("call.json");
    std::fs::write(&file, call.to_string()).unwrap();
    let pane = Pane::start_in("own-rows-rule", &file, &[], (ROWS, COLS), Some(&dir));
    let (status, out, _) = pane.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!status.success(), "{status:?}");
    assert!(!has(&out, b"\x1b[?1049h"), "no screen is taken");
    let text = String::from_utf8_lossy(&out);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "{text:?}");
    assert!(
        lines[0].contains("fields.x") && lines[0].contains("city"),
        "{text:?}"
    );
}

// ADR-220: a call refused before any source is asked asks none: its first
// card reads an Omni that never answers, and the line about its second,
// whose rows name no column `city`, comes at once, with no screen taken.
#[test]
fn a_refused_call_asks_no_source() {
    let dir = std::env::temp_dir().join(format!(
        "tiles-pane-refused-call-dir-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let card = |title: &str, x: &str, data: serde_json::Value| {
        serde_json::json!({
            "v": 1, "form": "bar", "title": title,
            "claim": { "kind": "rank", "tone": "neutral" },
            "fields": { "x": x, "y": "o.revenue" },
            "data": data,
        })
    };
    let mut call = card(
        "The north leads in Omni",
        "o.region",
        serde_json::json!({ "omni": { "topic": "orders", "fields": ["o.region", "o.revenue"] } }),
    );
    call["dashboard"] = serde_json::json!({ "title": "Revenue by region" });
    call["row"] = serde_json::json!([card(
        "The north leads in the call",
        "city",
        serde_json::json!({ "rows": [
            { "o.region": "North", "o.revenue": 4 },
            { "o.region": "South", "o.revenue": 3 },
        ] }),
    )]);
    let file = dir.join("call.json");
    std::fs::write(&file, call.to_string()).unwrap();
    // Connections wait in its backlog.
    let omni = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://127.0.0.1:{}", omni.local_addr().unwrap().port());
    let mut pane = Pane::start(
        "refused-call",
        &file,
        &[
            ("TILES_OMNI_URL", &url),
            ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
            ("TILES_OMNI_MODEL_ID", ""),
        ],
    );
    let started = Instant::now();
    let status = pane.exit();
    let waited = started.elapsed();
    let (_, out, _) = pane.finish();
    omni.set_nonblocking(true).unwrap();
    let asked = omni.accept().map(|_| ());
    drop(omni);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!status.success(), "{status:?}");
    assert!(
        asked
            .as_ref()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
        "Omni was asked: {asked:?}"
    );
    assert!(waited < Duration::from_secs(5), "{waited:?}");
    assert!(!has(&out, b"\x1b[?1049h"), "no screen is taken");
    let text = String::from_utf8_lossy(&out);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1, "{text:?}");
    assert!(
        lines[0].contains("fields.x") && lines[0].contains("city"),
        "{text:?}"
    );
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
        b" close",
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

// ADR-210: a stop throws away what the terminal still sends, the end of a
// paste too. The pane reads from the start once it runs again, so the keys
// typed then are keys, not more of a paste that never ends.
#[test]
fn a_paste_cut_off_by_a_stop_leaves_the_keys_after_it_read() {
    let mut pane = Pane::start("paste-stopped", &fixture("dashboard.json"), &[]);
    let first = pane.first_frame();
    let signal = |pane: &Pane, name: &str| {
        let sent = std::process::Command::new("kill")
            .args([format!("-{name}"), pane.child.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    };
    // A paste begun and not ended, read before the stop: what follows it is
    // pasted text until its end marker comes.
    let begun = b"\x1b[200~a paste the stop cuts off, q";
    pane.send(begun);
    pane.wait_trace_alive(&format!("read bytes={} reports=0", begun.len()), 1);
    signal(&pane, "TSTP");
    let left = pane.wait_from(first, LEAVE);
    let pid = pane.child.id().to_string();
    let stopped = Instant::now() + Duration::from_secs(10);
    while !std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid])
        .output()
        .is_ok_and(|ps| String::from_utf8_lossy(&ps.stdout).trim().starts_with('T'))
    {
        assert!(Instant::now() < stopped, "the pane did not stop");
        std::thread::sleep(Duration::from_millis(10));
    }
    signal(&pane, "CONT");
    for on in [
        &b"\x1b[?1049h"[..],
        b"\x1b[?2004h",
        b" close",
        b"\x1b[?2026l",
    ] {
        pane.wait_from(left, on);
    }
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(out.ends_with(LEAVE));
    assert!(!trace.contains(" paste bytes="), "{trace}");
}

// ADR-210: an ESC with nothing after it is the Escape key, which does
// nothing yet, and the key typed after it is itself; `q` with Alt held
// (ESC and `q` together) is no `q`.
#[test]
fn a_key_typed_after_escape_acts_and_alt_q_does_not_quit() {
    let mut pane = Pane::start("escape", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    pane.send(b"\x1bq");
    pane.send(b"\x1b");
    pane.wait_trace_alive(" escape waited_ms=", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(kinds(&trace), ["first"], "nothing is drawn for either");
    assert_eq!(trace.matches(" escape waited_ms=").count(), 1, "{trace}");
    assert!(out.ends_with(LEAVE));
}

// ADR-210: Alt-] and Alt-P (ESC and that byte) are characters typed with Alt
// held, not the start of a string the pane then reads for ever: the pointer
// and the keys after them still act.
#[test]
fn the_pane_reads_on_after_alt_and_a_byte_that_could_begin_a_string() {
    let board = Dashboard::new();
    let (bar_x, bar_y) = first_mark(&board, "bar");
    let mut pane = Pane::start("alt-string", &fixture("dashboard.json"), &[]);
    pane.first_frame();
    // Alt-P with the pointer's move right behind it, in one read: only a
    // pane that still reads draws the hover.
    pane.send(&[b"\x1bP", &report(35, bar_x, bar_y, 'M')[..]].concat());
    pane.wait_trace_alive("kind=hover bytes", 1);
    // Alt-] and then nothing for a while: the `0` after it, which an OSC
    // would go on with, is a key by then, and so is the `q`.
    pane.send(b"\x1b]");
    pane.wait_trace_alive(" alt waited_ms=", 1);
    pane.send(b"0q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert_eq!(kinds(&trace), ["first", "hover"]);
    assert!(out.ends_with(LEAVE));
}

// ADR-013: a refusal of a fetched card may quote a row, so the server is told
// only that there was one; the user reads the rest on the pane's terminal.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_fetched_cards_refusal_reaches_the_server_without_its_words() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-refusals-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The agent opens a card its session drew, by its id.
    let cards = dir.join("cache");
    let cache = tiles_mcp::cache::Cache::open(&cards).unwrap();
    for (name, id, data, why) in [
        (
            "refused-omni",
            "a1b2c3",
            r#"{"omni":{"topic":"orders","fields":["o.region","o.revenue"]}}"#,
            &b"could not connect to Omni"[..],
        ),
        (
            "refused-warehouse",
            "d4e5f6",
            r#"{"warehouse":{"sql":"SELECT 1 FROM {{ ref('fct') }}","target":"dev"}}"#,
            b"no warehouse is configured",
        ),
    ] {
        let call = format!(
            r#"{{"v":1,"form":"column","title":"Revenue by region",
              "claim":{{"kind":"rank","tone":"good"}},
              "fields":{{"x":"o.region","y":"o.revenue"}},"data":{data}}}"#
        );
        let call: serde_json::Value = serde_json::from_str(&call).unwrap();
        cache
            .write_call(id, &serde_json::json!({ "call": call }))
            .unwrap();
        let mut line = Line::new();
        writeln!(
            line.master,
            r#"{{"ask":"omni","url":"https://127.0.0.1:9/api","model":null}}"#
        )
        .unwrap();
        let address = line.address.clone();
        let pane = Pane::start(
            name,
            Path::new(id),
            &[
                ("TILES_CACHE_DIR", cards.to_str().unwrap()),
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
#[cfg(any(debug_assertions, feature = "nightly"))]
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
    // The agent opens a card its session drew, by its id.
    let cards = dir.join("cache");
    let call = serde_json::json!({"v":1,"form":"column","title":"Revenue by region",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.region","y":"orders.revenue"},
        "data":{"omni":{"topic":"orders","fields":["orders.region","orders.revenue"]}}});
    tiles_mcp::cache::Cache::open(&cards)
        .unwrap()
        .write_call("a1b2c3", &serde_json::json!({ "call": call }))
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
             where tiles run sees it (tiles omni --help) and start the session again",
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
            Path::new("a1b2c3"),
            &[
                ("TILES_CACHE_DIR", cards.to_str().unwrap()),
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
const SHORT: u16 = 26;
const VIEW: u16 = SHORT - 1;
/// The rows at the top of the view the dashboard's title covers once the
/// page has left its top (ADR-204), at these cells.
const TITLE_ROWS: u16 = 2;

/// The rows the kept title covers in a view `view` rows tall with the page
/// `offset` rows down: none at the page's top, and none in a pane under 24
/// rows, which keeps no title.
fn kept(offset: u16, view: u16) -> u16 {
    if offset > 0 && view + 1 >= 24 {
        TITLE_ROWS
    } else {
        0
    }
}
/// A terminal that honours a placement's source rectangle, so a scroll
/// places the pictures it holds again.
const GHOSTTY: &[(&str, &str)] = &[("TERM_PROGRAM", "ghostty")];
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const PAGE_DOWN: &[u8] = b"\x1b[6~";
const PAGE_UP: &[u8] = b"\x1b[5~";
const HOME: &[u8] = b"\x1b[H";
const END: &[u8] = b"\x1b[F";

/// The tall dashboard fixture, eight cards, as the pane lays it out, and
/// the rows its page covers. No pane these tests give it is within a
/// quarter of holding the page, so none shortens its plots to fit.
fn tall() -> (Dashboard, u16) {
    let json = std::fs::read_to_string(fixture("tall-dashboard.json")).unwrap();
    let board = Dashboard::in_view(&json, None);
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
/// row there; `None` when no row of it is in view. Under the kept title no
/// row is in view, and the heading, card 0, is not shown while the title
/// stands for it.
fn placed(board: &Dashboard, i: usize, offset: u16) -> Option<Vec<u8>> {
    placed_in(board, i, offset, VIEW)
}

/// [`placed`] in a view `view` rows tall.
fn placed_in(board: &Dashboard, i: usize, offset: u16, view: u16) -> Option<Vec<u8>> {
    let card = &board.laid.cards[i];
    let title = kept(offset, view);
    if title > 0 && i == 0 {
        return None;
    }
    let (top, foot) = (card.at.1, card.at.1 + card.cells.1);
    let (from, to) = (top.max(offset + title), foot.min(offset + view));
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
// arrow one, a page key the rows its cards show in less one, End to its
// foot and Home to its top, each card in view placed again where the page
// now puts it, cut from its top under the kept title, and the heading
// shown only at the page's top.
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
    let screen = isize::try_from(VIEW - TITLE_ROWS - 1).unwrap();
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
    let clicked = pane.wait_from(from, b"1 value highlighted");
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
    let clicked = pane.wait_from(from, b"1 value highlighted");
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
    let clicked = pane.wait_from(from, b"1 value highlighted");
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
    let ch = u32::from(CELL.1);
    // The tallest mark in the first view with the pointer near its top, so
    // the pointer is still on it a row lower.
    let (slot, h, hit) = board
        .laid
        .cards
        .iter()
        .enumerate()
        .flat_map(|(i, c)| {
            tiles_engine::hit::hit_map(&c.scene, board.look.scale)
                .into_iter()
                .enumerate()
                .map(move |(h, hit)| (i, h, hit))
        })
        .filter(|(i, _, hit)| {
            let (_, y) = on_pane(&board.laid.cards[*i], hit.left, hit.top + 8);
            y + 2 * ch < u32::from(VIEW) * ch
        })
        .max_by_key(|(_, _, hit)| hit.bottom - hit.top)
        .expect("a mark in the first view");
    let card = &board.laid.cards[slot];
    let (x, y) = on_pane(card, i32::midpoint(hit.left, hit.right), hit.top + 8);
    assert!(y < u32::from(VIEW) * ch, "in view at the top");
    assert_eq!(laid_hit(&board, x, y), Some((slot, h)));
    assert_eq!(laid_hit(&board, x, y + ch), Some((slot, h)), "still on it");
    let hit = &hit;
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
        "the ring over the mark"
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
    let (board, rows) = tall();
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
    assert!(rows - view > view / 4, "a page never fitted to this view");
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
    let (board, rows) = tall();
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
    assert!(rows - view > view / 4, "a page never fitted to this view");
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

/// The tall dashboard scrolled so that the stacked bars' `segment`, a
/// region and a method, stands `above` device pixels over the view's foot
/// or up to a row less, a hover near that segment's top and one Down under
/// the still pointer: the hover's overlay spans and the Down's update.
fn hover_then_down(
    name: &str,
    segment: (&str, &str),
    above: u32,
) -> (Vec<(u32, i64, i64)>, Vec<u8>) {
    let (board, rows) = tall();
    let (bars, card) = board.card("stacked-bar");
    let (region, method) = (bars.column("x").unwrap(), bars.column("series").unwrap());
    let hits = tiles_engine::hit::hit_map(&card.scene, board.look.scale);
    let hit = hits
        .iter()
        .find(|h| {
            h.row.is_some_and(|r| {
                let row = &bars.table.rows[r];
                (row[region].label().as_str(), row[method].label().as_str()) == segment
            })
        })
        .expect("the segment is a mark");
    let (x, page_y) = on_pane(card, i32::midpoint(hit.left, hit.right), hit.top + 8);
    // The page as far down as puts the pointer `above` pixels over the
    // view's foot, to the row.
    let ch = u32::from(CELL.1);
    let offset = u16::try_from((page_y + above - u32::from(VIEW) * ch) / ch).unwrap();
    assert!((1..=rows - VIEW).contains(&offset), "{offset}");
    let up = usize::from(rows - VIEW - offset);
    let y = page_y - u32::from(offset) * ch;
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
// goes, never only a few pixels (Netherlands' PayPal segment, under nine
// rows over the view's foot).
#[test]
fn a_tooltip_held_at_the_foot_goes_up_with_its_mark_on_a_down() {
    let (hover, update) = hover_then_down("tall-held-down", ("Netherlands", "PayPal"), 276);
    assert_tip_went_with_the_page(&hover, &update);
}

// A tooltip above its mark stays above it through a Down, or goes; it
// never flips below the mark (Germany's Card segment, under six rows over
// the view's foot).
#[test]
fn a_tooltip_above_its_mark_never_flips_below_it_on_a_down() {
    let (hover, update) = hover_then_down("tall-flip-down", ("Germany", "Card"), 180);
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
    // Ten rows taller, still far short of the page: the foot stays on the
    // last row of the view.
    let taller = SHORT + 10;
    assert!(
        rows - (taller - 1) > (taller - 1) / 4,
        "a page never fitted to this view"
    );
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
    assert_eq!(
        pictures,
        in_view + 1,
        "one picture a card in view, and the kept title's"
    );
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
    let (board, _) = tall();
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
    let first = sent_rgba(&pane.seen[..from], 7_000_002).expect("the first card, whole");
    // One row down the title takes the heading's place: its picture is
    // sent, and the heading's is not sent again.
    let update = scrolled(&mut pane, &mut from, DOWN, 1);
    assert!(
        has(&update, b"\x1b_Ga=T,f=32,o=z"),
        "rows in view sent again"
    );
    assert!(sent_rgba(&update, 6_999_970).is_some(), "the title");
    assert!(sent_rgba(&update, 7_000_001).is_none(), "no heading");
    // With the page a row short of the first card's top, that card shows
    // from under the title's two rows: sent again, it holds its rows from
    // the second on, the first frame's picture less its top cell row.
    let down = board.laid.cards[1].at.1 - 1;
    assert!(down > 1, "{down}");
    let mut update = update;
    for n in 1..usize::from(down) {
        update = scrolled(&mut pane, &mut from, DOWN, n + 1);
    }
    let again = 7_000_002 + u32::from(down % 2);
    let (width, height, rows) = sent_rgba(&update, again).expect("the first card again");
    assert_eq!(width, first.0);
    assert_eq!(height + u32::from(CELL.1), first.1);
    let skip = usize::try_from(u32::from(CELL.1) * width * 4).unwrap();
    assert!(
        rows[..] == first.2[skip..skip + rows.len()],
        "the card's rows in view, {height} px from its second row"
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
    let board = Dashboard::fetched(&json, &read, "3 files");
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
    // The rows come from files: the waiting cards first, then the cards.
    let first = pane.first_frame();
    let first = pane.cards_in_place(first);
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
    assert!(
        has(&out, b"1 value highlighted"),
        "the click focused the bar"
    );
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
    assert!(has(&out, b"1 hidden"), "the series is still hidden");
    let reopened = updates(&trace, "first")[0];
    assert_eq!(
        first.rsplit(' ').next(),
        reopened.rsplit(' ').next(),
        "the same cards: {first} against {reopened}"
    );
}

// ADR-198 with ADR-220: `--save` on a call whose rows are asked for writes
// its file before the screen is taken, while no card is drawn yet, and the
// dashboard opens again from that file with nothing asked first, its card
// waiting for its rows as the call's did.
#[cfg(debug_assertions)]
#[test]
fn a_dashboard_is_saved_before_its_rows_are_here() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-save-waits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let call = serde_json::json!({
        "v": 1, "form": "bar", "title": "Tuesday had the most orders",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "day", "y": "orders" },
        "data": { "warehouse": { "sql": "SELECT day, orders FROM orders_by_day" } },
    });
    std::fs::write(dir.join("call.json"), call.to_string()).unwrap();
    let file = dir.join("board.tiles");
    // What this machine saved is noted in one place for both panes.
    let state = dir.join("state");
    let env = [
        ("TILES_TEST_WAREHOUSE_WAIT", "900"),
        ("TILES_STATE_DIR", state.to_str().unwrap()),
    ];
    let args = ["call.json".as_ref(), "--save".as_ref(), file.as_os_str()];
    let mut pane = Pane::start_with("saved-waiting", &args, &env, (ROWS, COLS), Some(&dir));
    pane.yes();
    let frame = pane.first_frame();
    let waiting = status_line(&pane.seen[..frame]);
    assert!(waiting.contains("loading the rows…"), "{waiting:?}");
    // The warehouse has not answered, and the file is there.
    assert!(!pane.trace().contains(" loaded "), "{}", pane.trace());
    let text = std::fs::read_to_string(&file).unwrap();
    let doc = tiles_intent::document::Document::read(&text).unwrap();
    assert_eq!(doc.cards.len(), 1);
    pane.cards_in_place(frame);
    pane.send(b"q");
    let (status, out, _) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        has(&out, b"saved the dashboard to"),
        "{}",
        String::from_utf8_lossy(&out)
    );

    let mut again = Pane::start_with(
        "saved-waiting-again",
        &["board.tiles".as_ref()],
        &env,
        (ROWS, COLS),
        Some(&dir),
    );
    let frame = again.first_frame();
    let waiting = status_line(&again.seen[..frame]);
    assert!(waiting.contains("loading the rows…"), "{waiting:?}");
    again.cards_in_place(frame);
    again.send(b"q");
    let (status, out, trace) = again.finish();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(
        !has(&out, b"Open it and ask"),
        "its own file is opened unasked"
    );
    // Its card took the waiting card's place.
    let shown = updates(&trace, "show");
    assert!(shown[0].contains(" cards=1"), "{trace}");
}

// ADR-198 with ADR-220: a dashboard file that saved a pick opens with its
// cards waiting, and the pick is made on its card when the rows of the card
// beside it arrive; a `--save` of it holds the pick before the screen is
// taken, while no card is drawn, and still as the pane ends.
#[cfg(debug_assertions)]
#[test]
fn a_saved_pick_is_made_once_the_rows_are_here() {
    use tiles_intent::document::{Document, PlacedView};

    let dir = std::env::temp_dir().join(format!("tiles-pane-pick-waits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A card that asks a warehouse, and beside it one that holds its rows,
    // on which a pick is saved: a label of fetched rows is in no file.
    let call = serde_json::json!({
        "v": 1, "dashboard": { "title": "Orders and revenue" },
        "form": "bar", "title": "Orders from the warehouse",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "day", "y": "orders" },
        "data": { "warehouse": { "sql": "SELECT day, orders FROM orders_by_day" } },
        "row": [{
            "form": "bar", "title": "The north leads revenue",
            "claim": { "kind": "rank", "tone": "neutral" },
            "fields": { "x": "region", "y": "revenue" },
            "data": { "rows": [
                { "region": "North", "revenue": 4 },
                { "region": "South", "revenue": 3 },
                { "region": "West", "revenue": 2 },
            ] },
        }],
    });
    let picked = Some((1, "region".to_string(), "South".to_string()));
    let mut doc =
        Document::from_call(&call.to_string(), "0123456789abcdef0123456789abcdef").unwrap();
    doc.set_view(&PlacedView {
        focus: picked.clone(),
        ..PlacedView::default()
    });
    assert_eq!(doc.placed_view().focus, picked);
    std::fs::write(dir.join("board.tiles"), doc.to_json()).unwrap();
    let copy = dir.join("copy.tiles");
    let held = |file: &Path| {
        let text = std::fs::read_to_string(file).unwrap();
        Document::read(&text).unwrap().placed_view().focus
    };
    let args = ["board.tiles".as_ref(), "--save".as_ref(), copy.as_os_str()];
    let env = [("TILES_TEST_WAREHOUSE_WAIT", "900")];
    let mut pane = Pane::start_with("saved-pick", &args, &env, (ROWS, COLS), Some(&dir));
    // Another machine's file, as far as this one knows.
    pane.yes();
    let frame = pane.first_frame();
    let waiting = status_line(&pane.seen[..frame]);
    assert!(waiting.contains("loading the rows…"), "{waiting:?}");
    assert!(!waiting.contains("highlighted"), "{waiting:?}");
    assert_eq!(held(&copy), picked, "saved before the rows are here");
    pane.cards_in_place(frame);
    let said = status_line(&pane.seen);
    assert!(said.contains("1 value highlighted"), "{said:?}");
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(
        updates(&trace, "show")[0].contains(" cards=3"),
        "the heading and both cards in one update: {trace}"
    );
    assert_eq!(held(&copy), picked);
    let _ = std::fs::remove_dir_all(&dir);
}

// The same of a pane closed before its rows came: the file written before
// the screen stands, and the pane names it as it ends.
#[cfg(debug_assertions)]
#[test]
fn a_pane_closed_before_its_rows_names_the_file_it_saved() {
    let (omni, url, dir) = omni_call("unsaved");
    let file = dir.join("board.tiles");
    let env = [
        ("TILES_OMNI_URL", url.as_str()),
        ("TILES_OMNI_API_KEY", "omni_planted_key_7Yq2xL9vR4"),
        ("TILES_OMNI_MODEL_ID", ""),
    ];
    let args = ["call.json".as_ref(), "--save".as_ref(), file.as_os_str()];
    let mut pane = Pane::start_with("saved-unloaded", &args, &env, (ROWS, COLS), Some(&dir));
    pane.yes();
    assert!(
        pane.sees_within(b" close", FRAME_WITHIN),
        "no frame while Omni had not answered:\n{}",
        pane.trace()
    );
    pane.first_frame();
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    assert!(!trace.contains(" loaded "), "no row was here: {trace}");
    assert!(
        has(&out, b"saved the dashboard to"),
        "{}",
        String::from_utf8_lossy(&out)
    );
    let text = std::fs::read_to_string(&file).unwrap();
    let doc = tiles_intent::document::Document::read(&text).unwrap();
    assert_eq!(doc.cards.len(), 1);
    drop(omni);
    let _ = std::fs::remove_dir_all(&dir);
}

// The same of a pane closed while a warehouse holds its own thread: the
// process ends there, and still names the file `--save` wrote before the
// screen, and what it holds, once the screen is given back.
#[cfg(debug_assertions)]
#[test]
fn a_pane_closed_during_a_warehouse_load_names_the_file_it_saved() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-save-closed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let call = serde_json::json!({
        "v": 1, "form": "bar", "title": "Tuesday had the most orders",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "day", "y": "orders" },
        "data": { "warehouse": { "sql": "SELECT day, orders FROM orders_by_day" } },
    });
    std::fs::write(dir.join("call.json"), call.to_string()).unwrap();
    let file = dir.join("board.tiles");
    let state = dir.join("state");
    let env = [
        ("TILES_TEST_WAREHOUSE_WAIT", "6000"),
        ("TILES_STATE_DIR", state.to_str().unwrap()),
    ];
    let args = ["call.json".as_ref(), "--save".as_ref(), file.as_os_str()];
    let mut pane = Pane::start_with(
        "saved-closed-waiting",
        &args,
        &env,
        (ROWS, COLS),
        Some(&dir),
    );
    pane.yes();
    pane.first_frame();
    pane.wait_trace_alive(" load what=first", 1);
    pane.send(b"q");
    let (status, out, trace) = pane.finish();
    let text = std::fs::read_to_string(&file);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(status.success(), "{status:?}");
    assert!(
        !trace.contains(" loaded "),
        "the warehouse answered: {trace}"
    );
    let leave = out.windows(LEAVE.len()).position(|w| w == LEAVE).unwrap();
    let after = String::from_utf8_lossy(&out[leave + LEAVE.len()..]).into_owned();
    let named = format!("tiles pane: saved the dashboard to {}", file.display());
    assert!(after.contains(&named), "{after:?}");
    assert!(
        after.contains("(its warehouse query, no rows)"),
        "{after:?}"
    );
    let doc = tiles_intent::document::Document::read(&text.unwrap()).unwrap();
    assert_eq!(doc.cards.len(), 1);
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

// ADR-198: `w` asks for a name on the status line, Enter writes
// `<name>.tiles` in the working folder for its owner alone, and
// `tiles pane <name>` run there opens the same cards again.
#[test]
fn a_dashboard_saved_with_w_opens_again_by_its_name() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = std::env::temp_dir().join(format!("tiles-pane-named-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut pane = Pane::start_in(
        "name",
        &fixture("dashboard.json"),
        &[],
        (ROWS, COLS),
        Some(&dir),
    );
    let first_frame = pane.first_frame();
    assert!(has(&pane.seen, b" w \x1b"), "the status line offers w");
    pane.send(b"w");
    let asked = pane.wait_from(first_frame, b"save as ");
    // `q` in a name is a letter, and the pane goes on.
    pane.send(b"quarter-4");
    let typed = pane.wait_from(asked, b"quarter-4");
    pane.send(b"\r");
    pane.wait_from(
        typed,
        b"saved as quarter-4; open it again with tiles pane quarter-4",
    );
    pane.send(b"q");
    let (status, _, trace) = pane.finish();
    assert!(status.success(), "{status:?}");
    let file = dir.join("quarter-4.tiles");
    let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "{mode:o}");
    let text = std::fs::read_to_string(&file).unwrap();
    let doc = tiles_intent::document::Document::read(&text).unwrap();
    assert_eq!(doc.cards.len(), 8);
    let first = updates(&trace, "first")[0].to_string();

    let mut again = Pane::start_with(
        "by-name",
        &["quarter-4".as_ref()],
        &[],
        (ROWS, COLS),
        Some(&dir),
    );
    again.first_frame();
    again.send(b"q");
    let (status, _, trace) = again.finish();
    assert!(status.success(), "{status:?}");
    let reopened = updates(&trace, "first")[0];
    assert_eq!(
        first.rsplit(' ').next(),
        reopened.rsplit(' ').next(),
        "the same cards: {first} against {reopened}"
    );

    // A name nothing is saved under is refused in plain words.
    let out = std::process::Command::new(TILES)
        .args(["pane", "monday"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no dashboard is saved as monday in this folder"),
        "{err}"
    );
}

/// A saved dashboard with one card whose rows Omni is asked for, as
/// another machine wrote it.
fn fetched_dashboard() -> String {
    let call = r#"{"v":1,"form":"column","title":"July was the busiest month",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.created_at[month]","y":"orders.count"},
        "data":{"omni":{"topic":"orders",
            "fields":["orders.created_at[month]","orders.count"],"limit":6}}}"#;
    tiles_intent::document::Document::from_call(call, "0123456789abcdef0123456789abcdef")
        .unwrap()
        .to_json()
}

// ADR-198: a saved dashboard Tiles did not save on this machine is shown
// and asked about before the screen is taken; a no opens nothing, asks no
// source for anything and ends well. With no terminal it is refused, and
// so is a chart call file that holds the same query.
#[test]
fn no_means_nothing_fetched_and_exit_0() {
    let dir = std::env::temp_dir().join(format!("tiles-pane-theirs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("theirs.tiles"), fetched_dashboard()).unwrap();
    // No Omni is set up for this pane: a query would fail, and none is made.
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let env = [
        ("HOME", home.to_str().unwrap()),
        ("XDG_CONFIG_HOME", home.to_str().unwrap()),
    ];
    for answer in [&b"n\r"[..], b"\r", b"maybe\r"] {
        let mut pane = Pane::start_with(
            "ask-first",
            &["theirs".as_ref()],
            &env,
            (ROWS, COLS),
            Some(&dir),
        );
        let asked = pane.wait_from(0, b"Open it and ask for these rows? [y/N] ");
        let question = String::from_utf8_lossy(&pane.seen).replace("\r\n", "\n");
        assert!(
            question.contains("tiles pane: theirs.tiles was not saved by Tiles on this machine."),
            "{question}"
        );
        assert!(
            question.contains(
                "  card 1, July was the busiest month: Omni topic orders; fields \
                 orders.created_at[month], orders.count; at most 6 rows"
            ),
            "{question}"
        );
        pane.send(answer);
        pane.wait_from(asked, b"tiles pane: not opened, and nothing was asked for");
        let (status, out, trace) = pane.finish();
        assert!(status.success(), "{status:?}");
        assert!(!has(&out, b"\x1b[?1049h"), "the screen was never taken");
        assert!(!has(&out, b"\x1b_G"), "no picture was drawn");
        assert_eq!(trace, "", "no trace was begun");
    }
    // With no terminal to ask on it is refused, and the queries are not shown.
    let out = std::process::Command::new(TILES)
        .args(["pane", "theirs.tiles"])
        .current_dir(&dir)
        .env("TILES_STATE_DIR", dir.join("state"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert_eq!(out.stdout, b"");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(
            "theirs.tiles was not saved by Tiles on this machine as it is, and opening it \
             runs 1 query with your login"
        ),
        "{err}"
    );
    // The same queries as a chart call file are refused the same way.
    let call = tiles_intent::document::Document::read(&fetched_dashboard())
        .unwrap()
        .to_call();
    std::fs::write(dir.join("theirs.json"), call).unwrap();
    let out = std::process::Command::new(TILES)
        .args(["pane", "theirs.json"])
        .current_dir(&dir)
        .env("TILES_STATE_DIR", dir.join("state"))
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.status.success());
    assert_eq!(out.stdout, b"");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(
            "theirs.json is a chart call, and opening it runs 1 query with your login; open \
             it from a terminal, which shows them and asks first"
        ),
        "{err}"
    );
}
