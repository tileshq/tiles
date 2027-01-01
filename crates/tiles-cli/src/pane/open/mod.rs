//! Opening the pane beside the agent (ADR-073): which terminal this session
//! sits in, the commands that split it and run `tiles pane` in the split,
//! and the command a person runs where nothing can be split.
//!
//! The place is named in one function, [`Place::of`], from `TERM` and
//! `TERM_PROGRAM`. A terminal that sets neither of its own passes another's
//! on, so `WezTerm`, iTerm2 and Ghostty are split only at a pane on this
//! session's own tty ([`Above::ttys`]); a Ghostty that reports no ttys only
//! at its one pane, when no other terminal stands between it and this
//! session. In tmux, where the pane would stay blank, nothing is opened.
//! Every command is an argument list run without a shell; a line a
//! shell does read is built by [`tiles_term::shell::line`], which refuses a
//! word that could drive the terminal. Nothing here writes to a terminal
//! itself.
//!
//! The commands for kitty, Ghostty, `WezTerm`, iTerm2, herdr and Rex are
//! ported from zenbu-labs/terminal-browser (pixelgui) at commit 690f59f,
//! `pixel/packages/pixel/src/terminal/terminals/`, under the MIT licence:
//! Copyright 2026 Zenbu Labs, Inc., whose notice is `LICENSE-zenbu-labs`
//! beside this file and stands in each ported script. VS Code has no
//! command that splits its terminal. Orca is not split: the pane opens only
//! as a split of the agent's own terminal, and Orca gets the command.
//!
//! Tiles splits only the terminals whose split was seen working live
//! ([`open`], ADR-197): herdr, kitty, Ghostty 1.3 and newer on macOS, iTerm2
//! and Rex. `WezTerm` keeps its opener, tested as built, and gets the command
//! until it is seen live.

use tiles_term::detect::{self, Multiplexer, Terminal};
use tiles_term::shell;

/// Ghostty's Apple events, for macOS's `osascript`.
pub(super) const GHOSTTY: &str = include_str!("ghostty.js");
/// iTerm2's `AppleScript`.
const ITERM2: &str = include_str!("iterm2.applescript");
const OSASCRIPT: &str = "/usr/bin/osascript";
/// Looked up on `PATH` off macOS: not every Linux has it in `/bin`.
const PS: &str = if cfg!(target_os = "macos") {
    "/bin/ps"
} else {
    "ps"
};
/// The oldest Ghostty with Apple events to split it.
const GHOSTTY_MIN: (u32, u32) = (1, 3);
/// Most characters in Ghostty's id of a terminal, a UUID's 36.
const GHOSTTY_ID_MAX: usize = 64;
/// Most ancestors looked through for a terminal.
const MAX_ANCESTORS: usize = 32;

/// The variables by which `JetBrains`' terminal, Emacs and xterm, which set no
/// `TERM_PROGRAM`, name themselves.
const EMULATORS: [&str; 3] = ["TERMINAL_EMULATOR", "INSIDE_EMACS", "XTERM_VERSION"];

/// The variables an opener reads. `tiles run` hands the ones that are set to
/// the MCP server, since Codex starts a server with few of its own. None
/// holds a secret.
pub const ENV: [&str; 21] = [
    detect::ENV_TERMINAL,
    detect::ENV_ROUTE,
    "TERM",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "KITTY_WINDOW_ID",
    "KITTY_LISTEN_ON",
    "STY",
    "ZELLIJ",
    "TMUX",
    "WEZTERM_PANE",
    "WEZTERM_UNIX_SOCKET",
    "HERDR_PANE_ID",
    "HERDR_SOCKET_PATH",
    "HERDR_SESSION",
    "HERDR_BIN_PATH",
    "REX_BLOCK",
    "REX_BIN_DIR",
    EMULATORS[0],
    EMULATORS[1],
    EMULATORS[2],
];

/// The variable that names a pane its line where its command has `--linked`
/// and no address. The pane takes it out of its environment ([`super::main`]).
pub const LINE_ENV: &str = "TILES_PANE_LINE";

/// A pane to start in a split.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The variables it is started with, each `NAME=value`.
    pub vars: Vec<String>,
    /// `tiles pane` and the card's id.
    pub program: Vec<String>,
    /// The line to the server ([`super::link::Host::address`]).
    pub address: String,
}

