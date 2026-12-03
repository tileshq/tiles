//! The pipe's own rules: when a frame is due, what is written outside one,
//! and how the terminal comes back.

use std::time::Duration;

use super::{Deck, FLOOR, Pipe, SYNC_WAIT, say};
use crate::compose::facts::Facts;
use crate::compose::frame::Card;
use crate::compose::sink::precut::Precut;
use crate::compose::types::{Art, Band, CardId, Cell, Colour, Frame};

struct None_;

impl Art for None_ {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        None
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        None
    }
}

impl Deck for None_ {
    fn card(&mut self, _: &str) -> Option<Card> {
        None
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        Vec::new()
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn pipe() -> Pipe {
    Pipe::new((6, 20), Facts::default(), Box::new(Precut::new(0)), None)
}

#[test]
fn a_frame_is_due_at_once_then_no_closer_than_the_floor_and_not_when_idle() {
    let mut p = pipe();
    p.feed(b"a", ms(5));
    assert!(p.due().is_some_and(|d| d <= ms(5)));
    p.frame(&mut None_, ms(5));
    assert_eq!(p.due(), None, "idle");
    p.feed(b"b", ms(6));
    assert_eq!(p.due(), Some(ms(5) + FLOOR));
}

#[test]
fn an_update_left_open_is_composed_after_a_second() {
    let mut p = pipe();
    p.feed(b"a", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h", ms(10));
    p.feed(b"half", ms(11));
    assert_eq!(p.due(), Some(ms(10) + SYNC_WAIT));
    p.feed(b"\x1b[?2026l", ms(12));
    assert_eq!(p.due(), Some(ms(12).min(FLOOR)));
}

/// The frame's text, a line a row.
fn text_of(f: &Frame) -> Vec<String> {
    (0..f.rows)
        .map(|y| f.row(y).iter().map(|c| c.text.as_str()).collect::<String>())
        .map(|r| r.trim_end().to_string())
        .collect()
}

#[test]
fn a_resize_inside_an_open_update_waits_for_its_end() {
    let mut p = pipe();
    p.feed(b"\x1b[Hold", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h\x1b[2J\x1b[Hne", ms(100));
    p.again();
    assert!(!p.resize(4, 20, ms(102)));
    // Nothing is due until the update ends, and a frame asked for anyway
    // draws nothing.
    assert_eq!(p.due(), Some(ms(100) + SYNC_WAIT));
    assert_eq!(p.frame(&mut None_, ms(103)), b"");
    assert_eq!(text_of(p.shown().unwrap())[0], "old");
    p.feed(b"w\x1b[?2026l", ms(104));
    assert!(p.due().is_some_and(|d| d <= ms(104)));
    assert_ne!(p.frame(&mut None_, ms(104)), b"");
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "new"));
}

#[test]
fn a_resize_inside_an_update_left_open_is_drawn_after_a_second() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.feed(b"\x1b[?2026h\x1b[2J\x1b[Hhalf", ms(100));
    p.resize(4, 20, ms(102));
    assert_eq!(p.due(), Some(ms(100) + SYNC_WAIT));
    assert_ne!(p.frame(&mut None_, ms(100) + SYNC_WAIT), b"");
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "half"));
}

#[test]
fn a_resize_outside_an_update_is_drawn_at_once() {
    let mut p = pipe();
    p.feed(b"old", ms(0));
    p.frame(&mut None_, ms(0));
    p.resize(4, 20, ms(100));
    assert!(p.due().is_some_and(|d| d <= ms(100)));
    p.frame(&mut None_, ms(100));
    let f = p.shown().unwrap();
    assert_eq!((f.rows, text_of(f)[0].as_str()), (4, "old"));
}

#[test]
fn leaving_gives_the_screen_back_once_and_prints_no_marker() {
    let mut p = pipe();
    p.feed(
        b"before\r\n[tile:5fab86 01/02] A\r\n[tile:5fab86 02/02]\r\n",
        ms(0),
    );
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.leave()).unwrap();
    assert_eq!(out.matches("\x1b[?1049l").count(), 1);
    assert!(out.contains("before"), "{out:?}");
    assert!(!out.contains("[tile:"), "{out:?}");
    assert_eq!(p.leave(), b"");
}

#[test]
fn the_print_at_the_end_stops_at_the_agents_cursor() {
    // (what the agent leaves on its main screen, the lines printed)
    for (drawn, lines) in [
        // OpenCode's end: a blank line before the prompt.
        ("title\r\n  name\r\n\r\n", "title|  name|"),
        ("title\r\n", "title"),
        // No line end: the prompt starts a line of its own.
        ("title\r\n^C", "title|^C"),
        // A card's rows at the end are no lines.
        (
            "text\r\n[tile:5fab86 01/02]\r\n[tile:5fab86 02/02]\r\n",
            "text",
        ),
        ("\r\n\r\n", ""),
        ("", ""),
        ("\x1b[?1049h\x1b[2Jfull", ""),
    ] {
        let mut p = pipe();
        p.feed(drawn.as_bytes(), ms(0));
        p.frame(&mut None_, ms(0));
        let out = String::from_utf8(p.leave()).unwrap();
        let tail = out.rsplit("\x1b[?1049l").next().unwrap();
        let tail = tail
            .replace("\x1b[?7l", "")
            .replace("\x1b[?7h", "")
            .replace("\x1b[m", "");
        let want = if lines.is_empty() {
            String::new()
        } else {
            lines.replace('|', "\r\n") + "\r\n"
        };
        assert_eq!(tail.replace("\x1b[3G", "  "), want, "{drawn:?}");
    }
}

