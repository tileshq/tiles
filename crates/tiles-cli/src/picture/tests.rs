//! `tiles copy` and `tiles save` (ADR-217), with a stand-in clipboard and
//! temporary folders: no test touches the real clipboard or Downloads.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Theme};

use super::caller::Process;
use super::{
    Action, Caller, Clipboard, Picture, act, allowed, downloads, file_name, find,
    pasteboard_command, run, save, which,
};

/// A folder of its own for test `name`, emptied.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-picture-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An environment of `pairs` alone.
fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    move |k: &str| map.get(k).cloned()
}

/// A clipboard that keeps what it was given, or refuses with `refuse`.
#[derive(Default)]
struct Stand {
    given: RefCell<Vec<PathBuf>>,
    refuse: Option<String>,
}

impl Clipboard for Stand {
    fn put_png(&self, png: &Path) -> Result<(), String> {
        if let Some(why) = &self.refuse {
            return Err(why.clone());
        }
        self.given.borrow_mut().push(png.to_path_buf());
        Ok(())
    }
}

/// A cache holding card `id`, drawn in `theme` titled `title`, with an
/// entrance frame beside it.
fn cache_with(dir: &Path, id: &str, title: &str, theme: &str) -> Cache {
    let cache = Cache::open(&dir.join("cache")).unwrap();
    cache.write_card(id, b"\x89PNG card bytes").unwrap();
    cache.write_frames(id, &[b"frame".to_vec()]).unwrap();
    cache
        .write_meta(
            id,
            &serde_json::json!({ "cols": 40, "rows": 10, "title": title, "theme": theme }),
        )
        .unwrap();
    cache
}

fn picture(dir: &Path) -> Picture {
    let path = dir.join("a1b2c3.png");
    std::fs::write(&path, b"\x89PNG card bytes").unwrap();
    Picture {
        id: "a1b2c3".into(),
        path,
        title: "Signups dipped in W3".into(),
    }
}

