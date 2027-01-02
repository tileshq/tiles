//! One card in the conversation that answers the pointer (ADR-173): its
//! picture laid out again from the call it was drawn from, so a cell of the
//! card names the mark under it, and the bubble for that mark drawn as two
//! small pictures placed over the card.
//!
//! Positions are in the picture's own pixels from its top left; a cell of
//! the card is the picture's width over its columns by its height over its
//! rows, as the terminal fits the picture to its cells.

use std::sync::Arc;

use tiles_engine::hit::Hit;
use tiles_engine::pane::Cue;
use tiles_engine::scene::Scene;
use tiles_engine::{Engine, Moment};
use tiles_mcp::card::Live;
use tiles_term::compose::bubble::Piece;
use tiles_term::compose::buttons::Px;

/// A box in the picture's pixels: left, top, right, bottom.
type Box4 = (i64, i64, i64, i64);

/// What lies under one cell of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// The card of the picture: its index among [`Live::cards`].
    pub card: usize,
    /// The mark: its index in the card's hit map.
    pub hit: usize,
}

/// One card of the picture as drawn.
#[derive(Debug, Clone)]
struct Shown {
    /// The scene drawn.
    scene: Scene,
    /// Its marks' boxes, from the card's top left.
    hits: Vec<Hit>,
    /// The card's top left on the picture.
    at: (i64, i64),
    /// Whether it answers: a dashboard's heading does not.
    answers: bool,
}

/// A card in the conversation, laid out again.
#[derive(Debug, Clone)]
pub struct Card {
    shown: Vec<Shown>,
    cells: (u16, u16),
    scale: f32,
    /// The picture's size in pixels.
    size: (u32, u32),
}

/// `v`, a whole pixel count, as `i64`.
#[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
fn px(v: f32) -> i64 {
    v.round() as i64
}

/// Whether two boxes share any pixel.
fn meet(a: Box4, b: Box4) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// Twice the squared distance from `b`'s middle to the point (`x2`, `y2`),
/// itself given twice over.
fn far(b: Box4, (x2, y2): (i64, i64)) -> i64 {
    let dx = b.0 + b.2 - x2;
    let dy = b.1 + b.3 - y2;
    dx * dx + dy * dy
}

impl Card {
    /// The card `live` describes, as it was drawn.
    #[must_use]
    pub fn new(live: &Live) -> Self {
        let scale = live.look.scale;
        let shown = live
            .cards
            .iter()
            .map(|c| Shown {
                hits: tiles_engine::hit::hit_map(&c.laid.scene, scale),
                at: (px(c.laid.x * scale), px(c.laid.y * scale)),
                scene: c.laid.scene.clone(),
                answers: c.intent.is_some(),
            })
            .collect();
        let (w, h) = live.cards.iter().fold((0.0_f32, 0.0_f32), |(w, h), c| {
            (
                w.max(c.laid.x + c.laid.scene.width),
                h.max(c.laid.y + c.laid.scene.height),
            )
        });
        let whole = |v: f32| u32::try_from(px(v * scale)).unwrap_or(0);
        Self {
            shown,
            cells: live.cells,
            scale,
            size: (whole(w), whole(h)),
        }
    }

    /// The columns and rows the card covers.
    #[must_use]
    pub fn cells(&self) -> (u16, u16) {
        self.cells
    }

    /// One cell of the card in the picture's pixels: width, height.
    #[must_use]
    pub fn cell_px(&self) -> (f64, f64) {
        let (cols, rows) = self.cells;
        (
            f64::from(self.size.0) / f64::from(cols.max(1)),
            f64::from(self.size.1) / f64::from(rows.max(1)),
        )
    }

    /// Cell (`col`, `row`) of the card, from 0, as a box in the picture's
    /// pixels.
    #[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i64::MAX.
    fn cell_box(&self, col: u16, row: u16) -> Box4 {
        let (cw, ch) = self.cell_px();
        let at = |n: u16, size: f64| (f64::from(n) * size).floor() as i64;
        let end = |n: u16, size: f64| (f64::from(n + 1) * size).ceil() as i64;
        (at(col, cw), at(row, ch), end(col, cw), end(row, ch))
    }

    /// The mark nearest the middle of cell (`col`, `row`) among those whose
    /// box meets the cell; the smaller of two as near.
    #[must_use]
    pub fn target(&self, col: u16, row: u16) -> Option<Target> {
        let cell = self.cell_box(col, row);
        let middle = (cell.0 + cell.2, cell.1 + cell.3);
        let mut best: Option<(i64, i64, Target)> = None;
        for (card, s) in self.shown.iter().enumerate() {
            if !s.answers {
                continue;
            }
            for (hit, h) in s.hits.iter().enumerate() {
                let b = (
                    s.at.0 + i64::from(h.left),
                    s.at.1 + i64::from(h.top),
                    s.at.0 + i64::from(h.right),
                    s.at.1 + i64::from(h.bottom),
                );
                if !meet(b, cell) {
                    continue;
                }
                let key = (far(b, middle), (b.2 - b.0) * (b.3 - b.1));
                if best.is_none_or(|(d, a, _)| key < (d, a)) {
                    best = Some((key.0, key.1, Target { card, hit }));
                }
            }
        }
        best.map(|(_, _, t)| t)
    }

