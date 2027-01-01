//! Contract tests: the server against the MCP stdio rules and the tool's
//! promises, with a fake painter so no Skia is needed.
#![allow(clippy::needless_pass_by_value)] // Each test builds its values for one call.

use std::io::Cursor;
use std::time::Instant;

use serde_json::{Value, json};
use tiles_intent::source::Table;

use super::{Browse, MAX_LINE_BYTES, PROTOCOL_VERSIONS, Server};
use crate::cache::Cache;
use crate::card::tests::FakePainter;
use crate::card::{self, Fetched, Look, Query};
use crate::instructions::Draw;

struct FakeOmni;

impl Browse for FakeOmni {
    fn topics(&self) -> Result<String, String> {
        Ok("1 topic in Omni\n  orders  Orders\x1b]52;c;eA==\x07".into())
    }
    fn fields(&self, topic: &str) -> Result<String, String> {
        Err(format!("no topic {topic}"))
    }
}

/// The rows source a test server takes.
type FetchFn<'a> = dyn Fn(Query<'_>, Instant) -> Result<Fetched, String> + 'a;

fn no_omni(_: Query<'_>, _: Instant) -> Result<Fetched, String> {
    Err("Omni is not configured".into())
}

fn omni_rows(query: Query<'_>, _: Instant) -> Result<Fetched, String> {
    let Query::Omni(source) = query else {
        return Err("not an Omni query".into());
    };
    let rows: Vec<serde_json::Map<String, Value>> = serde_json::from_value(json!([
        { "orders.week": "W1", "orders.count": 3 },
        { "orders.week": "W2", "orders.count": 9 },
    ]))
    .unwrap();
    Table::from_json_rows(rows, Some(&source.fields), "omni.query")
        .map(Fetched::omni)
        .map_err(|e| e.to_string())
}

fn cache() -> Cache {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-test-{}", std::process::id()));
    Cache::open(&dir).unwrap()
}

fn look() -> Look {
    Look::default()
}

fn with_server<T>(browse: bool, fetch: &FetchFn<'_>, f: impl FnOnce(&Server<'_>) -> T) -> T {
    with_settings(browse, fetch, false, f)
}

fn with_settings<T>(
    browse: bool,
    fetch: &FetchFn<'_>,
    omni_values: bool,
    f: impl FnOnce(&Server<'_>) -> T,
) -> T {
    with_draw(browse, fetch, omni_values, Draw::Block, f)
}

fn with_draw<T>(
    browse: bool,
    fetch: &FetchFn<'_>,
    omni_values: bool,
    draw: Draw,
    f: impl FnOnce(&Server<'_>) -> T,
) -> T {
    let painter = FakePainter;
    let omni = FakeOmni;
    let server = Server {
        painter: &painter,
        fetch,
        browse: browse.then_some(&omni as &dyn Browse),
        sources: Vec::new(),
        panes: None,
        cache: Ok(cache()),
        drawn: std::cell::RefCell::default(),
        look: &look,
        draw,
        shared: if omni_values {
            vec!["Omni".to_string()]
        } else {
            Vec::new()
        },
        env: &codex,
    };
    f(&server)
}

/// The environment of Codex's server.
fn codex(key: &str) -> Option<String> {
    (key == crate::HARNESS_ENV).then(|| "codex".to_string())
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn ask(server: &Server<'_>, method: &str, params: Value) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    server
        .handle(&message, &mut Vec::new())
        .expect("a request gets a reply")
}

const INTENT: &str = r#"{
  "v": 1, "form": "column", "title": "Signups dipped in W3",
  "claim": { "kind": "change", "tone": "bad" },
  "fields": { "x": "week", "y": "signups" }, "highlight": ["W3"],
  "data": { "rows": [ { "week": "W1", "signups": 412 }, { "week": "W3", "signups": 298 } ] }
}"#;

fn call(server: &Server<'_>, args: Value) -> Value {
    ask(
        server,
        "tools/call",
        json!({ "name": "chart", "arguments": args }),
    )
}

fn text_of(result: &Value) -> String {
    result["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn initialize_negotiates_the_version_and_carries_the_instruction() {
    with_server(false, &no_omni, |s| {
        let r = ask(
            s,
            "initialize",
            json!({ "protocolVersion": "2025-03-26", "capabilities": {} }),
        );
        assert_eq!(r["jsonrpc"], "2.0");
        assert_eq!(r["id"], 7);
        assert_eq!(r["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(r["result"]["serverInfo"]["name"], "tiles");
        assert!(r["result"]["capabilities"]["tools"].is_object());
        assert!(
            r["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("Tiles' chart tool")
        );
        let r = ask(s, "initialize", json!({ "protocolVersion": "1999-01-01" }));
        assert_eq!(r["result"]["protocolVersion"], PROTOCOL_VERSIONS[0]);
    });
}

#[test]
fn the_text_route_instruction_asks_for_the_png_path() {
    with_draw(false, &no_omni, false, Draw::Text, |s| {
        let r = ask(s, "initialize", json!({}));
        let text = r["result"]["instructions"].as_str().unwrap();
        assert!(!text.contains("Tiles window"), "{text}");
        assert!(
            text.contains("give the PNG path from the result, so they can open or share it"),
            "{text}"
        );
    });
}

#[test]
fn tools_list_offers_a_row_of_more_intents_without_repeating_descriptions() {
    with_server(false, &no_omni, |s| {
        let r = ask(s, "tools/list", json!({}));
        let schema = &r["result"]["tools"][0]["inputSchema"];
        let row = &schema["properties"]["row"];
        assert_eq!(row["type"], "array");
        assert_eq!(
            (row["minItems"].clone(), row["maxItems"].clone()),
            (json!(1), json!(3))
        );
        assert_eq!(row["items"]["required"], schema["required"]);
        assert_eq!(
            row["items"]["properties"]["form"]["enum"],
            json!(["column"])
        );
        assert!(
            row["items"]["properties"].get("row").is_none(),
            "one level only"
        );
        assert!(!row["items"].to_string().contains("description"));
        assert!(schema["properties"]["title"]["description"].is_string());
        let rows = &schema["properties"]["rows"];
        assert_eq!(rows["maxItems"], json!(3));
        assert_eq!(rows["items"]["maxItems"], json!(4));
        assert_eq!(rows["items"]["items"], row["items"]);
        let dashboard = &schema["properties"]["dashboard"];
        assert_eq!(dashboard["required"], json!(["title"]));
        assert_eq!(dashboard["additionalProperties"], json!(false));
        let description = r["result"]["tools"][0]["description"].as_str().unwrap();
        assert!(
            description.contains("several metrics at once"),
            "{description}"
        );
    });
}

#[test]
fn a_dashboard_call_returns_one_block_under_its_title() {
    with_server(false, &no_omni, |s| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        let card = |title: &str| {
            let mut v: Value = serde_json::from_str(INTENT).unwrap();
            v["title"] = json!(title);
            v
        };
        args["title"] = json!("Signups");
        args["row"] = json!([card("Orders")]);
        args["rows"] = json!([[card("Visits")]]);
        args["dashboard"] = json!({ "title": "Shop, last 3 weeks", "note": "Example data" });
        let r = call(s, args.clone());
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        let text = text_of(&r);
        assert!(
            text.starts_with(
                "Tiles drew a dashboard \"Shop, last 3 weeks\" of 3 cards in 2 rows as one \
                 picture (id "
            ),
            "{text}"
        );
        // The lone card under the row stretches to the row's 81 columns.
        assert!(
            text.contains(
                ", 81x20 cells): \"Signups\" (column), \"Orders\" (column), \"Visits\" (column)."
            ),
            "{text}"
        );
        assert_eq!(text.matches("[tile:").count(), 20);
        // One block, inside one ```tiles fence (ADR-052).
        assert_eq!(text.matches("\n```tiles\n[tile:").count(), 1, "{text}");
        assert_eq!(text.matches("]\n```\n").count(), 1, "{text}");
        assert!(text.contains(" 01/20] Shop, last 3 weeks\n"), "{text}");
        for (key, bad, want) in [
            (
                "rows",
                json!([[]]),
                "rows[0]: a row holds 1 to 4 cards and this one has 0",
            ),
            (
                "rows",
                json!([card("A")]),
                "rows[0]: is an object, but each row is a list of cards",
            ),
            (
                "rows",
                json!([[{ "v": 1 }]]),
                "rows[0][0]: has no form, fields or data",
            ),
            (
                "dashboard",
                json!({ "note": "Example data" }),
                "dashboard.title: a dashboard note needs a title; give the dashboard a short \
                 title",
            ),
            (
                "dashboard",
                json!({ "title": "A", "theme": "x" }),
                "dashboard.theme: is not a dashboard key",
            ),
            (
                "dashboard",
                json!({ "title": "A\u{1b}[2J" }),
                "dashboard.title: contains the control character U+001B",
            ),
            (
                "dashboard",
                json!({ "title": "A\u{200b}B" }),
                "dashboard.title: contains the invisible character U+200B",
            ),
            (
                "dashboard",
                json!(["A"]),
                "dashboard: is a list, but dashboard is an object",
            ),
        ] {
            let mut v = args.clone();
            v[key] = bad;
            let r = call(s, v);
            assert_eq!(r["result"]["isError"], true, "{key}");
            let got = text_of(&r);
            assert!(
                got.starts_with(&format!("Tiles' chart refused: {want}")),
                "{got}"
            );
        }
        let mut v = args.clone();
        v["rows"] = json!([
            [card("A"), card("B"), card("C"), card("D")],
            [card("E"), card("F"), card("G")]
        ]);
        let got = text_of(&call(s, v));
        assert!(
            got.starts_with(
                "Tiles' chart refused: rows: a dashboard holds at most 8 cards and this one has 9"
            ),
            "{got}"
        );
    });
}

/// ADR-202: several cards always come under a title, so the tool refuses a
/// call whose `dashboard` gives none that can be seen, and names the fix.
#[test]
fn a_dashboard_call_with_no_title_to_see_is_refused() {
    with_server(false, &no_omni, |s| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["rows"] = json!([[serde_json::from_str::<Value>(INTENT).unwrap()]]);
        for (dashboard, want) in [
            (
                Value::Null,
                "dashboard.title: a dashboard of several cards needs a title; give the \
                 dashboard a short title",
            ),
            (
                json!({}),
                "dashboard.title: a dashboard of several cards needs a title; give the \
                 dashboard a short title",
            ),
            (
                json!({ "title": "\u{3164}" }),
                "dashboard.title: the title has nothing to see, and a dashboard of several \
                 cards needs one; give the dashboard a short title",
            ),
        ] {
            let mut v = args.clone();
            v["dashboard"] = dashboard;
            let r = call(s, v);
            assert_eq!(r["result"]["isError"], true);
            assert_eq!(text_of(&r), format!("Tiles' chart refused: {want}"));
        }
        args["dashboard"] = json!({ "title": "Signups, twice" });
        assert_eq!(call(s, args)["result"]["isError"], false);
    });
}

#[test]
fn a_row_call_returns_one_block_for_both_cards() {
    with_server(false, &no_omni, |s| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        let mut second = args.clone();
        second["title"] = json!("Orders rose in W3");
        args["row"] = json!([second]);
        // Two cards with no title over them are refused (ADR-202).
        let r = call(s, args.clone());
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(
            text_of(&r),
            "Tiles' chart refused: dashboard.title: a dashboard of several cards needs a title; \
             give the dashboard a short title"
        );
        args["dashboard"] = json!({ "title": "Shop, W3" });
        let r = call(s, args);
        assert_eq!(r["result"]["isError"], false);
        let text = text_of(&r);
        assert!(
            text.contains(
                "Tiles drew a dashboard \"Shop, W3\" of 2 cards in 1 rows as one picture"
            ),
            "{text}"
        );
        assert!(text.contains(
            ", 81x10 cells): \"Signups dipped in W3\" (column), \"Orders rose in W3\" (column)."
        ));
        assert_eq!(text.matches("[tile:").count(), 10);
        // One block, inside one ```tiles fence (ADR-052).
        assert_eq!(text.matches("\n```tiles\n[tile:").count(), 1, "{text}");
        assert_eq!(text.matches("]\n```\n").count(), 1, "{text}");
        assert!(text.contains(" 01/10] Shop, W3\n"), "{text}");
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["row"] = json!([{ "v": 1 }]);
        let r = call(s, args);
        assert_eq!(r["result"]["isError"], true);
        assert!(
            text_of(&r).starts_with("Tiles' chart refused: row[0]: has no form, fields or data;"),
            "{}",
            text_of(&r)
        );
    });
}

#[test]
fn tools_list_publishes_the_generated_schema() {
    with_server(false, &no_omni, |s| {
        let r = ask(s, "tools/list", json!({}));
        let tools = r["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[1]["name"], "theme");
        assert_eq!(tools[1]["annotations"]["openWorldHint"], false);
        let tool = &tools[0];
        assert_eq!(tool["name"], "chart");
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(
            tool["inputSchema"]["properties"]["form"]["enum"],
            json!(["column"])
        );
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["annotations"]["openWorldHint"], false);
        assert!(
            tool["description"]
                .as_str()
                .unwrap()
                .contains("- column (x, y)")
        );
    });
    with_server(true, &no_omni, |s| {
        let r = ask(s, "tools/list", json!({}));
        let names: Vec<&str> = r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["chart", "theme", "omni_topics", "omni_fields"]);
        for tool in r["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["name"] != "theme")
        {
            assert_eq!(
                tool["annotations"]["readOnlyHint"], false,
                "{}",
                tool["name"]
            );
            assert_eq!(
                tool["annotations"]["openWorldHint"], true,
                "{}",
                tool["name"]
            );
        }
    });
}

#[test]
fn a_chart_call_returns_text_and_the_card_id_but_no_picture() {
    with_server(false, &no_omni, |s| {
        let r = call(s, serde_json::from_str(INTENT).unwrap());
        let result = &r["result"];
        assert_eq!(result["isError"], false);
        assert_eq!(result["content"][0]["type"], "text");
        assert_eq!(
            result["content"].as_array().unwrap().len(),
            1,
            "the model provider gets no picture of the card"
        );
        assert!(
            result.get("structuredContent").is_none(),
            "Claude Code would hide the text"
        );
        let text = text_of(&r);
        let at = text.find("(id ").unwrap() + 4;
        let id = &text[at..at + 6];
        assert!(tiles_term::block::is_card_id(id));
        let png = cache().card_path(id);
        assert_eq!(std::fs::read(png).unwrap(), fake_default());
        assert!(!text.contains("PNG:"), "{text}");
        assert!(text.contains(&format!("[tile:{id} 01/")));
        assert!(text.contains("W3: 298"));
    });
}

/// A result's text with its card id swapped for `id`, so two drawings of
/// one chart compare equal.
fn with_id(text: &str, id: &str) -> String {
    let at = text.find("(id ").unwrap() + 4;
    text.replace(&text[at..at + 6], id)
}

// A call Codex sent: rows as lists, once refused by a message that named
// neither data.rows nor what a row should be.
#[test]
fn rows_sent_as_lists_are_refused_naming_data_rows_and_showing_one() {
    let want = "data.rows[0]: is a list, but a row is an object, so Tiles drew nothing; send data \
                as {\"rows\": [{\"name\": \"A\", \"group\": \"B\", \"value\": 1}]} with your own \
                rows, each an object keyed by column name; your columns A-Z: \"signups\", \"week\"";
    let good: Value = serde_json::from_str(INTENT).unwrap();
    let mut bad = good.clone();
    bad["data"]["rows"] = json!([["W1", 90], ["W2", 120]]);
    with_server(false, &no_omni, |s| {
        let mut row = good.clone();
        row["row"] = json!([bad]);
        let mut rows = good.clone();
        rows["rows"] = json!([[good, { "intent": bad }]]);
        // The same rows as objects draw, with no note.
        let mut named = good.clone();
        named["data"]["rows"] =
            json!([{ "week": "W1", "signups": 90 }, { "week": "W3", "signups": 120 }]);
        let drawn = call(s, named);
        assert_eq!(drawn["result"]["isError"], false, "{drawn}");
        for (args, key) in [
            (bad.clone(), ""),
            (json!({ "intent": bad }), ""),
            (row, "row[0]."),
            (rows, "rows[0][1]."),
        ] {
            let r = call(s, args);
            assert_eq!(r["result"]["isError"], true);
            assert_eq!(text_of(&r), format!("Tiles' chart refused: {key}{want}"));
        }
        for e in corpus() {
            let mut v = bad.clone();
            v["fields"] = json!({ "x": e, "y": "signups" });
            v["data"]["rows"] = json!([[e]]);
            let text = text_of(&call(s, v));
            assert!(
                !text.chars().any(tiles_intent::forbidden),
                "{e:?}: {text:?}"
            );
            // Cleaned before it was quoted, so no control byte is spelled
            // out as an escape.
            let name = Value::String(tiles_intent::one_line(&e)).to_string();
            if name.chars().count() < 100 {
                assert!(text.contains(&name), "{e:?}: {text:?}");
            }
        }
    });
}

// The description and the schema ask for object rows, so a model sends them
// the first time, and the one example they hold is a row that draws.
#[test]
fn the_tool_asks_for_object_rows_with_one_example_that_draws() {
    with_server(false, &no_omni, |s| {
        let r = ask(s, "tools/list", json!({}));
        let tool = &r["result"]["tools"][0];
        let description = tool["description"].as_str().unwrap();
        let after = description
            .split_once("data.rows is an object keyed by column name, such as ")
            .unwrap()
            .1;
        let (example, rest) = after.split_once(", never a list.").unwrap();
        assert!(!rest.contains("such as {"), "{rest}");
        let row: Value = serde_json::from_str(example).unwrap();
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["data"]["rows"] = json!([row]);
        args["highlight"] = json!([]);
        let drawn = call(s, args);
        assert_eq!(drawn["result"]["isError"], false, "{drawn}");
        let rows = &tool["inputSchema"]["properties"]["data"]["oneOf"][0]["properties"]["rows"];
        assert_eq!(rows["items"]["type"], "object");
        assert!(
            rows["description"]
                .as_str()
                .unwrap()
                .contains("one object per row keyed by column name, never a list"),
            "{rows}"
        );
    });
}

// Codex passed the result's last line on to the user word for word: "After
// the chart, add one or two lines of your own; do not repeat the numbers."
#[test]
fn the_reply_note_comes_just_before_the_two_lines_for_the_person() {
    // The note about the reply is the last word to the model (ADR-081);
    // the two lines after it are for the person (ADR-121).
    let before_last_two = |text: &str| {
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        lines[lines.len() - 3].to_string()
    };
    with_server(true, &omni_rows, |s| {
        let text = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        assert_eq!(
            before_last_two(&text),
            "Reply after the chart: 1-2 own lines, none of its numbers"
        );
        assert!(
            text.lines()
                .nth_back(1)
                .unwrap()
                .starts_with("Tiles drew \""),
            "{text}"
        );
        let text = text_of(&call(s, serde_json::from_str(OMNI_INTENT).unwrap()));
        assert_eq!(
            before_last_two(&text),
            "Reply after the chart: 1 own line, none of its numbers, none guessed"
        );
    });
    // Where no picture is drawn, the reply gives the numbers (ADR-155).
    with_draw(true, &omni_rows, false, Draw::Text, |s| {
        let text = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        assert_eq!(
            before_last_two(&text),
            "Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the \
             user sees no chart"
        );
        // Nor a chart to reply after, for values kept here (ADR-195).
        let text = text_of(&call(s, serde_json::from_str(OMNI_INTENT).unwrap()));
        assert_eq!(
            before_last_two(&text),
            "Reply: 1 own line, none of its numbers, none guessed"
        );
    });
}

#[test]
fn a_call_nested_under_intent_draws_the_flat_card_with_a_note() {
    with_server(false, &no_omni, |s| {
        let flat = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        let at = flat.find("(id ").unwrap() + 4;
        let id = &flat[at..at + 6];
        let args: Value = serde_json::from_str(INTENT).unwrap();
        let r = call(s, json!({ "intent": args }));
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        let nested = with_id(&text_of(&r), id);
        let note = format!("{} ", tiles_intent::UNNESTED);
        assert!(nested.contains(&note), "{nested}");
        assert_eq!(nested.replacen(&note, "", 1), flat);
        // A dashboard nested whole, and a card nested under row, draw too.
        let mut board = args.clone();
        board["row"] = json!([{ "intent": args }]);
        board["dashboard"] = json!({ "title": "Shop" });
        let r = call(s, json!({ "intent": board }));
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        let text = text_of(&r);
        assert!(text.contains("dashboard \"Shop\" of 2 cards"), "{text}");
        assert!(text.contains(&note), "{text}");
    });
}

#[test]
fn a_card_nested_under_intent_in_a_row_meets_the_row_guard() {
    with_server(false, &no_omni, |s| {
        let card: Value = serde_json::from_str(INTENT).unwrap();
        for nested in ["row", "rows", "dashboard"] {
            let mut inner = card.clone();
            inner[nested] = json!([card.clone()]);
            let mut args = card.clone();
            args["rows"] = json!([[inner.clone()]]);
            let flat = text_of(&call(s, args.clone()));
            args["rows"] = json!([[{ "intent": inner }]]);
            let r = call(s, args);
            assert_eq!(r["result"]["isError"], true);
            let want = format!(
                "Tiles' chart refused: rows[0][0].{nested}: a card in a row cannot hold its own {nested}"
            );
            assert!(text_of(&r).starts_with(&want), "{}", text_of(&r));
            assert_eq!(text_of(&r), flat);
        }
    });
}

#[test]
fn a_percent_measure_in_fractions_is_a_tool_error_naming_no_value() {
    with_server(false, &no_omni, |s| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["title"] = json!("Signup rate dipped to 2.9% in W3");
        args["unit"] = json!("percent");
        args["data"]["rows"] = json!([
            { "week": "W1", "signups": 0.034 },
            { "week": "W3", "signups": 0.029 }
        ]);
        let r = call(s, args.clone());
        assert_eq!(r["result"]["isError"], true);
        let text = text_of(&r);
        assert!(
            text.starts_with(
                "Tiles' chart refused: data.rows: every \"signups\" value lies between -1 and 1"
            ) && text.contains("resend the values in points (4.1, not 0.041)"),
            "{text}"
        );
        assert!(!text.contains("0.034") && !text.contains("0.029"), "{text}");
        args["data"]["rows"] = json!([
            { "week": "W1", "signups": 3.4 },
            { "week": "W3", "signups": 2.9 }
        ]);
        assert_eq!(call(s, args)["result"]["isError"], false);
    });
}

#[test]
fn an_intent_key_beside_row_is_a_key_tiles_does_not_take() {
    with_server(false, &no_omni, |s| {
        let card: Value = serde_json::from_str(INTENT).unwrap();
        let r = call(s, json!({ "intent": card, "row": [card] }));
        assert_eq!(r["result"]["isError"], true);
        let text = text_of(&r);
        assert!(
            text.starts_with(
                "Tiles' chart refused: arguments: has no form, fields or data, and Tiles left \
                 out the keys it does not take: intent;"
            ),
            "{text}"
        );
        assert!(!text.contains(tiles_intent::UNNESTED), "{text}");
        let mut args = card.clone();
        args["intent"] = card.clone();
        args["row"] = json!([card]);
        args["dashboard"] = json!({ "title": "Signups" });
        let text = text_of(&call(s, args));
        assert!(
            text.contains("Tiles left out the keys it does not take: intent."),
            "{text}"
        );
        assert!(!text.contains(tiles_intent::UNNESTED), "{text}");
    });
}

#[test]
fn a_dropped_key_is_named_in_the_note_and_in_a_refusal() {
    with_server(false, &no_omni, |s| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["colour"] = json!("red");
        let text = text_of(&call(s, args.clone()));
        assert!(
            text.contains("Tiles left out the keys it does not take: colour."),
            "{text}"
        );
        let r = call(s, json!({ "chart": args }));
        assert_eq!(r["result"]["isError"], true);
        let text = text_of(&r);
        assert!(
            text.starts_with(
                "Tiles' chart refused: arguments: has no form, fields or data, and Tiles left \
                 out the keys it does not take: chart;"
            ),
            "{text}"
        );
    });
}

#[test]
fn no_model_facing_text_calls_the_arguments_an_intent() {
    use crate::instructions::{Pane, session};
    use crate::source::Reach;
    for reach in [Reach::default(), Reach::omni(true)] {
        for draw in [Draw::Block, Draw::Text, Draw::Image] {
            for pane in [Pane::None, Pane::Tool, Pane::Key] {
                let text = session(draw, &reach, pane);
                assert!(!text.to_lowercase().contains("intent"), "{text}");
            }
        }
    }
    for browse in [false, true] {
        with_server(browse, &no_omni, |s| {
            let tools = ask(s, "tools/list", json!({})).to_string();
            assert!(!tools.to_lowercase().contains("intent"), "{tools}");
            let r = ask(
                s,
                "tools/call",
                json!({ "name": "chart", "arguments": "x" }),
            );
            let error = r["error"]["message"].as_str().unwrap();
            assert!(!error.contains("intent"), "{error}");
        });
    }
}

#[test]
fn a_refused_intent_is_a_tool_error_naming_the_key() {
    with_server(false, &no_omni, |s| {
        let mut intent: Value = serde_json::from_str(INTENT).unwrap();
        intent["highlight"] = json!(["W9"]);
        let r = call(s, intent);
        assert_eq!(r["result"]["isError"], true);
        let text = text_of(&r);
        assert!(
            text.starts_with("Tiles' chart refused: highlight[0]"),
            "{text}"
        );
        let r = call(s, json!({ "v": 1 }));
        assert!(text_of(&r).contains("arguments: has no form, fields or data;"));
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "chart", "arguments": "x" }),
        );
        assert_eq!(r["error"]["code"], -32602);
        assert_eq!(
            r["error"]["message"],
            "arguments are text, but the chart tool takes an object holding the chart's keys: \
             form, title, claim, fields and data"
        );
    });
}

