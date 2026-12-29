//! The `tiles` command line: `tiles render` draws an intent to a PNG,
//! `tiles forms` lists the chart forms and their roles, `tiles omni` reads
//! Omni topics (ADR-008), `tiles mcp` is the MCP server, `tiles card` draws
//! one card for an add-on, `tiles pane` shows a call's cards as an
//! interactive dashboard in a build with debug assertions, which a release
//! build leaves off until the pane launches (ADR-065, ADR-070), `tiles run` launches a harness with Tiles loaded,
//! `tiles install` adds Tiles to a harness for good, `tiles setup` runs
//! that install for every harness on `PATH` and wires the shell so a harness
//! typed at a prompt starts through `tiles run`, after one question (`tiles
//! shell off` removes that wiring), `tiles doctor`
//! reports the terminal, route, harnesses and Omni setup (ADR-004), and
//! `tiles check` prints a pass or fail line per check of how cards will be
//! drawn here (ADR-025), and `tiles update` installs a newer release
//! (ADR-032).
//!
//! The binary's entry point calls [`main`] with the data sources it
//! registers ([`tiles_mcp::source::Source`], ADR-031): each adds a `tiles
//! <name>` command, a usage line, `tiles doctor` lines and a `tiles run
//! --allow-<name>` flag, and while configured its MCP tools, instruction
//! sentences and rows, so a crate outside this workspace adds a source
//! without editing this one.
//!
//! Every command answers `--help` and `-h` with what it does, its usage and
//! its options ([`help`]). Every failure prints its message to stderr and
//! exits non-zero: a usage error as one line and a pointer to that command's
//! help, exit 2, a command's refusal whole, wrapped to the terminal.
//! Text that came from the intent reaches the terminal only through
//! [`tiles_intent::one_line`] or [`refusal`], which replace control and
//! bidi characters (ADR-009).

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use tiles_engine::{Engine, Options};
use tiles_intent::{ARGUMENTS, MAX_PAYLOAD_BYTES, forbidden, one_line};
use tiles_mcp::source::Source;

use help::Misuse;

mod addons;
mod asked;
mod check;
mod companion;
mod copies;
mod displays;
mod doctor;
mod file_rows;
mod harness;
mod help;
mod install;
mod login;
mod motion;
mod omni;
mod opencode;
#[cfg(debug_assertions)]
mod pane;
mod picture;
mod proved;
mod replay;
mod run;
mod serve;
mod setup;
mod shell;
mod update;
mod window;
mod wrap;

/// What `tiles --licence` prints: one line each for the code, the design
/// assets and the Inter font (ADR-036). A build with a design pack carries it
/// under the Tiles Design Licence; a build from source draws the plain
/// theme, which is part of the code (ADR-040).
fn licence_lines() -> String {
    let design = match tiles_engine::SEAL_SOURCE.strip_prefix("pack ") {
        Some(n) => format!("Design pack {n}: the Tiles Design Licence (LICENSE-design)"),
        None => "Design assets (built from source): dark and light, under the code's licence"
            .to_string(),
    };
    format!(
        "Code: FSL-1.1-ALv2, the Functional Source License (LICENSE)\n\
         {design}\n\
         Inter font: the SIL Open Font License 1.1"
    )
}

/// What `tiles --version` prints: `tiles` and the release. The chart schema
/// it speaks is internal; `tiles doctor` names it.
fn version_line() -> String {
    format!("tiles {}", tiles_intent::TILES_VERSION)
}

/// A parsed `tiles render` command.
#[derive(Debug, PartialEq)]
struct Render {
    input: String,
    output: PathBuf,
    opts: Options,
    /// Whether `--theme` chose the theme; without it the settings decide.
    themed: bool,
    scale: f32,
    frames: Option<PathBuf>,
    timings: bool,
}

#[derive(Debug, PartialEq)]
enum Command {
    Render(Render),
    Forms,
    Omni(Vec<String>),
    Run(Vec<String>),
    Install(Vec<String>),
    Setup(Vec<String>),
    Shell(Vec<String>),
    Doctor,
    Check(Option<String>),
    Update(Vec<String>),
    Mcp,
    Card(String),
    Theme(Option<String>),
    Open(String),
    /// `tiles copy [id]` or `tiles save [id]`: with no id, the most recent
    /// card (ADR-217).
    Picture(picture::Action, Option<String>),
    CacheClear,
    /// A registered source's command: its index and the arguments after
    /// its name.
    Source(usize, Vec<String>),
    /// The interactive dashboard pane (ADR-063, ADR-065), only in a build
    /// with debug assertions (ADR-070).
    #[cfg(debug_assertions)]
    Pane(Vec<String>),
    /// A log of the invisible screen played again, only in a build with it.
    Replay(Vec<String>),
    Version,
    Licence,
    /// The list of commands.
    Help,
    /// One command's help.
    HelpFor(String),
}

