//! `pane-frames`: what a dashboard in the pane lays out, draws and writes
//! for each frame while its window is resized, its page scrolled, and a
//! tile dragged to another place or to another width.
//!
//! The pane has no drag yet. This model is its speed bar, there before it:
//! the frames of a drag, as a stream at the pointer's rate, against the
//! grid as data. The grid is the dashboard's lines, each card with its
//! width in columns; that is all the layout reads of an arrangement
//! (`EnginePainter::lay_out_pane`), and the planner writes it from the
//! window's width (`board::plan_pane`, each row of the arrangement as a
//! page of its own), which is the reflow. The layout,
//! the drawing of a card and the bytes that send and place one are Tiles'
//! own. What turns a laid-out grid into a frame is the redraw below
//! ([`Board::redraw`]): the least a terminal that keeps pictures needs, a
//! card drawn only when its picture changed and it is in view, and placed
//! again, with no pixels, when only its place did. The pane's own redraw
//! takes its place here when drag is built, and the same bounds then hold
//! it.
//!
//! tear decides what happens next: the window takes another size, at once
//! or as a drag, a step a frame; the page scrolls; a tile is held and
//! follows the pointer, a frame a report, then lands in another line; a
//! tile's edge is dragged, a frame a column. The dashboards are the two
//! the budgets are set for, 7 and 20 cards, at 83 and 124 columns.
//!
//! Every frame is held to bounds in units that are the same on every
//! machine: the bytes it writes, the cards it lays out and the cards it
//! draws (a card drawn is a layout painted, compressed and sent: a frame's
//! time). After every frame:
//! - it writes no more than its budget ([`budget`]): 2 KB for a held
//!   tile's frame, 4 KB besides its pictures for any other, and 160 KB for
//!   each card a tile's new width draws (`frame-bytes`, `card-bytes`);
//! - it draws only cards whose layout it changed or that came into view
//!   (`a-frame-draws-only-what-changed-or-came-into-view`), and a held
//!   tile's frame none (`a-held-tile-frame-draws-nothing`);
//! - a held tile's frame lays out nothing, draws nothing and places one
//!   picture (`a-held-tile-frame-places-one-picture`);
//! - no card is drawn whose picture the terminal holds and whose layout
//!   did not change (`a-frame-draws-no-card-it-holds`), and none that has
//!   no row in view (`a-frame-draws-only-cards-in-view`): a frame's work
//!   does not grow with the page below the view;
//! - a tile that lands changes the layout of no card outside the lines it
//!   left and joined, and a tile's new width of none outside its line
//!   (`a-move-changes-only-its-lines`, `a-new-width-changes-only-its-
//!   line`): the layout does not force more to be drawn;
//! - a grid within each form's narrowest width lays out
//!   (`the-grid-lays-out`);
//! - the process holds no more memory than it did after the first frame,
//!   but for a fixed allowance, however many frames (`memory-held`).
//!
//! Time is not measured by a clock, which under tear is not the machine's
//! and on a shared runner fails by chance; bytes and cards stand for it.
//! Memory is the process's resident and swapped pages, on Linux only.

use std::io::Write as _;
use std::sync::mpsc::{Receiver, Sender};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World, g};
use tiles_engine::{Moment, Scene};
use tiles_intent::Intent;
use tiles_mcp::board::{self, Ask};
use tiles_mcp::card::{Call, EnginePainter, Heading, Look, PANE_MARGIN, Painter as _, Tile};
use tiles_term::{kitty, pane};

use crate::bounds::{OnThread, held_kib};

/// The host's name in the test.
const HOST: &str = "pane";
/// The cards the dashboards are made of.
const FIXTURE: &str = include_str!("../../../fixtures/pane/dashboard.json");
/// One cell in device pixels, and device pixels to a CSS pixel: the
/// terminal the budgets were measured on.
const CELL: (u16, u16) = (16, 34);
const SCALE: f32 = 2.0;
/// The window's rows at the start, and the fewest and the most it takes.
const ROWS: u16 = 45;
const ROWS_RANGE: (u16, u16) = (20, 60);
/// The widths a dashboard starts at, and the narrowest and the widest the
/// window is dragged to.
const WIDTHS: [u16; 2] = [83, 124];
const COLS_RANGE: (u16, u16) = (60, 160);
/// The dashboards: how many cards.
const CARDS: [usize; 2] = [7, 20];
/// The first image id, two to a card: a card drawn again takes the other,
/// and its old picture goes once the new one is placed.
const FIRST_ID: u32 = 7_000_000;
/// The placement of a card on its page, and of a held tile above the rest.
const PLACEMENT: u32 = 1;
const HELD: u32 = 2;
const Z_CARD: i32 = 1;
const Z_HELD: i32 = 3;

