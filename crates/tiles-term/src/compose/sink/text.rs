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

/// Writes `c` to `out` as a text card shows it, in characters every
/// terminal gives one column: printable ASCII and the letters and signs of
/// Latin-1 and Latin Extended-A and B that Unicode does not list as East
/// Asian Ambiguous, which a terminal set to draw those two columns wide
/// would; for a card's own punctuation, the ASCII it stands for, the
/// ellipsis its three dots; and for anything else, a control above all, `?`.
pub fn narrow(c: char, out: &mut String) {
    let ascii = match c {
        ' '..='~'
        | '\u{a2}'..='\u{a3}'
        | '\u{a5}'..='\u{a6}'
        | '\u{a9}'
        | '\u{ab}'..='\u{ac}'
        | '\u{af}'
        | '\u{b5}'
        | '\u{bb}'
        | '\u{c0}'..='\u{c5}'
        | '\u{c7}'..='\u{cf}'
        | '\u{d1}'..='\u{d6}'
        | '\u{d9}'..='\u{dd}'
        | '\u{e2}'..='\u{e5}'
        | '\u{e7}'
        | '\u{eb}'
        | '\u{ee}'..='\u{ef}'
        | '\u{f1}'
        | '\u{f4}'..='\u{f6}'
        | '\u{fb}'
        | '\u{fd}'
        | '\u{ff}'..='\u{100}'
        | '\u{102}'..='\u{110}'
        | '\u{112}'
        | '\u{114}'..='\u{11a}'
        | '\u{11c}'..='\u{125}'
        | '\u{128}'..='\u{12a}'
        | '\u{12c}'..='\u{130}'
        | '\u{134}'..='\u{137}'
        | '\u{139}'..='\u{13e}'
        | '\u{143}'
        | '\u{145}'..='\u{147}'
        | '\u{14c}'
        | '\u{14e}'..='\u{151}'
        | '\u{154}'..='\u{165}'
        | '\u{168}'..='\u{16a}'
        | '\u{16c}'..='\u{1cd}'
        | '\u{1cf}'
        | '\u{1d1}'
        | '\u{1d3}'
        | '\u{1d5}'
        | '\u{1d7}'
        | '\u{1d9}'
        | '\u{1db}'
        | '\u{1dd}'..='\u{24f}' => {
            out.push(c);
            return;
        }
        '\u{258d}' => "|",
        '\u{2013}' | '\u{2014}' | '\u{2212}' => "-",
        '\u{2018}'..='\u{201b}' => "'",
        '\u{201c}'..='\u{201f}' => "\"",
        '\u{2022}' => "*",
        '\u{2026}' => "...",
        _ => "?",
    };
    out.push_str(ascii);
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
            .map(|l| {
                let mut out = String::new();
                l.chars().take(MOST_CHARS).for_each(|c| narrow(c, &mut out));
                out
            })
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

#[cfg(test)]
mod tests {
    use super::{BandSink, Text, narrow};
    use crate::compose::types::{Art, Band, CardId, Colour};

    fn narrowed(text: &str) -> String {
        let mut out = String::new();
        text.chars().for_each(|c| narrow(c, &mut out));
        out
    }

    /// Each sign a card's text uses that Unicode lists as East Asian
    /// Ambiguous (UAX #11), drawn two columns wide by iTerm2 and VTE set to
    /// do so, and the ASCII written for it.
    #[test]
    fn an_ambiguous_sign_is_written_as_the_ascii_it_stands_for() {
        for (sign, ascii) in [
            ("\u{258d}", "|"),
            ("\u{2013}", "-"),
            ("\u{2014}", "-"),
            ("\u{2018}", "'"),
            ("\u{2019}", "'"),
            ("\u{201c}", "\""),
            ("\u{201d}", "\""),
            ("\u{2022}", "*"),
            ("\u{2026}", "..."),
            ("\u{2212}", "-"),
        ] {
            assert_eq!(narrowed(sign), ascii, "{sign:?}");
        }
    }

    #[test]
    fn any_other_ambiguous_or_wide_character_is_a_question_mark() {
        // The degree sign, plus-minus, times, e grave and acute, the euro and
        // per mille signs are East Asian Ambiguous; the ideograph and the
        // emoji are wide; the escape is a control.
        for c in
            "\u{b0}\u{b1}\u{d7}\u{e8}\u{e9}\u{20ac}\u{2030}\u{6f22}\u{1f600}\u{1b}\u{ad}".chars()
        {
            assert_eq!(narrowed(&c.to_string()), "?", "{c:?}");
        }
    }

    #[test]
    fn ascii_and_the_latin_letters_no_terminal_draws_wide_are_kept() {
        // Neutral or narrow in UAX #11: E acute, the pound and yen signs,
        // o umlaut, c cedilla, o with a double acute and the Latin
        // Extended-B letters past U+01DC.
        let kept = "Signups: 120 (W1) \u{c9}\u{a3}\u{a5}\u{f6}\u{e7}\u{151}\u{1f4}~";
        assert_eq!(narrowed(kept), kept);
    }

    struct Lines(Vec<String>);

    impl Art for Lines {
        fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
            None
        }
        fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
            None
        }
        fn text(&mut self, _: CardId) -> Vec<String> {
            self.0.clone()
        }
    }

    /// A line as wide as the card, full of signs written in ASCII, the
    /// ellipsis three columns of it, fills the card's columns and no more.
    #[test]
    fn a_line_that_fills_the_card_spills_no_column() {
        let card: CardId = 1;
        let line = "\u{258d} W3 \u{2013} 96\u{2026} \u{201c}dip\u{201d}";
        let mut sink = Text::default();
        sink.prepare(card, &mut Lines(vec![line.to_string()]), &mut Vec::new());
        let written = "| W3 - 96... \"dip\"";
        let cols = u16::try_from(written.len()).unwrap();
        let band = Band {
            card,
            row: 0,
            col: 0,
            rows: 1,
            cols,
            first: 0,
            card_rows: 1,
            card_cols: cols,
            step: 0,
            steps: 0,
            surround: Colour::Default,
        };
        assert_eq!(
            sink.cells(&band, 0),
            Some((Colour::Default, written.to_string()))
        );
        let narrower = Band {
            cols: cols - 1,
            ..band
        };
        let (_, cut) = sink.cells(&narrower, 0).unwrap();
        assert_eq!(cut, written[..written.len() - 1]);
        assert!(cut.is_ascii() && cut.len() == usize::from(cols - 1));
    }
}
