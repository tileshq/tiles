//! The dashboard file (ADR-198): what the writer keeps, what the strict
//! reader refuses, and that a written document reads back as itself. The
//! round trip on generated dashboards is a property in
//! `tests/round_trip.rs`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{Document, KIND, MAX_DEPTH, MAX_DOCUMENT_BYTES, PlacedView, VERSION, day_of, is_day};
use crate::parse_request;

const ID: &str = "0123456789abcdef0123456789abcdef";

fn fixture() -> String {
    std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/pane/dashboard.json"
    ))
    .unwrap()
}

/// A column card of orders by month, from Omni.
fn by_month() -> Value {
    json!({"v":1,"form":"column","title":"July was the busiest month",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.created_at[month]","y":"orders.count"},"highlight":["2026-07-01"],
        "data":{"omni":{"topic":"orders","fields":["orders.created_at[month]","orders.count"],
        "sorts":[{"field":"orders.created_at[month]","desc":false}],"limit":6}}})
}

/// A column card with rows of its own.
fn typed() -> Value {
    json!({"v":1,"form":"column","title":"Germany places the most orders",
        "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
        "highlight":["Germany"],"data":{"rows":[{"region":"Germany","orders":5},
        {"region":"France","orders":3},{"region":"Spain","orders":2}]}})
}

/// The Omni card with the typed one beside it, under a heading.
fn mixed() -> Value {
    let mut call = by_month();
    call["row"] = json!([typed()]);
    call["dashboard"] = json!({"title": "Orders", "note": "Two cards"});
    call
}

fn doc_of(call: &Value) -> Document {
    Document::from_call(&call.to_string(), ID).unwrap()
}

/// A refusal's start, and the change to a good file that makes it.
type Case<'a> = (&'a str, &'a dyn Fn(&mut Value));

/// A card's position, the key of its intent a refusal names, and the
/// change to the card that makes it.
type CardCase<'a> = (usize, &'a str, &'a dyn Fn(&mut Value));

fn refusal(v: &Value) -> String {
    Document::read(&v.to_string()).unwrap_err().to_string()
}

#[test]
fn a_saved_call_reads_back_as_the_same_document_and_draws_the_same_cards() {
    let call = fixture();
    let doc = Document::from_call(&call, ID).unwrap();
    assert_eq!(doc.kind, KIND);
    assert_eq!(doc.version, VERSION);
    assert_eq!(doc.cards.len(), 8);
    assert_eq!(
        doc.layout,
        [
            vec!["c1", "c2", "c3"],
            vec!["c4", "c5"],
            vec!["c6", "c7", "c8"]
        ]
    );
    assert_eq!(doc.title.as_deref(), Some("Payments, Q2 2026"));
    assert!(doc.cards.iter().all(super::Card::typed));
    let text = doc.to_json();
    assert_eq!(Document::read(&text).unwrap(), doc);

    // The call it gives back holds the same cards, read the same way.
    let original: Value = serde_json::from_str(&call).unwrap();
    let again: Value = serde_json::from_str(&doc.to_call()).unwrap();
    let cards = |v: &Value| -> Vec<Value> {
        let mut first = v.clone();
        let o = first.as_object_mut().unwrap();
        let row = o.remove("row").unwrap_or(json!([]));
        let rows = o.remove("rows").unwrap_or(json!([]));
        o.remove("dashboard");
        let mut all = vec![first];
        all.extend(row.as_array().unwrap().iter().cloned());
        for r in rows.as_array().unwrap() {
            all.extend(r.as_array().unwrap().iter().cloned());
        }
        all
    };
    let (before, after) = (cards(&original), cards(&again));
    assert_eq!(before.len(), after.len());
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(
            parse_request(&b.to_string()).unwrap(),
            parse_request(&a.to_string()).unwrap()
        );
    }
    assert_eq!(again["dashboard"], original["dashboard"]);
    assert_eq!(Document::from_call(&doc.to_call(), ID).unwrap(), doc);
}

