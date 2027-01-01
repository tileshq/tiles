//! `tiles run [options] <harness> [harness arguments]`: the front door. It
//! asks the terminal what it is, picks the route, writes this session's
//! add-ons, and launches the harness with Tiles loaded through the harness's
//! own options. In a terminal the harness runs on the composed screen
//! (ADR-201); with no terminal its bytes pass through unchanged.
//!
//! `tiles run --from-shell <harness> [harness arguments]` is what the shell
//! wiring runs for a harness typed at a prompt ([`crate::shell`], ADR-069).
//! It starts the harness untouched, in place of `tiles`, for the uses
//! [`crate::shell::steps_aside`] names, and when anything fails or panics
//! before the harness starts, after one line saying why, so a broken Tiles
//! never keeps the harness from starting. It first brings a Tiles script
//! that runs this `tiles` up to this version's format
//! ([`crate::shell::refresh`]), saying nothing either way.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use serde::Deserialize;
use serde::de::IgnoredAny;
use tiles_mcp::source::{Reach, Source};
use tiles_omni::Login;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::route::{self, Choice};
use tiles_term::detect::{self, Replies};

use crate::addons::{self, Spec};
use crate::harness::{self, Harness, Setup};
use crate::install;
use crate::login;
use crate::serve;
use crate::wrap::{self, Session};

/// A parsed `tiles run`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    /// The harness.
    pub harness: Harness,
    /// Its own arguments, passed through.
    pub rest: Vec<String>,
    /// `--terminal <name>`.
    pub terminal: Option<String>,
    /// `--route <name>`.
    pub route: Option<String>,
    /// `--dry-run`: print the launch and stop.
    pub dry_run: bool,
    /// `--allow-omni` and `--allow-<source>`: the data sources whose tools
    /// and charts the harness may run without asking, by name (`omni`,
    /// `warehouse`).
    pub allow: Vec<String>,
}

/// Usage of `tiles run`.
pub const USAGE: &str = "tiles run [<options>] <claude|codex|opencode|pi> [<tool arguments>]";

/// Parses the arguments after `run`, where `sources` names the registered
/// sources `--allow-<name>` takes. Tiles options come before the harness;
/// everything after it belongs to the harness.
///
/// # Errors
///
/// A missing or unknown harness, an unknown option, an `--allow-` naming
/// no source, a `--terminal` or `--route` naming nothing Tiles knows, or an
/// option without its value.
pub fn parse(args: &[String], sources: &[&str]) -> Result<Args, String> {
    let mut out = Args {
        harness: Harness::Pi,
        rest: Vec::new(),
        terminal: None,
        route: None,
        dry_run: false,
        allow: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--dry-run" => out.dry_run = true,
            "--allow-omni" => out.allow.push("omni".into()),
            flag if flag.starts_with("--allow-") => {
                let name = &flag["--allow-".len()..];
                if !sources.contains(&name) {
                    let mut known = vec!["--allow-omni".to_string()];
                    known.extend(sources.iter().map(|s| format!("--allow-{s}")));
                    return Err(format!(
                        "{} names no data source; use {}",
                        tiles_term::sanitize::line(flag, 60),
                        known.join(" or ")
                    ));
                }
                out.allow.push(name.to_string());
            }
            // Refused here, by the flag, and not by detect, whose words name
            // the variable these are laid over ([`overridden`]).
            "--terminal" => {
                let name = it.next().ok_or("--terminal needs a name")?;
                if detect::Terminal::from_name(name).is_none() {
                    return Err(format!(
                        "--terminal \"{}\" is not a terminal Tiles knows; use one of: {}",
                        tiles_term::sanitize::line(name, 40),
                        detect::Terminal::ALL.map(detect::Terminal::name).join(", ")
                    ));
                }
                out.terminal = Some(name.clone());
            }
            "--route" => {
                let name = it.next().ok_or("--route needs a name")?;
                if detect::Route::from_name(name).is_none() {
                    return Err(format!(
                        "--route \"{}\" is not a route; use one of: {}",
                        tiles_term::sanitize::line(name, 40),
                        detect::Route::ALL.map(detect::Route::name).join(", ")
                    ));
                }
                out.route = Some(name.clone());
            }
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(crate::help::unexpected("run", flag));
            }
            name => {
                out.harness =
                    Harness::from_name(name).ok_or_else(|| crate::help::not_a_tool(name))?;
                out.rest = it.cloned().collect();
                return Ok(out);
            }
        }
    }
    Err(format!(
        "run needs a coding tool: {}",
        crate::help::TOOLS_LISTED
    ))
}

/// Where [`scale`] found a scale the Mac's displays share.
pub const FROM_DISPLAYS: &str = "the Mac's displays, all of one scale";
/// Where [`scale`] found the scale saved with `tiles setup --scale`.
pub const FROM_SAVED: &str = "the saved setting (tiles setup --scale)";

/// The display's scale, device pixels a CSS pixel, that cards are drawn
/// at, and where it came from: `TILES_SCALE` when set, else what the
/// terminal's answers and window prove ([`detect::scale`]), else the scale
/// every one of the Mac's displays has (`displays`,
/// [`crate::displays::scale`]), else the one saved with `tiles setup
/// --scale` (ADR-179). `None` leaves the MCP server's 2.
#[must_use]
pub fn scale(
    replies: Option<&Replies>,
    env: &dyn Fn(&str) -> Option<String>,
    terminal: detect::Terminal,
    window: Option<(u16, u16)>,
    displays: fn() -> crate::displays::Displays,
) -> Option<(f32, &'static str)> {
    if env("TILES_SCALE").is_some() {
        return Some((tiles_mcp::look_from_env(env).scale, "TILES_SCALE"));
    }
    detect::scale(terminal, replies, window)
        .map(|(s, source)| (s, source.name()))
        .or_else(|| displays().scale().map(|s| (s, FROM_DISPLAYS)))
        .or_else(|| tiles_mcp::settings::saved_scale(env).map(|s| (s, FROM_SAVED)))
}

/// The `scale:` line of `tiles doctor`: the scale and where it came from,
/// or, where nothing proves one, the 2 cards are drawn at, whether the
/// displays were asked, and how to say otherwise (ADR-179).
#[must_use]
pub fn scale_fact(
    found: Option<(f32, &str)>,
    displays: fn() -> crate::displays::Displays,
) -> String {
    match found {
        Some((s, from)) => format!("scale: {s} device px a CSS px, from {from}"),
        None => format!(
            "scale: 2 device px a CSS px, as the terminal proves none{}; {SCALE_HOW}",
            displays_none(displays)
        ),
    }
}

/// What `tiles doctor` and `tiles check` add to a `scale:` line with no
/// scale when the Mac's displays were asked and gave none (ADR-179).
#[must_use]
pub fn displays_none(displays: fn() -> crate::displays::Displays) -> &'static str {
    if displays() == crate::displays::Displays::NoScale {
        " and the displays gave none (mixed scales, or no answer)"
    } else {
        ""
    }
}

/// How to set the scale where nothing proves one (ADR-179).
pub const SCALE_HOW: &str = "on a 1x display, set it to 1 with tiles setup --scale 1";

/// Where [`cell`] found no cell, but a scale other than the server's 2 is
/// passed: the server's own default cell, 8 by 16 CSS px, at that scale.
pub const FROM_DEFAULT_CELL: &str = "no cell reported: the default 8x16 CSS px at the scale";

