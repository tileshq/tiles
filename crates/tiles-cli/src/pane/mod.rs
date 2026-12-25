//! `tiles pane <chart.json|card id|dashboard file>`: the interactive
//! dashboard pane (ADR-063, ADR-065). It draws the cards of a chart call as
//! the chart tool takes it, of a card the chart tool drew, or of a
//! dashboard `--save` wrote (ADR-198), with their rows: the rows
//! the call holds, or rows fetched from Omni or a warehouse through the
//! same source seam as an inline card, held in this process's memory only
//! (ADR-027).
//!
//! It takes the whole terminal in the alternate screen and raw mode, lays
//! the cards out with the dashboard planner over the pane's whole width,
//! every line on the same edges, on a page of the theme's colour, and
//! sends each card as its own kitty picture. Hovering a mark sends one small
//! picture over its card, the mark's outline and its tooltip. What the user
//! picks is one [`state::State`] every card is laid out from: a click on a
//! mark focuses its value on every card that holds it, in the accent and
//! named in the heading (ADR-070), a click on a legend entry
//! hides its series, `s` sorts the card under the pointer, `d` drills into
//! the period under it by asking Omni for the next finer timeframe, `u`
//! goes back up and `r` clears it all; each sends only the cards whose
//! scene changed. A dashboard taller than the pane scrolls with the wheel,
//! the arrows, the page keys, Home and End, the heading with it and the
//! status line staying put; a resize lays everything out again. In a build
//! with debug assertions a fixture holding `"stress": "table"` draws a grid
//! of text that the wheel scrolls, to price a table before a table form
//! exists.
//!
//! Every byte to the terminal comes from `tiles_term::pane` and
//! `tiles_term::kitty`; input goes through `tiles_term::input`. The screen
//! is given back on every way out: `q`, Control-C or Control-D, SIGINT,
//! SIGTERM, SIGHUP or SIGQUIT, the end of input, an error, and a panic.

mod board;
mod saved;
mod screen;
mod scroll;
mod state;
#[cfg(test)]
mod state_properties;
#[cfg(test)]
mod tip_sweep;
mod trace;

use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tiles_engine::{Moment, Scene};
use tiles_intent::document::{self, Document};
use tiles_intent::{Intent, one_line};
use tiles_mcp::card::{Call, EnginePainter, Fetch, Look, Painter as _, Query, Tile};
use tiles_mcp::source::Source;
use tiles_term::detect::Terminal;
use tiles_term::input::{Event, Key, MouseKind, Parser};
use tiles_term::{kitty, pane};

use board::Slot;
use scroll::{Moves, Page};
use state::{Drilled, State};
use trace::Trace;

/// The command's usage line.
pub const USAGE: &str = "tiles pane <chart.json|card id> [--save <file>] [--trace <file>]";

/// Rows of the stress grid on screen at once.
const STRESS_ROWS: usize = 40;
/// Most stress grid rows a fixture may hold.
const STRESS_MAX_ROWS: usize = 10_000;
/// Most stress grid columns.
const STRESS_MAX_COLS: usize = 8;
/// First kitty image id the pane uses; each card has two, swapped on
/// every redraw so the old picture goes only once the new one is placed.
const FIRST_ID: u32 = 7_000_000;
/// The hover overlay's two image ids for the ring; its tooltip takes each
/// one's id plus [`TIP_OFFSET`].
const OVERLAY_IDS: [u32; 2] = [6_999_990, 6_999_991];
const TIP_OFFSET: u32 = 2;
/// The page colour's image id: three by three pixels, the middle one
/// stretched over the window ([`kitty::fill`]).
const PAGE_ID: u32 = 6_999_980;
/// Stacking order of the page: below -1,073,741,824, kitty's line under
/// which a picture goes beneath cells that have a background colour of
/// their own, so the status line's key caps show over it.
const Z_PAGE: i32 = -1_073_741_825;
const Z_CARD: i32 = 1;
const Z_OVERLAY: i32 = 2;
/// The placement id every card's picture is placed as, so placing it
/// again moves it.
const PLACEMENT: u32 = 1;
/// The status line's hint before anything is picked, and its short form
/// for a narrow pane.
const HINT: &str = "   click a mark to focus it · click a legend entry to hide it";
const SHORT_HINT: &str = "   click to focus";
/// The keys at the right of the status line, and for a narrow pane with
/// tighter gaps and without `u`, which only a drilled card answers.
const KEYS: [(&str, &str); 5] = [
    (" q ", " quit  "),
    (" r ", " reset  "),
    (" s ", " sort  "),
    (" d ", " drill  "),
    (" u ", " up"),
];
const KEYS_NARROW: [(&str, &str); 4] = [
    (" q ", " quit "),
    (" r ", " reset "),
    (" s ", " sort "),
    (" d ", " drill"),
];
/// How long the start-up probe waits for the terminal's replies.
const PROBE_WAIT: Duration = Duration::from_millis(500);
/// How often `--trace` samples memory and CPU time.
const SAMPLE_EVERY: Duration = Duration::from_secs(1);

/// The command line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Args {
    fixture: String,
    /// Where `--save` writes the dashboard (ADR-198).
    save: Option<PathBuf>,
    trace: Option<PathBuf>,
}

/// Why the pane's words name no one call to show.
const TAKES_ONE: &str = "pane takes one chart file or card id";

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut fixture = None;
    let mut save = None;
    let mut trace = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--save" => {
                let file = it.next().filter(|f| !f.is_empty() && *f != "-");
                if save.is_some() {
                    return Err("--save takes one file".into());
                }
                save = Some(PathBuf::from(file.ok_or("--save needs a file")?.as_str()));
            }
            "--trace" => {
                trace = Some(PathBuf::from(
                    it.next().ok_or("--trace needs a file")?.as_str(),
                ));
            }
            "-" => {
                return Err(
                    "the pane reads the keyboard on standard input; pass the call as a file".into(),
                );
            }
            flag if flag.starts_with('-') => return Err(crate::help::unexpected("pane", flag)),
            path if fixture.is_none() => fixture = Some(path.to_string()),
            _ => return Err(TAKES_ONE.into()),
        }
    }
    Ok(Args {
        fixture: fixture.ok_or(TAKES_ONE)?,
        save,
        trace,
    })
}

/// The call `input` names, its name on the status line, and the saved
/// dashboard it came from: a file's contents, the call a saved dashboard
/// draws, read strictly (ADR-198), or the call a card was drawn from when
/// `input` is no file but a card id.
fn read_call(input: &str) -> Result<(String, String, Option<Document>), String> {
    if !std::path::Path::new(input).exists() && tiles_term::block::is_card_id(input) {
        let cache = crate::serve::open_cache()?;
        let json = tiles_mcp::card::saved_call(&cache, input)?;
        return Ok((json, format!("card {input}"), None));
    }
    let text = crate::read_input_within(input, document::MAX_DOCUMENT_BYTES)?;
    let name = std::path::Path::new(input)
        .file_name()
        .map_or_else(|| input.to_string(), |n| n.to_string_lossy().into_owned());
    if saved::is_document(&text) {
        let doc = Document::read(&text).map_err(|e| format!("{name}: {e}"))?;
        return Ok((doc.to_call(), name, Some(doc)));
    }
    if text.len() > tiles_intent::MAX_PAYLOAD_BYTES {
        return Err(format!(
            "{}: larger than the {} byte limit; send fewer rows",
            tiles_intent::ARGUMENTS,
            tiles_intent::MAX_PAYLOAD_BYTES
        ));
    }
    Ok((text, name, None))
}

/// Picks on `content` what `doc` saved as focused and hidden, unless the
/// cards cannot be drawn so; then a note says the pane shows them as the
/// call has them.
fn restore(content: &mut Content, doc: &Document, painter: &EnginePainter) -> Option<String> {
    let Content::Dashboard {
        call, shown, state, ..
    } = content
    else {
        return None;
    };
    let next = saved::state_of(&doc.placed_view(), call.intents.len());
    if next.is_empty() {
        return None;
    }
    let wanted = next.apply(&call.intents, painter.engine().forms());
    if call
        .lay_out_pane(&wanted, painter, &Look::default())
        .is_err()
    {
        return Some(
            "The pane cannot draw what the file saved as focused and hidden, so it shows \
             every card as the call has it."
                .into(),
        );
    }
    *shown = wanted;
    *state = next;
    None
}

/// What the pane shows.
#[allow(clippy::large_enum_variant)] // One value per pane, made once.
enum Content {
    /// A chart call's cards, drawn from `state` as `shown`, the page
    /// standing at `page`.
    Dashboard {
        call: Call,
        shown: Vec<Intent>,
        state: State,
        page: Page,
    },
    /// The text grid, scrolled `offset` rows down its rows.
    Stress {
        header: Vec<String>,
        rows: Vec<Vec<String>>,
        offset: usize,
    },
}

/// Reads a call, fetching the rows it names through `fetch`; in a build
/// with debug assertions, the stress grid when it holds
/// `"stress": "table"`.
fn content(json: &str, painter: &EnginePainter, fetch: &Fetch<'_>) -> Result<Content, String> {
    if cfg!(debug_assertions) {
        let value: Option<serde_json::Value> = serde_json::from_str(json).ok();
        if let Some(v) = value.as_ref().filter(|v| v.get("stress").is_some()) {
            return stress(v);
        }
    }
    let call = Call::read(json, painter, fetch).map_err(|e| e.to_string())?;
    Ok(Content::Dashboard {
        shown: call.intents.clone(),
        call,
        state: State::default(),
        page: Page::default(),
    })
}