#[test]
fn an_omni_card_keeps_its_query_and_no_row() {
    let doc = doc_of(&mixed());
    let omni = &doc.cards[0];
    assert!(omni.rows.is_none());
    assert_eq!(omni.query.as_ref().unwrap()["omni"]["topic"], "orders");
    assert!(!omni.intent.contains_key("data"));
    assert!(!omni.intent.contains_key("v"));
    assert!(doc.cards[1].typed());
    assert_eq!(doc.layout, [vec!["c1", "c2"]]);
    assert_eq!(Document::read(&doc.to_json()).unwrap(), doc);
}

#[test]
fn keys_tiles_does_not_take_are_left_out_on_save() {
    let mut call = typed();
    call["colour"] = json!("red");
    let doc = doc_of(&call);
    assert!(!doc.cards[0].intent.contains_key("colour"));
}

#[test]
fn a_card_that_reads_a_file_cannot_be_saved() {
    let mut call = typed();
    call["data"] = json!({"file": {"path": "orders.csv"}});
    let e = Document::from_call(&call.to_string(), ID)
        .unwrap_err()
        .to_string();
    assert!(e.contains("reads its rows from a file"), "{e}");
    assert!(e.contains("cannot be saved"), "{e}");
    assert!(!e.contains("orders.csv"), "{e}");

    // A file that names one by hand is refused on reading too.
    let mut v: Value = serde_json::from_str(&doc_of(&typed()).to_json()).unwrap();
    v["cards"][0].as_object_mut().unwrap().remove("rows");
    v["cards"][0]["query"] = json!({"file": {"path": "orders.csv"}});
    let e = refusal(&v);
    assert!(e.starts_with("cards[0].query.file:"), "{e}");
}

#[test]
fn the_reader_refuses_an_unknown_kind_version_or_key() {
    let good: Value = serde_json::from_str(&doc_of(&mixed()).to_json()).unwrap();
    let with = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        refusal(&v)
    };
    let cases: [Case; 13] = [
        ("kind: is not tiles-dashboard", &|v| {
            v["kind"] = json!("dashboard");
        }),
        ("kind: is missing", &|v| {
            v.as_object_mut().unwrap().remove("kind");
        }),
        ("version: is 2, newer than this Tiles reads", &|v| {
            v["version"] = json!(2);
        }),
        ("version: is not a version", &|v| v["version"] = json!(0)),
        ("version: is not a version", &|v| v["version"] = json!("1")),
        ("theme: is not a key of a dashboard file", &|v| {
            v["theme"] = json!("dark");
        }),
        (
            "cards[1].fetched: is not a key of a card: a dashboard file keeps no fetched rows",
            &|v| {
                v["cards"][1]["fetched"] = json!([{"region": "Germany"}]);
            },
        ),
        ("cards[0].intent.v: is not a key of a card's intent", &|v| {
            v["cards"][0]["intent"]["v"] = json!(1);
        }),
        (
            "cards[0].intent.data: is not a key of a card's intent",
            &|v| {
                v["cards"][0]["intent"]["data"] = json!({"rows": []});
            },
        ),
        ("cards[0].intent.colour: is not a key", &|v| {
            v["cards"][0]["intent"]["colour"] = json!("red");
        }),
        ("cards[0].query.sql: is not a key of a query", &|v| {
            v["cards"][0]["query"]["sql"] = json!("SELECT 1");
        }),
        ("view.sort: is not a key of the view", &|v| {
            v["view"] = json!({"sort": {}});
        }),
        ("view.focus.row: is not a key of a focus", &|v| {
            v["view"] =
                json!({"focus": {"card": "c2", "column": "region", "value": "Spain", "row": 2}});
        }),
    ];
    for (want, f) in cases {
        let got = with(f);
        assert!(got.starts_with(want), "want {want:?}, got {got:?}");
    }
}

