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

/// The signups card made for session 7, its block typed from screen row
/// 2 of a harness with the mouse on, and the paint loop's hover beside the
/// painter, its answers on the receiver.
fn standing() -> (
    EnginePainter,
    Cache,
    tiles_mcp::card::Card,
    Painter<CachePictures>,
    Hover,
    mpsc::Receiver<Done>,
) {
    const SESSION: u64 = 7;
    let engine = EnginePainter::new().unwrap();
    let cache = cache("moves");
    let look = Look {
        session: Some(SESSION),
        ..Look::default()
    };
    let card = make(&signups().to_string(), &engine, &no_rows, &cache, &look).unwrap();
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
    let mut screen = b"\x1b[?1049h\x1b[?1003h\x1b[?1006h\x1b[2J\x1b[1;1Hthe reply\r\n".to_vec();
    let (cols, rows) = card.cells;
    for line in tiles_term::block::lines(&card.id, rows, &card.title, usize::from(cols)) {
        screen.extend(format!("{line}\r\n").into_bytes());
    }
    let _ = painter.feed(&screen);
    (engine, cache, card, painter, hover, rx)
}

/// The paint loop's side on a real card: a readout placed again at once
/// when a frame only writes the card's rows, and asked again for the
/// pointer's new cell when the card moves under a still pointer.
#[test]
fn a_readout_follows_the_cell_under_the_pointer_when_the_card_moves() {
    let (engine, cache, card, mut painter, mut hover, rx) = standing();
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
