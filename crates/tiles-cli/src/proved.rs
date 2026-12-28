//! The harness versions Tiles was proved on, and how an installed one
//! compares (ADR-032). `tiles run` names a version Tiles was not proved on
//! before the harness starts, `tiles check` fails its line, and `tiles
//! doctor` prints each version beside its harness. Pi, Claude Code and Codex
//! are compared by major and minor version; `OpenCode` keeps ADR-029's rule,
//! the major version, for each of its two command lines.
//!
//! A maintainer re-proves Tiles on each new harness release and adds it to
//! the row here, with the record that proved it. An installed version is
//! proved when it matches any version in its row; messages name the newest.

use std::path::Path;

use crate::harness::Harness;
use crate::opencode::{self, Cli};

/// One harness version Tiles was proved on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// The harness.
    pub harness: Harness,
    /// Which `OpenCode` command line, for `OpenCode`'s two rows.
    pub cli: Option<Cli>,
    /// Every version it was proved on, oldest first.
    pub versions: &'static [&'static str],
    /// The record that proved it.
    pub record: &'static str,
}

/// The versions Tiles was proved on, one row per harness and `OpenCode`'s
/// two as ADR-029 names them.
pub const PROVED: [Row; 5] = [
    Row {
        harness: Harness::Pi,
        cli: None,
        versions: &[
            "1.0.0", "1.2.0", "1.3.0", "1.4.0", "1.7.0", "1.8.0", "1.10.0", "1.11.0", "1.12.0",
        ],
        record: "ADR-032",
    },
    Row {
        harness: Harness::Claude,
        cli: None,
        versions: &["2.1.354"],
        record: "ADR-032",
    },
    Row {
        harness: Harness::Codex,
        cli: None,
        versions: &[
            "0.163.0", "0.164.0", "0.166.0", "0.172.0", "0.174.0", "0.178.0", "0.179.0", "0.180.0",
        ],
        record: "ADR-032",
    },
    Row {
        harness: Harness::OpenCode,
        cli: Some(Cli::Public),
        versions: &[opencode::PROVED_PUBLIC],
        record: "ADR-032",
    },
    Row {
        harness: Harness::OpenCode,
        cli: Some(Cli::Launcher),
        versions: &[opencode::PROVED_LAUNCHER],
        record: "ADR-029",
    },
];

impl Row {
    /// The newest version it was proved on, the one messages name.
    #[must_use]
    pub fn newest(&self) -> &'static str {
        self.versions.last().copied().unwrap_or_default()
    }
}

/// The row for `harness`; for `OpenCode`, the row for `cli`, `None` when
/// its `--help` did not say which.
#[must_use]
pub fn row(harness: Harness, cli: Option<Cli>) -> Option<&'static Row> {
    PROVED
        .iter()
        .find(|r| r.harness == harness && (harness != Harness::OpenCode || r.cli == cli))
}

/// The harness's name as its makers write it.
#[must_use]
pub fn title(harness: Harness) -> &'static str {
    match harness {
        Harness::Pi => "Pi",
        Harness::OpenCode => "OpenCode",
        Harness::Claude => "Claude Code",
        Harness::Codex => "Codex",
    }
}

/// The version `program --version` names: `2.1.337 (Claude Code)`,
/// `1.7.0` and `codex-cli 0.172.0` all name one. Read the way
/// [`opencode`] reads `OpenCode`'s: stdin closed, the answer in an unlinked
/// file, at most 5 s.
#[must_use]
pub fn read(program: &Path) -> Option<String> {
    opencode::ask(program, "--version").and_then(|a| opencode::version_of(&a))
}

/// Whether `installed` is a version `row` was proved on, by the parts that
/// harness compares.
#[must_use]
pub fn matches(row: &Row, installed: &str) -> bool {
    matched(row, installed).is_some()
}

/// The version in `row` that `installed` matches: itself when the row holds
/// it, else the newest that matches by the parts that harness compares.
fn matched(row: &Row, installed: &str) -> Option<&'static str> {
    let parts = if row.harness == Harness::OpenCode {
        1
    } else {
        2
    };
    let head = |v: &str| {
        v.split(['.', '-', '+'])
            .take(parts)
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let mut versions = row.versions.iter().copied();
    versions.clone().find(|v| *v == installed).or_else(|| {
        versions.rfind(|v| {
            let want = head(v);
            want.len() == parts && head(installed) == want
        })
    })
}

