use super::{
    Cell, ClaimKind, IntentError, MAX_PAYLOAD_BYTES, MAX_ROWS, Scale, Target, Tone, Total, Unit,
    parse, parse_request,
};

const GOOD: &str = r#"{
  "v": 1,
  "form": "column",
  "title": "Signups dipped in W3",
  "claim": { "kind": "change", "tone": "bad" },
  "fields": { "x": "week", "y": "signups" },
  "highlight": ["W3"],
  "data": { "rows": [
    { "week": "W1", "signups": 412 },
    { "week": "W2", "signups": 431 },
    { "week": "W3", "signups": 298 }
  ] }
}"#;

fn err(json: &str) -> IntentError {
    parse(json).expect_err("the intent should be refused")
}

fn with(key: &str, value: &str) -> String {
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v[key] = serde_json::from_str(value).unwrap();
    v.to_string()
}

#[test]
fn parses_the_adr_example() {
    let intent = parse(GOOD).unwrap();
    assert_eq!(intent.form, "column");
    assert_eq!(intent.claim.kind, ClaimKind::Change);
    assert_eq!(intent.claim.tone, Tone::Bad);
    assert_eq!(intent.highlight, vec!["W3"]);
    assert_eq!(intent.table.rows.len(), 3);
    let y = intent.column("y").unwrap();
    assert_eq!(intent.table.rows[2][y], Cell::Number(298.0));
    assert!(
        intent
            .require_category_values(&[intent.column("x").unwrap()])
            .is_ok()
    );
}

#[test]
fn unknown_keys_are_left_out_and_noted() {
    let i = parse(&with("colour", "\"red\"")).unwrap();
    assert_eq!(
        i.notes,
        ["Tiles left out the keys it does not take: colour."]
    );
    assert_eq!(parse(GOOD).unwrap().notes, Vec::<String>::new());
}

#[test]
fn unnest_lifts_only_a_lone_intent_object() {
    let flat: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    let mut v = serde_json::json!({ "intent": flat });
    assert!(super::unnest(&mut v));
    assert_eq!(v, flat);
    // Beside another key, or holding no object, intent stays as sent.
    for sent in [
        serde_json::json!({ "intent": flat, "v": 1 }),
        serde_json::json!({ "intent": "a chart" }),
        flat,
    ] {
        let mut v = sent.clone();
        assert!(!super::unnest(&mut v));
        assert_eq!(v, sent);
    }
    // parse_request does not lift: intent is a key it does not take.
    let e = err(&format!(r#"{{"intent":{GOOD}}}"#));
    assert_eq!(e.key, "arguments");
    assert!(
        e.problem
            .ends_with("and Tiles left out the keys it does not take: intent"),
        "{e}"
    );
}

/// The list Pi's extension walks too, so it asks before every fetch the
/// server makes from a call or card it lifts.
#[test]
fn the_pi_extensions_unnest_cases_lift_here() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/intent/unnest.json"
    );
    let list: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let cases = list["cases"].as_array().unwrap();
    assert!(cases.len() >= 10);
    for case in cases {
        let mut v = case["sent"].clone();
        let lifted = &case["lifted"];
        assert_eq!(super::unnest(&mut v), !lifted.is_null(), "{case}");
        let want = if lifted.is_null() {
            &case["sent"]
        } else {
            lifted
        };
        assert_eq!(&v, want, "{case}");
    }
}

