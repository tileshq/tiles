//! A card at an asked height (ADR-211, `Align::height`): the plot takes the height,
//! within the limits of its form, and the scene says how it met it. Every
//! fixture is asked for the shortest and the tallest card its form draws,
//! then for heights between them, under them and over them. A card that is
//! asked for no height draws as it always has.

use std::path::PathBuf;

use serde_json::Value;
use tiles_engine::scene::{Anchor, Emphasis, Item, Shape};
use tiles_engine::{Align, Engine, Fit, MAX_BOARD, Options, Scene, Theme};
use tiles_intent::Intent;

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }
}

/// The fixtures in `tests/intents/` and the folders under it, by name.
fn fixtures(folders: &[&str]) -> Vec<(String, Value)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents");
    let mut out = Vec::new();
    for folder in folders {
        let at = dir.join(folder);
        for path in std::fs::read_dir(&at).unwrap().filter_map(Result::ok) {
            let path = path.path();
            if path.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let v = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
            let name = if folder.is_empty() {
                stem
            } else {
                format!("{folder}/{stem}")
            };
            out.push((name, v));
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn asked(height: f32) -> Align {
    Align {
        height: Some(height),
        ..Align::default()
    }
}

fn at(engine: &Engine, intent: &Intent, opts: &Options, height: f32) -> Scene {
    engine
        .scene_aligned(intent, opts, asked(height))
        .unwrap_or_else(|e| panic!("{}: {height} px asked: {e}", intent.form))
}

/// The room between the plot's foot and the card's: what stands under the
/// plot (an axis, a legend, a key) and any empty room under that.
fn under_plot(scene: &Scene) -> f32 {
    scene.card.bottom() - scene.plot.bottom()
}

/// A text item's box as it is set, a little short of its line height and
/// two pixels in from each end, so texts a layout sets close (two lines, the
/// values over a narrow card's columns) do not count as touching.
fn text_box(engine: &Engine, item: &Item) -> Option<(f32, f32, f32, f32)> {
    let Shape::Text {
        text,
        x,
        y,
        style,
        anchor,
    } = &item.shape
    else {
        return None;
    };
    let w = engine.text_width(text, *style);
    let left = match anchor {
        Anchor::Start => *x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    };
    Some((left + 2.0, y - style.size * 0.7, left + w - 2.0, *y))
}

/// How many pairs of texts on the card overlap.
fn text_overlaps(engine: &Engine, scene: &Scene) -> usize {
    let boxes: Vec<_> = scene
        .items
        .iter()
        .filter_map(|i| text_box(engine, i))
        .collect();
    let mut n = 0;
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            if a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3 {
                n += 1;
            }
        }
    }
    n
}

