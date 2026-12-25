//! The other `tiles` on `PATH` (ADR-035). `tiles setup` and `tiles doctor`
//! name each one with the version its `--version` prints within
//! [`PATIENCE`]. A copy ahead of the running `tiles` is the one a terminal
//! runs, so when it is older, or its version cannot be read, setup offers
//! to move it aside: renamed `tiles-<version>-old` beside itself, never
//! deleted, and only when the user owns it. Without a terminal to ask,
//! setup and doctor print the `mv` command instead. One the same or newer
//! is named so and left, and so is a newer one behind the running `tiles`.
//! When the running `tiles` is not on `PATH`, the first copy that is is the
//! one a terminal runs: it is named so, with its version against this one's
//! only when both are releases, and never offered a move.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rustix::fs::{Access, access};
use tiles_term::sanitize;

use crate::update::Version;

/// The most characters in one line: enough for two paths and the words
/// around them, so an `mv` command is never cut.
pub const LONGEST: usize = 4096;

/// The longest another copy's `--version` may take.
pub const PATIENCE: Duration = Duration::from_secs(5);

/// Where another copy is on `PATH`, against the running `tiles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Before the running one; the first of these is what a terminal runs.
    Ahead,
    /// After the running one.
    Behind,
    /// On `PATH`, where the running one is not.
    Only,
}

/// Another `tiles` on `PATH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Other {
    /// Where it is, as `PATH` names it.
    pub path: PathBuf,
    /// The version its `--version` named, `None` when it named none.
    pub version: Option<String>,
    /// Its version against the running one's, `None` when either is not a
    /// release's `X.Y.Z`.
    pub against: Option<Ordering>,
    /// Where it is against the running one.
    pub place: Place,
    /// Whether the user running this owns it.
    pub yours: bool,
    /// The free name beside it it would be moved to, `None` when there is
    /// none.
    pub aside: Option<PathBuf>,
    /// Where else `PATH` names the same file ahead of the running one, as a
    /// symlink and its target do.
    pub twins: Vec<PathBuf>,
}

/// The running `tiles` and every other one on `PATH`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copies {
    /// The running `tiles`.
    pub this: PathBuf,
    /// The running one's version.
    pub current: String,
    /// The others, in `PATH` order.
    pub others: Vec<Other>,
    /// Whether the running one is on `PATH`.
    pub on_path: bool,
}

/// The version in `answer`, a `tiles --version` output such as `tiles 0.3.0`,
/// or `tiles 0.1.2 (intent schema 1)` from an earlier release: its second
/// word, when the first is `tiles` and the second is fit for a file name.
pub(crate) fn named(answer: &str) -> Option<String> {
    let line = answer.lines().find(|l| !l.trim().is_empty())?;
    let mut words = line.split_whitespace();
    if words.next()? != "tiles" {
        return None;
    }
    let v = words.next()?;
    let fits = v.len() <= 40
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_'));
    fits.then(|| v.to_string())
}

/// Whether `p` is a file the user can run.
fn runs(p: &Path) -> bool {
    p.is_file() && access(p, Access::EXEC_OK).is_ok()
}

/// The first free `tiles-<version>-old` beside `path`, then `-2` to `-9`.
fn free_name(path: &Path, version: Option<&str>) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = format!("tiles-{}-old", version.unwrap_or("unknown"));
    std::iter::once(stem.clone())
        .chain((2..10).map(|n| format!("{stem}-{n}")))
        .map(|name| dir.join(name))
        .find(|p| fs::symlink_metadata(p).is_err())
}

