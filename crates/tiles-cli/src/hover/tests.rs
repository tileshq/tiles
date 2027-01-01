use tiles_term::compose::route::Sink;
use tiles_term::detect::{Multiplexer, Terminal};

use super::{off_because, switched_off};

fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
    move |k: &str| {
        pairs
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| (*v).to_string())
    }
}

#[test]
fn hover_is_on_in_kitty_and_ghostty_and_off_elsewhere_with_its_reason() {
    let none = env(&[("TILES_CONFIG_DIR", "/nonexistent/tiles-hover-test")]);
    for (terminal, sink) in [
        (Terminal::Kitty, Sink::PlaceholderKitty),
        (Terminal::Ghostty, Sink::PlaceholderSteps),
    ] {
        assert_eq!(
            off_because(terminal, None, sink, &none),
            None,
            "{terminal:?}"
        );
    }
    let off = |t, m, s| off_because(t, m, s, &none).unwrap();
    assert_eq!(
        off(Terminal::Iterm2, None, Sink::PlaceholderSteps),
        "iterm2 is not yet checked for it"
    );
    assert_eq!(
        off(Terminal::Rex, None, Sink::Precut),
        "rex is not yet checked for it"
    );
    assert_eq!(
        off(Terminal::Warp, None, Sink::Precut),
        "warp is not yet checked for it"
    );
    assert_eq!(
        off(Terminal::Rex, Some(Multiplexer::Herdr), Sink::Precut),
        "herdr is not yet checked for it"
    );
    assert_eq!(
        off(Terminal::Kitty, Some(Multiplexer::Tmux), Sink::Text),
        "cards are text here, with their values written"
    );
    assert_eq!(off(Terminal::Unknown, None, Sink::Sixel), "sixel cards");
}

