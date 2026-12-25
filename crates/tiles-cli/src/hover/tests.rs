//! The card model behind the hover readout and the legend toggle
//! (ADR-173), on cards made as the chart tool makes them.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use tiles_mcp::cache::Cache;
use tiles_mcp::card::{EnginePainter, Fetched, Look, Query, make};

use tiles_term::detect::Route;
use tiles_term::kitty;

use super::card::Card;
use super::{Done, Hover, Keys, Pointer, Shared, Targets};
use crate::wrap::paint::Painter;
use crate::wrap::pictures::CachePictures;

fn no_rows(_: Query<'_>, _: Instant) -> Result<Fetched, String> {
    Err("no source here".into())
}

/// The folder of test `name`'s cache.
fn cache_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("tiles-hover-{name}-{}", std::process::id()))
}

/// A cache of its own for test `name`.
fn cache(name: &str) -> Cache {
    let dir = cache_dir(name);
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

/// Each legend entry on `scene`, a card drawn from `intent`, by the series
/// it names, or by its label where it names none (bar-line's line): its
/// colour, its swatch's or, for a label drawn with no swatch (a line's end
/// label, a panel's name), the label's own, and whether that is muted text
/// rather than the series' colour.
fn entry_colours(
    scene: &tiles_engine::Scene,
    intent: &tiles_intent::Intent,
) -> Vec<(String, tiles_engine::color::Rgba, bool)> {
    use tiles_engine::scene::{Emphasis, Part, Shape};
    let items = &scene.items;
    let mut out: Vec<(String, tiles_engine::color::Rgba, bool)> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let (Part::Legend, Shape::Text { text, .. }) = (item.part, &item.shape) else {
            continue;
        };
        let name = super::series::legend_series(intent, text).unwrap_or_else(|| text.clone());
        let swatch = i
            .checked_sub(1)
            .map(|j| &items[j])
            .filter(|s| s.part == Part::Legend && !matches!(s.shape, Shape::Text { .. }));
        let (colour, muted) = match swatch {
            Some(s) => (s.color, false),
            None => (
                item.color,
                matches!(item.emphasis, Emphasis::Muted | Emphasis::Ink),
            ),
        };
        if !out.iter().any(|(n, ..)| *n == name) {
            out.push((name, colour, muted));
        }
    }
    out
}

/// The colours `scene`'s marks are drawn in: lines, areas, bars, dots.
fn mark_colours(scene: &tiles_engine::Scene) -> Vec<tiles_engine::color::Rgba> {
    use tiles_engine::scene::{Part, Shape};
    let mut out = Vec::new();
    for item in &scene.items {
        if item.part == Part::Mark
            && !matches!(item.shape, Shape::Text { .. })
            && !out.contains(&item.color)
        {
            out.push(item.color);
        }
    }
    out
}

