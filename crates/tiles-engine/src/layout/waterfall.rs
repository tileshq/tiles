//! The waterfall chart.

use skia_safe::Rect;

use tiles_intent::{Intent, IntentError, Tone, Total};

use super::{Ctx, MIDDLE, PAD, Under};
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice};
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};

/// Signed steps from zero to a total. A closing total row the person wrote
/// last ([`Last`]) is drawn as the total under its own name rather than as
/// one more step (ADR-135), and then the first row is drawn as the total
/// is: its figure unsigned in ink, its bar in the total's muted colour
/// (ADR-175).
/// A rise takes the accent and a fall a lighter tint of it; red is for a
/// bad claim alone (K2).
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn waterfall(c: &mut Ctx) -> f32 {
    let mut pts = c.categories("y");
    let closing = match last(c.intent, &categories(c.intent)) {
        Last::Step => None,
        Last::Named | Last::Read => pts.pop(),
    };
    let mut steps: Vec<(f64, f64)> = Vec::new();
    let mut acc = 0.0;
    for p in &pts {
        steps.push((acc, acc + p.value));
        acc += p.value;
    }
    let total = closing.as_ref().map_or(acc, |p| p.value);
    let mut all: Vec<f64> = steps.iter().flat_map(|(a, b)| [*a, *b]).collect();
    all.extend([0.0, total]);
    let deltas: Vec<f64> = pts.iter().map(|p| p.value).chain([total]).collect();
    let nf = NumberFormat::for_values(&deltas).with_unit(c.intent.unit);
    let (lo, hi) = nice(
        all.iter().copied().fold(0.0, f64::min),
        all.iter().copied().fold(0.0, f64::max),
        10.0,
    );
    let n = pts.len() + 1;
    let band = Band::new(
        n,
        c.left + PAD,
        c.left + c.width - PAD,
        c.t.marks.band_padding_inner + 0.1,
        c.t.marks.band_padding_outer,
    );
    let vs = c.value_style();
    let off = c.t.marks.value_offset;
    let h = c.plot_height(c.t.marks.plot_height);
    let top = c.top + PAD + vs.size + off;
    let y = Linear {
        d0: lo,
        d1: hi,
        r0: top + h,
        r1: top,
    };
    let zero = y.map(0.0);
    let any = c.any_highlight();
    // Steps to a closing total: the first row is drawn as the total is.
    let opening = closing.is_some();
    for (i, p) in pts.iter().enumerate() {
        let (a, b) = steps[i];
        let hl = c.is_highlight(&p.label);
        let rise = b >= a;
        let level = opening && i == 0;
        let tint = !hl && !any && !level && !rise && c.intent.claim.tone != Tone::Bad;
        let (e, col) = if hl {
            c.named()
        } else if level {
            (Emphasis::Muted, c.pal.muted)
        } else if any {
            (Emphasis::Grey, c.pal.grey)
        } else if tint {
            (Emphasis::Accent, c.pal.accent_tint())
        } else if rise {
            (Emphasis::Accent, c.pal.accent)
        } else {
            (Emphasis::Bad, c.pal.bad)
        };
        let (ya, yb) = (y.map(a), y.map(b));
        let rect = Rect::from_ltrb(
            band.at(i),
            ya.min(yb),
            band.at(i) + band.width,
            ya.max(yb).max(ya.min(yb) + 1.0),
        );
        let tip = c.tip(&p.rows, &nf);
        let shape = Shape::Rect {
            rect,
            radius: c.t.marks.bar_radius,
            corners: if rise { Corners::Top } else { Corners::Bottom },
        };
        c.items.push(
            Item::new(Part::Mark, shape, e, col)
                .datum(p.rows[0], tip)
                .highlighted(hl)
                .grow(Grow::FromY(ya)),
        );
        let vc = if level {
            (Emphasis::Ink, c.pal.ink)
        } else if any && !hl {
            (Emphasis::Muted, c.pal.muted)
        } else if tint {
            // A fall's figure in the accent itself, which reads on the card
            // where the tint might not.
            (Emphasis::Accent, c.pal.accent)
        } else {
            (e, col)
        };
        let cy = if rise { yb - off } else { yb + off };
        let at = c.items.len();
        c.text(
            Part::Value,
            if level {
                nf.format(p.value)
            } else {
                nf.signed(p.value)
            },
            band.center(i),
            cy + (MIDDLE * vs.size).round(),
            vs,
            Anchor::Middle,
            vc,
        );
        c.items[at].grow = Grow::Fade;
        let next = band.at(i + 1);
        let guide = Shape::Line {
            points: vec![(band.at(i) + band.width, yb), (next, yb)],
            width: 1.0,
        };
        c.items.push(
            Item::new(
                Part::Guide,
                guide,
                Emphasis::Grid,
                c.pal.muted.with_opacity(0.5),
            )
            .grow(Grow::Fade),
        );
    }
    let i = pts.len();
    let yt = y.map(total);
    let rect = Rect::from_ltrb(
        band.at(i),
        yt.min(zero),
        band.at(i) + band.width,
        yt.max(zero),
    );
    let corners = if total >= 0.0 {
        Corners::Top
    } else {
        Corners::Bottom
    };
    let shape = Shape::Rect {
        rect,
        radius: c.t.marks.bar_radius,
        corners,
    };
    let item = if let Some(p) = &closing {
        let hl = c.is_highlight(&p.label);
        let (e, col) = if hl {
            c.named()
        } else {
            (Emphasis::Muted, c.pal.muted)
        };
        let tip = c.tip(&p.rows, &nf);
        Item::new(Part::Mark, shape, e, col)
            .datum(p.rows[0], tip)
            .highlighted(hl)
    } else {
        let mut item = Item::new(Part::Mark, shape, Emphasis::Muted, c.pal.muted);
        item.tip = Some(format!("Total: {}", nf.format(total)));
        item
    };
    c.items.push(item.grow(Grow::FromY(zero)));
    let cy = if total >= 0.0 { yt - off } else { yt + off };
    let ink = (Emphasis::Ink, c.pal.ink);
    let at = c.items.len();
    c.text(
        Part::Value,
        nf.format(total),
        band.center(i),
        cy + (MIDDLE * vs.size).round(),
        vs,
        Anchor::Middle,
        ink,
    );
    c.items[at].grow = Grow::Fade;
    if lo < 0.0 {
        let line = Shape::Line {
            points: vec![(band.start, zero), (band.at(i) + band.width, zero)],
            width: 1.0,
        };
        c.items
            .push(Item::new(Part::Guide, line, Emphasis::Grid, c.pal.grid));
    }
    let bottom = y.map(lo);
    c.plot = Rect::from_ltrb(band.start, top, band.at(i) + band.width, bottom);
    let mut labels: Vec<(String, f32)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.label.clone(), band.center(i)))
        .collect();
    let name = closing.map_or_else(|| "Total".to_string(), |p| p.label);
    labels.push((name, band.center(i)));
    let below = c.bottom_labels(&labels, bottom, Under::Steps);
    bottom + below + PAD - c.top
}