/// The line `tiles run` prints before the harness starts when the
/// installed version is not one Tiles was proved on; `None` when it is, or
/// when the version could not be read.
#[must_use]
pub fn run_line(harness: Harness, cli: Option<Cli>, installed: Option<&str>) -> Option<String> {
    let row = row(harness, cli)?;
    let installed = installed?;
    (!matches(row, installed)).then(|| {
        format!(
            "Tiles was proved on {} {}, and this is {installed}; if a card misdraws, run tiles check",
            title(harness),
            row.newest()
        )
    })
}

/// `tiles check`'s version line for Pi, Claude Code or Codex: passes on
/// a version that matches one Tiles is tested with by major and minor
/// version, and when the version cannot be read, which it says. `OpenCode`'s
/// is the `opencode server:` line (ADR-029).
#[must_use]
pub fn check_line(harness: Harness, installed: Option<&str>) -> Option<(bool, String)> {
    row(harness, None).map(|row| row_line(row, installed))
}

fn row_line(row: &Row, installed: Option<&str>) -> (bool, String) {
    let name = row.harness.name();
    let title = title(row.harness);
    let newest = row.newest();
    match installed.map(|v| (v, matched(row, v))) {
        None => (
            true,
            format!(
                "{name} version: {name} --version could not be read; Tiles is tested with {newest}"
            ),
        ),
        Some((v, Some(same))) if same == v => (
            true,
            format!("{name} version: {title} {v}, the version Tiles is tested with"),
        ),
        Some((v, Some(near))) => (
            true,
            format!("{name} version: {title} {v}; Tiles is tested with {near}"),
        ),
        Some((v, None)) => (
            false,
            format!(
                "{name} version: {title} {v}; Tiles is tested with {newest}, so a card may draw wrong"
            ),
        ),
    }
}

/// What `tiles doctor` prints beside a harness's row.
#[must_use]
pub fn doctor_note(harness: Harness, cli: Option<Cli>, installed: Option<&str>) -> String {
    let version = installed.map_or_else(|| "version unknown".to_string(), str::to_string);
    match row(harness, cli) {
        Some(row) => format!("{version} (tested with {})", row.newest()),
        None => version,
    }
}

#[cfg(test)]
mod tests {
    use super::{PROVED, Row, check_line, doctor_note, matches, row, row_line, run_line};
    use crate::harness::Harness;
    use crate::opencode::Cli;

    #[test]
    fn the_table_holds_each_harness_once_and_opencodes_two_lines() {
        for h in [Harness::Pi, Harness::Claude, Harness::Codex] {
            assert_eq!(PROVED.iter().filter(|r| r.harness == h).count(), 1);
            assert_eq!(row(h, None).unwrap().harness, h);
        }
        assert_eq!(
            row(Harness::Pi, None).unwrap().versions,
            [
                "1.0.0", "1.2.0", "1.3.0", "1.4.0", "1.7.0", "1.8.0", "1.10.0", "1.11.0", "1.12.0"
            ]
        );
        assert_eq!(row(Harness::Pi, None).unwrap().newest(), "1.12.0");
        assert_eq!(row(Harness::Claude, None).unwrap().versions, ["2.1.354"]);
        assert_eq!(
            row(Harness::Codex, None).unwrap().versions,
            [
                "0.163.0", "0.164.0", "0.166.0", "0.172.0", "0.174.0", "0.178.0", "0.179.0",
                "0.180.0"
            ]
        );
        assert_eq!(row(Harness::Codex, None).unwrap().newest(), "0.180.0");
        assert_eq!(
            row(Harness::OpenCode, Some(Cli::Public)).unwrap().versions,
            [crate::opencode::PROVED_PUBLIC]
        );
        assert_eq!(
            row(Harness::OpenCode, Some(Cli::Launcher))
                .unwrap()
                .versions,
            [crate::opencode::PROVED_LAUNCHER]
        );
        assert_eq!(row(Harness::OpenCode, None), None);
    }