    /// The tooltip text of `target`'s mark.
    #[must_use]
    pub fn tip(&self, target: Target) -> Option<&str> {
        let s = self.shown.get(target.card)?;
        s.hits.get(target.hit).map(|h| h.tip.as_str())
    }

    /// The card plate among the boxed cards drawn, in the picture's device
    /// pixels: the one with the least top, and of those the greatest right.
    #[must_use]
    pub fn plate(&self) -> Option<Px> {
        self.shown
            .iter()
            .filter(|s| s.scene.boxed)
            .map(|s| {
                let card = s.scene.card;
                (
                    s.at.0 + px(card.left * self.scale),
                    s.at.1 + px(card.top * self.scale),
                    s.at.0 + px(card.right * self.scale),
                    s.at.1 + px(card.bottom * self.scale),
                )
            })
            .min_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.cmp(&a.2)))
    }

    /// The bubble for `target` with the pointer on cell column `col`: the
    /// mark's ring and its tooltip (the pane's, ADR-063), each a picture
    /// placed at a cell of the card with pixel offsets.
    ///
    /// # Errors
    ///
    /// When the engine fails to draw them.
    pub fn overlay(&self, engine: &Engine, target: Target, col: u16) -> Result<Vec<Piece>, String> {
        let s = self
            .shown
            .get(target.card)
            .ok_or("no such card on the picture")?;
        let hit = s.hits.get(target.hit).ok_or("no such mark on the card")?;
        let (cw, ch) = self.cell_px();
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        // Card coordinates are far below 2^24.
        let pointer_x = ((f64::from(col) + 0.5) * cw - s.at.0 as f64) as f32 / self.scale;
        let cue = Cue {
            pointer_x: Some(pointer_x),
            hint: None,
            focused: false,
        };
        let overlay = engine.hover(&s.scene, hit, self.scale, cue);
        let piece = |p: &tiles_engine::pane::Piece| -> Result<Piece, String> {
            let frame = engine
                .frame_at(&p.scene, self.scale, Moment::FINAL)
                .map_err(|e| e.to_string())?;
            let width = u32::try_from(frame.width).map_err(|e| e.to_string())?;
            let height = u32::try_from(frame.height).map_err(|e| e.to_string())?;
            let x = (s.at.0 + i64::from(p.left)).max(0);
            let y = (s.at.1 + i64::from(p.top)).max(0);
            let (col, x_px, cols) = cell_of(x, width, cw);
            let (row, y_px, rows) = cell_of(y, height, ch);
            Ok(Piece {
                col,
                row,
                x_px,
                y_px,
                cols,
                rows,
                width,
                height,
                zlib: Arc::new(zlib(&frame.rgba)),
            })
        };
        Ok(vec![piece(&overlay.ring)?, piece(&overlay.tip)?])
    }
}

/// The cell a picture `len` pixels long starting at pixel `at` starts in,
/// on cells `size` pixels apart; its offset into that cell, below `size`;
/// and the cells it reaches over, its own first.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
// Pixel coordinates of a card, far below 2^24, and not negative.
fn cell_of(at: i64, len: u32, size: f64) -> (u16, u16, u16) {
    let size = size.max(1.0);
    let at = at.max(0) as f64;
    let first = (at / size).floor();
    let offset = (at - first * size).round().min(size - 1.0).max(0.0);
    let last = ((at + f64::from(len.max(1)) - 1.0) / size).floor();
    (
        first.min(f64::from(u16::MAX)) as u16,
        offset as u16,
        (last - first + 1.0).clamp(1.0, f64::from(u16::MAX)) as u16,
    )
}

/// `data` zlib-compressed, as kitty takes RGBA with `o=z`: the default
/// level: a third smaller than the fastest's for about 1.5 ms a tooltip.
pub(super) fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::default(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::cell_of;

    #[test]
    fn a_piece_starts_in_its_cell_with_an_offset_below_a_cell() {
        assert_eq!(cell_of(0, 9, 9.0), (0, 0, 1));
        assert_eq!(cell_of(10, 9, 9.0), (1, 1, 2));
        assert_eq!(cell_of(17, 1, 9.0), (1, 8, 1));
        assert_eq!(cell_of(18, 40, 9.0), (2, 0, 5));
        assert_eq!(cell_of(-4, 3, 9.0), (0, 0, 1));
    }
}
