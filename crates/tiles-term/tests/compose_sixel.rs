//! foot on the invisible screen: `OpenCode` with a scripted model, recorded
//! in foot 1.16.2 (paths and ids written over), through the whole pipe on the
//! sixel sink. The same run on main's path showed marker text in 54 of its
//! 1,034 frames. Its card plays main's entrance (ADR-030): each engine frame
//! a whole sixel, read back by the colour the lab draws it in.
#![cfg(feature = "compose")]

mod replay;

use tiles_term::compose::route::{self, Choice, Sink};
use tiles_term::detect::detect;

fn log() -> String {
    replay::fixture("foot/opencode.txt")
}

#[test]
fn foot_is_composed_on_the_sixel_sink() {
    let facts = replay::facts_of(&log());
    let env = |k: &str| (k == "TERM").then(|| "foot".to_string());
    let found = detect(&env, None).unwrap();
    assert_eq!(
        route::route("opencode", &found, &facts),
        Choice::Compose(Sink::Sixel)
    );
}

#[test]
fn foot_shows_no_marker_and_its_card_as_sixel_never_on_the_last_row() {
    let facts = replay::facts_of(&log());
    let seen = replay::replay(&log(), Sink::Sixel, &facts, Some((120, 42)));
    println!("{seen:?}");
    assert!(seen.frames > 100, "{seen:?}");
    assert_eq!(seen.marker, 0, "{seen:?}");
    assert!(!seen.pictures.is_empty(), "the card goes up: {seen:?}");
    assert_eq!(seen.last_row, 0, "{seen:?}");
    assert_eq!(seen.taken_back, 0, "{seen:?}");
    assert!(
        seen.after_resize > 0,
        "drawn again after the font changed: {seen:?}"
    );
}

/// Main's frames for one card of `frames` engine frames 50 ms apart, from
/// its first showing (ADR-030): frame k at (k - 1) x 50 ms, the settled card
/// after the last moving frame has had its 50 ms; frame 0 never shows.
fn mains(frames: u8) -> Vec<(u64, u8)> {
    let moving = frames - 2;
    let mut out: Vec<(u64, u8)> = (1..=moving).map(|k| (u64::from(k - 1) * 50, k)).collect();
    out.push((u64::from(moving) * 50, replay::SETTLED));
    out
}

#[test]
fn foot_plays_mains_entrance_at_mains_times() {
    let facts = replay::facts_of(&log());
    for (frames, what) in [(10, "full motion"), (4, "reduce motion")] {
        let seen = replay::replay_frames(&log(), Sink::Sixel, &facts, Some((120, 42)), frames);
        let entrances = seen.entrances();
        assert_eq!(
            entrances.len(),
            1,
            "{what}: one card, one entrance: {seen:?}"
        );
        for played in entrances {
            assert_eq!(
                played,
                mains(frames),
                "{what}: frames from the first showing"
            );
        }
    }
}
