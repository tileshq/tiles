//! `tiles install <harness>`: the permanent add-on, for sessions started
//! without `tiles run`. Pi gets the extension in its extensions directory;
//! `OpenCode` gets a config file of Tiles' own beside the user's; Claude Code
//! and Codex get the MCP server through their own `mcp add` command, which
//! owns their config files. With Omni or a warehouse configured, Codex's
//! config also gets the one line that makes it ask before each Tiles tool
//! call, with a warehouse the tool timeout that outlasts its query, and with
//! the Omni CLI's login the names of its variables, since `codex mcp add` has
//! a flag for none of them; [`make_ask`] gives an install made before Omni
//! was configured the same approvals, and [`reapply_approvals`] one made
//! before a warehouse was. Outside
//! `tiles run` no wrapper draws, so an installed server answers with the text
//! route unless the harness draws images itself (Pi). A harness typed at a
//! prompt `tiles setup` wired starts through `tiles run` instead
//! ([`crate::shell`], ADR-069); the installed servers serve the rest, such as
//! a harness an editor or a script starts.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;
use tiles_intent::schema::FormEntry;
use tiles_mcp::instructions::{Draw, Pane};
use tiles_mcp::source::Reach;
use tiles_mcp::{THEME_TOOL, TOOL_NAME};

use crate::addons::{self, OPENCODE_PERMISSION_PREFIX, Spec};
use crate::harness::{self, Harness};
use crate::login::{self, Counted};

mod opencode_clean;
pub use opencode_clean::{CleanedOpencode, OpencodeCleanup, plan_opencode_cleanup};

/// Where the harnesses Tiles installs into keep their config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dirs {
    /// The user's home.
    pub home: PathBuf,
    /// The XDG config directory, `~/.config` by default.
    pub config_home: PathBuf,
    /// Codex's home, `~/.codex` by default.
    pub codex_home: PathBuf,
}

/// What `OpenCode`'s `config.json` says of an installed `tiles` server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpencodeInstall {
    /// The file holds a `tiles` server.
    Installed(PathBuf),
    /// The file's text names a `tiles` server but does not parse.
    Unparseable {
        /// The file.
        file: PathBuf,
        /// Why it does not parse.
        error: String,
    },
}

/// Where `tiles install pi` puts the Pi extension under `home`.
#[must_use]
pub fn pi_extension(home: &Path) -> PathBuf {
    home.join(".pi/agent/extensions/tiles")
}

impl Dirs {
    /// From `HOME`, `XDG_CONFIG_HOME` and `CODEX_HOME`; `None` without `HOME`.
    /// An empty one is unset, as the harnesses read it.
    #[must_use]
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let env = |name: &str| env(name).filter(|dir| !dir.is_empty());
        let home = PathBuf::from(env("HOME")?);
        Some(Self {
            config_home: env("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from),
            codex_home: env("CODEX_HOME").map_or_else(|| home.join(".codex"), PathBuf::from),
            home,
        })
    }

    pub(crate) fn opencode_file(&self) -> PathBuf {
        self.config_home.join("opencode").join(OPENCODE_FILE)
    }

    /// `OpenCode`'s `config.json` when it holds a `tiles` server, as
    /// `tiles install opencode` writes it (read as JSONC, as `OpenCode`
    /// allows), or names one and does not parse.
    #[must_use]
    pub fn opencode_install(&self) -> Option<OpencodeInstall> {
        let file = self.opencode_file();
        let existing = fs::read(&file).ok()?;
        match parse_opencode_jsonc(&existing) {
            Ok(config) => config
                .pointer("/mcp/tiles")
                .is_some()
                .then_some(OpencodeInstall::Installed(file)),
            Err(error) => opencode_text_names_tiles(&existing)
                .then_some(OpencodeInstall::Unparseable { file, error }),
        }
    }

    pub(crate) fn codex_file(&self) -> PathBuf {
        self.codex_home.join(CODEX_FILE)
    }
}

/// The global `OpenCode` config file Tiles owns. sst/opencode merges
/// `config.json`, `opencode.json` and `opencode.jsonc` from its config
/// directory, so the user's own `opencode.json` is never edited. The
/// launcher (2.4.4) reads no tiles server from it, and `tiles setup` writes
/// it for sst/opencode alone (ADR-127).
pub const OPENCODE_FILE: &str = "config.json";

/// The instruction file `tiles install opencode` writes beside [`OPENCODE_FILE`].
const OPENCODE_INSTRUCTIONS: &str = "tiles-instructions.md";

/// Refuses to overwrite an `OpenCode` `config.json` that is not Tiles' own: one
/// with keys beyond `mcp`, `permission`, `command`, `instructions` and the
/// `$schema` `OpenCode` adds when it first loads the file, a server other than
/// `tiles`, a command other than `theme`, a permission for anything but a
/// Tiles tool, or an instruction file other than [`OPENCODE_INSTRUCTIONS`].
///
/// # Errors
///
/// What the file holds and what to do instead.
pub fn opencode_file_is_ours(existing: Option<&[u8]>) -> Result<(), String> {
    let Some(bytes) = existing else { return Ok(()) };
    let ours = serde_json::from_slice::<serde_json::Value>(bytes).is_ok_and(|v| {
        v.as_object().is_some_and(|o| {
            let keys_are_ours = |section: &str, ours: &dyn Fn(&str) -> bool| {
                o.get(section).is_none_or(|m| {
                    m.as_object()
                        .is_some_and(|m| m.keys().all(|k| ours(k.as_str())))
                })
            };
            o.keys().all(|k| {
                matches!(
                    k.as_str(),
                    "$schema" | "mcp" | "permission" | "command" | "instructions"
                )
            }) && keys_are_ours("mcp", &|k| k == "tiles")
                && keys_are_ours("command", &|k| k == "theme")
                && keys_are_ours("permission", &|k| k.starts_with(OPENCODE_PERMISSION_PREFIX))
                && o.get("instructions").is_none_or(|files| {
                    files.as_array().is_some_and(|files| {
                        files.iter().all(|f| {
                            f.as_str()
                                .is_some_and(|f| Path::new(f).ends_with(OPENCODE_INSTRUCTIONS))
                        })
                    })
                })
        })
    });
    if ours {
        Ok(())
    } else {
        Err(opencode_refused())
    }
}

fn opencode_refused() -> String {
    format!(
        "OpenCode's {OPENCODE_FILE} holds settings of yours; add the tiles server to opencode.json by hand (tiles install --dry-run opencode shows it) or use tiles run opencode"
    )
}

/// Refuses an install over an `OpenCode` `config.json` it would change more
/// than Tiles' own edits explain: on top of [`opencode_file_is_ours`], a
/// permission other than `ask`, or `allow` on `tiles_chart` or `tiles_theme`,
/// and a tiles server with settings no install writes.
///
/// # Errors
///
/// What the file holds and what to do instead.
pub fn opencode_file_is_replaceable(existing: Option<&[u8]>) -> Result<(), String> {
    opencode_file_is_ours(existing)?;
    let Some(bytes) = existing else { return Ok(()) };
    let mut config: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|_| opencode_refused())?;
    opencode_moved(&mut config);
    let preapprovable = [TOOL_NAME, THEME_TOOL].map(addons::opencode_permission);
    let permissions_are_tiles = config["permission"].as_object().is_none_or(|p| {
        p.iter()
            .all(|(k, v)| *v == "ask" || (*v == "allow" && preapprovable.contains(k)))
    });
    if permissions_are_tiles && opencode_server_is_tiles(&config["mcp"]["tiles"]) {
        Ok(())
    } else {
        Err(opencode_refused())
    }
}

/// Whether the `OpenCode` server entry `server` holds only what an install
/// writes, for any `tiles` path.
fn opencode_server_is_tiles(server: &serde_json::Value) -> bool {
    let draw = installed_draw(Harness::OpenCode).name();
    server.is_null()
        || server.as_object().is_some_and(|s| {
            s.iter().all(|(k, v)| match k.as_str() {
                "type" => *v == "local",
                "enabled" => *v == true,
                "command" => v
                    .as_array()
                    .is_some_and(|c| c.len() == 2 && c[0].is_string() && c[1] == "mcp"),
                "environment" => v.as_object().is_some_and(|e| {
                    e.iter()
                        .all(|(name, value)| name == "TILES_DRAW" && *value == draw)
                }),
                _ => false,
            })
        })
}

/// Strips `//` line comments and `/* ... */` block comments from JSONC `input`
/// outside string literals, replacing comment characters with spaces and
/// keeping line breaks so `serde_json` error positions still match `input`.
fn strip_jsonc_comments(input: &str) -> Result<String, String> {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_string = false;
    let mut line = 1usize;
    let mut col = 1usize;
    let advance = |c: char, line: &mut usize, col: &mut usize| {
        if c == '\n' {
            *line += 1;
            *col = 1;
        } else {
            *col += 1;
        }
    };
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            advance(c, &mut line, &mut col);
            if c == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                    advance(escaped, &mut line, &mut col);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        if c == '"' {
            in_string = true;
            out.push(c);
            advance(c, &mut line, &mut col);
        } else if c == '/' && chars.peek() == Some(&'/') {
            advance(c, &mut line, &mut col);
            if let Some(second) = chars.next() {
                advance(second, &mut line, &mut col);
            }
            out.push_str("  ");
            while let Some(&next) = chars.peek() {
                if next == '\n' || next == '\r' {
                    break;
                }
                let _ = chars.next();
                advance(next, &mut line, &mut col);
                out.push(' ');
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            let (start_line, start_col) = (line, col);
            advance(c, &mut line, &mut col);
            if let Some(star) = chars.next() {
                advance(star, &mut line, &mut col);
            }
            out.push_str("  ");
            let mut closed = false;
            while let Some(next) = chars.next() {
                advance(next, &mut line, &mut col);
                if next == '*' && chars.peek() == Some(&'/') {
                    if let Some(slash) = chars.next() {
                        advance(slash, &mut line, &mut col);
                    }
                    out.push_str("  ");
                    closed = true;
                    break;
                }
                if next == '\n' || next == '\r' {
                    out.push(next);
                } else {
                    out.push(' ');
                }
            }
            if !closed {
                return Err(format!(
                    "unterminated block comment at line {start_line} column {start_col}"
                ));
            }
        } else {
            out.push(c);
            advance(c, &mut line, &mut col);
        }
    }
    Ok(out)
}

/// Replaces trailing commas before `}` or `]` outside string literals with
/// spaces, keeping invalid commas after `{`, `[`, `,`, `:` or at the start so
/// `serde_json` still refuses them. Expects comments to be stripped already.
fn strip_jsonc_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut copy_from = 0usize;
    let mut i = 0usize;
    let mut in_string = false;
    let mut prev_sig: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            if b == b'\\' {
                i = (i + 2).min(bytes.len());
                continue;
            }
            if b == b'"' {
                in_string = false;
                prev_sig = Some(b'"');
            }
            i += 1;
            continue;
        }
        match b {
            b'"' => {
                in_string = true;
                i += 1;
            }
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
            }
            b',' => {
                let mut look = i + 1;
                while look < bytes.len() && matches!(bytes[look], b' ' | b'\t' | b'\r' | b'\n') {
                    look += 1;
                }
                let before_close = look < bytes.len() && matches!(bytes[look], b'}' | b']');
                let after_value = prev_sig.is_some_and(|p| !matches!(p, b'{' | b'[' | b',' | b':'));
                if before_close && after_value {
                    out.push_str(&input[copy_from..i]);
                    out.push(' ');
                    copy_from = i + 1;
                } else {
                    prev_sig = Some(b',');
                }
                i += 1;
            }
            _ => {
                prev_sig = Some(b);
                i += 1;
            }
        }
    }
    out.push_str(&input[copy_from..]);
    out
}

