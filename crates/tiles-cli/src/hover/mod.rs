//! Cards in the conversation that answer the pointer (ADR-173): a hover
//! readout over the mark under the pointer, and a legend entry that hides
//! or shows its series with a click.
//!
//! `tiles run` turns this on only where the harness already has the mouse
//! on and the wrapper draws on the placeholder route: Codex and `OpenCode`
//! in kitty and Ghostty, with no multiplexer between ([`wanted`]). The
//! wrapper never turns the mouse on or changes what the harness asked for;
//! it watches the reports the terminal sends the harness
//! ([`tiles_term::pointer`]), passes every one on, and keeps back only a
//! left press on a legend entry with its drag and release. Only cards
//! whose rows the model typed answer; a card drawn from Omni or a
//! warehouse keeps its rows in the chart server's memory (ADR-027) and
//! stays a still picture, as every card does where this is off.
//! `TILES_HOVER=off` turns it off.
//!
//! The parts are shared, so a surface with its own input path, such as the
//! invisible screen, can call them too: [`card`] lays a card out again and
//! answers for a cell, [`series`] hides a series, and the painter places
//! the readout ([`crate::wrap::paint::Painter::place_over`]).
//!
//! [`Hover`] runs on the wrapper's paint loop; the drawing happens on a
//! thread of its own ([`Worker`]), so no harness frame waits for it.

pub mod card;
pub mod series;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tiles_term::detect::{Detected, Route, Terminal};
use tiles_term::pointer::{Kind, Report, Watch};

use crate::harness::Harness;
use crate::wrap::paint::{Painter, Pictures, Standing};
use card::{Card, Piece, Target};

/// Whether `tiles run` lets cards answer the pointer for `harness` in the
/// terminal `detected` names: Codex or `OpenCode`, which turn the mouse on
/// themselves, drawn by the wrapper on the placeholder route in kitty or
/// Ghostty with no multiplexer between, unless `TILES_HOVER=off`.
#[must_use]
pub fn wanted(harness: Harness, detected: &Detected, env: &dyn Fn(&str) -> Option<String>) -> bool {
    off_because(harness, detected, env).is_none()
}

/// Why cards stay still pictures for `harness` in the terminal `detected`
/// names, in a few words for the session's trace; `None` when they answer
/// the pointer ([`wanted`]).
#[must_use]
pub fn off_because(
    harness: Harness,
    detected: &Detected,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if env("TILES_HOVER").is_some_and(|v| v.trim().eq_ignore_ascii_case("off")) {
        Some("TILES_HOVER=off".to_string())
    } else if !matches!(harness, Harness::Codex | Harness::OpenCode) {
        Some(format!("{} does not turn the mouse on", harness.name()))
    } else if !matches!(detected.terminal, Terminal::Kitty | Terminal::Ghostty) {
        Some("the terminal was not found to be kitty or Ghostty".to_string())
    } else if let Some(m) = detected.multiplexer {
        Some(format!("the session runs inside {}", m.name()))
    } else if detected.route != Route::KittyPlaceholders {
        Some("cards answer only on the kitty-placeholders route".to_string())
    } else {
        None
    }
}

/// What the key thread needs to know to keep a press back: whether the
/// harness reads SGR reports, and the screen cells of every legend entry,
/// each as rows and columns, ends not included.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    /// The harness asked for mouse reports in the SGR encoding.
    pub mouse: bool,
    /// The legend entries' cells on screen.
    pub legend: Vec<(Range<u16>, Range<u16>)>,
}

impl Targets {
    fn holds(&self, row: u16, col: u16) -> bool {
        self.mouse
            && self
                .legend
                .iter()
                .any(|(r, c)| r.contains(&row) && c.contains(&col))
    }
}

/// [`Targets`] shared between the key thread and the paint loop.
pub type Shared = Arc<Mutex<Targets>>;

/// What the key thread tells the paint loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    /// The pointer moved onto cell (`row`, `col`) with no button held, at
    /// `at`, when its report was read.
    Moved {
        /// Screen row from 0.
        row: u16,
        /// Screen column from 0.
        col: u16,
        /// When the report was read.
        at: Instant,
    },
    /// A left press on a legend entry at cell (`row`, `col`), kept from the
    /// harness.
    Legend {
        /// Screen row from 0.
        row: u16,
        /// Screen column from 0.
        col: u16,
        /// When the report was read.
        at: Instant,
    },
}

