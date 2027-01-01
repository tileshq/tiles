//! The pictures of a card's Copy and Download buttons (ADR-245), drawn
//! here in code, at the terminal's cell, for
//! [`tiles_term::compose::buttons`] to place.

use tiles_term::compose::buttons::{Button, State};

/// `button`'s picture in `state` at a cell of `cell` pixels, width first:
/// [`tiles_term::compose::buttons::WIDTH`] cells wide and one high, RGBA
/// row by row, zlib-compressed (kitty's `o=z`), as width, height and the
/// compressed bytes. Each button and state looks different, and no picture
/// is clear all over.
#[must_use]
pub fn picture(_button: Button, _state: State, _cell: (u16, u16)) -> (u32, u32, Vec<u8>) {
    todo!("ADR-245")
}
