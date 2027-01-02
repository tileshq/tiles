//! A card's place made when its chart tool returns (ADR-238).
//!
//! The chart server writes the card and returns; the model types the card's
//! block in its next turn, seconds later. From the card's record on, the
//! screen shows the agent's grid as it will stand once the block is whole:
//! the block's rows still to come written as tokens where the agent will
//! type them, the room for them made from the blank rows the agent will
//! fill, then by moving the conversation up as the agent's own scroll will.
//! Nothing is drawn over a line of text: rows come from blank rows or from
//! moving text. Before the block's first row its place is the
//! conversation's end, over the agent's live lines (its working line, its
//! tip, its input box), read again on every frame; once the block is typed
//! its rows to come follow its typed ones; once it is whole the agent's
//! grid shows as it is. In reading order, as `tiles run` has it, no place
//! is made before the block's first row (ADR-246).

use super::frame::{Look, Row};
use super::region::{self, Shape};
use super::types::{CardId, Cell, Colour, Grid, Text, logged_ids};
use crate::block;

/// A card whose tool returned and whose block is not yet whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Due {
    /// Its picture's id.
    pub card: CardId,
    /// Its id as a token writes it.
    pub id: String,
    /// Its rows: the block's.
    pub rows: u16,
}

/// How a harness lays a block out, as its last block showed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lay {
    /// The column of its tokens.
    pub col: u16,
    /// Rows between the conversation's last line and the block's first:
    /// a blank row, and a label or fence.
    pub over: u16,
    /// Rows under the block that move with it: a closing fence.
    pub under: u16,
}

/// Why no place is made ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refuse {
    /// The person reads above, in Tiles' own scroll or the agent's own
    /// scrolled view ([`held_up`]).
    Scrolled,
    /// No input box of a known shape: where the conversation ends can not
    /// be told.
    NoBox,
    /// The card is on the screen twice.
    Copy,
    /// The screen is too small for any of it.
    Small,
    /// The line it stood under went off the screen's top: the card went
    /// with it.
    Gone,
    /// The person wheeled the agent's view away from the line it stands
    /// under: the card is off the view with it until that line is back.
    Away,
}

impl Refuse {
    /// Its name in the trace.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Scrolled => "ahead: scrolled",
            Self::NoBox => "ahead: no input box",
            Self::Copy => "ahead: a copy",
            Self::Small => "ahead: a small screen",
            Self::Gone => "ahead: went off the top with its line",
            Self::Away => "ahead: wheeled away with its line",
        }
    }
}

/// The grid to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// The agent's rows where they will stand, and the block's rows to come
    /// as tokens.
    pub grid: Grid,
    /// The agent's row under each shown row; `None` for a row made ahead.
    pub order: Vec<Option<u16>>,
    /// What each row is made of, left of the edge.
    pub rows: Vec<From>,
    /// What its rows made ahead are drawn with.
    pub drawn: Drawn,
    /// The last row made ahead, the rows under the block among them: a
    /// card due after this one goes under it. `None` when off the top.
    pub end: Option<u16>,
    /// The lines the card stands under, where the agent's turn ended with
    /// no block: from then on it stands under them ([`make`]'s anchor).
    pub ended: Option<Anchor>,
}

/// The last line of the conversation a card stands under, and the line
/// over that one, each trimmed: where it stays once the turn ended with no
/// block (decision D1 of ADR-238).
pub type Anchor = (String, String);

/// Where a card stands besides its block's rows.
#[derive(Debug, Clone, Copy, Default)]
pub struct Near<'a> {
    /// How the agent lays a block out, as its last block showed it.
    pub lay: Option<Lay>,
    /// The lines the card stands under since the agent's turn ended.
    pub anchor: Option<&'a Anchor>,
    /// The last row of the place made for the card due before it: it
    /// goes under that.
    pub after: Option<u16>,
    /// The person wheeled the agent's view away from where the
    /// conversation ends: the card stands under its own line or nowhere.
    pub wheeled: bool,
}

/// What stands where.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// The row of the grid it is made from.
    Live(u16),
    /// A blank row.
    Blank,
    /// The block's row by its number.
    Token(u16),
}

/// What a grid's rows made ahead ([`From::Blank`], [`From::Token`]) are
/// drawn with, left of the edge: two rows made alike with the same are the
/// same there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drawn {
    /// The colour the rows made ahead stand on (`ground`).
    pub page: Colour,
    /// The block's id, its rows and the column its tokens start at.
    pub block: (String, u16, u16),
    /// The edge.
    pub edge: u16,
}

/// The layout a harness of `shape` gives a block, before any of its blocks
/// was seen: Claude Code writes a `tiles` label over it, Pi a fence over and
/// under it.
#[must_use]
pub fn lay_of(grid: &Grid, foot: u16, shape: Shape, end: u16) -> Lay {
    let claude = claude_code(grid, foot);
    match shape {
        Shape::OpenCode => Lay {
            col: text_col(grid, end).max(2),
            over: 1,
            under: 0,
        },
        Shape::Codex => Lay {
            col: 2,
            over: 1,
            under: 0,
        },
        Shape::Rules if claude => Lay {
            col: 2,
            over: 2,
            under: 0,
        },
        Shape::Rules => Lay {
            col: 3,
            over: 2,
            under: 1,
        },
    }
}

/// Whether the screen is Claude Code's, its prompt `❯` as the first cell of
/// a row from its input box's first row `top` down to the screen's last.
fn claude_code(grid: &Grid, top: u16) -> bool {
    (top..grid.rows).any(|y| grid.row(y).first().is_some_and(|c| c.text.as_str() == "❯"))
}