#[test]
fn the_session_switch_wins_over_the_saved_one() {
    let dir = std::env::temp_dir().join(format!("tiles-hover-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = dir.display().to_string();
    let saved = |k: &str| (k == "TILES_CONFIG_DIR").then(|| d.clone());
    assert_eq!(switched_off(&saved), None, "on by default");
    tiles_mcp::settings::save_hover_off(&saved, true).unwrap();
    assert_eq!(
        switched_off(&saved).as_deref(),
        Some("the saved setting is off (tiles hover on turns it on)")
    );
    let on = |k: &str| match k {
        "TILES_CONFIG_DIR" => Some(d.clone()),
        "TILES_HOVER" => Some("on".to_string()),
        _ => None,
    };
    assert_eq!(switched_off(&on), None);
    let _ = std::fs::remove_dir_all(&dir);
    let off = env(&[("TILES_HOVER", "OFF")]);
    assert_eq!(switched_off(&off).as_deref(), Some("TILES_HOVER=off"));
    assert_eq!(
        off_because(Terminal::Kitty, None, Sink::PlaceholderKitty, &off).as_deref(),
        Some("TILES_HOVER=off")
    );
}

/// A call with rows of its own: a column card, one bar marked.
const CALL: &str = r#"{
  "v": 1, "form": "column", "title": "Signups dipped in W3",
  "claim": { "kind": "change", "tone": "bad" },
  "fields": { "x": "week", "y": "signups" }, "highlight": ["W3"],
  "data": { "rows": [ { "week": "W1", "signups": 412 }, { "week": "W2", "signups": 405 },
    { "week": "W3", "signups": 298 }, { "week": "W4", "signups": 431 } ] }
}"#;

/// A cache holding [`CALL`] drawn as `tiles card` draws it, and the card.
fn drawn(
    name: &str,
) -> (
    std::path::PathBuf,
    tiles_mcp::cache::Cache,
    tiles_mcp::card::Card,
) {
    let dir = std::env::temp_dir().join(format!("tiles-hover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = tiles_mcp::cache::Cache::open(&dir.join("cache")).unwrap();
    let painter = tiles_mcp::card::EnginePainter::new().unwrap();
    let fetch = |_: tiles_mcp::card::Query<'_>, _: std::time::Instant| {
        Err::<tiles_mcp::card::Fetched, String>("no source".into())
    };
    let look = tiles_mcp::look_from_env(&|_| None);
    let card = tiles_mcp::card::make(CALL, &painter, &fetch, &cache, &look).unwrap();
    (dir, cache, card)
}

#[test]
fn a_card_laid_out_again_names_the_mark_under_each_cell_and_its_bubble_stays_inside() {
    use super::card::Card;
    let (dir, cache, made) = drawn("marks");
    let painter = tiles_mcp::card::EnginePainter::new().unwrap();
    let live = tiles_mcp::card::live(&made.id, &painter, &cache, None).unwrap();
    assert_eq!(live.cells, made.cells);
    let card = Card::new(&live);
    let (cols, rows) = card.cells();
    assert_eq!((cols, rows), made.cells);
    let look = tiles_mcp::look_from_env(&|_| None);
    let (cw, ch) = card.cell_px();
    assert!(
        (cw - f64::from(look.cell_px.0)).abs() < 1.0
            && (ch - f64::from(look.cell_px.1)).abs() < 1.0,
        "{cw}x{ch} against {:?}",
        look.cell_px
    );
    let mut tips = std::collections::BTreeSet::new();
    let mut targets = 0;
    for r in 0..rows {
        for c in 0..cols {
            let Some(t) = card.target(c, r) else {
                continue;
            };
            targets += 1;
            let tip = card.tip(t).unwrap().to_string();
            if !tips.insert(tip) {
                continue;
            }
            let pieces = card.overlay(painter.engine(), t, c).unwrap();
            assert_eq!(pieces.len(), 2);
            for p in &pieces {
                assert!(
                    p.col + p.cols <= cols && p.row + p.rows <= rows,
                    "{c},{r}: {p:?} on {cols}x{rows}"
                );
                assert!(f64::from(p.x_px) < cw && f64::from(p.y_px) < ch, "{p:?}");
                assert!(!p.zlib.is_empty());
            }
        }
    }
    assert!(targets > 0, "no mark under any cell");
    let all: Vec<_> = tips.into_iter().collect();
    for value in ["412", "405", "298", "431"] {
        assert!(all.iter().any(|t| t.contains(value)), "{value}: {all:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_drawing_thread_ends_after_the_drawing_it_is_on_once_the_loop_is_gone() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (dir, _cache, made) = drawn("join");
    let answers = std::sync::Arc::new(AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&answers);
    let hover = super::Hover::start(&dir.join("cache"), false, move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        false
    });
    for card in 0..3 {
        hover.ask(super::Ask::Build {
            card,
            id: made.id.clone(),
            refitted: None,
        });
    }
    hover.join();
    assert_eq!(answers.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_drawing_thread_lays_out_the_card_as_drawn_and_as_drawn_again_for_a_window() {
    use super::{Ask, Asked, Done, Worker};
    let (dir, cache, made) = drawn("worker");
    let mut worker = Worker {
        painter: tiles_mcp::card::EnginePainter::new().unwrap(),
        cache,
        cards: std::collections::HashMap::new(),
        last: None,
    };
    let card = 7;
    let built = worker.answer(Ask::Build {
        card,
        id: made.id.clone(),
        refitted: None,
    });
    let Done::Built {
        laid: Ok((cells, _)),
        ..
    } = built
    else {
        panic!("{built:?}");
    };
    assert_eq!(cells, made.cells);
    // Every cell asked: some show a bubble, and none panics.
    let band = tiles_term::compose::types::Band {
        card,
        row: 0,
        col: 0,
        rows: cells.1,
        cols: cells.0,
        first: 0,
        card_rows: cells.1,
        card_cols: cells.0,
        step: 1,
        steps: 1,
        surround: tiles_term::compose::types::Colour::Default,
    };
    let mut shown = 0;
    for row in 0..cells.1 {
        for col in 0..cells.0 {
            let asked = Asked {
                card,
                id: made.id.clone(),
                col,
                row,
                seq: 1,
                band,
                epoch: 0,
                at: std::time::Instant::now(),
            };
            if let Done::Bubble { shown: Some(_), .. } = worker.answer(Ask::Bubble(asked)) {
                shown += 1;
            }
        }
    }
    assert!(shown > 0);
    // Drawn again for a narrower window, its rows padded to its block's.
    let zoom = (1.0, 1.0);
    let narrower = cells.0 - 8;
    let (png, again) = tiles_mcp::card::refit(
        &made.id,
        &worker.painter,
        &worker.cache,
        narrower,
        zoom,
        cells.1,
    )
    .unwrap();
    let png = if again.1 == cells.1 {
        png
    } else {
        crate::wrap::compose::refit::padded(&png, again.1, cells.1).unwrap()
    };
    let refitted = tiles_mcp::card::Refitted {
        cols: again.0,
        zoom,
        rows: cells.1,
    };
    let built = worker.answer(Ask::Build {
        card,
        id: made.id.clone(),
        refitted: Some((refitted, std::sync::Arc::new(png.clone()))),
    });
    let Done::Built {
        laid: Ok((now, _)), ..
    } = built
    else {
        panic!("{built:?}");
    };
    assert_eq!(now, again);
    // Another picture than the one on screen: the card stays still.
    let mut other = png;
    other.push(0);
    let built = worker.answer(Ask::Build {
        card,
        id: made.id,
        refitted: Some((refitted, std::sync::Arc::new(other))),
    });
    assert!(
        matches!(built, Done::Built { laid: Err(_), .. }),
        "{built:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// One card, `a1b2c3`, of 4 rows by 30 columns, new at the first frame.
struct Deck(bool);

impl tiles_term::compose::types::Art for Deck {
    fn png(&mut self, _: u32, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, _: u32) -> Option<(u16, u16)> {
        Some((30, 4))
    }
}

impl tiles_term::compose::pipe::Deck for Deck {
    fn card(&mut self, id: &str) -> Option<tiles_term::compose::frame::Card> {
        (id == "a1b2c3").then_some(tiles_term::compose::frame::Card {
            id: CARD,
            cols: 30,
            rows: 4,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<u32> {
        if std::mem::take(&mut self.0) {
            vec![CARD]
        } else {
            Vec::new()
        }
    }
}

const CARD: u32 = 0x00a1_b2c3;

/// A pipe on kitty's placeholder route, 8x16 px cells, showing [`Deck`]'s
/// card settled under one line of text: rows 1 to 4, from column 0.
fn shown() -> (tiles_term::compose::pipe::Pipe, Deck, std::time::Duration) {
    use tiles_term::compose::{facts::Facts, route::Sink, sink};
    let facts = Facts {
        cell_px: Some((8, 16)),
        ..Facts::default()
    };
    let sink = sink::make(Sink::PlaceholderKitty, 0, &facts);
    let mut pipe = tiles_term::compose::pipe::Pipe::new((12, 60), facts, sink, None);
    let mut deck = Deck(true);
    let mut text = b"Here it is.\r\n".to_vec();
    for n in 1..=4 {
        text.extend(format!("[tile:a1b2c3 {n:02}/04]\r\n").into_bytes());
    }
    let mut now = std::time::Duration::ZERO;
    pipe.feed(&text, now);
    for _ in 0..300 {
        pipe.frame(&mut deck, now);
        while pipe.upload().is_some() {}
        now += std::time::Duration::from_millis(10);
        if pipe
            .shown()
            .and_then(|f| f.bands.first())
            .is_some_and(|b| b.step >= b.steps)
            && !pipe.sending()
        {
            return (pipe, deck, now);
        }
    }
    panic!("the card never settled");
}

fn piece() -> tiles_term::compose::bubble::Piece {
    tiles_term::compose::bubble::Piece {
        col: 1,
        row: 1,
        x_px: 0,
        y_px: 0,
        cols: 1,
        rows: 1,
        width: 8,
        height: 16,
        zlib: std::sync::Arc::new(vec![1]),
    }
}

/// The asks sent since the last call: (card, column, row, serial).
fn asked(rx: &std::sync::mpsc::Receiver<super::Ask>) -> Vec<super::Asked> {
    rx.try_iter()
        .filter_map(|a| match a {
            super::Ask::Bubble(a) => Some(a),
            super::Ask::Build { .. } | super::Ask::Act { .. } => None,
        })
        .collect()
}

#[test]
fn the_loop_asks_a_bubble_only_over_a_settled_card_laid_out_for_this_terminals_cells() {
    use super::{AskedPublic, Done, Hover};
    use tiles_term::compose::bubble::Told;
    let (mut pipe, mut deck, mut now) = shown();
    let band = *pipe.shown().unwrap().bands.first().unwrap();
    assert_eq!((band.row, band.col, band.rows), (1, 0, 4));
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), true);
    let at = std::time::Instant::now();
    // Not yet known: nothing asked.
    hover.pointer(&mut pipe, 3, 2, || at);
    hover.pointer(&mut pipe, 4, 2, || at);
    assert!(asked(&rx).is_empty());
    assert_eq!(
        hover.take_trace(),
        ["hover: a card under the pointer stays still: not known yet"],
        "said once"
    );
    hover.card(&mut pipe, CARD, "a1b2c3");
    assert!(matches!(
        rx.try_recv(),
        Ok(super::Ask::Build { card: CARD, .. })
    ));
    // Laid out for other cells: it stays still, and the trace says why.
    hover.done(
        &mut pipe,
        Done::Built {
            card: CARD,
            laid: Ok(((30, 4), (16.0, 32.0))),
        },
    );
    hover.pointer(&mut pipe, 3, 2, || at);
    assert!(asked(&rx).is_empty());
    let trace = hover.take_trace();
    assert!(
        trace[0].contains("drawn for 16.0x32.0 px cells, the terminal's are 8x16"),
        "{trace:?}"
    );
    assert_eq!(
        trace.last().unwrap(),
        "hover: a1b2c3 under the pointer stays still: drawn for 16.0x32.0 px cells, the terminal's are 8x16"
    );
    // For these cells: the cell on the card is asked, once.
    hover.done(
        &mut pipe,
        Done::Built {
            card: CARD,
            laid: Ok(((30, 4), (8.0, 16.0))),
        },
    );
    hover.pointer(&mut pipe, 3, 2, || at);
    hover.pointer(&mut pipe, 3, 2, || at);
    assert!(asked(&rx).is_empty(), "not before the pointer rests");
    hover.rest(&pipe, at + super::REST);
    let asks = asked(&rx);
    assert_eq!(asks.len(), 1);
    assert_eq!((asks[0].col, asks[0].row), (3, 1));
    // Off the card, on its text: nothing.
    hover.pointer(&mut pipe, 3, 0, || at);
    assert!(asked(&rx).is_empty());
    // An answer to an ask overtaken is dropped; the latest is shown.
    hover.pointer(&mut pipe, 4, 2, || at);
    hover.rest(&pipe, at + super::REST);
    let latest = asked(&rx).pop().unwrap();
    let answer = |a: &super::Asked| Done::Bubble {
        asked: Box::new(AskedPublic(a.clone())),
        shown: Some((
            super::card::Target { card: 0, hit: 0 },
            vec![piece()],
            "W3\n298".to_string(),
        )),
    };
    hover.done(&mut pipe, answer(&asks[0]));
    let mut out = Vec::new();
    for _ in 0..20 {
        out.extend(pipe.frame(&mut deck, now));
        now += std::time::Duration::from_millis(10);
    }
    assert!(!String::from_utf8_lossy(&out).contains("o=z"));
    hover.done(&mut pipe, answer(&latest));
    let mut out = Vec::new();
    for _ in 0..20 {
        out.extend(pipe.frame(&mut deck, now));
        now += std::time::Duration::from_millis(10);
    }
    assert!(String::from_utf8_lossy(&out).contains("o=z"));
    hover.told(pipe.hover_told());
    let trace = hover.take_trace();
    assert!(
        trace
            .iter()
            .any(|l| l.contains("a1b2c3 \"W3; 298\" placed")),
        "{trace:?}"
    );
    // A new card comes: the bubble goes.
    hover.card(&mut pipe, 0x00b1_b2c3, "b1b2c3");
    let mut out = Vec::new();
    for _ in 0..20 {
        out.extend(pipe.frame(&mut deck, now));
        now += std::time::Duration::from_millis(10);
    }
    assert!(String::from_utf8_lossy(&out).contains("a=d,d=i"));
    assert!(
        pipe.hover_told()
            .iter()
            .any(|t| matches!(t, Told::Gone { serial, .. } if *serial == latest.seq))
    );
}

#[test]
fn a_late_word_of_an_older_bubble_gone_leaves_the_new_one_to_go_with_the_pointer() {
    use super::{AskedPublic, Done, Hover};
    use tiles_term::compose::bubble::Told;
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), false);
    let at = std::time::Instant::now();
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.done(
        &mut pipe,
        Done::Built {
            card: CARD,
            laid: Ok(((30, 4), (8.0, 16.0))),
        },
    );
    let answer = |a: &super::Asked, hit: usize| Done::Bubble {
        asked: Box::new(AskedPublic(a.clone())),
        shown: Some((
            super::card::Target { card: 0, hit },
            vec![piece()],
            format!("mark {hit}"),
        )),
    };
    let mut frames = |pipe: &mut tiles_term::compose::pipe::Pipe| {
        let mut out = Vec::new();
        for _ in 0..20 {
            out.extend(pipe.frame(&mut deck, now));
            now += std::time::Duration::from_millis(10);
        }
        String::from_utf8_lossy(&out).into_owned()
    };
    hover.pointer(&mut pipe, 3, 2, || at);
    hover.rest(&pipe, at + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer(&first, 0));
    assert!(frames(&mut pipe).contains("o=z"));
    hover.told(pipe.hover_told());
    hover.pointer(&mut pipe, 4, 2, || at);
    let second = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer(&second, 1));
    assert!(frames(&mut pipe).contains("o=z"));
    let _ = pipe.hover_told();
    // The first bubble's word comes a turn late, with the second's.
    hover.told(vec![
        Told::Gone {
            serial: first.seq,
            why: "its card moved or changed",
        },
        Told::Placed {
            serial: second.seq,
            bytes: 1,
        },
    ]);
    // Off the card, on its text: the second bubble goes.
    hover.pointer(&mut pipe, 3, 0, || at);
    assert!(frames(&mut pipe).contains("a=d,d=i"));
    assert!(
        pipe.hover_told()
            .iter()
            .any(|t| matches!(t, Told::Gone { serial, .. } if *serial == second.seq))
    );
}

/// A card known and laid out for [`shown`]'s cells, its asks drained.
fn ready_hover() -> (
    tiles_term::compose::pipe::Pipe,
    Deck,
    std::time::Duration,
    super::Hover,
    std::sync::mpsc::Receiver<super::Ask>,
) {
    let (mut pipe, deck, now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = super::Hover::with(Some(tx), false);
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.done(
        &mut pipe,
        super::Done::Built {
            card: CARD,
            laid: Ok(((30, 4), (8.0, 16.0))),
        },
    );
    let _ = rx.try_iter().count();
    (pipe, deck, now, hover, rx)
}

/// The drawing thread's answer to `a`: mark `hit`, or none there.
fn answer_to(a: &super::Asked, hit: Option<usize>) -> super::Done {
    super::Done::Bubble {
        asked: Box::new(super::AskedPublic(a.clone())),
        shown: hit.map(|hit| {
            (
                super::card::Target { card: 0, hit },
                vec![piece()],
                format!("mark {hit}"),
            )
        }),
    }
}

/// The first bytes written from `now` on, a frame 10 ms apart.
fn first_write(
    pipe: &mut tiles_term::compose::pipe::Pipe,
    deck: &mut Deck,
    now: &mut std::time::Duration,
) -> String {
    for _ in 0..20 {
        let out = pipe.frame(deck, *now);
        *now += std::time::Duration::from_millis(10);
        if !out.is_empty() {
            return String::from_utf8_lossy(&out).into_owned();
        }
    }
    String::new()
}

/// The first bubble waits for the pointer to rest [`super::REST`], 150 ms,
/// on one cell of a card (Emil Kowalski's tooltip delay: a pointer passing
/// over a chart raises nothing); a report on the same cell does not start
/// the rest again, one on another cell does. The buttons show at once.
#[test]
fn the_first_bubble_waits_for_the_pointer_to_rest_150_ms() {
    use std::time::Duration;
    use tiles_term::compose::buttons::Button;
    let (mut pipe, _deck, _now, mut hover, rx) = ready_hover();
    hover.offer(&[Button::Save]);
    assert_eq!(super::REST, Duration::from_millis(150));
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    assert_eq!(hover.buttons().len(), 1, "the buttons need no rest");
    assert!(asked(&rx).is_empty(), "no bubble asked before the rest");
    assert_eq!(hover.due(), Some(t0 + super::REST));
    hover.pointer(&mut pipe, 3, 2, || t0 + Duration::from_millis(100));
    assert_eq!(hover.due(), Some(t0 + super::REST), "the same cell");
    let t1 = t0 + Duration::from_millis(120);
    hover.pointer(&mut pipe, 4, 2, || t1);
    assert_eq!(hover.due(), Some(t1 + super::REST), "another cell");
    hover.rest(&pipe, t0 + super::REST);
    hover.rest(&pipe, t1 + Duration::from_millis(149));
    assert!(asked(&rx).is_empty(), "149 ms of rest asks nothing");
    hover.rest(&pipe, t1 + super::REST);
    let asks = asked(&rx);
    assert_eq!(asks.len(), 1);
    assert_eq!((asks[0].col, asks[0].row), (4, 1));
    assert_eq!(hover.due(), None);
    hover.rest(&pipe, t1 + 3 * super::REST);
    assert!(asked(&rx).is_empty(), "asked once");
}

/// Once a bubble is up, the next mark's shows at once, with no second
/// rest, across a cell with no mark between them too.
#[test]
fn once_a_bubble_is_up_the_next_mark_swaps_in_at_once() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    hover.pointer(&mut pipe, 4, 2, || t0 + super::REST);
    let next = asked(&rx);
    assert_eq!(next.len(), 1, "asked at once");
    assert_eq!(hover.due(), None);
    hover.done(&mut pipe, answer_to(&next[0], Some(1)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    // A cell with no mark: the bubble goes, and the mark after it still
    // shows at once.
    hover.pointer(&mut pipe, 5, 2, || t0 + super::REST);
    let gap = asked(&rx).pop().expect("asked at once");
    hover.done(&mut pipe, answer_to(&gap, None));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("a=d,d=i"));
    hover.told(pipe.hover_told());
    hover.pointer(&mut pipe, 6, 2, || t0 + super::REST);
    assert_eq!(asked(&rx).len(), 1, "asked at once after the gap");
}

/// A bubble goes on a cell with no mark, and the pointer stays there for a
/// rest: the swap ends, and the next mark waits for its own rest.
#[test]
fn a_rest_on_no_mark_after_a_bubble_leaves_the_next_mark_to_rest_again() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    let t1 = t0 + 2 * super::REST;
    hover.pointer(&mut pipe, 5, 2, || t1);
    let gap = asked(&rx).pop().expect("a gap cell is asked at once");
    hover.done(&mut pipe, answer_to(&gap, None));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("a=d,d=i"));
    hover.told(pipe.hover_told());
    assert_eq!(hover.due(), Some(t1 + super::REST));
    hover.rest(&pipe, t1 + super::REST);
    assert!(asked(&rx).is_empty(), "a rest on no mark raises nothing");
    let t2 = t1 + 4 * super::REST;
    hover.pointer(&mut pipe, 4, 2, || t2);
    assert!(asked(&rx).is_empty(), "the next mark waits");
    assert_eq!(hover.due(), Some(t2 + super::REST));
    hover.rest(&pipe, t2 + super::REST);
    assert_eq!(asked(&rx).len(), 1, "asked after its own rest");
}

/// A bubble goes on a cell with no mark and the pointer moves on across
/// another before a rest ends, as the loop drives it: the next mark still
/// swaps in at once.
#[test]
fn a_gap_crossed_without_a_rest_keeps_the_swap() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    let step = super::REST
        .checked_sub(std::time::Duration::from_millis(10))
        .unwrap();
    let mut t = t0 + super::REST;
    for col in [5, 6] {
        t += step;
        hover.pointer(&mut pipe, col, 2, || t);
        let gap = asked(&rx).pop().expect("a gap cell is asked at once");
        hover.done(&mut pipe, answer_to(&gap, None));
        let _ = frames(&mut pipe, &mut deck, &mut now);
        hover.told(pipe.hover_told());
        hover.rest(&pipe, t + step);
        assert!(asked(&rx).is_empty());
    }
    t += step;
    hover.pointer(&mut pipe, 7, 2, || t);
    assert_eq!(asked(&rx).len(), 1, "asked at once after the gap");
    assert_eq!(hover.due(), None);
}

/// Two cards shown, a bubble up over the first: one report straight onto
/// the second takes the bubble away in the next write, and the second's
/// cell waits for its own rest.
#[test]
fn a_report_straight_onto_another_card_takes_the_bubble_away_at_once() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let mut text = Vec::new();
    for n in 1..=4 {
        text.extend(format!("[tile:a1b2c3 {n:02}/04]\r\n").into_bytes());
    }
    pipe.feed(&text, now);
    for _ in 0..300 {
        pipe.frame(&mut deck, now);
        while pipe.upload().is_some() {}
        now += std::time::Duration::from_millis(10);
        if pipe
            .shown()
            .is_some_and(|f| f.bands.len() == 2 && f.bands.iter().all(|b| b.step >= b.steps))
            && !pipe.sending()
        {
            break;
        }
    }
    let bands = pipe.shown().unwrap().bands.clone();
    assert_eq!(bands.len(), 2, "two cards shown");
    let (a, b) = (bands[0], bands[1]);
    assert_ne!(a.row, b.row);
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, a.row + 1, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    let t1 = t0 + 2 * super::REST;
    hover.pointer(&mut pipe, 5, b.row + 1, || t1);
    assert!(
        first_write(&mut pipe, &mut deck, &mut now).contains("a=d,d=i"),
        "the first card's bubble goes at once"
    );
    hover.told(pipe.hover_told());
    assert!(asked(&rx).is_empty(), "the other card's cell waits");
    assert_eq!(hover.due(), Some(t1 + super::REST));
    hover.rest(&pipe, t1 + super::REST);
    let next = asked(&rx).pop().expect("asked after its own rest");
    assert_eq!(next.band, b);
}

/// A bubble goes on a cell with no mark, then a frame moves the card: the
/// mark the pointer then comes onto waits for its own rest.
#[test]
fn a_frame_that_moves_the_card_after_a_gap_leaves_the_next_mark_to_rest() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    hover.pointer(&mut pipe, 5, 2, || t0 + super::REST);
    let gap = asked(&rx).pop().expect("a gap cell is asked at once");
    hover.done(&mut pipe, answer_to(&gap, None));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("a=d,d=i"));
    hover.told(pipe.hover_told());
    let before = *pipe.shown().unwrap().bands.first().unwrap();
    pipe.feed(
        b"more\r\nmore\r\nmore\r\nmore\r\nmore\r\nmore\r\nmore\r\nmore\r\n",
        now,
    );
    let _ = frames(&mut pipe, &mut deck, &mut now);
    hover.told(pipe.hover_told());
    let after = *pipe.shown().unwrap().bands.first().unwrap();
    assert_ne!(after.row, before.row, "the card moved");
    let t1 = t0 + 2 * super::REST;
    hover.pointer(&mut pipe, 4, after.row, || t1);
    assert!(asked(&rx).is_empty(), "the mark waits");
    assert_eq!(hover.due(), Some(t1 + super::REST));
    hover.rest(&pipe, t1 + super::REST);
    assert_eq!(asked(&rx).len(), 1, "asked after its own rest");
}

