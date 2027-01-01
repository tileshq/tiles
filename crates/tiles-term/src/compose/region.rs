//! Where an agent's conversation ends on its screen: the first row of its
//! input box, the empty rows it keeps over the box, and what stands under a
//! block and moves with it. A closed table of shapes, read from the
//! grid alone: the one agent that declares a scroll region (Claude on its
//! alternate screen) declares the last row found here, and redraws its top
//! row outside it.
//!
//! One law holds for every shape recorded: while rows over the box are
//! free, a block and what is under it grow down and the rows above stand
//! still; from then on each row moves everything above it up by one, and
//! the box stands. Codex alone shows something over that: the prompt the
//! reply answers, on its first row, once it has gone off the top
//! ([`Region::pin`]). Read unless no card shows ahead (ADR-238):
//! `TILES_COMPOSE_EARLY=0`.

use super::types::Grid;

/// Most rows under an input box on the screen's last rows.
const UNDER: u16 = 4;
/// Most rows of an input box.
const BOX: u16 = 20;
/// Most rows that stand under a block and move with it.
const TAIL: u16 = 2;

/// Whose input box it is, by its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// `OpenCode`: a side of `┃` that ends in `╹▀`.
    OpenCode,
    /// Codex: a line that starts with `›`.
    Codex,
    /// Claude and Pi: two rules with the input between.
    Rules,
}

/// Why a screen is not predicted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refuse {
    /// No input box of a known shape with the cursor in it.
    NoFoot,
    /// The box is not on the screen's last rows: it follows the text.
    Loose,
    /// The rows over the box are not empty.
    Gap,
    /// Text under the block that is not known to move with it.
    Text,
    /// Whether a prompt stands on the first row can not be told.
    Pin,
    /// Too small a screen.
    Small,
}

impl Refuse {
    /// Its name in the trace.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::NoFoot => "region: no input box",
            Self::Loose => "region: the box follows the text",
            Self::Gap => "region: text on the box",
            Self::Text => "region: text under the block",
            Self::Pin => "region: a prompt on the first row",
            Self::Small => "region: a small screen",
        }
    }
}

/// The end of the conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    /// Whose it is.
    pub shape: Shape,
    /// The box's first row.
    pub foot: u16,
    /// Empty rows always kept over it.
    pub gap: u16,
}

/// The conversation's end on `grid`.
///
/// # Errors
///
/// When it can not be told for sure.
pub fn region(grid: &Grid) -> Result<Region, Refuse> {
    let cells = usize::from(grid.rows) * usize::from(grid.cols);
    if grid.rows < 10 || grid.cols < 20 || grid.cells.len() != cells {
        return Err(Refuse::Small);
    }
    let (shape, foot, end) = opencode(grid)
        .or_else(|| rules(grid))
        .or_else(|| codex(grid))
        .ok_or(Refuse::NoFoot)?;
    if grid.rows - 1 - end > UNDER {
        return Err(Refuse::Loose);
    }
    let gap = if shape == Shape::Codex { 2 } else { 1 };
    if foot <= gap {
        return Err(Refuse::Small);
    }
    let free = |y| blank(grid, y) || (shape == Shape::Rules && hint(grid, y));
    if !(foot - gap..foot).all(free) {
        return Err(Refuse::Gap);
    }
    Ok(Region { shape, foot, gap })
}

/// The first and last rows of the agent's input box with the cursor in it,
/// wherever it stands on the screen: [`region`] reads it only on the
/// screen's last rows.
#[must_use]
pub fn input(grid: &Grid) -> Option<(u16, u16)> {
    found(grid).map(|(_, top, end)| (top, end))
}

/// The shape of the agent's input box with the cursor in it, wherever it
/// stands on the screen: [`region`] reads it only on the screen's last
/// rows.
#[must_use]
pub fn shape(grid: &Grid) -> Option<Shape> {
    found(grid).map(|(shape, _, _)| shape)
}

/// The agent's input box with the cursor in it, wherever it stands: its
/// shape, first row and last row.
fn found(grid: &Grid) -> Found {
    let cells = usize::from(grid.rows) * usize::from(grid.cols);
    if grid.rows == 0 || grid.cells.len() != cells {
        return None;
    }
    opencode(grid)
        .or_else(|| rules(grid))
        .or_else(|| codex(grid))
}

/// Whose input box with the cursor in it `grid` shows, wherever it stands
/// on the screen ([`input`]).
#[must_use]
pub fn shape(grid: &Grid) -> Option<Shape> {
    let cells = usize::from(grid.rows) * usize::from(grid.cols);
    if grid.rows == 0 || grid.cells.len() != cells {
        return None;
    }
    let (shape, ..) = opencode(grid)
        .or_else(|| rules(grid))
        .or_else(|| codex(grid))?;
    Some(shape)
}

impl Region {
    /// How many rows from `below`, the row under a block, stand under it
    /// and move with it: none, its closing fence, or `OpenCode`'s status
    /// line and the empty row over it.
    ///
    /// # Errors
    ///
    /// For any other text there.
    pub fn tail(&self, grid: &Grid, below: u16) -> Result<u16, Refuse> {
        let end = self.foot.saturating_sub(self.gap);
        if below > end || self.foot > grid.rows {
            return Err(Refuse::Text);
        }
        let mut text = (below..end).filter(|y| !blank(grid, *y));
        let Some(y) = text.next() else { return Ok(0) };
        let known = starts(grid, y, "```") || starts(grid, y, "▣");
        let tail = y - below + 1;
        if !known || tail > TAIL || text.next().is_some() {
            return Err(Refuse::Text);
        }
        Ok(tail)
    }

