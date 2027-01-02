//! Intent to scene: the card's text, then the form's layout (ADR-002,
//! `docs/playbook.md`). Every position is in CSS pixels; the raster scales.
//!
//! Vega's conventions are kept where the prototype relied on them (5 px view
//! padding, band paddings, nice domains, text baseline offsets) so the
//! engine's card lands close to the approved HTML card.

mod bandline;
mod bands;
mod barline;
mod bars;
mod boxes;
mod bullet;
mod bump;
mod columns;
mod diverging;
mod donut;
mod dumbbell;
mod flow;
mod funnel;
mod grouped;
mod heatmap;
mod histogram;
mod kpi;
mod line;
mod multiples;
mod periods;
mod scatter;
mod shares;
mod slope;
mod stacked;
mod table;
mod timeline;
mod waterfall;

use std::collections::BTreeSet;
use std::sync::OnceLock;

use skia_safe::Rect;
use tiles_intent::{Intent, IntentError, Lead, Tone};

use crate::Options;
use crate::color::Rgba;
use crate::format::NumberFormat;
use crate::forms::{Form, Layout, RoleKind, Sort};
use crate::scale::{Linear, log_ticks, ticks};
use crate::scene::{Anchor, Corners, Emphasis, Fit, Grow, Item, Part, Scene, Shape};
use crate::text::{Fonts, Style, cut as cut_at, first_end, least_cut, starts_right_to_left, whole};
use crate::tokens::{Palette, Tokens};

use bandline::bandline;
use bands::bands;
use barline::barline;
use bars::{BarStyle, bars};
use boxes::boxes;
use bullet::bullet;
use bump::bump;
use columns::columns;
use diverging::diverging;
use donut::donut;
use dumbbell::dumbbell;
use flow::flow;
use funnel::funnel;
use grouped::grouped;
use heatmap::{heatmap, matrix};
use histogram::histogram;
use kpi::kpi;
use line::line;
use multiples::multiples;
use scatter::scatter;
use shares::shares;
use slope::slope;
use stacked::stacked;
pub(crate) use table::columns as table_columns;
use table::table;
use timeline::timeline;
use waterfall::waterfall;

/// Vega's view padding around the chart.
const PAD: f32 = 5.0;
/// A compact scorecard's sparkline height, the gap above it and the gap
/// under its header, in CSS pixels: with a one-line title and no subtitle,
/// 12 rows of 16 px cells.
const COMPACT_SPARK: f32 = 26.0;
const COMPACT_SPARK_GAP: f32 = 8.0;
const COMPACT_CHART_GAP: f32 = 6.0;
/// Vega's text baseline offsets, as a fraction of the font size; Vega
/// rounds each to whole pixels.
const TOP: f32 = 0.79;
const MIDDLE: f32 = 0.30;
/// Where Vega put x labels beyond the label padding: measured against the
/// prototype's card (tests/reference.rs).
const X_LABEL_NUDGE: f32 = 2.0;
/// The prototype's chart is an inline SVG, so the HTML card keeps a line's
/// descent under it; every card keeps the same room.
const INLINE_GAP: f32 = 4.0;
/// Most month labels a time axis writes.
const MAX_MONTH_TICKS: usize = 4;
/// Most categories a categorical form draws before it asks for fewer.
pub const MAX_CATEGORIES: usize = 60;
/// A note's second line sits this many font sizes under its first.
const NOTE_LEADING: f32 = 1.3;
/// How far a note's knockout reaches past each line's text box.
const KNOCKOUT_PAD: f32 = 2.0;
/// The gap between a value axis's tick labels and its title, and the
/// title's weight, as the gallery's axis titles set them.
const AXIS_TITLE_GAP: f32 = 4.0;
const AXIS_TITLE_WEIGHT: u16 = 500;
/// Widest a category or series label is set, as a share of the card's inner
/// width; a longer label is cut short with an ellipsis.
const LABEL_SHARE: f32 = 0.35;
/// A target rule's word when the intent sends no label, its stroke, its
/// dash and gap, and the space between the plot's end and its text
/// (ADR-165).
const TARGET_LABEL: &str = "Target";
const TARGET_WIDTH: f32 = 1.0;
const TARGET_DASH: f32 = 4.0;
const TARGET_DASH_GAP: f32 = 3.0;
const TARGET_GAP: f32 = 6.0;
/// The least gap between two labels side by side under the plot (ADR-051).
const LABEL_GAP: f32 = 8.0;
/// The fewest letters a middle category name cut with an ellipsis keeps;
/// a name its room would cut shorter is thinned whole instead (ADR-139).
const LEAST_CUT: usize = 4;
/// The shortest and the tallest plot a card asked for a height draws, as a
/// share of the plot it draws when no height is asked ([`Flex`]).
const SHORTEST: f32 = 0.5;
const TALLEST: f32 = 4.0;
/// How far under the height asked for a plot that is not a whole number of
/// pixels aims, so rounding never carries the card a pixel past it.
const FIT_SLACK: f32 = 0.25;
/// Two chart heights closer than this are one height.
const FIT_SAME: f32 = 0.01;
/// Most times a card is laid out again to meet an asked height: the plot's
/// surroundings can change with it (a tick more, a value's room above), so
/// the first answer can miss.
const FIT_PASSES: usize = 10;
/// The least room a round step of periods leaves between its ticks
/// (ADR-164): about five across a card, as a value axis spaces its own.
const POINT_TICK_GAP: f32 = 100.0;

#[allow(clippy::cast_precision_loss)] // Counts drawn on a card are small.
fn f(n: usize) -> f32 {
    n as f32
}

/// A period written `YYYY-MM`, as its year and month.
fn year_month(label: &str) -> Option<(u32, usize)> {
    let (y, m) = label.split_once('-')?;
    let ok = y.len() == 4 && m.len() == 2 && y.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit());
    let (y, m): (u32, usize) = (y.parse().ok()?, m.parse().ok()?);
    (ok && (1..=12).contains(&m)).then_some((y, m))
}

/// The month a bare month name stands for, 0 for January: `Jan` or
/// `January`, in any case.
fn month_name(label: &str) -> Option<usize> {
    const FULL: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    FULL.iter()
        .position(|m| label.eq_ignore_ascii_case(m) || label.eq_ignore_ascii_case(&m[..3]))
}

/// The letters `text` shows, leaving out ellipses and spaces: each
/// character as a reader sees it ([`crate::text::clusters`]), so a mark, a
/// joined emoji or a flag counts once.
fn letters(text: &str) -> usize {
    text.split(|c: char| c == '…' || c.is_whitespace())
        .map(crate::text::clusters)
        .sum()
}

/// Whether `label` writes a period, not a name: each of its words, split at
/// spaces, hyphens and slashes, a whole number, a month's name
/// ([`month_name`]), a quarter or half (`Q1`, `H2`), or a fiscal or
/// calendar year with or without its number (`FY`, `FY2021`, `CY26`), as
/// in `2019`, `Q1 2025`, `FY2021`, `2025-Q1` or `Jan 2026`.
fn written_period(label: &str) -> bool {
    let number = |w: &str| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit());
    let mut words = label
        .split(|c: char| c.is_whitespace() || c == '-' || c == '/')
        .filter(|w| !w.is_empty())
        .peekable();
    words.peek().is_some()
        && words.all(|w| {
            let w = w.to_ascii_uppercase();
            number(&w)
                || month_name(&w).is_some()
                || w.strip_prefix('Q')
                    .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4"))
                || w.strip_prefix('H').is_some_and(|n| matches!(n, "1" | "2"))
                || ["FY", "CY"]
                    .iter()
                    .filter_map(|p| w.strip_prefix(p))
                    .any(|n| n.is_empty() || number(n))
        })
}

/// Month words that are also common words: "may", "march" and "mar".
const COMMON_MONTH_WORDS: [&str; 3] = ["may", "march", "mar"];

/// The months a title names in words, such as June in "after the June
/// launch", read as [`period_named`] reads a month word: one of
/// [`COMMON_MONTH_WORDS`] names its month only where it is capitalized, and
/// as the title's first word not where the word after it shows the common
/// word ([`first_word_common`]), so neither "Teams may grow" nor "May we
/// keep the gains from June" names May.
fn title_months(title: &str) -> Vec<usize> {
    let opens_common = first_word_common(title);
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .enumerate()
        .filter(|(i, w)| {
            !COMMON_MONTH_WORDS.contains(&w.to_lowercase().as_str())
                || (w.starts_with(char::is_uppercase) && (*i > 0 || !opens_common))
        })
        .filter_map(|(_, w)| month_name(w))
        .collect()
}

/// Which of `months` (0 for January) a thinned month axis writes: every
/// month on one calendar step of 1, 2, 3, 6 or 12 months whose labels `fit`,
/// and no other, so the step reads even; a step that divides the year keeps
/// the same months in every year. Of the steps that fit, it takes the one
/// and its phase that keep the most `named` months, which come in order of
/// priority (highlighted months before title months, earlier before later),
/// the higher priority on a tie and then the shorter step; with none named
/// it lands on January. A named month off that step is left off the axis,
/// where a highlighted point still carries its own label. When no step fits,
/// it writes the first named month, or January, once a year.
fn month_keep(months: &[usize], named: &[usize], fit: impl Fn(&[bool]) -> bool) -> Vec<bool> {
    let mut ranked: Vec<usize> = Vec::new();
    for &m in named {
        if months.contains(&m) && !ranked.contains(&m) {
            ranked.push(m);
        }
    }
    let keep = |step: usize, phase: usize| -> Vec<bool> {
        months.iter().map(|m| m % step == phase).collect()
    };
    let kept = |step: usize, phase: usize| -> Vec<usize> {
        ranked
            .iter()
            .enumerate()
            .filter(|(_, m)| *m % step == phase)
            .map(|(i, _)| i)
            .collect()
    };
    [1, 2, 3, 6, 12]
        .into_iter()
        .flat_map(|step| {
            let mut phases: Vec<usize> = ranked.iter().map(|m| m % step).collect();
            phases.sort_unstable();
            phases.dedup();
            if phases.is_empty() {
                phases.push(0);
            }
            phases.into_iter().map(move |phase| (step, phase))
        })
        .filter(|&(step, phase)| fit(&keep(step, phase)))
        .min_by_key(|&(step, phase)| {
            let k = kept(step, phase);
            (std::cmp::Reverse(k.len()), k, step)
        })
        .map_or_else(
            || keep(12, ranked.first().map_or(0, |m| m % 12)),
            |(step, phase)| keep(step, phase),
        )
}

/// Periods written `YYYY-MM`, as a time axis writes them: `Jan 26`, or
/// with `year_once` where every period falls in one year that year only on
/// the first label, `Jan 26`, `Feb`, `Mar`, so a bar-line's twelve months
/// fit a narrow card (ADR-159). With `thin`, as on a point-based time axis,
/// thinned to a calendar-aligned step of 1, 2, 3, 6 or 12 months so at most
/// [`MAX_MONTH_TICKS`] show, as the gallery's month axes do, on the step
/// that keeps the most `named` months ([`month_keep`]); otherwise every
/// period keeps its label, one per band. `None` when any label is not such a
/// period.
fn month_ticks(
    labels: &[(String, f32)],
    thin: bool,
    year_once: bool,
    named: &[usize],
) -> Option<Vec<(String, f32)>> {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let parsed: Vec<(u32, usize, f32)> = labels
        .iter()
        .map(|(l, x)| year_month(l).map(|(y, m)| (y, m, *x)))
        .collect::<Option<_>>()?;
    if parsed.len() < 2 {
        return None;
    }
    let months: Vec<usize> = parsed.iter().map(|p| p.1 - 1).collect();
    let keep = if thin {
        month_keep(&months, named, |k| {
            k.iter().filter(|&&k| k).count() <= MAX_MONTH_TICKS
        })
    } else {
        vec![true; months.len()]
    };
    let one_year = year_once && parsed.iter().all(|p| p.0 == parsed[0].0);
    let mut out: Vec<(String, f32)> = parsed
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .enumerate()
        .map(|(i, ((y, m, x), _))| {
            let name = if one_year && i > 0 {
                NAMES[m - 1].to_string()
            } else {
                format!("{} {:02}", NAMES[m - 1], y % 100)
            };
            (name, *x)
        })
        .collect();
    if out.is_empty() {
        let (y, m, x) = parsed[0];
        out.push((format!("{} {:02}", NAMES[m - 1], y % 100), x));
    }
    Some(out)
}

/// Whether `text` holds a letter of a right-to-left script
/// ([`crate::text::right_to_left`]).
fn right_to_left(text: &str) -> bool {
    text.chars().any(crate::text::right_to_left)
}

/// The radius of a Vega circle of symbol `size` (its square's area), so a
/// gallery spec's sizes carry over as written.
fn symbol_radius(size: f32) -> f32 {
    size.sqrt() / 2.0
}

/// Lays out a validated intent as a scene.
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::similar_names
)] // A layout reads top to bottom as geometry: x, y, h are scales and sizes.
pub(crate) fn scene(
    tokens: &Tokens,
    fonts: &Fonts,
    form: &Form,
    intent: &Intent,
    opts: &Options,
    align: crate::Align,
    all: Option<&Intent>,
) -> Result<Scene, IntentError> {
    // A plot shortened for a pane's page (ADR-204): the same layout on a
    // shorter plot, so its ticks and marks are set for that height.
    if align.shorter > 0.0 {
        let shorter = align.shorter;
        let align = crate::Align {
            shorter: 0.0,
            ..align
        };
        if !form.has_plot() {
            return scene(tokens, fonts, form, intent, opts, align, all);
        }
        let mut shortened = tokens.clone();
        let whole = tokens.marks.plot_height;
        shortened.marks.plot_height = (whole - shorter).max(crate::MIN_PLOT.min(whole));
        return scene(&shortened, fonts, form, intent, opts, align, all);
    }
    let pal = tokens.palette(opts.theme);
    validate(form, intent, pal)?;
    // With no highlight sent, a grouped-bar or bar-line card's line or one
    // series the title names takes it, so the title's subject leads rather
    // than whichever series comes first. While a value is focused, the
    // series the title names still leads (ADR-078). A card with series
    // hidden reads its title as the card with them all does, focused or
    // not, and takes no highlight of its own that card did not take. A
    // card with them all that would be refused, as one focused past the
    // series its form tells apart, has no colours to keep.
    let all = all.filter(|a| validate(form, a, pal).is_ok());
    let all_read = all.and_then(|a| match &a.lead {
        Some(lead) => title_highlight(form, &without_focus(a, lead), pal).map(|h| Intent {
            lead: Some(Lead {
                highlight: vec![h],
                tone: lead.tone,
            }),
            ..a.clone()
        }),
        None => title_highlight(form, a, pal).map(|h| Intent {
            highlight: vec![h],
            ..a.clone()
        }),
    });
    let all = all_read.as_ref().or(all);
    let read;
    // The title's own highlight, unless a card with series hidden would
    // take one the card with them all did not.
    let named =
        |i: &Intent| title_highlight(form, i, pal).filter(|h| all.is_none_or(|a| a.leads(h)));
    let intent = match &intent.lead {
        Some(lead) => match named(&without_focus(intent, lead)) {
            Some(h) => {
                read = Intent {
                    lead: Some(Lead {
                        highlight: vec![h],
                        tone: lead.tone,
                    }),
                    ..intent.clone()
                };
                &read
            }
            None => intent,
        },
        None => match named(intent) {
            Some(h) => {
                read = Intent {
                    highlight: vec![h],
                    ..intent.clone()
                };
                validate(form, &read, pal)?;
                &read
            }
            None => intent,
        },
    };
    let note = match &intent.lead {
        Some(lead) if intent.note.is_some() => {
            let call = without_focus(intent, lead);
            let own = scene(tokens, fonts, form, &call, opts, align.clone(), all)?;
            Some(note_items(&own))
        }
        _ => None,
    };
    let t = tokens;
    let card_left = t.card.margin_x;
    let card_width = opts.width - 2.0 * t.card.margin_x;
    let inset = t.card.border + t.card.padding;
    let left = card_left + inset;
    let width = card_width - 2.0 * inset;
    let mut items = Vec::new();

    let title_style = Style {
        tracking_em: t.text.title_tracking_em,
        ..Style::new(t.text.title_size, t.text.title_weight)
    }
    .running_as(&intent.title);
    let mut y = t.card.margin_top + inset;
    let title = fonts.wrap_balanced(&intent.title, title_style, width);
    let title_pad = align.title_lines.saturating_sub(title.len());
    for line in title {
        let baseline = y + fonts.baseline_in_line(t.text.title_size, t.text.title_line);
        items.push(text_item(
            Part::Title,
            line,
            left,
            baseline,
            title_style,
            Anchor::Start,
            Emphasis::Ink,
            pal.ink,
        ));
        y += t.text.title_line;
    }
    #[allow(clippy::cast_precision_loss)] // A few lines.
    {
        y += t.text.title_line * title_pad as f32;
    }
    // A card among others has no default subtitle: the shared note is
    // written once, above or beside them, not in every card.
    let subtitle = match &intent.subtitle {
        // A subtitle that only repeats the title says nothing.
        Some(s) if s.trim().eq_ignore_ascii_case(intent.title.trim()) => String::new(),
        Some(s) => s.clone(),
        None if align.own => default_subtitle(form, intent),
        None if align.compact || align.among => String::new(),
        None => default_subtitle(form, intent),
    };
    let sub_style = Style::new(t.text.subtitle_size, 400).running_as(&subtitle);
    let sub_lines = fonts.wrap_balanced(&subtitle, sub_style, width);
    let sub_pad = align.subtitle_lines.saturating_sub(sub_lines.len());
    if !sub_lines.is_empty() || sub_pad > 0 {
        y += t.text.subtitle_gap;
    }
    #[allow(clippy::cast_precision_loss)] // A few lines.
    {
        y += t.text.subtitle_line * sub_pad as f32;
    }
    for line in sub_lines {
        let baseline = y + fonts.baseline_in_line(t.text.subtitle_size, t.text.subtitle_line);
        items.push(text_item(
            Part::Subtitle,
            line,
            left,
            baseline,
            sub_style,
            Anchor::Start,
            Emphasis::Muted,
            pal.muted,
        ));
        y += t.text.subtitle_line;
    }
    let top = y + if align.compact {
        COMPACT_CHART_GAP
    } else {
        t.text.chart_gap
    };
    let top = top + align.drop;

    let base = Ctx {
        t,
        pal,
        fonts,
        intent,
        all,
        form,
        left,
        width,
        top,
        items,
        plot: Rect::from_xywh(left, top, width, 0.0),
        y_axis: false,
        note,
        note_unplaced: false,
        unfit: None,
        compact: align.compact,
        ask: None,
        flex: None,
        under: align.under,
        reach: align.reach,
        bars: align.bars,
        own: align.own,
        hues: align.hues.clone(),
    };
    // Where the card's foot stands at the height asked for: whole pixels at
    // or under it, as a least height lands (below).
    let foot = align
        .height
        .map(|asked| (asked - t.card.margin_bottom).floor());
    // The foot the card landed on, where it was laid out to meet one.
    let mut landed = None;
    let (ctx, chart_height, fit) = if let Some(foot) = foot {
        let natural = lay(base.clone(), None, opts.width)?;
        let room = foot - inset - INLINE_GAP - top;
        let flex = natural.0.flex;
        let (ctx, chart_height, fit) = meet(flex, natural, room, |ask| {
            lay(base.clone(), ask, opts.width)
        })?;
        if fit == Fit::Met {
            landed = Some(foot);
        }
        (ctx, chart_height, Some(fit))
    } else if let Some(cell) = opts.cell_height.filter(|c| form.options.matrix && *c > 0.0) {
        let (ctx, chart_height, met) = fill_cells(&base, cell, align.min_height, opts.width)?;
        landed = met;
        (ctx, chart_height, None)
    } else {
        let (ctx, chart_height) = lay(base, None, opts.width)?;
        (ctx, chart_height, None)
    };

    let card_top = t.card.margin_top;
    // Whole CSS pixels, so the card's edge lands on a pixel at any scale.
    let mut card_bottom =
        landed.unwrap_or_else(|| (top + chart_height + INLINE_GAP + inset).ceil());
    let mut height = card_bottom + t.card.margin_bottom;
    if align.min_height > height {
        // Whole pixels at or under the height asked for, so snapping to
        // cells below lands on it.
        card_bottom = (align.min_height - t.card.margin_bottom).floor();
        height = card_bottom + t.card.margin_bottom;
    }
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        let snapped = (height / cell - 0.01).ceil() * cell;
        card_bottom += snapped - height;
        height = snapped;
    }
    Ok(Scene {
        form: form.name.clone(),
        theme: opts.theme,
        width: opts.width,
        height,
        card: Rect::from_ltrb(card_left, card_top, card_left + card_width, card_bottom),
        boxed: true,
        plot: ctx.plot,
        y_axis: ctx.y_axis,
        fit,
        items: ctx.items,
    })
}

/// A matrix's chart when nothing is asked of its height and its tile is
/// rounded up to whole `cell`s: its cells take what the tile grows by, so
/// the card fills its tile and still ends its margin under its last row of
/// cells, rather than over an empty band under the grid (ADR-166). A least
/// height that is only that rounding, as a re-layout of the same tile or a
/// row whose tallest card this is passes, draws the same card; a taller one
/// leaves the card its own, to fill as every form does. Returns the chart,
/// its height, and the foot the card landed on, if it did.
fn fill_cells<'a>(
    base: &Ctx<'a>,
    cell: f32,
    min_height: f32,
    card_width: f32,
) -> Result<(Ctx<'a>, f32, Option<f32>), IntentError> {
    let (t, top) = (base.t, base.top);
    let inset = t.card.border + t.card.padding;
    let natural = lay(base.clone(), None, card_width)?;
    let own = (top + natural.1 + INLINE_GAP + inset).ceil() + t.card.margin_bottom;
    let rounded = (own / cell - 0.01).ceil() * cell;
    if min_height > rounded + 0.5 {
        return Ok((natural.0, natural.1, None));
    }
    let foot = rounded - t.card.margin_bottom;
    let room = foot - inset - INLINE_GAP - top;
    let flex = natural.0.flex;
    let (ctx, chart, fit) = meet(flex, natural, room, |ask| {
        lay(base.clone(), ask, card_width)
    })?;
    if fit == Fit::Met {
        return Ok((ctx, chart, Some(foot)));
    }
    let (ctx, chart) = lay(base.clone(), None, card_width)?;
    Ok((ctx, chart, None))
}

/// The chart under the header `ctx` holds, laid out by its form: the
/// layout's context and the chart's height. `ask` is the plot height asked
/// of it, in the layout's own measure ([`Flex`]); `None` is its own.
fn lay(mut ctx: Ctx, ask: Option<f32>, card_width: f32) -> Result<(Ctx, f32), IntentError> {
    ctx.ask = ask;
    let chart_height = match ctx.form.layout {
        Layout::Columns => columns(&mut ctx),
        Layout::Bars => bars(&mut ctx, BarStyle::Bar),
        Layout::Lollipop => bars(&mut ctx, BarStyle::Lollipop),
        Layout::Dots => bars(&mut ctx, BarStyle::Dot),
        Layout::Line => line(&mut ctx),
        Layout::Kpi => kpi(&mut ctx),
        Layout::Grouped => grouped(&mut ctx),
        Layout::Stacked => stacked(&mut ctx),
        Layout::Shares => shares(&mut ctx),
        Layout::Slope => slope(&mut ctx),
        Layout::Dumbbell => dumbbell(&mut ctx),
        Layout::Bullet => bullet(&mut ctx),
        Layout::Waterfall => waterfall(&mut ctx),
        Layout::Scatter => scatter(&mut ctx),
        Layout::Histogram => histogram(&mut ctx),
        Layout::Boxes => boxes(&mut ctx),
        Layout::Bands => bands(&mut ctx),
        Layout::Funnel => funnel(&mut ctx),
        Layout::Diverging => diverging(&mut ctx),
        Layout::Bump => bump(&mut ctx),
        Layout::Multiples => multiples(&mut ctx),
        Layout::Heatmap if ctx.form.options.matrix => matrix(&mut ctx),
        Layout::Heatmap => heatmap(&mut ctx),
        Layout::BarLine => barline(&mut ctx),
        Layout::Donut => donut(&mut ctx),
        Layout::Timeline => timeline(&mut ctx),
        Layout::Table => table(&mut ctx),
        Layout::BandLine => bandline(&mut ctx),
        Layout::Flow => flow(&mut ctx),
    };
    if let Some(e) = ctx.unfit.take() {
        return Err(e);
    }
    if ctx.note_unplaced {
        return Err(IntentError::new(
            "note",
            format!("the note does not fit beside its mark on a {card_width} px card"),
            "shorten the note, or render the card wider",
        ));
    }
    Ok((ctx, chart_height))
}