impl Start {
    /// The whole command, the variables and the line's address in it.
    #[must_use]
    pub fn words(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.vars.is_empty() {
            out.push("/usr/bin/env".to_string());
            out.extend(self.vars.iter().cloned());
        }
        out.extend(self.program.iter().cloned());
        out.extend(["--agent".to_string(), self.address.clone()]);
        out
    }
}

/// The variables of [`ENV`] that are set, for the server's environment.
#[must_use]
pub fn server_env(env: &dyn Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    ENV.into_iter()
        .filter_map(|k| Some((k.to_string(), env(k)?)))
        .filter(|(_, v)| !v.is_empty() && tiles_intent::text::first_unsafe(v).is_none())
        .collect()
}

/// One command to run: a program and its arguments, never a shell line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cmd {
    /// The program, looked up on `PATH` unless it is a path.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

impl Cmd {
    fn new(program: impl Into<String>, args: &[&str]) -> Self {
        Self {
            program: program.into(),
            args: args.iter().map(|a| (*a).to_string()).collect(),
        }
    }

    fn then(mut self, words: &[String]) -> Self {
        self.args.extend(words.iter().cloned());
        self
    }
}

/// Runs a [`Cmd`] and returns its standard output, or one line saying why it
/// failed.
pub type Run<'a> = dyn Fn(&Cmd) -> Result<String, String> + 'a;

/// Where a session sits, as far as splitting goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// herdr.
    Herdr,
    /// tmux, which is never split: it passes no pictures.
    Tmux,
    /// Any other terminal, by its name in [`Terminal`]; GNU screen and Zellij
    /// are [`Terminal::Unknown`].
    Terminal(Terminal),
}

impl Place {
    /// The innermost program that could split: a multiplexer, then the
    /// terminal. Orca, named by its own `TERM_PROGRAM`, which a multiplexer
    /// inside it replaces, is not split, whatever it inherited.
    ///
    /// A program started from another one's shell inherits that one's
    /// variables, so only `TERM` and `TERM_PROGRAM`, which most programs set
    /// for the sessions in them, name a place, and where the two disagree
    /// nothing is split. Zellij sets neither and, like GNU screen, keeps the
    /// ones of the terminal it was started in, so nothing is split there
    /// either. A tmux that sets `TERM`, or that `TERM_PROGRAM` names, is the
    /// place whatever else is set, but for a `TERM` of kitty, Alacritty or
    /// foot, which set no `TERM_PROGRAM` and so keep tmux's when started from
    /// its shell. herdr and Rex, whose openers see no tty, are not named
    /// by `TERM_PROGRAM` where one of [`EMULATORS`] is set.
    /// Outside a multiplexer and Orca, `TILES_TERMINAL` names the terminal.
    ///
    /// # Errors
    ///
    /// `TILES_TERMINAL` or `TILES_ROUTE` names nothing Tiles knows.
    pub fn of(env: &dyn Fn(&str) -> Option<String>) -> Result<Self, String> {
        let found = detect::detect(env, None).map_err(|e| e.to_string())?;
        let get = |k: &str| env(k).unwrap_or_default().to_ascii_lowercase();
        let (program, term) = (get("TERM_PROGRAM"), get("TERM"));
        let by_term = named_by_term(&term);
        let unsure = Ok(Self::Terminal(Terminal::Unknown));
        let tmux_term = term.starts_with("tmux");
        let screen_term = term.starts_with("screen");
        let emulated = EMULATORS.into_iter().any(|k| !get(k).is_empty());
        if ["STY", "ZELLIJ"].into_iter().any(|k| !get(k).is_empty()) && !tmux_term {
            return unsure;
        }
        if tmux_term || screen_term && !get("TMUX").is_empty() {
            return Ok(Self::Tmux);
        }
        match found.multiplexer {
            Some(Multiplexer::Tmux)
                if program == "tmux"
                    && !matches!(
                        by_term,
                        Some(Terminal::Kitty | Terminal::Alacritty | Terminal::Foot)
                    ) =>
            {
                return Ok(Self::Tmux);
            }
            Some(Multiplexer::Herdr)
                if (program == "herdr" || program.is_empty())
                    && !screen_term
                    && !emulated
                    && by_term.is_none() =>
            {
                return Ok(Self::Herdr);
            }
            // Left behind by the herdr this program was started from.
            Some(Multiplexer::Herdr) if program != "herdr" && !program.is_empty() => {}
            None => {}
            Some(_) => return unsure,
        }
        if program == "orca" {
            return unsure;
        }
        if !get(detect::ENV_TERMINAL).is_empty() {
            return Ok(Self::Terminal(found.terminal));
        }
        Ok(match (named_by_program(&program), by_term) {
            (Some(Terminal::Rex), None) if emulated => Self::Terminal(Terminal::Unknown),
            (Some(a), Some(b)) if a == b => Self::Terminal(a),
            (Some(a), None) => Self::Terminal(a),
            (None, Some(b)) if program.is_empty() => Self::Terminal(b),
            _ => Self::Terminal(Terminal::Unknown),
        })
    }

