use std::collections::BTreeSet;
use std::sync::Arc;

use proptest::prelude::*;

use super::*;
use crate::compose::types::Colour;

fn band(row: u16, first: u16, rows: u16) -> Band {
    Band {
        card: 0x00a1_b2c3,
        row,
        col: 4,
        rows,
        cols: 30,
        first,
        card_rows: 12,
        card_cols: 30,
        step: 9,
        steps: 9,
        surround: Colour::Default,
    }
}

fn piece(col: u16, row: u16) -> Piece {
    Piece {
        col,
        row,
        x_px: 3,
        y_px: 5,
        cols: 2,
        rows: 1,
        width: 12,
        height: 9,
        zlib: Arc::new(vec![1, 2, 3]),
    }
}

fn bubble(serial: u64, band: Band) -> Bubble {
    Bubble {
        serial,
        band,
        pieces: vec![piece(3, 6), piece(10, 2)],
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
fn a_bubble_is_placed_at_its_cards_cells_above_every_card() {
    let mut layer = Layer::default();
    let b = band(10, 0, 12);
    assert!(layer.want(Some(bubble(1, b))));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    let text = String::from_utf8_lossy(&out);
    // Card row 6, column 3: screen row 16, column 7, from 0.
    assert!(text.starts_with("\x1b[17;8H\x1b_Ga=T,f=32,o=z"), "{text}");
    assert!(text.contains("X=3,Y=5,z=1073741824"), "{text}");
    assert!(text.contains("\x1b[13;15H"), "{text}");
    assert_eq!(commands(&out), [(true, 0x004f_ff00), (true, 0x004f_ff02)]);
    assert_eq!(
        layer.told(),
        [Told::Placed {
            serial: 1,
            bytes: out.len()
        }]
    );
    // The same frame again writes nothing.
    let mut again = Vec::new();
    layer.draw(&[b], &mut again);
    assert_eq!(again, b"");
    assert!(
        !layer.want(Some(bubble(1, b))),
        "the same serial is no change"
    );
}

#[test]
fn a_new_bubble_goes_up_before_the_old_one_goes() {
    let mut layer = Layer::default();
    let b = band(10, 0, 12);
    layer.want(Some(bubble(1, b)));
    layer.draw(&[b], &mut Vec::new());
    layer.want(Some(bubble(2, b)));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(
        commands(&out),
        [
            (true, 0x004f_ff04),
            (true, 0x004f_ff06),
            (false, 0x004f_ff00),
            (false, 0x004f_ff02)
        ]
    );
    // And the third takes the first pair again.
    layer.want(Some(bubble(3, b)));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(commands(&out)[0], (true, 0x004f_ff00));
}

#[test]
fn a_bubble_goes_in_the_write_that_moves_its_card() {
    let mut layer = Layer::default();
    let b = band(10, 0, 12);
    layer.want(Some(bubble(1, b)));
    layer.draw(&[b], &mut Vec::new());
    layer.told();
    let epoch = layer.epoch();
    let mut out = Vec::new();
    layer.draw(&[band(9, 0, 12)], &mut out);
    assert_eq!(commands(&out), [(false, 0x004f_ff00), (false, 0x004f_ff02)]);
    assert!(layer.epoch() > epoch, "a late answer is known as late");
    assert_eq!(layer.placed(), None);
    assert!(matches!(layer.told()[0], Told::Gone { serial: 1, .. }));
    // It does not come back when the card does.
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(out, b"");
}

#[test]
fn no_bubble_is_placed_on_a_card_still_entering_or_off_its_shown_rows() {
    let mut layer = Layer::default();
    let entering = Band {
        step: 4,
        ..band(10, 0, 12)
    };
    layer.want(Some(bubble(1, entering)));
    let mut out = Vec::new();
    layer.draw(&[entering], &mut out);
    assert_eq!(out, b"");
    // Clipped at the top: card row 2 is not on screen.
    let clipped = band(0, 3, 9);
    layer.want(Some(bubble(2, clipped)));
    let mut out = Vec::new();
    layer.draw(&[clipped], &mut out);
    assert_eq!(out, b"");
    // Cut at the right: column 10 and its next are past 11 columns.
    let narrow = Band {
        cols: 11,
        ..band(10, 0, 12)
    };
    layer.want(Some(bubble(3, narrow)));
    let mut out = Vec::new();
    layer.draw(&[narrow], &mut out);
    assert_eq!(out, b"");
    assert_eq!(layer.placed(), None);
}

#[test]
fn a_clear_and_a_leave_take_the_bubble_away() {
    let mut layer = Layer::default();
    let b = band(10, 0, 12);
    layer.want(Some(bubble(1, b)));
    layer.draw(&[b], &mut Vec::new());
    let mut out = Vec::new();
    layer.cleared(&mut out);
    assert_eq!(commands(&out), [(false, 0x004f_ff00), (false, 0x004f_ff02)]);
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert!(out.is_empty(), "not placed again unasked");
    layer.want(Some(bubble(2, b)));
    layer.draw(&[b], &mut Vec::new());
    let mut out = Vec::new();
    layer.leave(&mut out);
    assert_eq!(commands(&out).len(), 2);
    assert_eq!(layer.placed(), None);
}

/// One step of the model check: a bubble asked over one of three bands, or
/// asked away, then a frame of some of the bands.
#[derive(Debug, Clone)]
enum Step {
    Want(usize),
    Away,
    Frame(Vec<bool>),
    Clear,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        (0usize..3).prop_map(Step::Want),
        Just(Step::Away),
        proptest::collection::vec(any::<bool>(), 3).prop_map(Step::Frame),
        Just(Step::Clear),
    ]
}

proptest! {
    /// After every write, the pictures standing are one bubble's at most,
    /// and only over a band the frame just written shows as it was drawn
    /// for: never two bubbles, never one on a card that moved.
    #[test]
    fn after_every_write_one_bubble_at_most_stands_and_only_on_its_band(
        steps in proptest::collection::vec(step(), 1..60)
    ) {
        let bands = [band(10, 0, 12), band(2, 0, 6), band(20, 1, 11)];
        let mut layer = Layer::default();
        let mut standing: BTreeSet<u32> = BTreeSet::new();
        let mut asked: Vec<Band> = vec![bands[0]];
        let mut on: Option<Band> = None;
        for s in steps {
            let mut out = Vec::new();
            let shown: Vec<Band> = match s {
                Step::Want(i) => {
                    asked.push(bands[i]);
                    layer.want(Some(bubble(asked.len() as u64 - 1, bands[i])));
                    continue;
                }
                Step::Away => {
                    layer.want(None);
                    continue;
                }
                Step::Clear => {
                    layer.cleared(&mut out);
                    Vec::new()
                }
                Step::Frame(which) => {
                    let shown: Vec<Band> = bands
                        .iter()
                        .zip(&which)
                        .filter(|(_, w)| **w)
                        .map(|(b, _)| *b)
                        .collect();
                    layer.draw(&shown, &mut out);
                    shown
                }
            };
            for (placed, id) in commands(&out) {
                if placed {
                    standing.insert(id);
                } else {
                    standing.remove(&id);
                }
            }
            for t in layer.told() {
                if let Told::Placed { serial, .. } = t {
                    on = usize::try_from(serial).ok().and_then(|i| asked.get(i)).copied();
                }
            }
            prop_assert!(standing.len() <= 2, "two bubbles: {standing:?}");
            let pairs: BTreeSet<u32> = standing.iter().map(|id| (id - 0x004f_ff00) / 4).collect();
            prop_assert!(pairs.len() <= 1, "pieces of two bubbles: {standing:?}");
            prop_assert_eq!(standing.is_empty(), layer.placed().is_none());
            if !standing.is_empty() {
                prop_assert!(
                    on.is_some_and(|b| shown.contains(&b)),
                    "a bubble stands over a band the frame does not show"
                );
            }
        }
    }
}
