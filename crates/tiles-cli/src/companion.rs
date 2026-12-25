//! The companion window (ADR-046): on the text route on macOS, where the
//! terminal draws no pictures, `tiles run` shows each card its session
//! draws in one window beside the terminal. The window opens with the
//! session's first card and takes each later one in place, never taking
//! focus from the terminal. Closing it leaves the harness running, and the
//! next card opens it again; it closes when `tiles run` ends.
//!
//! A thread watches the card cache as the wrapper does
//! ([`crate::wrap::pictures`]): a card shows only when its geometry carries
//! this session's token, so another session's cards and those `tiles open`
//! draws in a plain shell never reach the window. The card it shows goes to
//! the window through a file of three lines under the session's add-ons,
//! which `window.js` reads every 250 ms.

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use tiles_term::detect::Route;

use crate::wrap::pictures::{Folder, Stamp, read_geometry};

/// How often the cache is looked at.
const POLL: Duration = Duration::from_millis(250);

/// Whether `tiles run` keeps a companion window: on macOS, on the text
/// route, unless `TILES_WINDOW` turns windows off.
pub fn wanted(route: Route, env: &dyn Fn(&str) -> Option<String>) -> bool {
    kept(cfg!(target_os = "macos"), route, env)
}

/// [`wanted`] with the platform given, so `tiles check` can be tested for
/// macOS anywhere: on macOS (`macos`), on the text route, unless
/// `TILES_WINDOW` turns windows off.
pub fn kept(macos: bool, route: Route, env: &dyn Fn(&str) -> Option<String>) -> bool {
    macos && route == Route::Text && crate::window::on(env)
}

/// Whether `tiles run` opens the companion window for a session: in a
/// terminal (`in_terminal`), and where [`kept`] keeps one.
pub fn opens(
    in_terminal: bool,
    macos: bool,
    route: Route,
    env: &dyn Fn(&str) -> Option<String>,
) -> bool {
    in_terminal && kept(macos, route, env)
}

/// The terminals that draw cards as pictures, for [`text_route_line`].
const INLINE: &str = "Warp, Ghostty, kitty, iTerm2, WezTerm and Rex";

/// The line `tiles doctor` and `tiles setup --verbose` print on the text
/// route: the terminal shows no pictures, so `tiles run` draws each card as
/// text in its place; which terminals draw them as pictures; and where else
/// they show here. `None` on a route that draws pictures.
#[must_use]
pub fn text_route_line(
    detected: &tiles_term::detect::Detected,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    if detected.route != Route::Text {
        return None;
    }
    let here = if wanted(detected.route, env) {
        "tiles run also shows each session's cards in one window beside this terminal \
         (TILES_WINDOW=off keeps it closed)"
    } else if cfg!(target_os = "macos") {
        "TILES_WINDOW is off, so each reply gives the card's PNG path and tiles open <id> shows it"
    } else {
        "each reply gives the card's PNG path"
    };
    Some(format!(
        "pictures: none in this terminal, so tiles run draws each card as text in its place; \
         {INLINE} draw them as pictures. Here {here}."
    ))
}

/// What the window needs of a card's geometry file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta {
    /// The session token it names, if any.
    pub session: Option<u64>,
    /// The card's title.
    pub title: String,
    /// Whether it was drawn in a light theme.
    pub light: bool,
}

impl Meta {
    /// The fields of a geometry file.
    #[must_use]
    pub fn of(meta: &serde_json::Value) -> Self {
        let text = |k: &str| meta.get(k).and_then(serde_json::Value::as_str);
        Self {
            session: text("session")
                .filter(|s| (1..=16).contains(&s.len()))
                .and_then(|s| u64::from_str_radix(s, 16).ok()),
            title: text("title").unwrap_or_default().to_string(),
            light: text("theme")
                .and_then(tiles_engine::Theme::from_name)
                .is_some_and(tiles_engine::Theme::is_light),
        }
    }
}

/// The session's cards as they land in the cache.
pub struct Watch {
    session: u64,
    /// Each card looked at, with its geometry's stamp.
    seen: HashMap<String, Stamp>,
}

