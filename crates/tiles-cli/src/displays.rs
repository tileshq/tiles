//! The Mac's own word on its display scale (ADR-179): every active
//! display's backing scale, read from `NSScreen` through the system's
//! `osascript`, so nothing is compiled or linked for it. When every display
//! has the same scale, a card on any of them is drawn at it, whatever the
//! terminal; with displays of mixed scales the window could be on either,
//! so it proves nothing. Off macOS and over SSH, where the displays are not
//! the terminal's, nothing is asked, nor where `TILES_DISPLAYS=off`, the
//! switch tests and scripts use, says not to; a person sets the scale with
//! `tiles setup --scale` instead.

use std::path::Path;
#[cfg(any(debug_assertions, feature = "nightly"))]
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

const OSASCRIPT: &str = "/usr/bin/osascript";

/// Each screen's backing scale, one line each.
const SCRIPT: &str = r#"ObjC.import("AppKit");
var screens = $.NSScreen.screens;
var out = [];
for (var i = 0; i < screens.count; i++) out.push(screens.objectAtIndex(i).backingScaleFactor);
out.join("\n");"#;

/// The longest the answer may take.
const PATIENCE: Duration = Duration::from_secs(2);

/// What the Mac's displays said of their scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Displays {
    /// Not asked: off macOS, over SSH, or with `TILES_DISPLAYS=off`.
    Unasked,
    /// Asked, and they gave no one scale: displays of mixed scales, none,
    /// or no answer that reads as a scale.
    NoScale,
    /// Every display has this scale, device pixels a point.
    Scale(f32),
}

impl Displays {
    /// The scale every display shares, if they gave one.
    #[must_use]
    pub fn scale(self) -> Option<f32> {
        match self {
            Self::Scale(s) => Some(s),
            Self::Unasked | Self::NoScale => None,
        }
    }
}

/// This process's one question.
static ASKED: OnceLock<Displays> = OnceLock::new();

/// What every display of this Mac said, asked once a process: the answer
/// [`start`] began, waited for here, or asked now if nothing began it.
#[must_use]
pub fn scale() -> Displays {
    answer(&ASKED, ask)
}

/// Starts the question on a thread of its own, so that `tiles run` asks the
/// displays while it asks the terminal, and [`scale`] later only waits for
/// what is left of the answer.
pub fn start() {
    start_on(&ASKED, ask);
}

/// The answer `cell` holds, waiting while another thread asks, or `ask`'s,
/// asked now on this thread.
fn answer(cell: &'static OnceLock<Displays>, ask: fn() -> Displays) -> Displays {
    *cell.get_or_init(ask)
}

/// Asks `ask` into `cell` on a thread of its own.
fn start_on(cell: &'static OnceLock<Displays>, ask: fn() -> Displays) {
    if cell.get().is_none() {
        std::thread::spawn(move || answer(cell, ask));
    }
}

/// The question itself: nothing off macOS, over SSH or with
/// `TILES_DISPLAYS=off`, else the system's answer, with a question that
/// failed read as displays that gave no scale.
fn ask() -> Displays {
    asked().unwrap_or(Displays::NoScale)
}

/// The question, told apart from its failure: nothing off macOS, over SSH
/// or with `TILES_DISPLAYS=off`; else what the displays answered, `None`
/// where `osascript` failed, timed out or printed nothing that reads as
/// their scales.
fn asked() -> Option<Displays> {
    if !asked_here(&|k| std::env::var(k).ok()) {
        return Some(Displays::Unasked);
    }
    crate::opencode::ask_with(
        Path::new(OSASCRIPT),
        &["-l", "JavaScript", "-e", SCRIPT],
        PATIENCE,
    )
    .as_deref()
    .and_then(said)
}

/// Whether the displays are asked here: on macOS, outside SSH, and unless
/// `TILES_DISPLAYS=off`.
fn asked_here(env: &dyn Fn(&str) -> Option<String>) -> bool {
    cfg!(target_os = "macos") && !over_ssh(env) && on(env)
}

