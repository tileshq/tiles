//! `tiles setup [--yes] [--dry-run] [--verbose]`: one command that sets Tiles
//! up on this Mac (ADR-035). It finds each harness Tiles supports on `PATH`,
//! the terminal, and the data logins it can see without reading or copying a
//! secret, lists what it would change, and asks once, no by default. Then it
//! prints one line per step (ADR-060), running the steps `tiles install` runs
//! for each harness not yet set up, and a data source it found but could not
//! finish names what finishes it. A harness whose install already matches
//! what `tiles install` would write is left as it is, so a second run changes
//! nothing. A Claude Code whose user-scope `tiles` server runs another `tiles`
//! has it removed and this one added, named before the question (ADR-039). A
//! server in a project's or a folder's config, one that sets a variable of the
//! user's, or one that lacks `mcp` and the draw variable, is reported with the
//! commands that replace it, and left as it is. An `OpenCode` launcher, told
//! by its `--help`, gets nothing installed, since `tiles run` gives each of
//! its sessions a private server with Tiles (ADR-127). Each other `tiles` on `PATH`
//! is named with its version, and an older one ahead of this one that the user
//! owns is offered to be moved aside after a question of its own, in a
//! terminal only ([`crate::copies`]). The same question covers the shell
//! wiring ([`crate::shell`], ADR-069): the files it writes and the startup
//! files it adds two lines to are listed under a `Shell` step, and a shell
//! already wired is left as it is. `--yes` answers for a script; `--dry-run`
//! prints the plan and changes nothing; `--verbose` adds the paths and each
//! change under its step. `tiles doctor` gets a hint from the same plan,
//! reading Claude Code's registration from `~/.claude.json` so it starts no
//! server.
//!
//! `tiles setup --scale <1|2|3|4|auto> [--dry-run]` saves the display scale
//! cards are drawn at where neither the terminal nor the Mac's displays
//! prove one, or forgets it, and sets up nothing else (ADR-179).
//!
//! `tiles setup --auto` sets up what `--yes` sets up, asks nothing, reads
//! nothing from standard input, and prints one line of what it set up in
//! place of the step list ([`run_auto`]); `scripts/install.sh`, `tiles
//! update` and the package's first run run it (ADR-185). With `--tools` it
//! sets up the coding tools alone and adds no line to a startup file, and
//! says nothing when nothing needed it: `tiles update` runs it when it has
//! nothing to install and [`unset`] finds a coding tool to set up. After
//! `tiles shell off`, until `tiles shell on`, `--auto` adds no harness line
//! to a startup file and writes no shell script of Tiles' (ADR-192); a
//! `tiles setup` typed by hand still offers the shell, and once it wires it
//! the shell is no longer off.

use std::cmp::Ordering;
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use tiles_intent::schema::FormEntry;
use tiles_mcp::source::{Found, Reach, Source};
use tiles_omni::{
    BaseUrl, ConfigError, ENV_API_KEY, ENV_CLI_TOKEN, ENV_CLI_URL, ENV_URL, Login,
    Source as OmniSource,
};
use tiles_term::sanitize;
use tiles_term::style::{Mark, Style};

use crate::addons::Spec;
use crate::copies::{Copies, Other, Place};
use crate::harness::Harness;
use crate::install::{self, Dirs, Step};
use crate::login;
use crate::opencode::Cli;
use crate::proved::title;

/// Usage of `tiles setup`.
pub const USAGE: &str = "tiles setup [--yes] [--dry-run] [--verbose]";
/// Usage of `tiles setup --scale`.
pub const SCALE_USAGE: &str = "tiles setup --scale <1|2|3|4|auto> [--dry-run]";
/// Usage of `tiles setup --auto`.
pub const AUTO_USAGE: &str = "tiles setup --auto [--tools]";

/// The longest `claude mcp get tiles` may take; it starts the server it
/// finds to check it.
const CLAUDE_PATIENCE: Duration = Duration::from_secs(20);

/// A parsed `tiles setup`.
#[allow(clippy::struct_excessive_bools)] // One flag each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Args {
    /// `--yes`: change without asking.
    pub yes: bool,
    /// `--dry-run`: print the plan and change nothing.
    pub dry_run: bool,
    /// `--verbose`: add the paths and each change under its step.
    pub verbose: bool,
    /// `--scale`: save the display scale, and set up nothing else.
    pub scale: Option<Scale>,
    /// `--auto`: set up without asking or reading standard input, and
    /// print one summary line.
    pub auto: bool,
    /// `--tools`, with `--auto`: set up the coding tools alone, adding no
    /// line to a startup file, and print nothing when nothing needed it.
    pub tools: bool,
}

/// What `tiles setup --scale` saves (ADR-179): the display scale cards are
/// drawn at where neither the terminal nor the Mac's displays prove one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    /// `auto`: forget a saved scale.
    Auto,
    /// 1 to 4 device pixels a CSS pixel.
    Whole(u8),
}

/// Parses the arguments after `tiles setup`.
///
/// # Errors
///
/// For an argument it does not take.
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--yes" => out.yes = true,
            "--dry-run" => out.dry_run = true,
            "--verbose" => out.verbose = true,
            "--auto" => out.auto = true,
            "--tools" => out.tools = true,
            "--scale" => {
                let v = it
                    .next()
                    .ok_or_else(|| format!("--scale needs a value; usage: {SCALE_USAGE}"))?;
                out.scale = Some(match v.as_str() {
                    "auto" => Scale::Auto,
                    n => n
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=4).contains(n))
                        .map(Scale::Whole)
                        .ok_or_else(|| {
                            format!(
                                "--scale \"{}\" is not 1, 2, 3, 4 or auto; usage: {SCALE_USAGE}",
                                sanitize::line(n, 40)
                            )
                        })?,
                });
            }
            other => return Err(crate::help::unexpected("setup", other)),
        }
    }
    if out.scale.is_some() && (out.yes || out.verbose) {
        return Err(format!(
            "--scale saves the scale and sets up nothing else; usage: {SCALE_USAGE}"
        ));
    }
    if out.auto && (out.yes || out.dry_run || out.verbose || out.scale.is_some()) {
        return Err(format!(
            "--auto sets up without asking and prints one line, so it takes no other option but --tools; usage: {AUTO_USAGE}"
        ));
    }
    if out.tools && !out.auto {
        return Err(format!("--tools goes with --auto; usage: {AUTO_USAGE}"));
    }
    Ok(out)
}

/// `tiles setup --scale`: saves `scale` in the settings file, or with
/// `dry_run` says what it would save, and sets up nothing else.
///
/// # Errors
///
/// When there is no home to keep the settings file under, or it cannot be
/// written.
pub fn save_scale(
    scale: Scale,
    dry_run: bool,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
    let saving = match scale {
        Scale::Auto => None,
        Scale::Whole(n) => Some(n),
    };
    if dry_run {
        let path = tiles_mcp::settings::path(env).ok_or_else(|| {
            format!(
                "no HOME to keep settings under; set {}",
                tiles_mcp::settings::ENV_CONFIG_DIR
            )
        })?;
        return Ok(match saving {
            Some(n) => format!("Would save scale {n} in {}; nothing changed.", shown(&path)),
            None => format!(
                "Would remove the saved scale from {}; nothing changed.",
                shown(&path)
            ),
        });
    }
    let path = tiles_mcp::settings::save_scale(env, saving).map_err(|e| e.to_person())?;
    Ok(match saving {
        Some(n) => format!(
            "Scale {n} saved in {}. Where neither the terminal nor the Mac's displays prove a \
             scale, cards are drawn at {n} device px a CSS px; tiles setup --scale auto forgets it.",
            shown(&path)
        ),
        None => format!(
            "The saved scale is gone from {}. Where nothing proves a scale, cards are drawn at 2 \
             device px a CSS px.",
            shown(&path)
        ),
    })
}

/// What setup does for one harness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Not on `PATH`.
    Missing,
    /// On `PATH` here, with Tiles set up as `tiles install` would set it up.
    Current(PathBuf),
    /// On `PATH` here, with the install steps that set Tiles up.
    Install(PathBuf, Vec<Step>),
    /// On `PATH` here, but an install would overwrite a setting of the
    /// user's; why, and what to do instead.
    Refused(PathBuf, String),
    /// On `PATH` here, with a `tiles` server `tiles install` would not
    /// add and setup leaves; what it runs instead, and what replaces it.
    Other(PathBuf, String),
    /// On `PATH` here, with a user-scope `tiles` server for another `tiles`;
    /// what it runs, and the steps that remove it and add this one.
    Replace(PathBuf, String, Vec<Step>),
    /// On `PATH` here, with nothing to install: its sessions get Tiles from
    /// `tiles run` alone, and why.
    ByRun(PathBuf, String),
    /// On `PATH` here, a launcher with an earlier Tiles install's `tiles`
    /// server in `config.json` that setup removes; what was found, and the
    /// steps that clean it up.
    Clean(PathBuf, String, Vec<Step>),
}

impl Plan {
    /// The steps this plan runs, when it changes the harness.
    fn steps(&self) -> Option<&[Step]> {
        match self {
            Plan::Install(_, steps) | Plan::Replace(_, _, steps) | Plan::Clean(_, _, steps) => {
                Some(steps)
            }
            _ => None,
        }
    }
}

/// What a harness's plan is read from.
pub struct Inputs<'a> {
    /// Where a program is on `PATH`.
    pub which: &'a dyn Fn(&str) -> Option<PathBuf>,
    /// Where the harnesses keep their config.
    pub dirs: &'a Dirs,
    /// The add-on spec an install of a harness writes.
    pub spec: &'a dyn Fn(Harness) -> Spec,
    /// The `tiles` server the Claude Code at this path has, `None` when it
    /// has none.
    pub claude_tiles: &'a dyn Fn(&Path) -> Option<Registered>,
    /// Which command line the `OpenCode` at this path is, by its `--help`;
    /// `None` when it does not answer.
    pub opencode: &'a dyn Fn(&Path) -> Option<Cli>,
}

/// A `tiles` MCP server registered in Claude Code: its command, its
/// arguments, and its environment as `KEY=value`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registered {
    /// The config Claude Code keeps it in, `user`, `project` or `local`;
    /// `None` when not said.
    pub scope: Option<String>,
    /// What it runs; `None` for a server that runs no command.
    pub command: Option<String>,
    /// Its arguments.
    pub args: Vec<String>,
    /// Its environment, one `KEY=value` each.
    pub env: Vec<String>,
}

