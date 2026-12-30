//! The donut: how a whole splits into a few parts (ADR-172).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use skia_safe::Rect;
use tiles_intent::{Intent, IntentError};

use super::shares::share_text;
use super::{Ctx, Flex, MIDDLE, PAD, TALLEST, f, series_scheme};
use crate::format::NumberFormat;
use crate::forms::Form;
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};
use crate::text::Style;
use crate::tokens::Palette;

/// Most parts a donut draws: past five, the smallest arcs and the list
/// beside them stop reading as parts of one whole (ADR-172).
pub(crate) const MAX_PARTS: usize = 5;

/// The ring's outer diameter, at most and at least, in CSS pixels; between
/// them it takes [`RING_SHARE`] of the chart's width.
const RING_MAX: f32 = 184.0;
const RING_MIN: f32 = 112.0;
const RING_SHARE: f32 = 0.38;

/// The hole's radius as a share of the ring's outer radius.
const HOLE: f32 = 0.64;

/// The card-coloured seam between two parts, as the share bar's.
const SEAM: f32 = 1.5;

/// The least arc a part above zero keeps along the hole's edge, past its
/// seams, so a part too thin to see still shows as a sliver.
const SLIVER: f32 = 2.0;

/// The room between the ring and the list beside it.
const GAP: f32 = 28.0;

/// The least room a name keeps beside the ring; with less, the list moves
/// under the ring, across the card's width.
const NAME_LEAST: f32 = 80.0;

/// The room between the ring and the list under it.
const LIST_GAP: f32 = 16.0;

/// One row of the list, and the room between its columns.
const ROW_STEP: f32 = 30.0;
const COLUMN_GAP: f32 = 16.0;
const SWATCH_GAP: f32 = 8.0;

/// The total in the centre: its size at most and its weight's share of the
/// hole it fits in.
const TOTAL_SIZE: f32 = 22.0;
const TOTAL_ROOM: f32 = 0.8;

/// The caption under the total.
const CAPTION: &str = "Total";
const CAPTION_GAP: f32 = 17.0;

/// The total's baseline above the ring's centre, so the total and its
/// caption sit centred in the hole together.
const TOTAL_LIFT: f32 = 1.0;

/// The parts an intent sends: each `x` label with a `y` number, its amounts
/// summed, in data order.
fn parts(intent: &Intent) -> Vec<(String, f64)> {
    let (Some(x), Some(y)) = (intent.column("x"), intent.column("y")) else {
        return Vec::new();
    };
    let mut out: Vec<(String, f64)> = Vec::new();
    for row in &intent.table.rows {
        let Some(v) = row[y].number() else { continue };
        let label = row[x].label();
        match out.iter_mut().find(|(l, _)| *l == label) {
            Some(part) => part.1 += v,
            None => out.push((label, v)),
        }
    }
    out
}

/// Whether any row `parts` reads (an `x` and a `y` column, a `y` number)
/// has a negative amount.
fn has_negative_row(intent: &Intent) -> bool {
    if intent.column("x").is_none() {
        return false;
    }
    let Some(y) = intent.column("y") else {
        return false;
    };
    intent
        .table
        .rows
        .iter()
        .any(|row| row[y].number().is_some_and(|v| v < 0.0))
}

