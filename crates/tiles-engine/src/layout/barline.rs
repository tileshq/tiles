//! Columns side by side per category under a line of a second measure on
//! its own scale.

use skia_safe::Rect;

use super::{Cells, Ctx, MIDDLE, PAD, Swatch, Under, f, series_colors};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};

/// The height the line's points span, as a share of the plot's height.
const LINE_BAND: f32 = 0.24;
/// Space between the line's lowest point and the values over the columns.
const LINE_GAP: f32 = 10.0;
/// Least space between two of the line's values set side by side.
const LINE_LABEL_GAP: f32 = 4.0;
/// Least space between a line's value and the line under it.
const LINE_LABEL_CLEAR: f32 = 2.0;
/// The share of each category's band its columns leave empty, between
/// groups.
const GROUP_PADDING: f32 = 0.2;
/// Least space between two of the line's ticks on the right, in lines of
/// their type.
const LINE_TICK_LINES: f32 = 1.5;
/// Least space across between the ticks on the right and the values
/// written over the line, so a tick and a value never read as one.
const LINE_TICK_CLEAR: f32 = 16.0;

/// The categories in data order, the series that hold a column value in
/// it, and each category's line value with the rows that give it.
pub(super) struct Rows {
    pub xs: Vec<String>,
    pub series: Vec<String>,
    /// `columns[x][series]`: the column's sum and its rows.
    pub columns: Cells,
    /// `line[x]`: the line's value and the rows that give it.
    pub line: Vec<Option<(f64, Vec<usize>)>>,
}

/// Reads the rows: a category is any row's `x`, a series is the `series` of
/// a row with a `y` number, and the line takes the value the category's
/// rows give it, which validation holds to one per category.
pub(super) fn read(c: &Ctx) -> Rows {
    let rows = &c.intent.table.rows;
    let xc = c.col("x").unwrap_or(0);
    let yc = c.col("y").unwrap_or(0);
    let lc = c.col("line").unwrap_or(0);
    let sc = c.col("series");
    let xs = c.distinct("x");
    let mut series: Vec<String> = Vec::new();
    for row in rows.iter().filter(|r| r[yc].number().is_some()) {
        let l = sc.map_or_else(|| c.column_name("y"), |s| row[s].label());
        if !series.contains(&l) {
            series.push(l);
        }
    }
    let mut columns: Cells = vec![vec![None; series.len()]; xs.len()];
    let mut line: Vec<Option<(f64, Vec<usize>)>> = vec![None; xs.len()];
    for (r, row) in rows.iter().enumerate() {
        let xi = xs.iter().position(|l| *l == row[xc].label()).unwrap_or(0);
        if let Some(v) = row[yc].number() {
            let si = sc.map_or(0, |s| {
                series
                    .iter()
                    .position(|l| *l == row[s].label())
                    .unwrap_or(0)
            });
            let cell = columns[xi][si].get_or_insert((0.0, Vec::new()));
            cell.0 += v;
            cell.1.push(r);
        }
        if let Some(v) = row[lc].number() {
            line[xi].get_or_insert((v, Vec::new())).1.push(r);
        }
    }
    Rows {
        xs,
        series,
        columns,
        line,
    }
}

