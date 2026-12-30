//! The one `tiles` that `tiles update` leaves on `PATH` (ADR-178).
//!
//! Homebrew keeps the `tiles` it installed, so when Homebrew has Tiles,
//! running or later on `PATH`, `tiles update` runs `brew upgrade
//! tileshq/tap/tiles` in this terminal instead of writing a copy beside
//! it: unless Homebrew's `tiles` already is the latest release, and then
//! with Homebrew's own auto-update off once Tiles' tap alone is up to
//! date ([`brew_upgrade`]). Otherwise it updates the `tiles` in its own
//! folder in place. Then
//! each other `tiles` on `PATH` at a place Tiles' own install writes,
//! `$TILES_BIN_DIR/tiles` or `~/.local/bin/tiles`, that is the user's file
//! and answers `--version` as a `tiles`, is renamed `tiles-<version>-old`
//! beside itself, once the kept one is on `PATH` to run in its place ([`crate::copies::Other::move_aside`]): never deleted,
//! never Homebrew's link, never a file Tiles did not put there, never one
//! newer than Homebrew's when Homebrew's tap is behind the release. Any other
//! copy is named with the command that moves it. The last line says which
//! `tiles` a terminal runs. Then the shell scripts follow the kept one, and
//! its own `tiles setup --auto` sets every coding tool and shell on this
//! machine up with it, asking nothing (ADR-185). With nothing to install,
//! only a coding tool found since, that Tiles is not set up for, is set up,
//! by `tiles setup --auto --tools`, which adds no line to a startup file;
//! with none, no setup runs.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use tiles_mcp::source::Source;
use tiles_term::sanitize;

use super::{Args, BREW_UPGRADE, Installed, Version, in_cellar};
use crate::copies::{self, Copies, Other, Place};

/// The longest the `git pull` in Tiles' tap may take ([`tap_updated`]):
/// past it, the pull and every process it started, such as an `ssh` that
/// waits for a passphrase or a stalled download, are stopped, and `brew
/// upgrade` runs as it always does.
const TAP_PULL: Duration = Duration::from_secs(60);
/// How long a pull stopped at [`TAP_PULL`] has to end on `SIGTERM`, so
/// `git` can remove its lock files, before it is killed.
const TAP_PULL_GRACE: Duration = Duration::from_secs(2);
/// The `ssh` the tap pull runs when the user names none: one that fails at
/// once where it would ask for a passphrase or a host key, rather than
/// wait out [`TAP_PULL`].
const TAP_SSH: &str = "ssh -o BatchMode=yes";

/// `p` in a line, cleaned.
fn shown(p: &Path) -> String {
    sanitize::line(&p.display().to_string(), 300)
}

/// Whether `p`, with every link resolved, is a file in Homebrew's Cellar.
pub(crate) fn brewed(p: &Path) -> bool {
    fs::canonicalize(p).is_ok_and(|real| in_cellar(&real))
}

/// The `tiles` Homebrew keeps, as `PATH` names it, which `tiles update`
/// upgrades with `brew`: `running` when it is Homebrew's, else the first
/// other copy on `PATH` that is. `None` with `TILES_BIN_DIR` set, which
/// names where to update in place.
#[must_use]
pub(super) fn homebrews(
    installed: Installed,
    bin_dir_set: bool,
    running: &Path,
    copies: &Copies,
) -> Option<PathBuf> {
    if bin_dir_set {
        return None;
    }
    if installed == Installed::Homebrew {
        return Some(running.to_path_buf());
    }
    copies
        .others
        .iter()
        .find(|o| brewed(&o.path))
        .map(|o| o.path.clone())
}

/// Whether `p` is a file the user can run.
fn runs(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The `brew` that keeps `brewed`: the one in the prefix its Cellar is in
/// (`<prefix>/Cellar/tiles/<version>/bin/tiles`), never another Homebrew's.
#[must_use]
pub(super) fn brew_for(brewed: &Path) -> Option<PathBuf> {
    fs::canonicalize(brewed)
        .ok()?
        .ancestors()
        .nth(5)
        .map(|p| p.join("bin/brew"))
        .filter(|b| runs(b))
}

/// The places Tiles' own install writes `tiles`: `$TILES_BIN_DIR/tiles`
/// and `~/.local/bin/tiles`, as `scripts/install.sh` and `tiles update`
/// name them.
#[must_use]
pub(super) fn own_places(env: &dyn Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    let set = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("TILES_BIN_DIR")
        .map(|d| d.join("tiles"))
        .into_iter()
        .chain(set("HOME").map(|h| h.join(".local/bin/tiles")))
        .collect()
}

/// What [`settle`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Settled {
    /// One line per other copy, then the one a terminal runs.
    pub lines: Vec<String>,
    /// The copies moved aside, by the paths they had.
    pub moved: Vec<PathBuf>,
    /// Whether the kept one, Homebrew's, is behind a copy of Tiles' own
    /// that stays ([`ahead`]).
    pub behind: bool,
}

