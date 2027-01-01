//! What `tiles --help` and `tiles <command> --help` print, and the two
//! lines a usage error prints: what was wrong, and where that command's help
//! is.
//!
//! `tiles --help` lists every command with what it does, in the order a new
//! user meets them; each command's own help says what it does, its usage,
//! and its options. A usage error never prints the whole list.

use std::fmt::Write as _;
use std::process::ExitCode;

use tiles_intent::one_line;
use tiles_mcp::source::Source;
use tiles_term::detect::Route;

/// The width the help text is wrapped to.
const WIDTH: usize = 80;

/// The coding tools, in the README's order, as a command line names them.
pub const TOOLS: &str = "claude|codex|opencode|pi";

/// Where a usage line too long for [`WIDTH`] goes on: under the word after
/// `usage: tiles `.
const USAGE_INDENT: usize = "usage: tiles ".len();

/// The coding tools, in the README's order, as a sentence lists them.
pub const TOOLS_LISTED: &str = "claude, codex, opencode or pi";

/// The commands in `tiles --help`, in groups, in the order a new user meets
/// them, each as typed: `cache`, `shell` and `omni` take a second word.
const GROUPS: [(&str, &[&str]); 4] = [
    ("Start here", &["setup", "run", "check", "doctor", "update"]),
    (
        "Cards",
        &["theme", "open", "copy", "save", "hover off", "cache clear"],
    ),
    ("Set up by hand", &["install", "shell off", "omni set-key"]),
    (
        "For scripts and add-ons",
        &["render", "forms", "card", "mcp", "pane"],
    ),
];

/// One command's help.
struct Help {
    /// What it does, for its line in `tiles --help`.
    summary: &'static str,
    /// What it does, in sentences that start with the command, first in its
    /// own help.
    about: String,
    /// Its usage, one line a form.
    usage: Vec<String>,
    /// Its options and arguments, each with what it does.
    options: Vec<(String, String)>,
}

/// Whether `name` is a command with help of its own in this build.
#[must_use]
pub fn is_command(name: &str) -> bool {
    help(name, &[]).is_some()
}