/// Refuses a donut that cannot be drawn right (ADR-003): a negative row,
/// fewer than two parts or more than [`MAX_PARTS`], parts that add up to
/// nothing, more than one part named, or more parts than `pal` tells apart.
pub(super) fn check(form: &Form, intent: &Intent, pal: &Palette) -> Result<(), IntentError> {
    let parts = parts(intent);
    if has_negative_row(intent) {
        return Err(IntentError::new(
            "data.rows",
            format!("{} needs amounts of zero or more", form.name),
            "use diverging-bar for signed values",
        ));
    }
    let n = parts.len();
    if n < 2 {
        return Err(IntentError::new(
            "data.rows",
            format!(
                "{} needs at least two parts in x with a y number",
                form.name
            ),
            "add a row for each other part, or use big-number for one value",
        ));
    }
    let named = parts
        .iter()
        .filter(|(l, _)| intent.highlight.contains(l))
        .count();
    // With a part named, the rest take the context greys; with none, the
    // categorical order (K1, K6).
    let limit = if named > 0 {
        pal.context.len() + 1
    } else {
        pal.series
    }
    .min(MAX_PARTS);
    if n > limit {
        return Err(IntentError::new(
            "data.rows",
            format!("{n} parts is more than {} draws ({limit})", form.name),
            format!("keep the {} largest and group the rest as Other", limit - 1),
        ));
    }
    if parts.iter().map(|(_, v)| v).sum::<f64>() <= 0.0 {
        return Err(IntentError::new(
            "data.rows",
            "the parts add up to zero, so there is no whole to split",
            "send at least one part above zero",
        ));
    }
    if named > 1 {
        return Err(IntentError::new(
            "highlight",
            format!(
                "{named} parts named on {}, only 1 can take the accent",
                form.name
            ),
            "name one part, or drop highlight to give each part its own colour",
        ));
    }
    Ok(())
}

/// The correction pass's step for a donut (ADR-020): one part takes the
/// accent, so of several named the first keeps it, and the note quotes it
/// only if the call sent it as `asked` holds it (ADR-013).
pub(super) fn mend(intent: &mut Intent, asked: &[String]) {
    if intent.highlight.len() < 2 {
        return;
    }
    intent.highlight.truncate(1);
    let first = &intent.highlight[0];
    let which = if asked.contains(first) {
        first.clone()
    } else {
        "the first part".into()
    };
    intent.notes.push(format!(
        "Only one part can take the accent, so Tiles highlighted {which} alone."
    ));
}

/// Each part's sweep in radians, its share of a full turn, except that a
/// part above zero takes at least `least`, given up by the parts past it
/// in proportion to their size.
fn sweeps(values: &[f64], least: f32) -> Vec<f32> {
    let total: f64 = values.iter().sum();
    #[allow(clippy::cast_possible_truncation)] // A share of a turn, 0 to 1.
    let mut out: Vec<f32> = values
        .iter()
        .map(|v| {
            if total > 0.0 {
                (v / total) as f32 * TAU
            } else {
                0.0
            }
        })
        .collect();
    let thin = |s: f32| s > 0.0 && s < least;
    let lifted = f(out.iter().filter(|s| thin(**s)).count()) * least;
    if lifted == 0.0 {
        return out;
    }
    let rest: f32 = out.iter().filter(|s| !thin(**s)).sum();
    let scale = (TAU - lifted) / rest;
    for s in &mut out {
        *s = if thin(*s) { least } else { *s * scale };
    }
    out
}

