//! The shell wiring end to end (ADR-069): `tiles setup` wires zsh after its
//! one question and a second run changes nothing, `tiles doctor` says so,
//! and `tiles shell off` gives the `.zshrc` back byte for byte. `tiles run
//! --from-shell` passes a one-shot use to the harness untouched, starts an
//! interactive one with Tiles loaded, starts the harness plain when Tiles
//! fails before it, and keeps the harness's exit status. The script setup
//! writes, run by each of zsh, bash and fish found on this machine, starts a
//! harness typed in a terminal through the `tiles` that ran setup, with no
//! `tiles` on `PATH` or an older one ahead of it, and starts it plain when
//! its input is not a terminal, inside `tiles run`, or once that `tiles` is
//! gone, and a bash that is no login shell finds it wired too. A harness
//! not on `PATH` at setup gets no function, so the shell runs it itself,
//! until setup runs again. A `pi` that answers `--version` as another
//! program never gets one, and a `pi` that gives no answer in time gets one
//! anyway.

use std::io::Read as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A machine with a stub `pi` on `PATH` that prints its arguments and
/// `TILES_RUN`, and exits with `PI_EXIT`.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tiles-shell-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["home", "path", "config", "cache"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    stub_pi(&root);
    root
}

/// The stub `pi` on the machine's `PATH`: it answers `--version` as Pi
/// 1.4.0, and otherwise prints its arguments and `TILES_RUN`.
fn stub_pi(root: &Path) {
    let pi = root.join("path/pi");
    std::fs::write(
        &pi,
        "#!/bin/sh\n[ \"$1\" = --version ] && { echo 1.4.0; exit 0; }\necho \"pi [$*] TILES_RUN=[$TILES_RUN]\"\nexit \"${PI_EXIT:-0}\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&pi, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The environment `tiles` runs in on the machine: zsh as the login shell.
fn command(root: &Path, program: &str) -> Command {
    let mut c = Command::new(program);
    c.env_clear()
        .env("HOME", root.join("home"))
        .env("SHELL", "/bin/zsh")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                Path::new(TILES).parent().unwrap().display()
            ),
        )
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_STATE_DIR", root.join("config"))
        .env("TILES_CACHE_DIR", root.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TERM_PROGRAM", "WarpTerminal")
        .current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c
}

fn tiles(root: &Path, args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = command(root, TILES)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()
        .unwrap();
    if let Some(text) = stdin {
        use std::io::Write as _;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn setup_wires_zsh_once_and_shell_off_gives_the_zshrc_back() {
    let root = machine("setup");
    let zshrc = root.join("home/.zshrc");
    let script = root.join("config/shell.sh");
    let before = b"export EDITOR=vim\nalias ll='ls -l'";
    std::fs::write(&zshrc, before).unwrap();

    let out = tiles(&root, &["setup"], Some("n\n"));
    let said = text(&out);
    assert!(
        said.contains("Set up Tiles for Pi, and add it to zsh? [y/N] "),
        "{said}"
    );
    assert!(
        said.contains("  Shell          (skipped: you answered no)"),
        "{said}"
    );
    assert_eq!(std::fs::read(&zshrc).unwrap(), before);
    assert!(!script.exists());

    let out = tiles(&root, &["setup"], Some("y\n"));
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("  Shell          (added Tiles to zsh; open a new terminal tab to use it)"),
        "{said}"
    );
    assert!(said.ends_with("Tiles is installed.\n"), "{said}");
    let wired = std::fs::read_to_string(&zshrc).unwrap();
    assert_eq!(
        wired,
        format!(
            "export EDITOR=vim\nalias ll='ls -l'\n# Added by tiles setup: plain claude, codex, opencode and pi draw cards; tiles shell off removes it\nif [ -r '{0}' ]; then . '{0}'; fi\n",
            script.display()
        )
    );
    assert!(
        std::fs::read_to_string(&script)
            .unwrap()
            .contains("function pi {")
    );

    let out = tiles(&root, &["setup"], None);
    let said = text(&out);
    assert!(
        said.contains("  Shell          (already set up in zsh)"),
        "{said}"
    );
    assert!(!said.contains("[y/N]"), "{said}");
    assert_eq!(std::fs::read_to_string(&zshrc).unwrap(), wired);

    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(
        doctor.contains(&format!(
            "\n  shell: Tiles is in zsh ({}): ",
            zshrc.display()
        )),
        "{doctor}"
    );
    let bare = tiles(&root, &["shell"], None);
    assert_eq!(bare.status.code(), Some(2));
    assert_eq!(
        text(&bare),
        "tiles: the shell commands are tiles shell off and tiles shell on\nSee tiles shell --help.\n"
    );

    let out = tiles(&root, &["shell", "off", "--dry-run"], None);
    assert!(
        text(&out).contains("would remove the Tiles lines from"),
        "{}",
        text(&out)
    );
    assert_eq!(std::fs::read_to_string(&zshrc).unwrap(), wired);

    let out = tiles(&root, &["shell", "off"], None);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains(&format!("deleted {}", script.display())),
        "{said}"
    );
    assert_eq!(std::fs::read(&zshrc).unwrap(), before, "byte for byte");
    assert!(!script.exists());
    let said = text(&tiles(&root, &["shell", "off"], None));
    assert!(said.starts_with("Nothing to remove"), "{said}");
    let doctor = text(&tiles(&root, &["doctor"], None));
    assert!(
        doctor.contains("\n  shell: Tiles is not in zsh yet, "),
        "{doctor}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-192: when `tiles shell off` cannot save that the shell is off, it
/// still removes the wiring but never says that installs and updates leave
/// it so: one error line says the next one adds the lines back, and it
/// exits 1. A folder where the settings file goes makes the save fail
/// whoever runs the test, root included.
#[test]
fn shell_off_that_cannot_save_the_setting_never_says_installs_leave_it_off() {
    let root = machine("off-unsaved");
    let zshrc = root.join("home/.zshrc");
    let before = "export EDITOR=vim\n";
    std::fs::write(&zshrc, before).unwrap();
    let out = tiles(&root, &["setup"], Some("y\n"));
    assert!(out.status.success(), "{}", text(&out));
    std::fs::create_dir_all(root.join("config/config.json/held")).unwrap();

    for removed in [true, false] {
        let out = tiles(&root, &["shell", "off"], None);
        let (said, err) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert_eq!(out.status.code(), Some(1), "{said}{err}");
        assert!(!said.contains("Installs and updates leave"), "{said}");
        assert!(!said.contains("Open a new terminal tab"), "{said}");
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(
            err.ends_with("; the next install or update adds the shell lines back\n"),
            "{err}"
        );
        if removed {
            assert!(said.contains("deleted "), "{said}");
        } else {
            assert_eq!(said, "", "nothing was wired the second time");
        }
        assert_eq!(std::fs::read_to_string(&zshrc).unwrap(), before);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_one_shot_use_from_the_shell_reaches_the_harness_untouched() {
    let root = machine("aside");
    let out = tiles(
        &root,
        &["run", "--from-shell", "pi", "-p", "a b", "--mode", "json"],
        None,
    );
    assert_eq!(text(&out), "pi [-p a b --mode json] TILES_RUN=[]\n");
    assert!(out.status.success());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_interactive_session_from_the_shell_starts_with_tiles_loaded() {
    let root = machine("loaded");
    let out = tiles(&root, &["run", "--from-shell", "pi", "--model", "x"], None);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let line = said.lines().find(|l| l.starts_with("pi [")).unwrap();
    assert!(line.starts_with("pi [-e "), "{said}");
    assert!(
        line.ends_with("/pi/index.ts --model x] TILES_RUN=[1]"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Pi 1.7.0 hands a terminal restoring a session the `-e` it started with,
/// and a terminal that restores it through the shell passes that back.
#[test]
fn a_restored_pi_session_from_the_shell_loads_the_extension_once_from_a_path_that_outlives_the_run()
{
    let root = machine("restored");
    let kept = root.join("cache/pi/index.ts");
    let stale = root.join("cache/run/1/pi/index.ts");
    for named in [&stale, &kept] {
        let out = tiles(
            &root,
            &[
                "run",
                "--from-shell",
                "pi",
                "--session",
                "s",
                "-e",
                named.to_str().unwrap(),
            ],
            None,
        );
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        assert!(
            said.contains(&format!(
                "pi [-e {} --session s] TILES_RUN=[1]",
                kept.display()
            )),
            "{said}"
        );
        assert!(kept.is_file(), "{said}");
        assert_eq!(
            std::fs::read_dir(root.join("cache/run")).unwrap().count(),
            0,
            "{said}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_tiles_that_fails_before_the_harness_starts_it_plain() {
    let root = machine("broken");
    // A cache that is a file: tiles run cannot open it.
    let cache = root.join("cache-file");
    std::fs::write(&cache, "").unwrap();
    let out = command(&root, TILES)
        .args(["run", "--from-shell", "pi", "--model", "x"])
        .env("TILES_CACHE_DIR", &cache)
        .env("PI_EXIT", "3")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = text(&out);
    assert_eq!(out.status.code(), Some(3), "{said}");
    assert!(
        String::from_utf8_lossy(&out.stderr).ends_with("; starting pi without Tiles\n"),
        "{said}"
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "pi [--model x] TILES_RUN=[]\n"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_exit_status_and_a_missing_harness_read_as_the_shell_would() {
    let root = machine("status");
    let out = command(&root, TILES)
        .args(["run", "--from-shell", "pi", "-p", "x"])
        .env("PI_EXIT", "7")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    let out = command(&root, TILES)
        .args(["run", "--from-shell", "pi"])
        .env("PI_EXIT", "5")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(5), "{}", text(&out));
    let out = tiles(&root, &["run", "--from-shell", "codex"], None);
    assert_eq!(out.status.code(), Some(127));
    assert_eq!(text(&out), "codex: command not found\n");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_script_runs_the_harness_plain_when_its_input_is_not_a_terminal() {
    let root = machine("script");
    assert!(tiles(&root, &["setup", "--yes"], None).status.success());
    let script = root.join("config/shell.sh");
    let mut ran = 0;
    for shell in ["/bin/zsh", "/bin/bash", "/usr/bin/zsh", "/usr/bin/bash"] {
        if !Path::new(shell).exists() {
            continue;
        }
        let out = command(&root, shell)
            .arg("-c")
            .arg(format!(". '{}' && type pi && pi 'a b' c", script.display()))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = text(&out);
        assert!(out.status.success(), "{shell}: {said}");
        assert!(said.contains("function"), "{shell}: {said}");
        assert!(
            said.ends_with("pi [a b c] TILES_RUN=[]\n"),
            "{shell}: {said}"
        );
        ran += 1;
    }
    assert!(ran > 0, "no zsh or bash here");
    let _ = std::fs::remove_dir_all(&root);
}

/// A machine wired by `tiles setup --yes` run as `bin/tiles`, a link to the
/// binary under test, from a `PATH` that names it first; a fish config
/// directory makes setup write the fish script too.
fn wired(name: &str) -> PathBuf {
    let root = machine(name);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("home/.config/fish")).unwrap();
    std::os::unix::fs::symlink(TILES, root.join("bin/tiles")).unwrap();
    set_up(&root);
    root
}

/// Runs `tiles setup --yes` as the machine's `bin/tiles`, first on `PATH`.
fn set_up(root: &Path) {
    let out = command(root, root.join("bin/tiles").to_str().unwrap())
        .arg("setup")
        .arg("--yes")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("bin").display(),
                root.join("path").display()
            ),
        )
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out));
}

/// Each shell found here with the line that reads Tiles' script for it.
fn shells(root: &Path) -> Vec<(&'static str, String)> {
    let sh = format!(". '{}' &&", root.join("config/shell.sh").display());
    let fish = format!(
        "source '{}'; and",
        root.join("home/.config/fish/conf.d/tiles.fish").display()
    );
    [
        ("/bin/zsh", &sh),
        ("/usr/bin/zsh", &sh),
        ("/bin/bash", &sh),
        ("/usr/bin/bash", &sh),
        ("/opt/homebrew/bin/fish", &fish),
        ("/usr/local/bin/fish", &fish),
        ("/usr/bin/fish", &fish),
    ]
    .into_iter()
    .filter(|(shell, _)| Path::new(shell).exists())
    .map(|(shell, read)| (shell, read.clone()))
    .collect()
}

/// Types `pi 'a b'` in `shell` after `read`, with standard input and output
/// a pseudo-terminal and `path` as `PATH`, and returns all it wrote.
fn at_prompt(root: &Path, shell: &str, read: &str, path: &str, run: Option<&str>) -> String {
    let (mut pty, pts) = pty_process::blocking::open().unwrap();
    pty.resize(pty_process::Size::new(24, 80)).unwrap();
    let mut c = pty_process::blocking::Command::new(shell);
    if shell.ends_with("fish") {
        c = c.arg("--no-config");
    }
    c = c
        .arg("-c")
        .arg(format!("{read} pi 'a b'"))
        .env_clear()
        .env("HOME", root.join("home"))
        .env("SHELL", "/bin/zsh")
        .env("PATH", path)
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_STATE_DIR", root.join("config"))
        .env("TILES_CACHE_DIR", root.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TERM_PROGRAM", "WarpTerminal")
        .env("TERM", "xterm-256color")
        .current_dir(root);
    if let Some(run) = run {
        c = c.env("TILES_RUN", run);
    }
    let mut child = c.spawn(pts).unwrap();
    let mut out = Vec::new();
    let mut buf = vec![0u8; 65536];
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
        }
    }
    let _ = child.wait();
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn a_harness_typed_in_a_terminal_starts_through_the_tiles_that_ran_setup() {
    let root = wired("typed");
    let bare = "/usr/bin:/bin".to_string();
    let path = format!("{}:{bare}", root.join("path").display());
    let found = shells(&root);
    assert!(!found.is_empty(), "no zsh, bash or fish here");
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("pi [-e "),
            "{shell}, no tiles on PATH: {said}"
        );
        assert!(
            said.contains("/pi/index.ts a b] TILES_RUN=[1]"),
            "{shell}, no tiles on PATH: {said}"
        );
    }
    let old = root.join("old");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(
        old.join("tiles"),
        "#!/bin/sh\necho \"old tiles [$*]\"\nexit 2\n",
    )
    .unwrap();
    std::fs::set_permissions(old.join("tiles"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let ahead = format!("{}:{path}", old.display());
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &ahead, None);
        assert!(
            !said.contains("old tiles"),
            "{shell}, older copy ahead: {said}"
        );
        assert!(
            said.contains("/pi/index.ts a b] TILES_RUN=[1]"),
            "{shell}, older copy ahead: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_harness_typed_in_a_terminal_starts_plain_inside_tiles_run_or_once_its_tiles_is_gone() {
    let root = wired("typed-plain");
    let path = format!("{}:/usr/bin:/bin", root.join("path").display());
    let found = shells(&root);
    assert!(!found.is_empty(), "no zsh, bash or fish here");
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, Some("1"));
        assert!(
            said.contains("pi [a b] TILES_RUN=[1]"),
            "{shell}, inside tiles run: {said}"
        );
    }
    std::fs::remove_file(root.join("bin/tiles")).unwrap();
    let doctor = text(
        &command(&root, TILES)
            .arg("doctor")
            .stdin(Stdio::null())
            .output()
            .unwrap(),
    );
    assert!(
        doctor.contains(&format!(
            "but {} is missing, so pi typed in a new terminal tab starts without Tiles; run tiles setup",
            root.join("bin/tiles").display()
        )),
        "{doctor}"
    );
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("pi [a b] TILES_RUN=[]"),
            "{shell}, tiles gone: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_harness_missing_at_setup_gets_its_function_once_setup_runs_again() {
    let root = machine("later");
    std::fs::remove_file(root.join("path/pi")).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("home/.config/fish")).unwrap();
    std::os::unix::fs::symlink(TILES, root.join("bin/tiles")).unwrap();
    set_up(&root);
    stub_pi(&root);
    let path = format!("{}:/usr/bin:/bin", root.join("path").display());
    let found = shells(&root);
    assert!(!found.is_empty(), "no zsh, bash or fish here");
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("pi [a b] TILES_RUN=[]"),
            "{shell}, pi installed after setup: {said}"
        );
    }
    set_up(&root);
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("/pi/index.ts a b] TILES_RUN=[1]"),
            "{shell}, after setup again: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_pi_that_is_another_program_gets_no_function_and_keeps_its_name() {
    let root = machine("digits");
    std::fs::write(
        root.join("path/pi"),
        "#!/bin/sh\ncase \"$1\" in --version) echo 'pi (cln) 1.3' ;; *) echo \"digits [$*] TILES_RUN=[$TILES_RUN]\" ;; esac\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("home/.config/fish")).unwrap();
    std::os::unix::fs::symlink(TILES, root.join("bin/tiles")).unwrap();
    set_up(&root);
    let path = format!("{}:/usr/bin:/bin", root.join("path").display());
    let found = shells(&root);
    assert!(!found.is_empty(), "no zsh, bash or fish here");
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("digits [a b] TILES_RUN=[]"),
            "{shell}, another pi: {said}"
        );
    }
    let doctor = text(
        &command(&root, TILES)
            .arg("doctor")
            .stdin(Stdio::null())
            .output()
            .unwrap(),
    );
    assert!(
        doctor.contains(
            "; the pi on PATH answered --version as another program, so tiles setup leaves pi as it is"
        ),
        "{doctor}"
    );
    stub_pi(&root);
    set_up(&root);
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("/pi/index.ts a b] TILES_RUN=[1]"),
            "{shell}, Pi: {said}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_pi_whose_version_answer_never_comes_is_wired_anyway() {
    let root = machine("silent");
    std::fs::write(
        root.join("path/pi"),
        "#!/bin/sh\n[ \"$1\" = --version ] && exec sleep 30\necho \"pi [$*] TILES_RUN=[$TILES_RUN]\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::create_dir_all(root.join("home/.config/fish")).unwrap();
    std::os::unix::fs::symlink(TILES, root.join("bin/tiles")).unwrap();
    set_up(&root);
    let path = format!("{}:/usr/bin:/bin", root.join("path").display());
    let found = shells(&root);
    assert!(!found.is_empty(), "no zsh, bash or fish here");
    for (shell, read) in &found {
        let said = at_prompt(&root, shell, read, &path, None);
        assert!(
            said.contains("/pi/index.ts a b] TILES_RUN=[1]"),
            "{shell}, silent pi: {said}"
        );
    }
    let doctor = text(
        &command(&root, TILES)
            .arg("doctor")
            .stdin(Stdio::null())
            .output()
            .unwrap(),
    );
    assert!(
        doctor.contains(
            "; the pi on PATH gave no --version answer in time, so tiles setup sets up pi anyway"
        ),
        "{doctor}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// The login shells found here, one per name: a new terminal tab on a Mac
/// starts one with `-l -i`.
fn login_shells() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for shell in ["/bin/zsh", "/usr/bin/zsh", "/bin/bash", "/usr/bin/bash"] {
        let name = shell.rsplit('/').next();
        if Path::new(shell).exists() && !out.iter().any(|s| s.rsplit('/').next() == name) {
            out.push(shell);
        }
    }
    out
}

/// The line a new tab prints once its startup files are read, before the
/// line a test runs there.
const STARTED: &str = "tiles test: startup files read";

/// Runs `line` in a new login shell, as a new terminal tab starts `shell`:
/// a fresh `PATH` and the startup files in `HOME`. Its stdout holds only
/// what `line` printed. What the startup files print before that must be
/// what the same shell prints with a `HOME` that holds no Tiles files (an
/// empty `.zshrc` only, so zsh starts no new-user setup): what the machine
/// prints by itself, such as the sudo hint Ubuntu's `/etc/bash.bashrc`
/// gives a user in the sudo group, passes, and a line of Tiles' own fails.
fn new_tab(root: &Path, shell: &str, line: &str) -> Output {
    let run = |home: &Path, line: &str| {
        Command::new(shell)
            .args([
                "-l",
                "-i",
                "-c",
                &format!("printf '%s\\n' '{STARTED}'; {line}"),
            ])
            .env_clear()
            .env("HOME", home)
            .env("SHELL", shell)
            .env("PATH", "/usr/bin:/bin")
            .env("TERM", "dumb")
            .current_dir(root)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    };
    let mark = format!("{STARTED}\n");
    let at = |out: &Output| {
        out.stdout
            .windows(mark.len())
            .position(|w| w == mark.as_bytes())
            .unwrap_or_else(|| panic!("{shell} never ran {line:?}: {}", text(out)))
    };
    let bare = root.join("bare-home");
    std::fs::create_dir_all(&bare).unwrap();
    std::fs::write(bare.join(".zshrc"), "").unwrap();
    let host = run(&bare, ":");
    let _ = std::fs::remove_dir_all(&bare);
    let mut tab = run(&root.join("home"), line);
    let (tab_at, host_at) = (at(&tab), at(&host));
    assert_eq!(
        String::from_utf8_lossy(&tab.stdout[..tab_at]),
        String::from_utf8_lossy(&host.stdout[..host_at]),
        "{shell}: the startup files printed this before {line:?}, beyond what the machine's own print"
    );
    tab.stdout.drain(..tab_at + mark.len());
    tab
}

/// `tiles shell off` after setup put the folder of `installed` on `PATH`:
/// a new tab in `shell` no longer starts pi through Tiles, still finds
/// `tiles` by name, so the last line names `tiles shell on` by name, and the
/// startup file `rc` keeps the lines that put the folder on `PATH`.
fn shell_off_leaves_tiles_on_path(root: &Path, shell: &str, installed: &Path, rc: &Path) {
    let name = shell.rsplit('/').next().unwrap();
    let wired = new_tab(root, shell, "type pi | grep -q function");
    assert!(
        wired.status.success(),
        "{name}, before shell off: {}",
        text(&wired)
    );
    let off = command(root, installed.to_str().unwrap())
        .args(["shell", "off"])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = text(&off);
    assert!(off.status.success(), "{name}: {said}");
    assert!(
        said.ends_with(
            "Open a new terminal tab: claude, codex, opencode and pi start plain there. Installs and updates leave them so; tiles shell on wires them again.\n"
        ),
        "{name}: {said}"
    );
    let tab = new_tab(root, shell, "command -v tiles");
    assert_eq!(
        String::from_utf8_lossy(&tab.stdout).trim(),
        installed.display().to_string(),
        "{name}, new tab after shell off: {}",
        text(&tab)
    );
    let plain = new_tab(root, shell, "type pi | grep -q function");
    assert!(
        !plain.status.success(),
        "{name}, after shell off: {}",
        text(&plain)
    );
    assert_eq!(path_lines(rc), 1, "{name}");
}

/// How many times `PATH` names `dir` in a new tab of `shell` after it
/// reads `file` once more.
fn read_twice(root: &Path, shell: &str, file: &Path, dir: &str) -> usize {
    let twice = new_tab(
        root,
        shell,
        &format!(". '{}'; printf '%s\\n' \"$PATH\"", file.display()),
    );
    String::from_utf8_lossy(&twice.stdout)
        .trim()
        .split(':')
        .filter(|d| *d == dir)
        .count()
}

/// How many times the startup file `rc` holds the lines that put `tiles`
/// on `PATH`.
fn path_lines(rc: &Path) -> usize {
    std::fs::read_to_string(rc)
        .unwrap()
        .matches("# Added by tiles setup to put tiles on PATH")
        .count()
}

/// A new Mac user's first minute: install.sh puts `tiles` in
/// `~/.local/bin`, which `PATH` does not name, and runs `tiles setup`,
/// answered y. A new terminal tab then finds `tiles`, so `tiles check`, the
/// README's next command, runs. A second setup there changes nothing,
/// reading the PATH file twice names the folder once, `tiles shell off`
/// turns the harnesses off but leaves `tiles` on `PATH`, and setup run
/// again in that same tab wires them again without a second PATH line.
#[test]
fn a_new_terminal_tab_after_setup_finds_tiles_installed_off_path() {
    let found = login_shells();
    assert!(!found.is_empty(), "no zsh or bash here");
    for shell in found {
        let name = shell.rsplit('/').next().unwrap();
        let root = machine(&format!("fresh-{name}"));
        let bin = root.join("home/.local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let installed = bin.join("tiles");
        if std::fs::hard_link(TILES, &installed).is_err() {
            std::fs::copy(TILES, &installed).unwrap();
        }
        let script = root.join("config/shell.sh");
        let path_sh = root.join("config/path.sh");
        let rc = root.join(if name == "zsh" {
            "home/.zshrc"
        } else {
            "home/.bash_profile"
        });
        let setup = |stdin: &str, path: &str| {
            use std::io::Write as _;
            let mut child = command(&root, installed.to_str().unwrap())
                .arg("setup")
                .env("SHELL", shell)
                .env("PATH", path)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(stdin.as_bytes())
                .unwrap();
            child.wait_with_output().unwrap()
        };
        let off_path = format!("{}:/usr/bin:/bin", root.join("path").display());

        let before = new_tab(&root, shell, "command -v tiles");
        assert!(!before.status.success(), "{name}: {}", text(&before));

        let out = setup("y\n", &off_path);
        let said = text(&out);
        assert!(out.status.success(), "{name}: {said}");
        let tab = new_tab(&root, shell, "command -v tiles");
        assert!(
            tab.status.success(),
            "{name}, new tab: {}\n{said}",
            text(&tab)
        );
        assert_eq!(
            String::from_utf8_lossy(&tab.stdout).trim(),
            installed.display().to_string(),
            "{name}, new tab"
        );

        let dir = bin.display().to_string();
        assert!(
            said.contains(&format!(
                "  Shell          (will add Tiles to {name}: pi, typed in a new terminal tab, starts with Tiles; it also adds {dir} to PATH)\n"
            )),
            "{name}: {said}"
        );
        assert!(
            said.contains(&format!(
                "  Tiles on PATH  (added {dir} to PATH; open a new terminal tab)\n"
            )),
            "{name}: {said}"
        );
        assert!(said.ends_with("Tiles is installed.\n"), "{name}: {said}");

        let wired = std::fs::read_to_string(&script).unwrap();
        let kept = std::fs::read_to_string(&path_sh).unwrap();
        let on_path = format!("{dir}:{off_path}");
        let again = setup("", &on_path);
        let again_said = text(&again);
        assert!(again.status.success(), "{name}: {again_said}");
        assert!(!again_said.contains("[y/N]"), "{name}: {again_said}");
        assert!(
            again_said.contains("  Shell          (already set up in "),
            "{name}: {again_said}"
        );
        assert_eq!(std::fs::read_to_string(&script).unwrap(), wired, "{name}");
        assert_eq!(std::fs::read_to_string(&path_sh).unwrap(), kept, "{name}");
        assert_eq!(path_lines(&rc), 1, "{name}");

        assert_eq!(read_twice(&root, shell, &path_sh, &dir), 1, "{name}");

        shell_off_leaves_tiles_on_path(&root, shell, &installed, &rc);
        let back = setup("y\n", &on_path);
        assert!(back.status.success(), "{name}: {}", text(&back));
        let tab = new_tab(&root, shell, "command -v tiles; type pi | grep -q function");
        assert!(tab.status.success(), "{name}: {}", text(&tab));
        assert!(
            String::from_utf8_lossy(&tab.stdout).starts_with(&format!("{}\n", installed.display())),
            "{name}, new tab after shell off and setup again in the same tab: {}",
            text(&tab)
        );
        assert_eq!(path_lines(&rc), 1, "{name}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// `shell.sh` exactly as `tiles setup` of v0.3.0 writes it for `tiles`, a
/// path with no quote in it, with `pi` and `claude` on `PATH`: no line that
/// puts the folder of `tiles` on `PATH`.
fn v0_3_0_script(tiles: &Path) -> String {
    format!(
        r#"# Added by tiles setup: each harness below, typed at an interactive
# prompt, starts through `tiles run`, which draws chart cards in this terminal.
# `command claude` skips Tiles once; `tiles shell off` removes this file and
# the lines that read it.
function __tiles_start {{
  local tiles='{}'
  if [ -t 0 ] && [ -t 1 ] && [ -z "${{TILES_RUN-}}" ] && [ -f "$tiles" ] && [ -x "$tiles" ]; then
    "$tiles" run --from-shell "$@"
  else
    command "$@"
  fi
}}
function pi {{ __tiles_start pi "$@"; }}
function claude {{ __tiles_start claude "$@"; }}
"#,
        tiles.display()
    )
}

/// An update from v0.3.0: install.sh put `tiles` in `~/.local/bin`, which
/// `PATH` does not name, setup of v0.3.0 wired the shell for `pi` and
/// `claude`, and v0.3.0's `tiles update` wrote this version over it, which
/// leaves the script as it was. The new `tiles`, run by a harness typed at
/// a prompt, or as `tiles doctor`, brings the script up to date: a new
/// terminal tab then finds `tiles`, with functions for `pi` and `claude`
/// only, though `codex` is on `PATH` now.
#[test]
fn after_an_update_from_v0_3_0_a_harness_or_doctor_brings_the_script_up_to_date() {
    let found = login_shells();
    assert!(!found.is_empty(), "no zsh or bash here");
    for how in [&["run", "--from-shell", "pi", "--version"][..], &["doctor"]] {
        let root = machine(&format!("v030-{}", how[0]));
        let codex = root.join("path/codex");
        std::fs::write(&codex, "#!/bin/sh\necho codex\n").unwrap();
        std::fs::set_permissions(&codex, std::fs::Permissions::from_mode(0o755)).unwrap();
        let bin = root.join("home/.local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let installed = bin.join("tiles");
        if std::fs::hard_link(TILES, &installed).is_err() {
            std::fs::copy(TILES, &installed).unwrap();
        }
        let script = root.join("config/shell.sh");
        let read = format!(
            "# Added by tiles setup: plain claude, codex, opencode and pi draw cards; tiles shell off removes it\nif [ -r '{0}' ]; then . '{0}'; fi\n",
            script.display()
        );
        for rc in [".zshrc", ".bash_profile"] {
            std::fs::write(root.join("home").join(rc), &read).unwrap();
        }
        std::fs::write(&script, v0_3_0_script(&installed)).unwrap();
        let off_path = format!("{}:/usr/bin:/bin", root.join("path").display());
        let line = "command -v tiles; for h in pi claude codex opencode; do typeset -f $h >/dev/null && echo $h; done";
        for shell in &found {
            let before = new_tab(&root, shell, line);
            assert_eq!(
                String::from_utf8_lossy(&before.stdout),
                "pi\nclaude\n",
                "{shell}, before: {}",
                text(&before)
            );
        }

        let out = command(&root, installed.to_str().unwrap())
            .args(how)
            .env("PATH", &off_path)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{how:?}: {}", text(&out));
        if how[0] == "run" {
            assert_eq!(String::from_utf8_lossy(&out.stdout), "1.4.0\n", "{how:?}");
            assert_eq!(String::from_utf8_lossy(&out.stderr), "", "{how:?}");
        }
        for shell in &found {
            let after = new_tab(&root, shell, line);
            assert_eq!(
                String::from_utf8_lossy(&after.stdout),
                format!("{}\npi\nclaude\n", installed.display()),
                "{shell} after {how:?}: {}",
                text(&after)
            );
        }
        for rc in [".zshrc", ".bash_profile"] {
            assert_eq!(
                std::fs::read_to_string(root.join("home").join(rc)).unwrap(),
                read
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// `tiles.fish` exactly as `tiles setup` of v0.3.0 writes it for `tiles`, a
/// path with no quote in it, with `pi` on `PATH`.
fn v0_3_0_fish(tiles: &Path) -> String {
    format!(
        r#"# Added by tiles setup: each harness below, typed at an interactive
# prompt, starts through `tiles run`, which draws chart cards in this terminal.
# `command claude` skips Tiles once; `tiles shell off` removes this file.
function __tiles_start
    set -l tiles '{}'
    if isatty stdin; and isatty stdout; and test -z "$TILES_RUN"; and test -f $tiles; and test -x $tiles
        command $tiles run --from-shell $argv
    else
        command $argv
    end
end
function pi
    __tiles_start pi $argv
end
"#,
        tiles.display()
    )
}

/// An update from v0.3.0 with `~/.local/bin` off `PATH`: a harness typed
/// at a prompt brings the scripts up to date, so a new tab finds `tiles`.
/// In that tab, whose `PATH` names the folder only through Tiles' script,
/// `tiles shell off` names `tiles shell on` by name, and `tiles setup` run
/// again there, answered y, leaves a new tab that still finds `tiles` and
/// starts pi through Tiles.
#[test]
fn shell_off_and_setup_again_after_an_update_from_v0_3_0_keep_tiles_on_path() {
    let mut found: Vec<&str> = login_shells();
    found.extend(
        ["/usr/bin/fish", "/bin/fish", "/opt/homebrew/bin/fish"]
            .into_iter()
            .find(|f| Path::new(f).exists()),
    );
    for shell in found {
        let name = shell.rsplit('/').next().unwrap();
        let root = machine(&format!("v030-off-{name}"));
        let bin = root.join("home/.local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let installed = bin.join("tiles");
        if std::fs::hard_link(TILES, &installed).is_err() {
            std::fs::copy(TILES, &installed).unwrap();
        }
        let script = root.join("config/shell.sh");
        let read = format!(
            "# Added by tiles setup: plain claude, codex, opencode and pi draw cards; tiles shell off removes it\nif [ -r '{0}' ]; then . '{0}'; fi\n",
            script.display()
        );
        for rc in [".zshrc", ".bash_profile"] {
            std::fs::write(root.join("home").join(rc), &read).unwrap();
        }
        std::fs::write(&script, v0_3_0_script(&installed)).unwrap();
        let conf = root.join("home/.config/fish/conf.d");
        std::fs::create_dir_all(&conf).unwrap();
        std::fs::write(conf.join("tiles.fish"), v0_3_0_fish(&installed)).unwrap();
        let off_path = format!("{}:/usr/bin:/bin", root.join("path").display());
        let tab_path = format!("{}:{off_path}", bin.display());
        let run = |args: &[&str], path: &str, stdin: &str| {
            use std::io::Write as _;
            let mut child = command(&root, installed.to_str().unwrap())
                .args(args)
                .env("SHELL", shell)
                .env("PATH", path)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(stdin.as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "{name} {args:?}: {}", text(&out));
            text(&out)
        };
        let finds = |when: &str| {
            let tab = new_tab(&root, shell, "command -v tiles");
            assert_eq!(
                String::from_utf8_lossy(&tab.stdout).trim(),
                installed.display().to_string(),
                "{name}, new tab {when}: {}",
                text(&tab)
            );
        };

        run(&["run", "--from-shell", "pi", "--version"], &off_path, "");
        finds("after a harness brought the script up");

        let said = run(&["shell", "off"], &tab_path, "");
        assert!(
            said.ends_with(
                "Open a new terminal tab: claude, codex, opencode and pi start plain there. Installs and updates leave them so; tiles shell on wires them again.\n"
            ),
            "{name}: {said}"
        );
        finds("after shell off");

        run(&["setup"], &tab_path, "y\n");
        finds("after shell off and setup again in the same tab");
        let wired = new_tab(&root, shell, "type pi | grep -q function");
        assert!(wired.status.success(), "{name}: {}", text(&wired));
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// With bash the login shell and a `HOME` that holds no startup file, a
/// bash that is not a login shell, as GNOME Terminal starts one, still
/// starts a harness through Tiles after setup: it reads only `.bashrc`.
#[test]
fn a_bash_that_is_no_login_shell_finds_the_harness_wired_after_setup() {
    let bash = ["/bin/bash", "/usr/bin/bash"]
        .into_iter()
        .find(|s| Path::new(s).exists())
        .expect("no bash here");
    let root = machine("no-login-bash");
    let out = command(&root, TILES)
        .args(["setup", "--yes"])
        .env("SHELL", bash)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", text(&out));
    let tab = Command::new(bash)
        .args(["-i", "-c", "type pi"])
        .env_clear()
        .env("HOME", root.join("home"))
        .env("SHELL", bash)
        .env("PATH", "/usr/bin:/bin")
        .env("TERM", "dumb")
        .current_dir(&root)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&tab.stdout).contains("pi is a function"),
        "{}",
        text(&tab)
    );
    let _ = std::fs::remove_dir_all(&root);
}
