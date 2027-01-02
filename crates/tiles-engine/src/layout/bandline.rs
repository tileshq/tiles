//! The band line: a middle line over time inside a darker inner band and a
//! lighter outer band (ADR-165).

use skia_safe::Rect;
use tiles_intent::{Intent, IntentError};

use super::barline::segment_hits_rect;
use super::boxes::quantile;
use super::{Ctx, LABEL_SHARE, MIDDLE, PAD, Under, spread_round};
use crate::format::NumberFormat;
use crate::scale::{Linear, nice, points};
use crate::scene::{Anchor, Emphasis, Grow, Item, Part, PathOp, Shape};

/// The outer and inner bands' strength over the card: the accent, light
/// enough that the line reads on top and the inner band reads darker where
/// it lies over the outer one (playbook M4, M16).
const OUTER_OPACITY: f32 = 0.2;
const INNER_OPACITY: f32 = 0.35;

/// The stretch of the outer band past the target, in the named colour.
const PAST_OPACITY: f32 = 0.6;

/// Space between the plot's end and the band names.
const END_LABEL_GAP: f32 = 6.0;

/// The percentiles Tiles computes from one row per value: the outer band,
/// the inner band and the line.
const OUTER: (f64, f64) = (0.05, 0.95);
const INNER: (f64, f64) = (0.25, 0.75);
const MID: f64 = 0.5;

/// One period's bounds and the rows they come from.
struct Window {
    label: String,
    rows: Vec<usize>,
    lo: f64,
    hi: f64,
    mid: f64,
    inner: Option<(f64, f64)>,
}

/// What the line and the bands are called at their right ends.
struct Names {
    outer: String,
    inner: Option<String>,
    mid: String,
}

/// Whether the intent sends one row per value in y for Tiles to summarise,
/// rather than each period's bounds in lo and hi with its line in y.
fn computed(intent: &Intent) -> bool {
    intent.column("lo").is_none() && intent.column("hi").is_none()
}

/// The periods in the order sent, each with its bounds: computed from its
/// values as box-plot computes its quartiles, or read from its row.
fn windows(c: &Ctx) -> (Vec<Window>, Names) {
    let intent = c.intent;
    let x = c.col("x").unwrap_or(0);
    let num = |role: &str, r: usize| c.col(role).and_then(|i| intent.table.rows[r][i].number());
    if computed(intent) {
        let mut out: Vec<(String, Vec<usize>, Vec<f64>)> = Vec::new();
        for (r, row) in intent.table.rows.iter().enumerate() {
            let Some(v) = num("y", r) else { continue };
            let label = row[x].label();
            match out.iter_mut().find(|w| w.0 == label) {
                Some(w) => {
                    w.1.push(r);
                    w.2.push(v);
                }
                None => out.push((label, vec![r], vec![v])),
            }
        }
        let windows = out
            .into_iter()
            .map(|(label, rows, mut values)| {
                values.sort_by(f64::total_cmp);
                Window {
                    label,
                    rows,
                    lo: quantile(&values, OUTER.0),
                    hi: quantile(&values, OUTER.1),
                    mid: quantile(&values, MID),
                    inner: Some((quantile(&values, INNER.0), quantile(&values, INNER.1))),
                }
            })
            .collect();
        let names = Names {
            outer: "p5–p95".into(),
            inner: Some("p25–p75".into()),
            mid: "p50".into(),
        };
        return (windows, names);
    }
    let windows = (0..intent.table.rows.len())
        .filter_map(|r| {
            Some(Window {
                label: intent.table.rows[r][x].label(),
                rows: vec![r],
                lo: num("lo", r)?,
                hi: num("hi", r)?,
                mid: num("y", r)?,
                inner: num("inner_lo", r).zip(num("inner_hi", r)),
            })
        })
        .collect();
    // A column whose name shows nothing names nothing (ADR-085).
    let shown = |role: &str| super::shown_column(intent, role).unwrap_or_default();
    let pair = |a: &str, b: &str| {
        let (a, b) = (shown(a), shown(b));
        if a.is_empty() || b.is_empty() {
            String::new()
        } else {
            format!("{a}–{b}")
        }
    };
    let names = Names {
        outer: pair("lo", "hi"),
        inner: c.col("inner_lo").map(|_| pair("inner_lo", "inner_hi")),
        mid: shown("y"),
    };
    (windows, names)
}