/// What a frame may write, in bytes: the budgets a drag is to be built
/// to, the same for each dashboard and width, since a frame's cost may
/// grow with the cards in view and never with the cards on the dashboard.
mod budget {
    /// A held tile's frame: one picture placed, no pixels.
    pub const HELD: usize = 2 * 1024;
    /// What any other frame writes besides its pictures: the tiles that
    /// make way, a drop, a scroll, each placed again with no pixels.
    pub const PLACED: usize = 4 * 1024;
    /// Each card a tile's new width draws, sharp again at the new size.
    /// 128 KB until ADR-256's glow under a named line, which makes the
    /// fixture's line card about a fifth larger (150 KB at 80 columns,
    /// where it wrote 125 KB).
    pub const CARD: usize = 160 * 1024;
    /// PLACEHOLDER, until these frames have a budget of their own: each
    /// card any other frame draws, new to the view, at a window's new
    /// width or after a tile landed. The widest card wrote 183 KB when
    /// this model was written, at 156 columns: such a frame may not get
    /// much worse.
    pub const PLACEHOLDER_CARD: usize = 256 * 1024;
}

/// A known fault, masked: a card drawn again at a tile's new width writes
/// more than [`budget::CARD`] once it is [`WIDE`] columns wide or wider
/// (the fixture's line chart, its named line glowing, wrote 169 KB at 88
/// columns, and a card 120 columns wide 191 KB). The trial ends there;
/// `--masks run` shows it. A narrower card over the budget is not this
/// fault, and fails.
const WIDE_CARD_OVER_BUDGET: &str = "a-wide-card-drawn-again-is-over-its-budget";
/// The columns from which a card is wide: under it every card of the
/// fixture is within [`budget::CARD`], the largest 160,892 bytes at 83.
const WIDE: u16 = 84;

/// KiB the process may hold more than it did after the first frame: one
/// frame's pixels and their compressed copy while it is drawn, and what
/// the allocator keeps of them after. Sessions here grew by 9 MiB at most.
const HELD_KIB: u64 = 32 * 1024;

/// The grid as data: the dashboard's lines, top to bottom, each card as
/// its number and its width in columns.
type Lines = Vec<Vec<(usize, u16)>>;

/// One step.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PaneAction {
    /// The pane opens: `WIDTHS[width]` columns, `CARDS[cards]` cards.
    Start { width: usize, cards: usize },
    /// The window takes this size at once.
    Resize { rows: u16, cols: u16 },
    /// The window is dragged `rows` and `cols` from its size, a row and
    /// two columns a frame.
    Drag { rows: i16, cols: i16 },
    /// The page scrolls `by` rows, down when positive.
    Wheel { by: i16 },
    /// Chart `tile` (counted among the charts) is held for `reports`
    /// pointer reports, then lands at `slot` of chart row `row`, or in a
    /// row of its own after it when `alone`.
    Move {
        tile: usize,
        reports: u16,
        row: usize,
        slot: usize,
        alone: bool,
    },
    /// The right edge of chart `tile` is dragged `by` columns, a frame a
    /// column: its neighbour gives or takes them.
    Size { tile: usize, by: i16 },
}

/// A frame's kind, which names its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Every card in view, from nothing or at a new width.
    Whole,
    /// A scroll.
    Wheel,
    /// A held tile following the pointer.
    Held,
    /// A tile landing.
    Landing,
    /// A tile's new width.
    Size,
}

/// What one frame did.
#[derive(Clone, Debug, Default)]
struct Work {
    /// Cards handed to the layout.
    laid: usize,
    /// Cards whose layout changed.
    changed: Vec<usize>,
    /// Cards drawn, those among them the terminal held unchanged, and
    /// those with no row in view.
    drawn: usize,
    held: usize,
    unseen: usize,
    /// Pictures placed with no pixels.
    placed: usize,
    /// Bytes written, those of them that sent pictures, the most one
    /// picture took, and the most one took of a card under [`WIDE`] columns.
    bytes: usize,
    pixels: usize,
    largest: usize,
    narrow: usize,
    /// Cards drawn that were on the screen and whose layout the frame did
    /// not change.
    idle: usize,
}

/// Where a card's picture stands on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct On {
    row: u16,
    col: u16,
    /// The picture's rows shown: from this pixel, this many.
    top: u32,
    height: u32,
}

/// One card, or the heading, as the pane has it.
#[derive(Default)]
struct Slot {
    scene: Option<Scene>,
    /// Its top-left cell on the page, and the cells it covers.
    at: (u16, u16),
    cells: (u16, u16),
    /// The image the terminal holds of it, and that picture's pixels.
    id: u32,
    px: (u32, u32),
    /// The terminal holds the picture of `scene`.
    fresh: bool,
    on: Option<On>,
}

