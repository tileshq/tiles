//! A saved card's picture for the person (ADR-179): `tiles copy <id>` puts
//! its PNG on the system clipboard, `tiles save <id>` writes it to the
//! Downloads folder, and the card's own copy and save buttons, where cards
//! take a click, run the same code. The picture is the cached PNG the
//! terminal drew, as it is: the same pixels, theme and size, never its
//! entrance frames.
//!
//! Inside a `tiles run` session the commands refuse: the person and the
//! model share the harness's shell there, and a model must neither change
//! the person's clipboard nor put a card's picture outside the cache it is
//! kept out of (ADR-028). The card's buttons, run by the wrapper, are the
//! way inside a session.
//!
//! On macOS the PNG goes on the general pasteboard as `public.png`, through
//! the system's `osascript` (no tool to install). Elsewhere `wl-copy` on
//! Wayland or `xclip` on X11 takes it as `image/png`; with neither, copy
//! names what to install. Never as OSC 52, which carries text only.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{self, Painter};

/// The environment, as a lookup.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What the person asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Put the PNG on the clipboard.
    Copy,
    /// Write the PNG to the Downloads folder.
    Save,
}

impl Action {
    /// The command's name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Action::Copy => "copy",
            Action::Save => "save",
        }
    }
}

/// A saved card's picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// The card's id.
    pub id: String,
    /// Its PNG in the cache.
    pub path: PathBuf,
    /// The dashboard's title, or the card titles joined.
    pub title: String,
}

/// What an action did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// What the command prints: the full path of a saved file.
    pub said: String,
    /// The few words the card shows for a moment: `Copied`, or `Saved to`
    /// and the path with the home folder as `~`.
    pub short: String,
}

/// Puts a PNG on the clipboard: the system's in the product, a stand-in in
/// tests, which never touch the real clipboard.
pub trait Clipboard {
    /// Puts the PNG at `png` on the clipboard.
    ///
    /// # Errors
    ///
    /// When no tool can take it, or the tool fails.
    fn put_png(&self, png: &Path) -> Result<(), String>;
}

/// The system clipboard, found through `env`.
pub struct System<'a> {
    /// The environment the tools are looked up and judged in.
    pub env: Env<'a>,
}

impl Clipboard for System<'_> {
    fn put_png(&self, png: &Path) -> Result<(), String> {
        if cfg!(target_os = "macos") {
            return run(pasteboard_command(png, None), PATIENCE);
        }
        let found = |name: &str| which_in(self.env, name);
        run(linux_command(png, self.env, &found)?, PATIENCE)
    }
}

/// The longest a clipboard tool may take before it is stopped.
const PATIENCE: Duration = Duration::from_secs(5);

/// The macOS script that puts the PNG at `argv[0]` on the general
/// pasteboard, or on the pasteboard named `argv[1]` (a test's own, so no
/// test touches the person's clipboard), as `public.png`.
const PASTEBOARD: &str = r"ObjC.import('AppKit');
function run(argv) {
  const data = $.NSData.dataWithContentsOfFile(argv[0]);
  if (data.isNil()) { throw new Error('cannot read ' + argv[0]); }
  const board = argv.length > 1
    ? $.NSPasteboard.pasteboardWithName(argv[1])
    : $.NSPasteboard.generalPasteboard;
  board.clearContents;
  if (!board.setDataForType(data, 'public.png')) {
    throw new Error('the pasteboard took no PNG');
  }
}";

/// The `osascript` call that runs [`PASTEBOARD`]; the path goes as an
/// argument, never into the script.
fn pasteboard_command(png: &Path, board: Option<&str>) -> Command {
    let mut cmd = Command::new("/usr/bin/osascript");
    cmd.args(["-l", "JavaScript", "-e", PASTEBOARD]).arg(png);
    if let Some(board) = board {
        cmd.arg(board);
    }
    cmd.stdin(Stdio::null());
    cmd
}