/// The chart whose height comes nearest `room` from below, with how it met
/// it: `natural` is the chart at its own height. The plot is asked to grow
/// or shrink by what the chart is short or over, within the form's limits,
/// and laid out again while that misses, since a plot's surroundings can
/// change with its height. A height the form cannot draw at (a note that no
/// longer fits beside its mark) is passed over for the nearest it can.
/// `flex` is what the form says of its measure, and `lay_at` lays the card
/// out at a measure, or at its own with none.
fn meet<T>(
    flex: Option<Flex>,
    natural: (T, f32),
    room: f32,
    mut lay_at: impl FnMut(Option<f32>) -> Result<(T, f32), IntentError>,
) -> Result<(T, f32, Fit), IntentError> {
    // A chart lands on the height asked for when it is under it by less
    // than the pixel the card's foot is rounded up over.
    let lands = |chart: f32| (0.0..1.0).contains(&(room - chart));
    let Some(flex) = flex else {
        let fit = if lands(natural.1) {
            Fit::Met
        } else if natural.1 > room {
            Fit::Least
        } else {
            Fit::Most
        };
        return Ok((natural.0, natural.1, fit));
    };
    let mut at = flex.natural;
    // The tallest chart at or under the room, and the shortest over it,
    // each with the measure it was laid out at.
    let mut under: Option<(T, f32, f32)> = None;
    let mut over: Option<(T, f32, f32)> = None;
    // The nearest measures the form refused, under the tallest chart under
    // the room and over it.
    let mut refused_low: Option<f32> = None;
    let mut refused_high: Option<f32> = None;
    let mut last = Some(natural);
    let mut before = None;
    for _ in 0..FIT_PASSES {
        let mut next = if let Some((ctx, chart)) = last.take() {
            let gap = room - chart;
            let landed = lands(chart);
            if gap >= 0.0 {
                if under.as_ref().is_none_or(|(_, c, _)| chart > *c) {
                    under = Some((ctx, chart, at));
                }
            } else if over.as_ref().is_none_or(|(_, c, _)| chart < *c - FIT_SAME) {
                over = Some((ctx, chart, at));
            }
            if landed {
                break;
            }
            // What the last change of the measure added to the chart, where
            // a layout gives part of it to something else (a scorecard's
            // line drops as it grows); else what the layout said it adds.
            let per = before
                .map(|(was_at, was_chart): (f32, f32)| (chart - was_chart) / (at - was_at))
                .filter(|per| per.is_finite() && *per > 0.0)
                .unwrap_or(flex.per);
            before = Some((at, chart));
            let by = if flex.whole {
                (gap / per).floor()
            } else {
                (gap - FIT_SLACK) / per
            };
            (at + by).clamp(flex.least, flex.most)
        } else {
            // Refused over the tallest chart under the room, the answer
            // lies between the two; refused with none under it, between
            // this measure and the shortest chart over it. Either way the
            // span is halved below.
            if under.as_ref().is_some_and(|(_, _, low)| at > *low) {
                refused_high = Some(at);
            } else {
                refused_low = Some(at);
            }
            at
        };
        // Between a chart under the room, or a refused measure, and one
        // over it the answer lies between their measures: a step that
        // leaves that span, as one does where the surroundings jump,
        // halves it instead.
        let low = under
            .as_ref()
            .map(|u| u.2)
            .into_iter()
            .chain(refused_low)
            .reduce(f32::max);
        let high = over
            .as_ref()
            .map(|o| o.2)
            .into_iter()
            .chain(refused_high)
            .reduce(f32::min);
        if let (Some(low), Some(high)) = (low, high)
            && !(next > low && next < high)
        {
            let mid = f32::midpoint(low, high);
            next = if flex.whole { mid.floor() } else { mid };
            if !(next > low && next < high) {
                break;
            }
        }
        if next.to_bits() == at.to_bits() {
            break;
        }
        at = next;
        last = lay_at(Some(at)).ok();
    }
    let Some((ctx, chart, at)) = under else {
        // Every chart was over the room. The natural one is always under
        // it or over it, so there is one to settle on.
        let shortest = if let Some(shortest) = over {
            shortest
        } else {
            let (ctx, chart) = lay_at(None)?;
            (ctx, chart, flex.natural)
        };
        let (ctx, chart) = settle(&flex, shortest, &mut lay_at);
        return Ok((ctx, chart, Fit::Least));
    };
    // A plot that stopped short of the room at its limit, or under a
    // measure the form refuses, is the tallest it draws. One that stopped
    // short between two charts that step over the room still gives a card
    // of the height asked for, with the rest left empty under the chart.
    let stopped = refused_high.is_some_and(|h| over.as_ref().is_none_or(|(_, _, o)| h < *o));
    let fit = if !lands(chart) && (at >= flex.most || stopped) {
        Fit::Most
    } else {
        Fit::Met
    };
    Ok((ctx, chart, fit))
}

/// The shortest chart a form draws, at the largest measure that draws it:
/// `shortest` is the chart at the least measure tried. Where a plot stops
/// shrinking before its measure does (the names that hold a flow's nodes
/// apart), what is on the card is then no smaller than it has to be, and
/// every height under the form's least draws the same card.
fn settle<T>(
    flex: &Flex,
    shortest: (T, f32, f32),
    lay_at: &mut impl FnMut(Option<f32>) -> Result<(T, f32), IntentError>,
) -> (T, f32) {
    let (mut ctx, chart, mut low) = shortest;
    let mut high = flex.natural;
    for _ in 0..FIT_PASSES {
        let mid = f32::midpoint(low, high);
        let mid = if flex.whole { mid.floor() } else { mid };
        if !(mid > low && mid < high) || high - low < FIT_SAME {
            break;
        }
        match lay_at(Some(mid)) {
            Ok((next, c)) if c <= chart + FIT_SAME => {
                ctx = next;
                low = mid;
            }
            _ => high = mid,
        }
    }
    (ctx, chart)
}

/// The intent as the call sent it, with no value focused.
fn without_focus(intent: &Intent, lead: &Lead) -> Intent {
    let mut call = intent.clone();
    call.highlight.clone_from(&lead.highlight);
    call.claim.tone = lead.tone;
    call.lead = None;
    call
}

/// The note on `card`: a knockout for each of its lines, then the lines.
fn note_items(card: &Scene) -> Vec<Item> {
    let lines = card.part(Part::Knockout).count();
    card.items
        .iter()
        .skip_while(|i| i.part != Part::Knockout)
        .take(2 * lines)
        .cloned()
        .collect()
}

/// A dashboard heading's title size in CSS pixels, one step above the cards
/// it names: the house type, the maintainer's pick A (ADR-117).
const HEADING_SIZE: f32 = 16.0;
/// A dashboard heading's line height in CSS pixels (ADR-117): the one
/// source for the heading's lines, the pane's focus chip included.
pub(crate) const HEADING_LINE: f32 = 20.0;
/// A dashboard heading's weight: the bundled static Inter Medium (ADR-117).
const HEADING_WEIGHT: u16 = 500;
/// A dashboard heading's tracking in em, a hair tight at its size (ADR-117).
const HEADING_TRACKING_EM: f32 = -0.01;

/// The style of a dashboard heading's title (ADR-117).
fn heading_style() -> Style {
    Style {
        tracking_em: HEADING_TRACKING_EM,
        ..Style::new(HEADING_SIZE, HEADING_WEIGHT)
    }
}

/// The share of its sizes a dashboard heading keeps, in hundredths: its
/// text's (letters, lines and gaps) and its bar's (the margins and padding
/// above and below its text). A short heading keeps less ([`short_heading`]).
#[derive(Clone, Copy)]
struct Keep {
    text: u8,
    bar: u8,
}

/// A heading as ADR-086 draws it.
const WHOLE: Keep = Keep {
    text: 100,
    bar: 100,
};

/// The least a short heading keeps (ADR-138): a fifth of its margins and
/// padding, so its bar still stands clear of its text and of the cards, and
/// three fifths of its letters' size, below which they no longer read
/// well. A dashboard that needs less goes without its heading.
const LEAST: Keep = Keep { text: 60, bar: 20 };
/// Space under the pane heading's last line, above the first row's own
/// margin.
pub(crate) const HEADING_GAP: f32 = 4.0;

/// Space above and below a dashboard heading's text, inside its bar.
const HEADING_PAD: f32 = 10.0;
/// Least space between a heading's title and a note on the same line.
const HEADING_CLEAR: f32 = 24.0;

/// Lays out a dashboard's heading: a slim bar on the cards' own surface, so
/// it reads on any terminal background (ADR-086), its title on the cards'
/// title edge and the shared note at the right of the same baseline. Where
/// the two do not fit one line, the title wraps and the note goes under it.
/// `keep` is the share of its sizes it keeps ([`WHOLE`] but where it is
/// short).
fn heading(
    tokens: &Tokens,
    fonts: &Fonts,
    title: &str,
    note: Option<&str>,
    keep: Keep,
    opts: &Options,
) -> Scene {
    let t = tokens;
    let pal = t.palette(opts.theme);
    let inset = t.card.border + t.card.padding;
    let left = t.card.margin_x + inset;
    let right = opts.width - left;
    let width = right - left;
    let (text, bar) = (f32::from(keep.text) / 100.0, f32::from(keep.bar) / 100.0);
    let size = HEADING_SIZE * text;
    let line = HEADING_LINE * text;
    let title_style = Style {
        size,
        ..heading_style()
    }
    .running_as(title);
    let note_style = Style::new(t.text.subtitle_size * text, 400).running_as(note.unwrap_or(""));
    let (note_line, note_gap) = (t.text.subtitle_line * text, t.text.subtitle_gap * text);
    let titles = fonts.wrap_balanced(title, title_style, width);
    let notes = note.map_or_else(Vec::new, |n| fonts.wrap_balanced(n, note_style, width));
    let inline = match (titles.as_slice(), notes.as_slice()) {
        ([title], [note]) => {
            fonts.width(title, title_style) + HEADING_CLEAR + fonts.width(note, note_style) <= width
        }
        _ => false,
    };
    #[allow(clippy::cast_precision_loss)] // A handful of lines.
    let (title_height, note_height) = (titles.len() as f32 * line, notes.len() as f32 * note_line);
    let text_height = if inline || notes.is_empty() {
        title_height
    } else {
        title_height + note_gap + note_height
    };

    // Whole CSS pixels, so the bar's edge lands on a pixel at any scale.
    let top = (t.card.margin_top * bar).floor();
    let mut bottom = (top + text_height + 2.0 * (HEADING_PAD * bar + t.card.border)).ceil();
    let mut height = bottom + (t.card.margin_bottom * bar).floor();
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        let snapped = (height / cell - 0.01).ceil() * cell;
        bottom += snapped - height;
        height = snapped;
    }

    let mut items = Vec::new();
    // Centred, since snapping to whole cells makes the bar taller.
    let mut y = (f32::midpoint(top, bottom) - text_height / 2.0).floor();
    let mut baseline = y;
    for text in titles {
        baseline = y + fonts.baseline_in_line(size, line);
        items.push(text_item(
            Part::Title,
            text,
            left,
            baseline,
            title_style,
            Anchor::Start,
            Emphasis::Ink,
            pal.ink,
        ));
        y += line;
    }
    y += note_gap;
    for text in notes {
        let (x, at, anchor) = if inline {
            (right, baseline, Anchor::End)
        } else {
            let at = y + fonts.baseline_in_line(note_style.size, note_line);
            (left, at, Anchor::Start)
        };
        items.push(text_item(
            Part::Subtitle,
            text,
            x,
            at,
            note_style,
            anchor,
            Emphasis::Muted,
            pal.muted,
        ));
        y += note_line;
    }
    Scene {
        form: "heading".into(),
        theme: opts.theme,
        width: opts.width,
        height,
        card: Rect::from_ltrb(t.card.margin_x, top, opts.width - t.card.margin_x, bottom),
        boxed: true,
        plot: Rect::from_xywh(left, bottom, width, 0.0),
        y_axis: false,
        fit: None,
        items,
    }
}

/// A dashboard's heading with `give` CSS pixels of its height given back,
/// for a dashboard its bar would take over the rows a picture may cover
/// (ADR-138). Its margins and padding narrow first, and its text is drawn
/// smaller only where they cannot give enough: the largest text, then the
/// widest bar, that fits. Where nothing fits it is the least it can be,
/// [`LEAST`]. With nothing to give it is [`heading`]'s, pixel for pixel.
pub(crate) fn short_heading(
    tokens: &Tokens,
    fonts: &Fonts,
    title: &str,
    note: Option<&str>,
    give: f32,
    opts: &Options,
) -> Scene {
    let short = |keep| heading(tokens, fonts, title, note, keep, opts);
    let whole = short(WHOLE);
    if give <= 0.0 {
        return whole;
    }
    let most = whole.height - give;
    let fit = |text: u8, bar: u8| {
        let scene = short(Keep { text, bar });
        (scene.height < most + 0.5).then_some(scene)
    };
    let shares = |least: u8| (least..=100).rev().step_by(2);
    shares(LEAST.text)
        .find(|text| fit(*text, LEAST.bar).is_some())
        .and_then(|text| shares(LEAST.bar).find_map(|bar| fit(text, bar)))
        .unwrap_or_else(|| short(LEAST))
}

/// Where the interactive pane's heading puts its lines ([`heading_in`]).
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeadingRoom {
    /// CSS pixels the title wraps at.
    pub title_width: f32,
    /// CSS pixels the heading keeps under the title's last line at the
    /// least, whatever its note takes: the room of a chip that stands
    /// there, none where the chip stands beside the title.
    pub foot: f32,
    /// Whether the note is drawn; a chip under the title stands in its
    /// place.
    pub note: bool,
}

/// CSS pixels the pane's heading leaves empty above its title: one row of
/// the pane's cells, so the title stands clear of the window's edge
/// (ADR-204), or the card's top margin where that is more or no cell is
/// given.
pub(crate) fn heading_air(tokens: &Tokens, opts: &Options) -> f32 {
    opts.cell_height
        .filter(|c| *c > 0.0)
        .map_or(tokens.card.margin_top, |c| c.max(tokens.card.margin_top))
}

/// The interactive pane's heading, text with no box on the page colour the
/// pane fills its window with (ADR-070, ADR-204): a row of air
/// ([`heading_air`]), the title in the theme's ink wrapped at
/// `room.title_width` CSS pixels, and the note directly under it at the
/// full width. Its height is the same whether the note is drawn or not,
/// and never less than `room.foot` under the title.
pub(crate) fn heading_in(
    tokens: &Tokens,
    fonts: &Fonts,
    title: &str,
    note: Option<&str>,
    room: HeadingRoom,
    opts: &Options,
) -> Scene {
    let t = tokens;
    let pal = t.palette(opts.theme);
    let left = t.card.margin_x + t.card.border;
    let width = opts.width - 2.0 * left;
    let size = HEADING_SIZE;
    let line = HEADING_LINE;
    let title_style = heading_style().running_as(title);
    let mut items = Vec::new();
    let top = heading_air(tokens, opts);
    let mut y = top;
    for text in fonts.wrap_balanced(title, title_style, room.title_width) {
        let baseline = y + fonts.baseline_in_line(size, line);
        items.push(text_item(
            Part::Title,
            text,
            left,
            baseline,
            title_style,
            Anchor::Start,
            Emphasis::Ink,
            pal.ink,
        ));
        y += line;
    }
    let under_title = y;
    let note_style = Style::new(t.text.subtitle_size, 400).running_as(note.unwrap_or(""));
    let note_lines = note.map_or_else(Vec::new, |n| fonts.wrap_balanced(n, note_style, width));
    if !note_lines.is_empty() {
        y += t.text.subtitle_gap;
    }
    for text in note_lines {
        let baseline = y + fonts.baseline_in_line(t.text.subtitle_size, t.text.subtitle_line);
        if room.note {
            items.push(text_item(
                Part::Subtitle,
                text,
                left,
                baseline,
                note_style,
                Anchor::Start,
                Emphasis::Muted,
                pal.muted,
            ));
        }
        y += t.text.subtitle_line;
    }
    let y = y.max(under_title + room.foot);
    let mut height = (y + HEADING_GAP).ceil();
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        height = (height / cell - 0.01).ceil() * cell;
    }
    Scene {
        form: "heading".into(),
        theme: opts.theme,
        width: opts.width,
        height,
        card: Rect::from_xywh(left, top, width, y - top),
        boxed: false,
        plot: Rect::from_xywh(left, y, width, 0.0),
        y_axis: false,
        fit: None,
        items,
    }
}

/// The pane's title kept at the top of its window once the page has left
/// its top (ADR-204): the title alone on one line, in the heading's own
/// type and ink and at its left edge, cut with an ellipsis where it is
/// longer than the width, on whole cells, its line in the middle of them.
pub(crate) fn heading_kept(tokens: &Tokens, fonts: &Fonts, title: &str, opts: &Options) -> Scene {
    let pal = tokens.palette(opts.theme);
    let left = tokens.card.margin_x + tokens.card.border;
    let width = opts.width - 2.0 * left;
    let style = heading_style().running_as(title);
    let first = fonts
        .wrap_balanced(title, style, f32::MAX)
        .into_iter()
        .next()
        .unwrap_or_default();
    let text = crate::pane::fit(fonts, &first, style, width);
    let mut height = HEADING_LINE;
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        height = (height / cell - 0.01).ceil() * cell;
    }
    // The line stands in the middle of its cells, on a whole pixel.
    let top = ((height - HEADING_LINE) / 2.0).floor().max(0.0);
    let baseline = top + fonts.baseline_in_line(HEADING_SIZE, HEADING_LINE);
    Scene {
        form: "heading".into(),
        theme: opts.theme,
        width: opts.width,
        height,
        card: Rect::from_xywh(left, top, width, HEADING_LINE),
        boxed: false,
        plot: Rect::from_xywh(left, top + HEADING_LINE, width, 0.0),
        y_axis: false,
        fit: None,
        items: vec![text_item(
            Part::Title,
            text,
            left,
            baseline,
            style,
            Anchor::Start,
            Emphasis::Ink,
            pal.ink,
        )],
    }
}

/// The column `role` reads without its blank characters, which draw as a
/// box (ADR-085); empty when nothing of its name can be seen, and `None`
/// when the intent has no such role.
fn shown_column(intent: &Intent, role: &str) -> Option<String> {
    let name = intent.fields.get(role)?;
    Some(tiles_intent::text::drawable(name))
}