#[test]
fn hiding_a_series_never_recolours_another() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("colours");
    // The signups card as a check on a Mac drew it, with no series named,
    // and with Paid named; on the forms whose legend can hide a series.
    let mut calls = Vec::new();
    for form in [
        "multi-line",
        "grouped-bar",
        "stacked-bar",
        "stacked-100-bar",
        "small-multiples",
        "bump",
    ] {
        for named in [false, true] {
            let mut call = signups();
            call["form"] = form.into();
            if !named {
                call.as_object_mut().unwrap().remove("highlight");
            }
            calls.push(call);
        }
    }
    for fixture in [
        include_str!("../../../tiles-engine/tests/intents/bar-line.json"),
        include_str!("../../../tiles-engine/tests/intents/slope.json"),
    ] {
        calls.push(serde_json::from_str(fixture).unwrap());
    }
    for call in &calls {
        let mut checked = 0;
        // Narrow, where a line's series are named at its end, and wide,
        // where they are named in a legend above it.
        for term_cols in [60, 120] {
            let look = Look {
                term_cols,
                ..Look::default()
            };
            let (_, card) = made(&painter, &cache, call, &look);
            let intent = tiles_intent::parse(&call.to_string()).unwrap();
            let full = card.scene(0).unwrap().clone();
            let before = entry_colours(&full, &intent);
            let names = super::series::series(&intent);
            assert!(names.len() >= 2, "{}", call["form"]);
            for name in &names {
                let mut card = card.clone();
                if card.toggle(&painter, 0, name).is_err() {
                    continue;
                }
                let scene = card.scene(0).unwrap();
                let shown = super::series::without(
                    &intent,
                    &std::collections::BTreeSet::from([name.clone()]),
                );
                let after = entry_colours(scene, &shown);
                let what = format!("{} at {term_cols} columns without {name}", call["form"]);
                let gone = before.iter().find(|(n, ..)| n == name).map(|(_, c, _)| *c);
                let kept: Vec<_> = before.iter().filter(|(n, ..)| n != name).collect();
                for (n, colour, _) in &kept {
                    let now = after.iter().find(|(a, ..)| a == n).map(|(_, c, _)| *c);
                    assert_eq!(now, Some(*colour), "{what}: {n}'s legend entry");
                }
                // Each series left is drawn in the colour it had, and no
                // mark takes the hidden series' colour.
                let marks = mark_colours(scene);
                for (n, colour, _) in kept.iter().filter(|(.., muted)| !muted) {
                    assert!(
                        marks.contains(colour),
                        "{what}: {n}'s marks lost their colour"
                    );
                }
                if let Some(gone) = gone
                    && !kept.iter().any(|(_, c, _)| *c == gone)
                {
                    assert!(
                        !marks.contains(&gone),
                        "{what}: a mark took {name}'s colour"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 0, "{}: no toggle drawn", call["form"]);
    }
}

/// The signups card drawn as `form` at `term_cols` columns, made in
/// `cache`: its id and the card laid out again.
fn signups_as(
    painter: &EnginePainter,
    cache: &Cache,
    form: &str,
    term_cols: u16,
) -> (String, Card) {
    let mut call = signups();
    call["form"] = form.into();
    let look = Look {
        term_cols,
        ..Look::default()
    };
    made(painter, cache, &call, &look)
}

/// The labels on `scene` drawn with no swatch, each tied to its series'
/// marks (a line's end label, a panel's name), by the series of
/// `intent` it names, other than `hidden`, with its box.
fn tied_labels(
    painter: &EnginePainter,
    scene: &tiles_engine::Scene,
    intent: &tiles_intent::Intent,
    hidden: &str,
) -> Vec<(String, (i32, i32, i32, i32))> {
    use tiles_engine::scene::{Part, Shape};
    let items = &scene.items;
    let swatched: Vec<&str> = items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match &item.shape {
            Shape::Text { text, .. }
                if item.part == Part::Legend
                    && i > 0
                    && items[i - 1].part == Part::Legend
                    && !matches!(items[i - 1].shape, Shape::Text { .. }) =>
            {
                Some(text.as_str())
            }
            _ => None,
        })
        .collect();
    let mut out: Vec<_> = painter
        .engine()
        .legend(scene, Look::default().scale)
        .into_iter()
        .filter(|l| !swatched.contains(&l.label.as_str()))
        .filter_map(|l| {
            let name = super::series::legend_series(intent, &l.label)?;
            (name != hidden).then_some((name, (l.left, l.top, l.right, l.bottom)))
        })
        .collect();
    out.sort();
    out
}

/// A toggle whose card would keep a label where its series no longer is
/// is refused and changes nothing: small multiples whose panels close up,
/// and a narrow line card rescaled once the series with the most is gone.
#[test]
fn a_toggle_that_would_leave_a_label_away_from_its_series_is_refused() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("refused");
    for (form, term_cols) in [("small-multiples", 120), ("multi-line", 60)] {
        let (_, mut card) = signups_as(&painter, &cache, form, term_cols);
        let scene = card.scene(0).unwrap().clone();
        let cells = card.legend_cells();
        let why = card.toggle(&painter, 0, "Paid").unwrap_err();
        assert!(why.contains("labels left"), "{form}: {why}");
        assert_eq!(card.scene(0), Some(&scene), "{form}: the card is unchanged");
        assert_eq!(card.legend_cells(), cells, "{form}: so are its targets");
        // Hiding Referral, whose label nothing takes, still works.
        card.toggle(&painter, 0, "Referral").unwrap();
    }
}

/// Every label tied to its series' marks that a toggle leaves on the card
/// sits where the engine lays it for the series shown: on its own marks.
#[test]
fn every_label_left_by_a_toggle_sits_on_its_own_series() {
    let painter = EnginePainter::new().unwrap();
    let cache = cache("tied");
    let mut bump_paid = false;
    for form in ["multi-line", "small-multiples", "bump"] {
        for term_cols in [60, 120] {
            let (id, card) = signups_as(&painter, &cache, form, term_cols);
            let live = tiles_mcp::card::live(&id, &painter, &cache).unwrap();
            let laid = &live.cards[0];
            let intent = laid.intent.as_ref().unwrap();
            for name in super::series::series(intent) {
                let mut toggled = card.clone();
                if toggled.toggle(&painter, 0, &name).is_err() {
                    continue;
                }
                bump_paid |= form == "bump" && name == "Paid";
                let shown = super::series::without(
                    intent,
                    &std::collections::BTreeSet::from([name.clone()]),
                );
                let tile = tiles_mcp::card::Tile {
                    intent: &shown,
                    cols: laid.cols,
                    key: "",
                };
                let align = tiles_engine::Align {
                    min_height: f32::from(laid.laid.cells.1) * live.look.cell_height_css(),
                    ..laid.laid.align.unwrap()
                };
                let alone = painter
                    .lay_card_keeping(&tile, intent, &live.look, align)
                    .unwrap();
                assert_eq!(
                    tied_labels(&painter, toggled.scene(0).unwrap(), intent, &name),
                    tied_labels(&painter, &alone, intent, &name),
                    "{form} at {term_cols} columns without {name}"
                );
            }
        }
    }
    assert!(bump_paid, "hiding bump's first series is drawn");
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
    // A motion cut by a read, then a press on the entry and its release:
    // the motion's tail passes, the press and release are kept.
    let mut keys = Keys::default();
    assert_eq!(
        keys.read(b"\x1b[<35;5", &targets, at).0,
        b"\x1b[<35;5".to_vec()
    );
    let (out, told) = keys.read(b";3M\x1b[<0;6;3M\x1b[<0;6;3m", &targets, at);
    assert_eq!(out, b";3M".to_vec(), "{}", String::from_utf8_lossy(&out));
    let presses: Vec<_> = told
        .iter()
        .filter(|p| matches!(p, Pointer::Legend { .. }))
        .collect();
    assert_eq!(presses, vec![&Pointer::Legend { row: 2, col: 5, at }]);
}

