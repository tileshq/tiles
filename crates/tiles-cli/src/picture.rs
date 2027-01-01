//! A saved card's picture for the person (ADR-217): `tiles copy [id]` puts
//! its PNG on the system clipboard and `tiles save [id]` writes it to the
//! Downloads folder; with no id each takes the most recent card. The Copy
//! and Download buttons of `tiles open`'s window on macOS run these same
//! commands. The picture is the cached PNG the terminal drew, as it is: the
//! same pixels, theme and size, never its entrance frames.
//!
//! Inside a `tiles run` session the model runs them too, but only when the
//! person asks it to copy or save a chart: the chart result says so in one
//! sentence ([`tiles_mcp::card`]'s result). With no id there, the most
//! recent card is the session's own (`TILES_SESSION`). A card drawn from
//! fetched rows ([`card::needs_its_session`]) shows values the result keeps
//! from the model (ADR-028), so there it is neither copied nor saved.
//!
//! On macOS the PNG goes on the general pasteboard as `public.png`, through
//! the system's `osascript` (no tool to install). Elsewhere copy points to
//! `tiles save`. Never as OSC 52, which carries text only.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{self, Painter};

/// The environment, as a lookup.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What `tiles copy` or `tiles save` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Put the PNG on the clipboard.
    Copy,
    /// Write the PNG to the Downloads folder.
    Save,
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

/// The system clipboard: the macOS general pasteboard.
pub struct System;

impl Clipboard for System {
    fn put_png(&self, png: &Path) -> Result<(), String> {
        if !cfg!(target_os = "macos") {
            return Err(
                "copying a picture works on macOS only; tiles save saves it to Downloads instead"
                    .to_string(),
            );
        }
        run(pasteboard_command(png, None), PATIENCE)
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

/// Runs a clipboard tool, with no output kept. A tool still running after
/// `patience` is stopped by its own pid.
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
    let meta = tiles_term::block::is_card_id(id)
        .then(|| cache.read_meta(id))
        .flatten();
    let drawn_in = meta
        .as_ref()
        .and_then(|m| m.get("theme")?.as_str().and_then(card::Theme::from_name));
    if drawn_in.is_none() && card::needs_its_session(cache, id) {
        let path = cache.card_path(id);
        if path.is_file() {
            return Ok(Picture {
                id: id.to_string(),
                path,
                title: meta
                    .as_ref()
                    .and_then(|m| m.get("title"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
            });
        }
    }
    let shown = card::shown(id, painter, cache, drawn_in.unwrap_or(unknown))?;
    Ok(Picture {
        id: shown.id,
        path: shown.path,
        title: shown.title,
    })
}

/// Copies or saves `picture`, with the clipboard `clipboard` and the
/// Downloads folder [`downloads`] finds in `env`, and returns the one line
/// the command prints.
///
/// # Errors
///
/// When the clipboard refuses, or the file cannot be written.
pub fn act(
    action: Action,
    picture: &Picture,
    env: Env<'_>,
    clipboard: &dyn Clipboard,
) -> Result<String, String> {
    match action {
        Action::Copy => {
            clipboard.put_png(&picture.path)?;
            Ok(format!(
                "Copied card {}'s picture to the clipboard.",
                picture.id
            ))
        }
        Action::Save => {
            let dir = downloads(env).ok_or("no HOME to find the Downloads folder in")?;
            let path = save(picture, &dir)?;
            let shown = tiles_term::sanitize::line(&path.display().to_string(), 600);
            Ok(format!("Saved card {} to {shown}", picture.id))
        }
    }
}

/// Whether `action` may take card `id` here: everywhere, but inside a
/// `tiles run` session (`TILES_RUN` or `TILES_DRAW` set in `env`), where
/// the model runs it, not for a card drawn from fetched rows
/// ([`card::needs_its_session`]), whose values the result keeps from the
/// model (ADR-028).
///
/// # Errors
///
/// For such a card inside a session: one line saying where to run it.
pub fn allowed(action: Action, id: &str, cache: &Cache, env: Env<'_>) -> Result<(), String> {
    let in_session = env("TILES_RUN").is_some() || env("TILES_DRAW").is_some();
    let id = id.trim();
    if !in_session || !card::needs_its_session(cache, id) {
        return Ok(());
    }
    let command = match action {
        Action::Copy => "copy",
        Action::Save => "save",
    };
    Err(format!(
        "card {id} shows values fetched from Omni, a warehouse or a file, which stay out of \
         the model's reach, so run tiles {command} {id} in your own terminal"
    ))
}

/// The card `tiles copy` or `tiles save` acts on: `id` when given, else
/// the most recent card ([`Cache::newest_card`]): the newest of the
/// `tiles run` session `TILES_SESSION` names in `env`, which a model's
/// shell in that session has, else the newest in the cache.
///
/// # Errors
///
/// When no id is given and there is no card to take.
pub fn which(id: Option<&str>, cache: &Cache, env: Env<'_>) -> Result<String, String> {
    if let Some(id) = id {
        return Ok(id.to_string());
    }
    let session = tiles_mcp::session_from_env(env);
    cache.newest_card(session).ok_or_else(|| {
        if session.is_some() {
            "no card drawn in this tiles run session yet".to_string()
        } else {
            "no card saved yet; ask for a chart first".to_string()
        }
    })
}

/// The Downloads folder: `~/Downloads`.
#[must_use]
pub fn downloads(env: Env<'_>) -> Option<PathBuf> {
    let home = PathBuf::from(env("HOME").filter(|h| !h.is_empty())?);
    Some(home.join("Downloads"))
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

/// Card `id`, found in `cache` ([`find`], drawn by `painter` only when its
/// PNG is gone, in `unknown` for a card saved with no theme), copied or
/// saved ([`act`]): what `tiles copy <id>` and `tiles save <id>` do after
/// their id and session checks, and what a card's Copy and Download
/// buttons in the chat run (ADR-245), which are the person's own, as their
/// command in their own terminal is. The one line to tell.
///
/// # Errors
///
/// For a bad or unknown id, and when the action fails.
pub fn take(
    action: Action,
    id: &str,
    cache: &Cache,
    painter: &dyn Painter,
    unknown: card::Theme,
    env: Env<'_>,
    clipboard: &dyn Clipboard,
) -> Result<String, String> {
    let picture = find(id, cache, painter, unknown)?;
    act(action, &picture, env, clipboard)
}

/// `tiles copy [id]` and `tiles save [id]`: the card [`which`] names, when
/// [`allowed`] here, found in the cache ([`find`]) and copied or saved
/// ([`act`]).
///
/// # Errors
///
/// For a bad or unknown id, with no card to take, for a card the model may
/// not take, and when the action fails.
pub fn main(action: Action, id: Option<&str>) -> Result<String, String> {
    let env = crate::serve::env;
    let cache = crate::serve::open_cache()?;
    let id = which(id, &cache, &env)?;
    allowed(action, &id, &cache, &env)?;
    let painter = card::EnginePainter::new()?;
    take(
        action,
        &id,
        &cache,
        &painter,
        crate::serve::look().theme,
        &env,
        &System,
    )
}

#[cfg(test)]
mod tests;
