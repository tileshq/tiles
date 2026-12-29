//! Properties of the pane's interaction state (ADR-065), checked on
//! generated dashboards and generated clicks and keys, with shrinking. A
//! session is a dashboard of cards and what a person does on it: hide or
//! show a series through its legend, focus a mark's value, step a card's
//! sort with `s`, scroll a dashboard taller than the pane. A failure prints the smallest session proptest found and
//! its seed; it is saved in `proptest-regressions/pane/state_properties.txt`
//! under the crate, which every run tries first.
//!
//! `PROPTEST_CASES` sets how many sessions each property tries: CI fixes it
//! on pull requests and raises it in the nightly run.

use std::sync::LazyLock;

use proptest::prelude::*;
use proptest::sample::Index;
use tiles_engine::Form;
use tiles_intent::{Cell, Intent};

use super::board::{self, Slot};
use super::scroll::{self, Page};
use super::state::{State, series};

static FORMS: LazyLock<Vec<Form>> = LazyLock::new(|| tiles_engine::forms::load(None).unwrap());

/// Category labels, some of them the start of another, as weeks are.
const LABELS: [&str; 8] = ["W1", "W10", "W2", "W3", "Porto", "Port", "Lisbon", "Braga"];

/// Series names.
const SERIES: [&str; 3] = ["Espresso", "Filter", "Decaf"];

/// A card: one of the forms whose rows the pane may sort or hide, its rows
/// one per category and series, each value a small number or missing so
/// totals tie.
fn card() -> impl Strategy<Value = Intent> {
    card_json().prop_filter_map("the intent parses", |json| {
        tiles_intent::parse(&json.to_string()).ok()
    })
}

/// [`card`] as the call's JSON.
fn card_json() -> impl Strategy<Value = serde_json::Value> {
    let form = prop::sample::select(vec![
        "column",
        "grouped-bar",
        "stacked-bar",
        "dot-plot",
        "line",
        "bar",
    ]);
    let rows = prop::collection::btree_map(
        (0..LABELS.len(), 0..SERIES.len()),
        prop_oneof![4 => (-3i32..6).prop_map(Some), 1 => Just(None)],
        1..14,
    );
    (form, rows, any::<bool>()).prop_map(|(form, rows, with_series)| {
        let rows: Vec<serde_json::Value> = rows
            .into_iter()
            .filter(|((_, s), _)| with_series || *s == 0)
            .map(|((x, s), y)| {
                let mut row = serde_json::json!({"week": LABELS[x], "sales": y});
                if with_series {
                    row["product"] = SERIES[s].into();
                }
                row
            })
            .collect();
        let mut fields = serde_json::json!({"x": "week", "y": "sales"});
        if with_series {
            fields["series"] = "product".into();
        }
        serde_json::json!({
            "v": 1, "form": form, "title": "Sales by week",
            "claim": {"kind": "compare", "tone": "neutral"},
            "fields": fields, "data": {"rows": rows},
        })
    })
}

/// What a person does on the pane.
#[derive(Debug, Clone)]
enum Act {
    /// A click on a card's legend entry: hides that series, or shows it.
    Legend(Index, Index),
    /// A click on a card's mark: focuses its value, or clears the focus.
    Mark(Index, Index),
    /// `s` over a card.
    Sort(Index),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (any::<Index>(), any::<Index>()).prop_map(|(c, s)| Act::Legend(c, s)),
        (any::<Index>(), any::<Index>()).prop_map(|(c, r)| Act::Mark(c, r)),
        any::<Index>().prop_map(Act::Sort),
    ]
}

/// A dashboard and what a person did on it.
fn session() -> impl Strategy<Value = (Vec<Intent>, Vec<Act>)> {
    (
        prop::collection::vec(card(), 1..4),
        prop::collection::vec(act(), 0..12),
    )
}

/// The state after `acts` on `call`, as the pane steps it: each step works
/// on a copy, and a step the pane refuses leaves the state as it was.
fn played(call: &[Intent], acts: &[Act]) -> State {
    let mut state = State::default();
    for act in acts {
        let shown = state.apply(call, &FORMS);
        let mut next = state.clone();
        let taken = match act {
            Act::Legend(c, s) => {
                let card = c.index(call.len());
                let names = state.base(call, card).map(series).unwrap_or_default();
                !names.is_empty()
                    && next
                        .toggle(call, card, &names[s.index(names.len())])
                        .is_ok()
            }
            Act::Mark(c, r) => {
                let card = c.index(call.len());
                let row = r.index(shown[card].table.rows.len().max(1));
                next.focus = match board::pick(&shown, card, row, &FORMS) {
                    Some(p) if !state.focuses(&p) => Some(p),
                    _ => None,
                };
                true
            }
            Act::Sort(c) => {
                let card = c.index(call.len());
                next.sort(&shown[card], card).is_ok()
            }
        };
        if taken {
            state = next;
        }
    }
    state
}

/// One cell of the pane in device pixels.
const CELL: (u16, u16) = (16, 32);

thread_local! {
    static PAINTER: tiles_mcp::card::EnginePainter =
        tiles_mcp::card::EnginePainter::new().unwrap();
}

