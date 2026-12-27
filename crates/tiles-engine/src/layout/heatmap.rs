//! The calendar heatmap: a grid of cells shaded by value; and its matrix
//! variant, a table of cells that each write their value (ADR-166).

use skia_safe::Rect;
use tiles_intent::{Intent, IntentError, Tone};

use super::{Ctx, LABEL_GAP, LABEL_SHARE, MIDDLE, NOTE_LEADING, PAD, TOP, Under, f};
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};
use crate::text::Style;

/// Most rows the grid draws: the days of a month.
pub(crate) const MAX_GRID_ROWS: usize = 31;

/// A cell's height bounds: square cells within them.
const CELL_HEIGHT: (f32, f32) = (14.0, 30.0);

/// Space between two cells.
const CELL_GAP: f32 = 2.0;

/// A matrix cell's tallest height: a row of the table, its value written
/// inside.
const MATRIX_CELL_HEIGHT: f32 = 28.0;

/// Space between two matrix cells, and their corner radius.
const MATRIX_GAP: f32 = 4.0;
const MATRIX_RADIUS: f32 = 3.0;

/// The least contrast ink keeps on the strongest matrix cell: the floor
/// every text colour keeps on the card.
const MATRIX_INK_CONTRAST: f32 = 4.5;

/// The space a written value or a column name keeps from its cell's edges.
const LABEL_INSET: f32 = 4.0;

/// The ring round a named matrix cell: its stroke, and its space from the
/// cell.
const RING_WIDTH: f32 = 1.5;
const RING_GAP: f32 = 1.0;

/// A cell's corner radius, as the gallery rounds them.
const CELL_RADIUS: f32 = 2.0;

/// Shades in the key under the grid.
const KEY_STEPS: usize = 5;

/// A key swatch's size, and the space between the key's parts.
const KEY_SWATCH: (f32, f32) = (16.0, 8.0);
const KEY_GAP: f32 = 6.0;

/// Space between the column labels and the key.
const KEY_TOP: f32 = 10.0;

/// The share of the accent above which a cell's value is written in the
/// card's colour rather than ink.
const DARK_CELL: f32 = 0.55;

/// A matrix's `[row, column]` highlight `asked` that names one label twice,
/// which mend keeps as one value in `highlight`, kept as both, so it names
/// the diagonal cell as it does unmended.
pub(super) fn keep_diagonal(asked: &[String], highlight: &mut Vec<String>) {
    if let [r, x] = asked
        && r == x
        && *highlight == [r.as_str()]
    {
        highlight.push(x.clone());
    }
}

/// Refuses more rows than the grid draws, naming the form.
pub(super) fn check(intent: &Intent, row: usize, form: &str) -> Result<(), IntentError> {
    let mut seen: Vec<String> = Vec::new();
    for r in &intent.table.rows {
        let l = r[row].label();
        if !seen.contains(&l) {
            seen.push(l);
            if seen.len() > MAX_GRID_ROWS {
                return Err(IntentError::new(
                    "data.rows",
                    format!("more than {MAX_GRID_ROWS} distinct rows, more than form {form} draws"),
                    "aggregate the rows, or swap the fields x and row",
                ));
            }
        }
    }
    Ok(())
}

/// Where a value sits from the lowest to the highest: linear, so the peaks
/// a title names stand out in every theme (a square-root scale, as the
/// gallery's sketch uses, left the peaks barely darker than the rest on a
/// dark card).
fn share(v: f64, lo: f64, hi: f64) -> f32 {
    if hi <= lo {
        return 1.0;
    }
    #[allow(clippy::cast_possible_truncation)] // A share, 0 to 1.
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
    t
}

/// A cell's shade at share `t`: the accent's opacity over the track, from
/// a floor so the lowest cell with data still differs from an empty one to
/// full at [`ACCENT_AT`], and above that ink laid over the accent up to
/// [`INK_TOP`], which lightens the top end on a dark card and deepens it on
/// a light one, so the ramp has more steps than the accent alone gives.
fn shade(t: f32) -> (f32, f32) {
    let accent = SHADE_FLOOR + (1.0 - SHADE_FLOOR) * (t / ACCENT_AT).min(1.0);
    let ink = ((t - ACCENT_AT) / (1.0 - ACCENT_AT)).max(0.0) * INK_TOP;
    (accent, ink)
}

