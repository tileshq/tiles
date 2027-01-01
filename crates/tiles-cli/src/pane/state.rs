//! The pane's interaction state (ADR-065): what the user picked, as one
//! value every card's scene is laid out from. A click on a mark focuses
//! its value on every card (ADR-070), a click on a legend entry hides that series on its card,
//! `s` sorts the card under the pointer, and `d` drills into a period of a
//! card drawn from an Omni date field. Pure logic over intents, no terminal
//! and no network: a drill's rows arrive through [`Drilled`], fetched by
//! the caller through the source seam.

use std::collections::{BTreeMap, BTreeSet};

use tiles_engine::Form;
use tiles_intent::source::{DataSource, OmniSource};
use tiles_intent::{Cell, Intent, Lead, Request};

use super::board::{self, Selection};

/// The forms whose bars or dots stand in the order their rows come in, one
/// per category, which the user may change. A bar chart and a lollipop
/// rank their rows themselves, largest first, and a line, area, slope or
/// waterfall keeps its order in time.
const SORTABLE: [&str; 6] = [
    "column",
    "dot-plot",
    "dumbbell",
    "grouped-bar",
    "stacked-bar",
    "stacked-100-bar",
];

/// Omni's date timeframes, coarsest first: a drill goes one step finer.
pub const TIMEFRAMES: [&str; 5] = ["year", "quarter", "month", "week", "date"];

/// A card's sort, which `s` steps through: largest first, smallest first,
/// then the order the card came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Largest first.
    Desc,
    /// Smallest first.
    Asc,
}

impl Order {
    /// The sort after this one; `None` is the card's own order.
    #[must_use]
    pub fn next(current: Option<Self>) -> Option<Self> {
        match current {
            None => Some(Self::Desc),
            Some(Self::Desc) => Some(Self::Asc),
            Some(Self::Asc) => None,
        }
    }

    /// Its name on the status line.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Desc => "largest first",
            Self::Asc => "smallest first",
        }
    }
}

/// One drill level of a card: the query asked, the period it narrows to,
/// and the card it draws.
#[derive(Debug, Clone, PartialEq)]
pub struct Drilled {
    /// The request with the finer timeframe, which a further drill starts
    /// from.
    pub request: Request,
    /// The coarser column and the period's label in it.
    pub within: (String, String),
    /// The card: the fetched rows inside every period drilled into.
    pub intent: Intent,
}

/// What the user picked on the pane.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    /// The value a click on a mark focused (ADR-070).
    pub focus: Option<Selection>,
    /// Series hidden per card, by its index, through its legend.
    pub hidden: BTreeMap<usize, BTreeSet<String>>,
    /// Each sorted card's order.
    pub sorts: BTreeMap<usize, Order>,
    /// Each drilled card's levels, the deepest last.
    pub drills: BTreeMap<usize, Vec<Drilled>>,
}

impl State {
    /// Whether nothing is picked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.focus.is_none()
            && self.hidden.is_empty()
            && self.sorts.is_empty()
            && self.drills.is_empty()
    }

    /// Asserts, in a build with debug assertions, what every state the
    /// pane draws holds by design, for a call of `cards` cards.
    pub fn check(&self, cards: usize) {
        debug_assert!(
            self.hidden.values().all(|names| !names.is_empty()),
            "no card keeps an empty set of hidden series"
        );
        debug_assert!(
            self.drills.values().all(|levels| !levels.is_empty()),
            "no card keeps an empty list of drill levels"
        );
        debug_assert!(
            self.hidden
                .keys()
                .chain(self.sorts.keys())
                .chain(self.drills.keys())
                .all(|card| *card < cards),
            "every card hidden, sorted or drilled is a card of the call"
        );
        debug_assert!(
            self.focus.as_ref().is_none_or(|f| f.card < cards),
            "the focused value was clicked on a card of the call"
        );
    }

    /// The intent card `card` draws before any focus, hide or sort: its
    /// deepest drill, else the call's own.
    #[must_use]
    pub fn base<'a>(&'a self, call: &'a [Intent], card: usize) -> Option<&'a Intent> {
        self.drills
            .get(&card)
            .and_then(|levels| levels.last())
            .map(|d| &d.intent)
            .or_else(|| call.get(card))
    }

    /// The intents the cards draw: each card's [`State::base`], its hidden
    /// series left out, the focus applied, then its sort.
    /// `forms` are the engine's, to tell which columns a card highlights by.
    #[must_use]
    pub fn apply(&self, call: &[Intent], forms: &[Form]) -> Vec<Intent> {
        self.check(call.len());
        let mut out: Vec<Intent> = (0..call.len())
            .filter_map(|i| self.base(call, i).cloned())
            .collect();
        for (card, names) in &self.hidden {
            if let Some(intent) = out.get_mut(*card) {
                *intent = without(intent, names);
            }
        }
        let mut out = board::apply(&out, self.focus.as_ref(), forms);
        for (card, order) in &self.sorts {
            if let Some(intent) = out.get_mut(*card) {
                *intent = sorted(intent, *order);
            }
        }
        out
    }

    /// By its index, the intent each card keeps its colours from: for a
    /// card that hides series, the card as it would draw with them all
    /// shown, focused where it takes the focus and sorted as it is; for a
    /// sorted card that hides none, the unsorted card, focused as it is.
    /// The engine lays the card out against it, so each series left keeps
    /// the colour it has there (ADR-214) and each bar keeps the colour of
    /// its category in the call's order.
    #[must_use]
    pub fn whole(&self, call: &[Intent], forms: &[Form]) -> BTreeMap<usize, Intent> {
        let mut out = BTreeMap::new();
        for &card in self.sorts.keys() {
            if self.hidden.contains_key(&card) {
                continue;
            }
            let Some(base) = self.base(call, card) else {
                continue;
            };
            let all = board::apply(std::slice::from_ref(base), self.focus.as_ref(), forms);
            if let Some(all) = all.into_iter().next() {
                out.insert(card, all);
            }
        }
        for (&card, names) in &self.hidden {
            let Some(base) = self.base(call, card) else {
                continue;
            };
            // A card that hides the focused value draws as its call says,
            // and so does the card it keeps its colours from.
            let focus = self
                .focus
                .as_ref()
                .filter(|f| board::takes(&without(base, names), forms, &f.column, &f.value));
            let mut all = board::apply(std::slice::from_ref(base), focus, forms);
            let Some(mut all) = all.pop() else {
                continue;
            };
            if let Some(order) = self.sorts.get(&card) {
                all = sorted(&all, *order);
            }
            out.insert(card, all);
        }
        out
    }

    /// [`State::whole`] for the cards as `shown` draws them: each focused
    /// as its card is drawn, whatever the state asks. A card that refused a
    /// focus keeps its picture (ADR-065), and is laid out again against the
    /// card with every series as that picture has it (ADR-214).
    #[must_use]
    pub fn whole_as(
        &self,
        call: &[Intent],
        forms: &[Form],
        shown: &[Intent],
    ) -> BTreeMap<usize, Intent> {
        let unfocused = State {
            focus: None,
            ..self.clone()
        };
        let mut out = unfocused.whole(call, forms);
        for (card, all) in &mut out {
            let Some(drawn) = shown.get(*card).filter(|d| d.lead.is_some()) else {
                continue;
            };
            all.lead = Some(Lead {
                highlight: std::mem::take(&mut all.highlight),
                tone: all.claim.tone,
            });
            all.highlight.clone_from(&drawn.highlight);
            all.claim.tone = drawn.claim.tone;
        }
        out
    }

    /// Hides series `name` on card `card`, or shows it again when hidden.
    /// A card keeps at least one series: hiding its last is refused.
    ///
    /// # Errors
    ///
    /// The series is the last one the card shows.
    pub fn toggle(&mut self, call: &[Intent], card: usize, name: &str) -> Result<(), String> {
        let names = self.base(call, card).map(series).unwrap_or_default();
        // A refusal returns before anything changes: no empty set is left.
        let was = self.hidden.get(&card);
        let hides = |s: &str| was.is_some_and(|h| h.contains(s));
        if !hides(name) && names.iter().filter(|s| !hides(s)).count() <= 1 {
            // The name is a label from the card's rows: it shows only as
            // pixels, never as the status line's text.
            return Err("that series is the last on its card".into());
        }
        let hidden = self.hidden.entry(card).or_default();
        if !hidden.remove(name) {
            hidden.insert(name.to_string());
        }
        self.hidden.retain(|_, h| !h.is_empty());
        Ok(())
    }

    /// Whether `picked` is the focused value: the same column and value,
    /// on whichever card it was clicked.
    #[must_use]
    pub fn focuses(&self, picked: &Selection) -> bool {
        self.focus
            .as_ref()
            .is_some_and(|f| f.column == picked.column && f.value == picked.value)
    }

    /// Drops the focus when its card's drill level differs from
    /// `prev`'s: the card now draws another period, which the selection
    /// was not made on.
    pub fn redrilled(&mut self, prev: &Self) {
        if self
            .focus
            .as_ref()
            .is_some_and(|f| self.depth(f.card) != prev.depth(f.card))
        {
            self.focus = None;
        }
    }

    /// How many drill levels card `card` is down.
    fn depth(&self, card: usize) -> usize {
        self.drills.get(&card).map_or(0, Vec::len)
    }

    /// Gives each card in `refused`, the cards that kept their picture,
    /// its drill levels, hidden series and sort from `prev`, so the state
    /// records only what the cards draw.
    pub fn keep(&mut self, prev: &Self, refused: &[usize]) {
        for &card in refused {
            restore(&mut self.drills, &prev.drills, card);
            restore(&mut self.hidden, &prev.hidden, card);
            restore(&mut self.sorts, &prev.sorts, card);
        }
    }

    /// Steps card `card`'s sort, skipping an order its rows, `intent` as
    /// drawn, already stand in; or says the card has no order to change.
    ///
    /// # Errors
    ///
    /// The card's form keeps its own order.
    pub fn sort(&mut self, intent: &Intent, card: usize) -> Result<Option<Order>, String> {
        if !sorts(intent) {
            return Err(format!(
                "a {} keeps its own order; s sorts columns, stacks and dots",
                intent.form
            ));
        }
        let mut next = Order::next(self.sorts.get(&card).copied());
        if let Some(o) = next
            && sorted(intent, o).table == intent.table
        {
            next = Order::next(next);
        }
        match next {
            Some(o) => self.sorts.insert(card, o),
            None => self.sorts.remove(&card),
        };
        Ok(next)
    }
}

