//! Where a card puts its words and marks, to the hundredth of a pixel, on
//! a set of cards chosen so that each placement rule decides something on
//! one of them: every item of a bar-line card (`src/layout/barline.rs`), the
//! names under a waterfall's steps and a column card's categories, cut,
//! wrapped and shown where alike names differ (ADR-139), and the legend
//! rows of the forms that key their series. `tests/rules.rs` and
//! `tests/bar_line_sweep.rs` hold the rules every card keeps; this file
//! holds the places a card takes inside them, so a change that moves a
//! value, a tick, a gridline cut, a name or a swatch is seen even where the
//! rules still hold.
//!
//! The places are recorded in `places.txt`, one card after another. The
//! record is of the plain tokens: a build from a design pack is not held to
//! it (ADR-174). `TILES_BLESS=1` rewrites the record; use it only for an
//! intended change of placement, and say in the PR what moved.

use std::fmt::Write as _;
use std::path::PathBuf;

use tiles_engine::scene::{Grow, Item, Part, Shape};
use tiles_engine::{Engine, Options, Scene};

/// `v` to the hundredth, with no negative zero.
fn n(v: f32) -> String {
    let r = (v * 100.0).round() / 100.0;
    format!("{:.2}", if r == 0.0 { 0.0 } else { r })
}

/// One line for an item: its part, role, whether it is named, the row it
/// draws, its entrance, its shape to the hundredth and its hover text.
fn line(item: &Item) -> String {
    let mut s = format!("{:?} {:?}", item.part, item.emphasis);
    if item.highlighted {
        s.push_str(" named");
    }
    if let Some(row) = item.datum {
        let _ = write!(s, " row {row}");
    }
    match item.grow {
        Grow::Still => {}
        Grow::FromY(y) => {
            let _ = write!(s, " from-y {}", n(y));
        }
        Grow::FromX(x) => {
            let _ = write!(s, " from-x {}", n(x));
        }
        Grow::Wipe => s.push_str(" wipe"),
        Grow::Fade => s.push_str(" fade"),
    }
    s.push_str(" | ");
    match &item.shape {
        Shape::Rect {
            rect,
            radius,
            corners,
        } => {
            let _ = write!(
                s,
                "rect {} {} {} {} r {} {corners:?}",
                n(rect.left),
                n(rect.top),
                n(rect.right),
                n(rect.bottom),
                n(*radius)
            );
        }
        Shape::Circle { cx, cy, r } => {
            let _ = write!(s, "circle {} {} r {}", n(*cx), n(*cy), n(*r));
        }
        Shape::Line { points, width } | Shape::Dashed { points, width, .. } => {
            let _ = write!(s, "line w {}", n(*width));
            for (x, y) in points {
                let _ = write!(s, " {} {}", n(*x), n(*y));
            }
        }
        Shape::Text {
            text,
            x,
            y,
            style,
            anchor,
        } => {
            let _ = write!(
                s,
                "text {text:?} {} {} {:?} {} {}",
                n(*x),
                n(*y),
                anchor,
                n(style.size),
                style.weight
            );
        }
        other => {
            let _ = write!(s, "{other:?}");
        }
    }
    if let Some(tip) = &item.tip {
        let _ = write!(s, " | {}", tip.replace('\n', " / "));
    }
    s
}

/// The card's size and plot, and its items of `parts` (all where empty), one
/// a line.
fn plan(s: &Scene, parts: &[Part]) -> String {
    let mut out = format!(
        "card {} x {} plot {} {} {} {} y-axis {}\n",
        n(s.width),
        n(s.height),
        n(s.plot.left),
        n(s.plot.top),
        n(s.plot.right),
        n(s.plot.bottom),
        s.y_axis
    );
    for item in s
        .items
        .iter()
        .filter(|i| parts.is_empty() || parts.contains(&i.part))
    {
        out.push_str(&line(item));
        out.push('\n');
    }
    out
}

