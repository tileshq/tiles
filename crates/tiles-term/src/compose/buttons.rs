//! The Copy and Download buttons over a card in the chat (ADR-247): two
//! small pictures in the card's top-right cells, shown while the pointer is
//! over the card, where the hover bubble shows ([`super::bubble`], ADR-173).
//!
//! The buttons are a layer of the frame, as the bubble is: [`Layer::draw`]
//! writes them in the frame's own synchronized update, after the bubble,
//! and takes them away in the write of the first frame that no longer
//! shows the band they were laid out for. [`lay`] says which cells they
//! take: the card's top row, right-aligned, never the screen's last column
//! (Pi's scrollbar), only on a settled card whose top row is shown.
//!
//! The bytes are kitty graphics only, as the bubble's: a placement at a
//! cell, above the bubble (`z`), the cursor left where it was (`C=1`);
//! removed with `d=i`.

use std::sync::Arc;

use super::types::Band;
use crate::kitty;

/// The columns one button takes.
pub const WIDTH: u16 = 2;

/// The buttons' image ids: Copy's, then Download's, whichever show. Even,
/// below the placeholder sink's first, beside the bubble's.
pub const IDS: [u32; 2] = [0x004f_ff08, 0x004f_ff0a];

/// Above the bubble.
pub const Z: i32 = super::bubble::Z + 1;

/// A button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// Puts the card's picture on the clipboard (`tiles copy`).
    Copy,
    /// Saves the card's picture to Downloads (`tiles save`).
    Save,
}

/// How a button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    /// As at first.
    Ready,
    /// Pressed; its action runs.
    Pressed,
    /// Its action was done.
    Done,
    /// Its action failed.
    Failed,
}

/// One button as shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// Which.
    pub button: Button,
    /// How it shows.
    pub state: State,
    /// The screen column of its left edge, from 0, from [`lay`].
    pub col: u16,
    /// Its screen row, from 0.
    pub row: u16,
    /// Its picture's width in pixels.
    pub width: u32,
    /// Its picture's height in pixels.
    pub height: u32,
    /// Its pixels, RGBA row by row, zlib-compressed (kitty's `o=z`).
    pub zlib: Arc<Vec<u8>>,
}

/// The buttons to show over one card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buttons {
    /// The band they were laid out for: they show only while a frame shows
    /// that very band, settled.
    pub band: Band,
    /// Each button, left to right, under its own id in [`IDS`].
    pub at: Vec<Shown>,
}

/// The screen cell (column, row) of the left edge of each of `buttons`
/// over `band`, on a screen `screen_cols` wide, left to right in the order
/// given, each [`WIDTH`] columns: in the band's top row, ending at its
/// right edge, or one column short of the screen's last where the band
/// reaches it. None where the band has not settled, its top row is not
/// shown (`first > 0`), or the buttons do not fit inside it.
#[must_use]
pub fn lay(band: &Band, screen_cols: u16, buttons: &[Button]) -> Vec<(Button, u16, u16)> {
    if band.step < band.steps || band.first != 0 || buttons.is_empty() {
        return Vec::new();
    }
    let n = u32::try_from(buttons.len()).unwrap_or(u32::MAX);
    let need = u32::from(WIDTH).saturating_mul(n);
    let right =
        (u32::from(band.col) + u32::from(band.cols)).min(u32::from(screen_cols.saturating_sub(1)));
    let start = u32::from(band.col);
    if right < start.saturating_add(need) {
        return Vec::new();
    }
    let mut col = u16::try_from(right - need).unwrap_or(u16::MAX);
    buttons
        .iter()
        .map(|&button| {
            let at = (button, col, band.row);
            col = col.saturating_add(WIDTH);
            at
        })
        .collect()
}

fn id(button: Button) -> u32 {
    match button {
        Button::Copy => IDS[0],
        Button::Save => IDS[1],
    }
}

/// The buttons wanted and those on screen. Pure.
#[derive(Debug, Default)]
pub struct Layer {
    want: Option<Buttons>,
    placed: Option<Buttons>,
}

impl Layer {
    /// Wants `buttons` shown, or none: `true` when that changes what a
    /// frame writes.
    pub fn want(&mut self, buttons: Option<Buttons>) -> bool {
        if buttons == self.want {
            return false;
        }
        self.want = buttons;
        self.owes()
    }

    /// Whether a frame owes the terminal a change of the buttons.
    #[must_use]
    pub fn owes(&self) -> bool {
        self.want != self.placed
    }

    /// The buttons on screen.
    #[must_use]
    pub fn shown(&self) -> Option<&Buttons> {
        self.placed.as_ref()
    }

    /// Writes the buttons' change for a frame that shows `bands`: those
    /// wanted, placed at their cells, where their band is in `bands` and
    /// settled; those placed and no longer wanted, or whose band is gone,
    /// taken away.
    pub fn draw(&mut self, bands: &[Band], out: &mut Vec<u8>) {
        if let Some(b) = &self.want
            && (b.band.step < b.band.steps || !bands.contains(&b.band))
        {
            self.want = None;
        }
        if !self.owes() {
            return;
        }
        let old = self.placed.take();
        if let Some(b) = &self.want {
            for s in &b.at {
                let already = old
                    .as_ref()
                    .is_some_and(|o| o.band == b.band && o.at.iter().any(|x| x == s));
                if !already {
                    out.extend_from_slice(format!("\x1b[{};{}H", s.row + 1, s.col + 1).as_bytes());
                    out.extend(kitty::show_rgba_zlib(
                        id(s.button),
                        s.width,
                        s.height,
                        &s.zlib,
                        kitty::Placement {
                            placement: 1,
                            x_px: 0,
                            y_px: 0,
                            z: Z,
                        },
                    ));
                }
            }
            self.placed = Some(b.clone());
        }
        if let Some(o) = old {
            for (button, button_id) in [(Button::Copy, IDS[0]), (Button::Save, IDS[1])] {
                let was = o.at.iter().any(|s| s.button == button);
                let wanted = self
                    .want
                    .as_ref()
                    .is_some_and(|w| w.at.iter().any(|s| s.button == button));
                if was && !wanted {
                    out.extend(kitty::unplace(button_id));
                }
            }
        }
    }

    /// The screen was cleared for a whole repaint: none stands, and none is
    /// placed again until asked.
    pub fn cleared(&mut self, out: &mut Vec<u8>) {
        self.want = None;
        if let Some(p) = self.placed.take() {
            for (button, button_id) in [(Button::Copy, IDS[0]), (Button::Save, IDS[1])] {
                if p.at.iter().any(|s| s.button == button) {
                    out.extend(kitty::unplace(button_id));
                }
            }
        }
    }

    /// The terminal is given back: the buttons go.
    pub fn leave(&mut self, out: &mut Vec<u8>) {
        self.cleared(out);
    }
}

#[cfg(test)]
#[path = "buttons_tests.rs"]
mod tests;