/// What a trial shows the test between steps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// The pane is open.
    pub open: bool,
    /// The window's rows and columns.
    pub size: (u16, u16),
    /// Cards, and the charts among them.
    pub cards: usize,
    pub charts: usize,
    /// The rows that hold charts, and the cards on each.
    pub rows: Vec<usize>,
    /// Rows of the page, and those above the view.
    pub page: u16,
    pub offset: u16,
    /// Frames made, cards drawn in them, and the most bytes one wrote.
    pub frames: u64,
    pub drawn: u64,
    pub most_bytes: usize,
}

/// The pane: the dashboard, its grid, and what the terminal holds.
struct Board {
    painter: EnginePainter,
    cards: Vec<Intent>,
    keys: Vec<String>,
    asks: Vec<Ask>,
    heading: Option<Heading>,
    size: (u16, u16),
    /// The arrangement: the dashboard's rows as asked for, each its cards
    /// by number. A tile that lands changes it; the window's width does
    /// not.
    rows: Vec<Vec<usize>>,
    /// The grid the layout reads, and the row each of its lines is of.
    lines: Lines,
    of: Vec<usize>,
    /// One for each card, then the heading's.
    slots: Vec<Slot>,
    offset: u16,
    /// What the process held after the first frame.
    held: Option<u64>,
    view: View,
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::fast(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}

/// The rows in view of a card `rows` tall whose first row is `top` on the
/// page, `offset` rows of which are above a view `view` rows tall: the
/// view row of its first, the rows cut from its top, and those shown.
fn shown(top: u16, rows: u16, offset: u16, view: u16) -> Option<(u16, u16, u16)> {
    let (top, foot) = (u32::from(top), u32::from(top) + u32::from(rows));
    let (first, last) = (u32::from(offset), u32::from(offset) + u32::from(view));
    let (from, to) = (top.max(first), foot.min(last));
    let at = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
    (from < to).then(|| (at(from - first), at(from - top), at(to - from)))
}

fn refused(what: &str, e: impl std::fmt::Display) -> Failure {
    Failure::assert("the-grid-lays-out", format!("{what}: {e}"))
}

impl Board {
    /// The dashboard of `CARDS[cards]` cards at `WIDTHS[width]` columns,
    /// not yet drawn: the fixture's scorecards on the first line, its
    /// charts in rows under them, repeated to make the count.
    fn new(width: usize, cards: usize) -> Result<Self, Failure> {
        let painter = EnginePainter::new().map_err(|e| refused("the engine", e))?;
        let fetch = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| {
            Err::<tiles_mcp::card::Fetched, String>("no source".into())
        };
        let call = Call::read(FIXTURE, &painter, &fetch).map_err(|e| refused("the fixture", e))?;
        let (cols, count) = (WIDTHS[width % WIDTHS.len()], CARDS[cards % CARDS.len()]);
        let (scores, charts): (Vec<&Intent>, Vec<&Intent>) =
            call.intents.iter().partition(|i| painter.scorecard(i));
        let on_top = if count > 8 { 4 } else { 3 };
        let rows: &[usize] = if count > 8 {
            &[1, 2, 1, 3, 2, 3, 4]
        } else {
            &[2, 2]
        };
        let mut made: Vec<Intent> = scores
            .iter()
            .cycle()
            .take(on_top)
            .copied()
            .cloned()
            .collect();
        made.extend(charts.iter().cycle().take(count - on_top).copied().cloned());
        let mut asked = vec![(0..on_top).collect::<Vec<usize>>()];
        let mut next = on_top;
        for n in rows {
            asked.push((next..next + n).collect());
            next += n;
        }
        let asks = made
            .iter()
            .map(|i| {
                Ok(Ask {
                    fit: painter
                        .fit(i, true)
                        .map_err(|e| refused("a card's widths", e))?,
                    scorecard: painter.scorecard(i),
                    table: painter.table(i),
                    trend: painter.trend(i),
                    tile: painter.tile(i),
                    alone: false,
                })
            })
            .collect::<Result<Vec<Ask>, Failure>>()?;
        let mut board = Self {
            painter,
            keys: (0..made.len()).map(|i| format!("card {i}")).collect(),
            slots: (0..=made.len()).map(|_| Slot::default()).collect(),
            view: View {
                open: true,
                cards: made.len(),
                charts: made.len() - on_top,
                ..View::default()
            },
            cards: made,
            asks,
            heading: call.heading,
            size: (ROWS, cols),
            rows: asked,
            lines: Vec::new(),
            of: Vec::new(),
            offset: 0,
            held: None,
        };
        board.reflow();
        Ok(board)
    }