#[cfg(test)]
fn parse_args(args: &[String]) -> Result<Command, Misuse> {
    parse(args, &[])
}

/// Parses the command line. A word no built-in command uses runs the
/// source of that name, the index of its name in `sources`. `--help` or `-h`
/// after a command's name asks for that command's help ([`help::asks`]).
fn parse(args: &[String], sources: &[&str]) -> Result<Command, Misuse> {
    let Some(first) = args.first() else {
        return Ok(Command::Help);
    };
    let rest = &args[1..];
    if help::is_command(first) && help::asks(first, rest) {
        return Ok(Command::HelpFor(first.clone()));
    }
    // Takes no arguments.
    let bare = |command: &str, made: Command| match rest.first() {
        None => Ok(made),
        Some(_) => Err(Misuse::of(command, format!("{command} takes no arguments"))),
    };
    match first.as_str() {
        "--version" | "-V" | "version" => Ok(Command::Version),
        "--licence" | "--license" if rest.is_empty() => Ok(Command::Licence),
        "--licence" | "--license" => Err(Misuse {
            command: None,
            why: format!("{first} takes no arguments"),
        }),
        "--help" | "-h" | "help" => parse_help(first, rest, sources),
        "forms" => bare("forms", Command::Forms),
        "doctor" => bare("doctor", Command::Doctor),
        "mcp" => bare("mcp", Command::Mcp),
        "render" => parse_render(rest).map(Command::Render),
        "omni" => Ok(Command::Omni(rest.to_vec())),
        "run" => Ok(Command::Run(rest.to_vec())),
        "install" => Ok(Command::Install(rest.to_vec())),
        "setup" => Ok(Command::Setup(rest.to_vec())),
        "shell" => Ok(Command::Shell(rest.to_vec())),
        "update" => Ok(Command::Update(rest.to_vec())),
        "check" => match rest {
            [] => Ok(Command::Check(None)),
            [flag, tag] if flag == "--tag" => Ok(Command::Check(Some(tag.clone()))),
            [flag] if flag == "--tag" => Err(Misuse::of(
                "check",
                "--tag needs a release tag, such as v0.3.0",
            )),
            [other, ..] if other == "--tag" => {
                Err(Misuse::of("check", "check takes one release tag"))
            }
            [other, ..] => Err(Misuse::of("check", help::unexpected("check", other))),
        },
        "card" => match rest {
            [input] => Ok(Command::Card(input.clone())),
            [] => Err(Misuse::of(
                "card",
                "card needs a chart file, or - for stdin",
            )),
            _ => Err(Misuse::of("card", "card takes one chart file")),
        },
        "theme" => match rest {
            [] => Ok(Command::Theme(None)),
            [flag] if flag.starts_with('-') && flag != "-" => {
                Err(Misuse::of("theme", help::unexpected("theme", flag)))
            }
            [name] => Ok(Command::Theme(Some(name.clone()))),
            _ => Err(Misuse::of("theme", "theme takes one theme name")),
        },
        "open" => card_id("open", rest).map(Command::Open),
        "copy" if rest.is_empty() => Ok(Command::Picture(picture::Action::Copy, None)),
        "save" if rest.is_empty() => Ok(Command::Picture(picture::Action::Save, None)),
        "copy" => card_id("copy", rest).map(|id| Command::Picture(picture::Action::Copy, Some(id))),
        "save" => card_id("save", rest).map(|id| Command::Picture(picture::Action::Save, Some(id))),
        "cache" => match rest {
            [clear] if clear == "clear" => Ok(Command::CacheClear),
            [clear, ..] if clear == "clear" => {
                Err(Misuse::of("cache", "cache clear takes no arguments"))
            }
            _ => Err(Misuse::of(
                "cache",
                "the only cache command is tiles cache clear",
            )),
        },
        #[cfg(debug_assertions)]
        "pane" => Ok(Command::Pane(rest.to_vec())),
        "replay" => Ok(Command::Replay(rest.to_vec())),
        other => {
            if let Some(i) = sources.iter().position(|name| *name == other) {
                return Ok(Command::Source(i, rest.to_vec()));
            }
            Err(Misuse {
                command: None,
                why: format!("unknown command \"{}\"", one_line(other)),
            })
        }
    }
}