/// A band line takes y alone, one row per value for Tiles to compute each
/// period's percentiles, or y as the line with lo and hi (and `inner_lo` and
/// `inner_hi`) in one row per period, nested in order (playbook M16), over
/// at least two periods.
pub(super) fn check(intent: &Intent) -> Result<(), IntentError> {
    match (intent.column("lo"), intent.column("hi")) {
        (Some(_), None) => return Err(needs("an outer", "lo", "hi")),
        (None, Some(_)) => return Err(needs("an outer", "hi", "lo")),
        _ => {}
    }
    match (intent.column("inner_lo"), intent.column("inner_hi")) {
        (Some(_), None) => return Err(needs("an inner", "inner_lo", "inner_hi")),
        (None, Some(_)) => return Err(needs("an inner", "inner_hi", "inner_lo")),
        _ => {}
    }
    let x = intent.column("x");
    if computed(intent) {
        if let Some(k) = ["inner_lo", "inner_hi"]
            .into_iter()
            .find(|k| intent.column(k).is_some())
        {
            return Err(IntentError::new(
                format!("fields.{k}"),
                "needs lo and hi: with y alone, Tiles computes the bands from its values",
                format!("drop {k} to have Tiles compute the percentiles, or add lo and hi"),
            ));
        }
        let y = intent.column("y");
        let mut periods: Vec<String> = Vec::new();
        for row in &intent.table.rows {
            if let (Some(x), Some(y)) = (x, y)
                && row[y].number().is_some()
            {
                let l = row[x].label();
                if !periods.contains(&l) {
                    periods.push(l);
                }
            }
        }
        return two_periods(periods.len());
    }
    let named: Vec<&str> = ["lo", "inner_lo", "y", "inner_hi", "hi"]
        .into_iter()
        .filter(|k| intent.column(k).is_some())
        .collect();
    let mut periods: Vec<String> = Vec::new();
    for (r, row) in intent.table.rows.iter().enumerate() {
        let num = |k: &str| intent.column(k).and_then(|c| row[c].number());
        if let Some(x) = x {
            let l = row[x].label();
            if periods.contains(&l) {
                return Err(IntentError::new(
                    format!("data.rows[{r}]"),
                    "repeats the period of an earlier row, and percentiles cannot be added",
                    "send one row per period, or drop lo and hi and send one row per value in y",
                ));
            }
            periods.push(l);
        }
        if let Some(k) = named.iter().find(|k| num(k).is_none()) {
            return Err(IntentError::new(
                format!("data.rows[{r}]"),
                format!("has no number for {k}"),
                format!("fill {k} in every row, or leave the period out"),
            ));
        }
        // Each bound in order, low to high: the inner band and the line
        // nest inside the outer band, the line inside the inner band.
        for pair in named.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if let (Some(va), Some(vb)) = (num(a), num(b))
                && va > vb
            {
                return Err(IntentError::new(
                    format!("data.rows[{r}]"),
                    format!("{a} is above {b}"),
                    "send each period's bounds in order, lo up to hi with y between, as the bands nest",
                ));
            }
        }
    }
    two_periods(periods.len())
}

/// The refusal for one end of a band without the other.
fn needs(band: &str, has: &str, needs: &str) -> IntentError {
    IntentError::new(
        format!("fields.{has}"),
        format!("{band} band needs {needs} as well as {has}"),
        format!("add \"{needs}\": \"<column>\" to fields, or drop {has}"),
    )
}

