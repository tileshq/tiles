//! What the pipe keeps to itself and gives back, by its bytes alone: each
//! line here is one a mutant of the code lived through.
#![cfg(feature = "compose")]

use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

const ID: &str = "a1b2c3";

fn image() -> CardId {
    kitty::image_id(u64::from_str_radix(ID, 16).unwrap())
}

/// One card, new at the first frame, and how often it was looked up.
#[derive(Default)]
struct One {
    told: bool,
    asked: usize,
    /// A card named on screen may still arrive.
    missing: bool,
}

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((20, 3))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.asked += 1;
        (id == ID).then(|| Card {
            id: image(),
            cols: 20,
            rows: 3,
        })
    }
    fn missing(&mut self) -> bool {
        self.missing
    }
    fn fresh(&mut self) -> Vec<CardId> {
        (!std::mem::replace(&mut self.told, true))
            .then(image)
            .into_iter()
            .collect()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn pipe() -> Pipe {
    let facts = Facts::default();
    let sink = sink::make_for(Sink::PlaceholderKitty, 0, 7, &facts);
    Pipe::new((10, 40), facts, sink, None)
}

fn block() -> String {
    (1..=3)
        .map(|n| format!("[tile:{ID} {n:02}/03]\r\n"))
        .collect::<Vec<_>>()
        .concat()
}

/// A card on screen and modes of the agent's on, and the id of the picture
/// sent of it.
fn with_a_card(deck: &mut One) -> (Pipe, u32) {
    let mut p = pipe();
    p.feed(b"\x1b[?1049h\x1b[2J\x1b[H\x1b[?1002h\x1b[?2004h", ms(0));
    p.feed(block().as_bytes(), ms(0));
    let mut out = Vec::new();
    for n in 0..40 {
        out.extend(p.frame(deck, ms(n * 20)));
        while let Some(more) = p.upload() {
            out.extend(more);
        }
    }
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains(kitty::PLACEHOLDER), "the card is on screen");
    assert_eq!(p.failures(), 0, "nothing failed on the way");
    let sent = out
        .split("\x1b_G")
        .filter_map(|c| c.split([';', '\x1b']).next())
        .filter(|head| head.starts_with("a=T") && head.contains("U=1"))
        .filter_map(|head| head.split(',').find_map(|k| k.strip_prefix("i=")))
        .map(|i| i.parse().unwrap())
        .collect::<Vec<u32>>();
    assert_eq!(sent.len(), 1, "one picture of the card: {sent:?}");
    (p, sent[0])
}

#[test]
fn every_way_out_undoes_the_agents_modes_or_keeps_them_for_the_next_writer() {
    for (name, undone) in [("leave", true), ("suspend", true), ("hand over", false)] {
        let (mut p, picture) = with_a_card(&mut One::default());
        let out = match name {
            "leave" => p.leave(),
            "suspend" => p.suspend(),
            _ => p.hand_over(),
        };
        let out = String::from_utf8(out).unwrap();
        for mode in ["\x1b[?1002l", "\x1b[?2004l"] {
            assert_eq!(out.contains(mode), undone, "{name} {mode:?}: {out:?}");
        }
        let gone = String::from_utf8(kitty::delete(picture)).unwrap();
        assert_eq!(out.matches(&gone).count(), 1, "{name}: the picture goes");
        assert!(out.contains("\x1b[m"), "{name}: no colour stays");
        // Nothing the second time, whatever is asked.
        if name != "suspend" {
            assert_eq!((p.leave(), p.suspend(), p.hand_over()), Default::default());
        }
    }
}

#[test]
fn a_half_drawn_update_is_not_shown_and_the_frame_before_it_stands() {
    let mut p = pipe();
    p.feed(b"whole", ms(0));
    p.frame(&mut One::default(), ms(0));
    p.feed(b"\x1b[?2026h\x1b[H\x1b[2Jhalf", ms(10));
    assert_eq!(p.frame(&mut One::default(), ms(20)), b"");
    assert_eq!(p.shown().unwrap().cells[0].text.as_str(), "w");
    p.feed(b"\x1b[?2026l", ms(30));
    let out = p.frame(&mut One::default(), ms(40));
    assert!(String::from_utf8(out).unwrap().contains("half"));
}

#[test]
fn the_cursor_is_hidden_while_the_view_is_scrolled_up() {
    let mut p = pipe();
    let lines: Vec<String> = (0..60).map(|n| format!("line {n}\r\n")).collect();
    p.feed(lines.concat().as_bytes(), ms(0));
    p.frame(&mut One::default(), ms(0));
    assert!(p.shown().unwrap().cursor.shown);
    p.scroll(5);
    p.frame(&mut One::default(), ms(20));
    assert!(!p.shown().unwrap().cursor.shown);
    p.typed();
    p.frame(&mut One::default(), ms(40));
    assert!(p.shown().unwrap().cursor.shown);
}

#[test]
fn a_card_is_looked_up_once_a_frame_however_many_rows_name_it() {
    let mut p = pipe();
    p.feed(b"\x1b[?1049h\x1b[2J\x1b[H", ms(0));
    for _ in 0..3 {
        p.feed(block().as_bytes(), ms(0));
    }
    let mut deck = One {
        told: true,
        ..One::default()
    };
    p.frame(&mut deck, ms(1000));
    // The agent's screen, and once more where a held one is placed.
    assert!((1..=2).contains(&deck.asked), "{} look-ups", deck.asked);
}