/// Whether `o` is a copy `tiles update` moves aside once `kept` is
/// current: at one of `own`, the user's, answering `--version` as a
/// `tiles`, and neither Homebrew's nor cargo's.
fn ours(o: &Other, own: &[PathBuf]) -> bool {
    own.contains(&o.path)
        && o.yours
        && o.version.is_some()
        && !brewed(&o.path)
        && super::cargo_root(&o.path).is_none()
}

/// Whether `o`, [`ours`], reads a newer version than `kept`, Homebrew's,
/// at `version`, a release: Homebrew's tap is behind the release, so `o`
/// stays.
fn ahead(o: &Other, own: &[PathBuf], kept: &Path, version: &str) -> bool {
    let release = Version::parse_release(version).filter(|v| !v.is_development());
    ours(o, own)
        && brewed(kept)
        && release.is_some_and(|k| o.version.as_deref().and_then(Version::parse_release) > Some(k))
}

/// `kept`'s version, as `ask` reads it, and every `tiles` on `path`
/// against it.
fn beside(
    kept: &Path,
    path: &OsStr,
    uid: u32,
    ask: &dyn Fn(&Path) -> Option<String>,
) -> (String, Copies) {
    let version = ask(kept)
        .as_deref()
        .and_then(copies::named)
        .unwrap_or_else(|| "0.0.0".into());
    let found = copies::find(path, kept, &version, uid, ask);
    (version, found)
}

/// Whether [`settle`] moves `o`, another `tiles` in `found`, beside the
/// kept one at `version`: only when the kept one is on `PATH`, so a
/// terminal runs it once `o` is gone, and `o` is [`ours`] and not
/// [`ahead`] of it.
fn moves(found: &Copies, version: &str, o: &Other, own: &[PathBuf]) -> bool {
    found.on_path && ours(o, own) && !ahead(o, own, &found.this, version)
}

/// The `tiles` a terminal keeps running when the kept one, `found.this`,
/// is not on `PATH`: the first on `PATH`, which nothing should move.
fn stays(found: &Copies) -> Option<&Path> {
    (!found.on_path)
        .then(|| found.runs())
        .flatten()
        .map(|(p, _)| p)
}

/// The other copies on `path` that [`settle`] would leave beside `kept`,
/// each to be moved by hand: never the one a terminal runs while `kept`
/// is not on `PATH`, nor one [`ahead`] of it, so moving them all leaves
/// one once `kept` is level. With `kept`, Homebrew's, when a copy is
/// [`ahead`] of it: Homebrew's tap is behind the release.
#[must_use]
pub(super) fn left(
    kept: &Path,
    path: &OsStr,
    own: &[PathBuf],
    uid: u32,
    ask: &dyn Fn(&Path) -> Option<String>,
) -> (Vec<Other>, Option<PathBuf>) {
    let (version, found) = beside(kept, path, uid, ask);
    let stays = stays(&found);
    let behind = found
        .others
        .iter()
        .any(|o| ahead(o, own, kept, &version))
        .then(|| kept.to_path_buf());
    let left = found
        .others
        .iter()
        .filter(|o| {
            !moves(&found, &version, o, own)
                && !ahead(o, own, kept, &version)
                && Some(o.path.as_path()) != stays
        })
        .cloned()
        .collect();
    (left, behind)
}