/// Whether `s` sorts a card drawn from `intent`: its form draws one mark
/// or group per category in an order the user may change.
#[must_use]
pub fn sorts(intent: &Intent) -> bool {
    SORTABLE.contains(&intent.form.as_str())
}

/// Whether `d` drills a card drawn from `request`: its rows come from an
/// Omni date field that has a finer timeframe, and the query has room for
/// it among the fields Omni takes.
#[must_use]
pub fn drills(request: &Request) -> bool {
    drill_fields(request).is_ok()
}

/// What `d` asks Omni for to drill a card drawn from `request`: the
/// query's source, the drilled field, the next finer one, and the fields
/// fetched with the finer one beside the drilled one.
fn drill_fields(
    request: &Request,
) -> Result<(&OmniSource, &String, String, Vec<String>), &'static str> {
    let (Some(source), Some(x)) = (request.omni(), request.fields.get("x")) else {
        return Err("d drills only a card drawn from an Omni date field");
    };
    let Some(next) = finer(x) else {
        return Err(if x.contains('[') {
            "this card is at Omni's finest timeframe"
        } else {
            "d drills only a card drawn from an Omni date field"
        });
    };
    let mut fields = source.fields.clone();
    if !fields.contains(&next) {
        if fields.len() >= tiles_intent::source::MAX_COLUMNS {
            return Err("this card already fetches the most fields Omni takes");
        }
        let at = fields
            .iter()
            .position(|f| f == x)
            .map_or(fields.len(), |i| i + 1);
        fields.insert(at, next.clone());
    }
    Ok((source, x, next, fields))
}

/// Card `card`'s entry in `into` set back to the one in `from`.
fn restore<V: Clone>(into: &mut BTreeMap<usize, V>, from: &BTreeMap<usize, V>, card: usize) {
    match from.get(&card) {
        Some(v) => into.insert(card, v.clone()),
        None => into.remove(&card),
    };
}

/// The distinct labels of `intent`'s series column, in row order. On a
/// card with a line of its own, a row that gives only the line's value is
/// no series.
#[must_use]
pub fn series(intent: &Intent) -> Vec<String> {
    let Some(c) = intent.column("series") else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for row in &intent.table.rows {
        if only_line(intent, row) {
            continue;
        }
        let label = row.get(c).map(Cell::label).unwrap_or_default();
        if !seen.contains(&label) {
            seen.push(label);
        }
    }
    seen
}

/// The series a legend entry drawn as `label` names on `intent`: the one
/// with that name, or the one name a label cut with an ellipsis begins.
#[must_use]
pub fn legend_series(intent: &Intent, label: &str) -> Option<String> {
    let names = series(intent);
    if let Some(exact) = names.iter().find(|n| *n == label) {
        return Some(exact.clone());
    }
    let stem = label.strip_suffix('…')?;
    let mut starts = names.iter().filter(|n| n.starts_with(stem));
    match (starts.next(), starts.next()) {
        (Some(one), None) => Some(one.clone()),
        _ => None,
    }
}

/// Whether `row` gives `intent`'s line a value and its columns none.
fn only_line(intent: &Intent, row: &[Cell]) -> bool {
    let number = |role| {
        intent
            .column(role)
            .and_then(|c| row.get(c))
            .is_some_and(|v| matches!(v, Cell::Number(_)))
    };
    intent.column("line").is_some() && !number("y")
}

/// `intent` without the rows of the series `names`, and without the
/// highlights only those rows held. On a card with a line of its own, a
/// hidden row that carries the line's value keeps it, with no column, and a
/// highlight naming the line stays.
#[must_use]
pub fn without(intent: &Intent, names: &BTreeSet<String>) -> Intent {
    let Some(c) = intent.column("series") else {
        return intent.clone();
    };
    let mut out = intent.clone();
    let line = intent.column("line");
    let y = intent.column("y");
    out.table.rows.retain_mut(|r| {
        if r.get(c).is_none_or(|cell| !names.contains(&cell.label())) {
            return true;
        }
        let keeps = line.is_some_and(|l| matches!(r.get(l), Some(Cell::Number(_))));
        if keeps {
            for i in [Some(c), y].into_iter().flatten() {
                if let Some(cell) = r.get_mut(i) {
                    *cell = Cell::Null;
                }
            }
        }
        keeps
    });
    out.highlight.retain(|h| {
        (line.is_some() && intent.fields.get("line") == Some(h))
            || !names.contains(h)
                && out
                    .table
                    .rows
                    .iter()
                    .any(|r| r.iter().any(|v| v.label() == *h))
    });
    out
}

/// The measure a card's order goes by: `y`, or a dumbbell's `hi`.
fn measure(intent: &Intent) -> Option<usize> {
    intent.column("y").or_else(|| intent.column("hi"))
}

/// `intent` with its rows in `order` of each category's total: a category
/// with several series moves as one, and categories with equal totals keep
/// the order they came in.
#[must_use]
pub fn sorted(intent: &Intent, order: Order) -> Intent {
    let (Some(x), Some(y)) = (intent.column("x"), measure(intent)) else {
        return intent.clone();
    };
    let mut totals: Vec<(String, f64)> = Vec::new();
    for row in &intent.table.rows {
        let label = row.get(x).map(Cell::label).unwrap_or_default();
        let value = match row.get(y) {
            Some(Cell::Number(n)) => *n,
            _ => 0.0,
        };
        match totals.iter_mut().find(|(l, _)| *l == label) {
            Some((_, t)) => *t += value,
            None => totals.push((label, value)),
        }
    }
    let mut ranked: Vec<usize> = (0..totals.len()).collect();
    ranked.sort_by(|a, b| {
        let (ta, tb) = (totals[*a].1, totals[*b].1);
        match order {
            Order::Desc => tb.total_cmp(&ta),
            Order::Asc => ta.total_cmp(&tb),
        }
    });
    let rank = |label: &str| {
        ranked
            .iter()
            .position(|i| totals[*i].0 == label)
            .unwrap_or(usize::MAX)
    };
    let mut out = intent.clone();
    out.table
        .rows
        .sort_by_cached_key(|r| rank(&r.get(x).map(Cell::label).unwrap_or_default()));
    out
}

