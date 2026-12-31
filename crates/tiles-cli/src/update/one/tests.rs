//! [`super`] against fake filesystems: Homebrew's layout in a temporary
//! prefix, `tiles` copies that are shell scripts naming a version, and
//! never the real Homebrew, home or `PATH`.

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use super::{Settled, brew_for, by_brew, homebrews, left, own_places, settle};
use crate::copies::{Copies, find};
use crate::update::{Args, Installed};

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
    // The laptop of ADR-178: install.sh's 0.3.1 in ~/.local/bin first on PATH,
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
            behind: false,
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
    // Another Homebrew's brew, as an Intel /usr/local beside /opt/homebrew
    // has, is never run for this one's tiles.
    tiles(&root.join("other/bin/brew"), "");
    assert_eq!(brew_for(&kept), None);
    let own = tiles(&root.join("custom/brew/bin/brew"), "");
    // brew_for names the brew by its real path; macOS's temp folder is
    // under /var, a link to /private/var.
    assert_eq!(brew_for(&kept), Some(own.canonicalize().unwrap()));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_the_kept_tiles_off_path_the_one_a_terminal_runs_is_left_where_it_is() {
    // TILES_BIN_DIR names a scratch folder not on PATH; ~/.local/bin/tiles
    // is first on PATH, the tiles a terminal runs, and a hand copy in ~/bin
    // is later.
    let root = scratch("off-path");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.1");
    let hand = tiles(&root.join("home/bin/tiles"), "0.3.0");
    let kept = tiles(&root.join("scratch/tiles"), "0.3.3");
    let on = path(&[root.join("home/.local/bin"), root.join("home/bin")]);
    let own = own_places(&|k: &str| match k {
        "HOME" => Some(root.join("home").display().to_string()),
        "TILES_BIN_DIR" => Some(root.join("scratch").display().to_string()),
        _ => None,
    });
    assert_eq!(own, [kept.clone(), local.clone()]);
    let uid = me(&local);
    let hand_mv = format!(
        "mv -n {} {}",
        hand.display(),
        root.join("home/bin/tiles-0.3.0-old").display()
    );
    let settled = settle(&kept, &on, &own, uid, &ask);
    assert_eq!(
        settled,
        Settled {
            lines: vec![
                format!(
                    "another tiles is on PATH, {}, version 0.3.0; Tiles did not put it there, so it is left: {hand_mv}",
                    hand.display()
                ),
                format!(
                    "a terminal runs {}, not {}, which is not on PATH",
                    local.display(),
                    kept.display()
                ),
            ],
            moved: Vec::new(),
            behind: false,
        }
    );
    assert!(local.exists() && hand.exists());
    // check and doctor, run by ~/.local/bin/tiles, name only the hand
    // copy's mv; following them leaves the one a terminal runs.
    let (left, _) = left(&kept, &on, &own, uid, &ask);
    let found = find(&on, &local, "0.3.1", uid, &ask);
    let check = found.check(&left, None).unwrap();
    assert_eq!(
        check,
        format!(
            "tiles on PATH: a terminal runs {} (version 0.3.1); also on PATH: {} (version 0.3.0); to leave one, run: {hand_mv}",
            local.display(),
            hand.display()
        )
    );
    assert_eq!(
        found.doctor(&left, None),
        [format!(
            "tiles: {}, version 0.3.0, is later on PATH than this one; to leave one, run: {hand_mv}",
            hand.display()
        )]
    );
    for o in &left {
        o.move_aside().unwrap();
    }
    let after = find(&on, &local, "0.3.1", uid, &ask);
    assert!(after.on_path && after.others.is_empty(), "{after:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_homebrew_copy_update_leaves_is_named_with_brew_uninstall_never_mv() {
    // TILES_BIN_DIR, on PATH, names where tiles update writes, so Homebrew's
    // tiles later on PATH is left, and named as tiles update names it.
    let root = scratch("brew-left");
    let kept = tiles(&root.join("mine/tiles"), "0.3.3");
    let brew = brewed(&root.join("opt/homebrew"), "0.3.2");
    let on = path(&[root.join("mine"), root.join("opt/homebrew/bin")]);
    let own = own_places(&|k: &str| {
        (k == "TILES_BIN_DIR").then(|| root.join("mine").display().to_string())
    });
    let uid = me(&kept);
    let settled = settle(&kept, &on, &own, uid, &ask);
    assert!(
        settled.lines[0].ends_with("from Homebrew; brew uninstall tileshq/tap/tiles removes it"),
        "{settled:?}"
    );
    let (left, _) = left(&kept, &on, &own, uid, &ask);
    let found = find(&on, &kept, "0.3.3", uid, &ask);
    let check = found.check(&left, None).unwrap();
    assert!(
        check.ends_with("; to leave one, run: brew uninstall tileshq/tap/tiles"),
        "{check}"
    );
    assert!(!check.contains("mv -n"), "{check}");
    let doctor = found.doctor(&left, None);
    assert!(
        doctor[0].ends_with("; to leave one, run: brew uninstall tileshq/tap/tiles"),
        "{doctor:?}"
    );
    assert!(
        std::fs::symlink_metadata(&brew)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn check_and_doctor_send_to_tiles_update_only_the_copies_it_moves() {
    // Homebrew's tiles runs; later on PATH, install.sh's copy in
    // ~/.local/bin, which tiles update moves, and a hand copy in ~/bin,
    // which it leaves.
    let root = scratch("advice");
    let kept = brewed(&root.join("opt/homebrew"), "0.3.2");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.1");
    let hand = tiles(&root.join("home/bin/tiles"), "0.3.0");
    let own = own_places(&|k: &str| (k == "HOME").then(|| root.join("home").display().to_string()));
    let uid = me(&local);
    let hand_mv = format!(
        "mv -n {} {}",
        hand.display(),
        root.join("home/bin/tiles-0.3.0-old").display()
    );

    let on = path(&[root.join("opt/homebrew/bin"), root.join("home/.local/bin")]);
    let found = find(&on, &kept, "0.3.2", uid, &ask);
    let (none, _) = left(&kept, &on, &own, uid, &ask);
    assert!(none.is_empty(), "{none:?}");
    assert!(
        found
            .check(&none, None)
            .unwrap()
            .ends_with("; run tiles update to leave one")
    );
    assert!(found.doctor(&none, None)[0].ends_with("; tiles update leaves one tiles on PATH"));

    let on = path(&[root.join("opt/homebrew/bin"), root.join("home/bin")]);
    let found = find(&on, &kept, "0.3.2", uid, &ask);
    let (hand_left, _) = left(&kept, &on, &own, uid, &ask);
    assert_eq!(
        found.check(&hand_left, None).unwrap(),
        format!(
            "tiles on PATH: a terminal runs {} (version 0.3.2); also on PATH: {} (version 0.3.0); to leave one, run: {hand_mv}",
            kept.display(),
            hand.display()
        )
    );
    let doctor = found.doctor(&hand_left, None);
    assert!(
        doctor[0].ends_with(&format!(
            ", is later on PATH than this one; to leave one, run: {hand_mv}"
        )),
        "{doctor:?}"
    );

    let on = path(&[
        root.join("opt/homebrew/bin"),
        root.join("home/.local/bin"),
        root.join("home/bin"),
    ]);
    let found = find(&on, &kept, "0.3.2", uid, &ask);
    let (both, _) = left(&kept, &on, &own, uid, &ask);
    assert!(
        found.check(&both, None).unwrap().ends_with(&format!(
            "; run tiles update, then, to leave one: {hand_mv}"
        )),
        "{:?}",
        found.check(&both, None)
    );
    let doctor = found.doctor(&both, None);
    assert!(
        doctor[0].ends_with("; tiles update leaves one tiles on PATH"),
        "{doctor:?}"
    );
    assert!(
        doctor[1].ends_with(&format!("; to leave one, run: {hand_mv}")),
        "{doctor:?}"
    );
    // What check says tiles update does is what it does.
    let settled = settle(&kept, &on, &own, uid, &ask);
    assert_eq!(settled.moved, [local]);
    assert!(hand.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_homebrews_tap_behind_a_newer_copy_of_tiles_own_stays_and_nothing_names_brews_mv() {
    // Homebrew's 0.3.2 is first on PATH, the tap lagging the 0.3.3 run
    // from ~/.local/bin by its full path.
    let root = scratch("brew-ahead");
    let brew = brewed(&root.join("opt/homebrew"), "0.3.2");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.3");
    let on = path(&[root.join("opt/homebrew/bin"), root.join("home/.local/bin")]);
    let uid = me(&local);
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let own = own_places(&env);
    let found = find(&on, &local, "0.3.3", uid, &ask);
    assert!(found.others[0].stale(), "{found:?}");
    let brew_mv = format!("mv -n {}", brew.display());
    // tiles update leaves both: Homebrew's is behind, the newer one stays.
    let settled = settle(&brew, &on, &own, uid, &ask);
    assert!(settled.behind && settled.moved.is_empty(), "{settled:?}");
    assert_eq!(
        settled.lines,
        [
            format!(
                "the other tiles, {}, version 0.3.3, is left: Homebrew's tiles, {}, version 0.3.2, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
                local.display(),
                brew.display()
            ),
            format!("a terminal runs {}, version 0.3.2", brew.display()),
        ]
    );
    assert!(local.exists());
    // check and doctor say the same: Homebrew's is behind and brew upgrade
    // brings it level; never brew uninstall, nor an mv of either.
    let (left, behind) = crate::update::left_in(&found, &env, &on, uid);
    assert!(left.is_empty(), "{left:?}");
    assert_eq!(behind.as_deref(), Some(brew.as_path()));
    let level = format!(
        "Homebrew's tiles, {}, is behind a newer copy; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
        brew.display()
    );
    let check = found.check(&left, behind.as_deref()).unwrap();
    assert!(
        check.ends_with(&format!("; {level}, then tiles update leaves one")),
        "{check}"
    );
    let doctor = found.doctor(&left, behind.as_deref());
    assert_eq!(doctor.len(), 1, "{doctor:?}");
    assert!(doctor[0].ends_with(&format!("; {level}")), "{doctor:?}");
    let local_mv = format!("mv -n {}", local.display());
    for line in std::iter::once(&check)
        .chain(&doctor)
        .chain(&found.found())
        .chain(&settled.lines)
    {
        assert!(
            !line.contains(&brew_mv) && !line.contains(&local_mv) && !line.contains("uninstall"),
            "{line}"
        );
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_homebrews_tap_behind_the_newer_copy_first_on_path_keeps_running() {
    // install.sh's 0.3.3 first on PATH; brew upgrade left Homebrew's at
    // 0.3.2. The 0.3.3 stays and runs; an older copy is still moved.
    let root = scratch("tap-lag");
    let brew = brewed(&root.join("opt/homebrew"), "0.3.2");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.3");
    let on = path(&[root.join("home/.local/bin"), root.join("opt/homebrew/bin")]);
    let uid = me(&local);
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let own = own_places(&env);
    // tiles check and tiles doctor, run by the 0.3.3, say brew upgrade.
    let found = find(&on, &local, "0.3.3", uid, &ask);
    let (left, behind) = crate::update::left_in(&found, &env, &on, uid);
    assert!(left.is_empty(), "{left:?}");
    let level = format!(
        "Homebrew's tiles, {}, is behind a newer copy; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
        brew.display()
    );
    assert_eq!(
        found.check(&left, behind.as_deref()).unwrap(),
        format!(
            "tiles on PATH: a terminal runs {} (version 0.3.3); also on PATH: {} (version 0.3.2); {level}, then tiles update leaves one",
            local.display(),
            brew.display()
        )
    );
    assert_eq!(
        found.doctor(&left, behind.as_deref()),
        [format!(
            "tiles: {}, version 0.3.2, is later on PATH than this one; {level}",
            brew.display()
        )]
    );
    let settled = settle(&brew, &on, &own, uid, &ask);
    assert_eq!(
        settled,
        Settled {
            lines: vec![
                format!(
                    "the other tiles, {}, version 0.3.3, is left: Homebrew's tiles, {}, version 0.3.2, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
                    local.display(),
                    brew.display()
                ),
                format!("a terminal runs {}, version 0.3.3", local.display()),
            ],
            moved: Vec::new(),
            behind: true,
        }
    );
    assert!(local.exists());
    tiles(&local, "0.3.2");
    let settled = settle(&brew, &on, &own, uid, &ask);
    assert!(
        !settled.behind && settled.moved == [local.clone()],
        "{settled:?}"
    );
    assert!(!local.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_homebrews_tap_behind_check_and_doctor_follow_tiles_update_for_three_copies() {
    // The running ~/bin/tiles 0.3.4 first, install.sh's 0.3.3, then
    // Homebrew's 0.3.2: tiles update upgrades Homebrew's, leaves the 0.3.3
    // as Homebrew's tap is behind, and names ~/bin/tiles with its mv, which
    // Tiles did not put there. check and doctor say the same.
    let root = scratch("tap-lag-three");
    let brew = brewed(&root.join("opt/homebrew"), "0.3.2");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.3");
    let bin = tiles(&root.join("home/bin/tiles"), "0.3.4");
    let on = path(&[
        root.join("home/bin"),
        root.join("home/.local/bin"),
        root.join("opt/homebrew/bin"),
    ]);
    let uid = me(&bin);
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let found = find(&on, &bin, "0.3.4", uid, &ask);
    let (left, behind) = crate::update::left_in(&found, &env, &on, uid);
    assert_eq!(
        left.iter().map(|o| o.path.as_path()).collect::<Vec<_>>(),
        [bin.as_path()]
    );
    assert_eq!(behind.as_deref(), Some(brew.as_path()));
    let level = format!(
        "Homebrew's tiles, {}, is behind a newer copy; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
        brew.display()
    );
    let bin_mv = left[0].mv().unwrap();
    assert_eq!(
        found.check(&left, behind.as_deref()).unwrap(),
        format!(
            "tiles on PATH: a terminal runs {} (version 0.3.4); also on PATH: {} (version 0.3.3), {} (version 0.3.2); {level}, then run tiles update, then, to leave one: {bin_mv}",
            bin.display(),
            local.display(),
            brew.display()
        )
    );
    for line in found.doctor(&left, behind.as_deref()) {
        assert!(line.ends_with(&format!("; {level}")), "{line}");
    }
    let settled = settle(&brew, &on, &own_places(&env), uid, &ask);
    assert!(settled.behind && settled.moved.is_empty(), "{settled:?}");
    assert!(
        settled.lines[0].ends_with(&format!("so it is left: {bin_mv}")),
        "{settled:?}"
    );
    assert!(local.exists() && bin.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Cargo's record of a `cargo install` of `tiles-cli` in `root`, as cargo
/// writes `.crates2.json` beside the `bin` it installs into.
fn cargo_record(root: &Path) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(
        root.join(".crates2.json"),
        r#"{"installs":{"tiles-cli 0.0.0 (git+https://github.com/tileshq/tiles?tag=v0.3.2#0123abcd)":{"version_req":null,"bins":["tiles"],"features":[],"all_features":false,"no_default_features":false,"profile":"release","target":"aarch64-apple-darwin","rustc":"rustc 1.95.0"}}}"#,
    )
    .unwrap();
}

#[test]
fn a_cargo_copy_is_named_with_cargo_uninstall_never_mv() {
    // A cargo-installed 0.3.2 first on PATH, and the release build tiles
    // update wrote to ~/.local/bin after it.
    let root = scratch("cargo-left");
    cargo_record(&root.join("home/.cargo"));
    let cargo = tiles(&root.join("home/.cargo/bin/tiles"), "0.3.2");
    let kept = tiles(&root.join("home/.local/bin/tiles"), "0.3.3");
    let cargo_root = std::fs::canonicalize(root.join("home/.cargo")).unwrap();
    let on = path(&[root.join("home/.cargo/bin"), root.join("home/.local/bin")]);
    let own = own_places(&|k: &str| (k == "HOME").then(|| root.join("home").display().to_string()));
    let uid = me(&kept);
    let before = std::fs::read(&cargo).unwrap();
    let settled = settle(&kept, &on, &own, uid, &ask);
    assert_eq!(settled.moved, Vec::<PathBuf>::new());
    assert_eq!(
        settled.lines[0],
        format!(
            "another tiles is on PATH, {}, version 0.3.2, from cargo; cargo uninstall --root {} tiles-cli removes it",
            cargo.display(),
            cargo_root.display()
        )
    );
    assert!(
        !settled.lines.iter().any(|l| l.contains("mv -n")),
        "{settled:?}"
    );
    assert_eq!(std::fs::read(&cargo).unwrap(), before);
    let (left, _) = left(&kept, &on, &own, uid, &ask);
    let found = find(&on, &kept, "0.3.3", uid, &ask);
    let check = found.check(&left, None).unwrap();
    assert!(
        check.ends_with(&format!(
            "; to leave one, run: cargo uninstall --root {} tiles-cli",
            cargo_root.display()
        )),
        "{check}"
    );
    assert!(!check.contains("mv -n"), "{check}");
    let doctor = found.doctor(&left, None);
    assert!(doctor.iter().all(|l| !l.contains("mv -n")), "{doctor:?}");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn from_cargos_tiles_cargos_is_kept_and_tiles_own_copy_is_moved_aside() {
    // cargo's tiles first on PATH runs tiles update, which runs cargo and
    // keeps cargo's; install.sh's older copy in ~/.local/bin is moved aside,
    // and check says tiles update leaves one.
    let root = scratch("cargo-kept");
    cargo_record(&root.join("home/.cargo"));
    let cargo = tiles(&root.join("home/.cargo/bin/tiles"), "0.3.3");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.1");
    let on = path(&[root.join("home/.cargo/bin"), root.join("home/.local/bin")]);
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let uid = me(&cargo);
    let found = find(&on, &cargo, "0.3.3", uid, &ask);
    let (left, behind) = crate::update::left_in(&found, &env, &on, uid);
    assert!(left.is_empty() && behind.is_none(), "{left:?}");
    assert!(
        found
            .check(&left, None)
            .unwrap()
            .ends_with("; run tiles update to leave one"),
        "{:?}",
        found.check(&left, None)
    );
    let settled = settle(&cargo, &on, &own_places(&env), uid, &ask);
    assert_eq!(settled.moved, std::slice::from_ref(&local));
    assert!(!local.exists());
    assert!(root.join("home/.local/bin/tiles-0.3.1-old").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_cargo_copy_at_a_place_of_tiles_own_is_named_with_cargo_uninstall_never_moved() {
    // cargo install --root ~/.local puts cargo's tiles at ~/.local/bin/tiles,
    // where install.sh writes its own. Homebrew's newer tiles is kept: the
    // older copy there is cargo's, by the record beside its bin, so it is
    // named with cargo uninstall and never renamed.
    let root = scratch("cargo-at-own");
    let kept = brewed(&root.join("opt/homebrew"), "0.3.3");
    cargo_record(&root.join("home/.local"));
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.2");
    let cargo_root = std::fs::canonicalize(root.join("home/.local")).unwrap();
    let on = path(&[root.join("opt/homebrew/bin"), root.join("home/.local/bin")]);
    let own = own_places(&|k: &str| (k == "HOME").then(|| root.join("home").display().to_string()));
    assert!(own.contains(&local), "{own:?}");
    let uid = me(&local);
    let before = std::fs::read(&local).unwrap();
    let settled = settle(&kept, &on, &own, uid, &ask);
    assert_eq!(settled.moved, Vec::<PathBuf>::new(), "{settled:?}");
    assert_eq!(
        settled.lines[0],
        format!(
            "another tiles is on PATH, {}, version 0.3.2, from cargo; cargo uninstall --root {} tiles-cli removes it",
            local.display(),
            cargo_root.display()
        )
    );
    assert_eq!(std::fs::read(&local).unwrap(), before);
    assert!(!root.join("home/.local/bin/tiles-0.3.2-old").exists());
    let (left, _) = left(&kept, &on, &own, uid, &ask);
    assert_eq!(
        left.iter().map(|o| o.path.clone()).collect::<Vec<_>>(),
        [local]
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn from_cargos_tiles_a_newer_copy_of_tiles_own_is_still_the_one_moved() {
    // cargo's tiles runs tiles update, which rebuilds it with cargo and keeps
    // it, even when install.sh's copy in ~/.local/bin, first on PATH, reads
    // a newer version: check names no copy to move by hand, as the update
    // moves that one aside, never cargo's.
    let root = scratch("cargo-kept-newer");
    cargo_record(&root.join("home/.cargo"));
    let cargo = tiles(&root.join("home/.cargo/bin/tiles"), "0.3.3");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.4");
    let on = path(&[root.join("home/.local/bin"), root.join("home/.cargo/bin")]);
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let uid = me(&cargo);
    let found = find(&on, &cargo, "0.3.3", uid, &ask);
    let (left, behind) = crate::update::left_in(&found, &env, &on, uid);
    assert!(left.is_empty() && behind.is_none(), "{left:?}");
    let check = found.check(&left, None).unwrap();
    assert!(
        check.ends_with("; run tiles update to leave one"),
        "{check}"
    );
    assert!(!check.contains("cargo uninstall"), "{check}");
    let settled = settle(&cargo, &on, &own_places(&env), uid, &ask);
    assert_eq!(settled.moved, std::slice::from_ref(&local));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_link_in_a_place_of_tiles_own_into_another_cellar_is_homebrews_and_stays() {
    // ~/.local/bin/tiles is a link into a second Homebrew's Cellar; the kept
    // one is the first Homebrew's. A link is Homebrew's by where it points,
    // so it is named with brew uninstall and never renamed.
    let root = scratch("own-link");
    let kept = brewed(&root.join("opt/homebrew"), "0.3.2");
    tiles(
        &root.join("usr/local/Cellar/tiles/0.3.1/bin/tiles"),
        "0.3.1",
    );
    std::fs::create_dir_all(root.join("home/.local/bin")).unwrap();
    let local = root.join("home/.local/bin/tiles");
    std::os::unix::fs::symlink(root.join("usr/local/Cellar/tiles/0.3.1/bin/tiles"), &local)
        .unwrap();
    let on = path(&[root.join("home/.local/bin"), root.join("opt/homebrew/bin")]);
    let own = own_places(&|k: &str| (k == "HOME").then(|| root.join("home").display().to_string()));
    let settled = settle(&kept, &on, &own, me(&local), &ask);
    assert_eq!(settled.moved, Vec::<PathBuf>::new(), "{settled:?}");
    assert!(
        settled.lines[0].ends_with("from Homebrew; brew uninstall tileshq/tap/tiles removes it"),
        "{settled:?}"
    );
    assert!(
        std::fs::symlink_metadata(&local)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_the_kept_tiles_off_path_no_copy_of_tiles_own_on_path_is_moved() {
    // Two places of Tiles' own on PATH, each with a copy of the user's, and
    // the kept one off PATH: moving the second would leave a terminal on
    // the first, never on the kept one, so neither moves.
    let root = scratch("off-path-own");
    let first = tiles(&root.join("a/tiles"), "0.3.1");
    let second = tiles(&root.join("b/tiles"), "0.3.0");
    let kept = tiles(&root.join("scratch/tiles"), "0.3.3");
    let on = path(&[root.join("a"), root.join("b")]);
    let own = [first.clone(), second.clone()];
    let settled = settle(&kept, &on, &own, me(&first), &ask);
    assert_eq!(settled.moved, Vec::<PathBuf>::new(), "{settled:?}");
    assert!(first.exists() && second.exists());
    assert!(
        settled.lines.iter().any(|l| l.starts_with(&format!(
            "another tiles is on PATH, {}, version 0.3.0; {} is not on PATH, so it is left: mv -n ",
            second.display(),
            kept.display()
        ))),
        "{settled:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Homebrew's tiles just upgraded can take more than 5 s to answer
/// `--version`, here on every launch; the update still names its version,
/// and settles the copies on the `PATH` it is given against that version,
/// never 0.0.0: a newer copy of Tiles' own stays, with Homebrew's tap
/// behind it.
#[test]
fn a_brew_upgrade_slow_to_say_its_version_is_named() {
    let root = scratch("brew-slow");
    let prefix = root.join("opt/homebrew");
    let kept = brewed(&prefix, "0.3.4");
    std::fs::write(
        prefix.join("Cellar/tiles/0.3.4/bin/tiles"),
        "#!/bin/sh\nsleep 6\necho 'tiles 0.3.4 (intent schema 1)'\n",
    )
    .unwrap();
    tiles(&prefix.join("bin/brew"), "");
    let local = tiles(&root.join("home/.local/bin/tiles"), "0.3.5");
    let home = root.join("home").display().to_string();
    let env = |k: &str| (k == "HOME").then(|| home.clone());
    let on = path(&[prefix.join("bin"), root.join("home/.local/bin")]);
    let out = by_brew(&Args::default(), &kept, &kept, &env, &on, &|| None, &[]).unwrap();
    assert_eq!(
        out,
        [
            format!("tiles at {} is version 0.3.4", kept.display()),
            format!(
                "the other tiles, {}, version 0.3.5, is left: Homebrew's tiles, {}, version 0.3.4, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release",
                local.display(),
                kept.display()
            ),
            format!("a terminal runs {}, version 0.3.4", kept.display()),
        ]
    );
    assert!(local.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Whether process `pid` has ended, given two seconds to be reaped.
fn ended(pid: &str) -> bool {
    let pid = rustix::process::Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_secs(2) {
        if rustix::process::test_kill_process(pid).is_err() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    false
}

/// A pull of Tiles' tap that hangs, as on a stalled download, is stopped
/// at its time limit, a `git` that ignores SIGTERM included, and the tap
/// counts as not brought up to date, so brew upgrades as it always does.
#[test]
fn a_tap_pull_that_hangs_is_stopped_at_its_time_limit() {
    let root = scratch("tap-hangs");
    let prefix = root.join("opt/homebrew");
    std::fs::create_dir_all(prefix.join("Library/Taps/tileshq/homebrew-tap/.git")).unwrap();
    let brew = prefix.join("bin/brew");
    std::fs::create_dir_all(brew.parent().unwrap()).unwrap();
    std::fs::write(
        &brew,
        format!(
            "#!/bin/sh\n[ \"$1\" = --repository ] && echo '{}'\n",
            prefix.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&brew, std::fs::Permissions::from_mode(0o755)).unwrap();
    let git = root.join("git");
    std::fs::write(
        &git,
        format!(
            "#!/bin/sh\n[ \"$3\" = config ] && exit 1\ntrap '' TERM\necho $$ > '{0}/git.pid'\ni=0\nwhile [ $i -lt 600 ]; do sleep 0.1; i=$((i+1)); done\n",
            root.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let start = std::time::Instant::now();
    assert!(!super::tap_updated(
        &brew,
        &git,
        std::time::Duration::from_secs(1),
        &|_| None
    ));
    let took = start.elapsed();
    assert!(took < std::time::Duration::from_secs(10), "{took:?}");
    let pid = std::fs::read_to_string(root.join("git.pid")).unwrap();
    assert!(ended(&pid), "git {pid} still runs");
    let _ = std::fs::remove_dir_all(&root);
}

/// The tap pull runs an `ssh` that fails at once rather than ask for a
/// passphrase or a host key, unless the user names an ssh of their own in
/// `GIT_SSH_COMMAND`, which the pull runs as it is, or in the tap's
/// `core.sshCommand`, which git reads itself. A fake `git` answers `config
/// --get core.sshCommand` as git does, the value and success when it is set,
/// failure when not, and records the `GIT_SSH_COMMAND` its pull sees.
#[test]
fn the_tap_pull_runs_an_ssh_that_asks_nothing_unless_the_user_names_one() {
    let root = scratch("tap-ssh");
    let prefix = root.join("opt/homebrew");
    std::fs::create_dir_all(prefix.join("Library/Taps/tileshq/homebrew-tap/.git")).unwrap();
    let brew = prefix.join("bin/brew");
    std::fs::create_dir_all(brew.parent().unwrap()).unwrap();
    std::fs::write(
        &brew,
        format!(
            "#!/bin/sh\n[ \"$1\" = --repository ] && echo '{}'\n",
            prefix.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&brew, std::fs::Permissions::from_mode(0o755)).unwrap();
    let git = root.join("git");
    std::fs::write(
        &git,
        format!(
            "#!/bin/sh\ncase \"$3\" in\n  config) [ -f '{0}/ssh-config' ] && cat '{0}/ssh-config' && exit 0; exit 1 ;;\n  pull) printf '%s' \"${{GIT_SSH_COMMAND-unset}}\" > '{0}/ssh.seen' ;;\nesac\n",
            root.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&git, std::fs::Permissions::from_mode(0o755)).unwrap();
    let seen = |env: &dyn Fn(&str) -> Option<String>| {
        let _ = std::fs::remove_file(root.join("ssh.seen"));
        assert!(super::tap_updated(
            &brew,
            &git,
            std::time::Duration::from_secs(10),
            env
        ));
        std::fs::read_to_string(root.join("ssh.seen")).unwrap()
    };
    assert_eq!(seen(&|_| None), "ssh -o BatchMode=yes");
    assert_eq!(
        seen(&|k| (k == "GIT_SSH_COMMAND").then(|| "ssh -i /keys/mine".to_string())),
        "ssh -i /keys/mine"
    );
    std::fs::write(root.join("ssh-config"), "ssh -i /keys/tap\n").unwrap();
    assert_eq!(seen(&|_| None), "unset");
    let _ = std::fs::remove_dir_all(&root);
}

/// A Homebrew prefix in `root` with Tiles' tap and a `brew` that answers
/// `--repository`, and a fake `git` in `root` running `body`.
fn tap_machine(root: &Path, body: &str) {
    let prefix = root.join("opt/homebrew");
    std::fs::create_dir_all(prefix.join("Library/Taps/tileshq/homebrew-tap/.git")).unwrap();
    std::fs::create_dir_all(prefix.join("bin")).unwrap();
    for (file, text) in [
        (
            prefix.join("bin/brew"),
            format!(
                "#!/bin/sh\n[ \"$1\" = --repository ] && echo '{}'\n",
                prefix.display()
            ),
        ),
        (root.join("git"), format!("#!/bin/sh\n{body}\n")),
    ] {
        std::fs::write(&file, text).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// Not a check of its own: with `TILES_TEST_TAP` naming a [`tap_machine`]
/// folder, it runs [`super::tap_updated`] there with this process's
/// environment, as `tiles update` does, so a test can run it in a process
/// of its own, with an environment of its own or sent a signal; then, as
/// it would start brew, a shell that sends itself `SIGHUP` and writes what
/// it printed to `hup-after`, `carried on` only when the signal is ignored.
#[test]
fn tap_pull_in_a_process_of_its_own() {
    let Some(root) = std::env::var_os("TILES_TEST_TAP").map(PathBuf::from) else {
        return;
    };
    let updated = super::tap_updated(
        &root.join("opt/homebrew/bin/brew"),
        &root.join("git"),
        std::time::Duration::from_secs(60),
        &|k| std::env::var(k).ok(),
    );
    std::fs::write(root.join("updated"), updated.to_string()).unwrap();
    let after = std::process::Command::new("/bin/sh")
        .args(["-c", "kill -HUP $$; echo carried on"])
        .output()
        .unwrap();
    std::fs::write(root.join("hup-after"), after.stdout).unwrap();
}

/// [`tap_pull_in_a_process_of_its_own`] in `root`, with no `GIT_SSH` or
/// `GIT_SSH_COMMAND` but `vars`.
fn tap_process(root: &Path, vars: &[(&str, &str)]) -> std::process::Command {
    let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
    cmd.args([
        "--exact",
        "update::one::tests::tap_pull_in_a_process_of_its_own",
        "--test-threads=1",
        "--nocapture",
    ])
    .env("TILES_TEST_TAP", root)
    .env_remove("GIT_SSH")
    .env_remove("GIT_SSH_COMMAND")
    .envs(vars.iter().copied())
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    cmd
}

/// Git runs `GIT_SSH` when neither `GIT_SSH_COMMAND` nor `core.sshCommand`
/// names an ssh, so a user's `GIT_SSH`, such as a wrapper that picks a key,
/// is left to run: the pull gets no `GIT_SSH_COMMAND`, which git would run
/// instead, and the user's `GIT_SSH` as it was.
#[test]
fn a_users_git_ssh_is_left_to_run_the_tap_pull() {
    let root = scratch("tap-git-ssh");
    tap_machine(
        &root,
        &format!(
            "case \"$3\" in\n  config) exit 1 ;;\n  pull) printf '%s|%s' \"${{GIT_SSH_COMMAND-unset}}\" \"${{GIT_SSH-unset}}\" > '{}/ssh.seen' ;;\nesac",
            root.display()
        ),
    );
    let status = tap_process(&root, &[("GIT_SSH", "/keys/wrapper")])
        .status()
        .unwrap();
    assert!(status.success(), "{status}");
    assert_eq!(
        std::fs::read_to_string(root.join("updated")).unwrap(),
        "true"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("ssh.seen")).unwrap(),
        "unset|/keys/wrapper"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A `SIGHUP` ignored on entry, as under `nohup tiles update` over ssh,
/// stays ignored: one sent while the pull runs neither stops the pull nor
/// ends `tiles update`, which carries on once the pull ends, and a command
/// it starts afterwards, as it starts brew, ignores `SIGHUP` too.
#[test]
fn a_hangup_ignored_on_entry_stays_ignored_through_the_tap_pull() {
    let root = scratch("tap-nohup");
    tap_machine(
        &root,
        &format!(
            "[ \"$3\" = config ] && exit 1\necho $$ > '{0}/git.pid'\nwhile [ ! -e '{0}/release' ]; do sleep 0.05; done",
            root.display()
        ),
    );
    let cmd = tap_process(&root, &[]);
    let program = cmd.get_program().to_owned();
    let args: Vec<_> = cmd.get_args().map(ToOwned::to_owned).collect();
    let mut nohup = std::process::Command::new("/bin/sh");
    nohup
        .args(["-c", "trap '' HUP; exec \"$0\" \"$@\""])
        .arg(program)
        .args(args)
        .envs(cmd.get_envs().filter_map(|(k, v)| v.map(|v| (k, v))))
        .env_remove("GIT_SSH")
        .env_remove("GIT_SSH_COMMAND")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut update = nohup.spawn().unwrap();
    let start = std::time::Instant::now();
    while !root.join("git.pid").exists() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "the pull did not start"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let pid = rustix::process::Pid::from_raw(update.id().try_into().unwrap()).unwrap();
    rustix::process::kill_process(pid, rustix::process::Signal::HUP).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(300));
    let early = update.try_wait().unwrap();
    std::fs::write(root.join("release"), "").unwrap();
    let status = update.wait().unwrap();
    assert_eq!(early, None, "tiles update ended on an ignored SIGHUP");
    assert!(status.success(), "{status}");
    assert_eq!(
        std::fs::read_to_string(root.join("updated")).unwrap(),
        "true"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("hup-after")).unwrap(),
        "carried on\n"
    );
    let _ = std::fs::remove_dir_all(&root);
}
