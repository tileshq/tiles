//! The table (ADR-168): a row per name, sorted by the measure the title is
//! about, which carries a bar beside each value, with the rows' other
//! columns as sent, an optional small trend line and a plain chip, and a
//! total row under a rule. Static in the conversation: no search, no rows
//! that open.

use skia_safe::Rect;
use tiles_intent::{Cell, Intent, IntentError, Total};

use super::{Ctx, Flex, MIDDLE, f};
use crate::format::NumberFormat;
use crate::scale::Linear;
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};
use crate::text::Style;

/// Most rows a table shows, its total row aside.
pub(crate) const MAX_ROWS: usize = 12;
/// Most columns a table shows: the names, the measure, the other columns,
/// the trend line and the chip.
pub(crate) const MAX_COLUMNS: usize = 6;
/// The gap between two columns, and the least it narrows to.
const GAP: f32 = 14.0;
const GAP_MIN: f32 = 8.0;
/// A row's height over the tokens' row step, so a chip has room.
const ROW_EXTRA: f32 = 4.0;
/// How far apart an asked height spreads the rows at most, as a multiple of
/// their own height.
const ROW_SPREAD: f32 = 2.0;
/// The bar's length: what it starts at, the least it keeps and the most it
/// grows to when the card has room.
const BAR: f32 = 96.0;
const BAR_MIN: f32 = 16.0;
/// What the bar keeps before the names, text columns and chip give up
/// width.
const BAR_KEEP: f32 = 56.0;
const BAR_MAX: f32 = 140.0;
/// A bar's thickness, as a share of the row step.
const BAR_THICK: f32 = 0.5;
/// The trend line's length, and the least it keeps.
const TREND: f32 = 64.0;
const TREND_MIN: f32 = 36.0;
/// What the trend line keeps before the names, text columns and chip give
/// up width.
const TREND_KEEP: f32 = 48.0;
/// How much of the row's height the trend line spans.
const TREND_SPAN: f32 = 0.55;
/// The chip's padding either side of its text, and the height it adds.
const CHIP_PAD: f32 = 7.0;
const CHIP_EXTRA: f32 = 6.0;
/// The least a cut text column or chip keeps.
const TEXT_MIN: f32 = 48.0;
/// The least the name column keeps, and that share of the width.
const NAME_MIN: f32 = 64.0;
const NAME_SHARE: f32 = 0.18;
/// The weight of the named rows' names and of the measure's named values.
const NAMED_WEIGHT: u16 = 500;
/// What the measure's heading ends in: the rows are sorted by it.
const SORTED: &str = " ↓";

/// How a column of the rows is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Numbers, right-aligned.
    Numbers,
    /// Text, left-aligned and cut to the column; a number among it is
    /// still written as a number column writes it, right-aligned and
    /// whole, since a number is never cut.
    Text,
}

/// The columns `fields.columns` lists, which the table shows in that order.
fn others(intent: &Intent) -> Vec<usize> {
    intent
        .list("columns")
        .iter()
        .filter_map(|n| intent.table.index(n))
        .collect()
}

/// How many columns a table of `intent` shows.
pub(crate) fn columns(intent: &Intent) -> usize {
    2 + others(intent).len()
        + usize::from(!intent.list("trend").is_empty())
        + usize::from(intent.column("chip").is_some())
}

/// The row `intent.total` names, by its `x` label.
fn total_row(intent: &Intent) -> Option<usize> {
    let Some(Total::Row(label)) = &intent.total else {
        return None;
    };
    let x = intent.column("x")?;
    intent
        .table
        .rows
        .iter()
        .position(|r| r[x].label() == *label)
}

