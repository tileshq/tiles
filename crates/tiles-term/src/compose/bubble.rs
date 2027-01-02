//! The hover bubble over a card in the chat (ADR-173): the ring round the
//! mark under a resting pointer and its tooltip, as at most two small
//! pictures placed over the card's own cells, never over the agent's text.
//!
//! The bubble is a layer of the frame: [`Layer::draw`] writes it in the
//! frame's own synchronized update, after the sink's pictures. Each frame it
//! compares the band the bubble was drawn for with the frame's bands; where
//! that band is gone, moved, cut otherwise or not settled, the bubble goes in
//! that very write, before the new frame shows. A new bubble is placed
//! before the old one goes, under the other of two pairs of image ids, so
//! there is never a frame with two bubbles nor one with a gap between them.
//!
//! The bytes are kitty graphics only: a placement at a cell with pixel
//! offsets, its own size, above every card (`z`), the cursor left where it
//! was (`C=1`); removed with `d=i`, which keeps every other image's data, as
//! an entrance's frames sent ahead need (ADR-104). Only a sink that draws
//! kitty pictures over cells takes one ([`super::types::BandSink::bubbles`]).

use std::sync::Arc;

use super::types::Band;
use crate::kitty;

/// The bubble's image ids: two pairs that take turns. Even, as every one of
/// Tiles' own pictures is, and below the placeholder sink's first
/// (`0x50_0000`); the cut-picture sink's start far above.
const IDS: [[u32; 2]; 2] = [[0x004f_ff00, 0x004f_ff02], [0x004f_ff04, 0x004f_ff06]];

/// Above every card: the cut-picture sink's placements climb from 1, one a
/// placement, and the veil lies at 1.
pub const Z: i32 = 1 << 30;

/// One picture of a bubble, placed at a card's cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// The card column its left edge falls in, from 0.
    pub col: u16,
    /// The card row its top edge falls in, from 0.
    pub row: u16,
    /// Pixels right of that cell's left edge, less than a cell.
    pub x_px: u16,
    /// Pixels below that cell's top edge, less than a cell.
    pub y_px: u16,
    /// The cells it reaches over, its own first: columns.
    pub cols: u16,
    /// Rows, its own first.
    pub rows: u16,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its pixels, RGBA row by row, zlib-compressed (kitty's `o=z`).
    pub zlib: Arc<Vec<u8>>,
}

/// The bubble to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bubble {
    /// Which ask it answers: two bubbles of one serial are one.
    pub serial: u64,
    /// The band it was drawn for: it shows only while a frame shows that
    /// very band, settled.
    pub band: Band,
    /// Its pictures, two at most: the ring and the tooltip.
    pub pieces: Vec<Piece>,
}

impl Bubble {
    /// Whether every piece lies in the band's cells as shown: none in a row
    /// clipped off or a column cut.
    fn fits(&self) -> bool {
        let b = &self.band;
        let end = u32::from(b.first) + u32::from(b.rows);
        self.pieces.len() <= IDS[0].len()
            && self.pieces.iter().all(|p| {
                p.row >= b.first
                    && u32::from(p.row) + u32::from(p.rows.max(1)) <= end
                    && u32::from(p.col) + u32::from(p.cols.max(1)) <= u32::from(b.cols)
            })
    }
}

/// What became of a bubble, for the session's trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// Placed, in this many bytes.
    Placed {
        /// The bubble's serial.
        serial: u64,
        /// Its bytes.
        bytes: usize,
    },
    /// Taken away, or never placed, for this reason.
    Gone {
        /// The bubble's serial.
        serial: u64,
        /// Why.
        why: &'static str,
    },
}

/// The bubble wanted and the one on screen. Pure.
#[derive(Debug, Default)]
pub struct Layer {
    want: Option<Bubble>,
    /// The serial of the bubble on screen, and its pair of ids.
    placed: Option<(u64, usize)>,
    told: Vec<Told>,
    /// Counts each time the bubble was asked away, so an answer to an ask
    /// made before is known as late.
    epoch: u64,
}

