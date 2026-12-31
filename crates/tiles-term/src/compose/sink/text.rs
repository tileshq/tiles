//! The text sink: for a terminal that answered neither kitty graphics nor
//! sixel, and one behind a multiplexer that passes no picture on. Each card
//! is drawn as text in its block's place, with the same hold: its title and
//! where it is, one line wrapped to the block's rows (ADR-244). The block
//! is the text's, as many rows as its lines, where the session's server was
//! told it draws text (ADR-201); a card of an older server is drawn in its
//! picture's rows, its lines from the top. It writes no picture command;
//! the encoder writes its rows as text.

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

/// `c` as a text card shows it, always one character in one column: itself
/// where the text card keeps it ([`kept`]), a space for a space that does
/// not break, else `?`.
#[must_use]
pub fn narrow(c: char) -> char {
    match c {
        '\u{a0}' | '\u{202f}' => ' ',
        c if kept(c) => c,
        _ => '?',
    }
}

/// Whether a text card shows `c` as what it is, in one column. Kept are
/// printable ASCII, Latin-1 and Latin Extended-A and B, Greek, Cyrillic, and
/// the dashes, quotes, bullets, currency signs, arrows, mathematical signs,
/// box lines and blocks; none of them is wide, combining or without width.
/// Some are East Asian Ambiguous, which a terminal set to draw those two
/// columns wide would: so it would the agent's own text around the card and
/// every coding tool's box lines, which the screen also counts as one column
/// (ADR-201). A space that does not break is kept, as a space. Anything
/// else, a control above all, is not: [`narrow`] writes it as `?`.
#[must_use]
pub fn kept(c: char) -> bool {
    matches!(
        c,
        ' '..='~'
            | '\u{a0}'..='\u{ac}'
            | '\u{ae}'..='\u{24f}'
            | '\u{202f}'
            | '\u{370}'..='\u{377}'
            | '\u{37b}'..='\u{37f}'
            | '\u{384}'..='\u{38a}'
            | '\u{38c}'
            | '\u{38e}'..='\u{3a1}'
            | '\u{3a3}'..='\u{3ff}'
            | '\u{400}'..='\u{482}'
            | '\u{48a}'..='\u{4ff}'
            | '\u{2010}'..='\u{2027}'
            | '\u{2030}'..='\u{203a}'
            | '\u{20a0}'..='\u{20bf}'
            | '\u{2116}'
            | '\u{2122}'
            | '\u{2190}'..='\u{21ff}'
            | '\u{2200}'..='\u{22ff}'
            | '\u{2500}'..='\u{25fc}'
            | '\u{2713}'
            | '\u{2717}'
    )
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

#[cfg(test)]
mod tests {
    use super::{BandSink, Text, kept, narrow};
    use crate::compose::types::{Art, Band, CardId, Colour};

    fn narrowed(text: &str) -> String {
        text.chars().map(narrow).collect()
    }

    /// What a card's own lines hold: the title's mark, the dot between a
    /// value's parts, the count of lines left out, and what people write in
    /// a title in Latin, Greek and Cyrillic letters, with their signs.
    #[test]
    fn a_cards_own_signs_and_letters_are_kept() {
        let kept = "\u{258d} Caf\u{e9} \u{b7} 20\u{b0}C \u{b1}5% \u{d7}2 \u{20ac}9 \u{2026} 3 more \u{2013} \u{201c}dip\u{201d} \u{2192} \u{2264} \u{3a3}\u{3b1} \u{416}\u{438}\u{437}\u{43d}\u{44c} \u{2713}";
        assert_eq!(narrowed(kept), kept);
        let plain = "Signups: 120 (W1) \u{c9}\u{a3}\u{a5}\u{f6}\u{e7}\u{151}\u{1f4}~";
        assert_eq!(narrowed(plain), plain);
        assert_eq!(narrowed("1\u{a0}000\u{202f}km"), "1 000 km");
    }

    /// One character out for each in, so a line's columns are its
    /// characters: a wide one (an ideograph, an emoji, a fullwidth letter),
    /// one without width (a combining mark, a joiner, the soft hyphen) and a
    /// control are each one `?`.
    #[test]
    fn a_wide_widthless_or_control_character_is_one_question_mark() {
        for c in "\u{6f22}\u{1f600}\u{ff21}\u{25fd}\u{301}\u{483}\u{200d}\u{ad}\u{1b}\u{7f}\u{9b}\u{2028}\u{202e}\u{e0041}"
            .chars()
        {
            assert_eq!(narrow(c), '?', "{c:?}");
        }
    }

    /// What the text card keeps is what it writes as itself: a character
    /// other than `?` is written as `?` exactly where it is not kept. Latin,
    /// Greek, Cyrillic and box lines are kept; Hangul, Arabic, an emoji,
    /// a Vietnamese letter past Latin Extended-B and a control are not.
    #[test]
    fn what_is_kept_is_what_is_not_written_as_a_question_mark() {
        let shown = "Az09~ \u{e9}\u{fc}\u{df}\u{a3} \u{3a3}\u{3b1}\u{3c9} \u{416}\u{438}\u{44f} \u{2500}\u{2502}\u{250c}\u{258d}";
        let lost = "\u{c6d4}\u{bcc4}\u{ac00}\u{627}\u{644}\u{639}\u{1f600}\u{1f4c8}\u{1ed1}\u{1b}\u{7}\u{9b}";
        for c in shown
            .chars()
            .chain(lost.chars())
            .chain(['\u{a0}', '\u{202f}'])
        {
            assert_eq!(narrow(c) == '?', !kept(c), "{c:?}");
        }
        assert!(shown.chars().all(kept));
        assert!(!lost.chars().any(kept));
        assert!(kept('?') && kept('\u{a0}') && kept('\u{202f}'));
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

    /// A line as wide as the card fills the card's columns and no more,
    /// its signs each one column.
    #[test]
    fn a_line_that_fills_the_card_spills_no_column() {
        let card: CardId = 1;
        let line = "\u{258d} W3 \u{2013} 96\u{2026} \u{201c}dip\u{201d} \u{6f22}";
        let mut sink = Text::default();
        sink.prepare(card, &mut Lines(vec![line.to_string()]), &mut Vec::new());
        let written = "\u{258d} W3 \u{2013} 96\u{2026} \u{201c}dip\u{201d} ?";
        let cols = u16::try_from(written.chars().count()).unwrap();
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
            cols: cols - 2,
            ..band
        };
        let (_, cut) = sink.cells(&narrower, 0).unwrap();
        assert_eq!(cut.chars().count(), usize::from(cols - 2));
        assert!(written.starts_with(&cut));
    }
}