/// Parses `existing` as JSONC (comments and trailing commas, as `OpenCode`
/// allows) for `tiles doctor` and `tiles check`'s read-only checks.
fn parse_opencode_jsonc(existing: &[u8]) -> Result<serde_json::Value, String> {
    let text = std::str::from_utf8(existing).map_err(|e| format!("invalid UTF-8: {e}"))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let without_comments = strip_jsonc_comments(text)?;
    let json = strip_jsonc_trailing_commas(&without_comments);
    serde_json::from_str(&json).map_err(|e| e.to_string())
}

/// The tools every Tiles server offers, data source or none, then the data
/// tools `tools`.
fn every_tool<'a>(tools: &'a [&'a str]) -> impl Iterator<Item = &'a str> {
    [TOOL_NAME, THEME_TOOL]
        .iter()
        .chain(tiles_mcp::PANE_TOOLS)
        .chain(tools)
        .copied()
}

/// Whether the `OpenCode` config holding `existing` (read as JSONC, as
/// `OpenCode` allows) has a tiles server and leaves a tool of [`every_tool`]
/// at `allow` or unlisted.
fn opencode_runs_unasked(existing: &[u8], tools: &[&str]) -> Result<bool, String> {
    opencode_any_tool(existing, tools, |_, value| {
        value.is_null() || *value == "allow"
    })
}

/// Whether the `OpenCode` config holding `existing` has a tiles server and
/// leaves a tool of [`every_tool`] at a value [`opencode_ask`] takes for
/// Tiles' own: unlisted, or `chart` or `theme` at `allow`.
fn opencode_leaves_tiles_own(existing: &[u8], tools: &[&str]) -> Result<bool, String> {
    opencode_any_tool(existing, tools, |tool, value| {
        value.is_null() || ((tool == TOOL_NAME || tool == THEME_TOOL) && *value == "allow")
    })
}

/// Whether the `OpenCode` config holding `existing` has a tiles server and
/// a tool of [`every_tool`] whose permission `matches`.
fn opencode_any_tool(
    existing: &[u8],
    tools: &[&str],
    matches: impl Fn(&str, &serde_json::Value) -> bool,
) -> Result<bool, String> {
    let config = parse_opencode_jsonc(existing)?;
    let permission = &config["permission"];
    Ok(!config["mcp"]["tiles"].is_null()
        && every_tool(tools).any(|tool| {
            let value = if permission.is_object() {
                &permission[addons::opencode_permission(tool).as_str()]
            } else {
                permission
            };
            matches(tool, value)
        }))
}

/// The permission keys an install before ADR-116 wrote, `tiles_<tool>`,
/// in the `OpenCode` config holding `existing`: `OpenCode` names the tools
/// `tiles_<tool>` now, so none of them guards a tool any more.
#[must_use]
pub fn opencode_old_keys(existing: &[u8]) -> Vec<String> {
    let old = format!("{OPENCODE_PERMISSION_PREFIX}{}", tiles_mcp::OLD_PREFIX);
    parse_opencode_jsonc(existing)
        .ok()
        .and_then(|c| c["permission"].as_object().cloned())
        .map(|p| p.keys().filter(|k| k.starts_with(&old)).cloned().collect())
        .unwrap_or_default()
}

/// Moves each old `tiles_<tool>` permission in `config` to
/// `tiles_<tool>` in its place, keeping its value; where the new key is
/// already set, that value stays and the old key goes. Whether anything
/// moved.
fn opencode_moved(config: &mut serde_json::Value) -> bool {
    let old = format!("{OPENCODE_PERMISSION_PREFIX}{}", tiles_mcp::OLD_PREFIX);
    let Some(permission) = config.get_mut("permission").and_then(|p| p.as_object_mut()) else {
        return false;
    };
    if !permission.keys().any(|k| k.starts_with(&old)) {
        return false;
    }
    let set: Vec<String> = permission.keys().cloned().collect();
    let mut moved = serde_json::Map::new();
    for (key, value) in std::mem::take(permission) {
        match key.strip_prefix(&old).map(addons::opencode_permission) {
            Some(new) if set.contains(&new) => {}
            Some(new) => {
                moved.insert(new, value);
            }
            None => {
                moved.insert(key, value);
            }
        }
    }
    *permission = moved;
    true
}

/// Whether the raw text of an `OpenCode` config that does not parse holds the
/// tiles server's quoted name, `"tiles"`.
fn opencode_text_names_tiles(existing: &[u8]) -> bool {
    let name = b"\"tiles\"";
    existing.windows(name.len()).any(|w| w == name)
}

/// Whether the `OpenCode` `config.json` holding `existing` already says what
/// an install would write, `wanted`, apart from the `$schema` `OpenCode` adds
/// and how it lays the file out.
#[must_use]
pub fn opencode_file_is_current(existing: &[u8], wanted: &[u8]) -> bool {
    let (Ok(mut existing), Ok(wanted)) = (
        serde_json::from_slice::<serde_json::Value>(existing),
        serde_json::from_slice::<serde_json::Value>(wanted),
    ) else {
        return false;
    };
    if let Some(config) = existing.as_object_mut() {
        config.remove("$schema");
    }
    existing == wanted
}

/// Codex's config file, in `CODEX_HOME` (`~/.codex` by default).
pub const CODEX_FILE: &str = "config.toml";

/// The Codex server setting that decides when Codex asks before a tool call;
/// codex-cli 0.163.0 takes `auto`, `prompt`, `writes` or `approve`.
const CODEX_APPROVAL: &str = "default_tools_approval_mode";

/// Whether Codex's `config.toml` in `codex_home` holds a `tiles` server, as
/// `tiles install codex` adds it.
#[must_use]
pub fn codex_has_tiles(codex_home: &Path) -> bool {
    fs::read_to_string(codex_home.join(CODEX_FILE))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .is_some_and(|c| c.get("mcp_servers").and_then(|m| m.get("tiles")).is_some())
}

fn codex_tiles_approval(config: &toml::Table) -> Option<&toml::Value> {
    config.get("mcp_servers")?.get("tiles")?.get(CODEX_APPROVAL)
}

/// Refuses an install that would drop a `default_tools_approval_mode` the
/// user set for the tiles server: `codex mcp add` writes the server's table
/// afresh. A `prompt` there is the one Tiles writes, so it may be replaced.
///
/// # Errors
///
/// What the file holds and what to do instead.
pub fn codex_setting_is_ours(existing: Option<&str>) -> Result<(), String> {
    let Some(config) = existing.and_then(|t| t.parse::<toml::Table>().ok()) else {
        return Ok(());
    };
    match codex_tiles_approval(&config) {
        Some(mode) if mode.as_str() != Some("prompt") => Err(format!(
            "Codex's {CODEX_FILE} sets {CODEX_APPROVAL} for the tiles server, which codex mcp add would drop; Tiles leaves it: run the command tiles install --dry-run codex shows yourself"
        )),
        _ => Ok(()),
    }
}

/// The Codex server setting that names the variables a server gets from
/// Codex's own environment, by name and never by value; codex-cli 0.172.0
/// reads it from the server's table, and `codex mcp add` has no flag for it.
const CODEX_ENV_VARS: &str = "env_vars";

fn codex_tiles_env_vars(config: &toml::Table) -> Vec<toml::Value> {
    config
        .get("mcp_servers")
        .and_then(|s| s.get("tiles"))
        .and_then(|t| t.get(CODEX_ENV_VARS))
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// Whether an entry of `env_vars`, a name or a table with a `name`, names
/// `name`.
fn codex_env_names(entry: &toml::Value, name: &str) -> bool {
    entry
        .as_str()
        .or_else(|| entry.get("name").and_then(toml::Value::as_str))
        == Some(name)
}

/// The `env_vars` of the tiles server in Codex's `config`, with
/// [`harness::FORWARD_ENV`] in them when `forward` and the Omni CLI's login
/// names ([`harness::CLI_ENV`]) out when not; every other entry stays as it
/// is.
fn codex_merged_env_vars(config: Option<&str>, forward: bool) -> Vec<toml::Value> {
    let mut out = config
        .and_then(|c| c.parse::<toml::Table>().ok())
        .map(|c| codex_tiles_env_vars(&c))
        .unwrap_or_default();
    out.retain(|v| {
        (forward && v.is_str()) || !harness::CLI_ENV.iter().any(|n| codex_env_names(v, n))
    });
    if forward {
        for name in harness::FORWARD_ENV {
            if !out.iter().any(|v| codex_env_names(v, name)) {
                out.push(name.into());
            }
        }
    }
    out
}

/// The `env_vars` a run passes over those in Codex's `config`
/// ([`codex_merged_env_vars`]). `None` when the run has no login to forward
/// and the config's own already hold.
pub fn codex_forwards(config: Option<&str>, forward: bool) -> Option<toml::Value> {
    let names = codex_merged_env_vars(config, forward);
    let own = config
        .and_then(|c| c.parse::<toml::Table>().ok())
        .map(|c| codex_tiles_env_vars(&c))
        .unwrap_or_default();
    (forward || names != own).then_some(toml::Value::Array(names))
}

/// Whether Codex forwards an Omni CLI variable to the tiles server `config`
/// has, so a session with them set can fetch from Omni.
fn codex_forwards_cli(config: &str) -> bool {
    codex_forwards(Some(config), false).is_some()
}

/// Whether the tiles server in Codex's `config` already has every entry
/// [`codex_merged_env_vars`] gives it.
pub fn codex_has_forward(config: &str, forward: bool) -> bool {
    config.parse::<toml::Table>().is_ok_and(|c| {
        let own = codex_tiles_env_vars(&c);
        codex_merged_env_vars(Some(config), forward)
            .iter()
            .all(|v| own.contains(v))
    })
}

/// `config` with its tiles server's `env_vars` those of `before`, the config
/// `codex mcp add` wrote over, merged ([`codex_merged_env_vars`]), and every
/// other byte kept. A config that already has them comes back unchanged.
///
/// # Errors
///
/// When the file does not parse, has no `[mcp_servers.tiles]` header line,
/// or would mean anything else after the edit.
pub fn codex_forward(config: &str, before: Option<&str>, forward: bool) -> Result<String, String> {
    let names = codex_merged_env_vars(before, forward);
    let value = toml::Value::Array(names.clone());
    let by_hand = format!(
        "set {CODEX_ENV_VARS} = {} under [mcp_servers.tiles] in Codex's {CODEX_FILE} yourself",
        harness::toml_inline(&value)
    );
    let parsed = config
        .parse::<toml::Table>()
        .map_err(|_| format!("Codex's {CODEX_FILE} does not parse; {by_hand}"))?;
    if codex_tiles_env_vars(&parsed) == names {
        return Ok(config.to_string());
    }
    codex_tiles_set(config, parsed, CODEX_ENV_VARS, value, &by_hand)
}

/// The Codex server setting for how long Codex waits for one tool call, in
/// seconds; codex-cli 0.163.0 reads it from the server's table.
const CODEX_TIMEOUT: &str = "tool_timeout_sec";

/// `config` with `default_tools_approval_mode = "prompt"` as the first key of
/// its `[mcp_servers.tiles]` table and every other byte kept. A config that
/// already says `prompt` comes back unchanged.
///
/// # Errors
///
/// When the file does not parse, has no `[mcp_servers.tiles]` header line,
/// sets another approval mode, or would mean anything else after the edit.
pub fn codex_prompt(config: &str) -> Result<String, String> {
    let by_hand = format!(
        "add {CODEX_APPROVAL} = \"prompt\" under [mcp_servers.tiles] in Codex's {CODEX_FILE} yourself"
    );
    let parsed = config
        .parse::<toml::Table>()
        .map_err(|_| format!("Codex's {CODEX_FILE} does not parse; {by_hand}"))?;
    match codex_tiles_approval(&parsed) {
        Some(mode) if mode.as_str() == Some("prompt") => return Ok(config.to_string()),
        Some(_) => {
            return Err(format!(
                "Codex's {CODEX_FILE} sets {CODEX_APPROVAL} for the tiles server; Tiles leaves it"
            ));
        }
        None => {}
    }
    codex_tiles_set(
        config,
        parsed,
        CODEX_APPROVAL,
        toml::Value::String("prompt".into()),
        &by_hand,
    )
}

/// The `tool_timeout_sec` Codex's config gives the tiles server, in whole
/// seconds.
fn codex_tiles_timeout(config: &toml::Table) -> Option<f64> {
    let value = config
        .get("mcp_servers")?
        .get("tiles")?
        .get(CODEX_TIMEOUT)?;
    #[allow(clippy::cast_precision_loss)] // A timeout in seconds.
    value
        .as_integer()
        .map(|n| n as f64)
        .or_else(|| value.as_float())
}

/// `config` with `tool_timeout_sec = secs` in its `[mcp_servers.tiles]`
/// table and every other byte kept: a shorter timeout's line replaced, or
/// a new first line under the header. A config that already waits `secs`
/// or longer comes back unchanged, so Tiles only ever lengthens the wait.
///
/// # Errors
///
/// When the file does not parse, has no `[mcp_servers.tiles]` header line,
/// or would mean anything else after the edit.
pub fn codex_timeout(config: &str, secs: u64) -> Result<String, String> {
    let by_hand = format!(
        "add {CODEX_TIMEOUT} = {secs} under [mcp_servers.tiles] in Codex's {CODEX_FILE} yourself"
    );
    let parsed = config
        .parse::<toml::Table>()
        .map_err(|_| format!("Codex's {CODEX_FILE} does not parse; {by_hand}"))?;
    #[allow(clippy::cast_precision_loss)] // A timeout in seconds.
    if codex_tiles_timeout(&parsed).is_some_and(|t| t >= secs as f64) {
        return Ok(config.to_string());
    }
    let value = i64::try_from(secs).map_err(|_| format!("{secs} s is too long for Codex"))?;
    codex_tiles_set(
        config,
        parsed,
        CODEX_TIMEOUT,
        toml::Value::Integer(value),
        &by_hand,
    )
}

/// `config`, whose parse is `want`, with `key = value` in its
/// `[mcp_servers.tiles]` table and every other byte kept: the key's own
/// line in that table replaced when it has one, else a new first line
/// under the header. The edit stands only if the file then parses to
/// `want` with the key set.
fn codex_tiles_set(
    config: &str,
    mut want: toml::Table,
    key: &str,
    value: toml::Value,
    by_hand: &str,
) -> Result<String, String> {
    let line = format!("{key} = {}\n", harness::toml_inline(&value));
    let Some(tiles) = want
        .get_mut("mcp_servers")
        .and_then(|s| s.get_mut("tiles"))
        .and_then(toml::Value::as_table_mut)
    else {
        return Err(format!(
            "Codex's {CODEX_FILE} has no tiles server; {by_hand}"
        ));
    };
    let had = tiles.insert(key.into(), value).is_some();
    let mut end = 0;
    let header = config.split_inclusive('\n').find_map(|line| {
        end += line.len();
        (line.trim() == "[mcp_servers.tiles]").then_some(end)
    });
    let Some(at) = header else {
        return Err(format!(
            "Codex's {CODEX_FILE} has no [mcp_servers.tiles] line; {by_hand}"
        ));
    };
    let edited = if had {
        // The key's own line, before the table's end at the next header.
        let mut start = at;
        let old = config[at..]
            .split_inclusive('\n')
            .take_while(|l| !l.trim_start().starts_with('['))
            .find_map(|l| {
                let here = start;
                start += l.len();
                l.trim_start()
                    .strip_prefix(key)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
                    .then_some(here..here + l.len())
            });
        let Some(old) = old else {
            return Err(format!(
                "cannot change the line in Codex's {CODEX_FILE} safely; {by_hand}"
            ));
        };
        format!("{}{line}{}", &config[..old.start], &config[old.end..])
    } else {
        let newline = if config[..at].ends_with('\n') {
            ""
        } else {
            "\n"
        };
        format!("{}{newline}{line}{}", &config[..at], &config[at..])
    };
    if edited.parse::<toml::Table>().ok() == Some(want) {
        Ok(edited)
    } else {
        Err(format!(
            "cannot add the line to Codex's {CODEX_FILE} safely; {by_hand}"
        ))
    }
}

/// A Tiles-owned `OpenCode` config with every Tiles tool set to `ask`, for a
/// machine where Omni or a warehouse is now configured: `chart` and `theme`
/// at the `allow` an install without either wrote, and any tool of
/// [`every_tool`] the file does not list, become `ask`; `tools` are the
/// configured sources' own, such as `omni_topics`. An old `tiles_<tool>` key
/// moves to the tool's name first ([`opencode_moved`]). Any other value is
/// the user's and stays. `None` when the file is not Tiles' own or already
/// asks.
#[must_use]
pub fn opencode_ask(existing: &[u8], tools: &[&str]) -> Option<Vec<u8>> {
    opencode_file_is_ours(Some(existing)).ok()?;
    let mut config: serde_json::Value = serde_json::from_slice(existing).ok()?;
    let mut changed = opencode_moved(&mut config);
    let permission = config
        .as_object_mut()?
        .entry("permission")
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    for tool in every_tool(tools) {
        let key = addons::opencode_permission(tool);
        let preapproved = (tool == TOOL_NAME || tool == THEME_TOOL)
            && permission.get(&key).and_then(serde_json::Value::as_str) == Some("allow");
        if preapproved || !permission.contains_key(&key) {
            permission.insert(key, json!("ask"));
            changed = true;
        }
    }
    changed.then(|| config.to_string().into_bytes())
}

/// Whether Codex's config has a tiles server with no approval mode, so Codex
/// runs its tools as their hints say.
fn codex_needs_prompt(config: &str) -> bool {
    config.parse::<toml::Table>().is_ok_and(|c| {
        c.get("mcp_servers").and_then(|s| s.get("tiles")).is_some()
            && codex_tiles_approval(&c).is_none()
    })
}

/// Whether Codex's config has a tiles server that waits less than `secs`
/// for one tool call.
fn codex_needs_timeout(config: &str, secs: u64) -> bool {
    #[allow(clippy::cast_precision_loss)] // A timeout in seconds.
    config.parse::<toml::Table>().is_ok_and(|c| {
        c.get("mcp_servers").and_then(|s| s.get("tiles")).is_some()
            && !codex_tiles_timeout(&c).is_some_and(|t| t >= secs as f64)
    })
}

/// The line for a Codex whose tiles server may run its tools without asking;
/// with `forwarding`, only one that forwards the Omni CLI's variables to it.
#[must_use]
pub fn codex_unasked(dirs: &Dirs, forwarding: bool) -> Option<String> {
    let config = fs::read_to_string(dirs.codex_file()).ok()?;
    (codex_needs_prompt(&config) && (!forwarding || codex_forwards_cli(&config))).then(|| {
        format!(
            "Codex's tiles server has no {CODEX_APPROVAL}, so Codex may run its tools without asking; run tiles install codex"
        )
    })
}

/// The line for an `OpenCode` config under `dirs` that still keys a Tiles
/// tool's permission by its name before ADR-116, which no longer guards it:
/// the fix is an install for a config Tiles owns, a rename by hand for one
/// that holds the user's own settings.
#[must_use]
pub fn opencode_old_key_line(dirs: &Dirs) -> Option<String> {
    let existing = fs::read(dirs.opencode_file()).ok()?;
    let old = opencode_old_keys(&existing);
    let first = old.first()?;
    let new = addons::opencode_permission(
        first
            .strip_prefix(OPENCODE_PERMISSION_PREFIX)
            .and_then(|k| k.strip_prefix(tiles_mcp::OLD_PREFIX))
            .unwrap_or_default(),
    );
    let first = tiles_term::sanitize::line(first, 80);
    let new = tiles_term::sanitize::line(&new, 80);
    Some(if opencode_file_is_replaceable(Some(&existing)).is_ok() {
        format!(
            "OpenCode's {OPENCODE_FILE} keys a Tiles tool by its old name ({first}), which no longer guards it; run tiles install opencode"
        )
    } else {
        format!(
            "OpenCode's {OPENCODE_FILE} keys a Tiles tool by its old name ({first}), which no longer guards it; rename it to {new} by hand"
        )
    })
}

/// The installs under `dirs` that still run a Tiles tool without asking, for
/// a machine where Omni or a warehouse is configured, whose data tools are
/// `tools`, or whose Codex stops waiting sooner than `timeout`, the seconds
/// a configured source's chart call may take, each with the command that
/// fixes it, or the edit by hand for an `OpenCode` file an install refuses
/// or that names the tiles server and cannot be parsed.
#[must_use]
pub fn stale_installs(dirs: &Dirs, tools: &[&str], timeout: Option<u64>) -> Vec<String> {
    let mut out = Vec::new();
    let opencode = dirs.opencode_file();
    if let Ok(existing) = fs::read(&opencode) {
        if opencode_file_is_replaceable(Some(&existing)).is_err() {
            match opencode_runs_unasked(&existing, tools) {
                Ok(true) => out.push(format!(
                    "OpenCode's {OPENCODE_FILE} holds settings of yours and runs tiles_chart or a data tool without asking; tiles install opencode refuses that file, so set those tools to ask in it by hand"
                )),
                Err(err) if opencode_text_names_tiles(&existing) => {
                    let path = tiles_term::sanitize::line(&opencode.display().to_string(), 200);
                    out.push(format!(
                        "OpenCode's {path} could not be parsed ({err}); check whether it holds a tiles server and set its Tiles tools to ask by hand"
                    ));
                }
                Ok(false) | Err(_) => {}
            }
        } else if opencode_ask(&existing, tools).is_some() {
            out.push("OpenCode's Tiles install runs tiles_chart or a data tool without asking; run tiles install opencode".to_string());
        }
    }
    out.extend(codex_unasked(dirs, false));
    if let Some(secs) = timeout
        && let Ok(config) = fs::read_to_string(dirs.codex_file())
        && codex_needs_timeout(&config, secs)
    {
        let set = config
            .parse::<toml::Table>()
            .is_ok_and(|c| codex_tiles_timeout(&c).is_some());
        let has = if set {
            format!("a {CODEX_TIMEOUT} under {secs}")
        } else {
            format!("no {CODEX_TIMEOUT}")
        };
        out.push(format!(
            "Codex's tiles server has {has}, so Codex may stop waiting before a query ends; run tiles install codex"
        ));
    }
    out
}

/// Gives the installs Tiles made under `dirs` the approval settings an
/// install with Omni or a warehouse configured writes: every Tiles tool,
/// the data tools `tools` among them, `ask` in the `OpenCode` config Tiles
/// owns, `prompt` for Codex's tiles server, and, with `timeout`, the
/// seconds a configured source's chart call may take, a `tool_timeout_sec`
/// at least that long. A file Tiles does not own and a value the user set
/// stay as they are, but for a shorter timeout. Returns one line per
/// change or failure, naming only paths.
pub fn reapply_approvals(dirs: &Dirs, tools: &[&str], timeout: Option<u64>) -> Vec<String> {
    reapply_opencode(dirs, tools)
        .into_iter()
        .chain(reapply_codex(dirs, timeout))
        .map(|line| line.unwrap_or_else(|e| e))
        .collect()
}

/// What making an install ask did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Asking {
    /// What was set to ask.
    pub set: Option<String>,
    /// Why a Tiles tool may still run unasked.
    pub problem: Option<String>,
    /// Whether that is a setting of the user's own, which no Tiles command
    /// edits, rather than one Tiles could not set.
    pub theirs: bool,
}

impl Asking {
    /// What was set, or why a tool may still run unasked.
    ///
    /// # Errors
    ///
    /// When one may.
    pub fn result(self) -> Result<Option<String>, String> {
        match (self.set, self.problem) {
            (set, None) => Ok(set),
            (None, Some(problem)) => Err(problem),
            (Some(_), Some(problem)) => Err(format!("{problem} (the others are set to ask)")),
        }
    }
}

/// Makes the install of `harness` under `dirs` ask before each Tiles call, the
/// data tools `tools` among them. Unlike [`reapply_approvals`], which leaves
/// what it cannot read or does not own, an install that may still run a tool
/// unasked is a problem: its config cannot be read, parsed or edited, or is not
/// one an install writes.
#[must_use]
pub fn make_ask(harness: Harness, dirs: &Dirs, tools: &[&str]) -> Asking {
    match harness {
        Harness::OpenCode => {
            let (set, (problem, theirs)) = match reapply_opencode(dirs, tools).transpose() {
                Ok(set) => (set, opencode_problem(&dirs.opencode_file(), tools)),
                Err(e) => (None, (Some(e), false)),
            };
            Asking {
                set,
                problem,
                theirs,
            }
        }
        Harness::Codex => {
            let file = dirs.codex_file();
            let before = fs::read(&file).ok();
            let problem = edit_codex(&file, &codex_prompt).err();
            let changed = problem.is_none() && fs::read(&file).ok() != before;
            Asking {
                set: changed.then(|| codex_asks(&file)),
                problem,
                theirs: false,
            }
        }
        Harness::Pi | Harness::Claude => Asking::default(),
    }
}

/// Why the `OpenCode` config at `file` may run a tool unasked, and whether
/// what does is the user's own setting, with no value of Tiles' own left
/// ([`opencode_leaves_tiles_own`]).
fn opencode_problem(file: &Path, tools: &[&str]) -> (Option<String>, bool) {
    let path = tiles_term::sanitize::line(&file.display().to_string(), 200);
    let now = match fs::read(file) {
        Ok(now) => now,
        Err(e) => return (Some(format!("cannot read {path}: {e}")), false),
    };
    match opencode_runs_unasked(&now, tools) {
        Ok(false) => (None, false),
        Ok(true) => (
            Some(format!(
                "{path} holds settings of yours; set the Tiles tools to ask in it by hand"
            )),
            opencode_leaves_tiles_own(&now, tools) == Ok(false),
        ),
        Err(e) => (Some(format!("{path} could not be parsed ({e})")), false),
    }
}

/// Whether the install of `harness` under `dirs` may run a Tiles tool unasked:
/// one that does, or whose config is there and cannot be read, or names the
/// tiles server and cannot be parsed. Not one the user set another mode for.
#[must_use]
pub fn may_run_unasked(harness: Harness, dirs: &Dirs, tools: &[&str]) -> bool {
    use std::io::ErrorKind;
    let file = match harness {
        Harness::OpenCode => dirs.opencode_file(),
        Harness::Codex => dirs.codex_file(),
        Harness::Pi | Harness::Claude => return false,
    };
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) => return !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory),
    };
    if harness == Harness::OpenCode {
        return opencode_runs_unasked(&bytes, tools)
            .unwrap_or_else(|_| opencode_text_names_tiles(&bytes));
    }
    let holds = |text: &str| bytes.windows(text.len()).any(|w| w == text.as_bytes());
    let parsed = std::str::from_utf8(&bytes)
        .ok()
        .filter(|text| text.parse::<toml::Table>().is_ok());
    parsed.map_or_else(
        || holds("mcp_servers") && holds("tiles"),
        codex_needs_prompt,
    )
}

