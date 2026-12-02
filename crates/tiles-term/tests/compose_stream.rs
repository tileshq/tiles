//! The `compose_stream` fuzz target's body as plain tests, so what the fuzz
//! job found is replayed by every `cargo test`: an agent's output through
//! the whole invisible screen, checked as `fuzz/fuzz_targets/compose_stream.rs`
//! checks it. Keep [`stream`] in step with that target.
#![cfg(feature = "compose")]

use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Effects, Pipe, SYNC_WAIT};
use tiles_term::compose::route::Sink;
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
            Item::Csi(_, b'h' | b'l' | b'u' | b'm' | b'q' | b't')
            | Item::Esc(None, b'=' | b'>') => true,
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

/// The fuzz target's body: one byte that picks the picture protocol, rows,
/// columns, then chunks split at 0xFF; 0xFE resizes, 0xFD moves the clock
/// and 0xFC scrolls. The screen's text at the end.
fn stream(data: &[u8]) -> String {
    let [which, rows, cols, rest @ ..] = data else {
        return String::new();
    };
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
    seen.screen().contents()
}

/// The input the fuzz job found on 2 December: a 3-row block, the update
/// ended, the same block again, then again with its third row numbered
/// `06/03`, past the block's count. Its first byte picks the precut sink.
const PAST_ITS_COUNT: &[u8] = b"\x02\x16\x4e\x1b[?1049h\x1b[2J\xff\
\x1b[?2026h\x1b[4;\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03]\
\x1b[6;3H[tile:a1b23H[tile:a1b2c3 01/03]\x1b[?2026l\xff\
\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03]\
\x1b[6;3H[tile:a1b2c3 03/03]\x1b[?2026l\xff\xfd\x40\xff\
\x1b[?2026h\x1b[2J\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03]\
\x1b[6;3H[tile:a1b2c3 06/03]\x1b[?2026l";

/// The five sinks, by the first byte.
const SINKS: [u8; 5] = [0, 1, 2, 3, 4];

/// `input` with its first byte set to pick `sink`.
fn on(sink: u8, input: &[u8]) -> Vec<u8> {
    let mut out = input.to_vec();
    out[0] = sink;
    out
}

#[test]
fn the_fuzz_job_s_input_shows_no_marker_text_on_any_sink() {
    assert_eq!(PAST_ITS_COUNT.len(), 314);
    for sink in SINKS {
        stream(&on(sink, PAST_ITS_COUNT));
    }
}

/// One update that clears the screen and writes `rows` from row 4, column 3.
fn update(rows: &[&str]) -> Vec<u8> {
    let mut out = b"\x1b[?2026h\x1b[2J".to_vec();
    for (y, row) in (4..).zip(rows) {
        out.extend_from_slice(format!("\x1b[{y};3H{row}").as_bytes());
    }
    out.extend_from_slice(b"\x1b[?2026l");
    out
}

/// A 24 by 80 session on `sink` of these updates, the clock moved half a
/// second after each.
fn session(sink: u8, updates: &[&[&str]]) -> Vec<u8> {
    let mut out = vec![sink, 0x16, 0x4e];
    out.extend_from_slice(b"\x1b[?1049h\x1b[2J");
    for rows in updates {
        out.push(0xFF);
        out.extend(update(rows));
        out.extend_from_slice(b"\xff\xfd\x32");
    }
    out
}

/// Whole token `n` of `count` of the one card.
fn token(n: &str) -> String {
    format!("[tile:a1b2c3 {n}]")
}

#[test]
fn a_token_numbered_00_or_past_its_count_is_never_drawn_as_text() {
    let whole = [token("01/03"), token("02/03"), token("03/03")];
    let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
    for last in [
        "00/03", "04/03", "06/03", "99/03", "03/00", "03/02", "00/00",
    ] {
        let after = [token("01/03"), token("02/03"), token(last)];
        let after: Vec<&str> = after.iter().map(String::as_str).collect();
        let alone = [token(last)];
        let alone: Vec<&str> = alone.iter().map(String::as_str).collect();
        let first = [token(last), token("02/03"), token("03/03")];
        let first: Vec<&str> = first.iter().map(String::as_str).collect();
        for sink in SINKS {
            // After the whole block, fresh, alone and as its first row.
            stream(&session(sink, &[&whole, &after]));
            stream(&session(sink, &[&after]));
            stream(&session(sink, &[&alone]));
            stream(&session(sink, &[&first]));
            stream(&session(sink, &[&whole, &first, &whole]));
        }
    }
}

