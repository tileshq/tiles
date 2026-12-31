//! What a release says of itself before `tiles update` trusts it: the
//! latest-release metadata the daily check reads, the release list the
//! nightly track reads, a version as typed or tagged, a release's or a
//! nightly's, the file name of an archive downloaded by hand, and the lines
//! of `SHA256SUMS`. The parsers are compiled from
//! `crates/tiles-cli/src/update/release.rs` itself, so this fuzzes the
//! shipped code. The archive's bytes reach no parser of Tiles': they are
//! hashed, and only an archive whose sum matches the signed `SHA256SUMS`
//! goes to `tar`.
//!
//! Input: the first byte picks the target triple; the rest is the text.
//! No panic; a version read from any of them prints back as itself; a
//! release version reads the same either way, and a nightly's only as a
//! nightly, below the release of its `X.Y.Z`; an archive name read as a
//! version is the name that version gives; a sum
//! found is on a line naming the archive, and a second, different sum for
//! that archive is never let through; a refusal's text carries no
//! character that can drive a terminal or hide text.
#![no_main]

use libfuzzer_sys::fuzz_target;
use tiles_intent::text::is_unsafe_char;

/// The update's own parsers, read from the binary crate's source.
#[allow(dead_code)]
#[path = "../../crates/tiles-cli/src/update/release.rs"]
mod release;

use release::{
    Version, archive_name, archive_version, expected_sum, latest_from_metadata, newest_from_list,
};

const TARGETS: [&str; 4] = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-unknown-linux-gnu",
    "a-b",
];

fn round_trip(version: Version) {
    let text = version.to_string();
    let core = text
        .split_once("-nightly.")
        .map_or(text.as_str(), |(c, _)| c);
    assert!(
        core.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
        "{text:?}"
    );
    assert_eq!(Version::parse_release(&text), Some(version));
    assert_eq!(Version::parse_release(&format!("v{text}")), Some(version));
    if version.is_nightly() {
        assert_eq!(Version::parse(&text), None, "{text:?}");
        let release = Version::parse(core).unwrap();
        assert!(version < release, "{text:?}");
    } else {
        assert_eq!(Version::parse(&text), Some(version));
        assert_eq!(Version::parse(&format!("v{text}")), Some(version));
    }
}

fn hex(sum: &[u8; 32]) -> String {
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fuzz_target!(|data: &[u8]| {
    let Some((&pick, rest)) = data.split_first() else {
        return;
    };
    let target = TARGETS[usize::from(pick) % TARGETS.len()];
    let text = String::from_utf8_lossy(rest);

    if let Some(v) = Version::parse(&text) {
        round_trip(v);
        assert_eq!(Version::parse_release(&text), Some(v));
    }
    if let Some(v) = Version::parse_release(&text) {
        round_trip(v);
    }
    if let Some(v) = newest_from_list(rest) {
        round_trip(v);
    }
    if let Some(v) = latest_from_metadata(rest) {
        round_trip(v);
    }
    if let Some(v) = archive_version(&text, target) {
        round_trip(v);
        assert_eq!(archive_version(&archive_name(v, target), target), Some(v));
    }

    let name = archive_name(Version::parse("0.4.2").unwrap(), target);
    match expected_sum(&text, &name) {
        Ok(sum) => {
            let shown = hex(&sum);
            assert!(
                text.lines().any(
                    |l| l.get(..64).is_some_and(|h| h.eq_ignore_ascii_case(&shown))
                        && l.ends_with(name.as_str())
                ),
                "{text:?}"
            );
            let mut other = sum;
            other[0] ^= 1;
            let twice = format!("{text}\n{}  {name}\n", hex(&other));
            assert!(expected_sum(&twice, &name).is_err(), "{twice:?}");
        }
        Err(e) => assert!(!e.chars().any(is_unsafe_char), "{e:?}"),
    }
});