/// Each category of `x` with a value, in data order, and its `y` summed,
/// as the layout reads them.
fn categories(intent: &Intent) -> Vec<(String, f64)> {
    let (Some(x), Some(y)) = (intent.column("x"), intent.column("y")) else {
        return Vec::new();
    };
    let mut out: Vec<(String, f64)> = Vec::new();
    for row in &intent.table.rows {
        let Some(v) = row[y].number() else { continue };
        let l = row[x].label();
        match out.iter_mut().find(|(k, _)| *k == l) {
            Some((_, sum)) => *sum += v,
            None => out.push((l, v)),
        }
    }
    out
}

/// Refuses a `total` that does not name the last category with a value:
/// a closing total drawn anywhere else, or nowhere, would leave the steps
/// adding up to a different figure than the card's total.
pub(super) fn check(intent: &Intent) -> Result<(), IntentError> {
    let (Some(Total::Row(total)), Some(x)) = (&intent.total, intent.column("x")) else {
        return Ok(());
    };
    let cats = categories(intent);
    if cats.last().is_some_and(|(l, _)| l == total) {
        return Ok(());
    }
    let problem = if cats.iter().any(|(l, _)| l == total) {
        format!("\"{total}\" is not the last row")
    } else {
        format!(
            "\"{total}\" occurs in no row of {} that holds a number",
            intent.table.columns[x]
        )
    };
    Err(IntentError::new(
        "total",
        problem,
        "put the closing total row last and name its x value exactly, or drop total",
    ))
}