/// Leaves `kept`, a `tiles` on `PATH` as `PATH` names it, the one on
/// `path`: each other copy [`moves`] says is Tiles' own is moved aside,
/// and each other is named with how to move it. `uid` is the user running
/// this and `ask` asks a copy its `--version`. No line when `kept` is the
/// only `tiles` on `path`.
#[must_use]
pub(super) fn settle(
    kept: &Path,
    path: &OsStr,
    own: &[PathBuf],
    uid: u32,
    ask: &dyn Fn(&Path) -> Option<String>,
) -> Settled {
    let (version, found) = beside(kept, path, uid, ask);
    let mut out = Settled::default();
    if found.others.is_empty() {
        return out;
    }
    let stays = stays(&found);
    let mut left: Vec<&Other> = Vec::new();
    for o in &found.others {
        let what = format!(
            "{}, {}",
            shown(&o.path),
            o.version.as_deref().map_or_else(
                || "which printed no version".into(),
                |v| format!("version {v}")
            )
        );
        if ahead(o, own, kept, &version) {
            out.behind = true;
            out.lines.push(format!(
                "the other tiles, {what}, is left: Homebrew's tiles, {}, version {version}, is behind it; {BREW_UPGRADE} brings it level once Homebrew's tap has that release",
                shown(kept)
            ));
        } else if Some(o.path.as_path()) == stays {
        } else if moves(&found, &version, o, own) {
            match o.move_aside() {
                Ok(to) => {
                    out.lines.push(format!(
                        "moved the other tiles, {what}, aside to {}",
                        shown(&to)
                    ));
                    out.moved.push(o.path.clone());
                    continue;
                }
                Err(e) => out.lines.push(format!(
                    "cannot move the other tiles, {what}, aside: {}; {}",
                    sanitize::line(&e, 200),
                    o.mv()
                        .map_or_else(|| "move or remove it".into(), |mv| format!("run: {mv}"))
                )),
            }
        } else if brewed(&o.path) {
            out.lines.push(format!(
                "another tiles is on PATH, {what}, from Homebrew; brew uninstall tileshq/tap/tiles removes it"
            ));
        } else if let Some(root) = super::cargo_root(&o.path) {
            out.lines.push(format!(
                "another tiles is on PATH, {what}, from cargo; {} removes it",
                super::cargo_uninstall(&root)
            ));
        } else {
            let why: String = if !o.yours {
                "it is not yours".into()
            } else if !own.contains(&o.path) {
                "Tiles did not put it there".into()
            } else if o.version.is_none() {
                "it does not say it is a tiles".into()
            } else {
                format!("{} is not on PATH", shown(kept))
            };
            out.lines.push(format!(
                "another tiles is on PATH, {what}; {why}, so it is left: {}",
                o.mv().unwrap_or_else(|| "move or remove it".into())
            ));
        }
        left.push(o);
    }
    let first = left
        .iter()
        .find(|o| matches!(o.place, Place::Ahead | Place::Only));
    out.lines.push(match first {
        Some(o) if ahead(o, own, kept, &version) => format!(
            "a terminal runs {}, version {}",
            shown(&o.path),
            o.version.as_deref().unwrap_or_default()
        ),
        Some(o) if !found.on_path => format!(
            "a terminal runs {}, not {}, which is not on PATH",
            shown(&o.path),
            shown(kept)
        ),
        Some(o) => format!(
            "a terminal runs {}, not {}, until that one is moved",
            shown(&o.path),
            shown(kept)
        ),
        None => format!("a terminal runs {}, version {version}", shown(kept)),
    });
    if !out.moved.is_empty() {
        out.lines.push(
            "open a new terminal tab, or run hash -r, so the shell forgets the old one".into(),
        );
    }
    out
}

/// After `kept` is current and the other copies settled: Tiles' shell
/// scripts follow `kept` ([`crate::shell::follow`]), then, when `updated`
/// says the update changed `kept`, moved a copy aside or ran from another
/// `tiles` ([`after`]), `kept`'s own `tiles setup --auto` sets
/// every coding tool and shell on this machine up with it, asking nothing
/// and reading nothing from standard input, and its line comes last
/// ([`set_up_with`], ADR-185). Otherwise, only when
/// [`crate::setup::unset`] finds a coding tool on `PATH` that Tiles is not
/// set up for, which reads files and starts no coding tool, `kept`'s
/// `tiles setup --auto --tools` sets the coding tools up and leaves the
/// startup files as they are, so shell lines the user took out stay out.
fn rewire(
    kept: &Path,
    updated: bool,
    env: &dyn Fn(&str) -> Option<String>,
    path: &OsStr,
    sources: &[&dyn Source],
) -> Vec<String> {
    let Some(dirs) = crate::install::Dirs::from_env(env) else {
        return Vec::new();
    };
    let places = crate::shell::Places::new(&dirs, env);
    let mut out = Vec::new();
    match crate::shell::follow(&places, kept, path) {
        Ok(rewritten) => {
            for (p, moved) in rewritten {
                out.push(if moved {
                    format!("pointed {} at {}", shown(&p), shown(kept))
                } else {
                    format!("updated {} so new terminals find tiles", shown(&p))
                });
            }
        }
        Err(e) => out.push(format!(
            "{e}; run tiles setup to point the shell at the new tiles"
        )),
    }
    if updated {
        out.extend(set_up_with(kept, false));
    } else if !crate::setup::unset(&dirs, sources).is_empty() {
        out.extend(set_up_with(kept, true));
    }
    out
}

