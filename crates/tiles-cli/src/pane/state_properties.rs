//! Properties of the pane's interaction state (ADR-065), checked on
//! generated dashboards and generated clicks and keys, with shrinking. A
//! session is a dashboard of cards and what a person does on it: hide or
//! show a series through its legend, focus a mark's value, step a card's
//! sort with `s`. A failure prints the smallest session proptest found and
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

use super::board;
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
    (form, rows, any::<bool>()).prop_filter_map("the intent parses", |(form, rows, with_series)| {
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
        let json = serde_json::json!({
            "v": 1, "form": form, "title": "Sales by week",
            "claim": {"kind": "compare", "tone": "neutral"},
            "fields": fields, "data": {"rows": rows},
        });
        tiles_intent::parse(&json.to_string()).ok()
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
}