    /// The name the user knows it by.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Herdr => "herdr",
            Self::Tmux => "tmux",
            Self::Terminal(Terminal::Kitty) => "kitty",
            Self::Terminal(Terminal::Ghostty) => "Ghostty",
            Self::Terminal(Terminal::Iterm2) => "iTerm2",
            Self::Terminal(Terminal::Wezterm) => "WezTerm",
            Self::Terminal(Terminal::Vscode) => "VS Code",
            Self::Terminal(Terminal::Rex) => "Rex",
            Self::Terminal(Terminal::Warp) => "Warp",
            Self::Terminal(Terminal::AppleTerminal) => "Terminal.app",
            Self::Terminal(_) => "this terminal",
        }
    }

    /// Where its opener puts the pane. kitty splits to the right only in its
    /// splits layout, which Tiles does not switch to.
    #[must_use]
    pub fn beside(self) -> &'static str {
        match self {
            Self::Terminal(Terminal::Kitty) => "in a window beside this one",
            _ => "in a split to the right",
        }
    }

    /// The split the user opens where Tiles opens none.
    #[must_use]
    pub fn by_hand(self) -> &'static str {
        match self {
            Self::Tmux => "a split of the terminal itself, outside tmux,",
            _ => "a split beside this one",
        }
    }
}

/// The terminal a `TERM_PROGRAM` names, in lower case.
fn named_by_program(program: &str) -> Option<Terminal> {
    Some(match program {
        "kitty" => Terminal::Kitty,
        "ghostty" => Terminal::Ghostty,
        "iterm.app" => Terminal::Iterm2,
        "wezterm" => Terminal::Wezterm,
        "rex" => Terminal::Rex,
        "vscode" => Terminal::Vscode,
        "warpterminal" => Terminal::Warp,
        "apple_terminal" => Terminal::AppleTerminal,
        _ => return None,
    })
}

/// The terminal a `TERM` of its own names, in lower case.
fn named_by_term(term: &str) -> Option<Terminal> {
    Some(match term {
        "xterm-kitty" => Terminal::Kitty,
        "xterm-ghostty" | "ghostty" => Terminal::Ghostty,
        "xterm-rex" => Terminal::Rex,
        "wezterm" => Terminal::Wezterm,
        t if t.starts_with("alacritty") => Terminal::Alacritty,
        t if t.starts_with("foot") => Terminal::Foot,
        _ => return None,
    })
}

/// What a command that did not end in time is said to have done: [`Run`]
/// says `<program> did not answer`, and Ghostty's script `Ghostty did not
/// answer: ...` of an Apple event with no reply. Only the command that asks
/// for the split is read for it.
pub const NO_ANSWER: &str = "did not answer";

/// A Ghostty split that was given the pane's command. Ghostty keeps such a
/// split open after its command ends, so the pane in it closes it as it ends
/// ([`close`], ADR-224).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// Ghostty's process id.
    pub ghostty: u32,
    /// Ghostty's id of the split's terminal.
    pub terminal: String,
}

impl Kept {
    /// The split `terminal` of the Ghostty that is process `ghostty`; none
    /// where either could not be what Ghostty gave: a process id of 0, or an
    /// id that is empty, long, or holds anything but ASCII letters, digits
    /// and `-`.
    #[must_use]
    pub fn new(ghostty: u32, terminal: &str) -> Option<Self> {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        (ghostty != 0
            && !terminal.is_empty()
            && terminal.len() <= GHOSTTY_ID_MAX
            && terminal.chars().all(plain))
        .then(|| Self {
            ghostty,
            terminal: terminal.to_string(),
        })
    }
}