/// What the cards `content` shows read from their rows rather than from
/// what the call says, such as a last row drawn as a waterfall's closing
/// total (ADR-135), as one note for the status line at the first frame.
fn read_note(content: &Content, painter: &EnginePainter) -> Option<String> {
    let Content::Dashboard { shown, .. } = content else {
        return None;
    };
    let mut notes: Vec<String> = Vec::new();
    for note in shown.iter().flat_map(|i| painter.engine().read_notes(i)) {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    (!notes.is_empty()).then(|| notes.join(" "))
}

fn stress(v: &serde_json::Value) -> Result<Content, String> {
    if v["stress"] != "table" {
        return Err("stress: the only stress scene is \"table\"".into());
    }
    let strings = |v: &serde_json::Value, key: &str| -> Result<Vec<String>, String> {
        v.as_array()
            .ok_or_else(|| format!("{key} must be a list of text"))?
            .iter()
            .map(|c| {
                c.as_str()
                    .map(tiles_intent::text::sanitize)
                    .ok_or_else(|| format!("{key} must be a list of text"))
            })
            .collect()
    };
    let header = strings(&v["columns"], "columns")?;
    if !(1..=STRESS_MAX_COLS).contains(&header.len()) {
        return Err(format!("columns: 1 to {STRESS_MAX_COLS} columns"));
    }
    let rows = v["rows"]
        .as_array()
        .ok_or("rows must be a list of rows")?
        .iter()
        .map(|r| strings(r, "each row"))
        .collect::<Result<Vec<_>, _>>()?;
    if rows.is_empty() || rows.len() > STRESS_MAX_ROWS {
        return Err(format!("rows: 1 to {STRESS_MAX_ROWS} rows"));
    }
    Ok(Content::Stress {
        header,
        rows,
        offset: 0,
    })
}

/// The pane's whole state.
struct App<'a> {
    painter: EnginePainter,
    /// Fetches a drill's rows through the source seam.
    fetch: &'a Fetch<'a>,
    content: Content,
    look: Look,
    /// The terminal detected at start, for reading a new cell size.
    terminal: Terminal,
    /// One cell in device pixels.
    cell: (u16, u16),
    /// The terminal's rows and columns.
    size: (u16, u16),
    /// Whether mouse reports are in pixels (mode 1016).
    pixels: bool,
    /// How a scroll shows a card moved, and each slot's picture's size in
    /// pixels as sent.
    moves: Moves,
    sizes: Vec<(u32, u32)>,
    slots: Vec<Slot>,
    /// Each slot's image id on screen.
    ids: Vec<u32>,
    /// Each slot whose picture the terminal may have dropped: kitty frees
    /// every picture with no placement when it frees one (`d=I`), so a
    /// card out of view then is sent again when it comes back.
    lost: Vec<bool>,
    /// The hover overlay on screen.
    overlay: Option<Overlay>,
    /// The pointer's last place in device pixels, which the keys act at.
    pointer: Option<(u32, u32)>,
    /// The fixture's name, for the status line.
    name: String,
    /// A note for the status line, such as a card that refused its rows.
    note: Option<String>,
    trace: Arc<Trace>,
    update: u64,
}

/// The hover overlay on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Overlay {
    /// Its slot and hover target.
    target: (usize, usize),
    /// Its ring's image id; the tooltip's is this plus [`TIP_OFFSET`].
    id: u32,
    /// The tooltip's top in device pixels from its tile's top, which a
    /// scroll that keeps the mark under the pointer keeps.
    tip: i64,
}

/// Where an overlay's tooltip may go, in device pixels from its tile's
/// top.
#[derive(Debug, Clone, Copy)]
enum TipAt {
    /// Where the engine puts it, else on a spot where it shows whole, else
    /// held to the view's edge: for a hover or a click.
    Any,
    /// Where it shows whole, else nowhere: after a scroll brings a new
    /// mark under the pointer.
    Whole,
    /// Here, where it was, when it shows whole there, else nowhere: after
    /// a scroll that keeps the mark under the pointer, so it moves exactly
    /// with the page.
    Kept(i64),
}

/// One update's bytes, and what the trace says about it.
struct Update {
    bytes: Vec<u8>,
    cards: usize,
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::fast(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}

impl App<'_> {
    fn engine(&self) -> &tiles_engine::Engine {
        self.painter.engine()
    }

    /// Rows the cards may cover: all but the status line.
    fn card_rows(&self) -> u16 {
        self.size.0.saturating_sub(1)
    }

    fn base_look(&self) -> Look {
        Look {
            term_cols: self.size.1,
            term_rows: None,
            cell_px: (f32::from(self.cell.0), f32::from(self.cell.1)),
            frames: 0,
            session: None,
            ..self.look
        }
    }

    /// Lays every card out again for the pane's size.
    fn lay_out(&mut self) -> Result<(), String> {
        let look = self.base_look();
        self.look = look;
        let scale = look.scale;
        self.slots = match &self.content {
            Content::Dashboard {
                call, shown, state, ..
            } => {
                let (laid, order) = call
                    .lay_out_pane(shown, &self.painter, &look)
                    .map_err(|e| e.to_string())?;
                let mut order = order.into_iter();
                laid.cards
                    .into_iter()
                    .map(|c| {
                        let intent = c.align.and_then(|_| order.next());
                        let scene = match intent {
                            Some(k) => self.treat(&shown[k], c.scene, state.focus.as_ref()),
                            None => c.scene,
                        };
                        Slot {
                            intent,
                            align: c.align,
                            at: c.at,
                            cells: c.cells,
                            hits: tiles_engine::hit::hit_map(&scene, scale),
                            legend: self.painter.engine().legend(&scene, scale),
                            scene,
                        }
                    })
                    .collect()
            }
            Content::Stress { .. } => {
                let scene = self.stress_scene()?;
                let rows = cell_rows(scene.height, look.cell_height_css());
                vec![Slot {
                    intent: None,
                    align: None,
                    at: (0, 0),
                    cells: (look.term_cols.saturating_sub(1).max(1), rows),
                    hits: Vec::new(),
                    legend: Vec::new(),
                    scene,
                }]
            }
        };
        self.ids = (0..self.slots.len())
            .map(|i| FIRST_ID + 2 * u32::try_from(i).unwrap_or(0))
            .collect();
        self.sizes = vec![(0, 0); self.slots.len()];
        self.lost = vec![false; self.slots.len()];
        self.overlay = None;
        let (rows, view) = (scroll::page_rows(&self.slots), self.card_rows());
        if let Content::Dashboard { page, .. } = &mut self.content {
            page.clamp(rows, view);
        }
        if let Some(scene) = self.heading_scene() {
            self.slots[0].scene = scene;
        }
        Ok(())
    }

