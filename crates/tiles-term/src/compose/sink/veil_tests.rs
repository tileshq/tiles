use super::{Veiled, cube};
use crate::compose::facts::Facts;
use crate::compose::fade::{STEPS, eased};
use crate::compose::sink::veil_alphas::{BLEND, Pace, opacity};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};
use std::collections::BTreeMap;

/// The veil's opacity at `step` over the dark pages here.
fn alpha(step: u8) -> u8 {
    opacity(BLEND, Pace::Full, (10, 11, 12), step)
}

const CARD: CardId = 0x0a_0b_0d;

/// Base64's bytes.
fn raw(text: &str) -> Vec<u8> {
    crate::compose::mirror::decode(text.as_bytes()).unwrap()
}

#[derive(Default)]
struct Pictures {
    none: bool,
}

impl Art for Pictures {
    fn png(&mut self, _: CardId, step: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        (!self.none).then(|| vec![step; 30])
    }

    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        (!self.none).then_some((10, 4))
    }
}

fn band(row: u16, step: u8) -> Band {
    Band {
        card: CARD,
        row,
        col: 2,
        rows: 4,
        cols: 10,
        first: 0,
        card_rows: 4,
        card_cols: 10,
        step,
        steps: 15,
        surround: Colour::Rgb(10, 11, 12),
    }
}

/// Row, column, columns, rows, layer.
type Place = (u16, u16, u16, u16, i32);

/// A terminal that keeps what the sink sends: pictures by id, and placements
/// by picture and number.
#[derive(Default)]
struct Term {
    at: (u16, u16),
    /// Opacity, for the veils' raw pictures.
    images: BTreeMap<u32, Option<u8>>,
    placed: BTreeMap<(u32, u32), Place>,
}

impl Term {
    fn read(&mut self, bytes: &[u8]) {
        let text = std::str::from_utf8(bytes).unwrap();
        for part in text.split('\x1b').filter(|p| !p.is_empty() && *p != "\\") {
            if let Some(cup) = part.strip_prefix('[') {
                let (row, col) = cup.strip_suffix('H').unwrap().split_once(';').unwrap();
                self.at = (
                    row.parse::<u16>().unwrap() - 1,
                    col.parse::<u16>().unwrap() - 1,
                );
                continue;
            }
            let body = part.strip_prefix("_G").unwrap();
            let (keys, payload) = body.split_once(';').unwrap_or((body, ""));
            let keys: BTreeMap<&str, &str> =
                keys.split(',').filter_map(|k| k.split_once('=')).collect();
            let n = |k: &str| keys.get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            let z = keys.get("z").map_or(0, |v| v.parse::<i32>().unwrap());
            match keys.get("a").copied() {
                Some("T") => {
                    let veil = keys.get("f") == Some(&"32");
                    self.placed.retain(|(i, _), _| *i != n("i"));
                    self.images.insert(n("i"), veil.then(|| raw(payload)[3]));
                    if !keys.contains_key("U") {
                        self.place(n("i"), n("p"), n("c"), n("r"), z);
                    }
                }
                Some("p") => {
                    assert!(self.images.contains_key(&n("i")), "placed but never sent");
                    // A virtual placement draws nothing by itself.
                    if !keys.contains_key("U") {
                        self.place(n("i"), n("p"), n("c"), n("r"), z);
                    }
                }
                Some("d") if keys["d"] == "i" => {
                    self.placed.remove(&(n("i"), n("p")));
                }
                Some("d") => {
                    self.images.remove(&n("i"));
                    self.placed.retain(|(i, _), _| *i != n("i"));
                }
                other => panic!("{other:?}"),
            }
        }
    }

    fn place(&mut self, image: u32, placement: u32, cols: u32, rows: u32, z: i32) {
        let (row, col) = self.at;
        let size = (u16::try_from(cols).unwrap(), u16::try_from(rows).unwrap());
        self.placed
            .insert((image, placement), (row, col, size.0, size.1, z));
    }

    /// The veils on the screen: row, column, columns, rows, opacity.
    fn veils(&self) -> Vec<(u16, u16, u16, u16, u8)> {
        self.placed
            .iter()
            .filter(|(_, p)| p.4 >= 0)
            .map(|((i, _), p)| (p.0, p.1, p.2, p.3, self.images[i].unwrap()))
            .collect()
    }
}

struct Run {
    sink: Veiled,
    term: Term,
    art: Pictures,
}

