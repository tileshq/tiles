//! Developer data on the scene (ADR-164): a log scale on line, multi-line
//! and scatter, times and sizes as units, ISO dates and times under the
//! plot, and a series longer than the plot is wide, thinned to its pixels.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde_json::{Value, json};
use tiles_engine::scene::{Anchor, Part, Shape};
use tiles_engine::{Engine, Options, Scene};

fn engine() -> Engine {
    Engine::new().expect("the embedded assets should load")
}

fn case(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents/developer")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn scene_of(v: &Value) -> Result<Scene, String> {
    let intent = tiles_intent::parse(&v.to_string()).map_err(|e| e.to_string())?;
    engine()
        .scene(&intent, &Options::default())
        .map_err(|e| e.to_string())
}

/// The scene `v` draws on the MCP route, after [`Engine::mend`], which
/// keeps a highlight only where the title names it: every highlight sent
/// is kept and no note says one was left out.
fn mended(v: &Value) -> Scene {
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    let sent = intent.highlight.clone();
    assert_ne!(sent.len(), 0);
    engine().mend(&mut intent);
    assert_eq!(intent.highlight, sent, "{:?}", intent.notes);
    assert!(
        intent.notes.iter().all(|n| !n.contains("highlight")),
        "{:?}",
        intent.notes
    );
    engine().scene(&intent, &Options::default()).unwrap()
}

