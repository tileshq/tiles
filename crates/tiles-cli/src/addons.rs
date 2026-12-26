//! The harness add-ons, embedded in the binary and written out where a launch
//! or an install needs them, each beside a `tool.json` this binary generates
//! (the tool's schema, description and the session instruction), so an add-on
//! never drifts from the binary that serves it.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

use serde_json::json;
use tiles_intent::schema::FormEntry;
use tiles_mcp::instructions::{self, Draw, Reader};
use tiles_mcp::source::Reach;

/// The add-on sources, by path under `adapters/`.
pub const SOURCES: [(&str, &str); 7] = [
    ("pi/index.ts", include_str!("../../../adapters/pi/index.ts")),
    (
        "claude/.claude-plugin/plugin.json",
        include_str!("../../../adapters/claude/.claude-plugin/plugin.json"),
    ),
    (
        "claude/hooks/hooks.json",
        include_str!("../../../adapters/claude/hooks/hooks.json"),
    ),
    (
        "claude/hooks/register.tsx",
        include_str!("../../../adapters/claude/hooks/register.tsx"),
    ),
    (
        "claude/hooks/card.ts",
        include_str!("../../../adapters/claude/hooks/card.ts"),
    ),
    (
        "claude/commands/theme.md",
        include_str!("../../../adapters/claude/commands/theme.md"),
    ),
    (
        "codex/skills/tiles-theme/SKILL.md",
        include_str!("../../../adapters/codex/skills/tiles-theme/SKILL.md"),
    ),
];

/// The Codex skill that stands in for `/theme`: codex-cli 0.163.0 has its
/// own `/theme` (syntax highlighting) and no custom prompts, and offers a
/// skill as `$tiles-theme` and in `/skills` (ADR-021).
pub const CODEX_THEME_SKILL: &str = SOURCES[6].1;

/// What the generated files say.
#[derive(Debug, Clone)]
pub struct Spec {
    /// The `tiles` binary the add-ons run.
    pub tiles: PathBuf,
    /// Who draws.
    pub draw: Draw,
    /// Whether `tiles run`'s companion window shows the cards
    /// ([`crate::companion::wanted`]).
    pub companion: bool,
    /// What the session can fetch from: Omni and each configured source.
    pub reach: Reach,
    /// Variables the add-ons pass to `tiles`.
    pub env: Vec<(String, String)>,
    /// Whether Codex forwards [`crate::harness::FORWARD_ENV`] to the installed
    /// server (ADR-072).
    pub forward: bool,
    /// Whether the model is told to use Omni where `reach` has it.
    pub describe_omni: bool,
    /// The engine's forms.
    pub forms: Vec<FormEntry>,
}

impl Spec {
    /// What the model is told a session can fetch from.
    #[must_use]
    pub fn described(&self) -> Reach {
        Reach {
            omni: self.reach.omni && self.describe_omni,
            offers: self.reach.offers.clone(),
        }
    }
}

/// Writes `bytes` to `path` owner-only through a fresh temporary file, so a
/// planted symlink is replaced, never followed.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let show = || tiles_term::sanitize::line(&path.display().to_string(), 200);
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .map_err(|e| format!("cannot create {}: {e}", show()))?;
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| fs::rename(&tmp, path));
    written.map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("cannot write {}: {e}", show())
    })
}

fn env_map(env: &[(String, String)]) -> serde_json::Map<String, serde_json::Value> {
    env.iter().map(|(k, v)| (k.clone(), json!(v))).collect()
}

/// The chart tool's name in Pi. Pi lists every extension's tools in one
/// space with no server's name before them, so the tool keeps `tiles_`
/// there: a bare `chart` could meet another extension's, which stops Pi.
/// Pi draws the call line itself (`tiles <title> · <form>`), so the person
/// never reads this name (ADR-116).
pub const PI_TOOL_NAME: &str = "tiles_chart";

/// What Pi's name of a tool of the pane starts with, for the reason
/// [`PI_TOOL_NAME`] keeps it: `tiles_pane_open`, as `OpenCode` lists it.
#[cfg(debug_assertions)]
pub const PI_PANE_PREFIX: &str = "tiles_";

