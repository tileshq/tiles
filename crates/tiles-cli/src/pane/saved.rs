//! A dashboard saved as a file (ADR-198): `tiles pane <call> --save <file>`
//! writes it, owner-only, when the pane starts and again when it ends with
//! what was focused and hidden; `w` in the pane asks for a name and writes
//! `<name>.tiles` in the working folder; `tiles pane <file>` and
//! `tiles pane <name>` open it again. The format and its strict reader are
//! [`tiles_intent::document`]: no fetched row, host, path or token reaches
//! the file.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use tiles_intent::document::{self, Document, PlacedView};
use tiles_intent::one_line;

use super::board::Selection;
use super::own::Own;
use super::state::State;

/// The mode a saved dashboard is written with: its owner alone reads it.
pub const MODE: u32 = 0o600;
/// The ending of a dashboard saved under a name: `<name>.tiles` in the
/// working folder, where a project keeps its dashboards.
pub const ENDING: &str = ".tiles";
/// Longest name of a saved dashboard, in characters.
pub const MAX_NAME_CHARS: usize = 64;
/// What a name may hold, as the status line says it.
pub const NAME_RULE: &str = "a name is letters, digits, - and _, 64 at most";

/// Whether `c` may stand in a saved dashboard's name.
fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_'
}

/// Whether `name` can name a saved dashboard: 1 to [`MAX_NAME_CHARS`]
/// letters, digits, `-` and `_`, not starting with `-`. It holds no `/` and
/// no `.`, so a name is never a path out of the working folder.
pub fn is_name(name: &str) -> bool {
    (1..=MAX_NAME_CHARS).contains(&name.chars().count())
        && !name.starts_with('-')
        && name.chars().all(is_name_char)
}

/// The file a dashboard named `name` is saved as in `folder`.
pub fn file_of(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}{ENDING}"))
}

/// The name `path` is saved under in `folder`, when it is that folder's
/// `<name>.tiles`.
pub fn name_of(folder: &Path, path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.strip_suffix(ENDING)?;
    if !is_name(name) {
        return None;
    }
    let there = std::fs::canonicalize(file_of(folder, name)).ok()?;
    (std::fs::canonicalize(path).ok()? == there).then(|| name.to_string())
}

/// Whether `text` is a saved dashboard rather than a chart call: an object
/// whose `kind` is text that starts `tiles-`, which no chart call holds.
/// Any such kind is then read strictly, so an unknown one is refused.
pub fn is_document(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|v| v.get("kind")?.as_str().map(|k| k.starts_with("tiles-")))
        .unwrap_or(false)
}

/// The pane's state for a saved view on a call of `cards` cards.
pub fn state_of(view: &PlacedView, cards: usize) -> State {
    State {
        focus: view.focus.as_ref().filter(|(card, ..)| *card < cards).map(
            |(card, column, value)| Selection {
                card: *card,
                column: column.clone(),
                value: value.clone(),
            },
        ),
        hidden: view
            .hidden
            .iter()
            .filter(|(card, names)| **card < cards && !names.is_empty())
            .map(|(card, names)| (*card, names.clone()))
            .collect(),
        ..State::default()
    }
}

/// What of the pane's state a file may keep: the focus and the hidden
/// series. A sort and a drill are left out: a drill holds fetched rows.
pub fn view_of(state: &State) -> PlacedView {
    PlacedView {
        focus: state
            .focus
            .as_ref()
            .map(|s| (s.card, s.column.clone(), s.value.clone())),
        hidden: state.hidden.clone(),
    }
}

/// Today, as a saved dashboard holds it: the day in UTC.
fn today() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    document::day_of(now)
}

/// The dashboard of call `json`, first saved today (ADR-198).
fn new_doc(json: &str) -> Result<Document, String> {
    let mut doc = Document::from_call(json, &new_id()?)
        .map_err(|e| format!("cannot save the dashboard: {e}"))?;
    doc.saved = Some(today());
    Ok(doc)
}