/// The one card id `command` takes: `tiles open`, and `tiles copy` and
/// `tiles save` when given one.
fn card_id(command: &str, rest: &[String]) -> Result<String, Misuse> {
    match rest {
        [flag] if flag.starts_with('-') && flag != "-" => {
            Err(Misuse::of(command, help::unexpected(command, flag)))
        }
        [id] => Ok(id.clone()),
        [] => Err(Misuse::of(
            command,
            format!("{command} needs a card id, such as a1b2c3"),
        )),
        _ => Err(Misuse::of(command, format!("{command} takes one card id"))),
    }
}

/// `tiles help` (or `--help`, `-h`): the overview, also when only more help
/// words follow. A command name after it is a misuse that points at that
/// command's help.
fn parse_help(first: &str, rest: &[String], sources: &[&str]) -> Result<Command, Misuse> {
    match rest
        .iter()
        .find(|a| !matches!(a.as_str(), "--help" | "-h" | "help"))
    {
        None => Ok(Command::Help),
        Some(name) if help::is_command(name) || sources.contains(&name.as_str()) => {
            Err(Misuse::of(name, format!("{first} takes no arguments")))
        }
        Some(name) => Err(Misuse {
            command: None,
            why: format!("unknown command \"{}\"", one_line(name)),
        }),
    }
}

fn parse_render(args: &[String]) -> Result<Render, Misuse> {
    parse_render_words(args).map_err(|why| Misuse::of("render", why))
}

fn parse_render_words(args: &[String]) -> Result<Render, String> {
    let mut input = None;
    let mut output = None;
    let mut opts = Options::default();
    let mut themed = false;
    let mut scale = 2.0;
    let mut frames = None;
    let mut timings = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "-o" | "--out" => output = Some(PathBuf::from(value("-o")?)),
            "--theme" => {
                let name = value("--theme")?;
                themed = true;
                opts.theme = tiles_mcp::theme::parse(&name)?;
            }
            "--width" => opts.width = number("--width", &value("--width")?)?,
            "--scale" => scale = number("--scale", &value("--scale")?)?,
            "--frames" => frames = Some(PathBuf::from(value("--frames")?)),
            "--timings" => timings = true,
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(help::unexpected("render", flag));
            }
            path => {
                if input.replace(path.to_string()).is_some() {
                    return Err("render takes one chart file".into());
                }
            }
        }
    }
    Ok(Render {
        input: input.ok_or("render needs a chart file, or - for stdin")?,
        output: output.ok_or("render needs -o <out.png>")?,
        opts,
        themed,
        scale,
        frames,
        timings,
    })
}

fn number(name: &str, v: &str) -> Result<f32, String> {
    v.parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or_else(|| format!("{name} \"{}\" is not a number", one_line(v)))
}

/// Reads the intent, refusing anything over the payload limit before it is
/// all in memory.
pub(crate) fn read_input(input: &str) -> Result<String, String> {
    let limit = u64::try_from(MAX_PAYLOAD_BYTES).unwrap_or(u64::MAX) + 1;
    let mut bytes = Vec::new();
    let read = if input == "-" {
        std::io::stdin().take(limit).read_to_end(&mut bytes)
    } else {
        std::fs::File::open(input)
            .map_err(|e| format!("cannot open {}: {e}", one_line(input)))?
            .take(limit)
            .read_to_end(&mut bytes)
    };
    read.map_err(|e| format!("cannot read {}: {e}", one_line(input)))?;
    if bytes.len() > MAX_PAYLOAD_BYTES {
        return Err(format!(
            "{ARGUMENTS}: larger than the {MAX_PAYLOAD_BYTES} byte limit; send fewer rows"
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| format!("{ARGUMENTS}: not UTF-8 text; save the file as UTF-8"))
}

/// Writes through a temporary file in the target directory and renames it
/// into place, so a reader never sees half a PNG and a planted symlink at
/// the temporary name is never followed (ADR-009).
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let name = path.file_name().ok_or_else(|| {
        format!(
            "{} is not a file path",
            one_line(&path.display().to_string())
        )
    })?;
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        name.to_string_lossy(),
        std::process::id()
    ));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| format!("cannot write {}: {e}", one_line(&tmp.display().to_string())))?;
    let result = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if let Err(e) = result.and_then(|()| std::fs::rename(&tmp, path)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "cannot write {}: {e}",
            one_line(&path.display().to_string())
        ));
    }
    Ok(())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// A refusal about the whole chart, which names it as a tool call's