/// Each `tiles` in `path`, a `PATH` value, that is not `this`, which is told
/// apart by its file, so a symlink or hard link to `this` is `this`.
/// `current` is the running one's version, `uid` the user running this,
/// and `version` asks a copy its `--version`. A directory `PATH` names
/// relatively, and a file that cannot run, are skipped, as a shell skips
/// the file.
#[must_use]
pub fn find(
    path: &OsStr,
    this: &Path,
    current: &str,
    uid: u32,
    version: &dyn Fn(&Path) -> Option<String>,
) -> Copies {
    let release = |v: &str| Version::parse_release(v).filter(|v| !v.is_development());
    let running = release(current);
    let id = |p: &Path| fs::metadata(p).ok().map(|m| (m.dev(), m.ino()));
    let here = id(this);
    let mut seen = Vec::new();
    let mut on_path = false;
    let mut found: Vec<(PathBuf, bool)> = Vec::new();
    let mut again = Vec::new();
    for dir in std::env::split_paths(path).filter(|d| d.is_absolute()) {
        let p = dir.join("tiles");
        let Some(file) = id(&p).filter(|_| runs(&p)) else {
            continue;
        };
        if seen.contains(&file) {
            if !on_path {
                again.push((file, p));
            }
            continue;
        }
        seen.push(file);
        if Some(file) == here {
            on_path = true;
        } else {
            found.push((p, on_path));
        }
    }
    let others = found
        .into_iter()
        .map(|(p, behind)| {
            let version = version(&p).as_deref().and_then(named);
            Other {
                against: version
                    .as_deref()
                    .and_then(release)
                    .zip(running)
                    .map(|(v, r)| v.cmp(&r)),
                place: match (behind, on_path) {
                    (true, _) => Place::Behind,
                    (false, true) => Place::Ahead,
                    (false, false) => Place::Only,
                },
                yours: fs::symlink_metadata(&p).is_ok_and(|m| m.uid() == uid),
                aside: free_name(&p, version.as_deref()),
                twins: again
                    .iter()
                    .filter(|(file, twin)| Some(*file) == id(&p) && *twin != p)
                    .map(|(_, twin)| twin.clone())
                    .collect(),
                version,
                path: p,
            }
        })
        .collect();
    Copies {
        this: this.to_path_buf(),
        current: current.to_string(),
        others,
        on_path,
    }
}

/// [`find`] on this machine, for the running `tiles`.
pub(crate) fn here() -> Copies {
    find(
        &std::env::var_os("PATH").unwrap_or_default(),
        &crate::this_tiles(),
        tiles_intent::TILES_VERSION,
        rustix::process::geteuid().as_raw(),
        &|p| crate::opencode::ask_with(p, &["--version"], PATIENCE),
    )
}

