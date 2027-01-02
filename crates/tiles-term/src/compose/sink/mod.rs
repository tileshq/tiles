//! Picture protocols behind [`BandSink`].
//!
//! Every byte a sink writes is a `kitty` or `sixel` command or a cursor
//! move; the text sink writes none, and the encoder writes its cards' rows
//! as text.

pub mod placeholder;
pub mod precut;
pub mod sixel;
pub mod text;
pub mod veil;
pub mod veil_alphas;

#[cfg(test)]
mod tests;

use super::facts::Facts;
use super::route::Sink;
use super::types::{Art, Band, BandSink, CardId};

/// The sink `which` names, for entrances of `frames` engine frames, the
/// blank first and the settled last included (0 for none). Session 0: see
/// [`make_for`].
#[must_use]
pub fn make(which: Sink, frames: u8, facts: &Facts) -> Box<dyn BandSink> {
    make_for(which, frames, 0, facts)
}

/// [`make`] for session `session`, any number this run of Tiles alone has:
/// Warp keeps pictures by id across the sessions of one tab.
#[must_use]
pub fn make_for(which: Sink, frames: u8, session: u64, facts: &Facts) -> Box<dyn BandSink> {
    make_paced(which, frames, 1, session, facts)
}

/// The engine frames drawn to each of main's 50 ms frames on `which` in a
/// terminal that answered `facts`: 3 for 60 fps where it keeps up, else 1,
/// main's own (ADR-104). kitty takes a step as one command naming an
/// animation frame, and Ghostty a step's cells as fast as it draws; iTerm2
/// lowers its own frame rate under a stream of output, Warp decodes a placed
/// picture in 33 to 100 ms, and no other terminal is known to keep up.
#[must_use]
pub fn split(which: Sink, facts: &Facts) -> u8 {
    let ghostty = facts
        .version
        .as_deref()
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("ghostty"));
    match which {
        Sink::PlaceholderKitty => 3,
        Sink::PlaceholderSteps if ghostty => 3,
        Sink::PlaceholderSteps | Sink::Precut | Sink::Sixel | Sink::Text => 1,
    }
}

/// Whether the terminal that answered `facts` keeps a picture a cell and
/// shows a deleted one's cells as a pattern until text is written there:
/// xterm.js (VS Code's terminal), whose image addon keeps each cell's tile
/// of a picture after a kitty delete. Every other terminal on the
/// cut-picture route drops a deleted picture's placement whole.
#[must_use]
pub fn per_cell(facts: &Facts) -> bool {
    facts
        .version
        .as_deref()
        .is_some_and(|v| v.to_ascii_lowercase().starts_with("xterm.js"))
}

/// Engine frames, the settled one included, of an entrance main draws in
/// `frames`, drawn `split` to each of main's (ADR-104).
#[must_use]
pub fn drawn(frames: u16, split: u8) -> u16 {
    frames
        .saturating_sub(1)
        .saturating_mul(u16::from(split.max(1)))
        .saturating_add(1)
}

/// [`make_for`] of an entrance drawn `split` frames to each of main's, the
/// blank first and the settled last of `frames` included.
#[must_use]
pub fn make_paced(
    which: Sink,
    frames: u8,
    split: u8,
    session: u64,
    facts: &Facts,
) -> Box<dyn BandSink> {
    let steps = frames.saturating_sub(2);
    let split = split.max(1);
    // Main's entrance everywhere (ADR-030): kitty plays its own frames;
    // Ghostty and iTerm2 have each frame sent ahead as a picture of its own,
    // named by the cells when the clock says, and the cut-picture route
    // places its frames sent ahead by the clock.
    match which {
        Sink::PlaceholderKitty => {
            Box::new(placeholder::Placeholder::of_session(true, steps, session).paced(split))
        }
        Sink::PlaceholderSteps => {
            Box::new(placeholder::Placeholder::of_session(false, steps, session).paced(split))
        }
        Sink::Precut => Box::new(
            precut::Precut::of_session(steps, session)
                .paced(split)
                .crops(facts.source_rect)
                .per_cell(per_cell(facts)),
        ),
        Sink::Sixel => Box::new(sixel::Sixel::new(steps, facts)),
        Sink::Text => Box::new(text::Text::default()),
    }
}