/// A dashboard of two to eight cards in rows of one or two under a
/// heading, often taller than the pane, laid out as the pane lays it out
/// at a width of 60 to 199 columns: each card's slot and its hover
/// targets.
fn dashboard() -> impl Strategy<Value = Vec<Slot>> {
    (
        prop::collection::vec(card_json(), 2..9),
        any::<bool>(),
        60u16..200,
    )
        .prop_filter_map("the dashboard lays out", |(cards, pairs, cols)| {
            let mut first = cards[0].clone();
            let rest: Vec<serde_json::Value> = cards[1..]
                .chunks(if pairs { 2 } else { 1 })
                .map(|r| serde_json::Value::from(r.to_vec()))
                .collect();
            first["dashboard"] = serde_json::json!({"title": "Sales"});
            first["rows"] = rest.into();
            PAINTER.with(|painter| laid_out(&first.to_string(), painter, cols))
        })
}

/// The slots of the call `json` laid out `cols` columns wide.
fn laid_out(json: &str, painter: &tiles_mcp::card::EnginePainter, cols: u16) -> Option<Vec<Slot>> {
    let refuse = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| {
        Err::<tiles_mcp::card::Fetched, _>("rows only".to_string())
    };
    let call = tiles_mcp::card::Call::read(json, painter, &refuse).ok()?;
    let look = tiles_mcp::card::Look {
        term_cols: cols,
        cell_px: (f32::from(CELL.0), f32::from(CELL.1)),
        ..tiles_mcp::card::Look::default()
    };
    let (laid, _) = call
        .lay_out_pane(&call.intents, painter, &look, None)
        .ok()?;
    Some(
        laid.cards
            .into_iter()
            .map(|c| Slot {
                intent: None,
                align: c.align,
                at: c.at,
                cells: c.cells,
                hits: tiles_engine::hit::hit_map(&c.scene, look.scale),
                legend: Vec::new(),
                scene: c.scene,
            })
            .collect(),
    )
}

/// What a person does to the page: scroll some rows, press Home or End,
/// or resize the pane to a height.
#[derive(Debug, Clone)]
enum Turn {
    Rows(isize),
    Home,
    End,
    Resize(u16),
}

fn turn() -> impl Strategy<Value = Turn> {
    prop_oneof![
        4 => (-80isize..80).prop_map(Turn::Rows),
        1 => Just(Turn::Home),
        1 => Just(Turn::End),
        1 => (2u16..80).prop_map(Turn::Resize),
    ]
}

/// The slot and the target under page pixel `x`, `y`, read from the
/// layout alone: no view, no offset.
fn laid_hit(slots: &[Slot], x: u32, y: u32) -> Option<(usize, usize)> {
    let (cw, ch) = (u32::from(CELL.0), u32::from(CELL.1));
    slots.iter().enumerate().find_map(|(i, s)| {
        let (left, top) = (u32::from(s.at.0) * cw, u32::from(s.at.1) * ch);
        let inside = (left..left + u32::from(s.cells.0) * cw).contains(&x)
            && (top..top + u32::from(s.cells.1) * ch).contains(&y);
        if !inside {
            return None;
        }
        let (dx, dy) = (i32::try_from(x - left).ok()?, i32::try_from(y - top).ok()?);
        let found = tiles_engine::hit::hit_at(&s.hits, dx, dy)?;
        Some((i, s.hits.iter().position(|h| std::ptr::eq(h, found))?))
    })
}

/// A row as the card draws it: each cell's label, `-` for none.
fn drawn(row: &[Cell]) -> Vec<String> {
    row.iter()
        .map(|c| match c {
            Cell::Null => "-".into(),
            c => c.label(),
        })
        .collect()
}

