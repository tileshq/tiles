use std::time::Duration;

use super::Sixel;
use crate::compose::encode::Encoder;
use crate::compose::facts::Facts;
use crate::compose::route::Sink;
use crate::compose::sink::make_paced;
use crate::compose::sink::precut::Precut;
use crate::compose::types::{Art, Band, BandSink, CardId, Cell, Colour, Frame};
use crate::detect::Terminal;
use crate::image::Rgba;
use crate::sixel::tests as sixel_tests;

const CARD: CardId = 0x0001_2345;
/// Another card, painted as [`CARD`] is.
const OTHER: CardId = 0x0006_7890;
/// The engine frame of the settled card.
const SETTLED: u8 = u8::MAX;
const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

/// A card of 5 columns by 4 rows drawn for cells of `cell` pixels: its left
/// 3 columns red and the rest blue when settled, green in an entrance frame.
struct Paint {
    cell: (u32, u32),
    alpha: u8,
    asked: Vec<(u8, u16, u16)>,
    /// The card's picture in place of the red and blue one.
    img: Option<Rgba>,
}

impl Paint {
    fn new(cell: (u32, u32)) -> Self {
        Self {
            cell,
            alpha: 255,
            asked: Vec::new(),
            img: None,
        }
    }
}

impl Art for Paint {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((5, 4))
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        if card != CARD && card != OTHER {
            return None;
        }
        self.asked.push((step, first, count));
        if let Some(img) = &self.img {
            return Some(img.clone());
        }
        let (w, h) = (5 * self.cell.0, u32::from(count) * self.cell.1);
        let data = (0..w * h)
            .flat_map(|i| {
                let mut px = match (step, i % w < 3 * self.cell.0) {
                    (SETTLED, true) => RED,
                    (SETTLED, false) => BLUE,
                    _ => GREEN,
                };
                px[3] = self.alpha;
                px
            })
            .collect();
        Rgba::new(w, h, data)
    }
}

fn band(row: u16, rows: u16) -> Band {
    Band {
        card: CARD,
        row,
        col: 4,
        rows,
        cols: 5,
        first: 0,
        card_rows: 4,
        card_cols: 5,
        step: 9,
        steps: 9,
        surround: Colour::Rgb(16, 20, 24),
    }
}

fn sink(rows: u16, cell: (u16, u16)) -> Sixel {
    let mut s = Sixel::new(8, &Facts::default());
    s.screen(rows, 80, Some(cell));
    s
}

fn draw(s: &mut Sixel, art: &mut Paint, next: &[Band]) -> String {
    let mut out = Vec::new();
    s.draw(&[], next, art, &mut out);
    String::from_utf8(out).unwrap()
}

/// Each picture sent: the cell it is placed at, from 1, and its size.
fn pictures(out: &str) -> Vec<(u16, u16, u32, u32)> {
    let mut found = Vec::new();
    let mut rest = out;
    while let Some(at) = rest.find("\x1bP0;1;0q\"1;1;") {
        let before = &rest[..at];
        let cup = before.rfind("\x1b[").map(|c| &before[c + 2..]).unwrap();
        let (row, col) = cup.strip_suffix('H').unwrap().split_once(';').unwrap();
        let size = &rest[at + 13..];
        let size = &size[..size.find('#').unwrap_or(size.find('\x1b').unwrap())];
        let (w, h) = size.split_once(';').unwrap();
        found.push((
            row.parse().unwrap(),
            col.parse().unwrap(),
            w.parse().unwrap(),
            h.trim_end_matches('-').parse().unwrap(),
        ));
        rest = &rest[at + 1..];
    }
    found
}

/// Whether a sixel in `out` defines a register of `rgb`, in percents.
fn defines(out: &str, [r, g, b]: [u8; 3]) -> bool {
    out.contains(&format!(";2;{r};{g};{b}#"))
}

#[test]
fn a_band_goes_up_as_one_sixel_at_its_cell_the_size_of_its_cells() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 24)], "{out:?}");
    assert!(out.ends_with("\x1b\\"), "{out:?}");
    assert!(
        defines(&out, [100, 0, 0]) && defines(&out, [0, 0, 100]),
        "{out:?}"
    );
    assert_eq!(art.asked, [(SETTLED, 0, 4)]);
}

