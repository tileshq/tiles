//! [`super`] against fake filesystems: Homebrew's layout in a temporary
//! prefix, `tiles` copies that are shell scripts naming a version, and
//! never the real Homebrew, `PATH` or home.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use super::{Settled, brew_for, homebrews, own_places, settle};
use crate::copies::{Copies, find};
use crate::update::Installed;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tiles-one-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// An executable `path` that prints `tiles <version>`, or nothing for an
/// empty `version`.
fn tiles(path: &Path, version: &str) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let say = if version.is_empty() {
        String::new()
    } else {
        format!("echo 'tiles {version} (intent schema 1)'")
    };
    std::fs::write(path, format!("#!/bin/sh\n{say}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_path_buf()
}

/// Homebrew's layout under `prefix`: `Cellar/tiles/<version>/bin/tiles`,
/// linked from `bin/tiles`. Returns `bin/tiles`.
fn brewed(prefix: &Path, version: &str) -> PathBuf {
    tiles(
        &prefix.join(format!("Cellar/tiles/{version}/bin/tiles")),
        version,
    );
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    let bin = prefix.join("bin/tiles");
    std::os::unix::fs::symlink(format!("../Cellar/tiles/{version}/bin/tiles"), &bin).unwrap();
    bin
}

fn path(dirs: &[PathBuf]) -> std::ffi::OsString {
    std::env::join_paths(dirs).unwrap()
}

fn me(p: &Path) -> u32 {
    std::fs::symlink_metadata(p).unwrap().uid()
}

fn ask(p: &Path) -> Option<String> {
    crate::opencode::ask_with(p, &["--version"], std::time::Duration::from_secs(30))
}

#[test]
fn homebrews_tiles_wins_over_a_copy_of_tiles_own_and_the_old_one_is_moved_aside() {
    // The owner's laptop: install.sh's 0.3.1 in ~/.local/bin first on PATH,
    // Homebrew's 0.3.2 after it.
    let root = scratch("owner");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.1");
    let kept = brewed(&root.join("opt/homebrew"), "0.3.2");
    let on = path(&[root.join("home/.local/bin"), root.join("opt/homebrew/bin")]);
    let before = std::fs::read(&local).unwrap();
    let uid = me(&local);

    // Run from install.sh's copy, tiles update finds Homebrew's behind it.
    let copies = find(&on, &local, "0.3.1", me(&local), &ask);
    assert_eq!(
        homebrews(Installed::InPlace, false, &local, &copies),
        Some(kept.clone())
    );
    assert_eq!(
        homebrews(Installed::InPlace, true, &local, &copies),
        None,
        "TILES_BIN_DIR names where to update in place"
    );
    assert_eq!(
        homebrews(Installed::Homebrew, false, &kept, &Copies::default()),
        Some(kept.clone())
    );

    let own = own_places(&|k: &str| (k == "HOME").then(|| root.join("home").display().to_string()));
    assert_eq!(own, [root.join("home/.local/bin/tiles")]);
    let settled = settle(&kept, &on, &own, uid, &ask);
    let aside = root.join("home/.local/bin/tiles-0.3.1-old");
    assert_eq!(
        settled,
        Settled {
            lines: vec![
                format!(
                    "moved the other tiles, {}, version 0.3.1, aside to {}",
                    local.display(),
                    aside.display()
                ),
                format!("a terminal runs {}, version 0.3.2", kept.display()),
                "open a new terminal tab, or run hash -r, so the shell forgets the old one".into(),
            ],
            moved: vec![local.clone()],
        }
    );
    assert!(!local.exists());
    assert_eq!(
        std::fs::read(&aside).unwrap(),
        before,
        "renamed, never changed"
    );
    assert!(
        std::fs::symlink_metadata(&kept)
            .unwrap()
            .file_type()
            .is_symlink(),
        "Homebrew's link is left as it was"
    );
    // A second run finds one tiles and says nothing.
    assert_eq!(settle(&kept, &on, &own, uid, &ask), Settled::default());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_copy_tiles_did_not_put_there_or_that_is_not_yours_is_named_and_left() {
    let root = scratch("left");
    let kept = tiles(&root.join("home/.local/bin/tiles"), "0.3.3");
    let mine = tiles(&root.join("home/bin/tiles"), "0.3.1");
    let other = tiles(&root.join("usr/local/bin/tiles"), "0.2.0");
    let silent = tiles(&root.join("custom/tiles"), "");
    let brew = brewed(&root.join("opt/homebrew"), "0.3.2");
    let on = path(&[
        root.join("home/bin"),
        root.join("home/.local/bin"),
        root.join("usr/local/bin"),
        root.join("custom"),
        root.join("opt/homebrew/bin"),
    ]);
    // With TILES_BIN_DIR naming the custom folder, its silent copy is in a
    // place of Tiles' own but says no version, so it is left too.
    let own = own_places(&|k: &str| match k {
        "HOME" => Some(root.join("home").display().to_string()),
        "TILES_BIN_DIR" => Some(root.join("custom").display().to_string()),
        _ => None,
    });
    assert_eq!(own, [root.join("custom/tiles"), kept.clone()]);
    let settled = settle(&kept, &on, &own, me(&kept), &ask);
    assert!(settled.moved.is_empty(), "{settled:?}");
    assert_eq!(
        settled.lines[0],
        format!(
            "another tiles is on PATH, {}, version 0.3.1; Tiles did not put it there, so it is left: mv -n {} {}",
            mine.display(),
            mine.display(),
            root.join("home/bin/tiles-0.3.1-old").display()
        )
    );
    assert!(
        settled.lines[1].starts_with(&format!(
            "another tiles is on PATH, {}, version 0.2.0; Tiles did not put it there, so it is left: mv -n ",
            other.display()
        )),
        "{settled:?}"
    );
    assert!(
        settled.lines[2].starts_with(&format!(
            "another tiles is on PATH, {}, which printed no version; it does not say it is a tiles, so it is left: mv -n ",
            silent.display()
        )),
        "{settled:?}"
    );
    assert_eq!(
        settled.lines[3],
        format!(
            "another tiles is on PATH, {}, version 0.3.2, from Homebrew; brew uninstall tileshq/tap/tiles removes it",
            brew.display()
        )
    );
    assert_eq!(
        settled.lines.last().unwrap(),
        &format!(
            "a terminal runs {}, not {}, until that one is moved",
            mine.display(),
            kept.display()
        )
    );
    for p in [&mine, &other, &silent, &brew, &kept] {
        assert!(p.exists(), "{}", p.display());
    }
    // A copy of another user's, in a place of Tiles' own, is left with sudo.
    let root2 = scratch("theirs");
    let kept2 = brewed(&root2.join("opt/homebrew"), "0.3.2");
    let old = tiles(&root2.join("home/.local/bin/tiles"), "0.3.1");
    let on2 = path(&[
        root2.join("home/.local/bin"),
        root2.join("opt/homebrew/bin"),
    ]);
    let settled = settle(&kept2, &on2, std::slice::from_ref(&old), me(&old) + 1, &ask);
    assert_eq!(settled.moved, Vec::<PathBuf>::new());
    assert!(
        settled.lines[0].ends_with(&format!(
            "; it is not yours, so it is left: sudo mv -n {} {}",
            old.display(),
            root2.join("home/.local/bin/tiles-0.3.1-old").display()
        )),
        "{settled:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

#[test]
fn brew_is_the_one_in_the_prefix_homebrews_tiles_is_in() {
    let root = scratch("brew");
    let kept = brewed(&root.join("custom/brew"), "0.3.2");
    let none = |_: &str| None::<String>;
    let nowhere = |_: &str| None::<PathBuf>;
    let on_path = |_: &str| Some(PathBuf::from("/somewhere/bin/brew"));
    // No brew in the prefix: HOMEBREW_PREFIX's, then the one on PATH.
    assert_eq!(brew_for(&kept, &none, &nowhere), None);
    assert_eq!(
        brew_for(&kept, &none, &on_path),
        Some(PathBuf::from("/somewhere/bin/brew"))
    );
    let named = tiles(&root.join("named/bin/brew"), "");
    let prefix = root.join("named").display().to_string();
    assert_eq!(
        brew_for(
            &kept,
            &|k: &str| (k == "HOMEBREW_PREFIX").then(|| prefix.clone()),
            &on_path
        ),
        Some(named)
    );
    let own = tiles(&root.join("custom/brew/bin/brew"), "");
    assert_eq!(
        brew_for(
            &kept,
            &|k: &str| (k == "HOMEBREW_PREFIX").then(|| prefix.clone()),
            &on_path
        ),
        Some(own)
    );
    let _ = std::fs::remove_dir_all(&root);
}