/// The screen of a harness with the mouse on: the reply, then card's
/// block typed from screen row 2.
fn screen(card: &tiles_mcp::card::Card) -> Vec<u8> {
    let mut screen = b"\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[2J\x1b[1;1Hthe reply\r\n".to_vec();
    let (cols, rows) = card.cells;
    for line in tiles_term::block::lines(&card.id, rows, &card.title, usize::from(cols)) {
        screen.extend(format!("{line}\r\n").into_bytes());
    }
    screen
}

/// The signups card made for session 7 in a cache named `name`, on
/// [`screen`], and the paint loop's hover beside the painter, its answers
/// on the receiver.
fn standing(
    name: &str,
) -> (
    EnginePainter,
    Cache,
    tiles_mcp::card::Card,
    Painter<CachePictures>,
    Hover,
    mpsc::Receiver<Done>,
) {
    standing_with(name, &signups())
}

/// [`standing`] for card `call`.
fn standing_with(
    name: &str,
    call: &serde_json::Value,
) -> (
    EnginePainter,
    Cache,
    tiles_mcp::card::Card,
    Painter<CachePictures>,
    Hover,
    mpsc::Receiver<Done>,
) {
    const SESSION: u64 = 7;
    let engine = EnginePainter::new().unwrap();
    let cache = cache(name);
    let look = Look {
        session: Some(SESSION),
        ..Look::default()
    };
    let card = make(&call.to_string(), &engine, &no_rows, &cache, &look).unwrap();
    let dir = cache.card_path(&card.id);
    let dir = dir.parent().and_then(std::path::Path::parent).unwrap();
    let pictures = CachePictures::new(dir, SESSION);
    let mut painter =
        Painter::new(40, 100, Route::KittyPlaceholders, pictures).with_session(SESSION);
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let hover = Hover::new(dir, Shared::default(), Some((16, 32)), move |d| {
        let _ = tx.lock().unwrap().send(d);
    });
    let _ = painter.feed(&screen(&card));
    (engine, cache, card, painter, hover, rx)
}

/// The next answer of the drawing thread, given to `hover`.
fn next(
    rx: &mpsc::Receiver<Done>,
    hover: &mut Hover,
    painter: &mut Painter<CachePictures>,
) -> Vec<u8> {
    let done = rx.recv_timeout(Duration::from_secs(20)).unwrap();
    hover.done(painter, done)
}

/// The card `id` laid out again from the cache, as the drawing thread has
/// it.
fn live(engine: &EnginePainter, cache: &Cache, id: &str) -> Card {
    Card::new(
        engine.engine(),
        tiles_mcp::card::live(id, engine, cache).unwrap(),
    )
}

/// The first screen cell, as row and column, where `card`'s legend entry
/// for series `name` is drawn, its block typed from screen row 2.
fn entry_on_screen(card: &Card, name: &str) -> (u16, u16) {
    let (cols, rows) = card.cells();
    (0..rows)
        .flat_map(|r| (0..cols).map(move |c| (c, r)))
        .find(|&(c, r)| card.legend_at(c, r).is_some_and(|h| h.1 == name))
        .map(|(c, r)| (1 + r, c))
        .unwrap()
}

fn moved(row: u16, col: u16) -> Pointer {
    Pointer::Moved {
        row,
        col,
        at: Instant::now(),
    }
}