/// Joined drawable names of `intent.y_measures`, or empty when any measure
/// name shows nothing.
fn shown_measures(intent: &Intent) -> String {
    let names: Vec<String> = intent
        .y_measures
        .iter()
        .map(|m| tiles_intent::text::drawable(m))
        .collect();
    if names.iter().any(String::is_empty) {
        return String::new();
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A flow's line under the title: its count by stage where its columns are
/// named `from` and `to`, which a flow already says, else its columns.
fn flow_subtitle(y: &str, x: &str, to: &str) -> String {
    if x.eq_ignore_ascii_case("from") && to.eq_ignore_ascii_case("to") {
        format!("{y} by stage")
    } else {
        format!("{y} from {x} to {to}")
    }
}

/// The line under the title of a card that was given none: its columns'
/// names. Empty when one of them shows nothing, since the rest is no
/// sentence without it.
fn default_subtitle(form: &Form, intent: &Intent) -> String {
    let blank = std::cell::Cell::new(false);
    let col = |role: &str| {
        let name = if role == "y" && !intent.y_measures.is_empty() {
            Some(shown_measures(intent))
        } else {
            shown_column(intent, role)
        };
        blank.set(blank.get() || name.as_ref().is_some_and(String::is_empty));
        name
    };
    let wide = !intent.y_measures.is_empty();
    let line = match form.layout {
        Layout::Dumbbell => format!(
            "{} and {} by {}",
            col("lo").unwrap_or_default(),
            col("hi").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Scatter => format!(
            "{} against {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Histogram => match col("y") {
            Some(y) => format!("{y} by {}", col("x").unwrap_or_default()),
            None => format!("Count by {}", col("x").unwrap_or_default()),
        },
        Layout::Bands => format!(
            "{} to {} by {}",
            col("lo").unwrap_or_default(),
            col("hi").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Timeline => format!(
            "{} to {} by {}",
            col("start").unwrap_or_default(),
            col("end").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Bump if wide => format!(
            "Rank of {} by {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Bump => format!(
            "Rank of each {} by {}, per {}",
            col("series").unwrap_or_default(),
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Multiples if wide => format!(
            "{} by {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default()
        ),
        Layout::Multiples => format!(
            "{} by {}, one panel per {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default(),
            col("series").unwrap_or_default()
        ),
        Layout::Flow => flow_subtitle(
            &col("y").unwrap_or_default(),
            &col("x").unwrap_or_default(),
            &col("to").unwrap_or_default(),
        ),
        Layout::Heatmap => format!(
            "{} by {} and {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default(),
            col("row").unwrap_or_default()
        ),
        Layout::BarLine if wide => format!(
            "{} by {}, with {}",
            col("y").unwrap_or_default(),
            col("x").unwrap_or_default(),
            col("line").unwrap_or_default()
        ),
        Layout::BarLine => match col("series") {
            Some(series) => format!(
                "{} by {} and {series}, with {}",
                col("y").unwrap_or_default(),
                col("x").unwrap_or_default(),
                col("line").unwrap_or_default()
            ),
            None => format!(
                "{} and {} by {}",
                col("y").unwrap_or_default(),
                col("line").unwrap_or_default(),
                col("x").unwrap_or_default()
            ),
        },
        _ => match (col("y"), col("x")) {
            (Some(y), Some(x)) => format!("{y} by {x}"),
            (Some(y), None) => y,
            _ => String::new(),
        },
    };
    if blank.get() { String::new() } else { line }
}

/// Checks the intent's fields against the form's roles, its highlight
/// against the columns the form colours by, and its series against the
/// colours `pal` holds for them.
#[allow(clippy::too_many_lines)] // One rule after another, each with its own one-line refusal.
pub(crate) fn validate(form: &Form, intent: &Intent, pal: &Palette) -> Result<(), IntentError> {
    if !intent.y_measures.is_empty() && !form.roles.iter().any(|r| r.name == "series") {
        return Err(IntentError::new(
            "fields.y",
            format!(
                "form {} takes one y column, not a list of {}",
                form.name,
                intent.y_measures.len()
            ),
            "name one column in fields.y, or use a multi-series form such as bar-line or \
             grouped-bar",
        ));
    }
    for key in intent.fields.keys() {
        if !form.roles.iter().any(|r| r.name == *key) {
            let names: Vec<&str> = form.roles.iter().map(|r| r.name.as_str()).collect();
            return Err(IntentError::new(
                format!("fields.{key}"),
                format!("form {} has no role {key}", form.name),
                format!("use the roles {}", names.join(", ")),
            ));
        }
    }
    for role in &form.roles {
        let Some(c) = intent.column(&role.name) else {
            if role.required {
                return Err(IntentError::new(
                    "fields",
                    format!("form {} needs role {} ({})", form.name, role.name, role.doc),
                    format!("add \"{}\": \"<column>\" to fields", role.name),
                ));
            }
            continue;
        };
        if role.kind == RoleKind::Number {
            if let Some(r) = intent
                .table
                .rows
                .iter()
                .position(|row| matches!(row[c], tiles_intent::Cell::Text(_)))
            {
                let (key, name) = intent.sent_column(&role.name, r, c);
                return Err(IntentError::new(
                    key,
                    format!("column \"{name}\" holds text in row {}", intent.sent_row(r)),
                    "send each value as a plain number, with no separators, symbols or units, \
                     or name a column of numbers",
                ));
            }
            if intent
                .table
                .rows
                .iter()
                .all(|row| row[c].number().is_none())
            {
                let names = if role.name == "y" && !intent.y_measures.is_empty() {
                    intent.y_measures.clone()
                } else {
                    vec![intent.table.columns[c].clone()]
                };
                let (noun, verb) = if names.len() == 1 {
                    ("column", "has")
                } else {
                    ("columns", "have")
                };
                return Err(IntentError::new(
                    format!("fields.{}", role.name),
                    format!("{noun} \"{}\" {verb} no numbers", names.join("\", \"")),
                    "name a column of numbers",
                ));
            }
        }
    }
    let filled = |roles: &[&str]| match roles
        .iter()
        .map(|r| intent.column(r))
        .collect::<Option<Vec<_>>>()
    {
        Some(cols) => intent
            .table
            .rows
            .iter()
            .any(|r| cols.iter().all(|&c| r[c].number().is_some())),
        None => true,
    };
    match form.layout {
        Layout::Scatter if !filled(&["x", "y"]) => {
            return Err(IntentError::new(
                "data.rows",
                "no row holds both an x and a y number",
                "fill both columns in at least one row",
            ));
        }
        Layout::Scatter if !filled(&["x", "y", "size"]) => {
            return Err(IntentError::new(
                "data.rows",
                "no row holds an x, a y and a size number",
                "send at least one row with all three, or drop fields.size",
            ));
        }
        Layout::Dumbbell if !filled(&["lo", "hi"]) => {
            return Err(IntentError::new(
                "data.rows",
                "no row holds both a lo and a hi number",
                "fill both columns in at least one row",
            ));
        }
        Layout::Slope => slope_pairs(intent)?,
        Layout::Bump | Layout::Multiples => periods(form, intent)?,
        Layout::Bands => band_rows(intent)?,
        Layout::Histogram => histogram::check(intent)?,
        Layout::BarLine => line_rows(intent)?,
        Layout::Waterfall => waterfall::check(intent)?,
        Layout::Donut => donut::check(form, intent, pal)?,
        Layout::Timeline => timeline::check(intent)?,
        Layout::Table => table::check(intent)?,
        Layout::BandLine => bandline::check(intent)?,
        Layout::Flow => flow::check(intent)?,
        _ => {}
    }
    for key in intent.lists.keys() {
        if !form.roles.iter().any(|r| r.name == *key) {
            let names: Vec<&str> = form.roles.iter().map(|r| r.name.as_str()).collect();
            return Err(IntentError::new(
                format!("fields.{key}"),
                format!("form {} has no role {key}", form.name),
                format!("use the roles {}", names.join(", ")),
            ));
        }
    }
    if intent.note.is_some() && !takes_note(form.layout) {
        return Err(IntentError::new(
            "note",
            format!("form {} does not draw a note", form.name),
            format!("drop note, or use {}", note_forms()),
        ));
    }
    if intent.axis.is_some() && !takes_axis(form.layout) {
        return Err(IntentError::new(
            "axis",
            format!("form {} draws no value axis along the bottom", form.name),
            "drop axis and name the unit in the subtitle",
        ));
    }
    if intent.line_unit.is_some() && !takes_line_unit(form) {
        return Err(IntentError::new(
            "line_unit",
            format!("form {} draws no line on a scale of its own", form.name),
            format!(
                "drop line_unit and give the measure's unit in unit, or use {}",
                line_unit_forms()
            ),
        ));
    }
    if intent.scale.is_some() {
        log_rows(form, intent)?;
        // A rule at zero or below has no place on a log scale (ADR-165).
        if let Some(t) = intent.target.as_ref().filter(|t| t.value <= 0.0) {
            return Err(IntentError::new(
                "target",
                format!("{} is not above zero, which a log scale needs", t.value),
                "send a target above zero, or drop scale",
            ));
        }
    }
    if intent.target.is_some() && !takes_target(form.layout) {
        return Err(IntentError::new(
            "target",
            format!("form {} draws no target rule", form.name),
            format!("drop target, or use {}", target_forms()),
        ));
    }
    if intent.step && !takes_step(form.layout) {
        return Err(IntentError::new(
            "step",
            format!("form {} draws no line to step", form.name),
            format!("drop step, or use {}", step_forms()),
        ));
    }
    if intent.today.is_some() && !takes_today(form.layout) {
        return Err(IntentError::new(
            "today",
            format!("form {} draws no today rule", form.name),
            format!("drop today, or use {}", today_forms()),
        ));
    }
    if intent.total.is_some() && !takes_total(form.layout) {
        return Err(IntentError::new(
            "total",
            format!("form {} draws no closing total", form.name),
            format!("drop total, or use {}", total_forms()),
        ));
    }
    if intent.quadrants.is_some() && !takes_quadrants(form.layout) {
        return Err(IntentError::new(
            "quadrants",
            format!("form {} draws no quadrants", form.name),
            format!("drop quadrants, or use {}", quadrants_forms()),
        ));
    }
    // A big number has one value and no category to colour: a highlight
    // there (often the headline the title names) is ignored, not refused.
    if !intent.highlight.is_empty() && form.takes_highlight() {
        let cols = form.highlight_columns(intent);
        if cols.is_empty() {
            return Err(IntentError::new(
                "highlight",
                format!("form {} has no category to highlight", form.name),
                if form.layout.highlight_roles().is_empty() {
                    "drop highlight"
                } else {
                    "name a label column in fields, or drop highlight"
                },
            ));
        }
        if names_line(form, intent) {
            let mut values = intent.clone();
            values
                .highlight
                .retain(|h| intent.fields.get("line") != Some(h));
            values.require_category_values(&cols)?;
        } else {
            intent.require_category_values(&cols)?;
        }
    }
    if matches!(
        form.layout,
        Layout::Columns
            | Layout::Bars
            | Layout::Lollipop
            | Layout::Dots
            | Layout::Grouped
            | Layout::Stacked
            | Layout::Shares
            | Layout::Bullet
            | Layout::Waterfall
            | Layout::Dumbbell
            | Layout::Boxes
            | Layout::Bands
            | Layout::Funnel
            | Layout::Diverging
            | Layout::Heatmap
            | Layout::BarLine
            | Layout::Timeline
    ) && let Some(x) = intent.column("x")
    {
        let mut seen: Vec<String> = Vec::new();
        for row in &intent.table.rows {
            let l = row[x].label();
            if !seen.contains(&l) {
                seen.push(l);
            }
        }
        if seen.len() > MAX_CATEGORIES {
            return Err(IntentError::new(
                "data.rows",
                format!(
                    "{} categories is more than form {} can label ({MAX_CATEGORIES})",
                    seen.len(),
                    form.name
                ),
                "aggregate to fewer categories or use a line",
            ));
        }
    }
    if let Some(sc) = intent.column("series") {
        let seen = series_labels(form, intent, sc);
        let named: Vec<bool> = seen.iter().map(|s| intent.highlight.contains(s)).collect();
        // Small multiples part their series by panel, not by colour.
        let told_apart = if form.layout == Layout::Multiples {
            multiples::check(&seen)
        } else {
            let filled = matches!(
                form.layout,
                Layout::Grouped | Layout::Stacked | Layout::Shares | Layout::BarLine
            );
            distinct_series_colours(form, &named, filled, pal, intent.claim.tone)
        };
        if let Err(e) = told_apart {
            let listed = !intent.y_measures.is_empty() && e.key == "fields.series";
            return Err(if listed {
                too_many_measures(form, intent.y_measures.len(), pal)
            } else {
                e
            });
        }
    }
    if let Some(row) = intent
        .column("row")
        .filter(|_| form.layout == Layout::Heatmap)
    {
        heatmap::check(intent, row, &form.name)?;
    }
    if form.layout == Layout::Scatter
        && let Some(c) = intent.column("size")
        && let Some(r) = intent
            .table
            .rows
            .iter()
            .position(|r| r[c].number().is_some_and(|v| v < 0.0))
    {
        return Err(IntentError::new(
            "fields.size",
            format!(
                "column \"{}\" holds a size below zero in row {r}",
                intent.table.columns[c]
            ),
            "send sizes of zero or more, since a size is drawn as an area, or drop fields.size",
        ));
    }
    if matches!(
        form.layout,
        Layout::Stacked | Layout::Shares | Layout::Funnel
    ) && let Some(y) = intent.column("y")
        && intent
            .table
            .rows
            .iter()
            .any(|r| r[y].number().is_some_and(|v| v < 0.0))
    {
        return Err(IntentError::new(
            "data.rows",
            format!("{} needs values of zero or more", form.name),
            if form.layout == Layout::Funnel {
                "send how many reached each step, a count of zero or more"
            } else {
                "use grouped-bar for signed values"
            },
        ));
    }
    Ok(())
}

/// Whether a layout draws a note beside a highlighted mark.
fn takes_note(layout: Layout) -> bool {
    matches!(
        layout,
        Layout::Columns
            | Layout::Bars
            | Layout::Lollipop
            | Layout::Dots
            | Layout::Line
            | Layout::Dumbbell
    )
}

/// The forms that draw a note, by [`takes_note`]: "column, bar, line, area,
/// area-labelled, multi-line, lollipop, dot-plot or dumbbell".
fn note_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_note(f.layout))
}

/// The forms `takes` accepts, in the order the build lists them and written
/// as a refusal names them: "a, b or c". Built once into `names`, so a form
/// added later is named with no edit to the refusal.
fn forms_that(names: &'static OnceLock<String>, takes: fn(&Form) -> bool) -> &'static str {
    names.get_or_init(|| {
        let names: Vec<String> = crate::forms::load(crate::dev_dir().as_deref())
            .unwrap_or_default()
            .into_iter()
            .filter(takes)
            .map(|f| f.name)
            .collect();
        match names.split_last() {
            Some((last, [])) => last.clone(),
            Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
            None => String::new(),
        }
    })
}

/// Whether a layout draws a value axis up the side that a target's dashed
/// rule can cross (ADR-165).
fn takes_target(layout: Layout) -> bool {
    matches!(layout, Layout::Line | Layout::Columns | Layout::BandLine)
}

/// The forms that draw a target rule, by [`takes_target`]: "column, line,
/// area, area-labelled, multi-line or band-line".
fn target_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_target(f.layout))
}

/// Whether a layout draws lines that can hold each value as a step
/// (ADR-165).
fn takes_step(layout: Layout) -> bool {
    layout == Layout::Line
}

/// The forms that draw lines to step, by [`takes_step`]: "line, area,
/// area-labelled or multi-line".
fn step_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_step(f.layout))
}

/// Whether a form draws a line on a scale of its own, whose values an
/// intent's `line_unit` is written on.
fn takes_line_unit(form: &Form) -> bool {
    form.roles.iter().any(|r| r.name == "line")
}

/// The forms that draw a line on a scale of its own, by
/// [`takes_line_unit`]: "bar-line".
fn line_unit_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, takes_line_unit)
}

/// Whether a layout draws a dashed rule where today falls (ADR-167).
fn takes_today(layout: Layout) -> bool {
    layout == Layout::Timeline
}

/// The forms that draw a today rule, by [`takes_today`]: "timeline".
fn today_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_today(f.layout))
}

/// Whether a layout draws a row that totals the others: a waterfall's
/// closing total (ADR-135) or a table's total row under a rule.
fn takes_total(layout: Layout) -> bool {
    matches!(layout, Layout::Waterfall | Layout::Table)
}

/// The forms that draw a closing total, by [`takes_total`]: "waterfall or
/// table".
fn total_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_total(f.layout))
}

/// Whether a layout cuts its plot into named quadrants (ADR-177).
fn takes_quadrants(layout: Layout) -> bool {
    layout == Layout::Scatter
}

/// The forms that draw quadrants, by [`takes_quadrants`]: "scatter".
fn quadrants_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, |f| takes_quadrants(f.layout))
}

/// Whether a form draws its y axis on a log scale when asked (ADR-164):
/// a line, several lines or a scatter. An area fills from zero, which a
/// log scale has no place for.
fn takes_scale(form: &Form) -> bool {
    form.layout == Layout::Scatter || (form.layout == Layout::Line && !form.options.area)
}

/// The forms that draw a log scale, by [`takes_scale`]: "line, multi-line or
/// scatter".
fn scale_forms() -> &'static str {
    static NAMES: OnceLock<String> = OnceLock::new();
    forms_that(&NAMES, takes_scale)
}

/// Refuses a log scale on a form that draws none, or over a value of zero
/// or below, which it has no place for (ADR-164). The refusal names the
/// row, never its value (ADR-013).
fn log_rows(form: &Form, intent: &Intent) -> Result<(), IntentError> {
    if !takes_scale(form) {
        return Err(IntentError::new(
            "scale",
            format!("form {} draws no log scale", form.name),
            format!("drop scale, or use {}", scale_forms()),
        ));
    }
    // The level rule stands on the y scale too (ADR-177).
    if intent.quadrants.as_ref().is_some_and(|q| q.y <= 0.0) {
        return Err(IntentError::new(
            "scale",
            "a log scale has no place for zero or below, where quadrants.y cuts",
            "drop scale to draw an even axis, or cut quadrants at a y above zero",
        ));
    }
    let Some(y) = intent.column("y") else {
        return Ok(());
    };
    match intent
        .table
        .rows
        .iter()
        .position(|row| row[y].number().is_some_and(|v| v <= 0.0))
    {
        Some(r) => {
            let (_, name) = intent.sent_column("y", r, y);
            Err(IntentError::new(
                "scale",
                format!(
                    "a log scale has no place for zero or below, which column \"{name}\" holds \
                     in row {}",
                    intent.sent_row(r)
                ),
                "drop scale to draw an even axis, or leave out the rows at zero or below",
            ))
        }
        None => Ok(()),
    }
}

/// The labels of series column `sc` in order of first appearance. A
/// bar-line chart's series are those of the rows with a column value: a row
/// that only gives the line's value is no column of its own.
fn series_labels(form: &Form, intent: &Intent, sc: usize) -> Vec<String> {
    let y = intent
        .column("y")
        .filter(|_| form.layout == Layout::BarLine);
    let mut seen: Vec<String> = Vec::new();
    for row in &intent.table.rows {
        if y.is_some_and(|y| row[y].number().is_none()) {
            continue;
        }
        let l = row[sc].label();
        if !seen.contains(&l) {
            seen.push(l);
        }
    }
    seen
}

/// Whether a layout draws a value axis along the bottom, which an intent's
/// `axis` titles.
fn takes_axis(layout: Layout) -> bool {
    matches!(
        layout,
        Layout::Lollipop
            | Layout::Dumbbell
            | Layout::Bullet
            | Layout::Histogram
            | Layout::Boxes
            | Layout::Bands
            | Layout::Timeline
    )
}

/// What `form` reads from `intent`'s rows or title rather than from what it
/// says, one sentence each, for a route that draws an intent unmended
/// (`tiles render`): a waterfall's last row drawn as its closing total
/// because the rows before it add up to it (ADR-135), and the highlight a
/// title names when none is sent ([`title_highlight`], ADR-156). [`mend`]
/// notes the same.
pub(crate) fn read_notes(form: &Form, intent: &Intent, pal: &Palette) -> Vec<String> {
    let mut notes: Vec<String> = if form.layout == Layout::Waterfall {
        waterfall::read_note(intent)
            .into_iter()
            .map(String::from)
            .collect()
    } else {
        Vec::new()
    };
    notes.extend(title_highlight(form, intent, pal).map(|h| title_note(&h)));
    notes
}

/// The series, or on bar-line the line, that a grouped-bar or bar-line
/// intent sending no highlight has its title name, for the accent (K1):
/// the line where the title names it, else the one series the title names,
/// each as [`title_names`] reads it. Without it the series take the
/// categorical order and the first takes the accent's colour whatever the
/// title says. `None` on any other form, when the intent sends a highlight,
/// when the title names no series or several and not the line, when,
/// with the line not named, a series is a single letter the title's first
/// word spells ([`first_word_letter`]), which may be the subject or a word
/// ("B beat A", "A look at"), so the card never falls back to another
/// series, or when naming one would leave two series drawn alike.
fn title_highlight(form: &Form, intent: &Intent, pal: &Palette) -> Option<String> {
    if !intent.highlight.is_empty() || !matches!(form.layout, Layout::Grouped | Layout::BarLine) {
        return None;
    }
    let series = intent
        .column("series")
        .map(|sc| series_labels(form, intent, sc))
        .unwrap_or_default();
    let title = &intent.title;
    let line = intent
        .fields
        .get("line")
        .filter(|l| intent.column("line").is_some() && title_names(title, l));
    let name = if let Some(l) = line {
        l
    } else {
        if series.iter().any(|s| first_word_letter(title, s)) {
            return None;
        }
        let mut named = series.iter().filter(|s| title_names(title, s));
        match (named.next(), named.next()) {
            (Some(s), None) => s,
            _ => return None,
        }
    };
    let named: Vec<bool> = series.iter().map(|s| s == name).collect();
    distinct_series_colours(form, &named, true, pal, intent.claim.tone)
        .is_ok()
        .then(|| name.clone())
}

/// The note that says a highlight was read from the title.
fn title_note(name: &str) -> String {
    format!("The title names \"{name}\", so Tiles highlighted it.")
}

/// Whether `intent` highlights the line of a bar-line chart: its highlight
/// names the `line` column.
fn names_line(form: &Form, intent: &Intent) -> bool {
    form.layout == Layout::BarLine
        && intent
            .fields
            .get("line")
            .is_some_and(|l| intent.highlight.contains(l))
}

/// Corrects what an intent asks of its form wherever the card it then
/// draws shows no wrong number, noting each change in `intent.notes`
/// (ADR-020), so a model's slip draws a card rather than a refusal: a role
/// the form does not have is left out; text in a number column is the
/// number it spells, or a gap when it holds no digit; a note, axis or
/// closing total the form does not draw is left out, and one a waterfall's
/// steps miss by more than rounding is noted, as is a last row drawn as
/// the closing total because the rows before it add up to it; a
/// highlight on a form without categories is ignored; a highlight value
/// that names a measure's value highlights that value's row; one that names
/// nothing on the card is left out; one that names a bar-line's line the
/// title names keeps the line alone; one that the title does not name is
/// left out; of
/// several series named where one can take the accent, the first keeps it;
/// more series than a stacked, grouped or multi-line chart tells apart keep
/// the named and the largest, a stacked bar summing the rest as `Other` and
/// the others leaving it out ([`group_tail`]); and with no highlight left,
/// the line or the one series a grouped-bar or bar-line title names takes
/// it ([`title_highlight`]). What still breaks a rule is refused by
/// [`validate`].
pub(crate) fn mend(form: &Form, intent: &mut Intent, pal: &Palette) {
    let extra: Vec<String> = intent
        .fields
        .keys()
        .filter(|k| {
            (intent.y_measures.is_empty() || *k != "series")
                && !form.roles.iter().any(|r| r.name == **k)
        })
        .cloned()
        .collect();
    for k in &extra {
        intent.fields.remove(k);
        intent.notes.push(format!(
            "Form {} has no role {k}, so Tiles left it out.",
            form.name
        ));
    }
    let lists: Vec<String> = intent
        .lists
        .keys()
        .filter(|k| !form.roles.iter().any(|r| r.name == **k))
        .cloned()
        .collect();
    for k in &lists {
        intent.lists.remove(k);
        intent.notes.push(format!(
            "Form {} has no role {k}, so Tiles left it out.",
            form.name
        ));
    }
    mend_numbers(form, intent);
    if intent.note.is_some() && !takes_note(form.layout) {
        intent.note = None;
        intent.notes.push(format!(
            "Form {} draws no note, so Tiles left it out.",
            form.name
        ));
    }
    if intent.axis.is_some() && !takes_axis(form.layout) {
        intent.axis = None;
        intent.notes.push(format!(
            "Form {} draws no value axis along the bottom, so Tiles left axis out.",
            form.name
        ));
    }
    if intent.line_unit.is_some() && !takes_line_unit(form) {
        intent.line_unit = None;
        intent.notes.push(format!(
            "Form {} draws no line on a scale of its own, so Tiles left line_unit out.",
            form.name
        ));
    }
    if intent.scale.is_some() && !takes_scale(form) {
        intent.scale = None;
        intent.notes.push(format!(
            "Form {} draws no log scale, so Tiles left scale out.",
            form.name
        ));
    }
    mend_target_step(form, intent);
    if intent.quadrants.is_some() && !takes_quadrants(form.layout) {
        intent.quadrants = None;
        intent.notes.push(format!(
            "Form {} draws no quadrants, so Tiles left quadrants out.",
            form.name
        ));
    }
    if intent.total.is_some() && !takes_total(form.layout) {
        intent.total = None;
        intent.notes.push(format!(
            "Form {} draws no closing total, so Tiles left total out.",
            form.name
        ));
    }
    if intent.today.is_some() && !takes_today(form.layout) {
        intent.today = None;
        intent.notes.push(format!(
            "Form {} draws no today rule, so Tiles left today out.",
            form.name
        ));
    }
    if form.layout == Layout::Table {
        table::mend(intent);
    }
    if form.layout == Layout::Waterfall {
        waterfall::mend(intent);
    }
    let unnamed = mend_highlight(form, intent, pal);
    group_tail(form, intent, pal);
    read_title(form, intent, pal, &unnamed);
    if intent.note.is_some() && intent.highlight.is_empty() {
        intent.note = None;
        intent
            .notes
            .push("Tiles left the note out, since no highlighted mark carries it.".into());
    }
}

/// [`mend`] for the target rule and step drawing (ADR-165): each is left
/// out, with a note, on a form that draws no target rule or no line to step.
fn mend_target_step(form: &Form, intent: &mut Intent) {
    if intent.target.is_some() && !takes_target(form.layout) {
        intent.target = None;
        intent.notes.push(format!(
            "Form {} draws no target rule, so Tiles left target out.",
            form.name
        ));
    }
    if intent.step && !takes_step(form.layout) {
        intent.step = false;
        intent.notes.push(format!(
            "Form {} draws no line to step, so Tiles left step out.",
            form.name
        ));
    }
}

/// [`mend`] for the number roles, each column a role names or lists: text
/// in a number column is the number it spells, or a gap when it holds no
/// digit, each counted once per cell as it was sent.
fn mend_numbers(form: &Form, intent: &mut Intent) {
    for role in form.roles.iter().filter(|r| r.kind == RoleKind::Number) {
        let cols: Vec<usize> = intent
            .column(&role.name)
            .into_iter()
            .chain(
                intent
                    .list(&role.name)
                    .iter()
                    .filter_map(|n| intent.table.index(n)),
            )
            .collect();
        let copies = if role.name == "y" {
            1
        } else {
            intent.y_measures.len().max(1)
        };
        let mut counts: Vec<(String, usize, usize)> = Vec::new();
        let n = intent.table.rows.len();
        for (c, r) in cols.iter().flat_map(|&c| (0..n).map(move |r| (c, r))) {
            let cell = &intent.table.rows[r][c];
            let tiles_intent::Cell::Text(t) = cell else {
                continue;
            };
            let mended = match cell.plain_number() {
                Some(n) => Some((tiles_intent::Cell::Number(n), true)),
                None if t.chars().any(|ch| ch.is_ascii_digit()) => None,
                None => Some((tiles_intent::Cell::Null, false)),
            };
            let Some((cell, read)) = mended else { continue };
            intent.table.rows[r][c] = cell;
            if r % copies != 0 {
                continue;
            }
            let name = intent.sent_column(&role.name, r, c).1.to_string();
            let i = counts
                .iter()
                .position(|(n, ..)| *n == name)
                .unwrap_or_else(|| {
                    counts.push((name, 0, 0));
                    counts.len() - 1
                });
            if read {
                counts[i].1 += 1;
            } else {
                counts[i].2 += 1;
            }
        }
        for (name, read, gaps) in counts {
            if read > 0 {
                intent.notes.push(format!(
                    "Tiles read {read} text value{} in column \"{name}\" as numbers.",
                    if read == 1 { "" } else { "s" },
                ));
            }
            if gaps > 0 {
                intent.notes.push(format!(
                    "Column \"{name}\" held {gaps} text value{} where numbers go; Tiles drew {} \
                     as gaps.",
                    if gaps == 1 { "" } else { "s" },
                    if gaps == 1 { "it" } else { "them" }
                ));
            }
        }
    }
}

