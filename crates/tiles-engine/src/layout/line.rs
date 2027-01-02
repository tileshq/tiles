//! The line chart.

use std::collections::HashMap;

use skia_safe::Rect;
use tiles_intent::Scale;

use super::bandline::clear_of_line;
use super::{
    Cells, Ctx, LABEL_SHARE, MIDDLE, PAD, Under, f, overlaps, series_colors, spread_round,
};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scale::{Linear, log_domain, nice, points};
use crate::scene::{Anchor, Emphasis, Finish, Grow, Item, Part, Shape};

/// Space between a line's end and its name.
const END_LABEL_GAP: f32 = 5.0;

/// Space between end names, in label sizes, centre to centre (ADR-257).
const NAME_GAP: f32 = 1.5;

/// How far a name may sit from its line's end before it counts as moved.
const MOVED: f32 = 3.0;

/// How much further right a moved name stands, for its leader (ADR-257).
const LEADER_STEP: f32 = 7.0;

/// The periods of one series its line is drawn through: every one where
/// the plot has a pixel of width for each, else in each pixel the first,
/// lowest, highest and last, and every one `named`, so a long series keeps
/// its shape at the cost of a short one (ADR-164).
fn thinned(
    cells: &[Option<(f64, Vec<usize>)>],
    xpos: &[f32],
    named: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let present: Vec<usize> = (0..cells.len()).filter(|&i| cells[i].is_some()).collect();
    let (Some(&first), Some(&last)) = (present.first(), present.last()) else {
        return present;
    };
    if f(present.len()) <= (xpos[last] - xpos[first]).max(1.0) {
        return present;
    }
    let value = |i: usize| cells[i].as_ref().map_or(0.0, |(v, _)| *v);
    #[allow(clippy::cast_possible_truncation)] // A pixel column across a card.
    let pixel = |i: usize| xpos[i].floor() as i64;
    let mut out = Vec::new();
    let mut at = 0;
    while at < present.len() {
        let mut end = at;
        while end + 1 < present.len() && pixel(present[end + 1]) == pixel(present[at]) {
            end += 1;
        }
        let run = &present[at..=end];
        let low = run
            .iter()
            .copied()
            .min_by(|a, b| value(*a).total_cmp(&value(*b)));
        let high = run
            .iter()
            .copied()
            .max_by(|a, b| value(*a).total_cmp(&value(*b)));
        out.extend(
            [Some(run[0]), low, high, Some(run[run.len() - 1])]
                .into_iter()
                .flatten(),
        );
        out.extend(run.iter().copied().filter(|&i| named(i)));
        at = end + 1;
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Lines with points across ordered periods; one or several series,
/// optionally filled from zero (playbook M4), on an even or a log scale.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn line(c: &mut Ctx) -> f32 {
    let xs = c.distinct("x");
    let xcol = c.col("x").unwrap_or(0);
    let ycol = c.col("y").unwrap_or(0);
    let scol = c.col("series");
    let series: Vec<String> = if scol.is_some() {
        c.distinct("series")
    } else {
        vec![String::new()]
    };
    let x_at: HashMap<&str, usize> = xs
        .iter()
        .enumerate()
        .map(|(i, l)| (l.as_str(), i))
        .collect();
    let s_at: HashMap<&str, usize> = series
        .iter()
        .enumerate()
        .map(|(i, l)| (l.as_str(), i))
        .collect();
    // values[s][x] = (sum, rows)
    let mut grid: Cells = vec![vec![None; xs.len()]; series.len()];
    for (r, row) in c.intent.table.rows.iter().enumerate() {
        let Some(v) = row[ycol].number() else {
            continue;
        };
        let xi = x_at.get(row[xcol].label().as_str()).copied().unwrap_or(0);
        let si = scol.map_or(0, |s| {
            s_at.get(row[s].label().as_str()).copied().unwrap_or(0)
        });
        let cell = grid[si][xi].get_or_insert((0.0, Vec::new()));
        cell.0 += v;
        cell.1.push(r);
    }
    let values: Vec<f64> = grid.iter().flatten().flatten().map(|(v, _)| *v).collect();
    let area = c.form.options.area;
    let labelled = c.form.options.label_highlight;
    // A log scale draws each value's power of ten evenly apart, and writes
    // each in figures; the rules keep every value above zero (ADR-164).
    let log = c.intent.scale == Some(Scale::Log);
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let nf = if log { nf.in_figures() } else { nf };
    // A target's rule stays on the plot (ADR-165).
    let target = c.intent.target.as_ref().map(|t| t.value);
    let min = values
        .iter()
        .copied()
        .chain(target)
        .fold(f64::INFINITY, f64::min);
    let max = values
        .iter()
        .copied()
        .chain(target)
        .fold(f64::NEG_INFINITY, f64::max);
    let (min, max) = c
        .reach
        .map_or((min, max), |(low, high)| (min.min(low), max.max(high)));
    let h = c.plot_height(c.t.marks.plot_height);
    let count = (h / c.t.marks.tick_spacing).ceil();
    let (lo, hi) = if log {
        log_domain(min, max)
    } else if area {
        nice(min.min(0.0), max.max(0.0), f64::from(count))
    } else {
        nice(min, max, f64::from(count))
    };
    let tick_w = if log {
        c.log_tick_label_width(lo, hi, h)
    } else {
        c.tick_label_width(lo, hi, count)
    };
    let left = c.left + PAD + tick_w + c.t.marks.label_padding;
    // Several lines are named at their ends, as the gallery labels them,
    // when the names fit down the plot; otherwise a legend names them.
    let ls = c.label_style();
    let names = c.fit_all(&series, ls.with_weight(600), LABEL_SHARE / 2.0);
    let gap = NAME_GAP * ls.size;
    let direct = scol.is_some() && f(series.len()) * gap <= h;
    let target_text = c.target_text(&nf);

    let (colors, series_hl) = if scol.is_some() {
        series_colors(c, &series, false)
    } else {
        (vec![(Emphasis::Accent, c.pal.accent)], vec![false])
    };
    let mut top = c.top + PAD;
    if scol.is_some() && !direct {
        let entries: Vec<(String, (Emphasis, Rgba))> =
            series.iter().cloned().zip(colors.iter().copied()).collect();
        top += c.legend(&entries, c.top);
    }
    top += (c.label_style().size * 0.5).ceil();
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: top + h,
        r1: top,
    };
    let ymap = |v: f64| y.map(if log { v.log10() } else { v });
    let mut ends: Vec<(usize, f32)> = Vec::new();
    for (si, row) in grid.iter().enumerate() {
        if let Some((v, _)) = row.iter().rev().find_map(Option::as_ref) {
            ends.push((si, ymap(*v)));
        }
    }
    // The target's text sits at its rule among the lines' names, pushed
    // apart with them (ADR-165).
    let rule = target.map(ymap);
    if let Some(ty) = rule {
        ends.push((usize::MAX, ty));
    }
    // The names kept at their ends follow the call's highlight, so a focus
    // moves none (ADR-078).
    let fixed: Vec<usize> = (0..series.len())
        .filter(|&si| scol.is_some() && c.leads(&series[si]))
        .collect();
    if direct || rule.is_some() {
        if !direct {
            ends.retain(|e| e.0 == usize::MAX);
        }
        // The named line's name stays at its end; the others spread round it
        // (ADR-257).
        spread_round(&mut ends, &fixed, gap, (top, top + h));
    }
    let mut moved = vec![false; series.len()];
    if direct {
        for &(si, yy) in &ends {
            if si == usize::MAX {
                continue;
            }
            if let Some((v, _)) = grid[si].iter().rev().find_map(Option::as_ref) {
                moved[si] = (yy - ymap(*v)).abs() > MOVED;
            }
        }
    }
    let name_room = if direct {
        names
            .iter()
            .map(|n| c.width_of(n, ls.with_weight(600)))
            .fold(0.0, f32::max)
            + END_LABEL_GAP
            + if moved.iter().any(|m| *m) {
                LEADER_STEP
            } else {
                0.0
            }
    } else {
        0.0
    };
    let right = c.left + c.width - PAD - name_room.max(c.target_room(&nf));
    let step = c.intent.step;
    if log {
        c.log_y_axis(&y, left, right);
    } else {
        c.y_axis(&y, Some(count), left, right);
    }
    // Half a step pads the plot's left; when plain lines over two periods or
    // more are named at their ends, the last period sits at the plot's right
    // edge, so each name stands END_LABEL_GAP past its line's end (M8). A
    // lone period stays centred, and a step line keeps the right pad to hold
    // its last period to the plot's end (ADR-165).
    let xpos = if direct && !step && xs.len() > 1 {
        let pitch = (right - left) / (f(xs.len()) - 0.5);
        (0..xs.len()).map(|i| left + pitch * (0.5 + f(i))).collect()
    } else {
        points(xs.len(), left, right, 0.5)
    };
    let base = y.map(lo.max(0.0).min(hi));
    // The periods each line is drawn through, thinned to the plot's pixels
    // round the ones the call named, so a focus thins no other way.
    let drawn: Vec<Vec<usize>> = (0..series.len())
        .map(|si| thinned(&grid[si], &xpos, |xi| c.leads(&xs[xi])))
        .collect();
    // Paint the series the call named last, so they sit on top; a focused
    // one is lifted there without its targets changing places.
    let mut order: Vec<usize> = (0..series.len()).collect();
    order.sort_by_key(|&i| scol.is_some() && c.leads(&series[i]));
    let many = xs.len() > 40;
    // A spotlight on one of several lines draws it firm and the rest thin,
    // pointless, as the gallery's highlighted line does; with the named line
    // hidden through the legend, the rest stay as they were beside it.
    let spotlight = scol.is_some() && (series_hl.iter().any(|h| *h) || c.highlight_hidden());
    let held = |kept: &[usize]| {
        kept.last()
            .is_some_and(|&xi| xi + 1 == xs.len())
            .then_some(right)
    };
    for &si in &order {
        let pts: Vec<(f32, f32)> = drawn[si]
            .iter()
            .filter_map(|&xi| grid[si][xi].as_ref().map(|(v, _)| (xpos[xi], ymap(*v))))
            .collect();
        // A step line holds each value until the next, and the last
        // period's to the plot's end (ADR-165).
        let pts = if step {
            stairs(&pts, held(&drawn[si]))
        } else {
            pts
        };
        let (e, col) = colors[si];
        let lift = c.lifts(series_hl[si]);
        let path = pts.clone();
        let width = match (spotlight, series_hl[si]) {
            (true, true) => c.t.marks.line_width_named,
            (true, false) => c.t.marks.line_width_rest,
            _ => c.t.marks.line_width,
        };
        if area {
            let shape = Shape::Area {
                points: pts.clone(),
                base,
            };
            c.items.push(
                Item::new(Part::Mark, shape, e, col)
                    .highlighted(series_hl[si])
                    .finish(c.soft(e))
                    .lifted(lift)
                    .grow(Grow::Wipe),
            );
        }
        // The approved area's edge is its soft fill's firm cap, not a stroked
        // line (ADR-256); the labelled variant keeps its stroked line too.
        if pts.len() > 1 && (!area || labelled) {
            // A lone line sits a touch under full strength, as the prototype's does.
            let alpha = if scol.is_some() {
                1.0
            } else {
                c.t.marks.line_opacity
            };
            let shape = Shape::Line { points: pts, width };
            let glow = !area && spotlight && series_hl[si] && e != Emphasis::Bad;
            let mut item = Item::new(Part::Mark, shape, e, col.with_opacity(alpha))
                .highlighted(series_hl[si])
                .finish(if glow { Finish::Glow } else { Finish::Solid })
                .lifted(lift)
                .grow(Grow::Wipe);
            // The line draws its series: its first row, without hover text,
            // since each point carries the hover.
            item.datum = grid[si]
                .iter()
                .flatten()
                .find_map(|(_, rows)| rows.first().copied());
            c.items.push(item);
        }
        for &xi in &drawn[si] {
            let Some((v, rows)) = &grid[si][xi] else {
                continue;
            };
            let point_hl = c.is_highlight(&xs[xi]) || series_hl[si];
            let named_point = c.is_highlight(&xs[xi]);
            // A point the call named keeps its larger target while another
            // value is focused, and a focused one gains no target.
            let lead_point = c.leads(&xs[xi]);
            let tip = c.tip(rows, &nf);
            let kept = (lead_point && !named_point).then(|| {
                let shape = Shape::Circle {
                    cx: xpos[xi],
                    cy: ymap(*v),
                    r: c.t.marks.point_radius_highlight,
                };
                Item::new(Part::Hit, shape, e, col).datum(rows[0], tip.clone())
            });
            if (many || spotlight || step) && !named_point {
                let shape = Shape::Circle {
                    cx: xpos[xi],
                    cy: ymap(*v),
                    r: c.t.marks.point_radius,
                };
                c.items.push(
                    Item::new(Part::Hit, shape, e, col)
                        .datum(rows[0], tip)
                        .highlighted(point_hl),
                );
                c.items.extend(kept);
                continue;
            }
            // Every period gets its point; a named one gets a larger point
            // laid over it, both translucent, as the prototype layers them.
            let mut dots = vec![(c.t.marks.point_radius, (e, col))];
            if named_point {
                dots.push((c.t.marks.point_radius_highlight, c.named()));
            }
            for (k, (r, (pe, pc))) in dots.into_iter().enumerate() {
                let shape = Shape::Circle {
                    cx: xpos[xi],
                    cy: ymap(*v),
                    r,
                };
                let mut item = Item::new(
                    Part::Mark,
                    shape,
                    pe,
                    pc.with_opacity(c.t.marks.point_opacity),
                )
                .datum(rows[0], tip.clone())
                .highlighted(point_hl)
                .lifted(c.lifts(point_hl))
                .grow(Grow::Wipe);
                if k > 0 && !lead_point {
                    item.tip = None;
                }
                c.items.push(item);
            }
            c.items.extend(kept);
            // Over the point, unless its line runs through that spot; then
            // beside or under it, as a band line's named value (ADR-165).
            if named_point && labelled {
                let (pe, pc) = c.named();
                let vs = c.value_style();
                let at = c.items.len();
                let text = nf.format(*v);
                let (x, y, anchor) = clear_of_line(
                    &path,
                    (xpos[xi], ymap(*v)),
                    c.width_of(&text, vs),
                    vs.size,
                    c.t.marks.point_radius_highlight + c.t.marks.value_offset,
                    width / 2.0 + 1.0,
                    (left, right),
                );
                c.text(Part::Value, text, x, y, vs, anchor, (pe, pc));
                c.items[at].grow = Grow::Fade;
            }
        }
    }
    let spotlight_any = series_hl.iter().any(|h| *h) || c.highlight_hidden();
    if direct || rule.is_some() {
        for &(si, yy) in &ends {
            if si == usize::MAX {
                if let (Some(text), Some(ty)) = (target_text.clone(), rule) {
                    c.target_rule(text, ty, (left, right), yy + (MIDDLE * ls.size).round());
                }
                continue;
            }
            let named = series_hl[si];
            let (style, color) = if named {
                (ls.with_weight(600), colors[si])
            } else if spotlight_any {
                (ls, (Emphasis::Muted, c.pal.muted))
            } else {
                (ls, colors[si])
            };
            let moved_out = moved[si];
            let name_x = right + END_LABEL_GAP + if moved_out { LEADER_STEP } else { 0.0 };
            if moved_out {
                let (ex, ey) = grid[si]
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(xi, cell)| cell.as_ref().map(|(v, _)| (xpos[xi], ymap(*v))))
                    .unwrap_or((name_x - END_LABEL_GAP, yy));
                let (e, col) = colors[si];
                c.items.push(
                    Item::new(
                        Part::Guide,
                        Shape::Line {
                            points: vec![(ex, ey), (name_x - 2.0, yy)],
                            width: 1.0,
                        },
                        e,
                        col,
                    )
                    .grow(Grow::Fade),
                );
            }
            let at = c.items.len();
            c.text(
                Part::Legend,
                names[si].clone(),
                name_x,
                yy + (MIDDLE * style.size).round(),
                style,
                Anchor::Start,
                color,
            );
            c.items[at].grow = Grow::Fade;
        }
    }
    if let Some(note) = c.intent.note.clone() {
        // Beside the point of the period the call named, else the last point
        // of the series it named.
        let at_point = xs.iter().position(|x| c.leads(x)).and_then(|xi| {
            (0..series.len())
                .rev()
                .find_map(|si| grid[si][xi].as_ref().map(|(v, _)| (xpos[xi], ymap(*v))))
        });
        let named = |s: &String| scol.is_some() && c.leads(s);
        let at_series = series.iter().position(named).and_then(|si| {
            grid[si]
                .iter()
                .enumerate()
                .rev()
                .find_map(|(xi, cell)| cell.as_ref().map(|(v, _)| (xpos[xi], ymap(*v))))
        });
        if let Some((px, py)) = at_point.or(at_series) {
            let pr = c.t.marks.point_radius_highlight;
            let point = Rect::from_ltrb(px - pr, py - pr, px + pr, py + pr);
            let gap = c.t.marks.label_padding;
            // Clear of the points drawn and of every series' line, traced as
            // boxes as wide as the widest stroke every 2 px.
            let half = c.t.marks.line_width_named / 2.0;
            let paths: Vec<Vec<(f32, f32)>> = grid
                .iter()
                .zip(&drawn)
                .map(|(cells, kept)| {
                    let pts: Vec<(f32, f32)> = kept
                        .iter()
                        .filter_map(|&xi| cells[xi].as_ref().map(|(v, _)| (xpos[xi], ymap(*v))))
                        .collect();
                    if step { stairs(&pts, held(kept)) } else { pts }
                })
                .collect();
            let mut marks: Vec<Rect> = c
                .items
                .iter()
                .filter(|i| i.part == Part::Mark && matches!(i.shape, Shape::Circle { .. }))
                .map(Item::bounds)
                .collect();
            marks.push(point);
            for pair in paths.iter().flat_map(|p| p.windows(2)) {
                let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
                let steps = ((x1 - x0).hypot(y1 - y0) / 2.0).ceil().max(1.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // A few hundred steps.
                for k in 0..=steps as u32 {
                    #[allow(clippy::cast_precision_loss)]
                    let t = k as f32 / steps;
                    let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    marks.push(Rect::from_ltrb(x - half, y - half, x + half, y + half));
                }
            }
            let spots = |c: &Ctx, w: f32| {
                c.note_spots(w, point, gap, (left, right))
                    .into_iter()
                    .map(|(x, anchor)| (x, anchor, py - pr - gap))
                    .collect()
            };
            let rows = (top + ls.size, top + h - (0.2 * ls.size).ceil());
            // The point's own value, and its series' name at its end.
            let reach = point.with_outset((2.0 * gap, 2.0 * gap));
            let mut own = point;
            c.items
                .iter()
                .filter(|i| matches!(i.part, Part::Value | Part::Legend))
                .filter_map(|i| c.text_box(i))
                .filter(|b| overlaps(b, &reach))
                .for_each(|b| own.join(b));
            c.note(&note, spots, rows, &marks, (own, left));
        }
    }
    let bottom = top + h;
    c.plot = Rect::from_ltrb(left, top, right, bottom);
    let labels: Vec<(String, f32)> = xs.iter().cloned().zip(xpos).collect();
    let mut below = c.bottom_labels(&labels, bottom, Under::Points);
    if log {
        below += c.log_title((left, right), bottom + below, true);
    }
    bottom + below + PAD - c.top
}

/// A line's points as steps: each value held level until the next
/// period's, where the line rises or falls straight, and the last held to
/// `end` when the series reaches the last period (ADR-165).
fn stairs(pts: &[(f32, f32)], end: Option<f32>) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(pts.len() * 2);
    for pair in pts.windows(2) {
        out.push(pair[0]);
        out.push((pair[1].0, pair[0].1));
    }
    if let Some(&(x, y)) = pts.last() {
        out.push((x, y));
        if let Some(end) = end.filter(|end| *end > x) {
            out.push((end, y));
        }
    }
    out
}
