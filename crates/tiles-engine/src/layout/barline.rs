//! Columns side by side per category with a line of a second measure across
//! the same plot on its own zero-anchored right-hand axis.

use skia_safe::Rect;

use super::{Cells, Ctx, MIDDLE, PAD, Swatch, Under, f, series_colors};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice, tick_step, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};

/// Least space between two values set side by side.
const LINE_LABEL_GAP: f32 = 4.0;
/// Least space between a value and a line, dot or value stacked beside it.
const LINE_LABEL_CLEAR: f32 = 2.0;
/// Least space across between a written value and a left- or right-axis tick
/// label, so a value never reads as part of an axis.
const AXIS_CLEAR: f32 = 2.0 * LINE_LABEL_GAP;
/// The share of each category's band left empty between groups.
const GROUP_PADDING: f32 = 0.1;
/// Space between adjacent columns inside one category group.
const PAIR_GAP: f32 = 2.0;
/// The most named and last values whose places are chosen together; past
/// it each takes the first place clear of those before it.
const KEEP_SEARCH: usize = 6;
/// How far a line value's knockout patch reaches past its text box.
const KNOCKOUT_PAD: (f32, f32) = (2.0, 1.0);
/// Corner radius of a line value's knockout patch.
const KNOCKOUT_RADIUS: f32 = 2.0;
/// Most lines of value type a column value may lift to clear the line or a
/// point sitting right at its bar's end, on a card with a left axis; with
/// none it may lift past a point there ([`point_lift`]).
const MAX_COL_LIFT_LINES: f32 = 2.0;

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

/// One placed column value: category index, series index, text, baseline
/// and its bounding box.
struct PlacedColValue {
    xi: usize,
    si: usize,
    text: String,
    baseline: f32,
    rect: Rect,
}

/// One placed line value awaiting text emission after its knockout patch.
struct LineLabel {
    x: f32,
    baseline: f32,
    text: String,
    color: (Emphasis, Rgba),
}

/// Horizontal bounds of the columns' plot, plus the x-positions of the
/// left-axis edge and right-hand axis ticks.
struct PlotX {
    band: Band,
    axis_start: f32,
    right: f32,
    tick_x: f32,
    col_w: f32,
    gap: f32,
}

/// Shared zero-anchored vertical scales for columns and line, and the
/// right-hand ticks sitting on the columns' horizontal gridlines.
struct Scales {
    lo: f64,
    hi: f64,
    left_ticks: Vec<f64>,
    rticks: Vec<f64>,
    y: Linear,
    ly: Linear,
}

