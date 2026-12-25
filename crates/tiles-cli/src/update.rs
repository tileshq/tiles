//! `tiles update [--check] [--allow-older] [--channel stable|nightly]
//! [vX.Y.Z]` and the launch notice (ADR-032).
//!
//! `tiles update` fetches a release from the releases location: from an
//! archive downloaded by hand and named by `TILES_ARCHIVE` and `TILES_SUMS`,
//! with `SHA256SUMS.sig` beside `SHA256SUMS`; else with `gh release
//! download` when `gh` is on `PATH` and signed in; else from the public
//! release pages over HTTPS with macOS's own `/usr/bin/curl`, at the URLs
//! `scripts/install.sh` downloads from, with no account (ADR-178). It checks
//! `SHA256SUMS.sig`
//! against the release key `scripts/install.sh` pins, with macOS's own
//! `/usr/bin/ssh-keygen`, before it reads `SHA256SUMS`, and then the archive
//! against `SHA256SUMS` (ADR-129). Only then does it remove macOS's
//! quarantine flag from a by-hand download and from the unpacked binary,
//! write the binary beside the installed one, run its `--version`, and
//! rename it over. A shell script `tiles setup` wrote that runs another
//! `tiles`, or that an older Tiles wrote, is written again for the new one,
//! for the same harnesses ([`crate::shell::follow`]). A `tiles` Homebrew
//! keeps, running or elsewhere on `PATH`, is upgraded by running
//! `brew upgrade tileshq/tap/tiles` instead, and another copy on `PATH` in a
//! place Tiles' own install writes is moved aside, so one `tiles` is left
//! ([`one`], ADR-178). Then the kept `tiles setup --auto` sets every coding
//! tool and shell on this machine up with it, asking nothing (ADR-185).
//! Nothing updates without the command.
//!
//! The track: `tiles update` follows releases, the stable track, unless it
//! follows nightly builds, tagged `vX.Y.Z-nightly.<YYYYMMDD>.<run>`. A
//! `tiles` installed in place is on the nightly track when it is a nightly
//! build or `update-track`, beside the check's state, holds the word
//! `nightly`; `--channel nightly` writes that file once the update is done
//! and `--channel stable` removes it, installing the latest release even
//! when it is older. The nightly track reads the newest build, release or
//! nightly, from one anonymous list of the location's newest releases; the
//! stable track never reads it and refuses a nightly build. A nightly
//! build's `SHA256SUMS.sig` counts only by the nightly key `scripts/install.sh`
//! pins, under its own namespace, and a release's only by the release key,
//! so neither key stands in for the other. Homebrew, cargo and the package
//! install releases only, so a `tiles` one of them keeps refuses the nightly
//! track and names how to switch.
//!
//! The notice: at most once a day, `tiles run` and `tiles doctor` send one
//! anonymous `GET` of the releases location's latest-release metadata, or
//! on the nightly track its list of newest releases, to `api.github.com`
//! over [`tiles_net::Client`], and print one line when a newer build on the
//! track exists. `TILES_UPDATE_CHECK=off` turns it off. This file is the
//! only shipped code that names a GitHub host
//! (`scripts/check-network-owners.py`).

mod one;

pub(crate) use one::brewed;

use std::fs;
use std::io::{Read as _, Write as _};
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tiles_term::sanitize;

mod release;

pub use self::release::{Version, latest_from_list, latest_from_metadata};
use self::release::{archive_name, archive_version, expected_sum};

/// Where releases live until the open-core launch moves them; a public
/// launch changes this constant and the test that names it.
pub const RELEASES_REPO: &str = "tileshq/tiles";
/// Names another releases location, as `<owner>/<repo>`.
pub const ENV_REPO: &str = "TILES_RELEASES_REPO";
/// `off`, `0`, `false` or `no`, in any case, turns the daily check off.
pub const ENV_CHECK: &str = "TILES_UPDATE_CHECK";
/// Moves the state directory that holds the check's timestamp.
pub const ENV_STATE_DIR: &str = "TILES_STATE_DIR";
/// Usage of `tiles update`.
pub const USAGE: &str = "tiles update [--check] [--allow-older] [--channel stable|nightly] [<tag>]";
/// The longest the daily check may take.
pub const CHECK_DEADLINE: Duration = Duration::from_secs(2);
/// The longest a `tiles` just installed, by the update in place, cargo or
/// Homebrew, may take to answer `--version`: a release's first launch on a
/// slow Mac took more than 5 s.
pub const NEW_PATIENCE: Duration = Duration::from_secs(30);
/// Seconds between two checks.
pub const CHECK_EVERY: u64 = 24 * 60 * 60;

/// Most bytes read of the latest-release metadata.
const MAX_METADATA_BYTES: u64 = 1024 * 1024;
/// Most bytes read of the list of newest releases, notes and asset lists
/// included.
const MAX_LIST_BYTES: u64 = 8 * 1024 * 1024;
/// How many of the newest releases the nightly track reads.
const LISTED: u32 = 30;
/// Most bytes read of the state file.
const MAX_STATE_BYTES: u64 = 4 * 1024;
/// Most bytes read of `SHA256SUMS`.
const MAX_SUMS_BYTES: u64 = 64 * 1024;
/// Most bytes read of `SHA256SUMS.sig`.
const MAX_SIG_BYTES: u64 = 16 * 1024;
/// Most bytes read of a release archive or its binary.
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
/// The extended attribute a browser download carries on macOS.
const QUARANTINE: &str = "com.apple.quarantine";
/// The state file, in the state directory.
const STATE_FILE: &str = "update-check.json";
/// The track file, beside the state file: `nightly` keeps `tiles update` on
/// nightly builds.
const TRACK_FILE: &str = "update-track";
/// Most bytes read of the track file.
const MAX_TRACK_BYTES: u64 = 64;
/// How many names a temporary file or directory tries.
const NAMES: u32 = 8;
/// The signature of `SHA256SUMS`, as a release names it and as a browser
/// saves it beside `SHA256SUMS`.
const SIG: &str = "SHA256SUMS.sig";
/// The signer and signature namespace the release job signs `SHA256SUMS`
/// with (ADR-056).
const SIGNER: &str = "tiles-release";
/// The signer and namespace a nightly build's `SHA256SUMS` is signed with,
/// by the nightly key alone.
const NIGHTLY_SIGNER: &str = "tiles-nightly";
/// The `ssh-keygen` every Mac ships, by its path, so that no `ssh-keygen`
/// earlier on `PATH` can stand in for it.
pub const SSH_KEYGEN: &str = "/usr/bin/ssh-keygen";
/// The `curl` every Mac ships, by its path, so that no `curl` earlier on
/// `PATH` can stand in for it.
pub const CURL: &str = "/usr/bin/curl";
/// Where the releases location's pages and files are served, as
/// `scripts/install.sh` downloads them.
pub const RELEASES_HOST: &str = "https://github.com";
/// The longest `curl` may take to connect, as [`tiles_net::CONNECT_TIMEOUT`].
const CONNECT_SECS: &str = "10";

/// A download slower than [`SLOW_BYTES`] a second for [`SLOW_SECS`] stops,
/// so a stalled transfer never holds `tiles update` for good.
const SLOW_BYTES: &str = "1024";
const SLOW_SECS: &str = "30";
/// `scripts/install.sh`, whose `signing_key` line is the one place the
/// release key's public half is pinned (ADR-056, ADR-124): the release job,
/// the Homebrew step and `tiles update` all read it there.
const INSTALL_SH: &str = include_str!("../../../scripts/install.sh");

/// Temporary names made by this process, numbered.
static MADE: AtomicU32 = AtomicU32::new(0);

/// The releases location: [`RELEASES_REPO`], or [`ENV_REPO`] when set.
///
/// # Errors
///
/// When [`ENV_REPO`] is not `<owner>/<repo>` in letters, digits, `-`, `_`
/// and `.`.
pub fn repo(env: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let Some(value) = env(ENV_REPO).filter(|v| !v.is_empty()) else {
        return Ok(RELEASES_REPO.to_string());
    };
    let part = |p: &str| {
        !p.is_empty()
            && p.len() <= 100
            && p != "."
            && p != ".."
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if value
        .split_once('/')
        .is_some_and(|(owner, name)| part(owner) && part(name))
    {
        Ok(value)
    } else {
        Err(format!(
            "{ENV_REPO}=\"{}\" is not <owner>/<repo>",
            sanitize::line(&value, 80)
        ))
    }
}

/// The public half of the release key, as `scripts/install.sh` pins it;
/// empty, so that no signature checks out, if it pins none.
#[must_use]
pub fn release_key() -> &'static str {
    pinned("signing_key")
}

/// The public half of the nightly key, as `scripts/install.sh` pins it on
/// its `nightly_signing_key` line; empty, so that no nightly build
/// installs, until it pins one.
#[must_use]
pub fn nightly_key() -> &'static str {
    pinned("nightly_signing_key")
}

/// The value of `scripts/install.sh`'s line `<name>='<value>'`.
fn pinned(name: &str) -> &'static str {
    INSTALL_SH
        .lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix("='")?.strip_suffix('\''))
        .unwrap_or_default()
}

/// What `tiles update` follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Track {
    /// Releases, `vX.Y.Z`, the latest by `releases/latest`.
    #[default]
    Stable,
    /// Nightly builds, and a release newer than every one of them, by the
    /// list of the newest releases.
    Nightly,
}

impl Track {
    /// The track's name, as `--channel` takes it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }
}

/// The release build for this Mac.
///
/// # Errors
///
/// On a platform Tiles ships no release for.
pub fn target() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        (os, arch) => Err(format!(
            "no release build for {os} {arch}; Tiles ships for macOS on Apple Silicon and Intel"
        )),
    }
}

fn sha256(bytes: &[u8]) -> [u8; 32] {
    let digest = ring::digest::digest(&ring::digest::SHA256, bytes);
    let mut out = [0; 32];
    out.copy_from_slice(digest.as_ref());
    out
}

