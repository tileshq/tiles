//! A recorded session through the whole pipe on one sink, and what a
//! terminal would have been sent: the frames, the marker text left on its
//! screen, and each picture with the rows it covers.

use std::collections::BTreeMap;
use std::time::Duration;

use tiles_term::compose::facts::Facts;
use tiles_term::compose::frame::Card;
use tiles_term::compose::pipe::{Deck, Pipe};
use tiles_term::compose::route::Sink;
use tiles_term::compose::types::{Art, CardId, Rec};
use tiles_term::compose::{log, sink};
use tiles_term::image::Rgba;

/// A fixture by its path under `fixtures/compose/`.
pub fn fixture(name: &str) -> String {
    format!(
        "{}/../../fixtures/compose/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// The engine frame step `step` names for the settled card.
pub const SETTLED: u8 = u8::MAX;

/// The colour the cards are drawn in at engine frame `frame`: frames 1 to
/// 35 each a colour of their own, red and green in fifths telling the frame,
/// blue none; the settled card one with blue.
fn colour_of(frame: u8) -> [u8; 4] {
    match frame {
        1..=35 => [51 * (frame / 6), 51 * (frame % 6), 0, 255],
        _ => [40, 90, 200, 255],
    }
}

/// The engine frame a sixel of one colour shows, by the colour of its first
/// register, in percents: `SETTLED` for the settled card.
fn frame_of_sixel(sixel: &str) -> Option<u8> {
    let mut pct = sixel.split('#').nth(1)?.split(';').skip(2);
    let mut next = || pct.next()?.parse::<u16>().ok();
    let (r, g, b) = (next()?, next()?, next()?);
    match (b, r % 20, g % 20, r / 20 * 6 + g / 20) {
        // A fifth is 20 percent: 6 red levels of 6 green, no blue.
        (0, 0, 0, k @ 1..=35) => u8::try_from(k).ok(),
        _ => Some(SETTLED),
    }
}

/// The cards of the log, drawn for cells of `cell` pixels, one colour a
/// frame.
struct Cards {
    known: BTreeMap<CardId, (u16, u16)>,
    fresh: Vec<CardId>,
    cell: (u16, u16),
}

impl Art for Cards {
    fn png(&mut self, card: CardId, _: u8, _: u16, _: u16) -> Option<Vec<u8>> {
        self.known.contains_key(&card).then(|| vec![1; 16])
    }
    fn size(&mut self, card: CardId) -> Option<(u16, u16)> {
        self.known.get(&card).copied()
    }
    fn rgba(&mut self, card: CardId, step: u8, first: u16, count: u16) -> Option<Rgba> {
        let (cols, rows) = *self.known.get(&card)?;
        let count = count.min(rows.checked_sub(first)?);
        let w = u32::from(cols) * u32::from(self.cell.0);
        let h = u32::from(count) * u32::from(self.cell.1);
        Rgba::new(w, h, colour_of(step).repeat((w * h) as usize))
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

/// One picture sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    /// The screen row of its top, from 0.
    pub row: u16,
    /// Its height in pixels; for a kitty picture, its rows times the cell's.
    pub px: u32,
    /// For a sixel, the engine frame it shows, `SETTLED` for the settled
    /// card.
    pub frame: Option<u8>,
    /// When it was sent.
    pub at: Duration,
}

/// The screen row, from 0, the last cursor move before `at` names.
fn row_before(text: &str, at: usize) -> u16 {
    let before = &text[..at];
    let cup = &before[before.rfind("\x1b[").unwrap() + 2..];
    cup.split(';').next().unwrap().parse::<u16>().unwrap() - 1
}

/// Every sixel in `out`.
fn sixels(text: &str) -> Vec<Picture> {
    let head = "\x1bP0;1;0q\"1;1;";
    text.match_indices(head)
        .map(|(at, _)| {
            let wh = text[at + head.len()..]
                .split(['#', '\x1b', '-'])
                .next()
                .unwrap();
            Picture {
                row: row_before(text, at),
                px: wh.split(';').nth(1).unwrap().parse().unwrap(),
                frame: frame_of_sixel(&text[at + head.len()..]),
                at: Duration::ZERO,
            }
        })
        .collect()
}

/// Every kitty picture placed in `out`, at cells of `cell_h` pixels.
fn kitty(text: &str, cell_h: u32) -> Vec<Picture> {
    text.match_indices("\x1b_Ga=T,")
        .map(|(at, _)| {
            let keys = text[at + 3..].split([';', '\x1b']).next().unwrap();
            let rows: u32 = keys
                .split(',')
                .find_map(|k| k.strip_prefix("r="))
                .and_then(|r| r.parse().ok())
                .unwrap_or(0);
            Picture {
                row: row_before(text, at),
                px: rows * cell_h,
                frame: None,
                at: Duration::ZERO,
            }
        })
        .collect()
}

/// What the terminal was sent.
#[derive(Default)]
pub struct Seen {
    pub frames: usize,
    /// Frames that leave a token's text on the screen.
    pub marker: usize,
    pub pictures: Vec<Picture>,
    /// Pictures reaching the screen's last row, which a sixel scrolls.
    pub last_row: usize,
    /// Frames with no card after one was shown.
    pub taken_back: usize,
    /// Pictures sent after the first resize.
    pub after_resize: usize,
    /// Kitty pictures deleted by their id.
    pub deleted: usize,
    /// Every byte sent.
    pub bytes: Vec<u8>,
}

impl Seen {
    /// Each entrance the sixels played: from a picture of engine frame 1 to
    /// the first of the settled card after it, the frames as they changed,
    /// in milliseconds from the first.
    pub fn entrances(&self) -> Vec<Vec<(u64, u8)>> {
        let mut out: Vec<Vec<(u64, u8)>> = Vec::new();
        let mut playing: Option<(Duration, Vec<(u64, u8)>)> = None;
        for picture in &self.pictures {
            let Some(frame) = picture.frame else {
                continue;
            };
            if frame == 1 && playing.is_none() {
                playing = Some((picture.at, Vec::new()));
            }
            let Some((since, seen)) = &mut playing else {
                continue;
            };
            let ms = u64::try_from(picture.at.saturating_sub(*since).as_millis()).unwrap();
            if seen.last().map(|(_, f)| *f) != Some(frame) {
                seen.push((ms, frame));
            }
            if frame == SETTLED {
                out.extend(playing.take().map(|(_, seen)| seen));
            }
        }
        out.extend(playing.map(|(_, seen)| seen));
        out
    }
}

impl std::fmt::Debug for Seen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Seen")
            .field("frames", &self.frames)
            .field("marker", &self.marker)
            .field("pictures", &self.pictures.len())
            .field("last_row", &self.last_row)
            .field("taken_back", &self.taken_back)
            .field("after_resize", &self.after_resize)
            .field("deleted", &self.deleted)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// The pipe and the terminal's screen as it goes.
struct Lab {
    pipe: Pipe,
    cards: Cards,
    seen: vt100::Parser,
    size: (u16, u16),
    now: Duration,
    shown: bool,
    resized: bool,
    out: Seen,
}

impl Lab {
    /// Every frame due until `until`.
    fn run(&mut self, until: Duration) {
        while let Some(due) = self.pipe.due().filter(|d| *d < until) {
            self.now = self.now.max(due);
            let bytes = self.pipe.frame(&mut self.cards, self.now);
            if bytes.is_empty() {
                continue;
            }
            self.seen.process(&bytes);
            self.out.frames += 1;
            if self.seen.screen().contents().contains("[tile:") {
                self.out.marker += 1;
            }
            let text = String::from_utf8_lossy(&bytes);
            let cell_h = u32::from(self.cards.cell.1);
            let mut found = sixels(&text);
            found.extend(kitty(&text, cell_h));
            for mut picture in found {
                picture.at = self.now;
                let bottom = u32::from(picture.row) + picture.px.div_ceil(cell_h);
                self.out.last_row += usize::from(bottom >= u32::from(self.size.0));
                self.out.after_resize += usize::from(self.resized);
                self.out.pictures.push(picture);
            }
            self.out.deleted += text.matches("\x1b_Ga=d,d=I,").count();
            self.out.bytes.extend_from_slice(&bytes);
            let bands = self.pipe.shown().is_some_and(|f| !f.bands.is_empty());
            self.out.taken_back += usize::from(self.shown && !bands);
            self.shown |= bands;
        }
    }
}

/// The records of the log at `path`.
fn records(text: &[u8]) -> Vec<(Duration, Rec<'_>)> {
    log::read(text)
        .map(|(us, r)| (Duration::from_micros(us), r))
        .collect()
}

/// The facts the log at `path` was recorded with.
pub fn facts_of(path: &str) -> Facts {
    let bytes = log::from_text(&std::fs::read(path).unwrap()).unwrap();
    records(&bytes)
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Facts(j) => Facts::from_json(j),
            _ => None,
        })
        .unwrap()
}

/// The log at `path` through the pipe on `which`, with `facts`, in a
/// harness with `panel` (`OpenCode`'s side panel, as a session names it).
pub fn replay(path: &str, which: Sink, facts: &Facts, panel: Option<(u16, u16)>) -> Seen {
    replay_frames(path, which, facts, panel, 10)
}

/// [`replay`] with an entrance of `frames` engine frames 50 ms apart, the
/// blank first and the settled last included: main's 10, reduce motion's 4.
pub fn replay_frames(
    path: &str,
    which: Sink,
    facts: &Facts,
    panel: Option<(u16, u16)>,
    frames: u8,
) -> Seen {
    let bytes = log::from_text(&std::fs::read(path).unwrap()).unwrap();
    let recs = records(&bytes);
    let size = recs
        .iter()
        .find_map(|(_, r)| match r {
            Rec::Resize { rows, cols } => Some((*rows, *cols)),
            _ => None,
        })
        .unwrap();
    let made = sink::make(which, frames, facts);
    let (entrance, steps) = sink::entrance(made.as_ref(), Some((u16::from(frames), 50)));
    let mut pipe = Pipe::new(size, facts.clone(), made, panel);
    pipe.scene.entrance(entrance, steps);
    let mut lab = Lab {
        pipe,
        cards: Cards {
            known: BTreeMap::new(),
            fresh: Vec::new(),
            cell: facts.cell_px.unwrap(),
        },
        seen: vt100::Parser::new(size.0, size.1, 0),
        size,
        now: Duration::ZERO,
        shown: false,
        resized: false,
        out: Seen::default(),
    };
    for (at, rec) in &recs {
        lab.run(*at);
        // A frame is never before what made it due.
        lab.now = lab.now.max(*at);
        match *rec {
            Rec::Resize { rows, cols } if (rows, cols) != lab.size => {
                lab.size = (rows, cols);
                lab.pipe.resize(rows, cols, *at);
                lab.seen.screen_mut().set_size(rows, cols);
                lab.resized = true;
            }
            Rec::Card { id, cols, rows } => {
                lab.cards.known.insert(id, (cols, rows));
                lab.cards.fresh.push(id);
            }
            Rec::Out(b) => {
                let _ = lab.pipe.feed(b, *at);
            }
            _ => {}
        }
    }
    lab.run(recs.last().unwrap().0 + Duration::from_secs(2));
    lab.out
}
