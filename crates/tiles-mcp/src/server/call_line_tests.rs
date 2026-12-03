//! How each agent shows a Tiles call above the card (ADR-116), from each
//! agent's own rule for naming an MCP tool and listing its arguments, read in
//! the agent's code, applied to the `tools/list` this server sends.
//!
//! `fixtures/agents/call-lines.json` holds each agent's call line as recorded
//! from its own bytes, with the server, tool and arguments it was shown: the
//! rules here must give those lines back, so a rule that drifts from the
//! agent fails before it judges anything.

use serde_json::{Value, json};

use super::{tools, wire};
use crate::card::Painter;
use crate::card::tests::FakePainter;
use crate::source::{Offer, Reach, Tool};

/// The name the server goes by in every config `tiles setup` writes.
const SERVER: &str = "tiles";

/// `OpenCode` 1.19.6's name for an MCP tool: `w0(server) + "_" + w0(tool)`,
/// where `w0` turns each character outside `[a-zA-Z0-9_-]` into `_`.
fn opencode_name(server: &str, tool: &str) -> String {
    let clean = |s: &str| {
        s.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect::<String>()
    };
    format!("{}_{}", clean(server), clean(tool))
}

/// `OpenCode` 1.19.6's row for a tool it has no renderer of its own for: `⚙`,
/// the name, and every argument holding a string, a number or a boolean as
/// `[key=value, …]` in the call's own order (its TUI's `Fr`).
fn opencode_line(server: &str, tool: &str, args: &Args) -> String {
    let shown: Vec<String> = args
        .iter()
        .filter_map(|(k, v)| match v {
            Value::String(s) => Some(format!("{k}={s}")),
            Value::Number(n) => Some(format!("{k}={n}")),
            Value::Bool(b) => Some(format!("{k}={b}")),
            _ => None,
        })
        .collect();
    let name = opencode_name(server, tool);
    if shown.is_empty() {
        format!("⚙ {name} ")
    } else {
        format!("⚙ {name} [{}]", shown.join(", "))
    }
}

/// Claude Code 2.1.334's name for an MCP tool in the transcript:
/// `<server> - <annotations.title, else the tool's name> (MCP)`, white space
/// folded.
fn claude_name(server: &str, tool: &Value) -> String {
    let title = tool["annotations"]["title"]
        .as_str()
        .filter(|t| !t.is_empty())
        .or_else(|| tool["name"].as_str())
        .unwrap_or_default();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{server} - {title} (MCP)")
}

/// Codex 0.172.0's line for a finished MCP call: `• Called <server>.<tool>`,
/// the arguments kept behind "+ Show details".
fn codex_line(server: &str, tool: &str) -> String {
    format!("• Called {server}.{tool}")
}

/// Claude Code 2.1.333's line while an MCP call runs, inline: `Calling
/// <server>…`, with no tool name.
fn claude_line(server: &str) -> String {
    format!("Calling {server}…")
}

/// A call's arguments in the order the model sent them.
type Args = Vec<(String, Value)>;

/// The line `agent`'s rule gives for this call, or `None` for an agent no
/// rule here covers.
fn line_of(agent: &str, server: &str, tool: &str, args: &Args) -> Option<String> {
    if agent.starts_with("OpenCode") {
        Some(opencode_line(server, tool, args))
    } else if agent.starts_with("Codex") {
        Some(codex_line(server, tool))
    } else if agent.starts_with("Claude") {
        Some(claude_line(server))
    } else {
        None
    }
}

/// The tools a client reads: the `tools/list` result as it goes over the
/// wire, parsed again.
fn listed(reach: &Reach) -> Vec<Value> {
    let back: Value = serde_json::from_str(&wire(&tools(&FakePainter.forms(), reach))).unwrap();
    back["tools"].as_array().unwrap().clone()
}

/// The keys of the JSON object `text`, in the order its bytes carry them:
/// a string at the object's own depth followed by `:`.
fn keys_in(text: &str) -> Vec<String> {
    let (mut depth, mut keys, mut chars) = (0, Vec::new(), text.char_indices().peekable());
    while let Some((i, c)) = chars.next() {
        match c {
            '{' | '[' => depth += 1,
            '}' | ']' => depth -= 1,
            '"' => {
                let mut end = i + 1;
                while let Some((j, d)) = chars.next() {
                    if d == '\\' {
                        chars.next();
                    } else if d == '"' {
                        end = j;
                        break;
                    }
                }
                if depth == 1 && chars.peek().map(|&(_, d)| d) == Some(':') {
                    keys.push(serde_json::from_str(&text[i..=end]).unwrap());
                }
            }
            _ => {}
        }
    }
    keys
}

/// The chart schema's keys in the order the wire carries them.
fn schema_keys(tool: &Value) -> Vec<String> {
    keys_in(&wire(&tool["inputSchema"]["properties"]))
}

fn chart_tool(reach: &Reach) -> Value {
    listed(reach)
        .into_iter()
        .find(|t| t["title"] == "Draw a chart")
        .expect("the chart tool")
}

/// A model that sends the keys the tool's schema lists, in the schema's
/// order, from the card it means to draw: the scripted model of the live
/// runs with `MODEL_ORDER=schema`.
fn as_asked(tool: &Value, card: &Value) -> Args {
    schema_keys(tool)
        .into_iter()
        .filter_map(|k| card.get(&k).cloned().map(|v| (k, v)))
        .collect()
}

