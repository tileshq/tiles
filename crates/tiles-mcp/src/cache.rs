//! The per-user card cache (ADR-005, ADR-009): owner-only, refused when another
//! user owns it, and written through a temporary file renamed into place so a
//! planted symlink is never followed and a reader never sees half a PNG. Rows
//! fetched from Omni never reach it: the process that fetched them holds them
//! in memory for its own cards (ADR-027).

use std::collections::VecDeque;
use std::fs::{self, TryLockError};
use std::io::{self, Write as _};
use std::os::unix::fs::{
    DirBuilderExt as _, MetadataExt as _, OpenOptionsExt as _, PermissionsExt as _,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use tiles_intent::source::Table;

use crate::failure::Failure;

/// The environment variable that moves the cache.
pub const ENV_CACHE_DIR: &str = "TILES_CACHE_DIR";
/// Most cards kept; older ones are removed as new ones are written.
pub const KEEP_CARDS: usize = 300;
/// Most temporary files a save writes when they are removed under it.
const TRIES: usize = 16;

/// The cache directory Tiles uses by default: `$TILES_CACHE_DIR`, else
/// `~/Library/Caches/tiles` on macOS, else `$XDG_CACHE_HOME/tiles` or
/// `~/.cache/tiles`.
#[must_use]
pub fn default_dir(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = set(ENV_CACHE_DIR) {
        return Some(dir);
    }
    let home = set("HOME")?;
    if cfg!(target_os = "macos") {
        return Some(home.join("Library/Caches/tiles"));
    }
    Some(set("XDG_CACHE_HOME").map_or_else(|| home.join(".cache/tiles"), |x| x.join("tiles")))
}

/// Largest geometry or call file read back: the intent's payload limit
/// with room to spare, since a call file written before ADR-027 also held
/// the rows fetched for it.
const MAX_JSON_BYTES: u64 = 8 * 1024 * 1024;

fn read_json(path: &Path) -> Option<serde_json::Value> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_JSON_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// What a file in the cards directory is to [`Cache::clear`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CardFile {
    /// `<id>.png`.
    Card,
    /// `<id>.json`, `<id>.call.json`, `<id>-anim-NN.png`, or `<id>.fit.json`
    /// and `<id>.fit.png` ([`Cache::fit_ask_path`]).
    Beside,
    /// A write's `.<id>.<pid>-<n>.tmp`, or one it left behind.
    Temporary,
}

fn card_file(name: &str) -> Option<CardFile> {
    if let Some(tmp) = name.strip_prefix('.') {
        let (id, rest) = tmp.split_at_checked(6)?;
        let write = rest
            .strip_suffix(".tmp")
            .is_some_and(|r| r.starts_with('.'));
        return (tiles_term::block::is_card_id(id) && write).then_some(CardFile::Temporary);
    }
    let (id, rest) = name.split_at_checked(6)?;
    if !tiles_term::block::is_card_id(id) {
        return None;
    }
    let frame = rest
        .strip_prefix("-anim-")
        .and_then(|r| r.strip_suffix(".png"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    match rest {
        ".png" => Some(CardFile::Card),
        ".json" | ".call.json" | ".fit.json" | ".fit.png" => Some(CardFile::Beside),
        _ => frame.then_some(CardFile::Beside),
    }
}

/// How many cards are saved in the cards directory `cards`: each `<id>.png`,
/// as [`Cache::clear`] counts them, not their entrance frames or any other
/// file; 0 when it cannot be listed.
#[must_use]
pub fn saved_cards(cards: &Path) -> usize {
    fs::read_dir(cards).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .and_then(card_file)
                    .is_some_and(|k| k == CardFile::Card)
            })
            .count()
    })
}

/// Whether the temporary file at `path` is locked, as the process that
/// writes it keeps it until it is in place. The kernel ends a lock with its
/// process, so a file nobody will finish never is, whatever its name says.
fn being_written(path: &Path) -> bool {
    let plain = path
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_file());
    // Opened to write, which a disk on the network may ask of a lock.
    let file = plain.then(|| fs::OpenOptions::new().write(true).open(path));
    file.and_then(Result::ok)
        .is_some_and(|f| matches!(f.try_lock(), Err(TryLockError::WouldBlock)))
}

/// The rows fetched from Omni for one card, in call order; `None` for a card
/// whose rows the model sent.
pub type Rows = Vec<Option<Table>>;

/// An opened, checked cache directory, and the rows this process fetched
/// from Omni for the cards it drew, which stay in memory (ADR-027).
#[derive(Clone)]
pub struct Cache {
    cards: PathBuf,
    held: Arc<Mutex<VecDeque<(String, Rows)>>>,
}

// Written by hand so a debug print never shows a held row.
impl std::fmt::Debug for Cache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let held = self.held.lock().map_or(0, |h| h.len());
        f.debug_struct("Cache")
            .field("cards", &self.cards)
            .field("held", &held)
            .finish()
    }
}

fn show(p: &Path) -> String {
    tiles_term::sanitize::line(&p.display().to_string(), 200)
}

