//! Rule M22 over a sweep of generated bar-line cards (ADR-143, ADR-146):
//! ten line shapes, 2 to 60 categories, three widths, four column set-ups
//! and five highlight patterns, 11,400 cards. Each card is judged by this
//! file's own geometry, not the layout's: every line value is the nearest
//! label to its own point unless it is a named value (its accent ties it to
//! its point), no two words touch, the line takes an axis on the right
//! only where a value is left out, and that axis keeps its room. A card
//! that leaves a value out takes it unless the plot narrowed for it could
//! write other category labels, as `axis_costs_labels` checks for each, or
//! else its columns write their values and that plot could not keep their
//! width; each of the two is held to its own count recorded here. No card
//! writes fewer line values, column values or category labels than it did
//! under ADR-143 alone, as `bar_line_sweep_adr143.txt` records them, and no
//! line value stands within 8 px of a label of the columns' axis on the
//! left, as on 8 cards then.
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

/// What the sweep found. Every field but the counts of cards and values
/// is a fault, or a residue ADR-146 names.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tally {
    cards: usize,
    refused: usize,
    written: usize,
    /// The columns' values written.
    column_written: usize,
    /// Two line values touch.
    overlap: usize,
    /// The line runs through a value.
    crossed: usize,
    /// A value on a column, a column's value, the legend, an axis label or
    /// another point's dot, or off the card.
    on_other: usize,
    /// A grey value, the last's or any other, nearer another point than
    /// its own.
    grey_float: usize,
    /// A named value nearer another point than its own (allowed: its
    /// accent ties it to its point).
    named_float: usize,
    /// A named value left out (allowed only beside another named or the
    /// last point, whose value takes its place).
    named_missing: usize,
    /// A named value left out with no named or last neighbour.
    named_missing_alone: usize,
    /// The last value left out (allowed: it reads from the right axis where
    /// the card takes one).
    last_missing: usize,
    /// A value left out and an axis on the right of one tick, or of none
    /// where the card withholds it for neither reason `axis_withheld` and
    /// `axis_withheld_columns` name.
    axis_missing: usize,
    /// A card that takes an axis on the right.
    axis: usize,
    /// A value left out and no axis on the right where the plot narrowed for
    /// the axis would write other category labels, as `axis_costs_labels`
    /// finds (allowed: the card keeps the whole plot, as under ADR-143).
    axis_withheld: usize,
    /// A value left out and no axis on the right where the narrowed plot
    /// costs no category label but the columns write their values (allowed:
    /// the narrowed plot could not keep their width, and the card keeps the
    /// whole plot, as under ADR-143).
    axis_withheld_columns: usize,
    /// Every value written and still an axis on the right.
    axis_needless: usize,
    /// A tick on the right under 16 px right of a written value, on
    /// another word or mark, or off the card.
    tick_faults: usize,
    /// A gridline running through a written line value.
    grid_strikes: usize,
    /// A card writing fewer line values than under ADR-143.
    fewer_values: usize,
    /// A card writing fewer column values than under ADR-143.
    fewer_column_values: usize,
    /// Two column values side by side overlapping by more than ADR-143's
    /// 2 px allowance.
    column_overlap: usize,
    /// The category labels written under the plot.
    category_labels: usize,
    /// A card writing fewer category labels than under ADR-143.
    fewer_category_labels: usize,
    /// A card with a line value within 8 px of a label of the columns' axis
    /// on the left, across and down.
    near_left_labels: usize,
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