/// No display asked: for a test that must not ask this machine's, and for
/// a pane whose scale is set.
#[cfg(any(test, debug_assertions, feature = "nightly"))]
#[must_use]
pub fn none() -> Displays {
    Displays::Unasked
}

/// The environment variable that, set to exactly `off`, leaves the displays
/// unasked: the switch tests and scripts use so their cards do not follow
/// the machine's displays, not a user setting (that is `tiles setup
/// --scale`).
pub const ENV_DISPLAYS: &str = "TILES_DISPLAYS";

/// Whether [`ENV_DISPLAYS`] leaves the question on: unset, or anything but
/// exactly `off`.
fn on(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(ENV_DISPLAYS).as_deref() != Some("off")
}

/// Whether this process runs in an SSH session, where the displays this
/// Mac has are not the ones the terminal is on.
fn over_ssh(env: &dyn Fn(&str) -> Option<String>) -> bool {
    ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"]
        .iter()
        .any(|k| env(k).is_some_and(|v| !v.is_empty()))
}

/// What the displays said in `answer`, one backing scale a line: the one
/// whole scale, 1 to 4, every display has, else no scale, for displays
/// that differ or share no whole scale from 1 to 4; `None` for an answer
/// with no display or a line that is not a scale, which says nothing.
fn said(answer: &str) -> Option<Displays> {
    let mut scales = Vec::new();
    for line in answer.lines().map(str::trim).filter(|l| !l.is_empty()) {
        scales.push(line.parse::<f32>().ok().filter(|v| v.is_finite())?);
    }
    let n = scales.first()?.round();
    let whole = (1.0..=4.0).contains(&n) && scales.iter().all(|v| (v - n).abs() <= 0.25);
    Some(if whole {
        Displays::Scale(n)
    } else {
        Displays::NoScale
    })
}

/// The file beside Tiles' settings that keeps the displays' last answer
/// for the next pane (ADR-179): `{"scale": n}` for displays that all have
/// the whole scale n, `{"scale": null}` for displays that gave none.
#[cfg(any(debug_assertions, feature = "nightly"))]
const KEPT_FILE: &str = "displays.json";

/// The most of [`KEPT_FILE`] read: anything longer is no kept answer.
#[cfg(any(debug_assertions, feature = "nightly"))]
const KEPT_MAX: u64 = 32;

/// A pane's displays (ADR-179): the answer kept from the last question,
/// used at once, else the fresh one, waited for. The fresh answer is kept
/// for the next pane when it differs from the kept one.
#[cfg(any(debug_assertions, feature = "nightly"))]
pub struct Kept {
    ask: fn() -> Option<Displays>,
    /// The file the answer is kept in, and what it held, once started.
    started: OnceLock<(Option<PathBuf>, Option<Displays>)>,
    asked: OnceLock<Displays>,
}

#[cfg(any(debug_assertions, feature = "nightly"))]
impl Kept {
    /// Displays that `ask` asks, once started: `None` from it is a
    /// question that failed, never kept.
    #[must_use]
    pub const fn new(ask: fn() -> Option<Displays>) -> Self {
        Self {
            ask,
            started: OnceLock::new(),
            asked: OnceLock::new(),
        }
    }

    /// Reads the answer kept in `file`, then asks on a thread of its own.
    pub fn start(&'static self, file: Option<PathBuf>) {
        let mut first = false;
        self.started.get_or_init(|| {
            first = true;
            let kept = file.as_deref().and_then(read_kept);
            (file, kept)
        });
        if first {
            std::thread::spawn(move || self.fresh());
        }
    }

    /// The kept answer, else the fresh one, waited for; nothing asked
    /// before [`Kept::start`].
    #[must_use]
    pub fn answer(&'static self) -> Displays {
        match self.started.get() {
            None => Displays::Unasked,
            Some((_, Some(kept))) => *kept,
            Some((_, None)) => self.fresh(),
        }
    }

