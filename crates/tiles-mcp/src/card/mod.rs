//! One chart request in, one saved card out: parse the intent, fetch its
//! rows when it names an Omni topic or a warehouse query, draw, save, and
//! describe the card.
//!
//! The engine sits behind [`Painter`], the narrow interface every surface
//! uses, so the server's tests run without Skia and the engine's internals can
//! change without touching a surface. The data sources sit behind [`Fetch`],
//! injected by the binary, so this crate never reaches the network (ADR-005).

mod compare;
mod draw;
mod painter;
mod pending;
mod redraw;
mod request;
mod result;
mod save;
#[cfg(test)]
pub(crate) mod tests;

use std::path::PathBuf;
use std::time::Instant;

pub use tiles_engine::forms::Fit;
use tiles_intent::schema::FormEntry;
use tiles_intent::source::{FileSource, OmniSource, Table, WarehouseSource};
use tiles_intent::{Intent, IntentError, Request};

use crate::cache::Cache;
use crate::failure::Failure;

pub use tiles_engine::Theme;

pub use painter::{EnginePainter, Laid, LaidCard, forms};
pub use pending::{Pending, PendingCard, RowsFrom};
pub use redraw::refit;
pub use redraw::{
    Rethemed, Shown, needs_its_session, needs_its_session_note, redraw, reopen, retheme,
    saved_call, shown,
};
pub use request::BARE_TITLE;
#[cfg(any(debug_assertions, feature = "nightly"))]
pub use result::pane_result;
pub use result::{GAVE_UP, after_give_up, inline_instead, text_result};

#[cfg(test)]
use draw::draw;
use draw::draw_new;
use save::save;

/// The terminal geometry a card is fitted to.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Independent facts of the session.
pub struct Look {
    /// The theme.
    pub theme: Theme,
    /// The terminal's width in columns.
    pub term_cols: u16,
    /// The terminal's height in rows, where the route shows only a card's
    /// visible rows: a taller card is drawn smaller ([`Look::card_rows`]).
    pub term_rows: Option<u16>,
    /// The terminal's height in rows on a route that scrolls a whole card,
    /// so fits none to it, yet whose terminal can show a picture on fewer
    /// cells (kitty's placeholder route): a card asked for the pane that is
    /// drawn in the conversation instead is fitted to it (ADR-203).
    pub screen_rows: Option<u16>,
    /// One cell in device pixels: width, height.
    pub cell_px: (f32, f32),
    /// Device pixels per CSS pixel.
    pub scale: f32,
    /// Draws the entrance beside the card when 2 or more: `tiles run` sets
    /// it to the frames of one card's entrance wherever the wrapper plays
    /// it (kitty, the pre-cut route and sixel). The frames are drawn
    /// `frame_ms` apart for as long as the entrance runs, so a dashboard's,
    /// staggered, has more. 0 draws none.
    pub frames: u16,
    /// Which entrance: the reduced one under reduce motion
    /// (`TILES_MOTION=reduce`, playbook N2).
    pub entrance: tiles_engine::Entrance,
    /// The `tiles run` session the card is made for, written into its
    /// geometry so only that session's wrapper draws it and sends it ahead.
    pub session: Option<u64>,
    /// Several charts stand three in a row and share a scale where they show
    /// one measure, as the invisible screen draws them
    /// ([`crate::BESIDE_ENV`]).
    pub beside: bool,
    /// The entrance's frames drawn to each of main's 50 ms (ADR-104): 3
    /// where `tiles run` asks for 60 fps ([`crate::FPS_ENV`]), else 1.
    pub split: u8,
    /// The session draws each card as its text, so a card's block is its
    /// text's rows and not its picture's ([`crate::TEXT_BLOCK_ENV`]).
    pub text: bool,
    /// The window beside the terminal shows the session's cards
    /// (`TILES_COMPANION`, ADR-046), so a card drawn as text says it is
    /// there (ADR-244).
    pub companion: bool,
    /// `tiles open` shows a card in a window of its own: on macOS, unless
    /// `TILES_WINDOW` turns windows off ([`crate::window_on`], ADR-023).
    pub window: bool,
}