/// What a table refuses before it is laid out: a name in two rows, more
/// rows or columns than it shows, a trend column that holds text or that
/// another role names, a total that names no row or says every row is a
/// step, and a highlight on the total row.
#[allow(clippy::too_many_lines)] // One rule after another, each with its own one-line refusal.
pub(super) fn check(intent: &Intent) -> Result<(), IntentError> {
    let Some(x) = intent.column("x") else {
        return Ok(());
    };
    let rows = intent.table.rows.len() - usize::from(total_row(intent).is_some());
    if rows > MAX_ROWS {
        return Err(IntentError::new(
            "data.rows",
            format!("{rows} rows is more than a table shows ({MAX_ROWS})"),
            format!("send the {MAX_ROWS} rows the title is about, or use bar for a longer ranking"),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    for row in &intent.table.rows {
        let l = row[x].label();
        if seen.contains(&l) {
            return Err(IntentError::new(
                "data.rows",
                format!(
                    "\"{}\" names two rows of the table",
                    tiles_intent::one_line(&l)
                ),
                "send one row per x value, adding up the rows that share one",
            ));
        }
        seen.insert(l);
    }
    // A column takes one role, so no column is shown twice.
    for (list, names) in &intent.lists {
        for (i, name) in names.iter().enumerate() {
            let other = intent
                .fields
                .iter()
                .find(|(_, c)| *c == name)
                .map(|(role, _)| role.as_str())
                .or_else(|| {
                    intent
                        .lists
                        .iter()
                        .find(|(role, cols)| *role != list && cols.contains(name))
                        .map(|(role, _)| role.as_str())
                });
            if let Some(role) = other {
                return Err(IntentError::new(
                    format!("fields.{list}[{i}]"),
                    format!("lists column \"{name}\", which fields.{role} also names"),
                    format!("leave \"{name}\" out of fields.{list}; a column takes one role"),
                ));
            }
        }
    }
    for (i, name) in intent.list("trend").iter().enumerate() {
        let Some(c) = intent.table.index(name) else {
            continue;
        };
        if let Some(r) = intent
            .table
            .rows
            .iter()
            .position(|row| matches!(row[c], Cell::Text(_)))
        {
            return Err(IntentError::new(
                format!("fields.trend[{i}]"),
                format!("column \"{name}\" holds text in row {r}"),
                "send each period's value as a plain number, with no separators, symbols or \
                 units",
            ));
        }
    }
    let trend: Vec<usize> = intent
        .list("trend")
        .iter()
        .filter_map(|n| intent.table.index(n))
        .collect();
    if !trend.is_empty()
        && intent
            .table
            .rows
            .iter()
            .all(|row| trend.iter().all(|&c| row[c].number().is_none()))
    {
        return Err(IntentError::new(
            "fields.trend",
            "names columns that hold no numbers",
            "name the columns of each period's number, or drop fields.trend",
        ));
    }
    let total = match &intent.total {
        Some(Total::Steps) => {
            return Err(IntentError::new(
                "total",
                "is false, which says nothing of a table",
                "name the total row's x value, or drop total",
            ));
        }
        Some(Total::Row(label)) => match total_row(intent) {
            Some(r) => Some(r),
            None => {
                return Err(IntentError::new(
                    "total",
                    format!(
                        "\"{}\" names no row of the table",
                        tiles_intent::one_line(label)
                    ),
                    "name the total row's x value exactly as it appears in the data, or drop \
                     total",
                ));
            }
        },
        None => None,
    };
    if let Some(r) = total {
        let label = intent.table.rows[r][x].label();
        if let Some(i) = intent.highlight.iter().position(|h| *h == label) {
            return Err(IntentError::new(
                format!("highlight[{i}]"),
                format!(
                    "\"{}\" is the total row, which takes no highlight",
                    tiles_intent::one_line(&label)
                ),
                "name a row the total adds up, or drop it from highlight",
            ));
        }
    }
    let shown = columns(intent);
    if shown > MAX_COLUMNS {
        return Err(IntentError::new(
            "fields.columns",
            format!(
                "makes {shown} columns with the names, measure, trend and chip, more than a \
                 table shows ({MAX_COLUMNS})"
            ),
            "list fewer columns in fields.columns",
        ));
    }
    Ok(())
}

/// [`super::mend`] for a table: a total of `false`, which says nothing of a
/// table, is left out.
pub(super) fn mend(intent: &mut Intent) {
    if matches!(intent.total, Some(Total::Steps)) {
        intent.total = None;
        intent
            .notes
            .push("A table has no steps, so Tiles left total out.".into());
    }
}

/// One column as laid out: its left edge and width, and how much it may
/// give up.
#[derive(Clone, Copy)]
struct Col {
    width: f32,
    least: f32,
}

/// The table, rows from `c.top`. Returns its height.
#[allow(
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::cast_possible_truncation
)] // A layout reads top to bottom as geometry.
pub(super) fn table(c: &mut Ctx) -> f32 {
    let intent = c.intent;
    let (Some(xc), Some(yc)) = (c.col("x"), c.col("y")) else {
        return 0.0;
    };
    let chip = c.col("chip");
    let trend: Vec<usize> = intent
        .list("trend")
        .iter()
        .filter_map(|n| intent.table.index(n))
        .collect();
    let others = others(intent);
    let total = total_row(intent);
    // The rows the title names lead (M10), then the rest by the measure,
    // largest first; a row with no value goes last, and ties keep the
    // order sent. The order follows the rows the call named and the
    // colour the highlight, so a focus moves no row (ADR-078).
    let mut order: Vec<usize> = (0..intent.table.rows.len())
        .filter(|r| Some(*r) != total)
        .collect();
    let leads: Vec<bool> = intent
        .table
        .rows
        .iter()
        .map(|row| c.leads(&row[xc].label()))
        .collect();
    let marked: Vec<bool> = intent
        .table
        .rows
        .iter()
        .map(|row| c.is_highlight(&row[xc].label()))
        .collect();
    let named = |r: usize| marked[r];
    order.sort_by(|&a, &b| {
        let (va, vb) = (
            intent.table.rows[a][yc].number(),
            intent.table.rows[b][yc].number(),
        );
        leads[b].cmp(&leads[a]).then_with(|| match (va, vb) {
            (Some(va), Some(vb)) => vb.total_cmp(&va),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        })
    });
    let shown: Vec<usize> = order.iter().copied().chain(total).collect();

    let ls = c.label_style();
    let bold = ls.with_weight(NAMED_WEIGHT);
    let vs = c.row_value_style();
    let vs_bold = vs.with_weight(c.t.text.value_weight);
    let off = c.t.marks.row_value_offset;
    let values: Vec<f64> = shown
        .iter()
        .filter_map(|&r| intent.table.rows[r][yc].number())
        .collect();
    let nf = NumberFormat::for_values(&values).with_unit(intent.unit);
    let kinds: Vec<(Kind, NumberFormat)> = others
        .iter()
        .map(|&col| {
            let cells: Vec<&Cell> = shown.iter().map(|&r| &intent.table.rows[r][col]).collect();
            let numbers: Vec<f64> = cells.iter().filter_map(|c| c.number()).collect();
            let kind = if cells.iter().any(|c| matches!(c, Cell::Text(_))) {
                Kind::Text
            } else {
                Kind::Numbers
            };
            (kind, NumberFormat::for_values(&numbers))
        })
        .collect();
    let cell_text = |col: usize, k: usize, r: usize| match (&intent.table.rows[r][col], kinds[k].0)
    {
        (Cell::Number(n), _) => kinds[k].1.format(*n),
        (cell, _) => cell.label(),
    };
    let header = |col: usize| tiles_intent::text::drawable(&intent.table.columns[col]);
    let widest = |texts: &mut dyn Iterator<Item = (String, Style)>| {
        texts.map(|(t, s)| c.width_of(&t, s)).fold(0.0, f32::max)
    };

    // Each column's natural width and the least it can give up to.
    let names: Vec<String> = shown
        .iter()
        .map(|&r| intent.table.rows[r][xc].label())
        .collect();
    let name_w =
        widest(&mut names.iter().map(|n| (n.clone(), bold))).max(c.width_of(&header(xc), ls));
    let name = Col {
        width: name_w,
        least: name_w.min(NAME_MIN.max(c.width * NAME_SHARE)),
    };
    let value_w = widest(&mut shown.iter().filter_map(|&r| {
        intent.table.rows[r][yc]
            .number()
            .map(|v| (nf.format(v), vs_bold))
    }));
    let measure_head = format!("{}{SORTED}", header(yc));
    let measure = Col {
        width: (BAR + off + value_w).max(c.width_of(&measure_head, ls)),
        least: BAR_MIN + off + value_w,
    };
    let mut rest: Vec<Col> = others
        .iter()
        .enumerate()
        .map(|(k, &col)| {
            let cells = widest(&mut shown.iter().map(|&r| (cell_text(col, k, r), vs)));
            let head = c.width_of(&header(col), ls);
            match kinds[k].0 {
                Kind::Numbers => Col {
                    width: cells.max(head),
                    least: cells.max(c.width_of("…", ls)),
                },
                Kind::Text => {
                    let numbers = widest(
                        &mut shown
                            .iter()
                            .filter(|&&r| matches!(intent.table.rows[r][col], Cell::Number(_)))
                            .map(|&r| (cell_text(col, k, r), vs)),
                    );
                    Col {
                        width: cells.max(head),
                        least: cells.max(head).min(TEXT_MIN).max(numbers),
                    }
                }
            }
        })
        .collect();
    let trend_head = trend_heading(intent);
    // The trend's heading stays whole down to the trend's own length.
    let trend_col = (!trend.is_empty()).then(|| {
        let head = c.width_of(&trend_head, ls);
        Col {
            width: TREND.max(head.min(TREND * 1.5)),
            least: head.clamp(TREND_MIN, TREND),
        }
    });
    let chips: Vec<String> = chip
        .map(|k| {
            order
                .iter()
                .map(|&r| intent.table.rows[r][k].label())
                .collect()
        })
        .unwrap_or_default();
    let chip_col = chip.map(|k| {
        let w = widest(&mut chips.iter().map(|t| (t.clone(), ls))) + 2.0 * CHIP_PAD;
        let w = w.max(c.width_of(&header(k), ls));
        Col {
            width: w,
            least: w.min(TEXT_MIN),
        }
    });

    // Fit the columns to the card: with room to spare the bar grows and
    // the gaps widen; short of room the columns give up width in stages
    // (see `shrink`), and a table that still does not fit is refused.
    let mut cols: Vec<Col> = vec![name, measure];
    cols.append(&mut rest);
    cols.extend(trend_col);
    cols.extend(chip_col);
    let count = cols.len();
    let trend_at = trend_col.map(|_| 2 + others.len());
    let chip_at = chip_col.map(|_| count - 1);
    let text: Vec<usize> = std::iter::once(0)
        .chain(
            (0..others.len())
                .filter(|&k| kinds[k].0 == Kind::Text)
                .map(|k| 2 + k),
        )
        .chain(chip_at)
        .collect();
    let numbers: Vec<usize> = (0..others.len())
        .filter(|&k| kinds[k].0 == Kind::Numbers)
        .map(|k| 2 + k)
        .collect();
    let slack = c.width - cols.iter().map(|k| k.width).sum::<f32>() - GAP * f(count - 1);
    let gap = if slack > 0.0 {
        let grow = slack.min(BAR_MAX - BAR);
        cols[1].width += grow;
        GAP + (slack - grow) / f(count - 1)
    } else {
        let Some(gap) = shrink(&mut cols, -slack, (trend_at, &text, &numbers)) else {
            c.unfit = Some(IntentError::new(
                "data.rows",
                format!(
                    "the table's {count} columns do not fit side by side on a {} px card",
                    (c.width + 2.0 * c.left).round()
                ),
                "send fewer columns, or render the card wider",
            ));
            return 0.0;
        };
        gap
    };
    let mut lefts = Vec::with_capacity(count);
    let mut at = c.left;
    for k in &cols {
        lefts.push(at);
        at += k.width + gap;
    }
    let right = |i: usize| lefts[i] + cols[i].width;

    // Text cut to its column.
    let names_shown = c.fit_all(&names, bold, cols[0].width / c.width);

    // An asked height spreads the rows, never closer than they stand and
    // at most twice as far apart: a table has rows to read, not a plot to
    // fill.
    // A dense table's rows stand at its row step (ADR-221).
    let own = c.t.marks.row_step + if c.dense { 0.0 } else { ROW_EXTRA };
    let row = c.flex(Flex {
        natural: own,
        per: f(shown.len()).max(1.0),
        least: own,
        most: own * ROW_SPREAD,
        whole: false,
    });
    let head_h = c.t.marks.row_step;
    let top = c.top;
    let base = |y: f32, style: Style| y + (MIDDLE * style.size).round();
    let muted = (Emphasis::Muted, c.pal.muted);
    let ink = (Emphasis::Ink, c.pal.ink);
    let grid = |c: &mut Ctx, y: f32| {
        let line = Shape::Line {
            points: vec![(c.left, y), (c.left + c.width, y)],
            width: c.t.marks.grid_width,
        };
        c.items
            .push(Item::new(Part::Grid, line, Emphasis::Grid, c.pal.grid));
    };

    // The headings: the measure's in ink with the sort mark, the rest muted.
    let hy = base(top + head_h / 2.0, ls);
    let fade = |c: &mut Ctx| {
        if let Some(last) = c.items.last_mut() {
            last.grow = Grow::Fade;
        }
    };
    let name_head = fit(c, &header(xc), ls, cols[0].width);
    c.text(
        Part::AxisLabel,
        name_head,
        lefts[0],
        hy,
        ls,
        Anchor::Start,
        muted,
    );
    fade(c);
    let arrow = c.width_of(SORTED, ls);
    let measure_head = format!(
        "{}{SORTED}",
        fit(c, &header(yc), ls, (cols[1].width - arrow).max(0.0))
    );
    c.text(
        Part::AxisLabel,
        measure_head,
        lefts[1],
        hy,
        ls,
        Anchor::Start,
        ink,
    );
    fade(c);
    for (k, &col) in others.iter().enumerate() {
        let i = 2 + k;
        let text = fit(c, &header(col), ls, cols[i].width);
        let (x, anchor) = match kinds[k].0 {
            Kind::Numbers => (right(i), Anchor::End),
            Kind::Text => (lefts[i], Anchor::Start),
        };
        c.text(Part::AxisLabel, text, x, hy, ls, anchor, muted);
        fade(c);
    }
    if let Some(i) = trend_at {
        let text = fit(c, &trend_head, ls, cols[i].width);
        c.text(
            Part::AxisLabel,
            text,
            lefts[i],
            hy,
            ls,
            Anchor::Start,
            muted,
        );
        fade(c);
    }
    if let (Some(i), Some(k)) = (chip_at, chip) {
        let text = fit(c, &header(k), ls, cols[i].width);
        c.text(Part::AxisLabel, text, right(i), hy, ls, Anchor::End, muted);
        fade(c);
    }
    grid(c, top + head_h);

    // The measure's bar scale, from zero, over the rows and not the total.
    let bar_values: Vec<f64> = order
        .iter()
        .filter_map(|&r| intent.table.rows[r][yc].number())
        .collect();
    let lo = bar_values.iter().copied().fold(0.0, f64::min);
    let hi = bar_values.iter().copied().fold(0.0, f64::max);
    let bar_len = cols[1].width - off - value_w;
    let scale = Linear {
        d0: lo,
        d1: if hi > lo { hi } else { lo + 1.0 },
        r0: lefts[1],
        r1: lefts[1] + bar_len,
    };
    let zero = scale.map(0.0);
    let thick = (c.t.marks.row_step * BAR_THICK).round();
    // One trend scale over the rows and not the total, as small multiples
    // share one scale (M21): a quiet row stays flat beside a busy one.
    let (tlo, thi) = order
        .iter()
        .flat_map(|&r| {
            trend
                .iter()
                .filter_map(move |&col| intent.table.rows[r][col].number())
        })
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });

    let rows_top = top + head_h;
    for (i, &r) in shown.iter().enumerate() {
        let is_total = Some(r) == total;
        let y0 = rows_top + row * f(i);
        // A rule between rows, and over the total.
        if i > 0 {
            grid(c, y0);
        }
        let marks_from = c.items.len();
        let cy = y0 + row / 2.0;
        let hl = !is_total && named(r);
        let cells = &intent.table.rows[r];
        let tip = tip(c, &others, &trend, &nf, r, &cell_text);
        // The name.
        let (style, look) = if hl { (bold, ink) } else { (ls, muted) };
        c.text(
            Part::AxisLabel,
            names_shown[i].clone(),
            lefts[0],
            base(cy, style),
            style,
            Anchor::Start,
            look,
        );
        fade(c);
        // The measure: a bar from zero and its value past the bar's end.
        if let Some(v) = cells[yc].number() {
            let end = scale.map(v);
            let value_look = if is_total || hl { ink } else { muted };
            let style = if hl { vs_bold } else { vs };
            if !is_total {
                let (e, col) = c.mark_color(hl);
                let (rect, corners) = if v >= 0.0 {
                    (
                        Rect::from_ltrb(zero, cy - thick / 2.0, end, cy + thick / 2.0),
                        Corners::Right,
                    )
                } else {
                    (
                        Rect::from_ltrb(end, cy - thick / 2.0, zero, cy + thick / 2.0),
                        Corners::Left,
                    )
                };
                let shape = Shape::Rect {
                    rect,
                    radius: c.t.marks.bar_radius,
                    corners,
                };
                c.items.push(
                    Item::new(Part::Mark, shape, e, col)
                        .datum(r, tip.clone())
                        .highlighted(hl)
                        .grow(Grow::FromX(zero)),
                );
            }
            let lx = if is_total {
                lefts[1]
            } else {
                end.max(zero) + off
            };
            c.text(
                Part::Value,
                nf.format(v),
                lx,
                base(cy, style),
                style,
                Anchor::Start,
                value_look,
            );
            fade(c);
        }
        // The other columns, as sent.
        for (k, &col) in others.iter().enumerate() {
            let i = 2 + k;
            if matches!(cells[col], Cell::Null) {
                continue;
            }
            let (text, anchor, x) = match (kinds[k].0, &cells[col]) {
                (Kind::Numbers, _) | (Kind::Text, Cell::Number(_)) => {
                    (cell_text(col, k, r), Anchor::End, right(i))
                }
                (Kind::Text, _) => (
                    fit(c, &cell_text(col, k, r), vs, cols[i].width),
                    Anchor::Start,
                    lefts[i],
                ),
            };
            let look = if hl { ink } else { muted };
            c.text(Part::Value, text, x, base(cy, vs), vs, anchor, look);
            fade(c);
        }
        // The trend line, on the scale every row shares, with a dot on its last
        // value. A missing period breaks the line rather than bridging it,
        // as a line's gap does: each run of periods with numbers is its own
        // line, and a lone value between gaps is a dot.
        if let Some(i) = trend_at.filter(|_| !is_total) {
            let points: Vec<(usize, f64)> = trend
                .iter()
                .enumerate()
                .filter_map(|(p, &col)| cells[col].number().map(|v| (p, v)))
                .collect();
            if !points.is_empty() {
                let dot = c.t.marks.point_radius;
                let half = row * TREND_SPAN / 2.0;
                let ty = Linear {
                    d0: tlo,
                    d1: thi,
                    r0: cy + half,
                    r1: cy - half,
                };
                let x0 = lefts[i] + dot;
                let span = cols[i].width - 2.0 * dot;
                let px = |p: usize| {
                    if trend.len() > 1 {
                        x0 + span * f(p) / f(trend.len() - 1)
                    } else {
                        x0 + span
                    }
                };
                let py = |v: f64| if thi > tlo { ty.map(v) } else { cy };
                let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
                for (k, &(p, v)) in points.iter().enumerate() {
                    if k == 0 || points[k - 1].0 + 1 != p {
                        runs.push(Vec::new());
                    }
                    if let Some(run) = runs.last_mut() {
                        run.push((px(p), py(v)));
                    }
                }
                let (e, col) = c.mark_color(hl);
                let width = if hl {
                    c.t.marks.line_width
                } else {
                    c.t.marks.line_width_rest
                };
                let last = runs.len() - 1;
                for (k, run) in runs.into_iter().enumerate() {
                    // The last run's dot is the end dot drawn below.
                    if run.len() == 1 && k < last {
                        let (cx, cy) = run[0];
                        c.items.push(
                            Item::new(Part::Mark, Shape::Circle { cx, cy, r: dot }, e, col)
                                .datum(r, tip.clone())
                                .highlighted(hl)
                                .grow(Grow::Wipe),
                        );
                    }
                    if run.len() > 1 {
                        c.items.push(
                            Item::new(Part::Mark, Shape::Line { points: run, width }, e, col)
                                .datum(r, tip.clone())
                                .highlighted(hl)
                                .grow(Grow::Wipe),
                        );
                    }
                }
                if let Some(&(p, v)) = points.last() {
                    let (cx, cy) = (px(p), py(v));
                    c.items.push(
                        Item::new(Part::Mark, Shape::Circle { cx, cy, r: dot }, e, col)
                            .datum(r, tip.clone())
                            .highlighted(hl)
                            .grow(Grow::Wipe),
                    );
                }
            }
        }
        // The chip: plain, whatever it says.
        if let (Some(i), Some(k)) = (chip_at.filter(|_| !is_total), chip) {
            let text = cells[k].label();
            if !text.is_empty() {
                let shown = fit(c, &text, ls, cols[i].width - 2.0 * CHIP_PAD);
                let w = c.width_of(&shown, ls) + 2.0 * CHIP_PAD;
                let h = ls.size + CHIP_EXTRA;
                let rect = Rect::from_ltrb(right(i) - w, cy - h / 2.0, right(i), cy + h / 2.0);
                let pill = Shape::Rect {
                    rect,
                    radius: h / 2.0,
                    corners: Corners::All,
                };
                c.items.push(
                    Item::new(Part::Guide, pill, Emphasis::Track, c.pal.track).grow(Grow::Fade),
                );
                c.text(
                    Part::AxisLabel,
                    shown,
                    right(i) - w / 2.0,
                    base(cy, ls),
                    ls,
                    Anchor::Middle,
                    muted,
                );
                fade(c);
            }
        }
        // Every row answers hover across its whole width, from an undrawn
        // target over the row: a table names each value by its row's name,
        // so the name answers as the value does, and a row that draws no
        // mark, such as the total, still answers and lists its values for
        // the result. The smallest target under a pointer wins
        // (`hit::hit_at`), so a bar and a trend line still answer where
        // they are drawn. The target is in its row's mark colour, which the
        // tooltip's swatch takes; a row with no mark has none to give.
        let marked = c.items[marks_from..].iter().any(|m| m.part == Part::Mark);
        let (e, col) = if marked {
            c.mark_color(hl)
        } else {
            (Emphasis::Grid, c.pal.grid)
        };
        let shape = Shape::Rect {
            rect: Rect::from_ltrb(c.left, y0, c.left + c.width, y0 + row),
            radius: 0.0,
            corners: Corners::All,
        };
        c.items
            .push(Item::new(Part::Hit, shape, e, col).datum(r, tip.clone()));
    }
    let height = head_h + row * f(shown.len());
    c.plot = Rect::from_xywh(c.left, top, c.width, height);
    height
}

