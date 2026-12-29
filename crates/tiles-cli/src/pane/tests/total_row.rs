//! A click on a table's total row focuses nothing and the status line
//! says why (ADR-168): the total adds up the rows above it, so a table
//! refuses it as a highlight, and a focus on it would only leave the card
//! as it was with a line saying it could not be drawn that way.

use tiles_engine::hit::Hit;

use super::super::board::{Slot, TOTAL_ROW};
use super::super::{App, Content};
use super::{BILL, Screen, focus, no_server, pane_fixture, press, said, with_app};

/// A table of three regions and the row that adds them up.
const REGIONS: &str = r#"{"v":1,"form":"table","title":"Revenue by region",
    "claim":{"kind":"rank","tone":"neutral"},"fields":{"x":"region","y":"revenue"},
    "total":"All regions",
    "data":{"rows":[{"region":"Germany","revenue":4},{"region":"France","revenue":3},
    {"region":"Spain","revenue":2},{"region":"All regions","revenue":9}]}}"#;

/// `f` on a pane of `json`, `size` rows and columns.
fn on_pane<T>(json: &str, size: (u16, u16), f: impl FnOnce(&mut App<'_>) -> T) -> T {
    with_app(json, size, &no_server(), &Screen::default(), f)
}

/// The card whose form is `form`, as its intent's index.
fn card_of(app: &App<'_>, form: &str) -> usize {
    let Content::Dashboard { shown, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    shown.iter().position(|i| i.form == form).unwrap()
}

/// The slot of card `card` and the first hover target it draws for the
/// row named `name`.
fn target<'a>(app: &'a App<'_>, card: usize, name: &str) -> (&'a Slot, &'a Hit) {
    let Content::Dashboard { shown, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    let intent = &shown[card];
    let x = intent.column("x").unwrap();
    let row = intent
        .table
        .rows
        .iter()
        .position(|r| r[x].label() == name)
        .unwrap();
    let slot = app.slots.iter().find(|s| s.intent == Some(card)).unwrap();
    let hit = slot.hits.iter().find(|h| h.row == Some(row)).unwrap();
    (slot, hit)
}

/// The middle of that target, in device pixels on the screen.
fn middle(app: &App<'_>, card: usize, name: &str) -> (u32, u32) {
    let (slot, hit) = target(app, card, name);
    let at = |cell: u16, px: u16, a: i32, b: i32| {
        u32::from(cell) * u32::from(px) + u32::try_from(i32::midpoint(a, b)).unwrap()
    };
    let (x, y) = (
        at(slot.at.0, app.cell.0, hit.left, hit.right),
        at(slot.at.1, app.cell.1, hit.top, hit.bottom),
    );
    assert!(
        y < u32::from(app.card_rows()) * u32::from(app.cell.1),
        "{name} is in view"
    );
    (x, y)
}

/// What the tooltip over that target says a click would do.
fn hint(app: &App<'_>, card: usize, name: &str) -> Option<String> {
    let (slot, hit) = target(app, card, name);
    app.hint(slot, hit).0
}

/// What each card highlights, in the cards' order.
fn highlights(app: &App<'_>) -> Vec<Vec<String>> {
    let Content::Dashboard { shown, .. } = &app.content else {
        panic!("a chart call is a dashboard")
    };
    shown.iter().map(|i| i.highlight.clone()).collect()
}

#[test]
fn a_click_on_a_tables_total_row_focuses_nothing_and_says_why() {
    on_pane(REGIONS, (40, 160), |app| {
        // The tooltip offers a focus on a row the total adds up, and none
        // on the total.
        assert!(hint(app, 0, "Germany").is_some());
        assert_eq!(hint(app, 0, "All regions"), None);
        let (x, y) = middle(app, 0, "All regions");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app), None);
        let line = said(app);
        assert!(line.contains(TOTAL_ROW), "{line}");
        assert!(!line.contains("kept its picture"), "{line}");
        assert!(!line.contains("highlighted"), "{line}");

        // A row the total adds up is focused as before; a click on the
        // total then clears that focus, as a click that hits no value does.
        let (x, y) = middle(app, 0, "Germany");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app).as_deref(), Some("Germany"));
        let (x, y) = middle(app, 0, "All regions");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app), None);
        let line = said(app);
        assert!(
            line.contains(&format!("{TOTAL_ROW}, highlight cleared")),
            "{line}"
        );
        assert!(!line.contains("kept its picture"), "{line}");
    });
}

