//! The timeline: one bar per row from its start to its end (ADR-167).

use skia_safe::Rect;
use tiles_intent::{Cell, Intent, IntentError, MAX_MAGNITUDE, too_large};

use super::periods::{instant, time_ticks, written};
use super::{Ctx, LABEL_GAP, LABEL_SHARE, MIDDLE, PAD, Under, f};
use crate::format::NumberFormat;
use crate::scale::{Band, Linear, nice, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Grow, Item, Part, Shape};

/// Ticks on the timeline's axis, as the plan's mockups draw them, and the
/// most a time axis writes.
const TIMELINE_TICKS: f64 = 5.0;
const MOST_TIME_TICKS: usize = 7;

/// The today rule's dash and gap, and the room it leaves round text it
/// passes.
const DASH: f32 = 4.0;
const DASH_GAP: f32 = 3.0;
const RULE_CLEAR: f32 = 2.0;

/// The narrowest bar drawn, so a row that starts and ends together still
/// shows where it stands.
const LEAST_BAR: f32 = 2.0;

/// Seconds in a day, minute and hour.
const DAY: i64 = 86_400;

/// What a timeline's start and end hold: numbers, such as seconds from a
/// run's start, or ISO 8601 dates and times, read as seconds since 1970 at
/// their instants, each offset applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    Numbers,
    /// Dates and times; `clock` when any gives a clock time.
    Times {
        clock: bool,
    },
}

/// A timeline's rows as read: the axis, each row's start and end where
/// both are given, and today on the same axis.
struct Read {
    axis: Axis,
    spans: Vec<Option<(f64, f64)>>,
    today: Option<f64>,
}

/// Why a start, end or today cell has no place on the axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refused {
    /// Text that is neither a number nor an ISO date.
    Neither,
    /// Text that spells a number larger than [`MAX_MAGNITUDE`].
    Large,
}

/// A start, end or today cell as a place on the axis: a number, or text
/// that spells one within [`MAX_MAGNITUDE`], or an ISO date or time as seconds since 1970 written
/// at `zone`, the offset from UTC in seconds the card writes its times at,
/// and whether it gives a clock time. A time with an offset of its own is
/// moved to `zone`; one without is read as written.
fn place(cell: &Cell, zone: i64) -> Result<Option<(f64, Option<bool>)>, Refused> {
    if let Some(n) = cell.plain_number() {
        if n.abs() > MAX_MAGNITUDE {
            return Err(Refused::Large);
        }
        return Ok(Some((n, None)));
    }
    let Cell::Text(t) = cell else {
        return Ok(None);
    };
    let (s, clock, offset) = instant(t).ok_or(Refused::Neither)?;
    let s = s - offset.map_or(0, |o| o - zone);
    #[allow(clippy::cast_precision_loss)] // Seconds since 1970 fit an f64 exactly.
    Ok(Some((s as f64, Some(clock))))
}

/// The offset from UTC the card writes its times at: the first a start,
/// end or today gives, else none.
fn zone(intent: &Intent, s: usize, e: usize) -> i64 {
    intent
        .table
        .rows
        .iter()
        .flat_map(|row| [&row[s], &row[e]])
        .chain(&intent.today)
        .find_map(|cell| match cell {
            Cell::Text(t) => instant(t).and_then(|(_, _, offset)| offset),
            _ => None,
        })
        .unwrap_or(0)
}

