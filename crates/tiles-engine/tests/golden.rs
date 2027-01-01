//! Golden image tests (ADR-006). Each case renders a PNG and compares its
//! pixels with the committed baseline for the tokens the build carries
//! (ADR-037): `tests/golden/` for the house design a build takes from a
//! design pack, `tests/golden-plain/` for the plain theme a build from
//! source seals.
//!
//! A failure writes the actual image and a diff image to `golden-diff/` in
//! Cargo's test scratch directory. `TILES_BLESS=1` rewrites the baselines; use
//! it only for an intended visual change, and show the diff in the PR.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use tiles_engine::{Align, Engine, Fit, Options, Theme};

use skia_safe::{
    AlphaType, Color, ColorType, Data, EncodedImageFormat, Image, ImageInfo, images, surfaces,
};

/// Largest per-channel difference allowed between machines (ADR-006).
const CHANNEL_TOLERANCE: u8 = 1;

struct Pixels {
    width: i32,
    height: i32,
    rgba: Vec<u8>,
}

fn info(width: i32, height: i32) -> ImageInfo {
    ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    )
}

fn decode(png: &[u8]) -> Pixels {
    let image = Image::from_encoded(Data::new_copy(png)).expect("baseline should be a PNG");
    let (width, height) = (image.width(), image.height());
    let row_bytes = usize::try_from(width).expect("width fits usize") * 4;
    let mut rgba = vec![0; row_bytes * usize::try_from(height).expect("height fits usize")];
    assert!(
        image.read_pixels(
            &info(width, height),
            &mut rgba,
            row_bytes,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        ),
        "skia should read the decoded pixels"
    );
    Pixels {
        width,
        height,
        rgba,
    }
}

fn encode(pixels: &Pixels) -> Vec<u8> {
    let row_bytes = usize::try_from(pixels.width).expect("width fits usize") * 4;
    let image = images::raster_from_data(
        &info(pixels.width, pixels.height),
        Data::new_copy(&pixels.rgba),
        row_bytes,
    )
    .expect("skia should wrap the diff pixels");
    image
        .encode(None, EncodedImageFormat::PNG, None)
        .expect("skia should encode the diff")
        .as_bytes()
        .to_vec()
}

/// The baselines for this build's tokens.
fn golden_dir() -> PathBuf {
    let dir = if tiles_engine::SEAL_SOURCE == "assets" {
        "tests/golden-plain"
    } else {
        "tests/golden"
    };
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(dir)
}

fn assert_golden(name: &str, actual_png: &[u8]) {
    let baseline = golden_dir().join(format!("{name}.png"));
    if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(baseline.parent().expect("a baseline has a directory"))
            .expect("the baseline directory should be writable");
        std::fs::write(&baseline, actual_png).expect("baseline should be writable");
        return;
    }
    let expected_png = std::fs::read(&baseline)
        .unwrap_or_else(|e| panic!("no baseline at {}: {e}", baseline.display()));
    compare(name, &expected_png, actual_png);
}

/// Compares an image with its baseline; a difference past the tolerance
/// writes `<name>.actual.png` and `<name>.diff.png` under `golden-diff/` and
/// panics with the worst channel.
fn compare(name: &str, expected_png: &[u8], actual_png: &[u8]) {
    let expected = decode(expected_png);
    let actual = decode(actual_png);
    assert_eq!(
        (actual.width, actual.height),
        (expected.width, expected.height),
        "{name}: size differs from the baseline"
    );
    let diff: Vec<u8> = actual
        .rgba
        .iter()
        .zip(&expected.rgba)
        .map(|(a, e)| a.abs_diff(*e))
        .collect();
    let worst = diff.iter().copied().max().unwrap_or(0);
    if worst > CHANNEL_TOLERANCE {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden-diff");
        // A name may sit in a folder (`worst-case/...`): make that folder too.
        let actual_at = out.join(format!("{name}.actual.png"));
        std::fs::create_dir_all(actual_at.parent().expect("an image has a directory"))
            .expect("diff directory should be writable");
        std::fs::write(actual_at, actual_png).expect("actual image should be writable");
        // Show every differing channel at full strength, keep alpha opaque.
        let visible: Vec<u8> = diff
            .chunks(4)
            .flat_map(|px| {
                let lit = |c: u8| if c > CHANNEL_TOLERANCE { 255 } else { 0 };
                [lit(px[0]), lit(px[1]), lit(px[2]), 255]
            })
            .collect();
        std::fs::write(
            out.join(format!("{name}.diff.png")),
            encode(&Pixels {
                width: actual.width,
                height: actual.height,
                rgba: visible,
            }),
        )
        .expect("diff image should be writable");
        panic!(
            "{name}: a channel differs by {worst} (tolerance {CHANNEL_TOLERANCE}); see {}",
            out.display()
        );
    }
}

