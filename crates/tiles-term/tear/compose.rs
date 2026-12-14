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
//!   then: [`MOST`] after the block last grew, where growth is a row typed
//!   past the most there were, half a row more, or other text in the last
//!   of them; and, once [`REDRAW`] has passed since the first look at a
//!   resize, any other last row in view (the person's wheel). A resize
//!   loses no typed row and types none.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World, g};
use tiles_term::block;
use tiles_term::compose::Frame;
use tiles_term::compose::frame::{self, Card};
use tiles_term::compose::scene::{MOST, REDRAW, Scene, When};
use tiles_term::compose::types::{Grid, Text, chars};

use crate::seeds;

/// The host's name in the test.
const HOST: &str = "screen";
/// The card the agent's block names, and its picture's id.
pub const ID: &str = "a1b2c3";
const CARD: u32 = 0x00a1_b2c3;
/// The card's columns.
const CARD_COLS: u16 = 30;
/// The engine's frames and their spacing, as the scene's tests have them.
const ENGINE: (u16, u16) = (10, 50);
/// Shortest time between two frames, as the pipe's.
const FLOOR: Duration = Duration::from_millis(8);
/// How long after a block is whole in view its card must stand whole: past
/// the settle, a turn's end and the entrance.
const WHOLE_AFTER: Duration = Duration::from_millis(2000);
/// Known bugs, masked until their fixes: a held frame after a resize lays
/// the agent's box out from the old size and moves it at the hold's end; and
/// once the person has wheeled the agent's view, a frame shows the agent's
/// screen a row lower under an old top row, a line of it twice.
/// `--masks run` fails on them.
const HELD_AFTER_RESIZE: &str = "held-box-from-the-old-size";
const WHEEL_MOVES_DOWN: &str = "row-twice-at-a-wheel";
/// Known bug: after a resize, an early card given up at its stall takes the
/// agent's box (and cursor) to another row on a frame the clock alone brought;
/// the scene means the box to stay where the card's room put it.
const GIVEN_UP_AFTER_RESIZE: &str = "box-moves-at-the-stall-after-a-resize";
/// Known bug: an early card kept at a resize goes on showing the agent's box
/// where the old size had it after the agent has drawn its screen for the new
/// one, and moves it on a frame the clock alone brought.
const KEPT_AFTER_RESIZE: &str = "kept-box-from-the-old-size";
/// Known bug: once a resize has been said, a later one seen only by a look is
/// no resize to the early card, so the agent's redraw for it counts as growth
/// and the card stands past its stall.
const UNSAID_RESIZE_GROWS: &str = "unsaid-resize-grows-the-block";