/// The `column` of the rows a scene's highlighted marks draw.
fn highlighted_rows(scene: &Scene, v: &Value, column: &str) -> BTreeSet<String> {
    scene
        .marks()
        .filter(|m| m.highlighted)
        .filter_map(|m| m.datum)
        .map(|row| match &v["data"]["rows"][row][column] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .collect()
}

fn texts(scene: &Scene, part: Part) -> Vec<String> {
    scene
        .part(part)
        .filter_map(|i| i.text().map(String::from))
        .collect()
}

/// The y of the gridline whose tick reads `label`.
fn tick_y(scene: &Scene, label: &str) -> f32 {
    let text = scene
        .part(Part::AxisLabel)
        .find(|i| i.text() == Some(label))
        .unwrap_or_else(|| panic!("no tick {label}: {:?}", texts(scene, Part::AxisLabel)));
    let Shape::Text { y: baseline, .. } = text.shape else {
        unreachable!()
    };
    scene
        .part(Part::Grid)
        .filter_map(|g| match &g.shape {
            Shape::Line { points, .. } => Some(points[0].1),
            _ => None,
        })
        .min_by(|a, b| (a - baseline).abs().total_cmp(&(b - baseline).abs()))
        .expect("a gridline")
}

/// The points of the marks drawn as lines.
fn lines(scene: &Scene) -> Vec<&Vec<(f32, f32)>> {
    scene
        .marks()
        .filter_map(|m| match &m.shape {
            Shape::Line { points, .. } => Some(points),
            _ => None,
        })
        .collect()
}

#[test]
fn a_log_scale_ticks_its_powers_of_ten_and_says_so() {
    let scene = scene_of(&case("multi-line-log-loss")).unwrap();
    let ticks = texts(&scene, Part::AxisLabel);
    for power in ["0.01", "0.1", "1", "10"] {
        assert!(ticks.contains(&power.to_string()), "{ticks:?}");
    }
    assert!(
        ticks.contains(&"Epoch \u{b7} loss on a log scale".to_string()),
        "{ticks:?}"
    );
    // The powers sit evenly apart, a tenfold step down each time.
    let ys: Vec<f32> = ["10", "1", "0.1", "0.01"]
        .iter()
        .map(|t| tick_y(&scene, t))
        .collect();
    let gaps: Vec<f32> = ys.windows(2).map(|p| p[1] - p[0]).collect();
    assert!(
        gaps.iter().all(|g| (g - gaps[0]).abs() < 0.01 && *g > 0.0),
        "{ys:?}"
    );
    // The late gap the even scale flattens: at epoch 200 the lines sit a
    // tenfold apart, a whole step between powers.
    let ends: Vec<f32> = lines(&scene).iter().map(|l| l.last().unwrap().1).collect();
    assert_eq!(ends.len(), 2);
    assert!(
        (ends[0] - ends[1]).abs() > gaps[0] * 0.9,
        "{ends:?} {gaps:?}"
    );
    // Mended, the title's validation loss keeps the accent: its line ends
    // the higher of the two.
    let scene = mended(&case("multi-line-log-loss"));
    let named: Vec<f32> = scene
        .marks()
        .filter_map(|m| match &m.shape {
            Shape::Line { points, .. } if m.highlighted => Some(points.last().unwrap().1),
            _ => None,
        })
        .collect();
    let top = ends.iter().copied().fold(f32::INFINITY, f32::min);
    assert_eq!(named, [top]);
}

#[test]
fn a_log_scale_places_each_value_at_its_power() {
    let rows: Vec<Value> = [1.0, 10.0, 100.0, 1000.0]
        .iter()
        .enumerate()
        .map(|(i, v)| json!({"run": format!("R{i}"), "ms": v}))
        .collect();
    let v = json!({"v":1,"form":"line","title":"Build time grew a thousandfold",
        "claim":{"kind":"trend","tone":"bad"},"fields":{"x":"run","y":"ms"},
        "unit":"ms","scale":"log","data":{"rows":rows}});
    let scene = scene_of(&v).unwrap();
    let line = lines(&scene)[0].clone();
    for (point, tick) in line.iter().zip(["1 ms", "10 ms", "100 ms", "1 s"]) {
        assert!((point.1 - tick_y(&scene, tick)).abs() < 0.01, "{tick}");
    }
    assert!(texts(&scene, Part::AxisLabel).contains(&"Run \u{b7} ms on a log scale".into()));
}

#[test]
fn a_scatter_draws_its_y_on_a_log_scale() {
    let scene = scene_of(&case("scatter-log")).unwrap();
    let checkout = scene
        .marks()
        .find(|m| m.highlighted)
        .expect("the named service");
    let Shape::Circle { cy, .. } = checkout.shape else {
        panic!("{checkout:?}")
    };
    // 2,480 ms sits between 1 s and 10 s, at log10(2.48) of that step.
    let (one, ten) = (tick_y(&scene, "1 s"), tick_y(&scene, "10 s"));
    let want = one + (ten - one) * 2.48_f32.log10();
    assert!((cy - want).abs() < 0.05, "{cy} {want}");
    assert!(texts(&scene, Part::AxisLabel).contains(&"Calls \u{b7} p95 on a log scale".into()));
    let v = case("scatter-log");
    assert_eq!(
        highlighted_rows(&mended(&v), &v, "service"),
        BTreeSet::from(["checkout".to_string()])
    );
}

#[test]
fn a_log_scale_refuses_zero_and_below_with_one_fix() {
    let mut v = case("multi-line-log-loss");
    v["data"]["rows"][7]["loss"] = json!(0);
    assert_eq!(
        scene_of(&v).unwrap_err(),
        "scale: a log scale has no place for zero or below, which column \"loss\" holds in \
         row 7; drop scale to draw an even axis, or leave out the rows at zero or below"
    );
    v["data"]["rows"][7]["loss"] = json!(-0.5);
    assert!(scene_of(&v).unwrap_err().contains("row 7"));
    // A gap is no value: it is left out of the line, not refused.
    v["data"]["rows"][7]["loss"] = Value::Null;
    assert!(scene_of(&v).is_ok());
}

#[test]
fn a_log_scale_is_refused_or_left_out_where_no_form_draws_one() {
    for form in ["bar", "column", "area", "histogram"] {
        let mut v = case("bar-ms");
        v["form"] = form.into();
        v["scale"] = "log".into();
        if form == "area" {
            v["fields"] = json!({"x": "endpoint", "y": "p95"});
        }
        let refused = scene_of(&v).unwrap_err();
        assert!(
            refused.starts_with(&format!("scale: form {form} draws no log scale"))
                || !refused.starts_with("scale"),
            "{form}: {refused}"
        );
    }
    let mut v = case("bar-ms");
    v["scale"] = "log".into();
    assert_eq!(
        scene_of(&v).unwrap_err(),
        "scale: form bar draws no log scale; drop scale, or use line, multi-line or scatter"
    );
    // The MCP route mends it out with a note.
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.scale, None);
    assert!(
        intent
            .notes
            .contains(&"Form bar draws no log scale, so Tiles left scale out.".into()),
        "{:?}",
        intent.notes
    );
    assert!(engine().scene(&intent, &Options::default()).is_ok());
}