/// What `kept setup --auto` prints, run with nothing on standard input, so
/// it asks nothing: one line of what it set up, after a line for each step
/// it left to the person. A `kept` from before `--auto`, which refuses it
/// as a usage error (status 2), runs `tiles setup --yes` instead. With
/// `tools`, `kept setup --auto --tools`, and nothing at all from a `kept`
/// that refuses it, as `--yes` would add the shell lines.
pub(super) fn set_up_with(kept: &Path, tools: bool) -> Vec<String> {
    let run = |args: &[&str]| Command::new(kept).args(args).stdin(Stdio::null()).output();
    let ran = match run(if tools {
        &["setup", "--auto", "--tools"]
    } else {
        &["setup", "--auto"]
    }) {
        Ok(o) if o.status.code() == Some(2) && tools => return Vec::new(),
        Ok(o) if o.status.code() == Some(2) => run(&["setup", "--yes"]),
        ran => ran,
    };
    match ran {
        Ok(o) => {
            let mut out: Vec<String> = String::from_utf8_lossy(&o.stdout)
                .lines()
                .chain(String::from_utf8_lossy(&o.stderr).lines())
                .filter(|l| !l.trim().is_empty())
                .map(str::to_string)
                .collect();
            if out.is_empty() && !o.status.success() {
                out.push(format!(
                    "{} setup did not finish; run it to set your coding tools up with this tiles",
                    shown(kept)
                ));
            }
            out
        }
        Err(e) => vec![format!(
            "cannot run {} setup: {e}; run it to set your coding tools up with this tiles",
            shown(kept)
        )],
    }
}

/// [`settle`] and [`rewire`] on this machine once `kept` is current, where
/// `running` is the `tiles` that ran `tiles update`, as `path`, the
/// `PATH`, names it, and `updated` says the update changed `kept`.
/// [`rewire`] sets up with `kept` too when a copy was moved aside or
/// `running` is another file, as a coding tool may be set up with that
/// one. Nothing when `kept` does not run, and no [`rewire`] when `kept`,
/// Homebrew's, is behind a copy of Tiles' own that stays. `kept`, which
/// the update may just have installed, is given as long to say its version
/// as a new `tiles` is ([`super::NEW_PATIENCE`]), so a slow first launch
/// is not read as version 0.0.0.
pub(super) fn after(
    kept: &Path,
    running: &Path,
    updated: bool,
    env: &dyn Fn(&str) -> Option<String>,
    path: &OsStr,
    sources: &[&dyn Source],
) -> Vec<String> {
    if !runs(kept) {
        return Vec::new();
    }
    let settled = settle(
        kept,
        path,
        &own_places(env),
        rustix::process::geteuid().as_raw(),
        &|p| {
            let patience = if p == kept {
                super::NEW_PATIENCE
            } else {
                copies::PATIENCE
            };
            crate::opencode::ask_with(p, &["--version"], patience)
        },
    );
    if settled.behind {
        return settled.lines;
    }
    // The tiles that ran, when it is another file than the one kept.
    let id = |p: &Path| {
        use std::os::unix::fs::MetadataExt as _;
        fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
    };
    let other = running != kept && (id(running).is_none() || id(running) != id(kept));
    let changed = updated || other || !settled.moved.is_empty();
    let mut out = settled.lines;
    out.extend(rewire(kept, changed, env, path, sources));
    out
}

/// Whether Tiles' tap in the Homebrew of `brew` was brought up to date:
/// `git pull --ff-only` in that one clone, `<repository>/Library/Taps/
/// tileshq/homebrew-tap`, fetches its own remote and fast-forwards, and
/// touches no other tap, no Homebrew file and no formula list. A clone
/// with a commit of the user's own, no network or no `git` leaves the tap
/// as it was and answers `false`, as does a pull that takes longer than
/// `within` ([`pulled`]). `git` is the `git` to run; `env` reads the
/// environment.
fn tap_updated(
    brew: &Path,
    git: &Path,
    within: Duration,
    env: &dyn Fn(&str) -> Option<String>,
) -> bool {
    let Some(repository) = Command::new(brew)
        .arg("--repository")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|r| r.starts_with('/'))
    else {
        return false;
    };
    let tap = Path::new(&repository).join("Library/Taps/tileshq/homebrew-tap");
    tap.join(".git").is_dir() && pulled(git, &tap, within, env)
}

