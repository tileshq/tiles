//! `tiles update` run from a `tiles` Homebrew installed: the binary under
//! test, placed in a Cellar under a temporary prefix and run through the
//! prefix's `bin/tiles` link, as `brew install tileshq/tap/tiles` leaves
//! it. It refuses with the `brew upgrade` line, exits 1 and writes nothing,
//! so no second copy lands in `~/.local/bin` beside Homebrew's. A signed-in
//! fake `gh` first on `PATH` logs any call. Never the real Homebrew or the
//! network. The refusal comes before `tiles update` looks for a release
//! build for this machine, so this runs on every platform.

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

/// Every path under `dir`, sorted.
fn tree(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() && !p.is_symlink() {
                todo.push(p.clone());
            }
            out.push(p);
        }
    }
    out.sort();
    out
}

/// A machine with the binary under test in `prefix/Cellar/tiles/9.9.8`,
/// linked from `prefix/bin/tiles`, an empty home and temporary directory,
/// and a signed-in `gh` in `path/` that logs to `gh.log`.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "tiles-update-homebrew-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let keg = root.join("prefix/Cellar/tiles/9.9.8/bin");
    for d in [&keg, &root.join("prefix/bin"), &root.join("path")] {
        std::fs::create_dir_all(d).unwrap();
    }
    for d in ["home", "tmp"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let brewed = keg.join("tiles");
    if std::fs::hard_link(TILES, &brewed).is_err() {
        std::fs::copy(TILES, &brewed).unwrap();
    }
    std::os::unix::fs::symlink(
        "../Cellar/tiles/9.9.8/bin/tiles",
        root.join("prefix/bin/tiles"),
    )
    .unwrap();
    let gh = root.join("path/gh");
    std::fs::write(
        &gh,
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1 $2\" in\n  \"auth status\") exit 0 ;;\n  \"release view\") echo v9.9.9 ;;\nesac\n",
            root.join("gh.log").display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    root
}

/// Runs `tiles update` through `prefix/bin/tiles`, with `HOMEBREW_PREFIX`
/// naming the prefix when `prefix_set`.
fn update(root: &Path, prefix_set: bool) -> std::process::Output {
    let mut cmd = Command::new(root.join("prefix/bin/tiles"));
    cmd.arg("update")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                root.join("prefix/bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("HOMEBREW_CELLAR")
        .env_remove("HOMEBREW_PREFIX");
    if prefix_set {
        cmd.env("HOMEBREW_PREFIX", root.join("prefix"));
    }
    cmd.output().unwrap()
}

#[test]
fn tiles_update_from_homebrew_says_brew_upgrade_and_writes_nothing() {
    for prefix_set in [true, false] {
        let root = machine(if prefix_set { "prefix" } else { "shape" });
        let before = tree(&root);
        let out = update(&root, prefix_set);
        assert_eq!(
            out.status.code(),
            Some(1),
            "HOMEBREW_PREFIX set: {prefix_set}"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "tiles: this tiles came from Homebrew; to update it, run brew upgrade tileshq/tap/tiles\n"
        );
        assert_eq!(String::from_utf8_lossy(&out.stdout), "");
        assert!(!root.join("gh.log").exists(), "gh was asked for a release");
        assert_eq!(tree(&root), before, "a file was written or removed");
        assert!(!root.join("home/.local").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