    fn look(&self) -> Look {
        Look {
            term_cols: self.size.1,
            cell_px: (f32::from(CELL.0), f32::from(CELL.1)),
            scale: SCALE,
            ..Look::default()
        }
    }

    /// Columns the cards have: the window's less the pane's margins.
    fn room(&self) -> u16 {
        self.size.1.saturating_sub(2 * PANE_MARGIN).max(1)
    }

    /// Rows of the view: the window's less the status line.
    fn rows(&self) -> u16 {
        self.size.0.saturating_sub(1).max(1)
    }

    /// The lines the planner gives `asked`, rows of cards by number, at
    /// the window's width: the reflow. Each row is planned as a page of
    /// its own, since the pane's planner sets a page's cards by kind
    /// whatever rows they were asked in (ADR-204), and a row here is what
    /// a tile leaves and joins.
    fn plan(&self, asked: &[Vec<usize>]) -> Lines {
        let (look, room) = (self.look(), self.room());
        let mut lines = Lines::new();
        for row in asked {
            let asks: Vec<Ask> = row.iter().map(|c| self.asks[*c]).collect();
            let plan = board::plan_pane(&[asks], &look, room);
            lines.extend(
                plan.rows
                    .into_iter()
                    .map(|line| line.into_iter().map(|(i, cols)| (row[i], cols)).collect()),
            );
        }
        lines
    }

    /// The whole arrangement planned for the window's width.
    fn reflow(&mut self) {
        self.lines = self.plan(&self.rows);
        let row_of = |line: &Vec<(usize, u16)>| {
            let first = line.first().map(|(c, _)| *c);
            let holds = |row: &Vec<usize>| first.is_some_and(|c| row.contains(&c));
            self.rows.iter().position(holds).unwrap_or(0)
        };
        self.of = self.lines.iter().map(row_of).collect();
    }

    /// The line that holds `card`, and where on it.
    fn place_of(&self, card: usize) -> Option<(usize, usize)> {
        self.lines.iter().enumerate().find_map(|(l, line)| {
            let at = line.iter().position(|(c, _)| *c == card)?;
            Some((l, at))
        })
    }

    /// The rows that hold no scorecard: where a chart may land.
    fn chart_rows(&self) -> Vec<usize> {
        let charts = |row: &&Vec<usize>| row.iter().all(|c| !self.asks[*c].scorecard);
        let rows = self.rows.iter().enumerate();
        rows.filter(|(_, r)| charts(r)).map(|(i, _)| i).collect()
    }

    /// Lays the grid out, as the pane does, and takes each card's layout
    /// and place: the cards whose layout changed go into `work`.
    fn lay(&mut self, work: &mut Work) -> Result<(), Failure> {
        let look = self.look();
        let rows: Vec<Vec<Tile<'_>>> = self
            .lines
            .iter()
            .map(|line| {
                line.iter()
                    .map(|(c, cols)| Tile {
                        intent: &self.cards[*c],
                        cols: *cols,
                        key: &self.keys[*c],
                    })
                    .collect()
            })
            .collect();
        // No view: the page keeps its plots' rows whatever the window's
        // (the pane's fit to its height, ADR-204, is not a frame's work).
        let laid = self
            .painter
            .lay_out_pane(&rows, self.heading.as_ref(), &look, None)
            .map_err(|e| refused(&format!("{:?} at {} columns", self.lines, self.size.1), e))?;
        let order = self.heading.iter().map(|_| self.cards.len());
        let order: Vec<usize> = order
            .chain(self.lines.iter().flatten().map(|(c, _)| *c))
            .collect();
        work.laid += self.cards.len();
        for (card, i) in laid.cards.into_iter().zip(order) {
            let slot = &mut self.slots[i];
            if slot.scene.as_ref() != Some(&card.scene) {
                work.changed.push(i);
                slot.fresh = false;
                slot.scene = Some(card.scene);
            }
            slot.at = (card.at.0.saturating_add(PANE_MARGIN), card.at.1);
            slot.cells = card.cells;
        }
        self.view.page = self
            .slots
            .iter()
            .map(|s| s.at.1 + s.cells.1)
            .max()
            .unwrap_or(0);
        self.clamp();
        Ok(())
    }

    /// Keeps the view on the page.
    fn clamp(&mut self) {
        let most = self.view.page.saturating_sub(self.rows());
        self.offset = self.offset.min(most);
    }