#[test]
fn the_scroll_line_takes_the_last_row_and_cuts_a_card_there() {
    let band = |row, rows| Band {
        card: 1,
        row,
        col: 0,
        rows,
        cols: 4,
        first: 0,
        card_rows: rows,
        card_cols: 4,
        step: 0,
        steps: 0,
        surround: Colour::Default,
    };
    let mut f = Frame {
        rows: 3,
        cols: 20,
        cells: vec![Cell::default(); 60],
        bands: vec![band(1, 2), band(2, 1)],
        ..Frame::default()
    };
    say(&mut f, "12 lines up");
    assert_eq!(f.bands.len(), 1);
    assert_eq!(f.bands[0].rows, 1);
    assert_eq!(f.row(2)[0].text.as_str(), "1");
    assert!(f.row(2)[2].text.is_blank());
}

#[test]
fn a_hand_over_frees_the_pictures_keeps_the_agents_modes_and_never_leaves_again() {
    let mut p = pipe();
    p.feed(b"\x1b[?1049h\x1b[?2004hfull", ms(0));
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.hand_over()).unwrap();
    assert!(out.ends_with("\x1b[H\x1b[2J"), "an empty screen: {out:?}");
    assert!(
        out.contains("\x1b[?25h") && out.contains("\x1b[?7h"),
        "{out:?}"
    );
    assert!(!out.contains("\x1b[?2004l"), "the agent's paste stays");
    assert!(!out.contains("\x1b[?1049l"), "and its screen");
    assert_eq!(p.leave(), b"", "the painter's screen now");
    let mut p = pipe();
    p.feed(b"on its main screen", ms(0));
    p.frame(&mut None_, ms(0));
    let out = String::from_utf8(p.hand_over()).unwrap();
    assert!(out.ends_with("\x1b[?1049l"), "the terminal's own: {out:?}");
}

#[test]
fn a_kept_failure_count_hands_over_on_the_fourth_not_the_third() {
    let mut p = pipe();
    p.panics = super::MAX_REBUILDS;
    assert!(!p.failed());
    p.panics += 1;
    assert!(p.failed());
}

#[test]
fn a_warning_sign_is_as_wide_as_the_terminal_named_at_the_start_draws_it() {
    let at = |version: &str| {
        let facts = Facts {
            version: Some(version.to_string()),
            ..Facts::default()
        };
        let mut p = Pipe::new((6, 20), facts, Box::new(Precut::new(0)), None);
        p.feed("\u{26a0}\u{fe0f}x".as_bytes(), ms(0));
        p.frame(&mut None_, ms(0));
        let frame = p.shown().unwrap();
        frame.row(0).iter().position(|c| c.text.as_str() == "x")
    };
    assert_eq!(at("kitty(0.32.2)"), Some(2));
    assert_eq!(at("no name Tiles knows"), Some(1), "as vt100 counts");
}

/// One card, new at the first frame, of one block of two rows.
struct One(bool);

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![7; 20_000])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((10, 2))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "5fab86").then_some(Card {
            id: 0x005f_ab87,
            cols: 10,
            rows: 2,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.0)
            .then_some(0x005f_ab87)
            .into_iter()
            .collect()
    }
}

#[test]
fn a_frame_never_waits_for_a_picture_it_does_not_show() {
    let sink = crate::compose::sink::placeholder::Placeholder::new(true, 8);
    let mut p = Pipe::new((6, 40), Facts::default(), Box::new(sink), None);
    let mut deck = One(true);
    p.feed(b"typed", ms(0));
    let out = p.frame(&mut deck, ms(0));
    assert!(out.len() < 200, "{} bytes", out.len());
    assert!(p.sending());
    let first = p.upload().unwrap();
    assert!(first.starts_with(b"\x1b_Ga=T") && first.len() < 30_000);
    // A frame between two pictures is the frame alone.
    p.feed(b" on", ms(20));
    let out = p.frame(&mut deck, ms(20));
    assert!(out.len() < 60 && !out.contains(&b'_'), "{out:?}");
    // The card shown before all of it went ahead: the rest goes first, and
    // outside the update.
    p.feed(
        b"\r\n[tile:5fab86 01/02]\r\n[tile:5fab86 02/02]\r\n",
        ms(40),
    );
    let mut out = Vec::new();
    for n in 0..60 {
        out.extend(p.frame(&mut deck, ms(40 + n * 10)));
    }
    let text = String::from_utf8(out).unwrap();
    assert_eq!(
        text.matches("a=f,").count(),
        7,
        "every frame of the entrance"
    );
    for update in text.split("\x1b[?2026h").skip(1) {
        let inside = update.split("\x1b[?2026l").next().unwrap();
        assert!(!inside.contains("a=T") && !inside.contains("a=f"));
    }
    assert!(!p.sending());
    // Nothing is sent after the pictures were taken away.
    let mut p = Pipe::new(
        (6, 40),
        Facts::default(),
        Box::new(crate::compose::sink::placeholder::Placeholder::new(true, 8)),
        None,
    );
    p.frame(&mut One(true), ms(0));
    p.leave();
    assert!(!p.sending() && p.upload().is_none());
}

#[test]
fn no_picture_goes_while_a_frame_stands_ready() {
    let sink = crate::compose::sink::placeholder::Placeholder::new(true, 8);
    let mut p = Pipe::new((6, 40), Facts::default(), Box::new(sink), None);
    let mut deck = One(true);
    p.feed(b"typed", ms(0));
    p.frame(&mut deck, ms(0));
    assert!(p.sending());
    // Half an update, then the rest of it inside the floor.
    p.feed(b"\x1b[?2026hmore", ms(3));
    assert!(!p.sending() && p.upload().is_none());
    p.feed(b" text\x1b[?2026l", ms(5));
    assert!(!p.sending() && p.upload().is_none());
    p.frame(&mut deck, ms(8));
    assert!(p.sending() && p.upload().is_some());
}