/// The column of row `y`'s text after its bar or bullet.
fn text_col(grid: &Grid, y: u16) -> u16 {
    let row = grid.row(y);
    let mut x = 0;
    for (i, c) in row.iter().enumerate() {
        let t = c.text.as_str();
        if t.trim().is_empty() || t == "┃" || t == "│" || t == "●" || t == "•" {
            continue;
        }
        x = i;
        break;
    }
    u16::try_from(x).unwrap_or(0)
}

/// Whether row `y` left of `edge` holds no text.
fn blank(grid: &Grid, y: u16, edge: u16) -> bool {
    grid.row(y)
        .iter()
        .take(usize::from(edge))
        .all(|c| c.text.is_blank())
}

/// Whether row `y` is one of an agent's live lines over its box: its
/// spinner or working line, a tip under it (Claude Code puts a no-break
/// space before "Tip", so any space counts), or a hint.
fn live_line(grid: &Grid, y: u16, edge: u16) -> bool {
    live(&row_text(grid, y, edge))
}

/// Whether `text`, a row's, is one of an agent's live lines ([`live_line`]).
fn live(text: &str) -> bool {
    let t = text.trim_start();
    let first = t.chars().next().unwrap_or(' ');
    let spinner = "✻✽✶✳✢·*⏺⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏".contains(first);
    (spinner && t.contains('…'))
        || t.strip_prefix('⎿')
            .is_some_and(|tip| tip.trim_start().starts_with("Tip"))
        || t.starts_with("• Working")
        || t.starts_with("◦ Working")
        || (t.starts_with("──") && t.contains("Working"))
        || t.starts_with("Working")
}

/// Whether the view is held up from the conversation's end: Tiles' own
/// scroll, or the agent's own mark that its view is scrolled, Claude
/// Code's "Jump to bottom", Codex's "Back to bottom". The end is then not
/// on screen; the card is made when the person goes back down. What each
/// row of `grid` says is `said`.
fn held_up(grid: &Grid, said: &[Says]) -> bool {
    grid.up > 0 || said.iter().any(|s| s.scrolled)
}

/// `OpenCode`'s words, right of the row over its input box, while its view
/// is off the conversation's end (2.0 on): the view went up, or it loads
/// the history above.
const VIEW_MARKS: [&str; 2] = ["Jump to latest ↓", "Loading session history…"];

/// What the agent's own row for the state of its view says on `grid`, its
/// conversation left of `edge`: `OpenCode` from 2.0 on keeps a row over its
/// input box for "Jump to latest ↓", shown at its right whenever the view is
/// off the conversation's end and blank once it is back there; while it
/// loads older messages that row reads "Loading session history…" in its
/// place, the same signal. `Some(true)` for either at the right of one of
/// the rows over the box, not only the row right over it: while prompts
/// are queued, `OpenCode`'s queued-prompt dock stands between the mark's
/// row and the box. `Some(false)` where the row right over the box's own
/// first row (`┃` alone) is blank and on the screen's background, as at
/// the end: the mark's row, or the blank row under the dock, whose mark's
/// row over it would show the mark were the view up, whatever row of the
/// conversation or the dock is over it. The mark is looked for over
/// `OpenCode`'s own box only, its `┃` side over `╹▀`; any other agent's
/// screen tells nothing. `None` where neither can be told: no `OpenCode`
/// box, the agent's list over that row (`OpenCode` draws its list right
/// over the box, so a list over the mark's row is over that row too), or a
/// dialog's rows on it. An agent that keeps no such row (`OpenCode` before
/// 2.0) never shows the mark.
#[must_use]
pub fn view_mark(grid: &Grid, edge: u16) -> Option<bool> {
    if !fits(grid) {
        return None;
    }
    let edge = edge.min(grid.cols);
    let top = opencode_top(grid, edge)?;
    // At the row's right: past its first third, where no line of the
    // conversation starts; in a window under 44 columns OpenCode pads the
    // mark one column from the right edge, with blank cells before it.
    let marked = (top.saturating_sub(BOX)..top).any(|y| {
        let text = row_text(grid, y, edge);
        let from = text.chars().take_while(|c| *c == ' ').count();
        let after = text.chars().rev().take_while(|c| *c == ' ').count();
        VIEW_MARKS.contains(&text.trim())
            && (from * 3 >= usize::from(edge) || (from > 0 && after == 1))
    });
    if marked {
        return Some(true);
    }
    // The box's own first row: its side alone, no list's item over it.
    let side = grid
        .row(top)
        .iter()
        .take(usize::from(edge))
        .position(|c| !c.text.is_blank())?;
    // A list drawn over the box: its rows down the border's column, one
    // with its right border too and a border alone under it. `box_top`
    // walks the border up through a list into a bordered message's padding
    // row, so the list row can stand below `top`.
    for y in top..grid.rows {
        if at(grid, y, side) != "┃" {
            break;
        }
        let last = grid
            .row(y)
            .iter()
            .take(usize::from(edge))
            .rposition(|c| !c.text.is_blank());
        let under = y
            .checked_add(1)
            .filter(|next| *next < grid.rows)
            .is_some_and(|next| {
                at(grid, next, side) == "┃"
                    && grid
                        .row(next)
                        .iter()
                        .take(usize::from(edge))
                        .enumerate()
                        .all(|(x, c)| x == side || c.text.is_blank())
            });
        if last.is_some_and(|x| x > side + 1 && at(grid, y, x) == "┃") && under {
            return None;
        }
    }
    let own = at(grid, top, side) == "┃"
        && grid
            .row(top)
            .iter()
            .take(usize::from(edge))
            .skip(side + 1)
            .all(|c| c.text.is_blank());
    let over = top.checked_sub(1)?;
    let ground = grid.row(top).first()?.style.bg;
    let plain = grid
        .row(over)
        .iter()
        .take(usize::from(edge))
        .all(|c| c.text.is_blank() && c.style.bg == ground);
    (own && plain).then_some(false)
}

