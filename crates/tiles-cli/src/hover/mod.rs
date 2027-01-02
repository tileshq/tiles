//! Cards in the conversation that answer a resting pointer (ADR-173): one
//! bubble, the ring round the mark under the pointer and its tooltip, over
//! the card's own cells, on the composed screen. The first bubble waits for
//! a 150 ms rest and the next swaps in at once (ADR-254).
//!
//! Tiles reads the pointer. Every report reaches whoever asked for it,
//! byte for byte as before ([`crate::wrap::compose::input`]), but a left
//! press on a card's Copy or Download button, kept with its drag and
//! release (ADR-247); where the agent asked for none on its main screen,
//! Tiles' own mouse, which it takes for its wheel scroll, adds motion and
//! focus reports
//! ([`tiles_term::compose::mirror::Ledger::hover`]). Any key, paste, wheel,
//! press or focus change takes the bubble away, and so does any frame that
//! no longer shows the card as the bubble was drawn for
//! ([`tiles_term::compose::bubble`]).
//!
//! Only cards whose rows the model typed answer: a card drawn from Omni or
//! a warehouse keeps its rows in the chart server's memory (ADR-027) and
//! stays still. The Copy and Download buttons (ADR-247) show only on a card
//! this process can lay out again, so a card drawn from Omni or warehouse
//! rows it does not hold gets no pill (see PR 349): one pill inside the card
//! plate, after a 150 ms rest on the card, gone 200 ms after the pointer
//! leaves it, a check shown for 1200 ms when a button's action is done and a cross for 2000 ms when
//! it fails. `TILES_HOVER=off`, or `tiles hover off` for good, turns both
//! off ([`off_because`]).
//!
//! [`Hover`] runs on the composed screen's loop; the laying out and the
//! drawing happen on a thread of their own ([`Worker`]), which takes only
//! the latest ask, so no frame waits for it.

pub mod buttons;
pub mod card;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use tiles_mcp::card::Refitted;
use tiles_term::compose::bubble::{Bubble, Piece, Told};
use tiles_term::compose::buttons::{Button, State};
use tiles_term::compose::pipe::Pipe;
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Band, CardId};
use tiles_term::detect::{Multiplexer, Terminal};

use card::{Card, Target};

/// How long the pill stays after the pointer leaves its card (ADR-247).
const GRACE: Duration = Duration::from_millis(200);
/// How long a button shows its check after its action is done (ADR-247).
const DONE_FOR: Duration = Duration::from_millis(1200);
/// How long a button shows its cross after its action failed (ADR-247).
const FAILED_FOR: Duration = Duration::from_millis(2000);

/// The environment variable that turns hover off, or on over a saved off,
/// for one session.
pub const ENV: &str = "TILES_HOVER";

/// Usage of `tiles hover`.
pub const USAGE: &str = "tiles hover <off|on>";

/// How long the pointer rests on a cell before the first bubble is asked
/// (ADR-254), and on a card before its pill shows (ADR-247).
pub const REST: Duration = Duration::from_millis(150);

/// Whether the person turned hover off: `TILES_HOVER=off` for a session,
/// else `tiles hover off`, saved, unless `TILES_HOVER=on`. The reason, or
/// `None` when it is on.
#[must_use]
pub fn switched_off(env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let value = env(ENV).map(|v| v.trim().to_ascii_lowercase());
    match value.as_deref() {
        Some("off" | "0" | "false" | "no") => Some(format!("{ENV}=off")),
        Some("on" | "1" | "true" | "yes") => None,
        _ if tiles_mcp::settings::hover_off(env) => {
            Some("the saved setting is off (tiles hover on turns it on)".to_string())
        }
        _ => None,
    }
}

/// `tiles hover off` or `tiles hover on`: saves the switch for every
/// session from then on, and says what it does.
///
/// # Errors
///
/// When the settings file cannot be written.
pub fn switch(on: bool, env: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let path = tiles_mcp::settings::save_hover_off(env, !on).map_err(|e| e.to_person())?;
    let path = tiles_term::sanitize::line(&path.display().to_string(), 200);
    let mut text = if on {
        format!("Cards in the chat show the value under a resting pointer again (saved in {path}).")
    } else {
        format!(
            "Cards in the chat no longer show the value under the pointer (saved in {path}). \
             tiles hover on brings it back."
        )
    };
    match env(ENV).map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("off" | "0" | "false" | "no") if on => {
            text.push_str(" TILES_HOVER=off still turns it off where it is set.");
        }
        Some("on" | "1" | "true" | "yes") if !on => {
            text.push_str(" TILES_HOVER=on still turns it on where it is set.");
        }
        _ => {}
    }
    Ok(text)
}