impl Look {
    /// The `tiles run` session whose cards a theme change draws again in
    /// place: only on kitty's placeholder route, where the wrapper plays
    /// entrances ([`Look::frames`]) and gets no screen height
    /// ([`Look::term_rows`] is the pre-cut route's), the one route that
    /// swaps a picture already on screen (ADR-021).
    #[must_use]
    pub fn swapping_session(&self) -> Option<u64> {
        self.session
            .filter(|_| self.frames > 0 && self.term_rows.is_none())
    }
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            term_cols: 100,
            term_rows: None,
            screen_rows: None,
            cell_px: (16.0, 32.0),
            scale: 2.0,
            frames: 0,
            entrance: tiles_engine::Entrance::Full,
            session: None,
            beside: false,
            split: 1,
            text: false,
            companion: false,
            window: WINDOW,
        }
    }
}

/// Whether this system can show a card in a window of its own (ADR-023).
pub(crate) const WINDOW: bool = cfg!(target_os = "macos");

/// Rows a card leaves under it for the harness's input box and the
/// reply's first lines ([`Look::card_rows`]).
pub const REPLY_ROWS: u16 = 10;

/// Narrowest and widest card, in columns; a form whose width opts in with
/// `wide_single` may ask past the widest, up to its own `max`
/// ([`Look::card_cols`]).
pub const CARD_COLS: (u16, u16) = (30, 72);
/// The CSS pixels one column stands for where a form sets its floors in
/// columns, as ADR-159 does a bar-line's: [`Look::default`]'s 16 px cell at
/// scale 2 ([`Look::in_columns`]).
pub const COLUMN_CSS: f32 = 8.0;
/// The least scale the engine paints at (its `check_scale` refuses less),
/// which [`Look::in_columns`] never goes below.
pub const MIN_SCALE: f32 = 0.5;
/// Most cards in one row.
pub const MAX_CARDS: usize = 4;
/// Most rows in a dashboard.
pub const MAX_ROWS: usize = 4;
/// Most cards one call draws on one picture.
pub const MAX_TILES: usize = 8;

impl Look {
    /// Columns the terminal leaves for cards: its width less a margin.
    #[must_use]
    pub fn room(&self) -> u16 {
        self.term_cols.saturating_sub(8)
    }

    /// The narrowest card in columns: the floor of [`CARD_COLS`], or the
    /// engine's narrowest tile when that is wider.
    #[must_use]
    pub fn min_cols(&self) -> u16 {
        let engine =
            f64::from(tiles_engine::MIN_WIDTH) * f64::from(self.scale) / f64::from(self.cell_px.0);
        let engine =
            u16::try_from(whole((engine - 0.01).ceil(), u32::from(u16::MAX))).unwrap_or(u16::MAX);
        engine.max(CARD_COLS.0)
    }

    /// A card's width in columns: what its form and rows ask for, within the
    /// terminal's room and [`CARD_COLS`] (or `fit.max` where the form opts in
    /// to wider single cards).
    #[must_use]
    pub fn card_cols(&self, fit: Fit) -> u16 {
        let cap = if fit.wide {
            CARD_COLS.1.max(fit.max)
        } else {
            CARD_COLS.1
        };
        fit.ideal.min(self.room()).min(cap).max(self.min_cols())
    }

    /// A width in columns as CSS pixels.
    #[must_use]
    pub fn width_css(&self, cols: u16) -> f32 {
        f32::from(cols) * self.cell_px.0 / self.scale
    }

