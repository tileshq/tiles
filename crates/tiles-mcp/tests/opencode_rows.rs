//! A single chart in `OpenCode`'s conversation is at most 16 rows tall.
//!
//! `OpenCode`'s model types one line of a card's block for each of the
//! card's rows before the picture is whole, about a fifth of a second a
//! line, so a chart's rows are the time it takes to show: 16 rows are
//! typed in under five seconds.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::time::Instant;

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{Card, EnginePainter, Fetched, Look, Query, make, text_result};
use tiles_mcp::instructions::{Draw, Reader};

/// Most rows a single chart takes in `OpenCode`'s conversation.
const MOST: u16 = 16;

/// A window: the conversation's columns, one cell in device pixels and the
/// display's scale, as `tiles run` hands them to the server.
type Window = (u16, &'static str, &'static str);

/// A Retina window, `OpenCode`'s conversation beside its side panel in a
/// 120-column window, and a wide window on a display at scale 1.
const WINDOWS: [Window; 3] = [(100, "16x32", "2"), (78, "8x17", "1"), (150, "9x18", "1")];

/// The geometry the server reads in a session `tiles run` started for
/// `harness` that draws its cards by `draw`, in `window`.
fn look(harness: Option<&str>, draw: &str, (cols, cell, scale): Window) -> Look {
    let mut vars = vec![
        ("TILES_DRAW", draw.to_string()),
        ("TILES_COLS", cols.to_string()),
        ("TILES_CELL_PX", cell.to_string()),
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

#[test]
fn a_single_chart_in_opencodes_conversation_is_at_most_16_rows() {
    let painter = EnginePainter::new().unwrap();
    let (cache, dir) = cache("single");
    let (mut drawn, mut tall, mut over) = (0, 0, Vec::new());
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
                continue;
            }
            tall += 1;
            assert!(card.cells.0 < free.cells.0, "{at}: on fewer cells");
            assert!(
                card.cells.0 <= opencode.room(),
                "{at}: within the conversation"
            );
            assert!(
                card.size_px.0 >= free.size_px.0,
                "{at}: as sharp, {:?} for {:?}",
                card.size_px,
                free.size_px
            );
        }
    }
    let _ = std::fs::remove_dir_all(dir);
    assert!(drawn >= 150, "{drawn} cards drawn");
    assert!(
        over.is_empty(),
        "{} of {drawn} charts are over {MOST} rows:\n{}",
        over.len(),
        over.join("\n")
    );
    assert!(tall >= 20, "{tall} charts were taller elsewhere");
}