/// The command that puts `png` on the clipboard off macOS: `wl-copy` where
/// a Wayland display is set, else `xclip` where an X display is, each only
/// when `found` finds it on `PATH`.
///
/// # Errors
///
/// When there is no display, or no tool for the one there is: the message
/// names what to install and the command that saves the picture instead.
fn linux_command(
    png: &Path,
    env: Env<'_>,
    found: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<Command, String> {
    let set = |k: &str| env(k).is_some_and(|v| !v.is_empty());
    let (wayland, x11) = (set("WAYLAND_DISPLAY"), set("DISPLAY"));
    if wayland && let Some(tool) = found("wl-copy") {
        let file = fs::File::open(png).map_err(|e| format!("cannot read the card: {e}"))?;
        let mut cmd = Command::new(tool);
        cmd.args(["--type", "image/png"]).stdin(file);
        return Ok(cmd);
    }
    if x11 && let Some(tool) = found("xclip") {
        let mut cmd = Command::new(tool);
        cmd.args(["-selection", "clipboard", "-t", "image/png", "-i"])
            .arg(png)
            .stdin(Stdio::null());
        return Ok(cmd);
    }
    Err(match (wayland, x11) {
        (false, false) => "no desktop to copy to here (neither WAYLAND_DISPLAY nor DISPLAY \
                           is set); tiles save saves the picture instead"
            .to_string(),
        (true, _) => "copying a picture needs wl-copy, from the wl-clipboard package (or \
                      xclip under XWayland); install it, or use tiles save instead"
            .to_string(),
        (false, true) => {
            "copying a picture needs xclip; install it, or use tiles save instead".to_string()
        }
    })
}

/// Where `name` is on the `PATH` that `env` gives.
fn which_in(env: Env<'_>, name: &str) -> Option<PathBuf> {
    let paths = env("PATH")?;
    std::env::split_paths(&paths)
        .map(|d| d.join(name))
        .find(|p| p.is_file())
}

/// Runs a clipboard tool, with no output kept: `wl-copy` and `xclip` leave
/// a process behind that serves the picture, and it must hold no pipe of
/// ours. A tool still running after `patience` is stopped by its own pid.
fn run(mut cmd: Command, patience: Duration) -> Result<(), String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let name = Path::new(&program)
        .file_name()
        .map_or(program.clone(), |n| n.to_string_lossy().into_owned());
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start {name}: {e}"))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("{name} could not copy the card ({status})")),
            Ok(None) if start.elapsed() >= patience => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{name} did not finish within {} s",
                    patience.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("cannot follow {name}: {e}")),
        }
    }
}

/// Whether `env` is a `tiles run` session's: its harness and every shell
/// in it, the model's included, have `TILES_RUN`, and its chart server has
/// `TILES_DRAW`.
#[must_use]
pub fn in_session(env: Env<'_>) -> bool {
    ["TILES_RUN", "TILES_DRAW"]
        .iter()
        .any(|k| env(k).is_some_and(|v| !v.is_empty()))
}

/// Why `tiles copy` or `tiles save` does nothing inside a session.
#[must_use]
pub fn session_refusal(action: Action) -> String {
    let what = match action {
        Action::Copy => "change your clipboard",
        Action::Save => "put a card's picture where it can read it",
    };
    format!(
        "tiles {} does nothing inside a tiles run session, so the model there cannot {what}; \
         run it in a terminal tab of your own, or use the button on the card where cards \
         take a click",
        action.name()
    )
}

/// Saved card `id`'s picture as it was drawn: [`card::shown`] in the theme
/// it was drawn in, so the cached PNG itself, or in `unknown` for a card
/// saved with no theme. `painter` draws only when that PNG is gone.
///
/// # Errors
///
/// When `id` is no card id, or the cache holds no such card.
pub fn find(
    id: &str,
    cache: &Cache,
    painter: &dyn Painter,
    unknown: card::Theme,
) -> Result<Picture, String> {
    let id = id.trim();
    let drawn_in = tiles_term::block::is_card_id(id)
        .then(|| cache.read_meta(id))
        .flatten()
        .and_then(|m| m.get("theme")?.as_str().and_then(card::Theme::from_name));
    let shown = card::shown(id, painter, cache, drawn_in.unwrap_or(unknown))?;
    Ok(Picture {
        id: shown.id,
        path: shown.path,
        title: shown.title,
    })
}

/// Copies or saves `picture`, with the clipboard `clipboard` and the
/// Downloads folder [`downloads`] finds in `env`.
///
/// # Errors
///
/// When the clipboard refuses, or the file cannot be written.
pub fn act(
    action: Action,
    picture: &Picture,
    env: Env<'_>,
    clipboard: &dyn Clipboard,
) -> Result<Done, String> {
    let over_ssh = ["SSH_CONNECTION", "SSH_TTY"]
        .iter()
        .any(|k| env(k).is_some_and(|v| !v.is_empty()));
    match action {
        Action::Copy => {
            clipboard.put_png(&picture.path)?;
            let mut said = format!("Copied card {}'s picture to the clipboard.", picture.id);
            if over_ssh {
                said.push_str(
                    "\nThis shell is over ssh: it is the clipboard of the computer Tiles \
                     runs on, not the one in front of you.",
                );
            }
            Ok(Done {
                said,
                short: "Copied".to_string(),
            })
        }
        Action::Save => {
            let dir = downloads(env).ok_or("no HOME to find the Downloads folder in")?;
            let path = save(picture, &dir)?;
            let shown = tiles_term::sanitize::line(&path.display().to_string(), 600);
            let mut said = format!("Saved card {} to {shown}", picture.id);
            if over_ssh {
                said.push_str(
                    "\nThis shell is over ssh: the file is on the computer Tiles runs on.",
                );
            }
            Ok(Done {
                said,
                short: format!("Saved to {}", tilde(&path, env)),
            })
        }
    }
}