/// The least share of the accent a calendar heatmap cell with data takes,
/// and the lowest top [`matrix_ramp`] stops at.
const SHADE_FLOOR: f32 = 0.2;

/// The share at which the accent is full, and the most ink laid over it.
const ACCENT_AT: f32 = 0.8;
const INK_TOP: f32 = 0.35;

/// A grid of columns (x) by rows (row), each cell the track's shade with
/// the accent laid over it by value, from zero, or the lowest value when
/// one is below zero, to the highest. A highlight names rows, columns or
/// both; the cells where they meet carry their values and the names they
/// sit under are in ink. A key under the grid runs over the same range.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn heatmap(c: &mut Ctx) -> f32 {
    let (xs, rs, grid) = grid_of(c);
    let values: Vec<f64> = grid.iter().flatten().flatten().map(|(v, _)| *v).collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    // Counts shade from zero; signed values from the lowest.
    let lo = if min >= 0.0 { 0.0 } else { min };
    let ls = c.label_style();
    let vs = c.value_style();
    let row_names = c.fit_all(&rs, ls, LABEL_SHARE);
    let row_hl: Vec<bool> = rs.iter().map(|r| c.is_highlight(r)).collect();
    let col_hl: Vec<bool> = xs.iter().map(|x| c.is_highlight(x)).collect();
    let (any_row, any_col) = (row_hl.iter().any(|h| *h), col_hl.iter().any(|h| *h));
    let named = |ri: usize, xi: usize| {
        (any_row || any_col) && (!any_row || row_hl[ri]) && (!any_col || col_hl[xi])
    };
    // The column is as wide as the call's named rows need at weight 600, so
    // a focus moves no cell.
    let firm = ls.with_weight(600);
    let label_w = row_names
        .iter()
        .zip(&rs)
        .map(|(l, r)| c.width_of(l, if c.leads(r) { firm } else { ls }))
        .fold(0.0, f32::max);
    let left = c.left + PAD + label_w + c.t.marks.label_padding;
    let right = c.left + c.width - PAD;
    let cell_w = (right - left) / f(xs.len().max(1));
    // An asked height never makes a cell too short for a named value.
    let cell_h = c.row_step(
        cell_w.clamp(CELL_HEIGHT.0, CELL_HEIGHT.1),
        f(rs.len()),
        CELL_HEIGHT.0.max(vs.size + 2.0 + CELL_GAP),
    );
    let cols = columns(c, &xs, &rs, &grid, &nf, (left, right));
    let top = c.top + PAD;
    let muted = (Emphasis::Muted, c.pal.muted);
    let ink = (Emphasis::Ink, c.pal.ink);
    for (ri, name) in row_names.iter().enumerate() {
        let cy = top + cell_h * (f(ri) + 0.5);
        let (style, color) = if row_hl[ri] {
            let fits = c.width_of(name, firm) <= label_w;
            (if fits { firm } else { ls }, ink)
        } else {
            (ls, muted)
        };
        c.text(
            Part::AxisLabel,
            name.clone(),
            left - c.t.marks.label_padding,
            cy + (MIDDLE * style.size).round(),
            style,
            Anchor::End,
            color,
        );
    }
    let (accent_e, accent) = (Emphasis::Accent, c.pal.accent);
    for (ri, cells) in grid.iter().enumerate() {
        for (xi, cell) in cells.iter().enumerate() {
            let rect = Rect::from_xywh(
                cols[xi].0 + CELL_GAP / 2.0,
                top + cell_h * f(ri) + CELL_GAP / 2.0,
                (cols[xi].1 - CELL_GAP).max(1.0),
                (cell_h - CELL_GAP).max(1.0),
            );
            let shape = Shape::Rect {
                rect,
                radius: CELL_RADIUS,
                corners: Corners::All,
            };
            c.items.push(Item::new(
                Part::Guide,
                shape.clone(),
                Emphasis::Track,
                c.pal.track,
            ));
            let Some((v, rows)) = cell else { continue };
            let t = share(*v, lo, max);
            let (a, lift) = shade(t);
            let hl = named(ri, xi);
            let tip = c.tip(rows, &nf);
            c.items.push(
                Item::new(Part::Mark, shape.clone(), accent_e, accent.with_opacity(a))
                    .datum(rows[0], tip)
                    .highlighted(hl)
                    .grow(Grow::Fade),
            );
            if lift > 0.0 {
                c.items.push(
                    Item::new(
                        Part::Guide,
                        shape,
                        Emphasis::Ink,
                        c.pal.ink.with_opacity(lift),
                    )
                    .grow(Grow::Fade),
                );
            }
            if hl {
                let text = nf.format(*v);
                if c.width_of(&text, vs) + 4.0 <= rect.width() && vs.size + 2.0 <= rect.height() {
                    let color = if a > DARK_CELL {
                        (Emphasis::Card, c.pal.card)
                    } else {
                        ink
                    };
                    let at = c.items.len();
                    c.text(
                        Part::Value,
                        text,
                        rect.center_x(),
                        rect.center_y() + (MIDDLE * vs.size).round(),
                        vs,
                        Anchor::Middle,
                        color,
                    );
                    c.items[at].grow = Grow::Fade;
                }
            }
        }
    }
    let bottom = top + cell_h * f(rs.len());
    let labels: Vec<(String, f32)> = xs
        .iter()
        .enumerate()
        .map(|(i, x)| (x.clone(), cols[i].2))
        .collect();
    // Evenly thinned, every n-th column named, as a value axis keeps its
    // step: hours read 07:00, 09:00, 11:00, not whichever happen to fit.
    let below = c.bottom_labels(&labels, bottom, Under::Values);
    // The key: the low end, the shades from light to full, the highest.
    let key_top = bottom + below + KEY_TOP;
    key(c, &nf, (lo, max), left, key_top, shade);
    c.plot = Rect::from_ltrb(left, top, right, bottom);
    key_top + KEY_SWATCH.1 + PAD - c.top
}