/// Removes macOS's quarantine flag from `path`, not following a symlink;
/// a file without one is left as it is. Elsewhere there is no flag.
///
/// # Errors
///
/// When the flag is there and cannot be removed.
pub fn strip_quarantine(path: &Path) -> Result<(), String> {
    remove_quarantine(path).map_err(|e| {
        format!(
            "cannot remove the {QUARANTINE} flag from {}: {e}",
            sanitize::line(&path.display().to_string(), 200)
        )
    })
}

#[cfg(target_os = "macos")]
fn remove_quarantine(path: &Path) -> Result<(), rustix::io::Errno> {
    match rustix::fs::lremovexattr(path, QUARANTINE) {
        Ok(()) | Err(rustix::io::Errno::NOATTR) => Ok(()),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_os = "macos"))]
#[allow(clippy::unnecessary_wraps)] // macOS's can fail.
fn remove_quarantine(_: &Path) -> Result<(), rustix::io::Errno> {
    Ok(())
}

/// A parsed `tiles update`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Args {
    /// `--check`: report and change nothing.
    pub check: bool,
    /// `--allow-older`: install a release older than this one.
    pub allow_older: bool,
    /// The release to install; the latest when `None`.
    pub tag: Option<Version>,
    /// `--channel`: the track to follow from now on; the one followed so
    /// far when `None`.
    pub channel: Option<Track>,
}

/// Parses the arguments after `update`.
///
/// # Errors
///
/// An unknown option, a tag that is not `vX.Y.Z` or a nightly build's,
/// `--channel` without `stable` or `nightly`, or `--check` with a tag.
pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut out = Args::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" => out.check = true,
            "--allow-older" => out.allow_older = true,
            "--channel" => {
                out.channel = Some(match it.next().map(String::as_str) {
                    Some("stable") => Track::Stable,
                    Some("nightly") => Track::Nightly,
                    Some(other) => {
                        return Err(format!(
                            "--channel takes stable or nightly, not \"{}\"",
                            sanitize::line(other, 40)
                        ));
                    }
                    None => return Err("--channel takes stable or nightly".into()),
                });
            }
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(crate::help::unexpected("update", flag));
            }
            _ if out.tag.is_some() => return Err("update takes one release tag".into()),
            tag => {
                let version = Version::parse_release(tag).filter(|_| tag.starts_with('v'));
                let Some(version) = version else {
                    return Err(format!(
                        "\"{}\" is not a release tag; use one such as v0.3.0",
                        sanitize::line(tag, 40)
                    ));
                };
                out.tag = Some(version);
            }
        }
    }
    if out.check && out.tag.is_some() {
        return Err("--check reports the latest release, so it takes no tag".into());
    }
    Ok(out)
}

/// What `tiles update` works with.
pub struct Context<'a> {
    /// One environment variable.
    pub env: &'a dyn Fn(&str) -> Option<String>,
    /// `gh` on `PATH`.
    pub gh: Option<PathBuf>,
    /// `cargo` on `PATH`, which updates a `tiles` cargo installed.
    pub cargo: Option<PathBuf>,
    /// This binary's version.
    pub current: &'a str,
    /// The release build for this Mac.
    pub target: &'a str,
    /// The `tiles` to replace: `$TILES_BIN_DIR/tiles`, else
    /// `~/.local/bin/tiles`, where `scripts/install.sh` puts it.
    pub dest: PathBuf,
    /// The binary running now, to say when it is not `dest`.
    pub running: Option<PathBuf>,
    /// Where the download is unpacked.
    pub work: PathBuf,
    /// The latest release by the anonymous metadata `GET`, for `--check`
    /// without `gh`.
    pub latest: &'a dyn Fn(&str) -> Result<Version, String>,
    /// The track this update follows.
    pub track: Track,
    /// The newest build on the nightly track, a nightly or a release, by
    /// the anonymous `GET` of the list of newest releases.
    pub newest: &'a dyn Fn(&str) -> Result<Version, String>,
    /// The public half of the key a release's `SHA256SUMS.sig` must be made
    /// with: [`release_key`].
    pub release_key: &'a str,
    /// The public half of the key a nightly build's `SHA256SUMS.sig` must
    /// be made with: [`nightly_key`].
    pub nightly_key: &'a str,
    /// The `ssh-keygen` that checks it: [`SSH_KEYGEN`].
    pub ssh_keygen: &'a Path,
    /// The `curl` that downloads a public release: [`CURL`].
    pub curl: &'a Path,
    /// Where release pages and files are served: [`RELEASES_HOST`]. Only a
    /// test names another, a loopback `http://` server, so `curl` is held to
    /// HTTPS whenever this is `https://`.
    pub host: &'a str,
}

/// The three files of a release downloaded by hand.
struct ByHand {
    archive: PathBuf,
    sums: PathBuf,
    /// `$TILES_SUMS.sig`, the name a browser gives `SHA256SUMS.sig`
    /// downloaded beside `SHA256SUMS`, as `scripts/install.sh` reads it.
    sig: PathBuf,
}

fn by_hand(env: &dyn Fn(&str) -> Option<String>) -> Result<Option<ByHand>, String> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    match (set("TILES_ARCHIVE"), set("TILES_SUMS")) {
        (None, None) => Ok(None),
        (Some(archive), Some(sums)) => {
            let mut sig = sums.clone().into_os_string();
            sig.push(".sig");
            Ok(Some(ByHand {
                archive,
                sums,
                sig: PathBuf::from(sig),
            }))
        }
        (Some(_), None) => Err("set TILES_SUMS to the release's SHA256SUMS file too".into()),
        (None, Some(_)) => {
            Err("set TILES_ARCHIVE to the downloaded tiles-<tag>-<target>.tar.gz too".into())
        }
    }
}

fn cannot_run_gh(e: &std::io::Error) -> String {
    format!("cannot run gh: {e}")
}