/// The help of the built-in command `name`, with what the registered
/// `sources` add to it; `None` for a word that names no command here.
#[allow(clippy::too_many_lines)]
fn help(name: &str, sources: &[&str]) -> Option<Help> {
    let opt = |flag: &str, what: &str| (flag.to_string(), what.to_string());
    let dry_run = || opt("--dry-run", "list what would change, and change nothing");
    let one = |usage: &str| vec![usage.to_string()];
    Some(match name {
        "setup" => Help {
            summary: "add Tiles to every coding tool on your PATH",
            about: "tiles setup adds Tiles to every coding tool on your PATH, so cards draw \
                    when you start one in a new terminal tab. It lists what it will change \
                    and asks once."
                .into(),
            usage: vec![
                crate::setup::USAGE.to_string(),
                crate::setup::SCALE_USAGE.to_string(),
                crate::setup::AUTO_USAGE.to_string(),
            ],
            options: vec![
                opt("--yes", "change without asking"),
                dry_run(),
                opt("--verbose", "list each file a step changes"),
                opt(
                    "--scale <n|auto>",
                    "save the display scale cards are drawn at where the terminal proves \
                     none, and set up nothing else; auto forgets it",
                ),
                opt(
                    "--auto",
                    "set up without asking, read nothing from the keyboard, and print one \
                     line of what was set up; install.sh and tiles update run it",
                ),
                opt(
                    "--tools",
                    "with --auto, set up the coding tools alone, add no line to a startup \
                     file, and print nothing when nothing needed it",
                ),
            ],
        },
        "run" => {
            let mut options = vec![opt(
                "--allow-omni",
                "let the coding tool run Omni queries without asking first",
            )];
            for s in sources {
                options.push((
                    format!("--allow-{s}"),
                    format!("let the coding tool run {s} queries without asking first"),
                ));
            }
            options.extend([
                opt(
                    "--terminal <name>",
                    "treat this terminal as <name> instead of asking it",
                ),
                opt(
                    "--route <name>",
                    &format!(
                        "send cards to the terminal this way: {}",
                        Route::ALL.map(Route::name).join(", ")
                    ),
                ),
                opt("--dry-run", "print the command Tiles would start, and stop"),
            ]);
            Help {
                summary: "start a coding tool with Tiles",
                about: "tiles run starts a coding tool with Tiles, for this session only. \
                        Everything after the coding tool's name goes to the coding tool."
                    .into(),
                usage: one(crate::run::USAGE),
                options,
            }
        }
        "check" => Help {
            summary: "test how cards draw in this terminal",
            about: "tiles check tests how cards will draw in this terminal, with one line \
                    per check, pass or fail, and exits 1 when any check fails."
                .into(),
            usage: one("tiles check [--tag <tag>]"),
            options: vec![opt(
                "--tag <tag>",
                "also check that this copy of Tiles is release <tag>, such as v0.3.0",
            )],
        },
        "doctor" => Help {
            summary: "show what Tiles found, and what to fix",
            about: "tiles doctor shows what Tiles found on this computer: the terminal, each \
                    coding tool, the saved cards, Omni and updates, with what to fix."
                .into(),
            usage: one("tiles doctor"),
            options: vec![],
        },
        "update" => Help {
            summary: "install a newer release of Tiles",
            about: "tiles update installs the latest release of Tiles, or the one you name, \
                    after checking its signature."
                .into(),
            usage: one(crate::update::USAGE),
            options: vec![
                opt(
                    "--check",
                    "say whether a newer release is out, and change nothing",
                ),
                opt(
                    "--allow-older",
                    "install <tag> even when it is older than the Tiles you have",
                ),
                opt(
                    "--channel stable|nightly",
                    "follow nightly builds of main from now on, or go back to releases",
                ),
                opt(
                    "<tag>",
                    "the release to install, such as v0.3.0; the latest by default",
                ),
            ],
        },
        "theme" => Help {
            summary: "list the themes, or switch to one",
            about: "tiles theme lists the card themes and marks the one in use. With a name, \
                    it switches to that theme; your coding tool's Tiles theme command does \
                    the same."
                .into(),
            usage: one("tiles theme [<name>]"),
            options: vec![],
        },
        "open" => Help {
            summary: "show a card again and print its file",
            about: "tiles open shows a saved card again, in the current theme, and prints \
                    the path of its PNG. On macOS its window has Copy and Download \
                    buttons, also Cmd-C and Cmd-S, which run tiles copy and tiles save."
                .into(),
            usage: one("tiles open <card id>"),
            options: vec![opt(
                "<card id>",
                "the six-character id printed with the card, such as a1b2c3",
            )],
        },
        "copy" => Help {
            summary: "put a card's picture on the clipboard",
            about: "tiles copy puts a saved card's picture on the macOS clipboard as a \
                    PNG, as the terminal drew it, for pasting into a chat, a document or \
                    an image app; elsewhere use tiles save. With no id it copies the most \
                    recent card. In a coding tool, ask it to copy the chart and it runs \
                    this for you, except for a card drawn from Omni, warehouse or file \
                    rows, which you copy in your own terminal. The Copy button on a card \
                    in the chat, shown while the pointer is over it, and the one in the \
                    tiles open window do the same."
                .into(),
            usage: one("tiles copy [<card id>]"),
            options: vec![opt(
                "<card id>",
                "the six-character id of a card, such as a1b2c3; the most recent card \
                 when left out",
            )],
        },
        "save" => Help {
            summary: "save a card's picture to Downloads",
            about: "tiles save writes a saved card's picture, as the terminal drew it, to \
                    your Downloads folder as <title>-<card id>.png, never over a file \
                    already there, and prints its path. With no id it saves the most \
                    recent card. In a coding tool, ask it to save the chart and it runs \
                    this for you, except for a card drawn from Omni, warehouse or file \
                    rows, which you save in your own terminal. The Download button on a \
                    card in the chat, shown while the pointer is over it, does the same, \
                    and on macOS so does the one in the tiles open window."
                .into(),
            usage: one("tiles save [<card id>]"),
            options: vec![opt(
                "<card id>",
                "the six-character id of a card, such as a1b2c3; the most recent card \
                 when left out",
            )],
        },
        "cache" => Help {
            summary: "delete every saved card",
            about: "tiles cache clear deletes every saved card, so tiles open cannot show \
                    them again."
                .into(),
            usage: one(crate::serve::CACHE_USAGE),
            options: vec![],
        },
        "install" => Help {
            summary: "add Tiles to one coding tool",
            about: "tiles install adds Tiles to one coding tool for good, as tiles setup \
                    does for each. It leaves your shell alone."
                .into(),
            usage: one(&format!("tiles install [--dry-run] <{TOOLS}>")),
            options: vec![dry_run()],
        },
        "hover" => Help {
            summary: "turn off the value under the pointer and the card buttons",
            about: "tiles hover off stops cards in the chat showing the value under a \
                    resting pointer, and their Copy and Download buttons, in every session \
                    from then on; tiles hover on shows them again. It is on unless turned \
                    off. TILES_HOVER=off turns both off for one session, and TILES_HOVER=on \
                    on. tiles doctor says whether it is on here, and why not."
                .into(),
            usage: one(crate::hover::USAGE),
            options: Vec::new(),
        },
        "shell" => Help {
            summary: "undo setup's change to your shell",
            about: "tiles shell off removes what tiles setup added to your shell's startup \
                    files. A coding tool typed in a new terminal tab then starts without \
                    Tiles; tiles run still starts it with Tiles. Installs and updates leave \
                    your shell so until tiles shell on adds it back, as tiles setup does."
                .into(),
            usage: one(crate::shell::USAGE),
            options: vec![dry_run()],
        },
        "omni" => Help {
            summary: "connect your Omni account",
            about: "tiles omni connects Tiles to your Omni account, so your coding tool can \
                    chart your Omni data. tiles omni set-key asks for your Omni API key and \
                    saves it with the URL in your Mac's Keychain; from then on your coding \
                    tool asks you before each Omni query. Instead of set-key, you can set \
                    TILES_OMNI_URL and TILES_OMNI_API_KEY, or the Omni CLI's OMNI_BASE_URL and \
                    OMNI_API_TOKEN."
                .into(),
            usage: crate::omni::USAGE.iter().map(ToString::to_string).collect(),
            options: vec![
                opt(
                    "set-key <url>",
                    "ask for your API key and save it with <url>, such as \
                     https://yourcompany.omniapp.co",
                ),
                opt("topics", "list the topics you can chart"),
                opt("fields <topic>", "list a topic's fields"),
                opt(
                    "rows <chart.json|->",
                    "fetch the rows a chart file asks Omni for, and print their shape \
                     but no values",
                ),
            ],
        },
        "render" => Help {
            summary: "draw a chart file to a PNG",
            about: "tiles render draws a chart from a JSON file, or from stdin with -, and \
                    writes it as a PNG. tiles forms lists the chart forms it can draw."
                .into(),
            usage: one(
                "tiles render <chart.json|-> -o <out.png> [--theme <name>] [--width <px>] \
                 [--scale <n>] [--frames <dir>] [--timings]",
            ),
            options: vec![
                opt("-o <out.png>", "where to write the PNG"),
                opt(
                    "--theme <name>",
                    "draw in this theme; the saved theme by default",
                ),
                opt("--width <px>", "the card's width in CSS pixels"),
                opt("--scale <n>", "device pixels per CSS pixel; 2 by default"),
                opt(
                    "--frames <dir>",
                    "also write each frame of the entrance animation to <dir>",
                ),
                opt("--timings", "add how long each step took"),
            ],
        },
        "forms" => Help {
            summary: "list the chart forms and when to use each",
            about: "tiles forms lists each chart form, when to use it, and what it takes.".into(),
            usage: one("tiles forms"),
            options: vec![],
        },
        "card" => Help {
            summary: "draw one card (the Pi extension runs this)",
            about: "tiles card draws one card from a chart file, or from stdin with -, and \
                    answers in JSON. The Tiles extension for Pi runs it; you do not need to."
                .into(),
            usage: one("tiles card <chart.json|->"),
            options: vec![],
        },
        "mcp" => Help {
            summary: "the MCP server (coding tools start it)",
            about: format!("{MCP_IN_A_TERMINAL} You do not need to run it."),
            usage: one("tiles mcp"),
            options: vec![],
        },
        #[cfg(debug_assertions)]
        "pane" => Help {
            summary: "show a card as an interactive dashboard (dev builds)",
            about: "tiles pane shows a chart file or a saved card as an interactive \
                    dashboard. Only a development build has it."
                .into(),
            usage: one(crate::pane::USAGE),
            options: vec![opt(
                "--trace <file>",
                "write the memory and CPU time it used to <file>",
            )],
        },
        "replay" => Help {
            summary: "play a recorded session log again",
            about: "tiles replay plays a recorded session log through the invisible screen \
                    again."
                .into(),
            usage: one(crate::replay::USAGE),
            options: vec![],
        },
        _ => return None,
    })
}