/// Each of the calendar heatmap's columns between `left` and `right`: its
/// left edge, its width and its middle. The columns are as wide as
/// one another, but where a column the call names is too narrow for the
/// value of a cell it names, it takes the width that value needs from the
/// columns it does not name, while they keep the shortest a cell is drawn,
/// so a narrow card still writes the named values (M20). A call that names
/// no column, which names every column's cells in its rows, keeps them as
/// wide as one another. The call's own names set the widths, so a focus
/// moves no cell (ADR-078).
fn columns(
    c: &Ctx,
    xs: &[String],
    rs: &[String],
    grid: &super::Cells,
    nf: &NumberFormat,
    (left, right): (f32, f32),
) -> Vec<(f32, f32, f32)> {
    let n = xs.len().max(1);
    let even = (right - left) / f(n);
    let row_lead: Vec<bool> = rs.iter().map(|r| c.leads(r)).collect();
    let any_row = row_lead.iter().any(|h| *h);
    let vs = c.value_style();
    let widths: Vec<f32> = xs
        .iter()
        .enumerate()
        .map(|(xi, x)| {
            if !c.leads(x) {
                return 0.0;
            }
            let w = grid
                .iter()
                .zip(&row_lead)
                .filter(|(_, led)| !any_row || **led)
                .filter_map(|(cells, _)| cells[xi].as_ref())
                .map(|(v, _)| c.width_of(&nf.format(*v), vs) + 4.0 + CELL_GAP)
                .fold(even, f32::max);
            if w > even { w + 0.5 } else { w }
        })
        .collect();
    let named = widths.iter().filter(|w| **w > 0.0).count();
    let rest = if named < xs.len() {
        (right - left - widths.iter().sum::<f32>()) / f(xs.len() - named)
    } else {
        0.0
    };
    if !widths.iter().any(|w| *w > even) || rest < CELL_HEIGHT.0 {
        return (0..xs.len())
            .map(|i| (left + even * f(i), even, left + even * (f(i) + 0.5)))
            .collect();
    }
    let mut x = left;
    widths
        .iter()
        .map(|w| {
            let w = if *w > 0.0 { *w } else { rest };
            x += w;
            (x - w, w, x - w / 2.0)
        })
        .collect()
}

