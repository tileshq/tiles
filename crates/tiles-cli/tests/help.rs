//! Asking for help on help: any help word followed only by help words prints
//! the same overview as `tiles --help` and exits 0.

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