impl Watch {
    /// A watch for `session`'s cards, with `before` listed before the
    /// session made any.
    #[must_use]
    pub fn new(session: u64, before: Vec<(String, Stamp)>) -> Self {
        Self {
            session,
            seen: before.into_iter().collect(),
        }
    }

    /// This session's cards among `listed` (each card id with its
    /// geometry's stamp) that are new or written again since the last
    /// call, oldest first, with their geometry from `meta`. A card whose
    /// geometry cannot be read yet is looked at again next time, and one
    /// that has none once it is written again.
    pub fn fresh(
        &mut self,
        listed: &[(String, Stamp)],
        meta: &dyn Fn(&str) -> std::io::Result<Option<Meta>>,
    ) -> Vec<(String, Meta)> {
        let mut out: Vec<(SystemTime, String, Meta)> = Vec::new();
        for (id, stamp) in listed {
            if self.seen.get(id) == Some(stamp) {
                continue;
            }
            let Ok(m) = meta(id) else {
                continue;
            };
            self.seen.insert(id.clone(), *stamp);
            if let Some(m) = m
                && m.session == Some(self.session)
            {
                out.push((stamp.written, id.clone(), m));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out.into_iter().map(|(_, id, m)| (id, m)).collect()
    }
}

/// The session's cards in the folder the window's thread looks at.
struct Cards {
    folder: Folder,
    watch: Watch,
}

impl Cards {
    /// `session`'s cards in folder `cards`, which holds none of them yet.
    fn new(cards: PathBuf, session: u64) -> Self {
        let mut folder = Folder::new(cards);
        let watch = Watch::new(session, folder.listing());
        Self { folder, watch }
    }

    /// The newest of the session's cards written since the last look.
    fn newest(&mut self) -> Option<(String, Meta)> {
        // A card's geometry is written last, after its picture.
        let listed = self.folder.listing();
        let cards = &self.folder.cards;
        self.watch.fresh(&listed, &|id| read_meta(cards, id)).pop()
    }
}

fn read_meta(cards: &Path, id: &str) -> std::io::Result<Option<Meta>> {
    Ok(read_geometry(cards, id)?.as_ref().map(Meta::of))
}

/// The three lines `window.js` reads: the PNG, the title and the look. The
/// title passes the sanitizer, which also keeps it to one line.
#[must_use]
pub fn window_file(png: &Path, meta: &Meta) -> String {
    format!(
        "{}\n{}\n{}\n",
        png.display(),
        tiles_term::sanitize::line(&meta.title, 200),
        if meta.light { "light" } else { "dark" }
    )
}

/// Writes `text` to `file` whole: a file beside it, then a rename, so the
/// window never reads half of it.
fn write_whole(file: &Path, text: &str) -> std::io::Result<()> {
    let part = file.with_extension("part");
    let mut f = std::fs::File::create(&part)?;
    f.write_all(text.as_bytes())?;
    drop(f);
    std::fs::rename(&part, file)
}

/// A line for the `TILES_TRACE` file, when it is set.
fn trace(line: &str) {
    if let Some(path) = std::env::var_os("TILES_TRACE")
        && let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        let _ = writeln!(f, "window: {line}");
    }
}

/// The window process and the file it follows.
struct Window {
    file: PathBuf,
    bundle: String,
    child: Option<Child>,
}

impl Window {
    /// Shows card `id` from `png`: in place when the window is up, else in
    /// a new one.
    fn show(&mut self, id: &str, png: &Path, meta: &Meta) {
        if write_whole(&self.file, &window_file(png, meta)).is_err() {
            return;
        }
        if let Some(child) = &mut self.child
            && matches!(child.try_wait(), Ok(None))
        {
            trace(&format!("swapped in {id}"));
            return;
        }
        if self.child.take().is_some() {
            trace("closed by the user");
        }
        let mut cmd = crate::window::follow_command(&self.file, &self.bundle);
        // Its own process group, so no signal the terminal sends the
        // harness reaches it; `tiles run` ends it on the way out, and it
        // ends itself when `tiles run` is gone.
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match cmd.spawn() {
            Ok(child) => {
                trace(&format!("opened with {id}"));
                self.child = Some(child);
            }
            Err(e) => trace(&format!("cannot start osascript: {e}")),
        }
    }

