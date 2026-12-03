//! A resize that comes while the agent is inside its own synchronized
//! update: no frame shows a screen the agent has not finished.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// `OpenCode` in kitty, its window dragged while a card's rows are typed:
/// at 20.935 s the window's new size comes between the `?2026h` of an
/// update and its `?2026l`. Cut from a recorded session: what takes the
/// alternate screen, the two cards, and 20.72 s to 21.00 s, which begins
/// with a resize the agent answers by drawing its whole screen.
const LOG: &str = "kitty/opencode-resize-in-update.txt";

fn fixture(name: &str) -> String {
    format!(
        "{}/../../fixtures/compose/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn image(id: &str) -> CardId {
    kitty::image_id(u64::from_str_radix(id, 16).unwrap_or(1))
}

#[derive(Default)]
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
}

impl Art for Cards {
    fn png(&mut self, _: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        Some(vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        let (cols, rows) = *self.known.get(&image(id))?;
        Some(Card {
            id: image(id),
            cols,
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

/// The agent's screen as text, a line a row, trailing blanks dropped.
fn whole_rows(agent: &vt100::Parser) -> Vec<String> {
    let (_, w) = agent.screen().size();
    agent
        .screen()
        .rows(0, w)
        .map(|r| r.trim_end().to_string())
        .collect()
}

/// The frame's text the same way, with the rows a card's picture covers.
fn frame_rows(f: &Frame) -> (Vec<String>, Vec<bool>) {
    let text = (0..f.rows)
        .map(|y| {
            let cells = f.row(y).iter().filter(|c| c.width > 0);
            let row: String = cells
                .map(|c| {
                    if c.text.is_blank() {
                        " "
                    } else {
                        c.text.as_str()
                    }
                })
                .collect();
            row.trim_end().to_string()
        })
        .collect();
    let card = (0..f.rows)
        .map(|y| f.bands.iter().any(|b| (b.row..b.row + b.rows).contains(&y)))
        .collect();
    (text, card)
}

/// Whether `b` leaves the agent inside its synchronized update, from
/// `inside` before it.
fn inside_after(b: &[u8], mut inside: bool) -> bool {
    for at in 0..b.len() {
        if b[at..].starts_with(b"\x1b[?2026h") {
            inside = true;
        } else if b[at..].starts_with(b"\x1b[?2026l") {
            inside = false;
        }
    }
    inside
}

#[test]
fn a_resize_inside_an_open_update_draws_no_half_written_screen() {
    let read = std::fs::read(fixture(LOG)).unwrap();
    let bytes = log::from_text(&read).unwrap();
    let recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    // As the 101-block gate composes it.
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let mut pipe = Pipe::new(size, f0, made, Some((120, 42)));
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::ByDefault);
    let mut deck = Cards::default();
    // The agent's own screen, and its last whole one.
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let mut whole = whole_rows(&agent);
    let mut inside = false;
    let (mut in_update, mut frames, mut faults) = (0, 0, Vec::new());
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(3), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(*rows, *cols, *now);
                agent.screen_mut().set_size(*rows, *cols);
                in_update += usize::from(inside);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, *now);
                agent.process(b);
                inside = inside_after(b, inside);
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        if !inside {
            whole = whole_rows(&agent);
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            frames += 1;
            let (text, card) = frame_rows(pipe.shown().unwrap());
            let ms = format!("{}.{:03}", due.as_millis(), due.as_micros() % 1000);
            if text.len() != whole.len() {
                faults.push(format!(
                    "{ms} ms: {} rows drawn, the agent's last whole screen has {}",
                    text.len(),
                    whole.len()
                ));
                continue;
            }
            // A card's rows show its picture, not the agent's text.
            for (y, (drawn, had)) in text.iter().zip(&whole).enumerate() {
                if !card[y] && !had.contains("[tile:") && drawn != had {
                    faults.push(format!(
                        "{ms} ms row {y}: drawn {drawn:?}, the agent's whole screen {had:?}"
                    ));
                }
            }
        }
    }
    assert!(in_update > 0, "the log has a resize inside an update");
    assert!(frames > 10, "{frames} frames");
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}
