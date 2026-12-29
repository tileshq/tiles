//! The scatter plot, optionally sized by a third measure and cut into
//! named quarters (ADR-177).

use skia_safe::Rect;
use tiles_intent::Scale;

use super::bars::DASH;
use super::{Ctx, MIDDLE, PAD, TOP, Under, overlaps, symbol_radius, text_rect};
use crate::format::NumberFormat;
use crate::scale::{Linear, log_domain, nice, ticks};
use crate::scene::{Anchor, Emphasis, Grow, Item, Part, Shape};
use crate::text::Style;

/// The radius of the largest size, so the biggest bubble stays a fraction
/// of the plot's height (ADR-177).
pub(crate) const SIZE_RADIUS: f32 = 18.0;

/// The smallest radius a sized point is drawn at, so a size near zero
/// still shows a point to hover (ADR-177).
pub(crate) const SIZE_FLOOR: f32 = 2.0;

/// The opacity of a sized point the title does not name: grey at part
/// strength, so where points overlap each shows through (ADR-177).
pub(crate) const PART_OPACITY: f32 = 0.7;

/// The room between a quarter's name and its rules or the plot's edge.
const QUARTER_GAP: f32 = 6.0;

/// The room between the x tick labels and the size key, in the label's
/// size.
const KEY_GAP: f32 = 0.5;

/// The room between a labelled point and its label, and between the label
/// and any other point.
const LABEL_GAP: f32 = 5.0;

/// Where a named or focused point's label is written, and the box it takes.
struct Label {
    x: f32,
    base: f32,
    anchor: Anchor,
    shown: String,
    rect: Rect,
}

/// One point: its row, x, y, label and drawn radius.
struct Point {
    row: usize,
    x: f64,
    y: f64,
    label: String,
    size: Option<f64>,
    r: f32,
}