#[test]
fn times_and_sizes_draw_with_their_units_and_no_note() {
    let ms = case("bar-ms");
    let intent = tiles_intent::parse(&ms.to_string()).unwrap();
    assert!(intent.notes.is_empty(), "{:?}", intent.notes);
    let values = texts(&scene_of(&ms).unwrap(), Part::Value);
    assert_eq!(values, ["2.38 s", "0.64 s", "0.41 s", "0.22 s", "95 ms"]);
    let bytes = scene_of(&case("column-bytes")).unwrap();
    assert_eq!(
        texts(&bytes, Part::Value),
        ["0.61 MB", "0.75 MB", "1.10 MB", "1.12 MB", "1.84 MB"]
    );
    // Mended, the bar and the column the titles name keep the accent.
    assert_eq!(
        highlighted_rows(&mended(&ms), &ms, "endpoint"),
        BTreeSet::from(["checkout".to_string()])
    );
    let v = case("column-bytes");
    assert_eq!(
        highlighted_rows(&mended(&v), &v, "release"),
        BTreeSet::from(["v0.4".to_string()])
    );
    let times = scene_of(&case("line-iso-times")).unwrap();
    let ticks = texts(&times, Part::AxisLabel);
    assert!(ticks.contains(&"500 ms".into()), "{ticks:?}");
    let tips: Vec<&str> = times
        .items
        .iter()
        .filter_map(|i| i.tip.as_deref())
        .collect();
    assert!(tips.iter().any(|t| t.ends_with(" ms")), "{tips:?}");
}

#[test]
fn iso_times_read_as_short_times_at_round_steps() {
    let scene = scene_of(&case("line-iso-times")).unwrap();
    let ticks = texts(&scene, Part::AxisLabel);
    let under: Vec<&String> = ticks.iter().filter(|t| t.contains(':')).collect();
    assert_eq!(
        under,
        ["00:00", "06:00", "12:00", "18:00", "23:55"],
        "{ticks:?}"
    );
    assert!(
        scene
            .items
            .iter()
            .filter_map(|i| i.text())
            .all(|t| !t.contains('T') || !t.contains("2026")),
        "no raw stamp is drawn"
    );
}

#[test]
fn iso_dates_read_as_day_and_month_on_mondays() {
    let scene = scene_of(&case("line-iso-dates")).unwrap();
    let ticks = texts(&scene, Part::AxisLabel);
    let under: Vec<&String> = ticks.iter().filter(|t| t.contains(' ')).collect();
    assert_eq!(
        under,
        ["16 Nov", "23 Nov", "30 Nov", "7 Dec", "14 Dec", "21 Dec"]
    );
    // Mended, the 10 December the title names keeps its point.
    let v = case("line-iso-dates");
    assert_eq!(
        highlighted_rows(&mended(&v), &v, "day"),
        BTreeSet::from(["2026-12-10".to_string()])
    );
}

/// The hover texts of a scene's items.
fn hover(scene: &Scene) -> Vec<&str> {
    scene
        .items
        .iter()
        .filter_map(|i| i.tip.as_deref())
        .collect()
}

