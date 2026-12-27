//! Ranked horizontal bars, and the lollipop and dot forms drawn the same way.

use skia_safe::Rect;

use super::{Ctx, LABEL_SHARE, MIDDLE, PAD, Under, f};
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};

/// Space between a lollipop's average rule and text beside it.
const RULE_GAP: f32 = 4.0;

/// Ticks on a lollipop's value axis, as the gallery's lollipop asks for.
const LOLLIPOP_TICKS: f64 = 5.0;

/// A lollipop's plot height and top padding, as the gallery's lollipop sets them.
const LOLLIPOP_HEIGHT: f32 = 240.0;

const LOLLIPOP_TOP: f32 = 18.0;

/// A dashed rule's dash and gap, as the lollipop's average and a
/// scatter's quadrant rules draw it.
pub(super) const DASH: f32 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BarStyle {
    Bar,
    Lollipop,
    Dot,
}

/// Ranked horizontal bars, stems or dots, labels on the left, values at
/// the end.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn bars(c: &mut Ctx, style: BarStyle) -> f32 {
    let pts = c.categories("y");
    let values: Vec<f64> = pts.iter().map(|p| p.value).collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let ls = c.label_style();
    let vs = c.row_value_style();
    let off = c.t.marks.row_value_offset;
    let names: Vec<String> = pts.iter().map(|p| p.label.clone()).collect();
    let labels = c.fit_all(&names, ls, LABEL_SHARE);
    let widest = labels.iter().map(|l| c.width_of(l, ls)).fold(0.0, f32::max);
    // The first row the call named carries the note, after its value or
    // wherever the bars leave room.
    let noted = pts.iter().position(|p| c.leads(&p.label));
    let note = c.intent.note.clone().filter(|_| noted.is_some());
    let dot = c.t.marks.head_radius;
    let extra = if style == BarStyle::Bar { 0.0 } else { dot };
    let left = c.left + PAD + widest + c.t.marks.label_padding + extra;
    #[cfg(feature = "compose")]
    let left = c.bars.map_or(left, |(at, _)| left.max(at));
    let lollipop = style == BarStyle::Lollipop;
    // A lollipop marks the average with a dashed rule, named above the plot,
    // over a value axis, as the gallery's lollipop does. One row is its own
    // mean, so it has none unless the intent sends an average.
    let average = if lollipop {
        c.col("average")
            .and_then(|a| c.intent.table.rows.iter().find_map(|r| r[a].number()))
            .or_else(|| {
                (pts.len() > 1).then(|| values.iter().sum::<f64>() / f64::from(f(values.len())))
            })
    } else {
        None
    };
    // A dot plot rules the value its title names among its rows, named in
    // the title's words, as a lollipop rules its average (M10).
    let rule = match average {
        Some(avg) => Some((avg, format!("Average {}", nf.format(avg)))),
        None if style == BarStyle::Dot => {
            title_value(&c.intent.title, &c.column_name("y"), &values)
        }
        None => None,
    };
    // From here the average is where the rule stands, whichever it marks.
    let average = rule.as_ref().map(|(v, _)| *v);
    // Bars, stems and dots all start their scale at zero, so a dot's
    // distance along its row reads as its value, as a bar's length does.
    let scaled = values.iter().copied().chain(average);
    let (lo, hi) = nice(
        scaled.clone().fold(0.0, f64::min),
        scaled.fold(0.0, f64::max),
        if lollipop { LOLLIPOP_TICKS } else { 10.0 },
    );
    #[cfg(feature = "compose")]
    let (lo, hi) = match c.reach {
        Some((low, high)) if style == BarStyle::Bar => nice(lo.min(low), hi.max(high), 10.0),
        _ => (lo, hi),
    };
    let tf = c.tick_format(&ticks(lo, hi, LOLLIPOP_TICKS), true);
    // The scale runs to the card's edge and only narrows as far as the
    // value label that would overhang it needs, as Vega's fit-x does: with a
    // nice domain the longest bar rarely reaches the end.
    let limit = c.left + c.width - PAD;
    let label_w = |v: f64| c.width_of(&nf.format(v), vs);
    let widest_value = values.iter().map(|v| label_w(*v)).fold(0.0, f32::max);
    let value_room = widest_value + off;
    // A value is written past its bar's far end from zero: a negative bar's
    // right of zero.
    let zero = lo.max(0.0).min(hi);
    let right = values.iter().fold(limit, |right, v| {
        #[allow(clippy::cast_possible_truncation)] // A share of the scale, 0 to 1.
        let t = ((v.max(zero) - lo) / (hi - lo)) as f32;
        let room = limit - left - extra - off - label_w(*v);
        if t > 0.0 {
            right.min(left + room / t)
        } else {
            right
        }
    });
    let mut right = right.max(limit - value_room - extra).max(left + 1.0);
    if lollipop {
        right = right.min(limit - c.width_of(&tf.format(hi), ls) / 2.0);
    }
    // A value written past the average's rule fits on the card too.
    if let Some(avg) = average {
        #[allow(clippy::cast_possible_truncation)] // A share of the scale, 0 to 1.
        let t = ((avg - lo) / (hi - lo)) as f32;
        if t > 0.0 {
            right = right.min(left + (limit - left - RULE_GAP - widest_value) / t);
        }
    }
    #[cfg(feature = "compose")]
    if let Some((_, length)) = c.bars {
        right = right.min(left + length).max(left + 1.0);
    }
    let x = Linear {
        d0: lo,
        d1: hi,
        r0: left,
        r1: right,
    };
    let inner = c.t.marks.band_padding_inner;
    let outer = c.t.marks.band_padding_outer;
    // Few rows fill the plot height, as the prototype's ranked bar does;
    // many rows keep a readable step and the card grows.
    let span_of = |step: f32| step * (f(pts.len()) - inner + 2.0 * outer);
    let height = if lollipop {
        LOLLIPOP_HEIGHT
    } else {
        c.t.marks.plot_height
    };
    let closest = c.t.marks.row_step;
    let step = c.row_step(closest.max(height / span_of(1.0)), span_of(1.0), closest);
    // Room above the rows for the rule's name: the gallery's top padding
    // and the name's line over it.
    let name_line = average.map_or(0.0, |_| (ls.size + 2.0).ceil());
    let named_room = if lollipop {
        LOLLIPOP_TOP - PAD + name_line
    } else {
        name_line
    };
    let top = c.top + PAD + named_room;
    let span = span_of(step);
    let band = Band::new(pts.len(), top, top + span, inner, outer);
    let base = x.map(zero);
    let dashes_from = c.items.len();
    if let Some((avg, text)) = rule {
        let ax = x.map(avg);
        let shade = (Emphasis::Neutral(0), c.pal.neutrals[0]);
        let mut y0 = top;
        while y0 < top + span {
            let dash = Shape::Line {
                points: vec![(ax, y0), (ax, (y0 + DASH).min(top + span))],
                width: 1.0,
            };
            c.items
                .push(Item::new(Part::Guide, dash, shade.0, shade.1).grow(Grow::Fade));
            y0 += 2.0 * DASH;
        }
        let w = c.width_of(&text, ls);
        let (tx, anchor) = if ax + RULE_GAP + w <= limit {
            (ax + RULE_GAP, Anchor::Start)
        } else {
            (ax - RULE_GAP, Anchor::End)
        };
        let at = c.items.len();
        c.text(
            Part::AxisLabel,
            text,
            tx,
            top - 2.0 - (0.2 * ls.size).round(),
            ls,
            anchor,
            shade,
        );
        c.items[at].grow = Grow::Fade;
    }
    let dashes = dashes_from..c.items.len();
    let mut note_at = None;
    for (i, p) in pts.iter().enumerate() {
        let hl = c.is_highlight(&p.label);
        let (e, col) = c.mark_color(hl);
        let cy = band.center(i);
        let xv = x.map(p.value);
        let muted = (Emphasis::Muted, c.pal.muted);
        c.text(
            Part::AxisLabel,
            labels[i].clone(),
            c.left + PAD + widest,
            cy + (MIDDLE * ls.size).round(),
            ls,
            Anchor::End,
            muted,
        );
        let tip = c.tip(&p.rows, &nf);
        match style {
            BarStyle::Bar => {
                let thick = band.width * c.t.marks.bar_band;
                let (y0, y1) = (cy - thick / 2.0, cy + thick / 2.0);
                let (rect, corners) = if p.value >= 0.0 {
                    (Rect::from_ltrb(base, y0, xv, y1), Corners::Right)
                } else {
                    (Rect::from_ltrb(xv, y0, base, y1), Corners::Left)
                };
                let shape = Shape::Rect {
                    rect,
                    radius: c.t.marks.bar_radius,
                    corners,
                };
                c.items.push(
                    Item::new(Part::Mark, shape, e, col)
                        .datum(p.rows[0], tip)
                        .highlighted(hl)
                        .grow(Grow::FromX(base)),
                );
            }
            BarStyle::Lollipop => {
                let stem = Shape::Line {
                    points: vec![(base, cy), (xv, cy)],
                    width: c.t.marks.stem_width,
                };
                c.items.push(
                    Item::new(Part::Mark, stem, e, col)
                        .datum(p.rows[0], tip.clone())
                        .highlighted(hl)
                        .grow(Grow::FromX(base)),
                );
                // An unnamed head is a shade darker than its stem, as in the gallery.
                let (he, hc) = if e == Emphasis::Grey {
                    (Emphasis::Neutral(0), c.pal.neutrals[0])
                } else {
                    (e, col)
                };
                let head = Shape::Circle { cx: xv, cy, r: dot };
                c.items.push(
                    Item::new(Part::Mark, head, he, hc)
                        .datum(p.rows[0], tip)
                        .highlighted(hl)
                        .grow(Grow::FromX(base)),
                );
            }
            BarStyle::Dot => {
                let track = Shape::Line {
                    points: vec![(left, cy), (right, cy)],
                    width: 1.0,
                };
                c.items
                    .push(Item::new(Part::Guide, track, Emphasis::Grid, c.pal.grid));
                let head = Shape::Circle { cx: xv, cy, r: dot };
                c.items.push(
                    Item::new(Part::Mark, head, e, col)
                        .datum(p.rows[0], tip)
                        .highlighted(hl)
                        .grow(Grow::FromX(left)),
                );
            }
        }
        let end = if style == BarStyle::Bar { xv } else { xv + dot };
        let vc = c.row_value_color(hl);
        let at = c.items.len();
        let text = nf.format(p.value);
        let w = c.width_of(&text, vs);
        let mut lx = end.max(base) + off;
        // A value that would cross the average's rule is written past it.
        if let Some(ax) = average.map(|a| x.map(a))
            && ax + RULE_GAP > lx
            && ax - RULE_GAP < lx + w
        {
            lx = ax + RULE_GAP;
        }
        let after = lx + w + c.t.marks.label_padding;
        c.text(
            Part::Value,
            text,
            lx,
            cy + (MIDDLE * vs.size).round(),
            vs,
            Anchor::Start,
            vc,
        );
        c.items[at].grow = Grow::Fade;
        if Some(i) == noted {
            let mark = if style == BarStyle::Dot {
                Rect::from_ltrb(xv - dot, cy - dot, xv + dot, cy + dot)
            } else {
                Rect::from_ltrb(base.min(end), cy - dot, base.max(end), cy + dot)
            };
            let mut own = mark;
            if let Some(b) = c.text_box(&c.items[at]) {
                own.join(b);
            }
            note_at = Some((after, cy + (MIDDLE * ls.size).round(), mark, own));
        }
    }
    // After the named row's value, else wherever the bars leave room.
    if let (Some(n), Some((nx, ny, mark, own))) = (&note, note_at) {
        // A note may cross the average's rule on its knockout, as it may a
        // gridline.
        let marks: Vec<Rect> = c
            .items
            .iter()
            .enumerate()
            .filter(|(k, i)| matches!(i.part, Part::Mark | Part::Guide) && !dashes.contains(k))
            .map(|(_, i)| i.bounds())
            .collect();
        let rows = (top + 0.75 * ls.size, top + span - 0.2 * ls.size);
        let gap = c.t.marks.label_padding;
        let spots = |c: &Ctx, w: f32| {
            std::iter::once((nx, Anchor::Start))
                .chain(c.note_spots(w, mark, gap, (left, limit)))
                .map(|(x, anchor)| (x, anchor, ny))
                .collect()
        };
        c.note(n, spots, rows, &marks, (own, left));
    }
    c.plot = Rect::from_ltrb(left, top, right, top + span);
    let below = if lollipop {
        let tick_labels: Vec<(String, f32)> = ticks(lo, hi, LOLLIPOP_TICKS)
            .into_iter()
            .map(|v| (tf.format(v), x.map(v)))
            .collect();
        let below = c.bottom_labels(&tick_labels, top + span, Under::Values);
        below + c.axis_title((left, right), top + span + below)
    } else {
        0.0
    };
    named_room + span + below + 2.0 * PAD
}