impl Run {
    fn new(on: bool) -> Self {
        let facts = Facts {
            colours: [None, Some((1, 2, 3)), None],
            ..Facts::default()
        };
        let mut run = Self {
            sink: Veiled::new(on.then_some(Pace::Full), &facts),
            term: Term::default(),
            art: Pictures::default(),
        };
        let mut out = Vec::new();
        run.sink.prepare(CARD, &mut run.art, &mut out);
        run.term.read(&out);
        run
    }

    fn draw(&mut self, next: &[Band]) -> usize {
        let mut out = Vec::new();
        self.sink.draw(&[], next, &mut self.art, &mut out);
        self.term.read(&out);
        out.len()
    }
}

#[test]
fn the_fade_is_one_veil_over_the_cards_cells_clearer_at_each_step() {
    let mut run = Run::new(true);
    assert_eq!(run.term.images.len(), 1, "the card alone goes up ahead");
    let mut last = 255;
    for step in 1..=STEPS {
        run.draw(&[band(3, step)]);
        let veils = run.term.veils();
        assert_eq!(veils.len(), 1, "step {step}");
        let (row, col, cols, rows, opacity) = veils[0];
        assert_eq!((row, col, cols, rows), (3, 2, 10, 4));
        assert_eq!(opacity, alpha(step));
        assert!(opacity < last, "step {step}");
        last = opacity;
    }
    run.draw(&[band(3, 15)]);
    assert_eq!(run.term.veils(), [], "settled: bare");
    assert_eq!(run.draw(&[band(3, 15)]), 0);
}

#[test]
fn a_step_costs_little_and_the_same_step_nothing() {
    let mut run = Run::new(true);
    let first = run.draw(&[band(3, 1)]);
    assert!(first < 3000, "the reveal's share: {first}");
    for step in 2..=14 {
        let bytes = run.draw(&[band(3, step)]);
        assert!(bytes < 140, "step {step}: {bytes}");
        assert_eq!(run.draw(&[band(3, step)]), 0);
    }
    // The next card on the same page sends no veil again.
    assert_eq!(run.term.images.len(), 1 + usize::from(STEPS));
    run.draw(&[band(3, 15)]);
    run.draw(&[band(9, 1)]);
    assert_eq!(run.term.images.len(), 1 + usize::from(STEPS));
}

#[test]
fn a_card_that_moves_or_clips_takes_its_veil_along_in_the_same_draw() {
    let mut run = Run::new(true);
    run.draw(&[band(8, 2)]);
    // Moved with no step, moved with one, cut by the screen's top.
    for next in [
        band(6, 2),
        band(5, 4),
        Band {
            row: 0,
            rows: 3,
            first: 1,
            ..band(0, 5)
        },
    ] {
        run.draw(&[next]);
        let veils = run.term.veils();
        assert_eq!(veils.len(), 1);
        assert_eq!((veils[0].0, veils[0].3), (next.row, next.rows));
    }
    run.draw(&[]);
    assert_eq!(run.term.veils(), [], "a card that left takes it too");
}

#[test]
fn a_new_veil_goes_up_before_the_old_one_goes() {
    let mut run = Run::new(true);
    run.draw(&[band(3, 1)]);
    let mut out = Vec::new();
    run.sink.draw(&[], &[band(3, 2)], &mut run.art, &mut out);
    let text = String::from_utf8(out).unwrap();
    assert!(text.find("a=p").unwrap() < text.find("a=d").unwrap());
}

#[test]
fn a_late_step_is_skipped_to() {
    let mut run = Run::new(true);
    run.draw(&[band(3, 1)]);
    run.draw(&[band(3, 9)]);
    assert_eq!(run.term.veils()[0].4, alpha(9));
    // The engine's ten frames, 9 the settled one: the same steps, sooner.
    run.draw(&[Band {
        steps: 9,
        ..band(3, 6)
    }]);
    assert_eq!(run.term.veils()[0].4, alpha(6));
}

#[test]
fn the_veils_colour_is_the_cards_own_surround() {
    let mut run = Run::new(true);
    for (n, surround) in [Colour::Default, Colour::Idx(16 + 36), Colour::Rgb(9, 9, 9)]
        .into_iter()
        .enumerate()
    {
        let mut out = Vec::new();
        let next = Band {
            surround,
            ..band(3, 1)
        };
        run.sink.draw(&[], &[next], &mut run.art, &mut out);
        let rgb = [[1, 2, 3], [95, 0, 0], [9, 9, 9]][n];
        let want = crate::b64::encode(&[rgb[0], rgb[1], rgb[2], alpha(1)].repeat(9));
        assert!(
            String::from_utf8(out).unwrap().contains(&want),
            "{surround:?}"
        );
    }
}