/// The pane's tools as Pi's extension offers them (ADR-213), in a build
/// that has the pane: the command the extension keeps running for its
/// session ([`crate::pane::session`]), and each tool by Pi's name for it,
/// the server's, and the title, description and schema the server lists it
/// with. Pi's chart tool lists no `pane` key, so opening is described as
/// the step after drawing a dashboard ([`pi_pane_mode`]). `readOnly` is the
/// server's hint: before a tool without it the extension asks as it asks
/// before the card's chart call.
#[cfg(debug_assertions)]
fn pi_pane(reach: &Reach) -> serde_json::Value {
    let tools: Vec<serde_json::Value> = tiles_mcp::pane::tools(reach.fetches(), false)
        .iter()
        .map(|t| {
            json!({
                "name": format!("{PI_PANE_PREFIX}{}", t["name"].as_str().unwrap_or_default()),
                "tool": t["name"],
                "label": t["title"],
                "description": t["description"],
                "inputSchema": t["inputSchema"],
                "readOnly": t["annotations"]["readOnlyHint"],
            })
        })
        .collect();
    json!({ "command": ["pane", crate::pane::session::FLAG], "tools": tools })
}

/// How Pi's session opens the pane: by the pane's tool after the drawing
/// in a build that has the pane's tools, since its chart tool lists no
/// `pane` key (ADR-213), and not at all in a build without them.
fn pi_pane_mode() -> instructions::Pane {
    if tiles_mcp::PANE_TOOLS.is_empty() {
        instructions::Pane::None
    } else {
        instructions::Pane::Tool
    }
}

/// The Pi extension's `tool.json`: the chart tool as [`PI_TOOL_NAME`], each
/// configured source's tools, which the extension asks before it runs, and
/// in a build that has the pane its two tools ([`pi_pane`]).
#[must_use]
pub fn pi_tool(spec: &Spec) -> serde_json::Value {
    // Pi checks each call against this schema and refuses it itself where
    // the check fails, so the schema refuses nothing the server takes.
    let tool = tiles_mcp::server::checked_chart_tool(&spec.forms, &spec.described());
    let tools: Vec<serde_json::Value> = spec
        .reach
        .offers
        .iter()
        .flat_map(|o| &o.tools)
        .map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.input }))
        .collect();
    #[allow(unused_mut)] // Only a build with the pane adds to it.
    let mut made = json!({
        "name": PI_TOOL_NAME,
        "description": tool["description"],
        "inputSchema": tool["inputSchema"],
        // The pane is named where its tools are (ADR-202, ADR-213).
        "instructions": instructions::session(
            spec.draw,
            spec.companion,
            Reader::ById,
            &spec.described(),
            pi_pane_mode(),
        ),
        "tiles": spec.tiles.display().to_string(),
        "env": env_map(&spec.env),
        "tools": tools,
    });
    #[cfg(debug_assertions)]
    {
        made["pane"] = pi_pane(&spec.described());
    }
    made
}

/// What every `OpenCode` permission key for a Tiles tool starts with.
pub const OPENCODE_PERMISSION_PREFIX: &str = "tiles_";

/// The `OpenCode` permission key for the Tiles server's tool `tool`.
#[must_use]
pub fn opencode_permission(tool: &str) -> String {
    format!("{OPENCODE_PERMISSION_PREFIX}{tool}")
}