/// Why cards in the chat stay still pictures under the pointer in a
/// session of `terminal`, behind `multiplexer`, drawn by `sink`, in a few
/// words for the trace and `tiles doctor`; `None` where they answer it.
#[must_use]
pub fn off_because(
    terminal: Terminal,
    multiplexer: Option<Multiplexer>,
    sink: Sink,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(why) = switched_off(env) {
        return Some(why);
    }
    match sink {
        Sink::Text => return Some("cards are text here, with their values written".into()),
        Sink::Sixel => return Some("sixel cards".into()),
        Sink::PlaceholderKitty | Sink::PlaceholderSteps | Sink::Precut => {}
    }
    if let Some(m) = multiplexer {
        return Some(format!("{} is not yet checked for it", m.name()));
    }
    match terminal {
        Terminal::Kitty | Terminal::Ghostty => None,
        other => Some(format!("{} is not yet checked for it", other.name())),
    }
}

/// The buttons a card in the chat offers here (ADR-247): Copy where the
/// system clipboard takes a picture ([`crate::picture::System`], macOS),
/// and Download everywhere, left to right.
#[must_use]
pub fn offered() -> Vec<Button> {
    if cfg!(target_os = "macos") {
        vec![Button::Copy, Button::Save]
    } else {
        vec![Button::Save]
    }
}

/// What the loop asks the drawing thread.
#[derive(Debug, Clone)]
enum Ask {
    /// Lay card `id` out again, as drawn at first, or as drawn again for a
    /// window, that picture's bytes to match.
    Build {
        card: CardId,
        id: String,
        refitted: Option<(Refitted, Arc<Vec<u8>>)>,
    },
    /// The bubble for card `id`'s cell (`col`, `row`).
    Bubble(Asked),
    /// Copy or save card `id`, its button pressed (ADR-247).
    Act {
        /// The card.
        card: CardId,
        /// Its id.
        id: String,
        /// The button pressed.
        button: Button,
    },
}

/// One ask for a bubble, and what it was asked for.
#[derive(Debug, Clone)]
struct Asked {
    card: CardId,
    id: String,
    col: u16,
    row: u16,
    /// Its serial.
    seq: u64,
    /// The band the pointer was over.
    band: Band,
    /// The pipe's count of bubbles asked away, when asked.
    epoch: u64,
    /// When the pointer's report was read.
    at: Instant,
}

/// A card laid out: the columns and rows it covers and one cell in its
/// picture's pixels, width first; or why it stays still.
pub type Laid = Result<((u16, u16), (f64, f64)), String>;

/// What the drawing thread answers.
#[derive(Debug, Clone)]
pub enum Done {
    /// Card `card` laid out: its cells and one cell in its picture's
    /// pixels; or why it stays still.
    Built {
        /// The card.
        card: CardId,
        /// Its cells and cell, or why not.
        laid: Laid,
        /// Its Copy and Download pill, drawn ahead for its plate; none
        /// where no button is offered or the pill could not be drawn
        /// (ADR-247).
        pill: Option<buttons::Pill>,
    },
    /// A bubble asked: its pieces and the tip it shows, or none where no
    /// mark is under the cell.
    Bubble {
        /// What was asked.
        asked: Box<AskedPublic>,
        /// The pieces and the tip.
        shown: Option<(Target, Vec<Piece>, String)>,
    },
    /// A button's action done (ADR-247).
    Acted {
        /// The card.
        card: CardId,
        /// The button pressed.
        button: Button,
        /// The line [`crate::picture::take`] said, or why it failed.
        said: Result<String, String>,
        /// When it was done.
        at: Instant,
    },
}

/// What a bubble was asked for, as the loop gets it back.
#[derive(Debug, Clone)]
pub struct AskedPublic(Asked);

/// The drawing thread: lays cards out again and draws bubbles, from the
/// card cache.
struct Worker {
    painter: tiles_mcp::card::EnginePainter,
    cache: tiles_mcp::cache::Cache,
    cards: HashMap<CardId, Card>,
    /// The last bubble drawn, kept for a move inside the same mark.
    last: Option<(CardId, Target, Vec<Piece>, String)>,
    /// The buttons a card offers, left to right (ADR-247): its pill is
    /// drawn ahead for them.
    offered: Vec<Button>,
}

