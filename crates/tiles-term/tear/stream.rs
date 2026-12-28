//! `terminal-stream`: the agent's output and the terminal's replies through
//! the router (`compose::table::Router`), the code that sorts every byte an
//! agent writes before anything else reads it.
//!
//! The agent writes whole pieces from a fixed list: text, wide characters,
//! questions, modes, a title, a bell, an update, line drawing, the switches
//! to and from the alternate screen, the cursor hidden and shown. tear decides
//! where its pty cuts them: each read takes any number of the bytes written
//! and not yet read, so a read may end inside a sequence or a character.
//! Between reads the terminal answers Tiles' own theme questions, or not,
//! and the clock moves.
//!
//! The same bytes go to two routers, each drawing on a memory terminal: one
//! reads them as tear cut them, the other each piece whole once the first
//! has read all of it. What the agent writes means the same whatever the
//! cuts, so whenever every written byte has been read the two must agree on
//! the screen, the answers, what reached the terminal, the updates, what was
//! dropped and what is left set. Every step also holds the facts of one
//! read and of the replies: a bell rings once a read that has one, every
//! question gets at most one answer and the ones Tiles always knows get
//! theirs, a theme switch is told only as the terminal reported it and at
//! most once, a told background is one the terminal gave, and no theme
//! switch waits past its limit.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Sent, Test, TestInfo, World, expect_eq, g};
use tiles_term::compose::Memory as _;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::memory::Vt100Memory;
use tiles_term::compose::table::{self, Now, Router};
use tiles_term::compose::types::Grid;

use crate::cover;

/// The host's name in the test.
const HOST: &str = "stream";
/// The memory terminals' rows and columns: small, so text wraps and
/// scrolls within a trial.
const SIZE: (u16, u16) = (6, 24);
/// The longest tick tear may draw, in milliseconds: past the theme wait
/// (300 ms) but well inside the time answers may still come (5 s).
const MAX_TICK: i64 = 700;

/// What the agent may write, each piece whole.
const PIECES: &[&[u8]] = &[
    b"hello ",
    "界é ".as_bytes(),
    b"\r\n",
    b"\x1b[c",
    b"\x1b[6n",
    b"\x1b[5n",
    b"\x1b[?996n",
    b"\x1b]11;?\x1b\\",
    b"\x1b]4;1;?\x07",
    b"\x1b[?u",
    b"\x1bP+q524742\x1b\\",
    b"\x1b[?2031h",
    b"\x1b[?2031l",
    b"\x07",
    b"\x1b]2;a title\x07",
    b"\x1b[?2026h",
    b"\x1b[?2026l",
    b"\x1b[?7l",
    b"\x1b[?7h",
    b"x\x1b[3b",
    b"\x1b(0qq\x1b(B",
    b"\x1b[3;4H",
    b"\x1b[1;38;2;1;2;3m",
    b"\x1b[?1000h",
    b"\x1b]8;;x\x1b\\",
    // A pinned token names a piece by its place in this list, so a new
    // piece goes at its end.
    b"\x1b[?47h",
    b"\x1b[?47l",
    b"\x1b[?1047h",
    b"\x1b[?1047l",
    b"\x1b[?1049h",
    b"\x1b[?1049l",
    b"\x1b[?25l",
    b"\x1b[?25h",
];
/// The pieces that switch between the main and the alternate screen.
const SWITCHES: &[&[u8]] = &[
    b"\x1b[?47h",
    b"\x1b[?47l",
    b"\x1b[?1047h",
    b"\x1b[?1047l",
    b"\x1b[?1049h",
    b"\x1b[?1049l",
];
/// Questions the router always answers for the terminal these tests open.
const ALWAYS: &[&[u8]] = &[b"\x1b[c", b"\x1b[6n", b"\x1b[5n"];
/// Questions it may answer, when it knows the answer.
const MAYBE: &[&[u8]] = &[
    b"\x1b[?996n",
    b"\x1b]11;?\x1b\\",
    b"\x1b]4;1;?\x07",
    b"\x1b[?u",
    b"\x1bP+q524742\x1b\\",
];
/// The bell, alone.
const BELL: &[u8] = b"\x07";
/// The characters of [`PIECES`] drawn two columns wide; `é` is drawn one
/// column wide, so it is not here.
const WIDE: &[char] = &['界'];
/// The shapes the pinned faults of this model need, each required of a
/// share of the passing trials (tear's `cover`): a read that ends inside a
/// wide character with autowrap off, the two sides compared after one, a
/// theme switch told, the two sides compared after a read that ended inside
/// a switch of screens, and compared with the cursor hidden. Each share is
/// about half what the pull request's 300 trials from seed 1 reach, and a
/// shape they reach in only a few trials is required once (ADR-208).
const COVER: &[(&str, f64)] = &[
    ("wide-character-cut", 0.0),
    ("agreed-after-a-wide-character-cut", 0.0),
    ("theme-told", 5.0),
    ("agreed-after-a-screen-switch-cut", 25.0),
    ("agreed-with-the-cursor-hidden", 12.0),
];