    /// Slot `i`'s picture, painted, compressed and sent as its other
    /// image; the bytes that free the one it replaces.
    fn draw(&mut self, i: usize, out: &mut Vec<u8>, work: &mut Work) -> Result<Vec<u8>, Failure> {
        let view = self.rows();
        let slot = &mut self.slots[i];
        let Some(scene) = &slot.scene else {
            return Ok(Vec::new());
        };
        work.drawn += 1;
        work.held += usize::from(slot.fresh);
        work.idle += usize::from(slot.on.is_some() && !work.changed.contains(&i));
        work.unseen += usize::from(shown(slot.at.1, slot.cells.1, self.offset, view).is_none());
        let frame = self
            .painter
            .engine()
            .frame_at(scene, SCALE, Moment::FINAL)
            .map_err(|e| refused("a card's picture", e))?;
        let width = u32::try_from(frame.width).unwrap_or(0);
        let height = u32::try_from(frame.height).unwrap_or(0);
        let old = slot.id;
        let first = FIRST_ID + 2 * u32::try_from(i).unwrap_or(0);
        slot.id = if old == first { first + 1 } else { first };
        slot.px = (width, height);
        slot.fresh = true;
        slot.on = None;
        let sent = kitty::transmit_rgba_zlib(slot.id, width, height, &zlib(&frame.rgba));
        work.pixels += sent.len();
        work.largest = work.largest.max(sent.len());
        if slot.cells.0 < WIDE {
            work.narrow = work.narrow.max(sent.len());
        }
        out.extend(sent);
        Ok(if old == 0 {
            Vec::new()
        } else {
            kitty::delete(old)
        })
    }

    /// One frame of the grid as it stands: each card in view drawn if the
    /// terminal does not hold its picture, placed if its place changed,
    /// and taken off the screen once out of view. Nothing is written when
    /// nothing changed.
    fn redraw(&mut self, kind: Kind, mut work: Work, mut out: Vec<u8>) -> Result<Work, Failure> {
        let view = self.rows();
        let mut freed = Vec::new();
        for i in 0..self.slots.len() {
            let slot = &mut self.slots[i];
            let seen = shown(slot.at.1, slot.cells.1, self.offset, view);
            let Some((row, skip, rows)) = seen else {
                if slot.on.take().is_some() {
                    out.extend(kitty::delete_placement(slot.id, PLACEMENT));
                }
                continue;
            };
            if !slot.fresh {
                freed.extend(self.draw(i, &mut out, &mut work)?);
            }
            let slot = &mut self.slots[i];
            let top = u32::from(skip) * u32::from(CELL.1);
            let on = On {
                row,
                col: slot.at.0,
                top,
                height: (u32::from(rows) * u32::from(CELL.1)).min(slot.px.1.saturating_sub(top)),
            };
            if slot.on != Some(on) && on.height > 0 {
                out.extend(pane::move_to(on.row, on.col).as_bytes());
                out.extend(kitty::place_rect(
                    slot.id,
                    kitty::Placement {
                        placement: PLACEMENT,
                        x_px: 0,
                        y_px: 0,
                        z: Z_CARD,
                    },
                    kitty::Crop {
                        x: 0,
                        y: on.top,
                        w: slot.px.0,
                        h: on.height,
                    },
                ));
                slot.on = Some(on);
                work.placed += 1;
            }
        }
        if !freed.is_empty() {
            // kitty frees with an image every other that has no placement.
            for slot in self.slots.iter_mut().filter(|s| s.on.is_none()) {
                slot.fresh = false;
            }
            out.extend(freed);
        }
        self.write(kind, &out, work)
    }

    /// Ends a frame of `body` and holds it to its bounds.
    fn write(&mut self, kind: Kind, body: &[u8], mut work: Work) -> Result<Work, Failure> {
        if !body.is_empty() {
            work.bytes = pane::BEGIN_UPDATE.len() + body.len() + pane::END_UPDATE.len();
        }
        self.view.frames += 1;
        self.view.drawn += u64::try_from(work.drawn).unwrap_or(0);
        self.view.most_bytes = self.view.most_bytes.max(work.bytes);
        self.facts(kind, &work)?;
        Ok(work)
    }

