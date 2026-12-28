//! A card in a window of its own for `tiles open` (ADR-023), and the
//! companion window `tiles run` keeps on the text route (ADR-046,
//! [`crate::companion`]): on macOS the system's `osascript` runs
//! `window.js`, a native window around the card's PNG, so nothing is
//! compiled or installed for it. `tiles open`'s window outlives the command
//! and closes with Cmd-W; its Copy and Download buttons, and Cmd-C and
//! Cmd-S, run `tiles copy <id>` and `tiles save <id>` (ADR-217). `tiles
//! open` says the window opened only once the script prints [`READY`].

use std::fs::File;
use std::io::{BufRead as _, BufReader, Read as _, Seek as _};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

pub(crate) const SCRIPT: &str = include_str!("window.js");
pub(crate) const OSASCRIPT: &str = "/usr/bin/osascript";

/// How `window.js` starts, so `tiles copy` and `tiles save` know the window
/// that runs them for a button (ADR-217).
pub(crate) const MARK: &str = "// tiles open";

/// The environment variable that, set to `off`, `0`, `false` or `no`, keeps
/// `tiles open` and `tiles run` from opening a window, for scripts, tests
/// and users who want none.
pub const ENV_WINDOW: &str = "TILES_WINDOW";

/// Whether [`ENV_WINDOW`] leaves windows on: unset, or anything but `off`,
/// `0`, `false` or `no` in any case.
pub fn on(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(ENV_WINDOW).is_none_or(|v| {
        !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "off" | "0" | "false" | "no"
        )
    })
}

/// The line `window.js` prints once `tiles open`'s window is up.
const READY: &str = "tiles window ready";

/// How long `tiles open` waits for [`READY`] before it says the window did
/// not open: `osascript` starts and loads `AppKit` in a second or two.
const READY_WITHIN: Duration = Duration::from_secs(10);

/// Whether `tiles open` opens a window: on macOS, in a plain shell, unless
/// [`ENV_WINDOW`] turns windows off ([`on`]). Inside `tiles run`, where `TILES_DRAW` is set, a
/// card is shown in the terminal and never in a window, so a model that
/// runs `tiles open` on the user's behalf opens nothing on their desktop
/// (ADR-027).
pub fn wanted(env: &dyn Fn(&str) -> Option<String>) -> bool {
    cfg!(target_os = "macos") && env("TILES_DRAW").is_none() && on(env)
}

/// The `osascript` call that shows `png` titled `title`, in the light or
/// dark window appearance, with buttons that run the `tiles` program at
/// `tiles` as `tiles copy <id>` and `tiles save <id>` for card `id`. The
/// paths, title and id go as arguments, never into the script. A button is
/// the person's own click, so the commands run outside any `tiles run`
/// session, whatever shell opened the window (ADR-217). Only when `debug`,
/// as in a debug build, does `TILES_WINDOW_PRESS` reach the window, so a
/// release window never presses its own button (ADR-218).
fn command(png: &Path, title: &str, light: bool, tiles: &Path, id: &str, debug: bool) -> Command {
    let mut cmd = Command::new(OSASCRIPT);
    cmd.args(["-l", "JavaScript", "-e", SCRIPT])
        .arg(png)
        .arg(tiles_term::sanitize::line(title, 200))
        .arg(if light { "light" } else { "dark" })
        .arg(tiles)
        .arg(id)
        .env_remove("TILES_RUN")
        .env_remove("TILES_DRAW");
    if !debug {
        cmd.env_remove("TILES_WINDOW_PRESS");
    }
    cmd
}

/// The `osascript` call that runs the companion window over `file`, the
/// card it shows, beside the front window of the app `bundle` names (the
/// frontmost app when empty). It never activates: `window.js` opens a
/// non-activating panel and orders it front without taking focus.
pub fn follow_command(file: &Path, bundle: &str) -> Command {
    let mut cmd = Command::new(OSASCRIPT);
    cmd.args(["-l", "JavaScript", "-e", SCRIPT, "follow"])
        .arg(file)
        .arg(tiles_term::sanitize::line(bundle, 200));
    cmd
}

