//! `tiles save [id]` and `tiles copy [id]` (ADR-217), run as a person or a
//! model runs them: the card's cached PNG lands in a Downloads folder under
//! a temporary home, so no test touches the real Downloads, and off macOS
//! copy points to save. With no id each takes the most recent card: inside
//! a `tiles run` session, the session's own. There a card drawn from
//! fetched rows is left to the person (ADR-028).

use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};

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
fn off_macos_copy_points_to_save() {
    let (dir, id) = with_card("copy");
    let out = tiles(&dir, &["copy", &id], &[]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let e = String::from_utf8_lossy(&out.stderr);
    assert!(e.contains("macOS only") && e.contains("tiles save"), "{e}");
    assert_eq!(e.trim_end().lines().count(), 1, "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// `tiles` as [`tiles`] runs it, but with a terminal for its input and
/// output, as a person's own terminal gives it, and with only the processes
/// this test starts counted as above it; with `under`, run by the program
/// at that path, a shell under another name. Its exit status and what it
/// wrote to stderr.
fn at_a_terminal(
    dir: &Path,
    args: &[&str],
    extra: &[(&str, &str)],
    under: Option<&Path>,
) -> (ExitStatus, String) {
    use rustix::fs::{Mode, OFlags};
    use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
    let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&master).unwrap();
    unlockpt(&master).unwrap();
    let path = ptsname(&master, Vec::new()).unwrap();
    let flags = OFlags::RDWR | OFlags::NOCTTY | OFlags::CLOEXEC;
    let slave =
        std::fs::File::from(rustix::fs::open(path.as_c_str(), flags, Mode::empty()).unwrap());
    let mut cmd = if let Some(shell) = under {
        let mut cmd = Command::new(shell);
        cmd.args(["-c", "\"$0\" \"$@\"; exit $?", TILES]).args(args);
        cmd
    } else {
        let mut cmd = Command::new(TILES);
        cmd.args(args);
        cmd
    };
    cmd.env_clear()
        .env("HOME", dir.join("home"))
        .env("PATH", "/usr/bin:/bin")
        .env("TILES_CACHE_DIR", dir.join("cache"))
        .env("TILES_CONFIG_DIR", dir.join("config"))
        .env("TILES_UPDATE_CHECK", "off")
        .env("TILES_WINDOW", "off")
        .env("TILES_TEST_ABOVE_STOP", std::process::id().to_string())
        .stdin(Stdio::from(slave.try_clone().unwrap()))
        .stdout(Stdio::from(slave))
        .stderr(Stdio::piped());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    drop(master);
    (
        out.status,
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A card's Omni-drawn twin: `id`'s saved call marked as drawn from Omni
/// rows, so `tiles` takes it for a card whose values the result withholds.
fn from_omni(dir: &Path, id: &str) {
    let call = dir.join(format!("cache/cards/{id}.call.json"));
    let mut saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&call).unwrap()).unwrap();
    saved["fetched"] = serde_json::json!(["Omni"]);
    std::fs::write(&call, saved.to_string()).unwrap();
}

/// The files saved to `dir`'s Downloads.
fn downloaded(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir.join("home/Downloads"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default()
}

/// A card drawn from Omni rows shows values the chart result keeps from the
/// model (ADR-028), so a model's shell in a `tiles run` session neither
/// saves nor copies it, and says to run the command in a terminal of the
/// person's own, where it is saved.
#[test]
fn in_a_session_a_card_drawn_from_omni_rows_is_left_to_the_person() {
    let (dir, id) = with_card("omni");
    from_omni(&dir, &id);

    for (command, inside) in [
        ("save", [("TILES_RUN", "1")]),
        ("copy", [("TILES_RUN", "1")]),
        ("save", [("TILES_DRAW", "block")]),
    ] {
        for args in [&[command][..], &[command, &id][..]] {
            let out = tiles(&dir, args, &inside);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            let e = String::from_utf8_lossy(&out.stderr);
            assert!(
                e.contains(&format!("run tiles {command} {id} in your own terminal")),
                "{e}"
            );
            // A terminal of its own does not lift it in a session.
            let (status, e) = at_a_terminal(&dir, args, &inside, None);
            assert_eq!(status.code(), Some(1), "{e}");
            assert!(e.contains("runs in a tiles run session"), "{e}");
        }
    }
    assert!(downloaded(&dir).is_empty(), "nothing saved");

    for args in [&["save", &id][..], &["save"][..]] {
        let (status, e) = at_a_terminal(&dir, args, &[], None);
        assert!(status.success(), "{e}");
    }
    let saved = downloaded(&dir);
    assert_eq!(saved.len(), 2, "{saved:?}");
    for path in saved {
        assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &id));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A model's shell that unsets the session's variables, `env -u TILES_RUN
/// -u TILES_DRAW tiles save <id>`, or that runs in a coding tool started
/// without `tiles run`, still does not get a card drawn from Omni rows: its
/// command has no terminal for its input and output, or runs under its
/// coding tool when it has one. Every other card it gets.
#[test]
fn with_the_session_unset_a_card_drawn_from_omni_rows_is_still_the_persons() {
    let (dir, ordinary) = with_card("unset");
    std::thread::sleep(std::time::Duration::from_millis(50));
    let id = draw(&dir, "line", &[]);
    from_omni(&dir, &id);
    let stop = std::process::id().to_string();
    let here = [("TILES_TEST_ABOVE_STOP", stop.as_str())];

    for command in ["save", "copy"] {
        for args in [&[command, &id][..], &[command][..]] {
            let out = tiles(&dir, args, &here);
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            let e = String::from_utf8_lossy(&out.stderr);
            assert!(
                e.contains("this command has no terminal for its input and output")
                    && e.contains(&format!("run tiles {command} {id} in your own terminal")),
                "{e}"
            );
        }
    }

    // A coding tool that gives its shell a terminal is still above it.
    let tool = dir.join("bin/claude");
    std::fs::create_dir_all(tool.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/bin/bash", &tool).unwrap();
    for (command, args) in [("save", &["save", &id][..]), ("copy", &["copy"][..])] {
        let (status, e) = at_a_terminal(&dir, args, &[], Some(&tool));
        assert_eq!(status.code(), Some(1), "{e}");
        assert!(
            e.contains("this command runs under claude")
                && e.contains(&format!("run tiles {command} {id} in your own terminal")),
            "{e}"
        );
    }
    assert!(downloaded(&dir).is_empty(), "nothing saved");

    // The ordinary card goes, with no terminal and under the tool.
    let path = saved_to(&tiles(&dir, &["save", &ordinary], &here), &ordinary);
    assert_eq!(std::fs::read(&path).unwrap(), cached(&dir, &ordinary));
    let (status, e) = at_a_terminal(&dir, &["save", &ordinary], &[], Some(&tool));
    assert!(status.success(), "{e}");
    assert_eq!(downloaded(&dir).len(), 2);

    // Off macOS copy reaches its own refusal only once the card is allowed.
    if !cfg!(target_os = "macos") {
        let (status, e) = at_a_terminal(&dir, &["copy", &id], &[], None);
        assert_eq!(status.code(), Some(1), "{e}");
        assert!(e.contains("macOS only"), "{e}");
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