/// Whether `gh auth status` succeeds.
///
/// # Errors
///
/// When `gh` cannot be started, which says nothing about a sign-in.
fn gh_signed_in(gh: &Path) -> Result<bool, String> {
    Command::new(gh)
        .args(["auth", "status"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .map_err(|e| cannot_run_gh(&e))
}

/// `gh args`' standard output, or its last line of complaint.
fn gh_run(gh: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(gh)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| cannot_run_gh(&e))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let last = said
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    Err(format!(
        "gh {} failed: {}",
        args.iter().take(2).copied().collect::<Vec<_>>().join(" "),
        sanitize::line(last, 200)
    ))
}

fn latest_by_gh(gh: &Path, repo: &str) -> Result<Version, String> {
    let tag = gh_run(
        gh,
        &[
            "release", "view", "--repo", repo, "--json", "tagName", "--jq", ".tagName",
        ],
    )?;
    Version::parse(tag.trim()).ok_or_else(|| {
        format!(
            "the latest release of {repo} has the tag \"{}\", not vX.Y.Z",
            sanitize::line(tag.trim(), 40)
        )
    })
}

/// How to download a release by hand, for a machine without `gh` signed in.
fn steps(repo: &str, target: &str, tag: Option<Version>, why: &str) -> String {
    let (page, file) = match tag {
        Some(t) => (
            format!("https://github.com/{repo}/releases/tag/v{t}"),
            archive_name(t, target),
        ),
        None => (
            format!("https://github.com/{repo}/releases/latest"),
            format!("tiles-<tag>-{target}.tar.gz"),
        ),
    };
    let mut out = vec![
        format!("{why}, so tiles update cannot download the release itself. Download it by hand:"),
        format!("  1. open {page} in a browser"),
        format!("  2. download {file}, SHA256SUMS and {SIG}"),
        format!(
            "  3. run TILES_ARCHIVE=~/Downloads/{file} TILES_SUMS=~/Downloads/SHA256SUMS tiles update"
        ),
    ];
    if tag.is_none() {
        out.push("     with <tag> the release's tag, such as v0.1.5".into());
    }
    out.push(format!("tiles update checks {SIG} against the Tiles release key and the archive against SHA256SUMS, then removes the quarantine flag the browser adds"));
    out.join("\n")
}

/// A directory of this process's own, removed when dropped.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new(parent: &Path) -> Result<Self, String> {
        for _ in 0..NAMES {
            let dir = parent.join(format!(
                "tiles-update-{}-{}",
                std::process::id(),
                MADE.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => return Ok(Self(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("cannot make a directory to unpack in: {e}")),
            }
        }
        Err("cannot make a directory to unpack in".into())
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The new binary written beside the one it replaces, removed when dropped
/// unless renamed over it.
struct Beside(Option<PathBuf>);

impl Beside {
    fn write(dest: &Path, bytes: &[u8]) -> Result<Self, String> {
        let dir = dest
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
        fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", shown(dir)))?;
        for _ in 0..NAMES {
            let path = dir.join(format!(
                ".tiles.update.{}.{}",
                std::process::id(),
                MADE.fetch_add(1, Ordering::Relaxed)
            ));
            let file = fs::File::options()
                .write(true)
                .create_new(true)
                .mode(0o755)
                .open(&path);
            match file {
                Ok(mut f) => {
                    let beside = Self(Some(path));
                    f.write_all(bytes)
                        .and_then(|()| f.sync_all())
                        .map_err(|e| {
                            format!("cannot write beside {}: {e}; {WRITABLE}", shown(dest))
                        })?;
                    return Ok(beside);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(format!(
                        "cannot write beside {}: {e}; {WRITABLE}",
                        shown(dest)
                    ));
                }
            }
        }
        Err(format!("cannot write beside {}; {WRITABLE}", shown(dest)))
    }

    fn path(&self) -> &Path {
        self.0.as_deref().unwrap_or(Path::new(""))
    }

    /// Renames the new binary over `dest` in one step.
    fn rename_over(mut self, dest: &Path) -> Result<(), String> {
        let path = self.0.take().unwrap_or_default();
        fs::rename(&path, dest).map_err(|e| {
            let _ = fs::remove_file(&path);
            format!(
                "cannot replace {}: {e}",
                sanitize::line(&dest.display().to_string(), 200)
            )
        })
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(cap + 1).read_to_end(&mut bytes))
        .map_err(|e| {
            format!(
                "cannot read {}: {e}",
                sanitize::line(&path.display().to_string(), 200)
            )
        })?;
    if bytes.len() as u64 > cap {
        return Err(format!(
            "{} is larger than a release file",
            sanitize::line(&path.display().to_string(), 200)
        ));
    }
    Ok(bytes)
}

/// Whether to install `new` over `current`: `Ok(false)` when it is the
/// same release.
fn worth_installing(
    current: Option<Version>,
    new: Version,
    allow_older: bool,
) -> Result<bool, String> {
    match current {
        Some(c) if c == new => Ok(false),
        Some(c) if new < c && !allow_older => Err(format!(
            "v{new} is older than this tiles, {c}; pass --allow-older to install it"
        )),
        _ => Ok(true),
    }
}

/// How [`already`]'s line ends.
const NOTHING: &str = "; nothing to do";

/// What the newest build on a track is called: a nightly build or a
/// release.
fn newest_name(v: Version) -> &'static str {
    if v.is_nightly() {
        "the newest nightly build"
    } else {
        "the latest release"
    }
}

/// That this `tiles` already is `v`, the newest on its track when
/// `latest`, so there is nothing to do.
fn already(v: Version, latest: bool) -> String {
    if latest {
        format!("tiles is already {v}, {}{NOTHING}", newest_name(v))
    } else {
        format!("tiles is already {v}{NOTHING}")
    }
}

/// `line`, once other copies were settled after it: an [`already`] line
/// says no update was needed, since something was done.
fn not_needed(line: String) -> String {
    match line.strip_suffix(NOTHING) {
        Some(s) => format!("{s}; no update needed"),
        None => line,
    }
}

/// What `--check` says of `latest` against this binary's version, for a
/// `tiles` installed as `installed`.
fn check_line(
    current: Option<Version>,
    latest: Version,
    repo: &str,
    installed: Installed,
) -> String {
    let what = newest_name(latest);
    match current {
        Some(c) if c == latest => format!("tiles {c} is {what} of {repo}"),
        Some(c) if c > latest => format!("tiles {c} is newer than {what} of {repo}, v{latest}"),
        _ => available(latest, installed),
    }
}

/// That `latest` is out, and how to install it: the next package for a
/// `tiles` the package installed, `brew upgrade` for Homebrew's, else
/// `tiles update`, which runs cargo for cargo's.
fn available(latest: Version, installed: Installed) -> String {
    match installed {
        Installed::Package => format!(
            "Tiles v{latest} is available; download tiles-v{latest}-macos.pkg from its release and open it"
        ),
        Installed::Homebrew => format!("Tiles v{latest} is available; run {BREW_UPGRADE}"),
        Installed::InPlace | Installed::Cargo => {
            format!("Tiles v{latest} is available; run tiles update")
        }
    }
}

/// Where a release comes from.
enum Source<'a> {
    /// Files downloaded by hand.
    ByHand(ByHand),
    /// `gh`, signed in.
    Gh(&'a Path),
    /// The public release pages, by `curl`, and why `gh` is not used.
    Public(String),
}

impl<'a> Source<'a> {
    fn find(cx: &'a Context<'_>) -> Result<Self, String> {
        if let Some(hand) = by_hand(cx.env)? {
            return Ok(Self::ByHand(hand));
        }
        let Some(gh) = cx.gh.as_deref() else {
            return Ok(Self::Public("gh is not on PATH".into()));
        };
        Ok(match gh_signed_in(gh) {
            Ok(true) => Self::Gh(gh),
            Ok(false) => Self::Public("gh is not signed in".into()),
            Err(why) => Self::Public(why),
        })
    }

    /// The latest release, for `--check`; without `gh`, by the anonymous
    /// metadata `GET`; on the nightly track, the newest build by the list.
    fn latest(&self, cx: &Context<'_>, repo: &str) -> Result<Version, String> {
        match self {
            Self::ByHand(hand) => version_of_archive(&hand.archive, cx.target),
            _ if cx.track == Track::Nightly => newest(cx, repo),
            Self::Gh(gh) => latest_by_gh(gh, repo),
            Self::Public(why) => (cx.latest)(repo)
                .map_err(|e| format!("cannot read the latest release of {repo}: {e}; {why}")),
        }
    }

    /// The release to install: the one named, the archive's, or the latest.
    fn release(
        &self,
        tag: Option<Version>,
        cx: &Context<'_>,
        repo: &str,
    ) -> Result<Version, String> {
        match self {
            Self::ByHand(hand) => {
                let v = version_of_archive(&hand.archive, cx.target)?;
                match tag {
                    Some(t) if t != v => {
                        Err(format!("TILES_ARCHIVE holds v{v}, not the v{t} named"))
                    }
                    _ => Ok(v),
                }
            }
            Self::Gh(gh) => tag.map_or_else(|| latest_by_gh(gh, repo), Ok),
            Self::Public(_) => tag.map_or_else(
                || {
                    latest_by_page(cx.curl, cx.host, repo)
                        .map_err(|e| steps(repo, cx.target, tag, &e))
                },
                Ok,
            ),
        }
    }

    /// The archive, `SHA256SUMS` and `SHA256SUMS.sig` of `version`, as
    /// bytes. A by-hand download keeps its quarantine flag until
    /// [`Self::unquarantine`].
    fn fetch(
        &self,
        cx: &Context<'_>,
        work: &Path,
        repo: &str,
        version: Version,
        name: &str,
    ) -> Result<Fetched, String> {
        let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
        let (archive, sums, sig) = match self {
            Self::ByHand(hand) => {
                if !hand.sig.is_file() {
                    return Err(format!(
                        "no signature {} for {}; download {SIG} from the same release beside it; nothing was replaced",
                        shown(&hand.sig),
                        shown(&hand.sums)
                    ));
                }
                (hand.archive.clone(), hand.sums.clone(), hand.sig.clone())
            }
            Self::Gh(gh) => {
                let dir = download_dir(work)?;
                let tag = format!("v{version}");
                let into = dir.display().to_string();
                gh_run(
                    gh,
                    &[
                        "release",
                        "download",
                        &tag,
                        "--repo",
                        repo,
                        "--dir",
                        &into,
                        "--pattern",
                        name,
                        "--pattern",
                        "SHA256SUMS",
                        "--pattern",
                        SIG,
                    ],
                )?;
                let sig = dir.join(SIG);
                if !sig.is_file() {
                    return Err(format!(
                        "release {tag} of {repo} has no {SIG}, the signature of SHA256SUMS, so its checksums cannot be trusted; nothing was replaced"
                    ));
                }
                (dir.join(name), dir.join("SHA256SUMS"), sig)
            }
            Self::Public(_) => {
                let dir = download_dir(work)?;
                let tag = format!("v{version}");
                let base = format!("{}/{repo}/releases/download/{tag}", cx.host);
                for file in [name, "SHA256SUMS"] {
                    let url = format!("{base}/{file}");
                    curl(cx.curl, cx.host, &url, Some(&dir.join(file)))
                        .map_err(|e| steps(repo, cx.target, Some(version), &e.said(&url)))?;
                }
                let sig = dir.join(SIG);
                match curl(cx.curl, cx.host, &format!("{base}/{SIG}"), Some(&sig)) {
                    Ok(_) => {}
                    Err(Curl::Missing) => {
                        return Err(format!(
                            "release {tag} of {repo} has no {SIG}, the signature of SHA256SUMS, so its checksums cannot be trusted; nothing was replaced"
                        ));
                    }
                    Err(e) => {
                        return Err(format!(
                            "{}; nothing was replaced",
                            e.said(&format!("{base}/{SIG}"))
                        ));
                    }
                }
                (dir.join(name), dir.join("SHA256SUMS"), sig)
            }
        };
        Ok(Fetched {
            archive: read_capped(&archive, MAX_ARCHIVE_BYTES)?,
            sums: read_capped(&sums, MAX_SUMS_BYTES)?,
            sig: read_capped(&sig, MAX_SIG_BYTES)?,
        })
    }

    /// Removes the quarantine flag from a by-hand download, once its files
    /// have checked out; files `gh` fetched carry none.
    fn unquarantine(&self) -> Result<(), String> {
        if let Self::ByHand(hand) = self {
            for path in [&hand.archive, &hand.sums, &hand.sig] {
                strip_quarantine(path)?;
            }
        }
        Ok(())
    }
}

/// An owner-only directory in `work` to download into.
fn download_dir(work: &Path) -> Result<PathBuf, String> {
    let dir = work.join("download");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| format!("cannot make a directory to download into: {e}"))?;
    Ok(dir)
}

/// Why `curl` got no file.
#[derive(Debug, PartialEq, Eq)]
enum Curl {
    /// The server answered `404`, for a file the release does not have.
    Missing,
    /// Anything else, in a few words.
    Failed(String),
}

impl Curl {
    /// The reason, naming `url`.
    fn said(&self, url: &str) -> String {
        let url = sanitize::line(url, 300);
        match self {
            Self::Missing => format!("{url} is not there"),
            Self::Failed(why) => format!("cannot download {url}: {why}"),
        }
    }
}

/// Fetches `url` with `curl`, [`Context::curl`]: into `to`, or, with `to`
/// `None`, only to learn where its redirects end. Returns where they end.
/// HTTPS only, redirects included, unless `host`, [`Context::host`], is a
/// test's `http://`; failing on an HTTP error rather than saving its page,
/// as `scripts/install.sh` does; no file larger than a release file.
fn curl(curl: &Path, host: &str, url: &str, to: Option<&Path>) -> Result<String, Curl> {
    let mut cmd = Command::new(curl);
    cmd.args(["-fsSL", "--connect-timeout", CONNECT_SECS])
        .args([
            "--speed-limit",
            SLOW_BYTES,
            "--speed-time",
            SLOW_SECS,
            "--max-filesize",
        ])
        .arg(MAX_ARCHIVE_BYTES.to_string());
    if host.starts_with("https://") {
        cmd.args(["--proto", "=https", "--proto-redir", "=https", "--tlsv1.2"]);
    }
    cmd.args(["-w", "%{http_code} %{url_effective}", "-o"])
        .arg(to.unwrap_or(Path::new("/dev/null")));
    let out = cmd.arg(url).stdin(Stdio::null()).output().map_err(|e| {
        Curl::Failed(format!(
            "cannot run {}: {e}",
            sanitize::line(&curl.display().to_string(), 200)
        ))
    })?;
    let written = String::from_utf8_lossy(&out.stdout);
    let (status, landed) = written.split_once(' ').unwrap_or((&written, ""));
    match out.status.code() {
        Some(0) => Ok(landed.to_string()),
        // curl's code for an HTTP error with --fail.
        Some(22) if status == "404" => Err(Curl::Missing),
        Some(22) => Err(Curl::Failed(format!(
            "the server answered HTTP {}; try again later",
            sanitize::line(status, 10)
        ))),
        code => {
            let said = String::from_utf8_lossy(&out.stderr);
            let last = said
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim_start_matches("curl: ");
            // curl's own `(7) ` before its words repeats the exit code.
            let last = last
                .strip_prefix('(')
                .and_then(|rest| rest.split_once(") "))
                .filter(|(n, _)| n.bytes().all(|b| b.is_ascii_digit()))
                .map_or(last, |(_, words)| words);
            Err(Curl::Failed(format!(
                "curl {} ({})",
                code.map_or_else(|| "was stopped".to_string(), |c| format!("exited {c}")),
                sanitize::line(last, 200)
            )))
        }
    }
}

/// The latest release of `repo` by its public page on `host`, read with
/// `curl`, as `scripts/install.sh` reads it: `<releases>/latest` redirects
/// to `<releases>/tag/<tag>`.
fn latest_by_page(curl_at: &Path, host: &str, repo: &str) -> Result<Version, String> {
    let url = format!("{host}/{repo}/releases/latest");
    let landed = curl(curl_at, host, &url, None).map_err(|e| e.said(&url))?;
    let tag = landed.trim().rsplit('/').next().unwrap_or_default();
    Version::parse(tag)
        .filter(|_| tag.starts_with('v'))
        .ok_or_else(|| {
            format!(
                "the latest release of {repo} has the tag \"{}\", not vX.Y.Z",
                sanitize::line(tag, 40)
            )
        })
}

/// A release's files, read once: the bytes checked are the bytes used.
struct Fetched {
    archive: Vec<u8>,
    sums: Vec<u8>,
    sig: Vec<u8>,
}

/// The newest build on the nightly track, by [`Context::newest`].
fn newest(cx: &Context<'_>, repo: &str) -> Result<Version, String> {
    (cx.newest)(repo).map_err(|e| {
        format!(
            "cannot read the newest builds of {repo} from api.github.com: {e}; nothing was replaced"
        )
    })
}

/// The key and the signer, which is also the namespace, that `version`'s
/// `SHA256SUMS.sig` must be made with: the nightly key under
/// `tiles-nightly` for a nightly build, else the release key under
/// `tiles-release`, so neither passes for the other.
fn signer_for<'a>(cx: &Context<'a>, version: Version) -> (&'a str, &'static str) {
    if version.is_nightly() {
        (cx.nightly_key, NIGHTLY_SIGNER)
    } else {
        (cx.release_key, SIGNER)
    }
}

