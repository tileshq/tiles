//! Claude Code on its main screen, from recorded sessions, its conversation
//! shorter than the view and longer: the window changes size while a block
//! is typed and held. Every held frame after the resize shows the
//! conversation over the block where the held frames before it had it,
//! whether the agent draws its screen again or not.
#![cfg(feature = "compose")]

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::block;
use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::types::{Art, CardId, Frame, Rec, chars};
use tiles_term::compose::{log, sink};
use tiles_term::kitty;

/// A held block of a recorded session.
struct Session {
    log: &'static str,
    id: &'static str,
    /// The block's rows.
    rows: u16,
    /// When some of its rows had come: the resize comes 10 ms after.
    typed: Duration,
    /// Its rows scroll the agent's view: the rows of the conversation the
    /// hold kept over the agent's screen go with the old size, and may show
    /// the page's colour after it, but no other line.
    scrolled: bool,
}

/// Claude Code in kitty, 56 rows by 120: its conversation ends 20 rows
/// down when block f52ce5 of 41 rows begins, and the block takes the blank
/// rows under it. Its rows 2 to 5 came at 6.145 s.
const SHORT: Session = Session {
    log: "first-row/claude-inline.txt",
    id: "f52ce5",
    rows: 41,
    typed: Duration::from_micros(6_145_191),
    scrolled: false,
};

/// Claude Code 2.1.333 in kitty 0.51.1, 56 rows by 120: its conversation
/// fills the view when block 34fef9 of 43 rows begins, each row of it moves
/// the view up a row, and the row of its cursor is blank at the foot. Its
/// rows 4 and 5 came at 23.104 s.
const LONG: Session = Session {
    log: "kitty/claude-wheel-051.txt",
    id: "34fef9",
    rows: 43,
    typed: Duration::from_micros(23_104_440),
    scrolled: true,
};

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

fn line(row: &[char]) -> String {
    row.iter().collect::<String>().trim_end().to_owned()
}

fn frame_text(f: &Frame) -> Vec<String> {
    (0..f.rows).map(|y| line(&chars(f.row(y)))).collect()
}

fn agent_text(screen: &vt100::Screen) -> Vec<String> {
    let (h, w) = screen.size();
    (0..h)
        .map(|y| {
            let row: Vec<char> = (0..w)
                .map(|x| {
                    let c = screen.cell(y, x).map(vt100::Cell::contents);
                    c.and_then(|c| c.chars().next()).unwrap_or(' ')
                })
                .collect();
            line(&row)
        })
        .collect()
}

/// The first row of block `id`'s first row on the agent's screen.
fn agent_top(text: &[String], id: &str) -> Option<usize> {
    text.iter().enumerate().find_map(|(y, row)| {
        let chars: Vec<char> = row.chars().collect();
        let t = block::find(&chars).into_iter().find(|t| t.id == id)?;
        (y + 1).checked_sub(usize::from(t.row))
    })
}

/// Claude Code's screen drawn again after a resize, as it draws it (the
/// log's own resize, at 10.9 s): every row cleared from the top, then every
/// row written again from the top, the cursor back where it was.
fn redraw(screen: &vt100::Screen) -> Vec<u8> {
    let (h, w) = screen.size();
    let mut out = b"\x1b[?2026h\x1b[H".to_vec();
    for _ in 0..h {
        out.extend_from_slice(b"\x1b[2K\x1b[1B");
    }
    out.extend_from_slice(b"\x1b[H");
    for (y, row) in screen.rows_formatted(0, w).enumerate() {
        if y > 0 {
            out.extend_from_slice(b"\r\n");
        }
        out.extend(row);
    }
    let (row, col) = screen.cursor_position();
    let tail = format!("\x1b[0m\x1b[{};{}H\x1b[?2026l", row + 1, col + 1);
    out.extend(tail.into_bytes());
    out
}