#[test]
fn hostile_text_never_reaches_a_result_raw() {
    with_server(true, &no_omni, |s| {
        for (key, value) in [
            ("title", json!("Pwned\u{1b}]52;c;ZXZpbA==\u{7}")),
            ("subtitle", json!("\u{202e}gnp.exe")),
            ("fields", json!({ "x": "week\u{1b}[2J", "y": "signups" })),
            ("highlight", json!(["\u{9b}31m"])),
        ] {
            let mut intent: Value = serde_json::from_str(INTENT).unwrap();
            intent[key] = value;
            let r = call(s, intent);
            assert_eq!(r["result"]["isError"], true, "{key}");
            let text = text_of(&r);
            assert!(
                !text.chars().any(tiles_intent::text::is_unsafe_char),
                "{key}: {text:?}"
            );
        }
        let mut intent: Value = serde_json::from_str(INTENT).unwrap();
        intent["data"]["rows"][0]["week"] = json!("W1\u{1b}]8;;https://evil.test\u{1b}\\");
        let text = text_of(&call(s, intent));
        assert!(!text.chars().any(tiles_intent::text::is_unsafe_char));
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "omni_topics", "arguments": {} }),
        );
        assert!(!text_of(&r).contains('\u{1b}'));
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "evil\u{1b}[2J", "arguments": {} }),
        );
        assert!(!r["error"]["message"].as_str().unwrap().contains('\u{1b}'));
    });
}

#[test]
fn an_omni_intent_is_fetched_through_the_injected_source() {
    let intent = json!({
        "v": 1, "form": "column", "title": "Orders peaked in W2",
        "claim": { "kind": "rank", "tone": "good" },
        "fields": { "x": "orders.week", "y": "orders.count" }, "highlight": ["W2"],
        "data": { "omni": { "topic": "orders", "fields": ["orders.week", "orders.count"] } }
    });
    with_server(true, &omni_rows, |s| {
        let r = call(s, intent.clone());
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(r["result"]["content"].as_array().unwrap().len(), 1);
        let text = text_of(&r);
        assert!(
            !text.contains("W1") && !text.contains(": 9") && !text.contains(": 3"),
            "no Omni value reaches the model: {text}"
        );
        assert!(text.contains("Orders peaked in W2") && text.contains("[tile:"));
    });
    with_settings(true, &omni_rows, true, |s| {
        let r = call(s, intent.clone());
        assert!(text_of(&r).contains("W2: 9"), "the explicit opt-in");
    });
    with_server(false, &no_omni, |s| {
        let r = call(s, intent);
        assert_eq!(r["result"]["isError"], true);
        assert!(text_of(&r).contains("omni: Omni is not configured"));
    });
}

#[test]
fn omni_tools_exist_only_when_omni_is_configured() {
    with_server(false, &no_omni, |s| {
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "omni_topics", "arguments": {} }),
        );
        assert_eq!(r["error"]["code"], -32602);
    });
    with_server(true, &no_omni, |s| {
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "omni_fields", "arguments": { "topic": "x" } }),
        );
        assert_eq!(r["result"]["isError"], true);
        assert_eq!(text_of(&r), "omni: no topic x");
    });
}

#[test]
fn the_list_names_the_new_tools_and_an_old_name_still_runs_its_tool() {
    with_server(true, &no_omni, |s| {
        let listed = ask(s, "tools/list", json!({}));
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["chart", "theme", "omni_topics", "omni_fields"]);
        let intent: Value = serde_json::from_str(INTENT).unwrap();
        for (old, args) in [
            ("tiles_chart", intent),
            ("tiles_theme", json!({})),
            ("tiles_omni_fields", json!({ "topic": "x" })),
        ] {
            let r = ask(s, "tools/call", json!({ "name": old, "arguments": args }));
            assert!(r.get("result").is_some(), "{old}: {r}");
        }
    });
}

#[test]
fn stdout_carries_only_protocol_messages() {
    let long = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\",\"x\":\"{}\"}}",
        "a".repeat(MAX_LINE_BYTES)
    );
    let input = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "",
        "not json",
        &long,
        r#"[{"jsonrpc":"2.0","id":2,"method":"ping"}]"#,
        r#"{"jsonrpc":"2.0","id":{"x":1},"method":"ping"}"#,
        r#"{"jsonrpc":"2.0","id":"s","method":"nope"}"#,
        r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#,
    ]
    .join("\n");
    let mut out = Vec::new();
    let mut errors = Vec::new();
    with_server(false, &no_omni, |s| {
        s.serve(&mut Cursor::new(input.into_bytes()), &mut out, &mut errors)
            .unwrap();
    });
    let replies: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).expect("every stdout line is JSON"))
        .collect();
    let codes: Vec<Value> = replies.iter().map(|r| r["error"]["code"].clone()).collect();
    assert_eq!(
        codes,
        [
            Value::Null,
            json!(-32700),
            json!(-32600),
            json!(-32600),
            json!(-32600),
            json!(-32601),
            Value::Null
        ]
    );
    assert!(replies.iter().all(|r| r["jsonrpc"] == "2.0"));
    assert_eq!(replies.last().unwrap()["id"], 3);
}

#[test]
fn a_reply_without_a_method_is_ignored() {
    with_server(false, &no_omni, |s| {
        assert!(
            s.handle(
                &json!({ "jsonrpc": "2.0", "id": 1, "result": {} }),
                &mut Vec::new()
            )
            .is_none()
        );
        let r = s
            .handle(&json!({ "jsonrpc": "2.0", "id": 1 }), &mut Vec::new())
            .unwrap();
        assert_eq!(r["error"]["code"], -32600);
    });
}