impl Layer {
    /// Wants `bubble` shown, or none: `true` when that changes what a frame
    /// writes. A bubble of the serial already wanted changes nothing.
    pub fn want(&mut self, bubble: Option<Bubble>) -> bool {
        if bubble.is_none() {
            self.epoch += 1;
        }
        if self.want.as_ref().map(|b| b.serial) == bubble.as_ref().map(|b| b.serial) {
            return false;
        }
        self.want = bubble;
        self.owes()
    }

    /// Whether a frame owes the terminal a change of the bubble.
    #[must_use]
    pub fn owes(&self) -> bool {
        self.want.as_ref().map(|b| b.serial) != self.placed.map(|p| p.0)
    }

    /// Counts each time the bubble was asked away.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    /// The serial of the bubble on screen.
    #[must_use]
    pub fn placed(&self) -> Option<u64> {
        self.placed.map(|p| p.0)
    }

    /// What became of bubbles since the last call.
    pub fn told(&mut self) -> Vec<Told> {
        std::mem::take(&mut self.told)
    }

    fn drop_want(&mut self, why: &'static str) {
        if let Some(b) = self.want.take() {
            self.epoch += 1;
            self.told.push(Told::Gone {
                serial: b.serial,
                why,
            });
        }
    }

    /// Writes the bubble's change for a frame that shows `bands`: the
    /// bubble wanted, placed at its band's cells, where that band is in
    /// `bands` and settled, then the one it replaces taken away.
    pub fn draw(&mut self, bands: &[Band], out: &mut Vec<u8>) {
        if let Some(b) = &self.want {
            if b.band.step < b.band.steps || !bands.contains(&b.band) {
                self.drop_want("its card moved or changed");
            } else if !b.fits() {
                self.drop_want("it reaches past the card's rows on screen");
            }
        }
        if !self.owes() {
            return;
        }
        let old = self.placed.take();
        if let Some(b) = &self.want {
            let pair = old.map_or(0, |(_, p)| p ^ 1);
            let before = out.len();
            for (piece, id) in b.pieces.iter().zip(IDS[pair]) {
                let row = b.band.row + (piece.row - b.band.first);
                let col = b.band.col + piece.col;
                out.extend_from_slice(format!("\x1b[{};{}H", row + 1, col + 1).as_bytes());
                out.extend(kitty::show_rgba_zlib(
                    id,
                    piece.width,
                    piece.height,
                    &piece.zlib,
                    kitty::Placement {
                        placement: 1,
                        x_px: piece.x_px,
                        y_px: piece.y_px,
                        z: Z,
                    },
                ));
            }
            self.placed = Some((b.serial, pair));
            self.told.push(Told::Placed {
                serial: b.serial,
                bytes: out.len() - before,
            });
        }
        if let Some((serial, pair)) = old {
            for id in IDS[pair] {
                out.extend(kitty::unplace(id));
            }
            if self.want.is_none() {
                self.told.push(Told::Gone {
                    serial,
                    why: "taken away",
                });
            }
        }
    }

    /// The screen was cleared for a whole repaint: no bubble is assumed to
    /// stand, and none is placed again until asked.
    pub fn cleared(&mut self, out: &mut Vec<u8>) {
        self.drop_want("the screen was drawn whole");
        if let Some((_, pair)) = self.placed.take() {
            for id in IDS[pair] {
                out.extend(kitty::unplace(id));
            }
        }
    }

    /// The terminal is given back: the bubble goes.
    pub fn leave(&mut self, out: &mut Vec<u8>) {
        self.drop_want("the screen was left");
        if let Some((_, pair)) = self.placed.take() {
            for id in IDS[pair] {
                out.extend(kitty::unplace(id));
            }
        }
    }
}

#[cfg(test)]
#[path = "bubble_tests.rs"]
mod tests;