/// The cell size `tiles run` passes as `TILES_CELL_PX`, and where it came
/// from: the variable when set, else [`detect::cell_px`] over the terminal's
/// reply and window size at the session's [`scale`]. With neither, a scale
/// the terminal, the displays or the setting gave makes it the server's
/// default cell, 8 by 16 CSS px, at that scale (ADR-179): the server's own
/// 16 by 32 device px is that cell at 2.
#[must_use]
pub fn cell(
    replies: Option<&Replies>,
    env: &dyn Fn(&str) -> Option<String>,
    terminal: detect::Terminal,
    window: Option<(u16, u16)>,
    displays: fn() -> crate::displays::Displays,
) -> Option<(String, &'static str)> {
    if let Some(v) = env("TILES_CELL_PX") {
        return Some((v, "TILES_CELL_PX"));
    }
    let found = scale(replies, env, terminal, window, displays);
    let scale = found.map_or_else(|| tiles_mcp::look_from_env(env).scale, |(s, _)| s);
    detect::cell_px(terminal, replies.and_then(|r| r.cell_px), window, scale)
        .map(|((w, h), source)| (format!("{w}x{h}"), source.name()))
        .or_else(|| {
            found
                .filter(|(s, from)| *from != "TILES_SCALE" && (s - 2.0).abs() > f32::EPSILON)
                .map(|(s, _)| (format!("{}x{}", 8.0 * s, 16.0 * s), FROM_DEFAULT_CELL))
        })
}

/// The terminal's size, as `tiles run` reads it, and the displays it may
/// be on.
#[derive(Debug, Clone, Copy)]
pub struct Screen {
    /// Rows and columns.
    pub size: (u16, u16),
    /// One cell from the window size, when the terminal reports it.
    pub window: Option<(u16, u16)>,
    /// The scale every display shares, asked only when the terminal proves
    /// none ([`crate::displays::scale`]).
    pub displays: fn() -> crate::displays::Displays,
}

impl Screen {
    /// The terminal on stdout now.
    #[must_use]
    pub fn now() -> Self {
        Self {
            size: rustix::termios::tcgetwinsize(rustix::stdio::stdout())
                .map_or((24, 100), |w| (w.ws_row, w.ws_col)),
            window: wrap::winsize_cell_px(),
            displays: crate::displays::scale,
        }
    }

    /// The terminal `probe` asks, or stdout's when there is no probe.
    #[must_use]
    pub fn of(probe: Option<&wrap::Probe>) -> Self {
        let Some(probe) = probe else {
            return Self::now();
        };
        Self {
            size: probe.rows_cols().unwrap_or((24, 100)),
            window: probe.cell_px(),
            displays: crate::displays::scale,
        }
    }
}

/// `detected` with the route `tiles run` draws `harness` with before the
/// second round of questions, where `replies` is the first round's in a
/// terminal: the text route, and why, where the composed screen draws each
/// card of another route as text. With no terminal it is `detected`. The
/// [`route::route`] choice it is drawn by comes with it; with no terminal,
/// nothing was asked, so no time-out decides it.
#[must_use]
pub(crate) fn drawn(
    harness: Harness,
    mut detected: detect::Detected,
    replies: Option<&Replies>,
) -> (detect::Detected, Choice) {
    let unasked = || Facts {
        answered: true,
        ..Facts::default()
    };
    let facts = replies.map_or_else(unasked, Facts::from_replies);
    let choice = route::route(harness.name(), &detected, &facts);
    if let (Some(_), Choice::Text(why)) = (replies, choice)
        && detected.route != detect::Route::Text
    {
        detected.route = detect::Route::Text;
        detected.reason.push_str("; drawn as text: ");
        detected.reason.push_str(why);
    }
    (detected, choice)
}

/// The geometry and theme variables `tiles run` gives the MCP server.
#[must_use]
pub fn look_env(
    replies: Option<&Replies>,
    env: &dyn Fn(&str) -> Option<String>,
    cache: &std::path::Path,
    harness: Harness,
    detected: &detect::Detected,
    screen: Screen,
) -> Vec<(String, String)> {
    let (rows, cols) = screen.size;
    let cell = cell(
        replies,
        env,
        detected.terminal,
        screen.window,
        screen.displays,
    )
    .map(|(c, _)| c);
    // A theme the user set for this session passes through; otherwise the
    // server reads the saved theme on every card, so `/theme` applies to
    // the next one (ADR-021). The terminal's background no longer picks it.
    let theme = env("TILES_THEME");
    let mut out = vec![
        (
            "TILES_COLS".to_string(),
            wrap::conversation_cols(harness.side_panel(), cols)
                .max(20)
                .to_string(),
        ),
        ("TILES_CACHE_DIR".to_string(), cache.display().to_string()),
    ];
    out.extend(cell.map(|c| ("TILES_CELL_PX".to_string(), c)));
    // A scale the terminal or the displays prove, or one saved, goes to the
    // server; one the person set is in its environment already, and with
    // none it draws at 2.
    if let Some((s, from)) = scale(
        replies,
        env,
        detected.terminal,
        screen.window,
        screen.displays,
    ) && from != "TILES_SCALE"
    {
        out.push(("TILES_SCALE".to_string(), s.to_string()));
    }
    // On the pre-cut route the terminal scales a card's visible rows to its
    // cells, so a card taller than the screen is fitted to the rows and keeps
    // its headline; a sixel is drawn at its pixel size and would spill.
    if detected.route == detect::Route::KittyPrecut {
        out.push(("TILES_ROWS".to_string(), rows.to_string()));
    }
    // The placeholder route scrolls a whole card, so it fits none to the
    // rows; kitty shows a picture on fewer cells all the same, which a
    // dashboard asked for the pane and drawn here instead is (ADR-203).
    if detected.route == detect::Route::KittyPlaceholders {
        out.push((tiles_mcp::SCREEN_ROWS_ENV.to_string(), rows.to_string()));
    }
    out.extend(theme.map(|t| ("TILES_THEME".to_string(), t)));
    out
}

/// A token for this run, told apart from any other run on the machine by its
/// start time and process id.
fn session_token() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    #[allow(clippy::cast_possible_truncation)] // The low bits change fastest.
    let nanos = nanos as u64;
    nanos ^ (u64::from(std::process::id()) << 40)
}

fn fail(e: &str) -> ExitCode {
    eprintln!("tiles: {}", tiles_term::sanitize::line(e, 400));
    ExitCode::FAILURE
}

fn print_plan(detected: &detect::Detected, plan: &harness::Plan) {
    println!(
        "{}",
        tiles_term::sanitize::line(&format!("terminal: {detected}"), 400)
    );
    println!(
        "draw: {}, composed: {}",
        plan.draw.name(),
        if plan.wrap { "yes" } else { "no" }
    );
    println!(
        "program: {}",
        tiles_term::sanitize::line(&plan.launch.program, 80)
    );
    // Each argument and variable whole, as the launch passes it: the
    // session instruction grows with Omni and each configured source.
    for a in &plan.launch.args {
        println!("  arg: {}", tiles_term::sanitize::line(a, usize::MAX));
    }
    for (k, v) in &plan.launch.env {
        println!("  env: {k}={}", tiles_term::sanitize::line(v, usize::MAX));
    }
    for (path, text) in &plan.files {
        println!(
            "  file: {} = {}",
            tiles_term::sanitize::line(&path.display().to_string(), 400),
            tiles_term::sanitize::lines(text)
        );
    }
}