    #[test]
    fn pi_claude_and_codex_compare_major_and_minor() {
        let claude = row(Harness::Claude, None).unwrap();
        assert!(matches(claude, "2.1.354"));
        assert!(matches(claude, "2.1.353"));
        assert!(matches(claude, "2.1.348"));
        assert!(matches(claude, "2.1.347"));
        assert!(matches(claude, "2.1.346"));
        assert!(matches(claude, "2.1.337"));
        assert!(matches(claude, "2.1.332"));
        assert!(matches(claude, "2.1.316"));
        assert!(matches(claude, "2.1.314"));
        assert!(matches(claude, "2.1.312"));
        assert!(matches(claude, "2.1.311"));
        assert!(matches(claude, "2.1.310"));
        assert!(matches(claude, "2.1.309"));
        assert!(matches(claude, "2.1.308"));
        assert!(matches(claude, "2.1.307"));
        assert!(matches(claude, "2.1.306"));
        assert!(matches(claude, "2.1.305"));
        assert!(matches(claude, "2.1.304"));
        assert!(matches(claude, "2.1.303"));
        assert!(matches(claude, "2.1.400"));
        assert!(!matches(claude, "2.2.0"));
        assert!(!matches(claude, "3.1.303"));
        assert!(!matches(claude, "2"));
        let codex = row(Harness::Codex, None).unwrap();
        assert!(matches(codex, "0.163.2"));
        assert!(matches(codex, "0.164.0"));
        assert!(matches(codex, "0.164.1"));
        assert!(!matches(codex, "0.162.0"));
        assert!(matches(codex, "0.166.0"));
        assert!(matches(codex, "0.166.1"));
        assert!(!matches(codex, "0.165.0"));
        assert!(!matches(codex, "0.167.0"));
        assert!(!matches(codex, "0.171.0"));
        assert!(matches(codex, "0.172.0"));
        assert!(matches(codex, "0.172.1"));
        assert!(!matches(codex, "0.173.0"));
        assert!(matches(codex, "0.174.0"));
        assert!(matches(codex, "0.174.2"));
        assert!(!matches(codex, "0.175.0"));
        assert!(!matches(codex, "0.177.0"));
        assert!(matches(codex, "0.178.0"));
        assert!(matches(codex, "0.179.0"));
        assert!(matches(codex, "0.179.2"));
        assert!(matches(codex, "0.180.0"));
        assert!(matches(codex, "0.180.2"));
        assert!(!matches(codex, "0.181.0"));
        assert!(!matches(codex, "0.16.3"));
        let pi = row(Harness::Pi, None).unwrap();
        assert!(matches(pi, "1.4.0"));
        assert!(matches(pi, "1.4.3"));
        assert!(matches(pi, "1.3.0"));
        assert!(matches(pi, "1.3.7"));
        assert!(matches(pi, "1.2.0"));
        assert!(matches(pi, "1.0.4"));
        assert!(!matches(pi, "1.1.0"));
        assert!(!matches(pi, "1.5.0"));
        assert!(!matches(pi, "1.6.1"));
        assert!(matches(pi, "1.7.0"));
        assert!(matches(pi, "1.7.2"));
        assert!(matches(pi, "1.8.0"));
        assert!(matches(pi, "1.8.4"));
        assert!(!matches(pi, "1.9.0"));
        assert!(!matches(pi, "1.9.1"));
        assert!(matches(pi, "1.10.0"));
        assert!(matches(pi, "1.10.3"));
        assert!(matches(pi, "1.11.0"));
        assert!(matches(pi, "1.11.2"));
        assert!(matches(pi, "1.12.0"));
        assert!(matches(pi, "1.12.3"));
        assert!(!matches(pi, "1.13.0"));
        assert!(!matches(pi, "2.0.0"));
        assert!(matches(pi, "1.3.0-beta.2"));
    }

    #[test]
    fn opencode_keeps_its_major_version_rule() {
        let public = row(Harness::OpenCode, Some(Cli::Public)).unwrap();
        assert!(matches(public, "1.20.0"));
        assert!(!matches(public, "2.0.0"));
        let launcher = row(Harness::OpenCode, Some(Cli::Launcher)).unwrap();
        assert!(matches(launcher, "2.1.0"));
        assert!(!matches(launcher, "1.19.3"));
    }

