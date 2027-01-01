//! Cards as placeholder cells: kitty, Ghostty and iTerm2.
//!
//! A card goes to the terminal once, ahead of any frame, as a picture with
//! a virtual placement; its cells in the frame are text that names the
//! picture by its colour. A card that moves or clips is text that moves, and
//! costs no picture byte.
//!
//! The entrance is sent ahead too. In kitty it is one picture with
//! animation frames, and a step is one command naming the frame, the cells
//! left as they are. Ghostty and iTerm2 do not play kitty's animation, so
//! there each step is a picture of its own and the encoder writes the
//! band's cells again in the next one's colour. A card whose entrance did not
//! get there ahead shows settled: an entrance is never sent late. At 60 fps
//! main's frames go first and the ones between them after (ADR-104).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use super::{Ids, SETTLED, frame_of, moving, order, picture, session_start};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};
use crate::diacritics::DIACRITICS;
use crate::kitty;

/// First image id of the entrances, in the 24 bits a cell's colour holds.
pub(super) const FIRST_IMAGE: u32 = 0x50_0000;
/// Last one before they wrap; the veils take the ids past it.
pub(super) const LAST_IMAGE: u32 = 0x5f_fffe;

/// The gap kitty stores beside a frame. It never runs: an animation is
/// stopped, and each frame is named when its time comes.
const GAP_MS: u32 = 40;

/// A card's entrance in the terminal.
enum Entrance {
    /// One picture, engine frames 1 to `frames` as its animation frames in
    /// the order sent (`order`, the engine frame of each animation frame,
    /// main's first), and the engine frame it shows now.
    Animation {
        image: u32,
        frames: u8,
        order: Vec<u8>,
        shown: u8,
    },
    /// Engine frame n+1 as `images[n]`.
    Cells { images: Vec<u32> },
}

impl Entrance {
    fn frames(&self) -> u8 {
        match self {
            Self::Animation { frames, .. } => *frames,
            Self::Cells { images } => u8::try_from(images.len()).unwrap_or(SETTLED),
        }
    }

    /// The picture showing engine frame `frame`, from 1.
    fn image(&self, frame: u8) -> Option<u32> {
        match self {
            Self::Animation { image, .. } => Some(*image),
            Self::Cells { images } => images.get(usize::from(frame.checked_sub(1)?)).copied(),
        }
    }

    fn images(&self) -> &[u32] {
        match self {
            Self::Animation { image, .. } => std::slice::from_ref(image),
            Self::Cells { images } => images,
        }
    }
}

/// A card in the terminal.
struct Sent {
    /// The picture its cells name.
    image: u32,
    /// The size that picture was drawn for, in cells.
    size: (u16, u16),
    /// The size it is fitted to: another one while the window is dragged.
    fitted: (u16, u16),
    /// A newer picture of it, sent and not placed, and its size in cells.
    /// The next frame that shows the card takes it.
    newer: Option<(u32, (u16, u16))>,
    /// A frame has shown it.
    seen: bool,
    entrance: Option<Entrance>,
    /// The card has been drawn settled: no entrance of it plays any more.
    over: bool,
}

/// The first `cols` placeholder characters of a card's row `row`, as
/// [`kitty::placeholder_rows`] makes them, without the colour, which the
/// encoder writes; a space for each past what the marks number.
fn marks(row: usize, cols: u16) -> String {
    let mut out = String::with_capacity(usize::from(cols) * 8);
    for col in 0..usize::from(cols) {
        match (DIACRITICS.get(row), DIACRITICS.get(col)) {
            (Some(row), Some(col)) => out.extend([kitty::PLACEHOLDER, *row, *col]),
            _ => out.push(' '),
        }
    }
    out
}

/// A session's card image ids, by card.
struct Images {
    run: kitty::CardImages,
    of: HashMap<CardId, u32>,
}

impl Images {
    fn of(&mut self, card: CardId) -> u32 {
        let run = &mut self.run;
        *self
            .of
            .entry(card)
            .or_insert_with(|| run.id(&format!("{card:06x}")))
    }
}

/// The placeholder sink.
pub struct Placeholder {
    /// kitty: the steps are one picture's animation frames.
    animates: bool,
    /// One card's entrance frames sent ahead, engine frames 1 to this one;
    /// a card with a count of its own, a dashboard, sends its own.
    steps: u8,
    ids: Ids,
    /// The image id each card's cells name: the next of the session's
    /// (ADR-130), taken the first time a frame or an upload names the card.
    images: RefCell<Images>,
    /// Cards sent. `None`: the art had no picture of it.
    cards: BTreeMap<CardId, Option<Sent>>,
    /// Engine frames drawn to each of main's (ADR-104).
    split: u8,
    /// What the last prepare left to send after it: entrance frames
    /// between main's.
    later: Vec<u8>,
}

impl Placeholder {
    /// A sink of entrances of `steps` frames (0 for none), for a session
    /// of number 0. `animates`: the terminal has kitty's animation.
    #[must_use]
    pub fn new(animates: bool, steps: u8) -> Self {
        Self::of_session(animates, steps, 0)
    }

