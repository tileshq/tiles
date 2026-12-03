//! Terminals Tiles does not know, composed by what they answered to the
//! first round: Konsole 23.08.5 (kitty graphics and sixel: the cut route),
//! from its own answers and an `OpenCode` session recorded in it (paths and
//! ids written over), and a terminal that answers sixel only.
#![cfg(feature = "compose")]

mod replay;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::route::{self, Choice, Sink};
use tiles_term::detect::{Detected, Replies, detect};

/// Konsole 23.08.5's answers to the first round, as recorded.
const KONSOLE: &[u8] = b"\x1b_Gi=31;OK\x1b\\\x1bP>|Konsole 23.08.5\x1b\\\x1b[6;18;9t\x1b]11;rgb:1010/1414/1818\x1b\\\x1b[?62;1;4c";

/// A terminal with sixel and no kitty graphics that gives no name, its cell
/// 10 by 21 pixels: no whole number of sixel rows.
const SIXEL_ONLY: &[u8] = b"\x1b[6;21;10t\x1b]11;rgb:f0f0/f0f0/f0f0\x1b\\\x1b[?62;4;22c";

const HARNESSES: [&str; 4] = ["opencode", "claude", "codex", "pi"];

/// What `answers` make of a terminal whose `TERM` names no terminal.
fn terminal(answers: &[u8]) -> (Detected, Replies, Facts) {
    let replies = Replies::parse(answers);
    let env = |k: &str| match k {
        "TERM" => Some("xterm-256color".to_string()),
        "COLORTERM" => Some("truecolor".to_string()),
        _ => None,
    };
    let detected = detect(&env, Some(&replies)).unwrap();
    let facts = Facts::from_replies(&replies);
    (detected, replies, facts)
}

fn konsole_log() -> String {
    replay::fixture("konsole/opencode.txt")
}

#[test]
fn konsole_takes_the_cut_route_and_is_asked_nothing_more() {
    let (detected, replies, facts) = terminal(KONSOLE);
    for harness in HARNESSES {
        assert_eq!(
            route::route(harness, &detected, &facts),
            Choice::Compose(Sink::Precut),
            "{harness}"
        );
        assert_eq!(route::ask(harness, &detected, Some(&replies)), None);
    }
    assert_eq!(facts.colours[1], Some((16, 20, 24)), "its background");
    assert_eq!(
        replay::facts_of(&konsole_log()),
        facts,
        "the recording is replayed with the facts its answers give"
    );
}

#[test]
fn konsole_shows_no_marker_and_its_card_is_placed_and_never_taken_back() {
    let (.., facts) = terminal(KONSOLE);
    let seen = replay::replay(&konsole_log(), Sink::Precut, &facts, Some((120, 42)));
    println!("{seen:?}");
    assert!(seen.frames > 100, "{seen:?}");
    assert_eq!(seen.marker, 0, "{seen:?}");
    assert!(!seen.pictures.is_empty(), "the card goes up: {seen:?}");
    assert_eq!(seen.taken_back, 0, "{seen:?}");
    assert!(seen.after_resize > 0, "placed again in the drag: {seen:?}");
    assert!(
        seen.deleted > 0,
        "a moved card's old picture goes: {seen:?}"
    );
    let sent = String::from_utf8_lossy(&seen.bytes);
    assert!(!sent.contains("\x1bP0;1;0q"), "no sixel where kitty holds");
}

#[test]
fn a_terminal_answering_sixel_only_takes_the_sixel_sink_and_is_asked_nothing_more() {
    let (detected, replies, facts) = terminal(SIXEL_ONLY);
    for harness in HARNESSES {
        assert_eq!(
            route::route(harness, &detected, &facts),
            Choice::Compose(Sink::Sixel),
            "{harness}"
        );
        assert_eq!(route::ask(harness, &detected, Some(&replies)), None);
    }
    assert_eq!(facts.colours[1], Some((240, 240, 240)), "its background");
}

#[test]
fn a_terminal_answering_sixel_only_gets_each_picture_inside_its_cells() {
    let (.., facts) = terminal(SIXEL_ONLY);
    let seen = replay::replay(
        &replay::fixture("foot/opencode.txt"),
        Sink::Sixel,
        &facts,
        Some((120, 42)),
    );
    println!("{seen:?}");
    assert!(seen.frames > 100, "{seen:?}");
    assert_eq!(seen.marker, 0, "{seen:?}");
    assert!(!seen.pictures.is_empty(), "the card goes up: {seen:?}");
    assert_eq!(seen.last_row, 0, "{seen:?}");
    assert_eq!(seen.taken_back, 0, "{seen:?}");
    for picture in &seen.pictures {
        // Whole sixel rows, so none spills into the row under its cells.
        assert_eq!(picture.px % 6, 0, "{picture:?}");
        assert!(picture.px > 21 - 6, "{picture:?}");
    }
    // Main's entrance (ADR-030), as on foot: frames 1 to 8 50 ms apart and
    // the settled card at 400 ms.
    let mut mains: Vec<(u64, u8)> = (1..=8).map(|k| (u64::from(k - 1) * 50, k)).collect();
    mains.push((400, replay::SETTLED));
    assert_eq!(seen.entrances(), vec![mains], "{seen:?}");
}
