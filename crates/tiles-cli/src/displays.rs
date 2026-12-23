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
/// `TILES_DISPLAYS=off`, else the system's answer.
fn ask() -> Displays {
    let env = |k: &str| std::env::var(k).ok();
    if !cfg!(target_os = "macos") || over_ssh(&env) || !on(&env) {
        return Displays::Unasked;
    }
    crate::opencode::ask_with(
        Path::new(OSASCRIPT),
        &["-l", "JavaScript", "-e", SCRIPT],
        PATIENCE,
    )
    .as_deref()
    .and_then(shared)
    .map_or(Displays::NoScale, Displays::Scale)
}

/// No display asked, for a test that must not ask this machine's.
#[cfg(test)]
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

/// The one whole scale, 1 to 4, that every display in `answer` (one
/// backing scale a line) has; `None` for no display, a line that is not a
/// scale, or two displays of different scales.
fn shared(answer: &str) -> Option<f32> {
    let mut one: Option<u8> = None;
    for line in answer.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let v = line.parse::<f32>().ok().filter(|v| v.is_finite())?;
        let n = v.round();
        if (n - v).abs() > 0.25 || !(1.0..=4.0).contains(&n) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 1 to 4.
        let n = n as u8;
        if one.is_some_and(|o| o != n) {
            return None;
        }
        one = Some(n);
    }
    one.map(f32::from)
}

#[cfg(test)]
mod tests {
    use super::{Displays, answer, on, over_ssh, shared, start_on};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn displays_of_one_scale_prove_it_and_mixed_ones_prove_none() {
        assert_eq!(shared("2\n"), Some(2.0), "a Retina laptop alone");
        assert_eq!(shared("1\n1\n"), Some(1.0), "two 1x displays");
        assert_eq!(shared("2\n2\n2"), Some(2.0));
        assert_eq!(shared("2\n1\n"), None, "a Retina laptop and a 1x monitor");
        assert_eq!(shared(""), None, "no display, as in a session with none");
        assert_eq!(shared("2\nexecution error: -1743\n"), None);
        assert_eq!(shared("1.5\n"), None, "between whole scales");
        assert_eq!(shared("8\n"), None);
        assert_eq!(shared("NaN\n"), None);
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
}