impl Registered {
    /// The server in `answer`, `claude mcp get tiles`'s output.
    #[must_use]
    pub fn printed(answer: &str) -> Self {
        let mut out = Self::default();
        let mut env = false;
        for line in answer.lines() {
            match line.strip_prefix("    ") {
                Some(var) if env => out.env.push(var.to_string()),
                _ => {
                    env = line == "  Environment:";
                    if let Some(s) = line.strip_prefix("  Scope: ") {
                        out.scope = s.split_whitespace().next().map(str::to_ascii_lowercase);
                    }
                    if let Some(c) = line.strip_prefix("  Command: ") {
                        out.command = Some(c.to_string());
                    }
                    if let Some(a) = line.strip_prefix("  Args: ") {
                        out.args = a.split_whitespace().map(str::to_string).collect();
                    }
                }
            }
        }
        out
    }

    /// The user-scope server in `text`, Claude Code's `~/.claude.json`:
    /// `mcpServers.tiles`, `Ok(None)` when there is none, `Err` for a file
    /// of another shape.
    fn configured(text: &str) -> Result<Option<Self>, ()> {
        let config: serde_json::Value = serde_json::from_str(text).map_err(|_| ())?;
        let config = config.as_object().ok_or(())?;
        let Some(servers) = config.get("mcpServers") else {
            return Ok(None);
        };
        let Some(tiles) = servers.as_object().ok_or(())?.get("tiles") else {
            return Ok(None);
        };
        let tiles = tiles.as_object().ok_or(())?;
        let text = |v: &serde_json::Value| v.as_str().map(str::to_string).ok_or(());
        let command = tiles.get("command").map(text).transpose()?;
        let args = match tiles.get("args") {
            None => Vec::new(),
            Some(a) => a
                .as_array()
                .ok_or(())?
                .iter()
                .map(text)
                .collect::<Result<_, _>>()?,
        };
        let env = match tiles.get("env") {
            None => Vec::new(),
            Some(e) => e
                .as_object()
                .ok_or(())?
                .iter()
                .map(|(k, v)| text(v).map(|v| format!("{k}={v}")))
                .collect::<Result<_, _>>()?,
        };
        Ok(Some(Self {
            scope: Some("user".into()),
            command,
            args,
            env,
        }))
    }
}

/// The plan for `harness`.
#[must_use]
pub fn plan(harness: Harness, i: &Inputs<'_>) -> Plan {
    let Some(path) = (i.which)(harness.name()) else {
        return Plan::Missing;
    };
    if harness == Harness::OpenCode && (i.opencode)(&path) == Some(Cli::Launcher) {
        return launcher_plan(path, i.dirs);
    }
    let spec = (i.spec)(harness);
    let steps = install::steps(
        harness,
        &i.dirs.home,
        &i.dirs.config_home,
        &i.dirs.codex_home,
        &spec,
    );
    if harness == Harness::Claude
        && let Some(registered) = (i.claude_tiles)(&path)
    {
        return claude_plan(path, &registered, &spec, steps);
    }
    // While the login cannot be read, an install that also tells the model
    // about Omni, as one made with it read does, is left as it is.
    let told = (!spec.describe_omni).then(|| {
        let told = Spec {
            describe_omni: true,
            ..spec.clone()
        };
        install::steps(
            harness,
            &i.dirs.home,
            &i.dirs.config_home,
            &i.dirs.codex_home,
            &told,
        )
    });
    let is_current = |(n, step): (usize, &Step)| {
        let told = told.as_ref().and_then(|t| t.get(n));
        [Some(step), told]
            .into_iter()
            .flatten()
            .any(|s| current(s, &spec, i))
    };
    if steps.iter().enumerate().all(is_current) {
        return Plan::Current(path);
    }
    match install::refusal(harness, i.dirs) {
        Ok(()) => Plan::Install(path, steps),
        Err(why) => Plan::Refused(path, why),
    }
}

/// Why setup installs nothing for an `OpenCode` launcher (ADR-127).
pub(crate) const LAUNCHER: &str = "nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles";

/// The plan for an `OpenCode` launcher at `path` (ADR-127): its TUI attaches
/// to a background service that loaded its configuration when it started,
/// and `tiles run` gives each session a private server with the session's
/// tiles server, so setup writes no `config.json` for it. A provably
/// Tiles-owned `mcp.tiles` entry left by an earlier install is cleaned up
/// (backed up beside the file, or moved aside when it holds nothing else);
/// an unparseable file or non-Tiles entry is named with its `mv` and left.
fn launcher_plan(path: PathBuf, dirs: &Dirs) -> Plan {
    let file = match dirs.opencode_install() {
        None => return Plan::ByRun(path, LAUNCHER.into()),
        Some(install::OpencodeInstall::Installed(file)) => {
            if let Ok(bytes) = fs::read(&file)
                && let Some(cleanup) = install::plan_opencode_cleanup(&bytes)
            {
                let move_aside = matches!(cleanup, install::OpencodeCleanup::MoveAside);
                let what = format!(
                    "{} holds a tiles server from an earlier install",
                    file.display()
                );
                return Plan::Clean(
                    path,
                    what,
                    vec![Step::CleanOpencode {
                        path: file,
                        move_aside,
                    }],
                );
            }
            file
        }
        Some(install::OpencodeInstall::Unparseable { file, .. }) => file,
    };
    let aside = file.with_extension("json.aside");
    Plan::Other(
        path,
        format!(
            "a launcher with a background service, and {} holds a tiles server from an earlier install, which tiles setup no longer writes for a launcher; run: mv -n {} {}",
            file.display(),
            file.display(),
            aside.display()
        ),
    )
}

/// Whether `step` would change nothing: the file already holds those
/// bytes, or for `OpenCode`'s config the same settings, Codex already asks,
/// waits long enough and forwards the names, or Codex already has
/// the server.
fn current(step: &Step, spec: &Spec, i: &Inputs<'_>) -> bool {
    match step {
        Step::Write(path, bytes) if *path == i.dirs.opencode_file() => {
            fs::read(path).is_ok_and(|b| install::opencode_file_is_current(&b, bytes))
        }
        Step::Write(path, bytes) => fs::read(path).is_ok_and(|b| b == *bytes),
        Step::CodexPrompt(path) => fs::read_to_string(path)
            .is_ok_and(|c| install::codex_prompt(&c).is_ok_and(|edited| edited == c)),
        Step::CodexTimeout(path, secs) => fs::read_to_string(path)
            .is_ok_and(|c| install::codex_timeout(&c, *secs).is_ok_and(|edited| edited == c)),
        Step::CodexForward(path, forward) => {
            fs::read_to_string(path).is_ok_and(|c| install::codex_has_forward(&c, *forward))
        }
        Step::Run(program, _) if program == "codex" => codex_has_tiles(&i.dirs.codex_file(), spec),
        Step::Run(..) | Step::CleanOpencode { .. } => false,
    }
}

/// What `registered` runs when it is not what `claude mcp add` writes for
/// `spec`: this `tiles`, `mcp`, and the draw variable among its
/// environment. `None` when it is.
fn claude_other(registered: &Registered, spec: &Spec) -> Option<String> {
    let tiles = spec.tiles.display().to_string();
    let draw = format!("TILES_DRAW={}", spec.draw.name());
    match registered.command.as_deref() {
        None => Some("set up with a tiles server that runs no command".into()),
        Some(c) if c != tiles => Some(format!("set up with another tiles, {c}")),
        Some(_) if registered.args != ["mcp"] || !registered.env.contains(&draw) => Some(format!(
            "set up with this tiles, but not with mcp and {draw}"
        )),
        Some(_) => None,
    }
}

/// What replaces a Claude Code `tiles` server `tiles setup` leaves.
const CLAUDE_FIX: &str = "run claude mcp remove tiles --scope user, then tiles setup";

/// The step that removes Claude Code's user-scope `tiles` server.
fn claude_remove() -> Step {
    Step::Run(
        "claude".into(),
        ["mcp", "remove", "tiles", "--scope", "user"]
            .map(String::from)
            .to_vec(),
    )
}

/// The plan for the Claude Code at `path` with `registered` as its `tiles`
/// server, where `steps` add the one `spec` describes. A user-scope server
/// for another `tiles` is replaced, unless it holds a variable of the
/// user's that `claude mcp add` would not write back; a server in a
/// project's or a folder's config is never touched.
fn claude_plan(path: PathBuf, registered: &Registered, spec: &Spec, steps: Vec<Step>) -> Plan {
    let Some(other) = claude_other(registered, spec) else {
        return Plan::Current(path);
    };
    let tiles = spec.tiles.display().to_string();
    let another = registered.command.as_deref().is_some_and(|c| c != tiles);
    let theirs = registered.env.iter().any(|v| !v.starts_with("TILES_DRAW="));
    match registered.scope.as_deref() {
        Some("user") if another && !theirs => {
            Plan::Replace(path, other, [vec![claude_remove()], steps].concat())
        }
        Some("user") if another => Plan::Other(
            path,
            format!("{other}, with variables of yours; {CLAUDE_FIX}"),
        ),
        Some(s @ ("project" | "local")) => Plan::Other(
            path,
            format!(
                "{other}, in Claude Code's {s} config; Tiles leaves it: run claude mcp remove tiles --scope {s}, then tiles setup"
            ),
        ),
        _ => Plan::Other(path, format!("{other}; {CLAUDE_FIX}")),
    }
}

/// Carries out one harness's steps through `run`, as [`install::apply`]
/// does. When they start by removing Claude Code's old `tiles` server, a
/// failed removal stops before the add, so Claude Code keeps the server it
/// had, and the error says what to run by hand.
///
/// # Errors
///
/// The first step that failed.
pub fn apply(
    steps: &[Step],
    run: &install::RunCommand<'_>,
) -> Result<Option<install::CleanedOpencode>, String> {
    match steps.split_first() {
        Some((first, rest)) if *first == claude_remove() => {
            install::apply(std::slice::from_ref(first), run).map_err(|e| {
                format!("{e}; Claude Code keeps its old tiles server: {CLAUDE_FIX}")
            })?;
            install::apply(rest, run)
                .map_err(|e| format!("{e}; the old tiles server is removed: run tiles setup again"))
        }
        _ => install::apply(steps, run),
    }
}

