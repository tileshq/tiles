//! The column chart: vertical bars from zero, values above.

use skia_safe::Rect;

use super::{Ctx, MIDDLE, PAD, Under, text_rect};
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice};
use crate::scene::{Anchor, Corners, Grow, Item, Part, Shape};

/// Most columns that each carry their value; past this a column chart gets
/// a light axis and writes only the named values.
const MAX_LABELLED_COLUMNS: usize = 8;

/// How far a value may reach past its column's width and still count as
/// fitting it, as grouped columns measure their values.
const VALUE_SLACK: f32 = 2.0;

/// How far apart a named value keeps from the texts beside it, so two
/// values never read as one.
const VALUE_GAP: f32 = 2.0;

/// Ticks on that axis, as the gallery's column chart asks for.
const AXIS_TICKS: f32 = 4.0;

/// Vertical bars from zero, values above (playbook M1, M2).
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn columns(c: &mut Ctx) -> f32 {
    let pts = c.categories("y");
    let values: Vec<f64> = pts.iter().map(|p| p.value).collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    // The shorter form a value too wide for its column takes, as a headline
    // writes it: $412K.
    let short = NumberFormat::for_headline(&values).with_unit(c.intent.unit);
    // The forms a value is written in, longest first.
    let forms = [nf, short, short.shorter()];
    // A target's rule stays on the plot (ADR-165).
    let target = c.intent.target.as_ref().map(|t| t.value);
    // The target's value in the shortest form, which no other value takes.
    let target_two = target.map(|t| forms[2].format(t));
    let (lo, hi) = nice(
        values.iter().copied().chain(target).fold(0.0, f64::min),
        values.iter().copied().chain(target).fold(0.0, f64::max),
        10.0,
    );
    let (lo, hi) = c.reach.map_or((lo, hi), |(low, high)| {
        nice(
            values
                .iter()
                .copied()
                .chain(target)
                .fold(low.min(0.0), f64::min),
            values
                .iter()
                .copied()
                .chain(target)
                .fold(high.max(0.0), f64::max),
            10.0,
        )
    });
    let target_text = c.target_text(&nf);
    let vs = c.value_style();
    // The axis's room and the target's are measured once each: a card is
    // laid out again on every drag of the pane.
    let axis_left =
        || c.left + PAD + c.tick_label_width(lo, hi, AXIS_TICKS) + c.t.marks.label_padding;
    let plot_right = c.left + c.width - PAD - c.target_room(&nf);
    let band_from = |left: f32| {
        Band::new(
            pts.len(),
            left,
            plot_right,
            c.t.marks.band_padding_inner,
            c.t.marks.band_padding_outer,
        )
    };
    // Every value fits its column, as grouped columns test theirs; one wider
    // would run into the next column's.
    let column_room = band_from(if c.own { axis_left() } else { c.left + PAD }).width + VALUE_SLACK;
    // Each value's width in full, measured once: the loop below sets each
    // value's box from it rather than measuring its text again.
    let widths: Vec<f32> = values
        .iter()
        .map(|v| c.width_of(&nf.format(*v), vs))
        .collect();
    let fits = widths.iter().all(|w| *w <= column_room);
    // A few columns each carry their value; a long run, or columns too narrow
    // for their values, gets a light axis and only the named values, as the
    // gallery's twelve-month column does.
    let axis = pts.len() > MAX_LABELLED_COLUMNS || !fits;
    let labelled: Vec<bool> = pts
        .iter()
        .map(|p| !axis || c.is_highlight(&p.label))
        .collect();
    let room: Vec<bool> = pts.iter().map(|p| !axis || c.leads(&p.label)).collect();
    // Beside charts that show something else, its own axis as well.
    let axis = axis || c.own;
    let band = band_from(if axis { axis_left() } else { c.left + PAD });
    let h = c.plot_height(c.t.marks.plot_height);
    let off = c.t.marks.value_offset;
    let probe = Linear {
        d0: lo,
        d1: hi,
        r0: h,
        r1: 0.0,
    };
    // Room above the plot for the tallest labelled bar's value, and for the
    // top tick label when there is an axis. Only the call's named values take
    // room, so a focus moves no column; a focused one's value stands in the
    // gap under the header.
    let mut label_top = values
        .iter()
        .zip(&room)
        .filter(|(_, r)| **r)
        .map(|(v, _)| probe.map(v.max(0.0)) - off - vs.size * 0.5)
        .fold(0.0, f32::min);
    if axis {
        label_top = label_top.min(-c.label_style().size * 0.5);
    }
    // Vega rounds the room it keeps for marks up to whole pixels, and its
    // text box runs a pixel past the font size (measured: tests/reference.rs).
    let top = c.top + PAD + (1.0 - label_top).ceil();
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: top + h,
        r1: top,
    };
    let zero = y.map(0.0);
    let right = band.at(pts.len().saturating_sub(1)) + band.width;
    if axis {
        c.y_axis(&y, Some(AXIS_TICKS), band.start, right);
    }
    let tops: Vec<Rect> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (x0, yv) = (band.at(i), y.map(p.value));
            Rect::from_ltrb(x0, yv.min(zero), x0 + band.width, yv.max(zero))
        })
        .collect();
    let mut named: Option<(Rect, Rect)> = None;
    // The axis's tick labels count as written: a value may not meet them.
    let mut written: Vec<Rect> = c
        .items
        .iter()
        .filter(|t| t.part == Part::AxisLabel)
        .filter_map(|t| c.text_box(t))
        .collect();
    for (i, p) in pts.iter().enumerate() {
        let hl = c.is_highlight(&p.label);
        let (e, col) = c.mark_color(hl);
        let yv = y.map(p.value);
        let rect = tops[i];
        let corners = if p.value >= 0.0 {
            Corners::Top
        } else {
            Corners::Bottom
        };
        let first = c.leads(&p.label) && named.is_none();
        if first {
            named = Some((rect, rect));
        }
        let tip = c.tip(&p.rows, &nf);
        let shape = Shape::Rect {
            rect,
            radius: c.t.marks.bar_radius,
            corners,
        };
        c.items.push(
            Item::new(Part::Mark, shape, e, col)
                .datum(p.rows[0], tip)
                .highlighted(hl)
                .grow(Grow::FromY(zero)),
        );
        if !labelled[i] {
            continue;
        }
        // A value wider than its column takes the headline's three figures,
        // then its two, as a target's value does, and one that still does
        // not fit is left out, read from the axis. Two figures that would
        // read as the target's own value, for a value that is not it, are
        // not written: 94.6% is not shown as a 95% target met. Each form is
        // written and measured only when the one before it does not fit.
        let off_target = target.is_some_and(|t| (t - p.value).abs() > f64::EPSILON);
        let chosen = forms
            .iter()
            .enumerate()
            .map(|(k, f)| (k, f.format(p.value)))
            .filter(|(_, t)| !(off_target && target_two.as_ref() == Some(t)))
            .map(|(k, t)| {
                let w = if k == 0 {
                    widths[i]
                } else {
                    c.width_of(&t, vs)
                };
                (t, w)
            })
            .find(|(_, w)| *w <= band.width + VALUE_SLACK);
        let Some((text, w)) = chosen else {
            continue;
        };
        let center = if p.value >= 0.0 { yv - off } else { yv + off };
        let (x, baseline) = (band.center(i), center + (MIDDLE * vs.size).round());
        let vc = c.value_color(hl);
        let fade = c.items.len();
        c.text(Part::Value, text, x, baseline, vs, Anchor::Middle, vc);
        c.items[fade].grow = Grow::Fade;
        let value = Some(text_rect(w, x, baseline, vs, Anchor::Middle));
        // Named values on narrow columns: one that would meet another
        // column, or meet or come within `VALUE_GAP` of a value or tick
        // label already written, is left out, and read from the axis.
        if let Some(b) = value {
            let near = |w: &Rect, gap: f32| {
                b.left - gap < w.right
                    && w.left < b.right + gap
                    && b.top < w.bottom
                    && w.top < b.bottom
            };
            let others = tops.iter().enumerate().filter(|(j, _)| *j != i);
            if written.iter().any(|w| near(w, VALUE_GAP))
                || others.map(|(_, r)| r).any(|r| near(r, 0.0))
            {
                c.items.truncate(fade);
                continue;
            }
            written.push(b);
        }
        if let (true, Some((_, own)), Some(b)) = (first, named.as_mut(), value) {
            own.join(b);
        }
    }
    let bottom = y.map(lo);
    if let (Some(text), Some(t)) = (target_text, target) {
        let ty = y.map(t);
        let ls = c.label_style();
        c.target_rule(
            text,
            ty,
            (band.start, right),
            ty + (MIDDLE * ls.size).round(),
        );
    }
    c.plot = Rect::from_ltrb(band.start, top, right, bottom);
    if let (Some(note), Some(bar)) = (c.intent.note.clone(), named) {
        column_note(c, &note, bar, &tops, c.plot);
    }
    let labels: Vec<(String, f32)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.label.clone(), band.center(i)))
        .collect();
    let below = c.bottom_labels(&labels, bottom, Under::Bands);
    bottom + below + PAD - c.top
}

/// The note beside a named column, as gallery 27 sets "Checkout bug, 4 to
/// 9 Nov": muted, on the side with room, near the column's top and above
/// every column it passes over. `own` is the column with its value.
fn column_note(c: &mut Ctx, note: &str, (bar, own): (Rect, Rect), bars: &[Rect], plot: Rect) {
    let style = c.label_style();
    let gap = c.t.marks.label_padding;
    let spots = |c: &Ctx, w: f32| {
        c.note_spots(w, bar, gap, (plot.left, plot.right))
            .into_iter()
            .map(|(x, anchor)| {
                let r = text_rect(w, x, 0.0, style, anchor);
                let mut baseline = bar.top + style.size + 4.0;
                let crossed = bars
                    .iter()
                    .filter(|b| b.right > r.left && b.left < r.right)
                    .map(|b| b.top)
                    .fold(f32::MAX, f32::min);
                if baseline + 4.0 > crossed {
                    baseline = crossed - 6.0;
                }
                (x, anchor, baseline)
            })
            .collect()
    };
    let rows = (
        plot.top + style.size,
        plot.bottom - (0.2 * style.size).ceil(),
    );
    c.note(note, spots, rows, bars, (own, plot.left));
}