/// The paint loop's side on a real card: a readout placed again at once
/// when a frame only writes the card's rows, and asked again for the
/// pointer's new cell when the card moves under a still pointer.
#[test]
fn a_readout_follows_the_cell_under_the_pointer_when_the_card_moves() {
    let (engine, cache, card, mut painter, hover, rx) = standing("moves");
    let mut hover = hover.with_trace();
    let id = card.id.clone();
    let next = |hover: &mut Hover, painter: &mut Painter<CachePictures>| -> Vec<u8> {
        let done: Done = rx.recv_timeout(Duration::from_secs(20)).unwrap();
        hover.done(painter, done)
    };
    let _ = hover.after(&mut painter);
    let _ = next(&mut hover, &mut painter);
    let answers = format!("{id} answers the pointer");
    assert!(hover.trace.contains(&answers), "{:?}", hover.trace);
    let live = Card::new(
        engine.engine(),
        tiles_mcp::card::live(&id, &engine, &cache).unwrap(),
    );
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let moved = Pointer::Moved {
        row: 1 + r,
        col: c,
        at: Instant::now(),
    };
    assert_eq!(hover.told(&mut painter, moved), b"");
    let out = next(&mut hover, &mut painter);
    let first = crate::wrap::paint::OVER_IMAGES[0];
    let placed = format!("i={},p=1", first[0]);
    assert!(contains(&out, placed), "{}", String::from_utf8_lossy(&out));
    assert_eq!(hover.shown, Some((id.clone(), live.target(c, r).unwrap())));
    // The harness writes one of the card's rows again, the same text: the
    // readout goes with the frame and comes back at once, no ask needed.
    let (cols, rows) = card.cells;
    let token = tiles_term::block::lines(&id, rows, &card.title, usize::from(cols))[2].clone();
    let out = painter.feed(format!("\x1b[4;1H{token}").as_bytes());
    assert!(contains(&out, kitty::delete(first[0])));
    let again = hover.after(&mut painter);
    assert!(contains(&again, b"a=T"), "placed again at once");
    let asked = rx.recv_timeout(Duration::from_millis(300));
    assert!(asked.is_err(), "nothing asked");
    // The harness scrolls its view a row: the card moves under the still
    // pointer, which now stands on the cell above; that cell is asked for.
    let out = painter.feed(b"\x1b[1;1H\x1b[L");
    assert!(contains(&out, b"a=d,"), "the readout goes with the move");
    assert_eq!(
        hover.after(&mut painter),
        b"",
        "asked, not placed from memory"
    );
    let _ = next(&mut hover, &mut painter);
    let under = live.target(c, r - 1);
    let shown = hover.shown.as_ref().map(|s| s.1);
    assert_eq!(
        shown, under,
        "the readout names the mark under the pointer now"
    );
    assert_eq!(painter.over_card().is_some(), under.is_some());
}

fn contains(hay: &[u8], needle: impl AsRef<[u8]>) -> bool {
    let needle = needle.as_ref();
    hay.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn only_codex_and_opencode_in_kitty_and_ghostty_answer_and_tiles_hover_off_stops_it() {
    use tiles_term::detect::{Detected, Multiplexer, Terminal};

    use super::wanted;
    use crate::harness::Harness;

    let at = |terminal, multiplexer, route| Detected {
        terminal,
        multiplexer,
        route,
        reason: String::new(),
        ignored: None,
    };
    let none = |_: &str| None;
    let kitty = at(Terminal::Kitty, None, Route::KittyPlaceholders);
    let ghostty = at(Terminal::Ghostty, None, Route::KittyPlaceholders);
    for h in [Harness::Codex, Harness::OpenCode] {
        assert!(wanted(h, &kitty, &none), "{h:?} in kitty");
        assert!(wanted(h, &ghostty, &none), "{h:?} in Ghostty");
    }
    // Claude Code and Pi turn on no mouse of their own in the wrapper's
    // layouts, or draw the card themselves.
    for h in [Harness::Claude, Harness::Pi] {
        assert!(!wanted(h, &kitty, &none), "{h:?}");
    }
    // iTerm2 and Warp wait for their checks on a Mac; a multiplexer and
    // another route keep the card still.
    for d in [
        at(Terminal::Iterm2, None, Route::KittyPlaceholders),
        at(Terminal::Warp, None, Route::KittyPrecut),
        at(
            Terminal::Kitty,
            Some(Multiplexer::Tmux),
            Route::KittyPlaceholders,
        ),
        at(Terminal::Kitty, None, Route::KittyPrecut),
        at(Terminal::Kitty, None, Route::Text),
    ] {
        assert!(!wanted(Harness::Codex, &d, &none), "{d}");
    }
    for off in ["off", "OFF", " off "] {
        let env = |k: &str| (k == "TILES_HOVER").then(|| off.to_string());
        assert!(!wanted(Harness::Codex, &kitty, &env), "TILES_HOVER={off:?}");
    }
    let on = |k: &str| (k == "TILES_HOVER").then(|| "on".to_string());
    assert!(wanted(Harness::OpenCode, &ghostty, &on));
}

/// The answer for the cell the pointer was over comes after the card moved
/// under the still pointer: it is not placed, and the cell under the
/// pointer now is asked for.
#[test]
fn an_answer_for_a_cell_the_pointer_left_is_asked_again() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("race");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    assert_eq!(hover.told(&mut painter, moved(1 + r, c)), b"");
    // The harness scrolls its view a row before the answer comes.
    let _ = painter.feed(b"\x1b[1;1H\x1b[L");
    assert_eq!(hover.after(&mut painter), b"", "nothing shown yet");
    let out = next(&rx, &mut hover, &mut painter);
    assert!(!contains(&out, b"a=T"), "{}", String::from_utf8_lossy(&out));
    assert_eq!(painter.over_card(), None);
    assert_eq!(hover.shown, None);
    // Asked again: the answer names the mark under the pointer now.
    let _ = next(&rx, &mut hover, &mut painter);
    let under = live.target(c, r - 1);
    assert_eq!(hover.shown.as_ref().map(|s| s.1), under);
    assert_eq!(painter.over_card().is_some(), under.is_some());
}