impl Worker {
    /// A drawing thread reading the cache at `cache_dir`, answering
    /// through `done` until `done` says the loop is gone. `None` when the
    /// cache cannot be opened or no thread had.
    ///
    /// The painter is built at the first ask, not when the thread starts,
    /// so a session that never shows a card never touches Skia here. The
    /// session joins the thread before it ends ([`Hover::join`]): one that
    /// exits while the thread is inside Skia runs Skia's exit-time
    /// destructors under it, which can end the process with a signal.
    fn start(
        cache_dir: &std::path::Path,
        offered: Vec<Button>,
        done: impl Fn(Done) -> bool + Send + 'static,
    ) -> Option<(mpsc::Sender<Ask>, std::thread::JoinHandle<()>)> {
        let cache = tiles_mcp::cache::Cache::open(cache_dir).ok()?;
        let (tx, rx) = mpsc::channel::<Ask>();
        let worker = std::thread::Builder::new()
            .name("tiles-hover".into())
            .spawn(move || {
                let Ok(first) = rx.recv() else {
                    return;
                };
                let Ok(painter) = tiles_mcp::card::EnginePainter::new() else {
                    return;
                };
                let mut worker = Worker {
                    painter,
                    cache,
                    cards: HashMap::new(),
                    last: None,
                    offered,
                };
                for first in std::iter::once(first).chain(rx.iter()) {
                    // Of the bubbles asked meanwhile only the last is drawn.
                    let mut asks = vec![first];
                    asks.extend(rx.try_iter());
                    let last = asks.iter().rposition(|a| matches!(a, Ask::Bubble(_)));
                    for (i, ask) in asks.into_iter().enumerate() {
                        if matches!(ask, Ask::Bubble(_)) && Some(i) != last {
                            continue;
                        }
                        let answer = tiles_term::compose::contained(|| worker.answer(ask));
                        if let Some(answer) = answer
                            && !done(answer)
                        {
                            return;
                        }
                    }
                }
            })
            .ok()?;
        Some((tx, worker))
    }

    fn answer(&mut self, ask: Ask) -> Done {
        match ask {
            Ask::Build { card, id, refitted } => {
                // The drawing on screen is padded to its block's rows.
                let matches = |png: &[u8], cells: (u16, u16)| {
                    refitted.as_ref().is_some_and(|(r, shown)| {
                        if cells.1 == r.rows {
                            png == shown.as_slice()
                        } else {
                            crate::wrap::compose::refit::padded(png, cells.1, r.rows)
                                .is_some_and(|p| p == **shown)
                        }
                    })
                };
                let refit = refitted
                    .as_ref()
                    .map(|(r, _)| (*r, &matches as tiles_mcp::card::Matches<'_>));
                let live = tiles_mcp::card::live(&id, &self.painter, &self.cache, refit);
                let (laid, pill) = match live {
                    Ok(live) => {
                        let c = Card::new(&live);
                        let out = (c.cells(), c.cell_px());
                        let pill = if self.offered.is_empty() {
                            None
                        } else {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            let cell = (c.cell_px().0.round() as u16, c.cell_px().1.round() as u16);
                            let scale = live.look.scale;
                            let theme = live.look.theme;
                            c.plate().and_then(|plate| {
                                buttons::Pills::new(
                                    self.painter.engine(),
                                    theme,
                                    scale,
                                    cell,
                                    &self.offered,
                                )
                                .ok()
                                .map(|p| buttons::Pill {
                                    plate,
                                    scale,
                                    pills: Arc::new(p),
                                })
                            })
                        };
                        self.cards.insert(card, c);
                        (Ok(out), pill)
                    }
                    Err(why) => (Err(why), None),
                };
                if laid.is_err() {
                    self.cards.remove(&card);
                }
                if self.last.as_ref().is_some_and(|l| l.0 == card) {
                    self.last = None;
                }
                Done::Built { card, laid, pill }
            }
            Ask::Act { card, id, button } => {
                let action = match button {
                    Button::Copy => crate::picture::Action::Copy,
                    Button::Save => crate::picture::Action::Save,
                };
                let said = crate::picture::take(
                    action,
                    &id,
                    &self.cache,
                    &self.painter,
                    crate::serve::look().theme,
                    &crate::serve::env,
                    &crate::picture::System,
                );
                Done::Acted {
                    card,
                    button,
                    said,
                    at: Instant::now(),
                }
            }
            Ask::Bubble(asked) => {
                let shown = self.bubble(&asked);
                Done::Bubble {
                    asked: Box::new(AskedPublic(asked)),
                    shown,
                }
            }
        }
    }

    fn bubble(&mut self, asked: &Asked) -> Option<(Target, Vec<Piece>, String)> {
        let card = self.cards.get(&asked.card)?;
        let target = card.target(asked.col, asked.row)?;
        if let Some((c, t, pieces, tip)) = &self.last
            && *c == asked.card
            && *t == target
        {
            return Some((target, pieces.clone(), tip.clone()));
        }
        let pieces = card
            .overlay(self.painter.engine(), target, asked.col)
            .ok()?;
        let tip = card.tip(target).unwrap_or_default().to_string();
        self.last = Some((asked.card, target, pieces.clone(), tip.clone()));
        Some((target, pieces, tip))
    }
}

/// A card as the loop knows it.
#[derive(Debug, Clone, PartialEq)]
enum Known {
    /// Being laid out, for these cells.
    Asked,
    /// Laid out over these cells, one cell this many picture pixels.
    Built((u16, u16), (f64, f64)),
    /// A still picture.
    Still,
}

/// The bubble on screen as the loop knows it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Standing {
    card: CardId,
    band: Band,
    target: Target,
    epoch: u64,
    serial: u64,
}

/// The card the pill shows over, its buttons, their states and the pointer
/// (ADR-247).
#[derive(Debug, Clone, PartialEq)]
struct Over {
    card: CardId,
    id: String,
    band: Band,
    laid: tiles_term::compose::buttons::Laid,
    pill: buttons::Pill,
    /// Each button, its state, and until when a check or cross shows.
    states: Vec<(Button, tiles_term::compose::buttons::State, Option<Instant>)>,
    /// The button under the pointer.
    hovered: Option<Button>,
    /// When the pointer left the card, while the pill waits out its grace.
    left: Option<Instant>,
}

/// The loop's side.
pub struct Hover {
    asks: Option<mpsc::Sender<Ask>>,
    worker: Option<std::thread::JoinHandle<()>>,
    ids: HashMap<CardId, String>,
    known: HashMap<CardId, Known>,
    /// The card and cell last asked for, with the pipe's count of bubbles
    /// asked away then.
    last: Option<(CardId, Band, u16, u16, u64)>,
    /// The cell the pointer came onto and when, while it rests for a first
    /// bubble or on no mark after one (ADR-254): the cell's tuple as
    /// [`Self::last`] holds it, the start of the rest and the card's id.
    resting: Option<(CardId, Band, u16, u16, u64, Instant, String)>,
    /// The pipe's count of bubbles asked away at which a bubble last rose
    /// (ADR-254).
    warm: Option<u64>,
    /// The latest bubble asked.
    seq: u64,
    /// The bubble shown, or asked to be.
    standing: Option<Standing>,
    /// Each bubble placed or asked: its card's id, its tip and when its
    /// report was read, until the frame that places it is written.
    pending: HashMap<u64, (String, String, Instant)>,
    /// Lines for `TILES_TRACE`.
    trace: Vec<String>,
    tracing: bool,
    /// Why no report of the pointer comes, as last traced.
    unheard: Option<&'static str>,
    /// Why cards stayed still under the pointer, each traced once.
    still: std::collections::HashSet<(CardId, String)>,
    /// The buttons a card offers, left to right (ADR-247).
    offered: Vec<Button>,
    /// Every card's pill, drawn ahead for its plate (ADR-247).
    pills: HashMap<CardId, buttons::Pill>,
    /// The rest under way: card, band, screen cell, and its start.
    waiting: Option<(CardId, Band, u16, u16, Instant)>,
    /// The card the pill shows over.
    over: Option<Over>,
}

impl Hover {
    /// The loop's side, its drawing thread reading the card cache at
    /// `cache_dir` and answering through `done`, which is false once the
    /// loop is gone.
    pub fn start(
        cache_dir: &std::path::Path,
        tracing: bool,
        done: impl Fn(Done) -> bool + Send + 'static,
    ) -> Self {
        let (asks, worker) = Worker::start(cache_dir, offered(), done).unzip();
        Self {
            worker,
            offered: offered(),
            ..Self::with(asks, tracing)
        }
    }