/// [`ARGUMENTS`], made to name `input`, the file or stdin, instead.
fn named(refusal: &str, input: &str) -> String {
    let Some(rest) = refusal
        .strip_prefix(ARGUMENTS)
        .filter(|r| r.starts_with(':'))
    else {
        return refusal.to_string();
    };
    let input = if input == "-" {
        "stdin".to_string()
    } else {
        one_line(input)
    };
    match rest.strip_prefix(": not ") {
        Some(why) => format!("{input} is not {why}"),
        None => format!("{input}{rest}"),
    }
}

fn render(r: &Render, sources: &[&dyn Source]) -> Result<String, String> {
    let json = read_input(&r.input).map_err(|e| named(&e, &r.input))?;
    let t0 = Instant::now();
    let engine = Engine::new().map_err(|e| e.to_string())?;
    let load = ms(t0);
    let request =
        tiles_intent::parse_request(&json).map_err(|e| named(&e.to_string(), &r.input))?;
    let mut fetched_notes = Vec::new();
    let intent = if let Some(source) = request.omni() {
        let client = tiles_omni::OmniConfig::from_system()
            .map(tiles_omni::OmniClient::new)
            .map_err(|e| format!("omni: {e}"))?;
        let table = client.query(source).map_err(|e| format!("omni: {e}"))?;
        request.with_table(&table)
    } else if let Some(source) = request.warehouse() {
        let offered = serve::offered(sources);
        let fetched = serve::fetch_warehouse(&offered, source, Instant::now())
            .map_err(|e| format!("warehouse: {e}"))?;
        fetched_notes = fetched.notes;
        request.with_table(&fetched.table)
    } else if let Some(source) = request.file() {
        let fetched = file_rows::fetch(source).map_err(|e| named(&e, &r.input))?;
        request.with_table(&fetched.table)
    } else {
        request.into_intent()
    }
    .map_err(|e| named(&e.to_string(), &r.input))?;
    for note in &fetched_notes {
        eprintln!("tiles: {}", one_line(note));
    }
    for note in intent.notes.iter().chain(&engine.read_notes(&intent)) {
        eprintln!("tiles: {}", one_line(note));
    }
    let mut opts = r.opts;
    if !r.themed {
        opts.theme = tiles_mcp::settings::theme(&serve::env).0;
    }
    let t1 = Instant::now();
    let scene = engine.scene(&intent, &opts).map_err(|e| e.to_string())?;
    let png = engine.png(&scene, r.scale).map_err(|e| e.to_string())?;
    let card = ms(t1);
    write_atomic(&r.output, &png)?;
    let mut report = format!(
        "{} ({} form, {} theme, {}x{} px)",
        one_line(&r.output.display().to_string()),
        scene.form,
        scene.theme.name(),
        (scene.width * r.scale).round(),
        (scene.height * r.scale).round()
    );
    if let Some(dir) = &r.frames {
        std::fs::create_dir_all(dir).map_err(|e| {
            format!(
                "cannot create {}: {e}",
                one_line(&dir.display().to_string())
            )
        })?;
        let t2 = Instant::now();
        let mut count = 0;
        for (i, f) in engine
            .frames(&scene, r.scale)
            .map_err(|e| e.to_string())?
            .enumerate()
        {
            let f = f.map_err(|e| e.to_string())?;
            let png = tiles_engine::frame_png(&f).ok_or("engine: Skia could not encode a frame")?;
            write_atomic(&dir.join(format!("frame-{i:02}.png")), &png)?;
            count += 1;
        }
        let frame_ms = ms(t2);
        let _ = write!(report, ", {count} frames");
        if r.timings {
            let _ = write!(
                report,
                "; {count} frames drawn and written in {frame_ms:.1} ms"
            );
        }
    }
    if r.timings {
        let _ = write!(report, "; engine load {load:.1} ms, card {card:.1} ms");
    }
    Ok(report)
}

fn forms() -> Result<String, String> {
    let engine = Engine::new().map_err(|e| e.to_string())?;
    let mut out = String::new();
    for f in engine.forms() {
        let _ = writeln!(out, "{:<12} {}", f.name, f.summary);
        for r in &f.roles {
            let need = if r.required { "required" } else { "optional" };
            let _ = writeln!(
                out,
                "{:<12}   {:<7} {:?}, {need}: {}",
                "", r.name, r.kind, r.doc
            );
        }
    }
    Ok(out.trim_end().to_string())
}