#[test]
fn tokens_repeated_or_out_of_order_are_never_drawn_as_text() {
    let orders: [&[&str]; 6] = [
        &["01/03", "02/03", "02/03"],
        &["01/03", "01/03", "02/03", "03/03"],
        &["01/03", "03/03", "02/03"],
        &["03/03", "02/03", "01/03"],
        &["02/03", "03/03"],
        &[
            "01/03", "02/03", "03/03", "01/03", "02/03", "03/03", "03/03",
        ],
    ];
    let whole = [token("01/03"), token("02/03"), token("03/03")];
    let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
    for order in orders {
        let rows: Vec<String> = order.iter().map(|n| token(n)).collect();
        let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
        for sink in SINKS {
            stream(&session(sink, &[&rows]));
            stream(&session(sink, &[&whole, &rows]));
            stream(&session(sink, &[&rows, &whole]));
        }
    }
}

/// A stray byte inside a token: the agent's screen holds U+FFFD there, and a
/// terminal shows `[tile:a1b�c3 06/03]`, no card's id. The checking terminal
/// sees the sign where a terminal draws it, not the letter that stood under
/// it a frame before.
#[test]
fn a_stray_byte_in_a_token_is_seen_as_a_terminal_shows_it() {
    for sink in SINKS {
        let mut input = vec![sink, 0x16, 0x4e];
        input.extend_from_slice(b"\x1b[?1049h\x1b[2J\xff");
        input.extend_from_slice(b"\x1b[?2026h\x1b[4;3H(tile:a1b2c3 06/03]\x1b[?2026l");
        input.extend_from_slice(b"\xff\xfd\x32\xff");
        input.extend_from_slice(b"\x1b[?2026h\x1b[4;3H[tile:a1b\x89c3 06/03]\x1b[?2026l");
        let seen = stream(&input);
        assert!(seen.contains("[tile:a1b?c3 06/03]"), "{seen:?}");
    }
}

/// Text that begins like a token, `[tile:` and a card's six digits, and is
/// none: rows the fuzz job's searches left on screen (2 December).
const BROKEN: [&str; 12] = [
    "[tile:a1b2c3 01/3]",
    "[tile:a1b2c3 0/03]",
    "[tile:a1b2c3 02 (3]26l",
    "[tile:a1b2c3[tile:a1b2c3",
    "[tile:a1b2c3 01/03",
    "[tile:a1b2c3 01/036/03]]",
    "[tile:a1b2c3 1b",
    "[tile:a1b2c3  1/03]",
    "[tile:a1b2c3 01/ile:a1b2c3",
    "[tile:a1b2c3 03/06/03]3]",
    "[tile:a1b2026lile:a1b2c3 0",
    "[tile:a1b2c3x",
];

#[test]
fn broken_token_text_is_never_drawn_on_any_sink() {
    let whole = [token("01/03"), token("02/03"), token("03/03")];
    let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
    for broken in BROKEN {
        let middle = [whole[0], broken, whole[2]];
        let beside = format!("say {broken} now");
        // Typed a character at a time, as a model writes it.
        let typed: Vec<String> = (1..=broken.len())
            .filter(|n| broken.is_char_boundary(*n))
            .map(|n| broken[..n].to_string())
            .collect();
        let typed: Vec<[&str; 1]> = typed.iter().map(|t| [t.as_str()]).collect();
        let typed: Vec<&[&str]> = typed.iter().map(|t| &t[..]).collect();
        for sink in SINKS {
            stream(&session(sink, &[&[broken]]));
            stream(&session(sink, &[&whole, &[broken]]));
            stream(&session(sink, &[&middle]));
            stream(&session(sink, &[&[&beside]]));
            stream(&session(sink, &typed));
        }
    }
}

/// What is blanked of text that begins like a token: the cells that still
/// fit a token's shape, at most 19, and never a character outside it.
#[test]
fn a_person_s_text_beside_a_broken_token_keeps_every_other_character() {
    let blank = |n: usize| " ".repeat(n);
    for (broken, left) in [
        ("[tile:a1b2c3 01/3]", format!("{}]", blank(17))),
        ("[tile:a1b2c3 0/03]", format!("{}/03]", blank(14))),
        ("[tile:a1b2c3 02 (3]26l", format!("{} (3]26l", blank(15))),
        ("[tile:a1b2c3[tile:a1b2c3", blank(24)),
        ("[tile:a1b2c3 01/03", blank(18)),
        ("[tile:a1b2c3 01/036/03]]", format!("{}6/03]]", blank(18))),
        ("[tile:a1b2c3 1b", format!("{}b", blank(14))),
        ("[tile:a1b2c3x", format!("{}x", blank(12))),
        ("[tile:a1b2c3 06/03]", blank(19)),
        ("[tile:A1B2C3 01/3]", "[tile:A1B2C3 01/3]".to_string()),
        ("[tile:a1b2c 01/3]", "[tile:a1b2c 01/3]".to_string()),
    ] {
        let row = format!("$ echo {broken} ; rm -rf x");
        let want = format!("  $ echo {left} ; rm -rf x");
        for sink in SINKS {
            let seen = stream(&session(sink, &[&[row.as_str()]]));
            let line = seen.lines().nth(3).unwrap_or_default();
            assert_eq!(line, want, "{broken} on sink {sink}");
        }
    }
}

