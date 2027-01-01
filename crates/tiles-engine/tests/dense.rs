//! A card on a pane's page of several (ADR-221, `Align::dense`): the same
//! card on closer measures. Its padding, its margins, the gap under its
//! header and its rows stand closer and no text is smaller; a scorecard
//! among others writes what its change is against beside the change where
//! its tile has the room; and a plot shortened for the page keeps four rows
//! and ticks to read its scale by. A card that is not dense draws as it
//! always has.

use std::path::PathBuf;

use tiles_engine::scene::{Part, Shape};
use tiles_engine::{Align, DENSE_PLOT, Engine, MIN_PLOT, MIN_TILE, Options, Scene};
use tiles_intent::Intent;

/// Each fixture in `tests/intents/`, by name.
fn fixtures() -> Vec<(String, Intent)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents");
    let mut out = Vec::new();
    for path in std::fs::read_dir(&dir).unwrap().filter_map(Result::ok) {
        let path = path.path();
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let intent = tiles_intent::parse(&text).expect("the fixture should parse");
        out.push((
            path.file_stem().unwrap().to_string_lossy().into_owned(),
            intent,
        ));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn fixture(name: &str) -> Intent {
    fixtures()
        .into_iter()
        .find(|(n, _)| n == name)
        .map(|(_, i)| i)
        .expect("the fixture should exist")
}

/// A card among others, as a pane's page sets it: a scorecard compact.
fn among(engine: &Engine, intent: &Intent, dense: bool) -> Align {
    Align {
        among: true,
        compact: engine.form(&intent.form).unwrap().is_scorecard(),
        dense,
        ..Align::default()
    }
}

/// The sizes of a scene's texts, in hundredths of a pixel.
fn text_sizes(scene: &Scene) -> Vec<u32> {
    let mut sizes: Vec<u32> = scene
        .items
        .iter()
        .filter_map(|i| match &i.shape {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Shape::Text { style, .. } => Some((style.size * 100.0).round() as u32),
            _ => None,
        })
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    sizes
}

/// Whether `dense` writes in the sizes `card` does, or in a larger one
/// where a form sizes a number by the room it has (a donut's centre).
fn no_text_smaller(dense: &Scene, card: &Scene) -> bool {
    let (dense, card) = (text_sizes(dense), text_sizes(card));
    dense.len() == card.len() && dense.iter().zip(&card).all(|(d, c)| d >= c)
}

/// The texts of `part`, each with where it begins.
fn texts(scene: &Scene, part: Part) -> Vec<(String, f32, f32)> {
    scene
        .items
        .iter()
        .filter(|i| i.part == part)
        .filter_map(|i| match &i.shape {
            Shape::Text { text, x, y, .. } => Some((text.clone(), *x, *y)),
            _ => None,
        })
        .collect()
}

// Every form's fixture, at four widths: the dense card draws wherever the
// card does, in the same text sizes, no taller, inside margins and padding
// that are the tokens' closer by one part each, its sides as they were.
#[test]
fn a_dense_card_is_the_same_card_on_closer_measures() {
    let engine = Engine::new().expect("the embedded assets should load");
    let t = &engine.tokens().card;
    let part = |whole: f32, of: f32| (whole * of).round();
    let (top, bottom, pad) = (
        part(t.margin_top, 0.6),
        part(t.margin_bottom, 0.6),
        part(t.padding, 0.55),
    );
    assert!(
        top < t.margin_top && bottom < t.margin_bottom && pad < t.padding,
        "closer than the tokens: {top} {bottom} {pad}"
    );
    let mut closer = 0;
    for (name, intent) in fixtures() {
        for width in [280.0, 312.0, 432.0, 632.0] {
            let opts = Options {
                width,
                cell_height: Some(16.0),
                ..Options::default()
            };
            let Ok(card) = engine.scene_aligned(&intent, &opts, among(&engine, &intent, false))
            else {
                continue;
            };
            let here = format!("{name} at {width}");
            let dense = engine
                .scene_aligned(&intent, &opts, among(&engine, &intent, true))
                .unwrap_or_else(|e| panic!("{here}: the dense card is refused: {e:?}"));
            assert!(no_text_smaller(&dense, &card), "{here}: text sizes");
            assert!(
                dense.height <= card.height + 0.01,
                "{here}: {} px dense, {} px not",
                dense.height,
                card.height
            );
            closer += usize::from(dense.height + 0.5 < card.height);
            assert!(
                (dense.card.top - top).abs() < 0.01
                    && dense.height - dense.card.bottom >= bottom - 0.01
                    && (dense.card.left - card.card.left).abs() < 0.01
                    && (dense.card.right - card.card.right).abs() < 0.01,
                "{here}: the dense card's margins: {:?} in {}",
                dense.card,
                dense.height
            );
            assert!(
                (dense.height / 16.0 - (dense.height / 16.0).round()).abs() < 1e-3,
                "{here}: whole cells, {}",
                dense.height
            );
            let title = |s: &Scene| texts(s, Part::Title)[0].1 - s.card.left;
            assert!(
                (title(&dense) - t.border - pad).abs() < 0.01
                    && (title(&card) - t.border - t.padding).abs() < 0.01,
                "{here}: the title begins on the padding: {} dense, {} not",
                title(&dense),
                title(&card)
            );
        }
    }
    assert!(closer > 100, "{closer} dense cards are shorter");
}

// A dense scorecard among others writes what its change is against beside
// the change from the width `tile_width_beside` names, and under it in a
// narrower tile or where its row says so; nothing it writes begins left of
// its number.
#[test]
fn a_dense_scorecard_writes_what_its_change_is_against_where_it_has_room() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = fixture("big-number");
    let need = engine
        .tile_width_beside(&intent, &Options::default())
        .unwrap();
    assert!(
        need > engine.tile_width(&intent, &Options::default()).unwrap(),
        "beside the change takes more room than under it: {need}"
    );
    let against = |width: f32, under: bool, dense: bool| {
        let opts = Options {
            width,
            ..Options::default()
        };
        let align = Align {
            under,
            ..among(&engine, &intent, dense)
        };
        let scene = engine.scene_aligned(&intent, &opts, align).unwrap();
        let values = texts(&scene, Part::Value);
        let left = values[0].1;
        let vs = values
            .iter()
            .find(|v| v.0.trim_start().starts_with("vs "))
            .expect("the scorecard says what its change is against")
            .clone();
        assert!(
            values.iter().all(|v| v.1 >= left - 0.01),
            "{width}: {values:?}"
        );
        (vs.0.starts_with("vs "), vs.1 - left, scene.height)
    };
    let (mut unders, mut besides) = (0, 0);
    #[allow(clippy::cast_precision_loss)]
    for width in (0..=60).map(|i| MIN_TILE + 4.0 * i as f32) {
        let (under, x, height) = against(width, false, true);
        assert_eq!(under, width < need, "{width} against {need}");
        assert_eq!(under, x.abs() < 0.01, "{width}: it begins at {x}");
        if under {
            unders += 1;
        } else {
            besides += 1;
            // Its row can still set it under the change, on one line more.
            let (forced, x, taller) = against(width, true, true);
            assert!(forced && x.abs() < 0.01 && taller >= height, "{width}");
        }
    }
    assert!(
        unders > 0 && besides > 0,
        "{unders} under, {besides} beside"
    );
    // A card that is not dense keeps the rule it had: under the change in
    // a tile narrower than a card stands alone.
    assert!(against(need.max(200.0), false, false).0);
}

