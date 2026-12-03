//! Cards as pictures cut to what shows of them and placed at their cells:
//! Warp, `WezTerm`, VS Code and Rex.
//!
//! The rules Warp needs, as the painter keeps them:
//! - a band that moves, clips or steps goes up as a new picture under a new
//!   image id, since Warp ignores crop rectangles and keeps old copies;
//! - it goes up above the one it replaces, and that one is deleted a tick
//!   later, never in the draw that places its replacement, since Warp shows
//!   no card until it has decoded the new one, 33 to 100 ms in a recording
//!   (a frame can follow 8 ms on);
//! - each session numbers its pictures from a place of its own, since Warp
//!   keeps an earlier session's pictures by id in the same tab.
//!
//! The entrance is main's (ADR-030): its frames go to the terminal ahead,
//! each a picture of its own sent without a place, and each frame the clock
//! picks is placed over the whole card once; a frame placed once is never
//! placed again, so a card moved or clipped mid-entrance gets its frame's
//! rows cut fresh, and the settled card ends it.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{Ids, SETTLED, cup, frame_of, moving, order, picture};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};
use crate::{image, kitty};

/// First image id a session may take, above every card's (24 bits).
const FIRST_IMAGE: u32 = 0x0100_0000;
/// Last one before they wrap.
const LAST_IMAGE: u32 = 0xffff_fffe;
/// How long a replaced picture stays under its replacement.
const TICK: Duration = Duration::from_millis(50);

/// The first image id of session `session`: Warp keeps a picture by its id
/// across the sessions of one tab, and an id sent again repaints every
/// placement of it, so each session starts somewhere of its own.
fn session_first(session: u64) -> u32 {
    // splitmix64's finaliser: neighbouring tokens land far apart.
    let mut z = session.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    let even = u64::from((LAST_IMAGE - FIRST_IMAGE) / 2 + 1);
    FIRST_IMAGE + 2 * u32::try_from(z % even).unwrap_or(0)
}

/// A band on screen.
struct Placed {
    band: Band,
    /// Its picture; `None` when none could be made, so it is not asked for
    /// again in every frame.
    image: Option<u32>,
    /// The card was drawn anew since.
    stale: bool,
}

/// What a band's picture is cut from: step, first row, rows.
type Cut = (u8, u16, u16);

/// A card's entrance sent ahead: engine frame n+1 as `images[n]`, and
/// whether it has been placed.
struct Reel {
    images: Vec<u32>,
    used: Vec<bool>,
}

/// The cut-picture sink.
pub struct Precut {
    ids: Ids,
    /// The stacking order of the next picture, above every one before it.
    z: i32,
    placed: Vec<Placed>,
    /// Pictures replaced, and when each goes. `None`: a tick after the next
    /// draw, which puts up what replaces it.
    doomed: Vec<(u32, Option<Duration>)>,
    /// The loop's clock.
    now: Duration,
    /// The last picture of each card on screen, sent again while it moves.
    cuts: BTreeMap<CardId, (Cut, Vec<u8>)>,
    /// One card's entrance frames sent ahead, engine frames 1 to this one;
    /// a card with a count of its own, a dashboard, sends its own.
    steps: u8,
    /// Each card's entrance in the terminal.
    reels: BTreeMap<CardId, Reel>,
    /// Engine frames drawn to each of main's (ADR-104).
    split: u8,
    /// What the last prepare left to send after it: entrance frames
    /// between main's.
    later: Vec<u8>,
}

impl Precut {
    /// A sink for a session of number 0, of entrances of `steps` frames sent
    /// ahead (0 for none).
    #[must_use]
    pub fn new(steps: u8) -> Self {
        Self::of_session(steps, 0)
    }