/// Shows `png`, card `id`'s picture, in a window of its own titled
/// `title`, with Copy and Download buttons that run this program's `tiles
/// copy` and `tiles save` for `id`, and returns once the window is up. The
/// window runs in its own process group, so it stays when the command or
/// the terminal ends; its stderr goes to an unlinked file that outlives the
/// command, read only when it fails to open.
///
/// # Errors
///
/// When `osascript` cannot start, ends with an error, or does not say the
/// window is up within [`READY_WITHIN`], when it is stopped.
pub fn show(png: &Path, title: &str, light: bool, id: &str) -> Result<(), String> {
    let tiles = std::env::current_exe().map_err(|e| format!("cannot find this program: {e}"))?;
    let log = png.with_file_name(format!(".window.{}.err", std::process::id()));
    let err = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&log)
        .map_err(|e| format!("cannot start {OSASCRIPT}: {e}"))?;
    let _ = std::fs::remove_file(&log);
    launch(
        command(png, title, light, &tiles, id, cfg!(debug_assertions)),
        err,
        READY_WITHIN,
    )
    .map(drop)
}

/// Starts `cmd` in a process group of its own, its stderr into `err`, and
/// returns it once it prints [`READY`] as its first line. It is stopped,
/// by its own handle, when it has not said so after `within`.
///
/// # Errors
///
/// When it cannot start, ends or prints something else first (with what
/// it wrote to `err`), or is stopped for taking too long.
fn launch(mut cmd: Command, mut err: File, within: Duration) -> Result<Child, String> {
    let program = cmd.get_program().to_string_lossy().into_owned();
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(
            err.try_clone()
                .map_err(|e| format!("cannot start {program}: {e}"))?,
        )
        .process_group(0);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("cannot start {program}: {e}"))?;
    let Some(out) = child.stdout.take() else {
        return Err(format!("cannot read {program}"));
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(out).read_line(&mut line);
        let _ = tx.send(line);
    });
    let start = Instant::now();
    let step = Duration::from_millis(50);
    let mut ending = false;
    loop {
        if ending {
            std::thread::sleep(step);
        } else {
            match rx.recv_timeout(step) {
                Ok(line) if line.trim_end() == READY => return Ok(child),
                Ok(_) | Err(RecvTimeoutError::Disconnected) => ending = true,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        if ending
            && let Some(status) = child
                .try_wait()
                .map_err(|e| format!("cannot follow {program}: {e}"))?
        {
            let mut said = String::new();
            if err.rewind().is_ok() {
                let _ = err.read_to_string(&mut said);
            }
            return Err(format!(
                "the window did not open ({status}): {}",
                tiles_term::sanitize::line(said.trim(), 300)
            ));
        }
        if start.elapsed() >= within {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "the window did not open: {program} gave no sign of it within {} s, \
                 and was stopped",
                within.as_secs_f32().round()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use std::fs::File;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::{ENV_WINDOW, READY, command, follow_command, launch, on, wanted};

    /// A file for a child's stderr, already unlinked.
    fn stderr_file(name: &str) -> File {
        let path = std::env::temp_dir().join(format!("tiles-window-{name}-{}", std::process::id()));
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        file
    }

    fn sh(script: &str) -> Command {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[test]
    fn the_window_is_up_only_once_the_script_says_so() {
        let mut child = launch(
            sh(&format!("sleep 0.3; echo '{READY}'; sleep 30")),
            stderr_file("up"),
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(child.try_wait().unwrap().is_none(), "the window stays open");
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[test]
    fn a_script_that_fails_says_why() {
        let e = launch(
            sh("echo 'execution error: cannot read the card picture' >&2; exit 1"),
            stderr_file("fails"),
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert!(e.starts_with("the window did not open"), "{e}");
        assert!(e.contains("cannot read the card picture"), "{e}");
        let e = launch(
            sh("echo hello; exit 0"),
            stderr_file("other"),
            Duration::from_secs(10),
        )
        .unwrap_err();
        assert!(e.starts_with("the window did not open"), "{e}");
    }

    #[test]
    fn a_window_that_never_comes_up_is_stopped_and_reported() {
        // As the script hung on some Macs: running, silent, no window.
        let pid_file =
            std::env::temp_dir().join(format!("tiles-window-hang-{}", std::process::id()));
        let started = Instant::now();
        let e = launch(
            sh(&format!("echo $$ > '{}'; sleep 30", pid_file.display())),
            stderr_file("hang"),
            Duration::from_millis(500),
        )
        .unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "it did not wait the hang out"
        );
        assert!(e.contains("did not open") && e.contains("stopped"), "{e}");
        let pid = std::fs::read_to_string(&pid_file).unwrap();
        std::fs::remove_file(&pid_file).unwrap();
        let alive = Command::new("kill")
            .args(["-0", pid.trim()])
            .status()
            .unwrap()
            .success();
        assert!(!alive, "the silent script was stopped");
    }

    #[test]
    fn the_path_and_title_go_as_arguments_after_the_script() {
        let cmd = command(
            Path::new("/c/a1b2c3.png"),
            "Rev\u{1b}]0;x\u{7} \"$(no)\"",
            true,
            Path::new("/opt/my tools/tiles"),
            "a1b2c3",
            true,
        );
        assert_eq!(cmd.get_program(), "/usr/bin/osascript");
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&args[..3], ["-l", "JavaScript", "-e"]);
        assert!(args[3].contains("function run(argv)"));
        assert_eq!(args[4], "/c/a1b2c3.png");
        assert!(!args[5].contains('\u{1b}') && !args[5].contains('\u{7}'));
        assert!(args[5].contains("\"$(no)\""), "kept as text: {}", args[5]);
        assert_eq!(args[6], "light");
        // The buttons run this program on this card (ADR-217).
        assert_eq!(args[7], "/opt/my tools/tiles");
        assert_eq!(args[8], "a1b2c3");
        assert_eq!(args.len(), 9);
        // They run as the person's, outside any session, and the commands
        // know the window by how its script starts.
        for k in ["TILES_RUN", "TILES_DRAW"] {
            assert!(cmd.get_envs().any(|(n, v)| n == k && v.is_none()), "{k}");
        }
        assert!(args[3].starts_with(super::MARK), "{}", &args[3][..40]);
    }

    #[test]
    fn a_release_window_never_presses_its_own_button() {
        let press = |debug: bool| {
            command(
                Path::new("/c/a1b2c3.png"),
                "Revenue",
                true,
                Path::new("/opt/tiles"),
                "a1b2c3",
                debug,
            )
            .get_envs()
            .find(|(n, _)| *n == "TILES_WINDOW_PRESS")
            .map(|(_, v)| v.is_none())
        };
        assert_eq!(press(false), Some(true), "a release build removes it");
        assert_eq!(press(true), None, "a debug build passes it on as it is");
    }

    #[test]
    fn the_window_is_off_when_asked_inside_a_session_and_off_macos() {
        assert_eq!(wanted(&|_| None), cfg!(target_os = "macos"));
        assert!(!wanted(&|k| (k == ENV_WINDOW).then(|| "off".into())));
        for off in ["off", "0", "false", "no", " No ", "OFF"] {
            assert!(!on(&|k| (k == ENV_WINDOW).then(|| off.into())), "{off:?}");
        }
        for still in ["on", "1", "yes", ""] {
            assert!(
                on(&|k| (k == ENV_WINDOW).then(|| still.into())),
                "{still:?}"
            );
        }
        assert!(
            !wanted(&|k| (k == "TILES_DRAW").then(|| "block".into())),
            "inside tiles run the card is shown in the terminal"
        );
    }

    #[test]
    fn the_companion_window_takes_its_mode_file_and_terminal_as_arguments() {
        let cmd = follow_command(Path::new("/c/run/7/window"), "com.apple.Terminal\u{1b}[2J");
        assert_eq!(cmd.get_program(), "/usr/bin/osascript");
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&args[..3], ["-l", "JavaScript", "-e"]);
        assert_eq!(
            args[4], "follow",
            "a plain word: osascript takes --follow as its own option"
        );
        assert_eq!(args[5], "/c/run/7/window");
        assert!(!args[6].contains('\u{1b}'), "{}", args[6]);
        assert_eq!(args.len(), 7);
    }

    /// Runs `window.js` with `run` replaced by one that returns `expr` as
    /// JSON, so the placement maths runs in the same JavaScript for
    /// Automation the window does.
    #[cfg(target_os = "macos")]
    fn evaluate(expr: &str) -> serde_json::Value {
        let out = std::process::Command::new(super::OSASCRIPT)
            .args(["-l", "JavaScript", "-e", super::SCRIPT, "-e"])
            .arg(format!(
                "function run() {{ return JSON.stringify({expr}); }}"
            ))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }

    #[cfg(target_os = "macos")]
    fn within(rect: &serde_json::Value, x: f64, top: f64, width: f64, height: f64) -> bool {
        let at = |k: &str| rect[k].as_f64().unwrap();
        x >= at("x")
            && x + width <= at("x") + at("w")
            && top - height >= at("y")
            && top <= at("y") + at("h")
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_wider_card_shifts_the_window_back_inside_the_screen() {
        // Terminal fills the left two thirds of a 1512 pt laptop screen; a
        // narrow chart opens right of it, then a 944 pt dashboard follows.
        let v = evaluate(
            "(() => {
              const laptop = { frame: { x: 0, y: 0, w: 1512, h: 982 },
                visible: { x: 0, y: 0, w: 1512, h: 945 }, scale: 2 };
              const first = place([laptop], 0, { x: 0, y: 37, w: 1008, h: 900 }, { w: 640, h: 400 });
              const titleBar = 28;
              return { first: fitWindow(first, { w: 640, h: 400 }, laptop, titleBar),
                at: fitWindow(first, { w: 1888, h: 1200 }, laptop, titleBar),
                screen: laptop.visible, titleBar: titleBar };
            })()",
        );
        let n = |p: &serde_json::Value, k: &str| p[k].as_f64().unwrap();
        let bar = n(&v, "titleBar");
        let first = &v["first"];
        assert_eq!(n(first, "x"), 1020.0, "right of the terminal: {v}");
        assert_eq!((n(first, "w"), n(first, "h")), (320.0, 200.0));
        assert!(
            within(
                &v["screen"],
                n(first, "x"),
                n(first, "top"),
                320.0,
                200.0 + bar
            ),
            "{v}"
        );
        let at = &v["at"];
        assert_eq!((n(at, "w"), n(at, "h")), (944.0, 600.0), "{v}");
        assert_eq!(n(at, "x"), 1512.0 - 944.0, "flush with the right edge: {v}");
        assert_eq!(n(at, "top"), n(first, "top"), "the top stays: {v}");
        assert!(
            within(&v["screen"], n(at, "x"), n(at, "top"), 944.0, 600.0 + bar),
            "{v}"
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_card_is_sized_for_the_screen_that_gets_the_window() {
        // A 2x laptop is the main screen; Terminal sits on a 1x external
        // monitor to its right, so the card is twice as wide there.
        let v = evaluate(
            "(() => {
              const laptop = { frame: { x: 0, y: 0, w: 1512, h: 982 },
                visible: { x: 0, y: 0, w: 1512, h: 945 }, scale: 2 };
              const external = { frame: { x: 1512, y: 0, w: 1920, h: 1080 },
                visible: { x: 1512, y: 0, w: 1920, h: 1055 }, scale: 1 };
              return { at: place([laptop, external], 0, { x: 1512, y: -73, w: 1280, h: 1000 },
                { w: 800, h: 500 }), screen: external.visible };
            })()",
        );
        let at = &v["at"];
        let n = |k: &str| at[k].as_f64().unwrap();
        assert_eq!(at["screen"], 1, "{v}");
        assert_eq!((n("w"), n("h")), (800.0, 500.0), "points at 1x: {v}");
        assert!(
            within(&v["screen"], n("x"), n("top"), n("w"), n("h")),
            "{v}"
        );
        assert_eq!(n("x"), 1512.0 + 1920.0 - 800.0, "no room beside it: {v}");
    }
}