/// What the terminal may send Tiles: theme reports, the colours it asks
/// for at a switch, and the status answer that ends them.
const REPLIES: &[&[u8]] = &[
    b"\x1b[?997;1n",
    b"\x1b[?997;2n",
    b"\x1b]10;rgb:1111/1111/1111\x1b\\",
    b"\x1b]11;rgb:fafa/fafa/fafa\x07",
    b"\x1b]11;rgb:0505/0505/0505\x1b\\",
    b"\x1b]12;rgb:2222/2222/2222\x1b\\",
    b"\x1b]4;1;rgb:4444/4444/4444\x1b\\",
    b"\x1b[0n",
];

/// The terminal the routers sort for: a kitty that answered everything,
/// as the router's own tests have it.
fn facts() -> Facts {
    Facts {
        da1: Some("62;4;22".into()),
        da2: Some("1;4000;32".into()),
        version: Some("kitty(0.32.2)".into()),
        keyboard: true,
        colours: [Some((1, 2, 3)), Some((4, 5, 6)), Some((7, 8, 9))],
        palette: vec![(0, (0, 0, 0)), (1, (205, 0, 0)), (15, (255, 255, 255))],
        cell_px: Some((8, 16)),
        graphemes: true,
        answered: true,
        ..Facts::default()
    }
}

/// One step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StreamAction {
    /// The agent writes `PIECES[piece]`.
    Write { piece: usize },
    /// The pty hands Tiles the next `len` bytes written and not yet read.
    Read { len: usize },
    /// The terminal sends Tiles `REPLIES[reply]`.
    Hear { reply: usize },
    /// The clock moves `ms` on.
    Tick { ms: u64 },
}

/// What a step led to, for `reply`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StreamReply {
    /// Theme reports told the agent in this step, 1 for dark and 2 for
    /// light.
    told: Vec<u8>,
    /// Backgrounds told the agent in this step, as answers to `OSC 11`.
    backgrounds: Vec<(u8, u8, u8)>,
    /// Bells the terminal got in this step.
    bells: usize,
    /// Whether this step read a bell the agent wrote.
    bell_read: bool,
}

/// A router and what it sorted to.
struct Side {
    router: Router,
    screen: Screen,
}

/// The router's host: a real memory terminal, and what went to the agent
/// and to the terminal.
struct Screen {
    memory: Vt100Memory,
    /// Each answer, as the router gave it.
    answers: Vec<Vec<u8>>,
    /// Each piece of bytes for the terminal, as the router gave it.
    terminal: Vec<Vec<u8>>,
    updates: Vec<bool>,
}

impl table::Host for Screen {
    fn draw(&mut self, bytes: &[u8]) {
        self.memory.feed(bytes);
    }

    fn now(&mut self) -> Now {
        let (cursor, alternate) = self.memory.place();
        Now {
            size: SIZE,
            cursor: (cursor.row, cursor.col),
            cursor_shown: cursor.shown,
            alternate,
        }
    }

    fn answer(&mut self, bytes: &[u8]) {
        self.answers.push(bytes.to_vec());
    }