#[test]
fn a_page_whose_colour_is_not_known_gets_the_card_and_no_fade() {
    let mut run = Run::new(true);
    run.draw(&[Band {
        surround: Colour::Idx(3),
        ..band(3, 1)
    }]);
    assert_eq!(run.term.veils(), []);
    assert!(run.sink.cells(&band(3, 1), 0).is_some());
}

#[test]
fn a_page_that_keeps_changing_stops_sending_veils() {
    let mut run = Run::new(true);
    for n in 0..40 {
        run.draw(&[Band {
            surround: Colour::Rgb(n, 0, 0),
            ..band(3, 1)
        }]);
        run.draw(&[]);
    }
    assert_eq!(run.term.images.len(), 1 + 8 * usize::from(STEPS));
}

#[test]
fn no_entrance_and_no_picture_draw_no_veil() {
    let mut run = Run::new(false);
    assert_eq!(run.sink.steps(), 0);
    assert!(!run.sink.fades());
    run.draw(&[band(3, 1)]);
    assert_eq!(run.term.veils(), []);
    let mut run = Run::new(true);
    assert_eq!(run.sink.steps(), STEPS);
    assert!(run.sink.fades());
    run.art.none = true;
    run.draw(&[Band {
        card: 0x0b_0b_0d,
        ..band(3, 1)
    }]);
    run.draw(&[Band {
        card: 0x0b_0b_0d,
        ..band(3, 2)
    }]);
    assert_eq!(run.term.veils(), []);
}

#[test]
fn two_copies_fade_once_and_two_cards_each_have_a_veil() {
    let mut run = Run::new(true);
    run.draw(&[band(1, 3), band(9, 3)]);
    assert_eq!(run.term.veils().len(), 1);
    let other = Band {
        card: 0x0b_0b_0d,
        ..band(9, 5)
    };
    run.draw(&[band(1, 3), other]);
    let mut rows: Vec<u16> = run.term.veils().iter().map(|v| v.0).collect();
    rows.sort_unstable();
    assert_eq!(rows, [1, 9]);
}

#[test]
fn a_cleared_screen_and_a_quit_leave_nothing_behind() {
    let mut run = Run::new(true);
    run.draw(&[band(3, 4)]);
    let mut out = Vec::new();
    run.sink.reset(&mut out);
    run.term.read(&out);
    assert_eq!(run.term.veils(), []);
    // The fade goes on from the step it is at.
    run.draw(&[band(5, 6)]);
    assert_eq!(run.term.veils()[0].0, 5);
    let mut out = Vec::new();
    run.sink.leave(&mut out);
    run.term.read(&out);
    assert!(run.term.images.is_empty() && run.term.placed.is_empty());
    let mut out = Vec::new();
    run.sink.leave(&mut out);
    assert_eq!(out, [0; 0], "once");
}

#[test]
fn the_curve_is_the_cards_own() {
    // By Newton's method: 0.7754 and 0.966.
    for (t, want) in [(0.0, 0.0), (0.25, 0.7754), (0.5, 0.966), (1.0, 1.0)] {
        assert!((eased(t) - want).abs() < 0.0005, "{t}: {}", eased(t));
    }
    assert_eq!(cube(232), Some((8, 8, 8)));
    assert_eq!(cube(255), Some((238, 238, 238)));
    assert_eq!(cube(15), None);
    assert_eq!(cube(231), Some((255, 255, 255)));
}

#[test]
fn a_page_that_changes_colour_mid_fade_gets_the_other_veil() {
    let mut run = Run::new(true);
    run.draw(&[band(3, 2)]);
    let surround = Colour::Rgb(200, 200, 200);
    let mut out = Vec::new();
    let next = Band {
        surround,
        ..band(3, 2)
    };
    run.sink.draw(&[], &[next], &mut run.art, &mut out);
    run.term.read(&out);
    assert_eq!(run.term.veils().len(), 1);
    let text = String::from_utf8(out).unwrap();
    let want = crate::b64::encode(
        &[
            200,
            200,
            200,
            opacity(BLEND, Pace::Full, (200, 200, 200), 2),
        ]
        .repeat(9),
    );
    assert!(text.contains(&want));
}