    /// The heading slot's scene for the state as it stands, the focused
    /// value's chip on it (ADR-070); `None` when the pane has no heading.
    fn heading_scene(&self) -> Option<Scene> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return None;
        };
        let heading = call.heading.as_ref()?;
        let slot = self
            .slots
            .first()
            .filter(|s| s.intent.is_none() && s.align.is_none())?;
        let opts = tiles_engine::Options {
            // The width the painter laid the heading out at.
            width: slot.scene.width,
            theme: self.look.theme,
            cell_height: Some(self.look.cell_height_css().clamp(1.0, 200.0)),
        };
        let chip = state.focus.as_ref().map(|f| tiles_engine::pane::Chip {
            column: &f.column,
            value: &f.value,
        });
        Some(
            self.engine()
                .pane_heading(&heading.title, heading.note.as_deref(), chip, &opts),
        )
    }

    /// The page: the theme's page colour stretched over the whole window
    /// under the text and the cards ([`kitty::fill`]).
    fn page_bytes(&self) -> Vec<u8> {
        let c = self.engine().tokens().palette(self.look.theme).page();
        let mut out = pane::move_to(0, 0).into_bytes();
        out.extend(kitty::fill(
            PAGE_ID,
            [c.r, c.g, c.b, 255],
            self.size.1.max(1),
            self.size.0.max(1),
            Z_PAGE,
        ));
        out
    }

    fn stress_scene(&self) -> Result<Scene, String> {
        let Content::Stress {
            header,
            rows,
            offset,
        } = &self.content
        else {
            return Err("not the stress scene".into());
        };
        let shown: Vec<Vec<String>> = (0..STRESS_ROWS.min(rows.len()))
            .map(|i| rows[(offset + i) % rows.len()].clone())
            .collect();
        let look = self.base_look();
        let width = look
            .width_css(look.term_cols.saturating_sub(1).max(1))
            .clamp(tiles_engine::MIN_WIDTH, tiles_engine::MAX_WIDTH);
        self.engine()
            .text_grid(
                header,
                &shown,
                &tiles_engine::Options {
                    width,
                    theme: look.theme,
                    cell_height: Some(look.cell_height_css().clamp(1.0, 200.0)),
                },
            )
            .map_err(|e| e.to_string())
    }

    /// How far down its page the dashboard stands; a stress grid stands
    /// at its top.
    fn page(&self) -> Page {
        match &self.content {
            Content::Dashboard { page, .. } => *page,
            Content::Stress { .. } => Page::default(),
        }
    }

    /// The rows of slot `i` in view above the status line.
    fn shown(&self, i: usize) -> Option<scroll::Shown> {
        let slot = &self.slots[i];
        if slot.at.0 >= self.size.1 {
            return None;
        }
        scroll::shown(
            slot.at.1,
            slot.cells.1,
            self.page().offset,
            self.card_rows(),
        )
    }

    /// The bytes that send slot `i` as image `id` and show its rows in
    /// view: a dashboard card's whole picture, placed in part, where a
    /// scroll places it again ([`Moves::Place`]), else a picture of those rows alone, or
    /// nothing when none of it shows.
    fn card_bytes(&mut self, i: usize, id: u32) -> Result<Vec<u8>, String> {
        let place = self.moves == Moves::Place && matches!(self.content, Content::Dashboard { .. });
        let off_right = self.slots[i].at.0 >= self.size.1;
        if off_right || (self.shown(i).is_none() && !place) {
            return Ok(Vec::new());
        }
        let frame = self
            .engine()
            .frame_at(&self.slots[i].scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        let width = u32::try_from(frame.width).unwrap_or(0);
        let height = u32::try_from(frame.height).unwrap_or(0);
        let rgba = tiles_term::image::Rgba::new(width, height, frame.rgba)
            .ok_or("the engine drew a frame of the wrong size")?;
        self.sizes[i] = (width, height);
        if place {
            let mut out = kitty::transmit_rgba_zlib(id, width, height, &zlib(&rgba.data));
            self.lost[i] = false;
            out.extend(self.place_bytes(i, id));
            return Ok(out);
        }
        let Some((row, crop)) = self.rect(i) else {
            return Ok(Vec::new());
        };
        let rgba = rgba.rows(crop.y, crop.h);
        let mut out = pane::move_to(row, self.slots[i].at.0).into_bytes();
        out.extend(kitty::show_rgba_zlib(
            id,
            rgba.width,
            rgba.height,
            &zlib(&rgba.data),
            kitty::Placement {
                placement: PLACEMENT,
                x_px: 0,
                y_px: 0,
                z: Z_CARD,
            },
        ));
        Ok(out)
    }

    /// The view row and the part of slot `i`'s picture, as last drawn,
    /// that show its rows in view.
    fn rect(&self, i: usize) -> Option<(u16, kitty::Crop)> {
        let shown = self.shown(i)?;
        Some((shown.row, scroll::rect(shown, self.sizes[i], self.cell.1)?))
    }

    /// The bytes that place the rows in view of slot `i`'s picture, sent
    /// whole as image `id`, with a source rectangle: no pixels; empty when
    /// none of it shows.
    fn place_bytes(&self, i: usize, id: u32) -> Vec<u8> {
        let Some((row, crop)) = self.rect(i) else {
            return Vec::new();
        };
        let mut out = pane::move_to(row, self.slots[i].at.0).into_bytes();
        out.extend(kitty::place_rect(
            id,
            kitty::Placement {
                placement: PLACEMENT,
                x_px: 0,
                y_px: 0,
                z: Z_CARD,
            },
            crop,
        ));
        out
    }

    /// The status line (ADR-070): the pane and what it shows, what the
    /// user picked or a hint, any note, and the keys at the right, in the
    /// theme's colours.
    fn status_bytes(&self) -> Vec<u8> {
        let pal = self.engine().tokens().palette(self.look.theme);
        let rgb = |c: tiles_engine::color::Rgba| [c.r, c.g, c.b];
        let (ink, muted) = (rgb(pal.ink), rgb(pal.muted));
        let picked = rgb(pal.accent.mix(pal.ink, 0.45));
        let mut texts: Vec<(String, [u8; 3])> = vec![(format!(" · {}", self.name), muted)];
        match &self.content {
            Content::Dashboard { state, shown, .. } if !state.is_empty() => {
                // The value itself shows only as pixels, in the heading's
                // chip: no label from a card's rows is terminal text.
                if let Some(s) = &state.focus {
                    let n = board::focused(shown, &s.value);
                    let cards = if n == 1 { "card" } else { "cards" };
                    texts.push((format!("   1 value focused, {n} {cards}"), picked));
                }
                let levels: usize = state.drills.values().map(Vec::len).sum();
                if levels > 0 {
                    texts.push((format!("  drilled {levels}"), muted));
                }
                let hidden: usize = state
                    .hidden
                    .values()
                    .map(std::collections::BTreeSet::len)
                    .sum();
                if hidden > 0 {
                    texts.push((format!("  {hidden} hidden"), muted));
                }
                if !state.sorts.is_empty() {
                    texts.push((format!("  {} sorted", state.sorts.len()), muted));
                }
            }
            Content::Stress { offset, rows, .. } => {
                texts.push((
                    format!(
                        "   rows {}–{} of {}, wheel scrolls",
                        offset + 1,
                        (offset + STRESS_ROWS.min(rows.len()) - 1) % rows.len() + 1,
                        rows.len()
                    ),
                    muted,
                ));
            }
            Content::Dashboard { .. } => texts.push((HINT.into(), muted)),
        }
        if let Some(note) = &self.note {
            texts.push((format!("   {note}"), ink));
        }
        let inset = " ".repeat(usize::from(tiles_mcp::card::PANE_MARGIN));
        let mut left = vec![
            pane::Span::new(&inset, muted),
            pane::Span {
                bold: true,
                ..pane::Span::new("tiles pane", ink)
            },
        ];
        left.extend(texts.iter().map(|(t, c)| pane::Span::new(t, *c)));
        let keys = |wide: bool| -> &[(&str, &str)] {
            match (&self.content, wide) {
                (Content::Dashboard { .. }, true) => &KEYS,
                (Content::Dashboard { .. }, false) => &KEYS_NARROW,
                (Content::Stress { .. }, _) => &KEYS[..1],
            }
        };
        let key_spans = |wide: bool| {
            let mut right = Vec::new();
            for (key, label) in keys(wide) {
                right.push(pane::Span {
                    bg: Some(rgb(pal.grid)),
                    ..pane::Span::new(key, ink)
                });
                right.push(pane::Span::new(label, muted));
            }
            right.push(pane::Span::new(&inset, muted));
            right
        };
        // A narrow pane shortens the hint, then the gaps between the keys,
        // before it gives up the keys.
        let chars =
            |spans: &[pane::Span<'_>]| spans.iter().map(|s| s.text.chars().count()).sum::<usize>();
        let fits = |l: &[pane::Span<'_>], r: &[pane::Span<'_>]| {
            chars(l) + 2 + chars(r) < usize::from(self.size.1)
        };
        let mut right = key_spans(true);
        if !fits(&left, &right)
            && let Some(hint) = left.iter_mut().find(|s| s.text == HINT)
        {
            hint.text = SHORT_HINT;
        }
        if !fits(&left, &right) {
            right = key_spans(false);
        }
        pane::status_spans(self.size.0.saturating_sub(1), self.size.1, &left, &right).into_bytes()
    }

    fn begin(&mut self, kind: &str) -> u64 {
        self.update += 1;
        self.trace
            .line("begin", format_args!("update={} kind={kind}", self.update));
        self.update
    }

    /// Ends an update with the cursor at the start of the last row, where
    /// a window that shrinks next finds it: Ghostty 1.4.0 showed nothing
    /// after a shrink with the cursor higher up.
    fn end_update(&self, bytes: &mut Vec<u8>) {
        bytes.extend(pane::move_to(self.size.0.saturating_sub(1), 0).as_bytes());
        bytes.extend(pane::END_UPDATE.as_bytes());
    }

    /// Every card from nothing: the first frame and after a resize.
    fn draw_all(&mut self, kind: &str) -> Result<Update, String> {
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        bytes.extend(pane::CLEAR.as_bytes());
        bytes.extend(self.page_bytes());
        let mut cards = 0;
        for i in 0..self.slots.len() {
            cards += usize::from(self.draw_card(i, self.ids[i], kind, &mut bytes)?);
        }
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Update { bytes, cards })
    }

    /// Adds slot `i`'s [`App::card_bytes`] as image `id` to `bytes`, and
    /// traces it as drawn when there are any. Returns whether there were.
    fn draw_card(
        &mut self,
        i: usize,
        id: u32,
        kind: &str,
        bytes: &mut Vec<u8>,
    ) -> Result<bool, String> {
        let card = self.card_bytes(i, id)?;
        if card.is_empty() {
            return Ok(false);
        }
        bytes.extend(card);
        self.trace.line(
            "draw",
            format_args!("update={} kind={kind} card={i}", self.update),
        );
        Ok(true)
    }

    /// Slot `i` drawn again as its other image id, the old one deleted once
    /// the new one is placed. With [`Moves::Place`] one with no row in view
    /// is not sent: it is left lost, for a scroll to send. Returns whether
    /// its picture was sent.
    fn replace(&mut self, i: usize, kind: &str, bytes: &mut Vec<u8>) -> Result<bool, String> {
        let old = self.ids[i];
        let new = if old % 2 == FIRST_ID % 2 {
            old + 1
        } else {
            old - 1
        };
        let sent = if self.moves == Moves::Place && self.shown(i).is_none() {
            self.lost[i] = true;
            false
        } else {
            self.draw_card(i, new, kind, bytes)?
        };
        bytes.extend(self.delete(old));
        self.ids[i] = new;
        Ok(sent)
    }

    /// The slot and the hover target under device pixel `x`, `y`, read from
    /// the hit maps of the scenes on screen.
    fn target(&self, x: u32, y: u32) -> Option<(usize, usize)> {
        scroll::hit(&self.slots, self.cell, self.page(), self.card_rows(), x, y)
    }

    /// The slot under device pixel `x`, `y` on the page as it stands, and
    /// the pixel inside it.
    fn slot_at(&self, x: u32, y: u32) -> Option<(usize, (i32, i32))> {
        scroll::slot_at(&self.slots, self.cell, self.page(), self.card_rows(), x, y)
    }

    /// Places the overlay for `target` as the other overlay id, or none,
    /// and deletes the old one once the new one is placed. After a scroll
    /// (`scrolled`), its tooltip stays where it was on the tile while the
    /// same mark is under the pointer, and a new mark's goes only where it
    /// shows whole; else the hover goes: a tooltip held to the view's edge
    /// or moved to another spot would not move with its mark.
    fn set_overlay(
        &mut self,
        target: Option<(usize, usize)>,
        kind: &str,
        scrolled: bool,
        bytes: &mut Vec<u8>,
    ) -> Result<(), String> {
        let old = self.overlay.take();
        if let Some((s, h)) = target {
            let id = if old.map(|o| o.id) == Some(OVERLAY_IDS[0]) {
                OVERLAY_IDS[1]
            } else {
                OVERLAY_IDS[0]
            };
            let at = match old {
                Some(o) if scrolled && o.target == (s, h) => TipAt::Kept(o.tip),
                _ if scrolled => TipAt::Whole,
                _ => TipAt::Any,
            };
            if let Some((placed, tip)) = self.overlay_bytes(s, h, id, kind, at)? {
                bytes.extend(placed);
                self.overlay = Some(Overlay {
                    target: (s, h),
                    id,
                    tip,
                });
            }
        }
        if let Some(old) = old {
            bytes.extend(self.delete(old.id));
            bytes.extend(self.delete(old.id + TIP_OFFSET));
        }
        Ok(())
    }

    /// The bytes that free image `id`, each slot with no rows placed then
    /// marked lost: kitty frees those pictures with it.
    fn delete(&mut self, id: u32) -> Vec<u8> {
        for i in 0..self.slots.len() {
            if self.rect(i).is_none() {
                self.lost[i] = true;
            }
        }
        kitty::delete(id)
    }

    /// The pointer at device pixel `x`, `y`: the overlay for the mark under
    /// it, or none; `None` when that is what the screen already shows.
    fn hover(&mut self, x: u32, y: u32) -> Result<Option<Update>, String> {
        let target = self.target(x, y);
        if target == self.overlay.map(|o| o.target) {
            return Ok(None);
        }
        self.begin("hover");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        self.set_overlay(target, "hover", false, &mut bytes)?;
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards: 0 }))
    }

    /// The bytes that place the overlay for mark `h` of slot `s` as image
    /// `id`, its tooltip where `at` allows, and the tooltip's top from the
    /// tile's; `None` when nothing of it is placed.
    fn overlay_bytes(
        &self,
        s: usize,
        h: usize,
        id: u32,
        kind: &str,
        at: TipAt,
    ) -> Result<Option<(Vec<u8>, i64)>, String> {
        let slot = &self.slots[s];
        let scale = self.look.scale;
        let (hint, focused) = self.hint(slot, &slot.hits[h]);
        let pointer_x = self.pointer.map(|(x, _)| {
            #[allow(clippy::cast_precision_loss)] // Pixel coordinates far below 2^24.
            let dx = x as f32 - f32::from(slot.at.0) * f32::from(self.cell.0);
            dx / scale
        });
        let cue = tiles_engine::pane::Cue {
            pointer_x,
            hint: hint.as_deref(),
            focused,
        };
        let overlay = self.engine().hover(&slot.scene, &slot.hits[h], scale, cue);
        let tile = i64::from(slot.at.1) - i64::from(self.page().offset);
        let Some(band) = scroll::band(tile, slot.cells.1, self.card_rows(), self.cell.1) else {
            return Ok(None);
        };
        let (ring, tip) = (
            self.piece_rgba(&overlay.ring)?,
            self.piece_rgba(&overlay.tip)?,
        );
        let ring_top = i64::from(overlay.ring.top);
        // The engine places the tooltip on the whole card, inside its
        // border: in a tile the view cuts, it goes where it shows whole, a
        // quarter cell clear of the ring, inside the border where it can.
        let inner = tiles_engine::pane::inside(&slot.scene, self.engine().tokens().card.border);
        #[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
        let inside = (
            (inner.top * scale).floor() as i64,
            (inner.bottom * scale).ceil() as i64,
        );
        let (tip_at, tip_ring, gap) = (
            i64::from(overlay.tip.top),
            (ring_top, ring_top + i64::from(ring.height)),
            i64::from(self.cell.1 / 4),
        );
        let height = i64::from(tip.height);
        let tip_top = match at {
            TipAt::Kept(top) if scroll::shows_whole(top, height, band) => top,
            TipAt::Kept(_) => return Ok(None),
            TipAt::Whole => match scroll::tip_spot(tip_at, height, tip_ring, band, inside, gap) {
                Some(top) => top,
                None => return Ok(None),
            },
            TipAt::Any => scroll::tip_top(tip_at, height, tip_ring, band, inside, gap),
        };
        let ring = self.piece_bytes(slot, (overlay.ring.left, ring_top), &ring, band, id);
        let tip = self.piece_bytes(
            slot,
            (overlay.tip.left, tip_top),
            &tip,
            band,
            id + TIP_OFFSET,
        );
        self.trace.line(
            "draw",
            format_args!("update={} kind={kind} card=overlay", self.update),
        );
        let Some(mut out) = ring else {
            return Ok(None);
        };
        out.extend(tip.unwrap_or_default());
        Ok(Some((out, tip_top)))
    }

    /// An overlay piece's picture.
    fn piece_rgba(
        &self,
        piece: &tiles_engine::pane::Piece,
    ) -> Result<tiles_term::image::Rgba, String> {
        let frame = self
            .engine()
            .frame_at(&piece.scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        tiles_term::image::Rgba::new(
            u32::try_from(frame.width).unwrap_or(0),
            u32::try_from(frame.height).unwrap_or(0),
            frame.rgba,
        )
        .ok_or_else(|| "the engine drew a frame of the wrong size".to_string())
    }

    /// The picture `rgba` of an overlay piece placed over `slot` as image
    /// `id`, its top left at `left`, `top` device pixels from the tile's,
    /// cut to the tile's `band` in view, as the card is; `None` when none
    /// of it is in view.
    fn piece_bytes(
        &self,
        slot: &Slot,
        (left, top): (i32, i64),
        rgba: &tiles_term::image::Rgba,
        band: (i64, i64),
        id: u32,
    ) -> Option<Vec<u8>> {
        let (from, to) = (top.max(band.0), (top + i64::from(rgba.height)).min(band.1));
        if from >= to {
            return None;
        }
        let rgba = rgba.rows(
            u32::try_from(from - top).ok()?,
            u32::try_from(to - from).ok()?,
        );
        let (cw, ch) = (i64::from(self.cell.0), i64::from(self.cell.1));
        let x = i64::from(slot.at.0) * cw + i64::from(left);
        let tile = i64::from(slot.at.1) - i64::from(self.page().offset);
        let y = tile * ch + from;
        let (col, row) = (x.div_euclid(cw), y.div_euclid(ch));
        let (Ok(col), Ok(row)) = (u16::try_from(col), u16::try_from(row)) else {
            return None;
        };
        let mut out = pane::move_to(row, col).into_bytes();
        out.extend(kitty::show_rgba_zlib(
            id,
            rgba.width,
            rgba.height,
            &zlib(&rgba.data),
            kitty::Placement {
                placement: PLACEMENT,
                x_px: u16::try_from(x.rem_euclid(cw)).unwrap_or(0),
                y_px: u16::try_from(y.rem_euclid(ch)).unwrap_or(0),
                z: Z_OVERLAY,
            },
        ));
        Some(out)
    }

    /// What a click on `hit` in `slot` would do, for the tooltip's foot:
    /// focus its value, or clear the focus when that value is focused; and
    /// whether it is, which rings the mark in the full accent.
    fn hint(&self, slot: &Slot, hit: &tiles_engine::hit::Hit) -> (Option<String>, bool) {
        let Content::Dashboard { shown, state, .. } = &self.content else {
            return (None, false);
        };
        let picked = slot
            .intent
            .zip(hit.row)
            .and_then(|(card, row)| board::pick(shown, card, row, self.engine().forms()));
        match picked {
            Some(p) if state.focuses(&p) => (Some("click again to clear".to_string()), true),
            Some(p) => (Some(format!("click to focus {}", p.value)), false),
            None => (None, false),
        }
    }

    /// The card under device pixel `x`, `y`, as its intent's index.
    fn card_at(&self, x: u32, y: u32) -> Option<usize> {
        self.slot_at(x, y).and_then(|(s, _)| self.slots[s].intent)
    }

    /// The card and the row of the mark under device pixel `x`, `y`.
    fn mark_at(&self, x: u32, y: u32) -> Option<(usize, usize)> {
        self.slot_at(x, y).and_then(|(s, (dx, dy))| {
            let slot = &self.slots[s];
            let hit = board::hit_index(&slot.hits, dx, dy)?;
            Some((slot.intent?, slot.hits[hit].row?))
        })
    }

    /// The card and the series of the legend entry under device pixel `x`,
    /// `y`.
    fn legend_at(&self, x: u32, y: u32) -> Option<(usize, String)> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return None;
        };
        let (s, (dx, dy)) = self.slot_at(x, y)?;
        let slot = &self.slots[s];
        let entry = board::legend_index(&slot.legend, dx, dy)?;
        let card = slot.intent?;
        let name =
            state::legend_series(state.base(&call.intents, card)?, &slot.legend[entry].label)?;
        Some((card, name))
    }

    /// A left click at `x`, `y`: on a legend entry, hide or show its series;
    /// on a mark, focus its value on every card, or clear the focus when it
    /// is focused already or the click hit no mark.
    fn click(&mut self, x: u32, y: u32) -> Result<Option<Update>, String> {
        let Content::Dashboard {
            call, shown, state, ..
        } = &self.content
        else {
            return Ok(None);
        };
        let mut next = state.clone();
        if let Some((card, name)) = self.legend_at(x, y) {
            return match next.toggle(&call.intents, card, &name) {
                Ok(()) => self.restate(next, "click", None).map(Some),
                Err(e) => Ok(Some(self.say("click", e))),
            };
        }
        let picked = self
            .mark_at(x, y)
            .and_then(|(card, row)| board::pick(shown, card, row, self.engine().forms()));
        next.focus = match picked {
            Some(p) if !state.focuses(&p) => Some(p),
            _ if state.focus.is_none() => return Ok(None),
            _ => None,
        };
        self.restate(next, "click", None).map(Some)
    }

    /// `s`: steps the sort of the card under the pointer.
    fn sort(&mut self) -> Result<Option<Update>, String> {
        let Content::Dashboard { shown, state, .. } = &self.content else {
            return Ok(None);
        };
        let Some(card) = self.pointer.and_then(|(x, y)| self.card_at(x, y)) else {
            return Ok(Some(
                self.say("sort", "point at a card, then press s".into()),
            ));
        };
        let mut next = state.clone();
        match next.sort(&shown[card], card) {
            Ok(order) => {
                let note = format!(
                    "{}: {}",
                    shown[card].title,
                    order.map_or("its own order", state::Order::name)
                );
                self.restate(next, "sort", Some(note)).map(Some)
            }
            Err(e) => Ok(Some(self.say("sort", e))),
        }
    }

    /// `d`: drills the card under the pointer into the period of the mark
    /// under it, asking the card's source for the next finer timeframe.
    /// Only the drilled card changes; the rows outside the period are
    /// dropped as they arrive.
    fn drill(&mut self) -> Result<Option<Update>, String> {
        let Content::Dashboard {
            call, shown, state, ..
        } = &self.content
        else {
            return Ok(None);
        };
        let Some((card, row)) = self.pointer.and_then(|(x, y)| self.mark_at(x, y)) else {
            return Ok(Some(
                self.say("drill", "point at a period, then press d".into()),
            ));
        };
        let planned = plan_drill(call, shown, state, card, row);
        let mut next = state.clone();
        let (request, mut within, title) = match planned {
            Ok(p) => p,
            Err(e) => return Ok(Some(self.say("drill", e))),
        };
        let (wait, note) = drill_words(&title, &request);
        let wait = self.say("drill", wait);
        self.send("drill", &wait)?;
        let intent = match drilled(self.fetch, &self.painter, &request, &within) {
            Ok(i) => i,
            Err(e) => return Ok(Some(self.say("drill", e))),
        };
        next.drills.entry(card).or_default().push(Drilled {
            request,
            within: within.pop().unwrap_or_default(),
            intent,
        });
        self.redraw_drill(next, card, Some(note))
    }

    /// `u`: takes the card under the pointer one drill level back up.
    fn undrill(&mut self) -> Result<Option<Update>, String> {
        let Content::Dashboard { state, .. } = &self.content else {
            return Ok(None);
        };
        let card = self.pointer.and_then(|(x, y)| self.card_at(x, y));
        let Some(card) = card.filter(|c| state.drills.contains_key(c)) else {
            return Ok(Some(
                self.say("drill", "point at a drilled card, then press u".into()),
            ));
        };
        let mut next = state.clone();
        if let Some(levels) = next.drills.get_mut(&card) {
            levels.pop();
            if levels.is_empty() {
                next.drills.remove(&card);
            }
        }
        self.redraw_drill(next, card, None)
    }

    /// Draws `next`, in which card `card` went one drill level down or up,
    /// when the card lays out at that level in its slot; else says so on
    /// the status line and changes nothing.
    fn redraw_drill(
        &mut self,
        next: State,
        card: usize,
        note: Option<String>,
    ) -> Result<Option<Update>, String> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return Ok(None);
        };
        let slot = self.slots.iter().find(|s| s.intent == Some(card));
        let laid = redrill(call, state, next, card, self.engine().forms(), |i| {
            slot.is_none_or(|s| self.lay(s, i).is_some())
        });
        match laid {
            Ok(next) => self.restate(next, "drill", note).map(Some),
            Err(e) => Ok(Some(self.say("drill", e))),
        }
    }

    /// `r`: clears everything picked.
    fn reset(&mut self) -> Result<Option<Update>, String> {
        match &self.content {
            Content::Dashboard { state, .. } if !state.is_empty() => {
                self.restate(State::default(), "reset", None).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// The status line with `note` on it, and nothing else changed.
    fn say(&mut self, kind: &str, note: String) -> Update {
        self.begin(kind);
        self.note = Some(note);
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Update { bytes, cards: 0 }
    }

    /// Draws `next`: lays out again each card whose intent it changes,
    /// sends those whose scene changed, and moves the overlay to the mark
    /// under the pointer in the new scenes, or deletes it when no mark is
    /// there. `note` goes on the status line after any card that refused.
    fn restate(
        &mut self,
        mut next: State,
        kind: &str,
        note: Option<String>,
    ) -> Result<Update, String> {
        let Content::Dashboard { call, state, .. } = &self.content else {
            return Err("not a dashboard".into());
        };
        let wanted = next.apply(&call.intents, self.engine().forms());
        let refocus = next.focus != state.focus;
        self.begin(kind);
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        let focus = next.focus.clone();
        let (intents, mut cards, refused) =
            self.relay(wanted, focus.as_ref(), refocus, &mut bytes)?;
        if self.note.is_none() {
            self.note = note;
        }
        if let Content::Dashboard {
            call, shown, state, ..
        } = &mut self.content
        {
            next.keep(state, &refused);
            *shown = intents;
            *state = next;
            state.check(call.intents.len());
        }
        if let Some(scene) = self.heading_scene().filter(|h| *h != self.slots[0].scene) {
            self.slots[0].scene = scene;
            cards += usize::from(self.replace(0, kind, &mut bytes)?);
        }
        let target = self.pointer.and_then(|(x, y)| self.target(x, y));
        self.set_overlay(target, kind, false, &mut bytes)?;
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Update { bytes, cards })
    }

    /// `intent` laid out in `slot` as the pane placed it there, or `None`
    /// when the engine refuses it or the slot holds no card.
    fn lay(&self, slot: &Slot, intent: &Intent) -> Option<Scene> {
        let look = self.look;
        let tile = Tile {
            intent,
            cols: slot.cells.0,
            key: "",
        };
        let align = tiles_engine::Align {
            min_height: f32::from(slot.cells.1) * look.cell_height_css(),
            ..slot.align?
        };
        self.painter.lay_card(&tile, &look, align).ok()
    }

    /// `scene`, drawn from `intent`, with the focus treatment (a ring round
    /// the focused mark, the other marks dimmed) when `focus` is the value
    /// its highlight names (ADR-070).
    fn treat(&self, intent: &Intent, scene: Scene, focus: Option<&board::Selection>) -> Scene {
        if focus.is_some_and(|f| intent.highlight.len() == 1 && intent.highlight[0] == f.value) {
            self.engine().pane_focus(&scene)
        } else {
            scene
        }
    }

    /// Lays out again each card whose intent `intents` changes, or every
    /// card when `refocus` says the focus changed, in its own
    /// slot, and sends those whose scene changed. A card that cannot be
    /// drawn with its focus, hidden series, sort or drill keeps its picture
    /// and its intent, and names itself on the status line. Returns the intents the cards now show, how many
    /// cards it sent, and the cards that refused.
    fn relay(
        &mut self,
        mut intents: Vec<Intent>,
        focus: Option<&board::Selection>,
        refocus: bool,
        bytes: &mut Vec<u8>,
    ) -> Result<(Vec<Intent>, usize, Vec<usize>), String> {
        let Content::Dashboard { shown, .. } = &self.content else {
            return Ok((intents, 0, Vec::new()));
        };
        let look = self.look;
        let mut changed = Vec::new();
        let mut refused = Vec::new();
        for (i, slot) in self.slots.iter().enumerate() {
            let (Some(k), Some(_)) = (slot.intent, slot.align) else {
                continue;
            };
            if intents[k] == shown[k] && !refocus {
                continue;
            }
            match self
                .lay(slot, &intents[k])
                .map(|s| self.treat(&intents[k], s, focus))
            {
                Some(scene) if scene != slot.scene => changed.push((i, scene)),
                Some(_) => {}
                None => refused.push(k),
            }
        }
        let titles: Vec<String> = refused
            .iter()
            .map(|&k| {
                intents[k] = shown[k].clone();
                intents[k].title.clone()
            })
            .collect();
        self.note = (!titles.is_empty()).then(|| {
            format!(
                "{} kept its picture: it cannot be drawn that way",
                titles.join(", ")
            )
        });
        let mut cards = 0;
        for (i, scene) in changed {
            self.slots[i].hits = tiles_engine::hit::hit_map(&scene, look.scale);
            self.slots[i].legend = self.painter.engine().legend(&scene, look.scale);
            self.slots[i].scene = scene;
            cards += usize::from(self.replace(i, "click", bytes)?);
        }
        Ok((intents, cards, refused))
    }

    /// The stress grid, or a dashboard ([`App::scroll_page`]), moved `by`
    /// rows.
    fn scroll(&mut self, by: isize) -> Result<Option<Update>, String> {
        let Content::Stress { rows, offset, .. } = &mut self.content else {
            return self.scroll_page(by);
        };
        let n = rows.len();
        *offset = (*offset + n).saturating_add_signed(by % isize::try_from(n).unwrap_or(1)) % n;
        self.begin("scroll");
        let scene = self.stress_scene()?;
        self.slots[0].scene = scene;
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        let cards = usize::from(self.replace(0, "scroll", &mut bytes)?);
        bytes.extend(self.status_bytes());
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards }))
    }

    /// The dashboard moved `by` rows down its page, stopping at both ends:
    /// each card whose rows in view changed shown again where it now
    /// stands, and the overlay moved with the page while the same mark is
    /// under the pointer, put on a new mark there, or taken away where its
    /// tooltip could not move with it; `None` when the page did not move.
    fn scroll_page(&mut self, by: isize) -> Result<Option<Update>, String> {
        let (rows, view) = (scroll::page_rows(&self.slots), self.card_rows());
        let was: Vec<_> = (0..self.slots.len()).map(|i| self.shown(i)).collect();
        let Content::Dashboard { page, .. } = &mut self.content else {
            return Ok(None);
        };
        if !page.by(by, rows, view) {
            return Ok(None);
        }
        self.begin("scroll");
        let mut bytes = pane::BEGIN_UPDATE.as_bytes().to_vec();
        let mut cards = 0;
        for (i, was) in was.into_iter().enumerate() {
            let now = self.shown(i);
            if now == was {
                continue;
            }
            match (self.moves, now) {
                (Moves::Place, Some(_)) if self.lost[i] => {
                    cards += usize::from(self.draw_card(i, self.ids[i], "scroll", &mut bytes)?);
                }
                (Moves::Place, Some(_)) => bytes.extend(self.place_bytes(i, self.ids[i])),
                (Moves::Place, None) => {
                    bytes.extend(kitty::delete_placement(self.ids[i], PLACEMENT));
                }
                (Moves::Recut, Some(_)) => {
                    cards += usize::from(self.replace(i, "scroll", &mut bytes)?);
                }
                (Moves::Recut, None) => bytes.extend(kitty::delete(self.ids[i])),
            }
        }
        let target = self.pointer.and_then(|(x, y)| self.target(x, y));
        self.set_overlay(target, "scroll", true, &mut bytes)?;
        self.end_update(&mut bytes);
        Ok(Some(Update { bytes, cards }))
    }

    /// The rows `event` scrolls what the pane shows: a stress grid a row
    /// an arrow or a wheel step and 40 a page key, a dashboard as
    /// [`scroll::rows_of`] has it.
    fn step(&self, event: &Event) -> Option<isize> {
        if let Content::Dashboard { .. } = self.content {
            return scroll::rows_of(event, self.card_rows());
        }
        match *event {
            Event::Mouse(m) if m.kind == MouseKind::ScrollDown => Some(1),
            Event::Mouse(m) if m.kind == MouseKind::ScrollUp => Some(-1),
            Event::Key(Key::Down) => Some(1),
            Event::Key(Key::Up) => Some(-1),
            Event::Key(Key::PageDown) => Some(40),
            Event::Key(Key::PageUp) => Some(-40),
            _ => None,
        }
    }

    /// Writes an update and traces its end.
    fn send(&self, kind: &str, update: &Update) -> Result<(), String> {
        self.trace.line(
            "writing",
            format_args!("update={} kind={kind}", self.update),
        );
        let mut out = std::io::stdout().lock();
        out.write_all(&update.bytes)
            .and_then(|()| out.flush())
            .map_err(|e| format!("cannot write to the terminal: {e}"))?;
        self.trace.line(
            "write",
            format_args!(
                "update={} kind={kind} bytes={} cards={}",
                self.update,
                update.bytes.len(),
                update.cards
            ),
        );
        if kind == "resize" {
            self.trace.raw(self.update, &update.bytes);
        }
        Ok(())
    }

    /// The pointer position in device pixels: as reported under mode 1016,
    /// else the middle of the reported cell.
    fn pixel(&self, x: u32, y: u32) -> (u32, u32) {
        if self.pixels {
            (x, y)
        } else {
            let (cw, ch) = (u32::from(self.cell.0), u32::from(self.cell.1));
            (
                x.saturating_mul(cw).saturating_add(cw / 2),
                y.saturating_mul(ch).saturating_add(ch / 2),
            )
        }
    }

    /// Acts on one batch of events read together. Motion reports coalesce
    /// to the last, and scroll steps to their sum, until a click, a key or
    /// a new cell size needs the screen as it is. `false` to quit.
    fn handle(&mut self, events: &[Event]) -> Result<bool, String> {
        let mut moved = None;
        let mut scrolled = 0isize;
        for event in events {
            if let Event::Mouse(m) = *event {
                // A wheel step reports where the pointer is, too.
                if matches!(
                    m.kind,
                    MouseKind::Move | MouseKind::ScrollUp | MouseKind::ScrollDown
                ) {
                    self.pointer = Some(self.pixel(m.x, m.y));
                }
                if m.kind == MouseKind::Move {
                    moved = Some((m.x, m.y));
                    continue;
                }
            }
            if let Some(step) = self.step(event) {
                scrolled = scrolled.saturating_add(step);
                continue;
            }
            self.flush(moved.take(), std::mem::take(&mut scrolled))?;
            let done = match *event {
                Event::Mouse(m) if m.kind == MouseKind::Press(0) => {
                    let (x, y) = self.pixel(m.x, m.y);
                    self.pointer = Some((x, y));
                    self.click(x, y)?.map(|u| ("click", u))
                }
                Event::Key(Key::Char('s')) => self.sort()?.map(|u| ("sort", u)),
                Event::Key(Key::Char('d')) => self.drill()?.map(|u| ("drill", u)),
                Event::Key(Key::Char('u')) => self.undrill()?.map(|u| ("drill", u)),
                Event::Key(Key::Char('r')) => self.reset()?.map(|u| ("reset", u)),
                Event::Key(Key::Home) => self.scroll_page(isize::MIN)?.map(|u| ("scroll", u)),
                Event::Key(Key::End) => self.scroll_page(isize::MAX)?.map(|u| ("scroll", u)),
                Event::Key(Key::Char('q') | Key::Interrupt | Key::EndOfInput) => return Ok(false),
                Event::CellSize { width, height } => {
                    let cell = cell_of(self.terminal, Some((width, height)), self.look.scale)
                        .unwrap_or(self.cell);
                    if cell != self.cell {
                        self.cell = cell;
                        self.resize()?;
                    }
                    None
                }
                _ => None,
            };
            if let Some((kind, u)) = done {
                self.send(kind, &u)?;
            }
        }
        self.flush(moved, scrolled)?;
        Ok(true)
    }

    /// Draws what coalesced: the scroll steps, then the last pointer place.
    fn flush(&mut self, moved: Option<(u32, u32)>, scrolled: isize) -> Result<(), String> {
        if scrolled != 0
            && let Some(u) = self.scroll(scrolled)?
        {
            self.send("scroll", &u)?;
        }
        if let Some((x, y)) = moved {
            let (x, y) = self.pixel(x, y);
            if let Some(u) = self.hover(x, y)? {
                self.send("hover", &u)?;
            }
        }
        Ok(())
    }

    fn resize(&mut self) -> Result<(), String> {
        self.begin("resize");
        self.lay_out()?;
        let u = self.draw_all("resize")?;
        self.send("resize", &u)
    }
}