#[test]
fn an_unchanged_band_sends_nothing_and_a_moved_one_goes_up_again() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(draw(&mut s, &mut art, &[band(3, 4)]), "");
    let out = draw(&mut s, &mut art, &[band(2, 4)]);
    assert_eq!(pictures(&out), [(3, 5, 10, 24)]);
    assert!(
        art.asked.len() <= 2,
        "a moved picture is not made again: {:?}",
        art.asked
    );
}

#[test]
fn a_sixel_never_reaches_the_last_row() {
    let (mut s, mut art) = (sink(10, (2, 6)), Paint::new((2, 6)));
    // Rows 7 to 9 of 10: the last is left blank.
    let out = draw(&mut s, &mut art, &[band(7, 3)]);
    assert_eq!(pictures(&out), [(8, 5, 10, 12)]);
    assert_eq!(art.asked, [(SETTLED, 0, 2)]);
    let mut s = sink(10, (2, 6));
    assert_eq!(draw(&mut s, &mut art, &[band(9, 1)]), "");
}

#[test]
fn a_picture_is_whole_sixel_rows_inside_its_cells() {
    // 4 rows of 7 pixels are 28: 4 sixel rows of 6 fit, the fifth would
    // reach into the row under the card.
    let (mut s, mut art) = (sink(24, (2, 7)), Paint::new((2, 7)));
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 24)]);
}

#[test]
fn a_card_made_for_other_cells_is_fitted_to_these() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((4, 12)));
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 24)]);
}

#[test]
fn a_narrowed_band_shows_the_cards_left_part() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    let narrow = Band {
        cols: 3,
        ..band(3, 4)
    };
    let out = draw(&mut s, &mut art, &[narrow]);
    assert_eq!(pictures(&out), [(4, 5, 6, 24)]);
    assert!(
        defines(&out, [100, 0, 0]) && !defines(&out, [0, 0, 100]),
        "{out:?}"
    );
}

#[test]
fn the_entrance_is_every_engine_frame_each_a_picture_then_the_settled_card() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    assert_eq!(s.steps(), 8, "main's eight moving frames");
    for step in 1..=9 {
        let out = draw(&mut s, &mut art, &[Band { step, ..band(3, 4) }]);
        assert_eq!(pictures(&out).len(), 1, "step {step}");
    }
    let mut want: Vec<(u8, u16, u16)> = (1..=8).map(|f| (f, 0, 4)).collect();
    want.push((SETTLED, 0, 4));
    assert_eq!(art.asked, want);
    let few = Sixel::new(2, &Facts::default());
    assert_eq!(few.steps(), 2, "reduced motion keeps its own count");
}

#[test]
fn an_entrance_on_a_colour_not_known_is_the_settled_card_alone() {
    // A sixel's clear pixels draw nothing: a step laid over the one before
    // it, where neither can be made opaque, leaves the earlier one showing
    // where the card floated from. No page colour was answered here, and a
    // palette colour is never known to a terminal not asked the palette.
    for surround in [Colour::Default, Colour::Idx(4)] {
        let mut art = Paint::new((2, 6));
        let mut s = sink(24, (2, 6));
        let mut sent = 0;
        for step in [1, 4, 9] {
            let out = draw(
                &mut s,
                &mut art,
                &[Band {
                    step,
                    surround,
                    ..band(3, 4)
                }],
            );
            sent += pictures(&out).len();
        }
        assert_eq!(art.asked, [(SETTLED, 0, 4)], "{surround:?}");
        assert_eq!(sent, 1, "{surround:?}: one picture, never sent again");
    }
}

#[test]
fn a_clear_puts_every_card_up_again_and_leaving_writes_nothing() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    draw(&mut s, &mut art, &[band(3, 4)]);
    let mut out = Vec::new();
    s.reset(&mut out);
    assert_eq!(out, b"");
    let again = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&again).len(), 1);
    s.prepare(CARD, &mut art, &mut out);
    assert_eq!(out, b"", "nothing goes ahead");
    let anew = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&anew).len(), 1, "a card drawn anew goes up again");
    s.leave(&mut out);
    assert!(
        out.is_empty(),
        "sixel has no delete: the screen goes with it"
    );
}