    #[test]
    fn run_names_the_proved_version_only_when_it_differs() {
        assert_eq!(run_line(Harness::Claude, None, Some("2.1.310")), None);
        assert_eq!(
            run_line(Harness::Claude, None, Some("2.2.0")).as_deref(),
            Some(
                "Tiles was proved on Claude Code 2.1.354, and this is 2.2.0; if a card misdraws, run tiles check"
            )
        );
        assert_eq!(run_line(Harness::Codex, None, Some("0.180.0")), None);
        assert_eq!(run_line(Harness::Codex, None, Some("0.179.0")), None);
        assert_eq!(run_line(Harness::Codex, None, Some("0.178.0")), None);
        assert_eq!(run_line(Harness::Codex, None, Some("0.174.0")), None);
        assert_eq!(run_line(Harness::Codex, None, Some("0.172.0")), None);
        assert_eq!(run_line(Harness::Codex, None, Some("0.166.0")), None);
        assert_eq!(
            run_line(Harness::Codex, None, Some("0.170.1")).as_deref(),
            Some(
                "Tiles was proved on Codex 0.180.0, and this is 0.170.1; if a card misdraws, run tiles check"
            )
        );
        assert_eq!(
            run_line(Harness::Codex, None, Some("0.173.0")).as_deref(),
            Some(
                "Tiles was proved on Codex 0.180.0, and this is 0.173.0; if a card misdraws, run tiles check"
            )
        );
        assert!(
            run_line(Harness::Pi, None, Some("2.0.0"))
                .unwrap()
                .starts_with("Tiles was proved on Pi 1.12.0, and this is 2.0.0")
        );
        assert_eq!(run_line(Harness::Pi, None, Some("1.3.2")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.2.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.4.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.7.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.8.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.10.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.11.0")), None);
        assert_eq!(run_line(Harness::Pi, None, Some("1.12.0")), None);
        assert_eq!(
            run_line(Harness::Pi, None, Some("1.9.0")).as_deref(),
            Some(
                "Tiles was proved on Pi 1.12.0, and this is 1.9.0; if a card misdraws, run tiles check"
            )
        );
        assert_eq!(
            run_line(Harness::Pi, None, Some("1.6.1")).as_deref(),
            Some(
                "Tiles was proved on Pi 1.12.0, and this is 1.6.1; if a card misdraws, run tiles check"
            )
        );
        assert_eq!(run_line(Harness::Pi, None, None), None, "unread: silent");
        assert_eq!(
            run_line(Harness::OpenCode, Some(Cli::Public), Some("1.20.0")),
            None
        );
        assert!(
            run_line(Harness::OpenCode, Some(Cli::Launcher), Some("3.0.0"))
                .unwrap()
                .starts_with("Tiles was proved on OpenCode 2.0.32, and this is 3.0.0")
        );
        assert_eq!(run_line(Harness::OpenCode, None, Some("9.0.0")), None);
    }

    #[test]
    fn check_passes_claude_releases_on_the_proved_minor() {
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.354")),
            Some((
                true,
                "claude version: Claude Code 2.1.354, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.353")),
            Some((
                true,
                "claude version: Claude Code 2.1.353; Tiles is tested with 2.1.354".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.348")),
            Some((
                true,
                "claude version: Claude Code 2.1.348; Tiles is tested with 2.1.354".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.347")),
            Some((
                true,
                "claude version: Claude Code 2.1.347; Tiles is tested with 2.1.354".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.346")),
            Some((
                true,
                "claude version: Claude Code 2.1.346; Tiles is tested with 2.1.354".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Claude, Some("2.1.337")),
            Some((
                true,
                "claude version: Claude Code 2.1.337; Tiles is tested with 2.1.354".into()
            ))
        );
    }

    #[test]
    fn check_passes_pi_1_11_and_1_12_and_fails_the_next_minor() {
        assert_eq!(
            check_line(Harness::Pi, Some("1.11.0")),
            Some((
                true,
                "pi version: Pi 1.11.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.12.0")),
            Some((
                true,
                "pi version: Pi 1.12.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.13.0")),
            Some((
                false,
                "pi version: Pi 1.13.0; Tiles is tested with 1.12.0, so a card may draw wrong"
                    .into()
            ))
        );
    }

    #[test]
    fn check_fails_another_minor_and_only_says_an_unread_version() {
        assert_eq!(
            check_line(Harness::Codex, Some("0.180.0")),
            Some((
                true,
                "codex version: Codex 0.180.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.179.0")),
            Some((
                true,
                "codex version: Codex 0.179.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.174.0")),
            Some((
                true,
                "codex version: Codex 0.174.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.172.0")),
            Some((
                true,
                "codex version: Codex 0.172.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.166.0")),
            Some((
                true,
                "codex version: Codex 0.166.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.163.0")),
            Some((
                true,
                "codex version: Codex 0.163.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.163.2")),
            Some((
                true,
                "codex version: Codex 0.163.2; Tiles is tested with 0.163.0".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.165.0")),
            Some((false, "codex version: Codex 0.165.0; Tiles is tested with 0.180.0, so a card may draw wrong".into()))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.173.0")),
            Some((false, "codex version: Codex 0.173.0; Tiles is tested with 0.180.0, so a card may draw wrong".into()))
        );
        assert_eq!(
            check_line(Harness::Codex, Some("0.181.0")),
            Some((false, "codex version: Codex 0.181.0; Tiles is tested with 0.180.0, so a card may draw wrong".into()))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.2.0")),
            Some((
                true,
                "pi version: Pi 1.2.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.7.0")),
            Some((
                true,
                "pi version: Pi 1.7.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.8.0")),
            Some((
                true,
                "pi version: Pi 1.8.0, the version Tiles is tested with".into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, Some("1.5.0")),
            Some((
                false,
                "pi version: Pi 1.5.0; Tiles is tested with 1.12.0, so a card may draw wrong"
                    .into()
            ))
        );
        assert_eq!(
            check_line(Harness::Pi, None),
            Some((
                true,
                "pi version: pi --version could not be read; Tiles is tested with 1.12.0".into()
            ))
        );
        assert_eq!(check_line(Harness::OpenCode, Some("1.19.3")), None);
    }

    #[test]
    fn check_names_a_tested_patch_exactly_and_a_near_one_beside_the_newest() {
        let row = Row {
            versions: &["2.1.346", "2.1.350"],
            ..*row(Harness::Claude, None).unwrap()
        };
        assert_eq!(
            row_line(&row, Some("2.1.350")),
            (
                true,
                "claude version: Claude Code 2.1.350, the version Tiles is tested with".into()
            )
        );
        assert_eq!(
            row_line(&row, Some("2.1.346")),
            (
                true,
                "claude version: Claude Code 2.1.346, the version Tiles is tested with".into()
            )
        );
        assert_eq!(
            row_line(&row, Some("2.1.348")),
            (
                true,
                "claude version: Claude Code 2.1.348; Tiles is tested with 2.1.350".into()
            )
        );
    }

    #[test]
    fn doctor_prints_the_version_beside_the_tested_one() {
        assert_eq!(
            doctor_note(Harness::Claude, None, Some("2.1.347")),
            "2.1.347 (tested with 2.1.354)"
        );
        assert_eq!(
            doctor_note(Harness::Pi, None, Some("1.2.0")),
            "1.2.0 (tested with 1.12.0)"
        );
        assert_eq!(
            doctor_note(Harness::Codex, None, None),
            "version unknown (tested with 0.180.0)"
        );
        assert_eq!(
            doctor_note(Harness::OpenCode, Some(Cli::Launcher), Some("2.0.32")),
            "2.0.32 (tested with 2.0.32)"
        );
        assert_eq!(
            doctor_note(Harness::OpenCode, None, None),
            "version unknown"
        );
    }

    #[test]
    fn each_harness_answer_is_read_through_the_opencode_reader() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = std::env::temp_dir().join(format!("tiles-proved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, answer, want) in [
            ("claude", "2.1.337 (Claude Code)", Some("2.1.337")),
            ("pi", "1.7.0", Some("1.7.0")),
            ("codex", "codex-cli 0.172.0", Some("0.172.0")),
            ("odd", "\u{1b}]0;x\u{7}dev build", None),
        ] {
            let program = dir.join(name);
            std::fs::write(&program, format!("#!/bin/sh\nprintf '%s\\n' '{answer}'\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(super::read(&program).as_deref(), want, "{name}");
        }
        assert_eq!(
            super::read(std::path::Path::new("/nonexistent/claude")),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