/// A line over time needs two periods.
fn two_periods(n: usize) -> Result<(), IntentError> {
    if n < 2 {
        return Err(IntentError::new(
            "data.rows",
            "band-line needs at least two periods in x",
            "add rows for a second period, or use range-bands for one period",
        ));
    }
    Ok(())
}

/// An item that draws a row without hover text of its own, as a line or a
/// band does: each period's point carries the hover.
trait Row {
    fn row(self, row: usize) -> Self;
}

impl Row for Item {
    fn row(mut self, row: usize) -> Self {
        self.datum = Some(row);
        self
    }
}

/// A filled band between an upper and a lower edge, each left to right.
fn band(upper: &[(f32, f32)], lower: &[(f32, f32)]) -> Shape {
    let mut ops = Vec::with_capacity(upper.len() + lower.len() + 1);
    for (i, &(x, y)) in upper.iter().enumerate() {
        ops.push(if i == 0 {
            PathOp::Move(x, y)
        } else {
            PathOp::Line(x, y)
        });
    }
    for &(x, y) in lower.iter().rev() {
        ops.push(PathOp::Line(x, y));
    }
    ops.push(PathOp::Close);
    Shape::Path { ops }
}

/// The stretches where `hi` passes `target`, each as the band between
/// `hi` and the higher of `lo` and the target, cut where `hi` crosses the
/// target: (x, hi, lo) at each period and crossing, and the period with the
/// highest `hi`.
#[allow(clippy::type_complexity)] // A list of runs of points.
fn past(xs: &[f32], wins: &[Window], target: f64) -> Vec<(Vec<(f32, f64, f64)>, usize)> {
    let mut runs: Vec<(Vec<(f32, f64, f64)>, usize)> = Vec::new();
    let mut open = false;
    for i in 0..wins.len() {
        let w = &wins[i];
        let above = w.hi > target;
        if i > 0 {
            let p = &wins[i - 1];
            let was = p.hi > target;
            if was != above {
                // Where hi crosses the target between the two periods.
                let t = ((target - p.hi) / (w.hi - p.hi)).clamp(0.0, 1.0);
                #[allow(clippy::cast_possible_truncation)] // A share of one.
                let at = xs[i - 1] + (xs[i] - xs[i - 1]) * t as f32;
                let lo = p.lo + (w.lo - p.lo) * t;
                if above {
                    runs.push((vec![(at, target, lo.max(target))], i));
                    open = true;
                } else if let Some(run) = runs.last_mut() {
                    run.0.push((at, target, lo.max(target)));
                    open = false;
                }
            }
        }
        if above {
            if !open {
                runs.push((Vec::new(), i));
                open = true;
            }
            if let Some(run) = runs.last_mut() {
                run.0.push((xs[i], w.hi, w.lo.max(target)));
                if w.hi > wins[run.1].hi {
                    run.1 = i;
                }
            }
        }
    }
    runs
}