/// Creates `dir` owner-only if needed, and refuses it when it is a symlink,
/// not a directory, or owned by another user.
fn checked_dir(dir: &Path) -> Result<(), Failure> {
    static PROBES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let refused = |say: &dyn Fn(&str) -> String| Failure::at("the cache", dir, say);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| refused(&|p| format!("cannot create {p}: {e}")))?;
    let meta =
        fs::symlink_metadata(dir).map_err(|e| refused(&|p| format!("cannot read {p}: {e}")))?;
    if !meta.file_type().is_dir() {
        return Err(refused(&|p| format!("{p} is not a plain directory")));
    }
    // A file this process creates carries this process's user id, so it names
    // the owner the directory must have without asking the OS.
    let n = PROBES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let probe = dir.join(format!(".owner-{}-{n}", std::process::id()));
    let _ = fs::remove_file(&probe);
    let mine = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&probe)
        .and_then(|f| f.metadata())
        .map(|m| m.uid());
    let _ = fs::remove_file(&probe);
    let mine = mine.map_err(|e| refused(&|p| format!("cannot write in {p}: {e}")))?;
    if meta.uid() != mine {
        return Err(refused(&|p| {
            format!("{p} belongs to another user; remove it or set {ENV_CACHE_DIR}")
        }));
    }
    if meta.permissions().mode() & 0o077 != 0 {
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .map_err(|e| refused(&|p| format!("cannot make {p} private: {e}")))?;
    }
    Ok(())
}

fn unsaved(path: &Path, e: &std::io::Error) -> Failure {
    Failure::at("the card", path, |p| format!("cannot save {p}: {e}"))
}

impl Cache {
    /// Opens the cache under `dir`, creating `dir/cards` owner-only.
    ///
    /// # Errors
    ///
    /// When either directory cannot be created, is not a plain directory, or
    /// belongs to another user.
    pub fn open(dir: &Path) -> Result<Self, Failure> {
        checked_dir(dir)?;
        let cards = dir.join("cards");
        checked_dir(&cards)?;
        Ok(Self {
            cards,
            held: Arc::default(),
        })
    }

    /// Where card `id`'s PNG lives.
    #[must_use]
    pub fn card_path(&self, id: &str) -> PathBuf {
        self.cards.join(format!("{id}.png"))
    }

    /// Writes card `id`'s PNG and removes the oldest cards past [`KEEP_CARDS`].
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write_card(&self, id: &str, png: &[u8]) -> Result<PathBuf, Failure> {
        let path = self.card_path(id);
        self.write_file(&path, id, png)?;
        self.prune();
        Ok(path)
    }

    /// Writes a new card `id`'s PNG and removes the oldest cards past
    /// [`KEEP_CARDS`]; `None`, writing nothing, when anything already sits
    /// at that card's path. The PNG is linked into place, which never
    /// replaces a file, so a fresh card can never take an older card's id
    /// and repaint that card's blocks in scrollback.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn add_card(&self, id: &str, png: &[u8]) -> Result<Option<PathBuf>, Failure> {
        let path = self.card_path(id);
        let linked = self.place(id, png, |tmp| {
            let linked = fs::hard_link(tmp, &path);
            let _ = fs::remove_file(tmp);
            linked
        });
        match linked {
            Ok(()) => {
                self.prune();
                Ok(Some(path))
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(None),
            Err(e) => Err(unsaved(&path, &e)),
        }
    }

    /// Where frame `n` (from 0) of card `id`'s entrance lives.
    #[must_use]
    pub fn frame_path(&self, id: &str, n: usize) -> PathBuf {
        self.cards.join(format!("{id}-anim-{n:02}.png"))
    }

    /// Writes card `id`'s entrance frames, in order.
    ///
    /// # Errors
    ///
    /// When a file cannot be written.
    pub fn write_frames(&self, id: &str, frames: &[Vec<u8>]) -> Result<(), Failure> {
        for (n, png) in frames.iter().enumerate() {
            self.write_file(&self.frame_path(id, n), id, png)?;
        }
        Ok(())
    }

    /// Where card `id`'s geometry lives: `{"cols", "rows", "title", "frames",
    /// "frame_ms", "session", "theme", "text"}`, which `tiles run` reads to
    /// place the card over its block and play its entrance, or to draw it as
    /// its `text` lines where the terminal shows no picture, and reads again
    /// when the card is drawn in a new theme.
    #[must_use]
    pub fn meta_path(&self, id: &str) -> PathBuf {
        self.cards.join(format!("{id}.json"))
    }

