//! A window dragged narrower and wider with a card on screen: the card
//! follows in every frame, and a newer picture of it takes its place in one.
#![cfg(feature = "compose")]

use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId};
use tiles_term::kitty;

/// The card's block, its own width and its rows.
const ID: &str = "a1b2c3";
const OWN: (u16, u16) = (60, 9);

fn image() -> CardId {
    kitty::image_id(u64::from_str_radix(ID, 16).unwrap())
}

/// The card, its picture drawn for `drawn` columns.
struct One {
    drawn: u16,
    fresh: bool,
}

impl Art for One {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![u8::try_from(self.drawn).unwrap(); 30_000])
    }
    fn size(&mut self, _: CardId) -> Option<(u16, u16)> {
        Some((self.drawn, OWN.1))
    }
}

impl Deck for One {
    fn card(&mut self, id: &str) -> Option<Card> {
        (id == ID).then(|| Card {
            id: image(),
            cols: OWN.0,
            rows: OWN.1,
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
            .then(image)
            .into_iter()
            .collect()
    }
}

struct Lab {
    pipe: Pipe,
    deck: One,
    seen: vt100::Parser,
    now: Duration,
}

impl Lab {
    fn new(cols: u16) -> Self {
        let facts = Facts::default();
        let sink = sink::make_for(Sink::PlaceholderKitty, 0, 7, &facts);
        let mut lab = Self {
            pipe: Pipe::new((30, cols), facts, sink, None),
            deck: One {
                drawn: OWN.0,
                fresh: true,
            },
            seen: vt100::Parser::new(30, cols, 0),
            now: Duration::ZERO,
        };
        let rows = (1..=OWN.1).map(|r| format!("  [tile:{ID} {r:02}/{:02}]\r\n", OWN.1));
        let body = rows.collect::<Vec<_>>().concat();
        lab.pipe.feed(b"\x1b[?1049h\x1b[2J\x1b[Habove\r\n", lab.now);
        lab.pipe.feed(body.as_bytes(), lab.now);
        lab.pipe.feed(b"below", lab.now);
        lab.settle();
        lab
    }

    fn settle(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for _ in 0..100 {
            out.extend(self.frame());
        }
        out
    }

    /// 20 ms on: the frame if one is due, then a picture if one waits.
    fn frame(&mut self) -> Vec<u8> {
        self.now += Duration::from_millis(20);
        let mut out = Vec::new();
        if self.pipe.due().is_some_and(|d| d <= self.now) {
            out = self.pipe.frame(&mut self.deck, self.now);
        }
        out.extend(self.pipe.upload().unwrap_or_default());
        self.seen.process(&out);
        out
    }

    /// The placeholders of each card row, left to right.
    fn card(&self) -> Vec<usize> {
        let (_, cols) = self.seen.screen().size();
        (1..=OWN.1)
            .map(|y| {
                (0..cols)
                    .filter(|x| {
                        let c = self.seen.screen().cell(y, *x);
                        c.is_some_and(|c| c.contents().starts_with(kitty::PLACEHOLDER))
                    })
                    .count()
            })
            .collect()
    }

    fn drag(&mut self, cols: u16) -> String {
        self.seen.screen_mut().set_size(30, cols);
        self.pipe.resize(30, cols, self.now);
        String::from_utf8(self.frame()).unwrap()
    }
}

#[test]
fn the_card_follows_a_dragged_window_in_every_frame() {
    let mut lab = Lab::new(100);
    assert_eq!(lab.card(), [60; 9]);
    let widths = [90, 70, 62, 58, 50, 44, 40, 33, 41, 55, 61, 63, 100];
    for cols in widths {
        let out = lab.drag(cols);
        let want = usize::from((cols - 2).clamp(30, 60));
        assert_eq!(lab.card(), [want; 9], "{cols} columns");
        assert_eq!(
            lab.pipe.wanted(),
            [(image(), u16::try_from(want).unwrap(), 9)],
            "{cols} columns"
        );
        assert_eq!(out.matches("\x1b[?2026h").count(), 1);
        assert!(!out.contains("a=T") && !out.contains("a=t"), "no picture");
        assert!(!lab.seen.screen().contents().contains("[tile"));
        assert!(lab.seen.screen().contents().contains("above"));
    }
}

#[test]
fn a_newer_picture_is_swapped_in_one_update_with_nothing_blank() {
    let mut lab = Lab::new(100);
    lab.drag(50);
    lab.settle();
    assert_eq!(lab.card(), [48; 9]);
    lab.deck.drawn = 48;
    lab.deck.fresh = true;
    // The agent draws while the picture is on its way.
    let mut sent = None;
    let mut swap = None;
    for n in 0..20 {
        lab.pipe.feed(format!("\x1b[20;1H{n}").as_bytes(), lab.now);
        let out = String::from_utf8(lab.frame()).unwrap();
        assert_eq!(lab.card(), [48; 9], "never blank");
        if out.contains("a=t,") {
            sent = Some(n);
        }
        if out.contains("a=p,U=1") {
            let update = out.split("\x1b[?2026h").nth(1).unwrap();
            let update = update.split("\x1b[?2026l").next().unwrap();
            assert!(update.contains("a=p,U=1") && update.contains("a=d,d=I"));
            assert!(
                update.contains(kitty::PLACEHOLDER),
                "cells name the new one"
            );
            assert!(swap.replace(n).is_none(), "once");
        }
    }
    assert!(swap.is_some() && swap >= sent && sent.is_some());
}

#[test]
fn a_picture_for_a_width_that_has_passed_is_fitted_to_the_one_that_is() {
    let mut lab = Lab::new(100);
    lab.drag(50);
    lab.settle();
    lab.deck.drawn = 48;
    lab.deck.fresh = true;
    let out = lab.drag(40);
    assert_eq!(lab.card(), [38; 9]);
    let last = out + &String::from_utf8(lab.settle()).unwrap();
    let fits: Vec<&str> = last.split("a=p,U=1").skip(1).collect();
    assert!(fits.iter().all(|f| f.contains("c=38,r=9")), "{fits:?}");
    assert_eq!(lab.card(), [38; 9]);
}