    /// The look a lone card of a form that sets its floors in columns
    /// (`wide_single`, the bar-line) is drawn with. Where a cell is narrower
    /// than [`COLUMN_CSS`] CSS pixels (iTerm2's 7 px cell at scale 1), the
    /// card is laid out [`COLUMN_CSS`] a column and painted that much
    /// smaller on the same cells, so it writes on every terminal what its
    /// floors promise in columns (ADR-159, amended 21 December 2026), though
    /// never below [`MIN_SCALE`], so a cell under 4 px is laid out at twice
    /// its own width a column; a wider cell keeps its look.
    #[must_use]
    pub fn in_columns(&self) -> Self {
        if self.cell_px.0 > 0.0 && self.width_css(1) < COLUMN_CSS {
            Self {
                scale: (self.cell_px.0 / COLUMN_CSS).max(MIN_SCALE),
                ..*self
            }
        } else {
            *self
        }
    }

    /// One cell's height in CSS pixels.
    #[must_use]
    pub fn cell_height_css(&self) -> f32 {
        self.cell_px.1 / self.scale
    }

    /// The most rows a card may take: the terminal's rows less
    /// [`REPLY_ROWS`] for the harness's input box and the reply's first
    /// lines, or half the rows in a short terminal. `None` when the terminal's
    /// rows are not known.
    #[must_use]
    pub fn card_rows(&self) -> Option<u16> {
        self.term_rows
            .map(|r| r.saturating_sub(REPLY_ROWS).max(r / 2).max(1))
    }
}

/// One card to draw: its intent, its width in columns, and the key path its
/// refusals name (empty for the call's own intent, `row[1]` for a card under
/// `row`).
#[derive(Debug, Clone, Copy)]
pub struct Tile<'a> {
    /// The intent.
    pub intent: &'a Intent,
    /// Width in columns.
    pub cols: u16,
    /// Where the intent sits in the call's arguments.
    pub key: &'a str,
}

/// A dashboard's heading: its title and the note its cards share (data
/// source, date range), drawn once above the cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    /// The dashboard's title.
    pub title: String,
    /// The shared note.
    pub note: Option<String>,
    /// The rows of its bar it gives back, at the cells it is painted on, so
    /// the dashboard stays within the rows a picture may cover
    /// ([`tiles_engine::Engine::short_heading`]).
    pub give: u16,
}

/// What one card on a picture shows, for the result text.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// The headline.
    pub title: String,
    /// The form drawn.
    pub form: String,
    /// One line per tooltip: the values the card shows.
    pub values: Vec<String>,
    /// What the engine left out of the intent rather than refusing it, one
    /// sentence each.
    pub notes: Vec<String>,
    /// Where its rows came from (`Omni`, `BigQuery`) when Tiles fetched
    /// them; `None` when the model sent them.
    pub fetched: Option<String>,
}

/// A drawn picture before it is saved.
#[derive(Debug, Clone, PartialEq)]
pub struct Painted {
    /// PNG bytes.
    pub png: Vec<u8>,
    /// Pixel size.
    pub width_px: u32,
    /// Pixel size.
    pub height_px: u32,
    /// Columns and rows the picture covers.
    pub cells: (u16, u16),
    /// Each card, in the order drawn: row by row, left to right.
    pub faces: Vec<Face>,
    /// The entrance as PNGs at half the picture's resolution, ending with
    /// the settled picture at that resolution; empty when [`Look::frames`]
    /// is 0.
    pub frames: Vec<Vec<u8>>,
    /// Milliseconds from one entrance frame to the next.
    pub frame_ms: u32,
}

