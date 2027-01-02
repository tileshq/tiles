//! Rule M22 over a sweep of generated bar-line cards: ten line shapes, 2 to 60
//! categories, three widths, four column set-ups and five highlight patterns,
//! 11,400 cards. Each card is judged by this file's own geometry, not the
//! layout's: every card draws a zero-anchored right-hand axis in the line's
//! series colour aligned to the shared horizontal gridlines that reads every
//! point back within 1/20 of its span; every written line value sits on a
//! knockout patch, is nearer its own point than any other unless named, never
//! touches another word, dot or the line, and stays 8 px clear of both value
//! axes; no column value overlaps another column, another column value or the
//! line, or stands within 4 px of another on one line of type; a left axis
//! appears if and only if any column value is left out (M1); paired columns
//! keep a pair gap of at most 2 px and group padding of at most 0.1 of the
//! band step; no gridline strikes any written value; a named
//! value is left out only beside another named or the last point; and the
//! line writes a value only at a key point, one the highlight names, its
//! first, its last, or one at its lowest or highest value (ADR-257), so a
//! card is held to fewer line values than under ADR-143 only where a key
//! point goes unwritten. ADR-159's
//! floors hold its terminal cards (`tests/rules.rs`); a sweep card is held to
//! its fallback, so it may write fewer line values, column values or
//! category labels than it did under ADR-143, as `bar_line_sweep_adr143.txt`
//! records them, and the cards that do are counted and held to the measured
//! number.
//!
//! The default run judges every seventh card; the whole sweep is ignored by
//! default and runs with `cargo test -p tiles-engine --test bar_line_sweep
//! -- --ignored`.

use tiles_engine::scene::{Anchor, Item, Part, Shape};
use tiles_engine::{Engine, Options, Scene};

/// A box: left, top, right, bottom.
type B = (f32, f32, f32, f32);

/// A text item's box around its figures: cap height up, nothing below.
fn ink(e: &Engine, item: &Item) -> B {
    let Shape::Text {
        text,
        x,
        y,
        style,
        anchor,
    } = &item.shape
    else {
        panic!("not text")
    };
    let w = e.text_width(text, *style);
    let left = match anchor {
        Anchor::Start => *x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    };
    (left, y - 0.73 * style.size, left + w, *y)
}

/// Whether two boxes overlap by more than `slack`.
fn hit(a: B, b: B, slack: f32) -> bool {
    a.0 + slack < b.2 && b.0 + slack < a.2 && a.1 + slack < b.3 && b.1 + slack < a.3
}

/// The number a percent tick label writes.
fn tick_number(text: &str) -> f64 {
    text.trim_end_matches('%')
        .replace(',', "")
        .replace('\u{2212}', "-")
        .parse()
        .unwrap_or_else(|_| panic!("{text} is a number"))
}

/// A fixed pseudo-random sequence in 0..1.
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
                "zigzag" => {
                    if i % 2 == 0 {
                        6.6
                    } else {
                        7.7
                    }
                }
                "spike" => {
                    if i == n / 2 {
                        9.0
                    } else {
                        2.0
                    }
                }
                "dip" => {
                    if i + 2 == n {
                        2.0
                    } else {
                        9.0
                    }
                }
                "flat" => 7.0,
                "rise" => 5.0 + 0.1 * k,
                "fall" => 10.9 - 0.1 * k,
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

/// A bar-line intent of `rates` as its line under one to three made-up
/// column measures, small or large, with the categories `highlight` named.
fn card(rates: &[f64], series: usize, big: bool, highlight: &[usize]) -> serde_json::Value {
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
    let y = match series {
        1 => serde_json::json!("a"),
        2 => serde_json::json!(["a", "b"]),
        _ => serde_json::json!(["a", "b", "c"]),
    };
    let mut v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "A made-up card",
        "claim": {"kind": "trend", "tone": "neutral"},
        "fields": {"x": "m", "y": y, "line": "rate"},
        "line_unit": "percent",
        "data": {"rows": rows}
    });
    if !highlight.is_empty() {
        let names: Vec<String> = highlight.iter().map(|i| format!("M{i:02}")).collect();
        v["highlight"] = serde_json::json!(names);
    }
    v
}

