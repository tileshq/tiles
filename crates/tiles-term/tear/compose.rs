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
//!   [`REDRAW`] has passed since the first look at a resize, when the last
//!   row of the block in view is another (the person's wheel). So the card
//!   is never given up while a row typed since the last look is in view,
//!   and a resize loses no typed row and types none.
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
use tiles_term::compose::frame::{self, Card};
use tiles_term::compose::scene::{MOST, REDRAW, SETTLE, Scene, When};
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
/// Known bug: a hold that follows a resize lays the agent's box out from the
/// old size, a second time under it or where the old size had it, and a
/// frame the clock alone brings at the hold's end moves it to where the agent
/// has it. Only on held frames, from a size change after the block began (or
/// a screen drawn for another size) until that hold is over.
/// Token: `tpbt1_VFBCVAEBOLakDlgeBJgEAAAkAAcAAwAAAwABAgAABAAIIQAABAAAAgAFAAAHAwABAwIBAwMBAwUBAAAABgAEAAMAAwYAAAMAAK0CAAMAAAQDAAIDAgIAAAIGAAUAAwAAAwAArQIAByEAAAIABAAABQMAAQMBAgMEAQAABgcAAQDZBAABAAABAL3q2z8`
const HELD_AFTER_RESIZE: &str = "held-box-from-the-old-size";
/// Known bug: while the person's wheel holds the agent's view, a frame shows
/// the agent's screen a row lower under an old top row, a line of it twice.
/// Only while the view is wheeled, or at the wheel that ends it.
/// Token: `tpbt1_VFBCVAEBexeRb_4wOmwFAAgkAAAAAAAABgAEAQMAABIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQBAwAOEgAAAwAArQIAAwAABAMAAgMCAgAABAYAAw4ZDAADAACtAgACAAADAwECAAAEBgADFxkMAAMAAK0CAAIAAAMDAQIAHPOHPA`
const WHEEL_MOVES_DOWN: &str = "row-twice-at-a-wheel";
/// Known bug: after the window has changed size, the early card given up at
/// its stall takes the agent's box (or cursor) up out of the room the card
/// put it in, on that frame alone; the scene means the box to stay there.
/// Token: `tpbt1_VFBCVAEBVdqfi3Xah54MAAAkAAcAAwACAwAAAgAABAAAIQAABAABAgAFAAAHAwABAwIBAwMBAwUBAAAABgAEAAMAAAYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwACBgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAAGAAADAACtAgADAAAEAwACAwICAAACBgAFAAMAAAMAAK0CAAYhAAACAAQAAAUDAAEDAQIDBAEAAAAHAAMCAwAAAwAArQIAAwAAAwMAAQMBAgAAAAcABAEDAAASAAADAACtAgADAAAEAwACAwICAAADBwACAAMAAK0CAAIAAAIDAAIAAAEHAAIBAwDwBLEJAAIAAAIDAAIAAAAHAAQAAwAABgAAAwB2rQIAAwAABAMAAgMCAgAAAwcAAgADAHKtAgACAAACAwACAAAABwADAgMAAgMAwAqVIwADAAADAwABAwECAExIukk`
const GIVEN_UP_AFTER_RESIZE: &str = "box-moves-at-the-stall-after-a-resize";
/// Known bug: an early card kept at a resize (the window changed size while
/// it was shown ahead) goes on showing the agent's box where the old size had
/// it after the agent has drawn its screen for the new one, and a frame the
/// clock alone brings moves it to where the agent has it: soon after, or when
/// the card is given up at its stall. Only from the keeping until the card is
/// given up, or [`REDRAW`] after its block is whole (the longest a kept place
/// outlasts the block's growth).
/// Token: `tpbt1_VFBCVAEBU7-Q7RTnKhsMAAAkAAcAAwAAAwAAAgAABAABIQAABAAAAgAFAAAHAwABAwIBAwMBAwUBAAAABgADAgMAAAMAAK0CAAMAAAMDAAEDAQIAAAAGAAQAAwAABgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAAGAAADAACtAgADAAAEAwACAwICAAAABgAEAAMAAAYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQBAwAAEgAAAwAArQIAAwAABAMAAgMCAgAAAgYABQADAAADAACtAgAAIQAAAgAEAAAFAwABAwECAwQBAAAGBwABANkEAAEAAAEAAAIGAAUAAwAAAwAArQIAASEAAAIABAAABQMAAQMBAgMEAQAAAAcAAwIDAAADAACtAgADAAADAwABAwECAAAGBwABANkEAAEAAAEAAAMGAAIAAwCCAa0CAAIAAAIDAAIA0CgOQg`
const KEPT_AFTER_RESIZE: &str = "kept-box-from-the-old-size";
/// Known bug: once a resize has been said, a later one seen only by a look is
/// no resize to the early card, so the agent's redraw for it in the
/// [`REDRAW`] after its first look counts as growth, and the card stands
/// [`MOST`] past that redraw. Only a look that sees the block's last row in
/// view change in that window, until [`MOST`] after it.
/// Token: `tpbt1_VFBCVAEBYM1POUNZrGsJAB8kAAAAAAACBwAFAAMAAAMAK60CAAohAAACAAQAAAUDAAEDAQIDBAEAAAMHAAIAAwBirQIAAgAAAgMAAgAABAcAAw0ZDAADAEOtAgACAAADAwECAAAGBwABkwPZBAABAAABAAACBgAFAAMAAAMA6wGtAgAAIQABAgAEAAAFAwABAwECAwQBAAAGBwAB_QLZBAABAAABAAAABgAEAAMAAAYAAQMAzQexCQADAAAEAwACAwICAAADBgACAQMAsAmxCQACAAACAwACAJ_pwtQ`
const UNSAID_RESIZE_GROWS: &str = "unsaid-resize-grows-the-block";
/// Known bug: when the agent draws its screen for a new size with new lines
/// under the block, the settle that holds those lines shows the agent's box
/// where the old size had it, and the frame the clock alone brings at the
/// settle's end moves it to where the agent has it. Only off a frame held by
/// the settle, within the settle's longest after the agent's drawing for a
/// new size.
/// Token: `tpbt1_VFBCVAEBM-vJUUyj2EkbAAAkAAcAAwAAAwAAAgADBAALIQAABAAAAgAFAAAHAwABAwIBAwMBAwUBAAAABgADAgMAAAMAAK0CAAMAAAMDAAEDAQIAAAAGAAQAAwABBgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAAGAAADAACtAgADAAAEAwACAwICAAAABgAEAAMABQYAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwAEBgAAAwAArQIAAwAABAMAAgMCAgAAAAYAAwIDAAADAACtAgADAAADAwABAwECAAAABgAEAQMAARIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAMCAwAAAwAArQIAAwAAAwMAAQMBAgAAAAYAAwIDAAADAACtAgADAAADAwABAwECAAAABgAEAQMAARIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQAAwAABgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAADAAUGAAADAACtAgADAAAEAwACAwICAAAABgAEAQMACxIAAAMAAK0CAAMAAAQDAAIDAgIAAAAGAAQBAwAPEgAAAwAArQIAAwAABAMAAgMCAgAAAAYABAEDAAQSAAADAACtAgADAAAEAwACAwICAAACBgAFAAMAAAMAAK0CAAwhAAACAAQAAAUDAAEDAQIDBAEAAAAHAAMCAwAAAwAArQIAAwAAAwMAAQMBAgAAAAcAAwIDAAADAACtAgADAAADAwABAwECAAAABwAEAAMAAAYAAAMAAK0CAAMAAAQDAAIDAgIAAAAHAAQAAwACBgAAAwAArQIAAwAABAMAAgMCAgAAAAcABAADAAMGAAADAACtAgADAAAEAwACAwICAAAABwAEAAMAAgYAAAMAAK0CAAMAAAQDAAIDAgIAAAAHAAQAAwADBgAAAwAArQIAAwAABAMAAgMCAgAAAAcABAADAAIGAAADAACtAgADAAAEAwACAwICAAAGBwABANkEAAEAAAEAAAMGAAIAAwCCAa0CAAIAAAIDAAIAvuwIEw`
const SETTLED_AFTER_RESIZE: &str = "settle-keeps-the-old-size-box";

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
    /// A resize whose first look is still to come, and whether it was one
    /// the window did not say after one it did.
    resized: bool,
    unsaid: bool,
    /// Until when the window of a resize the scene was not told of runs, in
    /// ms: the agent's redraw in it is growth to the scene
    /// ([`UNSAID_RESIZE_GROWS`]); and when a look in it last saw the last
    /// row in view change.
    unsaid_until: Option<u64>,
    unsaid_grew: Option<u64>,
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
    /// How many times the window changed size, said or seen; a word alone
    /// is none.
    resizes: usize,
    /// The window changed size and said so; and, after that, changed size
    /// with no word of it, not looked at yet.
    told: bool,
    unsaid: bool,
    /// The window changed size after the agent began its block, or the
    /// agent began it on a screen drawn for another size: until the hold
    /// that follows is over ([`HELD_AFTER_RESIZE`]).
    held_resize: bool,
    /// Where the agent's box stood on its screen before the window last
    /// changed size.
    old_shell: Option<usize>,
    /// The window changed size under an early card, or the scene kept one at
    /// a resize, and has not given it up since; and when its block was first whole after that
    /// ([`KEPT_AFTER_RESIZE`]).
    kept: bool,
    kept_whole: Option<Duration>,
    /// The last frame held lines under a block that has just ended
    /// ([`SETTLE`]).
    settled: bool,
    /// When the agent last drew its screen for a size other than its last
    /// ([`SETTLED_AFTER_RESIZE`]).
    size_redraw: Option<Duration>,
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
            seen: None,
            sized: None,
            early: Early::Before,
            shot: None,
            whole_since: None,
            held_resize: false,
            told: false,
            unsaid: false,
            kept: false,
            kept_whole: None,
            settled: false,
            size_redraw: None,
            old_shell: None,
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

    /// The window says it changed size: whether it did, the next look
    /// reads.
    pub fn resized(&mut self) {
        self.scene.resized();
        self.word = true;
        self.unsaid = false;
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
        let settles = self.scene.settles();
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
        self.resizes += usize::from(resized);
        self.told |= resized && self.word;
        // The window changed size under a card shown ahead: the scene keeps
        // where it stood (it says so when it lays a frame out from it).
        self.kept |= resized && matches!(self.early, Early::Ahead(_))
            || notes.contains(&"early: kept at a resize");
        let result = self
            .twice(&shot, &rows)
            .and_then(|()| self.still(&shot, quiet, &notes))
            .and_then(|()| self.whole(&shot, &view))
            .and_then(|()| self.stall(&shot, &view, &rows, &notes));
        self.settled = settles;
        // The hold that followed the resize is over.
        if self.shot.as_ref().is_some_and(|s| s.held) && !shot.held {
            self.held_resize = false;
        }
        // The card kept at the resize is given up, or its block has been
        // whole for REDRAW.
        if self.kept && view.last == Some(n) {
            self.kept_whole.get_or_insert(self.now);
        }
        let gave_up = notes
            .iter()
            .any(|n| *n == "early: stalled" || *n == "early: stopped");
        if gave_up || self.kept_whole.is_some_and(|w| self.now > w + REDRAW) {
            (self.kept, self.kept_whole) = (false, None);
        }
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
                let wheeled = self.wheeled || self.agent.view.is_some();
                if wheeled && moved_down(&shot.rows, rows, line) {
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
    fn still(&self, shot: &Shot, quiet: bool, notes: &[&str]) -> Result<(), Failure> {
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
        let gave_up = notes
            .iter()
            .any(|n| *n == "early: stalled" || *n == "early: stopped");
        // Up, out of the room the card put it in.
        let up =
            moved && shot.shell < before.shell || cursor_moved && shot.cursor.0 < before.cursor.0;
        if up && gave_up && self.resizes > 0 {
            return Err(Failure::known_bug(GIVEN_UP_AFTER_RESIZE));
        }
        if moved && before.shell != own && shot.shell == own && !before.held && self.kept {
            return Err(Failure::known_bug(KEPT_AFTER_RESIZE));
        }
        let after_size_redraw = self.size_redraw.is_some_and(|t| self.now <= t + SETTLE.1);
        if moved
            && before.shell != own
            && shot.shell == own
            && !before.held
            && self.settled
            && after_size_redraw
        {
            return Err(Failure::known_bug(SETTLED_AFTER_RESIZE));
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
        let unsaid = resized && std::mem::take(&mut self.unsaid);
        if !up {
            self.sized = Some(size);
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
                    self.early = if reads && first == 0 && n == self.n && !stalled {
                        Early::Ahead(Ahead {
                            grew: now,
                            seen: typed,
                            end: view.text.clone(),
                            redraw: now,
                            resized: false,
                            unsaid: false,
                            unsaid_until: None,
                            unsaid_grew: None,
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
                a.unsaid |= unsaid;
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
                    if std::mem::take(&mut a.unsaid) {
                        a.unsaid_until = Some(a.redraw);
                    }
                }
                if a.unsaid_until.is_some_and(|u| now < u) && view.text != a.end {
                    a.unsaid_grew = Some(now);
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
                    (false, true) if a.unsaid_grew.is_some_and(|g| now < g + ms(MOST)) => {
                        Err(Failure::known_bug(UNSAID_RESIZE_GROWS))
                    }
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
                } else if (rows, cols) != old {
                    self.unsaid = self.told;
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
                if self.agent.rows != self.term.rows {
                    self.size_redraw = Some(self.now);
                }
                self.agent.rows = self.term.rows;
                self.draw();
                self.look()
            }
            ScreenAction::Wheel { ms, by } => {
                self.advance(ms)?;
                self.scene.wheel(self.now);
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
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &[])),
            (true, HELD_AFTER_RESIZE.into())
        );
        s.shot = Some(shot(rows.clone(), Some(y), true));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y - 1), false), true, &[])),
            (false, "shell-line-stays".into())
        );
        // Once the hold is over, the flag is.
        s.held_resize = false;
        s.shot = Some(shot(rows.clone(), Some(y - 1), true));
        assert_eq!(
            failed(s.still(&shot(rows, Some(y), false), true, &[])),
            (false, "shell-line-stays".into())
        );
    }

    #[test]
    fn wheel_mask_only_while_the_view_is_wheeled() {
        let mut s = trial(&[start(16), ScreenAction::Type { ms: 0, chars: 5 }]);
        let rows = s.term.shown();
        let line = rows
            .iter()
            .find(|r| r.starts_with("  line "))
            .expect("a line said")
            .clone();
        let at = rows.iter().position(|r| *r == line).expect("in view");
        // The agent's screen a row lower under its old top row.
        let mut down = vec![rows[at].clone()];
        down.extend(rows[..rows.len() - 1].iter().cloned());
        assert!(moved_down(&down, &rows, &line));
        assert_eq!(
            failed(s.twice(&shot(down.clone(), None, false), &rows)),
            (false, "no-row-twice".into())
        );
        s.agent.hold_view(Some(12));
        assert_eq!(
            failed(s.twice(&shot(down, None, false), &rows)),
            (true, WHEEL_MOVES_DOWN.into())
        );
        // Wheeled, a line twice in another shape.
        let mut twice = rows.clone();
        let last = twice.len() - 1;
        twice[last].clone_from(&line);
        assert_eq!(
            failed(s.twice(&shot(twice, None, false), &rows)),
            (false, "no-row-twice".into())
        );
    }

    #[test]
    fn given_up_after_resize_needs_a_size_change_and_the_box_going_up() {
        let gave_up = ["early: stalled"];
        let said = trial(&[start(20), ScreenAction::Word { ms: 0 }]);
        assert_eq!(said.resizes, 0, "a word alone is no size change");
        let mut s = said;
        let (rows, y) = own(&s);
        s.shot = Some(shot(rows.clone(), Some(y), false));
        assert_eq!(
            failed(s.still(&shot(rows, Some(y - 2), false), true, &gave_up)),
            (false, "shell-line-stays".into())
        );
        let mut s = trial(&[
            start(20),
            ScreenAction::Resize {
                ms: 0,
                rows: 22,
                cols: 58,
                word: true,
            },
        ]);
        assert_eq!(s.resizes, 1);
        let (rows, y) = own(&s);
        s.shot = Some(shot(rows.clone(), Some(y), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y - 2), false), true, &gave_up)),
            (true, GIVEN_UP_AFTER_RESIZE.into())
        );
        // Down, or on a frame that gives nothing up.
        s.shot = Some(shot(rows.clone(), Some(y - 2), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &gave_up)),
            (false, "shell-line-stays".into())
        );
        s.shot = Some(shot(rows.clone(), Some(y), false));
        assert_eq!(
            failed(s.still(&shot(rows, Some(y - 2), false), true, &[])),
            (false, "shell-line-stays".into())
        );
    }

    #[test]
    fn kept_after_resize_only_while_the_card_is_kept() {
        let mut s = trial(&[start(16)]);
        let (rows, y) = own(&s);
        s.kept = true;
        s.shot = Some(shot(rows.clone(), Some(y - 1), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &[])),
            (true, KEPT_AFTER_RESIZE.into())
        );
        // Away from where the agent has it.
        s.shot = Some(shot(rows.clone(), Some(y), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y - 1), false), true, &[])),
            (false, "shell-line-stays".into())
        );
        // Once the card is given up, or its block whole.
        s.kept = false;
        s.shot = Some(shot(rows.clone(), Some(y - 1), false));
        assert_eq!(
            failed(s.still(&shot(rows, Some(y), false), true, &[])),
            (false, "shell-line-stays".into())
        );
    }

    #[test]
    fn settled_after_resize_only_off_a_settle_after_a_size_redraw() {
        let mut s = trial(&[start(16)]);
        let (rows, y) = own(&s);
        let drawn = Duration::from_millis(1000);
        s.size_redraw = Some(drawn);
        s.now = drawn + SETTLE.0;
        s.settled = true;
        s.shot = Some(shot(rows.clone(), Some(y - 1), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &[])),
            (true, SETTLED_AFTER_RESIZE.into())
        );
        // Away from where the agent has it.
        s.shot = Some(shot(rows.clone(), Some(y), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y - 1), false), true, &[])),
            (false, "shell-line-stays".into())
        );
        // Off a frame the settle did not hold.
        s.settled = false;
        s.shot = Some(shot(rows.clone(), Some(y - 1), false));
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &[])),
            (false, "shell-line-stays".into())
        );
        // Past the settle's longest after the drawing for the new size, or
        // with no such drawing.
        s.settled = true;
        s.now = drawn + SETTLE.1 + Duration::from_millis(1);
        assert_eq!(
            failed(s.still(&shot(rows.clone(), Some(y), false), true, &[])),
            (false, "shell-line-stays".into())
        );
        s.size_redraw = None;
        assert_eq!(
            failed(s.still(&shot(rows, Some(y), false), true, &[])),
            (false, "shell-line-stays".into())
        );
    }

    #[test]
    fn unsaid_resize_only_after_a_change_in_its_window() {
        let mut s = trial(&[start(30), ScreenAction::Type { ms: 0, chars: 60 }]);
        let rows = s.term.shown();
        let view = View::of(&rows, s.n);
        assert!(
            view.last.is_some_and(|l| l < s.n),
            "the block read, not whole"
        );
        let seen = s.agent.shown_typed(&rows);
        // A card ahead since 0 ms, and a resize seen only by a look after a
        // said one, its first look still to come.
        let ahead = || {
            Early::Ahead(Ahead {
                grew: 0,
                seen,
                end: view.text.clone(),
                redraw: 0,
                resized: true,
                unsaid: true,
                unsaid_until: None,
                unsaid_grew: None,
            })
        };
        let stands = shot(rows.clone(), None, false);
        let first = Duration::from_millis(ms(MOST) - 100);
        let past = Duration::from_millis(ms(MOST) + 300);
        // The window changed width only: the last row in view reads the same,
        // so nothing in the window was growth, and the card standing past the
        // stall fails.
        s.early = ahead();
        s.now = first;
        s.stall(&stands, &view, &rows, &[])
            .expect("before the stall");
        s.now = past;
        assert_eq!(
            failed(s.stall(&stands, &view, &rows, &[])),
            (false, "resize-types-no-row".into())
        );
        // The agent's redraw changed the last row in view in the window: the
        // card may stand until MOST after it, and no longer.
        let redrawn = View {
            text: "  redrawn".into(),
            ..view.clone()
        };
        s.early = ahead();
        s.now = first;
        s.stall(&stands, &redrawn, &rows, &[])
            .expect("before the stall");
        s.now = past;
        assert_eq!(
            failed(s.stall(&stands, &redrawn, &rows, &[])),
            (true, UNSAID_RESIZE_GROWS.into())
        );
        s.now = first + MOST;
        assert_eq!(
            failed(s.stall(&stands, &redrawn, &rows, &[])),
            (false, "resize-types-no-row".into())
        );
    }
}