    fn with(asks: Option<mpsc::Sender<Ask>>, tracing: bool) -> Self {
        Self {
            asks,
            worker: None,
            ids: HashMap::new(),
            known: HashMap::new(),
            last: None,
            resting: None,
            warm: None,
            seq: 0,
            standing: None,
            pending: HashMap::new(),
            trace: Vec::new(),
            tracing,
            unheard: None,
            still: std::collections::HashSet::new(),
            offered: Vec::new(),
            pills: HashMap::new(),
            waiting: None,
            over: None,
        }
    }

    /// Ends the drawing thread and waits for it: it asks nothing more,
    /// and stops at its next answer once the loop that took them is gone,
    /// so this waits at most for the drawing it is on.
    pub fn join(self) {
        let Self { asks, worker, .. } = self;
        drop(asks);
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }

    /// Traces when the pointer stops or starts being reported as the
    /// agent's modes change: Tiles never asks more than the agent asked on
    /// its own screen, nor any mode where it asked none there.
    pub fn heard(&mut self, pipe: &Pipe) {
        let ledger = &pipe.router.ledger;
        let why = if pipe.owns_mouse() {
            None
        } else if !ledger.mouse() {
            Some("the agent has the mouse off on its own screen")
        } else if !ledger.is_set(1003) {
            Some("the agent asks no pointer motion")
        } else {
            None
        };
        if why != self.unheard {
            self.unheard = why;
            self.note(|| match why {
                Some(why) => format!("no card answers the pointer: {why}"),
                None => "the pointer is reported again".to_string(),
            });
        }
    }

    fn note(&mut self, line: impl FnOnce() -> String) {
        if self.tracing {
            self.trace.push(format!("hover: {}", line()));
        }
    }

    /// Offers `buttons` over the card under the pointer, left to right;
    /// [`offered`] from the start.
    #[cfg(test)]
    pub fn offer(&mut self, buttons: &[Button]) {
        self.offered = buttons.to_vec();
        if self.over.is_some() {
            self.over = None;
        }
        self.waiting = None;
    }