#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // One judge: its geometry reads top to bottom, with x, y and sizes as short names, as the layouts do.
fn judge(e: &Engine, s: &Scene, tag: &str, named: &[usize], t: &mut Tally) -> bool {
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
        .chain(columns.iter().copied())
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
    if let Some((_, b, text)) = values
        .iter()
        .find(|(_, b, _)| left_labels.iter().any(|l| hit(*b, *l, -8.0)))
    {
        t.near_left_labels += 1;
        println!("NEAR A LEFT LABEL {tag}: {text} at {b:?}");
    }
    for (n, a) in column_values.iter().enumerate() {
        for b in &column_values[n + 1..] {
            let across = a.2.min(b.2) - a.0.max(b.0);
            if a.1 < b.3 && b.1 < a.3 && across > 2.0 + 0.01 {
                t.column_overlap += 1;
                println!("COLUMN VALUES OVERLAP {tag}: {across} px");
            }
        }
    }
    let last = points.len().saturating_sub(1);
    let is_named = |at: usize| named.contains(&at);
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
                println!("NAMED LEFT OUT ALONE {tag}: point {at}");
            }
        } else if at == last {
            t.last_missing += 1;
        }
    }
    for (n, (at, b, text)) in values.iter().enumerate() {
        let (px, py, _) = points[*at];
        let (cx, cy) = (f32::midpoint(b.0, b.2), f32::midpoint(b.1, b.3));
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

    // The axis on the right.
    let ticks: Vec<B> = s
        .part(Part::AxisLabel)
        .filter(|i| i.text().is_some() && ink(e, i).0 >= s.plot.right)
        .map(|i| ink(e, i))
        .collect();
    let unwritten = values.len() < points.len();
    if !ticks.is_empty() {
        t.axis += 1;
    }
    if unwritten && ticks.len() == 1 {
        t.axis_missing += 1;
        println!("NO AXIS {tag}");
    }
    if !unwritten && !ticks.is_empty() {
        t.axis_needless += 1;
        println!("NEEDLESS AXIS {tag}");
    }
    for (k, tb) in ticks.iter().enumerate() {
        let near = values.iter().any(|(_, b, _)| tb.0 - b.2 < 16.0 - 0.01);
        let on = others
            .iter()
            .filter(|o| o.0 < s.plot.right)
            .any(|o| hit(*tb, *o, 0.0))
            || ticks[k + 1..].iter().any(|o| hit(*tb, *o, -1.0));
        let off =
            tb.0 < s.card.left || tb.2 > s.card.right || tb.1 < s.card.top || tb.3 > s.card.bottom;
        if near || on || off {
            t.tick_faults += 1;
            println!("TICK {tag}: {tb:?}");
        }
    }
    for g in s.part(Part::Grid) {
        if let Shape::Line { points: gp, .. } = &g.shape
            && gp.len() == 2
            && (gp[0].1 - gp[1].1).abs() < 0.01
        {
            let (gy, a, b) = (gp[0].1, gp[0].0.min(gp[1].0), gp[0].0.max(gp[1].0));
            for (at, lb, _) in &values {
                let h = lb.3 - lb.1;
                if gy > lb.1 - 0.25 * h && gy < lb.3 + 0.3 * h && a < lb.2 && lb.0 < b {
                    t.grid_strikes += 1;
                    println!("GRID STRIKE {tag}: y {gy} through the value of point {at}");
                }
            }
        }
    }
    unwritten && ticks.is_empty()
}

/// The card `v` with its line at 5% on its first and last category alone,
/// and nothing named: two values that always fit, so it keeps the whole
/// plot, laid out as `v`'s.
fn ends_only(v: &serde_json::Value) -> tiles_intent::Intent {
    let mut twin = v.clone();
    twin.as_object_mut().unwrap().remove("highlight");
    let rows = twin["data"]["rows"].as_array_mut().unwrap();
    let last = rows.len() - 1;
    for (i, row) in rows.iter_mut().enumerate() {
        let row = row.as_object_mut().unwrap();
        if i == 0 || i == last {
            row.insert("rate".into(), 5.0.into());
        } else {
            row.remove("rate");
        }
    }
    tiles_intent::parse(&twin.to_string()).unwrap()
}