/// A baseline in a folder (`worst-case/`, `worst-case-macos/`) that differs
/// is named by its worst channel, with its actual and diff images beside each
/// other under `golden-diff/` in the same folder.
#[test]
fn a_difference_in_a_folder_is_named_with_its_images() {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden-diff");
    let folder = out.join("a-folder-of-the-judge");
    if folder.exists() {
        std::fs::remove_dir_all(&folder).expect("the judge's own folder should be removable");
    }
    let expected = tiles_engine::blank_png(4, 4).expect("skia should draw a 4x4 surface");
    let mut pixels = decode(&expected);
    pixels.rgba[..4].copy_from_slice(&[200, 200, 200, 255]);
    let actual = encode(&pixels);
    let name = "a-folder-of-the-judge/blank";
    let said = std::panic::catch_unwind(|| compare(name, &expected, &actual))
        .expect_err("a differing image should fail");
    let said = said
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| said.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default();
    assert!(
        said.starts_with(&format!("{name}: a channel differs by ")),
        "the failure should name the difference, not: {said}"
    );
    assert!(folder.join("blank.actual.png").is_file(), "no actual image");
    assert!(folder.join("blank.diff.png").is_file(), "no diff image");
}

#[test]
fn blank_card_matches_its_baseline() {
    let png = tiles_engine::blank_png(4, 4).expect("skia should draw a 4x4 surface");
    assert_golden("blank-4x4", &png);
}

/// Every shipped form, in every theme, at scale 1 (ADR-006, ADR-021). The
/// intents are in `tests/intents/`, one per form.
#[test]
fn every_form_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let mut drawn = 0;
    for form in engine.forms() {
        let json = intent_json(&form.name);
        let intent = tiles_intent::parse(&json).unwrap_or_else(|e| panic!("{}: {e}", form.name));
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let scene = engine
                .scene(&intent, &opts)
                .unwrap_or_else(|e| panic!("{}: {e}", form.name));
            let png = engine.png(&scene, 1.0).expect("the card should draw");
            assert_golden(&format!("{}-{}", form.name, theme.name()), &png);
            drawn += 1;
        }
    }
    assert_eq!(drawn, Theme::all().len() * engine.forms().len());
}

/// The 12-month paired bar-line combo fixture at its 120-column width (960 px),
/// in every theme, at scale 1.
#[test]
fn bar_line_combo_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("bar-line-combo"))
        .expect("bar-line-combo fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 960.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("bar-line-combo should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("bar-line-combo-{}", theme.name()), &png);
    }
}

/// A column card of five regions at 329 px, the width a half-width card
/// takes on a 100-column pane with a 7 px cell, where `Netherlands` is
/// wider than its column (ADR-139), in every theme, at scale 1.
#[test]
fn a_column_card_with_a_too_wide_middle_name_matches_its_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let rows: Vec<serde_json::Value> = [
        ("Germany", 6900),
        ("France", 4300),
        ("Netherlands", 3100),
        ("Spain", 2400),
        ("Italy", 1700),
    ]
    .iter()
    .map(|(r, o)| serde_json::json!({"region": r, "orders": o}))
    .collect();
    let json = serde_json::json!({
        "v": 1, "form": "column", "title": "Germany places the most orders",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "region", "y": "orders"}, "data": {"rows": rows},
        "highlight": ["Germany"]
    });
    let intent = tiles_intent::parse(&json.to_string()).expect("the card should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 329.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("the card should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("column-cut-label-{}", theme.name()), &png);
    }
}

/// Six months of six-figure dollar values with a target at 280 px, the
/// narrowest card, where every value is wider than its column (M7), in
/// every theme, at scale 1.
#[test]
fn a_narrow_column_card_of_dollar_values_matches_its_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let rows: Vec<serde_json::Value> = [
        ("Jan", 412_345),
        ("Feb", 420_264),
        ("Mar", 444_021),
        ("Apr", 412_345),
        ("May", 444_021),
        ("Jun", 491_535),
    ]
    .iter()
    .map(|(m, r)| serde_json::json!({"month": m, "revenue": r}))
    .collect();
    let json = serde_json::json!({
        "v": 1, "form": "column", "title": "Monthly revenue", "unit": "usd",
        "claim": {"kind": "change", "tone": "neutral"},
        "fields": {"x": "month", "y": "revenue"}, "data": {"rows": rows},
        "target": {"value": 987_654.32}
    });
    let intent = tiles_intent::parse(&json.to_string()).expect("the card should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 280.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("the card should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("column-dollars-280-{}", theme.name()), &png);
    }
}

/// The gallery bump at 432 px, where its end names take the card's room past
/// the lines' ends (M18), in every theme, at scale 1.
#[test]
fn a_bump_chart_at_432_px_matches_its_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("bump")).expect("bump fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 432.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("the card should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("bump-432-{}", theme.name()), &png);
    }
}

/// The calendar heatmap at 432 px, the narrowest width a card is drawn,
/// where a cell is narrower than its named value, in every theme, at
/// scale 1.
#[test]
fn a_calendar_heatmap_at_432_px_matches_its_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("calendar-heatmap"))
        .expect("calendar-heatmap fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 432.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("calendar-heatmap should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("calendar-heatmap-432-{}", theme.name()), &png);
    }
}

/// The dot-plot fixture at 432 px, a narrow card's width, where its values
/// sit closest together, in every theme, at scale 1.
#[test]
fn a_narrow_dot_plot_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent =
        tiles_intent::parse(&intent_json("dot-plot")).expect("dot-plot fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 432.0,
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("the dot plot should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("dot-plot-432-{}", theme.name()), &png);
    }
}