/// `field` one timeframe finer: `orders.created_at[month]` becomes
/// `orders.created_at[week]`; `None` for a field with no timeframe or at
/// the finest.
#[must_use]
pub fn finer(field: &str) -> Option<String> {
    let open = field.rfind('[')?;
    let frame = field[open + 1..].strip_suffix(']')?;
    let at = TIMEFRAMES.iter().position(|t| *t == frame)?;
    let next = TIMEFRAMES.get(at + 1)?;
    Some(format!("{}[{next}]", &field[..open]))
}

/// The request that drills `request`'s card into the period `label` of
/// its `x` field: the same Omni query with the next finer timeframe beside
/// the drilled one, sorted by it where the query sorted by the drilled one,
/// at the default row limit, its highlight and note dropped since they name
/// the coarser periods.
///
/// # Errors
///
/// The card's rows do not come from an Omni date field with a finer
/// timeframe, or the query already fetches the most fields Omni takes.
pub fn drill(request: &Request, label: &str) -> Result<Request, String> {
    let (source, x, next, fields) = drill_fields(request)?;
    debug_assert!(
        fields.iter().filter(|f| **f == next).count() == 1
            && fields.len() <= tiles_intent::source::MAX_COLUMNS,
        "a drill fetches the finer field once and no more fields than Omni takes"
    );
    let mut sorts = source.sorts.clone();
    for sort in &mut sorts {
        if sort.field == *x && !source.sorts.iter().any(|s| s.field == next) {
            sort.field.clone_from(&next);
        }
    }
    let frame = next.rsplit('[').next().unwrap_or("").trim_end_matches(']');
    let mut out = request.clone();
    out.data = DataSource::Omni(OmniSource {
        topic: source.topic.clone(),
        fields,
        sorts,
        limit: None,
    });
    out.fields.insert("x".into(), next.clone());
    out.clear_highlight();
    out.subtitle = Some(tiles_intent::text::sanitize_truncated(
        &format!("{label} by {frame}"),
        tiles_intent::MAX_SUBTITLE_CHARS,
    ));
    Ok(out)
}