/// The card a drill draws: `request`'s rows fetched through `fetch`, kept
/// only inside every period of `within`, and mended as the chart tool
/// mends a card. The rows outside are dropped as they arrive.
fn drilled(
    fetch: &Fetch<'_>,
    painter: &EnginePainter,
    request: &tiles_intent::Request,
    within: &[(String, String)],
) -> Result<Intent, String> {
    let source = request
        .omni()
        .ok_or("d drills only a card drawn from an Omni date field")?;
    let fetched = fetch(Query::Omni(source), Instant::now()).map_err(|e| format!("omni: {e}"))?;
    let mut intent = request
        .clone()
        .with_table(&fetched.table)
        .map(|i| state::inside(&i, within))
        .map_err(|e| e.to_string())?;
    if intent.table.rows.is_empty() {
        return Err("Omni has no rows inside that period".into());
    }
    intent.notes.extend(fetched.notes);
    painter.mend(&mut intent);
    Ok(intent)
}

/// `next`, in which card `card` went one drill level down or up from
/// `state`, without the selection made on that card, when `draws` accepts
/// the card it then draws; else the note that the card cannot be drawn.
fn redrill(
    call: &Call,
    state: &State,
    mut next: State,
    card: usize,
    forms: &[tiles_engine::Form],
    draws: impl FnOnce(&Intent) -> bool,
) -> Result<State, String> {
    next.redrilled(state);
    let cards = next.apply(&call.intents, forms);
    let intent = cards.get(card).ok_or("no such card")?;
    if draws(intent) {
        Ok(next)
    } else {
        Err(format!(
            "{} kept its picture: it cannot be drawn at that period",
            intent.title
        ))
    }
}