/// The timeline of work to a release, on dates, with progress and today
/// (ADR-167), in every theme, at scale 1.
#[test]
fn timeline_today_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("timeline-today"))
        .expect("timeline-today fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("timeline-today should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("timeline-today-{}", theme.name()), &png);
    }
}

/// Developer data in every theme, at scale 1 (ADR-164): a log scale, times
/// in ms and sizes in bytes, ISO dates and times under the plot, and a
/// series longer than the plot is wide. The intents are in
/// `tests/intents/developer/`, named `<form>-<case>`.
#[test]
fn developer_data_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/developer");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("the developer cases should be readable")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".json").map(String::from)
        })
        .collect();
    names.sort();
    assert!(names.len() >= 7, "{names:?}");
    for name in &names {
        let json = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
        let mut intent = tiles_intent::parse(&json).unwrap_or_else(|e| panic!("{name}: {e}"));
        engine.mend(&mut intent);
        assert!(intent.notes.is_empty(), "{name}: {:?}", intent.notes);
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let scene = engine
                .scene(&intent, &opts)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let png = engine.png(&scene, 1.0).expect("the card should draw");
            assert_golden(&format!("developer/{name}-{}", theme.name()), &png);
        }
    }
}

/// A card at an asked height (ADR-211): one form of each family, by what
/// the height changes in it, shorter than its form draws it and half as
/// tall again. A plot of a set height without and with a value axis, rows
/// that step, a table's rows, a grid's cells, a scorecard's sparkline, a
/// donut's ring, panels one above another and a flow's nodes. Each is
/// drawn at the share of its own height beside its name, a height its form
/// can meet; a table draws its rows no closer, so it is drawn taller only.
#[test]
fn a_form_of_each_family_matches_its_baselines_at_an_asked_height() {
    let engine = Engine::new().expect("the embedded assets should load");
    let opts = Options::default();
    for (name, short) in [
        ("column", Some(0.75)),
        ("line", Some(0.75)),
        ("bar", Some(0.8)),
        ("table", None),
        ("calendar-heatmap", Some(0.8)),
        ("big-number", Some(0.92)),
        ("donut", Some(0.9)),
        ("small-multiples", Some(0.8)),
        ("flow", Some(0.75)),
    ] {
        let intent =
            tiles_intent::parse(&intent_json(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let own = engine
            .scene(&intent, &opts)
            .unwrap_or_else(|e| panic!("{name}: {e}"))
            .height;
        let heights = [("short", short), ("tall", Some(1.5))];
        for (how, share) in heights {
            let Some(share) = share else {
                continue;
            };
            let height = (own * share).round();
            let align = Align {
                height: Some(height),
                ..Align::default()
            };
            let scene = engine
                .scene_aligned(&intent, &opts, align)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(
                (scene.fit, scene.height),
                (Some(Fit::Met), height),
                "{name}, {how}: {own} px at its own height"
            );
            let png = engine.png(&scene, 1.0).expect("the card should draw");
            assert_golden(&format!("height/{name}-{how}"), &png);
        }
    }
}

/// The target rule and the step line (ADR-165): a step drawing under an
/// area with its peak named, a target over columns two of which miss it,
/// and a target crossed by the named one of three lines, in every theme.
#[test]
fn target_and_step_fixtures_match_their_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    for name in ["step-line", "column-target", "multi-line-target"] {
        let intent =
            tiles_intent::parse(&intent_json(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let scene = engine
                .scene(&intent, &opts)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            let png = engine.png(&scene, 1.0).expect("the card should draw");
            assert_golden(&format!("{name}-{}", theme.name()), &png);
        }
    }
}

/// A scatter sized by a third measure and cut into named quarters, the
/// bubble-quadrant card of ADR-177.
#[test]
fn scatter_bubble_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("scatter-bubble"))
        .expect("scatter-bubble fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("scatter-bubble should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("scatter-bubble-{}", theme.name()), &png);
    }
}

/// A big number under 10,000, written in full (ADR-206): 1,284 customers
/// over twelve months, in every theme, at scale 1.
#[test]
fn a_big_number_under_ten_thousand_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("big-number-count"))
        .expect("big-number-count fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("big-number-count should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("big-number-count-{}", theme.name()), &png);
    }
}

/// The multi-line fixture's card with the series it names left out, as a
/// pane draws a card whose legend hid that series: laid out against the
/// card with every series, the two lines left keep the greys they had
/// beside it (ADR-214). In every theme, at scale 1.
#[test]
fn a_card_without_the_series_it_names_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let all =
        tiles_intent::parse(&intent_json("multi-line")).expect("multi-line fixture should parse");
    let series = all.column("series").expect("multi-line has series");
    let mut left = all.clone();
    left.table
        .rows
        .retain(|r| r[series].label() != "Self-serve");
    left.highlight.clear();
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let scene = engine
            .scene_keeping(&left, &all, &opts, Align::default())
            .expect("the series left should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("multi-line-named-hidden-{}", theme.name()), &png);
    }
}