/// Once a bubble is up, the next mark swaps in at once however many cells
/// with no mark the pointer crosses on its way, each answered before the
/// next report.
#[test]
fn a_wide_gap_after_a_bubble_still_swaps_the_next_mark_in_at_once() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    for col in [5, 6, 7] {
        hover.pointer(&mut pipe, col, 2, || t0 + super::REST);
        let gap = asked(&rx).pop().expect("a gap cell is asked at once");
        hover.done(&mut pipe, answer_to(&gap, None));
        let _ = frames(&mut pipe, &mut deck, &mut now);
        hover.told(pipe.hover_told());
    }
    hover.pointer(&mut pipe, 8, 2, || t0 + super::REST);
    assert_eq!(asked(&rx).len(), 1, "asked at once after the wide gap");
    assert_eq!(hover.due(), None);
}

/// After a key takes the bubble away, a rest that ends on no mark raises
/// nothing, and the mark the pointer then moves onto waits for its own
/// rest.
#[test]
fn after_a_key_a_rest_on_no_mark_leaves_the_next_mark_to_rest_again() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.told(pipe.hover_told());
    pipe.hover(None);
    assert!(first_write(&mut pipe, &mut deck, &mut now).contains("a=d,d=i"));
    hover.told(pipe.hover_told());
    let t1 = t0 + 4 * super::REST;
    hover.pointer(&mut pipe, 5, 2, || t1);
    assert!(asked(&rx).is_empty(), "the gap waits for a rest");
    hover.rest(&pipe, t1 + super::REST);
    let gap = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&gap, None));
    let t2 = t1 + 2 * super::REST;
    hover.pointer(&mut pipe, 4, 2, || t2);
    assert!(asked(&rx).is_empty(), "the next mark waits");
    assert_eq!(hover.due(), Some(t2 + super::REST));
}