/// What the sweep found. Every field except counts and bounded residues is a
/// hard invariant that must stay zero.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    cards: usize,
    refused: usize,
    written: usize,
    column_written: usize,
    /// Two line values touch.
    overlap: usize,
    /// The line runs through a written value (line or column).
    crossed: usize,
    /// A line value touches the legend, a column value, an axis label, another
    /// point's dot, or reaches off the card.
    on_other: usize,
    /// A line value with no knockout patch behind it.
    knockout_missing: usize,
    /// A non-named line value nearer another point than its own.
    grey_float: usize,
    /// A named value nearer another point than its own (allowed: accent ties it).
    named_float: usize,
    /// A named value left out.
    named_missing: usize,
    /// A named value left out with no named or last neighbour.
    named_missing_alone: usize,
    /// The last value left out (still read from the right axis).
    last_missing: usize,
    /// A card missing a zero-anchored right-hand axis of two or more ticks.
    axis_missing: usize,
    /// A point that does not read back from the right axis within 1/20 of span.
    readback_faults: usize,
    /// A right-axis tick under 8 px right of a written line value, on another
    /// word or mark, or off the card.
    tick_faults: usize,
    /// A horizontal gridline striking a written value, or gridline count not
    /// matching right-axis ticks.
    grid_strikes: usize,
    /// Two column values overlap or stand within 4 px of each other on one
    /// line of type, or a column value touches another column.
    column_faults: usize,
    /// Left axis missing when column values were dropped, or drawn needlessly
    /// when every column carries its value (M1).
    left_axis_mismatch: usize,
    /// A line value written at a point that is none of the key points: the
    /// named ones, the first, the last, the lowest and the highest (ADR-257).
    off_key: usize,
    /// A line value within 8 px of a left-axis label.
    near_left_labels: usize,
    /// Paired columns whose pair gap exceeds 2 px or group gap exceeds 0.1 step.
    wide_column_faults: usize,
    /// The category labels written under the plot.
    category_labels: usize,
    /// A card writing fewer line values than under ADR-143.
    fewer_values: usize,
    /// A card writing fewer column values than under ADR-143.
    fewer_column_values: usize,
    /// A card writing fewer category labels than under ADR-143.
    fewer_category_labels: usize,
}

/// Each card's line values, column values and category labels written
/// under ADR-143, in the sweep's order, `None` for a card refused.
fn adr143() -> Vec<Option<[usize; 3]>> {
    // Recorded from main at 44e9c49, before ADR-146, by this file's own
    // count. To record it again, lay main's `src/layout/barline.rs`
    // (`git show 44e9c49:crates/tiles-engine/src/layout/barline.rs`) over
    // this branch's, run the whole sweep with each card's line values,
    // column values and category labels from `judge` printed, and write
    // them one card a line, in the sweep's order, `-` for a refused card.
    include_str!("bar_line_sweep_adr143.txt")
        .lines()
        .map(|l| {
            let mut n = l.split(' ').map(|w| w.parse().unwrap());
            (l != "-").then(|| [(); 3].map(|()| n.next().unwrap()))
        })
        .collect()
}

