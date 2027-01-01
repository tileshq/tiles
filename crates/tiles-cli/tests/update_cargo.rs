//! `tiles update` from a `tiles` cargo installed (ADR-178): the binary under
//! test runs from `$CARGO_HOME/bin/tiles` and runs the `cargo install` that
//! builds the latest release over it, with a fake `cargo` first on `PATH`
//! that logs what it is given and, as `cargo install` does, writes a `tiles`
//! reporting the `TILES_VERSION` it was built with. Cargo builds the release
//! itself, so this holds where Tiles ships no release build, such as Linux,
//! and runs on every platform. A loopback server (`TILES_RELEASES_HOST`,
//! read by no optimised build) serves the public release page, whose latest
//! release is v9.9.9. Never the real cargo or the network, so only in a
//! build with debug assertions: an optimised `tiles` would read github.com.

#![cfg(debug_assertions)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::{Command, Stdio};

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

/// A loopback server for the public release page, whose latest release is
/// v9.9.9: `<repo>/releases/latest` redirects to `<repo>/releases/tag/v9.9.9`.
fn releases() -> tiles_net::loopback::Server {
    use tiles_net::loopback::{Answer, Server};
    Server::start(|path| {
        if path.ends_with("/releases/latest") {
            Answer::redirect(&path.replace("/releases/latest", "/releases/tag/v9.9.9"))
        } else if path.contains("/releases/tag/") {
            Answer::new("200 OK", b"a release page")
        } else {
            Answer::new("404 Not Found", b"Not Found")
        }
    })
}

#[test]
fn tiles_update_from_cargos_tiles_runs_cargo_where_or_not_tiles_ships_a_release() {
    let dir = std::env::temp_dir().join(format!("tiles-update-cargo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Every path real, so the lines name them as the binary does.
    let root = std::fs::canonicalize(&dir).unwrap();
    for d in ["home", "tmp", "work"] {
        std::fs::create_dir_all(root.join(d)).unwrap();
    }
    let cargo_home = root.join("cargo");
    let cargos = cargo_home.join("bin/tiles");
    place(&cargos);
    let log = root.join("cargo.log");
    script(
        &root.join("path/cargo"),
        &format!(
            "echo \"TILES_VERSION=$TILES_VERSION $*\" >> '{log}'\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = --root ]; then into=\"$2\"; fi\n  shift\ndone\nprintf '#!/bin/sh\\ncase \"$1\" in setup) ;; *) echo \"tiles %s (intent schema 1)\" ;; esac\\n' \"$TILES_VERSION\" > \"$into/bin/tiles.new\"\nchmod 755 \"$into/bin/tiles.new\"\nmv \"$into/bin/tiles.new\" \"$into/bin/tiles\"",
            log = log.display()
        ),
    );
    let server = releases();
    let path = std::env::join_paths([root.join("path"), "/usr/bin".into(), "/bin".into()]).unwrap();
    let out = Command::new(&cargos)
        .arg("update")
        .current_dir(root.join("work"))
        .env("PATH", path)
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("CARGO_HOME", &cargo_home)
        .env("NO_COLOR", "1")
        .env("TILES_UPDATE_CHECK", "off")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .env("TILES_RELEASES_HOST", &server.base)
        .env_remove("TILES_BIN_DIR")
        .env_remove("TILES_ARCHIVE")
        .env_remove("TILES_SUMS")
        .env_remove("TILES_RELEASES_REPO")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("TILES_CONFIG_DIR")
        .env_remove("ZDOTDIR")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {said}\nstderr: {err}");
    let install = format!(
        "TILES_VERSION=9.9.9 cargo install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli",
        cargo_home.display()
    );
    let want = [
        format!(
            "cargo installed this tiles, {}; running {install}",
            cargos.display()
        ),
        format!("tiles at {} is version 9.9.9", cargos.display()),
    ];
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(
        lines[..2],
        [want[0].as_str(), want[1].as_str()],
        "stderr: {err}"
    );
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!(
            "TILES_VERSION=9.9.9 install --locked --force --git https://github.com/tileshq/tiles --tag v9.9.9 --root {} tiles-cli\n",
            cargo_home.display()
        )
    );
    assert!(
        !root.join("home/.local/bin/tiles").exists(),
        "a second copy was written"
    );
    let _ = std::fs::remove_dir_all(&root);
}