/// `tiles <name> ...` for a registered source: its output with only line
/// breaks kept, or its error whole, as [`refusal`] cleans it. A command that leaves the
/// source configured where it was not, such as its setup, gives the
/// harness installs Tiles made under `dirs` the approval settings an
/// install with it writes ([`install::reapply_approvals`]), and says so.
fn source_command(
    source: &dyn Source,
    args: &[String],
    dirs: Option<&install::Dirs>,
) -> Result<String, String> {
    let before = source.offer().is_some();
    let mut text = source
        .command(args)
        .map(|text| tiles_term::sanitize::lines(&text))
        .map_err(|e| clean(&e))?;
    if let (false, Some(offer), Some(dirs)) = (before, source.offer(), dirs) {
        let tools: Vec<&str> = offer.tools.iter().map(|t| t.name).collect();
        let timeout = Some(harness::wait_secs(offer.tool_timeout));
        for line in install::reapply_approvals(dirs, &tools, timeout) {
            text.push('\n');
            text.push_str(&one_line(&line));
        }
        if install::pi_extension(&dirs.home).join("tool.json").exists() {
            let _ = write!(
                text,
                "\nPi's installed Tiles extension predates this and has no {} tools; run tiles install pi to add them",
                offer.name
            );
        }
    }
    Ok(text)
}

/// The registered sources' `tiles doctor` lines, each made one plain line.
fn source_lines(sources: &[&dyn Source]) -> Vec<String> {
    sources
        .iter()
        .flat_map(|s| s.doctor())
        .map(|line| tiles_term::sanitize::line(&line, 200))
        .collect()
}

/// Readers of each harness's `--version` but `OpenCode`'s, which
/// [`opencode::Found::read`] asks, one thread each.
type Asking = Vec<(harness::Harness, std::thread::JoinHandle<Option<String>>)>;

/// Starts asking every harness on `PATH` but `OpenCode` for its version.
fn ask_versions(which: &dyn Fn(&str) -> Option<PathBuf>) -> Asking {
    harness::Harness::ALL
        .into_iter()
        .filter(|h| *h != harness::Harness::OpenCode)
        .filter_map(|h| {
            let path = which(h.name())?;
            Some((h, std::thread::spawn(move || proved::read(&path))))
        })
        .collect()
}

/// Each harness on `PATH` with the version it named.
fn versions(
    asking: Asking,
    opencode: Option<&opencode::Found>,
) -> Vec<(harness::Harness, Option<String>)> {
    let mut out: Vec<_> = asking
        .into_iter()
        .map(|(h, t)| (h, t.join().ok().flatten()))
        .collect();
    out.extend(opencode.map(|f| (harness::Harness::OpenCode, f.version.clone())));
    out
}

/// What `tiles check` and `tiles doctor` say when keys were typed while
/// they asked the terminal: those keys were read with its answers, and
/// nothing gives them back to the shell (ADR-109).
pub const KEYS_NOT_KEPT: &str =
    "tiles: the keys typed while Tiles asked the terminal were not kept; type them again";

/// Asks the terminal `tiles check` and `tiles doctor` describe
/// ([`wrap::Probe`]) and lets it go: its answers, its size and window cell,
/// why it was not asked, and whether keys typed meanwhile were read.
fn ask_terminal() -> (
    Option<tiles_term::detect::Replies>,
    run::Screen,
    Option<String>,
    bool,
) {
    let mut probe = wrap::Probe::open();
    let named = tiles_term::detect::names(&serve::env, None);
    let questions = tiles_term::detect::questions(&serve::env);
    let replies = probe.as_mut().ok().map(|p| p.query(questions, named));
    let typed = probe.as_mut().is_ok_and(|p| !p.take_typed().is_empty());
    let screen = run::Screen::of(probe.as_ref().ok());
    (replies, screen, probe.err(), typed)
}

