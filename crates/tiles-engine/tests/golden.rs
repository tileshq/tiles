//! Golden image tests (ADR-006). Each case renders a PNG and compares its
//! pixels with the committed baseline for the tokens the build carries
//! (ADR-037): `tests/golden/` for the house design a build takes from a
//! design pack, `tests/golden-plain/` for the plain theme a build from
//! source seals.
//!
//! A failure writes the actual image and a diff image to `golden-diff/` in
//! Cargo's test scratch directory. `TILES_BLESS=1` rewrites the baselines; use
//! it only for an intended visual change, and show the diff in the PR.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use tiles_engine::{Engine, Options, Theme};

use skia_safe::{AlphaType, ColorType, Data, EncodedImageFormat, Image, ImageInfo, images};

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
/// Linux CI and the macOS CI runner among them, says so and checks nothing
/// here; the test above still checks the same cases drawn with Inter alone.
/// On a Mac that skips, the note also goes to the GitHub Actions job summary,
/// naming the fonts that differ, and CI's daily run fails, so CI cannot pass
/// these baselines unseen.
#[test]
fn worst_cases_beyond_inter_match_their_macos_baselines() {
    let engine = Engine::new().expect("the embedded assets should load");
    let event = std::env::var("GITHUB_EVENT_NAME").ok();
    let summary = std::env::var_os("GITHUB_STEP_SUMMARY").map(PathBuf::from);
    if engine.system_fonts().is_empty() {
        let note =
            "no macOS system fonts here: worst cases beyond Inter are checked with Inter alone";
        if cfg!(target_os = "macos") {
            say_unchecked(note, event.as_deref(), summary.as_deref())
                .unwrap_or_else(|e| panic!("{e}"));
        } else {
            eprintln!("{note}");
        }
        return;
    }
    let fonts = engine
        .system_fonts()
        .iter()
        .fold(String::new(), |mut out, f| {
            let _ = writeln!(out, "{} {} {}", f.family, f.weight, f.head);
            out
        });
    let record = golden_dir().join("worst-case-macos/fonts.txt");
    if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(record.parent().expect("a record has a directory"))
            .expect("the baseline directory should be writable");
        std::fs::write(&record, &fonts).expect("the font record should be writable");
    } else if let Some(note) = fonts_differ(
        &Path::new("crates/tiles-engine")
            .join(
                record
                    .strip_prefix(env!("CARGO_MANIFEST_DIR"))
                    .expect("the record is in the crate"),
            )
            .display()
            .to_string(),
        &std::fs::read_to_string(&record).unwrap_or_default(),
        &fonts,
    ) {
        say_unchecked(&note, event.as_deref(), summary.as_deref())
            .unwrap_or_else(|e| panic!("{e}"));
        return;
    }
    let opts = Options::default();
    let mut drawn = 0;
    for name in &worst_case_names(&engine) {
        let json = worst_case_json(name);
        if !engine.beyond_inter(&json) {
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

/// What a machine whose fonts differ from the record at `record_path` says,
/// naming each font line only one side has, or `None` when they match.
fn fonts_differ(record_path: &str, record: &str, fonts: &str) -> Option<String> {
    if record == fonts {
        return None;
    }
    let mut note = format!(
        "This machine's system fonts differ from those in `{record_path}`, so no image in \
         `worst-case-macos/` was compared: the worst cases beyond Inter were checked with \
         Inter alone. Only a Mac whose fonts match the record checks those baselines.\n\n"
    );
    for line in record.lines().filter(|l| !fonts.lines().any(|f| f == *l)) {
        let _ = writeln!(note, "- only in the record: `{line}`");
    }
    for line in fonts.lines().filter(|l| !record.lines().any(|r| r == *l)) {
        let _ = writeln!(note, "- only on this machine: `{line}`");
    }
    Some(note)
}

/// Says the macOS baselines went unchecked: on stderr, which a passing test
/// hides, and appended to `summary`, a GitHub Actions job's summary file
/// (`GITHUB_STEP_SUMMARY`), so a job that compared none of them says so on
/// its page. On CI's daily run, whose workflow `event` (`GITHUB_EVENT_NAME`)
/// is `schedule`, it is an error: a red daily run sends a failure notice and
/// blocks no merge. Pull requests and pushes pass with the note.
fn say_unchecked(note: &str, event: Option<&str>, summary: Option<&Path>) -> Result<(), String> {
    eprintln!("{note}");
    if let Some(path) = summary {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("the job summary should be writable");
        writeln!(file, "### macOS font baselines not checked\n\n{note}")
            .expect("the job summary should be writable");
    }
    if event == Some("schedule") {
        return Err(format!(
            "the daily run must check the macOS font baselines, but none was compared:\n{note}"
        ));
    }
    Ok(())
}

/// The fonts a machine differing from the record has and lacks, as
/// [`fonts_differ`] notes them.
fn differing_fonts_note() -> String {
    fonts_differ(
        "fonts.txt",
        "PingFang SC 400 aa\nGeeza Pro 400 bb\n",
        "PingFang SC 400 aa\nGeeza Pro 400 cc\n",
    )
    .expect("differing fonts should be noted")
}

/// A fresh job summary file for the test `name`.
fn empty_summary(name: &str) -> PathBuf {
    let summary = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.md"));
    let _ = std::fs::remove_file(&summary);
    summary
}

/// A machine whose fonts differ from the record names the fonts that differ
/// in the job summary, since a passing test's output is never shown, and a
/// pull request's run still passes so the merge is not blocked.
#[test]
fn macos_baselines_left_unchecked_are_named_in_the_job_summary() {
    let summary = empty_summary("unchecked-summary-pull-request");
    assert_eq!(
        say_unchecked(
            &differing_fonts_note(),
            Some("pull_request"),
            Some(&summary)
        ),
        Ok(())
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("macOS font baselines not checked"),
        "the job summary says nothing:\n{written}"
    );
    assert!(
        written.contains("Geeza Pro 400 bb") && written.contains("Geeza Pro 400 cc"),
        "the job summary does not name the differing fonts:\n{written}"
    );
    assert!(
        !written.contains("PingFang"),
        "the job summary names a font that matches:\n{written}"
    );
    assert_eq!(fonts_differ("fonts.txt", "a 400 x\n", "a 400 x\n"), None);
}

/// CI's daily run fails when the macOS baselines go unchecked, naming the
/// fonts that differ, and still says so in the job summary.
#[test]
fn macos_baselines_left_unchecked_fail_the_daily_run() {
    let summary = empty_summary("unchecked-summary-schedule");
    let failure = say_unchecked(&differing_fonts_note(), Some("schedule"), Some(&summary))
        .expect_err("the daily run should fail");
    assert!(
        failure.contains("Geeza Pro 400 bb") && failure.contains("Geeza Pro 400 cc"),
        "the failure does not name the differing fonts:\n{failure}"
    );
    let written = std::fs::read_to_string(&summary).unwrap_or_default();
    assert!(
        written.contains("Geeza Pro 400 cc"),
        "the job summary says nothing:\n{written}"
    );
}

/// A push to main and a run outside CI pass with the note, so neither a
/// merge nor a local run is blocked by fonts no one pinned.
#[test]
fn macos_baselines_left_unchecked_pass_a_push_and_a_local_run() {
    let summary = empty_summary("unchecked-summary-push");
    assert_eq!(
        say_unchecked(&differing_fonts_note(), Some("push"), Some(&summary)),
        Ok(())
    );
    assert_eq!(say_unchecked(&differing_fonts_note(), None, None), Ok(()));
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