#[test]
fn a_cards_clear_corners_take_the_colour_it_sits_on() {
    let mut art = Paint::new((2, 6));
    art.alpha = 0;
    let mut s = sink(24, (2, 6));
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    // 16, 20, 24 at sixel's whole percents.
    assert!(defines(&out, [6, 8, 9]), "{out:?}");
    let facts = Facts {
        colours: [None, Some((255, 255, 255)), None],
        ..Facts::default()
    };
    let mut s = Sixel::new(8, &facts);
    s.screen(24, 80, Some((2, 6)));
    let page = Band {
        surround: Colour::Default,
        ..band(3, 4)
    };
    let out = draw(&mut s, &mut art, &[page]);
    assert!(defines(&out, [100, 100, 100]), "{out:?}");
    s.page((0, 0, 0));
    s.reset(&mut Vec::new());
    let out = draw(&mut s, &mut art, &[page]);
    assert!(defines(&out, [0, 0, 0]), "the new page: {out:?}");
}

/// The first sixel picture in `out`.
fn first_sixel(out: &str) -> &[u8] {
    let at = out.find("\x1bP").unwrap();
    let end = at + out[at..].find("\x1b\\").unwrap() + 2;
    &out.as_bytes()[at..end]
}

/// The plain theme's dark card with its clear margin, rounded corner and
/// shadow ([`sixel_tests::edged_strip`]), 120 by 12 pixels: 5 columns by 4
/// rows of cells of 24 by 3, drawn at its own size.
fn edged_art() -> (Paint, Band) {
    let mut art = Paint::new((24, 3));
    art.img = Some(sixel_tests::dark_edged());
    let band = Band {
        surround: Colour::Default,
        ..band(3, 4)
    };
    (art, band)
}

#[test]
fn foot_and_windows_terminal_leave_a_cards_clear_pixels_clear_as_before() {
    for terminal in [Terminal::Foot, Terminal::WindowsTerminal, Terminal::Unknown] {
        let (mut art, band) = edged_art();
        let mut s = make_paced(Sink::Sixel, 10, 1, 0, &Facts::default(), terminal);
        s.screen(24, 80, Some((24, 3)));
        let mut out = Vec::new();
        s.draw(&[], &[band], &mut art, &mut out);
        let out = String::from_utf8(out).unwrap();
        assert_eq!(
            first_sixel(&out),
            sixel_tests::FOOT_EDGED.as_bytes(),
            "{terminal:?}: {out:?}"
        );
    }
}

#[test]
fn iterm2_leaves_no_pixel_clear_on_the_colour_under_the_card_else_its_own() {
    let card = sixel_tests::DARK[2];
    for (surround, page, want) in [
        (Colour::Default, None, card),
        (Colour::Default, Some((255, 255, 255)), [255, 255, 255]),
        (Colour::Rgb(0x0c, 0x10, 0x18), None, [0x0c, 0x10, 0x18]),
    ] {
        let (mut art, band) = edged_art();
        let facts = Facts {
            colours: [None, page, None],
            ..Facts::default()
        };
        let mut s = make_paced(Sink::Sixel, 10, 1, 0, &facts, Terminal::Iterm2);
        s.screen(24, 80, Some((24, 3)));
        let mut out = Vec::new();
        s.draw(&[], &[Band { surround, ..band }], &mut art, &mut out);
        let out = String::from_utf8(out).unwrap();
        let (w, pixels) = sixel_tests::decode(first_sixel(&out));
        let clear = pixels.iter().filter(|p| p.is_none()).count();
        assert_eq!(clear, 0, "{surround:?} {page:?}: {clear} pixels left clear");
        for (x, y) in [(0, 0), (60, 1), (3, 3), (13, 2), (115, 11)] {
            let got = pixels[y * w + x].unwrap();
            assert!(
                (0..3).all(|i| sixel_tests::within_half_a_percent(got[i], want[i])),
                "{surround:?} {page:?}: margin at {x},{y} painted {got:?} percent, want {want:?}"
            );
        }
    }
}

fn frame(bands: &[Band]) -> Frame {
    Frame {
        rows: 12,
        cols: 20,
        cells: vec![Cell::default(); 12 * 20],
        bands: bands.to_vec(),
        ..Frame::default()
    }
}