/// Whether the agent is at work: a working line, or the words that say
/// how to stop it (Claude Code's and Codex's "esc to interrupt",
/// `OpenCode`'s "esc interrupt", Pi's "escape interrupt"); what each row of
/// its grid says is `said`.
pub(super) fn working(said: &[Says]) -> bool {
    said.iter().any(|s| s.working)
}

/// What a row says that a place made ahead turns on, left of the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Says {
    /// The agent's own mark that its view is scrolled ([`held_up`]).
    pub scrolled: bool,
    /// A working line, or how to stop the agent ([`working`]).
    pub working: bool,
}

/// What row `y` of `grid` says left of `edge`. A token's row, or a blank
/// one, says nothing.
#[must_use]
pub fn says(grid: &Grid, y: u16, edge: u16) -> Says {
    let t = row_text(grid, y, edge.min(grid.cols));
    Says {
        scrolled: t.contains("Jump to bottom") || t.contains("Back to bottom"),
        working: live(&t)
            || ["esc interrupt", "esc to interrupt", "escape interrupt"]
                .iter()
                .any(|w| t.contains(w)),
    }
}

/// What each row of `grid` says left of `edge` ([`says`]).
#[must_use]
pub fn said(grid: &Grid, edge: u16) -> Vec<Says> {
    (0..grid.rows).map(|y| says(grid, y, edge)).collect()
}

/// Row `end` and the line over it, as an [`Anchor`].
fn anchor_of(grid: &Grid, end: u16, edge: u16) -> Anchor {
    let over = (0..end)
        .rev()
        .find(|y| !blank(grid, *y, edge))
        .map_or_else(String::new, |y| row_text(grid, y, edge).trim().to_owned());
    (over, row_text(grid, end, edge).trim().to_owned())
}

/// Row `y` and the line over it, as an [`Anchor`]; where `y` is a left
/// border alone, the last row of a bordered block, the end is the first
/// line with text over that block's border (not a border alone), `l`, as
/// its own anchor with how far it stands from the box's first row `top`
/// after a newline, and `y`'s plain anchor where there is none.
fn end_anchor(grid: &Grid, y: u16, edge: u16, top: u16) -> Anchor {
    let base = anchor_of(grid, y, edge);
    if base.1 != "┃" {
        return base;
    }
    let Some(side) = grid
        .row(y)
        .iter()
        .take(usize::from(edge))
        .position(|c| !c.text.is_blank())
    else {
        return base;
    };
    let mut first = y;
    while first > 0 && at(grid, first - 1, side) == "┃" {
        first -= 1;
    }
    let Some(l) = (0..first).rev().find(|row| {
        !blank(grid, *row, edge)
            && row_text(grid, *row, edge).trim() != "┃"
            && !footer(grid, *row, edge)
    }) else {
        return base;
    };
    let (over, line) = anchor_of(grid, l, edge);
    (format!("{over}\n{}", top - l), line)
}

/// The lowest row over `top` whose line and the line over it are
/// `anchor`'s.
fn anchored(grid: &Grid, top: u16, edge: u16, anchor: &Anchor) -> Option<u16> {
    // A row's own line first: the line over it is looked for only on a row
    // that says the anchor's line, not on every row over the box.
    (0..top).rev().find(|y| {
        !blank(grid, *y, edge)
            && row_text(grid, *y, edge).trim() == anchor.1
            && anchor_of(grid, *y, edge) == *anchor
    })
}

/// Row `y` left of `edge` as text, a space for each blank cell.
fn row_text(grid: &Grid, y: u16, edge: u16) -> String {
    grid.row(y)
        .iter()
        .take(usize::from(edge))
        .map(|c| {
            if c.text.is_blank() {
                " "
            } else {
                c.text.as_str()
            }
        })
        .collect()
}

/// Whether row `y` left of `edge` reads `[` alone at column `col`.
fn lone_bracket_at(grid: &Grid, y: u16, edge: u16, col: u16) -> bool {
    if y >= grid.rows {
        return false;
    }
    let first = grid
        .row(y)
        .iter()
        .take(usize::from(edge))
        .position(|c| !c.text.is_blank());
    row_text(grid, y, edge).trim() == "[" && first == Some(usize::from(col))
}

/// Rows an input box takes at most.
const BOX: u16 = 10;

/// The text of row `y` at column `x`.
fn at(grid: &Grid, y: u16, x: usize) -> &str {
    grid.row(y).get(x).map_or("", |c| c.text.as_str())
}

/// `OpenCode`'s input box alone, by its shape: its `┃` side over `╹▀`.
fn opencode_top(grid: &Grid, edge: u16) -> Option<u16> {
    let low = grid.rows.saturating_sub(BOX + 4);
    let edge = usize::from(edge.min(grid.cols));
    for y in (low..grid.rows).rev() {
        let row = grid.row(y);
        if let Some(x) = row.iter().take(edge).position(|c| c.text.is("╹"))
            && at(grid, y, x + 1) == "▀"
        {
            let side = (low..y)
                .rev()
                .take_while(|r| at(grid, *r, x) == "┃")
                .count();
            return Some(y - u16::try_from(side).ok()?);
        }
    }
    None
}