/// The narrow interface to the engine.
pub trait Painter {
    /// The forms, for the schema and the tool description.
    fn forms(&self) -> Vec<FormEntry>;
    /// How wide a card of the intent's form wants to be, alone or (`among`)
    /// as one of several cards: a scorecard among others is compact and
    /// asks only for its form's narrowest width.
    ///
    /// # Errors
    ///
    /// The intent names no form.
    fn fit(&self, intent: &Intent, among: bool) -> Result<Fit, IntentError>;
    /// Corrects what the intent asks of its form where the card then shows
    /// no wrong number, noting each change in `intent.notes`.
    fn mend(&self, _intent: &mut Intent) {}
    /// Whether the intent's form is a scorecard (one headline number),
    /// which a dashboard puts in its top rows.
    fn scorecard(&self, _intent: &Intent) -> bool {
        false
    }
    /// Whether the intent's form is a table, which the pane never sets
    /// narrower than its form's own minimum (ADR-204).
    fn table(&self, _intent: &Intent) -> bool {
        false
    }
    /// Whether the intent's form draws a measure along its periods as a
    /// line, the chart the pane puts under its scorecards (ADR-204).
    fn trend(&self, _intent: &Intent) -> bool {
        false
    }
    /// The narrowest tile the intent can be as a scorecard among others on
    /// the pane, in CSS pixels; 0 for any other form, or where the painter
    /// measures none.
    fn tile(&self, _intent: &Intent) -> u16 {
        0
    }
    /// Draws validated intents as one picture: the heading, when there is
    /// one, then rows top to bottom, each row's cards left to right, placed
    /// by [`board::place`](crate::board::place).
    ///
    /// # Errors
    ///
    /// An intent breaks a form rule (a refusal the model can fix), or the
    /// engine failed.
    fn paint(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<Painted, Refusal>;
    /// The columns and rows [`Painter::paint`] would cover with the same
    /// arguments, with no pixels drawn. A painter that can lay out a
    /// picture without painting it measures it so.
    ///
    /// # Errors
    ///
    /// As [`Painter::paint`].
    fn cells(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<(u16, u16), Refusal> {
        self.paint(rows, heading, look).map(|p| p.cells)
    }
}

/// A call read for `tiles pane` (ADR-063, ADR-065): its intents in the
/// order asked, mended, with their rows: the rows the call holds, or the
/// rows `fetch` read from Omni or a warehouse, which stay in this
/// process's memory (ADR-027).
#[derive(Debug, Clone)]
pub struct Call {
    /// The intents, in the order asked.
    pub intents: Vec<Intent>,
    /// Each card's request as asked, before its rows were fetched, so the
    /// pane can ask its source again for a drill.
    pub requests: Vec<Request>,
    /// Where each card's rows came from (`Omni`, `BigQuery`) when Tiles
    /// fetched them; `None` when the call holds them.
    pub origins: Vec<Option<String>>,
    /// The dashboard heading, when the call asks for one.
    pub heading: Option<Heading>,
    keys: Vec<String>,
    shape: Vec<usize>,
}

/// Which data sources a call's cards ask for rows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Asks {
    /// A card names an Omni topic.
    pub omni: bool,
    /// A card names a warehouse query.
    pub warehouse: bool,
}

/// The data sources the cards of call `json` ask, read as the chart tool
/// reads it and asking none of them.
///
/// # Errors
///
/// The call breaks a rule.
pub fn call_asks(json: &str) -> Result<Asks, IntentError> {
    let asked = request::requests(json)?;
    let mut asks = Asks::default();
    for (_, r) in asked.rows.iter().flatten() {
        asks.omni |= r.omni().is_some();
        asks.warehouse |= r.warehouse().is_some();
    }
    Ok(asks)
}

/// The dashboard title and the cards of call `json` in the order drawn,
/// read as the chart tool reads it and asking no source anything.
///
/// # Errors
///
/// The call breaks a rule.
pub fn call_requests(json: &str) -> Result<(Option<String>, Vec<Request>), IntentError> {
    let asked = request::requests(json)?;
    let cards = asked.rows.into_iter().flatten().map(|(_, r)| r).collect();
    Ok((asked.heading.map(|h| h.title), cards))
}

impl Call {
    /// Reads a call as the chart tool does, fetching the rows of each card
    /// that names an Omni topic or a warehouse query through `fetch`.
    ///
    /// # Errors
    ///
    /// The call breaks a rule, or a source refused or failed.
    pub fn read(json: &str, painter: &dyn Painter, fetch: &Fetch<'_>) -> Result<Self, Refusal> {
        Self::read_naming(json, painter, fetch).map_err(|(_, refusal)| refusal)
    }