/// A rest on no mark whose answer the pointer outruns raises nothing: the
/// mark it moves onto before the answer comes waits for its own rest.
#[test]
fn a_mark_reached_before_a_gap_rest_answers_waits_for_its_own_rest() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 5, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let gap = asked(&rx).pop().unwrap();
    let t1 = t0 + super::REST + std::time::Duration::from_millis(5);
    hover.pointer(&mut pipe, 3, 2, || t1);
    assert!(asked(&rx).is_empty(), "the mark waits");
    assert_eq!(hover.due(), Some(t1 + super::REST));
    hover.done(&mut pipe, answer_to(&gap, None));
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    hover.rest(&pipe, t1 + super::REST);
    let mark = asked(&rx).pop().expect("asked after its rest");
    assert_eq!(mark.col, 3, "the mark under the pointer");
}

/// A rest's answer that comes after the pointer moved to another mark
/// shows nothing there: that mark waits for its own rest, and so does the
/// first mark when the pointer comes back to it.
#[test]
fn a_rests_late_answer_shows_no_bubble_once_the_pointer_moved_on() {
    let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let first = asked(&rx).pop().unwrap();
    let t1 = t0 + super::REST + std::time::Duration::from_millis(5);
    hover.pointer(&mut pipe, 4, 2, || t1);
    hover.done(&mut pipe, answer_to(&first, Some(0)));
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    assert!(asked(&rx).is_empty());
    let t2 = t1 + std::time::Duration::from_millis(5);
    hover.pointer(&mut pipe, 3, 2, || t2);
    assert!(asked(&rx).is_empty(), "back on the first mark, it rests");
    assert_eq!(hover.due(), Some(t2 + super::REST));
}