/// Checks one card at one width: its limits, heights between them, and
/// heights past them. Returns how many heights it met, and how much taller
/// than its own height its plot can be drawn.
#[allow(clippy::too_many_lines)] // One card's checks, in the order they are argued.
fn check(
    engine: &Engine,
    name: &str,
    intent: &Intent,
    opts: &Options,
    rng: &mut XorShift,
) -> (u32, f32) {
    let natural = engine.scene(intent, opts).unwrap();
    assert_eq!(natural.fit, None, "{name}: no height was asked");
    let least = at(engine, intent, opts, 1.0);
    let most = at(engine, intent, opts, MAX_BOARD);
    let who = format!("{name} at {} px wide", opts.width);
    assert_eq!(least.fit, Some(Fit::Least), "{who}: 1 px asked");
    assert_eq!(most.fit, Some(Fit::Most), "{who}: {MAX_BOARD} px asked");
    assert!(
        least.height <= natural.height && natural.height <= most.height,
        "{who}: limits {} to {} around {}",
        least.height,
        most.height,
        natural.height
    );

    // The card's own height asked for is the card itself.
    let same = at(engine, intent, opts, natural.height);
    assert_eq!(same.fit, Some(Fit::Met), "{who}: its own height asked");
    assert_eq!(
        Scene { fit: None, ..same },
        natural,
        "{who}: its own height asked"
    );

    // Past the limits the card is the limit's card, and says which.
    for under in [least.height - 1.0, least.height - 17.0, least.height / 2.0] {
        if under < 1.0 {
            continue;
        }
        let s = at(engine, intent, opts, under);
        assert_eq!(s, least, "{who}: {under} px asked, under its least");
    }
    for over in [most.height + 1.0, most.height + 17.0, most.height * 2.0] {
        if over > MAX_BOARD {
            continue;
        }
        let s = at(engine, intent, opts, over);
        assert_eq!(s, most, "{who}: {over} px asked, over its most");
    }

    // Between them the card is the height asked for, its plot grows with
    // it, and the card keeps no more room under the plot than it does at
    // its own height, a few pixels of rounding aside: the plot takes the
    // height, not empty room under it.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Whole card heights.
    let (lo, hi) = (least.height.ceil() as u32, most.height.floor() as u32);
    let mut heights: Vec<u32> = (lo..=hi).step_by(41).collect();
    heights.extend([lo, lo + 1, hi.saturating_sub(1), hi]);
    for _ in 0..8 {
        heights.push(lo + u32::try_from(rng.below((hi - lo + 1) as usize)).unwrap());
    }
    heights.retain(|h| (lo..=hi).contains(h));
    heights.sort_unstable();
    heights.dedup();
    let room = under_plot(&natural);
    let crowded = text_overlaps(engine, &natural);
    let mut plot = 0.0_f32;
    let mut met = 0;
    for h in heights {
        #[allow(clippy::cast_precision_loss)] // A card height.
        let h = h as f32;
        let s = at(engine, intent, opts, h);
        assert_eq!(s.fit, Some(Fit::Met), "{who}: {h} px asked");
        assert!(
            s.height <= h && h - s.height < 1.0,
            "{who}: {h} px asked, {} drawn",
            s.height
        );
        assert!(
            s.plot.height() >= plot - 0.01,
            "{who}: at {h} px the plot is {} tall, shorter than at a shorter card ({plot})",
            s.plot.height()
        );
        plot = s.plot.height();
        let left = under_plot(&s);
        assert!(
            left <= room + ROOM,
            "{who}: at {h} px the card keeps {left} px under its plot, {room} at its own height"
        );
        for item in &s.items {
            let b = item.bounds();
            assert!(
                [b.left, b.top, b.right, b.bottom]
                    .iter()
                    .all(|n| n.is_finite()),
                "{who}: at {h} px a {:?} at {b:?}",
                item.part
            );
            assert!(
                b.bottom <= s.card.bottom() + 0.5,
                "{who}: at {h} px a {:?} at {b:?} is under the card's foot {}",
                item.part,
                s.card.bottom()
            );
        }
        let now = text_overlaps(engine, &s);
        assert!(
            now <= crowded,
            "{who}: at {h} px {now} pairs of texts overlap, {crowded} at its own height"
        );
        met += 1;
    }
    (met, most.plot.height() - natural.plot.height())
}

/// Fewest pixels the plot of a form's fixture can grow by.
const GROWS: f32 = 24.0;

/// Most pixels of room an asked height may add under a plot: the plots of
/// a form that stacks several share whole pixels among them, and a plot's
/// surroundings can change by a few pixels with its height (a tick more,
/// a value's room above), so some heights have no plot that lands on them.
const ROOM: f32 = 8.0;

/// Every form's fixture, the gallery's and the developer cases, in each
/// theme in turn, at four card widths.
#[test]
fn every_form_meets_an_asked_height_within_its_limits_and_is_clamped_outside_them() {
    let engine = Engine::new().expect("the embedded assets should load");
    let themes = Theme::all();
    let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
    let mut forms = std::collections::BTreeSet::new();
    let mut met = 0;
    for (k, (name, v)) in fixtures(&["", "gallery", "developer"]).iter().enumerate() {
        let intent = tiles_intent::parse(&v.to_string()).unwrap_or_else(|e| panic!("{name}: {e}"));
        for width in [360.0, 448.0, 640.0, 960.0] {
            let opts = Options {
                width,
                theme: themes[k % themes.len()],
                ..Options::default()
            };
            if engine.scene(&intent, &opts).is_err() {
                assert!(width < 640.0, "{name} does not draw at {width} px");
                continue;
            }
            let (heights, grows) = check(&engine, name, &intent, &opts, &mut rng);
            met += heights;
            // No form's fixture is at its tallest at its own height: a
            // layout that took no height at all would pass every check
            // above with one height to meet.
            assert!(
                grows >= GROWS,
                "{name} at {width} px wide: its plot grows {grows} px at most"
            );
            forms.insert(intent.form.clone());
        }
    }
    assert_eq!(
        forms.len(),
        engine.forms().len(),
        "a form has no fixture here: {forms:?}"
    );
    assert!(met > 5000, "only {met} heights were met");
}

