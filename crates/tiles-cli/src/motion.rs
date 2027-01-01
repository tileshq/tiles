//! The motion setting (playbook N2, ADR-030, ADR-252): `TILES_MOTION=on|reduce|off`,
//! else the system's reduced motion (macOS's Reduce Motion, or on Linux the
//! desktop portal then GNOME's animations switch), else on. `tiles run` passes
//! it to the MCP server, which draws the entrance's frames; `tiles check` and
//! `tiles doctor` print it.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tiles_engine::{Entrance, Tokens};

/// How cards enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// The full entrance (playbook N1).
    On,
    /// An opacity-only fade (playbook N2).
    Reduce,
    /// No entrance: the settled card shows at once.
    Off,
}

/// Where the setting came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `TILES_MOTION`.
    Env,
    /// The system's reduced motion (macOS's Reduce Motion, or on Linux the
    /// desktop's).
    System,
    /// Neither said otherwise.
    Default,
}

impl Motion {
    /// The name `TILES_MOTION` takes.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Motion::On => "on",
            Motion::Reduce => "reduce",
            Motion::Off => "off",
        }
    }

    /// The entrance it draws; `None` when off.
    #[must_use]
    pub fn entrance(self) -> Option<Entrance> {
        match self {
            Motion::On => Some(Entrance::Full),
            Motion::Reduce => Some(Entrance::Reduced),
            Motion::Off => None,
        }
    }

    /// One card's entrance frames, the settled card included, and their
    /// spacing in milliseconds, from the engine's tokens; `None` when off.
    #[must_use]
    pub fn frames(self) -> Option<(u16, u16)> {
        let entrance = self.entrance()?;
        let tokens = Tokens::from_json(&tiles_engine::embedded_tokens().ok()?).ok()?;
        let m = &tokens.motion;
        let count = tiles_engine::motion::frame_count(entrance.duration_ms(m), m.frame_ms);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Checked 10 to 1000.
        let frame_ms = m.frame_ms.round() as u16;
        Some((u16::try_from(count).unwrap_or(u16::MAX), frame_ms))
    }
}

impl Source {
    /// How `tiles doctor` names it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Source::Env => "TILES_MOTION",
            Source::System => {
                if cfg!(target_os = "macos") {
                    "macOS Reduce Motion"
                } else {
                    "the desktop's reduced motion"
                }
            }
            Source::Default => "default",
        }
    }
}

/// The setting from `TILES_MOTION` in `env`, else `reduce_motion` (the
/// system's reduced motion, `None` when it cannot be read), else on. An
/// unknown `TILES_MOTION` value is ignored.
pub fn setting(
    env: &dyn Fn(&str) -> Option<String>,
    reduce_motion: impl FnOnce() -> Option<bool>,
) -> (Motion, Source) {
    if let Some(m) = chosen(env) {
        return (m, Source::Env);
    }
    match reduce_motion() {
        Some(true) => (Motion::Reduce, Source::System),
        _ => (Motion::On, Source::Default),
    }
}

/// What `TILES_MOTION` in `env` chooses; `None` when unset or unknown.
fn chosen(env: &dyn Fn(&str) -> Option<String>) -> Option<Motion> {
    match env("TILES_MOTION").as_deref().map(str::trim) {
        Some("on") => Some(Motion::On),
        Some("reduce") => Some(Motion::Reduce),
        Some("off") => Some(Motion::Off),
        _ => None,
    }
}

/// The program that reads macOS's settings.
const DEFAULTS: &str = "/usr/bin/defaults";

/// What it is asked: `defaults read com.apple.universalaccess reduceMotion`.
const ARGS: [&str; 3] = ["read", "com.apple.universalaccess", "reduceMotion"];

/// The longest anything waits on reduced motion's answer, counted from the
/// read's start. On a Mac laptop `defaults` answers in 0.2 to 0.45 s, but in 1
/// to 3 percent of reads it takes 5.5 s or more, which stalled a launch 5 to
/// 10 s before its card showed. On Linux the portal and GNOME reads share this
/// one deadline. Past it the answer counts as unreadable, so the setting is on,
/// and a program still running is killed.
pub const DEADLINE: Duration = Duration::from_secs(1);

