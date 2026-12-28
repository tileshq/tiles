//! Round-trip properties of the intent parser (ADR-009), checked on
//! generated intents with shrinking, beside the `intent` fuzz target. An
//! intent Tiles accepted, written back as JSON, parses to the same intent:
//! whatever Tiles mended on the first read (cut text, controls, a lone
//! highlight, a unit's spelling) stays mended and is not mended again. A
//! failure prints the smallest intent proptest found and its seed; put that
//! in `round_trip.proptest-regressions` beside this file so every run tries
//! it first.
//!
//! A dashboard saved as a file (ADR-198) has the same property: whatever
//! call is saved, with whatever was focused and hidden on it, the file
//! reads back as the same document, and the call it draws saves as the same
//! cards again.
//!
//! `PROPTEST_CASES` sets how many intents each property tries: CI fixes it
//! on pull requests and raises it in the nightly run.

use std::collections::BTreeSet;

use proptest::prelude::*;
use serde_json::{Map, Value, json};
use tiles_intent::document::{Document, PlacedView};
use tiles_intent::{Cell, Intent, QUARTERS, Total};

/// Characters a model sends that Tiles takes: wide characters, combining
/// marks, a variation selector and skin tone, quotes, brackets and the
/// ellipsis a cut ends with.
const POOL: &[char] = &[
    'a',
    'b',
    'W',
    '3',
    '0',
    ' ',
    ' ',
    ' ',
    '\u{a0}',
    '\u{fe0f}',
    '\u{301}',
    '本',
    '👍',
    '\u{1f3fd}',
    '…',
    '"',
    '\\',
    '[',
    ']',
    ',',
    '.',
    '%',
    '€',
    '-',
];

/// Characters Tiles refuses or mends: controls, escapes, bidi and
/// zero-width characters.
const HOSTILE: &[char] = &[
    '\t', '\n', '\r', '\u{1b}', '\u{7}', '\u{7f}', '\u{85}', '\u{ad}', '\u{200b}', '\u{200d}',
    '\u{202e}', '\u{2066}', '\u{feff}',
];

/// Text from [`POOL`], up to `max` characters, often plain words, now and
/// then with a character from [`HOSTILE`].
fn some_text(max: usize) -> impl Strategy<Value = String> {
    prop_oneof![
        prop::sample::select(vec!["W1", "W2", "W3", "Signups dipped in W3", "launch", ""])
            .prop_map(str::to_string),
        prop::collection::vec(prop::sample::select(POOL), 0..=max)
            .prop_map(|c| c.into_iter().collect()),
        prop::collection::vec(prop::sample::select(POOL), 0..=max)
            .prop_map(|c| c.into_iter().collect()),
        // Now and then a character Tiles refuses or mends.
        (
            prop::collection::vec(prop::sample::select(POOL), 0..=max),
            prop::sample::select(HOSTILE),
            any::<prop::sample::Index>(),
        )
            .prop_map(|(mut c, h, at)| {
                c.insert(at.index(c.len() + 1), h);
                c.into_iter().collect()
            }),
        // Words long enough to be cut, with spaces where a cut may fall.
        (1..=max + 12)
            .prop_map(|n| { (0..n).map(|i| if i % 7 == 6 { ' ' } else { 'w' }).collect() }),
        // One word as long, which a cut cannot end at a space.
        (1..=max + 12).prop_map(|n| "w".repeat(n)),
    ]
}

/// A cell as a model sends it: a label, a number, or nothing.
fn cell() -> impl Strategy<Value = Value> {
    prop_oneof![
        some_text(10).prop_map(Value::from),
        (-50i32..50).prop_map(Value::from),
        (-1e6f64..1e6).prop_map(Value::from),
        Just(Value::Null),
    ]
}