// A plot shortened for a pane's page keeps four rows of 16 px where its
// card is dense and six where it is not, and a dense plot that short still
// has two lines of its scale to read it by.
#[test]
fn a_dense_plot_shortens_to_four_rows_and_keeps_its_scale() {
    let engine = Engine::new().expect("the embedded assets should load");
    let opts = Options {
        width: 432.0,
        ..Options::default()
    };
    let (mut plots, mut scales) = (0, 0);
    for (name, intent) in fixtures() {
        if !engine.form(&intent.form).unwrap().has_plot() {
            continue;
        }
        let shortest = |dense: bool| {
            let align = Align {
                shorter: 1000.0,
                ..among(&engine, &intent, dense)
            };
            engine.scene_aligned(&intent, &opts, align)
        };
        let (Ok(card), Ok(dense)) = (shortest(false), shortest(true)) else {
            continue;
        };
        plots += 1;
        assert!(
            dense.height < card.height,
            "{name}: {} px dense, {} px not",
            dense.height,
            card.height
        );
        assert!(
            dense.plot.height() <= card.plot.height() + 0.01,
            "{name}: the dense plot is the taller"
        );
        assert!(no_text_smaller(&dense, &card), "{name}: text sizes");
        if ["line", "column", "step-line", "area"].contains(&name.as_str()) {
            assert!(
                (dense.plot.height() - DENSE_PLOT).abs() < 0.01
                    && (card.plot.height() - MIN_PLOT).abs() < 0.01,
                "{name}: plots of {} and {} px",
                dense.plot.height(),
                card.plot.height()
            );
        }
        // A card with a scale drawn keeps at least two of its lines.
        let grid = |s: &Scene| s.items.iter().filter(|i| i.part == Part::Grid).count();
        if grid(&card) >= 2 {
            scales += 1;
            assert!(
                grid(&dense) >= 2,
                "{name}: {} lines of its scale",
                grid(&dense)
            );
        }
    }
    assert!(
        plots >= 10 && scales >= 4,
        "{plots} cards with a plot, {scales} with a scale"
    );
}

