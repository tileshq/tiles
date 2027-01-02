//! A saved card laid out again exactly as it is drawn on screen, for a
//! surface that answers the pointer over the picture already there
//! (ADR-173): each card's scene where it sits on the picture, with the
//! intent it was drawn from, so a hover target can be found in the same
//! cells. A card drawn again for a window that changed ([`super::refit`]) is
//! laid out at the geometry of that drawing.

use std::cell::RefCell;

use tiles_intent::schema::FormEntry;
use tiles_intent::{Intent, IntentError};

use super::redraw::{draw_saved, refit};
use super::{EnginePainter, Fit, Heading, LaidCard, Look, Painted, Painter, Refusal, Tile};
use crate::cache::Cache;

/// One card of a [`Live`] picture.
#[derive(Debug, Clone)]
pub struct LiveCard {
    /// Its scene and place, as [`EnginePainter::lay_out`] gives them.
    pub laid: LaidCard,
    /// The intent it was drawn from; `None` for a dashboard's heading.
    pub intent: Option<Intent>,
}

/// A saved card's picture laid out again.
#[derive(Debug, Clone)]
pub struct Live {
    /// Its cards: the heading first when there is one, then row by row.
    pub cards: Vec<LiveCard>,
    /// The look the picture was painted with.
    pub look: Look,
    /// The columns and rows it covers.
    pub cells: (u16, u16),
}

/// The window a card was drawn again for ([`super::refit`]): the columns
/// it is shown at, how many times larger a cell is than the one it was made
/// for, and its block's rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Refitted {
    /// Columns.
    pub cols: u16,
    /// Cell zoom, width first.
    pub zoom: (f32, f32),
    /// The block's rows.
    pub rows: u16,
}

/// What the picture's last paint laid out: the cards, the look, and the
/// picture it painted.
type Last = (Vec<LiveCard>, Look, Vec<u8>);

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

    fn table(&self, intent: &Intent) -> bool {
        self.inner.table(intent)
    }

    fn trend(&self, intent: &Intent) -> bool {
        self.inner.trend(intent)
    }

    fn tile(&self, intent: &Intent) -> u16 {
        self.inner.tile(intent)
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
            .map(|laid| LiveCard {
                intent: laid
                    .align
                    .as_ref()
                    .and_then(|_| tiles.next())
                    .map(|t| t.intent.clone()),
                laid,
            })
            .collect();
        let painted = self.inner.paint(rows, heading, look)?;
        *self.last.borrow_mut() = Some((cards, *look, painted.png.clone()));
        Ok(painted)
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

/// Whether a picture [`super::refit`] drew, with the cells it covers, is
/// the one on screen.
pub type Matches<'a> = &'a dyn Fn(&[u8], (u16, u16)) -> bool;

/// Saved card `id` laid out again as it is drawn on screen: its call drawn
/// again at the geometry it was saved with, kept only when the picture
/// comes out byte for byte the cached one; or, for a card drawn again for a
/// window that changed, as [`super::refit`] drew it for `refitted`, kept
/// only when `matches` says that picture is the one on screen. So every
/// place found on the layout is a place on that picture.
///
/// # Errors
///
/// When the card was saved without its call or geometry, was drawn from
/// rows fetched from Omni or a warehouse this process does not hold
/// (ADR-027), no longer draws, or draws another picture.
pub fn live(
    id: &str,
    painter: &EnginePainter,
    cache: &Cache,
    refitted: Option<(Refitted, Matches<'_>)>,
) -> Result<Live, String> {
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
    let (png, cells) = match refitted {
        None => {
            let (_, drawn, _) = draw_saved(id, &recorder, cache, None, theme)?;
            let saved =
                std::fs::read(cache.card_path(id)).map_err(|e| format!("card {id}: {e}"))?;
            if drawn.art.png != saved {
                return Err(format!("card {id} draws another picture now"));
            }
            (drawn.art.png, drawn.art.cells)
        }
        Some((r, matches)) => {
            let (png, cells) = refit(id, &recorder, cache, r.cols, r.zoom, r.rows)?;
            if !matches(&png, cells) {
                return Err(format!("card {id} was drawn again as another picture"));
            }
            (png, cells)
        }
    };
    // The layout kept is the last paint's: it counts only where that paint
    // is the picture chosen, not an earlier try kept as the best.
    let (cards, look, last) = recorder
        .last
        .into_inner()
        .ok_or_else(|| format!("card {id} was drawn without a layout"))?;
    if last != png {
        return Err(format!("card {id} was laid out for another picture"));
    }
    Ok(Live { cards, look, cells })
}