/// The maintainer's card of 2 December: the one the screenshot shows.
fn owner_card() -> Value {
    json!({
        "v": 1, "form": "column", "title": "Signups rose to 310 in W5",
        "claim": { "kind": "change", "tone": "good" },
        "fields": { "x": "week", "y": "signups" }, "highlight": ["W5"],
        "data": { "rows": [ { "week": "W4", "signups": 240 }, { "week": "W5", "signups": 310 } ] }
    })
}

fn warehouse() -> Offer {
    let tool = |name: &'static str, title: &'static str| Tool {
        name,
        title,
        description: "",
        input: json!({ "type": "object" }),
    };
    Offer {
        name: "warehouse",
        origin: "BigQuery",
        tools: vec![
            tool("warehouse_models", "dbt models"),
            tool("warehouse_columns", "Columns"),
        ],
        instruction: String::new(),
        chart_line: String::new(),
        tool_timeout: std::time::Duration::from_secs(1),
    }
}

/// Every tool a session can list: Omni's and a source's included (a stand-in
/// warehouse, since no source ships in this repository).
fn every_tool() -> Vec<Value> {
    listed(&Reach {
        omni: true,
        offers: vec![warehouse()],
    })
}

/// One agent's recorded call line.
struct Recorded {
    agent: String,
    server: String,
    tool: String,
    args: Args,
    line: String,
}

fn recorded() -> Vec<Recorded> {
    let file: Value =
        serde_json::from_str(include_str!("../../../../fixtures/agents/call-lines.json")).unwrap();
    file["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| Recorded {
            agent: r["agent"].as_str().unwrap().into(),
            server: r["server"].as_str().unwrap().into(),
            tool: r["tool"].as_str().unwrap().into(),
            args: r["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| (p[0].as_str().unwrap().into(), p[1].clone()))
                .collect(),
            line: r["line"].as_str().unwrap().into(),
        })
        .collect()
}

#[test]
fn each_agents_rule_gives_back_its_recorded_line() {
    let lines = recorded();
    for agent in ["OpenCode", "Codex", "Claude"] {
        assert!(lines.iter().any(|r| r.agent.starts_with(agent)), "{agent}");
    }
    for r in &lines {
        assert_eq!(
            line_of(&r.agent, &r.server, &r.tool, &r.args).as_deref(),
            Some(r.line.as_str()),
            "{}",
            r.agent
        );
    }
}

#[test]
fn opencode_shows_the_chart_as_tiles_chart_with_the_title_first() {
    let tool = chart_tool(&Reach::default());
    let name = tool["name"].as_str().unwrap();
    assert_eq!(
        opencode_line(SERVER, name, &as_asked(&tool, &owner_card())),
        "⚙ tiles_chart [title=Signups rose to 310 in W5, form=column]"
    );
}

#[test]
fn codex_shows_the_chart_as_tiles_chart() {
    let tool = chart_tool(&Reach::default());
    assert_eq!(
        codex_line(SERVER, tool["name"].as_str().unwrap()),
        "• Called tiles.chart"
    );
}

#[test]
fn no_agent_shows_the_product_twice_in_a_tool_name() {
    for tool in every_tool() {
        let name = tool["name"].as_str().unwrap();
        let opencode = opencode_name(SERVER, name);
        let codex = codex_line(SERVER, name);
        let claude = claude_name(SERVER, &tool);
        for shown in [&opencode, &codex, &claude] {
            assert_eq!(shown.to_lowercase().matches("tiles").count(), 1, "{shown}");
        }
    }
}

#[test]
fn claude_shows_each_tool_by_a_title_of_its_own() {
    let names: Vec<String> = every_tool()
        .iter()
        .map(|t| claude_name(SERVER, t))
        .collect();
    assert_eq!(
        names,
        [
            "tiles - Chart (MCP)",
            "tiles - Theme (MCP)",
            "tiles - Omni topics (MCP)",
            "tiles - Omni topic fields (MCP)",
            "tiles - dbt models (MCP)",
            "tiles - Columns (MCP)",
        ]
    );
}

#[test]
fn the_chart_schema_asks_for_the_title_first_and_no_version() {
    for reach in [Reach::default(), Reach::omni(true)] {
        let tool = chart_tool(&reach);
        let keys = schema_keys(&tool);
        assert_eq!(keys[..2], ["title", "form"], "{keys:?}");
        assert!(!keys.iter().any(|k| k == "v"), "{keys:?}");
        let card = &tool["inputSchema"]["properties"]["row"]["items"];
        assert!(card["properties"].get("v").is_none());
        assert!(!card["required"].as_array().unwrap().contains(&json!("v")));
    }
}

#[test]
fn the_wire_writes_title_and_form_first_and_is_otherwise_serde_jsons() {
    let plain =
        json!({ "b": 1, "a": [{ "z": null, "y": "\u{1b}\"q\u{2028}" }], "c": { "d": 1.5 } });
    assert_eq!(wire(&plain), plain.to_string());
    let asked = json!({ "v": 1, "form": "column", "claim": {}, "title": "T" });
    assert_eq!(
        wire(&asked),
        r#"{"title":"T","form":"column","claim":{},"v":1}"#
    );
}
