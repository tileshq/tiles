//! The pipe of the invisible screen on a recorded session, as
//! `bench-stream` times it and its tests read it: each read fed as it came,
//! each frame made when it fell due, each resize, and two seconds after the
//! last read so the entrances end, as `tests/replay` replays a session.
//!
//! The cards are flat stand-ins of each card's real size, so the pipe's own
//! work (the memory terminal, the router, the frame, the encoder and the
//! sink) is what is timed, not drawing a chart.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::image::Rgba;

use crate::session::Session;

/// Engine frames of an entrance, 50 ms apart: main's.
const FRAMES: u8 = 10;

/// The session's cards, by the log's record of each.
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
    cell: (u16, u16),
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16 * 1024])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let (cols, rows) = *self.known.get(&card)?;
        let count = count.min(rows.checked_sub(first)?);
        let w = u32::from(cols) * u32::from(self.cell.0);
        let h = u32::from(count) * u32::from(self.cell.1);
        let colour = [40 + step.min(35) * 6, 90, 200, 255];
        Rgba::new(w, h, colour.repeat(usize::try_from(w * h).ok()?))
    }
}

impl Deck for Cards {
    fn card(&mut self, id: &str) -> Option<Card> {
        tiles_term::compose::logged_ids(id).find_map(|id| {
            let (cols, rows) = *self.known.get(&id)?;
            Some(Card { id, cols, rows })
        })
    }
    fn missing(&mut self) -> bool {
        false
    }
    fn fresh(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.fresh)
    }
}

/// Every frame of the pipe due before `until`, each frame's bytes given to
/// `wrote`.
fn frames(
    pipe: &mut Pipe,
    cards: &mut Cards,
    now: &mut Duration,
    until: Duration,
    wrote: &mut impl FnMut(&[u8]),
) {
    while let Some(due) = pipe.due().filter(|d| *d < until) {
        *now = (*now).max(due);
        wrote(&pipe.frame(cards, *now));
    }
}

/// `session` through the pipe on `which`, each piece of bytes it wrote to
/// the agent or the terminal given to `wrote`, in order.
///
/// # Panics
///
/// When the pipe hands the session over: the benches' own sessions never
/// make it.
pub fn pipe(session: &Session, which: Sink, mut wrote: impl FnMut(&[u8])) {
    let made = sink::make(which, FRAMES, &session.facts);
    let (entrance, steps) = sink::entrance(made.as_ref(), Some((u16::from(FRAMES), 50)));
    let panel = session.name.starts_with("opencode").then_some((120, 42));
    let mut pipe = Pipe::new(session.size, session.facts.clone(), made, panel);
    pipe.scene.entrance(entrance, steps);
    let mut cards = Cards {
        known: BTreeMap::new(),
        fresh: Vec::new(),
        cell: session.facts.cell_px.unwrap_or((9, 18)),
    };
    let mut size = session.size;
    let mut now = Duration::ZERO;
    for (at, rec) in &session.records {
        frames(&mut pipe, &mut cards, &mut now, *at, &mut wrote);
        // A frame is never before what made it due.
        now = now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } if (rows, cols) != size => {
                size = (rows, cols);
                pipe.resize(rows, cols, *at);
            }
            Rec::Card { id, cols, rows } => {
                cards.known.insert(id, (cols, rows));
                cards.fresh.push(id);
            }
            Rec::Out(bytes) => {
                let effects = pipe.feed(bytes, *at);
                wrote(&effects.to_agent);
                wrote(&effects.to_terminal);
            }
            _ => {}
        }
    }
    let end = session.records.last().map_or(Duration::ZERO, |(at, _)| *at) + Duration::from_secs(2);
    frames(&mut pipe, &mut cards, &mut now, end, &mut wrote);
    assert!(!pipe.failed(), "{}: the pipe handed over", session.name);
}