/// The outline of one part: the outer edge from `a0` to `a1` and the
/// hole's edge back, each pulled in by half a seam, as a closed polygon.
fn arc(
    (cx, cy): (f32, f32),
    (outer, inner): (f32, f32),
    (a0, a1): (f32, f32),
    seam: f32,
) -> Vec<(f32, f32)> {
    let at = |r: f32, a: f32| (cx + r * a.cos(), cy + r * a.sin());
    let edge = |r: f32| {
        let pull = (seam / 2.0 / r).min((a1 - a0) / 2.0);
        (a0 + pull, a1 - pull)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // At most 180 steps.
    let steps = |from: f32, to: f32| ((to - from) / (PI / 90.0)).ceil().max(1.0) as usize;
    let mut points = Vec::new();
    let (o0, o1) = edge(outer);
    let n = steps(o0, o1);
    for k in 0..=n {
        points.push(at(outer, o0 + (o1 - o0) * f(k) / f(n)));
    }
    let (i0, i1) = edge(inner);
    let n = steps(i0, i1);
    for k in (0..=n).rev() {
        points.push(at(inner, i0 + (i1 - i0) * f(k) / f(n)));
    }
    points.push(points[0]);
    points
}

/// A ring of parts from twelve o'clock, largest first and clockwise, the
/// named part in the accent (red for a bad finding) and the rest in the
/// ordered context greys, or every part in the categorical order when none
/// is named; the total in the hole; and beside the ring, or under it on a
/// narrow card, a list of the parts in the same order, each with its
/// swatch, name, amount and share of the whole (playbook M28).
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn donut(c: &mut Ctx) -> f32 {
    let pts = c.categories("y");
    let n = pts.len();
    let values: Vec<f64> = pts.iter().map(|p| p.value.max(0.0)).collect();
    let total: f64 = values.iter().sum();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let pf = NumberFormat::for_values(&[0.0]);
    let shares: Vec<f64> = values
        .iter()
        .map(|v| if total > 0.0 { v / total * 100.0 } else { 0.0 })
        .collect();
    let share_texts: Vec<String> = shares
        .iter()
        .map(|s| format!("{}%", share_text(&pf, *s)))
        .collect();
    let amounts: Vec<String> = values.iter().map(|v| nf.format(*v)).collect();
    let hl: Vec<bool> = pts.iter().map(|p| c.is_highlight(&p.label)).collect();
    let colors: Vec<(Emphasis, crate::color::Rgba)> = series_scheme(&hl, false, false)
        .into_iter()
        .map(|s| s.resolve(c.pal, c.intent.claim.tone))
        .collect();
    let any = hl.contains(&true);
    let tips: Vec<String> = pts
        .iter()
        .zip(&share_texts)
        .map(|(p, share)| format!("{}\nshare: {share}", c.tip(&p.rows, &nf)))
        .collect();

    let ls = c.label_style();
    let vs = c.row_value_style();
    let strong = c.value_style();
    let named_ls = Style {
        weight: strong.weight,
        ..ls
    };
    let swatch = c.t.marks.legend_swatch;
    let widest = |texts: &[String], style: Style| {
        texts
            .iter()
            .map(|t| c.width_of(t, style))
            .fold(0.0, f32::max)
    };
    let amount_w = widest(&amounts, vs);
    let share_w = widest(&share_texts, strong);
    let names: Vec<String> = pts.iter().map(|p| p.label.clone()).collect();
    let name_w = widest(&names, named_ls);
    let span = c.width - 2.0 * PAD;
    let fixed = swatch + SWATCH_GAP + amount_w + share_w + 2.0 * COLUMN_GAP;
    let room = |d: f32| span - d - GAP - fixed;
    // The ring gives up width to whole names, down to its least.
    let mut d = (span * RING_SHARE).clamp(RING_MIN, RING_MAX);
    if room(d) < name_w {
        d = (span - GAP - fixed - name_w).clamp(RING_MIN, d);
    }
    let below = room(d) < name_w.min(NAME_LEAST);
    let list_h = f(n) * ROW_STEP;
    // An asked height changes the ring. It grows into the width the card
    // has to spare: beside the list, what the whole names leave; over it,
    // the card's own. It never moves the list under or beside it.
    let spare = if below {
        span - d
    } else {
        (room(d) - name_w).max(0.0)
    };
    let cap = (d + spare).min(d * TALLEST);
    let d = if below {
        c.flex(Flex {
            least: RING_MIN.min(d),
            most: cap,
            ..Flex::plot(d, 1.0)
        })
    } else {
        // Beside the list the taller of the two sets the height, so a
        // taller card is one whose ring fills it.
        let own = d.max(list_h);
        let asked = c.flex(Flex {
            least: RING_MIN.max(list_h).min(own),
            most: cap.max(own),
            ..Flex::plot(own, 1.0)
        });
        if asked > own {
            d.max(asked.min(cap))
        } else if asked < own {
            d.min(asked)
        } else {
            d
        }
    };
    let name_room = if below { span - fixed } else { room(d) };
    let shown = c.fit_all(&names, named_ls, name_room.max(1.0) / c.width);

    let outer = d / 2.0;
    let inner = outer * HOLE;
    let h = if below {
        d + LIST_GAP + list_h
    } else {
        d.max(list_h)
    };
    let top = c.top + PAD;
    let (cx, cy) = if below {
        (c.left + c.width / 2.0, top + outer)
    } else {
        (c.left + PAD + outer, top + h / 2.0)
    };

    // The ring.
    let drawn = values.iter().filter(|v| **v > 0.0).count();
    let seam = if drawn > 1 { SEAM } else { 0.0 };
    let turns = sweeps(&values, (seam + SLIVER) / inner);
    let mut a = -FRAC_PI_2;
    for (i, p) in pts.iter().enumerate() {
        let sweep = turns[i];
        if sweep <= 0.0 {
            continue;
        }
        let points = arc((cx, cy), (outer, inner), (a, a + sweep), seam);
        a += sweep;
        let base = points[0].1;
        let (e, col) = colors[i];
        c.items.push(
            Item::new(Part::Mark, Shape::Area { points, base }, e, col)
                .datum(p.rows[0], tips[i].clone())
                .highlighted(hl[i])
                .grow(Grow::Fade),
        );
    }

    // The total in the hole, whole where it fits, else in short form, and
    // smaller until it does.
    let hole = 2.0 * inner * TOTAL_ROOM;
    let mut size = TOTAL_SIZE;
    let mut style = Style::new(size, c.t.text.big_weight).tabular();
    let mut text = NumberFormat::for_values(&[total])
        .with_unit(c.intent.unit)
        .format(total);
    if c.width_of(&text, style) > hole {
        text = NumberFormat::for_headline(&[total])
            .with_unit(c.intent.unit)
            .format(total);
    }
    while c.width_of(&text, style) > hole && size > c.t.text.value_size {
        size -= 1.0;
        style = Style::new(size, c.t.text.big_weight).tabular();
    }
    let at = c.items.len();
    c.text(
        Part::Value,
        text,
        cx,
        (cy - TOTAL_LIFT).round(),
        style,
        Anchor::Middle,
        (Emphasis::Ink, c.pal.ink),
    );
    c.items[at].grow = Grow::Fade;
    c.text(
        Part::Legend,
        CAPTION.to_string(),
        cx,
        (cy + CAPTION_GAP).round(),
        ls,
        Anchor::Middle,
        (Emphasis::Muted, c.pal.muted),
    );

    // The list beside the ring, or under it, in the ring's order.
    let (lx, list_top) = if below {
        (c.left + PAD, top + d + LIST_GAP)
    } else {
        (cx + outer + GAP, cy - list_h / 2.0)
    };
    let right = c.left + c.width - PAD;
    for (i, p) in pts.iter().enumerate() {
        let row = list_top + ROW_STEP * (f(i) + 0.5);
        let (e, col) = colors[i];
        let hit = Shape::Rect {
            rect: Rect::from_ltrb(lx, row - ROW_STEP / 2.0, right, row + ROW_STEP / 2.0),
            radius: 0.0,
            corners: Corners::All,
        };
        c.items.push(
            Item::new(Part::Hit, hit, e, col)
                .datum(p.rows[0], tips[i].clone())
                .highlighted(hl[i]),
        );
        let rect = Rect::from_xywh(lx, row - swatch / 2.0, swatch, swatch);
        let shape = Shape::Rect {
            rect,
            radius: 2.0,
            corners: Corners::All,
        };
        c.items.push(Item::new(Part::Legend, shape, e, col));
        let (name_style, name_color) = if hl[i] {
            (named_ls, (Emphasis::Ink, c.pal.ink))
        } else if any {
            (ls, (Emphasis::Muted, c.pal.muted))
        } else {
            (ls, (Emphasis::Ink, c.pal.ink))
        };
        c.text(
            Part::Legend,
            shown[i].clone(),
            lx + swatch + SWATCH_GAP,
            row + (MIDDLE * ls.size).round(),
            name_style,
            Anchor::Start,
            name_color,
        );
        let muted = (Emphasis::Muted, c.pal.muted);
        let at = c.items.len();
        c.text(
            Part::Value,
            amounts[i].clone(),
            right - share_w - COLUMN_GAP,
            row + (MIDDLE * vs.size).round(),
            vs,
            Anchor::End,
            muted,
        );
        c.items[at].grow = Grow::Fade;
        let (share_style, share_color) = if hl[i] {
            (strong, (Emphasis::Ink, c.pal.ink))
        } else {
            (vs, muted)
        };
        let at = c.items.len();
        c.text(
            Part::Value,
            share_texts[i].clone(),
            right,
            row + (MIDDLE * vs.size).round(),
            share_style,
            Anchor::End,
            share_color,
        );
        c.items[at].grow = Grow::Fade;
        if i + 1 < n {
            let y = (list_top + ROW_STEP * f(i + 1)).round() + 0.5;
            let shape = Shape::Line {
                points: vec![(lx, y), (right, y)],
                width: c.t.marks.grid_width,
            };
            c.items
                .push(Item::new(Part::Guide, shape, Emphasis::Grid, c.pal.grid));
        }
    }
    c.plot = Rect::from_ltrb(cx - outer, cy - outer, cx + outer, cy + outer);
    h + 2.0 * PAD
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::{check, sweeps};

    #[test]
    fn sweeps_are_shares_of_a_turn() {
        let s = sweeps(&[3.0, 1.0], 0.01);
        assert!((s[0] - TAU * 0.75).abs() < 1e-5 && (s[1] - TAU * 0.25).abs() < 1e-5);
    }

    #[test]
    fn a_thin_part_keeps_a_sliver_and_the_rest_give_it_up() {
        let s = sweeps(&[999.0, 1.0, 0.0], 0.05);
        assert!((s[1] - 0.05).abs() < 1e-6, "{s:?}");
        assert!(s[2] == 0.0, "a part of zero draws nothing");
        assert!((s.iter().sum::<f32>() - TAU).abs() < 1e-4, "{s:?}");
    }

    /// The cap binds where the palette does not: in a theme with eight
    /// categorical colours and seven context greys, as a design pack may
    /// carry, a sixth part is still refused (ADR-172).
    #[test]
    fn five_parts_is_the_most_even_in_a_theme_with_more_colours() {
        let tokens = crate::Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let mut pal = tokens.themes.default_palette().clone();
        let colour = pal.categorical[0];
        pal.categorical.resize(8, colour);
        pal.context.resize(7, pal.context[0]);
        pal.series = 8;
        let form = crate::forms::load(None)
            .unwrap()
            .into_iter()
            .find(|f| f.name == "donut")
            .unwrap();
        let intent = |n: usize, named: bool| -> tiles_intent::Intent {
            let rows: Vec<String> = (0..n)
                .map(|i| format!(r#"{{"part":"P{i}","amount":{}}}"#, 10 + i))
                .collect();
            let highlight = if named { r#"["P0"]"# } else { "[]" };
            tiles_intent::parse(&format!(
                r#"{{"v":1,"form":"donut","title":"P0 is part of the whole","claim":{{"kind":"share","tone":"neutral"}},"fields":{{"x":"part","y":"amount"}},"highlight":{highlight},"data":{{"rows":[{}]}}}}"#,
                rows.join(",")
            ))
            .unwrap()
        };
        for named in [false, true] {
            assert!(
                check(&form, &intent(5, named), &pal).is_ok(),
                "five parts draw"
            );
            let err = check(&form, &intent(6, named), &pal)
                .unwrap_err()
                .to_string();
            assert!(
                err.contains("6 parts is more than donut draws (5)")
                    && err.contains("keep the 4 largest and group the rest as Other"),
                "named {named}: {err}"
            );
        }
    }
}