    fn terminal(&mut self, bytes: &[u8]) {
        self.terminal.push(bytes.to_vec());
    }

    fn update(&mut self, on: bool) {
        self.updates.push(on);
    }
}

impl Side {
    fn new() -> Self {
        Self {
            router: Router::new(facts()),
            screen: Screen {
                memory: Vt100Memory::new(SIZE.0, SIZE.1),
                answers: Vec::new(),
                terminal: Vec::new(),
                updates: Vec::new(),
            },
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        self.router.feed(bytes, &mut self.screen);
    }

    fn grid(&mut self) -> Grid {
        let mut grid = Grid::default();
        self.screen.memory.grid(&mut grid);
        grid
    }

    /// What reached the terminal, bells left out: a bell rings once a
    /// read, and the two sides read differently.
    fn terminal(&self) -> Vec<u8> {
        let pieces = self.screen.terminal.iter().filter(|p| p.as_slice() != BELL);
        pieces.flatten().copied().collect()
    }
}

/// One trial: the agent's bytes, both routers and the clock.
pub struct Stream {
    /// Reads the bytes as tear cuts them.
    split: Side,
    /// Reads each piece whole.
    whole: Side,
    /// Written and not yet read.
    pending: Vec<u8>,
    /// Pieces not yet whole on the `whole` side: where each ends in the
    /// written stream, and which it is.
    ends: VecDeque<(usize, usize)>,
    written: usize,
    read: usize,
    now: Duration,
    /// Questions read whole that are always answered, and that may be.
    always: usize,
    maybe: usize,
    /// Theme reports Tiles took, in order.
    taken: Vec<u8>,
    /// Theme reports told the agent.
    told: usize,
    /// Backgrounds the terminal gave: at the start and in replies since.
    given: Vec<(u8, u8, u8)>,
    /// A read ended inside a wide character, autowrap off, since the two
    /// sides last agreed.
    cut: bool,
    /// Autowrap is off as of the pieces read whole.
    wrap_off: bool,
    /// A read ended inside a switch of screens since the two sides last
    /// agreed.
    switch_cut: bool,
    /// What this step reached, as labels for tear's coverage report.
    labels: Vec<&'static str>,
}

impl Stream {
    fn new() -> Self {
        let background = facts().colours[1].into_iter().collect();
        Self {
            split: Side::new(),
            whole: Side::new(),
            pending: Vec::new(),
            ends: VecDeque::new(),
            written: 0,
            read: 0,
            now: Duration::ZERO,
            always: 0,
            maybe: 0,
            taken: Vec::new(),
            told: 0,
            given: background,
            cut: false,
            wrap_off: false,
            switch_cut: false,
            labels: Vec::new(),
        }
    }

    fn write(&mut self, piece: usize) -> Result<StreamReply, Failure> {
        let bytes = PIECES
            .get(piece)
            .ok_or_else(|| Failure::assert("piece", format!("no piece {piece}")))?;
        self.pending.extend_from_slice(bytes);
        self.written += bytes.len();
        self.ends.push_back((self.written, piece));
        Ok(StreamReply::default())
    }