/// The worst-case fixtures: one row, the most rows, the longest labels.
#[test]
fn a_worst_case_card_meets_an_asked_height_too() {
    let engine = Engine::new().expect("the embedded assets should load");
    let mut rng = XorShift(0x2545_F491_4F6C_DD1D);
    let mut drawn = 0;
    for (name, v) in fixtures(&["worst-case"]) {
        let Ok(intent) = tiles_intent::parse(&v.to_string()) else {
            continue;
        };
        for width in [448.0, 640.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            if engine.scene(&intent, &opts).is_err() {
                continue;
            }
            let _ = check(&engine, &name, &intent, &opts, &mut rng);
            drawn += 1;
        }
    }
    assert!(drawn > 80, "only {drawn} worst-case cards drew");
}

/// A card among others, and a compact scorecard, as a dashboard's row
/// draws them.
#[test]
fn a_card_among_others_meets_an_asked_height() {
    let engine = Engine::new().expect("the embedded assets should load");
    let opts = Options {
        width: 448.0,
        ..Options::default()
    };
    for (name, v) in fixtures(&[""]) {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let form = engine.form(&intent.form).unwrap();
        let align = Align {
            among: true,
            compact: form.is_scorecard(),
            ..Align::default()
        };
        let Ok(natural) = engine.scene_aligned(&intent, &opts, align.clone()) else {
            continue;
        };
        let ask = |height: f32| {
            let align = Align {
                height: Some(height),
                ..align.clone()
            };
            engine.scene_aligned(&intent, &opts, align).unwrap()
        };
        let (least, most) = (ask(1.0), ask(MAX_BOARD));
        assert!(
            least.height <= natural.height && natural.height <= most.height,
            "{name}: limits {} to {} around {}",
            least.height,
            most.height,
            natural.height
        );
        for h in [least.height, natural.height, most.height] {
            let s = ask(h);
            assert_eq!((s.fit, s.height), (Some(Fit::Met), h), "{name}: {h} px");
        }
    }
}

/// A height is rounded up to whole cells as any card's is, and a least
/// height still adds room under a card that is as tall as its form draws.
#[test]
fn an_asked_height_keeps_the_cell_and_least_height_rules() {
    let engine = Engine::new().expect("the embedded assets should load");
    let (_, v) = fixtures(&[""])
        .into_iter()
        .find(|(n, _)| n == "column")
        .unwrap();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let cells = Options {
        cell_height: Some(17.0),
        ..Options::default()
    };
    // 24 rows of 17 px asked: the card is those rows exactly.
    let s = at(&engine, &intent, &cells, 24.0 * 17.0);
    assert_eq!((s.fit, s.height), (Some(Fit::Met), 24.0 * 17.0));
    // A height between two rows is rounded up to the next.
    let s = at(&engine, &intent, &cells, 24.0 * 17.0 - 5.0);
    assert_eq!((s.fit, s.height), (Some(Fit::Met), 24.0 * 17.0));
    // Over its tallest, a least height pads the card as it does today.
    let most = at(&engine, &intent, &Options::default(), MAX_BOARD);
    let padded = engine
        .scene_aligned(
            &intent,
            &Options::default(),
            Align {
                height: Some(MAX_BOARD),
                min_height: most.height + 40.0,
                ..Align::default()
            },
        )
        .unwrap();
    assert_eq!(padded.fit, Some(Fit::Most));
    assert_eq!(padded.height, most.height + 40.0);
    assert_eq!(padded.plot, most.plot);
}

/// A big number's sparkline sits clear under its target bar at its own
/// height, and stays clear of it however short the card is asked to be: a
/// shorter chart must not lift the line, or the ring on its last point,
/// into the bar.
#[test]
fn a_big_numbers_sparkline_stays_under_its_target_bar_at_any_asked_height() {
    let engine = Engine::new().expect("the embedded assets should load");
    let (_, v) = fixtures(&[""])
        .into_iter()
        .find(|(n, _)| n == "big-number")
        .unwrap();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [360.0, 448.0, 640.0, 960.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let natural = engine.scene(&intent, &opts).unwrap();
        let least = at(&engine, &intent, &opts, 1.0);
        assert!(least.height < natural.height, "{width} px: no shorter card");
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Card heights.
        let heights = (least.height as u32)..=(natural.height as u32 + 40);
        for h in heights {
            #[allow(clippy::cast_precision_loss)] // A card height.
            let s = at(&engine, &intent, &opts, h as f32);
            let bar = s
                .items
                .iter()
                .find(|i| i.emphasis == Emphasis::Track && matches!(i.shape, Shape::Rect { .. }))
                .map_or_else(
                    || panic!("{width} px, {h} px asked: no target bar"),
                    Item::bounds,
                );
            let mut tops = Vec::new();
            for item in &s.items {
                match &item.shape {
                    Shape::Line { points, width } => {
                        tops.extend(points.iter().map(|(_, y)| y - width / 2.0));
                    }
                    Shape::Circle { cy, r, .. } => tops.push(cy - r),
                    _ => {}
                }
            }
            assert!(!tops.is_empty(), "{width} px, {h} px asked: no sparkline");
            let top = tops.into_iter().fold(f32::INFINITY, f32::min);
            assert!(
                top >= bar.bottom,
                "{width} px, {h} px asked: the sparkline reaches {top}, over the bar's foot {}",
                bar.bottom
            );
        }
    }
}