/// Grouped columns from zero with their values over them (compact when full
/// numbers do not fit, a series in two figures where three do not, or
/// per-label with a left axis on a narrow card), and across the same plot a
/// line of the `line` measure in a series colour of its own on a
/// zero-anchored right-hand axis sharing the columns' gridlines, unless the
/// highlight names the line, which then takes the accent beside grey columns.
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
    let full_nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    // Each series is written in its own headline format, so a series of
    // hundreds beside one of thousands reads `324`, not `0.324K`.
    let compact_nfs: Vec<NumberFormat> = (0..series.len().max(1))
        .map(|si| {
            let own: Vec<f64> = columns
                .iter()
                .filter_map(|cells| cells.get(si).and_then(|c| c.as_ref()).map(|(v, _)| *v))
                .collect();
            NumberFormat::for_headline(&own).with_unit(c.intent.unit)
        })
        .collect();
    let lf = NumberFormat::for_values(&rates).with_unit(c.intent.line_unit);

    // Colours: columns keep their series (or single-series) colours, and the
    // line takes the next series colour so all three marks read apart.
    let mut names = series.clone();
    names.push(c.column_name("line"));
    let (all_colors, _) = series_colors(c, &names, true);
    let (colors, series_hl) = if grouped {
        series_colors(c, &series, true)
    } else {
        (vec![c.mark_color(false)], vec![false])
    };
    // A highlight names a category, a series or the line: a named line
    // takes the accent and is drawn firm, and the columns beside it grey.
    let x_hl_any = !series_hl.iter().any(|b| *b) && xs.iter().any(|x| c.is_highlight(x));
    let line_named = super::names_line(c.form, c.intent);
    let (line_color, line_width) = if line_named {
        (c.named(), c.t.marks.line_width_named)
    } else {
        (
            all_colors
                .last()
                .copied()
                .unwrap_or((Emphasis::Ink, c.pal.ink)),
            c.t.marks.line_width,
        )
    };
    // The values are placed clear of the line as the call drew it: a focus
    // that names the line, or takes the accent off it, draws it firm or thin
    // and moves no value (ADR-078).
    let room_width = if c.intent.fields.get("line").is_some_and(|l| c.leads(l)) {
        c.t.marks.line_width_named
    } else {
        c.t.marks.line_width
    };
    let mut entries: Vec<(String, (Emphasis, Rgba), Swatch)> = series
        .iter()
        .cloned()
        .zip(colors.iter().copied())
        .map(|(name, color)| (name, color, Swatch::Circle))
        .collect();
    entries.push((c.column_name("line"), line_color, Swatch::Line));
    let legend = c.legend_swatches(&entries, c.top);
    let plot_from = c.items.len();

    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let dot_r = c.t.marks.point_radius_highlight;
    let line_half = room_width / 2.0;
    let h = c.plot_height(c.t.marks.plot_height);
    let count = (h / c.t.marks.tick_spacing).ceil();
    let n = series.len().max(1);
    let k = xs.len();
    let outer = c.t.marks.band_padding_outer;

    let label_room = (vs.size + off + dot_r).ceil();
    let top = c.top + PAD + legend;
    let bars_top = top + label_room;
    let bars_bottom = bars_top + h;
    let scales = build_scales(&values, &rates, count, bars_top, bars_bottom);
    let zero = scales.y.map(0.0);

    // Right axis is always drawn in the line's colour, on the shared gridlines.
    let tf = NumberFormat::for_ticks(&scales.rticks).with_unit(c.intent.line_unit);
    let label_style = c.label_style();
    let tick_w = scales
        .rticks
        .iter()
        .map(|v| c.width_of(&tf.format(*v), label_style))
        .fold(0.0, f32::max);
    let right_w = tick_w + c.t.marks.label_padding;
    let line_widths: Vec<f32> = line
        .iter()
        .map(|cell| {
            cell.as_ref()
                .map_or(0.0, |(v, _)| c.width_of(&lf.format(*v), vs))
        })
        .collect();
    let first_line_w = line
        .first()
        .and_then(|cell| cell.as_ref())
        .map_or(0.0, |_| line_widths[0]);
    let last_line_w = line
        .last()
        .and_then(|cell| cell.as_ref())
        .map_or(0.0, |_| line_widths[k - 1]);
    let last_col_w = columns[k - 1]
        .last()
        .and_then(|cell| cell.as_ref())
        .zip(compact_nfs.last())
        .map_or(0.0, |((v, _), nf)| c.width_of(&nf.format(*v), vs));
    let axis_w = c.tick_label_width(scales.lo, scales.hi, count) + c.t.marks.label_padding;

    let layout_x = |axis_start: f32, with_left_axis: bool| -> PlotX {
        let full_base = c.left + c.width - PAD - right_w;
        let tick_x_base = full_base + c.t.marks.label_padding;
        let left_bound = if with_left_axis {
            axis_start - c.t.marks.label_padding + AXIS_CLEAR
        } else {
            c.left + PAD
        };
        let mut start = axis_start;
        let mut full = full_base;
        let mut shifted_right = false;
        // On a crowded card where the first or last line value (or rightmost
        // column value) reaches into an axis' clearance, inset the bands so
        // both axes stay clear and inside the card.
        for _ in 0..4 {
            let probe = Band::new(k, start, full, GROUP_PADDING, outer);
            let gap = if n > 1 {
                PAIR_GAP.min((probe.width - f(n)) / f(n - 1)).max(0.0)
            } else {
                0.0
            };
            let col_w = (probe.width - gap * f(n - 1)) / f(n);
            let ld = if first_line_w > 0.0 {
                (left_bound + first_line_w / 2.0 + 0.5 - probe.center(0)).max(0.0)
            } else {
                0.0
            };
            // How far the last line value or column value reaches into the
            // clearance of a right-hand axis set at `tick`.
            let reach = |tick: f32| {
                let line_reach = if last_line_w > 0.0 {
                    probe.center(k - 1) + last_line_w / 2.0 + AXIS_CLEAR + 0.5 - tick
                } else {
                    0.0
                };
                let col_reach = if last_col_w > 0.0 && last_col_w <= probe.step {
                    let last_cx = probe.at(k - 1) + probe.width - col_w / 2.0;
                    last_cx + last_col_w / 2.0 + LINE_LABEL_GAP + 0.5 - tick
                } else {
                    0.0
                };
                line_reach.max(col_reach).max(0.0)
            };
            let rd = reach(tick_x_base);
            // The axis hugs the plot's right edge unless a value reaches into
            // its clearance there; then it stands at the card's right instead,
            // and the plot insets only by what is still needed.
            if !shifted_right
                && reach(probe.at(k - 1) + probe.width + c.t.marks.label_padding) > 0.0
            {
                shifted_right = true;
            }
            if ld <= 0.0 && rd <= 0.0 {
                break;
            }
            let next_start = start + ld;
            let next_full = full - rd;
            if next_full < next_start + 20.0 {
                break;
            }
            start = next_start;
            full = next_full;
        }
        let band = Band::new(k, start, full, GROUP_PADDING, outer);
        let right = band.at(k - 1) + band.width;
        let tick_x = if shifted_right {
            tick_x_base
        } else {
            right + c.t.marks.label_padding
        };
        let gap = if n > 1 {
            PAIR_GAP.min((band.width - f(n)) / f(n - 1)).max(0.0)
        } else {
            0.0
        };
        let col_w = (band.width - gap * f(n - 1)) / f(n);
        PlotX {
            band,
            axis_start,
            right,
            tick_x,
            col_w,
            gap,
        }
    };

    let build_geometry = |px: &PlotX| {
        let mut col_rects: Vec<(usize, usize, f64, Rect)> = Vec::new();
        for (xi, cells) in columns.iter().enumerate() {
            for (si, cell) in cells.iter().enumerate() {
                let Some((v, _)) = cell else { continue };
                let x0 = px.band.at(xi) + (px.col_w + px.gap) * f(si);
                let yv = scales.y.map(*v);
                let rect = if *v >= 0.0 {
                    Rect::from_ltrb(x0, yv, x0 + px.col_w, zero)
                } else {
                    Rect::from_ltrb(x0, zero, x0 + px.col_w, yv)
                };
                col_rects.push((xi, si, *v, rect));
            }
        }
        let pts: Vec<(usize, f32, f32)> = line
            .iter()
            .enumerate()
            .filter_map(|(xi, cell)| {
                cell.as_ref()
                    .map(|(v, _)| (xi, px.band.center(xi), scales.ly.map(*v)))
            })
            .collect();
        let path: Vec<(f32, f32)> = pts.iter().map(|(_, x, y)| (*x, *y)).collect();
        (col_rects, pts, path)
    };

    // Column values: try full numbers on the wide plot, then compact
    // (`NumberFormat::for_headline`, each series in two figures where three
    // do not fit all of its values), else draw a left axis and write each
    // three-figure compact value that fits clear of other columns, other
    // values and the line.
    let wide_x = layout_x(c.left + PAD, false);
    let wide_lift = point_lift(c).max(MAX_COL_LIFT_LINES * vs.size);
    let (wide_rects, wide_pts, wide_path) = build_geometry(&wide_x);
    let wide_fits = |nfs: &[NumberFormat]| -> Result<Vec<PlacedColValue>, Vec<usize>> {
        let placed = place_column_values(
            c,
            &wide_rects,
            &wide_pts,
            &wide_path,
            nfs,
            wide_x.band.step,
            top,
            c.left + PAD,
            wide_x.tick_x,
            wide_lift,
            room_width,
        );
        if placed.len() == wide_rects.len() {
            return Ok(placed);
        }
        Err(wide_rects
            .iter()
            .filter(|r| !placed.iter().any(|p| (p.xi, p.si) == (r.0, r.1)))
            .map(|r| r.1)
            .collect())
    };
    let wide_compact = || {
        let mut nfs = compact_nfs.clone();
        loop {
            let short = match wide_fits(&nfs) {
                Ok(placed) => return Some(placed),
                Err(short) => short,
            };
            let longer: Vec<usize> = short
                .into_iter()
                .filter(|&si| nfs[si] == compact_nfs[si])
                .collect();
            if longer.is_empty() {
                return None;
            }
            for si in longer {
                nfs[si] = compact_nfs[si].shorter();
            }
        }
    };

    let (plot_x, col_rects, pts, path, has_left_axis, col_values) =
        if let Some(placed) = wide_fits(&vec![full_nf; n]).ok().or_else(wide_compact) {
            (wide_x, wide_rects, wide_pts, wide_path, false, placed)
        } else {
            let narrow_x = layout_x(c.left + PAD + axis_w, true);
            let (narrow_rects, narrow_pts, narrow_path) = build_geometry(&narrow_x);
            let left_clear = narrow_x.axis_start - c.t.marks.label_padding + LINE_LABEL_GAP;
            let placed = place_column_values(
                c,
                &narrow_rects,
                &narrow_pts,
                &narrow_path,
                &compact_nfs,
                narrow_x.band.step,
                top,
                left_clear,
                narrow_x.tick_x,
                MAX_COL_LIFT_LINES * vs.size,
                room_width,
            );
            (
                narrow_x,
                narrow_rects,
                narrow_pts,
                narrow_path,
                true,
                placed,
            )
        };

    let band = plot_x.band;
    let axis_start = plot_x.axis_start;
    let right = plot_x.right;
    let grid_right = (plot_x.tick_x - c.t.marks.label_padding).max(right);
    let tick_x = plot_x.tick_x;

    // Shared horizontal gridlines (and left-axis tick labels when any column
    // value was left out). Gridlines are cut around written values once all
    // values are laid out.
    let grid_from = c.items.len();
    let grid_line = |c: &Ctx, ty: f32, (a, b): (f32, f32)| {
        let shape = Shape::Line {
            points: vec![(a, ty), (b, ty)],
            width: c.t.marks.grid_width,
        };
        Item::new(Part::Grid, shape, Emphasis::Grid, c.pal.grid)
    };
    if has_left_axis {
        c.y_axis(&scales.y, Some(count), axis_start, grid_right);
    } else {
        for v in &scales.left_ticks {
            let ty = scales.y.map(*v);
            c.items.push(grid_line(c, ty, (axis_start, grid_right)));
        }
    }
    let grid_to = c.items.len();

    let tip_bar = |c: &Ctx, xi: usize, si: usize, v: f64| {
        let mut lines = vec![format!("{}: {}", c.column_name("x"), xs[xi])];
        if c.intent.y_measures.is_empty() {
            if grouped {
                lines.push(format!("{}: {}", c.column_name("series"), series[si]));
            }
            lines.push(format!("{}: {}", c.column_name("y"), full_nf.format(v)));
        } else {
            lines.push(format!("{}: {}", series[si], full_nf.format(v)));
        }
        if let Some((r, _)) = &line[xi] {
            lines.push(format!("{}: {}", c.column_name("line"), lf.format(*r)));
        }
        lines.join("\n")
    };

    // Columns.
    let mut col_style: Vec<Vec<(bool, (Emphasis, Rgba))>> =
        vec![vec![(false, (Emphasis::Muted, c.pal.muted)); n]; k];
    for &(xi, si, v, rect) in &col_rects {
        let Some((_, rows)) = &columns[xi][si] else {
            continue;
        };
        let label = &xs[xi];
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
        col_style[xi][si] = (hl, (e, col));
        let corners = if v >= 0.0 {
            Corners::Top
        } else {
            Corners::Bottom
        };
        let shape = Shape::Rect {
            rect,
            radius: c.t.marks.bar_radius,
            corners,
        };
        let tip = tip_bar(c, xi, si, v);
        c.items.push(
            Item::new(Part::Mark, shape, e, col)
                .datum(rows[0], tip)
                .highlighted(hl)
                .grow(Grow::FromY(zero)),
        );
    }

    // Column values.
    let mut value_boxes: Vec<Rect> = Vec::new();
    let mut col_boxes: Vec<Rect> = Vec::new();
    for pv in &col_values {
        let (hl, (e, col)) = col_style[pv.xi][pv.si];
        let vc = if hl {
            (e, col)
        } else {
            (Emphasis::Muted, c.pal.muted)
        };
        let at = c.items.len();
        c.text(
            Part::Value,
            pv.text.clone(),
            pv.rect.center_x(),
            pv.baseline,
            vs,
            Anchor::Middle,
            vc,
        );
        c.items[at].grow = Grow::Fade;
        let boxed = c.text_box(&c.items[at]).unwrap_or(pv.rect);
        col_boxes.push(boxed);
        value_boxes.push(boxed);
    }

    // The line across the same plot, and its points.
    let (le, lcol) = line_color;
    if pts.len() > 1 {
        let shape = Shape::Line {
            points: path,
            width: line_width,
        };
        let mut item = Item::new(Part::Mark, shape, le, lcol)
            .highlighted(line_named)
            .grow(Grow::Wipe);
        item.datum = line
            .iter()
            .flatten()
            .find_map(|(_, rows)| rows.first().copied());
        c.items.push(item);
    }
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
        let (pe, pc) = if named_point { c.named() } else { line_color };
        let shape = Shape::Circle {
            cx: px,
            cy: py,
            r: dot_r,
        };
        c.items.push(
            Item::new(Part::Mark, shape, pe, pc)
                .datum(rows[0], tip)
                .highlighted(named_point || line_named)
                .grow(Grow::Wipe),
        );
    }

    // Line values, each on a knockout patch in the card colour, clear of column
    // values, other line values, other points' dots, the line itself and both
    // value axes.
    let left_axis_boxes: Vec<Rect> = if has_left_axis {
        c.items[grid_from..grid_to]
            .iter()
            .filter(|i| i.part == Part::AxisLabel)
            .filter_map(|i| c.text_box(i))
            .collect()
    } else {
        Vec::new()
    };
    let right_bound = tick_x - AXIS_CLEAR;
    let room = LineRoom {
        col_boxes: &col_boxes,
        left_axis_boxes: &left_axis_boxes,
        left: c.left + PAD,
        right: right_bound,
        top,
        bottom: bars_bottom,
        line_half,
        dot_r,
    };
    let baselines = placed(c, &xs, &pts, &line_widths, &room);

    // Every knockout goes down before any line value text, so no patch clips a
    // neighbouring descender.
    let mut line_value_entries: Vec<LineLabel> = Vec::new();
    for &(xi, px, _) in &pts {
        let Some(baseline) = baselines[xi] else {
            continue;
        };
        let Some((v, _)) = &line[xi] else { continue };
        let named_point = c.is_highlight(&xs[xi]);
        let color = if named_point { c.named() } else { line_color };
        let text = lf.format(*v);
        let bx = label_rect(px, baseline, line_widths[xi], vs.size);
        let patch = bx.with_outset(KNOCKOUT_PAD);
        c.items.push(
            Item::new(
                Part::Knockout,
                Shape::Rect {
                    rect: patch,
                    radius: KNOCKOUT_RADIUS,
                    corners: Corners::All,
                },
                Emphasis::Card,
                c.pal.card,
            )
            .grow(Grow::Fade),
        );
        line_value_entries.push(LineLabel {
            x: px,
            baseline,
            text,
            color,
        });
    }
    for label in line_value_entries {
        let at = c.items.len();
        c.text(
            Part::Value,
            label.text,
            label.x,
            label.baseline,
            vs,
            Anchor::Middle,
            label.color,
        );
        c.items[at].grow = Grow::Fade;
        if let Some(bx) = c.text_box(&c.items[at]) {
            value_boxes.push(bx);
        }
    }

    // Break horizontal gridlines around every written value.
    let cut: Vec<Item> = c.items[grid_from..grid_to]
        .iter()
        .flat_map(|item| match (&item.part, &item.shape) {
            (Part::Grid, Shape::Line { points, .. }) if points.len() == 2 => {
                let ty = points[0].1;
                gaps(ty, (points[0].0, points[1].0), &value_boxes)
                    .into_iter()
                    .map(|run| grid_line(c, ty, run))
                    .collect()
            }
            _ => vec![item.clone()],
        })
        .collect();
    c.items.splice(grid_from..grid_to, cut);

    // Right-hand axis: the line's ticks on the shared gridlines, in the line's
    // colour.
    for v in &scales.rticks {
        c.text(
            Part::AxisLabel,
            tf.format(*v),
            tick_x,
            scales.ly.map(*v) + (MIDDLE * label_style.size).round(),
            label_style,
            Anchor::Start,
            line_color,
        );
    }

    // A value under a negative column keeps clear of the category labels below
    // the plot.
    let bottom = col_boxes
        .iter()
        .map(|b| b.bottom)
        .fold(bars_bottom, f32::max);

    // The plot keeps over its bars only the room its values and ticks take,
    // as a column card does, so a row's charts can stand on one line: what is
    // drawn rises by the room nothing took.
    let highest = c.items[plot_from..]
        .iter()
        .map(|i| c.text_box(i).unwrap_or_else(|| i.bounds()).top)
        .fold(bars_top, f32::min);
    let lift = (highest - top).floor().max(0.0);
    for item in &mut c.items[plot_from..] {
        item.shift(0.0, -lift);
    }
    let bottom = bottom - lift;
    c.plot = Rect::from_ltrb(axis_start, top, right, bottom);
    let labels: Vec<(String, f32)> = xs
        .iter()
        .enumerate()
        .map(|(i, l)| (l.clone(), band.center(i)))
        .collect();
    let below = c.bottom_labels(&labels, bottom, Under::YearOnce);
    bottom + below + PAD - c.top
}