/// The first row of the agent's input box near the screen's foot, read by
/// its shape alone, the cursor anywhere: the agent moves it while it
/// writes. `OpenCode`'s `┃` side over `╹▀`, two rules with the input
/// between (Claude Code, Pi, the working line of Pi's a rule too),
/// Codex's `›` line, or `OpenCode`'s ask on its box's rows.
fn box_top(grid: &Grid, edge: u16) -> Option<u16> {
    if let Some(top) = opencode_top(grid, edge) {
        return Some(top);
    }
    let low = grid.rows.saturating_sub(BOX + 4);
    let edge = usize::from(edge.min(grid.cols));
    let rule = |y: u16| {
        let row = grid.row(y);
        let line = || row.iter().take(edge).filter(|c| c.text.is("─")).count();
        at(grid, y, 0) == "─" && line() * 2 > edge
    };
    let rules: Vec<u16> = (low..grid.rows).filter(|y| rule(*y)).collect();
    if let [.., a, b] = rules[..]
        && b - a <= BOX
    {
        // Two rules over the input: the upper is the box's, or the working
        // line's over it.
        let mut top = a;
        if let Some(&c) = rules.iter().rev().nth(2)
            && a - c <= 2
        {
            top = c;
        }
        return Some(top);
    }
    (low..grid.rows)
        .rev()
        .find(|y| at(grid, *y, 0) == "›")
        .or_else(|| opencode_ask(grid, edge))
}

/// `OpenCode`'s ask to allow a tool, drawn on its box's rows while it
/// waits for the person's answer: its `┃` side down to the screen's last
/// rows with no foot (`╹▀`) under it. Its first row stands for the box's.
fn opencode_ask(grid: &Grid, edge: usize) -> Option<u16> {
    let y = (grid.rows.saturating_sub(3)..grid.rows)
        .rev()
        .find(|y| grid.row(*y).iter().take(edge).any(|c| !c.text.is_blank()))?;
    let x = grid
        .row(y)
        .iter()
        .take(edge)
        .position(|c| !c.text.is_blank())?;
    let side = (0..=y).rev().take_while(|r| at(grid, *r, x) == "┃").count();
    let side = u16::try_from(side).ok().filter(|n| *n >= 3)?;
    Some(y + 1 - side)
}

/// Where the conversation ends over the agent's live lines: the row of its
/// last line, and the first row of the live lines and box under it.
fn conversation_end(grid: &Grid, top: u16, edge: u16) -> Option<(u16, u16)> {
    let mut live = top;
    let mut y = top;
    while y > 0 {
        y -= 1;
        if blank(grid, y, edge) {
            continue;
        }
        if live_line(grid, y, edge) || hint(grid, y, edge) {
            live = y;
            continue;
        }
        return Some((y, live));
    }
    None
}

/// The first row of `OpenCode`'s queued-prompt dock (`QueuedPromptDock`,
/// 2.0 on) over the box whose first row is `top`, blank rows between: its
/// three rows with its left border, a padding row, the "<n> queued" line,
/// " · <next prompt>" after it when that prompt has text, and a padding
/// row. A bordered message of the conversation there, or one over the
/// dock, is not the dock.
fn dock_over(grid: &Grid, top: u16, edge: u16) -> Option<u16> {
    let low = (0..top).rev().find(|y| !blank(grid, *y, edge))?;
    let side = grid
        .row(low)
        .iter()
        .take(usize::from(edge))
        .position(|c| !c.text.is_blank())?;
    let after = |y: u16| {
        (at(grid, y, side) == "┃").then(|| {
            row_text(grid, y, edge)
                .chars()
                .skip(side + 1)
                .collect::<String>()
        })
    };
    let border = |y: u16| after(y).is_some_and(|t| t.trim().is_empty());
    let label = |y: u16| {
        after(y).is_some_and(|t| {
            let t = t.trim();
            let n = t.chars().take_while(char::is_ascii_digit).count();
            n > 0 && (&t[n..] == " queued" || t[n..].starts_with(" queued · "))
        })
    };
    let first = low.checked_sub(2)?;
    (border(low) && label(low - 1) && border(first)).then_some(first)
}

/// The first row of the agent's input box, as its region or its shape
/// tells.
pub(crate) fn box_of(grid: &Grid, edge: u16) -> Option<u16> {
    region::input(grid)
        .map(|(top, _)| top)
        .or_else(|| box_top(grid, edge))
}

/// The row of the conversation's last line, `last` the last row of text
/// over the agent's live lines: over `OpenCode`'s line under the message
/// it writes, the block comes over it.
fn text_end(grid: &Grid, last: u16, edge: u16) -> Option<u16> {
    if footer(grid, last, edge) {
        (0..last)
            .rev()
            .find(|y| !blank(grid, *y, edge) && !live_line(grid, *y, edge))
    } else {
        Some(last)
    }
}

/// Whether `grid` holds as many cells as its size says and rows enough to
/// make a place on.
fn fits(grid: &Grid) -> bool {
    grid.rows >= 6 && grid.cells.len() == usize::from(grid.rows) * usize::from(grid.cols)
}

/// [`end_of`] over the agent's box whose first row is `top` (from [`box_row`]).
#[must_use]
pub fn end_at(grid: &Grid, edge: u16, top: u16) -> Option<Anchor> {
    if !fits(grid) {
        return None;
    }
    let edge = edge.min(grid.cols);
    let (last, _) = conversation_end(grid, top, edge)?;
    let end = text_end(grid, last, edge)?;
    Some(end_anchor(grid, end, edge, top))
}

/// The line the conversation on `grid` ends with, over the agent's live
/// lines and its box, as an [`Anchor`]: `None` where that can not be told.
#[must_use]
pub fn end_of(grid: &Grid, edge: u16) -> Option<Anchor> {
    end_at(grid, edge, box_row(grid, edge)?)
}

/// The first row of the agent's input box on `grid`, its conversation left
/// of `edge`, as its region or its shape tells; `None` for none.
#[must_use]
pub fn box_row(grid: &Grid, edge: u16) -> Option<u16> {
    fits(grid).then(|| box_of(grid, edge.min(grid.cols)))?
}