    /// [`Placeholder::new`] for session `session`. A picture stays in the
    /// window after its session when the session is killed, and a picture
    /// sent under its id again repaints every cell that names it, so each
    /// session takes its ids from a place of its own: its cards' from the
    /// session's run (ADR-130), the rest from a start drawn from it.
    #[must_use]
    pub fn of_session(animates: bool, steps: u8, session: u64) -> Self {
        Self {
            animates,
            steps,
            ids: Ids::new(
                session_start(session, FIRST_IMAGE, LAST_IMAGE),
                FIRST_IMAGE,
                LAST_IMAGE,
            ),
            images: RefCell::new(Images {
                run: kitty::CardImages::new(session),
                of: HashMap::new(),
            }),
            cards: BTreeMap::new(),
            split: 1,
            later: Vec::new(),
        }
    }

    /// The same sink for entrances drawn `split` frames to each of main's
    /// (ADR-104): main's go ahead first, the ones between them after.
    #[must_use]
    pub fn paced(mut self, split: u8) -> Self {
        self.split = split.max(1);
        self
    }

    /// Card `card`'s image id.
    fn image(&self, card: CardId) -> u32 {
        self.images.borrow_mut().of(card)
    }

    /// The picture `band`'s cells name: an entrance frame, else the card.
    fn picture(&self, band: &Band) -> u32 {
        let Some(Some(sent)) = self.cards.get(&band.card) else {
            return self.image(band.card);
        };
        // The entrance is of the first size only.
        sent.entrance
            .as_ref()
            .filter(|_| !sent.over && band.card_cols == sent.size.0)
            .and_then(|e| e.image(frame_of(band)?))
            .unwrap_or(sent.newer.map_or(sent.image, |(image, _)| image))
    }

    /// Sends a newer picture of a card that is in the terminal, under an id
    /// of its own and nowhere placed: the one on screen stays until a frame
    /// shows this one. An entrance that has not played is of the old card.
    fn renew(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        let size = art.size(card).filter(|(c, r)| *c > 0 && *r > 0);
        let png = size.and_then(|(_, rows)| picture(art, card, SETTLED, 0, rows));
        let Some(Some(sent)) = self.cards.get_mut(&card) else {
            return;
        };
        for image in sent.entrance.iter().flat_map(Entrance::images) {
            out.extend(kitty::delete(*image));
        }
        sent.entrance = None;
        let (Some((cols, rows)), Some(png)) = (size, png) else {
            return;
        };
        if let Some((image, _)) = sent.newer.take() {
            out.extend(kitty::delete(image));
        }
        let image = self.ids.take();
        out.extend(kitty::transmit_png(image, &png));
        sent.newer = Some((image, clamp(cols, rows)));
    }

    /// Sends card `card`'s settled picture, once.
    fn upload(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) -> bool {
        if let Some(known) = self.cards.get(&card) {
            return known.is_some();
        }
        let size = art.size(card).filter(|(c, r)| *c > 0 && *r > 0);
        let picture =
            size.and_then(|(cols, rows)| Some((cols, rows, picture(art, card, SETTLED, 0, rows)?)));
        let Some((cols, rows, png)) = picture else {
            self.cards.insert(card, None);
            return false;
        };
        let (cols, rows) = clamp(cols, rows);
        let image = self.image(card);
        out.extend(kitty::virtual_png_fitted(image, &png, cols, rows));
        self.cards.insert(
            card,
            Some(Sent {
                image,
                size: (cols, rows),
                fitted: (cols, rows),
                newer: None,
                seen: false,
                entrance: None,
                over: false,
            }),
        );
        true
    }

    /// Sends card `card`'s entrance, whole or not at all: half an entrance
    /// would stop on a frame that is not there.
    fn send_entrance(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        let frames = moving(art, card, self.steps);
        let Some((cols, rows)) = art.size(card).filter(|_| frames > 0) else {
            return;
        };
        let pngs: Option<Vec<Vec<u8>>> = (1..=frames)
            .map(|frame| picture(art, card, frame, 0, rows))
            .collect();
        let Some(pngs) = pngs else {
            return;
        };
        let (cols, rows) = clamp(cols, rows);
        let (first, then) = order(frames, self.split);
        let png = |frame: u8| &pngs[usize::from(frame - 1)];
        let mut later = Vec::new();
        let entrance = if self.animates {
            let image = self.ids.take();
            for (n, frame) in first.iter().enumerate() {
                out.extend(if n == 0 {
                    kitty::transmit_png(image, png(*frame))
                } else {
                    kitty::frame_png(image, png(*frame), GAP_MS)
                });
            }
            out.extend(kitty::virtual_place(image, cols, rows));
            for frame in &then {
                later.extend(kitty::frame_png(image, png(*frame), GAP_MS));
            }
            Entrance::Animation {
                image,
                frames,
                shown: first.first().copied().unwrap_or(1),
                order: first.into_iter().chain(then).collect(),
            }
        } else {
            let mut images = vec![0; usize::from(frames)];
            for (n, frame) in first.iter().chain(&then).enumerate() {
                let image = self.ids.take();
                let to = if n < first.len() {
                    &mut *out
                } else {
                    &mut later
                };
                to.extend(kitty::virtual_png(image, png(*frame), cols, rows));
                images[usize::from(frame - 1)] = image;
            }
            Entrance::Cells { images }
        };
        self.later = later;
        if let Some(Some(sent)) = self.cards.get_mut(&card) {
            sent.entrance = Some(entrance);
        }
    }
}