/// Asks Ghostty to close the split `kept`, with nothing asked of the user
/// first: what the pane in it does as it ends.
///
/// # Errors
///
/// One line: Ghostty refused, did not answer, or could not be asked.
pub fn close(kept: &Kept, run: &Run<'_>) -> Result<(), String> {
    let owner = kept.ghostty.to_string();
    let said = run(&Cmd::new(
        OSASCRIPT,
        &[
            "-l",
            "JavaScript",
            "-e",
            GHOSTTY,
            &owner,
            "close",
            &kept.terminal,
        ],
    ))?;
    match said.trim() {
        "ok" => Ok(()),
        _ => Err("Ghostty did not close the split".into()),
    }
}

/// How opening ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// A split runs the command.
    Split,
    /// A split runs the command and stays open when it ends, until the pane
    /// in it closes it: the pane is told which split it is in.
    Kept(Kept),
    /// The terminal did not answer in time, so a split may have opened all
    /// the same: iTerm2 opens one behind a sheet of its own and answers
    /// late. Only the pane, once it starts, says that it did.
    Unanswered,
    /// Nothing was split, for this reason; the user runs the command.
    ByHand(String),
}

/// Why an opener split nothing.
enum Unsplit {
    /// The command that asks for the split did not answer in time.
    Unanswered,
    /// Nothing was split, for this reason.
    Why(String),
}

impl From<String> for Unsplit {
    fn from(why: String) -> Self {
        Self::Why(why)
    }
}

impl From<&str> for Unsplit {
    fn from(why: &str) -> Self {
        Self::Why(why.into())
    }
}

/// What the command that asks for the split said: one that did not answer
/// may have split all the same.
fn asked(said: Result<String, String>) -> Result<String, Unsplit> {
    said.map_err(|why| {
        if why.contains(NO_ANSWER) {
            Unsplit::Unanswered
        } else {
            Unsplit::Why(why)
        }
    })
}

/// Why Tiles does not split a terminal it has an opener for, but whose split
/// was not seen working live (ADR-197).
pub const NOT_SEEN: &str = "Tiles does not open a split in it by itself yet";

/// Opens a split to the right of this session running `start`, or says why
/// the user has to. Only herdr, kitty, Ghostty (1.3 and newer, on macOS),
/// iTerm2 and Rex are split, whose splits were seen working live (ADR-197
/// and its amendment of 29 December 2026): `WezTerm` has an opener that is
/// tested as built but was not seen live, so it gets the command, and
/// nothing is run for it, `ps` included. `pid` is this process, whose
/// ancestors' ttys tell the panes of Ghostty and iTerm2 apart.
pub fn open(
    place: Place,
    start: &Start,
    env: &dyn Fn(&str) -> Option<String>,
    run: &Run<'_>,
    pid: u32,
) -> Opened {
    match place {
        Place::Terminal(Terminal::Wezterm) => Opened::ByHand(NOT_SEEN.into()),
        _ => split(place, start, env, run, pid),
    }
}

/// What [`open`] does at any place, its allow-list aside: each opener as
/// built. `pid` is this process, whose ancestors' ttys tell the panes of
/// `WezTerm`, Ghostty and iTerm2 apart.
fn split(
    place: Place,
    start: &Start,
    env: &dyn Fn(&str) -> Option<String>,
    run: &Run<'_>,
    pid: u32,
) -> Opened {
    let words = &start.words();
    let Some(line) = shell::line(words) else {
        return Opened::ByHand("the command cannot be typed safely".into());
    };
    let get = |k: &str| env(k).filter(|v| !v.is_empty());
    let need = |k: &str| get(k).ok_or_else(|| format!("{k} is not set"));
    let done = match place {
        Place::Herdr => herdr(&get, &need, &line, run),
        Place::Tmux => Err(
            "tmux shows no pictures, so the pane would stay blank in any split or window of it"
                .into(),
        ),
        Place::Terminal(Terminal::Rex) => need("REX_BLOCK")
            .map_err(Unsplit::Why)
            .and_then(|block| asked(run(&rex(get("REX_BIN_DIR").as_deref(), &block, words))))
            .map(drop),
        Place::Terminal(Terminal::Wezterm) => need("WEZTERM_PANE")
            .map_err(Unsplit::Why)
            .and_then(|pane| wezterm(&pane, words, run, pid)),
        Place::Terminal(Terminal::Kitty) => kitty(&get, &need, words, run),
        Place::Terminal(Terminal::Iterm2) => iterm2(&line, run, pid),
        Place::Terminal(Terminal::Ghostty) => match ghostty(&get, start, run, pid) {
            Ok(Some(kept)) => return Opened::Kept(kept),
            Ok(None) => Ok(()),
            Err(why) => Err(why),
        },
        Place::Terminal(Terminal::Vscode) => Err(
            "VS Code has no command that splits its terminal; the split button in the terminal \
             panel does"
                .into(),
        ),
        Place::Terminal(Terminal::Unknown) if get("TMUX").is_some() => Err(
            "it has no command that splits it. If this session is in tmux, the pane would stay \
             blank there, so the split has to be one outside tmux"
                .into(),
        ),
        Place::Terminal(_) => Err("it has no command that splits it".into()),
    };
    match done {
        Ok(()) => Opened::Split,
        Err(Unsplit::Unanswered) => Opened::Unanswered,
        Err(Unsplit::Why(why)) => Opened::ByHand(why),
    }
}