/// Whether `shown` is the agent's `rows` a row lower down to `line`, under
/// another row: the shape of [`WHEEL_MOVES_DOWN`].
fn moved_down(shown: &[String], rows: &[String], line: &str) -> bool {
    let Some(at) = rows.iter().position(|r| r == line) else {
        return false;
    };
    shown.len() > at + 1 && shown[1..=at + 1] == rows[..=at]
}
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
    /// Half a row typed under the last.
    half: bool,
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
            half,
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
    /// The most of it typed: its last whole row and half a row under it,
    /// and what that read.
    typed: (u16, bool),
    last: String,
    /// What its last row in view read at the last look.
    end: String,
    /// Until when a change in view is a resize's, in ms.
    redraw: u64,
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
    /// The person has wheeled the agent's view in this trial.
    wheels: bool,
    /// The window and its size at the last look, and at the last look that
    /// read its size.
    seen: Option<Term>,
    sized: Option<(u16, u16)>,
    early: Early,
    shot: Option<Shot>,
    whole_since: Option<Duration>,
    /// How many times the window changed size, said or seen.
    resizes: usize,
    /// The window said it changed size; and later changed size with no word
    /// of it.
    told: bool,
    unsaid: bool,
    /// The window changed size after the agent began its block, or the
    /// agent began it on a screen drawn for another size.
    held_resize: bool,
    looks: usize,
    notes: Vec<&'static str>,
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
            wheels: false,
            seen: None,
            sized: None,
            early: Early::Before,
            shot: None,
            whole_since: None,
            held_resize: false,
            told: false,
            unsaid: false,
            resizes: 0,
            looks: 0,
            notes: Vec::new(),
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

    /// The window changed size, and says so.
    pub fn resized(&mut self) {
        self.scene.resized();
        self.word = true;
        self.told = true;
        self.held_resize |= self.begun();
        self.resizes += 1;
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
        self.held_resize |= (resized || self.agent.rows != self.term.rows) && self.begun();
        self.resizes += usize::from(resized);
        let result = self
            .twice(&shot, &rows)
            .and_then(|()| self.still(&shot, quiet, &notes))
            .and_then(|()| self.whole(&shot, &view))
            .and_then(|()| self.stall(&shot, &view, &notes));
        self.notes.extend(notes);
        self.word = false;
        self.wheeled = false;
        self.seen = Some(self.term.clone());
        self.shot = Some(shot);
        result
    }

    /// No row shows twice.
    fn twice(&self, shot: &Shot, rows: &[String]) -> Result<(), Failure> {
        let at = self.now.as_millis();
        for line in rows.iter().filter(|l| l.starts_with("  line ")) {
            let times = shot.rows.iter().filter(|r| *r == line).count();
            if times > 1 {
                if self.wheels && moved_down(&shot.rows, rows, line) {
                    return Err(Failure::known_bug(WHEEL_MOVES_DOWN));
                }
                return Err(Failure::assert(
                    "no-row-twice",
                    format!("{line:?} shows {times} times at {at} ms: {:?}", shot.rows),
                ));
            }
        }
        let shell = self.agent.layout.shell();
        let times = shot.rows.iter().filter(|r| *r == shell).count();
        if times > 1 {
            if shot.held && self.held_resize {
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
    fn still(&self, shot: &Shot, quiet: bool, notes: &[&str]) -> Result<(), Failure> {
        let Some(before) = self.shot.as_ref().filter(|_| quiet) else {
            return Ok(());
        };
        let at = self.now.as_millis();
        let shown = before.cursor.2 && shot.cursor.2;
        let moved = before.shell.is_some() && shot.shell.is_some() && shot.shell != before.shell;
        if (moved || shown && shot.cursor != before.cursor) && before.held && self.held_resize {
            return Err(Failure::known_bug(HELD_AFTER_RESIZE));
        }
        let gave_up = notes
            .iter()
            .any(|n| *n == "early: stalled" || *n == "early: stopped");
        if (moved || shown && shot.cursor != before.cursor) && gave_up && self.resizes > 0 {
            return Err(Failure::known_bug(GIVEN_UP_AFTER_RESIZE));
        }
        let own = self
            .term
            .shown()
            .iter()
            .position(|r| *r == self.agent.layout.shell());
        if moved
            && !before.held
            && before.shell != own
            && self.notes.contains(&"early: kept at a resize")
        {
            return Err(Failure::known_bug(KEPT_AFTER_RESIZE));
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
    fn stall(&mut self, shot: &Shot, view: &View, notes: &[&str]) -> Result<(), Failure> {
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
        }
        let mark = (view.last.unwrap_or(0), view.half);
        let ends = view.last == Some(self.n);
        // A look that reads the block: live, a row of it in view, not whole.
        let reads = !up && view.last.is_some() && !ends;
        let had_band = self.shot.as_ref().is_some_and(|s| !s.bands.is_empty());
        match &mut self.early {
            Early::Before => {
                if let Some(&(_, first, rows)) = shot.bands.first().filter(|_| !had_band) {
                    self.early = if reads && first == 0 && rows == self.n && !stalled {
                        Early::Ahead(Ahead {
                            grew: now,
                            typed: mark,
                            last: view.text.clone(),
                            end: view.text.clone(),
                            redraw: now,
                            resized: false,
                        })
                    } else {
                        Early::Over
                    };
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
                if std::mem::take(&mut a.resized) {
                    a.redraw = now + ms(REDRAW);
                }
                let typed = mark > a.typed || (mark == a.typed && view.text != a.last);
                if typed || (now >= a.redraw && view.text != a.end) {
                    a.grew = now;
                }
                if mark >= a.typed {
                    (a.typed, a.last) = (mark, view.text.clone());
                }
                a.end.clone_from(&view.text);
                let due = a.grew + ms(MOST);
                match (stalled, now >= due) {
                    (true, false) => Err(Failure::assert(
                        "resize-loses-no-typed-row",
                        format!(
                            "the card ahead was given up at {now} ms; its block last grew at {} ms, the stall is {due} ms",
                            a.grew
                        ),
                    )),
                    (false, true) if self.unsaid => Err(Failure::known_bug(UNSAID_RESIZE_GROWS)),
                    (false, true) => Err(Failure::assert(
                        "resize-types-no-row",
                        format!(
                            "the card ahead still stands at {now} ms; its block last grew at {} ms, the stall was {due} ms",
                            a.grew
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
        })
    }

    fn act(&mut self, action: ScreenAction) -> Result<(), Failure> {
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
        match action {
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
                let when = if when == 0 {
                    When::ByDefault
                } else {
                    When::Always
                };
                let agent = Agent::new(layout, usize::from(said), intro, n, rows);
                self.begin(when, agent, cols);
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
                let old = (self.term.rows, self.term.cols);
                (self.term.rows, self.term.cols) = (rows, cols);
                self.term.fit();
                if word {
                    self.resized();
                } else {
                    self.unsaid |= self.told && (rows, cols) != old;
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
                self.agent.rows = self.term.rows;
                self.draw();
                self.look()
            }
            ScreenAction::Wheel { ms, by } => {
                self.advance(ms)?;
                self.scene.wheel(self.now);
                self.agent.wheel(by);
                self.wheeled = true;
                self.wheels = true;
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
        app.act(action)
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
                        ("when", g::int(0, 1)),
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
}
