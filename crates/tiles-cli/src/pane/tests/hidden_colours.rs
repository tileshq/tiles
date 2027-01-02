//! A series hidden through a card's legend leaves every other series the
//! colour it had (ADR-214): when the click lays the card out again, and
//! when the pane lays every card out again, as a new size does.

use std::collections::{BTreeMap, BTreeSet};

use tiles_engine::Scene;
use tiles_engine::scene::{Emphasis, Part, Shape};
use tiles_intent::Intent;

use super::super::board::Selection;
use super::super::state::{self, State};
use super::super::{App, Content};
use super::{Screen, no_server, with_app};

/// The engine's fixture of `form`.
fn fixture(form: &str) -> serde_json::Value {
    let path = format!(
        "{}/../tiles-engine/tests/intents/{form}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `call` with no series named.
fn unnamed(mut call: serde_json::Value) -> serde_json::Value {
    call.as_object_mut().unwrap().remove("highlight");
    call
}

/// Each form whose legend hides a series, as its fixture names one series
/// and with none named.
fn calls() -> Vec<serde_json::Value> {
    let mut calls = Vec::new();
    for form in [
        "multi-line",
        "multi-line-target",
        "grouped-bar",
        "stacked-bar",
        "stacked-100-bar",
        "small-multiples",
        "bump",
        "slope",
        "bar-line",
    ] {
        let call = fixture(form);
        if call.get("highlight").is_some() {
            calls.push(unnamed(call.clone()));
        }
        calls.push(call);
    }
    // A title that names one series of three, which then leads the card
    // with no highlight sent, and one that names two, which names none
    // until one of the two is hidden.
    let mut years = fixture("grouped-bar");
    let rows = years["data"]["rows"].as_array_mut().unwrap();
    for (region, deals) in [("North", 101), ("South", 99), ("East", 84), ("West", 77)] {
        rows.push(serde_json::json!({"region": region, "year": "2024", "deals": deals}));
    }
    calls.push(years.clone());
    years["title"] = "Deals closed in 2025 against 2026".into();
    calls.push(years);
    calls
}

/// `f` on a pane of `json`, `size` rows and columns.
fn on_pane<T>(json: &str, size: (u16, u16), f: impl FnOnce(&mut App<'_>) -> T) -> T {
    with_app(json, size, &no_server(), &Screen::default(), f)
}

/// The pane's first card: its scene and the intent it draws.
fn card(app: &App<'_>) -> (Scene, Intent) {
    let Content::Dashboard { shown, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    (slot.scene.clone(), shown[0].clone())
}

/// Clicks the pane's first card into hiding the series `hidden` and
/// nothing else, with `focus` clicked: the card as the click draws it, or
/// `None` where it refuses and keeps its picture.
fn show(app: &mut App<'_>, hidden: &[&str], focus: Option<&Selection>) -> Option<(Scene, Intent)> {
    let Content::Dashboard { call, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    let mut next = State {
        focus: focus.cloned(),
        ..State::default()
    };
    for name in hidden {
        next.toggle(&call.intents, 0, name).ok()?;
    }
    let asked = next.apply(&call.intents, app.engine().forms()).remove(0);
    app.restate(next, "click", None).unwrap();
    let drawn = card(app);
    (drawn.1 == asked).then_some(drawn)
}

/// The pane's first card once the pane lays every card out again, as a new
/// size does.
fn relaid(app: &mut App<'_>) -> (Scene, Intent) {
    app.lay_out().unwrap();
    card(app)
}

/// The colour role and colour `scene`, a card drawn from `intent`, gives
/// each series: on its marks that draw a row, and on its legend entry's
/// swatch. A legend entry that names no series (a bar-line's line) goes by
/// its label.
fn colours(scene: &Scene, intent: &Intent) -> BTreeMap<String, BTreeSet<String>> {
    let column = intent.column("series").expect("the card has series");
    let names = state::series(intent);
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (i, item) in scene.items.iter().enumerate() {
        if matches!(item.shape, Shape::Text { .. }) {
            continue;
        }
        let name = match item.part {
            Part::Mark => item
                .datum
                .and_then(|row| intent.table.rows.get(row))
                .map(|r| r[column].label())
                .filter(|n| names.contains(n)),
            Part::Legend => scene
                .items
                .get(i + 1)
                .filter(|t| t.part == Part::Legend)
                .and_then(|t| t.text())
                .map(|l| state::legend_series(intent, l).unwrap_or_else(|| l.to_string())),
            _ => None,
        };
        if let Some(name) = name {
            out.entry(name)
                .or_default()
                .insert(format!("{:?} {:?}", item.emphasis, item.color));
        }
    }
    out
}

/// Every colour `scene` draws a mark in.
fn mark_colours(scene: &Scene) -> BTreeSet<String> {
    scene
        .items
        .iter()
        .filter(|i| i.part == Part::Mark && !matches!(i.shape, Shape::Text { .. }))
        .map(|i| format!("{:?}", i.color))
        .collect()
}

/// The width of each series' line in `scene`, a card drawn from
/// `intent`, and the colour role and colour of each text naming a series,
/// beside its line's end or in the legend.
fn looks(scene: &Scene, intent: &Intent) -> BTreeMap<String, BTreeSet<String>> {
    let column = intent.column("series").expect("the card has series");
    let names = state::series(intent);
    let mut out: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for item in &scene.items {
        let (name, look) = match (item.part, &item.shape) {
            (Part::Mark, Shape::Line { width, .. }) => (
                item.datum
                    .and_then(|row| intent.table.rows.get(row))
                    .map(|r| r[column].label())
                    .filter(|n| names.contains(n)),
                format!("line {width}"),
            ),
            (Part::Legend, Shape::Text { text, .. }) => (
                state::legend_series(intent, text),
                format!("text {:?} {:?}", item.emphasis, item.color),
            ),
            _ => continue,
        };
        if let Some(name) = name {
            out.entry(name).or_default().insert(look);
        }
    }
    out
}

/// Asserts that `shown`, a card drawn with `gone` hidden, gives each
/// series left what `whole`, the card with every series, gave it, its
/// colours, line widths and name texts, and draws no mark in a colour
/// `whole` drew none in.
fn assert_kept(whole: &(Scene, Intent), shown: &(Scene, Intent), gone: &str, what: &str) {
    let before = colours(&whole.0, &whole.1);
    let after = colours(&shown.0, &shown.1);
    let mut left = 0;
    for (name, colour) in before.iter().filter(|(n, _)| *n != gone) {
        assert_eq!(after.get(name), Some(colour), "{what}: {name}");
        left += 1;
    }
    let before = looks(&whole.0, &whole.1);
    let after = looks(&shown.0, &shown.1);
    for (name, look) in before.iter().filter(|(n, _)| *n != gone) {
        assert_eq!(after.get(name), Some(look), "{what}: {name}'s look");
    }
    assert!(left > 0, "{what}: no series left was compared");
    let (had, has) = (mark_colours(&whole.0), mark_colours(&shown.0));
    let new: Vec<_> = has.difference(&had).collect();
    assert!(new.is_empty(), "{what}: marks in new colours {new:?}");
}

/// Asserts that `back`, the pane's first card shown again with every
/// series, is `whole`, the card first drawn, in the slot it stands in now.
/// A click draws a card in place, at least as tall as its slot, until the
/// pane lays the page out again: where the slot grew while a series was
/// hidden, `back` keeps that slot's height, its box reaching down to the
/// slot's foot, with the same intent, marks, texts, plot and colours.
#[allow(clippy::float_cmp)] // Heights and edges are whole CSS pixels.
fn assert_back(app: &App<'_>, whole: &(Scene, Intent), back: &(Scene, Intent), what: &str) {
    if back.0.card == whole.0.card {
        assert_eq!(back, whole, "{what}, shown again");
        return;
    }
    let what = format!("{what}, shown again in a slot grown while it was hidden");
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    let foot = f32::from(slot.cells.1) * app.look.cell_height_css();
    assert_eq!(back.1, whole.1, "{what}: its intent");
    assert_eq!(back.0.items, whole.0.items, "{what}: its items");
    assert_eq!(back.0.plot, whole.0.plot, "{what}: its plot");
    assert_eq!(
        colours(&back.0, &back.1),
        colours(&whole.0, &whole.1),
        "{what}: its colours"
    );
    assert_eq!(back.0.height, foot, "{what}: its slot's height");
    let (was, now) = (whole.0.card, back.0.card);
    assert_eq!(
        (now.left, now.top, now.right),
        (was.left, was.top, was.right),
        "{what}: its box's sides"
    );
    assert_eq!(
        foot - now.bottom,
        whole.0.height - was.bottom,
        "{what}: its box ends at the slot's foot"
    );
    assert!(back.0.height > whole.0.height, "{what}: it only grows");
}

/// A selection of `value` in `column`, clicked on the first card.
fn on(column: &str, value: &str) -> Selection {
    Selection {
        card: 0,
        column: column.into(),
        value: value.into(),
    }
}

#[test]
fn a_hidden_series_leaves_every_other_series_its_colour() {
    for call in &calls() {
        let mut checked = 0;
        // Wide, where a legend names a line's series, and narrow, where
        // each line's end does.
        for size in [(60, 120), (60, 64)] {
            on_pane(&call.to_string(), size, |app| {
                let whole = card(app);
                let names = state::series(&whole.1);
                assert!(names.len() >= 2, "{}", call["form"]);
                for name in &names {
                    let what = format!(
                        "{} naming {} at {} columns without {name}",
                        call["form"], call["highlight"], size.1
                    );
                    let Some(clicked) = show(app, &[name], None) else {
                        continue;
                    };
                    assert_kept(&whole, &clicked, name, &what);
                    let again = relaid(app);
                    assert_kept(&whole, &again, name, &format!("{what}, laid out again"));
                    // With every series back the card is the one first drawn,
                    // in the slot it stands in now.
                    let back = show(app, &[], None).unwrap();
                    assert_back(app, &whole, &back, &what);
                    assert_eq!(relaid(app), whole, "{what}, shown and laid out again");
                    checked += 1;
                }
            });
        }
        assert!(checked > 0, "{}: no series was hidden", call["form"]);
    }
}

#[test]
fn hiding_the_first_series_moves_no_series_to_its_colour() {
    // No series named: each takes a categorical colour by its place.
    let json = unnamed(fixture("multi-line")).to_string();
    on_pane(&json, (60, 120), |app| {
        let whole = card(app);
        let before = colours(&whole.0, &whole.1);
        let first = format!("{:?}", Emphasis::Series(0));
        assert!(before["Self-serve"].iter().all(|c| c.starts_with(&first)));
        let clicked = show(app, &["Self-serve"], None).unwrap();
        for (scene, intent) in [clicked, relaid(app)] {
            let after = colours(&scene, &intent);
            assert_eq!(after.get("Self-serve"), None, "the hidden series is gone");
            for (place, name) in [(1, "Sales-led"), (2, "Partner")] {
                let own = format!("{:?}", Emphasis::Series(place));
                assert!(after[name].iter().all(|c| c.starts_with(&own)), "{name}");
                assert_eq!(after[name], before[name], "{name}");
            }
        }
    });
}

#[test]
fn hiding_the_series_a_card_names_leaves_the_rest_grey() {
    // The fixture names Self-serve, its first series: the other two are
    // drawn in context greys beside it.
    let json = fixture("multi-line").to_string();
    on_pane(&json, (60, 120), |app| {
        let whole = card(app);
        let before = colours(&whole.0, &whole.1);
        let clicked = show(app, &["Self-serve"], None).unwrap();
        for (scene, intent) in [clicked, relaid(app)] {
            let after = colours(&scene, &intent);
            for name in ["Sales-led", "Partner"] {
                assert_eq!(after[name], before[name], "{name}");
            }
            let marks = scene.items.iter().filter(|i| i.part == Part::Mark);
            for mark in marks.filter(|i| !matches!(i.shape, Shape::Text { .. })) {
                assert!(
                    matches!(mark.emphasis, Emphasis::Context(_)),
                    "a mark left takes {:?}, no context grey",
                    mark.emphasis
                );
            }
        }
    });
}

#[test]
fn a_focus_colours_a_card_with_a_series_hidden_as_the_card_with_them_all() {
    let json = unnamed(fixture("multi-line")).to_string();
    on_pane(&json, (60, 120), |app| {
        let call = card(app);
        // A value the card still shows: it takes the accent and the other
        // series left the grey it has beside it with every series shown.
        let focus = on("channel", "Sales-led");
        let whole = show(app, &[], Some(&focus)).unwrap();
        let accent = format!("{:?}", Emphasis::Accent);
        let before = colours(&whole.0, &whole.1);
        assert!(before["Sales-led"].iter().any(|c| c.starts_with(&accent)));
        let clicked = show(app, &["Self-serve"], Some(&focus)).unwrap();
        assert_kept(&whole, &clicked, "Self-serve", "Sales-led focused");
        let again = relaid(app);
        assert_kept(&whole, &again, "Self-serve", "focused, laid out again");
        // A value the card hides: the card draws as its call says, each
        // series left in the colour it has there.
        let focus = on("channel", "Partner");
        let clicked = show(app, &["Partner"], Some(&focus)).unwrap();
        assert_eq!(clicked.1.lead, None, "the card takes no focus");
        assert_kept(&call, &clicked, "Partner", "Partner focused and hidden");
        let again = relaid(app);
        assert_kept(&call, &again, "Partner", "Partner hidden, laid out again");
    });
}

#[test]
fn a_focused_month_draws_no_spotlight_once_the_named_series_is_hidden() {
    // The fixture names Self-serve. Focused on a month, the card with every
    // series highlights no series, so it draws no spotlight: each line at
    // its plain width and each line's end named in its own colour. Hiding
    // Self-serve leaves the lines left that look, not the rest of one.
    let json = fixture("multi-line").to_string();
    // Narrow, where each line's end names it.
    on_pane(&json, (60, 64), |app| {
        let focus = on("month", "Mar");
        let whole = show(app, &[], Some(&focus)).unwrap();
        assert_eq!(whole.1.highlight, ["Mar"]);
        let before = looks(&whole.0, &whole.1);
        for name in ["Sales-led", "Partner"] {
            assert!(
                before[name].iter().any(|l| l.starts_with("line")),
                "{name} draws a line: {before:?}"
            );
            assert!(
                before[name].iter().any(|l| l.starts_with("text")),
                "{name}'s end is named: {before:?}"
            );
        }
        let clicked = show(app, &["Self-serve"], Some(&focus)).unwrap();
        assert_kept(&whole, &clicked, "Self-serve", "Mar focused");
        let again = relaid(app);
        assert_kept(&whole, &again, "Self-serve", "Mar focused, laid out again");
    });
}

/// Every value the first card, drawn from `intent`, highlights by, as a
/// selection: at most the first two of each column, and its last.
fn values(app: &App<'_>, intent: &Intent) -> Vec<Selection> {
    let forms = app.engine().forms();
    let form = forms.iter().find(|f| f.name == intent.form).unwrap();
    let mut out: Vec<Selection> = Vec::new();
    for c in form.highlight_columns(intent) {
        let mut seen: Vec<String> = Vec::new();
        for row in &intent.table.rows {
            let label = row[c].label();
            if !seen.contains(&label) {
                seen.push(label);
            }
        }
        let last = seen.len().saturating_sub(1);
        for (i, value) in seen.iter().enumerate() {
            if i < 2 || i == last {
                out.push(on(&intent.table.columns[c], value));
            }
        }
    }
    out
}

/// Each value and axis label `scene` writes, with where it is set.
fn texts(scene: &Scene) -> Vec<(String, f32, f32)> {
    let mut out = Vec::new();
    for item in &scene.items {
        if let (Part::Value | Part::AxisLabel, Shape::Text { text, x, y, .. }) =
            (item.part, &item.shape)
        {
            out.push((text.clone(), *x, *y));
        }
    }
    out
}

/// Where hover and click find each mark of `scene`, before a small target
/// is grown to a size a pointer can meet: a dot is found as the call draws
/// it, whatever a focus draws.
fn reaches(scene: &Scene) -> Vec<String> {
    let found = scene.items.iter().filter(|i| {
        i.tip.is_some()
            && matches!(i.part, Part::Mark | Part::Value | Part::Hit)
            && !matches!(i.shape, Shape::Area { .. } | Shape::Text { .. })
    });
    found
        .map(|i| format!("{:?}", i.reach.unwrap_or_else(|| i.bounds())))
        .collect()
}

#[test]
fn a_focus_moves_nothing_on_a_card_with_a_series_hidden() {
    // As on a card with every series (ADR-078): the card hiding a series
    // reads what its call named, a series now hidden or one its title
    // names, as the card with them all does, focused or not.
    let mut focused = BTreeSet::new();
    let mut coloured = 0;
    for call in &calls() {
        on_pane(&call.to_string(), (60, 120), |app| {
            let names = state::series(&card(app).1);
            for name in &names {
                let Some(before) = show(app, &[name], None) else {
                    continue;
                };
                let hits = tiles_engine::hit::hit_map(&before.0, 2.0);
                for focus in values(app, &before.1) {
                    let Some(after) = show(app, &[name], Some(&focus)) else {
                        continue;
                    };
                    if after.1.highlight != [focus.value.clone()] {
                        continue;
                    }
                    let what = format!(
                        "{} naming {} without {name}, {} focused",
                        call["form"], call["highlight"], focus.value
                    );
                    let moved = tiles_engine::hit::hit_map(&after.0, 2.0);
                    assert_eq!(hits, moved, "{what}: a mark's hit box");
                    assert_eq!(before.0.plot, after.0.plot, "{what}: the plot");
                    assert_eq!(texts(&before.0), texts(&after.0), "{what}: a text");
                    assert_eq!(reaches(&before.0), reaches(&after.0), "{what}: a reach");
                    assert_eq!(
                        (before.0.width, before.0.height, before.0.card),
                        (after.0.width, after.0.height, after.0.card),
                        "{what}: the card"
                    );
                    focused.insert(call["form"].as_str().unwrap().to_string());
                    // And each series left is coloured as on the card with
                    // every series, focused the same.
                    if let Some(whole) = show(app, &[], Some(&focus)) {
                        assert_kept(&whole, &after, name, &what);
                        coloured += 1;
                    }
                }
            }
        });
    }
    for form in ["multi-line", "grouped-bar", "bump", "slope", "bar-line"] {
        assert!(focused.contains(form), "{form}: no focus was drawn");
    }
    assert!(coloured >= 100, "{coloured} focused cards were compared");
}

#[test]
fn a_card_that_kept_its_picture_is_laid_out_again_as_it_was() {
    // A card that refuses what the state asks keeps its intent (ADR-065),
    // which the state's card with every series no longer answers to: here
    // the card still draws Self-serve focused while the state has Partner.
    let json = unnamed(fixture("multi-line")).to_string();
    on_pane(&json, (60, 120), |app| {
        let focus = on("channel", "Self-serve");
        let kept = show(app, &["Sales-led"], Some(&focus)).unwrap();
        let before = relaid(app);
        assert_eq!(colours(&before.0, &before.1), colours(&kept.0, &kept.1));
        let Content::Dashboard { state, .. } = &mut app.content else {
            panic!("a chart call is a dashboard")
        };
        state.focus = Some(on("channel", "Partner"));
        let after = relaid(app);
        assert_eq!(after.1, kept.1, "the card keeps its intent");
        let accent = format!("{:?}", Emphasis::Accent);
        let colours = colours(&after.0, &after.1);
        assert!(colours["Self-serve"].iter().any(|c| c.starts_with(&accent)));
        assert!(
            !colours["Partner"].iter().any(|c| c.starts_with(&accent)),
            "the focus the card refused colours nothing: {colours:?}"
        );
    });
}

#[test]
fn a_card_that_refused_a_focus_keeps_its_colours_when_laid_out_again() {
    // A card that refuses a focus keeps its picture while the state holds
    // the focus (ADR-065): a new size still lays it out against the card
    // with every series, unfocused as it is shown. With five categorical
    // colours and three neutrals a card that hides a series has room for
    // any focus, so the state is set here as a refusal leaves it.
    let json = unnamed(fixture("multi-line")).to_string();
    on_pane(&json, (60, 120), |app| {
        let whole = card(app);
        let hidden = show(app, &["Self-serve"], None).unwrap();
        let Content::Dashboard { state, .. } = &mut app.content else {
            panic!("a chart call is a dashboard")
        };
        state.focus = Some(on("channel", "Sales-led"));
        let again = relaid(app);
        assert_eq!(again.1, hidden.1, "the card keeps its intent");
        assert_kept(&whole, &again, "Self-serve", "laid out again");
        assert_eq!(colours(&again.0, &again.1), colours(&hidden.0, &hidden.1));
    });
}

#[test]
fn a_focus_keeps_every_series_of_a_six_series_card_apart() {
    // Six stacked series fill the palette's six slots; a focus on one draws
    // all six apart, and hiding one leaves the five apart with their own
    // colours (ADR-240).
    let mut call = unnamed(fixture("stacked-bar"));
    let plans = ["Free", "Starter", "Growth", "Scale", "Enterprise", "Team"];
    let rows: Vec<serde_json::Value> = ["Q1", "Q2", "Q3"]
        .iter()
        .flat_map(|q| {
            plans.iter().enumerate().map(
                move |(i, plan)| serde_json::json!({"quarter": q, "plan": plan, "accounts": 10 + i}),
            )
        })
        .collect();
    call["data"] = serde_json::json!({ "rows": rows });
    on_pane(&call.to_string(), (60, 120), |app| {
        let focus = on("plan", "Growth");
        let focused = show(app, &[], Some(&focus)).expect("six take the focus");
        for (scene, intent) in [focused, relaid(app)] {
            assert_eq!(intent.highlight, ["Growth"]);
            let colours = colours(&scene, &intent);
            let mut seen = BTreeSet::new();
            for (name, colour) in &colours {
                assert!(
                    seen.insert(colour.clone()),
                    "{name} is drawn as another: {colours:?}"
                );
            }
            assert_eq!(colours.len(), 6, "{colours:?}");
        }
        for gone in ["Free", "Starter", "Scale", "Enterprise", "Team"] {
            let shown = show(app, &[gone], Some(&focus)).expect("five take it");
            for (scene, intent) in [shown, relaid(app)] {
                assert_eq!(intent.highlight, ["Growth"]);
                let colours = colours(&scene, &intent);
                let mut seen = BTreeSet::new();
                for (name, colour) in &colours {
                    assert!(
                        seen.insert(colour.clone()),
                        "without {gone}, {name} is drawn as another: {colours:?}"
                    );
                }
                assert_eq!(colours.len(), 5, "without {gone}: {colours:?}");
            }
        }
    });
}

#[test]
fn sorting_a_column_card_leaves_every_column_its_colour() {
    let json = unnamed(fixture("column")).to_string();
    on_pane(&json, (60, 120), |app| {
        let fills = |(scene, intent): &(Scene, Intent)| -> BTreeMap<String, String> {
            let x = intent.column("x").expect("a column has a category");
            scene
                .marks()
                .map(|item| {
                    let row = item.datum.expect("a column marks its row");
                    let week = intent.table.rows[row][x].label();
                    (week, format!("{:?} {:?}", item.emphasis, item.color))
                })
                .collect()
        };
        let before = fills(&card(app));
        assert_eq!(before.len(), 6, "the column card draws six weeks");
        assert!(
            before["W1"].starts_with("Series(0)"),
            "W1 is drawn in the accent: {before:?}"
        );
        for order in [state::Order::Desc, state::Order::Asc] {
            let next = {
                let Content::Dashboard { shown, state, .. } = &app.content else {
                    panic!("a chart call is a dashboard")
                };
                let mut next = state.clone();
                assert_eq!(next.sort(&shown[0], 0).unwrap(), Some(order));
                next
            };
            app.restate(next, "sort", None).unwrap();
            let after = fills(&card(app));
            assert_eq!(
                after,
                before,
                "sorted {}: a week changed colour",
                order.name()
            );
        }
    });
}