    /// [`Call::read`], a refusal with the place, in the order asked, of the
    /// card whose rows or intent it is about; none for one about the call
    /// as a whole. The pane says why on that card (ADR-220).
    ///
    /// # Errors
    ///
    /// The call breaks a rule, or a source refused or failed.
    pub fn read_naming(
        json: &str,
        painter: &dyn Painter,
        fetch: &Fetch<'_>,
    ) -> Result<Self, (Option<usize>, Refusal)> {
        let mut asked = request::requests(json).map_err(|e| (None, Refusal::Intent(e)))?;
        let shape: Vec<usize> = asked.rows.iter().map(Vec::len).collect();
        let rows = std::mem::take(&mut asked.rows);
        let requests = rows.iter().flatten().map(|(_, r)| r.clone()).collect();
        let (keys, intents, tables) =
            request::load_naming(rows, painter, fetch).map_err(|(at, e)| (Some(at), e))?;
        let mut intents = intents;
        request::label(&mut intents, asked.heading.as_mut(), &tables);
        let origins = tables
            .iter()
            .map(|t| t.as_ref().map(|f| f.origin.clone()))
            .collect();
        Ok(Self {
            intents,
            requests,
            origins,
            heading: asked.heading,
            keys,
            shape,
        })
    }

    /// Lays out and places every card for `look`, as the chart tool would
    /// with these `intents` (the call's own, or the same cards with their
    /// rows filtered): the cards, and for each one after the heading the
    /// index of its intent.
    ///
    /// # Errors
    ///
    /// An intent breaks a form rule.
    pub fn lay_out(
        &self,
        intents: &[Intent],
        painter: &EnginePainter,
        look: &Look,
    ) -> Result<(Laid, Vec<usize>), Refusal> {
        let asks = request::asks(intents, &self.keys, &self.shape, painter, look)?;
        let plan = crate::board::plan(&asks, look);
        let rows: Vec<Vec<Tile<'_>>> = plan
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|(i, cols)| Tile {
                        intent: &intents[*i],
                        cols: *cols,
                        key: &self.keys[*i],
                    })
                    .collect()
            })
            .collect();
        let laid = painter.lay_out(&rows, self.heading.as_ref(), look)?;
        let order = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
        Ok((laid, order))
    }

    /// Lays out and places every card for the interactive pane (ADR-070):
    /// as [`Call::lay_out`] does, but over the pane's width less
    /// [`PANE_MARGIN`] columns each side, arranged as the pane arranges a
    /// page ([`crate::board::plan_pane`]): by kind, on the grid's tracks,
    /// every line the whole width. The heading is laid out as the pane
    /// draws it, each card is moved right by the margin, a page of several
    /// cards is set dense, and a page too tall for `view` rows has its
    /// plots shortened until it fits ([`EnginePainter::lay_out_pane`],
    /// ADR-221).
    ///
    /// # Errors
    ///
    /// An intent breaks a form rule.
    pub fn lay_out_pane(
        &self,
        intents: &[Intent],
        painter: &EnginePainter,
        look: &Look,
        view: Option<u16>,
    ) -> Result<(Laid, Vec<usize>), Refusal> {
        let mut asks = request::asks(intents, &self.keys, &self.shape, painter, look)?;
        for (ask, intent) in asks.iter_mut().flatten().zip(intents) {
            ask.tile = painter.tile(intent);
        }
        let room = look.term_cols.saturating_sub(2 * PANE_MARGIN).max(1);
        let plan = crate::board::plan_pane(&asks, look, room);
        let rows: Vec<Vec<Tile<'_>>> = plan
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|(i, cols)| Tile {
                        intent: &intents[*i],
                        cols: *cols,
                        key: &self.keys[*i],
                    })
                    .collect()
            })
            .collect();
        let mut laid = painter.lay_out_pane(&rows, self.heading.as_ref(), look, view)?;
        for card in &mut laid.cards {
            card.at.0 = card.at.0.saturating_add(PANE_MARGIN);
            card.x += look.width_css(PANE_MARGIN);
        }
        laid.cells.0 = laid.cells.0.saturating_add(2 * PANE_MARGIN);
        let order = plan.rows.iter().flatten().map(|(i, _)| *i).collect();
        Ok((laid, order))
    }
}

