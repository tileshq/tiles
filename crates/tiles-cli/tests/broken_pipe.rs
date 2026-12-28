//! Every command that prints lines, into a reader that has gone, as `tiles
//! help | head -1` leaves it once `head` has its line: the command stops
//! printing without a word and exits 1, as `tiles doctor` does
//! (`tests/doctor.rs`), and never panics on the broken pipe. Each command
//! is first run into a reader that stays, so it is known to print a line
//! there. `tiles update` prints only on macOS, so `tests/update.rs` holds
//! its case.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// A folder of its own for test `name`, with a home, config and cache.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tiles-pipe-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["home", "config", "cache"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    root
}

/// `tiles` with `args` on `root` and nothing else of this machine's
/// environment.
fn tiles(root: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(TILES);
    c.args(args)
        .env_clear()
        .env("HOME", root.join("home"))
        .env("SHELL", "/bin/zsh")
        .env(
            "PATH",
            format!(
                "{}:/usr/bin:/bin",
                Path::new(TILES).parent().unwrap().display()
            ),
        )
        .env("TILES_CONFIG_DIR", root.join("config"))
        .env("TILES_STATE_DIR", root.join("config"))
        .env("TILES_CACHE_DIR", root.join("cache"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_DISPLAYS", "off")
        .env("TILES_WINDOW", "off")
        .current_dir(root)
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    c
}

/// `tiles args` on `root` prints a line into a reader that stays, and into
/// one that has gone it ends without a word and exits 1.
fn ends_without_a_word(root: &Path, args: &[&str]) {
    let whole = tiles(root, args).stdout(Stdio::piped()).output().unwrap();
    assert!(
        !whole.stdout.is_empty(),
        "tiles {args:?} printed nothing: {}",
        String::from_utf8_lossy(&whole.stderr)
    );
    let (reader, writer) = std::io::pipe().unwrap();
    // Gone before the command writes a byte: what `head -1` does once it
    // has its line, on every run and not only when it wins the race.
    drop(reader);
    let gone: Output = tiles(root, args).stdout(writer).output().unwrap();
    let said = String::from_utf8_lossy(&gone.stderr);
    assert!(said.is_empty(), "tiles {args:?}: {said}");
    assert_eq!(gone.status.code(), Some(1), "tiles {args:?}: {said}");
}

/// The column intent the engine's tests draw.
fn intent() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../tiles-engine/tests/intents/column.json")
        .display()
        .to_string()
}

#[test]
fn printed_lines_into_a_reader_that_has_gone_end_without_a_word() {
    let root = machine("printed");
    let card = tiles(&root, &["card", &intent()])
        .env("TILES_DRAW", "image")
        .stdout(Stdio::piped())
        .output()
        .unwrap();
    let card: serde_json::Value = serde_json::from_slice(&card.stdout).unwrap();
    let id = card["card"].as_str().unwrap().to_string();
    let png = root.join("card.png").display().to_string();
    for args in [
        &["--version"][..],
        &["help"],
        &["render", "--help"],
        &["forms"],
        &["render", &intent(), "-o", &png, "--scale", "0.5"],
        &["theme"],
        &["open", &id],
        &["save", &id],
        &["cache", "clear"],
    ] {
        ends_without_a_word(&root, args);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn check_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = machine("check");
    ends_without_a_word(&root, &["check"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn install_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = machine("install");
    ends_without_a_word(&root, &["install", "claude", "--dry-run"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn shell_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = machine("shell");
    ends_without_a_word(&root, &["shell", "on", "--dry-run"]);
    ends_without_a_word(&root, &["shell", "off", "--dry-run"]);
    let _ = std::fs::remove_dir_all(&root);
}

/// What the settings file, `config.json`, says of the shell wiring
/// (ADR-192): `"off"` after `tiles shell off`, nothing after `tiles shell
/// on`.
fn shell_setting(root: &Path) -> Option<String> {
    let saved = std::fs::read(root.join("config/config.json")).ok()?;
    let saved: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    saved["shell"].as_str().map(str::to_string)
}

/// `tiles shell off` and `tiles shell on` into a reader that has gone end
/// without a word and exit 1, and the settings file still says what was
/// asked: the next install or update leaves the shell files as they were
/// left.
#[test]
fn shell_into_a_reader_that_has_gone_still_saves_the_setting() {
    let root = machine("shell-saved");
    let zshrc = root.join("home/.zshrc");
    let on = tiles(&root, &["shell", "on"])
        .stdout(Stdio::piped())
        .output()
        .unwrap();
    assert!(
        on.status.success(),
        "{}",
        String::from_utf8_lossy(&on.stderr)
    );
    let wired = std::fs::read_to_string(&zshrc).unwrap();
    assert!(wired.contains("tiles shell off removes it"), "{wired}");
    for (asked, saved) in [("off", Some("off")), ("on", None)] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let gone = tiles(&root, &["shell", asked])
            .stdout(writer)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&gone.stderr);
        assert!(said.is_empty(), "tiles shell {asked}: {said}");
        assert_eq!(gone.status.code(), Some(1), "tiles shell {asked}");
        assert_eq!(
            shell_setting(&root).as_deref(),
            saved,
            "tiles shell {asked}"
        );
        let rc = std::fs::read_to_string(&zshrc).unwrap_or_default();
        assert_eq!(rc == wired, asked == "on", "tiles shell {asked}: {rc}");
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn run_dry_run_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = machine("run");
    ends_without_a_word(&root, &["run", "--dry-run", "claude"]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn replay_into_a_reader_that_has_gone_ends_without_a_word() {
    let root = machine("replay");
    let log = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/compose/codex.txt"
    );
    ends_without_a_word(&root, &["replay", log]);
    let _ = std::fs::remove_dir_all(&root);
}
