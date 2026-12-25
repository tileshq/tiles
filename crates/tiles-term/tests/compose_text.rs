//! The text sink, for a terminal that answered neither kitty graphics nor
//! sixel: a block leaves no token on the screen in any frame, no picture
//! byte is written, and each card of the session is drawn as its text in
//! its block's place.

use std::fmt::Write;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

const ROWS: u16 = 24;
const COLS: u16 = 80;

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

/// One card, `a1b2c3`, new at the first frame; every picture asked for is
/// counted.
#[derive(Default)]
struct Deck1 {
    told: bool,
    asked: usize,
}

impl Art for Deck1 {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.asked += 1;
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        (card == image("a1b2c3")).then_some((40, 4))
    }
    fn text(&mut self, card: CardId) -> Vec<String> {
        if card != image("a1b2c3") {
            return Vec::new();
        }
        [
            "▍ Signups dipped in W3",
            "  W1: 120",
            "  W2: 118 \u{1b}[2J\u{7}",
            "  W3: 96, a line far longer than the forty columns the card takes",
            "  W4: 101",
            "  PNG: /c/cards/a1b2c3.png",
        ]
        .map(String::from)
        .to_vec()
    }
}

impl Deck for Deck1 {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == "a1b2c3").then(|| Card {
            id: image(id),
            cols: 40,
            rows: 4,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        if std::mem::replace(&mut self.told, true) {
            Vec::new()
        } else {
            vec![image("a1b2c3")]
        }
    }
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn block(id: &str, rows: u16) -> String {
    let mut out = String::new();
    for r in 1..=rows {
        let _ = write!(out, "[tile:{id} {r:02}/{rows:02}]\r\n");
    }
    out
}

/// The screen's rows as text.
fn screen(p: &vt100::Parser) -> Vec<String> {
    let (h, _) = p.screen().size();
    p.screen().rows(0, COLS).take(usize::from(h)).collect()
}

/// The card's rows once it settles: its lines from the top, cut at its
/// columns, a character no terminal is sure to give one column written as
/// `?`, and where the lines do not all fit, the picture's path on its last
/// row.
#[test]
fn a_card_on_the_text_sink_is_drawn_as_its_text_in_its_blocks_place() {
    let facts = Facts::default();
    let mut pipe = Pipe::new(
        (ROWS, COLS),
        facts.clone(),
        sink::make(Sink::Text, 10, &facts),
        None,
    );
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1::default();
    let mut now = Duration::ZERO;
    let mut stream = String::from("Here is the chart.\r\n");
    stream.push_str(&block("a1b2c3", 4));
    stream.push_str("Done.\r\n");
    pipe.feed(stream.as_bytes(), now);
    for _ in 0..400 {
        now += ms(20);
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            assert!(!contains(&bytes, b"\x1b_G") && !contains(&bytes, b"\x1bP"));
            assert!(
                !contains(&bytes, b"118 \x1b") && !contains(&bytes, b"[2J\x07"),
                "the card's escape is not written"
            );
            seen.process(&bytes);
        }
    }
    seen.process(&pipe.frame(&mut deck, now));
    let rows: Vec<String> = screen(&seen)
        .iter()
        .map(|r| r.trim_end().to_string())
        .collect();
    assert_eq!(
        rows[..6],
        [
            "Here is the chart.",
            "▍ Signups dipped in W3",
            "  W1: 120",
            "  W2: 118 ?[2J?",
            "  PNG: /c/cards/a1b2c3.png",
            "Done.",
        ],
        "{rows:#?}"
    );
    assert_eq!(deck.asked, 0, "no picture asked for");
}

#[test]
fn a_block_on_the_text_sink_shows_no_token_and_no_picture() {
    let facts = Facts::default();
    let mut pipe = Pipe::new(
        (ROWS, COLS),
        facts.clone(),
        sink::make(Sink::Text, 10, &facts),
        None,
    );
    let mut seen = vt100::Parser::new(ROWS, COLS, 0);
    let mut deck = Deck1::default();
    let mut now = Duration::ZERO;
    let mut stream = String::from("Here is the chart.\r\n");
    stream.push_str(&block("a1b2c3", 4));
    stream.push_str("A card of another session:\r\n");
    stream.push_str(&block("0f0f0f", 2));
    stream.push_str("Done.\r\n");
    let mut frames = 0;
    // A byte at a time, then time for every hold to end.
    for (n, b) in stream.bytes().enumerate() {
        pipe.feed(&[b], now);
        now += ms(3);
        if n % 7 == 0 || pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            assert!(!contains(&bytes, b"\x1b_G"), "kitty graphics at byte {n}");
            assert!(!contains(&bytes, b"\x1bP"), "a DCS at byte {n}");
            seen.process(&bytes);
            frames += 1;
            for (y, row) in screen(&seen).iter().enumerate() {
                assert!(
                    !row.contains("[tile:"),
                    "token on row {y} at byte {n}: {row:?}"
                );
            }
        }
    }
    for _ in 0..400 {
        now += ms(20);
        if pipe.due().is_some_and(|d| d <= now) {
            let bytes = pipe.frame(&mut deck, now);
            assert!(!contains(&bytes, b"\x1b_G") && !contains(&bytes, b"\x1bP"));
            seen.process(&bytes);
            frames += 1;
        }
    }
    let bytes = pipe.frame(&mut deck, now);
    seen.process(&bytes);
    let rows = screen(&seen);
    assert!(frames > 10, "{frames} frames");
    assert_eq!(deck.asked, 0, "no picture asked for");
    for said in ["Here is the chart.", "A card of another session:", "Done."] {
        assert!(
            rows.iter().any(|r| r.trim_end() == said),
            "{said:?} in {rows:#?}"
        );
    }
    assert!(rows.iter().all(|r| !r.contains("[tile:")), "{rows:#?}");
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    hay.windows(needle.len()).any(|w| w == needle)
}