/// The columns (x), the rows and grid[row][column], laid out as
/// `super::Cells` is: each cell the sum of its rows' values, or `None` when
/// no row holds a number for it.
fn grid_of(c: &Ctx) -> (Vec<String>, Vec<String>, super::Cells) {
    let xs = c.distinct("x");
    let rs = c.distinct("row");
    let (xc, rc, yc) = (
        c.col("x").unwrap_or(0),
        c.col("row").unwrap_or(0),
        c.col("y").unwrap_or(0),
    );
    let mut grid: super::Cells = vec![vec![None; xs.len()]; rs.len()];
    for (r, row) in c.intent.table.rows.iter().enumerate() {
        let Some(v) = row[yc].number() else { continue };
        let xi = xs.iter().position(|l| *l == row[xc].label()).unwrap_or(0);
        let ri = rs.iter().position(|l| *l == row[rc].label()).unwrap_or(0);
        let cell = grid[ri][xi].get_or_insert((0.0, Vec::new()));
        cell.0 += v;
        cell.1.push(r);
    }
    (xs, rs, grid)
}

/// The matrix (ADR-166): the heatmap's cells as a table, the column names
/// above it, shaded so ink reads on every cell. Every cell writes its value
/// in ink when every value fits
/// its cell; otherwise only the named cells do, over a key of its shades. A
/// cell no row fills stays empty, without even the track, so a cohort
/// triangle reads as one; and a ring sets off each named cell, in ink, or
/// red for a bad finding (K2). A highlight of a row then a column names the
/// one cell where they meet, even where a label is on both axes; any other
/// highlight names rows and columns as on the calendar heatmap.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn matrix(c: &mut Ctx) -> f32 {
    let (xs, rs, grid) = grid_of(c);
    let values: Vec<f64> = grid.iter().flatten().flatten().map(|(v, _)| *v).collect();
    let nf = NumberFormat::for_values(&values).with_unit(c.intent.unit);
    let min = values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lo = if min >= 0.0 { 0.0 } else { min };
    let ls = c.label_style();
    let vs = c.value_style();
    let row_names = c.fit_all(&rs, ls, LABEL_SHARE);
    let pick = |highlight: &[String]| -> (Vec<bool>, Vec<bool>) {
        match highlight {
            [r, x] if rs.contains(r) && xs.contains(x) => (
                rs.iter().map(|l| l == r).collect(),
                xs.iter().map(|l| l == x).collect(),
            ),
            // A label on both axes names its row, the first axis of
            // `[row, column]`, not the one cell where its row meets its column.
            [h] if rs.contains(h) && xs.contains(h) => {
                (rs.iter().map(|l| l == h).collect(), vec![false; xs.len()])
            }
            _ => (
                rs.iter().map(|r| highlight.contains(r)).collect(),
                xs.iter().map(|x| highlight.contains(x)).collect(),
            ),
        }
    };
    // The highlight sets colour and rings; the call's own highlight, which a
    // focus leaves as it was, sets the room and the column names kept, so a
    // focus moves no cell (ADR-078).
    let (row_hl, col_hl) = pick(&c.intent.highlight);
    let (row_lead, col_lead) = pick(
        c.intent
            .lead
            .as_ref()
            .map_or(&c.intent.highlight, |l| &l.highlight),
    );
    let (any_row, any_col) = (row_hl.iter().any(|h| *h), col_hl.iter().any(|h| *h));
    let named = |ri: usize, xi: usize| {
        (any_row || any_col) && (!any_row || row_hl[ri]) && (!any_col || col_hl[xi])
    };
    let (lead_row, lead_col) = (row_lead.iter().any(|h| *h), col_lead.iter().any(|h| *h));
    let led = |ri: usize, xi: usize| {
        (lead_row || lead_col) && (!lead_row || row_lead[ri]) && (!lead_col || col_lead[xi])
    };
    let bold = |h: bool| if h { ls.with_weight(600) } else { ls };
    let label_w = row_names
        .iter()
        .zip(&row_lead)
        .map(|(l, h)| c.width_of(l, bold(*h)))
        .fold(0.0, f32::max);
    let left = c.left + PAD + label_w + c.t.marks.label_padding;
    let right = c.left + c.width - PAD;
    let cell_w = (right - left) / f(xs.len().max(1));
    // An asked height never makes a cell too short for its number
    // ([`fits`]), which would trade every number for a key.
    let cell_h = c.row_step(
        cell_w.clamp(CELL_HEIGHT.0, MATRIX_CELL_HEIGHT),
        f(rs.len()),
        CELL_HEIGHT.0.max(vs.size + 2.0 + MATRIX_GAP),
    );
    let inner = (
        (cell_w - MATRIX_GAP).max(1.0),
        (cell_h - MATRIX_GAP).max(1.0),
    );
    let muted = (Emphasis::Muted, c.pal.muted);
    let ink = (Emphasis::Ink, c.pal.ink);
    // The column names above the grid, each within its column while every
    // one fits it whole. Where one does not, they are evenly thinned, every
    // n-th named as the calendar heatmap's are, n set by the widest; the
    // named column's name is always drawn, and a neighbour that would touch
    // it is left out instead.
    let top = c.top + PAD;
    let mut col_names = c.fit_all(&xs, ls, ((inner.0 - LABEL_INSET) / c.width).max(0.0));
    let mut shown: Vec<usize> = (0..xs.len()).collect();
    let thinned = col_names != xs;
    if thinned {
        col_names = c.fit_all(&xs, ls, LABEL_SHARE);
        let every = c.every_nth(col_names.iter().map(String::as_str), ls, cell_w);
        let (named_cols, rest): (Vec<usize>, Vec<usize>) =
            (0..xs.len()).partition(|&i| col_lead[i]);
        let rest = rest.into_iter().filter(|i| i % every == 0);
        let mut spans: Vec<(f32, f32)> = Vec::new();
        shown.clear();
        for xi in named_cols.into_iter().chain(rest) {
            let half = c.width_of(&col_names[xi], bold(col_lead[xi])) / 2.0;
            let x = left + cell_w * (f(xi) + 0.5);
            let x = x.min(c.left + c.width - half).max(c.left + half);
            let (l, r) = (x - half, x + half);
            if spans
                .iter()
                .any(|&(dl, dr)| l < dr + LABEL_GAP && dl < r + LABEL_GAP)
            {
                continue;
            }
            spans.push((l, r));
            shown.push(xi);
        }
        shown.sort_unstable();
    }
    for xi in shown {
        let (style, color) = if col_hl[xi] {
            // Among thinned names, a focused one is bold only where the
            // call named it too, so its width is the one the names were
            // spaced for.
            (bold(col_lead[xi] || !thinned), ink)
        } else {
            (ls, muted)
        };
        let half = c.width_of(&col_names[xi], style) / 2.0;
        let x = left + cell_w * (f(xi) + 0.5);
        c.text(
            Part::AxisLabel,
            col_names[xi].clone(),
            x.min(c.left + c.width - half).max(c.left + half),
            top + (TOP * style.size).round(),
            style,
            Anchor::Middle,
            color,
        );
    }
    let grid_top = top + (ls.size * NOTE_LEADING).round() + c.t.marks.label_padding;
    for (ri, name) in row_names.iter().enumerate() {
        let cy = grid_top + cell_h * (f(ri) + 0.5);
        // A focused row's name is bold only where bold fits the column.
        let style = bold(row_hl[ri] && c.width_of(name, bold(true)) <= label_w);
        c.text(
            Part::AxisLabel,
            name.clone(),
            left - c.t.marks.label_padding,
            cy + (MIDDLE * style.size).round(),
            style,
            Anchor::End,
            if row_hl[ri] { ink } else { muted },
        );
    }
    let ramp = matrix_ramp(c);
    // Every value is written only when every value fits: a table with some
    // numbers missing would read as missing data.
    let every = values
        .iter()
        .all(|v| fits(c, &nf.format(*v), vs.with_weight(600), inner));
    let ring = if c.intent.claim.tone == Tone::Bad {
        (Emphasis::Bad, c.pal.bad)
    } else {
        ink
    };
    let (accent_e, accent) = (Emphasis::Accent, c.pal.accent);
    for (ri, cells) in grid.iter().enumerate() {
        for (xi, cell) in cells.iter().enumerate() {
            let Some((v, rows)) = cell else { continue };
            let rect = Rect::from_xywh(
                left + cell_w * f(xi) + MATRIX_GAP / 2.0,
                grid_top + cell_h * f(ri) + MATRIX_GAP / 2.0,
                inner.0,
                inner.1,
            );
            let shape = Shape::Rect {
                rect,
                radius: MATRIX_RADIUS,
                corners: Corners::All,
            };
            c.items.push(Item::new(
                Part::Guide,
                shape.clone(),
                Emphasis::Track,
                c.pal.track,
            ));
            let (a, _) = ramp(share(*v, lo, max));
            let hl = named(ri, xi);
            let tip = c.tip(rows, &nf);
            c.items.push(
                Item::new(Part::Mark, shape, accent_e, accent.with_opacity(a))
                    .datum(rows[0], tip)
                    .highlighted(hl)
                    .grow(Grow::Fade),
            );
            if hl {
                // Square corners, so the ring reads as a frame round the
                // rounded cell rather than its outline.
                let (l, t, r, b) = (
                    rect.left - RING_GAP,
                    rect.top - RING_GAP,
                    rect.right + RING_GAP,
                    rect.bottom + RING_GAP,
                );
                c.items.push(
                    Item::new(
                        Part::Guide,
                        Shape::Line {
                            points: vec![(l, t), (r, t), (r, b), (l, b), (l, t)],
                            width: RING_WIDTH,
                        },
                        ring.0,
                        ring.1,
                    )
                    .grow(Grow::Fade),
                );
            }
            // A value the call names is heavier; a focused one keeps its
            // weight, so its width, and its ring sets it off.
            let style = if hl && led(ri, xi) {
                vs.with_weight(600)
            } else {
                vs
            };
            let full = nf.format(*v);
            // A named value too long for its cell takes the headline's two
            // figures, and may use its cell's full width, without the 2 px
            // pads. A named cell too small for even those is ringed with no
            // number, and the key reads its shade.
            let text = if fits(c, &full, style, inner) {
                Some(full)
            } else if hl {
                let short = NumberFormat::for_headline(&values)
                    .shorter()
                    .with_unit(c.intent.unit)
                    .format(*v);
                fits(c, &short, style, (cell_w, inner.1)).then_some(short)
            } else {
                None
            };
            if let Some(text) = text.filter(|_| every || hl) {
                let at = c.items.len();
                c.text(
                    Part::Value,
                    text,
                    rect.center_x(),
                    rect.center_y() + (MIDDLE * style.size).round(),
                    style,
                    Anchor::Middle,
                    ink,
                );
                c.items[at].grow = Grow::Fade;
            }
        }
    }
    let bottom = grid_top + cell_h * f(rs.len());
    c.plot = Rect::from_ltrb(left, grid_top, right, bottom);
    if every {
        return bottom + PAD - c.top;
    }
    let key_top = bottom + KEY_TOP;
    // The key starts under the grid, or at the card's edge where a wide
    // row-name column would push its high end off the card.
    let start = if left + key_width(c, &nf, (lo, max)) <= right {
        left
    } else {
        c.left + PAD
    };
    key(c, &nf, (lo, max), start, key_top, ramp);
    key_top + KEY_SWATCH.1 + PAD - c.top
}