/// `path` with the home folder written `~`.
fn tilde(path: &Path, env: Env<'_>) -> String {
    let shown = |p: &Path| tiles_term::sanitize::line(&p.display().to_string(), 600);
    match env("HOME").filter(|h| !h.is_empty()) {
        Some(home) => match path.strip_prefix(&home) {
            Ok(rest) => format!("~/{}", shown(rest)),
            Err(_) => shown(path),
        },
        None => shown(path),
    }
}

/// The Downloads folder: `~/Downloads` on macOS; elsewhere the folder
/// `XDG_DOWNLOAD_DIR` names, in the environment or in `user-dirs.dirs`,
/// else `~/Downloads`.
#[must_use]
pub fn downloads(env: Env<'_>) -> Option<PathBuf> {
    let home = PathBuf::from(env("HOME").filter(|h| !h.is_empty())?);
    if cfg!(target_os = "macos") {
        return Some(home.join("Downloads"));
    }
    let named = env("XDG_DOWNLOAD_DIR")
        .filter(|d| !d.is_empty())
        .or_else(|| {
            let config = env("XDG_CONFIG_HOME")
                .filter(|d| !d.is_empty())
                .map_or_else(|| home.join(".config"), PathBuf::from);
            let dirs = fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
            dirs.lines().find_map(|l| {
                let value = l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
                Some(value.trim_matches('"').to_string())
            })
        });
    let named = named.and_then(|d| {
        let d = match d.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(d),
        };
        // `$HOME/` alone turns the folder off, and a relative one means
        // nothing.
        (d.is_absolute() && d != home).then_some(d)
    });
    Some(named.unwrap_or_else(|| home.join("Downloads")))
}

/// The most characters of the title a file name keeps.
const TITLE_CHARS: usize = 60;

/// The file name for `title` and `id`, the `n`th of that name: `title`
/// lower-cased, every run of characters that are not letters or digits
/// one `-`, at most [`TITLE_CHARS`] of it, then `-<id>`, then `-<n>` from
/// the second on, then `.png`. A title with no letter or digit is `card`.
#[must_use]
pub fn file_name(title: &str, id: &str, n: u32) -> String {
    let mut stem = String::new();
    for word in title.split(|c: char| !c.is_alphanumeric()) {
        if word.is_empty() {
            continue;
        }
        if !stem.is_empty() {
            stem.push('-');
        }
        stem.extend(word.chars().flat_map(char::to_lowercase));
    }
    let stem: String = stem.chars().take(TITLE_CHARS).collect();
    let stem = stem.trim_end_matches('-');
    let stem = if stem.is_empty() { "card" } else { stem };
    if n > 1 {
        format!("{stem}-{id}-{n}.png")
    } else {
        format!("{stem}-{id}.png")
    }
}

/// The most files of one name [`save`] tries before it gives up.
const MOST_OF_A_NAME: u32 = 999;

/// Writes `picture` into `dir`, made when missing, as [`file_name`], never
/// over a file already there: the second of a name gets `-2`, then `-3`.
///
/// # Errors
///
/// When the picture cannot be read, or no file can be made in `dir`.
pub fn save(picture: &Picture, dir: &Path) -> Result<PathBuf, String> {
    let bytes = fs::read(&picture.path).map_err(|e| format!("cannot read the card: {e}"))?;
    fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    for n in 1..=MOST_OF_A_NAME {
        let path = dir.join(file_name(&picture.title, &picture.id, n));
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot write {}: {e}", path.display())),
        };
        if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&path);
            return Err(format!("cannot write {}: {e}", path.display()));
        }
        return Ok(path);
    }
    Err(format!(
        "{MOST_OF_A_NAME} files in {} already have this card's name",
        dir.display()
    ))
}

/// `tiles copy <id>` and `tiles save <id>`: refused inside a session
/// ([`in_session`]), else the card found in the cache and copied or saved.
///
/// # Errors
///
/// Inside a session, for a bad or unknown id, and when the action fails.
pub fn main(action: Action, id: &str) -> Result<String, String> {
    let env = crate::serve::env;
    if in_session(&env) {
        return Err(session_refusal(action));
    }
    let cache = crate::serve::open_cache()?;
    let painter = card::EnginePainter::new()?;
    let picture = find(id, &cache, &painter, crate::serve::look().theme)?;
    act(action, &picture, &env, &System { env: &env }).map(|d| d.said)
}

#[cfg(test)]
mod tests;