    /// The facts of every frame.
    fn facts(&self, kind: Kind, work: &Work) -> Result<(), Failure> {
        let at = format!("{} cards at {:?}", self.view.cards, self.size);
        if kind == Kind::Held && work.drawn > 0 {
            return Err(Failure::assert(
                "a-held-tile-frame-draws-nothing",
                format!("it drew {} cards, {at}", work.drawn),
            ));
        }
        if work.idle > 0 {
            return Err(Failure::assert(
                "a-frame-draws-only-what-changed-or-came-into-view",
                format!(
                    "a {kind:?} frame drew {} cards that were on the screen and that it did \
                     not change, {at}",
                    work.idle
                ),
            ));
        }
        let (plain, most) = (work.bytes.saturating_sub(work.pixels), budget::PLACED);
        let most = if kind == Kind::Held {
            budget::HELD
        } else {
            most
        };
        if plain > most {
            return Err(Failure::assert(
                "frame-bytes",
                format!(
                    "a {kind:?} frame wrote {plain} bytes besides its pictures, {at}: over {most}"
                ),
            ));
        }
        let most = if kind == Kind::Size {
            budget::CARD
        } else {
            budget::PLACEHOLDER_CARD
        };
        // The known fault is a wide card's: the cards under that width are
        // held to the budget.
        let wide_alone = work.narrow <= most && work.largest <= budget::PLACEHOLDER_CARD;
        if kind == Kind::Size && work.largest > most && wide_alone {
            return Err(Failure::known_bug(WIDE_CARD_OVER_BUDGET));
        }
        if work.largest > most {
            return Err(Failure::assert(
                "card-bytes",
                format!(
                    "a {kind:?} frame wrote {} bytes for one card, {at}: over {most}",
                    work.largest
                ),
            ));
        }
        if work.held > 0 {
            return Err(Failure::assert(
                "a-frame-draws-no-card-it-holds",
                format!(
                    "a {kind:?} frame drew {} cards the terminal held, {at}",
                    work.held
                ),
            ));
        }
        if work.unseen > 0 {
            return Err(Failure::assert(
                "a-frame-draws-only-cards-in-view",
                format!(
                    "a {kind:?} frame drew {} cards with no row in view, {at}",
                    work.unseen
                ),
            ));
        }
        if kind == Kind::Held && (work.laid > 0 || work.placed > 1) {
            return Err(Failure::assert(
                "a-held-tile-frame-places-one-picture",
                format!(
                    "it laid out {} cards and placed {}, {at}",
                    work.laid, work.placed
                ),
            ));
        }
        let (Some(began), Some(now)) = (self.held, held_kib()) else {
            return Ok(());
        };
        let more = now.saturating_sub(began);
        if more > HELD_KIB {
            return Err(Failure::assert(
                "memory-held",
                format!(
                    "the process holds {more} KiB more than after the first frame, after {} \
                     frames: over {HELD_KIB}",
                    self.view.frames
                ),
            ));
        }
        Ok(())
    }

    /// A frame of the grid laid out again.
    fn frame(&mut self, kind: Kind) -> Result<Work, Failure> {
        let mut work = Work::default();
        self.lay(&mut work)?;
        self.redraw(kind, work, Vec::new())
    }

    /// The window at `rows` by `cols`: the planner's lines for the new
    /// width, and every card in view at its new one.
    fn resize(&mut self, rows: u16, cols: u16) -> Result<(), Failure> {
        let size = (
            rows.clamp(ROWS_RANGE.0, ROWS_RANGE.1),
            cols.clamp(COLS_RANGE.0, COLS_RANGE.1),
        );
        if size.1 != self.size.1 {
            self.size = size;
            self.reflow();
            self.frame(Kind::Whole)?;
        } else if size != self.size {
            // Rows alone: the layout is the same, and the view is not.
            self.size = size;
            self.clamp();
            self.redraw(Kind::Wheel, Work::default(), Vec::new())?;
        }
        Ok(())
    }

    /// Chart `tile`'s number among the cards.
    fn chart(&self, tile: usize) -> usize {
        let scores = self.view.cards - self.view.charts;
        scores + tile % self.view.charts.max(1)
    }

