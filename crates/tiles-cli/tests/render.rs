//! `tiles render` (ADR-020): a slip it corrects still draws the card, and
//! each correction prints one line to stderr.

use std::path::Path;
use std::process::Command;

#[test]
fn render_prints_each_correction_to_stderr() {
    let dir = std::env::temp_dir().join(format!("tiles-render-notes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents/column.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture).unwrap()).unwrap();
    v["colour"] = "week".into();
    let intent = dir.join("intent.json");
    std::fs::write(&intent, v.to_string()).unwrap();
    let png = dir.join("card.png");
    let out = Command::new(env!("CARGO_BIN_EXE_tiles"))
        .args([
            "render",
            intent.to_str().unwrap(),
            "-o",
            png.to_str().unwrap(),
        ])
        .args(["--theme", "light", "--scale", "0.5"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "tiles: Tiles left out the keys it does not take: colour.\n"
    );
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A bill's bridge, its closing row last and no `total`: `tiles
/// render` draws that row as the total (the engine's own tests read the
/// card) and says on stderr that it read it from the values (ADR-135).
#[test]
fn render_says_it_drew_a_last_row_as_the_closing_total() {
    let dir = std::env::temp_dir().join(format!("tiles-render-closing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let rows: Vec<serde_json::Value> = [
        ("Last month", 120_000),
        ("Compute", 41_000),
        ("Storage", 9_000),
        ("Reserved instances", -12_000),
        ("Egress", -5_000),
        ("This month", 153_000),
    ]
    .iter()
    .map(|(s, v)| serde_json::json!({ "service": s, "usd": v }))
    .collect();
    let v = serde_json::json!({
        "v": 1, "form": "waterfall", "title": "The bill rose to $153,000",
        "claim": { "kind": "change", "tone": "bad" },
        "fields": { "x": "service", "y": "usd" }, "unit": "usd",
        "data": { "rows": rows }
    });
    let intent = dir.join("intent.json");
    std::fs::write(&intent, v.to_string()).unwrap();
    let png = dir.join("card.png");
    let out = Command::new(env!("CARGO_BIN_EXE_tiles"))
        .args([
            "render",
            intent.to_str().unwrap(),
            "-o",
            png.to_str().unwrap(),
        ])
        .args(["--theme", "light", "--scale", "0.5"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert_eq!(
        stderr,
        "tiles: Tiles drew the last row as the closing total, since the rows before it add up \
         to it; if it is one more step, send the chart again with total false.\n"
    );
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    std::fs::remove_dir_all(&dir).unwrap();
}