/// A chart intent with inline rows, as a model might send it: sometimes
/// tidy, sometimes with what Tiles mends.
#[allow(clippy::too_many_lines)] // One strategy for every key an intent takes.
fn sent() -> impl Strategy<Value = Value> {
    let form = prop::sample::select(vec![
        "column",
        "bar",
        "line",
        "stacked-bar",
        "grouped-bar",
        "waterfall",
        "dot-plot",
    ]);
    let claim = (
        prop::sample::select(vec!["rank", "change", "trend", "Compare ", "share", "odd"]),
        prop::sample::select(vec!["good", "bad", "neutral", "Bad", ""]),
    );
    let unit = prop::option::of(prop::sample::select(vec![
        "percent", "eur", "usd", "gbp", "%", "€", "count", "", "points",
    ]));
    let rows = prop::collection::vec((cell(), cell(), prop::option::of(cell())), 1..10);
    let highlight = prop_oneof![
        Just(Value::Null),
        cell(),
        prop::collection::vec(cell(), 0..4).prop_map(Value::from),
    ];
    let total = prop_oneof![Just(Value::Null), cell(), Just(Value::Bool(false)),];
    let today = prop::option::of(cell());
    // A scatter's quadrants, sent to any form: the parser reads them, the
    // engine decides whether the form draws them.
    let quadrants = prop::option::of((
        -1e6f64..1e6,
        -50i32..50,
        prop::collection::vec(prop::option::of(some_text(40)), 4),
    ));
    let texts = (
        some_text(100),
        prop::option::of(some_text(130)),
        prop::option::of(some_text(56)),
        prop::option::of(some_text(46)),
    );
    (
        form, claim, unit, rows, highlight, total, today, quadrants, texts,
    )
        .prop_map(
            |(
                form,
                (kind, tone),
                unit,
                rows,
                highlight,
                total,
                today,
                quadrants,
                (title, subtitle, note, axis),
            )| {
                let series = rows.iter().any(|r| r.2.is_some());
                let rows: Vec<Value> = rows
                    .into_iter()
                    .map(|(x, y, s)| {
                        let mut row = Map::new();
                        row.insert("week".into(), x);
                        row.insert("signups".into(), y);
                        if let Some(s) = s {
                            row.insert("plan".into(), s);
                        }
                        Value::Object(row)
                    })
                    .collect();
                let mut fields = json!({"x": "week", "y": "signups"});
                if series {
                    fields["series"] = "plan".into();
                }
                let mut intent = json!({
                    "v": 1, "form": form, "title": title,
                    "claim": {"kind": kind, "tone": tone},
                    "fields": fields, "data": {"rows": rows},
                });
                let o = intent.as_object_mut().unwrap();
                for (key, value) in [
                    ("subtitle", subtitle.map(Value::from)),
                    ("note", note.map(Value::from)),
                    ("axis", axis.map(Value::from)),
                    ("unit", unit.map(Value::from)),
                    ("highlight", Some(highlight).filter(|h| !h.is_null())),
                    ("total", Some(total).filter(|t| !t.is_null())),
                    ("today", today),
                    (
                        "quadrants",
                        quadrants.map(|(x, y, names)| {
                            let mut q = json!({"x": x, "y": y});
                            for (key, name) in QUARTERS.iter().zip(names) {
                                if let Some(name) = name {
                                    q[*key] = name.into();
                                }
                            }
                            q
                        }),
                    ),
                ] {
                    if let Some(value) = value {
                        o.insert(key.into(), value);
                    }
                }
                intent
            },
        )
}