/// A rest that ends on no mark shows nothing, and the mark the pointer
/// then moves onto waits for its own rest.
#[test]
fn a_rest_on_no_mark_leaves_the_next_mark_to_rest_again() {
    let (mut pipe, _deck, _now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 5, 2, || t0);
    hover.rest(&pipe, t0 + super::REST);
    let gap = asked(&rx).pop().unwrap();
    hover.done(&mut pipe, answer_to(&gap, None));
    let t1 = t0 + 2 * super::REST;
    hover.pointer(&mut pipe, 3, 2, || t1);
    assert!(asked(&rx).is_empty());
    assert_eq!(hover.due(), Some(t1 + super::REST));
}

/// Every way a bubble goes takes it in the very next write, and the next
/// bubble then waits for a rest again: a key, paste, press, wheel, focus
/// change or resize (each asks the pipe's bubble away, as the input and
/// the loop do), a new chart, and the pointer leaving the card. A key in
/// the middle of a rest ends that rest with nothing shown.
#[test]
fn each_way_a_bubble_goes_is_at_once_and_the_next_rests_again() {
    for way in [
        "key, press, wheel, focus or resize",
        "a new chart",
        "off the card",
    ] {
        let (mut pipe, mut deck, mut now, mut hover, rx) = ready_hover();
        let t0 = std::time::Instant::now();
        hover.pointer(&mut pipe, 3, 2, || t0);
        hover.rest(&pipe, t0 + super::REST);
        let first = asked(&rx).pop().unwrap();
        hover.done(&mut pipe, answer_to(&first, Some(0)));
        assert!(
            frames(&mut pipe, &mut deck, &mut now).contains("o=z"),
            "{way}"
        );
        hover.told(pipe.hover_told());
        match way {
            "a new chart" => hover.card(&mut pipe, 0x00b1_b2c3, "b1b2c3"),
            "off the card" => hover.pointer(&mut pipe, 3, 0, || t0 + super::REST),
            _ => pipe.hover(None),
        }
        let out = first_write(&mut pipe, &mut deck, &mut now);
        assert!(out.contains("a=d,d=i"), "{way}: {out:?}");
        hover.told(pipe.hover_told());
        let _ = asked(&rx);
        let t1 = t0 + 4 * super::REST;
        hover.pointer(&mut pipe, 4, 2, || t1);
        assert!(asked(&rx).is_empty(), "{way}: the next waits");
        assert_eq!(hover.due(), Some(t1 + super::REST), "{way}");
        hover.rest(&pipe, t1 + super::REST);
        assert_eq!(asked(&rx).len(), 1, "{way}");
    }
    // A key in the middle of a rest.
    let (mut pipe, _deck, _now, mut hover, rx) = ready_hover();
    let t0 = std::time::Instant::now();
    hover.pointer(&mut pipe, 3, 2, || t0);
    pipe.hover(None);
    hover.rest(&pipe, t0 + super::REST);
    assert!(asked(&rx).is_empty(), "the key ended the rest");
    assert_eq!(hover.due(), None);
}