/// What the day `doc` was saved dates (ADR-198): a title says what its
/// rows showed, and the rows of a card with a query are asked for again at
/// every open, so those titles are from that day. `None` where every
/// card's rows are in the file.
pub fn dated(doc: &Document) -> Option<String> {
    let when = doc.saved.as_deref().map_or_else(
        || "when it was saved".to_string(),
        |day| format!("on {day}"),
    );
    match doc.dated_titles() {
        0 => None,
        1 => Some(format!("1 title says what its rows showed {when}")),
        n => Some(format!("{n} titles say what their rows showed {when}")),
    }
}

/// A dashboard the pane saves to a file.
pub struct Saving {
    path: PathBuf,
    doc: Document,
    /// Where each save is noted as this machine's own.
    own: Own,
}

impl Saving {
    /// Makes the document for `json`, the call the pane draws, or keeps
    /// `opened` when the pane opened a saved dashboard, so its id, the day
    /// it was first saved and its cards' ids stay; refuses to write over a
    /// file that is not a saved dashboard; and writes it with the view
    /// `state` holds.
    pub fn start(
        path: &Path,
        json: &str,
        opened: Option<&Document>,
        state: &State,
        own: &Own,
    ) -> Result<Self, String> {
        let doc = match opened {
            Some(doc) => doc.clone(),
            None => new_doc(json)?,
        };
        refuse_other(path)?;
        let mut saving = Self {
            path: path.to_path_buf(),
            doc,
            own: own.clone(),
        };
        saving.write(state)?;
        Ok(saving)
    }

    /// Writes the document with the view `state` holds.
    pub fn write(&mut self, state: &State) -> Result<(), String> {
        self.doc.set_view(&view_of(state));
        let text = self.doc.to_json();
        if text.len() > document::MAX_DOCUMENT_BYTES {
            return Err(format!(
                "cannot save the dashboard: it is over the {} byte limit of a dashboard file; \
                 send fewer rows",
                document::MAX_DOCUMENT_BYTES
            ));
        }
        crate::write_atomic_mode(&self.path, text.as_bytes(), MODE)?;
        // Noted as saved here, so opening it does not ask first. Where
        // the note cannot be kept the dashboard is saved all the same, and
        // opening it asks.
        let _ = self.own.saved(&text, &self.doc.id);
        Ok(())
    }

    /// The file it saves to.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The dashboard it saves.
    pub fn doc(&self) -> &Document {
        &self.doc
    }
}

/// A name being typed after `w`, for the dashboard `doc`.
struct Prompt {
    name: String,
    /// The name is the one offered and no key or paste has changed it yet:
    /// pasted text then takes its place.
    offered: bool,
    doc: Document,
    /// Enter writes over another dashboard saved under this name.
    replaces: bool,
}

/// What the pane keeps to save the dashboard on screen under a name
/// (ADR-198): `w` asks for the name, Enter writes `<name>.tiles` in the
/// working folder, readable by its owner alone.
pub struct Keep {
    /// The chart call the cards on screen were read from.
    json: String,
    /// The saved dashboard they are, once opened from its file or saved:
    /// its id and its cards' ids stay on the next save.
    doc: Option<Document>,
    /// The name it was opened by or last saved under, which `w` offers.
    name: Option<String>,
    /// Where named dashboards are: the working folder.
    folder: PathBuf,
    prompt: Option<Prompt>,
    /// Where each save is noted as this machine's own.
    own: Own,
    /// The files saved under a name, in the order first saved.
    written: Vec<PathBuf>,
}

impl Keep {
    /// For the cards of call `json`, which are saved dashboard `doc` under
    /// `name` where the pane opened one, with names kept in `folder`.
    pub fn new(json: String, doc: Option<Document>, name: Option<String>, folder: PathBuf) -> Self {
        Self {
            json,
            doc,
            name,
            folder,
            prompt: None,
            own: Own::default(),
            written: Vec::new(),
        }
    }