    fn read(&mut self, len: usize) -> Result<StreamReply, Failure> {
        let len = len.min(self.pending.len());
        let bytes: Vec<u8> = self.pending.drain(..len).collect();
        let (answered, sent) = (
            self.split.screen.answers.len(),
            self.split.screen.terminal.len(),
        );
        self.split.feed(&bytes);
        self.read += len;
        let mut reply = StreamReply::default();
        while let Some(&(end, piece)) = self.ends.front() {
            if end > self.read {
                break;
            }
            self.ends.pop_front();
            let bytes = PIECES[piece];
            self.whole.feed(bytes);
            if bytes == b"\x1b[?7l" || bytes == b"\x1b[?7h" {
                self.wrap_off = bytes == b"\x1b[?7l";
            }
            self.always += usize::from(ALWAYS.contains(&bytes));
            self.maybe += usize::from(MAYBE.contains(&bytes));
            reply.bell_read |= bytes == BELL;
        }
        // The next piece began before this read's end and the read cut a
        // wide character of it in two, with autowrap off: one drawn two
        // columns wide, not a narrow one such as `é`.
        if let Some(&(end, piece)) = self.ends.front()
            && end - PIECES[piece].len() < self.read
            && self.wrap_off
            && std::str::from_utf8(PIECES[piece]).is_ok_and(|s| {
                let at = self.read + PIECES[piece].len() - end;
                s.char_indices()
                    .any(|(i, c)| i < at && at < i + c.len_utf8() && WIDE.contains(&c))
            })
        {
            self.cut = true;
            self.labels.push("wide-character-cut");
        }
        // The read ended inside a switch to or from the alternate screen.
        if let Some(&(end, piece)) = self.ends.front()
            && end - PIECES[piece].len() < self.read
            && SWITCHES.contains(&PIECES[piece])
        {
            self.switch_cut = true;
            self.labels.push("screen-switch-cut");
        }
        reply.bells = self.split.screen.terminal[sent..]
            .iter()
            .filter(|p| p.as_slice() == BELL)
            .count();
        for answer in &self.split.screen.answers[answered..] {
            reply.backgrounds.extend(background(answer));
        }
        if self.pending.is_empty() {
            self.agree()?;
            if std::mem::take(&mut self.cut) {
                self.labels.push("agreed-after-a-wide-character-cut");
            }
            if std::mem::take(&mut self.switch_cut) {
                self.labels.push("agreed-after-a-screen-switch-cut");
            }
        }
        Ok(reply)
    }

    fn hear(&mut self, reply: usize) -> Result<StreamReply, Failure> {
        let bytes = REPLIES
            .get(reply)
            .ok_or_else(|| Failure::assert("reply", format!("no reply {reply}")))?;
        let on = self.split.router.ledger.is_set(2031);
        let took = self.split.router.hear(bytes, self.now);
        let also = self.whole.router.hear(bytes, self.now);
        expect_eq!("split-heard", took, also);
        if let [.., n @ (b'1' | b'2'), b'n'] = bytes
            && bytes.starts_with(b"\x1b[?997;")
        {
            // A report is Tiles' exactly while the agent asked for them:
            // taken then, to be held until the new colours are in, and
            // the agent's own otherwise.
            expect_eq!("report-taken-while-asked", took, on);
            if took {
                self.taken.push(n - b'0');
            }
        }
        if took && let Some(rgb) = background(bytes) {
            self.given.push(rgb);
        }
        self.themes()
    }

    fn tick(&mut self, ms: u64) -> Result<StreamReply, Failure> {
        self.now += Duration::from_millis(ms);
        self.themes()
    }

    /// The clock's or a reply's bytes, as the session loop asks for them
    /// after each.
    fn themes(&mut self) -> Result<StreamReply, Failure> {
        let (ask, tell) = self.split.router.themes(self.now);
        let (ask_whole, tell_whole) = self.whole.router.themes(self.now);
        expect_eq!("split-asked", lossy(&ask), lossy(&ask_whole));
        expect_eq!("split-told", lossy(&tell), lossy(&tell_whole));
        let mut reply = StreamReply::default();
        let mut rest = tell.as_slice();
        while let Some(at) = rest.windows(7).position(|w| w == b"\x1b[?997;") {
            let n = rest.get(at + 7).copied().unwrap_or(0);
            reply.told.push(n.wrapping_sub(b'0'));
            rest = &rest[at + 7..];
        }
        self.told += reply.told.len();
        if !reply.told.is_empty() {
            self.labels.push("theme-told");
        }
        Ok(reply)
    }