/// The first row with a number column holding the value `h` reads as.
fn row_of_value<'a>(
    rows: &'a [Vec<tiles_intent::Cell>],
    numbers: &[usize],
    h: &str,
) -> Option<&'a Vec<tiles_intent::Cell>> {
    let v = h.trim().replace(',', "").parse::<f64>().ok()?;
    rows.iter().find(|row| {
        numbers
            .iter()
            .any(|&n| row[n].number().is_some_and(|x| (x - v).abs() < 1e-9))
    })
}

/// [`mend`] for the highlight: ignored on a form without categories, a
/// measure's value read as its row's category, a value that names nothing
/// left out, a bar-line's line kept alone where the highlight and the title
/// name it, a label the title does not name left out, a matrix's `[row,
/// column]` naming one label twice kept as its diagonal cell, one series
/// kept where only one can take the accent. It returns the highlight values
/// the title check left out, for [`read_title`] to note once the line or one
/// series the title names is taken where none is left.
fn mend_highlight(form: &Form, intent: &mut Intent, pal: &Palette) -> Vec<String> {
    let asked = intent.highlight.clone();
    let mut unnamed: Vec<String> = Vec::new();
    if !intent.highlight.is_empty() && !form.takes_highlight() {
        intent.highlight.clear();
        intent.notes.push(format!(
            "Form {} has no category to colour, so Tiles ignored highlight.",
            form.name
        ));
    }
    if !intent.highlight.is_empty() {
        let cols = form.highlight_columns(intent);
        if cols.is_empty() {
            intent.highlight.clear();
            intent.notes.push(format!(
                "Form {} has no category column to colour, so Tiles ignored highlight.",
                form.name
            ));
        }
        let numbers: Vec<usize> = form
            .roles
            .iter()
            .filter(|r| r.kind == RoleKind::Number)
            .filter_map(|r| intent.column(&r.name))
            .collect();
        // Each kept label with every text the call sent for it, so that a
        // note quotes only what the model wrote, never a label read from
        // rows it may not see (ADR-013).
        let mut kept: Vec<(String, Vec<String>)> = Vec::new();
        // Each row read from a value, with the value sent: its note is
        // said only if the title check keeps the row.
        let mut valued: Vec<(String, String)> = Vec::new();
        let keep = |kept: &mut Vec<(String, Vec<String>)>, label: String, sent: String| match kept
            .iter_mut()
            .find(|(l, _)| *l == label)
        {
            Some((_, texts)) if !texts.contains(&sent) => texts.push(sent),
            Some(_) => {}
            None => kept.push((label, vec![sent])),
        };
        for h in std::mem::take(&mut intent.highlight) {
            let rows = &intent.table.rows;
            let line = form.layout == Layout::BarLine && intent.fields.get("line") == Some(&h);
            if line
                || rows
                    .iter()
                    .any(|row| cols.iter().any(|&c| row[c].label() == h))
            {
                keep(&mut kept, h.clone(), h);
                continue;
            }
            match row_of_value(rows, &numbers, &h)
                .and_then(|row| cols.first().map(|&c| row[c].label()))
            {
                Some(label) => {
                    valued.push((label.clone(), h.clone()));
                    keep(&mut kept, label, h);
                }
                None => intent.notes.push(format!(
                    "Highlight \"{h}\" names nothing on the card, so Tiles left it out."
                )),
            }
        }
        unnamed = unnamed_highlight(form, intent, kept, valued, &cols);
        if form.options.matrix {
            heatmap::keep_diagonal(&asked, &mut intent.highlight);
        }
    }
    // Small multiples colour every named panel; only lines that share one
    // plot keep one accent.
    if let Some(sc) = intent
        .column("series")
        .filter(|_| form.layout != Layout::Multiples)
    {
        let series = series_labels(form, intent, sc);
        let filled = matches!(
            form.layout,
            Layout::Grouped | Layout::Stacked | Layout::Shares | Layout::BarLine
        );
        let named = series.iter().filter(|s| intent.highlight.contains(s));
        let only = vec![true; named.count()];
        let crowded = distinct_series_colours(form, &only, filled, pal, intent.claim.tone)
            .is_err_and(|e| e.key == "highlight");
        if crowded && let Some(first) = series.iter().find(|s| intent.highlight.contains(s)) {
            let first = first.clone();
            intent
                .highlight
                .retain(|h| *h == first || !series.contains(h));
            let which = if asked.contains(&first) {
                first
            } else {
                "the first series".into()
            };
            intent.notes.push(format!(
                "Only one series can take the accent, so Tiles highlighted {which} alone."
            ));
        }
    }
    if form.layout == Layout::Donut {
        donut::mend(intent, &asked);
    }
    unnamed
}

/// [`mend`]'s highlight step after [`group_tail`]: with no highlight left,
/// the line or one series the title names takes it ([`title_highlight`]),
/// and then the highlight values the title check left out, `unnamed`,
/// quoted, are noted as left out, or, on a card left with no highlight, as
/// drawing it as an overview.
fn read_title(form: &Form, intent: &mut Intent, pal: &Palette, unnamed: &[String]) {
    let read = title_highlight(form, intent, pal);
    if !unnamed.is_empty() {
        let list = unnamed.join(", ");
        intent
            .notes
            .push(if intent.highlight.is_empty() && read.is_none() {
                format!(
                    "The title names no highlighted value ({list}), so Tiles drew the card \
                     without a highlight; highlight only the items a title's claim names."
                )
            } else {
                format!(
                    "The title does not name highlight {list}, so Tiles left {} out.",
                    if unnamed.len() == 1 { "it" } else { "them" }
                )
            });
    }
    if let Some(h) = read {
        intent.notes.push(title_note(&h));
        intent.highlight = vec![h];
    }
}

/// The series name the tail of a crowded stacked bar chart is grouped under.
const OTHER: &str = "Other";

/// Whether `label` names the group [`OTHER`] is, as data often names it:
/// "other" or "others" in any letter case.
#[must_use]
pub fn is_other(label: &str) -> bool {
    ["other", "others"]
        .iter()
        .any(|o| label.trim().eq_ignore_ascii_case(o))
}

/// [`mend`] for more series than a stacked, grouped or multi-line chart
/// tells apart (ADR-171): Tiles keeps every series the highlight or the
/// title names ([`title_series`]), and the largest of the rest, by the sum
/// of their values' sizes, as many as the form can then tell apart, or, where
/// the named do not fit, leaves the card for [`validate`] to refuse. On
/// stacked bars, whose parts add up to a measured whole, the others are
/// summed into one series, `Other`, drawn last; a series already named
/// `Other` or `Others`, in any case ([`is_other`]), joins it. Grouped bars
/// and lines are often rates or averages, which do not add up, so they
/// leave the others out.
/// The one series a title names takes the accent on a grouped bar sent
/// with no highlight, as [`title_highlight`] gives it; every other series
/// the title names is kept without it. The note names no series, so a
/// card drawn from fetched rows keeps them on the machine (ADR-013). A list
/// of measure columns, which are different measures, text left in a number
/// column, so its refusal names the row as sent, a highlight naming
/// `Other` on stacked bars, and grouped bars or lines whose kept rows would
/// show the periods in another order, are left for [`validate`] to refuse;
/// stacked bars whose `Other` rows would move a period keep them in place.
fn group_tail(form: &Form, intent: &mut Intent, pal: &Palette) {
    let filled = matches!(
        form.layout,
        Layout::Grouped | Layout::Stacked | Layout::Shares
    );
    let sums = matches!(form.layout, Layout::Stacked | Layout::Shares);
    let text_left = form
        .roles
        .iter()
        .filter(|r| r.kind == RoleKind::Number)
        .filter_map(|r| intent.column(&r.name))
        .any(|c| {
            intent
                .table
                .rows
                .iter()
                .any(|row| matches!(row[c], tiles_intent::Cell::Text(_)))
        });
    if !(filled || form.layout == Layout::Line)
        || !intent.y_measures.is_empty()
        || text_left
        || (sums && intent.highlight.iter().any(|h| is_other(h)))
    {
        return;
    }
    let (Some(sc), Some(yc), Some(xc)) = (
        intent.column("series"),
        intent.column("y"),
        intent.column("x"),
    ) else {
        return;
    };
    let tone = intent.claim.tone;
    let series = series_labels(form, intent, sc);
    let named: Vec<bool> = series
        .iter()
        .map(|s| intent.highlight.contains(s))
        .collect();
    if !distinct_series_colours(form, &named, filled, pal, tone)
        .is_err_and(|e| e.key == "fields.series")
    {
        return;
    }
    let titled: Vec<usize> = title_series(intent, &series)
        .into_iter()
        .filter(|&i| !(sums && is_other(&series[i])))
        .collect();
    let accented = match titled[..] {
        [i] if form.layout == Layout::Grouped && intent.highlight.is_empty() => Some(i),
        _ => None,
    };
    let mut kept_first = named.clone();
    for &i in &titled {
        kept_first[i] = true;
    }
    let mut accent = named;
    if let Some(i) = accented {
        accent[i] = true;
    }
    let rank = by_size(intent, &series, (sc, yc), &kept_first, sums);
    let must = kept_first.iter().filter(|k| **k).count();
    // Stacked bars keep one colour for Other, so they keep at most two
    // fewer than they hold; grouped bars and lines leave out at least one.
    let room = series.len().saturating_sub(if sums { 2 } else { 1 });
    let Some(k) = (must.max(1)..=room.min(rank.len())).rev().find(|&k| {
        let mut marks: Vec<bool> = (0..series.len())
            .filter(|i| rank[..k].contains(i))
            .map(|i| accent[i])
            .collect();
        if sums {
            marks.push(false);
        }
        distinct_series_colours(form, &marks, filled, pal, tone).is_ok()
    }) else {
        return;
    };
    let keep: Vec<String> = rank[..k].iter().map(|&i| series[i].clone()).collect();
    let titled = accented.map(|i| series[i].clone());
    if !regroup_rows(&mut intent.table.rows, &keep, (sc, xc), sums) {
        return;
    }
    intent
        .notes
        .push(tail_note(form, k, must, series.len() - k));
    if let Some(h) = titled {
        intent.notes.push(title_note(&h));
        intent.highlight = vec![h];
    }
}

/// [`group_tail`]'s rows: those of a series not in `keep`, in columns
/// `(series, x)`, are renamed `Other` and moved last where the tail `sums`,
/// unless that would change the periods' order, and left out otherwise.
/// Returns false, changing nothing, where leaving them out would show the
/// periods in another order.
fn regroup_rows(
    rows: &mut Vec<Vec<tiles_intent::Cell>>,
    keep: &[String],
    (sc, xc): (usize, usize),
    sums: bool,
) -> bool {
    let tail_row: Vec<bool> = rows
        .iter()
        .map(|row| !keep.contains(&row[sc].label()))
        .collect();
    let in_order = keeps_period_order(rows, &tail_row, sums, xc);
    if !sums && !in_order {
        return false;
    }
    if sums {
        for (row, t) in rows.iter_mut().zip(&tail_row) {
            if *t {
                row[sc] = tiles_intent::Cell::Text(OTHER.into());
            }
        }
        // `Other` is drawn last: its rows move after the rest, unless that
        // would change the periods' order.
        if in_order {
            let (kept, grouped): (Vec<_>, Vec<_>) = std::mem::take(rows)
                .into_iter()
                .zip(tail_row)
                .partition(|(_, t)| !t);
            *rows = kept
                .into_iter()
                .chain(grouped)
                .map(|(row, _)| row)
                .collect();
        }
    } else {
        let kept: Vec<Vec<tiles_intent::Cell>> = std::mem::take(rows)
            .into_iter()
            .zip(tail_row)
            .filter_map(|(row, t)| (!t).then_some(row))
            .collect();
        *rows = kept;
    }
    true
}

/// [`group_tail`]'s note: how many series form `form` kept, `k`, of them
/// `must` named, and how many it grouped as `Other` on stacked bars or left
/// out, `tail`, naming none.
fn tail_note(form: &Form, k: usize, must: usize, tail: usize) -> String {
    let which = match must {
        0 => format!("the {k} largest"),
        _ if must == k => "the named series".into(),
        _ => format!("the named series and the {} largest besides", k - must),
    };
    match form.layout {
        Layout::Stacked | Layout::Shares => format!(
            "Form {} tells at most {} series apart, so Tiles kept {which} and summed the other \
             {tail} as one series, \"{OTHER}\".",
            form.name,
            k + 1
        ),
        layout => {
            let (marks, one, many) = if layout == Layout::Line {
                ("lines", "line", "lines")
            } else {
                ("series", "series", "grouped bars")
            };
            format!(
                "Form {} tells at most {k} {marks} apart, so Tiles kept {which} and left out \
                 {tail} {}; {many} are not summed, since they may be rates or averages.",
                form.name,
                if tail == 1 { one } else { marks }
            )
        }
    }
}

/// Whether the rows [`group_tail`] draws, those not in the tail, then
/// where the tail `sums` the tail's, show the distinct labels in column
/// `xc`, the periods, in the order `rows` first shows them, as the layouts
/// order periods.
fn keeps_period_order(
    rows: &[Vec<tiles_intent::Cell>],
    tail_row: &[bool],
    sums: bool,
    xc: usize,
) -> bool {
    let order = |rows: &mut dyn Iterator<Item = &Vec<tiles_intent::Cell>>| {
        let mut out: Vec<String> = Vec::new();
        for row in rows {
            let l = row[xc].label();
            if !out.contains(&l) {
                out.push(l);
            }
        }
        out
    };
    let kept = rows.iter().zip(tail_row).filter(|(_, t)| !**t);
    let tail = rows.iter().zip(tail_row).filter(|(_, t)| sums && **t);
    order(&mut kept.chain(tail).map(|(row, _)| row)) == order(&mut rows.iter())
}

/// Every one of `series` an intent's title names, as [`title_names`] reads
/// it: none where a series is a single letter the title's first word spells
/// ([`first_word_letter`]), as [`title_highlight`] reads none.
fn title_series(intent: &Intent, series: &[String]) -> Vec<usize> {
    let title = &intent.title;
    if series.iter().any(|s| first_word_letter(title, s)) {
        return Vec::new();
    }
    (0..series.len())
        .filter(|&i| title_names(title, &series[i]))
        .collect()
}

/// [`group_tail`]'s order of `series`: the ones it must keep first, then
/// by the sum of their values' sizes in columns `(series, y)`, ties in
/// data order. Where the tail `sums` into `Other`, a series [`is_other`]
/// names is left out of the order, so it is always grouped.
fn by_size(
    intent: &Intent,
    series: &[String],
    (sc, yc): (usize, usize),
    kept_first: &[bool],
    sums: bool,
) -> Vec<usize> {
    let mut size = vec![0.0_f64; series.len()];
    for row in &intent.table.rows {
        let (Some(v), Some(i)) = (
            row[yc].number(),
            series.iter().position(|s| *s == row[sc].label()),
        ) else {
            continue;
        };
        size[i] += v.abs();
    }
    let mut rank: Vec<usize> = (0..series.len())
        .filter(|&i| !sums || !is_other(&series[i]))
        .collect();
    rank.sort_by(|&a, &b| {
        kept_first[b]
            .cmp(&kept_first[a])
            .then(size[b].total_cmp(&size[a]))
    });
    rank
}

/// [`mend_highlight`] for a highlight naming a bar-line's `line` the title
/// names: the line keeps it alone, of `kept`, noting what else was left out
/// by the texts the call sent for it.
fn keep_line_alone(intent: &mut Intent, line: &str, kept: &mut Vec<(String, Vec<String>)>) {
    let dropped: Vec<String> = kept
        .iter()
        .filter(|(l, _)| l != line)
        .flat_map(|(_, sent)| sent.iter().map(|s| format!("\"{s}\"")))
        .collect();
    kept.retain(|(l, _)| l == line);
    if !dropped.is_empty() {
        intent.notes.push(format!(
            "The line \"{line}\" takes the accent alone, so Tiles left {} out.",
            dropped.join(" and ")
        ));
    }
}

/// [`mend_highlight`] for the title: a highlight is a claim the title makes
/// about the items it names (playbook K1), so of `kept`, each label with
/// every text the call sent for it, one the title names by none of them,
/// nor as a [`period_named`] among the card's `labels`, is left out, and
/// with none named the card draws as an overview (one series every mark in
/// the accent, several their category colours). A bar-line's line the
/// title names keeps the accent alone ([`keep_line_alone`]). Of `valued`,
/// each row read from a value with the value sent, only a kept row's is
/// noted. Returns the texts sent for what was left out, quoted, for the
/// note [`mend_highlight`] writes once the card's highlight is known.
fn unnamed_highlight(
    form: &Form,
    intent: &mut Intent,
    mut kept: Vec<(String, Vec<String>)>,
    valued: Vec<(String, String)>,
    cols: &[usize],
) -> Vec<String> {
    let labels: BTreeSet<String> = intent
        .table
        .rows
        .iter()
        .flat_map(|row| cols.iter().map(|&c| row[c].label()))
        .collect();
    let title = intent.title.clone();
    let named = |label: &str, sent: &[String]| {
        title_names(&title, label)
            || period_named(&title, label, &labels)
            || sent.iter().any(|s| title_names(&title, s))
    };
    let line = intent
        .fields
        .get("line")
        .filter(|_| form.layout == Layout::BarLine)
        .filter(|l| kept.iter().any(|(k, sent)| k == *l && named(k, sent)))
        .cloned();
    if let Some(line) = line {
        keep_line_alone(intent, &line, &mut kept);
    }
    let mut unnamed = Vec::new();
    for (label, sent) in kept {
        if named(&label, &sent) {
            intent.highlight.push(label);
        } else {
            unnamed.extend(sent.iter().map(|s| format!("\"{s}\"")));
        }
    }
    let notes = valued
        .into_iter()
        .filter(|(label, _)| intent.highlight.contains(label))
        .map(|(_, h)| {
            format!(
                "Highlight \"{h}\" is a value, not a category, so Tiles highlighted the \
                 row it is in."
            )
        });
    intent.notes.extend(notes);
    unnamed
}

/// The day of a day period `YYYY-MM-DD`, as [`period`] reads it.
fn period_day(label: &str) -> Option<u32> {
    let label = label.trim();
    period(label)?;
    let (_, d) = label.rsplit_once('-')?;
    (label.len() == 10).then(|| d.parse().ok()).flatten()
}

/// A date period's year, month (none for a quarter) and quarter, as
/// [`period`] reads it.
type Period = (u32, Option<usize>, usize);

/// A date period as Omni and warehouse sources write it: its year, its
/// month for a month `YYYY-MM` or a day `YYYY-MM-DD`, and its quarter, also
/// for a quarter `YYYY-Qn`. `None` for any other label.
fn period(label: &str) -> Option<Period> {
    let label = label.trim();
    if let Some((y, q)) = label.split_once("-Q")
        && y.len() == 4
        && y.bytes().all(|b| b.is_ascii_digit())
        && matches!(q, "1" | "2" | "3" | "4")
    {
        return Some((y.parse().ok()?, None, q.parse().ok()?));
    }
    let (y, m) = match label.len() {
        7 => year_month(label),
        10 => label
            .rsplit_once('-')
            .filter(|(_, d)| {
                d.bytes().all(|b| b.is_ascii_digit()) && matches!(d.parse::<u32>(), Ok(1..=31))
            })
            .and_then(|(ym, _)| year_month(ym)),
        _ => None,
    }?;
    Some((y, Some(m), (m - 1) / 3 + 1))
}

/// Whether `title` names the date period `label` by its month's name, full
/// or three-letter, or its quarter (`July`, `Jul`, `Q3` for `2026-07-01`),
/// where `label` is the only one of the card's `labels` in that month or
/// quarter, so "Daily signups in July" names no single day. A year of one
/// of the card's periods right beside the word, "July 2026" or "2026 Q3",
/// keeps it to that year's period; a year elsewhere in the title, as in
/// "July topped 2025's record", or a count such as 1500, does not. A day
/// `YYYY-MM-DD` is also named by its month's name beside its day number,
/// "July 4", "4 July", "Jul 4" or "July 4th", kept to its year the same
/// way. A month word that is also a common word, "may", "march" or "mar",
/// names a month only where it is capitalized, or beside a card year or a
/// day number, so "Signups peaked in May" names `2026-05` and "Signups may
/// recover" none. As the title's first word, which is capitalized anyway,
/// it names its month unless the word after it, with no punctuation
/// between, shows the common word ([`first_word_common`]), so "May was the
/// busiest month", "May: the busiest month" and "March set a record" name
/// `2026-05` and `2026-03`, while "May we suggest a look" and "March
/// forward" name none.
fn period_named(title: &str, label: &str, labels: &BTreeSet<String>) -> bool {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let Some((y, m, q)) = period(label) else {
        return false;
    };
    let day = period_day(label);
    let periods: Vec<_> = labels.iter().filter_map(|l| period(l)).collect();
    let written: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let words: Vec<String> = written.iter().map(|w| w.to_lowercase()).collect();
    let capitalized = |i: usize| {
        written[i].starts_with(char::is_uppercase) && (i > 0 || !first_word_common(title))
    };
    let card_year = |w: &str| {
        w.len() == 4
            && w.bytes().all(|b| b.is_ascii_digit())
            && w.parse()
                .is_ok_and(|n: u32| periods.iter().any(|p| p.0 == n))
    };
    let day_number = |w: &str| day_of(w).is_some();
    // The words right before and after words[from..=to].
    let beside = |from: usize, to: usize| -> Vec<&String> {
        [from.checked_sub(1), Some(to + 1)]
            .into_iter()
            .flatten()
            .filter_map(|j| words.get(j))
            .collect()
    };
    let of_year = |from: usize, to: usize| {
        let years: Vec<&String> = beside(from, to)
            .into_iter()
            .filter(|w| card_year(w))
            .collect();
        years.is_empty() || years.iter().any(|w| **w == y.to_string())
    };
    // A month word with its day number, "July 4, 2026", takes the year
    // beside the pair.
    let span = |i: usize| {
        let day_at = |j: Option<usize>| j.filter(|&j| words.get(j).is_some_and(|w| day_number(w)));
        (
            day_at(i.checked_sub(1)).unwrap_or(i),
            day_at(Some(i + 1)).unwrap_or(i),
        )
    };
    let names = |word: &str| {
        (0..words.len()).any(|i| {
            let (from, to) = span(i);
            words[i] == word
                && of_year(from, to)
                && (!COMMON_MONTH_WORDS.contains(&word)
                    || capitalized(i)
                    || beside(i, i).iter().any(|w| card_year(w) || day_number(w)))
        })
    };
    let day_named = |word: &str| {
        day.is_some_and(|d| {
            (0..words.len()).any(|i| {
                words[i] == word
                    && [i.checked_sub(1), Some(i + 1)]
                        .into_iter()
                        .flatten()
                        .any(|j| {
                            words.get(j).is_some_and(|w| {
                                day_of(w) == Some(d) && of_year(i.min(j), i.max(j))
                            })
                        })
            })
        })
    };
    let alone = |same: &dyn Fn(&Period) -> bool| {
        periods.iter().filter(|p| p.0 == y && same(p)).count() == 1
    };
    let month = m.is_some_and(|m| {
        let name = MONTHS[m - 1].to_lowercase();
        (alone(&|p| p.1 == Some(m)) && (names(&name) || names(&name[..3])))
            || day_named(&name)
            || day_named(&name[..3])
    });
    month || (alone(&|p| p.2 == q) && names(&format!("q{q}")))
}