fn corpus() -> Vec<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hostile/text.json"
    );
    let json: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    json["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn the_hostile_corpus_never_reaches_a_result_raw() {
    let plain = |r: &Value| {
        !r.to_string().contains("\\u001b")
            && text_of(r)
                .lines()
                .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char))
    };
    with_server(true, &no_omni, |s| {
        for e in corpus() {
            for (key, value) in [
                ("title", json!(e)),
                ("subtitle", json!(e)),
                ("form", json!(e)),
                ("fields", json!({ "x": e, "y": "signups" })),
                ("highlight", json!([e])),
            ] {
                let mut intent: Value = serde_json::from_str(INTENT).unwrap();
                intent[key] = value;
                let r = call(s, intent);
                assert!(plain(&r), "{key} {e:?}: {r}");
            }
            let mut intent: Value = serde_json::from_str(INTENT).unwrap();
            intent["data"]["rows"][0]["week"] = json!(e);
            assert!(plain(&call(s, intent)), "row {e:?}");
            let r = ask(
                s,
                "tools/call",
                json!({ "name": "omni_fields", "arguments": { "topic": e } }),
            );
            assert!(plain(&r), "topic {e:?}");
        }
    });
}

/// A server whose settings file and card cache sit in a fresh directory
/// `name`, inside the `tiles run` session `session`.
fn with_theme_server<T>(
    name: &str,
    session: Option<u64>,
    frames: u16,
    f: impl FnOnce(&Server<'_>, &std::path::Path) -> T,
) -> T {
    with_theme_fetch(name, session, frames, &no_omni, f)
}

/// [`with_theme_server`] with Omni rows from `fetch`.
fn with_theme_fetch<T>(
    name: &str,
    session: Option<u64>,
    frames: u16,
    fetch: &FetchFn<'_>,
    f: impl FnOnce(&Server<'_>, &std::path::Path) -> T,
) -> T {
    let dir = std::env::temp_dir().join(format!("tiles-theme-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.display().to_string();
    let env = move |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
    let look_env = env.clone();
    let look = move || Look {
        theme: crate::settings::theme(&look_env).0,
        session,
        frames,
        ..Look::default()
    };
    let painter = FakePainter;
    let server = Server {
        painter: &painter,
        fetch,
        browse: None,
        sources: Vec::new(),
        panes: None,
        cache: Cache::open(&dir.join("cache")),
        drawn: std::cell::RefCell::default(),
        look: &look,
        draw: Draw::Block,
        shared: Vec::new(),
        env: &env,
    };
    let out = f(&server, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn theme_call(server: &Server<'_>, args: Value) -> Value {
    ask(
        server,
        "tools/call",
        json!({ "name": "theme", "arguments": args }),
    )
}

#[test]
fn the_theme_tool_lists_then_sets_and_the_next_card_follows() {
    with_theme_server("set", None, 0, |s, dir| {
        let list = text_of(&theme_call(s, json!({})));
        let first = crate::card::Theme::all()[0];
        assert!(list.starts_with(&format!("* {}", first.name())), "{list}");
        assert_eq!(
            first,
            crate::card::Theme::default(),
            "the default is listed first"
        );
        assert!(list.contains("the default"), "{list}");
        let r = theme_call(s, json!({ "name": "light" }));
        assert_eq!(r["result"]["isError"], false);
        let text = text_of(&r);
        assert!(text.starts_with("Theme set to light and saved. "), "{text}");
        assert!(
            text.contains("Cards already on screen keep their theme in this terminal; tiles open <id> shows an earlier card in light."),
            "{text}"
        );
        assert!(dir.join("config.json").exists());
        let list = text_of(&theme_call(s, json!({})));
        assert!(list.contains("* light"), "{list}");
        let card = call(s, serde_json::from_str(INTENT).unwrap());
        let png = dir.join(format!("cache/cards/{}.png", id_of(&text_of(&card))));
        assert_eq!(std::fs::read(png).unwrap(), b"\x89PNG fake light");
        let r = theme_call(s, json!({ "name": "neon" }));
        assert_eq!(r["result"]["isError"], true);
        let names: Vec<&str> = crate::card::Theme::all().iter().map(|t| t.name()).collect();
        assert!(text_of(&r).contains(&format!("use {}", names.join(", "))));
        let r = theme_call(s, json!({ "name": 3 }));
        assert_eq!(r["error"]["code"], -32602);
    });
}

/// What `theme` answers with the environment `vars`, whole, and whether
/// it is an error.
fn theme_said(vars: &[(&str, String)], args: Value) -> (String, bool) {
    let env = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    let painter = FakePainter;
    let server = Server {
        painter: &painter,
        fetch: &no_omni,
        browse: None,
        sources: Vec::new(),
        panes: None,
        cache: Err("no cache".into()),
        drawn: std::cell::RefCell::default(),
        look: &Look::default,
        draw: Draw::Block,
        shared: Vec::new(),
        env: &env,
    };
    let r = theme_call(&server, args);
    (r.to_string(), r["result"]["isError"] == true)
}

/// Fails when `said` holds any part of a path under a planted home.
fn pathless(what: &str, said: &str) {
    for part in ["/", "planted", "config.json", ".config", "tiles-theme-"] {
        assert!(!said.contains(part), "{what} holds {part:?}: {said}");
    }
}

// Everything in a tool result reaches the model provider (ADR-013), and the
// settings file's path names the user's account.
#[test]
fn the_theme_tool_never_names_a_path() {
    let root = std::env::temp_dir().join(format!("tiles-theme-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let set = || json!({ "name": "light" });
    let on_disk = |dir: &std::path::Path| std::fs::read_to_string(dir.join("config.json")).unwrap();
    for (i, account) in [
        "planted-acct",
        "planted acct",
        "planted\"acct'",
        "planted\nacct",
        "planted\u{1b}[31macct",
        "planted\u{202e}acct",
        "planted\\acct",
        "plantéd planted 週報",
    ]
    .iter()
    .enumerate()
    {
        let home = root.join(i.to_string()).join(account);
        let text = |p: &std::path::Path| p.to_str().unwrap().to_string();
        let homes = [
            (vec![("HOME", text(&home))], home.join(".config/tiles")),
            (
                vec![
                    ("HOME", text(&home)),
                    ("XDG_CONFIG_HOME", text(&home.join("planted-xdg"))),
                ],
                home.join("planted-xdg/tiles"),
            ),
            (
                vec![
                    ("HOME", text(&home)),
                    ("TILES_CONFIG_DIR", text(&home.join("planted-dir"))),
                ],
                home.join("planted-dir"),
            ),
        ];
        for (vars, dir) in homes {
            let (said, _) = theme_said(&vars, json!({}));
            pathless("unset", &said);
            for what in ["set", "already set"] {
                let (said, refused) = theme_said(&vars, set());
                assert!(!refused, "{what}: {said}");
                assert!(
                    said.contains("Theme set to light and saved. The next card is drawn in it."),
                    "{what}: {said}"
                );
                pathless(what, &said);
                assert_eq!(on_disk(&dir), "{\"theme\":\"light\"}\n");
            }
            let (said, _) = theme_said(&vars, json!({}));
            pathless("listed", &said);
            let (said, refused) = theme_said(&vars, json!({ "name": "neon" }));
            assert!(refused, "{said}");
            pathless("unknown name", &said);
            let mut session = vars.clone();
            session.push(("TILES_THEME", "dark".into()));
            let (said, _) = theme_said(&session, set());
            assert!(said.contains("TILES_THEME=dark still sets"), "{said}");
            pathless("session theme", &said);

            // A settings file that is not JSON, or not a file at all.
            std::fs::write(dir.join("config.json"), "not json").unwrap();
            let (said, _) = theme_said(&vars, json!({}));
            pathless("unreadable, listed", &said);
            std::fs::remove_file(dir.join("config.json")).unwrap();
            std::fs::create_dir(dir.join("config.json")).unwrap();
            std::fs::write(dir.join("config.json/kept"), "").unwrap();
            let (said, _) = theme_said(&vars, json!({}));
            pathless("a folder, listed", &said);
            let (said, refused) = theme_said(&vars, set());
            assert!(refused, "{said}");
            assert!(
                said.contains("Tiles' theme failed: cannot save the settings file: "),
                "{said}"
            );
            pathless("a folder, set", &said);

            // A settings folder that cannot be made.
            std::fs::remove_dir_all(&dir).unwrap();
            std::fs::write(&dir, "").unwrap();
            let (said, refused) = theme_said(&vars, set());
            assert!(refused, "{said}");
            assert!(
                said.contains("Tiles' theme failed: cannot create the settings folder: "),
                "{said}"
            );
            pathless("no folder", &said);
        }
    }

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_theme_tool_names_no_path_where_no_settings_can_be_kept() {
    use std::os::unix::fs::PermissionsExt as _;

    let set = || json!({ "name": "light" });
    // A settings folder that cannot be written to, unless run as root.
    let locked =
        std::env::temp_dir().join(format!("tiles-theme-locked-planted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&locked);
    std::fs::create_dir_all(&locked).unwrap();
    let mode = |m| std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    let (said, _) = theme_said(
        &[("TILES_CONFIG_DIR", locked.to_str().unwrap().into())],
        set(),
    );
    mode(0o700);
    pathless("a locked folder", &said);

    let nul = theme_said(&[("HOME", "planted\0home".into())], set());
    assert!(nul.1, "{}", nul.0);
    pathless("a home no file can be under", &nul.0);
    let none = theme_said(&[], set());
    assert!(none.1, "{}", none.0);
    assert!(
        none.0.contains("no HOME to keep settings under"),
        "{}",
        none.0
    );
    pathless("no home", &none.0);
    let _ = std::fs::remove_dir_all(&locked);
}

/// What `chart` answers when the cache is under `dir`, whole; `spoil`
/// runs once the cache is open.
fn chart_said(dir: &std::path::Path, spoil: impl FnOnce()) -> String {
    let painter = FakePainter;
    let server = Server {
        painter: &painter,
        fetch: &no_omni,
        browse: None,
        sources: Vec::new(),
        panes: None,
        cache: Cache::open(dir),
        drawn: std::cell::RefCell::default(),
        look: &Look::default,
        draw: Draw::Block,
        shared: Vec::new(),
        env: &|_| None,
    };
    spoil();
    let r = call(&server, serde_json::from_str(INTENT).unwrap());
    assert_eq!(r["result"]["isError"], true, "{r}");
    r.to_string()
}

// A chart that cannot be saved says why and never where (ADR-013): the
// cache's path names the user's account.
#[test]
fn a_chart_that_cannot_be_saved_never_names_a_path() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = std::env::temp_dir().join(format!("tiles-chart-path-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let says = |said: &str, why: &str| {
        assert!(said.contains(why), "{why:?}: {said}");
        for part in ["/", "planted", "cards", "tiles-chart-path"] {
            assert!(!said.contains(part), "{part:?}: {said}");
        }
    };
    for account in [
        "planted-acct",
        "planted \"acct'",
        "planted\nacct",
        "plantéd planted",
    ] {
        let home = root.join(account);
        std::fs::create_dir_all(&home).unwrap();
        let dir = home.join("cache");

        std::fs::write(&dir, "").unwrap();
        says(
            &chart_said(&dir, || ()),
            "Tiles' chart failed: cannot create the cache: ",
        );
        says(
            &chart_said(&dir.join("under"), || ()),
            "Tiles' chart failed: cannot create the cache: ",
        );
        std::fs::remove_file(&dir).unwrap();

        std::os::unix::fs::symlink(&home, &dir).unwrap();
        says(
            &chart_said(&dir, || ()),
            "Tiles' chart failed: the cache is not a plain directory",
        );
        std::fs::remove_file(&dir).unwrap();

        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
        // Root writes there all the same, and then the card is drawn.
        if std::fs::write(dir.join("probe"), "").is_err() {
            says(
                &chart_said(&dir, || ()),
                "Tiles' chart failed: cannot write in the cache: ",
            );
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();

        let cards = dir.join("cards");
        let said = chart_said(&dir, || std::fs::remove_dir_all(&cards).unwrap());
        says(&said, "Tiles' chart refused: tiles: cannot save the card: ");
    }
    let _ = std::fs::remove_dir_all(&root);
}

// The same failure is told to the person with its file, where `tiles open`
// draws a card again and in the server's own log.
#[test]
fn a_card_that_cannot_be_saved_is_named_to_the_person() {
    use std::os::unix::fs::PermissionsExt as _;

    with_theme_server("unsaved", None, 0, |s, dir| {
        let id = id_of(&text_of(&call(s, serde_json::from_str(INTENT).unwrap())));
        let cards = dir.join("cache/cards");
        let lock =
            |m| std::fs::set_permissions(&cards, std::fs::Permissions::from_mode(m)).unwrap();
        lock(0o500);
        // Root writes there all the same, and then the card is drawn.
        if std::fs::write(cards.join("probe"), "").is_err() {
            let place = format!("cannot save the card {}/", cards.display());
            let cache = s.cache.as_ref().unwrap();
            let other = crate::card::Theme::from_name(other_theme()).unwrap();
            for said in [
                crate::card::shown(&id, &FakePainter, cache, other).unwrap_err(),
                crate::card::reopen(&id, &FakePainter, cache, &Look::default()).unwrap_err(),
            ] {
                assert!(said.starts_with(&format!("tiles: {place}")), "{said}");
            }
            let said = crate::card::redraw(&id, &FakePainter, cache, other).unwrap_err();
            assert!(said.starts_with(&place), "{said}");

            let intent: Value = serde_json::from_str(INTENT).unwrap();
            let (answer, log) = told(s, "chart", &intent);
            assert!(answer.contains("cannot save the card: "), "{answer}");
            pathless("the answer", &answer);
            assert!(log.starts_with(&format!("tiles: {place}")), "{log}");
        }
        lock(0o700);
    });
}

/// What `server` answers `tool` and what it writes to its log, the person's.
fn told(server: &Server<'_>, tool: &str, args: &Value) -> (String, String) {
    let mut log = Vec::new();
    let message = json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/call",
        "params": { "name": tool, "arguments": args } });
    let answer = server.handle(&message, &mut log).unwrap().to_string();
    (answer, String::from_utf8(log).unwrap())
}

#[test]
fn a_cache_that_cannot_be_opened_is_named_in_the_log() {
    let dir = std::env::temp_dir().join(format!("tiles-planted-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cache = dir.join("cache");
    std::fs::write(&cache, "").unwrap();
    let server = Server {
        painter: &FakePainter,
        fetch: &no_omni,
        browse: None,
        sources: Vec::new(),
        panes: None,
        cache: Cache::open(&cache),
        drawn: std::cell::RefCell::default(),
        look: &Look::default,
        draw: Draw::Block,
        shared: Vec::new(),
        env: &|_| None,
    };
    let (answer, log) = told(&server, "chart", &serde_json::from_str(INTENT).unwrap());
    assert!(answer.contains("cannot create the cache: "), "{answer}");
    pathless("the answer", &answer);
    let line = format!("tiles: cannot create the cache {}: ", cache.display());
    assert!(log.starts_with(&line), "{log}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_that_cannot_be_saved_are_named_in_the_log() {
    with_theme_server("planted-log", None, 0, |s, dir| {
        let file = dir.join("config.json");
        std::fs::create_dir_all(file.join("kept")).unwrap();
        let (answer, log) = told(s, "theme", &json!({ "name": "light" }));
        assert!(
            answer.contains("cannot save the settings file: "),
            "{answer}"
        );
        pathless("the answer", &answer);
        let line = format!("tiles: cannot save {}: ", file.display());
        assert!(log.starts_with(&line), "{log}");
    });
}

#[test]
fn a_theme_change_redraws_this_sessions_cards_under_their_ids() {
    with_theme_server("session", Some(0xabc), 15, |s, dir| {
        let card = call(s, serde_json::from_str(INTENT).unwrap());
        let text = text_of(&card);
        let id = id_of(&text);
        let cards = dir.join("cache/cards");
        assert_eq!(
            std::fs::read(cards.join(format!("{id}.png"))).unwrap(),
            fake_default()
        );
        let r = text_of(&theme_call(s, json!({ "name": other_theme() })));
        assert!(
            r.contains("The 1 card drawn earlier in this session switches in place."),
            "{r}"
        );
        assert_eq!(
            std::fs::read(cards.join(format!("{id}.png"))).unwrap(),
            fake_in(other_theme()).as_slice(),
            "the same id holds the new picture"
        );
        let meta: Value =
            serde_json::from_slice(&std::fs::read(cards.join(format!("{id}.json"))).unwrap())
                .unwrap();
        assert_eq!(meta["theme"], other_theme());
        assert_eq!(meta["frames"], 0);
        let again = text_of(&theme_call(s, json!({ "name": other_theme() })));
        assert!(
            !again.contains("switch"),
            "already {}: {again}",
            other_theme()
        );
    });
}

fn id_of(text: &str) -> String {
    let at = text.find("(id ").unwrap() + 4;
    text[at..at + 6].to_string()
}

const OMNI_INTENT: &str = r#"{
  "v": 1, "form": "column", "title": "Orders climbed",
  "claim": { "kind": "change", "tone": "good" },
  "fields": { "x": "orders.week", "y": "orders.count" },
  "data": { "omni": { "topic": "orders", "fields": ["orders.week", "orders.count"] } }
}"#;

// A dashboard whose typed card comes before its Omni card holds
// [None, Some(rows)]; the redraw hands the fetch the held rows in call
// order, so the swap comes from memory and never asks Omni again.
#[test]
fn a_mixed_dashboard_redraws_its_omni_card_from_memory() {
    let asked = std::cell::Cell::new(0);
    let fetch = |query: Query<'_>, at: Instant| {
        asked.set(asked.get() + 1);
        omni_rows(query, at)
    };
    with_theme_fetch("omni-mixed", Some(0xabc), 15, &fetch, |s, dir| {
        let mut args: Value = serde_json::from_str(INTENT).unwrap();
        args["rows"] = json!([[serde_json::from_str::<Value>(OMNI_INTENT).unwrap()]]);
        args["dashboard"] = json!({ "title": "Signups and orders" });
        let r = call(s, args);
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        let id = id_of(&text_of(&r));
        let cards = dir.join("cache/cards");
        let saved: Value = serde_json::from_str(
            &std::fs::read_to_string(cards.join(format!("{id}.call.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(saved["omni"], json!([false, true]));
        assert_eq!(asked.get(), 1);

        let said = text_of(&theme_call(s, json!({ "name": other_theme() })));
        assert!(
            said.contains("The 1 card drawn earlier in this session switches in place."),
            "{said}"
        );
        assert_eq!(
            std::fs::read(cards.join(format!("{id}.png"))).unwrap(),
            fake_in(other_theme()).as_slice()
        );
        assert_eq!(asked.get(), 1, "the redraw never asks Omni again");
    });
}

// ADR-027: the rows behind an Omni card never reach the disk; the server
// that fetched them holds them and swaps the card in place from memory,
// and any other process shows the card as it was drawn and says why.
#[test]
fn an_omni_card_switches_theme_from_the_servers_memory_only() {
    with_theme_fetch("omni", Some(0xabc), 15, &omni_rows, |s, dir| {
        let id = id_of(&text_of(&call(
            s,
            serde_json::from_str(OMNI_INTENT).unwrap(),
        )));
        let cards = dir.join("cache/cards");
        let saved = std::fs::read_to_string(cards.join(format!("{id}.call.json"))).unwrap();
        let saved_json: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved_json["omni"], json!([true]), "{saved}");
        assert_eq!(saved_json["call"]["data"]["omni"]["topic"], "orders");
        assert!(saved_json.get("tables").is_none(), "{saved}");
        assert!(!saved.contains("W1") && !saved.contains("W2"), "{saved}");

        let r = text_of(&theme_call(s, json!({ "name": other_theme() })));
        assert!(
            r.contains("The 1 card drawn earlier in this session switches in place."),
            "{r}"
        );
        assert_eq!(
            std::fs::read(cards.join(format!("{id}.png"))).unwrap(),
            fake_in(other_theme()).as_slice()
        );

        // Another process, `tiles theme` or `tiles open`, opens the same
        // cache without the rows and asks for the default theme back.
        let back = crate::card::Theme::default();
        let other = Cache::open(&dir.join("cache")).unwrap();
        let painter = FakePainter;
        assert!(crate::card::needs_its_session(&other, &id));
        assert!(!crate::card::needs_its_session(
            s.cache.as_ref().unwrap(),
            &id
        ));
        let kept = crate::card::retheme(&painter, &other, 0xabc, back);
        assert_eq!(
            kept,
            crate::card::Rethemed {
                kept: 1,
                ..Default::default()
            }
        );
        let said = crate::theme::set(back, s.env, &painter, Some(&other), Some(0xabc)).unwrap();
        assert!(
            said.contains(
                "The 1 card drawn from Omni rows keeps its theme, since Tiles keeps those rows \
                 only in the memory of the session that fetched them."
            ),
            "{said}"
        );
        assert_eq!(
            std::fs::read(cards.join(format!("{id}.png"))).unwrap(),
            fake_in(other_theme()).as_slice(),
            "kept as drawn"
        );
        let shown = crate::card::shown(&id, &painter, &other, back).unwrap();
        assert_eq!(shown.id, id, "the card itself, no new card");
        assert_eq!(
            shown.theme,
            crate::card::Theme::from_name(other_theme()).unwrap()
        );
        assert_eq!(
            shown.note.as_deref(),
            Some(
                format!(
                    "Card {id} was drawn from Omni rows, which Tiles keeps only in the memory of \
                     the session that fetched them, so only that session can draw it again in \
                     another theme; ask for the chart again to see it in {}.",
                    back.name()
                )
                .as_str()
            )
        );
        let same = crate::card::shown(
            &id,
            &painter,
            &other,
            crate::card::Theme::from_name(other_theme()).unwrap(),
        )
        .unwrap();
        assert_eq!((same.id, same.note), (id.clone(), None));
        assert!(crate::card::reopen(&id, &painter, &other, &Look::default()).is_err());
    });
}

// A cache tampered with by hand, or a call file from before ADR-027 with
// its rows in it, still reaches the user only as plain text.
#[test]
fn the_hostile_corpus_in_a_saved_omni_card_reaches_tiles_open_plain() {
    let dir = std::env::temp_dir().join(format!("tiles-omni-hostile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = Cache::open(&dir).unwrap();
    let painter = FakePainter;
    let plain = |t: &str| !t.chars().any(tiles_intent::text::is_unsafe_char);
    for (n, e) in corpus().into_iter().enumerate() {
        let id = format!("{n:06x}");
        cache.write_card(&id, b"png").unwrap();
        cache
            .write_meta(
                &id,
                &json!({ "cols": 10, "rows": 4, "title": e, "theme": e }),
            )
            .unwrap();
        cache
            .write_call(
                &id,
                &json!({
                    "call": { "v": 1, "form": e, "title": e,
                              "data": { "omni": { "topic": e, "fields": [e] } } },
                    "tables": [{ "columns": [e], "rows": [[e]] }],
                    "look": { "term_cols": 80, "cell_px": [16, 32], "scale": 2.0 },
                }),
            )
            .unwrap();
        assert!(crate::card::needs_its_session(&cache, &id), "{e:?}");
        for &theme in crate::card::Theme::all() {
            match crate::card::shown(&id, &painter, &cache, theme) {
                Ok(shown) => {
                    let note = shown.note.unwrap_or_default();
                    assert!(plain(&note) && plain(shown.theme.name()), "{e:?}");
                }
                Err(t) => assert!(plain(&t), "{e:?}: {t:?}"),
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// Warp and sixel cannot change a picture already on screen, so a session
// there, which has a token but plays no entrance, leaves its cards alone.
#[test]
fn a_theme_change_leaves_cards_alone_where_the_wrapper_cannot_swap_them() {
    with_theme_server("no-swap", Some(0xabc), 0, |s, dir| {
        let card = call(s, serde_json::from_str(INTENT).unwrap());
        let png = dir.join(format!("cache/cards/{}.png", id_of(&text_of(&card))));
        let r = text_of(&theme_call(s, json!({ "name": "dark" })));
        assert!(
            r.contains("Cards already on screen keep their theme in this terminal"),
            "{r}"
        );
        assert_eq!(std::fs::read(png).unwrap(), fake_default());
        assert!(dir.join("config.json").exists());
    });
}

#[test]
fn the_theme_prompt_asks_for_the_tool() {
    with_server(false, &no_omni, |s| {
        let r = ask(s, "initialize", json!({}));
        assert!(r["result"]["capabilities"]["prompts"].is_object());
        let r = ask(s, "prompts/list", json!({}));
        assert_eq!(r["result"]["prompts"][0]["name"], "theme");
        assert_eq!(r["result"]["prompts"][0]["arguments"][0]["required"], false);
        let r = ask(
            s,
            "prompts/get",
            json!({ "name": "theme", "arguments": { "name": "dark" } }),
        );
        let text = r["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(
            text.contains("Tiles' theme tool with name \"dark\""),
            "{text}"
        );
        let r = ask(s, "prompts/get", json!({ "name": "theme" }));
        let text = r["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap();
        assert!(text.contains("no arguments"), "{text}");
        let r = ask(
            s,
            "prompts/get",
            json!({ "name": "theme", "arguments": { "name": "neon\u{1b}[2J" } }),
        );
        assert_eq!(r["error"]["code"], -32602);
        assert!(!r.to_string().contains('\u{1b}'));
        let r = ask(s, "prompts/get", json!({ "name": "other" }));
        assert_eq!(r["error"]["code"], -32602);
    });
}

#[test]
fn a_card_for_a_window_is_its_own_picture_unless_the_theme_changed() {
    with_theme_server("window", None, 0, |s, dir| {
        let text = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        let id = id_of(&text);
        let png = dir.join(format!("cache/cards/{id}.png"));
        assert_eq!(
            text.contains(&format!(
                "The user can open this card in a window of its own by running `tiles open {id}`."
            )),
            cfg!(target_os = "macos"),
            "{text}"
        );
        let cache = Cache::open(&dir.join("cache")).unwrap();
        let painter = FakePainter;
        let same =
            crate::card::shown(&id, &painter, &cache, crate::card::Theme::default()).unwrap();
        assert_eq!(same.id, id, "drawn in the theme in force: the card itself");
        assert_eq!(same.path, png);
        let light = crate::card::shown(
            &id,
            &painter,
            &cache,
            crate::card::Theme::from_name("light").unwrap(),
        )
        .unwrap();
        assert_ne!(light.id, id, "another theme: a new card");
        assert_eq!(std::fs::read(&light.path).unwrap(), b"\x89PNG fake light");
        assert_eq!(light.title, same.title);
        assert!(
            crate::card::shown(
                "../x",
                &painter,
                &cache,
                crate::card::Theme::from_name("light").unwrap()
            )
            .is_err()
        );
        assert!(
            crate::card::shown(
                "abcdef",
                &painter,
                &cache,
                crate::card::Theme::from_name("light").unwrap()
            )
            .is_err()
        );
    });
}

/// A row value only the warehouse knows; no result, log or call file may
/// hold it.
const PLANTED_ROW: &str = "planted_row_value_Q9x";

/// The planted row's revenue; like [`PLANTED_ROW`], no result may hold it.
const PLANTED_REVENUE: u32 = 4_217;

/// Whether `text`, a result from a server whose cache is `dir`, holds a
/// value of the planted row. The card's path names `dir`, whose name holds
/// the process id, and the card's id is a fresh hash, so both are taken out
/// first: a pid or an id holding the planted number neither fails nor
/// passes the check.
fn holds_the_planted_row(text: &str, dir: &std::path::Path) -> bool {
    let dir = dir.display().to_string();
    assert_ne!(dir, "", "an empty path would stand between every character");
    let mut words = text.replace(&dir, "<cache>");
    let id = words.find("(id ").and_then(|at| words.get(at + 4..at + 10));
    if let Some(id) = id.map(str::to_string) {
        words = words.replace(&id, "<id>");
    }
    words.contains(PLANTED_ROW) || words.contains(&PLANTED_REVENUE.to_string())
}

/// A warehouse source for the server's tests: two tools whose text comes
/// from `said`, and no network.
struct FakeWarehouse {
    said: Result<String, String>,
}

impl crate::source::Source for FakeWarehouse {
    fn name(&self) -> &'static str {
        "warehouse"
    }
    fn usage(&self) -> &'static str {
        "tiles warehouse <...>"
    }
    fn doctor(&self) -> Vec<String> {
        Vec::new()
    }
    fn command(&self, _: &[String]) -> Result<String, String> {
        Ok(String::new())
    }
    fn tool(&self, _: &str, _: &Value) -> Result<String, String> {
        self.said.clone()
    }
}

fn warehouse_offer() -> crate::source::Offer {
    let tool = |name| crate::source::Tool {
        name,
        title: "t",
        description: "d",
        input: json!({ "type": "object", "properties": {} }),
    };
    crate::source::Offer {
        name: "warehouse",
        origin: "BigQuery",
        tools: vec![tool("warehouse_models"), tool("warehouse_columns")],
        instruction: "Pass data.warehouse with a SELECT.".into(),
        chart_line: "For warehouse data, pass data.warehouse {sql, target?, limit?}.".into(),
        tool_timeout: std::time::Duration::from_secs(300),
    }
}

/// Warehouse rows holding [`PLANTED_ROW`], with a note on the build.
fn warehouse_rows(query: Query<'_>, _: Instant) -> Result<Fetched, String> {
    let Query::Warehouse(_) = query else {
        return Err("not a warehouse query".into());
    };
    let rows: Vec<serde_json::Map<String, Value>> = serde_json::from_value(json!([
        { "region": PLANTED_ROW, "revenue": PLANTED_REVENUE },
        { "region": "North", "revenue": 3_100 },
    ]))
    .unwrap();
    Ok(Fetched {
        table: Table::from_json_rows(rows, None, "warehouse.query").map_err(|e| e.to_string())?,
        origin: "BigQuery".into(),
        notes: vec!["Read fct_revenue from the dev build.".into()],
        label: Some("dev build · personal_ada_lovelace.fct_revenue".into()),
    })
}

const WAREHOUSE_INTENT: &str = r#"{
  "v": 1, "form": "column", "title": "Revenue by region",
  "claim": { "kind": "rank", "tone": "good" },
  "fields": { "x": "region", "y": "revenue" },
  "data": { "warehouse": { "sql": "SELECT region, revenue FROM {{ ref('fct_revenue') }}", "target": "dev" } }
}"#;

/// A server with the warehouse configured, its rows from `fetch`, the
/// values shared when `shared` says so, and its cache in a fresh directory
/// `name`.
fn with_warehouse<T>(
    name: &str,
    source: &FakeWarehouse,
    fetch: &FetchFn<'_>,
    shared: bool,
    f: impl FnOnce(&Server<'_>, &std::path::Path) -> T,
) -> T {
    let dir = std::env::temp_dir().join(format!("tiles-wh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let painter = FakePainter;
    let server = Server {
        painter: &painter,
        fetch,
        browse: None,
        sources: vec![(source as &dyn crate::source::Source, warehouse_offer())],
        panes: None,
        cache: Cache::open(&dir),
        drawn: std::cell::RefCell::default(),
        look: &look,
        draw: Draw::Block,
        shared: if shared {
            vec!["BigQuery".to_string()]
        } else {
            Vec::new()
        },
        env: &no_env,
    };
    let out = f(&server, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

fn quiet() -> FakeWarehouse {
    FakeWarehouse {
        said: Ok("3 models".into()),
    }
}

#[test]
fn warehouse_tools_exist_only_when_the_warehouse_is_configured_and_all_ask() {
    with_server(false, &no_omni, |s| {
        let r = ask(s, "tools/list", json!({}));
        let tools = r["result"]["tools"].as_array().unwrap();
        assert!(
            tools
                .iter()
                .all(|t| !t["name"].as_str().unwrap().contains("warehouse"))
        );
        assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "warehouse_models", "arguments": {} }),
        );
        assert_eq!(r["error"]["code"], -32602, "{r}");
        let init = ask(s, "initialize", json!({}));
        assert!(
            !init["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("data.warehouse")
        );
    });
    with_warehouse("list", &quiet(), &warehouse_rows, false, |s, _| {
        let r = ask(s, "tools/list", json!({}));
        let tools = r["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["chart", "theme", "warehouse_models", "warehouse_columns"]
        );
        for tool in tools.iter().filter(|t| t["name"] != "theme") {
            assert_eq!(tool["annotations"]["readOnlyHint"], false, "{tool}");
            assert_eq!(tool["annotations"]["openWorldHint"], true, "{tool}");
        }
        assert!(
            tools[0]["description"]
                .as_str()
                .unwrap()
                .contains("pass data.warehouse {sql, target?, limit?}")
        );
        let init = ask(s, "initialize", json!({}));
        assert!(
            init["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("Pass data.warehouse with a SELECT.")
        );
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "warehouse_models", "arguments": { "target": "dev" } }),
        );
        assert_eq!(r["result"]["isError"], false, "{r}");
        assert_eq!(text_of(&r), "3 models");
        let r = ask(
            s,
            "tools/call",
            json!({ "name": "warehouse_models", "arguments": "dev" }),
        );
        assert_eq!(r["error"]["code"], -32602, "{r}");
    });
}

#[test]
fn a_warehouse_card_keeps_its_values_and_rows_on_this_machine() {
    with_warehouse("values", &quiet(), &warehouse_rows, false, |s, dir| {
        let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
        assert_eq!(r["result"]["isError"], false, "{r}");
        let text = text_of(&r);
        assert!(!holds_the_planted_row(&text, dir), "{text}");
        assert!(
            text.contains(
                "The rows came from BigQuery, so the values on the card stay on this machine"
            ),
            "{text}"
        );
        assert!(
            text.contains("Read fct_revenue from the dev build."),
            "{text}"
        );
        let id = id_of(&text);
        let saved = std::fs::read_to_string(dir.join(format!("cards/{id}.call.json"))).unwrap();
        assert!(
            !saved.contains(PLANTED_ROW),
            "no row in the call file: {saved}"
        );
        let saved: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(saved["fetched"], json!(["BigQuery"]));
        assert_eq!(
            saved["labels"],
            json!(["dev build · personal_ada_lovelace.fct_revenue"])
        );
        assert_eq!(saved["omni"], json!([false]));
        for entry in std::fs::read_dir(dir.join("cards")).unwrap() {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            assert!(
                !String::from_utf8_lossy(&bytes).contains(PLANTED_ROW),
                "no row reaches the disk"
            );
        }
    });
    with_warehouse("shared", &quiet(), &warehouse_rows, true, |s, _| {
        let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
        assert!(text_of(&r).contains(PLANTED_ROW), "the explicit opt-in");
    });
    let refuse = |_: Query<'_>, _: Instant| -> Result<Fetched, String> {
        Err("BigQuery refused the dry run: Unrecognized name: regoin".into())
    };
    with_warehouse("refused", &quiet(), &refuse, false, |s, _| {
        let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
        assert_eq!(r["result"]["isError"], true);
        assert!(
            text_of(&r).contains("Tiles' chart refused: warehouse: BigQuery refused the dry run"),
            "{r}"
        );
    });
}

// The card's path is in the result, and a path may hold any number: the
// process id is in the cache's. The check for the planted row reads the
// result past the path, so a pid holding 4217 neither fails nor passes it.
#[test]
fn the_planted_row_check_reads_past_a_path_that_holds_it() {
    let name = format!("values-{PLANTED_REVENUE}");
    with_warehouse(&name, &quiet(), &warehouse_rows, false, |s, dir| {
        let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
        assert_eq!(r["result"]["isError"], false, "{r}");
        let text = text_of(&r);
        assert!(
            text.contains(&dir.join("cards").display().to_string()),
            "the result names the card's path: {text}"
        );
        assert!(!holds_the_planted_row(&text, dir), "{text}");
        let planted = text.replacen("The rows came", &format!("{PLANTED_REVENUE} came"), 1);
        assert!(holds_the_planted_row(&planted, dir), "{planted}");
    });
    with_warehouse(&name, &quiet(), &warehouse_rows, true, |s, dir| {
        let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
        let text = text_of(&r);
        assert!(holds_the_planted_row(&text, dir), "the explicit opt-in");
        // The opt-in lists the revenue as the check spells it, past the path.
        let only = text.replace(PLANTED_ROW, "region");
        assert!(holds_the_planted_row(&only, dir), "{text}");
    });
}

#[test]
fn the_hostile_corpus_never_reaches_a_warehouse_result_raw() {
    let plain = |r: &Value| {
        !r.to_string().contains("\\u001b")
            && text_of(r)
                .lines()
                .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char))
    };
    for e in corpus() {
        for said in [Ok(format!("model {e}\ncolumn {e}")), Err(e.clone())] {
            let source = FakeWarehouse { said };
            with_warehouse("hostile-tool", &source, &warehouse_rows, false, |s, _| {
                for tool in ["warehouse_models", "warehouse_columns"] {
                    let r = ask(
                        s,
                        "tools/call",
                        json!({ "name": tool, "arguments": { "target": e } }),
                    );
                    assert!(plain(&r), "{tool} {e:?}: {r}");
                }
            });
        }
        let noted = |_: Query<'_>, at: Instant| {
            let mut fetched = warehouse_rows(Query::Warehouse(&dummy_source()), at)?;
            fetched.notes = vec![e.clone()];
            fetched.origin = e.clone();
            Ok(fetched)
        };
        with_warehouse("hostile-note", &quiet(), &noted, false, |s, _| {
            let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
            assert!(plain(&r), "note {e:?}: {r}");
        });
        let refused = |_: Query<'_>, _: Instant| -> Result<Fetched, String> { Err(e.clone()) };
        with_warehouse("hostile-refusal", &quiet(), &refused, false, |s, _| {
            let r = call(s, serde_json::from_str(WAREHOUSE_INTENT).unwrap());
            assert!(plain(&r), "refusal {e:?}: {r}");
        });
    }
}

fn dummy_source() -> tiles_intent::source::WarehouseSource {
    tiles_intent::source::WarehouseSource {
        sql: "SELECT 1".into(),
        target: None,
        limit: None,
    }
}

/// A theme the build carries other than its default, so switching to it
/// redraws.
fn other_theme() -> &'static str {
    crate::card::Theme::all()
        .iter()
        .find(|t| **t != crate::card::Theme::default())
        .expect("the build carries more than one theme")
        .name()
}

/// What the fake painter draws in the theme named `name`.
fn fake_in(name: &str) -> Vec<u8> {
    [b"\x89PNG fake ".as_slice(), name.as_bytes()].concat()
}

/// What the fake painter draws in the default theme.
fn fake_default() -> Vec<u8> {
    fake_in(crate::card::Theme::default().name())
}

#[test]
fn the_tool_says_when_several_charts_are_one_call() {
    with_theme_server("beside", None, 0, |server, _| {
        let plain = server.tools();
        let look = || Look {
            beside: true,
            ..Look::default()
        };
        let asked = Server {
            painter: server.painter,
            fetch: server.fetch,
            browse: None,
            sources: Vec::new(),
            panes: None,
            cache: Err("no cache".into()),
            drawn: std::cell::RefCell::default(),
            look: &look,
            draw: Draw::Block,
            shared: Vec::new(),
            env: server.env,
        }
        .tools();
        // The chart tool's description has more words, and nothing else.
        let mut more = plain;
        let said = more.pointer_mut("/tools/0/description").unwrap();
        *said = format!("{}{}", said.as_str().unwrap(), super::BESIDE).into();
        assert_eq!(asked, more);
        for words in [
            "one call, the others under row",
            "Before and After",
            "never share a row",
        ] {
            assert!(super::BESIDE.contains(words), "{words}");
        }
        assert!(super::BESIDE.split_whitespace().count() <= 40);
    });
}

#[test]
fn a_server_that_is_told_nothing_describes_its_chart_tool_as_main_does() {
    with_theme_server("plain", None, 0, |server, _| {
        let tools = server.tools().to_string();
        assert!(tools.contains("make one call that draws them all"));
        assert!(!tools.contains("Two or more charts asked for together"));
    });
}

/// A pane that records what it is asked and answers with `said`, or
/// `read` where it is read and has that to say.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[derive(Default)]
struct FakePanes {
    asked: std::cell::RefCell<Vec<String>>,
    said: String,
    read: Option<(String, Option<Value>)>,
    /// Why it opens nothing, where it refuses.
    refuses: Option<String>,
    /// No pane comes up beside the terminal: its words hold a command.
    by_hand: bool,
}

#[cfg(any(debug_assertions, feature = "nightly"))]
impl super::Panes for FakePanes {
    fn open(&self, id: &str, asks: card::Asks, shared: &[String]) -> Result<String, String> {
        let omni = if asks.omni { " omni" } else { "" };
        let shared = match shared {
            [] => String::new(),
            names => format!(" shared {}", names.join(",")),
        };
        self.asked
            .borrow_mut()
            .push(format!("open {id}{omni}{shared}"));
        match &self.refuses {
            Some(why) => Err(why.clone()),
            None => Ok(self.said.clone()),
        }
    }

    fn shows(&self, _: &str) -> bool {
        self.refuses.is_none() && !self.by_hand
    }

    fn state(
        &self,
        card: Option<&str>,
        shared: &[String],
    ) -> Result<(String, Option<Value>), String> {
        let card = card.map_or(String::new(), |c| format!(" card {c}"));
        self.asked
            .borrow_mut()
            .push(format!("state {}{card}", shared.join(",")));
        self.read.clone().ok_or_else(|| self.said.clone())
    }
}

/// [`with_draw`]'s server with `panes`, over a cache of its own.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn with_panes<T>(
    name: &str,
    browse: bool,
    shared: &[&str],
    panes: &FakePanes,
    f: impl FnOnce(&Server<'_>) -> T,
) -> T {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-pane-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let omni = FakeOmni;
    let server = Server {
        painter: &FakePainter,
        fetch: &no_omni,
        browse: browse.then_some(&omni as &dyn Browse),
        sources: Vec::new(),
        panes: Some(panes),
        cache: Cache::open(&dir),
        drawn: std::cell::RefCell::default(),
        look: &look,
        draw: Draw::Block,
        shared: shared.iter().map(|s| (*s).to_string()).collect(),
        env: &no_env,
    };
    let out = f(&server);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

#[cfg(any(debug_assertions, feature = "nightly"))]
fn pane_call(s: &Server<'_>, tool: &str, args: Value) -> Value {
    ask(s, "tools/call", json!({ "name": tool, "arguments": args }))
}

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_pane_tools_are_listed_only_with_a_pane_and_opening_is_never_read_only() {
    let names = |s: &Server<'_>| -> Vec<String> {
        s.tools()["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    with_server(false, &no_omni, |s| {
        assert_eq!(names(s), ["chart", "theme"]);
        let r = pane_call(s, "pane_open", json!({ "card": "a1b2c3" }));
        assert_eq!(r["error"]["message"], "unknown tool pane_open");
    });
    let panes = FakePanes::default();
    for (browse, open_world) in [(false, false), (true, true)] {
        with_panes("list", browse, &[], &panes, |s| {
            let listed = s.tools();
            let tools = listed["tools"].as_array().unwrap();
            let [open, state] = &tools[tools.len() - 2..] else {
                panic!()
            };
            assert_eq!(
                [open["name"].as_str(), state["name"].as_str()].map(Option::unwrap),
                crate::PANE_TOOLS
            );
            // The name an approval prompt shows, and "don't ask again" keeps.
            assert_eq!(open["annotations"]["title"], "Open pane");
            assert_eq!(state["annotations"]["title"], "Read pane");
            assert_eq!(open["annotations"]["readOnlyHint"], false);
            assert_eq!(open["annotations"]["openWorldHint"], open_world);
            // Read-only and harmless, so a client that goes by the hints
            // need not ask before it.
            assert_eq!(state["annotations"]["readOnlyHint"], true);
            assert_eq!(state["annotations"]["destructiveHint"], false);
            assert_eq!(state["annotations"]["openWorldHint"], false);
        });
    }
}

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_pane_opens_only_a_card_by_its_id() {
    let panes = FakePanes {
        said: "opened".into(),
        ..FakePanes::default()
    };
    with_panes("open", false, &[], &panes, |s| {
        let drawn = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
        let r = pane_call(s, "pane_open", json!({ "card": id }));
        assert_eq!(r["result"]["isError"], false);
        // On the block route the card's chart call returned a block for
        // the reply, which the pane now makes a second copy (ADR-203).
        assert_eq!(
            text_of(&r),
            format!(
                "opened\nCard {id} now shows in the pane: leave its [tile:] block out of your \
                 reply."
            )
        );
        assert_eq!(*panes.asked.borrow(), [format!("open {id}")]);
        for bad in ["000000", "../../x", "A1B2C3", "", "a1b2c3 --agent x"] {
            let r = pane_call(s, "pane_open", json!({ "card": bad }));
            assert_eq!(r["result"]["isError"], true, "{bad}");
            assert!(
                text_of(&r).starts_with("Tiles' pane_open refused: "),
                "{bad}"
            );
        }
        assert_eq!(panes.asked.borrow().len(), 1, "nothing else reached it");
        // Inbox 001: one read keyed by card id.
        pane_call(s, "pane_state", json!({ "card": id }));
        assert_eq!(panes.asked.borrow()[1], format!("state  card {id}"));
    });
}

/// A pane call refused for its arguments names the keys that are extra, a
/// card that is missing, or the kind of value under `card`, and ends with
/// the call that passes (ADR-207). Nothing of it reaches the pane.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_pane_call_refused_for_its_arguments_names_them() {
    let panes = FakePanes::default();
    with_panes("refused", false, &[], &panes, |s| {
        let drawn = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
        let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
        // A refusal names the keys that are extra, or the kind of value
        // under card, and that only the card id is taken (ADR-207). Codex
        // sent the id under `id`.
        let open = "send {\"card\": \"<id>\"} with the six-character card id from a chart result";
        for (bad, problem) in [
            (
                json!({}),
                "arguments hold no card, and pane_open takes only card",
            ),
            (
                json!({ "card": 1 }),
                "card is a number, but a card id is text",
            ),
            (
                json!({ "id": id }),
                "arguments hold id and no card, but pane_open takes only card",
            ),
            (
                json!({ "id": id, "title": "2026 sales" }),
                "arguments hold id, title and no card, but pane_open takes only card",
            ),
            (
                json!({ "card": id, "command": "x" }),
                "arguments hold the extra key command, but pane_open takes only card",
            ),
            (
                json!({ "card": id, "title": "2026 sales", "layout": "grid" }),
                "arguments hold the extra keys layout, title, but pane_open takes only card",
            ),
            (
                json!({ "card": id, "a": 1, "b": 2, "c": 3, "d": 4, "e\u{1b}[2J": 5, "f": 6 }),
                "arguments hold the extra keys a, b, c, d and 2 more, but pane_open takes only \
                 card",
            ),
            (
                json!([]),
                "arguments are a list, but pane_open takes an object",
            ),
        ] {
            let r = pane_call(s, "pane_open", bad.clone());
            assert_eq!(r["error"]["code"], -32602, "{bad}");
            let sep = if bad.is_object() { ";" } else { ":" };
            assert_eq!(
                r["error"]["message"],
                format!("{problem}{sep} {open}"),
                "{bad}"
            );
            assert!(
                !r["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("2026 sales")
            );
        }
        // A key's name is cleaned before it is said.
        let r = pane_call(s, "pane_open", json!({ "card": id, "x\u{1b}[2J": 1 }));
        let said = r["error"]["message"].as_str().unwrap();
        assert!(said.starts_with("arguments hold the extra key x"), "{said}");
        assert!(!said.contains('\u{1b}'), "{said:?}");
        let state = format!("send {{}} for the card the pane shows, or {}", &open[5..]);
        for (bad, problem) in [
            (
                json!({ "x": 1 }),
                "arguments hold the extra key x, but pane_state takes only card",
            ),
            (
                json!({ "card": "../../x" }),
                "card is text, but not the six-character card id from a chart result",
            ),
            (
                json!({ "card": 1 }),
                "card is a number, but a card id is text",
            ),
            (
                json!({ "card": id, "x": 1 }),
                "arguments hold the extra key x, but pane_state takes only card",
            ),
        ] {
            let r = pane_call(s, "pane_state", bad.clone());
            assert_eq!(r["error"]["code"], -32602, "{bad}");
            assert_eq!(
                r["error"]["message"],
                format!("{problem}; {state}"),
                "{bad}"
            );
        }
        assert!(panes.asked.borrow().is_empty(), "nothing reached it");
    });
}

// The tool's description: given a card id, "the answer ends with that card's
// picks as JSON". A read too long for one result loses words, never JSON.
/// What ends a pane tool's words cut to fit, so the model knows some are
/// missing.
#[cfg(any(debug_assertions, feature = "nightly"))]
const CUT_SAID: &str = "\n(The rest was cut: the answer was too long.)";

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_long_read_of_one_card_is_cut_in_its_words_and_ends_with_its_json_whole() {
    let titles: Vec<String> = (0..100)
        .map(|i| format!("Card number {i} of many"))
        .collect();
    let json = json!({ "a1b2c3": { "sort": titles, "highlight": null } });
    let words = format!(
        "The pane is open on card d4e5f6. {}",
        "The user picked a sort. ".repeat(600)
    );
    let panes = FakePanes {
        read: Some((words.clone(), Some(json.clone()))),
        ..FakePanes::default()
    };
    with_panes("long", false, &[], &panes, |s| {
        let r = pane_call(s, "pane_state", json!({ "card": "a1b2c3" }));
        assert_eq!(r["result"]["isError"], false);
        let text = text_of(&r);
        let (said, tail) = text.rsplit_once("\nAs JSON: ").unwrap();
        assert_eq!(serde_json::from_str::<Value>(tail).unwrap(), json);
        let kept = said
            .strip_suffix(CUT_SAID)
            .unwrap_or_else(|| panic!("{said}"));
        assert!(
            words.starts_with(kept) && kept.len() < words.len(),
            "{said}"
        );
        assert_eq!(text.chars().count(), 8000);
    });
    let panes = FakePanes {
        read: Some((words.clone(), None)),
        ..FakePanes::default()
    };
    with_panes("long-words", false, &[], &panes, |s| {
        let text = text_of(&pane_call(s, "pane_state", json!({})));
        assert!(!text.contains("As JSON"));
        let kept = text
            .strip_suffix(CUT_SAID)
            .unwrap_or_else(|| panic!("{text}"));
        assert!(words.starts_with(kept), "{text}");
        assert_eq!(text.chars().count(), 8000);
    });
    // Words that fit are whole, and say nothing of a cut.
    let short = "The pane is open on card d4e5f6. The user has picked nothing.";
    let panes = FakePanes {
        read: Some((short.into(), Some(json))),
        ..FakePanes::default()
    };
    with_panes("short", false, &[], &panes, |s| {
        let text = text_of(&pane_call(s, "pane_state", json!({ "card": "a1b2c3" })));
        assert_eq!(text.rsplit_once("\nAs JSON: ").unwrap().0, short);
    });
}

// ADR-073: the cache holds every session's cards, and a session opens only
// the ones it drew itself.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_card_another_session_drew_opens_no_pane() {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-pane-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let panes = FakePanes::default();
    let omni = FakeOmni;
    let session = || Server {
        painter: &FakePainter,
        fetch: &no_omni,
        browse: Some(&omni as &dyn Browse),
        sources: Vec::new(),
        panes: Some(&panes),
        cache: Cache::open(&dir),
        drawn: std::cell::RefCell::default(),
        look: &look,
        draw: Draw::Block,
        shared: Vec::new(),
        env: &no_env,
    };
    let (first, second) = (session(), session());
    let drawn = text_of(&call(&first, serde_json::from_str(INTENT).unwrap()));
    let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
    let refused = pane_call(&second, "pane_open", json!({ "card": id }));
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert_eq!(
        text_of(&refused),
        format!(
            "Tiles' pane_open refused: no card {id} drawn in this session; draw it with \
             the chart tool and pass that result's card id"
        )
    );
    assert!(panes.asked.borrow().is_empty());
    let opened = pane_call(&first, "pane_open", json!({ "card": id }));
    assert_eq!(opened["result"]["isError"], false, "{opened}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn opening_says_whether_the_cards_rows_come_from_omni() {
    let panes = FakePanes::default();
    with_panes("asks", true, &[], &panes, |s| {
        let s = Server {
            cache: s.cache.clone(),
            fetch: &omni_rows,
            drawn: std::cell::RefCell::default(),
            sources: Vec::new(),
            shared: Vec::new(),
            ..*s
        };
        let mut asked = Vec::new();
        for (intent, omni) in [(INTENT, ""), (OMNI_INTENT, " omni")] {
            let drawn = text_of(&call(&s, serde_json::from_str(intent).unwrap()));
            let id = id_of(&drawn);
            pane_call(&s, "pane_open", json!({ "card": id }));
            asked.push(format!("open {id}{omni}"));
        }
        assert_eq!(*panes.asked.borrow(), asked);
    });
}

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn reading_the_pane_passes_only_the_origins_the_user_opted_in_to() {
    let panes = FakePanes::default();
    with_panes("shared-none", true, &[], &panes, |s| {
        pane_call(s, "pane_state", json!({}));
    });
    with_panes("shared-omni", true, &["Omni"], &panes, |s| {
        pane_call(s, "pane_state", json!({}));
    });
    assert_eq!(*panes.asked.borrow(), ["state ", "state Omni"]);
}

#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_hostile_corpus_never_reaches_a_pane_result_raw() {
    for e in corpus() {
        let panes = FakePanes {
            said: e.clone(),
            ..FakePanes::default()
        };
        with_panes("hostile", false, &[], &panes, |s| {
            let drawn = text_of(&call(s, serde_json::from_str(INTENT).unwrap()));
            let id = drawn.split("(id ").nth(1).unwrap()[..6].to_string();
            for r in [
                pane_call(s, "pane_open", json!({ "card": id })),
                pane_call(s, "pane_open", json!({ "card": e })),
                pane_call(s, "pane_state", json!({})),
            ] {
                let text = text_of(&r);
                assert!(
                    text.lines()
                        .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                    "{e:?}: {text:?}"
                );
            }
        });
    }
}

/// The look `tiles run` hands its server: the session's token and an
/// entrance to draw.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn run_look() -> Look {
    Look {
        session: Some(7),
        frames: 4,
        screen_rows: Some(45),
        ..Look::default()
    }
}

/// What `tiles run` sets in its server's environment: the harness the
/// server works for, here Claude Code, which reads results as a server
/// with none does.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn run_env(key: &str) -> Option<String> {
    (key == crate::HARNESS_ENV).then(|| "claude".to_string())
}

/// [`with_panes`]'s server inside a `tiles run` session ([`run_look`],
/// [`run_env`]), its cards reaching the user as `draw` says.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn with_run_panes<T>(
    name: &str,
    draw: Draw,
    panes: Option<&FakePanes>,
    f: impl FnOnce(&Server<'_>, &Cache) -> T,
) -> T {
    with_session_panes(name, (&run_look, &run_env), draw, panes, f)
}

/// A session's geometry and environment, as [`Server`]'s `look` and `env`.
#[cfg(any(debug_assertions, feature = "nightly"))]
type Session<'a> = (&'a dyn Fn() -> Look, &'a dyn Fn(&str) -> Option<String>);

/// [`with_panes`]'s server in a session whose geometry and environment
/// `session` gives, its cards reaching the user as `draw` says.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn with_session_panes<T>(
    name: &str,
    session: Session<'_>,
    draw: Draw,
    panes: Option<&FakePanes>,
    f: impl FnOnce(&Server<'_>, &Cache) -> T,
) -> T {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-direct-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = Cache::open(&dir).unwrap();
    let server = Server {
        painter: &FakePainter,
        fetch: &no_omni,
        browse: None,
        sources: Vec::new(),
        panes: panes.map(|p| p as &dyn super::Panes),
        cache: Ok(cache.clone()),
        drawn: std::cell::RefCell::default(),
        look: session.0,
        draw,
        shared: Vec::new(),
        env: session.1,
    };
    let out = f(&server, &cache);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// A dashboard of three cards in two rows under a title, as a chart call.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn dashboard() -> Value {
    let card = |title: &str| {
        let mut v: Value = serde_json::from_str(INTENT).unwrap();
        v["title"] = json!(title);
        v
    };
    let mut args = card("Signups");
    args["row"] = json!([card("Orders")]);
    args["rows"] = json!([[card("Visits")]]);
    args["dashboard"] = json!({ "title": "Shop, last 3 weeks", "note": "Example data" });
    args
}

/// The cards in `cache`, by id.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn cards_in(cache: &Cache) -> Vec<String> {
    let folder = cache.card_path("000000");
    let mut ids: Vec<String> = std::fs::read_dir(folder.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .filter_map(|n| Some(n.strip_suffix(".png")?.to_string()))
        .filter(|n| tiles_term::block::is_card_id(n))
        .collect();
    ids.sort();
    ids
}

/// Whether result `text` holds anything a surface draws a card inline from:
/// a placeholder block, which the wrapper draws over, or the file and cells
/// the Claude Code mod reads (`adapters/claude/hooks/card.ts`).
#[cfg(any(debug_assertions, feature = "nightly"))]
fn draws_inline(text: &str) -> bool {
    text.contains("[tile:")
        || text.contains("```")
        || text.contains("PNG: ")
        || text.contains(" cells)")
        || text.contains("(id ")
}

// ADR-203: a chart call made for the pane is read, checked and saved as any
// call, opens in the pane, and gives no surface anything to draw inline: no
// block for the wrapper, no file and cells for the mod, no card of the
// session's for the wrapper to send ahead, and no entrance.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_call_for_the_pane_opens_there_and_returns_nothing_to_draw() {
    for draw in [Draw::Block, Draw::Image, Draw::Text] {
        let panes = FakePanes {
            said: "The pane is open, to the right in kitty.".into(),
            ..FakePanes::default()
        };
        with_run_panes("opens", draw, Some(&panes), |s, cache| {
            let mut args = dashboard();
            args["pane"] = json!(true);
            let r = call(s, args);
            let text = text_of(&r);
            assert_eq!(r["result"]["isError"], false, "{text}");
            assert!(!draws_inline(&text), "{draw:?}: {text}");
            let [id] = &cards_in(cache)[..] else {
                panic!("one card is saved: {:?}", cards_in(cache));
            };
            assert!(
                text.starts_with(&format!(
                    "Tiles opened the dashboard \"Shop, last 3 weeks\" of 3 cards in the pane \
                     beside this terminal (card {id}): \"Signups\" (column), \"Orders\" \
                     (column), \"Visits\" (column).\nThe pane is open, to the right in kitty.\n"
                )),
                "{text}"
            );
            assert_eq!(*panes.asked.borrow(), [format!("open {id}")]);
            // The values the model sent are listed as an inline result
            // lists them, and it is told how to read the picks.
            assert!(text.contains("\nValues on \"Orders\":\n"), "{text}");
            assert!(text.contains("W3: 298"), "{text}");
            assert!(
                text.contains("pane_state reads what the user picks"),
                "{text}"
            );
            // The last two lines are for the person (ADR-121), after the
            // reply note.
            assert!(
                text.ends_with(
                    "\n\nReply: 1 own line that says it is open in the pane, none of its \
                     numbers\n\nTiles opened the dashboard \"Shop, last 3 weeks\", 3 cards, in \
                     the pane.\nIt is beside this terminal."
                ),
                "{text}"
            );
            // Saved for no session and with no entrance, so the wrapper
            // neither sends it ahead nor draws it.
            let meta = cache.read_meta(id).unwrap();
            assert_eq!(meta["session"], Value::Null, "{meta}");
            assert_eq!(meta["frames"], 0, "{meta}");
            assert!(!cache.frame_path(id, 0).exists());
            assert_eq!(cache.session_cards(7), Vec::<String>::new());
            // The saved call is the chart call without the key, which the
            // pane reads as any call.
            let saved: Value = serde_json::from_str(&card::saved_call(cache, id).unwrap()).unwrap();
            assert_eq!(saved, dashboard());
            // It is a card this session drew: the pane tools take its id.
            let again = pane_call(s, "pane_open", json!({ "card": id }));
            assert_eq!(again["result"]["isError"], false, "{again}");
            assert_eq!(panes.asked.borrow().len(), 2);
        });
    }
    // One card alone; several cards under no title are refused as any such
    // call is (ADR-202), once, with nothing saved or opened.
    let panes = FakePanes::default();
    with_run_panes("opens-one", Draw::Block, Some(&panes), |s, cache| {
        let mut one: Value = serde_json::from_str(INTENT).unwrap();
        one["pane"] = json!(true);
        let text = text_of(&call(s, one));
        let id = cards_in(cache).pop().unwrap();
        assert!(
            text.starts_with(&format!(
                "Tiles opened \"Signups dipped in W3\" as a column card in the pane beside \
                 this terminal (card {id}).\n"
            )),
            "{text}"
        );
        assert!(
            text.ends_with(
                "Tiles opened \"Signups dipped in W3\" as a column card in the pane.\nIt is \
                 beside this terminal."
            ),
            "{text}"
        );
        assert!(!draws_inline(&text), "{text}");
        let (saved, asked) = (cards_in(cache), panes.asked.borrow().len());
        let mut row = dashboard();
        row.as_object_mut().unwrap().remove("dashboard");
        row["pane"] = json!(true);
        let r = call(s, row);
        let text = text_of(&r);
        assert_eq!(r["result"]["isError"], true, "{text}");
        assert_eq!(
            text,
            "Tiles' chart refused: dashboard.title: a dashboard of several cards needs a \
             title; give the dashboard a short title"
        );
        assert_eq!(cards_in(cache), saved);
        assert_eq!(panes.asked.borrow().len(), asked);
    });
}

// ADR-203: opening an earlier chart in the pane says to leave its block out
// only where there is a block and a pane: not on a route whose result held
// a picture or text, and not where the pane is a command yet to be run.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn pane_open_says_to_leave_the_block_out_only_where_a_block_and_a_pane_are() {
    const LEAVE: &str = "leave its [tile:] block out of your reply";
    for (draw, by_hand, says) in [
        (Draw::Block, false, true),
        (Draw::Block, true, false),
        (Draw::Image, false, false),
        (Draw::Text, false, false),
    ] {
        let panes = FakePanes {
            said: "opened".into(),
            by_hand,
            ..FakePanes::default()
        };
        with_run_panes("leave", draw, Some(&panes), |s, cache| {
            call(s, serde_json::from_str(INTENT).unwrap());
            let id = cards_in(cache).pop().unwrap();
            let text = text_of(&pane_call(s, "pane_open", json!({ "card": id })));
            assert_eq!(text.contains(LEAVE), says, "{draw:?} {by_hand}: {text}");
            assert!(text.starts_with("opened"), "{text}");
        });
    }
}

// ADR-203: where no pane is up after the call, the card it saved is drawn
// inline, once, with the reason and the command where there is one. Never
// both unsaid, and never nothing.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn a_call_for_the_pane_falls_back_inline_with_the_reason_when_no_pane_is_up() {
    const BY_HAND: &str = "Tiles could not split VS Code: it has no command for one. Ask the \
        user to open a split and run this command there, exactly as written:\n\n\
        /opt/tiles pane a1b2c3 --agent /dev/pts/7:0f\n\nOnce it runs, pane_state reads what \
        they pick.";
    // What the reply is asked for besides its own lines: the reason, and
    // the command only where the pane's words hold one.
    const REASON: &str = "; then tell the user in plain words why it is not in the pane";
    const COMMAND: &str = ", and give them the command to run in a split, on a line of its own, \
                           exactly as written above";
    let by_hand = FakePanes {
        said: BY_HAND.into(),
        by_hand: true,
        ..FakePanes::default()
    };
    let refuses = FakePanes {
        refuses: Some("the pane closed: it ended as it opened".into()),
        ..FakePanes::default()
    };
    for (name, panes, why, asked) in [
        (
            "by-hand",
            &by_hand,
            format!(
                "No pane came up beside this terminal, so Tiles drew this here instead.\n{BY_HAND}\n"
            ),
            format!("{REASON}{COMMAND}"),
        ),
        (
            "refused",
            &refuses,
            "Tiles could not open the pane, so it drew this here instead: the pane closed: it \
             ended as it opened\n"
                .to_string(),
            REASON.to_string(),
        ),
    ] {
        with_run_panes(name, Draw::Block, Some(panes), |s, cache| {
            let mut args = dashboard();
            args["pane"] = json!(true);
            let r = call(s, args);
            let text = text_of(&r);
            assert_eq!(r["result"]["isError"], false, "{text}");
            // Asked once, and one card saved: the one drawn here.
            let [id] = &cards_in(cache)[..] else {
                panic!("one card is saved: {:?}", cards_in(cache));
            };
            assert_eq!(*panes.asked.borrow(), [format!("open {id}")]);
            // The inline result, whole: what was drawn, its block, the
            // reply note and the two lines for the person.
            assert!(
                text.starts_with(&format!(
                    "Tiles drew a dashboard \"Shop, last 3 weeks\" of 3 cards in 2 rows as one \
                     picture (id {id}, 81x20 cells): "
                )),
                "{text}"
            );
            assert_eq!(text.matches("[tile:").count(), 20, "{text}");
            assert!(
                text.contains(&format!(
                    "\n\nReply after the chart: 1-2 own lines, none of its numbers{asked}\n\n\
                     Tiles drew the dashboard \"Shop, last 3 weeks\", 3 cards.\n"
                )),
                "{text}"
            );
            // The person reads the reason and the command only in the
            // reply, so nothing else is asked into it beside them.
            assert!(!text.contains("Tell them so"), "{text}");
            // Why it is here and not in the pane, in a paragraph of its
            // own before the reply note, the command on its own line.
            let note = format!("\n\n{why}");
            assert_eq!(text.matches(&note).count(), 1, "{text}");
            assert!(
                text.find(&note) < text.find("\n\nReply after the chart"),
                "{text}"
            );
            assert!(text.find("```\n") < text.find(&note), "{text}");
            // The card is the session's now, so the wrapper draws it,
            // without an entrance.
            let meta = cache.read_meta(id).unwrap();
            assert_eq!(meta["session"], "0000000000000007", "{meta}");
            assert_eq!(meta["frames"], 0, "{meta}");
            assert_eq!(cache.session_cards(7), std::slice::from_ref(id));
            // Made to fit the screen where the route scrolls a whole card:
            // an inline call's card is not.
            let rows = |id: &str| cache.read_call(id).unwrap()["look"]["term_rows"].clone();
            assert_eq!(rows(id), 45);
            let inline = id_of(&text_of(&call(s, dashboard())));
            assert_eq!(rows(&inline), Value::Null);
        });
    }
}

// ADR-203: a build or a harness without the pane takes the key out and
// draws the call inline as if it had not been sent, saying so.
#[test]
fn a_server_without_a_pane_draws_a_pane_call_inline_and_says_so() {
    const NOTE: &str = "Tiles has no pane to open here, so the chart is drawn here. ";
    with_server(false, &no_omni, |s| {
        let plain: Value = serde_json::from_str(INTENT).unwrap();
        let said = |pane: Value| {
            let mut args = plain.clone();
            args["pane"] = pane;
            let r = call(s, args);
            assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
            let text = text_of(&r);
            let id = id_of(&text);
            let saved = card::saved_call(s.cache.as_ref().unwrap(), &id).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), plain);
            with_id(&text, "000000")
        };
        let inline = with_id(&text_of(&call(s, plain.clone())), "000000");
        let fell_back = said(json!(true));
        assert_eq!(fell_back.matches(NOTE).count(), 1, "{fell_back}");
        assert_eq!(fell_back.replace(NOTE, ""), inline);
        assert_eq!(fell_back.matches("[tile:").count(), 10, "{fell_back}");
        // Left out, false and null are the same call.
        assert_eq!(said(json!(false)), inline);
        assert_eq!(said(Value::Null), inline);
    });
}

// ADR-203: opening the pane is pre-approved only in a session `tiles run`
// started; an installed server's `pane_open` still asks. So there the chart
// call's key is neither listed nor honoured: a call that sends it opens no
// pane and is drawn inline with a note that says so and that `pane_open`
// with its id opens it, which it then does. That server has a pane, so the
// note is not the one of a server without any. Under `tiles run` the key is
// listed and the call opens the pane.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn only_a_session_tiles_run_started_lists_and_honours_the_pane_key() {
    const NOTE: &str = "The pane key opens the pane only in a session tiles run started, so the \
                        chart is drawn here; pane_open with this card's id opens it in the \
                        pane. ";
    const NO_PANE: &str = "Tiles has no pane to open here";
    let key = |s: &Server<'_>| s.tools()["tools"][0]["inputSchema"]["properties"]["pane"].clone();
    let names = |s: &Server<'_>| -> Vec<String> {
        s.tools()["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    };
    let plain: Value = serde_json::from_str(INTENT).unwrap();
    let mut for_pane = plain.clone();
    for_pane["pane"] = json!(true);
    let installed = FakePanes {
        said: "The pane is open.".into(),
        ..FakePanes::default()
    };
    with_session_panes(
        "installed",
        (&look, &no_env),
        Draw::Block,
        Some(&installed),
        |s, cache| {
            assert_eq!(key(s), Value::Null);
            assert_eq!(names(s), ["chart", "theme", "pane_open", "pane_state"]);
            let inline = with_id(&text_of(&call(s, plain.clone())), "000000");
            let r = call(s, for_pane.clone());
            let text = text_of(&r);
            assert_eq!(r["result"]["isError"], false, "{text}");
            let fell_back = with_id(&text, "000000");
            assert_eq!(fell_back.matches(NOTE).count(), 1, "{fell_back}");
            assert!(!fell_back.contains(NO_PANE), "{fell_back}");
            assert_eq!(fell_back.replace(NOTE, ""), inline);
            assert!(installed.asked.borrow().is_empty());
            let id = id_of(&text);
            let saved = card::saved_call(cache, &id).unwrap();
            assert_eq!(serde_json::from_str::<Value>(&saved).unwrap(), plain);
            let opened = pane_call(s, "pane_open", json!({ "card": id }));
            assert_eq!(opened["result"]["isError"], false, "{opened}");
            assert_eq!(*installed.asked.borrow(), [format!("open {id}")]);
            let mut board = dashboard();
            board["pane"] = json!(true);
            let text = text_of(&call(s, board));
            assert!(
                text.contains(
                    "The pane key opens the pane only in a session tiles run started, so the \
                     cards are drawn here; pane_open with this card's id opens them in the \
                     pane."
                ),
                "{text}"
            );
            assert_eq!(installed.asked.borrow().len(), 1);
        },
    );
    let run = FakePanes {
        said: "The pane is open.".into(),
        ..FakePanes::default()
    };
    with_run_panes("run-key", Draw::Block, Some(&run), |s, cache| {
        assert_eq!(key(s)["type"], "boolean");
        assert_eq!(names(s), ["chart", "theme", "pane_open", "pane_state"]);
        let text = text_of(&call(s, for_pane.clone()));
        let [id] = &cards_in(cache)[..] else {
            panic!("one card is saved: {:?}", cards_in(cache));
        };
        assert!(
            text.starts_with(&format!(
                "Tiles opened \"Signups dipped in W3\" as a column card in the pane beside \
                 this terminal (card {id}).\n"
            )),
            "{text}"
        );
        assert!(!text.contains("pane key"), "{text}");
        assert!(!text.contains(NO_PANE), "{text}");
        assert_eq!(*run.asked.borrow(), [format!("open {id}")]);
    });
}

// ADR-203: what a model is told of the pane goes by how its session opens
// it. Where the chart call's key is listed, in a session `tiles run`
// started, the server's instruction says to send the key on the
// dashboard's one call and `pane_open` is described as the way in for a
// chart already drawn. A server given a pane outside `tiles run` lists no
// key, so both say to draw the dashboard and then call `pane_open`
// (ADR-202), the instruction only where the chart tool lists no key. A
// server with no pane names none of it.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_instruction_and_pane_open_name_the_key_only_where_it_is_listed() {
    const BY_KEY: &str = "show it in the pane beside this terminal: send pane: true at the top \
                          level of that one chart call, without asking";
    const BY_TOOL: &str = "Where it lists none, draw it with that one chart call, then at once \
                           call Tiles' pane_open tool with the card id from the chart result.";
    const FOR_EARLIER: &str = "Call it when the user asks to explore, click into or keep open a \
                               chart already drawn, and pass that chart result's card id. A new \
                               dashboard needs no call to this tool: its own chart call opens it \
                               in the pane with pane: true.";
    const AFTER_DRAWING: &str = "Call it at once, without asking, right after drawing a dashboard";
    let told = |s: &Server<'_>| {
        ask(s, "initialize", json!({}))["result"]["instructions"]
            .as_str()
            .unwrap()
            .to_string()
    };
    let open_says = |s: &Server<'_>| {
        let tools = s.tools();
        let open = tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "pane_open")
            .unwrap();
        open["description"].as_str().unwrap().to_string()
    };
    let panes = FakePanes::default();
    for draw in [Draw::Block, Draw::Image, Draw::Text] {
        with_run_panes("told-run", draw, Some(&panes), |s, _| {
            let (told, open) = (told(s), open_says(s));
            assert!(told.contains(BY_KEY) && !told.contains(BY_TOOL), "{told}");
            assert!(
                told.contains("A chart already drawn opens there with Tiles' pane_open tool"),
                "{told}"
            );
            assert_eq!(
                told.contains("returns no block: put none in your reply for it."),
                draw == Draw::Block,
                "{told}"
            );
            assert!(
                open.contains(FOR_EARLIER) && !open.contains(AFTER_DRAWING),
                "{open}"
            );
        });
        with_session_panes(
            "told-installed",
            (&look, &no_env),
            draw,
            Some(&panes),
            |s, _| {
                let (told, open) = (told(s), open_says(s));
                assert!(told.contains(BY_TOOL) && !told.contains(BY_KEY), "{told}");
                assert!(
                    told.contains(
                        "Where the chart tool lists a pane key, send pane: true at the top level \
                         of that one chart call and do not call Tiles' pane_open tool for it."
                    ),
                    "{told}"
                );
                assert!(!told.contains("returns no block"), "{told}");
                assert!(
                    open.contains(AFTER_DRAWING) && !open.contains("pane: true"),
                    "{open}"
                );
            },
        );
        with_run_panes("told-none", draw, None, |s, _| {
            let told = told(s);
            assert!(!told.contains("pane"), "{told}");
        });
    }
}

// ADR-203: the key is offered only where it can open a pane, takes true or
// false, and a refused call opens nothing.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_pane_key_is_listed_only_with_a_pane_and_must_be_true_or_false() {
    let key = |tools: &Value| tools["tools"][0]["inputSchema"]["properties"]["pane"].clone();
    with_server(false, &no_omni, |s| {
        assert_eq!(key(&s.tools()), Value::Null);
    });
    // Pi's schema is the free function's: Pi has the pane's tools and not
    // the key (ADR-213).
    let pi = super::checked_chart_tool(
        &card::Painter::forms(&FakePainter),
        &crate::source::Reach::default(),
    );
    assert_eq!(pi["inputSchema"]["properties"]["pane"], Value::Null);
    let panes = FakePanes::default();
    with_run_panes("key", Draw::Block, Some(&panes), |s, cache| {
        let listed = key(&s.tools());
        assert_eq!(listed["type"], "boolean", "{listed}");
        assert!(
            listed["description"]
                .as_str()
                .is_some_and(|d| d.contains("pane beside this terminal")),
            "{listed}"
        );
        // Not a key of a card under row or rows.
        let schema = &s.tools()["tools"][0]["inputSchema"]["properties"];
        assert_eq!(schema["row"]["items"]["properties"]["pane"], Value::Null);
        assert_eq!(
            schema["rows"]["items"]["items"]["properties"]["pane"],
            Value::Null
        );
        for bad in [json!("yes"), json!(1), json!({}), json!([true])] {
            let mut args = dashboard();
            args["pane"] = bad.clone();
            let r = call(s, args);
            assert_eq!(r["result"]["isError"], true, "{bad}");
            assert_eq!(
                text_of(&r),
                "Tiles' chart refused: pane: must be true or false; send pane: true to open \
                 the cards in the pane beside this terminal, or leave it out",
                "{bad}"
            );
        }
        // A call refused for anything else is refused once, before any
        // pane is asked.
        let mut args = dashboard();
        args["pane"] = json!(true);
        args["dashboard"] = json!({ "note": "Example data" });
        let r = call(s, args);
        assert!(
            text_of(&r).starts_with(
                "Tiles' chart refused: dashboard.title: a dashboard note needs a title"
            ),
            "{}",
            text_of(&r)
        );
        assert!(panes.asked.borrow().is_empty());
        assert_eq!(cards_in(cache), Vec::<String>::new());
        // A call sent as one intent key (ADR-045) carries it at the top
        // level alone.
        let text = text_of(&call(s, json!({ "intent": dashboard(), "pane": true })));
        assert!(text.starts_with("Tiles opened the dashboard "), "{text}");
        assert_eq!(panes.asked.borrow().len(), 1);
    });
}

// ADR-203: what the pane says goes through the one sanitizer on its way
// into a chart result, opened or fallen back.
#[cfg(any(debug_assertions, feature = "nightly"))]
#[test]
fn the_hostile_corpus_never_reaches_a_pane_calls_result_raw() {
    for e in corpus() {
        for (by_hand, refuses) in [(false, None), (true, None), (false, Some(e.clone()))] {
            let panes = FakePanes {
                said: e.clone(),
                by_hand,
                refuses,
                ..FakePanes::default()
            };
            with_run_panes("hostile", Draw::Block, Some(&panes), |s, _| {
                let mut args = dashboard();
                args["pane"] = json!(true);
                let r = call(s, args);
                let text = text_of(&r);
                assert!(
                    !r.to_string().contains("\\u001b")
                        && text
                            .lines()
                            .all(|l| !l.chars().any(tiles_intent::text::is_unsafe_char)),
                    "{e:?}: {text:?}"
                );
            });
        }
    }
}

/// A card under `row` or `rows` that is no object, such as data rows sent
/// as the call's `rows` or a card sent as a list, or a lone `intent` key
/// holding no object in a card's place, is refused in plain words
/// on every route: no internal type name, none of the call's values, and a
/// list is never read by position as a card's keys (ADR-195).
#[test]
fn a_card_that_is_no_object_is_refused_in_plain_words_on_every_route() {
    let fix = "send each card as an object of its own keys, such as form, title, claim, fields \
               and data; row is a list of such cards, rows a list of lists of them, and a card's \
               own rows go under its data.rows";
    let good: Value = serde_json::from_str(INTENT).unwrap();
    let as_list = json!([
        "column",
        "Orders rose in W3",
        null,
        good["claim"],
        good["fields"],
        ["W3"],
        null,
        null,
        null,
        good["data"]
    ]);
    let with = |key: &str, v: Value| {
        let mut call = good.clone();
        call[key] = v;
        call
    };
    let cases = [
        (
            with("rows", json!([["W1", 90], ["W2", 120]])),
            "rows[0][0]",
            "text",
        ),
        (
            with("rows", json!([[good, ["W1", 90]]])),
            "rows[0][1]",
            "a list",
        ),
        (
            with("rows", json!([[[good, good]]])),
            "rows[0][0]",
            "a list",
        ),
        (with("rows", json!([[as_list]])), "rows[0][0]", "a list"),
        (with("row", json!([as_list])), "row[0]", "a list"),
        (with("row", json!([[good]])), "row[0]", "a list"),
        (with("row", json!(["W1"])), "row[0]", "text"),
        (with("row", json!([412])), "row[0]", "a number"),
        (with("row", json!([true])), "row[0]", "true or false"),
        (with("row", json!([null])), "row[0]", "null"),
        // One `intent` key holding no object: the card ADR-045 would lift.
        (json!({ "intent": [good] }), "intent", "a list"),
        (json!({ "intent": "W1" }), "intent", "text"),
        (json!({ "intent": null }), "intent", "null"),
        (
            with("row", json!([{ "intent": "W1" }])),
            "row[0].intent",
            "text",
        ),
        (
            with("row", json!([{ "intent": [good] }])),
            "row[0].intent",
            "a list",
        ),
        (
            with("rows", json!([[{ "intent": 90 }]])),
            "rows[0][0].intent",
            "a number",
        ),
    ];
    for route in [Draw::Block, Draw::Text, Draw::Image] {
        with_draw(false, &no_omni, false, route, |s| {
            for (args, key, what) in &cases {
                let r = call(s, args.clone());
                assert_eq!(r["result"]["isError"], true, "{route:?} {args}");
                let text = text_of(&r);
                assert_eq!(
                    text,
                    format!(
                        "Tiles' chart refused: {key}: is {what}, but a card is an object, so \
                         Tiles drew nothing; {fix}"
                    ),
                    "{route:?} {args}"
                );
                for said in [
                    "RawIntent",
                    "struct",
                    "invalid type",
                    "expected",
                    "W1",
                    "90",
                    "Orders",
                ] {
                    assert!(!text.contains(said), "{said} in {text}");
                }
            }
        });
    }
}

/// An `intent` key holding no object beside `row`, `rows` or `dashboard`
/// is not a lone `intent` key as sent, so it stays a key Tiles does not take
/// (ADR-045), never refused as a card that is no object (ADR-195).
#[test]
fn an_intent_key_beside_row_rows_or_dashboard_is_a_key_tiles_does_not_take() {
    let good: Value = serde_json::from_str(INTENT).unwrap();
    let cases = [
        json!({ "intent": "W1", "row": [good] }),
        json!({ "intent": "W1", "row": null }),
        json!({ "intent": [good], "rows": [[good]] }),
        json!({ "intent": null, "dashboard": { "title": "Orders" } }),
    ];
    with_draw(false, &no_omni, false, Draw::Text, |s| {
        for args in &cases {
            let r = call(s, args.clone());
            assert_eq!(r["result"]["isError"], true, "{args}");
            let text = text_of(&r);
            assert!(
                text.starts_with(
                    "Tiles' chart refused: arguments: has no form, fields or data, and Tiles \
                     left out the keys it does not take: intent;"
                ),
                "{text}"
            );
            assert!(!text.contains("a card is an object"), "{text}");
        }
    });
}

/// Twelve months of sales, as the live runs' `sales.csv` held them by
/// month, read by a stand-in file source that records each path it is
/// asked for.
fn sales_file(
    asked: &std::cell::RefCell<Vec<String>>,
) -> impl Fn(Query<'_>, Instant) -> Result<Fetched, String> + '_ {
    move |query, _| {
        let Query::File(source) = query else {
            return Err("not a file".into());
        };
        asked.borrow_mut().push(source.path.clone());
        let rows: Vec<serde_json::Map<String, Value>> = serde_json::from_value(json!([
            { "month": "2026-01", "revenue": 396_000 },
            { "month": "2026-02", "revenue": 421_100 },
            { "month": "2026-03", "revenue": 452_100 },
        ]))
        .unwrap();
        Ok(Fetched {
            table: Table::from_json_rows(rows, None, "data.file").map_err(|e| e.to_string())?,
            origin: "a local file".into(),
            notes: Vec::new(),
            label: None,
        })
    }
}

fn sales_card(data: Value) -> Value {
    json!({
        "form": "column", "title": "Monthly revenue",
        "claim": { "kind": "trend", "tone": "good" },
        "fields": { "x": "month", "y": "revenue" }, "unit": "usd",
        "data": data
    })
}

/// Codex and `OpenCode` sent `"data": {"file": "sales.csv"}` and were refused
/// for `expected struct FileSource`. Text under `data.file` can only be the
/// path, so the card is drawn from that file with a note, and the file
/// source is asked for the same path as the object form asks (ADR-207).
#[test]
fn text_under_data_file_draws_the_card_from_that_path() {
    let asked = std::cell::RefCell::new(Vec::new());
    let fetch = sales_file(&asked);
    with_server(false, &fetch, |s| {
        let bare = call(s, sales_card(json!({ "file": "sales.csv" })));
        assert_eq!(bare["result"]["isError"], false, "{}", text_of(&bare));
        let object = call(s, sales_card(json!({ "file": { "path": "sales.csv" } })));
        assert_eq!(object["result"]["isError"], false, "{}", text_of(&object));
        assert_eq!(*asked.borrow(), ["sales.csv", "sales.csv"]);
        let (bare, object) = (text_of(&bare), text_of(&object));
        assert!(bare.contains(tiles_intent::BARE_PATH), "{bare}");
        assert!(!object.contains(tiles_intent::BARE_PATH), "{object}");
        // The values of a file's rows stay here either way (ADR-170).
        for text in [&bare, &object] {
            assert!(
                text.contains(
                    "The rows came from a local file, so the values on the card stay on this \
                     machine"
                ),
                "{text}"
            );
            assert!(!text.contains("396"), "{text}");
        }
        // A card under rows is read the same way.
        let mut board = sales_card(json!({ "file": "sales.csv" }));
        board["rows"] = json!([[sales_card(json!({ "file": "by-region.csv" }))]]);
        board["dashboard"] = json!({ "title": "2026 sales" });
        let r = call(s, board);
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        assert_eq!(asked.borrow()[2..], ["sales.csv", "by-region.csv"]);
        // The path's own rules are checked before any file is asked for.
        let before = asked.borrow().len();
        for (path, want) in [
            (
                "sales.txt",
                "data.file.path: is not a .csv, .json or .jsonl file;",
            ),
            ("", "data.file.path: is empty;"),
            (
                "sales\u{202e}.csv",
                "data.file.path: holds a control or invisible character;",
            ),
        ] {
            let r = call(s, sales_card(json!({ "file": path })));
            assert_eq!(r["result"]["isError"], true, "{path:?}");
            let text = text_of(&r);
            assert!(
                text.starts_with(&format!("Tiles' chart refused: {want}")),
                "{text}"
            );
        }
        assert_eq!(
            asked.borrow().len(),
            before,
            "no refused path was asked for"
        );
    });
}

/// A model sent `"dashboard": "2026 sales dashboard"` and was refused with
/// "dashboard must be an object". Text under `dashboard` can only be its
/// title, so it is read as one, with a note (ADR-207).
#[test]
fn text_under_dashboard_is_read_as_its_title() {
    with_server(false, &no_omni, |s| {
        let card = |title: &str| {
            let mut v: Value = serde_json::from_str(INTENT).unwrap();
            v["title"] = json!(title);
            v
        };
        let mut args = card("Signups");
        args["row"] = json!([card("Orders")]);
        args["dashboard"] = json!({ "title": "2026 sales dashboard" });
        let object = text_of(&call(s, args.clone()));
        args["dashboard"] = json!("2026 sales dashboard");
        let r = call(s, args.clone());
        assert_eq!(r["result"]["isError"], false, "{}", text_of(&r));
        let bare = text_of(&r);
        assert!(
            bare.starts_with("Tiles drew a dashboard \"2026 sales dashboard\" of 2 cards "),
            "{bare}"
        );
        assert!(bare.contains(card::BARE_TITLE), "{bare}");
        assert!(!object.contains(card::BARE_TITLE), "{object}");
        // But for the note and the picture's id, the two calls answer alike.
        let same = |text: &str| {
            let id = text.split("(id ").nth(1).unwrap()[..6].to_string();
            text.replace(&id, "------")
                .replace(&format!("{} ", card::BARE_TITLE), "")
                .replace(&format!("\n{}", card::BARE_TITLE), "")
                .replace(card::BARE_TITLE, "")
        };
        assert_eq!(same(&bare).lines().next(), same(&object).lines().next());
        assert_eq!(
            bare.matches("[tile:").count(),
            object.matches("[tile:").count()
        );
        // The title's own rules are the object form's.
        args["dashboard"] = json!("A\u{1b}[2J");
        let text = text_of(&call(s, args.clone()));
        assert!(
            text.starts_with(
                "Tiles' chart refused: dashboard.title: contains the control character U+001B"
            ),
            "{text}"
        );
        // Anything else under dashboard is refused by its kind.
        for (bad, what) in [
            (json!(["2026 sales"]), "a list"),
            (json!(2026), "a number"),
            (json!(true), "true or false"),
        ] {
            args["dashboard"] = bad;
            assert_eq!(
                text_of(&call(s, args.clone())),
                format!(
                    "Tiles' chart refused: dashboard: is {what}, but dashboard is an object; \
                     send dashboard as {{\"title\": \"...\"}}, with a note beside the title if \
                     it needs one"
                )
            );
        }
        // A title or a row of the wrong kind says the kind.
        args["dashboard"] = json!({ "title": ["2026 sales"] });
        let text = text_of(&call(s, args.clone()));
        assert!(
            text.starts_with(
                "Tiles' chart refused: dashboard.title: is a list, but dashboard.title is text; "
            ),
            "{text}"
        );
        args["dashboard"] = json!("2026 sales");
        args["row"] = card("Orders");
        let text = text_of(&call(s, args));
        assert!(
            text.starts_with(
                "Tiles' chart refused: row: is an object, but row is a list of cards; "
            ),
            "{text}"
        );
    });
}

/// The refusals the live runs met, through the server: each names the key
/// by its path from the call down, what kind of value sits there, and the
/// shape that passes, with no type of the server and no value of the call
/// (ADR-207).
#[test]
fn the_refusals_seen_live_name_the_key_and_the_fix() {
    let one_source = "data holds exactly one of rows, omni, warehouse or file";
    let rows = json!([
        { "month": "2026-01", "revenue": 396_000 },
        { "month": "2026-02", "revenue": 421_100 }
    ]);
    // What a helper returning {data, fields} gives when it is put under data.
    let nested = json!({ "data": { "rows": rows }, "fields": { "x": "month", "y": "revenue" } });
    let unnest = "send what data.data holds as data itself, such as {\"rows\": [...]}, and keep \
                  a card's other keys, such as fields, beside data";
    with_server(false, &no_omni, |s| {
        let mut board = sales_card(nested.clone());
        board["dashboard"] = json!({ "title": "2026 sales dashboard" });
        board["rows"] = json!([[sales_card(json!({ "rows": rows }))]]);
        assert_eq!(
            text_of(&call(s, board.clone())),
            format!(
                "Tiles' chart refused: data.data: is data nested inside data beside fields, \
                 and {one_source}; {unnest}"
            )
        );
        board["data"] = json!({ "rows": rows });
        board["rows"] = json!([[sales_card(nested.clone())]]);
        assert_eq!(
            text_of(&call(s, board.clone())),
            format!(
                "Tiles' chart refused: rows[0][0].data.data: is data nested inside data beside \
                 fields, and {one_source}; {unnest}"
            )
        );
        board["rows"] = json!([[sales_card(json!({ "file": ["sales.csv", "csv"] }))]]);
        assert_eq!(
            text_of(&call(s, board.clone())),
            "Tiles' chart refused: rows[0][0].data.file: is a list, but data.file is an object; \
             send data.file as {\"path\": \"rows.csv\"}, naming a CSV, JSON or JSON lines file \
             inside the working folder"
        );
        // A call that holds only the dashboard's keys has no first card.
        let only = json!({
            "dashboard": { "title": "2026 sales dashboard" },
            "rows": [[sales_card(json!({ "rows": rows }))]]
        });
        assert_eq!(
            text_of(&call(s, only)),
            "Tiles' chart refused: arguments: holds only rows and dashboard, and no card of its \
             own; send the first card's form, title, claim, fields and data as keys of the call \
             itself, beside row, rows and dashboard, and only the other cards under row or rows"
        );
        for said in [
            "struct",
            "FileSource",
            "expected",
            "invalid",
            "396",
            "sales.csv",
        ] {
            for card in [
                sales_card(nested.clone()),
                sales_card(json!({ "file": ["sales.csv", "csv"] })),
                sales_card(json!({ "file": { "name": "sales.csv" } })),
                sales_card(json!({})),
            ] {
                let text = text_of(&call(s, card));
                assert!(text.starts_with("Tiles' chart refused: data"), "{text}");
                assert!(!text.contains(said), "{said} in {text}");
            }
        }
    });
}

/// Once the composed screen gave its session up (ADR-230), nothing draws
/// over a block's rows any more, so the session's next chart takes the
/// text route: no block, the PNG's path to give, and a line that says why.
/// Another session's give-up, or a server of no session, changes nothing.
#[test]
fn a_chart_after_the_composed_screen_gave_up_takes_the_text_route() {
    let dir = std::env::temp_dir().join(format!("tiles-mcp-gave-up-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let painter = FakePainter;
    let reply = |session: Option<u64>| {
        let look = move || Look {
            session,
            ..Look::default()
        };
        let server = Server {
            painter: &painter,
            fetch: &no_omni,
            browse: None,
            sources: Vec::new(),
            panes: None,
            cache: Ok(Cache::open(&dir).unwrap()),
            drawn: std::cell::RefCell::default(),
            look: &look,
            draw: Draw::Block,
            shared: Vec::new(),
            env: &no_env,
        };
        text_of(&call(&server, serde_json::from_str(INTENT).unwrap()))
    };
    let before = reply(Some(0xabc));
    // The block's opening fence, on a line of its own.
    let fence = "\n```tiles\n";
    assert!(
        before.contains(fence) && before.contains("[tile:"),
        "{before}"
    );
    // The file `tiles run` leaves for session abc as it gives up.
    std::fs::write(dir.join("gave-up-0000000000000abc"), "").unwrap();
    for (session, gave_up) in [(Some(0xabc), true), (Some(0xabd), false), (None, false)] {
        let text = reply(session);
        assert_eq!(text.contains(fence), !gave_up, "{session:?}: {text}");
        assert_eq!(text.contains("[tile:"), !gave_up, "{session:?}: {text}");
        for said in [
            "Tiles stopped drawing cards in this terminal",
            " The card was saved as a PNG; give the user its path.",
        ] {
            assert_eq!(text.contains(said), gave_up, "{session:?}: {said}: {text}");
        }
        assert!(!text.contains("shows no pictures"), "{session:?}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