#[test]
fn a_log_scale_hovers_each_value_in_figures() {
    let rows: Vec<Value> = [2.0, 0.3, 0.01778, 0.0004]
        .iter()
        .enumerate()
        .map(|(i, g)| json!({"step": i + 1, "norm": g}))
        .collect();
    let v = json!({"v":1,"form":"line","title":"The gradient norm fell to 0.0004",
        "claim":{"kind":"trend","tone":"good"},"fields":{"x":"step","y":"norm"},
        "scale":"log","data":{"rows":rows}});
    let scene = scene_of(&v).unwrap();
    let tips = hover(&scene);
    for value in ["norm: 0.0004", "norm: 0.0178", "norm: 2"] {
        assert!(
            tips.iter().any(|t| t.lines().any(|l| l == value)),
            "{tips:?}"
        );
    }
    // A scatter's y on a log scale, with its unit.
    let mut v = case("scatter-log");
    v["data"]["rows"][0]["p95"] = json!(0.0123);
    let scene = scene_of(&v).unwrap();
    let tips = hover(&scene);
    assert!(
        tips.iter()
            .any(|t| t.lines().any(|l| l == "p95: 0.0123 ms")),
        "{tips:?}"
    );
}

/// The labels drawn under a scene's plot, with their x.
fn drawn_under(scene: &Scene) -> Vec<(String, f32)> {
    scene
        .part(Part::AxisLabel)
        .filter_map(|i| match &i.shape {
            Shape::Text {
                text,
                x,
                anchor: Anchor::Middle,
                ..
            } => Some((text.clone(), *x)),
            _ => None,
        })
        .collect()
}

/// A card of `form` with `xs` along its x axis.
fn along(form: &str, xs: &[String]) -> Scene {
    let rows: Vec<Value> = xs
        .iter()
        .enumerate()
        .map(|(i, x)| json!({"at": x, "orders": 100 + i * 10}))
        .collect();
    let v = json!({"v":1,"form":form,"title":"Orders rose every period",
        "claim":{"kind":"trend","tone":"good"},"fields":{"x":"at","y":"orders"},
        "data":{"rows":rows}});
    scene_of(&v).unwrap()
}

/// A line card's labels under the plot, for `xs` along its x axis.
fn labels_under(xs: &[String]) -> Vec<String> {
    drawn_under(&along("line", xs))
        .into_iter()
        .map(|(l, _)| l)
        .collect()
}

/// That each day a label is drawn on shows its date once, as the first
/// label drawn on it, and every other label is a time: `at` gives each
/// row's x and `date` the date of row `i`. A label moved in from the card's
/// edge sits at no row; it is the first or last drawn.
fn assert_dated(drawn: &[(String, f32)], at: &[f32], date: impl Fn(usize) -> String) {
    let mut seen: Vec<String> = Vec::new();
    for (k, (text, x)) in drawn.iter().enumerate() {
        let day = if let Some(i) = at.iter().position(|a| (a - x).abs() < 0.01) {
            date(i)
        } else {
            assert!(k == 0 || k + 1 == drawn.len(), "{text} at {x}: {drawn:?}");
            if text.contains(':') {
                continue;
            }
            text.clone()
        };
        if seen.last() == Some(&day) {
            assert!(text.contains(':'), "{text} on {day}: {drawn:?}");
        } else {
            assert_eq!(*text, day, "{drawn:?}");
            assert!(!seen.contains(&day), "{drawn:?}");
            seen.push(day);
        }
    }
    assert!(seen.len() > 1, "{drawn:?}");
}

