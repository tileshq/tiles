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
/// The least share of each category's band left empty between groups where
/// the plot narrows for the line's axis and its columns keep their width.
const GROUP_PADDING_LEAST: f32 = 0.1;
/// Least space between two of the line's ticks on the right, in lines of
/// their type.
const LINE_TICK_LINES: f32 = 1.5;
/// Least space across between the ticks on the right and the values
/// written over the line, so a tick and a value never read as one.
const LINE_TICK_CLEAR: f32 = 16.0;
/// The most named and last values whose places are chosen together; past
/// it each takes the first place clear of those before it.
const KEEP_SEARCH: usize = 6;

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
    // Every column's value over it when each fits its column on the whole
    // plot, as the grouped columns write them; else an axis on the left
    // reads them. A plot narrowed for the line's axis keeps that choice and
    // keeps its columns as wide, the gaps between groups giving the room
    // down to GROUP_PADDING_LEAST; past that it cannot narrow.
    let n = series.len().max(1);
    let k = xs.len();
    let outer = c.t.marks.band_padding_outer;
    let widest_value = values
        .iter()
        .map(|v| c.width_of(&nf.format(*v), vs))
        .fold(0.0, f32::max);
    let axis_w = c.tick_label_width(lo, hi, count) + c.t.marks.label_padding;
    let full = c.left + c.width - PAD;
    let fits =
        widest_value <= Band::new(k, c.left + PAD, full, GROUP_PADDING, outer).width / f(n) + 2.0;
    let start = if fits {
        c.left + PAD
    } else {
        c.left + PAD + axis_w
    };
    let whole_band = Band::new(k, start, full, GROUP_PADDING, outer);
    let lay = |right: f32| -> Option<Band> {
        let band = Band::new(k, start, right, GROUP_PADDING, outer);
        if !fits || band.width >= whole_band.width {
            return Some(band);
        }
        let (l, w) = (right - start, whole_band.width);
        let inner = (l - w * (f(k) + 2.0 * outer)) / (l - w);
        (l > w && inner >= GROUP_PADDING_LEAST).then(|| Band::new(k, start, right, inner, outer))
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

    // The columns' scale under the line's band, and what stands under the
    // line: each column's top and, where written, its value's.
    let cell_w: Vec<Vec<f32>> = columns
        .iter()
        .map(|cells| {
            cells
                .iter()
                .map(|cell| {
                    cell.as_ref()
                        .map_or(0.0, |(v, _)| c.width_of(&nf.format(*v), vs))
                })
                .collect()
        })
        .collect();
    let bars = |c: &Ctx, band: &Band| {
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
        let sub_w = band.width / f(n);
        let mut under = Vec::new();
        for (xi, cells) in columns.iter().enumerate() {
            for (si, cell) in cells.iter().enumerate() {
                let Some((v, _)) = cell else { continue };
                let x0 = band.at(xi) + sub_w * f(si);
                let yv = y.map(*v);
                under.push((x0, x0 + sub_w, yv.min(zero)));
                if fits {
                    let w = cell_w[xi][si];
                    let cy = if *v >= 0.0 { yv - off } else { yv + off };
                    let baseline = cy + (MIDDLE * vs.size).round();
                    let cx = x0 + sub_w / 2.0;
                    under.push((cx - w / 2.0, cx + w / 2.0, baseline - 0.85 * vs.size));
                }
            }
        }
        // The columns' axis labels, left of the first band: a line value
        // keeps twice the gap between two of them from these, across or
        // below, so it never reads as one more figure of the axis' top row.
        let labels = (!fits).then(|| {
            let top = bars_top - (0.75 - MIDDLE) * c.label_style().size;
            (
                band.start - c.t.marks.label_padding + 2.0 * LINE_LABEL_GAP,
                top - 2.0 * LINE_LABEL_GAP,
            )
        });
        let room = Room {
            under,
            least: line_bottom + LINE_GAP,
            labels,
        };
        (y, room)
    };

    // The category labels a plot on `band` writes under it.
    let labels_under = |c: &mut Ctx, band: &Band| -> Vec<String> {
        let labels: Vec<(String, f32)> = xs
            .iter()
            .enumerate()
            .map(|(i, l)| (l.clone(), band.center(i)))
            .collect();
        let at = c.items.len();
        c.bottom_labels(&labels, 0.0, Under::Bands);
        c.items
            .drain(at..)
            .filter_map(|item| match item.shape {
                Shape::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    };

    // The line's values over or under its points where they can be told
    // apart; where one is left out, the line takes an axis of its own on the
    // right, in its colour, and the plot gives up the axis' room, keeping
    // every value the whole plot writes. Where its columns cannot keep their
    // width on the narrower plot, or it would write fewer category labels
    // under it, it keeps the whole plot and takes no axis.
    let mut band = whole_band;
    let (mut y, mut room) = bars(c, &band);
    let mut pts = points(&band);
    let mut baselines = placed(c, &xs, &pts, &widths, &room, None);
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
        let tick_w = marks.iter().map(|m| m.2).fold(0.0, f32::max);
        let whole = baselines.clone();
        let mut give = tick_w + c.t.marks.label_padding;
        let mut kept = true;
        for round in 0..8 {
            if round == 7 {
                // Room for the widest tick, clear of a value over a point
                // near the right end that reaches past the plot.
                give = tick_w + widths.iter().copied().fold(0.0, f32::max) / 2.0 + LINE_TICK_CLEAR;
            }
            let Some(narrow) = lay(full - give) else {
                kept = false;
                break;
            };
            band = narrow;
            (y, room) = bars(c, &band);
            pts = points(&band);
            baselines = placed(c, &xs, &pts, &widths, &room, Some(&whole));
            let right = band.at(xs.len() - 1) + band.width;
            let over =
                tick_x(&pts, &baselines, &widths, right + c.t.marks.label_padding) + tick_w - full;
            if over <= 0.0 {
                break;
            }
            give += over;
        }
        // Where the narrower plot writes every value, the whole plot may
        // too, given those values first; then it needs no axis. Where the
        // plot could not narrow, the whole plot stands as first placed.
        let all = |pts: &[(usize, f32, f32)], b: &[Option<f32>]| {
            pts.iter().all(|(xi, _, _)| b[*xi].is_some())
        };
        let (y0, r0) = bars(c, &whole_band);
        let p0 = points(&whole_band);
        let again = if kept {
            all(&pts, &baselines)
                .then(|| placed(c, &xs, &p0, &widths, &r0, Some(&baselines)))
                .filter(|b| all(&p0, b))
        } else {
            None
        };
        // Nor does it take the axis at the cost of a category label: the
        // narrower plot must write every label the whole plot writes.
        let again = again.or_else(|| {
            (!kept || labels_under(c, &band) != labels_under(c, &whole_band)).then_some(whole)
        });
        if let Some(again) = again {
            (band, y, pts, baselines) = (whole_band, y0, p0, again);
            Vec::new()
        } else {
            marks
        }
    };
    let right = band.at(xs.len() - 1) + band.width;
    let sub_w = band.width / f(n);
    let zero = y.map(0.0);
    let axis_from = c.items.len();
    if !fits {
        c.y_axis(&y, Some(count), band.start, right);
    }
    let axis_to = c.items.len();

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

    // The line's axis on the right where values are left unwritten, unless
    // the narrower plot cannot keep its columns' width or category labels:
    // gridlines across its band under the line, broken where a value is
    // written over one, and ticks set as the left axis sets them, past the
    // plot and clear of every value written by a point.
    let tick_x = tick_x(&pts, &baselines, &widths, right + c.t.marks.label_padding);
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
    let grid_line = |c: &Ctx, ty: f32, (a, b): (f32, f32)| {
        let shape = Shape::Line {
            points: vec![(a, ty), (b, ty)],
            width: c.t.marks.grid_width,
        };
        Item::new(Part::Grid, shape, Emphasis::Grid, c.pal.grid)
    };
    let grid: Vec<Item> = axis
        .iter()
        .flat_map(|(v, _, _)| {
            let ty = ly.map(*v);
            gaps(ty, (band.start, right), &over)
                .into_iter()
                .map(move |run| (ty, run))
        })
        .map(|(ty, run)| grid_line(c, ty, run))
        .collect();
    c.items.splice(grid_at..grid_at, grid);
    // The columns' gridlines break too where a value under its point
    // reaches down among them.
    let cut: Vec<Item> = c.items[axis_from..axis_to]
        .iter()
        .flat_map(|item| match (&item.part, &item.shape) {
            (Part::Grid, Shape::Line { points, .. }) if points.len() == 2 => {
                let ty = points[0].1;
                gaps(ty, (points[0].0, points[1].0), &over)
                    .into_iter()
                    .map(|run| grid_line(c, ty, run))
                    .collect()
            }
            _ => vec![item.clone()],
        })
        .collect();
    c.items.splice(axis_from..axis_to, cut);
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
/// The named points' values and the last's come first, each over its point
/// or under it, down to what stands in `room`, wherever it is nearer its own
/// point than any other, chosen together so that as many as can be are
/// written; a named value with no such place stays over its point, and a
/// last value with none is left out. Where the plot has narrowed for the
/// axis, the values the `whole` plot writes come next, over or under their
/// points. Then from the right each value that fits beside those written,
/// over its point or under it within the line's band, as ADR-143 places
/// them; and last each value still left out, over or under its point where
/// it touches no written value. No value but a named one is written nearer
/// another point than its own.
#[allow(clippy::too_many_lines)] // Its four passes read top to bottom, as the layouts do.
fn placed(
    c: &Ctx,
    xs: &[String],
    pts: &[(usize, f32, f32)],
    widths: &[f32],
    room: &Room,
    whole: Option<&[Option<f32>]>,
) -> Vec<Option<f32>> {
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let path: Vec<(f32, f32)> = pts.iter().map(|(_, x, y)| (*x, *y)).collect();
    let line_half = c.t.marks.line_width_rest / 2.0;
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
    let below_of = |xi: usize, px: f32, py: f32, wide: bool| -> Option<f32> {
        let (_, over) = span(xi, px, py);
        let top_below = (py + radius(xi) + LINE_LABEL_CLEAR)
            .max(over + line_half + LINE_LABEL_CLEAR)
            .ceil();
        let below = top_below + (0.85 * vs.size).round();
        let half = widths[xi] / 2.0 + LINE_LABEL_CLEAR;
        let max_below_bottom = if wide {
            room.bottom(px - half, px + half)
        } else {
            room.least(px - half)
        } - LINE_LABEL_CLEAR;
        (below + 0.15 * vs.size <= max_below_bottom
            && belongs_to_point(&path, px, py, below, vs.size))
        .then_some(below)
    };
    let over_of = |xi: usize, px: f32, py: f32| -> f32 {
        let (under, _) = span(xi, px, py);
        let clear = under - line_half - LINE_LABEL_CLEAR - 0.2 * vs.size;
        (py - radius(xi) - off + (MIDDLE * vs.size).round()).min(clear.floor())
    };
    let place = |xi: usize, px: f32, py: f32, wide: bool| -> Option<f32> {
        let above = over_of(xi, px, py);
        if belongs_to_point(&path, px, py, above, vs.size) {
            return Some(above);
        }
        below_of(xi, px, py, wide)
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
    let write = |baselines: &mut Vec<Option<f32>>,
                 written: &mut Vec<(f32, f32, f32, f32)>,
                 xi: usize,
                 px: f32,
                 b: Option<f32>| {
        if let Some(b) = b {
            baselines[xi] = Some(b);
            written.push(label_box(xi, px, b));
        }
    };
    // Over or under its point, where it reads as that point's and is clear
    // of every value written so far.
    let stacked = |written: &[(f32, f32, f32, f32)], xi: usize, px: f32, py: f32| {
        let fits = |b: &f32| apart(written, label_box(xi, px, *b));
        place(xi, px, py, true)
            .filter(fits)
            .or_else(|| below_of(xi, px, py, true).filter(fits))
    };

    // The named points' values and the last's first, each over or under its
    // point, chosen together so that as many as can be are written.
    let mut keep: Vec<(usize, f32, f32)> = pts
        .iter()
        .copied()
        .filter(|(xi, _, _)| c.is_highlight(&xs[*xi]))
        .collect();
    if let Some(&p) = pts.last().filter(|p| !keep.contains(p)) {
        keep.push(p);
    }
    let places: Vec<Vec<f32>> = keep
        .iter()
        .map(|&(xi, px, py)| {
            let mut at: Vec<f32> = Vec::new();
            let over = over_of(xi, px, py);
            let own = belongs_to_point(&path, px, py, over, vs.size);
            if own {
                at.push(over);
            }
            at.extend(below_of(xi, px, py, true));
            // A named value with no place of its own stays over its point,
            // in the accent its point alone shares; a last value is left
            // out, read from the axis on the right where the card takes one.
            if !own && c.is_highlight(&xs[xi]) {
                at.push(over);
            }
            at
        })
        .collect();
    let boxes: Vec<Vec<(f32, f32, f32, f32)>> = keep
        .iter()
        .zip(&places)
        .map(|(&(xi, px, _), at)| at.iter().map(|b| label_box(xi, px, *b)).collect())
        .collect();
    let choice = if keep.len() <= KEEP_SEARCH {
        best_choice(&boxes, &|a, b| apart(&[*a], *b))
    } else {
        let mut chosen: Vec<(f32, f32, f32, f32)> = Vec::new();
        boxes
            .iter()
            .map(|at| {
                let k = at.iter().position(|b| apart(&chosen, *b));
                if let Some(k) = k {
                    chosen.push(at[k]);
                }
                k
            })
            .collect()
    };
    for (n, &(xi, px, _)) in keep.iter().enumerate() {
        write(
            &mut baselines,
            &mut written,
            xi,
            px,
            choice[n].map(|k| places[n][k]),
        );
    }
    // The values the whole plot writes, where the plot has narrowed for the
    // axis, before any other.
    if let Some(whole) = whole {
        for &(xi, px, py) in pts.iter().rev() {
            if baselines[xi].is_some() || whole[xi].is_none() {
                continue;
            }
            let b = if beside(&written, label_box(xi, px, 0.0)) {
                place(xi, px, py, true)
            } else {
                stacked(&written, xi, px, py)
            };
            write(&mut baselines, &mut written, xi, px, b);
        }
    }
    // Then from the right every value that fits beside those written.
    for &(xi, px, py) in pts.iter().rev() {
        if baselines[xi].is_some() || !beside(&written, label_box(xi, px, 0.0)) {
            continue;
        }
        write(
            &mut baselines,
            &mut written,
            xi,
            px,
            place(xi, px, py, false),
        );
    }
    // Then each value still left out, over or under its point where that
    // is clear of every written value.
    for &(xi, px, py) in pts.iter().rev() {
        if baselines[xi].is_none() {
            let b = stacked(&written, xi, px, py);
            write(&mut baselines, &mut written, xi, px, b);
        }
    }
    baselines
}

/// The runs of a gridline at `y` from `a` to `b` across that keep
/// [`LINE_LABEL_CLEAR`] from each of the boxes `over`.
fn gaps(y: f32, (a, b): (f32, f32), over: &[Rect]) -> Vec<(f32, f32)> {
    let mut cuts: Vec<(f32, f32)> = over
        .iter()
        .filter(|r| r.top - LINE_LABEL_CLEAR <= y && y <= r.bottom + LINE_LABEL_CLEAR)
        .map(|r| (r.left - LINE_LABEL_CLEAR, r.right + LINE_LABEL_CLEAR))
        .collect();
    cuts.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut runs = Vec::new();
    let mut from = a;
    for (l, r) in cuts {
        if l > from {
            runs.push((from, l.min(b)));
        }
        from = from.max(r);
    }
    if from < b {
        runs.push((from, b));
    }
    runs.retain(|(l, r)| r > l);
    runs
}

/// Which of its places, by index into `boxes[n]`, each of a few labels
/// takes so that as many as can be are written, every two `apart`: the
/// first such choice in order, each label's earlier places first.
fn best_choice<T>(boxes: &[Vec<T>], apart: &dyn Fn(&T, &T) -> bool) -> Vec<Option<usize>> {
    fn go<T>(
        boxes: &[Vec<T>],
        apart: &dyn Fn(&T, &T) -> bool,
        at: usize,
        now: &mut Vec<Option<usize>>,
        best: &mut (usize, Vec<Option<usize>>),
    ) {
        if at == boxes.len() {
            let n = now.iter().flatten().count();
            if n > best.0 {
                *best = (n, now.clone());
            }
            return;
        }
        let left = boxes.len() - at;
        if now.iter().flatten().count() + left <= best.0 {
            return;
        }
        for (k, b) in boxes[at].iter().enumerate() {
            let clear = now
                .iter()
                .enumerate()
                .all(|(m, c)| c.is_none_or(|c| apart(&boxes[m][c], b)));
            if clear {
                now.push(Some(k));
                go(boxes, apart, at + 1, now, best);
                now.pop();
            }
        }
        now.push(None);
        go(boxes, apart, at + 1, now, best);
        now.pop();
    }
    let mut best = (0, vec![None; boxes.len()]);
    go(boxes, apart, 0, &mut Vec::new(), &mut best);
    best.1
}

/// What stands under the line, which a value written under its point keeps
/// clear of.
struct Room {
    /// Each column's and each written column value's left, right and top.
    under: Vec<(f32, f32, f32)>,
    /// The lowest a value under its point may reach whatever stands under
    /// it, but beside the axis labels: the gap under the line's band.
    least: f32,
    /// The right and the top of what a value keeps clear of beside the
    /// columns' axis labels on the left, where they are drawn: no value
    /// under its point reaches lower there, whatever the line's band gives.
    labels: Option<(f32, f32)>,
}

impl Room {
    /// The lowest a value from `l` to `r` across may reach under its point.
    fn bottom(&self, l: f32, r: f32) -> f32 {
        self.under
            .iter()
            .filter(|(a, b, _)| *a < r && l < *b)
            .map(|u| u.2)
            .fold(f32::INFINITY, f32::min)
            .max(self.least)
            .min(self.beside_labels(l))
    }

    /// The lowest a value from `l` across may reach under its point within
    /// the line's band.
    fn least(&self, l: f32) -> f32 {
        self.least.min(self.beside_labels(l))
    }

    /// The lowest a value starting at `l` across may reach beside the
    /// columns' axis labels.
    fn beside_labels(&self, l: f32) -> f32 {
        match self.labels {
            Some((right, top)) if l < right => top,
            _ => f32::INFINITY,
        }
    }
}

/// Where the ticks on the right start: `least` across, or further right to
/// keep [`LINE_TICK_CLEAR`] from every value written at `baselines`.
fn tick_x(pts: &[(usize, f32, f32)], baselines: &[Option<f32>], widths: &[f32], least: f32) -> f32 {
    pts.iter()
        .filter(|(xi, _, _)| baselines[*xi].is_some())
        .map(|(xi, px, _)| px + widths[*xi] / 2.0 + LINE_TICK_CLEAR)
        .fold(least, f32::max)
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