/// Whether `out` writes on row `row`, from 1.
fn writes_row(out: &[u8], row: u16) -> bool {
    let at = format!("\x1b[{row};");
    String::from_utf8_lossy(out).contains(&at)
}

#[test]
fn the_cells_a_sixel_left_are_written_again_and_no_other_sinks() {
    let mut art = Paint::new((2, 6));
    let (one, two) = (frame(&[band(2, 3)]), frame(&[band(6, 3)]));
    let mut enc = Encoder::default();
    let mut s = sink(12, (2, 6));
    enc.frame(&one, &mut s, &mut art);
    let out = enc.frame(&two, &mut s, &mut art);
    for row in 3..=5 {
        assert!(
            writes_row(&out, row),
            "row {row}: {:?}",
            String::from_utf8_lossy(&out)
        );
    }
    // A step in place covers what it replaces.
    let stepped = frame(&[Band {
        step: 4,
        ..band(6, 3)
    }]);
    let out = enc.frame(&stepped, &mut s, &mut art);
    let said = String::from_utf8_lossy(&out);
    assert_eq!(said.matches("\x1b[7;").count(), 1, "{said:?}");
    assert!(!writes_row(&out, 8) && !writes_row(&out, 9), "{said:?}");
    // kitty pictures go by their ids: nothing is written again there.
    let mut enc = Encoder::default();
    let mut precut = Precut::new(0);
    enc.frame(&one, &mut precut, &mut art);
    let out = enc.frame(&two, &mut precut, &mut art);
    assert!(!(3..=5).any(|row| writes_row(&out, row)));
}

/// The colour the unit tests' bands sit on.
const GROUND: Colour = Colour::Rgb(16, 20, 24);

/// The first picture `s` has to make, made here and given back.
fn make_one(s: &mut Sixel, art: &mut Paint, ground: Colour) {
    if let Some((key, work)) = s.ahead(art, ground) {
        s.made(key, work());
    }
}

/// Every picture `s` has to make ahead, made: whether each was the one the
/// next step writes.
fn make_all(s: &mut Sixel, art: &mut Paint) -> Vec<bool> {
    let mut next = Vec::new();
    while let Some(first) = s.making() {
        next.push(first);
        make_one(s, art, GROUND);
    }
    next
}

#[test]
fn an_entrance_is_made_ahead_and_each_step_is_only_a_write() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.prepare(CARD, &mut art, &mut Vec::new());
    let next = make_all(&mut s, &mut art);
    let mut want: Vec<(u8, u16, u16)> = (1..=8).map(|f| (f, 0, 4)).collect();
    want.push((SETTLED, 0, 4));
    assert_eq!(art.asked, want, "every picture, in the order shown");
    assert_eq!(next.first(), Some(&true), "the reveal's is the next step's");
    assert!(next[1..].iter().all(|n| !n), "the rest are later ones");
    // The steps ask the art for nothing, and write what a step made in its
    // own frame writes.
    let (mut own, mut fresh) = (sink(24, (2, 6)), Paint::new((2, 6)));
    for step in 1..=9 {
        let band = Band { step, ..band(3, 4) };
        let out = draw(&mut s, &mut art, &[band]);
        assert_eq!(art.asked.len(), 9, "step {step} made nothing");
        assert_eq!(out, draw(&mut own, &mut fresh, &[band]), "step {step}");
    }
    assert!(s.making().is_none() && s.ahead.is_empty(), "none kept");
}

#[test]
fn the_next_steps_picture_is_made_first_and_one_made_late_is_put_up_still() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.prepare(CARD, &mut art, &mut Vec::new());
    make_one(&mut s, &mut art, GROUND);
    assert_eq!(
        s.making(),
        Some(false),
        "the reveal's made, a later one next"
    );
    draw(
        &mut s,
        &mut art,
        &[Band {
            step: 1,
            ..band(3, 4)
        }],
    );
    assert_eq!(s.making(), Some(true), "step 2's is the next step's");
    // Step 2 comes before its picture was made: it is made in its frame.
    let out = draw(
        &mut s,
        &mut art,
        &[Band {
            step: 2,
            ..band(3, 4)
        }],
    );
    assert_eq!(pictures(&out).len(), 1);
    assert_eq!(art.asked, [(1, 0, 4), (2, 0, 4)]);
    assert_eq!(s.making(), Some(true), "step 3's is next");
}