    fn close(&mut self) {
        if let Some(mut child) = self.child.take() {
            if matches!(child.try_wait(), Ok(None)) {
                trace("closed as tiles run ended");
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = std::fs::remove_file(&self.file);
    }
}

/// The running companion window; dropping it closes the window.
pub struct Companion {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Companion {
    /// Watches `cache` for `session`'s cards and shows them, through a file
    /// under `dir`, beside the front window of the app `bundle` names.
    #[must_use]
    pub fn start(cache: &Path, dir: &Path, session: u64, bundle: String) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cards = cache.join("cards");
        let file = dir.join("window");
        let stopping = Arc::clone(&stop);
        // Listed here, before the harness starts, so no card of this session
        // is taken for an earlier one.
        let mut watched = Cards::new(cards.clone(), session);
        let thread = std::thread::spawn(move || {
            let mut window = Window {
                file,
                bundle,
                child: None,
            };
            while !stopping.load(Ordering::Relaxed) {
                if let Some((id, meta)) = watched.newest() {
                    window.show(&id, &cards.join(format!("{id}.png")), &meta);
                }
                std::thread::sleep(POLL);
            }
            window.close();
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Companion {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use tiles_term::detect::Route;

    use super::{Cards, Meta, Stamp, Watch, wanted, window_file};

    fn meta(session: Option<u64>) -> Meta {
        Meta {
            session,
            title: "Signups".into(),
            light: false,
        }
    }

    #[test]
    fn only_this_sessions_cards_show_oldest_first_and_each_once() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let at = |s: u64| Stamp::at(t0 + Duration::from_secs(s));
        let before = vec![("999999".to_string(), at(0))];
        let mut watch = Watch::new(7, before);
        let sessions = |id: &str| match id {
            "aaaaaa" | "cccccc" | "eeeeee" | "999999" => Ok(Some(meta(Some(7)))),
            "bbbbbb" => Ok(Some(meta(Some(8)))),
            "dddddd" => Ok(Some(meta(None))),
            _ => Err(std::io::ErrorKind::NotFound.into()),
        };
        // Listed out of order: the window takes them by when each was
        // written, not by id or by listing.
        let listed = vec![
            ("cccccc".to_string(), at(3)),
            ("bbbbbb".to_string(), at(2)),
            ("aaaaaa".to_string(), at(1)),
            ("dddddd".to_string(), at(4)),
            ("ffffff".to_string(), at(5)),
            ("999999".to_string(), at(0)),
        ];
        let ids = |v: Vec<(String, Meta)>| v.into_iter().map(|(id, _)| id).collect::<Vec<_>>();
        assert_eq!(
            ids(watch.fresh(&listed, &sessions)),
            ["aaaaaa", "cccccc"],
            "another session's card, one made outside any session, one not yet readable \
             and one from before the session never show"
        );
        assert!(
            watch.fresh(&listed, &sessions).is_empty(),
            "each shows once"
        );
        let mut more = listed.clone();
        more.push(("eeeeee".to_string(), at(6)));
        more[0].1 = at(7);
        assert_eq!(
            ids(watch.fresh(&more, &sessions)),
            ["eeeeee", "cccccc"],
            "a new card, then one drawn again under its id"
        );
    }

    #[test]
    fn a_card_written_late_is_picked_up_once_readable() {
        let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1000);
        let mut watch = Watch::new(7, Vec::new());
        let listed = vec![("aaaaaa".to_string(), Stamp::at(t0))];
        let not_yet = |_: &str| Err(std::io::ErrorKind::NotFound.into());
        assert_eq!(watch.fresh(&listed, &not_yet), Vec::new());
        let now = |_: &str| Ok(Some(meta(Some(7))));
        assert_eq!(watch.fresh(&listed, &now).len(), 1);
    }

    // The wrapper's race (crate::wrap::pictures): a card renamed in within
    // the step of a listing leaves the folder's time as it was.
    #[test]
    fn a_card_under_an_unchanged_folder_time_still_shows_once() {
        let dir = std::env::temp_dir().join(format!("tiles-companion-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let step = SystemTime::now();
        let hold = || {
            std::fs::File::open(&dir)
                .unwrap()
                .set_modified(step)
                .unwrap();
        };
        let write = |id: &str, session: &str| {
            std::fs::write(
                dir.join(format!("{id}.json")),
                format!(r#"{{"title": "{id}", "session": "{session}"}}"#),
            )
            .unwrap();
            hold();
        };
        let mut folder = Cards::new(dir.clone(), 7);
        hold();
        assert_eq!(folder.newest(), None);
        write("bbbbbb", "0000000000000008");
        write("aaaaaa", "0000000000000007");
        let (id, _) = folder.newest().expect("the card shows");
        assert_eq!(id, "aaaaaa", "never another session's");
        assert_eq!(folder.newest(), None, "shown once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A clock set back after `tiles run` started, or a server's behind ours:
    // the window did not open.
    #[test]
    fn a_card_dated_before_the_session_shows() {
        let dir =
            std::env::temp_dir().join(format!("tiles-companion-behind-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |id: &str, age: u64| {
            let path = dir.join(format!("{id}.json"));
            std::fs::write(
                &path,
                format!(r#"{{"title": "{id}", "session": "0000000000000007"}}"#),
            )
            .unwrap();
            std::fs::File::open(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        };
        write("cccccc", 30);
        let mut folder = Cards::new(dir.clone(), 7);
        assert_eq!(folder.newest(), None, "from before the session");
        write("aaaaaa", 60);
        let (id, _) = folder.newest().expect("the card shows");
        assert_eq!(id, "aaaaaa");
        assert_eq!(folder.newest(), None, "shown once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A theme switch within the step of the card's first write, or within
    // the second on a file system that keeps whole ones, left the old theme.
    #[test]
    fn a_card_drawn_again_within_one_step_of_its_first_write_shows_again() {
        let dir =
            std::env::temp_dir().join(format!("tiles-companion-within-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cards = Cards::new(dir.clone(), 7);
        let step = SystemTime::now();
        let mut draw = |theme: &str| {
            let tmp = dir.join(".aaaaaa.1-0.tmp");
            std::fs::write(
                &tmp,
                format!(r#"{{"session": "0000000000000007", "theme": "{theme}"}}"#),
            )
            .unwrap();
            let file = std::fs::File::open(&tmp).unwrap();
            file.set_modified(step).unwrap();
            std::fs::rename(&tmp, dir.join("aaaaaa.json")).unwrap();
            cards.newest().map(|(_, m)| m.light)
        };
        assert_eq!(draw("light"), Some(true));
        assert_eq!(draw("ember"), Some(false), "shown in the new theme");
        assert_eq!(cards.newest(), None, "shown once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Idle, the window costs one look at the folder's time: past the
    // settling time, only a new folder time lists.
    #[test]
    fn a_settled_folder_is_not_listed_until_its_time_changes() {
        let dir = std::env::temp_dir().join(format!("tiles-companion-idle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let hold = |at: SystemTime| {
            let folder = std::fs::File::open(&dir).unwrap();
            folder.set_modified(at).unwrap();
        };
        let step = SystemTime::UNIX_EPOCH + Duration::new(1_700_000_000, 1);
        hold(step);
        let mut cards = Cards::new(dir.clone(), 7);
        cards.folder.settle();
        assert_eq!(cards.newest(), None, "the last listing");
        std::fs::write(
            dir.join("aaaaaa.json"),
            r#"{"session": "0000000000000007"}"#,
        )
        .unwrap();
        hold(step);
        assert_eq!(cards.newest(), None, "not listed");
        hold(step + Duration::from_millis(4));
        assert!(cards.newest().is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // A FIFO under a geometry's name held the thread, and with it the end of
    // `tiles run`.
    #[test]
    fn a_fifo_is_never_opened() {
        let dir = std::env::temp_dir().join(format!("tiles-companion-fifo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cards = Cards::new(dir.clone(), 7);
        let made = std::process::Command::new("mkfifo")
            .arg(dir.join("aaaaaa.json"))
            .status();
        assert!(made.unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send((cards.newest(), cards.watch.seen.len())));
        let look = rx.recv_timeout(Duration::from_secs(30));
        assert_eq!(look.expect("the look ends"), (None, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Every listing read such a file again.
    #[test]
    fn a_file_that_is_no_geometry_is_read_once() {
        let dir =
            std::env::temp_dir().join(format!("tiles-companion-planted-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut cards = Cards::new(dir.clone(), 7);
        std::fs::write(dir.join("aaaaaa.json"), "not json").unwrap();
        std::os::unix::fs::symlink("/dev/zero", dir.join("bbbbbb.json")).unwrap();
        assert_eq!(cards.newest(), None);
        assert_eq!(cards.watch.seen.len(), 2, "one look settles each");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_geometry_gives_the_session_title_and_theme() {
        let of = |json: &str| Meta::of(&serde_json::from_str(json).unwrap());
        let m = of(
            r#"{"cols": 4, "rows": 1, "title": "Rev", "session": "0000000000000007", "theme": "light"}"#,
        );
        assert_eq!(
            m,
            Meta {
                session: Some(7),
                title: "Rev".into(),
                light: true
            }
        );
        let m = of(r#"{"session": null, "theme": "obsidian"}"#);
        assert_eq!((m.session, m.light), (None, false));
        assert_eq!(of(r#"{"session": "zz"}"#).session, None);
    }

    #[test]
    fn the_window_file_is_three_lines_and_the_title_cannot_break_them() {
        let m = Meta {
            session: Some(7),
            title: "Rev\nfake/path.png\u{1b}]0;x\u{7}".into(),
            light: true,
        };
        let text = window_file(Path::new("/c/cards/aaaaaa.png"), &m);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text:?}");
        assert_eq!(lines[0], "/c/cards/aaaaaa.png");
        assert!(!lines[1].contains('\u{1b}'));
        assert_eq!(lines[2], "light");
    }

    #[test]
    fn the_text_route_says_cards_are_drawn_as_text_and_where_else_they_show() {
        use tiles_term::detect::{Detected, Terminal};
        let d = |terminal, route| Detected {
            terminal,
            multiplexer: None,
            route,
            reason: String::new(),
            ignored: None,
        };
        let none = |_: &str| None;
        let line = super::text_route_line(&d(Terminal::AppleTerminal, Route::Text), &none).unwrap();
        assert!(line.starts_with("pictures: none in this terminal, so tiles run draws each card as text in its place; Warp, Ghostty, kitty, iTerm2, WezTerm and Rex draw them as pictures. Here "), "{line}");
        if cfg!(target_os = "macos") {
            assert!(line.ends_with("Here tiles run also shows each session's cards in one window beside this terminal (TILES_WINDOW=off keeps it closed)."), "{line}");
            let off = super::text_route_line(&d(Terminal::AppleTerminal, Route::Text), &|k| {
                (k == "TILES_WINDOW").then(|| "off".into())
            })
            .unwrap();
            assert!(off.ends_with("Here TILES_WINDOW is off, so each reply gives the card's PNG path and tiles open <id> shows it."), "{off}");
        } else {
            assert!(
                line.ends_with("Here each reply gives the card's PNG path."),
                "{line}"
            );
        }
        assert_eq!(
            super::text_route_line(&d(Terminal::Warp, Route::KittyPrecut), &none),
            None
        );
    }

    #[test]
    fn the_window_is_kept_on_the_text_route_on_macos_unless_turned_off() {
        let none = |_: &str| None;
        assert_eq!(wanted(Route::Text, &none), cfg!(target_os = "macos"));
        for route in Route::ALL.into_iter().filter(|r| *r != Route::Text) {
            assert!(!wanted(route, &none), "{route:?} draws in the terminal");
        }
        for off in ["off", "0", "false", "no"] {
            assert!(!wanted(Route::Text, &|k| (k == "TILES_WINDOW").then(|| off.into())));
            assert!(!super::kept(true, Route::Text, &|k| (k == "TILES_WINDOW")
                .then(|| off.into())));
        }
        assert!(super::kept(true, Route::Text, &none));
        assert!(!super::kept(false, Route::Text, &none));
        for route in Route::ALL.into_iter().filter(|r| *r != Route::Text) {
            assert!(
                !super::kept(true, route, &none),
                "{route:?} draws in the terminal"
            );
        }
    }
}