/// Reads the start and end of every row and today, refusing text that is
/// neither a number nor an ISO date, and numbers mixed with dates.
fn read(intent: &Intent, s: usize, e: usize) -> Result<Read, IntentError> {
    let zone = zone(intent, s, e);
    let mut kind: Option<bool> = None;
    let mut clock = false;
    let mut spans = Vec::with_capacity(intent.table.rows.len());
    let mut agree = |key: String, dated: Option<bool>| -> Result<(), IntentError> {
        let is_date = dated.is_some();
        clock |= dated.unwrap_or(false);
        match kind {
            Some(k) if k != is_date => Err(IntentError::new(
                key,
                "mixes numbers and dates",
                "send every start and end, and today, as numbers, or every one as an ISO date \
                 such as 2026-12-22",
            )),
            _ => {
                kind = Some(is_date);
                Ok(())
            }
        }
    };
    for (r, row) in intent.table.rows.iter().enumerate() {
        let mut ends = [None, None];
        for (k, (c, role)) in [(s, "start"), (e, "end")].into_iter().enumerate() {
            let at = place(&row[c], zone).map_err(|why| match why {
                Refused::Large => too_large(&intent.table.columns[c], r, None),
                Refused::Neither => IntentError::new(
                    format!("data.rows[{r}]"),
                    format!("{role} is neither a number nor an ISO date"),
                    "send start and end as numbers, or as ISO dates such as 2026-12-22",
                ),
            })?;
            if let Some((v, dated)) = at {
                agree(format!("data.rows[{r}]"), dated)?;
                ends[k] = Some(v);
            }
        }
        spans.push(ends[0].zip(ends[1]));
    }
    let today = match &intent.today {
        Some(cell) => match place(cell, zone) {
            Ok(Some((v, dated))) => {
                agree("today".into(), dated)?;
                Some(v)
            }
            _ => {
                return Err(IntentError::new(
                    "today",
                    "is not an ISO date",
                    "send today as start and end are sent, a number or an ISO date such as \
                     2026-12-22, or drop today",
                ));
            }
        },
        None => None,
    };
    let axis = if kind == Some(true) {
        Axis::Times { clock }
    } else {
        Axis::Numbers
    };
    Ok(Read { axis, spans, today })
}

/// What the timeline's rows must hold: starts and ends that are all numbers
/// or all ISO dates, at least one row with both, no end before its start,
/// each row its own name, and a progress share from 0 to 1 where one is
/// sent. A row missing its start or end is a gap, as on every form.
///
/// # Errors
///
/// The first rule a row breaks, with a one-line fix (ADR-003).
pub(super) fn check(intent: &Intent) -> Result<(), IntentError> {
    let (Some(x), Some(s), Some(e)) = (
        intent.column("x"),
        intent.column("start"),
        intent.column("end"),
    ) else {
        return Ok(());
    };
    let p = intent.column("progress");
    let mut seen: Vec<String> = Vec::new();
    for (r, row) in intent.table.rows.iter().enumerate() {
        let name = row[x].label();
        if seen.contains(&name) {
            return Err(IntentError::new(
                format!("data.rows[{r}]"),
                "repeats the name of an earlier row",
                "send one row per name",
            ));
        }
        seen.push(name);
    }
    let read = read(intent, s, e)?;
    for (r, span) in read.spans.iter().enumerate() {
        if let Some((a, b)) = span
            && b < a
        {
            return Err(IntentError::new(
                format!("data.rows[{r}]"),
                "end is before start",
                "send the earlier value in start and the later in end",
            ));
        }
        if let Some(v) = p.and_then(|p| intent.table.rows[r][p].number())
            && !(0.0..=1.0).contains(&v)
        {
            return Err(IntentError::new(
                format!("data.rows[{r}]"),
                "progress is outside 0 to 1",
                "send progress as the share done, from 0 to 1, such as 0.4 for 40%",
            ));
        }
    }
    if read.spans.iter().all(Option::is_none) {
        return Err(IntentError::new(
            "data.rows",
            "no row holds both a start and an end",
            "fill both columns in at least one row",
        ));
    }
    Ok(())
}

/// One row as drawn.
struct Row {
    label: String,
    start: f64,
    end: f64,
    progress: Option<f64>,
    sent: usize,
}

/// A length of time in seconds, as a time axis's lengths are written:
/// whole days as days, else its two largest of days, hours, minutes and
/// seconds (`3 days`, `1h 30m`, `9m 40s`, `45s`).
#[allow(clippy::cast_possible_truncation)] // Seconds between two dates a card can draw.
fn duration(seconds: f64) -> String {
    let s = seconds.round() as i64;
    if s > 0 && s % DAY == 0 {
        let d = s / DAY;
        return format!("{d} day{}", if d == 1 { "" } else { "s" });
    }
    let parts = [
        (s / DAY, "d"),
        (s % DAY / 3600, "h"),
        (s % 3600 / 60, "m"),
        (s % 60, "s"),
    ];
    let shown: Vec<String> = parts
        .iter()
        .skip_while(|(n, _)| *n == 0)
        .take(2)
        .enumerate()
        .map(|(i, (n, u))| {
            if i == 0 {
                format!("{n}{u}")
            } else {
                format!("{n:02}{u}")
            }
        })
        .collect();
    if shown.is_empty() {
        "0s".into()
    } else {
        shown.join(" ")
    }
}