    /// [`Precut::new`] for session `session`.
    #[must_use]
    pub fn of_session(steps: u8, session: u64) -> Self {
        Self {
            ids: Ids::new(session_first(session), FIRST_IMAGE, LAST_IMAGE),
            z: 1,
            placed: Vec::new(),
            doomed: Vec::new(),
            now: Duration::ZERO,
            cuts: BTreeMap::new(),
            steps,
            reels: BTreeMap::new(),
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

    /// Sends card `card`'s entrance ahead, whole or not at all: half an
    /// entrance would stop on a frame that is not there.
    fn send_entrance(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        let frames = moving(art, card, self.steps);
        let Some((_, rows)) = art.size(card).filter(|_| frames > 0) else {
            return;
        };
        let pngs: Option<Vec<Vec<u8>>> = (1..=frames)
            .map(|frame| picture(art, card, frame, 0, rows))
            .collect();
        let Some(pngs) = pngs else {
            return;
        };
        let (first, then) = order(frames, self.split);
        let mut images = vec![0; pngs.len()];
        let mut later = Vec::new();
        for (n, frame) in first.iter().chain(&then).enumerate() {
            let at = usize::from(frame - 1);
            let image = self.ids.take();
            let to = if n < first.len() {
                &mut *out
            } else {
                &mut later
            };
            to.extend(kitty::transmit_png(image, &pngs[at]));
            images[at] = image;
        }
        self.later = later;
        let used = vec![false; images.len()];
        self.reels.insert(card, Reel { images, used });
    }

    /// Deletes card `card`'s entrance frames not placed: those placed go
    /// with their placements.
    fn drop_entrance(&mut self, card: CardId, out: &mut Vec<u8>) {
        if let Some(reel) = self.reels.remove(&card) {
            for (image, used) in reel.images.iter().zip(&reel.used) {
                if !used {
                    out.extend(kitty::delete(*image));
                }
            }
        }
    }

    /// The entrance frame sent ahead that `band` shows, once: only over the
    /// whole card, and never placed before.
    fn ahead(&mut self, band: &Band) -> Option<u32> {
        let frame = frame_of(band)?;
        let whole = band.first == 0 && band.rows == band.card_rows && band.cols == band.card_cols;
        let reel = self.reels.get_mut(&band.card).filter(|_| whole)?;
        let at = usize::from(frame.checked_sub(1)?);
        if *reel.used.get(at)? {
            return None;
        }
        reel.used[at] = true;
        reel.images.get(at).copied()
    }

    /// `band`'s picture as PNG: its entrance step's, else the settled
    /// card's.
    fn png(&mut self, band: &Band, art: &mut dyn Art) -> Option<Vec<u8>> {
        let step = frame_of(band).unwrap_or(SETTLED);
        let cut = (step, band.first, band.rows);
        if let Some((at, png)) = self.cuts.get(&band.card)
            && *at == cut
        {
            return Some(png.clone());
        }
        let png = picture(art, band.card, step, band.first, band.rows)
            .or_else(|| picture(art, band.card, SETTLED, band.first, band.rows))?;
        self.cuts.insert(band.card, (cut, png.clone()));
        Some(png)
    }

    /// Sends `band`'s picture at its cell, and its image id.
    fn place(&mut self, band: &Band, art: &mut dyn Art, out: &mut Vec<u8>) -> Option<u32> {
        if band.rows == 0 || band.cols == 0 {
            return None;
        }
        if let Some(image) = self.ahead(band) {
            let z = self.z;
            self.z = z.saturating_add(1);
            cup(out, band.row, band.col);
            out.extend(kitty::place(image, 1, band.cols, band.rows, z, None));
            return Some(image);
        }
        let png = self.png(band, art)?;
        // Scaled where the band is another width than the picture's: the
        // terminal stretches it to the cells it is placed over.
        let cut = (band.cols < band.card_cols)
            .then(|| image::png_size(&png))
            .flatten()
            .map(|(w, h)| {
                let cols = u64::from(band.card_cols.max(1));
                let w = (u64::from(w) * u64::from(band.cols)).div_ceil(cols);
                kitty::Crop {
                    x: 0,
                    y: 0,
                    w: u32::try_from(w).unwrap_or(u32::MAX).max(1),
                    h,
                }
            });
        let image = self.ids.take();
        let z = self.z;
        self.z = z.saturating_add(1);
        cup(out, band.row, band.col);
        out.extend(kitty::show_png_over(
            image, &png, band.cols, band.rows, cut, z,
        ));
        Some(image)
    }
}

impl BandSink for Precut {
    fn name(&self) -> &'static str {
        "precut"
    }

    /// Main's frames, sent ahead: placing one sent earlier costs Warp no
    /// decode in the frame that shows it.
    fn steps(&self) -> u8 {
        self.steps
    }

    fn light_steps(&self) -> bool {
        true
    }

    /// The entrance goes ahead, before the card is first shown. A card drawn
    /// anew goes up again in the next draw, and an entrance of the old
    /// picture no longer plays.
    fn later(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.later)
    }

    fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        self.later.clear();
        self.cuts.remove(&card);
        let shown = self.placed.iter().any(|p| p.band.card == card);
        for placed in self.placed.iter_mut().filter(|p| p.band.card == card) {
            placed.stale = true;
        }
        self.drop_entrance(card, out);
        if !shown {
            self.send_entrance(card, art, out);
        }
    }

    fn at(&mut self, now: Duration) {
        self.now = now;
    }

    fn cells(&self, _band: &Band, _row: u16) -> Option<(Colour, String)> {
        None
    }

    fn draw(&mut self, _prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        let (now, due) = (self.now, self.now.saturating_add(TICK));
        // What is on screen comes from this sink's own record: `prev` is
        // another sink's frame after a hand-over or a reset.
        let mut gone = std::mem::take(&mut self.placed);
        let mut fresh = Vec::new();
        for band in next {
            let same = gone.iter().position(|p| p.band == *band && !p.stale);
            match same {
                Some(at) => {
                    let kept = gone.remove(at);
                    self.placed.push(kept);
                }
                None => fresh.push(*band),
            }
        }
        let mut over = Vec::new();
        self.doomed.retain_mut(|(image, at)| {
            let past = at.get_or_insert(due);
            if *past <= now {
                over.push(*image);
            }
            *past > now
        });
        for band in fresh {
            let image = self.place(&band, art, out);
            // The copy this one takes the place of, nearest first, waits a
            // tick under it.
            let old = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| p.band.card == band.card && p.image.is_some())
                .min_by_key(|(_, p)| p.band.row.abs_diff(band.row))
                .map(|(at, _)| at);
            if let (Some(at), Some(_)) = (old, image) {
                let old = gone.remove(at);
                self.doomed
                    .extend(old.image.map(|image| (image, Some(due))));
            }
            self.placed.push(Placed {
                band,
                image,
                stale: false,
            });
        }
        // A copy with nothing in its place has nothing to wait for.
        for image in over.into_iter().chain(gone.iter().filter_map(|p| p.image)) {
            out.extend(kitty::delete(image));
        }
        let cards: Vec<CardId> = next.iter().map(|b| b.card).collect();
        self.cuts.retain(|card, _| cards.contains(card));
        // A card shown settled has played its entrance.
        let settled: Vec<CardId> = self
            .reels
            .keys()
            .filter(|card| {
                next.iter()
                    .any(|b| b.card == **card && frame_of(b).is_none())
            })
            .copied()
            .collect();
        for card in settled {
            self.drop_entrance(card, out);
        }
    }

    /// A replaced picture waits for its delete, or a card drawn anew to go
    /// up.
    fn pending(&self) -> bool {
        !self.doomed.is_empty() || self.placed.iter().any(|p| p.stale)
    }

    /// Every band goes up again in the next draw, over the copies that may
    /// still be there, which go a tick after it.
    fn reset(&mut self, _out: &mut Vec<u8>) {
        let shown = self.placed.drain(..).filter_map(|p| p.image);
        self.doomed.extend(shown.map(|image| (image, None)));
    }

    fn leave(&mut self, out: &mut Vec<u8>) {
        let shown = self.placed.drain(..).filter_map(|p| p.image);
        for image in shown.chain(self.doomed.drain(..).map(|(image, _)| image)) {
            out.extend(kitty::delete(image));
        }
        self.cuts.clear();
        let cards: Vec<CardId> = self.reels.keys().copied().collect();
        for card in cards {
            self.drop_entrance(card, out);
        }
    }
}
