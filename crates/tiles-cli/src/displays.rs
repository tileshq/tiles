//! The Mac's own word on its display scale (ADR-134): every active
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

/// The scale every display of this Mac shares, device pixels a point,
/// asked once a process; `None` off macOS, over SSH, with displays of mixed
/// scales, or when the answer cannot be read.
#[must_use]
pub fn scale() -> Option<f32> {
    static ASKED: OnceLock<Option<f32>> = OnceLock::new();
    *ASKED.get_or_init(|| {
        let env = |k: &str| std::env::var(k).ok();
        if !cfg!(target_os = "macos") || over_ssh(&env) || !on(&env) {
            return None;
        }
        crate::opencode::ask_with(
            Path::new(OSASCRIPT),
            &["-l", "JavaScript", "-e", SCRIPT],
            PATIENCE,
        )
        .as_deref()
        .and_then(shared)
    })
}

/// No display at all, for a test that must not ask this machine's.
#[cfg(test)]
#[must_use]
pub fn none() -> Option<f32> {
    None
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
    use super::{on, over_ssh, shared};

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
}