/// [`apply`] for `harness`, then a second look at the login, `before` when the
/// steps were planned: a person may store one while setup waits for an answer.
/// Returns the login there is where that changed ([`login::look_again`]), and
/// the outcome of the steps, or the first step that failed, or why the install
/// could not be set to ask.
pub fn set_up(
    harness: Harness,
    steps: &[Step],
    run: &install::RunCommand<'_>,
    dirs: &Dirs,
    (before, now): (&login::Found, &dyn Fn() -> login::Found),
) -> (
    Option<login::Found>,
    Result<Option<install::CleanedOpencode>, String>,
) {
    let applied = apply(steps, run);
    if !steps.is_empty()
        && steps
            .iter()
            .all(|s| matches!(s, Step::CleanOpencode { .. }))
    {
        return (None, applied);
    }
    match login::look_again(before, now, dirs, harness, applied.is_ok()) {
        Some(changed) => {
            let ended = match applied {
                Ok(cleaned) => {
                    login::ended(Ok(()), changed.asked.map(drop), dirs, harness).map(|()| cleaned)
                }
                Err(e) => {
                    login::ended(Err(e), changed.asked.map(drop), dirs, harness).map(|()| None)
                }
            };
            (Some(changed.login), ended)
        }
        None => (None, applied),
    }
}

/// Whether Codex's config has the tiles server `codex mcp add` writes for
/// `spec`: this `tiles`, `mcp`, and the variables of `spec`.
fn codex_has_tiles(file: &Path, spec: &Spec) -> bool {
    let Some(config) = fs::read_to_string(file)
        .ok()
        .and_then(|c| c.parse::<toml::Table>().ok())
    else {
        return false;
    };
    let Some(tiles) = config.get("mcp_servers").and_then(|s| s.get("tiles")) else {
        return false;
    };
    let tiles_path = spec.tiles.display().to_string();
    tiles.get("command").and_then(toml::Value::as_str) == Some(tiles_path.as_str())
        && tiles
            .get("args")
            .and_then(toml::Value::as_array)
            .is_some_and(|a| a.len() == 1 && a[0].as_str() == Some("mcp"))
        && spec.env.iter().all(|(k, v)| {
            tiles
                .get("env")
                .and_then(|e| e.get(k))
                .and_then(toml::Value::as_str)
                == Some(v)
        })
}

/// The `tiles` MCP server of the Claude Code at `claude`, by its own
/// `claude mcp get tiles`, which owns its config; `None` when it has none.
#[must_use]
pub fn claude_tiles(claude: &Path) -> Option<Registered> {
    crate::opencode::ask_with(claude, &["mcp", "get", "tiles"], CLAUDE_PATIENCE)
        .map(|answer| Registered::printed(&answer))
}

/// Claude Code's own config file, where `claude mcp add --scope user` keeps
/// its servers: `.claude.json` in `config_dir`, the value of
/// `CLAUDE_CONFIG_DIR`, when that is set and not empty, else in `home`.
pub(crate) fn claude_json(home: &Path, config_dir: Option<String>) -> PathBuf {
    config_dir
        .filter(|d| !d.is_empty())
        .map_or_else(|| home.to_path_buf(), PathBuf::from)
        .join(".claude.json")
}

/// The user-scope `tiles` server in Claude Code's `.claude.json` (see
/// [`claude_json`]), read without starting anything: `Ok(None)` when it has
/// none, `Err` when the file is missing, unreadable or of another shape.
fn claude_configured_in(home: &Path, config_dir: Option<String>) -> Result<Option<Registered>, ()> {
    let text = fs::read_to_string(claude_json(home, config_dir)).map_err(|_| ())?;
    Registered::configured(&text)
}

/// Whether Claude Code started in `dir` has a `tiles` server outside its
/// user config, which `claude mcp get tiles` reports there and `tiles
/// setup` leaves: in `text`, its `.claude.json`, under
/// `projects[dir].mcpServers` (local scope), or in `dir`'s `.mcp.json`
/// (project scope).
fn claude_has_tiles_here(text: Option<&str>, dir: &Path) -> bool {
    let tiles = |config: &serde_json::Value| config.get("mcpServers")?.get("tiles").map(drop);
    let local = text
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|c| tiles(c.get("projects")?.get(dir.to_str()?)?));
    let project = fs::read_to_string(dir.join(".mcp.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|c| tiles(&c));
    local.is_some() || project.is_some()
}

/// [`claude_configured_in`] with this process's `CLAUDE_CONFIG_DIR`.
fn claude_configured(home: &Path) -> Result<Option<Registered>, ()> {
    claude_configured_in(home, crate::serve::env("CLAUDE_CONFIG_DIR"))
}

/// Whether Claude Code's `.claude.json` holds a user-scope `tiles` server, as
/// `tiles install claude` adds it: in `config_dir`, the value of
/// `CLAUDE_CONFIG_DIR`, when that is set, else under `home`.
pub(crate) fn claude_has_tiles(home: &Path, config_dir: Option<String>) -> bool {
    matches!(claude_configured_in(home, config_dir), Ok(Some(_)))
}

/// What setup says of an Omni it finds no login for: most users have none.
const NO_OMNI: &str = "not connected; optional, see tiles omni --help";

/// What setup reports of `login`, whose variables `env` reads. The API key is
/// never read: [`OmniConfig::find`](tiles_omni::OmniConfig::find) says only
/// whether one is there.
pub fn omni(env: &dyn Fn(&str) -> Option<String>, login: &login::Found) -> Found {
    let clean = |s: &str| sanitize::line(s, 200);
    let found = |said: String, next: Vec<String>| Found {
        line: format!("omni: {said}"),
        next,
    };
    let set_key = "tiles omni set-key <your Omni URL>";
    match login {
        Login::Absent => found(NO_OMNI.into(), Vec::new()),
        Login::Found((base, source)) => {
            let from = match source {
                OmniSource::Environment => {
                    "in the environment (TILES_OMNI_URL and TILES_OMNI_API_KEY)"
                }
                OmniSource::Keychain => "key in the Keychain",
                OmniSource::OmniCli => crate::serve::IN_CLI_ENV,
            };
            found(
                format!("set up for {}, {from}", clean(base.authority())),
                Vec::new(),
            )
        }
        Login::Unreadable(OmniSource::Environment, ConfigError::MixedSources(set)) => {
            half_set(env, set, (ENV_URL, ENV_API_KEY), true)
        }
        Login::Unreadable(OmniSource::OmniCli, ConfigError::MixedSources(set)) => {
            half_set(env, set, (ENV_CLI_URL, ENV_CLI_TOKEN), false)
        }
        Login::Unreadable(OmniSource::Environment, ConfigError::BadUrl(e)) => bad_url(ENV_URL, e),
        Login::Unreadable(OmniSource::OmniCli, ConfigError::BadUrl(e)) => bad_url(ENV_CLI_URL, e),
        Login::Unreadable(OmniSource::Keychain, ConfigError::BadUrl(e)) => {
            found(format!("the Keychain's Omni URL {e}"), vec![set_key.into()])
        }
        Login::Unreadable(_, ConfigError::NoKeyFor(host)) => found(
            format!(
                "the Keychain names {} but holds no API key for it",
                clean(host)
            ),
            vec![format!("tiles omni set-key https://{}", clean(host))],
        ),
        Login::Unreadable(
            _,
            ConfigError::Keychain {
                code: Some(code), ..
            },
        ) => found(
            format!("the Keychain refused to read Tiles' Omni login (status {code})"),
            vec!["unlock the login Keychain, or allow tiles in Keychain Access".into()],
        ),
        Login::Unreadable(_, ConfigError::Keychain { code: None, .. }) => found(
            "an item of Tiles' Omni login in the Keychain is not text".into(),
            vec![set_key.into()],
        ),
        Login::Unreadable(_, ConfigError::NoUrlForKey) => found(
            "the Keychain holds an Omni API key but no Omni URL".into(),
            vec![set_key.into()],
        ),
        Login::Unreadable(_, e) => found(clean(&login::why(e)), vec![set_key.into()]),
    }
}

/// What setup reports of a URL variable that is not an Omni URL.
fn bad_url(url_var: &str, problem: &str) -> Found {
    Found {
        line: format!("omni: {url_var} is set, but the Omni URL {problem}"),
        next: vec![format!("set {url_var} to your Omni URL")],
    }
}

/// What setup reports of a pair of variables with only `set` set.
fn half_set(
    env: &dyn Fn(&str) -> Option<String>,
    set: &str,
    (url_var, key_var): (&str, &str),
    above_keychain: bool,
) -> Found {
    if set != url_var {
        return Found {
            line: format!("omni: {key_var} is set without {url_var}"),
            next: vec![format!("set {url_var} to your Omni URL beside {key_var}")],
        };
    }
    let Some(url) = env(url_var) else {
        return bad_url(url_var, "is not text");
    };
    let base = match BaseUrl::parse(&url) {
        Ok(base) => base,
        Err(ConfigError::BadUrl(problem)) => return bad_url(url_var, problem),
        Err(_) => return bad_url(url_var, "is not a URL"),
    };
    let host = sanitize::line(base.authority(), 200);
    let set_key = format!("run tiles omni set-key https://{host}");
    let fallback = if above_keychain {
        format!("remove {url_var} and {set_key}")
    } else {
        set_key
    };
    Found {
        line: format!("omni: {url_var} names {host} but {key_var} is not set"),
        next: vec![format!("set {key_var} beside {url_var}, or {fallback}")],
    }
}

/// One line of the step list: how the step stands, its label, its state, and
/// what `--verbose` adds under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    mark: Mark,
    label: String,
    state: String,
    detail: Vec<String>,
}

impl Row {
    fn new(mark: Mark, label: &str, state: impl Into<String>) -> Self {
        Self {
            mark,
            label: label.to_string(),
            state: state.into(),
            detail: Vec::new(),
        }
    }

    fn with(mut self, detail: impl IntoIterator<Item = String>) -> Self {
        self.detail.extend(detail);
        self
    }
}

/// How the list prints: its style, whether details show, and the label width.
#[derive(Clone, Copy)]
struct Printer {
    style: Style,
    verbose: bool,
    width: usize,
}

impl Printer {
    fn print(self, row: &Row, out: &mut dyn Write) -> std::io::Result<()> {
        let line = self
            .style
            .step(row.mark, &row.label, self.width, &row.state);
        writeln!(out, "{line}")?;
        if self.verbose {
            for detail in &row.detail {
                writeln!(out, "{}", self.style.detail(detail))?;
            }
        }
        Ok(())
    }
}

/// The label of the running `tiles`'s own step, the longest fixed one.
const ON_PATH: &str = "Tiles on PATH";

/// The label of each other `tiles`.
const OTHER: &str = "Other tiles";

