//! A recorded `OpenCode` session whose window narrows while a card's rows are
//! typed: no frame shows the text it wrote past the new last column, its
//! header shows once, and its drawing for the new width shows at once.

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

/// `OpenCode` in Ghostty: the window narrows from 140 to 100 columns and then
/// to 80 while a card's rows are typed; after the second, `OpenCode` sends
/// one whole frame drawn for 100 columns about 40 ms later, then draws for
/// 80 columns about 65 ms after that, once it has asked for the size.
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

/// What one frame drawn shows, beside the agent's own screen then.
struct Look<'a> {
    /// When it was drawn.
    at: Duration,
    /// Its rows' text, trimmed at the end.
    text: &'a [String],
    /// Whether a card's picture covers each row.
    card: &'a [bool],
    /// The agent's screen's rows, trimmed at the end.
    agent: &'a [String],
}

/// What a record tells about the agent's screen as it is read.
enum Seen<'a> {
    /// The terminal changed size.
    Resize,
    /// Tiles wrote to the agent: keys, or its answers to the agent's
    /// questions.
    In(&'a [u8]),
    /// The agent wrote `bytes`; its screen's rows are `before` it, read at
    /// its new width, and `after`; `torn` are the rows of `after` it wrote
    /// past the window's last column.
    Out {
        bytes: &'a [u8],
        before: &'a [String],
        after: &'a [String],
        torn: &'a [String],
    },
}

fn rows_of(p: &vt100::Parser, cols: u16) -> Vec<String> {
    p.screen()
        .rows(0, cols)
        .map(|r| r.trim_end().to_string())
        .collect()
}

/// The log through a `Pipe` as `tiles run` composes it: `seen` is told each
/// record the agent's screen takes, and `look` each frame drawn.
fn replay(mut seen: impl FnMut(Duration, Seen<'_>), mut look: impl FnMut(Look<'_>)) {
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
                seen(*now, Seen::Resize);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                let w = agent.screen().size().1;
                let before = rows_of(&agent, w);
                pipe.feed(b, *now);
                agent.process(b);
                wide.process(b);
                let after = rows_of(&agent, w);
                let far = rows_of(&wide, w);
                // Text the agent wrote within the new width reads the same
                // in both; text it wrote past the last column lands
                // elsewhere on its screen.
                let torn: Vec<String> = after
                    .iter()
                    .zip(&far)
                    .filter(|(a, b)| a != b && !a.is_empty() && !a.contains("[tile:"))
                    .map(|(a, _)| a.clone())
                    .collect();
                seen(
                    *now,
                    Seen::Out {
                        bytes: b,
                        before: &before,
                        after: &after,
                        torn: &torn,
                    },
                );
            }
            Rec::In(b) => seen(*now, Seen::In(b)),
            Rec::Facts(_) | Rec::Exit(_) => {}
        }
        while let Some(due) = pipe.due().map(|d| d.max(*now)).filter(|d| *d < later) {
            pipe.frame(&mut deck, due);
            let (text, card) = frame_rows(pipe.shown().unwrap());
            let w = agent.screen().size().1;
            let theirs = rows_of(&agent, w);
            look(Look {
                at: due,
                text: &text,
                card: &card,
                agent: &theirs,
            });
        }
    }
}

fn ms(at: Duration) -> String {
    format!("{}.{:03}", at.as_millis(), at.as_micros() % 1000)
}

#[test]
fn a_screen_written_for_an_older_width_is_not_drawn() {
    let torn = std::cell::RefCell::new(BTreeSet::new());
    let (mut frames, mut faults) = (0, Vec::new());
    replay(
        |_, s| {
            if let Seen::Out { torn: t, .. } = s {
                torn.borrow_mut().extend(t.iter().cloned());
            }
        },
        |l| {
            frames += 1;
            let torn = torn.borrow();
            for (y, drawn) in l.text.iter().enumerate() {
                if !l.card[y] && torn.contains(drawn) {
                    faults.push(format!(
                        "{} ms row {y}: drawn {drawn:?}, written past the window's last column",
                        ms(l.at)
                    ));
                }
            }
        },
    );
    assert!(
        !torn.borrow().is_empty(),
        "the log writes past the new width"
    );
    assert!(frames > 10, "{frames} frames");
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}

/// A row's text from its first letter or digit on: a spinner before it does
/// not count.
fn words(row: &str) -> &str {
    row.find(char::is_alphanumeric).map_or("", |at| &row[at..])
}

#[test]
fn the_agents_header_shows_once_on_its_top_row() {
    let (mut frames, mut faults) = (0, Vec::new());
    replay(
        |_, _| {},
        |l| {
            // `OpenCode`'s header: its session's title and the tab's `+`.
            let header = words(l.agent.first().map_or("", String::as_str));
            if header.chars().filter(|c| c.is_alphabetic()).count() < 3 {
                return;
            }
            frames += 1;
            let at: Vec<usize> = (0..l.text.len())
                .filter(|y| !l.card[*y] && words(&l.text[*y]) == header)
                .collect();
            if at != [0] {
                faults.push(format!(
                    "{} ms: the header {header:?} drawn on rows {at:?}",
                    ms(l.at)
                ));
            }
        },
    );
    assert!(frames > 10, "{frames} frames");
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}

#[test]
fn the_agents_drawing_for_the_new_width_shows_in_the_next_frame() {
    // After the narrowing to 80 columns, the log's third size, the agent
    // asks for the size, Tiles answers, and the agent draws its screen for
    // the new width in one update. The rows it had before that drawing and
    // has no more were laid out for the old width.
    let (mut resizes, mut answered) = (0, false);
    let stale = std::cell::RefCell::new(BTreeSet::new());
    let drawn = std::cell::Cell::new(None);
    let mut checked = None;
    let mut faults = Vec::new();
    replay(
        |at, s| match s {
            Seen::Resize => {
                resizes += 1;
                answered = false;
            }
            Seen::In(b) if resizes == 3 && b.starts_with(b"\x1b[4;") => answered = true,
            Seen::Out {
                bytes,
                before,
                after,
                ..
            } if answered && drawn.get().is_none() => {
                stale.borrow_mut().extend(
                    before
                        .iter()
                        .filter(|r| !r.trim().is_empty() && !after.contains(r))
                        .cloned(),
                );
                let ends = bytes.windows(8).any(|w| w == b"\x1b[?2026l");
                if ends {
                    drawn.set(Some(at));
                }
            }
            _ => {}
        },
        |l| {
            if checked.is_some() || drawn.get().is_none_or(|d| l.at < d) {
                return;
            }
            checked = Some(l.at);
            for (y, row) in l.text.iter().enumerate() {
                if !l.card[y] && stale.borrow().contains(row) {
                    faults.push(format!(
                        "{} ms row {y}: drawn {row:?}, laid out for the old width",
                        ms(l.at)
                    ));
                }
            }
        },
    );
    assert!(drawn.get().is_some(), "the agent draws for the new width");
    assert!(
        !stale.borrow().is_empty(),
        "its drawing for the new width moves rows"
    );
    assert!(checked.is_some(), "a frame is drawn after it");
    assert!(faults.is_empty(), "{} faults: {faults:#?}", faults.len());
}