/// The `GIT_SSH_COMMAND` the pull in `tap` runs with: the user's own, read
/// by `env`; none when the tap's git config names a `core.sshCommand` or
/// `env` has a `GIT_SSH`, which git runs in that order; else [`TAP_SSH`].
fn tap_ssh(git: &Path, tap: &Path, env: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    env("GIT_SSH_COMMAND").or_else(|| {
        if env("GIT_SSH").is_some() {
            return None;
        }
        let named = Command::new(git)
            .arg("-C")
            .arg(tap)
            .args(["config", "--get", "core.sshCommand"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        (!named).then(|| TAP_SSH.to_string())
    })
}

/// Whether `git pull --ff-only` in `tap` succeeded within `within`. The
/// pull runs with [`tap_ssh`]'s `GIT_SSH_COMMAND`, in a process group of
/// its own, so an `ssh` it starts cannot read the terminal, and past
/// `within` the whole group is stopped ([`stop_pull`]) and the answer is
/// `false`. A `SIGINT`, `SIGTERM` or `SIGHUP` while it runs, which the
/// terminal sends to this process alone, stops the group the same way and
/// exits as the signal would, 128 plus its number, unless this process
/// ignored it on entry ([`ignored_signals`]), as under `nohup`: such a
/// signal gets no handler and stays ignored during and after the pull, and
/// for what this process starts next. After the pull the others terminate
/// as their default does: signal-hook keeps its handler installed once the
/// flag is unregistered, and the `register_conditional_default` action,
/// armed once the pull ends, stays to run that default.
fn pulled(git: &Path, tap: &Path, within: Duration, env: &dyn Fn(&str) -> Option<String>) -> bool {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    use std::os::unix::process::CommandExt as _;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    let caught = Arc::new(AtomicUsize::new(0));
    let after = Arc::new(AtomicBool::new(false));
    let ignored = ignored_signals();
    let flags: Vec<_> = [SIGINT, SIGTERM, SIGHUP]
        .into_iter()
        .filter(|&signal| u32::try_from(signal - 1).is_ok_and(|bit| (ignored >> bit) & 1 == 0))
        .filter_map(|signal| {
            let value = usize::try_from(signal).ok()?;
            signal_hook::flag::register_conditional_default(signal, Arc::clone(&after)).ok()?;
            signal_hook::flag::register_usize(signal, Arc::clone(&caught), value).ok()
        })
        .collect();
    let mut pull = Command::new(git);
    match tap_ssh(git, tap, env) {
        Some(ssh) => pull.env("GIT_SSH_COMMAND", ssh),
        None => pull.env_remove("GIT_SSH_COMMAND"),
    };
    let done = match pull
        .arg("-C")
        .arg(tap)
        .args(["pull", "--quiet", "--ff-only", "--no-rebase"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
    {
        Ok(mut child) => {
            let start = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) if start.elapsed() < within && caught.load(Ordering::SeqCst) == 0 => {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    _ => {
                        stop_pull(&mut child);
                        break false;
                    }
                }
            }
        }
        Err(_) => false,
    };
    after.store(true, Ordering::SeqCst);
    for id in flags {
        signal_hook::low_level::unregister(id);
    }
    match caught.load(Ordering::SeqCst) {
        0 => done,
        signal => std::process::exit(128 + i32::try_from(signal).unwrap_or(0)),
    }
}

/// The signals this process ignores, bit `n - 1` for signal `n`, as `ps -o
/// ignored=` prints them on macOS and Linux alike; none when `ps` cannot
/// say.
fn ignored_signals() -> u64 {
    Command::new("/bin/ps")
        .args(["-o", "ignored=", "-p"])
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| u64::from_str_radix(String::from_utf8_lossy(&o.stdout).trim(), 16).ok())
        .unwrap_or(0)
}

/// Stops the pull `child`, the leader of its own process group: the whole
/// group is sent `SIGTERM`, so `git` removes its lock files, then
/// `SIGKILL` once `git` ended or [`TAP_PULL_GRACE`] passed, and `git` is
/// reaped.
fn stop_pull(child: &mut std::process::Child) {
    use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
    let group = Pid::from_child(child);
    let _ = kill_process_group(group, Signal::TERM);
    // A process stopped for reading the terminal ends on SIGTERM only once
    // it runs again.
    let _ = kill_process_group(group, Signal::CONT);
    // git is not reaped until the group is killed, so the group's id stays
    // this pull's.
    let ended = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let start = Instant::now();
    while start.elapsed() < TAP_PULL_GRACE && matches!(waitid(WaitId::Pid(group), ended), Ok(None))
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = kill_process_group(group, Signal::KILL);
    let _ = child.wait();
}

/// `brew upgrade tileshq/tap/tiles` in this terminal, with Homebrew's own
/// auto-update, which fetches every tap and Homebrew itself, off
/// (`HOMEBREW_NO_AUTO_UPDATE=1`) once [`tap_updated`] brought Tiles' tap
/// up to date; else as brew always runs it, auto-update included.
fn brew_upgrade(brew: &Path, env: &dyn Fn(&str) -> Option<String>) -> std::io::Result<ExitStatus> {
    let mut upgrade = Command::new(brew);
    upgrade.args(["upgrade", "tileshq/tap/tiles"]);
    if tap_updated(brew, Path::new("git"), TAP_PULL, env) {
        upgrade.env("HOMEBREW_NO_AUTO_UPDATE", "1");
    }
    upgrade.status()
}

/// `tiles update` for a `tiles` Homebrew keeps, `brewed`: when it already
/// is `latest()`, the latest release, no `brew` runs and [`after`] alone,
/// told nothing was installed, settles the copies and sets up a coding
/// tool found since from `sources`, one line saying there is nothing to do
/// when it changed nothing; else [`brew_upgrade`] in this terminal, then
/// [`after`], each with `path`, the `PATH`. A named release is refused:
/// Homebrew installs the latest one only.
///
/// # Errors
///
/// When a release is named, no `brew` is found, or `brew` fails.
pub(super) fn by_brew(
    args: &Args,
    brewed: &Path,
    running: &Path,
    env: &dyn Fn(&str) -> Option<String>,
    path: &OsStr,
    latest: &dyn Fn() -> Option<Version>,
    sources: &[&dyn Source],
) -> Result<Vec<String>, String> {
    if let Some(tag) = args.tag {
        return Err(format!(
            "Homebrew keeps this machine's tiles, {}, and installs only the latest release, so tiles update cannot install v{tag}; set TILES_BIN_DIR to a folder of your own to install it there",
            shown(brewed)
        ));
    }
    let ask = |patience| {
        crate::opencode::ask_with(brewed, &["--version"], patience)
            .as_deref()
            .and_then(copies::named)
    };
    if let Some(v) = latest()
        && ask(copies::PATIENCE).as_deref().and_then(Version::parse) == Some(v)
    {
        let rest = after(brewed, running, false, env, path, sources);
        let first = format!(
            "tiles at {} is already {v}, the latest release",
            shown(brewed)
        );
        if rest.is_empty() {
            return Ok(vec![format!("{first}; nothing to do")]);
        }
        let mut out = vec![format!("{first}; no brew upgrade needed")];
        out.extend(rest);
        return Ok(out);
    }
    let brew = brew_for(brewed).ok_or_else(|| {
        format!(
            "Homebrew keeps this machine's tiles, {}, but its prefix has no brew to run; run {BREW_UPGRADE}",
            shown(brewed)
        )
    })?;
    println!(
        "Homebrew keeps this machine's tiles, {}; running {BREW_UPGRADE}",
        shown(brewed)
    );
    let before = fs::canonicalize(brewed).ok();
    let status =
        brew_upgrade(&brew, env).map_err(|e| format!("cannot run {}: {e}", shown(&brew)))?;
    if !status.success() {
        return Err(format!(
            "{BREW_UPGRADE} failed ({}); nothing else was changed. Fix what brew printed above and run tiles update again, or set TILES_BIN_DIR to update a copy of your own",
            status
                .code()
                .map_or_else(|| "it was stopped".into(), |c| format!("exit {c}"))
        ));
    }
    let version = ask(super::NEW_PATIENCE).map_or_else(
        || "a version it does not say".into(),
        |v| format!("version {v}"),
    );
    let mut out = vec![format!("tiles at {} is {version}", shown(brewed))];
    // brew upgrade links a new Cellar folder when it installed a release.
    let updated = fs::canonicalize(brewed).ok() != before;
    out.extend(after(brewed, running, updated, env, path, sources));
    Ok(out)
}

#[cfg(test)]
mod tests;