/// The day of the month a title's lower-case word `w` writes, 1 to 31,
/// also as an ordinal with the ending that fits it: "4" or "4th", "21st",
/// but not "4st".
fn day_of(w: &str) -> Option<u32> {
    let digits = w.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let d = (!digits.is_empty() && digits.len() <= 2 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| digits.parse::<u32>().ok())
        .flatten()
        .filter(|d| (1..=31).contains(d))?;
    let ending = match d {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    let rest = &w[digits.len()..];
    (rest.is_empty() || rest == ending).then_some(d)
}

/// Whether `title`, opening with the month word "may", "march" or "mar",
/// uses it as the common word: the modal "May we suggest" or "May the best
/// plan win", or the verb "March forward" or "Mar the record", by the
/// subject, determiner or adverb after it as a whole word with only space
/// between. Any punctuation after the first word, as in "May: the busiest
/// month" or "March, the record month", or a compound such as "May all-time
/// high" or "March on-time deliveries", means the month. No other word is.
fn first_word_common(title: &str) -> bool {
    const AFTER_MAY: [&str; 17] = [
        "we", "you", "i", "they", "he", "she", "it", "this", "these", "those", "the", "our",
        "your", "all", "each", "every", "some",
    ];
    const AFTER_MARCH: [&str; 6] = ["forward", "onward", "onwards", "the", "our", "your"];
    fn word(s: &str) -> &str {
        s.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("")
    }
    let title = title.trim_start_matches(|c: char| !c.is_alphanumeric());
    let first = word(title);
    let next = title[first.len()..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    let next = next.as_str();
    match first.to_lowercase().as_str() {
        "may" => AFTER_MAY.contains(&next),
        "march" | "mar" => AFTER_MARCH.contains(&next),
        _ => false,
    }
}

/// Whether `title` names `label`, for the highlight a title keeps (K1) and
/// the one it gives a grouped-bar or bar-line card sent none
/// ([`title_highlight`]): the label as written, ignoring case, as whole
/// words, so `W3` is named in "Signups dropped in W3" but neither in "W30"
/// nor by "Berlin" in "Berliners", and "Enterprise leads" names
/// `ENTERPRISE`. A label of one or two characters is often also a common
/// word (`IN`, `US`, `A`), so it is named only as written: "Revenue by
/// country in 2026" names no `IN`. A single letter the title's first word
/// spells is named here, so a highlight sent for it is kept ("B beat A"
/// keeps `B`), though [`title_highlight`] reads nothing from it
/// ([`first_word_letter`]).
fn title_names(title: &str, label: &str) -> bool {
    let label = label.trim();
    let exact = label.chars().count() <= 2;
    let words = |s: &str| -> Vec<char> {
        if exact {
            s.chars().collect()
        } else {
            s.chars().flat_map(char::to_lowercase).collect()
        }
    };
    let (title, label) = (words(title), words(label));
    if label.is_empty() || label.len() > title.len() {
        return false;
    }
    let edge = |c: Option<&char>| c.is_none_or(|c| !c.is_alphanumeric());
    (0..=title.len() - label.len()).any(|at| {
        title[at..at + label.len()] == label[..]
            && (!label[0].is_alphanumeric() || edge(at.checked_sub(1).map(|i| &title[i])))
            && (!label[label.len() - 1].is_alphanumeric() || edge(title.get(at + label.len())))
    })
}

/// Whether `label` is a single letter that `title`'s first word spells:
/// capitalized anyway, that word may be the label or an article, as in
/// "B beat A on conversion" or "A look at plan revenue", so it is ambiguous.
fn first_word_letter(title: &str, label: &str) -> bool {
    let label = label.trim();
    let mut letters = label.chars();
    matches!((letters.next(), letters.next()), (Some(c), None) if c.is_alphabetic())
        && title
            .split(|c: char| !c.is_alphanumeric())
            .find(|w| !w.is_empty())
            == Some(label)
}

/// A form that draws a line across periods needs two of them.
fn periods(form: &Form, intent: &Intent) -> Result<(), IntentError> {
    let (Some(x), Some(y)) = (intent.column("x"), intent.column("y")) else {
        return Ok(());
    };
    let mut seen: Vec<String> = Vec::new();
    for row in intent.table.rows.iter().filter(|r| r[y].number().is_some()) {
        let l = row[x].label();
        if !seen.contains(&l) {
            seen.push(l);
        }
    }
    if seen.len() < 2 {
        return Err(IntentError::new(
            "data.rows",
            format!(
                "{} needs at least two periods in x with a y number",
                form.name
            ),
            "add rows for a second period, or use bar to compare one period",
        ));
    }
    if seen.len() > MAX_CATEGORIES {
        return Err(IntentError::new(
            "data.rows",
            format!(
                "{} periods is more than form {} can label ({MAX_CATEGORIES})",
                seen.len(),
                form.name
            ),
            "aggregate to fewer periods, such as weeks or months",
        ));
    }
    Ok(())
}

/// Range bands take one row per category, each band running from low to
/// high, and an inner band needs both its ends.
fn band_rows(intent: &Intent) -> Result<(), IntentError> {
    match (intent.column("inner_lo"), intent.column("inner_hi")) {
        (Some(_), None) | (None, Some(_)) => {
            let (has, needs) = if intent.column("inner_lo").is_some() {
                ("inner_lo", "inner_hi")
            } else {
                ("inner_hi", "inner_lo")
            };
            return Err(IntentError::new(
                format!("fields.{has}"),
                format!("an inner band needs {needs} as well as {has}"),
                format!("add \"{needs}\": \"<column>\" to fields, or drop {has}"),
            ));
        }
        _ => {}
    }
    let Some(x) = intent.column("x") else {
        return Ok(());
    };
    let mut seen: Vec<String> = Vec::new();
    for (r, row) in intent.table.rows.iter().enumerate() {
        let l = row[x].label();
        if seen.contains(&l) {
            return Err(IntentError::new(
                format!("data.rows[{r}]"),
                "repeats the category of an earlier row, and bounds cannot be added",
                "send one row per category",
            ));
        }
        seen.push(l);
        for (lo, hi) in [("lo", "hi"), ("inner_lo", "inner_hi")] {
            let (Some(a), Some(b)) = (intent.column(lo), intent.column(hi)) else {
                continue;
            };
            if let (Some(a), Some(b)) = (row[a].number(), row[b].number())
                && a > b
            {
                return Err(IntentError::new(
                    format!("data.rows[{r}]"),
                    format!("{lo} is above {hi}"),
                    format!("send the lower bound in {lo} and the upper in {hi}"),
                ));
            }
        }
        let num = |k: &str| intent.column(k).and_then(|c| row[c].number());
        if let (Some(lo), Some(hi)) = (num("lo"), num("hi")) {
            for k in ["inner_lo", "inner_hi", "mid"] {
                let Some(v) = num(k) else { continue };
                let side = if v < lo {
                    "below lo"
                } else if v > hi {
                    "above hi"
                } else {
                    continue;
                };
                return Err(IntentError::new(
                    format!("data.rows[{r}]"),
                    format!("{k} is {side}"),
                    format!("send {k} between lo and hi, as the bands nest"),
                ));
            }
        }
    }
    let both = intent.table.rows.iter().any(|row| {
        [intent.column("lo"), intent.column("hi")]
            .into_iter()
            .all(|c| c.is_some_and(|c| row[c].number().is_some()))
    });
    if !both {
        return Err(IntentError::new(
            "data.rows",
            "no row holds both a lo and a hi number",
            "fill both columns in at least one row",
        ));
    }
    Ok(())
}

/// A bar-line chart's line takes one value per category, which any of the
/// category's rows may give and the others may repeat: a rate cannot be
/// added up, so rows that give it two values are refused rather than summed
/// or one of them dropped.
fn line_rows(intent: &Intent) -> Result<(), IntentError> {
    let (Some(x), Some(line)) = (intent.column("x"), intent.column("line")) else {
        return Ok(());
    };
    let mut seen: Vec<(String, f64)> = Vec::new();
    for (r, row) in intent.table.rows.iter().enumerate() {
        let Some(v) = row[line].number() else {
            continue;
        };
        let label = row[x].label();
        match seen.iter().find(|(l, _)| *l == label) {
            Some((_, w)) if (v - w).abs() > 1e-9 * v.abs().max(w.abs()).max(1.0) => {
                return Err(IntentError::new(
                    format!("data.rows[{}]", intent.sent_row(r)),
                    format!(
                        "gives the line \"{}\" a second, different value for its category, and \
                         a line takes one value per category",
                        intent.table.columns[line]
                    ),
                    "send the line's value once per category, or the same value on each of \
                     its rows",
                ));
            }
            Some(_) => {}
            None => seen.push((label, v)),
        }
    }
    Ok(())
}

/// A slope needs two periods and a series with a value in the first and
/// the last.
fn slope_pairs(intent: &Intent) -> Result<(), IntentError> {
    let (Some(x), Some(y), Some(s)) = (
        intent.column("x"),
        intent.column("y"),
        intent.column("series"),
    ) else {
        return Ok(());
    };
    let rows = &intent.table.rows;
    let mut periods: Vec<String> = Vec::new();
    for row in rows {
        let l = row[x].label();
        if !periods.contains(&l) {
            periods.push(l);
        }
    }
    if periods.len() < 2 {
        return Err(IntentError::new(
            "data.rows",
            "slope needs at least two periods in x",
            "add rows for a second period",
        ));
    }
    let series_at = |period: &str| -> std::collections::HashSet<String> {
        rows.iter()
            .filter(|r| r[x].label() == period && r[y].number().is_some())
            .map(|r| r[s].label())
            .collect()
    };
    if series_at(&periods[0]).is_disjoint(&series_at(&periods[periods.len() - 1])) {
        return Err(IntentError::new(
            "data.rows",
            "no series has a y number in both the first and the last period",
            "give at least one series a value in both periods",
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)] // One flat constructor reads better than a builder here.
fn text_item(
    part: Part,
    text: String,
    x: f32,
    y: f32,
    style: Style,
    anchor: Anchor,
    emphasis: Emphasis,
    color: Rgba,
) -> Item {
    Item::new(
        part,
        Shape::Text {
            text,
            x,
            y,
            style,
            anchor,
        },
        emphasis,
        color,
    )
}

/// The box of text `w` wide set at `x` and baseline `y`.
fn text_rect(w: f32, x: f32, y: f32, style: Style, anchor: Anchor) -> Rect {
    let left = match anchor {
        Anchor::Start => x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    };
    Rect::from_ltrb(left, y - 0.75 * style.size, left + w, y + 0.2 * style.size)
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// The straight-line distance between two boxes, 0 where they touch.
fn distance(a: &Rect, b: &Rect) -> f32 {
    let dx = (a.left - b.right).max(b.left - a.right).max(0.0);
    let dy = (a.top - b.bottom).max(b.top - a.bottom).max(0.0);
    dx.hypot(dy)
}

/// Whether `inner` lies within `outer`, to half a pixel.
fn within(inner: &Rect, outer: &Rect) -> bool {
    inner.left >= outer.left - 0.5
        && inner.right <= outer.right + 0.5
        && inner.top >= outer.top - 0.5
        && inner.bottom <= outer.bottom + 0.5
}

/// The largest `n` up to `hi` for which `fits` holds, searching on the
/// assumption that it holds for every `n` below some bound.
fn longest(hi: usize, fits: impl Fn(usize) -> bool) -> usize {
    let (mut lo, mut hi) = (0, hi);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo
}

/// The one measure of a layout that an asked card height changes
/// ([`crate::Align::height`], ADR-211): a plot's height, or the step
/// between its rows. Each layout names it where it sets it ([`Ctx::flex`]).
#[derive(Debug, Clone, Copy)]
struct Flex {
    /// The measure when no height is asked.
    natural: f32,
    /// CSS pixels of chart height each unit of the measure adds: 1 for a
    /// plot's height, the rows' count for a row step.
    per: f32,
    /// The least and the most the form draws the measure at.
    least: f32,
    most: f32,
    /// Whether the measure changes by whole pixels, so a plot that starts
    /// on a pixel still ends on one.
    whole: bool,
}

impl Flex {
    /// A plot's height, `rows` of them one above another: from half of
    /// `natural` to four times it, in whole pixels.
    fn plot(natural: f32, rows: f32) -> Self {
        Self {
            natural,
            per: rows.max(1.0),
            least: (natural * SHORTEST).ceil().min(natural),
            most: (natural * TALLEST).floor().max(natural),
            whole: true,
        }
    }
}

#[allow(clippy::struct_excessive_bools)] // One answer each.
#[derive(Clone)]
struct Ctx<'a> {
    t: &'a Tokens,
    pal: &'a Palette,
    fonts: &'a Fonts,
    intent: &'a Intent,
    /// The card drawn with every series shown, when this one hides some
    /// through its legend: each series left keeps the colour it has there
    /// (ADR-214).
    all: Option<&'a Intent>,
    form: &'a Form,
    left: f32,
    width: f32,
    top: f32,
    items: Vec<Item>,
    plot: Rect,
    y_axis: bool,
    /// A focused card's note as the call's own card sets it (ADR-078);
    /// `None` when nothing is focused.
    note: Option<Vec<Item>>,
    note_unplaced: bool,
    /// Why the layout could not fit the card at its width, when it could
    /// not: a table whose columns do not fit side by side (ADR-168).
    unfit: Option<IntentError>,
    /// A scorecard among others ([`crate::Align::compact`]).
    compact: bool,
    /// The plot height asked of the layout, in the measure its [`Flex`]
    /// names; `None` when it draws its own.
    ask: Option<f32>,
    /// What an asked height changes in this layout, once it has said.
    flex: Option<Flex>,
    /// What a scorecard's change is against goes under it
    /// ([`crate::Align::under`]).
    under: bool,
    /// The scale shared with another card ([`crate::Align::reach`]).
    reach: Option<(f64, f64)>,
    /// The place and length of its bars ([`crate::Align::bars`]).
    bars: Option<(f32, f32)>,
    /// Whether it carries an axis of its own ([`crate::Align::own`]).
    own: bool,
    /// The call's category order when its categories recur in another card
    /// of its call, else `None` ([`crate::Align::hues`]).
    hues: Option<Vec<String>>,
}

/// One category with its value and source rows.
struct Point {
    label: String,
    value: f64,
    rows: Vec<usize>,
}

/// One category with each role summed over its rows; a role is `None` when
/// none of the rows hold a number for it.
struct Sums {
    label: String,
    values: Vec<Option<f64>>,
    rows: Vec<usize>,
}

/// The fill a ranked chart's bars are drawn at (ADR-256's primary fill),
/// which pull request 541 owns.
const RAMP_FILL: f32 = 0.78;

impl Ctx<'_> {
    /// The measure `flex` names, as this card draws it: its natural one,
    /// or the one an asked height gives, within the form's limits.
    fn flex(&mut self, flex: Flex) -> f32 {
        self.flex = Some(flex);
        self.ask
            .map_or(flex.natural, |ask| ask.clamp(flex.least, flex.most))
    }

    /// A plot's height where the form sets one: `natural`, or what an asked
    /// card height leaves it, from half of `natural` to four times it, in
    /// whole pixels.
    fn plot_height(&mut self, natural: f32) -> f32 {
        self.plot_height_over(natural, 0.0)
    }

    /// [`Ctx::plot_height`] for a plot its marks keep at least `floor`
    /// tall.
    fn plot_height_over(&mut self, natural: f32, floor: f32) -> f32 {
        self.flex(Flex {
            least: (natural * SHORTEST).ceil().max(floor).min(natural),
            ..Flex::plot(natural, 1.0)
        })
    }

    /// [`Ctx::plot_height`] for each of `rows` plots that stand one above
    /// another, all the same height.
    fn plots_height(&mut self, natural: f32, rows: f32) -> f32 {
        self.flex(Flex::plot(natural, rows))
    }

    /// The step between a form's rows where its rows set its height:
    /// `natural`, or what an asked card height leaves each of `rows` steps,
    /// from `least`, the closest its rows stand, to [`TALLEST`] times
    /// `natural`.
    fn row_step(&mut self, natural: f32, rows: f32, least: f32) -> f32 {
        self.flex(Flex {
            natural,
            per: rows.max(1.0),
            least: least.min(natural),
            most: natural * TALLEST,
            whole: false,
        })
    }

    fn label_style(&self) -> Style {
        Style::new(self.t.text.label_size, self.t.text.label_weight)
    }

    fn value_style(&self) -> Style {
        Style::new(self.t.text.value_size, self.t.text.value_weight).tabular()
    }

    /// A ranked row's value: regular weight, beside its mark rather than on it.
    fn row_value_style(&self) -> Style {
        Style::new(self.t.text.value_size, self.t.text.row_value_weight).tabular()
    }

    fn col(&self, role: &str) -> Option<usize> {
        self.intent.column(role)
    }

    /// The column `role` reads, as hover text writes it before a value: the
    /// role's own name when the column's shows nothing, since a line of hover
    /// text is a name and a value (ADR-085).
    fn column_name(&self, role: &str) -> String {
        match shown_column(self.intent, role) {
            Some(name) if name.is_empty() => role.to_string(),
            name => name.unwrap_or_default(),
        }
    }

    fn any_highlight(&self) -> bool {
        !self.intent.highlight.is_empty()
    }

    fn is_highlight(&self, label: &str) -> bool {
        self.intent.highlight.iter().any(|h| h == label)
    }

    /// Whether the call of the card drawn with every series shown
    /// ([`Ctx::all`]) names a series this one hides: room and targets are
    /// set as they are beside it, focused or not (ADR-214).
    fn named_hidden(&self) -> bool {
        self.all.is_some_and(|all| {
            self.hides(
                all,
                all.lead.as_ref().map_or(&all.highlight, |l| &l.highlight),
            )
        })
    }

    /// Whether what the card drawn with every series shown ([`Ctx::all`])
    /// highlights is a series this one hides: the series left keep the look
    /// they had beside it, as the rest of a spotlight (ADR-214).
    fn highlight_hidden(&self) -> bool {
        self.all.is_some_and(|all| self.hides(all, &all.highlight))
    }

    /// Whether `names` holds a series of `all` this card does not show.
    fn hides(&self, all: &Intent, names: &[String]) -> bool {
        let Some(sc) = all.column("series") else {
            return false;
        };
        let shown = self.distinct("series");
        names
            .iter()
            .any(|h| !shown.contains(h) && all.table.rows.iter().any(|r| r[sc].label() == *h))
    }

    /// Whether the call named `label`. Order, stacking, room and the note
    /// follow it, and colour follows [`Self::is_highlight`], so a focus, which
    /// only changes the second, moves nothing (ADR-078).
    fn leads(&self, label: &str) -> bool {
        self.intent.leads(label)
    }

    fn any_lead(&self) -> bool {
        let lead = self.intent.lead.as_ref();
        !lead
            .map_or(&self.intent.highlight, |l| &l.highlight)
            .is_empty()
    }

    /// Whether a mark the highlight names is painted above the rest: one a
    /// focus named, which the call's own order may put under others.
    fn lifts(&self, highlighted: bool) -> bool {
        highlighted && self.intent.lead.is_some()
    }

    /// The highlighted colour: red for a bad finding, else the accent.
    fn named(&self) -> (Emphasis, Rgba) {
        if self.intent.claim.tone == Tone::Bad {
            (Emphasis::Bad, self.pal.bad)
        } else {
            (Emphasis::Accent, self.pal.accent)
        }
    }

    /// A single-series mark's colour (playbook K1 to K3). Bar and column
    /// charts take their own category colours through [`Ctx::bar_color`]
    /// instead (ADR-240).
    fn mark_color(&self, highlighted: bool) -> (Emphasis, Rgba) {
        if !self.any_highlight() {
            (Emphasis::Accent, self.pal.accent)
        } else if highlighted {
            self.named()
        } else {
            (Emphasis::Grey, self.pal.grey)
        }
    }

    /// The call's categories in the order they first appear in its rows,
    /// before the form's sort: the rows of `all` when the pane hands the
    /// unsorted card there, else the call's own rows. A row whose `y` is
    /// not a number draws no bar and takes no slot.
    fn category_order(&self) -> Vec<String> {
        let source = self.all.unwrap_or(self.intent);
        let Some(x) = source.column("x") else {
            return Vec::new();
        };
        let Some(y) = source.column("y") else {
            return Vec::new();
        };
        let mut out: Vec<String> = Vec::new();
        for row in &source.table.rows {
            if row[y].number().is_none() {
                continue;
            }
            let label = row[x].label();
            if !out.contains(&label) {
                out.push(label);
            }
        }
        out
    }

    /// A bar's or column's colour (ADR-240): keyed to its category's place
    /// in the call's category order, the order its categories first appear
    /// in the call's rows, before any sort. With a highlight, each named
    /// bar takes the highlight and the `k`-th unnamed category in the call's
    /// order, counted from zero, takes the categorical slot after the
    /// accent, wrapping past the last slot and never returning to the
    /// accent; with nothing named, the first category in the call's order
    /// takes the accent, `Series(0)`, and the `k`-th category after it takes
    /// `Series(1 + (k - 1) % (pal.series - 1))`, wrapping round the slots
    /// after the accent and never taking the accent again.
    fn bar_color(
        &self,
        highlighted: bool,
        any_named: bool,
        label: &str,
        order: &[String],
    ) -> (Emphasis, Rgba) {
        let slot = if any_named && highlighted {
            return self.named();
        } else if !any_named {
            let i = order.iter().position(|l| l == label).unwrap_or(0);
            if i == 0 {
                0
            } else {
                1 + (i - 1) % (self.pal.series - 1)
            }
        } else {
            let k = order
                .iter()
                .filter(|l| !self.is_highlight(l))
                .position(|l| l == label)
                .unwrap_or(0);
            1 + k % (self.pal.series - 1)
        };
        (Emphasis::Series(slot), self.pal.categorical[slot])
    }

    /// A ranked bar's colour (ADR-257): in a theme with a ramp, a lone
    /// card's bars take the tonal ramp by rank, one colour's steps from the
    /// accent towards the card with the largest first, and Other in the
    /// one context grey. A named bar takes the accent (or red on a bad finding),
    /// and the rest step past it. A bar chart whose categories recur in
    /// another bar card of its call keeps ADR-240's category colours keyed to
    /// the call's category order, any category that order lacks following
    /// in the card's own order, when all those categories fit the slots after
    /// the accent; otherwise it takes its own ramp. A theme without a ramp
    /// or a context grey keeps ADR-240's colours, recurring cards too.
    fn ranked_bar_color(
        &self,
        highlighted: bool,
        any_named: bool,
        label: &str,
        order: &[String],
    ) -> (Emphasis, Rgba) {
        if !self.pal.ramp.is_empty()
            && let (Some(call), Some(grey)) = (&self.hues, self.pal.context_grey)
        {
            let mut keyed = call.clone();
            for label in order {
                if is_other(label) {
                    continue;
                }
                if !call.contains(label) && !keyed.contains(label) {
                    keyed.push(label.clone());
                }
            }
            if keyed.len() < self.pal.series {
                if any_named && highlighted {
                    return self.named();
                }
                if is_other(label) {
                    return (Emphasis::ContextGrey, grey);
                }
                let p = keyed.iter().position(|l| l == label).unwrap_or(0);
                return (Emphasis::Series(1 + p), self.pal.categorical[1 + p]);
            }
        }
        if self.pal.ramp.is_empty() {
            return self.bar_color(highlighted, any_named, label, order);
        }
        if any_named && highlighted {
            return self.named();
        }
        if is_other(label) {
            let last = self.pal.ramp.len() - 1;
            return self
                .pal
                .context_grey
                .map_or((Emphasis::Ramp(last), self.pal.ramp[last]), |g| {
                    (Emphasis::ContextGrey, g)
                });
        }
        let source = self.all.unwrap_or(self.intent);
        let mut sums: Vec<(String, f64)> = Vec::new();
        if let (Some(x), Some(y)) = (source.column("x"), source.column("y")) {
            for row in &source.table.rows {
                let Some(value) = row[y].number() else {
                    continue;
                };
                let label = row[x].label();
                if is_other(&label) || (any_named && self.is_highlight(&label)) {
                    continue;
                }
                if let Some(entry) = sums.iter_mut().find(|(l, _)| *l == label) {
                    entry.1 += value;
                } else {
                    sums.push((label, value));
                }
            }
        }
        sums.sort_by(|a, b| b.1.total_cmp(&a.1));
        let r = sums.iter().position(|(l, _)| l == label).unwrap_or(0);
        let last = self.pal.ramp.len() - 1;
        let step = if any_named {
            let accent = self.pal.card.mix(self.pal.accent, RAMP_FILL);
            let apart: Vec<usize> = self
                .pal
                .ramp
                .iter()
                .enumerate()
                .filter(|(_, colour)| {
                    self.pal.card.mix(**colour, RAMP_FILL).contrast(accent) >= 1.1
                })
                .map(|(i, _)| i)
                .collect();
            if apart.is_empty() {
                (1 + r).min(last)
            } else {
                apart[r.min(apart.len() - 1)]
            }
        } else {
            r.min(last)
        };
        (Emphasis::Ramp(step), self.pal.ramp[step])
    }

    /// A value label's colour (playbook K4).
    fn value_color(&self, highlighted: bool) -> (Emphasis, Rgba) {
        if self.any_highlight() && highlighted {
            self.named()
        } else {
            (Emphasis::Muted, self.pal.muted)
        }
    }

    /// A ranked row's value colour (playbook K4): the named row's in ink,
    /// as the gallery's ranked forms set it, the rest muted.
    fn row_value_color(&self, highlighted: bool) -> (Emphasis, Rgba) {
        if self.any_highlight() && highlighted {
            (Emphasis::Ink, self.pal.ink)
        } else {
            (Emphasis::Muted, self.pal.muted)
        }
    }

    fn width_of(&self, text: &str, style: Style) -> f32 {
        self.fonts.width(text, style)
    }

    /// The labels as set, each within `share` of the width. A label that
    /// does not fit keeps its longest start with an ellipsis. Where two
    /// different labels would then print alike, each instead shows the word
    /// holding the first character where it differs from the others: its
    /// start, an ellipsis and its end from that word when that fits, else a
    /// window from that word with an ellipsis on each cut side.
    fn fit_all(&self, labels: &[String], style: Style, share: f32) -> Vec<String> {
        let max = self.width * share;
        let chars: Vec<Vec<char>> = labels.iter().map(|l| l.chars().collect()).collect();
        let mut shown: Vec<String> = chars.iter().map(|c| self.fit_end(c, style, max)).collect();
        let mut differ: Vec<Option<usize>> = vec![None; labels.len()];
        loop {
            let mut alike: std::collections::HashMap<&str, Vec<usize>> =
                std::collections::HashMap::new();
            for (i, text) in shown.iter().enumerate() {
                alike.entry(text.as_str()).or_default().push(i);
            }
            let mut moved = Vec::new();
            for i in 0..labels.len() {
                let Some(common) = alike[shown[i].as_str()]
                    .iter()
                    .filter(|&&j| labels[j] != labels[i])
                    .map(|&j| {
                        chars[i]
                            .iter()
                            .zip(&chars[j])
                            .take_while(|(a, b)| a == b)
                            .count()
                    })
                    .max()
                else {
                    continue;
                };
                let d = differ[i].map_or(common, |d| d.min(common));
                if differ[i] != Some(d) {
                    differ[i] = Some(d);
                    moved.push(i);
                }
            }
            if moved.is_empty() {
                return shown;
            }
            for i in moved {
                shown[i] = self.fit_around(&chars[i], differ[i].unwrap_or(0), style, max);
            }
        }
    }

    /// One label within `max`: whole when it fits, else its longest start
    /// with an ellipsis. A right-to-left label reads from the right, so its
    /// cut end is on the left, and the ellipsis goes before it to land there.
    fn fit_end(&self, chars: &[char], style: Style, max: f32) -> String {
        let text: String = chars.iter().collect();
        if self.width_of(&text, style) <= max {
            return text;
        }
        let rtl = starts_right_to_left(&text);
        let cut = |n: usize| {
            let kept = chars[..cut_at(chars, 0, n)].iter().collect::<String>();
            if rtl {
                format!("…{}", kept.trim_end())
            } else {
                format!("{}…", kept.trim_end())
            }
        };
        cut(longest(chars.len(), |n| {
            self.width_of(&cut(n), style) <= max
        }))
    }

    /// One label within `max` that shows the word holding character `d`. A
    /// right-to-left label cut on one side only has its ellipsis at the other
    /// logical end, as in `fit_end`, so it draws on the side of the cut.
    fn fit_around(&self, chars: &[char], d: usize, style: Style, max: f32) -> String {
        let fits = |s: &str| self.width_of(s, style) <= max;
        let text: String = chars.iter().collect();
        if fits(&text) || chars.is_empty() {
            return text;
        }
        let rtl = starts_right_to_left(&text);
        let d = whole(chars, d.min(chars.len() - 1));
        let word = chars[..d]
            .iter()
            .rposition(|ch| ch.is_whitespace())
            .map_or(0, |w| w + 1);
        let tail: String = chars[word..].iter().collect();
        let middle = |n: usize| {
            let start = chars[..whole(chars, n)].iter().collect::<String>();
            let start = start.trim_end();
            if rtl && start.is_empty() {
                format!("{tail}…")
            } else {
                format!("{start}…{tail}")
            }
        };
        if fits(&middle(0)) {
            return middle(longest(word, |n| fits(&middle(n))));
        }
        let window = |start: usize, n: usize| {
            // Always more than nothing.
            let end = match cut_at(chars, start, n) {
                end if end > start => end,
                _ => first_end(chars, start),
            };
            let (mut before, mut after) = (start > 0, end < chars.len());
            if rtl && before != after {
                (before, after) = (after, before);
            }
            let mut s = String::new();
            if before {
                s.push('…');
            }
            s.push_str(chars[start..end].iter().collect::<String>().trim_end());
            if after {
                s.push('…');
            }
            s
        };
        let start = if fits(&window(word, first_end(chars, d) - word)) {
            word
        } else {
            d
        };
        let n = longest(chars.len() - start, |n| n == 0 || fits(&window(start, n)));
        window(start, n.max(1))
    }

    /// The hover text for a row: each role's column and value.
    fn tip(&self, rows: &[usize], nf: &NumberFormat) -> String {
        self.tip_with(rows, |_| *nf)
    }

    /// The hover text for a row, each number written in its role's format.
    fn tip_with(&self, rows: &[usize], nf: impl Fn(&str) -> NumberFormat) -> String {
        let wide = !self.intent.y_measures.is_empty();
        let mut lines = Vec::new();
        for role in &self.form.roles {
            if wide && role.name == "series" {
                continue;
            }
            let Some(c) = self.col(&role.name) else {
                continue;
            };
            let measure = self.col("series").filter(|_| wide && role.name == "y");
            let name = match (measure, rows.first()) {
                (Some(sc), Some(&r)) => self.intent.table.rows[r][sc].label(),
                _ => self.column_name(&role.name),
            };
            let value = match role.kind {
                RoleKind::Number => {
                    let sum: f64 = rows
                        .iter()
                        .filter_map(|&r| self.intent.table.rows[r][c].number())
                        .sum();
                    nf(&role.name).format(sum)
                }
                RoleKind::Category => rows
                    .first()
                    .map(|&r| self.intent.table.rows[r][c].label())
                    .unwrap_or_default(),
            };
            lines.push(format!("{name}: {value}"));
        }
        lines.join("\n")
    }

    #[allow(clippy::too_many_arguments)] // Mirrors text_item; a builder would hide the geometry.
    fn text(
        &mut self,
        part: Part,
        text: String,
        x: f32,
        y: f32,
        style: Style,
        anchor: Anchor,
        (e, c): (Emphasis, Rgba),
    ) {
        self.items
            .push(text_item(part, text, x, y, style, anchor, e, c));
    }

    /// The target's text as the card writes it beside its rule: its label,
    /// `Target` when none was sent, then its value on `nf`'s step and unit
    /// with the decimals it was sent with (ADR-165). Like the end names, it
    /// keeps within half the label share of the width, its value whole
    /// where it fits: the label is cut first, then left out, when the value
    /// alone may take the whole share as one name on a bar chart does. A
    /// value too long even for that takes the headline's compact figures,
    /// three and then two, as a named heatmap value too long for its cell
    /// does, so the number stays and the label gives way first; only a
    /// value that does not fit even then is cut.
    fn target_text(&self, nf: &NumberFormat) -> Option<String> {
        let t = self.intent.target.as_ref()?;
        let label: Vec<char> = t.label.as_deref().unwrap_or(TARGET_LABEL).chars().collect();
        let style = self.label_style();
        let max = self.width * LABEL_SHARE / 2.0;
        let compact = NumberFormat::for_headline(&[t.value]).with_unit(self.intent.unit);
        let values = [
            nf.exact_for(t.value).format(t.value),
            compact.format(t.value),
            compact.shorter().format(t.value),
        ];
        for value in &values {
            let room = max - self.width_of(&format!(" {value}"), style);
            let cut = self.fit_end(&label, style, room);
            let shown = format!("{cut} {value}");
            if cut != "…" && self.width_of(&shown, style) <= max {
                return Some(shown);
            }
            if self.width_of(value, style) <= self.width * LABEL_SHARE {
                return Some(value.clone());
            }
        }
        let [.., shortest] = &values;
        Some(self.fit_end(
            &shortest.chars().collect::<Vec<_>>(),
            style,
            self.width * LABEL_SHARE,
        ))
    }

    /// The room a target's text takes right of the plot, its gap included.
    fn target_room(&self, nf: &NumberFormat) -> f32 {
        self.target_text(nf)
            .map_or(0.0, |t| self.width_of(&t, self.label_style()) + TARGET_GAP)
    }

    /// The target's dashed rule at `ty` across `left` to `right`, broken
    /// around every value written over it, and its text right of the plot
    /// with its baseline at `label_y`, both muted (ADR-165). Call it once
    /// the values are placed.
    fn target_rule(&mut self, text: String, ty: f32, (left, right): (f32, f32), label_y: f32) {
        let half = TARGET_WIDTH / 2.0 + 1.0;
        let mut gaps: Vec<(f32, f32)> = self
            .items
            .iter()
            .filter(|i| i.part == Part::Value)
            .filter_map(|i| self.text_box(i))
            .filter(|b| b.top - 1.0 < ty + half && b.bottom + 1.0 > ty - half)
            .map(|b| (b.left - 2.0, b.right + 2.0))
            .collect();
        gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut runs = Vec::new();
        let mut from = left;
        for (a, b) in gaps {
            if a > from {
                runs.push((from, a.min(right)));
            }
            from = from.max(b);
        }
        if from < right {
            runs.push((from, right));
        }
        let muted = (Emphasis::Muted, self.pal.muted);
        for (a, b) in runs.into_iter().filter(|(a, b)| b - a >= 1.0) {
            let shape = Shape::Dashed {
                points: vec![(a, ty), (b, ty)],
                width: TARGET_WIDTH,
                dash: TARGET_DASH,
                gap: TARGET_DASH_GAP,
            };
            self.items
                .push(Item::new(Part::Guide, shape, muted.0, muted.1).grow(Grow::Fade));
        }
        let ls = self.label_style();
        let at = self.items.len();
        self.text(
            Part::Legend,
            text,
            right + TARGET_GAP,
            label_y,
            ls,
            Anchor::Start,
            muted,
        );
        self.items[at].grow = Grow::Fade;
    }

    /// The box a text item covers: its set width, from about its cap height
    /// above the baseline to its descent below.
    fn text_box(&self, item: &Item) -> Option<Rect> {
        let Shape::Text {
            text,
            x,
            y,
            style,
            anchor,
        } = &item.shape
        else {
            return None;
        };
        Some(text_rect(
            self.width_of(text, *style),
            *x,
            *y,
            *style,
            *anchor,
        ))
    }

    /// Where a note `w` wide can hang beside the mark `at`: left of it, right
    /// of it, then over it within the plot's `span`, then within the card.
    /// Each spot is its anchor x and anchor.
    fn note_spots(&self, w: f32, at: Rect, gap: f32, span: (f32, f32)) -> [(f32, Anchor); 4] {
        let over = |lo: f32, hi: f32| (at.center_x() - w / 2.0).min(hi - w).max(lo);
        [
            (at.left - gap, Anchor::End),
            (at.right + gap, Anchor::Start),
            (over(span.0, span.1), Anchor::Start),
            (over(self.left, self.left + self.width), Anchor::Start),
        ]
    }

    /// Sets a note as a callout, in muted label type, as `place_note` does,
    /// as far from every mark as a row's value sits from its own, and refuses
    /// it when it fits nowhere. `own` is the noted mark with the value and
    /// name set beside it; the callout must be nearer to it than to any
    /// other text, and within three of its lines of it, so it reads as that
    /// mark's and not as a row label, a tick or a neighbour's value. It
    /// stays right of `from`, the edge of the row-label or tick column.
    fn note(
        &mut self,
        note: &str,
        spots: impl Fn(&Self, f32) -> Vec<(f32, Anchor, f32)>,
        rows: (f32, f32),
        marks: &[Rect],
        (own, from): (Rect, f32),
    ) {
        let look = (self.label_style(), (Emphasis::Muted, self.pal.muted));
        let pad = self.t.marks.row_value_offset;
        let marks: Vec<Rect> = marks.iter().map(|m| m.with_outset((pad, pad))).collect();
        if !self.place_note(note, look, spots, rows, &marks, Some((own, from))) {
            self.note_unplaced = true;
        }
    }

    /// Sets a note in a value's place and type, in ink, as `place_note` does
    /// from that one spot. Returns whether it fit there.
    fn stand_in(
        &mut self,
        note: &str,
        at: (f32, Anchor, f32),
        rows: (f32, f32),
        marks: &[Rect],
    ) -> bool {
        let look = (self.value_style(), (Emphasis::Ink, self.pal.ink));
        self.place_note(note, look, |_, _| vec![at], rows, marks, None)
    }

    /// Sets a note in `look` at the first spot (anchor x, anchor, baseline)
    /// that `spots` gives for its width, moved up and then down between the
    /// `rows` baselines, so it stays on the card and clear of `marks` and of
    /// every text already set (playbook M9). A note given its mark's box and
    /// the label column's edge in `near` also stays right of that edge,
    /// closer to the box than to other text, and a row value's distance
    /// from every text, as `note` says. A note that fits nowhere on one
    /// line tries two. Each line sits on a knockout in the card's colour,
    /// painted over the gridlines, guides and fills set so far. A focused
    /// card's note keeps the place the call's own card gives it. Returns
    /// whether it found a place; the layout around it never moves for it.
    fn place_note(
        &mut self,
        note: &str,
        look: (Style, (Emphasis, Rgba)),
        spots: impl Fn(&Self, f32) -> Vec<(f32, Anchor, f32)>,
        rows: (f32, f32),
        marks: &[Rect],
        near: Option<(Rect, f32)>,
    ) -> bool {
        if let Some(note) = self.note.take() {
            self.keep_note(note);
            return true;
        }
        let (style, color) = look;
        // Each line of the note runs as the whole note does.
        let style = style.running_as(note);
        let line_h = (style.size * NOTE_LEADING).round();
        let texts: Vec<Rect> = self.items.iter().filter_map(|i| self.text_box(i)).collect();
        let pad = self.t.marks.row_value_offset;
        for (lines, w) in self.note_shapes(note, style) {
            let widths: Vec<f32> = lines.iter().map(|l| self.width_of(l, style)).collect();
            let (high, low) = (rows.0, rows.1 - line_h * f(lines.len() - 1));
            let fits = |x: f32, b: f32, anchor: Anchor| {
                let boxes: Vec<Rect> = widths
                    .iter()
                    .enumerate()
                    .map(|(i, lw)| text_rect(*lw, x, b + line_h * f(i), style, anchor))
                    .collect();
                let from = near.map_or(self.left, |(_, from)| from);
                // The knockout reaches past the text, and must cover no
                // other text either.
                let clear = boxes.iter().all(|r| {
                    let patch = r.with_outset((KNOCKOUT_PAD, KNOCKOUT_PAD));
                    r.left >= from
                        && r.right <= self.left + self.width
                        && !marks.iter().any(|t| overlaps(t, r))
                        && !texts.iter().any(|t| overlaps(t, &patch))
                });
                clear
                    && near.is_none_or(|(own, _)| {
                        let mut all = boxes[0];
                        for r in &boxes {
                            all.join(r);
                        }
                        let d = distance(&all, &own);
                        d <= 3.0 * line_h
                            && texts.iter().all(|t| {
                                let dt = distance(&all, t);
                                dt >= pad && (dt > d || within(t, &own))
                            })
                    })
            };
            let found = spots(self, w).into_iter().find_map(|(x, anchor, b)| {
                let b = b.min(low).max(high);
                let up = (0..)
                    .map(|k: u16| b - f32::from(k))
                    .take_while(|y| *y >= high);
                let down = (1..)
                    .map(|k: u16| b + f32::from(k))
                    .take_while(|y| *y <= low);
                up.chain(down)
                    .find(|&y| fits(x, y, anchor))
                    .map(|y| (x, anchor, y))
            });
            if let Some((x, anchor, baseline)) = found {
                // Every line's knockout goes down before any line's text, so
                // the second line's patch never covers the first's descenders.
                for (i, lw) in widths.iter().enumerate() {
                    let y = baseline + line_h * f(i);
                    let rect = text_rect(*lw, x, y, style, anchor)
                        .with_outset((KNOCKOUT_PAD, KNOCKOUT_PAD));
                    let shape = Shape::Rect {
                        rect,
                        radius: 0.0,
                        corners: Corners::All,
                    };
                    self.items.push(
                        Item::new(Part::Knockout, shape, Emphasis::Card, self.pal.card)
                            .grow(Grow::Fade),
                    );
                }
                for (i, line) in lines.into_iter().enumerate() {
                    let at = self.items.len();
                    let y = baseline + line_h * f(i);
                    self.text(Part::Value, line, x, y, style, anchor, color);
                    self.items[at].grow = Grow::Fade;
                }
                return true;
            }
        }
        false
    }

    /// Sets `note`, as the call's own card sets it, on a focused card, and
    /// leaves out a focused value nearer to it than a note may sit to any
    /// text.
    fn keep_note(&mut self, note: Vec<Item>) {
        let pad = self.t.marks.row_value_offset;
        let lines = note.iter().filter_map(|i| self.text_box(i));
        if let Some(at) = lines.reduce(|mut all, line| {
            all.join(line);
            all
        }) {
            let items = std::mem::take(&mut self.items);
            self.items = items
                .into_iter()
                .filter(|i| {
                    i.part != Part::Value
                        || self.text_box(i).is_none_or(|b| distance(&at, &b) >= pad)
                })
                .collect();
        }
        self.items.extend(note);
    }

    /// The shapes a note may take, one line and then two, each with its
    /// widest line's width.
    fn note_shapes(&self, note: &str, style: Style) -> Vec<(Vec<String>, f32)> {
        std::iter::once(vec![note.to_string()])
            .chain(self.two_lines(note, style))
            .map(|lines| {
                let w = lines
                    .iter()
                    .map(|l| self.width_of(l, style))
                    .fold(0.0, f32::max);
                (lines, w)
            })
            .collect()
    }

    /// The boxes of the marks and guide lines (a dot plot's tracks) drawn so
    /// far, for a note to keep clear of.
    fn mark_boxes(&self) -> Vec<Rect> {
        self.items
            .iter()
            .filter(|i| matches!(i.part, Part::Mark | Part::Guide))
            .map(Item::bounds)
            .collect()
    }

    /// `text` split at the space that leaves its two lines most even.
    fn two_lines(&self, text: &str, style: Style) -> Option<Vec<String>> {
        text.match_indices(' ')
            .map(|(i, _)| (text[..i].trim_end(), text[i..].trim_start()))
            .filter(|(a, b)| !a.is_empty() && !b.is_empty())
            .min_by(|x, y| {
                let wide =
                    |(a, b): &(&str, &str)| self.width_of(a, style).max(self.width_of(b, style));
                wide(x).total_cmp(&wide(y))
            })
            .map(|(a, b)| vec![a.to_string(), b.to_string()])
    }

    /// Categories of role `x` with role `y` summed per category, in data
    /// order or sorted as the form says.
    fn categories(&self, value_role: &str) -> Vec<Point> {
        let mut out: Vec<Point> = self
            .sums(&[value_role], 1)
            .into_iter()
            .map(|s| Point {
                label: s.label,
                value: s.values[0].unwrap_or(0.0),
                rows: s.rows,
            })
            .collect();
        if self.form.options.sort == Sort::ValueDesc {
            out.sort_by(|a, b| b.value.total_cmp(&a.value));
        }
        out
    }

    /// Categories of role `x` in data order with each of `roles` summed per
    /// category. A row counts only when it holds a number for each of the
    /// first `need` roles.
    fn sums(&self, roles: &[&str], need: usize) -> Vec<Sums> {
        let x = self.col("x").unwrap_or(0);
        let cols: Vec<usize> = roles.iter().map(|r| self.col(r).unwrap_or(0)).collect();
        let mut out: Vec<Sums> = Vec::new();
        for (r, row) in self.intent.table.rows.iter().enumerate() {
            if cols[..need].iter().any(|&c| row[c].number().is_none()) {
                continue;
            }
            let label = row[x].label();
            let i = if let Some(i) = out.iter().position(|s| s.label == label) {
                i
            } else {
                out.push(Sums {
                    label,
                    values: vec![None; cols.len()],
                    rows: Vec::new(),
                });
                out.len() - 1
            };
            let sums = &mut out[i];
            for (k, &c) in cols.iter().enumerate() {
                if let Some(v) = row[c].number() {
                    *sums.values[k].get_or_insert(0.0) += v;
                }
            }
            sums.rows.push(r);
        }
        out
    }

    /// Distinct labels of a role's column in order of first appearance.
    fn distinct(&self, role: &str) -> Vec<String> {
        let Some(c) = self.col(role) else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        let mut out: Vec<String> = Vec::new();
        for row in &self.intent.table.rows {
            let l = row[c].label();
            if seen.insert(l.clone()) {
                out.push(l);
            }
        }
        out
    }

    /// The labels under a plot as they are best read, when that is not as
    /// given: months as `Jan 26`, ISO dates and times short, and on a time
    /// axis a long run kept at a round step ([`periods::readable`]); a run
    /// still far past what fits, with more labels than the span has pixel
    /// columns, then keeps every n-th before any is measured, so a long
    /// series costs no more than a short one, and the
    /// check under the plot thins what is left.
    fn readable_labels(
        &self,
        labels: &[(String, f32)],
        under: Under,
    ) -> Option<Vec<periods::Tick>> {
        let style = self.label_style();
        let points = under == Under::Points;
        let span = match (labels.first(), labels.last()) {
            (Some(a), Some(b)) => (b.1 - a.1).abs(),
            _ => 0.0,
        };
        // How many labels as wide as the widest of `names` fit along the
        // span, measuring only the longest few.
        let fits = |names: &[String]| {
            let mut longest: Vec<&String> = names.iter().collect();
            longest.sort_by_key(|n| std::cmp::Reverse(n.chars().count()));
            let widest = longest
                .iter()
                .take(8)
                .map(|n| self.width_of(n, style))
                .fold(1.0, f32::max);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            // A count of labels across a card.
            let n = ((span + widest) / (widest + LABEL_GAP)).floor().max(1.0) as usize;
            n
        };
        // A round step leaves room between its ticks, as a value axis does.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        // A count of ticks across a card.
        let ticks = (span / POINT_TICK_GAP).floor() as usize + 1;
        let marked = if points {
            self.named_months(labels)
        } else {
            Vec::new()
        };
        let read = month_ticks(labels, points, under == Under::YearOnce, &marked)
            .or_else(|| {
                if points {
                    self.month_names_thinned(labels, style, &marked)
                } else {
                    None
                }
            })
            .map(|m| m.into_iter().map(|(l, x)| (l, x, None)).collect())
            .or_else(|| periods::readable(labels, points, fits, ticks));
        if !points {
            return read;
        }
        let names: Vec<String> = match &read {
            Some(r) => r.iter().map(|(l, _, _)| l.clone()).collect(),
            None => labels.iter().map(|(l, _)| l.clone()).collect(),
        };
        let room = fits(&names);
        // Only a run with more labels than the span has pixel columns is
        // thinned here first; shorter runs keep the plain pass's choice.
        if names.len() > 4 * room && f(names.len()) > span {
            let every = names.len().div_ceil(room);
            return Some(match read {
                Some(r) => r.into_iter().step_by(every).collect(),
                None => labels
                    .iter()
                    .step_by(every)
                    .map(|(l, x)| (l.clone(), *x, None))
                    .collect(),
            });
        }
        read
    }

    /// The months a point-based axis's title or the points the call named
    /// name, 0 for January, in order of priority: the named points first,
    /// then the months the title names, each in the axis's order. A value
    /// focused on the pane changes none of them (ADR-078).
    fn named_months(&self, labels: &[(String, f32)]) -> Vec<usize> {
        let titled = title_months(&self.intent.title);
        let month = |l: &str| month_name(l).or_else(|| year_month(l).map(|(_, m)| m - 1));
        labels
            .iter()
            .filter(|(l, _)| self.leads(l))
            .filter_map(|(l, _)| month(l))
            .chain(
                labels
                    .iter()
                    .filter_map(|(l, _)| month(l))
                    .filter(|m| titled.contains(m)),
            )
            .collect()
    }

    /// Bare month names (`Jan`, `January`) under a point-based axis, thinned
    /// to the calendar step at which they clear each other by [`LABEL_GAP`]
    /// and that keeps the most `named` months ([`month_keep`]), so the step
    /// stays even (T8). `None` when any label is not a month name.
    fn month_names_thinned(
        &self,
        labels: &[(String, f32)],
        style: Style,
        named: &[usize],
    ) -> Option<Vec<(String, f32)>> {
        let months: Vec<usize> = labels
            .iter()
            .map(|(l, _)| month_name(l))
            .collect::<Option<_>>()?;
        if months.len() < 2 {
            return None;
        }
        // Each label's span, moved in to stay on the card as it is drawn.
        let spans: Vec<(f32, f32)> = labels
            .iter()
            .map(|(l, x)| {
                let half = self.width_of(l, style) / 2.0;
                let x = x.min(self.left + self.width - half).max(self.left + half);
                (x - half, x + half)
            })
            .collect();
        let fit = |keep: &[bool]| {
            let kept: Vec<&(f32, f32)> = spans
                .iter()
                .zip(keep)
                .filter_map(|(s, k)| k.then_some(s))
                .collect();
            kept.windows(2).all(|w| w[0].1 + LABEL_GAP <= w[1].0)
        };
        let keep = month_keep(&months, named, fit);
        Some(
            labels
                .iter()
                .zip(keep)
                .filter(|(_, k)| *k)
                .map(|(l, _)| l.clone())
                .collect(),
        )
    }

    /// Labels under the plot, thinned so none overlap, or for a waterfall's
    /// steps wrapped or cut and a middle category name cut (ADR-139), for
    /// the axis `under` names. Returns the height they take below `plot_bottom`.
    #[allow(clippy::too_many_lines)] // Set, cut, thinned and drawn left to right.
    fn bottom_labels(&mut self, labels: &[(String, f32)], plot_bottom: f32, under: Under) -> f32 {
        let style = self.label_style();
        let read = self.readable_labels(labels, under);
        // Each label's day and date, for a time on a run over several days.
        let days: Vec<Option<(i64, String)>> = read.iter().flatten().map(|t| t.2.clone()).collect();
        let read: Option<Vec<(String, f32)>> =
            read.map(|r| r.into_iter().map(|(l, x, _)| (l, x)).collect());
        let labels = read.as_deref().unwrap_or(labels);
        let names: Vec<String> = labels.iter().map(|(l, _)| l.clone()).collect();
        // Each label's lines. A waterfall step's name is never left out: it
        // keeps within its column, wrapped onto a second line or cut with an
        // ellipsis where it is too wide (ADR-139). Any other label, and every
        // step's where the columns are too narrow for that, is one line,
        // thinned below.
        let steps = if under == Under::Steps {
            self.step_names(labels, style)
        } else {
            None
        };
        let lines: Vec<Vec<String>> = steps.unwrap_or_else(|| {
            self.fit_all(&names, style, LABEL_SHARE)
                .into_iter()
                .map(|l| vec![l])
                .collect()
        });
        let labels: Vec<(Vec<String>, f32)> = lines
            .into_iter()
            .zip(labels.iter().map(|(_, x)| *x))
            .collect();
        let lead = (style.size * NOTE_LEADING).round();
        // A value axis keeps every n-th tick, n set by the widest, so its
        // step stays even.
        let every = if under == Under::Values && labels.len() > 1 {
            self.every_nth(
                labels.iter().flat_map(|(l, _)| l).map(String::as_str),
                style,
                labels[1].1 - labels[0].1,
            )
        } else {
            1
        };
        let baseline =
            plot_bottom + self.t.marks.label_padding + X_LABEL_NUDGE + (TOP * style.size).round();
        // Each label is drawn when it clears the one drawn before it by
        // 8 px, so a long name hides only its own neighbours. A label wider
        // than the band beside the card's edge moves in to stay on the card
        // first. A middle category name is cut to the room its neighbours
        // leave first, as a waterfall step's is (ADR-139), so it is left out
        // only where that room cannot hold `LEAST_CUT` letters and an
        // ellipsis.
        let halves: Vec<f32> = labels
            .iter()
            .map(|(lines, _)| {
                lines
                    .iter()
                    .map(|l| self.width_of(l, style))
                    .fold(0.0, f32::max)
                    / 2.0
            })
            .collect();
        // Steps' names fit their columns by construction (a half pixel for
        // rounding). Where the columns are too narrow for that, the steps'
        // names are thinned, but never the total's: the others keep clear of
        // it.
        // The total's name, placed first, is always drawn (ADR-135).
        let steps = under == Under::Steps;
        // Category names as written, not periods, dates or times, are cut.
        let names_cut = matches!(under, Under::Bands | Under::YearOnce) && read.is_none();
        let (slack, closing) = match (labels.last(), halves.last()) {
            (Some((_, x)), Some(&half)) if steps => {
                let x = x.min(self.left + self.width - half).max(self.left + half);
                (0.5, x - half)
            }
            _ => (0.0, f32::INFINITY),
        };
        let mut drawn_to = f32::NEG_INFINITY;
        let mut drawn: Vec<(String, f32)> = Vec::new();
        let mut shown: Vec<Vec<String>> = Vec::new();
        let count = labels.len();
        // A time is written as its date where it is the first drawn on its
        // day, so each day drawn shows its date once.
        let mut day_drawn = None;
        for (i, ((lines, x), &half)) in labels.iter().zip(&halves).enumerate().step_by(every) {
            let day = days.get(i).and_then(Option::as_ref);
            let date = day
                .filter(|(d, _)| day_drawn != Some(*d))
                .map(|(_, date)| vec![date.clone()]);
            let half = date
                .as_ref()
                .map_or(half, |d| self.width_of(&d[0], style) / 2.0);
            let lines = date.as_ref().unwrap_or(lines);
            let cut = (names_cut && 0 < i && i + 1 < count && !written_period(&names[i]))
                .then(|| self.cut_to_room(&names[i], &labels, &halves, i, drawn_to, style))
                .flatten();
            let (lines, half) = match &cut {
                Some(one) => (one, self.width_of(&one[0], style) / 2.0),
                None => (lines, half),
            };
            let x = x.min(self.left + self.width - half).max(self.left + half);
            let kept = steps && i + 1 == count;
            if !kept
                && (x - half + slack < drawn_to + LABEL_GAP
                    || x + half + LABEL_GAP > closing + slack)
            {
                continue;
            }
            if let Some((d, _)) = day {
                day_drawn = Some(*d);
            }
            drawn_to = x + half;
            drawn.push((names[i].clone(), x));
            shown.push(lines.clone());
        }
        if names_cut {
            self.show_alike_apart(&drawn, &mut shown, style, LEAST_CUT);
        }
        let mut most = 1;
        for ((_, x), lines) in drawn.iter().zip(&shown) {
            most = most.max(lines.len());
            for (k, line) in lines.iter().enumerate() {
                let muted = (Emphasis::Muted, self.pal.muted);
                self.text(
                    Part::AxisLabel,
                    line.clone(),
                    *x,
                    baseline + f(k) * lead,
                    style,
                    Anchor::Middle,
                    muted,
                );
            }
        }
        self.t.marks.label_padding + style.size + f(most - 1) * lead
    }

    /// The middle category name `name`, the `i`-th of `labels` as set with
    /// its `halves`, cut with an ellipsis as a waterfall step's is
    /// (ADR-139) to the room between the label drawn before it, ending at
    /// `drawn_to`, and the next. The next is reckoned at most its even
    /// share, the step between two columns less the 8 px gap, as it is cut
    /// in turn, unless it is the last, which is not cut and keeps its move in
    /// from the card's edge. `None` where the name as set fits that room, or
    /// where the room cannot hold [`LEAST_CUT`] letters and an ellipsis,
    /// which leaves the name to the 8 px check.
    fn cut_to_room(
        &self,
        name: &str,
        labels: &[(Vec<String>, f32)],
        halves: &[f32],
        i: usize,
        drawn_to: f32,
        style: Style,
    ) -> Option<Vec<String>> {
        let (lo, hi) = (self.left, self.left + self.width);
        let cap = self.width * LABEL_SHARE;
        let share = labels
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).abs() - LABEL_GAP)
            .fold(cap, f32::min);
        let (x, next, next_half) = (labels[i].1, labels[i + 1].1, halves[i + 1]);
        let next_left = if i + 2 == labels.len() {
            next.min(hi - next_half).max(lo + next_half) - next_half
        } else {
            next - next_half.min(share / 2.0)
        };
        let from = drawn_to.max(lo - LABEL_GAP) + LABEL_GAP;
        let room = (2.0 * (x - from).min(next_left - LABEL_GAP - x)).min(cap);
        if 2.0 * halves[i] <= room {
            return None;
        }
        let chars: Vec<char> = name.chars().collect();
        let one = self.fit_end(&chars, style, room);
        (letters(&one) >= LEAST_CUT).then(|| vec![one])
    }

    /// The n for which every n-th of `labels`, set `step` apart, is drawn
    /// with the widest clear of its neighbour, so the step stays even.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A small positive count.
    fn every_nth<'a>(
        &self,
        labels: impl IntoIterator<Item = &'a str>,
        style: Style,
        step: f32,
    ) -> usize {
        let widest = labels
            .into_iter()
            .map(|l| self.width_of(l, style))
            .fold(0.0, f32::max);
        ((widest + LABEL_GAP) / step.abs().max(1.0)).ceil().max(1.0) as usize
    }

    /// Each waterfall step's name, and the total's, as lines that keep on
    /// the card and clear of each other (ADR-139). Every name first gets an
    /// even share: the step between two columns less the gap between labels.
    /// The total's name is set first, and may take the room of the step
    /// before it down to one letter and an ellipsis. A step's name cut or
    /// wrapped in its share, or too wide beside the total's, then takes the
    /// room its neighbours leave, from left to right, and the total's goes
    /// back on one line where the room beside it then holds it. Names cut
    /// so that two read alike show instead where they differ, on one line,
    /// where the room their neighbours then leave holds that.
    /// The total's name is cut with an ellipsis only where even the most
    /// room it may take is too narrow for it. `None` where the columns are
    /// too narrow for each to hold even one letter and an ellipsis.
    fn step_names(&self, labels: &[(String, f32)], style: Style) -> Option<Vec<Vec<String>>> {
        let (lo, hi) = (self.left, self.left + self.width);
        let cap = self.width * LABEL_SHARE;
        let share = labels
            .windows(2)
            .map(|w| (w[1].1 - w[0].1).abs() - LABEL_GAP)
            .fold(cap, f32::min);
        let wide = |lines: &[String]| {
            lines
                .iter()
                .map(|l| self.width_of(l, style))
                .fold(0.0, f32::max)
        };
        // The widest a name centred on `x` may be between `from` and `to`.
        let within = |x: f32, from: f32, to: f32| (2.0 * (x - from).min(to - x)).min(cap);
        let n = labels.len();
        let (last, x_last) = labels.last()?;
        // The total's name first. Where its share cuts it, it takes the
        // least more room that sets it whole, wrapped before on one line, up
        // to what leaves the step before it its first whole character
        // (`least_cut`) and an ellipsis.
        let from = labels.len().checked_sub(2).map_or(lo, |j| {
            let (name, x) = &labels[j];
            let chars: Vec<char> = name.trim().chars().collect();
            let one_letter = match least_cut(&chars) {
                0 => String::new(),
                end => format!("{}…", chars[..end].iter().collect::<String>()),
            };
            x + self.width_of(&one_letter, style) / 2.0 + LABEL_GAP
        });
        // Kept on the card, it may sit in from its column's centre.
        let fair = share.min(cap).min(hi - lo);
        let most = (hi - from).min(2.0 * (x_last - from)).min(cap).max(fair);
        let two = self.two_lines(last, style).map_or(fair, |two| wide(&two));
        let room = [fair, two, self.width_of(last, style)]
            .into_iter()
            .filter(|r| (fair..=most).contains(r))
            .find(|&r| self.step_lines(last, style, r).join(" ") == *last)
            .unwrap_or(most);
        let total = self.step_lines(last, style, room);
        let mut lines: Vec<Vec<String>> = labels[..n - 1]
            .iter()
            .map(|(name, x)| self.step_lines(name, style, share.min(within(*x, lo, hi))))
            .chain([total])
            .collect();
        let whole = |lines: &[String], name: &str| lines.len() == 1 && lines[0] == name;
        // Where the total's name starts, moved in to stay on the card.
        let total_left = |lines: &[Vec<String>]| {
            let w = wide(&lines[n - 1]);
            x_last.min(hi - w / 2.0) - w / 2.0
        };
        for i in 0..n - 1 {
            let (name, x) = &labels[i];
            let to = if i + 2 == n {
                total_left(&lines) - LABEL_GAP
            } else {
                labels[i + 1].1 - wide(&lines[i + 1]) / 2.0 - LABEL_GAP
            };
            if whole(&lines[i], name) && x + wide(&lines[i]) / 2.0 <= to {
                continue;
            }
            let from = match i.checked_sub(1) {
                Some(j) => labels[j].1 + wide(&lines[j]) / 2.0 + LABEL_GAP,
                None => lo,
            };
            lines[i] = self.step_lines(name, style, within(*x, from, to));
        }
        self.show_alike_apart(labels, &mut lines, style, 1);
        // The total's name, wrapped or cut while the steps' names were still
        // to be set, goes back whole on one line where the room the step
        // before it leaves now holds it.
        if !whole(&lines[n - 1], last) {
            let w = self.width_of(last, style);
            let from = n
                .checked_sub(2)
                .map_or(lo, |j| labels[j].1 + wide(&lines[j]) / 2.0 + LABEL_GAP);
            if w <= cap && x_last.min(hi - w / 2.0) - w / 2.0 >= from {
                lines[n - 1] = vec![last.clone()];
            }
        }
        // Half a pixel for rounding.
        let clear = (0..n - 1).all(|i| {
            let (x, half) = (labels[i].1, wide(&lines[i]) / 2.0);
            let next = if i + 2 == n {
                total_left(&lines)
            } else {
                labels[i + 1].1 - wide(&lines[i + 1]) / 2.0
            };
            x - half >= lo - 0.5 && x + half + LABEL_GAP <= next + 0.5
        }) && total_left(&lines) + wide(&lines[n - 1]) <= hi + 0.5;
        clear.then_some(lines)
    }

    /// Each waterfall step's or category name cut so that it reads as
    /// another's shows instead where it differs, on one line, within the
    /// room its neighbours leave as they are now set (ADR-139). Where that
    /// room is too narrow for it, or it would show fewer than `least`
    /// letters, the cut text stays, so showing the difference never costs a
    /// name or leaves one unreadable. A waterfall's step (`least` 1) also
    /// keeps its cut text where the difference would show fewer letters
    /// (`…h` for `Revenue growth`); a category name shows where it differs
    /// wherever that keeps `least` letters, so two never read alike there.
    fn show_alike_apart(
        &self,
        labels: &[(String, f32)],
        lines: &mut [Vec<String>],
        style: Style,
        least: usize,
    ) {
        let (lo, hi) = (self.left, self.left + self.width);
        let cap = self.width * LABEL_SHARE;
        let n = labels.len();
        let wide = |lines: &[String]| {
            lines
                .iter()
                .map(|l| self.width_of(l, style))
                .fold(0.0, f32::max)
        };
        for i in 0..n {
            let (name, x) = &labels[i];
            if lines[i].join(" ") == *name {
                continue;
            }
            let chars: Vec<char> = name.chars().collect();
            let Some(d) = (0..n)
                .filter(|&j| labels[j].0 != *name && lines[j] == lines[i])
                .map(|j| {
                    chars
                        .iter()
                        .zip(labels[j].0.chars())
                        .take_while(|(a, b)| **a == *b)
                        .count()
                })
                .max()
            else {
                continue;
            };
            let from = i
                .checked_sub(1)
                .map_or(lo, |j| labels[j].1 + wide(&lines[j]) / 2.0 + LABEL_GAP);
            let room = if i + 1 == n {
                // The total's name may sit in from its column's centre.
                (hi - from).min(2.0 * (x - from)).min(cap)
            } else {
                let to = if i + 2 == n {
                    let w = wide(&lines[n - 1]);
                    labels[n - 1].1.min(hi - w / 2.0) - w / 2.0 - LABEL_GAP
                } else {
                    labels[i + 1].1 - wide(&lines[i + 1]) / 2.0 - LABEL_GAP
                };
                // The widest a name centred on `x` may be between `from`
                // and `to`.
                (2.0 * (x - from).min(to - x)).min(cap)
            };
            let apart = self.fit_around(&chars, d, style, room);
            let fewest = if least > 1 {
                least
            } else {
                letters(&lines[i].concat()).max(1)
            };
            if letters(&apart) >= fewest && self.width_of(&apart, style) <= room {
                lines[i] = vec![apart];
            }
        }
    }

    /// A waterfall step's name within `room`: whole on one line; else split
    /// between words onto two lines that fit, the most even split first;
    /// else as many words as fit, then the rest cut with an ellipsis; else,
    /// when not even its first word fits, cut with an ellipsis on one line.
    /// It keeps at least its first character, so no step goes unnamed.
    fn step_lines(&self, name: &str, style: Style, room: f32) -> Vec<String> {
        let fits = |s: &str| self.width_of(s, style) <= room;
        if fits(name) {
            return vec![name.to_string()];
        }
        if let Some(two) = self
            .two_lines(name, style)
            .filter(|two| two.iter().all(|l| fits(l)))
        {
            return two;
        }
        let words: Vec<&str> = name.split_whitespace().collect();
        let first = (1..words.len())
            .take_while(|&k| fits(&words[..k].join(" ")))
            .last();
        if let Some(k) = first {
            let rest: Vec<char> = words[k..].join(" ").chars().collect();
            let second = self.fit_end(&rest, style, room);
            if second.chars().count() > 1 {
                return vec![words[..k].join(" "), second];
            }
        }
        let chars: Vec<char> = name.trim().chars().collect();
        let letter: String = chars[..least_cut(&chars)].iter().collect();
        if letter.is_empty() {
            return vec![name.to_string()];
        }
        let one = self.fit_end(&chars, style, room);
        if one.chars().count() > 1 {
            vec![one]
        } else {
            vec![self.fit_end(&chars, style, self.width_of(&format!("{letter}…"), style))]
        }
    }

    /// The intent's axis title, centred under the value axis from `left` to
    /// `right` with its top at `top`, as the gallery titles a minutes or
    /// thousands axis. Returns the height it takes, 0 with no title.
    fn axis_title(&mut self, (left, right): (f32, f32), top: f32) -> f32 {
        let Some(title) = self.intent.axis.clone() else {
            return 0.0;
        };
        let style = Style::new(self.t.text.label_size, AXIS_TITLE_WEIGHT);
        let chars: Vec<char> = title.chars().collect();
        let shown = self.fit_end(&chars, style, self.width);
        let half = self.width_of(&shown, style) / 2.0;
        let x = f32::midpoint(left, right)
            .min(self.left + self.width - half)
            .max(self.left + half);
        let baseline = top + AXIS_TITLE_GAP + (TOP * style.size).round();
        let muted = (Emphasis::Muted, self.pal.muted);
        self.text(
            Part::AxisLabel,
            shown,
            x,
            baseline,
            style,
            Anchor::Middle,
            muted,
        );
        AXIS_TITLE_GAP + style.size
    }

    /// The tick format for an axis: the measure's unit, and whole
    /// thousands written compact.
    fn tick_format(&self, values: &[f64], unit: bool) -> NumberFormat {
        NumberFormat::for_ticks(values).with_unit(if unit { self.intent.unit } else { None })
    }

    /// Horizontal gridlines and tick labels on the left, about one tick per
    /// `tick_spacing`, or `count` ticks when given.
    fn y_axis(&mut self, scale: &Linear, count: Option<f32>, left: f32, right: f32) {
        self.y_axis_with(scale, count, (left, right), true);
    }

    /// [`Ctx::y_axis`], its ticks carrying the measure's unit when `unit`:
    /// a histogram's counts do not.
    fn y_axis_with(
        &mut self,
        scale: &Linear,
        count: Option<f32>,
        (left, right): (f32, f32),
        unit: bool,
    ) {
        let style = self.label_style();
        let count = count
            .unwrap_or_else(|| ((scale.r0 - scale.r1).abs() / self.t.marks.tick_spacing).ceil());
        let values = ticks(
            scale.d0.min(scale.d1),
            scale.d0.max(scale.d1),
            f64::from(count),
        );
        let nf = self.tick_format(&values, unit);
        for v in values {
            let y = scale.map(v);
            let grid = Shape::Line {
                points: vec![(left, y), (right, y)],
                width: self.t.marks.grid_width,
            };
            self.items
                .push(Item::new(Part::Grid, grid, Emphasis::Grid, self.pal.grid));
            let muted = (Emphasis::Muted, self.pal.muted);
            let x = left - self.t.marks.label_padding;
            self.text(
                Part::AxisLabel,
                nf.format(v),
                x,
                y + (MIDDLE * style.size).round(),
                style,
                Anchor::End,
                muted,
            );
        }
        self.y_axis = true;
    }

    fn tick_label_width(&self, lo: f64, hi: f64, count: f32) -> f32 {
        self.tick_label_width_with(lo, hi, count, true)
    }

    /// [`Ctx::tick_label_width`] for ticks that carry the unit when `unit`.
    fn tick_label_width_with(&self, lo: f64, hi: f64, count: f32, unit: bool) -> f32 {
        let style = self.label_style();
        let values = ticks(lo, hi, f64::from(count));
        let nf = self.tick_format(&values, unit);
        values
            .iter()
            .map(|v| self.width_of(&nf.format(*v), style))
            .fold(0.0, f32::max)
    }

    /// A log scale's ticks over `lo` to `hi`, the exponents of its
    /// domain, about one per `tick_spacing` of `height`: each power of
    /// ten's exponent and its label, written on its own (ADR-164).
    fn log_tick_labels(&self, lo: f64, hi: f64, height: f32) -> Vec<(f64, String)> {
        let count = (height / self.t.marks.tick_spacing).ceil();
        log_ticks(lo, hi, f64::from(count))
            .into_iter()
            .map(|e| {
                let v = 10_f64.powf(e);
                let label = NumberFormat::for_power(v)
                    .with_unit(self.intent.unit)
                    .format(v);
                (e, label)
            })
            .collect()
    }

    /// The width of a log scale's widest tick label ([`Ctx::log_tick_labels`]).
    fn log_tick_label_width(&self, lo: f64, hi: f64, height: f32) -> f32 {
        let style = self.label_style();
        self.log_tick_labels(lo, hi, height)
            .iter()
            .map(|(_, l)| self.width_of(l, style))
            .fold(0.0, f32::max)
    }

    /// Gridlines and tick labels on the left at a log scale's powers of
    /// ten; `scale` maps exponents to the plot's height.
    fn log_y_axis(&mut self, scale: &Linear, left: f32, right: f32) {
        let style = self.label_style();
        let height = (scale.r0 - scale.r1).abs();
        for (e, label) in self.log_tick_labels(scale.d0, scale.d1, height) {
            let y = scale.map(e);
            let grid = Shape::Line {
                points: vec![(left, y), (right, y)],
                width: self.t.marks.grid_width,
            };
            self.items
                .push(Item::new(Part::Grid, grid, Emphasis::Grid, self.pal.grid));
            let muted = (Emphasis::Muted, self.pal.muted);
            self.text(
                Part::AxisLabel,
                label,
                left - self.t.marks.label_padding,
                y + (MIDDLE * style.size).round(),
                style,
                Anchor::End,
                muted,
            );
        }
        self.y_axis = true;
    }

    /// The line under a log scale's plot that says so, as the axis title
    /// sits: the x axis's name where it has one, then the measure,
    /// `Epoch · loss on a log scale` (ADR-164). Returns its height.
    fn log_title(&mut self, (left, right): (f32, f32), top: f32, x_named: bool) -> f32 {
        let y = if self.intent.y_measures.is_empty() {
            shown_column(self.intent, "y").unwrap_or_default()
        } else {
            shown_measures(self.intent)
        };
        let measure = if y.is_empty() {
            "log scale".to_string()
        } else {
            format!("{y} on a log scale")
        };
        let x = shown_column(self.intent, "x").filter(|x| x_named && !x.is_empty());
        let words = match x {
            Some(x) => format!("{x} \u{b7} {measure}"),
            None => measure,
        };
        let mut chars: Vec<char> = words.chars().collect();
        if let Some(first) = chars.first_mut() {
            *first = first.to_uppercase().next().unwrap_or(*first);
        }
        let style = Style::new(self.t.text.label_size, AXIS_TITLE_WEIGHT);
        let shown = self.fit_end(&chars, style, self.width);
        let half = self.width_of(&shown, style) / 2.0;
        let x = f32::midpoint(left, right)
            .min(self.left + self.width - half)
            .max(self.left + half);
        let baseline = top + AXIS_TITLE_GAP + (TOP * style.size).round();
        let muted = (Emphasis::Muted, self.pal.muted);
        self.text(
            Part::AxisLabel,
            shown,
            x,
            baseline,
            style,
            Anchor::Middle,
            muted,
        );
        AXIS_TITLE_GAP + style.size
    }

    /// Legend rows from `y` (their top), wrapped to the card's width.
    /// Returns their height.
    fn legend(&mut self, entries: &[(String, (Emphasis, Rgba))], y: f32) -> f32 {
        self.legend_with(entries, y, false)
    }

    /// Legend rows as [`Ctx::legend`] sets them, with square swatches when
    /// `square`, as the gallery's share bars key their segments.
    fn legend_with(&mut self, entries: &[(String, (Emphasis, Rgba))], y: f32, square: bool) -> f32 {
        let swatch = if square {
            Swatch::Square
        } else {
            Swatch::Circle
        };
        let entries: Vec<(String, (Emphasis, Rgba), Swatch)> = entries
            .iter()
            .map(|(l, c)| (l.clone(), *c, swatch))
            .collect();
        self.legend_swatches(&entries, y)
    }

    /// Legend rows as [`Ctx::legend`] sets them, each entry keyed by its
    /// own swatch: a line beside columns keys as a short stroke.
    fn legend_swatches(&mut self, entries: &[(String, (Emphasis, Rgba), Swatch)], y: f32) -> f32 {
        let style = Style::new(self.t.text.legend_size, 400);
        let r = self.t.marks.legend_swatch / 2.0;
        let (start, end) = (self.left + PAD, self.left + self.width - PAD);
        let row = self.t.marks.legend_height;
        let mut x = start;
        let mut mid = y + row / 2.0 - 4.0;
        let mut height = row;
        let names: Vec<String> = entries.iter().map(|(l, _, _)| l.clone()).collect();
        let names = self.fit_all(&names, style, LABEL_SHARE);
        for (label, (_, (e, c), kind)) in names.into_iter().zip(entries) {
            let text_w = self.width_of(&label, style);
            let key_w = match kind {
                Swatch::Line => LINE_SWATCH,
                Swatch::Circle | Swatch::Square => 2.0 * r,
            };
            if x > start && x + key_w + 5.0 + text_w > end {
                x = start;
                mid += row;
                height += row;
            }
            let swatch = match kind {
                Swatch::Square => Shape::Rect {
                    rect: Rect::from_xywh(x, mid - r, 2.0 * r, 2.0 * r),
                    radius: 0.0,
                    corners: Corners::All,
                },
                Swatch::Circle => Shape::Circle {
                    cx: x + r,
                    cy: mid,
                    r,
                },
                Swatch::Line => Shape::Line {
                    points: vec![(x, mid), (x + LINE_SWATCH, mid)],
                    width: self.t.marks.line_width,
                },
            };
            self.items.push(Item::new(Part::Legend, swatch, *e, *c));
            x += key_w + 5.0;
            let muted = (Emphasis::Muted, self.pal.muted);
            self.text(
                Part::Legend,
                label,
                x,
                mid + (MIDDLE * style.size).round(),
                style,
                Anchor::Start,
                muted,
            );
            x += text_w + self.t.marks.legend_gap;
        }
        height
    }
}