/// The system's reduced motion, read on a thread of its own so that `tiles run`
/// reads it while it asks the terminal, and waits only for what is left of
/// [`DEADLINE`] where the setting is first needed.
pub struct Read {
    answer: Option<mpsc::Receiver<Option<bool>>>,
    start: Instant,
    deadline: Duration,
}

impl Read {
    /// Starts the read: macOS's Reduce Motion, Linux's desktop portal then
    /// GNOME's animations switch, and nothing elsewhere.
    #[must_use]
    pub fn start() -> Self {
        if cfg!(target_os = "macos") {
            Self::start_with(PathBuf::from(DEFAULTS), DEADLINE)
        } else if cfg!(target_os = "linux") {
            Self::start_asking(
                desktop(PathBuf::from("gdbus"), PathBuf::from("gsettings")),
                DEADLINE,
            )
        } else {
            Self::none()
        }
    }

    /// [`Read::start`] unless `TILES_MOTION` in `env` already chooses the
    /// setting, which then never reads the system's.
    #[must_use]
    pub fn unless_chosen(env: &dyn Fn(&str) -> Option<String>) -> Self {
        if chosen(env).is_some() {
            Self::none()
        } else {
            Self::start()
        }
    }

    /// No read: its answer is `None` at once.
    fn none() -> Self {
        Self {
            answer: None,
            start: Instant::now(),
            deadline: Duration::ZERO,
        }
    }

    /// Runs `program` with [`ARGS`] on a thread, killed by its own process
    /// id once `deadline` has passed. The thread alone waits for the killed
    /// program to end; [`Read::answer`] never does.
    fn start_with(program: PathBuf, deadline: Duration) -> Self {
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let said = crate::opencode::ask_stdout(Path::new(&program), &ARGS, deadline);
            let _ = send.send(reduces(said.as_deref()));
        });
        Self {
            answer: Some(receive),
            start: Instant::now(),
            deadline,
        }
    }

    /// Runs `asks` in order on a thread and sends the first `Some` answer,
    /// each read given only what is left of the one `deadline` counted from
    /// the start; no read starts once it has passed.
    fn start_asking(asks: Vec<Ask>, deadline: Duration) -> Self {
        let start = Instant::now();
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            for ask in asks {
                let left = deadline.saturating_sub(start.elapsed());
                if left.is_zero() {
                    break;
                }
                let said = crate::opencode::ask_stdout(&ask.program, ask.args, left);
                if let Some(answer) = (ask.read)(said.as_deref()) {
                    let _ = send.send(Some(answer));
                    return;
                }
            }
            let _ = send.send(None);
        });
        Self {
            answer: Some(receive),
            start,
            deadline,
        }
    }

    /// Whether the system asks for less motion, waiting at most until the
    /// read's deadline; `None` when it cannot be read in time.
    #[must_use]
    pub fn answer(self) -> Option<bool> {
        let wait = self.deadline.saturating_sub(self.start.elapsed());
        self.answer?.recv_timeout(wait).ok().flatten()
    }
}

/// One read of a desktop setting: the program, its arguments, and how its
/// output is read.
struct Ask {
    program: PathBuf,
    args: &'static [&'static str],
    read: fn(Option<&str>) -> Option<bool>,
}

/// What the desktop portal prints for `org.freedesktop.appearance`
/// `reduced-motion`: `(<uint32 N>,)`; 1 is reduced motion. Any other number
/// is no preference and, like anything else, leaves the answer to the next
/// read.
fn portal_reduces(said: Option<&str>) -> Option<bool> {
    let s = said?.trim();
    let inner = s.strip_prefix('(')?.strip_suffix(",)")?.trim();
    let number = inner.strip_prefix("<uint32 ")?.strip_suffix('>')?;
    let n: u32 = number.trim().parse().ok()?;
    (n == 1).then_some(true)
}

