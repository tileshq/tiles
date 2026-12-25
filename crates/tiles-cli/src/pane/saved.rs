//! A dashboard saved as a file (ADR-198): `tiles pane <call> --save <file>`
//! writes it, owner-only, when the pane starts and again when it ends with
//! what was focused and hidden; `tiles pane <file>` opens it again. The
//! format and its strict reader are [`tiles_intent::document`]: no fetched
//! row, host, path or token reaches the file.

use std::fmt::Write as _;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use tiles_intent::document::{self, Document, PlacedView};
use tiles_intent::one_line;

use super::board::Selection;
use super::state::State;

/// The mode a saved dashboard is written with: its owner alone reads it.
pub const MODE: u32 = 0o600;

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

/// A dashboard the pane saves to a file.
pub struct Saving {
    path: PathBuf,
    doc: Document,
}

impl Saving {
    /// Makes the document for `json`, the call the pane draws, or keeps
    /// `opened` when the pane opened a saved dashboard, so its id and its
    /// cards' ids stay; refuses to write over a file that is not a saved
    /// dashboard; and writes it with the view `state` holds.
    pub fn start(
        path: &Path,
        json: &str,
        opened: Option<&Document>,
        state: &State,
    ) -> Result<Self, String> {
        let doc = match opened {
            Some(doc) => doc.clone(),
            None => Document::from_call(json, &new_id()?)
                .map_err(|e| format!("cannot save the dashboard: {e}"))?,
        };
        refuse_other(path)?;
        let mut saving = Self {
            path: path.to_path_buf(),
            doc,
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
        crate::write_atomic_mode(&self.path, text.as_bytes(), MODE)
    }

    /// The file it saves to.
    pub fn path(&self) -> &Path {
        &self.path
    }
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

    use super::{Saving, is_document, new_id, state_of, view_of};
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
        let saving = Saving::start(&path, &fixture(), None, &state).unwrap();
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
        let e = Saving::start(&call, &fixture(), None, &State::default())
            .err()
            .unwrap();
        assert!(e.contains("is not a dashboard Tiles saved"), "{e}");
        assert_eq!(std::fs::read_to_string(&call).unwrap(), fixture());
        let e = Saving::start(&dir, &fixture(), None, &State::default())
            .err()
            .unwrap();
        assert!(e.contains("it is a folder"), "{e}");

        // A saved dashboard is saved again in place.
        let board = dir.join("board.json");
        drop(Saving::start(&board, &fixture(), None, &State::default()).unwrap());
        let first = Document::read(&std::fs::read_to_string(&board).unwrap()).unwrap();
        let state = State {
            focus: Some(Selection {
                card: 3,
                column: "region".into(),
                value: "Germany".into(),
            }),
            ..State::default()
        };
        let mut again = Saving::start(&board, "", Some(&first), &State::default()).unwrap();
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
}