/// Columns the interactive pane leaves empty on each side of its cards.
pub const PANE_MARGIN: u16 = 2;

/// The query an intent's rows come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query<'a> {
    /// An Omni topic (ADR-008).
    Omni(&'a OmniSource),
    /// A warehouse `SELECT` (ADR-031).
    Warehouse(&'a WarehouseSource),
    /// A file inside the working folder (ADR-170).
    File(&'a FileSource),
}

/// Rows a data source fetched for one card.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    /// The rows.
    pub table: Table,
    /// Where they came from, as a chart result names it: `Omni`, `BigQuery`.
    pub origin: String,
    /// What the user should know about the fetch, one sentence each, with
    /// no row value in any: the build a model was read from, the bytes the
    /// query scanned, a cut. They join the card's notes.
    pub notes: Vec<String>,
    /// Where the rows were read from, in a few words for the card itself,
    /// such as `dev build · personal_ada.fct_payments · built 2 h ago`: the
    /// subtitle of a lone card that has none, and the note of a dashboard
    /// that has none when every fetched card shares it, so a card read from
    /// the wrong build shows it.
    pub label: Option<String>,
}

impl Fetched {
    /// Rows fetched from Omni, with nothing to note.
    #[must_use]
    pub fn omni(table: Table) -> Self {
        Self {
            table,
            origin: "Omni".to_string(),
            notes: Vec::new(),
            label: None,
        }
    }
}

/// Fetches the rows a query names. The [`Instant`] is when the tool call
/// began, so the cards of one call share one time budget.
pub type Fetch<'a> = dyn Fn(Query<'_>, Instant) -> Result<Fetched, String> + 'a;

/// Why no card was drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// The intent breaks a rule; the model can fix and retry.
    Intent(IntentError),
    /// Omni refused or failed; the message carries no secret (ADR-008).
    Omni(String),
    /// The warehouse refused or failed; the message carries no secret and
    /// no row value (ADR-031).
    Warehouse(String),
    /// The file was refused or could not be read; the message names the
    /// key and the fix, with no row value and no path (ADR-170).
    File(String),
    /// The engine failed.
    Internal(String),
    /// The cache failed.
    Cache(Failure),
}

impl Refusal {
    /// The refusal for a line the user's own command prints: a cache failure
    /// names its file, which the refusal itself, read by the model, does not
    /// (ADR-013).
    #[must_use]
    pub fn to_person(&self) -> String {
        match self {
            Refusal::Cache(e) => format!("tiles: {}", e.to_person()),
            _ => self.to_string(),
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refusal::Intent(e) => write!(f, "{e}"),
            Refusal::Omni(e) => write!(f, "omni: {e}"),
            Refusal::Warehouse(e) => write!(f, "warehouse: {e}"),
            Refusal::File(e) => write!(f, "{e}"),
            Refusal::Internal(e) => write!(f, "tiles: {e}"),
            Refusal::Cache(e) => write!(f, "tiles: {e}"),
        }
    }
}

/// An intent error under `key`, so a refusal names the card in a row; one
/// about a card as a whole names the card alone.
#[must_use]
pub fn within(key: &str, e: IntentError) -> IntentError {
    if key.is_empty() {
        e
    } else if e.key == tiles_intent::ARGUMENTS {
        IntentError {
            key: key.to_string(),
            ..e
        }
    } else {
        IntentError {
            key: format!("{key}.{}", e.key),
            ..e
        }
    }
}

