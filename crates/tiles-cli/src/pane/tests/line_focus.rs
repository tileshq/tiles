//! A click on a point of a bar-line's line focuses the line, the measure
//! it draws, as a click on a bar focuses the bar's series (ADR-070,
//! ADR-159); a bar, and a mark of another form, focus what they did.

use tiles_engine::hit::Hit;
use tiles_engine::scene::{Part, Shape};
use tiles_intent::Intent;

use super::super::{App, Content, board};
use super::{BARS, Screen, focus, no_server, press, with_app};

/// Columns of one measure with a line over them, and no series.
const PLAIN: &str = r#"{"v":1,"form":"bar-line","title":"Orders rose through March",
    "claim":{"kind":"trend","tone":"good"},
    "fields":{"x":"month","y":"orders","line":"return rate"},"line_unit":"percent",
    "data":{"rows":[{"month":"Jan","orders":410,"return rate":6.1},
    {"month":"Feb","orders":455,"return rate":5.4},
    {"month":"Mar","orders":520,"return rate":4.8}]}}"#;

/// The engine's fixture `name`, as a chart call.
fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../tiles-engine/tests/intents/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

/// `f` on a pane of `json` with room for its card.
fn on_pane<T>(json: &str, f: impl FnOnce(&mut App<'_>) -> T) -> T {
    with_app(json, (60, 120), &no_server(), &Screen::default(), f)
}

/// The pane's first card as the call sent it, and as it is drawn.
fn card(app: &App<'_>) -> (Intent, Intent) {
    let Content::Dashboard { call, shown, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    (call.intents[0].clone(), shown[0].clone())
}

/// The hover targets of the pane's first card that `is` picks, by index.
fn marks(app: &App<'_>, is: impl Fn(&Hit) -> bool) -> Vec<usize> {
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    slot.hits
        .iter()
        .enumerate()
        .filter(|(_, h)| is(h))
        .map(|(i, _)| i)
        .collect()
}

/// A pixel of the pane where a click finds hover target `i` of its first
/// card and no smaller one over it: its middle, else its first such pixel;
/// none where other targets cover it whole.
fn pixel(app: &App<'_>, i: usize) -> Option<(u32, u32)> {
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    let hit = &slot.hits[i];
    let middle = (
        i32::midpoint(hit.left, hit.right),
        i32::midpoint(hit.top, hit.bottom),
    );
    let all = (hit.left..hit.right).flat_map(|x| (hit.top..hit.bottom).map(move |y| (x, y)));
    let (dx, dy) = std::iter::once(middle)
        .chain(all)
        .find(|&(x, y)| board::hit_index(&slot.hits, x, y) == Some(i))?;
    let at =
        |cell: u16, px: u16, d: i32| u32::from(cell) * u32::from(px) + u32::try_from(d).unwrap();
    Some((at(slot.at.0, app.cell.0, dx), at(slot.at.1, app.cell.1, dy)))
}

/// What the tooltip's foot says a click on hover target `i` of the pane's
/// first card does.
fn hint(app: &App<'_>, i: usize) -> Option<String> {
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    app.hint(slot, &slot.hits[i]).0
}

/// Whether `hit` is a point of the line named `line`: its hover text says
/// its category and the line's value, and no column's.
fn on_line(hit: &Hit, line: &str) -> bool {
    let mut lines = hit.tip.lines().skip(1);
    lines
        .next()
        .is_some_and(|l| l.starts_with(&format!("{line}: ")))
        && lines.next().is_none()
}

/// Whether `hit` is a column whose hover text holds the line `text`.
fn column(hit: &Hit, text: &str) -> bool {
    hit.tip.lines().count() > 2 && hit.tip.lines().any(|l| l == text)
}

// The gallery's bar-line, one that lists its measures, and one with no
// series: on each, every point of the line says it focuses the line and a
// click on it does, on that card's line and points and on no column, and
// the same click again clears it.
#[test]
fn a_click_on_a_line_point_focuses_the_line() {
    for json in [
        fixture("bar-line"),
        fixture("bar-line-combo"),
        PLAIN.to_string(),
    ] {
        on_pane(&json, |app| {
            let (call, _) = card(app);
            let line = call.fields["line"].clone();
            let at = format!("{}, the line {line}", call.title);
            let points = marks(app, |h| on_line(h, &line));
            let months: std::collections::BTreeSet<String> = call
                .table
                .rows
                .iter()
                .map(|r| r[call.column("x").unwrap()].label())
                .collect();
            assert_eq!(points.len(), months.len(), "{at}: a point a period");
            for i in points {
                let (x, y) = pixel(app, i).expect("a pixel of the point is its own");
                assert_eq!(
                    hint(app, i),
                    Some(format!("click to highlight {line}")),
                    "{at}: what the point says a click does"
                );
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), Some(line.clone()), "{at}: the click");
                let (_, shown) = card(app);
                assert_eq!(
                    shown.highlight,
                    std::slice::from_ref(&line),
                    "{at}: the card drawn"
                );
                assert_eq!(shown.table, call.table, "{at}: every row stays");
                let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
                let drawn = || slot.scene.items.iter().filter(|i| i.part == Part::Mark);
                assert!(
                    drawn()
                        .filter(|i| matches!(i.shape, Shape::Line { .. } | Shape::Circle { .. }))
                        .all(|i| i.highlighted),
                    "{at}: the line and its points take the accent"
                );
                let columns: Vec<_> = drawn()
                    .filter(|i| matches!(i.shape, Shape::Rect { .. }) && i.datum.is_some())
                    .collect();
                assert!(!columns.is_empty(), "{at}: the card draws columns");
                assert!(
                    columns.iter().all(|i| !i.highlighted),
                    "{at}: no column is named"
                );
                // The rings of the focus go round the line's points: none
                // takes in a column, though a point may stand inside one.
                let rings: Vec<_> = slot
                    .scene
                    .items
                    .iter()
                    .filter(|i| i.part == Part::Guide && i.lifted)
                    .map(tiles_engine::scene::Item::bounds)
                    .collect();
                assert!(!rings.is_empty(), "{at}: the focused points are ringed");
                for c in &columns {
                    let b = c.bounds();
                    assert!(
                        !rings.iter().any(|r| {
                            r.left <= b.left
                                && r.top <= b.top
                                && r.right >= b.right
                                && r.bottom >= b.bottom
                        }),
                        "{at}: a ring goes round the column at {b:?}"
                    );
                }
                assert_eq!(
                    hint(app, i).as_deref(),
                    Some("click again to clear"),
                    "{at}: what the focused point says a click does"
                );
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), None, "{at}: the same click again");
                assert_eq!(card(app).1, call, "{at}: the call's own card is back");
            }
        });
    }
}

