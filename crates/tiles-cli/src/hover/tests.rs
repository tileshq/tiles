//! The card model behind the hover readout and the legend toggle
//! (ADR-173), on cards made as the chart tool makes them.

use std::time::Instant;

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Fetched, Look, Query, make};

use super::card::Card;
use super::{Keys, Pointer, Targets};

fn no_rows(_: Query<'_>, _: Instant) -> Result<Fetched, String> {
    Err("no source here".into())
}

/// A cache of its own for test `name`.
fn cache(name: &str) -> Cache {
    let dir = std::env::temp_dir().join(format!("tiles-hover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    Cache::open(&dir).unwrap()
}

/// The scout's card: three channels over eight weeks, Paid named.
pub(crate) fn signups() -> serde_json::Value {
    let paid = [180, 220, 270, 330, 400, 482, 530, 566];
    let organic = [410, 430, 445, 450, 462, 470, 476, 488];
    let referral = [150, 160, 140, 170, 180, 120, 150, 160];
    let mut rows = Vec::new();
    for (i, ((p, o), r)) in paid.iter().zip(organic).zip(referral).enumerate() {
        let week = format!("W{}", i + 1);
        for (channel, v) in [("Paid", *p), ("Organic", o), ("Referral", r)] {
            rows.push(serde_json::json!({"week": week, "signups": v, "channel": channel}));
        }
    }
    serde_json::json!({
        "v": 1, "form": "multi-line", "title": "Paid signups overtook organic in W6",
        "subtitle": "Weekly signups by channel",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "week", "y": "signups", "series": "channel"},
        "highlight": ["Paid"],
        "data": {"rows": rows}
    })
}

/// Card `call` made in `cache` at `look`, laid out again.
fn made(
    painter: &EnginePainter,
    cache: &Cache,
    call: &serde_json::Value,
    look: &Look,
) -> (String, Card) {
    let card = make(&call.to_string(), painter, &no_rows, cache, look).unwrap();
    let live = tiles_mcp::card::live(&card.id, painter, cache).unwrap();
    (card.id, Card::new(painter.engine(), live))
}

/// The cell of `card` nearest the middle of the first mark whose tooltip
/// holds every one of `words`.
fn cell_of(card: &Card, words: &[&str]) -> (u16, u16) {
    let (cols, rows) = card.cells();
    for row in 0..rows {
        for col in 0..cols {
            if let Some(t) = card.target(col, row)
                && words
                    .iter()
                    .all(|w| card.tip(t).is_some_and(|tip| tip.contains(w)))
            {
                return (col, row);
            }
        }
    }
    panic!("no cell over a mark saying {words:?}");
}

#[test]
fn a_cell_names_the_mark_under_it_and_its_readout_sits_on_the_card() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("readout");
    let (_, card) = made(&painter, &cache, &signups(), &Look::default());
    let (col, row) = cell_of(&card, &["W6", "482"]);
    let target = card.target(col, row).unwrap();
    let pieces = card.overlay(painter.engine(), target, col).unwrap();
    let (cw, ch) = card.cell_px();
    let (cols, rows) = card.cells();
    for p in &pieces {
        assert!(p.width > 0 && p.height > 0 && !p.zlib.is_empty());
        assert!(p.x >= 0 && p.y >= 0);
        #[allow(clippy::cast_precision_loss)]
        let (right, bottom) = (
            (p.x + i64::from(p.width)) as f64,
            (p.y + i64::from(p.height)) as f64,
        );
        assert!(right <= f64::from(cols) * cw + 1.0 && bottom <= f64::from(rows) * ch + 1.0);
    }
    // The ring is round the mark: within a cell of the cell's middle.
    let ring = &pieces[0];
    let near = |at: i64, len: u32, mid: f64, cell: f64| {
        #[allow(clippy::cast_precision_loss)] // Card coordinates are far below 2^52.
        let (lo, hi) = (at as f64 - cell, (at + i64::from(len)) as f64 + cell);
        (lo..hi).contains(&mid)
    };
    assert!(near(ring.x, ring.width, (f64::from(col) + 0.5) * cw, cw));
    assert!(near(ring.y, ring.height, (f64::from(row) + 0.5) * ch, ch));
    // Off every mark, nothing.
    assert_eq!(card.target(0, 0), None);
}