/// A line whose note fits beside its named point at the line's own height
/// and at some heights but not at others.
fn noted_line(values: &[i32], named: &str) -> Intent {
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let rows: Vec<Value> = values
        .iter()
        .zip(months)
        .map(|(v, m)| serde_json::json!({ "month": m, "teams": v }))
        .collect();
    let v = serde_json::json!({
        "v": 1,
        "form": "line",
        "title": "Weekly active teams held all year",
        "claim": { "kind": "trend", "tone": "bad" },
        "fields": { "x": "month", "y": "teams" },
        "highlight": [named],
        "note": "Outage",
        "data": { "rows": rows },
    });
    tiles_intent::parse(&v.to_string()).unwrap()
}

/// A card that draws at its own height but whose note does not fit beside
/// its mark at some other is drawn at a height near the one asked for that
/// does draw, with its plot taking that height: not left at its own height
/// as though it drew no shorter, nor at its own plot with the rest of the
/// card empty.
#[test]
fn a_height_a_note_does_not_fit_at_is_passed_over_for_one_it_does() {
    let engine = Engine::new().expect("the embedded assets should load");
    let noted = |s: &Scene| {
        s.items
            .iter()
            .any(|i| matches!(&i.shape, Shape::Text { text, .. } if text == "Outage"))
    };

    // Asked shorter: a small dip shrinks until the note no longer fits
    // above it, well before the plot is half its height.
    let intent = noted_line(
        &[100, 100, 100, 100, 100, 95, 100, 100, 100, 100, 100, 100],
        "Jun",
    );
    let opts = Options {
        width: 640.0,
        ..Options::default()
    };
    let natural = engine.scene(&intent, &opts).unwrap();
    assert!(
        engine
            .scene_aligned(&intent, &opts, asked(natural.height))
            .is_ok()
    );
    let asked_for = natural.height - 130.0;
    let s = at(&engine, &intent, &opts, asked_for);
    assert!(noted(&s), "shorter: the note is not drawn");
    assert_eq!(s.fit, Some(Fit::Least), "shorter: {} px drawn", s.height);
    assert!(
        s.height > asked_for && s.height < natural.height,
        "shorter: {asked_for} px asked, {} px drawn, {} at its own height",
        s.height,
        natural.height
    );
    assert!(
        s.plot.height() < natural.plot.height(),
        "shorter: the plot did not shrink"
    );
    let again = at(&engine, &intent, &opts, s.height);
    assert_eq!(
        (again.fit, again.height),
        (Some(Fit::Met), s.height),
        "shorter: its own height asked"
    );

    // Asked taller: a gentler dip steepens as the plot grows, until the
    // note no longer fits over it.
    let intent = noted_line(&[100, 99, 100], "Feb");
    let opts = Options {
        width: 600.0,
        ..Options::default()
    };
    let natural = engine.scene(&intent, &opts).unwrap();
    let room = under_plot(&natural);
    let asked_for = natural.height + 135.0;
    let s = at(&engine, &intent, &opts, asked_for);
    assert!(noted(&s), "taller: the note is not drawn");
    assert!(
        s.plot.height() > natural.plot.height(),
        "taller: the plot is {} tall, {} at its own height",
        s.plot.height(),
        natural.plot.height()
    );
    assert!(
        under_plot(&s) <= room + ROOM,
        "taller: the card keeps {} px under its plot, {room} at its own height",
        under_plot(&s)
    );
    match s.fit {
        Some(Fit::Met) => assert_eq!(s.height, asked_for, "taller: met"),
        Some(Fit::Most) => assert!(
            s.height < asked_for && s.height > natural.height,
            "taller: {asked_for} px asked, {} px drawn",
            s.height
        ),
        fit => panic!("taller: {fit:?}"),
    }
    let again = at(&engine, &intent, &opts, s.height);
    assert_eq!(
        (again.fit, again.height),
        (Some(Fit::Met), s.height),
        "taller: its own height asked"
    );
}