/// The intent of a fixture in `tests/intents`.
fn fixture(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A bar-line card: a row for each category in `xs` and series in `series`
/// with that series' value in `cols`, the first carrying the line's value
/// where `rate` has one, and `extra` laid over the intent.
fn bar_line(
    xs: &[&str],
    series: &[&str],
    cols: &[&[f64]],
    rate: &[Option<f64>],
    extra: &serde_json::Value,
) -> serde_json::Value {
    let mut rows = Vec::new();
    for (i, x) in xs.iter().enumerate() {
        for (k, s) in series.iter().enumerate() {
            let mut row = serde_json::json!({"month": x, "measure": s, "people": cols[k][i]});
            if k == 0
                && let Some(r) = rate[i]
            {
                row["rate"] = r.into();
            }
            rows.push(row);
        }
    }
    let mut v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "A made-up card",
        "claim": {"kind": "trend", "tone": "neutral"},
        "fields": {"x": "month", "y": "people", "series": "measure", "line": "rate"},
        "line_unit": "percent",
        "data": {"rows": rows}
    });
    if series.len() == 1 {
        v["fields"].as_object_mut().unwrap().remove("series");
    }
    for (k, val) in extra.as_object().into_iter().flatten() {
        v[k] = val.clone();
    }
    v
}

/// A waterfall over `steps`, each a name and a change, closing on a total
/// row named `closing` that the intent's `total` names.
fn waterfall(steps: &[(&str, i64)], closing: &str) -> serde_json::Value {
    let mut rows: Vec<serde_json::Value> = steps
        .iter()
        .map(|(n, v)| serde_json::json!({"n": n, "v": v}))
        .collect();
    rows.push(serde_json::json!({"n": closing, "v": steps.iter().map(|(_, v)| v).sum::<i64>()}));
    serde_json::json!({
        "v": 1, "form": "waterfall", "title": "A made-up bridge",
        "claim": {"kind": "change", "tone": "neutral"},
        "fields": {"x": "n", "y": "v"}, "total": closing, "data": {"rows": rows}
    })
}