use crate::asked::Asked;

/// Prints [`Asked::lines`] on stderr; with the terminal in raw mode a line
/// ends `\r\n`.
fn say(lines: &[String], raw: bool) {
    let end = if raw { "\r\n" } else { "\n" };
    for l in lines {
        eprint!("{}{end}", tiles_term::sanitize::line(l, 400));
    }
}

/// Writes the add-ons under `dir`, Pi's extension under `cache` for Pi
/// ([`harness::PI_EXTENSION`]), then the files the launch reads.
fn write_addons(
    cache: &std::path::Path,
    dir: &std::path::Path,
    spec: &Spec,
    plan: &harness::Plan,
    harness: Harness,
) -> Result<(), String> {
    addons::write_all(dir, spec)?;
    if harness == Harness::Pi {
        addons::write_file(
            &cache.join(harness::PI_EXTENSION),
            addons::SOURCES[0].1.as_bytes(),
        )?;
    }
    plan.files
        .iter()
        .try_for_each(|(path, text)| addons::write_file(path, text.as_bytes()))
}

/// The user's own Claude Code settings, from a `--settings` among the
/// harness arguments ([`harness::settings_value`]). Read first, before the
/// terminal is asked anything and before anything wakes CoreFoundation: a
/// value that cannot be read or parsed then refuses the launch with one
/// line and nothing else on stderr. A font manager wakes CoreFoundation,
/// which reads the process's own `-key value` arguments as defaults and,
/// on macOS 15, logs a value that is not a property list, such as `{oops`.
/// `tiles run` makes none itself any more ([`tiles_mcp::card::forms`]).
fn user_settings(args: &Args) -> Result<Option<serde_json::Value>, String> {
    if args.harness != Harness::Claude {
        return Ok(None);
    }
    let (_, spec) = harness::take_settings(&args.rest)?;
    spec.map(|s| harness::settings_value(&s, &|p| std::fs::read_to_string(p)))
        .transpose()
}

/// The parsed arguments with the user's settings ([`user_settings`]), or
/// the exit code after the line that refuses them.
fn arguments(
    args: &[String],
    sources: &[&str],
) -> Result<(Args, Option<serde_json::Value>), ExitCode> {
    let args = parse(args, sources).map_err(|e| crate::help::Misuse::of("run", e).exit())?;
    let settings = user_settings(&args).map_err(|e| fail(&e))?;
    Ok((args, settings))
}

/// The user's home, for the cache's home-relative spellings.
fn home() -> Option<PathBuf> {
    serve::env("HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

/// The `env` block of a Claude Code settings file, by name only: the values
/// are skipped as the file is parsed.
#[derive(Default, Deserialize)]
struct SettingsEnv {
    #[serde(default)]
    #[allow(clippy::zero_sized_map_values)] // A JSON object, whose values must not be kept.
    env: BTreeMap<String, IgnoredAny>,
}

/// Which of `OMNI_BASE_URL` and `OMNI_API_TOKEN` the `env` blocks of Claude
/// Code's settings `files` name. Each file is parsed a byte at a time as it
/// is read, unbuffered, so no value is ever held (ADR-071). A file that
/// cannot be read or parsed names none.
fn claude_omni_names(files: &[PathBuf]) -> Vec<&'static str> {
    let blocks: Vec<SettingsEnv> = files
        .iter()
        .filter_map(|file| serde_json::from_reader(std::fs::File::open(file).ok()?).ok())
        .collect();
    [tiles_omni::ENV_CLI_URL, tiles_omni::ENV_CLI_TOKEN]
        .into_iter()
        .filter(|name| blocks.iter().any(|b| b.env.contains_key(*name)))
        .collect()
}

/// The variables the pane's openers read (ADR-073), in a build that has the
/// pane.
#[cfg(debug_assertions)]
fn opener_env(env: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    crate::pane::open::server_env(env)
}

/// The variables the pane's openers read: none without the pane (ADR-070).
#[cfg(not(debug_assertions))]
fn opener_env(_: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    Vec::new()
}

/// What the session can fetch from: [`serve::reach`], for Claude Code with
/// the variables its settings name ([`claude_omni_names`]), which
/// reach the MCP server Claude Code starts and not this process (ADR-071).
/// `login` is the one this process finds, counted as [`login::in_session`] does.
/// Returned with the login the session's server finds, and the variables
/// Claude Code's settings name for it.
fn reach(
    harness: Harness,
    sources: &[&dyn Source],
    mut login: Login<tiles_omni::Source>,
) -> (Reach, Login<tiles_omni::Source>, Vec<&'static str>) {
    let mut settings = Vec::new();
    let settings_may_change = matches!(
        login,
        Login::Absent | Login::Unreadable(tiles_omni::Source::OmniCli, _)
    );
    if harness == Harness::Claude && settings_may_change {
        let project = PathBuf::from(".claude");
        let files: Vec<PathBuf> = serve::env("CLAUDE_CONFIG_DIR")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".claude")))
            .map(|d| d.join("settings.json"))
            .into_iter()
            .chain([
                project.join("settings.json"),
                project.join("settings.local.json"),
            ])
            .collect();
        let names = claude_omni_names(&files);
        if !names.is_empty() {
            login = serve::configured_with(&names);
            settings = names;
        }
    }
    let reach = serve::reach(sources, login::in_session(&login).omni);
    (reach, login, settings)
}

/// The `env_vars` this run gives Codex's tiles server: the ones in Codex's
/// own config, with the Omni CLI's names in when its login is the one this run
/// counted and its two login names out when not, so the server never picks
/// another login than the one the approvals were set for.
fn codex_env_vars(login: &Login<tiles_omni::Source>) -> Option<String> {
    let config = install::Dirs::from_env(&serve::env)
        .and_then(|d| std::fs::read_to_string(d.codex_file()).ok());
    install::codex_forwards(config.as_deref(), login::in_session(login).forward)
        .map(|names| harness::toml_inline(&names))
}