/// The key thread's side: the person's keys in, the bytes for the harness
/// out, with the pointer reports the paint loop needs told to it.
#[derive(Debug, Default)]
pub struct Keys {
    watch: Watch,
    /// A left press kept from the harness: its drag and release are kept
    /// too.
    held: bool,
    /// The cell of the last motion told.
    last: Option<(u16, u16)>,
}

impl Keys {
    /// One read of the person's input: the bytes for the harness, and what
    /// to tell the paint loop, given `targets` as they stand.
    pub fn read(
        &mut self,
        bytes: &[u8],
        targets: &Targets,
        at: Instant,
    ) -> (Vec<u8>, Vec<Pointer>) {
        let reports = self.watch.feed(bytes);
        if reports.is_empty() {
            return (bytes.to_vec(), Vec::new());
        }
        let mut told = Vec::new();
        let mut kept = Vec::new();
        for r in &reports {
            if self.kept(r, targets, at, &mut told) {
                kept.push(r.end);
            }
        }
        let out = tiles_term::pointer::pass(bytes, &reports, |r| kept.contains(&r.end));
        (out, told)
    }

    /// Whether report `r` is kept from the harness, telling the paint loop
    /// what it needs of it.
    fn kept(
        &mut self,
        r: &Report,
        targets: &Targets,
        at: Instant,
        told: &mut Vec<Pointer>,
    ) -> bool {
        let whole = r.start.is_some();
        if self.held {
            if matches!(r.kind, Kind::Release(_)) {
                self.held = false;
            }
            return whole;
        }
        match r.kind {
            Kind::Press(0) if whole && !r.modified && targets.holds(r.row, r.col) => {
                self.held = true;
                told.push(Pointer::Legend {
                    row: r.row,
                    col: r.col,
                    at,
                });
                true
            }
            Kind::Move(None) => {
                if self.last != Some((r.row, r.col)) {
                    self.last = Some((r.row, r.col));
                    told.push(Pointer::Moved {
                        row: r.row,
                        col: r.col,
                        at,
                    });
                }
                false
            }
            _ => false,
        }
    }
}

/// What the paint loop asks the drawing thread.
#[derive(Debug, Clone)]
enum Ask {
    /// Lay card `id` out again.
    Build(String),
    /// The readout for card `id`'s cell (`col`, `row`), asked as `seq`.
    Readout {
        id: String,
        col: u16,
        row: u16,
        seq: u64,
        at: Instant,
    },
    /// Toggle the legend entry under card `id`'s cell (`col`, `row`).
    Toggle {
        id: String,
        col: u16,
        row: u16,
        at: Instant,
    },
    /// Forget card `id`: it was drawn again in another theme.
    Forget(String),
}

/// What the drawing thread answers.
#[derive(Debug, Clone)]
pub enum Done {
    /// Card `id` laid out: its cells, one cell in its picture's pixels, and
    /// its legend entries' cells; `None` when it stays a still picture.
    Built {
        /// The card.
        id: String,
        /// Its layout, or none.
        card: Option<Built>,
    },
    /// The readout asked as `seq`: the mark under the cell and its
    /// pictures, or none.
    Readout {
        /// The card.
        id: String,
        /// The ask it answers.
        seq: u64,
        /// The mark and its pictures.
        shown: Option<(Target, Arc<[Piece; 2]>)>,
        /// When the pointer's report was read.
        at: Instant,
    },
    /// Card `id`'s picture with a series hidden or shown again and its
    /// legend entries' cells, or why not.
    Toggled {
        /// The card.
        id: String,
        /// The picture as PNG, and its legend entries' cells.
        png: Result<(Vec<u8>, LegendCells), String>,
        /// When the press was read.
        at: Instant,
    },
}

/// A toggled card not yet sent: its picture as PNG, its legend entries'
/// cells, and when its press was read.
type Unsent = (Vec<u8>, LegendCells, Instant);

/// A card's legend entries' cells, each as its columns and rows from the
/// card's top left, ends not included.
pub type LegendCells = Vec<(Range<u16>, Range<u16>)>;