/// A card of `form` with one row a category of `names`, and its value.
fn categories(form: &str, names: &[&str], values: &[i64]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = names
        .iter()
        .zip(values)
        .map(|(r, o)| serde_json::json!({"region": r, "orders": o}))
        .collect();
    serde_json::json!({
        "v": 1, "form": form, "title": "Germany places the most orders",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "region", "y": "orders"}, "data": {"rows": rows},
        "highlight": [names[0]]
    })
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// One card of the record: its name, intent, width and the parts recorded
/// (every part where empty).
type Card = (String, serde_json::Value, f32, &'static [Part]);

/// Bar-line cards, every item recorded: the fixture, one to three series of
/// hundreds or thousands, a line that rises, zigzags, dips to a trough,
/// crosses zero or skips categories, columns below zero, each kind of
/// highlight, and a year of months, from 640 px down to 320.
#[allow(clippy::too_many_lines)] // One card or a few a statement, top to bottom.
fn bar_lines() -> Vec<Card> {
    let none = serde_json::json!({});
    let six = &MONTHS[..6];
    let small: &[f64] = &[120.0, 135.0, 128.0, 142.0, 150.0, 161.0];
    let big: &[f64] = &[4100.0, 3950.0, 4380.0, 4520.0, 4610.0, 4700.0];
    let huge: &[f64] = &[
        184_000.0, 188_200.0, 192_400.0, 196_600.0, 200_800.0, 205_000.0,
    ];
    let falls: &[f64] = &[-120.0, -80.0, 40.0, -150.0, 90.0, -30.0];
    let rise: Vec<Option<f64>> = [5.1, 5.6, 6.2, 6.0, 7.3, 7.9].map(Some).to_vec();
    let zig: Vec<Option<f64>> = [6.6, 7.7, 6.6, 7.7, 6.6, 7.7].map(Some).to_vec();
    let trough: Vec<Option<f64>> = [9.0, 9.0, 2.0, 9.0, 9.0, 8.0].map(Some).to_vec();
    let below: Vec<Option<f64>> = [-3.2, -1.1, 0.8, 2.4, -0.6, 1.9].map(Some).to_vec();
    let gaps: Vec<Option<f64>> = vec![Some(4.0), None, Some(6.5), Some(6.1), None, Some(8.2)];
    let year: Vec<Option<f64>> = (0..12u8)
        .map(|i| Some(f64::from(i % 5) * 0.7 + 4.0))
        .collect();
    let year_small: Vec<f64> = (0..12u8).map(|i| 300.0 + f64::from(i) * 7.0).collect();
    let year_big: Vec<f64> = (0..12u8)
        .map(|i| 9_000.0 + f64::from(i % 4) * 650.0)
        .collect();
    let mut out: Vec<Card> = Vec::new();
    let mut add = |name: &str, v: serde_json::Value, widths: &[f32]| {
        for &w in widths {
            out.push((format!("bar-line {name} at {w}"), v.clone(), w, &[]));
        }
    };
    let all = [640.0, 432.0, 320.0];
    add("fixture", fixture("bar-line"), &all);
    add("combo fixture", fixture("bar-line-combo"), &all);
    add(
        "one series, a rising line",
        bar_line(six, &["People"], &[small], &rise, &none),
        &all,
    );
    let two = ["Trials", "Visitors"];
    add(
        "two series, a zigzag",
        bar_line(six, &two, &[small, big], &zig, &none),
        &all,
    );
    add(
        "two series, a trough",
        bar_line(six, &two, &[small, big], &trough, &none),
        &all,
    );
    add(
        "a line below zero",
        bar_line(six, &two, &[small, big], &below, &none),
        &all,
    );
    add(
        "a line with gaps",
        bar_line(six, &["People"], &[big], &gaps, &none),
        &all,
    );
    add(
        "columns below zero",
        bar_line(six, &["Net"], &[falls], &rise, &none),
        &all,
    );
    add(
        "three series of hundreds to hundreds of thousands",
        bar_line(
            six,
            &["Trials", "Visitors", "Views"],
            &[small, big, huge],
            &rise,
            &none,
        ),
        &all,
    );
    add(
        "a month named",
        bar_line(
            six,
            &two,
            &[small, big],
            &zig,
            &serde_json::json!({"highlight": ["Mar"], "title": "Mar stood out"}),
        ),
        &all,
    );
    add(
        "a series named",
        bar_line(
            six,
            &two,
            &[small, big],
            &zig,
            &serde_json::json!({"highlight": ["Visitors"], "title": "Visitors led every month"}),
        ),
        &all,
    );
    add(
        "the line named",
        bar_line(
            six,
            &two,
            &[small, big],
            &trough,
            &serde_json::json!({"highlight": ["rate"], "title": "The rate fell to a trough in Mar"}),
        ),
        &all,
    );
    add(
        "a year, two series",
        bar_line(&MONTHS, &two, &[&year_small, &year_big], &year, &none),
        &[640.0, 576.0, 432.0],
    );
    add(
        "a year, one series named twice",
        bar_line(
            &MONTHS,
            &["People"],
            &[&year_big],
            &year,
            &serde_json::json!({"highlight": ["Apr", "Sep"], "title": "Apr and Sep drew the most people"}),
        ),
        &[640.0, 432.0],
    );
    let wide: Vec<Option<f64>> = [182.4, 246.9, 131.5, 219.8, 108.2, 238.6]
        .map(Some)
        .to_vec();
    add(
        "a line of wide values",
        bar_line(six, &two, &[small, big], &wide, &none),
        &all,
    );
    let losses: &[f64] = &[-120.0, -80.0, -40.0, -150.0, -90.0, -30.0];
    add(
        "columns all below zero under a line above it",
        bar_line(six, &["Net"], &[losses], &rise, &none),
        &all,
    );
    add(
        "eight months named",
        bar_line(
            &MONTHS,
            &["People"],
            &[&year_big],
            &year,
            &serde_json::json!({
                "highlight": ["Jan", "Feb", "Apr", "May", "Jul", "Aug", "Oct", "Nov"],
                "title": "Jan, Feb, Apr, May, Jul, Aug, Oct and Nov drew the most people"
            }),
        ),
        &[640.0, 432.0],
    );
    add(
        "two months",
        bar_line(
            &MONTHS[..2],
            &two,
            &[&small[..2], &big[..2]],
            &rise[..2],
            &none,
        ),
        &[640.0, 320.0],
    );
    add(
        "one month",
        bar_line(
            &MONTHS[..1],
            &two,
            &[&small[..1], &big[..1]],
            &rise[..1],
            &none,
        ),
        &[640.0, 320.0],
    );
    let mut measures = bar_line(six, &two, &[small, big], &zig, &none);
    for row in measures["data"]["rows"].as_array_mut().unwrap() {
        let k = row["measure"].as_str().unwrap().to_string();
        row[k] = row["people"].clone();
    }
    measures["fields"]["y"] = serde_json::json!(["Trials", "Visitors"]);
    measures["fields"].as_object_mut().unwrap().remove("series");
    add("two measures as columns", measures, &all);
    out
}

/// Waterfall and column cards, the names under the plot recorded.
#[allow(clippy::too_many_lines)] // One card or a few a statement, top to bottom.
fn names() -> Vec<Card> {
    const UNDER: &[Part] = &[Part::AxisLabel];
    let mut out: Vec<Card> = Vec::new();
    let bridge = |closing: &str| {
        waterfall(
            &[
                ("Last month", 120_000),
                ("Compute", 41_000),
                ("Storage", 9_000),
                ("Reserved instances", -12_000),
                ("Egress", -5_000),
            ],
            closing,
        )
    };
    for closing in ["This month", "December closing bill", "Outstanding"] {
        let v = bridge(closing);
        for w in (320u16..=1200).step_by(40) {
            out.push((
                format!("waterfall to {closing} at {w}"),
                v.clone(),
                f32::from(w),
                UNDER,
            ));
        }
    }
    let bill = waterfall(
        &[
            ("Last month", 13),
            ("Compute", 14),
            ("Storage", -7),
            ("Reserved instances", 16),
            ("Support plan", 17),
            ("Egress", -7),
            ("Data transfer out", 19),
            ("Discounts", 20),
        ],
        "This month",
    );
    let revenue = waterfall(
        &[
            ("Revenue", 40),
            ("Revenue growth", 12),
            ("Revenue growth adjusted", -3),
            ("Revenue growth adjusted again", 5),
            ("End", -4),
        ],
        "Total",
    );
    let ledger = waterfall(
        &[
            ("Opening", 60),
            ("Sales", 40),
            ("Refunds", -5),
            ("Fees", -3),
            ("Tax", -8),
            ("Payroll", -20),
            ("Rent", -10),
            ("Grants", 30),
            ("Interest", 6),
            ("Travel", 10),
        ],
        "Reconciliation",
    );
    let long = "Donaudampfschifffahrtsgesellschaftswerkstatt";
    let donau = waterfall(
        &[
            (&format!("{long} Wasserwirtschaft"), 5),
            (&format!("{long} initial installation still fits"), 5),
        ],
        "Donaudampfschifffahrtsgesellschaftsgesetz",
    );
    for (name, v, widths) in [
        (
            "an eight-step bill",
            &bill,
            &[320u16, 330, 400, 480, 640][..],
        ),
        (
            "steps sharing a start",
            &revenue,
            &[320, 360, 400, 480, 560, 640][..],
        ),
        ("a ten-step ledger", &ledger, &[320, 480, 640][..]),
        (
            "long steps beside a long total",
            &donau,
            &[640, 760, 900][..],
        ),
    ] {
        for &w in widths {
            out.push((
                format!("waterfall, {name}, at {w}"),
                v.clone(),
                f32::from(w),
                UNDER,
            ));
        }
    }
    let regions = [
        "Germany",
        "North America East",
        "North America West",
        "Spain",
        "Italy",
    ];
    let values = [6900, 4300, 3100, 2400, 1700];
    let one = values.map(|v| f64::from(u16::try_from(v).unwrap()));
    let two = one.map(|v| v / 3.0);
    for form in ["column", "grouped-bar", "bar-line"] {
        let v = if form == "column" {
            categories(form, &regions, &values)
        } else {
            let rate: Vec<Option<f64>> = [4.1, 5.2, 6.3, 7.4, 8.5].map(Some).to_vec();
            let mut v = bar_line(
                &regions,
                &["Orders", "Returns"],
                &[&one, &two],
                &rate,
                &serde_json::json!({}),
            );
            if form == "grouped-bar" {
                v["form"] = form.into();
                v["fields"].as_object_mut().unwrap().remove("line");
                v.as_object_mut().unwrap().remove("line_unit");
            }
            v
        };
        for w in (320u16..=760).step_by(20) {
            out.push((
                format!("{form}, alike regions, at {w}"),
                v.clone(),
                f32::from(w),
                UNDER,
            ));
        }
    }
    let europe = categories(
        "column",
        &["Germany", "France", "Netherlands", "Spain", "Italy"],
        &values,
    );
    for w in [320u16, 329, 360] {
        out.push((
            format!("column, a long middle region, at {w}"),
            europe.clone(),
            f32::from(w),
            UNDER,
        ));
    }
    out
}

/// Cards that key their series in a legend, the legend recorded: circles,
/// squares and a line's stroke, wrapping onto more rows as the card
/// narrows.
fn legends() -> Vec<Card> {
    const KEY: &[Part] = &[Part::Legend];
    let mut out: Vec<Card> = Vec::new();
    let long = {
        let mut v = fixture("multi-line");
        for row in v["data"]["rows"].as_array_mut().unwrap() {
            let c = row["channel"].as_str().unwrap().to_string();
            row["channel"] = format!("{c} accounts in the enterprise segment").into();
        }
        v["highlight"] = serde_json::json!(["Self-serve accounts in the enterprise segment"]);
        v
    };
    let channels = [
        "Self-serve",
        "Sales-led",
        "Partner",
        "Marketplace",
        "Enterprise direct",
    ];
    let five_rows: Vec<serde_json::Value> = channels
        .iter()
        .enumerate()
        .flat_map(|(k, c)| {
            MONTHS[..4].iter().enumerate().map(move |(i, m)| {
                serde_json::json!({"month": m, "channel": c, "win_rate": 10 + 3 * k + i})
            })
        })
        .collect();
    let five = serde_json::json!({
        "v": 1, "form": "grouped-bar", "title": "Five channels' win rates",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": {"x": "month", "y": "win_rate", "series": "channel"},
        "data": {"rows": five_rows}
    });
    for (name, v) in [
        ("multi-line", fixture("multi-line")),
        ("five series", five),
        ("multi-line with long names", long),
        ("grouped-bar", fixture("grouped-bar")),
        ("stacked-bar", fixture("stacked-bar")),
        ("stacked-100-bar", fixture("stacked-100-bar")),
        ("dumbbell", fixture("dumbbell")),
    ] {
        for w in [640u16, 432, 320] {
            out.push((
                format!("{name} legend at {w}"),
                v.clone(),
                f32::from(w),
                KEY,
            ));
        }
    }
    out
}

/// A fixed pseudo-random sequence in 0..1, as `tests/bar_line_sweep.rs`
/// draws its lines.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        f64::from(u32::try_from(self.0 >> 33).unwrap()) / f64::from(1u32 << 31)
    }
}