#[test]
fn a_thinned_run_of_times_dates_each_day_it_draws() {
    // Hourly at half past over ten days: no round step holds, nor does a
    // clock step from the first time keep few enough, so every n-th label
    // is kept.
    let stamps: Vec<String> = (0..240)
        .map(|i| format!("2026-12-{:02}T{:02}:30:00Z", 10 + i / 24, i % 24))
        .collect();
    let scene = along("line", &stamps);
    let at: Vec<f32> = lines(&scene)[0].iter().map(|p| p.0).collect();
    assert_eq!(at.len(), 240);
    assert_dated(&drawn_under(&scene), &at, |i| {
        format!("{} Dec", 10 + i / 24)
    });
    // Twice a day over sixty days from 1 November.
    let day = |i: usize| match 1 + i / 2 {
        d @ ..=30 => (d, "Nov"),
        d => (d - 30, "Dec"),
    };
    let stamps: Vec<String> = (0..120)
        .map(|i| {
            let (d, m) = day(i);
            let m = if m == "Nov" { 11 } else { 12 };
            format!(
                "2026-{m:02}-{d:02}T{}:00:00Z",
                if i % 2 == 0 { "09" } else { "21" }
            )
        })
        .collect();
    let scene = along("line", &stamps);
    let at: Vec<f32> = lines(&scene)[0].iter().map(|p| p.0).collect();
    assert_dated(&drawn_under(&scene), &at, |i| {
        let (d, m) = day(i);
        format!("{d} {m}")
    });
    // Hourly columns over two days, thinned where their labels overlap.
    let stamps: Vec<String> = (0..48)
        .map(|h| format!("2026-12-{:02}T{:02}:00:00Z", 21 + h / 24, h % 24))
        .collect();
    let scene = along("column", &stamps);
    let mut columns: Vec<(usize, f32)> = scene
        .marks()
        .filter_map(|m| match (&m.shape, m.datum) {
            (Shape::Rect { rect, .. }, Some(row)) => Some((row, rect.center_x())),
            _ => None,
        })
        .collect();
    columns.sort_by_key(|c| c.0);
    let at: Vec<f32> = columns.iter().map(|c| c.1).collect();
    assert_eq!(at.len(), 48);
    let drawn = drawn_under(&scene);
    assert!(drawn.len() < 48, "{drawn:?}");
    assert_dated(&drawn, &at, |i| format!("{} Dec", 21 + i / 24));
}

#[test]
fn a_run_that_fits_under_the_plot_keeps_every_label() {
    let years: Vec<String> = (2015..=2025).map(|y| y.to_string()).collect();
    assert_eq!(labels_under(&years), years);
    let days: Vec<String> = (1..=7).map(|d| format!("2026-12-{d:02}")).collect();
    assert_eq!(
        labels_under(&days),
        [
            "1 Dec", "2 Dec", "3 Dec", "4 Dec", "5 Dec", "6 Dec", "7 Dec"
        ]
    );
}

#[test]
fn a_run_of_words_with_fewer_labels_than_pixels_keeps_even_gaps() {
    // Sixty weeks named in words: no period, no round step, and far fewer
    // labels than pixel columns, so they are thinned as before this record:
    // no gap between two drawn labels is twice another.
    let weeks: Vec<String> = (1..=60).map(|w| format!("Wk {w}")).collect();
    let rows: Vec<Value> = weeks
        .iter()
        .enumerate()
        .map(|(i, w)| json!({"week": w, "orders": 100 + i * 10}))
        .collect();
    let v = json!({"v":1,"form":"line","title":"Orders rose every week",
        "claim":{"kind":"trend","tone":"good"},"fields":{"x":"week","y":"orders"},
        "data":{"rows":rows}});
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [400.0, 480.0, 576.0] {
        let options = Options {
            width,
            ..Options::default()
        };
        let scene = engine().scene(&intent, &options).unwrap();
        let drawn: Vec<usize> = drawn_under(&scene)
            .iter()
            .map(|(l, _)| l.trim_start_matches("Wk ").parse().unwrap())
            .collect();
        let gaps: Vec<usize> = drawn.windows(2).map(|w| w[1] - w[0]).collect();
        let (least, most) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
        assert!(
            gaps.len() >= 3 && *most < 2 * least,
            "{width} px: {drawn:?}"
        );
    }
}

#[test]
fn a_stamp_a_day_off_midnight_reads_as_its_date() {
    // Daily data exported in UTC from CET: each day's stamp at 23:00.
    let stamps: Vec<String> = (14..=20)
        .map(|d| format!("2026-12-{d:02}T23:00:00Z"))
        .collect();
    let dates = [
        "14 Dec", "15 Dec", "16 Dec", "17 Dec", "18 Dec", "19 Dec", "20 Dec",
    ];
    assert_eq!(labels_under(&stamps), dates);
    let rows: Vec<Value> = stamps
        .iter()
        .zip(1..)
        .map(|(day, n)| json!({"day": day, "deploys": n}))
        .collect();
    let v = json!({"v":1,"form":"column","title":"Deploys rose each day to 7",
        "claim":{"kind":"trend","tone":"good"},"fields":{"x":"day","y":"deploys"},
        "data":{"rows":rows}});
    let ticks = texts(&scene_of(&v).unwrap(), Part::AxisLabel);
    for day in dates {
        assert!(ticks.contains(&day.into()), "{ticks:?}");
    }
}