/// Whether the agent's input box is back on `grid` and empty: the box is
/// found with the cursor in it, nothing but its own marks and spaces stands
/// left of the cursor, and no numbered answer stands at it.
pub(super) fn box_back(grid: &Grid, edge: u16) -> bool {
    if region::input(grid).is_none() || grid.cursor.row >= grid.rows {
        return false;
    }
    let row = grid.row(grid.cursor.row);
    let cursor = usize::from(grid.cursor.col);
    let mark =
        |c: &Cell| c.text.is_blank() || matches!(c.text.as_str(), "┃" | "│" | "❯" | "›" | ">");
    if !row.iter().take(cursor).all(mark) {
        return false;
    }
    let edge = usize::from(edge.min(grid.cols));
    let right: String = row
        .iter()
        .skip(cursor)
        .take(edge.saturating_sub(cursor))
        .map(|c| {
            if c.text.is_blank() {
                " "
            } else {
                c.text.as_str()
            }
        })
        .collect();
    let right = right.trim_start();
    let digits = right.chars().take_while(char::is_ascii_digit).count();
    !(digits > 0 && right[digits..].starts_with(". "))
}

/// [`shows`] over the agent's box whose first row is `top` (from [`box_row`]).
#[must_use]
pub fn shows_at(grid: &Grid, edge: u16, top: u16, anchor: &Anchor) -> bool {
    if !fits(grid) {
        return false;
    }
    let edge = edge.min(grid.cols);
    let (over, line) = anchor;
    let (over, least) = match over.rsplit_once('\n') {
        Some((over, distance)) => match distance.parse::<u16>() {
            Ok(distance) => (over, Some(distance)),
            Err(_) => return false,
        },
        None => (over.as_str(), None),
    };
    (0..top).any(|y| {
        let (o, l) = anchor_of(grid, y, edge);
        !blank(grid, y, edge)
            && o == over
            && l.starts_with(line.as_str())
            && least.is_none_or(|d| top - y >= d)
    })
}

/// Whether `anchor`'s lines stand over the agent's box on `grid`, its last
/// line there as it was or written on since: where `anchor`'s first part
/// names a least distance after its last newline, a row matches only at
/// that distance from the box's first row or farther.
#[must_use]
pub fn shows(grid: &Grid, edge: u16, anchor: &Anchor) -> bool {
    box_row(grid, edge).is_some_and(|top| shows_at(grid, edge, top, anchor))
}

/// Whether the agent wrote on `anchor`'s last line since: it stands over
/// the agent's box on `grid` written on, and nowhere as it was. An agent
/// that showed no sign of work for a second and then writes on that line
/// goes on with its turn: the card follows the conversation's end again.
#[must_use]
pub fn written_on(grid: &Grid, edge: u16, anchor: &Anchor) -> bool {
    if !shows(grid, edge, anchor) {
        return false;
    }
    let edge = edge.min(grid.cols);
    box_of(grid, edge).is_some_and(|top| anchored(grid, top, edge, anchor).is_none())
}

/// The row of a `tiles` fence the model opened with nothing in it yet,
/// when row `end` shuts it: at most a blank row between them.
fn own_fence(grid: &Grid, end: u16, edge: u16) -> Option<u16> {
    let fence = |y: u16| row_text(grid, y, edge).trim().to_owned();
    if fence(end) != "```" {
        return None;
    }
    let open = (end.saturating_sub(2)..end)
        .rev()
        .find(|y| fence(*y) == "```tiles")?;
    (open + 1..end)
        .all(|y| blank(grid, y, edge))
        .then_some(open)
}

/// Whether row `y` is `OpenCode`'s line under the message it is writing:
/// its mark and agent, with no time yet.
fn footer(grid: &Grid, y: u16, edge: u16) -> bool {
    let text = row_text(grid, y, edge);
    let t = text.trim();
    let timed = t.rsplit_once(" · ").is_some_and(|(_, last)| {
        last.ends_with('s') && last.chars().next().is_some_and(|c| c.is_ascii_digit())
    });
    t.starts_with('▣') && !timed
}

/// Whether row `y` holds text in its right half alone, as Claude Code's
/// hint over its box (`◐ medium · /effort`): a line of the box's, not of
/// the conversation, which starts at the left.
fn hint(grid: &Grid, y: u16, edge: u16) -> bool {
    let half = usize::from(edge) / 2;
    let row = grid.row(y);
    row.iter().take(half).all(|c| c.text.is_blank())
        && row
            .iter()
            .take(usize::from(edge))
            .any(|c| !c.text.is_blank())
}