    /// With every written byte read, the side that read them cut and the
    /// side that read each piece whole must agree.
    fn agree(&mut self) -> Result<(), Failure> {
        let (cut, whole) = (self.split.grid(), self.whole.grid());
        expect_eq!("split-screen", rows(&cut), rows(&whole));
        expect_eq!("split-cells", cut.cells == whole.cells, true);
        expect_eq!(
            "split-cursor",
            (cut.cursor.row, cut.cursor.col, cut.cursor.shown),
            (whole.cursor.row, whole.cursor.col, whole.cursor.shown)
        );
        expect_eq!(
            "split-alternate",
            (cut.alternate, cut.kept),
            (whole.alternate, whole.kept)
        );
        let (a, b) = (&self.split.screen, &self.whole.screen);
        let answers = |s: &Screen| s.answers.iter().map(|a| lossy(a)).collect::<Vec<_>>();
        expect_eq!("split-answers", answers(a), answers(b));
        expect_eq!(
            "split-terminal",
            lossy(&self.split.terminal()),
            lossy(&self.whole.terminal())
        );
        expect_eq!("split-updates", &a.updates, &b.updates);
        let (r, s) = (&self.split.router, &self.whole.router);
        expect_eq!("split-dropped", &r.dropped, &s.dropped);
        let lost = |r: &Router| {
            r.lost
                .iter()
                .map(|(k, v)| ((*k).to_owned(), *v))
                .collect::<BTreeMap<_, _>>()
        };
        expect_eq!("split-lost", lost(r), lost(s));
        expect_eq!(
            "split-left-set",
            lossy(&r.ledger.clone().undo()),
            lossy(&s.ledger.clone().undo())
        );
        // What the screen and cursor facts above compared, when it was not
        // the main screen and a shown cursor that every trial starts with.
        if whole.alternate {
            self.labels.push("agreed-on-the-alternate-screen");
        }
        if !whole.cursor.shown {
            self.labels.push("agreed-with-the-cursor-hidden");
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        json!({
            "pending": lossy(&self.pending),
            "nowMs": self.now.as_millis(),
            "answers": self.split.screen.answers.len(),
            "taken": self.taken,
            "told": self.told,
        })
    }
}

/// The screen's rows as text, for a failure a person can read.
fn rows(grid: &Grid) -> Vec<String> {
    let cols = usize::from(grid.cols.max(1));
    grid.cells
        .chunks(cols)
        .map(|row| row.iter().map(|c| c.text.as_str()).collect::<String>())
        .collect()
}

fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The colour in an `OSC 11` answer or reply, by its high bytes.
fn background(bytes: &[u8]) -> Option<(u8, u8, u8)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let rgb = text.strip_prefix("\x1b]11;rgb:")?;
    let rgb = rgb.trim_end_matches('\x07').trim_end_matches("\x1b\\");
    let mut parts = rgb
        .split('/')
        .map(|p| u8::from_str_radix(p.get(..2)?, 16).ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// The router, opened fresh for each trial.
pub struct StreamHost;

impl Host for StreamHost {
    type App = Stream;
    type Action = StreamAction;
    type Reply = StreamReply;
    type Snap = Value;

    fn open(&self, _ctx: &HostCtx) -> Result<Stream, Failure> {
        Ok(Stream::new())
    }

    fn act(
        &self,
        app: &mut Stream,
        action: StreamAction,
        _ctx: &HostCtx,
    ) -> Result<StreamReply, Failure> {
        app.labels.clear();
        match action {
            StreamAction::Write { piece } => app.write(piece),
            StreamAction::Read { len } => app.read(len),
            StreamAction::Hear { reply } => app.hear(reply),
            StreamAction::Tick { ms } => app.tick(ms),
        }
    }

    fn observe(&self, app: &Stream, _ctx: &HostCtx) -> Option<Value> {
        Some(app.snapshot())
    }
}

/// The test.
pub struct StreamTest;

/// The largest index of a list, as a generator bound.
fn last(list: &[&[u8]]) -> i64 {
    i64::try_from(list.len()).map_or(i64::MAX, |n| n - 1)
}

impl Test for StreamTest {
    type State = ();
    type Action = StreamAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "terminal-stream".to_owned(),
            description: Some(
                "the agent's output cut anywhere and the terminal's replies through the router"
                    .to_owned(),
            ),
            max_steps: Some(40),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            concurrency: None,
            allow_pending: None,
            processes: None,
            cover: Some(cover(COVER)),
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, StreamHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<StreamAction>> {
        let app = w.app::<Stream>(HOST);
        let mut choices = vec![
            Choice::generated(
                "write",
                g::object([
                    ("kind", g::constant("write")),
                    ("piece", g::int(0, last(PIECES))),
                ]),
            )
            .weight(4),
            Choice::generated(
                "hear",
                g::object([
                    ("kind", g::constant("hear")),
                    ("reply", g::int(0, last(REPLIES))),
                ]),
            )
            .weight(2),
            Choice::generated(
                "tick",
                g::object([("kind", g::constant("tick")), ("ms", g::int(1, MAX_TICK))]),
            ),
        ];
        if !app.pending.is_empty() {
            let most = i64::try_from(app.pending.len()).unwrap_or(i64::MAX);
            choices.push(
                Choice::generated(
                    "read",
                    g::object([("kind", g::constant("read")), ("len", g::int(1, most))]),
                )
                .weight(3),
            );
            choices.push(Choice::exact(StreamAction::Read {
                len: app.pending.len(),
            }));
        }
        choices
    }

    fn act(&self, w: &mut World<'_, ()>, action: StreamAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }

    fn reply(&self, w: &mut World<'_, ()>, _sent: &Sent, reply: Value) -> Result<(), Failure> {
        let reply: StreamReply = serde_json::from_value(reply)
            .map_err(|e| Failure::assert("reply", format!("not a step's reply: {e}")))?;
        let app = w.app::<Stream>(HOST);
        expect_eq!(
            "bell-once-a-read",
            reply.bells,
            usize::from(reply.bell_read)
        );
        for n in &reply.told {
            expect_eq!("told-as-reported", Some(n), app.taken.last());
        }
        if app.told > app.taken.len() {
            return Err(Failure::assert(
                "told-once-a-report",
                format!("told {} reports of {} taken", app.told, app.taken.len()),
            ));
        }
        for rgb in &reply.backgrounds {
            if !app.given.contains(rgb) {
                return Err(Failure::assert(
                    "told-a-given-background",
                    format!("told {rgb:?}; the terminal gave {:?}", app.given),
                ));
            }
        }
        Ok(())
    }

    fn check(&self, w: &World<'_, ()>) -> Result<(), Failure> {
        let app = w.app::<Stream>(HOST);
        for tag in &app.labels {
            w.collect(*tag);
        }
        let answers = app.split.screen.answers.len();
        if answers < app.always || answers > app.always + app.maybe {
            return Err(Failure::assert(
                "answered-once",
                format!(
                    "{answers} answers to {} questions always answered and {} that may be",
                    app.always, app.maybe
                ),
            ));
        }
        if let Some(due) = app.split.router.due()
            && due <= app.now
        {
            return Err(Failure::assert(
                "waits-no-longer-than-its-limit",
                format!("due at {due:?}, now {:?}", app.now),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! The screen and cursor facts compare more than the state every trial
    //! starts with.

    use super::*;

    fn ok(r: Result<StreamReply, Failure>) {
        if let Err(f) = r {
            panic!("{:?} {}", f.name, f.message);
        }
    }

    fn piece(bytes: &[u8]) -> usize {
        PIECES
            .iter()
            .position(|p| *p == bytes)
            .expect("one of the pieces")
    }

    #[test]
    fn a_screen_switch_cut_between_two_reads_is_compared_on_the_alternate_screen() {
        let mut s = Stream::new();
        ok(s.write(piece(b"\x1b[?1049h")));
        ok(s.write(piece(b"\x1b[?25l")));
        ok(s.read(3));
        ok(s.read(usize::MAX));
        for label in [
            "screen-switch-cut",
            "agreed-after-a-screen-switch-cut",
            "agreed-on-the-alternate-screen",
            "agreed-with-the-cursor-hidden",
        ] {
            assert!(s.labels.contains(&label), "{label} in {:?}", s.labels);
        }
        let (cut, whole) = (s.split.grid(), s.whole.grid());
        assert!(cut.alternate && whole.alternate);
        assert!(!cut.cursor.shown && !whole.cursor.shown);
    }
}