/// What the status line says while a drill of the card titled `title`
/// asks for `request`'s rows, and once it draws them: the timeframe, never
/// the period, a label from the card's rows, which its subtitle shows as
/// pixels.
fn drill_words(title: &str, request: &tiles_intent::Request) -> (String, String) {
    let frame = request.fields.get("x").map_or("", |x| {
        x.rsplit('[').next().unwrap_or("").trim_end_matches(']')
    });
    (
        format!("{title}: asking Omni for the period by {frame}…"),
        format!("{title}: the period by {frame}"),
    )
}

/// A planned drill: the request, the periods, the card's title.
type Planned = (tiles_intent::Request, Vec<(String, String)>, String);

/// What a drill into row `row` of card `card` asks: the request with the
/// next finer timeframe, every period the card is inside (the new one
/// last, as a column and its label), and the card's title.
fn plan_drill(
    call: &Call,
    shown: &[Intent],
    state: &State,
    card: usize,
    row: usize,
) -> Result<Planned, String> {
    let levels = state.drills.get(&card).map_or(&[][..], Vec::as_slice);
    let from = levels
        .last()
        .map_or_else(|| call.requests.get(card), |d| Some(&d.request))
        .ok_or("no such card")?;
    let intent = shown.get(card).ok_or("no such card")?;
    let label = intent
        .column("x")
        .and_then(|c| intent.table.rows.get(row)?.get(c))
        .map(tiles_intent::Cell::label)
        .ok_or("no period under the pointer")?;
    let request = state::drill(from, &label)?;
    let mut within: Vec<(String, String)> = levels.iter().map(|d| d.within.clone()).collect();
    within.push((from.fields.get("x").cloned().unwrap_or_default(), label));
    Ok((request, within, intent.title.clone()))
}