/// A card laid out on the drawing thread, as the paint loop needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Built {
    /// Its columns and rows.
    pub cells: (u16, u16),
    /// One cell in its picture's pixels.
    pub cell_px: (f64, f64),
    /// Its legend entries' cells, columns and rows from its top left.
    pub legend: LegendCells,
}

/// The drawing thread: lays cards out again and draws readouts and
/// toggled cards, from the card cache.
pub struct Worker {
    painter: tiles_mcp::card::EnginePainter,
    cache: tiles_mcp::cache::Cache,
    cards: HashMap<String, Card>,
    last: Option<(String, Target, Arc<[Piece; 2]>)>,
}

impl Worker {
    /// A drawing thread reading the cache at `cache_dir`, answering
    /// through `done`. `None` when the engine or the cache cannot be
    /// opened.
    fn start(
        cache_dir: &std::path::Path,
        done: impl Fn(Done) + Send + 'static,
    ) -> Option<mpsc::Sender<Ask>> {
        let cache = tiles_mcp::cache::Cache::open(cache_dir).ok()?;
        let (tx, rx) = mpsc::channel::<Ask>();
        std::thread::spawn(move || {
            let Ok(painter) = tiles_mcp::card::EnginePainter::new() else {
                return;
            };
            let mut worker = Worker {
                painter,
                cache,
                cards: HashMap::new(),
                last: None,
            };
            while let Ok(first) = rx.recv() {
                // Of the readouts asked meanwhile only the last is drawn.
                let mut asks = vec![first];
                asks.extend(rx.try_iter());
                let last_readout = asks.iter().rposition(|a| matches!(a, Ask::Readout { .. }));
                for (i, ask) in asks.into_iter().enumerate() {
                    if matches!(ask, Ask::Readout { .. }) && Some(i) != last_readout {
                        continue;
                    }
                    if let Some(answer) = worker.answer(ask) {
                        done(answer);
                    }
                }
            }
        });
        Some(tx)
    }

    fn answer(&mut self, ask: Ask) -> Option<Done> {
        match ask {
            Ask::Build(id) => {
                let card = self.build(&id);
                Some(Done::Built { id, card })
            }
            Ask::Forget(id) => {
                self.cards.remove(&id);
                if self.last.as_ref().is_some_and(|l| l.0 == id) {
                    self.last = None;
                }
                None
            }
            Ask::Readout {
                id,
                col,
                row,
                seq,
                at,
            } => {
                let shown = self.readout(&id, col, row);
                Some(Done::Readout { id, seq, shown, at })
            }
            Ask::Toggle { id, col, row, at } => {
                let png = self.toggle(&id, col, row);
                Some(Done::Toggled { id, png, at })
            }
        }
    }

    fn build(&mut self, id: &str) -> Option<Built> {
        let live = tiles_mcp::card::live(id, &self.painter, &self.cache).ok()?;
        let card = Card::new(self.painter.engine(), live);
        let built = Built {
            cells: card.cells(),
            cell_px: card.cell_px(),
            legend: card.legend_cells(),
        };
        self.cards.insert(id.to_string(), card);
        Some(built)
    }

    fn readout(&mut self, id: &str, col: u16, row: u16) -> Option<(Target, Arc<[Piece; 2]>)> {
        let card = self.cards.get(id)?;
        let target = card.target(col, row)?;
        if let Some((last_id, last, pieces)) = &self.last
            && last_id == id
            && *last == target
        {
            return Some((target, Arc::clone(pieces)));
        }
        let pieces: Arc<[Piece; 2]> =
            Arc::new(card.overlay(self.painter.engine(), target, col).ok()?);
        self.last = Some((id.to_string(), target, Arc::clone(&pieces)));
        Some((target, pieces))
    }

    fn toggle(&mut self, id: &str, col: u16, row: u16) -> Result<(Vec<u8>, LegendCells), String> {
        let card = self.cards.get_mut(id).ok_or("the card is not laid out")?;
        let (k, name) = card.legend_at(col, row).ok_or("no legend entry there")?;
        let png = card.toggle(&self.painter, k, &name)?;
        if self.last.as_ref().is_some_and(|l| l.0 == id) {
            self.last = None;
        }
        Ok((png, card.legend_cells()))
    }
}

