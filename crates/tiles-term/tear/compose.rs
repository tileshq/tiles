//! `composed-screen`: the screen Tiles composes while an agent types a
//! card's block (`compose::frame::compose` over `compose::scene::Scene`),
//! the early card's resize sequence above all.
//!
//! A made-up agent draws its whole screen at each change, as `OpenCode`
//! and Pi do: its conversation, the block's rows typed a few characters at
//! a time, and its box pinned to the foot. tear decides what happens next:
//! the agent types, the clock moves, the window changes size (with the word
//! of it, or seen only by the next look), the agent draws its screen for
//! the new size or goes on with its old one, the person wheels the agent's
//! own view, and Tiles' own view scrolls. Between steps every frame the
//! scene asks for is drawn, at its time. The cases the scene's own tests
//! hold the resize sequence to, and two probes of it, are seeds a trial may
//! start from.
//!
//! After every frame:
//! - no row shows twice: a line of the conversation, the agent's box, or a
//!   card row as text beside the card;
//! - a frame that only the clock brought moves neither the agent's box
//!   line nor the cursor;
//! - a block whole in view shows its card whole where the block stands,
//!   once its entrance has had its time;
//! - a card shown ahead of its block is given up at the stall, and only
//!   then: [`MOST`] after the block last grew. What the agent has typed is
//!   the agent's own, not read back from the screen: the block grew when a
//!   piece of it typed past the furthest one seen comes into view, and, once
//!   [`REDRAW`] has passed since the first look at a resize (one seen before
//!   the card's first frame included), when the last row of the block in
//!   view is another (the person's wheel). So the card is never given up
//!   while a row typed since the last look is in view, and a resize loses no
//!   typed row and types none;
//! - the person's pointer rests on the card, so a bubble asked over the
//!   card as the last frame showed it settled stands only where this frame
//!   shows that card as it was: one that frame moved, cut or took away is
//!   taken away in the frame's own write (ADR-173).
//!
//! The faults found on main are masked as known bugs, each only where its
//! own failure can show: the frame must have the fault's shape, on the
//! frames its cause can reach. A failure of the same property anywhere else
//! fails. Each mask names the replay token that shows its fault.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World, g};
use tiles_term::block;
use tiles_term::compose::Frame;
use tiles_term::compose::bubble::{Bubble, Layer, Piece, Told as Shown};
use tiles_term::compose::frame::{self, Card};
use tiles_term::compose::scene::{MOST, REDRAW, Scene, When};
use tiles_term::compose::types::{Band, Grid, Text, chars};

use crate::{cover, seeds};

/// The host's name in the test.
const HOST: &str = "screen";
/// The card the agent's block names, and its picture's id.
pub const ID: &str = "a1b2c3";
const CARD: u32 = 0x00a1_b2c3;
/// The card's columns.
const CARD_COLS: u16 = 30;
/// The engine's frames and their spacing, as the scene's tests have them.
const ENGINE: (u16, u16) = (10, 50);
/// Shortest time between two frames, as the pipe's between two that write.
const FLOOR: Duration = Duration::from_millis(8);
/// How long after a block is whole in view its card must stand whole: past
/// the settle, a turn's end and the entrance.
const WHOLE_AFTER: Duration = Duration::from_millis(2000);
/// Known bug: a hold that follows a resize lays the agent's box out from the
/// old size, a second time under it or where the old size had it, and a
/// frame the clock alone brings at the hold's end moves it to where the agent
/// has it. Only on held frames, from a size change after the block began (or
/// a screen drawn for another size) until that hold is over. Still open where
/// Pi's window is shrunk a row while it types a block and Pi then draws its
/// screen for the new size, under a full conversation (Pi's box at the foot
/// of a full view, left to the old rule with Claude Code's) or with the card
/// placed at its tool's return: the box shows twice.
/// Tokens: `tpbt1_VFBCVAEBBRPyO6zcpWQGAAAkAAcAAwAAAwABAgAABAAEIQACBAAAAwAFAAAHAwABAwIBAwMBAwUBAAAABgAEAAMAAwYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQBAwACEgAAAwAArQIAAwAABAMAAgMCAgAAAgYABQADAAIDAIwJlSMAAyEAAAIABAAABQMAAQMBAgMEAQAAAAcABAEDAAESAAEDAIwIsQkAAwAABAMAAgMCAgAABgcAAQDZBAABAAABAPDM4LY` (composed-screen seed 11, full view)
/// and `tpbt1_VFBCVAEBVUVrlrRHjl8JAAAkAAcAAwABAwABAgAABAABIQAABAACAwAFAAAHAwABAwIBAwMBAwUBAAAABgAEAAMAAQYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwADBgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAEDAAASAAADAACtAgADAAAEAwACAwICAAAABgAEAQMAARIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwAABgABAwC8BbEJAAMAAAQDAAIDAgIAAAAGAAQAAwABBgAAAwAArQIAAwAABAMAAgMCAgAAAgYABQADAAADAACtAgAAIQAAAgAEAAAFAwABAwECAwQBAAAGBwABANkEAAEAAAEAqL3EFQ` (seed 1, at its tool's return).
const HELD_AFTER_RESIZE: &str = "held-box-from-the-old-size";
/// The shapes every pinned fault of this model needs, each required of a
/// share of the passing trials (tear's `cover`), so that a change to the
/// actions that stops reaching one fails the run instead of passing it.
/// Each share is about half what the pull request's 300 trials from seed 1
/// reach (ADR-208).
const COVER: &[(&str, f64)] = &[
    ("shown-ahead", 35.0),
    ("resized-while-ahead", 25.0),
    ("kept-at-a-resize", 15.0),
    ("given-up-at-the-stall-after-a-resize", 15.0),
    ("redrawn-for-a-new-size", 50.0),
    ("wheeled-over-a-block", 50.0),
    (AT_RETURN, 8.0),
    (BUBBLE_DROPPED, 45.0),
];
/// A bubble stood over the card and the frame that moved it, cut it or
/// took it away took the bubble away too (ADR-173).
const BUBBLE_DROPPED: &str = "bubble-taken-away-with-its-card";
/// A trial whose card's place is made from its tool's return (ADR-238);
/// `tiles run` now waits for the block's first row (ADR-246).
const AT_RETURN: &str = "placed-at-its-tools-return";

/// Most frames the scene may ask for between two steps.
const MOST_WAKES: usize = 2000;
/// The block's rows typed, as the agent writes them.
pub fn token(k: u16, n: u16) -> String {
    format!("  [tile:{ID} {k:02}/{n:02}]")
}

/// How the agent lays its screen out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    /// `OpenCode`'s: the conversation, a blank row, its box and a spinner
    /// pinned to the foot.
    OpenCode,
    /// Pi's: the conversation, then its rules, its folder and its count.
    Pi,
}

impl Layout {
    /// The agent's screen of `rows` rows for conversation `talk`; `tick`
    /// turns its spinner.
    pub fn draw(self, rows: u16, talk: &[String], tick: usize) -> Vec<String> {
        let rows = usize::from(rows);
        match self {
            Self::OpenCode => {
                let mut foot: Vec<String> = ["  ┃", "  ┃ + box", "  ┃", "  ╹▀▀▀▀▀▀▀"]
                    .map(String::from)
                    .to_vec();
                foot.push(format!("spin {tick}"));
                let room = rows.saturating_sub(foot.len() + 1);
                let mut body = talk[talk.len().saturating_sub(room)..].to_vec();
                body.resize(room + 1, String::new());
                body.extend(foot);
                body
            }
            Self::Pi => {
                let rule = "─".repeat(60);
                let foot = [
                    String::new(),
                    rule.clone(),
                    String::new(),
                    rule,
                    "~/work".into(),
                ];
                let mut foot = foot.to_vec();
                foot.push("0.1%".into());
                let room = rows.saturating_sub(foot.len());
                let mut body = talk[talk.len().saturating_sub(room)..].to_vec();
                body.resize(room, String::new());
                body.extend(foot);
                body
            }
        }
    }

    /// The agent's box line: it shows once, where the agent has it.
    fn shell(self) -> &'static str {
        match self {
            Self::OpenCode => "  ┃ + box",
            Self::Pi => "~/work",
        }
    }

    /// The row of the agent's input, where its cursor stands.
    #[allow(clippy::unused_self)] // Each layout keeps it four rows over its foot.
    pub fn input(self, rows: u16) -> u16 {
        rows.saturating_sub(4)
    }
}

/// The made-up agent: its conversation, what it has still to type, and the
/// size it draws for.
#[derive(Clone, Debug)]
pub struct Agent {
    pub layout: Layout,
    /// Lines there were before the reply.
    base: Vec<String>,
    /// The reply, line by line: a sentence, the fence, the block's rows and
    /// a line under it.
    script: Vec<String>,
    /// The line being typed, and how much of it.
    at: usize,
    part: usize,
    /// The rows it draws for.
    pub rows: u16,
    /// The person's wheel holds its view to end before this line.
    view: Option<usize>,
    tick: usize,
}