    /// What `more` rows do to a block whose last row stands at `last` with
    /// `tail` rows under it: how many rows its end goes down, and how many
    /// rows everything above goes up.
    #[must_use]
    pub fn grow(&self, last: u16, tail: u16, more: u16) -> (u16, u16) {
        let limit = self.foot.saturating_sub(1 + self.gap).saturating_sub(tail);
        let down = limit.saturating_sub(last).min(more);
        (down, more - down)
    }
}

/// Rows from the top at which a prompt of the person's takes the place of
/// the one Codex pinned before it.
const NEAR: i32 = 3;

impl Region {
    /// The row of `grid` that the screen's first row shows once everything
    /// has gone `up` rows, when that is not the row that then stands there:
    /// Codex pins a prompt that has gone off the top with the empty row
    /// under it, until the next prompt comes near. `None` for no pin.
    ///
    /// # Errors
    ///
    /// When the prompts on the screen do not tell.
    pub fn pin(&self, grid: &Grid, up: u16) -> Result<Option<u16>, Refuse> {
        if self.shape != Shape::Codex || up == 0 {
            return Ok(None);
        }
        let end = self.foot.saturating_sub(self.gap).min(grid.rows);
        let prompt = |y: &u16| text(grid, *y, 0) == "›";
        let mut shown = None;
        for y in (0..end).filter(prompt) {
            // A prompt of more lines was never recorded.
            let under = y + 1;
            let one = under >= end || blank(grid, under);
            // On the first row it may be pinned, with any row under it.
            if y > 0 && !one {
                return Err(Refuse::Pin);
            }
            let at = i32::from(y) - i32::from(up);
            if y == 0 && one && up == 1 {
                // Pinned it stays; standing there it goes, unpinned yet.
                return Err(Refuse::Pin);
            }
            if at <= -2 || (y == 0 && !one) {
                shown = Some(y);
            } else if at <= NEAR {
                shown = None;
            }
        }
        Ok(shown)
    }
}

fn text(grid: &Grid, y: u16, x: u16) -> &str {
    let cell = grid.row(y).get(usize::from(x));
    cell.map_or("", |c| c.text.as_str())
}

fn blank(grid: &Grid, y: u16) -> bool {
    grid.row(y).iter().all(|c| c.text.is_blank())
}

/// Whether row `y` shows text in its right half alone: a hint of Claude's
/// over its box, which stands with the box.
fn hint(grid: &Grid, y: u16) -> bool {
    let mut left = grid.row(y).iter().take(usize::from(grid.cols) / 2);
    left.all(|c| c.text.is_blank())
}

/// Whether row `y` starts, after its spaces, with `what`.
fn starts(grid: &Grid, y: u16, what: &str) -> bool {
    let mut cells = grid.row(y).iter().skip_while(|c| c.text.is_blank());
    what.chars()
        .all(|w| cells.next().is_some_and(|c| c.text.as_str().starts_with(w)))
}

/// The box's shape, first row and last row, when the cursor is in it.
type Found = Option<(Shape, u16, u16)>;

fn opencode(grid: &Grid) -> Found {
    let (y, x) = (0..grid.rows).rev().find_map(|y| {
        let row = grid.row(y);
        let x = row.iter().position(|c| c.text.is("╹"))?;
        let x = u16::try_from(x).ok()?;
        (text(grid, y, x + 1) == "▀").then_some((y, x))
    })?;
    let side = (0..y)
        .rev()
        .take_while(|y| text(grid, *y, x) == "┃")
        .count();
    let top = y - u16::try_from(side).ok()?;
    let inside = (top..y).contains(&grid.cursor.row) && y - top <= BOX;
    inside.then_some((Shape::OpenCode, top, y))
}

/// Whether row `y` is a rule across the screen, a word in it or not.
fn rule(grid: &Grid, y: u16) -> bool {
    let row = grid.row(y);
    // The row is counted only where it starts as a rule.
    text(grid, y, 0) == "─"
        && text(grid, y, 1) == "─"
        && row.iter().filter(|c| c.text.is("─")).count() * 2 > row.len()
}

fn rules(grid: &Grid) -> Found {
    let cursor = grid.cursor.row.min(grid.rows - 1);
    let top = (0..cursor).rev().find(|y| rule(grid, *y))?;
    let end = (cursor + 1..grid.rows).find(|y| rule(grid, *y))?;
    (end - top <= BOX).then_some((Shape::Rules, top, end))
}

fn codex(grid: &Grid) -> Found {
    let cursor = grid.cursor.row.min(grid.rows - 1);
    let top = (0..=cursor).rev().find(|y| text(grid, *y, 0) == "›")?;
    // The input's further rows; the lines under the box are the box's, not
    // its end.
    let close = cursor - top <= BOX && (top..cursor).skip(1).all(|y| text(grid, y, 0).is_empty());
    close.then_some((Shape::Codex, top, cursor))
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