proptest! {
    /// Whatever a person hides, focuses and sorts, a pane never shows a
    /// row twice, and every row it shows is one of its card's own.
    #[test]
    fn a_pane_never_shows_a_row_twice((call, acts) in session()) {
        let state = played(&call, &acts);
        let shown = state.apply(&call, &FORMS);
        prop_assert_eq!(shown.len(), call.len());
        for (card, (shown, own)) in shown.iter().zip(&call).enumerate() {
            let own: Vec<_> = own.table.rows.iter().map(|r| drawn(r)).collect();
            let mut seen = Vec::new();
            for row in &shown.table.rows {
                let row = drawn(row);
                prop_assert!(!seen.contains(&row), "card {} shows {:?} twice", card, row);
                prop_assert!(own.contains(&row), "card {} shows {:?}, not its own", card, row);
                seen.push(row);
            }
        }
    }

    /// A card always keeps a series to show, and showing every hidden
    /// series again, with no focus and no sort, gives every card back as
    /// it came.
    #[test]
    fn a_card_keeps_a_series_and_showing_every_series_again_gives_it_back(
        (call, acts) in session(),
    ) {
        let mut state = played(&call, &acts);
        let shown = state.apply(&call, &FORMS);
        for (card, (shown, own)) in shown.iter().zip(&call).enumerate() {
            prop_assert!(
                series(own).is_empty() || !series(shown).is_empty(),
                "card {} shows no series", card
            );
        }
        for (card, hidden) in state.hidden.clone() {
            for name in hidden {
                prop_assert!(state.toggle(&call, card, &name).is_ok(), "{} stays hidden", name);
            }
        }
        state.focus = None;
        state.sorts.clear();
        prop_assert!(state.is_empty(), "{:?}", state);
        prop_assert_eq!(state.apply(&call, &FORMS), call);
    }

    /// A sort shows every row the card showed before it, each category's
    /// rows together, the categories ranked by their totals.
    #[test]
    fn a_sort_keeps_every_row_and_each_categorys_rows_together((call, acts) in session()) {
        let state = played(&call, &acts);
        let unsorted = State { sorts: std::collections::BTreeMap::new(), ..state.clone() }.apply(&call, &FORMS);
        let shown = state.apply(&call, &FORMS);
        for (card, order) in &state.sorts {
            let (before, after) = (&unsorted[*card], &shown[*card]);
            let mut a: Vec<_> = before.table.rows.iter().map(|r| drawn(r)).collect();
            let mut b: Vec<_> = after.table.rows.iter().map(|r| drawn(r)).collect();
            a.sort();
            b.sort();
            prop_assert_eq!(a, b, "card {} lost or gained a row", card);
            let (Some(x), Some(y)) = (after.column("x"), after.column("y")) else {
                continue;
            };
            // Each category's total, in the order the categories now stand.
            let mut ranked: Vec<(String, f64)> = Vec::new();
            for row in &after.table.rows {
                let label = row[x].label();
                let value = row[y].number().unwrap_or(0.0);
                match ranked.last_mut() {
                    Some((l, t)) if *l == label => *t += value,
                    _ => {
                        prop_assert!(
                            ranked.iter().all(|(l, _)| *l != label),
                            "card {}: {} comes apart", card, label
                        );
                        ranked.push((label, value));
                    }
                }
            }
            for w in ranked.windows(2) {
                let ok = match order {
                    super::state::Order::Desc => w[0].1 >= w[1].1,
                    super::state::Order::Asc => w[0].1 <= w[1].1,
                };
                prop_assert!(ok, "card {} {:?}: {:?}", card, order, ranked);
            }
        }
    }

    /// Whatever a person scrolls and however the pane is resized, the page
    /// stands between its top and its last row on the view's last, a
    /// page at its foot stays there through a resize, a pointer anywhere in the view and every mark's middle in view hit
    /// the card and the mark the layout puts under them on the page, and
    /// the status line hits nothing.
    #[test]
    fn a_scrolled_pointer_hits_what_the_layout_puts_under_it(
        slots in dashboard(),
        turns in prop::collection::vec(turn(), 0..12),
        start in 2u16..80,
        x in any::<Index>(),
        y in any::<Index>(),
    ) {
        let rows = scroll::page_rows(&slots);
        let (mut page, mut view) = (Page::default(), start);
        for t in &turns {
            // A page whose last row is on the view's last keeps it there
            // when the view changes.
            let foot = Page::most(rows, view) > 0 && page.offset == Page::most(rows, view);
            match *t {
                Turn::Rows(by) => { page.by(by, rows, view); }
                Turn::Home => { page.by(isize::MIN, rows, view); }
                Turn::End => { page.by(isize::MAX, rows, view); }
                Turn::Resize(to) => {
                    view = to;
                    page.clamp(rows, view, false);
                    if foot {
                        prop_assert_eq!(page.offset, Page::most(rows, view), "the foot kept");
                    }
                }
            }
            prop_assert!(page.offset <= Page::most(rows, view), "{:?} past the foot", page);
        }
        let (cw, ch) = (u32::from(CELL.0), u32::from(CELL.1));
        let down = u32::from(page.offset) * ch;
        let width = slots.iter().map(|s| u32::from(s.at.0) + u32::from(s.cells.0)).max().unwrap_or(1) * cw;
        let px = u32::try_from(x.index(usize::try_from(width).unwrap())).unwrap();
        let py = u32::try_from(y.index(usize::from(view) * usize::from(CELL.1))).unwrap();
        prop_assert_eq!(
            scroll::hit(&slots, CELL, page, view, px, py),
            laid_hit(&slots, px, py + down)
        );
        for (i, s) in slots.iter().enumerate() {
            for h in &s.hits {
                let mid = |a: i32, b: i32| u32::try_from(i32::midpoint(a, b).max(0)).unwrap();
                let mx = u32::from(s.at.0) * cw + mid(h.left, h.right);
                let my = u32::from(s.at.1) * ch + mid(h.top, h.bottom);
                let Some(vy) = my.checked_sub(down).filter(|v| *v < u32::from(view) * ch) else {
                    continue;
                };
                prop_assert_eq!(
                    scroll::hit(&slots, CELL, page, view, mx, vy),
                    laid_hit(&slots, mx, my),
                    "slot {}", i
                );
            }
        }
        let status = u32::from(view) * ch + py % ch;
        prop_assert_eq!(scroll::hit(&slots, CELL, page, view, px, status), None);
    }
}