/// Whether the plot narrowed for the line's axis could write other
/// category labels than the whole plot of `v` at `width`: as the plot of the
/// card's twin `ends_only` on a card narrower by the most room ADR-146 lets
/// the axis take. That room is its ticks' width and padding, or as far as
/// keeps them 16 px right of every value written, a value reaching at most
/// half its width past the last point; a tick is taken as no wider than the
/// widest line value `s` writes.
fn axis_costs_labels(e: &Engine, s: &Scene, v: &serde_json::Value, width: f32) -> bool {
    let widest = s
        .part(Part::Value)
        .filter(|i| i.text().is_some_and(|t| t.ends_with('%')))
        .map(|i| {
            let b = ink(e, i);
            b.2 - b.0
        })
        .fold(0.0, f32::max);
    let room = widest + e.tokens().marks.label_padding.max(widest / 2.0 + 16.0);
    let twin = ends_only(v);
    let labels = |width: f32| -> Vec<String> {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&twin, &opts).unwrap();
        s.part(Part::AxisLabel)
            .filter(|i| i.text().is_some() && ink(e, i).1 >= s.plot.bottom)
            .map(|i| i.text().unwrap().to_string())
            .collect()
    };
    labels(width - room) != labels(width)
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
                            if judge(&e, &s, &tag, hl, &mut t) {
                                if axis_costs_labels(&e, &s, &json, width) {
                                    t.axis_withheld += 1;
                                    println!("AXIS WITHHELD {tag}");
                                } else if t.column_written > cols {
                                    t.axis_withheld_columns += 1;
                                    println!("AXIS WITHHELD FOR THE COLUMNS {tag}");
                                } else {
                                    t.axis_missing += 1;
                                    println!("NO AXIS {tag}");
                                }
                            }
                            let [was, was_cols, was_cats] = before[n_card - 1]
                                .unwrap_or_else(|| panic!("{tag}: refused under ADR-143"));
                            if t.category_labels - cats < was_cats {
                                t.fewer_category_labels += 1;
                                println!(
                                    "FEWER CATEGORY LABELS {tag}: {} of {was_cats}",
                                    t.category_labels - cats
                                );
                            }
                            if t.written - lines < was {
                                t.fewer_values += 1;
                                println!("FEWER VALUES {tag}: {} of {was}", t.written - lines);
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

/// The faults the sweep must never find, and the residues ADR-146 names
/// held to what it records: as many values written at least, and no more
/// of each residue.
fn assert_sweep(t: &Tally, recorded: &Tally) {
    assert_eq!(
        (
            t.overlap,
            t.crossed,
            t.on_other,
            t.grey_float,
            t.axis_missing,
            t.tick_faults,
            t.grid_strikes,
            t.column_overlap
        ),
        (0, 0, 0, 0, 0, 0, 0, 0),
        "M22: no two words touch, no two column values overlap past ADR-143's 2 px, no grey value reads as another point's, the right axis has two ticks or more where it is taken, is withheld only where it would cost the columns' width or a category label, and keeps its room: {t:#?}"
    );
    assert_eq!(
        t.named_missing_alone, 0,
        "M22: a named value is left out only beside another named or the last point: {t:#?}"
    );
    assert_eq!(
        (
            t.fewer_values,
            t.fewer_column_values,
            t.fewer_category_labels
        ),
        (0, 0, 0),
        "M22: no card writes fewer line values, column values or category labels than under ADR-143: {t:#?}"
    );
    assert_eq!(
        t.near_left_labels, 0,
        "M22: no line value stands within 8 px of a left-axis label (8 cards under ADR-143): {t:#?}"
    );
    assert_eq!(
        (t.cards, t.refused),
        (recorded.cards, recorded.refused),
        "the sweep's cards"
    );
    assert!(
        t.written >= recorded.written
            && t.column_written >= recorded.column_written
            && t.axis >= recorded.axis,
        "M22: at least the values and right axes ADR-146 records are written: {t:#?}"
    );
    assert!(
        t.named_float <= recorded.named_float
            && t.named_missing <= recorded.named_missing
            && t.last_missing <= recorded.last_missing
            && t.axis_needless <= recorded.axis_needless
            && t.axis_withheld <= recorded.axis_withheld
            && t.axis_withheld_columns <= recorded.axis_withheld_columns,
        "M22: no more of each residue than ADR-146 records: {t:#?}"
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
            axis_needless: SAMPLE_AXIS_NEEDLESS,
            axis_withheld: SAMPLE_AXIS_WITHHELD,
            axis_withheld_columns: SAMPLE_AXIS_WITHHELD_COLUMNS,
            axis: SAMPLE_AXIS,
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
            axis_needless: ALL_AXIS_NEEDLESS,
            axis_withheld: ALL_AXIS_WITHHELD,
            axis_withheld_columns: ALL_AXIS_WITHHELD_COLUMNS,
            axis: ALL_AXIS,
            ..Tally::default()
        },
    );
    // Before ADR-146 the same cards wrote 105,604 line values.
    assert!(t.written >= 105_604, "M22: the axis takes no value away");
}

// Measured at the head, as least written and most of each residue; see
// ADR-146.
const SAMPLE_CARDS: usize = 1_628;
const SAMPLE_REFUSED: usize = 7;
const SAMPLE_WRITTEN: usize = 21_982;
const SAMPLE_COLUMN_WRITTEN: usize = 6_851;
const SAMPLE_NAMED_FLOAT: usize = 56;
const SAMPLE_NAMED_MISSING: usize = 19;
const SAMPLE_LAST_MISSING: usize = 19;
const SAMPLE_AXIS_NEEDLESS: usize = 1;
const SAMPLE_AXIS_WITHHELD: usize = 324;
const SAMPLE_AXIS_WITHHELD_COLUMNS: usize = 1;
const SAMPLE_AXIS: usize = 282;
const ALL_WRITTEN: usize = 153_755;
const ALL_COLUMN_WRITTEN: usize = 48_048;
const ALL_NAMED_FLOAT: usize = 378;
const ALL_NAMED_MISSING: usize = 137;
const ALL_LAST_MISSING: usize = 137;
const ALL_AXIS_NEEDLESS: usize = 4;
const ALL_AXIS_WITHHELD: usize = 2_274;
const ALL_AXIS_WITHHELD_COLUMNS: usize = 4;
const ALL_AXIS: usize = 2_027;
