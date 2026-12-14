//! What a release says of itself, read before anything is installed: its
//! version text, the latest-release metadata, an archive's file name and the
//! `SHA256SUMS` lines. Plain functions of their text that use nothing else
//! of the crate, so `fuzz/fuzz_targets/update_release.rs` compiles this file
//! as it is.

use std::fmt;

/// A release version, `X.Y.Z`; its text is digits and dots only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub(super) u32, pub(super) u32, pub(super) u32);

impl Version {
    /// `vX.Y.Z` or `X.Y.Z`, each part at most nine digits; anything else is
    /// `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let parts: Vec<&str> = text.split('.').collect();
        let [a, b, c] = parts.as_slice() else {
            return None;
        };
        let part = |p: &str| {
            (!p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit()))
                .then(|| p.parse().ok())
                .flatten()
        };
        Some(Self(part(a)?, part(b)?, part(c)?))
    }

    /// Whether this is the version of a build made outside the release job.
    pub(crate) fn is_development(self) -> bool {
        self == Self(0, 0, 0)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

pub(super) fn archive_name(version: Version, target: &str) -> String {
    format!("tiles-v{version}-{target}.tar.gz")
}

/// The version in an archive's file name, `tiles-vX.Y.Z-<target>.tar.gz`.
pub(super) fn archive_version(file_name: &str, target: &str) -> Option<Version> {
    let rest = file_name.strip_prefix("tiles-")?.strip_suffix(".tar.gz")?;
    Version::parse(rest.strip_suffix(target)?.strip_suffix('-')?)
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