/// The companion window where `setup` keeps one: on the text route the
/// session's cards show in one window beside the terminal, closed when the
/// harness exits (ADR-046).
fn companion(
    setup: &Setup,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<crate::companion::Companion> {
    setup.companion.then(|| {
        crate::companion::Companion::start(
            &setup.cache,
            &setup.addons,
            setup.session,
            env("__CFBundleIdentifier").unwrap_or_default(),
        )
    })
}

/// Starts the harness with no wrapper and returns its exit code.
fn launch_direct(launch: &wrap::Launch) -> Result<i32, String> {
    std::process::Command::new(&launch.program)
        .args(&launch.args)
        .envs(launch.env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .status()
        .map(wrap::exit_code)
        .map_err(|e| format!("cannot start {}: {e}", launch.program))
}

/// The environment with `--terminal` and `--route` laid over it.
fn overridden(args: &Args) -> impl Fn(&str) -> Option<String> + use<> {
    let overrides = [
        ("TILES_TERMINAL", args.terminal.clone()),
        ("TILES_ROUTE", args.route.clone()),
    ];
    move |k: &str| {
        overrides
            .iter()
            .find(|(o, _)| *o == k)
            .and_then(|(_, v)| v.clone())
            .or_else(|| serve::env(k))
    }
}

/// The flag the shell wiring passes first ([`crate::shell`]).
pub const FROM_SHELL: &str = "--from-shell";

/// Set once the harness is about to start, so a panic after it is the
/// session's and not a reason to start the harness plain.
static LAUNCHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Replaces this process with `harness` and its arguments, untouched;
/// returns only when it could not start.
fn plain(harness: Harness, rest: &[String]) -> ExitCode {
    use std::os::unix::process::CommandExt as _;
    let e = std::process::Command::new(harness.name()).args(rest).exec();
    fail(&format!("cannot start {}: {e}", harness.name()));
    ExitCode::from(127)
}

/// Runs `tiles run` with the registered `sources`.
pub fn main(args: &[String], sources: &[&dyn Source]) -> ExitCode {
    if let Some(first) = args.first()
        && let Some(code) = wrap::job::helper(first)
    {
        return code;
    }
    if let Some((first, rest)) = args.split_first()
        && let Some(code) = wrap::compose::helper(first, rest)
    {
        return code;
    }
    if args.first().map(String::as_str) != Some(FROM_SHELL) {
        return match launch(args, sources, false) {
            Ok(code) | Err(Early::Refused(code)) => code,
            Err(Early::Failed(e)) => fail(&e),
        };
    }
    let Some(harness) = args.get(1).and_then(|n| Harness::from_name(n)) else {
        eprintln!(
            "tiles: {FROM_SHELL} needs a coding tool: {}",
            crate::help::TOOLS_LISTED
        );
        return ExitCode::from(2);
    };
    let rest = args[2..].to_vec();
    if let (Some(dirs), Ok(this)) = (
        crate::install::Dirs::from_env(&crate::serve::env),
        std::env::current_exe(),
    ) {
        let places = crate::shell::Places::new(&dirs, &crate::serve::env);
        let path = std::env::var_os("PATH").unwrap_or_default();
        let _ = crate::shell::refresh(&places, &this, &path);
    }
    if crate::which(harness.name()).is_none() {
        // As the shell says it, with its status.
        eprintln!("{}: command not found", harness.name());
        return ExitCode::from(127);
    }
    if crate::shell::steps_aside(harness, &rest) {
        return plain(harness, &rest);
    }
    let shown = rest.clone();
    let saved = rustix::termios::tcgetattr(rustix::stdio::stdin()).ok();
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // A background thread's panic (the version probe, the update check)
        // leaves the launch going, as it does under `tiles run`.
        let main_thread = std::thread::current().name() == Some("main");
        let early = main_thread && !LAUNCHED.load(std::sync::atomic::Ordering::SeqCst);
        if let Some(saved) = saved.as_ref().filter(|_| early) {
            let _ = rustix::termios::tcsetattr(
                rustix::stdio::stdin(),
                rustix::termios::OptionalActions::Now,
                saved,
            );
        }
        default(info);
        if early {
            // Nothing is dropped on this way: the job leader that stood
            // by is let go here, or the harness would have it for a child.
            wrap::job::let_go();
            plain(harness, &shown);
        }
    }));
    match launch(&args[1..], sources, true) {
        Ok(code) => code,
        Err(Early::Refused(_)) => plain(harness, &rest),
        Err(Early::Failed(e)) => {
            fail(&format!("{e}; starting {} without Tiles", harness.name()));
            plain(harness, &rest)
        }
    }
}

/// Why `tiles run` stopped before the harness started.
enum Early {
    /// Its arguments were refused, with the line already printed.
    Refused(ExitCode),
    /// It failed with this error.
    Failed(String),
}

/// `env` for the chart server, with how a composed run's blocks are written
/// ([`tiles_mcp::block_env`]): one that draws each card as `text` asks for
/// blocks of the text's size. The server of any other run is told nothing
/// new.
fn block_env(mut env: Vec<(String, String)>, composed: bool, text: bool) -> Vec<(String, String)> {
    env.extend(tiles_mcp::block_env(composed, text, &|k| {
        std::env::var(k).ok()
    }));
    env
}

/// Runs the harness on the invisible screen `composed` says how to draw.
fn run_composed(
    session: Session,
    standby: Option<wrap::job::Held>,
    composed: Option<wrap::compose::Composed>,
    plan: &harness::Plan,
    setup: &Setup,
    harness: Harness,
) -> Result<i32, String> {
    let composed = composed.ok_or_else(|| "the invisible screen was not chosen".to_string())?;
    let standby = standby.ok_or_else(|| "no job leader was started".to_string())?;
    let run = wrap::compose::Run {
        launch: &plan.launch,
        route: setup.detected.route,
        motion: wrap::Motion {
            session: setup.session,
            panel: harness.side_panel(),
            ignored: setup.detected.ignored,
        },
        cache: &setup.cache,
        frames: setup.motion.frames(),
        split: setup.split,
    };
    wrap::compose::run(session, standby, &composed, &run).map_err(|e| e.to_string())
}