/// The line after Codex is set to ask.
fn codex_asks(file: &Path) -> String {
    format!(
        "set {CODEX_APPROVAL} = \"prompt\" for Codex's tiles server in {}",
        tiles_term::sanitize::line(&file.display().to_string(), 200)
    )
}

fn reapply_opencode(dirs: &Dirs, tools: &[&str]) -> Option<Result<String, String>> {
    let file = dirs.opencode_file();
    let edited = opencode_ask(&fs::read(&file).ok()?, tools)?;
    let path = tiles_term::sanitize::line(&file.display().to_string(), 200);
    Some(
        addons::write_file(&file, &edited)
            .map(|()| format!("set the Tiles tools to ask in {path}")),
    )
}

fn reapply_codex(dirs: &Dirs, timeout: Option<u64>) -> Vec<Result<String, String>> {
    let show = |p: &Path| tiles_term::sanitize::line(&p.display().to_string(), 200);
    let mut out = Vec::new();
    let codex = dirs.codex_file();
    if fs::read_to_string(&codex).is_ok_and(|c| codex_needs_prompt(&c)) {
        out.push(edit_codex(&codex, &codex_prompt).map(|()| codex_asks(&codex)));
    }
    if let Some(secs) = timeout
        && fs::read_to_string(&codex).is_ok_and(|c| codex_needs_timeout(&c, secs))
    {
        out.push(edit_codex(&codex, &|c| codex_timeout(c, secs)).map(|()| {
            format!(
                "set {CODEX_TIMEOUT} = {secs} for Codex's tiles server in {}",
                show(&codex)
            )
        }));
    }
    out
}