/// What `gsettings get org.gnome.desktop.interface enable-animations` prints:
/// `false` reduces motion, `true` does not, anything else is unreadable.
fn animations_reduce(said: Option<&str>) -> Option<bool> {
    match said?.trim() {
        "false" => Some(true),
        "true" => Some(false),
        _ => None,
    }
}

/// The desktop reads on Linux: the portal first, then GNOME's animations
/// switch.
fn desktop(gdbus: PathBuf, gsettings: PathBuf) -> Vec<Ask> {
    vec![
        Ask {
            program: gdbus,
            args: &[
                "call",
                "--session",
                "--dest",
                "org.freedesktop.portal.Desktop",
                "--object-path",
                "/org/freedesktop/portal/desktop",
                "--method",
                "org.freedesktop.portal.Settings.ReadOne",
                "org.freedesktop.appearance",
                "reduced-motion",
            ],
            read: portal_reduces,
        },
        Ask {
            program: gsettings,
            args: &["get", "org.gnome.desktop.interface", "enable-animations"],
            read: animations_reduce,
        },
    ]
}

/// What `defaults` printing `said` on success means: `1` reduces motion,
/// anything else does not; `None`, as for a Mac that never set it or a read
/// that failed or ran out of time, cannot be read.
fn reduces(said: Option<&str>) -> Option<bool> {
    said.map(|s| s.trim() == "1")
}

