use std::sync::Arc;

use proptest::prelude::*;

use super::*;
use crate::compose::types::Colour;

fn band(row: u16, col: u16, cols: u16, first: u16) -> Band {
    Band {
        card: 0x00a1_b2c3,
        row,
        col,
        rows: 12,
        cols,
        first,
        card_rows: 12,
        card_cols: cols,
        step: 9,
        steps: 9,
        surround: Colour::Default,
    }
}

/// This Mac's cells, 8x17 CSS px, in device pixels at `scale`.
fn mac_cell(scale: u16) -> (u16, u16) {
    (8 * scale, 17 * scale)
}

/// The card plate of a card `cols` wide at `scale` on cells `cell`: the
/// engine's margins, 10 CSS px at the sides and 6 at the top.
fn plate(cols: u16, cell: (u16, u16), scale: i64) -> Px {
    let width = i64::from(cols) * i64::from(cell.0);
    (10 * scale, 6 * scale, width - 10 * scale, 400 * scale)
}

/// Both buttons as [`lay`] puts them over `b` on an 80-column screen at
/// scale 2, with a picture tagged `tag`.
fn pill(b: Band, tag: u8) -> Buttons {
    let cell = mac_cell(2);
    let laid = lay(
        &b,
        80,
        cell,
        2.0,
        plate(b.cols, cell, 2),
        &[Button::Copy, Button::Save],
    )
    .expect("the pill fits");
    Buttons {
        band: b,
        laid,
        zlib: Arc::new(vec![tag]),
    }
}