/// Launches the harness [`main`] names, returning its exit code once it
/// exits, or why it never started. Every local, the terminal session
/// included, is dropped by the time this returns. `from_shell` takes only
/// the version and update answers already in ([`Asked::lines`]).
// One start-up read in order, from the arguments to the harness's exit.
#[allow(clippy::too_many_lines)]
fn launch(args: &[String], sources: &[&dyn Source], from_shell: bool) -> Result<ExitCode, Early> {
    let names: Vec<&str> = sources.iter().map(|s| s.name()).collect();
    let (args, settings) = arguments(args, &names).map_err(Early::Refused)?;
    // The harness's terminal and the pipe of its orders, opened before any
    // thread below starts a program that could inherit either (ADR-212).
    let opened = (!args.dry_run && Session::terminal())
        .then(wrap::job::Standby::open)
        .transpose()
        .map_err(|e| Early::Failed(format!("cannot open the harness's terminal: {e}")))?;
    // Asked while the terminal is, and waited for at `look_env` (ADR-179).
    crate::displays::start();
    let env = overridden(&args);
    let mut asked = Asked::start(args.harness, args.dry_run);
    // Read while the terminal is asked, and waited for at the setup below
    // no longer than its deadline from here (ADR-182).
    let reduce_motion = crate::motion::Read::unless_chosen(&env);
    let mut session = Session::start();
    // The harness's job leader and the agent on its way are two starts of
    // Tiles: they start now, while the terminal is asked, and the agent is
    // sent what to run once that is known. Dropped at any stop before
    // then, it starts nothing.
    let standby = opened
        .filter(|_| session.is_some())
        .map(wrap::job::Opened::hold)
        .transpose()
        .map_err(|e| Early::Failed(format!("cannot start the harness's job leader: {e}")))?;
    let knows = detect::names(&env, None);
    let questions = detect::questions(&env);
    let replies = session.as_mut().map(|s| s.query(questions, knows));
    let detected = match detect::detect(&env, replies.as_ref()) {
        Ok(d) => d,
        Err(e) => return Err(Early::Failed(e.to_string())),
    };
    let cache = serve::open_cache()
        .and_then(|_| serve::cache_dir())
        .map_err(Early::Failed)?;
    let tiles = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("tiles"));
    let addons = cache.join("run").join(std::process::id().to_string());
    // Listed without an engine: making one loads the system's fonts.
    let forms = tiles_mcp::card::forms().map_err(Early::Failed)?;
    let (reach, login, in_settings) = reach(args.harness, sources, serve::session_source());
    // Not there: said before the terminal is asked anything more or any
    // screen of Tiles' opens for it, and the keys kept for it said to be
    // lost as the session goes.
    if !args.dry_run && crate::which(args.harness.name()).is_none() {
        return Err(Early::Failed(format!(
            "cannot start {}: not found",
            args.harness.name()
        )));
    }
    // Every session in a terminal is composed; a dry run asks the terminal
    // nothing more, so it only says so.
    let in_terminal = session.is_some();
    let composed = session
        .as_mut()
        .filter(|_| !args.dry_run)
        .map(|s| wrap::compose::choose(s, args.harness, &detected, replies.as_ref()));
    // Where the composed screen draws each card as text, the session's
    // route is the text route: no entrance frames, and the window beside
    // the terminal on macOS.
    let detected = match &composed {
        Some(c) if c.as_text() => detect::Detected {
            route: detect::Route::Text,
            ..detected
        },
        Some(_) => detected,
        None => drawn(args.harness, detected, replies.as_ref()).0,
    };
    let look_env = look_env(
        replies.as_ref(),
        &env,
        &cache,
        args.harness,
        &detected,
        Screen::now(),
    );
    let look_env = block_env(look_env, in_terminal, detected.route == detect::Route::Text);
    let setup = Setup {
        composed: in_terminal,
        split: composed.as_ref().map_or(1, wrap::compose::Composed::split),
        tiles: tiles.clone(),
        addons: addons.clone(),
        cache: cache.clone(),
        home: home(),
        detected: detected.clone(),
        reach: reach.clone(),
        codex_env_vars: (args.harness == Harness::Codex)
            .then(|| codex_env_vars(&login))
            .flatten(),
        allow: args.allow.clone(),
        settings,
        look_env,
        opener_env: opener_env(&env),
        session: session_token(),
        opencode: asked.opencode(),
        motion: crate::motion::setting(&env, || reduce_motion.answer()).0,
        companion: crate::companion::opens(
            in_terminal,
            cfg!(target_os = "macos"),
            detected.route,
            &env,
        ),
        window: crate::window::on(&env),
    };
    let plan = harness::plan(args.harness, &setup, &args.rest).map_err(Early::Failed)?;
    let mut spec_env = harness::server_env(plan.draw, &setup.look_env);
    spec_env.push(harness::run_omni(&reach));
    // Pi's extension starts the pane's session itself (ADR-213), with the
    // openers' variables the other harnesses' servers get.
    spec_env.extend(setup.opener_env.iter().cloned());
    let spec = Spec {
        tiles,
        draw: plan.draw,
        reach,
        env: spec_env,
        forward: false,
        describe_omni: true,
        forms,
    };
    let allowed = args.allow.iter().any(|source| source == "omni");
    // On the invisible screen the version's and the update's lines come once
    // the session is over.
    let mut said = if composed.is_some() {
        Vec::new()
    } else {
        asked.lines(!from_shell)
    };
    said.extend(
        login::run_note(&login, args.harness, allowed, &in_settings)
            .map(|note| format!("tiles: {note}")),
    );
    if args.dry_run {
        let lost = session.is_some_and(Session::let_go);
        print_plan(&detected, &plan);
        say(&said, false);
        if lost {
            eprintln!("{}", crate::KEYS_NOT_KEPT);
        }
        return Ok(ExitCode::SUCCESS);
    }
    write_addons(&cache, &addons, &spec, &plan, args.harness).map_err(Early::Failed)?;
    say(&said, session.is_some());
    LAUNCHED.store(true, std::sync::atomic::Ordering::SeqCst);
    let code = match session {
        Some(session) => {
            // A terminal that shows no picture, on macOS, has the cards in a
            // window beside it too (ADR-046).
            let _window = companion(&setup, &env);
            run_composed(session, standby, composed, &plan, &setup, args.harness)
        }
        // No terminal: the harness's bytes pass through untouched.
        None => launch_direct(&plan.launch),
    };
    if setup.composed {
        said.extend(asked.lines(false));
    }
    say(&said, false);
    let _ = std::fs::remove_dir_all(&addons);
    Ok(match code {
        Ok(c) => ExitCode::from(u8::try_from(c).unwrap_or(1)),
        Err(e) => fail(&e),
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use tiles_term::detect::{Detected, Route, Terminal};

    use super::{Screen, look_env, parse};
    use crate::harness::Harness;

    fn rows_for(terminal: Terminal, route: Route) -> Option<String> {
        env_for(terminal, route, "TILES_ROWS")
    }

    fn env_for(terminal: Terminal, route: Route, name: &str) -> Option<String> {
        let detected = Detected {
            terminal,
            multiplexer: None,
            route,
            reason: String::new(),
            ignored: None,
        };
        let screen = Screen {
            size: (30, 120),
            window: Some((16, 32)),
            displays: crate::displays::none,
        };
        let env = |_: &str| None;
        look_env(
            None,
            &env,
            Path::new("/c"),
            Harness::Claude,
            &detected,
            screen,
        )
        .into_iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v)
    }

    #[test]
    fn only_the_precut_route_gets_the_rows() {
        assert_eq!(
            rows_for(Terminal::Warp, Route::KittyPrecut),
            Some("30".to_string())
        );
        assert_eq!(
            rows_for(Terminal::Foot, Route::Sixel),
            None,
            "a sixel is drawn at its pixel size, so a fitted card would spill past its block"
        );
        assert_eq!(rows_for(Terminal::Kitty, Route::KittyPlaceholders), None);
        assert_eq!(rows_for(Terminal::AppleTerminal, Route::Text), None);
    }

    // ADR-203: the placeholder route fits no card to the rows, and says
    // what they are, so a dashboard asked for the pane and drawn in the
    // conversation instead fits the screen.
    #[test]
    fn only_the_placeholder_route_gets_the_screens_rows_for_a_fallen_back_pane_card() {
        let screen = |terminal, route| env_for(terminal, route, tiles_mcp::SCREEN_ROWS_ENV);
        assert_eq!(
            screen(Terminal::Kitty, Route::KittyPlaceholders),
            Some("30".to_string())
        );
        assert_eq!(screen(Terminal::Warp, Route::KittyPrecut), None);
        assert_eq!(screen(Terminal::Foot, Route::Sixel), None);
        assert_eq!(screen(Terminal::AppleTerminal, Route::Text), None);
    }

    #[test]
    fn iterm2_s_cell_in_points_reaches_the_server_in_device_pixels() {
        use tiles_term::detect::Replies;
        // Live iTerm2 3.7.9's reply on a Retina Mac, in a window of 14 by
        // 26 device px a cell (the Mac pass on 52dd94fd, 4.1).
        let replies =
            Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[6;13;7t\x1b[?62;4c");
        let env = |_: &str| None;
        let cell = super::cell(
            Some(&replies),
            &env,
            Terminal::Iterm2,
            Some((14, 26)),
            crate::displays::none,
        );
        assert_eq!(cell.map(|(c, _)| c).as_deref(), Some("14x26"));
        // kitty's reply is its window's cell, as before.
        let replies = Replies::parse(b"\x1b[6;18;9t\x1b[?62;c");
        let cell = super::cell(
            Some(&replies),
            &env,
            Terminal::Kitty,
            Some((9, 18)),
            crate::displays::none,
        );
        assert_eq!(cell.map(|(c, _)| c).as_deref(), Some("9x18"));
    }

    /// A first round of answers recorded from a real terminal at 11 pt
    /// (the probe of ADR-108: each asked alone under Xvfb at 96 dpi,
    /// foot and kitty on Wayland in weston at `--scale` 1 or 2), in the order
    /// Tiles asks, with the kitty graphics answer of the first rounds
    /// recorded for ADR-107 where the terminal gave one; its environment; and
    /// the window's cell, `TIOCGWINSZ` over rows and columns.
    struct Recorded {
        name: &'static str,
        env: (&'static str, &'static str),
        answers: &'static [u8],
        window: (u16, u16),
        /// The display's device pixels per point.
        display: u16,
    }

    const ON_1X: &[Recorded] = &[
        Recorded {
            name: "kitty 0.32.2, X11",
            env: ("TERM", "xterm-kitty"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;18;9t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c",
            window: (9, 18),
            display: 1,
        },
        Recorded {
            name: "kitty 0.51.1, X11",
            env: ("TERM", "xterm-kitty"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;18;9t\x1bP1+r6b697474792d71756572792d6470695f78=3936\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;52;c",
            window: (9, 18),
            display: 1,
        },
        Recorded {
            name: "WezTerm 20240203, X11",
            env: ("TERM_PROGRAM", "WezTerm"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|WezTerm 20240203-110809-5046fc22\x1b\\\x1b[6;16;8t\x1bP0+r6B697474792D71756572792D6470695F78\x1b\\\x1bP0+r6B697474792D71756572792D6F735F6E616D65\x1b\\\x1bP0+r6B697474792D71756572792D666F6E745F73697A65\x1b\\\x1b]1337;ReportCellSize=12.0;6.0;1.3\x1b\\\x1b[?65;4;6;18;22c",
            window: (8, 16),
            display: 1,
        },
        Recorded {
            name: "Konsole 23.08.5, X11",
            env: ("KONSOLE_VERSION", "230805"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]1337;ReportCellSize=18.0;9.0;1.0\x07\x1b[?62;1;4c",
            window: (9, 18),
            display: 1,
        },
        Recorded {
            name: "foot 1.16.2, weston --scale=1",
            env: ("TERM", "foot"),
            answers: b"\x1bP>|foot(1.16.2)\x1b\\\x1b[6;18;9t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP0+r6b697474792d71756572792d666f6e745f73697a65\x1b\\\x1b[?62;4;22c",
            window: (9, 18),
            display: 1,
        },
    ];

    const ON_2X: &[Recorded] = &[
        Recorded {
            name: "kitty 0.32.2, weston --scale=2",
            env: ("TERM", "xterm-kitty"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.32.2)\x1b\\\x1b[6;36;18t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;c",
            window: (18, 36),
            display: 2,
        },
        Recorded {
            name: "kitty 0.51.1, weston --scale=2",
            env: ("TERM", "xterm-kitty"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|kitty(0.51.1)\x1b\\\x1b[6;36;18t\x1bP1+r6b697474792d71756572792d6470695f78=313932\x1b\\\x1bP1+r6b697474792d71756572792d6f735f6e616d65=6c696e7578\x1b\\\x1bP1+r6b697474792d71756572792d666f6e745f73697a65=3131\x1b\\\x1b[?62;52;c",
            window: (18, 36),
            display: 2,
        },
        Recorded {
            name: "foot 1.16.2, weston --scale=2",
            env: ("TERM", "foot"),
            answers: b"\x1bP>|foot(1.16.2)\x1b\\\x1b[6;18;9t\x1bP0+r6b697474792d71756572792d6470695f78\x1b\\\x1bP0+r6b697474792d71756572792d6f735f6e616d65\x1b\\\x1bP0+r6b697474792d71756572792d666f6e745f73697a65\x1b\\\x1b[?62;4;22c",
            window: (18, 35),
            display: 2,
        },
        Recorded {
            // The Mac pass on 52dd94fd, 4.1: 1680 by 1040 px for 120 by 40.
            name: "iTerm2 3.7.9, Retina",
            env: ("TERM_PROGRAM", "iTerm.app"),
            answers: b"\x1b_Gi=31;OK\x1b\\\x1bP>|iTerm2 3.7.9\x1b\\\x1b[6;13;7t\x1b[?62;4c",
            window: (14, 26),
            display: 2,
        },
        Recorded {
            // The first round recorded for ADR-107; its window as its reply.
            name: "Ghostty 1.4.0, Retina",
            env: ("TERM_PROGRAM", "ghostty"),
            answers: b"\x1b[6;29;13t\x1b[?62;22c",
            window: (13, 29),
            display: 2,
        },
    ];

    /// What `tiles run` gives the MCP server in the terminal `r` recorded.
    fn server_env(r: &Recorded) -> Vec<(String, String)> {
        server_env_on(r, crate::displays::none, None)
    }

    /// [`server_env`] on a machine whose displays all have the scale
    /// `displays` returns, with the settings file of `config`, when given.
    fn server_env_on(
        r: &Recorded,
        displays: fn() -> crate::displays::Displays,
        config: Option<&Path>,
    ) -> Vec<(String, String)> {
        let replies = tiles_term::detect::Replies::parse(r.answers);
        let mut pairs = vec![(r.env.0.to_string(), r.env.1.to_string())];
        pairs.extend(config.map(|c| ("TILES_CONFIG_DIR".to_string(), c.display().to_string())));
        let env = |k: &str| pairs.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let (detected, _) = super::drawn(
            Harness::Claude,
            tiles_term::detect::detect(&env, Some(&replies)).unwrap(),
            Some(&replies),
        );
        let screen = Screen {
            size: (40, 120),
            window: Some(r.window),
            displays,
        };
        look_env(
            Some(&replies),
            &env,
            Path::new("/c"),
            Harness::Claude,
            &detected,
            screen,
        )
    }

    /// A fresh, empty folder for one test's settings or card cache, of its
    /// own for each call: tests run at once in one process.
    fn scratch(what: &str, name: &str) -> std::path::PathBuf {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tiles-run-{what}-{}-{}-{}",
            name.replace(|c: char| !c.is_ascii_alphanumeric(), "-"),
            std::process::id(),
            CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn two_tests_drawing_the_same_terminal_at_once_keep_their_folders_apart() {
        // Tests run in parallel in one process, and several draw the same
        // terminal's card: a folder of one name would let a second test
        // empty the first's cache mid-save ("cannot save the card").
        let first = scratch("scale", "Ghostty 1.4.0, Retina");
        std::fs::write(first.join("card.png"), b"saving").unwrap();
        let second = scratch("scale", "Ghostty 1.4.0, Retina");
        let kept = first.join("card.png").exists();
        let _ = std::fs::remove_dir_all(&first);
        let _ = std::fs::remove_dir_all(&second);
        assert!(kept, "the second test emptied the first's folder");
        assert_ne!(first, second);
    }

    /// A settings folder of its own holding `scale`, saved as `tiles setup
    /// --scale` saves it.
    fn saved(name: &str, scale: u8) -> std::path::PathBuf {
        let dir = scratch("saved", name);
        let d = dir.display().to_string();
        tiles_mcp::settings::save_scale(
            &|k| (k == "TILES_CONFIG_DIR").then(|| d.clone()),
            Some(scale),
        )
        .unwrap();
        dir
    }

    /// The scale the server is given in `vars`, `None` for its own 2.
    fn given(vars: &[(String, String)]) -> Option<&str> {
        vars.iter()
            .find(|(k, _)| k == "TILES_SCALE")
            .map(|(_, v)| v.as_str())
    }

    /// The first card the server draws under `vars`, in a fresh cache.
    fn first_card(vars: &[(String, String)], name: &str) -> tiles_mcp::card::Card {
        use tiles_mcp::card::{self, EnginePainter, Fetched, Query};
        let look = tiles_mcp::look_from_env(&|k| {
            vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
        });
        let dir = scratch("scale", name);
        let cache = tiles_mcp::cache::Cache::open(&dir).unwrap();
        let painter = EnginePainter::new().unwrap();
        let fetch = |_: Query<'_>, _: std::time::Instant| -> Result<Fetched, String> {
            Err("no fetch".into())
        };
        let chart = r#"{"v":1,"form":"column","title":"Signups dipped in W3",
            "fields":{"x":"week","y":"signups"},"highlight":["W3"],
            "data":{"rows":[{"week":"W1","signups":412},{"week":"W2","signups":431},
            {"week":"W3","signups":298},{"week":"W4","signups":447},
            {"week":"W5","signups":463},{"week":"W6","signups":489}]}}"#;
        let made = card::make(chart, &painter, &fetch, &cache, &look).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        made
    }

    /// A card's height on the screen in points: its rows of `cell` device
    /// px on a display of `display` px a point.
    fn points_tall(card: &tiles_mcp::card::Card, cell: (u16, u16), display: u16) -> u32 {
        u32::from(card.cells.1) * u32::from(cell.1) / u32::from(display)
    }

    #[test]
    fn a_card_on_a_1x_display_is_as_tall_on_the_screen_as_on_a_retina_one() {
        // The Retina reference: iTerm2's card, 29 rows of 13 points.
        let retina = &ON_2X[3];
        let reference = points_tall(&first_card(&server_env(retina), retina.name), (14, 26), 2);
        for r in ON_1X {
            let vars = server_env(r);
            let look = tiles_mcp::look_from_env(&|k| {
                vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
            });
            let card = first_card(&vars, r.name);
            let tall = points_tall(&card, r.window, r.display);
            assert!(
                (look.scale - 1.0).abs() < f32::EPSILON
                    && tall.abs_diff(reference) <= u32::from(r.window.1),
                "{}: drawn at scale {} for a {}x{} cell, {} rows = {tall} points on the \
                 screen; the Retina card is {reference} points",
                r.name,
                look.scale,
                r.window.0,
                r.window.1,
                card.cells.1
            );
        }
    }

    #[test]
    fn warp_s_card_on_a_1x_display_is_as_tall_though_it_proves_no_scale() {
        // Warp answers none of the size questions (ADR-025) and reports its
        // window in points, 8 by 16 at its default font on a Retina Mac; on
        // a 1x display a point is a pixel, so it reports the same. Nothing
        // proves its scale, so the server draws at 2, but the card's cells
        // are counted in those points, and every picture is placed on its
        // cells (`c=` and `r=`): on a 1x display the card is as tall as the
        // Retina one, and only its picture holds twice the pixels shown.
        let warp = Recorded {
            name: "Warp, any display",
            env: ("TERM_PROGRAM", "WarpTerminal"),
            answers: b"\x1b[?62;c",
            window: (8, 16),
            display: 1,
        };
        let retina = &ON_2X[3];
        // Its own cache, apart from the other tests' card of the same name.
        let reference = points_tall(
            &first_card(&server_env(retina), "warp-reference"),
            (14, 26),
            2,
        );
        let vars = server_env(&warp);
        let var = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
        assert_eq!(
            (var("TILES_SCALE"), var("TILES_CELL_PX")),
            (None, Some("16x32"))
        );
        let card = first_card(&vars, warp.name);
        let tall = u32::from(card.cells.1) * u32::from(warp.window.1);
        assert!(
            tall.abs_diff(reference) <= u32::from(warp.window.1),
            "Warp: {} rows of 16 points = {tall} points; the Retina card is {reference}",
            card.cells.1
        );
    }

    #[test]
    fn a_card_on_a_2x_display_is_the_card_of_before() {
        for r in ON_2X {
            let vars = server_env(r);
            let before: Vec<(String, String)> = vars
                .iter()
                .filter(|(k, _)| k != "TILES_SCALE")
                .cloned()
                .collect();
            let look = tiles_mcp::look_from_env(&|k| {
                vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
            });
            assert!((look.scale - 2.0).abs() < f32::EPSILON, "{}", r.name);
            let (now, then) = (first_card(&vars, r.name), first_card(&before, r.name));
            assert_eq!(
                (now.cells, now.size_px),
                (then.cells, then.size_px),
                "{}",
                r.name
            );
            assert!(now.png == then.png, "{}: the picture's bytes", r.name);
        }
    }

    /// Ghostty on a 1x display. None was recorded: its cell is the Retina
    /// record's halved, in device pixels as there, since Ghostty answers
    /// `CSI 16 t` in device pixels and states nothing of its display.
    const GHOSTTY_1X: Recorded = Recorded {
        name: "Ghostty, 1x",
        env: ("TERM_PROGRAM", "ghostty"),
        answers: b"\x1b[6;15;7t\x1b[?62;22c",
        window: (7, 15),
        display: 1,
    };

    #[test]
    fn a_ghostty_card_on_a_1x_display_is_as_tall_as_on_a_retina_one_from_the_mac_or_the_setting() {
        let retina = &ON_2X[3];
        let reference = points_tall(&first_card(&server_env(retina), retina.name), (14, 26), 2);
        let r = &GHOSTTY_1X;
        let one = saved("ghostty-1x", 1);
        for (how, vars) in [
            (
                "every display of the Mac at 1x",
                server_env_on(r, || crate::displays::Displays::Scale(1.0), None),
            ),
            (
                "displays of mixed scales, with 1 saved",
                server_env_on(r, crate::displays::none, Some(&one)),
            ),
        ] {
            let card = first_card(&vars, how);
            let tall = points_tall(&card, r.window, r.display);
            assert!(
                given(&vars) == Some("1") && tall.abs_diff(reference) <= u32::from(r.window.1),
                "Ghostty at 1x, {how}: drawn at scale {:?}, {} rows = {tall} points on the \
                 screen; the Retina card is {reference} points",
                given(&vars),
                card.cells.1
            );
        }
        let _ = std::fs::remove_dir_all(&one);
        // With neither, it is drawn at 2, twice its size, and doctor and
        // check name the setting.
        assert_eq!(given(&server_env(r)), None);
    }

    #[test]
    fn the_terminal_s_proof_comes_first_then_the_displays_then_the_saved_scale() {
        let two = saved("order-2", 2);
        // kitty states 96 dpi: a Mac at 2 and a saved 2 change nothing.
        let kitty = &ON_1X[1];
        assert_eq!(
            given(&server_env_on(
                kitty,
                || crate::displays::Displays::Scale(2.0),
                Some(&two)
            )),
            Some("1")
        );
        // Ghostty on Retina proves none: the displays' 2 stands over a saved
        // 1, and draws the card of before.
        let one = saved("order-1", 1);
        let ghostty = &ON_2X[4];
        let vars = server_env_on(
            ghostty,
            || crate::displays::Displays::Scale(2.0),
            Some(&one),
        );
        assert_eq!(given(&vars), Some("2"));
        let before = first_card(&server_env(ghostty), ghostty.name);
        let now = first_card(&vars, ghostty.name);
        assert_eq!((now.cells, now.size_px), (before.cells, before.size_px));
        // Where each came from, as doctor and check name it.
        let replies = tiles_term::detect::Replies::parse(GHOSTTY_1X.answers);
        let at = |dir: &Path| {
            let d = dir.display().to_string();
            move |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone())
        };
        let from = |env: &dyn Fn(&str) -> Option<String>,
                    displays: fn() -> crate::displays::Displays| {
            super::scale(
                Some(&replies),
                env,
                Terminal::Ghostty,
                Some(GHOSTTY_1X.window),
                displays,
            )
        };
        assert_eq!(
            from(&at(&one), || crate::displays::Displays::Scale(1.0)),
            Some((1.0, super::FROM_DISPLAYS))
        );
        assert_eq!(
            from(&at(&two), crate::displays::none),
            Some((2.0, super::FROM_SAVED))
        );
        let set = |k: &str| (k == "TILES_SCALE").then(|| "3".to_string());
        assert_eq!(
            from(&set, || crate::displays::Displays::Scale(1.0)),
            Some((3.0, "TILES_SCALE"))
        );
        assert_eq!(from(&|_| None, crate::displays::none), None);
        let _ = std::fs::remove_dir_all(&one);
        let _ = std::fs::remove_dir_all(&two);
    }

    #[test]
    fn a_terminal_that_reports_no_cell_gets_the_default_cell_at_the_scale_given() {
        // As VS Code may answer: device attributes alone, no window pixels.
        let replies = tiles_term::detect::Replies::parse(b"\x1b[?62;22c");
        let none = |_: &str| None;
        let cell = |displays: fn() -> crate::displays::Displays| {
            super::cell(Some(&replies), &none, Terminal::Vscode, None, displays)
        };
        assert_eq!(
            cell(|| crate::displays::Displays::Scale(1.0)),
            Some(("8x16".to_string(), super::FROM_DEFAULT_CELL))
        );
        assert_eq!(
            cell(|| crate::displays::Displays::Scale(2.0)),
            None,
            "the server's own 16x32"
        );
        assert_eq!(cell(crate::displays::none), None);
        // A scale the person set with TILES_SCALE passes no default cell:
        // the cell stays the server's own 16x32 device px, as before.
        let set = |k: &str| (k == "TILES_SCALE").then(|| "1".to_string());
        assert_eq!(
            super::cell(Some(&replies), &set, Terminal::Vscode, None, || {
                crate::displays::Displays::Scale(2.0)
            }),
            None,
            "TILES_SCALE=1 with no cell"
        );
        // So its first card is as tall on a 1x display as on a Retina one.
        let vars = |displays: fn() -> crate::displays::Displays| {
            let detected = Detected {
                terminal: Terminal::Vscode,
                multiplexer: None,
                route: Route::KittyPrecut,
                reason: String::new(),
                ignored: None,
            };
            let screen = Screen {
                size: (40, 120),
                window: None,
                displays,
            };
            look_env(
                Some(&replies),
                &none,
                Path::new("/c"),
                Harness::Claude,
                &detected,
                screen,
            )
        };
        let at_1x = first_card(
            &vars(|| crate::displays::Displays::Scale(1.0)),
            "no-cell-1x",
        );
        let at_2x = first_card(
            &vars(|| crate::displays::Displays::Scale(2.0)),
            "no-cell-2x",
        );
        assert_eq!(
            points_tall(&at_1x, (8, 16), 1),
            points_tall(&at_2x, (16, 32), 2)
        );
    }

    #[test]
    fn tiles_options_come_before_the_harness_and_the_rest_passes_through() {
        let args: Vec<String> = [
            "--allow-omni",
            "--route",
            "sixel",
            "codex",
            "--route",
            "x",
            "-m",
            "o4",
        ]
        .map(String::from)
        .to_vec();
        let a = parse(&args, &[]).unwrap();
        assert_eq!(a.harness, Harness::Codex);
        assert_eq!(a.allow, ["omni"]);
        assert_eq!(a.route.as_deref(), Some("sixel"));
        assert_eq!(a.rest, ["--route", "x", "-m", "o4"]);
    }

    #[test]
    fn a_missing_or_unknown_harness_is_refused() {
        assert_eq!(
            parse(&[], &[]).unwrap_err(),
            "run needs a coding tool: claude, codex, opencode or pi"
        );
        assert_eq!(
            parse(&["vim".into()], &[]).unwrap_err(),
            "\"vim\" is not a coding tool Tiles supports; use claude, codex, opencode or pi"
        );
        assert_eq!(
            parse(&["--bogus".into(), "claude".into()], &[]).unwrap_err(),
            "run has no option \"--bogus\""
        );
        assert_eq!(
            parse(&["-".into()], &[]).unwrap_err(),
            "\"-\" is not a coding tool Tiles supports; use claude, codex, opencode or pi"
        );
        assert!(
            parse(&["--terminal".into()], &[])
                .unwrap_err()
                .contains("needs a name")
        );
    }

    #[test]
    fn a_wrong_terminal_or_route_name_is_refused_by_its_flag() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let e = parse(&args(&["--terminal", "nope", "claude"]), &[]).unwrap_err();
        assert!(
            e.starts_with("--terminal \"nope\" is not a terminal Tiles knows; use one of: "),
            "{e}"
        );
        assert!(
            e.contains("ghostty") && !e.contains("TILES_TERMINAL"),
            "{e}"
        );
        let e = parse(&args(&["--route", "nope", "claude"]), &[]).unwrap_err();
        assert!(
            e.starts_with("--route \"nope\" is not a route; use one of: "),
            "{e}"
        );
        assert!(e.contains("sixel") && !e.contains("TILES_ROUTE"), "{e}");
        let e = parse(&args(&["--terminal", "\u{1b}[2J", "claude"]), &[]).unwrap_err();
        assert!(!e.contains('\u{1b}'), "{e}");
        let a = parse(
            &args(&["--terminal", "kitty", "--route", "text", "claude"]),
            &[],
        )
        .unwrap();
        assert_eq!(
            (a.terminal.as_deref(), a.route.as_deref()),
            (Some("kitty"), Some("text"))
        );
    }

    #[test]
    fn allow_takes_each_registered_source_and_nothing_else() {
        let args = |a: &[&str]| a.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        let a = parse(
            &args(&["--allow-warehouse", "--allow-omni", "claude"]),
            &["warehouse"],
        )
        .unwrap();
        assert_eq!(a.allow, ["warehouse", "omni"]);
        let e = parse(&args(&["--allow-warehouse", "claude"]), &[]).unwrap_err();
        assert_eq!(
            e,
            "--allow-warehouse names no data source; use --allow-omni"
        );
        let e = parse(&args(&["--allow-\u{1b}[2J", "claude"]), &["warehouse"]).unwrap_err();
        assert!(!e.contains('\u{1b}'), "{e}");
        assert!(e.ends_with("use --allow-omni or --allow-warehouse"), "{e}");
        let help = crate::help::command("run", &["warehouse"]).unwrap();
        assert!(help.contains("\n  --allow-warehouse "), "{help}");
    }
}
