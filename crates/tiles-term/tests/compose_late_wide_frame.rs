//! A frame drawn for an older, wider size after a resize: no frame shows
//! the text it wrote past the new last column.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// `OpenCode` in Ghostty: the window narrows from 100 to 80 columns while a
/// card's rows are typed; `OpenCode` sends one whole frame drawn for 100
/// columns about 40 ms later, then draws for 80 columns about 65 ms after
/// that.
const LOG: &str = "ghostty/opencode-late-wide-frame.txt";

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

#[test]
fn a_screen_written_for_an_older_width_is_not_drawn() {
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
    // As `tiles run` composes it.
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let mut pipe = Pipe::new(size, f0, made, Some((120, 42)));
    pipe.scene.entrance(Some((10, 50)), 8);
    pipe.scene.early(When::Never);
    let mut deck = Cards::default();
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let mut wide = vt100::Parser::new(size.0, size.1, 0);
    let mut widest = size.1;
    let mut torn = BTreeSet::new();
    let (mut frames, mut faults) = (0, Vec::new());
    for (n, (now, rec)) in recs.iter().enumerate() {
        let later = recs
            .get(n + 1)
            .map_or(*now + Duration::from_secs(3), |r| r.0);
        match rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(*rows, *cols, *now);
                agent.screen_mut().set_size(*rows, *cols);
                widest = widest.max(*cols);
                wide.screen_mut().set_size(*rows, widest);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, *now);
                agent.process(b);
                wide.process(b);
                let w = agent.screen().size().1;
                let rows: Vec<String> = agent
                    .screen()
                    .rows(0, w)
                    .map(|r| r.trim_end().to_string())
                    .collect();
                let far: Vec<String> = wide
                    .screen()
                    .rows(0, w)
                    .map(|r| r.trim_end().to_string())
                    .collect();
                for (a, b) in rows.iter().zip(&far) {
                    if a != b && !a.is_empty() && !a.contains("[tile:") {
                        torn.insert(a.clone());
                    }
                }
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            frames += 1;
            let (text, card) = frame_rows(pipe.shown().unwrap());
            let ms = format!("{}.{:03}", due.as_millis(), due.as_micros() % 1000);
            for (y, drawn) in text.iter().enumerate() {
                if !card[y] && torn.contains(drawn) {
                    faults.push(format!(
                        "{ms} ms row {y}: drawn {drawn:?}, written past the window's last column"
                    ));
                }
            }
        }
    }
    assert!(!torn.is_empty(), "the log writes past the new width");
    assert!(frames > 10, "{frames} frames");
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}