    /// A tile held for `reports` pointer reports, then landing.
    fn hold(
        &mut self,
        card: usize,
        reports: u16,
        (row, slot, alone): (usize, usize, bool),
    ) -> Result<(), Failure> {
        let (id, px) = (self.slots[card].id, self.slots[card].px);
        if self.slots[card].on.is_some() {
            for report in 0..reports {
                // The tile follows the pointer to the pixel.
                let (row, col) = (report % self.rows(), (report * 3) % self.size.1);
                let mut out = pane::move_to(row, col).into_bytes();
                out.extend(kitty::place_rect(
                    id,
                    kitty::Placement {
                        placement: HELD,
                        x_px: (report * 5) % CELL.0,
                        y_px: (report * 7) % CELL.1,
                        z: Z_HELD,
                    },
                    kitty::Crop {
                        x: 0,
                        y: 0,
                        w: px.0,
                        h: px.1,
                    },
                ));
                let work = Work {
                    placed: 1,
                    ..Work::default()
                };
                self.write(Kind::Held, &out, work)?;
            }
        }
        let rows = self.chart_rows();
        let from = self.rows.iter().position(|r| r.contains(&card));
        let (Some(from), false) = (from, rows.is_empty()) else {
            return Ok(());
        };
        let to = rows[row % rows.len()];
        let before: Vec<usize> = self.rows[from]
            .iter()
            .chain(&self.rows[to])
            .copied()
            .collect();
        // The arrangement with the tile where it landed: each row with its
        // lines as they are, or none for a row the tile left or joined.
        let lines_of = |r: usize| {
            let lines = self.lines.iter().zip(&self.of);
            lines
                .filter(|(_, of)| **of == r)
                .map(|(l, _)| l.clone())
                .collect::<Lines>()
        };
        let mut grid: Vec<(Vec<usize>, Option<Lines>)> = (0..self.rows.len())
            .map(|r| (self.rows[r].clone(), Some(lines_of(r))))
            .collect();
        grid[from].0.retain(|c| *c != card);
        grid[from].1 = None;
        if alone {
            grid.insert(to + 1, (vec![card], None));
        } else {
            let slot = slot % (grid[to].0.len() + 1);
            grid[to].0.insert(slot, card);
            grid[to].1 = None;
        }
        grid.retain(|(cards, _)| !cards.is_empty());
        // Each row the tile left or joined is planned for the window again.
        (self.rows, self.lines, self.of) = (Vec::new(), Lines::new(), Vec::new());
        for (r, (cards, lines)) in grid.into_iter().enumerate() {
            let lines = lines.unwrap_or_else(|| self.plan(std::slice::from_ref(&cards)));
            self.of.extend(lines.iter().map(|_| r));
            self.lines.extend(lines);
            self.rows.push(cards);
        }
        let out = if self.slots[card].on.is_some() && reports > 0 {
            kitty::delete_placement(id, HELD)
        } else {
            Vec::new()
        };
        let mut work = Work::default();
        self.lay(&mut work)?;
        let stray: Vec<usize> = work
            .changed
            .iter()
            .copied()
            .filter(|c| !before.contains(c) && *c != card && *c < self.cards.len())
            .collect();
        if !stray.is_empty() {
            return Err(Failure::assert(
                "a-move-changes-only-its-lines",
                format!("card {card} landed, and cards {stray:?} of other lines changed"),
            ));
        }
        self.redraw(Kind::Landing, work, out)?;
        Ok(())
    }

    /// A tile's right edge dragged `by` columns, a frame a column.
    fn widen(&mut self, card: usize, by: i16) -> Result<(), Failure> {
        for _ in 0..by.unsigned_abs() {
            let Some((l, at)) = self.place_of(card) else {
                return Ok(());
            };
            let line = &self.lines[l];
            let beside = if at + 1 < line.len() {
                at + 1
            } else {
                at.wrapping_sub(1)
            };
            let Some(&(other, theirs)) = line.get(beside) else {
                return Ok(());
            };
            // The edge between the two moves a column: one gives it, and
            // no card goes under its form's narrowest.
            let (from, to) = if (by > 0) == (beside > at) {
                (other, card)
            } else {
                (card, other)
            };
            let width = if from == card { line[at].1 } else { theirs };
            if width <= self.asks[from].fit.min {
                return Ok(());
            }
            for (c, cols) in &mut self.lines[l] {
                if *c == from {
                    *cols -= 1;
                } else if *c == to {
                    *cols += 1;
                }
            }
            let on_line: Vec<usize> = self.lines[l].iter().map(|(c, _)| *c).collect();
            let mut work = Work::default();
            self.lay(&mut work)?;
            let stray: Vec<usize> = work
                .changed
                .iter()
                .copied()
                .filter(|c| !on_line.contains(c) && *c < self.cards.len())
                .collect();
            if !stray.is_empty() {
                return Err(Failure::assert(
                    "a-new-width-changes-only-its-line",
                    format!(
                        "card {card} took a column, and cards {stray:?} of other lines changed"
                    ),
                ));
            }
            self.redraw(Kind::Size, work, Vec::new())?;
        }
        Ok(())
    }

