//! The hover readout over a card and its legend sent again (ADR-173),
//! byte for byte, on the placeholder route.

use std::time::Duration;

use tiles_term::detect::Route;
use tiles_term::kitty;

use super::super::over::OVER_IMAGES;
use super::super::{Painter, Piece, Standing};
use super::{BLOCK, FIRST_CARD, Fake, GREY, contains};

/// A card's cell in the fake's pictures: 40 by 18 pixels over 20 by 3
/// cells.
const CELL: (f64, f64) = (2.0, 6.0);

/// The ring and the tooltip, in the picture's pixels: the ring on cell
/// (2, 1) two pixels in, the tooltip from cell (5, 0) over two rows.
fn pieces() -> [Piece<'static>; 2] {
    [
        Piece {
            x: 5,
            y: 8,
            width: 3,
            height: 3,
            zlib: b"ring",
        },
        Piece {
            x: 10,
            y: 0,
            width: 8,
            height: 12,
            zlib: b"tip",
        },
    ]
}

/// The bytes that place [`pieces`] as images `ids` over the card at the
/// screen's top left, the cursor put back at (`y`, `x`).
fn placed(ids: [u32; 2], (y, x): (u16, u16)) -> Vec<u8> {
    let mut out = b"\x1b[?2026h".to_vec();
    out.extend(b"\x1b[2;3H");
    out.extend(kitty::show_rgba_zlib(
        ids[0],
        3,
        3,
        b"ring",
        kitty::Placement {
            placement: 1,
            x_px: 1,
            y_px: 2,
            z: 2,
        },
    ));
    out.extend(b"\x1b[1;6H");
    out.extend(kitty::show_rgba_zlib(
        ids[1],
        8,
        12,
        b"tip",
        kitty::Placement {
            placement: 1,
            x_px: 0,
            y_px: 0,
            z: 2,
        },
    ));
    out.into_iter()
        .chain(format!("\x1b[{};{}H\x1b[?2026l", y + 1, x + 1).into_bytes())
        .collect()
}

fn deletes(ids: [u32; 2]) -> Vec<u8> {
    [kitty::delete(ids[0]), kitty::delete(ids[1])].concat()
}

/// A painter on the placeholder route with the fake's card settled at the
/// screen's top left, the harness's mouse on in the SGR encoding.
fn settled() -> Painter<Fake> {
    let mut p = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default());
    let _ = p.feed(b"\x1b[?1003h\x1b[?1006h");
    let _ = p.feed(BLOCK);
    p
}

#[test]
fn a_settled_card_stands_where_its_block_is_and_answers_for_its_cells() {
    let p = settled();
    assert!(p.sgr_mouse());
    let standing = p.standing();
    let s = Standing {
        row: 0,
        col: 0,
        first: 0,
        rows: 3,
        cols: 20,
    };
    assert_eq!(standing, vec![("a1b2c3".to_string(), s)]);
    assert_eq!(s.cell(2, 19), Some((19, 2)));
    assert_eq!(s.cell(3, 0), None);
    assert_eq!(s.cell(0, 20), None);
    // A harness with no mouse, or another encoding, gets none read.
    let mut q = Painter::new(10, 40, Route::KittyPlaceholders, Fake::default());
    assert!(!q.sgr_mouse());
    let _ = q.feed(b"\x1b[?1003h");
    assert!(!q.sgr_mouse(), "the default encoding is not read");
    // Nothing stands on another route.
    let mut r = Painter::new(10, 40, Route::Sixel, Fake::default());
    let _ = r.feed(BLOCK);
    assert_eq!(r.standing(), Vec::new());
}

#[test]
fn the_readout_goes_over_the_card_and_the_next_replaces_it_once_placed() {
    let mut p = settled();
    let cursor = p.parser.screen().cursor_position();
    let first = p.place_over("a1b2c3", &pieces(), CELL);
    assert_eq!(
        first,
        placed(OVER_IMAGES[0], cursor),
        "{}",
        String::from_utf8_lossy(&first)
    );
    assert_eq!(p.over_card(), Some("a1b2c3"));
    // The next readout under the other pair of ids, then the old one goes.
    let second = p.place_over("a1b2c3", &pieces(), CELL);
    let mut want = placed(OVER_IMAGES[1], cursor);
    let end = want.len() - b"\x1b[1;1H\x1b[?2026l".len();
    want.splice(end..end, deletes(OVER_IMAGES[0]));
    assert_eq!(second, want, "{}", String::from_utf8_lossy(&second));
    // Taken away when the pointer leaves the card.
    let gone = p.clear_over();
    assert_eq!(
        gone,
        [
            b"\x1b[?2026h".to_vec(),
            deletes(OVER_IMAGES[1]),
            b"\x1b[4;1H\x1b[?2026l".to_vec()
        ]
        .concat()
    );
    assert_eq!(p.over_card(), None);
    assert_eq!(p.clear_over(), b"", "nothing left to take away");
}