/// How wide [`key`] draws for `nf` and `(lo, max)`.
fn key_width(c: &Ctx, nf: &NumberFormat, (lo, max): (f64, f64)) -> f32 {
    let ls = c.label_style();
    c.width_of(&nf.format(lo), ls) + KEY_GAP + f(KEY_STEPS) * (KEY_SWATCH.0 + CELL_GAP) - CELL_GAP
        + KEY_GAP
        + c.width_of(&nf.format(max), ls)
}

/// The matrix's shades: the accent's opacity over the track from none up
/// to the most at which ink still reads on the cell at
/// [`MATRIX_INK_CONTRAST`] in every theme the tokens carry, so every value
/// is written in ink, as one table writes its numbers, and none is lost on
/// a mid shade where neither ink nor the card's colour would read. Every
/// theme takes the same opacities, so a card is laid out alike in each. No
/// ink is laid over the top end. The ramp starts at the bare track, not at
/// the calendar heatmap's floor: a cell no row fills draws no track, so the
/// lowest cell still differs from an empty one, and a floor under a top
/// this low would leave the values half the shades there are.
fn matrix_ramp(c: &Ctx) -> impl Fn(f32) -> (f32, f32) + use<> {
    let readable = |top: f32| {
        c.t.themes.all().all(|p| {
            laid(laid(p.card, p.track, 1.0), p.accent, top).contrast(p.ink) >= MATRIX_INK_CONTRAST
        })
    };
    let mut top = 1.0_f32;
    while top > SHADE_FLOOR && !readable(top) {
        top -= 0.01;
    }
    move |t: f32| (top * t.clamp(0.0, 1.0), 0.0)
}

