//! A single chart in `OpenCode`'s conversation is at most 16 rows tall.
//!
//! `OpenCode`'s model types one line of a card's block for each of the
//! card's rows before the picture is whole, about a fifth of a second a
//! line, so a chart's rows are the time it takes to show: 16 rows are
//! typed in about three and a half seconds.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{
    Card, EnginePainter, Fetched, Look, Query, make, redraw, refit, text_result,
};
use tiles_mcp::instructions::{Draw, Reader};

/// Most rows a single chart takes in `OpenCode`'s conversation.
const MOST: u16 = 16;

/// A window: the conversation's columns, one cell in device pixels and the
/// display's scale, as `tiles run` hands them to the server.
type Window = (u16, (u16, u16), u8);

/// A Retina window, `OpenCode`'s conversation beside its side panel in a
/// 120-column window, and a wide window on a display at scale 1.
const WINDOWS: [Window; 3] = [(100, (16, 32), 2), (78, (8, 17), 1), (150, (9, 18), 1)];

/// The geometry the server reads in a session `tiles run` started for
/// `harness` that draws its cards by `draw`, in `window`.
fn look(harness: Option<&str>, draw: &str, (cols, cell, scale): Window) -> Look {
    let mut vars = vec![
        ("TILES_DRAW", draw.to_string()),
        ("TILES_COLS", cols.to_string()),
        ("TILES_CELL_PX", format!("{}x{}", cell.0, cell.1)),
        ("TILES_SCALE", scale.to_string()),
    ];
    if let Some(harness) = harness {
        vars.push((tiles_mcp::HARNESS_ENV, harness.to_string()));
    }
    tiles_mcp::look_from_env(&|key| {
        vars.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.clone())
    })
}

/// A cache of its own for the test `name`.
fn cache(name: &str) -> (Cache, PathBuf) {
    let dir =
        std::env::temp_dir().join(format!("tiles-opencode-rows-{name}-{}", std::process::id()));
    (Cache::open(&dir).unwrap(), dir)
}

fn no_rows(_: Query<'_>, _: Instant) -> Result<Fetched, String> {
    Err("the fixture holds its rows".into())
}

/// The engine's fixture card `name`.
fn fixture(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents");
    std::fs::read_to_string(root.join(format!("{name}.json"))).unwrap()
}

/// Every fixture card of the engine, by name, with the windows it is drawn
/// for: each form's in every window, and each form's worst cases in the
/// first.
fn fixtures() -> Vec<(String, String, &'static [Window])> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents");
    let mut out = Vec::new();
    for (dir, windows) in [("", &WINDOWS[..]), ("worst-case", &WINDOWS[..1])] {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "json") {
                let name = Path::new(dir).join(path.file_stem().unwrap());
                let name = name.to_string_lossy().into_owned();
                out.push((name, std::fs::read_to_string(&path).unwrap(), windows));
            }
        }
    }
    out.sort();
    out
}

/// The lines of the block the chart result tells the model to put in its
/// reply.
fn block_lines(card: &Card) -> usize {
    text_result(card, Draw::Block, false, &[], Reader::ById)
        .lines()
        .filter(|line| line.starts_with("[tile:"))
        .count()
}

/// The pixels of `covered` cells, each `one` device pixels.
fn pixels(covered: (u16, u16), one: (u16, u16)) -> (u32, u32) {
    (
        u32::from(covered.0) * u32::from(one.0),
        u32::from(covered.1) * u32::from(one.1),
    )
}

/// A PNG's width and height, from its header.
fn png_size(png: &[u8]) -> (u32, u32) {
    let at = |i: usize| u32::from_be_bytes(png[i..i + 4].try_into().unwrap());
    (at(16), at(20))
}