/// Everything setup prints and does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The terminal's step.
    pub terminal: Row,
    /// The step saying `tiles run` draws cards as text here, on the text route.
    pub pictures: Option<Row>,
    /// Each harness with its plan.
    pub plans: Vec<(Harness, Plan)>,
    /// One step per data source.
    pub data: Vec<Row>,
    /// The harnesses it would set up, each with its steps.
    pub installs: Vec<(Harness, Vec<Step>)>,
    /// Whether any harness Tiles supports is on `PATH`.
    pub on_path: bool,
    /// Whether a harness on `PATH` is left for the user: refused, or set
    /// up with another `tiles`.
    pub left: bool,
    /// The running `tiles` and the others on `PATH`, some of which setup
    /// offers to move aside.
    pub copies: Copies,
    /// The shell wiring, `None` when no zsh, bash or fish was found.
    pub shell: Option<crate::shell::Plan>,
    /// Whether `tiles shell off` turned the shell off (ADR-192), so
    /// [`Report::shell`] holds only the edits that put `tiles` on `PATH`
    /// ([`crate::shell::Plan::off`]).
    pub shell_off: bool,
    /// The file each harness's own command changes, by its program: Claude
    /// Code's `.claude.json` ([`claude_json`]) and Codex's `config.toml`;
    /// empty when not looked for.
    pub run_files: Vec<(&'static str, PathBuf)>,
}

impl Report {
    /// The shell edits still to make.
    fn shell_edits(&self) -> &[crate::shell::Edit] {
        self.shell.as_ref().map_or(&[], |p| p.edits.as_slice())
    }

    /// The question: each harness to set up, in [`SAID`] order, then each
    /// shell to add Tiles to.
    fn question(&self) -> String {
        let tools: Vec<&str> = in_said_order(self.installs.iter().map(|(h, _)| *h))
            .into_iter()
            .map(title)
            .collect();
        let shells: Vec<&str> = self
            .shell
            .iter()
            .filter(|p| !p.edits.is_empty())
            .flat_map(|p| p.to_wire().into_iter().map(crate::shell::Kind::name))
            .collect();
        match (tools.is_empty(), shells.is_empty()) {
            (false, false) => format!(
                "Set up Tiles for {}, and add it to {}?",
                listed(&tools),
                listed(&shells)
            ),
            (true, false) => format!("Add Tiles to {}?", listed(&shells)),
            _ => format!("Set up Tiles for {}?", listed(&tools)),
        }
    }

    /// Whether the question has anything to change: a harness or the shell.
    fn changes(&self) -> bool {
        !self.installs.is_empty() || !self.shell_edits().is_empty()
    }
}

/// The step for what a data source found: finished, left for the user with
/// what finishes it, or skipped.
fn data_row(found: &Found) -> Row {
    let (name, said) = found.line.split_once(": ").unwrap_or(("data", &found.line));
    let mut label = name.to_string();
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    let row = if !found.next.is_empty() {
        Row::new(
            Mark::Attention,
            &label,
            format!(
                "{said}; to finish: {}; then tiles setup again",
                found.next.join("; ")
            ),
        )
    } else if said.starts_with("set up for ") {
        Row::new(Mark::Done, &label, said)
    } else if said == NO_OMNI {
        return Row::new(Mark::Skipped, &label, said);
    } else {
        Row::new(Mark::Skipped, &label, format!("skipped: {said}"))
    };
    row.with([found.line.clone()])
}

/// Puts `row` in place of the step with its label, or first.
fn replace_row(rows: &mut Vec<Row>, row: Row) {
    match rows.iter_mut().find(|r| r.label == row.label) {
        Some(old) => *old = row,
        None => rows.insert(0, row),
    }
}

/// What to see first when a terminal would not start this `tiles`; `added`
/// says the shell wiring puts it on `PATH` in a new terminal tab.
fn blocked(copies: &Copies, stale_left: bool, added: bool) -> Option<&'static str> {
    if !copies.on_path && !added {
        Some(ON_PATH)
    } else if stale_left {
        Some(OTHER)
    } else {
        None
    }
}

/// The report from each harness's plan, the terminal's step, the other copies
/// of `tiles` on `PATH`, and what each data source found.
#[must_use]
pub fn report(
    plans: Vec<(Harness, Plan)>,
    terminal: Row,
    copies: &Copies,
    data: &[Found],
) -> Report {
    let installs = plans
        .iter()
        .filter_map(|(h, plan)| plan.steps().map(|steps| (*h, steps.to_vec())))
        .collect();
    let on_path = plans.iter().any(|(_, p)| *p != Plan::Missing);
    let left = plans
        .iter()
        .any(|(_, p)| matches!(p, Plan::Refused(..) | Plan::Other(..)));
    Report {
        terminal,
        pictures: None,
        data: data.iter().map(data_row).collect(),
        plans,
        installs,
        on_path,
        left,
        copies: copies.clone(),
        shell: None,
        shell_off: false,
        run_files: Vec::new(),
    }
}

/// Sets one harness up with its steps, and returns what there is to report of
/// Omni where that may have changed meanwhile, and how it ended.
pub type Apply<'a> = dyn Fn(
        Harness,
        &[Step],
    ) -> (
        Option<Found>,
        Result<Option<install::CleanedOpencode>, String>,
    ) + 'a;

/// `a`, `a and b`, `a, b and c`.
pub(crate) fn listed(names: &[&str]) -> String {
    joined(names, "and")
}

/// `a`, `a or b`, `a, b or c`.
fn either(names: &[&str]) -> String {
    joined(names, "or")
}

/// `names` as a list whose last two `word` joins.
fn joined(names: &[&str], word: &str) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}

/// The harnesses in the order the README and setup's text name them.
const SAID: [Harness; 4] = [
    Harness::Claude,
    Harness::Codex,
    Harness::OpenCode,
    Harness::Pi,
];

/// `harnesses` in [`SAID`] order.
pub(crate) fn in_said_order(harnesses: impl IntoIterator<Item = Harness>) -> Vec<Harness> {
    let mut out: Vec<Harness> = harnesses.into_iter().collect();
    out.sort_by_key(|h| SAID.iter().position(|s| s == h));
    out
}

/// Why a `[y/N]` question changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// A no: `n`, `no` or Enter alone, the question's default.
    No,
    /// A reply that is neither yes nor no.
    Other,
    /// Input ended before a reply.
    Unanswered,
}

impl Refusal {
    /// What a step's line says of it.
    fn why(self) -> &'static str {
        match self {
            Refusal::No => "you answered no",
            Refusal::Other => "you did not answer yes",
            Refusal::Unanswered => "no answer",
        }
    }
}