/// The cost of motion on the loop (ADR-173): a storm of 1,000 motion
/// reports a second over a settled card while the agent writes a frame
/// every 16 ms, against the same stream with no motion. Run in release:
/// `cargo test --release -p tiles-cli --lib motion_storm -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement; run by hand in release"]
fn motion_storm_costs_the_loop_little() {
    use crate::wrap::compose::input::Input;
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};
    let run = |motion: bool| {
        let (mut pipe, mut deck, mut now) = shown();
        pipe.router.ledger.hover(true);
        let _ = pipe.mouse();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut hover = super::Hover::with(Some(tx), false);
        hover.card(&mut pipe, CARD, "a1b2c3");
        hover.done(
            &mut pipe,
            super::Done::Built {
                card: CARD,
                laid: Ok(((30, 4), (8.0, 16.0))),
            },
        );
        let mut input = Input::default();
        let reports: Vec<Vec<u8>> = (0..10_000u32)
            .map(|ms| {
                format!("\x1b[<35;{};{}M", 1 + (ms / 7) % 28, 3 + (ms / 200) % 3).into_bytes()
            })
            .collect();
        let frames: Vec<Vec<u8>> = (0..10_000u32)
            .step_by(16)
            .map(|ms| {
                // A streaming reply's frame: four rows of text under the
                // card, written again in one synchronized update.
                let mut frame = String::from("\x1b[?2026h");
                for row in 8..=11 {
                    let text = format!("row {row} at {ms} ms ").repeat(3);
                    let _ = write!(frame, "\x1b[{row};1H{text:<59.59}");
                }
                frame.push_str("\x1b[?2026l");
                frame.into_bytes()
            })
            .collect();
        let started = Instant::now();
        // Ten seconds of session: a frame of the agent's every 16 ms, a
        // report every ms.
        for ms in 0..10_000u32 {
            if motion {
                let _ = input.take(&reports[ms as usize], &mut pipe, now);
                if let Some((c, r)) = input.pointed() {
                    hover.pointer(&mut pipe, c, r, Instant::now);
                }
                while rx.try_recv().is_ok() {}
            }
            if ms % 16 == 0 {
                pipe.feed(&frames[ms as usize / 16], now);
                let _ = pipe.frame(&mut deck, now);
            }
            now += Duration::from_millis(1);
        }
        started.elapsed()
    };
    let (mut with, mut without) = (Vec::new(), Vec::new());
    for _ in 0..15 {
        without.push(run(false));
        with.push(run(true));
    }
    // The least of each: a busy host only ever adds to a run's time.
    with.sort();
    without.sort();
    let (w, wo) = (with[0], without[0]);
    let per = (w.saturating_sub(wo)).as_secs_f64() * 1e6 / 10_000.0;
    let rise = (w.as_secs_f64() / wo.as_secs_f64() - 1.0) * 100.0;
    println!(
        "10 s of session: {wo:?} with no motion, {w:?} with 1,000 reports a second \
         (+{rise:.1}%); {per:.2} µs a report, {:.3}% of a core",
        per / 1e6 * 1000.0 * 100.0
    );
}

#[test]
fn the_trace_says_when_the_agents_modes_leave_no_motion_to_read() {
    let (mut pipe, mut deck, mut now) = shown();
    let mut hover = super::Hover::with(None, true);
    pipe.router.ledger.hover(true);
    let _ = pipe.mouse();
    hover.heard(&pipe);
    assert_eq!(
        hover.take_trace(),
        Vec::<String>::new(),
        "Tiles' own: heard"
    );
    for (bytes, line) in [
        (
            "\x1b[?1049h\x1b[?1000h\x1b[?1006h",
            "hover: no card answers the pointer: the agent asks no pointer motion",
        ),
        ("\x1b[?1003h", "hover: the pointer is reported again"),
        (
            "\x1b[?1003l\x1b[?1000l",
            "hover: no card answers the pointer: the agent has the mouse off on its own screen",
        ),
    ] {
        pipe.feed(bytes.as_bytes(), now);
        for _ in 0..10 {
            now += std::time::Duration::from_millis(20);
            let _ = pipe.frame(&mut deck, now);
        }
        let _ = pipe.mouse();
        hover.heard(&pipe);
        hover.heard(&pipe);
        assert_eq!(hover.take_trace(), [line.to_string()], "{bytes:?}");
    }
}

