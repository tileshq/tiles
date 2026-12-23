//! `tiles update` where Homebrew has Tiles (ADR-178): the binary under test
//! runs from a Cellar under a temporary prefix through the prefix's
//! `bin/tiles` link, as `brew install tileshq/tap/tiles` leaves it, or
//! from `~/.local/bin`, where `scripts/install.sh` puts it, with
//! Homebrew's copy later on `PATH`. It runs the prefix's `brew upgrade
//! tileshq/tap/tiles` (a fake that logs its arguments) in place of a
//! download, moves the copy in `~/.local/bin` aside unless it is newer
//! than Homebrew's, and names the one a terminal runs. A signed-in fake
//! `gh` first on `PATH` logs any call. Never the real Homebrew or the
//! network. Nothing here needs a release build for this machine, so this
//! runs on every platform.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The binary under test at `to`.
fn place(to: &Path) {
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    if std::fs::hard_link(TILES, to).is_err() {
        std::fs::copy(TILES, to).unwrap();
    }
}

/// A machine with Homebrew's `tiles` in `prefix/Cellar/tiles/9.9.8`, linked
/// from `prefix/bin/tiles` (the binary under test unless `brewed_says`
/// names a version for a script to print), a `brew` in `prefix/bin` that
/// logs to `brew.log` and exits `brew_exit`, an empty home and temporary
/// directory, and a signed-in `gh` in `path/` that logs to `gh.log`.
fn machine(name: &str, brewed_says: Option<&str>, brew_exit: u8) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "tiles-update-homebrew-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let brewed = root.join("prefix/Cellar/tiles/9.9.8/bin/tiles");
    match brewed_says {
        None => place(&brewed),
        Some(v) => script(&brewed, &format!("echo 'tiles {v} (intent schema 1)'")),
    }
    std::fs::create_dir_all(root.join("prefix/bin")).unwrap();
    std::os::unix::fs::symlink(
        "../Cellar/tiles/9.9.8/bin/tiles",
        root.join("prefix/bin/tiles"),
    )
    .unwrap();
    script(
        &root.join("prefix/bin/brew"),
        &format!(
            "echo \"$*\" >> '{}'\nexit {brew_exit}",
            root.join("brew.log").display()
        ),
    );
    for d in ["home", "tmp"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    script(
        &root.join("path/gh"),
        &format!(
            "echo \"$*\" >> '{}'\ncase \"$1 $2\" in\n  \"auth status\") exit 0 ;;\n  \"release view\") echo v9.9.9 ;;\nesac",
            root.join("gh.log").display()
        ),
    );
    root
}

/// Runs `tiles update` and `args` through `tiles` with `PATH` naming
/// `path/`, then each of `bins` under `root`.
fn update(root: &Path, tiles: &Path, bins: &[&str], args: &[&str]) -> std::process::Output {
    let mut path = vec![root.join("path")];
    path.extend(bins.iter().map(|b| root.join(b)));
    path.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
    Command::new(tiles)
        .arg("update")
        .args(args)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("NO_COLOR", "1")
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("HOMEBREW_CELLAR")
        .env_remove("HOMEBREW_PREFIX")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("TILES_CONFIG_DIR")
        .env_remove("ZDOTDIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .output()
        .unwrap()
}

/// The machine's `brew upgrade` installs `version` in the Cellar and
/// links it from `prefix/bin/tiles`.
fn upgrades_to(root: &Path, version: &str, tail: &str) {
    script(
        &root.join("prefix/bin/brew"),
        &format!(
            "echo \"$*\" >> '{log}'\nmkdir -p '{p}/Cellar/tiles/{version}/bin'\nprintf '#!/bin/sh\\necho \"tiles {version}{tail}\"\\n' > '{p}/Cellar/tiles/{version}/bin/tiles'\nchmod 755 '{p}/Cellar/tiles/{version}/bin/tiles'\nrm -f '{p}/bin/tiles'\nln -s ../Cellar/tiles/{version}/bin/tiles '{p}/bin/tiles'",
            log = root.join("brew.log").display(),
            p = root.join("prefix").display()
        ),
    );
}

fn log(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(name)).unwrap_or_default()
}

