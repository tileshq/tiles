//! `tiles cache clear` (ADR-028): it removes every saved card with its call
//! and frames, says how many went, and leaves a cache `tiles doctor` still
//! reads. Every line it prints is clean, the hostile corpus included.

use std::path::Path;
use std::process::{Command, Output};

const TILES: &str = env!("CARGO_BIN_EXE_tiles");

fn tiles(cache: &Path, args: &[&str]) -> Output {
    Command::new(TILES)
        .args(args)
        .env("TILES_CACHE_DIR", cache)
        .env("TILES_CONFIG_DIR", cache.with_extension("config"))
        .env("TILES_DRAW", "image")
        .env_remove("TILES_SESSION")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn clean(out: &Output) -> bool {
    text(out)
        .lines()
        .all(|l| !l.chars().any(tiles_intent::forbidden))
}

#[test]
fn clear_removes_the_cards_and_says_how_many() {
    let dir = std::env::temp_dir().join(format!("tiles-cache-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    for _ in 0..2 {
        let drawn = tiles(&cache, &["card", intent.to_str().unwrap()]);
        assert!(drawn.status.success(), "{}", text(&drawn));
    }
    let cards = cache.join("cards");
    assert!(
        std::fs::read_dir(&cards).unwrap().count() >= 4,
        "two PNGs and their calls"
    );

    let out = tiles(&cache, &["cache", "clear"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Removed 2 cards.\n");
    assert_eq!(std::fs::read_dir(&cards).unwrap().count(), 0);

    let again = tiles(&cache, &["cache", "clear"]);
    assert_eq!(String::from_utf8_lossy(&again.stdout), "Removed 0 cards.\n");
    let doctor = tiles(&cache, &["doctor"]);
    assert!(doctor.status.success(), "{}", text(&doctor));
    assert!(
        text(&doctor).contains("/cards, 0 saved\n"),
        "{}",
        text(&doctor)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// A save that stopped once the card's PNG was written leaves `<id>.png` with
// no `<id>.json` beside it. That is still a saved card: `tiles cache clear`
// removes it. So `tiles check`, `tiles doctor` and `tiles cache clear` all
// count one complete card plus that partial one as two.
#[test]
fn check_doctor_and_clear_count_a_partial_save_alike() {
    let dir = std::env::temp_dir().join(format!("tiles-cache-partial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let drawn = tiles(&cache, &["card", intent.to_str().unwrap()]);
    assert!(drawn.status.success(), "{}", text(&drawn));
    let cards = cache.join("cards");
    let png = std::fs::read_dir(&cards)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| {
            p.extension().is_some_and(|x| x == "png")
                && p.with_extension("json").exists()
                && !p.to_string_lossy().contains("-anim-")
        })
        .expect("the complete card's PNG and meta");
    let partial = ["000000", "000001"]
        .into_iter()
        .map(|id| cards.join(format!("{id}.png")))
        .find(|p| *p != png)
        .unwrap();
    std::fs::copy(&png, &partial).unwrap();

    let check = text(&tiles(&cache, &["check"]));
    assert!(check.contains("/cards, 2 saved\n"), "{check}");
    let doctor = text(&tiles(&cache, &["doctor"]));
    assert!(doctor.contains("/cards, 2 saved\n"), "{doctor}");
    let out = tiles(&cache, &["cache", "clear"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "Removed 2 cards.\n");
    let _ = std::fs::remove_dir_all(&dir);
}

// Cards drawn in six processes while another clears the cache again and
// again: each card is saved, and the clears count each once.
#[test]
fn cards_made_beside_a_loop_of_clears_are_saved_and_counted_once() {
    let dir = std::env::temp_dir().join(format!("tiles-cache-beside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let intent =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let clear = || {
        let out = tiles(&cache, &["cache", "clear"]);
        assert!(out.status.success(), "{}", text(&out));
        let said = String::from_utf8(out.stdout).unwrap();
        let n = said.split(' ').nth(1).unwrap();
        n.parse::<usize>().unwrap()
    };
    let over = std::sync::atomic::AtomicBool::new(false);
    let (drawn, counted) = std::thread::scope(|s| {
        let clears = s.spawn(|| {
            let mut counted = 0;
            while !over.load(std::sync::atomic::Ordering::Relaxed) {
                counted += clear();
            }
            counted
        });
        let cards = [(); 6].map(|()| {
            s.spawn(|| [(); 6].map(|()| tiles(&cache, &["card", intent.to_str().unwrap()])))
        });
        let drawn: Vec<Output> = cards.into_iter().flat_map(|c| c.join().unwrap()).collect();
        over.store(true, std::sync::atomic::Ordering::Relaxed);
        (drawn, clears.join().unwrap())
    });
    let failed: Vec<String> = drawn
        .iter()
        .filter(|out| !out.status.success())
        .map(text)
        .collect();
    assert!(failed.is_empty(), "{} of 36: {failed:?}", failed.len());
    assert_eq!(counted + clear(), 36);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn anything_but_clear_points_to_the_help_and_hostile_text_stays_out() {
    let dir = std::env::temp_dir().join(format!("tiles-cache-usage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = dir.join("cache");
    let corpus: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/hostile/text.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let entries: Vec<&str> = corpus["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e.as_str().unwrap())
        .collect();
    for args in [
        &["cache"][..],
        &["cache", "empty"],
        &["cache", "clear", "now"],
    ] {
        let out = tiles(&cache, args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(said.starts_with("tiles: "), "{}", text(&out));
        assert!(
            said.ends_with("\nSee tiles cache --help.\n"),
            "{}",
            text(&out)
        );
        assert_eq!(said.lines().count(), 2, "{}", text(&out));
    }
    // A NUL can be neither an argument nor a path.
    for e in entries.iter().filter(|e| !e.contains('\0')) {
        let out = tiles(&cache, &["cache", e]);
        assert_eq!(out.status.code(), Some(2), "{e:?}");
        assert!(clean(&out), "{e:?}: {:?}", text(&out));
        // A cache named by hostile text that is a file, not a directory,
        // fails with its name in the message, printed clean.
        let named = dir.join(e.replace('/', "_"));
        std::fs::create_dir_all(&dir).unwrap();
        let _ = std::fs::write(&named, b"");
        let out = tiles(&named, &["cache", "clear"]);
        assert!(clean(&out), "{e:?}: {:?}", text(&out));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