/// Applies `edit`, [`codex_prompt`], [`codex_timeout`] or [`codex_forward`], to the file at
/// `path`, writing it only if it changes. A symlinked config is edited
/// where it points.
fn edit_codex(path: &Path, edit: &dyn Fn(&str) -> Result<String, String>) -> Result<(), String> {
    let show = || tiles_term::sanitize::line(&path.display().to_string(), 200);
    let path = fs::canonicalize(path).map_err(|e| format!("cannot read {}: {e}", show()))?;
    let config = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", show()))?;
    let edited = edit(&config)?;
    if edited == config {
        return Ok(());
    }
    addons::write_file(&path, edited.as_bytes())
}

/// One step of an install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Write a file.
    Write(PathBuf, Vec<u8>),
    /// Run the harness's own command.
    Run(String, Vec<String>),
    /// Make Codex ask before each Tiles tool call, in this config file.
    CodexPrompt(PathBuf),
    /// Make Codex wait at least this many seconds for a Tiles tool call, in
    /// this config file.
    CodexTimeout(PathBuf, u64),
    /// Give Codex's tiles server, in this config file, the `env_vars` it had
    /// before the steps ran, with [`harness::FORWARD_ENV`] when true and
    /// without the Omni CLI's login names when not ([`codex_forward`]).
    CodexForward(PathBuf, bool),
    /// Remove an earlier `tiles install`'s `mcp.tiles` server from `OpenCode`'s
    /// `config.json` (backed up beside the file first, or moved aside when the
    /// file holds nothing else).
    CleanOpencode {
        /// The `OpenCode` `config.json` to clean up.
        path: PathBuf,
        /// Whether the file holds only an old Tiles install and will be moved
        /// aside.
        move_aside: bool,
    },
}

impl Step {
    /// The step in words, for `--dry-run` and the report.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Step::Write(path, _) => format!("write {}", path.display()),
            Step::Run(program, args) => format!("run {program} {}", args.join(" ")),
            Step::CodexPrompt(path) => format!(
                "set {CODEX_APPROVAL} = \"prompt\" under [mcp_servers.tiles] in {}",
                path.display()
            ),
            Step::CodexTimeout(path, secs) => format!(
                "set {CODEX_TIMEOUT} = {secs} under [mcp_servers.tiles] in {}",
                path.display()
            ),
            Step::CodexForward(path, true) => format!(
                "name {} in {CODEX_ENV_VARS} under [mcp_servers.tiles] in {}",
                harness::FORWARD_ENV.join(", "),
                path.display()
            ),
            Step::CodexForward(path, false) => format!(
                "keep your {CODEX_ENV_VARS} but {} under [mcp_servers.tiles] in {}",
                harness::CLI_ENV.join(" and "),
                path.display()
            ),
            Step::CleanOpencode {
                path,
                move_aside: true,
            } => format!("move {} aside", path.display()),
            Step::CleanOpencode {
                path,
                move_aside: false,
            } => format!(
                "remove tiles server from {} (backed up beside it)",
                path.display()
            ),
        }
    }
}

/// Who draws for an installed harness.
#[must_use]
pub fn installed_draw(harness: Harness) -> Draw {
    match harness {
        Harness::Pi => Draw::Image,
        _ => Draw::Text,
    }
}

/// The steps that install `harness` for the user whose home is `home`, with
/// `config_home` the XDG config directory and `codex_home` Codex's.
#[must_use]
pub fn steps(
    harness: Harness,
    home: &Path,
    config_home: &Path,
    codex_home: &Path,
    spec: &Spec,
) -> Vec<Step> {
    let tiles = spec.tiles.display().to_string();
    let draw_env = format!("TILES_DRAW={}", spec.draw.name());
    match harness {
        Harness::Pi => {
            let dir = pi_extension(home);
            vec![
                Step::Write(
                    dir.join("index.ts"),
                    addons::SOURCES[0].1.as_bytes().to_vec(),
                ),
                Step::Write(
                    dir.join("tool.json"),
                    addons::pi_tool(spec).to_string().into_bytes(),
                ),
            ]
        }
        Harness::OpenCode => {
            let dir = config_home.join("opencode");
            let instructions = dir.join(OPENCODE_INSTRUCTIONS);
            let config =
                addons::opencode_config(&tiles, &spec.env, &spec.reach, &[], &instructions);
            vec![
                Step::Write(
                    instructions,
                    addons::opencode_instructions(spec, Pane::Tool).into_bytes(),
                ),
                Step::Write(dir.join(OPENCODE_FILE), config.to_string().into_bytes()),
            ]
        }
        Harness::Claude => vec![Step::Run(
            "claude".into(),
            [
                "mcp", "add", "--scope", "user", "tiles", "-e", &draw_env, "--", &tiles, "mcp",
            ]
            .map(String::from)
            .to_vec(),
        )],
        Harness::Codex => {
            let mut add = ["mcp", "add", "tiles"].map(String::from).to_vec();
            for (k, v) in &spec.env {
                add.extend(["--env".to_string(), format!("{k}={v}")]);
            }
            add.extend(["--".to_string(), tiles, "mcp".into()]);
            let mut steps = vec![Step::Run("codex".into(), add)];
            if spec.reach.fetches() {
                steps.push(Step::CodexPrompt(codex_home.join(CODEX_FILE)));
            }
            if let Some(timeout) = spec.reach.tool_timeout() {
                steps.push(Step::CodexTimeout(
                    codex_home.join(CODEX_FILE),
                    harness::wait_secs(timeout),
                ));
            }
            // After the prompt line, so a step that fails before it leaves
            // the server without the variables.
            let config = codex_home.join(CODEX_FILE);
            let before = fs::read_to_string(&config).ok();
            if !codex_merged_env_vars(before.as_deref(), spec.forward).is_empty() {
                steps.push(Step::CodexForward(config, spec.forward));
            }
            steps.push(Step::Write(
                codex_home.join("skills/tiles-theme/SKILL.md"),
                addons::CODEX_THEME_SKILL.as_bytes().to_vec(),
            ));
            steps
        }
    }
}

