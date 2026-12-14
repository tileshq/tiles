//! `pane-state`: a dashboard on `tiles pane` and what a person does on it,
//! through the pane's interaction state (ADR-065): one state every step
//! changes, kept or refused as a whole, and facts about the cards it draws.
//!
//! tear adds up to three cards, each one of the forms the pane may sort or
//! hide, its rows one per category and series; then clicks legend entries,
//! clicks marks and presses `s` over cards. Each step works on a copy of the
//! state, as the pane does, and a step the pane refuses leaves it as it
//! was. After every step the cards as drawn hold these facts:
//!
//! - `row-twice`: no card shows a row twice, and every row it shows is one
//!   of its own.
//! - `keeps-a-series`: a card with series shows at least one.
//! - `shows-again`: showing every hidden series again, with no focus and no
//!   sort, gives every card back as it came.
//! - `sort-keeps-rows`, `sort-together`, `sort-ranked`: a sorted card shows
//!   the rows it showed unsorted, each category's rows together, ranked by
//!   their totals.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World, expect_eq, g};
use tiles_engine::Form;
use tiles_intent::{Cell, Intent};

use crate::board;
use crate::state::{Order, State, series};

/// The host's name in the test.
const HOST: &str = "pane";

static FORMS: LazyLock<Vec<Form>> =
    LazyLock::new(|| tiles_engine::forms::load(None).unwrap_or_default());

/// The forms a card may take.
const CARD_FORMS: [&str; 6] = [
    "column",
    "grouped-bar",
    "stacked-bar",
    "dot-plot",
    "line",
    "bar",
];

/// Category labels, some of them the start of another, as weeks are.
const LABELS: [&str; 8] = ["W1", "W10", "W2", "W3", "Porto", "Port", "Lisbon", "Braga"];

/// Series names.
const SERIES: [&str; 3] = ["Espresso", "Filter", "Decaf"];

/// Most cards on the dashboard.
const MOST_CARDS: usize = 3;

/// One step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PaneAction {
    /// A card joins the dashboard: `CARD_FORMS[form]`, with a series column
    /// when `series`, and a row for each `(label, series, value)`, the first
    /// of a label and series kept.
    Card {
        form: usize,
        series: bool,
        rows: Vec<(usize, usize, Option<i32>)>,
    },
    /// A click on card `card`'s legend entry for its `nth` series.
    Legend { card: usize, nth: usize },
    /// A click on card `card`'s mark for its row `row`.
    Mark { card: usize, row: usize },
    /// `s` over card `card`.
    Sort { card: usize },
}