/// The `OpenCode` `/theme` command: `OpenCode` 1.19.3 has `/themes` for its
/// own colours and no `/theme`, and takes commands under the config's
/// `command` key with `$ARGUMENTS` for what the user typed after it.
#[must_use]
pub fn opencode_theme_command() -> serde_json::Value {
    json!({
        "description": format!(
            "List Tiles' card themes, or switch to one ({})",
            tiles_engine::Theme::all()
                .iter()
                .map(|t| t.name())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "template": format!(
            "Call the {} tool from the tiles MCP server. If \"$ARGUMENTS\" names a theme, pass it \
             as name; if it is empty, call the tool with no arguments, show me the themes it lists, \
             and ask which one I want, then call it again with my pick. Tell me what its result says.",
            tiles_mcp::THEME_TOOL
        ),
    })
}

/// The `OpenCode` config layer: the MCP server, its tools' permissions, the
/// `/theme` command and the instruction file. A tool is `allow` where
/// [`crate::harness::pre_approved`] says so and `ask` otherwise, since
/// `OpenCode` runs an MCP tool without asking unless told to. `OpenCode` 1.19.3 merges config files and
/// `OPENCODE_CONFIG_CONTENT` over the user's own config key by key
/// (`config/config.ts`, `mergeDeep`), so their other servers stay. Its
/// plugins can neither draw a result nor add an MCP server there, so this
/// layer is the whole `OpenCode` add-on.
#[must_use]
pub fn opencode_config(
    tiles: &str,
    env: &[(String, String)],
    reach: &Reach,
    allow: &[String],
    instructions_file: &Path,
) -> serde_json::Value {
    let allowed = crate::harness::pre_approved(reach, allow);
    let mut tools = vec![tiles_mcp::TOOL_NAME, tiles_mcp::THEME_TOOL];
    tools.extend(reach.data_tools());
    tools.extend(tiles_mcp::PANE_TOOLS);
    let permission = |t: &&str| json!(if allowed.contains(t) { "allow" } else { "ask" });
    json!({
        "mcp": { instructions::OPENCODE_SERVER: {
            "type": "local",
            "command": [tiles, "mcp"],
            "environment": env_map(env),
            "enabled": true,
        } },
        "permission": tools.iter().map(|t| (opencode_permission(t), permission(t))).collect::<serde_json::Map<_, _>>(),
        "command": { "theme": opencode_theme_command() },
        "instructions": [instructions_file.display().to_string()],
    })
}

/// `OpenCode`'s instruction file: the session instruction, naming the pane
/// in a build that offers its tools ([`tiles_mcp::PANE_TOOLS`]), then the
/// call as `OpenCode`'s code makes it with the forms and keys its model
/// would otherwise search for ([`instructions::code_mode`], ADR-202).
/// `pane` is how the session opens the pane: by the chart call's key in a
/// session `tiles run` starts ([`write_all`]), and from an install by the
/// pane's tool unless the chart tool lists the key (ADR-203).
#[must_use]
pub fn opencode_instructions(spec: &Spec, pane: instructions::Pane) -> String {
    let mut text = instructions::session(
        spec.draw,
        spec.companion,
        Reader::ById,
        &spec.described(),
        pane,
    );
    text.push_str(&instructions::code_mode(&spec.forms, pane));
    text
}

/// Writes every add-on a `tiles run` session reads under `dir`: Pi's
/// `pi/tool.json` (its extension is kept at
/// [`crate::harness::PI_EXTENSION`]), `claude/`, and the instruction as
/// `opencode/instructions.md` for `OpenCode`'s `instructions` key, which
/// names the chart call's pane key (ADR-203).
pub fn write_all(dir: &Path, spec: &Spec) -> Result<(), String> {
    for (path, source) in &SOURCES[1..] {
        write_file(&dir.join(path), source.as_bytes())?;
    }
    write_file(
        &dir.join("pi/tool.json"),
        pi_tool(spec).to_string().as_bytes(),
    )?;
    write_file(
        &dir.join("opencode/instructions.md"),
        opencode_instructions(spec, instructions::Pane::Key).as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;
    use std::path::PathBuf;

    use serde_json::{Value, json};
    use tiles_intent::schema::{FormEntry, RoleEntry};
    use tiles_mcp::card::Painter as _;
    use tiles_mcp::instructions::Draw;
    use tiles_mcp::source::Reach;

    use super::{Spec, pi_tool, write_all, write_file};

    fn spec() -> Spec {
        Spec {
            tiles: PathBuf::from("/opt/tiles"),
            draw: Draw::Image,
            companion: false,
            reach: tiles_mcp::source::Reach::default(),
            env: vec![("TILES_DRAW".into(), "image".into())],
            forward: false,
            describe_omni: true,
            forms: vec![FormEntry {
                name: "bar".into(),
                summary: "Rank".into(),
                roles: vec![RoleEntry {
                    name: "x".into(),
                    required: true,
                    doc: "d".into(),
                }],
            }],
        }
    }

    #[test]
    fn the_pi_tool_carries_the_generated_schema_and_instruction() {
        let tool = pi_tool(&spec());
        assert_eq!(tool["name"], "tiles_chart");
        assert_eq!(
            tool["inputSchema"]["properties"]["form"]["enum"],
            serde_json::json!(["bar"])
        );
        assert!(
            tool["instructions"]
                .as_str()
                .unwrap()
                .contains("Tiles' chart tool")
        );
        assert_eq!(tool["tiles"], "/opt/tiles");
        assert_eq!(tool["env"]["TILES_DRAW"], "image");
    }

    #[test]
    fn the_add_on_instructions_name_the_companion_window_only_when_it_is_on() {
        let dir = std::env::temp_dir().join(format!("tiles-addons-window-{}", std::process::id()));
        for companion in [false, true] {
            let spec = Spec {
                draw: Draw::Text,
                companion,
                ..spec()
            };
            let _ = std::fs::remove_dir_all(&dir);
            write_all(&dir, &spec).unwrap();
            let pi: serde_json::Value =
                serde_json::from_slice(&std::fs::read(dir.join("pi/tool.json")).unwrap()).unwrap();
            let opencode = std::fs::read_to_string(dir.join("opencode/instructions.md")).unwrap();
            for text in [pi["instructions"].as_str().unwrap(), opencode.as_str()] {
                assert_eq!(
                    text.contains("the Tiles window beside it shows each chart"),
                    companion,
                    "{text}"
                );
                assert_eq!(
                    text.contains(
                        "give the PNG path from the result, so they can open or share it"
                    ),
                    !companion,
                    "{text}"
                );
                // ADR-084: beside the window neither is given the path.
                assert_eq!(text.contains("PNG path"), !companion, "{text}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR-202: `OpenCode`'s file is the session instruction and then the
    /// call as its code makes it, with the build's forms; Pi, which has no
    /// such code, is told the session instruction alone, with the pane's
    /// sentence where the build has the pane's tools (ADR-213): its chart
    /// tool lists no pane key, so a dashboard is drawn and then opened with
    /// the pane's tool. ADR-203: the file a `tiles run` session reads opens
    /// the pane by the chart call's key, and an install's by the pane's tool
    /// after the drawing.
    #[test]
    fn opencode_s_file_alone_goes_on_with_the_call_from_code() {
        use tiles_mcp::instructions::Pane;
        let dir = std::env::temp_dir().join(format!("tiles-addons-code-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let spec = spec();
        write_all(&dir, &spec).unwrap();
        let has_pane = !tiles_mcp::PANE_TOOLS.is_empty();
        let pane = Pane::Key;
        let session = tiles_mcp::instructions::session(
            spec.draw,
            spec.companion,
            tiles_mcp::instructions::Reader::ById,
            &spec.described(),
            pane,
        );
        let opencode = std::fs::read_to_string(dir.join("opencode/instructions.md")).unwrap();
        let code = opencode.strip_prefix(&session).unwrap();
        assert_eq!(code, tiles_mcp::instructions::code_mode(&spec.forms, pane));
        assert!(
            code.contains("`await tools.tiles.chart({title, form, claim, fields, data})`")
                && code.ends_with(": bar (x)."),
            "{code}"
        );
        assert_eq!(opencode.contains("pane_open"), has_pane);
        assert_eq!(
            opencode.contains("send pane: true at the top level"),
            has_pane
        );
        assert_eq!(
            opencode.contains("a call for the pane adds `pane: true` to them"),
            has_pane
        );
        assert!(!opencode.contains("then at once call"), "{opencode}");
        let installed = super::opencode_instructions(&spec, Pane::Tool);
        assert_eq!(
            installed.contains("then at once call Tiles' pane_open tool"),
            has_pane
        );
        assert_eq!(
            installed.contains("Where the chart tool lists a pane key, send pane: true"),
            has_pane
        );
        assert_eq!(
            installed,
            tiles_mcp::instructions::session(
                spec.draw,
                spec.companion,
                tiles_mcp::instructions::Reader::ById,
                &spec.described(),
                Pane::Tool,
            ) + &tiles_mcp::instructions::code_mode(&spec.forms, Pane::Tool)
        );
        // The name the code calls is the name the configuration gives.
        let config = super::opencode_config("/opt/tiles", &[], &spec.reach, &[], &dir);
        assert!(config["mcp"]["tiles"].is_object(), "{config}");
        let pi = pi_tool(&spec)["instructions"].as_str().unwrap().to_string();
        assert!(!pi.contains("execute tool"), "{pi}");
        assert_eq!(pi.contains("pane_open"), has_pane);
        assert_eq!(
            pi.contains("then at once call Tiles' pane_open tool"),
            has_pane
        );
        assert_eq!(
            pi,
            tiles_mcp::instructions::session(
                spec.draw,
                spec.companion,
                tiles_mcp::instructions::Reader::ById,
                &spec.described(),
                if has_pane { Pane::Tool } else { Pane::None },
            )
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR-203: `OpenCode` joins every `instructions` file it is given
    /// (ADR-029), so under `tiles run` an install's file is read beside the
    /// session's. Read together, in either order, they say to send the key
    /// on a dashboard's one chart call, and name `pane_open` only for a
    /// chart already drawn, to say not to call it, or where the chart tool
    /// lists no key: never as the next step after drawing a dashboard the
    /// key could have opened.
    #[test]
    fn an_install_s_file_read_beside_a_run_s_opens_a_dashboard_by_the_key_alone() {
        use tiles_mcp::instructions::Pane;
        if tiles_mcp::PANE_TOOLS.is_empty() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("tiles-addons-both-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let spec = spec();
        write_all(&dir, &spec).unwrap();
        let run = std::fs::read_to_string(dir.join("opencode/instructions.md")).unwrap();
        let installed = super::opencode_instructions(&spec, Pane::Tool);
        for joined in [format!("{installed}\n{run}"), format!("{run}\n{installed}")] {
            assert_eq!(
                joined
                    .matches("send pane: true at the top level of that one chart call")
                    .count(),
                2,
                "{joined}"
            );
            for sentence in joined.split(". ").filter(|s| s.contains("pane_open")) {
                assert!(
                    ["already drawn", "do not call", "lists none", "otherwise"]
                        .iter()
                        .any(|but| sentence.contains(but)),
                    "pane_open is told for a dashboard the key opens: {sentence}"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ADR-213: in a build that has the pane, Pi's `tool.json` lists the
    /// pane's two tools as the server lists them, under Pi's names, with the
    /// command that answers them; `fixtures/pi/pane.json` holds that list
    /// for the extension's own test. A build without the pane writes no
    /// such key, and none of its words.
    #[test]
    fn pi_is_given_the_panes_tools_only_in_a_build_that_has_the_pane() {
        let tool = pi_tool(&spec());
        #[cfg(not(debug_assertions))]
        assert!(
            tool.get("pane").is_none() && !tool.to_string().contains("pane"),
            "{tool}"
        );
        #[cfg(debug_assertions)]
        {
            let fixture: Value =
                serde_json::from_str(include_str!("../../../fixtures/pi/pane.json")).unwrap();
            assert_eq!(tool["pane"], fixture["pane"], "{:#}", tool["pane"]);
            assert_eq!(tool["pane"]["command"], json!(["pane", "--session"]));
            // Pi's chart tool lists no pane key (ADR-213), so opening is
            // described as the step after drawing a dashboard.
            let listed = tiles_mcp::pane::tools(false, false);
            let tools = tool["pane"]["tools"].as_array().unwrap();
            assert_eq!(tools.len(), tiles_mcp::PANE_TOOLS.len());
            for ((ours, theirs), name) in tools.iter().zip(&listed).zip(tiles_mcp::PANE_TOOLS) {
                assert_eq!(ours["tool"], *name);
                assert_eq!(ours["name"], format!("tiles_{name}"));
                assert_eq!(ours["label"], theirs["title"]);
                assert_eq!(ours["description"], theirs["description"]);
                assert_eq!(ours["inputSchema"], theirs["inputSchema"]);
            }
            // Only reading the pane is marked as that: opening one asks as
            // the card's chart call did.
            let read_only: Vec<&Value> = tools.iter().map(|t| &t["readOnly"]).collect();
            assert_eq!(read_only, [&json!(false), &json!(true)]);
        }
    }

    #[test]
    fn every_add_on_is_written_owner_only() {
        let dir = std::env::temp_dir().join(format!("tiles-addons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write_all(&dir, &spec()).unwrap();
        for f in [
            "pi/tool.json",
            "opencode/instructions.md",
            "claude/hooks/register.tsx",
            "claude/.claude-plugin/plugin.json",
        ] {
            let meta = std::fs::metadata(dir.join(f)).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{f}");
        }
        assert_eq!(
            std::fs::metadata(dir.join("pi"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_planted_symlink_is_replaced_not_followed() {
        let dir = std::env::temp_dir().join(format!("tiles-addons-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("tool.json")).unwrap();
        write_file(&dir.join("tool.json"), b"new").unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(
            std::fs::read_to_string(dir.join("tool.json")).unwrap(),
            "new"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a JSON Schema check refuses in `value`, one line per fault, in
    /// the words Pi 1.7.0 gives the model: the path dotted, `root` for the
    /// whole call, and `missing` for a required key. It reads every
    /// keyword the chart tool's schemas use and panics on any other, so a
    /// keyword it does not know can never pass unread.
    fn refusals(schema: &Value, value: &Value) -> Vec<String> {
        let mut out = Vec::new();
        check(schema, value, "", &mut out);
        out
    }

    fn at(path: &str, key: &str) -> String {
        if path.is_empty() {
            key.to_string()
        } else {
            format!("{path}.{key}")
        }
    }

    fn is_type(value: &Value, name: &str) -> bool {
        match name {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.as_f64().is_some_and(|f| f.fract() == 0.0),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            other => panic!("no JSON type {other}"),
        }
    }

    #[allow(clippy::too_many_lines)] // One match over the keywords, read as one list.
    fn check(schema: &Value, value: &Value, path: &str, out: &mut Vec<String>) {
        let Some(keywords) = schema.as_object() else {
            panic!("{path}: a schema must be an object");
        };
        let shown = if path.is_empty() { "root" } else { path };
        let count = |n: &Value| usize::try_from(n.as_u64().unwrap()).unwrap();
        // Pi names a missing key before any fault under the keys there.
        let mut ordered: Vec<(&String, &Value)> = keywords.iter().collect();
        ordered.sort_by_key(|(k, _)| *k != "required");
        for (keyword, arg) in ordered {
            match keyword.as_str() {
                "description" => {}
                "type" => {
                    let names: Vec<&str> = match arg {
                        Value::String(s) => vec![s.as_str()],
                        Value::Array(a) => a.iter().map(|t| t.as_str().unwrap()).collect(),
                        _ => panic!("{shown}: type must be a name or a list"),
                    };
                    if !names.iter().any(|n| is_type(value, n)) {
                        out.push(format!("{shown}: must be {}", names.join(" or ")));
                    }
                }
                "enum" => {
                    if !arg.as_array().unwrap().contains(value) {
                        out.push(format!("{shown}: must be one of {arg}"));
                    }
                }
                "required" => {
                    if let Some(o) = value.as_object() {
                        for key in arg.as_array().unwrap() {
                            let key = key.as_str().unwrap();
                            if !o.contains_key(key) {
                                out.push(format!("{}: missing", at(path, key)));
                            }
                        }
                    }
                }
                "properties" => {
                    if let Some(o) = value.as_object() {
                        for (key, sub) in arg.as_object().unwrap() {
                            if let Some(v) = o.get(key) {
                                check(sub, v, &at(path, key), out);
                            }
                        }
                    }
                }
                "additionalProperties" => {
                    let named = keywords.get("properties").and_then(Value::as_object);
                    if let Some(o) = value.as_object() {
                        for (key, v) in o {
                            if named.is_some_and(|p| p.contains_key(key)) {
                                continue;
                            }
                            match arg {
                                Value::Bool(true) => {}
                                Value::Bool(false) => {
                                    out.push(format!("{}: unexpected property", at(path, key)));
                                }
                                sub => check(sub, v, &at(path, key), out),
                            }
                        }
                    }
                }
                "items" => {
                    if let Some(a) = value.as_array() {
                        for (i, v) in a.iter().enumerate() {
                            check(arg, v, &at(path, &i.to_string()), out);
                        }
                    }
                }
                "minItems" | "maxItems" => {
                    if let Some(a) = value.as_array() {
                        let n = count(arg);
                        if (keyword == "minItems" && a.len() < n)
                            || (keyword == "maxItems" && a.len() > n)
                        {
                            out.push(format!("{shown}: {} items breaks {keyword} {n}", a.len()));
                        }
                    }
                }
                "minLength" | "maxLength" => {
                    if let Some(s) = value.as_str() {
                        let (len, n) = (s.chars().count(), count(arg));
                        if (keyword == "minLength" && len < n)
                            || (keyword == "maxLength" && len > n)
                        {
                            out.push(format!("{shown}: {len} characters breaks {keyword} {n}"));
                        }
                    }
                }
                "minimum" | "maximum" => {
                    if let Some(f) = value.as_f64() {
                        let n = arg.as_f64().unwrap();
                        if (keyword == "minimum" && f < n) || (keyword == "maximum" && f > n) {
                            out.push(format!("{shown}: {f} breaks {keyword} {n}"));
                        }
                    }
                }
                "oneOf" => {
                    let passing = arg
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|branch| refusals(branch, value).is_empty())
                        .count();
                    if passing != 1 {
                        out.push(format!("{shown}: matches {passing} of oneOf's branches"));
                    }
                }
                "pattern" => assert!(
                    !value.is_string(),
                    "{shown}: this check reads no pattern; give the call no such text"
                ),
                other => panic!("{shown}: this check does not read the keyword {other}"),
            }
        }
    }

    /// A waterfall's `total` is offered exactly as the parser takes it (ADR-135):
    /// a name, a number or `false`, and null too where Pi's schema lets a key
    /// be null; never `true`, which the parser refuses, so no model is offered
    /// a value Tiles turns down.
    #[test]
    fn the_schemas_offer_total_exactly_as_the_parser_takes_it() {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let mcp = tiles_mcp::server::chart_tool(&painter.forms(), &Reach::default())["inputSchema"]
            .clone();
        let pi = pi_tool(&Spec {
            forms: painter.forms(),
            ..spec()
        })["inputSchema"]
            .clone();
        let card = |total: Value| {
            json!({ "form": "waterfall", "title": "The bill rose to $120",
                "claim": { "kind": "change", "tone": "bad" },
                "fields": { "x": "step", "y": "usd" }, "total": total,
                "data": { "rows": [
                    { "step": "Last month", "usd": 100 }, { "step": "Compute", "usd": 20 },
                    { "step": "This month", "usd": 120 } ] } })
        };
        let long = "a".repeat(tiles_intent::MAX_TEXT_CHARS + 1);
        // The value, whether the parser takes it, and whether each schema
        // offers it: the client's own schema, then Pi's.
        for (total, parsed, in_mcp, in_pi) in [
            (json!("This month"), true, true, true),
            (json!(2024), true, true, true),
            (json!(false), true, true, true),
            (json!(null), true, false, true),
            (json!(true), false, false, false),
            (json!(long), false, false, false),
            (json!(["This month"]), false, false, false),
            (json!({ "row": "This month" }), false, false, false),
        ] {
            let call = card(total.clone());
            assert_eq!(
                tiles_intent::parse_request(&call.to_string()).is_ok(),
                parsed,
                "the parser and {total}"
            );
            assert_eq!(
                refusals(&mcp, &call).is_empty(),
                in_mcp,
                "{total}: {:?}",
                refusals(&mcp, &call)
            );
            assert_eq!(
                refusals(&pi, &call).is_empty(),
                in_pi,
                "{total}: {:?}",
                refusals(&pi, &call)
            );
            assert!(
                parsed || !(in_mcp || in_pi),
                "{total} is offered but refused"
            );
        }
    }

    /// The before and after board Pi 1.7.0 refused in a live run (2 December)
    /// on its own check of `tool.json`'s schema,
    /// "claim: missing, row.0.claim: missing", though the server draws it.
    fn the_board_pi_refused() -> Value {
        let card = |title: &str, signups: [u32; 6]| {
            let rows: Vec<Value> = signups
                .iter()
                .enumerate()
                .map(|(i, n)| json!({ "week": format!("W{}", i + 1), "signups": n }))
                .collect();
            json!({ "v": 1, "form": "column", "title": title,
                "fields": { "x": "week", "y": "signups" }, "data": { "rows": rows } })
        };
        let mut board = card("Before", [412, 431, 298, 447, 463, 489]);
        board["row"] = json!([card("After", [520, 548, 561, 590, 612, 640])]);
        board["dashboard"] = json!({ "title": "Signups before and after" });
        board
    }

    /// Calls the server takes that the schema it publishes to the MCP
    /// clients refuses: a key Tiles fills, reads leniently or cuts, given
    /// otherwise than the schema asks. Each with what it shows.
    fn calls_the_schema_asks_otherwise() -> Vec<(&'static str, Value)> {
        let card = || {
            json!({ "v": 1, "form": "column", "title": "Signups dipped in W3",
                "claim": { "kind": "change", "tone": "bad" },
                "fields": { "x": "week", "y": "signups" },
                "data": { "rows": [{ "week": "W2", "signups": 431 }, { "week": "W3", "signups": 298 }] } })
        };
        let with = |key: &str, v: Value| {
            let mut c = card();
            c[key] = v;
            c
        };
        let without = |keys: &[&str]| {
            let mut c = card();
            for k in keys {
                c.as_object_mut().unwrap().remove(*k);
            }
            c
        };
        let long = |n: usize| "Signups ".repeat(n / 8 + 1);
        let mut highlights = vec![json!(true)];
        highlights.extend(std::iter::repeat_n(
            json!("W3"),
            tiles_intent::MAX_HIGHLIGHT,
        ));
        let mut empty = card();
        empty["row"] = json!([]);
        empty["rows"] = json!([]);
        empty["dashboard"] = json!({});
        let mut nested_row = card();
        nested_row["row"] = json!([{ "intent": card() }]);
        nested_row["dashboard"] = json!({ "title": "Signups" });
        vec![
            ("the board Pi refused", the_board_pi_refused()),
            ("no v, title or claim", without(&["v", "title", "claim"])),
            ("any version", with("v", json!(2))),
            ("a version as text", with("v", json!("1"))),
            (
                "a claim in capitals",
                with("claim", json!({ "kind": "Change", "tone": "BAD" })),
            ),
            (
                "an unknown kind and no tone",
                with("claim", json!({ "kind": "growth" })),
            ),
            (
                "a claim key Tiles does not take",
                with(
                    "claim",
                    json!({ "kind": "change", "tone": "bad", "why": "x" }),
                ),
            ),
            ("a claim given as text", with("claim", json!("change"))),
            ("a key Tiles does not take", with("caption", json!("x"))),
            (
                "a title past its limit",
                with("title", json!(long(tiles_intent::MAX_TITLE_CHARS))),
            ),
            (
                "a subtitle past its limit",
                with("subtitle", json!(long(tiles_intent::MAX_SUBTITLE_CHARS))),
            ),
            (
                "an axis title past its limit",
                with("axis", json!(long(tiles_intent::MAX_AXIS_CHARS))),
            ),
            ("a note past its limit", {
                let mut c = with("highlight", json!(["W3"]));
                c["note"] = json!(long(tiles_intent::MAX_NOTE_CHARS));
                c
            }),
            ("null for each optional text and the highlight", {
                let mut c = card();
                for key in ["subtitle", "note", "axis", "highlight", "unit"] {
                    c[key] = Value::Null;
                }
                c
            }),
            ("a lone highlight value", with("highlight", json!("W3"))),
            ("a unit as its sign", with("unit", json!("%"))),
            (
                "a unit Tiles does not write",
                with("unit", json!("furlongs")),
            ),
            ("a unit that is not text", with("unit", json!(3))),
            (
                "more highlights than Tiles keeps, one not a value",
                with("highlight", Value::Array(highlights)),
            ),
            ("an empty row, rows and dashboard", empty),
            (
                "a dashboard title as text",
                with("dashboard", json!("Signups this month")),
            ),
            ("a call nested under intent", json!({ "intent": card() })),
            ("a card in a row nested under intent", nested_row),
        ]
    }

    #[test]
    fn pi_takes_every_call_the_server_takes() {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let spec = Spec {
            forms: painter.forms(),
            ..spec()
        };
        let schema = pi_tool(&spec)["inputSchema"].clone();
        let fetch = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| {
            Err::<tiles_mcp::card::Fetched, String>("no source in this test".into())
        };
        let dir = std::env::temp_dir().join(format!("tiles-addons-pi-{}", std::process::id()));
        let cache = tiles_mcp::cache::Cache::open(&dir).unwrap();
        let look = tiles_mcp::card::Look::default();
        // As `tiles card` reads a call for Pi's extension.
        let make = |call: &Value| {
            tiles_mcp::card::make(&call.to_string(), &painter, &fetch, &cache, &look)
        };
        for (what, call) in calls_the_schema_asks_otherwise() {
            if let Err(e) = make(&call) {
                panic!("{what}: the server refused it: {e:?}");
            }
            assert_eq!(refusals(&schema, &call), Vec::<String>::new(), "{what}");
        }
        // ADR-202: several cards with no title are for the server to
        // refuse, in its own words with the fix; Pi's own check, which
        // would answer "dashboard: missing", lets the call through.
        let mut untitled = the_board_pi_refused();
        for dashboard in [None, Some(json!({})), Some(json!({ "title": "" }))] {
            untitled.as_object_mut().unwrap().remove("dashboard");
            if let Some(d) = &dashboard {
                untitled["dashboard"] = d.clone();
            }
            assert_eq!(refusals(&schema, &untitled), Vec::<String>::new());
            let Err(tiles_mcp::card::Refusal::Intent(e)) = make(&untitled) else {
                panic!("{dashboard:?}: several cards were drawn with no title");
            };
            assert_eq!(
                e.to_string(),
                "dashboard.title: a dashboard of several cards needs a title; give the \
                 dashboard a short title"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Text under `data.file` is the path the server reads (ADR-207), so
    /// Pi's schema lets it through; the MCP clients' schema asks for the
    /// object.
    #[test]
    fn pi_takes_a_file_path_sent_as_text() {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let spec = Spec {
            forms: painter.forms(),
            ..spec()
        };
        let call = json!({ "form": "column", "title": "Signups dipped in W3",
            "claim": { "kind": "change", "tone": "bad" },
            "fields": { "x": "week", "y": "signups" },
            "data": { "file": "rows.csv" } });
        let read = tiles_intent::parse_request(&call.to_string()).unwrap();
        assert_eq!(read.file().map(|f| f.path.as_str()), Some("rows.csv"));
        let schema = pi_tool(&spec)["inputSchema"].clone();
        assert_eq!(refusals(&schema, &call), Vec::<String>::new());
        let strict = tiles_mcp::server::chart_tool(&painter.forms(), &Reach::default());
        assert_eq!(
            refusals(&strict["inputSchema"], &call),
            ["data: matches 0 of oneOf's branches"]
        );
    }

    #[test]
    fn the_mcp_clients_keep_the_schema_that_asks_for_every_key() {
        let painter = tiles_mcp::card::EnginePainter::new().unwrap();
        let tool = tiles_mcp::server::chart_tool(&painter.forms(), &Reach::default());
        let schema = &tool["inputSchema"];
        assert_eq!(
            schema["required"],
            json!(["title", "form", "claim", "fields", "data"])
        );
        // The check reads the board as Pi did, word for word. The board a
        // model sent before ADR-116 carries `v`, which the schema no longer
        // lists: only a client that checks a call against it would refuse
        // that, and Pi, the one that does, gets `checked_chart_tool`.
        assert_eq!(
            refusals(schema, &the_board_pi_refused()),
            [
                "claim: missing",
                "v: unexpected property",
                "row.0.claim: missing",
                "row.0.v: unexpected property"
            ]
        );
        // Each call Pi must take is one this schema refuses, as Pi's did.
        for (what, call) in calls_the_schema_asks_otherwise() {
            assert!(!refusals(schema, &call).is_empty(), "{what}");
        }
    }
}