/// Points on two measures, the y measure on an even or a log scale;
/// highlighted items are labelled. A size role
/// draws each point's area in proportion to its size, and quadrants draw
/// two dashed rules that cut the plot into named quarters (ADR-177).
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn scatter(c: &mut Ctx) -> f32 {
    let (xc, yc) = (c.col("x").unwrap_or(0), c.col("y").unwrap_or(0));
    let lc = c.col("label");
    let sc = c.col("size");
    let mut pts: Vec<Point> = c
        .intent
        .table
        .rows
        .iter()
        .enumerate()
        .filter_map(|(r, row)| {
            let size = match sc {
                Some(s) => Some(row[s].number()?),
                None => None,
            };
            Some(Point {
                row: r,
                x: row[xc].number()?,
                y: row[yc].number()?,
                label: lc.map(|l| row[l].label()).unwrap_or_default(),
                size,
                r: symbol_radius(70.0),
            })
        })
        .collect();
    // Area, not radius, follows the size: the largest size takes
    // SIZE_RADIUS and every other the radius whose disc holds its share of
    // that area, but never less than the floor.
    let largest = pts.iter().filter_map(|p| p.size).fold(0.0, f64::max);
    for p in &mut pts {
        if let Some(s) = p.size {
            #[allow(clippy::cast_possible_truncation)] // A share of 1 or less.
            let share = if largest > 0.0 {
                (s / largest) as f32
            } else {
                0.0
            };
            p.r = (SIZE_RADIUS * share.sqrt()).max(SIZE_FLOOR);
        }
    }
    let sized = sc.is_some();
    // A sized plot is inset by its largest radius, so no bubble crosses the
    // plot's edge into the axis labels.
    let inset = if sized {
        pts.iter().map(|p| p.r).fold(0.0, f32::max)
    } else {
        0.0
    };
    let quadrants = c.intent.quadrants.clone();
    let mut xv: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let mut yv: Vec<f64> = pts.iter().map(|p| p.y).collect();
    let both = NumberFormat::for_values(&[xv.clone(), yv.clone()].concat());
    let sizes: Vec<f64> = pts.iter().filter_map(|p| p.size).collect();
    let size_format = NumberFormat::for_values(&sizes);
    // The rules stand on the scales, so the domains reach the values they
    // cut at.
    if let Some(q) = &quadrants {
        xv.push(q.x);
        yv.push(q.y);
    }
    let fold = |v: &[f64]| {
        (
            v.iter().copied().fold(f64::INFINITY, f64::min),
            v.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    let ((x0, x1), (y0, y1)) = (fold(&xv), fold(&yv));
    // Pad each domain so no point sits on the plot's edge, beside the axis
    // labels, without inventing a negative range for non-negative data.
    let padded = |lo: f64, hi: f64| {
        let span = if hi > lo { hi - lo } else { lo.abs().max(1.0) };
        let (plo, phi) = (lo - span * 0.06, hi + span * 0.06);
        nice(if lo >= 0.0 { plo.max(0.0) } else { plo }, phi, 10.0)
    };
    let (xlo, xhi) = padded(x0, x1);
    // A log scale holds each value between powers of ten, so it needs no
    // padding: the rules keep every value above zero (ADR-164).
    let log = c.intent.scale == Some(Scale::Log);
    let (ylo, yhi) = if log {
        log_domain(y0, y1)
    } else {
        padded(y0, y1)
    };
    let h = c.plot_height(c.t.marks.plot_height);
    let count = (h / c.t.marks.tick_spacing).ceil();
    let tick_w = if log {
        c.log_tick_label_width(ylo, yhi, h)
    } else {
        c.tick_label_width(ylo, yhi, count)
    };
    let ls = c.label_style();
    let left = c.left + PAD + tick_w + c.t.marks.label_padding;
    // Room for the last x tick label, written as the ticks will be.
    let xf = c.tick_format(&ticks(xlo, xhi, 6.0), false);
    let right = c.left + c.width - PAD - c.width_of(&xf.format(xhi), ls) / 2.0;
    let top = c.top + PAD + (ls.size * 0.5).ceil();
    let bottom = top + h;
    let y = Linear {
        d0: ylo,
        d1: yhi,
        r0: bottom - inset,
        r1: top + inset,
    };
    let x = Linear {
        d0: xlo,
        d1: xhi,
        r0: left + inset,
        r1: right - inset,
    };
    // A log scale places each value by its power of ten.
    let ymap = |v: f64| y.map(if log { v.log10() } else { v });
    if log {
        c.log_y_axis(&y, left, right);
    } else {
        c.y_axis(&y, None, left, right);
    }
    let xcount = ((right - left) / 80.0).ceil();
    let xt = ticks(xlo, xhi, f64::from(xcount));
    let xf = c.tick_format(&xt, false);
    let labels: Vec<(String, f32)> = xt.iter().map(|v| (xf.format(*v), x.map(*v))).collect();
    let plot = Rect::from_ltrb(left, top, right, bottom);
    let names = match &quadrants {
        Some(q) => {
            let (qx, qy) = (x.map(q.x), ymap(q.y));
            // The upright rule spans the gridlines, as the level rule does.
            let shade = (Emphasis::Neutral(0), c.pal.neutrals[0]);
            for points in [
                vec![(qx, top + inset), (qx, bottom - inset)],
                vec![(left, qy), (right, qy)],
            ] {
                let rule = Shape::Dashed {
                    points,
                    width: 1.0,
                    dash: DASH,
                    gap: DASH,
                };
                c.items
                    .push(Item::new(Part::Guide, rule, shade.0, shade.1).grow(Grow::Fade));
            }
            quarter_names(c, plot, (qx, qy), &q.names, ls)
        }
        None => Vec::new(),
    };
    // Unnamed points first, a sized plot's largest first so smaller ones
    // stay on top; the named points over them all. What the call named
    // orders them, so a focus moves no point (ADR-078).
    let mut order: Vec<usize> = (0..pts.len()).collect();
    order.sort_by(|&a, &b| {
        let named = |i: usize| c.leads(&pts[i].label);
        named(a).cmp(&named(b)).then(if sized {
            pts[b].r.total_cmp(&pts[a].r)
        } else {
            std::cmp::Ordering::Equal
        })
    });
    let leads: Vec<bool> = pts
        .iter()
        .map(|p| !p.label.is_empty() && c.leads(&p.label))
        .collect();
    let vs = c.value_style();
    // Where each point the call named or a focus highlights writes its
    // label, and the box it takes. Labels sit right of the point unless that
    // would leave the plot, or cross a quarter's name or come within the
    // label gap of another point where the other side does neither and
    // stays inside the plot. Where neither side is that clear, a label
    // still moves left of a name the right side crosses and the left does
    // not, so a quarter's name outranks a nearby point. Where neither side
    // holds the whole label, it is cut to the wider side's room, so it never
    // leaves the plot for the axis labels or the card's edge.
    let placed: Vec<Option<Label>> = pts
        .iter()
        .zip(&leads)
        .map(|(p, &lead)| {
            if !lead && (p.label.is_empty() || !c.is_highlight(&p.label)) {
                return None;
            }
            let (cx, cy, r) = (x.map(p.x), ymap(p.y), p.r);
            // Keep the label inside the plot, clear of the axis labels.
            let ly = cy.clamp(top + vs.size * 0.6, top + h - vs.size * 0.6);
            let base = ly + (MIDDLE * vs.size).round();
            let after = (cx + r + LABEL_GAP, Anchor::Start);
            let before = (cx - r - LABEL_GAP, Anchor::End);
            let (room_after, room_before) = (right - after.0, before.0 - left);
            let chars: Vec<char> = p.label.chars().collect();
            let whole = c.width_of(&p.label, vs);
            let unnamed = |(lx, anchor): (f32, Anchor)| {
                let b = text_rect(whole, lx, base, vs, anchor);
                !names.iter().any(|(_, n)| overlaps(&b, n))
            };
            let clear = |(lx, anchor): (f32, Anchor)| {
                let b = text_rect(whole, lx, base, vs, anchor);
                unnamed((lx, anchor))
                    && !pts.iter().filter(|q| q.row != p.row).any(|q| {
                        let (qx, qy, qr) = (x.map(q.x), ymap(q.y), q.r + LABEL_GAP);
                        overlaps(&b, &Rect::from_ltrb(qx - qr, qy - qr, qx + qr, qy + qr))
                    })
            };
            let ((lx, anchor), shown) = if whole <= room_after {
                if whole <= room_before
                    && !clear(after)
                    && (clear(before) || (!unnamed(after) && unnamed(before)))
                {
                    (before, p.label.clone())
                } else {
                    (after, p.label.clone())
                }
            } else if whole <= room_before {
                (before, p.label.clone())
            } else if room_after >= room_before {
                (after, c.fit_end(&chars, vs, room_after.max(0.0)))
            } else {
                (before, c.fit_end(&chars, vs, room_before.max(0.0)))
            };
            let w = c.width_of(&shown, vs);
            let rect = text_rect(w, lx, base, vs, anchor);
            Some(Label {
                x: lx,
                base,
                anchor,
                shown,
                rect,
            })
        })
        .collect();
    // A quarter's name gives way to a point the call named, and to its
    // label, that it would cross, whatever is focused.
    let named_boxes: Vec<Rect> = pts
        .iter()
        .zip(&placed)
        .zip(&leads)
        .filter(|(_, lead)| **lead)
        .flat_map(|((p, label), _)| {
            let (cx, cy, r) = (x.map(p.x), ymap(p.y), p.r);
            let mark = Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r);
            std::iter::once(mark).chain(label.as_ref().map(|l| l.rect))
        })
        .collect();
    let crossed: Vec<usize> = names
        .iter()
        .filter(|(_, n)| named_boxes.iter().any(|b| overlaps(b, n)))
        .map(|(at, _)| *at)
        .collect();
    for i in order {
        let p = &pts[i];
        let hl = !p.label.is_empty() && c.is_highlight(&p.label);
        let (e, col) = c.mark_color(hl);
        let alpha = match (sized, hl) {
            (true, false) => PART_OPACITY,
            _ if c.any_highlight() && !hl => 1.0,
            _ => 0.85,
        };
        let tip = c.tip_with(&[p.row], |role| match role {
            "y" if log => both.with_unit(c.intent.unit).in_figures(),
            "y" => both.with_unit(c.intent.unit),
            "size" => size_format,
            _ => both,
        });
        let (cx, cy, r) = (x.map(p.x), ymap(p.y), p.r);
        let shape = Shape::Circle { cx, cy, r };
        c.items.push(
            Item::new(Part::Mark, shape, e, col.with_opacity(alpha))
                .datum(p.row, tip)
                .highlighted(hl)
                .lifted(c.lifts(hl))
                .grow(Grow::Fade),
        );
        let Some(label) = placed[i].as_ref().filter(|_| hl) else {
            continue;
        };
        // A label only a focus writes is left out where it would cross a
        // quarter's name that stands.
        if !leads[i]
            && names
                .iter()
                .any(|(at, n)| !crossed.contains(at) && overlaps(&label.rect, n))
        {
            continue;
        }
        let at = c.items.len();
        c.text(
            Part::Value,
            label.shown.clone(),
            label.x,
            label.base,
            vs,
            label.anchor,
            (e, col),
        );
        c.items[at].grow = Grow::Fade;
        c.items[at].lifted = c.lifts(hl);
    }
    for at in crossed.into_iter().rev() {
        c.items.remove(at);
    }
    c.plot = plot;
    let mut below = c.bottom_labels(&labels, bottom, Under::Values);
    if log {
        below += c.log_title((left, right), bottom + below, true);
    }
    let key = if sized {
        let text = (c.left, c.left + c.width);
        size_key(c, largest, size_format, text, bottom + below, ls)
    } else {
        0.0
    };
    bottom + below + key + PAD - c.top
}

/// The size key: one muted line under the x tick labels that names what a
/// point's area counts and the largest size. It starts where the title and
/// subtitle start and is cut to the card's text width (ADR-177). Returns the
/// height it takes.
fn size_key(
    c: &mut Ctx,
    largest: f64,
    format: NumberFormat,
    (left, right): (f32, f32),
    under: f32,
    ls: Style,
) -> f32 {
    let name = c
        .intent
        .fields
        .get("size")
        .map(|n| tiles_intent::text::drawable(n))
        .unwrap_or_default();
    let name = if name.is_empty() {
        "the size".to_string()
    } else {
        name
    };
    let most = format.format(largest);
    // The longest wording the text width holds, so a narrow card keeps the
    // size's name before the largest size; the shortest is cut to fit.
    let wordings = [
        format!("Bubble area is {name}, largest {most}"),
        format!("Area is {name}, largest {most}"),
        format!("Bubble area is {name}"),
        format!("Area is {name}"),
    ];
    let room = right - left;
    let shown = wordings
        .iter()
        .find(|w| c.width_of(w, ls) <= room)
        .cloned()
        .unwrap_or_else(|| {
            let chars: Vec<char> = wordings[3].chars().collect();
            c.fit_end(&chars, ls, room)
        });
    let gap = (ls.size * KEY_GAP).round();
    let base = under + gap + (TOP * ls.size).round();
    let at = c.items.len();
    c.text(
        Part::AxisLabel,
        shown,
        left,
        base,
        ls,
        Anchor::Start,
        (Emphasis::Muted, c.pal.muted),
    );
    c.items[at].grow = Grow::Fade;
    gap + ls.size
}

/// Writes each named quarter's name in the top corner of its quarter away
/// from the upright rule, cut to the quarter's width; a quarter too small
/// for a line, or for more than an ellipsis, goes unnamed. Returns each
/// name's item index and box.
fn quarter_names(
    c: &mut Ctx,
    plot: Rect,
    (qx, qy): (f32, f32),
    names: &[String; 4],
    ls: Style,
) -> Vec<(usize, Rect)> {
    let muted = (Emphasis::Muted, c.pal.muted);
    let mut drawn = Vec::new();
    // Top left, top right, bottom left, bottom right, as QUARTERS orders them.
    let quarters = [
        (Rect::from_ltrb(plot.left, plot.top, qx, qy), false),
        (Rect::from_ltrb(qx, plot.top, plot.right, qy), true),
        (Rect::from_ltrb(plot.left, qy, qx, plot.bottom), false),
        (Rect::from_ltrb(qx, qy, plot.right, plot.bottom), true),
    ];
    for (name, (quarter, at_right)) in names.iter().zip(quarters) {
        if name.trim().is_empty() || quarter.height() < ls.size + 2.0 * QUARTER_GAP {
            continue;
        }
        let room = quarter.width() - 2.0 * QUARTER_GAP;
        let chars: Vec<char> = name.chars().collect();
        let shown = if room > 0.0 {
            c.fit_end(&chars, ls, room)
        } else {
            String::new()
        };
        if shown.chars().filter(|ch| *ch != '…').count() < 2 || c.width_of(&shown, ls) > room {
            continue;
        }
        let (tx, anchor) = if at_right {
            (quarter.right - QUARTER_GAP, Anchor::End)
        } else {
            (quarter.left + QUARTER_GAP, Anchor::Start)
        };
        let base = (quarter.top + QUARTER_GAP + 0.75 * ls.size).round();
        let w = c.width_of(&shown, ls);
        let at = c.items.len();
        c.text(Part::AxisLabel, shown, tx, base, ls, anchor, muted);
        c.items[at].grow = Grow::Fade;
        drawn.push((at, text_rect(w, tx, base, ls, anchor)));
    }
    drawn
}