/// A card as the paint loop knows it.
#[derive(Debug, Clone, PartialEq)]
enum Known {
    /// Being laid out.
    Asked,
    /// Laid out: it answers while its cells are the terminal's.
    Built(Built),
    /// A still picture: not laid out.
    Still,
}

/// The paint loop's side.
pub struct Hover {
    asks: Option<mpsc::Sender<Ask>>,
    shared: Shared,
    /// The terminal's cell in pixels, when it says.
    cell_px: Option<(u16, u16)>,
    known: HashMap<String, Known>,
    /// The pointer's cell, when it was last over a card that answers.
    pointer: Option<(u16, u16)>,
    /// The latest readout asked.
    seq: u64,
    /// The readout shown: its card and mark.
    shown: Option<(String, Target)>,
    /// The readout last drawn, kept to place again once a harness frame
    /// took it away while the pointer stayed on its mark.
    drawn: Option<(String, Target, Arc<[Piece; 2]>)>,
    /// The card and its cell the latest readout was asked for.
    cell: Option<(String, u16, u16)>,
    /// Each card's picture with a series hidden or shown again, not yet
    /// sent, its legend entries' cells, and when its press was read.
    unsent: HashMap<String, Unsent>,
    /// Whether lines are kept for `TILES_TRACE`.
    tracing: bool,
    /// Lines for `TILES_TRACE`.
    trace: Vec<String>,
}

impl Hover {
    /// The paint loop's side, its drawing thread reading the card cache at
    /// `cache_dir` and answering through `done`, sharing `shared` with the
    /// key thread. `cell_px` is the terminal's cell in pixels, when known:
    /// a card drawn for other cells stays still.
    pub fn new(
        cache_dir: &std::path::Path,
        shared: Shared,
        cell_px: Option<(u16, u16)>,
        done: impl Fn(Done) + Send + 'static,
    ) -> Self {
        Self {
            asks: Worker::start(cache_dir, done),
            shared,
            cell_px,
            known: HashMap::new(),
            pointer: None,
            seq: 0,
            shown: None,
            drawn: None,
            cell: None,
            unsent: HashMap::new(),
            tracing: false,
            trace: Vec::new(),
        }
    }

    /// Keeps lines for `TILES_TRACE`.
    #[must_use]
    pub fn with_trace(mut self) -> Self {
        self.tracing = true;
        self
    }

    /// The terminal's cell is now `cell_px` in pixels, after a resize: a
    /// card drawn for other cells stays still until they are the
    /// terminal's again.
    pub fn resize(&mut self, cell_px: Option<(u16, u16)>) {
        self.cell_px = cell_px;
    }

    fn note(&mut self, line: impl FnOnce() -> String) {
        if self.tracing {
            self.trace.push(line());
        }
    }

    /// Card `id`'s layout, while its cells are the terminal's.
    fn laid(&self, id: &str) -> Option<&Built> {
        let Some(Known::Built(b)) = self.known.get(id) else {
            return None;
        };
        let fits = self.cell_px.is_none_or(|(w, h)| {
            (b.cell_px.0 - f64::from(w)).abs() < 1.0 && (b.cell_px.1 - f64::from(h)).abs() < 1.0
        });
        fits.then_some(b)
    }

    /// The trace lines kept since the last call.
    pub fn take_trace(&mut self) -> Vec<String> {
        std::mem::take(&mut self.trace)
    }

    fn ask(&self, ask: Ask) {
        if let Some(tx) = &self.asks {
            let _ = tx.send(ask);
        }
    }

    /// The card that answers under screen cell (`row`, `col`), and its
    /// cell there.
    fn card_at<P: Pictures>(
        &self,
        painter: &Painter<P>,
        row: u16,
        col: u16,
    ) -> Option<(String, u16, u16)> {
        painter.standing().into_iter().find_map(|(id, s)| {
            self.laid(&id)
                .and_then(|_| s.cell(row, col))
                .map(|(c, r)| (id, c, r))
        })
    }