/// Where a harness with something to change stands.
#[derive(Clone, Copy)]
enum Change<'a> {
    /// A question is about to ask.
    Will,
    /// A dry run.
    Would,
    /// The question was not answered yes, for this reason.
    Declined(Refusal),
    /// It ran, with any `OpenCode` cleanup path it created.
    Done(Option<&'a install::CleanedOpencode>),
    /// It ran and failed, with this error.
    Failed(&'a str),
}

/// The step for `harness` with `plan`, where `change` says how far a harness
/// with something to change has got, naming the file `report` says a
/// harness's own command changes.
fn harness_row(report: &Report, harness: Harness, plan: &Plan, change: Change<'_>) -> Row {
    let label = title(harness);
    let shown = |p: &Path| p.display().to_string();
    let described = |step: &Step| {
        let file = match step {
            Step::Run(program, _) => report.run_files.iter().find(|(p, _)| p == program),
            _ => None,
        };
        match file {
            Some((_, file)) => format!("{}, which changes {}", step.describe(), shown(file)),
            None => step.describe(),
        }
    };
    match plan {
        Plan::Missing => Row::new(Mark::Skipped, label, "skipped: not on PATH"),
        Plan::Current(path) => Row::new(Mark::Done, label, "already set up").with([shown(path)]),
        Plan::Refused(path, why) => {
            Row::new(Mark::Attention, label, format!("left as it is: {why}")).with([shown(path)])
        }
        Plan::Other(path, other) => {
            Row::new(Mark::Attention, label, format!("left as it is: {other}")).with([shown(path)])
        }
        Plan::ByRun(path, why) => Row::new(Mark::Done, label, why.as_str()).with([shown(path)]),
        Plan::Install(path, steps) => changing(label, None, change)
            .with([shown(path)])
            .with(steps.iter().map(described)),
        Plan::Replace(path, other, steps) => changing(label, Some(other), change)
            .with([shown(path)])
            .with(steps.iter().map(described)),
        Plan::Clean(path, what, steps) => cleaning(label, what, steps, change)
            .with([shown(path)])
            .with(steps.iter().map(described)),
    }
}

/// The step for a harness whose old Tiles install setup removes.
fn cleaning(label: &str, what: &str, steps: &[Step], change: Change<'_>) -> Row {
    let clean = steps.iter().find_map(|s| match s {
        Step::CleanOpencode { path, move_aside } => Some((path.as_path(), *move_aside)),
        _ => None,
    });
    let move_aside = clean.is_some_and(|(_, m)| m);
    match change {
        Change::Will => {
            let action = if move_aside {
                "Tiles will move it aside"
            } else {
                "Tiles will remove it, keeping a copy beside it"
            };
            Row::new(Mark::Pending, label, format!("{what}; {action}"))
        }
        Change::Would => {
            let action = if move_aside {
                "Tiles would move it aside"
            } else {
                "Tiles would remove it, keeping a copy beside it"
            };
            Row::new(Mark::Pending, label, format!("{what}; {action}"))
        }
        Change::Declined(why) => Row::new(Mark::Attention, label, format!("{}; {what}", why.why())),
        Change::Done(cleaned) => {
            let file = clean.map(|(p, _)| p.display());
            let did = match (file, cleaned) {
                (Some(file), Some(install::CleanedOpencode::MovedAside(aside))) => format!(
                    "moved {file} aside, to {}, as it held only an old tiles server",
                    aside.display()
                ),
                (Some(file), Some(install::CleanedOpencode::RemovedWithBackup(backup))) => format!(
                    "removed the old tiles server from {file}, a copy is at {}",
                    backup.display()
                ),
                (Some(file), Some(install::CleanedOpencode::AlreadyClean)) => {
                    format!("nothing to remove: {file} no longer holds a tiles server")
                }
                _ => "removed old tiles server".to_string(),
            };
            Row::new(Mark::Done, label, format!("{did}; {LAUNCHER}"))
        }
        Change::Failed(e) => failed_row(label, e),
    }
}

/// The step for a harness whose change failed with `e`.
fn failed_row(label: &str, e: &str) -> Row {
    let again = if e.ends_with("tiles setup") || e.ends_with("tiles setup again") {
        ""
    } else {
        "; then tiles setup again"
    };
    Row::new(Mark::Failed, label, format!("failed: {e}{again}"))
}

/// The step for a harness with something to change; `replacing` says what its
/// old `tiles` server is, when it has one.
fn changing(label: &str, replacing: Option<&String>, change: Change<'_>) -> Row {
    match (change, replacing) {
        (Change::Will, None) => Row::new(Mark::Pending, label, "will configure"),
        (Change::Will, Some(other)) => Row::new(
            Mark::Pending,
            label,
            format!("{other}; Tiles will replace it"),
        ),
        (Change::Would, None) => Row::new(Mark::Pending, label, "would configure"),
        (Change::Would, Some(other)) => Row::new(
            Mark::Pending,
            label,
            format!("{other}; Tiles would replace it, or {CLAUDE_FIX}"),
        ),
        (Change::Declined(why), None) => {
            Row::new(Mark::Skipped, label, format!("skipped: {}", why.why()))
        }
        (Change::Declined(why), Some(other)) => Row::new(
            Mark::Attention,
            label,
            format!("{}; {other}: {CLAUDE_FIX}", why.why()),
        ),
        (Change::Done(_), None) => Row::new(Mark::Done, label, "configured"),
        (Change::Done(_), Some(other)) => {
            Row::new(Mark::Done, label, format!("configured; it was {other}"))
        }
        (Change::Failed(e), _) => failed_row(label, e),
    }
}

/// The label of the shell's step.
const SHELL: &str = "Shell";

/// What adding Tiles to the shell gives: each of `harnesses` typed in a new
/// terminal tab starts with Tiles. With none, what a coding tool installed
/// later needs: the script defines a function only for the harnesses found.
fn shell_gives(harnesses: &[Harness]) -> String {
    let names: Vec<&str> = in_said_order(harnesses.iter().copied())
        .into_iter()
        .map(Harness::name)
        .collect();
    match names.as_slice() {
        [] => "no coding tool Tiles supports is on PATH; one you install later starts with Tiles once you run tiles setup again"
            .to_string(),
        [one] => format!("{one}, typed in a new terminal tab, starts with Tiles"),
        _ => format!(
            "{}, typed in a new terminal tab, starts with Tiles",
            either(&names)
        ),
    }
}

/// The step for the shell wiring, where `change` says how far its edits
/// have got.
fn shell_row(plan: &crate::shell::Plan, change: Change<'_>) -> Row {
    use crate::shell::Kind;
    let shells = if plan.edits.is_empty() {
        plan.shells.clone()
    } else {
        plan.to_wire()
    };
    let names: Vec<&str> = shells.iter().map(|k| Kind::name(*k)).collect();
    let names = listed(&names);
    let typed = shell_gives(&plan.harnesses);
    let mut row = if plan.edits.is_empty() {
        Row::new(Mark::Done, SHELL, format!("already set up in {names}")).with(
            plan.files
                .iter()
                .map(|p| format!("read from {}", p.display())),
        )
    } else {
        let adds = plan.path.as_ref().map_or_else(String::new, |dir| {
            let reached: Vec<&str> = plan.reached.iter().map(|k| Kind::name(*k)).collect();
            let files = if plan.reaches_login {
                String::new()
            } else {
                format!(" in {}'s files", listed(&reached))
            };
            format!("; it also adds {} to PATH{files}", dir.display())
        });
        let row = match change {
            Change::Will => Row::new(
                Mark::Pending,
                SHELL,
                format!("will add Tiles to {names}: {typed}{adds}"),
            ),
            Change::Would => Row::new(
                Mark::Pending,
                SHELL,
                format!("would add Tiles to {names}: {typed}{adds}"),
            ),
            Change::Declined(why) => {
                Row::new(Mark::Skipped, SHELL, format!("skipped: {}", why.why()))
            }
            Change::Done(_) => Row::new(
                Mark::Done,
                SHELL,
                format!("added Tiles to {names}; open a new terminal tab to use it"),
            ),
            Change::Failed(e) => Row::new(
                Mark::Failed,
                SHELL,
                format!("failed: {e}; then tiles setup again"),
            ),
        };
        row.with(plan.edits.iter().map(crate::shell::Edit::describe))
    };
    for left in &plan.left {
        row.mark = Mark::Attention;
        row.state = format!(
            "{}; {} holds changed Tiles lines, left as they are",
            row.state,
            left.display()
        );
    }
    row
}

/// The folder the wiring puts on `PATH`, the one it would in a dry run,
/// and whether the hint still names a line to add.
type OnPath<'a> = (Option<&'a Path>, Option<&'a Path>, bool);

/// Makes the shell's edits when `go` and not `dry_run`. Returns why they
/// failed, if they did, and the folder a new terminal tab gets on `PATH`
/// from the wiring, which `PATH` here does not name: once its files are
/// written, and the one they would add in a dry run; and whether the hint
/// still names a line to add, which it does not once the file it names
/// gets the edits' `PATH` lines, or would in a dry run.
fn shell_edits(
    shell: Option<&crate::shell::Plan>,
    dry_run: bool,
    go: bool,
) -> (Option<String>, OnPath<'_>) {
    let Some(shell) = shell else {
        return (None, (None, None, true));
    };
    let written = shell.edits.is_empty() || (go && !dry_run);
    let failed = (go && !dry_run && !shell.edits.is_empty())
        .then(|| crate::shell::apply(&shell.edits).err())
        .flatten();
    let added = shell
        .path
        .as_deref()
        .filter(|_| written && failed.is_none() && shell.reaches_login);
    let would = shell
        .path
        .as_deref()
        .filter(|_| dry_run && shell.reaches_login && !shell.edits.is_empty());
    let hinted = !(shell.hint_written && ((written && failed.is_none()) || dry_run));
    (failed, (added, would, hinted))
}

/// Prints the shell's step, whose edits [`shell_edits`] made when `answer`
/// is a yes and not `dry_run`, `failed` saying why they failed. Returns
/// whether they succeeded.
fn shell_step(
    shell: &crate::shell::Plan,
    dry_run: bool,
    answer: Result<(), Refusal>,
    failed: Option<&str>,
    printer: Printer,
    out: &mut dyn Write,
) -> std::io::Result<bool> {
    let go = answer.is_ok();
    let change = match failed {
        Some(e) => Change::Failed(e),
        None if shell.edits.is_empty() || (go && !dry_run) => Change::Done(None),
        None if dry_run => Change::Would,
        None => Change::Declined(answer.err().unwrap_or(Refusal::No)),
    };
    printer.print(&shell_row(shell, change), out)?;
    Ok(failed.is_none())
}

/// The step for the running `tiles`: `already` when this machine has nothing
/// left to do, `added` the folder the shell wiring puts on `PATH`, `would`
/// the folder it would put there in a dry run, and `shell` the wiring,
/// whose hint, when `hinted`, says how to put the folder there by hand when
/// the wiring does not.
fn binary_row(
    copies: &Copies,
    already: bool,
    (added, would, hinted): OnPath<'_>,
    shell: Option<&crate::shell::Plan>,
) -> Row {
    let row = if copies.on_path {
        let state = if already {
            "already set up"
        } else {
            "installed"
        };
        Row::new(Mark::Done, ON_PATH, state)
    } else if let Some(dir) = added {
        Row::new(
            Mark::Done,
            ON_PATH,
            format!("added {} to PATH; open a new terminal tab", dir.display()),
        )
    } else if let Some(dir) = would {
        Row::new(
            Mark::Pending,
            ON_PATH,
            format!(
                "would add {} to PATH through the shell wiring; open a new terminal tab",
                dir.display()
            ),
        )
    } else if let Some((dir, hint)) =
        shell.and_then(|p| Some((p.path.as_deref()?, p.hint.as_deref().filter(|_| hinted)?)))
    {
        Row::new(
            Mark::Attention,
            ON_PATH,
            format!(
                "not on PATH: add {} to PATH, then open a new terminal tab; for example, run: {hint}",
                dir.display()
            ),
        )
    } else {
        let dir = copies.this.parent().unwrap_or(&copies.this).display();
        Row::new(
            Mark::Attention,
            ON_PATH,
            format!("not on PATH: add {dir} to PATH, then open a new terminal tab"),
        )
    };
    row.with([format!(
        "{}, version {}",
        copies.this.display(),
        copies.current
    )])
}

/// How a copy offered a move came out.
enum Moved {
    /// It stays where it is.
    Stays,
    /// It was moved here; the second is the same file still ahead, when
    /// `PATH` also names it elsewhere.
    To(PathBuf, Option<PathBuf>),
    /// The move failed with this error.
    Failed(String),
}

/// `<path>, version <v>`, for the copy `o`.
fn copy_named(o: &Other) -> String {
    let path = o.path.display();
    o.version.as_deref().map_or_else(
        || format!("{path}, which printed no version"),
        |v| format!("{path}, version {v}"),
    )
}

/// The step for another `tiles`; `first` says it is the one a terminal runs,
/// `left` holds the copies not moved, and `shadowed` says one of them stays
/// ahead of this one.
fn copy_row(o: &Other, first: bool, left: &Copies, shadowed: bool, moved: &Moved) -> Row {
    let path = o.path.display();
    let mv = o.mv();
    match moved {
        Moved::To(to, twin) => {
            let next = match twin {
                Some(twin) => format!("; {} is still ahead of this one on PATH", twin.display()),
                None if shadowed => String::new(),
                None => "; open a new terminal tab to run this one".to_string(),
            };
            let mark = if twin.is_some() {
                Mark::Attention
            } else {
                Mark::Done
            };
            return Row::new(
                mark,
                OTHER,
                format!("moved {path} aside, to {}{next}", to.display()),
            );
        }
        Moved::Failed(e) => {
            return Row::new(
                Mark::Failed,
                OTHER,
                format!(
                    "could not move {path}: {e}; run: {}; then open a new terminal tab",
                    mv.unwrap_or_default()
                ),
            );
        }
        Moved::Stays => {}
    }
    let what = copy_named(o);
    let ahead = match (first, o.against) {
        (true, _) => "comes first on PATH, so a terminal runs it",
        (false, Some(_)) => "also ahead of it on PATH",
        (false, None) => "is also ahead of this one on PATH",
    };
    let mut row = match (o.place, o.against) {
        (Place::Ahead, Some(Ordering::Greater)) => Row::new(
            Mark::Attention,
            OTHER,
            format!("{what}, is newer than this one and {ahead}"),
        ),
        (Place::Ahead, Some(Ordering::Equal)) => Row::new(
            Mark::Attention,
            OTHER,
            format!("{what}, is the same version as this one and {ahead}"),
        ),
        (Place::Ahead, Some(Ordering::Less)) => Row::new(
            Mark::Attention,
            OTHER,
            format!("{what}, is older than this one and {ahead}"),
        ),
        (Place::Ahead, None) => Row::new(Mark::Attention, OTHER, format!("{what}, {ahead}")),
        (Place::Behind, _) if o.hidden() => Row::new(
            Mark::Attention,
            OTHER,
            format!(
                "{what}, is newer than this one but later on PATH{}",
                left.way_to(o)
            ),
        ),
        (Place::Behind, _) => Row::new(
            Mark::Skipped,
            OTHER,
            if shadowed {
                format!("{what}, is later on PATH than this one")
            } else {
                format!("{what}, is later on PATH, so a terminal runs this one")
            },
        ),
        (Place::Only, against) => {
            let rank = against.map(|a| match a {
                Ordering::Greater => "newer than",
                Ordering::Equal => "the same version as",
                Ordering::Less => "older than",
            });
            let state = match (first, rank) {
                (true, Some(rank)) => format!(
                    "{what}, is {rank} this one and comes first on PATH, so a terminal runs it; this one is not on PATH"
                ),
                (true, None) => format!(
                    "{what}, comes first on PATH, so a terminal runs it; this one is not on PATH"
                ),
                (false, Some(rank)) => format!("{what}, is {rank} this one and also on PATH"),
                (false, None) => format!("{what}, is also on PATH"),
            };
            Row::new(Mark::Attention, OTHER, state)
        }
    };
    if let Some(mv) = mv.filter(|_| o.stale()) {
        row.state = format!("{}; run: {mv}; then open a new terminal tab", row.state);
    }
    row
}

/// Asks `question`, no by default; a reply with no terminal to echo it ends
/// its own line. Returns `Ok` for a yes, or why the reply is not one.
fn ask(
    question: &str,
    tty: bool,
    out: &mut dyn Write,
    answer: &mut dyn FnMut() -> Option<String>,
) -> std::io::Result<Result<(), Refusal>> {
    write!(out, "{question} [y/N] ")?;
    out.flush()?;
    let reply = answer();
    if reply.is_none() || !tty {
        writeln!(out)?;
    }
    let Some(reply) = reply else {
        return Ok(Err(Refusal::Unanswered));
    };
    Ok(match reply.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        "" | "n" | "no" => Err(Refusal::No),
        _ => Err(Refusal::Other),
    })
}

