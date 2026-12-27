//! `tiles save [id]` and `tiles copy [id]` (ADR-217), run as a person or a
//! model runs them: the card's cached PNG lands in a Downloads folder under
//! a temporary home, and off macOS on a stand-in `wl-copy` found on `PATH`,
//! so no test touches the real clipboard or Downloads. With no id each takes
//! the most recent card: inside a `tiles run` session, the session's own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// `tiles` with `args`, a home and cache under `dir` and nothing else of
/// this machine's environment, plus `extra`.
fn tiles(dir: &Path, args: &[&str], extra: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(TILES);
    cmd.args(args)
        .env_clear()
        .env("HOME", dir.join("home"))
        .env("PATH", "/usr/bin:/bin")
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_WINDOW", "off");
    for (k, v) in extra {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

fn said(out: &Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout.clone()).unwrap()
}

/// A folder of its own for test `name`, holding one card drawn from the
/// column intent: the folder and the card's id.
fn with_card(name: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("tiles-picture-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    let id = draw(&dir, "column", &[]);
    (dir, id)
}

/// Draws the `form` intent into `dir`'s cache with `extra` set, and returns
/// the new card's id.
fn draw(dir: &Path, form: &str, extra: &[(&str, &str)]) -> String {
    let intent = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../tiles-engine/tests/intents/{form}.json"));
    let mut env = vec![("TILES_DRAW", "image")];
    env.extend_from_slice(extra);
    let card: serde_json::Value = serde_json::from_str(&said(&tiles(
        dir,
        &["card", intent.to_str().unwrap()],
        &env,
    )))
    .unwrap();
    card["card"].as_str().unwrap().to_string()
}

fn cached(dir: &Path, id: &str) -> Vec<u8> {
    std::fs::read(dir.join(format!("cache/cards/{id}.png"))).unwrap()
}

#[test]
fn save_writes_the_cards_png_to_downloads_and_never_over_a_file() {
    let (dir, id) = with_card("save");
    let downloads = dir.join("home/Downloads");

    let first = said(&tiles(&dir, &["save", &id], &[]));
    let path = first
        .trim_end()
        .strip_prefix(&format!("Saved card {id} to "))
        .map_or_else(|| panic!("{first}"), PathBuf::from);
    assert_eq!(path.parent(), Some(downloads.as_path()), "{first}");
    let name = path.file_name().unwrap().to_str().unwrap().to_string();
    assert!(name.ends_with(&format!("-{id}.png")), "{name}");
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &id), "as drawn");

    let second = said(&tiles(&dir, &["save", &id], &[]));
    let again = downloads.join(name.replace(".png", "-2.png"));
    assert!(
        second.trim_end().ends_with(again.to_str().unwrap()),
        "{second}"
    );
    assert_eq!(std::fs::read(&again).unwrap(), cached(&dir, &id));
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &id), "kept");

    let out = tiles(&dir, &["save", "d4e5f6"], &[]);
    assert!(!out.status.success());
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("no card d4e5f6 in the cache"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(not(target_os = "macos"))]
fn copy_hands_the_cards_png_to_wl_copy_as_image_png() {
    use std::os::unix::fs::PermissionsExt as _;

    let (dir, id) = with_card("copy");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let took = dir.join("took");
    let stand_in = bin.join("wl-copy");
    std::fs::write(
        &stand_in,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" > '{0}.args'\ncat > '{0}.png'\n",
            took.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let wayland = [("PATH", path.as_str()), ("WAYLAND_DISPLAY", "wayland-test")];

    let out = said(&tiles(&dir, &["copy", &id], &wayland));
    assert_eq!(
        out,
        format!("Copied card {id}'s picture to the clipboard.\n")
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("took.args")).unwrap(),
        "--type image/png\n"
    );
    assert_eq!(
        std::fs::read(dir.join("took.png")).unwrap(),
        cached(&dir, &id)
    );

    // No display, and no tool on a `PATH` of an empty folder: one line
    // each, and nothing copied.
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let no_tool = [
        ("PATH", empty.to_str().unwrap()),
        ("WAYLAND_DISPLAY", "wayland-test"),
    ];
    for extra in [&no_tool[..1], &no_tool[..]] {
        let out = tiles(&dir, &["copy", &id], extra);
        assert!(!out.status.success());
        let e = String::from_utf8_lossy(&out.stderr);
        assert!(e.contains("tiles save"), "{e}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// What `tiles save` printed: the path it saved to.
fn saved_to(out: &Output, id: &str) -> PathBuf {
    let said = said(out);
    said.trim_end()
        .strip_prefix(&format!("Saved card {id} to "))
        .map_or_else(|| panic!("{said}"), PathBuf::from)
}

/// Card ids are not on screen, so with no id the commands take the most
/// recent card; a model in a `tiles run` session, which runs them when the
/// person asks it to, takes its own session's (ADR-217).
#[test]
fn with_no_id_the_most_recent_card_and_in_a_session_the_sessions_own() {
    let dir = std::env::temp_dir().join(format!("tiles-picture-newest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("home")).unwrap();
    let out = tiles(&dir, &["save"], &[]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("no card saved yet"), "{e}");

    let session = [("TILES_SESSION", "00000000000000a7")];
    let ours = draw(&dir, "column", &session);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let newest = draw(&dir, "line", &[]);
    assert_ne!(ours, newest);

    let path = saved_to(&tiles(&dir, &["save"], &[]), &newest);
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &newest));

    // The model's shell in that session: TILES_RUN, the draw mode and the
    // session token are all set, and the commands run.
    let inside = [
        ("TILES_RUN", "1"),
        ("TILES_DRAW", "block"),
        ("TILES_SESSION", "00000000000000a7"),
    ];
    let path = saved_to(&tiles(&dir, &["save"], &inside), &ours);
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &ours));
    let path = saved_to(&tiles(&dir, &["save", &newest], &inside), &newest);
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &newest));

    let other = [("TILES_RUN", "1"), ("TILES_SESSION", "00000000000000b8")];
    let out = tiles(&dir, &["copy"], &other);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(
        e.contains("no card drawn in this tiles run session yet"),
        "{e}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
