//! The invisible screen's stream path on the recorded sessions
//! (`tiles_term::compose`): `split` is the first parser every byte of the
//! agent's output meets, `sniff::Splitter`, alone; `pipe` is the whole pipe
//! on one sink, each read fed as it came, each frame made when it fell due,
//! each resize, and two seconds after the last read so the entrances end,
//! as `tests/replay` replays a session.
//!
//! The pipe is driven as `tiles run` drives it: each frame lands in the
//! terminal as it is written (`Pipe::drawn`, `Pipe::landed`), and the
//! pictures the pipe asks for are made as its maker thread makes them
//! (ADR-144), between frames. That maker is instant, and its time is kept
//! apart from the pipe's: `stream/make/*` times it, so a slower picture
//! still shows.
//!
//! The cards are flat stand-ins of each card's real size, so the pipe's own
//! work (the memory terminal, the router, the frame, the encoder and the
//! sink) is what is timed, not drawing a chart.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::Duration;

use tiles_bench::session::Session;
use tiles_bench::{Settings, apart, bench, bench_apart};
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::scene::When;
use tiles_term::compose::sink;
use tiles_term::compose::sniff::{Item, Splitter};
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::image::Rgba;

/// The sinks that draw a card, by bench name: the three that draw
/// pictures, and the one that draws each card as its text in a terminal
/// that shows none.
const SINKS: [(&str, Sink); 4] = [
    ("kitty", Sink::PlaceholderKitty),
    ("precut", Sink::Precut),
    ("sixel", Sink::Sixel),
    ("text", Sink::Text),
];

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
    fn text(&mut self, card: CardId) -> Vec<String> {
        // A card's title, six values and where its picture is.
        let mut lines = vec![format!("\u{258d} Card {card:06x}")];
        lines.extend((1..=6).map(|n| format!("  week: W{n} \u{b7} signups: {}", 400 + n)));
        lines.push(format!("  PNG: /cache/cards/{card:06x}.png"));
        lines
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

/// Every read of `session` through one splitter: the pieces' bytes.
fn split(session: &Session) -> usize {
    let mut splitter = Splitter::default();
    let mut out = 0;
    for (_, rec) in &session.records {
        if let Rec::Out(bytes) = rec {
            splitter.feed(bytes, &mut |item| {
                out += match black_box(item) {
                    Item::Text(b) | Item::String(_, b, _) => b.len(),
                    Item::Csi(b, _) => b.len() + 1,
                    Item::Esc(..) | Item::Cut(_) => 1,
                    Item::Escape => 0,
                };
            });
        }
    }
    out
}

/// Most pictures made between two frames: past it the pipe asks without
/// end.
const MOST_MADE: usize = 10_000;

/// Makes every picture the pipe asks for, as `tiles run` gives its maker
/// each (`give`), the maker's time kept apart from the pipe's.
fn make(pipe: &mut Pipe, cards: &mut Cards) {
    let mut asked = 0;
    while pipe.making().is_some() {
        asked += 1;
        assert!(asked <= MOST_MADE, "the pipe asks for pictures without end");
        if let Some(job) = pipe.ahead(cards) {
            let made = apart(|| job.run());
            pipe.made(made);
        }
    }
}

/// Every frame of the pipe due before `until`: the bytes they wrote. Each
/// lands as it is written, as a frame of `tiles run`'s (`turn_end`).
fn frames(pipe: &mut Pipe, cards: &mut Cards, now: &mut Duration, until: Duration) -> usize {
    make(pipe, cards);
    let mut out = 0;
    while let Some(due) = pipe.due().filter(|d| *d < until) {
        *now = (*now).max(due);
        out += pipe.frame(cards, *now).len();
        pipe.drawn(*now);
        pipe.landed(*now);
        make(pipe, cards);
    }
    out
}

/// `session` through the pipe on `which`: the bytes it wrote.
fn pipe(session: &Session, which: Sink) -> usize {
    let made = sink::make(which, FRAMES, &session.facts);
    let (entrance, steps) = sink::entrance(made.as_ref(), Some((u16::from(FRAMES), 50)));
    let panel = session.name.starts_with("opencode").then_some((120, 42));
    let mut pipe = Pipe::new(session.size, session.facts.clone(), made, panel);
    pipe.scene.entrance(entrance, steps);
    // A maker makes the pictures (ADR-144).
    pipe.owing(true);
    // As `tiles run` sets the scene: each card's place made when its tool
    // returns, a block held to its last row where it cannot be (ADR-238).
    pipe.scene.early(When::Never);
    pipe.scene.ahead_cards(true);
    let mut cards = Cards {
        known: BTreeMap::new(),
        fresh: Vec::new(),
        cell: session.facts.cell_px.unwrap_or((9, 18)),
    };
    let mut size = session.size;
    let mut now = Duration::ZERO;
    let mut out = 0;
    for (at, rec) in &session.records {
        out += frames(&mut pipe, &mut cards, &mut now, *at);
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
                out += effects.to_agent.len() + effects.to_terminal.len();
            }
            _ => {}
        }
    }
    let end = session.records.last().map_or(Duration::ZERO, |(at, _)| *at) + Duration::from_secs(2);
    out += frames(&mut pipe, &mut cards, &mut now, end);
    assert!(!pipe.failed(), "{}: the pipe handed over", session.name);
    out
}

fn main() {
    let settings = Settings::from_args();
    let sessions = Session::all();
    for session in &sessions {
        let _ = bench(&settings, &format!("stream/split/{}", session.name), || {
            split(session)
        });
    }
    for session in &sessions {
        for (sink_name, which) in SINKS {
            let name = format!("stream/pipe/{}/{sink_name}", session.name);
            let maker = format!("stream/make/{}/{sink_name}", session.name);
            let _ = bench_apart(&settings, &name, &maker, || pipe(session, which));
        }
    }
}