#[test]
fn iso_dates_on_bars_read_as_day_and_month() {
    let rows: Vec<Value> = (1..=5)
        .map(|d| json!({"day": format!("2026-12-{d:02}"), "deploys": d * 2}))
        .collect();
    let v = json!({"v":1,"form":"column","title":"Deploys rose each day to 10 on 5 December",
        "claim":{"kind":"trend","tone":"good"},"fields":{"x":"day","y":"deploys"},
        "data":{"rows":rows}});
    let scene = scene_of(&v).unwrap();
    let ticks = texts(&scene, Part::AxisLabel);
    for day in ["1 Dec", "2 Dec", "3 Dec", "4 Dec", "5 Dec"] {
        assert!(ticks.contains(&day.into()), "{ticks:?}");
    }
}

/// A line of `n` points rising and falling, its peak at the middle.
fn long_line(n: u32) -> Value {
    let rows: Vec<Value> = (0..n)
        .map(|i| {
            let t = f64::from(i);
            let peak = if i == n / 2 { 400.0 } else { 0.0 };
            json!({"request": i + 1, "ms": 100.0 + 20.0 * (t / 50.0).sin() + f64::from(i % 7) + peak})
        })
        .collect();
    let named = (n / 2 + 1).to_string();
    json!({"v":1,"form":"line","title":format!("Request {named} took 520 ms"),"claim":{"kind":"distribution","tone":"bad"},
        "fields":{"x":"request","y":"ms"},"unit":"ms","highlight":[named],
        "data":{"rows":rows}})
}

#[test]
fn a_long_series_is_thinned_to_its_pixels_and_keeps_its_shape() {
    let scene = scene_of(&long_line(10_000)).unwrap();
    let line = lines(&scene)[0];
    let width = scene.plot.width();
    // At most four points a pixel: first, lowest, highest, last.
    #[allow(clippy::cast_precision_loss)]
    let per_pixel = line.len() as f32 / width;
    assert!(
        per_pixel <= 4.0 && line.len() < 10_000,
        "{} points",
        line.len()
    );
    // The lowest and highest values are still drawn.
    let top = line.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
    let bottom = line.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
    let named = scene
        .marks()
        .find(|m| m.highlighted && matches!(m.shape, Shape::Circle { .. }));
    let Some(Shape::Circle { cy, .. }) = named.map(|m| &m.shape) else {
        panic!("the named request keeps its point")
    };
    assert!((top - cy).abs() < 0.01, "the peak is on the line");
    let v = long_line(10_000);
    assert_eq!(
        highlighted_rows(&mended(&v), &v, "request"),
        BTreeSet::from(["5001".to_string()])
    );
    // The trough the rows hold is drawn where the ticks place it.
    let low = long_line(10_000)["data"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["ms"].as_f64().unwrap())
        .fold(f64::INFINITY, f64::min);
    let (y100, y200) = (tick_y(&scene, "100 ms"), tick_y(&scene, "200 ms"));
    #[allow(clippy::cast_possible_truncation)]
    let trough = y100 + (y200 - y100) * ((low - 100.0) / 100.0) as f32;
    assert!((bottom - trough).abs() < 1.0, "{bottom} {trough}");
    // Hover targets follow the points drawn, not every row.
    let hits = tiles_engine::hit::hit_map(&scene, 2.0);
    assert!(hits.len() < 4 * 700, "{} hover targets", hits.len());
    // Labels under the plot are a few round numbers.
    let under: Vec<String> = texts(&scene, Part::AxisLabel)
        .into_iter()
        .filter(|t| !t.ends_with("ms") && !t.ends_with(" s"))
        .collect();
    assert!(under.len() <= 7, "{under:?}");
    assert!(
        under.iter().all(|t| t == "1" || t.ends_with("000")),
        "{under:?}"
    );
}