/// A readout placed, or taken away, while the harness's stream is inside a
/// sequence is not written there, and is once the sequence ends.
#[test]
fn a_readout_refused_inside_a_sequence_goes_once_the_sequence_ends() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("unplaced");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let _ = hover.told(&mut painter, moved(1 + r, c));
    let out = next(&rx, &mut hover, &mut painter);
    assert!(contains(&out, b"a=T"));
    // The pointer moves to another mark; its answer comes while the
    // harness's last read ended inside a sequence.
    let (c2, r2) = cell_of(&live, &["W2", "220"]);
    let other = live.target(c2, r2).unwrap();
    assert_ne!(Some(other), live.target(c, r));
    let _ = hover.told(&mut painter, moved(1 + r2, c2));
    let _ = painter.feed(b"\x1b[3");
    assert_eq!(next(&rx, &mut hover, &mut painter), b"");
    assert_eq!(hover.after(&mut painter), b"");
    assert_eq!(
        hover.shown, None,
        "the old readout does not name the new mark"
    );
    let _ = painter.feed(b"1m");
    let out = hover.after(&mut painter);
    assert!(contains(&out, b"a=T"), "placed once the sequence ends");
    assert_eq!(hover.shown, Some((card.id, other)));
    // The pointer leaves the card inside a sequence: the readout goes once
    // it ends.
    let _ = painter.feed(b"\x1b[3");
    assert_eq!(hover.told(&mut painter, moved(0, 0)), b"");
    assert_eq!(hover.after(&mut painter), b"");
    let _ = painter.feed(b"1m");
    let out = hover.after(&mut painter);
    let second = crate::wrap::paint::OVER_IMAGES[1];
    assert!(
        contains(&out, kitty::delete(second[0])),
        "{}",
        String::from_utf8_lossy(&out)
    );
    assert_eq!(painter.over_card(), None);
}

/// A legend click answered while the harness's stream is inside a sequence
/// sends the card again once the sequence ends, and only once.
#[test]
fn a_legend_toggle_refused_inside_a_sequence_is_sent_once_the_sequence_ends() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("unsent");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let legend = hover.shared.lock().unwrap().legend.clone();
    assert_eq!(legend.len(), 3, "{legend:?}");
    let (row, col) = entry_on_screen(&live(&engine, &cache, &card.id), "Referral");
    let press = Pointer::Legend {
        row,
        col,
        at: Instant::now(),
    };
    assert_eq!(hover.told(&mut painter, press), b"");
    let _ = painter.feed(b"\x1b[3");
    let resent = b"a=T,f=100,t=d,q=2,U=1,i=";
    assert_eq!(next(&rx, &mut hover, &mut painter), b"");
    assert_eq!(hover.after(&mut painter), b"");
    let _ = painter.feed(b"1m");
    let out = hover.after(&mut painter);
    assert!(contains(&out, resent), "sent once the sequence ends");
    assert!(
        !contains(&hover.after(&mut painter), resent),
        "and only once"
    );
}

/// A font zoom changes the terminal's cell: a card drawn for the old cells
/// stops answering, and answers again once its cells are the terminal's.
#[test]
fn a_card_drawn_for_other_cells_than_the_terminals_stays_still() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("zoom");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let _ = hover.told(&mut painter, moved(1 + r, c));
    assert!(contains(&next(&rx, &mut hover, &mut painter), b"a=T"));
    // Zoomed in: the cells are 20 by 40 pixels now.
    hover.resize(Some((20, 40)));
    let _ = painter.resize(40, 100);
    let _ = hover.after(&mut painter);
    assert_eq!(painter.over_card(), None);
    let _ = painter.feed(&screen(&card));
    let _ = hover.after(&mut painter);
    assert_eq!(hover.shared.lock().unwrap().legend.len(), 0);
    assert_eq!(hover.told(&mut painter, moved(1 + r, c)), b"");
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing asked"
    );
    // Zoomed back: the card answers again.
    hover.resize(Some((16, 32)));
    let _ = hover.after(&mut painter);
    assert_eq!(hover.shared.lock().unwrap().legend.len(), 3);
    let _ = hover.told(&mut painter, moved(1 + r, c));
    assert!(contains(&next(&rx, &mut hover, &mut painter), b"a=T"));
}

