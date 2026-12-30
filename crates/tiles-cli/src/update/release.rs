//! What a release says of itself, read before anything is installed: its
//! version text, the latest-release metadata, an archive's file name and the
//! `SHA256SUMS` lines. Plain functions of their text that use nothing else
//! of the crate, so `fuzz/fuzz_targets/update_release.rs` compiles this file
//! as it is. The nightly track also reads the list of releases, for the
//! newest version among them.

use std::fmt;

/// What follows a version's `X.Y.Z`: nothing for a release, or a nightly
/// build's UTC date and run number. A nightly sorts before the release of
/// its `X.Y.Z`, and nightlies of one `X.Y.Z` by date, then run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Build {
    /// `-nightly.<YYYYMMDD>.<run>`.
    Nightly(u32, u32),
    /// A release: `X.Y.Z` alone.
    Release,
}

/// A version: `X.Y.Z`, digits and dots only, or a nightly build's
/// `X.Y.Z-nightly.<YYYYMMDD>.<run>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(
    pub(super) u32,
    pub(super) u32,
    pub(super) u32,
    pub(super) Build,
);

/// One part of a version: one to nine digits.
fn part(p: &str) -> Option<u32> {
    (!p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
        .then(|| p.parse().ok())
        .flatten()
}

/// `X.Y.Z` with no `v`, as a release.
fn core(text: &str) -> Option<Version> {
    let parts: Vec<&str> = text.split('.').collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };
    Some(Version::release(part(a)?, part(b)?, part(c)?))
}

impl Version {
    /// Release `a.b.c`.
    #[must_use]
    pub const fn release(a: u32, b: u32, c: u32) -> Self {
        Self(a, b, c, Build::Release)
    }

    /// `vX.Y.Z` or `X.Y.Z`, each part at most nine digits; anything else,
    /// a nightly's version included, is `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        core(text.strip_prefix('v').unwrap_or(text))
    }

    /// [`Self::parse`], or a nightly's `vX.Y.Z-nightly.<YYYYMMDD>.<run>`:
    /// exactly eight digits of date and one to nine of run. Any other
    /// suffix, such as `-rc.1`, is `None`. Only the nightly track and
    /// what reads a nightly's version use it.
    #[must_use]
    pub fn parse_release(text: &str) -> Option<Self> {
        let bare = text.strip_prefix('v').unwrap_or(text);
        let Some((release, rest)) = bare.split_once("-nightly.") else {
            return core(bare);
        };
        let Self(a, b, c, _) = core(release)?;
        let (date, run) = rest.split_once('.')?;
        if date.len() != 8 {
            return None;
        }
        Some(Self(a, b, c, Build::Nightly(part(date)?, part(run)?)))
    }

    /// Whether this is the version of a build made outside the release job.
    pub(crate) fn is_development(self) -> bool {
        self == Self::release(0, 0, 0)
    }

    /// Whether this is a nightly build's version.
    #[must_use]
    pub const fn is_nightly(self) -> bool {
        matches!(self.3, Build::Nightly(..))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        match self.3 {
            Build::Nightly(date, run) => write!(f, "-nightly.{date:08}.{run}"),
            Build::Release => Ok(()),
        }
    }
}

pub(super) fn archive_name(version: Version, target: &str) -> String {
    format!("tiles-v{version}-{target}.tar.gz")
}

/// The version in an archive's file name, `tiles-v<version>-<target>.tar.gz`,
/// a release's or a nightly's.
pub(super) fn archive_version(file_name: &str, target: &str) -> Option<Version> {
    let rest = file_name.strip_prefix("tiles-")?.strip_suffix(".tar.gz")?;
    Version::parse_release(rest.strip_suffix(target)?.strip_suffix('-')?)
}

/// `SHA256SUMS`' sum for `name`, from lines of `<64 hex digits>  <name>`.
pub(super) fn expected_sum(sums: &str, name: &str) -> Result<[u8; 32], String> {
    let mut found: Option<[u8; 32]> = None;
    for line in sums.lines() {
        let Some((hash, rest)) = line.split_once(' ') else {
            continue;
        };
        let file = rest
            .strip_prefix(' ')
            .or_else(|| rest.strip_prefix('*'))
            .unwrap_or(rest);
        if file != name {
            continue;
        }
        let sum = hex32(hash).ok_or_else(|| format!("SHA256SUMS' line for {name} is not a sum"))?;
        if found.replace(sum).is_some_and(|before| before != sum) {
            return Err(format!("SHA256SUMS lists {name} with two sums"));
        }
    }
    found.ok_or_else(|| format!("SHA256SUMS has no line for {name}"))
}

fn hex32(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let digit = |b: u8| char::from(b).to_digit(16);
    let mut out = [0; 32];
    for (i, pair) in bytes.chunks(2).enumerate() {
        out[i] = u8::try_from(digit(pair[0])? * 16 + digit(pair[1])?).ok()?;
    }
    Some(out)
}

/// The release version in latest-release metadata: its `tag_name`, which
/// GitHub's latest release never gives a nightly.
#[must_use]
pub fn latest_from_metadata(body: &[u8]) -> Option<Version> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    Version::parse(json.get("tag_name")?.as_str()?)
}

/// The newest version among the release list's tags, a release's or a
/// nightly's, leaving out drafts and any tag that is neither; `None` when
/// there is none.
#[must_use]
pub fn newest_from_list(body: &[u8]) -> Option<Version> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    json.as_array()?
        .iter()
        .filter(|r| r.get("draft").and_then(serde_json::Value::as_bool) == Some(false))
        .filter_map(|r| r.get("tag_name")?.as_str())
        .filter(|t| t.starts_with('v'))
        .filter_map(Version::parse_release)
        .max()
}
