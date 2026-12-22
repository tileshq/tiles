//! `tiles copy` and `tiles save` (ADR-179), with a stand-in clipboard and
//! temporary folders: no test touches the real clipboard or Downloads.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Theme};

use super::{
    Action, Clipboard, Picture, act, downloads, file_name, find, in_session, linux_command, run,
    save, session_refusal,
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
    let dir = scratch("downloads");
    let home = dir.join("home");
    let home_s = home.to_str().unwrap();
    assert_eq!(downloads(&env_of(&[])), None);
    assert_eq!(downloads(&env_of(&[("HOME", "")])), None);
    assert_eq!(
        downloads(&env_of(&[("HOME", home_s)])),
        Some(home.join("Downloads"))
    );
    let config = home.join(".config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("user-dirs.dirs"),
        "# written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\n\
         XDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n",
    )
    .unwrap();
    let named = downloads(&env_of(&[("HOME", home_s)]));
    let xdg = downloads(&env_of(&[
        ("HOME", home_s),
        ("XDG_DOWNLOAD_DIR", "/data/dl"),
    ]));
    if cfg!(target_os = "macos") {
        assert_eq!(named, Some(home.join("Downloads")));
        assert_eq!(xdg, Some(home.join("Downloads")));
    } else {
        assert_eq!(named, Some(home.join("Téléchargements")));
        assert_eq!(xdg, Some(PathBuf::from("/data/dl")));
        for off in ["\"$HOME/\"", "\"$HOME\"", "\"relative/dl\""] {
            std::fs::write(
                config.join("user-dirs.dirs"),
                format!("XDG_DOWNLOAD_DIR={off}\n"),
            )
            .unwrap();
            assert_eq!(
                downloads(&env_of(&[("HOME", home_s)])),
                Some(home.join("Downloads")),
                "{off}"
            );
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn copy_hands_the_cached_png_to_the_clipboard_and_says_so() {
    let dir = scratch("copy");
    let picture = picture(&dir);
    let stand = Stand::default();
    let done = act(Action::Copy, &picture, &env_of(&[]), &stand).unwrap();
    assert_eq!(*stand.given.borrow(), std::slice::from_ref(&picture.path));
    assert_eq!(done.said, "Copied card a1b2c3's picture to the clipboard.");
    assert_eq!(done.short, "Copied");

    let ssh = env_of(&[("SSH_CONNECTION", "10.0.0.2 51000 10.0.0.1 22")]);
    let done = act(Action::Copy, &picture, &ssh, &stand).unwrap();
    assert!(done.said.contains("over ssh"), "{}", done.said);

    let refusing = Stand {
        refuse: Some("copying a picture needs xclip".into()),
        ..Stand::default()
    };
    let e = act(Action::Copy, &picture, &env_of(&[]), &refusing).unwrap_err();
    assert_eq!(e, "copying a picture needs xclip");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn save_writes_to_downloads_and_says_where_it_landed() {
    let dir = scratch("act-save");
    let picture = picture(&dir);
    let home = dir.join("home");
    let env = env_of(&[("HOME", home.to_str().unwrap())]);
    let stand = Stand::default();
    let done = act(Action::Save, &picture, &env, &stand).unwrap();
    let path = home.join("Downloads/signups-dipped-in-w3-a1b2c3.png");
    assert_eq!(
        done.said,
        format!("Saved card a1b2c3 to {}", path.display())
    );
    assert_eq!(
        done.short,
        "Saved to ~/Downloads/signups-dipped-in-w3-a1b2c3.png"
    );
    assert!(path.is_file());
    assert!(
        stand.given.borrow().is_empty(),
        "the clipboard is left alone"
    );
    let e = act(Action::Save, &picture, &env_of(&[]), &stand).unwrap_err();
    assert!(e.contains("no HOME"), "{e}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn off_macos_the_clipboard_tool_follows_the_display_and_path() {
    let dir = scratch("linux");
    let png = dir.join("a1b2c3.png");
    std::fs::write(&png, b"\x89PNG").unwrap();
    let both = |name: &str| Some(PathBuf::from(format!("/usr/bin/{name}")));
    let only_xclip = |name: &str| (name == "xclip").then(|| PathBuf::from("/usr/bin/xclip"));
    let none = |_: &str| None;
    let args = |c: &std::process::Command| -> Vec<String> {
        std::iter::once(c.get_program())
            .chain(c.get_args())
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    };
    let wayland = env_of(&[("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":0")]);
    let x11 = env_of(&[("DISPLAY", ":0")]);

    let c = linux_command(&png, &wayland, &both).unwrap();
    assert_eq!(args(&c), ["/usr/bin/wl-copy", "--type", "image/png"]);
    let c = linux_command(&png, &wayland, &only_xclip).unwrap();
    let png_s = png.to_str().unwrap();
    let xclip = [
        "/usr/bin/xclip",
        "-selection",
        "clipboard",
        "-t",
        "image/png",
        "-i",
        png_s,
    ];
    assert_eq!(args(&c), xclip, "xclip under XWayland");
    assert_eq!(args(&linux_command(&png, &x11, &both).unwrap()), xclip);

    let e = linux_command(&png, &env_of(&[]), &both).unwrap_err();
    assert!(e.contains("no desktop") && e.contains("tiles save"), "{e}");
    let e = linux_command(&png, &env_of(&[("WAYLAND_DISPLAY", "w")]), &none).unwrap_err();
    assert!(
        e.contains("wl-clipboard") && e.contains("tiles save"),
        "{e}"
    );
    let e = linux_command(&png, &x11, &none).unwrap_err();
    assert!(e.contains("needs xclip") && e.contains("tiles save"), "{e}");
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

#[test]
fn inside_a_session_the_commands_refuse() {
    assert!(!in_session(&env_of(&[])));
    assert!(!in_session(&env_of(&[("TILES_RUN", "")])));
    assert!(in_session(&env_of(&[("TILES_RUN", "1")])));
    assert!(in_session(&env_of(&[("TILES_DRAW", "block")])));
    let copy = session_refusal(Action::Copy);
    assert!(copy.starts_with("tiles copy does nothing inside a tiles run session"));
    assert!(copy.contains("clipboard") && copy.contains("terminal tab of your own"));
    assert!(session_refusal(Action::Save).starts_with("tiles save does nothing"));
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