/// Checks that `sig` is `key`'s signature over `sums` for `signer`, as
/// `scripts/install.sh` does: an allowed-signers line for `key`, then
/// `ssh-keygen -Y verify -I <signer> -n <signer>` with `sums` on its input
/// (ADR-056, ADR-129). The signer is [`SIGNER`] for a release and
/// [`NIGHTLY_SIGNER`] for a nightly build ([`signer_for`]).
///
/// # Errors
///
/// When `ssh-keygen` cannot be run or the signature does not check out: one
/// made by another key or for another namespace, a damaged one, or `sums`
/// changed after signing.
fn verify_sums(
    work: &Path,
    ssh_keygen: &Path,
    (key, signer): (&str, &str),
    sums: &[u8],
    sig: &[u8],
) -> Result<(), String> {
    let dir = work.join("signature");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| format!("cannot make a directory to check the signature in: {e}"))?;
    let write = |name: &str, bytes: &[u8]| {
        let path = dir.join(name);
        fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .and_then(|mut f| f.write_all(bytes))
            .map(|()| path)
            .map_err(|e| format!("cannot write {name} to check its signature: {e}"))
    };
    let allowed = write(
        "allowed_signers",
        format!("{signer} namespaces=\"{signer}\" {key}\n").as_bytes(),
    )?;
    let sums_path = write("SHA256SUMS", sums)?;
    let sig_path = write(SIG, sig)?;
    let input = fs::File::open(&sums_path)
        .map_err(|e| format!("cannot read SHA256SUMS to check its signature: {e}"))?;
    let status = Command::new(ssh_keygen)
        .args(["-Y", "verify", "-f"])
        .arg(&allowed)
        .args(["-I", signer, "-n", signer, "-s"])
        .arg(&sig_path)
        .stdin(input)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| {
            format!(
                "cannot run {} to check the signature of SHA256SUMS: {e}; nothing was replaced",
                sanitize::line(&ssh_keygen.display().to_string(), 200)
            )
        })?;
    if !status.success() {
        let which = if signer == NIGHTLY_SIGNER {
            "nightly"
        } else {
            "release"
        };
        return Err(format!(
            "SHA256SUMS is not signed by the Tiles {which} key; nothing was replaced"
        ));
    }
    Ok(())
}

/// Runs `tiles update` and returns the lines it prints.
///
/// # Errors
///
/// Why nothing was replaced, on one line or, for a download by hand, the
/// steps on several.
pub fn update(args: &Args, cx: &Context<'_>) -> Result<Vec<String>, String> {
    let repo = repo(cx.env)?;
    let current = Version::parse_release(cx.current);
    let nightly = cx.track == Track::Nightly;
    // The latest release by one read of its public page, or on the nightly
    // track the newest build by one read of the list, before gh, cargo or
    // a download: a tiles that already is it stops here. Otherwise the read
    // stands for the public source's; gh, when signed in, reads a release
    // again, and the list read stands for every source.
    let public = (!args.check && args.tag.is_none() && by_hand(cx.env)?.is_none()).then(|| {
        if nightly {
            newest(cx, &repo)
        } else {
            latest_by_page(cx.curl, cx.host, &repo)
        }
    });
    if let Some(Ok(latest)) = public
        && current == Some(latest)
    {
        return Ok(vec![already(latest, true)]);
    }
    let source = Source::find(cx)?;
    let installed = installed(
        bin_dir_set(cx.env),
        cx.running.as_deref(),
        Path::new(PACKAGE_BIN),
        cargo_home(cx.env).as_deref(),
    );
    if args.check {
        return Ok(vec![check_line(
            current,
            source.latest(cx, &repo)?,
            &repo,
            installed,
        )]);
    }
    let new = match public {
        Some(read) if nightly => read?,
        Some(read) if matches!(source, Source::Public(_)) => {
            read.map_err(|e| steps(&repo, cx.target, None, &e))?
        }
        _ => source.release(args.tag, cx, &repo)?,
    };
    if new.is_nightly() && !nightly {
        return Err(format!(
            "v{new} is a nightly build, and tiles update follows releases; pass --channel nightly to install it and follow nightly builds"
        ));
    }
    // --channel stable asks for the latest release, older or not.
    let allow_older =
        args.allow_older || (args.channel == Some(Track::Stable) && args.tag.is_none());
    if !worth_installing(current, new, allow_older)? {
        return Ok(vec![already(
            new,
            args.tag.is_none() && !matches!(source, Source::ByHand(_)),
        )]);
    }
    let cargos = cx
        .running
        .as_deref()
        .filter(|_| installed == Installed::Cargo)
        .and_then(|r| Some((r, cargo_root_in(r, cx.env)?)));
    if let Some((running, root)) = cargos {
        return with_cargo(cx.cargo.as_deref(), running, &root, new);
    }
    let signer = signer_for(cx, new);
    if new.is_nightly() && signer.0.is_empty() {
        return Err(format!(
            "v{new} is a nightly build, and this tiles pins no nightly key to check its signature with; nothing was replaced"
        ));
    }
    let work = WorkDir::new(&cx.work)?;
    let name = archive_name(new, cx.target);
    let fetched = source.fetch(cx, &work.0, &repo, new, &name)?;
    // SHA256SUMS counts only once the signature of the key for this kind of
    // build checks out, as in scripts/install.sh.
    verify_sums(&work.0, cx.ssh_keygen, signer, &fetched.sums, &fetched.sig)?;
    let expected = expected_sum(&String::from_utf8_lossy(&fetched.sums), &name)?;
    if sha256(&fetched.archive) != expected {
        return Err(format!(
            "{name} does not match SHA256SUMS; nothing was replaced"
        ));
    }
    source.unquarantine()?;
    let binary = unpack(&work.0, &fetched.archive, &name)?;
    strip_quarantine(&binary)?;
    let beside = Beside::write(&cx.dest, &read_capped(&binary, MAX_ARCHIVE_BYTES)?)?;
    let says = crate::opencode::ask_with(beside.path(), &["--version"], NEW_PATIENCE)
        .and_then(|a| crate::opencode::version_of(&a))
        .and_then(|v| Version::parse_release(&v));
    if says != Some(new) {
        return Err(format!(
            "the new binary's --version does not say {new}; nothing was replaced"
        ));
    }
    beside.rename_over(&cx.dest)?;
    Ok(installed_lines(cx, current, new))
}

/// The lines once `new` is renamed over [`Context::dest`]: [`updated`]'s,
/// then one per shell script pointed at it ([`crate::shell::follow`]).
fn installed_lines(cx: &Context<'_>, current: Option<Version>, new: Version) -> Vec<String> {
    let mut shell = Vec::new();
    let places =
        crate::install::Dirs::from_env(cx.env).map(|dirs| crate::shell::Places::new(&dirs, cx.env));
    if let Some(places) = &places {
        let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
        let path = (cx.env)("PATH").unwrap_or_default();
        match crate::shell::follow(places, &cx.dest, std::ffi::OsStr::new(&path)) {
            Ok(rewritten) => {
                for (p, moved) in rewritten {
                    shell.push(if moved {
                        format!("pointed {} at {}", shown(&p), shown(&cx.dest))
                    } else {
                        format!("updated {} so new terminals find tiles", shown(&p))
                    });
                }
            }
            Err(e) => shell.push(format!(
                "{e}; run tiles setup to point the shell at the new tiles"
            )),
        }
    }
    // No hint when Tiles' own files put the folder on PATH in a new tab.
    let kept = crate::shell::folder(&cx.dest).is_some_and(|dir| {
        places
            .as_ref()
            .is_some_and(|p| p.keeps(dir, crate::shell::login_shell(cx.env)))
    });
    let mut out = updated(cx, current, new, !kept);
    out.extend(shell);
    out
}