/// `n` made-up rates in percent, one decimal, of a line `shape`.
fn rates(shape: &str, n: usize, seed: u64) -> Vec<f64> {
    let mut g = Lcg(seed);
    let mut walk = 8.0;
    (0..n)
        .map(|i| {
            let k = f64::from(u32::try_from(i).unwrap());
            let v = match shape {
                "walk" => {
                    walk += (g.next() - 0.5) * 2.0;
                    walk
                }
                "zigzag" => 6.6 + 1.1 * f64::from(u8::from(i % 2 == 1)),
                "spike" => 2.0 + 7.0 * f64::from(u8::from(i == n / 2)),
                "dip" => 9.0 - 7.0 * f64::from(u8::from(i + 2 == n)),
                "rise" => 5.0 + 0.1 * k,
                "neg" => {
                    walk += (g.next() - 0.5) * 3.0;
                    walk - 9.0
                }
                "wide" => 100.0 + g.next() * 150.0,
                _ => g.next() * 100.0,
            };
            (v * 10.0).round() / 10.0
        })
        .collect()
}

/// A bar-line of `rates` as its line under one to three made-up column
/// measures, small or large, with the categories `named` highlighted.
fn swept(rates: &[f64], series: usize, big: bool, named: &[usize]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = rates
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let k = u32::try_from(i).unwrap();
            let (a, b, c) = if big {
                (11_800 + 350 * k, 184_000 + 4_200 * k, 90_000 + 100 * k)
            } else {
                (120 + (k % 7) * 9, 410 + k * 3, 300 + (k % 3) * 20)
            };
            serde_json::json!({"m": format!("M{i:02}"), "a": a, "b": b, "c": c, "rate": r})
        })
        .collect();
    let y = ["a", "b", "c"][..series].to_vec();
    let mut v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "A made-up card",
        "claim": {"kind": "trend", "tone": "neutral"},
        "fields": {"x": "m", "y": y, "line": "rate"},
        "line_unit": "percent",
        "data": {"rows": rows}
    });
    if !named.is_empty() {
        let picked: Vec<String> = named.iter().map(|i| format!("M{i:02}")).collect();
        v["highlight"] = serde_json::json!(picked);
    }
    v
}