/// `intent` written as a model would send it, every key in its plain form.
fn written(intent: &Intent) -> String {
    let rows: Vec<Value> = intent
        .table
        .rows
        .iter()
        .map(|row| {
            let mut o = Map::new();
            for (name, cell) in intent.table.columns.iter().zip(row) {
                let value = match cell {
                    Cell::Number(n) => Value::from(*n),
                    Cell::Text(t) => Value::from(t.as_str()),
                    Cell::Null => Value::Null,
                };
                o.insert(name.clone(), value);
            }
            Value::Object(o)
        })
        .collect();
    let mut out = json!({
        "v": 1,
        "form": intent.form,
        "title": intent.title,
        "claim": {"kind": intent.claim.kind.name(), "tone": intent.claim.tone.name()},
        "fields": intent.fields,
        "data": {"rows": rows},
    });
    let o = out.as_object_mut().unwrap();
    for (role, list) in &intent.lists {
        o["fields"][role] = Value::from(list.clone());
    }
    let total = intent.total.as_ref().map(|t| match t {
        Total::Row(label) => Value::from(label.as_str()),
        Total::Steps => Value::Bool(false),
    });
    for (key, value) in [
        ("subtitle", intent.subtitle.as_deref().map(Value::from)),
        ("note", intent.note.as_deref().map(Value::from)),
        ("axis", intent.axis.as_deref().map(Value::from)),
        ("unit", intent.unit.map(|u| Value::from(u.name()))),
        ("line_unit", intent.line_unit.map(|u| Value::from(u.name()))),
        ("scale", intent.scale.map(|s| Value::from(s.name()))),
        (
            "highlight",
            (!intent.highlight.is_empty()).then(|| Value::from(intent.highlight.clone())),
        ),
        ("total", total),
        (
            "today",
            intent.today.as_ref().map(|t| match t {
                Cell::Number(n) => Value::from(*n),
                Cell::Text(t) => Value::from(t.as_str()),
                Cell::Null => Value::Null,
            }),
        ),
        (
            "quadrants",
            intent.quadrants.as_ref().map(|q| {
                let mut o = json!({"x": q.x, "y": q.y});
                for (key, name) in QUARTERS.iter().zip(&q.names) {
                    if !name.is_empty() {
                        o[*key] = name.as_str().into();
                    }
                }
                o
            }),
        ),
    ] {
        if let Some(value) = value {
            o.insert(key.into(), value);
        }
    }
    out.to_string()
}

/// `intent` as a round trip must keep it: without what Tiles said it
/// mended, which a second read has no cause to say again, and with its
/// columns in name order, since rows name their columns and the order a
/// column first appears in depends on which rows leave it out.
fn compared(intent: &Intent) -> Intent {
    let mut order: Vec<usize> = (0..intent.table.columns.len()).collect();
    order.sort_by_key(|&c| &intent.table.columns[c]);
    let mut out = Intent {
        notes: Vec::new(),
        ..intent.clone()
    };
    out.table.columns = order
        .iter()
        .map(|&c| intent.table.columns[c].clone())
        .collect();
    out.table.rows = intent
        .table
        .rows
        .iter()
        .map(|row| order.iter().map(|&c| row[c].clone()).collect())
        .collect();
    out
}

proptest! {
    /// An intent Tiles accepted, written back, parses the same: the same
    /// form, text, claim, fields, highlight, units, note, axis, total, today and
    /// rows.
    #[test]
    fn an_intent_parses_the_same_after_a_round_trip(sent in sent()) {
        let Ok(first) = tiles_intent::parse(&sent.to_string()) else {
            return Ok(());
        };
        let again = written(&first);
        let second = tiles_intent::parse(&again);
        prop_assert!(second.is_ok(), "refused on the second read: {:?}\n{again}", second);
        let second = second.unwrap();
        prop_assert_eq!(compared(&second), compared(&first), "written as {}", again);
    }

    /// What Tiles mended on the first read is mended for good: the intent
    /// it read, written back, has nothing left to mend.
    #[test]
    fn an_intent_read_once_has_nothing_left_to_mend(sent in sent()) {
        let Ok(first) = tiles_intent::parse(&sent.to_string()) else {
            return Ok(());
        };
        let again = written(&first);
        if let Ok(second) = tiles_intent::parse(&again) {
            prop_assert!(second.notes.is_empty(), "{:?}\nwritten as {}", second.notes, again);
        }
    }
}

/// Most generated intents are accepted, so the properties above are about
/// something: the generator is not left to send refusals only.
#[test]
fn most_generated_intents_are_accepted() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let tries = 400;
    let accepted = (0..tries)
        .filter(|_| {
            let sent = sent().new_tree(&mut runner).unwrap().current();
            tiles_intent::parse(&sent.to_string()).is_ok()
        })
        .count();
    assert!(accepted * 4 > tries, "{accepted} of {tries} accepted");
}

/// Text a saved card or heading may hold: words of letters and digits.
fn words(max: usize) -> impl Strategy<Value = String> {
    proptest::collection::vec("[A-Za-z][a-z0-9]{0,8}", 1..4)
        .prop_map(move |w| w.join(" ").chars().take(max).collect::<String>())
        .prop_map(|s| s.trim().to_string())
        .prop_filter("not empty", |s| !s.is_empty())
}