/// The kitty image ids each command in `bytes` places (`a=T`) or takes
/// away (`a=d`), in order.
fn commands(bytes: &[u8]) -> Vec<(bool, u32)> {
    let text = String::from_utf8_lossy(bytes);
    text.split("\x1b_G")
        .skip(1)
        .filter_map(|c| {
            let keys = c.split([';', '\x1b']).next()?;
            let id = keys.split(',').find_map(|k| k.strip_prefix("i="))?;
            let id = id.parse().ok()?;
            if keys.contains("a=T") {
                Some((true, id))
            } else if keys.contains("a=d") {
                Some((false, id))
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn the_pill_is_as_tall_as_two_rows_allow_and_as_wide_as_its_buttons() {
    // 2 x cell - 10, between 22 and 28 CSS px.
    assert!((pill_height(17.0) - 24.0).abs() < 1e-6);
    assert!((pill_height(14.0) - 22.0).abs() < 1e-6);
    assert!((pill_height(10.0) - 22.0).abs() < 1e-6);
    assert!((pill_height(19.0) - 28.0).abs() < 1e-6);
    assert!((pill_height(30.0) - 28.0).abs() < 1e-6);
    // Padding, a target, the gap with the separator, a target, padding.
    assert!((pill_width(2) - 56.0).abs() < 1e-6);
    assert!((pill_width(1) - 28.0).abs() < 1e-6);
}

#[test]
fn the_pictures_geometry_holds_the_pill_its_targets_and_separator() {
    use Button::{Copy, Save};
    // Scale 2, this Mac's cells: a 112x48 px pill with 4 px round it for
    // its shadow.
    let g = geometry(&[Copy, Save], mac_cell(2), 2.0);
    assert_eq!((g.width, g.height), (120, 56));
    assert_eq!(g.pill, (4, 4, 116, 52));
    assert_eq!(g.boxes, [(Copy, (8, 4, 56, 52)), (Save, (64, 4, 112, 52))]);
    assert_eq!(g.separator, Some((60, 16, 61, 40)));
    // Scale 1: half of each, the separator still one device pixel.
    let g = geometry(&[Copy, Save], mac_cell(1), 1.0);
    assert_eq!((g.width, g.height), (60, 28));
    assert_eq!(g.pill, (2, 2, 58, 26));
    assert_eq!(g.boxes, [(Copy, (4, 2, 28, 26)), (Save, (32, 2, 56, 26))]);
    assert_eq!(g.separator, Some((30, 8, 31, 20)));
    // Download alone: no separator.
    let g = geometry(&[Save], mac_cell(2), 2.0);
    assert_eq!((g.width, g.height), (64, 56));
    assert_eq!(g.boxes, [(Save, (8, 4, 56, 52))]);
    assert_eq!(g.separator, None);
}

#[test]
fn the_pill_sits_inside_the_card_plate_at_its_top_right_at_scale_2() {
    use Button::{Copy, Save};
    let cell = mac_cell(2);
    // A card 60 columns wide at column 4, its top row screen row 10: its
    // plate ends 20 px inside the picture's right edge and starts 12 px
    // below its top.
    let b = band(10, 4, 60, 0);
    let laid = lay(&b, 80, cell, 2.0, plate(60, cell, 2), &[Copy, Save]).unwrap();
    // The pill's right edge 16 px left of the plate's (picture x 924,
    // screen x 64 + 924), its top 8 px below the plate's top.
    assert_eq!(laid.pill, (876, 360, 988, 408));
    // The picture starts 4 px up and left of the pill: screen (872, 356),
    // cell (54, 10) plus 8 and 16 px.
    assert_eq!((laid.col, laid.row, laid.x_px, laid.y_px), (54, 10, 8, 16));
    assert_eq!(laid.geometry, geometry(&[Copy, Save], cell, 2.0));
    // The pill covers most of columns 55 to 61; each goes to the nearer
    // target. Of row 10 (y 340 to 374) it covers 14 px of 34, of row 11
    // all: both take row 11 alone.
    assert_eq!(
        laid.targets,
        [
            Target {
                button: Copy,
                col: 55,
                row: 11,
                cols: 3,
                rows: 1
            },
            Target {
                button: Save,
                col: 58,
                row: 11,
                cols: 4,
                rows: 1
            },
        ]
    );
    let copy = &laid.targets[0];
    assert!(copy.contains(55, 11) && copy.contains(57, 11));
    assert!(!copy.contains(58, 11) && !copy.contains(55, 10) && !copy.contains(54, 11));
    assert!(!copy.contains(55, 12));
}

#[test]
fn a_row_the_pill_covers_less_than_half_of_is_no_target() {
    use Button::{Copy, Save};
    // 16 px cells at scale 1: the plate's top at 6 px, the pill's 4 px
    // below it and 22 px tall, y 10 to 32. It covers 6 px of the card's
    // first row and all of its second: only the second is a target.
    let cell = (8, 16);
    let b = band(0, 0, 60, 0);
    let laid = lay(&b, 80, cell, 1.0, plate(60, cell, 1), &[Copy, Save]).unwrap();
    assert_eq!((laid.pill.1, laid.pill.3), (10, 32));
    for t in &laid.targets {
        assert_eq!((t.row, t.rows), (1, 1), "{t:?}");
        assert!(!t.contains(t.col, 0) && t.contains(t.col, 1));
    }
    assert_eq!(laid.targets.len(), 2);
}

#[test]
fn the_pill_sits_inside_the_card_plate_at_its_top_right_at_scale_1() {
    use Button::{Copy, Save};
    let cell = mac_cell(1);
    let b = band(10, 4, 60, 0);
    let laid = lay(&b, 80, cell, 1.0, plate(60, cell, 1), &[Copy, Save]).unwrap();
    // Plate right at picture x 470, the pill's right 8 px left of it; its
    // top 4 px below the plate's top at 6.
    assert_eq!(laid.pill, (438, 180, 494, 204));
    assert_eq!((laid.col, laid.row, laid.x_px, laid.y_px), (54, 10, 4, 8));
    assert_eq!(
        laid.targets
            .iter()
            .map(|t| (t.button, t.col, t.row, t.cols, t.rows))
            .collect::<Vec<_>>(),
        [(Copy, 55, 11, 3, 1), (Save, 58, 11, 4, 1)]
    );
    // Download alone sits at the same right edge.
    let laid = lay(&b, 80, cell, 1.0, plate(60, cell, 1), &[Save]).unwrap();
    assert_eq!(laid.pill, (466, 180, 494, 204));
    assert_eq!(laid.targets.len(), 1);
    assert_eq!(laid.targets[0].button, Save);
}

#[test]
fn the_pill_keeps_clear_of_the_screens_last_column_and_inside_its_band() {
    use Button::{Copy, Save};
    let cell = mac_cell(2);
    // A plate to the picture's very edge, on a card ending at the
    // screen's last column: the picture moves left to end a column short.
    let b = band(3, 20, 60, 0);
    let edge: Px = (0, 0, 960, 400);
    let laid = lay(&b, 80, cell, 2.0, edge, &[Copy, Save]).unwrap();
    let right = i64::from(laid.col) * 16 + i64::from(laid.x_px) + 120;
    assert_eq!(right, 79 * 16);
    assert_eq!(laid.pill.2, 79 * 16 - 4);
    // Too narrow a plate: the pill would start left of it.
    assert!(lay(&b, 80, cell, 2.0, (20, 12, 100, 400), &[Copy, Save]).is_none());
    // Too few rows shown: the picture would pass the band's last row.
    let mut short = band(3, 4, 60, 0);
    short.rows = 1;
    assert!(lay(&short, 80, cell, 2.0, plate(60, cell, 2), &[Copy, Save]).is_none());
    // Entering, its top row off screen, or nothing offered: none.
    let mut entering = band(10, 4, 60, 0);
    entering.step = 3;
    assert!(lay(&entering, 80, cell, 2.0, plate(60, cell, 2), &[Save]).is_none());
    let clipped = band(0, 4, 60, 2);
    assert!(lay(&clipped, 80, cell, 2.0, plate(60, cell, 2), &[Save]).is_none());
    assert!(lay(&band(10, 4, 60, 0), 80, cell, 2.0, plate(60, cell, 2), &[]).is_none());
}

#[test]
fn the_pill_is_one_picture_placed_inside_its_cell_above_the_bubble() {
    let mut layer = Layer::default();
    let b = band(10, 4, 60, 0);
    assert!(layer.want(Some(pill(b, 1))));
    assert!(layer.owes());
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    let text = String::from_utf8_lossy(&out);
    // Cell (54, 10) from 0, 8 and 16 px into it.
    assert!(
        text.starts_with("\x1b[11;55H\x1b_Ga=T,f=32,o=z"),
        "{text:?}"
    );
    assert!(text.contains("s=120,v=56,X=8,Y=16"), "{text:?}");
    assert!(
        text.contains(&format!("z={}", super::super::bubble::Z + 1)),
        "{text:?}"
    );
    assert!(text.contains("C=1"), "the cursor stays: {text:?}");
    assert_eq!(commands(&out), [(true, ID)]);
    assert!(!layer.owes());
    assert_eq!(layer.shown(), Some(&pill(b, 1)));
    // The same frame again writes nothing; the same pill is no change.
    let mut again = Vec::new();
    layer.draw(&[b], &mut again);
    assert_eq!(again, b"");
    assert!(!layer.want(Some(pill(b, 1))));
}

#[test]
fn a_pill_that_changes_look_is_sent_again_over_itself() {
    let mut layer = Layer::default();
    let b = band(10, 4, 60, 0);
    layer.want(Some(pill(b, 1)));
    layer.draw(&[b], &mut Vec::new());
    assert!(layer.want(Some(pill(b, 2))));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    // The one picture again, nothing taken away.
    assert_eq!(commands(&out), [(true, ID)]);
    assert!(String::from_utf8_lossy(&out).contains("\x1b[11;55H"));
}

/// A press shows its button pressed, then its answer replaces that: each
/// look is its own picture of the one pill, sent again over itself.
#[test]
fn a_pressed_look_and_then_its_answer_each_send_the_one_pill_again() {
    let mut layer = Layer::default();
    let b = band(10, 4, 60, 0);
    layer.want(Some(pill(b, 1)));
    layer.draw(&[b], &mut Vec::new());
    for (tag, look) in [(2, "pressed"), (3, "failed")] {
        assert!(layer.want(Some(pill(b, tag))), "{look}");
        let mut out = Vec::new();
        layer.draw(&[b], &mut out);
        assert_eq!(commands(&out), [(true, ID)], "{look}");
    }
}

#[test]
fn the_pill_goes_in_the_write_of_a_frame_that_no_longer_shows_its_band() {
    let b = band(10, 4, 60, 0);
    let moved = band(9, 4, 60, 0);
    let mut entering = b;
    entering.step = 2;
    for frame in [vec![], vec![moved], vec![entering]] {
        let mut layer = Layer::default();
        layer.want(Some(pill(b, 1)));
        layer.draw(&[b], &mut Vec::new());
        let mut out = Vec::new();
        layer.draw(&frame, &mut out);
        assert_eq!(commands(&out), [(false, ID)], "{frame:?}");
        assert!(String::from_utf8_lossy(&out).contains("a=d,d=i,q=2"));
        assert_eq!(layer.shown(), None);
        // And it stays gone, even where the band comes back.
        let mut out = Vec::new();
        layer.draw(&[b], &mut out);
        assert_eq!(out, b"", "{frame:?}");
    }
}

#[test]
fn a_pill_for_a_band_not_shown_never_goes_up() {
    let mut layer = Layer::default();
    let b = band(10, 4, 60, 0);
    layer.want(Some(pill(b, 1)));
    let mut out = Vec::new();
    layer.draw(&[band(11, 4, 60, 0)], &mut out);
    assert_eq!(out, b"");
    assert_eq!(layer.shown(), None);
}

#[test]
fn a_pill_asked_away_goes_and_the_leave_and_a_clear_take_it() {
    let b = band(10, 4, 60, 0);
    let mut layer = Layer::default();
    layer.want(Some(pill(b, 1)));
    layer.draw(&[b], &mut Vec::new());
    assert!(layer.want(None));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(commands(&out), [(false, ID)]);
    assert!(!layer.want(None));

    layer.want(Some(pill(b, 1)));
    layer.draw(&[b], &mut Vec::new());
    let mut out = Vec::new();
    layer.leave(&mut out);
    assert_eq!(commands(&out), [(false, ID)]);
    assert_eq!(layer.shown(), None);

    let mut layer = Layer::default();
    layer.want(Some(pill(b, 1)));
    layer.draw(&[b], &mut Vec::new());
    let mut out = Vec::new();
    layer.cleared(&mut out);
    assert_eq!(commands(&out), [(false, ID)]);
    // Not placed again until asked.
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(out, b"");
    assert!(layer.want(Some(pill(b, 1))));
}

proptest! {
    /// Wherever it is laid, the pill's picture covers only cells of its
    /// band, never the screen's last column, starts inside its anchor
    /// cell, and its pill stands inside the card plate; the targets are
    /// apart, inside the band and under the pill.
    #[test]
    fn the_pill_is_laid_inside_its_band_and_plate(
        (row, col, cols, rows) in (0u16..40, 0u16..60, 1u16..120, 1u16..20),
        screen in 20u16..200,
        (cw, ch) in (5u16..24, 10u16..48),
        scale in prop::sample::select(vec![1.0f32, 1.5, 2.0, 3.0]),
        (left, top, inset) in (0i64..40, 0i64..30, 0i64..40),
        two in any::<bool>(),
    ) {
        let mut b = band(row, col, cols, 0);
        b.rows = rows;
        let width = i64::from(cols) * i64::from(cw);
        let plate: Px = (left, top, width - inset, i64::from(rows) * i64::from(ch));
        let buttons: &[Button] = if two { &[Button::Copy, Button::Save] } else { &[Button::Save] };
        if let Some(laid) = lay(&b, screen, (cw, ch), scale, plate, buttons) {
            let (cw64, ch64) = (i64::from(cw), i64::from(ch));
            prop_assert!(laid.x_px < cw && laid.y_px < ch);
            let x = i64::from(laid.col) * cw64 + i64::from(laid.x_px);
            let y = i64::from(laid.row) * ch64 + i64::from(laid.y_px);
            let (w, h) = (i64::from(laid.geometry.width), i64::from(laid.geometry.height));
            prop_assert!(x >= i64::from(b.col) * cw64);
            prop_assert!(x + w <= i64::from(b.col + b.cols) * cw64);
            prop_assert!(x + w <= i64::from(screen - 1) * cw64);
            prop_assert!(y >= i64::from(b.row) * ch64);
            prop_assert!(y + h <= i64::from(b.row + b.rows) * ch64);
            let origin = (i64::from(b.col) * cw64, i64::from(b.row) * ch64);
            prop_assert!(laid.pill.0 >= origin.0 + plate.0);
            prop_assert!(laid.pill.2 <= origin.0 + plate.2);
            prop_assert!(laid.pill.1 >= origin.1 + plate.1);
            if laid.pill.3 - laid.pill.1 >= ch64 {
                prop_assert_eq!(laid.targets.len(), buttons.len());
            }
            for (i, t) in laid.targets.iter().enumerate() {
                prop_assert_eq!(t.button, buttons[i]);
                prop_assert!(t.cols >= 1 && t.rows >= 1);
                for r in t.row..t.row + t.rows {
                    let (top, bottom) = (i64::from(r) * ch64, i64::from(r + 1) * ch64);
                    let covered = bottom.min(laid.pill.3) - top.max(laid.pill.1);
                    prop_assert!(covered * 2 >= ch64, "row {} covered {}", r, covered);
                }
                prop_assert!(t.col >= b.col && t.col + t.cols <= b.col + b.cols);
                prop_assert!(t.row >= b.row && t.row + t.rows <= b.row + b.rows);
                prop_assert!(i64::from(t.col) * cw64 < laid.pill.2);
                prop_assert!(i64::from(t.col + t.cols) * cw64 > laid.pill.0);
                if let Some(next) = laid.targets.get(i + 1) {
                    prop_assert!(t.col + t.cols <= next.col);
                }
            }
        }
    }

    /// After every write the pill on screen is the one last wanted, over a
    /// band that very frame shows settled; or none.
    #[test]
    fn the_pill_stands_only_over_a_band_the_frame_shows(
        steps in prop::collection::vec((0u8..6, 0u16..3, any::<bool>()), 1..40),
    ) {
        let bands = [band(2, 4, 60, 0), band(5, 10, 64, 0), band(0, 0, 50, 0)];
        let mut layer = Layer::default();
        let mut on_screen: Option<Buttons> = None;
        for (what, which, settled) in steps {
            let mut b = bands[usize::from(which) % bands.len()];
            if !settled {
                b.step = 1;
            }
            match what {
                0 | 1 => {
                    let mut p = pill(bands[usize::from(which) % bands.len()], what);
                    p.band = b;
                    layer.want(Some(p));
                }
                2 => {
                    layer.want(None);
                }
                _ => {
                    let frame: Vec<Band> = bands
                        .iter()
                        .copied()
                        .filter(|x| (u16::from(what) + x.col) % 3 != 0)
                        .collect();
                    let mut out = Vec::new();
                    layer.draw(&frame, &mut out);
                    for (placed, id) in commands(&out) {
                        prop_assert_eq!(id, ID);
                        if placed {
                            prop_assert!(layer.shown().is_some());
                        }
                    }
                    on_screen = layer.shown().cloned();
                    if let Some(s) = &on_screen {
                        prop_assert!(frame.contains(&s.band));
                        prop_assert!(s.band.step >= s.band.steps && s.band.first == 0);
                    }
                }
            }
        }
        let mut out = Vec::new();
        layer.leave(&mut out);
        prop_assert!(layer.shown().is_none());
        if on_screen.is_some() {
            prop_assert_eq!(commands(&out), [(false, ID)]);
        }
    }
}
