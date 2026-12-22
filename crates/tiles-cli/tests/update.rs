//! `tiles update` end to end (ADR-032, ADR-129): the binary under test, with
//! a fake `gh` first on `PATH` that serves a fake releases directory, refuses
//! a release whose `SHA256SUMS` the release key did not sign, unsigned or
//! signed by a throwaway key, and leaves the `tiles` in `TILES_BIN_DIR` as it
//! was, its new `tiles` never run. The binary pins the real release key,
//! whose private half no test holds, so the replace itself is covered by
//! `src/update/tests.rs`, which pins a throwaway key, on every platform.
//! Never the real repository or the network. Releases ship for macOS only,
//! so these run there.
#![cfg(target_os = "macos")]

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn target() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "aarch64-apple-darwin"
    } else {
        "x86_64-apple-darwin"
    }
}

fn script(path: &Path, body: &str) {
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A machine with `tiles` 0.1.4 in `bin/`, release v9.9.9 in `releases/`
/// and a signed-in fake `gh` in `path/`.
fn machine(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("tiles-update-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for d in ["bin", "path", "releases", "stage", "home", "tmp"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    script(
        &root.join("bin/tiles"),
        "echo 'tiles 0.1.4 (intent schema 1)'",
    );
    let name = format!("tiles-v9.9.9-{}", target());
    std::fs::create_dir_all(root.join("stage").join(&name)).unwrap();
    script(
        &root.join("stage").join(&name).join("tiles"),
        &format!(
            "touch '{}'\necho 'tiles 9.9.9 (intent schema 1)'",
            root.join("ran").display()
        ),
    );
    let archive = format!("{name}.tar.gz");
    let made = Command::new("tar")
        .arg("-czf")
        .arg(root.join("releases").join(&archive))
        .arg("-C")
        .arg(root.join("stage"))
        .arg(&name)
        .status()
        .unwrap();
    assert!(made.success());
    let sum = Command::new("shasum")
        .args(["-a", "256", &archive])
        .current_dir(root.join("releases"))
        .output()
        .unwrap();
    std::fs::write(root.join("releases/SHA256SUMS"), sum.stdout).unwrap();
    script(
        &root.join("path/gh"),
        &format!(
            r#"echo "$*" >> "{root}/gh.log"
case "$1 $2" in
  "auth status") exit 0 ;;
  "release view") echo v9.9.9 ;;
  "release download")
    while [ $# -gt 0 ]; do [ "$1" = --dir ] && cp "{root}/releases/"* "$2/"; shift; done ;;
esac"#,
            root = root.display()
        ),
    );
    root
}

fn tiles(root: &Path, args: &[&str]) -> Output {
    Command::new(TILES)
        .args(args)
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                root.join("bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("TILES_BIN_DIR", root.join("bin"))
        .env("TMPDIR", root.join("tmp"))
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .output()
        .unwrap()
}

fn installed(root: &Path) -> String {
    String::from_utf8(
        Command::new(root.join("bin/tiles"))
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
}

/// `tiles update` on `root` exits 1 with `said`, never runs the release's
/// `tiles`, and leaves the installed one and nothing else.
fn assert_refused(root: &Path, said: &str) {
    let out = tiles(root, &["update"]);
    assert!(!out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stderr), said);
    assert!(
        !root.join("ran").exists(),
        "the refused release's tiles ran"
    );
    assert_eq!(installed(root), "tiles 0.1.4 (intent schema 1)\n");
    let left: Vec<_> = std::fs::read_dir(root.join("bin")).unwrap().collect();
    assert_eq!(left.len(), 1, "only tiles in bin/");
    let left: Vec<_> = std::fs::read_dir(root.join("tmp")).unwrap().collect();
    assert!(left.is_empty(), "nothing left to unpack in");
}

#[test]
fn tiles_update_refuses_a_release_the_release_key_did_not_sign() {
    let root = machine("unsigned");
    let out = tiles(&root, &["update", "--check"]);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "Tiles v9.9.9 is available; run tiles update\n"
    );
    assert_refused(
        &root,
        "tiles: release v9.9.9 of tileshq/tiles has no SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; nothing was replaced\n",
    );
    let log = std::fs::read_to_string(root.join("gh.log")).unwrap();
    assert!(
        log.contains(&format!(
            "release download v9.9.9 --repo tileshq/tiles --dir {}",
            root.join("tmp").display()
        )),
        "{log}"
    );
    assert!(
        log.contains(" --pattern SHA256SUMS --pattern SHA256SUMS.sig\n"),
        "{log}"
    );

    // Signed, by a key made here for the test and not the release key.
    let made = Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-C", "tiles-release", "-f"])
        .arg(root.join("key"))
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(made.success());
    let signed = Command::new("/usr/bin/ssh-keygen")
        .args(["-q", "-Y", "sign", "-n", "tiles-release", "-f"])
        .arg(root.join("key"))
        .arg(root.join("releases/SHA256SUMS"))
        .stdin(Stdio::null())
        .status()
        .unwrap();
    assert!(signed.success());
    assert_refused(
        &root,
        "tiles: SHA256SUMS is not signed by the Tiles release key; nothing was replaced\n",
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn without_gh_or_the_network_tiles_update_prints_the_steps_by_hand() {
    // Without gh, tiles update downloads the public release with curl; a
    // proxy nothing listens on keeps that curl off the network here.
    let root = machine("steps");
    std::fs::remove_file(root.join("path/gh")).unwrap();
    let out = Command::new(TILES)
        .args(["update"])
        .env(
            "PATH",
            format!("{}:/usr/bin:/bin", root.join("bin").display()),
        )
        .env("HOME", root.join("home"))
        .env("TILES_BIN_DIR", root.join("bin"))
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.starts_with(
            "tiles: cannot download https://github.com/tileshq/tiles/releases/latest: curl exited "
        ),
        "{said}"
    );
    assert!(
        said.contains(", so tiles update cannot download the release itself."),
        "{said}"
    );
    assert!(
        said.contains("\n  1. open https://github.com/tileshq/tiles/releases/latest "),
        "{said}"
    );
    assert!(said.contains("\n  2. download tiles-<tag>-"), "{said}");
    assert!(said.contains(", SHA256SUMS and SHA256SUMS.sig\n"), "{said}");
    assert_eq!(installed(&root), "tiles 0.1.4 (intent schema 1)\n");
    let _ = std::fs::remove_dir_all(&root);
}