/// `intent` keeping only the rows inside every period of `within`, each a
/// column and the label it must hold.
#[must_use]
pub fn inside(intent: &Intent, within: &[(String, String)]) -> Intent {
    let mut out = intent.clone();
    for (column, label) in within {
        if let Some(c) = out.table.index(column) {
            out.table
                .rows
                .retain(|r| r.get(c).is_some_and(|v| v.label() == *label));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{
        Order, State, drill, drills, finer, inside, legend_series, series, sorted, without,
    };
    use crate::pane::board::Selection;
    use tiles_intent::Intent;

    fn intent(json: &str) -> Intent {
        tiles_intent::parse(json).unwrap()
    }

    fn grouped() -> Intent {
        intent(
            r#"{"v":1,"form":"grouped-bar","title":"Lisbon leads","claim":{"kind":"compare","tone":"good"},
            "fields":{"x":"city","y":"sales","series":"product"},"highlight":["Espresso"],
            "data":{"rows":[
            {"city":"Porto","product":"Espresso","sales":2},{"city":"Porto","product":"Filter","sales":1},
            {"city":"Lisbon","product":"Espresso","sales":5},{"city":"Lisbon","product":"Filter","sales":4},
            {"city":"Braga","product":"Espresso","sales":3},{"city":"Braga","product":"Filter","sales":1}]}}"#,
        )
    }

    fn line() -> Intent {
        intent(
            r#"{"v":1,"form":"line","title":"Orders climb","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"month","y":"orders"},
            "data":{"rows":[{"month":"Jan","orders":1},{"month":"Feb","orders":2}]}}"#,
        )
    }

    fn column(intent: &Intent, name: &str) -> Vec<String> {
        let c = intent.table.index(name).unwrap();
        intent.table.rows.iter().map(|r| r[c].label()).collect()
    }

    #[test]
    fn a_sort_orders_categories_by_their_total_and_keeps_series_together() {
        let desc = sorted(&grouped(), Order::Desc);
        assert_eq!(
            column(&desc, "city"),
            ["Lisbon", "Lisbon", "Braga", "Braga", "Porto", "Porto"]
        );
        assert_eq!(column(&desc, "product")[..2], ["Espresso", "Filter"]);
        let asc = sorted(&grouped(), Order::Asc);
        assert_eq!(column(&asc, "city")[0], "Porto");
    }

    #[test]
    fn s_steps_through_largest_smallest_and_the_cards_own_order() {
        let mut state = State::default();
        assert_eq!(state.sort(&grouped(), 0), Ok(Some(Order::Desc)));
        assert_eq!(state.sort(&grouped(), 0), Ok(Some(Order::Asc)));
        assert_eq!(state.sort(&grouped(), 0), Ok(None));
        assert!(state.is_empty());
        // Rows already largest first go straight to smallest first.
        let ranked = sorted(&grouped(), Order::Desc);
        assert_eq!(state.sort(&ranked, 0), Ok(Some(Order::Asc)));
        assert!(
            state
                .sort(&line(), 1)
                .unwrap_err()
                .contains("keeps its own order")
        );
    }

    #[test]
    fn the_status_line_names_each_sort() {
        assert_eq!(Order::Desc.name(), "largest first");
        assert_eq!(Order::Asc.name(), "smallest first");
    }

    #[test]
    fn a_state_is_empty_only_with_nothing_picked() {
        assert!(State::default().is_empty());
        let level = super::Drilled {
            request: by_month(),
            within: ("orders.created_at[month]".into(), "2026-08-01".into()),
            intent: line(),
        };
        let picked = [
            State {
                focus: Some(Selection {
                    card: 0,
                    column: "month".into(),
                    value: "Jan".into(),
                }),
                ..State::default()
            },
            State {
                hidden: [(0, BTreeSet::from(["Filter".to_string()]))].into(),
                ..State::default()
            },
            State {
                sorts: [(0, Order::Desc)].into(),
                ..State::default()
            },
            State {
                drills: [(0, vec![level])].into(),
                ..State::default()
            },
        ];
        for state in picked {
            assert!(!state.is_empty(), "{state:?}");
        }
    }

    #[test]
    fn a_legend_entry_hides_its_series_and_never_the_last() {
        let call = [grouped()];
        let mut state = State::default();
        state.toggle(&call, 0, "Espresso").unwrap();
        let shown = state.apply(&call, &tiles_engine::forms::load(None).unwrap());
        assert_eq!(column(&shown[0], "product"), ["Filter", "Filter", "Filter"]);
        assert!(
            shown[0].highlight.is_empty(),
            "the hidden series' highlight goes"
        );
        assert!(
            state.toggle(&call, 0, "Filter").is_err(),
            "the last series stays"
        );
        state.toggle(&call, 0, "Espresso").unwrap();
        assert!(state.is_empty());
        assert_eq!(
            state.apply(&call, &tiles_engine::forms::load(None).unwrap()),
            call
        );
    }

    #[test]
    fn the_card_with_every_series_is_what_a_card_hiding_some_would_draw() {
        let forms = tiles_engine::forms::load(None).unwrap();
        let call = [grouped(), grouped()];
        let on = |value: &str| Selection {
            card: 1,
            column: "product".into(),
            value: value.into(),
        };
        let mut state = State::default();
        assert!(state.whole(&call, &forms).is_empty(), "no card hides any");
        state.toggle(&call, 0, "Filter").unwrap();
        // Only the card that hides a series, as the call sent it.
        assert_eq!(state.whole(&call, &forms), [(0, grouped())].into());
        // Sorted as the card is.
        state.sorts.insert(0, Order::Desc);
        let whole = state.whole(&call, &forms);
        assert_eq!(whole[&0], sorted(&grouped(), Order::Desc));
        // Focused where the card as drawn takes the focus.
        state.focus = Some(on("Espresso"));
        let whole = state.whole(&call, &forms);
        let unhidden = State {
            hidden: std::collections::BTreeMap::new(),
            ..state.clone()
        };
        assert_eq!(whole[&0].highlight, ["Espresso"]);
        assert_eq!(whole[&0], unhidden.apply(&call, &forms)[0]);
        // The same from the cards as drawn, and with no focus for a card
        // that kept its picture from before the focus.
        let shown = state.apply(&call, &forms);
        assert_eq!(state.whole_as(&call, &forms, &shown), whole);
        let kept = State {
            focus: None,
            ..state.clone()
        };
        let shown = kept.apply(&call, &forms);
        assert_eq!(
            state.whole_as(&call, &forms, &shown)[&0],
            sorted(&grouped(), Order::Desc)
        );
        // And as its call says where the card hides the focused value.
        state.focus = Some(on("Filter"));
        assert_eq!(state.apply(&call, &forms)[0].lead, None);
        assert_eq!(
            state.whole(&call, &forms)[&0],
            sorted(&grouped(), Order::Desc)
        );
    }

    #[test]
    fn a_refused_legend_click_leaves_the_state_as_it_was() {
        // One series, and no series hidden on the card yet.
        let call = [intent(
            r#"{"v":1,"form":"grouped-bar","title":"Lisbon leads","claim":{"kind":"compare","tone":"good"},
            "fields":{"x":"city","y":"sales","series":"product"},
            "data":{"rows":[{"city":"Porto","product":"Espresso","sales":2},{"city":"Lisbon","product":"Espresso","sales":5}]}}"#,
        )];
        assert_eq!(series(&call[0]), ["Espresso"]);
        let mut state = State::default();
        let before = state.clone();
        assert!(state.toggle(&call, 0, "Espresso").is_err());
        assert_eq!(state, before, "a refused click changes nothing");
        state.check(call.len());
    }

    fn bar_line() -> Intent {
        intent(
            r#"{"v":1,"form":"bar-line","title":"Trial rate rose","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"month","y":"people","series":"measure","line":"trial rate"},"line_unit":"percent",
            "data":{"rows":[
            {"month":"Jan","measure":"Trials","people":312,"trial rate":7.6},{"month":"Jan","measure":"Visitors","people":4100},
            {"month":"Feb","measure":"Trials","people":298,"trial rate":7.5},{"month":"Feb","measure":"Visitors","people":3950},
            {"month":"Mar","trial rate":7.9},{"month":"Mar","measure":"Trials","people":344},{"month":"Mar","measure":"Visitors","people":4380}]}}"#,
        )
    }

    #[test]
    fn a_hidden_column_series_keeps_the_line_it_carried() {
        let call = [bar_line()];
        // A row that gives only the line's value is no series of its own.
        assert_eq!(series(&call[0]), ["Trials", "Visitors"]);
        let mut state = State::default();
        state.toggle(&call, 0, "Trials").unwrap();
        assert!(
            state.toggle(&call, 0, "Visitors").is_err(),
            "the last column series stays"
        );
        let shown = state.apply(&call, &tiles_engine::forms::load(None).unwrap());
        let rate = shown[0].column("line").unwrap();
        let months: Vec<String> = shown[0]
            .table
            .rows
            .iter()
            .filter(|r| matches!(r[rate], tiles_intent::Cell::Number(_)))
            .map(|r| r[shown[0].column("x").unwrap()].label())
            .collect();
        assert_eq!(months, ["Jan", "Feb", "Mar"], "every month keeps its rate");
        assert_eq!(series(&shown[0]), ["Visitors"]);
        let engine = tiles_engine::Engine::new().unwrap();
        assert!(
            engine
                .scene(&shown[0], &tiles_engine::Options::default())
                .is_ok()
        );
    }

    #[test]
    fn a_hidden_column_series_keeps_the_line_highlighted() {
        let mut named = bar_line();
        named.highlight = vec!["trial rate".into()];
        named.title = "The rate rose to 7.9%".into();
        let shown = without(&named, &BTreeSet::from(["Trials".to_string()]));
        assert_eq!(shown.highlight, ["trial rate"], "the line stays named");
        assert_eq!(series(&shown), ["Visitors"]);
        let engine = tiles_engine::Engine::new().unwrap();
        let s = engine
            .scene(&shown, &tiles_engine::Options::default())
            .unwrap();
        let line = s
            .marks()
            .find(|m| matches!(m.shape, tiles_engine::scene::Shape::Line { .. }))
            .unwrap();
        assert!(line.highlighted, "the line keeps the accent: {line:?}");
    }

    #[test]
    fn a_cut_legend_label_finds_the_one_series_it_begins() {
        let g = grouped();
        assert_eq!(series(&g), ["Espresso", "Filter"]);
        assert_eq!(legend_series(&g, "Filter").as_deref(), Some("Filter"));
        assert_eq!(legend_series(&g, "Espr…").as_deref(), Some("Espresso"));
        assert_eq!(legend_series(&g, "…"), None, "both begin with nothing");
        assert_eq!(legend_series(&g, "Latte"), None);
    }

    #[test]
    fn the_focused_value_is_focused_on_whichever_card_it_is_clicked() {
        let pick = |card: usize, value: &str| Selection {
            card,
            column: "region".into(),
            value: value.into(),
        };
        let state = State {
            focus: Some(pick(0, "Germany")),
            ..State::default()
        };
        assert!(state.focuses(&pick(0, "Germany")));
        assert!(state.focuses(&pick(1, "Germany")), "another card");
        assert!(!state.focuses(&pick(1, "France")));
        assert!(!state.focuses(&Selection {
            column: "city".into(),
            ..pick(0, "Germany")
        }));
        assert!(!State::default().focuses(&pick(0, "Germany")));
    }

    #[test]
    fn hiding_focusing_and_sorting_compose() {
        let call = [grouped(), grouped()];
        let mut state = State {
            focus: Some(Selection {
                card: 0,
                column: "city".into(),
                value: "Braga".into(),
            }),
            ..State::default()
        };
        state.toggle(&call, 1, "Filter").unwrap();
        state.sort(&call[0], 0).unwrap();
        let shown = state.apply(&call, &tiles_engine::forms::load(None).unwrap());
        assert_eq!(shown[0].highlight, ["Braga"]);
        assert_eq!(column(&shown[0], "city")[0], "Lisbon");
        // The other card keeps every city; only its hidden series goes.
        assert_eq!(
            column(&shown[1], "city").len(),
            column(&call[1], "city").len() / 2
        );
        assert!(column(&shown[1], "city").iter().any(|c| c == "Lisbon"));
        assert!(column(&shown[1], "product").iter().all(|p| p == "Espresso"));
        let _ = without(&grouped(), &BTreeSet::new());
    }

    #[test]
    fn a_refused_card_keeps_its_hidden_series_and_sort_and_the_others_change() {
        let call = [grouped(), grouped()];
        let mut prev = State::default();
        prev.toggle(&call, 0, "Filter").unwrap();
        let mut next = prev.clone();
        next.toggle(&call, 0, "Filter").unwrap();
        next.sort(&call[0], 0).unwrap();
        next.toggle(&call, 1, "Filter").unwrap();
        next.sort(&call[1], 1).unwrap();
        next.keep(&prev, &[0]);
        assert_eq!(next.hidden[&0], BTreeSet::from(["Filter".to_string()]));
        assert!(!next.sorts.contains_key(&0));
        assert_eq!(next.hidden[&1], BTreeSet::from(["Filter".to_string()]));
        assert_eq!(next.sorts.get(&1), Some(&Order::Desc));
    }

    #[test]
    fn a_selection_outlives_a_drill_only_on_another_card() {
        let call = [line(), line()];
        let selected = |card| State {
            focus: Some(Selection {
                card,
                column: "month".into(),
                value: "Jan".into(),
            }),
            ..State::default()
        };
        let level = super::Drilled {
            request: by_month(),
            within: ("orders.created_at[month]".into(), "2026-08-01".into()),
            intent: call[0].clone(),
        };
        for (card, kept) in [(0, false), (1, true)] {
            let prev = selected(card);
            let mut next = prev.clone();
            next.redrilled(&prev);
            assert_eq!(next.focus, prev.focus, "no drill keeps the selection");
            next.drills.insert(0, vec![level.clone()]);
            next.redrilled(&prev);
            assert_eq!(next.focus.is_some(), kept, "drill, selection on {card}");
            let mut back = selected(card);
            back.redrilled(&State {
                drills: next.drills.clone(),
                ..State::default()
            });
            assert_eq!(back.focus.is_some(), kept, "undrill, selection on {card}");
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "no card keeps an empty list of drill levels")]
    fn a_state_left_with_an_empty_drill_list_fails_its_check() {
        let mut state = State::default();
        state.drills.insert(0, Vec::new());
        state.check(1);
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "every card hidden, sorted or drilled is a card of the call")]
    fn a_state_naming_a_card_the_call_lacks_fails_its_check() {
        let mut state = State::default();
        state.sorts.insert(2, Order::Desc);
        state.check(2);
    }

    #[test]
    fn a_timeframe_steps_one_finer() {
        assert_eq!(
            finer("orders.created_at[month]").as_deref(),
            Some("orders.created_at[week]")
        );
        assert_eq!(
            finer("orders.created_at[week]").as_deref(),
            Some("orders.created_at[date]")
        );
        assert_eq!(finer("orders.created_at[date]"), None);
        assert_eq!(finer("orders.region"), None);
        assert_eq!(finer("orders.created_at[fortnight]"), None);
    }

    fn by_month() -> tiles_intent::Request {
        tiles_intent::parse_request(
            r#"{"v":1,"form":"column","title":"August is busiest","claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"orders.created_at[month]","y":"orders.count"},"highlight":["2026-08"],
            "note":"Peak","data":{"omni":{"topic":"orders",
            "fields":["orders.created_at[month]","orders.count"],
            "sorts":[{"field":"orders.created_at[month]","desc":false}],"limit":12}}}"#,
        )
        .unwrap()
    }

    #[test]
    fn a_drill_asks_omni_for_the_next_timeframe_beside_the_drilled_one() {
        let r = drill(&by_month(), "2026-08").unwrap();
        let source = r.omni().unwrap();
        assert_eq!(
            source.fields,
            [
                "orders.created_at[month]",
                "orders.created_at[week]",
                "orders.count"
            ]
        );
        assert_eq!(source.sorts[0].field, "orders.created_at[week]");
        assert_eq!(source.limit, None);
        assert_eq!(r.fields["x"], "orders.created_at[week]");
        assert!(r.highlight.is_empty() && r.note.is_none());
        assert_eq!(r.subtitle.as_deref(), Some("2026-08 by week"));
        let deeper = drill(&r, "2026-08-03").unwrap();
        assert_eq!(deeper.omni().unwrap().fields.len(), 4);
        assert_eq!(deeper.fields["x"], "orders.created_at[date]");
        assert!(drill(&deeper, "2026-08-03").unwrap_err().contains("finest"));
    }

    /// A drilled card leaves the highlight out even when the call's text
    /// read as an empty list is a label of the finer timeframe.
    #[test]
    fn a_drill_leaves_out_a_highlight_read_from_text() {
        let month = tiles_intent::parse_request(
            r#"{"v":1,"form":"column","title":"August is busiest","claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"orders.created_at[month]","y":"orders.count"},"highlight":"[]",
            "note":"Peak","data":{"omni":{"topic":"orders",
            "fields":["orders.created_at[month]","orders.count"]}}}"#,
        )
        .unwrap();
        let r = drill(&month, "2026-08").unwrap();
        let rows = serde_json::json!([
            {"orders.created_at[month]": "2026-08", "orders.created_at[week]": "[]", "orders.count": 3},
            {"orders.created_at[month]": "2026-08", "orders.created_at[week]": "2026-08-10", "orders.count": 5}
        ]);
        let rows: Vec<serde_json::Map<String, serde_json::Value>> =
            serde_json::from_value(rows).unwrap();
        let table = tiles_intent::source::Table::from_json_rows(rows, None, "omni.query").unwrap();
        let intent = r.with_table(&table).unwrap();
        assert!(
            intent.highlight.is_empty() && intent.note.is_none(),
            "{intent:?}"
        );
    }

    #[test]
    fn only_an_omni_date_field_drills() {
        let inline = tiles_intent::parse_request(
            r#"{"v":1,"form":"column","title":"t","claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"m","y":"n"},"data":{"rows":[{"m":"a","n":1}]}}"#,
        )
        .unwrap();
        assert!(drill(&inline, "a").unwrap_err().contains("Omni date field"));
        assert!(!drills(&inline));
        assert!(drills(&by_month()));
    }

    #[test]
    fn a_query_with_no_room_for_a_finer_field_does_not_drill() {
        let mut fields = vec![
            "\"orders.created_at[month]\"".to_owned(),
            "\"orders.count\"".to_owned(),
        ];
        fields.extend((fields.len()..16).map(|i| format!("\"orders.m{i}\"")));
        let full = tiles_intent::parse_request(&format!(
            r#"{{"v":1,"form":"column","title":"t","claim":{{"kind":"rank","tone":"good"}},
            "fields":{{"x":"orders.created_at[month]","y":"orders.count"}},
            "data":{{"omni":{{"topic":"orders","fields":[{}]}}}}}}"#,
            fields.join(",")
        ))
        .unwrap();
        assert!(!drills(&full));
        assert!(drill(&full, "2026-08").unwrap_err().contains("most fields"));
    }

    const MONTH: &str = "orders.created_at[month]";
    const WEEK: &str = "orders.created_at[week]";

    /// Orders by month from a query that also fetches the weeks, named
    /// before the months, then `more` fields, sorted by `sorts`.
    fn by_month_with_weeks(more: usize, sorts: &[(&str, bool)]) -> tiles_intent::Request {
        let mut fields = vec![WEEK.to_owned(), MONTH.to_owned(), "orders.count".to_owned()];
        fields.extend((0..more).map(|i| format!("orders.m{i}")));
        let sorts: Vec<_> = sorts
            .iter()
            .map(|(field, desc)| serde_json::json!({"field": field, "desc": desc}))
            .collect();
        let call = serde_json::json!({
            "v": 1, "form": "column", "title": "August is busiest",
            "claim": {"kind": "rank", "tone": "good"},
            "fields": {"x": MONTH, "y": "orders.count"},
            "data": {"omni": {"topic": "orders", "fields": fields, "sorts": sorts}}
        });
        tiles_intent::parse_request(&call.to_string()).unwrap()
    }

    fn sort(field: &str, desc: bool) -> tiles_intent::source::Sort {
        tiles_intent::source::Sort {
            field: field.to_owned(),
            desc,
        }
    }

    // A call may fetch the finer timeframe beside the one its card draws.
    // The drill then asks for the fields the call named, each once.
    #[test]
    fn a_drill_of_a_query_that_already_fetches_the_finer_timeframe_adds_no_field() {
        let months = by_month_with_weeks(0, &[(MONTH, true)]);
        assert!(drills(&months));
        let r = drill(&months, "2026-08").unwrap();
        let source = r.omni().unwrap();
        assert_eq!(
            source.fields,
            [WEEK, MONTH, "orders.count"],
            "the week is asked for once, where the call named it"
        );
        assert_eq!(source.validate(), Ok(()));
        assert_eq!(r.fields["x"], WEEK);
        assert_eq!(r.subtitle.as_deref(), Some("2026-08 by week"));
        // The sort by the drilled month is a sort by the week, the same way.
        assert_eq!(source.sorts, [sort(WEEK, true)]);
    }

    // A query sorted by the week already keeps its sorts: the source check
    // refuses a second sort by one field.
    #[test]
    fn a_drill_keeps_the_sorts_of_a_query_already_sorted_by_the_finer_timeframe() {
        let months = by_month_with_weeks(0, &[(MONTH, false), (WEEK, true)]);
        let r = drill(&months, "2026-08").unwrap();
        let source = r.omni().unwrap();
        assert_eq!(source.sorts, [sort(MONTH, false), sort(WEEK, true)]);
        assert_eq!(source.validate(), Ok(()));
        assert_eq!(r.fields["x"], WEEK);
    }

    // A query at the most fields Omni takes has no room for a finer field,
    // and needs none when it fetches that field already.
    #[test]
    fn a_full_query_that_already_fetches_the_finer_timeframe_drills() {
        let full = by_month_with_weeks(tiles_intent::source::MAX_COLUMNS - 3, &[]);
        let fields = full.omni().unwrap().fields.clone();
        assert_eq!(fields.len(), tiles_intent::source::MAX_COLUMNS);
        assert!(drills(&full));
        let r = drill(&full, "2026-08").unwrap();
        assert_eq!(r.omni().unwrap().fields, fields);
        assert_eq!(r.fields["x"], WEEK);
    }

    #[test]
    fn a_drilled_card_keeps_only_the_rows_inside_its_period() {
        let weeks = intent(
            r#"{"v":1,"form":"column","title":"t","claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"week","y":"n"},"data":{"rows":[
            {"month":"2026-07","week":"2026-07-27","n":1},{"month":"2026-08","week":"2026-08-03","n":2},
            {"month":"2026-08","week":"2026-08-10","n":3}]}}"#,
        );
        let kept = inside(&weeks, &[("month".into(), "2026-08".into())]);
        assert_eq!(column(&kept, "week"), ["2026-08-03", "2026-08-10"]);
    }

    #[test]
    fn wide_bar_line_pane_toggle_and_omni_drill_preserve_measures_and_line() {
        // Legend toggle hides one wide measure while keeping the other and the line whole.
        let wide = intent(
            r#"{"v":1,"form":"bar-line","title":"Contact rate rose","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"month","y":["contacts","merchants"],"line":"contact_rate"},"line_unit":"percent",
            "data":{"rows":[
                {"month":"Jan","contacts":310,"merchants":4100,"contact_rate":7.6},
                {"month":"Feb","contacts":380,"merchants":4400,"contact_rate":8.6}
            ]}}"#,
        );
        let call = [wide];
        assert_eq!(series(&call[0]), ["contacts", "merchants"]);
        let mut state = State::default();
        state.toggle(&call, 0, "contacts").unwrap();
        assert!(state.toggle(&call, 0, "merchants").is_err());
        let shown = state.apply(&call, &tiles_engine::forms::load(None).unwrap());
        assert_eq!(series(&shown[0]), ["merchants"]);
        let engine = tiles_engine::Engine::new().unwrap();
        assert!(
            engine
                .scene(&shown[0], &tiles_engine::Options::default())
                .is_ok()
        );

        // Omni drill preserves y_columns and fields.line and draws the drilled weeks cleanly.
        let omni_wide = tiles_intent::parse_request(
            r#"{"v":1,"form":"bar-line","title":"Contact rate rose","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"orders.created_at[month]","y":["orders.contacts","orders.merchants"],"line":"orders.contact_rate"},
            "line_unit":"percent",
            "data":{"omni":{"topic":"orders",
            "fields":["orders.created_at[month]","orders.contacts","orders.merchants","orders.contact_rate"],
            "sorts":[{"field":"orders.created_at[month]","desc":false}]}}}"#,
        )
        .unwrap();
        let drilled = drill(&omni_wide, "2026-08").unwrap();
        assert_eq!(drilled.fields["x"], "orders.created_at[week]");
        assert_eq!(drilled.fields["line"], "orders.contact_rate");
        assert_eq!(drilled.y_columns, ["orders.contacts", "orders.merchants"]);
        let rows: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_value(
            serde_json::json!([
                {"orders.created_at[month]":"2026-07","orders.created_at[week]":"2026-07-27","orders.contacts":90,"orders.merchants":1200,"orders.contact_rate":7.5},
                {"orders.created_at[month]":"2026-08","orders.created_at[week]":"2026-08-03","orders.contacts":110,"orders.merchants":1300,"orders.contact_rate":8.5},
                {"orders.created_at[month]":"2026-08","orders.created_at[week]":"2026-08-10","orders.contacts":125,"orders.merchants":1350,"orders.contact_rate":9.3}
            ]),
        )
        .unwrap();
        let fetched =
            tiles_intent::source::Table::from_json_rows(rows, None, "omni.query").unwrap();
        let finished = drilled.with_table(&fetched).unwrap();
        let kept = inside(
            &finished,
            &[("orders.created_at[month]".into(), "2026-08".into())],
        );
        assert_eq!(series(&kept), ["orders.contacts", "orders.merchants"]);
        assert_eq!(kept.table.rows.len(), 4);
        assert!(
            engine
                .scene(&kept, &tiles_engine::Options::default())
                .is_ok()
        );
    }

    /// Every fixture intent of the engine, by name.
    fn fixtures() -> Vec<(String, Intent)> {
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents");
        let mut out = Vec::new();
        for dir in ["", "developer", "gallery", "worst-case"] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|x| x == "json") {
                    let name = format!("{dir}/{}", path.file_stem().unwrap().to_string_lossy());
                    let text = std::fs::read_to_string(&path).unwrap();
                    if let Ok(i) = tiles_intent::parse(&text) {
                        out.push((name, i));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// The card `shown` draws with `focus`, as the pane draws it, and its
    /// hover targets at two device pixels each.
    fn drawn(
        engine: &tiles_engine::Engine,
        shown: &Intent,
        focus: bool,
        width: f32,
    ) -> Option<(tiles_engine::Scene, Vec<tiles_engine::hit::Hit>)> {
        let opts = tiles_engine::Options {
            width,
            ..tiles_engine::Options::default()
        };
        let scene = engine.scene(shown, &opts).ok()?;
        let scene = if focus {
            engine.pane_focus(&scene)
        } else {
            scene
        };
        let hits = tiles_engine::hit::hit_map(&scene, 2.0);
        Some((scene, hits))
    }

    /// The row and axis labels of `scene`, with where each is set.
    fn labels(scene: &tiles_engine::Scene) -> Vec<(String, f32, f32)> {
        set(scene, tiles_engine::scene::Part::AxisLabel)
            .into_iter()
            .map(|(text, x, y, _)| (text, x, y))
            .collect()
    }

    /// The texts of one part of `scene`, with where each is set.
    fn set(
        scene: &tiles_engine::Scene,
        part: tiles_engine::scene::Part,
    ) -> Vec<(String, f32, f32, tiles_engine::scene::Anchor)> {
        scene
            .part(part)
            .filter_map(|i| match &i.shape {
                tiles_engine::scene::Shape::Text {
                    text, x, y, anchor, ..
                } => Some((text.clone(), *x, *y, *anchor)),
                _ => None,
            })
            .collect()
    }

    /// How far left and right the texts of one part of `scene` run.
    fn extent(
        engine: &tiles_engine::Engine,
        scene: &tiles_engine::Scene,
        part: tiles_engine::scene::Part,
    ) -> (f32, f32) {
        use tiles_engine::scene::{Anchor, Shape};
        let mut out = (f32::MAX, f32::MIN);
        for item in scene.part(part) {
            let Shape::Text {
                text,
                x,
                style,
                anchor,
                ..
            } = &item.shape
            else {
                continue;
            };
            let w = engine.text_width(text, *style);
            let left = match anchor {
                Anchor::Start => *x,
                Anchor::Middle => x - w / 2.0,
                Anchor::End => x - w,
            };
            out = (out.0.min(left), out.1.max(left + w));
        }
        out
    }

    /// The row of the mark under a value written at `(x, y)`: the nearest hit
    /// box below it that spans its `x`. A value over a point names that
    /// point's row, so two points with the same value are told apart.
    fn under(hits: &[tiles_engine::hit::Hit], x: f32, y: f32) -> Option<usize> {
        #[allow(clippy::cast_possible_truncation)] // Card pixels, scale 2.
        let (x, y) = ((x * 2.0).round() as i32, (y * 2.0).round() as i32);
        hits.iter()
            .filter(|h| h.left <= x && x < h.right && h.top >= y)
            .min_by_key(|h| h.top)
            .and_then(|h| h.row)
    }

    /// Holds the texts a focus may restyle to their places: the legend's and
    /// end names, a legend entry's click box, and, where the same values are
    /// written over the same marks, each value; and holds every text inside
    /// the card, no further left than without the focus.
    fn assert_texts_stay(
        engine: &tiles_engine::Engine,
        before: &tiles_engine::Scene,
        after: &tiles_engine::Scene,
        hits: (&[tiles_engine::hit::Hit], &[tiles_engine::hit::Hit]),
        named: impl Fn() -> Option<tiles_engine::Scene>,
        at: &str,
    ) {
        use tiles_engine::scene::Part;
        assert_eq!(
            set(before, Part::Legend),
            set(after, Part::Legend),
            "{at}: a legend text's place"
        );
        assert_eq!(
            engine.legend(before, 2.0),
            engine.legend(after, 2.0),
            "{at}: a legend entry's click box"
        );
        let (was, now) = (set(before, Part::Value), set(after, Part::Value));
        let same = {
            // Each value by its text and the mark it stands over, so a step
            // line's focused 9 is not taken for the named 9 beside it.
            let sorted = |v: &[(String, f32, f32, tiles_engine::scene::Anchor)],
                          hits: &[tiles_engine::hit::Hit]| {
                let mut texts: Vec<(String, Option<usize>)> = v
                    .iter()
                    .map(|t| (t.0.clone(), under(hits, t.1, t.2)))
                    .collect();
                texts.sort_unstable();
                texts
            };
            sorted(&was, hits.0) == sorted(&now, hits.1)
        };
        if same && !after.form.starts_with("column") {
            for (part, kept) in [(Part::Value, was == now), (Part::AxisLabel, true)] {
                assert!(kept, "{at}: {was:?} moved to {now:?}");
                let (a, b) = (
                    extent(engine, before, part).0,
                    extent(engine, after, part).0,
                );
                assert!(b >= a - 0.01, "{at}: a {part:?} ran left from {a} to {b}");
            }
        }
        for part in [Part::AxisLabel, Part::Legend, Part::Value] {
            let inside = |(left, right): (f32, f32)| {
                left >= before.card.left - 0.01 && right <= before.card.right + 0.01
            };
            let (a, b) = (extent(engine, before, part), extent(engine, after, part));
            // A name too long for the card, as a call that names it draws it.
            let own = || named().is_some_and(|s| !inside(extent(engine, &s, part)));
            assert!(
                !inside(a) || inside(b) || b.0 > b.1 || own(),
                "{at}: a {part:?} left the card, {b:?}"
            );
        }
    }

    /// The lines of `scene`'s note, with where and how each is set: the
    /// texts after its knockouts, one a line.
    fn note(scene: &tiles_engine::Scene) -> Vec<tiles_engine::scene::Shape> {
        let lines = scene.part(tiles_engine::scene::Part::Knockout).count();
        scene
            .items
            .iter()
            .skip_while(|i| i.part != tiles_engine::scene::Part::Knockout)
            .skip(lines)
            .take(lines)
            .map(|i| i.shape.clone())
            .collect()
    }

    /// The texts of `scene` that touch its note's knockouts, the note's own
    /// lines apart.
    fn over_the_note(engine: &tiles_engine::Engine, scene: &tiles_engine::Scene) -> Vec<String> {
        use tiles_engine::scene::{Anchor, Part, Shape};
        let own = note(scene);
        let mut out = Vec::new();
        for item in scene.items.iter().filter(|i| !own.contains(&i.shape)) {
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
            let w = engine.text_width(text, *style);
            let left = match anchor {
                Anchor::Start => *x,
                Anchor::Middle => x - w / 2.0,
                Anchor::End => x - w,
            };
            let (top, bottom) = (y - 0.75 * style.size, y + 0.2 * style.size);
            if scene.part(Part::Knockout).any(|k| {
                let k = k.bounds();
                left < k.right && k.left < left + w && top < k.bottom && k.top < bottom
            }) {
                out.push(text.clone());
            }
        }
        out
    }

    /// Every value `intent`'s form highlights by, as a selection.
    fn values(intent: &Intent, forms: &[tiles_engine::Form]) -> Vec<Selection> {
        let form = forms.iter().find(|f| f.name == intent.form).unwrap();
        let mut out: Vec<Selection> = Vec::new();
        for c in form.highlight_columns(intent) {
            for row in &intent.table.rows {
                let pick = Selection {
                    card: 0,
                    column: intent.table.columns[c].clone(),
                    value: row[c].label(),
                };
                if !out.contains(&pick) {
                    out.push(pick);
                }
            }
        }
        out
    }

    /// The most values the sweeps focus on one card: more than any card
    /// with a category per row has, so only a long series is sampled.
    const MOST_FOCUSED: usize = 24;

    /// `all`, or where it holds more than [`MOST_FOCUSED`] values an even
    /// spread of them, its last and every one in `named` kept.
    fn spread(all: Vec<Selection>, named: &[String]) -> Vec<Selection> {
        let step = all.len().div_ceil(MOST_FOCUSED).max(1);
        let last = all.len().saturating_sub(1);
        all.into_iter()
            .enumerate()
            .filter(|(i, s)| i % step == 0 || *i == last || named.contains(&s.value))
            .map(|(_, s)| s)
            .collect()
    }

    /// Draws `call` with and without each of its values focused and holds
    /// every mark to its hit box, every label to its place, the note to its
    /// text, line breaks and place, and the card to its size. Returns how
    /// many focused cards drew.
    fn assert_a_focus_moves_nothing(
        engine: &tiles_engine::Engine,
        forms: &[tiles_engine::Form],
        name: &str,
        state: &State,
        call: &Intent,
        width: f32,
    ) -> usize {
        let call = std::slice::from_ref(call);
        let base = state.apply(call, forms);
        let Some((before, hits)) = drawn(engine, &base[0], false, width) else {
            return 0;
        };
        let mut drew = 0;
        for focus in spread(values(&call[0], forms), &call[0].highlight) {
            let next = State {
                focus: Some(focus.clone()),
                ..state.clone()
            };
            let shown = next.apply(call, forms);
            let at = format!(
                "{name} at {width}, highlight {:?}, {} = {}",
                call[0].highlight, focus.column, focus.value
            );
            // A card the engine refuses with its focus keeps its picture; its
            // note is never why.
            let Some((after, moved)) = drawn(engine, &shown[0], true, width) else {
                let mut noteless = shown[0].clone();
                noteless.note = None;
                assert!(
                    drawn(engine, &noteless, true, width).is_none(),
                    "{at}: the focus refused the note"
                );
                continue;
            };
            assert_eq!(note(&before), note(&after), "{at}: the note");
            assert_eq!(
                over_the_note(engine, &after),
                Vec::<String>::new(),
                "{at}: written over the note"
            );
            assert_eq!(hits, moved, "{at}: a mark's hit box");
            assert_eq!(labels(&before), labels(&after), "{at}: a label's place");
            let named = || {
                let mut call = shown[0].clone();
                call.lead = None;
                call.note = None;
                drawn(engine, &call, false, width).map(|d| d.0)
            };
            assert_texts_stay(engine, &before, &after, (&hits, &moved), named, &at);
            assert_eq!(before.plot, after.plot, "{at}: the plot");
            assert_eq!(
                (before.width, before.height, before.card),
                (after.width, after.height, after.card),
                "{at}: the card"
            );
            drew += 1;
        }
        drew
    }

    #[test]
    fn a_focus_moves_no_mark_on_any_form() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = tiles_engine::forms::load(None).unwrap();
        let mut seen = BTreeSet::new();
        for (name, call) in fixtures() {
            // The call's own highlight; none; and each of two others, the
            // title's finding good and bad.
            let mut calls = vec![call.clone()];
            let mut named = vec![Vec::new()];
            let all = values(&call, &forms);
            for pick in all.first().into_iter().chain(all.last()) {
                named.push(vec![pick.value.clone()]);
            }
            for highlight in named {
                for tone in [tiles_intent::Tone::Good, tiles_intent::Tone::Bad] {
                    let mut other = call.clone();
                    other.highlight.clone_from(&highlight);
                    other.claim.tone = tone;
                    other.note = None;
                    calls.push(other);
                }
            }
            for other in &calls {
                for width in [360.0, 640.0] {
                    let state = State::default();
                    if assert_a_focus_moves_nothing(&engine, &forms, &name, &state, other, width)
                        > 0
                    {
                        seen.insert(call.form.clone());
                    }
                }
            }
        }
        let takes: BTreeSet<String> = forms
            .iter()
            .filter(|f| f.takes_highlight())
            .map(|f| f.name.clone())
            .filter(|f| f != "histogram")
            .collect();
        assert_eq!(seen, takes, "every form a value can be focused on");
    }

    #[test]
    fn a_focus_moves_no_note_on_any_form() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = tiles_engine::forms::load(None).unwrap();
        let takes = [
            "column",
            "bar",
            "lollipop",
            "dot-plot",
            "line",
            "area",
            "area-labelled",
            "multi-line",
            "dumbbell",
        ];
        let mut seen = BTreeSet::new();
        for (name, call) in fixtures() {
            if !takes.contains(&call.form.as_str()) {
                continue;
            }
            let all: Vec<String> = values(&call, &forms).into_iter().map(|s| s.value).collect();
            let (first, middle, last) = (&all[0], &all[all.len() / 2], &all[all.len() - 1]);
            for highlight in [
                vec![first.clone()],
                vec![middle.clone()],
                vec![last.clone()],
                vec![middle.clone(), last.clone()],
                vec![last.clone(), first.clone()],
            ] {
                for tone in [tiles_intent::Tone::Good, tiles_intent::Tone::Bad] {
                    for text in ["Up 3", "After the shared workspace"] {
                        let mut noted = call.clone();
                        noted.highlight.clone_from(&highlight);
                        noted.claim.tone = tone;
                        noted.note = Some(text.into());
                        for width in [360.0_f32, 640.0] {
                            let state = State::default();
                            let drew = assert_a_focus_moves_nothing(
                                &engine, &forms, &name, &state, &noted, width,
                            );
                            if drew == 0 {
                                continue;
                            }
                            let (scene, _) = drawn(&engine, &noted, false, width).unwrap();
                            if note(&scene).is_empty() {
                                continue;
                            }
                            let several = highlight.len() > 1;
                            let bad = tone == tiles_intent::Tone::Bad;
                            seen.insert((call.form.clone(), several, bad, width < 400.0));
                        }
                    }
                }
            }
        }
        for form in takes {
            for k in 0..8 {
                let case = (form.to_string(), k & 1 > 0, k & 2 > 0, k & 4 > 0);
                assert!(
                    seen.contains(&case),
                    "no note drew on (form, several named, bad, narrow) = {case:?}"
                );
            }
        }
    }

    #[test]
    fn a_focus_moves_no_mark_on_a_sorted_card() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = tiles_engine::forms::load(None).unwrap();
        let mut seen = BTreeSet::new();
        for (name, call) in fixtures() {
            if !super::SORTABLE.contains(&call.form.as_str()) {
                continue;
            }
            for order in [Order::Desc, Order::Asc] {
                let mut state = State::default();
                state.sorts.insert(0, order);
                let shown = state.apply(std::slice::from_ref(&call), &forms);
                assert_eq!(
                    shown[0].table,
                    sorted(&call, order).table,
                    "{name}: the sort"
                );
                if assert_a_focus_moves_nothing(&engine, &forms, &name, &state, &call, 640.0) > 0 {
                    seen.insert(call.form.clone());
                }
                // The sort is the same card's whether a value is focused or
                // not.
                for focus in values(&call, &forms) {
                    state.focus = Some(focus);
                    assert_eq!(
                        state.apply(std::slice::from_ref(&call), &forms)[0].table,
                        shown[0].table
                    );
                }
            }
        }
        assert_eq!(seen.len(), super::SORTABLE.len(), "{seen:?}");
    }

    /// Two dumbbells and a 100% bar that share their queues.
    fn queues() -> [Intent; 3] {
        let dumbbell = |title: &str, highlight: &str| {
            intent(&format!(
                r#"{{"v":1,"form":"dumbbell","title":"{title}","claim":{{"kind":"compare","tone":"bad"}},
                "fields":{{"x":"queue","lo":"before","hi":"after"}},"highlight":[{highlight}],
                "data":{{"rows":[
                {{"queue":"Billing","before":40,"after":12}},{{"queue":"Refunds","before":30,"after":35}},
                {{"queue":"Access","before":22,"after":14}},{{"queue":"Closed","before":9}},
                {{"queue":"Orders","before":18,"after":16}}]}}}}"#
            ))
        };
        [
            dumbbell("Refunds got slower", r#""Refunds""#),
            dumbbell("Queues got faster", ""),
            intent(
                r#"{"v":1,"form":"stacked-100-bar","title":"Chat takes over","claim":{"kind":"share","tone":"good"},
                "fields":{"x":"queue","y":"tickets","series":"channel"},
                "data":{"rows":[
                {"queue":"Billing","channel":"Chat","tickets":2},{"queue":"Billing","channel":"Mail","tickets":8},
                {"queue":"Refunds","channel":"Chat","tickets":7},{"queue":"Refunds","channel":"Mail","tickets":3},
                {"queue":"Access","channel":"Chat","tickets":5},{"queue":"Access","channel":"Mail","tickets":5}]}}"#,
            ),
        ]
    }

    #[test]
    fn a_second_click_at_the_same_pixel_clears_the_focus_on_every_card() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = tiles_engine::forms::load(None).unwrap();
        let call = queues();
        let state = State::default();
        let mut clicks = 0;
        for (card, intent) in call.iter().enumerate() {
            let (_, hits) = drawn(&engine, intent, false, 640.0).unwrap();
            for hit in &hits {
                let (x, y) = (
                    i32::midpoint(hit.left, hit.right),
                    i32::midpoint(hit.top, hit.bottom),
                );
                let under = tiles_engine::hit::hit_at(&hits, x, y).unwrap();
                let picked =
                    crate::pane::board::pick(&call, card, under.row.unwrap(), &forms).unwrap();
                assert!(!state.focuses(&picked));
                let next = State {
                    focus: Some(picked.clone()),
                    ..State::default()
                };
                let shown = next.apply(&call, &forms);
                // No card moved, the clicked one or another.
                for (other, was) in shown.iter().zip(&call) {
                    let focused = other.highlight == [picked.value.clone()];
                    let (_, before) = drawn(&engine, was, false, 640.0).unwrap();
                    let (_, after) = drawn(&engine, other, focused, 640.0).unwrap();
                    assert_eq!(before, after, "{} while {picked:?}", was.title);
                }
                let (_, after) = drawn(&engine, &shown[card], true, 640.0).unwrap();
                let again = tiles_engine::hit::hit_at(&after, x, y).expect("the mark");
                let again =
                    crate::pane::board::pick(&shown, card, again.row.unwrap(), &forms).unwrap();
                assert!(next.focuses(&again), "{picked:?} then {again:?}");
                clicks += 1;
            }
        }
        assert_eq!(clicks, 4 * 2 + 4 * 2 + 6, "two dots a row, and the stacks");
    }

    #[test]
    fn a_focus_on_a_row_the_card_leaves_out_moves_nothing() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = tiles_engine::forms::load(None).unwrap();
        let call = queues();
        // Closed has no second value, so no dumbbell draws it.
        let state = State {
            focus: Some(Selection {
                card: 2,
                column: "queue".into(),
                value: "Closed".into(),
            }),
            ..State::default()
        };
        let shown = state.apply(&call, &forms);
        for (was, now) in call.iter().zip(&shown) {
            let (before, hits) = drawn(&engine, was, false, 640.0).unwrap();
            let (after, moved) = drawn(&engine, now, true, 640.0).unwrap();
            assert!(!labels(&before).iter().any(|l| l.0 == "Closed"));
            assert_eq!(labels(&before), labels(&after), "{}", was.title);
            assert_eq!(hits, moved, "{}", was.title);
        }
        // The call's own exception still leads.
        let (scene, _) = drawn(&engine, &shown[0], true, 640.0).unwrap();
        assert_eq!(labels(&scene)[0].0, "Refunds");
        let (scene, _) = drawn(&engine, &shown[1], true, 640.0).unwrap();
        assert_eq!(labels(&scene)[0].0, "Billing", "the largest gap");
    }
}