/// Builds the columns' scale and the zero-anchored right-hand line scale whose
/// ticks sit on the columns' horizontal gridlines.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn build_scales(
    values: &[f64],
    rates: &[f64],
    count: f32,
    bars_top: f32,
    bars_bottom: f32,
) -> Scales {
    let (mut lo, mut hi) = nice(
        values.iter().copied().fold(0.0, f64::min),
        values.iter().copied().fold(0.0, f64::max),
        10.0,
    );
    let lmin = rates.iter().copied().fold(0.0, f64::min);
    let lmax = rates.iter().copied().fold(0.0, f64::max);
    let mut left_ticks = ticks(lo, hi, f64::from(count));
    let mut left_step = tick_step(lo, hi, f64::from(count));

    // When the line crosses zero onto a side where the columns have no
    // gridlines, extend the shared scale on that side so zero stays aligned
    // and every line point remains inside the plot.
    if lmin < 0.0 && left_ticks.iter().all(|v| *v >= 0.0) {
        let neg_share = lmin.abs() / (lmin.abs() + lmax.max(0.0));
        let total = left_ticks.len().saturating_sub(1).max(2);
        let extra = ((total as f64 * neg_share).round() as usize).clamp(1, (total / 2).max(1));
        lo = -(extra as f64) * left_step;
        left_step = tick_step(lo, hi, f64::from(count));
        lo = (lo / left_step).floor().min(-1.0) * left_step;
        left_ticks = ticks(lo, hi, f64::from(count));
    }
    if lmax > 0.0 && left_ticks.iter().all(|v| *v <= 0.0) {
        let pos_share = lmax / (lmax + lmin.abs());
        let total = left_ticks.len().saturating_sub(1).max(2);
        let extra = ((total as f64 * pos_share).round() as usize).clamp(1, (total / 2).max(1));
        hi = (extra as f64) * left_step;
        left_step = tick_step(lo, hi, f64::from(count));
        hi = (hi / left_step).ceil().max(1.0) * left_step;
        left_ticks = ticks(lo, hi, f64::from(count));
    }

    let pos_steps = left_ticks.iter().filter(|v| **v > 0.0).count();
    let neg_steps = left_ticks.iter().filter(|v| **v < 0.0).count();
    let need_pos = if pos_steps > 0 && lmax > 0.0 {
        lmax / pos_steps as f64
    } else {
        0.0
    };
    let need_neg = if neg_steps > 0 && lmin < 0.0 {
        lmin.abs() / neg_steps as f64
    } else {
        0.0
    };
    let raw = need_pos.max(need_neg);
    let right_step = if raw > 0.0 && raw.is_finite() {
        let mag = 10_f64.powf(raw.log10().floor());
        [1.0, 2.0, 2.5, 5.0, 10.0]
            .iter()
            .map(|m| m * mag)
            .find(|s| {
                *s * pos_steps as f64 + 1e-12 * *s >= lmax
                    && *s * neg_steps as f64 + 1e-12 * *s >= lmin.abs()
            })
            .unwrap_or(10.0 * mag)
    } else {
        1.0
    };

    let rticks: Vec<f64> = left_ticks
        .iter()
        .map(|v| {
            let step_idx = (*v / left_step).round();
            if step_idx == 0.0 {
                0.0
            } else {
                step_idx * right_step
            }
        })
        .collect();
    let ratio = right_step / left_step;
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: bars_bottom,
        r1: bars_top,
    };
    let ly = Linear {
        d0: lo * ratio,
        d1: hi * ratio,
        r0: bars_bottom,
        r1: bars_top,
    };
    Scales {
        lo,
        hi,
        left_ticks,
        rticks,
        y,
        ly,
    }
}