/// The points' centres and largest radius, left to right.
fn points(s: &Scene) -> Vec<(f32, f32, f32)> {
    let mut points: Vec<(f32, f32, f32)> = Vec::new();
    for m in s.marks() {
        if let Shape::Circle { cx, cy, r } = m.shape {
            match points.iter_mut().find(|p| (p.0 - cx).abs() < 0.25) {
                Some(p) => p.2 = p.2.max(r),
                None => points.push((cx, cy, r)),
            }
        }
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)]
fn judge(
    e: &Engine,
    s: &Scene,
    tag: &str,
    rate_values: &[f64],
    series: usize,
    named: &[usize],
    t: &mut Tally,
) {
    let points = points(s);
    let columns: Vec<B> = s
        .marks()
        .filter_map(|m| match &m.shape {
            Shape::Rect { rect, .. } => Some((rect.left, rect.top, rect.right, rect.bottom)),
            _ => None,
        })
        .collect();
    let path: Vec<(f32, f32)> = s
        .marks()
        .find_map(|m| match &m.shape {
            Shape::Line { points, .. } => Some(points.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let knockouts: Vec<B> = s
        .part(Part::Knockout)
        .filter_map(|i| match &i.shape {
            Shape::Rect { rect, .. } => Some((rect.left, rect.top, rect.right, rect.bottom)),
            _ => None,
        })
        .collect();

    let mut values: Vec<(usize, B, String)> = Vec::new();
    let mut column_values: Vec<B> = Vec::new();
    for v in s.part(Part::Value) {
        let text = v.text().unwrap_or_default().to_string();
        let b = ink(e, v);
        if text.ends_with('%') {
            let cx = f32::midpoint(b.0, b.2);
            let at = points
                .iter()
                .position(|p| (p.0 - cx).abs() < 0.6)
                .unwrap_or_else(|| panic!("{tag}: {text} stands over no point"));
            values.push((at, b, text));
        } else {
            column_values.push(b);
        }
    }
    // Columns themselves are intentionally crossed by the line and its
    // knockout-backed values; all other text/legend items remain obstacles.
    let others: Vec<B> = s
        .part(Part::Legend)
        .map(|i| {
            if let Shape::Text { .. } = &i.shape {
                ink(e, i)
            } else {
                let r = i.bounds();
                (r.left, r.top, r.right, r.bottom)
            }
        })
        .chain(
            s.part(Part::AxisLabel)
                .filter(|i| i.text().is_some())
                .map(|i| ink(e, i)),
        )
        .chain(column_values.iter().copied())
        .collect();

    t.cards += 1;
    t.written += values.len();
    t.column_written += column_values.len();
    t.category_labels += s
        .part(Part::AxisLabel)
        .filter(|i| i.text().is_some() && ink(e, i).1 >= s.plot.bottom)
        .count();

    let left_labels: Vec<B> = s
        .part(Part::AxisLabel)
        .filter(|i| i.text().is_some() && ink(e, i).2 <= s.plot.left)
        .map(|i| ink(e, i))
        .collect();
    let all_cols_valued = column_values.len() == columns.len();
    if all_cols_valued != left_labels.is_empty() {
        t.left_axis_mismatch += 1;
        println!(
            "LEFT AXIS MISMATCH {tag}: {}/{} col values, {} left ticks",
            column_values.len(),
            columns.len(),
            left_labels.len()
        );
    }

    if let Some((_, b, text)) = values
        .iter()
        .find(|(_, b, _)| left_labels.iter().any(|l| hit(*b, *l, -8.0)))
    {
        t.near_left_labels += 1;
        println!("NEAR A LEFT LABEL {tag}: {text} at {b:?}");
    }

    // Column values: never overlap each other, another column, or the line.
    for (n, a) in column_values.iter().enumerate() {
        for b in &column_values[n + 1..] {
            if hit(*a, *b, 0.25) {
                t.column_faults += 1;
                println!("COLUMN VALUES OVERLAP {tag}: {a:?} vs {b:?}");
            } else if hit(*a, *b, -4.0 + 0.01) && a.1 < b.3 && b.1 < a.3 {
                // Side by side on one line, nearer than the 4 px kept
                // between two line values: "2" beside "2" reads as "22".
                t.column_faults += 1;
                println!("COLUMN VALUES SIDE BY SIDE {tag}: {a:?} vs {b:?}");
            }
        }
        let cx = f32::midpoint(a.0, a.2);
        for c in &columns {
            let own = (f32::midpoint(c.0, c.2) - cx).abs() < 1.0;
            if !own && hit(*a, *c, 0.25) {
                t.column_faults += 1;
                println!("COLUMN VALUE ON COLUMN {tag}: {a:?} vs {c:?}");
            }
        }
        'col_line: for pair in path.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            for step in 0..=100u16 {
                let k = f32::from(step) / 100.0;
                let (ax, ay) = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
                if ax > a.0 && ax < a.2 && ay > a.1 && ay < a.3 {
                    t.crossed += 1;
                    println!("COL CROSSED {tag}: {a:?}");
                    break 'col_line;
                }
            }
        }
    }

    // Wide columns geometry: pair gap <= 2 px, group gap <= 0.1 of band step.
    if series >= 2 && columns.len() >= 2 * series {
        let step = columns[series].0 - columns[0].0;
        let pair_gap = columns[1].0 - columns[0].2;
        let group_gap = columns[series].0 - columns[series - 1].2;
        if pair_gap > 2.0 + 0.05 || group_gap > 0.1 * step + 0.5 {
            t.wide_column_faults += 1;
            println!("WIDE COL FAULT {tag}: pair_gap={pair_gap} group_gap={group_gap} step={step}");
        }
    }

    let last = points.len().saturating_sub(1);
    let is_named = |at: usize| named.contains(&at);
    for (at, _, text) in &values {
        if !is_key(rate_values, named, *at) {
            t.off_key += 1;
            println!("OFF KEY {tag}: {text} at point {at}");
        }
    }
    let written = |at: usize| values.iter().any(|(l, _, _)| *l == at);
    for at in 0..points.len() {
        if written(at) {
            continue;
        }
        if is_named(at) {
            t.named_missing += 1;
            let beside = |o: usize| o != at && (is_named(o) || o == last) && written(o);
            if !(at.saturating_sub(1)..=at + 1).any(beside) {
                t.named_missing_alone += 1;
                println!("NAMED ALONE {tag}: point {at}");
            }
        } else if at == last {
            t.last_missing += 1;
        }
    }

    for (n, (at, b, text)) in values.iter().enumerate() {
        let (px, py, _) = points[*at];
        let (cx, cy) = (f32::midpoint(b.0, b.2), f32::midpoint(b.1, b.3));
        if !knockouts
            .iter()
            .any(|k| k.0 <= b.0 + 0.5 && k.2 >= b.2 - 0.5 && k.1 <= b.1 + 0.5 && k.3 >= b.3 - 0.5)
        {
            t.knockout_missing += 1;
            println!("NO KNOCKOUT {tag}: {text} of point {at}");
        }
        for (other, c, _) in &values[n + 1..] {
            if hit(*b, *c, 0.25) {
                t.overlap += 1;
                println!("OVERLAP {tag}: {text} of point {at} and point {other}");
            }
        }
        let own = (px - cx).hypot(py - cy);
        let nearer = points
            .iter()
            .enumerate()
            .any(|(i, p)| i != *at && (p.0 - cx).hypot(p.1 - cy) + 0.5 < own);
        if nearer {
            if is_named(*at) {
                t.named_float += 1;
            } else {
                t.grey_float += 1;
                println!("GREY FLOAT {tag}: {text} of point {at}");
            }
        }
        'line: for pair in path.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            for step in 0..=200u16 {
                let k = f32::from(step) / 200.0;
                let (ax, ay) = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
                if ax > b.0 && ax < b.2 && ay > b.1 && ay < b.3 {
                    t.crossed += 1;
                    println!("CROSSED {tag}: {text} of point {at}");
                    break 'line;
                }
            }
        }
        let on_dot = points.iter().enumerate().any(|(i, p)| {
            i != *at && (p.0 - p.0.clamp(b.0, b.2)).hypot(p.1 - p.1.clamp(b.1, b.3)) < p.2 - 0.25
        });
        let off =
            b.0 < s.card.left || b.2 > s.card.right || b.1 < s.card.top || b.3 > s.card.bottom;
        if on_dot || off || others.iter().any(|o| hit(*b, *o, 0.25)) {
            t.on_other += 1;
            println!("ON ANOTHER {tag}: {text} of point {at}");
        }
    }

    // The always-on zero-anchored right-hand axis.
    let ticks: Vec<(B, f64)> = s
        .part(Part::AxisLabel)
        .filter(|i| i.text().is_some() && ink(e, i).0 >= s.plot.right)
        .map(|i| (ink(e, i), tick_number(i.text().unwrap())))
        .collect();
    let has_zero = ticks.iter().any(|(_, v)| v.abs() < 1e-9);
    if ticks.len() < 2 || !has_zero {
        t.axis_missing += 1;
        println!("NO RIGHT AXIS {tag}: {ticks:?}");
    } else {
        let (lo_b, lo_v) = ticks[0];
        let (hi_b, hi_v) = ticks[ticks.len() - 1];
        let lo_y = f32::midpoint(lo_b.1, lo_b.3);
        let hi_y = f32::midpoint(hi_b.1, hi_b.3);
        let span = (hi_v - lo_v).abs();
        if span <= 0.0 {
            t.readback_faults += 1;
        } else {
            for ((_, py, _), rate) in points.iter().zip(rate_values) {
                let got = lo_v + (hi_v - lo_v) * f64::from((py - lo_y) / (hi_y - lo_y));
                if (got - rate).abs() > span / 20.0 {
                    t.readback_faults += 1;
                    println!("READBACK {tag}: rate={rate} got={got} span={span}");
                    break;
                }
            }
        }
    }
    for (k, (tb, _)) in ticks.iter().enumerate() {
        let near = values.iter().any(|(_, b, _)| tb.0 - b.2 < 8.0 - 0.01);
        let on = others
            .iter()
            .filter(|o| o.0 < s.plot.right)
            .any(|o| hit(*tb, *o, 0.0))
            || ticks[k + 1..].iter().any(|(o, _)| hit(*tb, *o, -1.0));
        let off =
            tb.0 < s.card.left || tb.2 > s.card.right || tb.1 < s.card.top || tb.3 > s.card.bottom;
        if near || on || off {
            t.tick_faults += 1;
            println!("TICK {tag}: {tb:?}");
        }
    }
    let all_value_boxes: Vec<B> = values
        .iter()
        .map(|(_, b, _)| *b)
        .chain(column_values.iter().copied())
        .collect();
    let mut grid_levels: Vec<f32> = Vec::new();
    for g in s.part(Part::Grid) {
        if let Shape::Line { points: gp, .. } = &g.shape
            && gp.len() == 2
            && (gp[0].1 - gp[1].1).abs() < 0.01
        {
            let (gy, a, b) = (gp[0].1, gp[0].0.min(gp[1].0), gp[0].0.max(gp[1].0));
            grid_levels.push(gy);
            for lb in &all_value_boxes {
                let h = lb.3 - lb.1;
                if gy > lb.1 - 0.25 * h && gy < lb.3 + 0.3 * h && a < lb.2 && lb.0 < b {
                    t.grid_strikes += 1;
                    println!("GRID STRIKE {tag}: y {gy} through {lb:?}");
                }
            }
        }
    }
    grid_levels.sort_by(f32::total_cmp);
    grid_levels.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    if grid_levels.len() != ticks.len() {
        t.grid_strikes += 1;
        println!(
            "GRID COUNT {tag}: {} levels vs {} ticks",
            grid_levels.len(),
            ticks.len()
        );
    }
}