/// How a waterfall draws its last row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Last {
    /// One more step, and the engine adds a `Total` bar at the sum.
    Step,
    /// The closing total, named in `total`.
    Named,
    /// The closing total, read from the values: no `total` is written and
    /// the rows before it add up to it.
    Read,
}

/// How `intent`'s waterfall, whose categories are `cats`, draws its last
/// row. With no `total`, a last row is the closing total when at least two
/// rows come before it, it is not zero, and they add up to it at the
/// precision of the most precise figure written: then drawing it as a step
/// would add a `Total` of twice its value. `false` keeps it a step.
fn last(intent: &Intent, cats: &[(String, f64)]) -> Last {
    let Some(((label, value), before)) = cats.split_last() else {
        return Last::Step;
    };
    match &intent.total {
        Some(Total::Row(t)) if t == label => Last::Named,
        Some(_) => Last::Step,
        None => {
            let half = half_unit(&figures(intent));
            let end: f64 = before.iter().map(|(_, v)| v).sum();
            if before.len() >= 2 && value.abs() >= half && (value - end).abs() < half {
                Last::Read
            } else {
                Last::Step
            }
        }
    }
}

/// The note for a last row drawn as the closing total because the rows
/// before it add up to it. It names nothing from the rows, so a card drawn
/// from fetched rows keeps them on the machine (ADR-013).
pub(super) const READ_NOTE: &str = "Tiles drew the last row as the closing total, since the \
                                    rows before it add up to it; if it is one more step, send \
                                    the chart again with total false.";

/// The note [`READ_NOTE`] when `intent` draws its last row as a closing
/// total it read from the values.
pub(super) fn read_note(intent: &Intent) -> Option<&'static str> {
    (last(intent, &categories(intent)) == Last::Read).then_some(READ_NOTE)
}

/// Notes a closing total read from the values ([`READ_NOTE`]), and a
/// closing total named in `total` that the steps miss by more than the
/// figures' rounding: half a unit in the last decimal place of the most
/// precise step figure, for each step row, plus half a unit in the last
/// decimal place of the most precise figure of the closing label, for
/// each of its rows, and 1e-9 of the largest figure. Either way the card
/// draws the total as written.
pub(super) fn mend(intent: &mut Intent) {
    let cats = categories(intent);
    let Some(((label, value), steps)) = cats.split_last() else {
        return;
    };
    match last(intent, &cats) {
        Last::Step => {}
        Last::Read => intent.notes.push(READ_NOTE.into()),
        Last::Named => {
            let end: f64 = steps.iter().map(|(_, v)| v).sum();
            let (Some(x), Some(y)) = (intent.column("x"), intent.column("y")) else {
                return;
            };
            let mut step_figures = Vec::new();
            let mut closing_figures = Vec::new();
            for row in &intent.table.rows {
                let Some(v) = row[y].number() else { continue };
                if row[x].label() == *label {
                    closing_figures.push(v);
                } else {
                    step_figures.push(v);
                }
            }
            let scale = step_figures
                .iter()
                .chain(&closing_figures)
                .fold(0.0_f64, |m, v| m.max(v.abs()));
            #[allow(clippy::cast_precision_loss)] // A count of at most 10,000 rows.
            let slack = half_unit(&step_figures) * step_figures.len() as f64
                + half_unit(&closing_figures) * closing_figures.len() as f64
                + scale * 1e-9;
            if (value - end).abs() > slack {
                intent.notes.push(format!(
                    "The steps do not add up to the total row \"{label}\"; Tiles drew the total \
                     as written."
                ));
            }
        }
    }
}

/// Every number in the `y` column, as written.
fn figures(intent: &Intent) -> Vec<f64> {
    intent
        .column("y")
        .map(|y| {
            intent
                .table
                .rows
                .iter()
                .filter_map(|row| row[y].number())
                .collect()
        })
        .unwrap_or_default()
}

/// Half a unit in the last decimal place of the most precise of `figures`.
fn half_unit(figures: &[f64]) -> f64 {
    let places = figures.iter().map(|v| decimals(*v)).max().unwrap_or(0);
    0.5 * 10_f64.powi(-places)
}

/// How many decimal places `v` is written with.
fn decimals(v: f64) -> i32 {
    format!("{v}")
        .split_once('.')
        .map_or(0, |(_, f)| i32::try_from(f.len()).unwrap_or(i32::MAX))
}