#[test]
fn a_guess_that_misses_is_made_in_its_frame_and_the_steps_after_from_its_band() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.prepare(CARD, &mut art, &mut Vec::new());
    make_all(&mut s, &mut art);
    art.asked.clear();
    // Shown at the screen's foot: its last row is cut.
    let low = band(20, 4);
    let out = draw(&mut s, &mut art, &[Band { step: 1, ..low }]);
    assert_eq!(pictures(&out), [(21, 5, 10, 18)]);
    assert_eq!(art.asked, [(1, 0, 3)], "made in its frame, as it shows");
    assert_eq!(s.ahead.len(), 8, "the guesses gone, its steps queued");
    make_all(&mut s, &mut art);
    for step in 2..=9 {
        let out = draw(&mut s, &mut art, &[Band { step, ..low }]);
        assert_eq!(pictures(&out), [(21, 5, 10, 18)], "step {step}");
    }
    assert_eq!(art.asked.len(), 9, "each made once");
}

#[test]
fn a_card_on_screen_drawn_anew_and_a_settled_one_make_nothing_ahead() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(s.making(), None, "a settled card has no step to come");
    s.prepare(CARD, &mut art, &mut Vec::new());
    assert_eq!(s.making(), None, "drawn anew on screen: it shows settled");
    s.leave(&mut Vec::new());
    s.prepare(CARD, &mut art, &mut Vec::new());
    assert_eq!(
        s.making(),
        Some(true),
        "off screen: its entrance is to come"
    );
    s.leave(&mut Vec::new());
    assert_eq!(s.making(), None, "leaving keeps none");
}

#[test]
fn on_a_colour_not_known_only_the_settled_card_is_made_ahead() {
    let mut art = Paint::new((2, 6));
    let mut s = sink(24, (2, 6));
    s.prepare(CARD, &mut art, &mut Vec::new());
    while s.making().is_some() {
        make_one(&mut s, &mut art, Colour::Default);
    }
    assert_eq!(art.asked, [(SETTLED, 0, 4)]);
}

#[test]
fn pictures_made_ahead_keep_to_their_bound_the_newest_cards_first() {
    let mut art = Paint::new((2, 6));
    let mut s = sink(24, (2, 6));
    for card in 1..=5 {
        s.prepare(card, &mut art, &mut Vec::new());
        assert!(s.ahead.len() <= super::MOST_AHEAD, "card {card}");
        assert!(s.ahead.iter().any(|a| a.band.card == card), "card {card}");
    }
}

#[test]
fn pictures_made_ahead_keep_to_their_bytes() {
    let mut art = Paint::new((2, 6));
    let mut s = sink(24, (2, 6));
    s.prepare(CARD, &mut art, &mut Vec::new());
    make_one(&mut s, &mut art, GROUND);
    let one = s.ahead[0].made.as_ref().unwrap().1.len();
    s.most_bytes = 2 * one;
    make_one(&mut s, &mut art, GROUND);
    assert_eq!(s.making(), None, "two pictures held: no third");
    draw(
        &mut s,
        &mut art,
        &[Band {
            step: 1,
            ..band(3, 4)
        }],
    );
    assert_eq!(s.making(), Some(false), "one shown: room for another");
}

/// The bound holds for whoever is handed the next picture, not only for
/// [`BandSink::making`]: past it none made ahead is handed out, but a
/// picture a frame owes still is.
#[test]
fn past_the_bound_only_an_owed_picture_is_handed_out() {
    let mut art = Paint::new((2, 6));
    let mut s = sink(24, (2, 6));
    s.prepare(CARD, &mut art, &mut Vec::new());
    make_one(&mut s, &mut art, GROUND);
    let one = s.ahead[0].made.as_ref().unwrap().1.len();
    s.most_bytes = one;
    assert!(
        s.ahead.iter().any(|a| a.made.is_none()),
        "more steps wait to be made"
    );
    assert!(
        s.ahead(&mut art, GROUND).is_none(),
        "one picture held: no second"
    );
    let mut s = sink(24, (2, 6));
    s.most_bytes = 0;
    s.owing(true);
    draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(s.owed(), [CARD]);
    assert!(s.ahead(&mut art, GROUND).is_some(), "the owed picture");
}