/// Where a named point's value is written: over the point, as on a line,
/// unless the line runs through that spot, as it does where the line climbs
/// steeply from the point; then over it to the left or right, under it, or
/// beside it, the first spot whose text keeps `clear` from every segment of
/// `path` and stays between `left` and `right` (playbook M4). The text's
/// box reaches 0.75 of its size above its baseline and 0.2 below. Returns
/// the text's x, its baseline and its anchor. A labelled area's named
/// value takes its spot the same way.
pub(super) fn clear_of_line(
    path: &[(f32, f32)],
    (px, py): (f32, f32),
    width: f32,
    size: f32,
    gap: f32,
    clear: f32,
    (left, right): (f32, f32),
) -> (f32, f32, Anchor) {
    let over = py - gap + (MIDDLE * size).round();
    let under = py + gap + (MIDDLE * size).round();
    let level = py + (MIDDLE * size).round();
    let spots = [
        (px, over, Anchor::Middle),
        (px - gap * 0.5, over, Anchor::End),
        (px + gap * 0.5, over, Anchor::Start),
        (px, under, Anchor::Middle),
        (px - gap * 0.5, under, Anchor::End),
        (px + gap * 0.5, under, Anchor::Start),
        (px - gap, level, Anchor::End),
        (px + gap, level, Anchor::Start),
    ];
    let boxed = |&(x, y, anchor): &(f32, f32, Anchor)| {
        let l = match anchor {
            Anchor::Start => x,
            Anchor::Middle => x - width / 2.0,
            Anchor::End => x - width,
        };
        Rect::from_ltrb(l, y - 0.75 * size, l + width, y + 0.2 * size)
    };
    spots
        .iter()
        .find(|s| {
            let b = boxed(s);
            let b = Rect::from_ltrb(
                b.left - clear,
                b.top - clear,
                b.right + clear,
                b.bottom + clear,
            );
            b.left >= left
                && b.right <= right
                && !path
                    .windows(2)
                    .any(|seg| segment_hits_rect(seg[0], seg[1], b))
        })
        .copied()
        .unwrap_or(spots[0])
}

