//! `tiles update` where Homebrew has Tiles (ADR-178): the binary under test
//! runs from a Cellar under a temporary prefix through the prefix's
//! `bin/tiles` link, as `brew install tileshq/tap/tiles` leaves it, or
//! from `~/.local/bin`, where `scripts/install.sh` puts it, with
//! Homebrew's copy later on `PATH`. It runs the prefix's `brew upgrade
//! tileshq/tap/tiles` (a fake that logs its arguments) in place of a
//! download, moves the copy in `~/.local/bin` aside unless it is newer
//! than Homebrew's, and names the one a terminal runs; with Homebrew's
//! `tiles` already the latest release it runs no `brew`. Then the kept
//! `tiles setup --auto` sets this machine up, with nothing to read on its
//! input, though `tiles update`'s own input holds an answer (ADR-185). A
//! loopback server (`TILES_RELEASES_HOST`, read by no optimised build)
//! serves the public release page, whose latest release is v9.9.9 unless a
//! test names another; a signed-in fake `gh` first on `PATH` logs any call.
//! Never the real Homebrew or the network. Nothing here needs a release
//! build for this machine, so this runs on every platform.

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn script(path: &Path, body: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A fake `tiles` that prints `says` and, for `setup`, logs its arguments
/// to `setup.log` under `root`, with what it read: a terminal, or a line on
/// its input, read as a question would read it. Its `setup --auto` prints a
/// line of what it set up.
fn fake_tiles(root: &Path, says: &str) -> String {
    format!(
        "case \"$1\" in
  setup) echo \"$*\" >> '{log}'
    if [ -t 0 ]; then echo 'setup read a terminal' >> '{log}'
    elif read -r line; then echo \"setup read: $line\" >> '{log}'; fi
    [ \"$2\" != --auto ] || echo 'Set up Tiles for Claude Code.' ;;
  *) echo '{says}' ;;
esac",
        log = root.join("setup.log").display()
    )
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
/// names `prefix` as its repository, which has no tap, logs the rest to
/// `brew.log` and exits `brew_exit`, an empty home and temporary directory,
/// a folder `work` it runs in, and a signed-in `gh` in `path/` that logs to
/// `gh.log` and names v9.9.9 as the latest release, which `tiles update`
/// should never ask.
fn machine(name: &str, brewed_says: Option<&str>, brew_exit: u8) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "tiles-update-homebrew-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    let brewed = root.join("prefix/Cellar/tiles/9.9.8/bin/tiles");
    match brewed_says {
        None => place(&brewed),
        Some(v) => script(
            &brewed,
            &fake_tiles(&root, &format!("tiles {v} (intent schema 1)")),
        ),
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
            "{}echo \"$*\" >> '{}'\nexit {brew_exit}",
            repository(&root),
            root.join("brew.log").display()
        ),
    );
    for d in ["home", "tmp", "work"] {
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

/// The start of a fake `brew` that answers `--repository` with `root`'s
/// prefix.
fn repository(root: &Path) -> String {
    format!(
        "[ \"$1\" = --repository ] && {{ echo '{}'; exit 0; }}\n",
        root.join("prefix").display()
    )
}

/// A loopback server for the public release page, whose latest release is
/// `tag`: `<repo>/releases/latest` redirects to `<repo>/releases/tag/<tag>`.
fn release_page(tag: &str) -> tiles_net::loopback::Server {
    use tiles_net::loopback::{Answer, Server};
    let to = format!("/releases/tag/{tag}");
    Server::start(move |path| {
        if path.ends_with("/releases/latest") {
            Answer::redirect(&path.replace("/releases/latest", &to))
        } else if path.contains("/releases/tag/") {
            Answer::new("200 OK", b"a release page")
        } else {
            Answer::new("404 Not Found", b"Not Found")
        }
    })
}

/// The [`release_page`] whose latest release is v9.9.9.
fn releases() -> &'static str {
    static SERVER: std::sync::OnceLock<tiles_net::loopback::Server> = std::sync::OnceLock::new();
    &SERVER.get_or_init(|| release_page("v9.9.9")).base
}