/// A height that is no height is refused, not drawn.
#[test]
fn a_height_out_of_range_is_refused() {
    let engine = Engine::new().expect("the embedded assets should load");
    let (_, v) = fixtures(&[""])
        .into_iter()
        .find(|(n, _)| n == "column")
        .unwrap();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, MAX_BOARD + 1.0] {
        let said = engine
            .scene_aligned(&intent, &Options::default(), asked(bad))
            .expect_err("a height out of range should be refused")
            .to_string();
        assert!(said.contains("asked height"), "{bad}: {said}");
    }
}

fn mutate(rng: &mut XorShift, intent: &Value) -> Value {
    const NUMBERS: &[f64] = &[0.0, 1.0, -1.0, 0.5, 1e-9, 999.6, 1e9, -1e9, 1e15, 42.0];
    const LABELS: &[&str] = &[
        "",
        "A",
        "Q1",
        "Acme Corporation International Holdings Limited Partnership",
        "日本語のラベル",
        "שלום",
        "2026-12-21",
    ];
    let mut v = intent.clone();
    let Some(rows) = v["data"]["rows"].as_array_mut() else {
        return v;
    };
    for _ in 0..rng.below(4) {
        match rng.below(4) {
            0 if !rows.is_empty() => {
                let at = rng.below(rows.len());
                rows.remove(at);
            }
            1 if !rows.is_empty() => {
                let at = rng.below(rows.len());
                let copy = rows[at].clone();
                rows.push(copy);
            }
            _ => {}
        }
    }
    for row in rows.iter_mut() {
        let Some(cells) = row.as_object_mut() else {
            continue;
        };
        for cell in cells.values_mut() {
            if rng.below(3) != 0 {
                continue;
            }
            *cell = match &*cell {
                Value::Number(_) => serde_json::json!(NUMBERS[rng.below(NUMBERS.len())]),
                Value::String(_) => Value::String(LABELS[rng.below(LABELS.len())].to_string()),
                other => other.clone(),
            };
        }
    }
    v
}

/// Rows mutated at random, at a random width and asked height: a card that
/// draws at its own height draws at any asked one, and what it says of the
/// height is true of it.
#[test]
fn a_mutated_card_that_draws_draws_at_any_asked_height() {
    let engine = Engine::new().expect("the embedded assets should load");
    let themes = Theme::all();
    let mut drawn = 0;
    for (name, fixture) in fixtures(&["", "developer"]) {
        for seed in 1..=24u64 {
            let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            let v = mutate(&mut rng, &fixture);
            #[allow(clippy::cast_precision_loss)] // Card sizes.
            let (width, height) = (
                (280 + 2 * rng.below(341)) as f32,
                (1 + rng.below(2000)) as f32,
            );
            let opts = Options {
                width,
                theme: themes[usize::try_from(seed).unwrap() % themes.len()],
                ..Options::default()
            };
            let Ok(intent) = tiles_intent::parse(&v.to_string()) else {
                continue;
            };
            let Ok(natural) = engine.scene(&intent, &opts) else {
                continue;
            };
            let who = format!("{name} seed {seed}, {width} px wide, {height} px asked");
            let s = engine
                .scene_aligned(&intent, &opts, asked(height))
                .unwrap_or_else(|e| panic!("{who}: {e}"));
            match s.fit {
                Some(Fit::Met) => assert!(
                    s.height <= height && height - s.height < 1.0,
                    "{who}: met at {}",
                    s.height
                ),
                Some(Fit::Least) => assert!(
                    s.height > height && s.height <= natural.height,
                    "{who}: least at {}, its own {}",
                    s.height,
                    natural.height
                ),
                Some(Fit::Most) => assert!(
                    s.height < height && s.height >= natural.height,
                    "{who}: most at {}, its own {}",
                    s.height,
                    natural.height
                ),
                None => panic!("{who}: the scene does not say how it met the height"),
            }
            for item in &s.items {
                let b = item.bounds();
                assert!(
                    [b.left, b.top, b.right, b.bottom]
                        .iter()
                        .all(|n| n.is_finite()),
                    "{who}: a {:?} at {b:?}",
                    item.part
                );
            }
            if seed % 8 == 0 {
                engine.png(&s, 1.0).unwrap_or_else(|e| panic!("{who}: {e}"));
            }
            drawn += 1;
        }
    }
    assert!(drawn > 400, "only {drawn} mutated cards drew");
}