/// How a legend entry keys its mark.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Swatch {
    /// A dot, for lines and columns.
    Circle,
    /// A square, as the gallery's share bars key their segments.
    Square,
    /// A short stroke, for a line beside columns.
    Line,
}

/// A line's legend stroke, as long as two swatches are wide.
const LINE_SWATCH: f32 = 14.0;

/// The axis a row of labels under the plot names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Under {
    /// One category per band.
    Bands,
    /// One category per band, whose months of one year write that year on
    /// the first label alone, as a bar-line's do (ADR-159).
    YearOnce,
    /// One waterfall step per band, the last the total, each of which is
    /// named: a name wider than its band wraps or is cut, never left out
    /// (ADR-139), and the total's is drawn first and never thinned out
    /// (ADR-135).
    Steps,
    /// Points in time, whose months thin to a calendar step.
    Points,
    /// Ticks on a value axis.
    Values,
}

/// From this many lines every line beside a named one takes the one
/// context grey (ADR-257).
const ONE_GREY_FROM: usize = 5;

/// How one series is coloured (ADR-240).
#[derive(Clone, Copy, PartialEq, Eq)]
enum SeriesColor {
    /// Named by the highlight: the accent, or red for a bad tone.
    Named,
    /// A line beside a named line: the sibling of the categorical slot it
    /// would fill at two to four lines, or the one context grey from five
    /// (ADR-257); a theme without them keeps the k-th context grey, the
    /// last for every line past the list (K1, ADR-047).
    Rest(usize),
    /// The i-th categorical colour (K6): with nothing named, a series takes
    /// its place in order; beside a named series, the k-th unnamed series
    /// takes the slot after the accent, `Series(k)` (ADR-240).
    Series(usize),
}