/// `exec <line>`: a shell that runs it becomes the pane, so no shell is left
/// in the split when the pane ends.
fn exec(line: &str) -> String {
    format!("exec {line}")
}

fn rex(bin: Option<&str>, block: &str, words: &[String]) -> Cmd {
    let program = bin.map_or_else(
        || "rex".to_string(),
        |dir| format!("{}/rex", dir.trim_end_matches('/')),
    );
    Cmd::new(
        program,
        &["split", "--block", block, "--split", "right", "--"],
    )
    .then(words)
}

/// A `wezterm cli` command, which starts no server where none answers.
fn wezterm_cli(args: &[&str]) -> Cmd {
    Cmd::new("wezterm", &[&["cli", "--no-auto-start"], args].concat())
}

fn wezterm(pane: &str, words: &[String], run: &Run<'_>, pid: u32) -> Result<(), Unsplit> {
    let said = run(&wezterm_cli(&["list", "--format", "json"]))?;
    let panes: Vec<serde_json::Value> = serde_json::from_str(&said).unwrap_or_default();
    let tty = panes
        .iter()
        .find(|p| {
            p["pane_id"]
                .as_u64()
                .is_some_and(|id| id.to_string() == pane)
        })
        .and_then(|p| p["tty_name"].as_str());
    let above = Above::of(run, pid);
    if !tty.is_some_and(|tty| above.ttys().contains(&tty)) {
        return Err(above
            .why("the WezTerm pane in WEZTERM_PANE is not the one this session is in")
            .into());
    }
    asked(run(&wezterm_cli(&[
        "split-pane",
        "--pane-id",
        pane,
        "--right",
        "--",
    ])
    .then(words)))?;
    // The split takes the focus; give it back to the agent.
    let _ = run(&wezterm_cli(&["activate-pane", "--pane-id", pane]));
    Ok(())
}

/// kitty's remote control over its socket only: without one, `kitten @`
/// would write to the terminal the harness draws on. Only this session's own
/// window: without one, kitty would launch in whichever tab is active, and
/// beside whichever window is active in it. A kitty too old for `--next-to`
/// (0.32 is one) says so, and is asked again without it: it then splits the
/// active window of this session's tab.
fn kitty(
    get: &dyn Fn(&str) -> Option<String>,
    need: &dyn Fn(&str) -> Result<String, String>,
    words: &[String],
    run: &Run<'_>,
) -> Result<(), Unsplit> {
    let socket = get("KITTY_LISTEN_ON")
        .filter(|s| !s.starts_with("fd:"))
        .ok_or(
            "kitty's remote control is off; allow_remote_control socket-only and listen_on \
             unix:/tmp/kitty in kitty.conf turn it on after a restart",
        )?;
    let own = need("KITTY_WINDOW_ID")?;
    let window = format!("window_id:{own}");
    let base = ["@", "--to", &socket, "launch", "--match", &window];
    let launch = |args: &[&str]| {
        Cmd::new("kitten", args)
            .then(&["--location=vsplit", "--keep-focus", "--"].map(String::from))
            .then(words)
    };
    match run(&launch(
        &[&base[..], &["--next-to", &format!("id:{own}")]].concat(),
    )) {
        Err(why) if why.contains("Unknown option: --next-to") => asked(run(&launch(&base))),
        done => asked(done),
    }
    .map(drop)
}