fn doctor_main(sources: &[&dyn Source]) -> String {
    let (replies, screen, not_asked, typed) = ask_terminal();
    let asking = ask_versions(&which);
    let dirs = install::Dirs::from_env(&serve::env);
    let opencode = which("opencode").map(|p| opencode::Found::read(&p));
    let mut setup = dirs
        .as_ref()
        .map(|d| setup::doctor_hints(d, sources, opencode.as_ref().and_then(|f| f.cli)))
        .unwrap_or_default();
    if let Some(d) = dirs.as_ref() {
        // Whether a harness typed at a prompt starts through tiles run
        // (ADR-069).
        let places = shell::Places::new(d, &serve::env);
        if let Ok(this) = std::env::current_exe() {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let _ = shell::refresh(&places, &this, &path);
        }
        let wiring = shell::plan(&places, &serve::env, &shell::this_tiles(), &shell::found());
        setup.push(format!(
            "  {}",
            tiles_term::sanitize::line(&shell::status_line(wiring.as_ref()), 600)
        ));
    }
    let versions = versions(asking, opencode.as_ref());
    let update = update::refresh(
        &serve::env,
        tiles_intent::TILES_VERSION,
        update::now(),
        &update::fetch_latest,
    );
    let reach = serve::reach(sources, false);
    let mut lines = doctor::report(&doctor::Inputs {
        env: &serve::env,
        set: &tiles_omni::env_set,
        replies: replies.as_ref(),
        not_asked: not_asked.as_deref(),
        window: screen.window,
        displays: screen.displays,
        which: &which,
        secrets: &tiles_omni::Keychain,
        cache: serve::cache_dir(),
        dirs,
        opencode: opencode.as_ref(),
        reduce_motion: motion::system_reduce_motion(),
        versions: &versions,
        update: update.as_ref(),
        data_tools: reach
            .offers
            .iter()
            .flat_map(|o| o.tools.iter().map(|t| t.name))
            .collect(),
        codex_timeout: reach.tool_timeout().map(harness::wait_secs),
        network: sources.iter().filter_map(|s| s.network()).collect(),
        setup,
        copies: {
            let here = copies::here();
            let (left, behind) = update::left_by_update(&here, &serve::env);
            here.doctor(&left, behind.as_deref())
        },
    });
    lines.extend(source_lines(sources));
    if typed {
        lines.push(KEYS_NOT_KEPT.to_string());
    }
    lines.join("\n")
}

/// Prints `tiles doctor`'s lines to `out`, as [`print_out`] prints.
fn print_doctor(out: &mut impl Write, text: &str) -> ExitCode {
    print_out(out, &format!("{text}\n"), "the doctor lines")
}

/// Prints `text`, a command's lines, to `out`. A reader that is gone, as
/// `head -1` is once it has its line, ends the printing without a word and
/// exits 1, as `tiles setup` ends on a write that fails: Rust ignores the
/// broken pipe's signal, and `println!` would panic there instead. Any
/// other write that fails is said on standard error: could not print
/// `what`, and why.
fn print_out(out: &mut impl Write, text: &str, what: &str) -> ExitCode {
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::FAILURE,
        Err(e) => {
            let said = refusal(&format!("could not print {what}: {e}"), None);
            let _ = writeln!(std::io::stderr(), "{said}");
            ExitCode::FAILURE
        }
    }
}

/// Prints `text` to standard output, as [`print_out`] prints.
pub(crate) fn print(text: &str) -> ExitCode {
    print_out(&mut std::io::stdout().lock(), text, "to standard output")
}

/// Prints `line` and a newline to standard output, in place of `println!`,
/// for a line said while a command works. A line that cannot be printed
/// ends tiles there with exit 1, as [`print_out`] ends the printing: the
/// command stops where `println!` panicked, and nothing after the line runs.
pub(crate) fn say(line: &str) {
    if print(&format!("{line}\n")) != ExitCode::SUCCESS {
        std::process::exit(1);
    }
}