impl Agent {
    /// `said` lines of conversation, then a reply that opens with `intro`
    /// lines (none; a sentence; a sentence and the fence) and a block of
    /// `n` rows.
    pub fn new(layout: Layout, said: usize, intro: u8, n: u16, rows: u16) -> Self {
        let base = (1..=said).map(|i| format!("  line {i}")).collect();
        let mut script = Vec::new();
        if intro >= 1 {
            script.push("  Here is the chart.".to_owned());
        }
        if intro >= 2 {
            script.push("  ```tiles".to_owned());
        }
        script.extend((1..=n).map(|k| token(k, n)));
        script.extend([String::new(), "  The chart is above.".to_owned()]);
        Self {
            layout,
            base,
            script,
            at: 0,
            part: 0,
            rows,
            view: None,
            tick: 0,
        }
    }

    /// Whether it has begun typing its block, or the fence that opens it.
    fn begun(&self) -> bool {
        let part = (self.part > 0).then(|| &self.script[self.at][..self.part]);
        self.script[..self.at]
            .iter()
            .map(String::as_str)
            .chain(part)
            .any(|l| {
                let t = l.trim();
                t.starts_with("[t") || t == "[" || t.starts_with("```")
            })
    }

    /// Its conversation as it stands, the line being typed last.
    fn lines(&self) -> Vec<String> {
        let mut out = self.base.clone();
        out.extend(self.script[..self.at].iter().cloned());
        if self.part > 0 {
            out.push(self.script[self.at][..self.part].to_owned());
        }
        out
    }

    /// The screen it draws now.
    pub fn screen(&mut self) -> Vec<String> {
        self.tick += 1;
        let mut talk = self.lines();
        if let Some(v) = self.view {
            talk.truncate(v);
        }
        self.layout.draw(self.rows, &talk, self.tick)
    }

    /// Types `n` characters more; a blank line counts one.
    fn type_on(&mut self, mut n: usize) {
        while n > 0 && self.at < self.script.len() {
            let left = self.script[self.at].len() - self.part;
            if n >= left {
                self.at += 1;
                self.part = 0;
                n -= left.max(1);
            } else {
                self.part += n;
                n = 0;
            }
        }
    }

    /// Typed this far: line `at` of the reply, `part` of it.
    pub fn goto(&mut self, at: usize, part: usize) {
        self.at = at.min(self.script.len());
        self.part = if self.at < self.script.len() {
            part.min(self.script[self.at].len())
        } else {
            0
        };
    }

    /// The person's wheel moves its view `by` lines up, down when less than
    /// 0; at the end it follows the conversation again.
    fn wheel(&mut self, by: i32) {
        let len = self.lines().len();
        let end = i64::try_from(self.view.unwrap_or(len)).unwrap_or(i64::MAX);
        let to = end - i64::from(by);
        self.view = usize::try_from(to.max(1)).ok().filter(|v| *v < len);
    }

    /// The person's wheel holds its view to end before line `view`.
    pub fn hold_view(&mut self, view: Option<usize>) {
        self.view = view;
    }

    /// Whether the reply is all typed.
    fn done(&self) -> bool {
        self.at >= self.script.len()
    }

    /// The furthest piece of its block typed that `rows` show: a line of the
    /// reply and how much of it; `None` when no piece of it is in view.
    fn shown_typed(&self, rows: &[String]) -> Option<(usize, usize)> {
        let mut out = None;
        for (i, line) in self.script.iter().enumerate().take(self.at + 1) {
            if !line.contains("[tile:") {
                continue;
            }
            let typed = if i < self.at { line.len() } else { self.part };
            // A space typed last shows nothing yet.
            let text = line[..typed].trim_end();
            if text.trim_start().starts_with('[') && rows.iter().any(|r| r == text) {
                out = Some((i, text.len()));
            }
        }
        out
    }
}

/// What the window shows of the agent's screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub lines: Vec<String>,
    pub rows: u16,
    pub cols: u16,
    pub cursor: (u16, bool),
    /// Tiles' own view, scrolled up this far.
    pub up: u32,
}

impl Term {
    /// The window's grid: each character a cell, cut at its edge.
    fn grid(&self) -> Grid {
        let mut out = Grid::blank(self.rows, self.cols);
        let cols = usize::from(self.cols);
        for (y, l) in self.lines.iter().take(usize::from(self.rows)).enumerate() {
            for (x, c) in l.chars().take(cols).enumerate() {
                if c != ' ' {
                    out.cells[y * cols + x].text = Text::new(&c.to_string());
                }
            }
        }
        (out.cursor.row, out.cursor.shown) = self.cursor;
        out.up = self.up;
        out
    }