/// A matrix of twelve months by four regions, every value written, as a
/// chat draws it: 576 px wide, its tile rounded up to whole 17 px cells
/// (C5), in every theme, at scale 1.
#[test]
fn a_matrix_at_whole_cells_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let intent = tiles_intent::parse(&intent_json("matrix-revenue"))
        .expect("matrix-revenue fixture should parse");
    for &theme in Theme::all() {
        let opts = Options {
            width: 576.0,
            theme,
            cell_height: Some(17.0),
        };
        let scene = engine
            .scene(&intent, &opts)
            .expect("matrix-revenue should lay out");
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(&format!("cells/matrix-revenue-{}", theme.name()), &png);
    }
}

/// A dashboard's heading in every theme: its note beside its title, under
/// it, and absent (ADR-086), and with two rows of its bar given back (ADR-138).
#[test]
fn every_heading_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let long = "Payments by region and method, second quarter 2026 (EUR)";
    for (name, width, title, note, give) in [
        (
            "heading",
            856.0,
            "Shop, last 12 months",
            Some("Example data"),
            0.0,
        ),
        (
            "heading-wrapped",
            432.0,
            long,
            Some("Read from the dev build"),
            0.0,
        ),
        ("heading-alone", 432.0, "Shop, last 12 months", None, 0.0),
        (
            "heading-short",
            432.0,
            "Shop, last 12 months",
            Some("Example data"),
            32.0,
        ),
    ] {
        for &theme in Theme::all() {
            let opts = Options {
                width,
                theme,
                cell_height: Some(16.0),
            };
            let scene = engine.short_heading(title, note, give, &opts);
            let png = engine.png(&scene, 1.0).expect("the heading should draw");
            assert_golden(&format!("{name}-{}", theme.name()), &png);
        }
    }
}

/// The pane's heading in every theme (ADR-204): a row of air, the title and
/// the note directly under it; with a value focused, its chip at the right
/// of the title's first line where the title keeps three fifths of the
/// width beside it, and otherwise under the title in the note's place.
#[test]
fn every_pane_heading_matches_its_baselines_in_every_theme() {
    let engine = Engine::new().expect("the embedded assets should load");
    let long = "Payments by region and method, second quarter 2026 (EUR)";
    let chip = tiles_engine::pane::Chip {
        column: "plan",
        value: "Enterprise",
    };
    for (name, width, title, focused) in [
        ("pane-heading", 632.0, "Acme Cloud · Q4 2026", false),
        ("pane-heading-focused", 632.0, "Acme Cloud · Q4 2026", true),
        ("pane-heading-narrow", 320.0, long, false),
        ("pane-heading-narrow-focused", 320.0, long, true),
    ] {
        for &theme in Theme::all() {
            let opts = Options {
                width,
                theme,
                cell_height: Some(16.0),
            };
            let scene = engine.pane_heading(
                title,
                Some("Simulated data, September to December 2026"),
                focused.then_some(chip),
                &opts,
            );
            let png = engine.png(&scene, 1.0).expect("the heading should draw");
            // Over the page colour the pane fills its window with: the
            // heading is text with no box.
            let page = engine.tokens().palette(theme).page();
            let image = Image::from_encoded(Data::new_copy(&png)).expect("a PNG");
            let mut surface = surfaces::raster_n32_premul((image.width(), image.height()))
                .expect("skia should make the page");
            surface
                .canvas()
                .clear(Color::from_rgb(page.r, page.g, page.b))
                .draw_image(&image, (0, 0), None);
            let png = surface
                .image_snapshot()
                .encode(None, EncodedImageFormat::PNG, None)
                .expect("skia should encode the page");
            assert_golden(&format!("{name}-{}", theme.name()), png.as_bytes());
        }
    }
}

/// The worst cases' names, `<form>-<case>`, sorted, after checking every
/// form has a `<form>-worst` case.
fn worst_case_names(engine: &Engine) -> Vec<String> {
    let dir = worst_case_dir();
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .expect("the worst cases should be readable")
        .map(|e| e.expect("a directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for form in engine.forms() {
        assert!(
            names.contains(&format!("{}-worst", form.name)),
            "{}: no worst case in {}",
            form.name,
            dir.display()
        );
    }
    names
}

fn worst_case_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/worst-case")
}

fn worst_case_json(name: &str) -> String {
    std::fs::read_to_string(worst_case_dir().join(format!("{name}.json"))).unwrap()
}