#[test]
fn a_card_is_found_by_its_id_as_the_cached_png_in_the_theme_it_was_drawn_in() {
    let dir = scratch("find");
    let light = Theme::all().iter().copied().find(|t| t.is_light()).unwrap();
    let dark = Theme::all()
        .iter()
        .copied()
        .find(|t| !t.is_light())
        .unwrap();
    let cache = cache_with(&dir, "a1b2c3", "Signups dipped in W3", light.name());
    let painter = EnginePainter::new().unwrap();

    let found = find(" a1b2c3\n", &cache, &painter, dark).unwrap();
    assert_eq!(found.id, "a1b2c3", "the same card, not one drawn again");
    assert_eq!(
        found.path,
        cache.card_path("a1b2c3"),
        "not an entrance frame"
    );
    assert_eq!(std::fs::read(&found.path).unwrap(), b"\x89PNG card bytes");
    assert_eq!(found.title, "Signups dipped in W3");

    let e = find("a1b2c", &cache, &painter, dark).unwrap_err();
    assert!(e.contains("is not a card id"), "{e}");
    let e = find("\u{1b}]52;c;aGk=\u{7}", &cache, &painter, dark).unwrap_err();
    assert!(!e.contains('\u{1b}') && !e.contains('\u{7}'), "{e:?}");
    let e = find("d4e5f6", &cache, &painter, dark).unwrap_err();
    assert!(e.contains("no card d4e5f6 in the cache"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_is_named_for_the_title_and_the_id() {
    let cases = [
        ("Signups dipped in W3", 1, "signups-dipped-in-w3-a1b2c3.png"),
        (
            "Signups dipped in W3",
            2,
            "signups-dipped-in-w3-a1b2c3-2.png",
        ),
        (
            "Plan \"Pro\" / 2026: 40%!",
            1,
            "plan-pro-2026-40-a1b2c3.png",
        ),
        ("../../etc/passwd", 1, "etc-passwd-a1b2c3.png"),
        ("Umsätze Ärger", 1, "umsätze-ärger-a1b2c3.png"),
        (
            "Revenue\u{1b}]0;x\u{7}\u{202e}gnp",
            1,
            "revenue-0-x-gnp-a1b2c3.png",
        ),
        ("", 1, "card-a1b2c3.png"),
        ("---", 3, "card-a1b2c3-3.png"),
    ];
    for (title, n, want) in cases {
        assert_eq!(file_name(title, "a1b2c3", n), want, "{title:?}");
    }
    let long = file_name(&"word ".repeat(40), "a1b2c3", 1);
    let stem = long.strip_suffix("-a1b2c3.png").unwrap();
    assert!(stem.chars().count() <= 60 && !stem.ends_with('-'), "{long}");
    for title in ["a/b", "a\\b", "a\0b", ".hidden", "x\ny"] {
        let name = file_name(title, "a1b2c3", 1);
        assert!(
            !name.starts_with('.') && !name.contains(['/', '\\', '\0', '\n']),
            "{name:?}"
        );
    }
}

#[test]
fn saving_never_writes_over_a_file_already_there() {
    let dir = scratch("save");
    let picture = picture(&dir);
    let downloads = dir.join("home/Downloads");

    let first = save(&picture, &downloads).unwrap();
    assert_eq!(first, downloads.join("signups-dipped-in-w3-a1b2c3.png"));
    assert_eq!(std::fs::read(&first).unwrap(), b"\x89PNG card bytes");

    std::fs::write(
        downloads.join("signups-dipped-in-w3-a1b2c3-2.png"),
        b"the person's own",
    )
    .unwrap();
    let third = save(&picture, &downloads).unwrap();
    assert_eq!(third, downloads.join("signups-dipped-in-w3-a1b2c3-3.png"));
    assert_eq!(std::fs::read(&third).unwrap(), b"\x89PNG card bytes");
    assert_eq!(
        std::fs::read(downloads.join("signups-dipped-in-w3-a1b2c3-2.png")).unwrap(),
        b"the person's own"
    );
    assert_eq!(std::fs::read(&first).unwrap(), b"\x89PNG card bytes");

    let gone = Picture {
        path: dir.join("gone.png"),
        ..picture
    };
    let e = save(&gone, &downloads).unwrap_err();
    assert!(e.starts_with("cannot read the card"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_downloads_folder_is_in_the_home_folder() {
    assert_eq!(downloads(&env_of(&[])), None);
    assert_eq!(downloads(&env_of(&[("HOME", "")])), None);
    let xdg = env_of(&[("HOME", "/home/ana"), ("XDG_DOWNLOAD_DIR", "/data/dl")]);
    assert_eq!(downloads(&xdg), Some(PathBuf::from("/home/ana/Downloads")));
}

#[test]
fn copy_hands_the_cached_png_to_the_clipboard_and_says_so() {
    let dir = scratch("copy");
    let picture = picture(&dir);
    let stand = Stand::default();
    let said = act(Action::Copy, &picture, &env_of(&[]), &stand).unwrap();
    assert_eq!(*stand.given.borrow(), std::slice::from_ref(&picture.path));
    assert_eq!(said, "Copied card a1b2c3's picture to the clipboard.");

    let refusing = Stand {
        refuse: Some("the pasteboard took no PNG".into()),
        ..Stand::default()
    };
    let e = act(Action::Copy, &picture, &env_of(&[]), &refusing).unwrap_err();
    assert_eq!(e, "the pasteboard took no PNG");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_writes_to_downloads_and_says_where_it_landed() {
    let dir = scratch("act-save");
    let picture = picture(&dir);
    let home = dir.join("home");
    let env = env_of(&[("HOME", home.to_str().unwrap())]);
    let stand = Stand::default();
    let said = act(Action::Save, &picture, &env, &stand).unwrap();
    let path = home.join("Downloads/signups-dipped-in-w3-a1b2c3.png");
    assert_eq!(said, format!("Saved card a1b2c3 to {}", path.display()));
    assert!(path.is_file());
    assert!(
        stand.given.borrow().is_empty(),
        "the clipboard is left alone"
    );
    let e = act(Action::Save, &picture, &env_of(&[]), &stand).unwrap_err();
    assert!(e.contains("no HOME"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Off macOS copy puts nothing anywhere and points to `tiles save`.
#[test]
#[cfg(not(target_os = "macos"))]
fn off_macos_copy_points_to_save() {
    let e = super::System
        .put_png(Path::new("/c/a1b2c3.png"))
        .unwrap_err();
    assert!(e.contains("macOS only") && e.contains("tiles save"), "{e}");
}

/// A caller with a terminal or not, under the processes `above`.
fn caller(terminal: bool, above: &[&str]) -> Caller {
    Caller {
        terminal,
        above: above
            .iter()
            .zip(1..)
            .map(|(c, pid)| Process {
                pid,
                argv: c.split_whitespace().map(String::from).collect(),
                exe: None,
            })
            .collect(),
        unknown: None,
    }
}

/// A card drawn from fetched rows shows values the result keeps from the
/// model (ADR-028), so it is neither copied nor saved inside a `tiles run`
/// session, whatever the caller, nor outside one unless the person runs the
/// command: typed in a terminal with no coding tool above it, or a button
/// of the window. Every other card goes everywhere, and the process tree is
/// read for none of them.
#[test]
fn a_card_drawn_from_fetched_rows_is_left_to_the_person() {
    let dir = scratch("allowed");
    let cache = cache_with(&dir, "a1b2c3", "Orders by week", "obsidian");
    cache
        .write_call(
            "a1b2c3",
            &serde_json::json!({
                "call": { "v": 1, "form": "column", "data": { "omni": { "topic": "orders" } } },
                "fetched": ["Omni"],
            }),
        )
        .unwrap();
    cache.write_card("d4e5f6", b"\x89PNG").unwrap();
    cache
        .write_call(
            "d4e5f6",
            &serde_json::json!({ "call": { "v": 1, "form": "column" }, "fetched": [null] }),
        )
        .unwrap();

    let own = env_of(&[("HOME", "/home/ana")]);
    let person = || {
        caller(
            true,
            &["-zsh", "login -pfl alice", "Terminal", "/sbin/launchd"],
        )
    };
    let window = || {
        let script = format!(
            "/usr/bin/osascript -l JavaScript -e {}",
            crate::window::SCRIPT
        );
        caller(false, &[&script, "/sbin/launchd"])
    };
    let unasked = || -> Caller { panic!("the process tree is read for this card") };
    for action in [Action::Copy, Action::Save] {
        let command = if action == Action::Copy {
            "copy"
        } else {
            "save"
        };
        let refused = |e: &str, why: &str| {
            assert!(
                e.contains("Omni")
                    && e.contains(&format!(
                        "this command {why}, so run tiles {command} a1b2c3 in your own terminal"
                    )),
                "{e}"
            );
        };
        assert_eq!(allowed(action, "a1b2c3", &cache, &own, &person), Ok(()));
        assert_eq!(allowed(action, "a1b2c3", &cache, &own, &window), Ok(()));
        assert_eq!(allowed(action, "d4e5f6", &cache, &own, &unasked), Ok(()));

        // A session's variables refuse it whoever runs the command.
        for session in [&[("TILES_RUN", "1")][..], &[("TILES_DRAW", "block")][..]] {
            let env = env_of(session);
            assert_eq!(allowed(action, "d4e5f6", &cache, &env, &unasked), Ok(()));
            let e = allowed(action, " a1b2c3\n", &cache, &env, &person).unwrap_err();
            refused(&e, "runs in a tiles run session");
        }

        // With them unset, as `env -u TILES_RUN -u TILES_DRAW` leaves a
        // model's shell, the model's command is still not the person's.
        let model = || caller(false, &["/bin/zsh -c tiles save", "claude", "-zsh"]);
        let e = allowed(action, "a1b2c3", &cache, &own, &model).unwrap_err();
        refused(&e, "runs under claude");
        let in_a_pty = || caller(true, &["/bin/bash -lc tiles save", "codex"]);
        let e = allowed(action, "a1b2c3", &cache, &own, &in_a_pty).unwrap_err();
        refused(&e, "runs under codex");
        let wrapped = || caller(true, &["sh", "odd-agent", "tiles run odd-agent", "-zsh"]);
        let e = allowed(action, "a1b2c3", &cache, &own, &wrapped).unwrap_err();
        refused(&e, "runs under tiles run");
        let piped = || caller(false, &["-zsh", "Terminal"]);
        let e = allowed(action, "a1b2c3", &cache, &own, &piped).unwrap_err();
        refused(&e, "has no terminal for its input and output");
        let unknown = || Caller {
            unknown: Some("process 7 could not be read: gone".into()),
            ..person()
        };
        let e = allowed(action, "a1b2c3", &cache, &own, &unknown).unwrap_err();
        refused(
            &e,
            "cannot tell which programs run it, since process 7 could not be read: gone",
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_clipboard_tool_that_fails_or_hangs_is_reported_and_stopped() {
    let mut fails = std::process::Command::new("/bin/sh");
    fails.args(["-c", "exit 3"]);
    let e = run(fails, Duration::from_secs(5)).unwrap_err();
    assert!(e.starts_with("sh could not copy the card"), "{e}");

    let mut hangs = std::process::Command::new("/bin/sh");
    hangs.args(["-c", "sleep 30"]);
    let start = Instant::now();
    let e = run(hangs, Duration::from_millis(200)).unwrap_err();
    assert!(e.contains("did not finish"), "{e}");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "stopped, not waited for"
    );

    let mut works = std::process::Command::new("/bin/sh");
    works.args(["-c", "exit 0"]);
    assert_eq!(run(works, Duration::from_secs(5)), Ok(()));
}

/// With no id the commands take the most recent card: the session's own
/// where `TILES_SESSION` names one, as in a model's shell inside `tiles
/// run`, else the cache's (ADR-217).
#[test]
fn with_no_id_the_card_is_the_most_recent_of_the_session_or_the_cache() {
    let dir = scratch("which");
    let cache = Cache::open(&dir.join("cache")).unwrap();
    let none = env_of(&[]);
    let e = which(None, &cache, &none).unwrap_err();
    assert!(e.starts_with("no card saved yet"), "{e}");
    assert_eq!(which(Some("a1b2c3"), &cache, &none).unwrap(), "a1b2c3");

    let card = |id: &str, session: &str, age: u64| {
        let path = cache.write_card(id, b"png").unwrap();
        let meta = serde_json::json!({ "cols": 4, "rows": 1, "session": session });
        cache.write_meta(id, &meta).unwrap();
        let when = std::time::SystemTime::now() - Duration::from_secs(age);
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(when).unwrap();
    };
    card("aaaaaa", "00000000000000a7", 20);
    card("bbbbbb", "00000000000000b8", 10);
    assert_eq!(which(None, &cache, &none).unwrap(), "bbbbbb");
    let ours = env_of(&[("TILES_SESSION", "00000000000000a7")]);
    assert_eq!(which(None, &cache, &ours).unwrap(), "aaaaaa");
    assert_eq!(which(Some("bbbbbb"), &cache, &ours).unwrap(), "bbbbbb");
    let other = env_of(&[("TILES_SESSION", "c9")]);
    let e = which(None, &cache, &other).unwrap_err();
    assert!(e.contains("this tiles run session"), "{e}");
    // A token that is not one is no session.
    for bad in ["", "not hex", "00000000000000000a7"] {
        let env = env_of(&[("TILES_SESSION", bad)]);
        assert_eq!(which(None, &cache, &env).unwrap(), "bbbbbb", "{bad:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The macOS pasteboard call, built the same on every system: the PNG's
/// path goes as an argument after the script, never into it.
#[test]
fn the_pasteboard_call_takes_the_path_as_an_argument() {
    let png = Path::new("/c/a1b2c3 '$(no)'.png");
    let cmd = pasteboard_command(png, None);
    assert_eq!(cmd.get_program(), "/usr/bin/osascript");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(&args[..3], ["-l", "JavaScript", "-e"]);
    assert!(!args[3].contains("a1b2c3"), "the path is not in the script");
    assert_eq!(args[4], png.to_str().unwrap());
    assert_eq!(args.len(), 5);
    let own = pasteboard_command(png, Some("tiles-test"));
    assert_eq!(own.get_args().last().unwrap(), "tiles-test");
}

/// The pasteboard script, run against a pasteboard of the test's own, so
/// the person's clipboard is never touched.
#[test]
#[cfg(target_os = "macos")]
fn on_macos_the_png_goes_on_the_pasteboard_as_public_png() {
    let dir = scratch("pasteboard");
    let png = dir.join("a1b2c3.png");
    std::fs::write(&png, b"\x89PNG\r\n\x1a\n not a real picture").unwrap();
    let board = format!("tiles-test-{}", std::process::id());
    let cmd = super::pasteboard_command(&png, Some(&board));
    assert_eq!(cmd.get_program(), "/usr/bin/osascript");
    run(cmd, Duration::from_secs(20)).unwrap();
    let read = std::process::Command::new("/usr/bin/osascript")
        .args([
            "-l",
            "JavaScript",
            "-e",
            "ObjC.import('AppKit');
             function run(argv) {
               const board = $.NSPasteboard.pasteboardWithName(argv[0]);
               const data = board.dataForType('public.png');
               const n = data.isNil() ? -1 : data.length;
               board.releaseGlobally;
               return String(n);
             }",
        ])
        .arg(&board)
        .output()
        .unwrap();
    assert!(read.status.success(), "{read:?}");
    let n: i64 = String::from_utf8_lossy(&read.stdout)
        .trim()
        .parse()
        .unwrap();
    assert_eq!(
        n,
        i64::try_from(std::fs::read(&png).unwrap().len()).unwrap()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
