//! The JSON Schema of a chart intent, as the MCP tool publishes it (ADR-003).
//!
//! It is built from the same constants and enums the parser checks against
//! ([`crate::MAX_TITLE_CHARS`], [`crate::ClaimKind::ALL`], the source limits),
//! and the form list comes from the engine's form files through [`FormEntry`],
//! so the schema a model reads and the parser that judges it cannot drift. The
//! tests below hold the two together: every key the schema names is one the
//! parser accepts, every key it requires is one the parser requires, and every
//! limit it states is the limit the parser enforces.

use serde_json::{Value, json};

use crate::source::{
    DEFAULT_OMNI_LIMIT, MAX_COLUMNS as MAX_OMNI_FIELDS, MAX_FILE_BYTES, MAX_NAME_CHARS,
    MAX_PATH_CHARS, MAX_SQL_BYTES,
};
use crate::{
    Against, ClaimKind, LIST_ROLES, MAX_AXIS_CHARS, MAX_HIGHLIGHT, MAX_NOTE_CHARS,
    MAX_QUARTER_CHARS, MAX_ROWS, MAX_SUBTITLE_CHARS, MAX_TARGET_LABEL_CHARS, MAX_TEXT_CHARS,
    MAX_TITLE_CHARS, MAX_Y_MEASURES, MEASURES_TOLD_APART, QUARTERS, SCHEMA_VERSION, Scale, Tone,
    Unit,
};

/// One role a form declares, as the schema describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleEntry {
    /// The key under `fields`.
    pub name: String,
    /// Whether the form needs it.
    pub required: bool,
    /// What the column must hold and mean.
    pub doc: String,
}

/// One chart form, as the schema describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormEntry {
    /// The value of `form`.
    pub name: String,
    /// When to use it.
    pub summary: String,
    /// The roles it fills.
    pub roles: Vec<RoleEntry>,
}

