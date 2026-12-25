//! What the wrapper's card reader (`src/wrap/pictures.rs`) needs of the
//! painter, as `src/wrap/paint.rs` declares it: the reader is compiled into
//! this host without the painter. A change to any declaration there fails
//! this host's build until it is made here too; [`row_span`]'s body is
//! copied, and is kept the same as the painter's.

use std::sync::Arc;

#[cfg(feature = "compose")]
use tiles_term::compose::types::{Source, Work};
use tiles_term::image::Rgba;

/// A card the painter can draw, as `paint.rs` declares it.
#[derive(Debug, Clone)]
pub struct CardInfo {
    /// Columns the card covers.
    pub cols: u16,
    /// Rows the card covers.
    pub rows: u16,
    /// The whole card as PNG.
    pub png: Arc<Vec<u8>>,
    /// The PNG's size in pixels: width, height.
    pub size_px: (u32, u32),
    /// Entrance frames in the cache beside it.
    pub frames: u16,
    /// Milliseconds from one entrance frame to the next.
    pub frame_ms: u16,
}

/// A part of a card's picture to cut out, as `paint.rs` declares it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cut {
    pub id: String,
    pub frame: Option<u16>,
    pub first: u16,
    pub count: u16,
}

/// The work of a [`Cut`], as `paint.rs` declares it.
pub type CutWork = Box<dyn FnOnce() -> Option<Vec<Vec<u8>>> + Send>;

/// Where the painter gets cards, as `paint.rs` declares it.
pub trait Pictures {
    fn card(&mut self, id: &str) -> Option<CardInfo>;
    fn band(&mut self, id: &str, first: u16, count: u16) -> Option<Rgba>;
    fn band_png(&mut self, id: &str, first: u16, count: u16) -> Option<Vec<u8>>;
    fn frames(&mut self, id: &str) -> Vec<Vec<u8>>;
    fn frame_band_png(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Vec<u8>>;
    #[cfg(feature = "compose")]
    fn band_source(&mut self, id: &str, first: u16, count: u16) -> Option<Source> {
        let band = self.band(id, first, count)?;
        Some(Box::new(move || Some(band)))
    }
    #[cfg(feature = "compose")]
    fn frame_source(&mut self, id: &str, n: u16, first: u16, count: u16) -> Option<Source> {
        let png = self.frame_band_png(id, n, first, count)?;
        Some(Box::new(move || crate::pictures::decode(&png)))
    }
    #[cfg(feature = "compose")]
    fn png_work(&mut self, id: &str, frame: Option<u16>, first: u16, count: u16) -> Option<Work> {
        let png = match frame {
            Some(n) => self.frame_band_png(id, n, first, count)?,
            None => self.band_png(id, first, count)?,
        };
        Some(Box::new(move || Some(png)))
    }
    fn cut_work(&mut self, cut: &Cut) -> Option<CutWork> {
        let pngs = (cut.first..cut.first.saturating_add(cut.count))
            .map(|row| match cut.frame {
                Some(n) => self.frame_band_png(&cut.id, n, row, 1),
                None => self.band_png(&cut.id, row, 1),
            })
            .collect::<Option<Vec<_>>>();
        Some(Box::new(move || pngs))
    }
    fn flat_png(&mut self, w: u32, h: u32, rgb: (u8, u8, u8)) -> Option<Vec<u8>>;
    fn fresh(&mut self) -> Vec<String>;
    fn redrawn(&mut self) -> Vec<String>;
}

/// The pixel rows card rows `first` (from 0) to `first + count` take of a
/// picture `height` pixels high of a card of `rows` rows, as `paint.rs`
/// computes them.
pub(crate) fn row_span(height: u32, rows: u16, first: u16, count: u16) -> (u32, u32) {
    let rows = u64::from(rows.max(1));
    let at = |k: u16| {
        let k = u64::from(k).min(rows);
        u32::try_from((2 * k * u64::from(height) + rows) / (2 * rows)).unwrap_or(height)
    };
    let top = at(first);
    (top, at(first.saturating_add(count)) - top)
}