/// What the scene plays for `sink` of an entrance of `frames` (the engine's
/// frame count, the settled one included, and milliseconds between two;
/// `None` for off): those frames and the steps it picks of them.
#[must_use]
pub fn entrance(sink: &dyn BandSink, frames: Option<(u16, u16)>) -> (Option<(u16, u16)>, u8) {
    // A sink that fades by itself steps at the screen's pace, not the
    // engine's frames.
    if sink.fades() && frames.is_some() {
        (Some((16, 17)), 14)
    } else {
        (frames, sink.steps())
    }
}

/// The largest picture sent, in bytes: one goes in one write, and no key
/// reaches the agent before its end. The largest board seen is a fifth of it;
/// a file put in the cache can be anything.
pub(crate) const MAX_PICTURE: usize = 2 << 20;

/// Card rows `first` to `first + count` at frame `step`, unless there is no
/// picture of them, or one past [`MAX_PICTURE`].
fn picture(art: &mut dyn Art, card: CardId, step: u8, first: u16, count: u16) -> Option<Vec<u8>> {
    art.png(card, step, first, count)
        .filter(|png| png.len() <= MAX_PICTURE)
}

/// The entrance frames sent ahead for card `card`, engine frames 1 to this
/// one: its own count's moving frames, a dashboard's more than one card's,
/// where the art knows it; else `steps`, the session's. None where the sink
/// plays none.
fn moving(art: &mut dyn Art, card: CardId, steps: u8) -> u8 {
    if steps == 0 {
        return 0;
    }
    let most = u16::from(u8::MAX - 2);
    art.frames(card).map_or(steps, |n| {
        u8::try_from(n.saturating_sub(2).min(most)).unwrap_or_default()
    })
}

/// Engine frames 1 to `moving` in the order they go ahead: main's first,
/// every `split`-th, then those between them, which may come too late and
/// are then never sent (ADR-104). All of them first for `split` 1.
fn order(moving: u8, split: u8) -> (Vec<u8>, Vec<u8>) {
    let split = split.max(1);
    (1..=moving).partition(|frame| frame % split == 0)
}

/// The step [`super::types::Art::png`] takes for the settled card.
const SETTLED: u8 = u8::MAX;

/// The engine frame `band` shows, `None` the settled card. Frame 0 is the
/// empty card and is never shown.
fn frame_of(band: &Band) -> Option<u8> {
    (band.step < band.steps).then(|| band.step.max(1))
}

/// An even id from `first` to `last` (both even) drawn from session
/// `session`, for its first picture: neighbouring tokens land far apart.
fn session_start(session: u64, first: u32, last: u32) -> u32 {
    // splitmix64's finaliser.
    let mut z = session.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let even = u64::from((last - first) / 2 + 1);
    first + 2 * u32::try_from(z % even).unwrap_or(0)
}

/// Image ids of Tiles' own pictures, even ones only: every card's
/// (`kitty::CardImages`) is odd, so none of ours lands on a card's. An id
/// waiting to be freed is not taken again: the list empties when the
/// entrance ends, long before the ids come round.
struct Ids {
    next: u32,
    first: u32,
    last: u32,
}

impl Ids {
    /// Ids from `start`, wrapping from `last` to `first`; all three even.
    fn new(start: u32, first: u32, last: u32) -> Self {
        Self {
            next: start,
            first,
            last,
        }
    }

    fn take(&mut self) -> u32 {
        let id = self.next;
        self.next = if id >= self.last { self.first } else { id + 2 };
        id
    }
}

/// Moves the cursor to screen cell `row`, `col`, from 0.
fn cup(out: &mut Vec<u8>, row: u16, col: u16) {
    let at = format!("\x1b[{};{}H", u32::from(row) + 1, u32::from(col) + 1);
    out.extend_from_slice(at.as_bytes());
}