/// Grouped columns from zero with their values over them, and above them a
/// line of the `line` measure on a scale of its own, each point's value
/// written over it: a count and its base as columns, their rate as the
/// line. The line runs in a band of its own above the columns, so it never
/// crosses one, and is drawn light, so the columns lead.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn barline(c: &mut Ctx) -> f32 {
    let Rows {
        xs,
        series,
        columns,
        line,
    } = read(c);
    let grouped = c.col("series").is_some();
    let values: Vec<f64> = columns
        .iter()
        .flatten()
        .flatten()
        .map(|(v, _)| *v)
        .collect();
    let rates: Vec<f64> = line.iter().flatten().map(|(v, _)| *v).collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let lf = NumberFormat::for_values(&rates).with_unit(c.intent.line_unit);
    let (colors, series_hl) = if grouped {
        series_colors(c, &series, true)
    } else {
        (vec![c.mark_color(false)], vec![false])
    };
    let x_hl_any = !series_hl.iter().any(|b| *b) && c.any_highlight();
    let line_color = (Emphasis::Muted, c.pal.muted);
    let mut entries: Vec<(String, (Emphasis, Rgba), Swatch)> = series
        .iter()
        .cloned()
        .zip(colors.iter().copied())
        .map(|(name, color)| (name, color, Swatch::Circle))
        .collect();
    entries.push((c.column_name("line"), line_color, Swatch::Line));
    let legend = c.legend_swatches(&entries, c.top);

    let (lo, hi) = nice(
        values.iter().copied().fold(0.0, f64::min),
        values.iter().copied().fold(0.0, f64::max),
        10.0,
    );
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let h = c.t.marks.plot_height;
    let count = (h / c.t.marks.tick_spacing).ceil();
    // Every column's value over it when each fits its column, as the
    // grouped columns write them; else an axis on the left reads them.
    let n = series.len().max(1);
    let lay = |c: &Ctx, right: f32| {
        let first = Band::new(
            xs.len(),
            c.left + PAD,
            right,
            GROUP_PADDING,
            c.t.marks.band_padding_outer,
        );
        let fits = values
            .iter()
            .all(|v| c.width_of(&nf.format(*v), vs) <= first.width / f(n) + 2.0);
        let left = if fits {
            c.left + PAD
        } else {
            c.left + PAD + c.tick_label_width(lo, hi, count) + c.t.marks.label_padding
        };
        let band = Band::new(
            xs.len(),
            left,
            right,
            GROUP_PADDING,
            c.t.marks.band_padding_outer,
        );
        (fits, band)
    };

    // The line's band: its values over its points, its points within
    // LINE_BAND of the plot, then the columns' values and the columns.
    let label_room = vs.size + off;
    let line_h = (h * LINE_BAND).round();
    let top = c.top + PAD + legend;
    let line_top = top + label_room;
    let line_bottom = line_top + line_h;
    let bars_h = (h - line_h - LINE_GAP - label_room).max(h / 2.0);

    // The line on its own scale: d3's nice domain of its values, as a line
    // chart's, so a small change does not fill the band.
    let (lmin, lmax) = rates
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
            (a.min(*v), b.max(*v))
        });
    let (l0, l1) = nice(lmin, lmax, 4.0);
    let ly = Linear {
        d0: l0,
        d1: l1,
        r0: line_bottom,
        r1: line_top,
    };
    let points = |band: &Band| -> Vec<(usize, f32, f32)> {
        line.iter()
            .enumerate()
            .filter_map(|(xi, cell)| {
                cell.as_ref()
                    .map(|(v, _)| (xi, band.center(xi), ly.map(*v)))
            })
            .collect()
    };
    let widths: Vec<f32> = line
        .iter()
        .map(|cell| {
            cell.as_ref()
                .map_or(0.0, |(v, _)| c.width_of(&lf.format(*v), vs))
        })
        .collect();

    // The line's values over or under its points where they can be told
    // apart; where one is left out, the line takes an axis of its own on the
    // right, in its colour, and the plot gives up the axis' room.
    let full = c.left + c.width - PAD;
    let (mut fits, mut band) = lay(c, full);
    let mut pts = points(&band);
    let mut baselines = placed(c, &xs, &pts, &widths, line_bottom);
    let axis = if pts.iter().all(|(xi, _, _)| baselines[*xi].is_some()) {
        Vec::new()
    } else {
        let ticks = line_ticks(c, (l0, l1), line_h, bars_h / count);
        let tf = NumberFormat::for_ticks(&ticks).with_unit(c.intent.line_unit);
        let style = c.label_style();
        let marks: Vec<(f64, String, f32)> = ticks
            .iter()
            .map(|v| {
                let text = tf.format(*v);
                let w = c.width_of(&text, style);
                (*v, text, w)
            })
            .collect();
        // Room for the widest tick, clear of a value over a point near the
        // right end that reaches past the plot.
        let reach = widths.iter().copied().fold(0.0, f32::max) / 2.0;
        let tick_w = marks.iter().map(|m| m.2).fold(0.0, f32::max);
        (fits, band) = lay(c, full - tick_w - reach - LINE_TICK_CLEAR);
        pts = points(&band);
        baselines = placed(c, &xs, &pts, &widths, line_bottom);
        marks
    };
    let right = band.at(xs.len() - 1) + band.width;
    let sub_w = band.width / f(n);
    let bars_top = line_bottom
        + LINE_GAP
        + if fits {
            label_room
        } else {
            (c.label_style().size * 0.5).ceil()
        };
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: bars_top + bars_h,
        r1: bars_top,
    };
    let zero = y.map(0.0);
    if !fits {
        c.y_axis(&y, Some(count), band.start, right);
    }

    let tip_bar = |c: &Ctx, xi: usize, si: usize, v: f64| {
        let mut lines = vec![format!("{}: {}", c.column_name("x"), xs[xi])];
        if c.intent.y_measures.is_empty() {
            if grouped {
                lines.push(format!("{}: {}", c.column_name("series"), series[si]));
            }
            lines.push(format!("{}: {}", c.column_name("y"), nf.format(v)));
        } else {
            lines.push(format!("{}: {}", series[si], nf.format(v)));
        }
        if let Some((r, _)) = &line[xi] {
            lines.push(format!("{}: {}", c.column_name("line"), lf.format(*r)));
        }
        lines.join("\n")
    };
    for (xi, label) in xs.iter().enumerate() {
        for (si, cell) in columns[xi].iter().enumerate() {
            let Some((v, rows)) = cell else { continue };
            let x0 = band.at(xi) + sub_w * f(si);
            let named_x = x_hl_any && c.is_highlight(label);
            let hl = series_hl[si] || named_x;
            let (e, col) = if !x_hl_any {
                colors[si]
            } else if !named_x {
                (Emphasis::Grey, c.pal.grey)
            } else if grouped {
                colors[si]
            } else {
                c.named()
            };
            let yv = y.map(*v);
            let (rect, corners) = if *v >= 0.0 {
                (
                    Rect::from_ltrb(x0 + 0.5, yv, x0 + sub_w - 0.5, zero),
                    Corners::Top,
                )
            } else {
                (
                    Rect::from_ltrb(x0 + 0.5, zero, x0 + sub_w - 0.5, yv),
                    Corners::Bottom,
                )
            };
            let shape = Shape::Rect {
                rect,
                radius: c.t.marks.bar_radius,
                corners,
            };
            let tip = tip_bar(c, xi, si, *v);
            c.items.push(
                Item::new(Part::Mark, shape, e, col)
                    .datum(rows[0], tip)
                    .highlighted(hl)
                    .grow(Grow::FromY(zero)),
            );
            if fits {
                let vc = if hl {
                    (e, col)
                } else {
                    (Emphasis::Muted, c.pal.muted)
                };
                let cy = if *v >= 0.0 { yv - off } else { yv + off };
                let at = c.items.len();
                c.text(
                    Part::Value,
                    nf.format(*v),
                    x0 + sub_w / 2.0,
                    cy + (MIDDLE * vs.size).round(),
                    vs,
                    Anchor::Middle,
                    vc,
                );
                c.items[at].grow = Grow::Fade;
            }
        }
    }

    // The line's axis on the right where values are left unwritten:
    // gridlines across its band under the line, broken where a value is
    // written over one, and ticks set as the left axis sets them, past the
    // plot and clear of every value written by a point.
    let tick_x = pts
        .iter()
        .filter(|(xi, _, _)| baselines[*xi].is_some())
        .map(|(xi, px, _)| px + widths[*xi] / 2.0 + LINE_TICK_CLEAR)
        .fold(right + c.t.marks.label_padding, f32::max);
    let grid_at = c.items.len();
    let (le, lcol) = line_color;
    if pts.len() > 1 {
        let shape = Shape::Line {
            points: pts.iter().map(|(_, x, y)| (*x, *y)).collect(),
            width: c.t.marks.line_width_rest,
        };
        let mut item = Item::new(Part::Mark, shape, le, lcol).grow(Grow::Wipe);
        // The line draws its measure: its first row, without hover text,
        // since each point carries the hover.
        item.datum = line
            .iter()
            .flatten()
            .find_map(|(_, rows)| rows.first().copied());
        c.items.push(item);
    }
    let mut value_at = Vec::new();
    for &(xi, px, py) in &pts {
        let Some((v, rows)) = &line[xi] else { continue };
        let named_point = c.is_highlight(&xs[xi]);
        let tip = format!(
            "{}: {}\n{}: {}",
            c.column_name("x"),
            xs[xi],
            c.column_name("line"),
            lf.format(*v)
        );
        let mut dots = vec![(c.t.marks.point_radius, line_color)];
        if named_point {
            dots.push((c.t.marks.point_radius_highlight, c.named()));
        }
        for (r, (pe, pc)) in dots {
            let shape = Shape::Circle { cx: px, cy: py, r };
            c.items.push(
                Item::new(Part::Mark, shape, pe, pc)
                    .datum(rows[0], tip.clone())
                    .highlighted(named_point)
                    .grow(Grow::Wipe),
            );
        }
        if let Some(baseline) = baselines[xi] {
            let color = if named_point { c.named() } else { line_color };
            let at = c.items.len();
            value_at.push(at);
            c.text(
                Part::Value,
                lf.format(*v),
                px,
                baseline,
                vs,
                Anchor::Middle,
                color,
            );
            c.items[at].grow = Grow::Fade;
        }
    }
    let over: Vec<Rect> = value_at
        .iter()
        .filter_map(|i| c.text_box(&c.items[*i]))
        .collect();
    let grid: Vec<Item> = axis
        .iter()
        .flat_map(|(v, _, _)| {
            let ty = ly.map(*v);
            let mut cuts: Vec<(f32, f32)> = over
                .iter()
                .filter(|b| b.top - LINE_LABEL_CLEAR <= ty && ty <= b.bottom + LINE_LABEL_CLEAR)
                .map(|b| (b.left - LINE_LABEL_CLEAR, b.right + LINE_LABEL_CLEAR))
                .collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut runs = Vec::new();
            let mut from = band.start;
            for (a, b) in cuts {
                if a > from {
                    runs.push((from, a.min(right)));
                }
                from = from.max(b);
            }
            if from < right {
                runs.push((from, right));
            }
            runs.into_iter()
                .filter(|(a, b)| b > a)
                .map(move |(a, b)| (ty, a, b))
                .collect::<Vec<_>>()
        })
        .map(|(ty, a, b)| {
            let shape = Shape::Line {
                points: vec![(a, ty), (b, ty)],
                width: c.t.marks.grid_width,
            };
            Item::new(Part::Grid, shape, Emphasis::Grid, c.pal.grid)
        })
        .collect();
    c.items.splice(grid_at..grid_at, grid);
    let style = c.label_style();
    for (v, text, _) in &axis {
        c.text(
            Part::AxisLabel,
            text.clone(),
            tick_x,
            ly.map(*v) + (MIDDLE * style.size).round(),
            style,
            Anchor::Start,
            line_color,
        );
    }

    // A value under a column below zero keeps clear of the labels under
    // the plot.
    let under = values
        .iter()
        .filter(|v| fits && **v < 0.0)
        .map(|v| y.map(*v) + off + vs.size)
        .fold(y.map(lo), f32::max);
    let bottom = under;
    c.plot = Rect::from_ltrb(band.start, top, right, bottom);
    let labels: Vec<(String, f32)> = xs
        .iter()
        .enumerate()
        .map(|(i, l)| (l.clone(), band.center(i)))
        .collect();
    let below = c.bottom_labels(&labels, bottom, Under::Bands);
    bottom + below + PAD - c.top
}