/// The version the binary under test prints, such as `0.3.4`.
fn own_version() -> String {
    String::from_utf8_lossy(
        &Command::new(TILES)
            .arg("--version")
            .output()
            .unwrap()
            .stdout,
    )
    .split_whitespace()
    .nth(1)
    .unwrap()
    .to_string()
}

/// [`update_from`] with the release page [`releases`] serves.
fn update(root: &Path, tiles: &Path, bins: &[&str], args: &[&str]) -> std::process::Output {
    update_from(releases(), root, tiles, bins, args)
}

/// Runs `tiles update` and `args` as [`run`] does.
fn update_from(
    host: &str,
    root: &Path,
    tiles: &Path,
    bins: &[&str],
    args: &[&str],
) -> std::process::Output {
    run(host, root, tiles, bins, &[&["update"], args].concat(), &[])
}

/// Runs `tiles <args>` through `tiles` with `PATH` naming `path/`, then
/// each of `bins` under `root`, in `work`, the release page on `host`,
/// `vars` added, and `y` on its input, which nothing it runs may read. A
/// proxy nothing listens on keeps curl off the network elsewhere.
fn run(
    host: &str,
    root: &Path,
    tiles: &Path,
    bins: &[&str],
    args: &[&str],
    vars: &[(&str, &str)],
) -> std::process::Output {
    let mut path = vec![root.join("path")];
    path.extend(bins.iter().map(|b| root.join(b)));
    path.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
    let mut child = Command::new(tiles)
        .args(args)
        .current_dir(root.join("work"))
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("HOME", root.join("home"))
        .env("TMPDIR", root.join("tmp"))
        .env("NO_COLOR", "1")
        .env("https_proxy", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env("NO_PROXY", "127.0.0.1")
        .env("no_proxy", "127.0.0.1")
        .env("TILES_RELEASES_HOST", host)
        .env_remove("HOMEBREW_NO_AUTO_UPDATE")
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
        .envs(vars.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"y\n").unwrap();
    child.wait_with_output().unwrap()
}

/// The machine's `brew upgrade` installs `version` in the Cellar, a
/// [`fake_tiles`], and links it from `prefix/bin/tiles`.
fn upgrades_to(root: &Path, version: &str, tail: &str) {
    let fake = root.join(format!("fake-{version}"));
    script(&fake, &fake_tiles(root, &format!("tiles {version}{tail}")));
    script(
        &root.join("prefix/bin/brew"),
        &format!(
            "{r}echo \"$*\" >> '{log}'\nmkdir -p '{p}/Cellar/tiles/{version}/bin'\ncp '{f}' '{p}/Cellar/tiles/{version}/bin/tiles'\nrm -f '{p}/bin/tiles'\nln -s ../Cellar/tiles/{version}/bin/tiles '{p}/bin/tiles'",
            r = repository(root),
            log = root.join("brew.log").display(),
            p = root.join("prefix").display(),
            f = fake.display()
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
    assert_eq!(log(&root, "gh.log"), "", "gh was asked");
    let aside = root.join("home/.local/bin/tiles-0.3.1-old");
    assert_eq!(
        said,
        format!(
            "Homebrew keeps this machine's tiles, {b}; running brew upgrade tileshq/tap/tiles
tiles at {b} is version 9.9.9
moved the other tiles, {l}, version 0.3.1, aside to {a}
a terminal runs {b}, version 9.9.9
open a new terminal tab, or run hash -r, so the shell forgets the old one
Set up Tiles for Claude Code.
",
            b = brewed.display(),
            l = local.display(),
            a = aside.display()
        )
    );
    assert!(!local.exists() && aside.exists());
    assert_eq!(log(&root, "setup.log"), "setup --auto\n");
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
Set up Tiles for Claude Code.
",
            b = brewed.display(),
            l = local.display(),
            a = aside.display()
        )
    );
    assert!(!local.exists() && aside.exists());
    // Claude Code was set up with the copy moved aside, so the kept tiles
    // sets this machine up, asking nothing and reading nothing.
    assert_eq!(log(&root, "setup.log"), "setup --auto\n");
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
    assert_eq!(
        log(&root, "setup.log"),
        "",
        "setup ran with Homebrew's tiles behind"
    );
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
            "{r}echo \"$*\" >> '{log}'\nrm -f '{k}'\nprintf '#!/bin/sh\\necho \"tiles 0.3.2 (intent schema 1)\"\\n' > '{k}'\nchmod 755 '{k}'",
            r = repository(&root),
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
    assert_eq!(
        log(&root, "setup.log"),
        "",
        "setup ran with Homebrew's tiles behind"
    );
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

/// The binary under test at `off/tiles`, a folder off `PATH`, so that the
/// `tiles` on `PATH` is Homebrew's alone.
fn off_path(root: &Path) -> PathBuf {
    let off = root.join("off/tiles");
    place(&off);
    off
}

/// The machine's `brew upgrade` sleeps 3 s, logs Homebrew's auto-update
/// setting with its arguments, and installs 9.9.9.
fn slow_upgrade(root: &Path) {
    script(
        &root.join("prefix/bin/brew"),
        &format!(
            "{r}echo \"HOMEBREW_NO_AUTO_UPDATE=${{HOMEBREW_NO_AUTO_UPDATE:-}} $*\" >> '{log}'\nsleep 3\nmkdir -p '{p}/Cellar/tiles/9.9.9/bin'\nprintf '#!/bin/sh\\necho \"tiles 9.9.9 (chart schema 1)\"\\n' > '{p}/Cellar/tiles/9.9.9/bin/tiles'\nchmod 755 '{p}/Cellar/tiles/9.9.9/bin/tiles'\nrm -f '{p}/bin/tiles'\nln -s ../Cellar/tiles/9.9.9/bin/tiles '{p}/bin/tiles'",
            r = repository(root),
            log = root.join("brew.log").display(),
            p = root.join("prefix").display()
        ),
    );
}

#[test]
fn with_homebrews_tiles_already_the_latest_release_no_brew_runs_and_one_line_says_so() {
    // Homebrew's tiles, which runs the update, is the latest release the
    // public page names: tiles update says so at once and runs no brew,
    // whose upgrade would take 3 s, and asks no gh.
    let root = machine("current", None, 0);
    slow_upgrade(&root);
    let brewed = root.join("prefix/bin/tiles");
    let v = own_version();
    let page = release_page(&format!("v{v}"));
    let started = Instant::now();
    let out = update_from(&page.base, &root, &brewed, &["prefix/bin"], &[]);
    let took = started.elapsed();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "", "brew ran");
    assert_eq!(
        said,
        format!(
            "tiles at {} is already {v}, the latest release; nothing to do\n",
            brewed.display()
        )
    );
    assert!(took < Duration::from_secs(3), "took {took:?}");
    assert_eq!(log(&root, "gh.log"), "", "gh was asked");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn with_the_release_page_unread_brew_upgrades_and_gh_is_never_asked() {
    // Homebrew's tiles is v9.9.9, but nothing answers at the release page:
    // tiles update does not ask the signed-in gh, which would name v9.9.9,
    // and runs brew upgrade as install.sh does.
    let root = machine("unread", Some("9.9.9 (chart schema 1)"), 0);
    let off = off_path(&root);
    let out = update_from("http://127.0.0.1:9", &root, &off, &["prefix/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "gh.log"), "", "gh was asked");
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    let _ = std::fs::remove_dir_all(&root);
}

/// `git` with a fixed identity and first branch, in `dir`.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=Tiles",
            "-c",
            "user.email=tiles@example.invalid",
            "-c",
            "init.defaultBranch=main",
            "-C",
        ])
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A clone at `tap` of a new repository at `origin` with one commit, then a
/// second commit in `origin`.
fn tap_pair(origin: &Path, tap: &Path) {
    std::fs::create_dir_all(origin).unwrap();
    git(origin, &["init", "-q"]);
    git(origin, &["commit", "-q", "--allow-empty", "-m", "first"]);
    std::fs::create_dir_all(tap.parent().unwrap()).unwrap();
    let to = tap.display().to_string();
    git(origin, &["clone", "-q", ".", &to]);
    git(origin, &["commit", "-q", "--allow-empty", "-m", "second"]);
}

#[test]
fn an_older_homebrew_tiles_upgrades_with_only_tiles_tap_brought_up_to_date() {
    // Homebrew's tiles is 9.9.8, behind v9.9.9: git fast-forwards Tiles' tap
    // alone, and brew upgrades with its own auto-update off. Another tap
    // with a new commit upstream is not fetched.
    let root = machine("tap-only", Some("9.9.8 (chart schema 1)"), 0);
    slow_upgrade(&root);
    let taps = root.join("prefix/Library/Taps");
    let tap = taps.join("tileshq/homebrew-tap");
    let other = taps.join("acme/homebrew-other");
    tap_pair(&root.join("tap-origin"), &tap);
    tap_pair(&root.join("other-origin"), &other);
    let other_was = git(&other, &["rev-parse", "HEAD"]);
    let off = off_path(&root);
    let out = update(&root, &off, &["prefix/bin"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        log(&root, "brew.log"),
        "HOMEBREW_NO_AUTO_UPDATE=1 upgrade tileshq/tap/tiles\n"
    );
    assert_eq!(
        git(&tap, &["rev-parse", "HEAD"]),
        git(&root.join("tap-origin"), &["rev-parse", "HEAD"]),
        "Tiles' tap was not brought up to date"
    );
    assert_eq!(git(&other, &["rev-parse", "HEAD"]), other_was);
    let upstream = git(&root.join("other-origin"), &["rev-parse", "HEAD"]);
    let fetched = Command::new("git")
        .arg("-C")
        .arg(&other)
        .args(["cat-file", "-e", &upstream])
        .status()
        .unwrap();
    assert!(!fetched.success(), "another tap was fetched");
    assert!(
        said.contains(&format!(
            "tiles at {} is version 9.9.9\n",
            root.join("prefix/bin/tiles").display()
        )),
        "{said}"
    );

    // A tap with a commit of the user's own is never rewritten: it stays,
    // and brew upgrades as it always does, auto-update included.
    std::fs::remove_file(root.join("brew.log")).unwrap();
    script(
        &root.join("prefix/Cellar/tiles/9.9.8/bin/tiles"),
        "echo 'tiles 9.9.8 (chart schema 1)'",
    );
    std::fs::remove_file(root.join("prefix/bin/tiles")).unwrap();
    std::os::unix::fs::symlink(
        "../Cellar/tiles/9.9.8/bin/tiles",
        root.join("prefix/bin/tiles"),
    )
    .unwrap();
    git(&tap, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(
        &root.join("tap-origin"),
        &["commit", "-q", "--allow-empty", "-m", "third"],
    );
    let mine = git(&tap, &["rev-parse", "HEAD"]);
    let out = update(&root, &off, &["prefix/bin"], &[]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        log(&root, "brew.log"),
        "HOMEBREW_NO_AUTO_UPDATE= upgrade tileshq/tap/tiles\n"
    );
    assert_eq!(git(&tap, &["rev-parse", "HEAD"]), mine);
    let _ = std::fs::remove_dir_all(&root);
}

/// A stub Claude Code, or with `harness` `"codex"` Codex, in `path/`, that
/// logs every call to `harness.log` and writes what its real `mcp add`
/// writes: Claude Code its `~/.claude.json`, Codex its
/// `~/.codex/config.toml`.
fn stub(root: &Path, harness: &str) {
    let log = format!(
        "echo \"$(basename \"$0\") $*\" >> '{}'",
        root.join("harness.log").display()
    );
    let body = if harness == "claude" {
        format!(
            "{log}
case \"$1 $2\" in
  \"--version \") echo '2.1.304 (Claude Code)' ;;
  \"mcp get\") cat '{root}/claude-has-tiles' 2>/dev/null || {{ echo 'No MCP server named \"tiles\".'; exit 1; }} ;;
  \"mcp add\")
    env=
    while [ \"$1\" != -- ]; do [ \"$1\" = -e ] && env=\"$2\"; shift; done
    printf 'tiles:\\n  Scope: User config (available in all your projects)\\n  Type: stdio\\n  Command: %s\\n  Args: mcp\\n  Environment:\\n    %s\\n' \"$2\" \"$env\" > '{root}/claude-has-tiles'
    printf '{{\"mcpServers\":{{\"tiles\":{{\"type\":\"stdio\",\"command\":\"%s\",\"args\":[\"mcp\"],\"env\":{{\"%s\":\"%s\"}}}}}}}}\\n' \"$2\" \"${{env%%=*}}\" \"${{env#*=}}\" > \"$HOME/.claude.json\" ;;
esac",
            root = root.display()
        )
    } else {
        format!(
            "{log}
case \"$1 $2\" in
  \"--version \") echo 'codex-cli 0.163.0' ;;
  \"mcp add\")
    while [ \"$1\" != -- ]; do shift; done
    mkdir -p \"$HOME/.codex\"
    printf '[mcp_servers.tiles]\\ncommand = \"%s\"\\nargs = [\"mcp\"]\\n\\n[mcp_servers.tiles.env]\\nTILES_DRAW = \"text\"\\n' \"$2\" > \"$HOME/.codex/config.toml\" ;;
esac"
        )
    };
    script(&root.join("path").join(harness), &body);
}

/// Each shell startup file in `home`, with what it holds.
fn startup(home: &Path) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> = std::fs::read_dir(home)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let f = p.file_name().unwrap().to_string_lossy();
            [".bash", ".zsh", ".zlog", ".zprofile", ".profile"]
                .iter()
                .any(|s| f.starts_with(s))
        })
        .map(|p| {
            (
                p.display().to_string(),
                std::fs::read_to_string(&p).unwrap(),
            )
        })
        .collect();
    all.sort();
    all
}

/// ADR-185: Homebrew's `tiles` is the latest release. Its `tiles setup
/// --auto` set Claude Code up, and zsh and bash, and the user then took
/// Tiles' lines out of `.zshrc`. `tiles update`, with nothing to install
/// and nothing new, prints what it printed before and runs no setup: no
/// coding tool is asked anything. With Codex installed since, it sets
/// Codex alone up, in one line, reading nothing, and Tiles' own shell
/// script now starts Codex too; `.zshrc` stays without Tiles' lines and
/// `.bashrc` as it was.
#[test]
fn an_update_with_nothing_to_install_sets_up_only_a_coding_tool_found_since() {
    let root = machine("found-since", None, 0);
    let brewed = root.join("prefix/bin/tiles");
    stub(&root, "claude");
    let home = root.join("home");
    let zshrc = home.join(".zshrc");
    let bashrc = home.join(".bashrc");
    let zsh_text = "# the user's .zshrc\nexport EDITOR=vi\n";
    std::fs::write(&zshrc, zsh_text).unwrap();
    std::fs::write(&bashrc, "# the user's .bashrc\n").unwrap();
    let vars = [("SHELL", "/bin/zsh")];
    let bins = ["prefix/bin"];
    let page = release_page(&format!("v{}", own_version()));
    let host = page.base.as_str();
    let set = run(host, &root, &brewed, &bins, &["setup", "--auto"], &vars);
    assert_eq!(
        String::from_utf8_lossy(&set.stdout),
        "Set up Tiles for Claude Code, and in zsh and bash; open a new terminal tab to use it.\n"
    );
    std::fs::write(&zshrc, zsh_text).unwrap();
    assert!(
        std::fs::read_to_string(&bashrc)
            .unwrap()
            .contains("# Added by tiles setup")
    );
    let shell_sh = home.join(".config/tiles/shell.sh");
    assert!(
        !std::fs::read_to_string(&shell_sh)
            .unwrap()
            .contains("function codex ")
    );
    let before = startup(&home);
    assert!(
        before
            .iter()
            .any(|(f, t)| f.ends_with("/.zshrc") && t == zsh_text)
    );
    let unchanged = || assert_eq!(startup(&home), before);
    let latest = format!(
        "tiles at {} is already {}, the latest release",
        brewed.display(),
        own_version()
    );
    let quiet = |root: &Path| {
        let _ = std::fs::remove_file(root.join("harness.log"));
        let out = run(host, root, &brewed, &bins, &["update"], &vars);
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}");
        assert_eq!(said, format!("{latest}; nothing to do\n"));
        assert_eq!(log(root, "brew.log"), "", "brew ran");
        assert_eq!(log(root, "harness.log"), "", "a coding tool was asked");
        unchanged();
    };
    quiet(&root);

    stub(&root, "codex");
    let out = run(host, &root, &brewed, &bins, &["update"], &vars);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        said,
        format!("{latest}; no brew upgrade needed\nSet up Tiles for Codex.\n")
    );
    assert_eq!(log(&root, "brew.log"), "", "brew ran");
    let calls = log(&root, "harness.log");
    assert_eq!(
        calls
            .matches("codex mcp add tiles --env TILES_DRAW=text -- ")
            .count(),
        1,
        "{calls}"
    );
    assert!(!calls.contains("claude mcp add"), "{calls}");
    assert!(
        std::fs::read_to_string(&shell_sh)
            .unwrap()
            .contains("function codex ")
    );
    unchanged();
    quiet(&root);
    let _ = std::fs::remove_dir_all(&root);
}

/// ADR-185: Claude Code's `tiles` server is in its local config for the
/// folder `tiles update` runs in, or in that folder's `.mcp.json`, and none
/// is in its user config. `claude mcp get tiles` there reports it, so
/// `tiles setup` leaves it; `tiles update` with nothing to install asks
/// Claude Code nothing and prints only what it prints with nothing to do.
#[test]
fn an_update_with_nothing_to_install_leaves_a_claude_code_set_up_for_the_folder() {
    for scope in ["local", "project"] {
        let root = machine(&format!("claude-{scope}"), None, 0);
        let brewed = root.join("prefix/bin/tiles");
        stub(&root, "claude");
        let work = std::fs::canonicalize(root.join("work")).unwrap();
        let server = "{\"type\":\"stdio\",\"command\":\"/somewhere/tiles\",\"args\":[\"mcp\"]}";
        let config = if scope == "local" {
            std::fs::write(
                root.join("home/.claude.json"),
                format!(
                    "{{\"projects\":{{\"{}\":{{\"mcpServers\":{{\"tiles\":{server}}}}}}}}}",
                    work.display()
                ),
            )
            .unwrap();
            "Local config (private to you in this project)"
        } else {
            std::fs::write(root.join("home/.claude.json"), "{}").unwrap();
            std::fs::write(
                work.join(".mcp.json"),
                format!("{{\"mcpServers\":{{\"tiles\":{server}}}}}"),
            )
            .unwrap();
            "Project config (shared via .mcp.json)"
        };
        std::fs::write(
            root.join("claude-has-tiles"),
            format!(
                "tiles:\n  Scope: {config}\n  Type: stdio\n  Command: /somewhere/tiles\n  Args: mcp\n"
            ),
        )
        .unwrap();
        let page = release_page(&format!("v{}", own_version()));
        let out = update_from(&page.base, &root, &brewed, &["prefix/bin"], &[]);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "{scope}: {said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            said,
            format!(
                "tiles at {} is already {}, the latest release; nothing to do\n",
                brewed.display(),
                own_version()
            ),
            "{scope}"
        );
        assert_eq!(
            log(&root, "harness.log"),
            "",
            "{scope}: Claude Code was asked"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// ADR-192: Homebrew's `tiles` set Claude Code and zsh up, then `tiles
/// shell off` took Tiles' lines out of `.zshrc`. A full `tiles update`,
/// which moves install.sh's older copy aside and so runs the kept `tiles
/// setup --auto`, sets nothing in the shell up again and says it stays off;
/// after `tiles shell on`, the same update keeps the shell wired.
#[test]
fn a_full_update_after_shell_off_leaves_the_shell_off_until_shell_on() {
    let root = machine("shell-off", None, 0);
    let brewed = root.join("prefix/bin/tiles");
    stub(&root, "claude");
    let home = root.join("home");
    let zsh_text = "# the user's .zshrc\nexport EDITOR=vi\n";
    std::fs::write(home.join(".zshrc"), zsh_text).unwrap();
    let shell_sh = home.join(".config/tiles/shell.sh");
    let vars = [("SHELL", "/bin/zsh")];
    let bins = ["prefix/bin", "home/.local/bin"];
    let tiles = |args: &[&str]| {
        let out = run(releases(), &root, &brewed, &bins, args, &vars);
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success(),
            "{args:?}: {said}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        said
    };
    // install.sh's older copy in ~/.local/bin, later on PATH, which each
    // update moves aside, so it runs the kept tiles setup --auto.
    let full = || {
        let _ = std::fs::remove_file(home.join(".local/bin/tiles-0.3.1-old"));
        script(
            &home.join(".local/bin/tiles"),
            "echo 'tiles 0.3.1 (intent schema 1)'",
        );
        let said = tiles(&["update"]);
        assert!(
            said.contains("moved the other tiles, ") && said.contains("aside"),
            "{said}"
        );
        said
    };
    assert_eq!(
        tiles(&["setup", "--auto"]),
        "Set up Tiles for Claude Code, and in zsh; open a new terminal tab to use it.\n"
    );
    let wired = startup(&home);
    let bare = vec![(
        home.join(".zshrc").display().to_string(),
        zsh_text.to_string(),
    )];
    assert_ne!(wired, bare);
    tiles(&["shell", "off"]);
    let off = startup(&home);
    assert_eq!(off, bare);
    assert!(!shell_sh.exists());

    let said = full();
    assert!(
        said.ends_with(
            "Nothing to set up: Tiles is already set up for Claude Code. The shell stays off, as tiles shell off left it; tiles shell on wires it.\n"
        ),
        "{said}"
    );
    assert_eq!(startup(&home), off, "the update put Tiles' lines back");
    assert!(!shell_sh.exists());

    tiles(&["shell", "on"]);
    assert_eq!(startup(&home), wired);
    let said = full();
    assert!(
        said.ends_with("Nothing to set up: Tiles is already set up for Claude Code, and in zsh.\n"),
        "{said}"
    );
    assert_eq!(startup(&home), wired);
    assert!(shell_sh.exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// What `tiles update` says to `--channel nightly` where Homebrew keeps
/// `brewed`: Homebrew installs releases only.
fn no_nightly(brewed: &Path) -> String {
    format!(
        "tiles: Homebrew keeps this machine's tiles, {}, and installs releases only, so tiles update cannot follow nightly builds with it. To follow them, run brew uninstall tileshq/tap/tiles, then curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh -s nightly; to stay on releases, run tiles update --channel stable\n",
        brewed.display()
    )
}

#[test]
fn the_nightly_track_is_refused_where_homebrew_keeps_tiles_and_stable_leaves_it() {
    let root = machine("nightly-brewed", None, 0);
    let brewed = root.join("prefix/bin/tiles");
    let state = root.join("state");
    let track = state.join("update-track");
    let vars = [("TILES_STATE_DIR", state.to_str().unwrap())];
    let channel = |tiles: &Path, bins: &[&str], to: &str| {
        run(
            releases(),
            &root,
            tiles,
            bins,
            &["update", "--channel", to],
            &vars,
        )
    };
    let out = channel(&brewed, &["prefix/bin"], "nightly");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stderr), no_nightly(&brewed));
    assert!(!track.exists(), "a refusal writes no track");

    assert_eq!(log(&root, "brew.log"), "", "brew ran");
    assert_eq!(log(&root, "gh.log"), "", "gh was asked");

    // A track left from a nightly install: --channel stable upgrades
    // Homebrew's and removes it.
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(&track, "nightly\n").unwrap();
    upgrades_to(&root, "9.9.9", "");
    let out = channel(&brewed, &["prefix/bin"], "stable");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(log(&root, "brew.log"), "upgrade tileshq/tap/tiles\n");
    assert_eq!(
        said.lines().last(),
        Some("tiles update follows releases again"),
        "{said}"
    );
    assert!(!track.exists());
    let _ = std::fs::remove_dir_all(&root);

    // install.sh's copy first on PATH, Homebrew's after: the same refusal,
    // for Homebrew's, which tiles update would otherwise upgrade.
    let root = machine("nightly-local-first", Some("9.9.8"), 0);
    let brewed = root.join("prefix/bin/tiles");
    let local = root.join("home/.local/bin/tiles");
    place(&local);
    let state = root.join("state");
    let out = run(
        releases(),
        &root,
        &local,
        &["home/.local/bin", "prefix/bin"],
        &["update", "--channel", "nightly"],
        &[("TILES_STATE_DIR", state.to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&out.stderr), no_nightly(&brewed));
    assert!(!state.join("update-track").exists());
    assert_eq!(log(&root, "brew.log"), "", "brew ran");
    assert_eq!(log(&root, "gh.log"), "", "gh was asked");
    assert!(local.exists());
    let _ = std::fs::remove_dir_all(&root);
}
