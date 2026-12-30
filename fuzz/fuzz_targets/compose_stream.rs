//! An agent's output through the whole invisible screen, the code a session
//! runs (`tiles_term::compose::pipe`): one byte that picks the picture
//! protocol (its top bit: the card's place made at its tool's return, as
//! `tiles run` makes it, ADR-238), rows, columns, then chunks split at 0xFF;
//! 0xFE resizes, 0xFD moves the clock and 0xFC scrolls. It fails on a panic,
//! one caught inside included, an output byte outside the closed set, marker
//! text on screen, an answer outside its grammar, more than 64 bytes a cell
//! a frame, or a mode left set at the end.
#![no_main]

use std::time::Duration;

use libfuzzer_sys::fuzz_target;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Effects, Pipe, SYNC_WAIT};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::sniff::{Item, Splitter, Str};
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

/// One card, `a1b2c3`, 20 by 3 cells.
struct One(Vec<CardId>);

fn image() -> CardId {
    kitty::image_id(0x00a1_b2c3)
}

impl Art for One {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        (card == image()).then(|| b"card".to_vec())
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        (card == image()).then_some((20, 3))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "a1b2c3").then(|| Card {
            id: image(),
            cols: 20,
            rows: 3,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.0)
    }
}

/// Cursor moves, colours, cleaned text, updates and kitty commands only.
fn drawn(out: &[u8]) -> bool {
    let mut ok = true;
    let mut text = Vec::new();
    Splitter::default().feed(out, &mut |item| {
        ok &= match item {
            Item::Text(t) => {
                text.extend_from_slice(t);
                t.iter().all(|b| *b >= 0x20 || *b == 0x07)
            }
            Item::Csi(body, b'H' | b'G' | b'm' | b'J' | b'K') => {
                body.iter().all(|b| b.is_ascii_digit() || *b == b';')
            }
            Item::Csi(b"?2026" | b"?25" | b"?7", b'h' | b'l') => true,
            Item::String(Str::Apc, body, _) => body.starts_with(b"G"),
            _ => false,
        };
    });
    ok && String::from_utf8(text).is_ok_and(|t| !t.chars().any(|c| c.is_control() && c != '\x07'))
}

/// Whether a row holds marker text: `[tile:` and a card's six digits.
fn marked(row: &str) -> bool {
    row.match_indices("[tile:").any(|(at, m)| {
        let id = row[at + m.len()..].chars().take(6);
        id.filter(|c| c.is_ascii_digit() || ('a'..='f').contains(c))
            .count()
            == 6
    })
}

/// Each row of `screen` as a terminal draws it: every cell by the character
/// it is drawn with, its first. A mark after it is drawn over that letter,
/// so `[tile:a1b2c\u{337}3` shows the card's id although `contents` puts
/// the mark between its letters.
fn faces(screen: &vt100::Screen) -> Vec<String> {
    let (rows, cols) = screen.size();
    (0..rows)
        .map(|y| {
            (0..cols)
                .filter_map(|x| screen.cell(y, x))
                .filter(|c| !c.is_wide_continuation())
                .map(|c| c.contents().chars().next().unwrap_or(' '))
                .collect()
        })
        .collect()
}

/// Mode switches, keyboard flags, the cursor's shape and cleaned strings
/// for the terminal; answers only for the agent.
fn mirrored(e: &Effects) -> bool {
    let mut ok = true;
    Splitter::default().feed(&e.to_terminal, &mut |item| {
        ok &= match item {
            Item::Text(t) => t.iter().all(|b| *b == 0x07),
            Item::Csi(_, b'h' | b'l' | b'u' | b'm' | b'q' | b't') => true,
            Item::Esc(None, b'=' | b'>') => true,
            Item::String(Str::Osc, body, _) => {
                std::str::from_utf8(body).is_ok_and(|b| !b.chars().any(char::is_control))
            }
            _ => false,
        };
    });
    let mut replies = true;
    Splitter::default().feed(&e.to_agent, &mut |item| {
        replies &= matches!(
            item,
            Item::Csi(_, b'R' | b'n' | b'c' | b'u' | b'y' | b't')
                | Item::String(Str::Osc | Str::Dcs, _, _)
        );
    });
    ok && replies
}

/// `out` as a terminal shows it. vt100 0.16.2 drops U+FFFD unprinted and
/// leaves the cursor where it was, so the letter under it stays; a terminal
/// draws the sign over that cell. A stand-in it does print takes its place.
fn shown(out: &[u8]) -> Vec<u8> {
    const SIGN: &[u8] = "\u{fffd}".as_bytes();
    let mut v = Vec::with_capacity(out.len());
    let mut rest = out;
    while let Some(b) = rest.first() {
        if rest.starts_with(SIGN) {
            v.push(b'?');
            rest = &rest[SIGN.len()..];
        } else {
            v.push(*b);
            rest = &rest[1..];
        }
    }
    v
}

fuzz_target!(|data: &[u8]| {
    let [which, rows, cols, rest @ ..] = data else {
        return;
    };
    let ahead = which & 0x80 != 0;
    let which = match which % 5 {
        0 => Sink::PlaceholderKitty,
        1 => Sink::PlaceholderSteps,
        2 => Sink::Precut,
        3 => Sink::Sixel,
        _ => Sink::Text,
    };
    let size = |r: u8, c: u8| (2 + u16::from(r % 60), 2 + u16::from(c));
    let at = size(*rows, *cols);
    let facts = Facts::default();
    let mut p = Pipe::new(at, facts.clone(), sink::make(which, 4, &facts), None);
    p.scene.entrance(Some((4, 39)), 2);
    if ahead {
        p.scene.early(When::Never);
        p.scene.ahead_cards(true);
    }
    let mut deck = One(vec![image()]);
    let mut seen = vt100::Parser::new(at.0, at.1, 0);
    seen.process(&shown(&p.enter()));
    let mut now = Duration::ZERO;
    let mut cells = usize::from(at.0) * usize::from(at.1);
    for chunk in rest.split(|b| *b == 0xFF) {
        match chunk {
            [0xFE, r, w, ..] => {
                let (r, w) = size(*r, *w);
                cells = usize::from(r) * usize::from(w);
                p.resize(r, w, now);
                // A screen of its own: the model's resize has panics.
                seen = vt100::Parser::new(r, w, 0);
            }
            [0xFD, ms, ..] => now += Duration::from_millis(u64::from(*ms) * 10),
            [0xFC, by, ..] => p.scroll(i32::from(*by) - 128),
            _ => assert!(
                mirrored(&p.feed(chunk, now)),
                "{:?}",
                String::from_utf8_lossy(chunk)
            ),
        }
        now += SYNC_WAIT;
        let out = p.frame(&mut deck, now);
        assert!(drawn(&out), "{:?}", String::from_utf8_lossy(&out));
        assert!(out.len() <= 64 * cells + 4096);
        seen.process(&shown(&out));
        let text = seen.screen().contents();
        assert!(!text.lines().any(marked), "{text:?}");
        assert!(!faces(seen.screen()).iter().any(|r| marked(r)), "{text:?}");
    }
    let _ = p.leave();
    assert!(p.router.ledger.is_empty());
});