/// The widest label in the list.
fn label_width(report: &Report) -> usize {
    [ON_PATH, OTHER, report.terminal.label.as_str()]
        .into_iter()
        .chain(report.pictures.iter().map(|r| r.label.as_str()))
        .chain(report.plans.iter().map(|(h, _)| title(*h)))
        .chain(report.data.iter().map(|r| r.label.as_str()))
        .chain(report.shell.iter().map(|_| SHELL))
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0)
}

/// Prints a step per other copy, moving aside those in `to_move`. Returns whether
/// every move succeeded and whether a stale copy stays ahead of this one.
fn copy_rows(
    copies: &Copies,
    to_move: &[PathBuf],
    printer: Printer,
    out: &mut dyn Write,
) -> std::io::Result<(bool, bool)> {
    let outcomes: Vec<Moved> = copies
        .others
        .iter()
        .map(|o| {
            if !to_move.contains(&o.path) {
                return Moved::Stays;
            }
            match o.move_aside() {
                Ok(to) => Moved::To(to, o.left().map(Path::to_path_buf)),
                Err(e) => Moved::Failed(e),
            }
        })
        .collect();
    let ok = !outcomes.iter().any(|m| matches!(m, Moved::Failed(_)));
    // The words about what a terminal runs are true once the moves are done.
    let done = copies.others.iter().zip(&outcomes);
    let left = Copies {
        others: done
            .clone()
            .filter(|(_, m)| !matches!(m, Moved::To(_, None)))
            .map(|(o, _)| o.clone())
            .collect(),
        ..copies.clone()
    };
    let stale_left = left.others.iter().any(Other::stale);
    let shadowed = left.others.iter().any(|o| o.place == Place::Ahead);
    let mut lines = left.found().into_iter();
    let mut first = true;
    for (o, outcome) in done {
        let detail = match outcome {
            Moved::To(_, None) => None,
            Moved::To(..) => lines.next().and(None),
            _ => lines.next(),
        };
        let leads = first
            && matches!(o.place, Place::Ahead | Place::Only)
            && !matches!(outcome, Moved::To(_, None));
        first &= !leads;
        printer.print(
            &copy_row(o, leads, &left, shadowed, outcome).with(detail),
            out,
        )?;
    }
    Ok((ok, stale_left))
}

/// Prints the header, lists what would change and asks unless `args` answers,
/// then prints one step per line, moving copies aside first and installing through
/// `apply` as it reaches each, and one closing line. With `tty` saying a person
/// can answer, it asks once per copy of `tiles` it offers to move aside, listed
/// with the installs; without one, with `--yes` or `--dry-run`, that copy's
/// step names the `mv` command. `answer` reads the user's reply; `None` is no
/// reply. `style` says whether the steps carry marks. Returns whether every
/// install and move it ran succeeded.
pub fn run(
    args: Args,
    report: &Report,
    tty: bool,
    style: Style,
    out: &mut dyn Write,
    answer: &mut dyn FnMut() -> Option<String>,
    apply: &Apply<'_>,
) -> std::io::Result<bool> {
    let printer = Printer {
        style,
        verbose: args.verbose,
        width: label_width(report),
    };
    writeln!(out, "Tiles {} setup", tiles_intent::TILES_VERSION)?;
    let moves = report.copies.moves();
    let asked: &[&Other] = if tty && !args.yes && !args.dry_run {
        &moves
    } else {
        &[]
    };
    let question = !args.yes && !args.dry_run && report.changes();
    let asking = question || !asked.is_empty();
    if asking {
        for (h, plan) in &report.plans {
            if plan.steps().is_some() {
                printer.print(&harness_row(report, *h, plan, Change::Will), out)?;
            }
        }
        if let Some(shell) = report.shell.as_ref().filter(|p| !p.edits.is_empty()) {
            printer.print(&shell_row(shell, Change::Will), out)?;
        }
        for m in asked {
            printer.print(&Row::new(Mark::Pending, OTHER, moving(m)), out)?;
        }
        if !args.verbose {
            writeln!(out, "tiles setup --dry-run --verbose lists each change.")?;
        }
    }
    let reply = if question {
        ask(&report.question(), tty, out, answer)?
    } else {
        args.yes.then_some(()).ok_or(Refusal::No)
    };
    let go = reply.is_ok();
    let declined = Change::Declined(reply.err().unwrap_or(Refusal::No));
    let mut to_move = Vec::new();
    for m in asked {
        let clean = |p: &Path| sanitize::line(&p.display().to_string(), crate::copies::LONGEST);
        let question = format!(
            "Move {} aside, to {}?",
            clean(&m.path),
            clean(m.aside.as_deref().unwrap_or(&m.path))
        );
        if ask(&question, tty, out, answer)?.is_ok() {
            to_move.push(m.path.clone());
        }
    }
    if asking {
        writeln!(out)?;
    }

    let (failed, path) = shell_edits(report.shell.as_ref(), args.dry_run, go);
    let added = path.0;
    let already = !report.changes()
        && moves.is_empty()
        && report
            .plans
            .iter()
            .any(|(_, p)| matches!(p, Plan::Current(_) | Plan::ByRun(..)));
    printer.print(
        &binary_row(&report.copies, already, path, report.shell.as_ref()),
        out,
    )?;
    let (mut ok, stale_left) = copy_rows(&report.copies, &to_move, printer, out)?;
    printer.print(&report.terminal, out)?;
    if let Some(row) = &report.pictures {
        printer.print(row, out)?;
    }
    let mut data = report.data.clone();
    for (h, plan) in &report.plans {
        let row = match plan.steps() {
            Some(steps) if go && !args.dry_run => {
                let (found, ended) = apply(*h, steps);
                if let Some(found) = found {
                    replace_row(&mut data, data_row(&found));
                }
                match ended {
                    Ok(cleaned) => harness_row(report, *h, plan, Change::Done(cleaned.as_ref())),
                    Err(e) => {
                        ok = false;
                        harness_row(report, *h, plan, Change::Failed(&e))
                    }
                }
            }
            _ if args.dry_run => harness_row(report, *h, plan, Change::Would),
            _ => harness_row(report, *h, plan, declined),
        };
        printer.print(&row, out)?;
    }
    if let Some(shell) = &report.shell {
        ok &= shell_step(shell, args.dry_run, reply, failed.as_deref(), printer, out)?;
    }
    for row in &data {
        printer.print(row, out)?;
    }
    let blocked = blocked(&report.copies, stale_left, added.is_some());
    let last = closing(args, report, go, ok, !asked.is_empty(), blocked, added);
    writeln!(out, "{last}")?;
    Ok(ok)
}

/// The closing line: that Tiles is installed, or why not yet. `go` says the
/// harnesses were to change, `ok` that nothing failed, `move_asked` that a
/// move was asked about, `blocked` names the step to see first, while `tiles`
/// in a terminal would not start this one, and `added` names the folder the
/// shell wiring puts on `PATH`, so `tiles` runs by name only in a new terminal
/// tab.
fn closing(
    args: Args,
    report: &Report,
    go: bool,
    ok: bool,
    move_asked: bool,
    blocked: Option<&str>,
    added: Option<&Path>,
) -> String {
    let tab_first = added.is_some() && !report.copies.on_path;
    let first = blocked.map_or_else(String::new, |row| format!("see the {row} line, then "));
    if !ok {
        "Some steps failed; each failed line says what to run.".into()
    } else if args.dry_run {
        "Dry run: nothing changed.".into()
    } else if !report.on_path {
        // Before a declined question's line: with no coding tool on PATH,
        // neither tiles setup again nor tiles install <tool> sets one up.
        let tab = if tab_first {
            " in a new terminal tab"
        } else {
            ""
        };
        format!(
            "No coding tool Tiles supports is on PATH; {first}install Claude Code, Codex, OpenCode or Pi, then run tiles setup again{tab}."
        )
    } else if report.changes() && !go {
        let what = if move_asked {
            "No coding tool"
        } else {
            "Nothing"
        };
        let run = blocked.map_or_else(
            || "Run".to_string(),
            |row| format!("See the {row} line, then run"),
        );
        format!(
            "{what} changed. {run} tiles setup again to set Tiles up, or tiles install <tool> for one coding tool."
        )
    } else if report.left && !report.changes() {
        let what = if move_asked {
            "Tiles changes no coding tool"
        } else {
            "Nothing for Tiles to change"
        };
        format!("{what}; see the lines above.")
    } else if blocked.is_none() {
        "Tiles is installed.".into()
    } else {
        let set_up = in_said_order(
            report
                .plans
                .iter()
                .filter(|(_, p)| {
                    matches!(
                        p,
                        Plan::Current(_)
                            | Plan::ByRun(..)
                            | Plan::Install(..)
                            | Plan::Replace(..)
                            | Plan::Clean(..)
                    )
                })
                .map(|(h, _)| *h),
        );
        let next = format!("Not yet: {first}");
        // The harnesses the shell starts through tiles run once its edits
        // have run (ADR-069): those with a function in the script.
        let shell = report
            .shell
            .as_ref()
            .filter(|p| !p.files.is_empty() && (p.edits.is_empty() || go));
        let typed: Vec<&str> = set_up
            .iter()
            .filter(|h| shell.is_some_and(|p| p.harnesses.contains(h)))
            .map(|h| h.name())
            .collect();
        let runs: Vec<String> = set_up
            .iter()
            .map(|h| format!("tiles run {}", h.name()))
            .collect();
        let runs: Vec<&str> = runs.iter().map(String::as_str).collect();
        // `tiles` runs by name only in a new tab when the shell wiring is
        // what puts its folder on PATH.
        let tab = if tab_first {
            "open a new terminal tab, "
        } else {
            ""
        };
        let check = "If no card shows, run tiles check.";
        if !typed.is_empty() {
            format!(
                "{next}open a new terminal tab, type {}, and ask for a chart. {check}",
                either(&typed)
            )
        } else if !runs.is_empty() {
            format!(
                "{next}{tab}start a session with {}, and ask for a chart. {check}",
                either(&runs)
            )
        } else if tab_first {
            format!("{next}open a new terminal tab and run tiles check.")
        } else {
            format!("{next}run tiles check.")
        }
    }
}