/// What `tiles mcp` says when it is started in a terminal, where no coding
/// tool is talking to it.
pub const MCP_IN_A_TERMINAL: &str =
    "tiles mcp is the MCP server your coding tool starts; it reads JSON-RPC on stdin.";

/// What `tiles`, `tiles help` and `tiles --help` print: what Tiles is, then
/// each command with what it does, then the registered `sources`' usage.
#[must_use]
pub fn overview(sources: &[&dyn Source]) -> String {
    let mut out = String::from(
        "Tiles draws charts in your terminal for Claude Code, Codex, OpenCode and Pi.\n\n\
         usage: tiles <command> [<options>]\n",
    );
    for (heading, names) in GROUPS {
        let _ = write!(out, "\n{heading}\n");
        for name in names {
            let command = name.split(' ').next().unwrap_or(name);
            if let Some(h) = help(command, &[]) {
                let _ = writeln!(out, "  {:<20}{}", format!("tiles {name}"), h.summary);
            }
        }
    }
    if !sources.is_empty() {
        out.push_str("\nMore data sources\n");
        for s in sources {
            let _ = writeln!(out, "  {}", one_line(s.usage()));
        }
    }
    out.push_str(
        "\ntiles <command> --help shows what a command does and its options.\n\
         tiles --version prints the version, and tiles --licence the licences.",
    );
    out
}