/// The input the fuzz job found on 2 December on its second cut (333 bytes,
/// the kitty placeholder sink): the block whole and shown, then written
/// again with row 02's `]` replaced by a stray byte. The row stood as its
/// own text among the card's placeholder cells.
const ROW_LEFT_AS_TEXT: &[u8] = b"\x00\x16N\x1b[?1049h\x1b[2J\x1b[2;3HHere.\xff\
\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[?2026l\xff\
\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03]\x1b[?2026l\xff\
\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03]\
\x1b[6;3H[tile:a1b2c3 03/03]\x1b[?2026l\xff\xfd@\xff\
\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03\xee\
\x1b[6;3H[tile:a1b2c3 03/03]\x1b[8;3Hafter\x1b[?2026l";

#[test]
fn the_second_fuzz_job_s_input_shows_no_marker_text_on_any_sink() {
    assert_eq!(ROW_LEFT_AS_TEXT.len(), 333);
    for sink in SINKS {
        stream(&on(sink, ROW_LEFT_AS_TEXT));
    }
}

/// A shown block's row written again broken in its last cells, by a stray
/// byte or a character, after the block was whole: the row's token text is
/// never drawn, on any sink, whatever came between.
#[test]
fn a_shown_block_s_row_broken_after_is_never_drawn_as_text() {
    let whole = [token("01/03"), token("02/03"), token("03/03")];
    let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
    for tail in ["\u{fffd}", "x", " ", "]]", "0", "\u{fffd}]"] {
        let broken = format!("[tile:a1b2c3 02/03{tail}");
        let short = "[tile:a1b2c3 02/03".to_string();
        for row in [broken, short] {
            let middle = [whole[0], row.as_str(), whole[2]];
            for sink in SINKS {
                stream(&session(sink, &[&whole, &middle]));
                stream(&session(sink, &[&whole, &middle, &whole]));
                stream(&session(sink, &[&middle, &whole, &middle]));
            }
        }
    }
    // The fuzz job's own bytes: a stray byte where the `]` stood.
    for sink in SINKS {
        let mut input = vec![sink, 0x16, 0x4e];
        input.extend_from_slice(b"\x1b[?1049h\x1b[2J\xff");
        input.extend(update(&whole));
        input.extend_from_slice(b"\xff\xfd\x32\xff");
        input.extend_from_slice(
            b"\x1b[?2026h\x1b[4;3H[tile:a1b2c3 01/03]\x1b[5;3H[tile:a1b2c3 02/03\xee\
\x1b[6;3H[tile:a1b2c3 03/03]\x1b[?2026l",
        );
        stream(&input);
    }
}

/// Every seed of the fuzz job's corpus, on every sink.
#[test]
fn every_seed_of_the_fuzz_corpus_passes_on_every_sink() {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz/corpus/compose_stream");
    let mut seeds = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let input = std::fs::read(entry.unwrap().path()).unwrap();
        if input.is_empty() {
            continue;
        }
        seeds += 1;
        for sink in SINKS {
            stream(&on(sink, &input));
        }
    }
    assert!(seeds >= 9, "{seeds} seeds");
}

/// The input the fuzz job found on 2 December (PR 11, crash-526b0597): on
/// the precut sink, `[tile:a1b2c3` twice run together on row 7, the second
/// followed by U+0337, a combining stroke the terminal draws over its `3`,
/// and four stray bytes. Its rows 5 and 6 are pieces of tokens joined by
/// cursor moves.
const MARK_AFTER_ITS_ID: &[u8] =
    b"\x02\x16N\x1b[\x1b?1049h\x1b[2J\xff\x1b[?2026h\x1b2J\x1b[\xcc\xc4\x01\
\x16N\x1b[?10<9h\x1b[2J\xff\x1b[?2026h\x1b[2J\x1b[4;3H[tile:a1b2c3 \
01/03]\x1b[5;3H[ti\xef\xbf\xbda1b2c3 02/03]\x1b[6;3H[ti2c3 03/03]\x1b\
[?2026l\xff\xfd2\xff\x1b[?20[6;3H[tile:a1b2c3 02 (3]26l\x1b[7;3H[t\
ile:a1b2c3[tile:a1b2c3\xcc\xb7\xa4\x8b\x96\x91e:a1b2c3 01/03]\x1b[\
5;3H[tile:a1b2c3 02/03]\x1b[\x1b[8;3H$ echo [tile6;3\x00:a1b2c3 [t\
il01e:a1b2c3";