#[test]
fn a_refusal_names_the_keys_tiles_left_out() {
    let e = err(&format!(r#"{{"chart":{GOOD}}}"#));
    assert_eq!(e.key, "arguments");
    assert!(
        e.problem.starts_with("not a valid chart: missing field")
            && e.problem
                .ends_with("and Tiles left out the keys it does not take: chart"),
        "{e}"
    );
    assert!(e.fix.contains("not nested under another key"), "{e}");
    let e = err(&with("colour", "\"red\"").replace("\"form\"", "\"chart_form\""));
    assert!(
        e.problem.contains("chart_form") && e.problem.contains("colour"),
        "{e}"
    );
}

#[test]
fn any_version_reads_as_1() {
    let i = parse(&with("v", "2")).unwrap();
    assert_eq!(i.notes, ["Tiles read v as 1."]);
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v.as_object_mut().unwrap().remove("v");
    assert_eq!(parse(&v.to_string()).unwrap().notes, Vec::<String>::new());
}

#[test]
fn a_missing_or_unknown_claim_takes_the_default() {
    let i = parse(&with("claim", r#"{"kind":"growth","tone":"Good"}"#)).unwrap();
    assert_eq!(
        (i.claim.kind, i.claim.tone),
        (ClaimKind::Compare, Tone::Good)
    );
    assert_eq!(
        i.notes,
        [
            "Tiles read claim.kind as compare.",
            "Tiles read claim.tone as good."
        ]
    );
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v.as_object_mut().unwrap().remove("claim");
    let i = parse(&v.to_string()).unwrap();
    assert_eq!(i.claim.tone, Tone::Neutral);
    assert_eq!(i.notes.len(), 2);
}

#[test]
fn a_field_naming_a_missing_column_lists_the_columns() {
    let e = err(&with("fields", r#"{"x":"week","y":"sales"}"#));
    assert_eq!(e.key, "fields.y");
    assert!(e.fix.contains("signups") && e.fix.contains("week"), "{e}");
}

#[test]
fn a_highlight_not_in_the_data_is_refused() {
    let intent = parse(&with("highlight", r#"["W9"]"#)).unwrap();
    let e = intent
        .require_category_values(&[intent.column("x").unwrap()])
        .unwrap_err();
    assert_eq!(e.key, "highlight[0]");
}

#[test]
fn numeric_highlights_match_whole_number_categories() {
    let json = r#"{"v":1,"form":"column","title":"2024 led","claim":{"kind":"rank","tone":"good"},
      "fields":{"x":"year","y":"n"},"highlight":[2024],
      "data":{"rows":[{"year":2023,"n":1},{"year":2024,"n":2}]}}"#;
    let intent = parse(json).unwrap();
    assert!(
        intent
            .require_category_values(&[intent.column("x").unwrap()])
            .is_ok()
    );
}

/// A closing total row whose x value is a year can be named by the number
/// itself, read as the label its cell gives; false says every row is a
/// step; anything else is refused.
#[test]
fn a_numeric_total_names_the_row_its_number_labels() {
    let year = |total: &str| {
        let json = format!(
            r#"{{"v":1,"form":"waterfall","title":"2024 closed higher","claim":{{"kind":"change","tone":"good"}},
              "fields":{{"x":"year","y":"n"}},"total":{total},
              "data":{{"rows":[{{"year":2023,"n":100}},{{"year":"Price","n":20}},{{"year":2024,"n":120}}]}}}}"#
        );
        parse(&json)
    };
    let row = |s: &str| Some(Total::Row(s.into()));
    let intent = year("2024").unwrap();
    let x = intent.column("x").unwrap();
    assert_eq!(intent.total, row("2024"));
    assert_eq!(intent.total, row(&intent.table.rows[2][x].label()));
    assert_eq!(year("2024.5").unwrap().total, row("2024.5"));
    assert_eq!(year("\" 2024 \"").unwrap().total, row("2024"));
    assert_eq!(year("false").unwrap().total, Some(Total::Steps));
    assert_eq!(year("null").unwrap().total, None);
    assert_eq!(year("true").unwrap_err().key, "total");
    assert_eq!(year("[2024]").unwrap_err().key, "total");
}

/// Pi's schema lets highlight be text, and its model sent
/// `"highlight":"[\"W3\"]"`: text holding a list. Tiles reads the list it
/// holds and says so, so the first call draws the card the model meant.
#[test]
fn a_highlight_text_holding_a_list_is_read_as_that_list() {
    let read = "Tiles read the highlight text as the list it holds.";
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v["highlight"] = r#"["W3"]"#.into();
    v["note"] = "Launch week".into();
    let i = parse(&v.to_string()).unwrap();
    assert_eq!(i.highlight, ["W3"]);
    assert_eq!(i.note.as_deref(), Some("Launch week"));
    assert_eq!(i.notes, [read]);
    assert!(i.require_category_values(&[i.column("x").unwrap()]).is_ok());
    for (sent, want) in [
        (r#" ["W1", "W3"] "#, vec!["W1", "W3"]),
        (r#"["W3", 2024, 2.5]"#, vec!["W3", "2024", "2.5"]),
        ("[2024]", vec!["2024"]),
        ("[]", vec![]),
    ] {
        let i = parse(&with("highlight", &serde_json::to_string(sent).unwrap())).unwrap();
        assert_eq!(i.highlight, want, "{sent}");
        assert_eq!(i.notes, [read], "{sent}");
    }
}

/// Text that is not a list of names or numbers is still one value, read
/// as a list of one, and a real list is read as sent with no note.
#[test]
fn other_lone_highlights_are_a_list_of_one() {
    let one = "Tiles read highlight as a list of one value.";
    for sent in [
        "W3",
        "[W3]",
        "[0, 10)",
        r#"[["W3"]]"#,
        r#"[{"week":"W3"}]"#,
        r#"["W3", null]"#,
        r#"["W3", true]"#,
        r#"{"week":"W3"}"#,
        r#""W3""#,
    ] {
        let i = parse(&with("highlight", &serde_json::to_string(sent).unwrap())).unwrap();
        assert_eq!(i.highlight, [sent.trim()], "{sent}");
        assert_eq!(i.notes, [one], "{sent}");
    }
    let i = parse(&with("highlight", "2024")).unwrap();
    assert_eq!(
        (i.highlight, i.notes),
        (vec!["2024".to_string()], vec![one.to_string()])
    );
    let i = parse(&with("highlight", "null")).unwrap();
    assert!(
        i.highlight.is_empty() && i.notes.is_empty(),
        "{:?}",
        i.notes
    );
    let i = parse(&with("highlight", r#"["[\"W3\"]"]"#)).unwrap();
    assert_eq!(i.highlight, [r#"["W3"]"#]);
    assert!(i.notes.is_empty(), "{:?}", i.notes);
}

/// Ticket counts by bins whose labels are themselves JSON list text, such as
/// closed intervals; the `tag` column is not on the card.
fn bins(highlight: &str) -> String {
    let row = |bin: &str, tickets: u32, tag: &str| serde_json::json!({ "bin": bin, "tickets": tickets, "tag": tag });
    serde_json::json!({
        "v": 1,
        "form": "column",
        "title": "Most tickets close in 10 to 20 minutes",
        "claim": { "kind": "rank", "tone": "neutral" },
        "fields": { "x": "bin", "y": "tickets" },
        "highlight": highlight,
        "note": "Busy",
        "data": { "rows": [
            row("[0, 10]", 10, "[1, 2]"),
            row("[10, 20]", 4, "-"),
            row("[]", 2, "-"),
            row(r#"["[0, 10]", ""]"#, 1, "-"),
            row(r#"["\u001b[31mW3"]"#, 3, "-"),
            row("1", 5, "-"),
            row("2", 6, "-")
        ] }
    })
    .to_string()
}

/// A lone highlight text that names a category on the card is that
/// category, read as any lone value is, even when it would also read as a
/// list: a closed bin `"[10, 20]"` is the bin, not the bars 10 and 20, and
/// the reading leaves no note about values it did not read.
#[test]
fn a_highlight_text_that_names_a_category_is_that_category() {
    let one = "Tiles read highlight as a list of one value.";
    for sent in [
        "[10, 20]",
        " [10, 20] ",
        "[]",
        r#"["[0, 10]", ""]"#,
        r#"["\u001b[31mW3"]"#,
    ] {
        let i = parse(&bins(sent)).unwrap_or_else(|e| panic!("{sent}: {e}"));
        assert_eq!(i.highlight, [sent.trim()], "{sent}");
        assert_eq!(i.notes, [one], "{sent}");
        assert_eq!(i.note.as_deref(), Some("Busy"), "{sent}");
    }
    // Rows fetched for a query name categories the same way, in the column
    // a field names with other capitals; a label too long to be a highlight
    // value is still not read as the list it holds, and one just long enough
    // is that category.
    let long = format!(r#"["W2", "{}"]"#, "a".repeat(super::MAX_TEXT_CHARS));
    let longest = format!(r#"["W2", "{}"]"#, "a".repeat(super::MAX_TEXT_CHARS - 10));
    assert_eq!(longest.chars().count(), super::MAX_TEXT_CHARS);
    let fold =
        r#"Tiles read fields.x "Orders.Created_At[Week]" as the column "orders.created_at[week]"."#;
    for (label, want, notes) in [
        ("[10, 20]", vec!["[10, 20]"], vec![one, fold]),
        (longest.as_str(), vec![longest.as_str()], vec![one, fold]),
        (
            long.as_str(),
            vec![],
            vec![
                one,
                "Tiles left out 1 highlight value that named nothing it can draw.",
                fold,
            ],
        ),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(OMNI).unwrap();
        v["highlight"] = label.into();
        v["fields"]["x"] = "Orders.Created_At[Week]".into();
        let table = omni_table(
            &serde_json::json!([
                { "orders.created_at[week]": label, "orders.count": 3 },
                { "orders.created_at[week]": "W2", "orders.count": 9 },
                { "orders.created_at[week]": "10", "orders.count": 4 }
            ])
            .to_string(),
        );
        let request = parse_request(&v.to_string()).unwrap();
        let i = request.with_table(&table).unwrap();
        assert_eq!(i.highlight, want, "{label}");
        assert_eq!(i.notes, notes, "{label}");
    }
}

/// A highlight a caller left out or changed after the call was read, such
/// as a drill's, stays as the caller left it once the rows are read.
#[test]
fn a_highlight_changed_after_reading_stays_as_changed() {
    for sent in ["[10, 20]", "[]"] {
        let mut r = parse_request(&bins(sent)).unwrap();
        r.clear_highlight();
        let i = r.into_intent().unwrap();
        assert!(i.highlight.is_empty() && i.note.is_none(), "{sent}: {i:?}");
    }
    let mut r = parse_request(&bins("[10, 20]")).unwrap();
    r.highlight.clear();
    assert_eq!(r.into_intent().unwrap().highlight, Vec::<String>::new());
    let mut r = parse_request(&bins("[10, 20]")).unwrap();
    r.highlight = vec!["[0, 10]".into()];
    assert_eq!(r.into_intent().unwrap().highlight, ["[0, 10]"]);
}

/// A value of a highlight text's list that Tiles refuses is refused with
/// the same words as before the rows were read, the keys left out named.
#[test]
fn a_refused_value_of_a_highlight_text_names_the_keys_left_out() {
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v["highlight"] = r#"["W3\u0000"]"#.into();
    v["colour"] = "red".into();
    let e = err(&v.to_string());
    assert_eq!(e.key, "highlight[0]");
    assert_eq!(
        e.problem,
        "contains the control character U+0000, and Tiles left out the keys it does not take: colour"
    );
}

/// A lone highlight text that names no category on the card, and holds a
/// list of names and numbers, is still read as that list: a label in a
/// column the card does not draw names nothing on it.
#[test]
fn a_highlight_text_that_names_no_category_is_read_as_its_list() {
    let read = "Tiles read the highlight text as the list it holds.";
    for (sent, want) in [
        (r#"["[0, 10]"]"#, vec!["[0, 10]"]),
        ("[1, 2]", vec!["1", "2"]),
    ] {
        let i = parse(&bins(sent)).unwrap();
        assert_eq!(i.highlight, want, "{sent}");
        assert_eq!(i.notes, [read], "{sent}");
        assert_eq!(i.note.as_deref(), Some("Busy"), "{sent}");
    }
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v["highlight"] = "[]".into();
    v["note"] = "Launch week".into();
    let i = parse(&v.to_string()).unwrap();
    assert!(i.highlight.is_empty() && i.note.is_none(), "{i:?}");
    assert_eq!(
        i.notes,
        [
            read,
            "Tiles left the note out, since no highlighted mark carries it."
        ]
    );
    // An item Tiles refuses in a list is refused in text holding one.
    let e = err(&with(
        "highlight",
        &serde_json::to_string(r#"["\u001b[31mW3"]"#).unwrap(),
    ));
    assert_eq!(e.key, "highlight[0]");
}

#[test]
fn control_characters_are_refused_everywhere() {
    for (key, value, what) in [
        ("title", "\"Sales \\u001b]52;c;aGk=\\u0007 up\"", "control"),
        ("subtitle", "\"a\\u202Eb\"", "invisible"),
        ("form", "\"col\\u0000umn\"", "control"),
    ] {
        let e = err(&with(key, value));
        assert_eq!(e.key, key, "{e}");
        assert!(e.problem.contains(&format!("{what} character")), "{e}");
    }
    let e = err(&with(
        "data",
        r#"{"rows":[{"week":"W1\u009b2J","signups":1}]}"#,
    ));
    assert_eq!(e.key, "data.rows[0].week");
}

#[test]
fn zero_width_and_format_characters_are_refused_as_invisible() {
    for hidden in ["\u{200B}", "\u{FEFF}", "\u{00AD}", "\u{2060}"] {
        let e = err(&GOOD.replace("Signups dipped", &format!("Signups{hidden} dipped")));
        assert_eq!(e.key, "title");
        assert!(
            e.problem.starts_with("contains the invisible character U+"),
            "{e}"
        );
    }
}

#[test]
fn invisible_tag_characters_are_refused_in_rows() {
    // U+E0049 U+E0047: tag letters that render as nothing but read as "IG".
    let e = err(&with(
        "data",
        r#"{"rows":[{"week":"Acme\uDB40\uDC49\uDB40\uDC47","signups":1}]}"#,
    ));
    assert_eq!(e.key, "data.rows[0].week");
}

#[test]
fn error_text_never_echoes_control_characters() {
    // serde quotes the unknown key in its message; the message is cleaned.
    let e = err("{\"v\":1,\"\\u001b[2J\":1}");
    let line = e.to_string();
    assert!(!line.chars().any(super::forbidden), "{line:?}");
}

#[test]
fn oversized_and_overlong_input_is_refused() {
    let big = format!("{{\"pad\":\"{}\"}}", "a".repeat(MAX_PAYLOAD_BYTES));
    assert!(err(&big).problem.contains("byte limit"));
    // A long title is cut at a word with an ellipsis, not refused.
    let long = format!(
        "\"Signups dipped in W3 {}\"",
        "after the checkout outage ".repeat(4)
    );
    let i = parse(&with("title", &long)).unwrap();
    assert!(i.title.chars().count() <= 90, "{}", i.title);
    assert!(i.title.ends_with(" the…"), "cut at a word: {}", i.title);
    assert_eq!(i.notes, ["Tiles cut title to 90 characters."]);
    let rows: Vec<String> = (0..=MAX_ROWS)
        .map(|i| format!("{{\"week\":\"W{i}\",\"signups\":{i}}}"))
        .collect();
    let e = err(&with("data", &format!("{{\"rows\":[{}]}}", rows.join(","))));
    assert_eq!(e.key, "data.rows");
}

#[test]
fn deep_nesting_is_refused_without_overflowing_the_stack() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let e = err(&format!(r#"{{"v":1,"form":{deep}}}"#));
    assert_eq!(e.key, "arguments");
}

#[test]
fn non_finite_and_nested_values_are_refused() {
    let huge = GOOD.replace("412", "1e400");
    let e = err(&huge);
    assert!(e.problem.contains("out of range"), "{e}");
    let e = err(&with("data", r#"{"rows":[{"week":"W1","signups":[1]}]}"#));
    assert_eq!(e.key, "data.rows[0].signups");
    let e = err(&with("data", r#"{"rows":[{"week":"W1","signups":true}]}"#));
    assert_eq!(e.key, "data.rows[0].signups");
}

// The security review's F8: two 1.7e308 stacks summed to infinity and drew
// no bar, and a 1.7e308 waterfall step printed 300 digits across the card.
#[test]
fn numbers_too_large_to_draw_are_refused_with_their_column() {
    let e = err(&GOOD.replace("431", "1.7e308"));
    assert_eq!(e.key, "data.rows[1].signups");
    assert!(e.problem.contains("larger than 1e15"), "{e}");
    assert!(
        parse(&GOOD.replace("431", "-1e15")).is_ok(),
        "the limit itself draws"
    );
    assert!(
        err(&GOOD.replace("431", "-1.000001e15"))
            .problem
            .contains("1e15")
    );
    let table = omni_table(r#"[{"orders.created_at[week]":"W1","orders.count":2e16}]"#);
    let e = parse_request(OMNI).unwrap().with_table(&table).unwrap_err();
    assert_eq!(e.key, "data.omni");
    assert!(e.problem.contains("orders.count"), "{e}");
}

/// Characters that have no shape of their own, and that a font without them
/// draws as an empty box: the Hangul fillers and the blank Braille cell.
const FILLERS: [char; 5] = ['\u{3164}', '\u{115F}', '\u{1160}', '\u{FFA0}', '\u{2800}'];

#[test]
fn a_title_of_fillers_is_no_title_and_takes_the_measures_name() {
    let all: String = FILLERS.iter().collect();
    for title in FILLERS.iter().map(char::to_string).chain([all]) {
        let i = parse(&with("title", &format!("\"{title}\""))).unwrap();
        assert_eq!(i.title, "signups", "{title:?}");
        assert_eq!(
            i.notes,
            ["The call had no title, so Tiles titled the card \"signups\"."]
        );
    }
    let i = parse(&with("title", "\"Sign\u{3164}ups \u{2800}rose\"")).unwrap();
    assert_eq!(i.title, "Sign ups rose");
    assert_eq!(
        i.notes,
        ["Tiles drew the blank characters in title as spaces, or left them out."]
    );
}

#[test]
fn a_text_of_fillers_is_none_wherever_a_call_can_leave_it_out() {
    let i = parse(&with("subtitle", "\"\u{3164}\"")).unwrap();
    assert_eq!((i.subtitle, i.notes), (None, Vec::new()));
    let i = parse(&with("note", "\"\u{2800}\"")).unwrap();
    assert_eq!((i.note, i.notes), (None, Vec::new()));
}

#[test]
fn empty_rows_are_refused_and_a_missing_title_is_the_measure() {
    assert_eq!(err(&with("data", r#"{"rows":[]}"#)).key, "data.rows");
    let i = parse(&with("title", "\"   \"")).unwrap();
    assert_eq!(i.title, "signups");
    assert_eq!(
        i.notes,
        ["The call had no title, so Tiles titled the card \"signups\"."]
    );
}

/// A missing title falls back to the measure's column name when an intent
/// would accept that name as text, an emoji sequence's joiner included.
#[test]
fn a_missing_title_is_a_measure_named_with_an_emoji_sequence() {
    let titled = |measure: &str| {
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        v["title"] = "".into();
        v["fields"]["y"] = measure.into();
        for row in v["data"]["rows"].as_array_mut().unwrap() {
            let n = row.as_object_mut().unwrap().remove("signups").unwrap();
            row[measure] = n;
        }
        parse(&v.to_string()).map(|i| i.title)
    };
    assert_eq!(
        titled("👩🏽\u{200D}💻 signups").unwrap(),
        "👩🏽\u{200D}💻 signups"
    );
    assert_eq!(titled("sign\u{200D}ups").unwrap_err().key, "fields.y");
}

#[test]
fn truncated_and_garbage_input_never_panics() {
    for cut in 0..GOOD.len() {
        if GOOD.is_char_boundary(cut) {
            let _ = parse(&GOOD[..cut]);
        }
    }
    for junk in [
        "",
        "null",
        "[]",
        "1",
        "\"x\"",
        "{}",
        "{\"v\":-1}",
        "\u{feff}{}",
    ] {
        assert!(parse(junk).is_err(), "{junk:?}");
    }
}

#[test]
fn missing_cells_become_null() {
    let intent = parse(&with(
        "data",
        r#"{"rows":[{"week":"W1","signups":1},{"week":"W2"}]}"#,
    ))
    .unwrap();
    assert_eq!(
        intent.table.rows[1][intent.column("y").unwrap()],
        Cell::Null
    );
}

#[test]
fn unit_and_note_are_optional_and_checked() {
    let plain = parse(GOOD).unwrap();
    assert_eq!((plain.unit, plain.note), (None, None));
    let i = parse(&with("unit", "\"percent\"")).unwrap();
    assert_eq!(i.unit, Some(Unit::Percent));
    let i = parse(&with("unit", "\"yen\"")).unwrap();
    assert_eq!(i.unit, None);
    let i = parse(&with("note", "\"  Checkout bug, 4 to 9 Nov \"")).unwrap();
    assert_eq!(i.note.as_deref(), Some("Checkout bug, 4 to 9 Nov"));
    let i = parse(&with("note", &format!("\"{}\"", "x".repeat(49)))).unwrap();
    assert_eq!(i.note.as_deref().map(|n| n.chars().count()), Some(48));
    let e = err(&with("note", "\"bell\\u0007\""));
    assert_eq!(
        e.key, "note",
        "control characters are still refused (ADR-009)"
    );
    let mut v: serde_json::Value = serde_json::from_str(&with("note", "\"Still 52 min\"")).unwrap();
    v.as_object_mut().unwrap().remove("highlight");
    let i = parse(&v.to_string()).unwrap();
    assert_eq!(i.note, None);
    assert_eq!(
        i.notes,
        ["Tiles left the note out, since no highlighted mark carries it."]
    );
}

/// A note sits beside a highlighted mark (ADR-012), so it follows the
/// highlight values Tiles keeps, not those sent: with every value left out
/// as blank, too long or not a name, the note goes too, and the intent
/// read back with what was kept reads the same.
#[test]
fn a_note_goes_with_highlight_values_that_are_all_left_out() {
    let no_mark = "Tiles left the note out, since no highlighted mark carries it.";
    let smallest = r#"{"v":1,"form":"column","title":"W1","claim":{"kind":"rank","tone":"good"},"fields":{"x":"week","y":"signups"},"highlight":"","note":"w","data":{"rows":[{"week":0,"signups":"W1"}]}}"#;
    let i = parse(smallest).unwrap();
    assert!(i.highlight.is_empty() && i.note.is_none(), "{i:?}");
    assert_eq!(
        i.notes,
        [
            "Tiles read highlight as a list of one value.",
            "Tiles left out 1 highlight value that named nothing it can draw.",
            no_mark,
        ]
    );
    let mut back: serde_json::Value = serde_json::from_str(smallest).unwrap();
    back["highlight"] = serde_json::json!(i.highlight);
    let again = parse(&back.to_string()).unwrap();
    assert_eq!((again.highlight, again.note), (i.highlight, i.note));

    let long = "x".repeat(crate::MAX_TEXT_CHARS + 1);
    for sent in [
        serde_json::json!(["  "]),
        serde_json::json!([long]),
        serde_json::json!([true, {}, null]),
        serde_json::json!(["", long, false]),
    ] {
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        v["highlight"] = sent.clone();
        v["note"] = "Launch week".into();
        let i = parse(&v.to_string()).unwrap();
        assert!(i.highlight.is_empty() && i.note.is_none(), "{sent}: {i:?}");
        assert_eq!(i.notes.last().map(String::as_str), Some(no_mark), "{sent}");
    }
    // One value kept still carries the note.
    let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    v["highlight"] = serde_json::json!(["", "W3"]);
    v["note"] = "Launch week".into();
    let i = parse(&v.to_string()).unwrap();
    assert_eq!(i.highlight, ["W3"]);
    assert_eq!(i.note.as_deref(), Some("Launch week"));
}

#[test]
fn axis_is_optional_trimmed_cut_and_checked() {
    assert_eq!(parse(GOOD).unwrap().axis, None);
    let i = parse(&with("axis", "\"  € thousand \"")).unwrap();
    assert_eq!(i.axis.as_deref(), Some("€ thousand"));
    let i = parse(&with("axis", "\"   \"")).unwrap();
    assert_eq!(i.axis, None, "a blank axis title is none");
    let i = parse(&with("axis", &format!("\"{}\"", "x".repeat(41)))).unwrap();
    assert_eq!(
        i.axis.as_deref().map(|a| a.chars().count()),
        Some(crate::MAX_AXIS_CHARS)
    );
    assert!(
        i.notes
            .contains(&"Tiles cut axis to 40 characters.".to_string())
    );
    let e = err(&with("axis", "\"Min\\u001b[2Jutes\""));
    assert_eq!(e.key, "axis", "control characters are refused (ADR-009)");
    let e = err(&with("axis", "7"));
    assert_eq!(e.key, crate::ARGUMENTS, "an axis title is text");
}

#[test]
fn today_is_an_optional_number_or_text_and_anything_else_is_refused_in_one_line() {
    assert_eq!(parse(GOOD).unwrap().today, None);
    let today = |v: &str| parse(&with("today", v)).unwrap().today;
    assert_eq!(today("298.5"), Some(Cell::Number(298.5)));
    assert_eq!(
        today("\" 298 \""),
        Some(Cell::Number(298.0)),
        "text that spells a number is that number, as in a cell"
    );
    assert_eq!(
        today("\" 2026-12-25 \""),
        Some(Cell::Text("2026-12-25".into())),
        "a date is kept for the engine to read on the timeline's scale"
    );
    for blank in ["null", "\"  \""] {
        assert_eq!(today(blank), None, "{blank}");
    }
    for bad in ["true", "[3]", "1e16", "\"1e16\""] {
        let e = err(&with("today", bad));
        assert_eq!(
            e.to_string(),
            "today: is neither a number a card can draw nor a date; send today as a number or \
             an ISO date such as 2026-12-22, as start and end are sent, or drop today",
            "{bad}"
        );
    }
    let e = err(&with("today", "\"Dec\\u001b[2J 25\""));
    assert_eq!(e.key, "today", "control characters are refused (ADR-009)");
}

const OMNI: &str = r#"{
  "v": 1,
  "form": "column",
  "title": "Orders peaked in W2",
  "claim": { "kind": "rank", "tone": "good" },
  "fields": { "x": "orders.created_at[week]", "y": "orders.count" },
  "highlight": ["W2"],
  "data": { "omni": { "topic": "orders", "fields": ["orders.created_at[WEEK]", "orders.count"] } }
}"#;

fn omni_table(rows: &str) -> crate::source::Table {
    let rows: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_str(rows).unwrap();
    let columns = [
        "orders.created_at[week]".to_string(),
        "orders.count".to_string(),
    ];
    crate::source::Table::from_json_rows(rows, Some(&columns), "omni.query").unwrap()
}

#[test]
fn an_omni_intent_needs_its_rows_fetched() {
    let request = parse_request(OMNI).unwrap();
    let omni = request.omni().unwrap();
    assert_eq!(omni.topic, "orders");
    assert_eq!(omni.fields[0], "orders.created_at[week]");
    assert_eq!(err(OMNI).key, "data.omni");
}

#[test]
fn fetched_omni_rows_complete_the_intent() {
    let table = omni_table(
        r#"[{"orders.created_at[week]":"W1","orders.count":3},
            {"orders.created_at[week]":"W2","orders.count":9}]"#,
    );
    let intent = parse_request(OMNI).unwrap().with_table(&table).unwrap();
    assert_eq!(intent.table.rows.len(), 2);
    let y = intent.column("y").unwrap();
    assert_eq!(intent.table.rows[1][y], Cell::Number(9.0));
    assert_eq!(intent.highlight, vec!["W2"]);
}

// A zero width non-joiner spells many Persian and Indic words, and a zero
// width joiner builds emoji such as 👩‍💻; refusing every format character
// refused whole Omni charts over one such cell.
#[test]
fn fetched_text_loses_invisible_characters_and_keeps_emoji_whole() {
    let table = omni_table(
        r#"[{"orders.created_at[week]":"\u0645\u06cc\u200c\u062e\u0648\u0627\u0647\u0645","orders.count":3},
            {"orders.created_at[week]":"\ud83d\udc69\u200d\ud83d\udcbb W2\u00ad\udb40\udc49","orders.count":9}]"#,
    );
    let intent = parse_request(OMNI).unwrap().with_table(&table).unwrap();
    let x = intent.column("x").unwrap();
    assert_eq!(
        intent.table.rows[0][x],
        Cell::Text("\u{645}\u{6cc}\u{62e}\u{648}\u{627}\u{647}\u{645}".into())
    );
    assert_eq!(
        intent.table.rows[1][x],
        Cell::Text("👩\u{200D}💻 W2".into())
    );
    let rows: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_str(r#"[{"orders.created_at[week]":"W\u2028","orders.count":1}]"#)
            .unwrap();
    let columns = [
        "orders.created_at[week]".to_string(),
        "orders.count".to_string(),
    ];
    let e = crate::source::Table::from_json_rows(rows, Some(&columns), "omni.query").unwrap_err();
    assert!(
        e.problem().contains("an invisible character at position 1"),
        "{e}"
    );
}

#[test]
fn fetched_rows_missing_a_charted_field_or_empty_are_refused() {
    let mut v: serde_json::Value = serde_json::from_str(OMNI).unwrap();
    v["fields"]["y"] = serde_json::json!("orders.total");
    let request = parse_request(&v.to_string()).unwrap();
    let table = omni_table(r#"[{"orders.created_at[week]":"W1","orders.count":3}]"#);
    assert_eq!(request.with_table(&table).unwrap_err().key, "fields.y");
    let empty = omni_table("[]");
    let e = parse_request(OMNI).unwrap().with_table(&empty).unwrap_err();
    assert_eq!(e.key, "data.omni");
}

#[test]
fn a_bad_omni_source_is_refused_before_any_query() {
    let mut v: serde_json::Value = serde_json::from_str(OMNI).unwrap();
    v["data"]["omni"]["topic"] = serde_json::json!("../admin");
    assert_eq!(
        parse_request(&v.to_string()).unwrap_err().key,
        "data.omni.topic"
    );
    v["data"] = serde_json::json!({ "rows": [], "omni": { "topic": "orders", "fields": ["a.b"] } });
    assert_eq!(parse_request(&v.to_string()).unwrap_err().key, "arguments");
}

#[test]
fn line_and_paragraph_separators_are_refused() {
    for sep in ["\u{2028}", "\u{2029}"] {
        let e = err(&with(
            "title",
            &serde_json::to_string(&format!("a{sep}b")).unwrap(),
        ));
        assert_eq!(e.key, "title");
        assert!(e.problem.contains("invisible character"), "{}", e.problem);
    }
}

#[test]
fn rows_scaled_down_from_the_title_are_refused() {
    let card = |title: &str, unit: &str, rows: &[f64]| {
        let rows: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, v)| format!(r#"{{"month":"M{i}","revenue":{v}}}"#))
            .collect();
        format!(
            r#"{{"v":1,"form":"big-number","title":"{title}","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"month","y":"revenue"}}{unit},
            "data":{{"rows":[{}]}}}}"#,
            rows.join(",")
        )
    };
    let usd = r#","unit":"usd""#;
    let e = err(&card("Monthly revenue rose to $128K", usd, &[120.0, 128.0]));
    assert_eq!(
        e.to_string(),
        "data.rows: values look pre-scaled: the title says 128K but the rows hold it without its step; \
         give full values (128000, not 128 for $128K); Tiles abbreviates them"
    );
    assert!(
        err(&card("Users reached 84K", "", &[79.0, 84.0]))
            .problem
            .contains("84K")
    );
    assert!(
        err(&card("ARR hit €4.8M", usd, &[4.5, 4.8]))
            .problem
            .contains("4.8M")
    );
    // Full values, plain numbers and figures that are not the headline pass.
    let ok = |title: &str, unit: &str, rows: &[f64]| parse(&card(title, unit, rows)).is_ok();
    assert!(ok(
        "Monthly revenue rose to $128K",
        usd,
        &[120_000.0, 128_000.0]
    ));
    assert!(ok("Monthly revenue rose to $128,000", usd, &[120.0, 128.0]));
    assert!(ok("Revenue rose for 3 months", usd, &[120.0, 128.0]));
    assert!(ok("1M users, churn at 0.4", "", &[0.5, 0.4]));
    assert!(ok("Q4K review: revenue at 128", usd, &[120.0, 128.0]));
    assert!(ok(
        "NPS among 50K customers held at 48",
        "",
        &[40.0, 62.0, 55.0, 48.0]
    ));
    assert!(ok(
        "Average order $52 across 50K orders",
        usd,
        &[49.0, 51.0, 52.0]
    ));
    assert!(ok(
        "Churn among 1M users held at 1%",
        r#","unit":"percent""#,
        &[1.2, 0.9, 1.0]
    ));
    assert!(ok(
        "Signups, trailing 12M",
        "",
        &[11_400.0, 11_900.0, 12_000.0]
    ));
}

#[test]
fn a_count_given_the_percent_unit_draws_as_a_count() {
    let card = |unit: &str, oct: f64| {
        format!(
            r#"{{"v":1,"form":"big-number","title":"Monthly active users","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"month","y":"users"}},"unit":"{unit}",
            "data":{{"rows":[{{"month":"Sep","users":47800}},{{"month":"Oct","users":{oct}}}]}}}}"#
        )
    };
    let i = parse(&card("percent", 48_600.0)).unwrap();
    assert_eq!(i.unit, None);
    assert_eq!(
        i.notes,
        ["The measure reaches 1,000 or more, so Tiles drew it as a count, not a percentage."]
    );
    assert!(
        !i.notes[0].contains("48"),
        "no row value in the note (ADR-013)"
    );
    assert!(parse(&card("usd", 48_600.0)).is_ok());
    // Shares and growth rates in points pass, up to 999%.
    let share = r#"{"v":1,"form":"big-number","title":"Share","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":"s"},"unit":"percent","data":{"rows":[{"m":"Sep","s":31},{"m":"Oct","s":999}]}}"#;
    assert!(parse(share).is_ok());
}

#[test]
fn a_percent_measure_given_as_fractions_is_refused() {
    let card = |title: &str, y: &str, rows: &[f64]| {
        let rows: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, v)| format!(r#"{{"week":"W{i}","{y}":{v}}}"#))
            .collect();
        format!(
            r#"{{"v":1,"form":"line","title":"{title}","claim":{{"kind":"trend","tone":"bad"}},
            "fields":{{"x":"week","y":"{y}"}},"unit":"percent","data":{{"rows":[{}]}}}}"#,
            rows.join(",")
        )
    };
    let e = err(&card(
        "Checkout conversion fell to 3.2%",
        "conversion",
        &[0.038, 0.035, 0.032],
    ));
    assert_eq!(
        e.to_string(),
        "data.rows: every \"conversion\" value lies between -1 and 1, so the rows look like \
         fractions of 1 where the percent unit takes points; resend the values in points \
         (4.1, not 0.041); if they are points under 1, say so in the title (0.4%, or 0.5 points)"
    );
    for v in ["0.038", "0.035", "0.032"] {
        assert!(!e.to_string().contains(v), "no row value (ADR-013)");
    }
    // A rate or share named without a figure reads as percent too.
    assert_eq!(
        err(&card(
            "Conversion by week",
            "conversion_rate",
            &[0.38, 0.41]
        ))
        .key,
        "data.rows"
    );
    assert_eq!(
        err(&card("Share of mobile orders", "mobile", &[0.6, 0.62])).key,
        "data.rows"
    );
    // Points, small percents the title writes, and measures that do not
    // read as percent pass as given.
    let ok = |title: &str, y: &str, rows: &[f64]| {
        let i = parse(&card(title, y, rows)).unwrap();
        assert_eq!(i.unit, Some(Unit::Percent), "{title}");
        let c = i.column("y").unwrap();
        let got: Vec<f64> = i
            .table
            .rows
            .iter()
            .filter_map(|r| r[c].plain_number())
            .collect();
        assert_eq!(got, rows, "Tiles never multiplies");
    };
    ok(
        "Refund rate held under 0.5%",
        "refund_rate",
        &[0.3, 0.4, 0.45],
    );
    ok("Error rate stayed at 1%", "errors", &[0.8, 0.9, 1.0]);
    ok(
        "Conversion rate climbed to 41%",
        "conversion_rate",
        &[0.0, 38.0, 41.0],
    );
    ok(
        "Completion share reached 100%",
        "share",
        &[0.0, 64.0, 100.0],
    );
    ok(
        "Conversion fell 0.5 points in W3",
        "change",
        &[0.2, -0.1, -0.5],
    );
    ok(
        "Conversion rate fell 0.4pp in W3",
        "conversion_rate",
        &[-0.4, -0.1, 0.0],
    );
    ok("Churn rate fell 30bps", "churn_rate", &[0.5, 0.2]);
    ok("Share rose 2pts by week", "share", &[0.1, 0.3]);
    ok("Conversion change by week", "change_pp", &[0.3, -0.5]);
    ok("Uptime held", "uptime", &[0.2, 0.3]);
    ok("Conversion rate by week", "conversion_rate", &[0.0, 0.0]);
}

#[test]
fn a_dumbbell_given_percent_fractions_is_refused() {
    let card = |title: &str, rows: &[(f64, f64)]| {
        let rows: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, (lo, hi))| format!(r#"{{"region":"R{i}","before":{lo},"after":{hi}}}"#))
            .collect();
        format!(
            r#"{{"v":1,"form":"dumbbell","title":"{title}","claim":{{"kind":"change","tone":"good"}},
            "fields":{{"x":"region","lo":"before","hi":"after"}},"unit":"percent","data":{{"rows":[{}]}}}}"#,
            rows.join(",")
        )
    };
    let e = err(&card(
        "Conversion rate rose from 3.1% to 3.9% by region",
        &[(0.031, 0.039), (0.028, 0.035)],
    ));
    assert_eq!(e.key, "data.rows");
    assert!(
        e.to_string()
            .starts_with("data.rows: every \"before\" and \"after\" value lies between")
    );
    for v in ["0.031", "0.039", "0.028", "0.035"] {
        assert!(!e.to_string().contains(v), "no row value (ADR-013)");
    }
    // Each measure is checked on its own: points in one leave the other refused.
    let e = err(&card(
        "Conversion rate rose from 3.1% to 3.9% by region",
        &[(0.031, 3.9), (0.028, 3.5)],
    ));
    assert!(
        e.to_string()
            .starts_with("data.rows: every \"before\" value lies between")
    );
    let i = parse(&card(
        "Conversion rate rose from 3.1% to 3.9% by region",
        &[(3.1, 3.9), (2.8, 3.5)],
    ))
    .unwrap();
    assert_eq!(i.unit, Some(Unit::Percent));
    assert!(
        parse(&card(
            "Conversion rose 0.5 points by region",
            &[(0.2, 0.7), (0.1, 0.6)]
        ))
        .is_ok()
    );
}

#[test]
fn times_and_sizes_are_units_read_from_their_words() {
    let card = |unit: &str| {
        format!(
            r#"{{"v":1,"form":"bar","title":"Checkout is the slowest step","claim":{{"kind":"rank","tone":"bad"}},
            "fields":{{"x":"step","y":"p95"}},"unit":"{unit}",
            "data":{{"rows":[{{"step":"cart","p95":120}},{{"step":"checkout","p95":480}}]}}}}"#
        )
    };
    for (sent, unit) in [("ms", Unit::Ms), ("s", Unit::S), ("bytes", Unit::Bytes)] {
        let i = parse(&card(sent)).unwrap();
        assert_eq!((i.unit, i.notes.len()), (Some(unit), 0), "{sent}");
    }
    for (sent, unit) in [
        ("milliseconds", Unit::Ms),
        ("MS", Unit::Ms),
        ("msec", Unit::Ms),
        ("sec", Unit::S),
        ("Seconds", Unit::S),
        ("byte", Unit::Bytes),
    ] {
        let i = parse(&card(sent)).unwrap();
        assert_eq!(i.unit, Some(unit), "{sent}");
        assert_eq!(
            i.notes,
            [format!("Tiles read unit \"{sent}\" as {}.", unit.name())]
        );
    }
    // A size already on a step is no unit Tiles writes: reading MB as bytes
    // would draw 1.8 MB as 1.8 B. Nor is B, which may mean billions.
    for sent in ["MB", "KB", "min", "B", "b"] {
        let i = parse(&card(sent)).unwrap();
        assert_eq!(i.unit, None, "{sent}");
        assert_eq!(
            i.notes,
            [format!(
                "Tiles drew the values without a unit, since \"{sent}\" is not one it writes \
                 (percent, eur, usd, gbp, ms, s, bytes)."
            )]
        );
    }
}

#[test]
fn a_log_scale_is_read_from_its_words() {
    let card = |scale: &str| {
        format!(
            r#"{{"v":1,"form":"line","title":"Loss fell a hundredfold","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"epoch","y":"loss"}},"scale":{scale},
            "data":{{"rows":[{{"epoch":1,"loss":2.3}},{{"epoch":2,"loss":0.02}}]}}}}"#
        )
    };
    let i = parse(&card("\"log\"")).unwrap();
    assert_eq!((i.scale, i.notes.len()), (Some(Scale::Log), 0));
    assert_eq!(parse(&card("null")).unwrap().scale, None);
    let i = parse(&card("\"Logarithmic\"")).unwrap();
    assert_eq!(i.scale, Some(Scale::Log));
    assert_eq!(i.notes, ["Tiles read scale \"Logarithmic\" as log."]);
    let i = parse(&card("\"linear\"")).unwrap();
    assert_eq!(i.scale, None);
    assert_eq!(i.notes, ["Tiles read scale \"linear\" as an even scale."]);
    let i = parse(&card("\"sqrt\"")).unwrap();
    assert_eq!(i.scale, None);
    assert_eq!(
        i.notes,
        ["Tiles drew an even scale, since \"sqrt\" is not one it draws (log)."]
    );
    let i = parse(&card("10")).unwrap();
    assert_eq!(i.scale, None);
    assert_eq!(
        i.notes,
        ["Tiles drew an even scale, since scale was not text."]
    );
}

#[test]
fn an_empty_unit_means_none() {
    let card = |unit: &str| {
        format!(
            r#"{{"v":1,"form":"big-number","title":"Monthly active users","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"month","y":"users"}},"unit":{unit},
            "data":{{"rows":[{{"month":"Sep","users":47800}},{{"month":"Oct","users":48600}}]}}}}"#
        )
    };
    let i = parse(&card("\"\"")).unwrap();
    assert_eq!(i.unit, None);
    assert_eq!(i.notes, ["Tiles read unit \"\" as no unit."]);
    assert_eq!(parse(&card("null")).unwrap().unit, None);
    assert_eq!(
        parse(&card("\"usd\"")).unwrap().unit,
        Some(crate::Unit::Usd)
    );
    let i = parse(&card("\"users\"")).unwrap();
    assert_eq!(i.unit, None);
    assert!(i.notes[0].contains("\"users\" is not one it writes"));
    let i = parse(&card("\"$\"")).unwrap();
    assert_eq!(i.unit, Some(crate::Unit::Usd));
    assert_eq!(i.notes, ["Tiles read unit \"$\" as usd."]);
    assert_eq!(parse(&card("\"usd\"")).unwrap().notes, Vec::<String>::new());
    assert_eq!(
        parse(&card("\"count\"")).unwrap().notes,
        ["Tiles read unit \"count\" as no unit."]
    );
    assert_eq!(
        parse(&card("\"%\"")).unwrap().unit,
        None,
        "users reach 1,000"
    );
}

#[test]
fn a_line_unit_is_read_as_the_unit_is_and_checked_on_the_line() {
    let card = |line_unit: &str, rates: [&str; 2]| {
        format!(
            r#"{{"v":1,"form":"bar-line","title":"Trials rose","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"month","y":"trials","line":"trial rate"}},"line_unit":{line_unit},
            "data":{{"rows":[{{"month":"Sep","trials":310,"trial rate":{}}},{{"month":"Oct","trials":340,"trial rate":{}}}]}}}}"#,
            rates[0], rates[1]
        )
    };
    let i = parse(&card("\"percent\"", ["7.6", "8.1"])).unwrap();
    assert_eq!((i.unit, i.line_unit), (None, Some(Unit::Percent)));
    assert!(i.notes.is_empty(), "{:?}", i.notes);
    let i = parse(&card("\"%\"", ["7.6", "8.1"])).unwrap();
    assert_eq!(i.line_unit, Some(Unit::Percent));
    assert_eq!(i.notes, ["Tiles read line_unit \"%\" as percent."]);
    let i = parse(&card("\"\"", ["7.6", "8.1"])).unwrap();
    assert_eq!(i.line_unit, None);
    assert_eq!(i.notes, ["Tiles read line_unit \"\" as no unit."]);
    let i = parse(&card("\"per mille\"", ["7.6", "8.1"])).unwrap();
    assert_eq!(i.line_unit, None);
    assert!(
        i.notes[0].starts_with("Tiles drew the line's values without a unit"),
        "{:?}",
        i.notes
    );
    // A rate given as fractions of 1 under the percent sign is refused as
    // the unit's own measure is (ADR-048), naming the line's column.
    let e = parse(&card("\"percent\"", ["0.076", "0.081"])).unwrap_err();
    assert_eq!(e.key, "data.rows");
    assert!(
        e.problem
            .starts_with("every \"trial rate\" value lies between -1 and 1"),
        "{e}"
    );
    // When the bars' rate and the line's rate are both fractions of 1, the
    // one refusal names both columns, so the model resends them together.
    let both = r#"{"v":1,"form":"bar-line","title":"Trial rate rose","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"month","y":"signup rate","line":"trial rate"},"unit":"percent","line_unit":"percent",
        "data":{"rows":[{"month":"Sep","signup rate":0.31,"trial rate":0.076},{"month":"Oct","signup rate":0.34,"trial rate":0.081}]}}"#;
    let e = parse(both).unwrap_err();
    assert_eq!(e.key, "data.rows");
    assert!(
        e.problem
            .starts_with("every \"signup rate\" and \"trial rate\" value lies between -1 and 1"),
        "{e}"
    );
    // A line that reaches 1,000 is a count, not a percentage.
    let i = parse(&card("\"percent\"", ["1200", "1310"])).unwrap();
    assert_eq!(i.line_unit, None);
    assert_eq!(
        i.notes,
        [
            "The line's measure reaches 1,000 or more, so Tiles drew it as a count, not a percentage."
        ]
    );
}

const WAREHOUSE: &str = r#"{
  "v": 1,
  "form": "column",
  "title": "Paid volume rose in October",
  "claim": { "kind": "change", "tone": "good" },
  "fields": { "x": "month", "y": "amount" },
  "data": { "warehouse": {
    "sql": "WITH p AS (SELECT organization_id, DATE_TRUNC(DATE(created_at), MONTH) AS month, amount_eur FROM {{ ref('fct_payments') }}),\n o AS (SELECT * FROM {{- ref(\"acme\", \"stg_organizations\", v=2) -}})\nSELECT month, SUM(amount_eur) AS amount FROM p JOIN o USING (organization_id) JOIN `acme-prod.dbt_staging.stg_support_tickets` USING (organization_id) GROUP BY 1",
    "target": "dev",
    "limit": 500
  } }
}"#;

/// The warehouse intent with its source's key set to `value`.
fn warehouse_with(key: &str, value: serde_json::Value) -> String {
    let mut v: serde_json::Value = serde_json::from_str(WAREHOUSE).unwrap();
    v["data"]["warehouse"][key] = value;
    v.to_string()
}

fn warehouse_err(key: &str, value: serde_json::Value) -> IntentError {
    parse_request(&warehouse_with(key, value)).expect_err("the source should be refused")
}

#[test]
fn a_warehouse_query_reads_its_model_references() {
    let request = parse_request(WAREHOUSE).unwrap();
    let source = request.warehouse().unwrap();
    assert_eq!(source.target.as_deref(), Some("dev"));
    assert_eq!(source.effective_limit(), 500);
    let references = source.references().unwrap();
    let names: Vec<String> = references
        .iter()
        .map(crate::source::ModelReference::model_name)
        .collect();
    assert_eq!(names, ["fct_payments", "model.acme.stg_organizations.v2"]);
    assert_eq!(
        &source.sql[references[0].span.clone()],
        "{{ ref('fct_payments') }}"
    );
    let rendered = source
        .render(|r| {
            Ok::<_, crate::source::DataError>(format!(
                "`acme-dev.personal_ada_lovelace.{}`",
                r.name
            ))
        })
        .unwrap();
    assert!(rendered.contains("FROM `acme-dev.personal_ada_lovelace.fct_payments`),"));
    assert!(rendered.contains("FROM `acme-dev.personal_ada_lovelace.stg_organizations`)"));
    assert!(!rendered.contains("{{"));
    assert_eq!(err(WAREHOUSE).key, "data.warehouse");
    assert!(request.omni().is_none());
}

#[test]
fn a_query_without_models_takes_no_target_and_the_default_limit() {
    let mut v: serde_json::Value = serde_json::from_str(WAREHOUSE).unwrap();
    v["data"] = serde_json::json!({ "warehouse": {
        "sql": "SELECT month, amount FROM `acme-prod.dbt_marts.fct_monthly`"
    }});
    let request = parse_request(&v.to_string()).unwrap();
    let source = request.warehouse().unwrap();
    assert_eq!(source.effective_limit(), 5_000);
    assert_eq!(source.references().unwrap().len(), 0);
    v["data"]["warehouse"]["target"] = serde_json::json!("prod");
    let e = parse_request(&v.to_string()).unwrap_err();
    assert_eq!(e.key, "data.warehouse.target");
    assert!(e.problem.contains("no {{ ref('model') }}"), "{e}");
}

#[test]
fn a_query_reading_models_needs_a_known_target() {
    let mut v: serde_json::Value = serde_json::from_str(WAREHOUSE).unwrap();
    v["data"]["warehouse"]
        .as_object_mut()
        .unwrap()
        .remove("target");
    let e = parse_request(&v.to_string()).unwrap_err();
    assert_eq!(e.key, "data.warehouse.target");
    assert!(e.fix.contains("ask them"), "{e}");
    for target in ["mr:4521", "mr:4521:full", "prod", "mr:999999999"] {
        assert!(
            parse_request(&warehouse_with("target", serde_json::json!(target))).is_ok(),
            "{target}"
        );
    }
    for target in [
        "Prod",
        "staging",
        "mr:",
        "mr:0",
        "mr:-1",
        "mr:1000000000",
        "mr:12:partial",
        "mr:12:full:full",
        "mr:\u{1b}[2J",
    ] {
        let e = warehouse_err("target", serde_json::json!(target));
        assert_eq!(e.key, "data.warehouse.target", "{target}");
        assert!(!e.to_string().contains('\u{1b}'));
    }
}

#[test]
fn every_dbt_spelling_of_a_reference_is_read() {
    for (sql, name) in [
        ("SELECT * FROM {{ref('fct_x')}}", "fct_x"),
        ("SELECT * FROM {{   ref( \"fct_x\" )   }}", "fct_x"),
        ("SELECT * FROM {{- ref('fct_x') -}}", "fct_x"),
        ("SELECT * FROM {{ ref('fct_x', v=2) }}", "fct_x.v2"),
        ("SELECT * FROM {{ ref('fct_x', version='3') }}", "fct_x.v3"),
        ("SELECT * FROM {{ ref('pkg', 'fct-x') }}", "model.pkg.fct-x"),
        (
            "SELECT * FROM {{ ref('pkg', 'fct_x', v=1,) }}",
            "model.pkg.fct_x.v1",
        ),
        // dbt renders a placeholder in a comment too.
        ("SELECT 1 -- {{ ref('fct_x') }}", "fct_x"),
    ] {
        let source = crate::source::WarehouseSource {
            sql: sql.into(),
            target: Some("prod".into()),
            limit: None,
        };
        assert_eq!(source.validate(), Ok(()), "{sql}");
        let references = source.references().unwrap();
        assert_eq!(references.len(), 1, "{sql}");
        assert_eq!(references[0].model_name(), name, "{sql}");
    }
}

#[test]
fn a_placeholder_tiles_cannot_read_is_refused_without_quoting_it() {
    for (sql, problem) in [
        (
            "SELECT 1 FROM {{ ref('a') }} JOIN {{ source('crm', 'users') }}",
            "source(...)",
        ),
        (
            "SELECT {{ config(materialized='table') }} 1",
            "not a {{ ref('model') }}",
        ),
        ("SELECT {{ var('x') }}", "not a {{ ref('model') }}"),
        ("SELECT * FROM {{ ref('a')", "without closing it"),
        ("SELECT * FROM {{ ref() }}", "one or two quoted names"),
        (
            "SELECT * FROM {{ ref('a', 'b', 'c') }}",
            "one or two quoted names",
        ),
        ("SELECT * FROM {{ ref('a b') }}", "letters, digits, _ and -"),
        (
            "SELECT * FROM {{ ref('a;DROP') }}",
            "letters, digits, _ and -",
        ),
        ("SELECT * FROM {{ ref('a\\'b') }}", "backslash"),
        ("SELECT * FROM {{ ref('a) }}", "never closes"),
        ("SELECT * FROM {{ ref('a' 'b') }}", "separated by commas"),
        ("SELECT * FROM {{ ref('a', v=2, v=3) }}", "two versions"),
        (
            "SELECT * FROM {{ ref('a', v=2, 'b') }}",
            "after its version",
        ),
        ("SELECT * FROM {{ ref('a', alias='b') }}", "v= or version="),
        ("SELECT * FROM {{ ref('a', v='2.1') }}", "version is not"),
        ("SELECT * FROM {{ ref('pkg-x', 'a') }}", "package is not"),
        ("SELECT * FROM {{ ref('a') | upper }}", "text after"),
    ] {
        let e = crate::source::WarehouseSource {
            sql: sql.into(),
            target: Some("dev".into()),
            limit: None,
        }
        .validate()
        .expect_err(sql);
        assert_eq!(e.key(), "data.warehouse.sql", "{sql}");
        assert!(e.problem().contains(problem), "{sql}: {e}");
        assert!(
            e.problem().contains("at character 14") || !sql.starts_with("SELECT * FROM {{"),
            "{e}"
        );
        assert!(!e.to_string().contains('\u{1b}'));
        assert!(!e.to_string().contains("users'"), "{e}");
    }
    let many = format!("SELECT * FROM {}", "{{ ref('a') }} ".repeat(65));
    let e = crate::source::WarehouseSource {
        sql: many,
        target: Some("dev".into()),
        limit: None,
    }
    .validate()
    .expect_err("too many");
    assert!(e.problem().contains("more than 64"), "{e}");
}

#[test]
fn warehouse_sql_must_be_plain_text_of_bounded_size() {
    for sql in [
        String::new(),
        "  \n\t ".into(),
        "SELECT 1 /* \u{202e} */".into(),
        "SELECT '\u{2066}' AS x".into(),
        "SELECT 1\u{1b}[2J".into(),
        "SELECT 1\u{0}".into(),
        format!("SELECT '{}'", "x".repeat(crate::source::MAX_SQL_BYTES)),
    ] {
        let e = warehouse_err("sql", serde_json::json!(sql));
        assert_eq!(e.key, "data.warehouse.sql");
        assert!(!e.to_string().contains('\u{1b}'));
    }
    assert!(
        parse_request(&warehouse_with(
            "sql",
            serde_json::json!("SELECT\r\n\t1 AS n -- é 日本語 👩‍💻")
        ))
        .is_err(),
        "a target with no model is refused"
    );
    let e = warehouse_err("limit", serde_json::json!(0));
    assert_eq!(e.key, "data.warehouse.limit");
    let typo = warehouse_err("dry_run", serde_json::json!(true));
    assert_eq!(typo.key, "arguments");
}

fn warehouse_table(rows: &str) -> crate::source::Table {
    let rows: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_str(rows).unwrap();
    let columns = ["month".to_string(), "amount".to_string()];
    crate::source::Table::from_json_rows(rows, Some(&columns), "data.warehouse").unwrap()
}

#[test]
fn fetched_warehouse_rows_complete_the_intent_or_name_the_query() {
    let table = warehouse_table(
        r#"[{"month":"2026-09-01","amount":41200.5},{"month":"2026-10-01","amount":48210}]"#,
    );
    let intent = parse_request(WAREHOUSE)
        .unwrap()
        .with_table(&table)
        .unwrap();
    let y = intent.column("y").unwrap();
    assert_eq!(intent.table.rows[1][y], Cell::Number(48210.0));
    let e = parse_request(WAREHOUSE)
        .unwrap()
        .with_table(&warehouse_table("[]"))
        .unwrap_err();
    assert_eq!(e.key, "data.warehouse");
    assert!(e.fix.contains("the query's filters"), "{e}");
    let mut v: serde_json::Value = serde_json::from_str(WAREHOUSE).unwrap();
    v["fields"]["y"] = serde_json::json!("revenue");
    let e = parse_request(&v.to_string())
        .unwrap()
        .with_table(&table)
        .unwrap_err();
    assert_eq!(e.key, "fields.y");
    assert!(e.problem.contains("not in the query's columns"), "{e}");
    let huge = warehouse_table(r#"[{"month":"2026-09-01","amount":2e15}]"#);
    let e = parse_request(WAREHOUSE)
        .unwrap()
        .with_table(&huge)
        .unwrap_err();
    assert_eq!(e.key, "data.warehouse");
}

/// The hostile-text corpus (ADR-009) as a title and a label: an intent
/// refuses every entry but the emoji sequence joined with U+200D.
#[test]
fn the_hostile_corpus_is_refused_but_for_an_emoji_sequence() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut accepted = Vec::new();
    for e in json["entries"].as_array().unwrap() {
        let e = e.as_str().unwrap();
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        v["title"] = e.into();
        let title = parse(&v.to_string());
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        v["data"]["rows"][2]["week"] = e.into();
        v["highlight"] = serde_json::json!([e]);
        let label = parse(&v.to_string());
        assert_eq!(title.is_ok(), label.is_ok(), "{e:?}");
        if title.is_ok() {
            accepted.push(e.to_string());
        }
    }
    assert_eq!(accepted, ["👩🏽\u{200D}💻 Priya"]);
    let e = err(&with("title", r#""Pri‍ya""#));
    assert!(
        e.to_string()
            .contains("contains the invisible character U+200D"),
        "{e}"
    );
}

/// [`GOOD`] with these rows.
fn with_rows(rows: &str) -> String {
    with("data", &format!("{{\"rows\":{rows}}}"))
}

/// What every refusal of a row that is no object asks for, before the call's
/// own columns.
const SEND_ROWS: &str = "send data as {\"rows\": [{\"name\": \"A\", \"group\": \"B\", \"value\": \
                         1}]} with your own rows, each an object keyed by column name";

#[test]
fn a_row_that_is_no_object_is_refused_naming_it_and_showing_one() {
    for (rows, want) in [
        (r#"[["W1",90]]"#, "[0]: is a list"),
        (r#"[["W1",90],["W2",120],["W3",150]]"#, "[0]: is a list"),
        ("[[]]", "[0]: is a list"),
        (r#"[[["W1",90]]]"#, "[0]: is a list"),
        (r#"[{"week":"W1","signups":90},["W2",3]]"#, "[1]: is a list"),
        (r#"["W1,90"]"#, "[0]: is text"),
        ("[7]", "[0]: is a number"),
        ("[null]", "[0]: is null"),
        ("[true]", "[0]: is true or false"),
        (r#""W1,90""#, ": is text"),
        (r#"{"week":["W1"]}"#, ": is an object"),
        ("null", ": is null"),
    ] {
        let but = if want.starts_with('[') {
            "a row is an object"
        } else {
            "rows is a list of objects"
        };
        assert_eq!(
            err(&with_rows(rows)).to_string(),
            format!(
                "data.rows{want}, but {but}, so Tiles drew nothing; {SEND_ROWS}; your columns A-Z: \
                 \"signups\", \"week\""
            ),
            "{rows}"
        );
    }
    for (data, what) in [
        ("[]", "a list"),
        (r#"[["W1",90]]"#, "a list"),
        (r#"[{"week":"W1","signups":90}]"#, "a list"),
        (r#""{\"rows\":[[\"W1\",90]]}""#, "text"),
        (r#""{\"omni\":{\"topic\":\"orders\"}}""#, "text"),
        ("null", "null"),
        ("7", "a number"),
        ("true", "true or false"),
    ] {
        assert_eq!(
            err(&with("data", data)).to_string(),
            format!(
                "data: is {what}, but data is an object holding rows, omni or warehouse, so \
                 Tiles drew nothing; \
                 {SEND_ROWS}; your columns A-Z: \"signups\", \"week\""
            ),
            "{data}"
        );
    }
    assert_eq!(err(&with_rows("[]")).problem, "is empty");
    assert!(parse(GOOD).is_ok());
}

/// The fix a card that is no object is given (ADR-195).
const SEND_CARD: &str = "send each card as an object of its own keys, such as form, title, \
                         claim, fields and data; row is a list of such cards, rows a list of \
                         lists of them, and a card's own rows go under its data.rows";

/// A card that is no object, such as data rows sent where a card goes, is
/// refused in plain words: no internal type name, none of its values, and a
/// list is never read by position as the card's keys (ADR-195).
#[test]
fn a_card_that_is_no_object_is_refused_in_plain_words() {
    let good: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    let as_list = serde_json::json!([
        "column",
        "Signups dipped in W3",
        null,
        good["claim"],
        good["fields"],
        ["W3"],
        null,
        null,
        null,
        good["data"]
    ]);
    for (card, what) in [
        (as_list.to_string(), "a list"),
        (serde_json::json!([good]).to_string(), "a list"),
        (r#"[["W1",90],["W2",120]]"#.to_string(), "a list"),
        ("[]".to_string(), "a list"),
        (r#""Signups dipped in W3""#.to_string(), "text"),
        (
            serde_json::Value::String(GOOD.to_string()).to_string(),
            "text",
        ),
        ("412".to_string(), "a number"),
        ("true".to_string(), "true or false"),
        ("null".to_string(), "null"),
    ] {
        let e = parse_request(&card).expect_err("a card that is no object is refused");
        assert_eq!(
            e.to_string(),
            format!(
                "arguments: is {what}, but a card is an object, so Tiles drew nothing; {SEND_CARD}"
            ),
            "{card}"
        );
        for said in [
            "RawIntent",
            "struct",
            "invalid type",
            "expected",
            "W1",
            "412",
            "Signups",
        ] {
            assert!(!e.to_string().contains(said), "{said} in {e}");
        }
    }
    assert!(parse(GOOD).is_ok());
}

/// A card sent as one `intent` key holding no object is the card ADR-045
/// would lift, so it is refused as a card that is no object, named by
/// `intent`, and never with serde's missing-field words (ADR-195).
#[test]
fn a_lone_intent_key_holding_no_object_is_refused_as_a_card_that_is_no_object() {
    let good: serde_json::Value = serde_json::from_str(GOOD).unwrap();
    for (inner, what) in [
        (serde_json::json!([good]), "a list"),
        (serde_json::json!([["W1", 90], ["W2", 120]]), "a list"),
        (serde_json::json!("W1"), "text"),
        (serde_json::Value::String(GOOD.to_string()), "text"),
        (serde_json::json!(412), "a number"),
        (serde_json::json!(false), "true or false"),
        (serde_json::Value::Null, "null"),
    ] {
        let card = serde_json::json!({ "intent": inner }).to_string();
        let e = parse_request(&card).expect_err("no card is under intent");
        assert_eq!(
            e.to_string(),
            format!(
                "intent: is {what}, but a card is an object, so Tiles drew nothing; {SEND_CARD}"
            ),
            "{card}"
        );
        for said in [
            "missing field",
            "RawIntent",
            "struct",
            "invalid type",
            "expected",
            "W1",
            "412",
            "Signups",
        ] {
            assert!(!e.to_string().contains(said), "{said} in {e}");
        }
    }
    // Beside another key, intent is a key Tiles does not take, as before.
    let e = err(r#"{"intent":"W1","form":"column"}"#);
    assert_eq!(e.key, "arguments");
    assert!(!e.problem.contains("a card is an object"), "{e}");
    assert!(parse(GOOD).is_ok());
}

/// The lists that once drew a wrong card with no refusal: a header row, a
/// `columns` key against `fields`, and numbers under sorted keys. A refusal
/// holds none of the call's values, whose order is unknown.
#[test]
fn a_list_row_is_refused_the_same_way_whatever_it_holds() {
    for (form, extra, fields, rows, columns) in [
        (
            "column",
            "",
            r#"{"x":"week","y":"signups"}"#,
            r#"[["week","signups"],["W1",90],["W2",120]]"#,
            r#""signups", "week""#,
        ),
        (
            "bullet",
            r#""columns":["team","goal","actual"],"#,
            r#"{"x":"team","y":"actual","target":"goal"}"#,
            r#"[["Ada",100,80]]"#,
            r#""actual", "goal", "team""#,
        ),
        (
            "big-number",
            "",
            r#"{"x":"month","y":"revenue"}"#,
            "[[262000,7],[271000,8]]",
            r#""month", "revenue""#,
        ),
        (
            "scatter",
            "",
            r#"{"x":"b","y":"a"}"#,
            "[[7,8]]",
            r#""a", "b""#,
        ),
        (
            "big-number",
            "",
            r#"{"y":"revenue"}"#,
            r#"[["Revenue (USD)"],[262000]]"#,
            r#""revenue""#,
        ),
    ] {
        let e = err(&format!(
            r#"{{"form":"{form}","title":"Goals","claim":{{"kind":"target"}},{extra}"fields":{fields},"data":{{"rows":{rows}}}}}"#
        ));
        assert_eq!(e.key, "data.rows[0]", "{rows}");
        assert_eq!(e.fix, format!("{SEND_ROWS}; your columns A-Z: {columns}"));
    }
}

#[test]
fn a_refused_row_lists_the_calls_columns_bounded_and_safe_to_print() {
    let fix = |fields: &str| {
        let mut v: serde_json::Value = serde_json::from_str(&with_rows("[[1]]")).unwrap();
        v["fields"] = serde_json::from_str(fields).unwrap();
        let fix = err(&v.to_string()).fix;
        assert!(fix.chars().count() < 300, "{fix}");
        assert!(!fix.chars().any(super::forbidden), "{fix:?}");
        fix.strip_prefix(SEND_ROWS).expect(&fix).to_string()
    };
    for (fields, want) in [
        (
            r#"{"x":"week","y":"week"}"#,
            r#"; your columns A-Z: "week""#,
        ),
        (r#"{"x":"week","y":7}"#, r#"; your columns A-Z: "week""#),
        (
            r#"{"x":"Week","y":"signups","series":"Plan","z":"plan"}"#,
            r#"; your columns A-Z: "Plan", "plan", "signups", "Week""#,
        ),
        (r#"{"x":"a\"b"}"#, r#"; your columns A-Z: "a\"b""#),
        (
            r#"{"x":"a\u001b]52;c;eA==\u0007\u202e"}"#,
            r#"; your columns A-Z: "a?]52;c;eA==??""#,
        ),
        ("{}", ""),
        (r#"["week"]"#, ""),
        ("null", ""),
    ] {
        assert_eq!(fix(fields), want, "{fields}");
    }
    // Whole to the limit of a name, and what has no room is counted.
    let long = "é".repeat(super::MAX_TEXT_CHARS);
    assert_eq!(
        fix(&format!(r#"{{"x":"{long}"}}"#)),
        format!("; your columns A-Z: \"{long}\"")
    );
    let alike = "é".repeat(50);
    assert_eq!(
        fix(&format!(r#"{{"x":"{alike}a","y":"{alike}b"}}"#)),
        format!("; your columns A-Z: \"{alike}a\", \"{alike}b\"")
    );
    assert_eq!(
        fix(&format!(r#"{{"x":"{long}a","y":"{long}b","series":"z"}}"#)),
        format!("; your columns A-Z: \"z\", \"{long}a\", 1 not shown for length")
    );
    // A long name leaves out no shorter one after it.
    let whole = "a".repeat(128);
    assert_eq!(
        fix(&format!(r#"{{"x":"{whole}"}}"#)),
        format!("; your columns A-Z: \"{whole}\"")
    );
    for length in [129, 5000] {
        assert_eq!(
            fix(&format!(r#"{{"x":"{}","y":"z"}}"#, "a".repeat(length))),
            "; your columns A-Z: \"z\", 1 not shown for length"
        );
        assert_eq!(
            fix(&format!(r#"{{"x":"{}"}}"#, "a".repeat(length))),
            "; your columns A-Z: 1 not shown for length"
        );
    }
    // The longest list there is room for, with the longest count.
    let many: Vec<String> = (0..100_000)
        .map(|i| format!("\"{i}\":\"{i:07}\""))
        .collect();
    let many = fix(&format!("{{{}}}", many.join(",")));
    assert!(
        many.starts_with("; your columns A-Z: \"0000000\", ")
            && many.ends_with(", 99988 not shown for length"),
        "{many}"
    );
}

#[test]
fn a_refused_row_names_the_keys_left_out_and_leaves_two_sources_to_their_refusal() {
    let mut v: serde_json::Value = serde_json::from_str(&with_rows(r#"[["W1",90]]"#)).unwrap();
    v["columns"] = serde_json::json!(["signups", "week"]);
    let e = err(&v.to_string());
    assert!(
        e.problem
            .ends_with("and Tiles left out the keys it does not take: columns"),
        "{e}"
    );
    // A key that is no source gets the row's refusal, which shows data alone.
    let e = err(&with(
        "data",
        r#"{"columns":["week","signups"],"rows":[["W1",90]]}"#,
    ));
    assert_eq!(e.key, "data.rows[0]", "{e}");
    // Nor is a source that is null.
    let e = err(&with(
        "data",
        r#"{"omni":null,"rows":[["W1",90]],"warehouse":null}"#,
    ));
    assert_eq!(e.key, "data.rows[0]", "{e}");
    // Rows beside another source, and a list under one, are refused as they
    // were.
    for data in [
        r#"{"omni":{"topic":"orders","fields":["orders.week"]},"rows":[["W1",90]]}"#,
        r#"{"warehouse":{"sql":"select 1"},"rows":[["W1",90]]}"#,
        r#"{"omni":{"topic":"orders","fields":["orders.week"]},"rows":null}"#,
        r#"{"omni":[["W1",90]]}"#,
        r#"{"warehouse":[["W1",90]]}"#,
    ] {
        assert_eq!(err(&with("data", data)).key, "arguments", "{data}");
    }
}

#[test]
fn fields_y_lists_several_measure_columns_across_inline_omni_and_warehouse() {
    // Inline wide rows: two bar measures + rate line.
    let inline = r#"{
        "v": 1, "form": "bar-line", "title": "Contact rate rose in Feb",
        "claim": { "kind": "trend", "tone": "good" },
        "fields": { "x": "month", "y": ["contacts", "merchants"], "line": "contact_rate" },
        "line_unit": "percent",
        "data": { "rows": [
            { "month": "Jan", "contacts": 310, "merchants": 4100, "contact_rate": 7.6 },
            { "month": "Feb", "contacts": 380, "merchants": 4400, "contact_rate": 8.6 }
        ] }
    }"#;
    let i = parse(inline).expect("wide inline rows parse");
    assert_eq!(i.table.rows.len(), 4);
    let series = i.column("series").expect("synthesized series column");
    let y = i.column("y").expect("synthesized y column");
    let labels: Vec<String> = i.table.rows.iter().map(|r| r[series].label()).collect();
    assert_eq!(labels, ["contacts", "merchants", "contacts", "merchants"]);
    let vals: Vec<Option<f64>> = i.table.rows.iter().map(|r| r[y].number()).collect();
    assert_eq!(vals, [Some(310.0), Some(4100.0), Some(380.0), Some(4400.0)]);

    // Omni wide rows via parse_request + with_table.
    let omni = r#"{
        "v": 1, "form": "bar-line", "title": "Contact rate rose in Feb",
        "claim": { "kind": "trend", "tone": "good" },
        "fields": {
            "x": "orders.created_at[month]",
            "y": ["orders.contacts", "orders.merchants"],
            "line": "orders.contact_rate"
        },
        "line_unit": "percent",
        "data": { "omni": {
            "topic": "orders",
            "fields": ["orders.created_at[month]", "orders.contacts", "orders.merchants", "orders.contact_rate"]
        } }
    }"#;
    let req = parse_request(omni).expect("wide omni request parses");
    let rows: Vec<serde_json::Map<String, serde_json::Value>> = serde_json::from_value(
        serde_json::json!([
            { "orders.created_at[month]": "2026-01", "orders.contacts": 310, "orders.merchants": 4100, "orders.contact_rate": 7.6 },
            { "orders.created_at[month]": "2026-02", "orders.contacts": 380, "orders.merchants": 4400, "orders.contact_rate": 8.6 }
        ]),
    )
    .unwrap();
    let fetched = crate::source::Table::from_json_rows(rows, None, "omni.query").unwrap();
    let i = req.with_table(&fetched).expect("wide omni with_table");
    assert_eq!(i.table.rows.len(), 4);

    // Warehouse wide rows via parse_request + with_table.
    let wh = r#"{
        "v": 1, "form": "bar-line", "title": "Contact rate rose in Feb",
        "claim": { "kind": "trend", "tone": "good" },
        "fields": { "x": "month", "y": ["contacts", "merchants"], "line": "contact_rate" },
        "line_unit": "percent",
        "data": { "warehouse": {
            "sql": "SELECT month, contacts, merchants, contact_rate FROM `acme-prod.marts.fct_contacts`"
        } }
    }"#;
    let req = parse_request(wh).expect("wide warehouse request parses");
    let rows: Vec<serde_json::Map<String, serde_json::Value>> =
        serde_json::from_value(serde_json::json!([
            { "month": "2026-01", "contacts": 310, "merchants": 4100, "contact_rate": 7.6 },
            { "month": "2026-02", "contacts": 380, "merchants": 4400, "contact_rate": 8.6 }
        ]))
        .unwrap();
    let fetched = crate::source::Table::from_json_rows(rows, None, "warehouse.query").unwrap();
    let i = req.with_table(&fetched).expect("wide warehouse with_table");
    assert_eq!(i.table.rows.len(), 4);
    assert_eq!(i.y_measures, ["contacts", "merchants"]);
}

#[test]
#[allow(clippy::too_many_lines)] // One table of every fields.y list refusal.
fn fields_y_list_edge_cases_and_guardrails() {
    // Empty list refused on fields.y.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":[],"line":"r"},"data":{"rows":[{"m":"Jan","r":1}]}}"#,
    );
    assert_eq!(e.key, "fields.y");
    assert!(e.problem.contains("empty"), "{e}");

    // Non-y role given a list is refused on fields.<role>.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":["m1","m2"],"y":"a","line":"r"},"data":{"rows":[{"m1":"Jan","a":1,"r":2}]}}"#,
    );
    assert_eq!(e.key, "fields.x");
    assert!(e.problem.contains("not a list"), "{e}");

    // Blank entry inside fields.y is refused on fields.y[1].
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["a","  "],"line":"r"},"data":{"rows":[{"m":"Jan","a":1,"r":2}]}}"#,
    );
    assert_eq!(e.key, "fields.y[1]");

    // A list past the most measures any form draws (small-multiples' 12
    // panels) is refused on fields.y, naming the limit and what to keep.
    let too_many: Vec<String> = (0..=12).map(|n| format!("m{n}")).collect();
    let e = err(&serde_json::json!({
        "v": 1, "form": "bar-line", "title": "t",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "m", "y": too_many, "line": "r"},
        "data": {"rows": [{"m": "Jan", "r": 1}]}
    })
    .to_string());
    assert_eq!(
        e.to_string(),
        "fields.y: lists 13 measure columns, more than any form draws (12); keep at most 5 \
         measure columns in the list, or up to 12 on small-multiples"
    );

    // Single-element list normalizes to a single column with no unpivot.
    let i = parse(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["a"],"line":"r"},"data":{"rows":[{"m":"Jan","a":10,"r":2}]}}"#,
    )
    .unwrap();
    assert_eq!(i.y_measures, Vec::<String>::new());
    assert_eq!(i.fields.get("y").map(String::as_str), Some("a"));
    assert!(!i.fields.contains_key("series"));
    assert_eq!(i.table.rows.len(), 1);

    // 2+ columns with fields.series also set is refused on fields.y.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["a","b"],"series":"s","line":"r"},
        "data":{"rows":[{"m":"Jan","s":"x","a":1,"b":2,"r":3}]}}"#,
    );
    assert_eq!(e.key, "fields.y");
    assert!(e.problem.contains("fields.series"), "{e}");

    // Missing column names fields.y[1] and lists available columns.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["a","missing"],"line":"r"},
        "data":{"rows":[{"m":"Jan","a":1,"b":2,"r":3}]}}"#,
    );
    assert_eq!(e.key, "fields.y[1]");
    assert!(e.problem.contains("missing"), "{e}");
    assert!(e.fix.contains('b'), "{e}");

    // Case/whitespace folding in fields.y resolves with a note; duplicate after folding is refused.
    let i = parse(
        r#"{"v":1,"form":"bar-line","title":"","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["contacts"," MERCHANTS "],"line":"r"},
        "data":{"rows":[{"m":"Jan","contacts":10,"merchants":100,"r":10}]}}"#,
    )
    .unwrap();
    assert_eq!(i.y_measures, ["contacts", "merchants"]);
    assert!(
        i.notes.iter().any(|n| n.contains("fields.y[1]")),
        "{:?}",
        i.notes
    );
    assert!(
        i.title.contains("contacts") && i.title.contains("MERCHANTS"),
        "{}",
        i.title
    );

    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["contacts"," Contacts "],"line":"r"},
        "data":{"rows":[{"m":"Jan","contacts":10,"r":10}]}}"#,
    );
    assert_eq!(e.key, "fields.y");
    assert!(e.problem.contains("more than once"), "{e}");

    // A listed column another role also names is refused on its own entry,
    // naming that role and the fix, never as a role that was not sent. The
    // fix holds on any form: grouped-bar draws no line.
    for (form, y, key, role, column) in [
        ("bar-line", r#"["a","rate"]"#, "fields.y[1]", "line", "rate"),
        ("bar-line", r#"["m","a"]"#, "fields.y[0]", "x", "m"),
        (
            "bar-line",
            r#"["a"," Rate "]"#,
            "fields.y[1]",
            "line",
            "rate",
        ),
        (
            "grouped-bar",
            r#"["a","rate"]"#,
            "fields.y[1]",
            "line",
            "rate",
        ),
    ] {
        let e = err(&format!(
            r#"{{"v":1,"form":"{form}","title":"t","claim":{{"kind":"trend","tone":"good"}},
            "fields":{{"x":"m","y":{y},"line":"rate"}},
            "data":{{"rows":[{{"m":"Jan","a":1,"b":2,"rate":3}}]}}}}"#
        ));
        assert_eq!(e.key, key, "{y}: {e}");
        assert_eq!(
            e.problem,
            format!("lists column \"{column}\", which fields.{role} also names"),
            "{y}"
        );
        assert_eq!(
            e.fix,
            format!("leave \"{column}\" out of fields.y; a column takes one role"),
            "{y}"
        );
    }
}

#[test]
fn fields_y_list_checks_unpivot_limits_units_and_row_refusals() {
    // Collision-free synthesized column names when "measure" and "value" already exist.
    let i = parse(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["measure","value"],"line":"r"},
        "data":{"rows":[{"m":"Jan","measure":10,"value":20,"r":5}]}}"#,
    )
    .unwrap();
    assert_eq!(i.fields["series"], "measure_1");
    assert_eq!(i.fields["y"], "value_1");
    assert_eq!(i.y_measures, ["measure", "value"]);

    // Row-explosion guard refuses when rows * y_columns > MAX_ROWS.
    let half_plus_one = crate::MAX_ROWS / 2 + 1;
    let big_rows: Vec<serde_json::Value> = (0..half_plus_one)
        .map(|n| serde_json::json!({"m": format!("r{n}"), "a": 1, "b": 2, "r": 3}))
        .collect();
    let e = err(&serde_json::json!({
        "v": 1, "form": "bar-line", "title": "t",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "m", "y": ["a", "b"], "line": "r"},
        "data": {"rows": big_rows}
    })
    .to_string());
    assert_eq!(e.key, "data.rows");
    assert!(e.problem.contains("unpivoted rows"), "{e}");

    // Joint fractions refusal collects every failing wide y column and line column together.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"Rates rose","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["signup rate","click rate"],"line":"trial rate"},
        "unit":"percent","line_unit":"percent",
        "data":{"rows":[{"m":"Jan","signup rate":0.21,"click rate":0.14,"trial rate":0.08}]}}"#,
    );
    assert_eq!(e.key, "data.rows");
    assert!(
        e.problem.starts_with(
            "every \"signup rate\" and \"click rate\" and \"trial rate\" value lies between -1 and 1"
        ),
        "{e}"
    );

    // counts_as_percent drops unit if any y_column reaches 1,000+.
    let i = parse(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["contacts","merchants"],"line":"rate"},
        "unit":"percent","line_unit":"percent",
        "data":{"rows":[{"m":"Jan","contacts":310,"merchants":4100,"rate":7.6}]}}"#,
    )
    .unwrap();
    assert_eq!(i.unit, None);
    assert_eq!(i.line_unit, Some(Unit::Percent));

    // prescaled checks each y_column.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"Revenue hit $128K","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["plan","actual"],"line":"margin"},
        "data":{"rows":[{"m":"Jan","plan":110,"actual":128,"margin":12}]}}"#,
    );
    assert_eq!(e.key, "data.rows");
    assert!(e.problem.contains("pre-scaled"), "{e}");

    // unlist runs after unpivoting so a stringified highlight list matches an unpivoted series.
    let i = parse(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["contacts","merchants"],"line":"rate"},
        "highlight":"[\"contacts\"]",
        "data":{"rows":[{"m":"Jan","contacts":310,"merchants":4100,"rate":7.6}]}}"#,
    )
    .unwrap();
    assert_eq!(i.highlight, ["contacts"]);

    // Malformed row refusal also lists columns inside a fields.y array.
    let e = err(
        r#"{"v":1,"form":"bar-line","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"month","y":["contacts","merchants"],"line":"rate"},
        "data":{"rows":[["Jan",310,4100,7.6]]}}"#,
    );
    assert_eq!(e.key, "data.rows[0]");
    assert!(
        e.fix.contains("\"contacts\"") && e.fix.contains("\"merchants\""),
        "{e}"
    );
}

#[test]
fn a_field_that_is_no_column_name_says_what_fields_take() {
    // Oracle: the schema gives each role a column name, and y alone a list
    // of them; the refusal says so rather than naming how Tiles reads it.
    for value in ["null", "5", "{\"a\": 1}"] {
        let e = err(&with(
            "fields",
            &format!(r#"{{"x": "week", "y": "signups", "series": {value}}}"#),
        ));
        assert!(
            e.problem
                .contains("expected a column name, or for y a list of column names"),
            "{value}: {e}"
        );
        assert!(!e.problem.contains("FieldValue"), "{value}: {e}");
    }
    let e = err(&with("fields", r#"{"x": "week", "y": ["signups", 5]}"#));
    assert!(e.problem.contains("expected a string"), "{e}");
}

/// A measure listed in `fields.y` becomes rows of a series column and a
/// value column; the other columns stay on each row, and each cell traces
/// back to the row and the `fields.y` entry it was sent as.
#[test]
fn an_unpivoted_cell_names_the_row_and_measure_it_was_sent_as() {
    let i = parse(
        r#"{"v":1,"form":"grouped-bar","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["a","b","c"]},
        "data":{"rows":[{"m":"Jan","a":1,"b":2,"c":3},{"m":"Feb","a":4,"b":5,"c":6}]}}"#,
    )
    .unwrap();
    assert_eq!(i.table.columns, ["m", "measure", "value"]);
    assert_eq!(i.fields["series"], "measure");
    assert_eq!(i.fields["y"], "value");
    let rows: Vec<Vec<String>> = i
        .table
        .rows
        .iter()
        .map(|r| r.iter().map(Cell::label).collect())
        .collect();
    assert_eq!(
        rows,
        [
            ["Jan", "a", "1"],
            ["Jan", "b", "2"],
            ["Jan", "c", "3"],
            ["Feb", "a", "4"],
            ["Feb", "b", "5"],
            ["Feb", "c", "6"],
        ]
    );
    let (x, y) = (i.column("x").unwrap(), i.column("y").unwrap());
    let sent: Vec<usize> = (0..i.table.rows.len()).map(|r| i.sent_row(r)).collect();
    assert_eq!(sent, [0, 0, 0, 1, 1, 1]);
    for (row, (key, column)) in [
        ("fields.y[0]", "a"),
        ("fields.y[1]", "b"),
        ("fields.y[2]", "c"),
        ("fields.y[0]", "a"),
        ("fields.y[1]", "b"),
        ("fields.y[2]", "c"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            i.sent_column("y", row, y),
            (key.to_string(), column),
            "{row}"
        );
        assert_eq!(
            i.sent_column("x", row, x),
            ("fields.x".to_string(), "m"),
            "{row}"
        );
    }

    // With one measure each row was sent as itself, under its own role.
    let i = parse(GOOD).unwrap();
    let y = i.column("y").unwrap();
    assert_eq!(i.sent_row(2), 2);
    assert_eq!(
        i.sent_column("y", 2, y),
        ("fields.y".to_string(), "signups")
    );
}

/// The series and value columns take the next free name, however many of
/// the call's own columns already hold `measure`, `measure_1`, ...
#[test]
fn an_unpivoted_series_takes_the_next_free_name() {
    let json = r#"{"v":1,"form":"grouped-bar","title":"t","claim":{"kind":"trend","tone":"good"},
        "fields":{"x":"m","y":["measure","measure_1"]},
        "data":{"rows":[{"m":"Jan","measure":1,"measure_1":2}]}}"#;
    // A name search that never ends fails here rather than hanging the run.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(parse(json).map(|i| i.fields)));
    let fields = rx
        .recv_timeout(std::time::Duration::from_secs(30))
        .expect("naming the series column ends")
        .unwrap();
    assert_eq!(fields["series"], "measure_2");
    assert_eq!(fields["y"], "value");
}

/// The limits on a `fields.y` list hold at their edge: as many measures as
/// any form draws, and exactly as many unpivoted rows as a card takes.
#[test]
fn fields_y_takes_a_list_at_its_limits() {
    let measures: Vec<String> = (0..crate::MAX_Y_MEASURES)
        .map(|n| format!("m{n}"))
        .collect();
    let row: serde_json::Map<String, serde_json::Value> =
        std::iter::once(("x".into(), "Jan".into()))
            .chain(measures.iter().map(|m| (m.clone(), 1.into())))
            .collect();
    let i = parse(
        &serde_json::json!({
            "v": 1, "form": "small-multiples", "title": "t",
            "claim": {"kind": "trend", "tone": "good"},
            "fields": {"x": "x", "y": measures},
            "data": {"rows": [row]}
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(i.y_measures, measures);

    let rows: Vec<serde_json::Value> = (0..MAX_ROWS / 2)
        .map(|n| serde_json::json!({"m": format!("r{n}"), "a": 1, "b": 2}))
        .collect();
    let i = parse(
        &serde_json::json!({
            "v": 1, "form": "grouped-bar", "title": "t",
            "claim": {"kind": "trend", "tone": "good"},
            "fields": {"x": "m", "y": ["a", "b"]},
            "data": {"rows": rows}
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(i.table.rows.len(), MAX_ROWS);
}

/// A highlight value the call listed that holds a control character is
/// refused, as it is in any text: only a lone highlight text read as a
/// list waits for the rows before its refusal stands.
#[test]
fn a_listed_highlight_value_with_a_control_character_is_refused() {
    let e = err(&with("highlight", r#"["W1", "W\u0007"]"#));
    assert_eq!(e.key, "highlight[1]", "{e}");
    assert!(e.problem.contains("control character"), "{e}");
}

/// Up to [`MAX_HIGHLIGHT`](crate::MAX_HIGHLIGHT) highlight values are kept
/// without a note; past it, the first ones are kept and a note says so.
#[test]
fn highlight_values_past_the_limit_are_noted() {
    let max = crate::MAX_HIGHLIGHT;
    let weeks: Vec<String> = (0..=max).map(|n| format!("W{n}")).collect();
    let rows: Vec<serde_json::Value> = weeks
        .iter()
        .map(|w| serde_json::json!({"week": w, "signups": 1}))
        .collect();
    for sent in [max, max + 1] {
        let mut v: serde_json::Value = serde_json::from_str(GOOD).unwrap();
        v["highlight"] = weeks[..sent].into();
        v["data"] = serde_json::json!({ "rows": rows });
        let i = parse(&v.to_string()).unwrap();
        assert_eq!(i.highlight, weeks[..max], "{sent}");
        let kept = format!("Tiles kept the first {max} highlight values of {sent}.");
        let notes: &[String] = if sent > max { &[kept] } else { &[] };
        assert_eq!(i.notes, notes, "{sent}");
    }
}

#[test]
fn quadrants_read_two_values_and_up_to_four_names() {
    // ADR-177: the x and y the rules stand at, and each quarter named.
    let i = parse(&with(
        "quadrants",
        r#"{"x": 300, "y": 1.5, "top_right": "slow and failing", "bottom_left": "fast"}"#,
    ))
    .unwrap();
    assert_eq!(
        i.quadrants,
        Some(super::Quadrants {
            x: 300.0,
            y: 1.5,
            names: [
                String::new(),
                "slow and failing".into(),
                "fast".into(),
                String::new()
            ],
        })
    );
    assert!(i.notes.is_empty(), "{:?}", i.notes);
    assert_eq!(parse(&with("quadrants", "null")).unwrap().quadrants, None);
    assert_eq!(parse(GOOD).unwrap().quadrants, None);
    // A name past the limit is cut, with a note.
    let long = "slower than the target and failing more than the budget";
    let i = parse(&with(
        "quadrants",
        &serde_json::json!({"x": 1, "y": 2, "top_left": long}).to_string(),
    ))
    .unwrap();
    let name = &i.quadrants.unwrap().names[0];
    assert!(name.chars().count() <= super::MAX_QUARTER_CHARS && name.ends_with('…'));
    assert_eq!(i.notes, ["Tiles cut quadrants.top_left to 32 characters."]);
}

#[test]
fn quadrants_refuse_what_they_cannot_draw() {
    let cases = [
        (
            r"[300, 1]",
            "quadrants: is not an object; send {\"x\": <number>, \"y\": <number>} with any of \
             top_left, top_right, bottom_left and bottom_right naming a quarter, or drop \
             quadrants",
        ),
        (
            r#"{"y": 1}"#,
            "quadrants.x: is missing; give the x value the rule that cuts the plot stands at",
        ),
        (
            r#"{"x": "300ms", "y": 1}"#,
            "quadrants.x: is not a number; send the value as a plain number, with no \
             separators, symbols or units",
        ),
        (
            r#"{"x": 1, "y": 1e300}"#,
            "quadrants.y: is larger than 1e15; give a value within the data's range",
        ),
        (
            r#"{"x": 1, "y": 1, "middle": "a"}"#,
            "quadrants.middle: is not a key of quadrants; use x, y, top_left, top_right, \
             bottom_left and bottom_right",
        ),
        (
            r#"{"x": 1, "y": 1, "top_left": 3}"#,
            "quadrants.top_left: is not text; name the quarter in a few words, or leave the \
             key out",
        ),
        (
            r#"{"x": 1, "y": 1, "top_left": "a\u0007b"}"#,
            "quadrants.top_left: contains the control character U+0007; send plain text \
             without control, escape, bidi or invisible characters",
        ),
    ];
    for (sent, want) in cases {
        assert_eq!(err(&with("quadrants", sent)).to_string(), want, "{sent}");
    }
}

/// A table intent whose `fields.trend` is `trend`, over rows holding the
/// columns `w1` to `w3`.
fn trend_intent(trend: &serde_json::Value) -> String {
    serde_json::json!({
        "v": 1, "form": "table", "title": "Acme fails most",
        "claim": {"kind": "rank", "tone": "bad"},
        "fields": {"x": "test", "y": "fails", "trend": trend},
        "data": {"rows": [
            {"test": "Acme", "fails": 3, "w1": 1, "w2": 2, "w3": 3},
            {"test": "Beta", "fails": 1, "w1": 0, "w2": 1, "w3": null}
        ]}
    })
    .to_string()
}

#[test]
fn a_list_role_names_its_columns_in_order_outside_fields() {
    // A list keeps its order and stays out of `fields`, which maps a role
    // to one column (ADR-168).
    let i = parse(&trend_intent(&serde_json::json!(["w3", "w1", "w2"]))).unwrap();
    assert_eq!(i.list("trend"), ["w3", "w1", "w2"]);
    assert!(!i.fields.contains_key("trend"));
    assert_eq!(i.list("columns"), [] as [String; 0]);
    // One name is a list of one.
    let i = parse(&trend_intent(&serde_json::json!("w2"))).unwrap();
    assert_eq!(i.list("trend"), ["w2"]);
    // A name sent with other capitals is the column, with a note.
    let i = parse(&trend_intent(&serde_json::json!(["W1", "w2"]))).unwrap();
    assert_eq!(i.list("trend"), ["w1", "w2"]);
    assert_eq!(
        i.notes,
        ["Tiles read fields.trend[0] \"W1\" as the column \"w1\"."]
    );
    // `fields.columns` is a list role too.
    let mut v: serde_json::Value = serde_json::from_str(&trend_intent(&"w1".into())).unwrap();
    v["fields"]["columns"] = serde_json::json!(["w3", "w2"]);
    let i = parse(&v.to_string()).unwrap();
    assert_eq!(i.list("columns"), ["w3", "w2"]);
    // An intent without one has none.
    assert!(parse(GOOD).unwrap().lists.is_empty());
}

#[test]
fn a_list_role_refuses_a_list_it_cannot_read() {
    let cases = [
        (
            serde_json::json!([]),
            "fields.trend: is empty; name at least one column; list the columns in the order \
             the table shows them, or drop fields.trend",
        ),
        (
            serde_json::json!(["w1", " "]),
            "fields.trend[1]: is empty; name a column in fields.trend",
        ),
        (
            serde_json::json!(["w1", "w1"]),
            "fields.trend: lists column \"w1\" more than once; list each column once",
        ),
        (
            serde_json::json!(["w1", "w9"]),
            "fields.trend[1]: column \"w9\" is not in the rows; use one of: fails, test, w1, w2, \
             w3",
        ),
    ];
    for (trend, want) in cases {
        assert_eq!(err(&trend_intent(&trend)).to_string(), want, "{trend}");
    }
    let at_most: Vec<String> = (0..24).map(|n| format!("w{n}")).collect();
    let e = err(&trend_intent(&serde_json::json!(at_most)));
    assert!(
        e.problem.contains("is not in the rows"),
        "24 columns is a list it reads: {e}"
    );
    let too_many: Vec<String> = (0..25).map(|n| format!("w{n}")).collect();
    assert_eq!(
        err(&trend_intent(&serde_json::json!(too_many))).to_string(),
        "fields.trend: lists 25 columns, more than a table shows (24); keep at most 24 columns \
         in fields.trend"
    );
    let mut v: serde_json::Value = serde_json::from_str(&trend_intent(&"w1".into())).unwrap();
    v["fields"]["columns"] = serde_json::json!(["a", "b", "c", "d", "e"]);
    assert_eq!(
        err(&v.to_string()).to_string(),
        "fields.columns: lists 5 columns, more than a table shows (4); keep at most 4 columns \
         in fields.columns"
    );
}

/// A target is a number, or a value with a short label; text holding a
/// number is read as it, a longer label is cut, and anything else is
/// refused with the shapes it takes (ADR-165).
#[test]
fn a_target_is_a_value_with_an_optional_short_label() {
    let target = |v: &str| parse(&with("target", v));
    let at = |value: f64, label: Option<&str>| {
        Some(Target {
            value,
            label: label.map(String::from),
        })
    };
    assert_eq!(target("300").unwrap().target, at(300.0, None));
    assert_eq!(
        target(r#"{"value": 300, "label": "SLO"}"#).unwrap().target,
        at(300.0, Some("SLO"))
    );
    assert_eq!(
        target(r#"{"value": 0.5, "label": "  "}"#).unwrap().target,
        at(0.5, None)
    );
    assert_eq!(target("null").unwrap().target, None);
    let read = target(r#"" 300 ""#).unwrap();
    assert_eq!(read.target, at(300.0, None));
    assert!(
        read.notes
            .contains(&"Tiles read target \" 300 \" as a number.".into())
    );
    let cut = target(r#"{"value": 1, "label": "Service level objective"}"#).unwrap();
    let label = cut.target.unwrap().label.unwrap();
    assert!(
        label.chars().count() <= super::MAX_TARGET_LABEL_CHARS,
        "{label}"
    );
    for (v, key) in [
        (r#""fast""#, "target"),
        ("[300]", "target"),
        ("true", "target"),
        (r#"{"label": "SLO"}"#, "target.value"),
        (r#"{"value": "soon"}"#, "target.value"),
        (r#"{"value": 1, "label": 7}"#, "target.label"),
        (r#"{"value": 1, "at": 7}"#, "target"),
        ("1e16", "target"),
    ] {
        let e = target(v).expect_err(v);
        assert_eq!(e.key, key, "{v}: {e}");
    }
    assert!(
        target(r#""fast""#)
            .unwrap_err()
            .fix
            .contains("\"label\": \"SLO\"")
    );
}

/// Step is true or false, and the text of either is read as it (ADR-165).
#[test]
fn step_is_true_or_false() {
    let step = |v: &str| parse(&with("step", v));
    assert!(step("true").unwrap().step);
    assert!(!step("false").unwrap().step);
    assert!(!step("null").unwrap().step);
    assert!(!parse(GOOD).unwrap().step);
    let read = step(r#""true""#).unwrap();
    assert!(read.step);
    assert!(
        read.notes
            .contains(&"Tiles read step \"true\" as true.".into())
    );
    for v in ["1", r#""yes""#, "[true]"] {
        assert_eq!(step(v).expect_err(v).key, "step", "{v}");
    }
}