/// Prints one line per check and fails when any check fails.
fn check_main(tag: Option<&str>) -> ExitCode {
    let (replies, screen, not_asked, typed) = ask_terminal();
    let asking = ask_versions(&which);
    let opencode = which("opencode").map(|p| opencode::Found::read(&p));
    let versions = versions(asking, opencode.as_ref());
    let lines = check::report(&check::Inputs {
        env: &serve::env,
        replies: replies.as_ref(),
        not_asked: not_asked.as_deref(),
        screen,
        which: &which,
        cache: serve::cache_dir(),
        tag,
        opencode: opencode.as_ref(),
        opencode_install: install::Dirs::from_env(&serve::env).and_then(|d| d.opencode_install()),
        reduce_motion: motion::system_reduce_motion(),
        versions: &versions,
        macos: cfg!(target_os = "macos"),
        copies: {
            let here = copies::here();
            let (left, behind) = update::left_by_update(&here, &serve::env);
            here.check(&left, behind.as_deref())
        },
    });
    for l in &lines {
        say(l);
    }
    if typed {
        say(KEYS_NOT_KEPT);
    }
    if lines.iter().all(|l| l.starts_with("pass ")) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn install_main(args: &[String], sources: &[&dyn Source]) -> ExitCode {
    let (harness, dry_run) = match install_args(args) {
        Ok(parsed) => parsed,
        Err(why) => return Misuse::of("install", why).exit(),
    };
    let Some(dirs) = install::Dirs::from_env(&serve::env) else {
        eprintln!("tiles: HOME is not set");
        return ExitCode::FAILURE;
    };
    let forms = match engine_forms() {
        Ok(forms) => forms,
        Err(e) => {
            eprintln!("tiles: {}", one_line(&e));
            return ExitCode::FAILURE;
        }
    };
    let install = Install {
        harness,
        dirs: &dirs,
        reach: serve::reach(sources, false),
        forms,
        dry_run,
    };
    let mut printed = ExitCode::SUCCESS;
    let said = &mut |line: &str| {
        if printed == ExitCode::SUCCESS {
            printed = print(&format!("{line}\n"));
        }
    };
    match install.run(&login::here, &install::run_program, said, &mut |note| {
        eprintln!("tiles: {note}");
    }) {
        Ok(()) => printed,
        // Whole: its end may say what to do by hand.
        Err(e) => {
            eprintln!("tiles: {}", clean(&e));
            ExitCode::FAILURE
        }
    }
}

/// The coding tool `tiles install` names, and whether `--dry-run` came
/// before or after it, or why the words are not a `tiles install`.
fn install_args(args: &[String]) -> Result<(harness::Harness, bool), String> {
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let rest: Vec<&String> = args.iter().filter(|a| *a != "--dry-run").collect();
    if let Some(flag) = rest.iter().find(|a| a.starts_with('-') && **a != "-") {
        return Err(help::unexpected("install", flag));
    }
    match rest[..] {
        [] => Err(format!(
            "install needs a coding tool: {}",
            help::TOOLS_LISTED
        )),
        [name] => harness::Harness::from_name(name).ok_or_else(|| help::not_a_tool(name)),
        _ => Err("install takes one coding tool".to_string()),
    }
    .map(|h| (h, dry_run))
}

/// One `tiles install`.
struct Install<'a> {
    harness: harness::Harness,
    dirs: &'a install::Dirs,
    reach: tiles_mcp::source::Reach,
    forms: Vec<tiles_intent::schema::FormEntry>,
    dry_run: bool,
}

impl Install<'_> {
    /// Installs with the login `login` finds, running a harness's command
    /// through `run`: each step and what changed goes to `say`, and why the
    /// login cannot be used to `warn` once the install asks because of it.
    fn run(
        self,
        login: &dyn Fn() -> login::Found,
        run: &install::RunCommand<'_>,
        say: &mut dyn FnMut(&str),
        warn: &mut dyn FnMut(&str),
    ) -> Result<(), String> {
        let (harness, dirs) = (self.harness, self.dirs);
        let before = login();
        let steps = install_steps(harness, dirs, self.reach, &before, self.forms)?;
        for step in &steps {
            say(&one_line(&step.describe()));
        }
        let mut note = login::note(&before, harness, self.dry_run);
        if !self.dry_run {
            let applied = install::apply(&steps, run).map(|_| ());
            let again = login::look_again(&before, login, dirs, harness, applied.is_ok());
            if let Some(changed) = again {
                let asked = changed.asked.map(|line| {
                    if let Some(line) = line {
                        say(&one_line(&line));
                    }
                });
                login::ended(applied, asked, dirs, harness)?;
                note = login::note(&changed.login, harness, false);
            } else {
                applied?;
            }
            say(&install_done(harness));
        }
        if let Some(note) = note {
            warn(&clean(&note));
        }
        Ok(())
    }
}

/// The steps `tiles install` runs for `harness`, or why it runs none.
fn install_steps(
    harness: harness::Harness,
    dirs: &install::Dirs,
    reach: tiles_mcp::source::Reach,
    login: &login::Found,
    forms: Vec<tiles_intent::schema::FormEntry>,
) -> Result<Vec<install::Step>, String> {
    let spec = install::spec(harness, this_tiles(), reach, login, forms);
    install::refusal(harness, dirs)?;
    Ok(install::steps(
        harness,
        &dirs.home,
        &dirs.config_home,
        &dirs.codex_home,
        &spec,
    ))
}

/// The line after a harness is installed.
fn install_done(harness: harness::Harness) -> String {
    format!(
        "installed Tiles for {}; tiles run {} adds the inline card",
        harness.name(),
        harness.name()
    )
}

/// The engine's forms, which the add-ons list.
fn engine_forms() -> Result<Vec<tiles_intent::schema::FormEntry>, String> {
    tiles_mcp::card::forms()
}

/// Where `name` is on `PATH`.
fn which(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

/// This `tiles`, which the installed add-ons run.
fn this_tiles() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("tiles"))
}