    /// Writes card `id`'s geometry.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write_meta(&self, id: &str, meta: &serde_json::Value) -> Result<(), Failure> {
        self.write_file(&self.meta_path(id), id, meta.to_string().as_bytes())
    }

    /// Card `id`'s geometry, when it can be read.
    #[must_use]
    pub fn read_meta(&self, id: &str) -> Option<serde_json::Value> {
        read_json(&self.meta_path(id))
    }

    /// Where card `id`'s call lives: the tool's arguments, which of its
    /// cards came from Omni and the geometry it was drawn at, so it can be
    /// drawn again in another theme ([`crate::card::redraw`]). It never holds
    /// a row fetched from Omni or a value from one (ADR-027).
    #[must_use]
    pub fn call_path(&self, id: &str) -> PathBuf {
        self.cards.join(format!("{id}.call.json"))
    }

    /// Writes card `id`'s call.
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write_call(&self, id: &str, call: &serde_json::Value) -> Result<(), Failure> {
        self.write_file(&self.call_path(id), id, call.to_string().as_bytes())
    }

    /// Card `id`'s call, when it was saved and can be read.
    #[must_use]
    pub fn read_call(&self, id: &str) -> Option<serde_json::Value> {
        read_json(&self.call_path(id))
    }

    /// Keeps the rows fetched from Omni for card `id` in this process's
    /// memory for as long as the card stays in the cache.
    pub fn hold(&self, id: &str, tables: Rows) {
        let Ok(mut held) = self.held.lock() else {
            return;
        };
        held.retain(|(h, _)| h != id);
        held.push_back((id.to_string(), tables));
        while held.len() > KEEP_CARDS {
            held.pop_front();
        }
    }

    /// The rows this process fetched from Omni for card `id`, when it drew
    /// the card and still holds them.
    #[must_use]
    pub fn held(&self, id: &str) -> Option<Rows> {
        let held = self.held.lock().ok()?;
        held.iter().find(|(h, _)| h == id).map(|(_, t)| t.clone())
    }

    /// Whether this process still holds the rows it fetched from Omni for
    /// card `id`, without copying them.
    #[must_use]
    pub fn holds(&self, id: &str) -> bool {
        self.held
            .lock()
            .is_ok_and(|held| held.iter().any(|(h, _)| h == id))
    }

    /// The cards whose fetched rows this process holds, oldest first.
    #[must_use]
    pub fn held_cards(&self) -> Vec<String> {
        self.held
            .lock()
            .map(|held| held.iter().map(|(id, _)| id.clone()).collect())
            .unwrap_or_default()
    }

    /// Where the wrapper asks the process that holds card `id`'s rows for
    /// a picture of the card as its window now shows it, and where that
    /// process answers ([`crate::card::again`], ADR-227). It holds numbers
    /// only: columns, rows and how many times larger a cell is.
    #[must_use]
    pub fn fit_ask_path(&self, id: &str) -> PathBuf {
        self.cards.join(format!("{id}.fit.json"))
    }

    /// Where the picture asked for at [`Cache::fit_ask_path`] is put.
    #[must_use]
    pub fn fit_path(&self, id: &str) -> PathBuf {
        self.cards.join(format!("{id}.fit.png"))
    }

    /// Writes what is asked or answered at [`Cache::fit_ask_path`].
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write_fit_ask(&self, id: &str, ask: &serde_json::Value) -> Result<(), Failure> {
        self.write_file(&self.fit_ask_path(id), id, ask.to_string().as_bytes())
    }

    /// Writes the picture at [`Cache::fit_path`].
    ///
    /// # Errors
    ///
    /// When the file cannot be written.
    pub fn write_fit(&self, id: &str, png: &[u8]) -> Result<(), Failure> {
        self.write_file(&self.fit_path(id), id, png)
    }

    /// Removes what was asked for card `id` at [`Cache::fit_ask_path`], and
    /// its picture.
    pub fn remove_fit(&self, id: &str) {
        let _ = fs::remove_file(self.fit_ask_path(id));
        let _ = fs::remove_file(self.fit_path(id));
    }

    fn release(&self, id: &str) {
        if let Ok(mut held) = self.held.lock() {
            held.retain(|(h, _)| h != id);
        }
    }

    /// Removes card `id`'s entrance frames.
    pub fn remove_frames(&self, id: &str) {
        for n in 0.. {
            if fs::remove_file(self.frame_path(id, n)).is_err() {
                break;
            }
        }
    }

    /// The cards the `tiles run` session `session` made that can be drawn
    /// again, oldest first.
    #[must_use]
    pub fn session_cards(&self, session: u64) -> Vec<String> {
        let Ok(entries) = fs::read_dir(&self.cards) else {
            return Vec::new();
        };
        let want = format!("{session:016x}");
        let mut cards: Vec<(std::time::SystemTime, String)> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let id = name.strip_suffix(".call.json")?;
                if !tiles_term::block::is_card_id(id) {
                    return None;
                }
                let meta = self.read_meta(id)?;
                (meta.get("session").and_then(serde_json::Value::as_str) == Some(want.as_str()))
                    .then_some(())?;
                Some((e.metadata().ok()?.modified().ok()?, id.to_string()))
            })
            .collect();
        cards.sort();
        cards.into_iter().map(|(_, id)| id).collect()
    }

    /// The most recent card: of every `<id>.png` with its geometry beside
    /// it, the one drawn last, by when its call was saved, which a redraw in
    /// another theme leaves as it was, or by its picture where it has no
    /// call; with `session`, only among the cards that `tiles run` session
    /// made (ADR-217). Entrance frames and files of no card are never one.
    /// Two drawn in the same instant go to the greater id, so the answer is
    /// the same each time.
    #[must_use]
    pub fn newest_card(&self, session: Option<u64>) -> Option<String> {
        let want = session.map(|s| format!("{s:016x}"));
        fs::read_dir(&self.cards)
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                (card_file(&name)? == CardFile::Card).then_some(())?;
                let id = name.strip_suffix(".png")?.to_string();
                let meta = self.read_meta(&id)?;
                if let Some(want) = &want {
                    let made = meta.get("session").and_then(serde_json::Value::as_str);
                    (made == Some(want.as_str())).then_some(())?;
                }
                let png = e.metadata().ok()?.modified().ok()?;
                let drawn = fs::metadata(self.call_path(&id))
                    .and_then(|m| m.modified())
                    .unwrap_or(png);
                Some((drawn, id))
            })
            .max()
            .map(|(_, id)| id)
    }

    /// Removes every card with its geometry, call and entrance frames, and
    /// any temporary file a write left behind, and returns how many cards
    /// went. A temporary file that is still being written stays, so no
    /// card being saved fails for it. The cards directory stays, and so does
    /// `run/`, where a live `tiles run` keeps its add-ons.
    ///
    /// # Errors
    ///
    /// When the cards directory cannot be listed or a file cannot be removed.
    pub fn clear(&self) -> Result<usize, String> {
        let entries = fs::read_dir(&self.cards)
            .map_err(|e| format!("cannot list the cards in {}: {e}", show(&self.cards)))?;
        let mut cards = 0;
        for entry in entries.filter_map(Result::ok) {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            let Some(kind) = card_file(&name) else {
                continue;
            };
            let path = entry.path();
            if kind == CardFile::Temporary && being_written(&path) {
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) if kind == CardFile::Card => cards += 1,
                Ok(()) => {}
                // Another process removed or renamed it since the listing.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot remove {}: {e}", show(&path))),
            }
        }
        if let Ok(mut held) = self.held.lock() {
            held.clear();
        }
        Ok(cards)
    }

    fn write_file(&self, path: &Path, id: &str, bytes: &[u8]) -> Result<(), Failure> {
        self.place(id, bytes, |tmp| {
            fs::rename(tmp, path).inspect_err(|_| {
                let _ = fs::remove_file(tmp);
            })
        })
        .map_err(|e| unsaved(path, &e))
    }

    /// Writes `bytes` to a temporary file and has `put` rename or link it
    /// into place. Its lock is held until then, so a [`Cache::clear`] leaves
    /// it; one removed all the same, in the moment before it is locked or
    /// where a disk has no locks, is written again.
    fn place(
        &self,
        id: &str,
        bytes: &[u8],
        put: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut tries = 1..TRIES;
        loop {
            let (tmp, _locked) = self.write_tmp(id, bytes)?;
            match put(&tmp) {
                Err(e) if e.kind() == io::ErrorKind::NotFound && tries.next().is_some() => {}
                done => return done,
            }
        }
    }

    /// `bytes` in a fresh owner-only temporary file beside the cards, and
    /// that file, locked where the disk has locks.
    fn write_tmp(&self, id: &str, bytes: &[u8]) -> io::Result<(PathBuf, fs::File)> {
        static TMPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = TMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = self
            .cards
            .join(format!(".{id}.{}-{n}.tmp", std::process::id()));
        let _ = fs::remove_file(&tmp);
        let written = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
            .and_then(|mut f| {
                // Never waits: only a clear that is removing this file can
                // hold the lock, and then it is written again.
                let _ = f.try_lock();
                f.write_all(bytes).and_then(|()| f.sync_all())?;
                Ok(f)
            });
        match written {
            Ok(file) => Ok((tmp, file)),
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.cards) else {
            return;
        };
        // A card is `<id>.png`; its entrance frames go with it.
        let card = |p: &Path| {
            p.extension().is_some_and(|x| x == "png")
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(tiles_term::block::is_card_id)
        };
        let mut cards: Vec<(std::time::SystemTime, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter(|e| card(&e.path()))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        if cards.len() <= KEEP_CARDS {
            return;
        }
        cards.sort();
        for (_, path) in &cards[..cards.len() - KEEP_CARDS] {
            let _ = fs::remove_file(path);
            let _ = fs::remove_file(path.with_extension("json"));
            let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let _ = fs::remove_file(self.call_path(id));
            self.remove_frames(id);
            self.remove_fit(id);
            self.release(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::{Cache, KEEP_CARDS, default_dir};

    fn temp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_cache_is_owner_only_and_cards_are_private() {
        let dir = temp("perm");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cache = Cache::open(&dir).unwrap();
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("cards")), 0o700);
        let path = cache.write_card("abc123", b"png").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"png");
        assert_eq!(mode(&path), 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_symlinked_cache_is_refused() {
        let dir = temp("link");
        let real = temp("link-real");
        std::fs::create_dir_all(&real).unwrap();
        std::os::unix::fs::symlink(&real, &dir).unwrap();
        let e = Cache::open(&dir).unwrap_err();
        assert!(e.to_string().contains("not a plain directory"), "{e}");
        let _ = std::fs::remove_file(&dir);
        let _ = std::fs::remove_dir_all(&real);
    }

    #[test]
    fn a_planted_symlink_at_the_card_path_is_replaced_not_followed() {
        let dir = temp("plant");
        let cache = Cache::open(&dir).unwrap();
        let victim = temp("victim");
        std::fs::write(&victim, b"keep").unwrap();
        std::os::unix::fs::symlink(&victim, cache.card_path("abc123")).unwrap();
        cache.write_card("abc123", b"png").unwrap();
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&victim);
    }

    // The security review's F9: a new card written under a taken id
    // replaced the older card, and every block naming it repainted.
    #[test]
    fn a_new_card_never_takes_an_existing_id() {
        let dir = temp("add");
        let cache = Cache::open(&dir).unwrap();
        let path = cache.add_card("abc123", b"first").unwrap().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(cache.add_card("abc123", b"second").unwrap(), None);
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        let victim = temp("add-victim");
        std::os::unix::fs::symlink(&victim, cache.card_path("def456")).unwrap();
        assert_eq!(
            cache.add_card("def456", b"png").unwrap(),
            None,
            "a planted link is a taken id"
        );
        assert!(!victim.exists(), "and is not followed");
        let left: Vec<_> = std::fs::read_dir(dir.join("cards"))
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(left.is_empty(), "no temporary file is left behind");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_cards_are_pruned() {
        let dir = temp("prune");
        let cache = Cache::open(&dir).unwrap();
        for i in 0..KEEP_CARDS + 3 {
            cache.write_card(&format!("{i:06x}"), b"p").unwrap();
            if i == 0 {
                // What was asked of the first card and its picture go with it.
                cache
                    .write_fit_ask("000000", &serde_json::json!({}))
                    .unwrap();
                cache.write_fit("000000", b"p").unwrap();
            }
        }
        let count = std::fs::read_dir(dir.join("cards")).unwrap().count();
        assert_eq!(count, KEEP_CARDS);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frames_sit_beside_their_card_and_go_with_it() {
        let dir = temp("frames");
        let cache = Cache::open(&dir).unwrap();
        cache.write_card("000000", b"p").unwrap();
        cache
            .write_frames("000000", &[b"f0".to_vec(), b"f1".to_vec()])
            .unwrap();
        assert_eq!(
            std::fs::read(dir.join("cards/000000-anim-01.png")).unwrap(),
            b"f1"
        );
        // Frames are not cards: KEEP_CARDS more cards still keep the first
        // until one more arrives.
        for i in 1..KEEP_CARDS {
            cache.write_card(&format!("{i:06x}"), b"p").unwrap();
        }
        assert!(cache.card_path("000000").exists());
        std::thread::sleep(std::time::Duration::from_millis(20));
        cache.write_card("ffffff", b"p").unwrap();
        assert!(!cache.card_path("000000").exists());
        assert!(!cache.frame_path("000000", 0).exists());
        assert!(!cache.frame_path("000000", 1).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_removes_every_card_file_and_nothing_else() {
        let dir = temp("clear");
        let cache = Cache::open(&dir).unwrap();
        for id in ["000001", "000002"] {
            cache.write_card(id, b"p").unwrap();
            cache.write_meta(id, &serde_json::json!({})).unwrap();
            cache.write_call(id, &serde_json::json!({})).unwrap();
        }
        cache.write_frames("000001", &[b"f0".to_vec()]).unwrap();
        cache
            .write_fit_ask("000001", &serde_json::json!({}))
            .unwrap();
        cache.write_fit("000001", b"p").unwrap();
        cache.hold("000001", vec![None]);
        assert!(cache.holds("000001") && !cache.holds("000002"));
        assert_eq!(cache.held_cards(), ["000001"]);
        let cards = dir.join("cards");
        std::fs::write(cards.join(".000002.123-0.tmp"), b"half").unwrap();
        std::fs::write(cards.join("notes.txt"), b"mine").unwrap();
        std::fs::write(cards.join("0000zz.png"), b"not a card id").unwrap();
        std::fs::create_dir_all(dir.join("run/42")).unwrap();
        assert_eq!(super::saved_cards(&cards), 2);
        assert_eq!(cache.clear().unwrap(), 2);
        let mut left: Vec<String> = std::fs::read_dir(&cards)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["0000zz.png", "notes.txt"]);
        assert!(dir.join("run/42").is_dir(), "a live session's add-ons stay");
        assert!(!cache.holds("000001") && cache.held("000001").is_none());
        assert_eq!(cache.clear().unwrap(), 0, "an empty cache clears to zero");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hidden file is a write's temporary file only with both halves of
    /// its name: a card's id and the end of a write. A file with one half
    /// is someone else's, and a clear leaves it.
    #[test]
    fn clear_leaves_a_hidden_file_that_is_not_a_cards_write() {
        let dir = temp("clear-hidden");
        let cache = Cache::open(&dir).unwrap();
        let cards = dir.join("cards");
        let theirs = [".000002.swp", ".0000zz.123-0.tmp"];
        for name in theirs {
            std::fs::write(cards.join(name), b"theirs").unwrap();
        }
        std::fs::write(cards.join(".000002.123-0.tmp"), b"half").unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        let mut left: Vec<String> = std::fs::read_dir(&cards)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, theirs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A saved picture that takes a disk long enough to write that a clear
    /// meets it half written.
    fn slow_picture() -> Vec<u8> {
        vec![7; 4 * 1024 * 1024]
    }

    /// Saves a card as `card::save` does, every file of it.
    fn save(cache: &Cache, id: &str, png: &[u8]) {
        let saved = cache.add_card(id, png).unwrap();
        assert!(saved.is_some(), "{id} is free");
        cache.write_frames(id, &[png.to_vec()]).unwrap();
        cache.write_call(id, &serde_json::json!({})).unwrap();
        cache.write_meta(id, &serde_json::json!({})).unwrap();
    }

    /// Clears `dir` again and again until `saving` is over, then once more;
    /// how many cards the clears counted.
    fn clear_beside(dir: &std::path::Path, saving: impl FnOnce() + Send) -> usize {
        let over = std::sync::atomic::AtomicBool::new(false);
        let cache = Cache::open(dir).unwrap();
        let counted = std::thread::scope(|s| {
            let clears = s.spawn(|| {
                let mut counted = 0;
                while !over.load(std::sync::atomic::Ordering::Relaxed) {
                    counted += cache.clear().unwrap();
                }
                counted
            });
            let saved = s.spawn(saving).join();
            over.store(true, std::sync::atomic::Ordering::Relaxed);
            let counted = clears.join().unwrap();
            saved.unwrap();
            counted
        });
        counted + cache.clear().unwrap()
    }

    // A clear took the temporary file of a card that was being saved, and the
    // card failed with "cannot save the card: No such file or directory".
    #[test]
    fn a_card_saved_while_clears_run_is_saved_and_counted_once() {
        let dir = temp("clear-beside-one");
        let png = slow_picture();
        let counted = clear_beside(&dir, || {
            let cache = Cache::open(&dir).unwrap();
            for i in 0..12 {
                save(&cache, &format!("{i:06x}"), &png);
            }
        });
        assert_eq!(counted, 12);
        assert_eq!(std::fs::read_dir(dir.join("cards")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn six_savers_beside_clears_lose_no_card_and_each_is_counted_once() {
        let dir = temp("clear-beside-six");
        let png = slow_picture();
        let counted = clear_beside(&dir, || {
            std::thread::scope(|s| {
                for w in 0..6 {
                    let (dir, png) = (&dir, &png);
                    s.spawn(move || {
                        let cache = Cache::open(dir).unwrap();
                        for i in 0..4 {
                            save(&cache, &format!("{:06x}", w * 16 + i), png);
                        }
                    });
                }
            });
        });
        assert_eq!(counted, 24);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temporaries(cache: &Cache) -> usize {
        let names = std::fs::read_dir(&cache.cards).unwrap();
        names
            .filter(|e| e.as_ref().unwrap().path().extension() == Some("tmp".as_ref()))
            .count()
    }

    // Every step of one file, with a clear at it and another process's lock
    // told by the file, not by its name.
    #[test]
    fn a_clear_at_each_step_of_a_write_leaves_its_file_to_it() {
        let dir = temp("clear-steps");
        let cache = Cache::open(&dir).unwrap();
        // Made and written.
        let (tmp, file) = cache.write_tmp("abc123", b"png").unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        assert!(tmp.exists(), "a file being written stays");
        // Under a name whose process is gone, as another container's.
        let other = cache.cards.join(".abc123.4294967295-0.tmp");
        std::fs::rename(&tmp, &other).unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        assert!(other.exists());
        // Its process ends. A command another test starts may hold a copy of
        // the file for the moment before it runs.
        drop(file);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while temporaries(&cache) > 0 {
            assert!(std::time::Instant::now() < until, "a dead writer's stays");
            assert_eq!(cache.clear().unwrap(), 0);
        }

        // Before it is put in place, and after, with its temporary name
        // still there.
        let tries = std::cell::Cell::new(0);
        let path = cache.card_path("abc123");
        let put = |tmp: &std::path::Path| {
            tries.set(tries.get() + 1);
            assert_eq!(cache.clear().unwrap(), 0);
            std::fs::hard_link(tmp, &path)?;
            assert_eq!(cache.clear().unwrap(), 1);
            assert!(tmp.exists() && !path.exists());
            std::fs::rename(tmp, &path)
        };
        cache.place("abc123", b"png", put).unwrap();
        assert_eq!(tries.get(), 1, "nothing was written twice");
        assert_eq!(std::fs::read(&path).unwrap(), b"png");
        assert_eq!(cache.clear().unwrap(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A file that stays, or that went by itself, ends no clear.
    #[test]
    fn a_clear_goes_on_past_a_file_that_stays_and_one_that_went() {
        let dir = temp("clear-on");
        let cache = Cache::open(&dir).unwrap();
        let fill = |n: usize| {
            for i in 0..n {
                std::fs::write(cache.card_path(&format!("{i:06x}")), b"p").unwrap();
            }
        };
        fill(120);
        let held: Vec<_> = (0..8)
            .map(|i| cache.write_tmp(&format!("{i:06x}"), b"p").unwrap())
            .collect();
        assert_eq!(cache.clear().unwrap(), 120);
        assert_eq!(temporaries(&cache), held.len());
        for (tmp, _) in &held {
            std::fs::remove_file(tmp).unwrap();
        }
        for round in 0..5 {
            fill(4000);
            let start = std::sync::Barrier::new(2);
            std::thread::scope(|s| {
                s.spawn(|| {
                    start.wait();
                    for i in (0..4000).step_by(2) {
                        let _ = std::fs::remove_file(cache.card_path(&format!("{i:06x}")));
                    }
                });
                start.wait();
                cache.clear().unwrap();
            });
            let left = std::fs::read_dir(&cache.cards).unwrap().count();
            assert_eq!(left, 0, "round {round}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Where a disk has no locks, or a clear came between a file and its lock,
    // the file is removed all the same: it is written again, and a save that
    // loses it every time says what it always said.
    #[test]
    fn a_temporary_file_removed_all_the_same_is_written_again() {
        let dir = temp("clear-again");
        let cache = Cache::open(&dir).unwrap();
        let path = cache.card_path("abc123");
        for lost in [0, 1, 15, 16] {
            let tries = std::cell::Cell::new(0);
            let put = |tmp: &std::path::Path| {
                tries.set(tries.get() + 1);
                if tries.get() <= lost {
                    std::fs::remove_file(tmp).unwrap();
                }
                std::fs::rename(tmp, &path)
            };
            let placed = cache.place("abc123", b"png", put);
            assert_eq!(tries.get(), (lost + 1).min(16));
            if lost < 16 {
                placed.unwrap();
                assert_eq!(std::fs::read(&path).unwrap(), b"png");
            } else {
                let e = super::unsaved(&path, &placed.unwrap_err()).to_string();
                assert!(e.contains("No such file or directory"), "{e}");
            }
            assert_eq!(temporaries(&cache), 0);
        }
        // Any other failure is told at once.
        let tries = std::cell::Cell::new(0);
        let full = |_: &std::path::Path| {
            tries.set(tries.get() + 1);
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        };
        let e = cache.place("abc123", b"png", full).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::StorageFull);
        assert_eq!(tries.get(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_cannot_be_put_in_place_or_removed_is_told() {
        let dir = temp("no-place");
        let cache = Cache::open(&dir).unwrap();
        std::fs::create_dir(cache.card_path("abc123")).unwrap();
        assert!(cache.write_card("abc123", b"png").is_err());
        assert_eq!(cache.add_card("abc123", b"png").unwrap(), None);
        assert_eq!(temporaries(&cache), 0);
        let e = cache.clear().unwrap_err();
        assert!(e.starts_with("cannot remove "), "{e}");
        std::fs::remove_dir_all(&dir).unwrap();
        for e in [
            cache.write_card("abc123", b"png").unwrap_err(),
            cache.add_card("abc123", b"png").unwrap_err(),
        ] {
            let said = e.to_string();
            assert!(said.starts_with("cannot save the card: No such"), "{said}");
        }
    }

    // The picture is in place and its other files are not yet: the card goes
    // and is counted, the rest of it is saved all the same, and the next
    // clear takes that and counts nothing.
    #[test]
    fn a_clear_between_a_picture_and_its_other_files_counts_the_card_once() {
        let dir = temp("clear-between");
        let cache = Cache::open(&dir).unwrap();
        cache.add_card("abc123", b"png").unwrap().unwrap();
        assert_eq!(cache.clear().unwrap(), 1);
        cache.write_frames("abc123", &[b"f0".to_vec()]).unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        cache.write_call("abc123", &serde_json::json!({})).unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        cache.write_meta("abc123", &serde_json::json!({})).unwrap();
        assert_eq!(cache.clear().unwrap(), 0);
        assert_eq!(std::fs::read_dir(dir.join("cards")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Two clears at once both succeed and leave nothing. Their counts add up
    // on Linux; where they may not is macOS, whose cause is not known.
    #[test]
    fn two_clears_at_once_both_succeed_and_leave_nothing() {
        for round in 0..5 {
            let dir = temp(&format!("clears-{round}"));
            let cards = Cache::open(&dir).unwrap().cards;
            for i in 0..400 {
                std::fs::write(cards.join(format!("{i:06x}.png")), b"p").unwrap();
                std::fs::write(cards.join(format!(".{i:06x}.1-0.tmp")), b"p").unwrap();
            }
            let start = std::sync::Barrier::new(2);
            let removed: usize = std::thread::scope(|s| {
                let clears = [(); 2].map(|()| {
                    s.spawn(|| {
                        let cache = Cache::open(&dir).unwrap();
                        start.wait();
                        cache.clear().unwrap()
                    })
                });
                clears.into_iter().map(|c| c.join().unwrap()).sum()
            });
            assert!(removed >= 400, "round {round}: {removed}");
            if cfg!(target_os = "linux") {
                assert_eq!(removed, 400, "round {round}");
            }
            assert_eq!(std::fs::read_dir(&cards).unwrap().count(), 0);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_clear_counts_none_one_many_and_very_many() {
        let dir = temp("clear-counts");
        let cache = Cache::open(&dir).unwrap();
        for n in [0, 1, 120, 20_000] {
            for i in 0..n {
                std::fs::write(cache.card_path(&format!("{i:06x}")), b"p").unwrap();
            }
            assert_eq!(cache.clear().unwrap(), n);
            assert_eq!(std::fs::read_dir(&cache.cards).unwrap().count(), 0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A writer that is gone holds nothing, whatever its name says: a process
    // id that lives again is not its own, and an old file of another machine
    // names a process that was never here.
    #[test]
    fn a_clear_removes_what_a_dead_writer_left_whatever_its_name_says() {
        let dir = temp("clear-left");
        let cache = Cache::open(&dir).unwrap();
        let names = [
            format!(".abc123.{}-7.tmp", std::process::id()),
            ".abc123.1-0.tmp".to_string(),
            ".abc123.4294967295-0.tmp".to_string(),
            ".abc123.host-0.tmp".to_string(),
        ];
        for name in &names {
            std::fs::write(cache.cards.join(name), b"half").unwrap();
        }
        // One a person made unreadable, and a planted link, which is not followed.
        let shut = cache.cards.join(".abc124.1-0.tmp");
        std::fs::write(&shut, b"half").unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
        let mine = dir.join("mine");
        std::fs::write(&mine, b"keep").unwrap();
        let held = std::fs::File::open(&mine).unwrap();
        held.lock().unwrap();
        std::os::unix::fs::symlink(&mine, cache.cards.join(".abc125.1-0.tmp")).unwrap();
        // A pipe, whose other end is not waited for.
        let pipe = cache.cards.join(".abc126.1-0.tmp");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let clear = std::thread::spawn({
            let cache = cache.clone();
            move || cache.clear()
        });
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !clear.is_finished() {
            assert!(std::time::Instant::now() < until, "the clear waits");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(clear.join().unwrap().unwrap(), 0);
        assert_eq!(std::fs::read_dir(&cache.cards).unwrap().count(), 0);
        assert_eq!(std::fs::read(&mine).unwrap(), b"keep");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `tiles copy` and `tiles save` with no id take the most recent card
    /// (ADR-217): the last drawn, in the session when one is named. A card
    /// drawn again in another theme, its picture written over after a newer
    /// card was drawn, is no newer for it.
    #[test]
    fn the_newest_card_is_the_last_written_in_the_session_when_named() {
        let dir = temp("newest");
        let cache = Cache::open(&dir).unwrap();
        assert_eq!(cache.newest_card(None), None, "no card yet");
        let at = std::time::SystemTime::now();
        let age = |path: &std::path::Path, seconds_ago: u64| {
            let when = at - std::time::Duration::from_secs(seconds_ago);
            std::fs::File::options()
                .write(true)
                .open(path)
                .unwrap()
                .set_modified(when)
                .unwrap();
        };
        let card = |id: &str, session: Option<&str>, seconds_ago: u64| {
            let path = cache.write_card(id, b"png").unwrap();
            cache.write_call(id, &serde_json::json!({})).unwrap();
            cache
                .write_meta(
                    id,
                    &serde_json::json!({ "cols": 4, "rows": 1, "session": session }),
                )
                .unwrap();
            age(&path, seconds_ago);
            age(&cache.call_path(id), seconds_ago);
        };
        card("aaaaaa", Some("0000000000000007"), 30);
        card("bbbbbb", Some("0000000000000008"), 20);
        card("cccccc", None, 10);
        assert_eq!(cache.newest_card(None).as_deref(), Some("cccccc"));
        assert_eq!(cache.newest_card(Some(7)).as_deref(), Some("aaaaaa"));
        assert_eq!(cache.newest_card(Some(8)).as_deref(), Some("bbbbbb"));
        assert_eq!(cache.newest_card(Some(9)), None, "a session with none");
        // An entrance frame written later is no card, nor is a picture with
        // no geometry beside it, which is still being saved.
        cache.write_frames("aaaaaa", &[b"frame".to_vec()]).unwrap();
        cache.write_card("dddddd", b"png").unwrap();
        assert_eq!(cache.newest_card(None).as_deref(), Some("cccccc"));
        assert_eq!(cache.newest_card(Some(7)).as_deref(), Some("aaaaaa"));
        // Drawn again in another theme now, the oldest stays the oldest.
        cache.write_card("aaaaaa", b"light").unwrap();
        assert_eq!(cache.newest_card(None).as_deref(), Some("cccccc"));
        // With no call, a card is as old as its picture.
        std::fs::remove_file(cache.call_path("aaaaaa")).unwrap();
        assert_eq!(cache.newest_card(None).as_deref(), Some("aaaaaa"));
        age(&cache.card_path("aaaaaa"), 30);
        assert_eq!(cache.newest_card(None).as_deref(), Some("cccccc"));
        // Two in the same instant: the greater id, every time.
        card("eeeeee", None, 0);
        card("ffffff", None, 0);
        assert_eq!(cache.newest_card(None).as_deref(), Some("ffffff"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_dir_follows_the_override_then_home() {
        let env = |k: &str| match k {
            "HOME" => Some("/home/u".to_string()),
            _ => None,
        };
        let dir = default_dir(&env).unwrap();
        assert!(dir.starts_with("/home/u"));
        let over = |k: &str| (k == "TILES_CACHE_DIR").then(|| "/x/y".to_string());
        assert_eq!(
            default_dir(&over).unwrap(),
            std::path::PathBuf::from("/x/y")
        );
        assert!(default_dir(&|_| None).is_none());
    }
}