/// The add-on spec an install of `harness` writes: the `tiles` at `tiles`,
/// who draws for an installed harness, what a session can fetch from, with
/// Omni in it and described to the model as `login` counts
/// ([`login::counted`]), and the engine's forms.
/// Where Codex forwards the Omni CLI's login, the only harness whose
/// installed server uses it, the server's tools are set to prompt and
/// [`harness::RUN_OMNI_ENV`] lets it read the variables Codex forwards
/// (ADR-072).
#[must_use]
pub fn spec(
    harness: Harness,
    tiles: PathBuf,
    mut reach: Reach,
    login: &login::Found,
    forms: Vec<FormEntry>,
) -> Spec {
    let draw = installed_draw(harness);
    let Counted {
        omni,
        described,
        forward,
    } = login::counted(login, harness);
    reach.omni = omni;
    let mut env = vec![("TILES_DRAW".to_string(), draw.name().to_string())];
    if forward {
        env.push(harness::run_omni(&reach));
    }
    Spec {
        tiles,
        draw,
        reach,
        env,
        describe_omni: described,
        forward,
        forms,
    }
}

/// Refuses an install that would overwrite a file of the user's:
/// [`opencode_file_is_replaceable`] for `OpenCode`, [`codex_setting_is_ours`]
/// for Codex.
///
/// # Errors
///
/// What the file holds and what to do instead.
pub fn refusal(harness: Harness, dirs: &Dirs) -> Result<(), String> {
    match harness {
        Harness::OpenCode => {
            opencode_file_is_replaceable(fs::read(dirs.opencode_file()).ok().as_deref())
        }
        Harness::Codex => {
            codex_setting_is_ours(fs::read_to_string(dirs.codex_file()).ok().as_deref())
        }
        Harness::Pi | Harness::Claude => Ok(()),
    }
}

/// Runs one harness command: program and arguments.
pub type RunCommand<'a> = dyn Fn(&str, &[String]) -> Result<(), String> + 'a;