/// Where each of the line's values at points `pts` is written, by category:
/// its baseline, or `None` where it is left out.
///
/// Every point's value over it where the values fit side by side; else
/// the named points', the last's, and as many more as fit from the right.
/// A label that would sit closer to a neighbouring point than to its own
/// tries below its point if clear of the line and columns; else a named
/// or the last point keeps it over the point, and any other is skipped so
/// it never reads as another point's value. A named or the last point's
/// value that would sit beside one already written keeps its own place if
/// that is clear of every written value, else tries below its point, clear
/// of the line, the columns and every written value, and is left out only
/// if that fails too.
fn placed(
    c: &Ctx,
    xs: &[String],
    pts: &[(usize, f32, f32)],
    widths: &[f32],
    line_bottom: f32,
) -> Vec<Option<f32>> {
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let path: Vec<(f32, f32)> = pts.iter().map(|(_, x, y)| (*x, *y)).collect();
    let max_below_bottom = line_bottom + LINE_GAP - LINE_LABEL_CLEAR;
    let line_half = c.t.marks.line_width_rest / 2.0;
    let last = pts.last().map(|(xi, _, _)| *xi);
    let kept = |xi: usize| c.is_highlight(&xs[xi]) || last == Some(xi);
    let radius = |xi: usize| {
        if c.is_highlight(&xs[xi]) {
            c.t.marks.point_radius_highlight
        } else {
            c.t.marks.point_radius
        }
    };
    let span = |xi: usize, px: f32, py: f32| {
        let half = widths[xi] / 2.0 + LINE_LABEL_CLEAR;
        extrema(&path, px - half, px + half).unwrap_or((py, py))
    };
    let below_of = |xi: usize, px: f32, py: f32| -> Option<f32> {
        let (_, over) = span(xi, px, py);
        let top_below = (py + radius(xi) + LINE_LABEL_CLEAR)
            .max(over + line_half + LINE_LABEL_CLEAR)
            .ceil();
        let below = top_below + (0.85 * vs.size).round();
        (below + 0.15 * vs.size <= max_below_bottom
            && belongs_to_point(&path, px, py, below, vs.size))
        .then_some(below)
    };
    let place = |xi: usize, px: f32, py: f32| -> Option<f32> {
        let (under, _) = span(xi, px, py);
        let clear = under - line_half - LINE_LABEL_CLEAR - 0.2 * vs.size;
        let above = (py - radius(xi) - off + (MIDDLE * vs.size).round()).min(clear.floor());
        if belongs_to_point(&path, px, py, above, vs.size) {
            return Some(above);
        }
        below_of(xi, px, py).or_else(|| kept(xi).then_some(above))
    };
    let label_box = |xi: usize, px: f32, baseline: f32| {
        let w = widths[xi];
        (
            px - w / 2.0,
            baseline - 0.85 * vs.size,
            px + w / 2.0,
            baseline + 0.15 * vs.size,
        )
    };
    let mut baselines: Vec<Option<f32>> = vec![None; xs.len()];
    let mut written: Vec<(f32, f32, f32, f32)> = Vec::new();
    let beside = |written: &[(f32, f32, f32, f32)], (l, _, r, _): (f32, f32, f32, f32)| {
        written
            .iter()
            .all(|&(a, _, b, _)| r + LINE_LABEL_GAP <= a || l >= b + LINE_LABEL_GAP)
    };
    let apart = |written: &[(f32, f32, f32, f32)], (l, t, r, b): (f32, f32, f32, f32)| {
        written.iter().all(|&(l2, t2, r2, b2)| {
            r + LINE_LABEL_GAP <= l2
                || l >= r2 + LINE_LABEL_GAP
                || b + LINE_LABEL_CLEAR <= t2
                || t >= b2 + LINE_LABEL_CLEAR
        })
    };
    let named: Vec<(usize, f32, f32)> = pts
        .iter()
        .copied()
        .filter(|(xi, _, _)| c.is_highlight(&xs[*xi]))
        .collect();
    let rest = pts.iter().rev().copied();
    for (xi, px, py) in named.into_iter().chain(rest) {
        if baselines[xi].is_some() {
            continue;
        }
        let baseline = if beside(&written, label_box(xi, px, 0.0)) {
            place(xi, px, py)
        } else if kept(xi) {
            let fits = |b: &f32| apart(&written, label_box(xi, px, *b));
            place(xi, px, py)
                .filter(fits)
                .or_else(|| below_of(xi, px, py).filter(fits))
        } else {
            None
        };
        if let Some(baseline) = baseline {
            baselines[xi] = Some(baseline);
            written.push(label_box(xi, px, baseline));
        }
    }
    baselines
}