/// How far a column value lifts to pass a point sitting at its bar's end:
/// its own height and the point's clearance on both sides, and a pixel
/// over (24 px), so a point never leaves a value out where no left axis is
/// drawn, as on ADR-159's floors.
fn point_lift(c: &Ctx) -> f32 {
    let clear = c.t.marks.point_radius_highlight + LINE_LABEL_CLEAR;
    (c.value_style().size + 2.0 * clear).ceil() + 1.0
}

/// Bounding box for a centred text label of width `w` and size `size`.
fn label_rect(cx: f32, baseline: f32, w: f32, size: f32) -> Rect {
    Rect::from_ltrb(
        cx - w / 2.0,
        baseline - 0.85 * size,
        cx + w / 2.0,
        baseline + 0.15 * size,
    )
}

/// Places column values tallest first, each in its series' format in `nfs`,
/// keeping each value within its category's band step and clear of every
/// other column, every already-placed column value, the line's path and
/// points, the legend above and both value axes. A value never lifts to dodge
/// another column or column value; only where the line or a point grazes its
/// bar's end may it nudge outward, up to `lift` px.
#[allow(
    clippy::too_many_arguments,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn place_column_values(
    c: &Ctx,
    col_rects: &[(usize, usize, f64, Rect)],
    pts: &[(usize, f32, f32)],
    path: &[(f32, f32)],
    nfs: &[NumberFormat],
    band_step: f32,
    top_bound: f32,
    left_bound: f32,
    tick_x: f32,
    lift: f32,
    line_width: f32,
) -> Vec<PlacedColValue> {
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let dot_r = c.t.marks.point_radius_highlight;
    let line_half = line_width / 2.0;
    let max_lift = lift.ceil() as u16;

    // Tallest first so the taller series claims its space before a short
    // neighbour beside it.
    let mut order: Vec<usize> = (0..col_rects.len()).collect();
    order.sort_by(|&a, &b| {
        col_rects[b]
            .2
            .abs()
            .total_cmp(&col_rects[a].2.abs())
            .then_with(|| col_rects[a].0.cmp(&col_rects[b].0))
            .then_with(|| col_rects[a].1.cmp(&col_rects[b].1))
    });

    let mut placed: Vec<PlacedColValue> = Vec::new();
    let mut placed_boxes: Vec<Rect> = Vec::new();
    for idx in order {
        let (xi, si, v, rect) = col_rects[idx];
        let cx = rect.center_x();
        let base = if v >= 0.0 {
            rect.top - off + (MIDDLE * vs.size).round()
        } else {
            rect.bottom + off + (0.85 * vs.size).round()
        };

        let clear_static = |bx: Rect| -> bool {
            if bx.top < top_bound || bx.left < left_bound || bx.right + LINE_LABEL_GAP > tick_x {
                return false;
            }
            let clear_cols = col_rects
                .iter()
                .filter(|&&(x2, s2, _, _)| !(x2 == xi && s2 == si))
                .all(|&(_, _, _, r)| {
                    bx.right <= r.left
                        || bx.left >= r.right
                        || bx.bottom <= r.top
                        || bx.top >= r.bottom
                });
            if !clear_cols {
                return false;
            }
            placed_boxes.iter().all(|o| {
                bx.right + LINE_LABEL_CLEAR <= o.left
                    || bx.left >= o.right + LINE_LABEL_CLEAR
                    || bx.bottom + LINE_LABEL_CLEAR <= o.top
                    || bx.top >= o.bottom + LINE_LABEL_CLEAR
            })
        };

        let text = nfs[si].format(v);
        let w = c.width_of(&text, vs);
        // Must clear columns and other column values at its natural height
        // so values never float into a staggered cloud over crowded bars.
        let found = if w > band_step || !clear_static(label_rect(cx, base, w, vs.size)) {
            None
        } else {
            (0..=max_lift).step_by(2).find_map(|lift| {
                let delta = f32::from(lift);
                let baseline = if v >= 0.0 { base - delta } else { base + delta };
                let bx = label_rect(cx, baseline, w, vs.size);
                (clear_static(bx) && clear_of_line_and_dots(bx, path, line_half, pts, dot_r, None))
                    .then(|| (text.clone(), baseline, bx))
            })
        };

        if let Some((text, baseline, bx)) = found {
            placed_boxes.push(bx);
            placed.push(PlacedColValue {
                xi,
                si,
                text,
                baseline,
                rect: bx,
            });
        }
    }
    // Emit in category/series order for stable scene ordering.
    placed.sort_by_key(|p| (p.xi, p.si));
    placed
}