    /// Notes each save in `own` as this machine's.
    #[must_use]
    pub fn noting(mut self, own: Own) -> Self {
        self.own = own;
        self
    }

    /// The saved dashboard the cards on screen are, where they are one.
    pub fn doc(&self) -> Option<&Document> {
        self.doc.as_ref()
    }

    /// The files saved under a name so far, in the order first saved.
    pub fn written(&self) -> &[PathBuf] {
        &self.written
    }

    /// The cards of another call, `json`, took the pane: they are no saved
    /// dashboard yet, and a name being typed was for the cards before.
    pub fn shows(&mut self, json: String) {
        self.json = json;
        self.doc = None;
        self.name = None;
        self.prompt = None;
    }

    /// The name being typed, while one is.
    pub fn typing(&self) -> Option<&str> {
        self.prompt.as_ref().map(|p| p.name.as_str())
    }

    /// Starts asking for a name, offering the one the dashboard has.
    ///
    /// # Errors
    ///
    /// Why the cards on screen cannot be saved, such as a card that reads
    /// its rows from a file.
    pub fn ask(&mut self) -> Result<(), String> {
        let doc = match &self.doc {
            Some(doc) => doc.clone(),
            None => new_doc(&self.json)?,
        };
        self.prompt = Some(Prompt {
            name: self.name.clone().unwrap_or_default(),
            offered: self.name.is_some(),
            doc,
            replaces: false,
        });
        Ok(())
    }

    /// Adds `c` to the name being typed; `false` where a name cannot hold
    /// it or is full.
    pub fn push(&mut self, c: char) -> bool {
        let Some(prompt) = &mut self.prompt else {
            return false;
        };
        prompt.replaces = false;
        let fits = prompt.name.chars().count() < MAX_NAME_CHARS;
        let leads = prompt.name.is_empty() && c == '-';
        if !fits || leads || !is_name_char(c) {
            return false;
        }
        prompt.name.push(c);
        prompt.offered = false;
        true
    }

    /// Puts pasted `text` into the name being typed, whole or not at all:
    /// in place of an offered name no key or paste has changed yet, else
    /// after what is typed. Line ends at its end are no part of it.
    /// `false`, with the name as it was, where the name would then hold a
    /// character it cannot, start with `-` or be too long, and for a paste
    /// the terminal sent `cut` short, whose end is not known.
    pub fn paste(&mut self, text: &str, cut: bool) -> bool {
        let Some(prompt) = &mut self.prompt else {
            return false;
        };
        prompt.replaces = false;
        let text = text.trim_end_matches(['\r', '\n']);
        if text.is_empty() && !cut {
            return true;
        }
        let before = if prompt.offered { "" } else { &prompt.name };
        let name = format!("{before}{text}");
        if cut || !is_name(&name) {
            return false;
        }
        prompt.name = name;
        prompt.offered = false;
        true
    }

    /// Takes the last character off the name being typed.
    pub fn pop(&mut self) {
        if let Some(prompt) = &mut self.prompt {
            prompt.replaces = false;
            prompt.offered = false;
            prompt.name.pop();
        }
    }

    /// Stops asking, and saves nothing.
    pub fn cancel(&mut self) {
        self.prompt = None;
    }