/// Whether the system asks for less motion, read now through [`Read`] and so
/// waited for at most [`DEADLINE`]: for `tiles doctor` and `tiles check`.
#[must_use]
pub fn system_reduce_motion() -> Option<bool> {
    Read::start().answer()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::{
        Motion, Read, Source, animations_reduce, desktop, portal_reduces, reduces, setting,
    };

    #[test]
    fn tiles_motion_wins_over_the_system_and_unknown_values_are_ignored() {
        let env = |v: &'static str| move |k: &str| (k == "TILES_MOTION").then(|| v.to_string());
        assert_eq!(
            setting(&env("off"), || Some(true)),
            (Motion::Off, Source::Env)
        );
        assert_eq!(
            setting(&env("on"), || Some(true)),
            (Motion::On, Source::Env)
        );
        assert_eq!(
            setting(&env("reduce"), || Some(false)),
            (Motion::Reduce, Source::Env)
        );
        assert_eq!(
            setting(&env("fast"), || Some(true)),
            (Motion::Reduce, Source::System)
        );
        let none = |_: &str| None;
        assert_eq!(
            setting(&none, || Some(false)),
            (Motion::On, Source::Default)
        );
        assert_eq!(
            setting(&none, || None),
            (Motion::On, Source::Default),
            "an unreadable setting means on"
        );
    }

    #[test]
    fn one_card_enters_in_7_frames_or_fades_in_4() {
        assert_eq!(Motion::On.frames(), Some((7, 50)));
        assert_eq!(Motion::Reduce.frames(), Some((4, 50)));
        assert_eq!(Motion::Off.frames(), None);
    }

    /// A stand-in for `defaults` in a folder of its own: a shell script
    /// with `body`.
    fn stand_in(name: &str, body: &str) -> (PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("tiles-motion-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("defaults");
        std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        (dir, program)
    }

    #[test]
    fn only_a_1_reduces_motion_and_no_answer_is_unreadable() {
        assert_eq!(reduces(Some("1\n")), Some(true));
        assert_eq!(reduces(Some("0\n")), Some(false));
        assert_eq!(reduces(Some("true\n")), Some(false));
        assert_eq!(reduces(Some("")), Some(false));
        assert_eq!(reduces(None), None);
        let (dir, says_1) = stand_in("says-1", "echo 'a warning' >&2; echo 1");
        assert_eq!(
            Read::start_with(says_1, Duration::from_secs(5)).answer(),
            Some(true)
        );
        let (other, fails) = stand_in("fails", "echo 1; exit 1");
        assert_eq!(
            Read::start_with(fails, Duration::from_secs(5)).answer(),
            None
        );
        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_dir_all(other);
    }

    #[test]
    fn tiles_motion_set_reads_nothing_and_linux_reads_its_desktop() {
        let env = |k: &str| (k == "TILES_MOTION").then(|| "on".to_string());
        assert!(Read::unless_chosen(&env).answer.is_none());
        if cfg!(target_os = "linux") {
            assert!(
                Read::start().answer.is_some(),
                "on Linux the desktop's setting is read"
            );
            let none = |_: &str| None;
            assert!(Read::unless_chosen(&none).answer.is_some());
        } else if !cfg!(target_os = "macos") {
            assert!(Read::start().answer.is_none());
        }
    }

    #[test]
    fn the_source_names_the_system_it_reads() {
        let want = if cfg!(target_os = "macos") {
            "macOS Reduce Motion"
        } else {
            "the desktop's reduced motion"
        };
        assert_eq!(Source::System.name(), want);
    }

    /// Stand-ins for `gdbus` and `gsettings` in a folder of their own,
    /// with those bodies. Each also leaves a file named after itself in
    /// the folder, so a test can tell whether it ran.
    fn desktop_stand_ins(name: &str, gdbus: &str, gsettings: &str) -> (PathBuf, PathBuf, PathBuf) {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!(
            "tiles-motion-desktop-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |program: &str, body: &str| {
            let path = dir.join(program);
            std::fs::write(
                &path,
                format!("#!/bin/sh\ntouch \"$(dirname \"$0\")/ran-{program}\"\n{body}\n"),
            )
            .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
            path
        };
        let (portal, settings) = (write("gdbus", gdbus), write("gsettings", gsettings));
        (dir, portal, settings)
    }

    /// The desktop portal's `org.freedesktop.appearance reduced-motion`, as
    /// `gdbus call` prints it: 1 is reduced motion; any other number is no
    /// preference, which decides nothing, and anything else is unreadable.
    #[test]
    fn the_portal_says_reduced_motion_with_a_1() {
        assert_eq!(portal_reduces(Some("(<uint32 1>,)\n")), Some(true));
        assert_eq!(portal_reduces(Some("(<uint32 0>,)\n")), None);
        assert_eq!(
            portal_reduces(Some("(<uint32 2>,)\n")),
            None,
            "an unknown value is no preference"
        );
        assert_eq!(portal_reduces(Some("")), None);
        assert_eq!(portal_reduces(Some("(<'reduce'>,)\n")), None);
        assert_eq!(portal_reduces(None), None);
    }

    /// GNOME's `org.gnome.desktop.interface enable-animations`, as
    /// `gsettings get` prints it: `false` reduces motion, `true` does not;
    /// anything else is unreadable.
    #[test]
    fn gnome_animations_off_reduce_motion() {
        assert_eq!(animations_reduce(Some("false\n")), Some(true));
        assert_eq!(animations_reduce(Some("true\n")), Some(false));
        assert_eq!(animations_reduce(Some("")), None);
        assert_eq!(animations_reduce(Some("No such schema\n")), None);
        assert_eq!(animations_reduce(None), None);
    }

    /// The portal is asked first and its reduced motion stands; where it
    /// says no preference or cannot answer, GNOME's own setting is read.
    #[test]
    fn the_desktop_is_read_from_the_portal_then_gnome() {
        let read = |name: &str, gdbus: &str, gsettings: &str| {
            let (dir, portal, settings) = desktop_stand_ins(name, gdbus, gsettings);
            let answer =
                Read::start_asking(desktop(portal, settings), Duration::from_secs(5)).answer();
            let asked = dir.join("ran-gsettings").exists();
            assert!(
                dir.join("ran-gdbus").exists(),
                "{name}: the portal is asked first"
            );
            let _ = std::fs::remove_dir_all(dir);
            (answer, asked)
        };
        assert_eq!(
            read("portal-1", "echo '(<uint32 1>,)'", "echo true"),
            (Some(true), false)
        );
        assert_eq!(
            read("portal-0-gnome-off", "echo '(<uint32 0>,)'", "echo false"),
            (Some(true), true),
            "the portal's no preference leaves GNOME's animations off to reduce"
        );
        assert_eq!(
            read("portal-0-gnome-on", "echo '(<uint32 0>,)'", "echo true"),
            (Some(false), true)
        );
        assert_eq!(
            read("portal-0-no-gnome", "echo '(<uint32 0>,)'", "exit 1"),
            (None, true)
        );
        assert_eq!(
            read(
                "no-portal",
                "echo 'No such interface' >&2; exit 1",
                "echo false"
            ),
            (Some(true), true)
        );
        assert_eq!(read("gnome-on", "exit 1", "echo true"), (Some(false), true));
        assert_eq!(read("neither", "exit 1", "exit 1"), (None, true));
    }

    /// Both reads share the one deadline: a portal that never answers is
    /// killed at it, and GNOME's setting is then not read at all.
    #[test]
    fn the_desktop_reads_share_one_deadline() {
        let (dir, portal, settings) =
            desktop_stand_ins("slow-portal", "exec sleep 6", "echo false");
        let deadline = Duration::from_millis(300);
        let start = Instant::now();
        let answer = Read::start_asking(desktop(portal, settings), deadline).answer();
        let waited = start.elapsed();
        assert_eq!(answer, None, "past the deadline the setting is unreadable");
        assert!(
            waited <= deadline + Duration::from_millis(200),
            "waited {waited:?} on a read with a {deadline:?} deadline"
        );
        std::thread::sleep(Duration::from_millis(500));
        assert!(
            !dir.join("ran-gsettings").exists(),
            "GNOME's setting was read after the deadline"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The launch's stall: `defaults` that takes 5.5 s or more. The launch
    /// waits no longer than the deadline from the read's start, takes the
    /// setting as unreadable, and the stand-in is killed. The read's thread
    /// answers only after it has killed and reaped its program, and a pid
    /// the stand-in wrote must be gone.
    #[test]
    fn a_slow_read_is_waited_for_no_longer_than_its_deadline_and_killed() {
        let (dir, slow) = stand_in("slow", "echo $$ > \"$(dirname \"$0\")/pid\"; exec sleep 6");
        let deadline = Duration::from_millis(300);
        let Read {
            answer: original_answer,
            start: read_start,
            deadline: read_deadline,
        } = Read::start_with(slow, deadline);
        let original = original_answer.unwrap();
        let (send_answer, receive_answer) = mpsc::channel();
        let (send_done, receive_done) = mpsc::channel();
        std::thread::spawn(move || {
            // Pass the answer on from this thread so that it can also say
            // when the read's thread is done, after `answer()` has given up.
            if let Ok(answer) = original.recv() {
                let _ = send_answer.send(answer);
            }
            let _ = send_done.send(());
        });
        let read = Read {
            answer: Some(receive_answer),
            start: read_start,
            deadline: read_deadline,
        };
        let start = Instant::now();
        assert_eq!(read.answer(), None, "a read past its deadline means on");
        let waited = start.elapsed();
        assert!(
            waited <= deadline + Duration::from_millis(200),
            "waited {waited:?} on a read with a {deadline:?} deadline"
        );
        receive_done
            .recv_timeout(Duration::from_secs(2))
            .expect("the slow read was not killed");
        if let Some(pid) = std::fs::read_to_string(dir.join("pid"))
            .ok()
            .and_then(|pid| pid.trim().parse::<i32>().ok())
        {
            let pid = rustix::process::Pid::from_raw(pid).unwrap();
            assert!(
                rustix::process::test_kill_process(pid).is_err(),
                "the slow read was not killed"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_real_read_answers_within_its_deadline() {
        let start = Instant::now();
        let _ = Read::start().answer();
        assert!(start.elapsed() <= super::DEADLINE + Duration::from_millis(200));
    }
}