/// Runs `program` with `args` on this terminal, as [`apply`]'s commands run.
///
/// # Errors
///
/// When it cannot start or exits unsuccessfully.
pub fn run_program(program: &str, args: &[String]) -> Result<(), String> {
    let status = std::process::Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

/// Runs `program` with `args` as [`run_program`] does, holding its output back
/// so `tiles setup` keeps to its step list (ADR-060); the start of what it wrote
/// to stderr joins the error, short enough that a fix after it stays on the line.
///
/// # Errors
///
/// When it cannot start or exits unsuccessfully.
pub fn run_quiet(program: &str, args: &[String]) -> Result<(), String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("cannot run {program}: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let said = tiles_term::sanitize::line(&said, 300);
    let status = output.status;
    if said.is_empty() {
        Err(format!("{program} exited with {status}"))
    } else {
        Err(format!("{program} exited with {status}: {said}"))
    }
}

/// Carries out the steps, running commands through `run`. Codex's
/// `env_vars` are read first, since `codex mcp add` writes the server's table
/// afresh. Returns the [`CleanedOpencode`] outcome when a step cleaned up
/// `OpenCode`'s `config.json`.
///
/// # Errors
///
/// The first step that failed.
pub fn apply(steps: &[Step], run: &RunCommand<'_>) -> Result<Option<CleanedOpencode>, String> {
    let before = steps.iter().find_map(|step| match step {
        Step::CodexForward(path, _) => fs::read_to_string(path).ok(),
        _ => None,
    });
    let mut cleaned = None;
    for step in steps {
        match step {
            Step::Write(path, bytes) => addons::write_file(path, bytes)?,
            Step::Run(program, args) => run(program, args)?,
            Step::CodexPrompt(path) => edit_codex(path, &codex_prompt)?,
            Step::CodexTimeout(path, secs) => edit_codex(path, &|c| codex_timeout(c, *secs))?,
            Step::CodexForward(path, forward) => {
                edit_codex(path, &|c| codex_forward(c, before.as_deref(), *forward))?;
            }
            Step::CleanOpencode { path, .. } => {
                cleaned = Some(opencode_clean::clean_opencode_file(path)?);
            }
        }
    }
    Ok(cleaned)
}

/// `permission` with the pane's tools at `ask`, where the build has them
/// (ADR-073): what an `OpenCode` install writes beside the other tools.
#[cfg(test)]
pub(crate) fn with_pane(mut permission: serde_json::Value) -> serde_json::Value {
    for tool in tiles_mcp::PANE_TOOLS {
        permission[crate::addons::opencode_permission(tool)] = "ask".into();
    }
    permission
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    use tiles_mcp::instructions::Draw;

    use super::{Dirs, Step, apply, installed_draw, reapply_approvals, stale_installs, steps};
    use crate::addons::Spec;
    use crate::harness::Harness;

    fn spec(h: Harness) -> Spec {
        Spec {
            tiles: PathBuf::from("/opt/tiles"),
            draw: installed_draw(h),
            reach: tiles_mcp::source::Reach::default(),
            env: vec![("TILES_DRAW".into(), installed_draw(h).name().into())],
            forward: false,
            describe_omni: true,
            forms: vec![],
        }
    }

    #[test]
    fn pi_and_opencode_get_their_add_on_files() {
        let home = Path::new("/home/u");
        let s = steps(
            Harness::Pi,
            home,
            &home.join(".config"),
            home,
            &spec(Harness::Pi),
        );
        let paths: Vec<String> = s.iter().map(Step::describe).collect();
        assert_eq!(
            paths,
            [
                "write /home/u/.pi/agent/extensions/tiles/index.ts",
                "write /home/u/.pi/agent/extensions/tiles/tool.json"
            ]
        );
        let s = steps(
            Harness::OpenCode,
            home,
            Path::new("/xdg"),
            home,
            &spec(Harness::OpenCode),
        );
        assert_eq!(s[0].describe(), "write /xdg/opencode/tiles-instructions.md");
        assert_eq!(s[1].describe(), "write /xdg/opencode/config.json");
        let Step::Write(_, config) = &s[1] else {
            panic!()
        };
        let config: serde_json::Value = serde_json::from_slice(config).unwrap();
        assert_eq!(
            config["mcp"]["tiles"]["command"],
            serde_json::json!(["/opt/tiles", "mcp"])
        );
        assert_eq!(config["mcp"]["tiles"]["environment"]["TILES_DRAW"], "text");
        assert_eq!(
            config["instructions"][0],
            "/xdg/opencode/tiles-instructions.md"
        );
    }

    #[test]
    fn an_opencode_config_json_of_the_users_is_never_overwritten() {
        use super::opencode_file_is_ours;
        assert!(opencode_file_is_ours(None).is_ok());
        assert!(
            opencode_file_is_ours(Some(
                br#"{"mcp":{"tiles":{}},"permission":{"tiles_chart":"ask"},"instructions":["/xdg/opencode/tiles-instructions.md"]}"#
            ))
            .is_ok()
        );
        assert!(
            opencode_file_is_ours(Some(br#"{"mcp":{"tiles":{}},"instructions":["x"]}"#)).is_err()
        );
        assert!(opencode_file_is_ours(Some(br#"{"instructions":"x"}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"instructions":[1]}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"permission":{"bash":"ask"}}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"permission":"ask"}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"theme":"x"}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"mcp":{"github":{}}}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"mcp":"x"}"#)).is_err());
        assert!(opencode_file_is_ours(Some(br#"{"command":"x"}"#)).is_err());
        assert!(opencode_file_is_ours(Some(b"// jsonc\n{}")).is_err());
    }

    #[test]
    fn claude_and_codex_use_their_own_mcp_add() {
        let home = Path::new("/home/u");
        assert_eq!(
            steps(Harness::Claude, home, home, home, &spec(Harness::Claude))[0].describe(),
            "run claude mcp add --scope user tiles -e TILES_DRAW=text -- /opt/tiles mcp"
        );
        let codex = steps(Harness::Codex, home, home, home, &spec(Harness::Codex));
        let described: Vec<String> = codex.iter().map(Step::describe).collect();
        assert_eq!(
            described,
            [
                "run codex mcp add tiles --env TILES_DRAW=text -- /opt/tiles mcp",
                "write /home/u/skills/tiles-theme/SKILL.md",
            ]
        );
        assert_eq!(installed_draw(Harness::Pi), Draw::Image);
    }

    #[test]
    fn codex_with_omni_is_set_to_ask_before_each_call() {
        let home = Path::new("/home/u");
        let mut s = spec(Harness::Codex);
        s.reach.omni = true;
        let codex = steps(Harness::Codex, home, home, Path::new("/codex"), &s);
        let described: Vec<String> = codex.iter().map(Step::describe).collect();
        assert_eq!(
            described,
            [
                "run codex mcp add tiles --env TILES_DRAW=text -- /opt/tiles mcp",
                "set default_tools_approval_mode = \"prompt\" under [mcp_servers.tiles] in /codex/config.toml",
                "write /codex/skills/tiles-theme/SKILL.md",
            ]
        );
    }

    /// ADR-072: with the Omni CLI's login, the Codex install names the two
    /// variables, asks before each call and tells its server it may read
    /// them; no other harness's install changes.
    #[test]
    fn codex_with_the_omni_cli_login_forwards_its_names_and_asks() {
        let home = Path::new("/home/u");
        let of = |h, forward| {
            let base = tiles_omni::BaseUrl::parse("https://cli.omniapp.co").unwrap();
            let login = if forward {
                tiles_omni::Login::Found((base, tiles_omni::Source::OmniCli))
            } else {
                tiles_omni::Login::Absent
            };
            super::spec(
                h,
                PathBuf::from("/opt/tiles"),
                tiles_mcp::source::Reach::default(),
                &login,
                Vec::new(),
            )
        };
        let described: Vec<String> = steps(
            Harness::Codex,
            home,
            home,
            Path::new("/codex"),
            &of(Harness::Codex, true),
        )
        .iter()
        .map(Step::describe)
        .collect();
        assert_eq!(
            described,
            [
                "run codex mcp add tiles --env TILES_DRAW=text --env TILES_RUN_OMNI=1 -- /opt/tiles mcp",
                "set default_tools_approval_mode = \"prompt\" under [mcp_servers.tiles] in /codex/config.toml",
                "name OMNI_BASE_URL, OMNI_API_TOKEN, TILES_OMNI_MODEL_ID in env_vars under [mcp_servers.tiles] in /codex/config.toml",
                "write /codex/skills/tiles-theme/SKILL.md",
            ]
        );
        for h in [Harness::Claude, Harness::OpenCode, Harness::Pi] {
            assert_eq!(
                steps(h, home, home, home, &of(h, true)),
                steps(h, home, home, home, &of(h, false)),
                "{h:?}"
            );
        }
    }

    #[test]
    fn the_codex_env_vars_line_names_the_omni_cli_variables_and_nothing_else_changes() {
        let forward = |c: &str| super::codex_forward(c, Some(c), true);
        let edited = forward(CODEX_ADDED).unwrap();
        let line = "env_vars = [\"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]\n";
        assert_eq!(edited.replace(line, ""), CODEX_ADDED);
        assert_eq!(forward(&edited).unwrap(), edited);
        // Every entry stays but the login's names, which come and go.
        let own = CODEX_ADDED.replace(
            "args = [\"mcp\"]\n",
            "args = [\"mcp\"]\nenv_vars = [\"HTTPS_PROXY\", { name = \"X\", source = \"remote\" }]\n",
        );
        let both = forward(&own).unwrap();
        let table: toml::Table = both.parse().unwrap();
        let names = super::codex_tiles_env_vars(&table);
        assert_eq!(names.len(), 5, "{both}");
        assert_eq!(names[0].as_str(), Some("HTTPS_PROXY"));
        let without = super::codex_forwards(Some(&both), false).unwrap();
        assert_eq!(
            without.as_array().unwrap()[..],
            [&names[..2], &names[4..]].concat(),
            "a run with another login takes its names out and no other"
        );
        assert_eq!(super::codex_forwards(Some(&own), false), None);
        assert_eq!(super::codex_forwards(None, false), None);
        let limit = CODEX_ADDED.replace(
            "args = [\"mcp\"]\n",
            "args = [\"mcp\"]\nenv_vars = [\"TILES_OMNI_MODEL_ID\"]\n",
        );
        assert!(!super::codex_forwards_cli(&limit), "a limit is no login");
        assert_eq!(
            super::codex_merged_env_vars(Some(&limit), false),
            [toml::Value::from("TILES_OMNI_MODEL_ID")],
            "a limit of the user's own stays"
        );
        for broken in ["= oops", "model = \"o3\"\n"] {
            let e = forward(broken).unwrap_err();
            assert!(
                e.contains("[\"OMNI_BASE_URL\", \"OMNI_API_TOKEN\", \"TILES_OMNI_MODEL_ID\"]"),
                "{e}"
            );
        }
    }

    /// ADR-013: an install that forwards the login and lost its prompt line
    /// is named, and one that does not forward it is not.
    #[test]
    fn a_codex_that_forwards_the_login_unasked_is_named() {
        let dirs = fake_dirs("codex-forward-unasked");
        std::fs::create_dir_all(&dirs.codex_home).unwrap();
        let write = |c: &str| std::fs::write(dirs.codex_file(), c).unwrap();
        write(CODEX_ADDED);
        assert_eq!(super::codex_unasked(&dirs, true), None);
        let forwarding = super::codex_forward(CODEX_ADDED, None, true).unwrap();
        write(&forwarding);
        assert!(super::codex_unasked(&dirs, true).is_some());
        write(&super::codex_prompt(&forwarding).unwrap());
        assert_eq!(super::codex_unasked(&dirs, true), None);
        let _ = std::fs::remove_dir_all(dirs.codex_home.parent().unwrap());
    }

    #[test]
    fn a_configured_warehouse_makes_codex_prompt_and_opencode_ask() {
        let home = Path::new("/home/u");
        let mut s = spec(Harness::Codex);
        s.reach.offers.push(tiles_mcp::source::Offer {
            name: "warehouse",
            origin: "BigQuery",
            tools: vec![tiles_mcp::source::Tool {
                name: "warehouse_models",
                title: "t",
                description: "d",
                input: serde_json::json!({}),
            }],
            instruction: "Pass data.warehouse.".into(),
            chart_line: String::new(),
            tool_timeout: std::time::Duration::from_secs(300),
        });
        let codex = steps(Harness::Codex, home, home, Path::new("/codex"), &s);
        assert!(
            codex
                .iter()
                .any(|step| matches!(step, Step::CodexPrompt(_)))
        );
        assert!(
            codex.contains(&Step::CodexTimeout(
                Path::new("/codex/config.toml").into(),
                330
            )),
            "Codex waits out the warehouse's 300 s budget: {codex:?}"
        );
        assert_eq!(
            Step::CodexTimeout(Path::new("/codex/config.toml").into(), 330).describe(),
            "set tool_timeout_sec = 330 under [mcp_servers.tiles] in /codex/config.toml"
        );
        let opencode = steps(Harness::OpenCode, home, home, Path::new("/codex"), &s);
        let Step::Write(_, config) = &opencode[1] else {
            panic!("the config file: {opencode:?}");
        };
        let config: serde_json::Value = serde_json::from_slice(config).unwrap();
        for tool in ["tiles_chart", "tiles_theme", "tiles_warehouse_models"] {
            assert_eq!(config["permission"][tool], "ask", "{tool}");
        }
        let Step::Write(_, instructions) = &opencode[0] else {
            panic!("the instruction file");
        };
        assert!(String::from_utf8_lossy(instructions).contains("Pass data.warehouse."));
    }

    /// What `codex mcp add tiles --env TILES_DRAW=text -- /opt/tiles mcp`
    /// (codex-cli 0.163.0) writes over a config of the user's.
    const CODEX_ADDED: &str = "# my config\nmodel = \"o3\"\n\n[mcp_servers.other]\ncommand = \"x\"\n\n[mcp_servers.tiles]\ncommand = \"/opt/tiles\"\nargs = [\"mcp\"]\n\n[mcp_servers.tiles.env]\nTILES_DRAW = \"text\"\n";

    #[test]
    fn the_codex_prompt_line_is_added_and_nothing_else_changes() {
        use super::codex_prompt;
        let line = "default_tools_approval_mode = \"prompt\"\n";
        let edited = codex_prompt(CODEX_ADDED).unwrap();
        assert_eq!(edited.replacen(line, "", 1), CODEX_ADDED);
        let config: toml::Table = edited.parse().unwrap();
        assert_eq!(
            config["mcp_servers"]["tiles"]["default_tools_approval_mode"].as_str(),
            Some("prompt")
        );
        assert_eq!(
            config["mcp_servers"]["other"]["command"].as_str(),
            Some("x")
        );
        assert_eq!(
            codex_prompt(&edited).unwrap(),
            edited,
            "a second run changes nothing"
        );
        let unterminated = "[mcp_servers.tiles]";
        let edited = codex_prompt(unterminated).unwrap();
        assert_eq!(edited, format!("[mcp_servers.tiles]\n{line}"));
        assert!(codex_prompt("model = \"o3\"\n").is_err(), "no tiles server");
        assert!(codex_prompt("mcp_servers = { tiles = { command = \"t\" } }\n").is_err());
        assert!(codex_prompt("[mcp_servers.tiles\n").is_err());
    }

    #[test]
    fn the_codex_timeout_line_is_added_or_lengthened_and_nothing_else_changes() {
        use super::{codex_prompt, codex_timeout};
        let line = "tool_timeout_sec = 330\n";
        let edited = codex_timeout(CODEX_ADDED, 330).unwrap();
        assert_eq!(edited.replacen(line, "", 1), CODEX_ADDED);
        let config: toml::Table = edited.parse().unwrap();
        assert_eq!(
            config["mcp_servers"]["tiles"]["tool_timeout_sec"].as_integer(),
            Some(330)
        );
        assert_eq!(
            codex_timeout(&edited, 330).unwrap(),
            edited,
            "a second run changes nothing"
        );
        let both = codex_prompt(&edited).unwrap();
        assert_eq!(codex_timeout(&both, 330).unwrap(), both);
        let short = both.replace(line, "tool_timeout_sec = 60 # mine\n");
        let raised = codex_timeout(&short, 330).unwrap();
        assert_eq!(raised, both, "a shorter wait is lengthened in place");
        let long = both.replace(line, "tool_timeout_sec = 900.5\n");
        assert_eq!(
            codex_timeout(&long, 330).unwrap(),
            long,
            "a longer wait stays"
        );
        assert!(
            codex_timeout("model = \"o3\"\n", 330).is_err(),
            "no tiles server"
        );
        let dotted = "[mcp_servers]\ntiles.command = \"t\"\ntiles.tool_timeout_sec = 60\n";
        assert!(
            codex_timeout(dotted, 330).is_err(),
            "no line to change safely"
        );
    }

    #[test]
    fn a_codex_approval_setting_of_the_users_is_never_touched() {
        use super::{codex_prompt, codex_setting_is_ours};
        let theirs = CODEX_ADDED.replace(
            "[mcp_servers.tiles]\n",
            "[mcp_servers.tiles]\ndefault_tools_approval_mode = \"approve\"\n",
        );
        assert!(codex_setting_is_ours(Some(&theirs)).is_err());
        assert!(codex_prompt(&theirs).is_err());
        let ours = codex_prompt(CODEX_ADDED).unwrap();
        assert!(codex_setting_is_ours(Some(&ours)).is_ok());
        assert!(codex_setting_is_ours(Some(CODEX_ADDED)).is_ok());
        assert!(codex_setting_is_ours(None).is_ok());
    }

    #[test]
    fn the_codex_prompt_step_edits_the_file_a_symlink_points_to() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("tiles-codex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
        let target = dir.join("dotfiles/config.toml");
        std::fs::write(&target, CODEX_ADDED).unwrap();
        let link = dir.join("config.toml");
        symlink(&target, &link).unwrap();
        let run = |_: &str, _: &[String]| Ok(());
        apply(&[Step::CodexPrompt(link.clone())], &run).unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        let edited = std::fs::read_to_string(&target).unwrap();
        assert_eq!(edited, super::codex_prompt(CODEX_ADDED).unwrap());
        let missing = apply(&[Step::CodexPrompt(dir.join("none.toml"))], &run);
        assert!(missing.unwrap_err().starts_with("cannot read"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_writes_files_and_runs_commands_in_order() {
        let dir = std::env::temp_dir().join(format!("tiles-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let ran = RefCell::new(Vec::new());
        let run = |p: &str, a: &[String]| {
            ran.borrow_mut().push(format!("{p} {}", a.join(" ")));
            Ok(())
        };
        let s = vec![
            Step::Write(dir.join("a/b.ts"), b"x".to_vec()),
            Step::Run("codex".into(), vec!["mcp".into()]),
        ];
        apply(&s, &run).unwrap();
        assert_eq!(std::fs::read(dir.join("a/b.ts")).unwrap(), b"x");
        assert_eq!(*ran.borrow(), ["codex mcp"]);
        let failing = |_: &str, _: &[String]| Err("codex: not found".to_string());
        assert_eq!(apply(&s[1..], &failing).unwrap_err(), "codex: not found");
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Keychain(RefCell<Vec<(String, String)>>);

    impl tiles_omni::SecretStore for Keychain {
        fn get(&self, account: &str) -> Result<Option<String>, tiles_omni::ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .find(|(a, _)| a == account)
                .map(|(_, v)| v.clone()))
        }
        fn any_key(&self) -> Result<bool, tiles_omni::ConfigError> {
            Ok(self
                .0
                .borrow()
                .iter()
                .any(|(a, _)| a.starts_with("api-key@")))
        }
        fn put(&self, account: &str, value: &str) -> Result<(), tiles_omni::ConfigError> {
            self.0.borrow_mut().push((account.into(), value.into()));
            Ok(())
        }
    }

    /// An empty directory variable is unset: the harnesses read it so, and a
    /// path under the working directory is no one's config.
    #[test]
    fn an_empty_directory_variable_is_unset() {
        let dirs = |set: &[(&str, &str)]| {
            Dirs::from_env(&|key: &str| {
                set.iter()
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| (*v).to_string())
            })
        };
        let unset = dirs(&[("HOME", "/h")]);
        assert!(unset.is_some());
        for empty in ["XDG_CONFIG_HOME", "CODEX_HOME"] {
            assert_eq!(dirs(&[("HOME", "/h"), (empty, "")]), unset, "{empty}");
        }
        assert_eq!(dirs(&[("HOME", "")]), None);
        let set = dirs(&[
            ("HOME", "/h"),
            ("XDG_CONFIG_HOME", "/x"),
            ("CODEX_HOME", "/c"),
        ]);
        let set = set.unwrap();
        assert_eq!(
            (set.config_home, set.codex_home),
            ("/x".into(), "/c".into())
        );
    }

    fn fake_dirs(name: &str) -> Dirs {
        let root = std::env::temp_dir().join(format!("tiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Dirs {
            home: root.join("home"),
            config_home: root.join("xdg"),
            codex_home: root.join("codex"),
        }
    }

    /// Installs `OpenCode` and Codex with no Omni configured, `codex mcp add`
    /// faked by writing what it writes.
    fn install_without_omni(dirs: &Dirs) {
        let codex_file = dirs.codex_home.join("config.toml");
        let run = |program: &str, _: &[String]| {
            assert_eq!(program, "codex");
            crate::addons::write_file(&codex_file, CODEX_ADDED.as_bytes())
        };
        for h in [Harness::OpenCode, Harness::Codex] {
            let s = steps(h, &dirs.home, &dirs.config_home, &dirs.codex_home, &spec(h));
            apply(&s, &run).unwrap();
        }
    }

    fn opencode_permission(dirs: &Dirs) -> serde_json::Value {
        let bytes = std::fs::read(dirs.config_home.join("opencode/config.json")).unwrap();
        serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["permission"].clone()
    }

    use super::with_pane;

    const KEY: &str = "omni_planted_key_7Yq2xL9vR4";
    const OMNI_TOOLS: &[&str] = &[tiles_mcp::OMNI_TOPICS_TOOL, tiles_mcp::OMNI_FIELDS_TOOL];

    #[test]
    fn set_key_after_an_install_without_omni_makes_every_tiles_tool_ask() {
        let dirs = fake_dirs("install-then-set-key");
        install_without_omni(&dirs);
        assert_eq!(
            opencode_permission(&dirs),
            with_pane(serde_json::json!({ "tiles_chart": "allow", "tiles_theme": "allow" }))
        );
        assert_eq!(stale_installs(&dirs, OMNI_TOOLS, None).len(), 2);
        let keychain = Keychain(RefCell::new(Vec::new()));
        let said = crate::omni::set_key(
            "https://acme.omniapp.co",
            &mut format!("{KEY}\n").as_bytes(),
            &keychain,
            Some(&dirs),
        )
        .unwrap();
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(
            said[1].starts_with("set the Tiles tools to ask in "),
            "{said:?}"
        );
        assert!(
            said[2].starts_with(
                "set default_tools_approval_mode = \"prompt\" for Codex's tiles server in "
            ),
            "{said:?}"
        );
        assert!(
            said[3].starts_with("opencode and codex sessions already open keep the settings"),
            "{said:?}"
        );
        assert!(said.iter().all(|l| !l.contains(KEY) && !l.contains("7Yq2")));
        assert_eq!(
            opencode_permission(&dirs),
            with_pane(serde_json::json!({
                "tiles_chart": "ask",
                "tiles_theme": "ask",
                "tiles_omni_topics": "ask",
                "tiles_omni_fields": "ask",
            }))
        );
        let codex = std::fs::read_to_string(dirs.codex_home.join("config.toml")).unwrap();
        assert_eq!(codex, super::codex_prompt(CODEX_ADDED).unwrap());
        assert_eq!(
            stale_installs(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        assert!(
            reapply_approvals(&dirs, OMNI_TOOLS, None).is_empty(),
            "a second run changes nothing"
        );
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    /// Adds the key `OpenCode` 1.19.3, 1.19.5 and 1.19.6 add to the `config.json`
    /// Tiles wrote, the first time they load it.
    fn opencode_loads(dirs: &Dirs) {
        let file = dirs.opencode_file();
        let mut config: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        config["$schema"] = serde_json::json!("https://opencode.ai/config.json");
        crate::addons::write_file(&file, config.to_string().as_bytes()).unwrap();
    }

    #[test]
    fn opencodes_schema_key_leaves_the_config_tiles_own() {
        let dirs = fake_dirs("schema-key-ours");
        install_without_omni(&dirs);
        opencode_loads(&dirs);
        assert_eq!(super::refusal(Harness::OpenCode, &dirs), Ok(()));
        let file = dirs.opencode_file();
        for not_ours in [
            br#"{"$schema":"https://opencode.ai/config.json","theme":"x"}"#.as_slice(),
            br#"{"$schema":"https://opencode.ai/config.json","mcp":{"github":{}}}"#.as_slice(),
        ] {
            crate::addons::write_file(&file, not_ours).unwrap();
            assert!(super::refusal(Harness::OpenCode, &dirs).is_err());
        }
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn opencodes_schema_key_still_gets_the_warning_and_the_ask_entries() {
        let dirs = fake_dirs("schema-key-ask");
        install_without_omni(&dirs);
        opencode_loads(&dirs);
        assert!(
            stale_installs(&dirs, OMNI_TOOLS, None)
                .iter()
                .any(|l| l.starts_with("OpenCode's Tiles install runs tiles_chart")),
            "{:?}",
            stale_installs(&dirs, OMNI_TOOLS, None)
        );
        let changed = reapply_approvals(&dirs, OMNI_TOOLS, None);
        assert!(
            changed
                .iter()
                .any(|l| l.starts_with("set the Tiles tools to ask in ")),
            "{changed:?}"
        );
        assert_eq!(
            opencode_permission(&dirs),
            with_pane(serde_json::json!({
                "tiles_chart": "ask",
                "tiles_theme": "ask",
                "tiles_omni_topics": "ask",
                "tiles_omni_fields": "ask",
            }))
        );
        let bytes = std::fs::read(dirs.opencode_file()).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(config["$schema"], "https://opencode.ai/config.json");
        assert!(
            !stale_installs(&dirs, OMNI_TOOLS, None)
                .iter()
                .any(|l| l.starts_with("OpenCode's")),
        );
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn opencodes_schema_key_does_not_make_the_users_permissions_ours() {
        let dirs = fake_dirs("schema-key-users-permissions");
        let file = dirs.opencode_file();
        let mine = br#"{"$schema":"https://opencode.ai/config.json","permission":{"bash":"ask"},"instructions":["~/rules.md"]}"#;
        crate::addons::write_file(&file, mine).unwrap();
        assert!(super::refusal(Harness::OpenCode, &dirs).is_err());
        assert_eq!(
            stale_installs(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        assert_eq!(
            reapply_approvals(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        assert_eq!(std::fs::read(&file).unwrap(), mine);
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn an_install_refuses_settings_tiles_never_writes() {
        let dirs = fake_dirs("refuses-users-values");
        install_without_omni(&dirs);
        opencode_loads(&dirs);
        let file = dirs.opencode_file();
        let loaded: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let edited = |pointer: &str, value: serde_json::Value| {
            let mut config = loaded.clone();
            let (parent, key) = pointer.rsplit_once('/').unwrap();
            config.pointer_mut(parent).unwrap()[key] = value;
            config.to_string()
        };
        for mine in [
            edited("/permission/tiles_chart", serde_json::json!("deny")),
            edited("/permission/tiles_omni_topics", serde_json::json!("allow")),
            edited("/mcp/tiles/environment/MINE", serde_json::json!("1")),
            edited(
                "/mcp/tiles/environment/TILES_DRAW",
                serde_json::json!("image"),
            ),
            edited("/mcp/tiles/enabled", serde_json::json!(false)),
            edited("/mcp/tiles/timeout", serde_json::json!(5000)),
            edited(
                "/mcp/tiles/command",
                serde_json::json!(["/opt/tiles", "mcp", "--mine"]),
            ),
        ] {
            crate::addons::write_file(&file, mine.as_bytes()).unwrap();
            assert!(super::refusal(Harness::OpenCode, &dirs).is_err(), "{mine}");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), mine);
        }
        for explained in [
            edited("/permission/tiles_chart", serde_json::json!("ask")),
            edited("/permission/tiles_omni_topics", serde_json::json!("ask")),
            edited(
                "/mcp/tiles/command",
                serde_json::json!(["/old/tiles", "mcp"]),
            ),
        ] {
            crate::addons::write_file(&file, explained.as_bytes()).unwrap();
            assert_eq!(
                super::refusal(Harness::OpenCode, &dirs),
                Ok(()),
                "{explained}"
            );
        }
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn a_refused_config_that_runs_tools_unasked_gets_the_by_hand_warning() {
        let dirs = fake_dirs("refused-by-hand-warning");
        install_without_omni(&dirs);
        let file = dirs.opencode_file();
        let installed: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let by_hand = |config: &serde_json::Value| {
            crate::addons::write_file(&file, config.to_string().as_bytes()).unwrap();
            let lines = stale_installs(&dirs, OMNI_TOOLS, None);
            let lines: Vec<_> = lines
                .iter()
                .filter(|l| l.starts_with("OpenCode's"))
                .collect();
            assert!(lines.len() <= 1, "{lines:?}");
            lines.first().is_some_and(|l| {
                assert!(!l.contains("run tiles install"), "{l}");
                l.contains("refuses that file") && l.contains("by hand")
            })
        };
        let asks = with_pane(serde_json::json!({
            "tiles_chart": "ask",
            "tiles_theme": "ask",
            "tiles_omni_topics": "ask",
            "tiles_omni_fields": "ask",
        }));

        let mut extra_permission = installed.clone();
        extra_permission["permission"]["bash"] = serde_json::json!("ask");
        assert!(by_hand(&extra_permission));
        let mut extra_instructions = installed.clone();
        extra_instructions["instructions"] = serde_json::json!(["~/rules.md"]);
        assert!(by_hand(&extra_instructions));
        let mut users_value = installed.clone();
        users_value["permission"]["tiles_chart"] = serde_json::json!("deny");
        assert!(by_hand(&users_value));
        let mut users_allow = installed.clone();
        users_allow["permission"] = asks.clone();
        users_allow["permission"]["tiles_omni_fields"] = serde_json::json!("allow");
        assert!(by_hand(&users_allow));
        let mut users_env = installed.clone();
        users_env["mcp"]["tiles"]["environment"]["MINE"] = serde_json::json!("1");
        assert!(by_hand(&users_env));

        let mut asks_everything = installed;
        asks_everything["permission"] = asks;
        asks_everything["permission"]["bash"] = serde_json::json!("ask");
        assert!(!by_hand(&asks_everything), "every Tiles tool asks");
        let mut no_server = extra_permission.clone();
        no_server.as_object_mut().unwrap().remove("mcp");
        assert!(!by_hand(&no_server), "no tiles server to run");

        let before = serde_json::to_vec(&extra_permission).unwrap();
        crate::addons::write_file(&file, &before).unwrap();
        assert!(
            reapply_approvals(&dirs, OMNI_TOOLS, None)
                .iter()
                .all(|l| !l.starts_with("set the Tiles tools"))
        );
        assert_eq!(std::fs::read(&file).unwrap(), before, "the refusal stays");
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn reapplying_approvals_keeps_the_users_own_values_and_files() {
        let dirs = fake_dirs("reapply-keeps-user-values");
        let opencode = dirs.config_home.join("opencode/config.json");
        let codex = dirs.codex_home.join("config.toml");
        let mine = br#"{"permission":{"tiles_chart":"deny","tiles_omni_topics":"allow"}}"#;
        crate::addons::write_file(&opencode, mine).unwrap();
        let theirs = CODEX_ADDED.replace(
            "[mcp_servers.tiles]\n",
            "[mcp_servers.tiles]\ndefault_tools_approval_mode = \"approve\"\n",
        );
        crate::addons::write_file(&codex, theirs.as_bytes()).unwrap();
        let changed = reapply_approvals(&dirs, OMNI_TOOLS, None);
        assert_eq!(changed.len(), 1, "{changed:?}");
        assert_eq!(
            opencode_permission(&dirs),
            with_pane(serde_json::json!({
                "tiles_chart": "deny",
                "tiles_theme": "ask",
                "tiles_omni_topics": "allow",
                "tiles_omni_fields": "ask",
            }))
        );
        assert_eq!(std::fs::read_to_string(&codex).unwrap(), theirs);
        let not_ours = br#"{"theme":"x","permission":{"tiles_chart":"allow"}}"#;
        crate::addons::write_file(&opencode, not_ours).unwrap();
        assert_eq!(
            reapply_approvals(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        assert_eq!(std::fs::read(&opencode).unwrap(), not_ours);
        assert_eq!(
            stale_installs(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn jsonc_parser_handles_comments_trailing_commas_and_rejects_broken_input() {
        use super::parse_opencode_jsonc;

        // Line comments, block comments (including /**/ and /***/), trailing
        // commas across comments, BOM, and comment markers inside strings.
        let sample = "\u{feff}{\n\
            // leading line comment\n\
            \"url\": \"https://opencode.ai/config.json\",\n\
            \"quoted\": \"a\\\"//b /* c */ \\\\\", // inline comment\n\
            /* multi-line\n\
               // nested-looking line comment\n\
               block comment */\n\
            \"arr\": [1, 2, /**/ /***/ ],\n\
            \"nested\": { \"x\": true, /* trailing */ },\r\n\
            // comment at EOF without newline";
        let parsed = parse_opencode_jsonc(format!("{sample}\n}}").as_bytes()).unwrap();
        assert_eq!(parsed["url"], "https://opencode.ai/config.json");
        assert_eq!(parsed["quoted"], "a\"//b /* c */ \\");
        assert_eq!(parsed["arr"], serde_json::json!([1, 2]));
        assert_eq!(parsed["nested"]["x"], true);

        // Trailing // comment with no newline at EOF.
        let eof_comment = parse_opencode_jsonc(b"{\"a\": 1} // eof").unwrap();
        assert_eq!(eof_comment["a"], 1);

        // Preserves line numbers in serde_json parse errors across comments.
        let err =
            parse_opencode_jsonc(b"{\n  /* line 2\n     line 3 */\n  \"a\": oops\n}").unwrap_err();
        assert!(err.contains("line 4"), "{err}");

        // Rejects unterminated block comments, invalid commas, broken JSON and
        // non-UTF-8 without panicking.
        for bad in [
            b"/* unterminated".as_slice(),
            b"{\"a\": 1} /*/".as_slice(),
            b"[1,,]".as_slice(),
            b"{\"a\": 1,,}".as_slice(),
            b"{,}".as_slice(),
            b"[,]".as_slice(),
            b"{\"a\":,}".as_slice(),
            b"{\"a\": /bad}".as_slice(),
            b"\"unterminated\\".as_slice(),
            b"".as_slice(),
            b"// only a comment\n".as_slice(),
            &[0xff, 0xfe],
            b"{\0}".as_slice(),
        ] {
            assert!(parse_opencode_jsonc(bad).is_err(), "{bad:?}");
        }
        let unterminated = parse_opencode_jsonc(b"{\n  /* oops").unwrap_err();
        assert!(
            unterminated.contains("unterminated block comment")
                && unterminated.contains("line 2 column 3"),
            "{unterminated}"
        );
    }

    #[test]
    fn a_jsonc_opencode_config_is_checked_normally_without_changing_write_refusal() {
        let dirs = fake_dirs("jsonc-checked-normally");
        let file = dirs.opencode_file();

        let unasked = br#"{
  // Added by the user
  "$schema": "https://opencode.ai/config.json",
  /* Block comment */
  "mcp": {
    "tiles": {
      "type": "local",
      "command": ["/opt/tiles", "mcp"],
      "enabled": true,
    },
  },
  "permission": {
    "tiles_chart": "allow",
    "tiles_theme": "allow",
  },
}
"#;
        crate::addons::write_file(&file, unasked).unwrap();
        let warnings = stale_installs(&dirs, OMNI_TOOLS, None);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with("OpenCode's config.json")
                && warnings[0].contains("refuses that file")
                && warnings[0].contains("by hand"),
            "{warnings:?}"
        );
        // Writing/installing still refuses JSONC and leaves the file untouched.
        assert!(super::refusal(Harness::OpenCode, &dirs).is_err());
        assert_eq!(
            reapply_approvals(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );
        assert_eq!(std::fs::read(&file).unwrap(), unasked);

        let all_ask = br#"{
  // Every Tiles tool asks
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "tiles": {
      "type": "local",
      "command": ["/opt/tiles", "mcp"],
      "enabled": true,
    },
  },
  "permission": {
    /* all the tools ask */
    "tiles_chart": "ask",
    "tiles_theme": "ask",
    "tiles_omni_topics": "ask",
    "tiles_omni_fields": "ask",
    "tiles_pane_open": "ask",
    "tiles_pane_state": "ask",
  },
}
"#;
        crate::addons::write_file(&file, all_ask).unwrap();
        assert_eq!(
            stale_installs(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );

        let no_tiles_server = br#"{
  // User's own JSONC config without Tiles
  "theme": "dark",
}
"#;
        crate::addons::write_file(&file, no_tiles_server).unwrap();
        assert_eq!(
            stale_installs(&dirs, OMNI_TOOLS, None),
            Vec::<String>::new()
        );

        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn an_unparseable_opencode_config_gets_a_warning_naming_the_file_and_error() {
        let dirs = fake_dirs("unparseable-opencode");
        let file = dirs.opencode_file();
        let path_str = file.display().to_string();

        for (raw, expected_err) in [
            (
                b"{\"mcp\": {\"tiles\": {}}, not valid json".as_slice(),
                "key must be a string",
            ),
            (
                b"{\"mcp\": {\"tiles\": {}} /* unterminated".as_slice(),
                "unterminated block comment",
            ),
            (
                b"{\"mcp\": {\"tiles\": {}}} \xff\xfe".as_slice(),
                "invalid UTF-8",
            ),
        ] {
            crate::addons::write_file(&file, raw).unwrap();
            let warnings = stale_installs(&dirs, OMNI_TOOLS, None);
            assert_eq!(warnings.len(), 1, "{raw:?}: {warnings:?}");
            assert!(
                warnings[0].starts_with("OpenCode's ")
                    && warnings[0].contains(&path_str)
                    && warnings[0].contains("could not be parsed")
                    && warnings[0].contains(expected_err),
                "{raw:?}: {warnings:?}"
            );
            assert!(super::refusal(Harness::OpenCode, &dirs).is_err());
            assert_eq!(
                reapply_approvals(&dirs, OMNI_TOOLS, None),
                Vec::<String>::new()
            );
            assert_eq!(std::fs::read(&file).unwrap(), raw);
        }

        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn an_unparseable_opencode_config_that_names_no_tiles_server_stays_silent() {
        let dirs = fake_dirs("unparseable-without-tiles");
        let file = dirs.opencode_file();

        for raw in [
            b"".as_slice(),
            b"{ not valid json",
            b"// only a comment\n",
            b"{\"theme\": \"dark\" /* unterminated",
            b"{\"mcp\": {\"db\": {\"port\": {env:PORT}}}}",
            b"{\"instructions\": [\"/work/tiles/notes.md\"], oops}",
            &[0xff, 0xfe],
        ] {
            crate::addons::write_file(&file, raw).unwrap();
            assert_eq!(
                stale_installs(&dirs, OMNI_TOOLS, None),
                Vec::<String>::new(),
                "{raw:?}"
            );
        }

        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn opencode_install_reads_jsonc_configs() {
        let dirs = fake_dirs("opencode-install-jsonc");
        let file = dirs.opencode_file();

        assert_eq!(dirs.opencode_install(), None);

        let commented = "\u{feff}{\n\
  // Added by the user\n\
  \"$schema\": \"https://opencode.ai/config.json\",\n\
  /* Block comment above mcp */\n\
  \"mcp\": {\n\
    \"tiles\": {\n\
      \"type\": \"local\",\n\
      \"command\": [\"/opt/tiles\", \"mcp\",],\n\
      \"enabled\": true,\n\
    },\n\
  },\n\
}\n";
        crate::addons::write_file(&file, commented.as_bytes()).unwrap();
        assert_eq!(
            dirs.opencode_install(),
            Some(super::OpencodeInstall::Installed(file.clone()))
        );

        let without_tiles = br#"{
  // Commented config without a tiles server
  "mcp": {
    "other": { "type": "local", },
  },
}
"#;
        crate::addons::write_file(&file, without_tiles).unwrap();
        assert_eq!(dirs.opencode_install(), None);

        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    /// The `OpenCode` config an install before ADR-116 wrote: the tools
    /// under their old `tiles_` names, so their keys read `tiles_tiles_`.
    const OLD_OPENCODE: &str = r#"{"mcp":{"tiles":{"type":"local","command":["/old/tiles","mcp"],"enabled":true}},"permission":{"tiles_tiles_chart":"allow","tiles_tiles_theme":"allow"}}"#;

    #[test]
    fn an_install_over_an_older_tiles_config_keys_the_tools_by_their_new_names() {
        let dirs = fake_dirs("older-opencode-keys");
        crate::addons::write_file(&dirs.opencode_file(), OLD_OPENCODE.as_bytes()).unwrap();
        assert_eq!(super::refusal(Harness::OpenCode, &dirs), Ok(()));
        install_without_omni(&dirs);
        assert_eq!(
            opencode_permission(&dirs),
            with_pane(serde_json::json!({ "tiles_chart": "allow", "tiles_theme": "allow" }))
        );
        let _ = std::fs::remove_dir_all(dirs.home.parent().unwrap());
    }

    #[test]
    fn asking_over_an_older_tiles_config_moves_each_value_to_the_new_name() {
        let older = br#"{"mcp":{"tiles":{}},"permission":{"tiles_tiles_chart":"deny","tiles_tiles_theme":"allow","tiles_tiles_omni_topics":"allow"}}"#;
        let asked = super::opencode_ask(older, OMNI_TOOLS).expect("the old keys move");
        let config: serde_json::Value = serde_json::from_slice(&asked).unwrap();
        assert_eq!(
            config["permission"],
            with_pane(serde_json::json!({
                "tiles_chart": "deny",
                "tiles_theme": "ask",
                "tiles_omni_topics": "allow",
                "tiles_omni_fields": "ask",
            }))
        );
    }

    // ADR-197: an OpenCode install made by a build without the pane lists
    // neither of its tools, and OpenCode runs a tool it does not list
    // without asking. It is not the file a build with the pane writes, so
    // the `tiles setup --auto` that `tiles update` runs writes it again,
    // asking before both; and where a source is set up its asks are added
    // in place.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    #[test]
    fn an_opencode_install_made_by_a_build_without_the_pane_is_made_to_ask_before_it() {
        let now = crate::addons::opencode_config(
            "/opt/tiles",
            &[],
            &tiles_mcp::source::Reach::default(),
            &[],
            Path::new("/home/u/.config/opencode/tiles-instructions.md"),
        );
        let mut before = now.clone();
        let permission = before["permission"].as_object_mut().unwrap();
        assert_eq!(tiles_mcp::PANE_TOOLS.len(), 2);
        for tool in tiles_mcp::PANE_TOOLS {
            let key = crate::addons::opencode_permission(tool);
            assert_eq!(permission.remove(&key), Some("ask".into()), "{key}");
        }
        let (now, before) = (now.to_string(), before.to_string());
        assert!(super::opencode_file_is_current(
            now.as_bytes(),
            now.as_bytes()
        ));
        assert!(!super::opencode_file_is_current(
            before.as_bytes(),
            now.as_bytes()
        ));
        let asked = super::opencode_ask(before.as_bytes(), &[]).unwrap();
        let asked: serde_json::Value = serde_json::from_slice(&asked).unwrap();
        for tool in tiles_mcp::PANE_TOOLS {
            let key = crate::addons::opencode_permission(tool);
            assert_eq!(asked["permission"][&key], "ask", "{key}");
        }
    }
}