/// A card's size within what the protocol can number.
fn clamp(cols: u16, rows: u16) -> (u16, u16) {
    (cols.min(kitty::MAX_CELLS), rows.min(kitty::MAX_CELLS))
}

impl BandSink for Placeholder {
    fn bubbles(&self) -> bool {
        true
    }

    fn name(&self) -> &'static str {
        if self.animates {
            "placeholder-kitty"
        } else {
            "placeholder-steps"
        }
    }

    fn steps(&self) -> u8 {
        self.steps
    }

    fn light_steps(&self) -> bool {
        // kitty names an animation frame; elsewhere a step names another
        // picture in every cell of the card.
        self.animates
    }

    fn later(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.later)
    }

    fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        self.later.clear();
        if matches!(self.cards.get(&card), Some(Some(sent)) if sent.seen) {
            self.renew(card, art, out);
            return;
        }
        // Not on screen yet: the same id again, and its entrance with it.
        let before = self.cards.remove(&card).flatten();
        for image in before
            .iter()
            .filter_map(|sent| sent.entrance.as_ref())
            .flat_map(Entrance::images)
        {
            out.extend(kitty::delete(*image));
        }
        if self.upload(card, art, out) {
            self.send_entrance(card, art, out);
        } else if let Some(sent) = before {
            // What was sent is still in the terminal, to show and to take
            // away.
            let sent = Sent {
                entrance: None,
                ..sent
            };
            self.cards.insert(card, Some(sent));
        }
    }

    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
        // No picture of it can be made: blank cells on the surround. One not
        // sent yet is sent by `draw` in this same frame.
        if matches!(self.cards.get(&band.card), Some(None)) {
            return None;
        }
        let at = usize::from(band.first) + usize::from(row);
        let text = if at < usize::from(band.card_rows) {
            marks(at, band.cols)
        } else {
            " ".repeat(usize::from(band.cols))
        };
        let [_, r, g, b] = self.picture(band).to_be_bytes();
        Some((Colour::Rgb(r, g, b), text))
    }

    fn draw(&mut self, _prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        for band in next {
            self.upload(band.card, art, out);
        }
        for (card, sent) in &mut self.cards {
            let Some(sent) = sent else { continue };
            // Every copy is as wide as the lowest, whose cells are the
            // conversation's width now.
            if let Some(b) = next.iter().rev().find(|b| b.card == *card) {
                sent.seen = true;
                let fit = clamp(b.card_cols, b.card_rows);
                if let Some((image, size)) = sent.newer.take() {
                    let old = std::mem::replace(&mut sent.image, image);
                    sent.size = size;
                    out.extend(kitty::virtual_fit(image, fit.0, fit.1));
                    out.extend(kitty::delete(old));
                } else if fit != sent.fitted {
                    out.extend(kitty::virtual_fit(sent.image, fit.0, fit.1));
                }
                sent.fitted = fit;
            }
            let Some(entrance) = &mut sent.entrance else {
                continue;
            };
            let frames = entrance.frames();
            let mut here = next.iter().filter(|b| b.card == *card).peekable();
            if here.peek().is_none() {
                continue;
            }
            let frame = here.find_map(frame_of).map(|f| f.min(frames));
            if sent.over {
                // The frame before this one drew the card settled, so no
                // cell names the entrance now.
                for image in entrance.images() {
                    out.extend(kitty::delete(*image));
                }
                sent.entrance = None;
                continue;
            }
            match (frame, entrance) {
                (None, _) => sent.over = true,
                (
                    Some(frame),
                    Entrance::Animation {
                        image,
                        order,
                        shown,
                        ..
                    },
                ) if frame != *shown => {
                    // Its animation frame: main's were sent first.
                    if let Some(at) = order.iter().position(|f| *f == frame) {
                        let at = u32::try_from(at + 1).unwrap_or(u32::MAX);
                        out.extend(kitty::show_frame(*image, at));
                        *shown = frame;
                    }
                }
                _ => {}
            }
        }
    }

    /// A virtual placement is not on the screen, so a cleared screen keeps
    /// it, and the cells come back with the text.
    fn reset(&mut self, _out: &mut Vec<u8>) {}

    fn leave(&mut self, out: &mut Vec<u8>) {
        for sent in std::mem::take(&mut self.cards).into_values() {
            let Some(sent) = sent else { continue };
            for image in sent.entrance.iter().flat_map(Entrance::images) {
                out.extend(kitty::delete(*image));
            }
            out.extend(
                sent.newer
                    .iter()
                    .flat_map(|(image, _)| kitty::delete(*image)),
            );
            out.extend(kitty::delete(sent.image));
        }
    }
}
