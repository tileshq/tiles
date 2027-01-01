//! The picture of a card's Copy and Download pill (ADR-247): one rounded
//! bar holding both buttons, drawn with the engine's anti-aliased painter,
//! as the hover bubble is, for [`tiles_term::compose::buttons`] to place.
//! Every look of the pill is drawn ahead, when the card is laid out, so a
//! change of look under the pointer is only a write.

use std::sync::Arc;

use tiles_engine::{Engine, Theme};
use tiles_term::compose::buttons::{Button, Geometry, Px, State};

/// How one button shows in the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Its icon, quiet.
    Rest,
    /// Under the pointer: the icon brighter on a faint square.
    Hovered,
    /// Pressed: the icon whole on a brighter square.
    Pressed,
    /// Its action done: a green check in the icon's place.
    Done,
    /// Its action failed: a red cross in the icon's place.
    Failed,
}

/// The face of a button in `state`, `hovered` when the pointer is over its
/// cells.
#[must_use]
pub fn face(state: State, hovered: bool) -> Face {
    let _ = (state, hovered);
    todo!("ADR-247 pill")
}

/// The pill laid out by `geometry`, each button in `faces`, left to right,
/// drawn by `engine` for a card in `theme` at device `scale`: RGBA row by
/// row, [`Geometry::width`] by [`Geometry::height`], zlib-compressed
/// (kitty's `o=z`).
///
/// # Errors
///
/// When the engine fails to draw it, or `faces` does not match the
/// geometry's buttons.
pub fn picture(
    engine: &Engine,
    theme: Theme,
    scale: f32,
    geometry: &Geometry,
    faces: &[Face],
) -> Result<Vec<u8>, String> {
    let _ = (engine, theme, scale, geometry, faces);
    todo!("ADR-247 pill")
}

/// Every look of one card's pill, drawn ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pills {
    /// Its geometry.
    pub geometry: Geometry,
    /// Each look, a face per button left to right, and its picture.
    pub pictures: Vec<(Vec<Face>, Arc<Vec<u8>>)>,
}

impl Pills {
    /// Every look of the pill for `buttons` on a card in `theme` at device
    /// `scale`, on cells `cell` device pixels, width first: each button in
    /// each [`Face`].
    ///
    /// # Errors
    ///
    /// When the engine fails to draw one.
    pub fn new(
        engine: &Engine,
        theme: Theme,
        scale: f32,
        cell: (u16, u16),
        buttons: &[Button],
    ) -> Result<Self, String> {
        let _ = (engine, theme, scale, cell, buttons);
        todo!("ADR-247 pill")
    }

    /// The picture of the look `faces`, if drawn.
    #[must_use]
    pub fn get(&self, faces: &[Face]) -> Option<Arc<Vec<u8>>> {
        let _ = faces;
        todo!("ADR-247 pill")
    }
}

/// A card's pill: the card's plate on its picture, the device scale it was
/// drawn at, and every look of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    /// The plate, in the picture's device pixels from its top left.
    pub plate: Px,
    /// Device pixels per CSS pixel.
    pub scale: f32,
    /// Its looks.
    pub pills: Arc<Pills>,
}