#[test]
fn a_thinned_series_keeps_a_named_point_inside_its_pixel_column() {
    // Values cycle 100..106 every seven requests, so every pixel column
    // holds both extremes; request 5002 (103 ms) is neither, nor its
    // column's first or last point, and is kept only because it is named.
    let rows: Vec<Value> = (0..10_000u32)
        .map(|i| json!({"request": i + 1, "ms": 100.0 + f64::from(i % 7)}))
        .collect();
    let v = json!({"v":1,"form":"line","title":"Request 5002 took 103 ms",
        "claim":{"kind":"distribution","tone":"neutral"},"fields":{"x":"request","y":"ms"},
        "unit":"ms","highlight":["5002"],"data":{"rows":rows}});
    let scene = mended(&v);
    assert!(lines(&scene)[0].len() < 10_000);
    assert_eq!(
        highlighted_rows(&scene, &v, "request"),
        BTreeSet::from(["5002".to_string()])
    );
    let Some(Shape::Circle { cx, cy, .. }) = scene
        .marks()
        .find(|m| m.highlighted && matches!(m.shape, Shape::Circle { .. }))
        .map(|m| &m.shape)
    else {
        panic!("the named request keeps its point")
    };
    assert!(
        lines(&scene)[0]
            .iter()
            .any(|p| (p.0 - cx).abs() < 0.01 && (p.1 - cy).abs() < 0.01),
        "the named point is on the line"
    );
}

#[test]
fn a_series_the_plot_has_room_for_keeps_every_point() {
    let scene = scene_of(&long_line(200)).unwrap();
    assert_eq!(lines(&scene)[0].len(), 200);
}

#[test]
fn several_long_lines_keep_their_own_points() {
    let mut rows = Vec::new();
    for i in 0..3000 {
        rows.push(json!({"step": i, "run": "a", "loss": 1.0 + f64::from(i % 13)}));
        if i % 2 == 0 {
            rows.push(json!({"step": i, "run": "b", "loss": 2.0 + f64::from(i % 5)}));
        }
    }
    let v = json!({"v":1,"form":"multi-line","title":"Run a's loss swings wider than run b's",
        "claim":{"kind":"compare","tone":"neutral"},"fields":{"x":"step","y":"loss","series":"run"},
        "highlight":["a"],"data":{"rows":rows}});
    let scene = scene_of(&v).unwrap();
    let drawn = lines(&scene);
    assert_eq!(drawn.len(), 2);
    for line in drawn {
        assert!(line.len() < 3000 && line.windows(2).all(|p| p[0].0 <= p[1].0));
    }
}

/// The labels under a `form` card `width` px wide with `xs` along its x
/// axis: a line, or a band-line with a band about it.
fn under_at(form: &str, xs: &[String], width: f32) -> Vec<String> {
    let rows: Vec<Value> = xs
        .iter()
        .enumerate()
        .map(|(i, x)| json!({"at": x, "p50": 100 + i % 7 * 10, "p5": 50, "p95": 300}))
        .collect();
    let fields = if form == "band-line" {
        json!({"x": "at", "y": "p50", "lo": "p5", "hi": "p95"})
    } else {
        json!({"x": "at", "y": "p50"})
    };
    let v = json!({"v":1,"form":form,"title":"Latency held all day",
        "claim":{"kind":"trend","tone":"good"},"fields":fields,
        "data":{"rows":rows}});
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let options = Options {
        width,
        ..Options::default()
    };
    drawn_under(&engine().scene(&intent, &options).unwrap())
        .into_iter()
        .map(|(l, _)| l)
        .collect()
}

/// That labels drawn at `at` are evenly apart, the step being the widest
/// gap, but for a first or last label that is the run's own, which sits
/// from half a step to a step from its neighbour (ADR-164); the step must
/// be one of `steps`.
fn assert_even(at: &[i64], steps: &[i64], drawn: &[String], what: &str) {
    let gaps: Vec<i64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    let step = *gaps
        .iter()
        .max()
        .unwrap_or_else(|| panic!("{what}: {drawn:?}"));
    let inner = gaps.get(1..gaps.len().saturating_sub(1)).unwrap_or(&[]);
    let ends = [gaps[0], gaps[gaps.len() - 1]];
    assert!(
        steps.contains(&step)
            && inner.iter().all(|g| *g == step)
            && ends.iter().all(|g| 2 * g >= step),
        "{what}: {drawn:?}"
    );
}