/// Held frames after the resize whose conversation over the block is not
/// where the last held frame before it had it, from `s`'s log with the
/// window gone to `rows` 10 ms after its rows came, and the agent drawing
/// its screen again `redraw_after` the resize.
fn faults(s: &Session, rows: u16, redraw_after: Option<Duration>) -> Vec<String> {
    let read = std::fs::read(fixture(s.log)).unwrap();
    let bytes = log::from_text(&read).unwrap();
    let mut recs: Vec<(Duration, Rec<'_>)> = log::read(&bytes)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect();
    let resized = s.typed + Duration::from_millis(10);
    let whole = format!("{}/{}]", s.rows, s.rows);
    let at = recs.iter().position(|r| r.0 > resized).unwrap();
    recs.insert(at, (resized, Rec::Resize { rows, cols: 120 }));
    let size = (56, 120);
    let f0 = Facts::default();
    let made = sink::make_for(Sink::PlaceholderKitty, 10, 7, &f0);
    let mut pipe = Pipe::new(size, f0, made, None);
    pipe.scene.entrance(Some((10, 50)), 8);
    // Held to its last row, as with `TILES_COMPOSE_EARLY=0`.
    pipe.scene.early(When::Never);
    let mut deck = Cards::default();
    let mut agent = vt100::Parser::new(size.0, size.1, 0);
    let mut drawn = Vec::new();
    let (mut held, mut after, mut last) = (0, 0, false);
    // The conversation over the block in the last held frame before the
    // resize.
    let mut stood: Vec<String> = Vec::new();
    let mut out = Vec::new();
    let mut n = 0;
    while n < recs.len() && !last {
        let (at, rec) = &recs[n];
        let mut now = *at;
        let mut later = recs
            .get(n + 1)
            .map_or(now + Duration::from_secs(1), |r| r.0);
        let again = redraw_after.map(|d| resized + d);
        if let Some(t) = again.filter(|t| *t > now && *t < later && drawn.is_empty()) {
            later = t;
        }
        match rec {
            Rec::Resize { rows, cols } => {
                pipe.resize(*rows, *cols, now);
                agent.screen_mut().set_size(*rows, *cols);
            }
            Rec::Card { id, cols, rows } => {
                deck.known.insert(*id, (*cols, *rows));
                deck.fresh.push(*id);
            }
            Rec::Out(b) => {
                pipe.feed(b, now);
                agent.process(b);
            }
            Rec::Facts(_) | Rec::In(_) | Rec::Exit(_) => {}
        }
        loop {
            while let Some(due) = pipe.due().map(|d| d.max(now)).filter(|d| *d < later) {
                pipe.frame(&mut deck, due);
                let f = pipe.shown().unwrap();
                let live = agent_text(agent.screen());
                last |= live.iter().any(|r| r.contains(s.id) && r.contains(&whole));
                if !f.held || last {
                    continue;
                }
                held += 1;
                let shown = frame_text(f);
                if due < resized {
                    // Over the block's first row, its fence's.
                    let over = agent_top(&live, s.id).map_or(0, |t| t.saturating_sub(1));
                    stood = shown[..over].to_vec();
                    continue;
                }
                after += 1;
                let over = stood.len();
                let went = |(a, b): (&String, &String)| a == b || s.scrolled && a.is_empty();
                let kept = shown.get(..over).is_some_and(|shown| {
                    shown.iter().zip(&stood).all(went) && shown.iter().any(|a| !a.is_empty())
                });
                if over == 0 || !kept {
                    out.push(format!(
                        "{} {rows} rows, redraw {redraw_after:?}, {} ms: {:#?} where it stood {stood:#?}",
                        s.id,
                        due.as_millis(),
                        &shown[..over.min(shown.len())],
                    ));
                }
            }
            match again {
                Some(t) if t == later && drawn.is_empty() => {
                    drawn = redraw(agent.screen());
                    pipe.feed(&drawn, t);
                    agent.process(&drawn);
                    now = t;
                    later = recs.get(n + 1).map_or(t + Duration::from_secs(1), |r| r.0);
                }
                _ => break,
            }
        }
        n += 1;
    }
    assert!(
        held >= 10 && after >= 5,
        "{} {rows}: {held} held, {after} after the resize",
        s.id
    );
    out
}

/// Every held frame after resizes to `sizes`, with the agent's screen drawn
/// again for the new size and not.
fn resized(s: &Session, sizes: [u16; 2]) {
    let mut out = Vec::new();
    for rows in sizes {
        for redraw in [None, Some(Duration::from_millis(60))] {
            out.extend(faults(s, rows, redraw));
        }
    }
    assert!(out.is_empty(), "{} frames: {}", out.len(), out.join("\n"));
}

#[test]
fn a_resize_while_claude_codes_block_is_held_keeps_the_conversation_where_it_is() {
    resized(&SHORT, [57, 50]);
}

/// Taller only: a shorter window cuts the agent's scrolled screen at its
/// foot here, where its own would keep the foot and lose the top.
#[test]
fn a_resize_while_claude_codes_block_scrolls_its_view_keeps_the_conversation_where_it_is() {
    resized(&LONG, [57, 62]);
}