/// One cell in device pixels, from the terminal's `CSI 16 t` reply or the
/// window size, read as start-up reads it.
fn cell_of(terminal: Terminal, reply: Option<(u16, u16)>, scale: f32) -> Option<(u16, u16)> {
    tiles_term::detect::cell_px(terminal, reply, screen::window_cell(), scale).map(|(c, _)| c)
}

/// The cells a height in CSS pixels covers, for cells `cell` CSS pixels
/// tall.
fn cell_rows(height: f32, cell: f32) -> u16 {
    let rows = (height / cell - 0.01).ceil();
    if rows.is_finite() && rows >= 1.0 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
        let r = rows.min(f32::from(u16::MAX)) as u16;
        r
    } else {
        1
    }
}

/// Runs `tiles pane` with the registered data `sources` and returns its
/// exit code.
pub fn main(args: &[String], sources: &[&dyn Source]) -> ExitCode {
    let started = Instant::now();
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(why) => return crate::help::Misuse::of("pane", why).exit(),
    };
    match run(&args, sources, started) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tiles pane: {}", one_line(&e));
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args, sources: &[&dyn Source], started: Instant) -> Result<(), String> {
    let (json, name, opened) = read_call(&args.fixture)?;
    let painter = EnginePainter::new()?;
    let fetcher = crate::serve::Fetcher::new(sources, crate::serve::own_login);
    let fetch = |query: Query<'_>, at: Instant| fetcher.fetch(query, at);
    let mut content = content(&json, &painter, &fetch)?;
    let restored = opened
        .as_ref()
        .and_then(|doc| restore(&mut content, doc, &painter));
    let note = restored.or_else(|| read_note(&content, &painter));
    // Saved before the screen is taken, so a card that cannot be saved or a
    // file that cannot be written is said in plain words.
    let mut saving = match (&args.save, &content) {
        (None, _) => None,
        (Some(path), Content::Dashboard { state, .. }) => {
            Some(saved::Saving::start(path, &json, opened.as_ref(), state)?)
        }
        (Some(_), Content::Stress { .. }) => {
            return Err("the stress grid is no dashboard, so it cannot be saved".into());
        }
    };
    let raw = std::env::var_os("TILES_TRACE_RAW")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from);
    let trace = Arc::new(Trace::open(args.trace.as_deref(), started)?.raw_to(raw)?);
    let signals = screen::Signals::register()?;
    let screen = screen::Screen::take()?;
    let probed = screen.probe(PROBE_WAIT);
    let look = tiles_mcp::look_from_env(&crate::serve::env);
    let size = screen::size();
    let env = |k: &str| std::env::var(k).ok();
    let terminal = tiles_term::detect::detect(&env, None).map_or(Terminal::Unknown, |d| d.terminal);
    let cell = cell_of(terminal, probed.cell, look.scale).unwrap_or((16, 32));
    let mut setup = pane::MOUSE.to_string();
    if probed.pixels {
        setup.push_str(pane::PIXEL_MOUSE);
    }
    screen::write(setup.as_bytes())?;
    trace.line(
        "start",
        format_args!(
            "terminal={} pixels={} cell={}x{} scale={}",
            terminal.name(),
            if probed.pixels { "yes" } else { "no" },
            cell.0,
            cell.1,
            look.scale
        ),
    );
    trace::sample(Arc::clone(&trace), SAMPLE_EVERY);
    let mut app = App {
        painter,
        fetch: &fetch,
        content,
        look,
        terminal,
        cell,
        size,
        pixels: probed.pixels,
        moves: Moves::of(terminal),
        sizes: Vec::new(),
        slots: Vec::new(),
        ids: Vec::new(),
        lost: Vec::new(),
        overlay: None,
        pointer: None,
        name,
        note,
        trace,
        update: 0,
    };
    app.begin("first");
    app.lay_out()?;
    let first = app.draw_all("first")?;
    app.send("first", &first)?;
    #[cfg(debug_assertions)]
    assert!(
        std::env::var_os("TILES_PANE_TEST_PANIC").is_none(),
        "TILES_PANE_TEST_PANIC: a panic after the first frame, to prove the screen comes back"
    );
    serve(&mut app, &signals, probed)?;
    drop(screen);
    // Saved again with what was focused and hidden, once the screen is
    // back, so a failure to write is seen.
    if let (Some(saving), Content::Dashboard { state, .. }) = (&mut saving, &app.content) {
        saving.write(state)?;
        println!(
            "tiles pane: saved the dashboard to {}",
            one_line(&saving.path().display().to_string())
        );
    }
    Ok(())
}

