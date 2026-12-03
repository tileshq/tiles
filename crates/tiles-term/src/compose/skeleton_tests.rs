//! The frozen types hold together: the rules of [`super::types`] that no
//! part may change.

use super::types::{Cell, Grid, TEXT_MAX, Text, printable};

#[test]
fn a_cells_text_is_cut_at_a_whole_character() {
    let family = "👨\u{200d}👩\u{200d}👧\u{200d}👦";
    let text = Text::new(family);
    assert!(text.as_str().len() <= TEXT_MAX);
    assert!(family.starts_with(text.as_str()));
    assert_eq!(Text::new("é").as_str(), "é");
    assert!(Text::new(" ").is_blank() && Text::default().is_blank());
}

#[test]
fn no_cell_holds_a_control_a_bidi_mark_or_the_placeholder() {
    for c in ['\x1b', '\x07', '\x7f', '\u{9b}', '\u{202e}', '\u{10EEEE}'] {
        assert!(!printable(c), "{c:?}");
    }
    assert!(printable('a') && printable('\u{200d}'));
}

#[test]
fn a_row_past_the_screen_is_empty_and_a_wide_cells_half_reads_as_a_space() {
    let mut grid = Grid::blank(2, 3);
    grid.cells[0] = Cell {
        text: Text::new("日"),
        width: 2,
        ..Cell::default()
    };
    grid.cells[1].width = 0;
    assert_eq!(grid.chars(0), ['日', ' ', ' ']);
    assert!(grid.row(2).is_empty() && Grid::default().row(0).is_empty());
}

#[test]
fn the_terminals_answers_are_read_and_keys_between_them_are_not() {
    let mut facts = super::facts::Facts::default();
    let said = b"k\x1b[?0u\x1b]10;rgb:dddd/eeee/ffff\x1b\\\x1b]11;rgb:1e1e/1e1e/1e1e\x07x\x1b[?2026;2$y\x1b[?2027;0$y\x1b[>1;4000;32c";
    assert!(!facts.read(said));
    assert!(facts.keyboard && facts.sync && !facts.graphemes);
    assert_eq!(facts.colours[0], Some((0xdd, 0xee, 0xff)));
    assert_eq!(facts.colours[1], Some((0x1e, 0x1e, 0x1e)));
    assert!(facts.read(&[said.as_slice(), b"\x1b[?62;4;22c"].concat()));
    assert_eq!(facts.da1.as_deref(), Some("62;22"), "no sixel is told of");
    assert_eq!(facts.da2.as_deref(), Some("1;4000;32"));
    let json = facts.to_json();
    assert_eq!(super::facts::Facts::from_json(&json), Some(facts));
}