#[test]
fn a_legend_click_hides_a_series_in_the_same_cells_and_a_second_brings_it_back() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("legend");
    let (id, mut card) = made(&painter, &cache, &signups(), &Look::default());
    let first = std::fs::read(cache.card_path(&id)).unwrap();
    let cells = card.legend_cells();
    assert_eq!(cells.len(), 3, "{cells:?}");
    let named = |card: &Card, name: &str| {
        card.legend_cells().into_iter().find_map(|(c, r)| {
            let hit = card.legend_at(c.start, r.start)?;
            (hit.1 == name).then_some((c.start, r.start))
        })
    };
    let (col, row) = named(&card, "Referral").unwrap();
    let (k, name) = card.legend_at(col, row).unwrap();
    let hidden = card.toggle(&painter, k, &name).unwrap();
    assert_ne!(hidden, first);
    assert_eq!(
        tiles_term::image::png_size(&hidden),
        tiles_term::image::png_size(&first)
    );
    // The hidden series keeps its entry, faded, so it can come back.
    let (col, row) = named(&card, "Referral").expect("the hidden entry stays");
    // Its marks have gone: no tooltip names it.
    let (cols, rows) = card.cells();
    for r in 0..rows {
        for c in 0..cols {
            if let Some(t) = card.target(c, r) {
                assert!(!card.tip(t).unwrap().contains("Referral"));
            }
        }
    }
    // The last series but one: hiding Organic leaves Paid, which cannot go.
    let (oc, or) = named(&card, "Organic").unwrap();
    let (k2, organic) = card.legend_at(oc, or).unwrap();
    card.toggle(&painter, k2, &organic).unwrap();
    let (pc, pr) = named(&card, "Paid").unwrap();
    let (k3, paid) = card.legend_at(pc, pr).unwrap();
    let refused = card.toggle(&painter, k3, &paid).unwrap_err();
    assert_eq!(refused, "Paid is the last series on its card");
    card.toggle(&painter, k2, &organic).unwrap();
    // Shown again, the card is the one the chart tool drew, byte for byte.
    let (k, name) = card.legend_at(col, row).unwrap();
    let back = card.toggle(&painter, k, &name).unwrap();
    assert_eq!(back, first);
}

#[test]
fn a_card_drawn_from_fetched_rows_is_not_laid_out() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("fetched");
    let card = make(
        &signups().to_string(),
        &painter,
        &no_rows,
        &cache,
        &Look::default(),
    )
    .unwrap();
    // As the chart server saves it for rows it fetched from Omni.
    let mut saved = cache.read_call(&card.id).unwrap();
    saved["fetched"] = serde_json::json!(["Omni"]);
    cache.write_call(&card.id, &saved).unwrap();
    let why = tiles_mcp::card::live(&card.id, &painter, &cache).unwrap_err();
    assert!(why.contains("Omni"), "{why}");
}

#[test]
fn keys_pass_and_only_a_legend_press_with_its_drag_and_release_is_kept() {
    let mut keys = Keys::default();
    let at = Instant::now();
    let none = Targets::default();
    // No targets: every byte passes, motion is told once per cell.
    let typed = b"ls\r\x1b[<35;5;3M\x1b[<35;5;3M\x1b[<0;5;3M\x1b[<0;5;3m";
    let (out, told) = keys.read(typed, &none, at);
    assert_eq!(out, typed.to_vec());
    assert_eq!(told, vec![Pointer::Moved { row: 2, col: 4, at }]);
    // A legend entry at row 2, columns 4 to 6: a left press there is kept,
    // and its drag and release, while the harness reads SGR reports.
    let targets = Targets {
        mouse: true,
        legend: vec![(2..3, 4..7)],
    };
    let (out, told) = keys.read(b"a\x1b[<0;6;3Mb\x1b[<32;7;3M\x1b[<0;7;3mc", &targets, at);
    assert_eq!(out, b"abc".to_vec());
    assert_eq!(told, vec![Pointer::Legend { row: 2, col: 5, at }]);
    // A right press, a shifted press, or a press off the entry passes.
    let other = b"\x1b[<2;6;3M\x1b[<4;6;3M\x1b[<0;20;3M";
    assert_eq!(keys.read(other, &targets, at).0, other.to_vec());
    // A harness that reads no SGR reports gets every press.
    let off = Targets {
        mouse: false,
        ..targets.clone()
    };
    let press = b"\x1b[<0;6;3M";
    assert_eq!(keys.read(press, &off, at).0, press.to_vec());
    // A press cut by a read is never kept: its start has gone already.
    let mut keys = Keys::default();
    assert_eq!(
        keys.read(b"\x1b[<0;6", &targets, at).0,
        b"\x1b[<0;6".to_vec()
    );
    assert_eq!(keys.read(b";3M", &targets, at).0, b";3M".to_vec());
}