/// The cards' own sink numbers its pictures too: an id of either must never be
/// one of the other's, or a fade would show in a card's cells.
#[test]
fn the_veils_ids_and_the_cards_ids_never_meet() {
    let cards = (
        crate::compose::sink::placeholder::FIRST_IMAGE,
        crate::compose::sink::placeholder::LAST_IMAGE,
    );
    assert!(super::FIRST_IMAGE > cards.1 && cards.0.is_multiple_of(2) && cards.1.is_multiple_of(2));
    let mut run = Run::new(true);
    run.draw(&[band(3, 2)]);
    assert!(
        run.term
            .images
            .keys()
            .all(|id| *id == CARD || *id >= super::FIRST_IMAGE)
    );
    assert!(super::FIRST_IMAGE.is_multiple_of(2) && super::LAST_IMAGE.is_multiple_of(2));
}

/// S3: reduced motion is the same veil, fewer steps, the same curve's end.
#[test]
fn reduced_motion_fades_in_eight_steps_and_moves_nothing() {
    let facts = Facts::default();
    let mut sink = Veiled::new(Some(Pace::Reduced), &facts);
    assert_eq!(sink.steps(), 8);
    assert!(sink.fades());
    let mut art = Pictures::default();
    let mut out = Vec::new();
    sink.prepare(CARD, &mut art, &mut out);
    let mut term = Term::default();
    term.read(&out);
    let mut last = 255;
    for step in 1..=8 {
        let mut out = Vec::new();
        let next = Band {
            steps: 9,
            ..band(3, step)
        };
        sink.draw(&[], &[next], &mut art, &mut out);
        term.read(&out);
        let veil = term.veils();
        assert_eq!(veil.len(), 1);
        let (row, col, cols, rows, opacity) = veil[0];
        assert_eq!((row, col, cols, rows), (3, 2, 10, 4), "nothing moves");
        assert!(opacity < last);
        last = opacity;
    }
    let mut out = Vec::new();
    let done = Band {
        steps: 9,
        ..band(3, 9)
    };
    sink.draw(&[], &[done], &mut art, &mut out);
    term.read(&out);
    assert_eq!(term.veils(), []);
}

/// S5: a dashboard is one picture, so one veil over the whole of it, and the
/// veil is the width of the widest row of its cells.
#[test]
fn a_dashboard_has_one_veil_over_all_its_cards() {
    let mut run = Run::new(true);
    let dash = Band {
        rows: 40,
        cols: 120,
        card_rows: 40,
        card_cols: 120,
        ..band(1, 4)
    };
    run.draw(&[dash]);
    let veils = run.term.veils();
    assert_eq!(veils.len(), 1);
    assert_eq!((veils[0].2, veils[0].3), (120, 40));
}

/// Ghostty plays main's frames as iTerm2 does, each sent ahead as a picture
/// of its own (ADR-030): the veil, a fade alone, is no longer picked.
#[test]
fn ghostty_gets_mains_frames_as_iterm2_does_and_no_veil() {
    use crate::compose::route::Sink;
    use crate::compose::sink::make;
    let ghostty = Facts {
        version: Some("ghostty 1.4.0".to_string()),
        ..Facts::default()
    };
    let at = |frames, facts: &Facts| {
        let sink = make(Sink::PlaceholderSteps, frames, facts);
        (sink.name(), sink.fades(), sink.steps())
    };
    assert_eq!(at(10, &ghostty), ("placeholder-steps", false, 8));
    assert_eq!(at(4, &ghostty), ("placeholder-steps", false, 2));
    assert_eq!(at(0, &ghostty), ("placeholder-steps", false, 0));
    let iterm = Facts {
        version: Some("iTerm2 3.5".to_string()),
        ..Facts::default()
    };
    assert_eq!(at(10, &iterm), at(10, &ghostty));
}

#[test]
fn a_page_that_changes_colour_is_what_the_next_veil_is_made_of() {
    let facts = Facts {
        colours: [None, Some((10, 11, 12)), None],
        ..Facts::default()
    };
    let mut sink = Veiled::new(Some(Pace::Full), &facts);
    assert_eq!(sink.behind(Colour::Default), Some((10, 11, 12)));
    sink.page((250, 250, 250));
    assert_eq!(sink.behind(Colour::Default), Some((250, 250, 250)));
    // A colour the agent painted is its own.
    assert_eq!(sink.behind(Colour::Rgb(1, 2, 3)), Some((1, 2, 3)));
}