/// The frames written over 200 ms from `now`.
fn frames(
    pipe: &mut tiles_term::compose::pipe::Pipe,
    deck: &mut Deck,
    now: &mut std::time::Duration,
) -> String {
    let mut out = Vec::new();
    for _ in 0..20 {
        out.extend(pipe.frame(deck, *now));
        *now += std::time::Duration::from_millis(10);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The actions asked since the last call: (card, id, button).
fn acts(
    rx: &std::sync::mpsc::Receiver<super::Ask>,
) -> Vec<(u32, String, tiles_term::compose::buttons::Button)> {
    rx.try_iter()
        .filter_map(|a| match a {
            super::Ask::Act { card, id, button } => Some((card, id, button)),
            _ => None,
        })
        .collect()
}

#[test]
fn copy_is_offered_where_the_clipboard_takes_a_picture_and_download_everywhere() {
    use tiles_term::compose::buttons::Button::{Copy, Save};
    let want = if cfg!(target_os = "macos") {
        vec![Copy, Save]
    } else {
        vec![Save]
    };
    assert_eq!(super::offered(), want);
}

#[test]
fn the_buttons_show_over_the_card_under_the_pointer_and_go_off_it() {
    use super::Hover;
    use tiles_term::compose::buttons::{Button, IDS};
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), true);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    // A card whose id is not yet known has no buttons: nothing to act on.
    hover.pointer(&mut pipe, 3, 2, || at);
    assert_eq!(hover.buttons(), []);
    hover.card(&mut pipe, CARD, "a1b2c3");
    let _ = rx.try_iter().count();
    // Known, and not yet laid out: the buttons need no layout. The card is
    // 30 columns at column 0, its top row screen row 1.
    hover.pointer(&mut pipe, 3, 2, || at);
    assert_eq!(
        hover.buttons(),
        [(Button::Copy, 26, 1), (Button::Save, 28, 1)]
    );
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains("\x1b[2;27H\x1b_Ga=T,f=32,o=z"), "{out:?}");
    assert!(out.contains("\x1b[2;29H\x1b_Ga=T,f=32,o=z"), "{out:?}");
    // Two cells of 8x16 px each.
    assert!(out.contains("s=16,v=16"), "{out:?}");
    for id in IDS {
        assert!(out.contains(&format!("i={id}")), "{out:?}");
    }
    // Moving over the same card changes nothing.
    hover.pointer(&mut pipe, 20, 4, || at);
    assert_eq!(hover.buttons().len(), 2);
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    // Onto the text above it: gone.
    hover.pointer(&mut pipe, 3, 0, || at);
    assert_eq!(hover.buttons(), []);
    let out = frames(&mut pipe, &mut deck, &mut now);
    for id in IDS {
        assert!(out.contains(&format!("a=d,d=i,q=2,i={id}")), "{out:?}");
    }
    // Only Download offered: it alone, at the card's right edge.
    hover.offer(&[Button::Save]);
    hover.pointer(&mut pipe, 3, 2, || at);
    assert_eq!(hover.buttons(), [(Button::Save, 28, 1)]);
    // No click asked anything.
    assert_eq!(acts(&rx), []);
}

#[test]
fn a_click_on_a_button_asks_its_action_for_the_card_and_shows_what_came_of_it() {
    use super::{Done, Hover};
    use tiles_term::compose::buttons::{Button, IDS};
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), true);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    // No buttons shown: a click asks nothing.
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), []);
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.pointer(&mut pipe, 3, 2, || at);
    frames(&mut pipe, &mut deck, &mut now);
    let _ = hover.take_trace();
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), [(CARD, "a1b2c3".to_string(), Button::Save)]);
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Save,
            said: Ok("Saved card a1b2c3 to /home/alice/Downloads/signups-a1b2c3.png".into()),
        },
    );
    let trace = hover.take_trace();
    assert_eq!(
        trace,
        ["hover: a1b2c3 saved: Saved card a1b2c3 to /home/alice/Downloads/signups-a1b2c3.png"]
    );
    // Download shows it is done: it alone is sent again.
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains(&format!("i={}", IDS[1])), "{out:?}");
    assert!(!out.contains(&format!("i={}", IDS[0])), "{out:?}");
    // A copy that fails says why, and Copy shows it failed.
    hover.click(&mut pipe, Button::Copy);
    assert_eq!(acts(&rx), [(CARD, "a1b2c3".to_string(), Button::Copy)]);
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Copy,
            said: Err("no pasteboard\x1b]0;x\x07".into()),
        },
    );
    let trace = hover.take_trace();
    assert_eq!(trace.len(), 1, "{trace:?}");
    assert!(
        trace[0].starts_with("hover: a1b2c3 not copied: no pasteboard"),
        "{trace:?}"
    );
    assert!(
        !trace[0].contains('\x1b') && !trace[0].contains('\x07'),
        "{trace:?}"
    );
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains(&format!("i={}", IDS[0])), "{out:?}");
    // Off the card and back: both show as at first.
    hover.pointer(&mut pipe, 3, 0, || at);
    frames(&mut pipe, &mut deck, &mut now);
    hover.pointer(&mut pipe, 3, 2, || at);
    let back = frames(&mut pipe, &mut deck, &mut now);
    hover.pointer(&mut pipe, 3, 0, || at);
    frames(&mut pipe, &mut deck, &mut now);
    let (mut fresh, mut fdeck, mut fnow) = shown();
    let (ftx, _frx) = std::sync::mpsc::channel();
    let mut first = Hover::with(Some(ftx), false);
    first.offer(&[Button::Copy, Button::Save]);
    first.card(&mut fresh, CARD, "a1b2c3");
    first.pointer(&mut fresh, 3, 2, || at);
    let at_first = frames(&mut fresh, &mut fdeck, &mut fnow);
    let pictures = |s: &str| -> Vec<String> {
        s.split("\x1b_G")
            .filter(|c| c.contains("a=T"))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(pictures(&back), pictures(&at_first));
    // A word for a card no longer under the pointer changes no button.
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Save,
            said: Ok("Saved card a1b2c3 to /x.png".into()),
        },
    );
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
}

#[test]
fn a_click_on_buttons_a_frame_took_away_asks_nothing_and_forgets_the_card() {
    use super::{Done, Hover};
    use tiles_term::compose::buttons::Button;
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), false);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.pointer(&mut pipe, 3, 2, || at);
    // Asked, not yet written: nothing on screen to click.
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), []);
    frames(&mut pipe, &mut deck, &mut now);
    assert_eq!(pipe.buttons_at().len(), 2, "shown");
    // A line above the card moves it a row down: the frame takes the
    // buttons away, and a click read before the pointer moved acts on none.
    pipe.feed(b"\x1b[H\x1b[L", now);
    frames(&mut pipe, &mut deck, &mut now);
    assert_eq!(pipe.buttons_at(), []);
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), []);
    assert_eq!(hover.buttons(), [], "the card is forgotten");
    // A word come late for it shows no button.
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Save,
            said: Ok("Saved card a1b2c3 to /x.png".into()),
        },
    );
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
}