/// Reads input and signals until the pane ends.
fn serve(app: &mut App, signals: &screen::Signals, probed: screen::Probed) -> Result<(), String> {
    let mut parser = Parser::new();
    let mut events = Vec::new();
    loop {
        let ready = signals.wait();
        if ready.quit {
            break;
        }
        // Drawn again even at the same size: a terminal may have dropped
        // the pictures drawn while it resized.
        if ready.resize {
            app.size = screen::size();
            app.trace
                .line("winch", format_args!("size={}x{}", app.size.0, app.size.1));
            // A terminal that answered `CSI 16 t` answers again, and a new
            // cell size arrives as input; one that did not may report the
            // window in pixels.
            if probed.cell.is_some() {
                screen::write(pane::CELL_SIZE.as_bytes())?;
            } else {
                app.cell = cell_of(app.terminal, None, app.look.scale).unwrap_or(app.cell);
            }
            app.resize()?;
        }
        if ready.input {
            let Some(bytes) = screen::read()? else { break };
            events.clear();
            parser.feed(&bytes, &mut events);
            let reports = events
                .iter()
                .filter(|e| matches!(e, Event::Mouse(_)))
                .count();
            app.trace.line(
                "read",
                format_args!("bytes={} reports={reports}", bytes.len()),
            );
            if !app.handle(&events)? {
                break;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Args, TAKES_ONE, USAGE, cell_rows, parse_args};

    fn usage() -> String {
        TAKES_ONE.to_string()
    }

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn the_fixture_and_a_trace_file_are_read() {
        assert_eq!(
            parse_args(&args(&["d.json", "--trace", "t.txt"])),
            Ok(Args {
                fixture: "d.json".into(),
                save: None,
                trace: Some("t.txt".into())
            })
        );
        assert_eq!(
            parse_args(&args(&["d.json", "--save", "board.json"])),
            Ok(Args {
                fixture: "d.json".into(),
                save: Some("board.json".into()),
                trace: None
            })
        );
        assert!(parse_args(&args(&["a", "--save"])).is_err());
        assert!(parse_args(&args(&["a", "--save", "-"])).is_err());
        assert!(parse_args(&args(&["a", "--save", "b", "--save", "c"])).is_err());
        assert_eq!(parse_args(&args(&[])), Err(usage()));
        assert_eq!(parse_args(&args(&["a", "b"])), Err(usage()));
        assert!(parse_args(&args(&["a", "--trace"])).is_err());
        assert!(parse_args(&args(&["a", "--frames"])).is_err());
        assert!(
            parse_args(&args(&["-"]))
                .unwrap_err()
                .contains("standard input"),
            "standard input is the keyboard"
        );
    }

    #[test]
    fn a_height_covers_whole_cells() {
        assert_eq!(cell_rows(32.0, 16.0), 2);
        assert_eq!(cell_rows(33.0, 16.0), 3);
        assert_eq!(cell_rows(f32::NAN, 16.0), 1);
    }

    #[test]
    fn the_usage_text_names_the_pane() {
        // A build with the pane (this one, with debug assertions) lists it
        // with its help; a release build leaves it out (ADR-070).
        let text = crate::help::overview(&[]);
        assert!(text.contains("\n  tiles pane      "), "{text}");
        let help = crate::help::command("pane", &[]).unwrap();
        assert!(help.contains(&format!("usage: {USAGE}\n")), "{help}");
    }

    /// A column card of Lumen Coffee's orders by month, from Omni.
    const BY_MONTH: &str = r#"{"v":1,"form":"column","title":"July was the busiest month",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.created_at[month]","y":"orders.count"},"highlight":["2026-07-01"],
        "data":{"omni":{"topic":"orders","fields":["orders.created_at[month]","orders.count"],
        "sorts":[{"field":"orders.created_at[month]","desc":false}],"limit":6}}}"#;

    // ADR-065: a drill goes through the same source seam as the card, to
    // the replay server, which answers only the recorded requests.
    #[test]
    fn a_drill_asks_omni_for_the_next_timeframe_and_keeps_only_its_month() {
        use super::state::{Drilled, State};
        use super::{drilled, plan_drill};
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let forms = painter.engine().forms();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        assert_eq!(call.requests.len(), 1);
        assert!(call.requests[0].omni().is_some());
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let august = months
            .table
            .rows
            .iter()
            .position(|r| r[x].label() == "2026-08-01")
            .unwrap();

        let state = State::default();
        let (request, within, title) = plan_drill(&call, &call.intents, &state, 0, august).unwrap();
        assert_eq!(title, "July was the busiest month");
        assert_eq!(
            within,
            [(
                "orders.created_at[month]".to_string(),
                "2026-08-01".to_string()
            )]
        );
        // The status line names the timeframe, never the month: a label
        // from the card's rows, which its subtitle draws as pixels.
        let (wait, note) = super::drill_words(&title, &request);
        assert_eq!(
            wait,
            "July was the busiest month: asking Omni for the period by week…"
        );
        assert_eq!(note, "July was the busiest month: the period by week");
        let weeks = drilled(&fetch, &painter, &request, &within).unwrap();
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
        let w = weeks.column("x").unwrap();
        let labels: Vec<String> = weeks.table.rows.iter().map(|r| r[w].label()).collect();
        assert_eq!(
            labels,
            [
                "2026-07-27",
                "2026-08-03",
                "2026-08-10",
                "2026-08-17",
                "2026-08-24"
            ],
            "August's weeks only, the one July shares included"
        );
        assert_eq!(weeks.subtitle.as_deref(), Some("2026-08-01 by week"));
        assert!(
            weeks.highlight.is_empty(),
            "July is not among August's weeks"
        );

        // The drilled card is what the state draws, and a second drill
        // starts from its request.
        let mut state = state;
        state.drills.entry(0).or_default().push(Drilled {
            request,
            within: within[0].clone(),
            intent: weeks.clone(),
        });
        assert_eq!(
            state.apply(&call.intents, forms),
            std::slice::from_ref(&weeks)
        );
        let (deeper, within, _) = plan_drill(&call, &[weeks], &state, 0, 1).unwrap();
        assert_eq!(deeper.fields["x"], "orders.created_at[date]");
        assert_eq!(within.len(), 2);
        assert_eq!(within[1].1, "2026-08-03");
    }

    #[test]
    fn a_drill_after_a_click_draws_the_drilled_period_and_a_refusal_keeps_the_level() {
        use super::board;
        use super::state::{Drilled, State};
        use super::{drilled, plan_drill, redrill};
        use tiles_intent::Intent;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Look, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let forms = painter.engine().forms();
        let look = Look::default();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let august = months
            .table
            .rows
            .iter()
            .position(|r| r[x].label() == "2026-08-01")
            .unwrap();

        let clicked = State {
            focus: board::pick(&call.intents, 0, august, forms),
            ..State::default()
        };
        let shown = clicked.apply(&call.intents, forms);
        assert_eq!(shown[0].highlight, ["2026-08-01"]);
        let (request, mut within, _) = plan_drill(&call, &shown, &clicked, 0, august).unwrap();
        let weeks = drilled(&fetch, &painter, &request, &within).unwrap();
        let mut next = clicked.clone();
        next.drills.entry(0).or_default().push(Drilled {
            request,
            within: within.pop().unwrap(),
            intent: weeks.clone(),
        });

        let draws = |i: &Intent| {
            let mut all = call.intents.clone();
            all[0] = i.clone();
            call.lay_out(&all, &painter, &look).is_ok()
        };
        // Even before the selection is dropped, the month never reaches the
        // drilled card's highlight: its weeks still hold the month column,
        // but its form does not highlight by the month.
        let kept = next.apply(&call.intents, forms);
        assert_eq!(kept[0].highlight, Vec::<String>::new());
        assert!(
            draws(&kept[0]),
            "the drilled card draws with the click kept"
        );
        let deeper = redrill(&call, &clicked, next.clone(), 0, forms, draws).unwrap();
        assert_eq!(deeper.focus, None, "the drilled period is the whole card");
        assert_eq!(deeper.drills[&0].len(), 1);
        assert_eq!(
            deeper.apply(&call.intents, forms),
            std::slice::from_ref(&weeks)
        );

        let mut undrilled = State {
            focus: board::pick(&deeper.apply(&call.intents, forms), 0, 1, forms),
            ..deeper
        };
        assert!(undrilled.focus.is_some());
        let picked = undrilled.clone();
        undrilled.drills.clear();
        let up = redrill(&call, &picked, undrilled, 0, forms, draws).unwrap();
        assert_eq!(up, State::default(), "going up drops the week picked");

        let mut refused = next;
        refused.drills.get_mut(&0).unwrap()[0].intent.highlight = vec!["1999-01-01".into()];
        let err = redrill(&call, &clicked, refused, 0, forms, draws).unwrap_err();
        assert!(err.contains("cannot be drawn at that period"), "{err}");
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
    }

    /// The pane draws a bill's bridge, its closing row last and no
    /// `total`, with that row as the total: never a Total of twice its
    /// value, and says on its status line that it read the row so
    /// (ADR-135).
    #[test]
    fn the_pane_draws_a_closing_row_sent_without_total_once() {
        use tiles_engine::scene::Part;
        use tiles_mcp::card::{EnginePainter, Look};

        let rows: Vec<serde_json::Value> = [
            ("Last month", 120_000),
            ("Compute", 41_000),
            ("Storage", 9_000),
            ("Reserved instances", -12_000),
            ("Egress", -5_000),
            ("This month", 153_000),
        ]
        .iter()
        .map(|(s, v)| serde_json::json!({ "service": s, "usd": v }))
        .collect();
        let mut json = serde_json::json!({
            "v": 1, "form": "waterfall", "title": "The bill rose to $153,000",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "service", "y": "usd" }, "unit": "usd",
            "data": { "rows": rows }
        });
        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let content = super::content(&json.to_string(), &painter, &refuse).unwrap();
        // The sentence ADR-135 gives for a closing total read from the rows.
        assert_eq!(
            super::read_note(&content, &painter).as_deref(),
            Some(
                "Tiles drew the last row as the closing total, since the rows before it add \
                 up to it; if it is one more step, send the chart again with total false."
            )
        );
        // A closing row the call names, or `false`, is read from nothing.
        for total in [serde_json::json!("This month"), serde_json::json!(false)] {
            json["total"] = total;
            let named = super::content(&json.to_string(), &painter, &refuse).unwrap();
            assert_eq!(super::read_note(&named, &painter), None);
        }
        let super::Content::Dashboard { call, shown, .. } = content else {
            panic!("a chart call is a dashboard of one card")
        };
        let (laid, _) = call
            .lay_out_pane(&shown, &painter, &Look::default())
            .unwrap();
        let values: Vec<&str> = laid
            .cards
            .iter()
            .flat_map(|c| c.scene.part(Part::Value))
            .filter_map(|i| i.text())
            .collect();
        assert!(!values.iter().any(|v| v.contains("306,000")), "{values:?}");
        assert_eq!(values.last(), Some(&"$153,000"), "{values:?}");
    }

    // ADR-198: a dashboard saved with a series hidden and a value
    // focused reads back through the pane's own reader to the same cards,
    // picked the same way.
    #[test]
    fn a_saved_dashboard_reopens_to_the_same_cards() {
        use std::collections::{BTreeMap, BTreeSet};

        use super::board::Selection;
        use super::state::State;
        use super::{Content, content, read_call, restore, saved};
        use tiles_mcp::card::EnginePainter;

        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        );
        let (json, _, opened) = read_call(fixture).unwrap();
        assert!(opened.is_none(), "a chart call is no saved dashboard");
        let Content::Dashboard { call, .. } = content(&json, &painter, &refuse).unwrap() else {
            panic!("a dashboard")
        };
        let picked = State {
            focus: Some(Selection {
                card: 4,
                column: "region".into(),
                value: "France".into(),
            }),
            hidden: BTreeMap::from([(6, BTreeSet::from(["Card".to_string()]))]),
            ..State::default()
        };
        let dir = std::env::temp_dir().join(format!("tiles-pane-reopen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("board.json");
        let mut saving = saved::Saving::start(&file, &json, None, &State::default()).unwrap();
        saving.write(&picked).unwrap();

        let (again, name, opened) = read_call(file.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(name, "board.json");
        let doc = opened.unwrap();
        let mut reopened = content(&again, &painter, &refuse).unwrap();
        assert_eq!(restore(&mut reopened, &doc, &painter), None);
        let Content::Dashboard {
            call: back,
            state,
            shown,
            ..
        } = reopened
        else {
            panic!("a dashboard")
        };
        assert_eq!(back.intents, call.intents, "the same cards");
        assert_eq!(back.heading, call.heading);
        assert_eq!(state, picked);
        assert_eq!(shown, picked.apply(&call.intents, painter.engine().forms()));
    }

    // ADR-027 and ADR-198: a dashboard of an Omni card saved with a month
    // focused keeps the card's query and none of the rows Omni sent, not
    // even the label clicked.
    #[test]
    fn a_saved_file_holds_no_fetched_row() {
        use super::board;
        use super::saved;
        use super::state::State;
        use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};
        use tiles_omni::replay::{ReplayServer, recorded};

        let server = ReplayServer::start("replay-key", recorded());
        let client = tiles_omni::OmniClient::new(server.config());
        let fetch = |q: Query<'_>, _: std::time::Instant| match q {
            Query::Omni(s) => client
                .query(s)
                .map(Fetched::omni)
                .map_err(|e| e.to_string()),
            Query::Warehouse(_) | Query::File(_) => Err("no warehouse".to_string()),
        };
        let painter = EnginePainter::new().unwrap();
        let call = Call::read(BY_MONTH, &painter, &fetch).unwrap();
        let months = &call.intents[0];
        let x = months.column("x").unwrap();
        let labels: Vec<String> = months.table.rows.iter().map(|r| r[x].label()).collect();
        let august = labels.iter().position(|l| l == "2026-08-01").unwrap();
        let picked = State {
            focus: board::pick(&call.intents, 0, august, painter.engine().forms()),
            ..State::default()
        };
        assert!(picked.focus.is_some());

        let dir = std::env::temp_dir().join(format!("tiles-pane-no-rows-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("board.json");
        let mut saving = saved::Saving::start(&file, BY_MONTH, None, &picked).unwrap();
        saving.write(&picked).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(server.unrecorded().is_empty(), "{:?}", server.unrecorded());
        assert!(text.contains("\"topic\": \"orders\""), "{text}");
        // Every label Omni sent but the one the call itself names.
        for label in labels.iter().filter(|l| !BY_MONTH.contains(l.as_str())) {
            assert!(!text.contains(label.as_str()), "{label} in {text}");
        }
        assert!(!text.contains("\"view\""), "{text}");
        assert!(!text.contains("replay-key"), "{text}");
        assert!(!text.contains("127.0.0.1"), "{text}");
    }

    #[test]
    fn a_card_with_rows_of_its_own_does_not_drill() {
        use super::state::State;
        use super::{drilled, plan_drill};
        use tiles_mcp::card::{Call, EnginePainter};

        let painter = EnginePainter::new().unwrap();
        let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| -> Result<_, String> {
            panic!("an inline card reaches no source")
        };
        let json = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        ))
        .unwrap();
        let call = Call::read(&json, &painter, &refuse).unwrap();
        assert!(call.requests.iter().all(|r| r.omni().is_none()));
        let err = plan_drill(&call, &call.intents, &State::default(), 0, 0).unwrap_err();
        assert!(err.contains("Omni date field"), "{err}");
        assert!(drilled(&refuse, &painter, &call.requests[0], &[]).is_err());
    }
}