/// `top` at `opacity` times its own alpha laid over the opaque `under`.
fn laid(under: Rgba, top: Rgba, opacity: f32) -> Rgba {
    under.mix(Rgba { a: 255, ..top }, f32::from(top.a) / 255.0 * opacity)
}

/// Whether `text` fits a matrix cell of size `inner`, clear of its edges.
fn fits(c: &Ctx, text: &str, style: Style, inner: (f32, f32)) -> bool {
    c.width_of(text, style) + LABEL_INSET <= inner.0 && style.size + 2.0 <= inner.1
}

/// The key at `key_top` from `start`: the low end, the shades `shade_of`
/// gives from light to full, the highest.
fn key(
    c: &mut Ctx,
    nf: &NumberFormat,
    (lo, max): (f64, f64),
    start: f32,
    key_top: f32,
    shade_of: impl Fn(f32) -> (f32, f32),
) {
    let ls = c.label_style();
    let muted = (Emphasis::Muted, c.pal.muted);
    let (accent_e, accent) = (Emphasis::Accent, c.pal.accent);
    let key_mid = key_top + KEY_SWATCH.1 / 2.0;
    let lo_text = nf.format(lo);
    let hi_text = nf.format(max);
    let mut kx = start;
    c.text(
        Part::Legend,
        lo_text.clone(),
        kx,
        key_mid + (MIDDLE * ls.size).round(),
        ls,
        Anchor::Start,
        muted,
    );
    kx += c.width_of(&lo_text, ls) + KEY_GAP;
    for k in 0..KEY_STEPS {
        let (a, lift) = shade_of(f(k) / f(KEY_STEPS - 1));
        let rect = Rect::from_xywh(kx, key_top, KEY_SWATCH.0, KEY_SWATCH.1);
        let shape = Shape::Rect {
            rect,
            radius: CELL_RADIUS,
            corners: Corners::All,
        };
        c.items.push(Item::new(
            Part::Legend,
            shape.clone(),
            Emphasis::Track,
            c.pal.track,
        ));
        c.items.push(Item::new(
            Part::Legend,
            shape.clone(),
            accent_e,
            accent.with_opacity(a),
        ));
        if lift > 0.0 {
            c.items.push(Item::new(
                Part::Legend,
                shape,
                Emphasis::Ink,
                c.pal.ink.with_opacity(lift),
            ));
        }
        kx += KEY_SWATCH.0 + CELL_GAP;
    }
    c.text(
        Part::Legend,
        hi_text,
        kx + KEY_GAP - CELL_GAP,
        key_mid + (MIDDLE * ls.size).round(),
        ls,
        Anchor::Start,
        muted,
    );
}

#[cfg(test)]
mod tests {
    use super::{SHADE_FLOOR, shade, share};

    #[test]
    fn a_larger_value_is_never_a_lighter_shade() {
        let mut last = (0.0, 0.0);
        for k in 0..=100 {
            let s = shade(share(f64::from(k), 0.0, 100.0));
            assert!(s.0 >= last.0 && s.1 >= last.1, "{k}: {s:?} after {last:?}");
            last = s;
        }
        assert_eq!(
            shade(0.0),
            (SHADE_FLOOR, 0.0),
            "the lowest cell still shows"
        );
        assert!((shade(1.0).0 - 1.0).abs() < 1e-6 && shade(1.0).1 > 0.0);
        assert!(
            (share(5.0, 5.0, 5.0) - 1.0).abs() < 1e-6,
            "one value is the peak"
        );
    }
}
