//! The text sink: for a terminal that answered neither kitty graphics nor
//! sixel. The agent is told to write each card as text (the summary and the
//! saved file's path, ADR-004), so no block is typed; one that shows anyway,
//! such as a resumed session's, keeps its rows blank and its tokens unshown.

use crate::compose::types::{Art, Band, BandSink, CardId, Colour};

/// Draws nothing: no picture, no byte.
#[derive(Debug, Default)]
pub struct Text;

impl BandSink for Text {
    fn name(&self) -> &'static str {
        "text"
    }

    fn steps(&self) -> u8 {
        0
    }

    fn prepare(&mut self, _: CardId, _: &mut dyn Art, _: &mut Vec<u8>) {}

    fn cells(&self, _: &Band, _: u16) -> Option<(Colour, String)> {
        None
    }

    fn draw(&mut self, _: &[Band], _: &[Band], _: &mut dyn Art, _: &mut Vec<u8>) {}

    fn reset(&mut self, _: &mut Vec<u8>) {}

    fn leave(&mut self, _: &mut Vec<u8>) {}
}