/// How to put `dir` on `PATH` in a new terminal of `login`, the `$SHELL`:
/// `fish_add_path` for fish; else a line
/// for the startup file a new terminal reads: for bash the first of
/// `~/.bash_profile`, `~/.bash_login` and `~/.profile` in `home` that
/// exists, else `~/.bash_profile`, and `~/.zshrc` for zsh; `None` for any
/// other shell, whose startup file is not known.
pub(crate) fn path_hint(login: &str, home: Option<&Path>, dir: &str) -> Option<String> {
    if login.ends_with("/fish") {
        return Some(format!("fish_add_path '{dir}'"));
    }
    let rc = if login.ends_with("/bash") {
        [".bash_profile", ".bash_login", ".profile"]
            .into_iter()
            .find(|f| home.is_some_and(|h| h.join(f).exists()))
            .unwrap_or(".bash_profile")
    } else if login.ends_with("/zsh") {
        ".zshrc"
    } else {
        return None;
    };
    Some(format!("echo 'export PATH=\"{dir}:$PATH\"' >> ~/{rc}"))
}

/// The lines after an update: the old and new versions, where the
/// installed `tiles` and `PATH` disagree, with how to add its folder to
/// `PATH` when `hint`, and where the running `tiles` is another.
fn updated(cx: &Context<'_>, current: Option<Version>, new: Version, hint: bool) -> Vec<String> {
    let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
    let mut out = vec![format!(
        "updated tiles from {} to {new} at {}",
        current.map_or_else(|| sanitize::line(cx.current, 40), |c| c.to_string()),
        shown(&cx.dest)
    )];
    let dir = cx.dest.parent().unwrap_or(Path::new("."));
    let on_path = (cx.env)("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == dir));
    if hint && !on_path {
        let home = (cx.env)("HOME")
            .filter(|h| !h.is_empty())
            .map(PathBuf::from);
        out.push(
            match path_hint(
                &(cx.env)("SHELL").unwrap_or_default(),
                home.as_deref(),
                &shown(dir),
            ) {
                Some(how) => format!("add {} to PATH, for example: {how}", shown(dir)),
                None => format!("add {} to PATH in your shell's startup file", shown(dir)),
            },
        );
    }
    let same = |a: &Path, b: &Path| match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if let Some(running) = cx.running.as_deref().filter(|r| !same(r, &cx.dest)) {
        out.push(format!(
            "this tiles runs from {}, which still holds {}",
            shown(running),
            sanitize::line(cx.current, 40)
        ));
    }
    out
}

fn version_of_archive(archive: &Path, target: &str) -> Result<Version, String> {
    let file = archive
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or_default();
    archive_version(file, target).ok_or_else(|| {
        format!(
            "TILES_ARCHIVE names {}, not a tiles-vX.Y.Z-{target}.tar.gz",
            sanitize::line(file, 80)
        )
    })
}

/// Unpacks the archive's `tiles` into `work` and returns its path.
fn unpack(work: &Path, archive: &[u8], name: &str) -> Result<PathBuf, String> {
    let verified = work.join("verified.tar.gz");
    fs::File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&verified)
        .and_then(|mut f| f.write_all(archive))
        .map_err(|e| format!("cannot write the archive to unpack: {e}"))?;
    let out = work.join("unpacked");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&out)
        .map_err(|e| format!("cannot make a directory to unpack in: {e}"))?;
    let member = format!("{}/tiles", name.trim_end_matches(".tar.gz"));
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(&verified)
        .arg("-C")
        .arg(&out)
        .arg(&member)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("cannot run tar: {e}"))?;
    let binary = out.join(&member);
    let is_file = fs::symlink_metadata(&binary).is_ok_and(|m| m.is_file());
    if !status.success() || !is_file {
        return Err(format!("{name} holds no {member}; nothing was replaced"));
    }
    Ok(binary)
}

/// Where the macOS package installs `tiles` (ADR-035).
pub const PACKAGE_BIN: &str = "/usr/local/bin/tiles";

/// Whether `TILES_BIN_DIR` names the folder `tiles update` writes.
fn bin_dir_set(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env("TILES_BIN_DIR").is_some_and(|d| !d.is_empty())
}

/// The formula Homebrew installs Tiles from, `brew install tileshq/tap/tiles`
/// (ADR-061), by the name `brew` reads its folder in a Cellar under.
const FORMULA: &str = "tiles";

/// What updates a `tiles` Homebrew installed.
pub const BREW_UPGRADE: &str = "brew upgrade tileshq/tap/tiles";

/// The repository and package cargo builds `tiles` from.
const CARGO_GIT: &str = "https://github.com/tileshq/tiles";
const CARGO_PACKAGE: &str = "tiles-cli";

/// The next step when the folder `tiles update` writes is not writable.
const WRITABLE: &str = "set TILES_BIN_DIR to a folder you can write, then run tiles update again";

/// What takes the `tiles` cargo installed in `root` off `PATH`, handing
/// this machine back to `tiles update` (ADR-178).
pub(crate) fn cargo_uninstall(root: &Path) -> String {
    format!(
        "cargo uninstall --root {} {CARGO_PACKAGE}",
        crate::copies::word(root)
    )
}

/// What `cargo` is given to build release `v` over the `tiles` cargo
/// installed in `root`.
fn cargo_args(v: Version, root: &Path) -> [std::ffi::OsString; 10] {
    [
        "install".into(),
        "--locked".into(),
        "--force".into(),
        "--git".into(),
        CARGO_GIT.into(),
        "--tag".into(),
        format!("v{v}").into(),
        "--root".into(),
        root.into(),
        CARGO_PACKAGE.into(),
    ]
}

/// The command that updates the `tiles` cargo installed in `root` to
/// release `v`, with `TILES_VERSION` set so the build reports `v`, as the
/// release job's does.
fn cargo_install(v: Version, root: &Path) -> String {
    let words: Vec<String> = cargo_args(v, root)
        .iter()
        .map(|a| crate::copies::word(Path::new(a)))
        .collect();
    format!("TILES_VERSION={v} cargo {}", words.join(" "))
}

/// How the running `tiles` was installed, which says how it updates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// By `scripts/install.sh`, or any way but the two below: `tiles update`
    /// replaces it.
    InPlace,
    /// By the macOS package, at [`PACKAGE_BIN`]: the next package replaces
    /// it.
    Package,
    /// By Homebrew, in its Cellar: [`BREW_UPGRADE`] replaces it.
    Homebrew,
    /// By `cargo install`, in cargo's `bin` ([`by_cargo`]): `tiles update`
    /// runs cargo ([`cargo_install`]) and writes no second copy.
    Cargo,
}

/// Whether `real`, a path with every link resolved, is a file Homebrew
/// keeps in its Cellar: shaped `…/Cellar/tiles/<version>/bin/tiles` under
/// any prefix. The real path is read, never `PATH`: Homebrew's `bin/tiles`
/// is a link into the Cellar, and the package's `/usr/local/bin/tiles`,
/// under Intel's default prefix, is a file of its own.
fn in_cellar(real: &Path) -> bool {
    let named = |p: Option<&Path>, name: &str| {
        p.and_then(Path::file_name)
            .is_some_and(|n| n == std::ffi::OsStr::new(name))
    };
    let bin = real.parent();
    let formula = bin.and_then(Path::parent).and_then(Path::parent);
    named(Some(real), FORMULA)
        && named(bin, "bin")
        && named(formula, FORMULA)
        && named(formula.and_then(Path::parent), "Cellar")
}

/// Whether `json`, cargo's `.crates2.json`, lists the package `tiles` is
/// built from with its `tiles` binary.
fn lists_tiles(json: &[u8]) -> bool {
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(json) else {
        return false;
    };
    v.get("installs")
        .and_then(serde_json::Value::as_object)
        .is_some_and(|installs| {
            installs.iter().any(|(id, install)| {
                id.split(' ').next() == Some(CARGO_PACKAGE)
                    && install
                        .get("bins")
                        .and_then(serde_json::Value::as_array)
                        .is_some_and(|bins| bins.iter().any(|b| b.as_str() == Some(FORMULA)))
            })
        })
}

/// The root cargo installed `real`, a path with every link resolved, in,
/// when it is a `tiles` cargo installed: `<cargo_home>/bin/tiles`, or the
/// `tiles` in the `bin` of a root whose `.crates2.json` lists `tiles-cli`,
/// as `cargo install --root` leaves it. The root is cargo's home for the
/// first, even when its `bin` is a link elsewhere, and the folder that
/// holds that `bin` for the second.
fn by_cargo(real: &Path, cargo_home: Option<&Path>) -> Option<PathBuf> {
    let bin = real
        .parent()
        .filter(|_| real.file_name() == Some(FORMULA.as_ref()))?;
    if let Some(home) = cargo_home
        && fs::canonicalize(home.join("bin")).is_ok_and(|b| b == bin)
    {
        return fs::canonicalize(home).ok();
    }
    let root = bin.parent()?;
    (bin.file_name() == Some("bin".as_ref())
        && fs::read(root.join(".crates2.json")).is_ok_and(|json| lists_tiles(&json)))
    .then(|| root.to_path_buf())
}

/// Cargo's home: `$CARGO_HOME`, else `~/.cargo`.
fn cargo_home(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    env("CARGO_HOME")
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            env("HOME")
                .filter(|h| !h.is_empty())
                .map(|h| PathBuf::from(h).join(".cargo"))
        })
}

/// The root cargo installed `p` in, with every link resolved, when it is
/// a `tiles` cargo installed ([`by_cargo`]) with cargo's home read from
/// `env`.
fn cargo_root_in(p: &Path, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    by_cargo(&fs::canonicalize(p).ok()?, cargo_home(env).as_deref())
}