/// Whether `bx` keeps [`LINE_LABEL_CLEAR`] clear of every segment in `path`
/// and every point circle in `pts` (excluding `skip_xi` when testing a point's
/// own label).
fn clear_of_line_and_dots(
    bx: Rect,
    path: &[(f32, f32)],
    line_half: f32,
    pts: &[(usize, f32, f32)],
    dot_r: f32,
    skip_xi: Option<usize>,
) -> bool {
    let dot_clear = dot_r + LINE_LABEL_CLEAR;
    for &(oi, px, py) in pts {
        if skip_xi == Some(oi) {
            continue;
        }
        let dx = px - px.clamp(bx.left, bx.right);
        let dy = py - py.clamp(bx.top, bx.bottom);
        if dx.hypot(dy) < dot_clear {
            return false;
        }
    }
    let pad_y = line_half + LINE_LABEL_CLEAR;
    let expanded = Rect::from_ltrb(
        bx.left - LINE_LABEL_CLEAR,
        bx.top - pad_y,
        bx.right + LINE_LABEL_CLEAR,
        bx.bottom + pad_y,
    );
    for pair in path.windows(2) {
        if segment_hits_rect(pair[0], pair[1], expanded) {
            return false;
        }
    }
    true
}

/// Analytic Liang-Barsky segment-versus-rectangle intersection test.
pub(super) fn segment_hits_rect(a: (f32, f32), b: (f32, f32), r: Rect) -> bool {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let mut t0 = 0.0_f32;
    let mut t1 = 1.0_f32;
    for (p, q) in [
        (-dx, a.0 - r.left),
        (dx, r.right - a.0),
        (-dy, a.1 - r.top),
        (dy, r.bottom - a.1),
    ] {
        if p.abs() < f32::EPSILON {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

/// Bounds and obstacles for line values. Columns themselves are not obstacles:
/// the line crosses them and each line value sits on a card-coloured knockout.
struct LineRoom<'a> {
    col_boxes: &'a [Rect],
    left_axis_boxes: &'a [Rect],
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    line_half: f32,
    dot_r: f32,
}

/// Where each of the line's values at points `pts` is written, by category:
/// its baseline, or `None` where no clear place exists.
///
/// Each point prefers over its point, or under it where both neighbours are
/// higher. Named points and the last point are chosen first and together; then
/// points with only one clear side; then remaining points fitting beside or
/// clear of those already written. Every written value stays clear of column
/// values, other line values, other points' dots, the line itself and both
/// axes, and every non-named value sits nearer its own point than any other.
#[allow(clippy::too_many_lines)] // Four placement passes read top to bottom.
fn placed(
    c: &Ctx,
    xs: &[String],
    pts: &[(usize, f32, f32)],
    widths: &[f32],
    room: &LineRoom<'_>,
) -> Vec<Option<f32>> {
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let path: Vec<(f32, f32)> = pts.iter().map(|(_, x, y)| (*x, *y)).collect();

    let span = |xi: usize, px: f32, py: f32| {
        let half = widths[xi] / 2.0 + LINE_LABEL_CLEAR;
        extrema(&path, px - half, px + half).unwrap_or((py, py))
    };
    let apart = |others: &[Rect], bx: Rect| {
        others.iter().all(|o| {
            bx.right + LINE_LABEL_GAP <= o.left
                || bx.left >= o.right + LINE_LABEL_GAP
                || bx.bottom + LINE_LABEL_CLEAR <= o.top
                || bx.top >= o.bottom + LINE_LABEL_CLEAR
        })
    };
    let valid_box = |xi: usize, px: f32, py: f32, baseline: f32, check_own: bool| -> bool {
        let bx = label_rect(px, baseline, widths[xi], vs.size);
        if bx.left < room.left
            || bx.right > room.right
            || bx.top < room.top
            || bx.bottom > room.bottom
        {
            return false;
        }
        if check_own && !belongs_to_point(&path, px, py, baseline, vs.size) {
            return false;
        }
        if !apart(room.col_boxes, bx) {
            return false;
        }
        let clear_left_axis = room.left_axis_boxes.iter().all(|l| {
            bx.left >= l.right + AXIS_CLEAR
                || l.left >= bx.right + AXIS_CLEAR
                || bx.bottom + AXIS_CLEAR <= l.top
                || bx.top >= l.bottom + AXIS_CLEAR
        });
        if !clear_left_axis {
            return false;
        }
        clear_of_line_and_dots(bx, &path, room.line_half, pts, room.dot_r, Some(xi))
    };
    let dot_span = |xi: usize, px: f32, py: f32| {
        let reach = widths[xi] / 2.0 + room.dot_r + LINE_LABEL_CLEAR;
        pts.iter()
            .filter(|&&(oi, ox, _)| oi != xi && (ox - px).abs() <= reach)
            .fold((py, py), |(lo, hi), &(_, _, oy)| (lo.min(oy), hi.max(oy)))
    };
    let over_at = |xi: usize, px: f32, py: f32| -> f32 {
        let (under, _) = span(xi, px, py);
        let (dot_top, _) = dot_span(xi, px, py);
        let clear_line = under - room.line_half - LINE_LABEL_CLEAR - 0.2 * vs.size;
        let clear_dots = dot_top - room.dot_r - LINE_LABEL_CLEAR - 0.15 * vs.size;
        (py - room.dot_r - off + (MIDDLE * vs.size).round())
            .min(clear_line.floor())
            .min(clear_dots.floor())
    };
    let below_at = |xi: usize, px: f32, py: f32| -> f32 {
        let (_, over) = span(xi, px, py);
        let (_, dot_bot) = dot_span(xi, px, py);
        let top_below = (py + room.dot_r + LINE_LABEL_CLEAR)
            .max(over + room.line_half + LINE_LABEL_CLEAR)
            .max(dot_bot + room.dot_r + LINE_LABEL_CLEAR);
        (top_below + 0.85 * vs.size).ceil()
    };

    // Valid candidates per point index in `pts`, ordered by preference: under
    // where both neighbours are higher (a trough), else over first.
    let candidates: Vec<Vec<f32>> = pts
        .iter()
        .enumerate()
        .map(|(i, &(xi, px, py))| {
            let prev_higher = i > 0 && pts[i - 1].2 < py;
            let next_higher = i + 1 < pts.len() && pts[i + 1].2 < py;
            let trough = prev_higher && next_higher;
            let (over, below) = (over_at(xi, px, py), below_at(xi, px, py));
            let sides = |d: f32| {
                if trough {
                    [below + d, over - d]
                } else {
                    [over - d, below + d]
                }
            };
            let mut at: Vec<f32> = sides(0.0)
                .into_iter()
                .filter(|&b| valid_box(xi, px, py, b, true))
                .collect();
            // A named point with no place nearer its own point than another's
            // drops the nearest-point check and moves on away from its point,
            // over or under, to the first place clear by every other rule.
            let mut d = 0.0;
            while at.is_empty()
                && c.leads(&xs[xi])
                && (over - d - 0.85 * vs.size >= room.top
                    || below + d + 0.15 * vs.size <= room.bottom)
            {
                at.extend(
                    sides(d)
                        .into_iter()
                        .filter(|&b| valid_box(xi, px, py, b, false)),
                );
                d += 2.0;
            }
            at
        })
        .collect();

    let beside = |written: &[Rect], bx: Rect| {
        written
            .iter()
            .all(|o| bx.right + LINE_LABEL_GAP <= o.left || bx.left >= o.right + LINE_LABEL_GAP)
    };
    let write = |baselines: &mut [Option<f32>],
                 written: &mut Vec<Rect>,
                 xi: usize,
                 px: f32,
                 b: Option<f32>| {
        if let Some(b) = b {
            baselines[xi] = Some(b);
            written.push(label_rect(px, b, widths[xi], vs.size));
        }
    };

    // Pass 1: the points the call named and the last point, chosen together
    // so as many as can be are written; a focus moves none (ADR-078). When several maximal choices tie, keep the one that
    // lets the remaining passes write the most line values overall.
    let mut keep_idx: Vec<usize> = pts
        .iter()
        .enumerate()
        .filter(|(_, (xi, _, _))| c.leads(&xs[*xi]))
        .map(|(i, _)| i)
        .collect();
    if let Some(last_i) = pts.len().checked_sub(1)
        && !keep_idx.contains(&last_i)
    {
        keep_idx.push(last_i);
    }
    let keep_boxes: Vec<Vec<Rect>> = keep_idx
        .iter()
        .map(|&i| {
            let (xi, px, _) = pts[i];
            candidates[i]
                .iter()
                .map(|&b| label_rect(px, b, widths[xi], vs.size))
                .collect()
        })
        .collect();
    let keep_choices: Vec<Vec<Option<usize>>> = if keep_idx.len() <= KEEP_SEARCH {
        best_choices(&keep_boxes, &|a, b| apart(&[*a], *b), 8)
    } else {
        let mut chosen: Vec<Rect> = Vec::new();
        vec![
            keep_boxes
                .iter()
                .map(|at| {
                    let k = at.iter().position(|&b| apart(&chosen, b));
                    if let Some(k) = k {
                        chosen.push(at[k]);
                    }
                    k
                })
                .collect(),
        ]
    };

    let complete = |choice: &[Option<usize>]| -> (Vec<Option<f32>>, usize) {
        let mut baselines: Vec<Option<f32>> = vec![None; xs.len()];
        let mut written: Vec<Rect> = Vec::new();
        for (n, &i) in keep_idx.iter().enumerate() {
            let (xi, px, _) = pts[i];
            write(
                &mut baselines,
                &mut written,
                xi,
                px,
                choice[n].map(|k| candidates[i][k]),
            );
        }

        // Pass 2a: points constrained from the start to a single clear side
        // claim it before unconstrained neighbours cascade into them.
        for (i, &(xi, px, _)) in pts.iter().enumerate().rev() {
            if baselines[xi].is_some() || candidates[i].len() != 1 {
                continue;
            }
            let b = candidates[i][0];
            if apart(&written, label_rect(px, b, widths[xi], vs.size)) {
                write(&mut baselines, &mut written, xi, px, Some(b));
            }
        }

        // Pass 2b: points with only one clear candidate left after Pass 2a.
        for (i, &(xi, px, _)) in pts.iter().enumerate().rev() {
            if baselines[xi].is_some() {
                continue;
            }
            let open: Vec<f32> = candidates[i]
                .iter()
                .copied()
                .filter(|&b| apart(&written, label_rect(px, b, widths[xi], vs.size)))
                .collect();
            if open.len() == 1 {
                write(&mut baselines, &mut written, xi, px, Some(open[0]));
            }
        }

        // Pass 3: remaining points that fit horizontally beside everything written.
        for (i, &(xi, px, _)) in pts.iter().enumerate().rev() {
            if baselines[xi].is_some()
                || !beside(&written, label_rect(px, 0.0, widths[xi], vs.size))
            {
                continue;
            }
            let pick = candidates[i]
                .iter()
                .copied()
                .find(|&b| apart(&written, label_rect(px, b, widths[xi], vs.size)));
            write(&mut baselines, &mut written, xi, px, pick);
        }

        // Pass 4: any remaining points that fit over or under clear of everything
        // written.
        for (i, &(xi, px, _)) in pts.iter().enumerate().rev() {
            if baselines[xi].is_some() {
                continue;
            }
            let pick = candidates[i]
                .iter()
                .copied()
                .find(|&b| apart(&written, label_rect(px, b, widths[xi], vs.size)));
            write(&mut baselines, &mut written, xi, px, pick);
        }

        let count = baselines.iter().flatten().count();
        (baselines, count)
    };

    let mut best_baselines: Vec<Option<f32>> = vec![None; xs.len()];
    let mut best_count = 0;
    for choice in &keep_choices {
        let (baselines, count) = complete(choice);
        if count > best_count || best_count == 0 {
            best_baselines = baselines;
            best_count = count;
            if best_count == pts.len() {
                break;
            }
        }
    }
    best_baselines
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

/// Up to `limit` maximal choices of places, by index into `boxes[n]`, for a
/// few labels so that as many as can be are written, every two `apart`, in
/// preference order.
fn best_choices<T>(
    boxes: &[Vec<T>],
    apart: &dyn Fn(&T, &T) -> bool,
    limit: usize,
) -> Vec<Vec<Option<usize>>> {
    fn go<T>(
        boxes: &[Vec<T>],
        apart: &dyn Fn(&T, &T) -> bool,
        limit: usize,
        at: usize,
        now: &mut Vec<Option<usize>>,
        best: &mut (usize, Vec<Vec<Option<usize>>>),
    ) {
        if at == boxes.len() {
            let n = now.iter().flatten().count();
            if n > best.0 {
                best.0 = n;
                best.1.clear();
                best.1.push(now.clone());
            } else if n == best.0 && best.1.len() < limit {
                best.1.push(now.clone());
            }
            return;
        }
        let left = boxes.len() - at;
        if now.iter().flatten().count() + left < best.0 {
            return;
        }
        if now.iter().flatten().count() + left == best.0 && best.1.len() >= limit {
            return;
        }
        for (k, b) in boxes[at].iter().enumerate() {
            let clear = now
                .iter()
                .enumerate()
                .all(|(m, c)| c.is_none_or(|c| apart(&boxes[m][c], b)));
            if clear {
                now.push(Some(k));
                go(boxes, apart, limit, at + 1, now, best);
                now.pop();
            }
        }
        now.push(None);
        go(boxes, apart, limit, at + 1, now, best);
        now.pop();
    }
    let mut best = (0, vec![vec![None; boxes.len()]]);
    go(boxes, apart, limit, 0, &mut Vec::new(), &mut best);
    best.1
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

#[cfg(test)]
mod tests {
    use skia_safe::Rect;

    use super::{belongs_to_point, best_choices, extrema, gaps};

    /// A gridline at y 50 from 0 to 100 is cut 2 px clear of each value box
    /// it passes through, in order across, and runs on past a box it
    /// misses.
    #[test]
    fn a_gridline_is_cut_two_pixels_clear_of_each_value_it_strikes() {
        let on = |l: f32, r: f32| Rect::from_ltrb(l, 45.0, r, 55.0);
        assert_eq!(gaps(50.0, (0.0, 100.0), &[]), vec![(0.0, 100.0)]);
        assert_eq!(
            gaps(50.0, (0.0, 100.0), &[on(60.0, 70.0), on(10.0, 20.0)]),
            vec![(0.0, 8.0), (22.0, 58.0), (72.0, 100.0)]
        );
        // Over and under the line by 2 px a box still cuts it; a hair more
        // and it does not.
        assert_eq!(
            gaps(43.0, (0.0, 100.0), &[on(10.0, 20.0)]),
            vec![(0.0, 8.0), (22.0, 100.0)]
        );
        assert_eq!(
            gaps(57.0, (0.0, 100.0), &[on(10.0, 20.0)]),
            vec![(0.0, 8.0), (22.0, 100.0)]
        );
        assert_eq!(
            gaps(42.9, (0.0, 100.0), &[on(10.0, 20.0)]),
            vec![(0.0, 100.0)]
        );
        assert_eq!(
            gaps(57.1, (0.0, 100.0), &[on(10.0, 20.0)]),
            vec![(0.0, 100.0)]
        );
    }

    /// A box over the line's start or end leaves only the run inside, two
    /// boxes 4 px apart leave no run between them, and a cut past the
    /// line's end leaves no run back to front.
    #[test]
    fn a_gridline_cut_at_its_ends_keeps_only_runs_inside_it() {
        let on = |l: f32, r: f32| Rect::from_ltrb(l, 45.0, r, 55.0);
        assert_eq!(
            gaps(50.0, (0.0, 100.0), &[on(-5.0, 5.0)]),
            vec![(7.0, 100.0)]
        );
        assert_eq!(
            gaps(50.0, (0.0, 100.0), &[on(95.0, 110.0)]),
            vec![(0.0, 93.0)]
        );
        assert_eq!(
            gaps(50.0, (0.0, 100.0), &[on(10.0, 30.0), on(34.0, 40.0)]),
            vec![(0.0, 8.0), (42.0, 100.0)]
        );
        assert_eq!(
            gaps(50.0, (0.0, 100.0), &[on(90.0, 110.0), on(120.0, 130.0)]),
            vec![(0.0, 88.0)]
        );
        assert_eq!(gaps(50.0, (0.0, 100.0), &[on(-10.0, 110.0)]), vec![]);
    }

    /// The highest and lowest the line runs between two places across: its
    /// points there and where it crosses each end, a step straight up taken
    /// whole, and nothing where the line does not reach.
    #[test]
    fn the_line_s_extremes_between_two_places_count_its_points_and_its_ends() {
        let path = [(0.0, 10.0), (10.0, 20.0), (20.0, 0.0)];
        assert_eq!(extrema(&path, 5.0, 15.0), Some((10.0, 20.0)));
        assert_eq!(extrema(&path, 12.0, 18.0), Some((4.0, 16.0)));
        assert_eq!(extrema(&path, 0.0, 0.0), Some((10.0, 10.0)));
        assert_eq!(extrema(&path, 20.0, 30.0), Some((0.0, 0.0)));
        assert_eq!(extrema(&path, 21.0, 30.0), None);
        assert_eq!(extrema(&path, -9.0, -1.0), None);
        let step = [(0.0, 40.0), (10.0, 40.0), (10.0, 5.0), (20.0, 5.0)];
        assert_eq!(extrema(&step, 10.0, 10.0), Some((5.0, 40.0)));
        assert_eq!(extrema(&step, 2.0, 8.0), Some((40.0, 40.0)));
    }

    /// A value belongs to its point while its middle is no farther from it
    /// than from any other point of the line.
    #[test]
    fn a_value_belongs_to_the_point_its_middle_is_nearest() {
        // Size 10: the middle stands 3.5 px over the baseline. At (5, 30)
        // the value is 20 px from its point and 20 px from the other: a tie
        // still belongs.
        let path = [(5.0, 50.0), (5.0, 10.0)];
        assert!(belongs_to_point(&path, 5.0, 50.0, 43.5, 10.0));
        assert!(belongs_to_point(&path, 5.0, 50.0, 33.5, 10.0));
        assert!(!belongs_to_point(&path, 5.0, 50.0, 33.4, 10.0));
        assert!(!belongs_to_point(&path, 5.0, 50.0, 23.5, 10.0));
    }

    /// Of three labels with two places each, where the first's first place
    /// meets the second's first and the third's first meets the second's
    /// second, the choices that write all three come first, in preference
    /// order, up to the limit asked.
    #[test]
    fn the_best_choices_write_the_most_labels_in_preference_order() {
        let boxes = vec![vec![0, 1], vec![10, 11], vec![20, 21]];
        let clash = |a: &i32, b: &i32| matches!((a.min(b), a.max(b)), (0, 10) | (11, 20));
        let apart = |a: &i32, b: &i32| !clash(a, b);
        let all = best_choices(&boxes, &apart, 8);
        assert_eq!(
            all,
            vec![
                vec![Some(0), Some(1), Some(1)],
                vec![Some(1), Some(0), Some(0)],
                vec![Some(1), Some(0), Some(1)],
                vec![Some(1), Some(1), Some(1)],
            ]
        );
        assert_eq!(best_choices(&boxes, &apart, 2), all[..2].to_vec());
        assert_eq!(best_choices(&boxes, &apart, 1), all[..1].to_vec());
        // Where no two can stand together, one is written, the first that
        // can be, and a label with no place is left out.
        let never = |_: &i32, _: &i32| false;
        assert_eq!(
            best_choices(&[vec![], vec![5], vec![6]], &never, 8),
            vec![vec![None, Some(0), None], vec![None, None, Some(0)]]
        );
    }
}