#[test]
fn a_single_chart_in_opencodes_conversation_is_at_most_16_rows() {
    let painter = EnginePainter::new().unwrap();
    let (cache, dir) = cache("single");
    let (mut drawn, mut tall, mut exact, mut over) = (0, 0, 0, Vec::new());
    for (name, json, windows) in fixtures() {
        for &window in windows {
            let elsewhere = look(None, "block", window);
            let Ok(free) = make(&json, &painter, &no_rows, &cache, &elsewhere) else {
                continue;
            };
            let opencode = look(Some("opencode"), "block", window);
            let card = make(&json, &painter, &no_rows, &cache, &opencode).unwrap();
            let at = format!(
                "{name} at {window:?}: {:?}, elsewhere {:?}",
                card.cells, free.cells
            );
            drawn += 1;
            assert_eq!(card.block, card.cells, "{at}: the block is the picture's");
            assert_eq!(block_lines(&card), usize::from(card.block.1), "{at}");
            if card.block.1 > MOST {
                over.push(at);
                continue;
            }
            if free.cells.1 <= MOST {
                assert_eq!(card.cells, free.cells, "{at}: a short chart stays as it is");
                assert_eq!(card.size_px, free.size_px, "{at}");
                continue;
            }
            tall += 1;
            assert!(card.cells.0 < free.cells.0, "{at}: on fewer cells");
            assert!(
                card.cells.0 <= opencode.room(),
                "{at}: within the conversation"
            );
            // Painted smaller, down to half a pixel a CSS pixel: a chart no
            // more than that much taller keeps the pixels of its cells.
            let (_, one, scale) = window;
            let finer = u32::from(free.cells.1) * 12 <= u32::from(MOST) * 20 * u32::from(scale);
            if finer && free.size_px == pixels(free.cells, one) {
                exact += 1;
                assert_eq!(
                    card.size_px,
                    pixels(card.cells, one),
                    "{at}: the pixels of its cells"
                );
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    assert!(drawn >= 120, "{drawn} cards drawn");
    assert!(
        over.is_empty(),
        "{} of {drawn} charts are over {MOST} rows:\n{}",
        over.len(),
        over.join("\n")
    );
    assert!(
        tall >= 20 && exact >= 20,
        "{tall} charts were taller elsewhere, {exact} with the pixels of their cells"
    );
}

#[test]
fn only_opencodes_session_that_draws_blocks_holds_a_chart_to_rows() {
    for window in WINDOWS {
        assert_eq!(
            look(Some("opencode"), "block", window).chart_rows,
            Some(MOST)
        );
        for (harness, draw) in [
            (Some("opencode"), "text"),
            (Some("opencode"), "image"),
            (Some("codex"), "block"),
            (Some("claude"), "block"),
            (Some("pi"), "block"),
            (None, "block"),
            (None, "image"),
        ] {
            let other = look(harness, draw, window);
            assert_eq!(other.chart_rows, None, "{harness:?} drawing {draw}");
            assert_eq!(
                other,
                look(None, draw, window),
                "{harness:?} drawing {draw}"
            );
        }
    }
    assert_eq!(tiles_mcp::look_from_env(&|_| None).chart_rows, None);
    assert_eq!(Look::default().chart_rows, None);
}

#[test]
fn a_single_chart_takes_the_fewer_of_the_windows_rows_and_its_own() {
    let look = |term_rows, chart_rows| Look {
        term_rows,
        chart_rows,
        ..Look::default()
    };
    assert_eq!(look(None, None).most_rows(1), None);
    assert_eq!(look(None, Some(16)).most_rows(1), Some(16));
    assert_eq!(look(None, Some(16)).most_rows(2), None, "several cards");
    assert_eq!(look(None, Some(16)).most_rows(0), None);
    // A window of 60 rows leaves a card 50, one of 20 rows leaves it 10.
    assert_eq!(look(Some(60), None).most_rows(1), Some(50));
    assert_eq!(look(Some(60), Some(16)).most_rows(1), Some(16));
    assert_eq!(look(Some(60), Some(16)).most_rows(2), Some(50));
    assert_eq!(look(Some(20), Some(16)).most_rows(1), Some(10));
}

#[test]
fn several_cards_on_one_picture_are_not_held_to_a_single_charts_rows() {
    let painter = EnginePainter::new().unwrap();
    let (cache, dir) = cache("several");
    let column: serde_json::Value = serde_json::from_str(&fixture("column")).unwrap();
    let mut call = column.clone();
    call["row"] = serde_json::json!([column]);
    call["dashboard"] = serde_json::json!({ "title": "Signups, twice" });
    let call = call.to_string();
    for window in WINDOWS {
        let opencode = look(Some("opencode"), "block", window);
        let card = make(&call, &painter, &no_rows, &cache, &opencode).unwrap();
        let free = make(
            &call,
            &painter,
            &no_rows,
            &cache,
            &look(None, "block", window),
        )
        .unwrap();
        assert_eq!(card.faces.len(), 2, "{window:?}");
        assert!(card.cells.1 > MOST, "{window:?}: {:?}", card.cells);
        assert_eq!(
            (card.cells, card.size_px),
            (free.cells, free.size_px),
            "{window:?}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_held_chart_is_drawn_again_on_its_cells() {
    let painter = EnginePainter::new().unwrap();
    let (cache, dir) = cache("again");
    let json = fixture("column");
    for window in WINDOWS {
        let (_, one, _) = window;
        let opencode = look(Some("opencode"), "block", window);
        let card = make(&json, &painter, &no_rows, &cache, &opencode).unwrap();
        assert!(card.cells.1 <= MOST, "{window:?}: {:?}", card.cells);
        assert_eq!(card.size_px, pixels(card.cells, one), "{window:?}");
        assert_eq!(png_size(&card.png), card.size_px, "{window:?}");
        // The call is saved with the rows it was held to, and no other
        // session's card with any.
        let saved = |id: &str| cache.read_call(id).unwrap()["look"]["chart_rows"].clone();
        assert_eq!(saved(&card.id), serde_json::json!(MOST), "{window:?}");
        let free = make(
            &json,
            &painter,
            &no_rows,
            &cache,
            &look(None, "block", window),
        )
        .unwrap();
        assert!(free.cells.1 > MOST, "{window:?}: {:?}", free.cells);
        assert_eq!(saved(&free.id), serde_json::Value::Null, "{window:?}");
        // In place, as a change of theme draws it: refused if its size
        // changed.
        redraw(&card.id, &painter, &cache, opencode.theme).unwrap();
        let again = std::fs::read(&card.path).unwrap();
        assert_eq!(png_size(&again), card.size_px, "{window:?}");
        // For a window that changed: on its own cells, and on fewer
        // columns, each time with the pixels of the cells it covers.
        for cols in [card.cells.0, card.cells.0 - 6] {
            let at = format!("{window:?}, {cols} of {:?}", card.cells);
            let (png, fitted) =
                refit(&card.id, &painter, &cache, cols, (1.0, 1.0), card.cells.1).unwrap();
            // As wide as asked, or the widest the card is drawn on its rows.
            assert!(
                fitted.0 <= cols && fitted.0 * 5 >= cols * 4,
                "{at}: {fitted:?}"
            );
            assert!(fitted.1 <= card.cells.1, "{at}: {fitted:?}");
            assert_eq!(png_size(&png), pixels(fitted, one), "{at}: {fitted:?}");
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}