    /// Saves the dashboard under the name typed, with the view `state`
    /// holds, and stops asking; returns what the status line says of it,
    /// and its short form: the name, how to open it again, and the titles
    /// the day it was saved dates ([`dated`]).
    ///
    /// # Errors
    ///
    /// Why nothing was written, the name still being asked for: it is no
    /// name, another dashboard is saved under it and Enter was not pressed
    /// again, a file that is no saved dashboard is there, or the file
    /// cannot be written.
    pub fn save(&mut self, state: &State) -> Result<(String, String), String> {
        let Some(prompt) = &mut self.prompt else {
            return Err("no name is being typed".into());
        };
        if !is_name(&prompt.name) {
            return Err(NAME_RULE.into());
        }
        let path = file_of(&self.folder, &prompt.name);
        if !prompt.replaces && holds_another(&path, &prompt.doc)? {
            prompt.replaces = true;
            return Err(format!(
                "{} is another dashboard saved here; Enter again replaces it, Esc keeps it",
                prompt.name
            ));
        }
        let mut saving = Saving {
            path,
            doc: prompt.doc.clone(),
            own: self.own.clone(),
        };
        saving.write(state)?;
        if !self.written.contains(&saving.path) {
            self.written.push(saving.path.clone());
        }
        let name = std::mem::take(&mut prompt.name);
        self.prompt = None;
        let short = format!("saved as {name}");
        let mut said = format!("{short}; open it again with tiles pane {name}");
        if let Some(dated) = dated(&saving.doc) {
            said = format!("{said}. {dated}");
        }
        self.doc = Some(saving.doc);
        self.name = Some(name);
        Ok((said, short))
    }
}

/// Whether the file at `path` is a saved dashboard other than `doc`, by
/// its id.
///
/// # Errors
///
/// `path` is there and is no saved dashboard, which is never written over.
fn holds_another(path: &Path, doc: &Document) -> Result<bool, String> {
    refuse_other(path)?;
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(false);
    };
    let id = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("id")?.as_str().map(str::to_string));
    Ok(id.as_deref() != Some(doc.id.as_str()))
}

/// Refuses `path` when it is there and is not a saved dashboard, so a
/// chart call or any other file is never written over.
fn refuse_other(path: &Path) -> Result<(), String> {
    let shown = || one_line(&path.display().to_string());
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("cannot save to {}: {e}", shown())),
    };
    if meta.is_dir() {
        return Err(format!("cannot save to {}: it is a folder", shown()));
    }
    let mut text = String::new();
    let limit = u64::try_from(document::MAX_DOCUMENT_BYTES).unwrap_or(u64::MAX) + 1;
    let read = std::fs::File::open(path).and_then(|f| f.take(limit).read_to_string(&mut text));
    if read.is_ok() && is_document(&text) {
        return Ok(());
    }
    Err(format!(
        "{} is there and is not a dashboard Tiles saved, so it was left as it is; \
         save to a new file",
        shown()
    ))
}