/// Blank rows from `from` down, left of `edge`.
fn run(grid: &Grid, from: u16, to: u16, edge: u16) -> u16 {
    let n = (from..to).take_while(|y| blank(grid, *y, edge)).count();
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// Whether row `y` moves with a block over it: its closing fence, or
/// `OpenCode`'s status line.
fn tail_line(grid: &Grid, y: u16, edge: u16) -> bool {
    let text = row_text(grid, y, edge);
    let t = text.trim_start();
    t.starts_with("```") || t.starts_with('▣')
}

/// Where a card's rows to come go, and what they are.
struct Place {
    /// The row the first of them goes on.
    at: u16,
    /// The rows, blank rows around the block among them.
    rows: Vec<From>,
    /// How many of them stand typed on the agent's screen already: a row
    /// half typed.
    skip: u16,
    /// The card's id as its tokens write it, and their column.
    id: String,
    col: u16,
    /// The line the card stands under, once the agent's turn ended.
    ended: Option<Anchor>,
    /// Where the blank room starts, where lines stand under the place.
    room_from: Option<u16>,
}

/// The grid `grid` will be once the block of `due` is whole: `look` is its
/// rows, `edge` the conversation's last column, `near` where the card
/// stands besides its block ([`Near`]). `Ok(None)` when its block is whole
/// already.
///
/// # Errors
///
/// When where the block will stand can not be told.
pub fn make(
    grid: &Grid,
    look: &Look,
    edge: u16,
    due: &Due,
    near: Near<'_>,
) -> Result<Option<Made>, Refuse> {
    let said = said(grid, edge);
    make_in(grid, (look, &said), edge, due, near, Grid::default())
}

/// [`make`], what each row of `grid` says known ([`said`]), the grid made
/// in the cells of `into`, a grid made before: none is made anew on each
/// frame.
///
/// # Errors
///
/// When where the block will stand can not be told.
pub fn make_in(
    grid: &Grid,
    (look, said): (&Look, &[Says]),
    edge: u16,
    due: &Due,
    near: Near<'_>,
    mut into: Grid,
) -> Result<Option<Made>, Refuse> {
    if !fits(grid) || look.rows.len() != usize::from(grid.rows) {
        return Err(Refuse::Small);
    }
    debug_assert_eq!(said.len(), usize::from(grid.rows));
    let edge = edge.min(grid.cols);
    if held_up(grid, said) {
        return Err(Refuse::Scrolled);
    }
    let pieces: Vec<_> = look
        .blocks
        .iter()
        .filter(|b| b.card.is_some_and(|c| c.id == due.card))
        .collect();
    if pieces.iter().any(|b| b.ends()) {
        return Ok(None);
    }
    let place = if let Some(b) = pieces.last() {
        if pieces.len() > 1 && pieces.iter().all(|p| p.y + p.count < grid.rows) {
            return Err(Refuse::Copy);
        }
        let end = b.y + b.count;
        // The model's stream can stop right after the `[` that opens the
        // block's next token; `frame.rs` leaves a lone `[` text, as it may
        // be anything elsewhere, but under the block it is the next row.
        let half = look.rows.get(usize::from(end)) == Some(&Row::Typing)
            || lone_bracket_at(grid, end, edge, b.col);
        let has = b.first + b.count;
        Place {
            at: end,
            rows: (has + 1..=b.total).map(From::Token).collect(),
            skip: u16::from(half),
            id: b.id.clone(),
            col: b.col,
            ended: None,
            room_from: None,
        }
    } else {
        untyped(grid, edge, due, near, said)?
    };
    let order = order(grid, edge, &place);
    let end = order
        .iter()
        .rposition(|f| !matches!(f, From::Live(_)))
        .and_then(|y| u16::try_from(y).ok());
    let total = pieces.last().map_or(due.rows, |b| b.total);
    let ended = place.ended;
    let ground = ground(grid, place.at, edge);
    build(
        grid,
        &order,
        (&place.id, total, place.col),
        edge,
        ground,
        &mut into,
    );
    Ok(Some(Made {
        ended,
        order: order
            .iter()
            .map(|f| match f {
                From::Live(y) => Some(*y),
                From::Blank | From::Token(_) => None,
            })
            .collect(),
        rows: order,
        drawn: Drawn {
            page: ground,
            block: (place.id, total, place.col),
            edge,
        },
        grid: into,
        end,
    }))
}

/// Where the rows of `due`, none of whose block is typed, go: under the
/// conversation's last line, or the line the card stood under when the
/// agent's turn ended (`near.anchor`); under the place of the card due
/// before it (`near.after`) in either case.
fn untyped(
    grid: &Grid,
    edge: u16,
    due: &Due,
    near: Near<'_>,
    said: &[Says],
) -> Result<Place, Refuse> {
    let Near {
        lay,
        anchor,
        after,
        wheeled,
    } = near;
    let top = box_of(grid, edge).ok_or(Refuse::NoBox)?;
    // `OpenCode`'s queued-prompt dock over its box is not a line of the
    // conversation: the rows go under the conversation's last line, over
    // the dock, where the block lands.
    let dock = dock_over(grid, top, edge).unwrap_or(top);
    let (last, _) = conversation_end(grid, dock, edge).ok_or(Refuse::NoBox)?;
    let (end, room_from) = if let Some(anchor) = anchor {
        // The turn ended with no block: the card stays under the line it
        // stood under, wherever the conversation took it, the lines that
        // came since under it.
        let gone = if wheeled { Refuse::Away } else { Refuse::Gone };
        let end = anchored(grid, top, edge, anchor).ok_or(gone)?;
        (end, Some(last + 1))
    } else if wheeled {
        // The view's last line is not where the conversation ends.
        return Err(Refuse::Away);
    } else {
        (text_end(grid, last, edge).ok_or(Refuse::NoBox)?, None)
    };
    // Read only where it is needed: no layout learned yet, or Claude's
    // label; the box's shape wherever it stands.
    let shape = || region::shape(grid).unwrap_or(Shape::OpenCode);
    let lay = lay.unwrap_or_else(|| lay_of(grid, top, shape(), end));
    let id = due.id.clone();
    // Pi draws the block's fence as soon as the model opens it, shut under:
    // the rows go inside it, the first on its empty line.
    if let Some(open) = own_fence(grid, end, edge).filter(|_| anchor.is_none()) {
        return Ok(Place {
            at: open + 1,
            rows: (1..=due.rows).map(From::Token).collect(),
            skip: end - open - 1,
            id,
            col: lay.col,
            ended: None,
            room_from,
        });
    }
    // While `OpenCode` asks the person to allow a tool, its turn goes on.
    let asks = opencode_ask(grid, usize::from(edge)) == Some(top);
    let ended = (!working(said) && !asks).then(|| anchor_of(grid, end, edge));
    let text = row_text(grid, end, edge);
    let line = text.trim();
    let indent = u16::try_from(text.chars().take_while(|c| *c == ' ').count()).unwrap_or(0);
    let under = (0..lay.under).map(|_| From::Blank);
    // A row of the block typed whole with the agent's text beside it, a row
    // the block does not read as its own (ADR-100): that row stays the
    // text's, the rows after it go under it, by the id the agent typed.
    if let Some((typed, n)) = whole_token(line, due.card).filter(|_| anchor.is_none()) {
        return Ok(Place {
            at: end + 1,
            rows: (n + 1..=due.rows).map(From::Token).chain(under).collect(),
            skip: 0,
            id: typed.to_owned(),
            col: indent,
            ended: None,
            room_from,
        });
    }
    // A row of the block is being typed: the rows go from there, that row
    // the one after the row over it, if that is one of the block's.
    if anchor.is_none() && token_begun(line) {
        let over = end.checked_sub(1).map(|y| row_text(grid, y, edge));
        let over = over
            .as_deref()
            .and_then(|t| whole_token(t.trim(), due.card));
        let (id, after) = over.map_or((id, 0), |(typed, n)| (typed.to_owned(), n));
        return Ok(Place {
            at: end,
            rows: (after + 1..=due.rows)
                .map(From::Token)
                .chain(under)
                .collect(),
            skip: 1,
            id,
            col: indent,
            ended: None,
            room_from,
        });
    }
    // The fence that opens the block is typed: the rows go right under it.
    // One that shuts a block over it is the conversation's. Claude Code
    // writes the fence as its word alone, `tiles`, on the row over the
    // block's first.
    let opens = (line.starts_with("```") && line != "```")
        || (line == "tiles" && indent == lay.col && shape() == Shape::Rules);
    let over = if anchor.is_none() && opens {
        0
    } else {
        lay.over
    };
    let mut rows: Vec<From> = (0..over).map(|_| From::Blank).collect();
    rows.extend((1..=due.rows).map(From::Token));
    rows.extend(under);
    Ok(Place {
        at: after.map_or(end, |a| end.max(a)) + 1,
        rows,
        skip: 0,
        id,
        col: lay.col,
        ended,
        room_from,
    })
}

/// The id and row number in `line` if it opens with a whole token of card
/// `card`: by its own id, or one a log made before ADR-130 recorded it
/// under.
fn whole_token(line: &str, card: CardId) -> Option<(&str, u16)> {
    let id = line.strip_prefix("[tile:")?.get(..6)?;
    let n = line.get(12..)?.strip_prefix(' ')?.get(..2)?.parse().ok()?;
    let whole = line.get(15..)?.starts_with('/') && line.get(18..)?.starts_with(']');
    (whole && n > 0 && logged_ids(id).any(|c| c == card)).then_some((id, n))
}

/// Whether `line` is a block's first row as it is typed: a token not yet
/// whole.
fn token_begun(line: &str) -> bool {
    !line.is_empty()
        && ("[tile:".starts_with(line) || (line.starts_with("[tile:") && !line.contains(']')))
}

/// The agent's rows and `place`'s in the order they will stand. The room:
/// the blank rows under the place up to what moves with the block, one kept
/// over that; the blank rows past it, one kept over the next line; then the
/// blank rows at the screen's foot, save `OpenCode`'s own and Claude Code's
/// last row, which are no room; then the conversation moved up.
fn order(grid: &Grid, edge: u16, place: &Place) -> Vec<From> {
    // A half-typed row is one of the rows to come.
    let need = u16::try_from(place.rows.len())
        .unwrap_or(u16::MAX)
        .saturating_sub(place.skip);
    let from = place.at + place.skip;
    let mut y = from;
    let gap = run(grid, y, grid.rows, edge);
    let mut tail = Vec::new();
    let mut before_tail = 0;
    if y + gap < grid.rows && tail_line(grid, y + gap, edge) {
        before_tail = gap.saturating_sub(1);
        y += before_tail;
        if gap > 0 {
            tail.push(y);
            y += 1;
        }
        while y < grid.rows && tail.len() < 3 && tail_line(grid, y, edge) {
            tail.push(y);
            y += 1;
        }
    }
    // The lines between the card's place and the room move down with it.
    let kept = y;
    let y = place.room_from.filter(|r| *r > y).unwrap_or(y);
    let first = run(grid, y, grid.rows, edge);
    let (room_a, foot_run) = if y + first >= grid.rows {
        (first, 0)
    } else {
        let n = (0..grid.rows)
            .rev()
            .take_while(|y| blank(grid, *y, edge))
            .count();
        let opencode =
            opencode_top(grid, edge).is_some() || opencode_ask(grid, usize::from(edge)).is_some();
        let claude = box_of(grid, edge).is_some_and(|top| claude_code(grid, top));
        (
            first.saturating_sub(1),
            if opencode {
                0
            } else {
                let n = u16::try_from(n).unwrap_or(0);
                if claude { n.saturating_sub(1) } else { n }
            },
        )
    };
    let used_gap = need.min(before_tail);
    let used_a = (need - used_gap).min(room_a);
    let used_b = (need - used_gap - used_a).min(foot_run);
    let up = need - used_gap - used_a - used_b;
    let mut order: Vec<From> = (0..place.at).map(From::Live).collect();
    order.extend(place.rows.iter().copied());
    order.extend((from + used_gap..from + before_tail).map(From::Live));
    order.extend(tail.iter().map(|y| From::Live(*y)));
    order.extend((kept..y).map(From::Live));
    order.extend((y + used_a..grid.rows - used_b).map(From::Live));
    let up = usize::from(up).min(order.len());
    order.drain(..up);
    order.truncate(usize::from(grid.rows));
    order
}

/// The colour row `y` is on, left of `edge`: `None` when its cells are not
/// all on one colour.
fn row_colour(grid: &Grid, y: u16, edge: u16) -> Option<Colour> {
    let mut cells = grid.row(y).iter().take(usize::from(edge));
    let colour = cells.next()?.style.bg;
    cells.all(|c| c.style.bg == colour).then_some(colour)
}

/// Whether blank row `y` is inside an agent's own box: a band of one colour
/// whose first and last rows are blank, not blank between, with a row over
/// and a row under it off that colour.
fn inside_box(grid: &Grid, y: u16, edge: u16) -> bool {
    let Some(colour) = row_colour(grid, y, edge) else {
        return false;
    };
    let mut top = y;
    while top > 0 && row_colour(grid, top - 1, edge) == Some(colour) {
        top -= 1;
    }
    let mut bottom = y;
    while bottom + 1 < grid.rows && row_colour(grid, bottom + 1, edge) == Some(colour) {
        bottom += 1;
    }
    if top == 0 || bottom + 1 >= grid.rows || bottom <= top + 1 {
        return false;
    }
    if !blank(grid, top, edge) || !blank(grid, bottom, edge) {
        return false;
    }
    if (top + 1..bottom).any(|y| blank(grid, y, edge)) {
        return false;
    }
    row_colour(grid, top - 1, edge) != Some(colour)
        && row_colour(grid, bottom + 1, edge) != Some(colour)
}

/// The colour the rows made ahead stand on: the colour of the first blank
/// row from `at` down, or with none the nearest blank row above `at`, that
/// is on one colour and not inside an agent's own box. With none, the
/// colour of the last cell left of `edge` on row `at - 1`, `Colour::Default`
/// with none.
fn ground(grid: &Grid, at: u16, edge: u16) -> Colour {
    let edge = edge.min(grid.cols);
    let page = |y: u16| {
        if !blank(grid, y, edge) {
            return None;
        }
        let colour = row_colour(grid, y, edge)?;
        (!inside_box(grid, y, edge)).then_some(colour)
    };
    if let Some(colour) = (at..grid.rows).find_map(page) {
        return colour;
    }
    if let Some(colour) = (0..at.min(grid.rows)).rev().find_map(page) {
        return colour;
    }
    grid.row(at.saturating_sub(1))
        .get(..usize::from(edge))
        .and_then(|row| row.last())
        .map_or(Colour::Default, |cell| cell.style.bg)
}

/// `grid` with its conversation's rows in `order`, the cursor with them,
/// made in `out`: what stands right of `edge`, a side panel, stays on its
/// rows. Its rows made ahead are drawn on `ground`.
fn build(
    grid: &Grid,
    order: &[From],
    (id, total, col): (&str, u16, u16),
    edge: u16,
    ground: Colour,
    out: &mut Grid,
) {
    let edge = usize::from(edge.min(grid.cols));
    let cols = usize::from(grid.cols);
    let froms = (0..grid.rows).zip(order.iter().map(Some).chain(std::iter::repeat(None)));
    if edge == cols {
        // Nothing stands right of the edge: each row is written once.
        fields(grid, out);
        out.cells.clear();
        for (_, from) in froms {
            let at = out.cells.len();
            match from {
                Some(From::Live(from)) => out.cells.extend_from_slice(grid.row(*from)),
                Some(From::Token(n)) => {
                    out.cells.resize(at + cols, Cell::blank(ground));
                    token_row(&mut out.cells[at..], ground, id, *n, total, col);
                }
                Some(From::Blank) | None => out.cells.resize(at + cols, Cell::blank(ground)),
            }
        }
    } else {
        copy(grid, out);
        for (y, from) in froms {
            let at = usize::from(y) * cols;
            let row = &mut out.cells[at..at + edge];
            match from {
                Some(From::Live(from)) => row.copy_from_slice(&grid.row(*from)[..edge]),
                Some(From::Token(n)) => token_row(row, ground, id, *n, total, col),
                Some(From::Blank) | None => row.fill(Cell::blank(ground)),
            }
        }
    }
    let at = order
        .iter()
        .position(|f| *f == From::Live(grid.cursor.row))
        .and_then(|y| u16::try_from(y).ok());
    match at {
        Some(y) => out.cursor.row = y,
        None => out.cursor.shown = false,
    }
}

/// `grid` into `out`, in the cells `out` has.
pub(super) fn copy(grid: &Grid, out: &mut Grid) {
    fields(grid, out);
    out.cells.clear();
    out.cells.extend_from_slice(&grid.cells);
}

/// All of `grid` but its cells into `out`.
pub(super) fn fields(grid: &Grid, out: &mut Grid) {
    let Grid {
        rows,
        cols,
        cells: _,
        cursor,
        alternate,
        kept,
        up,
        links,
        in_update,
        seq,
    } = grid;
    out.rows = *rows;
    out.cols = *cols;
    out.cursor = *cursor;
    out.alternate = *alternate;
    out.kept = *kept;
    out.up = *up;
    out.links.clone_from(links);
    out.in_update = *in_update;
    out.seq = *seq;
}

/// `row`, the cells left of the edge, as row `n` of a block of `total`
/// rows of card `id`: a token at `col` on the `ground` colour.
fn token_row(row: &mut [Cell], ground: Colour, id: &str, n: u16, total: u16, col: u16) {
    row.fill(Cell::blank(ground));
    let token = format!("[tile:{id} {n:02}/{total:02}]");
    debug_assert_eq!(token.chars().count(), block::TOKEN_LEN);
    for (cell, c) in row.iter_mut().skip(usize::from(col)).zip(token.chars()) {
        cell.text = Text::new(c.encode_utf8(&mut [0; 4]));
    }
}

#[cfg(test)]
#[path = "ahead_tests.rs"]
mod tests;