fn herdr(
    get: &dyn Fn(&str) -> Option<String>,
    need: &dyn Fn(&str) -> Result<String, String>,
    line: &str,
    run: &Run<'_>,
) -> Result<(), Unsplit> {
    let pane = need("HERDR_PANE_ID")?;
    let bin = get("HERDR_BIN_PATH").unwrap_or_else(|| "herdr".into());
    let said = asked(run(&Cmd::new(
        bin.clone(),
        &[
            "pane",
            "split",
            "--pane",
            &pane,
            "--direction",
            "right",
            "--no-focus",
        ],
    )))?;
    let opened = serde_json::from_str::<serde_json::Value>(&said)
        .ok()
        .and_then(|v| Some(v.pointer("/result/pane/pane_id")?.as_str()?.to_string()))
        .filter(|id| herdr_id(id) && *id != pane)
        .ok_or("herdr opened a split but did not say which, so it stays empty; close it")?;
    run(&Cmd::new(
        bin.clone(),
        &["pane", "run", &opened, &exec(line)],
    ))
    .map(drop)
    .map_err(|why| {
        let _ = run(&Cmd::new(bin, &["pane", "close", &opened]));
        Unsplit::Why(why)
    })
}

/// Whether `id` reads as a herdr pane id, such as `w3:p2`.
fn herdr_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-".contains(&b))
}

/// One process above this one: its tty, and its command.
struct Ancestor {
    pid: u32,
    tty: Option<String>,
    command: String,
}

/// Whether `command` is `tiles run`, whose wrapper gives the harness a tty
/// of its own inside the terminal's.
fn is_wrapper(command: &str) -> bool {
    let mut words = command.split_whitespace();
    words.next().and_then(|w| w.rsplit('/').next()) == Some("tiles") && words.next() == Some("run")
}

/// This process and its ancestors, as `ps` lists them.
struct Above {
    /// Nearest first.
    chain: Vec<Ancestor>,
    /// Why the list ends before the first process, when it does.
    failed: Option<String>,
}

impl Above {
    /// `pid` and its ancestors.
    fn of(run: &Run<'_>, pid: u32) -> Self {
        let mut chain = Vec::new();
        let mut at = pid;
        while chain.len() < MAX_ANCESTORS && at > 1 {
            match ancestor(run, at) {
                Ok((found, parent)) => {
                    chain.push(found);
                    at = parent;
                }
                Err(e) => {
                    return Self {
                        chain,
                        failed: Some(e),
                    };
                }
            }
        }
        Self {
            chain,
            failed: None,
        }
    }

    /// The ttys this session is on, nearest first: the harness's, and
    /// outside `tiles run`'s wrapper the terminal's own. A terminal started
    /// from a shell keeps that shell's tty, so any other program on another
    /// tty ends the list.
    fn ttys(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for a in &self.chain {
            let Some(tty) = a.tty.as_deref() else {
                continue;
            };
            if out.last() == Some(&tty) {
                continue;
            }
            if !out.is_empty() && !is_wrapper(&a.command) {
                break;
            }
            out.push(tty);
        }
        out
    }

    /// Why this session's pane was not found: `otherwise`, unless the list
    /// it was looked for in is not whole.
    fn why(&self, otherwise: &str) -> String {
        self.failed.as_ref().map_or_else(
            || otherwise.to_string(),
            |e| format!("which pane this session is in is not known, since {e}"),
        )
    }
}

/// Process `pid` and its parent's id.
fn ancestor(run: &Run<'_>, pid: u32) -> Result<(Ancestor, u32), String> {
    let said = run(&Cmd::new(
        PS,
        &["-ww", "-o", "ppid=,tty=,command=", "-p", &pid.to_string()],
    ))?;
    let mut words = said.trim().splitn(2, char::is_whitespace);
    let parent = words
        .next()
        .and_then(|w| w.parse().ok())
        .ok_or("ps did not list its processes")?;
    let rest = words.next().unwrap_or_default().trim_start();
    let (tty, command) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let found = Ancestor {
        pid,
        tty: (!tty.starts_with('?') && !tty.is_empty()).then(|| format!("/dev/{tty}")),
        command: command.trim_start().to_string(),
    };
    Ok((found, parent))
}

