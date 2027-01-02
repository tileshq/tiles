//! Columns side by side per category with a line of a second measure across
//! the same plot on its own zero-anchored right-hand axis.

use skia_safe::Rect;

use super::{Cells, Ctx, MIDDLE, PAD, Swatch, Under, f, series_colors};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice, tick_step, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Finish, Grow, Item, Part, PathOp, Shape};
use crate::text::Style;
use tiles_intent::{Tone, Unit};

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
/// The least contrast a line's values and right-hand ticks keep on the card:
/// the text floor `ink` and `muted` meet (ADR-163).
const LINE_TEXT_CONTRAST: f32 = 4.5;
/// How far a line's or a dot's halo reaches past its edge, in CSS px (ADR-255).
const HALO: f32 = 1.5;
/// Across and down padding around a change chip's text, in CSS px (ADR-255).
const CHIP_PAD: (f32, f32) = (6.0, 3.0);
/// Least space between a subtitle and a change chip beside it (ADR-255).
const CHIP_GAP: f32 = 8.0;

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

/// The period a change chip's change is against: category `f` written as
/// the axis writes it, short, for dates and `YYYY-MM` months, or as given
/// where every category is a month's name, a four-digit year (in order) or
/// a quarter ([`quarter`]). `None` for any other categories, names or
/// numbers alike: a change from the first to the last is no change over
/// time there (ADR-255).
fn chip_period(xs: &[String], f: usize) -> Option<String> {
    #[allow(clippy::cast_precision_loss)] // Category index, exact in f32.
    let all: Vec<(String, f32)> = xs
        .iter()
        .enumerate()
        .map(|(i, x)| (x.clone(), i as f32))
        .collect();
    let first_year = all
        .first()
        .and_then(|(x, _)| super::year_month(x))
        .map(|(y, _)| y);
    let one_year = first_year.is_some()
        && all
            .iter()
            .all(|(x, _)| super::year_month(x).is_some_and(|(y, _)| Some(y) == first_year));
    super::periods::readable(&all, false, |_| usize::MAX, xs.len())
        .filter(|ticks| ticks.len() == xs.len())
        .and_then(|ticks| ticks.get(f).map(|t| t.0.clone()))
        .or_else(|| {
            let ticks = super::month_ticks(&all, false, true, &[])?;
            (ticks.len() == xs.len()).then(|| {
                let text = ticks[f].0.clone();
                if one_year {
                    text.split_once(' ')
                        .map_or(text.clone(), |(m, _)| m.to_string())
                } else {
                    text
                }
            })
        })
        .or_else(|| {
            let years: Option<Vec<u32>> = xs.iter().map(|x| year(x)).collect();
            let periods = years.is_some_and(|y| y.windows(2).all(|w| w[0] < w[1]))
                || xs.iter().all(|x| quarter(x))
                || xs.iter().all(|x| super::month_name(x).is_some());
            periods.then(|| xs[f].clone())
        })
}

/// A four-digit year from 1900 to 2100.
fn year(label: &str) -> Option<u32> {
    if label.len() != 4 || !label.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    label.parse().ok().filter(|y| (1900..=2100).contains(y))
}

/// Whether `label` is a quarter, `Q1` to `Q4`, alone or with a four-digit
/// year before or after it: `Q1`, `Q1 2025`, `2025 Q1`.
fn quarter(label: &str) -> bool {
    let q = |w: &str| matches!(w, "Q1" | "Q2" | "Q3" | "Q4");
    match label.split_whitespace().collect::<Vec<_>>()[..] {
        [a] => q(a),
        [a, b] => (q(a) && year(b).is_some()) || (year(a).is_some() && q(b)),
        _ => false,
    }
}

