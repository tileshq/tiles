//! The Copy and Download buttons over a card in the chat (ADR-245): two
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
pub fn lay(_band: &Band, _screen_cols: u16, _buttons: &[Button]) -> Vec<(Button, u16, u16)> {
    todo!("ADR-245")
}

/// The buttons wanted and those on screen. Pure.
#[derive(Debug, Default)]
pub struct Layer {}

impl Layer {
    /// Wants `buttons` shown, or none: `true` when that changes what a
    /// frame writes.
    pub fn want(&mut self, _buttons: Option<Buttons>) -> bool {
        todo!("ADR-245")
    }

    /// Whether a frame owes the terminal a change of the buttons.
    #[must_use]
    pub fn owes(&self) -> bool {
        todo!("ADR-245")
    }

    /// The buttons on screen.
    #[must_use]
    pub fn shown(&self) -> Option<&Buttons> {
        todo!("ADR-245")
    }

    /// Writes the buttons' change for a frame that shows `bands`: those
    /// wanted, placed at their cells, where their band is in `bands` and
    /// settled; those placed and no longer wanted, or whose band is gone,
    /// taken away.
    pub fn draw(&mut self, _bands: &[Band], _out: &mut Vec<u8>) {
        todo!("ADR-245")
    }

    /// The screen was cleared for a whole repaint: none stands, and none is
    /// placed again until asked.
    pub fn cleared(&mut self, _out: &mut Vec<u8>) {
        todo!("ADR-245")
    }

    /// The terminal is given back: the buttons go.
    pub fn leave(&mut self, _out: &mut Vec<u8>) {
        todo!("ADR-245")
    }
}

#[cfg(test)]
#[path = "buttons_tests.rs"]
mod tests;