/// The worst cases a form can be sent, drawn for a person to look at
/// (break-ui's catalog): a title past the 44-character wrap, labels in CJK,
/// Arabic, emoji and a ZWJ sequence, a 30-letter word, and values from
/// -1,284 to 12,345,678.9. The intents are in `tests/intents/worst-case/`,
/// named `<form>-<case>`; each draws in the default theme, or is refused
/// with the message [`WORST_REFUSED`] records for it. They draw with Inter
/// alone, as on a machine without the macOS system fonts, so these
/// baselines hold on every machine; the next test draws them with the
/// system fonts (ADR-050).
#[test]
fn every_worst_case_matches_its_baseline_or_its_refusal() {
    let engine = Engine::new()
        .and_then(Engine::inter_only)
        .expect("the embedded assets should load");
    let opts = Options::default();
    let mut failures = Vec::new();
    for name in &worst_case_names(&engine) {
        let drawn = tiles_intent::parse(&worst_case_json(name))
            .map_err(tiles_engine::RenderError::from)
            .and_then(|intent| engine.scene(&intent, &opts));
        let refused = WORST_REFUSED.iter().find(|(n, _)| n == name).map(|r| r.1);
        match (drawn, refused) {
            (Ok(scene), None) => {
                let png = engine.png(&scene, 1.0).expect("the card should draw");
                assert_golden(&format!("worst-case/{name}-{}", opts.theme.name()), &png);
            }
            (Err(e), Some(want)) if e.to_string() == want => {}
            (Err(e), _) => failures.push(format!("{name}: refused: {e}")),
            (Ok(_), Some(_)) => failures.push(format!("{name}: drew, but is recorded as refused")),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The worst cases holding a character Inter lacks (CJK, Arabic, emoji),
/// drawn with the macOS system fonts behind Inter (ADR-050), against
/// `worst-case-macos/`. Those fonts change between macOS releases, so only a
/// machine whose fonts match the ones the baselines were drawn with,
/// recorded in `worst-case-macos/fonts.txt`, checks them. Any other machine,
/// Linux CI among them, says so and checks nothing here; the test above
/// still checks the same cases drawn with Inter alone. A Mac whose fonts
/// differ from the record, the macOS CI runner among them, prints a
/// `SKIPPED` line naming the fonts that differ, which shows even though the
/// test passes, also in the CI job summary, and fails CI's daily run.
#[test]
fn worst_cases_beyond_inter_match_their_macos_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let fonts = engine
        .system_fonts()
        .iter()
        .fold(String::new(), |mut out, f| {
            let _ = writeln!(out, "{} {} {}", f.family, f.weight, f.head);
            out
        });
    let record = golden_dir().join("worst-case-macos/fonts.txt");
    if !fonts.is_empty() && std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(record.parent().expect("a record has a directory"))
            .expect("the baseline directory should be writable");
        std::fs::write(&record, &fonts).expect("the font record should be writable");
    }
    if !macos_baselines_checked_in_this_run(
        &fonts,
        &std::fs::read_to_string(&record).unwrap_or_default(),
        cfg!(target_os = "macos"),
        &|name| std::env::var_os(name),
        &mut std::io::stderr(),
    ) {
        return;
    }
    let opts = Options::default();
    let mut drawn = 0;
    for name in &worst_case_names(&engine) {
        let json = worst_case_json(name);
        if !holds_beyond_inter(&engine, &json) {
            continue;
        }
        let Ok(scene) = tiles_intent::parse(&json)
            .map_err(tiles_engine::RenderError::from)
            .and_then(|intent| engine.scene(&intent, &opts))
        else {
            continue;
        };
        let png = engine.png(&scene, 1.0).expect("the card should draw");
        assert_golden(
            &format!("worst-case-macos/{name}-{}", opts.theme.name()),
            &png,
        );
        drawn += 1;
    }
    assert!(drawn > 0, "no worst case holds a character beyond Inter");
}

/// Whether an intent, `json`, holds a character Inter lacks in any of its
/// strings, keys included, read as the text the intent decodes to, so a
/// character written as a `\u` escape counts as itself. JSON that does not
/// parse holds none: no card draws from it.
fn holds_beyond_inter(engine: &Engine, json: &str) -> bool {
    fn any_text(value: &serde_json::Value, beyond: &dyn Fn(&str) -> bool) -> bool {
        match value {
            serde_json::Value::String(s) => beyond(s),
            serde_json::Value::Array(items) => items.iter().any(|v| any_text(v, beyond)),
            serde_json::Value::Object(map) => {
                map.iter().any(|(k, v)| beyond(k) || any_text(v, beyond))
            }
            _ => false,
        }
    }
    serde_json::from_str(json).is_ok_and(|value| any_text(&value, &|s| engine.beyond_inter(s)))
}

/// A worst case is drawn against `worst-case-macos/` by the text its intent
/// decodes to: Korean or Tamil written as `\u` escapes is beyond Inter, as
/// it is written plain, and Latin is not, escaped or plain.
#[test]
fn worst_cases_are_beyond_inter_by_their_decoded_text() {
    let engine = Engine::new().expect("the embedded assets should load");
    for json in [
        r#"{"title": "\uac15\ub0a8 \uc9c0\uc810"}"#,
        r#"{"title": "\u1100\u1161\u11bc"}"#,
        r#"{"title": "\u0b95\u0bbe"}"#,
        r#"{"data": {"rows": [{"\uc9c0\uc810": 1}]}}"#,
        "{\"title\": \"\u{ac15}\u{b0a8}\"}",
    ] {
        assert!(
            holds_beyond_inter(&engine, json),
            "not beyond Inter: {json}"
        );
    }
    for json in [
        r#"{"title": "Gangnam branch sales", "data": {"rows": [{"sales": 42}]}}"#,
        r#"{"title": "\u0047angnam caf\u00e9"}"#,
        "not json \u{ac15}",
    ] {
        assert!(!holds_beyond_inter(&engine, json), "beyond Inter: {json}");
    }
    assert!(
        holds_beyond_inter(&engine, &worst_case_json("column-korean-letters")),
        "column-korean-letters, its Korean written as escapes, is not beyond Inter"
    );
    assert!(
        holds_beyond_inter(&engine, &worst_case_json("column-mark-chain")),
        "column-mark-chain, its Tamil written as escapes, is not beyond Inter"
    );
    assert!(
        !holds_beyond_inter(&engine, &worst_case_json("column-one-row")),
        "column-one-row, Latin only, is beyond Inter"
    );
}

/// Whether the test checks the macOS baselines in the run it is in, read as
/// CI runs it: the workflow event (`GITHUB_EVENT_NAME`) and the job summary
/// file (`GITHUB_STEP_SUMMARY`) come from `env`, the process's environment
/// in the test. A skip on CI's daily run fails the test, naming the fonts
/// ([`checks_macos_baselines`]).
fn macos_baselines_checked_in_this_run(
    fonts: &str,
    record: &str,
    macos: bool,
    env: &dyn Fn(&str) -> Option<OsString>,
    out: &mut dyn std::io::Write,
) -> bool {
    let event = env("GITHUB_EVENT_NAME").and_then(|v| v.into_string().ok());
    let summary = env("GITHUB_STEP_SUMMARY").map(PathBuf::from);
    checks_macos_baselines(
        fonts,
        record,
        macos,
        event.as_deref(),
        out,
        summary.as_deref(),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// Whether this machine checks the macOS baselines: only when its system
/// fonts, `fonts` (one line each, empty on a machine with none), equal
/// `record`, the text of `worst-case-macos/fonts.txt`. A machine other than
/// a Mac (`macos`) with no system fonts, Linux among them, expects to check
/// nothing, so it says so only where the harness hides it and passes,
/// whatever the `event`. A Mac that loaded none of them, or one whose fonts
/// differ, says so where a run shows it, which fails CI's daily run
/// ([`say_skipped`]).
fn checks_macos_baselines(
    fonts: &str,
    record: &str,
    macos: bool,
    event: Option<&str>,
    out: &mut dyn std::io::Write,
    summary: Option<&Path>,
) -> Result<bool, String> {
    if fonts.is_empty() {
        if !macos {
            eprintln!(
                "no macOS system fonts here: worst cases beyond Inter are checked with Inter alone"
            );
            return Ok(false);
        }
        let mut note = String::from(
            "this Mac loaded none of the system fonts behind Inter: \
             worst cases beyond Inter are checked with Inter alone",
        );
        for line in record.lines() {
            let _ = write!(note, "\n  only in fonts.txt: {line}");
        }
        return say_skipped(&note, event, out, summary).map(|()| false);
    }
    match fonts_differ(record, fonts) {
        None => Ok(true),
        Some(note) => say_skipped(&note, event, out, summary).map(|()| false),
    }
}

/// What a machine whose fonts differ from `worst-case-macos/fonts.txt`
/// (`record`) says, naming each font line only one side has, or `None` when
/// they match.
fn fonts_differ(record: &str, fonts: &str) -> Option<String> {
    if record == fonts {
        return None;
    }
    let mut note = String::from(
        "this machine's system fonts differ from those in worst-case-macos/fonts.txt: \
         worst cases beyond Inter are checked with Inter alone",
    );
    for line in record.lines().filter(|l| !fonts.lines().any(|f| f == *l)) {
        let _ = write!(note, "\n  only in fonts.txt: {line}");
    }
    for line in fonts.lines().filter(|l| !record.lines().any(|r| r == *l)) {
        let _ = write!(note, "\n  only on this machine: {line}");
    }
    Some(note)
}

/// Says that the macOS baselines were skipped, so no run reads the test's
/// `ok` as a check of them: one `SKIPPED` line written to `out`, which the
/// test passes as the process's stderr itself, since the harness hides what
/// `eprintln!` prints in a passing test, and appended to `summary`, the CI
/// job's summary file, so the job's page shows it too. On CI's daily run,
/// whose workflow `event` (`GITHUB_EVENT_NAME`) is `schedule`, the skip is
/// an error naming the fonts that differ: a red daily run sends a failure
/// notice and blocks no merge. Pull requests, pushes and local runs pass.
fn say_skipped(
    note: &str,
    event: Option<&str>,
    out: &mut dyn std::io::Write,
    summary: Option<&Path>,
) -> Result<(), String> {
    let line = format!("SKIPPED worst_cases_beyond_inter_match_their_macos_baselines: {note}\n");
    out.write_all(line.as_bytes())
        .expect("the skip line should be writable");
    if let Some(path) = summary {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("the job summary should be writable");
        std::io::Write::write_all(&mut file, format!("```\n{line}```\n").as_bytes())
            .expect("the job summary should be writable");
    }
    if event == Some("schedule") {
        return Err(format!(
            "the daily run must check the macOS font baselines, but none was compared: {note}"
        ));
    }
    Ok(())
}

/// The note of a machine whose Geeza Pro differs from the record's.
fn differing_fonts_note() -> String {
    fonts_differ(
        "PingFang SC 400 aa\nGeeza Pro 400 bb\n",
        "PingFang SC 400 aa\nGeeza Pro 400 cc\n",
    )
    .expect("differing fonts should be noted")
}

/// A machine whose fonts differ from the record says, past the test
/// harness's capture of a passing test's output and in the CI job summary,
/// that the macOS baselines were skipped, naming the fonts that differ, and
/// a pull request's, a push's or a local run passes.
#[test]
fn macos_baselines_skipped_for_differing_fonts_say_so_where_a_run_shows_it() {
    let note = differing_fonts_note();
    assert!(
        note.contains("only in fonts.txt: Geeza Pro 400 bb")
            && note.contains("only on this machine: Geeza Pro 400 cc")
            && !note.contains("PingFang"),
        "the note does not name just the differing fonts:\n{note}"
    );
    assert_eq!(fonts_differ("a 400 x\n", "a 400 x\n"), None);

    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("macos-skipped-summary.md");
    let _ = std::fs::remove_file(&summary);
    let mut out = Vec::new();
    assert_eq!(
        say_skipped(&note, Some("pull_request"), &mut out, Some(&summary)),
        Ok(())
    );
    let out = String::from_utf8(out).expect("the line is text");
    assert!(
        out.starts_with(
            "SKIPPED worst_cases_beyond_inter_match_their_macos_baselines: this machine's"
        ) && out.contains("Geeza Pro 400 cc"),
        "the run shows no skip line:\n{out}"
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("SKIPPED") && written.contains("Geeza Pro 400 cc"),
        "the job summary says nothing:\n{written}"
    );
    assert_eq!(
        say_skipped(&note, Some("push"), &mut Vec::new(), None),
        Ok(())
    );
    assert_eq!(say_skipped(&note, None, &mut Vec::new(), None), Ok(()));
}

/// CI's daily run fails when the macOS baselines are skipped, naming the
/// fonts that differ, and still says so in the job summary.
#[test]
fn macos_baselines_skipped_for_differing_fonts_fail_the_daily_run() {
    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("macos-skipped-daily.md");
    let _ = std::fs::remove_file(&summary);
    let failure = say_skipped(
        &differing_fonts_note(),
        Some("schedule"),
        &mut Vec::new(),
        Some(&summary),
    )
    .expect_err("the daily run should fail");
    assert!(
        failure.contains("Geeza Pro 400 bb") && failure.contains("Geeza Pro 400 cc"),
        "the failure does not name the differing fonts:\n{failure}"
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("SKIPPED") && written.contains("Geeza Pro 400 cc"),
        "the job summary says nothing:\n{written}"
    );
}

/// A machine other than a Mac with no system fonts, Linux CI among them,
/// checks no macOS baseline and, even on CI's daily run, passes without a
/// `SKIPPED` line or a job summary block: ADR-050 never checks them there,
/// so nothing was skipped. A machine whose fonts match the record checks
/// them, quietly.
#[test]
fn macos_baselines_go_quietly_unchecked_where_there_are_no_system_fonts() {
    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-system-fonts-summary.md");
    let _ = std::fs::remove_file(&summary);
    let mut out = Vec::new();
    assert_eq!(
        checks_macos_baselines(
            "",
            "PingFang SC 400 aa\n",
            false,
            Some("schedule"),
            &mut out,
            Some(&summary)
        ),
        Ok(false)
    );
    assert!(
        out.is_empty(),
        "a machine with no system fonts says: {}",
        String::from_utf8_lossy(&out)
    );
    assert!(
        !summary.exists(),
        "a machine with no system fonts writes to the job summary"
    );

    let mut out = Vec::new();
    assert_eq!(
        checks_macos_baselines(
            "PingFang SC 400 aa\n",
            "PingFang SC 400 aa\n",
            true,
            Some("schedule"),
            &mut out,
            Some(&summary)
        ),
        Ok(true)
    );
    assert!(out.is_empty() && !summary.exists());
}

/// A Mac whose font manager loaded none of the system fonts behind Inter
/// checks no macOS baseline, so, unlike Linux, it says so where a run shows
/// it, naming the record's fonts, and fails CI's daily run, also with no
/// `fonts.txt` to compare. A pull request's run passes.
#[test]
fn a_mac_that_loads_no_system_fonts_fails_the_daily_run() {
    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mac-no-fonts-summary.md");
    let _ = std::fs::remove_file(&summary);
    let mut out = Vec::new();
    let failure = checks_macos_baselines(
        "",
        "PingFang SC 400 aa\n",
        true,
        Some("schedule"),
        &mut out,
        Some(&summary),
    )
    .expect_err("the daily run should fail");
    assert!(
        failure.contains("none of the system fonts")
            && failure.contains("only in fonts.txt: PingFang SC 400 aa"),
        "the failure does not say no font loaded:\n{failure}"
    );
    let out = String::from_utf8(out).expect("the line is text");
    assert!(
        out.starts_with("SKIPPED worst_cases_beyond_inter_match_their_macos_baselines: this Mac"),
        "the run shows no skip line:\n{out}"
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("SKIPPED") && written.contains("PingFang SC 400 aa"),
        "the job summary says nothing:\n{written}"
    );
    assert!(
        checks_macos_baselines("", "", true, Some("schedule"), &mut Vec::new(), None).is_err(),
        "a Mac with no fonts and no fonts.txt passes the daily run"
    );
    let mut out = Vec::new();
    assert_eq!(
        checks_macos_baselines(
            "",
            "PingFang SC 400 aa\n",
            true,
            Some("pull_request"),
            &mut out,
            None
        ),
        Ok(false)
    );
    assert!(!out.is_empty(), "a pull request's run shows no skip line");
}

/// The test reads CI's daily run from the workflow event in its
/// environment, `GITHUB_EVENT_NAME`, and a skip on it fails the test,
/// naming the fonts that differ, with the skip in the job summary file its
/// environment names, `GITHUB_STEP_SUMMARY`. The same skip on a pull
/// request's run, or with no event, passes and checks nothing.
#[test]
fn macos_baselines_skipped_fail_the_test_on_the_daily_run_its_environment_names() {
    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("macos-skipped-daily-env.md");
    let _ = std::fs::remove_file(&summary);
    let daily = |name: &str| match name {
        "GITHUB_EVENT_NAME" => Some(OsString::from("schedule")),
        "GITHUB_STEP_SUMMARY" => Some(summary.clone().into_os_string()),
        _ => None,
    };
    let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        macos_baselines_checked_in_this_run(
            "PingFang SC 400 cc\n",
            "PingFang SC 400 aa\n",
            true,
            &daily,
            &mut Vec::new(),
        )
    }))
    .expect_err("the daily run should fail the test");
    let failure = failure
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        failure.starts_with("the daily run must check the macOS font baselines")
            && failure.contains("PingFang SC 400 aa")
            && failure.contains("PingFang SC 400 cc"),
        "the failure does not name the differing fonts:\n{failure}"
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("SKIPPED") && written.contains("PingFang SC 400 cc"),
        "the job summary the environment names says nothing:\n{written}"
    );

    for event in [Some("pull_request"), None] {
        let env = |name: &str| {
            event
                .filter(|_| name == "GITHUB_EVENT_NAME")
                .map(OsString::from)
        };
        assert!(
            !macos_baselines_checked_in_this_run(
                "PingFang SC 400 cc\n",
                "PingFang SC 400 aa\n",
                true,
                &env,
                &mut Vec::new(),
            ),
            "a skip checks the baselines on {event:?}"
        );
    }
}