/// A middle line across ordered periods in the accent, inside a darker
/// inner band and a lighter outer band in the accent at low strength, the
/// three named at their right ends; a target draws a dashed rule, and the
/// stretch of the outer band past it takes the named colour, red only for
/// a bad finding, with its peak written over it (playbook K2, M4, M16).
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn bandline(c: &mut Ctx) -> f32 {
    let (wins, names) = windows(c);
    let target = c.intent.target.as_ref().map(|t| t.value);
    let values: Vec<f64> = wins
        .iter()
        .flat_map(|w| {
            [Some(w.lo), Some(w.hi), Some(w.mid)]
                .into_iter()
                .chain(w.inner.map(|i| Some(i.0)))
                .chain(w.inner.map(|i| Some(i.1)))
                .flatten()
        })
        .collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let reach: Vec<f64> = values.iter().copied().chain(target).collect();
    let min = reach.iter().copied().fold(f64::INFINITY, f64::min);
    let max = reach.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // From zero when the values sit well above it, as latencies do.
    let from = if min >= 0.0 && min <= max / 2.0 {
        0.0
    } else {
        min
    };
    let h = c.plot_height(c.t.marks.plot_height);
    let count = (h / c.t.marks.tick_spacing).ceil();
    let (lo, hi) = nice(from, max, f64::from(count));
    let tick_w = c.tick_label_width(lo, hi, count);
    let left = c.left + PAD + tick_w + c.t.marks.label_padding;

    // The bands and the line are named at their right ends, cut to fit a
    // narrow card, with the target's text beside its rule.
    let ls = c.label_style();
    let named_style = ls.with_weight(600);
    let mut texts = vec![names.outer.clone()];
    texts.extend(names.inner.clone());
    let band_texts = c.fit_all(&texts, ls, LABEL_SHARE / 2.0);
    let mid_text = c
        .fit_all(
            std::slice::from_ref(&names.mid),
            named_style,
            LABEL_SHARE / 2.0,
        )
        .remove(0);
    let target_text = c.target_text(&nf);
    let name_room = band_texts
        .iter()
        .map(|t| c.width_of(t, ls))
        .chain([c.width_of(&mid_text, named_style)])
        .fold(0.0, f32::max)
        + END_LABEL_GAP;
    let right = (c.left + c.width - PAD - name_room.max(c.target_room(&nf))).max(left + 1.0);

    let vs = c.value_style();
    let crossed = target.is_some_and(|t| wins.iter().any(|w| w.hi > t));
    // Room over the plot for the peak written above the stretch past the
    // target, and for the top tick label.
    let over = if crossed {
        vs.size + c.t.marks.value_offset
    } else {
        (ls.size * 0.5).ceil()
    };
    let top = c.top + PAD + over;
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: top + h,
        r1: top,
    };
    c.y_axis(&y, Some(count), left, right);
    let xs = points(wins.len(), left, right, 0.0);
    let at = |i: usize, v: f64| (xs[i], y.map(v));
    let accent = (Emphasis::Accent, c.pal.accent);

    let upper: Vec<(f32, f32)> = wins.iter().enumerate().map(|(i, w)| at(i, w.hi)).collect();
    let lower: Vec<(f32, f32)> = wins.iter().enumerate().map(|(i, w)| at(i, w.lo)).collect();
    c.items.push(
        Item::new(
            Part::Mark,
            band(&upper, &lower),
            accent.0,
            accent.1.with_opacity(OUTER_OPACITY),
        )
        .row(wins[0].rows[0])
        .grow(Grow::Wipe),
    );
    if wins.iter().all(|w| w.inner.is_some()) {
        #[allow(clippy::type_complexity)] // Two edges of points.
        let (upper, lower): (Vec<(f32, f32)>, Vec<(f32, f32)>) = wins
            .iter()
            .enumerate()
            .filter_map(|(i, w)| w.inner.map(|(a, b)| (at(i, b), at(i, a))))
            .unzip();
        c.items.push(
            Item::new(
                Part::Mark,
                band(&upper, &lower),
                accent.0,
                accent.1.with_opacity(INNER_OPACITY),
            )
            .row(wins[0].rows[0])
            .grow(Grow::Wipe),
        );
    }
    let mut peak: Option<(f32, f64)> = None;
    if let Some(t) = target {
        let (e, col) = c.named();
        for (run, top_at) in past(&xs, &wins, t) {
            if run.len() < 2 {
                continue;
            }
            let upper: Vec<(f32, f32)> = run.iter().map(|&(x, a, _)| (x, y.map(a))).collect();
            let lower: Vec<(f32, f32)> = run.iter().map(|&(x, _, b)| (x, y.map(b))).collect();
            c.items.push(
                Item::new(
                    Part::Mark,
                    band(&upper, &lower),
                    e,
                    col.with_opacity(PAST_OPACITY),
                )
                .row(wins[top_at].rows[0])
                .highlighted(true)
                .grow(Grow::Wipe),
            );
            if peak.is_none_or(|(_, v)| wins[top_at].hi > v) {
                peak = Some((xs[top_at], wins[top_at].hi));
            }
        }
    }
    let line: Vec<(f32, f32)> = wins.iter().enumerate().map(|(i, w)| at(i, w.mid)).collect();
    // The line as drawn, which a written value keeps clear of.
    let path = line.clone();
    c.items.push(
        Item::new(
            Part::Mark,
            Shape::Line {
                points: line,
                width: c.t.marks.line_width,
            },
            accent.0,
            accent.1,
        )
        .row(wins[0].rows[0])
        .grow(Grow::Wipe),
    );
    // Each period carries its hover; a period the title names takes a
    // point in the named colour with its middle value written over it.
    for (i, w) in wins.iter().enumerate() {
        let or = |name: &str, word: &str| {
            if name.is_empty() {
                word.to_string()
            } else {
                name.to_string()
            }
        };
        let mut tip = vec![
            w.label.clone(),
            format!("{}: {}", or(&names.mid, "Line"), nf.format(w.mid)),
        ];
        if let (Some(n), Some((a, b))) = (&names.inner, w.inner) {
            tip.push(format!(
                "{}: {} to {}",
                or(n, "Inner band"),
                nf.format(a),
                nf.format(b)
            ));
        }
        tip.push(format!(
            "{}: {} to {}",
            or(&names.outer, "Outer band"),
            nf.format(w.lo),
            nf.format(w.hi)
        ));
        if computed(c.intent) {
            let n = w.rows.len();
            tip.push(format!("{n} value{}", if n == 1 { "" } else { "s" }));
        }
        let tip = tip.join("\n");
        let (px, py) = at(i, w.mid);
        let named = c.is_highlight(&w.label);
        if !named {
            let shape = Shape::Circle {
                cx: px,
                cy: py,
                r: c.t.marks.point_radius,
            };
            c.items
                .push(Item::new(Part::Hit, shape, accent.0, accent.1).datum(w.rows[0], tip));
            continue;
        }
        let (e, col) = c.named();
        let shape = Shape::Circle {
            cx: px,
            cy: py,
            r: c.t.marks.point_radius_highlight,
        };
        c.items.push(
            Item::new(Part::Mark, shape, e, col)
                .datum(w.rows[0], tip)
                .highlighted(true)
                .grow(Grow::Fade),
        );
        let fade = c.items.len();
        let text = nf.format(w.mid);
        let (x, y, anchor) = clear_of_line(
            &path,
            (px, py),
            c.width_of(&text, vs),
            vs.size,
            c.t.marks.point_radius_highlight + c.t.marks.value_offset,
            c.t.marks.line_width / 2.0 + 1.0,
            (left, right),
        );
        c.text(Part::Value, text, x, y, vs, anchor, (e, col));
        c.items[fade].grow = Grow::Fade;
    }
    if let Some((px, v)) = peak {
        let text = nf.format(v);
        let half = c.width_of(&text, vs) / 2.0;
        let fade = c.items.len();
        c.text(
            Part::Value,
            text,
            px.min(right - half).max(left + half),
            y.map(v) - c.t.marks.value_offset,
            vs,
            Anchor::Middle,
            c.named(),
        );
        c.items[fade].grow = Grow::Fade;
    }

    // The names at the right ends: the outer band's over the line, the inner
    // band's under it, the line's at its end, and the target's at its rule,
    // pushed apart so none touch; the named line's name stays at its end
    // (ADR-257).
    let last = wins.len() - 1;
    let end = &wins[last];
    let mut ends: Vec<(usize, f32)> = vec![(
        0,
        y.map(f64::midpoint(end.hi, end.inner.map_or(end.mid, |i| i.1))),
    )];
    if let Some((a, _)) = end.inner.filter(|_| band_texts.len() > 1) {
        ends.push((1, y.map(f64::midpoint(end.mid, a))));
    }
    ends.push((2, y.map(end.mid)));
    let rule = target.map(|t| y.map(t));
    if let Some(ty) = rule {
        ends.push((3, ty));
    }
    spread_round(
        &mut ends,
        &[2],
        ls.size + 2.0,
        (top + ls.size * 0.5, top + h),
    );
    for &(k, yy) in &ends {
        let baseline = yy + (MIDDLE * ls.size).round();
        // A name that shows nothing is not written.
        let blank = match k {
            0 | 1 => band_texts[k].is_empty(),
            2 => mid_text.is_empty(),
            _ => false,
        };
        if blank {
            continue;
        }
        match k {
            0 | 1 => {
                let fade = c.items.len();
                c.text(
                    Part::Legend,
                    band_texts[k].clone(),
                    right + END_LABEL_GAP,
                    baseline,
                    ls,
                    Anchor::Start,
                    (Emphasis::Muted, c.pal.muted),
                );
                c.items[fade].grow = Grow::Fade;
            }
            2 => {
                let fade = c.items.len();
                c.text(
                    Part::Legend,
                    mid_text.clone(),
                    right + END_LABEL_GAP,
                    baseline,
                    named_style,
                    Anchor::Start,
                    accent,
                );
                c.items[fade].grow = Grow::Fade;
            }
            _ => {
                if let (Some(text), Some(ty)) = (target_text.clone(), rule) {
                    c.target_rule(text, ty, (left, right), baseline);
                }
            }
        }
    }
    let bottom = top + h;
    c.plot = Rect::from_ltrb(left, top, right, bottom);
    let labels: Vec<(String, f32)> = wins.iter().map(|w| w.label.clone()).zip(xs).collect();
    let below = c.bottom_labels(&labels, bottom, Under::Points);
    bottom + below + PAD - c.top
}