/// [`cargo_root_in`] on this machine.
pub(crate) fn cargo_root(p: &Path) -> Option<PathBuf> {
    cargo_root_in(p, &|k: &str| std::env::var(k).ok())
}

/// How `running` was installed: by Homebrew when its real path is in a
/// Cellar ([`in_cellar`]), by cargo when it is in cargo's `bin` under
/// `cargo_home` or a root that lists it ([`by_cargo`]), by the macOS
/// package when it is the file at `package`, else in place. Homebrew comes
/// first: on Intel its link to the Cellar is `/usr/local/bin/tiles`, the
/// package's path. With `TILES_BIN_DIR` set, `tiles update` writes there,
/// so it is in place whatever `running` is.
#[must_use]
pub fn installed(
    bin_dir_set: bool,
    running: Option<&Path>,
    package: &Path,
    cargo_home: Option<&Path>,
) -> Installed {
    let Some(real) = running
        .filter(|_| !bin_dir_set)
        .and_then(|r| fs::canonicalize(r).ok())
    else {
        return Installed::InPlace;
    };
    if in_cellar(&real) {
        Installed::Homebrew
    } else if by_cargo(&real, cargo_home).is_some() {
        Installed::Cargo
    } else if fs::canonicalize(package).is_ok_and(|p| p == real) {
        Installed::Package
    } else {
        Installed::InPlace
    }
}

/// [`installed`] for the `tiles` running now.
#[must_use]
pub fn installed_here(env: &dyn Fn(&str) -> Option<String>) -> Installed {
    installed(
        bin_dir_set(env),
        std::env::current_exe().ok().as_deref(),
        Path::new(PACKAGE_BIN),
        cargo_home(env).as_deref(),
    )
}

/// Why `tiles update` leaves a `tiles` the macOS package installed, as
/// `installed` says: it would write a second copy to `~/.local/bin` beside
/// the one that updates another way, and replacing the package's own needs
/// an administrator. `None` for `--check`, which names that way, for a
/// `tiles` installed in place, and for Homebrew's, which `tiles update`
/// upgrades by running `brew` ([`one`]).
#[must_use]
pub fn elsewhere(args: &Args, installed: Installed) -> Option<String> {
    if args.check {
        return None;
    }
    match installed {
        Installed::InPlace | Installed::Homebrew | Installed::Cargo => None,
        Installed::Package => Some(format!(
            "this tiles came from the Tiles package in {PACKAGE_BIN}; to update it, download tiles-<tag>-macos.pkg from the latest release and open it. tiles update --check says whether one is newer"
        )),
    }
}

/// `tiles update` for `running`, a `tiles` cargo installed in `root`:
/// `cargo`, the one on `PATH`, builds release `new` over it in this
/// terminal ([`cargo_install`]), and nothing else is written.
///
/// # Errors
///
/// When there is no `cargo`, it cannot start or it fails, so nothing else
/// was changed, or `running` does not then report `new`; the line names
/// cargo's command and how to switch to the release build.
fn with_cargo(
    cargo: Option<&Path>,
    running: &Path,
    root: &Path,
    new: Version,
) -> Result<Vec<String>, String> {
    let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
    let install = cargo_install(new, root);
    let next = format!(
        "Run {install} to update it, or {}, then tiles update, to switch to the release build",
        cargo_uninstall(root)
    );
    let fails = |why: String| format!("{why}; nothing was changed. {next}");
    let Some(cargo) = cargo else {
        return Err(fails(format!(
            "cargo installed this tiles, {}, but cargo is not on PATH",
            shown(running)
        )));
    };
    println!(
        "cargo installed this tiles, {}; running {install}",
        shown(running)
    );
    let status = Command::new(cargo)
        .args(cargo_args(new, root))
        .env("TILES_VERSION", new.to_string())
        .status()
        .map_err(|e| fails(format!("cannot run {}: {e}", shown(cargo))))?;
    if !status.success() {
        return Err(fails(format!(
            "cargo install failed ({})",
            status
                .code()
                .map_or_else(|| "it was stopped".into(), |c| format!("exit {c}"))
        )));
    }
    let said = crate::opencode::ask_with(running, &["--version"], NEW_PATIENCE)
        .as_deref()
        .and_then(crate::copies::named);
    if said.as_deref().and_then(Version::parse) != Some(new) {
        return Err(format!(
            "cargo install finished, but {} still says {}, not {new}. {next}",
            shown(running),
            said.map_or_else(|| "no version".into(), |v| format!("version {v}"))
        ));
    }
    Ok(vec![format!(
        "tiles at {} is version {new}",
        shown(running)
    )])
}

/// The `tiles` an update in place writes: `$TILES_BIN_DIR/tiles`, else
/// `~/.local/bin/tiles`; `None` with neither set.
fn dest(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    env("TILES_BIN_DIR")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .or_else(|| env("HOME").map(|h| PathBuf::from(h).join(".local/bin")))
        .map(|d| d.join("tiles"))
}

/// The file `p` is, by device and inode.
fn file_id(p: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

/// The `tiles` [`one::after`] keeps once an update is done, and whether
/// the update changed it, from the files `dest` and `running` were
/// `before` it: cargo's `running` itself, changed when cargo replaced it;
/// else `dest` when the update replaced it, else `running`, unchanged,
/// when it is a `tiles` on `path` or the file `dest` is. `None` for a
/// `running` off `path` beside another `dest`: nothing is settled, and no
/// shell script is pointed at it.
fn kept_after<'a>(
    cargo: bool,
    dest: &'a Path,
    running: &'a Path,
    before: [Option<(u64, u64)>; 2],
    path: &std::ffi::OsStr,
) -> Option<(&'a Path, bool)> {
    let [dest_was, running_was] = before;
    if cargo {
        return Some((running, file_id(running) != running_was));
    }
    if file_id(dest) != dest_was {
        return Some((dest, true));
    }
    let on_path = std::env::split_paths(path)
        .filter(|d| d.is_absolute())
        .any(|d| d.join("tiles") == running);
    (on_path || (file_id(running).is_some() && file_id(running) == file_id(dest)))
        .then_some((running, false))
}

/// The other `tiles` on `PATH` that `tiles update`, run by `copies.this`,
/// would leave beside the one it keeps, and Homebrew's when its tap is
/// behind ([`left_in`] on this machine).
#[must_use]
pub(crate) fn left_by_update(
    copies: &crate::copies::Copies,
    env: &dyn Fn(&str) -> Option<String>,
) -> (Vec<crate::copies::Other>, Option<PathBuf>) {
    left_in(
        copies,
        env,
        &std::env::var_os("PATH").unwrap_or_default(),
        rustix::process::geteuid().as_raw(),
    )
}

/// The other `tiles` on `path` that `tiles update`, run by `copies.this`,
/// would leave beside the one it keeps ([`one::left`]), each to be moved
/// by hand, and Homebrew's when a newer copy of Tiles' own stays beside
/// it. It keeps Homebrew's, else the one it updates in place when that is
/// this one or reads a newer version than this one, else this one, as
/// `main` keeps this one when the update is a no-op; off `PATH`, this one
/// moves none and the first on `PATH` is never named, as `main` then
/// settles nothing. When this is the macOS package's, which `tiles
/// update` leaves as it is, it keeps this one and moves none; cargo's,
/// which `tiles update` builds with cargo, it keeps. Each copy's version
/// is the one `copies` read.
fn left_in(
    copies: &crate::copies::Copies,
    env: &dyn Fn(&str) -> Option<String>,
    path: &std::ffi::OsStr,
    uid: u32,
) -> (Vec<crate::copies::Other>, Option<PathBuf>) {
    let installed = installed(
        bin_dir_set(env),
        Some(&copies.this),
        Path::new(PACKAGE_BIN),
        cargo_home(env).as_deref(),
    );
    let running = crate::shell::installed(path, &copies.this);
    let ask = |p: &Path| {
        let version = if file_id(p).is_some() && file_id(p) == file_id(&copies.this) {
            Some(copies.current.as_str())
        } else {
            copies
                .others
                .iter()
                .find(|o| o.path == p)
                .and_then(|o| o.version.as_deref())
        };
        version.map(|v| format!("tiles {v}"))
    };
    let newer = |p: &Path| {
        ask(p)
            .as_deref()
            .and_then(crate::copies::named)
            .and_then(|v| Version::parse_release(&v))
            > Version::parse_release(&copies.current)
    };
    if installed == Installed::Package {
        return one::left(&running, path, &[], uid, &ask);
    }
    let own = one::own_places(env);
    if installed == Installed::Cargo {
        return one::left(&running, path, &own, uid, &ask);
    }
    let kept = one::homebrews(installed, bin_dir_set(env), &running, copies)
        .or_else(|| {
            dest(env).filter(|d| {
                (file_id(d).is_some() && file_id(d) == file_id(&copies.this)) || newer(d)
            })
        })
        .unwrap_or(running);
    one::left(&kept, path, &own, uid, &ask)
}