/// FNV-1a over `text`.
fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Bar-line cards in the manner of `tests/bar_line_sweep.rs`, a line of the
/// record for each line shape and length: its cards' every place, folded
/// into one digest. A card the parse refuses counts as such.
fn sweep(e: &Engine) -> String {
    let mut out = String::new();
    let shapes = [
        "walk", "zigzag", "spike", "dip", "rise", "neg", "wide", "noise",
    ];
    for shape in shapes {
        for n in [3usize, 6, 12, 24] {
            for seed in [1u64, 7] {
                if seed != 1 && !matches!(shape, "walk" | "neg" | "wide" | "noise") {
                    continue;
                }
                let r = rates(shape, n, seed);
                let mut all = String::new();
                for named in [
                    vec![],
                    vec![n - 2],
                    vec![n / 2],
                    vec![0],
                    vec![n / 2, n / 2 + 1],
                    (0..n).step_by(3).collect(),
                ] {
                    for width in [320.0f32, 432.0, 640.0] {
                        for (series, big) in [(1, false), (2, false), (3, false), (2, true)] {
                            let v = swept(&r, series, big, &named);
                            let opts = Options {
                                width,
                                ..Options::default()
                            };
                            match tiles_intent::parse(&v.to_string()).map(|i| e.scene(&i, &opts)) {
                                Ok(Ok(s)) => all.push_str(&plan(&s, &[])),
                                Ok(Err(err)) => {
                                    let _ = writeln!(all, "refused: {err:?}");
                                }
                                Err(err) => {
                                    let _ = writeln!(all, "not read: {err:?}");
                                }
                            }
                        }
                    }
                }
                let _ = writeln!(out, "{shape} n={n} seed={seed} {:016x}", digest(&all));
            }
        }
    }
    out
}