/// Every form refuses a worst case sent with no rows.
#[test]
fn every_worst_case_with_no_rows_is_refused() {
    for entry in std::fs::read_dir(worst_case_dir()).unwrap() {
        let path = entry.unwrap().path();
        let mut v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        v["data"]["rows"] = serde_json::json!([]);
        let e = tiles_intent::parse(&v.to_string()).expect_err("no rows should be refused");
        assert_eq!(e.to_string(), NO_ROWS, "{}", path.display());
    }
}

/// The refusal an intent with no rows gets.
const NO_ROWS: &str = "data.rows: is empty; send at least one row";

/// The worst cases a form refuses today, with the refusal each gets.
const WORST_REFUSED: &[(&str, &str)] = &[
    (
        "donut-one-row",
        "data.rows: donut needs at least two parts in x with a y number; add a row for each \
         other part, or use big-number for one value",
    ),
    (
        "donut-six-parts",
        "data.rows: 6 parts is more than donut draws (5); keep the 4 largest and group the \
         rest as Other",
    ),
    (
        "band-line-one-row",
        "data.rows: band-line needs at least two periods in x; add rows for a second period, \
         or use range-bands for one period",
    ),
    (
        "bump-one-row",
        "data.rows: bump needs at least two periods in x with a y number; add rows for a \
         second period, or use bar to compare one period",
    ),
    (
        "small-multiples-one-row",
        "data.rows: small-multiples needs at least two periods in x with a y number; add rows \
         for a second period, or use bar to compare one period",
    ),
    (
        "slope-one-row",
        "data.rows: slope needs at least two periods in x; add rows for a second period",
    ),
    (
        "stacked-100-bar-negative",
        "data.rows: stacked-100-bar needs values of zero or more; use grouped-bar for signed \
         values",
    ),
    (
        "stacked-bar-negative",
        "data.rows: stacked-bar needs values of zero or more; use grouped-bar for signed \
         values",
    ),
];

/// The CLI's default: scale 2, crisp enough for a public post, in the
/// default theme.
#[test]
fn column_at_scale_two_matches_its_baseline() {
    let engine = Engine::new().unwrap();
    let png = engine
        .render_json(&intent_json("column"), &Options::default(), 2.0)
        .unwrap();
    assert_golden(&format!("column-{}@2x", Theme::default().name()), &png);
}

/// The same intent draws the same bytes every time (ADR-002).
#[test]
fn rendering_is_deterministic() {
    let engine = Engine::new().unwrap();
    let json = intent_json("multi-line");
    let a = engine.render_json(&json, &Options::default(), 2.0).unwrap();
    let b = Engine::new()
        .unwrap()
        .render_json(&json, &Options::default(), 2.0)
        .unwrap();
    assert!(a == b, "two renders of one intent differ");
}

fn intent_json(form: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{form}.json"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("no intent at {}: {e}", path.display()))
}
