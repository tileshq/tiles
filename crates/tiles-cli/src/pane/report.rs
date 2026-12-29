//! What the user picked, as the agent may read it (ADR-073): the kind of
//! pick, its card by the number and title the model gave it, its column,
//! and, for a card whose rows the model sent, the rows' positions in the
//! call. A label read from a row is added in one place, [`Sharing::labels`],
//! and only for a card whose rows came from an origin the user opted in to
//! (ADR-013): a row the model sent is named by its position, never its
//! label, and a fetched row not at all. Pure logic, no terminal.

use std::fmt::Write as _;

use tiles_intent::source::DataSource;
use tiles_intent::{Cell, Request};
use tiles_mcp::card::Call;

use super::state::{Order, State};
pub use super::wire::{Pick, Report, What};

/// Most row positions one pick names.
const MAX_ROWS: usize = 24;
/// Most labels one pick names.
const MAX_LABELS: usize = 24;
/// Longest text of one field.
const MAX_TEXT: usize = 200;

/// Which origins' labels may leave the pane.
struct Sharing<'a> {
    call: &'a Call,
    shared: &'a [String],
}

impl Sharing<'_> {
    /// `labels` of card `card`, when its rows came from an origin the user
    /// opted in to; none otherwise.
    fn labels<'a>(&self, card: usize, labels: impl Iterator<Item = &'a str>) -> Vec<String> {
        let may = self
            .call
            .origins
            .get(card)
            .and_then(Option::as_ref)
            .is_some_and(|origin| self.shared.contains(origin));
        if !may {
            return Vec::new();
        }
        labels.take(MAX_LABELS).map(text).collect()
    }
}

fn text(s: &str) -> String {
    tiles_term::sanitize::line(s, MAX_TEXT)
}

/// The label a row value reads as, as the engine reads it.
fn label(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => n.as_f64().map(|n| Cell::Number(n).label()),
        _ => None,
    }
}

/// The positions, from 1, of the rows of `request`'s own `data.rows` whose
/// `column` reads as one of `labels`; none when its rows are fetched.
fn positions<'a>(
    request: &Request,
    column: &str,
    labels: &(impl Iterator<Item = &'a str> + Clone),
) -> Vec<usize> {
    let DataSource::Rows(rows) = &request.data else {
        return Vec::new();
    };
    rows.iter()
        .enumerate()
        .filter(|(_, row)| {
            row.get(column)
                .and_then(label)
                .is_some_and(|l| labels.clone().any(|wanted| wanted == l))
        })
        .map(|(i, _)| i + 1)
        .take(MAX_ROWS)
        .collect()
}

/// What `state` holds over `call`, with labels from the origins in `shared`
/// alone.
#[must_use]
pub fn report(call: &Call, state: &State, shared: &[String]) -> Report {
    let sharing = Sharing { call, shared };
    let mut picks = Vec::new();
    let mut pick = |card: usize, what: What, rows: Vec<usize>, labels: Vec<String>| {
        if let Some(request) = call.requests.get(card) {
            picks.push(Pick {
                what,
                card: card + 1,
                title: text(&request.title),
                rows,
                labels,
                labels_cut: false,
            });
        }
    };
    if let Some(f) = &state.focus {
        let value = || std::iter::once(f.value.as_str());
        let rows = call
            .requests
            .get(f.card)
            .map_or(Vec::new(), |r| positions(r, &f.column, &value()));
        pick(
            f.card,
            What::Focus {
                column: text(&f.column),
            },
            rows,
            sharing.labels(f.card, value()),
        );
    }
    for (&card, names) in &state.hidden {
        let names = || names.iter().map(String::as_str);
        let column = call
            .intents
            .get(card)
            .and_then(|i| i.fields.get("series").cloned())
            .unwrap_or_default();
        let rows = call
            .requests
            .get(card)
            .map_or(Vec::new(), |r| positions(r, &column, &names()));
        pick(
            card,
            What::Hidden {
                column: text(&column),
                series: names().count(),
            },
            rows,
            sharing.labels(card, names()),
        );
    }
    for (&card, order) in &state.sorts {
        pick(
            card,
            What::Sort {
                largest_first: *order == Order::Desc,
            },
            Vec::new(),
            Vec::new(),
        );
    }
    for (&card, levels) in &state.drills {
        let by = levels
            .last()
            .and_then(|d| d.request.fields.get("x").cloned())
            .unwrap_or_default();
        pick(
            card,
            What::Drill {
                levels: levels.len(),
                by: text(&by),
            },
            Vec::new(),
            sharing.labels(card, levels.iter().map(|d| d.within.1.as_str())),
        );
    }
    let title = call
        .heading
        .as_ref()
        .map(|h| h.title.as_str())
        .or_else(|| call.requests.first().map(|r| r.title.as_str()))
        .unwrap_or_default();
    Report {
        title: text(title),
        cards: call.requests.len(),
        picks,
        ..Report::default()
    }
}