/// Runs `tiles update` with this machine's `PATH`, home and binary;
/// `sources` are the data sources a coding tool's install reaches.
pub fn main(args: &[String], sources: &[&dyn tiles_mcp::source::Source]) -> ExitCode {
    let args = match parse(args) {
        Ok(a) => a,
        Err(e) => return crate::help::Misuse::of("update", e).exit(),
    };
    let env = |k: &str| std::env::var(k).ok();
    let installed = installed_here(&env);
    let track_file = track_path(&env);
    let track = args.channel.unwrap_or_else(|| {
        track_of(
            track_file.as_deref(),
            tiles_intent::TILES_VERSION,
            installed,
        )
    });
    // The running tiles as PATH names it, such as Homebrew's link.
    let running = crate::shell::this_tiles();
    if track == Track::Nightly
        && let Some(why) = no_nightly(installed, &running, &env)
    {
        eprintln!("tiles: {why}");
        return ExitCode::FAILURE;
    }
    // For the tests only, in no optimised build: release pages from a
    // loopback server.
    let test_host = env("TILES_RELEASES_HOST").filter(|_| cfg!(debug_assertions));
    let host = test_host.as_deref().unwrap_or(RELEASES_HOST);
    // The latest release by one read of its public page, when a path below
    // needs it before it runs anything; `None` when the read fails.
    let latest = || latest_by_page(Path::new(CURL), host, &repo(&env).ok()?).ok();
    if let Some(why) = elsewhere(&args, installed) {
        // The package's tiles that already is the latest release needs no
        // next package.
        if args.tag.is_none()
            && let Some(v) = latest()
            && Version::parse(tiles_intent::TILES_VERSION) == Some(v)
        {
            return print(Ok(vec![already(v, true)]));
        }
        eprintln!("tiles: {why}");
        return ExitCode::FAILURE;
    }
    if !args.check && installed != Installed::Cargo {
        let copies = crate::copies::here();
        if let Some(brewed) = one::homebrews(installed, bin_dir_set(&env), &running, &copies) {
            if track == Track::Nightly {
                eprintln!("tiles: {}", switch_line(&brewed, Installed::Homebrew, &env));
                return ExitCode::FAILURE;
            }
            let done = one::by_brew(&args, &brewed, &running, &env, &latest, sources);
            return print(keep_track(done, &args, track_file.as_deref()));
        }
    }
    let target = match target() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("tiles: {e}");
            return ExitCode::FAILURE;
        }
    };
    let Some(dest) = dest(&env) else {
        eprintln!("tiles: HOME is not set; set TILES_BIN_DIR to the folder that holds tiles");
        return ExitCode::FAILURE;
    };
    let on_path = |name: &str| {
        std::env::var_os("PATH").and_then(|paths| {
            std::env::split_paths(&paths)
                .map(|d| d.join(name))
                .find(|p| p.is_file())
        })
    };
    let cx = Context {
        env: &env,
        gh: on_path("gh"),
        cargo: on_path("cargo"),
        current: tiles_intent::TILES_VERSION,
        target,
        dest,
        running: std::env::current_exe().ok(),
        work: std::env::temp_dir(),
        latest: &|repo| fetch_latest_within(repo, UPDATE_DEADLINE),
        track,
        newest: &|repo| fetch_newest_within(repo, UPDATE_DEADLINE),
        release_key: release_key(),
        nightly_key: nightly_key(),
        ssh_keygen: Path::new(SSH_KEYGEN),
        curl: Path::new(CURL),
        host,
    };
    let before = [file_id(&cx.dest), file_id(&running)];
    let done = update(&args, &cx).map(|mut lines| {
        if !args.check {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let cargo = installed == Installed::Cargo;
            if let Some((kept, updated)) = kept_after(cargo, &cx.dest, &running, before, &path) {
                let rest = one::after(kept, &running, updated, &env, sources);
                if !rest.is_empty() {
                    lines = lines.into_iter().map(not_needed).collect();
                }
                lines.extend(rest);
            }
        }
        lines
    });
    print(keep_track(done, &args, track_file.as_deref()))
}

/// How to install Tiles in place on the nightly track, as `scripts/install.sh`
/// does given `nightly`.
fn nightly_install(env: &dyn Fn(&str) -> Option<String>) -> String {
    let repo = repo(env).unwrap_or_else(|_| RELEASES_REPO.to_string());
    format!("curl -fsSL {RELEASES_HOST}/{repo}/releases/latest/download/install.sh | sh -s nightly")
}

/// Why `tiles update` cannot follow nightly builds for a `tiles` Homebrew,
/// cargo or the package keeps, which install releases only, with how to
/// switch to one installed in place; `None` for a `tiles` installed in
/// place.
fn no_nightly(
    installed: Installed,
    running: &Path,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    (installed != Installed::InPlace).then(|| switch_line(running, installed, env))
}

/// That `kept`, the `tiles` Homebrew, cargo or the package keeps, follows
/// releases only, and the commands that take it off `PATH` and install a
/// nightly build in place, or keep it on releases.
fn switch_line(kept: &Path, installed: Installed, env: &dyn Fn(&str) -> Option<String>) -> String {
    let shown = sanitize::line(&kept.display().to_string(), 200);
    let (who, off) = match installed {
        Installed::Homebrew => ("Homebrew", "brew uninstall tileshq/tap/tiles".to_string()),
        Installed::Cargo => (
            "cargo",
            cargo_root_in(kept, env).map_or_else(
                || format!("cargo uninstall {CARGO_PACKAGE}"),
                |root| cargo_uninstall(&root),
            ),
        ),
        Installed::Package | Installed::InPlace => (
            "the Tiles package",
            format!(
                "sudo rm {PACKAGE_BIN} && sudo rm -r /usr/local/share/tiles && sudo pkgutil --forget io.github.tileshq.tiles"
            ),
        ),
    };
    format!(
        "{who} keeps this machine's tiles, {shown}, and installs releases only, so tiles update cannot follow nightly builds with it. To follow them, run {off}, then {}; to stay on releases, run tiles update --channel stable",
        nightly_install(env)
    )
}

/// `done`, with a line on the track once a `tiles update --channel` that
/// changes something succeeds: `nightly` written to the track file at
/// `path`, or the file removed for `stable`. A track that cannot be kept
/// is said, not failed: the update itself is done.
fn keep_track(
    done: Result<Vec<String>, String>,
    args: &Args,
    path: Option<&Path>,
) -> Result<Vec<String>, String> {
    let mut lines = done?;
    let Some(track) = args.channel.filter(|_| !args.check) else {
        return Ok(lines);
    };
    let shown = |p: &Path| sanitize::line(&p.display().to_string(), 200);
    match (path, track) {
        (None, Track::Stable) => {}
        (None, Track::Nightly) => lines.push(format!(
            "there is no HOME or {ENV_STATE_DIR} to keep the track in, so tiles update follows nightly builds only while this tiles is one"
        )),
        (Some(p), Track::Nightly) => match write_track(p) {
            Ok(false) => {}
            Ok(true) => lines.push(
                "tiles update follows nightly builds from now on; tiles update --channel stable goes back to releases".into(),
            ),
            Err(e) => lines.push(format!(
                "cannot write {}: {e}, so tiles update follows nightly builds only while this tiles is one",
                shown(p)
            )),
        },
        (Some(p), Track::Stable) => match remove_track(p) {
            Ok(false) => {}
            Ok(true) => lines.push("tiles update follows releases again".into()),
            Err(e) => lines.push(format!(
                "cannot remove {}: {e}, so tiles update still follows nightly builds; remove it by hand",
                shown(p)
            )),
        },
    }
    Ok(lines)
}

/// Prints `tiles update`'s lines, or why it failed, and returns its exit
/// code.
fn print(done: Result<Vec<String>, String>) -> ExitCode {
    match done {
        Ok(lines) => {
            for l in lines {
                println!("{}", sanitize::line(&l, 600));
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            for (i, l) in e.lines().enumerate() {
                let prefix = if i == 0 { "tiles: " } else { "" };
                let indent = &l[..l.len() - l.trim_start_matches(' ').len()];
                eprintln!("{prefix}{indent}{}", sanitize::line(l, 600));
            }
            ExitCode::FAILURE
        }
    }
}

/// The check's memory: when it last ran and the newest release it saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct State {
    /// Seconds since the epoch of the last check.
    pub checked: Option<u64>,
    /// The newest release seen.
    pub latest: Option<Version>,
}

/// The state file: `$TILES_STATE_DIR/update-check.json`, else
/// `$XDG_STATE_HOME/tiles/` or `~/.local/state/tiles/`. Never in the card
/// cache, which `tiles cache clear` empties.
#[must_use]
pub fn state_path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = set(ENV_STATE_DIR)
        .or_else(|| set("XDG_STATE_HOME").map(|d| d.join("tiles")))
        .or_else(|| set("HOME").map(|h| h.join(".local/state/tiles")))?;
    Some(dir.join(STATE_FILE))
}

/// The track file, `update-track` beside [`state_path`]'s file. Never in
/// the card cache, which `tiles cache clear` empties.
#[must_use]
pub fn track_path(env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    Some(state_path(env)?.with_file_name(TRACK_FILE))
}

/// Whether the track file at `path` holds the word `nightly`; a missing,
/// unreadable or other file means releases.
#[must_use]
pub fn reads_nightly(path: &Path) -> bool {
    read_capped(path, MAX_TRACK_BYTES).is_ok_and(|b| b.trim_ascii() == b"nightly")
}

/// The track `tiles update` follows by default: nightly builds for a
/// `tiles` installed in place that is a nightly build, or whose track file
/// at `file` says `nightly` ([`reads_nightly`]); else releases, always so
/// for a `tiles` Homebrew, cargo or the package keeps, which install
/// releases only.
#[must_use]
pub fn track_of(file: Option<&Path>, current: &str, installed: Installed) -> Track {
    let nightly = installed == Installed::InPlace
        && (Version::parse_release(current).is_some_and(Version::is_nightly)
            || file.is_some_and(reads_nightly));
    if nightly {
        Track::Nightly
    } else {
        Track::Stable
    }
}

/// [`track_of`] for the `tiles` running now.
#[must_use]
pub fn track_here(env: &dyn Fn(&str) -> Option<String>) -> Track {
    track_of(
        track_path(env).as_deref(),
        tiles_intent::TILES_VERSION,
        installed_here(env),
    )
}

/// Writes `nightly` to the track file at `path`, owner-only, through a
/// fresh temporary file renamed over, as [`write_state`] does; `Ok(false)`
/// when it already says so.
fn write_track(path: &Path) -> Result<bool, String> {
    if reads_nightly(path) {
        return Ok(false);
    }
    write_owner_only(path, b"nightly\n").map(|()| true)
}

/// Removes the track file at `path`; `Ok(false)` when there was none.
fn remove_track(path: &Path) -> Result<bool, String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

/// The state in `path`; empty when it is missing or unreadable.
#[must_use]
pub fn read_state(path: &Path) -> State {
    let Ok(bytes) = read_capped(path, MAX_STATE_BYTES) else {
        return State::default();
    };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
        return State::default();
    };
    State {
        checked: json.get("checked").and_then(serde_json::Value::as_u64),
        latest: json
            .get("latest")
            .and_then(serde_json::Value::as_str)
            .and_then(Version::parse_release),
    }
}