/// kitty frees at a delete of any image's data (`d=I`) every image with no
/// placement: a readout taken away while another card's entrance waits,
/// sent and not shown yet, goes with its data kept (`d=i`), and its data
/// goes at the first tick none waits; a pair of ids placed again in the
/// meantime is not freed with them.
#[test]
fn a_readout_taken_away_while_an_entrance_waits_keeps_its_data_until_none_does() {
    let mut p = settled();
    // Entrances play only with motion on.
    p.motion = true;
    p.entrances.insert(
        "dddddd".into(),
        super::super::Entrance {
            image: super::FIRST_IMAGE,
            size_px: (40, 30),
            last: 4,
            frame_ms: 50,
            shown: 1,
            state: super::super::Play::Ready,
            queued: Duration::ZERO,
        },
    );
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    let second = p.place_over("a1b2c3", &pieces(), CELL);
    assert!(
        !contains(&second, b"d=I"),
        "{}",
        String::from_utf8_lossy(&second)
    );
    assert!(contains(&second, &kitty::unplace(OVER_IMAGES[0][0])));
    let third = p.place_over("a1b2c3", &pieces(), CELL);
    assert!(
        !contains(&third, b"d=I"),
        "{}",
        String::from_utf8_lossy(&third)
    );
    assert!(!contains(&p.tick(Duration::from_millis(50)), b"d=I"));
    p.entrances.clear();
    // The first pair shows again: only the second's data goes.
    let freed = p.tick(Duration::from_millis(100));
    assert!(contains(&freed, &deletes(OVER_IMAGES[1])), "{freed:?}");
    for image in OVER_IMAGES[0] {
        assert!(
            !contains(&freed, &kitty::delete(image)),
            "{image}: {freed:?}"
        );
    }
    assert!(p.tick(Duration::from_millis(150)).is_empty(), "freed once");
    let gone = p.clear_over();
    assert!(contains(&gone, &deletes(OVER_IMAGES[0])), "none waits now");
}

#[test]
fn a_readout_that_would_leave_the_cards_cells_is_not_placed() {
    let mut p = settled();
    for (x, y) in [(-1, 0), (0, 10), (36, 0)] {
        let piece = Piece {
            x,
            y,
            width: 6,
            height: 10,
            zlib: b"tip",
        };
        assert_eq!(p.place_over("a1b2c3", &[piece], CELL), b"", "{x},{y}");
        assert_eq!(p.over_card(), None);
    }
    // Nor over a card that does not stand on screen.
    assert_eq!(p.place_over("d4e5f6", &pieces(), CELL), b"");
}

#[test]
fn nothing_is_written_inside_the_harnesss_sequence() {
    let mut p = settled();
    let _ = p.feed(b"\x1b[3");
    assert_eq!(p.place_over("a1b2c3", &pieces(), CELL), b"");
    assert_eq!(p.resend("a1b2c3", b"png"), (Vec::new(), false));
    let _ = p.feed(b"1m");
    let placed = p.place_over("a1b2c3", &pieces(), CELL);
    assert!(contains(&placed, b"a=T"), "placed once the sequence ends");
    let _ = p.feed(b"\x1b[3");
    assert_eq!(p.clear_over(), b"");
    assert_eq!(p.over_card(), Some("a1b2c3"), "still standing");
    let _ = p.feed(b"1m");
    assert!(contains(&p.clear_over(), &deletes(OVER_IMAGES[0])));
    assert_eq!(p.over_card(), None);
}