/// The JSON Schema of an intent for the given forms.
#[must_use]
#[allow(clippy::too_many_lines)] // One JSON literal; split up, the schema would no longer read as one document.
pub fn intent_schema(forms: &[FormEntry]) -> Value {
    let form_names: Vec<&str> = forms.iter().map(|f| f.name.as_str()).collect();
    let mut role_names: Vec<&str> = forms
        .iter()
        .flat_map(|f| f.roles.iter().map(|r| r.name.as_str()))
        .collect();
    role_names.sort_unstable();
    role_names.dedup();
    let mut role_props = serde_json::Map::new();
    for role in role_names {
        let users: Vec<&str> = forms
            .iter()
            .filter(|f| f.roles.iter().any(|r| r.name == role))
            .map(|f| f.name.as_str())
            .collect();
        if role == "y" {
            role_props.insert(
                role.to_string(),
                json!({
                    "description": format!(
                        "The column for the `y` role ({}), or a list of 2 or more measure columns \
                         (omitting `series`) for wide rows such as Omni or warehouse queries on \
                         multi-series forms. Colour tells at most {MEASURES_TOLD_APART} measures \
                         apart, one fewer beside a highlight on columns, stacks and shares, and \
                         one fewer again on bar-line, whose line takes a colour of its own; \
                         up to {MAX_Y_MEASURES} on small-multiples",
                        users.join(", ")
                    ),
                    "oneOf": [
                        { "type": "string", "maxLength": MAX_TEXT_CHARS },
                        {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": MAX_Y_MEASURES,
                            "items": { "type": "string", "maxLength": MAX_TEXT_CHARS },
                        },
                    ],
                }),
            );
        } else if let Some(&(_, most)) = LIST_ROLES.iter().find(|(r, _)| *r == role) {
            let what = if role == "trend" {
                "The columns of a row's small trend line, oldest period first, such as \
                 [\"w1\", \"w2\", \"w3\"], each row holding one number per period"
            } else {
                "The other columns the table shows, in the order listed, such as \
                 [\"fail rate\", \"p95\"]; a column no role names is not shown"
            };
            role_props.insert(
                role.to_string(),
                json!({
                    "description": format!("{what} ({}); at most {most}", users.join(", ")),
                    "oneOf": [
                        { "type": "string", "maxLength": MAX_TEXT_CHARS },
                        {
                            "type": "array",
                            "minItems": 1,
                            "maxItems": most,
                            "items": { "type": "string", "maxLength": MAX_TEXT_CHARS },
                        },
                    ],
                }),
            );
        } else {
            role_props.insert(
                role.to_string(),
                json!({
                    "type": "string",
                    "maxLength": MAX_TEXT_CHARS,
                    "description": format!("The column for the `{role}` role ({})", users.join(", ")),
                }),
            );
        }
    }
    let text = |max: usize, description: &str| json!({ "type": "string", "maxLength": max, "description": description });
    let mut schema = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "form", "claim", "fields", "data", "v"],
        "properties": {
            "title": text(MAX_TITLE_CHARS, "The finding in words, such as \"Signups dipped in W3\". Plain text"),
            "form": {
                "type": "string",
                "enum": form_names,
                "description": "The chart form; each form's roles are listed in the tool description",
            },
            "subtitle": text(MAX_SUBTITLE_CHARS, "Optional second line: the unit, period or source"),
            "claim": {
                "type": "object",
                "additionalProperties": false,
                "required": ["kind", "tone"],
                "properties": {
                    "kind": {
                        "type": "string",
                        "enum": ClaimKind::ALL.iter().map(|k| k.name()).collect::<Vec<_>>(),
                        "description": "What kind of finding the title states",
                    },
                    "tone": {
                        "type": "string",
                        "enum": Tone::ALL.iter().map(|t| t.name()).collect::<Vec<_>>(),
                        "description": "Whether the finding is good, bad or neither; it picks the accent colour",
                    },
                },
            },
            "fields": {
                "type": "object",
                "description": "Which column fills each role the form declares",
                "properties": role_props,
                "additionalProperties": { "type": "string", "maxLength": MAX_TEXT_CHARS },
            },
            "highlight": {
                "type": "array",
                "maxItems": MAX_HIGHLIGHT,
                "items": { "type": ["string", "number"] },
                "description": "Only when the title makes a claim about items it names: the values the title names, exactly as they appear in the data, and only these marks get the accent. \"Signups dropped in W3\" highlights W3; a plain trend or overview such as \"Monthly signups\" sends no highlight, so one series draws every mark in the accent and several series keep their category colours. The title names a value as written, or a date period by its month or quarter (\"July\" names 2026-07-01) when the card holds one period in that month or quarter, or a day by its month and day (\"July 4\" or \"July 4th\" names 2026-07-04); Tiles drops a value the title does not name. On bar-line, the line's column name highlights the line. Left out on grouped-bar or bar-line, Tiles highlights the line if the title names it, else the series if the title names exactly one",
            },
            "data": {
                "description": "Exactly one source: inline rows, an Omni topic Tiles queries itself, a warehouse SELECT Tiles checks and runs itself, or a CSV or JSON file in the working folder Tiles reads itself",
                "oneOf": [
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["rows"],
                        "properties": {
                            "rows": {
                                "type": "array",
                                "minItems": 1,
                                "maxItems": MAX_ROWS,
                                "items": {
                                    "type": "object",
                                    "additionalProperties": { "type": ["string", "number", "null"] },
                                },
                                "description": "Aggregated rows, one object per row keyed by column name, never a list. Give full values (128000, not 128 for $128K); Tiles abbreviates them",
                            },
                        },
                    },
                    {
                        "type": "object",
                        "additionalProperties": false,
                        "required": ["omni"],
                        "properties": {
                            "omni": {
                                "type": "object",
                                "additionalProperties": false,
                                "required": ["topic", "fields"],
                                "properties": {
                                    "topic": { "type": "string", "maxLength": MAX_NAME_CHARS, "description": "A topic name as `tiles omni topics` lists it" },
                                    "fields": {
                                        "type": "array",
                                        "minItems": 1,
                                        "maxItems": MAX_OMNI_FIELDS,
                                        "items": { "type": "string", "maxLength": MAX_NAME_CHARS },
                                        "description": "Fully qualified fields (view.field, view.date[week]) as `tiles omni fields` lists them; the chart's fields name these",
                                    },
                                    "sorts": {
                                        "type": "array",
                                        "items": {
                                            "type": "object",
                                            "additionalProperties": false,
                                            "required": ["field"],
                                            "properties": {
                                                "field": { "type": "string", "maxLength": MAX_NAME_CHARS },
                                                "desc": { "type": "boolean" },
                                            },
                                        },
                                    },
                                    "limit": {
                                        "type": "integer",
                                        "minimum": 1,
                                        "maximum": MAX_ROWS,
                                        "description": format!("Most rows to fetch, {DEFAULT_OMNI_LIMIT} when absent"),
                                    },
                                },
                            },
                        },
                    },
                ],
            },
            "v": { "type": "integer", "enum": [SCHEMA_VERSION], "description": "Schema version, always 1; this key and the others sit at the top level of the call, not nested under another key" },
        },
    });
    // The warehouse branch and the optional presentation keys (ADR-012,
    // ADR-031), added apart because one more nested literal passes the json!
    // macro's recursion limit.
    if let Some(sources) = schema["properties"]["data"]["oneOf"].as_array_mut() {
        sources.push(warehouse_branch());
        sources.push(file_branch());
    }
    schema["properties"]["unit"] = json!({
        "type": "string",
        "enum": Unit::ALL.iter().map(|u| u.name()).collect::<Vec<_>>(),
        "description": "Optional: the currency, percent sign, time or size written on every value, tick and tooltip of the y measure (31%, $262K, €8.2M, 250 ms, 1.5 s, 1.84 MB). Leave it out for counts such as users or orders. Give values in full units, not thousands or millions; percent values are given in points (4.1 for 4.1%, not 0.041), ms values in milliseconds, s values in seconds and bytes values in bytes; Tiles writes 1500 ms as 1.5 s and 1840000 bytes as 1.84 MB",
    });
    schema["properties"]["line_unit"] = json!({
        "type": "string",
        "enum": Unit::ALL.iter().map(|u| u.name()).collect::<Vec<_>>(),
        "description": "Optional, for a form with a line role drawn on its own scale beside bars: the sign written on every value of the line measure, as unit is for y (a count as bars with its rate as a percent line). Percent values are given in points",
    });
    schema["properties"]["scale"] = json!({
        "type": "string",
        "enum": Scale::ALL.iter().map(|s| s.name()).collect::<Vec<_>>(),
        "description": "Optional, for line, multi-line and scatter: log draws the y axis with powers of ten evenly apart, for values that span several of them, such as a loss falling from 2 to 0.02. Every value must be above zero",
    });
    schema["properties"]["note"] = text(
        MAX_NOTE_CHARS,
        "Optional short callout beside the first highlighted mark, such as \"Checkout bug, 4 to 9 Nov\". Needs highlight; refused where it cannot fit",
    );
    schema["properties"]["axis"] = text(
        MAX_AXIS_CHARS,
        "Optional title under a value axis drawn along the bottom, such as \"Minutes\" or \"€ thousand\": what the axis numbers count when unit cannot say it. The forms that draw one say so in the form list",
    );
    schema["properties"]["total"] = json!({
        "oneOf": [
            { "type": "string", "maxLength": MAX_TEXT_CHARS },
            { "type": "number" },
            { "enum": [false] },
        ],
        "description": "Waterfall and table only. On a waterfall: the x value of the last row when that row is the closing total, the opening value plus every change (such as \"This month\"), exactly as it appears in the data. Tiles draws that row as the total bar under its own name instead of adding a Total of its own. false when every row is a change, even one the rows before it add up to; left out, a last row the rows before it add up to is drawn as the closing total. On a table: the x value of the row that totals the others (such as \"All 23 tests\"), drawn last under a rule, with no bar or trend",
    });
    schema["properties"]["today"] = json!({
        "oneOf": [
            { "type": "number" },
            { "type": "string", "maxLength": MAX_TEXT_CHARS },
        ],
        "description": "Timeline only: where today falls, on the same scale as start and end: a number, or an ISO date or time such as \"2026-12-22\" when they are dates. Tiles draws a dashed rule there, named today",
    });
    schema["properties"]["target"] = json!({
        "oneOf": [
            { "type": "number" },
            {
                "type": "object",
                "additionalProperties": false,
                "required": ["value"],
                "properties": {
                    "value": { "type": "number" },
                    "label": { "type": "string", "maxLength": MAX_TARGET_LABEL_CHARS },
                },
            },
        ],
        "description": "Optional, for line, area, area-labelled, multi-line, column and band-line: a value drawn as a dashed rule across the plot with a short label, such as {\"value\": 300, \"label\": \"SLO\"} written \"SLO 300 ms\". On band-line the stretch of the outer band past it takes red when the claim is bad",
    });
    schema["properties"]["step"] = json!({
        "type": "boolean",
        "description": "Optional, for line, area, area-labelled and multi-line: true when each value holds until the next, such as replicas running or a price, drawn as steps rather than slopes",
    });
    let quarter = |which: &str| {
        text(
            MAX_QUARTER_CHARS,
            &format!("Optional name of the {which} quarter, such as \"slow and failing\""),
        )
    };
    schema["properties"]["quadrants"] = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["x", "y"],
        "properties": {
            "x": { "type": "number", "description": "The x value the upright dashed rule stands at, such as a latency target" },
            "y": { "type": "number", "description": "The y value the level dashed rule runs at, such as an error budget" },
            "top_left": quarter("top left"),
            "top_right": quarter("top right"),
            "bottom_left": quarter("bottom left"),
            "bottom_right": quarter("bottom right"),
        },
        "description": "Scatter only: two dashed rules that cut the plot into four quarters at an x and a y value, each quarter optionally named in its corner. The rules are drawn even where every point sits on one side",
    });
    schema["properties"]["against"] = json!({
        "type": "string",
        "enum": Against::ALL.iter().map(|a| a.name()).collect::<Vec<_>>(),
        "description": "Optional, for big-number: first sets a scorecard's change against its first row, not the row before the last, for the change over every row sent: rows from Sep to Dec read \"+$44K (+12%) vs Sep\". Send the rows of the span the change is over, such as a quarter",
    });
    schema
}