fn iterm2(line: &str, run: &Run<'_>, pid: u32) -> Result<(), Unsplit> {
    let above = Above::of(run, pid);
    let mut words = vec![line.to_string()];
    words.extend(above.ttys().into_iter().map(String::from));
    match asked(run(&Cmd::new(OSASCRIPT, &["-e", ITERM2]).then(&words)))?.trim() {
        "ok" => Ok(()),
        _ => Err(above.why("iTerm2 lists no session on this terminal").into()),
    }
}

/// Whether Ghostty version `v` is `min` or newer.
fn ghostty_at_least(v: &str, min: (u32, u32)) -> bool {
    let mut parts = v.split(['.', '-', '+']).map(|p| p.parse::<u32>().ok());
    matches!((parts.next().flatten(), parts.next().flatten()), (Some(a), Some(b)) if (a, b) >= min)
}

fn ghostty(
    get: &dyn Fn(&str) -> Option<String>,
    start: &Start,
    run: &Run<'_>,
    pid: u32,
) -> Result<Option<Kept>, Unsplit> {
    if !cfg!(target_os = "macos") && !cfg!(test) {
        return Err("Ghostty can be split by a command on macOS only".into());
    }
    let version = get("TERM_PROGRAM")
        .filter(|p| p.eq_ignore_ascii_case("ghostty"))
        .and_then(|_| get("TERM_PROGRAM_VERSION"));
    if let Some(v) = version
        .as_deref()
        .filter(|v| !ghostty_at_least(v, GHOSTTY_MIN))
    {
        return Err(format!(
            "Ghostty {} cannot be split by a command; 1.3 and newer can",
            tiles_term::sanitize::line(v, 20)
        )
        .into());
    }
    // The split's own command, which Ghostty hands to `bash -c` after `exec`
    // in place of a shell of the user's: nothing is typed, echoed or kept in
    // a history (ADR-224). The address and the directories stay in the
    // split's environment, where no shell reads them as words.
    let program = [start.program.as_slice(), &["--linked".to_string()]].concat();
    let command = shell::line(&program).ok_or("the command cannot be typed safely")?;
    let above = Above::of(run, pid);
    let at = above
        .chain
        .iter()
        .position(|a| {
            let program = a.command.split(" -").next().unwrap_or_default().trim_end();
            program.ends_with(".app/Contents/MacOS/ghostty")
        })
        .ok_or_else(|| above.why("this session runs under no Ghostty process"))?;
    let app = above.chain[at].pid;
    let owner = app.to_string();
    let ask = |words: &[&str]| {
        run(
            &Cmd::new(OSASCRIPT, &["-l", "JavaScript", "-e", GHOSTTY, &owner])
                .then(&words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>()),
        )
    };
    let listed = ask(&["list"])?;
    let panes: Vec<(&str, &str)> = listed
        .lines()
        .filter_map(|l| l.trim_end().split_once('\t').or(Some((l.trim(), ""))))
        .filter(|(id, _)| !id.is_empty())
        .collect();
    let mine = above.ttys();
    let direct = !mine.is_empty()
        && above.chain[..at]
            .iter()
            .filter_map(|a| a.tty.as_deref())
            .all(|tty| mine.contains(&tty));
    // The pane Ghostty says is on this session's tty, or the only pane of a
    // Ghostty that reports no ttys, with every tty up to it this session's
    // own; never a guess, which would split a pane the user did not ask from.
    let pane = mine
        .iter()
        .find_map(|tty| panes.iter().find(|(_, on)| on == tty))
        .or(match panes.as_slice() {
            [only] if only.1.is_empty() && direct => Some(only),
            _ => None,
        })
        .ok_or("this Ghostty does not say which of its panes this session is in")?
        .0
        .to_string();
    let here = std::env::current_dir()
        .ok()
        .and_then(|d| d.to_str().map(String::from))
        .unwrap_or_else(|| "/".into());
    let line = format!("{LINE_ENV}={}", start.address);
    let mut split = vec!["split", &pane, &here, &command, &line];
    split.extend(start.vars.iter().map(String::as_str));
    // `ok`, then a tab and the new terminal's id where Ghostty gave it.
    let said = asked(ask(&split))?;
    let mut words = said.trim().split('\t');
    match words.next() {
        Some("ok") => Ok(words.next().and_then(|id| Kept::new(app, id))),
        _ => Err("Ghostty did not open the split".into()),
    }
}

#[cfg(test)]
mod tests;