/// The card `action` adds, if its intent parses.
fn card(form: usize, with_series: bool, rows: &[(usize, usize, Option<i32>)]) -> Option<Intent> {
    let mut seen = Vec::new();
    let rows: Vec<Value> = rows
        .iter()
        .map(|&(x, s, y)| {
            (
                x % LABELS.len(),
                if with_series { s % SERIES.len() } else { 0 },
                y,
            )
        })
        .filter(|&(x, s, _)| {
            let new = !seen.contains(&(x, s));
            seen.push((x, s));
            new
        })
        .map(|(x, s, y)| {
            let mut row = json!({"week": LABELS[x], "sales": y});
            if with_series {
                row["product"] = SERIES[s].into();
            }
            row
        })
        .collect();
    let mut fields = json!({"x": "week", "y": "sales"});
    if with_series {
        fields["series"] = "product".into();
    }
    let json = json!({
        "v": 1, "form": CARD_FORMS[form % CARD_FORMS.len()], "title": "Sales by week",
        "claim": {"kind": "compare", "tone": "neutral"},
        "fields": fields, "data": {"rows": rows},
    });
    tiles_intent::parse(&json.to_string()).ok()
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

/// The dashboard and what the person picked on it.
pub struct Pane {
    call: Vec<Intent>,
    state: State,
}

impl Pane {
    fn act(&mut self, action: &PaneAction) -> Result<(), Failure> {
        let (call, state) = (&self.call, &self.state);
        let shown = state.apply(call, &FORMS);
        let mut next = state.clone();
        let taken = match *action {
            PaneAction::Card {
                form,
                series: with_series,
                ref rows,
            } => {
                if call.len() < MOST_CARDS
                    && let Some(intent) = card(form, with_series, rows)
                {
                    self.call.push(intent);
                }
                false
            }
            PaneAction::Legend { card, nth } if card < call.len() => {
                let names = state.base(call, card).map(series).unwrap_or_default();
                !names.is_empty() && next.toggle(call, card, &names[nth % names.len()]).is_ok()
            }
            PaneAction::Mark { card, row } if card < call.len() => {
                let row = row % shown[card].table.rows.len().max(1);
                next.focus = match board::pick(&shown, card, row, &FORMS) {
                    Some(p) if !state.focuses(&p) => Some(p),
                    _ => None,
                };
                true
            }
            PaneAction::Sort { card } if card < call.len() => next.sort(&shown[card], card).is_ok(),
            _ => false,
        };
        if taken {
            self.state = next;
        }
        self.holds()
    }

    /// The facts of the module's doc, on the cards as drawn now.
    fn holds(&self) -> Result<(), Failure> {
        let (call, state) = (&self.call, &self.state);
        let shown = state.apply(call, &FORMS);
        expect_eq!("cards", shown.len(), call.len());
        for (card, (drawn_card, own)) in shown.iter().zip(call).enumerate() {
            let own_rows: Vec<_> = own.table.rows.iter().map(|r| drawn(r)).collect();
            let mut seen = Vec::new();
            for row in &drawn_card.table.rows {
                let row = drawn(row);
                if seen.contains(&row) || !own_rows.contains(&row) {
                    return Err(Failure::assert(
                        "row-twice",
                        format!("card {card} shows {row:?} twice or not its own"),
                    ));
                }
                seen.push(row);
            }
            if !series(own).is_empty() && series(drawn_card).is_empty() {
                return Err(Failure::assert(
                    "keeps-a-series",
                    format!("card {card} shows no series"),
                ));
            }
        }
        let mut again = state.clone();
        for (card, hidden) in state.hidden.clone() {
            for name in hidden {
                if again.toggle(call, card, &name).is_err() {
                    return Err(Failure::assert(
                        "shows-again",
                        format!("{name} stays hidden"),
                    ));
                }
            }
        }
        again.focus = None;
        again.sorts.clear();
        expect_eq!("shows-again", again.is_empty(), true);
        expect_eq!("shows-again", again.apply(call, &FORMS) == *call, true);
        let unsorted = State {
            sorts: std::collections::BTreeMap::new(),
            ..state.clone()
        }
        .apply(call, &FORMS);
        for (&card, order) in &state.sorts {
            sorted(card, *order, &unsorted[card], &shown[card])?;
        }
        Ok(())
    }
}

/// The sort facts for card `card`, `before` unsorted and `after` sorted.
fn sorted(card: usize, order: Order, before: &Intent, after: &Intent) -> Result<(), Failure> {
    let mut unsorted: Vec<_> = before.table.rows.iter().map(|r| drawn(r)).collect();
    let mut kept: Vec<_> = after.table.rows.iter().map(|r| drawn(r)).collect();
    unsorted.sort();
    kept.sort();
    expect_eq!("sort-keeps-rows", unsorted, kept);
    let (Some(x), Some(y)) = (after.column("x"), after.column("y")) else {
        return Ok(());
    };
    let mut ranked: Vec<(String, f64)> = Vec::new();
    for row in &after.table.rows {
        let label = row[x].label();
        let value = row[y].number().unwrap_or(0.0);
        match ranked.last_mut() {
            Some((last, total)) if *last == label => *total += value,
            _ => {
                if ranked.iter().any(|(seen, _)| *seen == label) {
                    return Err(Failure::assert(
                        "sort-together",
                        format!("card {card}: {label} comes apart"),
                    ));
                }
                ranked.push((label, value));
            }
        }
    }
    for w in ranked.windows(2) {
        let ok = match order {
            Order::Desc => w[0].1 >= w[1].1,
            Order::Asc => w[0].1 <= w[1].1,
        };
        if !ok {
            return Err(Failure::assert(
                "sort-ranked",
                format!("card {card} {order:?}: {ranked:?}"),
            ));
        }
    }
    Ok(())
}

pub struct PaneHost;

impl Host for PaneHost {
    type App = Pane;
    type Action = PaneAction;
    type Reply = ();
    type Snap = Value;

    fn open(&self, _ctx: &HostCtx) -> Result<Pane, Failure> {
        Ok(Pane {
            call: Vec::new(),
            state: State::default(),
        })
    }

    fn act(&self, app: &mut Pane, action: PaneAction, _ctx: &HostCtx) -> Result<(), Failure> {
        app.act(&action)
    }

    fn observe(&self, app: &Pane, _ctx: &HostCtx) -> Option<Value> {
        let rows: Vec<Vec<Vec<String>>> = app
            .state
            .apply(&app.call, &FORMS)
            .iter()
            .map(|i| i.table.rows.iter().map(|r| drawn(r)).collect())
            .collect();
        Some(json!({
            "cards": rows,
            "hidden": app.state.hidden,
            "sorts": app.state.sorts.iter().map(|(c, o)| (c.to_string(), o.name())).collect::<Vec<_>>(),
            "focus": app.state.focus.as_ref().map(|f| format!("{} = {}", f.column, f.value)),
        }))
    }
}

pub struct PaneStateTest;

impl Test for PaneStateTest {
    type State = ();
    type Action = PaneAction;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: "pane-state".to_owned(),
            description: Some(
                "legend clicks, mark clicks and sorts on a dashboard through the pane's state"
                    .to_owned(),
            ),
            max_steps: Some(16),
            bug: None,
            services: None,
            hosts: vec![HOST.to_owned()],
            concurrency: None,
            allow_pending: None,
            processes: None,
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host(HOST, PaneHost)
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<PaneAction>> {
        let app = w.app::<Pane>(HOST);
        let cards = app.call.len();
        let mut choices = Vec::new();
        if cards < MOST_CARDS {
            let row = g::tuple([g::int(0, 7), g::int(0, 2), g::option(g::int(-3, 5))]);
            choices.push(
                Choice::generated(
                    "card",
                    g::object([
                        ("kind", g::constant("card")),
                        ("form", g::int(0, 5)),
                        ("series", g::boolean()),
                        ("rows", g::array(row).min_len(1).max_len(13)),
                    ]),
                )
                .weight(if cards == 0 { 8 } else { 1 }),
            );
        }
        if cards > 0 {
            let last = i64::try_from(cards - 1).unwrap_or(0);
            choices.extend([
                Choice::generated(
                    "legend",
                    g::object([
                        ("kind", g::constant("legend")),
                        ("card", g::int(0, last)),
                        ("nth", g::int(0, 2)),
                    ]),
                )
                .weight(3),
                Choice::generated(
                    "mark",
                    g::object([
                        ("kind", g::constant("mark")),
                        ("card", g::int(0, last)),
                        ("row", g::int(0, 23)),
                    ]),
                )
                .weight(2),
                Choice::generated(
                    "sort",
                    g::object([("kind", g::constant("sort")), ("card", g::int(0, last))]),
                )
                .weight(3),
            ]);
        }
        choices
    }

    fn act(&self, w: &mut World<'_, ()>, action: PaneAction) -> Result<(), Failure> {
        w.send(HOST, action);
        Ok(())
    }
}