/// What `tiles <name> --help` prints: what it does, its usage and its
/// options; `None` for a word that names no command here.
#[must_use]
pub fn command(name: &str, sources: &[&str]) -> Option<String> {
    let h = help(name, sources)?;
    let mut out = wrap("", &h.about, 0);
    out.push('\n');
    for (i, line) in h.usage.iter().enumerate() {
        let lead = if i == 0 { "usage: " } else { "       " };
        out.push('\n');
        out.push_str(&wrap(lead, line, USAGE_INDENT));
    }
    out.push('\n');
    if !h.options.is_empty() {
        let col = h.options.iter().map(|(o, _)| o.len()).max().unwrap_or(0) + 4;
        out.push_str("\noptions:\n");
        for (option, what) in &h.options {
            out.push_str(&wrap(&format!("  {option:<w$}", w = col - 2), what, col));
            out.push('\n');
        }
    }
    Some(out.trim_end().to_string())
}

/// `first`, then the words of `text` wrapped at spaces to [`WIDTH`], each
/// later line indented by `indent` spaces; a word longer than a line keeps a
/// line of its own.
fn wrap(first: &str, text: &str, indent: usize) -> String {
    let mut out = first.to_string();
    let mut used = first.chars().count();
    let mut fresh = true;
    for word in text.split_whitespace() {
        let n = word.chars().count();
        if !fresh && used + 1 + n > WIDTH {
            out.push('\n');
            out.push_str(&" ".repeat(indent));
            used = indent;
            fresh = true;
        }
        if !fresh {
            out.push(' ');
            used += 1;
        }
        out.push_str(word);
        used += n;
        fresh = false;
    }
    out
}

/// Whether `args`, the words after a command's name, ask for its help:
/// `--help` or `-h` anywhere, except that for `tiles run` only the words
/// before the coding tool's name count, since the rest are the tool's.
#[must_use]
pub fn asks(command: &str, args: &[String]) -> bool {
    let wants = |a: &String| a == "--help" || a == "-h";
    if command != "run" {
        return args.iter().any(wants);
    }
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--help" | "-h" => return true,
            "--terminal" | "--route" => {
                it.next();
            }
            flag if flag.starts_with('-') && flag != crate::run::FROM_SHELL => {}
            _ => return false,
        }
    }
    false
}

/// A usage error: what was wrong, and the command whose help to read, or
/// `None` for the list of commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Misuse {
    /// The command it was, or `None` when there was none.
    pub command: Option<String>,
    /// What was wrong, one line.
    pub why: String,
}

impl Misuse {
    /// A misuse of `command`.
    pub fn of(command: &str, why: impl Into<String>) -> Misuse {
        Misuse {
            command: Some(command.to_string()),
            why: why.into(),
        }
    }

    /// The two lines it prints: `tiles: ` and what was wrong, then where
    /// the help is.
    #[must_use]
    pub fn lines(&self) -> String {
        let help = match &self.command {
            Some(c) => format!("tiles {c} --help"),
            None => "tiles --help".to_string(),
        };
        format!(
            "tiles: {}\nSee {help}.",
            tiles_term::sanitize::line(&self.why, 400)
        )
    }

    /// Prints [`Misuse::lines`] to stderr and gives the exit code for a
    /// usage error, 2.
    #[must_use]
    pub fn exit(&self) -> ExitCode {
        eprintln!("{}", self.lines());
        ExitCode::from(2)
    }
}

/// Why `arg` is not one `command` takes: a flag it has no option for, or a
/// word to a command that takes none.
#[must_use]
pub fn unexpected(command: &str, arg: &str) -> String {
    let arg = tiles_term::sanitize::line(arg, 40);
    if arg.starts_with('-') && arg != "-" {
        format!("{command} has no option \"{arg}\"")
    } else {
        format!("{command} takes no arguments")
    }
}

/// Why `name` is not a coding tool Tiles supports.
#[must_use]
pub fn not_a_tool(name: &str) -> String {
    format!(
        "\"{}\" is not a coding tool Tiles supports; use {TOOLS_LISTED}",
        tiles_term::sanitize::line(name, 40)
    )
}
