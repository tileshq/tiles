//! Craft rules from `docs/playbook.md` (ids and rules in
//! `docs/card-rules.md`), tested on the scene (ADR-006). Each assertion
//! names the rule id it checks, so a failure says which rule broke.
//!
//! The rules read the default theme's scene, and every fixture scene is also
//! laid out in each other theme the build carries, which must place the same
//! items with each colour taken from its own palette (ADR-037). The sizes
//! the rules check come from the tokens, so the house design and the plain
//! theme meet the same rules.

use std::path::PathBuf;

use tiles_engine::color::Rgba;
use tiles_engine::forms::RoleKind;
use tiles_engine::hit::{hit_at, hit_map};
use tiles_engine::scene::{Anchor, Corners, Emphasis, Finish, Grow, Item, Part, PathOp, Shape};
use tiles_engine::tokens::Palette;
use tiles_engine::{Align, Engine, Moment, Options, RenderError, Scene, Theme};

mod cvd;

/// The light theme, which every build carries.
fn light() -> Theme {
    Theme::from_name("light").expect("the build carries a light theme")
}

/// The dark theme, which every build carries.
fn dark() -> Theme {
    Theme::from_name("dark").expect("the build carries a dark theme")
}

fn engine() -> Engine {
    Engine::new().expect("the embedded assets should load")
}

fn fixture(form: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{form}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The default theme's scene of `v`, after checking every other theme lays
/// it out the same.
fn scene_of(v: &serde_json::Value) -> Result<Scene, RenderError> {
    let intent = tiles_intent::parse(&v.to_string())?;
    let e = engine();
    let first = e.scene(&intent, &Options::default())?;
    for &theme in Theme::all() {
        if theme != first.theme {
            let opts = Options {
                theme,
                ..Options::default()
            };
            assert_same_but_colours(&e, &first, &e.scene(&intent, &opts)?);
        }
    }
    Ok(first)
}

/// The colours a role may take in a palette. `fall_bar` admits the accent's
/// lighter tint, which only a waterfall's fall bars take (ADR-175).
fn role_colours(p: &Palette, role: Emphasis, fall_bar: bool) -> Vec<Rgba> {
    match role {
        Emphasis::Accent if fall_bar => vec![p.accent, p.accent_tint()],
        Emphasis::Accent => vec![p.accent],
        Emphasis::Bad => vec![p.bad, p.bad_soft],
        Emphasis::Grey => vec![p.grey],
        Emphasis::Muted => vec![p.muted],
        Emphasis::Ink => vec![p.ink],
        Emphasis::Series(i) => vec![p.categorical[i]],
        Emphasis::Neutral(i) => vec![p.neutrals[i]],
        Emphasis::Context(i) => vec![p.context[i]],
        // ADR-257's roles: a line's sibling, the one context grey (Other's
        // too) and a ranked bar's step of the tonal ramp.
        Emphasis::Sibling(i) => vec![p.siblings[i]],
        Emphasis::ContextGrey => p.context_grey.into_iter().collect(),
        Emphasis::Ramp(i) => vec![p.ramp[i]],
        // A waterfall's step connectors are gridline-quiet in muted.
        Emphasis::Grid => vec![p.grid, p.muted],
        Emphasis::Track => vec![p.track],
        Emphasis::Card => vec![p.card],
    }
}

/// `b`, the scene of `a`'s intent in another theme, places the same items
/// in the same roles, and each item's colour is its role's in `b`'s
/// palette at `a`'s opacity.
fn assert_same_but_colours(e: &Engine, a: &Scene, b: &Scene) {
    let theme = b.theme.name();
    assert_eq!(
        (a.width, a.height, a.items.len()),
        (b.width, b.height, b.items.len()),
        "{theme}: the card's size and item count match the default theme's"
    );
    let palette = e.tokens().palette(b.theme);
    for (x, y) in a.items.iter().zip(&b.items) {
        let same = (x.part, &x.shape, x.datum, x.highlighted, x.grow, &x.tip)
            == (y.part, &y.shape, y.datum, y.highlighted, y.grow, &y.tip);
        assert!(same, "{theme}: {y:?} is laid out as {x:?}");
        let opaque = |c: Rgba| Rgba { a: 255, ..c };
        assert!(
            y.color.a == x.color.a
                && role_colours(
                    palette,
                    y.emphasis,
                    b.form == "waterfall" && y.part == Part::Mark
                )
                .into_iter()
                .any(|c| opaque(c) == opaque(y.color)),
            "{theme}: {y:?} takes its role's colour"
        );
        // A context mark takes its role's fill in each theme, a primary bar
        // keeps the one primary fill, a glow stays a glow, and a full mark
        // stays full (ADR-256, Intensity = Role).
        let primary = e.tokens().marks.primary_fill_opacity;
        let fill = |role: Emphasis| {
            let default = e.tokens().marks.fill_opacity;
            match role {
                Emphasis::Series(i) => palette.fill_opacity(i, default),
                Emphasis::Accent => palette.fill_opacity(0, default),
                _ => default,
            }
        };
        let finish = match x.finish {
            Finish::Soft(f) if (f - primary).abs() < 1e-6 => Finish::Soft(primary),
            Finish::Soft(_) => Finish::Soft(fill(y.emphasis)),
            other => other,
        };
        assert_eq!(y.finish, finish, "{theme}: {y:?} keeps its finish");
    }
}

fn scene(form: &str) -> Scene {
    scene_of(&fixture(form)).unwrap_or_else(|e| panic!("{form}: {e}"))
}

/// The fixture with nothing named: no highlight, and a title that names no
/// series or line, which would otherwise take it (K1).
fn without_highlight(form: &str) -> Scene {
    let mut v = fixture(form);
    v.as_object_mut().unwrap().remove("highlight");
    v["title"] = "The finding names no mark".into();
    scene_of(&v).unwrap()
}

fn texts(scene: &Scene, part: Part) -> Vec<String> {
    scene
        .part(part)
        .filter_map(|i| i.text().map(String::from))
        .collect()
}

fn rect(item: &Item) -> skia_safe::Rect {
    match &item.shape {
        Shape::Rect { rect, .. } => *rect,
        other => panic!("not a rect: {other:?}"),
    }
}

const ACCENT: &[Emphasis] = &[Emphasis::Accent, Emphasis::Bad];
/// Forms where colour means "named by the title" and nothing else.
const SINGLE_EMPHASIS: &[&str] = &[
    "column",
    "bar",
    "lollipop",
    "dot-plot",
    "bullet",
    "scatter",
    "multi-line",
    "slope",
    "stacked-bar",
    "histogram",
    "box-plot",
    "range-bands",
    "funnel",
    "diverging-bar",
    "bump",
    "small-multiples",
    "donut",
    "timeline",
    "table",
    "flow",
];

#[test]
fn k1_accent_only_on_highlighted_marks() {
    for form in SINGLE_EMPHASIS {
        let s = scene(form);
        assert!(
            s.marks().any(|m| m.highlighted),
            "K1 {form}: the fixture highlights nothing"
        );
        for m in s.marks() {
            assert_eq!(
                ACCENT.contains(&m.emphasis),
                m.highlighted,
                "K1 {form}: {:?} mark, highlighted {}",
                m.emphasis,
                m.highlighted
            );
        }
    }
}

#[test]
fn k2_bad_tone_colours_the_highlight_red_and_good_tone_does_not() {
    let s = scene("column");
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert!(
        !named.is_empty() && named.iter().all(|m| m.emphasis == Emphasis::Bad),
        "K2"
    );
    let red = engine().tokens().palette(s.theme).bad;
    assert!(
        named.iter().all(|m| m.color == red),
        "K2: red is the theme's bad colour"
    );
    let mut v = fixture("column");
    v["claim"]["tone"] = "good".into();
    let s = scene_of(&v).unwrap();
    assert!(
        s.marks()
            .filter(|m| m.highlighted)
            .all(|m| m.emphasis == Emphasis::Accent),
        "K2"
    );
    assert!(
        s.marks().all(|m| m.emphasis != Emphasis::Bad),
        "K2: no red without a bad tone"
    );
}

#[test]
fn k3_single_series_without_highlight_is_all_accent() {
    for form in [
        "lollipop",
        "dot-plot",
        "line",
        "bullet",
        "funnel",
        "diverging-bar",
        "timeline",
        "table",
    ] {
        let s = without_highlight(form);
        assert!(
            s.marks().all(|m| m.emphasis == Emphasis::Accent),
            "K3 {form}"
        );
        // The accent itself in every theme: the lighter tint is a waterfall
        // fall's alone (ADR-175), so no other form may draw it.
        let mut v = fixture(form);
        v.as_object_mut().unwrap().remove("highlight");
        v["title"] = "The finding names no mark".into();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let e = engine();
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let accent = e.tokens().palette(theme).accent;
            for m in s.marks() {
                assert_eq!(
                    (m.color.r, m.color.g, m.color.b),
                    (accent.r, accent.g, accent.b),
                    "K3 {form}, {}: {m:?} is the accent, not its tint",
                    theme.name()
                );
            }
        }
    }
}

#[test]
fn k4_value_labels_take_their_marks_emphasis() {
    for form in [
        "column",
        "bar",
        "lollipop",
        "dot-plot",
        "bullet",
        "funnel",
        "diverging-bar",
        "timeline",
    ] {
        let s = scene(form);
        // One value per row: a lollipop's stem and head draw the same row.
        let mut marks: Vec<&Item> = s.marks().collect();
        marks.dedup_by_key(|m| m.datum);
        let values: Vec<&Item> = s.part(Part::Value).collect();
        assert_eq!(marks.len(), values.len(), "K4 {form}: one value per mark");
        // Ranked rows write the named value in ink, as the gallery does;
        // a column's value, a bullet's share of target and a funnel step's
        // share of the step before take their mark's colour.
        let ranked = !matches!(form, "column" | "bullet" | "funnel");
        for (m, v) in marks.iter().zip(&values) {
            if m.highlighted && ranked {
                assert_eq!(
                    v.emphasis,
                    Emphasis::Ink,
                    "K4 {form}: a ranked row's named value is in ink"
                );
            } else if m.highlighted {
                assert_eq!(
                    v.color, m.color,
                    "K4 {form}: a named value takes its mark's colour"
                );
            } else {
                assert_eq!(
                    v.emphasis,
                    Emphasis::Muted,
                    "K4 {form}: other values are muted"
                );
            }
        }
    }
}

#[test]
fn k5_gridlines_are_horizontal_and_there_are_no_axis_lines() {
    for form in tiles_engine::forms::EMBEDDED.iter().map(|(n, _)| *n) {
        let s = scene(form);
        for g in s.part(Part::Grid) {
            let Shape::Line { points, .. } = &g.shape else {
                panic!("K5 {form}: grid is not a line")
            };
            assert!(
                points.iter().all(|p| (p.1 - points[0].1).abs() < 1e-3),
                "K5 {form}: grid not horizontal"
            );
            assert_eq!(g.emphasis, Emphasis::Grid, "K5 {form}");
        }
    }
}

#[test]
fn k6_series_follow_the_fixed_categorical_order() {
    let s = without_highlight("multi-line");
    let e = engine();
    let cat = &e.tokens().palette(s.theme).categorical;
    // Named at their ends, so the lines themselves carry the order.
    let lines: Vec<_> = s
        .marks()
        .filter(|i| matches!(i.shape, Shape::Line { .. }))
        .map(|i| i.color)
        .collect();
    assert_eq!(lines, cat[..3].to_vec(), "K6");
    let names: Vec<_> = s
        .part(Part::Legend)
        .filter(|i| i.text().is_some())
        .map(|i| i.color)
        .collect();
    assert_eq!(names.len(), 3, "K6: each line is named at its end");
    assert!(
        names.iter().all(|c| cat[..3].contains(c)),
        "K6: each name in its line's colour"
    );
}

/// The colour role and colour of each series' marks on `scene`, drawn from
/// `intent`, by the series of the row each mark draws.
fn series_mark_colours(scene: &Scene, intent: &tiles_intent::Intent) -> Vec<(String, String)> {
    let sc = intent.column("series").unwrap();
    let mut out: Vec<(String, String)> = scene
        .marks()
        .filter(|i| i.text().is_none())
        .filter_map(|i| {
            let row = intent.table.rows.get(i.datum?)?;
            Some((row[sc].label(), format!("{:?} {:?}", i.emphasis, i.color)))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[test]
fn k6_a_card_laid_out_against_the_card_with_every_series_keeps_each_colour() {
    // ADR-214: a series takes its colour by its name among every series of
    // the card it is laid out against, not by its place among those left.
    let e = engine();
    let mut kept = 0;
    let mut shortened = 0;
    for form in [
        "multi-line",
        "grouped-bar",
        "stacked-bar",
        "stacked-100-bar",
        "bump",
        "slope",
    ] {
        for named in [true, false] {
            let mut v = fixture(form);
            if !named {
                v.as_object_mut().unwrap().remove("highlight");
            }
            let all = tiles_intent::parse(&v.to_string()).unwrap();
            let whole = e.scene(&all, &Options::default()).unwrap();
            let before = series_mark_colours(&whole, &all);
            let sc = all.column("series").unwrap();
            let mut names: Vec<String> = all.table.rows.iter().map(|r| r[sc].label()).collect();
            names.dedup();
            names.sort();
            names.dedup();
            assert!(names.len() >= 2, "{form}");
            for gone in &names {
                let mut left = all.clone();
                left.table.rows.retain(|r| r[sc].label() != *gone);
                left.highlight.retain(|h| h != gone);
                let what = format!("{form}, named {named}, without {gone}");
                let align = tiles_engine::Align::default();
                let Ok(scene) = e.scene_keeping(&left, &all, &Options::default(), align) else {
                    continue;
                };
                let want: Vec<_> = before.iter().filter(|(n, _)| n != gone).cloned().collect();
                assert!(!want.is_empty(), "{what}: no mark names its series");
                assert_eq!(series_mark_colours(&scene, &left), want, "{what}");
                // And on the shorter plot a pane's page fits with (ADR-204).
                let shorter = tiles_engine::Align {
                    shorter: 24.0,
                    ..align
                };
                let short = e
                    .scene_keeping(&left, &all, &Options::default(), shorter)
                    .unwrap();
                // A form with no plot, as bars that run across, stays as tall.
                shortened += usize::from(short.height < scene.height);
                assert_eq!(series_mark_colours(&short, &left), want, "{what}, shorter");
                // Laid out as a card of its own, the series left take the
                // first colours, or lose the greys they had beside the named
                // one: what the card with them all is there to prevent.
                let own = e.scene(&left, &Options::default()).unwrap();
                if series_mark_colours(&own, &left) != want {
                    kept += 1;
                }
            }
        }
    }
    assert!(
        kept >= 12,
        "{kept} cards were only right against their whole"
    );
    assert!(shortened >= 12, "{shortened} cards drew a shorter plot");
}

/// `intent` with `value` focused as the pane focuses it: its only
/// highlight, in the accent, with what the call named kept as its lead.
fn focused_on(intent: &tiles_intent::Intent, value: &str) -> tiles_intent::Intent {
    let mut out = intent.clone();
    out.lead = Some(tiles_intent::Lead {
        highlight: intent.highlight.clone(),
        tone: intent.claim.tone,
    });
    out.highlight = vec![value.to_string()];
    out.claim.tone = tiles_intent::Tone::Neutral;
    out
}

/// `intent` without the rows of the series `gone`.
fn without_series(intent: &tiles_intent::Intent, gone: &str) -> tiles_intent::Intent {
    let sc = intent.column("series").unwrap();
    let mut left = intent.clone();
    left.table.rows.retain(|r| r[sc].label() != gone);
    left.highlight.retain(|h| h != gone);
    left
}

/// The grouped-bar fixture with a third year, under `title`.
fn three_years(title: &str) -> tiles_intent::Intent {
    let mut v = fixture("grouped-bar");
    let rows = v["data"]["rows"].as_array_mut().unwrap();
    for (region, deals) in [("North", 101), ("South", 99), ("East", 84), ("West", 77)] {
        rows.push(serde_json::json!({"region": region, "year": "2024", "deals": deals}));
    }
    v["title"] = title.into();
    tiles_intent::parse(&v.to_string()).unwrap()
}

#[test]
fn k6_a_card_laid_out_against_itself_is_the_card() {
    // ADR-214: with nothing hidden the card with every series is the card
    // itself, as the call sent it and with each value focused (ADR-078),
    // where a title names its series or its line as where a highlight does.
    let e = engine();
    let (opts, align) = (Options::default(), tiles_engine::Align::default());
    let mut focused = 0;
    let mut cards = vec![three_years("Every region closed more deals in 2026")];
    for form in [
        "multi-line",
        "grouped-bar",
        "stacked-bar",
        "stacked-100-bar",
        "small-multiples",
        "bump",
        "slope",
        "bar-line",
    ] {
        cards.push(tiles_intent::parse(&fixture(form).to_string()).unwrap());
    }
    for call in cards {
        let mut drawn = vec![call.clone()];
        for role in ["series", "x"] {
            let Some(c) = call.column(role) else { continue };
            let mut labels: Vec<String> = call.table.rows.iter().map(|r| r[c].label()).collect();
            labels.sort();
            labels.dedup();
            drawn.extend(labels.iter().map(|l| focused_on(&call, l)));
        }
        for card in drawn {
            let Ok(own) = e.scene_aligned(&card, &opts, align) else {
                continue;
            };
            let kept = e.scene_keeping(&card, &card, &opts, align).unwrap();
            assert!(
                kept == own,
                "{} with {:?} focused",
                call.form,
                card.highlight
            );
            focused += usize::from(card.lead.is_some());
        }
    }
    assert!(focused >= 40, "{focused} focused cards were drawn");
}

#[test]
fn k6_a_card_reads_no_series_from_its_title_that_the_card_with_every_series_did_not() {
    // A title that names two series names none (K1), and names one once the
    // other is hidden: the card left stays as it was, no series named.
    let e = engine();
    let (opts, align) = (Options::default(), tiles_engine::Align::default());
    let all = three_years("Deals closed in 2025 against 2026");
    let named = |s: &Scene| s.items.iter().any(|i| i.highlighted);
    assert!(!named(&e.scene(&all, &opts).unwrap()));
    let left = without_series(&all, "2025");
    assert!(
        named(&e.scene(&left, &opts).unwrap()),
        "by itself the card left reads 2026 from its title"
    );
    assert!(!named(&e.scene_keeping(&left, &all, &opts, align).unwrap()));
    // And one the title of the card with every series does name still
    // leads the card left, focused or not.
    let all = three_years("Every region closed more deals in 2026");
    let left = without_series(&all, "2024");
    assert!(named(&e.scene_keeping(&left, &all, &opts, align).unwrap()));
    let (all, left) = (focused_on(&all, "North"), focused_on(&left, "North"));
    let own = e.scene_aligned(&left, &opts, align).unwrap();
    let kept = e.scene_keeping(&left, &all, &opts, align).unwrap();
    let order = |s: &Scene| -> Vec<Option<usize>> { s.marks().map(|i| i.datum).collect() };
    assert_eq!(order(&kept), order(&own), "the card's order");
    assert_eq!(hit_map(&kept, 1.0), hit_map(&own, 1.0), "the card's room");
}

#[test]
fn k6_a_card_with_every_series_that_would_be_refused_keeps_no_colour() {
    // Seven stacked series with one focused need a slot for the accent and
    // six more: laid out against that card, the card left with one hidden is
    // laid out by itself, as the card with every series has no colours to
    // keep (ADR-214, ADR-240).
    let e = engine();
    let (opts, align) = (Options::default(), tiles_engine::Align::default());
    let mut v = fixture("stacked-bar");
    v.as_object_mut().unwrap().remove("highlight");
    let plans = [
        "Free",
        "Starter",
        "Growth",
        "Scale",
        "Enterprise",
        "Team",
        "Business",
    ];
    let rows: Vec<serde_json::Value> = ["Q1", "Q2", "Q3"]
        .iter()
        .flat_map(|q| {
            plans.iter().enumerate().map(
                move |(i, plan)| serde_json::json!({"quarter": q, "plan": plan, "accounts": 10 + i}),
            )
        })
        .collect();
    v["data"] = serde_json::json!({ "rows": rows });
    let call = tiles_intent::parse(&v.to_string()).unwrap();
    assert!(
        e.scene(&call, &opts).is_err(),
        "seven stacked series are refused unmended"
    );
    let all = focused_on(&call, "Growth");
    assert!(e.scene(&all, &opts).is_err(), "seven refuse the focus");
    for gone in ["Free", "Starter", "Scale", "Enterprise", "Team", "Business"] {
        let left = focused_on(&without_series(&call, gone), "Growth");
        let own = e.scene_aligned(&left, &opts, align).unwrap();
        let kept = e.scene_keeping(&left, &all, &opts, align).unwrap();
        assert!(kept == own, "without {gone}");
    }
}

#[test]
fn m1_bars_carry_their_values_and_have_no_y_axis() {
    for form in [
        "column",
        "bar",
        "lollipop",
        "grouped-bar",
        "stacked-bar",
        "waterfall",
        "funnel",
        "diverging-bar",
    ] {
        let s = scene(form);
        assert!(!s.y_axis, "M1 {form}: a bar chart has no y axis");
        assert!(
            s.part(Part::Value).count() > 0,
            "M1 {form}: values are written on the bars"
        );
    }
    let s = scene("column");
    let labels = texts(&s, Part::Value);
    assert_eq!(labels, ["412", "431", "298", "447", "463", "489"], "M1");
    // The tokens' offset above the bar end, measured to the label's centre.
    let offset = engine().tokens().marks.value_offset;
    let bar = rect(s.marks().next().unwrap());
    let Shape::Text { y, style, .. } = &s.part(Part::Value).next().unwrap().shape else {
        panic!()
    };
    // Vega rounds its middle-baseline offset to whole pixels.
    let centre = y - (0.30 * style.size).round();
    assert!(
        (bar.top - centre - offset).abs() < 0.01,
        "M1: value the tokens' offset above the bar"
    );
}

#[test]
fn m2_bars_start_at_zero_with_softened_ends() {
    let radius_token = engine().tokens().marks.bar_radius;
    assert!(radius_token > 0.0, "M2: bar ends are softened");
    let s = scene("column");
    let bars: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
    let base = bars[0].bottom;
    assert!(
        bars.iter().all(|b| (b.bottom - base).abs() < 1e-3),
        "M2: one shared baseline"
    );
    // Heights proportional to values means the baseline is zero.
    let values = [412.0_f32, 431.0, 298.0, 447.0, 463.0, 489.0];
    let k = bars[0].height() / values[0];
    for (b, v) in bars.iter().zip(values) {
        assert!((b.height() - v * k).abs() < 0.01, "M2: bars start at zero");
    }
    for m in s.marks() {
        let Shape::Rect {
            radius, corners, ..
        } = m.shape
        else {
            panic!()
        };
        assert_eq!(
            (radius, corners),
            (radius_token, Corners::Top),
            "M2: the tokens' end radius"
        );
        assert_eq!(
            m.grow,
            Grow::FromY(base),
            "N1: bars grow from their baseline"
        );
    }
    let s = scene("bar");
    let lefts: Vec<f32> = s.marks().map(|m| rect(m).left).collect();
    assert!(
        lefts.iter().all(|l| (l - lefts[0]).abs() < 1e-3),
        "M2: horizontal bars share x = 0"
    );
}

/// The dots of a dot plot, as (centre x, value), in the fixture's row order.
fn dots(s: &Scene) -> Vec<(f32, f64)> {
    s.marks()
        .map(|m| {
            let Shape::Circle { cx, .. } = m.shape else {
                panic!("a dot plot draws dots: {:?}", m.shape)
            };
            let tip = m.tip.as_deref().expect("a dot carries its tip");
            let value: f64 = tip
                .rsplit(' ')
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("a tip ending in its value: {tip:?}"));
            (cx, value)
        })
        .collect()
}

#[test]
fn m10_a_dot_plot_sets_each_dot_from_zero() {
    // A dot's distance along the row reads as its value, so two hours sit
    // half as far along as four: the scale starts at zero.
    for width in [640.0, 432.0] {
        let intent = tiles_intent::parse(&fixture("dot-plot").to_string()).unwrap();
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = engine().scene(&intent, &opts).unwrap();
        let dots = dots(&s);
        assert_eq!(dots.len(), 5, "one dot a region");
        let (far, top) = dots
            .iter()
            .copied()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let k = (far - s.plot.left) / f32_of(top);
        for (cx, v) in dots {
            assert!(
                (cx - s.plot.left - f32_of(v) * k).abs() < 0.5,
                "M10 at {width} px: the dot for {v} sits {} px along, not {} (its share of {top}'s)",
                cx - s.plot.left,
                f32_of(v) * k
            );
        }
    }
}

fn f32_of(v: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // A fixture's small value.
    let v = v as f32;
    v
}

#[test]
fn m4_lines_are_firm_with_points_and_areas_are_light_from_zero() {
    let marks = engine().tokens().marks.clone();
    let s = scene("line");
    let line = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Line { .. }))
        .expect("M4: a line");
    let Shape::Line { width, .. } = line.shape else {
        panic!()
    };
    assert!(
        (width - marks.line_width).abs() < 1e-6,
        "M4: the tokens' line width"
    );
    assert_eq!(
        s.marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
            .count(),
        12,
        "M4: a point per value"
    );
    let s = scene("area");
    let area = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Area { .. }))
        .expect("M4: an area");
    // An area is its ink at the soft fill, under a firm edge (ADR-256).
    let Finish::Soft(fill) = area.finish else {
        panic!("M4: an area is soft: {:?}", area.finish)
    };
    assert!(fill < 0.5, "M4: areas are light");
    assert_eq!(
        area.color.a, 255,
        "M4: the area keeps its full ink for its edge"
    );
    let zero = texts(&s, Part::AxisLabel).iter().any(|t| t == "0");
    assert!(zero, "M4: the area's axis starts at zero");
}

#[test]
fn ranked_forms_sort_largest_first_and_others_keep_data_order() {
    let s = scene("bar");
    assert_eq!(
        texts(&s, Part::AxisLabel),
        [
            "Northwind",
            "Globex",
            "Acme",
            "Umbrella",
            "Initech",
            "Hooli"
        ],
        "sort"
    );
    let s = scene("column");
    assert_eq!(
        texts(&s, Part::AxisLabel),
        ["W1", "W2", "W3", "W4", "W5", "W6"],
        "sort"
    );
}

#[test]
fn t2_t3_title_and_subtitle_are_set_as_the_playbook_says() {
    let e = engine();
    let t = &e.tokens().text;
    let s = scene("column");
    let title = s.part(Part::Title).next().unwrap();
    let Shape::Text { style, .. } = &title.shape else {
        panic!()
    };
    assert_eq!(
        (style.size, style.weight),
        (t.title_size, t.title_weight),
        "T2"
    );
    assert_eq!(
        texts(&s, Part::Subtitle),
        ["signups by week"],
        "T3: defaults to y by x"
    );
    let sub = s.part(Part::Subtitle).next().unwrap();
    assert_eq!(sub.emphasis, Emphasis::Muted, "T3");
}

#[test]
fn t4_labels_are_small_and_quiet_and_values_small_and_firm() {
    let e = engine();
    let t = &e.tokens().text;
    for form in ["column", "bar", "line", "lollipop"] {
        let s = scene(form);
        for label in s.part(Part::AxisLabel) {
            let Shape::Text { style, .. } = &label.shape else {
                panic!()
            };
            // A lollipop names its average rule in the rule's own grey.
            let quiet = if label.text().is_some_and(|t| t.starts_with("Average ")) {
                Emphasis::Neutral(0)
            } else {
                Emphasis::Muted
            };
            assert_eq!(
                (style.size, label.emphasis),
                (t.label_size, quiet),
                "T4 {form}: labels at the label size, muted"
            );
        }
        // Ranked rows set their values beside the mark at regular weight.
        let weight = if matches!(form, "bar" | "lollipop") {
            t.row_value_weight
        } else {
            t.value_weight
        };
        for value in s.part(Part::Value) {
            let Shape::Text { style, .. } = &value.shape else {
                panic!()
            };
            assert_eq!(
                (style.size, style.weight),
                (t.value_size, weight),
                "T4 {form}: values at the value size, weight {weight}"
            );
        }
    }
}

#[test]
fn t1_t6_text_uses_bundled_weights_and_values_use_tabular_figures_with_separators() {
    for form in tiles_engine::forms::EMBEDDED.iter().map(|(n, _)| *n) {
        for item in &scene(form).items {
            if let Shape::Text { style, .. } = &item.shape {
                assert!([400, 500, 600].contains(&style.drawn_weight()), "T1 {form}");
                if item.part == Part::Value {
                    assert!(style.tabular, "T6 {form}: values use tabular figures");
                }
            }
        }
    }
    assert!(
        texts(&scene("bar"), Part::Value).contains(&"412,500".to_string()),
        "T6"
    );
}

#[test]
fn c5_the_tile_snaps_to_whole_cells() {
    let intent = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    let opts = Options {
        cell_height: Some(17.0),
        ..Options::default()
    };
    let e = engine();
    let m = &e.tokens().card;
    let s = e.scene(&intent, &opts).unwrap();
    assert!(
        (s.height / 17.0 - (s.height / 17.0).round()).abs() < 1e-3,
        "C5: {}",
        s.height
    );
    assert!(
        (s.height - s.card.bottom - m.margin_bottom).abs() < 1e-3,
        "C5: bottom margin"
    );
    assert!(
        (s.card.left - m.margin_x).abs() < 1e-6 && (s.card.top - m.margin_top).abs() < 1e-6,
        "C5: margins"
    );
}

/// C5: the shadow fades out inside the tile, so no terminal or window shows
/// it cut on a straight line at the picture's edge: every card's outer ring
/// of pixels is clear, settled and in each frame of its entrance while it
/// floats up, with the tokens the build carries and with a made-up shadow
/// that reaches well past the margins.
#[test]
fn c5_the_shadow_fades_out_inside_the_tile() {
    let e = engine();
    let mut cut = outer_ring_cuts(&e, Theme::all());
    cut.extend(entrance_ring_cuts(&e));
    let deep = deep_shadow_engine();
    cut.extend(
        outer_ring_cuts(&deep, &[light(), dark()])
            .into_iter()
            .chain(entrance_ring_cuts(&deep))
            .map(|c| format!("made-up deep shadow: {c}")),
    );
    assert!(
        cut.is_empty(),
        "C5: the shadow is cut at the edge:\n{}",
        cut.join("\n")
    );
}

/// The plain tokens with every theme's shadow made deeper than the margins:
/// a tight layer and a long soft one that falls 12 px below the card.
fn deep_shadow_engine() -> Engine {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/plain");
    let mut tokens: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(assets.join("tokens.json")).unwrap())
            .unwrap();
    for theme in tokens["themes"]["list"].as_array_mut().unwrap() {
        theme["shadows"] = serde_json::json!([
            { "dy": 1, "blur": 3, "alpha": 0.3 },
            { "dy": 12, "blur": 32, "alpha": 0.35 }
        ]);
    }
    let dir = std::env::temp_dir().join(format!("tiles-deep-shadow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tokens.json"), tokens.to_string()).unwrap();
    let e = Engine::with_assets(Some(&dir)).expect("the made-up tokens should load");
    std::fs::remove_dir_all(&dir).unwrap();
    e
}

/// Each card, of every form's fixture and of a dashboard heading at full
/// and at short height, in `themes` at scales 1, 1.5 and 2, whose PNG has a
/// pixel not fully clear in its first or last row or column, with the most
/// alpha found there.
fn outer_ring_cuts(e: &Engine, themes: &[Theme]) -> Vec<String> {
    use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};
    let mut cut = Vec::new();
    for &theme in themes {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let mut scenes: Vec<(String, Scene)> = e
            .forms()
            .iter()
            .map(|f| {
                let intent = tiles_intent::parse(&fixture(&f.name).to_string()).unwrap();
                (f.name.clone(), e.scene(&intent, &opts).unwrap())
            })
            .collect();
        // A heading at full height, and one given two rows back, whose bar
        // keeps a fifth of its margins (ADR-138).
        for (name, give) in [("heading", 0.0), ("heading-short", 32.0)] {
            let opts = Options {
                width: 432.0,
                cell_height: Some(16.0),
                ..opts
            };
            let title = "Shop, last 12 months";
            let scene = e.short_heading(title, Some("Example data"), give, &opts);
            scenes.push((name.into(), scene));
        }
        for (name, scene) in &scenes {
            for scale in [1.0, 1.5, 2.0] {
                let png = e.png(scene, scale).expect("the card draws");
                let image = Image::from_encoded(Data::new_copy(&png)).expect("a PNG");
                let (w, h) = (image.width(), image.height());
                let row = usize::try_from(w).unwrap() * 4;
                let mut rgba = vec![0u8; row * usize::try_from(h).unwrap()];
                assert!(image.read_pixels(
                    &ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None),
                    &mut rgba,
                    row,
                    (0, 0),
                    skia_safe::image::CachingHint::Disallow,
                ));
                for (side, a) in ring_alpha(w, h, &rgba) {
                    cut.push(format!(
                        "{name} {} at {scale}: alpha {a} on the {side} edge",
                        theme.name()
                    ));
                }
            }
        }
    }
    cut
}

/// Each frame of a few forms' entrance in the light and dark themes at
/// scales 1, 1.5 and 2, at the default width and at an odd one with short
/// cells, while the card floats up into its place, whose outer ring of
/// pixels is not fully clear, with the most alpha found there. An odd size
/// at scale 1.5 ends half a device pixel in, so the picture rounds up to a
/// last row or column the shadow's fade must still reach.
fn entrance_ring_cuts(e: &Engine) -> Vec<String> {
    let mut cut = Vec::new();
    for theme in [light(), dark()] {
        let base = Options {
            theme,
            ..Options::default()
        };
        let odd = Options {
            width: 431.0,
            cell_height: Some(15.0),
            ..base
        };
        for opts in [base, odd] {
            for form in ["column", "line", "big-number"] {
                let intent = tiles_intent::parse(&fixture(form).to_string()).unwrap();
                let scene = e.scene(&intent, &opts).unwrap();
                for scale in [1.0, 1.5, 2.0] {
                    for (i, frame) in e.frames(&scene, scale).unwrap().enumerate() {
                        let f = frame.expect("the frame draws");
                        for (side, a) in ring_alpha(f.width, f.height, &f.rgba) {
                            cut.push(format!(
                                "{form} {} {}x{} at {scale} entrance frame {i}: \
                                 alpha {a} on the {side} edge",
                                theme.name(),
                                scene.width,
                                scene.height
                            ));
                        }
                    }
                }
            }
        }
    }
    cut
}

/// Each side of a `w` by `h` unpremultiplied RGBA picture whose first or
/// last row or column has a pixel not fully clear, with the most alpha
/// found there.
fn ring_alpha(w: i32, h: i32, rgba: &[u8]) -> Vec<(&'static str, u8)> {
    let (w, h) = (usize::try_from(w).unwrap(), usize::try_from(h).unwrap());
    let alpha = |x: usize, y: usize| rgba[(y * w + x) * 4 + 3];
    let sides = [
        ("top", (0..w).map(|x| alpha(x, 0)).max()),
        ("bottom", (0..w).map(|x| alpha(x, h - 1)).max()),
        ("left", (0..h).map(|y| alpha(0, y)).max()),
        ("right", (0..h).map(|y| alpha(w - 1, y)).max()),
    ];
    sides
        .into_iter()
        .filter_map(|(side, most)| most.filter(|a| *a > 0).map(|a| (side, a)))
        .collect()
}

#[test]
fn themes_change_colours_but_not_geometry() {
    let intent = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    let light = engine()
        .scene(
            &intent,
            &Options {
                theme: light(),
                ..Options::default()
            },
        )
        .unwrap();
    let dark = engine()
        .scene(
            &intent,
            &Options {
                theme: dark(),
                ..Options::default()
            },
        )
        .unwrap();
    assert_eq!(light.items.len(), dark.items.len());
    for (a, b) in light.items.iter().zip(&dark.items) {
        assert_eq!(a.shape, b.shape);
        assert_eq!(a.emphasis, b.emphasis);
    }
    assert_ne!(light.items[0].color, dark.items[0].color);
}

#[test]
fn n1_the_entrance_fades_floats_and_ends_on_the_settled_card() {
    let e = engine();
    let intent = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    let s = e.scene(&intent, &Options::default()).unwrap();
    let frames: Vec<_> = e
        .frames(&s, 1.0)
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(frames.len(), 7, "N1: 7 frames, 50 ms apart over 300 ms");
    assert!(
        frames[0].rgba.chunks(4).all(|p| p[3] == 0),
        "N1: the first frame is fully faded"
    );
    let settled = e.frame_at(&s, 1.0, Moment::FINAL).unwrap();
    assert_eq!(frames[6], settled, "N1: the last frame is the settled card");
    // Mid-entrance the bars are shorter than settled: count accent-red pixels.
    let red = e.tokens().palette(s.theme).bad;
    let count = |rgba: &[u8]| {
        rgba.chunks(4)
            .filter(|p| p[0] == red.r && p[1] == red.g && p[2] == red.b && p[3] == 255)
            .count()
    };
    let mid = count(&frames[3].rgba);
    let end = count(&settled.rgba);
    assert!(mid < end && end > 0, "N1: marks grow ({mid} < {end})");
}

#[test]
fn the_hit_map_finds_each_bar_and_its_values() {
    let s = scene("column");
    let hits = hit_map(&s, 2.0);
    assert_eq!(hits.len(), 6);
    let w3 = rect(s.marks().nth(2).unwrap());
    #[allow(clippy::cast_possible_truncation)] // Test coordinates.
    let (x, y) = ((w3.center_x() * 2.0) as i32, (w3.center_y() * 2.0) as i32);
    let hit = hit_at(&hits, x, y).expect("the W3 bar is under its centre");
    assert_eq!(hit.tip, "week: W3\nsignups: 298");
    assert_eq!(hit.row, Some(2));
    assert!(hit_at(&hits, 1, 1).is_none(), "nothing in the margin");
    // A point on a line wins over the line around it.
    let s = scene("line");
    let hits = hit_map(&s, 1.0);
    assert_eq!(hits.len(), 12, "one target per point");
}

#[test]
fn a_spotlit_line_answers_hover_on_every_point_it_does_not_draw() {
    let v = gallery("multi-line");
    let rows = v["data"]["rows"].as_array().unwrap();
    let s = scene_of(&v).unwrap();
    assert_eq!(
        s.marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
            .count(),
        0,
        "the gallery draws no points on a spotlit line"
    );
    let hits = hit_map(&s, 2.0);
    assert_eq!(hits.len(), rows.len(), "one hover target per point");
    let series = v["fields"]["series"].as_str().unwrap();
    for (r, row) in rows.iter().enumerate() {
        let hit = hits
            .iter()
            .find(|h| h.row == Some(r))
            .unwrap_or_else(|| panic!("row {r} has a hover target"));
        let name = row[series].as_str().unwrap();
        assert!(hit.tip.contains(name), "row {r}: {:?}", hit.tip);
        let (x, y) = (
            i32::midpoint(hit.left, hit.right),
            i32::midpoint(hit.top, hit.bottom),
        );
        assert!(hit_at(&hits, x, y).is_some(), "row {r}: hover finds it");
    }
}

/// A filler in a column's name draws no box anywhere the card writes the
/// name: its default subtitle, its legend, its hover text. A name of fillers
/// leaves no default subtitle (ADR-085).
#[test]
fn a_filler_in_a_columns_name_is_never_drawn() {
    let e = engine();
    for form in e.forms() {
        let (name, v) = (&form.name, fixture(&form.name));
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let renamed = |to: &dyn Fn(usize, &str) -> String| {
            let mut intent = intent.clone();
            intent.subtitle = None;
            for (i, c) in intent.table.columns.iter_mut().enumerate() {
                let new = to(i, c);
                for f in intent.fields.values_mut().filter(|f| *f == c) {
                    f.clone_from(&new);
                }
                for f in intent.lists.values_mut().flatten().filter(|f| *f == c) {
                    f.clone_from(&new);
                }
                *c = new;
            }
            e.scene(&intent, &Options::default()).unwrap()
        };
        let among = renamed(&|_, c| format!("{c}\u{3164}s"));
        let alone = renamed(&|i, _| "\u{3164}".repeat(i + 1));
        for scene in [&among, &alone] {
            for item in &scene.items {
                for text in [item.text(), item.tip.as_deref()].into_iter().flatten() {
                    assert!(!text.contains('\u{3164}'), "{name}: {text:?}");
                }
            }
        }
        let columns = &intent.table.columns;
        let subtitle = texts(&among, Part::Subtitle).join(" ");
        let named = columns.iter().any(|c| subtitle.contains(&format!("{c} s")));
        assert!(named, "{name}: {subtitle:?}");
        assert!(texts(&alone, Part::Subtitle).is_empty(), "{name}");
        // Nor does a role's own name stand in for it on the card.
        let mut seen = alone.items.iter().filter_map(Item::text);
        assert!(!seen.any(|t| t == "lo" || t == "hi"), "{name}");
    }
}

/// A dumbbell writes a period only where its name shows something (ADR-085),
/// over the dots of a row with room between them or, with no such row, in a
/// legend, where a swatch with no name would say nothing.
#[test]
fn a_dumbbell_writes_no_period_with_nothing_to_see_in_its_name() {
    // Where the chart starts with no legend.
    let mut first = None;
    // How far apart a row's dots are: as they come, with room for the names;
    // with room for two names of no width alone; and too near even for those.
    for apart in [None, Some(1.0), Some(0.1)] {
        let room = apart.is_none();
        for (lo, hi) in [
            ("before", "after"),
            ("\u{3164}", "after"),
            ("before", "\u{3164}"),
            ("\u{3164}", "\u{2800}"),
        ] {
            let mut v = fixture("dumbbell");
            let rows = v["data"]["rows"].as_array_mut().unwrap();
            for row in rows {
                let row = row.as_object_mut().unwrap();
                let before = row.remove("before").unwrap().as_f64().unwrap();
                let after = row.remove("after").unwrap().as_f64().unwrap();
                let after = apart.map_or(after, |gap| before - gap);
                row.insert(lo.into(), before.into());
                row.insert(hi.into(), after.into());
            }
            v["fields"]["lo"] = lo.into();
            v["fields"]["hi"] = hi.into();
            let scene = scene_of(&v).unwrap();
            let at = format!("{lo:?} and {hi:?}, apart {apart:?}");
            let seen: Vec<&str> = [lo, hi].into_iter().filter(|n| n.is_ascii()).collect();
            assert_eq!(texts(&scene, Part::Legend), seen, "{at}");
            let swatches = scene.part(Part::Legend).filter(|i| i.text().is_none());
            let named = if room { 0 } else { seen.len() };
            assert_eq!(swatches.count(), named, "{at}");
            for item in &scene.items {
                assert_ne!(item.text(), Some(""), "an empty text, {at}");
            }
            // A legend takes a row above the chart, and none takes no room.
            let top = scene.part(Part::Grid).map(|i| i.bounds().top);
            let top = top.fold(f32::INFINITY, f32::min);
            let legend = if named > 0 {
                engine().tokens().marks.legend_height
            } else {
                0.0
            };
            let start = *first.get_or_insert(top);
            assert!(
                (top - start - legend).abs() < 0.01,
                "{top} for {start}, {at}"
            );
        }
    }
}

/// A heading gives back the rows of its bar it is asked to, exactly, or all
/// it can where that is not enough, and stays a heading (ADR-086, ADR-138):
/// in the cards' box with its edges on whole pixels, its text inside the
/// bar, whole and in order, never smaller than three fifths of its size; and
/// with nothing to give, it is the whole heading.
#[test]
#[allow(clippy::too_many_lines)] // One sweep, with every check of a short heading.
fn a_heading_gives_its_bar_back_and_keeps_its_text() {
    let e = engine();
    let t = &e.tokens().card;
    let sentence = "第二四半期の売上高は前年同期比で十八パーセント増加し、過去最高を更新しました。";
    let word = "Donaudampfschifffahrtsgesellschaftskapitänsmütze";
    let texts_of = [
        ("Shop", None),
        ("Business, last 12 months", Some("Example data")),
        (
            "Payments by region and method, second quarter 2026 (EUR)",
            Some("Read from the dev build of the payments model, built two hours ago"),
        ),
        (
            "Signups for the first week of the quarter, all regions",
            None,
        ),
        (word, Some(word)),
        (sentence, Some(sentence)),
    ];
    let size_of = |scene: &Scene, part| {
        scene
            .items
            .iter()
            .find(|i| i.part == part)
            .map(|i| match &i.shape {
                Shape::Text { style, .. } => style.size,
                _ => panic!("a heading holds text alone"),
            })
            .unwrap()
    };
    let (mut exact, mut at_least, mut shrunk, mut alike) = (0, 0, 0, 0);
    for (title, note) in texts_of {
        for width in (280..=1000).step_by(79) {
            for cell in [8.0, 8.5, 16.0, 19.0, 33.0] {
                #[allow(clippy::cast_precision_loss)] // A few hundred at most.
                let opts = Options {
                    width: width as f32,
                    theme: Theme::default(),
                    cell_height: Some(cell),
                };
                let whole = e.heading(title, note, &opts);
                let smallest = e.short_heading(title, note, f32::MAX, &opts);
                // The least heading keeps a fifth of its margins, and three
                // fifths of its letters' size.
                assert_eq!(
                    smallest.card.top,
                    (whole.card.top * 0.2).floor(),
                    "{title:?}"
                );
                let kept = size_of(&smallest, Part::Title) / size_of(&whole, Part::Title);
                assert!((kept - 0.6).abs() < 0.001, "{title:?}: {kept}");
                for rows in [0_u8, 1, 2, 3, 4, 99] {
                    let give = f32::from(rows) * cell;
                    let at = format!("{title:?} at {width}, cell {cell}, {rows} rows back");
                    let scene = e.short_heading(title, note, give, &opts);
                    if rows == 0 {
                        assert_eq!(scene, whole, "{at}");
                        continue;
                    }
                    if smallest.height <= whole.height - give {
                        assert_eq!(scene.height, whole.height - give, "{at}");
                        exact += 1;
                    } else {
                        assert_eq!(scene, smallest, "{at}");
                        at_least += 1;
                    }
                    assert!(scene.boxed && scene.card.top >= 0.0, "{at}");
                    assert!(scene.card.bottom <= scene.height, "{at}");
                    // Its edges land on pixels as a whole heading's do.
                    assert_eq!(scene.card.top.fract(), 0.0, "{at}");
                    assert_eq!(scene.card.bottom.fract(), scene.height.fract(), "{at}");
                    assert_eq!(
                        (scene.card.left, scene.card.right),
                        (whole.card.left, whole.card.right),
                        "{at}"
                    );
                    let inset = t.border + t.padding;
                    let mut last = f32::NEG_INFINITY;
                    for item in &scene.items {
                        let Shape::Text {
                            text,
                            x,
                            y,
                            style,
                            anchor,
                        } = &item.shape
                        else {
                            panic!("a heading holds text alone, {at}");
                        };
                        let full = size_of(&whole, item.part);
                        let w = e.text_width(text, *style);
                        let left = if *anchor == Anchor::End { x - w } else { *x };
                        assert!(left >= scene.card.left + inset - 0.01, "{at}");
                        assert!(left + w <= scene.card.right - inset + 0.01, "{at}");
                        assert!(y - style.size > scene.card.top, "{at}");
                        assert!(y + style.size * 0.25 < scene.card.bottom, "{at}");
                        assert!(*y >= last, "{at}");
                        last = *y;
                        assert!(style.size <= full, "{at}");
                        assert!(style.size >= full * 0.6 - 0.001, "{at}");
                        shrunk += u32::from(style.size < full);
                    }
                    // Smaller text is the same heading drawn smaller: its
                    // sizes and its lines' spacing by one share.
                    let share = size_of(&scene, Part::Title) / size_of(&whole, Part::Title);
                    let mut spacing = Vec::new();
                    for part in [Part::Title, Part::Subtitle] {
                        let ys: Vec<f32> = scene
                            .items
                            .iter()
                            .filter(|i| i.part == part)
                            .map(|i| match &i.shape {
                                Shape::Text { y, .. } => *y,
                                _ => panic!("a heading holds text alone"),
                            })
                            .collect();
                        if ys.is_empty() {
                            continue;
                        }
                        let at_share = size_of(&scene, part) / size_of(&whole, part);
                        assert!((at_share - share).abs() < 0.001, "{at}");
                        spacing.extend(ys.windows(2).map(|w| (part, w[1] - w[0])));
                    }
                    let line = |part| {
                        let ys: Vec<f32> = whole
                            .items
                            .iter()
                            .filter(|i| i.part == part)
                            .map(|i| match &i.shape {
                                Shape::Text { y, .. } => *y,
                                _ => panic!("a heading holds text alone"),
                            })
                            .collect();
                        ys.windows(2).map(|w| w[1] - w[0]).next()
                    };
                    for (part, gap) in spacing {
                        // A note beside the title shares its baseline.
                        if gap.abs() < 0.001 || share > 0.999 {
                            continue;
                        }
                        if let Some(full) = line(part) {
                            assert!((gap - full * share).abs() < 0.01, "{at}: {gap} {full}");
                            alike += 1;
                        }
                    }
                    let drawn = |part| texts(&scene, part).concat().replace(' ', "");
                    assert_eq!(drawn(Part::Title), title.replace(' ', ""), "{at}");
                    let note = note.unwrap_or("").replace(' ', "");
                    assert_eq!(drawn(Part::Subtitle), note, "{at}");
                }
            }
        }
    }
    assert!(
        exact > 100 && at_least > 100 && shrunk > 0 && alike > 10,
        "{exact} gave back what was asked, {at_least} all they could, {shrunk} texts smaller, \
         {alike} of several lines wrapped alike"
    );
}

/// A dashboard's heading (ADR-086): its title on the cards' title edge, its
/// note at the right of the title's line where both fit, else under the
/// wrapped title; every text stays inside the bar's padding and nothing is
/// cut, a word wider than the bar and a sentence with no space included.
#[test]
fn a_heading_keeps_its_text_inside_its_bar() {
    let e = engine();
    let long = "Payments by region and method, second quarter 2026 (EUR)";
    let note = "Read from the dev build of the payments model, built two hours ago";
    let word = "Donaudampfschifffahrtsgesellschaftskapitänsmütze";
    let sentence = "第二四半期の売上高は前年同期比で十八パーセント増加し、過去最高を更新しました。";
    let t = &e.tokens().card;
    for (width, title, note, inline) in [
        (1000.0, "Shop, last 12 months", Some("Example data"), true),
        (1000.0, long, Some(note), true),
        (600.0, long, Some(note), false),
        (280.0, long, Some(note), false),
        (280.0, long, None, false),
        (280.0, word, Some(word), false),
        (280.0, sentence, Some(sentence), false),
    ] {
        for &theme in Theme::all() {
            let opts = Options {
                width,
                theme,
                cell_height: Some(19.0),
            };
            let scene = e.heading(title, note, &opts);
            let at = format!("{title:?} at {width}");
            let inset = t.border + t.padding;
            let mut last = f32::NEG_INFINITY;
            for item in &scene.items {
                let Shape::Text {
                    text,
                    x,
                    y,
                    style,
                    anchor,
                } = &item.shape
                else {
                    panic!("a heading holds text alone, {at}");
                };
                let w = e.text_width(text, *style);
                let left = if *anchor == Anchor::End { x - w } else { *x };
                assert!(left >= scene.card.left + inset - 0.01, "{at}");
                assert!(left + w <= scene.card.right - inset + 0.01, "{at}");
                assert!(y - style.size > scene.card.top, "{at}");
                assert!(*y < scene.card.bottom, "{at}");
                assert!(*y >= last, "{at}");
                last = *y;
            }
            let y_of = |part| {
                let item = scene.part(part).last()?;
                let Shape::Text { y, .. } = &item.shape else {
                    return None;
                };
                Some(*y)
            };
            assert_eq!(y_of(Part::Title) == y_of(Part::Subtitle), inline, "{at}");
            // A space a line ends at is the only text not drawn.
            let drawn = |part| texts(&scene, part).concat().replace(' ', "");
            assert_eq!(drawn(Part::Title), title.replace(' ', ""), "{at}");
            let note = note.unwrap_or("").replace(' ', "");
            assert_eq!(drawn(Part::Subtitle), note, "{at}");
        }
    }
}

/// The pane's chip names a column, without the fillers in its name
/// (ADR-085).
#[test]
fn a_filler_in_the_panes_chip_is_never_drawn() {
    let e = engine();
    let opts = Options {
        width: 1600.0,
        ..Options::default()
    };
    for (column, drawn) in [("sales\u{3164}region", "sales region"), ("\u{2800}", "")] {
        let chip = tiles_engine::pane::Chip {
            column,
            value: "France",
        };
        let scene = e.pane_heading("Shop", None, Some(chip), &opts);
        let seen: Vec<&str> = scene.items.iter().filter_map(Item::text).collect();
        assert!(seen.contains(&"France"), "{seen:?}");
        assert!(drawn.is_empty() || seen.contains(&drawn), "{seen:?}");
        assert!(!seen.contains(&column), "{seen:?}");
    }
}

#[test]
fn a_pane_heading_keeps_its_title_whole_and_a_focus_adds_no_reflow() {
    let e = engine();
    let title = "Payments by region and method, second quarter 2026 (EUR)";
    let note = "Read from the dev build of the payments model, built two hours ago";
    let chip = tiles_engine::pane::Chip {
        column: "payments_by_region_and_settlement_country",
        value: "Bosnia and Herzegovina, Federation entity",
    };
    // Left, top, right, bottom of a text or a rectangle.
    let extent = |i: &Item| {
        if let Shape::Text {
            text, x, y, style, ..
        } = &i.shape
        {
            (*x, y - style.size, x + e.text_width(text, *style), *y)
        } else {
            let b = i.bounds();
            (b.left, b.top, b.right, b.bottom)
        }
    };
    for (width, inline) in [
        (280.0, false),
        (320.0, false),
        (470.0, false),
        (1600.0, true),
    ] {
        let opts = Options {
            width,
            theme: light(),
            cell_height: Some(19.0),
        };
        let plain = e.pane_heading(title, Some(note), None, &opts);
        let with = e.pane_heading(title, Some(note), Some(chip), &opts);
        let lines = texts(&plain, Part::Title);
        // A card's heading wraps inside its bar's padding, which the pane's
        // has none of (ADR-086).
        let same_room = e.heading(
            title,
            Some(note),
            &Options {
                width: width + 2.0 * e.tokens().card.padding,
                ..opts
            },
        );
        assert_eq!(with.height, plain.height, "a focus reflows at {width}");
        assert_eq!(texts(&with, Part::Title), lines, "at {width}");
        assert_eq!(
            lines,
            texts(&same_room, Part::Title),
            "the title keeps its own lines at {width}"
        );
        for line in &lines {
            assert!(!line.ends_with('…'), "{line:?} is cut at {width}");
            assert!(line.contains(' '), "{line:?} stands alone at {width}");
        }
        assert_eq!(
            texts(&plain, Part::Subtitle),
            texts(&same_room, Part::Subtitle),
            "the note keeps the full width at {width}"
        );
        let chip_box = with
            .items
            .iter()
            .filter(|i| !plain.items.contains(i))
            .map(&extent)
            .fold(
                (
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ),
                |a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
            );
        assert!(chip_box.0 > 0.0 && chip_box.2 <= width, "at {width}");
        assert!(chip_box.3 <= with.height, "at {width}");
        for item in with.part(Part::Title).chain(with.part(Part::Subtitle)) {
            let t = extent(item);
            let apart =
                t.2 < chip_box.0 || chip_box.2 < t.0 || t.3 <= chip_box.1 || chip_box.3 <= t.1;
            assert!(apart, "{:?} meets the chip at {width}", item.text());
        }
        let first = extent(with.part(Part::Title).next().unwrap());
        let last = extent(with.part(Part::Title).last().unwrap());
        if inline {
            assert!(
                chip_box.1 < first.3,
                "the chip sits on the title line at {width}"
            );
        } else {
            assert!(
                chip_box.1 >= last.3,
                "the chip sits under the title at {width}"
            );
        }
    }
}

#[test]
#[allow(clippy::cast_precision_loss, clippy::similar_names)] // Pixel sizes and hit maps.
fn every_pane_tooltip_leaves_the_title_and_value_labels_clear() {
    let e = engine();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let column = &board["rows"][0][1];
    assert_eq!(column["form"], "column");
    let column = tiles_intent::parse(&column.to_string()).unwrap();
    let s = e.scene(&column, &Options::default()).unwrap();
    assert!(
        s.part(Part::Value).any(|v| v.text() == Some("6,900")),
        "the Germany column has its value label"
    );
    // Every card on the board as the pane draws it in kitty windows from
    // about 50 to 205 columns, with 7 by 12.5 CSS pixel cells, at scale 2:
    // the column card at 700 px is a 205-column window's half, at 357 px a
    // 107-column window's, where the bar and lollipop tooltips once fell
    // back over other rows' value labels.
    let scale = 2.0;
    let cards = board["rows"].as_array().unwrap().iter().flat_map(|r| {
        r.as_array()
            .unwrap()
            .iter()
            .map(|c| tiles_intent::parse(&c.to_string()).unwrap())
    });
    for intent in cards.collect::<Vec<_>>() {
        let widths = (280..=720).step_by(8).map(|w| w as f32).chain([357.0]);
        for (theme, width) in widths.flat_map(|w| [(dark(), w), (light(), w)]) {
            let opts = Options {
                width,
                theme,
                cell_height: Some(12.5),
            };
            let s = e.scene(&intent, &opts).unwrap();
            let hits = hit_map(&s, scale);
            let mut clear: Vec<_> = s.part(Part::Title).map(|t| text_box(&e, t)).collect();
            clear.extend(s.part(Part::Value).map(|v| text_box(&e, v)));
            // Every mark, with no hint and with each hint the pane shows.
            let hints = [
                None,
                Some("click again to clear"),
                Some("click to focus Netherlands"),
            ];
            let marks = hits.iter().filter(|h| h.row.is_some());
            for (hit, hint) in marks.flat_map(|h| hints.map(|n| (h, n))) {
                let pointer = f32::midpoint(hit.left as f32, hit.right as f32) / scale;
                let cue = tiles_engine::pane::Cue {
                    pointer_x: Some(pointer),
                    hint,
                    focused: false,
                };
                let tip = e.hover(&s, hit, scale, cue).tip;
                let tip_box = skia_safe::Rect::from_xywh(
                    tip.left as f32 / scale,
                    tip.top as f32 / scale,
                    tip.scene.width,
                    tip.scene.height,
                );
                assert!(
                    tip_box.right <= s.width && tip_box.bottom <= s.height,
                    "{tip_box:?} stays in the tile"
                );
                for r in &clear {
                    assert!(
                        !skia_safe::Rect::intersects2(tip_box, r),
                        "on {:?} at {width}, the tooltip {tip_box:?} for {:?} covers {r:?}",
                        s.part(Part::Title).next().and_then(Item::text),
                        hit.tip
                    );
                }
            }
        }
    }
}

/// The box a hover tooltip covers on its tile, its hairline and shadow
/// included, in CSS pixels: every box the tooltip's picture draws, moved to
/// where the picture goes.
#[allow(clippy::cast_precision_loss)] // Pixel offsets.
fn tip_footprint(tip: &tiles_engine::pane::Piece, scale: f32) -> skia_safe::Rect {
    let shift = (tip.left as f32 / scale, tip.top as f32 / scale);
    tip.scene
        .items
        .iter()
        .filter(|i| matches!(i.shape, Shape::Rect { .. }))
        .map(|i| i.bounds().with_offset(shift))
        .reduce(|a, b| {
            skia_safe::Rect::from_ltrb(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )
        })
        .expect("a tooltip draws its box")
}

/// Every pane tooltip, its hairline and shadow included, stays inside its
/// card's border wherever the card has a place clear of its title and
/// value labels (ADR-070), never over the border or in the tile's margin
/// round the card; only where the margin alone leaves the labels clear does
/// it go there, as before. Every mark on every dashboard card and on a flow
/// and a bar-line card, alone and among others, with the pointer at the
/// left, middle and right of the mark and each hint the pane shows: the
/// tooltips reach each of the card's four edges, a last column's at the
/// right, a tall column's at the bottom, a flow's first node's at the top.
#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // Pixel sizes and hit maps; one sweep.
fn every_pane_tooltip_stays_inside_the_card_border() {
    let e = engine();
    let border = e.tokens().card.border;
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut cards: Vec<_> = board["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| r.as_array().unwrap().iter().cloned())
        .collect();
    cards.extend([fixture("flow"), fixture("bar-line")]);
    let aligns = [
        tiles_engine::Align::default(),
        tiles_engine::Align {
            among: true,
            ..tiles_engine::Align::default()
        },
    ];
    let feet = [
        None,
        Some("click again to clear"),
        Some("click to focus Netherlands"),
    ];
    let scale = 2.0;
    // How near each edge, left, top, right and bottom, a tooltip inside
    // the border came.
    let mut nearest = [f32::INFINITY; 4];
    let mut crossed = Vec::new();
    // How far past each edge a tooltip went.
    let mut past = [0.0f32; 4];
    // The cards and widths whose tooltips go in the margin, each clear of
    // the labels.
    let mut margin = std::collections::BTreeSet::new();
    for card in &cards {
        let intent = tiles_intent::parse(&card.to_string()).unwrap();
        let widths = (280..=720).step_by(16).map(|w| w as f32);
        let widths = widths.chain([288.0, 357.0]);
        for (width, align) in widths.flat_map(|w| aligns.map(|a| (w, a))) {
            let opts = Options {
                width,
                theme: dark(),
                cell_height: Some(12.5),
            };
            let s = e.scene_aligned(&intent, &opts, align).unwrap();
            let inner = s.card.with_inset((border, border));
            let mut clear: Vec<_> = s.part(Part::Title).map(|t| text_box(&e, t)).collect();
            clear.extend(s.part(Part::Value).map(|v| text_box(&e, v)));
            let hits = hit_map(&s, scale);
            for hit in hits.iter().filter(|h| h.row.is_some()) {
                let (from, to) = (hit.left as f32 / scale, hit.right as f32 / scale);
                for (pointer, hint) in [from, f32::midpoint(from, to), to - 0.5]
                    .into_iter()
                    .flat_map(|p| feet.map(|n| (p, n)))
                {
                    let cue = tiles_engine::pane::Cue {
                        pointer_x: Some(pointer),
                        hint,
                        focused: false,
                    };
                    let foot = tip_footprint(&e.hover(&s, hit, scale, cue).tip, scale);
                    let gaps = [
                        foot.left - inner.left,
                        foot.top - inner.top,
                        inner.right - foot.right,
                        inner.bottom - foot.bottom,
                    ];
                    if gaps.iter().all(|&g| g >= -0.01) {
                        for (n, g) in nearest.iter_mut().zip(gaps) {
                            *n = n.min(g);
                        }
                        continue;
                    }
                    let title = s.part(Part::Title).next().and_then(Item::text);
                    let at = format!(
                        "{title:?} at {width}{}: {:?} at x {pointer}, tooltip {foot:?} in {inner:?}",
                        if align.among { " among others" } else { "" },
                        hit.tip.lines().next(),
                    );
                    for (p, g) in past.iter_mut().zip(gaps) {
                        *p = p.max(-g);
                    }
                    if clear.iter().any(|c| skia_safe::Rect::intersects2(foot, c)) {
                        crossed.push(at);
                    } else {
                        margin.insert(format!("{} at {width}", card["form"].as_str().unwrap()));
                    }
                }
            }
        }
    }
    assert!(
        crossed.is_empty(),
        "{} tooltips cross the card's border and cover a label, and {} cards and widths put one in the margin; past the border's left, top, right and bottom by up to {past:?}, first:\n{}",
        crossed.len(),
        margin.len(),
        crossed[..crossed.len().min(12)].join("\n")
    );
    // Only there do the card's title and value labels leave no clear place
    // inside the card for a tooltip as wide as the one the pane draws.
    assert_eq!(
        margin.into_iter().collect::<Vec<_>>(),
        [
            "bar at 280",
            "bar at 288",
            "bar-line at 280",
            "bar-line at 288",
            "bar-line at 296",
            "flow at 288",
            "flow at 296",
            "flow at 472",
        ],
        "the tooltips that go in the margin, clear of the labels there, past the border's left, top, right and bottom by up to {past:?}"
    );
    assert!(
        nearest.iter().all(|&g| g < 1.0),
        "a tooltip comes within a pixel of each edge: {nearest:?}"
    );
}

/// A tooltip wider than its card's inside, a long name's on a narrow card,
/// cannot stay inside the border across: there it keeps the tile's bound,
/// as before, its left at the tile's edge and its right no further than the
/// tile's, while top and bottom it still stays inside the border.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel sizes.
fn a_tooltip_wider_than_its_card_stays_inside_the_tile() {
    let e = engine();
    let border = e.tokens().card.border;
    let long = "Benachrichtigungseinstellungen und Datenschutzoptionen";
    let mut card = fixture("bar");
    card["data"]["rows"][0]["account"] = long.into();
    let intent = tiles_intent::parse(&card.to_string()).unwrap();
    let scale = 2.0;
    for width in [280.0, 320.0] {
        let opts = Options {
            width,
            theme: dark(),
            cell_height: Some(12.5),
        };
        let s = e.scene(&intent, &opts).unwrap();
        let inner = s.card.with_inset((border, border));
        let hits = hit_map(&s, scale);
        let hit = hits
            .iter()
            .find(|h| h.tip.contains(long))
            .expect("the long name's bar");
        let cue = tiles_engine::pane::Cue {
            pointer_x: Some(f32::midpoint(hit.left as f32, hit.right as f32) / scale),
            hint: Some("click to focus Northwind"),
            focused: false,
        };
        let tip = e.hover(&s, hit, scale, cue).tip;
        let f = tip_footprint(&tip, scale);
        // The footprint less its shadow either side: the tooltip's box.
        let (left, right) = (f.left + 4.0, f.right - 4.0);
        assert!(
            right - left > inner.width() - 8.0,
            "at {width} the tooltip {f:?} is wider than the card's inside {inner:?}"
        );
        assert!(
            left.abs() < 0.01 && right <= s.width + 0.01,
            "at {width} the tooltip {f:?} keeps to the tile, from its left edge"
        );
        assert!(
            f.top >= inner.top - 0.01 && f.bottom <= inner.bottom + 0.01,
            "at {width} the tooltip {f:?} stays inside the border top and bottom of {inner:?}"
        );
    }
}

/// A big number's tooltip for its sparkline's last point never covers the
/// point's hover ring (ADR-070): the point sits in the card's bottom right
/// corner, where the tooltip once landed on the point and its ring when
/// the card had no place clear of its labels.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel sizes.
fn a_big_number_tooltip_leaves_the_hover_ring_clear() {
    let e = engine();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut cards = vec![fixture("big-number"), board.clone()];
    cards.extend(board["row"].as_array().unwrap().iter().cloned());
    let scale = 2.0;
    for card in cards {
        let intent = tiles_intent::parse(&card.to_string()).unwrap();
        // Alone, and compact among others as the pane draws a scorecard
        // row, where the card is shorter than a tooltip with a hint.
        let aligns = [
            tiles_engine::Align::default(),
            tiles_engine::Align {
                compact: true,
                among: true,
                ..tiles_engine::Align::default()
            },
        ];
        for width in (280..=720).step_by(16).map(|w| w as f32) {
            for (theme, align) in [dark(), light()]
                .into_iter()
                .flat_map(|t| aligns.map(|a| (t, a)))
            {
                let opts = Options {
                    width,
                    theme,
                    cell_height: Some(12.5),
                };
                let s = e.scene_aligned(&intent, &opts, align).unwrap();
                let last = card["data"]["rows"].as_array().unwrap().len() - 1;
                let hits = hit_map(&s, scale);
                // The last point's target, a small square; the target bar
                // and the headline also carry the last row.
                let small = |h: &&tiles_engine::hit::Hit| {
                    (h.right - h.left) as f32 / scale <= 16.0
                        && (h.bottom - h.top) as f32 / scale <= 16.0
                };
                let marks: Vec<_> = hits
                    .iter()
                    .filter(|h| h.row == Some(last))
                    .filter(small)
                    .collect();
                assert_eq!(marks.len(), 1, "the sparkline's last point");
                let marks = marks.into_iter();
                // With no hint and with each hint the pane shows.
                let feet = [
                    None,
                    Some("click again to clear"),
                    Some("click to focus Q2 26"),
                ];
                for (hit, hint) in marks.flat_map(|h| feet.map(|n| (h, n))) {
                    let pointer = f32::midpoint(hit.left as f32, hit.right as f32) / scale;
                    let cue = tiles_engine::pane::Cue {
                        pointer_x: Some(pointer),
                        hint,
                        focused: false,
                    };
                    let over = e.hover(&s, hit, scale, cue);
                    let shift = (over.ring.left as f32 / scale, over.ring.top as f32 / scale);
                    let ring = over
                        .ring
                        .scene
                        .items
                        .iter()
                        .filter(|i| matches!(i.shape, Shape::Line { .. }))
                        .map(|i| i.bounds().with_offset(shift))
                        .reduce(|a, b| {
                            skia_safe::Rect::from_ltrb(
                                a.left.min(b.left),
                                a.top.min(b.top),
                                a.right.max(b.right),
                                a.bottom.max(b.bottom),
                            )
                        })
                        .expect("a hover ring");
                    let tip = skia_safe::Rect::from_xywh(
                        over.tip.left as f32 / scale,
                        over.tip.top as f32 / scale,
                        over.tip.scene.width,
                        over.tip.scene.height,
                    );
                    assert!(
                        !skia_safe::Rect::intersects2(tip, ring),
                        "on {:?} at {width}, the tooltip {tip:?} for {:?} covers the ring {ring:?}",
                        s.part(Part::Title).next().and_then(Item::text),
                        hit.tip
                    );
                }
            }
        }
    }
}

/// Asserts no point of a ring, moved by `offset`, falls inside `label`.
fn assert_clear_of(points: &[(f32, f32)], offset: (f32, f32), label: skia_safe::Rect, width: f32) {
    for &(px, py) in points {
        let (px, py) = (px + offset.0, py + offset.1);
        assert!(
            !(px >= label.left - 0.5
                && px <= label.right + 0.5
                && py >= label.top - 0.5
                && py <= label.bottom + 0.5),
            "at {width} the ring passes ({px}, {py}) inside the label {label:?}"
        );
    }
}

/// The pane's ring round the Germany column of the pane fixture's column
/// card, hovered and focused (ADR-070): one CSS pixel in the accent, at
/// 60% on hover and in full on a focused mark, no stroke in the ink, and
/// neither the ring nor the tooltip on the 6,900 label.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel offsets.
fn the_pane_ring_is_one_accent_pixel_and_leaves_the_value_label_whole() {
    let e = engine();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let column = tiles_intent::parse(&board["rows"][0][1].to_string()).unwrap();
    let scale = 2.0;
    for (theme, width) in [(dark(), 700.0), (dark(), 357.0), (light(), 700.0)] {
        let opts = Options {
            width,
            theme,
            cell_height: Some(12.5),
        };
        let plain = e.scene(&column, &opts).unwrap();
        let focused = e.pane_focus(&plain);
        let pal = e.tokens().palette(theme);
        let label = plain
            .part(Part::Value)
            .find(|v| v.text() == Some("6,900"))
            .map(|v| text_box(&e, v))
            .expect("the Germany column's value label");
        // Focus rings the highlighted Germany column and dims the others.
        let rings: Vec<&Item> = focused
            .items
            .iter()
            .filter(|i| i.part == Part::Guide && matches!(i.shape, Shape::Line { .. }))
            .collect();
        assert!(!rings.is_empty(), "a ring round Germany");
        for ring in &rings {
            assert_eq!(ring.color, pal.accent);
            let Shape::Line { points, .. } = &ring.shape else {
                unreachable!()
            };
            assert_clear_of(points, (0.0, 0.0), label, width);
        }
        assert!(
            focused
                .items
                .iter()
                .filter(|i| i.part == Part::Mark && !i.highlighted)
                .all(|m| plain
                    .items
                    .iter()
                    .any(|p| p.datum == m.datum && p.part == Part::Mark && p.color != m.color))
        );
        for (scene, full) in [(&plain, false), (&focused, true)] {
            let hit = hit_map(scene, scale)
                .into_iter()
                .find(|h| h.row == Some(0))
                .expect("Germany's column");
            let cue = tiles_engine::pane::Cue {
                focused: full,
                ..tiles_engine::pane::Cue::default()
            };
            let overlay = e.hover(scene, &hit, scale, cue);
            let (dx, dy) = (
                overlay.ring.left as f32 / scale,
                overlay.ring.top as f32 / scale,
            );
            let mut drew_ring = false;
            for item in &overlay.ring.scene.items {
                let Shape::Line { points, width } = &item.shape else {
                    continue;
                };
                drew_ring = true;
                assert!((width - 1.0).abs() < f32::EPSILON, "a one-pixel ring");
                assert_ne!(item.color, pal.ink, "no stroke in the ink");
                let want = if full {
                    pal.accent
                } else {
                    pal.accent.with_opacity(0.6)
                };
                assert_eq!(item.color, want);
                assert_clear_of(points, (dx, dy), label, scene.width);
            }
            assert!(drew_ring);
            let tip = skia_safe::Rect::from_xywh(
                overlay.tip.left as f32 / scale,
                overlay.tip.top as f32 / scale,
                overlay.tip.scene.width,
                overlay.tip.scene.height,
            );
            assert!(
                !skia_safe::Rect::intersects2(tip, label),
                "at {width} the tooltip {tip:?} covers the label {label:?}"
            );
        }
    }
}

/// The device pixel of `frame` at CSS (`x`, `y`) over a piece placed at
/// device (`left`, `top`).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Pixels inside the frame.
fn pixel_at(
    frame: &tiles_engine::Frame,
    (left, top): (i32, i32),
    (x, y): (f32, f32),
    scale: f32,
) -> Rgba {
    let px = (x * scale).floor() as i32 - left;
    let py = (y * scale).floor() as i32 - top;
    assert!(
        px >= 0 && py >= 0 && px < frame.width && py < frame.height,
        "({x}, {y}) is in the piece"
    );
    let at = ((py * frame.width + px) * 4) as usize;
    Rgba {
        r: frame.rgba[at],
        g: frame.rgba[at + 1],
        b: frame.rgba[at + 2],
        a: frame.rgba[at + 3],
    }
}

/// `top`, an unpremultiplied pixel, over the opaque pixel `under`.
fn over(top: Rgba, under: Rgba) -> Rgba {
    let a = f32::from(top.a) / 255.0;
    under.mix(Rgba { a: 255, ..top }, a)
}

/// Hovering a box on the box plot (ADR-070) washes the box in white on
/// every theme, and the median the card draws over the box shows through
/// the wash in the card colour.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel offsets.
fn a_hovered_box_lightens_and_keeps_its_median() {
    let e = engine();
    let intent = tiles_intent::parse(&fixture("box-plot").to_string()).unwrap();
    let scale = 2.0;
    for theme in [light(), dark()] {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let pal = e.tokens().palette(theme);
        let at = s
            .items
            .iter()
            .position(|i| i.part == Part::Mark && i.highlighted)
            .expect("the highlighted box");
        let mark = &s.items[at];
        let boxed = rect(mark);
        let (mx, cy) = s.items[at + 1..]
            .iter()
            .find_map(|i| match &i.shape {
                Shape::Line { points, .. } if i.part == Part::Guide && i.color == pal.card => {
                    Some((points[0].0, f32::midpoint(points[0].1, points[1].1)))
                }
                _ => None,
            })
            .expect("the median over the box");
        let hit = hit_map(&s, scale)
            .into_iter()
            .find(|h| h.row == mark.datum)
            .expect("the box's hit");
        let ring = e
            .hover(&s, &hit, scale, tiles_engine::pane::Cue::default())
            .ring;
        let card = e.frame_at(&s, scale, Moment::FINAL).unwrap();
        let frame = e.frame_at(&ring.scene, scale, Moment::FINAL).unwrap();
        let seen = |at: (f32, f32)| {
            let under = pixel_at(&card, (0, 0), at, scale);
            (
                under,
                over(pixel_at(&frame, (ring.left, ring.top), at, scale), under),
            )
        };
        let (_, median) = seen((mx, cy));
        let washed = pal.card.mix(Rgba::white(1.0), 0.12);
        let near = |a: u8, b: u8| a.abs_diff(b) <= 3;
        assert!(
            near(median.r, washed.r) && near(median.g, washed.g) && near(median.b, washed.b),
            "the median {median:?} shows through the wash as {washed:?}"
        );
        let inside = if mx - boxed.left > boxed.right - mx {
            f32::midpoint(boxed.left, mx)
        } else {
            f32::midpoint(mx, boxed.right)
        };
        let (plain, lit) = seen((inside, cy));
        let sum = |c: Rgba| u32::from(c.r) + u32::from(c.g) + u32::from(c.b);
        assert!(
            lit.r >= plain.r && lit.g >= plain.g && lit.b >= plain.b,
            "{lit:?} is no darker than {plain:?}"
        );
        assert!(sum(lit) > sum(plain), "the hovered box is lighter");
    }
}

/// The hover ring and the focus ring round a column (ADR-070) round only
/// the corners the column rounds: the column's top corners grown by the
/// gap, its baseline corners by the gap alone.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel offsets.
fn a_ring_rounds_only_the_corners_its_bar_rounds() {
    let e = engine();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let column = tiles_intent::parse(&board["rows"][0][1].to_string()).unwrap();
    let scale = 2.0;
    let plain = e.scene(&column, &Options::default()).unwrap();
    let focused = e.pane_focus(&plain);
    let mark = plain
        .items
        .iter()
        .find(|i| i.part == Part::Mark && i.datum == Some(0))
        .expect("the Germany column");
    let Shape::Rect {
        rect: bar,
        radius,
        corners: Corners::Top,
    } = mark.shape
    else {
        panic!("a column rounds its top: {:?}", mark.shape)
    };
    let off = 2.5;
    let round = radius.min(bar.width() / 2.0).min(bar.height() / 2.0);
    assert!(round > 0.0, "the column has rounded corners");
    let out = bar.with_outset((off, off));
    let nearest = |points: &[(f32, f32)], (cx, cy): (f32, f32)| {
        points
            .iter()
            .map(|&(x, y)| (x - cx).hypot(y - cy))
            .fold(f32::MAX, f32::min)
    };
    let hit = hit_map(&plain, scale)
        .into_iter()
        .find(|h| h.row == Some(0))
        .expect("Germany's column");
    let accent = e.tokens().palette(plain.theme).accent;
    let hover = e
        .hover(&plain, &hit, scale, tiles_engine::pane::Cue::default())
        .ring;
    let shift = (hover.left as f32 / scale, hover.top as f32 / scale);
    let rings: Vec<(Vec<(f32, f32)>, &str)> = hover
        .scene
        .items
        .iter()
        .filter_map(|i| match &i.shape {
            Shape::Line { points, .. } if i.color == accent.with_opacity(0.6) => Some((
                points
                    .iter()
                    .map(|&(x, y)| (x + shift.0, y + shift.1))
                    .collect(),
                "hover",
            )),
            _ => None,
        })
        .chain(focused.items.iter().filter_map(|i| match &i.shape {
            Shape::Line { points, .. } if i.part == Part::Guide && i.color == accent => {
                Some((points.clone(), "focus"))
            }
            _ => None,
        }))
        .collect();
    let corner_gap = std::f32::consts::SQRT_2 - 1.0;
    for kind in ["hover", "focus"] {
        let points: Vec<(f32, f32)> = rings
            .iter()
            .filter(|(_, k)| *k == kind)
            .flat_map(|(p, _)| p.iter().copied())
            .collect();
        assert!(!points.is_empty(), "a {kind} ring");
        for base in [(out.left, out.bottom), (out.right, out.bottom)] {
            let d = nearest(&points, base);
            assert!(
                (d - off * corner_gap).abs() < 0.05,
                "the {kind} ring's baseline corner at {base:?} takes the gap's radius alone, {d} off"
            );
        }
        for top in [(out.left, out.top), (out.right, out.top)] {
            let d = nearest(&points, top);
            assert!(
                d >= (round + off) * corner_gap - 0.05,
                "the {kind} ring's top corner at {top:?} keeps the column's rounding, {d} off"
            );
        }
    }
}

/// How far `(x, y)` lies outside the box `b` rounded all round by `r`;
/// negative inside it.
fn edge_distance(b: skia_safe::Rect, r: f32, (x, y): (f32, f32)) -> f32 {
    let r = r.min(b.width() / 2.0).min(b.height() / 2.0);
    let qx = (x - b.center_x()).abs() - (b.width() / 2.0 - r);
    let qy = (y - b.center_y()).abs() - (b.height() / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// The shape one ring goes round for the first of a row's `marks` and
/// those whose boxes meet it, directly or through one another, as a box
/// and its radius: the largest dot when every one is a dot, else the box
/// round them all, rounded by the largest radius among them.
fn row_shape(marks: &[&Item]) -> (skia_safe::Rect, f32) {
    let meets = |a: skia_safe::Rect, b: skia_safe::Rect| {
        a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom
    };
    let mut group = vec![marks[0]];
    let mut k = 0;
    while k < group.len() {
        let b = group[k].bounds();
        for m in marks {
            if !group.iter().any(|g| std::ptr::eq(*g, *m)) && meets(b, m.bounds()) {
                group.push(m);
            }
        }
        k += 1;
    }
    let marks = group;
    let area = |i: &&Item| i.bounds().width() * i.bounds().height();
    let radius = |i: &Item| match i.shape {
        Shape::Circle { r, .. } => r,
        Shape::Rect {
            rect,
            radius,
            corners: Corners::All,
        } => radius.min(rect.width() / 2.0).min(rect.height() / 2.0),
        _ => panic!("a dot or a mark rounded all round: {:?}", i.shape),
    };
    if marks
        .iter()
        .all(|i| matches!(i.shape, Shape::Circle { .. }))
    {
        let dot = marks
            .iter()
            .max_by(|a, b| area(a).total_cmp(&area(b)))
            .unwrap();
        return (dot.bounds(), radius(dot));
    }
    let b = marks.iter().fold(marks[0].bounds(), |u, i| {
        let b = i.bounds();
        skia_safe::Rect::from_ltrb(
            u.left.min(b.left),
            u.top.min(b.top),
            u.right.max(b.right),
            u.bottom.max(b.bottom),
        )
    });
    (b, marks.iter().map(|i| radius(i)).fold(0.0, f32::max))
}

/// A row the card draws with several marks, a line card's named point (a
/// larger dot laid over its dot) or a range band (an inner band and a
/// middle dot on the outer band, a narrow inner band widened to a pill
/// that sticks out of it included), gets one ring round them all when
/// focused and when any of its targets is hovered, and the hover's wash
/// takes that ring's shape (ADR-070).
#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // Pixel offsets; focus and every hover target.
fn a_row_drawn_as_several_marks_gets_one_ring_round_them_all() {
    let e = engine();
    let scale = 2.0;
    let off = 2.5;
    let mut narrow = fixture("range-bands");
    let row = |m: &str, v: [f64; 5]| serde_json::json!({"method": m, "p5": v[0], "p25": v[1], "p50": v[2], "p75": v[3], "p95": v[4]});
    narrow["data"]["rows"] = serde_json::json!([
        row("Wide", [0.0, 10.0, 50.0, 90.0, 100.0]),
        row("Stuck", [0.0, 0.1, 0.2, 0.5, 60.0]),
        row("Narrow", [50.0, 50.0, 50.5, 51.0, 52.0]),
    ]);
    narrow["highlight"] = serde_json::json!(["Stuck", "Narrow"]);
    let narrow = scene_of(&narrow).unwrap();
    for (form, s) in [
        ("area", scene("area")),
        ("range-bands", scene("range-bands")),
        ("narrow range-bands", narrow),
    ] {
        let accent = e.tokens().palette(s.theme).accent;
        let focused = e.pane_focus(&s);
        let focus_ring: Vec<(f32, f32)> = focused
            .items
            .iter()
            .filter_map(|i| match &i.shape {
                Shape::Line { points, .. } if i.part == Part::Guide && i.color == accent => {
                    Some(points.clone())
                }
                _ => None,
            })
            .flatten()
            .collect();
        let mut rows: Vec<usize> = s
            .items
            .iter()
            .filter(|i| i.part == Part::Mark && i.highlighted)
            .filter_map(|i| i.datum)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        assert!(!rows.is_empty(), "{form} highlights a row");
        for row in rows {
            let marks: Vec<&Item> = s
                .items
                .iter()
                .filter(|i| i.part == Part::Mark && i.datum == Some(row))
                .filter(|i| matches!(i.shape, Shape::Rect { .. } | Shape::Circle { .. }))
                .collect();
            assert!(marks.len() > 1, "{form} draws row {row} with several marks");
            let (want, radius) = row_shape(&marks);
            if form.starts_with("narrow") {
                let widest = marks
                    .iter()
                    .map(|i| i.bounds())
                    .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
                    .unwrap();
                assert!(
                    marks.iter().any(|i| {
                        let b = i.bounds();
                        b.left < widest.left - 0.5 || b.right > widest.right + 0.5
                    }),
                    "{form} row {row} has a mark sticking out of its largest"
                );
            }
            let near = want.with_outset((off + 1.0, off + 1.0));
            let ring: Vec<(f32, f32)> = focus_ring
                .iter()
                .copied()
                .filter(|&(x, y)| {
                    x >= near.left && x <= near.right && y >= near.top && y <= near.bottom
                })
                .collect();
            assert!(!ring.is_empty(), "{form} row {row} has a focus ring");
            for p in ring {
                let d = edge_distance(want, radius, p);
                assert!(
                    (d - off).abs() < 0.1,
                    "{form} row {row}: every focus ring point is {off} off the row's marks, {p:?} is {d}"
                );
            }
            for hit in hit_map(&s, scale).iter().filter(|h| h.row == Some(row)) {
                let over = e.hover(&s, hit, scale, tiles_engine::pane::Cue::default());
                let shift = (over.ring.left as f32 / scale, over.ring.top as f32 / scale);
                let ring: Vec<(f32, f32)> = over
                    .ring
                    .scene
                    .items
                    .iter()
                    .filter_map(|i| match &i.shape {
                        Shape::Line { points, .. } if i.color == accent.with_opacity(0.6) => {
                            Some(points.clone())
                        }
                        _ => None,
                    })
                    .flatten()
                    .map(|(x, y)| (x + shift.0, y + shift.1))
                    .collect();
                assert!(!ring.is_empty(), "{form}: a hover ring for {:?}", hit.tip);
                for p in ring {
                    let d = edge_distance(want, radius, p);
                    assert!(
                        (d - off).abs() < 0.1,
                        "{form}: hovering {:?}, every ring point is {off} off the row's marks, {p:?} is {d}",
                        hit.tip
                    );
                }
                let washes: Vec<skia_safe::Rect> = over
                    .ring
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.color == Rgba::white(0.12))
                    .map(|i| i.bounds().with_offset(shift))
                    .collect();
                assert!(
                    matches!(washes.as_slice(), [w] if (w.left - want.left).abs() < 0.01
                        && (w.top - want.top).abs() < 0.01
                        && (w.right - want.right).abs() < 0.01
                        && (w.bottom - want.bottom).abs() < 0.01),
                    "{form}: hovering {:?} washes the ring's shape alone, got {washes:?}",
                    hit.tip
                );
            }
        }
    }
}

/// A row's marks that sit apart keep a ring each (ADR-070): hovering a
/// big number's target bar or its sparkline's last point, a box or its low
/// outlier washes and rings that mark alone, the outlier's tooltip swatch
/// takes the outlier's own colour, and focusing a dumbbell row rings each
/// of its end dots.
#[test]
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)] // Pixel offsets; hover and focus on three forms.
fn marks_of_a_row_that_sit_apart_keep_a_ring_each() {
    let e = engine();
    let scale = 2.0;
    let off = 2.5;
    let mut low = fixture("box-plot");
    let days = |segment: &str, values: &[f64]| -> Vec<serde_json::Value> {
        values
            .iter()
            .map(|d| serde_json::json!({"segment": segment, "days": d}))
            .collect()
    };
    let mut rows = days("Slow", &[1.0, 50.0, 51.0, 52.0, 53.0, 54.0, 55.0, 56.0]);
    rows.extend(days("Fast", &[10.0, 12.0, 14.0, 16.0, 18.0]));
    low["data"]["rows"] = serde_json::Value::Array(rows);
    low["highlight"] = serde_json::json!(["Slow"]);
    let meets = |a: skia_safe::Rect, b: skia_safe::Rect| {
        a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom
    };
    for (form, s) in [
        ("big-number", scene("big-number")),
        ("box-plot with a low outlier", scene_of(&low).unwrap()),
        ("dumbbell", scene("dumbbell")),
    ] {
        let accent = e.tokens().palette(s.theme).accent;
        let marks: Vec<&Item> = s
            .items
            .iter()
            .filter(|i| i.part == Part::Mark && i.datum.is_some())
            .filter(|i| matches!(i.shape, Shape::Rect { .. } | Shape::Circle { .. }))
            .collect();
        let apart: Vec<&Item> = marks
            .iter()
            .copied()
            .filter(|m| {
                marks.iter().any(|o| {
                    !std::ptr::eq(*o, *m) && o.datum == m.datum && !meets(o.bounds(), m.bounds())
                })
            })
            .collect();
        assert!(!apart.is_empty(), "{form} draws a row's marks apart");
        let hits = hit_map(&s, scale);
        for mark in &apart {
            let b = mark.bounds();
            let hit = hits
                .iter()
                .filter(|h| h.row == mark.datum)
                .min_by(|x, y| {
                    let d = |h: &&tiles_engine::hit::Hit| {
                        let cx = (h.left + h.right) as f32 / 2.0 / scale;
                        let cy = (h.top + h.bottom) as f32 / 2.0 / scale;
                        (cx - b.center_x()).hypot(cy - b.center_y())
                    };
                    d(x).total_cmp(&d(y))
                })
                .expect("the mark's target");
            let over = e.hover(&s, hit, scale, tiles_engine::pane::Cue::default());
            let shift = (over.ring.left as f32 / scale, over.ring.top as f32 / scale);
            let washes: Vec<skia_safe::Rect> = over
                .ring
                .scene
                .items
                .iter()
                .filter(|i| i.color == Rgba::white(0.12))
                .map(|i| i.bounds().with_offset(shift))
                .collect();
            assert!(
                matches!(washes.as_slice(), [w] if (w.left - b.left).abs() < 0.01
                    && (w.top - b.top).abs() < 0.01
                    && (w.right - b.right).abs() < 0.01
                    && (w.bottom - b.bottom).abs() < 0.01),
                "{form}: hovering {:?} washes its own mark alone, got {washes:?} for {b:?}",
                hit.tip
            );
            let slim = b.with_outset((off + 0.1, off + 0.1));
            let ring: Vec<(f32, f32)> = over
                .ring
                .scene
                .items
                .iter()
                .filter_map(|i| match &i.shape {
                    Shape::Line { points, .. } if i.color == accent.with_opacity(0.6) => {
                        Some(points.clone())
                    }
                    _ => None,
                })
                .flatten()
                .map(|(x, y)| (x + shift.0, y + shift.1))
                .collect();
            assert!(!ring.is_empty(), "{form}: a hover ring for {:?}", hit.tip);
            assert!(
                ring.iter().all(|&(x, y)| x >= slim.left
                    && x <= slim.right
                    && y >= slim.top
                    && y <= slim.bottom),
                "{form}: hovering {:?} rings its own mark alone",
                hit.tip
            );
            let swatch = over
                .tip
                .scene
                .items
                .iter()
                .find_map(|i| match i.shape {
                    Shape::Rect { rect, .. }
                        if (rect.width() - 9.0).abs() < 0.01
                            && (rect.height() - 9.0).abs() < 0.01 =>
                    {
                        Some(i.color)
                    }
                    _ => None,
                })
                .expect("the tooltip's swatch");
            assert_eq!(
                swatch, mark.color,
                "{form}: hovering {:?} gives the swatch its own mark's colour",
                hit.tip
            );
        }
        let focused = e.pane_focus(&s);
        let focus_ring: Vec<(f32, f32)> = focused
            .items
            .iter()
            .filter_map(|i| match &i.shape {
                Shape::Line { points, .. } if i.part == Part::Guide && i.color == accent => {
                    Some(points.clone())
                }
                _ => None,
            })
            .flatten()
            .collect();
        let lit: Vec<&&Item> = apart.iter().filter(|m| m.highlighted).collect();
        if form == "dumbbell" {
            assert!(lit.len() > 1, "the dumbbell highlights a row's two dots");
        }
        let slim = |m: &Item| m.bounds().with_outset((off + 0.1, off + 0.1));
        let inside = |r: skia_safe::Rect, (x, y): (f32, f32)| {
            x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
        };
        for mark in &lit {
            assert!(
                focus_ring.iter().any(|&p| inside(slim(mark), p)),
                "{form}: focusing rings the mark at {:?}",
                mark.bounds()
            );
        }
        for &p in &focus_ring {
            assert!(
                marks.iter().any(|m| m.highlighted && inside(slim(m), p)),
                "{form}: every focus ring point sits by its own mark, {p:?} does not"
            );
        }
    }
}

/// Hovering a small-multiples panel's last point (ADR-070), drawn over the
/// undrawn point that answers hover there, washes and rings the drawn dot.
#[test]
#[allow(clippy::cast_precision_loss)] // Pixel offsets.
fn a_drawn_point_over_an_undrawn_one_takes_the_wash() {
    let e = engine();
    let s = scene("small-multiples");
    let scale = 2.0;
    let off = 2.5;
    let accent = e.tokens().palette(s.theme).accent;
    let hits = hit_map(&s, scale);
    let drawn: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| i.part == Part::Mark && i.tip.is_some())
        .filter(|i| matches!(i.shape, Shape::Circle { .. }))
        .collect();
    assert!(
        !drawn.is_empty(),
        "small multiples draw each panel's last point"
    );
    for dot in drawn {
        let Shape::Circle { cx, cy, r } = dot.shape else {
            unreachable!()
        };
        assert!(
            s.items.iter().any(|i| i.part == Part::Hit
                && i.datum == dot.datum
                && i.tip == dot.tip
                && i.shape == dot.shape),
            "an undrawn point lies under {:?}",
            dot.tip
        );
        let hit = hits
            .iter()
            .find(|h| h.row == dot.datum && Some(&h.tip) == dot.tip.as_ref())
            .expect("the point's target");
        let over = e.hover(&s, hit, scale, tiles_engine::pane::Cue::default());
        let shift = (over.ring.left as f32 / scale, over.ring.top as f32 / scale);
        let washes: Vec<skia_safe::Rect> = over
            .ring
            .scene
            .items
            .iter()
            .filter(|i| i.color == Rgba::white(0.12))
            .map(|i| i.bounds().with_offset(shift))
            .collect();
        let b = dot.bounds();
        assert!(
            matches!(washes.as_slice(), [w] if (w.left - b.left).abs() < 0.01
                && (w.top - b.top).abs() < 0.01
                && (w.right - b.right).abs() < 0.01
                && (w.bottom - b.bottom).abs() < 0.01),
            "hovering {:?} washes the drawn dot once, got {washes:?} for {b:?}",
            dot.tip
        );
        let ring: Vec<(f32, f32)> = over
            .ring
            .scene
            .items
            .iter()
            .filter_map(|i| match &i.shape {
                Shape::Line { points, .. } if i.color == accent.with_opacity(0.6) => {
                    Some(points.clone())
                }
                _ => None,
            })
            .flatten()
            .map(|(x, y)| (x + shift.0, y + shift.1))
            .collect();
        assert!(!ring.is_empty(), "a ring round {:?}", dot.tip);
        assert!(
            ring.iter()
                .all(|&(x, y)| ((x - cx).hypot(y - cy) - (r + off)).abs() < 0.05),
            "the ring for {:?} is a circle round the drawn dot",
            dot.tip
        );
    }
}

/// Hovering a dot (ADR-070), a lollipop's head or a line chart's point
/// whether the card draws it or only targets it, rings the dot with a
/// circle and gives the tooltip the dot's colour; hovering a lollipop's
/// stem lights its head, and only a drawn dot takes the wash.
#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)] // Pixel offsets; one walk over every dot form's targets.
fn a_hovered_dot_takes_a_circle_ring_and_its_own_colour() {
    let e = engine();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/pane/dashboard.json");
    let board: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let lines = tiles_intent::parse(&board["rows"][1][0].to_string()).unwrap();
    let lollipop = tiles_intent::parse(&fixture("lollipop").to_string()).unwrap();
    let scale = 2.0;
    let off = 2.5;
    let mut undrawn = 0;
    for intent in [lines, lollipop] {
        let s = e.scene(&intent, &Options::default()).unwrap();
        let accent = e.tokens().palette(s.theme).accent;
        let hits = hit_map(&s, scale);
        let dots = s.items.iter().filter(|i| {
            i.tip.is_some()
                && matches!(i.part, Part::Mark | Part::Hit)
                && matches!(i.shape, Shape::Circle { .. })
        });
        let mut seen = 0;
        for dot in dots {
            let Shape::Circle { cx, cy, r } = dot.shape else {
                unreachable!()
            };
            // The dot's own target, and a stem's or a value label's.
            for hit in hits.iter().filter(|h| h.row == dot.datum) {
                let over = e.hover(&s, hit, scale, tiles_engine::pane::Cue::default());
                let shift = (over.ring.left as f32 / scale, over.ring.top as f32 / scale);
                let ring: Vec<(f32, f32)> = over
                    .ring
                    .scene
                    .items
                    .iter()
                    .filter_map(|i| match &i.shape {
                        Shape::Line { points, .. } if i.color == accent.with_opacity(0.6) => {
                            Some(points.clone())
                        }
                        _ => None,
                    })
                    .flatten()
                    .map(|(x, y)| (x + shift.0, y + shift.1))
                    .collect();
                assert!(!ring.is_empty(), "a ring round {:?}", hit.tip);
                // The picture holds the whole ring, a stem's hover included,
                // whose hit box ends at the head's centre.
                let (w, h) = (over.ring.scene.width, over.ring.scene.height);
                assert!(
                    ring.iter().all(|&(x, y)| {
                        x - 0.5 >= shift.0
                            && x + 0.5 <= shift.0 + w
                            && y - 0.5 >= shift.1
                            && y + 0.5 <= shift.1 + h
                    }),
                    "the ring piece for {:?} holds the whole ring",
                    hit.tip
                );
                let biggest = s
                    .items
                    .iter()
                    .filter(|i| i.datum == dot.datum)
                    .filter_map(|i| match i.shape {
                        Shape::Circle { cx: x, cy: y, r } if (x, y) == (cx, cy) => Some(r),
                        _ => None,
                    })
                    .fold(r, f32::max);
                assert!(
                    ring.iter().all(|&(x, y)| {
                        let d = (x - cx).hypot(y - cy);
                        (d - (r + off)).abs() < 0.05 || (d - (biggest + off)).abs() < 0.05
                    }),
                    "the ring for {:?} is a circle round the dot at ({cx}, {cy})",
                    hit.tip
                );
                let washed = over.ring.scene.items.iter().any(|i| {
                    matches!(i.shape, Shape::Circle { .. }) && i.color == Rgba::white(0.12)
                });
                assert_eq!(
                    washed,
                    dot.part == Part::Mark,
                    "only a drawn dot takes the wash, for {:?}",
                    hit.tip
                );
                let swatch = over
                    .tip
                    .scene
                    .items
                    .iter()
                    .find_map(|i| match i.shape {
                        Shape::Rect { rect, .. }
                            if (rect.width() - 9.0).abs() < 0.01
                                && (rect.height() - 9.0).abs() < 0.01 =>
                        {
                            Some(i.color)
                        }
                        _ => None,
                    })
                    .expect("the tooltip's swatch");
                let colours: Vec<Rgba> = s
                    .items
                    .iter()
                    .filter(|i| i.datum == dot.datum)
                    .filter(|i| matches!(i.shape, Shape::Circle { .. }))
                    .map(|i| i.color)
                    .collect();
                assert!(
                    colours.contains(&swatch),
                    "the swatch for {:?} is the dot's colour, not {swatch:?}",
                    hit.tip
                );
                seen += 1;
            }
            if dot.part == Part::Hit {
                undrawn += 1;
            }
        }
        assert!(seen > 2, "the card has dots to hover");
    }
    assert!(undrawn > 2, "the line chart targets undrawn points");
}

/// A model asking for a chart kind Tiles has no form for is told the one
/// form nearest it, not handed the whole list (ADR-176), and a form name
/// spelled another way is told the form it spells.
#[test]
fn an_unknown_form_is_refused_with_the_nearest_form() {
    let refusal = |form: &str| {
        let mut v = fixture("column");
        v["form"] = form.into();
        scene_of(&v).unwrap_err().to_string()
    };
    // Every kind the nearest-form list holds, each with its whole line
    // written out here, so a dropped kind, a mistyped target or a wrong
    // "what it draws" fails.
    let whole = "it splits a whole into two to five parts";
    let shades = "it shades one value by row and column";
    let split = "it draws how counts split through two to four stages";
    let meet = "it writes each value where a row and a column meet";
    let span = "it draws each row from its start to its end";
    let rows = "it lists one labelled value per row";
    for (asked, nearest, draws) in [
        ("pie", "donut", whole),
        ("doughnut", "donut", whole),
        ("ring", "donut", whole),
        ("Pie chart", "donut", whole),
        ("pie charts", "donut", whole),
        ("heatmap", "calendar-heatmap", shades),
        ("heat-map", "calendar-heatmap", shades),
        ("cohort", "matrix", meet),
        ("sankey", "flow", split),
        ("alluvial", "flow", split),
        ("gantt", "timeline", span),
        ("gantt charts", "timeline", span),
        ("treemap", "bar", rows),
        ("tree-map", "bar", rows),
        ("violin", "box-plot", "it draws each group's spread"),
        ("bubble", "scatter", "it plots one value against another"),
        ("kpi", "big-number", "it shows one figure"),
        ("number", "big-number", "it shows one figure"),
        ("metric", "big-number", "it shows one figure"),
        ("stat", "big-number", "it shows one figure"),
        ("sparkline", "line", "it draws one value over time"),
    ] {
        assert_eq!(
            refusal(asked),
            format!("form: \"{asked}\" is not a form; use {nearest}, the nearest form: {draws}"),
        );
    }
    for (asked, spelled) in [
        ("Stacked_Bar", "stacked-bar"),
        ("line chart", "line"),
        ("bars", "bar"),
        ("box plot", "box-plot"),
        ("Bar charts", "bar"),
        ("scatter plots", "scatter"),
        ("line graphs", "line"),
        ("scatterplot", "scatter"),
        ("linegraph", "line"),
        ("boxplot", "box-plot"),
        ("dotplot", "dot-plot"),
        ("boxplots", "box-plot"),
    ] {
        assert_eq!(
            refusal(asked),
            format!("form: \"{asked}\" is not a form; use {spelled}, the form that name spells"),
        );
    }
}

#[test]
fn intent_rules_refuse_with_one_line_naming_the_fix() {
    let e = engine();
    let mut v = fixture("column");
    v["form"] = "spiral".into();
    let err = scene_of(&v).unwrap_err().to_string();
    assert!(
        err.starts_with("form: \"spiral\" is not a form; use one of: column, bar"),
        "{err}"
    );
    let mut v = fixture("column");
    v["highlight"] = serde_json::json!(["W9"]);
    assert!(
        scene_of(&v)
            .unwrap_err()
            .to_string()
            .starts_with("highlight[0]:")
    );
    let mut v = fixture("column");
    v["fields"] = serde_json::json!({"x": "week"});
    let err = scene_of(&v).unwrap_err().to_string();
    assert!(err.contains("needs role y"), "{err}");
    let mut v = fixture("column");
    v["fields"] = serde_json::json!({"x": "week", "y": "week"});
    assert!(scene_of(&v).unwrap_err().to_string().contains("holds text"));
    let mut v = fixture("column");
    v["fields"]["series"] = "week".into();
    assert!(
        scene_of(&v)
            .unwrap_err()
            .to_string()
            .contains("has no role series")
    );
    let rows: Vec<serde_json::Value> = (0..61)
        .map(|i| serde_json::json!({"week": format!("W{i}"), "signups": i}))
        .collect();
    let mut v = fixture("column");
    v["data"]["rows"] = rows.into();
    v.as_object_mut().unwrap().remove("highlight");
    assert!(scene_of(&v).unwrap_err().to_string().contains("categories"));
    let mut v = fixture("stacked-bar");
    v["data"]["rows"][0]["accounts"] = (-5).into();
    assert!(
        scene_of(&v)
            .unwrap_err()
            .to_string()
            .contains("zero or more")
    );
    assert!(!RenderError::Engine("x".into()).to_string().contains('\n'));
    let bad = Options {
        width: 10.0,
        ..Options::default()
    };
    let intent = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    assert!(e.scene(&intent, &bad).is_err());
    let s = e.scene(&intent, &Options::default()).unwrap();
    assert!(e.png(&s, f32::NAN).is_err() && e.png(&s, 100.0).is_err());
}

/// Hostile and odd data: every form draws or refuses, never panics.
#[test]
fn odd_data_draws_or_refuses_without_panicking() {
    let e = engine();
    let long = "W".repeat(120);
    let cases: Vec<Vec<serde_json::Value>> = vec![
        vec![serde_json::json!({"k": "only", "v": 5})],
        vec![
            serde_json::json!({"k": "a", "v": 0}),
            serde_json::json!({"k": "b", "v": 0}),
        ],
        vec![
            serde_json::json!({"k": "a", "v": -1e300}),
            serde_json::json!({"k": "b", "v": 1e300}),
        ],
        vec![
            serde_json::json!({"k": long, "v": 1}),
            serde_json::json!({"k": "漢字 🚀", "v": 2}),
        ],
        vec![
            serde_json::json!({"k": "a", "v": null}),
            serde_json::json!({"k": "b", "v": 3}),
        ],
        (0..2000)
            .map(|i| serde_json::json!({"k": format!("P{i}"), "v": (i % 97)}))
            .collect(),
    ];
    for (name, _) in tiles_engine::forms::EMBEDDED {
        let form = e.form(name).unwrap();
        for rows in &cases {
            let mut fields = serde_json::Map::new();
            for r in &form.roles {
                let col = match r.kind {
                    tiles_engine::forms::RoleKind::Category => "k",
                    tiles_engine::forms::RoleKind::Number => "v",
                };
                fields.insert(r.name.clone(), col.into());
            }
            let v = serde_json::json!({
                "v": 1, "form": name, "title": "Odd data", "claim": {"kind": "rank", "tone": "neutral"},
                "fields": fields, "data": {"rows": rows}
            });
            if let Ok(intent) = tiles_intent::parse(&v.to_string())
                && let Ok(s) = e.scene(&intent, &Options::default())
            {
                assert!(s.height.is_finite() && s.height > 0.0, "{name}");
                e.png(&s, 1.0).unwrap_or_else(|err| panic!("{name}: {err}"));
            }
        }
    }
}

/// The directory that holds what this build sealed: `assets/plain` for a
/// build from source, which takes the tree's forms as it has no `forms/`,
/// and `assets` for a pack build while the house tokens are in the tree
/// (ADR-037). Loaded as it is, and again with the tree's forms beside its
/// tokens, it gives the embedded forms and themes.
#[test]
fn a_dev_assets_directory_loads_like_the_embedded_set() {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
    let dir = if tiles_engine::SEAL_SOURCE == "assets" {
        assets.join("plain")
    } else if assets.join("tokens.json").is_file() {
        assets.clone()
    } else {
        return;
    };
    let with_forms = std::env::temp_dir().join(format!("tiles-dev-assets-{}", std::process::id()));
    std::fs::create_dir_all(with_forms.join("forms")).unwrap();
    std::fs::copy(dir.join("tokens.json"), with_forms.join("tokens.json")).unwrap();
    for entry in std::fs::read_dir(assets.join("forms")).unwrap() {
        let p = entry.unwrap().path();
        std::fs::copy(&p, with_forms.join("forms").join(p.file_name().unwrap())).unwrap();
    }
    let forms = |e: &Engine| {
        let mut names: Vec<String> = e.forms().iter().map(|f| f.name.clone()).collect();
        names.sort_unstable();
        names
    };
    let themes = |e: &Engine| {
        let t = &e.tokens().themes;
        let names: Vec<String> = t.all().map(|p| p.name.clone()).collect();
        (t.default.clone(), names)
    };
    let embedded = engine();
    for d in [&dir, &with_forms] {
        let dev = Engine::with_assets(Some(d)).unwrap();
        assert_eq!(forms(&dev), forms(&embedded), "{}", d.display());
        assert_eq!(themes(&dev), themes(&embedded), "{}", d.display());
    }
    std::fs::remove_dir_all(&with_forms).unwrap();
    assert!(Engine::with_assets(Some(&dir.join("missing"))).is_err());
}

/// A form ships whole: its file is embedded, and it has a fixture intent,
/// its light and dark golden images in the plain set and, while the house
/// tokens are in the tree, the house set (ADR-037), and a check in
/// `verify/cli/features`.
#[test]
fn every_form_file_is_embedded_with_its_fixture_goldens_and_feature_file() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut on_disk: Vec<String> = std::fs::read_dir(root.join("assets/forms"))
        .unwrap()
        .filter_map(|e| e.ok()?.path().file_stem()?.to_str().map(String::from))
        .collect();
    on_disk.sort();
    let mut embedded: Vec<String> = tiles_engine::forms::EMBEDDED
        .iter()
        .map(|(n, _)| (*n).to_string())
        .collect();
    embedded.sort();
    assert_eq!(
        on_disk, embedded,
        "a form file is missing from forms::EMBEDDED"
    );
    let checks = root.join("../../verify/cli/features");
    let mut sets = vec!["tests/golden-plain"];
    if root.join("assets/tokens.json").is_file() {
        sets.push("tests/golden");
    }
    for name in &embedded {
        assert!(
            root.join(format!("tests/intents/{name}.json")).is_file(),
            "{name}: no fixture intent"
        );
        for set in &sets {
            for theme in ["light", "dark"] {
                assert!(
                    root.join(format!("{set}/{name}-{theme}.png")).is_file(),
                    "{name}: no {theme} golden in {set}"
                );
            }
        }
        assert!(
            checks.join(format!("{name}.md")).is_file(),
            "{name}: no file in verify/cli/features"
        );
    }
}

/// The box a text item covers, from its anchor, width and the font's ascent
/// and descent.
fn text_box(e: &Engine, item: &Item) -> skia_safe::Rect {
    let Shape::Text {
        text,
        x,
        y,
        style,
        anchor,
    } = &item.shape
    else {
        panic!("not text")
    };
    let w = e.text_width(text, *style);
    let left = match anchor {
        tiles_engine::scene::Anchor::Start => *x,
        tiles_engine::scene::Anchor::Middle => x - w / 2.0,
        tiles_engine::scene::Anchor::End => x - w,
    };
    skia_safe::Rect::from_ltrb(left, y - 0.75 * style.size, left + w, y + 0.2 * style.size)
}

fn overlaps(a: &skia_safe::Rect, b: &skia_safe::Rect) -> bool {
    a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom
}

/// Every worst case in `tests/intents/worst-case/` that draws keeps its
/// text on the card, and no two of its axis labels touch.
#[test]
fn worst_case_text_stays_on_the_card_and_axis_labels_apart() {
    let e = engine();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/worst-case");
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let v = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let Ok(s) = scene_of(&v) else {
            continue;
        };
        let name = path.file_stem().unwrap().to_string_lossy();
        for item in s.items.iter().filter(|i| i.text().is_some()) {
            let b = text_box(&e, item);
            assert!(
                b.left >= s.card.left - 0.5 && b.right <= s.card.right + 0.5,
                "{name}: {:?} runs off the card",
                item.text()
            );
        }
        let axis: Vec<skia_safe::Rect> = s.part(Part::AxisLabel).map(|i| text_box(&e, i)).collect();
        for (i, a) in axis.iter().enumerate() {
            for b in &axis[i + 1..] {
                assert!(!overlaps(a, b), "{name}: two axis labels touch");
            }
        }
    }
}

/// A pane shortens a plot so its page fits (ADR-204): a form drawn on a
/// plot of the theme's height gives up to the pixels asked, never to a
/// plot under 96 px; every other form is drawn as it was. At every such
/// height the text keeps its sizes and stays on the card, no more labels
/// touch than touched on the whole plot, and no mark leaves the card.
#[test]
#[allow(clippy::too_many_lines)] // One sweep, read top to bottom.
fn a_shorter_plot_keeps_its_text_whole_on_the_card_and_apart() {
    let e = engine();
    let among = tiles_engine::Align {
        among: true,
        ..tiles_engine::Align::default()
    };
    let touching = |s: &Scene| {
        let boxes: Vec<skia_safe::Rect> = s
            .items
            .iter()
            .filter(|i| i.text().is_some())
            .map(|i| text_box(&e, i))
            .collect();
        let mut pairs = 0;
        for (i, a) in boxes.iter().enumerate() {
            pairs += boxes[i + 1..].iter().filter(|b| overlaps(a, b)).count();
        }
        pairs
    };
    let sizes = |s: &Scene| {
        let mut sizes: Vec<u32> = s
            .items
            .iter()
            .filter_map(|i| match &i.shape {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                Shape::Text { style, .. } => Some((style.size * 100.0).round() as u32),
                _ => None,
            })
            .collect();
        sizes.sort_unstable();
        sizes.dedup();
        sizes
    };
    let whole_plot = e.plot_height();
    let mut shortened = Vec::new();
    for form in e.forms() {
        let intent = tiles_intent::parse(&fixture(&form.name).to_string()).unwrap();
        for width in [280.0, 312.0, 400.0, 480.0, 640.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let Ok(whole) = e.scene_aligned(&intent, &opts, among) else {
                continue;
            };
            for shorter in [17.0_f32, 34.0, 51.0, 68.0, 85.0, 102.0, 118.0, 124.0, 400.0] {
                let at = format!("{} at {width} px, {shorter} px shorter", form.name);
                let align = tiles_engine::Align { shorter, ..among };
                let s = e
                    .scene_aligned(&intent, &opts, align)
                    .unwrap_or_else(|err| panic!("{at}: {err}"));
                if !form.has_plot() {
                    assert_eq!(
                        s, whole,
                        "{at}: a form with no such plot is drawn as it was"
                    );
                    continue;
                }
                let most = shorter.min(whole_plot - tiles_engine::MIN_PLOT);
                let gave = whole.height - s.height;
                assert!(
                    (-0.5..=most + 1.0).contains(&gave),
                    "{at}: the card is {gave} px shorter"
                );
                if gave > 0.5 {
                    shortened.push(form.name.clone());
                }
                assert_eq!(sizes(&s), sizes(&whole), "{at}: a text changed its size");
                for item in s.items.iter().filter(|i| i.text().is_some()) {
                    let b = text_box(&e, item);
                    assert!(
                        b.left >= s.card.left - 0.5
                            && b.right <= s.card.right + 0.5
                            && b.top >= s.card.top - 0.5
                            && b.bottom <= s.card.bottom + 0.5,
                        "{at}: {:?} runs off the card",
                        item.text()
                    );
                }
                assert!(
                    touching(&s) <= touching(&whole),
                    "{at}: {} pairs of texts touch, {} on the whole plot",
                    touching(&s),
                    touching(&whole)
                );
                for mark in s.marks() {
                    let b = mark.bounds();
                    assert!(
                        b.top >= s.card.top - 0.5 && b.bottom <= s.card.bottom + 0.5,
                        "{at}: a mark leaves the card"
                    );
                }
            }
        }
    }
    // The charts on a value axis give exactly what is asked; a line chart
    // at 68 px shorter is 68 px shorter.
    shortened.sort();
    shortened.dedup();
    for name in ["line", "column", "multi-line", "bar", "bar-line", "scatter"] {
        assert!(
            shortened.iter().any(|f| f == name),
            "{name} gave nothing: {shortened:?}"
        );
    }
    let line = tiles_intent::parse(&fixture("line").to_string()).unwrap();
    let opts = Options::default();
    let whole = e.scene_aligned(&line, &opts, among).unwrap();
    let short = e
        .scene_aligned(
            &line,
            &opts,
            tiles_engine::Align {
                shorter: 68.0,
                ..among
            },
        )
        .unwrap();
    assert!((whole.height - short.height - 68.0).abs() < 0.01);
    assert!((whole.plot.height() - short.plot.height() - 68.0).abs() < 0.01);
    let floor = e
        .scene_aligned(
            &line,
            &opts,
            tiles_engine::Align {
                shorter: 4000.0,
                ..among
            },
        )
        .unwrap();
    assert!((floor.plot.height() - tiles_engine::MIN_PLOT).abs() < 0.01);
}

/// Grouped columns whose values do not fit over their sub-bars take a y
/// axis; every tick label on it stays fully on the card at 432 px, in both
/// themes (C2, ADR-049).
#[test]
fn grouped_bar_worst_case_y_ticks_stay_on_the_card_at_432() {
    let e = engine();
    let v: serde_json::Value =
        serde_json::from_str(include_str!("intents/worst-case/grouped-bar-worst.json")).unwrap();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for &theme in &[light(), dark()] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width: 432.0,
                    theme,
                    ..Options::default()
                },
            )
            .unwrap();
        assert!(
            s.y_axis,
            "{}: the worst-case grouped columns take their y axis",
            theme.name()
        );
        let ticks: Vec<&Item> = s
            .part(Part::AxisLabel)
            .filter(|i| {
                matches!(
                    i.shape,
                    Shape::Text {
                        anchor: Anchor::End,
                        ..
                    }
                )
            })
            .collect();
        assert!(
            !ticks.is_empty(),
            "{}: the y axis draws its tick labels",
            theme.name()
        );
        for item in ticks {
            let b = text_box(&e, item);
            assert!(
                b.left >= s.card.left && b.right <= s.card.right,
                "{}: y tick {:?} runs off the card: {b:?} outside {:?}",
                theme.name(),
                item.text(),
                s.card
            );
        }
        for item in s.part(Part::Mark) {
            let Shape::Rect { rect, .. } = item.shape else {
                continue;
            };
            assert!(
                rect.left >= s.plot.left - 0.01 && rect.right <= s.plot.right + 0.01,
                "{}: column {rect:?} spills past the plot {:?}",
                theme.name(),
                s.plot
            );
        }
    }
}

/// A label too long for its room keeps the end it starts reading from: a
/// left-to-right name its left with the ellipsis after it, a right-to-left
/// name its right with the ellipsis before it, where the cut lands.
#[test]
fn a_cut_label_keeps_the_end_it_starts_reading_from() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents/worst-case/multi-line-rtl.json");
    let v = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let s = scene_of(&v).unwrap();
    let cut: Vec<String> = s
        .items
        .iter()
        .filter_map(|i| i.text().filter(|t| t.contains('…')).map(String::from))
        .collect();
    let arabic = cut
        .iter()
        .find(|t| t.contains('ع'))
        .expect("the Arabic name is cut");
    assert!(arabic.starts_with("…عبد"), "{arabic:?}");
    let latin = cut
        .iter()
        .find(|t| t.contains('A'))
        .expect("the Latin name is cut");
    assert!(
        latin.starts_with("Aleksandra") && latin.ends_with('…'),
        "{latin:?}"
    );
}

/// Two right-to-left names that cut alike each show the part where they
/// differ. An ellipsis on one side of that part marks a cut at the other
/// logical end, so it draws on the cut's side, as in a single cut name.
#[test]
fn right_to_left_names_that_cut_alike_keep_each_ellipsis_at_its_cut() {
    let pairs = [
        [
            "عبد الرحمن بن نور الهدى الإسكندراني",
            "عبد الرحمن بن نور الهدى القاسمي",
        ],
        [
            "عبد الرحمن بن نور الهدى الإسكندراني الكبير",
            "عبد الرحمن بن نور الهدى والإسكندراني الكبير",
        ],
        [
            "عبدالرحمنبننورالهدىالإسكندراني",
            "عبدالرحمنبننورالهدىالإسكندرانية",
        ],
    ];
    for names in pairs {
        let mut v: serde_json::Value =
            serde_json::from_str(include_str!("intents/worst-case/multi-line-rtl.json")).unwrap();
        for (i, row) in v["data"]["rows"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            row["who"] = names[i / 2].into();
        }
        let s = scene_of(&v).unwrap();
        let cut: Vec<String> = s
            .items
            .iter()
            .filter_map(|i| i.text().filter(|t| t.contains('…')).map(String::from))
            .collect();
        assert_eq!(cut.len(), 2, "{cut:?}");
        assert_ne!(cut[0], cut[1]);
        for t in &cut {
            let name = names
                .iter()
                .find(|n| t.split('…').all(|part| n.contains(part.trim())))
                .unwrap_or_else(|| panic!("{t:?} is from neither name"));
            if t.matches('…').count() != 1 {
                continue;
            }
            let kept = t.trim_matches('…');
            if t.starts_with('…') {
                assert!(
                    name.starts_with(kept),
                    "{t:?} has its ellipsis away from its cut"
                );
            } else if t.ends_with('…') {
                assert!(
                    name.ends_with(kept),
                    "{t:?} has its ellipsis away from its cut"
                );
            }
        }
    }
}

#[test]
fn value_labels_never_collide_with_axis_labels() {
    let e = engine();
    for form in tiles_engine::forms::EMBEDDED.iter().map(|(n, _)| *n) {
        for s in [scene(form), without_highlight(form)] {
            let axis: Vec<skia_safe::Rect> =
                s.part(Part::AxisLabel).map(|i| text_box(&e, i)).collect();
            for v in s.part(Part::Value) {
                let b = text_box(&e, v);
                for a in &axis {
                    assert!(
                        !overlaps(&b, a),
                        "{form}: value {:?} collides with an axis label",
                        v.text()
                    );
                }
            }
        }
    }
}

#[test]
fn scatter_labels_stay_inside_the_plot_and_points_off_its_edge() {
    let e = engine();
    let s = scene("scatter");
    let labels: Vec<&Item> = s.part(Part::Value).collect();
    assert_eq!(labels.len(), 1, "only the named point is labelled");
    let b = text_box(&e, labels[0]);
    let p = s.plot;
    assert!(
        b.left >= p.left && b.right <= p.right && b.top >= p.top && b.bottom <= p.bottom,
        "the Globex label {b:?} leaves the plot {:?}",
        s.plot
    );
    for m in s.marks() {
        let mb = m.bounds();
        assert!(
            mb.bottom < s.plot.bottom - 1.0 && mb.top > s.plot.top + 1.0,
            "a point sits on the plot edge"
        );
    }
}

/// `v` laid out in every theme the build carries, each with its palette.
fn in_every_theme(v: &serde_json::Value) -> Vec<(Scene, Palette)> {
    in_every_theme_aligned(v, Align::default())
}

/// [`in_every_theme`] for a card whose categories recur in another card of
/// its call: a bar chart keeps each category's own colour there, where a
/// lone one takes the tonal ramp (ADR-257).
fn in_every_theme_recurring(v: &serde_json::Value) -> Vec<(Scene, Palette)> {
    in_every_theme_aligned(
        v,
        Align {
            hues: true,
            ..Align::default()
        },
    )
}

fn in_every_theme_aligned(v: &serde_json::Value, align: Align) -> Vec<(Scene, Palette)> {
    let e = engine();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    Theme::all()
        .iter()
        .map(|&theme| {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let s = e.scene_aligned(&intent, &opts, align).unwrap();
            (s, e.tokens().palette(theme).clone())
        })
        .collect()
}

/// The legend swatches of a scene, as roles and colours.
fn legend_swatches(s: &Scene) -> Vec<(Emphasis, Rgba)> {
    s.part(Part::Legend)
        .filter(|i| i.text().is_none())
        .map(|i| (i.emphasis, i.color))
        .collect()
}

/// The categorical slot an unnamed bar `k`, counted from zero, takes: the
/// accent first, then the slots after it, wrapping and never the accent.
fn wrapped_bar_slot(k: usize, pal: &Palette) -> usize {
    if k == 0 {
        0
    } else {
        1 + (k - 1) % (pal.series - 1)
    }
}

/// A nine-bar card wraps through the slots after the accent and never back
/// to it: bar 6 is not the accent slot or colour, and only bar 0 is slot 0.
fn assert_nine_bars_wrap(form: &str, s: &Scene, pal: &Palette) {
    let theme = s.theme.name();
    for (k, m) in s.marks().enumerate() {
        let slot = wrapped_bar_slot(k, pal);
        assert_eq!(
            (m.emphasis, m.color),
            (Emphasis::Series(slot), pal.categorical[slot]),
            "ADR-240 {form} {theme}: bar {k} wraps past the last slot"
        );
        if k == 6 {
            assert_ne!(
                m.emphasis,
                Emphasis::Series(0),
                "ADR-240 {form} {theme}: bar 6 never takes the accent slot"
            );
            assert_ne!(
                m.color, pal.accent,
                "ADR-240 {form} {theme}: bar 6 is not the accent's colour"
            );
        }
        assert_eq!(
            m.emphasis == Emphasis::Series(0),
            k == 0,
            "ADR-240 {form} {theme}: only the first bar takes Series(0)"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn adr240_a_bar_card_draws_each_bar_in_its_own_category_colour() {
    let e = engine();
    for form in ["bar", "column"] {
        let v = fixture(form);
        let x = v["fields"]["x"].as_str().unwrap();
        let rows = v["data"]["rows"].as_array().unwrap();
        let order: Vec<String> = rows
            .iter()
            .map(|r| r[x].as_str().unwrap().to_string())
            .collect();
        let named_label = v["highlight"][0].as_str().unwrap().to_string();
        let unnamed_before = |label: &str| {
            order
                .iter()
                .filter(|l| **l != named_label)
                .take_while(|l| **l != label)
                .count()
        };
        for (s, pal) in in_every_theme_recurring(&v) {
            let theme = s.theme.name();
            let bad = v["claim"]["tone"] == "bad";
            let mut unnamed = 0usize;
            let mut named = 0usize;
            for m in s.marks() {
                if m.highlighted {
                    let want = if bad {
                        (Emphasis::Bad, pal.bad)
                    } else {
                        (Emphasis::Accent, pal.accent)
                    };
                    assert_eq!(
                        (m.emphasis, m.color),
                        want,
                        "ADR-240 {form} {theme}: a named bar takes the highlight"
                    );
                    named += 1;
                } else {
                    let row = m.datum.expect("a bar marks its row");
                    let label = rows[row][x].as_str().unwrap();
                    let k = unnamed_before(label);
                    let slot = 1 + k % (pal.series - 1);
                    assert_eq!(
                        (m.emphasis, m.color),
                        (Emphasis::Series(slot), pal.categorical[slot]),
                        "ADR-240 {form} {theme}: unnamed bar {k} is in slot {}",
                        slot + 1
                    );
                    unnamed += 1;
                }
            }
            assert!(named > 0 && unnamed > 0, "ADR-240 {form} {theme}");
        }
        let mut v = fixture(form);
        v.as_object_mut().unwrap().remove("highlight");
        v["title"] = "The finding names no mark".into();
        let x = v["fields"]["x"].as_str().unwrap();
        let order: Vec<String> = v["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r[x].as_str().unwrap().to_string())
            .collect();
        for (s, pal) in in_every_theme_recurring(&v) {
            let theme = s.theme.name();
            for m in s.marks() {
                let row = m.datum.expect("a bar marks its row");
                let label = v["data"]["rows"][row][x].as_str().unwrap();
                let k = order.iter().position(|l| l == label).unwrap();
                let slot = wrapped_bar_slot(k, &pal);
                assert_eq!(
                    (m.emphasis, m.color),
                    (Emphasis::Series(slot), pal.categorical[slot]),
                    "ADR-240 {form} {theme}: unnamed bar {k} wraps in the categorical order"
                );
            }
        }
    }
    // More bars than slots wrap, in the call's category order: bar is ranked
    // descending, so dictionary values keep the rows in the order sent.
    let rows: Vec<serde_json::Value> = (0..9)
        .map(|i| serde_json::json!({"c": format!("C{i}"), "v": 100 - i}))
        .collect();
    let fields = serde_json::json!({"x": "c", "y": "v"});
    for form in ["bar", "column"] {
        let v = intent(form, &fields, &rows);
        for (s, pal) in in_every_theme_recurring(&v) {
            assert_nine_bars_wrap(form, &s, &pal);
        }
        let mut named = v.clone();
        named["highlight"] = serde_json::json!(["C4"]);
        for (s, pal) in in_every_theme_recurring(&named) {
            let theme = s.theme.name();
            let mut unnamed = 0usize;
            for (k, m) in s.marks().enumerate() {
                let row = m.datum.expect("a bar marks its row");
                if row == 4 {
                    assert_eq!(
                        (m.emphasis, m.color),
                        (Emphasis::Accent, pal.accent),
                        "ADR-240 {form} {theme}: C4 is named"
                    );
                } else {
                    let slot = 1 + unnamed % (pal.series - 1);
                    assert_eq!(
                        (m.emphasis, m.color),
                        (Emphasis::Series(slot), pal.categorical[slot]),
                        "ADR-240 {form} {theme}: unnamed bar {unnamed} at mark {k}"
                    );
                    unnamed += 1;
                }
            }
        }
    }
    let _ = e;
}

#[test]
fn adr240_a_bad_finding_names_its_bar_in_red_and_the_rest_keep_their_colours() {
    let mut v = fixture("bar");
    v["claim"]["tone"] = "bad".into();
    let x = v["fields"]["x"].as_str().unwrap();
    let rows = v["data"]["rows"].as_array().unwrap();
    let order: Vec<String> = rows
        .iter()
        .map(|r| r[x].as_str().unwrap().to_string())
        .collect();
    let named_label = v["highlight"][0].as_str().unwrap().to_string();
    for (s, pal) in in_every_theme_recurring(&v) {
        let theme = s.theme.name();
        let mut unnamed = 0usize;
        for m in s.marks() {
            if m.highlighted {
                assert_eq!(
                    (m.emphasis, m.color),
                    (Emphasis::Bad, pal.bad),
                    "ADR-240 {theme}: a named bar on a bad finding is red"
                );
            } else {
                let row = m.datum.expect("a bar marks its row");
                let label = rows[row][x].as_str().unwrap();
                let k = order
                    .iter()
                    .filter(|l| **l != named_label)
                    .take_while(|l| **l != label)
                    .count();
                let slot = 1 + k % (pal.series - 1);
                assert_eq!(
                    (m.emphasis, m.color),
                    (Emphasis::Series(slot), pal.categorical[slot]),
                    "ADR-240 {theme}: unnamed bar {k}"
                );
                unnamed += 1;
            }
        }
        assert!(unnamed > 0, "ADR-240 {theme}: no unnamed bars");
    }
}

#[test]
fn adr240_a_bar_keeps_its_category_colour_in_any_order() {
    use std::collections::BTreeMap;
    let e = engine();
    let opts = Options::default();
    let label = |intent: &tiles_intent::Intent, row: usize| {
        let x = intent.column("x").unwrap();
        intent.table.rows[row][x].label()
    };
    let fills = |scene: &Scene, intent: &tiles_intent::Intent| {
        scene
            .marks()
            .map(|m| {
                let row = m.datum.expect("a column marks its row");
                (label(intent, row), (m.emphasis, m.color))
            })
            .collect::<BTreeMap<_, _>>()
    };
    let descending = |intent: &tiles_intent::Intent| {
        let y = intent.column("y").unwrap();
        let mut out = intent.clone();
        out.table
            .rows
            .sort_by(|a, b| b[y].number().unwrap().total_cmp(&a[y].number().unwrap()));
        out
    };
    // The column card with nothing named keeps each week's colour when its
    // rows are reordered largest first.
    let mut v = fixture("column");
    v.as_object_mut().unwrap().remove("highlight");
    let unsorted = tiles_intent::parse(&v.to_string()).unwrap();
    let sorted = descending(&unsorted);
    let before = e.scene(&unsorted, &opts).unwrap();
    let after = e
        .scene_keeping(&sorted, &unsorted, &opts, Align::default())
        .unwrap();
    let before = fills(&before, &unsorted);
    let after = fills(&after, &sorted);
    assert_eq!(before, after, "a sorted column recoloured a week");
    assert_eq!(before["W1"].0, Emphasis::Series(0), "W1 is the accent");
    // With a highlight, the named week keeps its named colour and every
    // other week keeps its own colour through the sort.
    let mut v2 = v.clone();
    v2["highlight"] = serde_json::json!(["W3"]);
    let unsorted = tiles_intent::parse(&v2.to_string()).unwrap();
    let sorted = descending(&unsorted);
    let before = e.scene(&unsorted, &opts).unwrap();
    let after = e
        .scene_keeping(&sorted, &unsorted, &opts, Align::default())
        .unwrap();
    let before = fills(&before, &unsorted);
    let after = fills(&after, &sorted);
    assert_eq!(
        before, after,
        "a sorted highlighted column recoloured a week"
    );
    // A bar card sorts its rows itself, but its colours stay with the
    // categories in the order the call gave them.
    let rows = vec![
        serde_json::json!({"c": "A", "v": 10}),
        serde_json::json!({"c": "B", "v": 40}),
        serde_json::json!({"c": "C", "v": 20}),
        serde_json::json!({"c": "D", "v": 30}),
    ];
    let fields = serde_json::json!({"x": "c", "y": "v"});
    let v = intent("bar", &fields, &rows);
    for (s, pal) in in_every_theme_recurring(&v) {
        let theme = s.theme.name();
        for m in s.marks() {
            let row = m.datum.expect("a bar marks its row");
            let slot = wrapped_bar_slot(row, &pal);
            assert_eq!(
                (m.emphasis, m.color),
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 bar {theme}: {} takes its category's slot",
                rows[row]["c"].as_str().unwrap()
            );
        }
    }
}

#[test]
fn adr240_a_bar_without_a_value_takes_no_colour_slot() {
    use std::collections::BTreeMap;
    let weeks = |null_week: &str| {
        let mut v = fixture("column");
        v.as_object_mut().unwrap().remove("highlight");
        v["data"]["rows"] = serde_json::Value::Array(
            (1..=7)
                .map(|i| {
                    let week = format!("W{i}");
                    let signups = if week == null_week {
                        serde_json::Value::Null
                    } else {
                        serde_json::json!(400 + i)
                    };
                    serde_json::json!({"week": week, "signups": signups})
                })
                .collect(),
        );
        v
    };
    let fills = |v: &serde_json::Value, s: &Scene| {
        let rows = v["data"]["rows"].as_array().unwrap();
        s.marks()
            .map(|m| {
                let row = m.datum.expect("a column marks its row");
                let label = rows[row]["week"].as_str().unwrap().to_string();
                (label, (m.emphasis, m.color))
            })
            .collect::<BTreeMap<_, _>>()
    };
    // W4 has no value: the six drawn columns take the first six slots in
    // the call's order, each in its own colour.
    let v = weeks("W4");
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let fills = fills(&v, &s);
        assert_eq!(fills.len(), 6, "ADR-240 column {theme}: six drawn columns");
        let order = ["W1", "W2", "W3", "W5", "W6", "W7"];
        let mut colours = std::collections::HashSet::new();
        for (slot, label) in order.iter().enumerate() {
            assert_eq!(
                fills[*label],
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 column {theme}: {label} takes slot {slot}"
            );
            colours.insert(fills[*label].1);
        }
        assert_eq!(
            colours.len(),
            6,
            "ADR-240 column {theme}: no two drawn columns share a colour"
        );
    }
    // W1 has no value: W2 takes the accent and the rest follow in order.
    let v = weeks("W1");
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let fills = fills(&v, &s);
        assert_eq!(fills.len(), 6, "ADR-240 column {theme}: six drawn columns");
        let order = ["W2", "W3", "W4", "W5", "W6", "W7"];
        for (slot, label) in order.iter().enumerate() {
            assert_eq!(
                fills[*label],
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 column {theme}: {label} takes slot {slot}"
            );
        }
        assert_eq!(
            fills["W2"],
            (Emphasis::Series(0), pal.accent),
            "ADR-240 column {theme}: W2 takes the accent"
        );
    }
    // With W3 named and W4 without a value, W3 keeps the named colour and
    // the five unnamed drawn columns take slots 1 to 5 in order.
    let mut v = weeks("W4");
    v["highlight"] = serde_json::json!(["W3"]);
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let fills = fills(&v, &s);
        assert_eq!(fills.len(), 6, "ADR-240 column {theme}: six drawn columns");
        assert_eq!(
            fills["W3"],
            (Emphasis::Bad, pal.bad),
            "ADR-240 column {theme}: W3 takes the named colour"
        );
        for (k, label) in ["W1", "W2", "W5", "W6", "W7"].iter().enumerate() {
            let slot = 1 + k;
            assert_eq!(
                fills[*label],
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 column {theme}: unnamed {label} takes slot {slot}"
            );
        }
    }
}

#[test]
fn adr240_series_beside_a_named_series_take_the_slots_after_the_accent() {
    // The grouped-bar fixture's title names 2026, the second series.
    for (s, pal) in in_every_theme(&fixture("grouped-bar")) {
        let theme = s.theme.name();
        for m in s.marks() {
            let row = m.datum.expect("a bar marks its row");
            let is_2026 = row % 2 == 1;
            let want = if is_2026 {
                (Emphasis::Accent, pal.accent)
            } else {
                (Emphasis::Series(1), pal.categorical[1])
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "ADR-240 grouped-bar {theme}: {}",
                if is_2026 { "2026" } else { "2025" }
            );
        }
        assert_eq!(
            legend_swatches(&s),
            vec![
                (Emphasis::Series(1), pal.categorical[1]),
                (Emphasis::Accent, pal.accent),
            ],
            "ADR-240 grouped-bar {theme}: the legend matches the marks"
        );
    }
    // Stacked-bar, Enterprise named third of three.
    for (s, pal) in in_every_theme(&fixture("stacked-bar")) {
        let theme = s.theme.name();
        for m in s.marks() {
            let row = m.datum.expect("a segment marks its row");
            let plan = fixture("stacked-bar")["data"]["rows"][row]["plan"]
                .as_str()
                .unwrap()
                .to_string();
            let want = match plan.as_str() {
                "Enterprise" => (Emphasis::Accent, pal.accent),
                "Starter" => (Emphasis::Series(1), pal.categorical[1]),
                "Growth" => (Emphasis::Series(2), pal.categorical[2]),
                other => panic!("unknown plan {other}"),
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "ADR-240 stacked-bar {theme}: {plan}"
            );
        }
        assert_eq!(
            legend_swatches(&s),
            vec![
                (Emphasis::Series(1), pal.categorical[1]),
                (Emphasis::Series(2), pal.categorical[2]),
                (Emphasis::Accent, pal.accent),
            ],
            "ADR-240 stacked-bar {theme}: the legend matches the marks"
        );
    }
    // 100% stacked, Chat named first of four.
    for (s, pal) in in_every_theme(&fixture("stacked-100-bar")) {
        let theme = s.theme.name();
        for m in s.marks() {
            let row = m.datum.expect("a segment marks its row");
            let channel = fixture("stacked-100-bar")["data"]["rows"][row]["channel"]
                .as_str()
                .unwrap()
                .to_string();
            let want = match channel.as_str() {
                "Chat" => (Emphasis::Accent, pal.accent),
                "Email" => (Emphasis::Series(1), pal.categorical[1]),
                "Phone" => (Emphasis::Series(2), pal.categorical[2]),
                "Other" => (Emphasis::Series(3), pal.categorical[3]),
                other => panic!("unknown channel {other}"),
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "ADR-240 stacked-100-bar {theme}: {channel}"
            );
        }
        assert_eq!(
            legend_swatches(&s),
            vec![
                (Emphasis::Accent, pal.accent),
                (Emphasis::Series(1), pal.categorical[1]),
                (Emphasis::Series(2), pal.categorical[2]),
                (Emphasis::Series(3), pal.categorical[3]),
            ],
            "ADR-240 stacked-100-bar {theme}: the legend matches the marks"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn adr240_a_bar_line_keeps_its_line_slot_and_its_column_colours_when_the_line_is_named() {
    let token_marks = engine().tokens().marks.clone();
    for (s, pal) in in_every_theme(&fixture("bar-line")) {
        let theme = s.theme.name();
        for m in s.marks() {
            match m.shape {
                Shape::Rect { .. } => {
                    let row = m.datum.expect("a column marks its row");
                    let (slot, want) = if row % 2 == 0 {
                        (0, Emphasis::Series(0))
                    } else {
                        (1, Emphasis::Series(1))
                    };
                    assert_eq!(
                        (m.emphasis, m.color),
                        (want, pal.categorical[slot]),
                        "ADR-240 bar-line {theme}: column row {row}"
                    );
                    assert!(
                        !m.highlighted,
                        "ADR-240 bar-line {theme}: columns stay unlit"
                    );
                }
                Shape::Line { width, .. } => {
                    assert_eq!(
                        (m.emphasis, m.color),
                        (Emphasis::Series(2), pal.categorical[2]),
                        "ADR-240 bar-line {theme}: the named line keeps slot 3"
                    );
                    assert!(
                        (width - token_marks.line_width_named).abs() < 1e-6,
                        "M4 {theme}: the named line is firm"
                    );
                }
                _ => {}
            }
        }
    }
    // With nothing named the colours are the same, at the ordinary width.
    let mut v = fixture("bar-line");
    v.as_object_mut().unwrap().remove("highlight");
    v["title"] = "The finding names no mark".into();
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        let Shape::Line { width, .. } = line.shape else {
            unreachable!()
        };
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 bar-line {theme}: unnamed line slot"
        );
        assert!(
            (width - token_marks.line_width).abs() < 1e-6,
            "M4 {theme}: the unnamed line is ordinary width"
        );
        for m in s.marks().filter(|m| matches!(m.shape, Shape::Rect { .. })) {
            let row = m.datum.expect("a column marks its row");
            let slot = row % 2;
            assert_eq!(
                (m.emphasis, m.color),
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 bar-line {theme}: column row {row}"
            );
        }
    }
    // A bad finding that names the line keeps it, and every dot on it, in
    // its own slot at the named width: red over the ocean columns broke the
    // line up where it crossed them, so the bad reading is carried by the
    // title and the line's values instead.
    let mut bad = fixture("bar-line");
    bad["claim"]["tone"] = "bad".into();
    for (s, pal) in in_every_theme(&bad) {
        let theme = s.theme.name();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        let Shape::Line { width, .. } = line.shape else {
            unreachable!()
        };
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "K2 {theme}: a bad finding's named line keeps slot 3, not red"
        );
        assert!(
            (width - token_marks.line_width_named).abs() < 1e-6,
            "M4 {theme}: the named bad line is firm"
        );
        let dots: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
            .collect();
        assert_eq!(dots.len(), 6, "K2 {theme}: a dot on every month");
        for dot in dots {
            assert_eq!(
                (dot.emphasis, dot.color),
                (Emphasis::Series(2), pal.categorical[2]),
                "K2 {theme}: a bad finding's line dots keep slot 3, not red"
            );
        }
        for m in s.marks().filter(|m| matches!(m.shape, Shape::Rect { .. })) {
            let row = m.datum.expect("a column marks its row");
            let slot = row % 2;
            assert_eq!(
                (m.emphasis, m.color),
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 bad bar-line {theme}: column row {row}"
            );
        }
    }
    // A one-series bar-line naming its line: column slot 1, line slot 3.
    let rows: Vec<serde_json::Value> = ["W1", "W2", "W3", "W4"]
        .iter()
        .enumerate()
        .map(|(i, w)| serde_json::json!({"week": w, "orders": 100 + i, "refund rate": 2.0 + f64::from(u32::try_from(i).unwrap()) * 0.5}))
        .collect();
    let one = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "Refund rate rose",
        "claim": {"kind": "trend", "tone": "good"},
        "highlight": ["refund rate"],
        "fields": {"x": "week", "y": "orders", "line": "refund rate"},
        "data": {"rows": rows}
    });
    for (s, pal) in in_every_theme(&one) {
        let theme = s.theme.name();
        for m in s.marks().filter(|m| matches!(m.shape, Shape::Rect { .. })) {
            assert_eq!(
                (m.emphasis, m.color),
                (Emphasis::Series(0), pal.categorical[0]),
                "ADR-240 one-series bar-line {theme}: column"
            );
        }
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        let Shape::Line { width, .. } = line.shape else {
            unreachable!()
        };
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 one-series bar-line {theme}: named line keeps slot 3"
        );
        assert!(
            (width - token_marks.line_width_named).abs() < 1e-6,
            "M4 {theme}: the named line is firm"
        );
    }
}

/// The unpremultiplied pixels of `scene` drawn at `scale`, row by row, with
/// the image's width and height.
fn drawn_pixels(e: &Engine, scene: &Scene, scale: f32) -> (Vec<u8>, usize, usize) {
    use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};
    let png = e.png(scene, scale).expect("the card draws");
    let image = Image::from_encoded(Data::new_copy(&png)).expect("a PNG");
    let (w, h) = (image.width(), image.height());
    let row = usize::try_from(w).unwrap() * 4;
    let mut rgba = vec![0; row * usize::try_from(h).unwrap()];
    assert!(image.read_pixels(
        &ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None),
        &mut rgba,
        row,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    ));
    (
        rgba,
        usize::try_from(w).unwrap(),
        usize::try_from(h).unwrap(),
    )
}

/// How far `p` is from the polyline through `points`.
fn to_polyline(p: (f32, f32), points: &[(f32, f32)]) -> f32 {
    points
        .windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len2 = dx * dx + dy * dy;
            let t = if len2 > 0.0 {
                (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
        })
        .fold(f32::INFINITY, f32::min)
}

/// Whether a box holds a point.
trait HoldsPoint {
    fn holds_point(&self, p: (f32, f32)) -> bool;
}

impl HoldsPoint for skia_safe::Rect {
    fn holds_point(&self, p: (f32, f32)) -> bool {
        p.0 >= self.left && p.0 <= self.right && p.1 >= self.top && p.1 <= self.bottom
    }
}

/// Whether two colours are within `tol` of each other in every channel.
fn near_colour(a: Rgba, b: Rgba, tol: u8) -> bool {
    a.r.abs_diff(b.r) <= tol && a.g.abs_diff(b.g) <= tol && a.b.abs_diff(b.b) <= tol
}

/// Where a bar-line's line or one of its dots crosses a column, a halo in
/// the card's colour, 1.5 px wide, parts it from the column, so the line's
/// edge reads at card-against-column contrast whatever the line's colour,
/// on a good finding and a bad one. Off the columns the card draws as it
/// did: a gridline runs up to the line's own edge, with no halo cut in it.
/// Measured on the drawn pixels at scale 2, one device pixel at a time, each
/// judged at its centre's distance from the line.
#[test]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::too_many_lines
)] // Pixel indices inside the image; geometry's usual short names.
fn a_bar_lines_line_and_dots_wear_a_card_halo_over_its_columns_only() {
    let e = engine();
    let scale = 2.0;
    // Columns falling while the rate rises: the line runs through the tall
    // columns on the left and over bare card and gridlines on the right.
    let rows: Vec<serde_json::Value> = [
        ("Jan", 100, 1.0),
        ("Feb", 92, 1.8),
        ("Mar", 78, 2.9),
        ("Apr", 55, 4.1),
        ("May", 34, 5.2),
        ("Jun", 20, 6.0),
    ]
    .iter()
    .map(|(m, o, r)| serde_json::json!({"month": m, "orders": o, "refund rate": r}))
    .collect();
    let mut crossing = intent(
        "bar-line",
        &serde_json::json!({"x": "month", "y": "orders", "line": "refund rate"}),
        &rows,
    );
    crossing["line_unit"] = "percent".into();
    crossing["title"] = "Refund rate rose as orders fell".into();
    crossing["claim"] = serde_json::json!({"kind": "trend", "tone": "good"});
    let mut crossing_bad = crossing.clone();
    crossing_bad["claim"]["tone"] = "bad".into();
    let mut two_bad = fixture("bar-line");
    two_bad["claim"]["tone"] = "bad".into();
    let (mut on_line, mut on_dots, mut beyond, mut off) = (0, 0, 0, 0);
    for v in [&crossing, &crossing_bad, &two_bad] {
        for (s, pal) in in_every_theme(v) {
            let theme = s.theme.name();
            let (rgba, w, h) = drawn_pixels(&e, &s, scale);
            // The device pixel whose centre is nearest CSS `p`, as that
            // centre in CSS px and its colour.
            let pixel = |(x, y): (f32, f32)| -> Option<((f32, f32), Rgba)> {
                let (px, py) = ((x * scale).floor(), (y * scale).floor());
                if px < 0.0 || py < 0.0 || px as usize >= w || py as usize >= h {
                    return None;
                }
                let at = (py as usize * w + px as usize) * 4;
                let c = Rgba {
                    r: rgba[at],
                    g: rgba[at + 1],
                    b: rgba[at + 2],
                    a: rgba[at + 3],
                };
                Some((((px + 0.5) / scale, (py + 0.5) / scale), c))
            };
            let line = s
                .marks()
                .find(|m| matches!(m.shape, Shape::Line { .. }))
                .expect("a line");
            let Shape::Line { points, width } = &line.shape else {
                unreachable!()
            };
            let half = width / 2.0;
            // Each column as drawn: a soft column (ADR-256) is its colour at
            // its fill over the card.
            let columns: Vec<(skia_safe::Rect, Rgba)> = s
                .marks()
                .filter_map(|m| match m.shape {
                    Shape::Rect { rect, .. } => Some((
                        rect,
                        match m.finish {
                            tiles_engine::scene::Finish::Soft(a) => {
                                let mix = |c: u8, k: u8| {
                                    (f32::from(c) * a + f32::from(k) * (1.0 - a)).round() as u8
                                };
                                Rgba {
                                    r: mix(m.color.r, pal.card.r),
                                    g: mix(m.color.g, pal.card.g),
                                    b: mix(m.color.b, pal.card.b),
                                    a: 255,
                                }
                            }
                            _ => m.color,
                        },
                    )),
                    _ => None,
                })
                .collect();
            let dots: Vec<(f32, f32, f32)> = s
                .marks()
                .filter_map(|m| match m.shape {
                    Shape::Circle { cx, cy, r } => Some((cx, cy, r)),
                    _ => None,
                })
                .collect();
            // Written words and their knockouts, which the samples keep off.
            let words: Vec<skia_safe::Rect> = s
                .items
                .iter()
                .filter_map(|i| {
                    if i.text().is_some() {
                        Some(text_box(&e, i).with_outset((2.5, 2.5)))
                    } else if i.part == Part::Knockout {
                        Some(i.bounds().with_outset((1.0, 1.0)))
                    } else {
                        None
                    }
                })
                .collect();
            let clear = |p: (f32, f32), dot_room: f32| {
                !words.iter().any(|b| b.holds_point(p))
                    && dots
                        .iter()
                        .all(|&(cx, cy, r)| (p.0 - cx).hypot(p.1 - cy) > r + dot_room)
            };
            // The column whose inside, 1.5 px in from its edges, holds `p`.
            let inside = |p: (f32, f32)| {
                columns.iter().find(|(r, _)| {
                    p.0 > r.left + 1.5
                        && p.0 < r.right - 1.5
                        && p.1 > r.top + 1.5
                        && p.1 < r.bottom - 1.5
                })
            };
            let near_any = |p: (f32, f32)| {
                columns
                    .iter()
                    .any(|(r, _)| r.with_outset((1.5, 1.5)).holds_point(p))
            };
            // Beside the line, along every segment on both sides.
            for seg in points.windows(2) {
                let (a, b) = (seg[0], seg[1]);
                let len = (b.0 - a.0).hypot(b.1 - a.1);
                let (ux, uy) = ((b.0 - a.0) / len, (b.1 - a.1) / len);
                let steps = (len * 4.0) as usize;
                for k in 0..=steps {
                    let t = k as f32 / 4.0;
                    for side in [-1.0, 1.0] {
                        for (gap, judge_beyond) in [(0.8, false), (2.7, true)] {
                            let q = (
                                a.0 + ux * t - side * uy * (half + gap),
                                a.1 + uy * t + side * ux * (half + gap),
                            );
                            let Some((c, colour)) = pixel(q) else {
                                continue;
                            };
                            let d = to_polyline(c, points) - half;
                            if !clear(c, 3.5) {
                                continue;
                            }
                            if !judge_beyond
                                && (0.55..=1.05).contains(&d)
                                && let Some((_, col)) = inside(c)
                            {
                                assert!(
                                    near_colour(colour, pal.card, 12),
                                    "{theme}: {c:?}, {d:.2} px off the line over a column, draws {colour:?}, not the card {:?} (column {col:?})",
                                    pal.card
                                );
                                on_line += 1;
                            }
                            if judge_beyond
                                && (2.45..=2.95).contains(&d)
                                && let Some((_, col)) = inside(c)
                            {
                                assert!(
                                    near_colour(colour, *col, 12),
                                    "{theme}: {c:?}, {d:.2} px off the line over a column, draws {colour:?}, not the column {col:?}: the halo is wider than 2 px"
                                );
                                beyond += 1;
                            }
                        }
                    }
                }
            }
            // Around every dot over a column.
            for &(cx, cy, r) in &dots {
                let reach = ((r + 1.5) * scale).ceil() as i32;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let q = (cx + dx as f32 / scale, cy + dy as f32 / scale);
                        let Some((c, colour)) = pixel(q) else {
                            continue;
                        };
                        let d = (c.0 - cx).hypot(c.1 - cy) - r;
                        if !(0.55..=1.05).contains(&d) || to_polyline(c, points) < half + 0.55 {
                            continue;
                        }
                        if !words.iter().all(|b| !b.holds_point(c)) {
                            continue;
                        }
                        // Clear of every other dot, which draws its own.
                        if dots.iter().any(|&(ox, oy, or)| {
                            (ox, oy) != (cx, cy) && (c.0 - ox).hypot(c.1 - oy) <= or + 0.55
                        }) {
                            continue;
                        }
                        if inside(c).is_some() {
                            assert!(
                                near_colour(colour, pal.card, 12),
                                "{theme}: {c:?}, {d:.2} px off the dot at ({cx}, {cy}) over a column, draws {colour:?}, not the card {:?}",
                                pal.card
                            );
                            on_dots += 1;
                        }
                    }
                }
            }
            // Off the columns, every gridline the line crosses keeps its
            // colour right up to the line's edge.
            for g in s.part(Part::Grid) {
                let Shape::Line { points: run, .. } = &g.shape else {
                    continue;
                };
                let (gy, xa, xb) = (run[0].1, run[0].0, run[1].0);
                // The two device rows a 1 px gridline fills once set on
                // whole device pixels.
                let rows_at = [
                    ((gy * scale).round() - 0.5) / scale,
                    ((gy * scale).round() + 0.5) / scale,
                ];
                for seg in points.windows(2) {
                    let (a, b) = (seg[0], seg[1]);
                    if (a.1 - gy) * (b.1 - gy) > 0.0 || (a.1 - b.1).abs() < 1e-3 {
                        continue;
                    }
                    let cx = a.0 + (b.0 - a.0) * (gy - a.1) / (b.1 - a.1);
                    for y in rows_at {
                        for k in -40..=40 {
                            let x = cx + k as f32 / scale;
                            let Some((c, colour)) = pixel((x, y)) else {
                                continue;
                            };
                            let d = to_polyline(c, points) - half;
                            if !(0.55..=1.05).contains(&d)
                                || c.0 < xa + 1.0
                                || c.0 > xb - 1.0
                                || near_any(c)
                                || !clear(c, 3.5)
                            {
                                continue;
                            }
                            assert!(
                                near_colour(colour, pal.grid, 6),
                                "{theme}: the gridline at {gy} draws {colour:?} at {c:?}, {d:.2} px off the line, not its {:?}: a halo reached off the columns",
                                pal.grid
                            );
                            off += 1;
                        }
                    }
                }
            }
        }
    }
    assert!(
        on_line >= 20,
        "the line crosses columns at {on_line} judged pixels, too few to judge"
    );
    assert!(
        on_dots >= 10,
        "dots sit on columns at {on_dots} judged pixels, too few to judge"
    );
    assert!(
        beyond >= 20,
        "{beyond} judged pixels past the halo, too few to judge"
    );
    assert!(
        off >= 4,
        "the line crosses gridlines off the columns at {off} judged pixels, too few to judge"
    );
}

/// The faint red plate opacities a change chip may stand on, strongest
/// first (ADR-255).
const CHIP_PLATE_OPACITIES: [f32; 8] = [0.16, 0.14, 0.12, 0.10, 0.08, 0.06, 0.04, 0.02];

/// The change chip of a bar-line scene: its text item and the plate under
/// it, where it has one. The chip is the only value written in red that
/// says what its change is against.
fn change_chip(s: &Scene) -> Option<(&Item, Option<&Item>)> {
    let at = s
        .items
        .iter()
        .position(|i| i.part == Part::Value && i.text().is_some_and(|t| t.contains(" vs ")))?;
    let plate = s.items[..at].iter().rev().find(|i| {
        i.part == Part::Guide
            && i.emphasis == Emphasis::Bad
            && matches!(i.shape, Shape::Rect { .. })
    });
    Some((&s.items[at], plate))
}

/// A bar-line whose bad finding names its line carries the bad reading in a
/// red change chip beside its subtitle: the line's change from its first
/// reading to its last, signed, in points for a percent line, and what it
/// is against, in red on the strongest faint red plate that keeps the text
/// at 4.5:1 in the theme it is drawn in, or on none where no faint plate
/// does (a design pack's house light red). A good finding, or a bad one that names a month, writes no chip.
#[test]
#[allow(clippy::too_many_lines)]
fn a_bad_bar_line_carries_its_change_in_a_red_chip_beside_its_subtitle() {
    let e = engine();
    let mut rose = fixture("bar-line");
    rose["claim"]["tone"] = "bad".into();
    let mut fell = fixture("bar-line-combo");
    fell["claim"]["tone"] = "bad".into();
    // The period it is against reads as the axis writes it, not as stored
    // (the combo's months are ISO dates).
    for (v, starts) in [
        (&rose, "+3.0 pts vs Jan"),
        (&fell, "\u{2212}0.65 pts vs Jan"),
    ] {
        for (s, pal) in in_every_theme(v) {
            let theme = s.theme.name();
            let (chip, plate) = change_chip(&s)
                .unwrap_or_else(|| panic!("{theme}: a bad named line writes a change chip"));
            let text = chip.text().unwrap();
            assert!(
                text == starts,
                "{theme}: the chip reads {text:?}, not {starts:?}"
            );
            assert_eq!(
                (chip.emphasis, chip.color),
                (Emphasis::Bad, pal.bad),
                "{theme}: the chip's text is red"
            );
            let sub = s
                .part(Part::Subtitle)
                .last()
                .expect("a bar-line card writes a subtitle");
            let (Shape::Text { y: sub_y, .. }, Shape::Text { y: chip_y, .. }) =
                (&sub.shape, &chip.shape)
            else {
                unreachable!()
            };
            assert!(
                (sub_y - chip_y).abs() < 0.5,
                "{theme}: the chip stands on the subtitle's line ({chip_y} vs {sub_y})"
            );
            let (sub_box, chip_box) = (text_box(&e, sub), text_box(&e, chip));
            assert!(
                chip_box.left >= sub_box.right + 6.0,
                "{theme}: the chip {chip_box:?} stands beside the subtitle {sub_box:?}"
            );
            let inner = s.card.right - e.tokens().card.border - e.tokens().card.padding;
            assert!(
                chip_box.right <= inner + 0.5,
                "{theme}: the chip {chip_box:?} stays inside the card's padding, {inner}"
            );
            // The plate is chosen in the theme the card is drawn in: the
            // strongest faint red that keeps the red text at 4.5:1 on it
            // there, or none where no faint red does.
            let want = CHIP_PLATE_OPACITIES
                .into_iter()
                .find(|&a| pal.bad.contrast(pal.card.mix(pal.bad, a)) >= 4.5);
            let Some(want) = want else {
                assert!(
                    plate.is_none(),
                    "{theme}: no faint plate keeps the red text at 4.5:1 here, so the chip stands on none"
                );
                continue;
            };
            let plate = plate.unwrap_or_else(|| panic!("{theme}: the chip stands on a plate"));
            assert_eq!(
                Rgba {
                    a: 255,
                    ..plate.color
                },
                pal.bad,
                "{theme}: the plate is red"
            );
            assert_eq!(
                plate.color,
                pal.bad.with_opacity(want),
                "{theme}: the plate is the strongest faint red, {want}, that keeps the text at 4.5:1 in this theme"
            );
            let plate_box = plate.bounds();
            assert!(
                plate_box.left <= chip_box.left - 2.0
                    && plate_box.right >= chip_box.right + 2.0
                    && plate_box.top <= chip_box.top
                    && plate_box.bottom >= chip_box.bottom,
                "{theme}: the plate {plate_box:?} holds the chip's text {chip_box:?}"
            );
            let under = pal.card.mix(
                Rgba {
                    a: 255,
                    ..plate.color
                },
                f32::from(plate.color.a) / 255.0,
            );
            let ratio = pal.bad.contrast(under);
            assert!(
                ratio >= 4.5,
                "{theme}: the chip's text reads {ratio:.2}:1 on its plate"
            );
        }
    }
    // The line's values keep its text colour: only a named month is red.
    for (s, pal) in in_every_theme(&rose) {
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        let want = bar_line_text(&pal, (line.emphasis, line.color));
        for value in s
            .part(Part::Value)
            .filter(|t| t.text().is_some_and(|t| t.ends_with('%')))
        {
            assert_eq!(
                (value.emphasis, value.color),
                want,
                "{}: the line value {:?} keeps the line's text colour",
                s.theme.name(),
                value.text()
            );
        }
    }
    // No chip on a good finding, or on a bad one that names a month.
    let good = fixture("bar-line");
    let mut month = fixture("bar-line");
    month["claim"]["tone"] = "bad".into();
    month["highlight"] = serde_json::json!(["Jun"]);
    month["title"] = "Trials peaked in Jun".into();
    for v in [&good, &month] {
        for (s, _) in in_every_theme(v) {
            assert!(
                change_chip(&s).is_none(),
                "{}: {:?} writes no change chip",
                s.theme.name(),
                v["title"]
            );
        }
    }
}

/// A focus moves nothing on a bad bar-line (ADR-078): the change chip the
/// call's finding writes stays where the call drew it, with the same text,
/// and the plot keeps its place, whatever value is focused, at a width where
/// the chip sits beside the subtitle and one where it takes a line of its own.
#[test]
fn a_focus_keeps_a_bad_bar_lines_change_chip_and_its_plot_in_place() {
    let e = engine();
    let mut v = fixture("bar-line");
    v["claim"]["tone"] = "bad".into();
    let call = tiles_intent::parse(&v.to_string()).unwrap();
    let mut values: Vec<String> = ["Trials", "Visitors", "trial rate"]
        .map(String::from)
        .to_vec();
    values.extend(
        v["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["month"].as_str().unwrap().to_string()),
    );
    values.dedup();
    let mut judged = 0;
    for width in [360.0, 640.0] {
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                width,
                ..Options::default()
            };
            let before = e.scene(&call, &opts).unwrap();
            let chip = |s: &Scene| {
                change_chip(s).map(|(i, _)| match &i.shape {
                    Shape::Text { text, x, y, .. } => (text.clone(), *x, *y),
                    _ => unreachable!(),
                })
            };
            let was = chip(&before)
                .unwrap_or_else(|| panic!("{width} px: a bad named line writes a change chip"));
            for value in &values {
                let Ok(after) = e.scene(&focused_on(&call, value), &opts) else {
                    continue;
                };
                assert_eq!(
                    chip(&after).as_ref(),
                    Some(&was),
                    "{width} px {}: a focus on {value} keeps the chip",
                    theme.name()
                );
                assert_eq!(
                    after.plot,
                    before.plot,
                    "{width} px {}: a focus on {value} keeps the plot in place",
                    theme.name()
                );
                judged += 1;
            }
        }
    }
    assert!(
        judged >= 2 * values.len(),
        "only {judged} focuses were judged"
    );
}

/// A bad bar-line whose line the highlight names, over the categories `xs`,
/// its line falling from 24.0% to 27.0% across them.
fn bad_bar_line_over(xs: &[&str]) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = xs
        .iter()
        .enumerate()
        .map(|(i, x)| {
            #[allow(clippy::cast_precision_loss)] // A handful of rows.
            let rate = 24.0 + i as f64 * 3.0 / (xs.len() - 1) as f64;
            serde_json::json!({ "group": x, "deals": 100 + 10 * i, "win rate": rate })
        })
        .collect();
    serde_json::json!({
        "v": 1,
        "form": "bar-line",
        "title": "Win rate moved while deals held up",
        "claim": { "kind": "comparison", "tone": "bad" },
        "fields": { "x": "group", "y": "deals", "line": "win rate" },
        "line_unit": "percent",
        "highlight": ["win rate"],
        "data": { "rows": rows }
    })
}

/// A bad bar-line whose x holds categories, not periods, writes no change
/// chip (ADR-255): the gap from its first category to its last is no change
/// over time, so "+3.0 pts vs North" or "+3.0 pts vs 18-24" would misread
/// it. Regions, age bands, numeric bins and store numbers are all names.
#[test]
fn a_bad_bar_line_over_categories_writes_no_change_chip() {
    for xs in [
        ["North", "South", "East", "West"],
        ["18-24", "25-34", "35-44", "45-54"],
        ["0-25", "25-50", "50-75", "75-100"],
        ["101", "102", "103", "104"],
    ] {
        for (s, _) in in_every_theme(&bad_bar_line_over(&xs)) {
            assert!(
                change_chip(&s).is_none(),
                "{}: a bar-line over {xs:?} writes no change chip, not {:?}",
                s.theme.name(),
                change_chip(&s).and_then(|(i, _)| i.text())
            );
        }
    }
}

/// A bad bar-line over years or quarters writes its change chip against the
/// first period as given (ADR-255): `vs 2022`, `vs Q1 2025`, `vs Q1`.
#[test]
fn a_bad_bar_line_over_years_or_quarters_writes_its_change_chip() {
    for (xs, want) in [
        (["2022", "2023", "2024", "2025"], "2022"),
        (["Q1 2025", "Q2 2025", "Q3 2025", "Q4 2025"], "Q1 2025"),
        (["Q1", "Q2", "Q3", "Q4"], "Q1"),
    ] {
        for (s, _) in in_every_theme(&bad_bar_line_over(&xs)) {
            let against = change_chip(&s)
                .and_then(|(i, _)| i.text())
                .and_then(|t| t.split_once(" vs "))
                .map(|(_, p)| p);
            assert_eq!(
                against,
                Some(want),
                "{}: a bar-line over {xs:?} writes its change against the first period",
                s.theme.name()
            );
        }
    }
}

/// A bad bar-line's change chip stays inside the card's padding on the
/// narrowest card the engine lays out, its text cut to the room the card
/// leaves and its plate around the cut text (ADR-255, ADR-049).
#[test]
fn a_bad_bar_lines_change_chip_stays_inside_the_card_on_a_narrow_card() {
    let e = engine();
    let v = serde_json::json!({
        "v": 1,
        "form": "bar-line",
        "title": "Response time fell over the autumn as requests grew",
        "subtitle": "Requests as columns, response time as the line",
        "claim": { "kind": "trend", "tone": "bad" },
        "fields": { "x": "month", "y": "requests", "line": "response time" },
        "line_unit": "ms",
        "highlight": ["response time"],
        "data": { "rows": [
            { "month": "September", "requests": 120, "response time": 987_654_321_098_765.4 },
            { "month": "October", "requests": 130, "response time": 5.0 },
            { "month": "November", "requests": 150, "response time": 1.25 }
        ] }
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let inset = e.tokens().card.border + e.tokens().card.padding;
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            width: tiles_engine::MIN_WIDTH,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let (chip, plate) = change_chip(&s).unwrap_or_else(|| {
            panic!(
                "{}: a bad named line over months writes a change chip",
                theme.name()
            )
        });
        let text = chip.text().unwrap();
        assert!(
            text.ends_with('\u{2026}'),
            "{}: the chip {text:?} is too long for a narrow card and is cut",
            theme.name()
        );
        let (left, right) = (s.card.left + inset, s.card.right - inset);
        let chip_box = text_box(&e, chip);
        assert!(
            chip_box.left >= left - 0.5 && chip_box.right <= right + 0.5,
            "{}: the chip {text:?} at {chip_box:?} stays inside the card's padding, {left} to {right}",
            theme.name()
        );
        if let Some(plate) = plate {
            let b = plate.bounds();
            assert!(
                b.left >= left - 0.5 && b.right <= right + 0.5,
                "{}: the chip's plate {b:?} stays inside the card's padding, {left} to {right}",
                theme.name()
            );
            assert!(
                b.left <= chip_box.left && b.right >= chip_box.right,
                "{}: the plate {b:?} holds the chip's text {chip_box:?}",
                theme.name()
            );
        }
    }
}

/// Every category, period or value label a card writes under its plot (its
/// x axis) stands at least 4.5:1 on the card in every theme the build
/// carries, measured on the colour the scene draws it in: the text floor
/// that ink and muted meet (ADR-163). Every fixture card is checked. It
/// passes on main and guards the floor in every theme a build carries,
/// design-pack builds included.
#[test]
fn x_axis_labels_read_at_the_text_floor_on_the_card_in_every_theme() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|x| x == "json")
        })
        .collect();
    names.sort();
    let mut judged = 0;
    for name in &names {
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join(name)).unwrap()).unwrap();
        let Ok(intent) = tiles_intent::parse(&v.to_string()) else {
            continue;
        };
        let e = engine();
        for &theme in Theme::all() {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let Ok(s) = e.scene(&intent, &opts) else {
                continue;
            };
            let pal = e.tokens().palette(theme);
            for label in s
                .part(Part::AxisLabel)
                .filter(|i| i.bounds().top >= s.plot.bottom)
            {
                let ratio = label.color.contrast(pal.card);
                assert!(
                    ratio >= 4.5,
                    "{name} {}: the x-axis label {:?} reads {ratio:.2}:1 on the card",
                    theme.name(),
                    label.text()
                );
                judged += 1;
            }
        }
    }
    assert!(judged > 100, "only {judged} x-axis labels were judged");
}

#[test]
fn adr240_a_bar_line_line_takes_the_third_slot_below_three_column_series() {
    let token_marks = engine().tokens().marks.clone();
    let series = engine().tokens().palette(Theme::default()).series;
    for n in 1..series {
        let names: Vec<String> = (1..=n).map(|i| format!("M{i}")).collect();
        let rows: Vec<serde_json::Value> = ["Jan", "Feb", "Mar", "Apr"]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut row = serde_json::json!({"month": m, "rate": 5 + i});
                for (k, name) in names.iter().enumerate() {
                    row[name] = serde_json::json!(100 + 10 * k + i);
                }
                row
            })
            .collect();
        let v = intent(
            "bar-line",
            &serde_json::json!({"x": "month", "y": names, "line": "rate"}),
            &rows,
        );
        for (s, pal) in in_every_theme(&v) {
            let theme = s.theme.name();
            let i = n.max(2);
            let line = s
                .marks()
                .find(|m| matches!(m.shape, Shape::Line { .. }))
                .expect("a line");
            assert_eq!(
                (line.emphasis, line.color),
                (Emphasis::Series(i), pal.categorical[i]),
                "ADR-240 {theme}: {n} column series draw the line in slot {}",
                i + 1
            );
            let columns: Vec<Rgba> = s
                .marks()
                .filter(|m| matches!(m.shape, Shape::Rect { .. }))
                .map(|m| m.color)
                .collect();
            assert!(!columns.is_empty(), "ADR-240 {theme}: {n} column series");
            for c in columns {
                assert_ne!(line.color, c, "ADR-240 {theme}: {n} column series");
            }
        }
    }
    // A one-series card naming the line keeps index 2, drawn at the named
    // width, and one naming a month also keeps index 2.
    let rows: Vec<serde_json::Value> = ["W1", "W2", "W3", "W4"]
        .iter()
        .enumerate()
        .map(|(i, w)| {
            serde_json::json!({"week": w, "orders": 100 + i, "refund rate": 2.0 + f64::from(u32::try_from(i).unwrap()) * 0.5})
        })
        .collect();
    let fields = serde_json::json!({"x": "week", "y": "orders", "line": "refund rate"});
    let mut named_line = intent("bar-line", &fields, &rows);
    named_line["title"] = "Refund rate rose".into();
    named_line["highlight"] = serde_json::json!(["refund rate"]);
    for (s, pal) in in_every_theme(&named_line) {
        let theme = s.theme.name();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        let Shape::Line { width, .. } = line.shape else {
            unreachable!()
        };
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 one-series bar-line {theme}: named line keeps index 2"
        );
        assert!(
            (width - token_marks.line_width_named).abs() < 1e-6,
            "M4 {theme}: the named line is firm"
        );
    }
    let mut named_month = intent("bar-line", &fields, &rows);
    named_month["title"] = "W3 rose".into();
    named_month["highlight"] = serde_json::json!(["W3"]);
    for (s, pal) in in_every_theme(&named_month) {
        let theme = s.theme.name();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 one-series bar-line {theme}: a named month keeps the line in index 2"
        );
    }
}

#[test]
fn adr240_every_bar_line_text_reads_on_its_card_in_the_plain_themes() {
    let series = engine().tokens().palette(Theme::default()).series;
    for n in 1..series {
        let names: Vec<String> = (1..=n).map(|i| format!("M{i}")).collect();
        let rows: Vec<serde_json::Value> = ["Jan", "Feb", "Mar", "Apr"]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut row = serde_json::json!({"month": m, "rate": 5 + i});
                for (k, name) in names.iter().enumerate() {
                    row[name] = serde_json::json!(100 + 10 * k + i);
                }
                row
            })
            .collect();
        let fields = serde_json::json!({"x": "month", "y": names, "line": "rate"});
        for named in [false, true] {
            let mut v = intent("bar-line", &fields, &rows);
            if named {
                v["title"] = "Rate rose".into();
                v["highlight"] = serde_json::json!(["rate"]);
            } else {
                v["title"] = "The finding names no mark".into();
            }
            for (s, pal) in in_every_theme(&v) {
                let theme = s.theme.name();
                for item in s
                    .items
                    .iter()
                    .filter(|i| matches!(i.shape, Shape::Text { .. }))
                {
                    let text = item.text().expect("a text item has text");
                    let ratio = item.color.contrast(pal.card);
                    assert!(
                        ratio >= 4.5,
                        "ADR-240 bar-line {theme} n={n} named={named}: {text:?} is \
                         {ratio:.2}:1 on the card"
                    );
                }
            }
        }
    }
}

#[test]
fn adr240_a_readable_line_colour_writes_the_line_values_and_ticks() {
    let series = engine().tokens().palette(Theme::default()).series;
    let dark_theme = dark();
    let mut dark_readable = 0usize;
    let mut dark_readable_sizes = Vec::new();
    for n in 1..series {
        let names: Vec<String> = (1..=n).map(|i| format!("M{i}")).collect();
        let rows: Vec<serde_json::Value> = ["Jan", "Feb", "Mar", "Apr"]
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let mut row = serde_json::json!({"month": m, "rate": 5 + i});
                for (k, name) in names.iter().enumerate() {
                    row[name] = serde_json::json!(100 + 10 * k + i);
                }
                row
            })
            .collect();
        let fields = serde_json::json!({"x": "month", "y": names, "line": "rate"});
        for named in [false, true] {
            let mut v = intent("bar-line", &fields, &rows);
            if named {
                v["title"] = "Rate rose".into();
                v["highlight"] = serde_json::json!(["rate"]);
            } else {
                v["title"] = "The finding names no mark".into();
            }
            for (s, pal) in in_every_theme(&v) {
                let theme = s.theme.name();
                let line = s
                    .marks()
                    .find(|m| matches!(m.shape, Shape::Line { .. }))
                    .expect("a bar-line has a line");
                if line.color.contrast(pal.card) >= 4.5 {
                    if s.theme == dark_theme {
                        dark_readable += 1;
                        dark_readable_sizes.push(n);
                    }
                    let value_in_line = s.part(Part::Value).any(|i| {
                        matches!(i.shape, Shape::Text { .. })
                            && (i.emphasis, i.color) == (line.emphasis, line.color)
                    });
                    assert!(
                        value_in_line,
                        "ADR-240 bar-line {theme} n={n} named={named}: no Part::Value text in the line's colour"
                    );
                    let tick_in_line = s.part(Part::AxisLabel).any(|i| {
                        matches!(i.shape, Shape::Text { .. })
                            && (i.emphasis, i.color) == (line.emphasis, line.color)
                    });
                    assert!(
                        tick_in_line,
                        "ADR-240 bar-line {theme} n={n} named={named}: no Part::AxisLabel text in the line's colour"
                    );
                } else {
                    for item in s
                        .items
                        .iter()
                        .filter(|i| matches!(i.shape, Shape::Text { .. }))
                    {
                        let text = item.text().expect("a text item has text");
                        assert!(
                            item.color != line.color,
                            "ADR-240 bar-line {theme} n={n} named={named}: {text:?} is written in the line's unreadable colour"
                        );
                    }
                }
            }
        }
    }
    assert!(
        dark_readable > 0,
        "the plain dark theme takes the readable line colour branch"
    );
    assert!(
        dark_readable_sizes.contains(&3) && dark_readable_sizes.contains(&5),
        "the plain dark theme takes the readable branch at n=3 and n=5: {dark_readable_sizes:?}"
    );
}

#[test]
fn adr240_a_one_series_bar_line_naming_a_month_moves_its_line_one_slot_on() {
    let rows: Vec<serde_json::Value> = ["W1", "W2", "W3", "W4"]
        .iter()
        .enumerate()
        .map(|(i, w)| serde_json::json!({"week": w, "orders": 100 + i, "refund rate": 2.0 + f64::from(u32::try_from(i).unwrap()) * 0.5}))
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "W3 slipped",
        "claim": {"kind": "change", "tone": "neutral"},
        "highlight": ["W3"],
        "fields": {"x": "week", "y": "orders", "line": "refund rate"},
        "data": {"rows": rows}
    });
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let columns: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Rect { .. }))
            .collect();
        assert_eq!(columns.len(), 4, "ADR-240 {theme}: four columns");
        for (i, m) in columns.iter().enumerate() {
            let want = if i == 2 {
                (Emphasis::Accent, pal.accent)
            } else {
                (Emphasis::Series(1), pal.categorical[1])
            };
            assert_eq!((m.emphasis, m.color), want, "ADR-240 {theme}: column {i}");
            assert_eq!(m.highlighted, i == 2, "ADR-240 {theme}: column {i} lit");
        }
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 {theme}: the line moves to slot 3"
        );
        let column_key = s
            .part(Part::Legend)
            .find(|i| matches!(i.shape, Shape::Circle { .. }))
            .expect("a column series legend swatch");
        assert_eq!(
            (column_key.emphasis, column_key.color),
            (Emphasis::Series(1), pal.categorical[1]),
            "ADR-240 {theme}: the column legend keys the unnamed columns"
        );
        let line_key = s
            .part(Part::Legend)
            .find(|i| matches!(i.shape, Shape::Line { .. }))
            .expect("a line legend swatch");
        assert_eq!(
            (line_key.emphasis, line_key.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 {theme}: the line legend keys the line"
        );
    }
    let mut bad = v;
    bad["claim"]["tone"] = "bad".into();
    for (s, pal) in in_every_theme(&bad) {
        let theme = s.theme.name();
        let columns: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Rect { .. }))
            .collect();
        for (i, m) in columns.iter().enumerate() {
            let want = if i == 2 {
                (Emphasis::Bad, pal.bad)
            } else {
                (Emphasis::Series(1), pal.categorical[1])
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "K2 ADR-240 {theme}: column {i}"
            );
        }
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .expect("a line");
        assert_eq!(
            (line.emphasis, line.color),
            (Emphasis::Series(2), pal.categorical[2]),
            "ADR-240 {theme}: the line still takes slot 3"
        );
    }
}

#[test]
fn adr240_a_category_named_on_a_grouped_card_keeps_every_series_colour() {
    let mut v = fixture("grouped-bar");
    v["highlight"] = serde_json::json!(["South"]);
    let rows = v["data"]["rows"].as_array().unwrap().clone();
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let mut named = 0;
        for m in s.marks() {
            let row = m.datum.expect("a bar marks its row");
            let year = rows[row]["year"].as_str().unwrap();
            let region = rows[row]["region"].as_str().unwrap();
            let want = if year == "2025" {
                (Emphasis::Series(0), pal.categorical[0])
            } else {
                (Emphasis::Series(1), pal.categorical[1])
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "ADR-240 {theme}: {region} {year} keeps its series colour"
            );
            assert_ne!(m.emphasis, Emphasis::Grey, "ADR-240 {theme}: no grey");
            assert_eq!(
                m.highlighted,
                region == "South",
                "ADR-240 {theme}: only the named region is lit"
            );
            named += usize::from(m.highlighted);
        }
        assert_eq!(named, 2, "ADR-240 {theme}: South has two bars");
    }
}

#[test]
fn adr240_too_many_series_are_refused_against_the_category_slots() {
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let limit = engine().tokens().palette(Theme::default()).series;
    let mut too_many = intent("grouped-bar", &fields, &series_rows(limit + 1));
    too_many["highlight"] = serde_json::json!(["S0"]);
    assert_eq!(
        scene_of(&too_many).unwrap_err().to_string(),
        format!(
            "fields.series: {} distinct values, at most {limit} can be told apart; \
             keep the top {} and group the rest as Other, or pick another form",
            limit + 1,
            limit - 1
        )
    );
    let mut v = intent("grouped-bar", &fields, &series_rows(limit));
    v["highlight"] = serde_json::json!(["S0"]);
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        let last = format!("S{}", limit - 1);
        let mut seen = 0;
        for m in s.marks() {
            let r = m.datum.expect("a bar marks its row");
            if v["data"]["rows"][r]["s"].as_str().unwrap() == last {
                assert_eq!(
                    (m.emphasis, m.color),
                    (Emphasis::Series(limit - 1), pal.categorical[limit - 1]),
                    "ADR-240 {theme}: the last unnamed series takes the last slot"
                );
                seen += 1;
            }
        }
        assert!(seen > 0, "ADR-240 {theme}: {last} drawn");
    }
    for highlight in [None, Some("r")] {
        let mut rows = series_rows(6);
        for row in &mut rows {
            row["r"] = 5.into();
        }
        let f = serde_json::json!({"x": "q", "y": "v", "series": "s", "line": "r"});
        let mut v = intent("bar-line", &f, &rows);
        if let Some(h) = highlight {
            v["highlight"] = serde_json::json!([h]);
        }
        assert_eq!(
            scene_of(&v).unwrap_err().to_string(),
            "fields.series: 6 distinct values, at most 5 can be told apart; keep the top 4 \
             and group the rest as Other, or pick another form",
            "bar-line with {highlight:?}"
        );
    }
}

#[test]
fn adr240_too_many_series_name_the_series_count_wherever_the_named_one_sits() {
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let limit = engine().tokens().palette(Theme::default()).series;
    let last = format!("S{limit}");
    for form in ["grouped-bar", "stacked-bar", "stacked-100-bar"] {
        let mut v = intent(form, &fields, &series_rows(limit + 1));
        v["highlight"] = serde_json::json!([last]);
        assert_eq!(
            scene_of(&v).unwrap_err().to_string(),
            format!(
                "fields.series: {} distinct values, at most {limit} can be told apart; \
                 keep the top {} and group the rest as Other, or pick another form",
                limit + 1,
                limit - 1
            ),
            "{form}"
        );
    }
    let mut rows = series_rows(limit);
    for row in &mut rows {
        row["r"] = 5.into();
    }
    let f = serde_json::json!({"x": "q", "y": "v", "series": "s", "line": "r"});
    let mut v = intent("bar-line", &f, &rows);
    v["highlight"] = serde_json::json!([format!("S{}", limit - 1)]);
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        format!(
            "fields.series: {limit} distinct values, at most {} can be told apart; \
             keep the top {} and group the rest as Other, or pick another form",
            limit - 1,
            limit - 2
        )
    );
}

#[test]
fn adr240_lines_beside_a_named_line_take_their_siblings() {
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let mut v = intent("multi-line", &fields, &series_rows(3));
    v["highlight"] = serde_json::json!(["S1"]);
    for (s, pal) in in_every_theme(&v) {
        let theme = s.theme.name();
        for m in s.marks() {
            let Some(row) = m.datum else { continue };
            let series = v["data"]["rows"][row]["s"].as_str().unwrap();
            let want = match series {
                "S0" => (Emphasis::Sibling(1), pal.siblings[1]),
                "S1" => (Emphasis::Accent, pal.accent),
                "S2" => (Emphasis::Sibling(2), pal.siblings[2]),
                other => panic!("unknown series {other}"),
            };
            assert_eq!(
                (m.emphasis, m.color),
                want,
                "ADR-257 {theme}: {series} takes its sibling colour"
            );
        }
    }
}

#[test]
fn adr240_every_build_tells_six_series_apart() {
    let e = engine();
    for pal in e.tokens().themes.all() {
        assert_eq!(
            pal.series, 6,
            "ADR-240: {} tells six series apart",
            pal.name
        );
        assert!(
            pal.categorical.len() >= 6,
            "ADR-240: {} carries six categorical colours",
            pal.name
        );
    }
}

#[test]
fn k6_unnamed_series_take_distinct_ordered_category_slots_matching_the_legend() {
    let s = scene("stacked-bar");
    let swatches: Vec<_> = s
        .part(Part::Legend)
        .filter(|i| matches!(i.shape, Shape::Circle { .. }))
        .map(|i| (i.emphasis, i.color))
        .collect();
    assert_eq!(
        swatches.iter().map(|s| s.0).collect::<Vec<_>>(),
        [Emphasis::Series(1), Emphasis::Series(2), Emphasis::Accent],
        "K6, ADR-240: Starter and Growth take the slots after the named Enterprise"
    );
    assert_ne!(
        swatches[0].1, swatches[1].1,
        "K6: unnamed series are told apart"
    );
    for m in s.marks() {
        assert!(
            swatches.contains(&(m.emphasis, m.color)),
            "K6: every segment matches a legend swatch"
        );
    }
}

/// The fixture of `form` laid out in light and in dark.
fn in_light_and_dark(form: &str) -> Vec<(Scene, Palette)> {
    let e = engine();
    let intent = tiles_intent::parse(&fixture(form).to_string()).unwrap();
    [light(), dark()]
        .into_iter()
        .map(|theme| {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            (s, e.tokens().palette(theme).clone())
        })
        .collect()
}

#[test]
fn k1_a_grouped_bar_accents_the_series_its_title_names() {
    // "Every region but South closed more deals in 2026", sent with no
    // highlight: 2026 takes the accent, not 2025 for coming first. Only the
    // series is checked here: South, the exception the title names, is a
    // category and still unmarked, which is a design decision of its own.
    for (s, pal) in in_light_and_dark("grouped-bar") {
        let bars: Vec<&Item> = s.marks().collect();
        assert_eq!(bars.len(), 8, "K1: two bars a region");
        for m in bars {
            // The fixture's rows alternate 2025 and 2026.
            let is_2026 = m.datum.is_some_and(|r| r % 2 == 1);
            assert_eq!(
                (m.emphasis == Emphasis::Accent, m.color == pal.accent),
                (is_2026, is_2026),
                "K1 {}: a 2026 bar in the accent, a 2025 bar not: {m:?}",
                s.theme.name()
            );
            assert_eq!(m.highlighted, is_2026, "K1: {m:?}");
        }
    }
    let e = engine();
    let mut intent = tiles_intent::parse(&fixture("grouped-bar").to_string()).unwrap();
    let read = "The title names \"2026\", so Tiles highlighted it.";
    assert_eq!(e.read_notes(&intent), [read], "the render route says so");
    e.mend(&mut intent);
    assert_eq!(intent.highlight, ["2026"], "the model's route takes it too");
    assert!(intent.notes.iter().any(|n| n == read), "and says so");
}

#[test]
fn k1_a_bar_line_keeps_its_line_slot_and_column_colours_its_title_names() {
    // "Trial rate passed 10% in June as trials grew faster than visits":
    // the line keeps its own slot after the columns, firm, its points with
    // it, its values in its colour where that reads on the card (muted where
    // it does not), and the columns beside it keep their series colours
    // (ADR-240).
    let marks = engine().tokens().marks.clone();
    for (s, pal) in in_light_and_dark("bar-line") {
        let theme = s.theme.name();
        let lines: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Line { .. }))
            .collect();
        assert_eq!(lines.len(), 1, "M22: one line");
        let Shape::Line { width, .. } = lines[0].shape else {
            unreachable!()
        };
        assert_eq!(
            (lines[0].emphasis, lines[0].color, lines[0].highlighted),
            (Emphasis::Series(2), pal.categorical[2], true),
            "ADR-240 {theme}: the named line keeps its own slot, drawn firm"
        );
        assert!(
            (width - marks.line_width_named).abs() < 1e-6,
            "M4 {theme}: the named line is firm"
        );
        for p in s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
        {
            assert_eq!(
                p.color, pal.categorical[2],
                "ADR-240 {theme}: the line's points"
            );
        }
        let columns: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Rect { .. }))
            .collect();
        assert_eq!(columns.len(), 12, "M22: two columns a month");
        for m in columns {
            let row = m.datum.expect("a column marks its row");
            let slot = row % 2;
            assert_eq!(
                (m.emphasis, m.color),
                (Emphasis::Series(slot), pal.categorical[slot]),
                "ADR-240 {theme}: a column beside the named line keeps its series colour"
            );
            assert!(!m.highlighted, "ADR-240 {theme}: columns are not named");
        }
        let line_text = bar_line_text(&pal, (lines[0].emphasis, lines[0].color)).1;
        for v in s.part(Part::Value) {
            let rate = v.text().is_some_and(|t| t.ends_with('%'));
            assert_eq!(
                v.color,
                if rate { line_text } else { pal.muted },
                "K4 {theme}: the line's values in a readable colour, the columns' muted: {v:?}"
            );
        }
    }
    let legend = &in_light_and_dark("bar-line")[0].0;
    let keys: Vec<Emphasis> = legend
        .part(Part::Legend)
        .filter(|i| i.text().is_none())
        .map(|i| i.emphasis)
        .collect();
    assert_eq!(
        keys,
        [
            Emphasis::Series(0),
            Emphasis::Series(1),
            Emphasis::Series(2)
        ],
        "the legend keys the marks as drawn"
    );
}

/// The bar-line fixture sent with `highlight`, mended, its notes and its
/// scene in light and dark.
fn mended_bar_line(highlight: &[&str]) -> (tiles_intent::Intent, Vec<(Scene, Palette)>) {
    let e = engine();
    let mut v = fixture("bar-line");
    v["highlight"] = serde_json::json!(highlight);
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    let scenes = [light(), dark()]
        .into_iter()
        .map(|theme| {
            let opts = Options {
                theme,
                ..Options::default()
            };
            let s = e
                .scene(&intent, &opts)
                .expect("a mended bar-line highlight draws");
            (s, e.tokens().palette(theme).clone())
        })
        .collect();
    (intent, scenes)
}

#[test]
fn k1_a_bar_line_highlight_naming_the_line_and_a_series_keeps_the_line() {
    // The title leads with the trial rate and names trials too: the line
    // takes the accent alone, the card draws, and the note says what was
    // left out rather than that a series was kept.
    let (intent, scenes) = mended_bar_line(&["trial rate", "Trials"]);
    assert_eq!(intent.highlight, ["trial rate"], "the line alone");
    assert!(
        intent.notes.iter().any(|n| n
            == "The line \"trial rate\" takes the accent alone, so Tiles left \"Trials\" out."),
        "{:?}",
        intent.notes
    );
    assert!(
        !intent
            .notes
            .iter()
            .any(|n| n.contains("highlighted Trials")),
        "{:?}",
        intent.notes
    );
    for (s, pal) in scenes {
        let theme = s.theme.name();
        for m in s.marks() {
            let line = matches!(m.shape, Shape::Line { .. } | Shape::Circle { .. });
            assert_eq!(
                m.color == pal.categorical[2],
                line,
                "ADR-240 {theme}: the line and its points keep slot 3: {m:?}"
            );
            assert_eq!(
                m.highlighted, line,
                "K1 {theme}: only the line and its points are named: {m:?}"
            );
        }
    }
}

/// The note on what a named line left out quotes what the call sent, never
/// a row label the model may not see (ADR-013): a value sent beside the
/// line is quoted as the value.
#[test]
fn k1_a_bar_line_line_alone_note_quotes_the_value_sent() {
    let (intent, _) = mended_bar_line(&["trial rate", "312"]);
    assert_eq!(intent.highlight, ["trial rate"], "the line alone");
    assert_eq!(
        intent.notes,
        ["The line \"trial rate\" takes the accent alone, so Tiles left \"312\" out."]
    );
}

#[test]
fn k1_a_bar_line_highlight_naming_the_line_and_a_month_keeps_the_line() {
    // "Trial rate passed 10% in June": June's columns are drawn as every
    // other month's, not half highlighted in a neutral beside the line.
    let (intent, scenes) = mended_bar_line(&["trial rate", "Jun"]);
    assert_eq!(intent.highlight, ["trial rate"], "the line alone");
    assert!(
        intent
            .notes
            .iter()
            .any(|n| n
                == "The line \"trial rate\" takes the accent alone, so Tiles left \"Jun\" out."),
        "{:?}",
        intent.notes
    );
    for (s, pal) in scenes {
        let theme = s.theme.name();
        let columns: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Rect { .. }))
            .collect();
        assert_eq!(columns.len(), 12, "two columns a month");
        for m in &columns {
            // Rows alternate Trials and Visitors; row 0 is January's Trials.
            let jan = columns
                .iter()
                .find(|j| j.datum.map(|r| r % 2) == m.datum.map(|r| r % 2) && j.datum < Some(2))
                .unwrap();
            let slot = m.datum.expect("a column marks its row") % 2;
            assert_eq!(
                (m.emphasis, m.color, m.highlighted),
                (jan.emphasis, jan.color, false),
                "ADR-240 {theme}: every month's column drawn alike: {m:?}"
            );
            assert_eq!(
                m.color, pal.categorical[slot],
                "ADR-240 {theme}: every column keeps its series colour: {m:?}"
            );
        }
        // The line carries the claim, so no column writes a value: June's
        // no more than the rest (ADR-256).
        let column_values: Vec<&Item> = s
            .part(Part::Value)
            .filter(|v| v.text().is_some_and(|t| !t.ends_with('%')))
            .collect();
        assert!(
            column_values.is_empty(),
            "ADR-256 {theme}: no column value beside the named line: {column_values:?}"
        );
    }
}

#[test]
fn m10_a_dumbbell_keeps_each_rows_direction_beside_the_row_it_names() {
    // "Routing got faster in every queue, most in Billing": Billing leads,
    // and every other row still reads from its grey first dot to a second
    // dot in a faded accent, never two dots alike.
    for (s, pal) in in_light_and_dark("dumbbell") {
        let theme = s.theme.name();
        let dots: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
            .collect();
        assert_eq!(dots.len(), 10, "two dots a queue");
        for pair in dots.chunks(2) {
            let (first, second) = (pair[0], pair[1]);
            let billing = first.datum == Some(0);
            assert_eq!(
                (first.emphasis, first.color),
                (Emphasis::Grey, pal.grey),
                "M10 {theme}: the first value is grey"
            );
            assert_eq!(
                second.emphasis,
                Emphasis::Accent,
                "M10 {theme}: every second value takes the accent: {second:?}"
            );
            let opaque = Rgba {
                a: 255,
                ..second.color
            };
            assert_eq!(opaque, pal.accent, "M10 {theme}: in the accent's hue");
            assert_eq!(
                second.color.a == pal.accent.a,
                billing,
                "M10 {theme}: the named row's at full strength, the rest faded: {second:?}"
            );
            assert_ne!(
                first.color, second.color,
                "M10 {theme}: a row's two dots differ"
            );
        }
    }
}

#[test]
fn every_theme_reads_the_same_subject_from_a_title() {
    // `tiles render` prints what the title was read as before it knows the
    // theme, so every theme the build carries must read it alike: the marks
    // the note names are the marks drawn highlighted, in any theme.
    let e = engine();
    for (form, named) in [("grouped-bar", "2026"), ("bar-line", "trial rate")] {
        let mut v = fixture(form);
        v.as_object_mut().unwrap().remove("highlight");
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        assert_eq!(
            e.read_notes(&intent),
            [format!(
                "The title names \"{named}\", so Tiles highlighted it."
            )],
            "{form}: the render route's note"
        );
        let drawn = |theme: Theme| -> Vec<(Part, Option<usize>, bool)> {
            let opts = Options {
                theme,
                ..Options::default()
            };
            e.scene(&intent, &opts)
                .unwrap()
                .items
                .iter()
                .map(|m| (m.part, m.datum, m.highlighted))
                .collect()
        };
        let first = drawn(Theme::all()[0]);
        assert!(
            first.iter().any(|(_, _, h)| *h),
            "{form}: the read subject is drawn highlighted"
        );
        for &theme in Theme::all() {
            assert_eq!(
                drawn(theme),
                first,
                "{form} {}: as every theme reads it",
                theme.name()
            );
        }
    }
}

#[test]
fn m10_a_dumbbells_faded_rows_keep_their_direction_for_colour_blind_readers() {
    // A faded row's second dot lies over the card's ring, so the reader sees
    // the faded accent laid on the card beside the grey first dot. On the
    // light card the two meet in lightness, and differ by hue alone; with
    // deuteranopia or protanopia the dots of each row must still stay as
    // far apart as two categories do, or that row's direction is lost.
    for (s, pal) in in_light_and_dark("dumbbell") {
        let theme = s.theme.name();
        let dots: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Circle { .. }))
            .collect();
        let faded: Vec<(&Item, &Item)> = dots
            .chunks(2)
            .map(|p| (p[0], p[1]))
            .filter(|(_, second)| second.color.a < 255)
            .collect();
        assert_eq!(faded.len(), 4, "{theme}: every queue but Billing fades");
        for (first, second) in faded {
            let (a, b) = (
                cvd::over(first.color, pal.card),
                cvd::over(second.color, pal.card),
            );
            for (kind, m) in [
                ("deuteranopia", &cvd::MACHADO_DEUTAN),
                ("protanopia", &cvd::MACHADO_PROTAN),
            ] {
                let d =
                    cvd::ciede2000(cvd::lab(cvd::simulate(a, m)), cvd::lab(cvd::simulate(b, m)));
                assert!(
                    d >= cvd::MIN_SEPARATION,
                    "M10 {theme}: a faded row's two dots are {d:.1} apart with {kind}, \
                     under {}",
                    cvd::MIN_SEPARATION
                );
            }
        }
    }
}

/// `form`'s fixture sent with no highlight under `title` draws its marks and
/// legend as it does under a title that names nothing, and says nothing of
/// a highlight on either route.
fn assert_title_reads_nothing(form: &str, title: &str) {
    assert_reads_nothing(fixture(form), title);
}

/// `v` sent with no highlight under `title` draws its marks and legend as
/// it does under a title that names nothing, and says nothing of a
/// highlight on either route.
fn assert_reads_nothing(mut v: serde_json::Value, title: &str) {
    let form = v["form"].as_str().unwrap().to_string();
    v.as_object_mut().unwrap().remove("highlight");
    let mut plain = v.clone();
    plain["title"] = "The finding names no mark".into();
    v["title"] = title.into();
    let roles = |s: &Scene| -> Vec<(Part, Emphasis, Rgba, bool)> {
        s.items
            .iter()
            .filter(|i| matches!(i.part, Part::Mark | Part::Legend))
            .map(|i| (i.part, i.emphasis, i.color, i.highlighted))
            .collect()
    };
    assert_eq!(
        roles(&scene_of(&v).unwrap()),
        roles(&scene_of(&plain).unwrap()),
        "K6 {form}: \"{title}\" draws as a title that names nothing"
    );
    let e = engine();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    assert!(e.read_notes(&intent).is_empty(), "{form}: {title}");
    e.mend(&mut intent);
    assert!(intent.highlight.is_empty(), "{form}: {title}");
    assert!(
        !intent.notes.iter().any(|n| n.contains("highlighted it")),
        "{form}: {title}: {:?}",
        intent.notes
    );
}

#[test]
fn k1_a_grouped_bar_title_naming_both_series_reads_nothing() {
    // Which of two named series a title is about is not in its word order.
    assert_title_reads_nothing(
        "grouped-bar",
        "Deals rose from 2025 to 2026 in every region",
    );
    assert_title_reads_nothing(
        "grouped-bar",
        "Unlike 2025, every region closed more deals in 2026",
    );
}

/// The grouped-bar fixture with its years relabelled `a` and `b`.
fn grouped_as(a: &str, b: &str) -> serde_json::Value {
    let mut v = fixture("grouped-bar");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        let year = if row["year"] == "2025" { a } else { b };
        row["year"] = year.into();
    }
    v
}

#[test]
fn k1_a_a_short_series_label_is_named_only_as_written() {
    // A one- or two-letter label matches only in its own case, so the
    // article "a" and the pronoun "us" name no series.
    assert_reads_nothing(
        grouped_as("A", "B"),
        "Conversion rose a point in every region",
    );
    assert_reads_nothing(grouped_as("US", "EU"), "Sales grew for us");
    let mut v = grouped_as("US", "EU");
    v["title"] = "US sales grew".into();
    let e = engine();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(
        intent.highlight,
        ["US"],
        "written as the label, it names US"
    );
    let s = scene_of(&v).unwrap();
    for m in s.marks() {
        let us = m.datum.is_some_and(|r| r % 2 == 0);
        assert_eq!(
            (m.emphasis == Emphasis::Accent, m.highlighted),
            (us, us),
            "K1: a US bar in the accent, an EU bar not: {m:?}"
        );
    }
}

#[test]
fn k6_stacked_bar_reads_no_highlight_from_its_title() {
    // Only grouped-bar and bar-line read a missing highlight from the
    // title: a stacked bar naming its one series "Enterprise" keeps the
    // categorical order.
    assert_title_reads_nothing(
        "stacked-bar",
        "Enterprise accounts nearly doubled over the year",
    );
    let s = without_highlight("stacked-bar");
    let keys: Vec<Emphasis> = s
        .part(Part::Legend)
        .filter(|i| i.text().is_none())
        .map(|i| i.emphasis)
        .collect();
    assert_eq!(
        keys,
        [
            Emphasis::Series(0),
            Emphasis::Series(1),
            Emphasis::Series(2)
        ],
        "K6: the categorical order"
    );
}

#[test]
fn dumbbell_reads_first_to_second_with_the_accent_on_the_second() {
    let s = scene("dumbbell");
    let legend = texts(&s, Part::Legend);
    assert_eq!(
        legend,
        ["before", "after"],
        "the legend reads in the order of the change"
    );
    // Billing is first (largest change); its second dot (after, 18) takes the accent.
    let billing: Vec<&Item> = s.marks().filter(|m| m.datum == Some(0)).collect();
    assert_eq!(billing.len(), 2);
    assert_eq!(
        billing[0].emphasis,
        Emphasis::Grey,
        "the first value is grey"
    );
    assert_eq!(
        billing[1].emphasis,
        Emphasis::Accent,
        "the second value is the finding"
    );
    // The periods are named once, each over its own dot of the named row.
    let names: Vec<&Item> = s.part(Part::Legend).collect();
    let row: Vec<&Item> = s.marks().filter(|m| m.datum == Some(0)).collect();
    for (name, dot) in names.iter().zip(&row) {
        let (Shape::Text { x, .. }, Shape::Circle { cx, .. }) = (&name.shape, &dot.shape) else {
            panic!("a period name over a dot")
        };
        assert!((x - cx).abs() < 0.01, "{:?} sits over its dot", name.text());
    }
    assert_eq!(
        s.part(Part::Value).count(),
        0,
        "the axis carries the values"
    );
}

fn intent(form: &str, fields: &serde_json::Value, rows: &[serde_json::Value]) -> serde_json::Value {
    serde_json::json!({
        "v": 1, "form": form, "title": "Odd data", "claim": {"kind": "rank", "tone": "neutral"},
        "fields": fields, "data": {"rows": rows}
    })
}

#[test]
fn repeated_categories_draw_one_row_each_with_their_values_summed() {
    let queues = ["Billing", "Tech", "Sales", "Account", "Security"];
    let rows: Vec<serde_json::Value> = (0..2000)
        .map(|i| serde_json::json!({"k": queues[i % 5], "a": 1, "b": 2}))
        .collect();
    for (form, fields) in [
        (
            "dumbbell",
            serde_json::json!({"x": "k", "lo": "a", "hi": "b"}),
        ),
        (
            "bullet",
            serde_json::json!({"x": "k", "y": "a", "target": "b"}),
        ),
    ] {
        let s = scene_of(&intent(form, &fields, &rows)).unwrap();
        // Row labels, without the value axis's ticks.
        let mut labels = texts(&s, Part::AxisLabel);
        labels.retain(|l| !l.starts_with(|c: char| c.is_ascii_digit()));
        labels.sort();
        let mut want: Vec<String> = queues.iter().map(|q| (*q).to_string()).collect();
        want.sort();
        assert_eq!(labels, want, "{form}: one row per category");
        assert!(s.height < 600.0, "{form}: {} px tall", s.height);
        let tips: Vec<String> = s.marks().filter_map(|m| m.tip.clone()).collect();
        assert!(
            tips.iter().any(|t| t.contains("a: 400")),
            "{form}: 400 rows of 1 sum to 400: {tips:?}"
        );
    }
}

#[test]
fn a_highlight_the_form_cannot_colour_is_refused_but_a_big_number_ignores_it() {
    for (form, value) in [("stacked-bar", "Q3"), ("slope", "2025")] {
        let mut v = fixture(form);
        v["highlight"] = serde_json::json!([value]);
        let err = scene_of(&v).unwrap_err().to_string();
        assert!(err.starts_with("highlight[0]:"), "{form}: {err}");
        assert!(!err.contains('\n'));
    }
    let mut v = fixture("big-number");
    let plain = scene_of(&v).unwrap();
    let x = v["fields"]["x"].as_str().unwrap().to_string();
    v["highlight"] = serde_json::json!([v["data"]["rows"][0][&x].clone()]);
    let lit = scene_of(&v).expect("a big number ignores a highlight rather than refusing it");
    assert_eq!(texts(&lit, Part::Value), texts(&plain, Part::Value));
    let mut v = fixture("grouped-bar");
    let x = v["fields"]["x"].as_str().unwrap().to_string();
    v["highlight"] = serde_json::json!([v["data"]["rows"][0][&x].clone()]);
    assert!(
        scene_of(&v).is_ok(),
        "grouped-bar greys the other categories"
    );
}

/// Rows for `n` series over two periods, in the columns q, s and v.
fn series_rows(n: usize) -> Vec<serde_json::Value> {
    (0..n)
        .flat_map(|i| {
            ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": format!("S{i}"), "v": i + 1}))
        })
        .collect()
}

#[test]
fn more_series_than_the_palette_can_tell_apart_are_refused_in_every_theme() {
    let e = engine();
    let limit = e.tokens().palette(Theme::default()).series;
    let shortest = e.tokens().themes.all().map(|p| p.categorical.len()).min();
    assert_eq!(
        Some(limit),
        shortest,
        "ADR-021: the shortest palette sets the limit"
    );
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let draw = |v: &serde_json::Value, theme: Theme| {
        let intent = tiles_intent::parse(&v.to_string())?;
        e.scene(
            &intent,
            &Options {
                theme,
                ..Options::default()
            },
        )
    };
    for &theme in Theme::all() {
        for form in ["grouped-bar", "stacked-bar", "multi-line", "slope"] {
            let s = draw(&intent(form, &fields, &series_rows(limit)), theme)
                .unwrap_or_else(|e| panic!("{form} at {limit} series in {theme:?}: {e}"));
            let mut legend: Vec<Emphasis> = s.marks().map(|m| m.emphasis).collect();
            legend.sort_by_key(|e| format!("{e:?}"));
            legend.dedup();
            assert_eq!(
                legend.len(),
                limit,
                "{form} in {theme:?}: each series has its own colour"
            );
            let err = draw(&intent(form, &fields, &series_rows(limit + 1)), theme)
                .unwrap_err()
                .to_string();
            assert_eq!(
                err,
                format!(
                    "fields.series: {} distinct values, at most {limit} can be told apart; \
                     keep the top {} and group the rest as Other, or pick another form",
                    limit + 1,
                    limit - 1
                ),
                "{form} in {theme:?}"
            );
        }
    }
}

/// The intent after the MCP route's corrections, its notes and its scene.
fn mended_scene(v: &serde_json::Value) -> (tiles_intent::Intent, Result<Scene, RenderError>) {
    let e = engine();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    let s = e.scene(&intent, &Options::default());
    (intent, s)
}

/// The series of `intent` in the order it draws them, each with its values
/// summed.
fn series_sums(intent: &tiles_intent::Intent) -> Vec<(String, f64)> {
    let sc = intent.column("series").unwrap();
    let yc = intent.column("y").unwrap();
    let mut out: Vec<(String, f64)> = Vec::new();
    for row in &intent.table.rows {
        let l = row[sc].label();
        let v = row[yc].number().unwrap_or(0.0);
        match out.iter_mut().find(|(k, _)| *k == l) {
            Some((_, sum)) => *sum += v,
            None => out.push((l, v)),
        }
    }
    out
}

/// Cloud spend by service over three months: five services, Compute named.
fn cloud_spend() -> serde_json::Value {
    let services = [
        ("Support", 2.0),
        ("Compute", 40.0),
        ("Network", 6.0),
        ("Storage", 18.0),
        ("Database", 25.0),
        ("Backup", 4.0),
        ("Logging", 9.0),
    ];
    let rows: Vec<serde_json::Value> = ["Oct", "Nov", "Dec"]
        .iter()
        .enumerate()
        .flat_map(|(m, month)| {
            services.map(|(s, k)| {
                serde_json::json!({"month": month, "service": s, "k": k + f64::from(u8::try_from(m).unwrap())})
            })
        })
        .collect();
    serde_json::json!({
        "v": 1, "form": "stacked-bar", "title": "Compute drove cloud spend up in December",
        "claim": {"kind": "change", "tone": "bad"}, "highlight": ["Compute"],
        "fields": {"x": "month", "y": "k", "series": "service"}, "data": {"rows": rows}
    })
}

/// More series than a form tells apart draw: the MCP route keeps the named
/// series and the largest of the rest; on stacked bars it sums the others
/// into one series, `Other`, drawn last, and on grouped bars and lines it
/// leaves them out, saying so in a note that names no series (ADR-171). The render route, which
/// corrects nothing, still refuses.
#[test]
fn more_series_than_a_form_tells_apart_group_their_tail_as_other() {
    // The plan's cloud spend: seven services in a stacked bar, one named.
    let v = cloud_spend();
    assert!(
        scene_of(&v).is_err(),
        "unmended, seven services are refused"
    );
    let (mended, s) = mended_scene(&v);
    let s = s.unwrap_or_else(|e| panic!("cloud spend: {e}"));
    let sums = series_sums(&mended);
    let names: Vec<&str> = sums.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Compute", "Network", "Storage", "Database", "Logging", "Other"
        ]
    );
    assert_eq!(
        sums[5].1,
        (2.0 + 3.0 + 4.0) + (4.0 + 5.0 + 6.0),
        "Other is Support and Backup summed"
    );
    let total: f64 = series_sums(&tiles_intent::parse(&v.to_string()).unwrap())
        .iter()
        .map(|(_, v)| v)
        .sum();
    let kept: f64 = sums.iter().map(|(_, v)| v).sum();
    assert!((total - kept).abs() < 1e-9, "no value is lost");
    assert_eq!(
        mended.notes,
        [
            "Form stacked-bar tells at most 6 series apart, so Tiles kept the named series \
             and the 4 largest besides and summed the other 2 as one series, \"Other\"."
        ]
    );
    for n in ["Support", "Backup"] {
        assert!(!mended.notes[0].contains(n), "the note names no series");
    }
    let compute: Vec<_> = s.marks().filter(|m| m.highlighted).collect();
    assert!(
        !compute.is_empty() && compute.iter().all(|m| m.emphasis == Emphasis::Bad),
        "Compute keeps its red, the bad claim's highlight"
    );
    // Series that fit are left alone: six services draw unmended.
    let (mended, s) = mended_scene(&{
        let mut v = cloud_spend();
        let six: Vec<serde_json::Value> = v["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["service"] != "Support")
            .cloned()
            .collect();
        v["data"]["rows"] = six.into();
        v
    });
    s.unwrap_or_else(|e| panic!("six services: {e}"));
    assert!(mended.notes.is_empty(), "{:?}", mended.notes);
}

/// Six lines with nothing named keep the five largest and leave the
/// smallest out, summing nothing, since lines may be rates; six grouped bars
/// leave their tail out the same way and keep the one series their title
/// names, which takes the accent (ADR-171).
#[test]
fn crowded_lines_leave_the_rest_out_and_a_titled_bar_is_kept() {
    let pal = engine().tokens().palette(Theme::default()).clone();
    // Six lines with nothing named: the five largest, the smallest left
    // out and nothing summed, since lines may be rates.
    let rows: Vec<serde_json::Value> = (0..7)
        .flat_map(|i| {
            ["W1", "W2", "W3"]
                .map(|w| serde_json::json!({"w": w, "s": format!("job{i}"), "v": 10 * (i + 1)}))
        })
        .collect();
    let mut v = intent(
        "multi-line",
        &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
        &rows,
    );
    v["title"] = "Seven build jobs by week".into();
    assert!(scene_of(&v).is_err(), "unmended, seven lines are refused");
    let (mended, s) = mended_scene(&v);
    s.unwrap_or_else(|e| panic!("seven lines: {e}"));
    let limit = pal.series;
    let sums = series_sums(&mended);
    let names: Vec<&str> = sums.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names.len(),
        limit,
        "as many lines as the palette tells apart"
    );
    assert_eq!(names, ["job1", "job2", "job3", "job4", "job5", "job6"]);
    assert!(
        sums.iter().all(|(n, v)| {
            let i: f64 = n[3..].parse().unwrap();
            (*v - 3.0 * 10.0 * (i + 1.0)).abs() < 1e-9
        }),
        "every kept line keeps its own values: {sums:?}"
    );
    assert_eq!(
        mended.notes,
        [format!(
            "Form multi-line tells at most {limit} lines apart, so Tiles kept the {limit} \
             largest and left out 1 line; lines are not summed, since they may be rates or \
             averages."
        )]
    );
    // A line already named Other is a line like any other.
    let mut v2 = v.clone();
    v2["data"]["rows"][0]["s"] = "Other".into();
    v2["data"]["rows"][1]["s"] = "Other".into();
    v2["data"]["rows"][2]["s"] = "Other".into();
    let (mended, _) = mended_scene(&v2);
    assert!(
        series_sums(&mended).iter().all(|(n, _)| n != "Other"),
        "the smallest, Other, is left out"
    );
    // Grouped bars may be rates too: the tail is left out, not summed, and
    // a title that names a small series keeps it, to take the accent, even
    // where the title also says "other".
    let mut v = intent(
        "grouped-bar",
        &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
        &rows,
    );
    v["title"] = "job0 cost less than every other build job".into();
    let (mended, s) = mended_scene(&v);
    let s = s.unwrap_or_else(|e| panic!("seven grouped bars: {e}"));
    let sums = series_sums(&mended);
    let names: Vec<&str> = sums.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names[0], "job0", "the titled series is kept: {names:?}");
    let k = pal.series;
    assert_eq!(names.len(), k, "one categorical slot per series: {names:?}");
    assert_eq!(
        names,
        ["job0", "job2", "job3", "job4", "job5", "job6"],
        "{names:?}"
    );
    assert!(!names.contains(&"Other"), "{names:?}");
    assert!(
        sums.iter().all(|(n, v)| {
            let i: f64 = n[3..].parse().unwrap();
            (*v - 3.0 * 10.0 * (i + 1.0)).abs() < 1e-9
        }),
        "every kept bar keeps its own values: {sums:?}"
    );
    let tail = 7 - k;
    assert_eq!(
        mended.notes,
        [
            format!(
                "Form grouped-bar tells at most {k} series apart, so Tiles kept the named \
                 series and the {} largest besides and left out {tail} series; grouped bars \
                 are not summed, since they may be rates or averages.",
                k - 1
            ),
            "The title names \"job0\", so Tiles highlighted it.".into()
        ]
    );
    assert_eq!(mended.highlight, ["job0"]);
    assert!(s.marks().any(|m| m.highlighted), "job0 takes the accent");
}

/// A title's subject is kept however small, so a crowded card never drops
/// what its title is about: six lines titled for the smallest keep it, and
/// a stacked bar titled for its smallest service keeps that service as its
/// own series, not inside Other. Neither takes the accent, which the title
/// gives only on grouped and bar-line charts (ADR-171, ADR-156).
#[test]
fn crowded_series_keep_the_one_the_title_names() {
    let rows: Vec<serde_json::Value> = (0..7)
        .flat_map(|i| {
            ["W1", "W2", "W3"]
                .map(|w| serde_json::json!({"w": w, "s": format!("job{i}"), "v": 10 * (i + 1)}))
        })
        .collect();
    let mut v = intent(
        "multi-line",
        &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
        &rows,
    );
    v["title"] = "job0 failed twice as often in W3".into();
    let (mended, s) = mended_scene(&v);
    let s = s.unwrap_or_else(|e| panic!("seven lines: {e}"));
    let names: Vec<String> = series_sums(&mended).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        ["job0", "job2", "job3", "job4", "job5", "job6"],
        "job0, the smallest, is kept and job1 left out"
    );
    assert!(mended.highlight.is_empty(), "{:?}", mended.highlight);
    assert!(
        !s.marks().any(|m| m.highlighted),
        "lines take no accent from the title"
    );
    let services = [
        ("Support", 1),
        ("Compute", 40),
        ("Network", 6),
        ("Storage", 18),
        ("Database", 25),
        ("Backup", 4),
        ("Logging", 9),
    ];
    let rows: Vec<serde_json::Value> = ["Oct", "Nov", "Dec"]
        .iter()
        .flat_map(|m| services.map(|(s, k)| serde_json::json!({"month": m, "service": s, "k": k})))
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "stacked-bar", "title": "Support costs tripled",
        "claim": {"kind": "change", "tone": "bad"},
        "fields": {"x": "month", "y": "k", "series": "service"}, "data": {"rows": rows}
    });
    assert!(
        scene_of(&v).is_err(),
        "unmended, seven services are refused"
    );
    let (mended, s) = mended_scene(&v);
    s.unwrap_or_else(|e| panic!("seven services: {e}"));
    let sums = series_sums(&mended);
    let limit = engine().tokens().palette(Theme::default()).series;
    assert_eq!(
        sums.len(),
        limit,
        "one colour per series, Other's among them: {sums:?}"
    );
    assert_eq!(
        sums,
        [
            ("Support".to_string(), 3.0),
            ("Compute".into(), 120.0),
            ("Storage".into(), 54.0),
            ("Database".into(), 75.0),
            ("Logging".into(), 27.0),
            ("Other".into(), 3.0 * f64::from(6 + 4)),
        ],
        "Support and Logging keep their own three months and Other holds Network and Backup"
    );
    assert!(mended.highlight.is_empty(), "{:?}", mended.highlight);
}

/// A stacked bar of seven services' monthly spend titled `title`, with
/// `highlight`: Support the smallest, Compute the largest.
fn seven_services(title: &str, highlight: &[&str]) -> serde_json::Value {
    let services = [
        ("Support", 1),
        ("Compute", 40),
        ("Network", 6),
        ("Storage", 18),
        ("Database", 25),
        ("Backup", 4),
        ("Logging", 9),
    ];
    let rows: Vec<serde_json::Value> = ["Oct", "Nov", "Dec"]
        .iter()
        .flat_map(|m| services.map(|(s, k)| serde_json::json!({"month": m, "service": s, "k": k})))
        .collect();
    serde_json::json!({
        "v": 1, "form": "stacked-bar", "title": title,
        "claim": {"kind": "change", "tone": "bad"}, "highlight": highlight,
        "fields": {"x": "month", "y": "k", "series": "service"}, "data": {"rows": rows}
    })
}

/// Text left in a crowded card's number column is refused naming the row
/// the model sent, so the rows are neither regrouped nor moved first
/// (ADR-171).
#[test]
fn a_crowded_card_with_text_for_a_number_names_the_row_as_sent() {
    let mut v = seven_services("Cloud spend by service", &[]);
    // Row 7 is November's first, Support.
    v["data"]["rows"][7]["k"] = "1 est".into();
    let (mended, s) = mended_scene(&v);
    let err = s.unwrap_err().to_string();
    assert!(err.contains("holds text in row 7"), "{err}");
    assert!(mended.notes.is_empty(), "{:?}", mended.notes);
    let sc = mended.column("series").unwrap();
    let sent: Vec<String> = v["data"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["service"].as_str().unwrap().to_string())
        .collect();
    let drawn: Vec<String> = mended.table.rows.iter().map(|r| r[sc].label()).collect();
    assert_eq!(drawn, sent, "the rows stay as sent");
}

/// A series the data already names `Others` joins the tail on a crowded
/// stacked bar, so the card draws one Other, never `Others` beside it
/// (ADR-171).
#[test]
fn a_crowded_stacked_bar_folds_its_own_others_into_other() {
    let mut v = seven_services("Cloud spend by service", &[]);
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        if row["service"] == "Database" {
            row["service"] = "Others".into();
        }
    }
    let (mended, s) = mended_scene(&v);
    s.unwrap_or_else(|e| panic!("seven services with Others: {e}"));
    let sums = series_sums(&mended);
    assert_eq!(
        sums.len(),
        engine().tokens().palette(Theme::default()).series,
        "{sums:?}"
    );
    assert_eq!(
        sums,
        [
            ("Compute".to_string(), 120.0),
            ("Network".into(), 18.0),
            ("Storage".into(), 54.0),
            ("Backup".into(), 12.0),
            ("Logging".into(), 27.0),
            ("Other".into(), 3.0 * f64::from(25 + 1)),
        ],
        "Others joins Support in Other"
    );
}

/// The series of scene `s`'s marks drawn in the accent, read from
/// `mended`'s rows, in drawing order.
fn accented(mended: &tiles_intent::Intent, s: &Scene) -> Vec<String> {
    let sc = mended.column("series").unwrap();
    let mut out: Vec<String> = s
        .marks()
        .filter(|m| m.highlighted)
        .filter_map(|m| Some(mended.table.rows[m.datum?][sc].label()))
        .collect();
    out.dedup();
    out
}

/// Every series a crowded card's title names is kept, however small: a
/// stacked bar and six lines whose titles name two series keep both, and a
/// highlighted service keeps the accent beside a second service its title
/// names, which is kept in its own colour. A title naming more series than
/// the form tells apart is refused rather than drawn without one (ADR-171).
#[test]
fn crowded_series_keep_every_series_the_title_names() {
    let pal = engine().tokens().palette(Theme::default()).clone();
    let stacked = seven_services;
    // Two services named, no highlight: both kept, Other one colour of
    // the palette's, and neither takes the accent.
    let (mended, s) = mended_scene(&stacked("Support overtook Backup", &[]));
    let s = s.unwrap_or_else(|e| panic!("Support and Backup: {e}"));
    let sums = series_sums(&mended);
    assert_eq!(sums.len(), pal.series, "{sums:?}");
    assert_eq!(
        sums,
        [
            ("Support".to_string(), 3.0),
            ("Compute".into(), 120.0),
            ("Storage".into(), 54.0),
            ("Database".into(), 75.0),
            ("Backup".into(), 12.0),
            ("Other".into(), 3.0 * f64::from(6 + 9)),
        ]
    );
    assert!(mended.highlight.is_empty(), "{:?}", mended.highlight);
    assert_eq!(accented(&mended, &s), Vec::<String>::new());
    // A highlighted service beside a second its title names: Compute
    // takes the accent, Support is kept in its own colour, and the
    // categorical slots tell apart the named, the largest besides and Other.
    let (mended, s) = mended_scene(&stacked("Compute overtook Support", &["Compute"]));
    let s = s.unwrap_or_else(|e| panic!("Compute and Support: {e}"));
    let sums = series_sums(&mended);
    assert_eq!(sums.len(), pal.series, "{sums:?}");
    assert_eq!(
        sums,
        [
            ("Support".to_string(), 3.0),
            ("Compute".into(), 120.0),
            ("Storage".into(), 54.0),
            ("Database".into(), 75.0),
            ("Logging".into(), 27.0),
            ("Other".into(), 3.0 * f64::from(6 + 4)),
        ]
    );
    assert_eq!(mended.highlight, ["Compute"]);
    assert_eq!(accented(&mended, &s), ["Compute"]);
    // Seven lines whose title names two: job0, the smallest, and job3 are
    // both kept, and job1 left out in job0's place.
    let rows: Vec<serde_json::Value> = (0..7)
        .flat_map(|i| {
            ["W1", "W2", "W3"]
                .map(|w| serde_json::json!({"w": w, "s": format!("job{i}"), "v": 10 * (i + 1)}))
        })
        .collect();
    let mut v = intent(
        "multi-line",
        &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
        &rows,
    );
    v["title"] = "job0 and job3 failed most".into();
    let (mended, s) = mended_scene(&v);
    let s = s.unwrap_or_else(|e| panic!("job0 and job3: {e}"));
    let names: Vec<String> = series_sums(&mended).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names.len(), pal.series);
    assert_eq!(names, ["job0", "job2", "job3", "job4", "job5", "job6"]);
    assert!(mended.highlight.is_empty(), "{:?}", mended.highlight);
    assert_eq!(accented(&mended, &s), Vec::<String>::new());
    // Four services named: one more is kept as the largest besides, Other
    // takes the remaining two, and the note says so.
    let (mended, s) = mended_scene(&stacked("Support, Backup, Network and Logging rose", &[]));
    s.unwrap_or_else(|e| panic!("four named: {e}"));
    assert_eq!(
        series_sums(&mended),
        [
            ("Support".to_string(), 3.0),
            ("Compute".into(), 120.0),
            ("Network".into(), 18.0),
            ("Backup".into(), 12.0),
            ("Logging".into(), 27.0),
            ("Other".into(), 3.0 * f64::from(25 + 18)),
        ]
    );
    assert_eq!(
        mended.notes,
        [format!(
            "Form stacked-bar tells at most {} series apart, so Tiles kept the named series and \
             the 1 largest besides and summed the other 2 as one series, \"Other\".",
            pal.series
        )]
    );
    // Six services named, more than a stacked bar keeps beside Other:
    // refused, nothing grouped and nothing noted.
    let (mended, s) = mended_scene(&stacked(
        "Support, Compute, Backup, Network, Logging and Storage all rose",
        &[],
    ));
    assert!(s.is_err(), "the named services cannot all be told apart");
    assert!(mended.notes.is_empty(), "{:?}", mended.notes);
    assert!(series_sums(&mended).iter().all(|(n, _)| n != "Other"));
}

/// A highlight naming a period, which the title names, still keeps the
/// series the title is about, however small: it is kept in its own colour,
/// the period keeping the accent, on lines and grouped bars alike
/// (ADR-171).
#[test]
fn a_highlighted_period_keeps_the_series_the_title_names() {
    let limit = engine().tokens().palette(Theme::default()).series;
    let rows: Vec<serde_json::Value> = (0..7)
        .flat_map(|i| {
            ["W1", "W2", "W3"]
                .map(|w| serde_json::json!({"w": w, "s": format!("job{i}"), "v": 10 * (i + 1)}))
        })
        .collect();
    for form in ["multi-line", "grouped-bar"] {
        let mut v = intent(
            form,
            &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
            &rows,
        );
        v["title"] = "job0 failed twice as often in W3".into();
        v["highlight"] = serde_json::json!(["W3"]);
        let (mended, s) = mended_scene(&v);
        let s = s.unwrap_or_else(|e| panic!("{form}: {e}"));
        let names: Vec<String> = series_sums(&mended).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names.len(), limit, "{form}: {names:?}");
        assert_eq!(
            names,
            ["job0", "job2", "job3", "job4", "job5", "job6"],
            "{form}: job0, the smallest, is kept and job1 left out"
        );
        assert_eq!(mended.highlight, ["W3"], "{form}");
        assert!(
            s.marks().any(|m| m.highlighted),
            "{form}: W3 keeps the accent"
        );
    }
}

/// Two highlighted series where one can take the accent are cut to the
/// first however many series come before the second, so the same request
/// draws the same card whatever the rows' order (ADR-171).
#[test]
fn two_highlighted_crowded_series_draw_alike_in_any_row_order() {
    let services = [
        ("Support", 1),
        ("Compute", 40),
        ("Network", 6),
        ("Backup", 4),
        ("Logging", 9),
        ("Storage", 18),
        ("Database", 25),
    ];
    let card = |order: &[usize]| {
        let rows: Vec<serde_json::Value> = ["Oct", "Nov", "Dec"]
            .iter()
            .flat_map(|m| {
                order.iter().map(move |&i| {
                    let (s, k) = services[i];
                    serde_json::json!({"month": m, "service": s, "k": k})
                })
            })
            .collect();
        let v = serde_json::json!({
            "v": 1, "form": "stacked-bar", "title": "Compute and Storage drove cloud spend up",
            "claim": {"kind": "change", "tone": "bad"}, "highlight": ["Compute", "Storage"],
            "fields": {"x": "month", "y": "k", "series": "service"}, "data": {"rows": rows}
        });
        let (mended, s) = mended_scene(&v);
        let s = s.unwrap_or_else(|e| panic!("order {order:?}: {e}"));
        assert!(
            s.marks().any(|m| m.highlighted),
            "order {order:?}: Compute takes the accent"
        );
        let mut sums = series_sums(&mended);
        sums.sort_by(|a, b| a.0.cmp(&b.0));
        (mended.highlight, sums, mended.notes)
    };
    let late = card(&[0, 1, 2, 3, 4, 5, 6]);
    let early = card(&[0, 1, 5, 2, 3, 4, 6]);
    assert_eq!(late, early);
    assert_eq!(late.0, ["Compute"]);
    let names: Vec<&str> = late.1.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(
        names,
        [
            "Compute", "Database", "Logging", "Network", "Other", "Storage"
        ]
    );
    let other = late
        .1
        .iter()
        .find(|(n, _)| n == "Other")
        .expect("Other is drawn");
    assert_eq!(
        other.1,
        3.0 * f64::from(1 + 4),
        "Other is Support and Backup"
    );
}

/// Rows sorted by series, as `ORDER BY service, month` returns them, with
/// the smallest series first and a kept series missing the first period:
/// moving Other's rows last would open the axis on Nov. A stacked bar keeps
/// them in place, so the months stay as sent; lines, which would draw the
/// kept rows from W2, stay refused (ADR-171, K6).
#[test]
fn crowded_series_never_reorder_the_periods() {
    let months = ["Oct", "Nov", "Dec"];
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for (s, k, from) in [
        ("Analytics", 1, 0),
        ("Compute", 40, 1),
        ("Database", 25, 0),
        ("Network", 2, 0),
        ("Storage", 18, 0),
        ("Backup", 4, 0),
        ("Logging", 9, 0),
    ] {
        for m in &months[from..] {
            rows.push(serde_json::json!({"month": m, "service": s, "k": k}));
        }
    }
    let v = serde_json::json!({
        "v": 1, "form": "stacked-bar", "title": "Compute drove cloud spend up in December",
        "claim": {"kind": "change", "tone": "bad"}, "highlight": ["Compute"],
        "fields": {"x": "month", "y": "k", "series": "service"}, "data": {"rows": rows}
    });
    let (mended, s) = mended_scene(&v);
    let s = s.unwrap_or_else(|e| panic!("sorted by service: {e}"));
    let drawn: Vec<String> = texts(&s, Part::AxisLabel)
        .into_iter()
        .filter(|t| months.contains(&t.as_str()))
        .collect();
    assert_eq!(drawn, months, "the months in the order sent");
    let names: Vec<String> = series_sums(&mended).into_iter().map(|(n, _)| n).collect();
    assert!(names.contains(&"Other".to_string()), "{names:?}");
    assert!(!names.iter().any(|n| n == "Analytics" || n == "Network"));
    // Seven lines whose first, the smallest, alone opens on W1 before the
    // next starts at W2.
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for i in 0..7 {
        let weeks: &[&str] = if i == 1 {
            &["W2", "W3"]
        } else {
            &["W1", "W2", "W3"]
        };
        for w in weeks {
            rows.push(serde_json::json!({"w": w, "s": format!("job{i}"), "v": 10 * (i + 1)}));
        }
    }
    let mut v = intent(
        "multi-line",
        &serde_json::json!({"x": "w", "y": "v", "series": "s"}),
        &rows,
    );
    v["title"] = "Seven build jobs by week".into();
    let (mended, s) = mended_scene(&v);
    assert!(s.is_err(), "the kept lines would open on W2");
    assert!(mended.notes.is_empty(), "{:?}", mended.notes);
}

#[test]
fn k1_a_spotlight_on_one_line_among_many_draws_the_rest_in_the_one_context_grey() {
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let e = engine();
    for form in ["multi-line", "slope"] {
        let mut v = intent(form, &fields, &series_rows(9));
        v["highlight"] = serde_json::json!(["S3"]);
        let s = scene_of(&v).unwrap_or_else(|e| panic!("{form}: {e}"));
        let grey = e.tokens().palette(s.theme).context_grey;
        for m in s.marks() {
            let Some(row) = m.datum else { continue };
            let name = v["data"]["rows"][row]["s"].as_str().unwrap();
            let i: usize = name[1..].parse().unwrap();
            // From five lines every unnamed line takes the one grey (ADR-257).
            let want = match i {
                3 => Emphasis::Accent,
                _ => Emphasis::ContextGrey,
            };
            assert_eq!(
                m.emphasis, want,
                "K1 {form}: {name} takes the accent if named, else the one context grey"
            );
            if want == Emphasis::ContextGrey {
                assert_eq!(Some(Rgba { a: 255, ..m.color }), grey, "K1 {form}: {name}");
            }
        }
    }
    let err = scene_of(&intent("multi-line", &fields, &series_rows(9)))
        .unwrap_err()
        .to_string();
    assert!(
        err.starts_with("fields.series: 9 distinct values, at most"),
        "{err}"
    );
}

#[test]
fn adr240_unnamed_stacks_and_groups_beside_a_named_series_take_the_slots_after_the_accent() {
    let limit = engine().tokens().palette(Theme::default()).series;
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    for form in ["grouped-bar", "stacked-bar"] {
        let mut v = intent(form, &fields, &series_rows(limit));
        v["highlight"] = serde_json::json!(["S0"]);
        let s = scene_of(&v).unwrap_or_else(|e| panic!("{form}: {e}"));
        let mut unnamed: Vec<Emphasis> = s
            .marks()
            .filter(|m| !m.highlighted)
            .map(|m| m.emphasis)
            .collect();
        unnamed.sort_by_key(|e| format!("{e:?}"));
        unnamed.dedup();
        assert_eq!(
            unnamed,
            (1..limit).map(Emphasis::Series).collect::<Vec<_>>(),
            "{form}: each unnamed series has its own slot after the accent"
        );
        let mut v = intent(form, &fields, &series_rows(limit + 1));
        v["highlight"] = serde_json::json!(["S0"]);
        assert_eq!(
            scene_of(&v).unwrap_err().to_string(),
            format!(
                "fields.series: {} distinct values, at most {limit} can be told apart; keep the \
                 top {} and group the rest as Other, or pick another form",
                limit + 1,
                limit - 1
            ),
            "{form}"
        );
    }
}

#[test]
fn the_advice_beside_a_named_line_draws_when_followed() {
    // A bar-line's line always takes one slot after its columns, so keeping
    // the top the refusal names must draw.
    let most = engine().tokens().palette(Theme::default()).series - 1;
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s", "line": "r"});
    let with_line = |n: usize| {
        let mut rows = series_rows(n);
        for row in rows.iter_mut().take(2) {
            row["r"] = 5.into();
        }
        let mut v = intent("bar-line", &fields, &rows);
        v["highlight"] = serde_json::json!(["r"]);
        v
    };
    let err = scene_of(&with_line(most + 1)).unwrap_err().to_string();
    let top: usize = err
        .split("keep the top ")
        .nth(1)
        .and_then(|t| t.split(' ').next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{err}"));
    scene_of(&with_line(top + 1))
        .unwrap_or_else(|e| panic!("the top {top} and Other beside the line: {e}"));
}

#[test]
fn long_labels_are_cut_short_and_legends_wrap_inside_the_card() {
    let e = engine();
    let long =
        "Spring campaign for returning merchants in the Benelux region, paid search and social"
            .repeat(2);
    let long = &long[..120];
    let inside = |s: &Scene, form: &str| {
        for part in [Part::AxisLabel, Part::Legend, Part::Value] {
            for t in s.part(part).filter(|t| t.text().is_some()) {
                let b = text_box(&e, t);
                assert!(
                    b.left >= s.card.left && b.right <= s.card.right,
                    "{form}: {:?} leaves the card",
                    t.text()
                );
            }
        }
        assert!(
            s.plot.width() > 150.0,
            "{form}: the plot is {} px wide",
            s.plot.width()
        );
    };
    for form in [
        "bar", "lollipop", "dot-plot", "dumbbell", "bullet", "column",
    ] {
        let mut v = fixture(form);
        v.as_object_mut().unwrap().remove("highlight");
        let x = v["fields"]["x"].as_str().unwrap().to_string();
        v["data"]["rows"][0][&x] = long.into();
        let s = scene_of(&v).unwrap();
        assert!(
            texts(&s, Part::AxisLabel).iter().any(|l| l.ends_with('…')),
            "{form}: the long label is cut short"
        );
        if form != "column" {
            inside(&s, form);
        }
    }
    let mut v = fixture("slope");
    let series = v["fields"]["series"].as_str().unwrap().to_string();
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        if row[&series] == "Search" {
            row[&series] = long.into();
        }
    }
    v["highlight"] = serde_json::json!([long]);
    let s = scene_of(&v).unwrap();
    assert!(
        s.marks().any(|m| m.highlighted),
        "slope: the long series is named"
    );
    inside(&s, "slope");
    let rows: Vec<serde_json::Value> = (0..5)
        .flat_map(|i| {
            ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": format!("A rather long series name {i}"), "v": i + 1}))
        })
        .collect();
    let s = scene_of(&intent(
        "grouped-bar",
        &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
        &rows,
    ))
    .unwrap();
    inside(&s, "grouped-bar");
    let mut rows: Vec<i32> = s
        .part(Part::Legend)
        .filter_map(|i| match i.shape {
            #[allow(clippy::cast_possible_truncation)] // Test coordinates.
            Shape::Text { y, .. } => Some(y.round() as i32),
            _ => None,
        })
        .collect();
    rows.dedup();
    assert!(rows.len() > 1, "the legend wraps onto more rows: {rows:?}");
    let legend_bottom = s
        .part(Part::Legend)
        .map(|i| i.bounds().bottom)
        .fold(0.0, f32::max);
    assert!(
        s.marks().all(|m| m.bounds().top > legend_bottom),
        "the plot starts below the wrapped legend"
    );
}

#[test]
fn forms_refuse_when_no_complete_row_or_pair_remains() {
    let cases = [
        intent(
            "scatter",
            &serde_json::json!({"x": "a", "y": "b"}),
            &[
                serde_json::json!({"a": 1, "b": null}),
                serde_json::json!({"a": null, "b": 2}),
            ],
        ),
        intent(
            "dumbbell",
            &serde_json::json!({"x": "k", "lo": "a", "hi": "b"}),
            &[
                serde_json::json!({"k": "x", "a": 1, "b": null}),
                serde_json::json!({"k": "y", "a": null, "b": 2}),
            ],
        ),
        intent(
            "slope",
            &serde_json::json!({"x": "p", "y": "v", "series": "s"}),
            &[
                serde_json::json!({"p": "2025", "s": "Search", "v": 1}),
                serde_json::json!({"p": "2026", "s": "Email", "v": 2}),
            ],
        ),
        intent(
            "slope",
            &serde_json::json!({"x": "p", "y": "v", "series": "s"}),
            &[serde_json::json!({"p": "2025", "s": "Search", "v": 1})],
        ),
    ];
    for v in &cases {
        let err = scene_of(v).unwrap_err().to_string();
        assert!(err.starts_with("data.rows:"), "{}: {err}", v["form"]);
        assert!(!err.contains('\n'));
    }
}

/// A small seeded xorshift generator, so the label property runs the same
/// cases every time without a new dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(n).unwrap()).unwrap()
    }

    /// Words from a campaign-like vocabulary up to about `least` plus a
    /// random share of `spread` characters.
    fn words(&mut self, least: usize, spread: usize) -> String {
        const VOCAB: &[&str] = &[
            "2026",
            "Q3",
            "Spring",
            "campaign",
            "NL",
            "returning",
            "-",
            "Search",
            "Social",
            "all",
            "devices",
            "and",
            "platforms",
            "worldwide",
            "email",
            "brand",
            "promo",
            "retarget",
            "EU",
            "merchants",
            "paid",
            "organic",
        ];
        let chars = least + self.below(spread);
        let mut out = String::new();
        while out.len() < chars {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(VOCAB[self.below(VOCAB.len())]);
        }
        out
    }
}

/// Distinct label sets sharing a long start, a long end, or both, led by
/// the two look-alike pairs from review.
fn label_sets() -> Vec<Vec<String>> {
    let mut sets: Vec<Vec<String>> = vec![
        vec![
            "2026 Q3 Spring campaign NL returning - Search".into(),
            "2026 Q3 Spring campaign NL returning - Social".into(),
        ],
        vec![
            "2026 Q3 Spring campaign NL returning - Search - all devices and platforms worldwide"
                .into(),
            "2026 Q3 Spring campaign NL returning - Social - all devices and platforms worldwide"
                .into(),
        ],
    ];
    let mut rng = Rng(0x7469_6c65_7321);
    for case in 0..24 {
        let prefix = if case % 3 == 1 {
            String::new()
        } else {
            rng.words(20, 40)
        };
        let suffix = if case % 3 == 0 {
            String::new()
        } else {
            rng.words(20, 30)
        };
        let mut set: Vec<String> = Vec::new();
        let size = 2 + rng.below(11);
        while set.len() < size {
            let middle = rng.words(1, 16);
            let label: String = [prefix.as_str(), middle.as_str(), suffix.as_str()]
                .iter()
                .filter(|p| !p.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(120)
                .collect();
            if !set.contains(&label) {
                set.push(label);
            }
        }
        sets.push(set);
    }
    sets
}

#[test]
fn different_categories_never_print_the_same_label() {
    let e = engine();
    let card = &e.tokens().card;
    let colours = e.tokens().palette(Theme::default()).series;
    for (case, labels) in label_sets().iter().enumerate() {
        let bar: Vec<serde_json::Value> = labels
            .iter()
            .enumerate()
            .map(|(i, l)| serde_json::json!({"k": l, "v": i + 1}))
            .collect();
        let grouped: Vec<serde_json::Value> = labels
            .iter()
            .take(colours)
            .flat_map(|l| ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": l, "v": 3})))
            .collect();
        let charts = [
            (
                intent("bar", &serde_json::json!({"x": "k", "y": "v"}), &bar),
                Part::AxisLabel,
                labels.len(),
            ),
            (
                intent(
                    "grouped-bar",
                    &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
                    &grouped,
                ),
                Part::Legend,
                labels.len().min(colours),
            ),
        ];
        for width in [320.0, 640.0, 1100.0] {
            for (v, part, shown) in &charts {
                let parsed = tiles_intent::parse(&v.to_string()).unwrap();
                let opts = Options {
                    width,
                    ..Options::default()
                };
                let s = e.scene(&parsed, &opts).unwrap();
                let max = 0.35 * (s.card.width() - 2.0 * (card.border + card.padding));
                let printed: Vec<&Item> = s
                    .part(*part)
                    .filter(|t| t.text().is_some_and(|l| !["Q1", "Q2"].contains(&l)))
                    .collect();
                let texts: Vec<&str> = printed.iter().filter_map(|t| t.text()).collect();
                let at = format!("case {case}, {} at {width} px: {texts:?}", v["form"]);
                assert_eq!(texts.len(), *shown, "{at}");
                let distinct: std::collections::HashSet<&&str> = texts.iter().collect();
                assert_eq!(distinct.len(), texts.len(), "{at}: two labels print alike");
                for item in &printed {
                    assert!(
                        text_box(&e, item).width() <= max + 0.01,
                        "{at}: {:?} is wider than {max} px",
                        item.text()
                    );
                }
                if case < 2 {
                    for word in ["Search", "Social"] {
                        assert!(
                            texts.iter().any(|t| t.contains(word)),
                            "{at}: the differing word {word} shows"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn several_named_series_cannot_share_the_accent() {
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    for form in ["grouped-bar", "stacked-bar", "multi-line", "slope"] {
        let mut v = intent(form, &fields, &series_rows(4));
        v["highlight"] = serde_json::json!(["S0", "S1"]);
        assert_eq!(
            scene_of(&v).unwrap_err().to_string(),
            format!(
                "highlight: 2 series named on {form}, only 1 can take the accent; name one, or \
                 drop highlight to give each series its own colour"
            ),
        );
    }
}

/// Every series' colour as drawn: the legend's swatches, or each line's
/// colour where a form has no legend.
fn drawn_series(s: &Scene, v: &serde_json::Value) -> Vec<(String, tiles_engine::color::Rgba)> {
    let swatches: Vec<_> = s
        .part(Part::Legend)
        .filter(|i| matches!(i.shape, Shape::Circle { .. }))
        .map(|i| i.color)
        .collect();
    if swatches.is_empty() {
        s.marks()
            .filter(|m| matches!(m.shape, Shape::Line { .. }))
            .filter_map(|m| {
                let row = m.datum?;
                Some((v["data"]["rows"][row]["s"].as_str()?.to_string(), m.color))
            })
            .collect()
    } else {
        texts(s, Part::Legend).into_iter().zip(swatches).collect()
    }
}

#[test]
fn only_the_rest_group_ever_shares_a_series_colour() {
    let e = engine();
    let mut rng = Rng(0x7365_7269_6573);
    let forms = ["grouped-bar", "stacked-bar", "multi-line", "slope"];
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s"});
    let (mut drawn, mut refused) = (0, 0);
    for case in 0..200 {
        let form = forms[rng.below(forms.len())];
        let n = 1 + rng.below(10);
        let mut v = intent(form, &fields, &series_rows(n));
        let mut named: Vec<String> = Vec::new();
        for _ in 0..rng.below(4) {
            let pick = if rng.below(6) == 0 {
                "Q1".to_string()
            } else {
                format!("S{}", rng.below(n))
            };
            if !named.contains(&pick) {
                named.push(pick);
            }
        }
        v["highlight"] = serde_json::json!(named);
        v["claim"]["tone"] = ["good", "bad", "neutral"][rng.below(3)].into();
        let theme = [light(), dark()][rng.below(2)];
        let at = format!("case {case}: {form}, {n} series, highlight {named:?}");
        let parsed = tiles_intent::parse(&v.to_string()).unwrap();
        let opts = Options {
            theme,
            ..Options::default()
        };
        match e.scene(&parsed, &opts) {
            Ok(s) => {
                drawn += 1;
                // From five lines the lines beside a named one share the one
                // context grey (ADR-257); a theme without it, the last of
                // the ordered greys.
                let pal = e.tokens().palette(theme);
                let quietest = pal.context_grey.unwrap_or(*pal.context.last().unwrap());
                let series = drawn_series(&s, &v);
                assert!(!series.is_empty(), "{at}: no series drawn");
                for (i, (a, ca)) in series.iter().enumerate() {
                    for (b, cb) in &series[i + 1..] {
                        if a != b && ca == cb {
                            assert!(
                                *ca == quietest
                                    && ["multi-line", "slope"].contains(&form)
                                    && !named.contains(a)
                                    && !named.contains(b),
                                "{at}: {a} and {b} share a colour outside the rest group"
                            );
                        }
                    }
                }
            }
            Err(err) => {
                refused += 1;
                let err = err.to_string();
                let key = err.split_once(": ").map_or("", |(k, _)| k);
                assert!(
                    key == "fields.series" || key == "highlight" || key.starts_with("highlight["),
                    "{at}: {err} names no key"
                );
                assert!(!err.contains('\n'), "{at}");
            }
        }
    }
    assert!(
        drawn > 20 && refused > 20,
        "{drawn} drawn, {refused} refused"
    );
}

/// A gallery case's intent: a gallery card's own rows, in
/// `tests/intents/gallery/` (ADR-059).
fn gallery(case: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents/gallery")
        .join(format!("{case}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn t7_numbers_carry_the_measures_unit() {
    let s = scene_of(&gallery("slope")).unwrap();
    let values = texts(&s, Part::Value);
    assert!(
        values.contains(&"Partner  31%".to_string()),
        "T7: {values:?}"
    );
    assert!(values.contains(&"34%".to_string()), "T7: {values:?}");
    let s = scene_of(&gallery("waterfall")).unwrap();
    let values = texts(&s, Part::Value);
    assert!(values.contains(&"+€1.1M".to_string()), "T7: {values:?}");
    assert!(
        values.contains(&"\u{2212}€0.2M".to_string()),
        "T7: {values:?}"
    );
    let s = scene_of(&gallery("multi-line")).unwrap();
    let ticks = texts(&s, Part::AxisLabel);
    assert!(
        ticks.contains(&"40%".to_string()),
        "T7: axis ticks carry it, {ticks:?}"
    );
    let s = scene_of(&gallery("column-highlight")).unwrap();
    let ticks = texts(&s, Part::AxisLabel);
    assert!(
        ticks.contains(&"3k".to_string()) && ticks.contains(&"0".to_string()),
        "T7: whole-thousand ticks read compact, {ticks:?}"
    );
    // An unknown unit draws the values plain, and the intent says so.
    let mut v = fixture("column");
    v["unit"] = "yen".into();
    let read = tiles_intent::parse(&v.to_string()).unwrap();
    assert_eq!(read.unit, None, "T7: an unknown unit is left out");
    assert!(read.notes[0].contains("\"yen\" is not one it writes"));
    let mut v = fixture("column");
    v["unit"] = "$".into();
    let read = tiles_intent::parse(&v.to_string()).unwrap();
    assert_eq!(
        read.unit,
        Some(tiles_intent::Unit::Usd),
        "T7: $ reads as usd"
    );
    assert_eq!(read.notes, ["Tiles read unit \"$\" as usd."]);
    // A scatter's unit is its y measure's; seats stay a plain count.
    let mut v = fixture("scatter");
    v["unit"] = "percent".into();
    let s = scene_of(&v).unwrap();
    let globex = s
        .marks()
        .find(|m| m.highlighted)
        .and_then(|m| m.tip.clone())
        .expect("T7: Globex has a tooltip");
    assert_eq!(
        globex, "seats: 410\nfeatures: 6%\naccount: Globex",
        "T7: the tooltip's y carries the unit"
    );
    let ticks = texts(&s, Part::AxisLabel);
    assert!(
        ticks.iter().any(|t| t.ends_with('%')) && ticks.iter().any(|t| !t.ends_with('%')),
        "T7: y ticks carry it, x ticks do not, {ticks:?}"
    );
    // A big number in a share carries it, and writes only the number, as
    // the gallery's big number does (ADR-015).
    let rows: Vec<serde_json::Value> = [("Q1", 28), ("Q2", 30), ("Q3", 31)]
        .iter()
        .map(|(q, v)| serde_json::json!({"q": q, "v": v}))
        .collect();
    let mut v = intent(
        "big-number",
        &serde_json::json!({"x": "q", "y": "v"}),
        &rows,
    );
    v["unit"] = "percent".into();
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::Value), ["31%"], "T7");
    assert_eq!(
        texts(&s, Part::AxisLabel),
        ["Q1"],
        "T7: the sparkline names where it starts"
    );
}

#[test]
fn a_monthly_big_number_names_its_start_as_months_ago() {
    let rows: Vec<serde_json::Value> = (1..=12)
        .map(|m| serde_json::json!({"m": format!("2026-{m:02}"), "v": 100 + m}))
        .collect();
    let v = intent(
        "big-number",
        &serde_json::json!({"x": "m", "y": "v"}),
        &rows,
    );
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::AxisLabel), ["11 months ago"]);
    let start = s.part(Part::AxisLabel).next().unwrap();
    let line = s
        .marks()
        .find_map(|m| match &m.shape {
            Shape::Line { points, .. } => Some(points.clone()),
            _ => None,
        })
        .unwrap();
    let Shape::Text { x, y, .. } = &start.shape else {
        panic!()
    };
    assert!(
        (x - line[0].0).abs() < 0.01,
        "it starts where the line does"
    );
    assert!(*y > line[0].1, "it sits under the line's first point");
    assert!(
        line.iter().all(|p| p.0 < s.plot.right),
        "the last point stops short of the edge"
    );
}

#[test]
fn t8_monthly_periods_read_as_a_thinned_time_axis() {
    let s = scene_of(&gallery("multi-line")).unwrap();
    let months: Vec<String> = texts(&s, Part::AxisLabel)
        .into_iter()
        .filter(|t| !t.ends_with('%'))
        .collect();
    assert_eq!(months, ["Oct 25", "Jan 26", "Apr 26", "Jul 26"], "T8");
    // Month names stay as written.
    let s = scene("line");
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Jun".to_string()),
        "T8"
    );
    // Columns keep one label per band, relabelled but never thinned.
    let rows: Vec<serde_json::Value> = (1..=6)
        .map(|m| serde_json::json!({"m": format!("2026-{m:02}"), "v": 100 + m}))
        .collect();
    let v = intent("column", &serde_json::json!({"x": "m", "y": "v"}), &rows);
    let months = texts(&scene_of(&v).unwrap(), Part::AxisLabel);
    assert_eq!(
        months,
        ["Jan 26", "Feb 26", "Mar 26", "Apr 26", "May 26", "Jun 26"],
        "T8: a column per month keeps its label"
    );
}

/// Bare month names under a point-based axis that cannot all be written thin
/// to an even calendar step, phased on the month a highlighted point or the
/// title names, so that month is always written (T8), at every width a card
/// is drawn.
#[test]
fn t8_month_names_thin_to_an_even_step_that_keeps_the_named_month() {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let e = engine();
    let mut april = fixture("line");
    april["title"] = "Weekly active teams dipped in April, then climbed".into();
    let cases = [
        ("area", fixture("area"), Some("Jun")),
        ("area-labelled", fixture("area-labelled"), Some("Jun")),
        ("line", fixture("line"), None),
        ("line titled April", april, Some("Apr")),
    ];
    for (name, v, named) in cases {
        let parsed = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [320.0, 432.0, 640.0, 856.0] {
            let s = e
                .scene(
                    &parsed,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let shown: Vec<String> = texts(&s, Part::AxisLabel)
                .into_iter()
                .filter(|t| MONTHS.contains(&t.as_str()))
                .collect();
            let at: Vec<usize> = shown
                .iter()
                .map(|t| MONTHS.iter().position(|m| m == t).unwrap())
                .collect();
            let steps: Vec<usize> = at.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(
                steps.windows(2).all(|w| w[0] == w[1])
                    && steps.first().is_none_or(|s| [1, 2, 3, 6].contains(s)),
                "T8: {name} at {width} px thins unevenly: {shown:?}"
            );
            if let Some(m) = named {
                assert!(
                    shown.iter().any(|t| t == m),
                    "T8: {name} at {width} px leaves out {m}: {shown:?}"
                );
            }
            if width >= 640.0 {
                assert_eq!(shown.len(), 12, "T8: {name} at {width} px has room for all");
            }
        }
    }
}

/// The months a point-based axis writes, each as a count of months from the
/// year 0, read from `Mar` or from `Mar 25` (2025).
fn axis_months(s: &Scene) -> Vec<(String, usize)> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    texts(s, Part::AxisLabel)
        .into_iter()
        .filter_map(|t| {
            let (name, year) = t.split_once(' ').unwrap_or((t.as_str(), "0"));
            let m = MONTHS.iter().position(|m| *m == name)?;
            let y: usize = year.parse().ok()?;
            Some((t.clone(), y * 12 + m))
        })
        .collect()
}

/// Whether `months` (as [`axis_months`] counts them) step evenly by 1, 2, 3,
/// 6 or 12 months.
fn steps_evenly(months: &[(String, usize)]) -> bool {
    let steps: Vec<usize> = months.windows(2).map(|w| w[1].1 - w[0].1).collect();
    steps.windows(2).all(|w| w[0] == w[1])
        && steps.first().is_none_or(|s| [1, 2, 3, 6, 12].contains(s))
}

/// When the months a card names do not all fall on one even calendar step
/// that fits, the axis still steps evenly, on the first highlighted month,
/// and writes no named month off that step: Apr and Sep, five months apart,
/// share only a step of one month (T8).
#[test]
fn t8_two_highlighted_months_off_one_step_keep_the_axis_even() {
    let e = engine();
    let mut v = fixture("line");
    v["highlight"] = serde_json::json!(["Apr", "Sep"]);
    let parsed = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [320.0, 432.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let shown = axis_months(&e.scene(&parsed, &opts).unwrap());
        let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
        assert!(names.len() < 12, "T8: {width} px has no room for all 12");
        assert!(steps_evenly(&shown), "T8 at {width} px: uneven {names:?}");
        assert!(
            names.contains(&"Apr"),
            "T8 at {width} px leaves out Apr: {names:?}"
        );
    }
}

/// Months a title names that share an even step longer than the shortest
/// that fits are both written on that longer step: March and June, three
/// months apart, read Mar Jun Sep Dec under twelve month names and Mar 26
/// Jun 26 under six `YYYY-MM` periods, never Jan Mar May with June added
/// (T8).
#[test]
fn t8_two_title_months_on_one_step_are_both_written() {
    let e = engine();
    let title = "Weekly active teams dipped in March, then climbed from June";
    let mut names = fixture("line");
    names["title"] = title.into();
    let rows: Vec<serde_json::Value> = (1..=6)
        .map(|m| serde_json::json!({"m": format!("2026-{m:02}"), "v": 100 + m}))
        .collect();
    let mut periods = intent("line", &serde_json::json!({"x": "m", "y": "v"}), &rows);
    periods["title"] = title.into();
    for (v, want) in [
        (names, vec!["Mar", "Jun", "Sep", "Dec"]),
        (periods, vec!["Mar 26", "Jun 26"]),
    ] {
        let parsed = tiles_intent::parse(&v.to_string()).unwrap();
        let opts = Options {
            width: 432.0,
            ..Options::default()
        };
        let shown = axis_months(&e.scene(&parsed, &opts).unwrap());
        let shown: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(shown, want, "T8");
    }
}

/// Two years of `YYYY-MM` periods whose title names March and June, which
/// share no step of six months or more, keep at most four ticks on an even
/// step through March: Mar 25, Sep 25, Mar 26, Sep 26 (T8).
#[test]
fn t8_named_months_never_crowd_or_unbalance_a_two_year_axis() {
    let rows: Vec<serde_json::Value> = (0..24)
        .map(|i| serde_json::json!({"m": format!("{}-{:02}", 2025 + i / 12, i % 12 + 1), "v": 100 + i}))
        .collect();
    let mut v = intent("line", &serde_json::json!({"x": "m", "y": "v"}), &rows);
    v["title"] = "Signups dipped each March and peaked each June".into();
    let shown = axis_months(&scene_of(&v).unwrap());
    let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(names, ["Mar 25", "Sep 25", "Mar 26", "Sep 26"], "T8");
}

/// A title whose first word is the common word "May" or "March", as in "May
/// we keep the gains from June", names no month by it, as for the title's
/// highlight (K1): the axis keeps June, the month the title does name, on
/// an even step (T8).
#[test]
fn t8_a_title_opening_with_may_as_a_verb_keeps_the_month_it_names() {
    let e = engine();
    for (title, named) in [
        ("May we keep the gains from June", "Jun"),
        ("March forward from the July launch", "Jul"),
    ] {
        let mut v = fixture("line");
        v["title"] = title.into();
        let parsed = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [320.0, 432.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let shown = axis_months(&e.scene(&parsed, &opts).unwrap());
            let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
            assert!(
                steps_evenly(&shown),
                "T8: {title:?} at {width} px: uneven {names:?}"
            );
            assert!(
                names.contains(&named),
                "T8: {title:?} at {width} px leaves out {named}: {names:?}"
            );
        }
    }
}

/// A lowercase "may" in a title is the common word, not May, so it does not
/// pull the axis off the month the title does name: "Teams may grow after
/// the August launch" keeps August on an even step without May (T8).
#[test]
fn t8_a_lowercase_may_in_a_title_names_no_month() {
    let mut v = fixture("line");
    v["title"] = "Teams may grow after the August launch".into();
    let parsed = tiles_intent::parse(&v.to_string()).unwrap();
    let opts = Options {
        width: 432.0,
        ..Options::default()
    };
    let shown = axis_months(&engine().scene(&parsed, &opts).unwrap());
    let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
    assert!(steps_evenly(&shown), "T8: uneven {names:?}");
    assert!(names.contains(&"Aug"), "T8 leaves out Aug: {names:?}");
    assert!(
        !names.contains(&"May"),
        "T8 reads \"may\" as May: {names:?}"
    );
}

/// A highlighted month comes before a month the title names when both do
/// not fit on one step: Apr highlighted under a title naming May keeps Apr
/// (T8).
#[test]
fn t8_a_highlighted_month_comes_before_a_title_month() {
    let mut v = fixture("line");
    v["title"] = "Teams dipped just before the May launch".into();
    v["highlight"] = serde_json::json!(["Apr"]);
    let parsed = tiles_intent::parse(&v.to_string()).unwrap();
    let opts = Options {
        width: 432.0,
        ..Options::default()
    };
    let shown = axis_months(&engine().scene(&parsed, &opts).unwrap());
    let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
    assert!(names.len() < 12, "T8: 432 px has no room for all 12");
    assert!(steps_evenly(&shown), "T8: uneven {names:?}");
    assert!(names.contains(&"Apr"), "T8 leaves out Apr: {names:?}");
}

/// When no step of a year or less keeps `YYYY-MM` periods to four ticks, as
/// over six years, the axis writes one month a year, and that month is the
/// named one: July for a highlighted July, not January (T8).
#[test]
fn t8_a_long_axis_writes_the_named_month_once_a_year() {
    let rows: Vec<serde_json::Value> = (0..72)
        .map(|i| serde_json::json!({"m": format!("{}-{:02}", 2020 + i / 12, i % 12 + 1), "v": 100 + i}))
        .collect();
    let mut v = intent("line", &serde_json::json!({"x": "m", "y": "v"}), &rows);
    v["highlight"] = serde_json::json!(["2022-07"]);
    let shown = axis_months(&scene_of(&v).unwrap());
    let names: Vec<&str> = shown.iter().map(|(t, _)| t.as_str()).collect();
    assert!(names.len() >= 2, "T8: {names:?}");
    assert!(
        names.iter().all(|t| t.starts_with("Jul ")),
        "T8 writes a month other than Jul: {names:?}"
    );
}

#[test]
fn negative_ranked_values_stay_on_the_card() {
    let e = engine();
    for values in [[-50, -120, -300], [-900, -500, 20]] {
        let rows: Vec<serde_json::Value> = values
            .iter()
            .enumerate()
            .map(|(i, v)| serde_json::json!({"k": format!("Row {i}"), "v": v}))
            .collect();
        for form in ["bar", "lollipop"] {
            let v = intent(form, &serde_json::json!({"x": "k", "y": "v"}), &rows);
            let s = scene_of(&v).unwrap();
            for t in s.part(Part::Value) {
                let b = text_box(&e, t);
                assert!(
                    b.right <= s.card.right,
                    "{form} {values:?}: {:?} ends at {} past the card's {}",
                    t.text(),
                    b.right,
                    s.card.right
                );
            }
        }
    }
}

#[test]
fn m7_a_long_run_of_columns_gets_an_axis_and_writes_only_named_values() {
    let s = scene_of(&gallery("column-highlight")).unwrap();
    assert!(s.y_axis, "M7: twelve columns get a y axis");
    let values = texts(&s, Part::Value);
    assert_eq!(
        values,
        ["3,420", "Checkout bug, 4 to 9 Nov"],
        "M7: only the named value, and the note"
    );
    let s = scene("column");
    assert!(!s.y_axis, "M7: six columns carry their values instead");
    assert_eq!(texts(&s, Part::Value).len(), 6, "M7");
}

/// A column card of `n` dollar values near `base`, named as `named` says,
/// with a wide target where `target` holds.
fn currency_columns(n: usize, base: i64, named: &[usize], target: bool) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = (0..n)
        .map(|i| {
            let i64_of = i64::try_from(i).unwrap();
            serde_json::json!({"month": format!("M{}", i + 1), "revenue": base + 7_919 * i64_of * (i64_of % 3)})
        })
        .collect();
    let mut v = serde_json::json!({
        "v": 1, "form": "column", "title": "Monthly revenue", "unit": "usd",
        "claim": {"kind": "change", "tone": "neutral"},
        "fields": {"x": "month", "y": "revenue"}, "data": {"rows": rows}
    });
    if !named.is_empty() {
        let labels: Vec<String> = named.iter().map(|i| format!("M{}", i + 1)).collect();
        v["highlight"] = labels.into();
        v["title"] = format!(
            "Revenue peaked in {}",
            named
                .iter()
                .map(|i| format!("M{}", i + 1))
                .collect::<Vec<_>>()
                .join(" and ")
        )
        .into();
    }
    if target {
        v["target"] = serde_json::json!({"value": 987_654.32, "label": "Plan"});
    }
    v
}

/// No value box meets another value's box, an axis tick label or another
/// column's bar; none reaches over another column, axis or not; and a card
/// that leaves a value out has an axis to read it from (M1, M7).
fn assert_values_clear(e: &Engine, s: &Scene, n: usize, what: &str) {
    let values: Vec<skia_safe::Rect> = s.part(Part::Value).map(|t| text_box(e, t)).collect();
    let ticks: Vec<skia_safe::Rect> = s.part(Part::AxisLabel).map(|t| text_box(e, t)).collect();
    let bars: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
    for (i, a) in values.iter().enumerate() {
        for b in &values[i + 1..] {
            assert!(!overlaps(a, b), "{what}: values {a:?} and {b:?} meet");
        }
        for t in &ticks {
            assert!(
                !overlaps(a, t),
                "{what}: value {a:?} meets the tick label {t:?}"
            );
        }
        // A value is centred on its own column; any other it meets covers it.
        let mid = f32::midpoint(a.left, a.right);
        for bar in bars.iter().filter(|b| !(b.left <= mid && mid <= b.right)) {
            assert!(
                !overlaps(a, bar),
                "{what}: value {a:?} meets the column {bar:?}"
            );
        }
        let over = bars
            .iter()
            .filter(|bar| bar.left < a.right && a.left < bar.right)
            .count();
        assert!(
            over <= 1,
            "{what}: value {a:?} reaches over the next column"
        );
    }
    if values.len() < n {
        assert!(
            s.y_axis,
            "{what}: {} of {n} values and no axis",
            values.len()
        );
    }
}

#[test]
fn m7_column_values_wider_than_their_columns_never_run_into_the_next() {
    // Six to eight columns of six-figure dollar values on the narrowest
    // card: every value centred on its column ran into its neighbours.
    let e = engine();
    let at = |v: &serde_json::Value, width: f32| {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        e.scene(
            &intent,
            &Options {
                width,
                ..Options::default()
            },
        )
        .unwrap()
    };
    for n in 6..=8 {
        for target in [false, true] {
            let v = currency_columns(n, 412_345, &[], target);
            let what = format!("{n} columns, target {target}");
            let s = at(&v, tiles_engine::MIN_WIDTH);
            assert_values_clear(&e, &s, n, &format!("{what} at 280 px"));
            assert!(
                s.y_axis,
                "{what} at 280 px: the values are read from an axis"
            );
            // A wide card still writes every value and draws no axis.
            let s = at(&v, 640.0);
            assert!(!s.y_axis, "{what} at 640 px: no axis");
            assert_eq!(
                s.part(Part::Value).count(),
                n,
                "{what} at 640 px: every value"
            );
        }
    }
    // Over every width a column card is drawn at, with nothing, one or
    // several neighbouring columns named, a dip among them, no value meets
    // another value or another column.
    let mut width = tiles_engine::MIN_WIDTH;
    while width <= 720.0 {
        for n in 2..=10 {
            for named in [&[][..], &[1], &[3], &[0, 1], &[0, 1, 2], &[2, 3, 4]] {
                if named.iter().any(|&i| i >= n) {
                    continue;
                }
                for (base, target) in [
                    (412_345, false),
                    (412_345, true),
                    (41_234, false),
                    (412, false),
                ] {
                    let v = currency_columns(n, base, named, target);
                    let s = at(&v, width);
                    let what = format!(
                        "{n} columns of {base} at {width} px, named {named:?}, target {target}"
                    );
                    assert_values_clear(&e, &s, n, &what);
                }
            }
        }
        width += 8.0;
    }
    // Three columns low, high, low, all or only the high one named: the
    // middle value clears both, the third, clear of the middle one, still
    // meets the first, and the high one beside the axis meets its top tick
    // label.
    for n in 3..=10 {
        for named in [&[1][..], &[0, 1, 2]] {
            for target in [false, true] {
                let mut v = currency_columns(n, 412_345, named, target);
                for (i, revenue) in [420_000, 560_000, 430_000].into_iter().enumerate() {
                    v["data"]["rows"][i]["revenue"] = revenue.into();
                }
                let mut width = tiles_engine::MIN_WIDTH;
                while width <= 320.0 {
                    let s = at(&v, width);
                    let what = format!(
                        "{n} columns low, high, low at {width} px, named {named:?}, target {target}"
                    );
                    assert_values_clear(&e, &s, n, &what);
                    width += 8.0;
                }
            }
        }
    }
}

/// Checks one layout of `column-target.json` (`n` columns) as the test
/// below argues, and returns the target's text.
fn column_target_clear(e: &Engine, s: &Scene, n: usize, what: &str) -> String {
    assert_values_clear(e, s, n, what);
    let values: Vec<skia_safe::Rect> = s.part(Part::Value).map(|t| text_box(e, t)).collect();
    for (i, a) in values.iter().enumerate() {
        for b in &values[i + 1..] {
            let apart = (b.left - a.right).max(a.left - b.right);
            let one_line = a.top < b.bottom && b.top < a.bottom;
            assert!(
                !one_line || apart >= 2.0,
                "{what}: values {a:?} and {b:?} are {apart} px apart"
            );
        }
    }
    for rule in s.part(Part::Guide) {
        let Shape::Dashed { points, .. } = &rule.shape else {
            continue;
        };
        let (x0, y) = points[0];
        let x1 = points[points.len() - 1].0;
        for v in &values {
            assert!(
                !(v.top <= y && y <= v.bottom && x0 < v.right && v.left < x1),
                "{what}: the target's rule from {x0} to {x1} at {y} crosses the value {v:?}"
            );
        }
    }
    let texts: Vec<&Item> = s.items.iter().filter(|i| i.text().is_some()).collect();
    let target: Vec<&Item> = s.part(Part::Legend).collect();
    assert_eq!(target.len(), 1, "{what}: one target text");
    let name = target[0].text().unwrap();
    let cut = name
        .strip_suffix("… 95%")
        .is_some_and(|l| !l.is_empty() && "Target".starts_with(l));
    assert!(
        name == "Target 95%" || name == "95%" || cut,
        "{what}: the target reads {name:?}"
    );
    let tb = text_box(e, target[0]);
    for t in texts.iter().filter(|t| !std::ptr::eq(**t, target[0])) {
        assert!(
            !overlaps(&tb, &text_box(e, t)),
            "{what}: the target's {name:?} meets {:?}",
            t.text()
        );
    }
    name.to_string()
}

/// The column card with a target (`column-target.json`), laid out at 300
/// and 360 px wide, at its own height and at every shorter height it is
/// asked for: no value meets another value, a tick label or another column,
/// and two values on one line keep at least 2 px apart; the target's rule
/// crosses no value; and the target's text meets no other text and is
/// `Target 95%` whole, its label cut with the value whole, or the value
/// alone, as ADR-165 orders it, whole where the card is wide; and from
/// 360 px the two days the title names keep their values (M7, M26).
#[test]
fn m7_a_narrow_column_card_with_a_target_keeps_its_values_apart_at_every_height() {
    let e = engine();
    let mut intent = tiles_intent::parse(&fixture("column-target").to_string()).unwrap();
    e.mend(&mut intent);
    let n = intent.table.rows.len();
    let check = |s: &Scene, what: &str| column_target_clear(&e, s, n, what);
    for width in [300.0, 360.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let own = e.scene(&intent, &opts).unwrap();
        check(&own, &format!("column-target at {width} px, own height"));
        let mut h = 200.0;
        while h < own.height {
            let s = e
                .scene_aligned(
                    &intent,
                    &opts,
                    Align {
                        height: Some(h),
                        ..Align::default()
                    },
                )
                .unwrap();
            check(&s, &format!("column-target at {width} px, {h} px asked"));
            h += 1.0;
        }
    }
    // At its own height over every width from the narrowest card, and the
    // days the title names keep their values wherever two figures fit.
    let mut width = tiles_engine::MIN_WIDTH;
    while width <= 440.0 {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        check(&s, &format!("column-target at {width} px"));
        if width >= 360.0 {
            for (day, full, two) in [(3, "91.3%", "91%"), (4, "93.6%", "94%")] {
                let shown = value_over(&e, &s, day);
                assert!(
                    shown.as_deref().is_some_and(|t| t == full || t == two),
                    "column-target at {width} px: day {day} reads {shown:?}, not {full} or {two}"
                );
            }
        }
        width += 4.0;
    }
    // Where the card is wide, the target's name is whole and every value is
    // written.
    let opts = Options {
        width: 440.0,
        ..Options::default()
    };
    let s = e.scene(&intent, &opts).unwrap();
    assert_eq!(check(&s, "column-target at 440 px"), "Target 95%");
    assert_eq!(s.part(Part::Value).count(), n, "column-target at 440 px");
}

/// A value written exactly is never held back for reading like the target:
/// whole percentages under a 95.2% target on a card wide enough for every
/// value, so no axis, write all four, the second as 95% (M7).
#[test]
fn m7_a_column_value_equal_to_its_target_rounded_is_still_written() {
    let e = engine();
    let rows: Vec<serde_json::Value> = [("Q1", 92), ("Q2", 95), ("Q3", 97), ("Q4", 98)]
        .iter()
        .map(|(q, v)| serde_json::json!({"quarter": q, "on_time": v}))
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "column", "title": "On-time delivery by quarter",
        "unit": "percent", "claim": {"kind": "target", "tone": "neutral"},
        "fields": {"x": "quarter", "y": "on_time"}, "data": {"rows": rows},
        "target": {"value": 95.2, "label": "Target"}
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [360.0, 440.0, 640.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        assert!(!s.y_axis, "at {width} px: no axis");
        assert_eq!(s.part(Part::Value).count(), 4, "at {width} px: every value");
        assert_eq!(
            value_over(&e, &s, 1).as_deref(),
            Some("95%"),
            "at {width} px: the 95% quarter"
        );
    }
}

/// Over every whole pixel of width where a handful of columns is narrow,
/// columns of one height, so their values share a line, in several units
/// and sizes: a card that draws no axis writes every value, at least 2 px
/// apart, so none is left out with nothing to read it from (M7).
#[test]
fn m7_a_column_card_with_no_axis_leaves_no_value_out_at_any_width() {
    let e = engine();
    let mut width = tiles_engine::MIN_WIDTH;
    while width <= 480.0 {
        for n in 2..=8 {
            for (value, unit) in [
                (4.0, "usd"),
                (41.0, "usd"),
                (412.0, "usd"),
                (4_123.0, "usd"),
                (97.2, "percent"),
                (97.0, "percent"),
                (7.0, "s"),
                (72.0, "s"),
                (725.0, "ms"),
            ] {
                for target in [false, true] {
                    let rows: Vec<serde_json::Value> = (0..n)
                        .map(|i| serde_json::json!({"month": format!("M{}", i + 1), "y": value}))
                        .collect();
                    let mut v = serde_json::json!({
                        "v": 1, "form": "column", "title": "Monthly totals", "unit": unit,
                        "claim": {"kind": "change", "tone": "neutral"},
                        "fields": {"x": "month", "y": "y"}, "data": {"rows": rows}
                    });
                    if target {
                        v["target"] = serde_json::json!({"value": value * 1.2, "label": "Plan"});
                    }
                    let intent = tiles_intent::parse(&v.to_string()).unwrap();
                    let s = e
                        .scene(
                            &intent,
                            &Options {
                                width,
                                ..Options::default()
                            },
                        )
                        .unwrap();
                    let what =
                        format!("{n} columns of {value} {unit} at {width} px, target {target}");
                    assert_values_clear(&e, &s, n, &what);
                    if s.y_axis {
                        continue;
                    }
                    let values: Vec<skia_safe::Rect> =
                        s.part(Part::Value).map(|t| text_box(&e, t)).collect();
                    for (i, a) in values.iter().enumerate() {
                        for b in &values[i + 1..] {
                            let apart = (b.left - a.right).max(a.left - b.right);
                            assert!(
                                apart >= 2.0 - 0.01,
                                "{what}: values {a:?} and {b:?} are {apart} px apart"
                            );
                        }
                    }
                }
            }
        }
        width += 1.0;
    }
}

/// Six months of dollar `values`, the months `named` named by `title`, with
/// the wide target where `target` holds.
fn named_months(values: [i64; 6], named: &[&str], title: &str, target: bool) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
        .iter()
        .zip(values)
        .map(|(m, r)| serde_json::json!({"month": m, "revenue": r}))
        .collect();
    let mut v = serde_json::json!({
        "v": 1, "form": "column", "title": title, "unit": "usd",
        "claim": {"kind": "change", "tone": "neutral"},
        "fields": {"x": "month", "y": "revenue"}, "data": {"rows": rows},
        "highlight": named
    });
    if target {
        v["target"] = serde_json::json!({"value": 987_654.32, "label": "Plan"});
    }
    v
}

/// The value written over column `i`, if any.
fn value_over(e: &Engine, s: &Scene, i: usize) -> Option<String> {
    let bar = rect(s.marks().nth(i).unwrap());
    s.part(Part::Value)
        .find(|t| {
            let b = text_box(e, t);
            let mid = f32::midpoint(b.left, b.right);
            bar.left <= mid && mid <= bar.right
        })
        .and_then(|t| t.text().map(String::from))
}

/// A named column, its value in full and in the shorter form, and whether
/// the shorter one must be written.
type NamedValue<'a> = (usize, &'a str, &'a str, bool);

#[test]
fn m7_a_named_value_wider_than_its_column_takes_the_shorter_form_or_is_left_out() {
    // Seen live at 280 px: a named value centred on its column with no width
    // check ran under the next columns' bars. Each case gives a named month,
    // its value in full and in the shorter form (three significant figures
    // and a thousands suffix, as a headline writes it), and whether the
    // shorter one must be written.
    let e = engine();
    let cases: [(serde_json::Value, &[NamedValue]); 2] = [
        (
            named_months(
                [452_000, 467_890, 478_123, 412_345, 485_000, 491_535],
                &["Apr"],
                "Revenue dipped in Apr",
                false,
            ),
            &[(3, "$412,345", "$412K", true)],
        ),
        (
            named_months(
                [420_000, 560_000, 430_000, 412_345, 444_021, 491_535],
                &["Jan", "Feb", "Mar"],
                "Revenue peaked in Feb",
                true,
            ),
            &[
                (0, "$420,000", "$420K", false),
                (1, "$560,000", "$560K", true),
                (2, "$430,000", "$430K", false),
            ],
        ),
    ];
    // At 280 px neither form fits a named column, so the cases are also drawn
    // wider, where the shorter form fits and then the full one does.
    let mut shortened = 0;
    for (v, named) in cases {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [tiles_engine::MIN_WIDTH, 360.0, 440.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let what = format!("{} at {width} px", v["title"]);
            assert_values_clear(&e, &s, 6, &what);
            let t = &e.tokens().text;
            let vs = tiles_engine::text::Style::new(t.value_size, t.value_weight).tabular();
            for &(i, full, short, written) in named {
                let room = rect(s.marks().nth(i).unwrap()).width() + 2.0;
                let got = value_over(&e, &s, i);
                let want = if e.text_width(full, vs) <= room {
                    full
                } else if e.text_width(short, vs) <= room {
                    short
                } else {
                    assert_eq!(got, None, "{what}: column {i} fits neither form");
                    continue;
                };
                if let Some(got) = &got {
                    assert_eq!(got, want, "{what}: column {i}'s value");
                }
                assert!(
                    !written || got.is_some(),
                    "{what}: column {i} writes {want}"
                );
                if got.as_deref() == Some(short) {
                    shortened += 1;
                }
            }
        }
    }
    assert!(shortened > 0, "no named value took the shorter form");
}

#[test]
fn m4_m8_a_named_slope_line_leads_by_weight_as_a_named_multi_line_does() {
    let marks = engine().tokens().marks.clone();
    let s = scene("slope");
    let (mut lines, mut dots) = (0, 0);
    for m in s.marks() {
        match m.shape {
            Shape::Line { width, .. } => {
                lines += 1;
                let want = if m.highlighted {
                    marks.line_width_named
                } else {
                    marks.line_width_rest
                };
                assert!((width - want).abs() < 1e-6, "M4 slope: line width {width}");
            }
            Shape::Circle { r, .. } => {
                dots += 1;
                let want = if m.highlighted {
                    marks.point_radius_highlight
                } else {
                    marks.point_radius
                };
                assert!((r - want).abs() < 1e-6, "M4 slope: end dot radius {r}");
            }
            _ => {}
        }
    }
    assert!(
        lines > 1 && dots == 2 * lines,
        "M4 slope: {lines} lines, {dots} dots"
    );
    let values: Vec<&Item> = s.part(Part::Value).collect();
    assert!(
        values.iter().any(|v| v.emphasis == Emphasis::Accent),
        "M8 slope: the named line's labels"
    );
    for v in values {
        let Shape::Text { style, .. } = &v.shape else {
            panic!()
        };
        if v.emphasis == Emphasis::Accent {
            assert_eq!(style.weight, 600, "M8 slope: {:?} at weight 600", v.text());
        } else {
            assert_eq!(v.emphasis, Emphasis::Muted, "M8 slope: the rest are muted");
        }
    }
    // With nothing named, every line and dot keeps one size.
    let s = without_highlight("slope");
    for m in s.marks() {
        match m.shape {
            Shape::Line { width, .. } => assert!((width - marks.line_width).abs() < 1e-6),
            Shape::Circle { r, .. } => assert!((r - 60f32.sqrt() / 2.0).abs() < 1e-6),
            _ => {}
        }
    }
}

/// Each line's name sits 5 px past its line's end, at every width, with no
/// gap that the gridlines run through (M8); a name moved off its line's end
/// stands 7 px further, at the end of its leader (ADR-257).
#[test]
fn m8_each_name_sits_five_px_past_its_lines_end() {
    let e = engine();
    for v in [fixture("multi-line"), gallery("multi-line")] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [432.0, 640.0, 856.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let end = s
                .marks()
                .filter_map(|m| match &m.shape {
                    Shape::Line { points, .. } => points.last().map(|p| p.0),
                    _ => None,
                })
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(end.is_finite(), "{}: lines are drawn", v["title"]);
            let names: Vec<&Item> = s.part(Part::Legend).collect();
            assert!(!names.is_empty(), "{}: lines are named", v["title"]);
            let leader_ends: Vec<f32> = s
                .part(Part::Guide)
                .filter_map(|g| match &g.shape {
                    Shape::Line { points, .. } => points.last().map(|p| p.0),
                    _ => None,
                })
                .collect();
            for n in names {
                let Shape::Text { x, .. } = n.shape else {
                    panic!("{:?} is text", n.text())
                };
                let led = leader_ends.iter().any(|l| (x - 2.0 - l).abs() < 0.5);
                let past = if led { 12.0 } else { 5.0 };
                assert!(
                    (x - end - past).abs() < 0.5,
                    "M8 at {width}: {:?} starts {} px past the lines' end, not {past}",
                    n.text(),
                    x - end
                );
            }
            assert!(
                s.plot.right <= end + 0.5,
                "M8 at {width}: the plot runs {} px past the lines' end",
                s.plot.right - end
            );
        }
    }
}

/// A one-period multi-line named at its lines' end keeps its lone point at
/// the plot's centre, as every one-period line does, rather than pinned to
/// the plot's right edge.
#[test]
fn m8_a_one_period_multi_line_keeps_its_point_centred() {
    let e = engine();
    let intent = tiles_intent::parse(&worst_case("multi-line-one-row").to_string()).unwrap();
    for width in [432.0, 640.0, 856.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        assert!(
            s.part(Part::Legend).next().is_some(),
            "at {width}: the line is named at its end"
        );
        let xs: Vec<f32> = s
            .marks()
            .filter_map(|m| match &m.shape {
                Shape::Line { points, .. } => Some(points.iter().map(|p| p.0).collect::<Vec<_>>()),
                Shape::Circle { cx, .. } => Some(vec![*cx]),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!xs.is_empty(), "at {width}: the period is drawn");
        let mid = f32::midpoint(s.plot.left, s.plot.right);
        for x in xs {
            assert!(
                (x - mid).abs() < 0.5,
                "at {width}: the one period sits at {x}, not the plot's centre {mid}"
            );
        }
    }
}

/// A step multi-line named at its lines' ends still holds each series'
/// last period level to the plot's end (ADR-165), rather than ending on a
/// bare riser where the names start (M8).
#[test]
fn m8_a_step_multi_line_named_at_its_ends_holds_its_last_period() {
    let e = engine();
    let mut v = fixture("multi-line-target");
    v["step"] = true.into();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [432.0, 640.0, 856.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        assert!(
            s.part(Part::Legend).next().is_some(),
            "at {width}: the lines are named at their ends"
        );
        let lines: Vec<Vec<(f32, f32)>> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Line { .. }))
            .map(polyline)
            .collect();
        assert_eq!(lines.len(), 3, "at {width}: one line per service");
        for pts in lines {
            let [.., corner, end] = pts[..] else {
                panic!("at {width}: a step line has corners: {pts:?}")
            };
            assert!(
                (corner.1 - end.1).abs() < 0.01 && end.0 - corner.0 > 1.0,
                "ADR-165 at {width}: the last period is held level, not {corner:?} to {end:?}"
            );
            assert!(
                (end.0 - s.plot.right).abs() < 0.5,
                "ADR-165 at {width}: the hold runs to the plot's end, not {end:?}"
            );
        }
    }
}

#[test]
fn m8_several_lines_are_named_at_their_ends_without_a_legend() {
    let e = engine();
    let s = scene_of(&gallery("multi-line")).unwrap();
    assert_eq!(
        s.part(Part::Legend)
            .filter(|i| matches!(i.shape, Shape::Circle { .. }))
            .count(),
        0,
        "M8: no legend swatches"
    );
    let names: Vec<&Item> = s.part(Part::Legend).collect();
    assert_eq!(names.len(), 5, "M8: one name per line");
    let accent = e.tokens().palette(s.theme).accent;
    for n in &names {
        let b = text_box(&e, n);
        assert!(
            b.left >= s.plot.right,
            "M8: {:?} sits right of the lines",
            n.text()
        );
        assert!(
            b.right <= s.card.right,
            "M8: {:?} stays on the card",
            n.text()
        );
        let Shape::Text { style, .. } = &n.shape else {
            panic!()
        };
        if n.text() == Some("Germany") {
            assert_eq!(
                (n.color, style.weight),
                (accent, 600),
                "M8: the named line's name"
            );
        } else {
            assert_eq!(n.emphasis, Emphasis::Muted, "M8: the rest are muted");
        }
    }
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            assert!(
                !overlaps(&text_box(&e, a), &text_box(&e, b)),
                "M8: names overlap"
            );
        }
    }
    // Too many names to fit down the plot: a legend instead.
    let rows: Vec<serde_json::Value> = (0..20)
        .flat_map(|i| {
            ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": format!("S{i}"), "v": i}))
        })
        .collect();
    let mut v = intent(
        "multi-line",
        &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
        &rows,
    );
    v["highlight"] = serde_json::json!(["S3"]);
    let s = scene_of(&v).unwrap();
    assert!(
        s.part(Part::Legend)
            .any(|i| matches!(i.shape, Shape::Circle { .. })),
        "M8: twenty names fall back to a legend"
    );
    // Lines that all end at the bottom keep their names down the plot.
    let rows: Vec<serde_json::Value> = ["A", "B", "C", "D"]
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            [("Q1", 100 - 10 * i), ("Q2", 0)]
                .map(|(q, v)| serde_json::json!({"q": q, "s": s, "v": v}))
        })
        .collect();
    let v = intent(
        "multi-line",
        &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
        &rows,
    );
    let s = scene_of(&v).unwrap();
    let names: Vec<&Item> = s.part(Part::Legend).collect();
    assert_eq!(names.len(), 4, "M8");
    for n in &names {
        let b = text_box(&e, n);
        assert!(
            b.center_y() <= s.plot.bottom + 1.0,
            "M8: {:?} sits below the plot at {}",
            n.text(),
            b.bottom
        );
    }
    for (i, a) in names.iter().enumerate() {
        for b in &names[i + 1..] {
            assert!(
                !overlaps(&text_box(&e, a), &text_box(&e, b)),
                "M8: names overlap"
            );
        }
    }
}

/// The line fixture run backwards and named at June, so the line's earlier,
/// higher stretch runs left of the named point.
fn falling_line() -> serde_json::Value {
    let mut v = fixture("line");
    let rows = v["data"]["rows"].as_array_mut().unwrap();
    let teams: Vec<serde_json::Value> = rows.iter().rev().map(|r| r["teams"].clone()).collect();
    for (row, t) in rows.iter_mut().zip(teams) {
        row["teams"] = t;
    }
    v["highlight"] = serde_json::json!(["Jun"]);
    v
}

/// The `n` consecutive texts that read as `note`.
fn note_lines<'a>(texts: &[&'a Item], note: &str, n: usize) -> Option<Vec<&'a Item>> {
    texts
        .windows(n)
        .find(|w| {
            w.iter()
                .filter_map(|i| i.text())
                .collect::<Vec<_>>()
                .join(" ")
                == note
        })
        .map(<[&Item]>::to_vec)
}

/// The column fixture named at a tall W2 among short columns, so a note has
/// room above its neighbours.
fn tall_column() -> serde_json::Value {
    let mut v = fixture("column");
    let rows = v["data"]["rows"].as_array_mut().unwrap();
    for (row, n) in rows.iter_mut().zip([140, 480, 120, 130, 110, 150]) {
        row["signups"] = n.into();
    }
    v["highlight"] = serde_json::json!(["W2"]);
    v
}

/// The card's height for the same intent with its note left out.
fn height_without_note(e: &Engine, v: &serde_json::Value, opts: &Options) -> f32 {
    let mut bare = v.clone();
    bare.as_object_mut().unwrap().remove("note");
    let intent = tiles_intent::parse(&bare.to_string()).unwrap();
    e.scene(&intent, opts).unwrap().height
}

/// Whether any drawn mark or guide line, such as a dot plot's track, passes
/// through the inside of `area`.
fn on_a_line(scene: &Scene, area: &skia_safe::Rect) -> bool {
    // A lollipop's average rule is crossed on the note's knockout, as a
    // gridline is.
    let rule = |i: &&Item| i.emphasis == Emphasis::Neutral(0);
    crosses(
        scene
            .marks()
            .chain(scene.part(Part::Guide).filter(|i| !rule(i))),
        area,
    )
}

/// Whether any line among `items` passes through the inside of `area`.
fn crosses<'a>(mut items: impl Iterator<Item = &'a Item>, area: &skia_safe::Rect) -> bool {
    items.any(|m| {
        let Shape::Line { points, .. } = &m.shape else {
            return false;
        };
        points.windows(2).any(|seg| {
            let ((x0, y0), (x1, y1)) = (seg[0], seg[1]);
            (0..=100_u8).any(|k| {
                let at = f32::from(k) / 100.0;
                let (x, y) = (x0 + (x1 - x0) * at, y0 + (y1 - y0) * at);
                area.left < x && x < area.right && area.top < y && y < area.bottom
            })
        })
    })
}

#[test]
#[allow(clippy::too_many_lines)] // One table of cases and one check per rule.
fn m9_a_note_sits_beside_its_mark_on_the_card_and_clear_of_other_text() {
    let e = engine();
    let wide = Options::default().width;
    // Each case and the lines its note takes, or 0 for a refusal.
    let mut cases = vec![
        (gallery("column-highlight"), wide, 1),
        (gallery("dumbbell"), wide, 1),
    ];
    for (form, lines) in [
        ("column", 1),
        ("bar", 2),
        ("lollipop", 1),
        ("area", 1),
        ("multi-line", 1),
    ] {
        let mut v = fixture(form);
        v["note"] = "After the launch".into();
        cases.push((v, wide, lines));
    }
    let mut dots = fixture("dot-plot");
    dots["note"] = "After the launch".into();
    for width in [280.0, 340.0, 400.0, wide] {
        cases.push((dots.clone(), width, 1));
    }
    let mut falling = falling_line();
    falling["note"] = "After the launch".into();
    cases.push((falling, wide, 1));
    // The longest note an intent may carry, from the narrowest card up: one
    // line where it fits, two where only two do, refused where neither does.
    let long = "Teams doubled once the shared workspace launched";
    assert_eq!(long.chars().count(), 48);
    let mut line = fixture("line");
    line["highlight"] = serde_json::json!(["Jun"]);
    for (mut v, lines) in [
        (line, [0, 0, 2, 1]),
        (fixture("column"), [0, 0, 0, 0]),
        (tall_column(), [0, 2, 2, 1]),
        (fixture("bar"), [0, 0, 0, 0]),
        (fixture("lollipop"), [0, 2, 1, 1]),
        (fixture("dot-plot"), [0, 2, 2, 1]),
        (fixture("dumbbell"), [0, 0, 1, 1]),
        (fixture("multi-line"), [0, 0, 2, 2]),
    ] {
        v["note"] = long.into();
        for (width, n) in [280.0, 340.0, 400.0, wide].into_iter().zip(lines) {
            cases.push((v.clone(), width, n));
        }
    }
    for (v, width, expected) in cases {
        let form = &v["form"];
        let note = v["note"].as_str().unwrap().to_string();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = match e.scene(&intent, &opts) {
            Ok(s) => s,
            Err(RenderError::Intent(err)) if expected == 0 => {
                assert_eq!(err.key, "note", "M9 {form} at {width}: {err}");
                assert!(
                    err.problem.contains(&format!("{width} px")) && err.fix.contains("shorten"),
                    "M9 {form} at {width}: the refusal names the width and the fix, {err}"
                );
                continue;
            }
            Err(err) => panic!("M9 {form} at {width}: {err}"),
        };
        assert_ne!(expected, 0, "M9 {form} at {width}: expected a refusal");
        assert!(
            (s.height - height_without_note(&e, &v, &opts)).abs() < 1e-3,
            "M9 {form} at {width}: a note never changes the card's height"
        );
        let texts: Vec<&Item> = s.items.iter().filter(|i| i.text().is_some()).collect();
        let lines = note_lines(&texts, &note, expected)
            .unwrap_or_else(|| panic!("M9 {form} at {width}: the note on {expected} line(s)"));
        let index = |i: &Item| s.items.iter().position(|o| std::ptr::eq(o, i)).unwrap();
        let knockouts: Vec<usize> = (0..s.items.len())
            .filter(|&k| s.items[k].part == Part::Knockout)
            .collect();
        assert_eq!(
            knockouts.len(),
            lines.len(),
            "M9 {form} at {width}: one knockout per note line"
        );
        for item in &lines {
            let b = text_box(&e, item);
            // The line's knockout: card colour, around its text, over every
            // gridline, guide and fill, under the note, and clear of every
            // mark and other text.
            let covers = |k: &&usize| {
                let Shape::Rect { rect, .. } = s.items[**k].shape else {
                    return false;
                };
                let need = b.with_outset((1.5, 1.5));
                rect.left <= need.left
                    && rect.top <= need.top
                    && rect.right >= need.right
                    && rect.bottom >= need.bottom
            };
            let &k = knockouts.iter().find(covers).unwrap_or_else(|| {
                panic!("M9 {form} at {width}: a knockout covers the note's text")
            });
            let knockout = &s.items[k];
            let patch = knockout.bounds();
            assert_eq!(
                (knockout.emphasis, knockout.color),
                (Emphasis::Card, e.tokens().palette(s.theme).card),
                "M9 {form} at {width}: the knockout takes the card's colour"
            );
            assert!(
                k < index(lines[0]),
                "M9 {form} at {width}: the knockouts sit under the note"
            );
            assert!(
                s.items[k..].iter().all(|i| {
                    !matches!(i.part, Part::Grid | Part::Guide)
                        && !matches!(i.shape, Shape::Area { .. })
                        || !overlaps(&i.bounds(), &patch)
                }),
                "M9 {form} at {width}: the knockout sits over every gridline, guide and fill"
            );
            for mark in s
                .marks()
                .filter(|m| matches!(m.shape, Shape::Rect { .. } | Shape::Circle { .. }))
            {
                assert!(
                    !overlaps(&patch, &mark.bounds()),
                    "M9 {form} at {width}: a mark touches the knockout"
                );
            }
            assert!(
                !crosses(s.marks(), &patch),
                "M9 {form} at {width}: a mark line crosses the knockout"
            );
            for other in texts
                .iter()
                .filter(|o| !lines.iter().any(|l| std::ptr::eq(*l, **o)))
            {
                assert!(
                    !overlaps(&patch, &text_box(&e, other)),
                    "M9 {form} at {width}: the knockout covers {:?}",
                    other.text()
                );
            }
            assert!(
                b.left >= s.card.left && b.right <= s.card.right && b.top >= s.card.top,
                "M9 {form} at {width}: the note stays on the card"
            );
            // A callout keeps a row value's distance from every mark and
            // line; a stand-in sits where its value would.
            let pad = if item.emphasis == Emphasis::Muted {
                e.tokens().marks.row_value_offset - 0.5
            } else {
                0.0
            };
            let clear = b.with_outset((pad, pad));
            for mark in s
                .marks()
                .filter(|m| matches!(m.shape, Shape::Rect { .. } | Shape::Circle { .. }))
            {
                assert!(
                    !overlaps(&clear, &mark.bounds()),
                    "M9 {form} at {width}: the note touches a mark"
                );
            }
            assert!(
                !on_a_line(&s, &clear),
                "M9 {form} at {width}: the note touches a line"
            );
            for other in texts
                .iter()
                .filter(|o| !lines.iter().any(|l| std::ptr::eq(*l, **o)))
            {
                assert!(
                    !overlaps(&b, &text_box(&e, other)),
                    "M9 {form} at {width}: the note overlaps {:?}",
                    other.text()
                );
            }
        }
    }
    let mut v = fixture("stacked-bar");
    v["note"] = "Card leads".into();
    let err = scene_of(&v).unwrap_err().to_string();
    assert!(
        err.starts_with("note: form stacked-bar does not draw a note"),
        "{err}"
    );
}

/// One intent per form that draws a note, each naming a mark.
fn note_forms() -> Vec<serde_json::Value> {
    let mut line = fixture("line");
    line["highlight"] = serde_json::json!(["Jun"]);
    vec![
        fixture("column"),
        tall_column(),
        fixture("bar"),
        fixture("lollipop"),
        fixture("dot-plot"),
        line,
        fixture("area"),
        fixture("multi-line"),
        fixture("dumbbell"),
        gallery("column-highlight"),
        gallery("dumbbell"),
    ]
}

/// Whether `note` stands where a dumbbell's named row writes its second
/// value: 9 px from that dot's centre, within its row. The 9 px is the
/// layout's own gallery offset, the same in every theme; no token sets it.
fn beside_second_dot(s: &Scene, note: &Item) -> bool {
    let Some((cx, cy)) = s
        .marks()
        .filter(|m| m.highlighted)
        .nth(1)
        .and_then(|m| match m.shape {
            Shape::Circle { cx, cy, .. } => Some((cx, cy)),
            _ => None,
        })
    else {
        return false;
    };
    let Shape::Text { x, y, .. } = &note.shape else {
        return false;
    };
    // Half the step to the nearest other row.
    let half = s
        .marks()
        .filter_map(|m| match m.shape {
            Shape::Circle { cy: other, .. } if (other - cy).abs() > 0.5 => Some((other - cy).abs()),
            _ => None,
        })
        .fold(f32::MAX, f32::min)
        / 2.0;
    ((x - cx).abs() - 9.0).abs() < 0.01 && (y - cy).abs() < half
}

/// The largest horizontal or vertical gap between two boxes, 0 if they touch.
fn gap_between(a: &skia_safe::Rect, b: &skia_safe::Rect) -> f32 {
    let dx = (a.left - b.right).max(b.left - a.right).max(0.0);
    let dy = (a.top - b.bottom).max(b.top - a.bottom).max(0.0);
    dx.max(dy)
}

#[test]
fn m9_a_free_note_is_a_muted_label_and_only_a_stand_in_takes_value_type() {
    let e = engine();
    let t = &e.tokens().text;
    let (mut free, mut stand_ins) = (0, 0);
    for bare in note_forms() {
        let form = bare["form"].clone();
        for width in [280.0, 340.0, 400.0, 640.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let scene = |v: &serde_json::Value| {
                e.scene(&tiles_intent::parse(&v.to_string()).unwrap(), &opts)
            };
            let values = |s: &Scene| s.part(Part::Value).count();
            let mut plain = bare.clone();
            plain.as_object_mut().unwrap().remove("note");
            let without = values(&scene(&plain).unwrap());
            let notes = [
                bare["note"].as_str().unwrap_or("After the launch"),
                "Teams doubled once the shared workspace launched",
            ];
            for note in notes {
                let mut v = bare.clone();
                v["note"] = note.into();
                let Ok(s) = scene(&v) else { continue };
                let texts: Vec<&Item> = s.items.iter().filter(|i| i.text().is_some()).collect();
                let lines = note_lines(&texts, note, 1)
                    .or_else(|| note_lines(&texts, note, 2))
                    .unwrap_or_else(|| panic!("M9 {form} at {width}: {note:?} is drawn"));
                // A stand-in takes a value's place, so the card has no more
                // values; a dumbbell writes none, so its stand-in is the one
                // set beside the named row's second dot.
                let stand_in = values(&s) - lines.len() < without
                    || (form == "dumbbell" && beside_second_dot(&s, lines[0]));
                for item in lines {
                    let Shape::Text { style, .. } = &item.shape else {
                        panic!()
                    };
                    if stand_in {
                        stand_ins += 1;
                        assert_eq!(
                            (item.emphasis, style.size, style.weight),
                            (Emphasis::Ink, t.value_size, t.value_weight),
                            "M9 {form} at {width}: a stand-in is set as the value"
                        );
                    } else {
                        free += 1;
                        assert_eq!(
                            (item.emphasis, style.size, style.weight),
                            (Emphasis::Muted, t.label_size, t.label_weight),
                            "M9 {form} at {width}: {note:?} is a muted label"
                        );
                    }
                }
            }
        }
    }
    assert!(
        stand_ins > 0 && free > 0,
        "M9: {stand_ins} stand-ins, {free} callouts"
    );
}

#[test]
fn m9_a_dot_plot_note_sits_by_its_dot() {
    let e = engine();
    let pad = e.tokens().marks.label_padding;
    let mut v = fixture("dot-plot");
    v["note"] = "After the launch".into();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [280.0, 340.0, 400.0, 640.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let dot = s
            .marks()
            .find(|m| m.highlighted && matches!(m.shape, Shape::Circle { .. }))
            .expect("the named dot")
            .bounds();
        // The dot with the value written beside it.
        let mut named = dot;
        for value in s.part(Part::Value) {
            let b = text_box(&e, value);
            if value.text() != Some("After the launch") && b.top < dot.bottom && dot.top < b.bottom
            {
                named.join(b);
            }
        }
        let note = s
            .items
            .iter()
            .find(|i| i.text() == Some("After the launch"))
            .expect("the note");
        let gap = gap_between(&text_box(&e, note), &named);
        assert!(
            gap <= 3.0 * pad,
            "M9 dot-plot at {width}: the note is {gap} px from its dot and value"
        );
    }
}

#[test]
fn m9_a_note_never_moves_the_chart() {
    let e = engine();
    let forms = note_forms();
    let geometry = |s: &Scene| {
        let drawn: Vec<Shape> = s
            .items
            .iter()
            .filter(|i| matches!(i.part, Part::Mark | Part::Guide | Part::Grid | Part::Hit))
            .map(|i| i.shape.clone())
            .collect();
        (s.height, s.plot, drawn)
    };
    for bare in forms {
        let form = &bare["form"];
        let mut placed = 0;
        for width in [280.0, 340.0, 400.0, 640.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let scene = |v: &serde_json::Value| {
                e.scene(&tiles_intent::parse(&v.to_string()).unwrap(), &opts)
            };
            let without = geometry(&scene(&bare).unwrap());
            for note in [
                "After the launch",
                "Teams doubled once the shared workspace launched",
            ] {
                let mut v = bare.clone();
                v["note"] = note.into();
                let Ok(s) = scene(&v) else { continue };
                placed += 1;
                assert!(
                    geometry(&s) == without,
                    "M9 {form} at {width}: {note:?} moved the chart"
                );
            }
        }
        assert!(
            placed >= 2,
            "M9 {form}: a note places at two widths or more"
        );
    }
}

#[test]
fn m10_a_dumbbell_leads_with_the_row_its_title_names() {
    let s = scene_of(&gallery("dumbbell")).unwrap();
    let rows = texts(&s, Part::AxisLabel);
    assert_eq!(rows[0], "APAC", "M10: the named exception first, {rows:?}");
    assert_eq!(rows[1], "EMEA North", "M10: then the largest gap, {rows:?}");
}

/// `v` with `value` focused on the pane, as a click focuses it: the only
/// highlight, in the accent, the call's own kept as what leads (ADR-078).
fn focused(v: &serde_json::Value, value: &str) -> tiles_intent::Intent {
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    intent.lead = Some(tiles_intent::Lead {
        highlight: std::mem::replace(&mut intent.highlight, vec![value.to_string()]),
        tone: intent.claim.tone,
    });
    intent.claim.tone = tiles_intent::Tone::Good;
    intent
}

#[test]
fn m10_a_focus_leaves_the_row_the_call_names_first() {
    let e = engine();
    let opts = Options::default();
    let dumbbell = gallery("dumbbell");
    let before = scene_of(&dumbbell).unwrap();
    let rows = texts(&before, Part::AxisLabel);
    let x = dumbbell["fields"]["x"].as_str().unwrap();
    for row in dumbbell["data"]["rows"].as_array().unwrap() {
        let name = row[x].as_str().unwrap();
        let after = e.scene(&focused(&dumbbell, name), &opts).unwrap();
        assert_eq!(rows, texts(&after, Part::AxisLabel), "{name} focused");
        assert_eq!(
            hit_map(&before, 2.0),
            hit_map(&after, 2.0),
            "{name} focused"
        );
        // The focused row alone takes the accent, where it stands.
        let accent: Vec<bool> = after.marks().map(|m| m.highlighted).collect();
        assert_eq!(accent.iter().filter(|h| **h).count(), 2, "{name}'s dots");
        assert!(after.marks().all(|m| m.emphasis != Emphasis::Bad));
    }
    // No row named: the focus adds no exception of its own.
    let mut plain = dumbbell.clone();
    plain["highlight"] = serde_json::json!([]);
    plain.as_object_mut().unwrap().remove("note");
    let before = scene_of(&plain).unwrap();
    let last = texts(&before, Part::AxisLabel);
    for row in plain["data"]["rows"].as_array().unwrap() {
        let name = row[x].as_str().unwrap();
        let after = e.scene(&focused(&plain, name), &opts).unwrap();
        assert_eq!(last, texts(&after, Part::AxisLabel), "{name} focused");
    }
}

/// The lines of `s`'s note, with where and how each is set.
fn note_shapes(s: &Scene) -> Vec<Shape> {
    let lines = s.part(Part::Knockout).count();
    s.items
        .iter()
        .skip_while(|i| i.part != Part::Knockout)
        .skip(lines)
        .take(lines)
        .map(|i| i.shape.clone())
        .collect()
}

#[test]
fn m9_a_focus_leaves_the_note_by_the_mark_the_call_names() {
    let e = engine();
    let opts = Options::default();
    for v in [gallery("dumbbell"), gallery("column-highlight")] {
        let before = note_shapes(&scene_of(&v).unwrap());
        assert_eq!(before.len(), 1, "M9 {}: the note is drawn", v["form"]);
        let x = v["fields"]["x"].as_str().unwrap();
        for row in v["data"]["rows"].as_array().unwrap() {
            let name = row[x].as_str().unwrap();
            let after = e.scene(&focused(&v, name), &opts).unwrap();
            assert_eq!(
                before,
                note_shapes(&after),
                "M9 {}: {name} focused",
                v["form"]
            );
            let line = after
                .items
                .iter()
                .find(|i| i.text() == v["note"].as_str())
                .unwrap();
            let want = if v["form"] == "dumbbell" {
                Emphasis::Ink
            } else {
                Emphasis::Muted
            };
            assert_eq!(line.emphasis, want, "M9 {}: {name} focused", v["form"]);
        }
    }
}

#[test]
fn m9_a_focused_columns_value_is_left_out_where_it_would_meet_the_note() {
    let e = engine();
    let opts = Options::default();
    let mut v = gallery("column-highlight");
    // The note hangs over October's column, where October's value would go.
    v["data"]["rows"][9]["refunds"] = 3000.into();
    let before = note_shapes(&scene_of(&v).unwrap());
    let write = |month: &str, value: &str| {
        let after = e.scene(&focused(&v, month), &opts).unwrap();
        assert_eq!(before, note_shapes(&after), "M9: {month} focused");
        let patch = after.part(Part::Knockout).next().unwrap().bounds();
        for t in after.items.iter().filter(|i| i.text().is_some()) {
            assert!(
                t.text() == v["note"].as_str() || !overlaps(&patch, &text_box(&e, t)),
                "M9: {:?} over the note, {month} focused",
                t.text()
            );
        }
        texts(&after, Part::Value).contains(&value.to_string())
    };
    assert!(!write("Oct", "3,000"), "M9: no room beside the note");
    assert!(write("Jan", "1,820"), "M7: a value clear of it is written");
    assert!(write("Nov", "3,420"), "M7: the call's own is written");
}

#[test]
fn m9_a_focused_point_by_the_note_is_drawn_whole() {
    let e = engine();
    let mut v = fixture("multi-line");
    v["note"] = "Up 3".into();
    let x = v["fields"]["x"].as_str().unwrap();
    let periods: std::collections::BTreeSet<&str> = v["data"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[x].as_str().unwrap())
        .collect();
    for period in periods {
        let after = e.scene(&focused(&v, period), &Options::default()).unwrap();
        let dots: Vec<&Item> = after
            .marks()
            .filter(|m| m.highlighted && matches!(m.shape, Shape::Circle { .. }))
            .collect();
        assert!(!dots.is_empty(), "{period}");
        // The note's knockout is painted under them.
        assert!(dots.iter().all(|d| d.lifted), "{period}");
    }
}

#[test]
fn m12_a_focused_series_leaves_the_shares_in_the_calls_order() {
    let e = engine();
    let v = fixture("stacked-100-bar");
    let before = scene_of(&v).unwrap();
    let series = v["fields"]["series"].as_str().unwrap();
    let mut tried = std::collections::BTreeSet::new();
    for row in v["data"]["rows"].as_array().unwrap() {
        let name = row[series].as_str().unwrap();
        if !tried.insert(name) {
            continue;
        }
        let Ok(after) = e.scene(&focused(&v, name), &Options::default()) else {
            continue;
        };
        assert_eq!(
            texts(&before, Part::AxisLabel),
            texts(&after, Part::AxisLabel),
            "{name} focused"
        );
        assert_eq!(
            hit_map(&before, 2.0),
            hit_map(&after, 2.0),
            "{name} focused"
        );
    }
    assert!(tried.len() > 1);
}

#[test]
fn m8_a_focused_line_takes_the_large_points_and_every_target_stays() {
    let e = engine();
    for form in ["slope", "bump"] {
        let v = fixture(form);
        let before = scene_of(&v).unwrap();
        let x = v["fields"]["series"].as_str().unwrap();
        let named = v["highlight"][0].as_str().unwrap();
        let other = v["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r[x].as_str().unwrap())
            .find(|s| *s != named)
            .unwrap();
        let after = e.scene(&focused(&v, other), &Options::default()).unwrap();
        assert_eq!(hit_map(&before, 2.0), hit_map(&after, 2.0), "{form}");
        let radii = |named: bool| -> Vec<f32> {
            after
                .marks()
                .filter(|m| m.highlighted == named)
                .filter_map(|m| match m.shape {
                    Shape::Circle { r, .. } => Some(r),
                    _ => None,
                })
                .collect()
        };
        let least = radii(true).into_iter().fold(f32::MAX, f32::min);
        let most = radii(false).into_iter().fold(0.0, f32::max);
        assert!(least > most, "M8 {form}: {least} over {most}");
        // The hover wash and ring follow the dot drawn, wherever it is hit.
        for hit in hit_map(&after, 2.0) {
            let over = e.hover(&after, &hit, 2.0, tiles_engine::pane::Cue::default());
            assert!(
                over.ring.scene.items.iter().any(
                    |i| matches!(i.shape, Shape::Circle { .. }) && i.color == Rgba::white(0.12)
                ),
                "{form}: a wash on {:?}",
                hit.tip
            );
        }
    }
}

/// An engine with the plain theme's tokens but for `marks`, as a design pack
/// may set them.
fn with_marks(name: &str, marks: &[(&str, f64)]) -> Option<Engine> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/plain");
    let text = std::fs::read_to_string(dir.join("tokens.json")).ok()?;
    let mut tokens: serde_json::Value = serde_json::from_str(&text).unwrap();
    for (key, value) in marks {
        tokens["marks"][*key] = (*value).into();
    }
    let out = std::env::temp_dir().join(format!("tiles-marks-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("tokens.json"), tokens.to_string()).unwrap();
    let e = Engine::with_assets(Some(&out)).unwrap();
    std::fs::remove_dir_all(&out).unwrap();
    Some(e)
}

#[test]
fn a_focus_keeps_the_size_of_a_target_larger_than_the_least() {
    // Points far larger than the least target: each target is its own size.
    let large = [("point_radius", 6.0), ("point_radius_highlight", 9.0)];
    let Some(e) = with_marks("large", &large) else {
        return;
    };
    let opts = Options::default();
    for (form, column) in [
        ("slope", "series"),
        ("bump", "series"),
        ("multi-line", "series"),
        ("multi-line", "x"),
        ("area", "x"),
    ] {
        let mut v = fixture(form);
        v.as_object_mut().unwrap().remove("note");
        let c = v["fields"][column].as_str().unwrap().to_string();
        let rows = v["data"]["rows"].as_array().unwrap().clone();
        for named in [
            rows[0][&c].as_str().unwrap(),
            v["highlight"][0]
                .as_str()
                .unwrap_or("")
                .to_string()
                .as_str(),
        ] {
            let mut call = v.clone();
            call["highlight"] = serde_json::json!([named]);
            let Ok(intent) = tiles_intent::parse(&call.to_string()) else {
                continue;
            };
            let Ok(before) = e.scene(&intent, &opts) else {
                continue;
            };
            let hits = hit_map(&before, 2.0);
            assert!(
                hits.iter().any(|h| h.right - h.left > 20),
                "{form}: targets past the least of 8 px"
            );
            for row in &rows {
                let value = row[&c].as_str().unwrap();
                let after = e.scene(&focused(&call, value), &opts).unwrap();
                assert_eq!(hits, hit_map(&after, 2.0), "{form}, {named} then {value}");
            }
        }
    }
}

/// Where the straight lines through `a` and through `b`, each drawn between
/// its series' first two points, cross.
fn crossing(a: &[(f32, f32)], b: &[(f32, f32)]) -> (f32, f32) {
    let ((x0, a0), (x1, a1), b0, b1) = (a[0], a[1], b[0].1, b[1].1);
    let t = (a0 - b0) / ((a0 - b0) - (a1 - b1));
    assert!((0.0..1.0).contains(&t), "the lines cross");
    (x0 + (x1 - x0) * t, a0 + (a1 - a0) * t)
}

#[test]
fn a_focused_line_is_painted_over_the_lines_that_cross_it() {
    let e = engine();
    for form in ["multi-line", "slope", "bump"] {
        // Three lines, the call's own named last; the first is focused.
        let rows: Vec<serde_json::Value> =
            [("First", 10, 40), ("Second", 40, 10), ("Third", 90, 95)]
                .into_iter()
                .flat_map(|(name, a, b)| {
                    [("Jan", a), ("Feb", b)]
                        .map(|(m, v)| serde_json::json!({ "month": m, "team": name, "won": v }))
                })
                .collect();
        for highlight in [vec!["Second"], vec![]] {
            let v = serde_json::json!({
                "v": 1, "form": form, "title": "First passed Second",
                "claim": { "kind": "compare", "tone": "good" },
                "fields": { "x": "month", "y": "won", "series": "team" },
                "highlight": highlight, "data": { "rows": rows },
            });
            let after = e.scene(&focused(&v, "First"), &Options::default()).unwrap();
            let after = e.pane_focus(&after);
            let lines: Vec<&Vec<(f32, f32)>> = after
                .marks()
                .filter_map(|m| match &m.shape {
                    Shape::Line { points, .. } => Some(points),
                    _ => None,
                })
                .collect();
            let at = after
                .marks()
                .filter(|m| m.highlighted)
                .find_map(|m| match &m.shape {
                    Shape::Line { points, .. } => Some(points),
                    _ => None,
                })
                .expect("the focused line");
            let other = lines
                .iter()
                .find(|p| **p != at && (p[0].1 - at[0].1) * (p[1].1 - at[1].1) < 0.0)
                .expect("the line across it");
            let cross = crossing(at, other);
            let frame = e.frame_at(&after, 2.0, Moment::FINAL).unwrap();
            let seen = pixel_at(&frame, (0, 0), cross, 2.0);
            let accent = e.tokens().palette(after.theme).accent;
            let near = |a: u8, b: u8| a.abs_diff(b) < 12;
            assert!(
                near(seen.r, accent.r) && near(seen.g, accent.g) && near(seen.b, accent.b),
                "{form}, {highlight:?} named: {seen:?} where the lines cross, accent {accent:?}"
            );
        }
    }
}

#[test]
fn a_focus_ring_is_painted_over_a_neighbouring_focused_dot() {
    // Translucent points, so a dot painted over the ring would show through
    // as a blend and not as the accent.
    let Some(e) = with_marks("thin", &[("point_opacity", 0.5)]) else {
        return;
    };
    let accent = e.tokens().palette(Options::default().theme).accent;
    let ring = e.tokens().marks.point_radius_highlight + 2.5;
    // Two lines whose points at the focused month stand one ring apart, so
    // the ring of the first passes over the dot of the second.
    let scene = |gap: f64| {
        let rows: Vec<serde_json::Value> =
            [("First", 50.0), ("Second", 50.0 + gap), ("Third", 0.0)]
                .into_iter()
                .flat_map(|(name, v)| {
                    [("Jan", v), ("Feb", v), ("Mar", v)]
                        .map(|(m, v)| serde_json::json!({ "month": m, "team": name, "won": v }))
                })
                .collect();
        let v = serde_json::json!({
            "v": 1, "form": "multi-line", "title": "Two teams keep level",
            "claim": { "kind": "compare", "tone": "good" },
            "fields": { "x": "month", "y": "won", "series": "team" },
            "data": { "rows": rows },
        });
        let after = e.scene(&focused(&v, "Feb"), &Options::default()).unwrap();
        e.pane_focus(&after)
    };
    let dots = |s: &Scene| -> Vec<(f32, f32)> {
        let mut out: Vec<(f32, f32)> = Vec::new();
        for m in s.marks().filter(|m| m.highlighted) {
            if let Shape::Circle { cx, cy, .. } = m.shape
                && !out.contains(&(cx, cy))
            {
                out.push((cx, cy));
            }
        }
        out
    };
    let s = (1..4000)
        .map(|k| scene(f64::from(k) / 400.0))
        .find(|s| {
            let d = dots(s);
            ((d[0].1 - d[1].1).abs() - ring).abs() < 0.1
        })
        .expect("a pair of points one ring apart");
    let second = dots(&s)[1];
    let frame = e.frame_at(&s, 4.0, Moment::FINAL).unwrap();
    let seen = pixel_at(&frame, (0, 0), second, 4.0);
    let near = |a: u8, b: u8| a.abs_diff(b) < 6;
    assert!(
        near(seen.r, accent.r) && near(seen.g, accent.g) && near(seen.b, accent.b),
        "{seen:?} on the ring where the accent is {accent:?}"
    );
}

#[test]
fn a_focused_periods_dot_is_painted_over_a_later_lines_dot() {
    let e = engine();
    let rows: Vec<serde_json::Value> = [("First", 10, 60), ("Second", 10, 20), ("Third", 90, 95)]
        .into_iter()
        .flat_map(|(name, a, b)| {
            [("Jan", a), ("Feb", b)]
                .map(|(m, v)| serde_json::json!({ "month": m, "team": name, "won": v }))
        })
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "multi-line", "title": "Both began level",
        "claim": { "kind": "compare", "tone": "good" },
        "fields": { "x": "month", "y": "won", "series": "team" },
        "data": { "rows": rows },
    });
    let after = e.scene(&focused(&v, "Jan"), &Options::default()).unwrap();
    // Every mark that is not lifted is painted under the focused dots: the
    // second line among them, which comes after the first's dot in the list.
    let first_dot = after
        .items
        .iter()
        .position(|i| i.part == Part::Mark && i.lifted)
        .expect("a lifted dot");
    let later_line = after
        .items
        .iter()
        .rposition(|i| i.part == Part::Mark && matches!(i.shape, Shape::Line { .. }))
        .unwrap();
    assert!(first_dot < later_line, "the order alone would hide it");
    assert!(!after.items[later_line].lifted);
    assert!(after.marks().filter(|m| m.highlighted).all(|m| m.lifted));
}

#[test]
fn the_hover_wash_stays_under_the_ring_on_a_focused_dot() {
    let e = engine();
    for form in ["slope", "bump"] {
        let v = fixture(form);
        let name = v["highlight"][0].as_str().unwrap();
        let mut plain = v.clone();
        plain["highlight"] = serde_json::json!([]);
        let after = e
            .scene(&focused(&plain, name), &Options::default())
            .unwrap();
        let mut washed = 0;
        for hit in hit_map(&after, 2.0) {
            let over = e.hover(&after, &hit, 2.0, tiles_engine::pane::Cue::default());
            for i in &over.ring.scene.items {
                if i.color == Rgba::white(0.12) {
                    assert!(!i.lifted, "{form}: the wash under the ring, {:?}", hit.tip);
                    washed += 1;
                }
            }
        }
        assert!(washed > 2, "{form}");
    }
}

#[test]
fn a_focused_point_is_painted_over_its_neighbours_and_keeps_its_click() {
    let e = engine();
    let v = serde_json::json!({
        "v": 1, "form": "scatter", "title": "Spend and return move together",
        "claim": { "kind": "relation", "tone": "good" },
        "fields": { "x": "spend", "y": "return", "label": "shop" },
        "data": { "rows": [
            { "shop": "Under", "spend": 50, "return": 50 },
            { "shop": "Over", "spend": 50, "return": 50 },
            { "shop": "Low", "spend": 10, "return": 10 },
            { "shop": "High", "spend": 90, "return": 90 },
        ] },
    });
    let before = scene_of(&v).unwrap();
    let hits = hit_map(&before, 2.0);
    let after = e.scene(&focused(&v, "Under"), &Options::default()).unwrap();
    let after = e.pane_focus(&after);
    assert_eq!(hits, hit_map(&after, 2.0));
    let point = hits.iter().find(|h| h.row == Some(0)).unwrap();
    let (x, y) = (
        i32::midpoint(point.left, point.right),
        i32::midpoint(point.top, point.bottom),
    );
    assert_eq!(hit_at(&hits, x, y).unwrap().row, Some(0));
    // "Over" is later in the list and grey; the focused point under it is
    // what the pixel shows.
    let accent = e.tokens().palette(after.theme).accent;
    let frame = e.frame_at(&after, 2.0, Moment::FINAL).unwrap();
    #[allow(clippy::cast_precision_loss)] // Pixel offsets.
    let seen = pixel_at(&frame, (0, 0), (x as f32 / 2.0, y as f32 / 2.0), 2.0);
    let near = |a: u8, b: u8| a.abs_diff(b) < 40;
    assert!(
        near(seen.r, accent.r) && near(seen.g, accent.g) && near(seen.b, accent.b),
        "{seen:?} where the accent is {accent:?}"
    );
}

/// ADR-078 and M29: a focus leaves a scatter's quarter names as the call drew
/// them, given way to the point it named and kept over a point only the
/// focus names, whose label is left out where it would cross one.
#[test]
fn a_focus_leaves_the_quarter_names_the_call_drew() {
    let e = engine();
    let names = |s: &Scene| -> Vec<(String, skia_safe::Rect)> {
        s.part(Part::AxisLabel)
            .filter(|i| text_box(&e, i).bottom <= s.plot.bottom)
            .map(|i| (i.text().unwrap().to_string(), text_box(&e, i)))
            .collect()
    };
    // The named point covers "failing" in the top left; another point moves
    // along the bottom right just under the long name, its circle clear of
    // the name's box while its label at the point's height crosses it, and
    // lower down, clear of the name so the label is written.
    let (mut left_out, mut written) = (0, 0);
    for (x, y) in (400..=640).step_by(40).flat_map(|x| [(x, 0.557), (x, 0.3)]) {
        let mut v = fixture("scatter-bubble");
        v["quadrants"]["bottom_right"] = "slow but healthy every hour".into();
        v["data"]["rows"][0]["p95 ms"] = 0.into();
        v["data"]["rows"][0]["error rate"] = 3.75.into();
        v["data"]["rows"][0]["requests a minute"] = 5000.into();
        v["data"]["rows"][1]["p95 ms"] = x.into();
        v["data"]["rows"][1]["error rate"] = y.into();
        for width in (280..=900).step_by(40).map(|w: u16| f32::from(w)) {
            let opts = Options {
                width,
                ..Options::default()
            };
            let call = tiles_intent::parse(&v.to_string()).unwrap();
            let before = e.scene(&call, &opts).unwrap();
            let after = e.scene(&focused(&v, "emails"), &opts).unwrap();
            let at = format!("emails at {x} ms and {y}%, {width} px");
            let drawn = names(&before);
            assert!(
                !drawn.iter().any(|(n, _)| n == "failing"),
                "{at}: the named point's name gives way: {drawn:?}"
            );
            assert_eq!(drawn, names(&after), "{at}: a quarter's name");
            for label in after.part(Part::Value) {
                let b = text_box(&e, label);
                for (n, box_) in &drawn {
                    assert!(
                        !overlaps(&b, box_),
                        "{at}: {:?} is written over {n:?}",
                        label.text()
                    );
                }
            }
            if after.part(Part::Value).any(|i| i.text() == Some("emails")) {
                written += 1;
            } else {
                left_out += 1;
            }
        }
    }
    assert!(
        left_out > 0 && written > 0,
        "the focused label is left out {left_out} times and written {written}"
    );
}

/// The box of the mark a note is about: the named point where a period is
/// named, else the named columns, bars, stems and dots, else the end of the
/// named line.
#[allow(clippy::float_cmp)] // A point laid over its own shares its exact centre.
fn named_mark(e: &Engine, s: &Scene) -> skia_safe::Rect {
    let r = e.tokens().marks.point_radius_highlight;
    let around = |x: f32, y: f32| skia_safe::Rect::from_ltrb(x - r, y - r, x + r, y + r);
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    // A named period lays a larger point over its own.
    let circles: Vec<(f32, f32, f32)> = named
        .iter()
        .filter_map(|m| match m.shape {
            Shape::Circle { cx, cy, r } => Some((cx, cy, r)),
            _ => None,
        })
        .collect();
    if let Some(&(x, y, _)) = circles.iter().find(|(x, y, pr)| {
        (pr - r).abs() < 1e-3
            && circles
                .iter()
                .any(|(x2, y2, r2)| x == x2 && y == y2 && r2 < pr)
    }) {
        return around(x, y);
    }
    let solid: Vec<skia_safe::Rect> = named
        .iter()
        .filter(|m| match &m.shape {
            Shape::Rect { .. } | Shape::Circle { .. } => true,
            // A lollipop's stem.
            Shape::Line { points, .. } => points.len() == 2,
            _ => false,
        })
        .map(|m| m.bounds())
        .collect();
    if let Some(first) = solid.first() {
        // By hand: a stem's box has no height, and `join` skips empty boxes.
        return solid.iter().fold(*first, |a, b| {
            skia_safe::Rect::from_ltrb(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )
        });
    }
    named
        .iter()
        .find_map(|m| match &m.shape {
            Shape::Line { points, .. } => points.last().map(|&(x, y)| around(x, y)),
            _ => None,
        })
        .expect("a named mark")
}

/// The straight-line distance between two boxes, 0 where they touch.
fn distance(a: &skia_safe::Rect, b: &skia_safe::Rect) -> f32 {
    let dx = (a.left - b.right).max(b.left - a.right).max(0.0);
    let dy = (a.top - b.bottom).max(b.top - a.bottom).max(0.0);
    dx.hypot(dy)
}

#[test]
#[allow(clippy::many_single_char_names)] // Test geometry.
fn m9_a_callout_reads_as_its_own_marks() {
    let e = engine();
    let t = e.tokens();
    let line_h = (t.text.label_size * 1.3).round();
    for bare in note_forms() {
        let form = bare["form"].clone();
        for width in [280.0, 340.0, 400.0, 640.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            for note in [
                bare["note"].as_str().unwrap_or("After the launch"),
                "Teams doubled once the shared workspace launched",
            ] {
                let mut v = bare.clone();
                v["note"] = note.into();
                let Ok(s) = e.scene(&tiles_intent::parse(&v.to_string()).unwrap(), &opts) else {
                    continue;
                };
                let texts: Vec<&Item> = s.items.iter().filter(|i| i.text().is_some()).collect();
                let lines = note_lines(&texts, note, 1)
                    .or_else(|| note_lines(&texts, note, 2))
                    .unwrap_or_else(|| panic!("M9 {form} at {width}: {note:?} is drawn"));
                if lines[0].emphasis != Emphasis::Muted {
                    continue; // A stand-in sits where its value would.
                }
                let mut b = text_box(&e, lines[0]);
                for l in &lines {
                    b.join(text_box(&e, l));
                }
                let mark = named_mark(&e, &s);
                // Within three lines of its mark with the value and name set
                // beside it, as the layout measures it: a named line's name
                // stays at its end (ADR-257) and the note may hang under both.
                let reach =
                    mark.with_outset((2.0 * t.marks.label_padding, 2.0 * t.marks.label_padding));
                let mut own = mark;
                for other in &texts {
                    let ob = text_box(&e, other);
                    if matches!(other.part, Part::Value | Part::Legend)
                        && !lines.iter().any(|l| std::ptr::eq(*l, *other))
                        && overlaps(&ob, &reach)
                    {
                        own.join(ob);
                    }
                }
                assert!(
                    distance(&b, &own) <= 3.0 * line_h + 0.5,
                    "M9 {form} at {width}: {note:?} is {} px from its mark and its own text",
                    distance(&b, &own)
                );
                let d = distance(&b, &mark);
                // No row label, tick or other mark's value sits as near the
                // note as its own mark does.
                for other in &texts {
                    let ob = text_box(&e, other);
                    let own_value = other.part == Part::Value
                        && distance(&ob, &mark) <= t.marks.label_padding + 1.0;
                    let label = matches!(other.part, Part::AxisLabel | Part::Value);
                    if lines.iter().any(|l| std::ptr::eq(*l, *other)) || own_value || !label {
                        continue;
                    }
                    assert!(
                        distance(&b, &ob) > d,
                        "M9 {form} at {width}: {note:?} reads as {:?}'s, {} px from it and {d} px from its mark",
                        other.text(),
                        distance(&b, &ob)
                    );
                }
            }
        }
    }
}

#[test]
fn m11_a_bullet_grades_its_target_in_three_bands_under_a_dark_bar() {
    let s = scene_of(&gallery("bullet")).unwrap();
    let bands: Vec<skia_safe::Rect> = s
        .part(Part::Guide)
        .filter(|g| matches!(g.shape, Shape::Rect { .. }))
        .map(rect)
        .collect();
    let bars: Vec<&Item> = s.marks().collect();
    assert_eq!(bands.len(), 3 * bars.len(), "M11: three bands a row");
    let zero = bands[0].left;
    for (row, bar) in bands.chunks(3).zip(&bars) {
        // Under 70%, 70 to 90%, 90 to 115% of the target.
        let w = |r: &skia_safe::Rect| r.right - zero;
        assert!((w(&row[0]) / w(&row[2]) - 0.7 / 1.15).abs() < 0.01, "M11");
        assert!((w(&row[1]) / w(&row[2]) - 0.9 / 1.15).abs() < 0.01, "M11");
        let b = rect(bar);
        assert!(
            b.height() < row[0].height() / 2.0,
            "M11: the bar is thin on its bands"
        );
        let want = if bar.highlighted {
            Emphasis::Bad
        } else {
            Emphasis::Muted
        };
        assert_eq!(bar.emphasis, want, "M11: named rows red, the rest dark");
    }
    assert_eq!(
        texts(&s, Part::Value),
        ["109%", "102%", "107%", "76%", "68%"],
        "M11: each row writes its share of target"
    );
    let ticks = texts(&s, Part::AxisLabel);
    assert!(
        ticks.contains(&"3,000".to_string()),
        "M11: a value axis written in full, as the gallery's bullet writes it, {ticks:?}"
    );
}

#[test]
fn m12_shares_stack_to_the_plot_width_with_their_shares_inside() {
    let s = scene_of(&gallery("stacked-100-bar")).unwrap();
    let rows: Vec<String> = s
        .part(Part::AxisLabel)
        .filter_map(|i| i.text().map(String::from))
        .filter(|t| !t.ends_with('%'))
        .collect();
    assert_eq!(
        rows,
        ["France", "Spain", "Belgium", "Germany", "Netherlands"],
        "M12: rows run from the named series' largest share"
    );
    let segments: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
    for bar in segments.chunks(4) {
        assert!((bar[0].left - s.plot.left).abs() < 0.01, "M12: from 0%");
        assert!((bar[3].right - s.plot.right).abs() < 0.01, "M12: to 100%");
        for pair in bar.windows(2) {
            let seam = pair[1].left - pair[0].right;
            assert!((seam - 1.5).abs() < 0.01, "M12: a 1.5 px seam, {seam}");
        }
    }
    let pal = engine().tokens().palette(s.theme).clone();
    let marks: Vec<&Item> = s.marks().collect();
    for v in s.part(Part::Value) {
        let Shape::Text { x, y, .. } = &v.shape else {
            panic!()
        };
        let home = marks
            .iter()
            .find(|m| {
                let r = rect(m);
                r.left < *x && *x < r.right && r.top < *y - 3.0 && *y - 3.0 < r.bottom
            })
            .expect("M12: each share sits inside its segment");
        let on_card = matches!(home.emphasis, Emphasis::Accent | Emphasis::Bad)
            || home.color.contrast(pal.card) > home.color.contrast(pal.ink);
        let want = if on_card {
            Emphasis::Card
        } else {
            Emphasis::Ink
        };
        assert_eq!(
            v.emphasis, want,
            "M12, ADR-240: whichever of card or ink reads stronger on the series colour"
        );
    }
    // Other's 4 to 6% go unwritten.
    assert_eq!(
        s.part(Part::Value).count(),
        15,
        "M12: shares under 10% stay unwritten"
    );
    let mut v = gallery("stacked-100-bar");
    v["data"]["rows"][0]["share"] = (-1).into();
    let err = scene_of(&v).unwrap_err().to_string();
    assert!(err.contains("needs values of zero or more"), "{err}");
}

#[test]
fn a_lollipop_marks_the_average_with_a_dashed_rule() {
    let s = scene("lollipop");
    let dashes: Vec<&Item> = s
        .part(Part::Guide)
        .filter(|g| g.emphasis == Emphasis::Neutral(0))
        .collect();
    assert!(dashes.len() > 10, "a dashed rule, {} dashes", dashes.len());
    let xs: Vec<f32> = dashes.iter().map(|d| d.bounds().left).collect();
    assert!(
        xs.iter().all(|x| (x - xs[0]).abs() < 0.01),
        "one vertical rule"
    );
    // The fixture's mean failures: (41 + 77 + 132 + 58 + 23 + 12) / 6 = 57.
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Average 57".to_string()),
        "named with the rows' mean"
    );
    let mut v = fixture("lollipop");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        row["all"] = 103.into();
    }
    v["fields"]["average"] = "all".into();
    let s = scene_of(&v).unwrap();
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Average 103".to_string()),
        "or with the average the intent gives"
    );
}

#[test]
fn a_lollipop_keeps_an_average_past_its_rows_on_the_scale() {
    let e = engine();
    let mut v = fixture("lollipop");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        row["all"] = 200.into();
    }
    v["fields"]["average"] = "all".into();
    let s = scene_of(&v).unwrap();
    let rule = s
        .part(Part::Guide)
        .find(|g| g.emphasis == Emphasis::Neutral(0))
        .expect("an average rule");
    assert!(
        rule.bounds().left <= s.plot.right + 0.01,
        "M13: the rule stands on the scale"
    );
    let name = s
        .part(Part::AxisLabel)
        .find(|t| t.text() == Some("Average 200"))
        .expect("the rule is named");
    let b = text_box(&e, name);
    assert!(
        b.left >= s.card.left && b.right <= s.card.right,
        "M13: the name stays on the card"
    );
}

#[test]
fn m13_a_one_row_lollipop_draws_no_average() {
    let mut v = fixture("lollipop");
    v["data"]["rows"].as_array_mut().unwrap().truncate(1);
    v.as_object_mut().unwrap().remove("highlight");
    let s = scene_of(&v).unwrap();
    assert!(
        s.part(Part::Guide)
            .all(|g| g.emphasis != Emphasis::Neutral(0)),
        "M13: one row is its own average, so no rule"
    );
    assert!(
        texts(&s, Part::AxisLabel)
            .iter()
            .all(|t| !t.starts_with("Average")),
        "M13: and no name"
    );
}

#[test]
fn m13_a_one_row_lollipop_draws_the_average_the_intent_sends() {
    let mut v = fixture("lollipop");
    v["data"]["rows"].as_array_mut().unwrap().truncate(1);
    v.as_object_mut().unwrap().remove("highlight");
    v["data"]["rows"][0]["all"] = 103.into();
    v["fields"]["average"] = "all".into();
    let s = scene_of(&v).unwrap();
    assert!(
        s.part(Part::Guide)
            .any(|g| g.emphasis == Emphasis::Neutral(0)),
        "M13: an average the intent sends is drawn on one row"
    );
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Average 103".to_string()),
        "M13: and named"
    );
}

/// The numbers under the plot, left to right, with `k` and `M` read out.
fn value_ticks(s: &Scene) -> Vec<f64> {
    s.part(Part::AxisLabel)
        .filter(|t| t.bounds().bottom > s.plot.bottom && t.bounds().left >= s.plot.left - 0.5)
        .filter_map(|t| {
            let text = t.text()?.replace(',', "");
            let (digits, times) = match text.chars().last()? {
                'k' => (&text[..text.len() - 1], 1e3),
                'M' => (&text[..text.len() - 1], 1e6),
                _ => (text.as_str(), 1.0),
            };
            let n: String = digits
                .chars()
                .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
                .collect();
            Some(n.parse::<f64>().ok()? * times)
        })
        .collect()
}

#[test]
fn a_value_axis_on_a_narrow_card_keeps_an_even_step() {
    let e = engine();
    let mut lollipop = fixture("lollipop");
    lollipop["data"]["rows"][2]["failures"] = 115.into();
    let forms = [
        lollipop,
        fixture("dumbbell"),
        fixture("bullet"),
        fixture("scatter"),
    ];
    let mut width = tiles_engine::MIN_WIDTH;
    while width <= 400.0 {
        for v in &forms {
            let intent = tiles_intent::parse(&v.to_string()).unwrap();
            let opts = Options {
                width,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let ticks = value_ticks(&s);
            assert!(ticks.len() >= 2, "{} at {width}: {ticks:?}", s.form);
            let step = ticks[1] - ticks[0];
            assert!(
                ticks.windows(2).all(|w| (w[1] - w[0] - step).abs() < 1e-9),
                "{} at {width} px reads {ticks:?}, an uneven step",
                s.form
            );
        }
        width += 2.0;
    }
}

#[test]
fn m13_a_lollipop_value_stays_clear_of_the_average_rule() {
    let e = engine();
    let v = serde_json::from_str(include_str!("intents/worst-case/lollipop-worst.json")).unwrap();
    let s = scene_of(&v).unwrap();
    let rule = s
        .part(Part::Guide)
        .find(|g| g.emphasis == Emphasis::Neutral(0))
        .expect("an average rule")
        .bounds();
    let name = s
        .part(Part::AxisLabel)
        .find(|t| t.text().is_some_and(|t| t.starts_with("Average")))
        .map(|t| text_box(&e, t))
        .expect("the rule is named");
    for value in s.part(Part::Value) {
        let b = text_box(&e, value);
        assert!(
            b.right < rule.left - 1.0 || b.left > rule.right + 1.0,
            "M13: {:?} crosses the average rule",
            value.text()
        );
        assert!(
            !overlaps(&b, &name),
            "M13: {:?} touches the rule's name",
            value.text()
        );
    }
}

#[test]
fn m13_a_lollipop_value_clears_an_average_above_its_rows() {
    let e = engine();
    let mut v = fixture("lollipop");
    v.as_object_mut().unwrap().remove("highlight");
    v["fields"]["average"] = "all".into();
    v["data"]["rows"] = serde_json::json!([
        {"step": "Fetch", "failures": 96, "all": 100},
        {"step": "Auth", "failures": 40, "all": 100},
    ]);
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let opts = Options {
        width: 400.0,
        ..Options::default()
    };
    let s = e.scene(&intent, &opts).unwrap();
    let rule = s
        .part(Part::Guide)
        .find(|g| g.emphasis == Emphasis::Neutral(0))
        .expect("an average rule")
        .bounds();
    for value in s.part(Part::Value) {
        let b = text_box(&e, value);
        assert!(
            b.right < rule.left - 1.0 || b.left > rule.right + 1.0,
            "M13: {:?} crosses the average rule",
            value.text()
        );
        assert!(
            b.right <= s.card.right,
            "M13: {:?} leaves the card",
            value.text()
        );
    }
}

#[test]
fn m12_a_share_that_only_rounds_to_an_end_reads_under_1_or_over_99() {
    let rows: Vec<serde_json::Value> = [
        ("A", "Card", 1_284_000.5),
        ("A", "Cash", 42.5),
        ("B", "Card", 50.0),
        ("B", "Cash", 50.0),
        ("C", "Card", 100.0),
        ("C", "Cash", 0.0),
    ]
    .iter()
    .map(|(m, w, v)| serde_json::json!({"m": m, "w": w, "v": v}))
    .collect();
    let fields = serde_json::json!({"x": "m", "y": "v", "series": "w"});
    let s = scene_of(&intent("stacked-100-bar", &fields, &rows)).unwrap();
    assert_eq!(
        texts(&s, Part::Value),
        [">99", "50", "50", "100"],
        "M12: a share short of 100 never reads 100"
    );
    let tips: Vec<&str> = s.marks().filter_map(|m| m.tip.as_deref()).collect();
    assert!(
        tips.iter().any(|t| t.ends_with("share: <1%")),
        "M12: a share above 0 never reads 0, {tips:?}"
    );
}

#[test]
fn one_long_category_name_hides_only_its_neighbours() {
    let names = [
        "Benachrichtigungseinstellungen",
        "North",
        "South",
        "East",
        "West",
        "Online",
    ];
    let rows: Vec<serde_json::Value> = names
        .iter()
        .zip(1..)
        .map(|(n, v)| serde_json::json!({"n": n, "v": v}))
        .collect();
    let fields = serde_json::json!({"x": "n", "y": "v"});
    for form in ["column", "line"] {
        let s = scene_of(&intent(form, &fields, &rows)).unwrap();
        let shown: Vec<String> = texts(&s, Part::AxisLabel)
            .into_iter()
            .filter(|t| names.contains(&t.as_str()))
            .collect();
        assert!(
            shown.len() >= 5,
            "{form}: a long name leaves the short ones named, {shown:?}"
        );
    }
}

/// A waterfall names each step and its closing total under its own column
/// at every width a card takes, in both themes: whole, wrapped between words
/// onto two lines, or cut with an ellipsis, never left out and never touching
/// a neighbour. The closing total's name is set first and keeps whole: a
/// 21-letter one from 340 px, where two lines of it fit, and on one line
/// from 640 px, where that keeps clear of the step before it.
#[test]
fn a_waterfall_names_every_step_at_every_width() {
    let e = engine();
    let bridge = |last: &str| {
        let steps = [
            ("Last month", 120_000),
            ("Compute", 41_000),
            ("Storage", 9_000),
            ("Reserved instances", -12_000),
            ("Egress", -5_000),
            (last, 153_000),
        ];
        let rows: Vec<serde_json::Value> = steps
            .iter()
            .map(|(n, v)| serde_json::json!({"n": n, "v": v}))
            .collect();
        let names: Vec<String> = steps.iter().map(|(n, _)| (*n).to_string()).collect();
        let v = intent("waterfall", &serde_json::json!({"x": "n", "y": "v"}), &rows);
        (tiles_intent::parse(&v.to_string()).unwrap(), names)
    };
    for (intent, names) in [bridge("This month"), bridge("December closing bill")] {
        for width in (320..=1200).step_by(20) {
            for &theme in Theme::all() {
                #[allow(clippy::cast_precision_loss)] // A card's width.
                let opts = Options {
                    width: width as f32,
                    theme,
                    ..Options::default()
                };
                let s = e.scene(&intent, &opts).unwrap();
                let at = format!("{width} px, {theme:?}");
                let named = names_under_columns(&e, &s, &names, &at);
                let (lines, read) = named.last().unwrap();
                let name = names.last().unwrap();
                if name.len() < 21 || width >= 340 {
                    assert_eq!(read, name, "{at}: the closing total keeps its name whole");
                }
                if width >= 640 {
                    assert_eq!(
                        *lines, 1,
                        "{at}: {name:?} is on one line where that keeps clear of the step \
                         before it"
                    );
                }
            }
        }
    }
}

/// A column card's middle category name too wide for its column is cut with
/// an ellipsis as a waterfall step's is (ADR-139), not left out: the pane's
/// orders-by-region card at 329 px names Netherlands between France and
/// Spain.
#[test]
fn a_column_cards_too_wide_middle_name_is_cut_not_left_out() {
    let e = engine();
    let regions = [
        ("Germany", 6900),
        ("France", 4300),
        ("Netherlands", 3100),
        ("Spain", 2400),
        ("Italy", 1700),
    ];
    let rows: Vec<serde_json::Value> = regions
        .iter()
        .map(|(r, o)| serde_json::json!({"region": r, "orders": o}))
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "column", "title": "Germany places the most orders",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "region", "y": "orders"}, "data": {"rows": rows},
        "highlight": ["Germany"]
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let names: Vec<String> = regions.iter().map(|(r, _)| (*r).to_string()).collect();
    for &theme in Theme::all() {
        let opts = Options {
            width: 329.0,
            theme,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let at = format!("329 px, {theme:?}");
        let drawn = names_under_columns(&e, &s, &names, &at);
        let read: Vec<&str> = drawn.iter().map(|(_, r)| r.as_str()).collect();
        assert!(
            drawn.iter().all(|(lines, _)| *lines == 1),
            "{at}: each name is on one line, {read:?}"
        );
        assert!(
            read[2].starts_with("Ne") && read[2].ends_with('…'),
            "{at}: Netherlands is cut with an ellipsis, {read:?}"
        );
        assert_eq!(
            [read[0], read[1], read[3], read[4]],
            ["Germany", "France", "Spain", "Italy"],
            "{at}: the names that fit stay whole"
        );
    }
}

/// A bar-line's category names are cut as a column card's are (ADR-139):
/// orders and returns by region at 329 px name Netherlands, cut with an
/// ellipsis and at least four letters, not leave its columns unnamed.
/// France, which its room would cut to two letters, is thinned whole.
#[test]
fn a_bar_lines_too_wide_middle_region_is_cut_not_left_out() {
    let e = engine();
    let regions = ["Germany", "France", "Netherlands", "Spain", "Italy"];
    let rows: Vec<serde_json::Value> = regions
        .iter()
        .zip([6900, 4300, 3100, 2400, 1700])
        .zip([4.1, 5.2, 6.3, 7.4, 8.5])
        .flat_map(|((r, orders), rate)| {
            [
                serde_json::json!({"region": r, "measure": "Orders", "n": orders, "return rate": rate}),
                serde_json::json!({"region": r, "measure": "Returns", "n": orders / 20}),
            ]
        })
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "Germany places the most orders",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "region", "y": "n", "series": "measure", "line": "return rate"},
        "line_unit": "percent",
        "data": {"rows": rows}
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for &theme in Theme::all() {
        let opts = Options {
            width: 329.0,
            theme,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let read = labels_under(&e, &s);
        let at = format!("329 px, {theme:?}");
        assert_eq!(
            read,
            ["Germany", "Neth…", "Spain", "Italy"],
            "{at}: Netherlands is cut with an ellipsis and four letters"
        );
    }
}

/// Two middle category names cut so that they would read alike show
/// instead where they differ, as waterfall steps' do (ADR-139): North
/// America East and North America West never read the same at any width
/// from 320 to 1000 px, checked at every pixel on a column card and every
/// two on grouped, stacked and bar-line cards.
#[test]
fn a_column_cards_middle_names_cut_alike_show_where_they_differ() {
    let e = engine();
    let names: Vec<String> = [
        "Germany",
        "North America East",
        "North America West",
        "Spain",
        "Italy",
    ]
    .map(String::from)
    .to_vec();
    let rows: Vec<serde_json::Value> = names
        .iter()
        .zip([6900, 4300, 3100, 2400, 1700])
        .map(|(r, o)| serde_json::json!({"region": r, "orders": o}))
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "column", "title": "Germany places the most orders",
        "claim": {"kind": "rank", "tone": "good"},
        "fields": {"x": "region", "y": "orders"}, "data": {"rows": rows},
        "highlight": ["Germany"]
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in 320u16..=1000 {
        let opts = Options {
            width: f32::from(width),
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let at = format!("{width} px");
        let drawn = names_under_columns(&e, &s, &names, &at);
        let read: Vec<&str> = drawn.iter().map(|(_, r)| r.as_str()).collect();
        assert_ne!(read[1], read[2], "{at}: East and West read apart, {read:?}");
    }
    for v in cards_over(&names).iter().skip(1) {
        for width in (320u16..=1000).step_by(2) {
            let (read, _) = read_under(&e, v, f32::from(width));
            let at = format!("{} at {width} px, {read:?}", v["form"]);
            for (k, a) in read.iter().enumerate() {
                assert!(
                    read[k + 1..].iter().all(|b| b != a),
                    "{at}: no two names read alike"
                );
            }
        }
    }
}

/// A column card's times are not cut as its category names are, so each
/// day they span is named by its date: three-hourly columns from 18:00 on
/// 1 Dec name 2 Dec, from 320 to 360 px.
#[test]
fn a_column_cards_times_name_each_day_they_span() {
    let e = engine();
    for count in [8, 9] {
        let rows: Vec<serde_json::Value> = (0..count)
            .map(|k| {
                let hour = 18 + 3 * k;
                let at = format!("2026-12-{:02}T{:02}:00", 1 + hour / 24, hour % 24);
                serde_json::json!({"t": at, "v": 10 + k})
            })
            .collect();
        let v = serde_json::json!({
            "v": 1, "form": "column", "title": "Orders rose overnight",
            "claim": {"kind": "trend", "tone": "good"},
            "fields": {"x": "t", "y": "v"}, "data": {"rows": rows}
        });
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [320.0, 329.0, 340.0, 360.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let read = labels_under(&e, &s);
            let at = format!("{count} columns at {width} px");
            for day in ["1 Dec", "2 Dec"] {
                assert!(
                    read.iter().any(|r| r == day),
                    "{at}: {day} is named, {read:?}"
                );
            }
            assert!(
                read.iter().all(|r| !r.contains('…')),
                "{at}: no time or date is cut, {read:?}"
            );
        }
    }
}

/// Periods under columns are not names: years, fiscal years, quarters and
/// months keep ADR-051's 8 px check, as times written short do (ADR-139),
/// so each one drawn reads whole, none cut with an ellipsis and none
/// touching, on column, grouped, stacked and bar-line cards alike, also
/// where the run ends on a label that is not a period, `2026E` or `YTD`.
/// Fiscal years from 432 to 448 px, quarters from 400 to 440 px and months
/// from 392 to 456 px take in widths where a cut keeping four letters would
/// fit (`FY20…`, `Q3 20…`, `Aug 2…`), so only their being periods keeps them
/// whole there.
#[test]
fn periods_under_columns_are_thinned_whole_not_cut() {
    let e = engine();
    let years = |from: u16, to: u16| (from..=to).map(|y| y.to_string()).collect::<Vec<_>>();
    let fiscal: Vec<String> = (2019..=2026).map(|y| format!("FY{y}")).collect();
    let quarters: Vec<String> = [
        (1, 2025),
        (2, 2025),
        (3, 2025),
        (4, 2025),
        (1, 2026),
        (2, 2026),
        (3, 2026),
    ]
    .iter()
    .map(|(q, y)| format!("Q{q} {y}"))
    .collect();
    let months: Vec<String> = ["Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
        .iter()
        .map(|m| format!("{m} 2025"))
        .collect();
    let ending = |mut run: Vec<String>, last: &str| {
        run.push(last.to_string());
        run
    };
    let mut cases = vec![
        (years(2018, 2026), 329.0),
        (years(2018, 2026), 400.0),
        (years(2015, 2026), 400.0),
        (fiscal.clone(), 329.0),
        (quarters.clone(), 329.0),
        (ending(years(2018, 2025), "2026E"), 329.0),
        (ending(years(2021, 2024), "YTD"), 329.0),
    ];
    for (run, from, to) in [
        (fiscal, 432u16, 448),
        (quarters, 400, 440),
        (months, 392, 456),
    ] {
        for width in (from..=to).step_by(8) {
            cases.push((run.clone(), f32::from(width)));
        }
    }
    for (periods, width) in &cases {
        for v in &cards_over(periods) {
            let (read, boxes) = read_under(&e, v, *width);
            let at = format!("{} at {width} px, {read:?}", v["form"]);
            assert!(read.len() >= 2, "{at}: the periods are named");
            for r in &read {
                assert!(
                    periods.iter().any(|p| p == r),
                    "{at}: {r:?} is a whole period, not cut"
                );
            }
            assert_apart(&boxes, &at);
        }
    }
}

/// Labels that read as periods but are not written as ADR-139's periods
/// are cut only where at least four letters stay before the ellipsis
/// (ADR-139): at 329 px each drawn label of a run of estimates, quarters,
/// halves, months, weeks or ranges is whole or keeps four letters, never a
/// stub such as `2…` or `…5`, on column, grouped, stacked and bar-line
/// cards alike.
#[test]
fn periods_spelled_as_names_are_never_cut_to_a_stub() {
    let e = engine();
    let run = |labels: &[&str]| labels.iter().map(|l| (*l).to_string()).collect::<Vec<_>>();
    let runs = [
        run(&[
            "2018", "2019", "2020", "2021", "2022", "2023", "2024", "2025E", "2026E",
        ]),
        run(&["1Q25", "2Q25", "3Q25", "4Q25", "1Q26", "2Q26", "3Q26"]),
        run(&[
            "Q1'25", "Q2'25", "Q3'25", "Q4'25", "Q1'26", "Q2'26", "Q3'26",
        ]),
        run(&["FY22A", "FY23A", "FY24A", "FY25E", "FY26E", "FY27E"]),
        run(&["H1'24", "H2'24", "H1'25", "H2'25", "H1'26", "H2'26"]),
        run(&[
            "Jun 2025",
            "Jul 2025",
            "Aug 2025",
            "Sept 2025",
            "Oct 2025",
            "Nov 2025",
            "Dec 2025",
        ]),
        run(&[
            "Week 1", "Week 2", "Week 3", "Week 4", "Week 5", "Week 6", "Week 7", "Week 8",
        ]),
        run(&[
            "Q1 2025 – Q2 2025",
            "Q2 2025 – Q3 2025",
            "Q3 2025 – Q4 2025",
            "Q4 2025 – Q1 2026",
            "Q1 2026 – Q2 2026",
        ]),
    ];
    for labels in &runs {
        for v in &cards_over(labels) {
            let (read, boxes) = read_under(&e, v, 329.0);
            let at = format!("{} at 329 px, {read:?}", v["form"]);
            assert!(read.len() >= 2, "{at}: the periods are named");
            for r in &read {
                let shown = r
                    .chars()
                    .filter(|&c| c != '…' && !c.is_whitespace())
                    .count();
                assert!(
                    labels.iter().any(|l| l == r)
                        || (shown >= 4 && labels.iter().any(|l| reads_as(r, l))),
                    "{at}: {r:?} is whole or keeps four letters"
                );
            }
            assert_apart(&boxes, &at);
        }
    }
}

/// Middle names that open with an emoji, a flag or joined emoji are cut
/// only where four characters as a reader sees them stay before the
/// ellipsis (ADR-139): a family, a coder with a skin tone and two flags
/// each count once, so no such name reads as a stub like `👨‍👩‍👧‍👦…` or
/// `🇩🇪 De…`, on column, grouped, stacked and bar-line cards from 320 to
/// 340 px.
#[test]
fn names_opening_with_emoji_or_flags_are_never_cut_to_a_stub() {
    let e = engine();
    let run = |labels: &[&str]| labels.iter().map(|l| (*l).to_string()).collect::<Vec<_>>();
    let runs = [
        run(&[
            "Fox",
            "👨\u{200D}👩\u{200D}👧\u{200D}👦 Family",
            "👩🏽\u{200D}💻 Developers",
            "🇩🇪 Deutschland",
            "Spain",
        ]),
        run(&[
            "Fox",
            "🇩🇪🇫🇷 Partners",
            "👍🏽👍🏽 Likes",
            "👩🏽 Priya Sharma",
            "Spain",
        ]),
    ];
    // Characters as a reader sees them (Unicode's grapheme rules for emoji):
    // a joiner and what it joins, a skin tone and a variation selector add
    // none, and two regional indicators make one flag.
    let seen = |text: &str| {
        let (mut n, mut joined, mut flag) = (0, false, false);
        for c in text.chars().filter(|&c| c != '…' && !c.is_whitespace()) {
            let tone = ('\u{1F3FB}'..='\u{1F3FF}').contains(&c) || c == '\u{FE0F}';
            let indicator = ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
            if c == '\u{200D}' {
                joined = true;
            } else if joined || tone || (indicator && flag) {
                joined = false;
                flag = false;
            } else {
                n += 1;
                flag = indicator;
            }
        }
        n
    };
    for labels in &runs {
        for v in &cards_over(labels) {
            for width in 320u16..=340 {
                let (read, boxes) = read_under(&e, v, f32::from(width));
                let at = format!("{} at {width} px, {read:?}", v["form"]);
                for r in &read {
                    assert!(
                        labels.iter().any(|l| l == r)
                            || (seen(r) >= 4 && labels.iter().any(|l| reads_as(r, l))),
                        "{at}: {r:?} is whole or keeps four characters"
                    );
                }
                assert_apart(&boxes, &at);
            }
        }
    }
}

/// A column, a grouped, a stacked and a bar-line card over `labels`.
fn cards_over(labels: &[String]) -> [serde_json::Value; 4] {
    let one: Vec<serde_json::Value> = labels
        .iter()
        .enumerate()
        .map(|(i, p)| serde_json::json!({"p": p, "v": 100 + 10 * i}))
        .collect();
    let two: Vec<serde_json::Value> = labels
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            [
                serde_json::json!({"p": p, "s": "New", "v": 100 + 10 * i, "rate": 4 + i}),
                serde_json::json!({"p": p, "s": "Returning", "v": 60 + 5 * i}),
            ]
        })
        .collect();
    [
        intent("column", &serde_json::json!({"x": "p", "y": "v"}), &one),
        intent(
            "grouped-bar",
            &serde_json::json!({"x": "p", "y": "v", "series": "s"}),
            &two,
        ),
        intent(
            "stacked-bar",
            &serde_json::json!({"x": "p", "y": "v", "series": "s"}),
            &two,
        ),
        intent(
            "bar-line",
            &serde_json::json!({"x": "p", "y": "v", "series": "s", "line": "rate"}),
            &two,
        ),
    ]
}

/// The labels under the plot of `v` drawn `width` wide, and their boxes.
fn read_under(
    e: &Engine,
    v: &serde_json::Value,
    width: f32,
) -> (Vec<String>, Vec<skia_safe::Rect>) {
    let parsed = tiles_intent::parse(&v.to_string()).unwrap();
    let opts = Options {
        width,
        ..Options::default()
    };
    let s = e.scene(&parsed, &opts).unwrap();
    s.part(Part::AxisLabel)
        .filter(|t| text_box(e, t).top >= s.plot.bottom)
        .map(|t| (t.text().unwrap().to_string(), text_box(e, t)))
        .unzip()
}

/// Asserts no two of `boxes` touch.
fn assert_apart(boxes: &[skia_safe::Rect], at: &str) {
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(!overlaps(a, b), "{at}: no two labels touch");
        }
    }
}

/// Whether `read` is `name` whole, or `name` with parts cut out where it
/// shows an ellipsis: its start with an ellipsis, or, for names cut so that
/// two read alike, its start, an ellipsis and its end, or a window of it
/// with an ellipsis on each cut side (ADR-010). At least one letter shows.
fn reads_as(read: &str, name: &str) -> bool {
    if read == name {
        return true;
    }
    let pieces: Vec<&str> = read.split('…').collect();
    if pieces.len() < 2 || pieces.iter().all(|p| p.trim().is_empty()) {
        return false;
    }
    // A right-to-left name reads from the right, so a cut at its logical
    // end draws the ellipsis at the logical start and keeps the name's
    // start (ADR-010); a trailing ellipsis keeps its end instead.
    let rtl = name.chars().find(|c| c.is_alphabetic()).is_some_and(|c| {
        matches!(
            c,
            '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}'
        )
    });
    let last = pieces.len() - 1;
    let leading = pieces[0].trim().is_empty();
    let trailing = pieces[last].trim().is_empty();
    let mut at = 0;
    for (k, piece) in pieces.iter().enumerate() {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        let starts = || name.starts_with(piece).then_some(0);
        let ends = || {
            name.ends_with(piece)
                .then(|| name.len() - piece.len())
                .filter(|&i| i >= at)
        };
        let found = if k == 0 {
            if rtl && trailing { ends() } else { starts() }
        } else if k == last {
            if rtl && leading { starts() } else { ends() }
        } else {
            name[at..].find(piece).map(|i| at + i)
        };
        let Some(i) = found else {
            return false;
        };
        at = i + piece.len();
    }
    true
}

/// `reads_as` accepts a name whole or cut with an ellipsis around the part
/// it keeps, and rejects an ellipsis with no readable part, a part the name
/// does not hold, a start the name does not open with, and parts that
/// overlap or run out of the name's order (ADR-010, ADR-139).
#[test]
fn reads_as_accepts_a_name_whole_or_cut_with_an_ellipsis() {
    for (read, name) in [
        ("Reve…", "Revenue"),
        ("Revenue…adjusted", "Revenue adjusted"),
        ("…growth…", "Revenue growth adjusted"),
        ("Revenue", "Revenue"),
    ] {
        assert!(reads_as(read, name), "{read:?} reads as {name:?}");
    }
    for (read, name) in [
        ("…", "Revenue"),
        ("……", "Revenue"),
        ("Revenue…again", "Revenue adjusted"),
        ("Profit…", "Revenue"),
        ("Revenue…venue", "Revenue"),
        ("Revenue…enue…", "Revenue growth"),
    ] {
        assert!(!reads_as(read, name), "{read:?} does not read as {name:?}");
    }
}

/// A right-to-left name's ellipsis draws on the side of its cut (ADR-010):
/// cut at its logical end, as `fit_end` draws it, the ellipsis comes first
/// and the name's start follows; cut at its logical start, as `fit_around`
/// draws a name kept from a word to its end, the name's end comes first and
/// the ellipsis follows. Cut in the middle, it keeps its start, an ellipsis
/// and its end.
#[test]
fn reads_as_accepts_a_right_to_left_name_cut_on_either_side() {
    let name = "المبيعات";
    assert!(
        reads_as("…المبي", name),
        "a right-to-left name cut at its logical end keeps its start after the ellipsis"
    );
    assert!(
        !reads_as("…عات", name),
        "a leading ellipsis on a right-to-left name does not keep its end"
    );
    assert!(
        reads_as("عات…", name),
        "a right-to-left name cut at its logical start keeps its end before the ellipsis"
    );
    assert!(
        !reads_as("المبي…", name),
        "a trailing ellipsis on a right-to-left name does not keep its start"
    );
    assert!(
        reads_as("الم…ات", name),
        "a right-to-left name cut in the middle keeps its start, an ellipsis and its end"
    );
}

/// Each waterfall column's name as drawn under it, with how many lines it
/// takes, checked to be one or two lines, whole or cut with an ellipsis,
/// with every label under a column and none touching another or leaving
/// the card (ADR-139).
fn names_under_columns(e: &Engine, s: &Scene, names: &[String], at: &str) -> Vec<(usize, String)> {
    let labels: Vec<&Item> = s.part(Part::AxisLabel).collect();
    let boxes: Vec<skia_safe::Rect> = labels.iter().map(|i| text_box(e, i)).collect();
    let columns: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
    assert_eq!(columns.len(), names.len(), "{at}: one column a step");
    let mut owned = 0;
    let mut drawn = Vec::new();
    for (k, (name, column)) in names.iter().zip(&columns).enumerate() {
        // The closing name may sit in from its column's centre to stay on
        // the card, still over its column.
        let closing = k + 1 == names.len();
        let cx = column.center_x();
        let mut lines: Vec<(f32, &str)> = labels
            .iter()
            .zip(&boxes)
            .filter(|(_, b)| {
                (b.center_x() - cx).abs() < 0.5 || (closing && b.left <= cx && cx <= b.right)
            })
            .map(|(i, b)| (b.top, i.text().unwrap()))
            .collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        owned += lines.len();
        let read = lines.iter().map(|(_, t)| *t).collect::<Vec<_>>().join(" ");
        assert!(
            (1..=2).contains(&lines.len()),
            "{at}: {name:?} is named under its own column in one or two lines, {read:?}"
        );
        assert!(
            reads_as(&read, name),
            "{at}: {name:?} reads whole or cut with an ellipsis, {read:?}"
        );
        drawn.push((lines.len(), read));
    }
    assert_eq!(owned, labels.len(), "{at}: every name sits under a column");
    for (i, a) in boxes.iter().enumerate() {
        assert!(
            a.left >= s.card.left && a.right <= s.card.right && a.bottom <= s.card.bottom,
            "{at}: {:?} stays on the card",
            labels[i].text()
        );
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            assert!(
                !overlaps(a, b),
                "{at}: {:?} and {:?} touch",
                labels[i].text(),
                labels[j].text()
            );
        }
    }
    drawn
}

/// A one-word closing name too wide for the most room beside the steps is
/// cut with an ellipsis there, never kept whole by leaving step names out
/// (ADR-139): the bill bridge closing on `Outstanding` at 320 px, and ten
/// steps closing on `Reconciliation` at 640 px, name every step.
#[test]
fn a_waterfall_closing_on_one_long_word_still_names_every_step() {
    let e = engine();
    let card = |steps: &[(&str, i64)], width: f32| {
        let rows: Vec<serde_json::Value> = steps
            .iter()
            .map(|(n, v)| serde_json::json!({"n": n, "v": v}))
            .collect();
        let names: Vec<String> = steps.iter().map(|(n, _)| (*n).to_string()).collect();
        let mut v = intent("waterfall", &serde_json::json!({"x": "n", "y": "v"}), &rows);
        v["total"] = steps.last().unwrap().0.into();
        (tiles_intent::parse(&v.to_string()).unwrap(), names, width)
    };
    // 120,000 + 41,000 + 9,000 - 12,000 - 5,000 is 153,000.
    let bill = card(
        &[
            ("Last month", 120_000),
            ("Compute", 41_000),
            ("Storage", 9_000),
            ("Reserved instances", -12_000),
            ("Egress", -5_000),
            ("Outstanding", 153_000),
        ],
        320.0,
    );
    // The ten steps add up to 100.
    let ledger = card(
        &[
            ("Opening", 60),
            ("Sales", 40),
            ("Refunds", -5),
            ("Fees", -3),
            ("Tax", -8),
            ("Payroll", -20),
            ("Rent", -10),
            ("Grants", 30),
            ("Interest", 6),
            ("Travel", 10),
            ("Reconciliation", 100),
        ],
        640.0,
    );
    for (intent, names, width) in [bill, ledger] {
        for &theme in Theme::all() {
            let opts = Options {
                width,
                theme,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            let at = format!("{} at {width} px, {theme:?}", names.last().unwrap());
            names_under_columns(&e, &s, &names, &at);
        }
    }
}

/// A waterfall from `steps`, each a name and a change, closing on a row
/// named `closing` that the intent's `total` names, and every column's name
/// in order.
fn closing_on(steps: &[(&str, i64)], closing: &str) -> (tiles_intent::Intent, Vec<String>) {
    let mut rows: Vec<serde_json::Value> = steps
        .iter()
        .map(|(n, v)| serde_json::json!({"n": n, "v": v}))
        .collect();
    let sum: i64 = steps.iter().map(|(_, v)| v).sum();
    rows.push(serde_json::json!({"n": closing, "v": sum}));
    let mut names: Vec<String> = steps.iter().map(|(n, _)| (*n).to_string()).collect();
    names.push(closing.to_string());
    let mut v = intent("waterfall", &serde_json::json!({"x": "n", "y": "v"}), &rows);
    v["total"] = closing.into();
    (tiles_intent::parse(&v.to_string()).unwrap(), names)
}

/// Step names that a narrow card cuts to the same text still each keep a
/// name under their own column (ADR-139): an eight-step bill whose names
/// share first letters, at 320 and 330 px, and steps sharing the start
/// `Revenue` at 360 px. Showing where alike names differ never costs a
/// step its name.
#[test]
fn a_waterfall_whose_names_cut_alike_still_names_every_step() {
    let e = engine();
    let bill = closing_on(
        &[
            ("Last month", 13),
            ("Compute", 14),
            ("Storage", -7),
            ("Reserved instances", 16),
            ("Support plan", 17),
            ("Egress", -7),
            ("Data transfer out", 19),
            ("Discounts", 20),
        ],
        "This month",
    );
    let revenue = closing_on(
        &[
            ("Revenue", 40),
            ("Revenue growth", 12),
            ("Revenue growth adjusted", -3),
            ("Revenue growth adjusted again", 5),
            ("End", -4),
        ],
        "Total",
    );
    for ((intent, names), widths) in [(bill, &[320.0, 330.0][..]), (revenue, &[360.0][..])] {
        for &width in widths {
            for &theme in Theme::all() {
                let opts = Options {
                    width,
                    theme,
                    ..Options::default()
                };
                let s = e.scene(&intent, &opts).unwrap();
                let at = format!("{} at {width} px, {theme:?}", names[0]);
                names_under_columns(&e, &s, &names, &at);
            }
        }
    }
}

/// The step before a closing name too wide for its column stays clear of
/// where that total is drawn, moved in from the card edge, rather than of
/// its column's centre: two steps sharing a long first word cut alike, and
/// the second shows where it differs from the first beside the total.
#[test]
fn a_waterfall_step_before_a_total_moved_in_from_the_edge_stays_clear() {
    let e = engine();
    let (intent, names) = closing_on(
        &[
            (
                "Donaudampfschifffahrtsgesellschaftswerkstatt Wasserwirtschaft",
                5,
            ),
            (
                "Donaudampfschifffahrtsgesellschaftswerkstatt initial installation still fits",
                5,
            ),
        ],
        "Donaudampfschifffahrtsgesellschaftsgesetz",
    );
    for &theme in Theme::all() {
        let opts = Options {
            width: 760.0,
            theme,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let at = format!("{} at 760 px, {theme:?}", names[1]);
        let drawn = names_under_columns(&e, &s, &names, &at);
        let cx = s.marks().map(rect).last().unwrap().center_x();
        let total: Vec<skia_safe::Rect> = s
            .part(Part::AxisLabel)
            .map(|i| text_box(&e, i))
            .filter(|b| b.left <= cx && cx <= b.right)
            .collect();
        assert!(
            !total.is_empty() && total.iter().all(|b| b.center_x() < cx - 0.5),
            "{at}: the total's name sits in from its column's centre, {:?}",
            drawn[2].1
        );
        let word = "Donaudampfschifffahrtsgesellschaftswerkstatt";
        assert!(
            !drawn[0].1.contains(word)
                && !drawn[1].1.contains(word)
                && drawn[1].0 == 1
                && drawn[1].1.contains('…')
                && drawn[1].1 != drawn[0].1
                && drawn[1].1.contains("ini"),
            "{at}: the step before the total is cut alike and shown apart on one line, {:?} beside {:?}",
            drawn[1],
            drawn[0]
        );
    }
}

/// Realistic bill line names for a waterfall's steps, some sharing a
/// first letter or a start.
const BILL_NAMES: [&str; 29] = [
    "Last month",
    "Compute",
    "Storage",
    "Support plan",
    "Reserved instances",
    "Egress",
    "Data transfer out",
    "Discounts",
    "Tax",
    "Licences",
    "Backups",
    "Monitoring",
    "Networking",
    "Load balancers",
    "Database",
    "Serverless functions",
    "Credits",
    "Refunds",
    "Savings plan",
    "Snapshots",
    "Logging",
    "DNS",
    "Content delivery",
    "Security",
    "Support tickets",
    "Consulting",
    "Storage tiering",
    "Currency adjustment",
    "Data transfer in",
];

/// Waterfall step names that share a start, as bridges' often do.
const SHARED_START_NAMES: [&str; 29] = [
    "Revenue",
    "Revenue growth",
    "Revenue growth adjusted",
    "Revenue growth adjusted again",
    "Cost",
    "Cost of sales",
    "Cost of sales adjusted",
    "Q1 actual",
    "Q1 forecast",
    "Q2 actual",
    "Q2 forecast",
    "Gross margin",
    "Gross margin adjusted",
    "Operating costs",
    "Operating costs one-off",
    "Marketing",
    "Marketing events",
    "Marketing online",
    "Payroll",
    "Payroll bonus",
    "Payroll tax",
    "Interest",
    "Interest received",
    "Interest paid",
    "Depreciation",
    "Depreciation of buildings",
    "Tax",
    "Tax credits",
    "Tax deferred",
];

/// From 6 to 29 steps, with realistic bill names and names that share a
/// start, every 10 px from 320 to 1280 px in every theme: wherever the
/// columns hold one letter and an ellipsis each, every step is named under
/// its own column, and at every width the closing name is drawn and no
/// label touches another or leaves the card (ADR-139).
#[test]
fn a_waterfall_names_every_step_wherever_its_columns_hold_a_letter() {
    let e = engine();
    let closings = [
        "This month",
        "Total",
        "Net",
        "December closing bill",
        "Outstanding",
    ];
    for pool in [&BILL_NAMES, &SHARED_START_NAMES] {
        for count in 6..=29 {
            let steps: Vec<(&str, i64)> = pool[..count]
                .iter()
                .zip(0_i64..)
                .map(|(n, i)| (*n, if i == 0 { 200 } else { (i * 7) % 23 - 11 }))
                .collect();
            let (intent, names) = closing_on(&steps, closings[count % closings.len()]);
            for width in (320..=1280).step_by(10) {
                for &theme in Theme::all() {
                    #[allow(clippy::cast_precision_loss)] // A card's width.
                    let opts = Options {
                        width: width as f32,
                        theme,
                        ..Options::default()
                    };
                    let s = e.scene(&intent, &opts).unwrap();
                    let at = format!("{count} steps from {:?} at {width} px, {theme:?}", names[0]);
                    let labels: Vec<&Item> = s.part(Part::AxisLabel).collect();
                    let Shape::Text { style, .. } = &labels[0].shape else {
                        panic!("{at}: a label is text");
                    };
                    let letter = names
                        .iter()
                        .filter_map(|n| n.trim().chars().next())
                        .map(|c| e.text_width(&format!("{c}…"), *style))
                        .fold(0.0, f32::max);
                    let columns: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
                    let pitch = columns
                        .windows(2)
                        .map(|w| w[1].center_x() - w[0].center_x())
                        .fold(f32::INFINITY, f32::min);
                    if pitch - 8.0 >= letter {
                        names_under_columns(&e, &s, &names, &at);
                        continue;
                    }
                    let boxes: Vec<skia_safe::Rect> =
                        labels.iter().map(|i| text_box(&e, i)).collect();
                    let total = columns.last().unwrap().center_x();
                    assert!(
                        boxes.iter().any(|b| b.left <= total && total <= b.right),
                        "{at}: the closing name is drawn"
                    );
                    for (i, a) in boxes.iter().enumerate() {
                        assert!(
                            a.left >= s.card.left && a.right <= s.card.right,
                            "{at}: {:?} stays on the card",
                            labels[i].text()
                        );
                        for b in &boxes[i + 1..] {
                            assert!(!overlaps(a, b), "{at}: two names touch");
                        }
                    }
                }
            }
        }
    }
}

/// A waterfall step cut to its least keeps its first whole character, a
/// Devanagari letter and its vowel sign, never the letter alone or only an
/// ellipsis (ADR-010, ADR-086): the bill bridge with a step named `किराया`,
/// rent, in its middle or before its total, at 280 to 640 px, is drawn as
/// `किराया`, `किरा…` or `कि…` wherever it is named.
#[test]
fn a_waterfall_step_cut_to_its_least_keeps_its_first_whole_character() {
    let e = engine();
    let rent = "किराया";
    let mut cut = 0;
    for count in 8..=20 {
        for at_rent in [count / 2, count - 1] {
            let steps: Vec<(&str, i64)> = BILL_NAMES[..count]
                .iter()
                .zip(0_i64..)
                .enumerate()
                .map(|(k, (n, i))| {
                    let n = if k == at_rent { rent } else { n };
                    (n, if i == 0 { 200 } else { (i * 7) % 23 - 11 })
                })
                .collect();
            let (intent, _) = closing_on(&steps, "Total");
            for width in (280..=640).step_by(10) {
                #[allow(clippy::cast_precision_loss)] // A card's width.
                let opts = Options {
                    width: width as f32,
                    ..Options::default()
                };
                let s = e.scene(&intent, &opts).unwrap();
                let at = format!("{count} steps, {rent} at {at_rent}, {width} px");
                let column = s.marks().map(rect).nth(at_rent).unwrap();
                let labels: Vec<&Item> = s
                    .part(Part::AxisLabel)
                    .filter(|i| (text_box(&e, i).center_x() - column.center_x()).abs() < 0.5)
                    .collect();
                let read: String = labels.iter().map(|i| i.text().unwrap()).collect();
                if read.is_empty() || read == rent {
                    continue;
                }
                cut += 1;
                assert!(
                    read.ends_with('…') && read.starts_with("कि"),
                    "{at}: {rent:?} keeps its first whole character, {read:?}"
                );
            }
        }
    }
    assert!(cut > 0, "some card cuts {rent:?}");
}

/// A waterfall of more steps than its columns can name, even cut to one
/// letter, thins the steps' names but always names its total, and an empty
/// step name draws. Where every step keeps a letter, the total's name may
/// instead be cut with an ellipsis.
#[test]
fn a_crowded_waterfall_thins_its_steps_but_names_its_total() {
    let e = engine();
    let rows: Vec<serde_json::Value> = (0..30)
        .map(|i| serde_json::json!({"n": if i == 3 { String::new() } else { format!("S{i}") }, "v": 10 - i}))
        .collect();
    let v = intent("waterfall", &serde_json::json!({"x": "n", "y": "v"}), &rows);
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in (320..=1200).step_by(40) {
        #[allow(clippy::cast_precision_loss)] // A card's width.
        let opts = Options {
            width: width as f32,
            ..Options::default()
        };
        let s = e.scene(&intent, &opts).unwrap();
        let labels: Vec<&Item> = s.part(Part::AxisLabel).collect();
        let boxes: Vec<skia_safe::Rect> = labels.iter().map(|i| text_box(&e, i)).collect();
        let total = s.marks().map(rect).last().unwrap();
        assert!(
            labels.iter().zip(&boxes).any(|(i, b)| {
                let read = i.text().unwrap_or_default();
                let cut = read.strip_suffix('…');
                (read == "Total" || cut.is_some_and(|c| !c.is_empty() && "Total".starts_with(c)))
                    && b.left <= total.center_x()
                    && total.center_x() <= b.right
            }),
            "{width} px: the total is named under its column, whole or its start with an ellipsis"
        );
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(!overlaps(a, b), "{width} px: two step names touch");
            }
        }
    }
}

/// A bill's bridge from last month to this month, made up, ending on the
/// closing total a person writes as its last row: 120,000 + 41,000 +
/// 9,000 - 12,000 - 5,000 is 153,000.
fn closing_bridge() -> Vec<serde_json::Value> {
    [
        ("Last month", 120_000),
        ("Compute", 41_000),
        ("Storage", 9_000),
        ("Reserved", -12_000),
        ("Egress", -5_000),
        ("This month", 153_000),
    ]
    .iter()
    .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
    .collect()
}

#[test]
fn a_waterfalls_closing_total_row_is_its_total_not_another_step() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mut v = intent("waterfall", &fields, &closing_bridge());
    v["unit"] = "usd".into();
    v["total"] = "This month".into();
    let s = scene_of(&v).unwrap();
    let values = texts(&s, Part::Value);
    assert_eq!(
        values.last().map(String::as_str),
        Some("$153,000"),
        "the row total names is the total, {values:?}"
    );
    assert!(
        !values
            .iter()
            .any(|t| t.contains("306,000") || t == "+$153,000"),
        "the closing total is neither a step nor added again, {values:?}"
    );
    let labels = texts(&s, Part::AxisLabel);
    assert!(
        labels.contains(&"This month".to_string()) && !labels.contains(&"Total".to_string()),
        "the total bar keeps the row's own name, {labels:?}"
    );
    let marks: Vec<&Item> = s.marks().collect();
    assert_eq!(marks.len(), 6, "five steps and one total bar");
    let total = marks[5];
    assert_eq!(
        total.emphasis,
        Emphasis::Muted,
        "the total is drawn as a total"
    );
    assert_eq!(total.datum, Some(5), "the total bar is the row's own mark");
    assert!(
        total.tip.as_deref().is_some_and(|t| t.contains("153,000")),
        "{:?}",
        total.tip
    );
    // The total stands from zero, as high as the last step ends.
    let step = rect(marks[4]);
    let bar = rect(total);
    assert!(
        (bar.top - step.bottom).abs() < 0.5 && (bar.bottom - rect(marks[0]).bottom).abs() < 0.5,
        "the total runs from zero to where the steps end, {bar:?} after {step:?}"
    );
    // A highlight that names the closing row colours its total bar.
    v["highlight"] = serde_json::json!(["This month"]);
    let s = scene_of(&v).unwrap();
    let total = s.marks().last().unwrap();
    assert!(
        total.highlighted && total.emphasis == Emphasis::Accent,
        "the named total takes the accent, {total:?}"
    );
    // A closing row rounded on its own (9.3 where the changes sum to 9.2)
    // is still the total, drawn once at the figure written.
    let bridge: Vec<serde_json::Value> = [
        ("Jun ARR", 8.2),
        ("New", 1.1),
        ("Expansion", 0.6),
        ("Contraction", -0.2),
        ("Churn", -0.5),
        ("Sep ARR", 9.3),
    ]
    .iter()
    .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
    .collect();
    let mut v = intent("waterfall", &fields, &bridge);
    v["total"] = "Sep ARR".into();
    let s = scene_of(&v).unwrap();
    let values = texts(&s, Part::Value);
    assert_eq!(values.last().map(String::as_str), Some("9.3"), "{values:?}");
    assert!(
        !values.iter().any(|t| t == "+9.3" || t == "18.5"),
        "a marked closing row is never doubled, {values:?}"
    );
    assert_eq!(s.marks().count(), 6, "five steps and one total bar");
    // A closing total above every running sum still stands inside the plot:
    // 153,000 over an opening 120,000 with no change between them.
    let rows = [&closing_bridge()[0], &closing_bridge()[5]].map(Clone::clone);
    let mut v = intent("waterfall", &fields, &rows);
    v["total"] = "This month".into();
    let s = scene_of(&v).unwrap();
    let bar = rect(s.marks().last().unwrap());
    assert!(
        bar.top >= s.plot.top - 0.5 && bar.bottom <= s.plot.bottom + 0.5,
        "the total bar stays inside the plot, {bar:?} in {:?}",
        s.plot
    );
    let step = rect(s.marks().next().unwrap());
    assert!(
        bar.top < step.top - 1.0,
        "153,000 stands taller than 120,000, {bar:?} beside {step:?}"
    );
    // With total false every row is a step, however its values add up.
    let quarters: Vec<serde_json::Value> = [("Q1", 1), ("Q2", 2), ("Q3", 3)]
        .iter()
        .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
        .collect();
    let mut v = intent("waterfall", &fields, &quarters);
    v["total"] = false.into();
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::Value), ["+1", "+2", "+3", "6"]);
    assert!(texts(&s, Part::AxisLabel).contains(&"Total".to_string()));
}

/// A closing total the steps miss by more than the figures' rounding still
/// draws as written, and the result says where the steps end; one within
/// rounding draws without a word.
#[test]
fn a_closing_total_the_steps_miss_is_noted() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |rows: &[serde_json::Value], total: &str| {
        let mut v = intent("waterfall", &fields, rows);
        v["total"] = total.into();
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        assert!(scene_of(&v).is_ok(), "the card still draws");
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    // 100 + 20 - 5 is 115, not 150.
    let notes = mended(
        &rows(&[
            ("Opening", 100.0),
            ("Price", 20.0),
            ("Volume", -5.0),
            ("Closing", 150.0),
        ]),
        "Closing",
    );
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
    // An opening 120,000 with no change between it and a closing 153,000.
    let notes = mended(
        &[closing_bridge()[0].clone(), closing_bridge()[5].clone()],
        "This month",
    );
    assert_eq!(
        notes,
        [
            "The steps do not add up to the total row \"This month\"; Tiles drew the total as \
             written."
        ]
    );
    // Six figures each rounded to 0.1 may miss their sum by 0.1.
    let notes = mended(
        &rows(&[
            ("Jun ARR", 8.2),
            ("New", 1.1),
            ("Expansion", 0.6),
            ("Contraction", -0.2),
            ("Churn", -0.5),
            ("Sep ARR", 9.3),
        ]),
        "Sep ARR",
    );
    assert!(notes.is_empty(), "{notes:?}");
    // A whole opening figure leaves the rounding at 0.1: 8.0 + 1.4 + 0.6 -
    // 0.5 is 9.5, well short of 12.0.
    let notes = mended(
        &rows(&[
            ("Opening", 8.0),
            ("New", 1.4),
            ("Expansion", 0.6),
            ("Churn", -0.5),
            ("Closing", 12.0),
        ]),
        "Closing",
    );
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
    assert_eq!(
        mended(&closing_bridge(), "This month"),
        Vec::<String>::new()
    );
}

/// A closing total counts its own rounding at its own decimals, so one written
/// more coarsely than its steps draws without a note where it is those steps'
/// end correctly rounded; only a miss past the steps' and the total's rounding
/// is noted.
#[test]
fn a_closing_total_written_coarser_than_its_steps_is_not_noted() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |rows: &[serde_json::Value], total: &str| {
        let mut v = intent("waterfall", &fields, rows);
        v["total"] = total.into();
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        assert!(scene_of(&v).is_ok(), "the card still draws");
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    // A closing total written to a tenth after steps written to a hundredth:
    // 8.24 + 1.13 + 0.62 - 0.24 - 0.51 is 9.24, which rounds to the 9.2 written.
    let notes = mended(
        &rows(&[
            ("Opening", 8.24),
            ("New", 1.13),
            ("Expansion", 0.62),
            ("Contraction", -0.24),
            ("Churn", -0.51),
            ("Closing", 9.2),
        ]),
        "Closing",
    );
    assert!(notes.is_empty(), "{notes:?}");
    // A whole closing total after steps written to a hundredth: the steps end
    // at 152.70, which rounds to the 153 written.
    let notes = mended(
        &rows(&[
            ("Opening", 120.04),
            ("New", 25.55),
            ("Expansion", 7.43),
            ("Contraction", -0.21),
            ("Churn", -0.11),
            ("Closing", 153.0),
        ]),
        "Closing",
    );
    assert!(notes.is_empty(), "{notes:?}");
    // Four whole steps may each be off by 0.5 and the total by 0.05: steps
    // ending at 118 may close at 119.5 or 120.0 without a note, not at 120.5.
    let whole = |closing: f64| {
        mended(
            &rows(&[
                ("Opening", 100.0),
                ("New", 20.0),
                ("Churn", -5.0),
                ("Other", 3.0),
                ("Closing", closing),
            ]),
            "Closing",
        )
    };
    for closing in [119.5, 120.0] {
        let notes = whole(closing);
        assert!(notes.is_empty(), "{closing}: {notes:?}");
    }
    let notes = whole(120.5);
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
}

/// A closing total row followed by a repeated label is judged at its own
/// row's decimals, and the card still draws the total as written.
#[test]
fn a_closing_total_before_a_repeated_row_is_judged_at_its_own_decimals() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |rows: &[serde_json::Value], total: &str| {
        let mut v = intent("waterfall", &fields, rows);
        v["total"] = total.into();
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        assert!(scene_of(&v).is_ok(), "the card still draws");
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    let shown = |rows: &[serde_json::Value]| {
        let mut v = intent("waterfall", &fields, rows);
        v["total"] = "Closing".into();
        texts(&scene_of(&v).unwrap(), Part::Value)
            .pop()
            .expect("the card shows its total")
    };
    // The steps end at 3.25, short of the closing total 4 by 0.75, past the
    // rounding of the steps and of the total's own row.
    let first = rows(&[("A", 1.0), ("B", 2.0), ("Closing", 4.0), ("A", 0.25)]);
    let notes = mended(&first, "Closing");
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
    assert_eq!(shown(&first), "4.00");
    // The steps end at 3.25, short of the closing total 3 by 0.25, within the
    // rounding of the steps and of the total's own row.
    let second = rows(&[("A", 1.0), ("B", 2.0), ("Closing", 3.0), ("A", 0.25)]);
    let notes = mended(&second, "Closing");
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(shown(&second), "3.00");
}

/// A closing label written on several rows is judged at the rounding of each
/// of its rows, and none of them counts as a step.
#[test]
fn a_closing_total_written_on_several_rows_is_judged_at_their_decimals() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |rows: &[serde_json::Value], total: &str| {
        let mut v = intent("waterfall", &fields, rows);
        v["total"] = total.into();
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        assert!(scene_of(&v).is_ok(), "the card still draws");
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    // The steps end at 3.3 and the closing total is 3.45, a miss of 0.15:
    // slack is 2 x 0.05 + 2 x 0.005 = 0.11, so the miss is noted.
    let notes = mended(
        &rows(&[("A", 1.1), ("B", 2.2), ("Closing", 2.5), ("Closing", 0.95)]),
        "Closing",
    );
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
    // The same closing rows in the other order give the same note.
    let notes = mended(
        &rows(&[("A", 1.1), ("B", 2.2), ("Closing", 0.95), ("Closing", 2.5)]),
        "Closing",
    );
    assert_eq!(
        notes,
        ["The steps do not add up to the total row \"Closing\"; Tiles drew the total as written."]
    );
    // The steps end at 3.3 and the closing total is 4, a miss of 0.7:
    // slack is 2 x 0.05 + 2 x 0.5 = 1.1, so no note comes.
    let notes = mended(
        &rows(&[("A", 1.1), ("B", 2.2), ("Closing", 2.0), ("Closing", 2.0)]),
        "Closing",
    );
    assert!(notes.is_empty(), "{notes:?}");
}

/// The note a waterfall's result carries when its last row is drawn as the
/// closing total because the rows before it add up to it.
const READ_NOTE: &str = "Tiles drew the last row as the closing total, since the rows before it \
                         add up to it; if it is one more step, send the chart again with total \
                         false.";

/// Without total, a last row the rows before it add up to is drawn as the
/// closing total, never as one more step under a Total of twice its value;
/// the result says so, and total false keeps it a step. Steps that add up
/// by chance are drawn as a closing total too, said in the same note.
#[test]
fn a_last_row_the_rows_before_add_up_to_is_drawn_as_the_closing_total() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |v: &serde_json::Value| {
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        assert_eq!(
            engine().read_notes(&tiles_intent::parse(&v.to_string()).unwrap()),
            i.notes,
            "tiles render prints what the MCP route notes"
        );
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    // The bill's bridge as written, with no total: 120,000 + 41,000 +
    // 9,000 - 12,000 - 5,000 is the 153,000 its last row says.
    let mut v = intent("waterfall", &fields, &closing_bridge());
    v["unit"] = "usd".into();
    let s = scene_of(&v).unwrap();
    let values = texts(&s, Part::Value);
    assert!(
        !values.iter().any(|t| t.contains("306,000")),
        "the closing total is never doubled, {values:?}"
    );
    assert_eq!(
        values,
        [
            "$120,000",
            "+$41,000",
            "+$9,000",
            "−$12,000",
            "−$5,000",
            "$153,000"
        ]
    );
    let labels = texts(&s, Part::AxisLabel);
    assert_eq!(labels.last().map(String::as_str), Some("This month"));
    assert!(!labels.contains(&"Total".to_string()), "{labels:?}");
    let total = s.marks().last().unwrap();
    assert_eq!(
        (total.emphasis, total.datum),
        (Emphasis::Muted, Some(5)),
        "the row's own mark, drawn as the total"
    );
    assert_eq!(
        s.marks().next().map(|m| m.emphasis),
        Some(Emphasis::Muted),
        "a total read from the values draws the first row as the total is (ADR-175)"
    );
    assert_eq!(mended(&v), [READ_NOTE]);
    // Named, it is the same card, without the note (ADR-175).
    let mut named = v.clone();
    named["total"] = "This month".into();
    let s = scene_of(&named).unwrap();
    assert_eq!(texts(&s, Part::Value), values);
    assert_eq!(s.marks().next().map(|m| m.emphasis), Some(Emphasis::Muted));
    assert_eq!(mended(&named), Vec::<String>::new());
    // Steps that add up by chance, 1 + 2 = 3, read the same way: the card
    // ends on 3, not 6, its first row unsigned and muted (ADR-175), and
    // the note tells the model how to say otherwise.
    let quarters = rows(&[("Q1", 1.0), ("Q2", 2.0), ("Q3", 3.0)]);
    let mut v = intent("waterfall", &fields, &quarters);
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::Value), ["1", "+2", "3"]);
    assert_eq!(s.marks().next().map(|m| m.emphasis), Some(Emphasis::Muted));
    assert_eq!(mended(&v), [READ_NOTE]);
    v["total"] = false.into();
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::Value), ["+1", "+2", "+3", "6"]);
    assert!(texts(&s, Part::AxisLabel).contains(&"Total".to_string()));
    assert_eq!(mended(&v), Vec::<String>::new());
    // Figures written to a tenth add up at a tenth: 8.2 + 1.1 + 0.6 - 0.2
    // - 0.5 is 9.2 to the last bit that counts.
    let tenths = rows(&[
        ("Jun ARR", 8.2),
        ("New", 1.1),
        ("Expansion", 0.6),
        ("Contraction", -0.2),
        ("Churn", -0.5),
        ("Sep ARR", 9.2),
    ]);
    let s = scene_of(&intent("waterfall", &fields, &tenths)).unwrap();
    assert_eq!(
        texts(&s, Part::Value).last().map(String::as_str),
        Some("9.2")
    );
    assert_eq!(s.marks().count(), 6);
}

/// Without total, every last row the rows before it do not add up to
/// exactly stays a step under the Total Tiles adds, and nothing is noted.
#[test]
fn a_last_row_the_rows_before_miss_stays_a_step() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mended = |v: &serde_json::Value| {
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        i.notes
    };
    let rows = |pairs: &[(&str, f64)]| -> Vec<serde_json::Value> {
        pairs
            .iter()
            .map(|(s, v)| serde_json::json!({"s": s, "v": v}))
            .collect()
    };
    // Every other last row stays a step, with the Total added and no note:
    // one that misses the sum, even by one whole unit or by 2 in 2.8
    // billion; a zero, which a Total draws as zero either way; and one with
    // a single row before it.
    let mut off = closing_bridge();
    off[5]["v"] = 153_001.into();
    for (case, rows) in [
        ("misses by one", off),
        (
            "3 - 1 + 2 is 4",
            rows(&[("Q1", 3.0), ("Q2", -1.0), ("Q3", 2.0), ("Q4", 5.0)]),
        ),
        (
            "rounded on its own",
            rows(&[
                ("Jun ARR", 8.2),
                ("New", 1.1),
                ("Expansion", 0.6),
                ("Contraction", -0.2),
                ("Churn", -0.5),
                ("Sep ARR", 9.3),
            ]),
        ),
        (
            "2 in 2.8 billion",
            rows(&[("A", 2.5e9), ("B", 3e8), ("C", 2_800_000_002.0)]),
        ),
        ("zero", rows(&[("A", 5.0), ("B", -5.0), ("C", 0.0)])),
        ("one row before", rows(&[("A", 5.0), ("B", 5.0)])),
    ] {
        let v = intent("waterfall", &fields, &rows);
        let s = scene_of(&v).unwrap();
        assert_eq!(
            texts(&s, Part::AxisLabel).last().map(String::as_str),
            Some("Total"),
            "{case}"
        );
        assert_eq!(s.marks().count(), rows.len() + 1, "{case}");
        assert_eq!(mended(&v), Vec::<String>::new(), "{case}");
    }
}

/// The name under a waterfall's last bar, its closing total or the Total
/// Tiles adds, is drawn at every width: a step's name gives way to it, and
/// it is never the name thinned out.
#[test]
fn a_waterfalls_closing_name_is_never_thinned_out() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let eng = engine();
    for closing in ["This month", "December closing bill"] {
        let mut rows = closing_bridge();
        rows[3]["s"] = "Reserved instances".into();
        rows[5]["s"] = closing.into();
        for total in [Some(closing), None, Some("")] {
            let mut v = intent("waterfall", &fields, &rows);
            match total {
                Some("") => v["total"] = false.into(),
                Some(t) => v["total"] = t.into(),
                None => {}
            }
            let name = if total == Some("") { "Total" } else { closing };
            let parsed = tiles_intent::parse(&v.to_string()).unwrap();
            for width in (320..=720).step_by(40).chain([576]) {
                #[allow(clippy::cast_precision_loss)] // A small width.
                let opts = Options {
                    width: width as f32,
                    ..Options::default()
                };
                let scene = eng.scene(&parsed, &opts).unwrap();
                let labels = texts(&scene, Part::AxisLabel);
                // The closing name's lines, wrapped or not, are drawn at its x.
                let at = |label: &Item| match &label.shape {
                    Shape::Text { x, y, .. } => (*x, *y),
                    _ => panic!("{label:?}"),
                };
                let items: Vec<&Item> = scene.part(Part::AxisLabel).collect();
                let x_last = items.last().map(|l| at(l).0);
                let last = items
                    .iter()
                    .filter(|l| x_last.is_some_and(|x| (at(l).0 - x).abs() < 0.5))
                    .map(|l| l.text().unwrap())
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(
                    last == name
                        || (last.ends_with('…') && name.starts_with(last.trim_end_matches('…'))),
                    "{closing:?}, total {total:?} at {width}: {labels:?}"
                );
                // Names side by side on one line do not touch.
                let mut boxes: Vec<(f32, f32, f32)> = items
                    .iter()
                    .map(|label| {
                        let Shape::Text {
                            x, y, text, style, ..
                        } = &label.shape
                        else {
                            panic!("{label:?}")
                        };
                        let half = eng.text_width(text, *style) / 2.0;
                        (*y, x - half, x + half)
                    })
                    .collect();
                boxes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
                assert!(
                    boxes
                        .windows(2)
                        .all(|pair| (pair[0].0 - pair[1].0).abs() > 0.5 || pair[0].2 <= pair[1].1),
                    "no two names touch at {width}: {labels:?}"
                );
            }
        }
    }
}

/// The bundle-size bridge: v2.3, four changes, v2.4.
fn bundle_bridge(tone: &str) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = [
        ("v2.3", 1840),
        ("chart lib", 212),
        ("icons", 38),
        ("tree-shaking", -96),
        ("lodash removed", -71),
        ("v2.4", 1923),
    ]
    .iter()
    .map(|(s, v)| serde_json::json!({"step": s, "kb": v}))
    .collect();
    serde_json::json!({
        "v": 1, "form": "waterfall", "title": "The bundle grew 83 KB from v2.3 to v2.4",
        "claim": {"kind": "change", "tone": tone},
        "fields": {"x": "step", "y": "kb"}, "data": {"rows": rows}
    })
}

/// A waterfall drawn to a closing total, named in `total` or read from the
/// values, draws its first row as the total is drawn: its figure unsigned
/// in ink, its bar in the total's muted colour. With no closing row the
/// first row is a signed step. Falls take a lighter tint of the accent
/// beside the rises' accent, and red only when the claim is bad (ADR-175,
/// K2).
#[test]
#[allow(clippy::too_many_lines)] // Bridge, movements and steps: every bar and figure of each.
fn a_waterfall_reads_its_opening_value_plainly_and_tints_its_falls() {
    let e = engine();
    let figures = ["1,840", "+212", "+38", "\u{2212}96", "\u{2212}71", "1,923"];
    for tone in ["good", "neutral", "bad"] {
        let mut named = bundle_bridge(tone);
        named["total"] = "v2.4".into();
        for (v, how) in [(named, "named"), (bundle_bridge(tone), "read")] {
            let s = scene_of(&v).unwrap();
            let pal = e.tokens().palette(s.theme);
            assert_eq!(
                texts(&s, Part::Value),
                figures,
                "{tone}, {how}: the first figure carries no sign"
            );
            let fall = if tone == "bad" {
                (Emphasis::Bad, pal.bad)
            } else {
                (Emphasis::Accent, pal.accent_tint())
            };
            let rise = (Emphasis::Accent, pal.accent);
            let muted = (Emphasis::Muted, pal.muted);
            let marks: Vec<(Emphasis, Rgba)> = s.marks().map(|m| (m.emphasis, m.color)).collect();
            assert_eq!(
                marks,
                [muted, rise, rise, fall, fall, muted],
                "{tone}, {how}: the first muted as the total, rises in the accent, falls tinted or red"
            );
            assert_ne!(
                pal.accent_tint(),
                pal.accent,
                "the tint is told from the accent"
            );
            let figures: Vec<(Emphasis, Rgba)> =
                s.part(Part::Value).map(|t| (t.emphasis, t.color)).collect();
            assert_eq!(
                (figures[0], figures[5]),
                ((Emphasis::Ink, pal.ink), (Emphasis::Ink, pal.ink)),
                "{tone}, {how}: the first figure in ink, as the total's"
            );
            // A fall's figure is written in the accent itself, not the tint,
            // which may sit under text contrast on the card; red on a bad claim.
            let fall_figure = if tone == "bad" {
                (Emphasis::Bad, pal.bad)
            } else {
                (Emphasis::Accent, pal.accent)
            };
            assert_eq!(
                (figures[3], figures[4]),
                (fall_figure, fall_figure),
                "{tone}, {how}: the falls' figures in the accent, or red"
            );
        }
    }
    // Movements to a closing row, named or read from the values: the first,
    // New, is drawn as the total is, unsigned and muted.
    let mut read = fixture("waterfall");
    read["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"movement": "Net new", "arr": 417}));
    let mut named = read.clone();
    named["total"] = "Net new".into();
    for (v, how) in [(named, "named"), (read, "read")] {
        let s = scene_of(&v).unwrap();
        let pal = e.tokens().palette(s.theme);
        assert_eq!(
            texts(&s, Part::Value),
            ["412", "+286", "\u{2212}94", "\u{2212}187", "417"],
            "{how}"
        );
        let first = s.marks().next().unwrap();
        assert_eq!(
            (first.emphasis, first.color),
            (Emphasis::Muted, pal.muted),
            "{how}: New is muted as the total"
        );
        let figure = s.part(Part::Value).next().unwrap();
        assert_eq!(
            (figure.emphasis, figure.color),
            (Emphasis::Ink, pal.ink),
            "{how}"
        );
    }
    // Steps with no closing row start from zero as changes: the first keeps
    // its sign and the rise's accent.
    let s = scene("waterfall");
    let pal = e.tokens().palette(s.theme);
    assert_eq!(texts(&s, Part::Value)[0], "+412");
    let first = s.marks().next().unwrap();
    assert_eq!(
        (first.emphasis, first.color),
        (Emphasis::Accent, pal.accent)
    );
    let figure = s.part(Part::Value).next().unwrap();
    assert_eq!(
        (figure.emphasis, figure.color),
        (Emphasis::Accent, pal.accent)
    );
    let falls: Vec<Rgba> = s.marks().skip(2).take(2).map(|m| m.color).collect();
    assert_eq!(
        falls,
        [pal.accent_tint(); 2],
        "a good quarter's falls are no red"
    );
    let fall_figures: Vec<(Emphasis, Rgba)> = s
        .part(Part::Value)
        .skip(2)
        .take(2)
        .map(|t| (t.emphasis, t.color))
        .collect();
    assert_eq!(
        fall_figures,
        [(Emphasis::Accent, pal.accent); 2],
        "Contraction and Churn are written in the accent, not the tint"
    );
}

/// A closing total named in `total` with one row before it still opens
/// with that row drawn as the total is: unsigned, in ink, on a muted bar
/// (ADR-175).
#[test]
fn a_waterfall_with_one_row_before_its_named_total_opens_with_it() {
    let e = engine();
    let one = serde_json::json!({
        "v": 1, "form": "waterfall", "title": "The bundle held at 1,840 KB from v2.3 to v2.4",
        "claim": {"kind": "change", "tone": "neutral"},
        "fields": {"x": "step", "y": "kb"}, "total": "v2.4",
        "data": {"rows": [{"step": "v2.3", "kb": 1840}, {"step": "v2.4", "kb": 1840}]}
    });
    let s = scene_of(&one).unwrap();
    let pal = e.tokens().palette(s.theme);
    assert_eq!(
        texts(&s, Part::Value),
        ["1,840", "1,840"],
        "one row before a named total"
    );
    let marks: Vec<(Emphasis, Rgba)> = s.marks().map(|m| (m.emphasis, m.color)).collect();
    let muted = (Emphasis::Muted, pal.muted);
    assert_eq!(
        marks,
        [muted, muted],
        "one row before a named total: both muted"
    );
    let first = s.part(Part::Value).next().unwrap();
    assert_eq!((first.emphasis, first.color), (Emphasis::Ink, pal.ink));
}

/// A waterfall's named step takes the accent, or red on a bad claim,
/// whichever way it moves; the other steps are grey, and the first row is
/// muted as the closing total is. The title names the step as written, so the
/// highlight holds on the model's route (K1, K2, ADR-175).
#[test]
fn a_waterfalls_named_step_alone_takes_the_accent() {
    let e = engine();
    for (tone, hl, row, title) in [
        (
            "good",
            "lodash removed",
            4,
            "With lodash removed the bundle still grew 83 KB from v2.3 to v2.4",
        ),
        (
            "bad",
            "chart lib",
            1,
            "The chart lib grew the bundle 212 KB from v2.3 to v2.4",
        ),
    ] {
        for named_total in [true, false] {
            let mut v = bundle_bridge(tone);
            v["title"] = title.into();
            v["highlight"] = serde_json::json!([hl]);
            if named_total {
                v["total"] = "v2.4".into();
            }
            let s = scene_of(&v).unwrap();
            let pal = e.tokens().palette(s.theme);
            let named = if tone == "bad" {
                (Emphasis::Bad, pal.bad)
            } else {
                (Emphasis::Accent, pal.accent)
            };
            for (i, m) in s.marks().enumerate() {
                let want = if m.highlighted {
                    named
                } else if i == 0 || i == 5 {
                    (Emphasis::Muted, pal.muted)
                } else {
                    (Emphasis::Grey, pal.grey)
                };
                assert_eq!(
                    (m.emphasis, m.color),
                    want,
                    "{tone}, {hl}, total named {named_total}: {m:?}"
                );
            }
            assert_eq!(s.marks().filter(|m| m.highlighted).count(), 1, "{hl}");
            let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
            e.mend(&mut intent);
            assert_eq!(intent.highlight, [hl], "the title names {hl}");
            for theme in [light(), dark()] {
                let opts = Options {
                    theme,
                    ..Options::default()
                };
                let s = e.scene(&intent, &opts).unwrap();
                let pal = e.tokens().palette(theme);
                let named = if tone == "bad" {
                    (Emphasis::Bad, pal.bad)
                } else {
                    (Emphasis::Accent, pal.accent)
                };
                let lit: Vec<(Option<usize>, Emphasis, Rgba)> = s
                    .marks()
                    .filter(|m| m.highlighted)
                    .map(|m| (m.datum, m.emphasis, m.color))
                    .collect();
                assert_eq!(
                    lit,
                    [(Some(row), named.0, named.1)],
                    "{theme:?}, {hl}, total named {named_total}: the named step alone"
                );
            }
        }
    }
}

/// The tint a waterfall's falls take keeps 3:1 against the card in every
/// theme the build carries, so a fall stays a mark that can be seen
/// (WCAG 1.4.11), and recedes from the accent toward the card (ADR-175).
#[test]
fn a_waterfalls_fall_tint_keeps_three_to_one_on_the_card_in_every_theme() {
    let e = engine();
    for &theme in Theme::all() {
        let pal = e.tokens().palette(theme);
        let tint = pal.accent_tint();
        let ratio = tint.contrast(pal.card);
        assert!(
            ratio >= 3.0,
            "{theme:?}: the fall tint is {ratio:.2}:1 on the card"
        );
        assert_ne!(
            tint, pal.accent,
            "{theme:?}: the tint is told from the accent"
        );
        let accent = pal.accent.contrast(pal.card);
        assert!(
            ratio < accent,
            "{theme:?}: the fall tint, {ratio:.2}:1, recedes toward the card from the accent's {accent:.2}:1"
        );
    }
}

/// A closing total row whose x value is a number is named by that number.
#[test]
fn a_numeric_total_names_a_numeric_closing_row() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let rows = [
        serde_json::json!({"s": 2023, "v": 100}),
        serde_json::json!({"s": "Price", "v": 20}),
        serde_json::json!({"s": 2024, "v": 120}),
    ];
    let mut v = intent("waterfall", &fields, &rows);
    v["total"] = 2024.into();
    let s = scene_of(&v).unwrap();
    let labels = texts(&s, Part::AxisLabel);
    assert!(
        labels.contains(&"2024".to_string()) && !labels.contains(&"Total".to_string()),
        "{labels:?}"
    );
    assert_eq!(
        texts(&s, Part::Value),
        ["100", "+20", "120"],
        "the first figure is unsigned (ADR-175)"
    );
    assert_eq!(
        s.marks().next().map(|m| m.emphasis),
        Some(Emphasis::Muted),
        "and muted, as the total is"
    );
}

/// A total naming a row that is not last, or no row, is refused: the steps
/// would add up to another figure than the total drawn.
#[test]
fn a_closing_total_must_name_a_waterfalls_last_row() {
    let fields = serde_json::json!({"x": "s", "y": "v"});
    let mut v = intent("waterfall", &fields, &closing_bridge());
    v["total"] = "Compute".into();
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "total: \"Compute\" is not the last row; put the closing total row last and name its x \
         value exactly, or drop total"
    );
    v["total"] = "Next month".into();
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "total: \"Next month\" occurs in no row of s that holds a number; put the closing total \
         row last and name its x value exactly, or drop total"
    );
    // Another form refuses a closing total, and the MCP route leaves it out
    // with a note.
    let mut v = fixture("column");
    v["total"] = "W3".into();
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "total: form column draws no closing total; drop total, or use waterfall or table"
    );
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.total, None);
    assert!(
        intent
            .notes
            .contains(&"Form column draws no closing total, so Tiles left total out.".into())
    );
}

#[test]
fn a_big_number_counts_months_ago_from_its_first_to_its_last_period() {
    let quarters: Vec<serde_json::Value> = ["2025-01", "2025-04", "2025-07", "2025-10", "2026-01"]
        .iter()
        .enumerate()
        .map(|(i, m)| serde_json::json!({"m": m, "v": 100 + i}))
        .collect();
    let mut gap: Vec<serde_json::Value> = (1..=13)
        .map(|i| {
            let (y, m) = (2025 + (i - 1) / 12, (i - 1) % 12 + 1);
            serde_json::json!({"m": format!("{y}-{m:02}"), "v": 100 + i})
        })
        .collect();
    gap[5]["v"] = serde_json::Value::Null;
    for rows in [quarters, gap] {
        let v = intent(
            "big-number",
            &serde_json::json!({"x": "m", "y": "v"}),
            &rows,
        );
        let s = scene_of(&v).unwrap();
        assert_eq!(texts(&s, Part::AxisLabel), ["12 months ago"]);
    }
}

fn target_bar(s: &Scene) -> (Vec<&Item>, Vec<&Item>) {
    let track = s
        .part(Part::Guide)
        .filter(|g| g.emphasis == Emphasis::Track)
        .collect();
    let fill = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .collect();
    (track, fill)
}

#[test]
fn a_big_number_with_a_target_fills_a_bar_by_its_share_of_it() {
    let s = scene("big-number");
    let (track, fill) = target_bar(&s);
    assert_eq!((track.len(), fill.len()), (1, 1), "one track, one fill");
    let (track, fill) = (rect(track[0]), rect(fill[0]));
    assert!((track.height() - 6.0).abs() < 0.01, "a 6 px track");
    assert!((track.left - fill.left).abs() < 0.01 && (track.top - fill.top).abs() < 0.01);
    // The fixture's last 4.82M of the 5.00M target.
    assert!(
        (fill.width() - track.width() * 4.82 / 5.0).abs() < 0.5,
        "the fill is the share of target"
    );
    assert_eq!(
        s.marks()
            .find(|m| matches!(m.shape, Shape::Rect { .. }))
            .unwrap()
            .emphasis,
        Emphasis::Accent
    );
    let line = s
        .marks()
        .find_map(|m| match &m.shape {
            Shape::Line { points, .. } => Some(points.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        line.iter().all(|p| p.1 > track.bottom),
        "the sparkline runs under the bar"
    );
    let mut v = fixture("big-number");
    v["claim"]["tone"] = "bad".into();
    let s = scene_of(&v).unwrap();
    assert_eq!(
        target_bar(&s).1[0].emphasis,
        Emphasis::Bad,
        "red for a bad tone"
    );

    let mut v = fixture("big-number");
    v["fields"].as_object_mut().unwrap().remove("target");
    let s = scene_of(&v).unwrap();
    let (track, fill) = target_bar(&s);
    assert!(track.is_empty() && fill.is_empty(), "no target, no bar");
}

/// A big number's target bar ends where its sparkline ends, at every
/// width: the track takes the sparkline's reach, not the full width. With
/// too few rows for a sparkline, the track keeps the full width.
#[test]
fn a_big_number_target_bar_ends_where_its_sparkline_ends() {
    let e = engine();
    let mut two = fixture("big-number");
    two["data"]["rows"].as_array_mut().unwrap().drain(..5);
    let (full, two) = (
        tiles_intent::parse(&fixture("big-number").to_string()).unwrap(),
        tiles_intent::parse(&two.to_string()).unwrap(),
    );
    for width in [432.0, 640.0, 856.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let s = e.scene(&full, &opts).unwrap();
        let track = rect(target_bar(&s).0[0]);
        let end = s
            .marks()
            .find_map(|m| match &m.shape {
                Shape::Line { points, .. } => points.last().copied(),
                _ => None,
            })
            .unwrap();
        assert!(
            (track.right - end.0).abs() < 0.01,
            "at {width} px the track ends at {} and the sparkline at {}",
            track.right,
            end.0
        );
        let s = e.scene(&two, &opts).unwrap();
        assert!(
            s.marks().all(|m| !matches!(m.shape, Shape::Line { .. })),
            "two rows draw no sparkline"
        );
        let bare = rect(target_bar(&s).0[0]);
        assert!(
            bare.right > track.right + 1.0,
            "at {width} px with no sparkline the track runs the full width"
        );
    }
}

/// T6: a big number under 10,000 is written in full, with its change and
/// in its tooltip, alone and as a scorecard among others; from 10,000 it
/// takes the thousands step.
#[test]
fn t6_a_big_number_under_ten_thousand_is_written_in_full() {
    let e = engine();
    let card = |rows: [u32; 3]| {
        serde_json::json!({
            "v": 1, "form": "big-number", "title": "Active customers",
            "claim": { "kind": "trend", "tone": "good" },
            "fields": { "x": "month", "y": "customers" },
            "data": { "rows": [
                { "month": "Oct", "customers": rows[0] },
                { "month": "Nov", "customers": rows[1] },
                { "month": "Dec", "customers": rows[2] }
            ] }
        })
    };
    let cases = [
        ([1_176, 1_231, 1_284], "1,284", "+53 (+4.3%)"),
        ([9_400, 10_200, 9_999], "9,999", "\u{2212}201 (\u{2212}2%)"),
        ([11_760, 12_310, 12_840], "12.8K", "+0.53K (+4.3%)"),
    ];
    for (rows, number, change) in cases {
        let intent = tiles_intent::parse(&card(rows).to_string()).unwrap();
        let alone = e.scene(&intent, &Options::default()).unwrap();
        let among = tiles_engine::Align {
            compact: true,
            among: true,
            ..tiles_engine::Align::default()
        };
        let compact = e
            .scene_aligned(&intent, &Options::default(), among)
            .unwrap();
        for (how, scene) in [("alone", &alone), ("among others", &compact)] {
            let values = texts(scene, Part::Value);
            assert_eq!(values[0], number, "T6: the big number {how}: {values:?}");
            let tip = scene.items.iter().find_map(|i| i.tip.as_deref()).unwrap();
            assert_eq!(
                tip_value(tip, "customers").as_deref(),
                Some(number),
                "T6: the big number's tooltip {how}"
            );
        }
        let values = texts(&compact, Part::Value);
        assert_eq!(values[1], change, "T6: its change: {values:?}");
    }
}

/// A scorecard among others may be a tile narrower than a card (ADR-204):
/// as narrow as its number, its change and its target each need on a line
/// of their own, what the change is against written under it, and no
/// narrower than 160 px. Every line of text then ends inside the tile.
#[test]
fn a_scorecard_among_others_is_a_tile_as_narrow_as_its_lines() {
    let e = engine();
    let among = tiles_engine::Align {
        compact: true,
        among: true,
        ..tiles_engine::Align::default()
    };
    let card = |unit: Option<&str>, rows: [f64; 3]| {
        let mut v = serde_json::json!({
            "v": 1, "form": "big-number", "title": "MRR reached its highest in December",
            "claim": { "kind": "trend", "tone": "good" },
            "fields": { "x": "month", "y": "mrr" },
            "data": { "rows": [
                { "month": "Oct", "mrr": rows[0] },
                { "month": "Nov", "mrr": rows[1] },
                { "month": "Dec", "mrr": rows[2] }
            ] }
        });
        if let Some(unit) = unit {
            v["unit"] = unit.into();
        }
        tiles_intent::parse(&v.to_string()).unwrap()
    };
    let at = |intent: &tiles_intent::Intent, width: f32| {
        let opts = Options {
            width,
            ..Options::default()
        };
        e.scene_aligned(intent, &opts, among)
    };
    // (x, baseline, right end) of each value line.
    let value_lines = |s: &Scene| -> Vec<(String, f32, f32, f32)> {
        s.items
            .iter()
            .filter(|i| i.part == Part::Value)
            .filter_map(|i| match &i.shape {
                Shape::Text {
                    text, x, y, style, ..
                } => Some((text.clone(), *x, *y, x + e.text_width(text, *style))),
                _ => None,
            })
            .collect()
    };
    let short = card(Some("usd"), [384_400.0, 398_200.0, 412_000.0]);
    let long = card(None, [1_021_176.0, 1_106_231.0, 1_234_284.5]);
    let (narrow, wide) = (
        e.tile_width(&short, &Options::default()).unwrap(),
        e.tile_width(&long, &Options::default()).unwrap(),
    );
    assert!(
        (tiles_engine::MIN_TILE..tiles_engine::MIN_WIDTH).contains(&narrow),
        "a short number's tile is narrower than a card: {narrow}"
    );
    assert!(
        wide > narrow,
        "a longer change asks for more: {wide} > {narrow}"
    );
    for (intent, least) in [(&short, narrow), (&long, wide)] {
        let tile = at(intent, least).unwrap();
        let lines = value_lines(&tile);
        // The number, its change, and under it what the change is against.
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[2].0, "vs Nov");
        assert!(
            (lines[2].1 - lines[1].1).abs() < 0.01 && lines[2].2 > lines[1].2 + 10.0,
            "what the change is against stands under it: {lines:?}"
        );
        let inner = least - lines[0].1;
        for (text, _, _, end) in &lines {
            assert!(*end <= inner + 0.5, "{text:?} ends at {end} of {inner}");
        }
        // One pixel narrower and a line would not be whole.
        let widest = lines.iter().map(|l| l.3).fold(0.0, f32::max);
        assert!(
            widest > inner - 1.5 || (least - tiles_engine::MIN_TILE).abs() < 0.01,
            "the tile is no wider than its widest line needs: {widest} of {inner}"
        );
    }
    // At a card's width the comparison stays beside the change.
    let card_wide = at(&short, tiles_engine::MIN_WIDTH).unwrap();
    let lines = value_lines(&card_wide);
    assert_eq!(lines[2].0, " vs Nov");
    assert!(
        (lines[2].2 - lines[1].2).abs() < 0.01 && lines[2].1 > lines[1].1,
        "beside the change at a card's width: {lines:?}"
    );
    // A tile is taller by that one line, and no more.
    let tile = at(&short, narrow).unwrap();
    assert!(
        tile.height > card_wide.height && tile.height < card_wide.height + 40.0,
        "{} against {}",
        tile.height,
        card_wide.height
    );
    // Under the least tile nothing is drawn, and only a scorecard among
    // others is a tile: alone, or any other form, keeps the card's least.
    assert!(at(&short, tiles_engine::MIN_TILE - 1.0).is_err());
    let opts = Options {
        width: narrow,
        ..Options::default()
    };
    assert!(e.scene(&short, &opts).is_err());
    let column = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    assert!(e.scene_aligned(&column, &opts, among).is_err());
    assert!(e.tile_width(&column, &Options::default()).is_err());
}

/// A scorecard's comparison among others is cut to the room it has, keeping
/// the words `vs ` and two letters of the period's name before the ellipsis,
/// and left out where even those do not fit (ADR-204).
#[test]
fn a_scorecards_comparison_is_cut_to_its_width_never_past_the_edge() {
    let e = engine();
    let among = tiles_engine::Align {
        compact: true,
        among: true,
        ..tiles_engine::Align::default()
    };
    let v = serde_json::json!({
        "v": 1, "form": "big-number", "title": "MRR reached its highest in December",
        "claim": { "kind": "trend", "tone": "good" },
        "fields": { "x": "month", "y": "mrr" },
        "data": { "rows": [
            { "month": "October 2026 (restated)", "mrr": 1.0 },
            { "month": "November 2026 (restated)", "mrr": 2.0 },
            { "month": "December 2026 (preliminary)", "mrr": 4.0 }
        ] }
    });
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let at = |width: f32| {
        let opts = Options {
            width,
            ..Options::default()
        };
        e.scene_aligned(&intent, &opts, among)
    };
    // (text, x, baseline, right end) of each value line.
    let value_lines = |s: &Scene| -> Vec<(String, f32, f32, f32)> {
        s.items
            .iter()
            .filter(|i| i.part == Part::Value)
            .filter_map(|i| match &i.shape {
                Shape::Text {
                    text, x, y, style, ..
                } => Some((text.clone(), *x, *y, x + e.text_width(text, *style))),
                _ => None,
            })
            .collect()
    };
    let style = tiles_engine::text::Style::new(e.tokens().text.delta_size, 400).tabular();
    for width in 160_u16..=640 {
        let px = f32::from(width);
        let Ok(scene) = at(px) else {
            continue;
        };
        let lines = value_lines(&scene);
        let inner = px - lines[0].1;
        for (text, _, _, end) in &lines {
            assert!(
                *end <= inner + 0.5,
                "at {width} px, {text:?} ends at {end} of {inner}"
            );
        }
        let comparison = lines.iter().find(|l| l.0.trim_start().starts_with("vs "));
        let under = px < tiles_engine::MIN_WIDTH;
        let start = if under { lines[0].1 } else { lines[1].3 };
        let room = inner - start;
        let nov_fits = e.text_width("vs Nov…", style) <= room;
        if width == 280 || nov_fits {
            assert!(
                comparison.is_some(),
                "at {width} px the comparison is drawn: {lines:?}"
            );
        }
        if let Some((text, _, _, _)) = comparison {
            let shown = text.trim_start();
            if shown != "vs November 2026 (restated)" {
                assert!(
                    shown.ends_with('…'),
                    "at {width} px the comparison is cut with an ellipsis: {text:?}"
                );
                let kept = shown
                    .strip_prefix("vs ")
                    .unwrap()
                    .strip_suffix('…')
                    .unwrap();
                let letters = kept.chars().take_while(|c| c.is_alphabetic()).count();
                assert!(
                    letters >= 2,
                    "at {width} px the comparison keeps two letters of the name: {text:?}"
                );
            }
        }
        if width == 640 {
            let (text, x, y, _) = comparison.expect("the comparison beside the change at 640");
            assert_eq!(text, " vs November 2026 (restated)");
            assert!(
                *x > lines[1].1 && (*y - lines[1].2).abs() < 0.01,
                "at 640 px the comparison stands beside the change: {lines:?}"
            );
        }
    }
}

#[test]
fn a_dumbbell_legend_keys_the_second_period_in_the_accent_its_dots_take() {
    let rows: Vec<serde_json::Value> = [
        ("Billing", 46, 18),
        ("Tech", 30, 31),
        ("Sales", 22, 23),
        ("Account", 25, 24),
    ]
    .iter()
    .map(|(k, a, b)| serde_json::json!({"k": k, "before": a, "after": b}))
    .collect();
    let mut v = intent(
        "dumbbell",
        &serde_json::json!({"x": "k", "lo": "before", "hi": "after"}),
        &rows,
    );
    v["claim"]["tone"] = "bad".into();
    v["highlight"] = serde_json::json!(["Billing"]);
    let s = scene_of(&v).unwrap();
    let swatches: Vec<&Item> = s
        .part(Part::Legend)
        .filter(|i| i.text().is_none())
        .collect();
    assert_eq!(swatches.len(), 2, "no row has room, so a legend");
    assert_eq!(
        swatches[1].emphasis,
        Emphasis::Accent,
        "M10: keyed as most second dots are drawn"
    );
}

#[test]
fn a_dumbbell_names_its_periods_only_where_they_stay_on_the_card() {
    let e = engine();
    let rows = [
        serde_json::json!({"k": "A", "start": 10, "after_launch_week": 60}),
        serde_json::json!({"k": "B", "start": 20, "after_launch_week": 25}),
    ];
    let v = intent(
        "dumbbell",
        &serde_json::json!({"x": "k", "lo": "start", "hi": "after_launch_week"}),
        &rows,
    );
    let s = scene_of(&v).unwrap();
    for name in s.part(Part::Legend).filter(|i| i.text().is_some()) {
        let b = text_box(&e, name);
        assert!(
            b.left >= s.card.left && b.right <= s.card.right,
            "M10: {:?} stays on the card",
            name.text()
        );
    }
}

/// Pi's model sent its highlight as text holding a list
/// (`"highlight":"[\"W3\"]"`); the card highlights what the list names on
/// the first call, and the result says how Tiles read it, not that the
/// highlight named nothing.
#[test]
fn a_highlight_text_holding_a_list_highlights_on_the_first_call() {
    let engine = engine();
    let mut v = fixture("column");
    let x = v["fields"]["x"].as_str().unwrap().to_string();
    let label = v["data"]["rows"][1][&x].as_str().unwrap().to_string();
    v["highlight"] = serde_json::json!([label]).to_string().into();
    v["title"] = format!("Signups dipped in {label}").into();
    v["note"] = "Launch week".into();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine.mend(&mut intent);
    assert_eq!(intent.highlight, [label.as_str()]);
    assert_eq!(intent.note.as_deref(), Some("Launch week"));
    assert_eq!(
        intent.notes,
        ["Tiles read the highlight text as the list it holds."]
    );
    assert!(engine.scene(&intent, &Options::default()).is_ok());
}

/// A category labelled like a closed bin, `[10, 20]`, sent alone as text
/// is that bin: the card colours it and carries the note, the same as the
/// label sent in a list, and colours no bar whose value is 10 or 20.
#[test]
fn a_highlight_text_that_names_a_category_highlights_that_category() {
    let engine = engine();
    let bins = serde_json::json!({
        "v": 1,
        "form": "column",
        "title": "Most tickets close in [10, 20] minutes, a few in []",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "bin", "y": "tickets" },
        "note": "The busy bin",
        "data": { "rows": [
            { "bin": "[0, 10]", "tickets": 10 },
            { "bin": "[10, 20]", "tickets": 4 },
            { "bin": "[20, 30]", "tickets": 20 },
            { "bin": "[]", "tickets": 2 }
        ] }
    });
    let one = "Tiles read highlight as a list of one value.";
    for (sent, want, notes) in [
        (serde_json::json!("[10, 20]"), "[10, 20]", vec![one]),
        (serde_json::json!("[]"), "[]", vec![one]),
        (serde_json::json!(["[10, 20]"]), "[10, 20]", vec![]),
    ] {
        let mut v = bins.clone();
        v["highlight"] = sent.clone();
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        engine.mend(&mut intent);
        assert_eq!(intent.highlight, [want], "{sent}");
        assert_eq!(intent.note.as_deref(), Some("The busy bin"), "{sent}");
        assert_eq!(intent.notes, notes, "{sent}");
        assert!(engine.scene(&intent, &Options::default()).is_ok());
    }
}

/// A card titled `title` with `highlight`, one series of four weeks on a
/// column chart, or with `series` three regions on a multi-line chart,
/// mended as the chart tool mends it: its intent and its scene.
fn titled(title: &str, highlight: &[&str], series: bool) -> (tiles_intent::Intent, Scene) {
    let engine = engine();
    let mut rows = Vec::new();
    for (w, week) in ["W1", "W2", "W3", "W4"].iter().enumerate() {
        if series {
            for (r, region) in ["North", "South", "East"].iter().enumerate() {
                rows.push(
                    serde_json::json!({"week": week, "region": region, "n": 100 + 10 * w + r}),
                );
            }
        } else {
            rows.push(serde_json::json!({"week": week, "n": 400 - 20 * w}));
        }
    }
    let (form, fields) = if series {
        (
            "multi-line",
            serde_json::json!({"x": "week", "y": "n", "series": "region"}),
        )
    } else {
        ("column", serde_json::json!({"x": "week", "y": "n"}))
    };
    let mut v = intent(form, &fields, &rows);
    v["title"] = title.into();
    v["highlight"] = serde_json::json!(highlight);
    let mut i = tiles_intent::parse(&v.to_string()).unwrap();
    engine.mend(&mut i);
    let s = engine.scene(&i, &Options::default()).unwrap();
    (i, s)
}

/// K1 (21 Dec 2026): a highlight is a claim the title makes about
/// the items it names. Highlighted labels the title names, as written,
/// ignoring case unless short, as whole words, keep the accent; one or
/// several.
#[test]
fn k1_a_highlight_the_title_names_is_kept() {
    let (i, s) = titled("Signups dropped in W3", &["W3"], false);
    assert_eq!(i.highlight, ["W3"], "K1");
    assert!(i.notes.is_empty(), "K1: {:?}", i.notes);
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "K1: W3's column alone is named");
    assert!(
        s.marks()
            .all(|m| (m.emphasis == Emphasis::Accent) == m.highlighted),
        "K1: the accent on W3 alone"
    );
    // Several named; a label of two characters only in its own case.
    let (i, s) = titled("W2 and W4 beat every other week", &["W2", "W4"], false);
    assert_eq!(i.highlight, ["W2", "W4"], "K1");
    assert!(i.notes.is_empty(), "K1: {:?}", i.notes);
    assert_eq!(s.marks().filter(|m| m.highlighted).count(), 2, "K1");
    // A named series on several lines keeps the accent too.
    let (i, s) = titled("north leads every week", &["North"], true);
    assert_eq!(i.highlight, ["North"], "K1");
    assert!(
        s.marks()
            .any(|m| m.highlighted && m.emphasis == Emphasis::Accent)
    );
}

/// K1: a plain trend or overview title names no item, so its highlight is
/// dropped and the card draws as an overview: one series every mark in the
/// accent (K3), several series each in its own category colour. The result
/// says why.
#[test]
fn k1_a_highlight_the_title_does_not_name_is_dropped() {
    let (i, s) = titled("Weekly signups", &["W3"], false);
    assert!(i.highlight.is_empty(), "K1: {:?}", i.highlight);
    assert_eq!(
        i.notes,
        [
            "The title names no highlighted value (\"W3\"), so Tiles drew the card without a \
             highlight; highlight only the items a title's claim names."
        ]
    );
    for (k, m) in s.marks().enumerate() {
        assert_eq!(
            m.emphasis,
            Emphasis::Series(k),
            "K1, ADR-240: each column takes its own category colour"
        );
        assert!(!m.highlighted, "K1: no column is named");
    }
    let (i, s) = titled("Signups by region", &["North", "East"], true);
    assert!(i.highlight.is_empty(), "K1: {:?}", i.highlight);
    assert_eq!(i.notes.len(), 1, "{:?}", i.notes);
    assert!(
        i.notes[0].contains("(\"North\", \"East\")"),
        "{:?}",
        i.notes
    );
    let mut series: Vec<usize> = Vec::new();
    for m in s.marks() {
        let Emphasis::Series(k) = m.emphasis else {
            panic!("K1: {:?} mark on an overview of three lines", m.emphasis);
        };
        assert!(!m.highlighted, "K1");
        if !series.contains(&k) {
            series.push(k);
        }
    }
    assert_eq!(series.len(), 3, "K1: each line its own category colour");
}

/// K1: a value the call sent is read as its row's category, and a title
/// that states that value names the row, so "Signups fell to 360" keeps the
/// column holding 360; a title that states neither drops it.
#[test]
fn k1_a_value_the_title_states_keeps_its_row() {
    let value = "Highlight \"360\" is a value, not a category, so Tiles highlighted the row it \
                 is in.";
    let (i, s) = titled("Signups fell to 360", &["360"], false);
    assert_eq!(i.highlight, ["W3"], "K1");
    assert_eq!(i.notes, [value]);
    assert_eq!(s.marks().filter(|m| m.highlighted).count(), 1, "K1");
    // Its row then left out, no note says Tiles highlighted it.
    let (i, s) = titled("Signups fell", &["360"], false);
    assert!(i.highlight.is_empty(), "K1: {:?}", i.highlight);
    assert_eq!(i.notes.len(), 1, "{:?}", i.notes);
    assert!(i.notes[0].starts_with("The title names no highlighted value (\"360\")"));
    assert!(s.marks().all(|m| !m.highlighted), "K1");
    // The same week sent as its label and as its value, in either order, is
    // one item the title names by its value: kept, and no note says it went.
    for highlight in [["W3", "360"], ["360", "W3"]] {
        let (i, s) = titled("Signups fell to 360", &highlight, false);
        assert_eq!(i.highlight, ["W3"], "K1 {highlight:?}");
        assert_eq!(i.notes, [value], "K1 {highlight:?}");
        assert_eq!(s.marks().filter(|m| m.highlighted).count(), 1, "K1");
    }
    // Named by neither, the week goes once, quoting both texts sent.
    let (i, _) = titled("Signups fell", &["W3", "360"], false);
    assert!(i.highlight.is_empty(), "K1: {:?}", i.highlight);
    assert_eq!(i.notes.len(), 1, "{:?}", i.notes);
    assert!(
        i.notes[0].starts_with("The title names no highlighted value (\"W3\", \"360\")"),
        "{:?}",
        i.notes
    );
}

/// `highlight` kept on a column of the periods `labels`, titled `title`,
/// as the chart tool mends it.
fn periods_kept(labels: &[&str], title: &str, highlight: &[&str]) -> Vec<String> {
    let rows: Vec<serde_json::Value> = labels
        .iter()
        .enumerate()
        .map(|(n, p)| serde_json::json!({"period": p, "orders": 100 + n}))
        .collect();
    let mut v = intent(
        "column",
        &serde_json::json!({"x": "period", "y": "orders"}),
        &rows,
    );
    v["title"] = title.into();
    v["highlight"] = serde_json::json!(highlight);
    let mut i = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut i);
    i.highlight
}

/// K1 (21 Dec 2026): a title names a date period, as Omni and
/// warehouse sources write it, by its month's name, full or three-letter,
/// or its quarter, as a reader would, where it is the card's only period in
/// that month or quarter and of any year the title holds; any other label
/// only as written.
#[test]
fn k1_a_title_names_a_date_period_by_its_month_or_quarter() {
    let days = ["2026-06-01", "2026-07-01", "2026-08-01"];
    let months = ["2026-06", "2026-07", "2026-08"];
    // The Omni cards of `tiles pane`'s tests, drawn through the chart tool.
    let kept = periods_kept(&days, "July was the busiest month", &["2026-07-01"]);
    assert_eq!(kept, ["2026-07-01"], "K1");
    assert_eq!(
        periods_kept(&months, "August is busiest", &["2026-08"]),
        ["2026-08"],
        "K1"
    );
    assert_eq!(
        periods_kept(&months, "Orders peaked in jul", &["2026-07"]),
        ["2026-07"],
        "K1"
    );
    let spring = ["2026-05-01", "2026-06-01", "2026-07-01"];
    assert_eq!(
        periods_kept(&spring, "Q3 opened strong", &["2026-07-01"]),
        ["2026-07-01"],
        "K1"
    );
    let quarters = ["2026-Q2", "2026-Q3", "2026-Q4"];
    assert_eq!(
        periods_kept(&quarters, "Q3 led the year", &["2026-Q3"]),
        ["2026-Q3"],
        "K1"
    );
    assert_eq!(
        periods_kept(&["2025", "2026"], "2026 beat 2025", &["2026"]),
        ["2026"],
        "K1"
    );
    // Another month, quarter or year named is not the highlighted one.
    for (labels, title, highlight) in [
        (&months[..], "July was the busiest month", "2026-08"),
        (&months[..], "Q2 was slow", "2026-07"),
        (&quarters[..], "Q3 led the year", "2026-Q4"),
        (&["2025", "2026"][..], "2025 was slow", "2026"),
        (&months[..], "Julys are busy", "2026-07"),
    ] {
        let kept = periods_kept(labels, title, &[highlight]);
        assert!(kept.is_empty(), "K1 {title:?} {highlight}: {kept:?}");
    }
    // A label that is not a date period is named only as written.
    let cities = ["Berlin, DE", "Paris, FR"];
    assert_eq!(
        periods_kept(&cities, "Berlin leads", &["Berlin, DE"]),
        Vec::<String>::new()
    );
    assert_eq!(
        periods_kept(&["W6", "W7"], "July was busy", &["W7"]),
        Vec::<String>::new()
    );
}

/// K1: a month or quarter the card holds several periods of is the scope of
/// an overview, not one of them: "Daily signups in July" names no single
/// day, and a title that holds a year names only that year's month.
#[test]
fn k1_a_month_or_quarter_of_several_periods_names_none_of_them() {
    let july: Vec<String> = (1..=31).map(|d| format!("2026-07-{d:02}")).collect();
    let july: Vec<&str> = july.iter().map(String::as_str).collect();
    let kept = periods_kept(&july, "Daily signups in July", &["2026-07-15"]);
    assert!(kept.is_empty(), "K1: {kept:?}");
    let q3 = ["2026-07", "2026-08", "2026-09"];
    let kept = periods_kept(&q3, "Q3 orders by month", &["2026-08"]);
    assert!(kept.is_empty(), "K1: {kept:?}");
    let two_years = [
        "2025-06", "2025-07", "2025-08", "2026-06", "2026-07", "2026-08",
    ];
    assert_eq!(
        periods_kept(
            &two_years,
            "July 2026 set a record",
            &["2025-07", "2026-07"]
        ),
        ["2026-07"],
        "K1"
    );
    // A four-digit number that is no year of the card's periods is a count
    // or another year's mark, not the year the title is about.
    let months = ["2026-06", "2026-07", "2026-08"];
    for title in [
        "July signups hit 1500",
        "July topped 2025's record",
        "July: 1500 signups, a record",
    ] {
        let kept = periods_kept(&months, title, &["2026-07"]);
        assert_eq!(kept, ["2026-07"], "K1 {title:?}");
    }
    // A card year away from the month or quarter word is the comparison,
    // not the period the title names.
    let trailing: Vec<String> = (0..13)
        .map(|n| format!("{}-{:02}", 2025 + (6 + n) / 12, (6 + n) % 12 + 1))
        .collect();
    let trailing: Vec<&str> = trailing.iter().map(String::as_str).collect();
    assert_eq!((trailing[0], trailing[12]), ("2025-07", "2026-07"));
    assert_eq!(
        periods_kept(&trailing, "July topped 2025's record", &["2026-07"]),
        ["2026-07"],
        "K1"
    );
    let quarters = [
        "2025-Q1", "2025-Q2", "2025-Q3", "2025-Q4", "2026-Q1", "2026-Q2", "2026-Q3",
    ];
    assert_eq!(
        periods_kept(&quarters, "Q3 beat 2025", &["2026-Q3"]),
        ["2026-Q3"],
        "K1"
    );
    assert_eq!(
        periods_kept(&quarters, "2026 Q3 beat Q2", &["2025-Q3"]),
        Vec::<String>::new()
    );
}

/// K1: a day is named by its month's name beside its day number, as a
/// reader writes it, and kept to the year beside it.
#[test]
fn k1_a_title_names_a_day_by_its_month_and_day_number() {
    let july: Vec<String> = (1..=31).map(|d| format!("2026-07-{d:02}")).collect();
    let july: Vec<&str> = july.iter().map(String::as_str).collect();
    for title in [
        "Signups spiked on July 4",
        "Signups spiked on 4 July",
        "Jul 4 set a record",
        "July 4, 2026 set a record",
        "Signups spiked on July 4th",
        "Signups spiked on 4th July",
        "Signups spiked on 2026-07-04",
    ] {
        let kept = periods_kept(&july, title, &["2026-07-04"]);
        assert_eq!(kept, ["2026-07-04"], "K1 {title:?}");
    }
    for title in ["Signups spiked on July 5", "Signups spiked in July"] {
        let kept = periods_kept(&july, title, &["2026-07-04"]);
        assert!(kept.is_empty(), "K1 {title:?}: {kept:?}");
    }
    // An ordinal names its day only with the ending that fits the number.
    for (title, day) in [
        ("Signups spiked on July 1st", "2026-07-01"),
        ("Signups spiked on July 2nd", "2026-07-02"),
        ("Signups spiked on July 3rd", "2026-07-03"),
        ("Signups spiked on July 11th", "2026-07-11"),
        ("Signups spiked on July 21st", "2026-07-21"),
        ("Signups spiked on July 22nd", "2026-07-22"),
        ("Signups spiked on July 23rd", "2026-07-23"),
        ("Signups spiked on July 31st", "2026-07-31"),
    ] {
        assert_eq!(periods_kept(&july, title, &[day]), [day], "K1 {title:?}");
    }
    for (title, day) in [
        ("Signups spiked on July 4st", "2026-07-04"),
        ("Signups spiked on July 1th", "2026-07-01"),
        ("Signups spiked on July 11st", "2026-07-11"),
        ("Signups spiked on July 22th", "2026-07-22"),
    ] {
        let kept = periods_kept(&july, title, &[day]);
        assert!(kept.is_empty(), "K1 {title:?}: {kept:?}");
    }
    let two_julys = ["2025-07-04", "2026-07-04"];
    assert_eq!(
        periods_kept(&two_julys, "July 4, 2026 set a record", &two_julys),
        ["2026-07-04"],
        "K1"
    );
}

/// K1 (22 Dec 2026): a short label that is also a common word is not
/// named by that word on an overview title, nor is a month that is one,
/// "may", written in lower case; a longer label in capitals is named in any
/// case, and a capitalized month word names its month, as the title's first
/// word too unless the word after it shows the common word: "May we",
/// "March forward".
#[test]
fn k1_a_label_that_is_a_common_word_is_named_only_as_written() {
    let bars = |labels: &[&str], title: &str, highlight: &str| {
        let rows: Vec<serde_json::Value> = labels
            .iter()
            .enumerate()
            .map(|(n, l)| serde_json::json!({"k": l, "v": 10 + n}))
            .collect();
        let mut v = intent("bar", &serde_json::json!({"x": "k", "y": "v"}), &rows);
        v["title"] = title.into();
        v["highlight"] = serde_json::json!([highlight]);
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        i.highlight
    };
    let countries = ["US", "IN", "DE"];
    let kept = bars(&countries, "Revenue by country in 2026", "IN");
    assert!(kept.is_empty(), "K1: {kept:?}");
    assert_eq!(bars(&countries, "IN leads revenue", "IN"), ["IN"], "K1");
    let plans = ["A", "B", "C"];
    assert_eq!(bars(&plans, "Plan A leads revenue", "A"), ["A"], "K1");
    // A first-word letter that is one of the card's labels is ambiguous,
    // not unnamed (22 Dec 2026): a highlight sent for it stays.
    assert_eq!(bars(&plans, "A look at plan revenue", "A"), ["A"], "K1");
    let months = ["2026-04", "2026-05", "2026-06"];
    let kept = periods_kept(&months, "Signups may recover", &["2026-05"]);
    assert!(kept.is_empty(), "K1: {kept:?}");
    assert_eq!(
        periods_kept(&months, "May 2026 set a record", &["2026-05"]),
        ["2026-05"],
        "K1"
    );
    assert_eq!(
        periods_kept(&months, "May was the busiest month of 2026", &["2026-05"]),
        ["2026-05"],
        "K1"
    );
    assert_eq!(
        periods_kept(&months, "Signups peaked in May", &["2026-05"]),
        ["2026-05"],
        "K1"
    );
    let spring = ["2026-02", "2026-03", "2026-04"];
    for title in ["Revenue fell in March", "Revenue fell in Mar"] {
        let kept = periods_kept(&spring, title, &["2026-03"]);
        assert_eq!(kept, ["2026-03"], "K1 {title:?}");
    }
    let tiers = ["ENTERPRISE", "TEAM", "STARTER"];
    assert_eq!(
        bars(&tiers, "Enterprise leads", "ENTERPRISE"),
        ["ENTERPRISE"],
        "K1"
    );
}

/// K1: a month word that opens the title names its month unless the word
/// after it shows the modal "may" or the verb "march" or "mar", on a card
/// of months alone and on one whose series are `EU` and `US`; and a period
/// that is both an x label and a series, a cohort, is still the card's only
/// one in its month.
#[test]
fn k1_a_first_word_month_names_its_month_unless_the_next_word_is_common() {
    let by_series = |form: &str, xs: &[&str], series: [&str; 2], title: &str, highlight: &str| {
        let rows: Vec<serde_json::Value> = xs
            .iter()
            .enumerate()
            .flat_map(|(n, x)| {
                series.map(|s| serde_json::json!({"month": x, "region": s, "v": 10 + n}))
            })
            .collect();
        let fields = serde_json::json!({"x": "month", "y": "v", "series": "region"});
        let mut v = intent(form, &fields, &rows);
        v["title"] = title.into();
        v["highlight"] = serde_json::json!([highlight]);
        let mut i = tiles_intent::parse(&v.to_string()).unwrap();
        engine().mend(&mut i);
        i.highlight
    };
    let half = [
        "2026-01", "2026-02", "2026-03", "2026-04", "2026-05", "2026-06",
    ];
    let month_of = |title: &str| {
        if title.starts_with("May") {
            "2026-05"
        } else {
            "2026-03"
        }
    };
    let named = [
        "May was the busiest month",
        "March set a record",
        "Mar signups peaked",
        "May: the busiest month",
        "March, the record month",
        "May all-time high in signups",
        "March on-time deliveries peaked",
        "March ahead of forecast",
        "March on track for record signups",
        "March on pace to beat February",
    ];
    let common = [
        "May we suggest a look at 2026",
        "May the best plan win",
        "March forward: monthly revenue",
        "Mar the record? Monthly revenue",
    ];
    for title in named {
        let month = month_of(title);
        assert_eq!(
            periods_kept(&half, title, &[month]),
            [month],
            "K1 {title:?}"
        );
        for form in ["multi-line", "grouped-bar"] {
            let kept = by_series(form, &half, ["EU", "US"], title, month);
            assert_eq!(kept, [month], "K1 {form} {title:?}");
        }
    }
    for title in common {
        let month = month_of(title);
        let kept = periods_kept(&half, title, &[month]);
        assert!(kept.is_empty(), "K1 {title:?}: {kept:?}");
        for form in ["multi-line", "grouped-bar"] {
            let kept = by_series(form, &half, ["EU", "US"], title, month);
            assert!(kept.is_empty(), "K1 {form} {title:?}: {kept:?}");
        }
    }
    // A period that is both an x label and a series, a cohort, is still the
    // card's only one in its month.
    let cohorts = ["2026-04", "2026-05"];
    let kept = by_series(
        "multi-line",
        &half,
        cohorts,
        "Signups peaked in May",
        "2026-05",
    );
    assert_eq!(kept, ["2026-05"], "K1");
}

/// K1: on bar-line, a highlight naming the line keeps the line alone only
/// where the title names the line; otherwise the line is left out and the
/// month the title names keeps the accent.
#[test]
fn k1_a_bar_line_title_not_naming_its_line_keeps_the_month_it_names() {
    let e = engine();
    let mut v = fixture("bar-line");
    v["title"] = "Trials peaked in Jun".into();
    v["highlight"] = serde_json::json!(["trial rate", "Jun"]);
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(intent.highlight, ["Jun"], "K1");
    assert_eq!(
        intent.notes,
        ["The title does not name highlight \"trial rate\", so Tiles left it out."]
    );
    assert!(e.scene(&intent, &Options::default()).is_ok());
}

/// K1: a highlight the title does not name, left out on a grouped-bar card
/// whose title names one series, gives way to that series, and the result
/// says the left-out value went, not that the card has no highlight.
#[test]
fn k1_a_dropped_highlight_gives_way_to_the_series_the_title_names() {
    let e = engine();
    let mut v = fixture("grouped-bar");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        if row["region"] == "North" {
            row["region"] = "Berlin".into();
        }
    }
    v["title"] = "Every region grew in 2026".into();
    v["highlight"] = serde_json::json!(["Berlin"]);
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(intent.highlight, ["2026"], "K1");
    assert_eq!(
        intent.notes,
        [
            "The title does not name highlight \"Berlin\", so Tiles left it out.",
            "The title names \"2026\", so Tiles highlighted it.",
        ]
    );
    assert!(e.scene(&intent, &Options::default()).is_ok());
}

/// K1 (22 Dec 2026): a single-letter series the title's first word
/// spells is ambiguous, not unnamed: a highlight the call sent for it is
/// kept, and with none sent the title reads nothing, never the other
/// series the title names later.
#[test]
fn k1_a_first_word_letter_series_is_ambiguous_not_unnamed() {
    let e = engine();
    let mut v = grouped_as("A", "B");
    v["title"] = "B beat A on conversion".into();
    v["highlight"] = serde_json::json!(["B"]);
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(intent.highlight, ["B"], "K1");
    assert!(
        !intent.notes.iter().any(|n| n.contains("\"A\"")),
        "{:?}",
        intent.notes
    );
    assert!(e.scene(&intent, &Options::default()).is_ok());
    assert_reads_nothing(grouped_as("A", "B"), "B beat A on conversion");
    assert_reads_nothing(grouped_as("A", "B"), "A look at plan revenue");
}

/// ADR-156 (22 Dec 2026): a bar-line line the title names takes the
/// accent whatever series it names too, so a series letter that is the
/// title's first word stops only the series choice, not the line.
#[test]
fn k1_a_first_word_letter_series_leaves_the_named_line_its_accent() {
    let mut rows = Vec::new();
    for (i, q) in ["Q1", "Q2", "Q3"].iter().enumerate() {
        rows.push(serde_json::json!({"q": q, "s": "A", "v": 40 + i, "conversion": 3 + i}));
        rows.push(serde_json::json!({"q": q, "s": "B", "v": 30 + i}));
    }
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s", "line": "conversion"});
    let mut v = intent("bar-line", &fields, &rows);
    v["title"] = "A new high in conversion".into();
    let e = engine();
    let mut i = tiles_intent::parse(&v.to_string()).unwrap();
    let read = "The title names \"conversion\", so Tiles highlighted it.";
    assert_eq!(e.read_notes(&i), [read], "the render route reads the line");
    e.mend(&mut i);
    assert_eq!(i.highlight, ["conversion"], "K1");
    assert_eq!(i.notes, [read]);
    assert!(e.scene(&i, &Options::default()).is_ok());
}

/// K1: a label the title holds only part of, or holds only inside a longer
/// word, is not named; of several highlighted labels the named ones stay.
#[test]
fn k1_a_label_the_title_only_partly_matches_is_not_named() {
    for title in [
        "W30 set a record",
        "Signups dropped in week 3",
        "AW3 dropped",
    ] {
        let (i, _) = titled(title, &["W3"], false);
        assert!(i.highlight.is_empty(), "K1 {title:?}: {:?}", i.highlight);
    }
    // Labels of more than one word must stand whole in the title.
    let rows = [
        serde_json::json!({"city": "New York", "n": 9}),
        serde_json::json!({"city": "York", "n": 7}),
        serde_json::json!({"city": "Berlin", "n": 5}),
    ];
    let mut v = intent("bar", &serde_json::json!({"x": "city", "y": "n"}), &rows);
    v["title"] = "York and Berlin trail".into();
    v["highlight"] = serde_json::json!(["New York", "York", "Berlin"]);
    let mut i = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut i);
    assert_eq!(i.highlight, ["York", "Berlin"], "K1");
    assert_eq!(
        i.notes,
        ["The title does not name highlight \"New York\", so Tiles left it out."]
    );
    assert!(engine().scene(&i, &Options::default()).is_ok());
}

/// A model's slip draws a card with a note instead of a refusal wherever
/// the card shows no wrong number (ADR-020), and the card path's `mend`
/// leaves nothing for the form rules to refuse.
#[test]
fn mend_corrects_what_draws_no_wrong_number() {
    let engine = engine();
    let mended = |v: &serde_json::Value| {
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        engine.mend(&mut intent);
        let scene = engine.scene(&intent, &Options::default());
        (intent, scene)
    };
    // The live dashboard's first refusal: the headline value named as the
    // highlight on a line over months highlights that value's month.
    let mut v = fixture("line");
    let y = v["fields"]["y"].as_str().unwrap().to_string();
    let x = v["fields"]["x"].as_str().unwrap().to_string();
    let last = v["data"]["rows"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    v["highlight"] = serde_json::json!([last[&y].to_string()]);
    let month = last[&x].as_str().unwrap();
    v["title"] = format!("Weekly active teams peaked in {month}").into();
    let (intent, scene) = mended(&v);
    assert_eq!(intent.highlight, [month]);
    assert!(
        intent.notes[0].contains("is a value, not a category"),
        "{:?}",
        intent.notes
    );
    assert!(
        !intent.notes[0].contains(month),
        "names no value from the rows"
    );
    assert!(scene.is_ok());
    let mut v = fixture("column");
    let y = v["fields"]["y"].as_str().unwrap().to_string();
    let first = v["data"]["rows"][0][&y].as_f64().unwrap();
    v["data"]["rows"][0][&y] = first.to_string().into();
    let (intent, scene) = mended(&v);
    assert_eq!(
        intent.table.rows[0][intent.column("y").unwrap()].number(),
        Some(first)
    );
    assert_eq!(
        intent.notes,
        [format!(
            "Tiles read 1 text value in column \"{y}\" as numbers."
        )]
    );
    assert!(scene.is_ok());
    // Digits that are not a plain number are refused, not drawn as a gap
    // that moves a scorecard's headline to the period before.
    let mut v = fixture("big-number");
    let y = v["fields"]["y"].as_str().unwrap().to_string();
    let last = v["data"]["rows"].as_array().unwrap().len() - 1;
    v["data"]["rows"][last][&y] = "48,600".into();
    let (_, scene) = mended(&v);
    assert!(
        scene.unwrap_err().to_string().contains("holds text in row"),
        "refused"
    );
    // A highlight that names nothing is left out; an unknown role, a note
    // the form does not draw, and text where numbers go are corrected.
    let mut v = fixture("column");
    v["highlight"] = serde_json::json!(["W9"]);
    v["fields"]["colour"] = "week".into();
    let y = v["fields"]["y"].as_str().unwrap().to_string();
    v["data"]["rows"][0][&y] = "n/a".into();
    let (intent, scene) = mended(&v);
    assert_eq!(intent.highlight, Vec::<String>::new());
    assert!(!intent.fields.contains_key("colour"));
    assert_eq!(intent.notes.len(), 3, "{:?}", intent.notes);
    assert!(scene.is_ok());
    let mut v = fixture("big-number");
    v["note"] = "Record".into();
    v["highlight"] = serde_json::json!(["Q3 26"]);
    let (intent, scene) = mended(&v);
    assert_eq!((intent.note, intent.highlight.len()), (None, 0));
    assert!(scene.is_ok());
    // Without mend the form rules still refuse.
    let mut v = fixture("column");
    v["highlight"] = serde_json::json!(["W9"]);
    assert!(scene_of(&v).is_err());
}

/// Numbers sent as text meet the percent and pre-scaled guards as the
/// numbers they spell, so reading them draws no wrong number (ADR-020).
#[test]
fn text_numbers_meet_the_percent_and_prescaled_guards() {
    let engine = engine();
    let mended = |v: &serde_json::Value| {
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        engine.mend(&mut intent);
        let scene = engine.scene(&intent, &Options::default());
        (intent, scene)
    };
    let card = |title: &str, unit: &str, rows: serde_json::Value| {
        serde_json::json!({
            "v": 1, "form": "big-number", "title": title,
            "claim": { "kind": "trend", "tone": "good" },
            "fields": { "x": "month", "y": "users" }, "unit": unit,
            "data": { "rows": rows }
        })
    };
    let v = card(
        "Monthly active users",
        "percent",
        serde_json::json!([{"month": "Sep", "users": "47800"}, {"month": "Oct", "users": "48600"}]),
    );
    let (intent, scene) = mended(&v);
    assert_eq!(intent.unit, None);
    assert_eq!(
        intent.notes,
        [
            "The measure reaches 1,000 or more, so Tiles drew it as a count, not a percentage.",
            "Tiles read 2 text values in column \"users\" as numbers."
        ]
    );
    assert!(scene.is_ok());
    let v = card(
        "Revenue reached $128K",
        "usd",
        serde_json::json!([{"month": "Sep", "users": "120"}, {"month": "Oct", "users": "128"}]),
    );
    let e = tiles_intent::parse(&v.to_string()).unwrap_err();
    assert!(e.to_string().contains("values look pre-scaled"), "{e}");
}

/// The value a tooltip line gives for `name`, such as `count: 90`.
fn tip_value(tip: &str, name: &str) -> Option<String> {
    tip.lines()
        .find_map(|l| l.strip_prefix(&format!("{name}: ")).map(String::from))
}

#[test]
fn m14_a_histogram_counts_every_value_in_touching_bins_split_at_its_threshold() {
    let s = scene("histogram");
    let bins: Vec<&Item> = s.marks().collect();
    assert_eq!(bins.len(), 12, "M14: a column per bin");
    for pair in bins.windows(2) {
        let (a, b) = (rect(pair[0]), rect(pair[1]));
        assert!(
            (b.left - a.right - 1.0).abs() < 0.01,
            "M14: bins touch, a hairline apart"
        );
    }
    // The bins from the 15-minute SLA on are the finding, red for a bad one.
    for (i, b) in bins.iter().enumerate() {
        let late = i >= 3;
        assert_eq!(b.highlighted, late, "M14: bin {i}");
        let want = if late { Emphasis::Bad } else { Emphasis::Grey };
        assert_eq!(b.emphasis, want, "M14: bin {i}");
    }
    // 325 of 1,075 requests waited 15 minutes or more.
    assert_eq!(texts(&s, Part::Value), ["30% at 15 or more"], "M14");
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Minutes to first touch".to_string()),
        "M14: the axis carries the intent's title"
    );
    // Values sent one a row are counted, with the threshold on a bin edge so
    // the share past it is exact.
    let rows: Vec<serde_json::Value> = (0..100)
        .map(|i| serde_json::json!({"wait": f64::from(i) + 0.5, "limit": 37}))
        .collect();
    let s = scene_of(&intent(
        "histogram",
        &serde_json::json!({"x": "wait", "threshold": "limit"}),
        &rows,
    ))
    .unwrap();
    let total: f64 = s
        .marks()
        .filter_map(|m| tip_value(m.tip.as_deref()?, "count")?.parse::<f64>().ok())
        .sum();
    assert!((total - 100.0).abs() < 1e-9, "M14: every value is counted");
    assert_eq!(texts(&s, Part::Value), ["63% at 37 or more"], "M14");
    let past: f64 = s
        .marks()
        .filter(|m| m.highlighted)
        .filter_map(|m| tip_value(m.tip.as_deref()?, "count")?.parse::<f64>().ok())
        .sum();
    assert!(
        (past - 63.0).abs() < 1e-9,
        "M14: the named bins hold the share"
    );
    // One value: whole count ticks.
    let s = scene_of(&intent(
        "histogram",
        &serde_json::json!({"x": "wait"}),
        &[serde_json::json!({"wait": 12})],
    ))
    .unwrap();
    // The count axis is the one set flush right against the plot.
    let counts: Vec<&str> = s
        .part(Part::AxisLabel)
        .filter(|i| {
            matches!(
                i.shape,
                Shape::Text {
                    anchor: tiles_engine::scene::Anchor::End,
                    ..
                }
            )
        })
        .filter_map(Item::text)
        .collect();
    assert_eq!(counts, ["0", "1"], "M14: counts tick in whole numbers");
}

#[test]
fn m14_a_histogram_share_is_exact_wherever_its_threshold_falls() {
    // A threshold at or below the smallest value still sits on a bin edge,
    // so every value is past it.
    for (values, limit, want) in [
        ([17, 20, 25, 30, 40], 17, "100% at 17 or more"),
        ([18, 20, 25, 30, 40], 16, "100% at 16 or more"),
    ] {
        let rows: Vec<serde_json::Value> = values
            .iter()
            .map(|v| serde_json::json!({"wait": v, "limit": limit}))
            .collect();
        let s = scene_of(&intent(
            "histogram",
            &serde_json::json!({"x": "wait", "threshold": "limit"}),
            &rows,
        ))
        .unwrap();
        assert_eq!(texts(&s, Part::Value), [want], "M14");
        let past: f64 = s
            .marks()
            .filter(|m| m.highlighted)
            .filter_map(|m| tip_value(m.tip.as_deref()?, "count")?.parse::<f64>().ok())
            .sum();
        assert!(
            (past - 5.0).abs() < 1e-9,
            "M14: the named bins hold every value past {limit}"
        );
    }
    // A share short of 100 or above 0 never rounds to either end.
    for (past, under, want) in [
        (249, 1, ">99% at 15 or more"),
        (1, 299, "<1% at 15 or more"),
    ] {
        let rows: Vec<serde_json::Value> = std::iter::repeat_n(20, past)
            .chain(std::iter::repeat_n(10, under))
            .map(|v| serde_json::json!({"wait": v, "limit": 15}))
            .collect();
        let s = scene_of(&intent(
            "histogram",
            &serde_json::json!({"x": "wait", "threshold": "limit"}),
            &rows,
        ))
        .unwrap();
        assert_eq!(texts(&s, Part::Value), [want], "M14");
    }
    // A threshold below the first round edge keeps the round bins.
    let rows: Vec<serde_json::Value> = [100, 120, 140, 160, 180, 200]
        .iter()
        .map(|v| serde_json::json!({"wait": v, "limit": 3}))
        .collect();
    let s = scene_of(&intent(
        "histogram",
        &serde_json::json!({"x": "wait", "threshold": "limit"}),
        &rows,
    ))
    .unwrap();
    assert_eq!(texts(&s, Part::Value), ["100% at 3 or more"], "M14");
    let spans: Vec<String> = s
        .marks()
        .filter_map(|m| tip_value(m.tip.as_deref()?, "wait"))
        .collect();
    assert_eq!(
        spans,
        [
            "100 to 120",
            "120 to 140",
            "140 to 160",
            "160 to 180",
            "180 to 200",
            "200 to 220"
        ],
        "M14: bins stay on the round grid"
    );
}

/// A percent histogram's ticks and bin edges keep the decimals their step
/// needs past a rate's one decimal (ADR-257): over 99.80% to 100% each tick
/// and each bin's edges read apart, in order, and none under 100 reads 100.0%.
#[test]
fn m14_a_percent_histograms_ticks_and_bin_edges_keep_their_decimals() {
    let rows: Vec<serde_json::Value> = (0..20)
        .map(|i| serde_json::json!({"uptime": 99.805 + f64::from(i) * 0.01}))
        .collect();
    let mut v = intent("histogram", &serde_json::json!({"x": "uptime"}), &rows);
    v["unit"] = "percent".into();
    let s = scene_of(&v).unwrap();
    let percent = |t: &str| t.strip_suffix('%').and_then(|n| n.parse::<f64>().ok());
    let ticks: Vec<f64> = s
        .part(Part::AxisLabel)
        .filter_map(Item::text)
        .filter_map(percent)
        .collect();
    assert!(ticks.len() >= 3, "M14: the value axis ticks, {ticks:?}");
    assert!(
        ticks.windows(2).all(|w| w[0] < w[1]),
        "M14: each tick reads apart, in order, {ticks:?}"
    );
    assert!(
        ticks.iter().all(|t| (99.8..=100.0).contains(t)),
        "M14: {ticks:?}"
    );
    let spans: Vec<(f64, f64)> = s
        .marks()
        .filter_map(|m| tip_value(m.tip.as_deref()?, "uptime"))
        .map(|span| {
            let (a, b) = span.split_once(" to ").unwrap();
            (percent(a).unwrap(), percent(b).unwrap())
        })
        .collect();
    assert!(!spans.is_empty(), "M14: each bin's span in its tip");
    for pair in spans.windows(2) {
        assert!(
            pair[0].0 < pair[0].1 && (pair[0].1 - pair[1].0).abs() < 1e-9,
            "M14: each bin's edges read apart and touch the next, {spans:?}"
        );
    }
    // A threshold of 99.85% is a bin edge, and the note names the cut point
    // the share is counted from, as that edge reads.
    let rows: Vec<serde_json::Value> = (0..20)
        .map(|i| serde_json::json!({"uptime": 99.805 + f64::from(i) * 0.01, "limit": 99.85}))
        .collect();
    let mut v = intent(
        "histogram",
        &serde_json::json!({"x": "uptime", "threshold": "limit"}),
        &rows,
    );
    v["unit"] = "percent".into();
    let s = scene_of(&v).unwrap();
    let notes = texts(&s, Part::Value);
    let [note] = notes.as_slice() else {
        panic!("M14: one threshold note, {notes:?}");
    };
    let cut = note
        .split_once(" at ")
        .and_then(|(_, rest)| rest.strip_suffix(" or more"))
        .unwrap_or_else(|| panic!("M14: {note}"));
    assert_eq!(cut, "99.85%", "M14: the note names the threshold sent");
    let edges: Vec<String> = s
        .marks()
        .filter_map(|m| tip_value(m.tip.as_deref()?, "uptime"))
        .flat_map(|span| {
            let (a, b) = span.split_once(" to ").unwrap();
            [a.to_string(), b.to_string()]
        })
        .collect();
    assert!(
        edges.iter().any(|e| e == cut),
        "M14: the note's cut point is a bin edge as it reads, {cut} in {edges:?}"
    );
}

#[test]
fn m14_a_histogram_refuses_what_would_draw_a_wrong_count() {
    let e = engine();
    let refuse = |v: serde_json::Value| -> tiles_intent::IntentError {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        match e.scene(&intent, &Options::default()) {
            Err(RenderError::Intent(i)) => i,
            other => panic!("M14: expected a refusal, got {other:?}"),
        }
    };
    let binned = |limit: f64, first: f64| {
        let rows: Vec<serde_json::Value> = [0.0, 5.0, 10.0]
            .iter()
            .map(|s| serde_json::json!({"from": s, "n": if *s == 0.0 { first } else { 4.0 }, "limit": limit}))
            .collect();
        intent(
            "histogram",
            &serde_json::json!({"x": "from", "y": "n", "threshold": "limit"}),
            &rows,
        )
    };
    assert_eq!(
        refuse(binned(7.0, 3.0)).to_string(),
        "fields.threshold: the threshold falls inside a bin, so the share past it cannot be \
         counted; send a threshold on a bin edge (a start or the last bin's end), or leave y \
         out and send the values",
        "M14"
    );
    let s = scene_of(&binned(5.0, 3.0)).expect("M14: a threshold on an edge draws");
    assert_eq!(texts(&s, Part::Value), ["73% at 5 or more"], "M14");
    let uneven = |limit: f64| {
        let rows: Vec<serde_json::Value> = [0.0, 5.0, 10.0, 15.0, 30.0, 60.0]
            .iter()
            .map(|s| serde_json::json!({"from": s, "n": 10, "limit": limit}))
            .collect();
        intent(
            "histogram",
            &serde_json::json!({"x": "from", "y": "n", "threshold": "limit"}),
            &rows,
        )
    };
    for limit in [30.0, 45.0] {
        assert_eq!(
            refuse(uneven(limit)).to_string(),
            "data.rows: sent bins must be equal width; send bin starts an equal step apart, \
             with a row of y 0 for an empty bin, or leave y out and send the values",
            "M14: bins at uneven gaps are refused"
        );
    }
    let mut end = fixture("histogram");
    for row in end["data"]["rows"].as_array_mut().unwrap() {
        row["sla"] = serde_json::json!(60);
    }
    let s = scene_of(&end).expect("M14: a threshold on the last bin's end draws");
    assert_eq!(texts(&s, Part::Value), ["0% at 60 or more"], "M14");
    let neg = refuse(binned(5.0, -3.0));
    assert_eq!(
        neg.to_string(),
        "data.rows: histogram counts must be zero or more; send how many values fall in each \
         bin, or leave y out and send the values"
    );
    let mut v = fixture("histogram");
    v["highlight"] = serde_json::json!(["15"]);
    let i = refuse(v);
    assert_eq!(i.key, "highlight", "M14: bins are named by a threshold");
}

/// The `p` quantile of sorted values, as d3 and Vega compute it.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // Indexes of a few dozen values.
fn quantile(sorted: &[f64], p: f64) -> f64 {
    let at = p * (sorted.len() - 1) as f64;
    let i = at.floor() as usize;
    if i + 1 >= sorted.len() {
        return sorted[sorted.len() - 1];
    }
    sorted[i] + (sorted[i + 1] - sorted[i]) * (at - i as f64)
}

#[test]
fn m15_a_box_plot_draws_quartiles_whiskers_and_the_values_past_them() {
    let v = fixture("box-plot");
    let s = scene_of(&v).unwrap();
    let rows = v["data"]["rows"].as_array().unwrap();
    let boxes: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .collect();
    assert_eq!(boxes.len(), 3, "M15: a box per segment");
    let mut scale = None;
    let mut outliers = 0;
    for (b, segment) in boxes.iter().zip(["SMB", "Mid-market", "Enterprise"]) {
        let mut days: Vec<f64> = rows
            .iter()
            .filter(|r| r["segment"] == segment)
            .map(|r| r["days"].as_f64().unwrap())
            .collect();
        days.sort_by(f64::total_cmp);
        let (q1, q3) = (quantile(&days, 0.25), quantile(&days, 0.75));
        let fence = 1.5 * (q3 - q1);
        outliers += days
            .iter()
            .filter(|d| **d < q1 - fence || **d > q3 + fence)
            .count();
        // One scale for every box: width over spread is the same.
        #[allow(clippy::cast_possible_truncation)] // A spread of days.
        let k = rect(b).width() / (q3 - q1) as f32;
        let k0 = *scale.get_or_insert(k);
        assert!(
            (k - k0).abs() / k0 < 1e-3,
            "M15: {segment} on the shared scale"
        );
        assert_eq!(b.highlighted, segment == "Enterprise", "M15");
        let want = if segment == "Enterprise" {
            Emphasis::Accent
        } else {
            Emphasis::Grey
        };
        assert_eq!(b.emphasis, want, "M15: {segment}");
        let tip = b.tip.as_deref().unwrap();
        assert!(tip.contains("values: 40"), "M15: {tip}");
    }
    let dots = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }))
        .count();
    assert_eq!(dots, outliers, "M15: a dot for each value past a whisker");
    // Each box carries its median as a line in the card's colour.
    let medians = s
        .part(Part::Guide)
        .filter(|g| g.emphasis == Emphasis::Card)
        .count();
    assert_eq!(medians, 3, "M15");
    // A segment with one value still draws its box.
    let one = intent(
        "box-plot",
        &serde_json::json!({"x": "k", "y": "v"}),
        &[serde_json::json!({"k": "only", "v": 4})],
    );
    let s = scene_of(&one).unwrap();
    assert!(
        s.marks().any(|m| rect(m).width() >= 4.0),
        "M15: one value draws a narrow box"
    );
}

#[test]
fn m16_range_bands_nest_the_middle_band_and_dot_inside_the_outer_band() {
    let s = scene("range-bands");
    let bands: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .collect();
    let dots: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }))
        .collect();
    assert_eq!(
        (bands.len(), dots.len()),
        (10, 5),
        "M16: two bands and a dot a row"
    );
    for (pair, dot) in bands.chunks(2).zip(&dots) {
        let (outer, inner) = (rect(pair[0]), rect(pair[1]));
        assert!(
            outer.left <= inner.left && inner.right <= outer.right,
            "M16: the middle band sits inside the outer"
        );
        let cx = dot.bounds().center_x();
        assert!(
            inner.left <= cx && cx <= inner.right,
            "M16: the dot sits in the middle band"
        );
        assert!(
            pair[0].color.a < pair[1].color.a,
            "M16: the middle band is darker"
        );
        assert_eq!(dot.emphasis, Emphasis::Ink, "M16: the middle dot is ink");
    }
    let named: Vec<bool> = bands.iter().step_by(2).map(|b| b.highlighted).collect();
    assert_eq!(named, [false, false, false, true, true], "M16");
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Hours to payout".to_string()),
        "M16: the axis carries the intent's title"
    );
    let fields = serde_json::json!({"x": "k", "lo": "a", "hi": "b"});
    let e = scene_of(&intent(
        "range-bands",
        &fields,
        &[serde_json::json!({"k": "x", "a": 9, "b": 2})],
    ))
    .unwrap_err();
    assert_eq!(
        e.to_string(),
        "data.rows[0]: lo is above hi; send the lower bound in lo and the upper in hi"
    );
    let twice = [
        serde_json::json!({"k": "x", "a": 1, "b": 2}),
        serde_json::json!({"k": "x", "a": 1, "b": 3}),
    ];
    let e = scene_of(&intent("range-bands", &fields, &twice)).unwrap_err();
    assert!(
        e.to_string()
            .starts_with("data.rows[1]: repeats the category"),
        "{e}"
    );
    let half = serde_json::json!({"x": "k", "lo": "a", "hi": "b", "inner_lo": "a"});
    let e = scene_of(&intent(
        "range-bands",
        &half,
        &[serde_json::json!({"k": "x", "a": 1, "b": 2})],
    ))
    .unwrap_err();
    assert!(
        e.to_string()
            .starts_with("fields.inner_lo: an inner band needs inner_hi"),
        "{e}"
    );
    let all = serde_json::json!({
        "x": "k", "lo": "a", "hi": "b", "inner_lo": "c", "inner_hi": "d", "mid": "m"
    });
    for (c, d, m, want) in [
        (5, 40, 30, "inner_lo is below lo"),
        (5, 4, 30, "inner_lo is above inner_hi"),
        (20, 60, 30, "inner_hi is above hi"),
        (20, 40, 60, "mid is above hi"),
        (20, 40, 5, "mid is below lo"),
    ] {
        let row = serde_json::json!({"k": "x", "a": 10, "b": 50, "c": c, "d": d, "m": m});
        let e = scene_of(&intent("range-bands", &all, &[row])).unwrap_err();
        assert!(
            e.to_string().starts_with(&format!("data.rows[0]: {want};")),
            "M16: {e}"
        );
    }
}

#[test]
fn m17_a_funnel_keeps_its_steps_in_order_against_the_step_before() {
    let s = scene("funnel");
    assert_eq!(
        texts(&s, Part::AxisLabel),
        [
            "Checkout started",
            "Method chosen",
            "Details entered",
            "Authorised",
            "Paid"
        ],
        "M17: steps keep the order they are sent in"
    );
    assert_eq!(
        texts(&s, Part::Value),
        [
            "10,000",
            "8,200 (82%)",
            "5,100 (62%)",
            "4,700 (92%)",
            "4,550 (97%)"
        ],
        "M17: each step's share of the one before"
    );
    let bars: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
    let ghosts: Vec<skia_safe::Rect> = s
        .part(Part::Guide)
        .filter(|g| g.emphasis == Emphasis::Track)
        .map(rect)
        .collect();
    assert_eq!(
        ghosts.len(),
        bars.len() - 1,
        "M17: a ghost behind each later step"
    );
    for (g, before) in ghosts.iter().zip(&bars) {
        assert!(
            (g.width() - before.width()).abs() < 0.01,
            "M17: the ghost is the step before"
        );
    }
    let rows: Vec<serde_json::Value> = [("a", 100_000.0), ("b", 120.0), ("c", 0.0)]
        .iter()
        .map(|(k, v)| serde_json::json!({"k": k, "v": v}))
        .collect();
    let s = scene_of(&intent(
        "funnel",
        &serde_json::json!({"x": "k", "y": "v"}),
        &rows,
    ))
    .unwrap();
    assert_eq!(
        texts(&s, Part::Value),
        ["100,000", "120 (<1%)", "0 (0%)"],
        "M17: a share that only rounds to 0 reads <1"
    );
    let rows = [
        serde_json::json!({"k": "a", "v": 5}),
        serde_json::json!({"k": "b", "v": -1}),
    ];
    let e = scene_of(&intent(
        "funnel",
        &serde_json::json!({"x": "k", "y": "v"}),
        &rows,
    ))
    .unwrap_err();
    assert!(
        e.to_string()
            .starts_with("data.rows: funnel needs values of zero or more")
    );
}

/// A funnel's value is written past its bar and past the ghost of the step
/// before behind it, the value offset clear of both, so no ghost edge runs
/// through a figure, and it stays inside the card's padding (M17), at every
/// width a card is drawn.
#[test]
fn m17_a_funnel_value_sits_clear_of_its_bar_and_the_ghost_behind_it() {
    let e = engine();
    let off = e.tokens().marks.row_value_offset;
    let padding = e.tokens().card.padding;
    let grows = intent(
        "funnel",
        &serde_json::json!({"x": "k", "y": "v"}),
        &[
            serde_json::json!({"k": "Visited", "v": 400}),
            serde_json::json!({"k": "Came back", "v": 520}),
            serde_json::json!({"k": "Bought", "v": 90}),
        ],
    );
    for v in [fixture("funnel"), grows] {
        let parsed = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [432.0, 640.0, 856.0] {
            let s = e
                .scene(
                    &parsed,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let bars: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
            let ghosts: Vec<skia_safe::Rect> = s
                .part(Part::Guide)
                .filter(|g| g.emphasis == Emphasis::Track)
                .map(rect)
                .collect();
            let values: Vec<&Item> = s.part(Part::Value).collect();
            assert_eq!(values.len(), bars.len(), "M17: a value per step");
            for (i, (bar, value)) in bars.iter().zip(&values).enumerate() {
                let b = text_box(&e, value);
                let reach = i
                    .checked_sub(1)
                    .map_or(bar.right, |g| bar.right.max(ghosts[g].right));
                assert!(
                    b.left >= reach + off - 0.01,
                    "M17 at {width} px: {:?} starts at {}, not clear of the bar or ghost ending at {reach}",
                    value.text(),
                    b.left
                );
                assert!(
                    b.right <= s.card.right - padding + 0.5,
                    "M17 at {width} px: {:?} runs past the card's padding",
                    value.text()
                );
            }
        }
    }
}

#[test]
fn m18_a_bump_chart_ranks_each_period_largest_first() {
    let s = scene("bump");
    let ranks = texts(&s, Part::AxisLabel);
    assert_eq!(&ranks[..5], ["#1", "#2", "#3", "#4", "#5"], "M18");
    let rank_y = |label: &str| {
        s.part(Part::AxisLabel)
            .find(|i| i.text() == Some(label))
            .map(|i| match &i.shape {
                Shape::Text { y, style, .. } => y - (0.30 * style.size).round(),
                _ => unreachable!(),
            })
            .unwrap()
    };
    let point = |series: &str, month: &str| {
        s.marks()
            .find(|m| {
                let tip = m.tip.as_deref().unwrap_or("");
                tip.contains(&format!("method: {series}\n"))
                    && tip.contains(&format!("month: {month}\n"))
            })
            .unwrap()
    };
    // Wallets climbs from 4th in January to 1st in September.
    for (month, rank) in [("Jan", "#4"), ("Sep", "#1")] {
        let p = point("Wallets", month);
        assert!(p.highlighted && p.emphasis == Emphasis::Accent, "M18");
        let cy = p.bounds().center_y();
        assert!(
            (cy - rank_y(rank)).abs() < 0.5,
            "M18: Wallets is {rank} in {month}"
        );
        assert!(
            p.tip.as_deref().unwrap().contains(&format!("rank: {rank}")),
            "M18"
        );
    }
    // The four others of five lines take the one context grey (ADR-257);
    // each line is named at its end.
    assert!(
        s.marks()
            .filter(|m| !m.highlighted)
            .all(|m| m.emphasis == Emphasis::ContextGrey),
        "K1: the unnamed lines take the one context grey"
    );
    assert_eq!(
        texts(&s, Part::Legend).len(),
        5,
        "M18: each line is named at its end"
    );
    let rows = [serde_json::json!({"x": "Jan", "s": "a", "v": 1})];
    let e = scene_of(&intent(
        "bump",
        &serde_json::json!({"x": "x", "y": "v", "series": "s"}),
        &rows,
    ))
    .unwrap_err();
    assert!(
        e.to_string().contains("bump needs at least two periods"),
        "{e}"
    );
    let bump_of = |rows: &[serde_json::Value]| {
        scene_of(&intent(
            "bump",
            &serde_json::json!({"x": "x", "y": "v", "series": "s"}),
            rows,
        ))
        .unwrap()
    };
    // A top two that changes members ranks no deeper than #2.
    let s = bump_of(&[
        serde_json::json!({"x": "Jan", "s": "A", "v": 3}),
        serde_json::json!({"x": "Jan", "s": "B", "v": 2}),
        serde_json::json!({"x": "Feb", "s": "B", "v": 3}),
        serde_json::json!({"x": "Feb", "s": "C", "v": 2}),
    ]);
    assert_eq!(texts(&s, Part::AxisLabel)[..2], ["#1", "#2"], "M18");
    assert!(
        !texts(&s, Part::AxisLabel).contains(&"#3".to_string()),
        "M18"
    );
    assert_eq!(
        texts(&s, Part::Legend),
        ["B", "C"],
        "M18: A drops out before the end"
    );
    // A series with no number in any period takes no rank and no name.
    let s = bump_of(&[
        serde_json::json!({"x": "Jan", "s": "A", "v": 1}),
        serde_json::json!({"x": "Feb", "s": "A", "v": 2}),
        serde_json::json!({"x": "Jan", "s": "B", "v": null}),
        serde_json::json!({"x": "Feb", "s": "B", "v": null}),
    ]);
    assert!(
        !texts(&s, Part::AxisLabel).contains(&"#2".to_string()),
        "M18"
    );
    assert_eq!(texts(&s, Part::Legend), ["A"], "M18");
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn bump_top_n(rows: &[serde_json::Value], highlight: &str) -> Scene {
    let mut i = intent(
        "bump",
        &serde_json::json!({"x": "x", "y": "v", "series": "s"}),
        rows,
    );
    i["highlight"] = serde_json::json!([highlight]);
    scene_of(&i).unwrap()
}

/// A text's anchor x and its centre y.
fn text_at(s: &Scene, part: Part, label: &str) -> (f32, f32) {
    s.part(part)
        .find(|i| i.text() == Some(label))
        .map(|i| match &i.shape {
            Shape::Text { x, y, style, .. } => (*x, y - (0.30 * style.size).round()),
            _ => unreachable!(),
        })
        .unwrap()
}

/// The centre x of a bump series' point in one month.
fn bump_point_x(s: &Scene, series: &str, month: &str) -> f32 {
    s.marks()
        .find(|m| {
            let tip = m.tip.as_deref().unwrap_or("");
            tip.contains(&format!("s: {series}\n")) && tip.contains(&format!("x: {month}\n"))
        })
        .unwrap()
        .bounds()
        .center_x()
}

#[test]
fn m18_a_bump_chart_names_the_lines_still_ranked_at_the_right_edge() {
    // A top five over twelve months with fifteen members: three take #1 in
    // turn and the first two drop out after March and July.
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for (m, month) in MONTHS.iter().enumerate() {
        let leader = if m < 3 {
            "Early"
        } else if m < 7 {
            "Middle"
        } else {
            "Late"
        };
        rows.push(serde_json::json!({"x": month, "s": leader, "v": 100}));
        for k in 0..4 {
            rows.push(
                serde_json::json!({"x": month, "s": format!("F{}", (m + k) % 12), "v": 50 - k}),
            );
        }
    }
    let s = bump_top_n(&rows, "Late");
    assert_eq!(
        texts(&s, Part::AxisLabel)[..5],
        ["#1", "#2", "#3", "#4", "#5"],
        "M18"
    );
    let mut names = texts(&s, Part::Legend);
    names.sort();
    assert_eq!(
        names,
        ["F0", "F1", "F11", "F2", "Late"],
        "M18: only December's five are named"
    );
    let dec = bump_point_x(&s, "Late", "Dec");
    for name in &names {
        let (x, _) = text_at(&s, Part::Legend, name);
        assert!(x > dec, "M18: {name} is named mid-plot at {x}");
    }
    let rank_y = |r: &str| text_at(&s, Part::AxisLabel, r).1;
    let (_, late_y) = text_at(&s, Part::Legend, "Late");
    assert!(
        (late_y - rank_y("#1")).abs() < (rank_y("#2") - rank_y("#1")) / 2.0,
        "M18: December's #1 is named beside its own lane"
    );
}

#[test]
fn m18_a_bump_chart_leaves_a_dropped_out_highlight_unnamed() {
    // A highlight that falls out of the top five in December keeps its
    // accent line but takes no name, so December's #5 sits alone in its lane.
    let mut rows: Vec<serde_json::Value> = Vec::new();
    for month in MONTHS {
        for (k, name) in ["A", "B", "C", "D"].iter().enumerate() {
            rows.push(serde_json::json!({"x": month, "s": name, "v": 90 - 10 * k}));
        }
        let fifth = if month == "Dec" {
            "Bank transfers"
        } else {
            "Wallets and cards"
        };
        rows.push(serde_json::json!({"x": month, "s": fifth, "v": 10}));
    }
    let s = bump_top_n(&rows, "Wallets and cards");
    assert!(
        s.marks()
            .filter(|m| m.highlighted)
            .all(|m| m.emphasis == Emphasis::Accent),
        "K1: the dropped-out highlight keeps its accent"
    );
    assert_eq!(
        texts(&s, Part::Legend),
        ["A", "B", "C", "D", "Bank transfers"],
        "M18"
    );
    let dec = bump_point_x(&s, "Bank transfers", "Dec");
    let e = engine();
    let card = &e.tokens().card;
    let content_right = s.card.right() - card.border - card.padding;
    for item in s.part(Part::Legend) {
        let b = text_box(&e, item);
        assert!(
            b.left() > dec,
            "M18: a name is drawn mid-plot at {}",
            b.left()
        );
        assert!(
            b.right() <= content_right + 0.5,
            "M18: a name runs into the card's padding to {}",
            b.right()
        );
    }
    let rank_y = |r: &str| text_at(&s, Part::AxisLabel, r).1;
    let (_, e_y) = text_at(&s, Part::Legend, "Bank transfers");
    assert!(
        (e_y - rank_y("#5")).abs() < (rank_y("#5") - rank_y("#4")) / 2.0,
        "M18: December's #5 is named beside its own lane"
    );
}

/// A bump chart narrows its plot so each line still ranked at the end is
/// named in full, in the semibold a focus may draw it in, where the name fits
/// in the share of the width a bar chart's name column takes (0.35) or in the
/// room past the line's end; a longer name is cut only as far as that needs,
/// and every name ends inside the layout's 5 px view padding, at every width
/// a card is drawn (M18). The craft review saw the gallery bump at 432 px cut
/// "Bank transfer" and "Buy now pay later" with card room to spare.
#[test]
#[allow(clippy::too_many_lines)] // One check, on the gallery and the worst case.
fn m18_a_bump_chart_cuts_an_end_name_only_as_far_as_the_card_needs() {
    let e = engine();
    let card = &e.tokens().card;
    let check = |intent: &serde_json::Value, whole_names: &[&str], width: f32, at: &str| {
        let parsed = tiles_intent::parse(&intent.to_string()).unwrap();
        let s = e
            .scene(
                &parsed,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let inset = card.border + card.padding;
        let cap = 0.35 * (s.card.width() - 2.0 * inset);
        // The layout keeps its 5 px view padding inside the card's padding.
        let end = s.card.right() - inset - 5.0;
        let mut shown = Vec::new();
        for item in s.part(Part::Legend) {
            let Shape::Text { text, x, style, .. } = &item.shape else {
                unreachable!()
            };
            let text = text.as_str();
            let room = end - x;
            let bold = style.with_weight(600);
            let rtl = text.starts_with('\u{2026}');
            let kept = text
                .strip_suffix('\u{2026}')
                .or_else(|| text.strip_prefix('\u{2026}'))
                .unwrap_or(text);
            let whole = *whole_names
                .iter()
                .find(|n| **n == text || (kept != text && n.starts_with(kept)))
                .unwrap_or_else(|| panic!("M18 {at}: {text:?} names no line"));
            shown.push((whole.to_string(), text.to_string()));
            assert!(
                e.text_width(text, bold) <= room + 0.01,
                "M18 {at}: {text:?} runs past its {room} px of room"
            );
            if e.text_width(whole, bold) <= cap.max(room) {
                assert_eq!(
                    text, whole,
                    "M18 {at}: {whole:?} is cut to {text:?} with {room} px of room past its line and a {cap} px share"
                );
                continue;
            }
            assert_ne!(kept, text, "M18 {at}: {text:?} is wider than its room");
            // One character more, with its ellipsis, would not fit.
            let chars: Vec<char> = whole.chars().collect();
            let longer = (kept.chars().count() + 1..=chars.len())
                .map(|n| chars[..n].iter().collect::<String>().trim_end().to_string())
                .find(|l| l != kept)
                .unwrap();
            let longer = if rtl {
                format!("\u{2026}{longer}")
            } else {
                format!("{longer}\u{2026}")
            };
            assert!(
                e.text_width(&longer, bold) > cap.max(room),
                "M18 {at}: {whole:?} is cut to {text:?} though {longer:?} fits in its {room} px of room"
            );
        }
        assert_eq!(shown.len(), whole_names.len(), "M18 {at}");
        shown
    };
    let gallery = [
        "Wallets",
        "Cards",
        "Bank transfer",
        "Buy now pay later",
        "Direct debit",
    ];
    let at_432 = check(
        &fixture("bump"),
        &gallery,
        432.0,
        "on the gallery bump at 432 px, the width the craft review saw",
    );
    for name in ["Bank transfer", "Buy now pay later"] {
        assert!(
            at_432
                .iter()
                .any(|(whole, text)| whole == name && text == name),
            "M18: the gallery bump at 432 px names {name:?} in full, not {at_432:?}"
        );
    }
    for width in (440..=856).step_by(8) {
        check(
            &fixture("bump"),
            &gallery,
            f32::from(u16::try_from(width).unwrap()),
            &format!("at {width} px"),
        );
    }
    let worst = [
        "Benachrichtigungseinstellungen",
        "\u{738b}\u{79c0}\u{82f1}",
        "\u{0646}\u{0648}\u{0631} \u{0627}\u{0644}\u{0647}\u{062f}\u{0649} \u{0639}\u{0628}\u{062f} \u{0627}\u{0644}\u{0631}\u{062d}\u{0645}\u{0646}",
        "Aleksandra Wi\u{015b}niewska-Kowalczyk",
        "\u{1f98a} Fox",
        "\u{1f469}\u{1f3fd} Priya",
    ];
    check(
        &worst_case("bump-worst"),
        &worst,
        640.0,
        "on the worst-case bump at 640 px",
    );
    let shown = check(
        &worst_case("bump-worst"),
        &worst,
        432.0,
        "on the worst-case bump at 432 px",
    );
    assert!(
        shown.iter().any(|(whole, text)| whole != text),
        "M18: the worst-case bump at 432 px cuts its longest names, not {shown:?}"
    );
}

#[test]
fn m19_diverging_bars_meet_at_a_zero_rule_and_carry_signed_values() {
    let s = scene("diverging-bar");
    let rule = s
        .part(Part::Guide)
        .find(|g| matches!(g.shape, Shape::Line { .. }))
        .expect("M19: a zero rule");
    let Shape::Line { points, .. } = &rule.shape else {
        unreachable!()
    };
    let zero = points[0].0;
    assert!(
        (points[1].0 - zero).abs() < 1e-3,
        "M19: the rule is upright"
    );
    let values = texts(&s, Part::Value);
    assert_eq!(
        values,
        [
            "+0.6",
            "+0.3",
            "+0.1",
            "\u{2212}0.2",
            "\u{2212}0.3",
            "\u{2212}0.4",
            "\u{2212}0.6",
            "\u{2212}0.9"
        ],
        "M19: largest first, each with its sign"
    );
    for (bar, label) in s.marks().zip(s.part(Part::Value)) {
        let r = rect(bar);
        let Shape::Text { x, anchor, .. } = &label.shape else {
            unreachable!()
        };
        if r.right > zero + 0.5 {
            assert!(
                (r.left - zero).abs() < 1e-3 && *x > r.right,
                "M19: above zero to the right"
            );
            assert_eq!(*anchor, tiles_engine::scene::Anchor::Start);
        } else {
            assert!(
                (r.right - zero).abs() < 1e-3 && *x < r.left,
                "M19: below zero to the left"
            );
            assert_eq!(*anchor, tiles_engine::scene::Anchor::End);
        }
    }
}

/// The least gap between a diverging bar's row name and the value of a bar
/// below zero written beside it, as `layout/diverging.rs` names it.
const NAME_VALUE_GAP: f32 = 12.0;

/// A value below zero is written past its bar's end and kept apart from its
/// row's name by a gap wider than the value's own offset from its bar, so it
/// reads as its bar's and not as part of the name (M19), at every width a
/// card is drawn.
#[test]
fn m19_a_value_below_zero_keeps_clear_of_its_row_name() {
    let e = engine();
    let off = e.tokens().marks.row_value_offset;
    assert!(NAME_VALUE_GAP > off, "M19: the name gap is the wider one");
    let parsed = tiles_intent::parse(&fixture("diverging-bar").to_string()).unwrap();
    for width in [432.0, 640.0, 856.0] {
        let s = e
            .scene(
                &parsed,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let names: Vec<&Item> = s.part(Part::AxisLabel).collect();
        let values: Vec<&Item> = s.part(Part::Value).collect();
        let bars: Vec<skia_safe::Rect> = s.marks().map(rect).collect();
        assert_eq!(names.len(), values.len(), "M19: a value per row");
        let mut below = 0;
        for ((name, value), bar) in names.iter().zip(&values).zip(&bars) {
            if !value.text().is_some_and(|t| t.starts_with('\u{2212}')) {
                continue;
            }
            below += 1;
            let (n, v) = (text_box(&e, name), text_box(&e, value));
            assert!(
                v.left - n.right >= NAME_VALUE_GAP - 0.01,
                "M19 at {width} px: {:?} sits {} px from {:?}",
                value.text(),
                v.left - n.right,
                name.text()
            );
            assert!(
                (bar.left - v.right - off).abs() < 0.01,
                "M19 at {width} px: {:?} sits its offset past its bar",
                value.text()
            );
        }
        assert!(below > 0, "M19: the fixture has bars below zero");
    }
}

#[test]
fn m20_a_heatmap_shades_each_cell_by_value_and_writes_the_named_cells() {
    let v = fixture("calendar-heatmap");
    let s = scene_of(&v).unwrap();
    let cells: Vec<&Item> = s.marks().collect();
    assert_eq!(cells.len(), 7 * 15, "M20: a cell per day and hour");
    let mut shaded: Vec<(f64, u8)> = cells
        .iter()
        .map(|c| {
            let n = tip_value(c.tip.as_deref().unwrap(), "contacts").unwrap();
            (n.replace(',', "").parse::<f64>().unwrap(), c.color.a)
        })
        .collect();
    shaded.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        shaded.windows(2).all(|w| w[0].1 <= w[1].1),
        "M20: a larger value is never lighter"
    );
    assert!(
        shaded[0].1 < shaded[shaded.len() - 1].1,
        "M20: the shades spread"
    );
    assert_eq!(
        texts(&s, Part::Value),
        ["154", "136"],
        "M20: the named cells' values"
    );
    let named = cells.iter().filter(|c| c.highlighted).count();
    assert_eq!(named, 2, "M20: Monday at 09:00 and 10:00");
    let key = texts(&s, Part::Legend);
    assert_eq!(
        key,
        ["0", "154"],
        "M20: the key runs from zero to the highest"
    );
    let rows: Vec<serde_json::Value> = (0..32)
        .map(|d| serde_json::json!({"h": "09:00", "d": format!("D{d}"), "v": d}))
        .collect();
    let e = scene_of(&intent(
        "calendar-heatmap",
        &serde_json::json!({"x": "h", "row": "d", "y": "v"}),
        &rows,
    ))
    .unwrap_err();
    assert!(e.to_string().contains("more than 31 distinct rows"), "{e}");
}

/// A calendar heatmap writes its named cells' values at every width a card
/// is drawn, each inside its own cell, though the unnamed cells are too
/// narrow at 432 px for a value of that length (M20).
#[test]
fn m20_a_heatmap_writes_the_named_cells_at_every_width() {
    let e = engine();
    let parsed = tiles_intent::parse(&fixture("calendar-heatmap").to_string()).unwrap();
    for width in [432.0, 640.0, 856.0] {
        let s = e
            .scene(
                &parsed,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        assert_eq!(
            texts(&s, Part::Value),
            ["154", "136"],
            "M20 at {width} px: the named cells' values"
        );
        let named: Vec<skia_safe::Rect> = s.marks().filter(|m| m.highlighted).map(rect).collect();
        for (value, cell) in s.part(Part::Value).zip(&named) {
            let b = text_box(&e, value);
            assert!(
                b.left >= cell.left + 1.0 && b.right <= cell.right - 1.0,
                "M20 at {width} px: {:?} keeps inside its cell {cell:?}, at {b:?}",
                value.text()
            );
        }
    }
}

#[test]
fn m23_a_matrix_writes_every_cell_leaves_missing_cells_empty_and_rings_the_named_one() {
    let s = scene("matrix");
    let cells: Vec<&Item> = s.marks().collect();
    assert_eq!(
        cells.len(),
        6 + 5 + 4 + 3 + 2 + 1,
        "M23: a cell per cohort month"
    );
    let tracks = s
        .part(Part::Guide)
        .filter(|i| i.emphasis == Emphasis::Track)
        .count();
    assert_eq!(tracks, cells.len(), "M23: a missing cell stays empty");
    let value = |c: &Item| tip_value(c.tip.as_deref().unwrap(), "active").unwrap();
    let mut written = texts(&s, Part::Value);
    let mut want: Vec<String> = cells.iter().map(|c| value(c)).collect();
    written.sort();
    want.sort();
    assert_eq!(written, want, "M23: every cell writes its value");
    let mut shaded: Vec<(f64, u8)> = cells
        .iter()
        .map(|c| (value(c).trim_end_matches('%').parse().unwrap(), c.color.a))
        .collect();
    shaded.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        shaded.windows(2).all(|w| w[0].1 <= w[1].1),
        "M23: a larger value is never lighter"
    );
    let named: Vec<&&Item> = cells.iter().filter(|c| c.highlighted).collect();
    assert_eq!(named.len(), 1, "M23: one named cell");
    let tip = named[0].tip.as_deref().unwrap();
    assert!(
        tip.contains("Oct") && tip.contains("Month 2") && value(named[0]) == "58%",
        "M23: the cell the title names, {tip}"
    );
    let rings: Vec<&Item> = s
        .part(Part::Guide)
        .filter(|i| matches!(i.shape, Shape::Line { .. }))
        .collect();
    assert_eq!(rings.len(), 1, "M23: one ring");
    let Shape::Line { points, .. } = &rings[0].shape else {
        unreachable!()
    };
    let cell = rect(named[0]);
    assert!(
        points
            .iter()
            .all(|&(x, y)| !(cell.left..=cell.right).contains(&x)
                || !(cell.top..=cell.bottom).contains(&y))
            && points.iter().any(|&(x, y)| x < cell.left && y < cell.top)
            && points
                .iter()
                .any(|&(x, y)| x > cell.right && y > cell.bottom),
        "M23: the ring goes round the named cell"
    );
    assert_eq!(
        rings[0].emphasis,
        Emphasis::Ink,
        "M23: a good finding rings in ink"
    );
    // Every value reads on its cell as drawn, in every theme.
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let e = engine();
        let intent = tiles_intent::parse(&fixture("matrix").to_string()).unwrap();
        let s = e.scene(&intent, &opts).unwrap();
        let card = e.tokens().palette(theme).card;
        for text in s.part(Part::Value) {
            let Shape::Text { x, y, .. } = &text.shape else {
                unreachable!()
            };
            let under = |i: &&Item| {
                matches!(&i.shape, Shape::Rect { rect, .. }
                    if rect.left < *x && *x < rect.right && rect.top < *y && *y < rect.bottom)
            };
            let drawn = s.items.iter().filter(under).fold(card, |below, i| {
                below.mix(Rgba { a: 255, ..i.color }, f32::from(i.color.a) / 255.0)
            });
            let ratio = drawn.contrast(text.color);
            assert!(
                ratio >= 4.5,
                "M23 {}: {:?} reads {ratio:.1}:1 on its cell",
                theme.name(),
                text.text()
            );
        }
    }
    assert!(
        texts(&s, Part::Legend).is_empty(),
        "M23: every value is written, so no key"
    );
    let mut v = fixture("matrix");
    v["claim"]["tone"] = "bad".into();
    let s = scene_of(&v).unwrap();
    assert!(
        s.part(Part::Guide)
            .any(|i| matches!(i.shape, Shape::Line { .. }) && i.emphasis == Emphasis::Bad),
        "M23, K2: a bad finding rings red"
    );
}

/// CIE lightness L*, 0 to 100, of an opaque colour.
fn lightness(c: Rgba) -> f32 {
    // Relative luminance, from its contrast with black.
    let y = c.contrast(Rgba::black(1.0)) * 0.05 - 0.05;
    if y > 216.0 / 24_389.0 {
        116.0 * y.cbrt() - 16.0
    } else {
        y * 24_389.0 / 27.0
    }
}

#[test]
fn m23_a_matrix_spreads_its_shades_over_a_tenfold_range_in_every_theme() {
    // A year of revenue by region, 18,200 to 186,500: the lowest and the
    // highest cell are as far apart in lightness as a reader sees at a
    // glance, and every cell between them sits in its value's order.
    let regions = [
        ("North", 120_500, 6_000),
        ("South", 80_000, 3_000),
        ("East", 40_000, 2_000),
        ("West", 18_200, 1_000),
    ];
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let rows: Vec<serde_json::Value> = regions
        .iter()
        .flat_map(|&(r, base, step)| {
            months.iter().zip(0..).map(move |(m, i)| {
                serde_json::json!({"month": m, "region": r, "revenue": base + step * i})
            })
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "month", "row": "region", "y": "revenue"}),
        &rows,
    );
    v["title"] = "North leads every month, up to 186,500 in Dec".into();
    let e = engine();
    let parsed = tiles_intent::parse(&v.to_string()).unwrap();
    for &theme in Theme::all() {
        let opts = Options {
            theme,
            ..Options::default()
        };
        let s = e.scene(&parsed, &opts).unwrap();
        let pal = e.tokens().palette(theme);
        let track = over(pal.track, pal.card);
        let mut shades: Vec<(f64, f32)> = s
            .marks()
            .map(|c| {
                let n = tip_value(c.tip.as_deref().unwrap(), "revenue").unwrap();
                let n: f64 = n.replace(',', "").parse().unwrap();
                (n, lightness(over(c.color, track)))
            })
            .collect();
        assert_eq!(shades.len(), 48, "M23: a cell per region and month");
        shades.sort_by(|a, b| a.0.total_cmp(&b.0));
        let from_track = |l: f32| (l - lightness(track)).abs();
        assert!(
            shades
                .windows(2)
                .all(|w| from_track(w[0].1) <= from_track(w[1].1)),
            "M23 {}: a larger value is never nearer the track, {shades:?}",
            theme.name()
        );
        let (lo, hi) = (shades[0], shades[shades.len() - 1]);
        assert_eq!((lo.0, hi.0), (18_200.0, 186_500.0));
        let spread = (hi.1 - lo.1).abs();
        assert!(
            spread >= 15.0,
            "M23 {}: 18,200 and 186,500 are only {spread:.1} L* apart",
            theme.name()
        );
        // And the strongest cell still takes ink at the text floor.
        let strongest = s.marks().map(|c| c.color).max_by_key(|c| c.a).unwrap();
        assert!(
            over(strongest, track).contrast(pal.ink) >= 4.5,
            "M23 {}: ink reads on the strongest cell",
            theme.name()
        );
    }
}

#[test]
fn m23_a_matrix_reads_a_row_then_a_column_as_the_one_cell_where_they_meet() {
    let regions = ["North", "South", "East"];
    let rows: Vec<serde_json::Value> = regions
        .iter()
        .flat_map(|from| {
            regions
                .iter()
                .map(move |to| serde_json::json!({"from": from, "to": to, "moves": 10}))
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "to", "row": "from", "y": "moves"}),
        &rows,
    );
    v["title"] = "North sends the most to South".into();
    v["highlight"] = serde_json::json!(["North", "South"]);
    let s = scene_of(&v).unwrap();
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "M23: one cell, not every pairing");
    let tip = named[0].tip.as_deref().unwrap();
    assert!(
        tip.lines().any(|l| l == "from: North") && tip.lines().any(|l| l == "to: South"),
        "M23: the cell at row North, column South, {tip}"
    );
    let rings = s
        .part(Part::Guide)
        .filter(|i| matches!(i.shape, Shape::Line { .. }))
        .count();
    assert_eq!(rings, 1, "M23: one ring");
    let bold: Vec<String> = s
        .part(Part::AxisLabel)
        .filter(|i| i.emphasis == Emphasis::Ink)
        .filter_map(|i| i.text().map(String::from))
        .collect();
    assert_eq!(
        bold,
        ["South", "North"],
        "M23: only the column South and the row North are named"
    );
    // A column then a row whose labels sit on one axis each still names
    // the cell where they meet.
    let mut v = fixture("matrix");
    v["highlight"] = serde_json::json!(["Month 2", "Oct"]);
    let s = scene_of(&v).unwrap();
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "M23: one named cell");
    let tip = named[0].tip.as_deref().unwrap();
    assert!(
        tip.contains("Oct") && tip.contains("Month 2"),
        "M23: the cell at Oct and Month 2, {tip}"
    );
}

#[test]
fn m23_a_matrix_names_its_cell_on_the_route_a_model_takes() {
    let e = engine();
    let rings = |s: &Scene| {
        s.part(Part::Guide)
            .filter(|i| matches!(i.shape, Shape::Line { .. }))
            .count()
    };
    // Through mend, as the chart tool draws it, the fixture keeps both
    // names and rings the one cell its title names.
    let mut fixture_intent = tiles_intent::parse(&fixture("matrix").to_string()).unwrap();
    e.mend(&mut fixture_intent);
    assert_eq!(
        fixture_intent.highlight,
        ["Oct", "Month 2"],
        "M23: mend keeps the names the title spells, {:?}",
        fixture_intent.notes
    );
    let s = e.scene(&fixture_intent, &Options::default()).unwrap();
    assert_eq!(
        (s.marks().filter(|m| m.highlighted).count(), rings(&s)),
        (1, 1),
        "M23: one named cell, one ring, after mend"
    );
    // One label on both axes names its row, not the one cell on the
    // diagonal.
    let regions = ["North", "South", "East", "West"];
    let rows: Vec<serde_json::Value> = regions
        .iter()
        .enumerate()
        .flat_map(|(i, from)| {
            regions.iter().enumerate().map(
                move |(j, to)| serde_json::json!({"from": from, "to": to, "units": 5 + 10 * i + j}),
            )
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "to", "row": "from", "y": "units"}),
        &rows,
    );
    v["title"] = "North moves the most stock".into();
    v["highlight"] = serde_json::json!(["North"]);
    let s = scene_of(&v).unwrap();
    let named: Vec<String> = s
        .marks()
        .filter(|m| m.highlighted)
        .map(|m| tip_value(m.tip.as_deref().unwrap(), "from").unwrap())
        .collect();
    assert_eq!(
        named, ["North"; 4],
        "M23: one label on both axes names its row"
    );
}

#[test]
fn m23_a_matrix_names_one_diagonal_cell_through_mend_as_without() {
    let e = engine();
    let regions = ["North", "South", "East", "West"];
    let pivot = |skip: Option<(&str, &str)>| {
        let rows: Vec<serde_json::Value> = regions
            .iter()
            .enumerate()
            .flat_map(|(i, from)| {
                regions
                    .iter()
                    .enumerate()
                    .filter(move |(_, to)| skip != Some((*from, **to)))
                    .map(move |(j, to)| {
                        serde_json::json!({"from": from, "to": to, "units": 5 + 10 * i + j})
                    })
            })
            .collect();
        let mut v = intent(
            "matrix",
            &serde_json::json!({"x": "to", "row": "from", "y": "units"}),
            &rows,
        );
        v["title"] = "North keeps the least stock at home".into();
        v["highlight"] = serde_json::json!(["North", "North"]);
        v
    };
    let ringed = |s: &Scene| {
        let named: Vec<(String, String)> = s
            .marks()
            .filter(|m| m.highlighted)
            .map(|m| {
                let tip = m.tip.as_deref().unwrap();
                (
                    tip_value(tip, "from").unwrap(),
                    tip_value(tip, "to").unwrap(),
                )
            })
            .collect();
        let rings = s
            .part(Part::Guide)
            .filter(|i| matches!(i.shape, Shape::Line { .. }))
            .count();
        (named, rings)
    };
    // A from/to pivot naming `[row, column]` on the diagonal: the chart
    // tool's route keeps both values through mend, and both routes ring
    // the one cell where North meets North.
    let v = pivot(None);
    let mut mended = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut mended);
    assert_eq!(
        mended.highlight,
        ["North", "North"],
        "M23: mend keeps a [row, column] that names one label twice, {:?}",
        mended.notes
    );
    let one = (vec![("North".to_string(), "North".to_string())], 1);
    let after = e.scene(&mended, &Options::default()).unwrap();
    assert_eq!(ringed(&after), one, "M23: one diagonal cell after mend");
    let before = scene_of(&v).unwrap();
    assert_eq!(ringed(&before), one, "M23: one diagonal cell unmended");
    // The same pivot with no North-to-North row: the highlight stays two
    // values, and the card rings no cell.
    let v = pivot(Some(("North", "North")));
    let mut mended = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut mended);
    assert_eq!(
        mended.highlight,
        ["North", "North"],
        "M23: mend keeps the empty diagonal's [row, column], {:?}",
        mended.notes
    );
    let s = e.scene(&mended, &Options::default()).unwrap();
    assert_eq!(ringed(&s), (vec![], 0), "M23: an empty cell rings nothing");
    // A `[row, column]` whose column the title does not name is not one
    // label twice: mend drops the column, as for any form, and the card
    // names the row its note leaves.
    let mut v = fixture("matrix");
    v["title"] = "The Oct cohort is the best this half".into();
    let mut mended = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut mended);
    assert_eq!(
        mended.highlight,
        ["Oct"],
        "M23: mend keeps only a diagonal's two labels, {:?}",
        mended.notes
    );
}

#[test]
fn m23_a_matrix_writes_the_named_value_where_it_does_not_fit_its_cell() {
    // A 12 by 12 pivot at the default width: no value fits its cell, so
    // the card writes only the named cell's, in the headline's two figures.
    let rows: Vec<serde_json::Value> = (0..12)
        .flat_map(|i| {
            (0..12).map(move |j| {
                let n = 1234.0 + f64::from(i * 12 + j) * 8.6 + 0.3;
                serde_json::json!({"store": format!("S{i:02}"), "aisle": format!("A{j:02}"), "sales": n})
            })
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "aisle", "row": "store", "y": "sales"}),
        &rows,
    );
    v["title"] = "Store S05 sells most in aisle A07".into();
    v["highlight"] = serde_json::json!(["S05", "A07"]);
    v["unit"] = "$".into();
    let s = scene_of(&v).unwrap();
    let values: Vec<&Item> = s.part(Part::Value).collect();
    assert_eq!(values.len(), 1, "M23: the named cell carries its value");
    let Shape::Text { x, y, .. } = &values[0].shape else {
        unreachable!()
    };
    let named = s
        .marks()
        .find(|m| m.highlighted)
        .expect("M23: the named cell is drawn");
    let cell = rect(named);
    assert!(
        cell.left <= *x && *x <= cell.right && cell.top < *y && *y < cell.bottom,
        "M23: the named value is centred on its cell"
    );
    let text = values[0].text().unwrap();
    let figures = text.chars().filter(char::is_ascii_digit).count();
    assert!(
        figures <= 2 && text.starts_with('$') && text.ends_with('K'),
        "M23: {text:?} takes the headline's two figures, with its unit"
    );
    assert!(
        !texts(&s, Part::Legend).is_empty(),
        "M23: the key says what the unwritten values are"
    );
}

#[test]
fn m23_a_matrix_named_value_in_two_figures_may_fill_its_cell_without_the_pads() {
    // The headline's two figures need not keep the 2 px pads the full
    // values keep: at some width the short value is wider than its cell
    // less the pads, and it is still written, inside its cell.
    let rows: Vec<serde_json::Value> = (0..12)
        .flat_map(|i| {
            (0..12).map(move |j| {
                let n = 1234.0 + f64::from(i * 12 + j) * 8.6 + 0.3;
                serde_json::json!({"store": format!("S{i:02}"), "aisle": format!("A{j:02}"), "sales": n})
            })
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "aisle", "row": "store", "y": "sales"}),
        &rows,
    );
    v["title"] = "Store S05 sells most in aisle A07".into();
    v["highlight"] = serde_json::json!(["S05", "A07"]);
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let e = engine();
    let mut padless = Vec::new();
    let mut width = tiles_engine::MIN_WIDTH;
    while width <= 900.0 {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let cell = rect(
            s.marks()
                .find(|m| m.highlighted)
                .expect("M23: the named cell is drawn"),
        );
        let on_named = |i: &&Item| {
            matches!(&i.shape, Shape::Text { x, y, .. }
                if cell.left < *x && *x < cell.right && cell.top < *y && *y < cell.bottom)
        };
        for value in s.part(Part::Value).filter(on_named) {
            let b = text_box(&e, value);
            assert!(
                b.left >= cell.left && b.right <= cell.right,
                "M23: the named value stays inside its cell at {width} px"
            );
            if b.width() > cell.width() - 4.0 {
                padless.push(width);
            }
        }
        width += 1.0;
    }
    assert!(
        !padless.is_empty(),
        "M23: the two figures may use the cell's full width, without the pads"
    );
}

#[test]
fn m23_a_matrix_keeps_its_text_on_the_card_and_apart_at_every_width() {
    let e = engine();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents");
    let read = |p: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(dir.join(p)).unwrap()).unwrap()
    };
    for v in [
        fixture("matrix"),
        read("worst-case/matrix-worst.json"),
        read("worst-case/matrix-one-row.json"),
        read("worst-case/matrix-many-columns.json"),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let mut width = tiles_engine::MIN_WIDTH;
        while width <= 900.0 {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let boxes: Vec<skia_safe::Rect> = s
                .items
                .iter()
                .filter(|i| i.text().is_some() && !matches!(i.part, Part::Title | Part::Subtitle))
                .map(|i| text_box(&e, i))
                .collect();
            for b in &boxes {
                assert!(
                    b.left >= s.card.left && b.right <= s.card.right,
                    "M23: text runs off a {width} px card of {:?}",
                    v["title"]
                );
            }
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    assert!(
                        !overlaps(a, b),
                        "M23: two texts touch on a {width} px card of {:?}",
                        v["title"]
                    );
                }
            }
            width += 2.0;
        }
    }
}

/// Twelve months of revenue by four regions, every value written: no key.
fn revenue_matrix() -> tiles_intent::Intent {
    tiles_intent::parse(&fixture("matrix-revenue").to_string()).unwrap()
}

/// The foot of a scene's lowest cell.
fn last_row(s: &Scene) -> f32 {
    s.marks().map(|i| rect(i).bottom).fold(0.0, f32::max)
}

/// M23, C5: a matrix's cells take what its tile is rounded up by to whole
/// terminal cells, so its card fills its tile and still ends as far under
/// its last row of cells as it does at its own height, at every cell height,
/// fractional ones included: no empty band inside the card under the grid.
/// That margin is the one other forms keep under their lowest text, and
/// half the gap between two cells.
#[test]
fn m23_a_matrix_card_ends_its_margin_under_the_last_row_at_every_cell_height() {
    let e = engine();
    let margin_bottom = e.tokens().card.margin_bottom;
    let matrix = revenue_matrix();
    let column = tiles_intent::parse(&fixture("column").to_string()).unwrap();
    let lowest_ink = |s: &Scene| {
        s.items
            .iter()
            .filter(|i| i.part != Part::Hit)
            .map(|i| i.bounds().bottom)
            .fold(0.0, f32::max)
    };
    for theme in [dark(), light()] {
        for width in [432.0, 576.0, 640.0] {
            let at = |cell_height| Options {
                width,
                theme,
                cell_height,
            };
            let own = e.scene(&matrix, &at(None)).unwrap();
            assert!(
                texts(&own, Part::Value).len() == 48 && texts(&own, Part::Legend).is_empty(),
                "M23: every value written at {width} px"
            );
            let margin = own.card.bottom - last_row(&own);
            let col = e.scene(&column, &at(None)).unwrap();
            assert!(
                margin <= col.card.bottom - lowest_ink(&col) + 2.0,
                "M23: {margin} px under the last row at {width} px is more than other forms keep"
            );
            let mut cell = 12.0_f32;
            while cell <= 24.0 {
                let s = e.scene(&matrix, &at(Some(cell))).unwrap();
                let here = format!("{} at {width} px, {cell} px cells", theme.name());
                assert!(
                    (s.height / cell - (s.height / cell).round()).abs() < 1e-3,
                    "C5: whole cells, {here}"
                );
                assert_eq!(s.fit, None, "ADR-211: nothing was asked, {here}");
                let under = s.height - s.card.bottom - margin_bottom;
                assert!(
                    under.abs() < 1e-3,
                    "C5: the card fills its tile, not {under} px short, {here}"
                );
                let left = s.card.bottom - last_row(&s);
                assert!(
                    (margin - 1e-3..margin + 1.0).contains(&left),
                    "M23: the card ends {left} px under the last row, not {margin}, {here}"
                );
                // Only a matrix grows into its rounding: another form keeps
                // its chart where it lies at its own height, the rest inside
                // its card under the chart.
                let c = e.scene(&column, &at(Some(cell))).unwrap();
                let bars = |s: &Scene| s.marks().map(rect).collect::<Vec<_>>();
                assert!(
                    bars(&c) == bars(&col)
                        && (lowest_ink(&c) - lowest_ink(&col)).abs() < 1e-3
                        && (c.card.bottom - (c.height - margin_bottom)).abs() < 1e-3,
                    "C5: a column chart keeps its place and its card fills its tile, {here}"
                );
                cell += 0.25;
            }
        }
    }
}

/// M23, C5: a least height that is only a matrix's own rounding, as the
/// pane passes when it lays the card out again, draws the same card, at
/// whole and fractional cells; a row's taller least height fills the card,
/// so the row's cards end on one line; an asked height over the grid grows
/// its cells to fill the card, and one over the most they grow to leaves
/// the rest inside the card, as for every form (ADR-211).
#[test]
fn m23_a_matrix_card_fills_a_least_or_asked_height() {
    let e = engine();
    let margin_bottom = e.tokens().card.margin_bottom;
    let matrix = revenue_matrix();
    for width in [432.0, 576.0, 640.0] {
        let opts = Options {
            width,
            cell_height: Some(17.0),
            ..Options::default()
        };
        let own = e
            .scene(
                &matrix,
                &Options {
                    cell_height: None,
                    ..opts
                },
            )
            .unwrap();
        let margin = own.card.bottom - last_row(&own);
        let lone = e.scene(&matrix, &opts).unwrap();
        let again = tiles_engine::Align {
            min_height: lone.height,
            ..tiles_engine::Align::default()
        };
        let s = e.scene_aligned(&matrix, &opts, again).unwrap();
        assert_eq!(s, lone, "C5: laid out again at its own rows at {width} px");
        let left = s.card.bottom - last_row(&s);
        assert!(
            (margin - 1e-3..margin + 1.0).contains(&left),
            "M23: laid out again, the card ends {left} px under the last row at {width} px"
        );
        let half = Options {
            cell_height: Some(17.5),
            ..opts
        };
        let row = e.scene(&matrix, &half).unwrap().height;
        let s = e
            .scene_aligned(
                &matrix,
                &half,
                tiles_engine::Align {
                    min_height: row,
                    ..tiles_engine::Align::default()
                },
            )
            .unwrap();
        let left = s.card.bottom - last_row(&s);
        assert!(
            (s.card.bottom - (s.height - margin_bottom)).abs() < 1e-3
                && (margin - 1e-3..margin + 1.0).contains(&left),
            "C5: a {row} px row at 17.5 px cells fills the card at {width} px, \
             {left} px under the last row"
        );
        let tallest = 17.0 * (own.height / 17.0 + 3.0).ceil();
        let least = tiles_engine::Align {
            min_height: tallest,
            ..tiles_engine::Align::default()
        };
        let s = e.scene_aligned(&matrix, &opts, least).unwrap();
        assert!(
            (s.height - tallest).abs() < 1e-3
                && (s.card.bottom - (tallest - margin_bottom)).abs() < 1e-3,
            "C5: a least height fills the card at {width} px"
        );
        for (asked, fit) in [
            (tallest, tiles_engine::Fit::Met),
            (5000.0, tiles_engine::Fit::Most),
        ] {
            let ask = tiles_engine::Align {
                height: Some(asked),
                ..tiles_engine::Align::default()
            };
            let s = e.scene_aligned(&matrix, &opts, ask).unwrap();
            let left = s.card.bottom - last_row(&s);
            assert_eq!(s.fit, Some(fit), "ADR-211: asked {asked} px at {width} px");
            if fit == tiles_engine::Fit::Met {
                assert!(
                    (s.card.bottom - (asked - margin_bottom)).abs() < 1e-3
                        && (margin - 1e-3..margin + 1.0).contains(&left),
                    "ADR-211: the card is the height asked at {width} px, \
                     {left} px under the last row"
                );
            } else {
                assert!(
                    (margin - 1e-3..margin + 17.0).contains(&left),
                    "ADR-211: asked {asked} px at {width} px, {left} px under the last row"
                );
            }
        }
    }
}

#[test]
fn m23_a_matrix_sums_a_pivot_and_writes_only_the_named_cells_where_not_all_fit() {
    // A pivot sums the rows that fall in one cell.
    let pivot = [("North", "Q1", 3), ("North", "Q1", 4), ("South", "Q1", 2)];
    let rows: Vec<serde_json::Value> = pivot
        .iter()
        .map(|(r, q, n)| serde_json::json!({"region": r, "quarter": q, "deals": n}))
        .collect();
    let fields = serde_json::json!({"x": "quarter", "row": "region", "y": "deals"});
    let s = scene_of(&intent("matrix", &fields, &rows)).unwrap();
    assert_eq!(texts(&s, Part::Value), ["7", "2"], "M23: a pivot's sums");
    // Too many columns for every value: the named cells' values over a key.
    let rows: Vec<serde_json::Value> = (0..16)
        .flat_map(|w| {
            ["A", "B"].map(|r| {
                // A's W3 fits on its own: only the named cell's value is
                // written all the same, since not every value fits.
                let n = match (r, w) {
                    ("B", 15) => 7,
                    ("A", 3) => 8,
                    _ => 10_000 + w,
                };
                serde_json::json!({"week": format!("W{w}"), "team": r, "n": n})
            })
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "week", "row": "team", "y": "n"}),
        &rows,
    );
    v["title"] = "Team B dips in W15".into();
    v["highlight"] = serde_json::json!(["B", "W15"]);
    let s = scene_of(&v).unwrap();
    assert_eq!(
        texts(&s, Part::Value),
        ["7"],
        "M23: only the named cell's value where not all fit"
    );
    for text in s.part(Part::Value) {
        let Shape::Text { x, y, .. } = &text.shape else {
            unreachable!()
        };
        let under = s
            .marks()
            .find(|m| {
                matches!(&m.shape, Shape::Rect { rect, .. }
                    if rect.left < *x && *x < rect.right && rect.top < *y && *y < rect.bottom)
            })
            .expect("M23: a value is written on its cell");
        assert!(
            under.highlighted
                && under.tip.as_deref().is_some_and(|t| t
                    .lines()
                    .any(|l| l.ends_with(&format!(": {}", text.text().unwrap())))),
            "M23: {:?} is written on a cell the highlight names, as its tip reads",
            text.text()
        );
    }
    assert_eq!(
        texts(&s, Part::Legend).len(),
        2,
        "M23: a key from zero to the highest where not all fit"
    );
    let rows: Vec<serde_json::Value> = (0..32)
        .map(|d| serde_json::json!({"h": "09:00", "d": format!("D{d}"), "v": d}))
        .collect();
    let e = scene_of(&intent(
        "matrix",
        &serde_json::json!({"x": "h", "row": "d", "y": "v"}),
        &rows,
    ))
    .unwrap_err();
    assert!(
        e.to_string()
            .contains("more than 31 distinct rows, more than form matrix draws"),
        "{e}"
    );
}

#[test]
fn m23_a_matrix_too_narrow_for_its_column_names_thins_them_and_keeps_the_named_one() {
    // Forty weeks: no column is wide enough for its name.
    let weeks: Vec<String> = (1..=40).map(|w| format!("W{w:02}")).collect();
    let rows: Vec<serde_json::Value> = weeks
        .iter()
        .enumerate()
        .flat_map(|(i, w)| {
            ["A", "B"].map(|r| serde_json::json!({"week": w, "team": r, "n": 1_000 + i}))
        })
        .collect();
    let mut v = intent(
        "matrix",
        &serde_json::json!({"x": "week", "row": "team", "y": "n"}),
        &rows,
    );
    v["title"] = "Team B peaks in W17".into();
    v["highlight"] = serde_json::json!(["B", "W17"]);
    let s = scene_of(&v).unwrap();
    let e = engine();
    // Its cells are too small even for the headline's two figures: the
    // named cell is ringed with no number, and the key reads its shade.
    assert_eq!(
        s.part(Part::Guide)
            .filter(|i| matches!(i.shape, Shape::Line { .. }))
            .count(),
        1,
        "M23: the named cell is ringed"
    );
    assert!(
        texts(&s, Part::Value).is_empty(),
        "M23: a named cell too small for two figures carries no number"
    );
    assert!(
        !texts(&s, Part::Legend).is_empty(),
        "M23: the key reads the named cell's shade"
    );
    let names: Vec<&Item> = s
        .part(Part::AxisLabel)
        .filter(|i| i.text().is_some_and(|t| !["A", "B"].contains(&t)))
        .collect();
    let drawn: Vec<String> = names
        .iter()
        .filter_map(|i| i.text().map(String::from))
        .collect();
    assert!(
        drawn.iter().all(|t| !t.contains('…')),
        "M23: no column name is cut, {drawn:?}"
    );
    assert!(
        drawn.len() > 1 && drawn.len() < weeks.len(),
        "M23: the column names are thinned, {drawn:?}"
    );
    let inked: Vec<&&Item> = names
        .iter()
        .filter(|i| i.emphasis == Emphasis::Ink)
        .collect();
    assert_eq!(
        inked.iter().filter_map(|i| i.text()).collect::<Vec<_>>(),
        ["W17"],
        "M23: the named column's name is drawn, in ink"
    );
    // Every n-th column is named, from the first, except where one would
    // touch the named column's name.
    let at = |t: &str| weeks.iter().position(|w| w == t).unwrap();
    let others: Vec<usize> = drawn
        .iter()
        .filter(|t| *t != "W17")
        .map(|t| at(t))
        .collect();
    let step = others[1] - others[0];
    assert!(
        step > 1 && others[0] == 0 && others.iter().all(|i| i % step == 0),
        "M23: evenly thinned, every {step}th, {drawn:?}"
    );
    let named_at = at("W17");
    for k in (0..weeks.len()).step_by(step) {
        assert!(
            others.contains(&k) || k == named_at || k.abs_diff(named_at) < step,
            "M23: {} is left out though it is clear of W17, {drawn:?}",
            weeks[k]
        );
    }
    let boxes: Vec<skia_safe::Rect> = names.iter().map(|i| text_box(&e, i)).collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(!overlaps(a, b), "M23: two column names touch, {drawn:?}");
        }
    }
}

#[test]
fn m21_small_multiples_share_one_scale_with_a_panel_per_series() {
    let s = scene("small-multiples");
    assert_eq!(
        texts(&s, Part::Legend),
        ["SMB", "Mid-market", "Enterprise", "Partner-sourced"],
        "M21: a named panel per series"
    );
    let ticks = texts(&s, Part::AxisLabel);
    for tick in ["0%", "20%", "40%"] {
        assert_eq!(
            ticks.iter().filter(|t| *t == tick).count(),
            4,
            "M21: every panel reads the same scale, {ticks:?}"
        );
    }
    let lines: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Line { .. }))
        .collect();
    assert_eq!(lines.len(), 4, "M21: each panel draws its own line");
    let named: Vec<Emphasis> = lines.iter().map(|l| l.emphasis).collect();
    assert_eq!(
        named,
        [
            Emphasis::Muted,
            Emphasis::Bad,
            Emphasis::Muted,
            Emphasis::Muted
        ],
        "M21: the named panel in red for a bad finding"
    );
    let context = s
        .part(Part::Guide)
        .filter(|g| g.emphasis == Emphasis::Grid && matches!(g.shape, Shape::Line { .. }))
        .count();
    assert_eq!(
        context, 12,
        "M21: every other series faint behind each panel"
    );
    // Two named panels both take the accent; thirteen are refused.
    let mut v = fixture("small-multiples");
    v["highlight"] = serde_json::json!(["SMB", "Mid-market"]);
    let s = scene_of(&v).unwrap();
    assert_eq!(
        s.marks()
            .filter(|m| matches!(m.shape, Shape::Line { .. }) && m.emphasis == Emphasis::Bad)
            .count(),
        2,
        "M21"
    );
    let rows: Vec<serde_json::Value> = (0..13)
        .flat_map(|p| {
            ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": format!("P{p}"), "v": p}))
        })
        .collect();
    let e = scene_of(&intent(
        "small-multiples",
        &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
        &rows,
    ))
    .unwrap_err();
    assert!(
        e.to_string()
            .starts_with("fields.series: 13 panels is more than"),
        "{e}"
    );
}

/// K4 on small multiples: the named panel's end value takes its line's
/// colour, red for a bad finding, and the other panels' end values stay
/// muted.
#[test]
fn k4_small_multiples_named_end_value_takes_its_line_colour() {
    let s = scene("small-multiples");
    let lines: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Line { .. }))
        .collect();
    let values: Vec<&Item> = s.part(Part::Value).collect();
    assert_eq!(values.len(), lines.len(), "K4: one end value per panel");
    for (line, value) in lines.iter().zip(&values) {
        let text = value.text().unwrap_or_default();
        if line.highlighted {
            assert_eq!(
                (value.emphasis, value.color),
                (line.emphasis, line.color),
                "K4: the named panel's {text} takes its line's colour"
            );
        } else {
            assert_eq!(
                value.emphasis,
                Emphasis::Muted,
                "K4: an unnamed panel's {text} is muted"
            );
        }
    }
}

/// Each small-multiples panel's end value stands apart from the next
/// panel's value axis, with a blank at least as wide as the value itself
/// between them, so "23%" and the next panel's "20%" never read as one row.
#[test]
fn small_multiples_end_values_stand_apart_from_the_next_panels_ticks() {
    let e = engine();
    for name in ["small-multiples", "worst-case/small-multiples-worst"] {
        let intent = tiles_intent::parse(&fixture(name).to_string()).unwrap();
        for step in 0..=115 {
            let width = 280.0 + 8.0 * f32::from(u8::try_from(step).unwrap());
            let opts = Options {
                width,
                ..Options::default()
            };
            let s = e.scene(&intent, &opts).unwrap();
            // A panel row starts at its names' baseline.
            let mut starts: Vec<f32> = s.part(Part::Legend).map(|n| text_box(&e, n).top).collect();
            starts.sort_by(f32::total_cmp);
            let row = |b: &skia_safe::Rect| starts.iter().filter(|t| **t <= b.top).count();
            let ticks: Vec<skia_safe::Rect> =
                s.part(Part::AxisLabel).map(|t| text_box(&e, t)).collect();
            for value in s.part(Part::Value) {
                let v = text_box(&e, value);
                let next = ticks
                    .iter()
                    .filter(|t| row(t) == row(&v) && t.left > v.left)
                    .map(|t| t.left)
                    .fold(f32::INFINITY, f32::min);
                if next.is_finite() {
                    let text = value.text().unwrap_or_default();
                    assert!(
                        next - v.right >= v.width(),
                        "{name} at {width}: {text} ends {:.1} px before the next panel's ticks, \
                         under its own width {:.1}",
                        next - v.right,
                        v.width()
                    );
                }
            }
        }
    }
}

#[test]
fn small_multiples_panel_names_sharing_a_long_start_print_apart() {
    let names = [
        "Payment links paid by card in Germany, Austria and Switzerland",
        "Payment links paid by card in Germany, Austria and Liechtenstein",
        "Payment links paid by card in Germany, Austria and Luxembourg",
        "Payment links paid by card in Germany, Austria and Belgium",
        "Payment links paid by card in Germany, Austria and the Netherlands",
    ];
    let rows: Vec<serde_json::Value> = names
        .iter()
        .enumerate()
        .flat_map(|(i, s)| ["Q1", "Q2"].map(|q| serde_json::json!({"q": q, "s": s, "v": i + 1})))
        .collect();
    let s = scene_of(&intent(
        "small-multiples",
        &serde_json::json!({"x": "q", "y": "v", "series": "s"}),
        &rows,
    ))
    .unwrap();
    let printed = texts(&s, Part::Legend);
    assert_eq!(printed.len(), names.len(), "{printed:?}");
    assert!(
        printed.iter().any(|t| t.contains('\u{2026}')),
        "the names are cut to fit their panels: {printed:?}"
    );
    let distinct: std::collections::HashSet<&String> = printed.iter().collect();
    assert_eq!(
        distinct.len(),
        names.len(),
        "two panel names print alike: {printed:?}"
    );
}

#[test]
fn an_axis_title_sits_under_the_value_axis_of_a_form_that_draws_one() {
    let title_under = |s: &Scene, title: &str| {
        let t = s
            .part(Part::AxisLabel)
            .find(|i| i.text() == Some(title))
            .unwrap_or_else(|| panic!("no axis title {title}"));
        let Shape::Text { y, .. } = t.shape else {
            unreachable!()
        };
        let ticks_y = s
            .part(Part::AxisLabel)
            .filter(|i| {
                i.text()
                    .is_some_and(|x| x.chars().next().is_some_and(|c| c.is_ascii_digit()))
            })
            .map(|i| i.bounds().bottom)
            .fold(f32::MIN, f32::max);
        assert!(y > ticks_y, "{title} sits under the tick labels");
        assert!(
            t.bounds().bottom < s.card.bottom,
            "{title} stays on the card"
        );
    };
    let s = scene_of(&gallery("bullet")).unwrap();
    title_under(&s, "€ thousand");
    let s = scene_of(&gallery("dumbbell")).unwrap();
    title_under(&s, "Minutes");
    // The lollipop's average keeps the measure's currency.
    let s = scene_of(&gallery("lollipop")).unwrap();
    assert!(
        texts(&s, Part::AxisLabel).contains(&"Average €103".to_string()),
        "T7: the average carries the unit"
    );
    // A form with no value axis along the bottom refuses one, and the MCP
    // route leaves it out with a note.
    let mut v = fixture("column");
    v["axis"] = "Signups".into();
    let e = scene_of(&v).unwrap_err();
    assert_eq!(
        e.to_string(),
        "axis: form column draws no value axis along the bottom; drop axis and name the unit \
         in the subtitle"
    );
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.axis, None);
    assert!(intent.notes.contains(
        &"Form column draws no value axis along the bottom, so Tiles left axis out.".into()
    ));
}

/// The one row a refusal of list rows shows (ADR-081) is a row the published
/// schema takes, and it draws in every form: alone, or with a second period
/// where the form needs two.
#[test]
fn the_row_a_list_row_refusal_shows_draws_in_every_form() {
    let mut list = fixture("column");
    list["data"]["rows"] = serde_json::json!([["W1", 90]]);
    let fix = tiles_intent::parse(&list.to_string()).unwrap_err().fix;
    let (shown, _) = fix
        .strip_prefix("send data as ")
        .and_then(|f| f.split_once(" with your own rows"))
        .unwrap();
    let data: serde_json::Value = serde_json::from_str(shown).unwrap();
    let row = data["rows"][0].as_object().unwrap();
    let schema = tiles_intent::schema::intent_schema(&[]);
    let items = &schema["properties"]["data"]["oneOf"][0]["properties"]["rows"]["items"];
    assert_eq!(items["type"], "object");
    let kinds = items["additionalProperties"]["type"].as_array().unwrap();
    for (name, cell) in row {
        let kind = if cell.is_number() { "number" } else { "string" };
        assert!(kinds.contains(&kind.into()), "{name}: {cell}");
    }
    let of = |kind: RoleKind| {
        let number = kind == RoleKind::Number;
        row.iter()
            .filter(move |(_, cell)| cell.is_number() == number)
            .map(|(name, _)| name.clone())
            .rev()
            .cycle()
    };
    for form in engine().forms() {
        let (mut text, mut numbers) = (of(RoleKind::Category), of(RoleKind::Number));
        let fields: serde_json::Map<String, serde_json::Value> = form
            .roles
            .iter()
            .filter(|role| role.required)
            .map(|role| {
                // A timeline's start and end are category roles that take
                // numbers or ISO dates, not any text.
                let placed =
                    form.name == "timeline" && matches!(role.name.as_str(), "start" | "end");
                let column = match role.kind {
                    RoleKind::Category if !placed => text.next(),
                    _ => numbers.next(),
                };
                (role.name.clone(), column.unwrap().into())
            })
            .collect();
        let mut v = serde_json::json!({
            "form": form.name, "title": "Example", "claim": { "kind": "compare", "tone": "neutral" },
            "fields": fields, "data": data,
        });
        if let Err(e) = scene_of(&v) {
            // A form over time needs a second period, a donut a second part.
            let e = e.to_string();
            assert!(
                e.contains("add rows for a second period")
                    || e.contains("add a row for each other part"),
                "{e}"
            );
            let mut second = row.clone();
            second["name"] = "B".into();
            v["data"]["rows"]
                .as_array_mut()
                .unwrap()
                .push(second.into());
            scene_of(&v).unwrap_or_else(|e| panic!("{}: {e}", form.name));
        }
    }
}

/// The house type, the maintainer's pick A: Inter Medium, the bundled static
/// weight 500, for the dashboard heading at 16 px tracked -0.01 em and for
/// every card title (T10).
const HEADING_SIZE: f32 = 16.0;
const HEADING_LINE: f32 = 20.0;
const HEADING_TRACKING_EM: f32 = -0.01;
const TITLE_TRACKING_EM: f32 = -0.01;
const MEDIUM: u16 = 500;

/// Headings of a short and a wrapping title, with a note and without, in
/// the card's bar and in the pane, at widths that keep them on one line
/// and that wrap them.
fn headings(e: &Engine) -> Vec<(String, Scene)> {
    let long = "Payments by region and method, second quarter 2026 (EUR)";
    let mut out = Vec::new();
    for width in [280.0, 600.0, 1000.0] {
        for &theme in Theme::all() {
            let opts = Options {
                width,
                theme,
                cell_height: Some(19.0),
            };
            for (title, note) in [("Shop, last 12 months", Some("Example data")), (long, None)] {
                let at = format!("{title:?} at {width} in {}", theme.name());
                out.push((format!("heading {at}"), e.heading(title, note, &opts)));
                out.push((
                    format!("pane heading {at}"),
                    e.pane_heading(title, note, None, &opts),
                ));
            }
        }
    }
    out
}

#[test]
fn t10_the_heading_is_type_a() {
    let e = engine();
    let mut wrapped = 0;
    for (at, scene) in headings(&e) {
        let titles: Vec<&Item> = scene.part(Part::Title).collect();
        assert!(!titles.is_empty(), "T10 {at}: no title");
        wrapped += usize::from(titles.len() > 1);
        let mut last: Option<f32> = None;
        for title in titles {
            let Shape::Text { style, y, .. } = &title.shape else {
                panic!("T10 {at}: a title is text")
            };
            if let Some(last) = last {
                assert!(
                    (y - last - HEADING_LINE).abs() < 1e-3,
                    "T10 {at}: the heading's lines are {} px apart, not 20",
                    y - last
                );
            }
            last = Some(*y);
            assert_eq!(
                (style.size, style.weight, style.drawn_weight()),
                (HEADING_SIZE, MEDIUM, MEDIUM),
                "T10 {at}: the heading is Inter Medium at 16 px"
            );
            assert!(
                (style.tracking_em - HEADING_TRACKING_EM).abs() < 1e-6,
                "T10 {at}: the heading is tracked -0.01 em, not {}",
                style.tracking_em
            );
        }
    }
    assert!(
        wrapped > 0,
        "T10: no heading wrapped, so no line height was seen"
    );
}

#[test]
fn t10_card_titles_and_values_are_type_a() {
    let e = engine();
    let t = &e.tokens().text;
    assert_eq!(
        (t.title_weight, t.value_weight),
        (MEDIUM, MEDIUM),
        "T10: the theme's card title and value weights"
    );
    assert!(
        (t.title_tracking_em - TITLE_TRACKING_EM).abs() < 1e-6,
        "T10: the theme's card title tracking is {}, not -0.01 em",
        t.title_tracking_em
    );
    for form in e.forms() {
        let s = scene(&form.name);
        let titles: Vec<&Item> = s.part(Part::Title).collect();
        assert!(!titles.is_empty(), "T10 {}: no title", form.name);
        for title in titles {
            let Shape::Text { style, .. } = &title.shape else {
                panic!("T10 {}: a title is text", form.name)
            };
            assert_eq!(
                (style.weight, style.drawn_weight()),
                (MEDIUM, MEDIUM),
                "T10 {}: the card title draws Inter Medium",
                form.name
            );
            assert!(
                (style.tracking_em - TITLE_TRACKING_EM).abs() < 1e-6,
                "T10 {}: the card title is tracked -0.01 em",
                form.name
            );
        }
    }
}

/// How much of each pixel is ink, from 0 to 1, along the channel where
/// `ink` and `ground` differ most.
fn coverage(rgba: &[u8], ink: Rgba, ground: Rgba) -> Vec<f32> {
    let (ink, ground) = ([ink.r, ink.g, ink.b], [ground.r, ground.g, ground.b]);
    let c = (0..3)
        .max_by_key(|&c| ink[c].abs_diff(ground[c]))
        .expect("three channels");
    let (lo, span) = (
        f32::from(ground[c]),
        f32::from(ink[c]) - f32::from(ground[c]),
    );
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| ((f32::from(p[c]) - lo) / span).clamp(0.0, 1.0))
        .collect()
}

/// The ink's box (left, top, right, bottom, in whole pixels, a pixel
/// counting once it is half covered) and its mass (the sum of coverage)
/// inside `area`, of an image `width` pixels wide.
fn ink(
    cover: &[f32],
    width: usize,
    area: (usize, usize, usize, usize),
) -> ((usize, usize, usize, usize), f32) {
    let (left, top, right, bottom) = area;
    let mut bx = (usize::MAX, usize::MAX, 0, 0);
    let mut mass = 0.0;
    for row in top..bottom {
        for col in left..right {
            let cover = cover[row * width + col];
            mass += cover;
            if cover >= 0.5 {
                bx = (
                    bx.0.min(col),
                    bx.1.min(row),
                    bx.2.max(col + 1),
                    bx.3.max(row + 1),
                );
            }
        }
    }
    (bx, mass)
}

/// The text drawn alone from the bundled static Inter file of `weight` at
/// `size` and `tracking_em`, glyph by glyph with no shaping, its baseline at
/// (`x`, `y`) on an image `width` by `height`: the coverage of each pixel.
fn drawn_alone(
    text: &str,
    (weight, size, tracking_em): (u16, f32, f32),
    (x, y): (f32, f32),
    (width, height): (i32, i32),
) -> Vec<f32> {
    use skia_safe::{Color, Data, Font, FontHinting, FontMgr, Paint, surfaces};
    let bytes: &[u8] = match weight {
        400 => include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        500 => include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        _ => include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
    };
    let face = FontMgr::new()
        .new_from_data(Data::new_copy(bytes), None)
        .expect("the bundled Inter file should load");
    let mut font = Font::from_typeface(&face, size);
    font.set_hinting(FontHinting::None);
    font.set_subpixel(true);
    font.set_linear_metrics(true);
    let glyphs = font.str_to_glyphs_vec(text);
    let mut widths = vec![0.0; glyphs.len()];
    font.get_widths(&glyphs, &mut widths);
    let mut xs = Vec::with_capacity(glyphs.len());
    let mut at = 0.0;
    for w in widths {
        xs.push(at);
        at += w + tracking_em * size;
    }
    let mut surface = surfaces::raster_n32_premul((width, height)).expect("a surface");
    let canvas = surface.canvas();
    canvas.clear(Color::BLACK);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    paint.set_color(Color::WHITE);
    // Filled outlines, as the card draws its text (ADR-010), not a text
    // blob, which Skia sets with its own contrast.
    for (glyph, at) in glyphs.iter().zip(xs) {
        if let Some(path) = font.get_path(*glyph) {
            canvas.draw_path(&path.with_offset((x + at, y)), &paint);
        }
    }
    let info = skia_safe::ImageInfo::new(
        (width, height),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Unpremul,
        None,
    );
    let row = usize::try_from(width).unwrap() * 4;
    let mut rgba = vec![0; row * usize::try_from(height).unwrap()];
    assert!(surface.read_pixels(&info, &mut rgba, row, (0, 0)));
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| f32::from(p[0]) / 255.0)
        .collect()
}

#[test]
fn t10_the_drawn_heading_has_inter_mediums_measure() {
    use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};
    let engine = engine();
    let title = "Shop, last 12 months";
    for &theme in Theme::all() {
        let opts = Options {
            width: 600.0,
            theme,
            cell_height: Some(19.0),
        };
        let scene = engine.heading(title, None, &opts);
        let Some(Shape::Text { x, y, .. }) = scene.part(Part::Title).next().map(|i| &i.shape)
        else {
            panic!("T10: the heading has a title")
        };
        let png = engine.png(&scene, 1.0).expect("the heading draws");
        let image = Image::from_encoded(Data::new_copy(&png)).expect("a PNG");
        let (w, h) = (image.width(), image.height());
        let row = usize::try_from(w).unwrap() * 4;
        let mut rgba = vec![0; row * usize::try_from(h).unwrap()];
        assert!(image.read_pixels(
            &ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None),
            &mut rgba,
            row,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        ));
        let pal = engine.tokens().palette(theme);
        let width = usize::try_from(w).unwrap();
        // The bar's inside, clear of its rounded edge: whole pixels of a
        // bar on the image, a corner's radius in from each side, so no
        // pixel outside a rounded corner (transparent, which reads as ink
        // on a light card) is measured, whatever radius the tokens give.
        let corner = engine.tokens().card.radius.ceil();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let area = (
            (scene.card.left + corner).ceil() as usize,
            scene.card.top.ceil() as usize + 2,
            (scene.card.right - corner).floor() as usize,
            scene.card.bottom.floor() as usize - 2,
        );
        let (drawn, drawn_mass) = ink(&coverage(&rgba, pal.ink, pal.card), width, area);
        let want = |weight, size, tracking| {
            let alone = drawn_alone(title, (weight, size, tracking), (*x, *y), (w, h));
            ink(&alone, width, area)
        };
        let ((wanted, wanted_mass), at) = (
            want(MEDIUM, HEADING_SIZE, HEADING_TRACKING_EM),
            format!("in {}", theme.name()),
        );
        let near = |a: (usize, usize, usize, usize), b: (usize, usize, usize, usize)| {
            a.0.abs_diff(b.0) <= 1
                && a.1.abs_diff(b.1) <= 1
                && a.2.abs_diff(b.2) <= 1
                && a.3.abs_diff(b.3) <= 1
        };
        assert!(
            near(drawn, wanted),
            "T10 {at}: the heading's ink box {drawn:?} is not Inter Medium's at 16 px tracked -0.01 em, {wanted:?}"
        );
        assert!(
            (drawn_mass / wanted_mass - 1.0).abs() < 0.03,
            "T10 {at}: the heading's ink {drawn_mass} is not Inter Medium's {wanted_mass}"
        );
        // The measure tells the pick from its neighbours.
        for (other, what) in [
            ((600, HEADING_SIZE, HEADING_TRACKING_EM), "SemiBold"),
            ((MEDIUM, 18.0, HEADING_TRACKING_EM), "18 px"),
            ((MEDIUM, HEADING_SIZE, 0.0), "no tracking"),
        ] {
            let (b, m) = want(other.0, other.1, other.2);
            assert!(
                !near(b, wanted) || (m / wanted_mass - 1.0).abs() >= 0.03,
                "T10 {at}: the measure cannot tell {what} from the pick"
            );
        }
    }
}

/// The top and bottom of a text item: its line, by its size.
fn text_rows(item: &Item) -> (f32, f32) {
    match &item.shape {
        Shape::Text { y, style, .. } => (y - style.size, *y),
        _ => panic!("not text"),
    }
}

/// The box of the pane's chip on a heading: the one 24 px tall.
fn chip_box(s: &Scene) -> Option<skia_safe::Rect> {
    s.items
        .iter()
        .map(Item::bounds)
        .find(|b| (b.bottom - b.top - 24.0).abs() < 0.01)
}

/// The pane heading's chip keeps to the title's own lines (ADR-070,
/// ADR-117): beside the title it is centred on the first line, and on a
/// line of its own it moves down by exactly the title's line step for each
/// line the title wraps to, so it stays centred in the room left under the
/// title however the heading's type is set.
#[test]
fn the_panes_chip_keeps_to_the_titles_lines() {
    let e = engine();
    let chip = tiles_engine::pane::Chip {
        column: "region",
        value: "France",
    };
    let long = "Payments by region, method and settlement country, second quarter 2026, in euros \
                (EUR), before refunds and chargebacks";
    // The chip's middle, the title's baselines and their step.
    let place = |title: &str, width: f32| {
        let opts = Options {
            width,
            theme: light(),
            cell_height: Some(19.0),
        };
        let s = e.pane_heading(title, Some("Read from the dev build"), Some(chip), &opts);
        let ys: Vec<f32> = s
            .part(Part::Title)
            .filter_map(|i| match &i.shape {
                Shape::Text { y, .. } => Some(*y),
                _ => None,
            })
            .collect();
        let b = chip_box(&s).expect("the chip's box");
        (f32::midpoint(b.top, b.bottom), ys, s.card.top)
    };
    // Beside the title: centred on the first of two lines.
    let (mid, ys, top) = place(long, 1000.0);
    assert!(ys.len() > 1, "the title should wrap at 1000");
    let step = ys[1] - ys[0];
    assert!(
        (mid - (top + step / 2.0)).abs() < 0.01,
        "the chip beside the title is centred {} px under the title's top, not on its first line's middle, {}",
        mid - top,
        step / 2.0
    );
    // Under the title: one title line, then more.
    for width in [280.0, 320.0] {
        let (one, ys, _) = place("Shop", width);
        assert_eq!(ys.len(), 1, "a short title is one line at {width}");
        let (mid, ys, top) = place(long, width);
        assert!(
            ys.len() > 2,
            "the long title should wrap to three lines or more at {width}"
        );
        let step = ys[1] - ys[0];
        #[allow(clippy::cast_precision_loss)]
        let want = one + (ys.len() - 1) as f32 * step;
        assert!(
            (mid - want).abs() < 0.01,
            "under {} title lines {step} px apart at {width}, the chip's middle is {} px under the title's top, not {}",
            ys.len(),
            mid - top,
            want - top
        );
    }
}

/// The pane's heading keeps no line empty for the chip (ADR-204): the note
/// stands directly under the title, as close as under a title in a card's
/// bar, at every width, and above the title is one row of the pane's
/// cells, so the title is clear of the window's edge. The title is in the
/// theme's ink.
#[test]
fn the_panes_note_stands_directly_under_its_title_below_a_row_of_air() {
    let e = engine();
    let t = &e.tokens().text;
    let long = "Payments by region and method, second quarter 2026 (EUR)";
    // A text's baseline.
    let base = |i: &Item| text_rows(i).1;
    // From a title's last baseline to its note's, where the note is under
    // it: a wrapped title in a card's bar.
    let bar = e.heading(
        long,
        Some("Example data"),
        &Options {
            width: 320.0,
            ..Options::default()
        },
    );
    assert!(bar.part(Part::Title).count() > 1, "the bar's title wraps");
    let under = base(bar.part(Part::Subtitle).next().unwrap())
        - base(bar.part(Part::Title).last().unwrap());
    for &theme in Theme::all() {
        let ink = e.tokens().palette(theme).ink;
        for width in [280.0, 320.0, 470.0, 632.0, 1000.0, 1600.0] {
            for cell in [16.0, 19.0, 22.5] {
                for title in ["Acme Cloud · Q4 2026", long] {
                    let at = format!("{title:?} at {width} on {cell} px rows, {}", theme.name());
                    let opts = Options {
                        width,
                        theme,
                        cell_height: Some(cell),
                    };
                    let s = e.pane_heading(title, Some("Example data"), None, &opts);
                    let titles: Vec<&Item> = s.part(Part::Title).collect();
                    assert!(
                        (s.card.top - cell).abs() < 0.01,
                        "{at}: the title's lines begin {} px down, not one row",
                        s.card.top
                    );
                    let first = text_rows(titles[0]);
                    assert!(
                        first.0 >= cell && first.1 <= cell + HEADING_LINE,
                        "{at}: the title's first line ({}..{}) leaves its line under the air",
                        first.0,
                        first.1
                    );
                    let note = s.part(Part::Subtitle).next().expect("the note");
                    let gap = base(note) - base(titles[titles.len() - 1]);
                    assert!(
                        (gap - under).abs() < 0.01,
                        "{at}: the note's baseline is {gap} px under the title's, not {under}"
                    );
                    for title in &titles {
                        assert_eq!(title.color, ink, "{at}: the title is in ink");
                    }
                    // What the heading takes: air, title, gap, note, and
                    // less than a row, the heading's gap and the 3 px a
                    // chip under the title is taller than the note over.
                    #[allow(clippy::cast_precision_loss)]
                    let text = cell
                        + titles.len() as f32 * HEADING_LINE
                        + t.subtitle_gap
                        + s.part(Part::Subtitle).count() as f32 * t.subtitle_line;
                    assert!(
                        s.height >= text && s.height < text + 4.0 + 3.0 + cell,
                        "{at}: {} px tall around {text} px of lines",
                        s.height
                    );
                }
            }
        }
    }
}

/// Where the chip has no room beside the title, it stands under it in the
/// note's place while a value is focused (ADR-204): the note is not drawn,
/// the chip sits inside the heading's text box, and the heading is as tall
/// with the chip as without, so a focus moves no card.
#[test]
fn the_panes_chip_under_its_title_stands_in_the_notes_place() {
    let e = engine();
    let chip = tiles_engine::pane::Chip {
        column: "region",
        value: "France",
    };
    let long = "Payments by region, method and settlement country, second quarter 2026, in euros \
                (EUR), before refunds and chargebacks";
    for width in [280.0, 320.0] {
        for title in ["Shop", "Payments by region and method", long] {
            for note in [None, Some("Read from the dev build")] {
                let opts = Options {
                    width,
                    theme: light(),
                    cell_height: Some(19.0),
                };
                let at = format!("{title:?} with {note:?} at {width}");
                let s = e.pane_heading(title, note, Some(chip), &opts);
                let bare = e.pane_heading(title, note, None, &opts);
                assert_eq!(s.card, bare.card, "{at}: a focus moves the text box");
                assert_eq!(s.height, bare.height, "{at}: a focus changes the height");
                assert_eq!(texts(&s, Part::Subtitle), [""; 0], "{at}");
                assert_eq!(
                    texts(&bare, Part::Subtitle).is_empty(),
                    note.is_none(),
                    "{at}: the note without a focus"
                );
                #[allow(clippy::cast_precision_loss)]
                let under = s.card.top + s.part(Part::Title).count() as f32 * HEADING_LINE;
                let b = chip_box(&s).expect("the chip's box");
                assert!(
                    b.top >= under - 0.01 && b.bottom <= s.height + 0.01,
                    "{at}: the chip ({}..{}) leaves the room under the title ({under}..{})",
                    b.top,
                    b.bottom,
                    s.height
                );
                assert!(
                    b.top - under < 4.0,
                    "{at}: the chip stands {} px under the title",
                    b.top - under
                );
                // With a note the heading is no taller for the chip than
                // the rows its lines take anyway.
                if note.is_some() {
                    let t = &e.tokens().text;
                    #[allow(clippy::cast_precision_loss)]
                    let lines = 19.0
                        + s.part(Part::Title).count() as f32 * HEADING_LINE
                        + t.subtitle_gap
                        + t.subtitle_line;
                    assert!(
                        s.height < lines + 4.0 + 3.0 + 19.0,
                        "{at}: {} px tall around {lines} px of lines",
                        s.height
                    );
                }
            }
        }
    }
}

/// In half a window a title on one line still leaves the chip less than
/// three fifths of the width beside it, so the chip stands under the title
/// in the note's place while a value is focused (ADR-204): the note is not
/// drawn, the chip is whole and clear of the title, and the heading is as
/// tall with the chip as without.
#[test]
fn a_short_title_gives_the_panes_chip_the_notes_place_in_half_a_window() {
    let e = engine();
    let chip = tiles_engine::pane::Chip {
        column: "plan",
        value: "Enterprise",
    };
    for width in [470.0, 632.0, 800.0] {
        let opts = Options {
            width,
            theme: dark(),
            cell_height: Some(16.0),
        };
        let title = "Acme Cloud · Q4 2026";
        let s = e.pane_heading(title, Some("Example data"), Some(chip), &opts);
        let bare = e.pane_heading(title, Some("Example data"), None, &opts);
        assert_eq!(
            s.height, bare.height,
            "a focus changes the height at {width}"
        );
        assert_eq!(s.card, bare.card, "a focus moves the text box at {width}");
        assert_eq!(texts(&bare, Part::Subtitle), ["Example data"], "at {width}");
        assert_eq!(texts(&s, Part::Subtitle), [""; 0], "the note at {width}");
        assert_eq!(texts(&s, Part::Title), [title], "at {width}");
        let seen: Vec<&str> = s.items.iter().filter_map(Item::text).collect();
        assert!(
            seen.contains(&"plan") && seen.contains(&"Enterprise"),
            "at {width} the chip is cut: {seen:?}"
        );
        let under = s.card.top + HEADING_LINE;
        let b = chip_box(&s).expect("the chip's box");
        assert!(
            b.top >= under - 0.01 && b.top - under < 4.0,
            "at {width} the chip's top is {} px under the title's line",
            b.top - under
        );
        assert!(b.bottom <= s.height + 0.01, "at {width}");
        assert!(b.left >= 0.0 && b.right <= width, "at {width}");
    }
}

/// The bar-line fixture's rows as a column series and its line, each row
/// giving `trial rate` where the fixture gives it.
fn bar_line_rows(v: &serde_json::Value) -> Vec<serde_json::Value> {
    v["data"]["rows"].as_array().unwrap().clone()
}

/// The centres of the line's points, in data order.
fn line_points(s: &Scene) -> Vec<(f32, f32)> {
    s.marks()
        .filter_map(|m| match m.shape {
            Shape::Circle { cx, cy, .. } => Some((cx, cy)),
            _ => None,
        })
        .collect()
}

/// The role and colour a bar-line's values and right-hand ticks take: the
/// line's own where it meets the 4.5:1 text floor on the card, else muted.
fn bar_line_text(pal: &Palette, line: (Emphasis, Rgba)) -> (Emphasis, Rgba) {
    if line.1.contrast(pal.card) >= 4.5 {
        line
    } else {
        (Emphasis::Muted, pal.muted)
    }
}

#[test]
#[allow(clippy::too_many_lines)] // Covers all M22 invariants on the base fixture in one pass.
fn m22_bar_line_writes_its_columns_and_a_line_on_a_scale_of_its_own() {
    let e = engine();
    let s = without_highlight("bar-line");
    assert_eq!(
        texts(&s, Part::Legend),
        ["Trials", "Visitors", "trial rate"],
        "M22: each column series and the line named"
    );
    let columns: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .collect();
    assert_eq!(columns.len(), 12, "M22: two columns a month");
    let lines: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Line { .. }))
        .collect();
    assert_eq!(lines.len(), 1, "M22: one line");
    assert_ne!(
        lines[0].emphasis,
        Emphasis::Muted,
        "M22: the line takes a series colour of its own, not muted"
    );
    for c in &columns {
        assert_ne!(
            lines[0].color, c.color,
            "M22: the line's colour differs from every column colour"
        );
    }
    // At the most measures drawn, alone or beside a named one, the line still
    // takes a colour no column takes; one more would wrap it onto the first
    // column's, so that card is refused (the refusals are pinned in
    // `m22_too_many_listed_measures_are_refused_under_fields_y_as_sent`).
    for (n, named) in [(5, None), (5, Some("M2"))] {
        let s = listed_measures(&e, "bar-line", n, named).unwrap();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, Shape::Line { .. }))
            .unwrap();
        let mut colours = Vec::new();
        for m in s.marks().filter(|m| matches!(m.shape, Shape::Rect { .. })) {
            if !colours.contains(&m.color) {
                colours.push(m.color);
            }
        }
        assert_eq!(colours.len(), n, "{n} measures, {named:?}: a colour each");
        assert!(
            !colours.contains(&line.color),
            "M22: {n} measures, {named:?}: the line's colour differs from every column's"
        );
        assert!(listed_measures(&e, "bar-line", n + 1, named).is_err());
    }
    let points = line_points(&s);
    assert_eq!(points.len(), 6, "M22: a point a month");
    let values = texts(&s, Part::Value);
    // ADR-257: the line writes its key values only, January's first,
    // February's lowest and June's last and highest.
    assert_eq!(
        values.len(),
        15,
        "M22: every column's value and the line's key values"
    );
    for v in ["312", "4,100", "498", "4,700", "7.6%", "7.5%", "10.6%"] {
        assert!(
            values.iter().any(|t| t == v),
            "M22: {v} written: {values:?}"
        );
    }
    // No left axis because every column carries its value; month labels sit
    // under the plot and right-axis ticks sit right of it.
    let left_ticks: Vec<String> = s
        .part(Part::AxisLabel)
        .filter(|t| text_box(&e, t).right <= s.plot.left)
        .map(|t| t.text().unwrap().to_string())
        .collect();
    assert!(
        left_ticks.is_empty(),
        "M1: values on every column, so no left value axis: {left_ticks:?}"
    );
    assert_eq!(
        labels_under(&e, &s),
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun"],
        "M22: every month labelled"
    );
    let rticks = right_axis(&e, &s);
    assert!(
        rticks.len() >= 2,
        "M22: the line always carries a right-hand axis"
    );
    assert_eq!(
        label_number(rticks[0].text().unwrap()),
        0.0,
        "M22: the right axis starts at zero: {:?}",
        rticks.iter().map(Item::text).collect::<Vec<_>>()
    );
    assert_set_as_the_line(&e, &s, &rticks, "bar-line");
    assert_right_axis_room_and_gridlines(&e, &s, &rticks, "bar-line");
    // The line crosses the columns' own plot area, between the top of the plot
    // and the zero baseline (no separate band above the columns).
    let zero_y = columns
        .iter()
        .map(|c| rect(c).bottom)
        .fold(f32::MIN, f32::max);
    let col_top = columns.iter().map(|c| rect(c).top).fold(f32::MAX, f32::min);
    for &(px, py) in &points {
        assert!(
            px >= s.plot.left && px <= s.plot.right && py >= s.plot.top && py <= zero_y,
            "M22: point ({px}, {py}) lies within the columns' plot rect"
        );
    }
    let lowest_point = points.iter().map(|p| p.1).fold(f32::MIN, f32::max);
    assert!(
        lowest_point > col_top,
        "M22: the line runs across the columns, not in a band above them ({lowest_point} vs {col_top})"
    );
    // Wide paired columns: 2 px pair gap and group gap <= 0.1 of band step.
    let step = rect(columns[2]).left - rect(columns[0]).left;
    for i in 0..6 {
        let (a, b) = (rect(columns[2 * i]), rect(columns[2 * i + 1]));
        let pair_gap = b.left - a.right;
        assert!(
            (pair_gap - 2.0).abs() < 0.05,
            "M22: pair gap is 2 px, got {pair_gap}"
        );
        let pair_w = a.width() + b.width();
        assert!(
            pair_w >= 0.9 * step - pair_gap - 0.5,
            "M22: paired columns cover at least 90% of band step less pair gap"
        );
        if i + 1 < 6 {
            let next_a = rect(columns[2 * (i + 1)]);
            let group_gap = next_a.left - b.right;
            assert!(
                group_gap <= 0.1 * step + 0.5,
                "M22: gap between groups ({group_gap}) <= 0.1 of step ({step})"
            );
        }
    }
    // Each line value sits on a knockout patch: the three key values
    // (ADR-257).
    let knockouts: Vec<skia_safe::Rect> = s
        .part(Part::Knockout)
        .filter_map(|i| match &i.shape {
            Shape::Rect { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(
        knockouts.len(),
        3,
        "M22: every line value sits on a knockout patch"
    );
    // Each point stands over the middle of its month's group.
    for (i, (x, _)) in points.iter().enumerate() {
        let (a, b) = (rect(columns[2 * i]), rect(columns[2 * i + 1]));
        assert!(
            (x - f32::midpoint(a.left, b.right)).abs() < 1.0,
            "M22: point {i} over its group"
        );
    }
    // Hover text names the month, the series, the value and the line's.
    let tip = columns[0].tip.as_deref().unwrap();
    assert_eq!(
        tip, "month: Jan\nmeasure: Trials\npeople: 312\ntrial rate: 7.6%",
        "M22"
    );
}

#[test]
fn m22_the_line_and_the_columns_keep_their_own_scales() {
    let base = scene("bar-line");
    // Scaling the columns by 10x keeps the same gridline count on the fixture,
    // so the zero-anchored line stays at the exact same vertical positions.
    let mut v = fixture("bar-line");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        row["people"] = (row["people"].as_f64().unwrap() * 10.0).into();
    }
    let bigger = scene_of(&v).unwrap();
    let ys = |s: &Scene| -> Vec<f32> { line_points(s).into_iter().map(|(_, y)| y).collect() };
    assert_eq!(
        ys(&base),
        ys(&bigger),
        "M22: scaling the columns 10x does not move the line's vertical scale"
    );
    // Halving the line changes its right-axis scale (and tick label width)
    // without changing any column's vertical scale (top and bottom stay exact).
    let mut v = fixture("bar-line");
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        if let Some(r) = row["trial rate"].as_f64() {
            row["trial rate"] = (r / 2.0).into();
        }
    }
    let halved = scene_of(&v).unwrap();
    let bar_ys = |s: &Scene| -> Vec<(f32, f32)> {
        s.marks()
            .filter(|m| matches!(m.shape, Shape::Rect { .. }))
            .map(|m| {
                let r = rect(m);
                (r.top, r.bottom)
            })
            .collect()
    };
    assert_eq!(
        bar_ys(&base),
        bar_ys(&halved),
        "M22: the line's scale does not move the columns' vertical heights"
    );
}

#[test]
fn m22_the_line_takes_one_value_per_category_from_any_of_its_rows() {
    // Given on every row of its month, the value is drawn once, not added.
    let mut v = fixture("bar-line");
    let rows = bar_line_rows(&v);
    let mut repeated = rows;
    for pair in repeated.chunks_mut(2) {
        let rate = pair[0]["trial rate"].clone();
        pair[1]["trial rate"] = rate;
    }
    v["data"]["rows"] = repeated.clone().into();
    let s = scene_of(&v).unwrap();
    assert_eq!(
        line_points(&s),
        line_points(&scene("bar-line")),
        "M22: a repeated value is the same point"
    );
    assert!(texts(&s, Part::Value).contains(&"7.6%".to_string()));
    // Two different values for one month are refused, naming the row.
    repeated[1]["trial rate"] = 9.9.into();
    v["data"]["rows"] = repeated.into();
    let e = scene_of(&v).unwrap_err().to_string();
    assert_eq!(
        e,
        "data.rows[1]: gives the line \"trial rate\" a second, different value for its \
         category, and a line takes one value per category; send the line's value once per \
         category, or the same value on each of its rows"
    );
    // A row that gives only the line's value is no column of its own.
    let mut v = fixture("bar-line");
    let mut rows: Vec<serde_json::Value> = bar_line_rows(&v)
        .into_iter()
        .map(|mut r| {
            r.as_object_mut().unwrap().remove("trial rate");
            r
        })
        .collect();
    for (m, rate) in ["Jan", "Feb", "Mar", "Apr", "May", "Jun"]
        .iter()
        .zip([7.6, 7.5, 7.9, 8.9, 9.9, 10.6])
    {
        rows.push(serde_json::json!({"month": m, "trial rate": rate}));
    }
    v["data"]["rows"] = rows.into();
    let s = scene_of(&v).unwrap();
    assert_eq!(
        texts(&s, Part::Legend),
        ["Trials", "Visitors", "trial rate"],
        "M22: line-only rows add no series"
    );
    assert_eq!(line_points(&s), line_points(&scene("bar-line")), "M22");
}

#[test]
fn m22_one_column_per_category_takes_the_highlight_as_a_column_chart() {
    let rows: Vec<serde_json::Value> = [(820, 2.1), (910, 2.4), (870, 3.9), (940, 2.2)]
        .iter()
        .enumerate()
        .map(|(i, (o, r))| serde_json::json!({"week": format!("W{}", i + 1), "orders": o, "refund rate": r}))
        .collect();
    let mut v = intent(
        "bar-line",
        &serde_json::json!({"x": "week", "y": "orders", "line": "refund rate"}),
        &rows,
    );
    v["line_unit"] = "percent".into();
    v["highlight"] = serde_json::json!(["W3"]);
    v["claim"]["tone"] = "bad".into();
    let s = scene_of(&v).unwrap();
    assert_eq!(
        texts(&s, Part::Legend),
        ["orders", "refund rate"],
        "M22: the column's measure and the line named"
    );
    let columns: Vec<Emphasis> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .map(|m| m.emphasis)
        .collect();
    assert_eq!(
        columns,
        [
            Emphasis::Series(1),
            Emphasis::Series(1),
            Emphasis::Bad,
            Emphasis::Series(1)
        ],
        "ADR-240, K2: the named week in red, the rest slot 2"
    );
    let named_point = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }) && m.emphasis == Emphasis::Bad)
        .count();
    assert_eq!(named_point, 1, "M22: the named week's point in red");
    let named_values: Vec<String> = s
        .part(Part::Value)
        .filter(|t| t.emphasis == Emphasis::Bad)
        .filter_map(|t| t.text().map(String::from))
        .collect();
    assert_eq!(named_values, ["870", "3.9%"], "K4: the named values in red");
}

#[test]
fn m22_bar_line_refuses_what_grouped_columns_refuse() {
    let rows: Vec<serde_json::Value> = (0..6)
        .flat_map(|s| {
            ["Q1", "Q2"]
                .map(|q| serde_json::json!({"q": q, "s": format!("S{s}"), "v": s + 1, "r": 3}))
        })
        .collect();
    let fields = serde_json::json!({"x": "q", "y": "v", "series": "s", "line": "r"});
    let e = scene_of(&intent("bar-line", &fields, &rows)).unwrap_err();
    assert!(
        e.to_string()
            .starts_with("fields.series: 6 distinct values, at most"),
        "{e}"
    );
    let rows: Vec<serde_json::Value> = (0..61)
        .map(|i| serde_json::json!({"q": format!("D{i}"), "v": i, "r": 1}))
        .collect();
    let e = scene_of(&intent(
        "bar-line",
        &serde_json::json!({"x": "q", "y": "v", "line": "r"}),
        &rows,
    ))
    .unwrap_err();
    assert!(
        e.to_string()
            .starts_with("data.rows: 61 categories is more than form bar-line can label"),
        "{e}"
    );
}

#[test]
fn m22_crowded_values_take_an_axis_and_the_line_keeps_its_last_value() {
    let e = engine();
    let rows: Vec<serde_json::Value> = (0..24)
        .flat_map(|i| {
            let base = 184_000 + 4_200 * i;
            [
                serde_json::json!({"m": format!("M{i:02}"), "k": "Count", "n": 11_800 + 350 * i, "rate": 6.0 + f64::from(i % 5) * 0.37}),
                serde_json::json!({"m": format!("M{i:02}"), "k": "Base", "n": base}),
            ]
        })
        .collect();
    let mut v = intent(
        "bar-line",
        &serde_json::json!({"x": "m", "y": "n", "series": "k", "line": "rate"}),
        &rows,
    );
    v["line_unit"] = "percent".into();
    let s = scene_of(&v).unwrap();
    let ticks = texts(&s, Part::AxisLabel);
    assert!(
        ticks.iter().any(|t| t.ends_with('k') || t.ends_with('K')),
        "M22: the columns read from an axis: {ticks:?}"
    );
    let values: Vec<&Item> = s.part(Part::Value).collect();
    assert!(
        values.iter().all(|t| t.text().unwrap().ends_with('%')),
        "M22: no column value is written where they do not fit"
    );
    let boxes: Vec<skia_safe::Rect> = values.iter().map(|t| text_box(&e, t)).collect();
    // Values stand side by side, or over and under the line, never on
    // each other.
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[i + 1..] {
            assert!(!overlaps(a, b), "M9: the line's values never overlap");
        }
    }
    let last = line_points(&s).last().copied().unwrap();
    assert!(
        boxes.iter().any(|b| (b.center_x() - last.0).abs() < 1.0),
        "M22: the last point keeps its value"
    );
}

/// A crowded bar-line card: `n` months of a count and its base as columns,
/// their rate in percent as the line.
fn crowded_bar_line(n: i32) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = (0..n)
        .flat_map(|i| {
            let rate = 6.0 + f64::from(i % 7) * 0.31 + f64::from(i) * 0.04;
            [
                serde_json::json!({"m": format!("M{i:02}"), "k": "Count", "n": 11_800 + 350 * i, "rate": (rate * 10.0).round() / 10.0}),
                serde_json::json!({"m": format!("M{i:02}"), "k": "Base", "n": 184_000 + 4_200 * i}),
            ]
        })
        .collect();
    let mut v = intent(
        "bar-line",
        &serde_json::json!({"x": "m", "y": "n", "series": "k", "line": "rate"}),
        &rows,
    );
    v["line_unit"] = "percent".into();
    v
}

/// The ticks `ticks` take the line's text colour and the left axis' type.
fn assert_set_as_the_line(e: &Engine, s: &Scene, ticks: &[Item], at: &str) {
    let pal = e.tokens().palette(s.theme);
    let line = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Line { .. }))
        .unwrap();
    let want = bar_line_text(pal, (line.emphasis, line.color));
    for t in ticks {
        assert_eq!(
            (t.emphasis, t.color),
            want,
            "{at}: {:?} takes the line's readable text colour",
            t.text()
        );
        let Shape::Text { style, .. } = &t.shape else {
            unreachable!()
        };
        assert_eq!(
            style.size,
            e.tokens().text.label_size,
            "{at}: the right axis is set as the left axis"
        );
    }
}

/// The category labels under the plot.
fn labels_under(e: &Engine, s: &Scene) -> Vec<String> {
    s.part(Part::AxisLabel)
        .filter(|t| text_box(e, t).top >= s.plot.bottom)
        .map(|t| t.text().unwrap().to_string())
        .collect()
}

/// The number a tick or value label writes.
fn label_number(text: &str) -> f64 {
    text.trim_end_matches('%')
        .replace(',', "")
        .replace('\u{2212}', "-")
        .parse()
        .unwrap_or_else(|_| panic!("{text} is a number"))
}

/// The tick labels right of the plot, as an axis on the right writes them.
fn right_axis(e: &Engine, s: &Scene) -> Vec<Item> {
    s.part(Part::AxisLabel)
        .filter(|t| text_box(e, t).left >= s.plot.right)
        .cloned()
        .collect()
}

/// The ticks `ticks` stay on the card, apart, and clear of every other word
/// and every column on it.
fn assert_clear_of_the_card(e: &Engine, s: &Scene, ticks: &[Item], at: &str) {
    let boxes: Vec<skia_safe::Rect> = ticks.iter().map(|t| text_box(e, t)).collect();
    for (i, b) in boxes.iter().enumerate() {
        assert!(
            b.left >= s.card.left
                && b.right <= s.card.right
                && b.top >= s.card.top
                && b.bottom <= s.card.bottom,
            "{at}: {:?} stays on the card",
            ticks[i].text()
        );
        for other in &boxes[i + 1..] {
            assert!(!overlaps(b, other), "{at}: the right axis' ticks apart");
        }
        for item in &s.items {
            let r = match (&item.part, &item.shape) {
                (Part::Grid, _) => continue,
                (_, Shape::Text { .. }) if ticks.contains(item) => continue,
                (_, Shape::Text { .. }) => text_box(e, item),
                (Part::Mark, Shape::Rect { rect, .. }) => *rect,
                _ => continue,
            };
            assert!(
                !overlaps(b, &r),
                "{at}: {:?} on the right keeps clear of {item:?}",
                ticks[i].text()
            );
        }
    }
}

/// Right-axis room and shared gridlines: every tick on the right stands at
/// least 8 px right of every written line value; each tick sits level with a
/// horizontal gridline across the plot; the right axis has as many ticks as
/// horizontal gridline levels; and no gridline runs through any written value.
fn assert_right_axis_room_and_gridlines(e: &Engine, s: &Scene, ticks: &[Item], at: &str) {
    let line_values: Vec<skia_safe::Rect> = s
        .part(Part::Value)
        .filter(|t| t.text().unwrap().ends_with('%'))
        .map(|t| text_box(e, t))
        .collect();
    let all_values: Vec<skia_safe::Rect> = s.part(Part::Value).map(|t| text_box(e, t)).collect();
    for t in ticks {
        let b = text_box(e, t);
        for v in &line_values {
            assert!(
                b.left - v.right >= 8.0 - 0.01,
                "{at}: {:?} stands 8 px clear of the value at {v:?}",
                t.text()
            );
        }
    }
    let grid: Vec<(f32, f32, f32)> = s
        .part(Part::Grid)
        .filter_map(|g| match &g.shape {
            Shape::Line { points, .. }
                if points.len() == 2 && (points[0].1 - points[1].1).abs() < 0.01 =>
            {
                let (a, b) = (points[0].0, points[1].0);
                Some((points[0].1, a.min(b), a.max(b)))
            }
            _ => None,
        })
        .collect();
    let mut levels: Vec<f32> = grid.iter().map(|g| g.0).collect();
    levels.sort_by(f32::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    assert_eq!(
        levels.len(),
        ticks.len(),
        "{at}: one shared horizontal gridline level per right-axis tick: {levels:?}"
    );
    for t in ticks {
        let Shape::Text { y, style, .. } = &t.shape else {
            unreachable!()
        };
        let mid = y - (0.30 * style.size).round();
        assert!(
            levels.iter().any(|l| (l - mid).abs() < 0.5),
            "{at}: {:?} stands level with its gridline: {levels:?}",
            t.text()
        );
    }
    for &(gy, a, b) in &grid {
        for v in &all_values {
            assert!(
                !(gy >= v.top && gy <= v.bottom && a < v.right && v.left < b),
                "{at}: the gridline at {gy} from {a} to {b} breaks around the value at {v:?}"
            );
        }
    }
}

/// Checks that every point in `points` reads back `rates` from the right-axis
/// `ticks` to within 1/20 of their span.
fn assert_reads_from_right_axis(
    e: &Engine,
    ticks: &[Item],
    points: &[(f32, f32)],
    rates: &[f64],
    at: &str,
) {
    let read: Vec<(f32, f64)> = ticks
        .iter()
        .map(|t| (text_box(e, t).center_y(), label_number(t.text().unwrap())))
        .collect();
    let (lo, hi) = (read[0], read[read.len() - 1]);
    let span = (hi.1 - lo.1).abs();
    assert!(span > 0.0, "{at}: the ticks differ: {read:?}");
    for ((_, y), rate) in points.iter().zip(rates) {
        let got = lo.1 + (hi.1 - lo.1) * f64::from((y - lo.0) / (hi.0 - lo.0));
        assert!(
            (got - rate).abs() <= span / 20.0,
            "{at}: the point of {rate} reads {got} from the right axis {read:?}"
        );
    }
}

#[test]
fn m22_a_crowded_line_reads_from_an_axis_on_the_right() {
    // The line always reads from a zero-anchored right-hand axis in its series
    // colour where that reads on the card, else muted, on the columns' shared
    // gridlines, at every category count and width.
    let e = engine();
    for n in [6, 12, 24, 60] {
        let v = crowded_bar_line(n);
        let rates: Vec<f64> = v["data"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["rate"].as_f64())
            .collect();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [432.0, 640.0, 856.0] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let at = format!("{n} months at {width}");
            let points = line_points(&s);
            assert_eq!(points.len(), rates.len(), "{at}: a point a month");
            let ticks = right_axis(&e, &s);
            assert!(
                ticks.len() >= 2,
                "{at}: the line always has a right-hand axis: {:?}",
                texts(&s, Part::AxisLabel)
            );
            assert_eq!(
                label_number(ticks[0].text().unwrap()),
                0.0,
                "{at}: the right axis starts at zero"
            );
            assert_set_as_the_line(&e, &s, &ticks, &at);
            assert_reads_from_right_axis(&e, &ticks, &points, &rates, &at);
            assert_clear_of_the_card(&e, &s, &ticks, &at);
            assert_right_axis_room_and_gridlines(&e, &s, &ticks, &at);
        }
    }
}

/// `months` months of two single-digit counts as columns under a line of
/// `rate`.
fn single_digit_months(months: i32, rate: &dyn Fn(i32) -> f64) -> tiles_intent::Intent {
    let rows: Vec<serde_json::Value> = (0..months)
        .flat_map(|i| {
            [
                serde_json::json!({"m": format!("M{i:02}"), "k": "Count", "n": i % 9 + 1, "rate": rate(i)}),
                serde_json::json!({"m": format!("M{i:02}"), "k": "Base", "n": i % 5 + 2}),
            ]
        })
        .collect();
    let mut v = intent(
        "bar-line",
        &serde_json::json!({"x": "m", "y": "n", "series": "k", "line": "rate"}),
        &rows,
    );
    v["line_unit"] = "percent".into();
    tiles_intent::parse(&v.to_string()).unwrap()
}

/// A rising rate, month `i`.
fn rising_rate(i: i32) -> f64 {
    ((6.0 + f64::from(i % 7) * 0.31 + f64::from(i) * 0.04) * 10.0).round() / 10.0
}

#[test]
fn m22_the_right_axis_never_costs_the_columns_their_values() {
    // Oracle: ADR-146's rule, kept by ADR-159, that the line's axis on the
    // right costs no column its value. At ADR-159's floors, 6 months on 80-,
    // 100- and 120-column terminals (576, 736 and 704 px cards) and 12 on
    // 100 and 120 (736 and 896 px), every single-digit column writes its
    // value under a flat, a zigzag or a rising line, each taking the axis on
    // the right, and no axis is drawn on the left.
    let e = engine();
    let mut short = Vec::new();
    for (months, width) in [(6, 576.0), (6, 704.0), (6, 736.0), (12, 736.0), (12, 896.0)] {
        let opts = Options {
            width,
            ..Options::default()
        };
        let flat = single_digit_months(months, &|_| 7.0);
        let zigzag = single_digit_months(months, &|i| if i % 2 == 0 { 6.6 } else { 7.7 });
        let rising = single_digit_months(months, &rising_rate);
        for (name, line) in [("flat", &flat), ("zigzag", &zigzag), ("rising", &rising)] {
            let s = e.scene(line, &opts).unwrap();
            let columns = s
                .part(Part::Value)
                .filter(|t| !t.text().unwrap().ends_with('%'))
                .count();
            let left_axis = s
                .part(Part::AxisLabel)
                .filter(|t| text_box(&e, t).right <= s.plot.left)
                .count();
            assert!(
                right_axis(&e, &s).len() >= 2,
                "{name} {months}m at {width}: the line's axis is drawn"
            );
            if (columns, left_axis) != (2 * usize::try_from(months).unwrap(), 0) {
                short.push(format!(
                    "{name} {months}m at {width}: {columns} column values, {left_axis} left ticks"
                ));
            }
        }
    }
    assert!(
        short.is_empty(),
        "M22: the line's axis costs no column its value: {short:#?}"
    );
}

#[test]
fn m22_two_column_values_side_by_side_never_read_as_one_number() {
    // Oracle: ADR-146's 4 px between two values set side by side, which the
    // line's values keep, held for the columns' values too (ADR-159's
    // amendment of 28 December). Two single-digit values on one line of
    // type 2 px apart read as one two-digit number: "2" beside "2" as "22".
    // 24 months of two single-digit counts, whose equal months M10 to M14
    // stand their values on one baseline, from 400 to 640 px under a flat,
    // a zigzag and a rising line.
    let e = engine();
    let mut near = Vec::new();
    let mut all_written = 0;
    for (name, line) in [
        ("flat", single_digit_months(24, &|_| 7.0)),
        (
            "zigzag",
            single_digit_months(24, &|i| if i % 2 == 0 { 6.6 } else { 7.7 }),
        ),
        ("rising", single_digit_months(24, &rising_rate)),
    ] {
        for width in (0..=30u16).map(|k| 400.0 + 8.0 * f32::from(k)) {
            let s = e
                .scene(
                    &line,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let values: Vec<(&str, skia_safe::Rect)> = s
                .part(Part::Value)
                .filter(|t| !t.text().unwrap().ends_with('%'))
                .map(|t| (t.text().unwrap(), text_box(&e, t)))
                .collect();
            if values.len() == 48 {
                all_written += 1;
            }
            for (n, (a, ab)) in values.iter().enumerate() {
                for (b, bb) in &values[n + 1..] {
                    let one_line = ab.top < bb.bottom && bb.top < ab.bottom;
                    let apart = (bb.left - ab.right).max(ab.left - bb.right);
                    if one_line && apart < 4.0 - 0.01 {
                        near.push(format!(
                            "{name} at {width}: {a} and {b} {apart:.2} px apart"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        all_written > 0,
        "M22: some width writes all 48 column values side by side"
    );
    assert!(
        near.is_empty(),
        "M22: two column values on one line stand 4 px apart: {near:#?}"
    );
}

/// The combo fixture under a title that names neither its line nor any
/// column series: where the line carries the claim its columns write no
/// value (ADR-256, `tests/fills.rs`), so ADR-159's floors for column values
/// are held on the combo whose line nothing names.
fn combo_by_its_columns() -> serde_json::Value {
    let mut combo = fixture("bar-line-combo");
    combo["title"] = "Monthly totals for 2026".into();
    combo
}

#[test]
#[allow(clippy::too_many_lines)] // Checks 896 px and 960 px layout invariants on the combo fixture.
fn m22_combo_chart_writes_wide_columns_values_and_rate_line_across_the_plot() {
    let e = engine();
    let combo = combo_by_its_columns();
    let rates: Vec<f64> = combo["data"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["contact rate"].as_f64().unwrap())
        .collect();
    let combo_intent = tiles_intent::parse(&combo.to_string()).unwrap();

    // 12 months at 120-column (896 px) and 160-column (960 px) terminal widths:
    // all 24 compact column values, no left axis, all 12 line values on
    // knockouts, all 12 month labels, zero-anchored right axis on shared grid.
    for width in [896.0_f32, 960.0] {
        let s = e
            .scene(
                &combo_intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let at = format!("combo-12m at {width}");
        assert_eq!(
            texts(&s, Part::Legend),
            ["contacts", "orders", "contact rate"],
            "{at}: three-entry legend in series order"
        );
        let columns: Vec<skia_safe::Rect> = s
            .marks()
            .filter_map(|m| match &m.shape {
                Shape::Rect { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect();
        assert_eq!(columns.len(), 24, "{at}: 12 months x 2 columns");
        let col_vals: Vec<(&Item, skia_safe::Rect)> = s
            .part(Part::Value)
            .filter(|t| !t.text().unwrap().ends_with('%'))
            .map(|t| (t, text_box(&e, t)))
            .collect();
        assert_eq!(col_vals.len(), 24, "{at}: every column carries its value");
        for want in ["5.12K", "104K", "6.08K", "143K"] {
            assert!(
                col_vals.iter().any(|(t, _)| t.text() == Some(want)),
                "{at}: compact value {want} written"
            );
        }
        let left_ticks: Vec<&Item> = s
            .part(Part::AxisLabel)
            .filter(|t| text_box(&e, t).right <= s.plot.left)
            .collect();
        assert!(
            left_ticks.is_empty(),
            "{at}: no left axis when all values fit"
        );
        let line_vals: Vec<(&Item, skia_safe::Rect)> = s
            .part(Part::Value)
            .filter(|t| t.text().unwrap().ends_with('%'))
            .map(|t| (t, text_box(&e, t)))
            .collect();
        // ADR-257: the line writes its key values, January's first,
        // February's highest, October's lowest and December's last.
        assert_eq!(
            line_vals.len(),
            4,
            "{at}: every key line point carries its value"
        );
        assert_eq!(
            s.part(Part::Knockout).count(),
            4,
            "{at}: every line value sits on a knockout"
        );
        assert_eq!(
            labels_under(&e, &s).len(),
            12,
            "{at}: all 12 months labelled"
        );
        let points = line_points(&s);
        for (i, (_, b)) in col_vals.iter().enumerate() {
            assert!(
                (b.center_x() - columns[i].center_x()).abs() < 1.0,
                "{at}: column value {i} centred over its column"
            );
            for (j, other_col) in columns.iter().enumerate() {
                if j != i {
                    assert!(
                        !overlaps(b, other_col),
                        "{at}: column value {i} overlaps column {j}"
                    );
                }
            }
            for (_, o) in &col_vals[i + 1..] {
                assert!(!overlaps(b, o), "{at}: column values overlap");
            }
            for (_, lv) in &line_vals {
                assert!(!overlaps(b, lv), "{at}: column value overlaps line value");
            }
        }
        for (i, (_, a)) in line_vals.iter().enumerate() {
            for (_, b) in &line_vals[i + 1..] {
                assert!(!overlaps(a, b), "{at}: line values overlap");
            }
        }
        let rticks = right_axis(&e, &s);
        assert!(rticks.len() >= 2, "{at}: right axis present");
        assert_eq!(
            label_number(rticks[0].text().unwrap()),
            0.0,
            "{at}: starts at 0"
        );
        assert_set_as_the_line(&e, &s, &rticks, &at);
        assert_reads_from_right_axis(&e, &rticks, &points, &rates, &at);
        assert_clear_of_the_card(&e, &s, &rticks, &at);
        assert_right_axis_room_and_gridlines(&e, &s, &rticks, &at);
    }
}

/// The combo whose line nothing names, its first `months` months as a card `width` px wide: its
/// column values in month order, line values, left-axis ticks and month
/// labels, after checking the line reads from its right-hand axis.
fn combo_on_a_terminal(
    e: &Engine,
    months: usize,
    width: f32,
) -> (Vec<String>, Vec<String>, usize, Vec<String>) {
    let mut combo = combo_by_its_columns();
    let rows = combo["data"]["rows"].as_array().unwrap()[..months].to_vec();
    let rates: Vec<f64> = rows
        .iter()
        .map(|r| r["contact rate"].as_f64().unwrap())
        .collect();
    combo["data"]["rows"] = serde_json::Value::Array(rows);
    let s = e
        .scene(
            &tiles_intent::parse(&combo.to_string()).unwrap(),
            &Options {
                width,
                ..Options::default()
            },
        )
        .unwrap();
    let at = format!("combo-{months}m at {width}");
    let rticks = right_axis(e, &s);
    assert_set_as_the_line(e, &s, &rticks, &at);
    assert_reads_from_right_axis(e, &rticks, &line_points(&s), &rates, &at);
    assert_right_axis_room_and_gridlines(e, &s, &rticks, &at);
    let values = |line: bool| -> Vec<String> {
        s.part(Part::Value)
            .map(|t| t.text().unwrap().to_string())
            .filter(|t| t.ends_with('%') == line)
            .collect()
    };
    let left_ticks = s
        .part(Part::AxisLabel)
        .filter(|t| text_box(e, t).right <= s.plot.left)
        .count();
    (values(false), values(true), left_ticks, labels_under(e, &s))
}

/// The combo fixture's line values over its first `months` (6 or 12), as
/// the line writes them: at its key points only, its first, highest,
/// lowest and last, each to one decimal (ADR-257). Over 6 months 4.91%,
/// 4.94% and 4.25%, the last also the lowest; over 12, 4.91%, 4.94%, 3.94%
/// and 4.26%.
fn combo_rates(months: usize) -> Vec<&'static str> {
    match months {
        6 => vec!["4.9%", "4.9%", "4.2%"],
        12 => vec!["4.9%", "4.9%", "3.9%", "4.3%"],
        _ => unreachable!("the combo fixture is read over 6 or 12 months"),
    }
}

/// Its month labels: the year once, on the first, as every month is in 2026.
fn combo_months(months: usize) -> Vec<&'static str> {
    [
        "Jan 26", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][..months]
        .to_vec()
}

#[test]
fn m22_combo_chart_on_80_and_100_column_terminals() {
    // ADR-159's floors: on an 80-column terminal (a 576 px card) 6 months,
    // and on a 100-column one (736 px) 6 and 12 months, write every column's
    // value with no left axis, every point's value and every month's label.
    // Each series takes one precision: three figures, or two where three do
    // not fit all of its values. The widths are 8 px a column; a lone card
    // on a narrower cell is laid out at them too (ADR-159, amended 21
    // December), which `a_bar_lines_floors_hold_in_columns_on_every_cell`
    // in tiles-mcp holds on every cell it lists.
    let e = engine();
    assert_eq!(
        combo_on_a_terminal(&e, 6, 576.0),
        (
            [
                "5.12K", "104K", "4.87K", "98.6K", "5.31K", "112K", "4.96K", "109K", "4.72K",
                "110K", "4.58K", "108K"
            ]
            .map(String::from)
            .to_vec(),
            combo_rates(6).into_iter().map(String::from).collect(),
            0,
            combo_months(6).into_iter().map(String::from).collect(),
        ),
        "combo-6m at 576: every value in three figures, every month"
    );
    assert_eq!(
        combo_on_a_terminal(&e, 6, 736.0),
        (
            [
                "5,120", "104,200", "4,870", "98,600", "5,310", "112,400", "4,960", "108,900",
                "4,720", "110,300", "4,580", "107,800"
            ]
            .map(String::from)
            .to_vec(),
            combo_rates(6).into_iter().map(String::from).collect(),
            0,
            combo_months(6).into_iter().map(String::from).collect(),
        ),
        "combo-6m at 736: every value in full, every month"
    );
    // 12 months at 736 px, the trial's: the contacts in two figures, as three
    // (5.12K, 32 px) would run into the taller orders beside them; the orders
    // keep three.
    assert_eq!(
        combo_on_a_terminal(&e, 12, 736.0),
        (
            [
                "5.1K", "104K", "4.9K", "98.6K", "5.3K", "112K", "5K", "109K", "4.7K", "110K",
                "4.6K", "108K", "4.9K", "114K", "5.2K", "118K", "4.7K", "110K", "4.4K", "112K",
                "5.6K", "131K", "6.1K", "143K"
            ]
            .map(String::from)
            .to_vec(),
            combo_rates(12).into_iter().map(String::from).collect(),
            0,
            combo_months(12).into_iter().map(String::from).collect(),
        ),
        "combo-12m at 736: every value, the contacts in two figures, every month"
    );
    // Below the floors, ADR-159's fallback: 12 months at 576 px give a
    // column 17 px, too narrow for a contacts value even in two figures
    // (5.1K, 25 px) beside the orders, so the card draws a left axis and
    // writes each value in three figures where it fits, tallest first: all
    // 12 orders and no contacts. The line writes its key values only
    // (ADR-257): January's first, February's highest, October's lowest and
    // December's last; with March's no longer written, February's finds room
    // beside January's. Every month keeps its label.
    let (columns, line, left_ticks, months) = combo_on_a_terminal(&e, 12, 576.0);
    assert_eq!(
        columns,
        [
            "104K", "98.6K", "112K", "109K", "110K", "108K", "114K", "118K", "110K", "112K",
            "131K", "143K"
        ],
        "combo-12m at 576: the orders' values"
    );
    assert_eq!(line, combo_rates(12), "combo-12m at 576: every key value");
    assert!(left_ticks >= 2, "combo-12m at 576: a left axis");
    assert_eq!(months, combo_months(12), "combo-12m at 576: every month");
}

#[test]
fn m22_combo_chart_on_a_120_column_terminal() {
    // ADR-159's floors on a 120-column terminal: 6 months ask 88 columns (a
    // 704 px card) and write every value in full; 12 months take 112 (896
    // px) and write every value in three figures. Each with no left axis,
    // every point's value and every month's label.
    let e = engine();
    assert_eq!(
        combo_on_a_terminal(&e, 6, 704.0),
        (
            [
                "5,120", "104,200", "4,870", "98,600", "5,310", "112,400", "4,960", "108,900",
                "4,720", "110,300", "4,580", "107,800"
            ]
            .map(String::from)
            .to_vec(),
            combo_rates(6).into_iter().map(String::from).collect(),
            0,
            combo_months(6).into_iter().map(String::from).collect(),
        ),
        "combo-6m at 704"
    );
    assert_eq!(
        combo_on_a_terminal(&e, 12, 896.0),
        (
            [
                "5.12K", "104K", "4.87K", "98.6K", "5.31K", "112K", "4.96K", "109K", "4.72K",
                "110K", "4.58K", "108K", "4.89K", "114K", "5.24K", "118K", "4.65K", "110K",
                "4.41K", "112K", "5.63K", "131K", "6.08K", "143K"
            ]
            .map(String::from)
            .to_vec(),
            combo_rates(12).into_iter().map(String::from).collect(),
            0,
            combo_months(12).into_iter().map(String::from).collect(),
        ),
        "combo-12m at 896"
    );
}

#[test]
fn m22_combo_chart_highlight_keeps_column_colours_and_line_series_colour() {
    let e = engine();
    // Highlight keeps the grouped-bar rule (ADR-240: every column keeps its
    // series colour, the named month's columns stay highlighted), and the
    // named point + its value take the accent while the rest of the line
    // keeps its third series colour.
    let mut hl = fixture("bar-line-combo");
    hl["highlight"] = serde_json::json!(["2026-10"]);
    let hl_scene = e
        .scene(
            &tiles_intent::parse(&hl.to_string()).unwrap(),
            &Options {
                width: 960.0,
                ..Options::default()
            },
        )
        .unwrap();
    let pal = e.tokens().palette(hl_scene.theme).clone();
    let grey_cols = hl_scene
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }) && m.emphasis == Emphasis::Grey)
        .count();
    let named_cols = hl_scene
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }) && m.highlighted)
        .count();
    assert_eq!(
        (grey_cols, named_cols),
        (0, 2),
        "ADR-240: no column is grey, October's 2 columns highlighted"
    );
    let parsed = tiles_intent::parse(&hl.to_string()).unwrap();
    let sc = parsed.column("series").expect("the wide card has series");
    for m in hl_scene
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
    {
        let row = m.datum.expect("a column marks its row");
        let measure = parsed.table.rows[row][sc].label();
        let slot = usize::from(measure == "orders");
        assert_eq!(
            (m.emphasis, m.color),
            (Emphasis::Series(slot), pal.categorical[slot]),
            "ADR-240: {measure} keeps its series colour"
        );
    }
    let accent_pts = hl_scene
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }) && m.emphasis == Emphasis::Accent)
        .count();
    let series_pts = hl_scene
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }) && m.emphasis == Emphasis::Series(2))
        .count();
    assert_eq!(
        (accent_pts, series_pts),
        (1, 11),
        "highlight: October's point takes accent, other 11 take line's series colour"
    );
}

#[test]
fn m22_negative_line_rates_mirror_zero_anchored_right_axis() {
    let e = engine();
    let neg_rows: Vec<serde_json::Value> = [
        ("Jan", 1000, 5000, -3.2),
        ("Feb", 1200, 5200, -1.5),
        ("Mar", 1100, 5400, 0.8),
        ("Apr", 1400, 5800, 4.5),
    ]
    .iter()
    .map(|(m, a, b, r)| serde_json::json!({"m": m, "a": a, "b": b, "rate": r}))
    .collect();
    let mut neg = intent(
        "bar-line",
        &serde_json::json!({"x": "m", "y": ["a", "b"], "line": "rate"}),
        &neg_rows,
    );
    neg["line_unit"] = "percent".into();
    let neg_scene = scene_of(&neg).unwrap();
    let neg_rticks = right_axis(&e, &neg_scene);
    let neg_nums: Vec<f64> = neg_rticks
        .iter()
        .map(|t| label_number(t.text().unwrap()))
        .collect();
    assert!(
        neg_nums.iter().any(|v| *v < 0.0)
            && neg_nums.contains(&0.0)
            && neg_nums.iter().any(|v| *v > 0.0),
        "negative rates: right axis spans below zero through 0 to positive: {neg_nums:?}"
    );
    assert_reads_from_right_axis(
        &e,
        &neg_rticks,
        &line_points(&neg_scene),
        &[-3.2, -1.5, 0.8, 4.5],
        "negative rates",
    );
    assert_right_axis_room_and_gridlines(&e, &neg_scene, &neg_rticks, "negative rates");
}

#[test]
fn m22_a_line_value_keeps_clear_of_the_left_axis_labels() {
    // Oracle: ADR-146's rule that a line value keeps twice the 4 px kept
    // between two line values side by side, 8 px, from every label of the
    // columns' axis on the left, across or below, so that a value under
    // the first point never reads as one more figure of that axis' top row
    // ("300k 6.0%"). The crowded card's first value goes under its point,
    // at the corner where the axis' top label stands.
    let e = engine();
    let intent = tiles_intent::parse(&crowded_bar_line(24).to_string()).unwrap();
    for width in [432.0, 640.0, 856.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let left: Vec<skia_safe::Rect> = s
            .part(Part::AxisLabel)
            .map(|t| text_box(&e, t))
            .filter(|b| b.right <= s.plot.left)
            .collect();
        assert!(
            !left.is_empty(),
            "{width}: the columns read from an axis on the left"
        );
        for t in s
            .part(Part::Value)
            .filter(|t| t.text().unwrap().ends_with('%'))
        {
            let v = text_box(&e, t);
            for l in &left {
                assert!(
                    v.left >= l.right + 8.0
                        || l.left >= v.right + 8.0
                        || v.bottom + 8.0 <= l.top
                        || v.top >= l.bottom + 8.0,
                    "{width}: {:?} stands within 8 px of a left-axis label, {v:?} beside {l:?}",
                    t.text()
                );
            }
        }
    }
}

#[test]
fn a_line_unit_is_refused_or_left_out_where_no_line_has_its_own_scale() {
    let mut v = fixture("column");
    v["line_unit"] = "percent".into();
    let e = scene_of(&v).unwrap_err();
    assert_eq!(
        e.to_string(),
        "line_unit: form column draws no line on a scale of its own; drop line_unit and give \
         the measure's unit in unit, or use bar-line"
    );
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.line_unit, None);
    assert!(intent.notes.contains(
        &"Form column draws no line on a scale of its own, so Tiles left line_unit out.".into()
    ));
}

#[test]
fn m22_the_line_never_runs_through_its_own_values() {
    let e = engine();
    // A sharp peak between two low weeks: the steep sides pass over the
    // neighbours' values unless those rise clear of them.
    let rows: Vec<serde_json::Value> = [(820, 2.1), (910, 2.4), (870, 3.9), (940, 2.2), (1010, 2.0), (990, 1.8)]
        .iter()
        .enumerate()
        .map(|(i, (o, r))| serde_json::json!({"week": format!("W{}", i + 1), "orders": o, "refund rate": r}))
        .collect();
    let mut v = intent(
        "bar-line",
        &serde_json::json!({"x": "week", "y": "orders", "line": "refund rate"}),
        &rows,
    );
    v["line_unit"] = "percent".into();
    // The peak and its neighbours are named, so the line writes their
    // values, with its first and its last and lowest (ADR-257): all but W5.
    v["highlight"] = serde_json::json!(["W2", "W3", "W4"]);
    for width in [432.0, 640.0, 856.0] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let path: Vec<(f32, f32)> = s
            .marks()
            .find_map(|m| match &m.shape {
                Shape::Line { points, .. } => Some(points.clone()),
                _ => None,
            })
            .unwrap();
        let labels: Vec<(String, skia_safe::Rect)> = s
            .part(Part::Value)
            .filter(|t| t.text().unwrap().ends_with('%'))
            .map(|t| (t.text().unwrap().to_string(), text_box(&e, t)))
            .collect();
        assert_eq!(labels.len(), 5, "{width}: every key week's rate written");
        for (text, label) in &labels {
            for pair in path.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                for step in 0..=100u8 {
                    let along = f32::from(step) / 100.0;
                    let across = from.0 + (to.0 - from.0) * along;
                    let down = from.1 + (to.1 - from.1) * along;
                    assert!(
                        !(across > label.left
                            && across < label.right
                            && down > label.top - 1.0
                            && down < label.bottom + 1.0),
                        "{width}: the line runs through {text} at ({across}, {down}), box {label:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn m22_wide_fields_y_matches_long_format_and_draws_multi_measure_forms() {
    let e = engine();
    let opts = Options::default();

    // Oracle: the wide two-measure bar-line draws the exact same scene as the
    // long-format bar-line fixture when both carry the same subtitle.
    let mut long = fixture("bar-line");
    long["subtitle"] = "Monthly".into();
    let long_scene = e
        .scene(&tiles_intent::parse(&long.to_string()).unwrap(), &opts)
        .unwrap();
    let wide_rows = serde_json::json!([
        {"month": "Jan", "Trials": 312, "Visitors": 4100, "trial rate": 7.6},
        {"month": "Feb", "Trials": 298, "Visitors": 3950, "trial rate": 7.5},
        {"month": "Mar", "Trials": 344, "Visitors": 4380, "trial rate": 7.9},
        {"month": "Apr", "Trials": 401, "Visitors": 4520, "trial rate": 8.9},
        {"month": "May", "Trials": 455, "Visitors": 4610, "trial rate": 9.9},
        {"month": "Jun", "Trials": 498, "Visitors": 4700, "trial rate": 10.6}
    ]);
    let mut wide = serde_json::json!({
        "v": 1,
        "form": "bar-line",
        "title": long["title"],
        "subtitle": "Monthly",
        "claim": long["claim"],
        "fields": {"x": "month", "y": ["Trials", "Visitors"], "line": "trial rate"},
        "line_unit": "percent",
        "data": {"rows": wide_rows}
    });
    let wide_scene = e
        .scene(&tiles_intent::parse(&wide.to_string()).unwrap(), &opts)
        .unwrap();
    // Geometry, marks, labels, colours and row indices match the long-format scene pixel-for-pixel.
    assert_eq!(wide_scene.width, long_scene.width);
    assert_eq!(wide_scene.height, long_scene.height);
    assert_eq!(wide_scene.card, long_scene.card);
    assert_eq!(wide_scene.plot, long_scene.plot);
    assert_eq!(wide_scene.y_axis, long_scene.y_axis);
    assert_eq!(wide_scene.items.len(), long_scene.items.len());
    for (w, l) in wide_scene.items.iter().zip(&long_scene.items) {
        assert_eq!(
            (
                &w.part,
                &w.shape,
                w.emphasis,
                w.color,
                w.datum,
                w.highlighted,
                w.grow
            ),
            (
                &l.part,
                &l.shape,
                l.emphasis,
                l.color,
                l.datum,
                l.highlighted,
                l.grow
            ),
            "wide and long bar-line geometry match"
        );
    }
    let first_bar_tip = wide_scene
        .marks()
        .next()
        .and_then(|m| m.tip.as_deref())
        .unwrap();
    assert_eq!(first_bar_tip, "month: Jan\nTrials: 312\ntrial rate: 7.6%");

    // Without an explicit subtitle, default_subtitle names the listed measures,
    // never the synthesized column names ("value" / "measure").
    wide.as_object_mut().unwrap().remove("subtitle");
    let default_scene = e
        .scene(&tiles_intent::parse(&wide.to_string()).unwrap(), &opts)
        .unwrap();
    let sub = default_scene
        .part(Part::Subtitle)
        .next()
        .and_then(Item::text)
        .unwrap();
    assert_eq!(sub, "Trials and Visitors by month, with trial rate");

    // Three bar measures + rate line + highlight on one measure column name.
    let three = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "Contacts grew with signups",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "month", "y": ["Contacts", "Signups", "Merchants"], "line": "contact rate"},
        "highlight": ["Contacts"],
        "line_unit": "percent",
        "data": {"rows": [
            {"month": "Jan", "Contacts": 120, "Signups": 310, "Merchants": 900, "contact rate": 13.3},
            {"month": "Feb", "Contacts": 150, "Signups": 340, "Merchants": 950, "contact rate": 15.8},
            {"month": "Mar", "Contacts": 185, "Signups": 390, "Merchants": 980, "contact rate": 18.9}
        ]}
    });
    let s3 = e
        .scene(&tiles_intent::parse(&three.to_string()).unwrap(), &opts)
        .unwrap();
    let legend: Vec<&str> = s3.part(Part::Legend).filter_map(Item::text).collect();
    assert_eq!(legend, ["Contacts", "Signups", "Merchants", "contact rate"]);
    let sub3 = s3.part(Part::Subtitle).next().and_then(Item::text).unwrap();
    assert_eq!(
        sub3,
        "Contacts, Signups and Merchants by month, with contact rate"
    );
}

#[test]
fn m22_wide_fields_y_works_on_grouped_bar_and_refuses_single_series() {
    let e = engine();
    let opts = Options::default();

    // Wide grouped-bar works too, with its default subtitle naming both measures.
    let gb = serde_json::json!({
        "v": 1, "form": "grouped-bar", "title": "Trials and Visitors",
        "claim": {"kind": "compare", "tone": "good"},
        "fields": {"x": "month", "y": ["Trials", "Visitors"]},
        "data": {"rows": [
            {"month": "Jan", "Trials": 312, "Visitors": 4100},
            {"month": "Feb", "Trials": 298, "Visitors": 3950}
        ]}
    });
    let gb_scene = e
        .scene(&tiles_intent::parse(&gb.to_string()).unwrap(), &opts)
        .unwrap();
    assert_eq!(
        gb_scene.part(Part::Subtitle).next().and_then(Item::text),
        Some("Trials and Visitors by month")
    );

    // A single-series form refuses a fields.y list both before and after mend():
    // mend() must never drop the synthesized series and sum distinct measures.
    let col = serde_json::json!({
        "v": 1, "form": "column", "title": "Two measures",
        "claim": {"kind": "compare", "tone": "good"},
        "fields": {"x": "month", "y": ["Trials", "Visitors"]},
        "data": {"rows": [
            {"month": "Jan", "Trials": 312, "Visitors": 4100},
            {"month": "Feb", "Trials": 298, "Visitors": 3950}
        ]}
    });
    let mut col_intent = tiles_intent::parse(&col.to_string()).unwrap();
    let err_before = e.scene(&col_intent, &opts).unwrap_err().to_string();
    assert!(
        err_before.starts_with("fields.y: form column takes one y column, not a list of 2"),
        "{err_before}"
    );
    e.mend(&mut col_intent);
    assert!(
        col_intent.fields.contains_key("series"),
        "mend keeps synthesized series so validate still refuses"
    );
    let err_after = e.scene(&col_intent, &opts).unwrap_err().to_string();
    assert!(
        err_after.starts_with("fields.y: form column takes one y column, not a list of 2"),
        "{err_after}"
    );
}

/// A wide card of `form` over two measures, Trials and Visitors, by month.
fn wide(form: &str, rows: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "v": 1, "form": form, "title": "Trials and Visitors",
        "claim": {"kind": "compare", "tone": "good"},
        "fields": {"x": "month", "y": ["Trials", "Visitors"]},
        "data": {"rows": rows}
    })
}

#[test]
fn m22_wide_fields_y_hover_names_each_measure_on_every_multi_series_form() {
    // Oracle: bar-line's hover on a wide card (m22 above) writes each value
    // after the measure column it was sent in, "Trials: 312"; every other
    // form that splits a wide card into series must do the same, never the
    // reshaped "measure" and "value" columns.
    let e = engine();
    let opts = Options::default();
    let rows = serde_json::json!([
        {"month": "Jan", "Trials": 312, "Visitors": 410, "rate": 7.6},
        {"month": "Feb", "Trials": 298, "Visitors": 395, "rate": 7.5},
        {"month": "Mar", "Trials": 344, "Visitors": 438, "rate": 7.9}
    ]);
    let cases = [
        ("grouped-bar", "month: Jan\nTrials: 312"),
        ("stacked-bar", "month: Jan\nTrials: 312"),
        ("stacked-100-bar", "month: Jan\nTrials: 312\nshare: 43%"),
        ("multi-line", "month: Jan\nTrials: 312"),
        ("small-multiples", "month: Jan\nTrials: 312"),
        ("bump", "month: Jan\nrank: #2\nTrials: 312"),
        ("slope", "Trials: 312 → 344"),
        ("bar-line", "month: Jan\nTrials: 312\nrate: 7.6"),
    ];
    for (form, want) in cases {
        let mut card = wide(form, &rows);
        if form == "bar-line" {
            card["fields"]["line"] = "rate".into();
        }
        let intent = tiles_intent::parse(&card.to_string()).unwrap();
        let scene = e.scene(&intent, &opts).unwrap();
        let tips: Vec<&str> = scene
            .items
            .iter()
            .filter_map(|i| i.tip.as_deref())
            .collect();
        assert!(tips.contains(&want), "{form}: {want:?} not among {tips:?}");
        for tip in &tips {
            assert!(
                !tip.contains("measure") && !tip.contains("value"),
                "{form}: hover names a reshaped column: {tip:?}"
            );
        }
    }
}

#[test]
fn m22_wide_fields_y_refusals_name_the_measure_column_and_row_as_sent() {
    let e = engine();
    let opts = Options::default();

    // Text no number can be read from, in row 1's Visitors: the refusal names
    // fields.y[1], the Visitors column and row 1, as sent, not the reshaped
    // "value" column's row 3.
    let rows = serde_json::json!([
        {"month": "Jan", "Trials": 312, "Visitors": 410},
        {"month": "Feb", "Trials": 298, "Visitors": "about 395"}
    ]);
    let mut intent = tiles_intent::parse(&wide("grouped-bar", &rows).to_string()).unwrap();
    e.mend(&mut intent);
    let err = e.scene(&intent, &opts).unwrap_err().to_string();
    assert!(
        err.starts_with("fields.y[1]: column \"Visitors\" holds text in row 1"),
        "{err}"
    );

    // Text that spells a number is read as one, noted under its own column.
    let rows = serde_json::json!([
        {"month": "Jan", "Trials": "312", "Visitors": 410},
        {"month": "Feb", "Trials": 298, "Visitors": 395}
    ]);
    let mut intent = tiles_intent::parse(&wide("grouped-bar", &rows).to_string()).unwrap();
    e.mend(&mut intent);
    assert!(
        intent
            .notes
            .iter()
            .any(|n| n == "Tiles read 1 text value in column \"Trials\" as numbers."),
        "{:?}",
        intent.notes
    );
    e.scene(&intent, &opts).unwrap();

    // The line's cell is sent once per row, however many measures the row
    // splits into: one text rate is one value read, one "n/a" one gap.
    for (rate, want) in [
        (
            "7.6",
            "Tiles read 1 text value in column \"rate\" as numbers.",
        ),
        (
            "n/a",
            "Column \"rate\" held 1 text value where numbers go; Tiles drew it as gaps.",
        ),
    ] {
        let bl = serde_json::json!({
            "v": 1, "form": "bar-line", "title": "Trials and Visitors",
            "claim": {"kind": "trend", "tone": "good"},
            "fields": {"x": "month", "y": ["Trials", "Visitors"], "line": "rate"},
            "data": {"rows": [
                {"month": "Jan", "Trials": 312, "Visitors": 410, "rate": rate},
                {"month": "Feb", "Trials": 298, "Visitors": 395, "rate": 7.5}
            ]}
        });
        let mut intent = tiles_intent::parse(&bl.to_string()).unwrap();
        e.mend(&mut intent);
        let rate_notes: Vec<&String> = intent
            .notes
            .iter()
            .filter(|n| n.contains("\"rate\""))
            .collect();
        assert_eq!(rate_notes, [want], "{rate}");
        e.scene(&intent, &opts).unwrap();
    }

    // No number in any listed measure names every listed column.
    let rows = serde_json::json!([
        {"month": "Jan", "Trials": null, "Visitors": null},
        {"month": "Feb", "Trials": null, "Visitors": null}
    ]);
    let intent = tiles_intent::parse(&wide("grouped-bar", &rows).to_string()).unwrap();
    let err = e.scene(&intent, &opts).unwrap_err().to_string();
    assert!(
        err.starts_with("fields.y: columns \"Trials\", \"Visitors\" have no numbers"),
        "{err}"
    );

    // Two different line values for Jan: the second is in row 1 as sent,
    // which the reshaped rows hold at row 2.
    let bl = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "Trials and Visitors",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "month", "y": ["Trials", "Visitors"], "line": "rate"},
        "data": {"rows": [
            {"month": "Jan", "Trials": 312, "Visitors": 410, "rate": 7.6},
            {"month": "Jan", "Trials": 298, "Visitors": 395, "rate": 7.5}
        ]}
    });
    let intent = tiles_intent::parse(&bl.to_string()).unwrap();
    let err = e.scene(&intent, &opts).unwrap_err().to_string();
    assert!(err.starts_with("data.rows[1]: gives the line"), "{err}");
}

/// A two-month card of `form` whose `fields.y` lists `n` measure columns,
/// M1 to Mn, with a line on bar-line, and `highlight` named: drawn the way
/// the CLI and MCP draw it, or its refusal as text.
fn listed_measures(
    e: &Engine,
    form: &str,
    n: usize,
    highlight: Option<&str>,
) -> Result<Scene, String> {
    let names: Vec<String> = (1..=n).map(|i| format!("M{i}")).collect();
    let rows: Vec<serde_json::Value> = (0..2u32)
        .map(|r| {
            let mut row = serde_json::json!({"month": MONTHS[r as usize], "rate": 5 + r});
            for (i, name) in (0u32..).zip(&names) {
                row[name] = serde_json::json!(100 + 10 * i + r);
            }
            row
        })
        .collect();
    let mut v = serde_json::json!({
        "v": 1, "form": form, "title": "Measures by month",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": {"x": "month", "y": names},
        "data": {"rows": rows}
    });
    if form == "bar-line" {
        v["fields"]["line"] = serde_json::json!("rate");
    }
    if let Some(name) = highlight {
        v["highlight"] = serde_json::json!([name]);
        v["title"] = format!("{name} leads the measures by month").into();
    }
    let mut intent = tiles_intent::parse(&v.to_string()).map_err(|e| e.to_string())?;
    e.mend(&mut intent);
    e.scene(&intent, &Options::default())
        .map_err(|e| e.to_string())
}

#[test]
#[allow(clippy::too_many_lines)] // Each form's limit, alone and beside a highlight, in one pass.
fn m22_too_many_listed_measures_are_refused_under_fields_y_as_sent() {
    // Oracle: a fields.y list is the key the model sent. A wide card with
    // more measures than its form tells apart is refused under fields.y, in
    // the list's terms, never under fields.series: the model did not send
    // it, cannot add it beside a list, and cannot group wide columns as
    // Other. Following the fix line draws the card.
    let e = engine();
    for form in [
        "grouped-bar",
        "stacked-bar",
        "stacked-100-bar",
        "multi-line",
        "slope",
        "bump",
    ] {
        listed_measures(&e, form, 6, None).unwrap_or_else(|err| panic!("{form}: {err}"));
        assert_eq!(
            listed_measures(&e, form, 7, None).unwrap_err(),
            "fields.y: lists 7 measure columns, at most 6 can be told apart; keep at most 6 \
             measure columns in the list, or pick another form",
            "{form}"
        );
    }
    // A highlight no longer changes the count: every series takes the
    // categorical slots, so six still draw and seven are refused.
    for form in ["grouped-bar", "stacked-bar", "stacked-100-bar"] {
        listed_measures(&e, form, 6, Some("M2")).unwrap_or_else(|err| panic!("{form}: {err}"));
        assert_eq!(
            listed_measures(&e, form, 7, Some("M2")).unwrap_err(),
            "fields.y: lists 7 measure columns, at most 6 can be told apart; keep at most 6 \
             measure columns in the list, or pick another form",
            "{form}"
        );
    }
    // Bar-line's line always takes one slot after its columns (ADR-240), so
    // its columns tell one fewer apart: 5, beside a highlight or not.
    listed_measures(&e, "bar-line", 5, None).unwrap();
    assert_eq!(
        listed_measures(&e, "bar-line", 6, None).unwrap_err(),
        "fields.y: lists 6 measure columns, at most 5 can be told apart; keep at most 5 \
         measure columns in the list, or pick another form"
    );
    listed_measures(&e, "bar-line", 5, Some("M2")).unwrap();
    assert_eq!(
        listed_measures(&e, "bar-line", 6, Some("M2")).unwrap_err(),
        "fields.y: lists 6 measure columns, at most 5 can be told apart; keep at most 5 \
         measure columns in the list, or pick another form"
    );
    // The schema says these limits from tiles-intent: every theme keeps them.
    for pal in e.tokens().themes.all() {
        assert_eq!(pal.series, tiles_intent::MEASURES_TOLD_APART);
    }
    // Lines beside a highlighted line share the last context grey, and small
    // multiples part measures by panel, so neither stops at 6.
    listed_measures(&e, "multi-line", 8, Some("M2")).unwrap();
    listed_measures(&e, "small-multiples", tiles_intent::MAX_Y_MEASURES, None).unwrap();
    // A list past the most any form draws is refused as it is read.
    let err = listed_measures(
        &e,
        "small-multiples",
        tiles_intent::MAX_Y_MEASURES + 1,
        None,
    )
    .unwrap_err();
    assert!(
        err.starts_with("fields.y: lists 13 measure columns"),
        "{err}"
    );

    // A listed measure with no numbers is still one the model listed: bar-line
    // draws only the columns with numbers, but its refusal counts the list
    // as sent, 7 here with M7 empty in every row, not the 6 it would draw.
    let names: Vec<String> = (1..=7).map(|i| format!("M{i}")).collect();
    let rows: Vec<serde_json::Value> = (0..2u32)
        .map(|r| {
            let mut row =
                serde_json::json!({"month": MONTHS[r as usize], "rate": 5 + r, "M7": null});
            for (i, name) in (0u32..).zip(&names[..6]) {
                row[name] = serde_json::json!(100 + 10 * i + r);
            }
            row
        })
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "Measures by month",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": {"x": "month", "y": names, "line": "rate"},
        "data": {"rows": rows}
    });
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    let err = e
        .scene(&intent, &Options::default())
        .unwrap_err()
        .to_string();
    assert!(
        err.starts_with("fields.y: lists 7 measure columns, at most 5 can be told apart"),
        "{err}"
    );

    // A long card keeps its own key: it sent fields.series.
    let rows: Vec<serde_json::Value> = (1..=7)
        .map(|i| serde_json::json!({"month": "Jan", "kind": format!("K{i}"), "n": i}))
        .collect();
    let long = serde_json::json!({
        "v": 1, "form": "grouped-bar", "title": "Kinds in January",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": {"x": "month", "y": "n", "series": "kind"},
        "data": {"rows": rows}
    });
    let intent = tiles_intent::parse(&long.to_string()).unwrap();
    let err = e
        .scene(&intent, &Options::default())
        .unwrap_err()
        .to_string();
    assert!(err.starts_with("fields.series: 7 distinct values"), "{err}");
}

/// A month's line value from its index.
type Rate = fn(u32) -> f64;

/// A line's points left to right and its written values, each as the index
/// of the point it is centred over and its box.
type LineValues = (Vec<(f32, f32)>, Vec<(usize, skia_safe::Rect)>);

/// A 60-month bar-line card of `rate` per month, two column series per month.
fn dense_bar_line(rate: impl Fn(u32) -> f64, highlight: Option<&str>) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = (0..60u32)
        .map(|i| {
            serde_json::json!({
                "month": format!("M{i:02}"),
                "contacts": 1200 + (i % 7) * 90,
                "accounts": 18000 + i * 120,
                "rate": rate(i)
            })
        })
        .collect();
    let mut v = serde_json::json!({
        "v": 1,
        "form": "bar-line",
        "title": "Contact rate across sixty months",
        "claim": {"kind": "trend", "tone": "neutral"},
        "fields": {"x": "month", "y": ["contacts", "accounts"], "line": "rate"},
        "line_unit": "percent",
        "data": {"rows": rows}
    });
    if let Some(name) = highlight {
        v["highlight"] = serde_json::json!([name]);
    }
    v
}

/// The line's points and written values on `v` drawn at `width`.
fn line_values(e: &Engine, v: &serde_json::Value, width: f32) -> LineValues {
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let s = e
        .scene(
            &intent,
            &Options {
                width,
                ..Options::default()
            },
        )
        .unwrap();
    let mut points = line_points(&s);
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points.dedup_by(|a, b| (a.0 - b.0).abs() < 0.5);
    let labels = s
        .part(Part::Value)
        .filter(|t| t.text().unwrap().ends_with('%'))
        .map(|t| {
            let b = text_box(e, t);
            let at = points
                .iter()
                .position(|p| (p.0 - b.center_x()).abs() < 0.5)
                .unwrap_or_else(|| panic!("{width}: {:?} is centred over no point", t.text()));
            (at, b)
        })
        .collect();
    (points, labels)
}

#[test]
fn m22_a_raised_line_value_never_reads_as_a_neighbouring_point() {
    // Oracle, worked by hand from the pattern: a 6.6% trough or a 7.1% dip
    // sits between higher points one step away, so a value raised over its
    // neighbours would sit nearer them than its own point. Such a value is
    // written under its point or not at all, a peak's over its point, and
    // the line runs through none of them. The named month and the last are
    // always written, wherever they sit.
    let e = engine();
    let pattern = [6.6, 7.7, 7.1, 7.8, 6.6, 7.7];
    let dip =
        |i: usize| pattern[i % 6] < pattern[(i + 5) % 6] && pattern[i % 6] < pattern[(i + 1) % 6];
    for (width, highlight) in [
        (432.0, None),
        (640.0, None),
        (856.0, None),
        (856.0, Some(30)),
    ] {
        let name = highlight.map(|i: usize| format!("M{i:02}"));
        let v = dense_bar_line(|i| pattern[i as usize % 6], name.as_deref());
        let (points, labels) = line_values(&e, &v, width);
        let written: Vec<usize> = labels.iter().map(|(at, _)| *at).collect();
        assert!(written.contains(&59), "{width}: the last value is written");
        if let Some(at) = highlight {
            assert!(written.contains(&at), "{width}: the named value is written");
        }
        for &(at, b) in &labels {
            let (px, py) = points[at];
            if Some(at) != highlight && at != 59 {
                if dip(at) {
                    assert!(
                        b.top > py,
                        "{width}: M{at:02}'s value raised over its neighbours, {b:?}"
                    );
                } else {
                    assert!(
                        b.bottom < py,
                        "{width}: M{at:02}'s value is not over its point, {b:?}"
                    );
                }
                let nearest = points
                    .iter()
                    .map(|&(ox, oy)| (ox - b.center_x()).hypot(oy - b.center_y()))
                    .fold(f32::INFINITY, f32::min);
                let own = (px - b.center_x()).hypot(py - b.center_y());
                assert!(
                    own <= nearest + 0.01,
                    "{width}: M{at:02}'s value sits nearer another point"
                );
            }
            for pair in points.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                for step in 0..=40u8 {
                    let t = f32::from(step) / 40.0;
                    let (ax, ay) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                    assert!(
                        !(ax > b.left && ax < b.right && ay > b.top - 0.5 && ay < b.bottom + 0.5),
                        "{width}: line crosses M{at:02}'s value at ({ax:.1},{ay:.1}), box {b:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn m22_a_named_value_beside_the_last_moves_the_later_one_below_its_point() {
    // Oracle, worked by hand on a 60-month line rising 0.1% a month at
    // 640 px: points sit about 10 px apart and rise under a pixel a step,
    // so two ~25 px values on neighbouring months cannot sit side by side,
    // while the band leaves room under each point. Named months are placed
    // first and the last month next, so the earlier one stays over its point
    // and the later one is written under its own point, with no two values
    // touching and the line through none of them.
    let e = engine();
    for (names, over, under) in [
        (vec!["M58"], 58usize, 59usize),
        (vec!["M29", "M30"], 29, 30),
    ] {
        let mut v = dense_bar_line(|i| 5.0 + 0.1 * f64::from(i), None);
        v["highlight"] = serde_json::json!(names);
        let (points, labels) = line_values(&e, &v, 640.0);
        let at = |i: usize| labels.iter().find(|(at, _)| *at == i).map(|(_, b)| *b);
        let first = at(over).unwrap_or_else(|| panic!("{names:?}: M{over:02} written"));
        let second = at(under).unwrap_or_else(|| panic!("{names:?}: M{under:02} written"));
        assert!(
            first.bottom < points[over].1,
            "{names:?}: M{over:02} over its point, {first:?}"
        );
        assert!(
            second.top > points[under].1,
            "{names:?}: M{under:02} under its point, {second:?}"
        );
        assert!(at(59).is_some(), "{names:?}: the last value is written");
        for (n, (one, p)) in labels.iter().enumerate() {
            for (other, q) in &labels[n + 1..] {
                assert!(
                    !overlaps(p, q),
                    "{names:?}: M{one:02} and M{other:02} touch"
                );
            }
            for pair in points.windows(2) {
                let (from, to) = (pair[0], pair[1]);
                for step in 0..=40u8 {
                    let t = f32::from(step) / 40.0;
                    let (ax, ay) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                    assert!(
                        !(ax > p.left && ax < p.right && ay > p.top - 0.5 && ay < p.bottom + 0.5),
                        "{names:?}: line crosses M{one:02}'s value at ({ax:.1},{ay:.1}), box {p:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn m22_a_last_value_beside_a_named_dip_written_below_keeps_its_place_over_its_point() {
    // Oracle, worked by hand on a 60-month line at 640 px rising 0.1% a
    // month, except a named dip to 9.0% in M58 before 10.9% in M59: M58's
    // value raised over M59's point would sit nearer M59, so it goes under
    // its own point. M59's value over its point is then far above M58's
    // under it, so the dip below cannot block it: both are written, M58
    // under its point and M59 over its own, no two values touch, and the
    // line runs through neither.
    let e = engine();
    let rate = |i: u32| match i {
        58 => 9.0,
        59 => 10.9,
        _ => 5.0 + 0.1 * f64::from(i),
    };
    let (points, labels) = line_values(&e, &dense_bar_line(rate, Some("M58")), 640.0);
    let at = |i: usize| labels.iter().find(|(at, _)| *at == i).map(|(_, b)| *b);
    let dip = at(58).expect("M58 written");
    let last = at(59).expect("M59 written");
    assert!(dip.top > points[58].1, "M58 under its point, {dip:?}");
    assert!(last.bottom < points[59].1, "M59 over its point, {last:?}");
    for (n, (one, p)) in labels.iter().enumerate() {
        for (other, q) in &labels[n + 1..] {
            assert!(!overlaps(p, q), "M{one:02} and M{other:02} touch");
        }
        for pair in points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            for step in 0..=40u8 {
                let t = f32::from(step) / 40.0;
                let (ax, ay) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                assert!(
                    !(ax > p.left && ax < p.right && ay > p.top - 0.5 && ay < p.bottom + 0.5),
                    "line crosses M{one:02}'s value at ({ax:.1},{ay:.1}), box {p:?}"
                );
            }
        }
    }
}

#[test]
fn m22_a_named_trough_takes_its_value_under_its_point_into_free_space() {
    // Twelve months at 432 px with M06 (8.6%) and M07 (7.8%) named, with
    // columns occupying the lower half so M07 has free space below its point.
    // M07 is a trough between peaks, so its value goes under its point, nearer
    // M07 than any other point; M06's is written too, and the line runs
    // through neither.
    let e = engine();
    let rates = [7.8, 7.9, 8.2, 7.9, 8.5, 8.5, 8.6, 7.8, 8.4, 7.8, 8.3, 8.4];
    let rows: Vec<serde_json::Value> = rates
        .iter()
        .zip(0u32..)
        .map(|(r, k)| {
            let col = if k == 0 { 200 } else { 80 + (k % 5) * 6 };
            serde_json::json!({"m": format!("M{k:02}"), "a": col, "rate": r})
        })
        .collect();
    let v = serde_json::json!({
        "v": 1, "form": "bar-line", "title": "A made-up card",
        "claim": {"kind": "trend", "tone": "neutral"},
        "fields": {"x": "m", "y": "a", "line": "rate"},
        "line_unit": "percent",
        "highlight": ["M06", "M07"],
        "data": {"rows": rows}
    });
    let (points, labels) = line_values(&e, &v, 432.0);
    let at = |i: usize| labels.iter().find(|(at, _)| *at == i).map(|(_, b)| *b);
    for named in [6usize, 7] {
        let b = at(named).unwrap_or_else(|| panic!("M{named:02}'s value written"));
        for pair in points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            for step in 0..=40u8 {
                let t = f32::from(step) / 40.0;
                let (ax, ay) = (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                assert!(
                    !(ax > b.left && ax < b.right && ay > b.top - 0.5 && ay < b.bottom + 0.5),
                    "line crosses M{named:02}'s value at ({ax:.1},{ay:.1}), box {b:?}"
                );
            }
        }
    }
    // The case the rule is for: M07's value under its point, nearer it
    // than any other point.
    let b = at(7).unwrap();
    assert!(b.top > points[7].1, "M07's value under its point, {b:?}");
    let from = |(x, y): (f32, f32)| (x - b.center_x()).hypot(y - b.center_y());
    for (k, p) in points.iter().enumerate() {
        assert!(
            k == 7 || from(points[7]) <= from(*p),
            "M07's value nearer its own point than M{k:02}, {b:?}"
        );
    }
}

#[test]
fn m22_a_dense_smooth_or_flat_line_writes_its_named_last_and_spaced_values() {
    // Oracle: the ADR's rule that where values do not fit side by side, the
    // named point's, the last point's and as many more as fit are written.
    // On a line that moves under a pixel a step, or not at all, each value
    // sits over or under its own point (ADR-146 writes those left out under
    // their points where they fit), nearer it than any other, and a point
    // goes unwritten only where a written value within one value's width
    // and gap of it leaves no room. Before the fix these lines lost their
    // named and last values, and a flat one every value.
    let e = engine();
    let cases: [(&str, f32, usize, usize, Rate); 4] = [
        ("rising", 640.0, 60, 30, |i| 5.0 + 0.1 * f64::from(i)),
        ("falling", 640.0, 60, 20, |i| 10.9 - 0.1 * f64::from(i)),
        ("flat", 640.0, 45, 10, |_| 7.0),
        ("flat", 432.0, 30, 10, |_| 7.0),
    ];
    for (shape, width, n, named, rate) in cases {
        let mut v = dense_bar_line(rate, Some(&format!("M{named:02}")));
        v["data"]["rows"] =
            serde_json::Value::Array(v["data"]["rows"].as_array().unwrap()[..n].to_vec());
        let (points, labels) = line_values(&e, &v, width);
        assert_eq!(points.len(), n, "{shape} at {width}: one point a month");
        let written: Vec<usize> = labels.iter().map(|(at, _)| *at).collect();
        assert!(
            written.contains(&named),
            "{shape} at {width}: named M{named:02} written, got {written:?}"
        );
        assert!(
            written.contains(&(n - 1)),
            "{shape} at {width}: last value written, got {written:?}"
        );
        for &(at, b) in &labels {
            let (px, py) = points[at];
            assert!(
                (b.center_x() - px).abs() < 0.5 && (b.bottom < py || b.top > py),
                "{shape} at {width}: M{at:02}'s value is over or under its point"
            );
            let from = |(x, y): (f32, f32)| (x - b.center_x()).hypot(y - b.center_y());
            for (k, p) in points.iter().enumerate() {
                assert!(
                    k == at || from(points[at]) <= from(*p),
                    "{shape} at {width}: M{at:02}'s value nearer its own point than M{k:02}"
                );
            }
        }
        // ADR-257: a rising or falling line writes only its key points, the
        // named, the first and the last (its lowest and highest); a flat
        // line's every point is its lowest and highest, so each is written
        // where there is room.
        if shape != "flat" {
            assert!(
                written.iter().all(|at| [0, named, n - 1].contains(at)) && written.contains(&0),
                "{shape} at {width}: only the key values written, got {written:?}"
            );
            continue;
        }
        let widest = labels.iter().map(|(_, b)| b.width()).fold(0.0, f32::max);
        for (at, &(px, _)) in points.iter().enumerate() {
            assert!(
                labels
                    .iter()
                    .any(|(_, b)| (b.center_x() - px).abs() < widest + 4.5),
                "{shape} at {width}: M{at:02} has room for its value but none is written, got {written:?}"
            );
        }
    }
}

#[test]
fn m22_every_column_grows_from_its_drawn_base() {
    // Oracle: playbook N1, bars grow from their baseline: a growing column is
    // scaled about the y it is drawn from, the zero line, so during the
    // entrance it never reaches past that line (over the month labels). The
    // plot is lifted into the headroom nothing takes (ADR-159); the grow
    // origin must move with it. Every column's `Grow::FromY` base is its
    // drawn base, its bottom or (below zero) its top, and every column of a
    // card grows from the same line.
    let e = engine();
    let mut negative = fixture("bar-line-combo");
    negative["data"]["rows"][2]["contacts"] = serde_json::json!(-2400);
    let cards = [
        ("bar-line", fixture("bar-line"), 576.0),
        ("bar-line", fixture("bar-line"), 720.0),
        ("bar-line-combo", fixture("bar-line-combo"), 576.0),
        ("bar-line-combo", fixture("bar-line-combo"), 736.0),
        ("bar-line-combo", fixture("bar-line-combo"), 960.0),
        ("bar-line-combo below zero", negative, 736.0),
    ];
    for (name, v, width) in cards {
        let s = e
            .scene(
                &tiles_intent::parse(&v.to_string()).unwrap(),
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let mut bases = Vec::new();
        for m in s.part(Part::Mark) {
            let (Shape::Rect { rect, .. }, Grow::FromY(base)) = (&m.shape, m.grow) else {
                continue;
            };
            assert!(
                (base - rect.bottom).abs() < 0.01 || (base - rect.top).abs() < 0.01,
                "{name} at {width}: a column drawn {:.1}..{:.1} grows from {base:.1}",
                rect.top,
                rect.bottom
            );
            bases.push(base);
        }
        assert!(
            bases.len() >= 12,
            "{name} at {width}: {} growing columns",
            bases.len()
        );
        assert!(
            bases.iter().all(|b| (b - bases[0]).abs() < 0.01),
            "{name} at {width}: every column grows from one zero line: {bases:?}"
        );
    }
}

/// The names down a table's first column, headed by its heading, in the
/// order drawn.
fn table_names(s: &Scene) -> Vec<String> {
    let left = s
        .part(Part::AxisLabel)
        .filter_map(|i| match &i.shape {
            Shape::Text { x, .. } => Some(*x),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min);
    s.part(Part::AxisLabel)
        .filter(|i| matches!(&i.shape, Shape::Text { x, anchor: Anchor::Start, .. } if (*x - left).abs() < 0.01))
        .filter_map(|i| i.text().map(String::from))
        .collect()
}

#[test]
fn m24_a_table_is_sorted_by_its_measure_with_the_named_row_first() {
    let s = scene("table");
    assert_eq!(
        table_names(&s),
        [
            "test",
            "test_pane_resize",
            "test_kitty_reflow",
            "test_update_sig",
            "test_omni_replay",
            "test_setup_dry_run",
            "test_theme_switch",
            "All 6 flaky tests",
        ],
        "M24: largest first, the total last"
    );
    // A row the title names leads even when it is not the largest (M10).
    let mut v = fixture("table");
    v["title"] = "test_omni_replay is new and failing more each week".into();
    v["highlight"] = serde_json::json!(["test_omni_replay"]);
    let names = table_names(&scene_of(&v).unwrap());
    assert_eq!(
        names[1..4],
        ["test_omni_replay", "test_pane_resize", "test_kitty_reflow"],
        "M10: the named row first, then the rest largest first"
    );
    // The measure's heading says the rows are sorted by it.
    assert!(
        texts(&s, Part::AxisLabel).contains(&"fails ↓".to_string()),
        "M24: {:?}",
        texts(&s, Part::AxisLabel)
    );
}

#[test]
fn m24_a_table_colours_only_the_named_row_and_keeps_its_chips_plain() {
    for (s, pal) in in_light_and_dark("table") {
        let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
        // Its bar, trend line and the dot on the trend's last value.
        assert_eq!(named.len(), 3, "M24: the named row's three marks");
        assert!(
            named.iter().all(|m| m.color == pal.bad),
            "K2: the bad finding's row is red"
        );
        assert!(
            s.marks()
                .filter(|m| !m.highlighted)
                .all(|m| m.emphasis == Emphasis::Grey),
            "K1: every other row is grey"
        );
        // Status colours stay out: every chip is the track's, whatever it says.
        let chips: Vec<&Item> = s
            .part(Part::Guide)
            .filter(|i| {
                matches!(
                    i.shape,
                    Shape::Rect {
                        corners: Corners::All,
                        ..
                    }
                )
            })
            .collect();
        assert_eq!(chips.len(), 6, "M24: a chip a row");
        assert!(
            chips
                .iter()
                .all(|c| c.emphasis == Emphasis::Track && c.color == pal.track),
            "M24: plain chips"
        );
    }
}

/// The MCP and pane routes mend an intent before drawing it, and mend keeps
/// only a highlight the title names as written. Both table fixtures name
/// theirs, so the mended card colours the same row as the unmended one.
#[test]
fn m24_a_tables_named_row_survives_mend() {
    let e = engine();
    let worst_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/worst-case/table-worst.json");
    let worst: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(worst_path).unwrap()).unwrap();
    for (name, v, row) in [
        ("table", fixture("table"), "test_pane_resize"),
        ("table-worst", worst, "Benachrichtigungseinstellungen"),
    ] {
        let plain = tiles_intent::parse(&v.to_string()).unwrap();
        let mut mended = plain.clone();
        e.mend(&mut mended);
        assert_eq!(mended.highlight, [row], "{name}: mend keeps the named row");
        let opts = Options::default();
        let before = e.scene(&plain, &opts).unwrap();
        let after = e.scene(&mended, &opts).unwrap();
        let named = |s: &Scene| -> Vec<(Rgba, Emphasis)> {
            s.marks()
                .filter(|m| m.highlighted)
                .map(|m| (m.color, m.emphasis))
                .collect()
        };
        assert!(
            named(&after).len() >= 2,
            "{name}: the named row's bar and trend line"
        );
        assert_eq!(
            named(&after),
            named(&before),
            "{name}: the same marks coloured"
        );
        if name == "table" {
            let red = e.tokens().palette(after.theme).bad;
            assert!(
                named(&after).iter().all(|&(c, _)| c == red),
                "K2: the bad finding's row is still red after mend"
            );
        }
    }
}

#[test]
fn m24_a_table_draws_its_total_last_under_a_rule_with_no_bar() {
    let e = engine();
    let s = scene("table");
    let total = s
        .part(Part::AxisLabel)
        .find(|i| i.text() == Some("All 6 flaky tests"))
        .expect("the total row's name");
    let total_box = text_box(&e, total);
    // No mark sits on the total's line, and a rule runs above it.
    assert!(
        s.marks().all(|m| m.bounds().bottom < total_box.top),
        "M24: no bar or trend on the total"
    );
    let rule_above = s.part(Part::Grid).any(|g| {
        let b = g.bounds();
        b.top <= total_box.top && total_box.top - b.top < 20.0 && b.width() > 0.9 * s.plot.width()
    });
    assert!(rule_above, "M24: the total sits under a rule");
    let value = s
        .part(Part::Value)
        .find(|i| i.text() == Some("38"))
        .expect("the total's value");
    assert_eq!(
        value.emphasis,
        Emphasis::Ink,
        "M24: the total's value in ink"
    );
    // With no mark of its own, the total still answers hover, from the one
    // undrawn target over its row.
    let hits: Vec<&str> = s
        .part(Part::Hit)
        .filter(|h| h.bounds().top <= total_box.top && total_box.bottom <= h.bounds().bottom)
        .filter_map(|h| h.tip.as_deref())
        .collect();
    assert_eq!(
        hits,
        ["test: All 6 flaky tests\nfails: 38\nfail rate %: 3.2"],
        "M24: the total's hover"
    );
    // Every row's bar starts at one zero.
    let lefts: Vec<f32> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .map(|m| rect(m).left)
        .collect();
    assert_eq!(lefts.len(), 6, "M24: a bar a row");
    assert!(
        lefts.iter().all(|l| (l - lefts[0]).abs() < 1e-3),
        "M2: from zero"
    );
}

/// Every text of `s` sits on the card and touches no other text.
fn assert_texts_apart(e: &Engine, s: &Scene, what: &str) {
    let boxes: Vec<(String, skia_safe::Rect)> = s
        .items
        .iter()
        .filter(|i| i.text().is_some() && i.part != Part::Title && i.part != Part::Subtitle)
        .map(|i| (i.text().unwrap().to_string(), text_box(e, i)))
        .collect();
    let inner = s.plot;
    for (i, (t, b)) in boxes.iter().enumerate() {
        assert!(
            b.left >= inner.left - 0.5 && b.right <= inner.right + 0.5,
            "M24 {what}: {t:?} runs past the table"
        );
        for (u, c) in &boxes[i + 1..] {
            assert!(!overlaps(b, c), "M24 {what}: {t:?} touches {u:?}");
        }
    }
    // Each chip's text sits inside its chip, and no chip touches a bar,
    // trend or other text.
    for chip in s.part(Part::Guide).filter(|i| {
        matches!(
            i.shape,
            Shape::Rect {
                corners: Corners::All,
                ..
            }
        )
    }) {
        let r = rect(chip);
        assert!(
            r.left >= inner.left - 0.5 && r.right <= inner.right + 0.5,
            "M24 {what}: chip"
        );
        for m in s.marks() {
            assert!(
                !overlaps(&r, &m.bounds()),
                "M24 {what}: a chip touches a mark"
            );
        }
    }
}

#[test]
fn m24_table_text_fits_its_columns_without_touching_at_every_width() {
    let e = engine();
    let worst = serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/intents/worst-case/table-worst.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for (name, v) in [("table", fixture("table")), ("table-worst", worst)] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        // Every whole width from the narrowest card to 720 px: a float
        // remainder at one width once crashed the column shrinking. Each
        // width draws with its text apart, or is refused because the
        // columns do not fit; once one width draws, every wider one does.
        let mut drew = None;
        let mut width = tiles_engine::MIN_WIDTH;
        while width <= 720.0 {
            let at = format!("{name} at {width}");
            match e.scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            ) {
                Ok(s) => {
                    assert_texts_apart(&e, &s, &at);
                    drew.get_or_insert(width);
                }
                Err(err) => {
                    let err = err.to_string();
                    assert!(
                        err.contains("do not fit side by side"),
                        "{at}: refused for another reason: {err}"
                    );
                    assert!(drew.is_none(), "{at}: refused after {drew:?} drew");
                }
            }
            width += 1.0;
        }
        assert!(
            drew.is_some_and(|w| w <= 420.0),
            "{name} first draws at {drew:?}"
        );
    }
    // The worst case's twelve rows and total are all drawn.
    let s = e
        .scene(
            &tiles_intent::parse(&{
                let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/intents/worst-case/table-worst.json");
                std::fs::read_to_string(path).unwrap()
            })
            .unwrap(),
            &Options::default(),
        )
        .unwrap();
    assert_eq!(
        table_names(&s).len(),
        1 + 12 + 1,
        "M24: heading, 12 rows and the total"
    );
}

/// A column that holds a text cell among its numbers is still written as
/// a number column writes them: each number whole, right-aligned on the
/// column's edge, at every width that draws (ADR-168: a number is never
/// cut).
#[test]
fn m24_a_number_in_a_column_with_text_is_never_cut() {
    let e = engine();
    let mut v = fixture("table");
    v["data"]["rows"][0]["p95 s"] = serde_json::json!(12_345_678.9);
    let numbers = |s: &Scene| -> Vec<String> {
        s.part(Part::Value)
            .filter_map(|i| i.text().map(String::from))
            .collect()
    };
    // The column's numbers as a column of numbers alone writes them: the
    // values right-aligned on the last number column's edge.
    let mut plain = v.clone();
    plain["data"]["rows"][5]["p95 s"] = serde_json::Value::Null;
    let alone = scene_of(&plain).unwrap();
    let ends: Vec<(f32, String)> = alone
        .part(Part::Value)
        .filter_map(|i| match &i.shape {
            Shape::Text {
                x,
                anchor: Anchor::End,
                ..
            } => Some((*x, i.text()?.to_string())),
            _ => None,
        })
        .collect();
    let edge = ends.iter().map(|e| e.0).fold(f32::MIN, f32::max);
    let want: Vec<String> = ends
        .into_iter()
        .filter(|e| (e.0 - edge).abs() < 0.01)
        .map(|e| e.1)
        .collect();
    assert_eq!(want.len(), 5, "the p95 column's numbers: {want:?}");
    let mut mixed = v;
    mixed["data"]["rows"][5]["p95 s"] = serde_json::json!("n/a");
    let intent = tiles_intent::parse(&mixed.to_string()).unwrap();
    let mut width = tiles_engine::MIN_WIDTH;
    let mut drew = 0;
    while width <= 720.0 {
        if let Ok(s) = e.scene(
            &intent,
            &Options {
                width,
                ..Options::default()
            },
        ) {
            drew += 1;
            assert_texts_apart(&e, &s, &format!("mixed column at {width}"));
            let items: Vec<&Item> = want
                .iter()
                .map(|t| {
                    s.part(Part::Value)
                        .find(|i| i.text() == Some(t.as_str()))
                        .unwrap_or_else(|| {
                            panic!("M24 at {width}: {t} whole among {:?}", numbers(&s))
                        })
                })
                .collect();
            let mut rights = Vec::new();
            for (t, item) in want.iter().zip(items) {
                match &item.shape {
                    Shape::Text {
                        x,
                        anchor: Anchor::End,
                        ..
                    } => rights.push(*x),
                    other => panic!("M24 at {width}: {t} right-aligned, not {other:?}"),
                }
            }
            assert!(
                rights.iter().all(|x| (x - rights[0]).abs() < 0.01),
                "M24 at {width}: the column's numbers end on one edge: {rights:?}"
            );
            assert!(
                s.part(Part::Value).any(|i| i.text() == Some("n/a")),
                "M24 at {width}: the text cell is drawn"
            );
        }
        width += 1.0;
    }
    assert!(drew > 0, "M24: the mixed table draws at some width");
}

#[test]
fn m24_a_table_too_wide_for_its_card_is_refused() {
    let intent = tiles_intent::parse(&fixture("table").to_string()).unwrap();
    let err = engine()
        .scene(
            &intent,
            &Options {
                width: 300.0,
                ..Options::default()
            },
        )
        .unwrap_err()
        .to_string();
    assert_eq!(
        err,
        "data.rows: the table's 6 columns do not fit side by side on a 300 px card; send \
         fewer columns, or render the card wider"
    );
}

#[test]
fn m24_a_table_refuses_what_it_cannot_show() {
    let refused = |v: serde_json::Value| scene_of(&v).unwrap_err().to_string();
    // Thirteen rows.
    let mut v = fixture("table");
    let rows = v["data"]["rows"].as_array_mut().unwrap();
    for i in 0..7 {
        rows.push(serde_json::json!({"test": format!("test_more_{i}"), "fails": 1}));
    }
    assert_eq!(
        refused(v),
        "data.rows: 13 rows is more than a table shows (12); send the 12 rows the title is \
         about, or use bar for a longer ranking"
    );
    // Seven columns; a column in the rows that no role names is not one.
    let mut v = fixture("table");
    v["data"]["rows"][0]["owner"] = "ci".into();
    assert_eq!(scene_of(&v).unwrap().items, scene("table").items);
    v["fields"]["columns"] = serde_json::json!(["fail rate %", "p95 s", "owner"]);
    assert_eq!(
        refused(v),
        "fields.columns: makes 7 columns with the names, measure, trend and chip, more than \
         a table shows (6); list fewer columns in fields.columns"
    );
    // The columns show in the order listed.
    let mut v = fixture("table");
    v["fields"]["columns"] = serde_json::json!(["p95 s", "fail rate %"]);
    let heads = texts(&scene_of(&v).unwrap(), Part::AxisLabel);
    let at = |h: &str| heads.iter().position(|t| t == h).unwrap();
    assert!(at("p95 s") < at("fail rate %"), "M24: {heads:?}");
    // A name in two rows.
    let mut v = fixture("table");
    v["data"]["rows"][1]["test"] = "test_kitty_reflow".into();
    assert!(refused(v).contains("names two rows of the table"));
    // A total that names no row, says every row is a step, or is highlighted.
    let mut v = fixture("table");
    v["total"] = "Everything".into();
    assert!(refused(v).starts_with("total: \"Everything\" names no row of the table"));
    let mut v = fixture("table");
    v["total"] = false.into();
    assert!(refused(v).starts_with("total: is false, which says nothing of a table"));
    let mut v = fixture("table");
    v["highlight"] = serde_json::json!(["All 6 flaky tests"]);
    assert!(refused(v).starts_with("highlight[0]: \"All 6 flaky tests\" is the total row"));
    // A trend column holding text, or named by another role.
    let mut v = fixture("table");
    v["data"]["rows"][2]["w3"] = "n/a".into();
    assert_eq!(
        refused(v),
        "fields.trend[2]: column \"w3\" holds text in row 2; send each period's value as a \
         plain number, with no separators, symbols or units"
    );
    let mut v = fixture("table");
    v["fields"]["trend"] = serde_json::json!(["fails", "w1"]);
    assert!(refused(v).starts_with("fields.trend[0]: lists column \"fails\", which fields.y"));
    let mut v = fixture("table");
    v["fields"]["columns"] = serde_json::json!(["p95 s", "w2"]);
    assert!(refused(v).starts_with("fields.columns[1]: lists column \"w2\", which fields.trend"));
    // A list of measures, and a trend on a form that draws none.
    let mut v = fixture("table");
    v["fields"]["y"] = serde_json::json!(["fails", "p95 s"]);
    assert!(refused(v).starts_with("fields.y: form table takes one y column"));
    let mut v = fixture("bar");
    v["fields"]["trend"] = serde_json::json!(["revenue"]);
    assert_eq!(
        refused(v),
        "fields.trend: form bar has no role trend; use the roles x, y"
    );
}

#[test]
fn m24_a_tables_hover_names_every_column_of_its_row() {
    let s = scene("table");
    let bar = s
        .marks()
        .find(|m| m.highlighted && matches!(m.shape, Shape::Rect { .. }))
        .unwrap();
    // The text the card draws under a column's heading in the bar's row.
    let cy = rect(bar).center_y();
    let drawn = |head: &str| -> String {
        let hx = s
            .part(Part::AxisLabel)
            .find_map(|i| match &i.shape {
                Shape::Text { text, x, .. } if text == head => Some(*x),
                _ => None,
            })
            .unwrap();
        s.part(Part::Value)
            .filter_map(|i| match &i.shape {
                Shape::Text { text, x, y, .. } if (*x - hx).abs() < 0.5 => {
                    Some((text.clone(), (*y - cy).abs()))
                }
                _ => None,
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0
    };
    // The rows send the rate in tenths, 7.0 among them.
    let rate = drawn("fail rate %");
    assert_eq!(rate, "7.0");
    let p95 = drawn("p95 s");
    assert_eq!(
        bar.tip.as_deref().unwrap_or_default(),
        format!(
            "test: test_pane_resize\nfails: 14\nfail rate %: {rate}\np95 s: {p95}\nw1–w8: 1, 1, \
             2, 1, 3, 2, 4, 5\nstatus: quarantine"
        ),
        "the hover says what the cell draws"
    );
}

/// A table names each value by its row's name, so a row answers hover across
/// its whole width, its name included, as the total row does: one undrawn
/// target a row, the table wide, with the row's own hover text and, for the
/// tooltip's swatch, the colour of the row's bar. The smallest target under
/// a pointer wins, so a bar still answers for itself where it is drawn.
#[test]
fn m24_a_tables_row_answers_hover_across_its_whole_width_its_name_included() {
    let e = engine();
    let s = scene("table");
    let rows = fixture("table")["data"]["rows"].as_array().unwrap().clone();
    let targets: Vec<&Item> = s.part(Part::Hit).collect();
    assert_eq!(targets.len(), rows.len(), "M24: one row target a row");
    for pair in targets.windows(2) {
        assert!(
            rect(pair[0]).bottom <= rect(pair[1]).top,
            "M24: no two row targets overlap"
        );
    }
    for scale in [1.0, 2.0] {
        let hits = hit_map(&s, scale);
        #[allow(clippy::cast_possible_truncation)] // Test coordinates.
        let px = |v: f32| (v * scale).round() as i32;
        for target in &targets {
            let b = rect(target);
            assert!(
                (b.left - s.plot.left).abs() < 1e-3 && (b.right - s.plot.right).abs() < 1e-3,
                "M24: a row target is as wide as the table"
            );
            let tip = target.tip.as_deref().expect("a row target's hover text");
            let name = s
                .part(Part::AxisLabel)
                .filter(|i| matches!(i.shape, Shape::Text { .. }))
                .find(|i| {
                    let t = text_box(&e, i);
                    b.top <= t.top
                        && t.bottom <= b.bottom
                        && i.text()
                            .is_some_and(|name| tip.starts_with(&format!("test: {name}")))
                })
                .expect("M24: the row writes its name");
            let name_box = text_box(&e, name);
            let under = hit_at(&hits, px(name_box.center_x()), px(name_box.center_y()))
                .expect("M24: a row's name answers hover");
            assert_eq!(under.row, target.datum, "M24: the name answers for its row");
            assert_eq!(under.tip, tip, "M24: the name says what its row's bar says");
            // The row's bar, where it draws one, answers for itself, with
            // the same words, and gives the row target its colour.
            let bar = s
                .marks()
                .filter(|m| m.datum == target.datum)
                .find(|m| matches!(m.shape, Shape::Rect { .. }));
            let Some(bar) = bar else {
                assert_eq!(target.color, e.tokens().palette(s.theme).grid);
                continue;
            };
            assert_eq!(bar.tip.as_deref(), Some(tip));
            assert_eq!(
                (target.color, target.emphasis),
                (bar.color, bar.emphasis),
                "M24: the row target takes its bar's colour"
            );
            let on_bar = hit_at(&hits, px(rect(bar).center_x()), px(rect(bar).center_y()))
                .expect("M24: a bar answers hover");
            let area = |h: &tiles_engine::hit::Hit| (h.right - h.left) * (h.bottom - h.top);
            assert!(
                area(on_bar) < area(under),
                "M24: the bar's own target wins where the bar is drawn"
            );
            assert_eq!(on_bar.row, target.datum);
        }
    }
}

/// A missing period breaks a table's trend line rather than bridging it, as
/// a line's gap does: each run of periods with numbers is its own line, a
/// lone value between gaps is a dot, and the end dot stays on the row's last
/// value.
#[test]
fn m24_a_tables_trend_breaks_at_a_missing_period() {
    let lines = |s: &Scene| -> Vec<Vec<(f32, f32)>> {
        s.marks()
            .filter(|m| m.highlighted)
            .filter_map(|m| match &m.shape {
                Shape::Line { points, .. } => Some(points.clone()),
                _ => None,
            })
            .collect()
    };
    let dots = |s: &Scene| -> Vec<f32> {
        s.marks()
            .filter(|m| m.highlighted)
            .filter_map(|m| match m.shape {
                Shape::Circle { cx, .. } => Some(cx),
                _ => None,
            })
            .collect()
    };
    // The named row's eight periods, where the whole trend draws them.
    let whole = lines(&scene("table"));
    assert_eq!(whole.len(), 1, "an unbroken trend is one line");
    let at: Vec<f32> = whole[0].iter().map(|p| p.0).collect();
    assert_eq!(at.len(), 8);
    let near = |x: f32, k: usize| (x - at[k]).abs() < 0.01;
    // The named row is the fixture's second; w4 and w6 go missing, leaving
    // w1-w3, w5 alone and w7-w8.
    let mut v = fixture("table");
    v["data"]["rows"][1]["w4"] = serde_json::Value::Null;
    v["data"]["rows"][1]["w6"] = serde_json::Value::Null;
    let s = scene_of(&v).unwrap();
    let runs = lines(&s);
    let spans: Vec<(f32, f32)> = runs.iter().map(|r| (r[0].0, r[r.len() - 1].0)).collect();
    assert_eq!(runs.len(), 2, "two runs of periods: {spans:?}");
    assert!(
        near(spans[0].0, 0) && near(spans[0].1, 2),
        "w1-w3: {spans:?}"
    );
    assert!(
        near(spans[1].0, 6) && near(spans[1].1, 7),
        "w7-w8: {spans:?}"
    );
    for (k, gap) in [(3, at[3]), (5, at[5])] {
        assert!(
            spans.iter().all(|&(a, b)| !(a < gap && gap < b)),
            "no line crosses w{}: {spans:?}",
            k + 1
        );
    }
    let ds = dots(&s);
    assert_eq!(ds.len(), 2, "a dot on w5 and the end dot: {ds:?}");
    assert!(ds.iter().any(|&x| near(x, 4)), "w5 alone is a dot: {ds:?}");
    assert!(ds.iter().any(|&x| near(x, 7)), "the end dot on w8: {ds:?}");
    // A missing last period leaves the end dot on the last value sent.
    let mut v = fixture("table");
    v["data"]["rows"][1]["w8"] = serde_json::Value::Null;
    let s = scene_of(&v).unwrap();
    let ds = dots(&s);
    assert_eq!(ds.len(), 1, "{ds:?}");
    assert!(near(ds[0], 6), "the end dot on w7: {ds:?}");
}

/// Every row's trend line is drawn on one scale, the rows' and not the
/// total's, as small multiples share one (M21): a quiet row stays nearly
/// flat beside the named row that climbs, as the plan's mockup draws it.
#[test]
fn m24_a_tables_trend_lines_share_one_scale() {
    let s = scene("table");
    let extent = |m: &&Item| match &m.shape {
        Shape::Line { points, .. } => {
            let ys = points.iter().map(|p| p.1);
            let lo = ys.clone().fold(f32::INFINITY, f32::min);
            let hi = ys.fold(f32::NEG_INFINITY, f32::max);
            Some(hi - lo)
        }
        _ => None,
    };
    let named: Vec<f32> = s
        .marks()
        .filter(|m| m.highlighted)
        .filter_map(|m| extent(&m))
        .collect();
    assert_eq!(named.len(), 1, "the named row's one line");
    // The fixture's trends span 0-5 over all rows; the named row runs 1-5
    // (four steps), the others 1-2, 0-1, 0-2, 0-1 and 0-1.
    let mut ratios: Vec<f32> = s
        .marks()
        .filter(|m| !m.highlighted)
        .filter_map(|m| extent(&m))
        .map(|h| h / named[0])
        .collect();
    ratios.sort_by(f32::total_cmp);
    let want = [0.25, 0.25, 0.25, 0.25, 0.5];
    assert_eq!(ratios.len(), want.len(), "{ratios:?}");
    for (got, want) in ratios.iter().zip(want) {
        assert!((got - want).abs() < 0.01, "steps on one scale: {ratios:?}");
    }
}

/// On the MCP route, mend draws what render refuses, with a note (ADR-020):
/// a table's `total: false`, and a list role a form does not have.
#[test]
fn m24_mend_drops_what_a_table_or_another_form_cannot_take() {
    let e = engine();
    let cases = [
        (
            "table",
            {
                let mut v = fixture("table");
                v["total"] = serde_json::Value::Bool(false);
                v
            },
            "A table has no steps, so Tiles left total out.",
        ),
        (
            "bar",
            {
                let mut v = fixture("bar");
                v["fields"]["trend"] = serde_json::json!(["revenue"]);
                v
            },
            "Form bar has no role trend, so Tiles left it out.",
        ),
        (
            "bar",
            {
                let mut v = fixture("bar");
                v["fields"]["columns"] = serde_json::json!(["revenue"]);
                v
            },
            "Form bar has no role columns, so Tiles left it out.",
        ),
    ];
    for (name, v, note) in cases {
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        assert!(
            e.scene(&intent, &Options::default()).is_err(),
            "{name}: refused without mend: {v}"
        );
        e.mend(&mut intent);
        assert!(
            intent.notes.iter().any(|n| n == note),
            "{name}: {:?}",
            intent.notes
        );
        e.scene(&intent, &Options::default())
            .unwrap_or_else(|err| panic!("{name}: draws after mend: {err}"));
    }
}

/// A trend sent as numeric text draws with a note, as any number column
/// does (ADR-020); text that spells no plain number is still refused.
#[test]
fn m24_a_tables_trend_sent_as_text_is_read_as_its_number() {
    let e = engine();
    let mended = |v: &serde_json::Value| {
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        e.mend(&mut intent);
        let drawn = e.scene(&intent, &Options::default());
        (intent, drawn)
    };
    let mut v = fixture("table");
    v["data"]["rows"][1]["fails"] = "14".into();
    v["data"]["rows"][1]["w1"] = "1".into();
    let (intent, drawn) = mended(&v);
    assert_eq!(
        intent.notes,
        [
            "Tiles read 1 text value in column \"fails\" as numbers.",
            "Tiles read 1 text value in column \"w1\" as numbers.",
        ]
    );
    assert_eq!(drawn.unwrap().items, scene("table").items);
    let mut v = fixture("table");
    v["data"]["rows"][1]["w1"] = "1 run".into();
    let (_, drawn) = mended(&v);
    assert_eq!(
        drawn.unwrap_err().to_string(),
        "fields.trend[0]: column \"w1\" holds text in row 1; send each period's value as a \
         plain number, with no separators, symbols or units"
    );
}

/// A donut's parts: each ring mark with its angle span along the outer
/// edge, measured from the ring's centre, clockwise from twelve o'clock.
fn donut_arcs(s: &Scene) -> Vec<(&Item, f32, f32)> {
    let c = s.plot;
    let (cx, cy, outer) = (c.center_x(), c.center_y(), c.width() / 2.0);
    s.marks()
        .map(|m| {
            let Shape::Area { points, .. } = &m.shape else {
                panic!("M28: a donut part is not a filled outline: {m:?}")
            };
            let angles: Vec<f32> = points
                .iter()
                .filter(|(x, y)| ((x - cx).hypot(y - cy) - outer).abs() < 0.01)
                .map(|(x, y)| {
                    let a = (y - cy).atan2(x - cx) + std::f32::consts::FRAC_PI_2;
                    a.rem_euclid(std::f32::consts::TAU)
                })
                .collect();
            // The outline closes on its first point, so the span is the
            // furthest any point reaches clockwise from it.
            let from = angles[0];
            let reach = angles
                .iter()
                .map(|a| (a - from).rem_euclid(std::f32::consts::TAU))
                .fold(0.0, f32::max);
            (m, from, from + reach)
        })
        .collect()
}

/// A donut's list beside the ring: its swatches, names and values, row by
/// row.
fn donut_list(s: &Scene) -> (Vec<Rgba>, Vec<String>, Vec<String>) {
    let swatches = s
        .part(Part::Legend)
        .filter(|i| matches!(i.shape, Shape::Rect { .. }))
        .map(|i| i.color)
        .collect();
    let names = s
        .part(Part::Legend)
        .filter_map(|i| i.text().map(String::from))
        .filter(|t| t != "Total")
        .collect();
    (swatches, names, texts(s, Part::Value))
}

#[test]
fn m28_a_donut_draws_its_parts_largest_first_round_one_ring_with_the_total_inside() {
    let e = engine();
    let s = scene("donut");
    let pal = e.tokens().palette(s.theme);
    let arcs = donut_arcs(&s);
    // EC2 6,900, RDS 1,950, S3 800, CloudFront 350, Lambda 160: sent out
    // of order, drawn largest first.
    let shares = [6900.0, 1950.0, 800.0, 350.0, 160.0].map(|v| v / 10_160.0);
    assert_eq!(arcs.len(), 5, "M28: one arc per part");
    let seam = 1.5 / (s.plot.width() / 2.0);
    let mut at = 0.0;
    for ((m, from, to), share) in arcs.iter().zip(shares) {
        let span = to - from + seam;
        assert!(
            (span - share * std::f32::consts::TAU).abs() < 0.01,
            "M28: {:?} spans {span} rad for a share of {share}",
            m.datum
        );
        assert!(
            (from - seam / 2.0 - at).abs() < 0.01,
            "M28: each part starts where the one before ends, from twelve o'clock"
        );
        at = to + seam / 2.0;
    }
    assert!(
        (at - std::f32::consts::TAU).abs() < 0.01,
        "M28: one whole turn"
    );
    // The named part takes the accent, the rest the ordered context greys.
    let colours: Vec<(Emphasis, Rgba)> = arcs.iter().map(|(m, ..)| (m.emphasis, m.color)).collect();
    assert_eq!(
        colours[0],
        (Emphasis::Accent, pal.accent),
        "M28: EC2 is named"
    );
    for (k, c) in colours[1..].iter().enumerate() {
        assert_eq!(
            *c,
            (Emphasis::Context(k), pal.context[k]),
            "M28: the rest in ordered greys"
        );
    }
    // The list: one row per part in the ring's order, its swatch the arc's
    // colour, its amount and its share.
    let (swatches, names, values) = donut_list(&s);
    assert_eq!(names, ["EC2", "RDS", "S3", "CloudFront", "Lambda"], "M28");
    assert_eq!(
        swatches,
        colours.iter().map(|c| c.1).collect::<Vec<_>>(),
        "M28: each swatch is its part's colour"
    );
    assert_eq!(
        values,
        [
            "$10,160", "$6,900", "68%", "$1,950", "19%", "$800", "8%", "$350", "3%", "$160", "2%"
        ],
        "M28: the total, then each part's amount and share"
    );
    // The total sits inside the hole, and the list clear of the ring.
    let total = s.part(Part::Value).next().unwrap();
    let b = text_box(&e, total);
    let hole = s.plot.width() / 2.0 * 0.64;
    for (x, y) in [
        (b.left, b.top),
        (b.right, b.top),
        (b.left, b.bottom),
        (b.right, b.bottom),
    ] {
        assert!(
            (x - s.plot.center_x()).hypot(y - s.plot.center_y()) < hole,
            "M28: the total fits in the hole"
        );
    }
    for i in s.part(Part::Legend).skip(1) {
        let r = i.bounds();
        assert!(
            r.left > s.plot.right || i.text() == Some("Total"),
            "M28: the list sits beside the ring"
        );
    }
}

#[test]
fn m28_a_donut_names_one_part_or_none_and_red_only_for_a_bad_finding() {
    let e = engine();
    let mut v = fixture("donut");
    v["claim"]["tone"] = "bad".into();
    let s = scene_of(&v).unwrap();
    let pal = e.tokens().palette(s.theme);
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "M28");
    assert_eq!(
        (named[0].emphasis, named[0].color),
        (Emphasis::Bad, pal.bad),
        "K2"
    );
    let s = without_highlight("donut");
    let colours: Vec<Emphasis> = s.marks().map(|m| m.emphasis).collect();
    assert_eq!(
        colours,
        (0..5).map(Emphasis::Series).collect::<Vec<_>>(),
        "M28: with nothing named, the parts take the categorical order (K6)"
    );
    let mut v = fixture("donut");
    v["highlight"] = serde_json::json!(["EC2", "RDS"]);
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "highlight: 2 parts named on donut, only 1 can take the accent; name one part, or \
         drop highlight to give each part its own colour"
    );
    // The correction pass keeps the first part named and says so.
    v["title"] = "EC2 and RDS are most of the December AWS bill".into();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(intent.highlight, ["EC2"], "M28");
    assert!(
        intent
            .notes
            .contains(&"Only one part can take the accent, so Tiles highlighted EC2 alone.".into()),
        "{:?}",
        intent.notes
    );
}

#[test]
fn m28_the_correction_pass_keeps_the_part_the_title_names() {
    let e = engine();
    let mut intent = tiles_intent::parse(&fixture("donut").to_string()).unwrap();
    e.mend(&mut intent);
    assert_eq!(
        intent.highlight,
        ["EC2"],
        "M28: the title names EC2 as written"
    );
    let s = e.scene(&intent, &Options::default()).unwrap();
    let pal = e.tokens().palette(s.theme);
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "M28: one ring mark named after mending");
    assert_eq!(
        (named[0].emphasis, named[0].color),
        (Emphasis::Accent, pal.accent),
        "M28"
    );
}

#[test]
fn m28_each_part_answers_hover_on_its_list_row() {
    let e = engine();
    let s = scene("donut");
    let hits = hit_map(&s, 1.0);
    let shares = ["68%", "19%", "8%", "3%", "2%"];
    assert_eq!(hits.len(), shares.len(), "M28: one hover target per part");
    let swatches: Vec<skia_safe::Rect> = s
        .part(Part::Legend)
        .filter(|i| matches!(i.shape, Shape::Rect { .. }))
        .map(Item::bounds)
        .collect();
    let share_right = s
        .part(Part::Value)
        .filter(|i| i.text().is_some_and(|t| t.ends_with('%')))
        .map(|i| text_box(&e, i).right)
        .fold(0.0, f32::max);
    for (k, share) in shares.iter().enumerate() {
        let want = format!("share: {share}");
        assert!(
            hits[k].tip.ends_with(&want),
            "M28: part {k}'s tip ends with its share: {:?}",
            hits[k].tip
        );
        let swatch = swatches[k];
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = (
            f32::midpoint(swatch.left, share_right).round() as i32,
            swatch.center_y().round() as i32,
        );
        let hit = hit_at(&hits, x, y).expect("M28: the row's centre answers hover");
        assert!(
            hit.tip.ends_with(&want),
            "M28: row {k} answers with its own part: {:?}",
            hit.tip
        );
    }
}

#[test]
fn m28_a_sixth_part_is_refused_with_the_fix_to_group_the_rest_as_other() {
    let mut v = fixture("donut");
    v["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"service": "Route 53", "spend": 40}));
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "data.rows: 6 parts is more than donut draws (5); keep the 4 largest and group the \
         rest as Other"
    );
    // Rows that repeat a part add up to one part, so five parts still draw.
    v["data"]["rows"][5]["service"] = "S3".into();
    let s = scene_of(&v).unwrap();
    assert_eq!(s.marks().count(), 5, "M28: a repeated part is summed");
    // One part, a negative amount and a whole of zero are refused too.
    let mut one = fixture("donut");
    one["data"]["rows"] = serde_json::json!([{"service": "EC2", "spend": 6900}]);
    assert!(
        scene_of(&one)
            .unwrap_err()
            .to_string()
            .contains("big-number for one value")
    );
    let mut negative = fixture("donut");
    negative["data"]["rows"][2]["spend"] = (-800).into();
    assert!(
        scene_of(&negative)
            .unwrap_err()
            .to_string()
            .contains("amounts of zero or more")
    );
    let mut zero = fixture("donut");
    for row in zero["data"]["rows"].as_array_mut().unwrap() {
        row["spend"] = 0.into();
    }
    assert!(
        scene_of(&zero)
            .unwrap_err()
            .to_string()
            .contains("add up to zero")
    );
}

#[test]
fn m28_a_part_with_a_negative_row_is_refused_whatever_its_rows_add_up_to_and_in_any_order() {
    let mut negative = fixture("donut");
    negative["data"]["rows"][2]["spend"] = (-800).into();
    let refused = scene_of(&negative).unwrap_err().to_string();
    let cases = [
        (
            "negative after a positive row",
            serde_json::json!([
                {"service": "EC2", "spend": 10},
                {"service": "EC2", "spend": -5},
                {"service": "S3", "spend": 20}
            ]),
        ),
        (
            "negative row first",
            serde_json::json!([
                {"service": "EC2", "spend": -5},
                {"service": "EC2", "spend": 10},
                {"service": "S3", "spend": 20}
            ]),
        ),
        (
            "whole of zero",
            serde_json::json!([
                {"service": "EC2", "spend": 10},
                {"service": "EC2", "spend": -10},
                {"service": "S3", "spend": 0}
            ]),
        ),
    ];
    for (case, rows) in cases {
        let mut v = fixture("donut");
        v["data"]["rows"] = rows;
        assert_eq!(
            scene_of(&v).unwrap_err().to_string(),
            refused,
            "M28: a part with a negative row is refused ({case})"
        );
    }
}

#[test]
fn m28_a_tiny_share_reads_under_1_and_keeps_a_sliver_and_a_zero_part_only_its_row() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/worst-case/donut-worst.json");
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let s = scene_of(&v).unwrap();
    let arcs = donut_arcs(&s);
    assert_eq!(arcs.len(), 4, "M28: a part of zero draws no arc");
    let (_, from, to) = arcs[3];
    assert!(to > from, "M28: a part under 1% still shows as a sliver");
    let (_, names, values) = donut_list(&s);
    assert_eq!(names.len(), 5, "M28: every part has its row, zero included");
    assert_eq!(
        &values[values.len() - 4..],
        ["1,284", "<1%", "0", "0%"],
        "M28"
    );
}

#[test]
fn m28_a_donut_keeps_its_text_on_the_card_and_apart_at_every_width() {
    let e = engine();
    let worst =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/intents/worst-case/donut-worst.json");
    let worst: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(worst).unwrap()).unwrap();
    let mut wide = fixture("donut");
    wide["data"]["rows"][0]["spend"] = 123_456.78.into();
    for v in [fixture("donut"), worst, wide] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let parts = v["data"]["rows"].as_array().unwrap().len();
        for width in [
            tiles_engine::MIN_WIDTH,
            300.0,
            320.0,
            345.0,
            380.0,
            460.0,
            540.0,
            640.0,
            900.0,
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let boxes: Vec<skia_safe::Rect> = s
                .items
                .iter()
                .filter(|i| i.text().is_some() && !matches!(i.part, Part::Title | Part::Subtitle))
                .map(|i| text_box(&e, i))
                .collect();
            for b in &boxes {
                assert!(
                    b.left >= s.card.left && b.right <= s.card.right,
                    "M28: text runs off a {width} px card"
                );
            }
            for (i, a) in boxes.iter().enumerate() {
                for b in &boxes[i + 1..] {
                    assert!(!overlaps(a, b), "M28: two texts touch on a {width} px card");
                }
            }
            let (_, names, values) = donut_list(&s);
            assert_eq!(names.len(), parts, "M28: a row per part at {width} px");
            assert_eq!(values.len(), 1 + 2 * parts, "M28: {width} px");
            assert!(
                names.iter().all(|t| t.chars().any(|ch| ch != '…')),
                "M28: every name keeps some of itself on a {width} px card: {names:?}"
            );
            let hole = s.plot.width() / 2.0 * 0.64;
            let ring = s.marks().map(Item::bounds).collect::<Vec<_>>();
            for b in boxes.iter().filter(|b| {
                (b.center_x() - s.plot.center_x()).hypot(b.center_y() - s.plot.center_y()) > hole
            }) {
                assert!(
                    ring.iter().all(|r| !overlaps(b, r)),
                    "M28: the list stays clear of the ring on a {width} px card"
                );
            }
        }
    }
}

/// A timeline of `rows` as (name, start, end, progress), with `extra` keys
/// at the top level.
fn timeline_of(
    rows: &[(&str, f64, f64, Option<f64>)],
    extra: &serde_json::Value,
) -> serde_json::Value {
    let rows: Vec<serde_json::Value> = rows
        .iter()
        .map(|(n, a, b, p)| serde_json::json!({"task": n, "from": a, "to": b, "done": p}))
        .collect();
    let mut v = serde_json::json!({
        "v": 1, "form": "timeline", "title": "Work runs to the freeze",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": {"x": "task", "start": "from", "end": "to", "progress": "done"},
        "data": {"rows": rows}
    });
    if rows.iter().all(|r| r["done"].is_null()) {
        v["fields"].as_object_mut().unwrap().remove("progress");
    }
    for (k, val) in extra.as_object().unwrap() {
        v[k] = val.clone();
    }
    v
}

/// The whole span each row's bar covers, done part and track together, in
/// row order.
fn timeline_spans(s: &Scene) -> Vec<(f32, f32)> {
    let mut spans: Vec<(usize, f32, f32)> = Vec::new();
    for i in &s.items {
        let (Shape::Rect { rect, .. }, Some(row)) = (&i.shape, i.datum) else {
            continue;
        };
        if !matches!(i.part, Part::Mark | Part::Guide) {
            continue;
        }
        match spans.iter_mut().find(|(r, ..)| *r == row) {
            Some(span) => {
                span.1 = span.1.min(rect.left);
                span.2 = span.2.max(rect.right);
            }
            None => spans.push((row, rect.left, rect.right)),
        }
    }
    spans.into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// M27: a timeline draws one bar per row in the order sent, from its start
/// to its end on one scale, and writes its length past its end; the row the
/// title names is red on a bad finding and every other bar grey, with no
/// colour of its own for a row's state (K1, K2).
#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::similar_names
)] // Positions on the card are f32; the rows' values are f64.
fn m27_a_timeline_draws_each_row_from_its_start_to_its_end_with_its_length() {
    let e = engine();
    let v = fixture("timeline");
    let s = scene_of(&v).unwrap();
    // The title names the highlighted job as written, so the MCP route's
    // correction keeps it and its bar alone takes the colour.
    let (mended, ms) = mended_scene(&v);
    let ms = ms.unwrap();
    assert_eq!(
        mended.highlight,
        ["pane tests"],
        "M27: mend keeps the named row"
    );
    let lit: Vec<Option<usize>> = ms
        .marks()
        .filter(|m| m.highlighted)
        .map(|m| m.datum)
        .collect();
    assert_eq!(
        lit,
        [Some(4)],
        "M27: after mend the pane tests bar alone is named"
    );
    let rows = v["data"]["rows"].as_array().unwrap();
    let num = |r: &serde_json::Value, k: &str| r[k].as_f64().unwrap();
    let names: Vec<String> = rows
        .iter()
        .map(|r| r["job"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        texts(&s, Part::AxisLabel)[..names.len()],
        names[..],
        "M27: one row per job, in the order sent"
    );
    let spans = timeline_spans(&s);
    assert_eq!(spans.len(), rows.len(), "M27: one bar per row");
    // One scale: every bar's ends sit where a single line through the first
    // two distinct values puts them.
    let (a, b) = (num(&rows[0], "started"), num(&rows[0], "finished"));
    let per = (spans[0].1 - spans[0].0) / (b - a) as f32;
    let at = |v: f64| spans[0].0 + per * (v - a) as f32;
    for (r, (x0, x1)) in rows.iter().zip(&spans) {
        assert!(
            (x0 - at(num(r, "started"))).abs() < 0.01 && (x1 - at(num(r, "finished"))).abs() < 0.01,
            "M27: {} runs from its start to its end on the axis",
            r["job"]
        );
    }
    let values: Vec<&Item> = s.part(Part::Value).collect();
    assert_eq!(values.len(), rows.len(), "M27: each row writes its length");
    let off = e.tokens().marks.row_value_offset;
    for ((r, v), (_, x1)) in rows.iter().zip(&values).zip(&spans) {
        let len = num(r, "finished") - num(r, "started");
        let written = v.text().unwrap().replace(',', "");
        let read: f64 = written
            .trim_end_matches(|c: char| !c.is_ascii_digit())
            .parse()
            .unwrap_or(f64::NAN);
        assert!(
            (read - len).abs() < 1e-9,
            "M27: {} writes its length {len}, not {written}",
            r["job"]
        );
        let b = text_box(&e, v);
        assert!(
            (b.left - x1 - off).abs() < 0.01,
            "M27: {}'s length sits the tokens' offset past its end",
            r["job"]
        );
    }
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert_eq!(named.len(), 1, "M27: the fixture names one row");
    assert_eq!(
        named[0].emphasis,
        Emphasis::Bad,
        "K2: a bad finding's row is red"
    );
    assert!(
        s.marks()
            .all(|m| m.highlighted || m.emphasis == Emphasis::Grey),
        "K1: every row the title does not name is grey"
    );
    for i in s
        .items
        .iter()
        .filter(|i| matches!(i.part, Part::Mark | Part::Guide))
    {
        assert!(
            matches!(
                i.emphasis,
                Emphasis::Accent
                    | Emphasis::Bad
                    | Emphasis::Grey
                    | Emphasis::Track
                    | Emphasis::Neutral(0)
            ),
            "M27: no status colour on a timeline: {:?}",
            i.emphasis
        );
    }
}

/// M27: a progress share fills each bar from its start in its row's colour
/// over a track for the rest, a row sent no progress beside rows that are
/// is all track, as nothing of it is known done, and `today` draws a dashed rule at its place
/// on the axis, named over the rows and broken round any length it would
/// cross.
#[test]
#[allow(
    clippy::cast_possible_truncation,
    clippy::many_single_char_names,
    clippy::similar_names,
    clippy::too_many_lines
)] // Positions on the card are f32; the rows' values are f64.
fn m27_a_timeline_fills_progress_from_the_start_and_draws_today_clear_of_its_lengths() {
    let e = engine();
    let rows = [
        ("Palette", 0.0, 3.0, Some(1.0)),
        ("New forms", 1.0, 6.0, Some(0.5)),
        ("File rows", 1.0, 5.0, Some(0.25)),
        ("Freeze", 3.0, 3.6, Some(0.0)),
        ("Release", 9.0, 10.0, None),
    ];
    // Today falls on the third row's length, just past its end.
    let v = timeline_of(&rows, &serde_json::json!({"today": 5.2}));
    let s = scene_of(&v).unwrap();
    // The MCP route's correction keeps today on a timeline, and its rule.
    let dashed = |s: &Scene| {
        s.items
            .iter()
            .filter(|i| matches!(i.shape, Shape::Dashed { .. }))
            .count()
    };
    assert_eq!(
        dashed(&mended_scene(&v).1.unwrap()),
        dashed(&s),
        "M27: mend keeps today"
    );
    let spans = timeline_spans(&s);
    let per = (spans[1].1 - spans[1].0) / 5.0;
    let at = |v: f64| spans[0].0 + per * v as f32;
    for (k, (name, _, _, p)) in rows.iter().enumerate() {
        let done: Vec<&Item> = s
            .marks()
            .filter(|m| m.datum.is_some_and(|d| d == k))
            .collect();
        let track: Vec<&Item> = s
            .part(Part::Guide)
            .filter(|m| m.datum.is_some_and(|d| d == k))
            .collect();
        let (x0, x1) = spans[k];
        let share = p.unwrap_or(0.0);
        if p.is_none() {
            assert!(
                done.is_empty(),
                "M27: {name}, sent no progress beside rows that are, has no fill in the mark colour"
            );
        }
        let filled: f32 = done.iter().map(|m| rect(m).width()).sum();
        assert!(
            (filled - (x1 - x0) * share as f32).abs() < 0.01,
            "M27: {name} fills {share} of its bar"
        );
        assert!(
            done.iter()
                .all(|m| (rect(m).left - x0).abs() < 0.01 && m.emphasis == Emphasis::Accent),
            "M27, K3: {name} fills from its start in the accent, as nothing is named"
        );
        assert_eq!(
            track.len(),
            usize::from(share < 1.0),
            "M27: {name} has a track for what is left"
        );
        assert!(
            track
                .iter()
                .all(|t| t.emphasis == Emphasis::Track && (rect(t).right - x1).abs() < 0.01),
            "M27: {name}'s track runs to its end"
        );
    }
    let rules: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| matches!(i.shape, Shape::Dashed { .. }))
        .collect();
    assert!(!rules.is_empty(), "M27: today draws a dashed rule");
    let tx = at(5.2);
    for r in &rules {
        let Shape::Dashed { points, .. } = &r.shape else {
            unreachable!()
        };
        assert!(
            points.iter().all(|p| (p.0 - tx).abs() < 0.01),
            "M27: the rule stands at today's place on the axis"
        );
        for v in s.part(Part::Value) {
            let b = text_box(&e, v);
            let (y0, y1) = (points[0].1.min(points[1].1), points[0].1.max(points[1].1));
            assert!(
                !(b.left <= tx && tx <= b.right && y0 < b.bottom && b.top < y1),
                "M27: the rule crosses the length {:?}",
                v.text()
            );
        }
    }
    assert!(
        rules.len() > 1,
        "M27: the rule breaks round the length it meets"
    );
    let name: Vec<&Item> = s
        .part(Part::AxisLabel)
        .filter(|i| i.text() == Some("today"))
        .collect();
    assert_eq!(name.len(), 1, "M27: the rule is named today");
    let b = text_box(&e, name[0]);
    let first = s.marks().map(|m| rect(m).top).fold(f32::INFINITY, f32::min);
    assert!(
        b.bottom <= first && (b.center_x() - tx).abs() < 0.01,
        "M27: today is named over the rows, at the rule"
    );
}

/// M27: every row a timeline draws answers hover with its own values, a
/// row with nothing done (progress 0, or none beside rows that have some)
/// as much as one in the mark colour, so its values reach the hover and
/// the values the model reads.
#[test]
fn every_timeline_row_answers_hover_even_with_nothing_done() {
    let rows = [
        ("Palette", 0.0, 3.0, Some(1.0)),
        ("New forms", 1.0, 6.0, Some(0.5)),
        ("Freeze", 6.0, 8.0, Some(0.0)),
        ("Release", 9.0, 10.0, None),
    ];
    let s = scene_of(&timeline_of(&rows, &serde_json::json!({}))).unwrap();
    let spans = timeline_spans(&s);
    assert_eq!(spans.len(), rows.len(), "M27: one bar per row");
    let hits = hit_map(&s, 1.0);
    for (k, (name, ..)) in rows.iter().enumerate() {
        let (x0, x1) = spans[k];
        let cy = s
            .items
            .iter()
            .find(|i| i.part == Part::Guide && i.datum == Some(k))
            .or_else(|| s.marks().find(|m| m.datum == Some(k)))
            .map(|i| rect(i).center_y())
            .unwrap();
        #[allow(clippy::cast_possible_truncation)] // Test coordinates.
        let (x, y) = (f32::midpoint(x0, x1) as i32, cy as i32);
        let Some(hit) = hit_at(&hits, x, y) else {
            panic!("M27: {name} answers hover");
        };
        assert_eq!(hit.row, Some(k), "M27: the hover over {name} is its own");
        assert!(
            hit.tip.starts_with(&format!("task: {name}\n")),
            "M27: {name}'s hover names it: {:?}",
            hit.tip
        );
    }
}

/// A timeline refuses rows it cannot draw right, each in one line naming
/// the fix, and every other form refuses `today`.
#[test]
fn a_timeline_refuses_rows_it_cannot_draw_and_other_forms_refuse_today() {
    let refusal = |v: serde_json::Value| scene_of(&v).unwrap_err().to_string();
    let none = serde_json::json!({});
    let err = refusal(timeline_of(
        &[("a", 0.0, 2.0, None), ("b", 5.0, 3.0, None)],
        &none,
    ));
    assert_eq!(
        err,
        "data.rows[1]: end is before start; send the earlier value in start and the later in end"
    );
    let err = refusal(timeline_of(
        &[("a", 0.0, 2.0, None), ("a", 3.0, 4.0, None)],
        &none,
    ));
    assert_eq!(
        err,
        "data.rows[1]: repeats the name of an earlier row; send one row per name"
    );
    let err = refusal(timeline_of(&[("a", 0.0, 2.0, Some(40.0))], &none));
    assert_eq!(
        err,
        "data.rows[0]: progress is outside 0 to 1; send progress as the share done, from 0 to 1, \
         such as 0.4 for 40%"
    );
    let mut v = timeline_of(&[("a", 0.0, 2.0, None), ("b", 1.0, 3.0, None)], &none);
    v["data"]["rows"][0]["to"] = serde_json::Value::Null;
    v["data"]["rows"][1]["from"] = serde_json::Value::Null;
    assert_eq!(
        refusal(v),
        "data.rows: no row holds both a start and an end; fill both columns in at least one row"
    );
    let mut v = fixture("column");
    v["today"] = 3.into();
    assert_eq!(
        refusal(v.clone()),
        "today: form column draws no today rule; drop today, or use timeline"
    );
    // The MCP route leaves it out with a note instead.
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.today, None);
    assert!(
        intent
            .notes
            .contains(&"Form column draws no today rule, so Tiles left today out.".into())
    );
    // Starts and ends are all numbers or all ISO dates, and today with them.
    let mut v = timeline_of(&[("a", 0.0, 2.0, None)], &none);
    v["data"]["rows"][0]["to"] = "2026-12-24".into();
    assert_eq!(
        refusal(v),
        "data.rows[0]: mixes numbers and dates; send every start and end, and today, as \
         numbers, or every one as an ISO date such as 2026-12-22"
    );
    let mut v = timeline_of(&[("a", 0.0, 2.0, None)], &none);
    v["data"]["rows"][0]["from"] = "soon".into();
    assert_eq!(
        refusal(v),
        "data.rows[0]: start is neither a number nor an ISO date; send start and end as \
         numbers, or as ISO dates such as 2026-12-22"
    );
    let mut dated = fixture("timeline-today");
    dated["today"] = 3.into();
    assert_eq!(
        refusal(dated.clone()),
        "today: mixes numbers and dates; send every start and end, and today, as numbers, or \
         every one as an ISO date such as 2026-12-22"
    );
    dated["today"] = "Christmas".into();
    assert_eq!(
        refusal(dated),
        "today: is not an ISO date; send today as start and end are sent, a number or an ISO \
         date such as 2026-12-22, or drop today"
    );
    // A start or end sent as text that spells a number reads as that
    // number, as today's does.
    let numbers = timeline_of(&[("a", 0.0, 62.0, None), ("b", 62.0, 214.0, None)], &none);
    let mut spelt = numbers.clone();
    spelt["data"]["rows"][0]["to"] = "62".into();
    spelt["data"]["rows"][1]["from"] = " 62 ".into();
    assert_eq!(
        timeline_spans(&scene_of(&spelt).unwrap()),
        timeline_spans(&scene_of(&numbers).unwrap()),
        "a start or end spelt as text draws as its number"
    );
    // A row with a gap is left out, as on every form, and the rest draw.
    let mut v = timeline_of(&[("a", 0.0, 2.0, None), ("b", 1.0, 3.0, None)], &none);
    v["data"]["rows"][1]["from"] = serde_json::Value::Null;
    let s = scene_of(&v).unwrap();
    assert_eq!(
        timeline_spans(&s).len(),
        1,
        "a row missing its start is a gap"
    );
}

/// A start or end spelt as text that reads as a number is held to the
/// bound a number cell is (ADR-003: no silent wrong chart).
#[test]
fn a_timeline_holds_a_number_spelt_as_text_to_the_bound_of_a_number() {
    let refusal = |v: serde_json::Value| scene_of(&v).unwrap_err().to_string();
    let large = "data.rows[0].from: from holds a number larger than 1e15 in row 0; chart the \
                 values in a larger unit, such as millions";
    let numbers = timeline_of(&[("a", 0.0, 62.0, None)], &serde_json::json!({}));
    let mut sent = numbers.clone();
    sent["data"]["rows"][0]["from"] = 1e16.into();
    assert_eq!(refusal(sent), large, "a number cell past 1e15 is refused");
    let mut spelt = numbers.clone();
    spelt["data"]["rows"][0]["from"] = "1e16".into();
    assert_eq!(refusal(spelt), large, "so is the same number spelt as text");
    let mut wide = numbers;
    wide["data"]["rows"][0]["from"] = "-1e308".into();
    wide["data"]["rows"][0]["to"] = "1e308".into();
    assert!(scene_of(&wide).is_err(), "no card with an infinite length");
}

/// M27: a timeline places each ISO time at its instant, its `Z` or offset
/// applied, so a run across a change of summer time and rows from two
/// zones read their real lengths and order.
#[test]
fn m27_a_timeline_places_each_time_at_its_instant_whatever_its_offset() {
    let dated = |rows: &[(&str, &str, &str)]| {
        let rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|(n, a, b)| serde_json::json!({"task": n, "from": a, "to": b}))
            .collect();
        serde_json::json!({
            "v": 1, "form": "timeline", "title": "The nightly run took four hours",
            "claim": {"kind": "compare", "tone": "neutral"},
            "fields": {"x": "task", "start": "from", "end": "to"},
            "data": {"rows": rows}
        })
    };
    // Europe moves to summer time at 02:00 CET on 29 March 2026: 22:00 CET
    // to 03:00 CEST is 21:00 to 01:00 UTC, four hours.
    let s = scene_of(&dated(&[(
        "Nightly",
        "2026-03-28T22:00:00+01:00",
        "2026-03-29T03:00:00+02:00",
    )]))
    .unwrap();
    assert_eq!(
        texts(&s, Part::Value),
        ["4h 00m"],
        "M27: a run across the change to summer time is four hours"
    );
    // 12:00 to 14:00 at +02:00 is 10:00 to 12:00 UTC, the London row's two
    // hours; the last row starts an hour after both end.
    let s = scene_of(&dated(&[
        ("London", "2026-12-22T10:00:00Z", "2026-12-22T12:00:00Z"),
        (
            "Athens",
            "2026-12-22T12:00:00+02:00",
            "2026-12-22T14:00:00+02:00",
        ),
        ("Later", "2026-12-22T13:00:00Z", "2026-12-22T14:00:00Z"),
    ]))
    .unwrap();
    let spans = timeline_spans(&s);
    let hour = (spans[0].1 - spans[0].0) / 2.0;
    let at = |h: f32| spans[0].0 + hour * h;
    for (k, (from, to)) in [(0.0, 2.0), (0.0, 2.0), (3.0, 4.0)].into_iter().enumerate() {
        assert!(
            (spans[k].0 - at(from)).abs() < 0.01 && (spans[k].1 - at(to)).abs() < 0.01,
            "M27: row {k} runs from {from} to {to} hours past 10:00 UTC: {spans:?}"
        );
    }
    assert_eq!(
        texts(&s, Part::Value),
        ["2h 00m", "2h 00m", "1h 00m"],
        "M27: each length is its real length"
    );
}

/// M27: a timeline of ISO dates runs on a time axis from its first start to
/// its last end, ticked at round dates, writes each length in days, and
/// puts today at its date.
#[test]
#[allow(clippy::many_single_char_names)] // Engine, intent and scene, as the rule tests name them.
fn m27_a_timeline_of_dates_reads_on_a_time_axis_in_days() {
    let e = engine();
    let v = fixture("timeline-today");
    let s = scene_of(&v).unwrap();
    let (mended, ms) = mended_scene(&v);
    let ms = ms.unwrap();
    assert!(
        mended.notes.is_empty(),
        "M27: mend leaves a dated timeline as sent: {:?}",
        mended.notes
    );
    assert_eq!(
        timeline_spans(&ms),
        timeline_spans(&s),
        "M27: the mended card draws the same bars"
    );
    let rows = v["data"]["rows"].as_array().unwrap();
    let spans = timeline_spans(&s);
    assert_eq!(spans.len(), rows.len(), "M27: one bar per row");
    // 22 Dec to 1 Jan is ten days; the first bar starts the axis.
    let per = (spans[0].1 - spans[0].0) / 3.0;
    let day = |d: f32| spans[0].0 + per * d;
    assert!(
        (spans[5].1 - day(10.0)).abs() < 0.01,
        "M27: the release ends ten days after the first start"
    );
    assert_eq!(
        texts(&s, Part::Value),
        ["3 days", "5 days", "4 days", "5 days", "2 days", "1 day"],
        "M27: lengths on a date axis are written in days"
    );
    let ticks: Vec<&Item> = s
        .part(Part::AxisLabel)
        .filter(|i| {
            i.text()
                .is_some_and(|t| t.ends_with(" 26") || t.ends_with(" 27"))
        })
        .collect();
    assert!(ticks.len() >= 3, "M27: the axis names round dates");
    for t in &ticks {
        let text = t.text().unwrap();
        let d: f32 = text.split(' ').next().unwrap().parse().unwrap();
        let from = if text.contains("Jan") {
            d + 9.0
        } else {
            d - 22.0
        };
        let b = text_box(&e, t);
        assert!(
            (b.center_x() - day(from)).abs() < 1.0,
            "M27: {text} stands under its date"
        );
    }
    let rule = s
        .items
        .iter()
        .find_map(|i| match &i.shape {
            Shape::Dashed { points, .. } => Some(points[0].0),
            _ => None,
        })
        .expect("M27: today draws a rule");
    assert!(
        (rule - day(3.0)).abs() < 0.01,
        "M27: today stands at 25 Dec"
    );
}

/// A column card beside charts that show something else gains an axis
/// (`Align::own`) but keeps the room its values take: with every column
/// still carrying its value, the tallest value stands as far under the
/// heading as on the same card without the axis.
#[test]
fn an_own_axis_column_card_keeps_room_for_its_values() {
    let intent = tiles_intent::parse(&{
        let mut v = fixture("column");
        v.as_object_mut().unwrap().remove("highlight");
        v["title"] = "The finding names no mark".into();
        v.to_string()
    })
    .unwrap();
    let e = engine();
    let gap = |own: bool| {
        let align = tiles_engine::Align {
            own,
            ..tiles_engine::Align::default()
        };
        let s = e
            .scene_aligned(&intent, &Options::default(), align)
            .unwrap();
        let heading = s
            .items
            .iter()
            .filter(|i| matches!(i.part, Part::Title | Part::Subtitle))
            .map(|i| i.bounds().bottom)
            .fold(f32::MIN, f32::max);
        let values: Vec<&Item> = s.part(Part::Value).collect();
        assert_eq!(values.len(), 6, "own {own}: every column carries its value");
        let tallest = values
            .iter()
            .map(|i| i.bounds().top)
            .fold(f32::MAX, f32::min);
        tallest - heading
    };
    assert_eq!(gap(true), gap(false));
}

/// A filled band's two edges, each left to right: the outline runs along
/// its upper edge, then back along its lower edge.
#[allow(clippy::type_complexity)] // Two edges of points.
fn band_edges(item: &Item) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let Shape::Path { ops } = &item.shape else {
        panic!("not a band: {:?}", item.shape)
    };
    let pts: Vec<(f32, f32)> = ops
        .iter()
        .filter_map(|op| match op {
            PathOp::Move(x, y) | PathOp::Line(x, y) => Some((*x, *y)),
            _ => None,
        })
        .collect();
    let (upper, lower) = pts.split_at(pts.len() / 2);
    (upper.to_vec(), lower.iter().rev().copied().collect())
}

/// A fixture's named marks survive the MCP route's mend, which leaves out a
/// highlight its title does not name: mended, the default theme's scene
/// marks the same items with the same emphasis as the scene drawn without
/// mend, and marks at least one.
fn assert_mend_keeps_named(form: &str, v: &serde_json::Value) {
    let named = |s: &Scene| -> Vec<String> {
        s.marks()
            .filter(|m| m.highlighted)
            .map(|m| format!("{:?} {:?}", m.bounds(), m.emphasis))
            .collect()
    };
    let e = engine();
    let mut intent =
        tiles_intent::parse(&v.to_string()).unwrap_or_else(|err| panic!("{form}: {err}"));
    let sent = intent.highlight.clone();
    e.mend(&mut intent);
    assert_eq!(
        intent.highlight, sent,
        "{form}: the title names every highlight: {:?}",
        intent.notes
    );
    let mended = e
        .scene(&intent, &Options::default())
        .unwrap_or_else(|err| panic!("{form}: {err}"));
    let drawn = scene_of(v).unwrap_or_else(|err| panic!("{form}: {err}"));
    assert!(
        !named(&mended).is_empty(),
        "{form}: mended, the card still names a mark"
    );
    assert_eq!(
        named(&mended),
        named(&drawn),
        "{form}: mend keeps the named marks"
    );
}

/// A band line's outer band, inner band (when drawn), line, and stretches
/// past its target, in that order.
#[allow(clippy::type_complexity)] // Four kinds of mark.
fn band_line_marks(s: &Scene) -> (&Item, Option<&Item>, &Item, Vec<&Item>) {
    let bands: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Path { .. }) && !m.highlighted)
        .collect();
    let past = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Path { .. }) && m.highlighted)
        .collect();
    let line = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Line { .. }))
        .expect("a band line draws its line");
    (bands[0], bands.get(1).copied(), line, past)
}

fn polyline(item: &Item) -> Vec<(f32, f32)> {
    match &item.shape {
        Shape::Line { points, .. } => points.clone(),
        other => panic!("not a line: {other:?}"),
    }
}

/// M16, M4 (ADR-165): the 96-window band line nests its inner band inside
/// its outer band and its line inside the inner band at every window, the
/// line firm in the accent over both bands in the accent at low strength,
/// one hover target per window naming it, and the line and bands named at
/// their right ends.
#[test]
fn m16_m4_a_band_line_nests_its_inner_band_and_line_inside_its_outer_band() {
    let v = fixture("band-line");
    assert_eq!(v["data"]["rows"].as_array().unwrap().len(), 96);
    let s = scene("band-line");
    assert_mend_keeps_named("band-line", &v);
    let (outer, inner, line, _) = band_line_marks(&s);
    let inner = inner.expect("the fixture sends an inner band");
    let (ou, ol) = band_edges(outer);
    let (iu, il) = band_edges(inner);
    let pts = polyline(line);
    assert_eq!((ou.len(), iu.len(), pts.len()), (96, 96, 96));
    for i in 0..96 {
        assert!(
            (ou[i].0 - iu[i].0).abs() < 0.01 && (ou[i].0 - pts[i].0).abs() < 0.01,
            "M16: window {i} sits at one x"
        );
        // Up the card is a smaller y.
        assert!(
            ou[i].1 <= iu[i].1 + 0.01,
            "M16: window {i}'s inner top is in the outer band"
        );
        assert!(
            il[i].1 <= ol[i].1 + 0.01,
            "M16: window {i}'s inner foot is in the outer band"
        );
        assert!(
            iu[i].1 <= pts[i].1 + 0.01 && pts[i].1 <= il[i].1 + 0.01,
            "M16: window {i}'s line is in the inner band"
        );
    }
    let p = engine().tokens().palette(s.theme).clone();
    assert_eq!(
        (line.emphasis, line.color),
        (Emphasis::Accent, p.accent),
        "M4: the line is the accent"
    );
    for band in [outer, inner] {
        assert_eq!(band.emphasis, Emphasis::Accent);
        assert_eq!(
            Rgba {
                a: 255,
                ..band.color
            },
            Rgba { a: 255, ..p.accent }
        );
    }
    assert!(
        outer.color.a < inner.color.a && inner.color.a < 255,
        "M4: the bands are the accent at low strength, the inner one darker"
    );
    let rows = v["data"]["rows"].as_array().unwrap();
    let hits = hit_map(&s, 2.0);
    for (r, row) in rows.iter().enumerate() {
        let window = row["window"].as_str().unwrap();
        let hit = hits
            .iter()
            .find(|h| h.row == Some(r))
            .unwrap_or_else(|| panic!("window {window} has a hover target"));
        assert!(
            hit.tip.starts_with(window) && hit.tip.contains("p50: "),
            "{:?}",
            hit.tip
        );
    }
    let names = texts(&s, Part::Legend);
    for want in ["p5–p95", "p25–p75", "p50"] {
        assert!(names.iter().any(|n| n == want), "{want} in {names:?}");
    }
    assert!(names.iter().any(|n| n.starts_with("SLO 300")), "{names:?}");
}

/// K2 (ADR-165): the stretch of the outer band past the target is red, and
/// its peak written in red over it, only when the claim is bad; it stays
/// between the target's rule and the outer band's top; a claim that is not
/// bad marks it in the accent, and a target nothing passes marks nothing.
#[test]
fn k2_a_band_lines_stretch_past_its_target_is_red_only_for_a_bad_claim() {
    let e = engine();
    let s = scene("band-line");
    assert_mend_keeps_named("band-line", &fixture("band-line"));
    let (outer, _, _, past) = band_line_marks(&s);
    assert_eq!(past.len(), 1, "one stretch passes the SLO");
    let stretch = past[0];
    assert_eq!(stretch.emphasis, Emphasis::Bad, "K2: red for a bad claim");
    let rule = s
        .part(Part::Guide)
        .find_map(|i| match &i.shape {
            Shape::Dashed { points, .. } => Some(points[0].1),
            _ => None,
        })
        .expect("the target draws a dashed rule");
    let (top, foot) = band_edges(stretch);
    let (ou, _) = band_edges(outer);
    let highest = ou.iter().map(|p| p.1).fold(f32::MAX, f32::min);
    for &(_, y) in top.iter().chain(&foot) {
        assert!(
            y <= rule + 0.01 && y >= highest - 0.01,
            "the stretch lies past the rule: {y}"
        );
    }
    let red: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| i.emphasis == Emphasis::Bad)
        .collect();
    assert_eq!(
        red.len(),
        2,
        "K2: red marks the stretch and its peak only: {red:?}"
    );
    let peak = red
        .iter()
        .find(|i| i.part == Part::Value)
        .expect("the peak is written");
    assert_eq!(peak.text(), Some("548 ms"));
    assert!(
        text_box(&e, peak).bottom <= highest + 0.5,
        "the peak sits over the band"
    );

    let mut v = fixture("band-line");
    v["claim"]["tone"] = "neutral".into();
    let s = scene_of(&v).unwrap();
    let (_, _, _, past) = band_line_marks(&s);
    assert_eq!(past.len(), 1);
    assert_eq!(
        past[0].emphasis,
        Emphasis::Accent,
        "K2: no red without a bad claim"
    );
    assert!(s.items.iter().all(|i| i.emphasis != Emphasis::Bad));

    v["claim"]["tone"] = "bad".into();
    v["target"]["value"] = 600.into();
    let s = scene_of(&v).unwrap();
    assert!(
        band_line_marks(&s).3.is_empty(),
        "nothing passes a target of 600"
    );
    assert!(s.items.iter().all(|i| i.emphasis != Emphasis::Bad));
    v.as_object_mut().unwrap().remove("target");
    let s = scene_of(&v).unwrap();
    assert!(s.part(Part::Guide).next().is_none(), "no target, no rule");
}

/// The `p` quantile as box-plot computes it: interpolated between ranks.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)] // A few ranks.
fn quantile_of(sorted: &[f64], p: f64) -> f64 {
    let at = p * (sorted.len() - 1) as f64;
    let i = (at.floor() as usize).min(sorted.len() - 2);
    sorted[i] + (sorted[i + 1] - sorted[i]) * (at - i as f64)
}

/// M16 (ADR-165): sent one row per value, a band line draws each period's
/// median, middle half and 5th to 95th percentile as box-plot computes
/// quartiles, the same as the percentiles sent in lo, hi and the inner
/// pair, and names them p50, p25–p75 and p5–p95.
#[test]
#[allow(clippy::cast_precision_loss)] // Twenty values.
fn m16_a_band_line_computes_its_percentiles_from_one_row_per_value() {
    let windows = ["09:00", "09:15", "09:30"];
    let mut raw = Vec::new();
    let mut sent = Vec::new();
    for (w, label) in windows.iter().enumerate() {
        let mut values: Vec<f64> = (0..20)
            .map(|k| f64::from(k * k) + 40.0 * w as f64)
            .collect();
        for v in &values {
            raw.push(serde_json::json!({"window": label, "ms": v}));
        }
        values.sort_by(f64::total_cmp);
        let q = |p| quantile_of(&values, p);
        sent.push(
            serde_json::json!({"window": label, "p5": q(0.05), "p25": q(0.25),
            "p50": q(0.5), "p75": q(0.75), "p95": q(0.95)}),
        );
    }
    let computed = scene_of(&intent(
        "band-line",
        &serde_json::json!({"x": "window", "y": "ms"}),
        &raw,
    ))
    .unwrap();
    let given = scene_of(&intent(
        "band-line",
        &serde_json::json!({"x": "window", "y": "p50", "lo": "p5", "hi": "p95", "inner_lo": "p25", "inner_hi": "p75"}),
        &sent,
    ))
    .unwrap();
    let (a, b) = (band_line_marks(&computed), band_line_marks(&given));
    let near = |p: &[(f32, f32)], q: &[(f32, f32)]| {
        p.len() == q.len()
            && p.iter()
                .zip(q)
                .all(|(p, q)| (p.0 - q.0).abs() < 0.01 && (p.1 - q.1).abs() < 0.01)
    };
    assert!(
        near(&polyline(a.2), &polyline(b.2)),
        "the line is each period's median"
    );
    for (x, y) in [(a.0, b.0), (a.1.unwrap(), b.1.unwrap())] {
        let ((xu, xl), (yu, yl)) = (band_edges(x), band_edges(y));
        assert!(
            near(&xu, &yu) && near(&xl, &yl),
            "the bands are the percentiles"
        );
    }
    let names = texts(&computed, Part::Legend);
    assert_eq!(names, ["p5–p95", "p50", "p25–p75"], "{names:?}");
    let hits = hit_map(&computed, 2.0);
    assert!(
        hits.iter().any(|h| h.tip.contains("20 values")),
        "the hover counts the values"
    );
}

/// A band line refuses what it cannot draw true, each with one line naming
/// the fix (ADR-165).
#[test]
fn m16_a_band_line_refuses_bounds_it_cannot_nest() {
    let row = |w: &str, v: [f64; 5]| serde_json::json!({"w": w, "p5": v[0], "p25": v[1], "p50": v[2], "p75": v[3], "p95": v[4]});
    let all = serde_json::json!({"x": "w", "y": "p50", "lo": "p5", "hi": "p95", "inner_lo": "p25", "inner_hi": "p75"});
    let good = [
        row("a", [1.0, 2.0, 3.0, 4.0, 5.0]),
        row("b", [1.0, 2.0, 3.0, 4.0, 5.0]),
    ];
    assert!(scene_of(&intent("band-line", &all, &good)).is_ok());
    let refused = |fields: &serde_json::Value, rows: &[serde_json::Value]| {
        scene_of(&intent("band-line", fields, rows))
            .unwrap_err()
            .to_string()
    };
    let swapped = [row("a", [1.0, 2.0, 4.5, 4.0, 5.0]), good[1].clone()];
    assert_eq!(
        refused(&all, &swapped),
        "data.rows[0]: y is above inner_hi; send each period's bounds in order, lo up to hi with y between, as the bands nest"
    );
    let twice = [good[0].clone(), good[0].clone()];
    assert!(
        refused(&all, &twice).starts_with("data.rows[1]: repeats the period of an earlier row")
    );
    let mut gap = good.clone();
    gap[1]["p95"] = serde_json::Value::Null;
    assert!(refused(&all, &gap).starts_with("data.rows[1]: has no number for hi"));
    let one = [good[0].clone()];
    assert_eq!(
        refused(&all, &one),
        "data.rows: band-line needs at least two periods in x; add rows for a second period, or use range-bands for one period"
    );
    let lone_lo = serde_json::json!({"x": "w", "y": "p50", "lo": "p5"});
    assert!(
        refused(&lone_lo, &good).starts_with("fields.lo: an outer band needs hi as well as lo"),
        "{}",
        refused(&lone_lo, &good)
    );
    let lone_inner =
        serde_json::json!({"x": "w", "y": "p50", "lo": "p5", "hi": "p95", "inner_lo": "p25"});
    assert!(
        refused(&lone_inner, &good).starts_with("fields.inner_lo: an inner band needs inner_hi")
    );
    let unbounded = serde_json::json!({"x": "w", "y": "p50", "inner_lo": "p25", "inner_hi": "p75"});
    assert!(refused(&unbounded, &good).starts_with("fields.inner_lo: needs lo and hi"));
}

/// The names at a band line's right ends, and a target's text beside its
/// rule, stay on one line each, on the card, right of the plot and clear of
/// each other at every width from the narrowest a card is drawn, for the
/// fixture, its worst case and a multi-line with a target (ADR-165).
#[test]
fn m16_end_labels_stay_clear_of_each_other_on_a_narrow_card() {
    let e = engine();
    let worst: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/intents/worst-case/band-line-worst.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_mend_keeps_named("band-line-worst", &worst);
    for (name, v) in [
        ("band-line", fixture("band-line")),
        ("band-line-worst", worst),
        ("multi-line-target", fixture("multi-line-target")),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [
            tiles_engine::MIN_WIDTH,
            320.0,
            384.0,
            448.0,
            512.0,
            640.0,
            800.0,
            1280.0,
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{name} at {width}: {err}"));
            let ends: Vec<skia_safe::Rect> =
                s.part(Part::Legend).map(|i| text_box(&e, i)).collect();
            assert!(ends.len() >= 3, "{name} at {width}: {} names", ends.len());
            for (i, a) in ends.iter().enumerate() {
                assert!(
                    a.left >= s.plot.right && a.right <= s.card.right - 0.5,
                    "{name} at {width}: a name at {a:?} leaves the room right of the plot {:?}",
                    s.plot
                );
                for b in &ends[i + 1..] {
                    assert!(!overlaps(a, b), "{name} at {width}: two names touch");
                }
            }
        }
    }
}

/// A long target text keeps the card usable at the narrowest width a card
/// is drawn, 280 px (ADR-165): a band line in dollars to the cent with a
/// `Budget ceiling` target, whose peak past it is written over the plot, a
/// multi-line and a five-column card with the same label each draw; the
/// target's text keeps its value whole and takes no more than the end
/// names' share of the card, 35% halved, or the value alone no more than
/// one bar name's 35%; the plot keeps over a third of the card's width;
/// the texts right of the plot stay there, on the card, clear of each other
/// and of every value; and every value stays on the card.
#[test]
fn m16_a_long_target_keeps_the_plot_usable_on_the_narrowest_card() {
    let e = engine();
    let mut band = fixture("band-line");
    let keys = ["p5", "p25", "p50", "p75", "p95"];
    let top = band["data"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| keys.iter().filter_map(|k| r[*k].as_f64()))
        .fold(0.0, f64::max);
    for r in band["data"]["rows"].as_array_mut().unwrap() {
        for k in keys {
            let n = r[k].as_f64().unwrap();
            r[k] = ((n * 987_654.32 / top * 100.0).round() / 100.0).into();
        }
    }
    band["unit"] = "usd".into();
    band["target"] = serde_json::json!({"value": 500_000, "label": "Budget ceiling"});
    let mut multi = fixture("multi-line-target");
    multi["target"] = serde_json::json!({"value": 300.25, "label": "Budget ceiling"});
    let mut column = fixture("column-target");
    column["data"]["rows"].as_array_mut().unwrap().truncate(5);
    // A rate on the chart takes one decimal (ADR-257).
    column["target"] = serde_json::json!({"value": 95.26, "label": "Budget ceiling"});
    for (name, v, value) in [
        ("band-line", band, "$500,000"),
        ("multi-line", multi, "300.25 ms"),
        ("column", column, "95.3%"),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let width = tiles_engine::MIN_WIDTH;
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap_or_else(|err| panic!("{name}: {err}"));
        let label = s
            .part(Part::Legend)
            .find(|i| i.text().is_some_and(|t| t.ends_with(value)))
            .unwrap_or_else(|| panic!("{name}: the target's text ends {value}"));
        let b = text_box(&e, label);
        let share = if label.text() == Some(value) {
            0.35
        } else {
            0.35 / 2.0
        };
        assert!(
            b.width() <= width * share + 0.5,
            "{name}: {:?} is {} px wide",
            label.text(),
            b.width()
        );
        assert!(
            s.plot.width() > s.card.width() / 3.0,
            "{name}: the plot is {} px wide",
            s.plot.width()
        );
        let names: Vec<skia_safe::Rect> = s.part(Part::Legend).map(|i| text_box(&e, i)).collect();
        let values: Vec<skia_safe::Rect> = s.part(Part::Value).map(|i| text_box(&e, i)).collect();
        for (i, a) in names.iter().enumerate() {
            assert!(
                a.left >= s.plot.right && a.right <= s.card.right + 0.5,
                "{name}: a name at {a:?} leaves the room right of the plot"
            );
            for b in names[i + 1..].iter().chain(&values) {
                assert!(!overlaps(a, b), "{name}: two texts touch at {a:?}, {b:?}");
            }
        }
        for a in &values {
            assert!(
                a.left >= s.card.left - 0.5 && a.right <= s.card.right + 0.5,
                "{name}: a value at {a:?} leaves the card"
            );
        }
    }
}

/// The top and bottom horizontal gridlines of a scene's y axis.
fn gridline_ends(s: &Scene) -> (f32, f32) {
    let ys: Vec<f32> = s
        .part(Part::Grid)
        .filter_map(|i| match &i.shape {
            Shape::Line { points, .. }
                if points.len() == 2 && (points[0].1 - points[1].1).abs() < 0.01 =>
            {
                Some(points[0].1)
            }
            _ => None,
        })
        .collect();
    let top = ys.iter().copied().fold(f32::INFINITY, f32::min);
    let bottom = ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        top.is_finite() && bottom.is_finite() && bottom > top,
        "a value axis draws a top and a bottom gridline: {ys:?}"
    );
    (top, bottom)
}

/// The points a mark item draws at.
fn mark_points(item: &Item) -> Vec<(f32, f32)> {
    match &item.shape {
        Shape::Line { points, .. } | Shape::Area { points, .. } => points.clone(),
        Shape::Path { ops } => ops
            .iter()
            .filter_map(|op| match op {
                PathOp::Move(x, y) | PathOp::Line(x, y) | PathOp::Cubic(_, _, (x, y)) => {
                    Some((*x, *y))
                }
                _ => None,
            })
            .collect(),
        Shape::Circle { cx, cy, .. } => vec![(*cx, *cy)],
        _ => Vec::new(),
    }
}

/// Every point of every mark lies between the top and bottom gridlines,
/// inclusive, with half a pixel of slack.
fn assert_marks_between_gridlines(label: &str, s: &Scene) {
    let (top, bottom) = gridline_ends(s);
    for item in s.part(Part::Mark) {
        for (x, y) in mark_points(item) {
            assert!(
                y >= top - 0.5 && y <= bottom + 0.5,
                "{label}: mark point ({x}, {y}) lies outside the gridlines {top} to {bottom}"
            );
        }
    }
}

/// A copy of `v` with the numeric cells in `columns` and any target value
/// scaled by `factor`, for decimal-valued cases.
fn scaled_values(mut v: serde_json::Value, columns: &[&str], factor: f64) -> serde_json::Value {
    if let Some(value) = v
        .get_mut("target")
        .and_then(|target| target.get_mut("value"))
        && let Some(n) = value.as_f64()
    {
        *value = (n * factor).into();
    }
    for row in v["data"]["rows"].as_array_mut().unwrap() {
        for key in columns {
            if let Some(n) = row[*key].as_f64() {
                row[*key] = (n * factor).into();
            }
        }
    }
    v
}

/// The band-line cases whose value axis must hold every mark: the fixture,
/// its worst cases, and the fixture without a target with values from 0 to
/// 87.
#[allow(clippy::cast_precision_loss)] // A few dozen rows.
fn band_line_value_cases() -> Vec<(&'static str, serde_json::Value)> {
    let mut rising = fixture("band-line");
    rising.as_object_mut().unwrap().remove("target");
    let rows = rising["data"]["rows"].as_array_mut().unwrap();
    let last = (rows.len() - 1) as f64;
    for (i, row) in rows.iter_mut().enumerate() {
        let t = i as f64 / last;
        row["p5"] = 0.0.into();
        row["p25"] = (87.0 * 0.25 * t).into();
        row["p50"] = (87.0 * 0.5 * t).into();
        row["p75"] = (87.0 * 0.75 * t).into();
        row["p95"] = (87.0 * t).into();
    }
    vec![
        ("band-line", fixture("band-line")),
        ("band-line-worst", worst_case("band-line-worst")),
        ("band-line-one-row", worst_case("band-line-one-row")),
        ("band-line-0-to-87", rising),
        (
            "band-line-decimals",
            scaled_values(
                fixture("band-line"),
                &["p5", "p25", "p50", "p75", "p95"],
                1e-7,
            ),
        ),
    ]
}

/// M16: a band line's value axis is rounded to the ticks it draws, so its
/// lowest and highest tick stand at or beyond its bands, and every mark at
/// every width from the narrowest card sits between its top and bottom
/// gridlines.
#[test]
fn m16_a_band_lines_marks_stay_between_its_top_and_bottom_gridlines() {
    let e = engine();
    for (name, v) in band_line_value_cases() {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in (280..=1280).step_by(8).map(|w: u16| f32::from(w)) {
            let opts = Options {
                width,
                ..Options::default()
            };
            let Ok(s) = e.scene(&intent, &opts) else {
                continue;
            };
            assert_marks_between_gridlines(&format!("{name} at {width} px"), &s);
        }
    }
}

/// M16: the same holds at every asked height from 120 px under the natural
/// height to 120 px over it, in 4 px steps.
#[test]
fn m16_a_band_lines_marks_stay_between_gridlines_at_asked_heights() {
    let e = engine();
    for (name, v) in band_line_value_cases() {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [360.0_f32, 640.0, 1024.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let Ok(natural) = e.scene(&intent, &opts) else {
                continue;
            };
            assert_marks_between_gridlines(&format!("{name} at {width} px"), &natural);
            for delta in (-120_i16..=120).step_by(4) {
                let h = natural.height + f32::from(delta);
                let align = tiles_engine::Align {
                    height: Some(h),
                    ..tiles_engine::Align::default()
                };
                if let Ok(s) = e.scene_aligned(&intent, &opts, align) {
                    assert_marks_between_gridlines(
                        &format!("{name} at {width} px, height {h} px"),
                        &s,
                    );
                }
            }
        }
    }
}

/// The target rule (ADR-165): a muted dashed rule at the target's value
/// across the plot, its label and value written in the measure's unit
/// right of the plot, broken around any value written over it, and the
/// scale stretched to hold it; a form with no such axis refuses target.
#[test]
fn m26_a_target_draws_a_dashed_rule_at_its_value_with_its_label() {
    let e = engine();
    for (form, text) in [
        ("column-target", "Target 95%"),
        ("multi-line-target", "SLO 300"),
        ("band-line", "SLO 300"),
    ] {
        assert_mend_keeps_named(form, &fixture(form));
        let s = scene(form);
        let p = e.tokens().palette(s.theme);
        let dashes: Vec<&Item> = s
            .part(Part::Guide)
            .filter(|i| matches!(i.shape, Shape::Dashed { .. }))
            .collect();
        assert!(!dashes.is_empty(), "{form}: a dashed rule");
        let ys: Vec<f32> = dashes
            .iter()
            .flat_map(|i| match &i.shape {
                Shape::Dashed { points, .. } => points.iter().map(|p| p.1).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(
            ys.iter().all(|y| (y - ys[0]).abs() < 0.01),
            "{form}: the rule is level"
        );
        assert!(
            ys[0] > s.plot.top - 0.5 && ys[0] < s.plot.bottom,
            "{form}: the rule is on the plot"
        );
        for d in &dashes {
            assert_eq!(
                (d.emphasis, d.color),
                (Emphasis::Muted, p.muted),
                "{form}: muted"
            );
            let b = d.bounds();
            assert!(
                b.left >= s.plot.left - 0.5 && b.right <= s.plot.right + 0.5,
                "{form}"
            );
            for v in s.part(Part::Value) {
                assert!(
                    !overlaps(&b, &text_box(&e, v)),
                    "{form}: the rule crosses {:?}",
                    v.text()
                );
            }
        }
        let label = s
            .part(Part::Legend)
            .find(|i| i.text().is_some_and(|t| t.starts_with(text)))
            .unwrap_or_else(|| panic!("{form}: {text} beside the rule"));
        let b = text_box(&e, label);
        assert!(
            b.left >= s.plot.right,
            "{form}: the label sits right of the plot"
        );
        assert!(
            b.top <= ys[0] + 12.0 && b.bottom >= ys[0] - 12.0,
            "{form}: the label sits at its rule"
        );
    }
    // The rule's value stays on the plot, above every column.
    let mut v = fixture("column-target");
    v["target"]["value"] = 140.into();
    let s = scene_of(&v).unwrap();
    let ty = s
        .part(Part::Guide)
        .find_map(|i| match &i.shape {
            Shape::Dashed { points, .. } => Some(points[0].1),
            _ => None,
        })
        .unwrap();
    assert!(ty >= s.plot.top - 0.5, "the scale holds the target");
    assert!(
        s.marks().all(|m| m.bounds().top > ty),
        "every column sits under 140"
    );
    // A bare number reads Target.
    v["target"] = 99.into();
    assert!(texts(&scene_of(&v).unwrap(), Part::Legend).contains(&"Target 99%".into()));
    // A form with no value axis up the side refuses it, or mends it out.
    let mut bar = fixture("bar");
    bar["target"] = 5.into();
    let e2 = scene_of(&bar).unwrap_err().to_string();
    assert!(
        e2.starts_with("target: form bar draws no target rule"),
        "{e2}"
    );
    let mut intent = tiles_intent::parse(&bar.to_string()).unwrap();
    engine().mend(&mut intent);
    assert!(intent.target.is_none());
    assert!(
        intent
            .notes
            .contains(&"Form bar draws no target rule, so Tiles left target out.".into())
    );
}

/// A form that refuses a target names, in its fix, every form that draws
/// one and no other, so a model told to use another form is told all of
/// them (ADR-165). Which forms draw one is found by sending each a target.
#[test]
fn m26_a_target_refusal_names_every_form_that_takes_one() {
    let e = engine();
    let mut takes = Vec::new();
    let mut fixes = Vec::new();
    for form in e.forms() {
        let mut v = fixture(&form.name);
        v["target"] = 1.into();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        match e.scene(&intent, &Options::default()) {
            Ok(_) => takes.push(form.name.clone()),
            Err(RenderError::Intent(err)) if err.problem.ends_with("draws no target rule") => {
                fixes.push((form.name.clone(), err.fix));
            }
            Err(err) => panic!("{}: {err}", form.name),
        }
    }
    assert!(!fixes.is_empty(), "some form refuses a target");
    for (form, fix) in fixes {
        let named = fix
            .strip_prefix("drop target, or use ")
            .unwrap_or_else(|| panic!("{form}: {fix}"));
        let mut named: Vec<String> = named
            .split(", ")
            .flat_map(|n| n.split(" or "))
            .map(str::to_owned)
            .collect();
        named.sort();
        let mut want = takes.clone();
        want.sort();
        assert_eq!(named, want, "{form}: {fix}");
    }
}

/// A form that refuses a step names, in its fix, every form that draws
/// lines to step and no other, so a model told to use another form is told
/// all of them (ADR-165). Which forms take one is found by sending each a
/// step.
#[test]
fn m26_a_step_refusal_names_every_form_that_takes_one() {
    let e = engine();
    let mut takes = Vec::new();
    let mut fixes = Vec::new();
    for form in e.forms() {
        let mut v = fixture(&form.name);
        v["step"] = true.into();
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        match e.scene(&intent, &Options::default()) {
            Ok(_) => takes.push(form.name.clone()),
            Err(RenderError::Intent(err)) if err.problem.ends_with("draws no line to step") => {
                fixes.push((form.name.clone(), err.fix));
            }
            Err(err) => panic!("{}: {err}", form.name),
        }
    }
    assert!(!fixes.is_empty(), "some form refuses a step");
    for (form, fix) in fixes {
        let named = fix
            .strip_prefix("drop step, or use ")
            .unwrap_or_else(|| panic!("{form}: {fix}"));
        let mut named: Vec<String> = named
            .split(", ")
            .flat_map(|n| n.split(" or "))
            .map(str::to_owned)
            .collect();
        named.sort();
        let mut want = takes.clone();
        want.sort();
        assert_eq!(named, want, "{form}: {fix}");
    }
}

/// The intent schema a model reads names, for target and for step, every
/// form that takes one and no other, so a model is not steered off a form
/// the engine would have drawn (ADR-165). Which forms take one is found by
/// sending each a target, then a step.
#[test]
fn m26_the_schema_names_every_form_that_takes_a_target_or_a_step() {
    let e = engine();
    let schema = tiles_intent::schema::intent_schema(&[]);
    let probes: [(&str, serde_json::Value, &str); 2] = [
        ("target", 1.into(), "draws no target rule"),
        ("step", true.into(), "draws no line to step"),
    ];
    for (field, value, refusal) in probes {
        let mut takes = Vec::new();
        for form in e.forms() {
            let mut v = fixture(&form.name);
            v[field] = value.clone();
            let intent = tiles_intent::parse(&v.to_string()).unwrap();
            match e.scene(&intent, &Options::default()) {
                Ok(_) => takes.push(form.name.clone()),
                Err(RenderError::Intent(err)) if err.problem.ends_with(refusal) => {}
                Err(err) => panic!("{field} on {}: {err}", form.name),
            }
        }
        takes.sort();
        let description = schema["properties"][field]["description"].as_str().unwrap();
        let (named, _) = description
            .strip_prefix("Optional, for ")
            .and_then(|d| d.split_once(':'))
            .unwrap_or_else(|| panic!("{field}: {description}"));
        let mut named: Vec<String> = named
            .split(", ")
            .flat_map(|n| n.split(" and "))
            .map(str::to_owned)
            .collect();
        named.sort();
        assert_eq!(named, takes, "{field}: {description}");
    }
}

/// A form that refuses a note, a log scale, a line unit, a today rule, a
/// closing total or quadrants names, in its fix, every form that takes it
/// and no other, so a model told to use another form is told all of them.
/// Which forms take each is found by sending each form's fixture with it: a
/// form takes it unless it is refused with that key's "draws no" problem.
#[test]
fn m26_every_form_list_in_a_refusal_names_every_form_that_takes_it() {
    let e = engine();
    let probes: [(&str, serde_json::Value, &str); 6] = [
        ("note", "After the launch".into(), "does not draw a note"),
        ("scale", "log".into(), "draws no log scale"),
        (
            "line_unit",
            "percent".into(),
            "draws no line on a scale of its own",
        ),
        ("today", 3.into(), "draws no today rule"),
        ("total", "W3".into(), "draws no closing total"),
        (
            "quadrants",
            serde_json::json!({ "x": 1, "y": 1 }),
            "draws no quadrants",
        ),
    ];
    for (field, value, refusal) in probes {
        let mut takes = Vec::new();
        let mut fixes = Vec::new();
        for form in e.forms() {
            let mut v = fixture(&form.name);
            v[field] = value.clone();
            // A note rides on a highlighted mark and is left out without
            // one, so a fixture with no highlight names its first x.
            if field == "note" && v.get("highlight").is_none() {
                let x = v["fields"]["x"].as_str().unwrap().to_owned();
                let first = match &v["data"]["rows"][0][x.as_str()] {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                v["highlight"] = serde_json::json!([first]);
            }
            let intent = tiles_intent::parse(&v.to_string())
                .unwrap_or_else(|err| panic!("{field} on {}: {err}", form.name));
            assert!(
                field != "note" || intent.note.is_some(),
                "the note on {} is kept to be probed",
                form.name
            );
            match e.scene(&intent, &Options::default()) {
                Err(RenderError::Intent(err))
                    if err.key == field && err.problem.ends_with(refusal) =>
                {
                    fixes.push((form.name.clone(), err.fix));
                }
                _ => takes.push(form.name.clone()),
            }
        }
        assert!(!takes.is_empty(), "some form takes {field}");
        assert!(!fixes.is_empty(), "some form refuses {field}");
        takes.sort();
        for (form, fix) in fixes {
            let (_, named) = fix
                .rsplit_once(", or use ")
                .unwrap_or_else(|| panic!("{field} on {form}: {fix}"));
            let mut named: Vec<String> = named
                .split(", ")
                .flat_map(|n| n.split(" or "))
                .map(str::to_owned)
                .collect();
            named.sort();
            assert_eq!(named, takes, "{field} on {form}: {fix}");
        }
    }
}

/// The intent schema a model reads names, for a log scale, a today rule, a
/// closing total and quadrants, every form that takes one and no other, so
/// a model is not steered off a form the engine would have drawn. Which
/// forms take each is found as the refusal test above finds them.
#[test]
fn m26_the_schema_names_every_form_that_takes_scale_today_total_or_quadrants() {
    let e = engine();
    let schema = tiles_intent::schema::intent_schema(&[]);
    let probes: [(&str, serde_json::Value, &str); 4] = [
        ("scale", "log".into(), "draws no log scale"),
        ("today", 3.into(), "draws no today rule"),
        ("total", "W3".into(), "draws no closing total"),
        (
            "quadrants",
            serde_json::json!({ "x": 1, "y": 1 }),
            "draws no quadrants",
        ),
    ];
    for (field, value, refusal) in probes {
        let mut takes = Vec::new();
        for form in e.forms() {
            let mut v = fixture(&form.name);
            v[field] = value.clone();
            let intent = tiles_intent::parse(&v.to_string()).unwrap();
            match e.scene(&intent, &Options::default()) {
                Err(RenderError::Intent(err))
                    if err.key == field && err.problem.ends_with(refusal) => {}
                _ => takes.push(form.name.clone()),
            }
        }
        takes.sort();
        let description = schema["properties"][field]["description"].as_str().unwrap();
        // "Optional, for line, multi-line and scatter: ..." or
        // "Waterfall and table only. ..." / "Timeline only: ...".
        let named = description
            .strip_prefix("Optional, for ")
            .and_then(|d| d.split_once(':'))
            .or_else(|| description.split_once(" only"))
            .map_or_else(
                || panic!("{field}: {description}"),
                |(named, _)| named.to_lowercase(),
            );
        let mut named: Vec<String> = named
            .split(", ")
            .flat_map(|n| n.split(" and "))
            .map(str::to_owned)
            .collect();
        named.sort();
        assert_eq!(named, takes, "{field}: {description}");
    }
}

/// The target is a value the person typed, so its text keeps the decimals
/// it was sent with, not the precision of the values on the card: a band
/// line computed from one row per request, whose percentiles fall between
/// whole milliseconds, writes `SLO 300 ms` as the plan's mockup does, and a
/// target of 300.5 keeps its one decimal (ADR-165).
#[test]
fn m26_a_target_keeps_the_decimals_it_was_sent_with() {
    let mut rows = Vec::new();
    for (w, label) in ["10:00", "10:15", "10:30", "10:45"].iter().enumerate() {
        for k in 0..20 {
            rows.push(serde_json::json!({"window": label, "latency": 250 + 5 * k + 50 * w}));
        }
    }
    let mut v = intent(
        "band-line",
        &serde_json::json!({"x": "window", "y": "latency"}),
        &rows,
    );
    v["unit"] = "ms".into();
    v["target"] = serde_json::json!({"value": 300, "label": "SLO"});
    let s = scene_of(&v).unwrap();
    // The computed percentiles do hold fractions: the 95th of a window is
    // 250 + 5 × 18.05 = 340.25.
    assert!(
        hit_map(&s, 2.0).iter().any(|h| h.tip.contains(".25")),
        "the percentiles hold fractions"
    );
    let names = texts(&s, Part::Legend);
    assert!(names.contains(&"SLO 300 ms".into()), "{names:?}");
    v["target"]["value"] = 300.5.into();
    let names = texts(&scene_of(&v).unwrap(), Part::Legend);
    assert!(names.contains(&"SLO 300.5 ms".into()), "{names:?}");
}

/// A target with no label whose value is too long for the whole 35% share
/// keeps a number at 280 px (ADR-165): the word `Target` gives way first,
/// and the value is written in the headline's compact figures, so the text
/// is never the word cut short with no number. On a line in ms, a
/// multi-line and a band line whose values stay under a second, so the
/// target keeps the ms step, and an area-labelled card in dollars, the
/// text holds a figure and no ellipsis and keeps within 35% of the card.
#[test]
fn m26_a_long_unlabelled_target_keeps_its_number_on_the_narrowest_card() {
    let e = engine();
    let mut line = fixture("line");
    line["unit"] = "ms".into();
    let mut area = fixture("area-labelled");
    area["unit"] = "usd".into();
    let cards = [
        ("line", line, 987_654_321.75),
        ("multi-line", fixture("multi-line-target"), 987_654_321.75),
        ("area-labelled", area, 98_765_432_109.75),
        ("band-line", fixture("band-line"), 987_654_321.75),
    ];
    let width = tiles_engine::MIN_WIDTH;
    let draw = |v: &serde_json::Value| {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        e.scene(
            &intent,
            &Options {
                width,
                ..Options::default()
            },
        )
    };
    for (name, mut v, value) in cards {
        v.as_object_mut().unwrap().remove("target");
        let plain = draw(&v).unwrap_or_else(|err| panic!("{name}: {err}"));
        let names = texts(&plain, Part::Legend);
        v["target"] = value.into();
        let s = draw(&v).unwrap_or_else(|err| panic!("{name}: {err}"));
        // The target's text is the one text the target adds.
        let added: Vec<&Item> = s
            .part(Part::Legend)
            .filter(|i| i.text().is_some_and(|t| !names.iter().any(|n| n == t)))
            .collect();
        assert_eq!(added.len(), 1, "{name}: one target text");
        let target = added[0];
        let text = target.text().unwrap();
        assert!(
            text.chars().any(|c| c.is_ascii_digit()),
            "{name}: the target's text {text:?} keeps no number"
        );
        assert!(!text.contains('…'), "{name}: {text:?} is cut");
        let b = text_box(&e, target);
        assert!(
            b.width() <= width * 0.35 + 0.5,
            "{name}: {text:?} is {} px wide",
            b.width()
        );
    }
}

/// The scale reaches a target above every value (ADR-165): on a line, a
/// multi-line, a band line sent its bounds and one that computes them from
/// one row per request, a target ten times the largest value draws its
/// dashed rule on the plot, not above it, and every line or band stays on
/// the plot under it.
#[test]
fn m26_the_scale_reaches_a_target_above_every_value() {
    let mut rows = Vec::new();
    for (w, label) in ["10:00", "10:15", "10:30", "10:45"].iter().enumerate() {
        for k in 0..20 {
            rows.push(serde_json::json!({"window": label, "latency": 250 + 5 * k + 50 * w}));
        }
    }
    let mut computed = intent(
        "band-line",
        &serde_json::json!({"x": "window", "y": "latency"}),
        &rows,
    );
    computed["unit"] = "ms".into();
    let mut cards = vec![
        ("line", fixture("line"), 15_000),
        ("multi-line-target", fixture("multi-line-target"), 5_000),
        ("band-line", fixture("band-line"), 5_000),
        ("band-line computed", computed, 5_000),
    ];
    for (name, v, value) in &mut cards {
        v["target"] = serde_json::json!({"value": *value, "label": "Goal"});
        let s = scene_of(v).unwrap_or_else(|e| panic!("{name}: {e}"));
        let ys: Vec<f32> = s
            .part(Part::Guide)
            .flat_map(|i| match &i.shape {
                Shape::Dashed { points, .. } => points.iter().map(|p| p.1).collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(!ys.is_empty(), "{name}: a dashed rule");
        let ty = ys[0];
        assert!(
            ty >= s.plot.top - 0.5 && ty <= s.plot.bottom + 0.5,
            "{name}: the rule at y {ty} is on the plot {:?}",
            s.plot
        );
        for m in s.marks() {
            let b = m.bounds();
            assert!(
                b.top >= ty - 0.5 && b.bottom <= s.plot.bottom + 0.5,
                "{name}: a mark at {b:?} leaves the plot under the rule at {ty}"
            );
        }
    }
}

/// A rule at zero or below has no place on a log scale (ADR-165): a line
/// or multi-line on a log scale refuses a target of 0 or -5 on key target,
/// whether the target is a bare number or has a label, and draws one of 5.
#[test]
fn m26_a_log_scale_refuses_a_target_at_zero_or_below() {
    for form in ["line", "multi-line-target"] {
        let mut v = fixture(form);
        v["scale"] = "log".into();
        for target in [
            serde_json::json!(0),
            serde_json::json!(-5),
            serde_json::json!({"value": 0, "label": "Floor"}),
        ] {
            v["target"] = target.clone();
            let e = scene_of(&v).unwrap_err().to_string();
            assert!(
                e.starts_with("target: ")
                    && e.contains("is not above zero, which a log scale needs"),
                "{form} with target {target}: {e}"
            );
        }
        v["target"] = 5.into();
        scene_of(&v).unwrap_or_else(|e| panic!("{form} with target 5: {e}"));
    }
}

/// A step line holds a series' last value to the plot's end only when that
/// value is the last period's (ADR-165): on a multi-line whose login series
/// stops on Dec 18, three days before the others, login's steps end at the
/// x where checkout, which runs every day, steps to its Dec 18 value, never
/// across the days it sent nothing, while checkout still holds to the
/// plot's end.
#[test]
fn m4_a_step_series_that_stops_early_ends_at_its_last_point() {
    let mut v = fixture("multi-line-target");
    let rows = v["data"]["rows"].as_array_mut().unwrap();
    rows.retain(|r| {
        r["service"] != "login"
            || !["Dec 19", "Dec 20", "Dec 21"].contains(&r["day"].as_str().unwrap())
    });
    // The lowest line, login's, and the named one, checkout's.
    let ends = |s: &Scene| {
        let lines: Vec<&Item> = s
            .marks()
            .filter(|m| matches!(m.shape, Shape::Line { .. }))
            .collect();
        let login = lines
            .iter()
            .map(|l| polyline(l))
            .max_by(|a, b| a[0].1.total_cmp(&b[0].1))
            .unwrap();
        let checkout = polyline(lines.iter().find(|l| l.highlighted).unwrap());
        (*login.last().unwrap(), checkout)
    };
    let plain = scene_of(&v).unwrap();
    let (dec18, _) = ends(&plain);
    v["step"] = true.into();
    let s = scene_of(&v).unwrap();
    let (login, checkout) = ends(&s);
    // Checkout's corners stand at each day's x, Dec 12 first, then the
    // plot's end; Dec 18 is the seventh day.
    let mut days: Vec<f32> = checkout.iter().map(|p| p.0).collect();
    days.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    assert_eq!(days.len(), 11, "ten days and the plot's end: {days:?}");
    let checkout = *checkout.last().unwrap();
    assert!(days[6] < s.plot.right - 1.0, "login stops before the end");
    assert!(
        (login.0 - days[6]).abs() < 0.01 && (login.1 - dec18.1).abs() < 0.01,
        "login ends on its Dec 18 point ({}, {}), not {login:?}",
        days[6],
        dec18.1
    );
    assert!(
        (checkout.0 - s.plot.right).abs() < 0.5,
        "checkout holds to the end: {checkout:?}"
    );
}

/// The step line (ADR-165): each value held level until the next period,
/// where the line rises or falls straight, the last held to the plot's
/// end, with points only where the title names a period, and the area under
/// it following the steps; a form with no line refuses step.
#[test]
fn m4_a_step_line_holds_each_value_until_the_next() {
    let s = scene("step-line");
    assert_mend_keeps_named("step-line", &fixture("step-line"));
    let line = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Line { .. }))
        .unwrap();
    let pts = polyline(line);
    for pair in pts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(
            (a.0 - b.0).abs() < 0.01 || (a.1 - b.1).abs() < 0.01,
            "every stretch is level or upright: {a:?} to {b:?}"
        );
    }
    assert!(
        (pts.last().unwrap().0 - s.plot.right).abs() < 0.5,
        "the last value holds to the end"
    );
    let area = s
        .marks()
        .find(|m| matches!(m.shape, Shape::Area { .. }))
        .unwrap();
    let Shape::Area { points, .. } = &area.shape else {
        unreachable!()
    };
    assert_eq!(points, &pts, "the area follows the steps");
    let dots: Vec<&Item> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }))
        .collect();
    assert!(
        !dots.is_empty() && dots.iter().all(|d| d.highlighted),
        "only the named period has a point"
    );
    assert_eq!(
        texts(&s, Part::Value),
        ["9"],
        "the named period's value is written"
    );
    let mut column = fixture("column");
    column["step"] = true.into();
    let e = scene_of(&column).unwrap_err().to_string();
    assert!(
        e.starts_with("step: form column draws no line to step"),
        "{e}"
    );
    let mut intent = tiles_intent::parse(&column.to_string()).unwrap();
    engine().mend(&mut intent);
    assert!(!intent.step);
    assert!(
        intent
            .notes
            .contains(&"Form column draws no line to step, so Tiles left step out.".into())
    );
}

/// Whether the segment from `from` to `to` passes through `rect`, sampled
/// every quarter pixel along it.
fn segment_crosses(from: (f32, f32), to: (f32, f32), rect: &skia_safe::Rect) -> bool {
    let length = (to.0 - from.0).hypot(to.1 - from.1).max(0.25);
    let step = 0.25 / length;
    let mut along = 0.0_f32;
    while along <= 1.0 {
        let (px, py) = (
            from.0 + (to.0 - from.0) * along,
            from.1 + (to.1 - from.1) * along,
        );
        if px > rect.left && px < rect.right && py > rect.top && py < rect.bottom {
            return true;
        }
        along += step;
    }
    false
}

/// M4 (ADR-165): a value a band line writes, over a named period's point
/// or over the stretch past its target, never sits on its middle line,
/// which would strike through it: on the fixture and the worst case, whose
/// named Q1 point starts a steep climb, at every width from the narrowest a
/// card is drawn, 280 px, to 1280 px.
#[test]
fn m4_a_band_lines_written_values_keep_clear_of_its_line() {
    let e = engine();
    let worst: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/intents/worst-case/band-line-worst.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for (name, v) in [
        ("band-line", fixture("band-line")),
        ("band-line-worst", worst),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let mut written = 0;
        let widths = std::iter::successors(Some(tiles_engine::MIN_WIDTH), |w| Some(w + 8.0))
            .take_while(|w| *w <= 1280.0);
        for width in widths {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{name} at {width}: {err}"));
            let (_, _, line, _) = band_line_marks(&s);
            let half = match &line.shape {
                Shape::Line { width, .. } => width / 2.0,
                _ => unreachable!(),
            };
            let pts = polyline(line);
            for item in s.part(Part::Value) {
                written += 1;
                let b = text_box(&e, item);
                let b = skia_safe::Rect::from_ltrb(
                    b.left - half,
                    b.top - half,
                    b.right + half,
                    b.bottom + half,
                );
                assert!(
                    !pts.windows(2).any(|p| segment_crosses(p[0], p[1], &b)),
                    "{name} at {width} px: the line strikes through {:?}",
                    item.text()
                );
            }
        }
        assert!(written > 0, "{name}: writes values");
    }
}

/// Checks that every line or area mark of `s` stays between the plot's top
/// and bottom gridlines, with 0.5 px of pixel slack.
fn check_lines_between_gridlines(name: &str, at: &str, s: &Scene) {
    let grid: Vec<f32> = s
        .part(Part::Grid)
        .filter_map(|g| match &g.shape {
            Shape::Line { points, .. }
                if points.len() == 2 && (points[0].1 - points[1].1).abs() < 1e-3 =>
            {
                Some(points[0].1)
            }
            _ => None,
        })
        .collect();
    let top = grid.iter().copied().fold(f32::INFINITY, f32::min);
    let bottom = grid.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        top.is_finite() && bottom.is_finite(),
        "{name} {at}: draws gridlines"
    );
    for m in s.part(Part::Mark) {
        let mut pts: Vec<(f32, f32)> = Vec::new();
        match &m.shape {
            Shape::Line { points, .. } | Shape::Area { points, .. } => {
                pts.extend_from_slice(points);
            }
            Shape::Path { ops } => {
                for op in ops {
                    match *op {
                        PathOp::Move(x, y) | PathOp::Line(x, y) => pts.push((x, y)),
                        _ => {}
                    }
                }
            }
            _ => continue,
        }
        for (x, y) in pts {
            assert!(
                y >= top - 0.5 && y <= bottom + 0.5,
                "{name} {at}: point ({x}, {y}) lies outside gridlines {top}..{bottom}"
            );
        }
    }
}

/// M4: a line card's value axis is rounded to the ticks it draws, so its
/// lowest and highest tick stand at or beyond the data and no line runs
/// past the top or bottom gridline.
#[test]
fn m4_a_line_cards_lines_stay_between_its_top_and_bottom_gridlines() {
    let e = engine();
    let cases = [
        ("line", fixture("line")),
        ("multi-line", fixture("multi-line")),
        ("area", fixture("area")),
        ("area-labelled", fixture("area-labelled")),
        ("line-worst", worst_case("line-worst")),
        ("line-one-row", worst_case("line-one-row")),
        ("line-log-worst", worst_case("line-log-worst")),
        ("multi-line-worst", worst_case("multi-line-worst")),
        ("multi-line-one-row", worst_case("multi-line-one-row")),
        ("multi-line-rtl", worst_case("multi-line-rtl")),
        ("area-worst", worst_case("area-worst")),
        ("area-one-row", worst_case("area-one-row")),
        ("area-labelled-worst", worst_case("area-labelled-worst")),
        ("area-labelled-one-row", worst_case("area-labelled-one-row")),
        (
            "line-decimals",
            scaled_values(fixture("line"), &["teams"], 2.3e-6),
        ),
    ];
    for (name, v) in cases {
        if v["scale"] == "log" {
            continue;
        }
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for w in (280u16..=1280).step_by(8) {
            let width = f32::from(w);
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{name} at {width} px: {err}"));
            check_lines_between_gridlines(name, &format!("at {width} px"), &s);
        }
    }
}

/// M4: the same, at every whole asked height from a line card's least to
/// its natural height plus 120 px, at 360, 640 and 1024 px wide.
#[test]
fn m4_a_line_cards_lines_stay_between_its_gridlines_at_asked_heights() {
    let e = engine();
    for (name, v) in [
        ("line", fixture("line")),
        ("multi-line", fixture("multi-line")),
        ("area", fixture("area")),
        ("area-labelled", fixture("area-labelled")),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [360.0_f32, 640.0, 1024.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let natural = e
                .scene(&intent, &opts)
                .unwrap_or_else(|err| panic!("{name} at {width} px: {err}"));
            let least = e
                .scene_aligned(
                    &intent,
                    &opts,
                    Align {
                        height: Some(1.0),
                        ..Align::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{name} at {width} px: {err}"));
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let heights = (least.height as u32)..=(natural.height as u32 + 120);
            for h in heights {
                #[allow(clippy::cast_precision_loss)]
                let ask = Align {
                    height: Some(h as f32),
                    ..Align::default()
                };
                let Ok(s) = e.scene_aligned(&intent, &opts, ask) else {
                    continue;
                };
                check_lines_between_gridlines(name, &format!("at {width} px, {h} px asked"), &s);
            }
        }
    }
}

/// M4: the value a labelled area writes at a named period never sits on its
/// line, which would strike through it; like a band line's, it goes over
/// the point unless the line runs through that spot, then beside or under
/// it (ADR-165). On the fixture, whose named June starts a climb, a named
/// point that starts a steep climb, one at the foot of a steep valley and
/// one at a peak, each as a line and as a step line, at every width from
/// the narrowest a card is drawn, 280 px, to 1280 px; the value stays
/// inside the plot.
#[test]
fn m4_a_labelled_areas_named_value_keeps_clear_of_its_line() {
    let e = engine();
    let shaped = |values: [i32; 6], named: &str| {
        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun"];
        let rows: Vec<serde_json::Value> = months
            .iter()
            .zip(values)
            .map(|(m, v)| serde_json::json!({"month": m, "load": v}))
            .collect();
        let mut v = intent(
            "area-labelled",
            &serde_json::json!({"x": "month", "y": "load"}),
            &rows,
        );
        v["highlight"] = serde_json::json!([named]);
        v
    };
    let mut cards = vec![
        ("fixture", fixture("area-labelled")),
        ("climb", shaped([20, 22, 25, 95, 100, 98], "Mar")),
        ("valley", shaped([90, 95, 92, 12, 88, 93], "Apr")),
        ("peak", shaped([20, 24, 22, 96, 25, 21], "Apr")),
    ];
    for i in 0..cards.len() {
        let (name, mut v) = cards[i].clone();
        v["step"] = true.into();
        cards.push((name, v));
    }
    for (name, v) in &cards {
        let step = v["step"] == true;
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let widths = std::iter::successors(Some(tiles_engine::MIN_WIDTH), |w| Some(w + 8.0))
            .take_while(|w| *w <= 1280.0);
        for width in widths {
            let at = format!("{name}{} at {width} px", if step { " step" } else { "" });
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{at}: {err}"));
            let line = s
                .marks()
                .find(|m| matches!(m.shape, Shape::Line { .. }))
                .unwrap_or_else(|| panic!("{at}: the area is edged with its line"));
            let half = match &line.shape {
                Shape::Line { width, .. } => width / 2.0,
                _ => unreachable!(),
            };
            let pts = polyline(line);
            let values: Vec<&Item> = s.part(Part::Value).collect();
            assert_eq!(values.len(), 1, "{at}: the named period's value is written");
            let b = text_box(&e, values[0]);
            assert!(
                b.left >= s.plot.left - 0.5 && b.right <= s.plot.right + 0.5,
                "{at}: {:?} at {b:?} leaves the plot {:?}",
                values[0].text(),
                s.plot
            );
            let b = skia_safe::Rect::from_ltrb(
                b.left - half,
                b.top - half,
                b.right + half,
                b.bottom + half,
            );
            assert!(
                !pts.windows(2).any(|p| segment_crosses(p[0], p[1], &b)),
                "{at}: the line strikes through {:?}",
                values[0].text()
            );
        }
    }
}

/// A dot plot's grey row rule never strikes through the value written
/// beside its dot: on the fixture and both worst cases, whose rows run
/// below zero, at every width from the narrowest a card is drawn to
/// 1280 px.
#[test]
fn a_dot_plots_row_rule_keeps_clear_of_its_values() {
    let e = engine();
    for (name, v) in [
        ("dot-plot", fixture("dot-plot")),
        ("dot-plot-worst", worst_case("dot-plot-worst")),
        ("dot-plot-one-row", worst_case("dot-plot-one-row")),
    ] {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        let mut written = 0;
        let widths = std::iter::successors(Some(tiles_engine::MIN_WIDTH), |w| Some(w + 8.0))
            .take_while(|w| *w <= 1280.0);
        for width in widths {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap_or_else(|err| panic!("{name} at {width}: {err}"));
            let rules: Vec<(Vec<(f32, f32)>, f32)> = s
                .part(Part::Guide)
                .filter_map(|g| match &g.shape {
                    Shape::Line { points, width } => Some((points.clone(), width / 2.0)),
                    _ => None,
                })
                .collect();
            assert!(!rules.is_empty(), "{name} at {width} px: draws row rules");
            for item in s.part(Part::Value) {
                written += 1;
                let b = text_box(&e, item);
                for (points, half) in &rules {
                    let b = skia_safe::Rect::from_ltrb(
                        b.left - half,
                        b.top - half,
                        b.right + half,
                        b.bottom + half,
                    );
                    assert!(
                        !points.windows(2).any(|p| segment_crosses(p[0], p[1], &b)),
                        "{name} at {width} px: a row rule strikes through {:?}",
                        item.text()
                    );
                }
            }
        }
        assert!(written > 0, "{name}: writes values");
    }
}

/// A worst case by its file name in `tests/intents/worst-case/`.
fn worst_case(name: &str) -> serde_json::Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents/worst-case")
        .join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Each drawn point of a scatter: its row's size, its centre and radius,
/// whether it is named, its colour role and opacity, in drawing order.
type SizedPoint = (f64, (f32, f32), f32, bool, Emphasis, u8);

fn sized_points(v: &serde_json::Value, s: &Scene) -> Vec<SizedPoint> {
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let size = intent.column("size").unwrap();
    s.marks()
        .map(|m| {
            let Shape::Circle { cx, cy, r } = m.shape else {
                panic!("M29: a scatter point is a circle, not {:?}", m.shape)
            };
            let row = m.datum.expect("M29: every point answers hover");
            let value = intent.table.rows[row][size].number().unwrap();
            (value, (cx, cy), r, m.highlighted, m.emphasis, m.color.a)
        })
        .collect()
}

/// The radius of the largest size and the least radius of any size (ADR-177).
const SIZE_RADIUS: f32 = 18.0;
const SIZE_FLOOR: f32 = 2.0;

/// M29: a size is drawn as an area, not a radius: the largest size takes
/// the largest radius, and each other point's disc holds its share of that
/// area, down to a floor that keeps a point to see and hover, across a range
/// of sizes a thousand to one.
#[test]
fn m29_a_scatter_draws_each_size_as_an_area() {
    for v in [
        fixture("scatter-bubble"),
        worst_case("scatter-bubble-worst"),
    ] {
        let s = scene_of(&v).unwrap();
        let points = sized_points(&v, &s);
        let largest = points.iter().map(|p| p.0).fold(0.0, f64::max);
        let rows = v["data"]["rows"].as_array().unwrap().len();
        assert_eq!(points.len(), rows, "M29: every row is drawn");
        for &(size, _, r, ..) in &points {
            #[allow(clippy::cast_possible_truncation)]
            let area = SIZE_RADIUS * SIZE_RADIUS * (size / largest) as f32;
            let want = area.sqrt().max(SIZE_FLOOR);
            assert!(
                (r - want).abs() < 0.01,
                "M29: size {size} of {largest} is drawn at radius {r}, not {want}"
            );
        }
        // Above the floor, area and size keep the same ratio.
        let above: Vec<_> = points.iter().filter(|p| p.2 > SIZE_FLOOR + 0.01).collect();
        assert!(
            above.len() > 3,
            "M29: the fixture's points rise above the floor"
        );
        for p in &above {
            #[allow(clippy::cast_possible_truncation)]
            let per = p.2 * p.2 / p.0 as f32;
            #[allow(clippy::cast_possible_truncation)]
            let first = above[0].2 * above[0].2 / above[0].0 as f32;
            assert!(
                (per / first - 1.0).abs() < 1e-3,
                "M29: area follows size, {p:?} against {:?}",
                above[0]
            );
        }
    }
    // The worst case spans sizes a thousand to one: its smallest sits on
    // the floor, its largest at the top radius.
    let v = worst_case("scatter-bubble-worst");
    let points = sized_points(&v, &scene_of(&v).unwrap());
    let (lo, hi) = points.iter().fold((f64::INFINITY, 0.0f64), |(lo, hi), p| {
        (lo.min(p.0), hi.max(p.0))
    });
    assert!(
        hi / lo >= 1000.0,
        "M29: the worst case spans 1000x, not {lo}..{hi}"
    );
    let radius = |want: f64| {
        points
            .iter()
            .find(|p| (p.0 - want).abs() < f64::EPSILON)
            .unwrap()
            .2
    };
    assert!(
        (radius(hi) - SIZE_RADIUS).abs() < 0.01,
        "M29: the largest size"
    );
    assert!((radius(lo) - SIZE_FLOOR).abs() < 0.01, "M29: the floor");
}

/// M29: the point the title names is in red for a bad finding, or the
/// accent, over every other point, which is grey at part strength, drawn
/// largest first so a smaller point is never hidden under a larger one.
#[test]
fn m29_unnamed_points_are_grey_at_part_strength_under_the_named() {
    for v in [
        fixture("scatter-bubble"),
        worst_case("scatter-bubble-worst"),
    ] {
        for (s, _) in in_light_and_dark_of(&v) {
            let points = sized_points(&v, &s);
            let named: Vec<_> = points.iter().filter(|p| p.3).collect();
            assert_eq!(named.len(), 1, "M29: the one point the title names");
            assert_eq!(named[0].4, Emphasis::Bad, "M29: a bad finding is red (K2)");
            assert!(
                points.last().unwrap().3,
                "M29: the named point is drawn last"
            );
            let rest: Vec<_> = points.iter().filter(|p| !p.3).collect();
            for p in &rest {
                assert_eq!(p.4, Emphasis::Grey, "M29: an unnamed point is grey (K1)");
                assert!(
                    p.5 < 255 && p.5 > 128,
                    "M29: an unnamed point is grey at part strength, alpha {}",
                    p.5
                );
                assert_eq!(p.5, rest[0].5, "M29: every unnamed point at one strength");
            }
            for w in rest.windows(2) {
                assert!(
                    w[0].2 >= w[1].2,
                    "M29: unnamed points are drawn largest first"
                );
            }
        }
    }
    // Mended first, as the model's route is, the named point keeps its
    // highlight, its red and its label: each title names it as written.
    let e = engine();
    for v in [
        fixture("scatter-bubble"),
        worst_case("scatter-bubble-worst"),
    ] {
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        e.mend(&mut intent);
        let name = v["highlight"][0].as_str().unwrap();
        assert_eq!(intent.highlight, [name], "M29: mend keeps the highlight");
        let s = e.scene(&intent, &Options::default()).unwrap();
        let named: Vec<_> = s.marks().filter(|m| m.highlighted).collect();
        assert_eq!(named.len(), 1, "M29: the mended card names one point");
        assert_eq!(named[0].emphasis, Emphasis::Bad, "M29: mended, still red");
        assert!(
            s.part(Part::Value).any(|i| i.text() == Some(name)),
            "M29: mended, the named point keeps its label"
        );
    }
    // With nothing named, every point is the accent at part strength (K3).
    let mut v = fixture("scatter-bubble");
    v.as_object_mut().unwrap().remove("highlight");
    v["title"] = "The finding names no mark".into();
    let s = scene_of(&v).unwrap();
    for p in sized_points(&v, &s) {
        assert_eq!(p.4, Emphasis::Accent, "M29: K3 with nothing named");
        assert!(p.5 < 255, "M29: overlapping accents read at part strength");
    }
}

/// The scene of `v` in the light and the dark theme.
fn in_light_and_dark_of(v: &serde_json::Value) -> Vec<(Scene, Palette)> {
    let e = engine();
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    [light(), dark()]
        .into_iter()
        .map(|theme| {
            let opts = Options {
                theme,
                ..Options::default()
            };
            (
                e.scene(&intent, &opts).unwrap(),
                e.tokens().palette(theme).clone(),
            )
        })
        .collect()
}

/// A scatter's dashed quadrant rules: each rule's two ends.
fn dashes(s: &Scene) -> Vec<((f32, f32), (f32, f32))> {
    s.part(Part::Guide)
        .filter_map(|g| match &g.shape {
            Shape::Dashed { points, .. } if points.len() == 2 => Some((points[0], points[1])),
            _ => None,
        })
        .collect()
}

/// M29: two dashed rules cut the plot at the x and y values the intent
/// sends, each across the gridlines, and each quarter's name sits inside
/// its quarter, in the top corner away from the upright rule, cut to fit.
#[test]
#[allow(clippy::float_cmp, clippy::many_single_char_names)] // A rule's ends share one exact x or y; test geometry.
fn m29_dashed_rules_cut_the_plot_into_named_quarters() {
    let e = engine();
    let v = fixture("scatter-bubble");
    let s = scene_of(&v).unwrap();
    let d = dashes(&s);
    let upright: Vec<_> = d.iter().filter(|(a, b)| a.0 == b.0).collect();
    let level: Vec<_> = d.iter().filter(|(a, b)| a.1 == b.1).collect();
    assert!(
        d.len() == 2 && upright.len() == 1 && level.len() == 1,
        "M29: one upright and one level rule"
    );
    assert_eq!(
        s.part(Part::Guide).count(),
        d.len(),
        "M29: the rules are dashed"
    );
    let qx = upright[0].0.0;
    let qy = level[0].0.1;
    // A dash and a gap: the rule is dashed, not solid.
    for g in s.part(Part::Guide) {
        let Shape::Dashed { dash, gap, .. } = g.shape else {
            unreachable!()
        };
        assert!(dash > 0.0 && gap > 1.0, "M29: dashes stand apart");
    }
    // The upright rule stands at x 300, where the x axis writes 300; the
    // level rule at y 1, on the gridline the axis writes 1.0% beside.
    let tick = |text: &str| {
        s.part(Part::AxisLabel)
            .find(|i| i.text() == Some(text))
            .unwrap_or_else(|| panic!("M29: no tick {text}"))
    };
    let Shape::Text { x, .. } = tick("300").shape else {
        unreachable!()
    };
    assert!((x - qx).abs() < 0.01, "M29: the upright rule at x 300");
    let one = text_box(&e, tick("1.0%"));
    assert!(
        qy > one.top && qy < one.bottom,
        "M29: the level rule at y 1, beside its tick {one:?}"
    );
    // Each rule spans the gridlines.
    let grid: Vec<f32> = s.part(Part::Grid).map(|g| g.bounds().top).collect();
    let (gtop, gbottom) = grid
        .iter()
        .fold((f32::INFINITY, 0.0f32), |(t, b), y| (t.min(*y), b.max(*y)));
    let ys: Vec<f32> = upright.iter().flat_map(|(a, b)| [a.1, b.1]).collect();
    assert!(
        ys.iter().copied().fold(f32::INFINITY, f32::min) <= gtop + 0.5
            && ys.iter().copied().fold(0.0, f32::max) >= gbottom - 0.5
            && ys.iter().copied().fold(0.0, f32::max) <= gbottom + 0.5,
        "M29: the upright rule spans the gridlines"
    );
    let p = s.plot;
    let quarters = [
        (
            "failing",
            skia_safe::Rect::from_ltrb(p.left, p.top, qx, qy),
            Anchor::Start,
        ),
        (
            "slow and failing",
            skia_safe::Rect::from_ltrb(qx, p.top, p.right, qy),
            Anchor::End,
        ),
        (
            "fast and healthy",
            skia_safe::Rect::from_ltrb(p.left, qy, qx, p.bottom),
            Anchor::Start,
        ),
        (
            "slow",
            skia_safe::Rect::from_ltrb(qx, qy, p.right, p.bottom),
            Anchor::End,
        ),
    ];
    for (name, quarter, side) in quarters {
        let item = tick(name);
        let b = text_box(&e, item);
        assert!(
            b.left >= quarter.left
                && b.right <= quarter.right
                && b.top >= quarter.top
                && b.bottom <= quarter.bottom,
            "M29: {name} {b:?} sits inside its quarter {quarter:?}"
        );
        let Shape::Text { anchor, .. } = item.shape else {
            unreachable!()
        };
        assert_eq!(
            anchor, side,
            "M29: {name} keeps to the side away from the rule"
        );
        assert!(
            b.top - quarter.top < 12.0,
            "M29: {name} sits at its quarter's top"
        );
        assert_eq!(
            item.emphasis,
            Emphasis::Muted,
            "M29: a quarter's name is quiet"
        );
    }
}

/// M29's worst case: long quarter names are cut to their quarter, a name
/// never crosses the named point's label, and every point stays inside the
/// plot.
#[test]
fn m29_long_quarter_names_are_cut_and_clear_of_the_named_label() {
    let e = engine();
    let v = worst_case("scatter-bubble-worst");
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    assert!(
        intent
            .notes
            .iter()
            .any(|n| n.starts_with("Tiles cut quadrants.top_right to ")),
        "M29: a name past the limit is cut with a note: {:?}",
        intent.notes
    );
    let s = scene_of(&v).unwrap();
    let names: Vec<&str> = ["top_left", "top_right", "bottom_left", "bottom_right"]
        .iter()
        .map(|k| v["quadrants"][k].as_str().unwrap())
        .collect();
    let quarter_names: Vec<&Item> = s
        .part(Part::AxisLabel)
        .filter(|i| {
            i.text().is_some_and(|t| {
                t.ends_with('…') && names.iter().any(|n| n.starts_with(t.trim_end_matches('…')))
            })
        })
        .collect();
    assert!(
        !quarter_names.is_empty(),
        "M29: the long names are cut, not dropped"
    );
    let label = s
        .part(Part::Value)
        .map(|i| text_box(&e, i))
        .collect::<Vec<_>>();
    assert_eq!(label.len(), 1, "M29: the named point is labelled");
    for n in &quarter_names {
        let b = text_box(&e, n);
        assert!(
            !overlaps(&b, &label[0]),
            "M29: {:?} crosses the named label",
            n.text()
        );
        assert!(
            b.left >= s.plot.left && b.right <= s.plot.right,
            "M29: inside the plot"
        );
    }
    for m in s.marks() {
        let mb = m.bounds();
        assert!(
            mb.left >= s.plot.left - 0.01
                && mb.right <= s.plot.right + 0.01
                && mb.top >= s.plot.top - 0.01
                && mb.bottom <= s.plot.bottom + 0.01,
            "M29: a point {mb:?} leaves the plot {:?}",
            s.plot
        );
    }
    // A named point at the x domain's low end, under the top-left quarter's
    // name: its label stays right of it, inside the plot, and the name it
    // crosses gives way.
    let mut v = fixture("scatter-bubble");
    v["fields"].as_object_mut().unwrap().remove("size");
    v["data"]["rows"][0]["p95 ms"] = 0.into();
    v["data"]["rows"][0]["error rate"] = 3.75.into();
    let s = scene_of(&v).unwrap();
    let label: Vec<_> = s.part(Part::Value).map(|i| text_box(&e, i)).collect();
    assert_eq!(label.len(), 1, "M29: the named point is labelled");
    assert!(
        label[0].left >= s.plot.left && label[0].right <= s.plot.right,
        "M29: the label {:?} stays inside the plot {:?}",
        label[0],
        s.plot
    );
    for name in ["failing", "slow and failing", "fast and healthy", "slow"] {
        if let Some(n) = s.part(Part::AxisLabel).find(|i| i.text() == Some(name)) {
            assert!(
                !overlaps(&text_box(&e, n), &label[0]),
                "M29: {name} crosses the named label"
            );
        }
    }
    assert!(
        s.part(Part::AxisLabel).all(|i| i.text() != Some("failing")),
        "M29: the crossed name gives way"
    );
}

/// A scatter takes a size: the old refusal, "form scatter has no role
/// size", is gone. A size below zero is refused, quadrants on another form
/// are refused, and the model's route leaves them out with a note.
#[test]
fn m29_a_scatter_takes_a_size_and_only_a_scatter_takes_quadrants() {
    let v = fixture("scatter-bubble");
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let mut mended = intent.clone();
    engine().mend(&mut mended);
    assert_eq!(mended.fields.get("size"), intent.fields.get("size"));
    assert!(
        !mended.notes.iter().any(|n| n.contains("has no role size")),
        "{:?}",
        mended.notes
    );
    assert!(scene_of(&v).is_ok());
    // The plain scatter sized by its own measure draws too.
    let mut v = fixture("scatter");
    v["fields"]["size"] = "seats".into();
    assert!(scene_of(&v).is_ok(), "M29: a scatter takes a size");
    let mut v = fixture("scatter-bubble");
    v["data"]["rows"][3]["requests a minute"] = (-5).into();
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "fields.size: column \"requests a minute\" holds a size below zero in row 3; send \
         sizes of zero or more, since a size is drawn as an area, or drop fields.size"
    );
    // Rows hold an x and a y, and a size, but never all three together.
    let mut v = fixture("scatter-bubble");
    v["data"]["rows"] = serde_json::json!([
        {"service": "a", "p95 ms": 100, "error rate": 2, "requests a minute": null},
        {"service": "b", "p95 ms": null, "error rate": null, "requests a minute": 5}
    ]);
    v.as_object_mut().unwrap().remove("highlight");
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "data.rows: no row holds an x, a y and a size number; send at least one row with \
         all three, or drop fields.size"
    );
    let mut v = fixture("column");
    v["quadrants"] = serde_json::json!({"x": 1, "y": 2});
    assert_eq!(
        scene_of(&v).unwrap_err().to_string(),
        "quadrants: form column draws no quadrants; drop quadrants, or use scatter"
    );
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    engine().mend(&mut intent);
    assert_eq!(intent.quadrants, None);
    assert!(
        intent
            .notes
            .contains(&"Form column draws no quadrants, so Tiles left quadrants out.".into())
    );
    // Without a size, quadrants still cut a plain scatter, and its points
    // keep their one radius.
    let mut v = fixture("scatter");
    v["quadrants"] = serde_json::json!({"x": 200, "y": 15, "top_right": "Large and engaged"});
    let s = scene_of(&v).unwrap();
    assert_eq!(dashes(&s).len(), 2, "M29: the rules draw without a size");
    let radii: Vec<f32> = s
        .marks()
        .map(|m| match m.shape {
            Shape::Circle { r, .. } => r,
            _ => panic!("a point"),
        })
        .collect();
    assert!(
        radii.iter().all(|r| (r - radii[0]).abs() < f32::EPSILON),
        "M29: no size, one radius"
    );
}

/// The scene of `v` at `width`, alone or among other cards on a board, as
/// the plain route or mended first as the model's route draws it.
fn scatter_at(v: &serde_json::Value, width: f32, among: bool, mended: bool) -> Scene {
    let e = engine();
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    if mended {
        e.mend(&mut intent);
    }
    let opts = Options {
        width,
        ..Options::default()
    };
    let align = tiles_engine::Align {
        among,
        ..tiles_engine::Align::default()
    };
    e.scene_aligned(&intent, &opts, align)
        .unwrap_or_else(|err| panic!("M29: {width} px: {err}"))
}

/// The size key of a scatter's scene, if it draws one.
fn size_key(s: &Scene) -> Option<&Item> {
    s.part(Part::AxisLabel).find(|i| {
        i.text()
            .is_some_and(|t| t.starts_with("Bubble area") || t.starts_with("Area is"))
    })
}

/// M29: a sized scatter draws a one-line muted key under the x tick labels
/// that names the size column and the largest size, whatever subtitle the
/// model sends, alone and on a board, starting where the title starts and
/// inside the card's text width at every width from the least.
#[test]
#[allow(clippy::many_single_char_names)] // Test geometry: e, s, v, b.
fn m29_a_size_key_names_what_the_areas_count() {
    let e = engine();
    let v = fixture("scatter-bubble");
    let s = scene_of(&v).unwrap();
    let key = size_key(&s).expect("M29: a sized scatter draws a size key");
    assert_eq!(
        key.text(),
        Some("Bubble area is requests a minute, largest 2,800"),
        "M29: the key names the size column and the largest size"
    );
    assert_eq!(key.emphasis, Emphasis::Muted, "M29: the key is quiet");
    let mut plain = fixture("scatter-bubble");
    plain["fields"].as_object_mut().unwrap().remove("size");
    assert!(
        size_key(&scene_of(&plain).unwrap()).is_none(),
        "M29: a scatter without a size draws no key"
    );
    let worst = scene_of(&worst_case("scatter-bubble-worst")).unwrap();
    assert_eq!(
        texts(&worst, Part::Subtitle),
        ["errors against latency"],
        "M29: a sized scatter's default subtitle is the plain scatter's"
    );
    assert_eq!(
        worst
            .items
            .iter()
            .filter_map(Item::text)
            .filter(|t| t.contains("calls"))
            .collect::<Vec<_>>(),
        ["Bubble area is calls, largest 1,000.0"],
        "M29: the size key alone names the size"
    );
    for width in (280..=900).step_by(2).map(|w: u16| f32::from(w)) {
        for (among, mended) in [(false, false), (true, false), (false, true), (true, true)] {
            let s = scatter_at(&v, width, among, mended);
            let item = size_key(&s)
                .unwrap_or_else(|| panic!("M29: no size key at {width} px, among {among}"));
            let text = item.text().unwrap();
            assert!(
                text.contains("requests a minute"),
                "M29: the key names the size column at {width} px: {text:?}"
            );
            let b = text_box(&e, item);
            // The key lines up with the title and subtitle, at the card's
            // text inset, not under the plot's first tick.
            let title = text_box(&e, s.part(Part::Title).next().expect("a title"));
            assert!(
                (b.left - title.left).abs() <= 0.5,
                "M29: the key starts at {} where the title starts at {} at {width} px, \
                 among {among}",
                b.left,
                title.left
            );
            assert!(
                b.right <= s.card.right - (title.left - s.card.left) + 0.5,
                "M29: the key {b:?} keeps to the card's text width at {width} px"
            );
            assert!(
                b.left >= s.card.left && b.right <= s.card.right && b.bottom <= s.card.bottom,
                "M29: the key {b:?} stays on the card {:?} at {width} px, among {among}",
                s.card
            );
            for other in s.part(Part::AxisLabel).filter(|i| !std::ptr::eq(*i, item)) {
                let o = text_box(&e, other);
                assert!(
                    !overlaps(&b, &o),
                    "M29: the key crosses {:?} at {width} px",
                    other.text()
                );
                if o.top >= s.plot.bottom {
                    assert!(
                        b.top >= o.bottom,
                        "M29: the key sits under the x tick labels at {width} px"
                    );
                }
            }
        }
    }
}

/// M29 at every width from the least: the named point's label stays inside
/// the plot and the card, cut where neither side holds it, clear of every
/// axis label and quarter name, and no quarter name lies under the named
/// point.
#[test]
fn m29_the_named_label_stays_in_the_plot_at_every_width() {
    let e = engine();
    for v in [
        worst_case("scatter-bubble-worst"),
        fixture("scatter-bubble"),
    ] {
        let name = v["highlight"][0].as_str().unwrap().to_string();
        for width in (280..=900).step_by(2).map(|w: u16| f32::from(w)) {
            for mended in [false, true] {
                let s = scatter_at(&v, width, false, mended);
                let labels: Vec<&Item> = s.part(Part::Value).collect();
                assert_eq!(labels.len(), 1, "M29: one named label at {width} px");
                let text = labels[0].text().unwrap();
                assert!(
                    text == name || name.starts_with(text.trim_end_matches('…')),
                    "M29: the label {text:?} is the name, or its start cut, at {width} px"
                );
                let b = text_box(&e, labels[0]);
                assert!(
                    b.left >= s.plot.left - 0.5 && b.right <= s.plot.right + 0.5,
                    "M29: the label {b:?} stays inside the plot {:?} at {width} px",
                    s.plot
                );
                for other in s.part(Part::AxisLabel) {
                    assert!(
                        !overlaps(&b, &text_box(&e, other)),
                        "M29: the label crosses {:?} at {width} px",
                        other.text()
                    );
                }
                let named = s.marks().find(|m| m.highlighted).unwrap().bounds();
                for other in s.part(Part::AxisLabel) {
                    if other
                        .text()
                        .is_some_and(|t| size_key(&s).and_then(Item::text) != Some(t))
                    {
                        let o = text_box(&e, other);
                        if o.bottom <= s.plot.bottom && o.left >= s.plot.left {
                            assert!(
                                !overlaps(&o, &named),
                                "M29: {:?} lies under the named point at {width} px",
                                other.text()
                            );
                        }
                    }
                }
            }
        }
    }
}

/// M29: a quadrant outside the data widens the scales to reach it; a named
/// label whose right side would cross a quarter's name moves to the point's
/// other side and the name stays; a quarter too short for a line goes
/// unnamed; a large named point covering a quarter's name takes its place.
#[test]
#[allow(clippy::float_cmp, clippy::many_single_char_names)] // A rule's ends share one exact y; test geometry.
fn m29_quadrants_reach_their_values_and_names_give_way() {
    let e = engine();
    // A quadrant far outside the data: both rules still stand inside the
    // plot, so the scales reach them.
    let mut v = fixture("scatter-bubble");
    v["quadrants"] = serde_json::json!({"x": 5000, "y": 40, "top_left": "far"});
    let s = scene_of(&v).unwrap();
    let d = dashes(&s);
    assert_eq!(d.len(), 2, "M29: both rules draw");
    for (a, b) in &d {
        for (x, y) in [a, b] {
            assert!(
                *x >= s.plot.left - 0.5
                    && *x <= s.plot.right + 0.5
                    && *y >= s.plot.top - 0.5
                    && *y <= s.plot.bottom + 0.5,
                "M29: a rule's end at ({x}, {y}) leaves the plot {:?}",
                s.plot
            );
        }
    }
    // The named point moves across the top right quarter under a long name:
    // where its label would cross the name on the right and the left holds
    // it, the label goes left and the name stays.
    let mut flipped = 0;
    for x in (320..=640).step_by(8) {
        let mut v = fixture("scatter-bubble");
        v["fields"].as_object_mut().unwrap().remove("size");
        v["quadrants"]["top_right"] = "slow and failing every hour".into();
        v["data"]["rows"][0]["p95 ms"] = x.into();
        v["data"]["rows"][0]["error rate"] = 3.75.into();
        let s = scene_of(&v).unwrap();
        let label = s.part(Part::Value).next().unwrap();
        let b = text_box(&e, label);
        let name = s
            .part(Part::AxisLabel)
            .find(|i| i.text() == Some("slow and failing every hour"));
        if let Some(n) = name {
            assert!(
                !overlaps(&b, &text_box(&e, n)),
                "M29: the label crosses the name at x {x}"
            );
            let Shape::Text { anchor, .. } = label.shape else {
                unreachable!()
            };
            let Shape::Circle { cx, r, .. } = s.marks().find(|m| m.highlighted).unwrap().shape
            else {
                unreachable!()
            };
            // Counted only where the right side would hold the label whole,
            // so the move is for the name, not for room.
            if anchor == Anchor::End && cx + r + 5.0 + b.width() <= s.plot.right {
                flipped += 1;
            }
        }
    }
    assert!(
        flipped > 0,
        "M29: a label moves to the point's other side to keep a name"
    );
    // A quadrant at the data's top leaves the top quarters too short for a
    // line: they go unnamed, and the bottom ones keep their names.
    // Unsized, so the plot has no inset and the rule can reach its top.
    let mut v = fixture("scatter-bubble");
    v["fields"].as_object_mut().unwrap().remove("size");
    v["quadrants"]["y"] = 3.75.into();
    let s = scene_of(&v).unwrap();
    let level: Vec<_> = dashes(&s).into_iter().filter(|(a, b)| a.1 == b.1).collect();
    let ls = e.tokens().text.label_size;
    assert!(
        level[0].0.1 - s.plot.top < ls + 12.0,
        "M29: the top quarters are shorter than a line: rule at {}, plot top {}, line {}",
        level[0].0.1,
        s.plot.top,
        ls + 12.0
    );
    let shown = |name: &str| s.part(Part::AxisLabel).any(|i| i.text() == Some(name));
    assert!(
        !shown("failing") && !shown("slow and failing"),
        "M29: a quarter too short for a line goes unnamed"
    );
    assert!(
        shown("fast and healthy") && shown("slow"),
        "M29: the bottom quarters keep their names"
    );
    // The named point at the top left corner, the largest size: its bubble
    // covers where "failing" would stand, so the name gives way.
    let mut v = fixture("scatter-bubble");
    v["data"]["rows"][0]["p95 ms"] = 0.into();
    v["data"]["rows"][0]["error rate"] = 3.75.into();
    v["data"]["rows"][0]["requests a minute"] = 5000.into();
    for width in (280..=900).step_by(20).map(|w: u16| f32::from(w)) {
        let s = scatter_at(&v, width, false, false);
        let named = s.marks().find(|m| m.highlighted).unwrap().bounds();
        for n in s.part(Part::AxisLabel) {
            let b = text_box(&e, n);
            if b.bottom <= s.plot.bottom && b.left >= s.plot.left {
                assert!(
                    !overlaps(&b, &named),
                    "M29: {:?} lies under the named point at {width} px",
                    n.text()
                );
            }
        }
    }
}

/// M29: the named point is drawn stronger than the grey points around it,
/// and its hover writes the size in a format of its own.
#[test]
fn m29_the_named_point_is_stronger_and_hover_writes_the_size() {
    let v = fixture("scatter-bubble");
    let s = scene_of(&v).unwrap();
    let points = sized_points(&v, &s);
    let named = points.iter().find(|p| p.3).unwrap();
    let grey = points.iter().find(|p| !p.3).unwrap();
    assert!(
        named.5 > grey.5,
        "M29: the named point ({}) is stronger than part strength ({})",
        named.5,
        grey.5
    );
    let cart = s
        .marks()
        .find(|m| m.tip.as_deref().is_some_and(|t| t.contains("cart")))
        .unwrap();
    let tip = cart.tip.as_deref().unwrap();
    assert!(
        tip.lines().any(|l| l == "requests a minute: 2,800"),
        "M29: hover writes the size as a size: {tip:?}"
    );
}

/// M29 on a log scale (ADR-164): the level rule stands where its y falls
/// among the powers of ten, and a log scale refuses a rule at zero or below,
/// which it has no place for.
#[test]
fn m29_quadrants_stand_on_a_log_scale() {
    let mut v = fixture("scatter-bubble");
    v["scale"] = serde_json::json!("log");
    let s = scene_of(&v).unwrap();
    let level: Vec<f32> = dashes(&s)
        .iter()
        .filter(|(a, b)| (a.1 - b.1).abs() < 0.01)
        .map(|(a, _)| a.1)
        .collect();
    assert!(!level.is_empty(), "M29: a log scale draws the level rule");
    assert!(
        level
            .iter()
            .all(|y| y.is_finite() && *y >= s.plot.top && *y <= s.plot.bottom),
        "M29: the level rule stays in the plot on a log scale: {level:?}"
    );
    // The fixture cuts at y 1 (1%): the rule stands on the gridline the
    // "1%" tick label names, not where 1 would fall on an even axis.
    let e = engine();
    let one = s
        .part(Part::AxisLabel)
        .find(|i| i.text() == Some("1%"))
        .map(|i| text_box(&e, i))
        .expect("M29: the log scale labels its 1% gridline");
    let middle = f32::midpoint(one.top, one.bottom);
    let grid = s
        .part(Part::Grid)
        .filter_map(|g| match &g.shape {
            Shape::Line { points, .. } if (points[0].1 - points[1].1).abs() < 0.01 => {
                Some(points[0].1)
            }
            _ => None,
        })
        .min_by(|a, b| (a - middle).abs().total_cmp(&(b - middle).abs()))
        .expect("M29: a log scale draws gridlines");
    assert!(
        level.iter().all(|y| (y - grid).abs() < 0.5),
        "M29: the level rule stands on the 1% gridline at {grid}: {level:?}"
    );
    v["quadrants"]["y"] = serde_json::json!(0);
    let err = scene_of(&v).unwrap_err().to_string();
    assert!(
        err.contains("quadrants.y"),
        "M29: a log scale refuses a rule at zero: {err}"
    );
}

/// M29: a quarter's name gives way to any point drawn over it, named or
/// not, whatever is focused, and an unchanged scatter keeps its names where
/// no point crosses them.
#[test]
#[allow(clippy::too_many_lines)] // Two sweeps and one check read top to bottom.
fn m29_a_quarter_name_gives_way_to_any_point_drawn_over_it() {
    let e = engine();
    let quarters = ["top_left", "top_right", "bottom_left", "bottom_right"];
    let names_of = |v: &serde_json::Value| -> Vec<String> {
        quarters
            .iter()
            .map(|k| v["quadrants"][k].as_str().unwrap().to_string())
            .collect()
    };
    let quarter_text = |text: &str, name: &str| {
        text == name || (text.ends_with('…') && name.starts_with(text.trim_end_matches('…')))
    };
    let check = |width: f32, asked: Option<u16>, s: &Scene, names: &[String]| {
        let height = asked.map_or_else(
            || "no height asked".to_string(),
            |h| format!("height {h} px asked"),
        );
        for item in s.part(Part::AxisLabel) {
            let Shape::Text {
                text,
                x,
                y,
                style,
                anchor,
            } = &item.shape
            else {
                continue;
            };
            let Some(name) = names.iter().find(|name| quarter_text(text, name)) else {
                continue;
            };
            let w = e.text_width(text, *style);
            let left = match anchor {
                Anchor::Start => *x,
                Anchor::Middle => x - w / 2.0,
                Anchor::End => x - w,
            };
            let b =
                skia_safe::Rect::from_ltrb(left + 2.0, y - 0.7 * style.size, left + w - 2.0, *y);
            for m in s.part(Part::Mark) {
                let Shape::Circle { cx, cy, r } = m.shape else {
                    continue;
                };
                let nx = cx.clamp(b.left, b.right);
                let ny = cy.clamp(b.top, b.bottom);
                assert!(
                    (cx - nx).hypot(cy - ny) >= r,
                    "M29: {name} at width {width} px, {height}, lies under a point at \
                     ({cx}, {cy}) with radius {r}: box {b:?}"
                );
            }
        }
    };
    // The fixture with cart's error rate set to 0.8: its bubble lies over
    // "fast and healthy" at both widths.
    let mut v = fixture("scatter-bubble");
    let cart = v["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["service"] == "cart")
        .unwrap();
    cart["error rate"] = 0.8.into();
    let names = names_of(&v);
    let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
    e.mend(&mut intent);
    for width in [360.0_f32, 640.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        check(width, None, &s, &names);
    }
    // The unchanged fixture at asked heights: no point crosses a drawn name.
    let v = fixture("scatter-bubble");
    let names = names_of(&v);
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for (width, lo, hi) in [(360.0_f32, 291_u16, 366_u16), (640.0, 269, 340)] {
        for h in lo..=hi {
            let align = tiles_engine::Align {
                height: Some(f32::from(h)),
                ..tiles_engine::Align::default()
            };
            let s = e
                .scene_aligned(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                    align,
                )
                .unwrap();
            check(width, Some(h), &s, &names);
        }
    }
    // At 640 px with no height asked all four quarter names still stand.
    let s = e
        .scene(
            &intent,
            &Options {
                width: 640.0,
                ..Options::default()
            },
        )
        .unwrap();
    for name in &names {
        assert!(
            s.part(Part::AxisLabel)
                .any(|i| i.text().is_some_and(|t| quarter_text(t, name))),
            "M29: the unchanged fixture keeps its quarter name {name:?} at 640 px"
        );
    }
}

/// M29: a scatter's value axis is rounded to the ticks it draws, so no
/// point stands above the top gridline or below the bottom one, at its
/// natural height and at every asked height from 120 px under that to 120 px
/// over it in 4 px steps.
#[test]
fn m29_a_scatters_points_stay_between_its_top_and_bottom_gridlines() {
    let e = engine();
    for (name, v) in [
        ("scatter", fixture("scatter")),
        ("scatter-bubble", fixture("scatter-bubble")),
        ("scatter-worst", worst_case("scatter-worst")),
        ("scatter-one-row", worst_case("scatter-one-row")),
        ("scatter-bubble-worst", worst_case("scatter-bubble-worst")),
        (
            "scatter-decimals",
            scaled_values(fixture("scatter"), &["seats", "features"], 1e-6),
        ),
    ] {
        if v.get("scale").and_then(serde_json::Value::as_str) == Some("log") {
            continue;
        }
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [360.0_f32, 640.0, 1024.0] {
            let opts = Options {
                width,
                ..Options::default()
            };
            let natural = e
                .scene(&intent, &opts)
                .unwrap_or_else(|err| panic!("{name} at {width} px: {err}"));
            assert_marks_between_gridlines(&format!("{name} at {width} px"), &natural);
            for delta in (-120_i16..=120).step_by(4) {
                let h = natural.height + f32::from(delta);
                let align = tiles_engine::Align {
                    height: Some(h),
                    ..tiles_engine::Align::default()
                };
                if let Ok(s) = e.scene_aligned(&intent, &opts, align) {
                    assert_marks_between_gridlines(
                        &format!("{name} at {width} px, height {h} px"),
                        &s,
                    );
                }
            }
        }
    }
}

/// A flow's node bars and ribbons: each node by the name its hover text
/// starts with, each ribbon with its ends and thickness.
/// A ribbon: where it leaves (x, top), where it arrives (x, top), its
/// thickness and its item.
type Ribbon<'a> = ((f32, f32), (f32, f32), f32, &'a Item);

fn flow_parts(s: &Scene) -> (Vec<(String, skia_safe::Rect)>, Vec<Ribbon<'_>>) {
    let nodes = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .map(|m| {
            let tip = m.tip.as_deref().unwrap_or_default();
            let name = tip.split(": ").next().unwrap_or_default().to_string();
            (name, rect(m))
        })
        .collect();
    let ribbons = s
        .marks()
        .filter_map(|m| {
            let Shape::Path { ops } = &m.shape else {
                return None;
            };
            let (
                Some(tiles_engine::scene::PathOp::Move(x0, from)),
                Some(tiles_engine::scene::PathOp::Cubic(_, _, (x1, to))),
                Some(tiles_engine::scene::PathOp::Line(_, below)),
            ) = (ops.first(), ops.get(1), ops.get(2))
            else {
                panic!("M25: a ribbon starts with a move, a curve and an edge");
            };
            Some(((*x0, *from), (*x1, *to), below - to, m))
        })
        .collect();
    (nodes, ribbons)
}

#[test]
#[allow(clippy::too_many_lines)] // One rule's parts, checked in turn.
fn m25_a_flow_draws_its_stages_in_order_on_one_scale_with_the_named_flow_in_the_accent() {
    let s = scene("flow");
    let (nodes, ribbons) = flow_parts(&s);
    let at = |name: &str| {
        nodes
            .iter()
            .find(|(n, _)| n == name)
            .unwrap_or_else(|| panic!("M25: no node {name}"))
            .1
    };
    // Three stages left to right, the nodes of a stage in one column.
    let (start, passed, failed, green, red) = (
        at("CI runs"),
        at("Passed first try"),
        at("Failed first try"),
        at("Merged green"),
        at("Stayed red"),
    );
    assert!(start.right < passed.left, "M25: stages run left to right");
    assert_eq!(passed.left, failed.left, "M25: one column a stage");
    assert!(passed.right < green.left, "M25: stages run left to right");
    assert_eq!(green.left, red.left, "M25: one column a stage");
    assert!(passed.bottom < failed.top, "M25: nodes in the order sent");
    assert!(green.bottom < red.top, "M25: nodes in the order sent");
    // Every node written with its count and its share of the first stage.
    let values = texts(&s, Part::Value);
    for v in [
        "1,240 · 100%",
        "930 · 75%",
        "310 · 25%",
        "1,142 · 92%",
        "98 · 8%",
        "212 passed on retry",
    ] {
        assert!(values.iter().any(|t| t == v), "M25: {v} in {values:?}");
    }
    // One scale: every node and ribbon as tall as its count.
    let k = start.height() / 1240.0;
    for (r, v) in [
        (passed, 930.0),
        (failed, 310.0),
        (green, 1142.0),
        (red, 98.0),
    ] {
        assert!(
            (r.height() - v * k).abs() < 0.5,
            "M25: node {v} on one scale"
        );
    }
    assert_eq!(ribbons.len(), 5, "M25: a ribbon a flow");
    let mut thick: Vec<f32> = ribbons.iter().map(|r| (r.2 / k).round()).collect();
    thick.sort_by(f32::total_cmp);
    assert_eq!(
        thick,
        [98.0, 212.0, 310.0, 930.0, 930.0],
        "M25: ribbons on one scale"
    );
    // Ribbons stack within the nodes they leave and reach.
    for (node, leaving) in [(start, true), (failed, true), (green, false)] {
        let mut spans: Vec<(f32, f32)> = ribbons
            .iter()
            .map(|(from, to, h, _)| if leaving { (*from, *h) } else { (*to, *h) })
            .filter(|((x, y), _)| {
                let side = if leaving { node.right } else { node.left };
                (x - side).abs() < 0.01 && *y >= node.top - 0.01 && *y < node.bottom - 0.01
            })
            .map(|((_, y), h)| (y, h))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut y = node.top;
        for (top, h) in spans {
            assert!(
                (top - y).abs() < 0.01,
                "M25: ribbons stack within their node"
            );
            y = top + h;
        }
        assert!(
            (y - node.bottom).abs() < 0.5,
            "M25: ribbons fill their node"
        );
    }
    // The named flow in the accent; every other ribbon track grey and every
    // node grey (K1).
    let pal = engine().tokens().palette(s.theme).clone();
    for (_, _, h, m) in &ribbons {
        let named = (h / k - 212.0).abs() < 0.5;
        assert_eq!(m.highlighted, named, "M25: only the named flow is named");
        let want = if named {
            (Emphasis::Accent, pal.accent)
        } else {
            (Emphasis::Track, pal.track)
        };
        assert_eq!(
            (m.emphasis, m.color),
            want,
            "M25: the named flow alone in the accent"
        );
    }
    for m in s.marks().filter(|m| matches!(m.shape, Shape::Rect { .. })) {
        assert_eq!(
            m.emphasis,
            Emphasis::Grey,
            "M25: nodes grey beside a named flow"
        );
    }
    let mut v = fixture("flow");
    v["claim"]["tone"] = "bad".into();
    let s = scene_of(&v).unwrap();
    let named: Vec<&Item> = s.marks().filter(|m| m.highlighted).collect();
    assert!(
        named.len() == 1 && named[0].emphasis == Emphasis::Bad,
        "M25: a bad finding's flow is red (K2)"
    );
}

/// Four stages of long names and large counts, to crowd every gap.
fn four_stage_flow() -> serde_json::Value {
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    let rows: Vec<serde_json::Value> = [
        ("Website visitors", "Signed up for a trial", 4_567_890.0),
        ("Website visitors", "Left on the first page", 7_654_321.0),
        (
            "Signed up for a trial",
            "Activated a workspace",
            3_456_789.0,
        ),
        ("Signed up for a trial", "Never came back", 1_111_101.0),
        ("Activated a workspace", "Paid for a plan", 1_234_567.0),
        (
            "Activated a workspace",
            "Stayed on the free plan",
            2_222_222.0,
        ),
    ]
    .iter()
    .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
    .collect();
    intent("flow", &fields, &rows)
}

/// Each node count written beside a bar, with the node it belongs to: the
/// bar of that count just beside it. A count sits level with its own bar,
/// within half its height, never beside another node's.
fn counts_beside_own_bars(e: &Engine, s: &Scene, case: &str) -> Vec<(String, skia_safe::Rect)> {
    let bars: Vec<(String, String, skia_safe::Rect)> = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .filter_map(|m| {
            let head = m.tip.as_deref()?.lines().next()?;
            let (name, count) = head.rsplit_once(": ")?;
            Some((name.to_string(), count.to_string(), rect(m)))
        })
        .collect();
    s.part(Part::Value)
        .filter_map(|i| match &i.shape {
            Shape::Text { text, anchor, .. } if *anchor != Anchor::Middle => {
                Some((text.clone(), *anchor, text_box(e, i)))
            }
            _ => None,
        })
        .map(|(text, anchor, b)| {
            let count = text.split(" · ").next().unwrap_or_default();
            let beside = |bar: &skia_safe::Rect| {
                let d = if anchor == Anchor::End {
                    bar.left - b.right
                } else {
                    b.left - bar.right
                };
                (0.0..20.0).contains(&d)
            };
            let off = |bar: &skia_safe::Rect| (b.top - bar.bottom).max(bar.top - b.bottom);
            let (name, _, bar) = bars
                .iter()
                .filter(|(_, c, bar)| c == count && beside(bar))
                .min_by(|x, y| off(&x.2).total_cmp(&off(&y.2)))
                .unwrap_or_else(|| panic!("M25 {case}: {text:?} beside no bar of its count"));
            assert!(
                off(bar) < b.height() / 2.0,
                "M25 {case}: {text:?} at {b:?} is not level with its own bar {name:?} at {bar:?}"
            );
            (name.clone(), b)
        })
        .collect()
}

/// A node left to its hover: neither its name nor its count is written,
/// and its bar's hover text still carries its count.
fn assert_hovered(s: &Scene, name: &str, count: &str, case: &str) {
    assert!(
        !s.items.iter().any(|i| {
            let beside = matches!(
                i.shape,
                Shape::Text {
                    anchor: Anchor::Start | Anchor::End,
                    ..
                }
            );
            beside
                && (i.part == Part::AxisLabel && i.text() == Some(name)
                    || i.part == Part::Value
                        && i.text()
                            .is_some_and(|t| t.split(" · ").next() == Some(count)))
        }),
        "M25 {case}: {name} writes no label"
    );
    let tip = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Rect { .. }))
        .find_map(|m| {
            m.tip
                .as_deref()
                .filter(|t| t.starts_with(&format!("{name}: ")))
        })
        .unwrap_or_else(|| panic!("M25 {case}: no bar for {name}"));
    assert!(
        tip.starts_with(&format!("{name}: {count}\n")),
        "M25 {case}: {name}'s hover carries its count: {tip:?}"
    );
}

#[test]
#[allow(clippy::too_many_lines)] // One rule's parts, checked in turn.
fn m25_small_nodes_keep_their_labels_beside_them_and_apart() {
    let e = engine();
    // At every width a card is drawn at, each node's lines stay on the
    // card, clear of every other line and of every node bar, and no patch
    // is cut into a ribbon for a line.
    let worst: serde_json::Value =
        serde_json::from_str(include_str!("intents/worst-case/flow-worst.json")).unwrap();
    let one: serde_json::Value =
        serde_json::from_str(include_str!("intents/worst-case/flow-one-row.json")).unwrap();
    // The first stage sends the named flow.
    let mut first = fixture("flow");
    first["title"] = "310 of 1,240 CI runs failed first, a quarter of them".into();
    first["highlight"] = serde_json::json!(["failed first"]);
    // Two sources into one node, the named flow the whole of the first.
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    let rows: Vec<serde_json::Value> = [("Ads", "Signup", 500.0), ("Organic", "Signup", 750.0)]
        .iter()
        .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
        .collect();
    let mut ads = intent("flow", &fields, &rows);
    ads["title"] = "500 of 1,250 signups came from Ads".into();
    ads["highlight"] = serde_json::json!(["Ads", "Signup"]);
    // A big node whose named flow covers most of it, over a node of
    // almost nothing: the first's block, level with its node, would cross
    // the named flow, so it is left to the hover and holds no place; the
    // next one's is written level with its own bar.
    let most_of_a = |rows: &[(&str, &str, f64)]| {
        let rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
            .collect();
        let mut v = intent("flow", &fields, &rows);
        v["title"] = "Most of A went to P".into();
        v["highlight"] = serde_json::json!(["A", "P"]);
        v
    };
    let mut pushed: Vec<serde_json::Value> = [875.0, 880.0, 885.0]
        .iter()
        .map(|&p| {
            most_of_a(&[
                ("A", "P", p),
                ("A", "Q", 120.0),
                ("B", "Q", 5.0),
                ("C", "R", 500.0),
            ])
        })
        .collect();
    let abcd = most_of_a(&[
        ("A", "P", 880.0),
        ("A", "Q", 120.0),
        ("B", "Q", 5.0),
        ("C", "Q", 5.0),
        ("D", "R", 500.0),
    ]);
    pushed.push(abcd.clone());
    for v in [fixture("flow"), worst, one, four_stage_flow(), first, ads]
        .into_iter()
        .chain(pushed)
    {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [
            tiles_engine::MIN_WIDTH,
            300.0,
            320.0,
            345.0,
            380.0,
            420.0,
            460.0,
            540.0,
            640.0,
            900.0,
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let (nodes, ribbons) = flow_parts(&s);
            counts_beside_own_bars(&e, &s, &format!("{width} px"));
            let lines: Vec<&Item> = s
                .items
                .iter()
                .filter(|i| i.text().is_some() && !matches!(i.part, Part::Title | Part::Subtitle))
                .collect();
            let boxes: Vec<skia_safe::Rect> = lines.iter().map(|i| text_box(&e, i)).collect();
            for (i, b) in lines.iter().zip(&boxes) {
                let beside = matches!(
                    i.shape,
                    Shape::Text {
                        anchor: Anchor::Start | Anchor::End,
                        ..
                    }
                );
                assert!(
                    !beside
                        || !ribbons
                            .iter()
                            .any(|r| ACCENT.contains(&r.3.emphasis) && ribbon_crosses(r, b)),
                    "M25: {:?} covers the named flow on a {width} px card",
                    i.text()
                );
            }
            assert!(
                !s.items.iter().any(|i| i.part == Part::Knockout),
                "M25: a patch is cut into a ribbon on a {width} px card"
            );
            // A name cut to nothing but its ellipsis keeps no start: it
            // misses its room and is left to the node's hover.
            assert!(
                !s.items
                    .iter()
                    .any(|i| i.part == Part::AxisLabel && i.text() == Some("…")),
                "M25: a node's name is written as a lone ellipsis on a {width} px card"
            );
            for (i, a) in boxes.iter().enumerate() {
                assert!(
                    a.left >= s.card.left && a.right <= s.card.right,
                    "M25: {:?} runs off a {width} px card",
                    lines[i].text()
                );
                for (name, bar) in &nodes {
                    assert!(
                        !overlaps(a, bar),
                        "M25: {:?} crosses the bar of {name:?} on a {width} px card",
                        lines[i].text()
                    );
                }
                for (j, b) in boxes.iter().enumerate().skip(i + 1) {
                    assert!(
                        !overlaps(a, b),
                        "M25: {:?} and {:?} touch on a {width} px card",
                        lines[i].text(),
                        lines[j].text()
                    );
                }
            }
        }
    }
    // A, whose named flow runs through the middle of its bar, is left to
    // its hover and pushes nothing: B and C, each a sliver under it, write
    // their counts level with their own bars.
    let s = scene_of(&abcd).unwrap();
    let written: Vec<String> = counts_beside_own_bars(&e, &s, "A/B/C/D")
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    for n in ["B", "C", "D"] {
        assert!(
            written.iter().any(|w| w == n),
            "M25: {n}'s count is written: {written:?}"
        );
    }
    assert_hovered(&s, "A", "1,000", "A/B/C/D");
    let v: serde_json::Value =
        serde_json::from_str(include_str!("intents/worst-case/flow-worst.json")).unwrap();
    let s = scene_of(&v).unwrap();
    let (nodes, _) = flow_parts(&s);
    // The middle stage: eight nodes, seven of them a sliver or nothing.
    let column = nodes.iter().map(|n| n.1.left).fold(f32::MIN, f32::max);
    let column = nodes
        .iter()
        .map(|n| n.1.left)
        .filter(|l| *l > nodes[0].1.left && *l < column)
        .fold(f32::MAX, f32::min);
    let mut middle: Vec<skia_safe::Rect> = nodes
        .iter()
        .map(|n| n.1)
        .filter(|r| (r.left - column).abs() < 0.01)
        .collect();
    middle.sort_by(|a, b| a.top.total_cmp(&b.top));
    assert_eq!(middle.len(), 8, "M25: eight nodes in the middle stage");
    let lines: Vec<&Item> = s
        .items
        .iter()
        .filter(|i| matches!(i.part, Part::AxisLabel | Part::Value))
        .collect();
    let boxes: Vec<skia_safe::Rect> = lines.iter().map(|i| text_box(&e, i)).collect();
    for (i, a) in boxes.iter().enumerate() {
        assert!(
            a.left >= s.card.left && a.right <= s.card.right,
            "M25: {:?} stays on the card",
            lines[i].text()
        );
        for (j, b) in boxes.iter().enumerate().skip(i + 1) {
            assert!(
                !overlaps(a, b),
                "M25: {:?} and {:?} touch",
                lines[i].text(),
                lines[j].text()
            );
        }
    }
    // Each node's count sits level with it: the count lines just beside
    // the column, top to bottom, one a node.
    let mut counts: Vec<skia_safe::Rect> = lines
        .iter()
        .zip(&boxes)
        .filter(|(i, b)| {
            i.part == Part::Value
                && ((b.right - column).abs() < 20.0 || (b.left - column).abs() < 20.0)
        })
        .map(|(_, b)| *b)
        .collect();
    counts.sort_by(|a, b| a.top.total_cmp(&b.top));
    assert_eq!(counts.len(), 8, "M25: a count a node");
    let line = boxes[0].height() * 1.6;
    for (node, count) in middle.iter().zip(&counts) {
        if node.height() < line {
            assert!(
                (count.center_y() - node.center_y()).abs() < line,
                "M25: a small node's label beside it: {node:?} {count:?}"
            );
        }
    }
}

#[test]
fn a_flow_sent_no_subtitle_names_its_columns_unless_they_are_from_and_to() {
    // Columns named `from` and `to` say nothing a flow does not: the line
    // reads "runs by stage", never "runs from from to to". Other names are
    // the line, as every form's default subtitle writes them.
    let mut v = fixture("flow");
    v.as_object_mut().unwrap().remove("subtitle");
    let s = scene_of(&v).unwrap();
    assert_eq!(texts(&s, Part::Subtitle), ["runs by stage"]);
    let fields = serde_json::json!({"x": "From", "to": "TO", "y": "runs"});
    let rows = [serde_json::json!({"From": "A", "TO": "B", "runs": 3})];
    let s = scene_of(&intent("flow", &fields, &rows)).unwrap();
    assert_eq!(texts(&s, Part::Subtitle), ["runs by stage"]);
    let s = scene_of(&four_stage_flow()).unwrap();
    assert_eq!(texts(&s, Part::Subtitle), ["n from a to b"]);
}

#[test]
fn m25_a_flow_refuses_rows_it_cannot_draw_in_two_to_four_stages() {
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    let flow = |pairs: &[(&str, &str, f64)]| {
        let rows: Vec<serde_json::Value> = pairs
            .iter()
            .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
            .collect();
        scene_of(&intent("flow", &fields, &rows)).map(|_| ())
    };
    assert!(flow(&[("A", "B", 3.0)]).is_ok(), "M25: two stages draw");
    assert!(
        flow(&[("A", "B", 3.0), ("B", "C", 2.0), ("C", "D", 1.0)]).is_ok(),
        "M25: four stages draw"
    );
    for (pairs, says) in [
        (
            vec![
                ("A", "B", 3.0),
                ("B", "C", 2.0),
                ("C", "D", 1.0),
                ("D", "E", 1.0),
            ],
            "5 stages is more than a flow can draw (4)",
        ),
        (vec![("A", "B", 3.0), ("B", "A", 1.0)], "loop"),
        (
            vec![("A", "B", 3.0), ("B", "C", 2.0), ("A", "C", 1.0)],
            "skips a stage",
        ),
        (vec![("A", "A", 3.0)], "to itself"),
        (vec![("A", "B", -1.0)], "below zero"),
    ] {
        let e = flow(&pairs).unwrap_err().to_string();
        assert!(e.contains(says), "M25: {e}");
    }
    // A node downstream of a loop climbs as fast as the loop's own; the
    // refusal names a node on the loop, where the rows to mend are.
    let e = flow(&[("A", "B", 3.0), ("B", "A", 1.0), ("B", "Z", 2.0)])
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("loop through \"A\"") || e.contains("loop through \"B\""),
        "M25: the loop is named by a node on it: {e}"
    );
    let wide: Vec<(String, f64)> = (0..9).map(|i| (format!("N{i}"), 1.0)).collect();
    let pairs: Vec<(&str, &str, f64)> = wide.iter().map(|(n, v)| ("A", n.as_str(), *v)).collect();
    let e = flow(&pairs).unwrap_err().to_string();
    assert!(e.contains("9 nodes in stage 2"), "M25: {e}");
    // Two rows for one pair of nodes draw as one ribbon, so under two
    // labels the card would write their sum beside one row's label (230
    // retried once, when 200 were): refused, whichever label is named.
    let labelled = serde_json::json!({"x": "a", "to": "b", "y": "n", "label": "p"});
    let rows: Vec<serde_json::Value> = [
        ("Runs", "Passed", 900.0, "passed"),
        ("Runs", "Failed", 300.0, "failed"),
        ("Passed", "Merged", 900.0, "merged"),
        ("Failed", "Merged", 200.0, "retried once"),
        ("Failed", "Merged", 30.0, "retried twice"),
        ("Failed", "Red", 70.0, "stayed red"),
    ]
    .iter()
    .map(|(a, b, n, p)| serde_json::json!({"a": a, "b": b, "n": n, "p": p}))
    .collect();
    for named in ["retried once", "retried twice"] {
        let mut v = intent("flow", &labelled, &rows);
        v["title"] = format!("Most failed runs merged after being {named}").into();
        v["highlight"] = serde_json::json!([named]);
        let e = scene_of(&v).unwrap_err().to_string();
        assert!(
            e.contains("both run from \"Failed\" to \"Merged\"")
                && e.contains("\"retried once\" and \"retried twice\""),
            "M25: two labels on one pair are refused when {named} is named: {e}"
        );
    }
    // Rows for one pair under one label, or none, still sum into one flow.
    let same: Vec<serde_json::Value> = [
        ("Failed", "Merged", 200.0, "retried"),
        ("Failed", "Merged", 30.0, "retried"),
        ("Failed", "Red", 70.0, "stayed red"),
    ]
    .iter()
    .map(|(a, b, n, p)| serde_json::json!({"a": a, "b": b, "n": n, "p": p}))
    .collect();
    let mut v = intent("flow", &labelled, &same);
    v["title"] = "230 failed runs merged after a retry".into();
    v["highlight"] = serde_json::json!(["retried"]);
    let s = scene_of(&v).unwrap();
    assert!(
        s.items.iter().any(|i| i.text() == Some("230 retried")),
        "M25: one label's rows sum into its flow"
    );
}

/// Whether `r` lies wholly within the ribbon, checked along its columns.
#[allow(clippy::many_single_char_names)] // A curve's own terms: x, y, t and u.
fn ribbon_holds(ribbon: &Ribbon<'_>, r: &skia_safe::Rect) -> bool {
    let ((x0, y0), (x1, y1), h, _) = *ribbon;
    let xm = f32::midpoint(x0, x1);
    r.left >= x0
        && r.right <= x1
        && (0..=400).all(|i| {
            #[allow(clippy::cast_precision_loss)] // A step count.
            let t = i as f32 / 400.0;
            let u = 1.0 - t;
            let x = u * u * u * x0 + 3.0 * u * u * t * xm + 3.0 * u * t * t * xm + t * t * t * x1;
            let y = (u * u * u + 3.0 * u * u * t) * y0 + (3.0 * u * t * t + t * t * t) * y1;
            x < r.left || x > r.right || (y <= r.top && r.bottom <= y + h)
        })
}

/// Whether a ribbon, drawn as its path ops trace it, crosses `r`: its top
/// edge eases from (x0, y0) to (x1, y1) along a cubic with both handles
/// at the middle x, and it is `h` thick all the way.
#[allow(clippy::many_single_char_names)] // A curve's own terms: x, y, t and u.
fn ribbon_crosses(ribbon: &Ribbon<'_>, r: &skia_safe::Rect) -> bool {
    let ((x0, y0), (x1, y1), h, _) = *ribbon;
    let xm = f32::midpoint(x0, x1);
    (0..=400).any(|i| {
        #[allow(clippy::cast_precision_loss)] // A step count.
        let t = i as f32 / 400.0;
        let u = 1.0 - t;
        let x = u * u * u * x0 + 3.0 * u * u * t * xm + 3.0 * u * t * t * xm + t * t * t * x1;
        let y = (u * u * u + 3.0 * u * u * t) * y0 + (3.0 * u * t * t + t * t * t) * y1;
        x >= r.left && x <= r.right && y < r.bottom && r.top < y + h
    })
}

/// A named-flow case: its name, intent, the middle stage named flows pass
/// through, and the node left to its hover with its count.
type Case<'a> = (
    &'a str,
    serde_json::Value,
    Option<&'a str>,
    Option<(&'a str, &'a str)>,
);

#[test]
#[allow(clippy::too_many_lines)] // One table of cases, checked in turn.
fn m25_a_middle_stage_writes_on_the_side_its_named_flow_leaves_free() {
    // Each middle stage writes on the side of its bars where no named
    // flow runs: left where the named flow leaves it, right where it
    // reaches it. Where named flows run on both sides it takes the gap
    // before the next stage, which no other stage's labels share. No
    // label line, of any stage, ever covers a named flow, and no patch is
    // cut into one.
    let e = engine();
    let four = |title: &str, named: &[&str]| {
        let mut v = four_stage_flow();
        v["title"] = title.into();
        v["highlight"] = serde_json::json!(named);
        v
    };
    let mut enters = fixture("flow");
    enters["title"] = "310 of 1,240 CI runs failed first, a quarter of them".into();
    enters["highlight"] = serde_json::json!(["failed first"]);
    // The first stage sends the named flow from the middle of its node,
    // level with where its label would centre.
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    let rows: Vec<serde_json::Value> = [
        ("Visitors", "Left at once", 1_500.0),
        ("Visitors", "Started a trial", 1_140.0),
        ("Visitors", "Bounced later", 1_500.0),
    ]
    .iter()
    .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
    .collect();
    let mut two = intent("flow", &fields, &rows);
    two["title"] = "1,140 of 4,140 Visitors Started a trial".into();
    two["highlight"] = serde_json::json!(["Visitors", "Started a trial"]);
    // (case, intent, a middle stage the named flow passes through, a node
    // whose label level with it crosses a named flow, with its count)
    let cases: Vec<Case<'_>> = vec![
        (
            "three stages, named flow leaves the middle",
            fixture("flow"),
            None,
            None,
        ),
        (
            "three stages, named flow enters the middle",
            enters,
            None,
            None,
        ),
        (
            "two stages, named flow through the middle of the first node",
            two,
            None,
            Some(("Visitors", "4,140")),
        ),
        (
            "four stages, named flow enters the first middle",
            four(
                "4.57M website visitors signed up for a trial",
                &["Website visitors", "Signed up for a trial"],
            ),
            None,
            None,
        ),
        (
            "four stages, named flow from the first stage through the first middle",
            four(
                "4.57M website visitors signed up for a trial and 3.46M activated a workspace",
                &[
                    "Website visitors",
                    "Signed up for a trial",
                    "Activated a workspace",
                ],
            ),
            Some("Signed up for a trial"),
            Some(("Signed up for a trial", "4.57M")),
        ),
        (
            "four stages, named flow from one middle to the next",
            four(
                "3.46M who signed up for a trial activated a workspace",
                &["Signed up for a trial", "Activated a workspace"],
            ),
            None,
            None,
        ),
        (
            "four stages, named flow through the second middle",
            four(
                "1.23M who signed up for a trial activated a workspace and paid for a plan",
                &[
                    "Signed up for a trial",
                    "Activated a workspace",
                    "Paid for a plan",
                ],
            ),
            Some("Activated a workspace"),
            Some(("Activated a workspace", "3.46M")),
        ),
        (
            "four stages, named flow through the first middle and out of its foot",
            four(
                "1.11M website visitors signed up for a trial and never came back",
                &[
                    "Website visitors",
                    "Signed up for a trial",
                    "Never came back",
                ],
            ),
            Some("Signed up for a trial"),
            None,
        ),
    ];
    for (case, v, through, hovered) in &cases {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [
            tiles_engine::MIN_WIDTH,
            300.0,
            345.0,
            420.0,
            460.0,
            540.0,
            640.0,
            800.0,
            900.0,
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let (nodes, ribbons) = flow_parts(&s);
            let named: Vec<&Ribbon<'_>> = ribbons
                .iter()
                .filter(|r| ACCENT.contains(&r.3.emphasis))
                .collect();
            assert!(!named.is_empty(), "M25 {case}: a named flow at {width} px");
            let lines: Vec<&Item> = s
                .items
                .iter()
                .filter(|i| {
                    matches!(i.part, Part::AxisLabel | Part::Value)
                        && !matches!(
                            i.shape,
                            Shape::Text {
                                anchor: Anchor::Middle,
                                ..
                            }
                        )
                })
                .collect();
            let through_bar = through.and_then(|t| nodes.iter().find(|n| n.0 == t).map(|n| n.1));
            assert!(
                !s.items.iter().any(|i| i.part == Part::Knockout),
                "M25 {case}: a patch is cut into a ribbon at {width} px"
            );
            for i in &lines {
                let b = text_box(&e, i);
                assert!(
                    !named.iter().any(|r| ribbon_crosses(r, &b)),
                    "M25 {case}: {:?} covers the named flow at {width} px",
                    i.text()
                );
            }
            let counts = counts_beside_own_bars(&e, &s, &format!("{case} at {width} px"));
            if let (Some(t), Some(bar)) = (through, through_bar) {
                assert!(
                    counts
                        .iter()
                        .filter(|(n, _)| n == *t)
                        .all(|(_, b)| b.left >= bar.right),
                    "M25 {case}: the stage both named flows pass writes right of its bars at {width} px"
                );
            }
            // From 800 px each node writes its count and share, but for one
            // whose label, level with it, would cross a named flow: that one
            // is left to its hover.
            if width >= 800.0 {
                let values: Vec<&str> = lines
                    .iter()
                    .filter(|i| i.part == Part::Value)
                    .filter_map(|i| i.text())
                    .collect();
                let written: Vec<&str> = counts.iter().map(|(n, _)| n.as_str()).collect();
                assert!(
                    nodes.iter().all(|(n, _)| {
                        hovered.is_some_and(|h| h.0 == n) || written.contains(&n.as_str())
                    }) && values.iter().all(|t| t.contains(" · ")),
                    "M25 {case}: each node's count and share at {width} px: {values:?}"
                );
                if let Some((name, count)) = hovered {
                    assert_hovered(&s, name, count, &format!("{case} at {width} px"));
                }
            }
        }
    }
    // Moving the first middle stage right leaves the second its own gap,
    // not half of the one the first now takes.
    let s = e
        .scene(
            &tiles_intent::parse(
                &cases
                    .iter()
                    .find(|c| c.0 == "four stages, named flow enters the first middle")
                    .unwrap()
                    .1
                    .to_string(),
            )
            .unwrap(),
            &Options {
                width: 800.0,
                ..Options::default()
            },
        )
        .unwrap();
    let names: Vec<&str> = s
        .items
        .iter()
        .filter(|i| i.part == Part::AxisLabel)
        .filter_map(Item::text)
        .collect();
    for name in ["Activated a workspace", "Never came back"] {
        assert!(
            names.contains(&name),
            "M25: {name} whole at 800 px: {names:?}"
        );
    }
    // A fifth stage is refused, not drawn.
    let mut five = four_stage_flow();
    five["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"a": "Paid for a plan", "b": "Renewed", "n": 1_000_000.0}));
    let err = scene_of(&five).unwrap_err().to_string();
    assert!(
        err.contains("5 stages is more than a flow can draw (4)"),
        "M25: {err}"
    );
}

#[test]
fn m25_no_part_of_a_label_line_covers_the_named_flow() {
    // Two shapes the other sweeps do not draw: a count line alone, under a
    // name line that clears it, would cross the named flow leaving its
    // node; and a long count line whose ends clear the named flow while a
    // steep, thin named ribbon passes under its middle. Neither line may be
    // written over the named flow.
    let e = engine();
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    let flow = |title: &str, highlight: &[&str], rows: &[(&str, &str, f64)]| {
        let rows: Vec<serde_json::Value> = rows
            .iter()
            .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n}))
            .collect();
        let mut v = intent("flow", &fields, &rows);
        v["title"] = title.into();
        v["highlight"] = serde_json::json!(highlight);
        v
    };
    let cases = [
        (
            "a count line alone",
            flow(
                "100 of 213 Sign-ups Paid now",
                &["Sign-ups", "Paid now"],
                &[
                    ("Sign-ups", "Left now", 13.0),
                    ("Sign-ups", "Kept", 100.0),
                    ("Sign-ups", "Paid now", 100.0),
                ],
            ),
        ),
        (
            "a crossing under the middle of a line",
            flow(
                "25,119 from Organic web traffic Opened a free trial",
                &["Organic web traffic", "Opened a free trial"],
                &[
                    ("Mail", "Opened a free trial", 3_162.0),
                    ("Partners", "Booked a demo first", 6_310.0),
                    ("Organic web traffic", "Opened a free trial", 25_119.0),
                    ("Booked a demo first", "Paid now", 79.0),
                    ("Opened a free trial", "Paid now", 316_228.0),
                ],
            ),
        ),
    ];
    for (case, v) in &cases {
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for width in [
            tiles_engine::MIN_WIDTH,
            300.0,
            345.0,
            420.0,
            448.0,
            460.0,
            504.0,
            640.0,
            800.0,
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let (_, ribbons) = flow_parts(&s);
            let named: Vec<&Ribbon<'_>> = ribbons
                .iter()
                .filter(|r| ACCENT.contains(&r.3.emphasis))
                .collect();
            assert!(!named.is_empty(), "M25 {case}: a named flow at {width} px");
            for i in s.items.iter().filter(|i| {
                matches!(i.part, Part::AxisLabel | Part::Value)
                    && !matches!(
                        i.shape,
                        Shape::Text {
                            anchor: Anchor::Middle,
                            ..
                        }
                    )
            }) {
                let b = text_box(&e, i);
                assert!(
                    !named.iter().any(|r| ribbon_crosses(r, &b)),
                    "M25 {case}: {:?} covers the named flow at {width} px",
                    i.text()
                );
            }
        }
    }
}

#[test]
fn m25_a_focused_flow_is_painted_under_every_label_it_meets() {
    // Focusing "passed first" on the pane paints that ribbon over the rest
    // (ADR-078, ADR-169 Focus). The node labels were placed clear of the
    // call's named flow only, so "CI runs" and "Passed first try" sit on
    // the focused ribbon; each must stay painted over it, in the same place
    // as without the focus, and no hover target may move. Each must also
    // still read there, in every theme: at least WCAG's 3:1 (SC 1.4.3, the
    // least for any text) against the ribbon, and against the card too
    // where it runs off the ribbon, not the muted ink's 1.3:1 on the accent.
    const READS: f32 = 3.0;
    let e = engine();
    let v = fixture("flow");
    let call = tiles_intent::parse(&v.to_string()).unwrap();
    let focus = focused(&v, "passed first");
    let texts_of = |s: &Scene| -> Vec<(Part, Shape)> {
        s.items
            .iter()
            .filter(|i| matches!(i.part, Part::AxisLabel | Part::Value))
            .map(|i| (i.part, i.shape.clone()))
            .collect()
    };
    let widths = [tiles_engine::MIN_WIDTH, 360.0, 448.0, 640.0];
    for (&theme, width) in Theme::all()
        .iter()
        .flat_map(|t| widths.iter().map(move |&w| (t, w)))
    {
        let opts = Options {
            width,
            theme,
            ..Options::default()
        };
        let card = e.tokens().palette(theme).card;
        let before = e.scene(&call, &opts).unwrap();
        let after = e.scene(&focus, &opts).unwrap();
        let (_, ribbons) = flow_parts(&after);
        let lifted: Vec<&Ribbon<'_>> = ribbons.iter().filter(|r| r.3.lifted).collect();
        assert_eq!(
            lifted.len(),
            1,
            "M25: the focused flow is lifted at {width} px"
        );
        let index = |item: &Item| {
            after
                .items
                .iter()
                .position(|i| std::ptr::eq(i, item))
                .unwrap()
        };
        let mut met = 0;
        for i in after
            .items
            .iter()
            .filter(|i| matches!(i.part, Part::AxisLabel | Part::Value))
        {
            let b = text_box(&e, i);
            for r in lifted.iter().filter(|r| ribbon_crosses(r, &b)) {
                met += 1;
                assert!(
                    i.lifted && index(i) > index(r.3),
                    "M25: {:?} is painted over the focused flow at {width} px",
                    i.text()
                );
                let on = i.color.contrast(r.3.color);
                assert!(
                    on >= READS,
                    "M25: {:?} reads {on:.2}:1 on the focused flow at {width} px in {theme:?}",
                    i.text()
                );
                let beside_card = !matches!(
                    i.shape,
                    Shape::Text {
                        anchor: Anchor::Middle,
                        ..
                    }
                );
                if beside_card && !ribbon_holds(r, &b) {
                    let off = i.color.contrast(card);
                    assert!(
                        off >= READS,
                        "M25: {:?} reads {off:.2}:1 on the card beside the focused flow at {width} px in {theme:?}",
                        i.text()
                    );
                }
            }
        }
        assert!(met > 0, "M25: a label meets the focused flow at {width} px");
        let (was, now) = (texts_of(&before), texts_of(&after));
        let kept: Vec<_> = now.iter().filter(|t| was.contains(t)).cloned().collect();
        assert_eq!(kept, was, "M25: a focus moves no text at {width} px");
        for (_, shape) in now.iter().filter(|t| !was.contains(t)) {
            assert!(
                matches!(shape, Shape::Text { text, anchor: Anchor::Middle, .. } if text.ends_with(" passed first")),
                "M25: a focus writes only its own flow's count at {width} px, not {shape:?}"
            );
        }
        assert_eq!(
            hit_map(&before, 2.0),
            hit_map(&after, 2.0),
            "M25: a focus moves no hover target at {width} px"
        );
    }
}

/// Checks, at a device scale, that no device pixel of a grey flow's hover
/// target lies on a named ribbon's drawn outline, so a pointer on the named
/// flow never reports a grey row.
fn assert_pointer_on_named_flow_reports_it(s: &Scene, scale: f32, at: &str) {
    let (_, ribbons) = flow_parts(s);
    let named_paths: Vec<skia_safe::Path> = ribbons
        .iter()
        .filter(|r| ACCENT.contains(&r.3.emphasis))
        .map(|r| {
            let Shape::Path { ops } = &r.3.shape else {
                unreachable!("a ribbon is a path")
            };
            let mut path = skia_safe::PathBuilder::new();
            for op in ops {
                match *op {
                    PathOp::Move(x, y) => path.move_to((x, y)),
                    PathOp::Line(x, y) => path.line_to((x, y)),
                    PathOp::Cubic(a, b, c) => path.cubic_to(a, b, c),
                    PathOp::Close => path.close(),
                    PathOp::Arc { .. } => panic!("M25: a ribbon has no arc"),
                };
            }
            path.detach()
        })
        .collect();
    let grey_tips: Vec<&str> = s
        .items
        .iter()
        .filter(|i| i.part == Part::Hit && !i.highlighted)
        .filter_map(|i| i.tip.as_deref())
        .collect();
    let hits = hit_map(s, scale);
    for grey in hits.iter().filter(|h| grey_tips.contains(&h.tip.as_str())) {
        for y in grey.top..grey.bottom {
            for x in grey.left..grey.right {
                #[allow(clippy::cast_precision_loss)] // Test coordinates.
                let centre = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                assert!(
                    !named_paths.iter().any(|p| p.contains(centre)),
                    "M25: the grey flow {:?} has no hover target on the named flow's ribbon ({at}, scale {scale}, {x}, {y})",
                    grey.tip
                );
            }
        }
    }
}

/// Checks a flow scene's named ribbon against every grey one it crosses:
/// drawn over it, and answering hover on every pixel row of the crossing,
/// while every grey flow still answers hover somewhere.
fn assert_named_flow_wins_crossings(s: &Scene, at: &str) {
    let (_, ribbons) = flow_parts(s);
    let index = |r: &Ribbon<'_>| s.items.iter().position(|i| std::ptr::eq(i, r.3)).unwrap();
    let named_tip = s
        .items
        .iter()
        .find(|i| i.part == Part::Hit && i.highlighted)
        .and_then(|i| i.tip.clone())
        .expect("M25: the named flow answers hover");
    let hits = hit_map(s, 1.0);
    let greys: Vec<&Ribbon<'_>> = ribbons
        .iter()
        .filter(|r| r.3.emphasis == Emphasis::Track)
        .collect();
    let grey_tips: Vec<&str> = s
        .items
        .iter()
        .filter(|i| i.part == Part::Hit && !i.highlighted)
        .filter_map(|i| i.tip.as_deref())
        .collect();
    assert_eq!(
        grey_tips.len(),
        greys.len(),
        "M25: every grey flow has a hover target ({at})"
    );
    for &tip in &grey_tips {
        assert!(
            hits.iter().filter(|h| h.tip == tip).any(|h| {
                let centre = (
                    i32::midpoint(h.left, h.right),
                    i32::midpoint(h.top, h.bottom),
                );
                hit_at(&hits, centre.0, centre.1).is_some_and(|under| under.tip == tip)
            }),
            "M25: the grey flow {tip:?} answers hover somewhere ({at})"
        );
    }
    assert_pointer_on_named_flow_reports_it(s, 1.0, at);
    assert_pointer_on_named_flow_reports_it(s, 2.0, at);
    let mut crossings = 0;
    for named in ribbons.iter().filter(|r| ACCENT.contains(&r.3.emphasis)) {
        for grey in &greys {
            let same_gap = (named.0.0 - grey.0.0).abs() < 0.5 && (named.1.0 - grey.1.0).abs() < 0.5;
            if !same_gap || (grey.0.1 < named.0.1) == (grey.1.1 < named.1.1) {
                continue;
            }
            crossings += 1;
            assert!(
                index(named) > index(grey),
                "M25: the named flow is drawn over a grey one it crosses ({at})"
            );
            let mid = |r: &Ribbon<'_>| f32::midpoint(r.0.1, r.1.1);
            let top = mid(named).max(mid(grey));
            let bottom = (mid(named) + named.2).min(mid(grey) + grey.2);
            assert!(top < bottom, "M25: the two meet mid-gap");
            #[allow(clippy::cast_possible_truncation)] // Test coordinates.
            let (column, rows) = (
                f32::midpoint(named.0.0, named.1.0) as i32,
                top.ceil() as i32..bottom.floor() as i32,
            );
            assert!(!rows.is_empty(), "M25: the crossing spans a pixel row");
            for row in rows {
                let hit = hit_at(&hits, column, row).expect("M25: the crossing answers hover");
                assert_eq!(
                    hit.tip, named_tip,
                    "M25: a hover where a grey flow crosses the named one reports the named one ({at}, y {row})"
                );
            }
        }
    }
    assert!(
        crossings > 0,
        "M25: a grey flow crosses the named one ({at})"
    );
}

#[test]
fn m25_the_named_flow_is_drawn_and_hovered_over_a_grey_ribbon_it_crosses() {
    // A grey flow that leaves above the named one and arrives below it
    // crosses it mid-gap; the named flow stays whole in the accent there,
    // and a hover anywhere on the crossing reports it, even where the grey
    // flow is the thinner, while the grey flow still answers hover
    // somewhere along its ribbon.
    let engine = engine();
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n"});
    for (case, counts) in [
        ("equal", [100.0, 100.0, 100.0, 100.0]),
        ("thinner grey", [100.0, 100.0, 50.0, 150.0]),
    ] {
        let rows: Vec<serde_json::Value> = [("A", "P"), ("A", "Q"), ("B", "P"), ("B", "Q")]
            .iter()
            .zip(counts)
            .map(|((from, to), n)| serde_json::json!({"a": from, "b": to, "n": n}))
            .collect();
        let mut v = intent("flow", &fields, &rows);
        v["title"] = "100 went from A to Q".into();
        v["highlight"] = serde_json::json!(["A", "Q"]);
        let intent = tiles_intent::parse(&v.to_string()).unwrap();
        for (look, theme) in [("light", light()), ("dark", dark())] {
            for width in [
                tiles_engine::MIN_WIDTH,
                300.0,
                320.0,
                345.0,
                380.0,
                420.0,
                460.0,
                540.0,
                640.0,
                900.0,
            ] {
                let scene = engine
                    .scene(
                        &intent,
                        &Options {
                            width,
                            theme,
                            ..Options::default()
                        },
                    )
                    .unwrap();
                assert_named_flow_wins_crossings(&scene, &format!("{case}, {look}, {width} px"));
            }
        }
    }
}

/// A flow intent from `(from, to, count)` rows, each flow labelled
/// `from-to`, naming the flow `named` if there is one.
fn labelled_flow(links: &[(String, String, f64)], named: Option<&str>) -> tiles_intent::Intent {
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n", "label": "path"});
    let rows: Vec<serde_json::Value> = links
        .iter()
        .map(|(a, b, n)| serde_json::json!({"a": a, "b": b, "n": n, "path": format!("{a}-{b}")}))
        .collect();
    let mut v = intent("flow", &fields, &rows);
    if let Some(named) = named {
        v["highlight"] = serde_json::json!([named]);
    }
    tiles_intent::parse(&v.to_string()).unwrap()
}

/// A seeded flow of two to four stages, mostly four, of up to four nodes
/// each, every node past the first stage fed from the one before, with
/// counts across four orders of magnitude.
fn generated_flow(rng: &mut Rng) -> (usize, Vec<(String, String, f64)>) {
    let stages = [2, 3, 4, 4, 4][rng.below(5)];
    let sizes: Vec<usize> = (0..stages).map(|_| 1 + rng.below(4)).collect();
    let mut links: Vec<(String, String, f64)> = Vec::new();
    for s in 1..stages {
        for i in 0..sizes[s] {
            let first = rng.below(sizes[s - 1]);
            for j in 0..sizes[s - 1] {
                if j == first || rng.below(3) == 0 {
                    #[allow(clippy::cast_precision_loss)] // A small draw.
                    let n = 10f64.powf(4.0 * rng.below(1000) as f64 / 1000.0).round();
                    links.push((format!("S{}N{j}", s - 1), format!("S{s}N{i}"), n));
                }
            }
        }
    }
    (stages, links)
}

#[test]
fn m25_a_thin_grey_flow_beside_a_steep_named_one_answers_hover_off_it() {
    // On a narrow four-stage card the named flow drops steeply beside a
    // thin grey one that shares its node; the grey flow's target is
    // narrowed and trimmed off the named ribbon rather than kept whole on
    // it, and still answers hover beside it.
    let e = engine();
    let links: Vec<(String, String, f64)> = [
        ("Visits", "Tried", 1000.0),
        ("Visits", "Browsed", 9000.0),
        ("Browsed", "Left", 9000.0),
        ("Tried", "Asked", 200.0),
        ("Tried", "Bought", 800.0),
        ("Left", "Gone", 9000.0),
        ("Asked", "Kept", 200.0),
        ("Bought", "Kept", 800.0),
    ]
    .iter()
    .map(|(a, b, n)| ((*a).to_string(), (*b).to_string(), *n))
    .collect();
    let intent = labelled_flow(&links, Some("Tried-Bought"));
    for width in [280.0, 320.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        for scale in [1.0, 2.0] {
            assert_pointer_on_named_flow_reports_it(
                &s,
                scale,
                &format!("Visits/Tried, {width} px"),
            );
        }
        assert!(
            s.items.iter().any(|i| i.part == Part::Hit
                && i.tip
                    .as_deref()
                    .is_some_and(|t| t.contains("a: Tried\nb: Asked"))),
            "M25: the thin grey flow beside the named one keeps a hover target ({width} px)"
        );
    }
}

#[test]
fn m25_a_grey_flow_answers_hover_at_its_middle_where_no_flow_is_named() {
    // ADR-169: each ribbon carries its row through a target at its middle.
    // With no flow named nothing moves it, so on seeded flows every grey
    // target is centred on its gap's midpoint.
    let e = engine();
    let mut rng = Rng(0x6d69_6464_6c65);
    for case in 0..60 {
        let (stages, links) = generated_flow(&mut rng);
        let intent = labelled_flow(&links, None);
        for width in [280.0, 400.0, 640.0] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            let (_, ribbons) = flow_parts(&s);
            let mids: Vec<f32> = ribbons
                .iter()
                .map(|r| f32::midpoint(r.0.0, r.1.0))
                .collect();
            let targets: Vec<skia_safe::Rect> = s
                .items
                .iter()
                .filter(|i| i.part == Part::Hit)
                .map(rect)
                .collect();
            assert_eq!(
                targets.len(),
                ribbons.len(),
                "M25: every ribbon has a hover target (case {case}, {stages} stages, {width} px)"
            );
            for t in targets {
                assert!(
                    mids.iter().any(|m| (t.center_x() - m).abs() < 0.01),
                    "M25: a grey target at x {}..{} sits at its gap's middle (case {case}, {stages} stages, {width} px)",
                    t.left,
                    t.right
                );
            }
        }
    }
}

#[test]
fn m25_no_grey_flow_answers_hover_on_the_named_flow_in_generated_flows() {
    // Seeded two- to four-stage flows, mostly four, with counts across four
    // orders of magnitude, one flow named, at card widths from the narrowest up: no
    // grey flow's hover target reaches a pixel of the named ribbon.
    let e = engine();
    let mut rng = Rng(0x666c_6f77_6869_7473);
    let widths = [
        280.0, 280.0, 300.0, 320.0, 320.0, 345.0, 380.0, 420.0, 540.0, 640.0, 900.0,
    ];
    for case in 0..150 {
        let (stages, links) = generated_flow(&mut rng);
        let (a, b, _) = &links[rng.below(links.len())];
        let intent = labelled_flow(&links, Some(&format!("{a}-{b}")));
        for width in [
            widths[rng.below(widths.len())],
            widths[rng.below(widths.len())],
        ] {
            let s = e
                .scene(
                    &intent,
                    &Options {
                        width,
                        ..Options::default()
                    },
                )
                .unwrap();
            for scale in [1.0, 2.0] {
                assert_pointer_on_named_flow_reports_it(
                    &s,
                    scale,
                    &format!("case {case}, {stages} stages, {a}-{b} named, {width} px"),
                );
            }
        }
    }
}

#[test]
fn m25_a_middle_stage_beside_no_named_flow_writes_left_where_its_labels_fit_whole() {
    // With no flow named, a middle stage writes left of its bars where
    // every name, count and share then fits whole, leaving the gap before
    // the next stage to its ribbons.
    let e = engine();
    let mut v = fixture("flow");
    v.as_object_mut().unwrap().remove("highlight");
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [640.0, 900.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let (nodes, _) = flow_parts(&s);
        for name in ["Passed first try", "Failed first try"] {
            let bar = nodes
                .iter()
                .find(|n| n.0 == name)
                .unwrap_or_else(|| panic!("M25: no node {name}"))
                .1;
            let label = s
                .items
                .iter()
                .find(|i| i.part == Part::AxisLabel && i.text() == Some(name))
                .unwrap_or_else(|| panic!("M25: {name} written whole at {width} px"));
            let b = text_box(&e, label);
            assert!(
                b.right <= bar.left,
                "M25: {name} writes left of its bar at {width} px: {b:?} {bar:?}"
            );
        }
    }
}

#[test]
fn m25_named_counts_keep_clear_of_every_other_line() {
    // Two named flows cross at the middle of one gap, so their counts'
    // first place is the same: the second is moved along its ribbon or
    // left out, never written over the first or over a node's label.
    let e = engine();
    let fields = serde_json::json!({"x": "a", "to": "b", "y": "n", "label": "p"});
    let rows: Vec<serde_json::Value> = [
        ("North", "Kept", 300.0, "north kept"),
        ("North", "Moved", 300.0, "north moved"),
        ("South", "Kept", 300.0, "south kept"),
        ("South", "Moved", 300.0, "south moved"),
    ]
    .iter()
    .map(|(a, b, n, p)| serde_json::json!({"a": a, "b": b, "n": n, "p": p}))
    .collect();
    let mut v = intent("flow", &fields, &rows);
    v["title"] = "300 north moved and 300 south kept, so the two sites swapped".into();
    v["highlight"] = serde_json::json!(["north moved", "south kept"]);
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    for width in [tiles_engine::MIN_WIDTH, 420.0, 504.0, 640.0, 900.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let lines: Vec<&Item> = s
            .items
            .iter()
            .filter(|i| matches!(i.part, Part::AxisLabel | Part::Value))
            .collect();
        let counts: Vec<&&Item> = lines
            .iter()
            .filter(|i| {
                matches!(
                    i.shape,
                    Shape::Text {
                        anchor: Anchor::Middle,
                        ..
                    }
                )
            })
            .collect();
        if width >= 640.0 {
            assert_eq!(
                counts.len(),
                2,
                "M25: both named counts drawn at {width} px: {:?}",
                counts.iter().map(|i| i.text()).collect::<Vec<_>>()
            );
        }
        for count in &counts {
            let a = text_box(&e, count);
            for other in &lines {
                if std::ptr::eq(**count, *other) {
                    continue;
                }
                assert!(
                    !overlaps(&a, &text_box(&e, other)),
                    "M25: {:?} is written over {:?} at {width} px",
                    count.text(),
                    other.text()
                );
            }
        }
    }
}

#[test]
fn m25_every_node_of_four_stages_keeps_its_count_and_share() {
    // 12,222,211 visitors: shares of the first stage, worked from the
    // rows, for each node from the first stage to the last.
    let s = scene_of(&four_stage_flow()).unwrap();
    let values: Vec<&str> = s
        .items
        .iter()
        .filter(|i| i.part == Part::Value)
        .filter_map(Item::text)
        .collect();
    for share in ["100%", "37%", "63%", "28%", "9%", "10%", "18%"] {
        assert!(
            values.iter().any(|t| t.ends_with(&format!(" · {share}"))),
            "M25: a node's count and its share {share}: {values:?}"
        );
    }
    assert_eq!(values.len(), 7, "M25: a count and share a node: {values:?}");
}

#[test]
fn m25_a_count_under_a_thousand_keeps_its_full_form_beside_compact_ones() {
    // The fixture's nodes: 1,240 runs split 930 and 310, which end as
    // 1,142 merged and 98 red, 212 of them passing on retry. On a card
    // too narrow for the full counts, the counts of a thousand and over
    // step to K as the headline writes them, and the rest read as the
    // title writes 212.
    let e = engine();
    let intent = tiles_intent::parse(&fixture("flow").to_string()).unwrap();
    for width in [420.0, 460.0, 480.0, 504.0] {
        let s = e
            .scene(
                &intent,
                &Options {
                    width,
                    ..Options::default()
                },
            )
            .unwrap();
        let values: Vec<&str> = s
            .items
            .iter()
            .filter(|i| i.part == Part::Value)
            .filter_map(Item::text)
            .collect();
        assert!(
            values.iter().any(|t| t.starts_with("1.24K")),
            "M25: the compact form on a {width} px card: {values:?}"
        );
        assert!(
            !values.iter().any(|t| t.starts_with("0.")),
            "M25: no count under a thousand in K on a {width} px card: {values:?}"
        );
        for count in ["930", "310", "98"] {
            assert!(
                values
                    .iter()
                    .any(|t| *t == count || t.starts_with(&format!("{count} · "))),
                "M25: {count} in full on a {width} px card: {values:?}"
            );
        }
        if let Some(named) = values.iter().find(|t| t.ends_with("passed on retry")) {
            assert_eq!(*named, "212 passed on retry", "M25: {width} px");
        }
    }
}

#[test]
fn m25_a_flow_mended_as_a_user_sends_it_keeps_what_its_title_names() {
    // The user route mends the intent before it draws: a highlight the
    // title does not name as written would be dropped there and nowhere
    // else, so each flow fixture is drawn mended too.
    let e = engine();
    for (v, named) in [
        (fixture("flow"), Emphasis::Accent),
        (
            serde_json::from_str::<serde_json::Value>(include_str!(
                "intents/worst-case/flow-worst.json"
            ))
            .unwrap(),
            Emphasis::Bad,
        ),
    ] {
        let sent = v["highlight"].clone();
        let mut intent = tiles_intent::parse(&v.to_string()).unwrap();
        e.mend(&mut intent);
        assert_eq!(
            serde_json::to_value(&intent.highlight).unwrap(),
            sent,
            "M25: mend keeps the highlight the title names"
        );
        let s = e
            .scene(&intent, &Options::default())
            .expect("a mended flow draws");
        assert!(
            s.marks().any(|m| m.emphasis == named),
            "M25: the mended flow still draws what it names in the accent"
        );
    }
}

// ADR-257: a bar-line's line writes its key values only, end names dodge
// round the named line's, and rates take one decimal.

/// The points of a bar-line's line, left to right, and the point each of
/// its written values (the `%` values) stands over.
fn key_written(e: &Engine, v: &serde_json::Value) -> (usize, Vec<usize>) {
    let (points, labels) = line_values(e, v, 640.0);
    let mut at: Vec<usize> = labels.iter().map(|(i, _)| *i).collect();
    at.sort_unstable();
    (points.len(), at)
}

#[test]
fn adr257_a_bar_lines_line_writes_its_value_only_at_its_key_points() {
    let e = engine();
    let v = fixture("bar-line-combo");
    let rates: Vec<f64> = bar_line_rows(&v)
        .iter()
        .map(|r| r["contact rate"].as_f64().unwrap())
        .collect();
    let lowest = (0..rates.len())
        .min_by(|a, b| rates[*a].total_cmp(&rates[*b]))
        .unwrap();
    let highest = (0..rates.len())
        .max_by(|a, b| rates[*a].total_cmp(&rates[*b]))
        .unwrap();
    let last = rates.len() - 1;
    let key = [0, highest, lowest, last];
    let (n, written) = key_written(&e, &v);
    assert_eq!(n, rates.len(), "ADR-257: every point keeps its dot");
    assert!(
        written.iter().all(|i| key.contains(i)),
        "ADR-257: the line writes its first, last, lowest and highest values only, \
         not {written:?} (keys {key:?})"
    );
    for k in [last, lowest] {
        assert!(
            written.contains(&k),
            "ADR-257: the last and the lowest value are written: {written:?}"
        );
    }
    // A named category's point is a key point too.
    let mut named = v.clone();
    named["highlight"] = serde_json::json!(["2026-06"]);
    let (_, written) = key_written(&e, &named);
    assert!(
        written.contains(&5) && written.contains(&last),
        "ADR-257: the named point and the last are written: {written:?}"
    );
    assert!(
        written.iter().all(|i| key.contains(i) || *i == 5),
        "ADR-257: besides the named point only the key points: {written:?}"
    );
    // Every point still answers hover with its value.
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let s = e.scene(&intent, &Options::default()).unwrap();
    let tips = s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }) && m.tip.is_some())
        .count();
    assert_eq!(tips, rates.len(), "ADR-257: every point keeps its hover");
}

/// A percent value's decimals: the digits after its point.
fn decimals_of(text: &str) -> usize {
    let number = text
        .trim_end_matches('%')
        .trim_start_matches(['+', '\u{2212}', '-']);
    number.split_once('.').map_or(0, |(_, d)| d.len())
}

#[test]
fn t6_a_rate_written_on_a_chart_takes_one_decimal() {
    let e = engine();
    // The line's values and the rate in each point's hover.
    let v = fixture("bar-line-combo");
    let intent = tiles_intent::parse(&v.to_string()).unwrap();
    let s = e.scene(&intent, &Options::default()).unwrap();
    let rates: Vec<String> = s
        .part(Part::Value)
        .filter_map(|t| t.text().map(String::from))
        .filter(|t| t.ends_with('%'))
        .collect();
    assert!(!rates.is_empty(), "T6: the card writes its rates");
    assert!(
        rates.iter().all(|t| decimals_of(t) <= 1),
        "T6: a rate on a mark takes one decimal at most: {rates:?}"
    );
    assert!(
        rates.contains(&"4.3%".to_string()),
        "T6: 4.26% reads 4.3%: {rates:?}"
    );
    for m in s
        .marks()
        .filter(|m| matches!(m.shape, Shape::Circle { .. }))
    {
        let tip = m.tip.clone().unwrap_or_default();
        for word in tip.split_whitespace().filter(|w| w.ends_with('%')) {
            assert!(decimals_of(word) <= 1, "T6: the hover's rate {tip:?}");
        }
    }
    // Columns of rates over 1%: one decimal; whole rates stay whole.
    let columns = |values: &[f64]| {
        let rows: Vec<serde_json::Value> = values
            .iter()
            .zip(["North", "South", "East", "West"])
            .map(|(v, r)| serde_json::json!({"region": r, "rate": v}))
            .collect();
        let v = serde_json::json!({
            "v": 1,
            "form": "column",
            "title": "Conversion by region",
            "claim": {"kind": "compare", "tone": "neutral"},
            "fields": {"x": "region", "y": "rate"},
            "unit": "percent",
            "data": {"rows": rows}
        });
        let mut t = texts(&scene_of(&v).unwrap(), Part::Value);
        t.sort();
        t
    };
    assert_eq!(
        columns(&[11.83, 12.41, 12.07, 11.62]),
        ["11.6%", "11.8%", "12.1%", "12.4%"],
        "T6: rates written to one decimal"
    );
    assert_eq!(
        columns(&[31.0, 45.0, 28.0, 39.0]),
        ["28%", "31%", "39%", "45%"],
        "T6: whole rates stay whole"
    );
    // Rates all under 1% keep the decimals that tell them apart: a call's
    // own rows that low are refused as fractions, so `format.rs` checks it.
}

/// Three tiers of a rate over six months, Self-serve named, Managed's end
/// at `managed_end`.
fn three_tiers(managed_end: f64) -> serde_json::Value {
    let months = ["Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let tiers = [
        ("Self-serve", [11.2, 10.9, 10.5, 10.2, 9.9, 9.6]),
        ("Managed", [12.4, 12.0, 11.5, 11.0, 10.5, managed_end]),
        ("Enterprise", [14.8, 15.1, 15.3, 15.6, 15.8, 16.0]),
    ];
    let rows: Vec<serde_json::Value> = tiers
        .iter()
        .flat_map(|(tier, values)| {
            months
                .iter()
                .zip(values)
                .map(move |(m, v)| serde_json::json!({"month": m, "tier": tier, "rate": v}))
        })
        .collect();
    serde_json::json!({
        "v": 1,
        "form": "multi-line",
        "title": "Self-serve's contact rate fell fastest",
        "claim": {"kind": "compare", "tone": "good"},
        "fields": {"x": "month", "y": "rate", "series": "tier"},
        "unit": "percent",
        "highlight": ["Self-serve"],
        "data": {"rows": rows}
    })
}

/// Each end name's text, x, baseline and size.
fn end_names(s: &Scene, names: &[&str]) -> Vec<(String, f32, f32, f32)> {
    s.part(Part::Legend)
        .filter_map(|i| match &i.shape {
            Shape::Text {
                text, x, y, style, ..
            } if names.contains(&text.as_str()) => Some((text.clone(), *x, *y, style.size)),
            _ => None,
        })
        .collect()
}

#[test]
fn m8_the_named_lines_end_name_stays_at_its_end_and_the_others_dodge_round_it() {
    let names = ["Self-serve", "Managed", "Enterprise"];
    let near = scene_of(&three_tiers(10.0)).unwrap();
    let apart = scene_of(&three_tiers(12.6)).unwrap();
    let find = |s: &Scene, n: &str| {
        end_names(s, &names)
            .into_iter()
            .find(|e| e.0 == n)
            .unwrap_or_else(|| panic!("M8: {n} is named at its end"))
    };
    // Its ends sit alone in `apart`, so there it stands at its line's end.
    let (_, x, y, _) = find(&near, "Self-serve");
    let (_, _, ay, _) = find(&apart, "Self-serve");
    assert!(
        (y - ay).abs() < 0.01,
        "M8: the named line's name stays at its end when another ends beside it: {y} vs {ay}"
    );
    // The names stand one and a half label sizes apart, centre to centre.
    let all = end_names(&near, &names);
    assert_eq!(all.len(), 3, "M8: every line is named at its end");
    for (i, a) in all.iter().enumerate() {
        for b in &all[i + 1..] {
            assert!(
                (a.2 - b.2).abs() >= 1.5 * a.3 - 0.01,
                "M8: {} and {} stand {} apart, under one and a half label sizes",
                a.0,
                b.0,
                (a.2 - b.2).abs()
            );
        }
    }
    // Managed's name moved: it steps right and a leader in its colour joins
    // its line's end to it.
    let (_, mx, my, size) = find(&near, "Managed");
    let (_, ex, _, _) = find(&near, "Enterprise");
    assert!((ex - x).abs() < 0.01, "M8: an unmoved name keeps its place");
    assert!(
        (mx - (x + 7.0)).abs() < 0.01,
        "M8: a moved name steps 7 px right: {mx} vs {x}"
    );
    let line = near
        .marks()
        .find(|m| m.datum == Some(6) && matches!(m.shape, Shape::Line { .. }))
        .expect("Managed's line");
    let Shape::Line { points, .. } = &line.shape else {
        unreachable!()
    };
    let end = *points.last().unwrap();
    let leader = near
        .part(Part::Guide)
        .find_map(|g| match &g.shape {
            Shape::Line { points, width } if points.len() == 2 => {
                Some((points[0], points[1], *width, g.color))
            }
            _ => None,
        })
        .expect("M8: a moved name has a leader");
    let (from, to, width, color) = leader;
    assert!(
        (from.0 - end.0).abs() <= 1.0 && (from.1 - end.1).abs() <= 1.0,
        "M8: the leader starts at the line's end {end:?}, not {from:?}"
    );
    assert!(
        to.0 <= mx && to.0 >= mx - 4.0 && to.1 <= my && to.1 >= my - size,
        "M8: the leader reaches the moved name at {mx},{my}: {to:?}"
    );
    assert!((width - 1.0).abs() < 0.01, "M8: the leader is 1 px");
    assert_eq!(
        Rgba { a: 255, ..color },
        Rgba {
            a: 255,
            ..line.color
        },
        "M8: the leader takes its line's colour"
    );
    // Nothing moves where no name does.
    assert_eq!(
        apart
            .part(Part::Guide)
            .filter(|g| matches!(g.shape, Shape::Line { .. }))
            .count(),
        0,
        "M8: no leader where no name moved"
    );
}