    /// The cells of each button shown over the card under the pointer;
    /// none where none shows. The loop hands the input those the frame
    /// shows ([`Pipe::buttons_at`]).
    #[cfg(test)]
    #[must_use]
    pub fn buttons(&self) -> Vec<tiles_term::compose::buttons::Target> {
        self.over
            .as_ref()
            .map(|o| o.laid.targets.clone())
            .unwrap_or_default()
    }

    /// When the pill next changes with no move of the pointer: a rest on a
    /// card ends, the pointer's grace off it ends, or a check or cross has
    /// shown its time (ADR-247).
    #[must_use]
    pub fn buttons_due(&self) -> Option<Instant> {
        let resting = self.waiting.map(|(_, _, _, _, start)| start + REST);
        let leaving = self.over.as_ref().and_then(|o| o.left).map(|l| l + GRACE);
        let marks = self
            .over
            .iter()
            .flat_map(|o| o.states.iter().filter_map(|&(_, _, until)| until));
        resting.into_iter().chain(leaving).chain(marks).min()
    }

    /// The pill at `now`: shown once the pointer rested on a card long
    /// enough, gone once it has been off the card long enough, a button
    /// back from its check or cross (ADR-247).
    pub fn tick(&mut self, pipe: &mut Pipe, now: Instant) {
        self.gone(pipe);
        if let Some((card, band, col, row, start)) = self.waiting
            && now >= start + REST
        {
            self.waiting = None;
            if self.able(pipe, Some(band)) == Some(band)
                && pipe.shown().is_some_and(|f| f.bands.contains(&band))
                && let Some(p) = self.pills.get(&card).cloned()
                && let Some((w, h)) = pipe.router.facts.cell_px
                && let Some(laid) = tiles_term::compose::buttons::lay(
                    &band,
                    pipe.size().1,
                    (w, h),
                    p.scale,
                    p.plate,
                    &self.offered,
                )
                && laid.geometry == p.pills.geometry
            {
                let hovered = laid
                    .targets
                    .iter()
                    .find(|t| t.contains(col, row))
                    .map(|t| t.button);
                self.over = Some(Over {
                    card,
                    id: self.ids.get(&card).cloned().unwrap_or_default(),
                    band,
                    laid,
                    pill: p,
                    states: self
                        .offered
                        .iter()
                        .map(|&b| (b, State::Ready, None))
                        .collect(),
                    hovered,
                    left: None,
                });
                self.place(pipe);
            }
        }
        let gone = self
            .over
            .as_ref()
            .is_some_and(|o| o.left.is_some_and(|l| now >= l + GRACE));
        if gone {
            self.over = None;
            pipe.buttons(None);
        } else {
            let mut changed = false;
            if let Some(o) = &mut self.over {
                for (_, state, until) in &mut o.states {
                    if until.is_some_and(|u| now >= u) {
                        *state = State::Ready;
                        *until = None;
                        changed = true;
                    }
                }
            }
            if changed {
                self.place(pipe);
            }
        }
    }

    /// The band when its card's pill can show there: settled, with its top
    /// row shown, known and laid out for the terminal's cells, with a pill
    /// drawn (ADR-247).
    fn able(&self, pipe: &Pipe, band: Option<Band>) -> Option<Band> {
        let b = band?;
        if b.step < b.steps || b.first != 0 || !self.ids.contains_key(&b.card) {
            return None;
        }
        let Some(Known::Built(cells, px)) = self.known.get(&b.card) else {
            return None;
        };
        if cells.0 != b.card_cols || cells.1 > b.card_rows {
            return None;
        }
        let (w, h) = pipe.router.facts.cell_px?;
        if (px.0 - f64::from(w)).abs() >= 1.0 || (px.1 - f64::from(h)).abs() >= 1.0 {
            return None;
        }
        self.pills.contains_key(&b.card).then_some(b)
    }

    /// Hands the frame the pill for the look the pointer and buttons are in.
    fn place(&self, pipe: &mut Pipe) {
        let Some(o) = &self.over else {
            return;
        };
        let faces: Vec<buttons::Face> = o
            .states
            .iter()
            .map(|&(b, state, _)| buttons::face(state, o.hovered == Some(b)))
            .collect();
        if let Some(zlib) = o.pill.pills.get(&faces) {
            pipe.buttons(Some(tiles_term::compose::buttons::Buttons {
                band: o.band,
                laid: o.laid.clone(),
                zlib,
            }));
        }
    }

    /// `button` was pressed: its action is asked of the drawing thread for
    /// the card it shows over, and answered with [`Done::Acted`]; nothing
    /// where the terminal no longer shows it there ([`Pipe::buttons_at`]).
    /// A press that asks its action shows the button pressed until the
    /// answer replaces it (ADR-253).
    pub fn click(&mut self, pipe: &mut Pipe, button: Button) {
        self.gone(pipe);
        let Some(o) = &self.over else {
            return;
        };
        let shown = pipe.buttons_at();
        if !shown
            .iter()
            .any(|t| t.button == button && o.laid.targets.contains(t))
        {
            return;
        }
        let card = o.card;
        let id = o.id.clone();
        if let Some(o) = &mut self.over {
            for (b, state, until) in &mut o.states {
                if *b == button {
                    *state = State::Pressed;
                    *until = None;
                }
            }
        }
        self.place(pipe);
        self.ask(Ask::Act { card, id, button });
    }