/// A button's picture as the kitty command that places it carries it, at
/// [`shown`]'s 8x16 px cell.
fn look(
    button: tiles_term::compose::buttons::Button,
    state: tiles_term::compose::buttons::State,
) -> String {
    tiles_term::b64::encode(&super::buttons::picture(button, state, (8, 16)).2)
}

/// A press shows at once that it was heard (Emil Kowalski's press
/// feedback, as a plate: a scale of a two-cell picture is under a pixel):
/// the pressed button is sent again alone, pressed, in the first frame
/// after the press, and stays pressed until its action answers, when its
/// done or failed look replaces it.
#[test]
fn a_press_shows_the_button_pressed_until_its_action_answers() {
    use super::{Done, Hover};
    use tiles_term::compose::buttons::{Button, IDS, State};
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), false);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.pointer(&mut pipe, 3, 2, || at);
    let first = frames(&mut pipe, &mut deck, &mut now);
    assert!(
        first.contains(&look(Button::Save, State::Ready)),
        "{first:?}"
    );
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), [(CARD, "a1b2c3".to_string(), Button::Save)]);
    let next = String::from_utf8_lossy(&pipe.frame(&mut deck, now)).into_owned();
    now += std::time::Duration::from_millis(10);
    assert!(
        next.contains(&format!("i={}", IDS[1])),
        "Download is sent again in the frame after the press: {next:?}"
    );
    assert!(!next.contains(&format!("i={}", IDS[0])), "{next:?}");
    assert!(
        next.contains(&look(Button::Save, State::Pressed)),
        "Download shows pressed: {next:?}"
    );
    // While its action runs it stays pressed: moving over the card sends
    // nothing again.
    hover.pointer(&mut pipe, 20, 4, || at);
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    assert_eq!(pipe.buttons_at().len(), 2);
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Save,
            said: Ok("Saved card a1b2c3 to /x.png".into()),
        },
    );
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains(&look(Button::Save, State::Done)), "{out:?}");
    assert!(!out.contains(&format!("i={}", IDS[0])), "{out:?}");
    // A copy that fails: pressed, then failed.
    hover.click(&mut pipe, Button::Copy);
    assert_eq!(acts(&rx), [(CARD, "a1b2c3".to_string(), Button::Copy)]);
    let out = String::from_utf8_lossy(&pipe.frame(&mut deck, now)).into_owned();
    now += std::time::Duration::from_millis(10);
    assert!(out.contains(&look(Button::Copy, State::Pressed)), "{out:?}");
    assert!(!out.contains(&format!("i={}", IDS[1])), "{out:?}");
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Copy,
            said: Err("no pasteboard".into()),
        },
    );
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains(&look(Button::Copy, State::Failed)), "{out:?}");
}

/// A press that asks nothing (no button the frame shows there) shows no
/// pressed button.
#[test]
fn a_press_that_asks_nothing_shows_nothing_pressed() {
    use super::Hover;
    use tiles_term::compose::buttons::Button;
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), false);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.pointer(&mut pipe, 3, 2, || at);
    // Laid out, not yet written: the press acts on nothing.
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx), []);
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(
        !out.contains(&look(
            Button::Save,
            tiles_term::compose::buttons::State::Pressed
        )),
        "{out:?}"
    );
}

/// A pressed button still goes at once when the pointer leaves the card,
/// in the next frame's write; an answer come after that shows nothing,
/// and the buttons come back as at first.
#[test]
fn a_pressed_button_goes_at_once_when_the_pointer_leaves() {
    use super::{Done, Hover};
    use tiles_term::compose::buttons::{Button, IDS, State};
    let (mut pipe, mut deck, mut now) = shown();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut hover = Hover::with(Some(tx), false);
    hover.offer(&[Button::Copy, Button::Save]);
    let at = std::time::Instant::now();
    hover.card(&mut pipe, CARD, "a1b2c3");
    hover.pointer(&mut pipe, 3, 2, || at);
    frames(&mut pipe, &mut deck, &mut now);
    hover.click(&mut pipe, Button::Save);
    assert_eq!(acts(&rx).len(), 1);
    let out = frames(&mut pipe, &mut deck, &mut now);
    assert!(out.contains(&look(Button::Save, State::Pressed)), "{out:?}");
    // Off the card: both go in the very next frame.
    hover.pointer(&mut pipe, 3, 0, || at);
    assert_eq!(hover.buttons(), []);
    let next = String::from_utf8_lossy(&pipe.frame(&mut deck, now)).into_owned();
    now += std::time::Duration::from_millis(10);
    for id in IDS {
        assert!(next.contains(&format!("a=d,d=i,q=2,i={id}")), "{next:?}");
    }
    assert_eq!(pipe.buttons_at(), []);
    // The answer, come late, places nothing.
    hover.done(
        &mut pipe,
        Done::Acted {
            card: CARD,
            button: Button::Save,
            said: Ok("Saved card a1b2c3 to /x.png".into()),
        },
    );
    assert!(!frames(&mut pipe, &mut deck, &mut now).contains("o=z"));
    // Back onto the card: both as at first, nothing pressed.
    hover.pointer(&mut pipe, 3, 2, || at);
    let back = frames(&mut pipe, &mut deck, &mut now);
    assert!(back.contains(&look(Button::Copy, State::Ready)), "{back:?}");
    assert!(back.contains(&look(Button::Save, State::Ready)), "{back:?}");
}

#[test]
fn each_buttons_picture_fills_its_two_cells_and_each_looks_different() {
    use std::io::Read as _;
    use tiles_term::compose::buttons::{Button, State};
    let mut seen = Vec::new();
    for cell in [(8, 16), (9, 20), (18, 38)] {
        for button in [Button::Copy, Button::Save] {
            for state in [State::Ready, State::Pressed, State::Done, State::Failed] {
                let (w, h, zlib) = super::buttons::picture(button, state, cell);
                assert_eq!(
                    (w, h),
                    (2 * u32::from(cell.0), u32::from(cell.1)),
                    "{button:?} {state:?}"
                );
                let mut rgba = Vec::new();
                flate2::read::ZlibDecoder::new(zlib.as_slice())
                    .read_to_end(&mut rgba)
                    .unwrap();
                assert_eq!(rgba.len(), (w * h * 4) as usize);
                assert!(
                    rgba.chunks(4).any(|px| px[3] > 0),
                    "{button:?} {state:?} is clear all over"
                );
                if cell == (9, 20) {
                    assert!(
                        !seen.contains(&rgba),
                        "{button:?} {state:?} looks like another"
                    );
                    seen.push(rgba);
                }
            }
        }
    }
}