#[test]
fn a_day_of_times_draws_them_evenly_apart_on_or_off_the_round_steps() {
    // (first, every, count) in seconds: windows from 00:10, each hour at
    // half past and ten-minute windows from 09:05 fall on no round step of
    // the clock; quarter hours from 09:00 to 17:00 have round steps that
    // jump from three ticks to one; quarter hours from midnight, as on the
    // band-line fixture, fall on them.
    let runs = [
        (600, 900, 96),
        (1800, 3600, 24),
        (9 * 3600 + 300, 600, 60),
        (9 * 3600, 900, 33),
        (0, 900, 96),
    ];
    let minutes = |l: &String| -> i64 {
        let (h, m) = l.split_once(':').unwrap_or_else(|| panic!("{l}"));
        h.parse::<i64>().unwrap() * 60 + m.parse::<i64>().unwrap()
    };
    // The clock steps in minutes, from a quarter hour to twelve hours.
    let steps = [15, 30, 60, 120, 180, 360, 720];
    for (first, every, n) in runs {
        let xs: Vec<String> = (0..n)
            .map(|i| {
                let t = first + i * every;
                format!("2026-12-21T{:02}:{:02}", t / 3600, t / 60 % 60)
            })
            .collect();
        for form in ["line", "band-line"] {
            for width in (280..=640).step_by(8) {
                #[allow(clippy::cast_precision_loss)]
                // A card's width in px.
                let drawn = under_at(form, &xs, width as f32);
                let at: Vec<i64> = drawn.iter().map(minutes).collect();
                // Off the round steps, the step counts from the first time.
                if first % 900 != 0 {
                    assert_eq!(at[0] * 60, first, "{form} at {width} px: {drawn:?}");
                }
                assert_even(
                    &at,
                    &steps,
                    &drawn,
                    &format!("{form} at {width} px from {first} s"),
                );
            }
        }
    }
}

#[test]
fn months_draw_even_months_or_years_at_every_width() {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // The first of each month for a decade from January 2016, and for
    // three, five and six years, on cards from 400 px to the widest.
    for (year, months) in [(2016, 120), (2023, 36), (2021, 60), (2020, 72)] {
        let xs: Vec<String> = (0..months)
            .map(|m| format!("{}-{:02}-01", year + m / 12, m % 12 + 1))
            .collect();
        for width in (400..=2400).step_by(16) {
            #[allow(clippy::cast_precision_loss)]
            // A card's width in px.
            let drawn = under_at("line", &xs, width as f32);
            let what = format!("{months} months from {year} at {width} px");
            // Where every month fits, every one is drawn as a date.
            if drawn.len() == xs.len() {
                continue;
            }
            // Months since January 2000.
            let at: Vec<i64> = drawn
                .iter()
                .map(|l| {
                    let (m, y) = l
                        .split_once(' ')
                        .unwrap_or_else(|| panic!("{what}: {drawn:?}"));
                    let m = MONTHS.iter().position(|n| *n == m);
                    let m = m.unwrap_or_else(|| panic!("{what}: {drawn:?}"));
                    y.parse::<i64>().unwrap() * 12 + i64::try_from(m).unwrap()
                })
                .collect();
            assert!(at.len() >= 3, "{what}: {drawn:?}");
            // Months or years, every label between the ends the first of a
            // month the step divides, counted from January.
            assert_even(&at, &[1, 2, 3, 6, 12, 24, 60, 120], &drawn, &what);
            let step = at.windows(2).map(|w| w[1] - w[0]).max().unwrap();
            assert!(
                at[1..at.len() - 1].iter().all(|m| m % step == 0),
                "{what}: {drawn:?}"
            );
        }
    }
}