/// A saved picture: one card, or several cards drawn together.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// Six hex digits, the id the placeholder block and the add-ons use.
    pub id: String,
    /// The saved PNG.
    pub path: PathBuf,
    /// PNG bytes.
    pub png: Vec<u8>,
    /// The block's headline: the card's title, or every card's joined.
    pub title: String,
    /// Columns and rows the picture covers.
    pub cells: (u16, u16),
    /// Columns and rows of the block the model copies: the picture's, or
    /// in a session that draws each card as text ([`Look::text`]) those of
    /// its text.
    pub block: (u16, u16),
    /// In a session that draws each card as text ([`Look::text`]), the
    /// card's text holds a character the text card cannot show
    /// ([`tiles_term::compose::sink::text::kept`]): it takes the text
    /// route instead, with no block, so the model writes its title and
    /// values in the person's own script.
    pub text_route: bool,
    /// In a session that draws each card as text ([`Look::text`]), the card
    /// keeps its block and the terminal draws its one line, its title and
    /// where it is, in the block's place (ADR-244); false where it takes the
    /// text route or the session draws pictures.
    pub drawn_as_text: bool,
    /// `tiles open` shows the card in a window of its own ([`Look::window`]).
    pub window: bool,
    /// Pixel size.
    pub size_px: (u32, u32),
    /// Each card on the picture.
    pub faces: Vec<Face>,
    /// The dashboard's title on the picture, when the call gave one and the
    /// picture kept it ([`Card::unheaded`]).
    pub heading: Option<String>,
    /// Lines of cards on the picture.
    pub lines: usize,
    /// Whether cards asked for side by side went on more lines because a
    /// row did not fit, and the sentences that say so.
    pub stacked: Option<String>,
    /// What Tiles changed in the dashboard's heading rather than refusing
    /// it, one sentence each.
    pub notes: Vec<String>,
    /// The sentence that says the picture was drawn without the dashboard's
    /// heading, where it was: true of the picture alone, since the pane
    /// lays the call out itself (ADR-203).
    pub unheaded: Option<String>,
    /// The dashboard's title, when the call gave one, kept or not on the
    /// picture: the pane shows it whatever the picture did (ADR-203).
    pub dashboard: Option<String>,
}

impl Card {
    /// The forms drawn, joined.
    #[must_use]
    pub fn forms(&self) -> String {
        let forms: Vec<&str> = self.faces.iter().map(|f| f.form.as_str()).collect();
        forms.join(", ")
    }
}

/// A pixel or cell count from a finite float: rounded, and clamped to
/// `0..=max` so no cast can wrap.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to the target's range first.
fn whole(x: f64, max: u32) -> u32 {
    if x.is_finite() {
        x.round().clamp(0.0, f64::from(max)) as u32
    } else {
        0
    }
}

/// What one call asks for: rows of cards, each card with the key path its
/// refusals name, and the dashboard's heading.
struct Asked {
    rows: Vec<Vec<(String, Request)>>,
    heading: Option<Heading>,
    /// What was changed in the heading, one sentence each.
    notes: Vec<String>,
}

/// A picture drawn from one call, before it is saved.
struct Drawn {
    art: Painted,
    stacked: Option<String>,
    /// What was changed in the heading, one sentence each.
    notes: Vec<String>,
    /// That the picture was drawn without the heading, where it was.
    unheaded: Option<String>,
    /// The dashboard's title the call gave, kept or not on the picture.
    dashboard: Option<String>,
    /// The rows fetched for each card, in call order; `None` for a card
    /// whose rows the model sent.
    tables: Vec<Option<Fetched>>,
    /// The dashboard's title, when the call asked for one.
    heading: Option<String>,
    /// Lines the cards went on.
    lines: usize,
}