/// With no `TILES_TRACE`, the paint loop's side keeps no lines.
#[test]
fn no_trace_lines_are_kept_unless_asked() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("quiet");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let _ = hover.told(&mut painter, moved(1 + r, c));
    assert!(contains(&next(&rx, &mut hover, &mut painter), b"a=T"));
    assert_eq!(hover.take_trace(), Vec::<String>::new());
}

/// The pointer leaves a card while the harness's stream is inside a
/// sequence of an update the harness holds, and comes back before the
/// update ends: the readout placed last stays, no delete of the one taken
/// away coming after it.
#[test]
fn a_readout_taken_away_inside_a_held_update_never_deletes_the_next() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("held");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let _ = hover.told(&mut painter, moved(1 + r, c));
    assert!(contains(&next(&rx, &mut hover, &mut painter), b"a=T"));
    let _ = painter.feed(b"\x1b[?2026h\x1b[3");
    assert_eq!(hover.told(&mut painter, moved(0, 0)), b"");
    assert_eq!(hover.after(&mut painter), b"");
    // At ground, the harness's update still held.
    let mut written = painter.feed(b"1m");
    written.extend(hover.after(&mut painter));
    let first = crate::wrap::paint::OVER_IMAGES[0];
    assert!(
        contains(&written, kitty::delete(first[0])),
        "taken away at ground"
    );
    let _ = hover.told(&mut painter, moved(1 + r, c));
    let placed = next(&rx, &mut hover, &mut painter);
    assert!(
        contains(&placed, b"a=T"),
        "{}",
        String::from_utf8_lossy(&placed)
    );
    let images = crate::wrap::paint::OVER_IMAGES
        .into_iter()
        .find(|pair| contains(&placed, format!("i={},p=1", pair[0])))
        .unwrap();
    // The update ends; frames and ticks follow.
    let mut after = painter.feed(b"\x1b[?2026l");
    after.extend(hover.after(&mut painter));
    after.extend(painter.tick(Duration::from_secs(1)));
    after.extend(hover.after(&mut painter));
    for image in images {
        assert!(
            !contains(&after, kitty::delete(image)),
            "{}",
            String::from_utf8_lossy(&after)
        );
    }
    assert_eq!(painter.over_card(), Some(card.id.as_str()));
    assert!(hover.shown.is_some());
}

/// A legend click still being drawn when the card is drawn again in
/// another theme: the toggled picture, of the old theme, never goes over
/// the new one.
#[test]
fn a_toggle_drawn_before_a_theme_switch_is_not_sent_over_the_new_theme() {
    const SESSION: u64 = 7;
    let engine = EnginePainter::new().unwrap();
    let cache = cache("theme");
    let dir = cache_dir("theme");
    // The painter lists the cache from before the card is made, as a run's.
    let pictures = CachePictures::new(&dir, SESSION);
    let mut painter = Painter::new(40, 100, Route::KittyPlaceholders, pictures)
        .with_session(SESSION)
        .with_motion(None);
    let look = Look {
        session: Some(SESSION),
        ..Look::default()
    };
    let card = make(&signups().to_string(), &engine, &no_rows, &cache, &look).unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let mut hover = Hover::new(&dir, Shared::default(), Some((16, 32)), move |d| {
        let _ = tx.lock().unwrap().send(d);
    });
    let mut now = Duration::from_millis(50);
    let _ = painter.tick(now);
    let _ = painter.feed(&screen(&card));
    while painter.standing().is_empty() && now < Duration::from_secs(10) {
        now += Duration::from_millis(50);
        let _ = painter.tick(now);
    }
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let legend = hover.shared.lock().unwrap().legend.clone();
    let (rows, cols) = legend[0].clone();
    let press = Pointer::Legend {
        row: rows.start,
        col: cols.start,
        at: Instant::now(),
    };
    let _ = hover.told(&mut painter, press);
    let other = ["light", "dark"]
        .into_iter()
        .filter_map(tiles_mcp::card::Theme::from_name)
        .find(|t| *t != look.theme)
        .unwrap();
    tiles_mcp::card::redraw(&card.id, &engine, &cache, other).unwrap();
    let resent = b"a=T,f=100,t=d,q=2,U=1,i=";
    let mut swapped = Vec::new();
    while !contains(&swapped, resent) && now < Duration::from_secs(20) {
        now += Duration::from_millis(50);
        swapped = painter.tick(now);
    }
    assert!(contains(&swapped, resent), "the card drawn again");
    let _ = hover.after(&mut painter);
    let mut out = next(&rx, &mut hover, &mut painter);
    out.extend(hover.after(&mut painter));
    assert!(!contains(&out, resent), "{}", String::from_utf8_lossy(&out));
}