impl SeriesColor {
    /// The colour drawn. An index past the series limit wraps; validation
    /// refuses the colour it then shares.
    fn resolve(self, pal: &Palette, tone: Tone) -> (Emphasis, Rgba) {
        match self {
            SeriesColor::Named if tone == Tone::Bad => (Emphasis::Bad, pal.bad),
            SeriesColor::Named => (Emphasis::Accent, pal.accent),
            SeriesColor::Rest(k) => {
                let k = k.min(pal.context.len() - 1);
                (Emphasis::Context(k), pal.context[k])
            }
            SeriesColor::Series(i) => {
                let i = i % pal.series;
                (Emphasis::Series(i), pal.categorical[i])
            }
        }
    }

    /// [`SeriesColor::resolve`] for one of `lines` series (ADR-257): beside a
    /// named line, from [`ONE_GREY_FROM`] lines every other line takes the
    /// theme's one context grey, and below that the k-th unnamed line takes the
    /// sibling of the categorical slot it would fill, `k + 1`; a theme without
    /// those colours keeps the ordered context greys.
    fn resolve_among(self, pal: &Palette, tone: Tone, lines: usize) -> (Emphasis, Rgba) {
        if let SeriesColor::Rest(k) = self {
            if lines >= ONE_GREY_FROM {
                if let Some(g) = pal.context_grey {
                    return (Emphasis::ContextGrey, g);
                }
            } else if !pal.siblings.is_empty() {
                let i = (k + 1) % pal.series;
                return (Emphasis::Sibling(i), pal.siblings[i]);
            }
        }
        self.resolve(pal, tone)
    }
}