#[test]
fn the_reader_refuses_a_broken_shape() {
    let good: Value = serde_json::from_str(&doc_of(&mixed()).to_json()).unwrap();
    let with = |f: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        f(&mut v);
        refusal(&v)
    };
    let cases: [Case; 11] = [
        ("id: is not 32 lowercase hex", &|v| v["id"] = json!("ABC")),
        ("cards: a dashboard holds 1 to 8 cards", &|v| {
            v["cards"] = json!([]);
        }),
        ("cards[1].id: repeats", &|v| {
            v["cards"][1]["id"] = json!("c1");
            v["layout"] = json!([["c1"]]);
        }),
        ("cards[1].id: is not 1 to 32", &|v| {
            v["cards"][1]["id"] = json!("C 2");
        }),
        ("cards[1]: needs exactly one of query and rows", &|v| {
            v["cards"][1]["query"] = good["cards"][0]["query"].clone();
        }),
        ("layout: leaves a card out", &|v| {
            v["layout"] = json!([["c1"]]);
        }),
        ("layout[0][1]: names no card", &|v| {
            v["layout"] = json!([["c1", "c9"]]);
        }),
        ("layout[1][0]: places a card twice", &|v| {
            v["layout"] = json!([["c1", "c2"], ["c1"]]);
        }),
        ("note: a dashboard note needs a title", &|v| {
            v.as_object_mut().unwrap().remove("title");
        }),
        ("title: is empty", &|v| v["title"] = json!(" Orders")),
        ("cards[1].rows[0]", &|v| {
            v["cards"][1]["rows"] = json!([{"region": {"a": 1}}]);
        }),
    ];
    for (want, f) in cases {
        let got = with(f);
        assert!(got.starts_with(want), "want {want:?}, got {got:?}");
    }
    assert!(
        Document::read("[]")
            .unwrap_err()
            .to_string()
            .contains("no object")
    );
    assert!(
        Document::read("{")
            .unwrap_err()
            .to_string()
            .contains("not JSON")
    );
}

#[test]
fn the_reader_refuses_a_host_a_path_or_a_token_without_repeating_it() {
    let good: Value = serde_json::from_str(&doc_of(&mixed()).to_json()).unwrap();
    let secrets = [
        ("https://acme.omniapp.co", "a web address"),
        ("acme.omniapp.co", "a host name"),
        ("/Users/someone/orders.csv", "a path on a machine"),
        ("/home/someone/orders.csv", "a path on a machine"),
        ("read from /HOME/Someone/orders.csv", "a path on a machine"),
        ("file at /mnt/home/x", "a path on a machine"),
        ("~/orders.csv", "a path on a machine"),
        ("C:\\Users\\someone", "a path on a machine"),
        ("ghp_0123456789abcdefABCDEF0123", "what looks like a token"),
        ("key sk-0123456789abcdef0123", "what looks like a token"),
        (
            "aB3dE5fG7hJ9kL1mN3pQ5rS7tU9vW1xY3z",
            "what looks like a token",
        ),
        ("Bearer abcdefabcdefabcdef", "what looks like a token"),
        ("-----BEGIN PRIVATE KEY-----", "a key"),
    ];
    for (secret, what) in secrets {
        for at in ["title", "note", "row", "intent", "query"] {
            let mut v = good.clone();
            match at {
                "title" | "note" => v[at] = json!(secret),
                "row" => v["cards"][1]["rows"][0]["region"] = json!(secret),
                "intent" => v["cards"][1]["intent"]["subtitle"] = json!(secret),
                _ => v["cards"][0]["query"]["omni"]["topic"] = json!(secret),
            }
            let e = refusal(&v);
            assert!(e.contains(what), "{secret} in {at}: {e}");
            assert!(!e.contains(secret), "{secret} in {at}: {e}");
        }
    }
    // Labels and names that only look a little like those are kept.
    for fine in [
        "/checkout",
        "/homepage",
        "/home",
        "work/home split",
        "/emoh/",
        "Revenue / user",
        "orders.created_at[month]",
        "analytics.orders_by_region_2026_q2_totals",
        "W10",
    ] {
        assert_eq!(super::leak(fine), None, "{fine}");
    }
}