/// One bar per row in the order sent, from its start to its end on a
/// shared axis along the bottom, its length written past its end. The row
/// the title names takes the accent, or red on a bad finding, and the rest
/// are grey; with none named every bar takes the accent (K1 to K3). A
/// progress share fills each bar from its start, the rest of it a track,
/// and where any row has one a row without is all track; `today` draws a
/// dashed rule named over the rows. Dates and times run on a time axis
/// from the first start to the last end, at round steps.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(super) fn timeline(c: &mut Ctx) -> f32 {
    let (xc, sc, ec) = (
        c.col("x").unwrap_or(0),
        c.col("start").unwrap_or(0),
        c.col("end").unwrap_or(0),
    );
    let pc = c.col("progress");
    let Ok(read) = read(c.intent, sc, ec) else {
        // `check` refused the rows before layout.
        return 0.0;
    };
    let rows: Vec<Row> = read
        .spans
        .iter()
        .enumerate()
        .filter_map(|(r, span)| {
            let (start, end) = (*span)?;
            let row = &c.intent.table.rows[r];
            Some(Row {
                label: row[xc].label(),
                start,
                end,
                progress: pc.and_then(|p| row[p].number()),
                sent: r,
            })
        })
        .collect();
    let tracked = rows.iter().any(|r| r.progress.is_some());
    let ls = c.label_style();
    let vs = c.row_value_style();
    let off = c.t.marks.row_value_offset;
    let names: Vec<String> = rows.iter().map(|r| r.label.clone()).collect();
    let labels = c.fit_all(&names, ls, LABEL_SHARE);
    let widest = labels.iter().map(|l| c.width_of(l, ls)).fold(0.0, f32::max);
    let lengths: Vec<f64> = rows.iter().map(|r| r.end - r.start).collect();
    let nf = NumberFormat::for_values(&lengths).with_unit(c.intent.unit);
    let times = matches!(read.axis, Axis::Times { .. });
    let length = |v: f64| if times { duration(v) } else { nf.format(v) };
    let today = read.today;
    let min = rows
        .iter()
        .map(|r| r.start)
        .chain(today)
        .fold(f64::INFINITY, f64::min);
    let max = rows
        .iter()
        .map(|r| r.end)
        .chain(today)
        .fold(f64::NEG_INFINITY, f64::max);
    // Numbers read from zero, as a run's seconds do, unless the rows sit
    // far from it, on a nice domain; times run from the first start to the
    // last end.
    let (lo, hi) = if times {
        if max > min {
            (min, max)
        } else {
            (min - 3600.0, max + 3600.0)
        }
    } else {
        let from = if min >= 0.0 && min <= max / 2.0 {
            0.0
        } else {
            min
        };
        nice(from, max, TIMELINE_TICKS)
    };
    let tf = c.tick_format(&ticks(lo, hi, TIMELINE_TICKS), true);
    let left = c.left + PAD + widest + c.t.marks.label_padding;
    let limit = c.left + c.width - PAD;
    // The scale narrows only as far as a length past its bar's end and the
    // last tick's label need, as a ranked bar's does.
    let last_tick = if times {
        0.0
    } else {
        c.width_of(&tf.format(hi), ls) / 2.0
    };
    let right = rows
        .iter()
        .zip(&lengths)
        .fold(limit - last_tick, |right, (r, len)| {
            #[allow(clippy::cast_possible_truncation)] // A share of the scale, 0 to 1.
            let t = ((r.end - lo) / (hi - lo)) as f32;
            let room = limit - left - off - c.width_of(&length(*len), vs);
            if t > 0.0 {
                right.min(left + room / t)
            } else {
                right
            }
        });
    let right = right.max(left + 1.0);
    let x = Linear {
        d0: lo,
        d1: hi,
        r0: left,
        r1: right,
    };
    let inner = c.t.marks.band_padding_inner;
    let outer = c.t.marks.band_padding_outer;
    // Few rows fill the plot height, as a ranked bar's do; many keep a
    // readable step and the card grows.
    let span_of = |step: f32| step * (f(rows.len()) - inner + 2.0 * outer);
    let closest = c.t.marks.row_step;
    let step = c.row_step(
        closest.max(c.t.marks.plot_height / span_of(1.0)),
        span_of(1.0),
        closest,
    );
    // Room over the rows for today's name.
    let named_room = if today.is_some() {
        (ls.size + 2.0).ceil() + RULE_CLEAR
    } else {
        0.0
    };
    let top = c.top + PAD + named_room;
    let span = span_of(step);
    let band = Band::new(rows.len(), top, top + span, inner, outer);
    for i in 0..rows.len() {
        let cy = band.center(i);
        let grid = Shape::Line {
            points: vec![(left, cy), (limit, cy)],
            width: c.t.marks.grid_width,
        };
        c.items
            .push(Item::new(Part::Grid, grid, Emphasis::Grid, c.pal.grid));
    }
    let radius = c.t.marks.bar_radius;
    let track = (Emphasis::Track, c.pal.track);
    let muted = (Emphasis::Muted, c.pal.muted);
    let mut values = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let hl = c.is_highlight(&r.label);
        let (e, col) = c.mark_color(hl);
        let cy = band.center(i);
        c.text(
            Part::AxisLabel,
            labels[i].clone(),
            c.left + PAD + widest,
            cy + (MIDDLE * ls.size).round(),
            ls,
            Anchor::End,
            muted,
        );
        let thick = band.width * c.t.marks.bar_band;
        let (y0, y1) = (cy - thick / 2.0, cy + thick / 2.0);
        let x0 = x.map(r.start);
        let x1 = x.map(r.end).max(x0 + LEAST_BAR);
        let tip = tip(c, r, &length, times);
        // The share done is the mark, from the start; what is left of the
        // bar is a track behind it.
        let share = r.progress.or(tracked.then_some(0.0));
        let done = share.map_or(x1, |p| {
            #[allow(clippy::cast_possible_truncation)] // A share, 0 to 1.
            let p = p as f32;
            x0 + (x1 - x0) * p
        });
        if done < x1 {
            let corners = if done > x0 {
                Corners::Right
            } else {
                Corners::All
            };
            let rest = Shape::Rect {
                rect: Rect::from_ltrb(done, y0, x1, y1),
                radius,
                corners,
            };
            c.items.push(
                Item::new(Part::Guide, rest, track.0, track.1)
                    .datum(r.sent, tip.clone())
                    .grow(Grow::FromX(x0)),
            );
        }
        if done > x0 {
            let corners = if done < x1 {
                Corners::Left
            } else {
                Corners::All
            };
            let bar = Shape::Rect {
                rect: Rect::from_ltrb(x0, y0, done, y1),
                radius,
                corners,
            };
            c.items.push(
                Item::new(Part::Mark, bar, e, col)
                    .datum(r.sent, tip)
                    .highlighted(hl)
                    .grow(Grow::FromX(x0)),
            );
        } else {
            // A row with nothing done draws only its track, so an undrawn
            // target over the bar keeps its hover and its values line.
            let hit = Shape::Rect {
                rect: Rect::from_ltrb(x0, y0, x1, y1),
                radius: 0.0,
                corners: Corners::All,
            };
            c.items.push(
                Item::new(Part::Hit, hit, e, col)
                    .datum(r.sent, tip)
                    .highlighted(hl),
            );
        }
        let at = c.items.len();
        c.text(
            Part::Value,
            length(lengths[i]),
            x1 + off,
            cy + (MIDDLE * vs.size).round(),
            vs,
            Anchor::Start,
            c.row_value_color(hl),
        );
        c.items[at].grow = Grow::Fade;
        values.push(at);
    }
    let bottom = top + span;
    if let Some(t) = today {
        today_rule(c, x.map(t), (top, bottom), &values);
    }
    c.plot = Rect::from_ltrb(left, top, right, bottom);
    let tick_labels: Vec<(String, f32)> = match read.axis {
        Axis::Numbers => ticks(lo, hi, TIMELINE_TICKS)
            .into_iter()
            .map(|v| (tf.format(v), x.map(v)))
            .collect(),
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        // Seconds since 1970 between dates a card can draw.
        Axis::Times { clock } => {
            let fits = |labels: &[String]| {
                let w = labels.iter().map(|l| c.width_of(l, ls)).fold(0.0, f32::max);
                #[allow(clippy::cast_sign_loss)] // At least zero.
                let n = ((right - left + w) / (w + LABEL_GAP)).max(0.0) as usize;
                n
            };
            time_ticks(lo as i64, hi as i64, clock, MOST_TIME_TICKS, fits)
                .into_iter()
                .map(|(t, l)| (l, x.map(t as f64)))
                .collect()
        }
    };
    let below = c.bottom_labels(&tick_labels, bottom, Under::Values);
    let titled = c.axis_title((left, right), bottom + below);
    named_room + span + below + titled + 2.0 * PAD
}