/// Words a threshold follows: "within 4 hours", "at most 4 hours".
const THRESHOLD_BEFORE: [&str; 9] = [
    "within", "under", "over", "above", "below", "target", "goal", "limit", "sla",
];

/// Pairs of words a threshold follows: "at least 4 hours".
const THRESHOLD_PAIRS: [[&str; 2]; 4] = [
    ["at", "most"],
    ["at", "least"],
    ["less", "than"],
    ["more", "than"],
];

/// Words a threshold names: "a target of 4 hours", "the 4-hour reply target".
const THRESHOLD_NOUNS: [&str; 4] = ["target", "goal", "limit", "sla"];

/// Words after a measure that make its number a difference: "3 hours
/// slower", "3 hours behind".
const DIFFERENCE_AFTER: [&str; 11] = [
    "slower", "faster", "longer", "shorter", "later", "earlier", "behind", "ahead", "more", "less",
    "than",
];

/// The threshold of the measure `title` names among `values`, with the
/// title's words for it: "within 4 hours" over hours of 2.4 to 5.6 names 4,
/// written "4 hours" (M10). A number counts only where the measure's name
/// follows it, so neither "in 2026" nor "in 3 regions" names a value of
/// hours; only right after a threshold's words ("within", "at most", "a
/// target of") or just before its noun ("the 4-hour reply target"), so "3
/// hours slower" names none; not where a difference's word follows the
/// measure ("over 3 hours slower", "3 hours off target") or before its cue
/// ("by over 3 hours", "a gap of over 3 hours"); not as one end
/// of a range ("1.5-2 hours"), nor a row's own value, to the decimals the
/// title writes when it writes any (5.6 for a row of 5.63, but 4 is not
/// 3.8); and only between the lowest value and the highest.
fn title_value(title: &str, measure: &str, values: &[f64]) -> Option<(f64, String)> {
    let stem = |w: &str| {
        let w = w.to_lowercase();
        w.strip_suffix('s').map_or(w.clone(), String::from)
    };
    let name = stem(
        measure
            .rsplit(|c: char| !c.is_alphanumeric())
            .find(|w| !w.is_empty())?,
    );
    let lo = values.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let chars: Vec<char> = title.chars().collect();
    let words = |s: &[char]| -> Vec<String> {
        s.iter()
            .collect::<String>()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    // The cue's words, so the words before it can still make the number a
    // difference: "by over 3 hours", "a gap of more than 3 hours".
    let cue = |before: &[String]| match before {
        [.., a, b] if THRESHOLD_PAIRS.contains(&[a.as_str(), b.as_str()]) => 2,
        [.., noun, of] if of == "of" && THRESHOLD_NOUNS.contains(&noun.as_str()) => 2,
        [.., w] if THRESHOLD_BEFORE.contains(&w.as_str()) => 1,
        _ => 0,
    };
    let after_cue = |before: &[String]| {
        let n = cue(before);
        n > 0
            && !matches!(
                &before[..before.len() - n],
                [.., by] if by == "by"
            )
            && !matches!(
                &before[..before.len() - n],
                [.., gap, of] if of == "of" && matches!(gap.as_str(), "gap" | "difference")
            )
    };
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() || (i > 0 && !chars[i - 1].is_whitespace()) {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len()
            && (chars[i].is_ascii_digit()
                || (matches!(chars[i], ',' | '.')
                    && chars.get(i + 1).is_some_and(char::is_ascii_digit)))
        {
            i += 1;
        }
        let digits: String = chars[start..i].iter().filter(|c| **c != ',').collect();
        if !matches!(chars.get(i), Some(' ' | '-')) {
            continue;
        }
        let word_end = (i + 1..chars.len())
            .find(|&k| !chars[k].is_alphabetic())
            .unwrap_or(chars.len());
        let word: String = chars[i + 1..word_end].iter().collect();
        let after = words(&chars[word_end..]);
        let difference = match after.as_slice() {
            [w, ..] if DIFFERENCE_AFTER.contains(&w.as_str()) => true,
            [w, noun, ..] => {
                matches!(
                    w.as_str(),
                    "over" | "under" | "above" | "below" | "past" | "beyond" | "off" | "from"
                ) && THRESHOLD_NOUNS.contains(&noun.as_str())
            }
            _ => false,
        };
        let places = digits.split_once('.').map_or(0, |(_, d)| d.len());
        let margin = if places == 0 {
            f64::EPSILON
        } else {
            0.5 / 10f64.powi(i32::try_from(places).unwrap_or(i32::MAX))
        };
        if let Ok(n) = digits.parse::<f64>()
            && !word.is_empty()
            && stem(&word) == name
            && (lo..=hi).contains(&n)
            && !difference
            && !values.iter().any(|v| (v - n).abs() < margin)
            && (after_cue(&words(&chars[..start]))
                || after
                    .iter()
                    .take(2)
                    .any(|w| THRESHOLD_NOUNS.contains(&w.as_str())))
        {
            return Some((n, chars[start..word_end].iter().collect()));
        }
    }
    None
}