fn record() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/places.txt")
}

#[test]
fn each_card_keeps_the_places_recorded() {
    if tiles_engine::SEAL_SOURCE != "assets" {
        println!(
            "the places are a plain-tokens record, not checked on a build from {} (ADR-174)",
            tiles_engine::SEAL_SOURCE
        );
        return;
    }
    let e = Engine::new().expect("the embedded assets should load");
    let mut got = String::new();
    for (name, v, width, parts) in bar_lines().into_iter().chain(names()).chain(legends()) {
        let _ = writeln!(got, "== {name}");
        let opts = Options {
            width,
            ..Options::default()
        };
        match tiles_intent::parse(&v.to_string()).map(|i| e.scene(&i, &opts)) {
            Ok(Ok(s)) => got.push_str(&plan(&s, parts)),
            Ok(Err(err)) => {
                let _ = writeln!(got, "refused: {err:?}");
            }
            Err(err) => {
                let _ = writeln!(got, "not read: {err:?}");
            }
        }
    }
    let _ = writeln!(
        got,
        "== a sweep of bar-lines, a digest of each shape and length"
    );
    got.push_str(&sweep(&e));
    if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(record(), &got).expect("the record should be writable");
        return;
    }
    let want = std::fs::read_to_string(record()).expect("the record should be readable");
    let card = |at: usize| {
        got.lines()
            .take(at + 1)
            .filter(|l| l.starts_with("== "))
            .last()
            .unwrap_or("")
            .to_string()
    };
    if let Some((at, (g, w))) = got
        .lines()
        .zip(want.lines())
        .enumerate()
        .find(|(_, (g, w))| g != w)
    {
        panic!(
            "{}: line {} moved\n  recorded {w}\n  now      {g}",
            card(at),
            at + 1
        );
    }
    assert_eq!(
        got.lines().count(),
        want.lines().count(),
        "the cards' lines and the record's"
    );
}