/// Grouped columns from zero with their values over them (compact when full
/// numbers do not fit, a series in two figures where three do not, or
/// per-label with a left axis on a narrow card), and across the same plot a
/// line of the `line` measure in a series colour of its own on a
/// zero-anchored right-hand axis sharing the columns' gridlines. A line takes
/// the third category slot when its columns use fewer than three slots, and
/// the slot after its columns otherwise; a named line is drawn firm and keeps
/// its slot on every finding, a bad one too, where a change chip carries the
/// bad reading (ADR-240, ADR-255), and the columns keep their series colours.
/// The line writes its values only at its key points, the named ones and the
/// last first, then the first, the lowest and the highest (ADR-257). Its
/// values and right-hand ticks are written in its colour, or in muted text
/// where that colour stands under the 4.5:1 text floor on the card.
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
    let top0 = c.top;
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

    // Colours (ADR-240, ADR-255): columns keep their series colours, or
    // beside a single-series bar-line's named category the named one takes
    // the highlight and the rest slot 2; the line takes the third categorical
    // slot below three column series and the slot right after them otherwise,
    // and keeps that slot on every finding, a bad one too, firm when the
    // highlight names it. The line's values and right-hand ticks are written
    // in its colour, or in muted text where that colour stands under the
    // 4.5:1 text floor on the card.
    let (mut colors, series_hl) = series_colors(c, &series, true);
    let x_hl_any = !series_hl.iter().any(|b| *b) && xs.iter().any(|x| c.is_highlight(x));
    if !grouped
        && x_hl_any
        && let Some(color) = colors.first_mut()
    {
        *color = (Emphasis::Series(1), c.pal.categorical[1]);
    }
    let line_named = super::names_line(c.form, c.intent);
    // Count the column series of the card with every series shown, so a
    // hidden series never moves the line to another slot (ADR-214).
    let column_series = if let Some(all) = c.all {
        let yc = all.column("y").unwrap_or(0);
        let sc = all.column("series");
        let mut names: Vec<String> = Vec::new();
        for row in &all.table.rows {
            if row[yc].number().is_none() {
                continue;
            }
            let l = sc.map_or_else(|| c.column_name("y"), |s| row[s].label());
            if !names.contains(&l) {
                names.push(l);
            }
        }
        names.len().max(1)
    } else {
        series.len().max(1)
    };
    let line_slot = column_series.max(2);
    let line_i = line_slot % c.pal.series;
    let line_slot_color = (Emphasis::Series(line_i), c.pal.categorical[line_i]);
    let line_color = line_slot_color;
    let line_width = if line_named {
        c.t.marks.line_width_named
    } else {
        c.t.marks.line_width
    };
    let line_text = if line_color.1.contrast(c.pal.card) >= LINE_TEXT_CONTRAST {
        line_color
    } else {
        // Muted meets the text floor in every theme (the themes test checks it).
        (Emphasis::Muted, c.pal.muted)
    };
    // The values are placed clear of the line as the call drew it: a focus
    // that names the line, or takes the accent off it, draws it firm or thin
    // and moves no value (ADR-078).
    let call_names_line = c.intent.fields.get("line").is_some_and(|l| c.leads(l));
    let room_width = if call_names_line {
        c.t.marks.line_width_named
    } else {
        c.t.marks.line_width
    };
    // The bad reading of a line the highlight names moves into a change chip
    // beside the subtitle, or on a line of its own above the legend (ADR-255),
    // following the call's finding so a focus moves nothing (ADR-078).
    let call = if let Some(lead) = &c.intent.lead {
        super::without_focus(c.intent, lead)
    } else {
        c.intent.clone()
    };
    if super::names_line(c.form, &call) && call.claim.tone == Tone::Bad {
        let mut readings = line
            .iter()
            .enumerate()
            .filter_map(|(i, cell)| cell.as_ref().map(|(v, _)| (i, *v)));
        if let (Some((f, first)), Some((_, last))) = (readings.next(), readings.next_back())
            && let Some(label) = chip_period(&xs, f)
        {
            let delta = last - first;
            let change = if c.intent.line_unit == Some(Unit::Percent) {
                let plain = NumberFormat::for_values(&rates);
                let unit = if plain.format(delta.abs()).parse::<f64>() == Ok(1.0) {
                    "pt"
                } else {
                    "pts"
                };
                format!("{} {unit}", plain.signed(delta))
            } else {
                lf.signed(delta)
            };
            let full = format!("{change} vs {label}");
            let style = Style::new(c.t.text.subtitle_size, 600).tabular();
            let full_w = c.width_of(&full, style);
            let subtitle = c.items.iter().rev().find_map(|i| {
                if i.part != Part::Subtitle {
                    return None;
                }
                let Shape::Text {
                    text, x, y, style, ..
                } = &i.shape
                else {
                    return None;
                };
                Some((*x, *y, text.clone(), *style))
            });
            let beside = subtitle.and_then(|(x, y, text, sub_style)| {
                let start = x + c.width_of(&text, sub_style) + CHIP_GAP + CHIP_PAD.0;
                (start + full_w + CHIP_PAD.0 <= c.left + c.width).then_some((start, y))
            });
            let (text, chip_x, chip_y) = if let Some((x, y)) = beside {
                (full, x, y)
            } else {
                let line = (style.size * 1.6).ceil();
                let y = c.top + c.fonts.baseline_in_line(style.size, line);
                c.top += line + 4.0;
                let x = c.left + PAD + CHIP_PAD.0;
                let chars: Vec<char> = full.chars().collect();
                let room = c.left + c.width - CHIP_PAD.0 - x;
                (c.fit_end(&chars, style, room), x, y)
            };
            let chip_w = c.width_of(&text, style);
            let at = c.items.len();
            c.text(
                Part::Value,
                text,
                chip_x,
                chip_y,
                style,
                Anchor::Start,
                (Emphasis::Bad, c.pal.bad),
            );
            c.items[at].grow = Grow::Fade;
            if let Some(a) = chip_plate_alpha(c) {
                let bx = c.text_box(&c.items[at]).unwrap_or_else(|| {
                    Rect::from_ltrb(
                        chip_x,
                        chip_y - 0.85 * style.size,
                        chip_x + chip_w,
                        chip_y + 0.25 * style.size,
                    )
                });
                let plate = Item::new(
                    Part::Guide,
                    Shape::Rect {
                        rect: bx.with_outset(CHIP_PAD),
                        radius: 4.0,
                        corners: Corners::All,
                    },
                    Emphasis::Bad,
                    c.pal.bad.with_opacity(a),
                )
                .grow(Grow::Fade);
                c.items.insert(at, plate);
            }
        }
    }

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

    let (plot_x, col_rects, pts, path, has_left_axis, col_values) = if !call_names_line
        && let Some(placed) = wide_fits(&vec![full_nf; n]).ok().or_else(wide_compact)
    {
        (wide_x, wide_rects, wide_pts, wide_path, false, placed)
    } else {
        let narrow_x = layout_x(c.left + PAD + axis_w, true);
        let (narrow_rects, narrow_pts, narrow_path) = build_geometry(&narrow_x);
        let placed = if call_names_line {
            Vec::new()
        } else {
            let left_clear = narrow_x.axis_start - c.t.marks.label_padding + LINE_LABEL_GAP;
            place_column_values(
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
            )
        };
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
        let (e, col) = if x_hl_any && !grouped && named_x {
            c.named()
        } else {
            colors[si]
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
                .finish(c.bar_finish(e, hl || !line_named))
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

    // Card-coloured halo pieces where the line and its dots cross columns,
    // clipped to each column's rectangle (ADR-255).
    let mut halo_shapes: Vec<Vec<(f32, f32)>> = Vec::new();
    let halo_r = line_width / 2.0 + HALO;
    let dot_halo_r = dot_r + HALO;
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len > f32::EPSILON {
            let (nx, ny) = (-dy / len * halo_r, dx / len * halo_r);
            halo_shapes.push(vec![
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ]);
        }
    }
    for &(x, y) in &path {
        halo_shapes.push(disc(x, y, halo_r));
    }
    for &(_, x, y) in &pts {
        halo_shapes.push(disc(x, y, dot_halo_r));
    }
    for &(_, _, _, rect) in &col_rects {
        for poly in &halo_shapes {
            let piece = clip_to(poly, rect);
            if piece.len() < 3 {
                continue;
            }
            let mut ops = Vec::with_capacity(piece.len() + 1);
            if let Some(&(x, y)) = piece.first() {
                ops.push(PathOp::Move(x, y));
            }
            for &(x, y) in piece.iter().skip(1) {
                ops.push(PathOp::Line(x, y));
            }
            ops.push(PathOp::Close);
            c.items.push(
                Item::new(Part::Guide, Shape::Path { ops }, Emphasis::Card, c.pal.card)
                    .grow(Grow::Wipe),
            );
        }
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
            .finish(if line_named && le != Emphasis::Bad {
                Finish::Glow
            } else {
                Finish::Solid
            })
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
        let color = if named_point { c.named() } else { line_text };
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
    // colour, or in muted text where that colour stands under the 4.5:1 text
    // floor on the card.
    let right_from = c.items.len();
    for v in &scales.rticks {
        c.text(
            Part::AxisLabel,
            tf.format(*v),
            tick_x,
            scales.ly.map(*v) + (MIDDLE * label_style.size).round(),
            label_style,
            Anchor::Start,
            line_text,
        );
    }
    let rise = scales
        .rticks
        .first()
        .and_then(|v| {
            let item = c.items.get(right_from)?;
            Some(scales.ly.map(*v) - c.text_box(item)?.top)
        })
        .unwrap_or(0.0);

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
        // A scale whose top carries no tick keeps the room a tick label there
        // would take, so a shortened plot gives no more than it was asked
        // (ADR-204).
        .fold(bars_top - rise, f32::min);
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
    bottom + below + PAD - top0
}

/// A 24-sided approximation of the disc at (`cx`, `cy`) of radius `r`.
fn disc(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    (0..24_u16)
        .map(|i| {
            let a = std::f32::consts::TAU * f32::from(i) / 24.0;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Clips a convex polygon to `r`, Sutherland-Hodgman against its four edges.
fn clip_to(poly: &[(f32, f32)], r: Rect) -> Vec<(f32, f32)> {
    fn half(
        poly: &[(f32, f32)],
        value: impl Fn((f32, f32)) -> f32,
        bound: f32,
        above: bool,
    ) -> Vec<(f32, f32)> {
        let inside = |p: (f32, f32)| {
            if above {
                value(p) >= bound
            } else {
                value(p) <= bound
            }
        };
        let mut out = Vec::with_capacity(poly.len() + 2);
        let Some(&last) = poly.last() else {
            return out;
        };
        let mut prev = last;
        let mut prev_in = inside(prev);
        for &cur in poly {
            let cur_in = inside(cur);
            if cur_in != prev_in {
                let (a, b) = (value(prev), value(cur));
                let t = (bound - a) / (b - a);
                out.push((prev.0 + (cur.0 - prev.0) * t, prev.1 + (cur.1 - prev.1) * t));
            }
            if cur_in {
                out.push(cur);
            }
            prev = cur;
            prev_in = cur_in;
        }
        out
    }
    let mut out = poly.to_vec();
    out = half(&out, |p| p.0, r.left, true);
    out = half(&out, |p| p.0, r.right, false);
    out = half(&out, |p| p.1, r.top, true);
    half(&out, |p| p.1, r.bottom, false)
}

/// The largest faint red plate opacity that keeps the chip's text at 4.5:1
/// on the plate in the theme the card is drawn in, or `None` where none does
/// (ADR-255).
fn chip_plate_alpha(c: &Ctx) -> Option<f32> {
    [0.16, 0.14, 0.12, 0.10, 0.08, 0.06, 0.04, 0.02]
        .into_iter()
        .find(|&a| c.pal.bad.contrast(c.pal.card.mix(c.pal.bad, a)) >= LINE_TEXT_CONTRAST)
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
            // Side by side, two values keep the gap two line values keep:
            // nearer, "2" beside "2" reads as "22".
            placed_boxes.iter().all(|o| {
                bx.right + LINE_LABEL_GAP <= o.left
                    || bx.left >= o.right + LINE_LABEL_GAP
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

/// Where each of the line's key values at points `pts` is written, by
/// category: its baseline, or `None` where no clear place exists.
///
/// The line writes its values only at its key points (ADR-257): the points the
/// call names, the last, the first, and every point at its lowest or highest
/// value. Each point prefers over its point, or under it where both neighbours
/// are higher. Named points and the last point are chosen first and together;
/// then the first, lowest and highest points, each where it fits by the same
/// rules. Every written value stays clear of column values, other line values,
/// other points' dots, the line itself and both axes, and every non-named
/// value sits nearer its own point than any other.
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
    let (min_py, max_py) = pts.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY),
        |(lo, hi), &(_, _, py)| (lo.min(py), hi.max(py)),
    );
    // Equal values map to equal pixels, so the extremes compare exactly.
    #[allow(clippy::float_cmp)]
    let key: Vec<bool> = pts
        .iter()
        .enumerate()
        .map(|(i, &(xi, _, py))| {
            c.leads(&xs[xi]) || i == 0 || i + 1 == pts.len() || py == min_py || py == max_py
        })
        .collect();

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
            if !key[i] || baselines[xi].is_some() || candidates[i].len() != 1 {
                continue;
            }
            let b = candidates[i][0];
            if apart(&written, label_rect(px, b, widths[xi], vs.size)) {
                write(&mut baselines, &mut written, xi, px, Some(b));
            }
        }

        // Pass 2b: points with only one clear candidate left after Pass 2a.
        for (i, &(xi, px, _)) in pts.iter().enumerate().rev() {
            if !key[i] || baselines[xi].is_some() {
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
            if !key[i]
                || baselines[xi].is_some()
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
            if !key[i] || baselines[xi].is_some() {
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