impl Report {
    /// Whether anything was picked, if not all of it is here.
    #[must_use]
    pub fn picked(&self) -> bool {
        !self.picks.is_empty() || self.left_out > 0
    }

    /// The report in words, for the model. Every text in it is one clean
    /// line already, and is cleaned again here, since it came over a line.
    #[must_use]
    pub fn words(&self, id: &str) -> String {
        format!(
            "The pane is open on card {id}, {}. {}",
            self.named(),
            if self.picked() {
                format!("The user picked:{}", self.listed())
            } else {
                "The user has picked nothing.".into()
            }
        )
    }

    /// The same of the card `id` the pane showed before another one, or
    /// before it was shown `again` with nothing picked.
    #[must_use]
    pub fn words_before(&self, id: &str, again: bool) -> String {
        format!(
            "On card {id}, {}, {}, the user picked:{}",
            self.named(),
            if again {
                "before it was shown again"
            } else {
                "shown before it"
            },
            self.listed()
        )
    }

    /// The report as one small JSON object keyed by card id `id`, the same
    /// for any reader, the agent's tool or a shell: the highlighted value, the
    /// hidden series, each card's sort and its drill path, each by the card's
    /// number and title as the model gave them, its column, the positions of
    /// rows the model sent, and labels only where the user opted in. Every
    /// text is cleaned again here, since it came over a line.
    #[must_use]
    pub fn by_card(&self, id: &str) -> serde_json::Value {
        use serde_json::json;
        let mut focus = serde_json::Value::Null;
        let (mut hidden, mut sort, mut drill) = (Vec::new(), Vec::new(), Vec::new());
        for p in &self.picks {
            let labels: Vec<String> = p.labels.iter().map(|l| text(l)).collect();
            let (card, title) = (p.card, text(&p.title));
            match &p.what {
                What::Focus { column } => {
                    focus = json!({
                        "card": card, "title": title, "column": text(column),
                        "rows": p.rows, "labels": labels,
                    });
                }
                What::Hidden { column, series } => hidden.push(json!({
                    "card": card, "title": title, "column": text(column),
                    "series": series, "rows": p.rows, "labels": labels,
                })),
                What::Sort { largest_first } => sort.push(json!({
                    "card": card, "title": title,
                    "order": if *largest_first { "largest first" } else { "smallest first" },
                })),
                What::Drill { levels, by } => drill.push(json!({
                    "card": card, "title": title, "levels": levels, "by": text(by),
                    "labels": labels,
                })),
            }
        }
        let mut card = json!({
            "title": text(&self.title),
            "cards": self.cards,
            "highlight": focus,
            "hidden": hidden,
            "sort": sort,
            "drill": drill,
        });
        if self.picks.iter().any(|p| p.labels_cut) {
            card["labels_left_out"] = json!(true);
        }
        if self.left_out > 0 {
            card["left_out"] = json!(self.left_out);
        }
        json!({ text(id): card })
    }

    /// The title and how many cards it has.
    fn named(&self) -> String {
        let cards = if self.cards == 1 { "card" } else { "cards" };
        format!("\"{}\" ({} {cards})", text(&self.title), self.cards)
    }