/// What `tiles setup --auto` did, for its one line ([`auto_line`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Done {
    /// The harnesses it set up, in [`SAID`] order.
    pub set: Vec<Harness>,
    /// The harnesses whose `tiles` server it pointed at this `tiles`.
    pub pointed: Vec<Harness>,
    /// The harnesses it cleaned an earlier install out of.
    pub cleaned: Vec<Harness>,
    /// The shells it added Tiles to.
    pub shells: Vec<crate::shell::Kind>,
    /// The harnesses that were set up already.
    pub already: Vec<Harness>,
    /// The shells that were set up already.
    pub already_shells: Vec<crate::shell::Kind>,
    /// Whether a harness Tiles supports is on `PATH`.
    pub on_path: bool,
    /// Whether a step failed.
    pub failed: bool,
    /// Whether `tiles shell off` turned the shell off, so it added no shell.
    pub shell_off: bool,
}

/// The one line `tiles setup --auto` prints: what it set up, and in which
/// shells, what it pointed at `tiles` and what it cleaned, each part after
/// a semicolon; that no harness is on `PATH`, and what to install; that a
/// step failed; or that nothing needed it, naming what is set up. After
/// `tiles shell off`, it then says the shell stays off.
#[must_use]
pub fn auto_line(done: &Done, tiles: &Path) -> String {
    let line = auto_said(done, tiles);
    if done.shell_off {
        format!("{line} The shell stays off, as tiles shell off left it; tiles shell on wires it.")
    } else {
        line
    }
}

/// [`auto_line`] before what it says of a shell turned off.
fn auto_said(done: &Done, tiles: &Path) -> String {
    use crate::shell::Kind;
    let names = |hs: &[Harness]| -> String {
        let names: Vec<&str> = in_said_order(hs.iter().copied())
            .into_iter()
            .map(title)
            .collect();
        listed(&names)
    };
    let shells = |ks: &[Kind]| -> String {
        let names: Vec<&str> = ks.iter().map(|k| k.name()).collect();
        listed(&names)
    };
    let mut did = Vec::new();
    match (done.set.is_empty(), done.shells.is_empty()) {
        (false, false) => did.push(format!(
            "set up Tiles for {}, and in {}",
            names(&done.set),
            shells(&done.shells)
        )),
        (false, true) => did.push(format!("set up Tiles for {}", names(&done.set))),
        (true, false) => did.push(format!("added Tiles to {}", shells(&done.shells))),
        (true, true) => {}
    }
    if !done.pointed.is_empty() {
        did.push(format!(
            "pointed {} at {}",
            names(&done.pointed),
            sanitize::line(&tiles.display().to_string(), 300)
        ));
    }
    if !done.cleaned.is_empty() {
        did.push(format!(
            "removed an earlier Tiles server from {}",
            names(&done.cleaned)
        ));
    }
    let tab = !done.shells.is_empty();
    if done.failed {
        did.push("some steps failed; each failed line says what to run".into());
    } else if !done.on_path {
        did.push(
            "no coding tool Tiles supports is on PATH; install Claude Code, Codex, OpenCode or Pi, then run tiles setup again"
                .into(),
        );
    } else if did.is_empty() {
        let tools = names(&done.already);
        let shells = shells(&done.already_shells);
        return match (tools.is_empty(), shells.is_empty()) {
            (true, true) => "Nothing to set up.".into(),
            (false, true) => format!("Nothing to set up: Tiles is already set up for {tools}."),
            (true, false) => format!("Nothing to set up: Tiles is already set up in {shells}."),
            (false, false) => {
                format!("Nothing to set up: Tiles is already set up for {tools}, and in {shells}.")
            }
        };
    } else if tab {
        did.push("open a new terminal tab to use it".into());
    }
    let line = did.join("; ");
    let mut chars = line.chars();
    chars.next().map_or_else(String::new, |c| {
        format!("{}{}.", c.to_uppercase(), chars.as_str())
    })
}

/// `tiles setup --auto` (ADR-185): sets up every harness and shell `--yes`
/// would, with no question and nothing read from standard input, and prints
/// [`auto_line`] in place of the step list. Before it, lines only where the
/// person has something to do: a step that failed, a harness or startup
/// file left as it is, another `tiles` ahead of this one on `PATH`, or this
/// `tiles` not on `PATH` with no shell wiring to put it there. Moves no copy
/// aside. With `tools`, `--tools`, the harnesses alone: no startup file is
/// changed or named, Tiles' own shell scripts are rewritten only where they
/// already are, so a new terminal starts a harness set up now through Tiles
/// wherever a startup file still reads them, and nothing is printed when
/// nothing needed it. After `tiles shell off` ([`Report::shell_off`]) the
/// shell's plan holds only the edits that put `tiles` on `PATH`: they are
/// made, the `Tiles on PATH` step says so, and no shell is named as set up.
/// Returns whether every step succeeded.
pub fn run_auto(
    report: &Report,
    style: Style,
    out: &mut dyn Write,
    apply: &Apply<'_>,
    tools: bool,
) -> std::io::Result<bool> {
    let printer = Printer {
        style,
        verbose: false,
        width: label_width(report),
    };
    let shell = report.shell.as_ref().filter(|_| !tools);
    let off = report.shell_off && !tools;
    let (failed, (added, _, hinted)) = shell_edits(shell, false, true);
    let mut done = Done {
        on_path: report.on_path,
        shell_off: off,
        ..Done::default()
    };
    if !report.copies.on_path && (added.is_none() || off) {
        printer.print(
            &binary_row(
                &report.copies,
                false,
                (added.filter(|_| off), None, hinted),
                report.shell.as_ref(),
            ),
            out,
        )?;
    }
    if report.copies.others.iter().any(|o| o.place == Place::Ahead) {
        copy_rows(&report.copies, &[], printer, out)?;
    }
    for (h, plan) in &report.plans {
        match plan {
            Plan::Install(_, steps) | Plan::Replace(_, _, steps) | Plan::Clean(_, _, steps) => {
                match apply(*h, steps).1 {
                    Ok(_) => match plan {
                        Plan::Install(..) => done.set.push(*h),
                        Plan::Replace(..) => done.pointed.push(*h),
                        _ => done.cleaned.push(*h),
                    },
                    Err(e) => {
                        done.failed = true;
                        printer.print(&harness_row(report, *h, plan, Change::Failed(&e)), out)?;
                    }
                }
            }
            Plan::Refused(..) | Plan::Other(..) => {
                printer.print(&harness_row(report, *h, plan, Change::Done(None)), out)?;
            }
            Plan::Current(_) | Plan::ByRun(..) => done.already.push(*h),
            Plan::Missing => {}
        }
    }
    if let Some(plan) = report.shell.as_ref().filter(|_| tools) {
        // Only Tiles' own scripts that are there already.
        let rewrites: Vec<crate::shell::Edit> = plan
            .edits
            .iter()
            .filter(|e| matches!(e, crate::shell::Edit::Write(p, _) if p.is_file()))
            .cloned()
            .collect();
        if let Err(e) = crate::shell::apply(&rewrites) {
            done.failed = true;
            printer.print(&shell_row(plan, Change::Failed(&e)), out)?;
        }
    }
    if let Some(shell) = shell {
        if let Some(e) = &failed {
            done.failed = true;
            printer.print(&shell_row(shell, Change::Failed(e)), out)?;
        } else if off {
            // Nothing of the harnesses' wiring to say.
        } else if !shell.edits.is_empty() {
            done.shells = shell.to_wire();
        } else if !shell.files.is_empty() {
            done.already_shells.clone_from(&shell.shells);
        }
        if failed.is_none() && !shell.left.is_empty() {
            printer.print(&shell_row(shell, Change::Done(None)), out)?;
        }
    }
    let quiet = tools
        && !done.failed
        && done.set.is_empty()
        && done.pointed.is_empty()
        && done.cleaned.is_empty();
    if !quiet {
        writeln!(out, "{}", auto_line(&done, &report.copies.this))?;
    }
    Ok(!done.failed)
}

/// The state of a copy setup is about to ask to move aside.
fn moving(m: &Other) -> String {
    let name = m
        .aside
        .as_deref()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ahead = match m.against {
        Some(Ordering::Less) => "is older than this one and ahead of it on PATH",
        _ => "is ahead of this one on PATH",
    };
    format!(
        "{}, {ahead}; Tiles will move it aside, to {name} beside it",
        copy_named(m)
    )
}

/// The terminal's step: its name, and that setup changes nothing there.
pub(crate) fn terminal(env: &dyn Fn(&str) -> Option<String>) -> Row {
    let label = "Terminal";
    match tiles_term::detect::detect(env, None) {
        Ok(d) if d.terminal == tiles_term::detect::Terminal::Unknown => Row::new(
            Mark::Done,
            label,
            "nothing to set up; tiles check tests how cards draw here",
        ),
        Ok(d) => Row::new(
            Mark::Done,
            label,
            format!("{}: nothing to set up", d.terminal.name()),
        )
        .with(["tiles doctor shows how cards draw here".to_string()]),
        Err(e) => Row::new(Mark::Skipped, label, format!("skipped: {e}")),
    }
}