/// Each series' colour, given which the highlight names (ADR-240). Side-by-
/// side series, filled as areas (stacks, groups, shares, a bar-line's
/// columns), keep their categorical order when nothing is named; beside a
/// named series the k-th unnamed series takes `Series(k)`, the slot after
/// the accent. Lines beside a named line take their sibling colours at two
/// to four lines and the one context grey from five (ADR-257), and with
/// nothing named the categorical order.
fn series_scheme(named: &[bool], filled: bool) -> Vec<SeriesColor> {
    let any = named.iter().any(|b| *b);
    let mut unnamed = 0usize;
    named
        .iter()
        .enumerate()
        .map(|(i, is_named)| {
            if !any {
                SeriesColor::Series(i)
            } else if *is_named {
                SeriesColor::Named
            } else {
                unnamed += 1;
                if filled {
                    SeriesColor::Series(unnamed)
                } else {
                    SeriesColor::Rest(unnamed - 1)
                }
            }
        })
        .collect()
}

/// Refuses a series colouring in which two series draw alike, unless both
/// are lines beside a named line, which share the last context grey past
/// the list (ADR-003: never a silently wrong chart). A bar-line's line
/// always takes one categorical slot after its columns, named or not
/// (ADR-240), so its columns tell one fewer apart than `pal.series`.
fn distinct_series_colours(
    form: &Form,
    named: &[bool],
    filled: bool,
    pal: &Palette,
    tone: Tone,
) -> Result<(), IntentError> {
    let line = line_colours(form);
    let mut scheme = series_scheme(named, filled);
    for k in 0..line {
        scheme.push(SeriesColor::Series(named.len() + k));
    }
    let drawn: Vec<Rgba> = scheme
        .iter()
        .map(|s| s.resolve_among(pal, tone, named.len()).1)
        .collect();
    let rest: Vec<usize> = (0..scheme.len())
        .filter(|&i| matches!(scheme[i], SeriesColor::Rest(_)))
        .collect();
    let slot = |c: &SeriesColor| match *c {
        SeriesColor::Named => 0,
        SeriesColor::Series(i) => i % pal.series,
        SeriesColor::Rest(_) => usize::MAX,
    };
    let mut kept: Vec<usize> = Vec::new();
    for (j, colour) in scheme.iter().enumerate() {
        if matches!(colour, SeriesColor::Rest(_)) {
            continue;
        }
        // Side-by-side series count categorical slots: the named series
        // holds the accent's slot even when a bad finding paints it red.
        let earlier = if filled {
            kept.iter()
                .copied()
                .find(|&i| slot(&scheme[i]) == slot(colour))
        } else {
            kept.iter()
                .chain(&rest)
                .copied()
                .find(|&i| drawn[i] == drawn[j])
        };
        kept.push(j);
        let Some(earlier) = earlier else {
            continue;
        };
        let count = |f: fn(&SeriesColor) -> bool| scheme.iter().filter(|s| f(s)).count();
        return Err(
            if matches!(
                (&scheme[earlier], colour),
                (SeriesColor::Named, SeriesColor::Named)
            ) {
                IntentError::new(
                    "highlight",
                    format!(
                        "{} series named on {}, only 1 can take the accent",
                        count(|s| *s == SeriesColor::Named),
                        form.name
                    ),
                    "name one, or drop highlight to give each series its own colour",
                )
            } else {
                IntentError::new(
                    "fields.series",
                    format!(
                        "{} distinct values, at most {} can be told apart",
                        named.len(),
                        pal.series - line
                    ),
                    format!(
                        "keep the top {} and group the rest as Other, or pick another form",
                        pal.series - 1 - line
                    ),
                )
            },
        );
    }
    Ok(())
}

/// The series colours a form's own line takes after its series': bar-line's
/// line is drawn in the next one, so its columns tell one fewer apart
/// (ADR-159, ADR-240).
fn line_colours(form: &Form) -> usize {
    usize::from(form.layout == Layout::BarLine)
}

/// The refusal of a wide card whose `fields.y` list names more measures than
/// its form tells apart. It is keyed on the list the model sent and says
/// what to keep there: the model sent no `fields.series`, cannot add one
/// beside a list, and cannot group measure columns as Other. `n` is the
/// list as sent: a measure with no numbers is one the model listed, though
/// bar-line draws no column for it. A highlight no longer changes the
/// count: a bar-line's line always uses one slot (ADR-240).
fn too_many_measures(form: &Form, n: usize, pal: &Palette) -> IntentError {
    let (problem, fix) = if form.layout == Layout::Multiples {
        let most = multiples::MAX_PANELS;
        (
            format!(
                "lists {n} measure columns, more than form {} draws ({most})",
                form.name
            ),
            format!("keep at most {most} measure columns in the list, or use multi-line"),
        )
    } else {
        let most = pal.series - line_colours(form);
        (
            format!("lists {n} measure columns, at most {most} can be told apart"),
            format!("keep at most {most} measure columns in the list, or pick another form"),
        )
    };
    IntentError::new("fields.y", problem, fix)
}

/// The series of a two-role chart, their colours from [`series_scheme`]
/// and which the highlight names; lines beside a named line take their
/// siblings or the one context grey (ADR-257). On a card with series hidden
/// ([`Ctx::all`]), each series takes the colour it has among every series of
/// the card drawn with them all, by its name and not by its place among
/// those left, so hiding one never recolours another (ADR-214); a name
/// that card lists as no series (bar-line's line) comes after its series.
fn series_colors(c: &Ctx, series: &[String], filled: bool) -> (Vec<(Emphasis, Rgba)>, Vec<bool>) {
    let hl: Vec<bool> = series.iter().map(|s| c.is_highlight(s)).collect();
    let Some(all) = c.all else {
        let lines = series.len();
        let colors = series_scheme(&hl, filled)
            .into_iter()
            .map(|colour| colour.resolve_among(c.pal, c.intent.claim.tone, lines))
            .collect();
        return (colors, hl);
    };
    // In the order the layout lists them: bump, like bar-line, lists only
    // series that hold a value.
    let mut every: Vec<String> = Vec::new();
    if let Some(sc) = all.column("series") {
        let y = all
            .column("y")
            .filter(|_| matches!(c.form.layout, Layout::BarLine | Layout::Bump));
        for row in &all.table.rows {
            let l = row[sc].label();
            if y.is_none_or(|y| row[y].number().is_some()) && !every.contains(&l) {
                every.push(l);
            }
        }
    }
    for s in series {
        if !every.contains(s) {
            every.push(s.clone());
        }
    }
    let named: Vec<bool> = every.iter().map(|s| all.highlight.contains(s)).collect();
    let scheme = series_scheme(&named, filled);
    let lines = every.len();
    let colors = series
        .iter()
        .map(|s| {
            let i = every.iter().position(|n| n == s).unwrap_or(0);
            scheme[i].resolve_among(c.pal, all.claim.tone, lines)
        })
        .collect();
    (colors, hl)
}

/// A value sum and the rows it came from, per (x, series) or (series, x).
type Cells = Vec<Vec<Option<(f64, Vec<usize>)>>>;

/// Value sums per (x, series).
fn cells(c: &Ctx, xs: &[String], series: &[String]) -> Cells {
    let (xc, yc, sc) = (
        c.col("x").unwrap_or(0),
        c.col("y").unwrap_or(0),
        c.col("series").unwrap_or(0),
    );
    let mut out = vec![vec![None; series.len()]; xs.len()];
    for (r, row) in c.intent.table.rows.iter().enumerate() {
        let Some(v) = row[yc].number() else { continue };
        let xi = xs.iter().position(|l| *l == row[xc].label()).unwrap_or(0);
        let si = series
            .iter()
            .position(|l| *l == row[sc].label())
            .unwrap_or(0);
        let cell: &mut (f64, Vec<usize>) = out[xi][si].get_or_insert((0.0, Vec::new()));
        cell.0 += v;
        cell.1.push(r);
    }
    out
}

/// [`spread`] keeping the labels whose ids `fixed` lists where they are:
/// the others are pushed apart round them, above and below, at least `gap`
/// apart, centre to centre (ADR-257). Where they cannot all stand between
/// `top` and `bottom` that way, or the fixed ones stand closer than `gap`,
/// every label is spread as [`spread`] does.
fn spread_round(ys: &mut [(usize, f32)], fixed: &[usize], gap: f32, (top, bottom): (f32, f32)) {
    if !ys.iter().any(|(id, _)| fixed.contains(id)) {
        spread(ys, gap, (top, bottom));
        return;
    }
    let input = ys.to_vec();
    ys.sort_by(|a, b| a.1.total_cmp(&b.1));
    for i in 1..ys.len() {
        if !fixed.contains(&ys[i].0) {
            ys[i].1 = ys[i].1.max(ys[i - 1].1 + gap);
        }
    }
    for i in (0..ys.len().saturating_sub(1)).rev() {
        if !fixed.contains(&ys[i].0) {
            ys[i].1 = ys[i].1.min(ys[i + 1].1 - gap);
        }
    }
    let held = ys.iter().all(|(id, y)| {
        !fixed.contains(id)
            || input
                .iter()
                .any(|(iid, iy)| iid == id && (iy - y).abs() < 0.01)
    });
    let fits = ys.windows(2).all(|w| w[1].1 - w[0].1 >= gap - 0.01)
        && held
        && ys.first().is_none_or(|e| e.1 >= top)
        && ys.last().is_none_or(|e| e.1 <= bottom);
    if !fits {
        ys.copy_from_slice(&input);
        spread(ys, gap, (top, bottom));
    }
}

/// Pushes label centres apart so none sit closer than `gap`, moving the
/// stack up where it would run below `bottom` but never above `top`.
fn spread(ys: &mut [(usize, f32)], gap: f32, (top, bottom): (f32, f32)) {
    ys.sort_by(|a, b| a.1.total_cmp(&b.1));
    for i in 1..ys.len() {
        if ys[i].1 - ys[i - 1].1 < gap {
            ys[i].1 = ys[i - 1].1 + gap;
        }
    }
    let Some(last) = ys.last_mut() else { return };
    last.1 = last.1.min(bottom);
    for i in (1..ys.len()).rev() {
        if ys[i].1 - ys[i - 1].1 < gap {
            ys[i - 1].1 = ys[i].1 - gap;
        }
    }
    ys[0].1 = ys[0].1.max(top);
    for i in 1..ys.len() {
        if ys[i].1 - ys[i - 1].1 < gap {
            ys[i].1 = ys[i - 1].1 + gap;
        }
    }
}

#[cfg(test)]
mod words {
    use super::{Layout, takes_scale, takes_step, takes_target};
    use crate::forms::load;

    /// Each form's summary, which `tiles forms` and the chart tool's
    /// description print, names the options beside its roles that the form
    /// takes and no other: a target rule, a step line and a log scale
    /// (ADR-164, ADR-165). The band line says what its target marks in its
    /// own words.
    #[test]
    fn each_summary_names_the_options_its_form_takes() {
        for form in load(None).unwrap() {
            let says = |words: &str| form.summary.contains(words);
            let target = takes_target(form.layout) && form.layout != Layout::BandLine;
            assert_eq!(
                says("a target rule"),
                target,
                "{}: {}",
                form.name,
                form.summary
            );
            assert_eq!(
                says("a step line"),
                takes_step(form.layout),
                "{}: {}",
                form.name,
                form.summary
            );
            assert_eq!(
                says("a log scale"),
                takes_scale(&form),
                "{}: {}",
                form.name,
                form.summary
            );
        }
    }

    /// The matrix's summary, which the chart tool's description prints,
    /// sends one measure over periods for a few series to the multi-line
    /// form, a form the build has: asked for revenue numbers by region over
    /// 12 months, a model read "every number matters" and drew a grid of
    /// 48 values where four lines would show the rise.
    #[test]
    fn the_matrix_summary_sends_a_measure_over_periods_to_a_line() {
        let forms = load(None).unwrap();
        let summary = |name: &str| {
            forms
                .iter()
                .find(|f| f.name == name)
                .map(|f| f.summary.as_str())
        };
        let matrix = summary("matrix").unwrap();
        assert!(
            matrix.ends_with(
                " One measure over a run of periods for a few series, such as revenue by month \
                 for each region, goes on a line (multi-line) rather than this grid."
            ),
            "{matrix}"
        );
        assert!(summary("multi-line").is_some_and(|s| s.contains("one per series")));
    }
}

#[cfg(test)]
mod asked_height {
    use super::{Fit, Flex, IntentError, meet};

    /// A plot of a set height, 100 px at its own height, whose chart is its
    /// plot and 100 px around it, 20 px more from a plot of 130 px on (a
    /// tick more), and whose note fits beside its mark at every height but
    /// 125 to 129 px.
    #[allow(clippy::unnecessary_wraps)] // A layout's answer, refusals and all.
    fn chart(plot: Option<f32>) -> Result<((), f32), IntentError> {
        let plot = plot.unwrap_or(100.0);
        if (125.0..130.0).contains(&plot) {
            return Err(IntentError::new(
                "note",
                "the note does not fit beside its mark",
                "shorten the note",
            ));
        }
        let tick = if plot >= 130.0 { 20.0 } else { 0.0 };
        Ok(((), plot + 100.0 + tick))
    }

    /// Asked for 240 px, the first step overshoots to a chart over the room
    /// and the step back lands on a refused plot between the two. The card
    /// is the tallest chart that draws under the room, found by trying every
    /// plot the form draws, and says it stopped short.
    #[test]
    fn a_refusal_between_a_chart_under_the_room_and_one_over_it_bounds_the_search_from_above() {
        let flex = Flex::plot(100.0, 1.0);
        let room = 240.0;
        let tallest = (50..=400u16)
            .filter_map(|plot| chart(Some(f32::from(plot))).ok())
            .map(|((), c)| c)
            .filter(|c| *c <= room)
            .fold(f32::MIN, f32::max);
        assert!((tallest - 224.0).abs() < f32::EPSILON);
        let natural = chart(None).unwrap();
        let ((), drawn, fit) = meet(Some(flex), natural, room, chart).unwrap();
        assert!(
            (drawn - tallest).abs() < f32::EPSILON,
            "{drawn} px drawn, {tallest} px the tallest under {room}"
        );
        assert_eq!(fit, Fit::Most);
    }
}