/// A gallery fixture, as the call sends it.
fn gallery(case: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents/gallery")
        .join(format!("{case}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The knockouts and texts of `scene`'s note, each with where it is set.
fn note(scene: &Scene, text: &str) -> Vec<Shape> {
    scene
        .items
        .iter()
        .filter(|i| i.part == Part::Knockout || i.text() == Some(text))
        .map(|i| i.shape.clone())
        .collect()
}

// A dense card with a note of its own, on its page's measures and on a
// plot shortened for the page, keeps its note where it stands with no
// focus when one of its values is focused: a focus moves nothing
// (ADR-078).
#[test]
fn a_focus_leaves_a_dense_cards_note_where_it_stands() {
    let engine = Engine::new().expect("the embedded assets should load");
    let opts = Options {
        width: 432.0,
        ..Options::default()
    };
    for case in ["dumbbell", "column-highlight"] {
        let v = gallery(case);
        let text = v["note"].as_str().unwrap();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for shorter in [0.0, 32.0] {
            let align = Align {
                shorter,
                ..among(&engine, &intent, true)
            };
            let here = format!("{case}, {shorter} px shorter");
            let before = note(&engine.scene_aligned(&intent, &opts, align).unwrap(), text);
            assert!(before.len() >= 2, "{here}: the note is drawn");
            let x = v["fields"]["x"].as_str().unwrap();
            for row in v["data"]["rows"].as_array().unwrap() {
                let name = row[x].as_str().unwrap();
                let mut focused = intent.clone();
                focused.lead = Some(tiles_intent::Lead {
                    highlight: std::mem::replace(&mut focused.highlight, vec![name.to_string()]),
                    tone: intent.claim.tone,
                });
                focused.claim.tone = tiles_intent::Tone::Good;
                let after = engine.scene_aligned(&focused, &opts, align).unwrap();
                assert_eq!(before, note(&after, text), "{here}: {name} focused");
            }
        }
    }
}

// A dense matrix card laid out on whole cells, as the pane lays it, keeps
// no room under its grid and key for a line's descent (ADR-221): it ends as
// close under them as the same dense card laid out with no cells, within
// the pixel its foot rounds to, on cells of 16 and of 17 px.
#[test]
fn a_dense_matrix_on_whole_cells_keeps_no_room_under_its_chart() {
    let engine = Engine::new().expect("the embedded assets should load");
    let t = &engine.tokens().card;
    let inset = t.border + (t.padding * 0.55).round();
    let under = |s: &Scene| {
        let lowest = s
            .items
            .iter()
            .map(|i| i.bounds().bottom)
            .fold(f32::MIN, f32::max);
        s.card.bottom - inset - lowest
    };
    for name in ["matrix", "matrix-revenue"] {
        let intent = fixture(name);
        let align = among(&engine, &intent, true);
        for width in [280.0, 432.0, 632.0] {
            let at = |cell_height: Option<f32>| {
                let opts = Options {
                    width,
                    cell_height,
                    ..Options::default()
                };
                engine.scene_aligned(&intent, &opts, align).unwrap()
            };
            let own = under(&at(None));
            for cell in [16.0, 17.0] {
                let on = at(Some(cell));
                assert!(
                    (on.height / cell - (on.height / cell).round()).abs() < 1e-3,
                    "{name} at {width} on {cell} px: whole cells, {}",
                    on.height
                );
                assert!(
                    under(&on) < own + 1.0,
                    "{name} at {width} on {cell} px: {} px under its chart, {own} with no cells",
                    under(&on)
                );
            }
        }
    }
}