/// A column card of 1 to 5 distinct regions typed in the call, or one of
/// orders by month asked of Omni.
fn saved_card() -> impl Strategy<Value = Value> {
    let typed = (
        words(60),
        proptest::collection::btree_set("[A-Z][a-z]{1,6}", 1..6),
        proptest::collection::vec(0u32..10_000, 6),
    )
        .prop_map(|(title, labels, values)| {
            let rows: Vec<Value> = labels
                .iter()
                .zip(values)
                .map(|(l, v)| json!({"region": l, "orders": v}))
                .collect();
            json!({"form": "column", "title": title, "claim": {"kind": "rank", "tone": "neutral"},
                "fields": {"x": "region", "y": "orders"}, "data": {"rows": rows}})
        });
    let omni = (words(60), 1u32..500).prop_map(|(title, limit)| {
        json!({"v": 1, "form": "column", "title": title, "claim": {"kind": "rank", "tone": "good"},
            "fields": {"x": "orders.created_at[month]", "y": "orders.count"},
            "data": {"omni": {"topic": "orders", "fields": ["orders.created_at[month]", "orders.count"],
            "sorts": [{"field": "orders.created_at[month]", "desc": false}], "limit": limit}}})
    });
    prop_oneof![typed, omni]
}

/// A chart call of 1 to 8 cards in 1 to 4 rows of 1 to 4, with or without
/// a dashboard heading.
fn saved_call() -> impl Strategy<Value = Value> {
    (
        proptest::collection::vec(proptest::collection::vec(saved_card(), 1..=4), 1..=4),
        proptest::option::of((words(80), proptest::option::of(words(100)))),
    )
        .prop_map(|(rows, heading)| {
            let mut left = 8usize;
            let mut kept: Vec<Vec<Value>> = Vec::new();
            for mut row in rows {
                row.truncate(left);
                left -= row.len();
                if !row.is_empty() {
                    kept.push(row);
                }
            }
            let mut it = kept.into_iter();
            let mut first_row = it.next().unwrap_or_default().into_iter();
            let mut call = first_row.next().unwrap_or(Value::Null);
            let beside: Vec<Value> = first_row.collect();
            if !beside.is_empty() {
                call["row"] = json!(beside);
            }
            let below: Vec<Value> = it.map(|r| json!(r)).collect();
            if !below.is_empty() {
                call["rows"] = json!(below);
            }
            if let Some((title, note)) = heading {
                call["dashboard"] = json!({"title": title, "note": note});
            }
            call
        })
}

proptest! {
    /// ADR-198: whatever dashboard is saved, with whatever was focused and
    /// hidden on it, the file reads back as the same document, and the call
    /// it draws saves as the same document again.
    #[test]
    fn a_saved_dashboard_reads_back_the_same(
        call in saved_call(),
        id in "[0-9a-f]{32}",
        saved in proptest::option::of(0u64..8_000_000_000),
        focus in proptest::option::of((0usize..8, 0usize..6)),
        hide in proptest::collection::btree_map(0usize..8, 0usize..6, 0..4),
    ) {
        let mut doc = Document::from_call(&call.to_string(), &id).unwrap();
        doc.saved = saved.map(tiles_intent::document::day_of);
        let placed: Vec<_> = doc
            .layout
            .iter()
            .flatten()
            .map(|id| doc.cards.iter().find(|c| &c.id == id).unwrap().clone())
            .collect();
        let label = |card: usize, n: usize| -> Option<String> {
            let rows = placed.get(card)?.rows.as_ref()?;
            rows.get(n % rows.len())?["region"].as_str().map(str::to_string)
        };
        doc.set_view(&PlacedView {
            focus: focus.and_then(|(c, n)| Some((c, "region".to_string(), label(c, n)?))),
            hidden: hide
                .iter()
                .filter_map(|(c, n)| Some((*c, BTreeSet::from([label(*c, *n)?]))))
                .collect(),
        });
        let back = Document::read(&doc.to_json()).unwrap();
        prop_assert_eq!(&back, &doc);
        let mut again = Document::from_call(&doc.to_call(), &id).unwrap();
        // The call holds no day: a save gives the document one.
        prop_assert_eq!(&again.saved, &None);
        again.saved.clone_from(&back.saved);
        again.set_view(&back.placed_view());
        prop_assert_eq!(again, doc);
    }
}