    /// The fresh answer, asked once, and kept in the file when it differs
    /// from what the file held; a question that failed is no scale, and
    /// leaves the file as it was.
    fn fresh(&self) -> Displays {
        *self.asked.get_or_init(|| {
            let fresh = (self.ask)();
            if let (Some(fresh), Some((Some(file), kept))) = (fresh, self.started.get())
                && *kept != Some(fresh)
            {
                keep(file, fresh);
            }
            fresh.unwrap_or(Displays::NoScale)
        })
    }
}

/// The question a pane asks.
#[cfg(any(debug_assertions, feature = "nightly"))]
static PANE: Kept = Kept::new(asked);

/// The displays a pane whose scale is not set finds its scale from
/// (ADR-179): where they are asked here, the answer kept in
/// [`KEPT_FILE`] beside the settings `env` names, else that of the question
/// this starts; where they are not, none, and the file is left alone.
#[cfg(any(debug_assertions, feature = "nightly"))]
pub fn for_pane(env: &dyn Fn(&str) -> Option<String>) -> fn() -> Displays {
    if !asked_here(env) {
        return none;
    }
    PANE.start(tiles_mcp::settings::path(env).map(|p| p.with_file_name(KEPT_FILE)));
    || PANE.answer()
}

/// The answer kept in `file`: exactly `{"scale": n}`, n from 1 to 4, or
/// `{"scale": null}`; anything else, or longer, is none.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn read_kept(file: &Path) -> Option<Displays> {
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(KEPT_MAX + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > KEPT_MAX {
        return None;
    }
    let serde_json::Value::Object(kept) = serde_json::from_slice(&bytes).ok()? else {
        return None;
    };
    match (kept.len(), kept.get("scale")?) {
        (1, serde_json::Value::Null) => Some(Displays::NoScale),
        (1, n) => n
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| (1..=4).contains(n))
            .map(|n| Displays::Scale(f32::from(n))),
        _ => None,
    }
}