/// Lets the file source of `data`'s schema be text: text under `data.file`
/// is read as the file's path (ADR-207).
fn file_as_text(data: &mut Value) {
    for source in data["oneOf"].as_array_mut().into_iter().flatten() {
        if let Some(file) = source["properties"].get_mut("file") {
            file["type"] = json!(["object", "string"]);
        }
    }
}

/// The intent schema as a harness that checks each call against it before
/// Tiles reads the call must hold it (Pi 1.7.0 refuses such a call itself):
/// it refuses nothing [`crate::parse_request`] takes. Where the parser fills
/// a key, reads it leniently or cuts it, the key is left free and its
/// description says what to send: only `form`, `fields` and `data` are
/// required; any key is let through, since Tiles leaves out the ones it does
/// not take; `v`, `claim` and `unit` take any value; the texts Tiles cuts
/// state their limit in words, and those but the title may be null, as may
/// `total` and `today`; `data.file` may be the path as text (ADR-207); and
/// `highlight` takes null, one value or any number of them of any kind, Tiles
/// keeping the first it can draw.
#[must_use]
pub fn taken_schema(forms: &[FormEntry]) -> Value {
    let mut schema = intent_schema(forms);
    if let Some(o) = schema.as_object_mut() {
        o.remove("additionalProperties");
        o.insert("required".into(), json!(["form", "fields", "data"]));
    }
    let props = &mut schema["properties"];
    let said = |v: &Value| v["description"].as_str().unwrap_or_default().to_string();
    props["v"] = json!({ "description": format!("{}. Tiles reads any version as {SCHEMA_VERSION}", said(&props["v"])) });
    for (key, max) in [
        ("title", MAX_TITLE_CHARS),
        ("subtitle", MAX_SUBTITLE_CHARS),
        ("note", MAX_NOTE_CHARS),
        ("axis", MAX_AXIS_CHARS),
    ] {
        if let Some(o) = props[key].as_object_mut() {
            o.remove("maxLength");
            if key != "title" {
                o.insert("type".into(), json!(["string", "null"]));
            }
        }
        props[key]["description"] = format!(
            "{}. At most {max} characters; Tiles cuts a longer one",
            said(&props[key])
        )
        .into();
    }
    props["quadrants"]["type"] = json!(["object", "null"]);
    for key in QUARTERS {
        let name = &mut props["quadrants"]["properties"][key];
        if let Some(o) = name.as_object_mut() {
            o.remove("maxLength");
            o.insert("type".into(), json!(["string", "null"]));
        }
        name["description"] = format!(
            "{}. At most {MAX_QUARTER_CHARS} characters; Tiles cuts a longer one",
            said(name)
        )
        .into();
    }
    for key in ["total", "today"] {
        if let Some(branches) = props[key]["oneOf"].as_array_mut() {
            branches.push(json!({ "type": "null" }));
        }
    }
    file_as_text(&mut props["data"]);
    if let Some(branches) = props["target"]["oneOf"].as_array_mut() {
        if let Some(label) = branches
            .get_mut(1)
            .and_then(|b| b["properties"]["label"].as_object_mut())
        {
            label.remove("maxLength");
            label.insert("type".into(), json!(["string", "null"]));
        }
        branches.push(json!({ "type": ["string", "null"] }));
    }
    props["target"]["description"] = format!(
        "{}. A label past {MAX_TARGET_LABEL_CHARS} characters is cut; text holding a number is read as it",
        said(&props["target"])
    )
    .into();
    props["step"] = json!({
        "type": ["boolean", "string", "null"],
        "description": format!("{}. Tiles reads the text true or false as it", said(&props["step"])),
    });
    let names = |list: Vec<&str>| list.join(", ");
    let kinds = names(ClaimKind::ALL.iter().map(|k| k.name()).collect());
    let tones = names(Tone::ALL.iter().map(|t| t.name()).collect());
    let claim = props["claim"]["properties"].clone();
    props["claim"] = json!({
        "description": "The finding the title states. Tiles reads a missing or unknown kind as compare and tone as neutral",
        "properties": {
            "kind": { "description": format!("{}: one of {kinds}", said(&claim["kind"])) },
            "tone": { "description": format!("{}: one of {tones}", said(&claim["tone"])) },
        },
    });
    let units = names(Unit::ALL.iter().map(|u| u.name()).collect());
    for (key, read) in READ_TOO {
        let was = said(&props[key]);
        props[key] = json!({ "description": format!("{was}. Tiles reads {read} for any other") });
    }
    for key in ["unit", "line_unit"] {
        props[key] = json!({
            "description": format!(
                "{}. One of {units}; Tiles reads a sign or a word for one of them as that unit and draws the values without a unit for any other",
                said(&props[key])
            ),
        });
    }
    props["highlight"] = json!({
        "type": ["array", "string", "number", "null"],
        "description": format!(
            "{}. Tiles keeps the first {MAX_HIGHLIGHT}",
            said(&props["highlight"])
        ),
    });
    schema
}