#[test]
fn a_session_says_in_its_trace_which_terminal_it_found_and_why_the_pointer_is_off() {
    use tiles_term::detect::{Replies, detect};

    use super::off_because;
    use crate::harness::Harness;
    use crate::wrap::{trace_header, trace_pointer, trace_terminal};

    // A Ghostty whose environment was cleared names no terminal; its
    // kitty graphics reply alone sends it to the pre-cut route, where no
    // card answers. The trace must say all of that, not only the route.
    let cleared = |_: &str| None;
    let replies = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1b[?62;4c");
    let d = detect(&cleared, Some(&replies)).unwrap();
    assert_eq!(
        format!(
            "{}{}",
            trace_header(0x19b1_d473_31b8_7750, d.route, (45, 160), d.ignored),
            trace_terminal(&d)
        ),
        "tiles session 19b1d47331b87750 on the kitty-precut route, 45 rows by 160 columns; \
         terminal unknown, no multiplexer, because nothing identified it; answered the kitty graphics query"
    );
    assert_eq!(
        trace_pointer(off_because(Harness::OpenCode, &d, &cleared).as_deref()),
        "pointer: off because the terminal was not found to be kitty or Ghostty"
    );

    // Ghostty with herdr's variables leaked in: Ghostty, but pre-cut.
    let herdr = |k: &str| match k {
        "TERM_PROGRAM" => Some("ghostty".to_string()),
        "HERDR_PANE_ID" => Some("3".to_string()),
        _ => None,
    };
    let d = detect(&herdr, None).unwrap();
    assert_eq!(
        trace_terminal(&d),
        "; terminal ghostty, inside herdr, because TERM_PROGRAM=ghostty; herdr ignores the placeholder row mark"
    );
    assert_eq!(
        trace_pointer(off_because(Harness::Codex, &d, &herdr).as_deref()),
        "pointer: off because the session runs inside herdr"
    );

    // The same window answering XTVERSION as Ghostty: herdr's variables
    // are set aside, cards answer, and the session line says what was
    // set aside once, not again in the terminal's reason.
    let answered = Replies::parse(b"\x1b_Gi=31;OK\x1b\\\x1bP>|ghostty 1.4.0\x1b\\\x1b[?62;22;52c");
    let d = detect(&herdr, Some(&answered)).unwrap();
    let line = format!(
        "{}{}",
        trace_header(0x19b1_d473_31b8_7750, d.route, (45, 160), d.ignored),
        trace_terminal(&d)
    );
    let stray = tiles_term::detect::STRAY_HERDR;
    assert_eq!(
        line,
        format!(
            "tiles session 19b1d47331b87750 on the kitty-placeholders route, 45 rows by 160 columns; \
             {stray}; terminal ghostty, no multiplexer, because TERM_PROGRAM=ghostty"
        )
    );
    assert_eq!(line.matches(stray).count(), 1, "{line}");
    assert_eq!(
        trace_pointer(off_because(Harness::Codex, &d, &herdr).as_deref()),
        "pointer: on"
    );

    // Where cards answer, the line says so; each other way it stays off
    // says so in its own words.
    let ghostty = |k: &str| (k == "TERM_PROGRAM").then(|| "ghostty".to_string());
    let d = detect(&ghostty, None).unwrap();
    assert_eq!(
        trace_pointer(off_because(Harness::Codex, &d, &ghostty).as_deref()),
        "pointer: on"
    );
    assert_eq!(
        off_because(Harness::Claude, &d, &ghostty).as_deref(),
        Some("claude does not turn the mouse on")
    );
    let off_env = |k: &str| match k {
        "TERM_PROGRAM" => Some("ghostty".to_string()),
        "TILES_HOVER" => Some("off".to_string()),
        _ => None,
    };
    assert_eq!(
        off_because(Harness::Codex, &d, &off_env).as_deref(),
        Some("TILES_HOVER=off")
    );
    let forced = |k: &str| match k {
        "TERM_PROGRAM" => Some("ghostty".to_string()),
        "TILES_ROUTE" => Some("kitty-precut".to_string()),
        _ => None,
    };
    let d = detect(&forced, None).unwrap();
    assert_eq!(
        off_because(Harness::Codex, &d, &forced).as_deref(),
        Some("cards answer only on the kitty-placeholders route")
    );
}

/// The whole chain from the person's mouse bytes on a real card: a motion
/// report onto a plot mark reaches the harness unchanged and places the
/// readout; a left press on a legend entry, its drag and release are kept
/// from the harness and send the card again with the series hidden, once.
#[test]
fn sgr_motion_places_the_readout_and_a_legend_press_sends_the_card_again() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing("sgr-chain");
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    // The targets the paint loop shares with the key thread.
    let targets = hover.shared.lock().unwrap().clone();
    assert!(targets.mouse, "the harness turned SGR mouse reports on");
    let mut keys = Keys::default();
    let at = Instant::now();
    // A motion report onto a plot mark: the harness gets it as it was, and
    // the readout is placed over the mark.
    let live = live(&engine, &cache, &card.id);
    let (c, r) = cell_of(&live, &["W6", "482"]);
    let motion = format!("\x1b[<35;{};{}M", c + 1, 1 + r + 1);
    let (out, told) = keys.read(motion.as_bytes(), &targets, at);
    assert_eq!(out, motion.as_bytes().to_vec());
    assert_eq!(
        told,
        vec![Pointer::Moved {
            row: 1 + r,
            col: c,
            at
        }]
    );
    let mut out = hover.told(&mut painter, told[0]);
    out.extend(next(&rx, &mut hover, &mut painter));
    let first = crate::wrap::paint::OVER_IMAGES[0];
    let placed = format!("i={},p=1", first[0]);
    assert!(contains(&out, placed), "{}", String::from_utf8_lossy(&out));
    // A left press on a legend entry, a drag and the release between two
    // typed keys: only the keys reach the harness, the press is told once.
    let (row, col) = entry_on_screen(&live, "Referral");
    assert!(
        targets
            .legend
            .iter()
            .any(|(rs, cs)| rs.contains(&row) && cs.contains(&col))
    );
    let typed = format!(
        "a\x1b[<0;{c};{r}M\x1b[<32;{c};{r}M\x1b[<0;{c};{r}mb",
        c = col + 1,
        r = row + 1
    );
    let (out, told) = keys.read(typed.as_bytes(), &targets, at);
    assert_eq!(out, b"ab".to_vec(), "{}", String::from_utf8_lossy(&out));
    assert_eq!(told, vec![Pointer::Legend { row, col, at }]);
    let resent = b"a=T,f=100,t=d,q=2,U=1,i=";
    let mut out = hover.told(&mut painter, told[0]);
    out.extend(next(&rx, &mut hover, &mut painter));
    out.extend(hover.after(&mut painter));
    out.extend(hover.after(&mut painter));
    let sends = out.windows(resent.len()).filter(|w| w == resent).count();
    assert_eq!(
        sends, 1,
        "the card goes out again once with the series hidden"
    );
}