/// A new document id: 128 random bits in lowercase hex.
fn new_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|e| format!("cannot save the dashboard: no random id: {e}"))?;
    let mut id = String::with_capacity(32);
    for b in bytes {
        let _ = write!(id, "{b:02x}");
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::os::unix::fs::PermissionsExt as _;

    use tiles_intent::document::Document;

    use super::super::own::{Known, Own};
    use super::{
        Keep, MAX_NAME_CHARS, NAME_RULE, Saving, dated, file_of, is_document, is_name, name_of,
        new_id, state_of, view_of,
    };
    use crate::pane::board::Selection;
    use crate::pane::state::State;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-saved-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn fixture() -> String {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/pane/dashboard.json"
        ))
        .unwrap()
    }

    #[test]
    fn a_saved_file_is_mode_0600_and_reads_back() {
        let dir = dir("mode");
        let path = dir.join("board.json");
        let state = State {
            hidden: BTreeMap::from([(6, BTreeSet::from(["Card".to_string()]))]),
            ..State::default()
        };
        let saving = Saving::start(&path, &fixture(), None, &state, &Own::default()).unwrap();
        assert_eq!(saving.path(), path);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{mode:o}");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(is_document(&text));
        let doc = Document::read(&text).unwrap();
        assert_eq!(view_of(&state_of(&doc.placed_view(), 8)), view_of(&state));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_no_saved_dashboard_is_never_written_over() {
        let dir = dir("over");
        let call = dir.join("call.json");
        std::fs::write(&call, fixture()).unwrap();
        let e = Saving::start(&call, &fixture(), None, &State::default(), &Own::default())
            .err()
            .unwrap();
        assert!(e.contains("is not a dashboard Tiles saved"), "{e}");
        assert_eq!(std::fs::read_to_string(&call).unwrap(), fixture());
        let e = Saving::start(&dir, &fixture(), None, &State::default(), &Own::default())
            .err()
            .unwrap();
        assert!(e.contains("it is a folder"), "{e}");

        // A saved dashboard is saved again in place.
        let board = dir.join("board.json");
        drop(Saving::start(&board, &fixture(), None, &State::default(), &Own::default()).unwrap());
        let first = Document::read(&std::fs::read_to_string(&board).unwrap()).unwrap();
        let state = State {
            focus: Some(Selection {
                card: 3,
                column: "region".into(),
                value: "Germany".into(),
            }),
            ..State::default()
        };
        let mut again =
            Saving::start(&board, "", Some(&first), &State::default(), &Own::default()).unwrap();
        again.write(&state).unwrap();
        let second = Document::read(&std::fs::read_to_string(&board).unwrap()).unwrap();
        assert_eq!(second.id, first.id, "the id is kept");
        assert_eq!(second.cards, first.cards);
        assert_eq!(
            second.placed_view().focus,
            Some((3, "region".into(), "Germany".into()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sort_and_a_drill_are_never_saved_and_ids_are_random() {
        let state = State {
            sorts: BTreeMap::from([(4, crate::pane::state::Order::Desc)]),
            ..State::default()
        };
        assert!(view_of(&state).focus.is_none() && view_of(&state).hidden.is_empty());
        let (a, b) = (new_id().unwrap(), new_id().unwrap());
        assert!(tiles_intent::document::is_document_id(&a), "{a}");
        assert_ne!(a, b);
        assert!(
            !is_document(&fixture()),
            "a chart call is no saved dashboard"
        );
        assert!(!is_document(r#"{"kind":"rank"}"#));
        assert!(is_document(r#"{"kind":"tiles-board"}"#));
    }

    /// What Enter does with `name` typed after `w`.
    fn save_as(keep: &mut Keep, name: &str) -> Result<(String, String), String> {
        keep.ask().unwrap();
        while keep.typing().is_some_and(|n| !n.is_empty()) {
            keep.pop();
        }
        for c in name.chars() {
            assert!(keep.push(c), "{c:?} of {name}");
        }
        keep.save(&State::default())
    }

    // ADR-198: a name is letters, digits, `-` and `_`, so it is never a
    // path out of the working folder or a flag.
    #[test]
    fn a_name_is_letters_digits_dash_and_underscore() {
        for name in ["weekly", "q3-board_2", "\u{dc}bersicht", "a"] {
            assert!(is_name(name), "{name}");
        }
        let long = "n".repeat(65);
        for name in ["", "-x", "a/b", "a.b", "..", "a b", "~", long.as_str()] {
            assert!(!is_name(name), "{name}");
        }
        let mut keep = Keep::new(fixture(), None, None, dir("chars"));
        keep.ask().unwrap();
        assert_eq!(keep.typing(), Some(""));
        for c in ['-', '/', '.', ' ', '\n', '\u{1b}'] {
            assert!(!keep.push(c), "{c:?}");
        }
        assert_eq!(keep.typing(), Some(""));
        assert_eq!(keep.save(&State::default()), Err(NAME_RULE.to_string()));
        assert!(keep.typing().is_some(), "the name is still asked for");
        keep.cancel();
        assert_eq!(keep.typing(), None);
    }

    // ADR-198: pasted text goes into the name whole or not at all, in place
    // of an offered name nothing has changed yet and after one a key or a
    // paste has; line ends at its end are no part of it; and a paste, taken
    // or not, makes the next Enter ask again before another is replaced.
    #[test]
    fn pasted_text_goes_into_a_name_whole_or_not_at_all() {
        let dir = dir("pasted");
        let mut keep = Keep::new(fixture(), None, None, dir.clone());
        save_as(&mut keep, "monday").unwrap();
        let mut other = Keep::new(fixture(), None, None, dir.clone());
        save_as(&mut other, "weekly").unwrap();

        // Over the offered name, as it came.
        keep.ask().unwrap();
        assert_eq!(keep.typing(), Some("monday"));
        assert!(keep.paste("weekly", false));
        assert_eq!(keep.typing(), Some("weekly"));
        // No longer the one offered: the next paste goes after it.
        assert!(keep.paste("-2\r\n", false));
        assert_eq!(keep.typing(), Some("weekly-2"));
        keep.cancel();

        // A key that changed the offered name: a paste goes after it.
        for change in ["push", "pop"] {
            keep.ask().unwrap();
            let typed = if change == "push" {
                assert!(keep.push('s'));
                "mondays"
            } else {
                keep.pop();
                "monda"
            };
            assert!(keep.paste("x", false), "{change}");
            assert_eq!(keep.typing(), Some(format!("{typed}x").as_str()));
            keep.cancel();
        }

        // What a name cannot hold changes nothing, and the name is still
        // the one offered: neither a refused key nor a refused paste, nor
        // one of line ends alone, changed it.
        keep.ask().unwrap();
        assert!(!keep.push('/'));
        let long = "n".repeat(MAX_NAME_CHARS + 1);
        for text in ["week 1", "a\nb", "-x", "a/b", "", "\u{fffd}", long.as_str()] {
            let cut = text.is_empty();
            assert!(!keep.paste(text, cut), "{text:?}");
            assert_eq!(keep.typing(), Some("monday"), "{text:?}");
        }
        assert!(keep.paste("\r\n", false), "line ends alone are nothing");
        assert_eq!(keep.typing(), Some("monday"));
        // A paste the terminal cut short is refused, whatever is left of it.
        assert!(!keep.paste("weekly", true));
        assert!(!keep.paste("weekly\n\n", true));
        assert_eq!(keep.typing(), Some("monday"));
        assert!(keep.paste("weekly\n", false));
        assert_eq!(keep.typing(), Some("weekly"));

        // Typed after a name, a paste may fill it and not pass its length.
        keep.cancel();
        keep.ask().unwrap();
        keep.pop();
        assert!(!keep.paste(&"n".repeat(MAX_NAME_CHARS - 4), false));
        assert!(keep.paste(&"n".repeat(MAX_NAME_CHARS - 5), false));
        assert_eq!(
            keep.typing().map(|n| n.chars().count()),
            Some(MAX_NAME_CHARS)
        );
        keep.cancel();

        // Another dashboard is saved as weekly: Enter asks, and after a
        // paste, taken or refused, it asks again before it replaces.
        keep.ask().unwrap();
        assert!(keep.paste("weekly", false));
        let asked = keep.save(&State::default()).unwrap_err();
        assert!(asked.contains("weekly is another dashboard"), "{asked}");
        for (text, taken) in [("a b", false), ("\n", true)] {
            assert_eq!(keep.paste(text, false), taken, "{text:?}");
            assert_eq!(keep.typing(), Some("weekly"));
            let asked = keep.save(&State::default()).unwrap_err();
            assert!(asked.contains("weekly is another dashboard"), "{asked}");
        }
        keep.save(&State::default()).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: `w` and a name write `<name>.tiles` in the working folder,
    // its owner's alone; the name is offered again and the id stays; another
    // dashboard under that name is replaced only on a second Enter; a file
    // that is no saved dashboard is never written over.
    #[test]
    fn a_dashboard_is_saved_under_a_name_and_another_is_not_replaced_unasked() {
        let dir = dir("named");
        let mut keep = Keep::new(fixture(), None, None, dir.clone());
        let (said, short) = save_as(&mut keep, "monday").unwrap();
        assert_eq!(short, "saved as monday");
        assert_eq!(
            said,
            "saved as monday; open it again with tiles pane monday"
        );
        assert_eq!(keep.typing(), None);
        let file = file_of(&dir, "monday");
        assert_eq!(file, dir.join("monday.tiles"));
        let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{mode:o}");
        let first = Document::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(name_of(&dir, &file).as_deref(), Some("monday"));
        assert_eq!(name_of(&dir, &dir.join("gone.tiles")), None);

        // Saved again: the name is offered, and the dashboard keeps its id.
        keep.ask().unwrap();
        assert_eq!(keep.typing(), Some("monday"));
        let hidden = State {
            hidden: BTreeMap::from([(6, BTreeSet::from(["Card".to_string()]))]),
            ..State::default()
        };
        keep.save(&hidden).unwrap();
        let again = Document::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(again.id, first.id);
        assert_eq!(
            view_of(&state_of(&again.placed_view(), 8)),
            view_of(&hidden)
        );

        // Another dashboard under the same name waits for a second Enter.
        let mut other = Keep::new(fixture(), None, None, dir.clone());
        let asked = save_as(&mut other, "monday").unwrap_err();
        assert!(
            asked.contains("monday is another dashboard saved here"),
            "{asked}"
        );
        assert_eq!(other.typing(), Some("monday"));
        let kept = Document::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(kept.id, first.id, "nothing was written");
        // A change to the name asks again; the same name twice replaces it.
        assert!(other.push('s'));
        other.pop();
        assert!(other.save(&State::default()).is_err());
        other.save(&State::default()).unwrap();
        let replaced = Document::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_ne!(replaced.id, first.id);

        // A file that is no saved dashboard is left as it is.
        std::fs::write(dir.join("notes.tiles"), "my notes").unwrap();
        let refused = save_as(&mut other, "notes").unwrap_err();
        assert!(
            refused.contains("is not a dashboard Tiles saved"),
            "{refused}"
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("notes.tiles")).unwrap(),
            "my notes"
        );

        // The cards of another call are no saved dashboard yet.
        other.shows(fixture());
        other.ask().unwrap();
        assert_eq!(other.typing(), Some(""), "no name is offered");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: a card that reads a file names a path, so `w` says the
    // dashboard cannot be saved and asks for no name.
    #[test]
    fn a_dashboard_with_a_file_card_is_asked_no_name() {
        let call = r#"{"v":1,"form":"column","title":"Germany places the most orders",
            "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
            "data":{"file":{"path":"orders.csv"}}}"#;
        let mut keep = Keep::new(call.into(), None, None, dir("file-card"));
        let refused = keep.ask().unwrap_err();
        assert!(refused.contains("cannot be saved"), "{refused}");
        assert_eq!(keep.typing(), None);
    }

    /// A card whose rows Omni is asked for, beside one with typed rows.
    const FETCHED: &str = r#"{"v":1,"form":"column","title":"July was the busiest month",
        "claim":{"kind":"rank","tone":"good"},
        "fields":{"x":"orders.created_at[month]","y":"orders.count"},
        "data":{"omni":{"topic":"orders",
            "fields":["orders.created_at[month]","orders.count"],"limit":6}},
        "row":[{"form":"column","title":"Germany places the most orders",
            "claim":{"kind":"rank","tone":"good"},"fields":{"x":"region","y":"orders"},
            "data":{"rows":[{"region":"Germany","orders":5},{"region":"France","orders":3}]}}]}"#;

    // ADR-198: a save dates the dashboard, and says which titles the day
    // dates: those over rows asked for again at every open. The day is the
    // first save's and stays on every save after.
    #[test]
    fn a_save_dates_the_titles_over_rows_asked_for_again() {
        let dir = dir("dated");
        let mut keep = Keep::new(FETCHED.into(), None, None, dir.clone());
        let (said, short) = save_as(&mut keep, "orders").unwrap();
        let file = file_of(&dir, "orders");
        let doc = Document::read(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let day = doc.saved.clone().expect("a day");
        assert!(tiles_intent::document::is_day(&day), "{day}");
        assert_eq!(
            said,
            format!(
                "saved as orders; open it again with tiles pane orders. 1 title says what its \
                 rows showed on {day}"
            )
        );
        assert_eq!(short, "saved as orders");
        assert_eq!(
            dated(&doc),
            Some(format!("1 title says what its rows showed on {day}"))
        );

        // A dashboard saved on another day keeps that day, by name and by
        // `--save`.
        let mut old = doc;
        old.saved = Some("2026-01-05".into());
        let mut keep = Keep::new(old.to_call(), Some(old.clone()), None, dir.clone());
        let (said, _) = save_as(&mut keep, "january").unwrap();
        assert!(said.ends_with("showed on 2026-01-05"), "{said}");
        let path = dir.join("copy.json");
        let none = Own::default();
        let saving =
            Saving::start(&path, &old.to_call(), Some(&old), &State::default(), &none).unwrap();
        assert_eq!(saving.doc().saved.as_deref(), Some("2026-01-05"));
        for path in [file_of(&dir, "january"), path] {
            let back = Document::read(&std::fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(back.saved.as_deref(), Some("2026-01-05"));
        }

        // One no save dated says so; rows the file holds date no title.
        old.saved = None;
        assert_eq!(
            dated(&old).as_deref(),
            Some("1 title says what its rows showed when it was saved")
        );
        let typed = Saving::start(
            &dir.join("typed.json"),
            &fixture(),
            None,
            &State::default(),
            &none,
        )
        .unwrap();
        assert!(tiles_intent::document::is_day(
            typed.doc().saved.as_deref().unwrap()
        ));
        assert_eq!(dated(typed.doc()), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ADR-198: every save is noted as this machine's own, with the bytes
    // it wrote, so opening the file does not ask first; and a save under a
    // name is listed for the lines printed when the pane ends.
    #[test]
    fn every_save_is_noted_as_saved_on_this_machine() {
        let dir = dir("noted");
        let own = Own::at(Some(dir.join("state").join("saved-dashboards")));
        let noted = |path: &std::path::Path| {
            let text = std::fs::read_to_string(path).unwrap();
            let doc = Document::read(&text).unwrap();
            own.knows(&text, &doc.id)
        };
        let board = dir.join("board.json");
        let mut saving = Saving::start(&board, FETCHED, None, &State::default(), &own).unwrap();
        assert_eq!(noted(&board), Known::Saved);
        // Written again with what was hidden: those bytes are noted too.
        let before = std::fs::read_to_string(&board).unwrap();
        let hidden = State {
            hidden: BTreeMap::from([(1, BTreeSet::from(["France".to_string()]))]),
            ..State::default()
        };
        saving.write(&hidden).unwrap();
        assert_ne!(std::fs::read_to_string(&board).unwrap(), before);
        assert_eq!(noted(&board), Known::Saved);

        let mut keep = Keep::new(FETCHED.into(), None, None, dir.clone()).noting(own.clone());
        assert_eq!(keep.written().len(), 0);
        save_as(&mut keep, "orders").unwrap();
        save_as(&mut keep, "orders").unwrap();
        save_as(&mut keep, "weekly").unwrap();
        assert_eq!(noted(&file_of(&dir, "orders")), Known::Saved);
        assert_eq!(
            keep.written(),
            [file_of(&dir, "orders"), file_of(&dir, "weekly")]
        );
        // With nowhere to note it, the dashboard is saved all the same.
        let other = dir.join("other.json");
        drop(Saving::start(&other, FETCHED, None, &State::default(), &Own::default()).unwrap());
        assert_eq!(noted(&other), Known::Elsewhere);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