#[test]
fn the_third_fuzz_job_s_input_shows_no_marker_text_on_any_sink() {
    assert_eq!(MARK_AFTER_ITS_ID.len(), 295);
    for sink in SINKS {
        stream(&on(sink, MARK_AFTER_ITS_ID));
    }
}

/// Marks a cell holds with its letter: a stroke, an accent, a variation
/// selector, a joiner.
const MARKS: [char; 4] = ['\u{337}', '\u{301}', '\u{fe0f}', '\u{200d}'];

/// `text` with `mark` after its character `n`.
fn with_mark(text: &str, n: usize, mark: char) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        out.push(c);
        if i == n {
            out.push(mark);
        }
    }
    out
}

/// A mark drawn over any cell of a token's text: a terminal still shows the
/// card's id, so the text is never shown, whole, broken or run together.
#[test]
fn a_mark_on_any_letter_of_a_token_never_lets_its_text_show() {
    let whole = [token("01/03"), token("02/03"), token("03/03")];
    let whole: Vec<&str> = whole.iter().map(String::as_str).collect();
    for text in [token("02/03"), token("06/03"), "[tile:a1b2c3x".to_string()] {
        for n in 0..text.chars().count() {
            for mark in MARKS {
                let marked = with_mark(&text, n, mark);
                let middle = [whole[0], marked.as_str(), whole[2]];
                let beside = format!("say {marked} now");
                let twice = format!("{marked}{marked}");
                for sink in SINKS {
                    stream(&session(sink, &[&[marked.as_str()]]));
                    stream(&session(sink, &[&whole, &[marked.as_str()]]));
                    stream(&session(sink, &[&middle]));
                    stream(&session(sink, &[&[beside.as_str()]]));
                    stream(&session(sink, &[&[twice.as_str()]]));
                }
            }
        }
    }
}

/// What is blanked of a token's text with a mark on it: the cells that fit a
/// token's shape by the letters they show, marks and all, and never a
/// character outside it; a person's own marks beside it stay.
#[test]
fn a_person_s_text_beside_a_marked_token_keeps_every_other_character() {
    let blank = |n: usize| " ".repeat(n);
    for (text, left) in [
        ("[tile:a1b2c3\u{337} 01/03]", blank(19)),
        ("[tile:a1b2c\u{337}3 01/03]", blank(19)),
        ("[\u{301}tile:a1b2c3 01/3]", format!("{}]", blank(17))),
        ("[tile:a1b2c\u{337}3x", format!("{}x", blank(12))),
        ("[tile:a1b2c3 01/03]\u{337}", blank(19)),
        (
            "[tile:a1b2c3[tile:a1b2c3\u{337}e:a1",
            format!("{}e:a1", blank(24)),
        ),
        (
            "cafe\u{301} [tile:a1b2c3x",
            format!("cafe\u{301} {}x", blank(12)),
        ),
        (
            "[tile:a1b2c\u{337} 01/3]",
            "[tile:a1b2c\u{337} 01/3]".to_string(),
        ),
    ] {
        let row = format!("$ echo {text} ; rm -rf x");
        let want = format!("  $ echo {left} ; rm -rf x");
        for sink in SINKS {
            let seen = stream(&session(sink, &[&[row.as_str()]]));
            let line = seen.lines().nth(3).unwrap_or_default();
            assert_eq!(line, want, "{text:?} on sink {sink}");
        }
    }
}

/// The checking terminal reads a row as it is drawn: a mark between a
/// token's letters, which `contents` reads past, does not hide the id.
#[test]
fn the_check_reads_each_cell_by_the_letter_it_shows() {
    let mut seen = vt100::Parser::new(4, 40, 0);
    seen.process("\x1b[2;3H[tile:a1b2c\u{337}3 01/03]".as_bytes());
    let text = seen.screen().contents();
    assert!(!text.lines().any(marked), "{text:?}");
    assert!(faces(seen.screen()).iter().any(|r| marked(r)));
}
