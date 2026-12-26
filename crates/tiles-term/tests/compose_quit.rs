//! Claude Code quits: Tiles gives the terminal its own screen back and prints
//! the agent's last lines there, its conversation's end and its input box. A
//! terminal reads those bytes in pieces and may draw between any two, so they
//! go in one synchronized update: until the last piece is in, the terminal
//! shows the last frame, never a print half done, whose input box is a lone
//! rule that the agent's own screen never had.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

const BEGIN: &[u8] = b"\x1b[?2026h";
const END: &[u8] = b"\x1b[?2026l";

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let id = kitty::image_id(u64::from_str_radix(id, 16).ok()?);
        let (cols, rows) = *self.known.get(&id)?;
        Some(Card { id, cols, rows })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// A recorded log under `fixtures/compose/`.
fn fixture(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../../fixtures/compose/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    log::from_text(&std::fs::read(path).expect("the fixture")).expect("a text log")
}

/// The rows of `screen` that hold the input box's rule, from 1.
fn rules(screen: &vt100::Screen) -> Vec<u16> {
    let cols = screen.size().1;
    (1..)
        .zip(screen.rows(0, cols))
        .filter(|(_, row)| row.chars().filter(|c| *c == '─').count() >= 40)
        .map(|(y, _)| y)
        .collect()
}

/// The whole log through the pipe into a terminal; then what the pipe
/// writes as it leaves.
fn replay(bytes: &[u8]) -> (vt100::Parser, Vec<u8>) {
    let recs: Vec<(Duration, Rec<'_>)> = log::read(bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let facts = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(json) => Facts::from_json(json),
            _ => None,
        })
        .unwrap_or_default();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .expect("a size");
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &facts);
    let mut pipe = Pipe::new(size, facts, made, None);
    pipe.scene.early(When::ByDefault);
    let mut deck = Cards::default();
    let mut term = vt100::Parser::new(size.0, size.1, 0);
    term.process(&pipe.enter());
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(1), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(*rows, *cols, *now);
                term.screen_mut().set_size(*rows, *cols);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, *now);
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            term.process(&pipe.frame(&mut deck, due));
        }
    }
    let left = pipe.leave();
    (term, left)
}

#[test]
fn claude_codes_last_lines_show_whole_or_not_at_all_as_tiles_leaves() {
    let (mut term, left) = replay(&fixture("foot/claude-board-cut"));
    let before = term.screen().contents();
    let box_before = rules(term.screen());
    assert_eq!(box_before.len(), 2, "the input box on the last frame");
    // The terminal draws after any byte; inside an update it shows the
    // screen as the update found it.
    let mut open = false;
    let mut shown = Vec::new();
    for (n, byte) in left.iter().enumerate() {
        term.process(&[*byte]);
        let read = &left[..=n];
        if read.ends_with(BEGIN) {
            open = true;
        } else if read.ends_with(END) {
            open = false;
        }
        if !open {
            shown.push((n + 1, term.screen().contents(), rules(term.screen())));
        }
    }
    let (after, box_after) = (term.screen().contents(), rules(term.screen()));
    assert!(!open, "no update left open");
    assert_eq!(
        box_after, box_before,
        "the input box printed where it stood: {after}"
    );
    let wrong: Vec<_> = shown
        .iter()
        .filter(|(_, text, _)| *text != before && *text != after)
        .map(|(n, _, rules)| format!("after byte {n} of {}: rule rows {rules:?}", left.len()))
        .collect();
    assert!(
        wrong.is_empty(),
        "{} states between the last frame (box {box_before:?}) and the print (box {box_after:?}), first {:?}, a lone rule in {}",
        wrong.len(),
        wrong.first(),
        shown.iter().filter(|s| s.2.len() == 1).count()
    );
}