    /// The picks, each on a line of its own.
    fn listed(&self) -> String {
        let mut out = String::new();
        let (mut held_back, mut cut) = (false, false);
        let s = |n: usize| if n == 1 { "" } else { "s" };
        for p in &self.picks {
            let what = match &p.what {
                What::Focus { column } => format!("highlighted a value by {}", text(column)),
                What::Hidden { column, series } => {
                    format!("hid {series} series of {}", text(column))
                }
                What::Sort {
                    largest_first: true,
                } => "sorted largest first".to_string(),
                What::Sort {
                    largest_first: false,
                } => "sorted smallest first".to_string(),
                What::Drill { levels, by } => {
                    format!("drilled {levels} level{}, to {}", s(*levels), text(by))
                }
            };
            let _ = write!(out, "\n- card {} \"{}\": {what}", p.card, text(&p.title));
            if !p.labels.is_empty() {
                let labels: Vec<String> = p.labels.iter().map(|l| text(l)).collect();
                let _ = write!(out, ", {}", labels.join(", "));
            }
            if !p.rows.is_empty() {
                let rows: Vec<String> = p.rows.iter().map(usize::to_string).collect();
                let n = rows.len();
                let _ = write!(
                    out,
                    ", row{} {} of its data.rows, from 1",
                    s(n),
                    rows.join(", ")
                );
                if n == MAX_ROWS {
                    out.push_str(" and maybe more");
                }
            }
            held_back |= p.rows.is_empty()
                && p.labels.is_empty()
                && !p.labels_cut
                && !matches!(p.what, What::Sort { .. });
            cut |= p.labels_cut;
        }
        if held_back {
            out.push_str(
                "\nThe labels stayed on this machine; the user can tell you which one it is.",
            );
        }
        if cut {
            out.push_str("\nLabels the user shared were left out: the report was too long.");
        }
        if self.left_out > 0 {
            let n = self.left_out;
            let were = if n == 1 { "was" } else { "were" };
            let _ = write!(
                out,
                "\n{n} pick{} {were} left out: the report was too long.",
                s(n)
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use tiles_intent::source::Table;
    use tiles_mcp::card::{Call, EnginePainter, Fetched, Query};

    use super::super::board::Selection;
    use super::super::state::{Drilled, Order, State};
    use super::{Pick, Report, What, report};

    /// Labels no text may hold unless the user opted in.
    const PLANTED: [&str; 4] = [
        "PLANTEDGERMANY",
        "PLANTEDCARD",
        "PLANTEDJUNE",
        "PLANTEDWALLET",
    ];

    /// A mixed dashboard: card 1's rows come from the call, card 2's from
    /// Omni.
    fn call() -> Call {
        let json = r#"{"v":1,"form":"stacked-bar","title":"Orders by region",
          "claim":{"kind":"composition","tone":"neutral"},
          "fields":{"x":"region","y":"orders","series":"method"},
          "data":{"rows":[
            {"region":"Spain","method":"PLANTEDWALLET","orders":4},
            {"region":"PLANTEDGERMANY","method":"PLANTEDWALLET","orders":6},
            {"region":"PLANTEDGERMANY","method":"PLANTEDCARD","orders":3},
            {"region":"Spain","method":"PLANTEDCARD","orders":2}]},
          "row":[{"v":1,"form":"column","title":"Revenue by region",
            "claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"orders.region","y":"orders.revenue"},
            "data":{"omni":{"topic":"orders","fields":["orders.region","orders.revenue"]}}}]}"#;
        let fetch = |_: Query<'_>, _: Instant| Ok(Fetched::omni(table()));
        Call::read(json, &EnginePainter::new().unwrap(), &fetch).unwrap()
    }

    fn table() -> Table {
        let rows = [("PLANTEDGERMANY", 5), ("Spain", 3)].map(|(region, revenue)| {
            let row = serde_json::json!({"orders.region": region, "orders.revenue": revenue});
            row.as_object().unwrap().clone()
        });
        Table::from_json_rows(rows.to_vec(), None, "omni.query").unwrap()
    }

    /// Everything a user can pick, focused on card `card`.
    fn picked(call: &Call, card: usize) -> State {
        let mut state = State {
            focus: Some(Selection {
                card,
                column: if card == 0 { "region" } else { "orders.region" }.into(),
                value: "PLANTEDGERMANY".into(),
            }),
            ..State::default()
        };
        state
            .hidden
            .insert(0, [String::from("PLANTEDCARD")].into_iter().collect());
        state.sorts.insert(1, Order::Asc);
        let mut request = call.requests[1].clone();
        request
            .fields
            .insert("x".into(), "orders.created_at[week]".into());
        state.drills.insert(
            1,
            vec![Drilled {
                request,
                within: ("orders.created_at[month]".into(), "PLANTEDJUNE".into()),
                intent: call.intents[1].clone(),
            }],
        );
        state
    }

    fn bytes(r: &Report) -> String {
        format!(
            "{}{}{}",
            serde_json::to_string(r).unwrap(),
            r.words("a1b2c3"),
            r.by_card("a1b2c3")
        )
    }

    /// The JSON read of `picked`'s card 1 focus, keyed by card id.
    fn json_of(card: usize) -> serde_json::Value {
        let call = call();
        report(&call, &picked(&call, card), &[]).by_card("a1b2c3")["a1b2c3"].clone()
    }

    #[test]
    fn the_json_read_names_the_focused_value_by_column_and_rows() {
        assert_eq!(
            json_of(0)["highlight"],
            serde_json::json!({
                "card": 1, "title": "Orders by region", "column": "region",
                "rows": [2, 3], "labels": [],
            })
        );
        // On a fetched card, by its column alone.
        assert_eq!(
            json_of(1)["highlight"],
            serde_json::json!({
                "card": 2, "title": "Revenue by region", "column": "orders.region",
                "rows": [], "labels": [],
            })
        );
    }

    #[test]
    fn the_json_read_names_the_hidden_series_by_column_count_and_rows() {
        assert_eq!(
            json_of(0)["hidden"],
            serde_json::json!([{
                "card": 1, "title": "Orders by region", "column": "method",
                "series": 1, "rows": [3, 4], "labels": [],
            }])
        );
    }

    #[test]
    fn the_json_read_names_each_cards_sort() {
        assert_eq!(
            json_of(0)["sort"],
            serde_json::json!([{
                "card": 2, "title": "Revenue by region", "order": "smallest first",
            }])
        );
    }

    #[test]
    fn the_json_read_names_the_drill_path_by_its_field() {
        assert_eq!(
            json_of(0)["drill"],
            serde_json::json!([{
                "card": 2, "title": "Revenue by region", "levels": 1,
                "by": "orders.created_at[week]", "labels": [],
            }])
        );
        let call = call();
        let shared = report(&call, &picked(&call, 1), &["Omni".to_string()]);
        assert_eq!(
            shared.by_card("a1b2c3")["a1b2c3"]["drill"][0]["labels"],
            serde_json::json!(["PLANTEDJUNE"]),
            "the period it drilled into, only with the opt-in"
        );
    }

    // ADR-222: the agent reads a picked value in the status line's words,
    // highlighted, in the words and as the JSON's key; nothing says focus.
    #[test]
    fn a_picked_value_reads_as_highlighted_in_the_words_and_the_json() {
        let call = call();
        let r = report(&call, &picked(&call, 0), &[]);
        let words = r.words("a1b2c3");
        assert!(
            words.contains(
                "- card 1 \"Orders by region\": highlighted a value by region, rows 2, 3"
            ),
            "{words}"
        );
        let json = r.by_card("a1b2c3");
        assert_eq!(json["a1b2c3"]["highlight"]["column"], "region", "{json}");
        let said = format!("{words}{json}");
        assert!(!said.contains("focus"), "{said}");
        let nothing = report(&call, &State::default(), &[]).by_card("a1b2c3");
        assert!(nothing["a1b2c3"]["highlight"].is_null(), "{nothing}");
        assert!(nothing["a1b2c3"].get("focus").is_none(), "{nothing}");
    }

    #[test]
    fn the_json_read_of_nothing_picked_is_keyed_by_the_card_and_empty() {
        let call = call();
        assert_eq!(
            report(&call, &State::default(), &[]).by_card("a1b2c3"),
            serde_json::json!({ "a1b2c3": {
                "title": "Orders by region", "cards": 2, "highlight": null,
                "hidden": [], "sort": [], "drill": [],
            } })
        );
    }

    #[test]
    fn no_label_leaves_the_pane_unless_the_user_opted_in() {
        let call = call();
        for card in [0, 1] {
            let state = picked(&call, card);
            for shared in [&[][..], &["BigQuery".to_string()][..]] {
                let r = report(&call, &state, shared);
                assert_eq!(r.picks.len(), 4);
                let said = bytes(&r);
                for label in PLANTED {
                    assert!(!said.contains(label), "{label} in {said}");
                }
                // Not "Spain" either: no row's label at all.
                assert!(!said.contains("Spain"), "{said}");
            }
        }
    }

    #[test]
    fn an_opted_in_origin_gives_its_own_cards_labels_and_no_others() {
        let call = call();
        let r = report(&call, &picked(&call, 1), &["Omni".to_string()]);
        assert_eq!(r.picks[0].labels, ["PLANTEDGERMANY"]);
        assert_eq!(r.picks[3].labels, ["PLANTEDJUNE"]);
        let said = bytes(&r);
        assert!(
            !said.contains("PLANTEDCARD"),
            "card 1 is not Omni's: {said}"
        );
        // The same focus picked on the card the model sent stays a position.
        let r = report(&call, &picked(&call, 0), &["Omni".to_string()]);
        assert_eq!(r.picks[0].labels, Vec::<String>::new());
        assert_eq!(r.picks[0].rows, [2, 3]);
    }

    #[test]
    fn picks_name_the_card_the_column_and_the_rows_the_model_sent() {
        let call = call();
        let r = report(&call, &picked(&call, 0), &[]);
        assert_eq!(
            r.picks[0],
            Pick {
                what: What::Focus {
                    column: "region".into()
                },
                card: 1,
                title: "Orders by region".into(),
                rows: vec![2, 3],
                labels: Vec::new(),
                labels_cut: false,
            }
        );
        assert_eq!(
            r.words("a1b2c3"),
            "The pane is open on card a1b2c3, \"Orders by region\" (2 cards). The user picked:\n\
             - card 1 \"Orders by region\": highlighted a value by region, rows 2, 3 of its data.rows, from 1\n\
             - card 1 \"Orders by region\": hid 1 series of method, rows 3, 4 of its data.rows, from 1\n\
             - card 2 \"Revenue by region\": sorted smallest first\n\
             - card 2 \"Revenue by region\": drilled 1 level, to orders.created_at[week]\n\
             The labels stayed on this machine; the user can tell you which one it is."
        );
        let r = report(&call, &State::default(), &[]);
        assert_eq!(
            r.words("a1b2c3"),
            "The pane is open on card a1b2c3, \"Orders by region\" (2 cards). The user has picked nothing."
        );
    }

    // Review round 3, item 11: the same card shown again is not "shown
    // before it".
    #[test]
    fn picks_on_a_card_shown_again_say_so() {
        let call = call();
        let r = report(&call, &picked(&call, 0), &[]);
        assert!(
            r.words_before("a1b2c3", true)
                .starts_with("On card a1b2c3, \"Orders by region\" (2 cards), before it was shown again, the user picked:"),
        );
        assert!(
            r.words_before("a1b2c3", false)
                .contains(", shown before it, ")
        );
    }

    #[test]
    fn a_hidden_series_of_a_mended_field_name_keeps_its_rows() {
        let json = r#"{"v":1,"form":"stacked-bar","title":"Orders by region",
          "claim":{"kind":"composition","tone":"neutral"},
          "fields":{"x":"region","y":"orders","series":" Method"},
          "data":{"rows":[
            {"region":"Spain","method":"PLANTEDWALLET","orders":4},
            {"region":"Spain","method":"PLANTEDCARD","orders":2},
            {"region":"PLANTEDGERMANY","method":"PLANTEDWALLET","orders":6},
            {"region":"PLANTEDGERMANY","method":"PLANTEDCARD","orders":3}]}}"#;
        let fetch = |_: Query<'_>, _: Instant| unreachable!("the rows came with the call");
        let call = Call::read(json, &EnginePainter::new().unwrap(), &fetch).unwrap();
        let mut state = State::default();
        state
            .toggle(&call.intents, 0, "PLANTEDCARD")
            .expect("the card has the series");
        assert_eq!(
            report(&call, &state, &[]).words("a1b2c3"),
            "The pane is open on card a1b2c3, \"Orders by region\" (1 card). The user picked:\n\
             - card 1 \"Orders by region\": hid 1 series of method, rows 2, 4 of its data.rows, from 1"
        );
    }

    #[test]
    fn a_report_that_came_over_the_line_is_cleaned_before_the_model_reads_it() {
        let hostile = "x\x1b]52;c;eA==\x07\u{202e}\ny";
        let r = Report {
            title: hostile.into(),
            cards: 1,
            picks: vec![Pick {
                what: What::Focus {
                    column: hostile.into(),
                },
                card: 1,
                title: hostile.into(),
                rows: Vec::new(),
                labels: vec![hostile.into()],
                labels_cut: false,
            }],
            ..Report::default()
        };
        let said = r.words("a1b2c3");
        assert_eq!(said.lines().count(), 2, "{said:?}");
        assert!(
            said.lines()
                .all(|l| tiles_intent::text::first_unsafe(l).is_none()),
            "{said:?}"
        );
    }
}