    /// After anything the painter did: lays out cards newly settled,
    /// forgets cards drawn again, sends toggled cards not yet sent, shares
    /// the legend cells, takes away a readout nothing names any more, and
    /// places the readout again where a harness frame took it away while
    /// the pointer stayed on its mark.
    pub fn after<P: Pictures>(&mut self, painter: &mut Painter<P>) -> Vec<u8> {
        for id in painter.take_swapped() {
            self.unsent.remove(&id);
            if self.known.remove(&id).is_some() {
                self.ask(Ask::Forget(id.clone()));
            }
            if self.drawn.as_ref().is_some_and(|d| d.0 == id) {
                self.drawn = None;
                self.shown = None;
            }
        }
        let standing = painter.standing();
        for (id, _) in &standing {
            if !self.known.contains_key(id) {
                self.known.insert(id.clone(), Known::Asked);
                self.ask(Ask::Build(id.clone()));
            }
        }
        self.share(painter, &standing);
        let mut out = self.send_unsent(painter);
        if painter.over_card().is_none() {
            self.shown = None;
        }
        if self.shown.is_none() && self.drawn.is_none() && painter.over_card().is_some() {
            out.extend(painter.clear_over());
        }
        match &self.drawn {
            Some((id, target, pieces)) if self.shown.is_none() && self.pointer.is_some() => {
                let (id, target, pieces) = (id.clone(), *target, Arc::clone(pieces));
                let Some((row, col)) = self.pointer else {
                    return out;
                };
                // The same cell of the same card: the frame only wrote its
                // rows again. A card that moved under the pointer has
                // another cell there, so that cell is asked for again.
                let on = self.card_at(painter, row, col);
                if on.is_some() && on == self.cell && on.as_ref().is_some_and(|o| o.0 == id) {
                    out.extend(self.place(painter, &id, target, &pieces));
                    return out;
                }
                // Asked once: the answer draws it again.
                self.drawn = None;
                out.extend(self.pointer(painter, row, col, Instant::now()));
                out
            }
            _ => out,
        }
    }

    /// Sends every toggled card not yet sent that can be now, each with its
    /// legend entries' cells shared and the readout asked again for the
    /// mark under the pointer.
    fn send_unsent<P: Pictures>(&mut self, painter: &mut Painter<P>) -> Vec<u8> {
        let mut out = Vec::new();
        let ids: Vec<String> = self.unsent.keys().cloned().collect();
        for id in ids {
            let Some((png, ..)) = self.unsent.get(&id) else {
                continue;
            };
            let (bytes, sent) = painter.resend(&id, png);
            if !sent {
                continue;
            }
            let Some((_, legend, at)) = self.unsent.remove(&id) else {
                continue;
            };
            if let Some(Known::Built(b)) = self.known.get_mut(&id) {
                b.legend = legend;
            }
            let standing = painter.standing();
            self.share(painter, &standing);
            let len = bytes.len();
            out.extend(bytes);
            self.shown = None;
            self.drawn = None;
            self.note(|| {
                format!(
                    "{id} legend toggled, {len} bytes {:.2} ms after the press",
                    at.elapsed().as_secs_f64() * 1000.0
                )
            });
            if let Some((row, col)) = self.pointer {
                out.extend(self.pointer(painter, row, col, Instant::now()));
            }
        }
        out
    }

    /// Shares whether the harness reads SGR reports and every legend
    /// entry's cells on screen with the key thread.
    fn share<P: Pictures>(&self, painter: &Painter<P>, standing: &[(String, Standing)]) {
        let mut legend = Vec::new();
        for (id, s) in standing {
            let Some(b) = self.laid(id) else {
                continue;
            };
            for (cols, rows) in &b.legend {
                let first = rows.start.max(s.first);
                let end = rows.end.min(s.first + s.rows);
                let end_col = cols.end.min(s.cols);
                if first >= end || cols.start >= end_col {
                    continue;
                }
                legend.push((
                    s.row + (first - s.first)..s.row + (end - s.first),
                    s.col + cols.start..s.col + end_col,
                ));
            }
        }
        let targets = Targets {
            mouse: painter.sgr_mouse(),
            legend,
        };
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if *shared != targets {
            *shared = targets;
        }
    }

