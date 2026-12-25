//! The text sink: for a terminal that answered neither kitty graphics nor
//! sixel, and one behind a multiplexer that passes no picture on. Each card
//! is drawn as text in its block's place, the same cells a picture would
//! take, with the same entrance and hold: its title, its values and where
//! its picture was saved, a line a row. It writes no picture command; the
//! encoder writes its rows as text.

use std::collections::HashMap;

use crate::compose::types::{Art, Band, BandSink, CardId, Colour};

/// Most lines kept of one card.
const MOST_LINES: usize = 64;
/// Most characters kept of one line.
const MOST_CHARS: usize = 300;

/// Draws each card as lines of text.
#[derive(Debug, Default)]
pub struct Text {
    /// Each card's lines, as [`Art::text`] gave them, cleaned.
    lines: HashMap<CardId, Vec<String>>,
}

impl Text {
    /// Card row `row` of a card of `rows` rows drawn from `lines`: the
    /// lines from the top, and where they do not all fit, the last line
    /// (where the picture was saved) on the last row.
    fn line(lines: &[String], rows: u16, row: u16) -> &str {
        let rows = usize::from(rows);
        let row = usize::from(row);
        let at = if lines.len() > rows && rows > 0 && row + 1 == rows {
            lines.len() - 1
        } else {
            row
        };
        lines.get(at).map_or("", String::as_str)
    }
}

/// `c`, where every terminal gives it one column: printable ASCII, the
/// letters of Latin-1 and Latin Extended-A and B, and the punctuation a
/// card's text uses. Anything else, a control above all, is `?`.
#[must_use]
pub fn narrow(c: char) -> char {
    let one = matches!(c,
        ' '..='~'
        | '\u{a1}'..='\u{ac}'
        | '\u{ae}'..='\u{24f}'
        | '\u{2013}' | '\u{2014}' | '\u{2018}'..='\u{201f}' | '\u{2022}' | '\u{2026}'
        | '\u{2030}' | '\u{20ac}' | '\u{2212}' | '\u{258d}');
    if one { c } else { '?' }
}

impl BandSink for Text {
    fn name(&self) -> &'static str {
        "text"
    }

    fn steps(&self) -> u8 {
        0
    }

    fn prepare(&mut self, card: CardId, art: &mut dyn Art, _: &mut Vec<u8>) {
        let lines = art
            .text(card)
            .into_iter()
            .take(MOST_LINES)
            .map(|l| l.chars().take(MOST_CHARS).map(narrow).collect())
            .collect();
        self.lines.insert(card, lines);
    }

    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
        let lines = self.lines.get(&band.card).map_or(&[][..], Vec::as_slice);
        let line = Self::line(lines, band.card_rows, band.first.saturating_add(row));
        let text = line.chars().take(usize::from(band.cols)).collect();
        Some((Colour::Default, text))
    }

    fn draw(&mut self, _: &[Band], _: &[Band], _: &mut dyn Art, _: &mut Vec<u8>) {}

    fn reset(&mut self, _: &mut Vec<u8>) {}

    fn leave(&mut self, _: &mut Vec<u8>) {}
}