#[test]
fn cards_entering_on_screen_leave_no_room_for_a_guess_past_the_bound() {
    let mut art = Paint::new((2, 6));
    let mut s = sink(24, (2, 6));
    // Five cards entering at once, each with eight steps to come.
    let entering: Vec<Band> = (1..=5u16)
        .map(|n| Band {
            card: CardId::from(n),
            step: 1,
            ..band(4 * n, 4)
        })
        .collect();
    draw(&mut s, &mut art, &entering);
    assert_eq!(s.ahead.len(), super::MOST_AHEAD);
    s.prepare(CARD, &mut art, &mut Vec::new());
    assert_eq!(s.ahead.len(), super::MOST_AHEAD, "no guess past the bound");
    assert!(s.ahead.iter().all(|a| a.band.card != CARD));
}

/// While owing (ADR-144), a band whose picture is not made writes none and
/// asks for nothing in its frame: its making is handed out, and the frame
/// after it came back writes it, at the band's place then.
#[test]
fn an_owed_picture_is_made_away_and_written_where_its_band_is_then() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [], "{out:?}");
    assert!(art.asked.is_empty(), "nothing made in the frame");
    assert_eq!(s.owed(), [CARD]);
    assert_eq!(s.making(), Some(true), "the owed picture first");
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    assert_eq!(s.making(), None, "it is being made");
    // The text moved the card up two rows meanwhile: still owed there.
    let out = draw(&mut s, &mut art, &[band(1, 4)]);
    assert_eq!(pictures(&out), [], "{out:?}");
    assert!(s.made(key, work()), "a band on screen has its picture");
    let out = draw(&mut s, &mut art, &[band(1, 4)]);
    assert_eq!(pictures(&out), [(2, 5, 10, 24)], "at its place now");
    assert_eq!(art.asked, [(SETTLED, 0, 4)], "made once");
    assert_eq!(s.owed(), Vec::<CardId>::new());
    assert!(draw(&mut s, &mut art, &[band(1, 4)]).is_empty(), "kept");
}

/// An owed picture that came back made is not asked for again before the
/// frame that writes it (ADR-144): the maker would make it once more, and
/// once more after that until that frame, and a coming step's picture
/// would wait behind it.
#[test]
fn an_owed_picture_made_is_not_asked_for_again_before_its_frame() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    assert!(s.made(key, work()), "a band on screen has its picture");
    assert_eq!(s.owed(), [CARD], "not on screen until its frame");
    assert_eq!(s.making(), None, "made: nothing to make");
    assert!(s.ahead(&mut art, GROUND).is_none(), "not asked for again");
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 24)], "written in its frame");
    assert_eq!(art.asked, [(SETTLED, 0, 4)], "made once");
}

/// A picture made of a card drawn anew since, or of a cut no band has any
/// more, is not written: the band owes the picture of what it shows.
#[test]
fn a_picture_made_of_what_a_band_no_longer_shows_is_not_written() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.prepare(CARD, &mut art, &mut Vec::new());
    assert!(!s.made(key, work()), "drawn anew since");
    assert_eq!(s.owed(), [CARD]);
    // Cut at the screen's foot before its picture came back.
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    let low = band(20, 4);
    assert_eq!(pictures(&draw(&mut s, &mut art, &[low])), []);
    assert!(!s.made(key, work()), "of four rows; three show");
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    assert!(s.made(key, work()));
    let out = draw(&mut s, &mut art, &[low]);
    assert_eq!(pictures(&out), [(21, 5, 10, 18)]);
}