    /// The pointer moved onto screen cell (`row`, `col`).
    pub fn pointer<P: Pictures>(
        &mut self,
        painter: &mut Painter<P>,
        row: u16,
        col: u16,
        at: Instant,
    ) -> Vec<u8> {
        let Some((id, c, r)) = self.card_at(painter, row, col) else {
            self.pointer = None;
            self.seq += 1;
            self.shown = None;
            self.drawn = None;
            return painter.clear_over();
        };
        self.pointer = Some((row, col));
        self.seq += 1;
        self.cell = Some((id.clone(), c, r));
        self.ask(Ask::Readout {
            id,
            col: c,
            row: r,
            seq: self.seq,
            at,
        });
        Vec::new()
    }

    /// What the key thread told.
    pub fn told<P: Pictures>(&mut self, painter: &mut Painter<P>, event: Pointer) -> Vec<u8> {
        match event {
            Pointer::Moved { row, col, at } => self.pointer(painter, row, col, at),
            Pointer::Legend { row, col, at } => {
                self.legend(painter, row, col, at);
                Vec::new()
            }
        }
    }

    /// A left press on a legend entry at screen cell (`row`, `col`).
    pub fn legend<P: Pictures>(&self, painter: &Painter<P>, row: u16, col: u16, at: Instant) {
        if let Some((id, c, r)) = self.card_at(painter, row, col) {
            self.ask(Ask::Toggle {
                id,
                col: c,
                row: r,
                at,
            });
        }
    }

    /// What the drawing thread answered.
    pub fn done<P: Pictures>(&mut self, painter: &mut Painter<P>, done: Done) -> Vec<u8> {
        match done {
            Done::Built { id, card } => {
                self.known
                    .insert(id.clone(), card.map_or(Known::Still, Known::Built));
                let answers = self.laid(&id).is_some();
                self.note(|| {
                    if answers {
                        format!("{id} answers the pointer")
                    } else {
                        format!("{id} stays a still picture")
                    }
                });
                let standing = painter.standing();
                self.share(painter, &standing);
                Vec::new()
            }
            Done::Readout { id, seq, shown, at } => {
                if seq != self.seq {
                    return Vec::new();
                }
                if let Some((row, col)) = self.pointer
                    && self.card_at(painter, row, col) != self.cell
                {
                    return self.pointer(painter, row, col, at);
                }
                let Some((target, pieces)) = shown else {
                    self.shown = None;
                    self.drawn = None;
                    return painter.clear_over();
                };
                if self.shown.as_ref() == Some(&(id.clone(), target))
                    && painter.over_card() == Some(id.as_str())
                {
                    return Vec::new();
                }
                self.drawn = Some((id.clone(), target, Arc::clone(&pieces)));
                let out = self.place(painter, &id, target, &pieces);
                let len = out.len();
                self.note(|| {
                    format!(
                        "{id} hover {len} bytes {:.2} ms after the report",
                        at.elapsed().as_secs_f64() * 1000.0
                    )
                });
                out
            }
            Done::Toggled { id, png, at } => match png {
                Ok(_) if !matches!(self.known.get(&id), Some(Known::Built(_))) => {
                    self.note(|| format!("{id} legend toggle dropped: the card was drawn again"));
                    Vec::new()
                }
                Ok((png, legend)) => {
                    self.unsent.insert(id, (png, legend, at));
                    self.send_unsent(painter)
                }
                Err(why) => {
                    self.note(|| format!("{id} legend not toggled: {why}"));
                    Vec::new()
                }
            },
        }
    }

    fn place<P: Pictures>(
        &mut self,
        painter: &mut Painter<P>,
        id: &str,
        target: Target,
        pieces: &[Piece; 2],
    ) -> Vec<u8> {
        let Some(b) = self.laid(id) else {
            return Vec::new();
        };
        let cell_px = b.cell_px;
        let parts: Vec<crate::wrap::paint::Piece<'_>> = pieces
            .iter()
            .map(|p| crate::wrap::paint::Piece {
                x: p.x,
                y: p.y,
                width: p.width,
                height: p.height,
                zlib: &p.zlib,
            })
            .collect();
        let out = painter.place_over(id, &parts, cell_px);
        self.shown =
            (!out.is_empty() && painter.over_card() == Some(id)).then(|| (id.to_string(), target));
        out
    }
}
