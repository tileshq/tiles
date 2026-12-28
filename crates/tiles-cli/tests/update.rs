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
        &format!("touch '{}'\necho 'tiles 9.9.9'", root.join("ran").display()),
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
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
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

#[test]
fn with_nothing_to_install_tiles_update_keeps_the_running_tiles_and_moves_the_older_one() {
    // The latest tiles runs from ~/bin, first on PATH, and an older
    // ~/.local/bin/tiles is later, with TILES_BIN_DIR unset: nothing is
    // installed, the running one is kept, never named with an mv, and the
    // older one of Tiles' own is moved aside.
    let root = machine("running-latest");
    script(
        &root.join("path/gh"),
        &format!(
            "echo \"$*\" >> '{}'\ncase \"$1 $2\" in\n  \"auth status\") exit 0 ;;\n  \"release view\") echo v0.0.0 ;;\nesac",
            root.join("gh.log").display()
        ),
    );
    let bin = root.join("home/bin/tiles");
    std::fs::create_dir_all(root.join("home/bin")).unwrap();
    std::fs::create_dir_all(root.join("home/.local/bin")).unwrap();
    if std::fs::hard_link(TILES, &bin).is_err() {
        std::fs::copy(TILES, &bin).unwrap();
    }
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.1 (intent schema 1)'");
    let out = Command::new(&bin)
        .arg("update")
        .env(
            "PATH",
            format!(
                "{}:{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                root.join("home/bin").display(),
                root.join("home/.local/bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("ZDOTDIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let aside = root.join("home/.local/bin/tiles-0.3.1-old");
    assert!(
        said.starts_with("tiles is already 0.0.0, the latest release; no update needed\n"),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "moved the other tiles, {}, version 0.3.1, aside to {}\n",
            local.display(),
            aside.display()
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "a terminal runs {}, version 0.0.0\n",
            bin.display()
        )),
        "{said}"
    );
    assert!(
        !said.contains(&format!("mv -n {}", bin.display())),
        "{said}"
    );
    assert!(bin.exists() && !local.exists() && aside.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_nothing_to_install_a_tiles_off_path_rewires_nothing() {
    // The latest tiles runs by its full path from a folder off PATH, and
    // Tiles' shell scripts run ~/.local/bin/tiles, on PATH: nothing is
    // installed, and the scripts are left as they are.
    let root = machine("off-path-latest");
    script(
        &root.join("path/gh"),
        "case \"$1 $2\" in\n  \"auth status\") exit 0 ;;\n  \"release view\") echo v0.0.0 ;;\nesac",
    );
    let off = root.join("home/off/tiles");
    std::fs::create_dir_all(root.join("home/off")).unwrap();
    std::fs::create_dir_all(root.join("home/.local/bin")).unwrap();
    if std::fs::hard_link(TILES, &off).is_err() {
        std::fs::copy(TILES, &off).unwrap();
    }
    let local = root.join("home/.local/bin/tiles");
    script(&local, "echo 'tiles 0.3.1 (intent schema 1)'");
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
        root.join("home/.local/bin").display()
    );
    std::fs::write(&shell, &shell_text).unwrap();
    std::fs::write(&path_sh, &path_text).unwrap();
    let out = Command::new(&off)
        .arg("update")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                root.join("home/.local/bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("TILES_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("ZDOTDIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        said,
        "tiles is already 0.0.0, the latest release; nothing to do\n"
    );
    assert_eq!(std::fs::read_to_string(&shell).unwrap(), shell_text);
    assert_eq!(std::fs::read_to_string(&path_sh).unwrap(), path_text);
    assert!(local.exists() && off.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn tiles_update_from_cargos_tiles_sets_the_built_one_up_asking_nothing() {
    // cargo's tiles, in ~/.cargo/bin, runs tiles update with an answer on
    // its input: a fake cargo builds v9.9.9 over it, a fake that logs its
    // setup and what it read, and ~/.local/bin is never written. The kept
    // tiles' setup --auto runs once, with nothing on its input (ADR-185).
    let root = machine("cargo-setup");
    let home = root.join("home/.cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::copy(TILES, &cargos).unwrap();
    let log = root.join("setup.log");
    let built = root.join("built");
    script(
        &built,
        &format!(
            "case \"$1\" in
  setup) echo \"$*\" >> '{log}'
    if [ -t 0 ]; then echo 'setup read a terminal' >> '{log}'
    elif read -r line; then echo \"setup read: $line\" >> '{log}'; fi
    [ \"$2\" != --auto ] || echo 'Set up Tiles for Claude Code.' ;;
  *) echo 'tiles 9.9.9' ;;
esac",
            log = log.display()
        ),
    );
    script(
        &root.join("path/cargo"),
        &format!(
            "root=\nwhile [ $# -gt 0 ]; do [ \"$1\" = --root ] && root=\"$2\"; shift; done\ncp '{b}' \"$root/bin/tiles.new\"\nmv \"$root/bin/tiles.new\" \"$root/bin/tiles\"",
            b = built.display()
        ),
    );
    let mut child = Command::new(&cargos)
        .arg("update")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                home.join("bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("CARGO_HOME", &home)
        .env("TMPDIR", root.join("tmp"))
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("TILES_CONFIG_DIR")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("ZDOTDIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write as _;
        child.stdin.take().unwrap().write_all(b"y\n").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        said.contains(&format!("tiles at {} is version 9.9.9\n", cargos.display())),
        "{said}"
    );
    assert!(said.ends_with("Set up Tiles for Claude Code.\n"), "{said}");
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "setup --auto\n");
    assert!(!root.join("home/.local/bin/tiles").exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// `tiles update` into a reader that has gone, as `tiles update --check |
/// head -1` leaves it once `head` has its line: it stops printing without a
/// word and exits 1, as `tiles doctor` does, and never panics on the broken
/// pipe. A line said before cargo builds the update ends the update there,
/// so cargo never runs.
#[test]
fn tiles_update_into_a_reader_that_has_gone_ends_without_a_word() {
    let gone = || {
        let (reader, writer) = std::io::pipe().unwrap();
        // Gone before tiles writes a byte, on every run.
        drop(reader);
        writer
    };
    let root = machine("pipe");
    let out = Command::new(TILES)
        .args(["update", "--check"])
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
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .stdout(gone())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.is_empty(), "{said}");
    assert_eq!(out.status.code(), Some(1), "{said}");

    let home = root.join("home/.cargo");
    let cargos = home.join("bin/tiles");
    std::fs::create_dir_all(home.join("bin")).unwrap();
    std::fs::copy(TILES, &cargos).unwrap();
    script(
        &root.join("path/cargo"),
        &format!("touch '{}'", root.join("cargo-ran").display()),
    );
    let out = Command::new(&cargos)
        .arg("update")
        .env(
            "PATH",
            format!(
                "{}:{}:/usr/bin:/bin",
                root.join("path").display(),
                home.join("bin").display()
            ),
        )
        .env("HOME", root.join("home"))
        .env("CARGO_HOME", &home)
        .env("TMPDIR", root.join("tmp"))
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .stdin(Stdio::null())
        .stdout(gone())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.is_empty(), "{said}");
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(!root.join("cargo-ran").exists(), "cargo ran");
    let _ = std::fs::remove_dir_all(&root);
}