/// The dashed rule at today's place `tx` from over the rows to under
/// them, broken where it would cross a length written beside a bar, and
/// named `today` over the rows.
fn today_rule(c: &mut Ctx, tx: f32, (top, bottom): (f32, f32), values: &[usize]) {
    let shade = (Emphasis::Neutral(0), c.pal.neutrals[0]);
    let ls = c.label_style();
    let mut gaps: Vec<(f32, f32)> = values
        .iter()
        .filter_map(|&k| c.text_box(&c.items[k]))
        .filter(|b| b.left - RULE_CLEAR <= tx && tx <= b.right + RULE_CLEAR)
        .map(|b| (b.top - RULE_CLEAR, b.bottom + RULE_CLEAR))
        .collect();
    gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut y0 = top - RULE_CLEAR;
    let mut runs = Vec::new();
    for (g0, g1) in gaps {
        if g0 > y0 {
            runs.push((y0, g0));
        }
        y0 = y0.max(g1);
    }
    if bottom > y0 {
        runs.push((y0, bottom));
    }
    for (a, b) in runs {
        let rule = Shape::Dashed {
            points: vec![(tx, a), (tx, b)],
            width: 1.0,
            dash: DASH,
            gap: DASH_GAP,
        };
        c.items
            .push(Item::new(Part::Guide, rule, shade.0, shade.1).grow(Grow::Fade));
    }
    let name = "today".to_string();
    let half = c.width_of(&name, ls) / 2.0;
    let nx = tx.clamp(c.left + half, c.left + c.width - half);
    let at = c.items.len();
    c.text(
        Part::AxisLabel,
        name,
        nx,
        top - RULE_CLEAR - 2.0 - (0.2 * ls.size).round(),
        ls,
        Anchor::Middle,
        shade,
    );
    c.items[at].grow = Grow::Fade;
}