/// A picture a frame owes is made before any made ahead: the agent's text
/// went on without it, and its card's entrance waits for it.
#[test]
fn an_owed_picture_is_made_before_those_ahead() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    s.prepare(CARD, &mut art, &mut Vec::new());
    // Revealed at the screen's foot before anything was made: cut, so the
    // guesses go and its later steps are queued at its band.
    let low = Band {
        step: 1,
        ..band(20, 4)
    };
    assert_eq!(pictures(&draw(&mut s, &mut art, &[low])), []);
    assert_eq!(s.owed(), [CARD]);
    assert!(!s.ahead.is_empty(), "later steps wait to be made ahead");
    assert_eq!(s.making(), Some(true));
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    assert_eq!(art.asked, [(1, 0, 3)], "the owed step's first");
    assert!(s.made(key, work()), "the owed one");
    assert_eq!(pictures(&draw(&mut s, &mut art, &[low])), [(21, 5, 10, 18)]);
}

/// Not owing, a band's picture is made in its frame, as before ADR-144.
#[test]
fn a_sink_not_owing_makes_a_picture_in_its_frame() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    s.owing(false);
    let out = draw(&mut s, &mut art, &[band(3, 4)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 24)]);
    assert_eq!(s.owed(), Vec::<CardId>::new());
}

/// A picture a frame owes that the maker made none of (ADR-144): its band
/// shows as it would have, nothing, and is not asked for again.
#[test]
fn an_owed_picture_none_was_made_of_is_not_asked_for_again() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, _) = s.ahead(&mut art, GROUND).unwrap();
    assert!(!s.made(key, None), "nothing to write");
    assert_eq!(s.owed(), Vec::<CardId>::new());
    assert_eq!(s.making(), None, "not asked for again");
    assert_eq!(draw(&mut s, &mut art, &[band(3, 4)]), "");
}

/// A picture made ahead that came back as none leaves the queue: the next
/// one is made, and the step that wanted it is made in its frame.
#[test]
fn a_picture_ahead_none_was_made_of_leaves_the_queue() {
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.prepare(CARD, &mut art, &mut Vec::new());
    let queued = s.ahead.len();
    let first = s.ahead[0].band.step;
    let (key, _) = s.ahead(&mut art, GROUND).unwrap();
    assert!(!s.made(key, None));
    assert_eq!(s.ahead.len(), queued - 1, "it went");
    assert!(s.ahead.iter().all(|a| a.band.step != first));
    assert_eq!(s.making(), Some(true), "the next step's is made next");
}

/// [`Paint`] that has no pixels of its card at all.
struct Bare;

impl Art for Bare {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((5, 4))
    }
}

/// A band whose picture is owed but whose card has no pixels to make it
/// from shows as it would have, nothing, and owes none: no picture is asked
/// for, and its card's entrance does not wait.
#[test]
fn an_owed_band_whose_card_has_no_pixels_owes_nothing() {
    let mut s = sink(24, (2, 6));
    s.owing(true);
    s.draw(&[], &[band(3, 4)], &mut Bare, &mut Vec::new());
    assert_eq!(s.owed(), [CARD]);
    assert!(s.ahead(&mut Bare, GROUND).is_none(), "nothing to make");
    assert_eq!(s.owed(), Vec::<CardId>::new());
    assert_eq!(s.making(), None);
}

