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

fn shown(button: Button, state: State, col: u16, row: u16) -> Shown {
    Shown {
        button,
        state,
        col,
        row,
        width: 20,
        height: 17,
        zlib: Arc::new(match (button, state) {
            (Button::Copy, State::Ready) => vec![1],
            (Button::Copy, _) => vec![2],
            (Button::Save, State::Ready) => vec![3],
            (Button::Save, _) => vec![4],
        }),
    }
}

/// Both buttons as [`lay`] puts them over `b` on an 80-column screen.
fn both(b: Band, copy: State, save: State) -> Buttons {
    let at = lay(&b, 80, &[Button::Copy, Button::Save]);
    assert_eq!(at.len(), 2, "{b:?}");
    Buttons {
        band: b,
        at: vec![
            shown(Button::Copy, copy, at[0].1, at[0].2),
            shown(Button::Save, save, at[1].1, at[1].2),
        ],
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
fn the_buttons_take_the_cards_top_right_cells_in_the_order_given() {
    use Button::{Copy, Save};
    // A card at column 4, 30 wide, on a screen of 80: it ends at column
    // 34, so Save takes 32-33 and Copy 30-31, in the card's top row.
    let b = band(10, 4, 30, 0);
    assert_eq!(lay(&b, 80, &[Copy, Save]), [(Copy, 30, 10), (Save, 32, 10)]);
    assert_eq!(lay(&b, 80, &[Save]), [(Save, 32, 10)]);
    assert_eq!(lay(&b, 80, &[]), []);
    // Reaching the screen's last column, they stop one short of it: Pi
    // draws its scrollbar there.
    let edge = band(3, 50, 30, 0);
    assert_eq!(
        lay(&edge, 80, &[Copy, Save]),
        [(Copy, 75, 3), (Save, 77, 3)]
    );
    // A card one column short of the edge already keeps clear of it.
    let near = band(3, 49, 30, 0);
    assert_eq!(
        lay(&near, 80, &[Copy, Save]),
        [(Copy, 75, 3), (Save, 77, 3)]
    );
    // Exactly as wide as the buttons; then too narrow for them.
    assert_eq!(
        lay(&band(0, 0, 4, 0), 80, &[Copy, Save]),
        [(Copy, 0, 0), (Save, 2, 0)]
    );
    assert_eq!(lay(&band(0, 0, 3, 0), 80, &[Copy, Save]), []);
    // A card as wide as the screen loses its last column to the rule.
    assert_eq!(lay(&band(0, 0, 4, 0), 4, &[Copy, Save]), []);
    assert_eq!(lay(&band(0, 0, 4, 0), 4, &[Save]), [(Save, 1, 0)]);
}

#[test]
fn no_buttons_on_a_card_entering_or_whose_top_row_is_off_screen() {
    let mut entering = band(10, 4, 30, 0);
    entering.step = 3;
    assert_eq!(lay(&entering, 80, &[Button::Save]), []);
    // Its top row scrolled off: the buttons would sit on another row.
    assert_eq!(lay(&band(0, 4, 30, 2), 80, &[Button::Save]), []);
}

#[test]
fn the_buttons_are_placed_at_their_cells_above_the_bubble() {
    let mut layer = Layer::default();
    let b = band(10, 4, 30, 0);
    assert!(layer.want(Some(both(b, State::Ready, State::Ready))));
    assert!(layer.owes());
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    let text = String::from_utf8_lossy(&out);
    // Copy at screen column 30, row 10, from 0; Save at 32.
    assert!(
        text.starts_with("\x1b[11;31H\x1b_Ga=T,f=32,o=z"),
        "{text:?}"
    );
    assert!(text.contains("\x1b[11;33H\x1b_Ga=T,f=32,o=z"), "{text:?}");
    assert!(text.contains("s=20,v=17"), "{text:?}");
    assert!(
        text.contains(&format!("z={}", super::super::bubble::Z + 1)),
        "{text:?}"
    );
    assert!(text.contains("C=1"), "the cursor stays: {text:?}");
    assert_eq!(commands(&out), [(true, IDS[0]), (true, IDS[1])]);
    assert!(!layer.owes());
    assert_eq!(layer.shown(), Some(&both(b, State::Ready, State::Ready)));
    // The same frame again writes nothing; the same buttons are no change.
    let mut again = Vec::new();
    layer.draw(&[b], &mut again);
    assert_eq!(again, b"");
    assert!(!layer.want(Some(both(b, State::Ready, State::Ready))));
}

#[test]
fn a_button_that_changes_state_is_sent_again_alone() {
    let mut layer = Layer::default();
    let b = band(10, 4, 30, 0);
    layer.want(Some(both(b, State::Ready, State::Ready)));
    layer.draw(&[b], &mut Vec::new());
    assert!(layer.want(Some(both(b, State::Ready, State::Done))));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    // Only Save is sent, over itself: nothing is taken away.
    assert_eq!(commands(&out), [(true, IDS[1])]);
    assert!(String::from_utf8_lossy(&out).contains("\x1b[11;33H"));
}

/// A press shows its button pressed, then its answer replaces that: each
/// change sends that button alone, over itself.
#[test]
fn a_pressed_button_and_then_its_answer_are_each_sent_alone() {
    let mut layer = Layer::default();
    let b = band(10, 4, 30, 0);
    layer.want(Some(both(b, State::Ready, State::Ready)));
    layer.draw(&[b], &mut Vec::new());
    for state in [State::Pressed, State::Failed] {
        assert!(layer.want(Some(both(b, State::Ready, state))), "{state:?}");
        let mut out = Vec::new();
        layer.draw(&[b], &mut out);
        assert_eq!(commands(&out), [(true, IDS[1])], "{state:?}");
    }
    assert_ne!(State::Pressed, State::Ready);
}

#[test]
fn the_buttons_go_in_the_write_of_a_frame_that_no_longer_shows_their_band() {
    let b = band(10, 4, 30, 0);
    let moved = band(9, 4, 30, 0);
    let mut entering = b;
    entering.step = 2;
    for frame in [vec![], vec![moved], vec![entering]] {
        let mut layer = Layer::default();
        layer.want(Some(both(b, State::Ready, State::Ready)));
        layer.draw(&[b], &mut Vec::new());
        let mut out = Vec::new();
        layer.draw(&frame, &mut out);
        assert_eq!(
            commands(&out),
            [(false, IDS[0]), (false, IDS[1])],
            "{frame:?}"
        );
        assert!(String::from_utf8_lossy(&out).contains("a=d,d=i,q=2"));
        assert_eq!(layer.shown(), None);
        // And it stays gone, even where the band comes back.
        let mut out = Vec::new();
        layer.draw(&[b], &mut out);
        assert_eq!(out, b"", "{frame:?}");
    }
}

#[test]
fn buttons_for_a_band_not_shown_never_go_up() {
    let mut layer = Layer::default();
    let b = band(10, 4, 30, 0);
    layer.want(Some(both(b, State::Ready, State::Ready)));
    let mut out = Vec::new();
    layer.draw(&[band(11, 4, 30, 0)], &mut out);
    assert_eq!(out, b"");
    assert_eq!(layer.shown(), None);
}

#[test]
fn buttons_asked_away_go_and_the_leave_and_a_clear_take_them() {
    let b = band(10, 4, 30, 0);
    let mut layer = Layer::default();
    layer.want(Some(both(b, State::Ready, State::Ready)));
    layer.draw(&[b], &mut Vec::new());
    assert!(layer.want(None));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(commands(&out), [(false, IDS[0]), (false, IDS[1])]);
    assert!(!layer.want(None));

    // Fewer buttons: the one no longer wanted goes.
    layer.want(Some(both(b, State::Ready, State::Ready)));
    layer.draw(&[b], &mut Vec::new());
    let at = lay(&b, 80, &[Button::Save]);
    layer.want(Some(Buttons {
        band: b,
        at: vec![shown(Button::Save, State::Ready, at[0].1, at[0].2)],
    }));
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    // Each button keeps its own id: Copy's goes, Download's stands.
    assert_eq!(commands(&out), [(false, IDS[0])]);

    let mut out = Vec::new();
    layer.leave(&mut out);
    assert_eq!(commands(&out), [(false, IDS[1])]);
    assert_eq!(layer.shown(), None);

    let mut layer = Layer::default();
    layer.want(Some(both(b, State::Ready, State::Ready)));
    layer.draw(&[b], &mut Vec::new());
    let mut out = Vec::new();
    layer.cleared(&mut out);
    assert_eq!(commands(&out), [(false, IDS[0]), (false, IDS[1])]);
    // Not placed again until asked.
    let mut out = Vec::new();
    layer.draw(&[b], &mut out);
    assert_eq!(out, b"");
    assert!(layer.want(Some(both(b, State::Ready, State::Ready))));
}

proptest! {
    /// After every write the buttons on screen are those last wanted, over
    /// a band that very frame shows settled, inside its top row and clear
    /// of the screen's last column; or none.
    #[test]
    fn the_buttons_stand_only_over_a_band_the_frame_shows(
        steps in prop::collection::vec((0u8..6, 0u16..4, any::<bool>()), 1..40),
    ) {
        let bands = [band(2, 4, 30, 0), band(5, 40, 39, 0), band(0, 0, 20, 1)];
        let mut layer = Layer::default();
        let mut on_screen: Option<Buttons> = None;
        for (what, which, settled) in steps {
            let mut b = bands[usize::from(which) % bands.len()];
            if !settled {
                b.step = 1;
            }
            match what {
                0 | 1 => {
                    let at = lay(&b, 80, &[Button::Copy, Button::Save]);
                    if at.is_empty() {
                        continue;
                    }
                    let state = if what == 0 { State::Ready } else { State::Done };
                    layer.want(Some(Buttons {
                        band: b,
                        at: at.iter().map(|&(k, c, r)| shown(k, state, c, r)).collect(),
                    }));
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
                        prop_assert!(IDS.contains(&id));
                        if placed {
                            prop_assert!(layer.shown().is_some());
                        }
                    }
                    on_screen = layer.shown().cloned();
                    if let Some(s) = &on_screen {
                        prop_assert!(frame.contains(&s.band));
                        prop_assert!(s.band.step >= s.band.steps && s.band.first == 0);
                        for x in &s.at {
                            prop_assert_eq!(x.row, s.band.row);
                            prop_assert!(x.col >= s.band.col);
                            prop_assert!(x.col + WIDTH <= s.band.col + s.band.cols);
                            prop_assert!(x.col + WIDTH < 80);
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        layer.leave(&mut out);
        prop_assert!(layer.shown().is_none());
        if on_screen.is_some() {
            prop_assert!(commands(&out).iter().all(|(placed, _)| !placed));
        }
    }
}