/// A toggle that moves the legend entries left moves the key thread's
/// targets with them: a press where an entry is now drawn is kept from the
/// harness and toggles it, and one where an entry was drawn passes on.
#[test]
fn a_press_where_a_toggle_moved_a_legend_entry_is_kept_and_toggles_it() {
    let mut call = signups();
    call["form"] = "bump".into();
    let (engine, cache, card, mut painter, mut hover, rx) = standing_with("moved", &call);
    let _ = hover.after(&mut painter);
    let _ = next(&rx, &mut hover, &mut painter);
    let full = live(&engine, &cache, &card.id);
    let (cols, rows) = full.cells();
    let cells = || (0..rows).flat_map(move |r| (0..cols).map(move |c| (c, r)));
    let covers = |card: &Card, (c, r): (u16, u16)| {
        card.legend_cells()
            .iter()
            .any(|(cs, rs)| cs.contains(&c) && rs.contains(&r))
    };
    let mut toggled = full.clone();
    toggled.toggle(&engine, 0, "Referral").unwrap();
    // A cell Paid's label takes once Referral is hidden, where no entry
    // was, and one an entry left.
    let now = cells()
        .find(|&cell| {
            toggled
                .legend_at(cell.0, cell.1)
                .is_some_and(|h| h.1 == "Paid")
                && !covers(&full, cell)
        })
        .expect("hiding Referral moves Paid's label");
    let left = cells()
        .find(|&cell| covers(&full, cell) && !covers(&toggled, cell))
        .expect("hiding Referral moves an entry off a cell");
    // On screen the card's block starts at row 2, column 1.
    let screen = |(c, r): (u16, u16)| (1 + r, c);
    let sgr = |(row, col): (u16, u16)| {
        format!("\x1b[<0;{c};{r}M\x1b[<0;{c};{r}m", c = col + 1, r = row + 1)
    };
    let resent = b"a=T,f=100,t=d,q=2,U=1,i=";
    let (row, col) = entry_on_screen(&full, "Referral");
    let mut out = hover.told(
        &mut painter,
        Pointer::Legend {
            row,
            col,
            at: Instant::now(),
        },
    );
    out.extend(next(&rx, &mut hover, &mut painter));
    out.extend(hover.after(&mut painter));
    assert!(contains(&out, resent), "Referral is hidden");
    let targets = hover.shared.lock().unwrap().clone();
    let mut keys = Keys::default();
    let at = Instant::now();
    let gone = sgr(screen(left));
    let (out, told) = keys.read(gone.as_bytes(), &targets, at);
    assert_eq!(out, gone.as_bytes().to_vec(), "no entry is drawn there now");
    assert!(!told.iter().any(|t| matches!(t, Pointer::Legend { .. })));
    let (row, col) = screen(now);
    let (out, told) = keys.read(sgr((row, col)).as_bytes(), &targets, at);
    assert_eq!(out, b"".to_vec(), "Paid's label is drawn there now");
    assert_eq!(told, vec![Pointer::Legend { row, col, at }]);
    let mut out = hover.told(&mut painter, told[0]);
    out.extend(next(&rx, &mut hover, &mut painter));
    out.extend(hover.after(&mut painter));
    assert!(contains(&out, resent), "Paid is hidden too");
}
