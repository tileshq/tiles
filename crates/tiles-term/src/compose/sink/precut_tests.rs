//! The bounds of the pictures the cut-picture sink has made away from the
//! loop (ADR-199): one band ahead a card not shown yet, a few such cards,
//! a card's own dropped with the card, none past the bytes held.

use std::time::Duration;

use super::{MOST_BYTES, MOST_UNSHOWN, Precut};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};

/// Cards of 40 columns by 9 rows whose pictures are `size` bytes.
struct Cards {
    size: usize,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
        let mut png = format!("{card}:{step}:{first}+{count}").into_bytes();
        png.resize(self.size.max(png.len()), b'.');
        Some(png)
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((40, 9))
    }
}

/// Card `card`'s settled band from its second row, at screen row 3.
fn band(card: CardId) -> Band {
    Band {
        card,
        row: 3,
        col: 0,
        rows: 8,
        cols: 40,
        first: 1,
        card_rows: 9,
        card_cols: 40,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    }
}

/// A sink with no entrance, a thread making its pictures.
fn sink() -> Precut {
    let mut sink = Precut::new(0);
    sink.owing(true);
    sink
}

/// Makes every picture the sink names, as the maker would.
fn make_all(sink: &mut Precut, art: &mut Cards) {
    while sink.making().is_some() {
        if let Some((key, work)) = sink.ahead(art, Colour::Default) {
            sink.made(key, work());
        }
    }
}

#[test]
fn a_card_not_shown_has_its_second_row_band_made_ahead_and_only_the_newest_cards_do() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    for card in 1..=6 {
        sink.prepare(card, &mut art, &mut Vec::new());
    }
    make_all(&mut sink, &mut art);
    let held: Vec<CardId> = sink.made.keys().copied().collect();
    assert_eq!(held.len(), MOST_UNSHOWN);
    assert_eq!(held, [3, 4, 5, 6], "the newest");
    for made in sink.made.values() {
        assert_eq!(made.len(), 1, "one band a card");
        assert_eq!(made[0].0, (u8::MAX, 1, 8), "its second-row band");
    }
}

#[test]
fn a_cards_pictures_made_away_go_with_the_card() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    sink.prepare(7, &mut art, &mut Vec::new());
    make_all(&mut sink, &mut art);
    let mut out = Vec::new();
    sink.draw(&[], &[band(7)], &mut art, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("a=T"), "placed");
    sink.draw(&[band(7)], &[], &mut art, &mut out);
    assert!(sink.made.is_empty() && sink.ahead.is_empty() && sink.unshown.is_empty());
}

#[test]
fn nothing_is_made_ahead_without_a_thread_to_make_it() {
    let mut art = Cards { size: 10 };
    let mut sink = Precut::new(0);
    sink.prepare(7, &mut art, &mut Vec::new());
    assert_eq!(sink.making(), None);
    assert!(sink.ahead(&mut art, Colour::Default).is_none());
    let mut out = Vec::new();
    sink.draw(&[], &[band(7)], &mut art, &mut out);
    assert!(
        String::from_utf8_lossy(&out).contains("a=T"),
        "made in its frame"
    );
    assert_eq!(sink.owed(), Vec::<CardId>::new());
}

#[test]
fn a_picture_made_of_a_card_drawn_anew_since_is_not_kept() {
    let mut art = Cards { size: 10 };
    let mut sink = sink();
    sink.prepare(7, &mut art, &mut Vec::new());
    let (key, work) = sink.ahead(&mut art, Colour::Default).expect("its band");
    sink.prepare(7, &mut art, &mut Vec::new());
    assert!(!sink.made(key, work()));
    assert!(sink.made.is_empty(), "of the card as it was");
    assert_eq!(sink.making(), Some(true), "made again");
}

#[test]
fn none_is_made_ahead_past_the_bytes_held() {
    // Pictures as large as any is sent: four hold the bytes.
    let mut art = Cards {
        size: super::MAX_PICTURE,
    };
    let mut sink = Precut::new(8);
    sink.owing(true);
    sink.prepare(7, &mut art, &mut Vec::new());
    make_all(&mut sink, &mut art);
    // Its entrance's first step shows: the eight after it are to come.
    let first = Band {
        steps: 8,
        ..band(7)
    };
    let mut out = Vec::new();
    sink.draw(&[], &[first], &mut art, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("a=T"), "made ahead");
    make_all(&mut sink, &mut art);
    let held = |sink: &Precut| sink.made.values().flatten().count();
    assert_eq!(held(&sink), MOST_BYTES / super::MAX_PICTURE, "until full");
    assert_eq!(sink.making(), None);
    // A band owed is made whatever is held: another card's, shown at once.
    sink.at(Duration::from_millis(5));
    let other = Band { row: 14, ..band(9) };
    sink.draw(&[first], &[first, other], &mut art, &mut out);
    assert_eq!(sink.owed(), [9]);
    assert_eq!(sink.making(), Some(true));
}

/// Card `card`'s whole picture of `rows` by `cols` at `row`, `col`.
fn at(card: CardId, (row, col): (u16, u16), (rows, cols): (u16, u16)) -> Band {
    Band {
        card,
        row,
        col,
        rows,
        cols,
        first: 0,
        card_rows: rows,
        card_cols: cols,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    }
}

/// The spans each draw of `draws` leaves bare, in a terminal that keeps a
/// picture a cell.
fn bare_after(draws: &[&[Band]]) -> Vec<Vec<(u16, u16, u16)>> {
    let mut sink = Precut::new(0).per_cell(true);
    let mut art = Cards { size: 10 };
    let mut shown: Vec<Band> = Vec::new();
    draws
        .iter()
        .map(|next| {
            sink.draw(&shown, next, &mut art, &mut Vec::new());
            shown = next.to_vec();
            sink.bare()
        })
        .collect()
}

/// A card's picture that goes leaves its cells bare but where a picture
/// placed after it stands: a cell shows the last picture placed over it.
#[test]
fn a_picture_placed_after_a_deleted_one_keeps_its_cells() {
    let a = at(1, (0, 0), (4, 10));
    let b = at(2, (2, 5), (4, 10));
    let bare = bare_after(&[&[a], &[a, b], &[b]]);
    assert_eq!(bare[0], [], "nothing went");
    assert_eq!(bare[1], [], "nothing went");
    assert_eq!(bare[2], [(0, 0, 10), (1, 0, 10), (2, 0, 5), (3, 0, 5)]);
}

/// Where the picture that goes was placed over one that stays, that one
/// no longer has those cells: they are bare too.
#[test]
fn an_older_picture_under_a_deleted_one_has_lost_those_cells() {
    let a = at(1, (0, 0), (4, 10));
    let b = at(2, (2, 5), (4, 10));
    let bare = bare_after(&[&[b], &[b, a], &[b]]);
    assert_eq!(bare[2], [(0, 0, 10), (1, 0, 10), (2, 0, 10), (3, 0, 10)]);
}

/// A terminal that drops a deleted picture whole leaves nothing bare.
#[test]
fn a_terminal_that_drops_a_picture_whole_has_nothing_written_again() {
    let mut sink = Precut::new(0);
    let mut art = Cards { size: 10 };
    let a = at(1, (0, 0), (4, 10));
    sink.draw(&[], &[a], &mut art, &mut Vec::new());
    let mut out = Vec::new();
    sink.draw(&[a], &[], &mut art, &mut out);
    assert!(String::from_utf8_lossy(&out).contains("a=d"), "it went");
    assert_eq!(sink.bare(), []);
}