/// Keeps `answer` in `file`, whole: written to a new temporary file of one
/// name beside it, replacing any left there, owner-only, then renamed over
/// it, in a folder made as the settings file's is. An answer of displays
/// not asked is not kept.
#[cfg(any(debug_assertions, feature = "nightly"))]
fn keep(file: &Path, answer: Displays) {
    use std::io::Write as _;
    use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
    let text = match answer {
        Displays::Scale(s) => format!("{{\"scale\": {s}}}\n"),
        Displays::NoScale => "{\"scale\": null}\n".to_string(),
        Displays::Unasked => return,
    };
    let Some(dir) = file.parent() else {
        return;
    };
    let tmp = file.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let written = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .and_then(|()| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)
        })
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| std::fs::rename(&tmp, file));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::{Displays, answer, on, over_ssh, said, start_on};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn displays_of_one_scale_prove_it_mixed_ones_prove_none_and_no_answer_says_nothing() {
        let one = |s: f32| Some(Displays::Scale(s));
        let none = Some(Displays::NoScale);
        assert_eq!(said("2\n"), one(2.0), "a Retina laptop alone");
        assert_eq!(said("1\n1\n"), one(1.0), "two 1x displays");
        assert_eq!(said("2\n2\n2"), one(2.0));
        assert_eq!(said("2\n1\n"), none, "a Retina laptop and a 1x monitor");
        assert_eq!(said("1.5\n"), none, "between whole scales");
        assert_eq!(said("8\n"), none);
        assert_eq!(said("2\n8\n"), none);
        assert_eq!(said(""), None, "nothing printed");
        assert_eq!(said("2\nexecution error: -1743\n"), None);
        assert_eq!(said("NaN\n"), None);
    }

    #[test]
    fn an_ssh_session_asks_nothing() {
        assert!(over_ssh(&|k| {
            (k == "SSH_CONNECTION").then(|| "10.0.0.2 50000 10.0.0.1 22".to_string())
        }));
        assert!(over_ssh(
            &|k| (k == "SSH_TTY").then(|| "/dev/ttys003".to_string())
        ));
        assert!(!over_ssh(&|k| (k == "SSH_TTY").then(String::new)));
        assert!(!over_ssh(&|_| None));
    }

    #[test]
    fn tiles_displays_off_asks_nothing() {
        assert!(!on(&|k| (k == "TILES_DISPLAYS").then(|| "off".to_string())));
        for v in ["on", "0", "false", "no", "OFF", " off "] {
            assert!(
                on(&|k| (k == "TILES_DISPLAYS").then(|| v.to_string())),
                "{v}"
            );
        }
        assert!(on(&|_| None));
    }

    #[test]
    fn the_displays_are_asked_once_on_a_thread_of_their_own_while_the_terminal_is() {
        static CELL: OnceLock<Displays> = OnceLock::new();
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        fn slow() -> Displays {
            ASKED.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(400));
            Displays::Scale(1.0)
        }
        let t = Instant::now();
        start_on(&CELL, slow);
        assert!(
            t.elapsed() < Duration::from_millis(200),
            "starting waits for no answer: {:?}",
            t.elapsed()
        );
        // The terminal is asked meanwhile; the answer is then waited for,
        // not asked again.
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(answer(&CELL, slow), Displays::Scale(1.0));
        start_on(&CELL, slow);
        assert_eq!(answer(&CELL, slow), Displays::Scale(1.0));
        assert_eq!(ASKED.load(Ordering::SeqCst), 1, "asked once a process");
        assert_eq!(Displays::NoScale.scale(), None);
        assert_eq!(Displays::Unasked.scale(), None);
    }

    /// A folder of its own for a test's settings.
    #[cfg(any(debug_assertions, feature = "nightly"))]
    fn settings_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tiles-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(any(debug_assertions, feature = "nightly"))]
    #[test]
    fn a_kept_answer_is_exactly_one_scale_from_1_to_4_or_none() {
        let dir = settings_dir("kept-shapes");
        let file = dir.join("displays.json");
        let kept = |text: &str| {
            std::fs::write(&file, text).unwrap();
            super::read_kept(&file)
        };
        assert_eq!(kept(r#"{"scale": 1}"#), Some(Displays::Scale(1.0)));
        assert_eq!(kept("{\"scale\":4}\n"), Some(Displays::Scale(4.0)));
        assert_eq!(kept(r#"{"scale": null}"#), Some(Displays::NoScale));
        for other in [
            "",
            "2",
            "null",
            r#"{"scale": 0}"#,
            r#"{"scale": 5}"#,
            r#"{"scale": -1}"#,
            r#"{"scale": 1.5}"#,
            r#"{"scale": "2"}"#,
            r#"{"theme": "paper"}"#,
            r#"{"scale": 2, "theme": "paper"}"#,
            r#"[{"scale": 2}]"#,
        ] {
            assert_eq!(kept(other), None, "{other}");
        }
        let oversized = format!(r#"{{"scale": 2{}}}"#, " ".repeat(64));
        assert_eq!(kept(&oversized), None, "oversized");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(super::read_kept(&file), None, "no file");
    }

    #[cfg(any(debug_assertions, feature = "nightly"))]
    #[test]
    fn where_the_displays_are_not_asked_a_pane_neither_reads_nor_writes_the_kept_answer() {
        let dir = settings_dir("kept-unasked");
        let file = dir.join("displays.json");
        std::fs::write(&file, r#"{"scale": 1}"#).unwrap();
        let at = dir.display().to_string();
        for (k, v) in [
            ("TILES_DISPLAYS", "off"),
            ("SSH_CONNECTION", "10.0.0.2 50000 10.0.0.1 22"),
        ] {
            let env = |key: &str| match key {
                "TILES_CONFIG_DIR" => Some(at.clone()),
                key if key == k => Some(v.to_string()),
                _ => None,
            };
            let displays = super::for_pane(&env);
            assert_eq!(displays(), Displays::Unasked, "{k}={v}");
        }
        assert!(super::PANE.started.get().is_none(), "the file was read");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            r#"{"scale": 1}"#,
            "the file was written"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