/// The keys with a short list of values of which Tiles reads other words
/// too, each with what it reads: [`taken_schema`] keeps their descriptions
/// alone and says so.
const READ_TOO: [(&str, &str); 2] = [
    (
        "scale",
        "a word for a log scale as log and draws an even scale",
    ),
    (
        "against",
        "a word for the first row as first and sets the change against the row before the last",
    ),
];

/// The `data.warehouse` branch of the schema.
fn warehouse_branch() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["warehouse"],
        "properties": {
            "warehouse": {
                "type": "object",
                "additionalProperties": false,
                "required": ["sql"],
                "properties": {
                    "sql": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_SQL_BYTES,
                        "description": "One GoogleSQL SELECT; CTEs and joins allowed. Write a dbt model as {{ ref('fct_x') }}, which Tiles reads from target's build, and any other table as `project.dataset.table`. Name each result column the chart's fields use",
                    },
                    "target": {
                        "type": "string",
                        "pattern": "^(prod|dev|mr:[0-9]{1,9}(:full)?)$",
                        "description": "The dbt build the {{ ref(...) }} models are read from: prod, dev (the user's own build), mr:<iid> or mr:<iid>:full. Needed with a ref, refused without one; if the user has not said which, ask",
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_ROWS,
                        "description": format!("Most rows to fetch, {DEFAULT_OMNI_LIMIT} when absent"),
                    },
                },
            },
        },
    })
}