#[test]
fn tiles_update_from_homebrew_runs_brew_upgrade_and_moves_tiles_own_copy_aside() {
    let root = machine("brewed", None, 0);
    let brewed = root.join("prefix/bin/tiles");
    upgrades_to(&root, "9.9.9", "");
    // install.sh's older copy in ~/.local/bin, later on PATH.
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.1 (intent schema 1)'");
    let out = update(&root, &brewed, &["prefix/bin", "home/.local/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    assert_eq!(log(&root, "gh.log"), "", "gh was asked for a release");
    let aside = root.join("home/.local/bin/tiles-0.3.1-old");
    assert_eq!(
        said,
        format!(
            "Homebrew keeps this machine's tiles, {b}; running brew upgrade tileshq/tap/tiles
tiles at {b} is version 9.9.9
moved the other tiles, {l}, version 0.3.1, aside to {a}
a terminal runs {b}, version 9.9.9
open a new terminal tab, or run hash -r, so the shell forgets the old one
",
            b = brewed.display(),
            l = local.display(),
            a = aside.display()
        )
    );
    assert!(!local.exists() && aside.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tiles_update_from_install_sh_upgrades_homebrews_copy_and_steps_aside_itself() {
    // The owner's laptop: install.sh's tiles first on PATH, Homebrew's after.
    let root = machine("local-first", Some("9.9.8"), 0);
    let local = root.join("home/.local/bin/tiles");
    place(&local);
    // Claude Code still set up with the tiles in ~/.local/bin.
    std::fs::write(
        root.join("home/.claude.json"),
        format!(
            "{{\"mcpServers\":{{\"tiles\":{{\"command\":\"{}\",\"args\":[\"mcp\"]}}}}}}",
            local.display()
        ),
    )
    .unwrap();
    let brewed = root.join("prefix/bin/tiles");
    let out = update(&root, &local, &["home/.local/bin", "prefix/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    let aside = root.join("home/.local/bin/tiles-0.0.0-old");
    assert_eq!(
        said,
        format!(
            "Homebrew keeps this machine's tiles, {b}; running brew upgrade tileshq/tap/tiles
tiles at {b} is version 9.9.8
moved the other tiles, {l}, version 0.0.0, aside to {a}
a terminal runs {b}, version 9.9.8
open a new terminal tab, or run hash -r, so the shell forgets the old one
your coding tools are still set up with the old tiles; run {b} setup
",
            b = brewed.display(),
            l = local.display(),
            a = aside.display()
        )
    );
    assert!(!local.exists() && aside.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_homebrews_tap_behind_the_newer_copy_stays_runs_and_nothing_is_rewired() {
    // brew upgrade leaves Homebrew's tiles at 0.3.2, its tap behind
    // install.sh's 0.3.3 in ~/.local/bin, first on PATH, which Tiles'
    // shell scripts run.
    let root = machine("tap-lag", None, 0);
    upgrades_to(&root, "0.3.2", " (chart schema 1)");
    let brewed = root.join("prefix/bin/tiles");
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.3 (intent schema 1)'");
    let config = root.join("home/.config/tiles");
    std::fs::create_dir_all(&config).unwrap();
    let shell = config.join("shell.sh");
    let path_sh = config.join("path.sh");
    let shell_text = format!(
        "# Added by tiles setup: each harness below\nlocal tiles='{}'\n",
        local.display()
    );
    let path_text = format!(
        "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it.\nPATH=\"{}:$PATH\"\n",
        local.parent().unwrap().display()
    );
    std::fs::write(&shell, &shell_text).unwrap();
    std::fs::write(&path_sh, &path_text).unwrap();
    let out = update(&root, &brewed, &["home/.local/bin", "prefix/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    assert_eq!(
        said,
        format!(
            "Homebrew keeps this machine's tiles, {b}; running brew upgrade tileshq/tap/tiles
tiles at {b} is version 0.3.2
the other tiles, {l}, version 0.3.3, is left: Homebrew's tiles, {b}, version 0.3.2, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release
a terminal runs {l}, version 0.3.3
",
            b = brewed.display(),
            l = local.display()
        )
    );
    assert!(local.exists());
    assert_eq!(std::fs::read_to_string(&shell).unwrap(), shell_text);
    assert_eq!(std::fs::read_to_string(&path_sh).unwrap(), path_text);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_homebrews_bin_off_path_and_its_tap_behind_nothing_is_rewired_to_it() {
    // Homebrew's tiles run by its full path, its bin off PATH; brew
    // upgrade leaves it at 0.3.2, behind install.sh's 0.3.3 in
    // ~/.local/bin, the one on PATH, which Tiles' shell scripts run.
    let root = machine("tap-lag-off", None, 0);
    let keg = root.join("prefix/Cellar/tiles/9.9.8/bin/tiles");
    script(
        &root.join("prefix/bin/brew"),
        &format!(
            "echo \"$*\" >> '{log}'\nrm -f '{k}'\nprintf '#!/bin/sh\\necho \"tiles 0.3.2 (intent schema 1)\"\\n' > '{k}'\nchmod 755 '{k}'",
            log = root.join("brew.log").display(),
            k = keg.display()
        ),
    );
    let brewed = root.join("prefix/bin/tiles");
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.3 (intent schema 1)'");
    let config = root.join("home/.config/tiles");
    std::fs::create_dir_all(&config).unwrap();
    let shell = config.join("shell.sh");
    let path_sh = config.join("path.sh");
    let shell_text = format!(
        "# Added by tiles setup: each harness below\nlocal tiles='{}'\n",
        local.display()
    );
    let path_text = format!(
        "# Added by tiles setup to put tiles on PATH; tiles shell off keeps it.\nPATH=\"{}:$PATH\"\n",
        local.parent().unwrap().display()
    );
    std::fs::write(&shell, &shell_text).unwrap();
    std::fs::write(&path_sh, &path_text).unwrap();
    let out = update(&root, &brewed, &["home/.local/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    let lines: Vec<&str> = said.lines().collect();
    assert!(
        lines.iter().any(|l| l.starts_with(&format!(
            "the other tiles, {}, version 0.3.3, is left: Homebrew's tiles, "
        , local.display())) && l.ends_with(", version 0.3.2, is behind it; brew upgrade tileshq/tap/tiles brings it level once Homebrew's tap has that release")),
        "{said}"
    );
    assert_eq!(
        lines.last().copied(),
        Some(format!("a terminal runs {}, version 0.3.3", local.display()).as_str()),
        "{said}"
    );
    assert!(
        !said.contains("setup") && !said.contains("pointed"),
        "{said}"
    );
    assert!(local.exists());
    assert_eq!(std::fs::read_to_string(&shell).unwrap(), shell_text);
    assert_eq!(std::fs::read_to_string(&path_sh).unwrap(), path_text);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_failed_brew_or_a_named_release_changes_nothing() {
    let root = machine("brew-fails", None, 1);
    let brewed = root.join("prefix/bin/tiles");
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.1 (intent schema 1)'");
    let bins = ["prefix/bin", "home/.local/bin"];
    let out = update(&root, &brewed, &bins, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "tiles: brew upgrade tileshq/tap/tiles failed (exit 1); nothing else was changed. Fix what brew printed above and run tiles update again, or set TILES_BIN_DIR to update a copy of your own\n"
    );
    assert!(local.exists());

    let out = update(&root, &brewed, &bins, &["v9.9.9"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!(
            "tiles: Homebrew keeps this machine's tiles, {}, and installs only the latest release, so tiles update cannot install v9.9.9; set TILES_BIN_DIR to a folder of your own to install it there\n",
            brewed.display()
        )
    );
    assert_eq!(
        log(&root, "brew.log"),
        "upgrade tileshq/tap/tiles\n",
        "brew ran once"
    );
    assert!(local.exists());
    let _ = std::fs::remove_dir_all(&root);
}