// A column under the same line focuses what it did: its series where the
// card has them, the first of them too, whose rows carry the line's
// values, and its category where it has none.
#[test]
fn a_click_on_a_bar_line_column_focuses_its_series_or_category() {
    for (json, text, value) in [
        (fixture("bar-line"), "measure: Trials", "Trials"),
        (fixture("bar-line"), "measure: Visitors", "Visitors"),
        (PLAIN.to_string(), "month: Feb", "Feb"),
    ] {
        on_pane(&json, |app| {
            let at = format!("the column of {text}");
            let columns = marks(app, |h| column(h, text));
            assert!(!columns.is_empty(), "{at}: drawn");
            for i in columns {
                let (x, y) = pixel(app, i).expect("a pixel of the column is its own");
                assert_eq!(
                    hint(app, i),
                    Some(format!("click to highlight {value}")),
                    "{at}: what it says a click does"
                );
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app).as_deref(), Some(value), "{at}: the click");
                assert_eq!(card(app).1.highlight, [value], "{at}: the card drawn");
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), None, "{at}: the same click again");
            }
        });
    }
}

// A mark of a form with no line of its own focuses what it did: a column
// its category, a line's point its series.
#[test]
fn a_click_on_another_forms_mark_focuses_what_its_row_holds() {
    for (json, role) in [(BARS.to_string(), "x"), (fixture("multi-line"), "series")] {
        on_pane(&json, |app| {
            let (call, _) = card(app);
            let column = call.column(role).unwrap();
            let mut clicked = 0;
            for i in marks(app, |h| h.row.is_some()) {
                let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
                let row = slot.hits[i].row.unwrap();
                let value = call.table.rows[row][column].label();
                // A point another line's point stands on takes no click.
                let Some((x, y)) = pixel(app, i) else {
                    continue;
                };
                clicked += 1;
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), Some(value.clone()), "{}", call.title);
                assert_eq!(card(app).1.highlight, [value], "{}", call.title);
                app.handle(&[press(x, y)]).unwrap();
                assert_eq!(focus(app), None, "{}: the same click again", call.title);
            }
            assert!(clicked > 2, "{}: {clicked} marks clicked", call.title);
        });
    }
}