/// The cards line on the text route ([`crate::companion::text_route_line`]),
/// for a terminal named by its environment: setup asks the terminal nothing,
/// and one it cannot name may still answer `tiles run`'s picture queries.
fn cards(env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let d = tiles_term::detect::detect(env, None).ok()?;
    let named = d.terminal != tiles_term::detect::Terminal::Unknown
        || env(tiles_term::detect::ENV_ROUTE).is_some_and(|r| !r.is_empty());
    named
        .then(|| crate::companion::text_route_line(&d, env))
        .flatten()
}

/// Adds the step for the [`cards`] line, when there is one; the whole line
/// goes under it for `--verbose`.
fn add_cards(report: &mut Report, env: &dyn Fn(&str) -> Option<String>) {
    report.pictures = cards(env).map(|line| {
        Row::new(
            Mark::Attention,
            "Pictures",
            "no pictures here, so tiles run draws cards as text; tiles doctor says more",
        )
        .with([line])
    });
}

/// Each of `harnesses` with its plan on this machine, for installs that run
/// this `tiles` and reach the sources of `reach`, and Omni as `login` counts.
fn this_machine(
    dirs: &Dirs,
    (reach, login): (&Reach, &login::Found),
    forms: &[FormEntry],
    harnesses: &[Harness],
    claude_tiles: &dyn Fn(&Path) -> Option<Registered>,
    opencode: &dyn Fn(&Path) -> Option<Cli>,
) -> Vec<(Harness, Plan)> {
    let this = crate::this_tiles();
    let spec = |h: Harness| install::spec(h, this.clone(), reach.clone(), login, forms.to_vec());
    let inputs = Inputs {
        which: &crate::which,
        dirs,
        spec: &spec,
        claude_tiles,
        opencode,
    };
    harnesses.iter().map(|h| (*h, plan(*h, &inputs))).collect()
}

/// `tiles doctor`'s hint from the plans: the harnesses `tiles setup` would
/// set up, and a Claude Code set up with another `tiles`, which setup
/// replaces or leaves.
#[must_use]
pub fn hints(plans: &[(Harness, Plan)]) -> Vec<String> {
    let names: Vec<&str> = plans
        .iter()
        .filter(|(_, p)| matches!(p, Plan::Install(..)))
        .map(|(h, _)| title(*h))
        .collect();
    let mut out = Vec::new();
    if !names.is_empty() {
        out.push(format!(
            "  setup: Tiles is not set up, or is out of date, for {}; run tiles setup",
            listed(&names)
        ));
    }
    for (h, plan) in plans {
        match plan {
            Plan::Other(_, other) => out.push(format!(
                "  setup: {} is {}",
                title(*h),
                sanitize::line(other, 300)
            )),
            Plan::Replace(_, other, _) => out.push(format!(
                "  setup: {} is {}; run tiles setup to replace it",
                title(*h),
                sanitize::line(other, 300)
            )),
            Plan::Clean(_, what, _) => out.push(format!(
                "  setup: {}: {}; run tiles setup to remove it",
                title(*h),
                sanitize::line(what, 300)
            )),
            _ => {}
        }
    }
    out
}

/// [`hints`] on this machine, for `tiles doctor`. Claude Code's
/// registration comes from its `.claude.json` (in `CLAUDE_CONFIG_DIR` when
/// that is set), so no server starts; without
/// that file in the shape it expects, Claude Code is left out. `opencode`
/// is the command line `tiles doctor` already read from `opencode --help`.
pub(crate) fn doctor_hints(
    dirs: &Dirs,
    sources: &[&dyn Source],
    opencode: Option<Cli>,
) -> Vec<String> {
    let Ok(forms) = crate::engine_forms() else {
        return Vec::new();
    };
    let claude = claude_configured(&dirs.home);
    let harnesses: Vec<Harness> = Harness::ALL
        .into_iter()
        .filter(|h| *h != Harness::Claude || claude.is_ok())
        .collect();
    let registered = claude.ok().flatten();
    let reach = crate::serve::reach(sources, false);
    let plans = this_machine(
        dirs,
        (&reach, &login::here()),
        &forms,
        &harnesses,
        &|_| registered.clone(),
        &|_| opencode,
    );
    hints(&plans)
}

/// The harnesses on `PATH` that `tiles setup --auto --tools` would set up
/// here, in [`SAID`] order: each Tiles is not set up for, or is out of date
/// for (ADR-185). Told from their files alone, as `tiles doctor` tells
/// them, so no coding tool starts: Claude Code's registration comes from
/// its `.claude.json`, where none yet counts as not set up and a file of
/// another shape leaves Claude Code out, and an `OpenCode` is asked its
/// `--help` only when its files say it is not set up, since a launcher gets
/// nothing installed. A Claude Code set up with another `tiles` is not
/// counted, nor is one with a `tiles` server in its local config for this
/// folder or in this folder's `.mcp.json`, which setup leaves as it is
/// ([`claude_has_tiles_here`]). `tiles update` with nothing to install asks this before it
/// runs any setup, and runs none when it is empty.
#[must_use]
pub(crate) fn unset(dirs: &Dirs, sources: &[&dyn Source]) -> Vec<Harness> {
    let Ok(forms) = crate::engine_forms() else {
        return Vec::new();
    };
    let file = claude_json(&dirs.home, crate::serve::env("CLAUDE_CONFIG_DIR"));
    let text = fs::read_to_string(&file).ok();
    let claude = match &text {
        Some(t) => Registered::configured(t),
        None if file.exists() => Err(()),
        None => Ok(None),
    };
    let here =
        std::env::current_dir().is_ok_and(|dir| claude_has_tiles_here(text.as_deref(), &dir));
    let harnesses: Vec<Harness> = SAID
        .into_iter()
        .filter(|h| *h != Harness::Claude || (claude.is_ok() && !here))
        .collect();
    let registered = claude.ok().flatten();
    let reach = crate::serve::reach(sources, false);
    let plans = this_machine(
        dirs,
        (&reach, &login::here()),
        &forms,
        &harnesses,
        &|_| registered.clone(),
        &|_| None,
    );
    plans
        .into_iter()
        .filter_map(|(h, plan)| match plan {
            Plan::Install(path, _)
                if h != Harness::OpenCode
                    || crate::opencode::read_cli(&path) != Some(Cli::Launcher) =>
            {
                Some(h)
            }
            _ => None,
        })
        .collect()
}

/// The shell's plan on this machine, with whether it is the plan for a
/// shell turned off: after `tiles shell off` (`off`), until `tiles shell
/// on`, `--auto` wires no harness into the shell (ADR-192); setup typed by
/// hand still offers it.
fn shell_plan(
    places: &crate::shell::Places,
    off: bool,
    args: Args,
) -> (Option<crate::shell::Plan>, bool) {
    let plan = crate::shell::plan(
        places,
        &crate::serve::env,
        &crate::shell::this_tiles(),
        &crate::shell::found(),
    );
    if off && args.auto && !args.tools {
        (plan.map(crate::shell::Plan::off), true)
    } else {
        (plan, false)
    }
}

/// Forgets that the shell is off once setup typed by hand wired it, so the
/// next install or update keeps it wired.
fn forget_off(places: &crate::shell::Places) {
    if crate::shell::wired_tiles(places).is_some()
        && let Err(e) = tiles_mcp::settings::save_shell_off(&crate::serve::env, false)
    {
        eprintln!(
            "tiles: {}; installs and updates still leave the shell off until tiles shell on",
            sanitize::line(&e.to_person(), 400)
        );
    }
}

/// Runs `tiles setup` on this machine.
pub fn main(args: &[String], sources: &[&dyn Source]) -> std::process::ExitCode {
    use std::process::ExitCode;
    let args = match parse(args) {
        Ok(a) => a,
        Err(e) => return crate::help::Misuse::of("setup", e).exit(),
    };
    if let Some(scale) = args.scale {
        return match save_scale(scale, args.dry_run, &crate::serve::env) {
            Ok(said) => {
                println!("{said}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("tiles: {}", sanitize::line(&e, 400));
                ExitCode::FAILURE
            }
        };
    }
    let Some(dirs) = Dirs::from_env(&crate::serve::env) else {
        eprintln!("tiles: HOME is not set");
        return ExitCode::FAILURE;
    };
    let forms = match crate::engine_forms() {
        Ok(forms) => forms,
        Err(e) => {
            eprintln!("tiles: {}", sanitize::line(&e, 400));
            return ExitCode::FAILURE;
        }
    };
    // What the installs reach, decided as `tiles install` decides it, with no
    // Omni key read before the question.
    let login = login::here();
    let reach = crate::serve::reach(sources, false);
    let plans = this_machine(
        &dirs,
        (&reach, &login),
        &forms,
        &SAID,
        &claude_tiles,
        &crate::opencode::read_cli,
    );
    let copies = crate::copies::here();
    let mut data = vec![omni(&crate::serve::env, &login)];
    data.extend(sources.iter().filter_map(|s| s.found()));
    let mut report = report(plans, terminal(&crate::serve::env), &copies, &data);
    add_cards(&mut report, &crate::serve::env);
    report.run_files = vec![
        (
            "claude",
            claude_json(&dirs.home, crate::serve::env("CLAUDE_CONFIG_DIR")),
        ),
        ("codex", dirs.codex_file()),
    ];
    let places = crate::shell::Places::new(&dirs, &crate::serve::env);
    let off = tiles_mcp::settings::shell_off(&crate::serve::env);
    (report.shell, report.shell_off) = shell_plan(&places, off, args);
    let mut answer = || {
        let mut line = String::new();
        let read = std::io::stdin().lock().read_line(&mut line);
        match read {
            Ok(0) | Err(_) => None,
            Ok(_) => Some(line),
        }
    };
    // With --verbose a harness's own output shows; otherwise it would break
    // up the step list.
    let run_step: &install::RunCommand<'_> = if args.verbose {
        &install::run_program
    } else {
        &install::run_quiet
    };
    let apply = |h: Harness, steps: &[Step]| {
        let (now, ended) = set_up(h, steps, run_step, &dirs, (&login, &login::here));
        (now.map(|now| omni(&crate::serve::env, &now)), ended)
    };
    let stdout = std::io::stdout();
    let tty = std::io::stdin().is_terminal() && stdout.is_terminal();
    let style = Style::new(stdout.is_terminal(), std::env::var_os("NO_COLOR").is_some());
    let mut out = stdout.lock();
    let ran = if args.auto {
        run_auto(&report, style, &mut out, &apply, args.tools)
    } else {
        run(args, &report, tty, style, &mut out, &mut answer, &apply)
    };
    if off && !args.auto && !args.dry_run {
        forget_off(&places);
    }
    match ran {
        Ok(true) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod words_tests;