/// `p` as one shell word.
pub(crate) fn word(p: &Path) -> String {
    let s = p.display().to_string();
    let plain = !s.is_empty()
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ',' | ':' | '@')
        });
    if plain {
        s
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

impl Other {
    /// The command that moves it aside, `sudo` first when it is not the
    /// user's; `None` when no name beside it is free.
    #[must_use]
    pub fn mv(&self) -> Option<String> {
        let to = self.aside.as_deref()?;
        let sudo = if self.yours { "" } else { "sudo " };
        Some(format!("{sudo}mv -n {} {}", word(&self.path), word(to)))
    }

    /// The command that takes it off `PATH` by hand, as `tiles update` names
    /// it: `brew uninstall tileshq/tap/tiles` for Homebrew's, never an `mv`
    /// of its link; `cargo uninstall --root <root> tiles-cli` for cargo's,
    /// with the root cargo installed it in, never an `mv` of a file cargo
    /// keeps a record of; else [`Other::mv`].
    #[must_use]
    pub fn by_hand(&self) -> Option<String> {
        if crate::update::brewed(&self.path) {
            Some("brew uninstall tileshq/tap/tiles".into())
        } else if let Some(root) = crate::update::cargo_root(&self.path) {
            Some(crate::update::cargo_uninstall(&root))
        } else {
            self.mv()
        }
    }

    /// Renames it to [`Other::aside`], unless that name was taken since.
    /// Returns the new path.
    ///
    /// # Errors
    ///
    /// When there is no free name, or the rename fails.
    pub fn move_aside(&self) -> Result<PathBuf, String> {
        let to = self
            .aside
            .clone()
            .ok_or_else(|| "every tiles-<version>-old name beside it is taken".to_string())?;
        if fs::symlink_metadata(&to).is_ok() {
            return Err(format!("{} exists now", to.display()));
        }
        fs::rename(&self.path, &to).map_err(|e| e.to_string())?;
        Ok(to)
    }

    /// The first of [`Other::twins`] that still runs, once it is moved.
    #[must_use]
    pub fn left(&self) -> Option<&Path> {
        self.twins.iter().map(PathBuf::as_path).find(|p| runs(p))
    }

    /// Whether it is ahead of the running one and older, or of a version
    /// that cannot be read.
    #[must_use]
    pub fn stale(&self) -> bool {
        self.place == Place::Ahead
            && !matches!(self.against, Some(Ordering::Equal | Ordering::Greater))
    }

    /// Whether it is newer than the running one, and behind it.
    #[must_use]
    pub fn hidden(&self) -> bool {
        self.place == Place::Behind && self.against == Some(Ordering::Greater)
    }

    /// Whether setup offers to move it: [`Other::stale`], the user's, and
    /// with a free name beside it.
    #[must_use]
    pub fn offered(&self) -> bool {
        self.stale() && self.yours && self.aside.is_some()
    }
}

/// That `brewed`, Homebrew's `tiles`, is behind a newer copy, its tap
/// behind the release, and what brings it level.
fn level(brewed: &Path) -> String {
    format!(
        "Homebrew's tiles, {}, is behind a newer copy; {} brings it level once Homebrew's tap has that release",
        word(brewed),
        crate::update::BREW_UPGRADE
    )
}

impl Copies {
    /// The words after a newer copy's `later on PATH`: that a terminal runs
    /// the running one while no copy is ahead of it, and the newer one's own
    /// setup as the way to it, unless a copy ahead is newer too.
    #[must_use]
    pub fn way_to(&self, o: &Other) -> String {
        let mut ahead = self.others.iter().filter(|o| o.place == Place::Ahead);
        let first = if ahead.clone().next().is_none() {
            ", so a terminal runs this older one"
        } else {
            ""
        };
        if ahead.any(|o| o.against == Some(Ordering::Greater)) {
            return first.to_string();
        }
        format!("{first}; run: {} setup", word(&o.path))
    }

    /// One line per other copy, for setup's `--verbose` detail. A stale
    /// copy that is not the user's carries the `sudo mv` that moves it.
    #[must_use]
    pub fn found(&self) -> Vec<String> {
        let clean = |s: &str| sanitize::line(s, LONGEST);
        let this = self.this.display();
        let current = &self.current;
        let mut first = true;
        self.others
            .iter()
            .map(|o| {
                let what = format!(
                    "tiles: {}, {}",
                    o.path.display(),
                    o.version
                        .as_deref()
                        .map_or_else(|| "which printed no version".into(), |v| format!("version {v}"))
                );
                let rank = match o.against {
                    Some(Ordering::Greater) => Some("newer than"),
                    Some(Ordering::Equal) => Some("the same version as"),
                    Some(Ordering::Less) => Some("older than"),
                    None => None,
                };
                let line = match (o.place, rank) {
                    (Place::Ahead, None) if first => {
                        first = false;
                        format!(
                            "{what}, comes first on PATH, so a terminal runs it, not this one ({this}, version {current})"
                        )
                    }
                    (Place::Ahead, Some(rank)) if first => {
                        first = false;
                        format!(
                            "{what}, is {rank} this one ({this}, version {current}) and comes first on PATH, so a terminal runs it"
                        )
                    }
                    (Place::Ahead, None) => format!("{what}, is also ahead of this one on PATH"),
                    (Place::Ahead, Some(rank)) => {
                        format!("{what}, is {rank} this one and also ahead of it on PATH")
                    }
                    (Place::Behind, Some(rank)) if o.hidden() => format!(
                        "{what}, is {rank} this one ({this}, version {current}) but later on PATH{}",
                        self.way_to(o)
                    ),
                    (Place::Behind, _) => format!("{what}, is later on PATH than this one"),
                    (Place::Only, None) if first => {
                        first = false;
                        format!(
                            "{what}, comes first on PATH, so a terminal runs it; this one ({this}, version {current}) is not on PATH"
                        )
                    }
                    (Place::Only, Some(rank)) if first => {
                        first = false;
                        format!(
                            "{what}, is {rank} this one ({this}, version {current}) and comes first on PATH, so a terminal runs it; this one is not on PATH"
                        )
                    }
                    (Place::Only, None) => format!("{what}, is also on PATH"),
                    (Place::Only, Some(rank)) => {
                        format!("{what}, is {rank} this one and also on PATH")
                    }
                };
                match o.by_hand() {
                    Some(cmd) if o.stale() && !o.yours => clean(&format!(
                        "{line}; it is not yours, so Tiles leaves it: {cmd}"
                    )),
                    _ => clean(&line),
                }
            })
            .collect()
    }

    /// The `tiles` a terminal runs, with its version: the first copy ahead
    /// of this one, else this one when it is on `PATH`, else the first copy
    /// on `PATH`.
    #[must_use]
    pub fn runs(&self) -> Option<(&Path, Option<&str>)> {
        let other = |place| {
            self.others
                .iter()
                .find(|o| o.place == place)
                .map(|o| (o.path.as_path(), o.version.as_deref()))
        };
        other(Place::Ahead)
            .or_else(|| {
                self.on_path
                    .then_some((self.this.as_path(), Some(self.current.as_str())))
            })
            .or_else(|| other(Place::Only))
    }

    /// `tiles check`'s line when another `tiles` is on `PATH` beside this
    /// one: the one a terminal runs, then the others, each with its
    /// version, then how to leave one: `tiles update`, and the command
    /// that moves each of `left`, the copies `tiles update` would leave
    /// ([`crate::update::left_by_update`]), after [`level`] for `behind`,
    /// Homebrew's when its tap is behind. `None` when this is the only
    /// one.
    #[must_use]
    pub fn check(&self, left: &[Other], behind: Option<&Path>) -> Option<String> {
        let runs = self.runs()?;
        if self.others.is_empty() || (!self.on_path && self.others.len() == 1) {
            return None;
        }
        let said = |(p, v): (&Path, Option<&str>)| {
            format!(
                "{} ({})",
                p.display(),
                v.map_or_else(|| "no version".into(), |v| format!("version {v}"))
            )
        };
        let mut also: Vec<String> = Vec::new();
        if self.on_path && runs.0 != self.this {
            also.push(said((self.this.as_path(), Some(self.current.as_str()))));
        }
        also.extend(
            self.others
                .iter()
                .filter(|o| o.path != runs.0)
                .map(|o| said((o.path.as_path(), o.version.as_deref()))),
        );
        let by_hand: Vec<String> = left
            .iter()
            .map(|o| {
                o.by_hand()
                    .unwrap_or_else(|| format!("move or remove {}", word(&o.path)))
            })
            .collect();
        let on_path = self.others.len() + usize::from(self.on_path);
        let how = if let Some(b) = behind {
            if by_hand.is_empty() {
                format!("{}, then tiles update leaves one", level(b))
            } else {
                format!(
                    "{}, then run tiles update, then, to leave one: {}",
                    level(b),
                    by_hand.join("; ")
                )
            }
        } else if by_hand.is_empty() {
            "run tiles update to leave one".to_string()
        } else if on_path > left.len() + 1 {
            format!(
                "run tiles update, then, to leave one: {}",
                by_hand.join("; ")
            )
        } else {
            format!("to leave one, run: {}", by_hand.join("; "))
        };
        Some(sanitize::line(
            &format!(
                "tiles on PATH: a terminal runs {}; also on PATH: {}; {how}",
                said(runs),
                also.join(", ")
            ),
            LONGEST,
        ))
    }

    /// The copies setup offers to move aside.
    #[must_use]
    pub fn moves(&self) -> Vec<&Other> {
        self.others.iter().filter(|o| o.offered()).collect()
    }

    /// `tiles doctor`'s lines: one per copy ahead of this one, one per
    /// newer copy behind it, one per other copy behind it, and, when this
    /// one is not on `PATH`, one per copy that is, the first named as the
    /// one a terminal runs, each only as it is. A stale copy
    /// ahead and each other copy behind are named as `tiles update` settles
    /// them, unless one is of `left` ([`Copies::check`]), named with the
    /// command that takes it off `PATH` ([`Other::by_hand`]). With
    /// `behind`, Homebrew's when its tap is behind, each copy not of `left`
    /// gets [`level`].
    #[must_use]
    pub fn doctor(&self, left: &[Other], behind: Option<&Path>) -> Vec<String> {
        self.others
            .iter()
            .zip(self.found())
            .map(|(o, line)| {
                if o.place == Place::Only {
                    return line;
                }
                let listed = left.iter().any(|l| l.path == o.path);
                if let Some(b) = behind.filter(|_| !listed) {
                    return sanitize::line(&format!("{line}; {}", level(b)), LONGEST);
                }
                let how = if listed {
                    o.by_hand().map_or_else(
                        || "move or remove it".into(),
                        |cmd| format!("to leave one, run: {cmd}"),
                    )
                } else {
                    "tiles update leaves one tiles on PATH".into()
                };
                if o.place == Place::Behind && !o.hidden() {
                    sanitize::line(&format!("{line}; {how}"), LONGEST)
                } else if !o.stale() {
                    line
                } else if !o.yours && o.by_hand().is_some() {
                    sanitize::line(&format!("{line}; then open a new terminal tab"), LONGEST)
                } else {
                    sanitize::line(
                        &format!("{line}; {how}; then open a new terminal tab"),
                        LONGEST,
                    )
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    use std::path::{Path, PathBuf};

    use super::{Copies, Place, find, named};

    fn dir(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("tiles-copies-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// A `tiles` in `root/<bin>` whose `--version` prints `version`.
    fn tiles(root: &Path, bin: &str, version: &str) -> PathBuf {
        let d = root.join(bin);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("tiles");
        std::fs::write(&p, format!("#!/bin/sh\nprintf '%s' '{version}'\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    fn path(root: &Path, bins: &[&str]) -> std::ffi::OsString {
        std::env::join_paths(bins.iter().map(|b| root.join(b))).unwrap()
    }

    fn me(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().uid()
    }

    /// A copy's `--version`, with room for a test machine under load.
    fn ask(p: &Path) -> Option<String> {
        crate::opencode::ask_with(p, &["--version"], std::time::Duration::from_secs(30))
    }

    #[test]
    fn a_version_is_the_word_after_tiles_and_fit_for_a_file_name() {
        assert_eq!(named("tiles 0.3.0\n").as_deref(), Some("0.3.0"));
        assert_eq!(
            named("tiles 0.1.2 (intent schema 1)\n").as_deref(),
            Some("0.1.2")
        );
        assert_eq!(
            named("\n tiles 0.2.0-rc.1\n").as_deref(),
            Some("0.2.0-rc.1")
        );
        for none in [
            "",
            "\n",
            "tiles",
            "other 0.1.2",
            "tiles ../x",
            "tiles \u{1b}[2J",
        ] {
            assert_eq!(named(none), None, "{none:?}");
        }
    }

    #[test]
    fn an_older_copy_ahead_is_offered_and_a_newer_one_behind_is_only_named() {
        let root = dir("ahead");
        let old = tiles(&root, "local", "tiles 0.1.2 (intent schema 1)\n");
        let this = tiles(&root, "usr", "tiles 0.1.9 (intent schema 1)\n");
        let newer = tiles(&root, "brew", "tiles 0.2.0 (intent schema 1)\n");
        let found = find(
            &path(&root, &["local", "usr", "brew"]),
            &this,
            "0.1.9",
            me(&this),
            &ask,
        );
        assert_eq!(found.others.len(), 2);
        let (ahead, behind) = (&found.others[0], &found.others[1]);
        assert_eq!(
            (ahead.path.as_path(), ahead.place),
            (old.as_path(), Place::Ahead)
        );
        assert_eq!(ahead.version.as_deref(), Some("0.1.2"));
        assert_eq!(ahead.aside, Some(root.join("local/tiles-0.1.2-old")));
        assert_eq!(
            (behind.path.as_path(), behind.place),
            (newer.as_path(), Place::Behind)
        );
        assert_eq!(found.moves(), [ahead]);
        assert_eq!(found.runs(), Some((old.as_path(), Some("0.1.2"))));
        assert_eq!(
            found.check(&[], None).unwrap(),
            format!(
                "tiles on PATH: a terminal runs {} (version 0.1.2); also on PATH: {} (version 0.1.9), {} (version 0.2.0); run tiles update to leave one",
                old.display(),
                this.display(),
                newer.display()
            )
        );
        let lines = found.found();
        assert_eq!(
            lines[0],
            format!(
                "tiles: {}, version 0.1.2, is older than this one ({}, version 0.1.9) and comes first on PATH, so a terminal runs it",
                old.display(),
                this.display(),
            )
        );
        assert_eq!(
            lines[1],
            format!(
                "tiles: {}, version 0.2.0, is newer than this one ({}, version 0.1.9) but later on PATH; run: {} setup",
                newer.display(),
                this.display(),
                newer.display(),
            )
        );
        // tiles update moves it, or, left by it, its mv is named.
        let doctor = found.doctor(&[], None);
        assert_eq!(doctor.len(), 2, "{doctor:?}");
        assert_eq!(doctor[1], lines[1]);
        assert_eq!(
            doctor[0],
            format!(
                "{}; tiles update leaves one tiles on PATH; then open a new terminal tab",
                lines[0]
            )
        );
        assert_eq!(
            found.doctor(std::slice::from_ref(ahead), None)[0],
            format!(
                "{}; to leave one, run: mv -n {} {}; then open a new terminal tab",
                lines[0],
                old.display(),
                root.join("local/tiles-0.1.2-old").display()
            )
        );
        // Moving it renames it beside itself and keeps every byte.
        let before = std::fs::read(&old).unwrap();
        let to = ahead.move_aside().unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), before);
        assert!(!old.exists());
        assert_eq!(
            find(
                &path(&root, &["local", "usr", "brew"]),
                &this,
                "0.1.9",
                me(&this),
                &ask
            )
            .moves(),
            Vec::<&super::Other>::new()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_newer_copy_later_on_path_is_told_to_the_older_one_a_terminal_runs() {
        let root = dir("behind");
        let this = tiles(&root, "usr", "tiles 0.1.9 (intent schema 1)\n");
        let newer = tiles(&root, "brew here", "tiles 0.2.0 (intent schema 1)\n");
        tiles(&root, "same", "tiles 0.1.9\n");
        tiles(&root, "older", "tiles 0.1.2\n");
        tiles(&root, "silent", "");
        let bins = ["usr", "brew here", "same", "older", "silent"];
        let found = find(&path(&root, &bins), &this, "0.1.9", me(&this), &ask);
        assert_eq!(found.others.len(), 4);
        assert_eq!(found.moves(), Vec::<&super::Other>::new());
        let doctor = found.doctor(&[], None);
        assert_eq!(
            doctor[0],
            format!(
                "tiles: {}, version 0.2.0, is newer than this one ({}, version 0.1.9) but later on PATH, so a terminal runs this older one; run: '{}' setup",
                newer.display(),
                this.display(),
                newer.display(),
            )
        );
        // The same, an older and a silent copy behind are named too, each
        // with the command that leaves one.
        assert_eq!(doctor.len(), 4, "{doctor:?}");
        for (line, said) in found.found()[1..].iter().zip(&doctor[1..]) {
            assert!(line.ends_with(", is later on PATH than this one"), "{line}");
            assert_eq!(
                *said,
                format!("{line}; tiles update leaves one tiles on PATH")
            );
        }
        assert_eq!(
            found.check(&[], None).unwrap(),
            format!(
                "tiles on PATH: a terminal runs {} (version 0.1.9); also on PATH: {} (version 0.2.0), {} (version 0.1.9), {} (version 0.1.2), {} (no version); run tiles update to leave one",
                this.display(),
                newer.display(),
                root.join("same/tiles").display(),
                root.join("older/tiles").display(),
                root.join("silent/tiles").display(),
            )
        );
        // With a newer one still first, the one behind is no way out.
        tiles(&root, "top", "tiles 9.9.9\n");
        let above = path(&root, &["top", "usr", "brew here"]);
        let found = find(&above, &this, "0.1.9", me(&this), &ask);
        assert!(found.doctor(&[], None)[1].ends_with(" but later on PATH"));
        // A development build compares with no release, so no copy behind
        // it is newer; each is named as one tiles update settles.
        let dev = find(&path(&root, &bins), &this, "0.0.0", me(&this), &ask);
        assert!(
            dev.doctor(&[], None)
                .iter()
                .all(|l| l.ends_with("; tiles update leaves one tiles on PATH")),
            "{:?}",
            dev.doctor(&[], None)
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_file_that_cannot_run_is_no_copy_and_the_one_a_terminal_runs_comes_first() {
        let root = dir("mode");
        let plain = tiles(&root, "plain", "tiles 0.1.0\n");
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
        // A shell follows a link to see whether it can run.
        std::fs::create_dir_all(root.join("link")).unwrap();
        std::os::unix::fs::symlink(&plain, root.join("link/tiles")).unwrap();
        std::fs::create_dir_all(root.join("folder/tiles")).unwrap();
        let old = tiles(&root, "local", "tiles 0.1.2\n");
        let this = tiles(&root, "usr", "tiles 0.1.9\n");
        let found = find(
            &path(&root, &["folder", "plain", "link", "local", "usr"]),
            &this,
            "0.1.9",
            me(&this),
            &ask,
        );
        let paths: Vec<&Path> = found.others.iter().map(|o| o.path.as_path()).collect();
        assert_eq!(paths, [old.as_path()]);
        assert!(
            found.found()[0].contains("comes first on PATH, so a terminal runs it"),
            "{:?}",
            found.found()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_of_another_user_is_named_with_sudo_and_never_offered() {
        let root = dir("theirs");
        let old = tiles(&root, "opt", "tiles 0.1.2\n");
        let this = tiles(&root, "usr", "tiles 0.1.9\n");
        let found = find(
            &path(&root, &["opt", "usr"]),
            &this,
            "0.1.9",
            me(&this) + 1,
            &ask,
        );
        assert!(!found.others[0].yours);
        assert_eq!(found.moves(), Vec::<&super::Other>::new());
        let mv = format!(
            "sudo mv -n {} {}",
            old.display(),
            root.join("opt/tiles-0.1.2-old").display()
        );
        assert!(
            found.found()[0].ends_with(&format!("; it is not yours, so Tiles leaves it: {mv}")),
            "{:?}",
            found.found()
        );
        assert_eq!(
            found.doctor(&[], None),
            [format!(
                "{}; then open a new terminal tab",
                found.found()[0]
            )]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_broken_copy_is_named_without_a_version_and_moved_to_an_unknown_name() {
        let root = dir("broken");
        let silent = tiles(&root, "a", "");
        let this = tiles(&root, "usr", "tiles 0.1.9\n");
        // One that never answers is cut off at the patience, and one that
        // is a symlink to this one, or a second mention of a directory, is
        // not another copy.
        let stuck = root.join("b/tiles");
        std::fs::create_dir_all(root.join("b")).unwrap();
        std::fs::write(&stuck, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&stuck, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::create_dir_all(root.join("c")).unwrap();
        std::os::unix::fs::symlink(&this, root.join("c/tiles")).unwrap();
        std::fs::write(root.join("a/tiles-unknown-old"), "taken").unwrap();
        let started = std::time::Instant::now();
        let found = find(
            &path(&root, &["a", "b", "c", "a", "usr"]),
            &this,
            "0.1.9",
            me(&this),
            &|p| crate::opencode::ask_with(p, &["--version"], super::PATIENCE),
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(20));
        let paths: Vec<&Path> = found.others.iter().map(|o| o.path.as_path()).collect();
        assert_eq!(paths, [silent.as_path(), stuck.as_path()]);
        assert!(found.others.iter().all(|o| o.version.is_none()));
        assert_eq!(
            found.others[0].aside,
            Some(root.join("a/tiles-unknown-old-2"))
        );
        assert!(found.found()[0].contains(", which printed no version, comes first on PATH"));
        assert!(found.found()[1].contains(", is also ahead of this one on PATH"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn with_this_one_off_path_nothing_is_offered_and_odd_paths_are_quoted() {
        let root = dir("off");
        let other = tiles(&root, "it's here", "tiles 0.1.2\n");
        let this = root.join("target/tiles");
        std::fs::create_dir_all(root.join("target")).unwrap();
        std::fs::write(&this, "x").unwrap();
        let found = find(
            &path(&root, &["it's here"]),
            &this,
            "0.1.9",
            me(&this),
            &ask,
        );
        assert_eq!(found.others[0].place, Place::Only);
        assert_eq!(found.moves(), Vec::<&super::Other>::new());
        assert_eq!(
            found.doctor(&[], None),
            [format!(
                "tiles: {}, version 0.1.2, is older than this one ({}, version 0.1.9) and comes first on PATH, so a terminal runs it; this one is not on PATH",
                other.display(),
                this.display()
            )]
        );
        // One tiles on PATH, though not this one, is no second copy.
        assert_eq!(found.check(&[], None), None);
        assert_eq!(
            found.others[0].mv().unwrap(),
            format!(
                "mv -n '{}' '{}'",
                other.display().to_string().replace('\'', r"'\''"),
                root.join("it's here/tiles-0.1.2-old")
                    .display()
                    .to_string()
                    .replace('\'', r"'\''")
            )
        );
        assert_eq!(Copies::default().found(), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn with_this_one_off_path_the_one_a_terminal_runs_is_named_and_older_only_when_it_is() {
        let root = dir("only");
        let this = tiles(&root, "target", "tiles 0.1.9\n");
        let later = tiles(&root, "later", "tiles 0.1.2\n");
        // A development build compares with no release.
        for (version, rank) in [
            ("0.1.9", Some("the same version as")),
            ("0.2.0", Some("newer than")),
            ("0.1.2", Some("older than")),
            ("0.0.0", None),
        ] {
            let bin = format!("first-{version}");
            let first = tiles(&root, &bin, &format!("tiles {version}\n"));
            let found = find(
                &path(&root, &[&bin, "later"]),
                &this,
                "0.1.9",
                me(&this),
                &ask,
            );
            assert!(!found.on_path);
            assert_eq!(found.moves(), Vec::<&super::Other>::new(), "{version}");
            let said = match rank {
                Some(rank) => format!(
                    "tiles: {}, version {version}, is {rank} this one ({}, version 0.1.9) and comes first on PATH, so a terminal runs it; this one is not on PATH",
                    first.display(),
                    this.display()
                ),
                None => format!(
                    "tiles: {}, version {version}, comes first on PATH, so a terminal runs it; this one ({}, version 0.1.9) is not on PATH",
                    first.display(),
                    this.display()
                ),
            };
            let also = format!(
                "tiles: {}, version 0.1.2, is older than this one and also on PATH",
                later.display()
            );
            assert_eq!(found.found(), [said.clone(), also.clone()]);
            // Doctor says the same, with no command: nothing of this one's
            // is ahead, so there is nothing to move.
            assert_eq!(found.doctor(&[], None), [said, also]);
        }
        // On PATH, no line says this one is not.
        for bins in [["first-0.1.9", "target"], ["target", "later"]] {
            let found = find(&path(&root, &bins), &this, "0.1.9", me(&this), &ask);
            assert!(found.on_path);
            let lines = found.doctor(&[], None);
            assert_eq!(lines.len(), 1, "{bins:?}");
            assert!(!lines[0].contains("not on PATH"), "{lines:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn with_this_one_a_development_build_off_path_no_copy_is_older_or_newer() {
        let root = dir("only-dev");
        let this = tiles(&root, "target", "tiles 0.0.0\n");
        // A development build compares with no release, off PATH as on it:
        // a release first or later on PATH is named with no rank.
        for (one, two) in [("0.1.2", "0.2.0"), ("0.2.0", "0.1.2")] {
            let (a, b) = (format!("first-{one}"), format!("later-{two}"));
            let first = tiles(&root, &a, &format!("tiles {one}\n"));
            let later = tiles(&root, &b, &format!("tiles {two}\n"));
            let found = find(&path(&root, &[&a, &b]), &this, "0.0.0", me(&this), &ask);
            assert!(!found.on_path);
            assert!(found.others.iter().all(|o| o.against.is_none()), "{one}");
            assert_eq!(found.moves(), Vec::<&super::Other>::new(), "{one}");
            let lines = [
                format!(
                    "tiles: {}, version {one}, comes first on PATH, so a terminal runs it; this one ({}, version 0.0.0) is not on PATH",
                    first.display(),
                    this.display()
                ),
                format!("tiles: {}, version {two}, is also on PATH", later.display()),
            ];
            assert_eq!(found.found(), lines);
            assert_eq!(found.doctor(&[], None), lines);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_copy_ahead_the_same_or_newer_is_named_so_and_never_offered() {
        let root = dir("newer");
        let newer = tiles(&root, "local", "tiles 0.2.0 (intent schema 1)\n");
        let same = tiles(&root, "brew", "tiles 0.1.9\n");
        let this = tiles(&root, "usr", "tiles 0.1.9\n");
        let bins = ["local", "brew", "usr"];
        for uid in [me(&this), me(&this) + 1] {
            let found = find(&path(&root, &bins), &this, "0.1.9", uid, &ask);
            assert_eq!(found.others.len(), 2);
            assert!(
                found
                    .others
                    .iter()
                    .all(|o| o.place == Place::Ahead && !o.stale())
            );
            assert_eq!(found.moves(), Vec::<&super::Other>::new());
            let lines = found.found();
            assert_eq!(
                lines,
                [
                    format!(
                        "tiles: {}, version 0.2.0, is newer than this one ({}, version 0.1.9) and comes first on PATH, so a terminal runs it",
                        newer.display(),
                        this.display()
                    ),
                    format!(
                        "tiles: {}, version 0.1.9, is the same version as this one and also ahead of it on PATH",
                        same.display()
                    ),
                ]
            );
            assert_eq!(found.doctor(&[], None), lines);
        }
        // A development build compares with no release, so an older-looking
        // copy ahead of it is offered as one whose version cannot be read.
        let dev = find(&path(&root, &bins), &this, "0.0.0", me(&this), &ask);
        assert_eq!(dev.moves().len(), 2);
        assert!(
            dev.found()[0].contains(", comes first on PATH, so a terminal runs it, not this one (")
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
