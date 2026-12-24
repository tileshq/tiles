//! Asking for help on help: any help word followed only by help words prints
//! the same overview as `tiles --help` and exits 0. Also the release marker,
//! the version `tiles --version` prints, as bytes a release check finds
//! without running the binary (ADR-183).

use std::process::{Command, Output};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn tiles(args: &[&str]) -> Output {
    Command::new(TILES).args(args).output().unwrap()
}

#[test]
fn help_words_after_a_help_word_print_the_overview() {
    let overview = tiles(&["--help"]);
    assert!(overview.status.success());
    let text = String::from_utf8(overview.stdout.clone()).unwrap();
    assert!(
        text.starts_with(
            "Tiles draws charts in your terminal for Claude Code, Codex, OpenCode and Pi."
        ),
        "{text}"
    );
    for args in [
        &["help", "--help"][..],
        &["--help", "-h"],
        &["-h", "--help"],
        &["help", "help"],
        &["--help", "--help", "-h"],
    ] {
        let out = tiles(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        assert_eq!(out.stdout, overview.stdout, "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
    }
}

#[test]
fn a_command_or_unknown_word_after_help_stays_a_usage_error() {
    for (args, said) in [
        (
            &["help", "run"][..],
            "tiles: help takes no arguments\nSee tiles run --help.\n",
        ),
        (
            &["help", "draw"],
            "tiles: unknown command \"draw\"\nSee tiles --help.\n",
        ),
    ] {
        let out = tiles(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), said, "{args:?}");
    }
}

#[test]
fn the_binary_is_stamped_with_the_version_it_prints() {
    let out = tiles(&["--version"]);
    assert!(out.status.success());
    let line = String::from_utf8(out.stdout).unwrap();
    let version = line.trim_end().strip_prefix("tiles ").unwrap();
    let bytes = std::fs::read(TILES).unwrap();
    let head = b"tiles-release-version=";
    let markers: Vec<&[u8]> = bytes
        .windows(head.len())
        .enumerate()
        .filter(|(_, w)| *w == head)
        .filter_map(|(at, _)| {
            let rest = &bytes[at..];
            rest.iter()
                .position(|&b| b == b';')
                .map(|end| &rest[..=end])
        })
        .collect();
    assert_eq!(
        markers,
        [format!("tiles-release-version={version};").as_bytes()],
        "the scan scripts/check-release-version.sh makes"
    );
}