#[test]
fn the_agent_is_told_once_to_draw_again() {
    // Wide characters in one column are a panic of the model's where
    // overflow is checked, and not elsewhere.
    let mut p = Pipe::new(
        (4, 1),
        Facts::default(),
        sink::make_for(Sink::PlaceholderKitty, 0, 7, &Facts::default()),
        None,
    );
    let first = p.feed("\u{754c}\u{754c}".as_bytes(), ms(0)).redraw;
    let failed = p.failures();
    let again = p.feed(b"a", ms(10)).redraw;
    assert_eq!(first, failed > 0);
    assert_eq!(again, p.failures() > failed, "only for a new failure");
}

#[test]
fn an_update_opened_again_keeps_its_first_time() {
    let mut p = pipe();
    p.feed(b"whole", ms(0));
    p.frame(&mut One::default(), ms(0));
    p.feed(b"\x1b[?2026hhalf", ms(10));
    p.feed(b"\x1b[?2026h", ms(900));
    assert_eq!(p.due(), Some(ms(1010)), "a second from the first");
}

#[test]
fn a_scrolled_view_is_due_and_a_resize_drops_a_hold() {
    let mut p = pipe();
    let lines: Vec<String> = (0..60).map(|n| format!("line {n}\r\n")).collect();
    p.feed(lines.concat().as_bytes(), ms(0));
    p.frame(&mut One::default(), ms(0));
    assert_eq!(p.due(), None);
    p.scroll(-3);
    assert_eq!(p.due(), None, "it is at its end");
    p.scroll(3);
    assert!(p.due().is_some_and(|d| d <= ms(8)), "{:?}", p.due());
    let mut p = pipe();
    p.feed(b"\x1b[?1049h\x1b[2J\x1b[Habove\r\n", ms(0));
    p.frame(&mut One::default(), ms(0));
    p.feed(format!("[tile:{ID} 01/03]\r\n").as_bytes(), ms(20));
    p.frame(&mut One::default(), ms(20));
    assert!(p.shown().unwrap().held);
    p.resize(10, 30, ms(40));
    p.frame(&mut One::default(), ms(60));
    let notes = p.scene.notes().concat();
    assert!(notes.contains("resized"), "{notes:?}");
}

#[test]
fn a_card_that_may_arrive_is_looked_for_until_the_screen_has_stood_still() {
    let mut p = pipe();
    let mut deck = One {
        missing: true,
        ..One::default()
    };
    p.feed(b"[tile:abcdef 01/03]\r\n[tile:abcdef 02/03]\r\n", ms(0));
    p.frame(&mut deck, ms(0));
    let mut now = 0;
    while let Some(due) = p.due().filter(|_| now < 60_000) {
        now = u64::try_from(due.as_millis()).unwrap().max(now + 1);
        p.frame(&mut deck, ms(now));
    }
    assert!((5_000..30_000).contains(&now), "looked for until {now} ms");
    p.feed(b"more", ms(40_000));
    p.frame(&mut deck, ms(40_000));
    assert!(p.due().is_some(), "and again after a change");
    deck.missing = false;
    p.frame(&mut deck, ms(40_100));
    assert_eq!(p.due(), None);
}

#[test]
fn the_last_whole_update_is_shown_when_another_has_begun() {
    let mut p = pipe();
    p.frame(&mut One::default(), ms(0));
    p.feed(
        b"\x1b[?2026hone\x1b[?2026l\x1b[?2026h\x1b[2J\x1b[Hhalf",
        ms(10),
    );
    p.frame(&mut One::default(), ms(20));
    let row: String = p.shown().unwrap().cells[..3]
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(row, "one");
}

#[test]
fn a_view_scrolled_up_shows_the_lines_above_and_comes_back() {
    let mut p = pipe();
    let lines: Vec<String> = (0..60).map(|n| format!("line {n}\r\n")).collect();
    p.feed(lines.concat().as_bytes(), ms(0));
    let first = |p: &mut Pipe, at: u64| {
        p.frame(&mut One::default(), ms(at));
        let cells = &p.shown().unwrap().cells[..8];
        cells.iter().map(|c| c.text.as_str()).collect::<String>()
    };
    let live = first(&mut p, 0);
    p.scroll(5);
    let up = first(&mut p, 20);
    assert_ne!(up, live);
    p.typed();
    assert_eq!(first(&mut p, 40), live);
}

#[test]
fn the_mouse_is_tiles_own_on_the_agents_main_screen_alone() {
    let mut p = pipe();
    p.feed(b"text", ms(0));
    p.frame(&mut One::default(), ms(0));
    assert!(!p.owns_mouse());
    assert_ne!(p.mouse(), b"");
    assert!(p.owns_mouse());
    p.feed(b"\x1b[?1049h", ms(20));
    p.frame(&mut One::default(), ms(20));
    assert_ne!(p.mouse(), b"");
    assert!(!p.owns_mouse());
}

#[test]
fn a_block_never_goes_on_in_another_cards_rows() {
    let mut p = pipe();
    let mut deck = One::default();
    p.feed(b"\x1b[?1049h\x1b[2J\x1b[H", ms(0));
    p.feed(
        format!("[tile:{ID} 01/03]\r\n[tile:ffffff 02/03]\r\n[tile:ffffff 03/03]\r\n").as_bytes(),
        ms(0),
    );
    for n in 0..400 {
        p.frame(&mut deck, ms(n * 20));
        p.upload();
    }
    let rows: u16 = p.shown().unwrap().bands.iter().map(|b| b.rows).sum();
    assert!(rows <= 1, "{:?}", p.shown().unwrap().bands);
}