#[test]
fn a_frame_that_writes_a_row_of_the_card_takes_the_readout_away() {
    let mut p = settled();
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    // A row under the card: the readout stays.
    let out = p.feed(b"\x1b[6;1Hstatus");
    assert!(!contains(&out, &kitty::delete(OVER_IMAGES[0][0])));
    assert_eq!(p.over_card(), Some("a1b2c3"));
    // The card's second row written, even with the same text.
    let out = p.feed(b"\x1b[2;1H[tile:a1b2c3 02/03]");
    assert!(
        contains(&out, &deletes(OVER_IMAGES[0])),
        "{}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(p.over_card(), None);
}

#[test]
fn a_card_that_moves_takes_its_readout_with_it() {
    let mut p = settled();
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    // The harness scrolls its view: the block now starts a row lower.
    let out = p.feed(b"\x1b[1;1H\x1b[L");
    assert!(contains(&out, &deletes(OVER_IMAGES[0])));
    assert_eq!(p.over_card(), None);
    let standing = p.standing();
    assert_eq!(standing[0].1.row, 1);
}

#[test]
fn a_resize_and_a_switch_of_screen_take_the_readout_away() {
    let mut p = settled();
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    let out = p.resize(12, 40);
    assert!(contains(&out, &deletes(OVER_IMAGES[0])));
    assert_eq!(p.over_card(), None);
    let _ = p.feed(BLOCK);
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    let out = p.feed(b"\x1b[?1049h");
    assert!(contains(&out, &deletes(OVER_IMAGES[0])));
    assert_eq!(p.over_card(), None);
}

#[test]
fn a_card_drawn_again_in_a_theme_takes_its_readout_away_and_is_told() {
    let mut p =
        Painter::new(10, 40, Route::KittyPlaceholders, Fake::default()).with_motion(Some(GREY));
    let _ = p.feed(BLOCK);
    let _ = p.tick(Duration::from_millis(50));
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    assert_eq!(p.over_card(), Some("a1b2c3"));
    p.pictures.png = Some(b"dark".to_vec());
    p.pictures.redrawn = vec!["a1b2c3".into()];
    let swap = p.tick(Duration::from_millis(100));
    assert_eq!(
        swap,
        [
            deletes(OVER_IMAGES[0]),
            kitty::virtual_png(FIRST_CARD, b"dark", 20, 3)
        ]
        .concat()
    );
    assert_eq!(p.take_swapped(), vec!["a1b2c3".to_string()]);
    assert_eq!(p.take_swapped(), Vec::<String>::new());
}

#[test]
fn a_legend_click_sends_the_card_again_under_its_image_id() {
    let mut p = settled();
    let _ = p.place_over("a1b2c3", &pieces(), CELL);
    let cursor = p.parser.screen().cursor_position();
    let (out, sent) = p.resend("a1b2c3", b"hidden");
    assert!(sent);
    assert_eq!(
        out,
        [
            b"\x1b[?2026h".to_vec(),
            deletes(OVER_IMAGES[0]),
            kitty::virtual_png(FIRST_CARD, b"hidden", 20, 3),
            format!("\x1b[{};{}H\x1b[?2026l", cursor.0 + 1, cursor.1 + 1).into_bytes(),
        ]
        .concat(),
        "{}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(p.over_card(), None);
    // Not for a card that does not stand on screen.
    assert_eq!(p.resend("d4e5f6", b"hidden"), (Vec::new(), false));
}

#[test]
fn inside_the_harnesss_own_update_the_readout_goes_in_it() {
    let mut p = settled();
    let _ = p.feed(b"\x1b[?2026h");
    let out = p.place_over("a1b2c3", &pieces(), CELL);
    assert!(!out.starts_with(b"\x1b[?2026h") && !out.ends_with(b"\x1b[?2026l"));
    assert!(contains(&out, b"i=5242624,p=1"));
}

#[test]
fn a_card_whose_entrance_ends_with_the_harness_silent_stands_once_handed_over() {
    // The harness types the block whole while the entrance plays over it
    // placed early, then writes nothing more.
    let mut p = super::sent_ahead(3);
    let _ = p.feed(b"\x1b[?1003h\x1b[?1006h");
    let _ = p.feed(BLOCK);
    assert_eq!(p.standing(), Vec::new(), "not while the entrance plays");
    // Only ticks from here: the entrance stops on the settled card and the
    // early placement goes, and nothing else is written for it.
    let anim = super::FIRST_IMAGE;
    assert_eq!(
        p.tick(Duration::from_millis(100)),
        [
            kitty::show_frame(anim, 3),
            kitty::delete_placement(anim, 2),
            kitty::delete(anim + 2),
            kitty::delete(anim),
        ]
        .concat()
    );
    let s = Standing {
        row: 0,
        col: 0,
        first: 0,
        rows: 3,
        cols: 20,
    };
    assert_eq!(
        p.standing(),
        vec![("a1b2c3".to_string(), s)],
        "the card answers the pointer without the harness drawing again"
    );
    let cursor = p.parser.screen().cursor_position();
    assert_eq!(
        p.place_over("a1b2c3", &pieces(), CELL),
        placed(OVER_IMAGES[0], cursor),
        "the hover readout goes over it"
    );
}
