//! What a release says of itself, read before anything is installed: its
//! version text, the latest-release metadata, an archive's file name and the
//! `SHA256SUMS` lines. Plain functions of their text that use nothing else
//! of the crate, so `fuzz/fuzz_targets/update_release.rs` compiles this file
//! as it is.

use std::cmp::Ordering;
use std::fmt;

/// A release version, `X.Y.Z`, or a nightly build of the next one,
/// `X.Y.Z-nightly.<YYYYMMDD>.<run>`. A nightly sorts below its own
/// `X.Y.Z` and above every version with a lower core; nightlies of one
/// core sort by date, then run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version(
    pub(super) u32,
    pub(super) u32,
    pub(super) u32,
    pub(super) Option<Nightly>,
);

/// The nightly suffix: the build's UTC date as eight digits and its run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Nightly {
    pub(super) date: u32,
    pub(super) run: u32,
}

impl Version {
    /// `vX.Y.Z` or `X.Y.Z`, each part at most nine digits; anything else,
    /// a nightly included, is `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let parts: Vec<&str> = text.split('.').collect();
        let [a, b, c] = parts.as_slice() else {
            return None;
        };
        Some(Self(number(a)?, number(b)?, number(c)?, None))
    }

    /// What [`Version::parse`] takes, or a nightly:
    /// `[v]X.Y.Z-nightly.<8 digits>.<run>`, the run at most nine digits
    /// with no leading zero. Any other suffix, such as `-rc.1`, is `None`.
    #[must_use]
    pub fn parse_release(text: &str) -> Option<Self> {
        let Some((core, suffix)) = text.split_once('-') else {
            return Self::parse(text);
        };
        let Self(a, b, c, _) = Self::parse(core)?;
        let (date, run) = suffix.strip_prefix("nightly.")?.split_once('.')?;
        let date = (date.len() == 8).then(|| number(date)).flatten()?;
        let run = (run == "0" || !run.starts_with('0'))
            .then(|| number(run))
            .flatten()?;
        Some(Self(a, b, c, Some(Nightly { date, run })))
    }

    /// Whether this is the version of a build made outside the release job.
    pub(crate) fn is_development(self) -> bool {
        self == Self(0, 0, 0, None)
    }

    /// Whether this is a nightly build's version.
    #[must_use]
    pub fn is_nightly(self) -> bool {
        self.3.is_some()
    }
}

/// A version part: one to nine ASCII digits.
fn number(p: &str) -> Option<u32> {
    (!p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
        .then(|| p.parse().ok())
        .flatten()
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        let core = |v: &Self| (v.0, v.1, v.2);
        core(self)
            .cmp(&core(other))
            .then_with(|| match (self.3, other.3) {
                (None, None) => Ordering::Equal,
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (Some(a), Some(b)) => a.cmp(&b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)?;
        match self.3 {
            Some(Nightly { date, run }) => write!(f, "-nightly.{date:08}.{run}"),
            None => Ok(()),
        }
    }
}

pub(super) fn archive_name(version: Version, target: &str) -> String {
    format!("tiles-v{version}-{target}.tar.gz")
}

/// The version in an archive's file name, `tiles-v<version>-<target>.tar.gz`,
/// a release's or a nightly build's.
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

/// The release version in latest-release metadata: its `tag_name`.
#[must_use]
pub fn latest_from_metadata(body: &[u8]) -> Option<Version> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    Version::parse(json.get("tag_name")?.as_str()?)
}

/// The newest build in a list of releases, as the releases API lists them:
/// the highest [`Version::parse_release`] among the `tag_name`s of entries
/// that are not drafts, a release or a nightly build, each tag `v`-first.
/// Any other tag, such as an rc's, is passed over.
#[must_use]
pub fn latest_from_list(body: &[u8]) -> Option<Version> {
    let json: serde_json::Value = serde_json::from_slice(body).ok()?;
    json.as_array()?
        .iter()
        .filter(|r| r.get("draft").and_then(serde_json::Value::as_bool) != Some(true))
        .filter_map(|r| r.get("tag_name")?.as_str())
        .filter(|tag| tag.starts_with('v'))
        .filter_map(Version::parse_release)
        .max()
}