/// The hover text for a row: its name, start, end, length and the share
/// done, each under its column's name; a date as a time axis writes it.
fn tip(c: &Ctx, r: &Row, length: &impl Fn(f64) -> String, times: bool) -> String {
    #[allow(clippy::cast_possible_truncation)] // Seconds since 1970 a card can draw.
    let at = |v: f64| {
        if times {
            written(v as i64)
        } else {
            let nf = NumberFormat::for_values(&[r.start, r.end]).with_unit(c.intent.unit);
            nf.format(v)
        }
    };
    let mut lines = vec![
        format!("{}: {}", c.column_name("x"), r.label),
        format!("{}: {}", c.column_name("start"), at(r.start)),
        format!("{}: {}", c.column_name("end"), at(r.end)),
        format!("Length: {}", length(r.end - r.start)),
    ];
    if let Some(p) = r.progress {
        lines.push(format!(
            "{}: {}",
            c.column_name("progress"),
            NumberFormat::for_values(&[p * 100.0])
                .with_unit(Some(tiles_intent::Unit::Percent))
                .format(p * 100.0)
        ));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::duration;

    #[test]
    fn a_length_of_time_reads_in_its_two_largest_units() {
        assert_eq!(duration(3.0 * 86_400.0), "3 days");
        assert_eq!(duration(86_400.0), "1 day");
        assert_eq!(duration(5400.0), "1h 30m");
        assert_eq!(duration(580.0), "9m 40s");
        assert_eq!(duration(45.0), "45s");
        assert_eq!(duration(86_400.0 + 3600.0), "1d 01h");
        assert_eq!(duration(0.0), "0s");
    }
}