/// The `data.file` branch of the schema (ADR-170).
fn file_branch() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["file"],
        "properties": {
            "file": {
                "type": "object",
                "additionalProperties": false,
                "required": ["path"],
                "properties": {
                    "path": {
                        "type": "string",
                        "minLength": 1,
                        "maxLength": MAX_PATH_CHARS,
                        "description": format!("A file inside the working folder, relative to it or an absolute path inside it, with no part starting with a dot: .csv with a header line, .json holding one array of row objects, or .jsonl with one row object a line; at most {MAX_ROWS} rows and {} MB. To chart a command's output, write it to such a file first; Tiles runs no command", MAX_FILE_BYTES / (1024 * 1024)),
                    },
                },
            },
        },
    })
}

/// The form list in words, one form per line with its roles, for a tool
/// description a model reads.
#[must_use]
pub fn forms_text(forms: &[FormEntry]) -> String {
    forms
        .iter()
        .map(|f| {
            let roles: Vec<String> = f
                .roles
                .iter()
                .map(|r| {
                    if r.required {
                        r.name.clone()
                    } else {
                        format!("{}?", r.name)
                    }
                })
                .collect();
            format!("- {} ({}): {}", f.name, roles.join(", "), f.summary)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{FormEntry, RoleEntry, forms_text, intent_schema, taken_schema};
    use crate::{Against, ClaimKind, MAX_ROWS, Tone, Unit, parse, parse_request};

    fn forms() -> Vec<FormEntry> {
        vec![FormEntry {
            name: "column".into(),
            summary: "Values over a few periods".into(),
            roles: vec![
                RoleEntry {
                    name: "x".into(),
                    required: true,
                    doc: "Periods".into(),
                },
                RoleEntry {
                    name: "y".into(),
                    required: true,
                    doc: "Values".into(),
                },
            ],
        }]
    }

    fn full() -> Value {
        json!({
            "v": 1, "form": "column", "title": "Signups dipped in W3", "subtitle": "Weekly",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "week", "y": "signups" },
            "highlight": ["W3"], "unit": "percent", "line_unit": "percent", "scale": "log",
            "note": "Checkout bug", "axis": "Signups", "total": "W3", "today": 3,
            "target": { "value": 300, "label": "Goal" }, "step": true,
            "quadrants": { "x": 1, "y": 300, "top_right": "Busy weeks" },
            "against": "first",
            "data": { "rows": [{ "week": "W3", "signups": 298 }] }
        })
    }

    fn props(schema: &Value) -> Vec<String> {
        let mut keys: Vec<String> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn schema_names_exactly_the_keys_the_parser_reads() {
        let schema = intent_schema(&forms());
        let mut intent_keys: Vec<String> = full().as_object().unwrap().keys().cloned().collect();
        intent_keys.sort();
        assert_eq!(props(&schema), intent_keys);
        assert!(parse(&full().to_string()).is_ok());
    }

    /// The keys the parser accepts, read from its own refusal of an unknown
    /// key, so a key added to the parser fails this test until the schema
    /// names it too.
    fn parser_keys(json: &Value, at: &[&str]) -> Vec<String> {
        let mut probe = json.clone();
        let mut target = &mut probe;
        for k in at {
            target = &mut target[*k];
        }
        target["zz_probe"] = json!(1);
        let fix = parse_request(&probe.to_string()).unwrap_err().fix;
        let list = fix.strip_prefix("use ").unwrap();
        let mut keys: Vec<String> = list
            .split(", ")
            .flat_map(|k| k.split(" and "))
            .map(str::to_string)
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn schema_keys_are_the_parser_keys_at_every_level() {
        let schema = intent_schema(&forms());
        // The top level and the claim take any key and leave out the ones
        // they do not read, so their keys are the parser's own list.
        let mut keys: Vec<String> = crate::KEYS.iter().map(|k| (*k).to_string()).collect();
        keys.sort();
        assert_eq!(props(&schema), keys);
        assert_eq!(props(&schema["properties"]["claim"]), ["kind", "tone"]);
        let mut probe = full();
        probe["zz_probe"] = json!(1);
        probe["claim"]["zz_probe"] = json!(1);
        let read = parse_request(&probe.to_string()).unwrap();
        assert_eq!(
            read.notes,
            [
                "Tiles left out the keys it does not take: zz_probe.",
                "Tiles left out the claim keys it does not take: zz_probe."
            ]
        );
        let omni = json!({ "v": 1, "form": "column", "title": "t", "claim": { "kind": "rank", "tone": "good" },
            "fields": {}, "data": { "omni": { "topic": "orders", "fields": ["orders.count"] } } });
        let branch = &schema["properties"]["data"]["oneOf"][1]["properties"]["omni"];
        assert_eq!(props(branch), parser_keys(&omni, &["data", "omni"]));
        let warehouse = json!({ "v": 1, "form": "column", "title": "t", "claim": { "kind": "rank", "tone": "good" },
            "fields": {}, "data": { "warehouse": { "sql": "SELECT 1 AS n" } } });
        let branch = &schema["properties"]["data"]["oneOf"][2]["properties"]["warehouse"];
        assert_eq!(
            props(branch),
            parser_keys(&warehouse, &["data", "warehouse"])
        );
        let file = json!({ "v": 1, "form": "column", "title": "t", "claim": { "kind": "rank", "tone": "good" },
            "fields": {}, "data": { "file": { "path": "rows.csv" } } });
        let branch = &schema["properties"]["data"]["oneOf"][3]["properties"]["file"];
        assert_eq!(props(branch), parser_keys(&file, &["data", "file"]));
        let sources: Vec<String> = schema["properties"]["data"]["oneOf"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(props)
            .collect();
        assert_eq!(sources, ["rows", "omni", "warehouse", "file"]);
    }

    #[test]
    fn schema_requires_exactly_what_the_parser_requires() {
        let schema = intent_schema(&forms());
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        for key in props(&schema) {
            let mut intent = full();
            intent.as_object_mut().unwrap().remove(&key);
            // A note sits beside a highlighted mark, so it leaves with the highlight.
            if key == "highlight" {
                intent.as_object_mut().unwrap().remove("note");
            }
            // A model is asked for these, but without them the card still
            // draws: version 1, the measure as the title, the default claim.
            let filled = ["v", "title", "claim"].contains(&key.as_str());
            let refused = parse(&intent.to_string()).is_err();
            assert_eq!(
                refused,
                required.contains(&key.as_str()) && !filled,
                "dropping `{key}`"
            );
        }
    }

    #[test]
    fn the_taken_schema_requires_exactly_what_the_parser_requires() {
        let schema = taken_schema(&forms());
        assert!(schema.get("additionalProperties").is_none());
        for key in props(&schema) {
            let mut intent = full();
            intent.as_object_mut().unwrap().remove(&key);
            if key == "highlight" {
                intent.as_object_mut().unwrap().remove("note");
            }
            assert_eq!(
                parse(&intent.to_string()).is_err(),
                schema["required"].as_array().unwrap().contains(&json!(key)),
                "dropping `{key}`"
            );
        }
    }

    #[test]
    fn the_taken_schema_leaves_free_what_the_parser_reads_leniently() {
        let schema = taken_schema(&forms());
        let p = &schema["properties"];
        // Any value: the parser reads each of these as something it draws.
        for (key, odd) in [
            ("v", json!("two")),
            ("claim", json!("growth")),
            ("unit", json!(["euro"])),
            ("line_unit", json!(["euro"])),
        ] {
            let constraints: Vec<&String> = p[key]
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| !["description", "properties"].contains(&k.as_str()))
                .collect();
            assert!(constraints.is_empty(), "{key}: {constraints:?}");
            let mut intent = full();
            intent[key] = odd;
            assert!(parse(&intent.to_string()).is_ok(), "{key}");
        }
        for key in ["kind", "tone"] {
            assert_eq!(
                p["claim"]["properties"][key]
                    .as_object()
                    .unwrap()
                    .keys()
                    .collect::<Vec<_>>(),
                ["description"]
            );
        }
        // The texts Tiles cuts, and the highlight values past those it keeps.
        for (key, max) in [
            ("title", crate::MAX_TITLE_CHARS),
            ("subtitle", crate::MAX_SUBTITLE_CHARS),
            ("note", crate::MAX_NOTE_CHARS),
            ("axis", crate::MAX_AXIS_CHARS),
        ] {
            assert!(p[key].get("maxLength").is_none(), "{key}");
            assert!(
                p[key]["description"]
                    .as_str()
                    .unwrap()
                    .contains(&format!("At most {max} characters")),
                "{key}"
            );
        }
        assert!(p["highlight"].get("maxItems").is_none());
        assert!(p["highlight"].get("items").is_none());
        let mut intent = full();
        intent["highlight"] = json!("W3");
        intent["subtitle"] = Value::Null;
        assert!(parse(&intent.to_string()).is_ok());
        let mut timeline = full();
        timeline["today"] = Value::Null;
        assert!(parse(&timeline.to_string()).is_ok());
        assert!(
            p["today"]["oneOf"]
                .as_array()
                .unwrap()
                .contains(&json!({ "type": "null" })),
            "today: the parser reads null as no today"
        );
        // A null quadrants reads as none, so the schema lets it through.
        assert_eq!(p["quadrants"]["type"], json!(["object", "null"]));
        intent["quadrants"] = Value::Null;
        assert_eq!(parse(&intent.to_string()).unwrap().quadrants, None);
        // What the parser refuses stays refused.
        assert_eq!(p["form"], intent_schema(&forms())["properties"]["form"]);
        assert_eq!(p["fields"], intent_schema(&forms())["properties"]["fields"]);
        // Text under data.file is read as its path (ADR-207), so the file
        // source alone may be text; the rest of data is as the parser asks.
        let mut data = p["data"].clone();
        let file = &mut data["oneOf"][3]["properties"]["file"];
        assert_eq!(file["type"], json!(["object", "string"]));
        file["type"] = json!("object");
        assert_eq!(data, intent_schema(&forms())["properties"]["data"]);
        let mut intent = full();
        intent["data"] = json!({ "file": "rows.csv" });
        let read = parse_request(&intent.to_string()).unwrap();
        assert_eq!(read.file().map(|f| f.path.as_str()), Some("rows.csv"));
        for other in ["rows", "omni", "warehouse"] {
            intent["data"] = json!({ other: "rows.csv" });
            assert!(parse_request(&intent.to_string()).is_err(), "{other}");
        }
    }

    #[test]
    fn stated_text_limits_are_the_enforced_limits() {
        let schema = intent_schema(&forms());
        for key in ["title", "subtitle", "note", "axis"] {
            let max =
                usize::try_from(schema["properties"][key]["maxLength"].as_u64().unwrap()).unwrap();
            let mut at = full();
            at[key] = json!("a".repeat(max));
            assert!(parse(&at.to_string()).is_ok(), "{key} at the limit");
            at[key] = json!("a".repeat(max + 1));
            let cut = parse(&at.to_string()).unwrap();
            assert!(
                cut.notes
                    .contains(&format!("Tiles cut {key} to {max} characters.")),
                "{key} past the limit is cut: {:?}",
                cut.notes
            );
        }
    }

    #[test]
    fn stated_row_and_highlight_limits_are_the_enforced_limits() {
        let schema = intent_schema(&forms());
        let rows = &schema["properties"]["data"]["oneOf"][0]["properties"]["rows"];
        let max_rows = usize::try_from(rows["maxItems"].as_u64().unwrap()).unwrap();
        let mut intent = full();
        intent["data"]["rows"] = Value::Array(vec![json!({"week": "W3", "signups": 1}); max_rows]);
        assert!(parse(&intent.to_string()).is_ok());
        intent["data"]["rows"] =
            Value::Array(vec![json!({"week": "W3", "signups": 1}); max_rows + 1]);
        assert_eq!(parse(&intent.to_string()).unwrap_err().key, "data.rows");
        let max_hl = usize::try_from(
            schema["properties"]["highlight"]["maxItems"]
                .as_u64()
                .unwrap(),
        )
        .unwrap();
        let mut intent = full();
        intent["highlight"] = Value::Array(vec![json!("W3"); max_hl + 1]);
        let kept = parse(&intent.to_string()).unwrap();
        assert_eq!(kept.highlight.len(), max_hl, "the first are kept");
    }

    #[test]
    fn every_listed_claim_and_tone_parses() {
        let schema = intent_schema(&forms());
        let claim = &schema["properties"]["claim"]["properties"];
        assert_eq!(
            claim["kind"]["enum"].as_array().unwrap().len(),
            ClaimKind::ALL.len()
        );
        assert_eq!(
            claim["tone"]["enum"].as_array().unwrap().len(),
            Tone::ALL.len()
        );
        for kind in ClaimKind::ALL {
            for tone in Tone::ALL {
                let mut intent = full();
                intent["claim"] = json!({ "kind": kind.name(), "tone": tone.name() });
                let parsed = parse(&intent.to_string()).unwrap();
                assert_eq!((parsed.claim.kind, parsed.claim.tone), (kind, tone));
            }
        }
    }

    #[test]
    fn the_omni_branch_parses_as_a_request() {
        let schema = intent_schema(&forms());
        let omni = &schema["properties"]["data"]["oneOf"][1]["properties"]["omni"];
        let mut keys: Vec<&String> = omni["properties"].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(keys, ["fields", "limit", "sorts", "topic"]);
        let mut intent = full();
        intent["fields"] = json!({ "x": "orders.week", "y": "orders.count" });
        intent["data"] = json!({ "omni": {
            "topic": "orders", "fields": ["orders.week", "orders.count"],
            "sorts": [{ "field": "orders.week", "desc": false }], "limit": 12
        }});
        let request = parse_request(&intent.to_string()).unwrap();
        assert_eq!(request.omni().unwrap().topic, "orders");
    }

    #[test]
    fn the_warehouse_branch_parses_as_a_request_within_its_limits() {
        let schema = intent_schema(&forms());
        let warehouse = &schema["properties"]["data"]["oneOf"][2]["properties"]["warehouse"];
        assert_eq!(warehouse["required"], json!(["sql"]));
        let max = usize::try_from(
            warehouse["properties"]["sql"]["maxLength"]
                .as_u64()
                .unwrap(),
        )
        .unwrap();
        let mut intent = full();
        intent["fields"] = json!({ "x": "month", "y": "amount" });
        let sql = "SELECT month, amount FROM {{ ref('fct_payments') }} -- ";
        intent["data"] = json!({ "warehouse": {
            "sql": format!("{sql}{}", "x".repeat(max - sql.len())), "target": "mr:4521:full", "limit": 12
        }});
        let request = parse_request(&intent.to_string()).unwrap();
        assert_eq!(request.warehouse().unwrap().limit, Some(12));
        intent["data"]["warehouse"]["sql"] =
            json!(format!("{sql}{}", "x".repeat(max + 1 - sql.len())));
        assert_eq!(
            parse_request(&intent.to_string()).unwrap_err().key,
            "data.warehouse.sql"
        );
        let pattern = warehouse["properties"]["target"]["pattern"]
            .as_str()
            .unwrap();
        assert_eq!(pattern, "^(prod|dev|mr:[0-9]{1,9}(:full)?)$");
        let limit = &warehouse["properties"]["limit"];
        assert_eq!(limit["maximum"], json!(MAX_ROWS));
        intent["data"]["warehouse"]["sql"] = json!(sql);
        intent["data"]["warehouse"]["limit"] = json!(MAX_ROWS + 1);
        assert_eq!(
            parse_request(&intent.to_string()).unwrap_err().key,
            "data.warehouse.limit"
        );
    }

    #[test]
    fn the_file_branch_parses_as_a_request_within_its_limits() {
        let schema = intent_schema(&forms());
        let file = &schema["properties"]["data"]["oneOf"][3]["properties"]["file"];
        assert_eq!(file["required"], json!(["path"]));
        let max =
            usize::try_from(file["properties"]["path"]["maxLength"].as_u64().unwrap()).unwrap();
        let mut intent = full();
        intent["fields"] = json!({ "x": "month", "y": "amount" });
        intent["data"] = json!({ "file": { "path": format!("{}.csv", "a".repeat(max - 4)) } });
        let request = parse_request(&intent.to_string()).unwrap();
        assert!(request.file().is_some());
        intent["data"]["file"]["path"] = json!(format!("{}.csv", "a".repeat(max - 3)));
        assert_eq!(
            parse_request(&intent.to_string()).unwrap_err().key,
            "data.file.path"
        );
        assert_eq!(file["properties"]["path"]["minLength"], json!(1));
        intent["data"]["file"]["path"] = json!("");
        assert_eq!(
            parse_request(&intent.to_string()).unwrap_err().key,
            "data.file.path"
        );
    }

    #[test]
    fn forms_list_marks_optional_roles() {
        let mut forms = forms();
        forms[0].roles[1].required = false;
        assert_eq!(
            forms_text(&forms),
            "- column (x, y?): Values over a few periods"
        );
        let schema = intent_schema(&forms);
        assert_eq!(schema["properties"]["form"]["enum"], json!(["column"]));
        assert!(schema["properties"]["fields"]["properties"]["x"].is_object());
    }

    #[test]
    fn every_listed_unit_parses() {
        let schema = intent_schema(&forms());
        let units = schema["properties"]["unit"]["enum"].as_array().unwrap();
        assert_eq!(units.len(), Unit::ALL.len());
        for unit in Unit::ALL {
            let mut intent = full();
            intent["unit"] = json!(unit.name());
            assert_eq!(parse(&intent.to_string()).unwrap().unit, Some(unit));
        }
        let line_units = schema["properties"]["line_unit"]["enum"]
            .as_array()
            .unwrap();
        assert_eq!(line_units, units);
        for unit in Unit::ALL {
            let mut intent = full();
            intent["line_unit"] = json!(unit.name());
            assert_eq!(parse(&intent.to_string()).unwrap().line_unit, Some(unit));
        }
    }

    #[test]
    fn every_listed_row_to_set_a_change_against_parses() {
        let schema = intent_schema(&forms());
        let rows = schema["properties"]["against"]["enum"].as_array().unwrap();
        assert_eq!(rows.len(), Against::ALL.len());
        for row in Against::ALL {
            let mut intent = full();
            intent["against"] = json!(row.name());
            assert!(rows.contains(&json!(row.name())));
            assert_eq!(parse(&intent.to_string()).unwrap().against, Some(row));
        }
    }

    #[test]
    fn fields_y_schema_allows_a_single_column_or_a_bounded_list() {
        let schema = intent_schema(&forms());
        let y = &schema["properties"]["fields"]["properties"]["y"];
        let branches = y["oneOf"].as_array().unwrap();
        assert_eq!(branches.len(), 2);
        assert_eq!(branches[0]["type"], json!("string"));
        assert_eq!(branches[1]["type"], json!("array"));
        assert_eq!(branches[1]["minItems"], json!(1));
        assert_eq!(branches[1]["maxItems"], json!(12));
        let said = y["description"].as_str().unwrap();
        assert!(
            said.contains("at most 5 measures") && said.contains("up to 12 on small-multiples"),
            "{said}"
        );
        assert_eq!(
            taken_schema(&forms())["properties"]["fields"]["properties"]["y"],
            *y
        );
        let mut wide = full();
        wide["fields"] = json!({ "x": "week", "y": ["signups", "visitors"] });
        wide["data"]["rows"] = json!([{ "week": "W3", "signups": 298, "visitors": 1400 }]);
        assert!(parse(&wide.to_string()).is_ok());
    }
}