/// Whether point `at` of a line through `rates` is a key point, whose value
/// the line writes (ADR-257): one the highlight names, the first, the last,
/// or one of the lowest or the highest value.
fn is_key(rates: &[f64], named: &[usize], at: usize) -> bool {
    let lo = rates.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = rates.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    named.contains(&at)
        || at == 0
        || at + 1 == rates.len()
        || rates
            .get(at)
            .is_some_and(|r| r.total_cmp(&lo).is_eq() || r.total_cmp(&hi).is_eq())
}

/// Judges every `every`-th card of the sweep.
fn sweep(every: usize) -> Tally {
    let e = Engine::new().unwrap();
    let before = adr143();
    let mut t = Tally::default();
    let shapes = [
        "walk", "zigzag", "spike", "dip", "flat", "rise", "fall", "neg", "wide", "noise",
    ];
    let mut n_card = 0usize;
    for shape in shapes {
        for n in [2usize, 3, 5, 6, 8, 12, 16, 24, 36, 48, 60] {
            for seed in [1u64, 7, 42] {
                if seed != 1 && !matches!(shape, "walk" | "neg" | "wide" | "noise") {
                    continue;
                }
                let r = rates(shape, n, seed);
                let named: Vec<Vec<usize>> = vec![
                    vec![],
                    vec![n.saturating_sub(2)],
                    vec![n / 2],
                    vec![0],
                    if n >= 4 {
                        vec![n / 2, n / 2 + 1]
                    } else {
                        vec![]
                    },
                ];
                for (k, hl) in named.iter().enumerate() {
                    if k > 0 && hl.is_empty() {
                        continue;
                    }
                    for width in [432.0f32, 640.0, 856.0] {
                        for (series, big) in [(1, false), (2, false), (3, false), (2, true)] {
                            n_card += 1;
                            if !n_card.is_multiple_of(every) {
                                continue;
                            }
                            let tag = format!(
                                "{shape} n={n} seed={seed} named={hl:?} width={width} series={series} big={big}"
                            );
                            let json = card(&r, series, big, hl);
                            let Ok(intent) = tiles_intent::parse(&json.to_string()) else {
                                // Rates read as fractions of one are refused.
                                assert!(before[n_card - 1].is_none(), "{tag}: refused");
                                t.refused += 1;
                                continue;
                            };
                            let opts = Options {
                                width,
                                ..Options::default()
                            };
                            let s = e
                                .scene(&intent, &opts)
                                .unwrap_or_else(|err| panic!("{tag}: {err}"));
                            let (lines, cols, cats) =
                                (t.written, t.column_written, t.category_labels);
                            judge(&e, &s, &tag, &r, series, hl, &mut t);
                            let [was, was_cols, was_cats] = before[n_card - 1]
                                .unwrap_or_else(|| panic!("{tag}: refused under ADR-143"));
                            if t.category_labels - cats < was_cats {
                                t.fewer_category_labels += 1;
                                println!(
                                    "FEWER CATEGORY LABELS {tag}: {} of {was_cats}",
                                    t.category_labels - cats
                                );
                            }
                            // A line writes its key points only (ADR-257): it is
                            // short when it writes fewer than it did under
                            // ADR-143 or than it has key points, whichever is
                            // fewer.
                            let keys = (0..r.len()).filter(|&i| is_key(&r, hl, i)).count();
                            let owed = was.min(keys);
                            if t.written - lines < owed {
                                t.fewer_values += 1;
                                println!("FEWER VALUES {tag}: {} of {owed}", t.written - lines);
                            }
                            if t.column_written - cols < was_cols {
                                t.fewer_column_values += 1;
                                println!(
                                    "FEWER COLUMN VALUES {tag}: {} of {was_cols}",
                                    t.column_written - cols
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(before.len(), n_card, "a record for each card");
    println!("{t:#?}");
    t
}

/// Hard geometric invariants must stay zero on every card, and written-value
/// floors / residue ceilings guard against silent regressions. The floors and
/// ceilings were measured on the plain tokens, so only a build from source is
/// held to them; a design pack build is held to the invariants (ADR-174).
fn assert_sweep(t: &Tally, recorded: &Tally) {
    assert_eq!(
        [
            t.overlap,
            t.crossed,
            t.on_other,
            t.knockout_missing,
            t.grey_float,
            t.axis_missing,
            t.readback_faults,
            t.tick_faults,
            t.grid_strikes,
            t.column_faults,
            t.left_axis_mismatch,
            t.near_left_labels,
            t.wide_column_faults,
            t.off_key,
        ],
        [0; 14],
        "M22 sweep invariants violated: {t:#?}"
    );
    assert_eq!(
        t.named_missing_alone, 0,
        "M22: a named value is left out only beside another named or the last point: {t:#?}"
    );
    assert_eq!(
        (t.cards, t.refused),
        (recorded.cards, recorded.refused),
        "the sweep's cards"
    );
    if tiles_engine::SEAL_SOURCE != "assets" {
        println!(
            "M22: the written floors and residue ceilings are a plain-tokens record, \
             not checked on a build from {} (ADR-174)",
            tiles_engine::SEAL_SOURCE
        );
        return;
    }
    assert!(
        t.fewer_values <= recorded.fewer_values
            && t.fewer_column_values <= recorded.fewer_column_values
            && t.fewer_category_labels <= recorded.fewer_category_labels,
        "M22: no more cards than recorded write fewer line values, column values or category \
         labels than under ADR-143: {t:#?}"
    );
    assert!(
        t.written >= recorded.written && t.column_written >= recorded.column_written,
        "M22: at least the recorded line and column values are written: {t:#?}"
    );
    assert!(
        t.named_float <= recorded.named_float
            && t.named_missing <= recorded.named_missing
            && t.last_missing <= recorded.last_missing,
        "M22: no more of each residue than recorded: {t:#?}"
    );
}

#[test]
fn m22_every_seventh_card_of_the_sweep_holds_the_line_rules() {
    let t = sweep(7);
    assert_sweep(
        &t,
        &Tally {
            cards: SAMPLE_CARDS,
            refused: SAMPLE_REFUSED,
            written: SAMPLE_WRITTEN,
            column_written: SAMPLE_COLUMN_WRITTEN,
            named_float: SAMPLE_NAMED_FLOAT,
            named_missing: SAMPLE_NAMED_MISSING,
            last_missing: SAMPLE_LAST_MISSING,
            fewer_values: SAMPLE_FEWER.0,
            fewer_column_values: SAMPLE_FEWER.1,
            fewer_category_labels: SAMPLE_FEWER.2,
            ..Tally::default()
        },
    );
}

#[test]
#[ignore = "the whole 11,400-card sweep; the default run takes every seventh card"]
fn m22_every_card_of_the_sweep_holds_the_line_rules() {
    let t = sweep(1);
    assert_sweep(
        &t,
        &Tally {
            cards: 11_400,
            refused: 48,
            written: ALL_WRITTEN,
            column_written: ALL_COLUMN_WRITTEN,
            named_float: ALL_NAMED_FLOAT,
            named_missing: ALL_NAMED_MISSING,
            last_missing: ALL_LAST_MISSING,
            fewer_values: ALL_FEWER.0,
            fewer_column_values: ALL_FEWER.1,
            fewer_category_labels: ALL_FEWER.2,
            ..Tally::default()
        },
    );
}

// Measured at the head across the 1/7 sample (1,628 cards) and full sweep
// (11,400 cards): least written and most of each residue, and the cards
// writing fewer line values (than under ADR-143 or than their key points,
// whichever is fewer), column values and category labels than under
// ADR-143. Against ADR-143 the key values are 1,528 cards better and 67
// worse, each of the 67 one key point beside another placed first (ADR-257
// places named, last, first, lowest, highest). Measured on the plain tokens: a build from a design pack is not
// held to them (ADR-174).
const SAMPLE_CARDS: usize = 1_628;
const SAMPLE_REFUSED: usize = 7;
const SAMPLE_WRITTEN: usize = 10_348;
const SAMPLE_COLUMN_WRITTEN: usize = 11_708;
const SAMPLE_NAMED_FLOAT: usize = 132;
const SAMPLE_NAMED_MISSING: usize = 16;
const SAMPLE_LAST_MISSING: usize = 80;
const SAMPLE_FEWER: (usize, usize, usize) = (272, 64, 407);
const ALL_WRITTEN: usize = 72_176;
const ALL_COLUMN_WRITTEN: usize = 81_825;
const ALL_NAMED_FLOAT: usize = 945;
const ALL_NAMED_MISSING: usize = 92;
const ALL_LAST_MISSING: usize = 565;
const ALL_FEWER: (usize, usize, usize) = (1_943, 454, 2_885);