/// The `tiles` command with `sources` registered: reads the command line,
/// runs the command and returns its exit code.
#[must_use]
pub fn main(sources: &[&dyn Source]) -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let names: Vec<&str> = sources.iter().map(|s| s.name()).collect();
    let result = match parse(&args, &names) {
        Ok(Command::Version) => Ok(version_line()),
        Ok(Command::Licence) => Ok(licence_lines()),
        Ok(Command::Help) => Ok(help::overview(sources)),
        Ok(Command::HelpFor(name)) => Ok(help::command(&name, &names).unwrap_or_default()),
        Ok(Command::Forms) => forms(),
        Ok(Command::Render(r)) => render(&r, sources),
        Ok(Command::Omni(rest)) => return omni::main(&rest),
        Ok(Command::Run(rest)) => return run::main(&rest, sources),
        Ok(Command::Replay(rest)) => return replay::main(&rest),
        Ok(Command::Install(rest)) => return install_main(&rest, sources),
        Ok(Command::Setup(rest)) => return setup::main(&rest, sources),
        Ok(Command::Shell(rest)) => return shell::main(&rest),
        Ok(Command::Doctor) => {
            return print_doctor(&mut std::io::stdout().lock(), &doctor_main(sources));
        }
        Ok(Command::Check(tag)) => return check_main(tag.as_deref()),
        Ok(Command::Update(rest)) => return update::main(&rest, sources),
        Ok(Command::Mcp) => return serve::mcp(sources),
        Ok(Command::Card(input)) => return serve::card(&input, sources),
        Ok(Command::Theme(name)) => serve::theme(name.as_deref()),
        Ok(Command::Open(id)) => serve::open(&id, sources),
        Ok(Command::Picture(action, id)) => picture::main(action, id.as_deref()),
        Ok(Command::CacheClear) => serve::cache_clear(),
        #[cfg(debug_assertions)]
        Ok(Command::Pane(rest)) => return pane::main(&rest, sources),
        Ok(Command::Source(i, rest)) => source_command(
            sources[i],
            &rest,
            install::Dirs::from_env(&serve::env).as_ref(),
        ),
        Err(misuse) => return misuse.exit(),
    };
    match result {
        Ok(text) => print(&format!("{text}\n")),
        Err(e) => {
            let cols = rustix::termios::tcgetwinsize(rustix::stdio::stderr())
                .ok()
                .map(|w| usize::from(w.ws_col));
            eprintln!("{}", refusal(&e, cols));
            ExitCode::FAILURE
        }
    }
}

/// The longest refusal Tiles prints, in characters: far past any of its
/// own, so only a runaway message is cut.
const REFUSAL_CHARS: usize = 4_000;

/// `text` cleaned as [`one_line`] cleans it, but cut only past
/// [`REFUSAL_CHARS`].
fn clean(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| if forbidden(c) { '?' } else { c })
        .take(REFUSAL_CHARS)
        .collect();
    if text.chars().count() > REFUSAL_CHARS {
        out.push('…');
    }
    out
}

/// A command's refusal for standard error: `tiles: ` and the whole text,
/// cleaned, and when `cols` gives the terminal's width, wrapped at spaces
/// to it, each later line indented under the first's text. A span in
/// backticks, such as a command or a path, is one unbreakable word, so a
/// copied command or path never holds a line break; a word longer than a
/// line keeps a line of its own whole. A backtick that no other closes
/// opens no span.
fn refusal(text: &str, cols: Option<usize>) -> String {
    const LEAD: &str = "tiles: ";
    let text = clean(text);
    let Some(cols) = cols.filter(|c| *c > LEAD.len() + 20) else {
        return format!("{LEAD}{text}");
    };
    let room = cols - LEAD.len();
    let open = |w: &str| w.matches('`').count() % 2 == 1;
    let mut words: Vec<String> = Vec::new();
    for word in text.split(' ').filter(|w| !w.is_empty()) {
        match words.last_mut() {
            Some(span) if open(span) => {
                span.push(' ');
                span.push_str(word);
            }
            _ => words.push(word.to_string()),
        }
    }
    if let Some(span) = words.pop_if(|w| open(w)) {
        words.extend(span.split(' ').map(str::to_string));
    }
    let mut lines: Vec<String> = vec![String::new()];
    for word in &words {
        let line = lines.last_mut().expect("a line");
        let used = line.chars().count();
        if used == 0 {
            line.push_str(word);
        } else if used + 1 + word.chars().count() <= room {
            line.push(' ');
            line.push_str(word);
        } else {
            lines.push(word.clone());
        }
    }
    let indent = " ".repeat(LEAD.len());
    let mut out = String::from(LEAD);
    out.push_str(&lines.join(&format!("\n{indent}")));
    out
}

#[cfg(test)]
mod tests;