/// Takes `deficit` out of `cols`, a stage at a time until it is gone: the
/// bar and the trend line give up part of their length; the names, text
/// columns and chip, `text`, give up width in proportion to what each can;
/// the bar and the trend line go down to their least; the gaps narrow; and
/// last the number headings, `numbers`, are cut to their values, since a
/// heading cut short no longer says what its column holds. Returns the gap
/// between columns, or `None` when the columns cannot fit.
fn shrink(
    cols: &mut [Col],
    mut deficit: f32,
    (trend, text, numbers): (Option<usize>, &[usize], &[usize]),
) -> Option<f32> {
    let n = cols.len();
    let take = |cols: &mut [Col], i: usize, floor: f32, deficit: &mut f32| {
        let cut = (cols[i].width - floor.max(cols[i].least)).clamp(0.0, *deficit);
        cols[i].width -= cut;
        *deficit -= cut;
    };
    take(
        cols,
        1,
        cols[1].least.max(cols[1].width - (BAR - BAR_KEEP)),
        &mut deficit,
    );
    if let Some(t) = trend {
        take(cols, t, TREND_KEEP, &mut deficit);
    }
    let room: f32 = text.iter().map(|&i| cols[i].width - cols[i].least).sum();
    if room > 0.0 && deficit > 0.0 {
        let share = (deficit / room).min(1.0);
        for &i in text {
            let cut = (cols[i].width - cols[i].least) * share;
            cols[i].width -= cut;
        }
        deficit = (deficit - room).max(0.0);
    }
    take(cols, 1, 0.0, &mut deficit);
    if let Some(t) = trend {
        take(cols, t, 0.0, &mut deficit);
    }
    let gap = GAP - (deficit / f(n - 1)).min(GAP - GAP_MIN);
    deficit = (deficit - (GAP - gap) * f(n - 1)).max(0.0);
    for &i in numbers {
        take(cols, i, 0.0, &mut deficit);
    }
    (deficit <= 0.5).then_some(gap)
}