    fn act(&mut self, action: PaneAction) -> Result<(), Failure> {
        match action {
            PaneAction::Start { .. } => {
                self.frame(Kind::Whole)?;
                self.held = held_kib();
            }
            PaneAction::Resize { rows, cols } => self.resize(rows, cols)?,
            PaneAction::Drag { rows, cols } => {
                let to = (
                    self.size.0.saturating_add_signed(rows),
                    self.size.1.saturating_add_signed(cols),
                );
                let to = (
                    to.0.clamp(ROWS_RANGE.0, ROWS_RANGE.1),
                    to.1.clamp(COLS_RANGE.0, COLS_RANGE.1),
                );
                while self.size != to {
                    let (r, c) = self.size;
                    self.resize(toward(r, to.0, 1), toward(c, to.1, 2))?;
                }
            }
            PaneAction::Wheel { by } => {
                let most = self.view.page.saturating_sub(self.rows());
                let next = self.offset.saturating_add_signed(by).min(most);
                if next != self.offset {
                    self.offset = next;
                    self.redraw(Kind::Wheel, Work::default(), Vec::new())?;
                }
            }
            PaneAction::Move {
                tile,
                reports,
                row,
                slot,
                alone,
            } => {
                self.hold(self.chart(tile), reports, (row, slot, alone))?;
            }
            PaneAction::Size { tile, by } => self.widen(self.chart(tile), by)?,
        }
        self.view.size = self.size;
        self.view.offset = self.offset;
        let rows = self.chart_rows();
        self.view.rows = rows.iter().map(|r| self.rows[*r].len()).collect();
        Ok(())
    }
}

/// `from`, at most `by` nearer `to`.
fn toward(from: u16, to: u16, by: u16) -> u16 {
    if from < to {
        from.saturating_add(by).min(to)
    } else {
        from.saturating_sub(by).max(to)
    }
}

/// A trial's pane on its own thread: the engine is not `Send`.
pub type Trial = OnThread<PaneAction, View>;

/// The pane's thread: nothing until the trial starts, then each step.
fn serve(actions: &Receiver<PaneAction>, replies: &Sender<Result<View, Failure>>) {
    let mut board: Option<Board> = None;
    for action in actions {
        let reply = match (&mut board, action) {
            (None, PaneAction::Start { width, cards }) => Board::new(width, cards).and_then(|b| {
                let b = board.insert(b);
                b.act(action).map(|()| b.view.clone())
            }),
            (None, _) => Err(Failure::assert("start", "a step before the pane opened")),
            (Some(b), action) => b.act(action).map(|()| b.view.clone()),
        };
        if replies.send(reply).is_err() {
            return;
        }
    }
}

/// The pane, opened fresh for each trial.
pub struct PaneHost;

impl Host for PaneHost {
    type App = Trial;
    type Action = PaneAction;
    type Reply = ();
    type Snap = Value;

    fn open(&self, _ctx: &HostCtx) -> Result<Trial, Failure> {
        OnThread::start(View::default(), |actions, replies| {
            serve(&actions, &replies);
        })
    }

    fn act(&self, app: &mut Trial, action: PaneAction, _ctx: &HostCtx) -> Result<(), Failure> {
        app.step(action)
    }

    fn observe(&self, app: &Trial, _ctx: &HostCtx) -> Option<Value> {
        let v = &app.view;
        Some(json!({
            "size": v.size,
            "cards": v.cards,
            "chartRows": v.rows,
            "page": v.page,
            "offset": v.offset,
            "frames": v.frames,
            "drawn": v.drawn,
            "mostBytes": v.most_bytes,
        }))
    }
}

/// The test.
pub struct PaneTest;

/// A choice of `kind` with `fields`.
fn choice<const N: usize>(
    kind: &'static str,
    fields: [(&'static str, tear_host::GenDesc); N],
) -> Choice<PaneAction> {
    let fields = std::iter::once(("kind", g::constant(kind))).chain(fields);
    Choice::generated(kind, g::object(fields))
}

impl Test for PaneTest {
    type State = ();
    type Action = PaneAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "pane-frames".to_owned(),
            description: Some(
                "what a dashboard in the pane lays out, draws and writes for each frame".to_owned(),
            ),
            max_steps: Some(24),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            concurrency: None,
            allow_pending: None,
            processes: None,
            cover: None,
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, PaneHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<PaneAction>> {
        let view = &w.app::<Trial>(HOST).view;
        if !view.open {
            return vec![choice(
                "start",
                [("width", g::int(0, 1)), ("cards", g::int(0, 1))],
            )];
        }
        let tile = || ("tile", g::int(0, 15));
        let mut out = vec![
            choice(
                "resize",
                [
                    (
                        "rows",
                        g::int(i64::from(ROWS_RANGE.0), i64::from(ROWS_RANGE.1)),
                    ),
                    (
                        "cols",
                        g::int(i64::from(COLS_RANGE.0), i64::from(COLS_RANGE.1)),
                    ),
                ],
            ),
            choice("drag", [("rows", g::int(-6, 6)), ("cols", g::int(-6, 6))]).weight(2),
            choice(
                "move",
                [
                    tile(),
                    ("reports", g::int(0, 24)),
                    ("row", g::int(0, 7)),
                    ("slot", g::int(0, 3)),
                    (
                        "alone",
                        g::frequency([(3, g::constant(false)), (1, g::constant(true))]),
                    ),
                ],
            )
            .weight(4),
            choice("size", [tile(), ("by", g::int(-8, 8))]).weight(4),
        ];
        if view.page > view.size.0 {
            out.push(choice("wheel", [("by", g::int(-12, 12))]).weight(4));
        }
        out
    }

    fn act(&self, w: &mut World<'_, ()>, action: PaneAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }
}