// Another card that shares the table's column changes nothing: the total
// row's name is no value of that column, so no card is asked to focus it.
#[test]
fn a_total_row_beside_a_card_that_shares_its_column_focuses_nothing() {
    let mut call: serde_json::Value =
        serde_json::from_str(&pane_fixture("chart-beside-table.json")).unwrap();
    let table = call["rows"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .flat_map(|row| row.as_array_mut().unwrap().iter_mut())
        .find(|card| card["form"] == "table")
        .unwrap();
    table["total"] = "All plans".into();
    table["data"]["rows"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({
            "plan": "All plans", "revenue": 5_893_600, "orders": 41_000,
            "new_customers": 3_300, "aov": 143.7
        }));
    on_pane(&call.to_string(), (90, 160), |app| {
        let table = card_of(app, "table");
        let before = highlights(app);
        assert_eq!(hint(app, table, "All plans"), None);
        let (x, y) = middle(app, table, "All plans");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app), None);
        assert_eq!(highlights(app), before);
        let line = said(app);
        assert!(line.contains(TOTAL_ROW), "{line}");
        assert!(!line.contains("kept its picture"), "{line}");
        assert!(!line.contains("highlighted"), "{line}");
        // A plan the total adds up is focused on the table and on the card
        // beside it that holds it.
        let (x, y) = middle(app, table, "Starter");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app).as_deref(), Some("Starter"));
        assert!(said(app).contains("1 value highlighted, 2 cards"));
    });
}

// A waterfall's closing total is a bar of its own, which a highlight may
// name, so a click on it focuses it as it did.
#[test]
fn a_click_on_a_waterfalls_closing_total_still_focuses_it() {
    let mut bill: serde_json::Value = serde_json::from_str(BILL).unwrap();
    bill["total"] = "This month".into();
    on_pane(&bill.to_string(), (40, 160), |app| {
        let (x, y) = middle(app, 0, "This month");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app).as_deref(), Some("This month"));
        let line = said(app);
        assert!(!line.contains("kept its picture"), "{line}");
        assert!(!line.contains(TOTAL_ROW), "{line}");
    });
}

// A focus picked on another card asks no table to highlight its total row:
// a waterfall's closing total may share its name with a table's total row
// beside it, and the table then keeps its picture, unhighlighted, rather
// than refuse the focus.
#[test]
fn a_waterfalls_closing_total_leaves_a_tables_total_row_beside_it_alone() {
    let call = r#"{"v":1,"form":"waterfall","title":"Net income","unit":"usd",
        "claim":{"kind":"change","tone":"good"},"fields":{"x":"line","y":"usd"},
        "total":"Net income",
        "data":{"rows":[{"line":"Revenue","usd":500000},{"line":"Cost of sales","usd":-200000},
        {"line":"Operating costs","usd":-150000},{"line":"Net income","usd":150000}]},
        "rows":[[{"form":"table","title":"Income statement","unit":"usd",
        "claim":{"kind":"rank","tone":"neutral"},"fields":{"x":"line","y":"usd"},
        "total":"Net income",
        "data":{"rows":[{"line":"Revenue","usd":500000},{"line":"Cost of sales","usd":-200000},
        {"line":"Operating costs","usd":-150000},{"line":"Net income","usd":150000}]}}]],
        "dashboard":{"title":"Profit and loss"}}"#;
    on_pane(call, (90, 160), |app| {
        let (waterfall, table) = (card_of(app, "waterfall"), card_of(app, "table"));
        let (x, y) = middle(app, waterfall, "Net income");
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app).as_deref(), Some("Net income"));
        let shown = highlights(app);
        assert_eq!(shown[waterfall], ["Net income"]);
        assert!(shown[table].is_empty(), "{shown:?}");
        let line = said(app);
        assert!(!line.contains("kept its picture"), "{line}");
        assert!(!line.contains(TOTAL_ROW), "{line}");
    });
}

// The status line says `click a value to highlight it`, and a table names
// each value by its row's name: a pointer on Germany's name answers as one on
// Germany's bar does, with the tooltip's offer, and a click there focuses
// Germany, as the total row's own name already answers for the total.
#[test]
fn a_rows_name_in_a_table_answers_as_its_value_does() {
    on_pane(REGIONS, (40, 160), |app| {
        let (slot, total) = target(app, 0, "All regions");
        let (_, germany) = target(app, 0, "Germany");
        // A few pixels into the row's name, at the height of its bar.
        let x =
            u32::from(slot.at.0) * u32::from(app.cell.0) + u32::try_from(total.left + 6).unwrap();
        let y = u32::from(slot.at.1) * u32::from(app.cell.1)
            + u32::try_from(i32::midpoint(germany.top, germany.bottom)).unwrap();
        let bar =
            u32::from(slot.at.0) * u32::from(app.cell.0) + u32::try_from(germany.left).unwrap();
        assert!(x < bar, "the point {x} is left of Germany's bar at {bar}");
        let row = germany.row;
        let under = app.target(x, y).map(|(s, h)| app.slots[s].hits[h].row);
        assert_eq!(under, Some(row), "Germany's name is a target for its row");
        let (s, h) = app.target(x, y).unwrap();
        let named = &app.slots[s];
        assert_eq!(
            app.hint(named, &named.hits[h]).0,
            hint(app, 0, "Germany"),
            "the name offers what the bar offers"
        );
        app.handle(&[press(x, y)]).unwrap();
        assert_eq!(focus(app).as_deref(), Some("Germany"), "{}", said(app));
    });
}