    /// The rows as the grid has them, cut at the edge.
    fn shown(&self) -> Vec<String> {
        let cols = usize::from(self.cols);
        (0..usize::from(self.rows))
            .map(|y| {
                let l = self.lines.get(y).map_or("", String::as_str);
                l.chars()
                    .take(cols)
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    /// A screen of other rows: cut at the foot, or blank rows under it.
    fn fit(&mut self) {
        self.lines.resize(usize::from(self.rows), String::new());
        if self.cursor.0 >= self.rows {
            self.cursor = (self.rows.saturating_sub(1), false);
        }
    }
}

/// What a screen shows of the block: its lowest piece in view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct View {
    /// The piece's last whole row, by its number, and the screen row of its
    /// first row; `None` where no row of it shows.
    last: Option<u16>,
    top: Option<usize>,
    /// What the last of them reads: the half row, else the last whole one.
    text: String,
    /// Every row of it in view, one piece.
    whole: bool,
}

impl View {
    fn of(rows: &[String], n: u16) -> Self {
        let mut found: Vec<(usize, u16)> = Vec::new();
        for (y, l) in rows.iter().enumerate() {
            let cells: Vec<char> = l.chars().collect();
            for t in block::find(&cells).into_iter().filter(|t| t.id == ID) {
                found.push((y, t.row));
            }
        }
        let Some(&(y_last, last)) = found.last() else {
            return Self::default();
        };
        // The lowest piece: rows one under the other.
        let mut first = (y_last, last);
        for &(y, row) in found.iter().rev().skip(1) {
            if y + 1 == first.0 && row + 1 == first.1 {
                first = (y, row);
            } else {
                break;
            }
        }
        let under = rows.get(y_last + 1).map_or("", String::as_str);
        let cells: Vec<char> = under.chars().collect();
        let half = last < n && (block::partial(&cells).is_some() || under.trim() == "[");
        let text = if half { under } else { &rows[y_last] };
        Self {
            last: Some(last),
            top: (first.1 == 1).then_some(first.0),
            text: text.trim_end().to_owned(),
            whole: first.1 == 1 && last == n,
        }
    }
}

/// The early card as the scene's own rules have it, read from the screens
/// it was given.
#[derive(Clone, Debug, Default, Serialize)]
enum Early {
    /// No card shown ahead yet.
    #[default]
    Before,
    /// A card shown ahead of its block.
    Ahead(Ahead),
    /// Given up, its block whole, or a card shown other than whole first:
    /// no rule is held to.
    Over,
}

#[derive(Clone, Debug, Serialize)]
struct Ahead {
    /// When the block last grew, in ms.
    grew: u64,
    /// The furthest piece of the block the agent typed that a look has seen:
    /// a line of its reply and how much of it.
    seen: Option<(usize, usize)>,
    /// What its last row in view read at the last look.
    end: String,
    /// Until when a change in view is a resize's, in ms.
    redraw: u64,
    /// A resize whose first look is still to come.
    resized: bool,
}

fn ms(t: Duration) -> u64 {
    u64::try_from(t.as_millis()).unwrap_or(u64::MAX)
}

/// One frame, as the properties read it.
#[derive(Clone, Debug, Default)]
struct Shot {
    rows: Vec<String>,
    /// The card's bands: top row, first card row, rows.
    bands: Vec<(u16, u16, u16)>,
    shell: Option<usize>,
    cursor: (u16, u16, bool),
    /// A block is held: the conversation stands still.
    held: bool,
}

impl Shot {
    fn of(f: &Frame, shell: &str) -> Self {
        let rows: Vec<String> = (0..f.rows)
            .map(|y| {
                chars(f.row(y))
                    .into_iter()
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect();
        Self {
            shell: rows.iter().position(|r| r == shell),
            bands: f
                .bands
                .iter()
                .filter(|b| b.card == CARD)
                .map(|b| (b.row, b.first, b.rows))
                .collect(),
            cursor: (f.cursor.row, f.cursor.col, f.cursor.shown),
            held: f.held,
            rows,
        }
    }
}

/// One trial: the scene, the agent, the window and the clock.
#[allow(clippy::struct_excessive_bools)] // Each flag is a fact a property reads.
pub struct Screen {
    pub scene: Scene,
    pub agent: Agent,
    pub term: Term,
    /// The card's rows.
    pub n: u16,
    pub now: Duration,
    next: Option<Duration>,
    last: Option<Duration>,
    started: bool,
    /// Since the last look: the window's own word of a resize, or the
    /// person's wheel.
    word: bool,
    wheeled: bool,
    /// The window and its size at the last look, and at the last look that
    /// read its size.
    seen: Option<Term>,
    sized: Option<(u16, u16)>,
    early: Early,
    shot: Option<Shot>,
    whole_since: Option<Duration>,
    /// The window changed size after the agent began its block, or the
    /// agent began it on a screen drawn for another size: until the hold
    /// that follows is over ([`HELD_AFTER_RESIZE`]).
    held_resize: bool,
    /// Where the agent's box stood on its screen before the window last
    /// changed size.
    old_shell: Option<usize>,
    looks: usize,
    notes: Vec<&'static str>,
    /// What this step reached of the shapes the pinned faults need, as
    /// labels for tear's cover ([`COVER`]).
    labels: Vec<&'static str>,
    /// The window changed size under the card shown ahead now.
    resized_ahead: bool,
    /// The last resize, until a card's first frame takes it, as the
    /// scene's own: a card shown within [`REDRAW`] of its first look is
    /// shown at a resize.
    told: Option<Told>,
    /// The bubble over the card, as the encoder draws it, and the bands of
    /// the bubbles asked, by serial.
    bubble: Layer,
    asked: Vec<(u64, Band)>,
    /// The bands of the last frame.
    bands: Vec<Band>,
}

/// A resize that the next card shown ahead is to know of.
#[derive(Clone, Copy, Debug)]
enum Told {
    /// Its first look is still to come.
    Unseen,
    /// Until when the agent may be drawing its screen for it, in ms.
    Until(u64),
}

impl Screen {
    fn new() -> Self {
        let agent = Agent::new(Layout::OpenCode, 80, 2, 22, 40);
        Self {
            scene: Scene::default(),
            agent,
            term: Term {
                lines: Vec::new(),
                rows: 40,
                cols: 60,
                cursor: (36, true),
                up: 0,
            },
            n: 22,
            now: Duration::ZERO,
            next: None,
            last: None,
            started: false,
            word: false,
            wheeled: false,
            seen: None,
            sized: None,
            early: Early::Before,
            shot: None,
            whole_since: None,
            held_resize: false,
            old_shell: None,
            looks: 0,
            notes: Vec::new(),
            labels: Vec::new(),
            resized_ahead: false,
            told: None,
            bubble: Layer::default(),
            asked: Vec::new(),
            bands: Vec::new(),
        }
    }

    /// A fresh trial: the scene as the session makes it, early cards shown
    /// `when`, and the agent.
    pub fn begin(&mut self, when: When, agent: Agent, cols: u16) {
        let mut scene = Scene::default();
        scene.entrance(Some(ENGINE), 8);
        scene.early(when);
        let n = u16::try_from(agent.script.iter().filter(|l| l.contains("[tile:")).count())
            .unwrap_or(0);
        let rows = agent.rows;
        *self = Self::new();
        self.scene = scene;
        self.agent = agent;
        self.n = n;
        self.term = Term {
            lines: vec![String::new(); usize::from(rows)],
            rows,
            cols,
            cursor: (self.agent.layout.input(rows), true),
            up: 0,
        };
        self.started = true;
    }

    /// Whether the agent's screen shows its block, or the fence that opens
    /// it, begun.
    fn begun(&self) -> bool {
        self.term.lines.iter().any(|l| {
            let t = l.trim();
            t.starts_with("[t") || t == "[" || t.starts_with("```")
        })
    }

    /// The window says it changed size: whether it did, the next look
    /// reads.
    pub fn resized(&mut self) {
        self.scene.resized();
        self.word = true;
        self.told = Some(Told::Unseen);
        if let Early::Ahead(a) = &mut self.early {
            a.resized = true;
        }
    }

    /// The agent draws its screen; on a window of another size it is cut
    /// at the foot, or has blank rows under it.
    fn draw(&mut self) {
        self.term.lines = self.agent.screen();
        let input = self.agent.layout.input(self.agent.rows);
        self.term.cursor = (input, true);
        self.term.fit();
    }

    /// The scene's frames due up to `to`, each at its time.
    fn wake(&mut self, to: Duration) -> Result<(), Failure> {
        for _ in 0..MOST_WAKES {
            let Some(next) = self.next else {
                return Ok(());
            };
            let at = next.max(self.last.map_or(Duration::ZERO, |l| l + FLOOR));
            if at > to {
                return Ok(());
            }
            self.now = at;
            self.look()?;
        }
        Err(Failure::assert(
            "frames-end",
            format!("more than {MOST_WAKES} frames due before {to:?}"),
        ))
    }

    /// The clock `by` on, the frames due on the way drawn.
    fn advance(&mut self, by: u64) -> Result<(), Failure> {
        let to = self.now + Duration::from_millis(by);
        self.wake(to)?;
        self.now = to;
        Ok(())
    }

    /// One look at the window: a frame, and every property of it.
    pub fn look(&mut self) -> Result<(), Failure> {
        let grid = self.term.grid();
        let n = self.n;
        let f = frame::compose(
            &grid,
            &mut self.scene,
            self.term.cols,
            &mut |id| {
                (id == ID).then_some(Card {
                    id: CARD,
                    cols: CARD_COLS,
                    rows: n,
                })
            },
            self.now,
        );
        let notes = self.scene.notes();
        self.next = f.next;
        self.last = Some(self.now);
        self.looks += 1;
        let shot = Shot::of(&f, self.agent.layout.shell());
        let quiet = !self.word && !self.wheeled && self.seen.as_ref() == Some(&self.term);
        let rows = self.term.shown();
        let view = View::of(&rows, n);
        let resized = self
            .seen
            .as_ref()
            .is_some_and(|t| (t.rows, t.cols) != (self.term.rows, self.term.cols));
        if resized {
            let shell = self.agent.layout.shell();
            self.old_shell = self
                .seen
                .as_ref()
                .and_then(|t| t.shown().iter().position(|r| r == shell));
        }
        self.held_resize |=
            (resized || self.agent.rows != self.term.rows) && (self.begun() || self.agent.begun());
        // The window changed size under a card shown ahead: the scene keeps
        // where it stood (it says so when it lays a frame out from it).
        if resized && matches!(self.early, Early::Ahead(_)) {
            self.labels.push("resized-while-ahead");
            self.resized_ahead = true;
        }
        for note in &notes {
            match *note {
                "early: kept at a resize" => self.labels.push("kept-at-a-resize"),
                "early: stalled" if self.resized_ahead => {
                    self.labels.push("given-up-at-the-stall-after-a-resize");
                }
                _ => {}
            }
        }
        let bubble = self.bubble(&f.bands);
        let result = self
            .twice(&shot, &rows)
            .and_then(|()| self.still(&shot, quiet))
            .and_then(|()| self.whole(&shot, &view))
            .and_then(|()| self.stall(&shot, &view, &rows, &notes))
            .and(bubble);
        // The hold that followed the resize is over.
        if self.shot.as_ref().is_some_and(|s| s.held) && !shot.held {
            self.held_resize = false;
        }
        self.notes.extend(notes);
        self.word = false;
        self.wheeled = false;
        self.seen = Some(self.term.clone());
        self.shot = Some(shot);
        result
    }

    /// The pointer rests on the card: a bubble is asked over the card as
    /// the last frame showed it settled, as the loop asks it from
    /// `Pipe::shown`, and this frame's write draws the bubble layer. A
    /// bubble stands only over a card this frame shows as it was asked.
    fn bubble(&mut self, bands: &[Band]) -> Result<(), Failure> {
        let at = self.now.as_millis();
        if self.bubble.placed().is_none()
            && !self.bubble.owes()
            && let Some(band) = self.bands.iter().find(|b| b.step >= b.steps).copied()
        {
            let serial = self.asked.last().map_or(1, |a| a.0 + 1);
            self.asked.push((serial, band));
            // One cell of the card's first row in view.
            let piece = Piece {
                col: 0,
                row: band.first,
                x_px: 0,
                y_px: 0,
                cols: 1,
                rows: 1,
                width: 8,
                height: 16,
                zlib: std::sync::Arc::new(vec![0]),
            };
            self.bubble.want(Some(Bubble {
                serial,
                band,
                pieces: vec![piece],
            }));
        }
        let mut out = Vec::new();
        self.bubble.draw(bands, &mut out);
        for told in self.bubble.told() {
            if let Shown::Gone { why, .. } = told
                && why != "taken away"
            {
                self.labels.push(BUBBLE_DROPPED);
            }
        }
        self.bands = bands.to_vec();
        let Some(serial) = self.bubble.placed() else {
            return Ok(());
        };
        let band = self.asked.iter().find(|a| a.0 == serial).map(|a| a.1);
        match band {
            Some(band) if band.step >= band.steps && bands.contains(&band) => Ok(()),
            _ => Err(Failure::assert(
                "bubble-on-its-card",
                format!(
                    "bubble {serial} over {band:?} stands at {at} ms, the frame shows {bands:?}"
                ),
            )),
        }
    }

    /// No row shows twice.
    fn twice(&self, shot: &Shot, rows: &[String]) -> Result<(), Failure> {
        let at = self.now.as_millis();
        for line in rows.iter().filter(|l| l.starts_with("  line ")) {
            let times = shot.rows.iter().filter(|r| *r == line).count();
            if times > 1 {
                return Err(Failure::assert(
                    "no-row-twice",
                    format!("{line:?} shows {times} times at {at} ms: {:?}", shot.rows),
                ));
            }
        }
        let shell = self.agent.layout.shell();
        let times = shot.rows.iter().filter(|r| *r == shell).count();
        if times > 1 {
            // Where the old size had it, or where the agent has it and again
            // elsewhere.
            let own = rows.iter().position(|r| r == shell);
            let box_at =
                |y: Option<usize>| y.is_some_and(|y| shot.rows.get(y).is_some_and(|r| r == shell));
            if shot.held && self.held_resize && (box_at(self.old_shell) || box_at(own)) {
                return Err(Failure::known_bug(HELD_AFTER_RESIZE));
            }
            return Err(Failure::assert(
                "no-row-twice",
                format!(
                    "the agent's box shows {times} times at {at} ms: {:?}",
                    shot.rows
                ),
            ));
        }
        if shot.bands.len() > 1 {
            return Err(Failure::assert(
                "no-row-twice",
                format!(
                    "the card shows {} times at {at} ms: {:?}",
                    shot.bands.len(),
                    shot.bands
                ),
            ));
        }
        if !shot.bands.is_empty()
            && let Some(row) = shot
                .rows
                .iter()
                .find(|r| r.contains(&format!("[tile:{ID}")))
        {
            return Err(Failure::assert(
                "no-row-twice",
                format!(
                    "{row:?} shows as text beside its card at {at} ms: {:?}",
                    shot.bands
                ),
            ));
        }
        Ok(())
    }

    /// A frame the clock alone brought moves neither the box line nor the
    /// cursor.
    fn still(&self, shot: &Shot, quiet: bool) -> Result<(), Failure> {
        let Some(before) = self.shot.as_ref().filter(|_| quiet) else {
            return Ok(());
        };
        let at = self.now.as_millis();
        let shown = before.cursor.2 && shot.cursor.2;
        let moved = before.shell.is_some() && shot.shell.is_some() && shot.shell != before.shell;
        let cursor_moved = shown && shot.cursor != before.cursor;
        // The box, or the cursor, moved to where the agent has it from
        // where it does not.
        let own = self
            .term
            .shown()
            .iter()
            .position(|r| *r == self.agent.layout.shell());
        let row = usize::from(self.term.cursor.0);
        let to_own = moved && before.shell != own && shot.shell == own
            || cursor_moved
                && usize::from(before.cursor.0) != row
                && usize::from(shot.cursor.0) == row;
        if to_own && before.held && self.held_resize {
            return Err(Failure::known_bug(HELD_AFTER_RESIZE));
        }
        if moved {
            return Err(Failure::assert(
                "shell-line-stays",
                format!(
                    "the agent's box moved from row {:?} to {:?} at {at} ms, nothing but the clock on; before {:?}, now {:?}, the agent's {:?}",
                    before.shell,
                    shot.shell,
                    before.rows,
                    shot.rows,
                    self.term.shown()
                ),
            ));
        }
        if shown && shot.cursor != before.cursor {
            return Err(Failure::assert(
                "cursor-stays",
                format!(
                    "the cursor moved from {:?} to {:?} at {at} ms, nothing but the clock on; before {:?}, now {:?}, the agent's {:?} cursor {:?}",
                    before.cursor,
                    shot.cursor,
                    before.rows,
                    shot.rows,
                    self.term.shown(),
                    self.term.cursor
                ),
            ));
        }
        Ok(())
    }

    /// A block whole in view shows its card whole where it stands.
    fn whole(&mut self, shot: &Shot, view: &View) -> Result<(), Failure> {
        let top = view.top.filter(|_| view.whole && self.term.up == 0);
        let Some(top) = top else {
            self.whole_since = None;
            return Ok(());
        };
        let since = *self.whole_since.get_or_insert(self.now);
        if self.now < since + WHOLE_AFTER {
            return Ok(());
        }
        let want = vec![(u16::try_from(top).unwrap_or(u16::MAX), 0, self.n)];
        if shot.bands != want {
            return Err(Failure::assert(
                "card-whole-after-its-block",
                format!(
                    "block whole in view at row {top} since {} ms; at {} ms the card shows {:?} (row, first, rows), not {want:?}",
                    since.as_millis(),
                    self.now.as_millis(),
                    shot.bands
                ),
            ));
        }
        Ok(())
    }

    /// A card shown ahead is given up at the stall, and only then.
    fn stall(
        &mut self,
        shot: &Shot,
        view: &View,
        rows: &[String],
        notes: &[&str],
    ) -> Result<(), Failure> {
        let now = ms(self.now);
        let stalled = notes
            .iter()
            .any(|n| *n == "early: stalled" || *n == "early: stopped");
        let up = self.term.up > 0;
        // The look reads the window's size itself, where its view is live.
        let size = (self.term.rows, self.term.cols);
        let resized = !up && self.sized.is_some_and(|s| s != size);
        if !up {
            self.sized = Some(size);
            if resized || matches!(self.told, Some(Told::Unseen)) {
                self.told = Some(Told::Until(now + ms(REDRAW)));
            }
        }
        let ends = view.last == Some(self.n);
        // A look that reads the block: live, a row of it in view, not whole.
        let reads = !up && view.last.is_some() && !ends;
        // The furthest piece of the block the agent has typed in view.
        let typed = self.agent.shown_typed(rows);
        let had_band = self.shot.as_ref().is_some_and(|s| !s.bands.is_empty());
        match &mut self.early {
            Early::Before => {
                if let Some(&(_, first, n)) = shot.bands.first().filter(|_| !had_band) {
                    // A resize whose REDRAW is not over is one under the
                    // card: a change in view until then is the agent's
                    // drawing for the new size.
                    let redraw = match self.told.take() {
                        Some(Told::Until(t)) if t > now => t,
                        _ => now,
                    };
                    self.early = if reads && first == 0 && n == self.n && !stalled {
                        Early::Ahead(Ahead {
                            grew: now,
                            seen: typed,
                            end: view.text.clone(),
                            redraw,
                            resized: false,
                        })
                    } else {
                        Early::Over
                    };
                    if matches!(self.early, Early::Ahead(_)) {
                        self.labels.push("shown-ahead");
                        self.resized_ahead = false;
                    }
                }
                Ok(())
            }
            Early::Over => Ok(()),
            Early::Ahead(a) => {
                a.resized |= resized;
                if !up && ends {
                    self.early = Early::Over;
                    return Ok(());
                }
                if !reads {
                    if stalled {
                        return Err(Failure::assert(
                            "early-card-given-up-at-the-stall",
                            format!(
                                "given up at {now} ms on a look that does not read its block; it last grew at {} ms",
                                a.grew
                            ),
                        ));
                    }
                    return Ok(());
                }
                // The first look at a resize: for REDRAW, a change in view is
                // the agent's drawing for the new size.
                if std::mem::take(&mut a.resized) {
                    a.redraw = now + ms(REDRAW);
                }
                let more = typed > a.seen;
                a.seen = a.seen.max(typed);
                if more || now >= a.redraw && view.text != a.end {
                    a.grew = now;
                }
                a.end.clone_from(&view.text);
                let due = a.grew + ms(MOST);
                match (stalled, now >= due) {
                    (true, false) => Err(Failure::assert(
                        "resize-loses-no-typed-row",
                        format!(
                            "the card ahead was given up at {now} ms; its block last grew at {} ms, the stall is {due} ms; typed {:?} of the reply, {typed:?} in view",
                            a.grew,
                            (self.agent.at, self.agent.part)
                        ),
                    )),
                    (false, true) => Err(Failure::assert(
                        "resize-types-no-row",
                        format!(
                            "the card ahead still stands at {now} ms; its block last grew at {} ms, the stall was {due} ms; typed {:?} of the reply, {typed:?} in view",
                            a.grew,
                            (self.agent.at, self.agent.part)
                        ),
                    )),
                    (true, true) => {
                        self.early = Early::Over;
                        Ok(())
                    }
                    (false, false) => Ok(()),
                }
            }
        }
    }

    fn snapshot(&self) -> Value {
        json!({
            "nowMs": self.now.as_millis(),
            "size": [self.term.rows, self.term.cols],
            "agentRows": self.agent.rows,
            "up": self.term.up,
            "typed": [self.agent.at, self.agent.part],
            "view": self.agent.view,
            "early": self.early,
            "looks": self.looks,
            "notes": self.notes,
            "screen": self.term.shown(),
            "shown": self.shot.as_ref().map(|s| &s.rows),
            "bands": self.shot.as_ref().map(|s| &s.bands),
            "held": self.shot.as_ref().map(|s| s.held),
        })
    }

    fn act(&mut self, action: &ScreenAction) -> Result<(), Failure> {
        if !self.started
            && !matches!(
                action,
                ScreenAction::Start { .. } | ScreenAction::Seed { .. }
            )
        {
            return Err(Failure::assert(
                "start",
                "a trial begins with start or a seed",
            ));
        }
        self.labels.clear();
        match *action {
            ScreenAction::Start {
                layout,
                when,
                n,
                said,
                intro,
                rows,
                cols,
            } => {
                let layout = if layout == 0 {
                    Layout::OpenCode
                } else {
                    Layout::Pi
                };
                // `tiles run`'s own: the card's place made from its tool's
                // return, before its block (ADR-238), else held to its last
                // row. Appended, so that a pinned token keeps its choice.
                let (when, ahead) = match when {
                    0 => (When::ByDefault, false),
                    1 => (When::Always, false),
                    _ => (When::Never, true),
                };
                let agent = Agent::new(layout, usize::from(said), intro, n, rows);
                self.begin(when, agent, cols);
                if ahead {
                    self.scene.ahead_cards(true);
                    self.scene.expect(CARD);
                    self.labels.push(AT_RETURN);
                }
                self.draw();
                self.look()
            }
            ScreenAction::Seed { seed } => seeds::run(self, seed),
            ScreenAction::Type { ms, chars } => {
                self.advance(ms)?;
                self.agent.type_on(chars);
                self.draw();
                self.look()
            }
            ScreenAction::Look { ms } => {
                self.advance(ms)?;
                self.look()
            }
            ScreenAction::Resize {
                ms,
                rows,
                cols,
                word,
            } => {
                self.advance(ms)?;
                (self.term.rows, self.term.cols) = (rows, cols);
                self.term.fit();
                if word {
                    self.resized();
                }
                self.look()
            }
            ScreenAction::Word { ms } => {
                self.advance(ms)?;
                self.resized();
                self.look()
            }
            ScreenAction::Redraw { ms } => {
                self.advance(ms)?;
                // Only a redraw for a size the agent had not drawn for.
                if self.agent.rows != self.term.rows {
                    self.labels.push("redrawn-for-a-new-size");
                }
                self.agent.rows = self.term.rows;
                self.draw();
                self.look()
            }
            ScreenAction::Wheel { ms, by } => {
                self.advance(ms)?;
                // Only a wheel over the agent's block or its fence.
                if self.agent.begun() {
                    self.labels.push("wheeled-over-a-block");
                }
                // As the pipe tells it: the grid before the agent moves
                // its view.
                let grid = self.term.grid();
                self.scene.wheel_over(&grid, self.term.cols, self.now);
                self.agent.wheel(by);
                self.wheeled = true;
                self.draw();
                self.look()
            }
            ScreenAction::Scroll { ms, up } => {
                self.advance(ms)?;
                self.term.up = up;
                self.look()
            }
        }
    }

    /// Lab-style: the window shows `lines` at `t`, and is looked at.
    pub fn at(&mut self, t: Duration, lines: &[String]) -> Result<(), Failure> {
        self.now = t;
        self.term.lines = lines.to_vec();
        self.look()
    }

    /// 45 ms on, `lines`.
    pub fn step(&mut self, lines: &[String]) -> Result<(), Failure> {
        self.at(self.now + Duration::from_millis(45), lines)
    }

    /// Whether the last frame showed the card.
    pub fn card_shown(&self) -> bool {
        self.shot.as_ref().is_some_and(|s| !s.bands.is_empty())
    }
}

/// One step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ScreenAction {
    /// A fresh trial: the agent's layout (0 `OpenCode`, 1 Pi), whose cards
    /// show early (0 by default, 1 always), the card's rows, the lines said
    /// before, the reply's opening lines (0 to 2), and the window.
    Start {
        layout: u8,
        when: u8,
        n: u16,
        said: u16,
        intro: u8,
        rows: u16,
        cols: u16,
    },
    /// A trial that starts as seed `seed` does ([`seeds::NAMES`]).
    Seed { seed: usize },
    /// `ms` on, the agent types `chars` characters more and draws.
    Type { ms: u64, chars: usize },
    /// `ms` on, a look at the same window.
    Look { ms: u64 },
    /// `ms` on, the window is `rows` by `cols`; `word` when it says so.
    Resize {
        ms: u64,
        rows: u16,
        cols: u16,
        word: bool,
    },
    /// `ms` on, the window says it changed size and has not.
    Word { ms: u64 },
    /// `ms` on, the agent draws its screen for the window's size.
    Redraw { ms: u64 },
    /// `ms` on, the person's wheel moves the agent's view `by` lines up.
    Wheel { ms: u64, by: i32 },
    /// `ms` on, Tiles' own view is `up` lines up.
    Scroll { ms: u64, up: u32 },
}

/// The scene, opened fresh for each trial.
pub struct ScreenHost;

impl Host for ScreenHost {
    type App = Screen;
    type Action = ScreenAction;
    type Reply = ();
    type Snap = Value;

    fn open(&self, _ctx: &HostCtx) -> Result<Screen, Failure> {
        Ok(Screen::new())
    }

    fn act(&self, app: &mut Screen, action: ScreenAction, _ctx: &HostCtx) -> Result<(), Failure> {
        app.act(&action)
    }

    fn observe(&self, app: &Screen, _ctx: &HostCtx) -> Option<Value> {
        Some(app.snapshot())
    }
}

/// The test.
pub struct ScreenTest;

/// A delay before a step, in ms: mostly the pace of an agent's rows,
/// sometimes past the stall.
fn delay() -> tear_host::GenDesc {
    g::frequency([
        (8, g::int(0, 300)),
        (3, g::int(300, 1500)),
        (1, g::int(1500, 6000)),
    ])
}

impl Test for ScreenTest {
    type State = ();
    type Action = ScreenAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "composed-screen".to_owned(),
            description: Some(
                "the screen composed while a card's block is typed, resized, wheeled and scrolled"
                    .to_owned(),
            ),
            max_steps: Some(80),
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
        Hosts::new().host(HOST, ScreenHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<ScreenAction>> {
        let app = w.app::<Screen>(HOST);
        if !app.started {
            let mut out = vec![
                Choice::generated(
                    "start",
                    g::object([
                        ("kind", g::constant("start")),
                        (
                            "layout",
                            g::frequency([(3, g::constant(0)), (1, g::constant(1))]),
                        ),
                        ("when", g::int(0, 2)),
                        ("n", g::element([6, 10, 16, 22])),
                        ("said", g::element([1, 10, 40, 80])),
                        ("intro", g::int(0, 2)),
                        ("rows", g::int(16, 48)),
                        ("cols", g::element([58, 60, 80])),
                    ]),
                )
                .weight(u32::try_from(seeds::NAMES.len()).unwrap_or(1)),
            ];
            out.extend(
                (0..seeds::NAMES.len()).map(|seed| Choice::exact(ScreenAction::Seed { seed })),
            );
            return out;
        }
        let typing = if app.agent.done() { 1 } else { 10 };
        let mut out = vec![
            Choice::generated(
                "type",
                g::object([
                    ("kind", g::constant("type")),
                    ("ms", delay()),
                    (
                        "chars",
                        g::frequency([(4, g::int(1, 6)), (3, g::int(7, 24)), (1, g::constant(60))]),
                    ),
                ]),
            )
            .weight(typing),
            Choice::generated(
                "look",
                g::object([("kind", g::constant("look")), ("ms", delay())]),
            )
            .weight(2),
            Choice::generated(
                "resize",
                g::object([
                    ("kind", g::constant("resize")),
                    ("ms", delay()),
                    ("rows", g::int(16, 48)),
                    ("cols", g::element([58, 60, 80])),
                    (
                        "word",
                        g::frequency([(6, g::constant(true)), (1, g::constant(false))]),
                    ),
                ]),
            )
            .weight(3),
            Choice::generated(
                "word",
                g::object([("kind", g::constant("word")), ("ms", delay())]),
            ),
            Choice::generated(
                "wheel",
                g::object([
                    ("kind", g::constant("wheel")),
                    ("ms", delay()),
                    ("by", g::int(-12, 12)),
                ]),
            )
            .weight(2),
            Choice::generated(
                "scroll",
                g::object([
                    ("kind", g::constant("scroll")),
                    ("ms", delay()),
                    ("up", g::frequency([(2, g::constant(0)), (1, g::int(1, 8))])),
                ]),
            ),
        ];
        if app.agent.rows != app.term.rows {
            out.push(
                Choice::generated(
                    "redraw",
                    g::object([("kind", g::constant("redraw")), ("ms", g::int(0, 600))]),
                )
                .weight(4),
            );
        }
        out
    }

    fn act(&self, w: &mut World<'_, ()>, action: ScreenAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }

    /// The properties are held in the host's step; the check only reports
    /// what the step reached.
    fn check(&self, w: &World<'_, ()>) -> Result<(), Failure> {
        for tag in &w.app::<Screen>(HOST).labels {
            w.collect(*tag);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Each known-bug mask holds only for its own fault: the same property
    //! failing in another shape, or off the frames its cause can reach,
    //! fails.

    use super::*;

    /// A trial through `actions`, each look held to the properties.
    fn trial(actions: &[ScreenAction]) -> Screen {
        let mut s = Screen::new();
        for a in actions {
            s.act(a).expect("the trial's looks pass");
        }
        s
    }

    /// `OpenCode`'s screen of `rows` rows, ten lines said, a 6-row block.
    fn start(rows: u16) -> ScreenAction {
        ScreenAction::Start {
            layout: 0,
            when: 0,
            n: 6,
            said: 10,
            intro: 2,
            rows,
            cols: 58,
        }
    }

    /// Whether it failed as the known bug `bug`; else the property it failed.
    fn failed(r: Result<(), Failure>) -> (bool, String) {
        let f = r.expect_err("the look fails");
        (f.known_bug, f.name.unwrap_or_default())
    }

    /// A frame of `rows`, the agent's box at `shell`.
    fn shot(rows: Vec<String>, shell: Option<usize>, held: bool) -> Shot {
        Shot {
            rows,
            bands: Vec::new(),
            shell,
            cursor: (0, 0, false),
            held,
        }
    }

    /// The agent's screen, and the row of its box in it.
    fn own(s: &Screen) -> (Vec<String>, usize) {
        let rows = s.term.shown();
        let y = rows
            .iter()
            .position(|r| r == s.agent.layout.shell())
            .expect("the box in view");
        (rows, y)
    }

    #[test]
    fn every_seed_holds_to_the_properties() {
        for (seed, name) in seeds::NAMES.iter().enumerate() {
            let mut s = Screen::new();
            if let Err(f) = s.act(&ScreenAction::Seed { seed }) {
                panic!("seed {seed} ({name}): {:?} {}", f.name, f.message);
            }
        }
    }

    #[test]
    fn held_after_resize_masks_only_the_old_sizes_box() {
        let mut s = trial(&[start(16), ScreenAction::Type { ms: 0, chars: 40 }]);
        s.held_resize = true;
        let (rows, y) = own(&s);
        let shell = s.agent.layout.shell().to_owned();
        // Where the agent has it, and again a row up.
        let mut old = rows.clone();
        old[y - 1].clone_from(&shell);
        assert_eq!(
            failed(s.twice(&shot(old, Some(y - 1), true), &rows)),
            (true, HELD_AFTER_RESIZE.into())
        );
        // Where the old size had it, under where the agent has it.
        s.old_shell = Some(y + 1);
        let mut under = rows.clone();
        under[y].clear();
        under[y - 1].clone_from(&shell);
        under[y + 1].clone_from(&shell);
        assert_eq!(
            failed(s.twice(&shot(under, Some(y - 1), true), &rows)),
            (true, HELD_AFTER_RESIZE.into())
        );
        // Twice, neither where the agent has it nor where the old size had it.
        let mut other = rows.clone();
        other[y].clear();
        other[y - 1].clone_from(&shell);
        other[y - 2].clone_from(&shell);
        assert_eq!(
            failed(s.twice(&shot(other, Some(y - 2), true), &rows)),
            (false, "no-row-twice".into())
        );
        // Held frames after the resize: the box moving to where the agent
        // has it is the fault; moving away from there is not.
        s.shot = Some(shot(rows.clone(), Some(y - 1), true));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true)),
            (true, HELD_AFTER_RESIZE.into())
        );
        s.shot = Some(shot(rows.clone(), Some(y), true));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y - 1), false), true)),
            (false, "shell-line-stays".into())
        );
        // Once the hold is over, the flag is.
        s.held_resize = false;
        s.shot = Some(shot(rows.clone(), Some(y - 1), true));
        assert_eq!(
            failed(s.still(&shot(rows, Some(y), false), true)),
            (false, "shell-line-stays".into())
        );
    }

    /// Pi's block of ten rows typed with its card in its own place, the
    /// window taller before each row, those before the card's first frame
    /// included, the rest typed on Pi's old screen within [`REDRAW`], a line
    /// under it, then Pi's screen for the window's size: every look passes,
    /// no known bug hit, and the settle gave the layout of the old size up.
    #[test]
    fn a_resize_while_pi_types_its_block_in_its_own_place_hits_no_known_bug() {
        let row = |ms| ScreenAction::Type {
            ms,
            chars: token(1, 10).len(),
        };
        for (said, to) in [(40, 31), (40, 34), (4, 31), (4, 34)] {
            for before in 0..10 {
                let mut acts = vec![ScreenAction::Start {
                    layout: 1,
                    when: 0,
                    n: 10,
                    said,
                    intro: 0,
                    rows: 30,
                    cols: 60,
                }];
                acts.extend((0..before).map(|_| row(45)));
                acts.push(ScreenAction::Resize {
                    ms: 20,
                    rows: to,
                    cols: 60,
                    word: true,
                });
                acts.extend((before..10).map(|_| row(20)));
                acts.extend([
                    ScreenAction::Type { ms: 20, chars: 1 },
                    ScreenAction::Type { ms: 20, chars: 60 },
                    ScreenAction::Redraw { ms: 20 },
                ]);
                acts.extend((0..25).map(|_| ScreenAction::Look { ms: 16 }));
                let s = trial(&acts);
                assert!(
                    s.notes.contains(&"settle: resized"),
                    "{said} said, to {to} at {before}: {:?}",
                    s.notes
                );
            }
        }
    }

    /// A card shown ahead at 0 ms, within [`REDRAW`] of the window's word
    /// of a resize, then the person's wheel at 1000 ms with nothing more
    /// typed: the redraw time is over by then, so the wheel's change in
    /// view is the block growing and the stall is [`MOST`] after it, at
    /// 5000 ms, not 4000 ms. It fails if the window a resize gives the
    /// card's first frame is stretched past [`REDRAW`], in the scene or in
    /// the check, and a random trial seldom builds this sequence.
    #[test]
    fn a_wheel_after_the_redraw_time_of_a_resize_at_a_cards_first_frame_moves_the_stall() {
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 0,
                n: 6,
                said: 1,
                intro: 0,
                rows: 16,
                cols: 58,
            },
            ScreenAction::Type { ms: 0, chars: 15 },
            ScreenAction::Word { ms: 0 },
            ScreenAction::Type { ms: 0, chars: 10 },
        ]);
        assert!(s.card_shown(), "the card shown ahead at 0 ms");
        for a in [
            ScreenAction::Wheel { ms: 1000, by: 1 },
            ScreenAction::Look { ms: 3990 },
        ] {
            s.act(&a).expect("the trial's looks pass");
        }
        assert_eq!(ms(s.now), 4990);
        assert!(!s.notes.contains(&"early: stalled"), "{:?}", s.notes);
        s.act(&ScreenAction::Look { ms: 20 })
            .expect("the trial's looks pass");
        assert!(s.notes.contains(&"early: stalled"), "{:?}", s.notes);
    }

    /// `OpenCode`'s card placed at its tool's return, the first letter of the
    /// line over its block typed, then a second with no sign of work, so
    /// that the agent's turn seems to have ended, and the rest of that line
    /// with the block's first characters typed in one look: the card stays
    /// under the line, written on, and no line shows twice, then or as the
    /// block is typed whole. tear found it (seed 20261230, trial 206): the
    /// card was dropped and the hold its block began laid the agent's rows
    /// against the grid the card had been placed on.
    #[test]
    fn a_line_written_on_a_second_after_its_card_was_placed_shows_no_line_twice() {
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 2,
                n: 6,
                said: 10,
                intro: 1,
                rows: 16,
                cols: 58,
            },
            ScreenAction::Type { ms: 0, chars: 3 },
            ScreenAction::Type {
                ms: 1000,
                chars: 21,
            },
        ]);
        assert!(s.card_shown(), "the card stays at its place");
        for a in [
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Look { ms: 5000 },
        ] {
            s.act(&a).expect("the trial's looks pass");
        }
        assert!(s.card_shown(), "the card whole on its block");
    }

    /// `OpenCode`'s card placed at its tool's return, the reply's sentence
    /// and the first character of its fence typed, then a second with no
    /// sign of work, and the rest of the fence with the block's first
    /// character typed in one look: the agent's turn went on, the card
    /// follows the block where it is typed and shows once, then and as the
    /// block is typed whole. tear found it (seed 20261231, trial 210): the
    /// card stood under the fence, taken for its line written on, while its
    /// block was typed under it.
    #[test]
    fn a_fence_written_on_a_second_after_its_card_was_placed_shows_the_card_once() {
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 2,
                n: 6,
                said: 1,
                intro: 2,
                rows: 16,
                cols: 58,
            },
            ScreenAction::Type { ms: 0, chars: 1 },
            ScreenAction::Type { ms: 0, chars: 22 },
            ScreenAction::Type {
                ms: 1000,
                chars: 10,
            },
        ]);
        assert!(s.card_shown(), "the card stays at its place");
        for a in [
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Type { ms: 40, chars: 60 },
            ScreenAction::Look { ms: 5000 },
        ] {
            s.act(&a).expect("the trial's looks pass");
        }
        assert!(s.card_shown(), "the card whole on its block");
    }

    /// `OpenCode`'s box after a hold the clock ended, where the hold showed
    /// it on another row than the agent's screen has it: the frame the clock
    /// alone brings moves no box. Two shapes tear found (composed-screen seed
    /// 3 trial 546, seed 33 with resizes weighted 4): a card placed at its
    /// tool's return, the window grown, and the first characters of a block
    /// typed under the card where the place made ahead took the blank row
    /// over the box, held to its stall, the window grown before the block
    /// began or in its hold. The box moved a row at the stall.
    #[test]
    fn a_hold_the_clock_ends_moves_no_box() {
        let start = |when, said, intro| ScreenAction::Start {
            layout: 0,
            when,
            n: 6,
            said,
            intro,
            rows: 16,
            cols: 58,
        };
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let resize = |ms, rows| ScreenAction::Resize {
            ms,
            rows,
            cols: 58,
            word: true,
        };
        let s = trial(&[
            start(2, 10, 1),
            typed(300, 1),
            ScreenAction::Look { ms: 160 },
            resize(0, 23),
            ScreenAction::Word { ms: 430 },
            typed(110, 15),
            typed(0, 5),
            typed(0, 3),
            typed(4000, 1),
        ]);
        assert!(s.notes.contains(&"hold: stalled"), "{:?}", s.notes);
        let s = trial(&[
            start(2, 10, 1),
            typed(0, 2),
            typed(1000, 21),
            typed(0, 1),
            resize(0, 24),
            resize(4000, 16),
        ]);
        assert!(s.notes.contains(&"hold: stalled"), "{:?}", s.notes);
    }

    /// A box the agent pins to the foot of its main screen, as `OpenCode`'s
    /// is in this model: the window grown in a hold, the person reading
    /// above in Tiles' own view while the agent draws its screen for the new
    /// size and types the block whole, then back. The hold that goes on
    /// shows the box where the agent has it for the new size, so the clock
    /// that ends it moves no box. Composed-screen seed 5, trial 169 shrunk:
    /// the hold went on over the old size's screen, and the box moved a row
    /// at its end.
    #[test]
    fn a_hold_back_from_tiles_scroll_keeps_the_new_size_box() {
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let scroll = |up| ScreenAction::Scroll { ms: 0, up };
        let s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 0,
                n: 6,
                said: 1,
                intro: 0,
                rows: 16,
                cols: 58,
            },
            typed(0, 1),
            typed(0, 1),
            typed(0, 2),
            ScreenAction::Resize {
                ms: 0,
                rows: 17,
                cols: 58,
                word: true,
            },
            scroll(1),
            ScreenAction::Redraw { ms: 0 },
            typed(0, 60),
            typed(0, 60),
            typed(0, 2),
            scroll(0),
            typed(130, 1),
        ]);
        assert!(s.card_shown(), "the card shows");
    }

    /// `OpenCode`'s card shown ahead of a 22-row block, the window grown a
    /// row while the agent is on its old screen, a row typed there, Tiles'
    /// own view scrolled up while the agent types the block whole and draws
    /// its screen for the new size, then back: the layout kept at the resize
    /// is the card's last, and the settle that follows shows the agent's box
    /// where the agent has it, so the clock that ends it moves no box. For
    /// a resize seen by a look alone and one reported in words alike.
    /// Composed-screen seed 11: the box moved 22 to 23 at 130 ms.
    /// Shrunk: `tpbt1_VFBCVAEBM-vJUUyj2EkdAAAkAAcAAwAAAwAAAgADBAAKIQAABAABAwAFAAAHAwABAwIBAwMBAwUBAAAABgADAgMAAAMAAK0CAAMAAAMDAAEDAQIAAAAGAAQAAwABBgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAAGAAADAACtAgADAAAEAwACAwICAAAABgAEAAMABQYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwAEBgAAAwAArQIAAwAABAMAAgMCAgAAAAYAAwIDAAADAACtAgADAAADAwABAwECAAAABgAEAQMAARIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAMCAwAAAwAArQIAAwAAAwMAAQMBAgAAAAYAAwIDAAADAACtAgADAAADAwABAwECAAAABgAEAQMAARIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwAABgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAUGAAADAACtAgADAAAEAwACAwICAAAABgAEAQMACxIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQBAwAPEgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAEDAAQSAAADAACtAgADAAAEAwACAwICAAAABgADAgMAAAMAAK0CAAMAAAMDAAEDAQIAAAAGAAMCAwAAAwAArQIAAwAAAwMAAQMBAgAAAAYABAADAAAGAAADAACtAgADAAAEAwACAwICAAAABgAEAAMAAwYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwACBgAAAwAArQIAAwAABAMAAgMCAgAAAgYABQADAAADAACtAgALIQABAgAEAAAFAwABAwECAwQBAAAABwAEAAMAAgYAAAMAAK0CAAMAAAQDAAIDAgIAAAUHAAQAAwAArQIAAQIAAAgAAwAABAMAAgMCAgAAAAcABAADAAIGAAADAACtAgADAAAEAwACAwICAAAABwAEAAMAAwYAAAMAAK0CAAMAAAQDAAIDAgIAAAYHAAEA2QQAAQAAAQAABQYAAwADAACtAgAAAgADAAADAwACAwIBAAADBgACAAMAggGtAgACAAACAwACAMLNqWM`.
    #[test]
    fn a_kept_layout_past_a_redraw_in_tiles_scroll_moves_no_box_at_the_settle() {
        let typed = |chars| ScreenAction::Type { ms: 0, chars };
        let scroll = |up| ScreenAction::Scroll { ms: 0, up };
        for word in [false, true] {
            let mut steps = vec![ScreenAction::Start {
                layout: 0,
                when: 1,
                n: 22,
                said: 1,
                intro: 0,
                rows: 26,
                cols: 58,
            }];
            steps.extend(
                [
                    60, 2, 1, 6, 5, 60, 8, 60, 60, 8, 1, 6, 18, 22, 11, 60, 60, 1, 4, 3,
                ]
                .map(typed),
            );
            steps.extend([
                ScreenAction::Resize {
                    ms: 0,
                    rows: 27,
                    cols: 58,
                    word,
                },
                typed(3),
                scroll(1),
                typed(3),
                typed(4),
                ScreenAction::Redraw { ms: 0 },
                scroll(0),
                ScreenAction::Word { ms: 130 },
            ]);
            let s = trial(&steps);
            assert!(
                s.notes.contains(&"settle: resized"),
                "word {word}: {:?}",
                s.notes
            );
        }
    }

    /// Pi's box at the foot of its main screen, a block begun, the window
    /// a row shorter, then Pi's screen drawn for it: the hold lays the box
    /// out where Pi has it, once. The tear model masked this as
    /// [`HELD_AFTER_RESIZE`]: the box laid out a row up from the old size,
    /// and again under it.
    #[test]
    fn a_shrink_in_a_hold_lays_a_box_at_the_foot_out_once() {
        let s = trial(&[
            ScreenAction::Start {
                layout: 1,
                when: 0,
                n: 6,
                said: 1,
                intro: 0,
                rows: 24,
                cols: 58,
            },
            ScreenAction::Type { ms: 0, chars: 4 },
            ScreenAction::Resize {
                ms: 0,
                rows: 23,
                cols: 58,
                word: true,
            },
            ScreenAction::Redraw { ms: 0 },
        ]);
        let shot = s.shot.as_ref().expect("a frame");
        assert!(shot.held, "held");
        assert_eq!(shot.shell, Some(own(&s).1), "{:?}", shot.rows);
    }

    /// Pi's box at the foot, a block begun, the window a row shorter, a row
    /// typed on Pi's old screen [`REDRAW`] after it, then Pi's screen drawn
    /// for the new size: the hold lays the box out where Pi has it, once,
    /// and its stall moves no box. The tear model masked this as
    /// [`HELD_AFTER_RESIZE`]: the row on the old screen ended the window in
    /// which the hold takes the agent's drawing, and the box showed laid out
    /// from the old size until the hold ended.
    #[test]
    fn a_redraw_after_a_row_on_the_old_screen_lays_a_box_at_the_foot_out_once() {
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 1,
                when: 0,
                n: 6,
                said: 1,
                intro: 0,
                rows: 17,
                cols: 58,
            },
            ScreenAction::Type { ms: 0, chars: 1 },
            ScreenAction::Resize {
                ms: 0,
                rows: 16,
                cols: 58,
                word: true,
            },
            ScreenAction::Type { ms: 500, chars: 3 },
            ScreenAction::Redraw { ms: 0 },
        ]);
        let shot = s.shot.clone().expect("a frame");
        assert!(shot.held, "held");
        assert_eq!(shot.shell, Some(own(&s).1), "{:?}", shot.rows);
        s.act(&ScreenAction::Type { ms: 4000, chars: 1 })
            .expect("the stall moves no box");
    }

    /// `OpenCode`'s box at the foot, its block's fence open, the window
    /// shrunk past the box and grown back part of the way, the agent still
    /// on its old screen, then the block's first row and its stall: the hold
    /// stands on the agent's screen as it is when the hold begins, its box
    /// where the agent has it, so the stall moves no box. The tear model
    /// masked this as [`HELD_AFTER_RESIZE`]: the hold stood on the last
    /// look's screen, the box rows the shrink cut blank there, and showed
    /// the box two rows up until its stall.
    #[test]
    fn a_hold_begun_after_a_shrink_and_a_grow_lays_the_box_out_once() {
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let resize = |rows| ScreenAction::Resize {
            ms: 0,
            rows,
            cols: 58,
            word: true,
        };
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 0,
                n: 6,
                said: 40,
                intro: 0,
                rows: 20,
                cols: 58,
            },
            typed(0, 3),
            resize(16),
            resize(18),
            typed(0, 1),
        ]);
        let shot = s.shot.clone().expect("a frame");
        assert!(shot.held, "held");
        assert_eq!(shot.shell, Some(own(&s).1), "{:?}", shot.rows);
        s.act(&typed(4000, 60)).expect("the stall moves no box");
    }

    /// Pi's box pinned to the foot of its main screen, its card shown
    /// ahead and its block typed six rows into the blank rows over the box,
    /// the window grown twice while Pi never draws its screen for the new
    /// size: the hold goes on from what it laid out, the box where Pi has
    /// it, and the clock that ends the hold moves no box. Masked before as
    /// a shape of [`HELD_AFTER_RESIZE`]: the hold made its snapshot
    /// again from Pi's screen without the block's rows, and laid the box
    /// out six rows up.
    #[test]
    fn a_hold_across_two_grows_pi_never_draws_for_keeps_its_box() {
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let resize = |ms, rows| ScreenAction::Resize {
            ms,
            rows,
            cols: 58,
            word: true,
        };
        trial(&[
            ScreenAction::Start {
                layout: 1,
                when: 1,
                n: 6,
                said: 1,
                intro: 0,
                rows: 16,
                cols: 58,
            },
            typed(0, 2),
            typed(0, 19),
            resize(111, 17),
            typed(482, 60),
            typed(271, 4),
            ScreenAction::Word { ms: 416 },
            typed(58, 23),
            resize(82, 19),
            ScreenAction::Word { ms: 2580 },
        ]);
    }

    /// The same hold, the window grown twice with no look between the two
    /// (a drag whose sizes come in one read): the hold goes on from what it
    /// laid out before the first, the box where Pi has it, and the clock
    /// that ends the hold moves no box. Before, the second resize dropped
    /// the layout the first kept, and the hold laid the box out six rows up.
    #[test]
    fn two_grows_with_no_look_between_keep_a_held_box_pi_never_draws_for() {
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let resize = |ms, rows| ScreenAction::Resize {
            ms,
            rows,
            cols: 58,
            word: true,
        };
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 1,
                when: 1,
                n: 6,
                said: 1,
                intro: 0,
                rows: 16,
                cols: 58,
            },
            typed(0, 2),
            typed(0, 19),
            resize(111, 17),
            typed(482, 60),
            typed(271, 4),
            ScreenAction::Word { ms: 416 },
            typed(58, 23),
        ]);
        s.term.rows = 18;
        s.term.fit();
        s.resized();
        s.act(&resize(82, 19))
            .expect("the second grow moves no box");
        let shot = s.shot.clone().expect("a frame");
        assert!(shot.held, "held");
        assert_eq!(shot.shell, Some(own(&s).1), "{:?}", shot.rows);
        s.act(&ScreenAction::Word { ms: 2580 })
            .expect("the clock that ends the hold moves no box");
    }

    /// `OpenCode`'s card placed at its tool's return, its block begun, the
    /// window shrunk then grown taller than it was, a zero wheel, and a row
    /// typed long after: the hold that stalls ends with the box where it
    /// showed it, whether the agent's box drawn for the new size stands at
    /// the foot or, the window grown past the conversation, follows the
    /// text. Composed-screen seed 1: the box moved 19 to 21 at 5000 ms,
    /// grown to 25 rows and to 29.
    #[test]
    fn two_resizes_in_a_hold_then_its_stall_move_no_box() {
        let typed = |ms, chars| ScreenAction::Type { ms, chars };
        let resize = |ms, rows| ScreenAction::Resize {
            ms,
            rows,
            cols: 58,
            word: true,
        };
        for grown in 17..=40 {
            let mut s = Screen::new();
            let acts = [
                ScreenAction::Start {
                    layout: 0,
                    when: 2,
                    n: 6,
                    said: 10,
                    intro: 1,
                    rows: 19,
                    cols: 58,
                },
                ScreenAction::Word { ms: 1000 },
                typed(0, 4),
                typed(0, 6),
                typed(0, 14),
                typed(699, 1),
                resize(0, 16),
                resize(692, grown),
                ScreenAction::Word { ms: 1275 },
                ScreenAction::Wheel { ms: 76, by: 0 },
                typed(1258, 1),
            ];
            for a in &acts {
                let r = s.act(a);
                assert!(r.is_ok(), "grown to {grown} rows: {a:?}: {:?}", r.err());
            }
        }
    }

    /// A block that takes no row after its card's first frame, the card in
    /// its own place over a short conversation in either layout: all its
    /// rows but the last and half of that typed in one look, after its
    /// first row, half its first token, both in half rows, or none of it.
    /// The window taller before any of those looks or after that frame,
    /// the last row typed on the agent's old screen within [`REDRAW`], a
    /// line under it, then the agent's screen for the window's size: every
    /// look passes, no known bug hit, and the settle gave the layout of
    /// the old size up.
    #[test]
    fn a_resize_over_a_block_that_takes_no_row_under_its_card_hits_no_known_bug() {
        let step = |chars| ScreenAction::Type { ms: 20, chars };
        for (layout, n) in [(0, 3), (0, 6), (1, 3), (1, 6)] {
            let row = token(1, n).len();
            let most = row * usize::from(n - 1) + 10;
            for first in [&[][..], &[10], &[row], &[13, 13, 13]] {
                for at in 0..=first.len() + 1 {
                    let typed: usize = first.iter().sum();
                    let mut acts: Vec<_> = first.iter().copied().map(step).collect();
                    acts.push(step(most - typed));
                    let resize = ScreenAction::Resize {
                        ms: 20,
                        rows: 34,
                        cols: 60,
                        word: true,
                    };
                    acts.insert(at, resize);
                    let start = ScreenAction::Start {
                        layout,
                        when: 0,
                        n,
                        said: 4,
                        intro: 0,
                        rows: 30,
                        cols: 60,
                    };
                    acts.insert(0, start);
                    acts.extend([step(row - 10), step(1), step(60)]);
                    acts.push(ScreenAction::Redraw { ms: 20 });
                    acts.extend((0..25).map(|_| ScreenAction::Look { ms: 16 }));
                    let s = trial(&acts);
                    assert!(
                        s.notes.contains(&"settle: resized"),
                        "layout {layout}, {n} rows after {first:?}, resize at {at}: {:?}",
                        s.notes
                    );
                }
            }
        }
    }

    /// `OpenCode`'s card placed at its tool's return, anchored under its
    /// line after a second with no working sign, then one frame in which
    /// that line is gone (replaced, the lines over it kept), new lines come
    /// and the block's first characters are typed: the card is dropped, and
    /// the hold its block begins stands on the agent's own screen, not on
    /// the grid made for the card, so no line shows twice.
    #[test]
    fn a_line_removed_as_a_block_begins_shows_no_line_twice() {
        let mut s = trial(&[
            ScreenAction::Start {
                layout: 0,
                when: 2,
                n: 6,
                said: 10,
                intro: 1,
                rows: 16,
                cols: 58,
            },
            ScreenAction::Look { ms: 1100 },
            ScreenAction::Look { ms: 100 },
        ]);
        assert!(s.card_shown());
        let foot: Vec<String> = s.term.shown()[10..].to_vec();
        let mut lines: Vec<String> = (5..=9).map(|i| format!("  line {i}")).collect();
        lines.extend((1..=4).map(|i| format!("  more {i}")));
        lines.push("  [t".into());
        lines.extend(foot);
        s.step(&lines).expect("no line twice");
    }
}