/// The line's ticks over its domain `l0` to `l1`, `band` high: about one
/// each `spacing`, as the left axis spaces its own, and fewer where they
/// would stand closer than [`LINE_TICK_LINES`] lines of their type, keeping
/// two where the domain has two ends.
fn line_ticks(c: &Ctx, (l0, l1): (f64, f64), band: f32, spacing: f32) -> Vec<f64> {
    let least = LINE_TICK_LINES * c.label_style().size;
    let mut count = (band / spacing).ceil().max(1.0);
    loop {
        let t = ticks(l0, l1, f64::from(count));
        #[allow(clippy::cast_possible_truncation)] // Pixels from a share of the band.
        let apart = if t.len() > 1 {
            (f64::from(band) * (t[1] - t[0]) / (l1 - l0).abs()) as f32
        } else {
            0.0
        };
        if t.len() > 1 && apart >= least {
            return t;
        }
        if count <= 1.0 {
            let mut ends = vec![l0, l1];
            ends.dedup();
            return ends;
        }
        count -= 1.0;
    }
}

/// Whether a label of size `size` centred across at `x` on `baseline` has its
/// centre no farther from its own point `(x, y)` than from any other point on
/// `path`, so a raised trough value never reads as a neighbouring peak's.
fn belongs_to_point(path: &[(f32, f32)], x: f32, y: f32, baseline: f32, size: f32) -> bool {
    let mid_y = baseline - 0.35 * size;
    let own = (mid_y - y).abs();
    path.iter()
        .all(|&(other_x, other_y)| own <= (x - other_x).hypot(mid_y - other_y))
}

/// The highest (least y) and lowest (greatest y) points of `path` between
/// `lo` and `hi` across, or `None` where it does not reach that span.
fn extrema(path: &[(f32, f32)], lo: f32, hi: f32) -> Option<(f32, f32)> {
    let at = |(x0, y0): (f32, f32), (x1, y1): (f32, f32), x: f32| {
        if (x1 - x0).abs() < f32::EPSILON {
            (y0.min(y1), y0.max(y1))
        } else {
            let y = y0 + (y1 - y0) * (x - x0) / (x1 - x0);
            (y, y)
        }
    };
    let mut best: Option<(f32, f32)> = None;
    let mut take = |min_y: f32, max_y: f32| {
        best = Some(best.map_or((min_y, max_y), |(a, b)| (a.min(min_y), b.max(max_y))));
    };
    for &(x, y) in path {
        if (lo..=hi).contains(&x) {
            take(y, y);
        }
    }
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        for x in [lo, hi] {
            if (a.0.min(b.0)..=a.0.max(b.0)).contains(&x) {
                let (min_y, max_y) = at(a, b, x);
                take(min_y, max_y);
            }
        }
    }
    best
}