// A release build's binary is refused if it holds a builder's home path as
// text (ADR-022, scripts/check-release-binary.py), and a nightly build
// carries this reader (ADR-197). So the reader, which looks for such paths,
// may not spell one in its own text.
#[test]
fn the_reader_spells_no_home_path_a_release_binary_is_refused_for() {
    let source = include_str!("../document.rs");
    for path in ["/home/", "/Users/"] {
        assert!(!source.contains(path), "document.rs spells {path}");
    }
}

#[test]
fn the_reader_refuses_input_over_its_size_or_depth() {
    let big = format!(
        "{{\"kind\":\"{KIND}\",\"x\":\"{}\"}}",
        "a".repeat(MAX_DOCUMENT_BYTES)
    );
    let e = Document::read(&big).unwrap_err().to_string();
    assert!(e.contains("byte limit of a dashboard file"), "{e}");
    let deep = format!("{}{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
    let e = Document::read(&deep).unwrap_err().to_string();
    assert!(e.contains("deeper than 16 levels"), "{e}");
    // Brackets inside text do not count.
    assert_eq!(
        super::depth(r#"{"a":"[[[[[[[[[[[[[[[[[[[[\"[["}"#, MAX_DEPTH),
        1
    );
}

#[test]
fn a_view_is_kept_only_on_cards_with_typed_rows() {
    let mut doc = doc_of(&mixed());
    doc.set_view(&PlacedView {
        // A month label came from Omni's rows: never saved.
        focus: Some((0, "orders.created_at[month]".into(), "2026-08-01".into())),
        hidden: BTreeMap::from([
            (0, BTreeSet::from(["orders.count".to_string()])),
            (
                1,
                BTreeSet::from(["Spain".to_string(), "Atlantis".to_string()]),
            ),
        ]),
    });
    assert_eq!(doc.view.focus, None);
    assert_eq!(
        doc.view.hidden,
        BTreeMap::from([("c2".to_string(), vec!["Spain".to_string()])])
    );
    let text = doc.to_json();
    assert!(!text.contains("2026-08-01"), "{text}");
    assert!(!text.contains("Atlantis"), "{text}");
    let back = Document::read(&text).unwrap();
    assert_eq!(back, doc);
    assert_eq!(
        back.placed_view(),
        PlacedView {
            focus: None,
            hidden: BTreeMap::from([(1, BTreeSet::from(["Spain".to_string()]))]),
        }
    );

    doc.set_view(&PlacedView {
        focus: Some((1, "region".into(), "France".into())),
        hidden: BTreeMap::new(),
    });
    let back = Document::read(&doc.to_json()).unwrap();
    assert_eq!(
        back.placed_view().focus,
        Some((1, "region".into(), "France".into()))
    );

    // A file that names a fetched card's value by hand is refused.
    let mut v: Value = serde_json::from_str(&doc.to_json()).unwrap();
    v["view"] = json!({"focus": {"card": "c1", "column": "orders.created_at[month]", "value": "2026-08-01"}});
    assert!(refusal(&v).contains("whose rows are fetched"));
    v["view"] = json!({"hidden": {"c1": ["orders.count"]}});
    assert!(refusal(&v).contains("whose rows are fetched"));
    v["view"] = json!({"focus": {"card": "c2", "column": "region", "value": "Atlantis"}});
    assert!(refusal(&v).contains("do not hold"));
    v["view"] = json!({"hidden": {"c2": ["Spain", "Spain"]}});
    assert!(refusal(&v).contains("twice"));
    v["view"] = json!({"hidden": {"c2": []}});
    assert!(refusal(&v).contains("hides nothing"));
}

#[test]
fn a_warehouse_card_keeps_its_query() {
    let mut call = typed();
    call["data"] = json!({"warehouse": {"sql": "SELECT region, SUM(n) AS orders FROM shop.orders GROUP BY region", "limit": 10}});
    let doc = doc_of(&call);
    assert!(
        doc.cards[0]
            .query
            .as_ref()
            .unwrap()
            .contains_key("warehouse")
    );
    assert_eq!(Document::read(&doc.to_json()).unwrap(), doc);
}

#[test]
fn the_fuzz_seeds_read_as_their_names_say() {
    let seed = |name: &str| {
        std::fs::read_to_string(format!(
            "{}/../../fuzz/corpus/dashboard_doc/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    for name in [
        "saved-dashboard",
        "omni-and-typed",
        "saved-day",
        "asked-first",
    ] {
        let doc = Document::read(&seed(name)).unwrap();
        assert_eq!(Document::read(&doc.to_json()).unwrap(), doc, "{name}");
    }
    for (name, why) in [
        ("newer-version", "newer than this Tiles reads"),
        ("claim-unknown-key", "is not written as Tiles writes a card"),
        ("view-on-fetched-card", "whose rows are fetched"),
        ("web-address-in-note", "a web address"),
        (
            "saved-not-a-day",
            "saved: is not a day written as YYYY-MM-DD",
        ),
    ] {
        let e = Document::read(&seed(name)).unwrap_err().to_string();
        assert!(e.contains(why), "{name}: {e}");
    }
    assert!(Document::from_call(&seed("call-omni-and-typed"), ID).is_ok());
    let e = Document::from_call(&seed("call-file-card"), ID).unwrap_err();
    assert!(e.to_string().contains("cannot be saved"), "{e}");
}

#[test]
fn the_reader_refuses_an_intent_the_chart_reader_would_change_by_its_key() {
    let good: Value = serde_json::from_str(&doc_of(&mixed()).to_json()).unwrap();
    let long_title =
        "Germany places the most orders of any region this quarter by a wide margin again";
    let cases: [CardCase; 15] = [
        (0, "claim.colour", &|v| {
            v["intent"]["claim"]["colour"] = json!("red");
        }),
        (1, "claim.colour", &|v| {
            v["intent"]["claim"]["colour"] = json!("red");
        }),
        (0, "claim.kind", &|v| {
            v["intent"]["claim"]["kind"] = json!("forecast");
        }),
        (1, "claim.kind", &|v| {
            v["intent"]["claim"]["kind"] = json!("Rank");
        }),
        (1, "claim.tone", &|v| {
            v["intent"]["claim"]["tone"] = json!("great");
        }),
        (1, "claim.tone", &|v| {
            v["intent"]["claim"].as_object_mut().unwrap().remove("tone");
        }),
        (1, "unit", &|v| v["intent"]["unit"] = json!("furlongs")),
        (0, "unit", &|v| v["intent"]["unit"] = json!("$")),
        (1, "highlight", &|v| {
            v["intent"]["highlight"] = json!("Germany");
        }),
        (1, "highlight", &|v| v["intent"]["highlight"] = json!(null)),
        (1, "highlight", &|v| {
            v["intent"]["highlight"] = json!(["Germany", {"a": 1}]);
        }),
        (1, "title", &|v| {
            v["intent"]["title"] = json!(format!("{long_title} {long_title}"));
        }),
        // A note beside no highlighted mark is left out.
        (0, "note", &|v| {
            v["intent"].as_object_mut().unwrap().remove("highlight");
            v["intent"]["note"] = json!("Peak season");
        }),
        // A field read as a column of the rows spelled another way.
        (1, "fields.x", &|v| {
            v["intent"]["fields"]["x"] = json!("Region");
        }),
        // A percent unit on a measure of thousands is drawn as a count.
        (1, "unit", &|v| {
            v["intent"]["unit"] = json!("percent");
            v["rows"] = json!([{"region": "Germany", "orders": 5000},
                {"region": "France", "orders": 3000}, {"region": "Spain", "orders": 2000}]);
        }),
    ];
    for (n, (card, key, f)) in cases.into_iter().enumerate() {
        let mut v = good.clone();
        f(&mut v["cards"][card]);
        let got = refusal(&v);
        let want = format!("cards[{card}].intent.{key}: is not written as Tiles writes a card");
        assert!(
            got.starts_with(&want),
            "case {n}: want {want:?}, got {got:?}"
        );
        for text in ["furlongs", "forecast", "Peak season", "Region", "great"] {
            assert!(!got.contains(text), "case {n}: {got}");
        }
    }
}

#[test]
fn a_call_the_chart_tool_loosens_saves_as_tiles_writes_it() {
    let mut call = typed();
    call["claim"] = json!({"kind": "Rank", "tone": " GOOD", "colour": "red"});
    call["unit"] = json!("$");
    call["highlight"] = json!("Germany");
    let doc = doc_of(&call);
    let intent = &doc.cards[0].intent;
    assert_eq!(intent["claim"], json!({"kind": "rank", "tone": "good"}));
    assert_eq!(intent["unit"], json!("usd"));
    assert_eq!(intent["highlight"], json!(["Germany"]));
    assert_eq!(Document::read(&doc.to_json()).unwrap(), doc);
    let saved = parse_request(&Value::Object(doc.cards[0].to_intent()).to_string()).unwrap();
    assert!(saved.notes.is_empty(), "{:?}", saved.notes);
    // It draws as the call drew.
    let drawn = |json: &str| {
        let mut i = parse_request(json).unwrap().into_intent().unwrap();
        i.notes.clear();
        i
    };
    assert_eq!(
        drawn(&call.to_string()),
        drawn(&Value::Object(doc.cards[0].to_intent()).to_string())
    );

    // What only the rows settle, or what reading would still change, is
    // refused on save, naming the card and the key.
    let long_title =
        "Germany places the most orders of any region this quarter by a wide margin again";
    for (key, change) in [
        ("highlight", json!({"highlight": "[\"Germany\"]"})),
        (
            "title",
            json!({"title": format!("{long_title} {long_title}")}),
        ),
        ("note", json!({"highlight": null, "note": "Peak season"})),
        (
            "fields.x",
            json!({"fields": {"x": "Region", "y": "orders"}}),
        ),
        (
            "unit",
            json!({"unit": "percent", "data": {"rows": [{"region": "Germany", "orders": 5000},
                {"region": "France", "orders": 3000}]}}),
        ),
    ] {
        let mut beside = typed();
        for (k, v) in change.as_object().unwrap() {
            beside[k] = v.clone();
        }
        let mut call = by_month();
        call["row"] = json!([beside]);
        let e = Document::from_call(&call.to_string(), ID)
            .unwrap_err()
            .to_string();
        let want = format!("cards[1].intent.{key}: is not written as Tiles writes a card");
        assert!(e.starts_with(&want), "want {want:?}, got {e:?}");
    }
}

#[test]
fn a_refusal_never_repeats_a_key_or_value_that_may_be_a_secret() {
    const TOKEN: &str = "ghp_0123456789abcdefABCDEF0123";
    let good: Value = serde_json::from_str(&doc_of(&mixed()).to_json()).unwrap();
    let cases: [&dyn Fn(&mut Value); 11] = [
        &|v| v[TOKEN] = json!(1),
        &|v| v["cards"][1][TOKEN] = json!(1),
        &|v| v["cards"][1]["intent"][TOKEN] = json!(1),
        &|v| v["cards"][0]["query"][TOKEN] = json!(1),
        &|v| v["view"] = json!({TOKEN: 1}),
        &|v| v["view"] = json!({"focus": {TOKEN: 1}}),
        &|v| v["view"] = json!({"hidden": {TOKEN: ["Spain"]}}),
        &|v| v["cards"] = json!(TOKEN),
        &|v| v["cards"] = json!([TOKEN]),
        &|v| v["layout"] = json!([TOKEN]),
        &|v| v["view"] = json!(TOKEN),
    ];
    for (n, f) in cases.into_iter().enumerate() {
        let mut v = good.clone();
        f(&mut v);
        let e = refusal(&v);
        assert!(!e.contains("ghp_"), "case {n}: {e}");
    }
    let e = Document::read(&format!("{{\"kind\": \"{KIND}\", \"{TOKEN}\"")).unwrap_err();
    assert!(!e.to_string().contains("ghp_"), "{e}");
}

// ADR-198: a title says what its rows showed, and fetched rows are asked
// for again at every open, so the file keeps the day it was first saved
// and counts the titles that day dates: those over fetched rows, never
// those over rows the file itself holds.
#[test]
fn the_day_saved_dates_the_titles_over_fetched_rows() {
    let mut doc = doc_of(&mixed());
    assert_eq!(doc.saved, None);
    assert!(
        !doc.to_json().contains("\"saved\""),
        "no day until a save gives one"
    );
    let fetched = doc.cards.iter().filter(|c| c.query.is_some()).count();
    assert!(fetched > 0 && fetched < doc.cards.len(), "{fetched}");
    assert_eq!(doc.dated_titles(), fetched);
    assert_eq!(doc_of(&typed()).dated_titles(), 0);

    doc.saved = Some("2026-12-28".into());
    let back = Document::read(&doc.to_json()).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.saved.as_deref(), Some("2026-12-28"));

    for day in [
        "2026-12-28",
        "2024-02-29",
        "2000-02-29",
        "1970-01-01",
        "9999-12-31",
    ] {
        assert!(is_day(day), "{day}");
    }
    for day in [
        "",
        "2026-12-32",
        "2026-13-01",
        "2026-00-10",
        "2026-02-29",
        "1900-02-29",
        "2026-1-01",
        "2026/12/28",
        "28-12-2026",
        "2026-12-28T10:00",
        " 2026-12-28",
        "2026-12-2\u{662}",
        "\u{1b}[2J6-12-28",
    ] {
        assert!(!is_day(day), "{day:?}");
        let mut v: Value = serde_json::from_str(&doc.to_json()).unwrap();
        v["saved"] = json!(day);
        let e = refusal(&v);
        assert!(
            e.contains("saved: is not a day written as YYYY-MM-DD"),
            "{day:?}: {e}"
        );
        assert!(day.is_empty() || !e.contains(day), "{day:?}: {e}");
    }
    let mut v: Value = serde_json::from_str(&doc.to_json()).unwrap();
    v["saved"] = json!(20_261_228);
    assert!(
        refusal(&v).contains("is not a dashboard file"),
        "{}",
        refusal(&v)
    );

    for (seconds, day) in [
        (0, "1970-01-01"),
        (86_399, "1970-01-01"),
        (86_400, "1970-01-02"),
        (951_782_400, "2000-02-29"),
        (951_868_800, "2000-03-01"),
        (1_798_416_000, "2026-12-28"),
        (1_798_502_399, "2026-12-28"),
        (4_102_444_800, "2100-01-01"),
    ] {
        assert_eq!(day_of(seconds), day, "{seconds}");
        assert!(is_day(&day_of(seconds)));
    }
}

// The chart tool reads text under `dashboard` as its title, and a title
// with nothing to see as no heading, its note left out (ADR-207). What the
// pane draws from such a call saves and reads back the same way; a note
// with no title at all is still refused, as the chart tool refuses it.
#[test]
fn a_heading_saves_as_the_chart_tool_draws_it() {
    let mut call = mixed();
    call["dashboard"] = json!("Orders");
    let doc = doc_of(&call);
    assert_eq!(doc.title.as_deref(), Some("Orders"));
    assert_eq!(doc.note, None);
    assert_eq!(Document::read(&doc.to_json()).unwrap(), doc);
    let again: Value = serde_json::from_str(&doc.to_call()).unwrap();
    assert_eq!(again["dashboard"], json!({"title": "Orders"}));

    call["dashboard"] = json!({"title": " ", "note": "Two cards"});
    let doc = doc_of(&call);
    assert_eq!((doc.title.as_deref(), doc.note.as_deref()), (None, None));
    assert_eq!(Document::read(&doc.to_json()).unwrap(), doc);
    let again: Value = serde_json::from_str(&doc.to_call()).unwrap();
    assert!(again.get("dashboard").is_none(), "{again}");

    call["dashboard"] = json!({"note": "Two cards"});
    let e = Document::from_call(&call.to_string(), ID)
        .unwrap_err()
        .to_string();
    assert!(e.contains("a dashboard note needs a title"), "{e}");
}