/// The cells a picture covers, at least one by one and at most
/// [`tiles_term::block::MAX_ROWS`] tall.
fn cells_of(art: &Painted) -> (u16, u16) {
    (
        art.cells.0.max(1),
        art.cells.1.clamp(1, tiles_term::block::MAX_ROWS),
    )
}

/// The chart call's `pane` key (ADR-203), taken out of `args` so the call
/// reads and is saved as any chart call: whether the call asks to open in
/// the pane beside the terminal instead of the conversation. It is read at
/// the top level of the call alone. Left out, `false` and `null` are the
/// same.
///
/// # Errors
///
/// The key holds anything else.
pub fn pane_key(args: &mut serde_json::Value) -> Result<bool, IntentError> {
    use serde_json::Value;
    let Some(call) = args.as_object_mut() else {
        return Ok(false);
    };
    match call.remove(PANE_KEY) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(pane)) => Ok(pane),
        Some(_) => Err(IntentError::new(
            PANE_KEY,
            "must be true or false",
            "send pane: true to open the cards in the pane beside this terminal, or leave it out",
        )),
    }
}

/// The chart call's key that asks for the pane ([`pane_key`]).
pub const PANE_KEY: &str = "pane";

/// The note of a card whose call asked for the pane ([`pane_key`]) where
/// there is none to open, a build without the pane or `tiles card`: it was
/// drawn inline as if the key had not been sent (ADR-203).
#[must_use]
pub fn no_pane_note(card: &Card) -> String {
    format!(
        "Tiles has no pane to open here, so the {} drawn here.",
        if card.faces.len() == 1 {
            "chart is"
        } else {
            "cards are"
        }
    )
}

/// The note of a card whose call asked for the pane ([`pane_key`]) in a
/// session `tiles run` did not start, whose server has the pane but opens
/// it only through `pane_open`, which asks: it was drawn inline as if the
/// key had not been sent, and `pane_open` takes its id (ADR-203).
#[must_use]
pub fn pane_only_under_run_note(card: &Card) -> String {
    let (drawn, them) = if card.faces.len() == 1 {
        ("chart is", "it")
    } else {
        ("cards are", "them")
    };
    format!(
        "The pane key opens the pane only in a session tiles run started, so the {drawn} drawn \
         here; pane_open with this card's id opens {them} in the pane."
    )
}

/// Gives card `id`, saved for no session ([`Look::session`]), to the `tiles
/// run` session `session`, so its wrapper draws it as any card of its own:
/// a card made for the pane that no pane came up for (ADR-203). The
/// geometry is written again, which the wrapper reads as a new card's.
///
/// # Errors
///
/// When the geometry cannot be read or written.
pub fn give_to_session(cache: &Cache, id: &str, session: u64) -> Result<(), Failure> {
    let Some(mut meta) = cache.read_meta(id).filter(serde_json::Value::is_object) else {
        return Err(Failure::at(
            "the card's geometry",
            &cache.meta_path(id),
            |file| format!("cannot read {file}"),
        ));
    };
    meta["session"] = format!("{session:016x}").into();
    cache.write_meta(id, &meta)
}

/// Makes a card from the tool's arguments: parse, fetch, size, draw, save.
/// A call of several cards is refused without a dashboard title that can
/// be seen (ADR-202).
/// The call and the geometry are saved beside the card and the rows fetched
/// from Omni or a warehouse stay in this process's memory ([`Cache::hold`]),
/// so [`retheme`] can draw it again in another theme without fetching twice
/// (ADR-027).
///
/// # Errors
///
/// A [`Refusal`] naming what went wrong.
pub fn make(
    json: &str,
    painter: &dyn Painter,
    fetch: &Fetch<'_>,
    cache: &Cache,
    look: &Look,
) -> Result<Card, Refusal> {
    let drawn = draw_new(json, painter, fetch, look)?;
    let call = serde_json::from_str::<serde_json::Value>(json).unwrap_or_default();
    save(&call, drawn, cache, look)
}