/// A card cut anew while the maker makes the cut it owed before waits one
/// make of its own from when it was first owed (ADR-144): its frame makes
/// it then, the card's make as last measured, and the picture of the cut
/// it showed before is not written.
#[test]
fn an_owed_card_cut_anew_is_made_in_its_frame_after_one_make() {
    let ms = Duration::from_millis;
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    let cut = |first: u16| Band {
        first,
        rows: 4 - first,
        ..band(3, 4)
    };
    // The card's picture made away in 30 ms.
    s.at(ms(0));
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.took(key, ms(30));
    assert!(s.made(key, work()));
    s.at(ms(30));
    assert_eq!(pictures(&draw(&mut s, &mut art, &[band(3, 4)])).len(), 1);
    // Cut anew: owed, and the maker begins it.
    s.at(ms(40));
    draw(&mut s, &mut art, &[cut(1)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    // Cut anew again while owed, the maker still making the cut before.
    s.at(ms(56));
    draw(&mut s, &mut art, &[cut(2)]);
    assert_eq!(s.wake(Duration::MAX), Some(ms(70)), "one make of its own");
    let asked = art.asked.len();
    s.at(ms(60));
    assert_eq!(pictures(&draw(&mut s, &mut art, &[cut(2)])), []);
    assert_eq!(art.asked.len(), asked, "none made in a frame before");
    s.at(ms(70));
    let out = draw(&mut s, &mut art, &[cut(2)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 12)], "made in its frame");
    assert_eq!(s.owed(), Vec::<CardId>::new());
    assert!(!s.made(key, work()), "of a cut it no longer shows");
}

/// A maker come free takes the cut an owed card shows now, not one it
/// showed before, and the card whose picture as its band shows it the
/// maker has begun waits for it past one make of its own (ADR-144): it
/// comes within one make of its beginning, and is not made a second time
/// in a frame.
#[test]
fn an_owed_card_whose_picture_the_maker_began_waits_for_it() {
    let ms = Duration::from_millis;
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    let cut = |first: u16| Band {
        first,
        rows: 4 - first,
        ..band(3, 4)
    };
    s.at(ms(0));
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.took(key, ms(30));
    assert!(s.made(key, work()));
    s.at(ms(30));
    assert_eq!(pictures(&draw(&mut s, &mut art, &[band(3, 4)])).len(), 1);
    // Cut anew: owed, and the maker begins it.
    s.at(ms(40));
    draw(&mut s, &mut art, &[cut(1)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    // Cut anew again; the maker comes free and takes the cut shown now.
    s.at(ms(48));
    draw(&mut s, &mut art, &[cut(2)]);
    assert!(!s.made(key, work()), "of a cut it no longer shows");
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.at(ms(70));
    assert_eq!(s.wake(Duration::MAX), None, "no frame called for it");
    assert_eq!(pictures(&draw(&mut s, &mut art, &[cut(2)])), []);
    s.took(key, ms(30));
    assert!(s.made(key, work()));
    s.at(ms(78));
    let out = draw(&mut s, &mut art, &[cut(2)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 12)], "the maker's");
    assert_eq!(art.asked.len(), 3, "each made once, away");
}

/// A card owed while the maker makes another card's picture waits one make
/// of its own, as the maker last took for it, from when it was first owed,
/// not as long as the maker last took for that other card (ADR-144); then
/// its frame makes it.
#[test]
fn an_owed_card_waits_one_make_of_its_own() {
    let ms = Duration::from_millis;
    let (mut s, mut art) = (sink(24, (2, 6)), Paint::new((2, 6)));
    s.owing(true);
    let other = Band {
        card: OTHER,
        ..band(10, 4)
    };
    let cut = |b: Band| Band {
        first: 1,
        rows: 3,
        ..b
    };
    // The card's picture made away in 30 ms.
    s.at(ms(0));
    draw(&mut s, &mut art, &[band(3, 4)]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.took(key, ms(30));
    assert!(s.made(key, work()));
    s.at(ms(30));
    assert_eq!(pictures(&draw(&mut s, &mut art, &[band(3, 4)])).len(), 1);
    // The other card's in 3 ms.
    s.at(ms(40));
    draw(&mut s, &mut art, &[band(3, 4), other]);
    let (key, work) = s.ahead(&mut art, GROUND).unwrap();
    s.took(key, ms(3));
    assert!(s.made(key, work()));
    s.at(ms(43));
    assert_eq!(
        pictures(&draw(&mut s, &mut art, &[band(3, 4), other])).len(),
        1
    );
    // The other cut anew, the maker making it; then the card cut anew.
    s.at(ms(50));
    draw(&mut s, &mut art, &[band(3, 4), cut(other)]);
    assert!(
        s.ahead(&mut art, GROUND).is_some(),
        "the other's, the maker busy"
    );
    s.at(ms(51));
    draw(&mut s, &mut art, &[cut(band(3, 4)), cut(other)]);
    assert_eq!(s.wake(Duration::MAX), Some(ms(81)), "one make of its own");
    let asked = art.asked.len();
    s.at(ms(60));
    assert_eq!(
        pictures(&draw(&mut s, &mut art, &[cut(band(3, 4)), cut(other)])),
        []
    );
    assert_eq!(art.asked.len(), asked, "none made in a frame");
    s.at(ms(81));
    let out = draw(&mut s, &mut art, &[cut(band(3, 4)), cut(other)]);
    assert_eq!(pictures(&out), [(4, 5, 10, 18)], "made in its frame");
    assert_eq!(s.owed(), [OTHER], "the other's being made");
}