/// `text` within `w`: whole when it fits, else its longest start with an
/// ellipsis.
fn fit(c: &Ctx, text: &str, style: Style, w: f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    c.fit_end(&chars, style, w)
}

/// The trend line's heading: its first and last period, or `Trend` when
/// either shows nothing.
fn trend_heading(intent: &Intent) -> String {
    let first = intent
        .list("trend")
        .first()
        .map(|n| tiles_intent::text::drawable(n));
    let last = intent
        .list("trend")
        .last()
        .map(|n| tiles_intent::text::drawable(n));
    match (first, last) {
        (Some(a), Some(b)) if !a.is_empty() && !b.is_empty() && a != b => format!("{a}–{b}"),
        (Some(a), _) if !a.is_empty() => a,
        _ => "Trend".into(),
    }
}

/// A row's hover text: each column it shows, a name and a value a line.
fn tip(
    c: &Ctx,
    others: &[usize],
    trend: &[usize],
    nf: &NumberFormat,
    r: usize,
    cell_text: &dyn Fn(usize, usize, usize) -> String,
) -> String {
    let intent = c.intent;
    let cells = &intent.table.rows[r];
    let mut lines = Vec::new();
    for role in ["x", "y"] {
        if let Some(col) = c.col(role) {
            let value = match (role, cells[col].number()) {
                ("y", Some(v)) => nf.format(v),
                _ => cells[col].label(),
            };
            lines.push(format!("{}: {value}", c.column_name(role)));
        }
    }
    // A cell with nothing in it, such as the total's trend, is not listed.
    for (k, &col) in others.iter().enumerate() {
        let value = cell_text(col, k, r);
        if value.is_empty() {
            continue;
        }
        lines.push(format!(
            "{}: {value}",
            tiles_intent::text::drawable(&intent.table.columns[col])
        ));
    }
    let values: Vec<f64> = trend.iter().filter_map(|&k| cells[k].number()).collect();
    if !values.is_empty() {
        let tf = NumberFormat::for_values(&values);
        let listed: Vec<String> = trend
            .iter()
            .map(|&k| {
                cells[k]
                    .number()
                    .map_or_else(|| "–".into(), |v| tf.format(v))
            })
            .collect();
        lines.push(format!("{}: {}", trend_heading(intent), listed.join(", ")));
    }
    if let Some(col) = c.col("chip").filter(|&col| !cells[col].label().is_empty()) {
        lines.push(format!("{}: {}", c.column_name("chip"), cells[col].label()));
    }
    lines.join("\n")
}
