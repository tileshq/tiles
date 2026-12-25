//! A saved card laid out again exactly as it was drawn, for a surface that
//! answers the pointer over the picture already on screen (ADR-173): each
//! card's scene where it sits on the picture, with the intent it was drawn
//! from, so a hover target can be found and a series hidden in the same
//! cells.

use std::cell::RefCell;

use tiles_intent::schema::FormEntry;
use tiles_intent::{Intent, IntentError};

use super::redraw::draw_saved;
use super::{EnginePainter, Fit, Heading, LaidCard, Look, Painted, Painter, Refusal, Tile};
use crate::cache::Cache;

/// One card of a [`Live`] picture.
#[derive(Debug, Clone)]
pub struct LiveCard {
    /// Its scene and place, as [`EnginePainter::lay_out`] gives them.
    pub laid: LaidCard,
    /// The intent it was drawn from; `None` for a dashboard's heading.
    pub intent: Option<Intent>,
    /// Its width in columns as asked of the layout.
    pub cols: u16,
}

/// A saved card's picture laid out again.
#[derive(Debug, Clone)]
pub struct Live {
    /// Its cards: the heading first when there is one, then row by row.
    pub cards: Vec<LiveCard>,
    /// The look the picture was painted with, the cells it was fitted to
    /// included.
    pub look: Look,
    /// The columns and rows it covers.
    pub cells: (u16, u16),
}

/// What the picture's last paint laid out: the cards, and the look.
type Last = (Vec<LiveCard>, Look);

/// The engine painter, keeping what its last paint laid out.
struct Recorder<'a> {
    inner: &'a EnginePainter,
    last: RefCell<Option<Last>>,
}

impl Painter for Recorder<'_> {
    fn forms(&self) -> Vec<FormEntry> {
        self.inner.forms()
    }

    fn fit(&self, intent: &Intent, among: bool) -> Result<Fit, IntentError> {
        self.inner.fit(intent, among)
    }

    fn mend(&self, intent: &mut Intent) {
        self.inner.mend(intent);
    }

    fn scorecard(&self, intent: &Intent) -> bool {
        self.inner.scorecard(intent)
    }

    fn paint(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<Painted, Refusal> {
        let laid = self.inner.lay_out(rows, heading, look)?;
        let mut tiles = rows.iter().flatten();
        let cards = laid
            .cards
            .into_iter()
            .map(|laid| {
                let tile = laid.align.and_then(|_| tiles.next());
                LiveCard {
                    intent: tile.map(|t| t.intent.clone()),
                    cols: tile.map_or(laid.cells.0, |t| t.cols),
                    laid,
                }
            })
            .collect();
        *self.last.borrow_mut() = Some((cards, *look));
        self.inner.paint(rows, heading, look)
    }

    fn cells(
        &self,
        rows: &[Vec<Tile<'_>>],
        heading: Option<&Heading>,
        look: &Look,
    ) -> Result<(u16, u16), Refusal> {
        self.inner.cells(rows, heading, look)
    }
}

/// Saved card `id` laid out again as it was drawn: its call drawn again at
/// the geometry and in the theme it was saved with, and kept only when the
/// picture comes out byte for byte the one in the cache, so every place
/// found on the layout is a place on the picture on screen.
///
/// # Errors
///
/// When the card was saved without its call or geometry, was drawn from
/// rows fetched from Omni or a warehouse this process does not hold
/// (ADR-027), no longer draws, or draws another picture.
pub fn live(id: &str, painter: &EnginePainter, cache: &Cache) -> Result<Live, String> {
    let meta = cache
        .read_meta(id)
        .ok_or_else(|| format!("card {id} has no geometry"))?;
    let theme = meta
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .and_then(super::Theme::from_name)
        .unwrap_or_default();
    let recorder = Recorder {
        inner: painter,
        last: RefCell::new(None),
    };
    let (_, drawn, _) = draw_saved(id, &recorder, cache, None, theme)?;
    let (cards, look) = recorder
        .last
        .into_inner()
        .ok_or_else(|| format!("card {id} was drawn without a layout"))?;
    let saved = std::fs::read(cache.card_path(id)).map_err(|e| format!("card {id}: {e}"))?;
    if drawn.art.png != saved {
        return Err(format!("card {id} draws another picture now"));
    }
    Ok(Live {
        cards,
        look,
        cells: drawn.art.cells,
    })
}