    /// Forgets the card the buttons showed over once the frame no longer
    /// shows its band, or a whole repaint cleared the pill: either took
    /// them away, and the next rest on the card shows them again (ADR-247).
    fn gone(&mut self, pipe: &Pipe) {
        if self.over.as_ref().is_some_and(|o| {
            !pipe.buttons_wanted() || !pipe.shown().is_some_and(|f| f.bands.contains(&o.band))
        }) {
            self.over = None;
        }
    }

    /// Lays the pill out for the card under the pointer once it has rested
    /// there, keeps it while the pointer moves over the card, and starts its
    /// grace when the pointer leaves (ADR-247).
    fn show(&mut self, pipe: &mut Pipe, band: Option<Band>, col: u16, row: u16, now: Instant) {
        self.gone(pipe);
        let able = self.able(pipe, band);
        if let Some(o) = &mut self.over
            && let Some(b) = able
            && b == o.band
            && b.card == o.card
        {
            o.left = None;
            self.waiting = None;
            let hovered = o
                .laid
                .targets
                .iter()
                .find(|t| t.contains(col, row))
                .map(|t| t.button);
            if hovered != o.hovered {
                o.hovered = hovered;
                self.place(pipe);
            }
            return;
        }
        let mut repaint = false;
        if let Some(o) = &mut self.over {
            if o.left.is_none() {
                o.left = Some(now);
            }
            if o.hovered.is_some() {
                o.hovered = None;
                repaint = true;
            }
        }
        if repaint {
            self.place(pipe);
        }
        match able {
            Some(b) => {
                let same = self.waiting.is_some_and(|(card, held, c, r, _)| {
                    card == b.card && held == b && c == col && r == row
                });
                if !same {
                    self.waiting = Some((b.card, b, col, row, now));
                }
            }
            None => self.waiting = None,
        }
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

    /// Card `id` became known, as `card`, at its own picture: it is laid
    /// out ahead, so the first hover waits for no layout. A new card takes
    /// the bubble away: the conversation moved.
    pub fn card(&mut self, pipe: &mut Pipe, card: CardId, id: &str) {
        if self.ids.contains_key(&card) {
            return;
        }
        self.ids.insert(card, id.to_string());
        self.build(card, None);
        self.away(pipe);
    }

    /// Card `card` was drawn again in another theme, at its own size: laid
    /// out again, the bubble over it taken away.
    pub fn redrawn(&mut self, pipe: &mut Pipe, card: CardId) {
        if self.ids.contains_key(&card) {
            self.build(card, None);
        }
        if self.standing.is_some_and(|s| s.card == card) {
            self.away(pipe);
        }
        self.pills.remove(&card);
        if self.over.as_ref().is_some_and(|o| o.card == card) {
            self.over = None;
            pipe.buttons(None);
        }
        if self.waiting.is_some_and(|(c, ..)| c == card) {
            self.waiting = None;
        }
    }

    /// Card `card` was drawn again for a window that changed, as `png`
    /// over `refitted`'s columns: laid out again at that drawing.
    pub fn refitted(&mut self, pipe: &mut Pipe, card: CardId, refitted: Refitted, png: Vec<u8>) {
        if self.ids.contains_key(&card) {
            self.build(card, Some((refitted, Arc::new(png))));
        }
        if self.standing.is_some_and(|s| s.card == card) {
            self.away(pipe);
        }
        self.pills.remove(&card);
        if self.over.as_ref().is_some_and(|o| o.card == card) {
            self.over = None;
            pipe.buttons(None);
        }
        if self.waiting.is_some_and(|(c, ..)| c == card) {
            self.waiting = None;
        }
    }

    fn build(&mut self, card: CardId, refitted: Option<(Refitted, Arc<Vec<u8>>)>) {
        let Some(id) = self.ids.get(&card).cloned() else {
            return;
        };
        self.known.insert(card, Known::Asked);
        self.ask(Ask::Build { card, id, refitted });
    }

    /// The bubble goes, and an answer on its way is not shown.
    fn away(&mut self, pipe: &mut Pipe) {
        self.seq += 1;
        self.last = None;
        self.resting = None;
        self.warm = None;
        self.standing = None;
        pipe.hover(None);
    }

    /// The pointer moved onto screen cell (`col`, `row`): the bubble for
    /// the mark there is asked of the drawing thread, stamped with `at`,
    /// the clock `at` read once for the pill's rest and the bubble's, and the
    /// one shown goes where no card that answers is there.
    pub fn pointer(&mut self, pipe: &mut Pipe, col: u16, row: u16, at: impl FnOnce() -> Instant) {
        let now = at();
        let epoch = pipe.hover_epoch();
        let band = pipe.shown().and_then(|f| {
            f.bands
                .iter()
                .find(|b| {
                    (b.row..b.row.saturating_add(b.rows)).contains(&row)
                        && (b.col..b.col.saturating_add(b.cols)).contains(&col)
                })
                .copied()
        });
        self.show(pipe, band, col, row, now);
        let Some(band) = band.filter(|b| b.step >= b.steps) else {
            self.resting = None;
            self.warm = None;
            if self.standing.is_some() || self.last.is_some() {
                self.away(pipe);
            }
            return;
        };
        let (c, r) = (col - band.col, row - band.row + band.first);
        let here = (band.card, band, c, r, epoch);
        if self.last == Some(here) {
            return;
        }
        let cell = pipe.router.facts.cell_px;
        let still = match self.known.get(&band.card) {
            // A picture drawn again for a window is padded to its block.
            Some(Known::Built(cells, px)) => match cell {
                _ if cells.0 != band.card_cols || cells.1 > band.card_rows => Some(format!(
                    "laid out over {}x{} cells, shown over {}x{}",
                    cells.0, cells.1, band.card_cols, band.card_rows
                )),
                None => Some("the terminal's cell size is not known".to_string()),
                Some((w, h))
                    if (px.0 - f64::from(w)).abs() >= 1.0 || (px.1 - f64::from(h)).abs() >= 1.0 =>
                {
                    Some(format!(
                        "drawn for {:.1}x{:.1} px cells, the terminal's are {w}x{h}",
                        px.0, px.1
                    ))
                }
                Some(_) => None,
            },
            Some(Known::Asked) => Some("not laid out yet".to_string()),
            Some(Known::Still) => Some("it cannot be laid out again".to_string()),
            None => Some("not known yet".to_string()),
        };
        let id = self.ids.get(&band.card).cloned();
        let (Some(id), None) = (id.clone(), &still) else {
            if let Some(why) = still.filter(|why| self.still.insert((band.card, why.clone()))) {
                let id = id.unwrap_or_else(|| "a card".to_string());
                self.note(|| format!("{id} under the pointer stays still: {why}"));
            }
            self.away(pipe);
            return;
        };
        if self.warm == Some(pipe.hover_epoch()) && self.last.is_some_and(|l| l.1 == band) {
            self.resting = None;
            self.last = Some(here);
            self.seq += 1;
            self.ask(Ask::Bubble(Asked {
                card: band.card,
                id,
                col: c,
                row: r,
                seq: self.seq,
                band,
                epoch,
                at: now,
            }));
        } else if self
            .resting
            .as_ref()
            .is_some_and(|r| (r.0, r.1, r.2, r.3, r.4) == here)
        {
            // The rest goes on from when it started.
        } else {
            if self.standing.is_some_and(|s| s.epoch == epoch) {
                self.away(pipe);
            }
            self.seq += 1;
            self.last = None;
            self.warm = None;
            let epoch = pipe.hover_epoch();
            self.resting = Some((band.card, band, c, r, epoch, now, id));
        }
    }

    /// When the rest under way for a first bubble ends (ADR-254), if one is.
    #[must_use]
    pub fn due(&self) -> Option<Instant> {
        self.resting
            .as_ref()
            .map(|(_, _, _, _, _, start, _)| *start + REST)
    }

    /// The rest under way has ended: ask its cell's bubble, unless it rested
    /// on no mark after a bubble, a key, press, wheel, focus change or
    /// resize asked it away meanwhile or the last frame no longer shows its
    /// band (ADR-254). Either way the next mark waits for its own rest.
    pub fn rest(&mut self, pipe: &Pipe, now: Instant) {
        let Some((_, _, _, _, _, start, _)) = &self.resting else {
            return;
        };
        if now < *start + REST {
            return;
        }
        let Some((card, band, col, row, epoch, _, id)) = self.resting.take() else {
            return;
        };
        // On no mark after a bubble, asked away meanwhile, or its card
        // moved: the rest ends with nothing shown.
        if self.warm.take() == Some(epoch)
            || pipe.hover_epoch() != epoch
            || !pipe.shown().is_some_and(|f| f.bands.contains(&band))
        {
            return;
        }
        self.last = Some((card, band, col, row, epoch));
        self.seq += 1;
        self.ask(Ask::Bubble(Asked {
            card,
            id,
            col,
            row,
            seq: self.seq,
            band,
            epoch,
            at: now,
        }));
    }

    /// What the drawing thread answered.
    #[allow(clippy::too_many_lines)] // Each answer arm stands whole.
    pub fn done(&mut self, pipe: &mut Pipe, done: Done) {
        match done {
            Done::Built { card, laid, pill } => {
                let id = self.ids.get(&card).cloned().unwrap_or_default();
                match laid {
                    Ok((cells, px)) => {
                        self.known.insert(card, Known::Built(cells, px));
                        if let Some(p) = pill {
                            self.pills.insert(card, p);
                        } else {
                            self.pills.remove(&card);
                        }
                        let cell = pipe.router.facts.cell_px;
                        self.note(|| match cell {
                            Some((w, h))
                                if (px.0 - f64::from(w)).abs() >= 1.0
                                    || (px.1 - f64::from(h)).abs() >= 1.0 =>
                            {
                                format!(
                                    "{id} stays still: drawn for {:.1}x{:.1} px cells, the terminal's are {w}x{h}",
                                    px.0, px.1
                                )
                            }
                            _ => format!("{id} answers the pointer"),
                        });
                    }
                    Err(why) => {
                        self.known.insert(card, Known::Still);
                        self.pills.remove(&card);
                        self.note(|| {
                            format!(
                                "{id} stays still: {}",
                                tiles_term::sanitize::line(&why, 160)
                            )
                        });
                    }
                }
            }
            Done::Acted {
                card,
                button,
                said,
                at,
            } => {
                let id = self.ids.get(&card).cloned().unwrap_or_default();
                let verb = match button {
                    Button::Copy => "copied",
                    Button::Save => "saved",
                };
                let (state, line) = match said {
                    Ok(line) => (
                        State::Done,
                        format!("{id} {verb}: {}", tiles_term::sanitize::line(&line, 300)),
                    ),
                    Err(why) => (
                        State::Failed,
                        format!("{id} not {verb}: {}", tiles_term::sanitize::line(&why, 300)),
                    ),
                };
                self.note(|| line);
                self.gone(pipe);
                let mut changed = false;
                if let Some(o) = &mut self.over
                    && o.card == card
                    && o.states.iter().any(|&(b, ..)| b == button)
                {
                    let until = at
                        + if state == State::Done {
                            DONE_FOR
                        } else {
                            FAILED_FOR
                        };
                    for (b, s, u) in &mut o.states {
                        if *b == button {
                            *s = state;
                            *u = Some(until);
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.place(pipe);
                }
            }
            Done::Bubble {
                asked: boxed,
                shown,
            } => {
                let AskedPublic(asked) = *boxed;
                if asked.seq != self.seq || pipe.hover_epoch() != asked.epoch {
                    return;
                }
                let still = pipe.shown().is_some_and(|f| f.bands.contains(&asked.band));
                if !still {
                    return;
                }
                let Some((target, pieces, tip)) = shown else {
                    if self.warm != Some(asked.epoch) {
                        return;
                    }
                    if self.standing.is_some_and(|s| s.epoch == asked.epoch) {
                        self.away(pipe);
                        self.warm = Some(pipe.hover_epoch());
                    }
                    let epoch = pipe.hover_epoch();
                    self.last = Some((asked.card, asked.band, asked.col, asked.row, epoch));
                    self.resting = Some((
                        asked.card, asked.band, asked.col, asked.row, epoch, asked.at, asked.id,
                    ));
                    return;
                };
                let standing = Standing {
                    card: asked.card,
                    band: asked.band,
                    target,
                    epoch: asked.epoch,
                    serial: asked.seq,
                };
                // The same mark of the same card: the bubble stands.
                if self.standing.is_some_and(|s| {
                    Standing {
                        serial: asked.seq,
                        ..s
                    } == standing
                }) {
                    return;
                }
                self.standing = Some(standing);
                self.warm = Some(asked.epoch);
                self.pending
                    .retain(|_, (_, _, at)| at.elapsed().as_secs() < 5);
                self.pending
                    .insert(asked.seq, (asked.id.clone(), tip, asked.at));
                pipe.hover(Some(Bubble {
                    serial: asked.seq,
                    band: asked.band,
                    pieces,
                }));
            }
        }
    }

    /// What became of bubbles in the frames just written, for the trace;
    /// the standing bubble, taken away by its frame, no longer stands. Only
    /// its own serial clears it: a frame written outside a turn's end
    /// leaves its word to be read a turn late, after a newer bubble stands.
    pub fn told(&mut self, told: Vec<Told>) {
        for t in told {
            match t {
                Told::Placed { serial, bytes } => {
                    if let Some((id, tip, at)) = self.pending.remove(&serial) {
                        let ms = at.elapsed().as_secs_f64() * 1000.0;
                        let tip = tiles_term::sanitize::line(&tip.replace('\n', "; "), 120);
                        self.note(|| {
                            format!(
                                "{id} \"{tip}\" placed, {bytes} bytes {ms:.2} ms after the report"
                            )
                        });
                    }
                }
                Told::Gone { serial, why } => {
                    self.pending.remove(&serial);
                    if why != "taken away" && self.standing.is_some_and(|s| s.serial == serial) {
                        self.standing = None;
                        self.last = None;
                        self.warm = None;
                        self.note(|| format!("bubble gone, {why}"));
                    }
                }
            }
        }
    }
}