/// Writes `state` owner-only through a fresh temporary file, renamed over,
/// so a planted symlink is replaced, never followed.
fn write_state(path: &Path, state: &State) -> Result<(), String> {
    let json = serde_json::json!({
        "checked": state.checked,
        "latest": state.latest.map(|v| v.to_string()),
    });
    write_owner_only(path, json.to_string().as_bytes())
}

/// Writes `bytes` to `path` owner-only through a fresh temporary file
/// beside it, renamed over, so a planted symlink is replaced, never
/// followed; its folder is made owner-only when missing.
fn write_owner_only(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let dir = path.parent().ok_or("no state directory")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| e.to_string())?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = dir.join(format!(
        ".{name}.{}.{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::Relaxed)
    ));
    let written = fs::File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(bytes))
        .and_then(|()| fs::rename(&tmp, path));
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

/// Whether the daily check is on: [`ENV_CHECK`] is unset or anything but
/// `off`, `0`, `false` or `no`, in any case.
#[must_use]
pub fn enabled(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(ENV_CHECK).is_none_or(|v| {
        !["off", "0", "false", "no"]
            .iter()
            .any(|off| v.trim().eq_ignore_ascii_case(off))
    })
}

/// Whether a day has passed since the last check, or the clock went back.
#[must_use]
pub fn due(state: &State, now: u64) -> bool {
    state
        .checked
        .is_none_or(|t| now < t || now - t >= CHECK_EVERY)
}

/// The URL of the releases location's latest-release metadata.
#[must_use]
pub fn metadata_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases/latest")
}

/// The URL of the list of the releases location's newest releases, which
/// the nightly track reads; the API lists published releases, prereleases
/// included, and never a draft to an anonymous `GET`.
#[must_use]
pub fn list_url(repo: &str) -> String {
    format!("https://api.github.com/repos/{repo}/releases?per_page={LISTED}")
}

/// The latest release of `repo`, by one anonymous `GET` of its metadata
/// with `tiles/<version>` as the user agent and no other identifying
/// header, within [`CHECK_DEADLINE`].
///
/// # Errors
///
/// What failed, in a few words.
pub fn fetch_latest(repo: &str) -> Result<Version, String> {
    fetch_latest_within(repo, CHECK_DEADLINE)
}

/// The longest `tiles update --check` waits for the latest release, which
/// a person asked for.
const UPDATE_DEADLINE: Duration = Duration::from_secs(15);

/// The newest build of `repo` on the nightly track, a nightly build or a
/// newer release, by one anonymous `GET` of its list of newest releases
/// ([`list_url`], [`latest_from_list`]), as [`fetch_latest`] reads.
///
/// # Errors
///
/// What failed, in a few words.
pub fn fetch_newest(repo: &str) -> Result<Version, String> {
    fetch_newest_within(repo, CHECK_DEADLINE)
}

/// What the daily check reads on `track`: [`fetch_latest`] or
/// [`fetch_newest`].
#[must_use]
pub fn fetch_on(track: Track) -> fn(&str) -> Result<Version, String> {
    match track {
        Track::Stable => fetch_latest,
        Track::Nightly => fetch_newest,
    }
}

/// [`fetch_newest`] within `deadline`.
fn fetch_newest_within(repo: &str, deadline: Duration) -> Result<Version, String> {
    let body = get(&list_url(repo), MAX_LIST_BYTES, deadline)?;
    latest_from_list(&body).ok_or_else(|| "the list names no release or nightly build".into())
}

/// [`fetch_latest`] within `deadline`.
fn fetch_latest_within(repo: &str, deadline: Duration) -> Result<Version, String> {
    let body = get(&metadata_url(repo), MAX_METADATA_BYTES, deadline)?;
    latest_from_metadata(&body).ok_or_else(|| "the metadata names no vX.Y.Z tag".into())
}

/// The body of one anonymous `GET` of `url`, at most `cap` bytes, with
/// `tiles/<version>` as the user agent and no other identifying header,
/// within `deadline`.
fn get(url: &str, cap: u64, deadline: Duration) -> Result<Vec<u8>, String> {
    let client = tiles_net::Client::new(&format!("tiles/{}", tiles_intent::TILES_VERSION), false);
    let reply = client
        .send(
            &tiles_net::Request {
                endpoint: (),
                url,
                headers: &[],
                body: None,
                cap,
                poll_status: None,
            },
            Instant::now() + deadline,
        )
        .map_err(|f| match f {
            tiles_net::Failure::Status { status, .. } => format!("GitHub answered {status}"),
            tiles_net::Failure::Transport { kind, .. } => format!("the request failed ({kind:?})"),
            tiles_net::Failure::Redirect { .. } => "GitHub answered with a redirect".into(),
            tiles_net::Failure::Deadline { .. } => "GitHub did not answer in time".into(),
        })?;
    Ok(reply.body)
}

/// The state after the daily check, which runs when it is on, this is a
/// release build, a day has passed and the state file can be written; the
/// timestamp is written first, so a check that dies still counts. Any
/// failure keeps the newest release seen before. `None` when the check is
/// off, [`ENV_REPO`] is not `<owner>/<repo>`, or there is nowhere to keep
/// its state.
#[must_use]
pub fn refresh(
    env: &dyn Fn(&str) -> Option<String>,
    current: &str,
    now: u64,
    fetch: &dyn Fn(&str) -> Result<Version, String>,
) -> Option<State> {
    if !enabled(env) || Version::parse_release(current).is_none_or(Version::is_development) {
        return None;
    }
    let repo = repo(env).ok()?;
    let path = state_path(env)?;
    let mut state = read_state(&path);
    if due(&state, now) {
        state.checked = Some(now);
        write_state(&path, &state).ok()?;
        if let Ok(latest) = fetch(&repo) {
            state.latest = Some(latest);
            let _ = write_state(&path, &state);
        }
    }
    Some(state)
}

/// The launch notice, when the newest build seen on `track` is newer than
/// `current`, for a `tiles` installed as `installed`. On the stable track a
/// nightly build seen, left from a check on the nightly track, is passed
/// over.
#[must_use]
pub fn notice(current: &str, state: &State, installed: Installed, track: Track) -> Option<String> {
    let current = Version::parse_release(current)?;
    let latest = state
        .latest
        .filter(|l| *l > current && (track == Track::Nightly || !l.is_nightly()))?;
    Some(available(latest, installed))
}

/// Seconds since the epoch now.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The daily check run in a thread, for `tiles run` to read before the
/// harness starts: the notice, or `None` when there is none or the check
/// did not finish within [`CHECK_DEADLINE`] and a little more.
pub struct Pending(std::sync::mpsc::Receiver<Option<String>>, Instant);

impl Pending {
    /// Starts the check.
    #[must_use]
    pub fn start() -> Self {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let env = |k: &str| std::env::var(k).ok();
            let current = tiles_intent::TILES_VERSION;
            let track = track_here(&env);
            let state = refresh(&env, current, now(), &fetch_on(track));
            let installed = installed_here(&env);
            let _ = send.send(state.and_then(|s| notice(current, &s, installed, track)));
        });
        Self(receive, Instant::now())
    }

    /// The notice, waiting at most until the check's deadline.
    #[must_use]
    pub fn notice(self) -> Option<String> {
        let wait = (CHECK_DEADLINE + Duration::from_millis(250)).saturating_sub(self.1.elapsed());
        self.0.recv_timeout(wait).ok().flatten()
    }

    /// The notice if the check has already finished, without waiting; a
    /// check still running keeps going and saves what it finds for the
    /// next launch.
    #[must_use]
    pub fn ready(self) -> Option<String> {
        self.0.try_recv().ok().flatten()
    }
}

/// `tiles doctor`'s line on the check: the setting as read, how long
/// before `now` it last ran, and the track `tiles update` follows.
#[must_use]
pub fn doctor_line(
    env: &dyn Fn(&str) -> Option<String>,
    current: &str,
    state: Option<&State>,
    now: u64,
    track: Track,
) -> String {
    let repo = match repo(env) {
        Ok(r) => r,
        Err(e) => return format!("update check: {e}, so it does not run"),
    };
    let back = match track {
        Track::Stable => "",
        Track::Nightly => " (tiles update --channel stable goes back to releases)",
    };
    format!(
        "{}; track: {}{back}",
        check_said(env, current, state, now, &repo, track),
        track.name()
    )
}

/// [`doctor_line`] before its track.
fn check_said(
    env: &dyn Fn(&str) -> Option<String>,
    current: &str,
    state: Option<&State>,
    now: u64,
    repo: &str,
    track: Track,
) -> String {
    let setting = env(ENV_CHECK).map_or_else(
        || format!("{ENV_CHECK} unset"),
        |v| format!("{ENV_CHECK}={}", sanitize::line(&v, 40)),
    );
    if !enabled(env) {
        return format!(
            "update check: off ({setting}); tiles update still installs a release from {repo}"
        );
    }
    let on = format!("on ({setting}; off, 0, false or no turns it off)");
    if Version::parse_release(current).is_none_or(Version::is_development) {
        return format!(
            "update check: none for a build that carries no release tag ({})",
            sanitize::line(current, 40)
        );
    }
    let Some(state) = state else {
        return format!(
            "update check: {on}, but there is no HOME or {ENV_STATE_DIR} to keep its timestamp in, so it does not run"
        );
    };
    let seen = state
        .latest
        .filter(|v| track == Track::Nightly || !v.is_nightly())
        .map_or_else(|| "none yet".to_string(), |v| format!("v{v}"));
    let (asks, what) = match track {
        Track::Stable => ("latest release", "latest release"),
        Track::Nightly => ("newest builds", "newest build"),
    };
    match state.checked {
        None => format!(
            "update check: {on}, not run yet; at most once a day it asks api.github.com for {repo}'s {asks}"
        ),
        Some(t) => format!(
            "update check: {on}, last run {}, {what} of {repo} seen {seen}",
            ago(t, now)
        ),
    }
}

/// How long before `now` the time `then` was: minutes under an hour, hours
/// under a day, else days.
fn ago(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    if secs < 3_600 {
        format!("{} min ago", secs / 60)
    } else if secs < 86_400 {
        format!("{} h ago", secs / 3_600)
    } else {
        format!("{} d ago", secs / 86_400)
    }
}

#[cfg(test)]
mod tests;
