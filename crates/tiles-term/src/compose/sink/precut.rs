//! Cards as pictures cut to what shows of them and placed at their cells:
//! Warp, `WezTerm`, VS Code and Rex.
//!
//! The rules Warp needs, as the painter keeps them:
//! - a band that moves, clips or steps goes up as a new picture under a new
//!   image id, since Warp ignores crop rectangles and keeps old copies;
//! - at its own place it goes up above the one it replaces, and that one is
//!   deleted once a copy of its card at that row and column has been in the
//!   terminal a tick, counted from when the loop says the terminal took it
//!   in, never in the draw that places its replacement, since Warp shows no
//!   card until it has decoded the new one, 33 to 100 ms in a recording (a
//!   frame can follow 8 ms on) (ADR-122);
//! - a replaced copy where nothing of its card stays goes in the draw's own
//!   update, after what replaces it was placed, never before the frame: the
//!   card would show nowhere while the terminal reads it;
//! - a card is never at two places at once: a copy whose card moved stays
//!   where it was until its replacement has been in the terminal a tick,
//!   sent ahead, and goes in the update that places it;
//! - nor in two pieces: a copy replaced where it stands by a shorter one
//!   goes as a moved one does, and a card drawn in more than one band
//!   changes them all in one update, its copies as they were until a
//!   picture of each band has been in the terminal a tick (ADR-123);
//! - a picture sent ahead is timed from when the loop says the terminal
//!   took it in, so a slow terminal still gets it placed, never replaced by
//!   a picture sent at that moment;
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
pub(super) const FIRST_IMAGE: u32 = 0x0100_0000;
/// Last one before they wrap: 2^31 - 2, since Konsole draws no picture
/// whose id is above 2^31 - 1 (ADR-044).
pub(super) const LAST_IMAGE: u32 = 0x7fff_fffe;
/// How long a replaced picture stays under its replacement, and how long a
/// picture sent ahead is in the terminal before it is placed.
const TICK: Duration = Duration::from_millis(50);
/// The longest a copy stays where its card no longer is: a card whose cut
/// changes at every frame, as it moves past the screen's edge, goes up then
/// with a picture not sent ahead.
const LATE: Duration = Duration::from_millis(150);

/// The first image id of session `session`: Warp keeps a picture by its id
/// across the sessions of one tab, and an id sent again repaints every
/// placement of it, so each session starts somewhere of its own.
fn session_first(session: u64) -> u32 {
    super::session_start(session, FIRST_IMAGE, LAST_IMAGE)
}

/// A band on screen.
struct Placed {
    band: Band,
    /// Its picture; `None` when none could be made, so it is not asked for
    /// again in every frame.
    image: Option<u32>,
    /// The card was drawn anew since.
    stale: bool,
    /// Since when it stands where its card no longer is, waiting for its
    /// replacement to be in the terminal.
    waits: Option<Duration>,
    /// When the terminal had its picture: the clock of the draw that placed
    /// it, until the loop says when the terminal took that draw in.
    up: Duration,
    /// The loop said so.
    landed: bool,
}

impl Placed {
    /// `band`, its picture `image` placed by the draw at `now`.
    fn new(band: Band, image: Option<u32>, now: Duration) -> Self {
        Self {
            band,
            image,
            stale: false,
            waits: None,
            up: now,
            landed: false,
        }
    }

    /// Whether it shows card `card` at screen spot `spot`.
    fn shows(&self, card: CardId, spot: (u16, u16)) -> bool {
        self.image.is_some() && self.band.card == card && (self.band.row, self.band.col) == spot
    }

    /// Whether it stands at `band`'s spot.
    fn at(&self, band: &Band) -> bool {
        (self.band.row, self.band.col) == (band.row, band.col)
    }

    /// Whether it hides replaced picture `d` whole: its card at its spot,
    /// over at least its rows and columns. A shorter copy over a taller one
    /// leaves the taller one's lower rows in sight, the card twice.
    fn covers(&self, d: &Doomed) -> bool {
        self.shows(d.card, d.spot) && self.band.rows >= d.size.0 && self.band.cols >= d.size.1
    }

    /// When it will have been in the terminal a tick; `None` while the loop
    /// has not said the terminal took it in.
    fn shown(&self) -> Option<Duration> {
        self.landed.then(|| self.up.saturating_add(TICK))
    }
}

/// A replaced picture: it goes once a copy of its card at its spot has been
/// in the terminal a tick.
struct Doomed {
    image: u32,
    card: CardId,
    /// Its screen row and column.
    spot: (u16, u16),
    /// The rows and columns it is placed over.
    size: (u16, u16),
    /// When the terminal had it.
    up: Duration,
}

impl Doomed {
    /// `was`'s picture, replaced.
    fn of(was: &Placed) -> Option<Self> {
        Some(Self {
            image: was.image?,
            card: was.band.card,
            spot: (was.band.row, was.band.col),
            size: (was.band.rows, was.band.cols),
            up: was.up,
        })
    }
}

/// A band's picture sent ahead and not placed: where its card moves next,
/// it is placed in the update that deletes the copy it replaces.
struct Spare {
    /// The band it was cut for, where its card last stood with that cut.
    band: Band,
    cut: Cut,
    /// The columns it is placed over.
    cols: u16,
    image: u32,
    crop: Option<kitty::Crop>,
    /// The clock of the draw that sent it.
    made: Duration,
    /// When the terminal had it: when the loop says the terminal took in
    /// the frame that sent it, else the first draw after, since the loop
    /// writes each frame whole. A slow terminal takes a frame in long after
    /// it was made, and a frame long after that.
    sent: Option<Duration>,
}

/// What a band's picture is cut from: step, first row, rows.
type Cut = (u8, u16, u16);

/// A card's entrance sent ahead: engine frame n+1 as `images[n]`, and
/// whether it has been placed.
struct Reel {
    images: Vec<u32>,
    used: Vec<bool>,
    /// The settled card, sent ahead with them, and whether it was placed:
    /// the frame that ends the entrance places it, and sends nothing.
    settled: Option<(u32, bool)>,
}

/// The cut-picture sink.
pub struct Precut {
    ids: Ids,
    /// The stacking order of the next picture, above every one before it.
    z: i32,
    placed: Vec<Placed>,
    /// Pictures replaced, each under a copy of its card at its spot.
    doomed: Vec<Doomed>,
    /// The loop's clock.
    now: Duration,
    /// The last picture of each card on screen, sent again while it moves.
    cuts: BTreeMap<CardId, (Cut, Vec<u8>)>,
    /// One card's entrance frames sent ahead, engine frames 1 to this one;
    /// a card with a count of its own, a dashboard, sends its own.
    steps: u8,
    /// Each card's entrance in the terminal.
    reels: BTreeMap<CardId, Reel>,
    /// Each moving card's next picture, sent ahead.
    spares: BTreeMap<CardId, Spare>,
    /// Each moving card drawn in more than one band: the next picture of
    /// each of its bands, sent ahead, so that they all change in one update.
    sets: BTreeMap<CardId, Vec<Spare>>,
    /// The replaced pictures before the last draw, and when the copy over
    /// each, as the terminal stood, will have been in it a tick: a frame kept
    /// until then deletes them first ([`BandSink::freed`]).
    trapped: Vec<(u32, Duration)>,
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
            spares: BTreeMap::new(),
            sets: BTreeMap::new(),
            trapped: Vec::new(),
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
        let settled = picture(art, card, SETTLED, 0, rows).map(|png| {
            let image = self.ids.take();
            out.extend(kitty::transmit_png(image, &png));
            (image, false)
        });
        let used = vec![false; images.len()];
        self.reels.insert(
            card,
            Reel {
                images,
                used,
                settled,
            },
        );
    }

    /// Deletes card `card`'s entrance frames not placed: those placed go
    /// with their placements.
    fn drop_entrance(&mut self, card: CardId, out: &mut Vec<u8>) {
        if let Some(reel) = self.reels.remove(&card) {
            let settled = reel.settled.iter().map(|(image, used)| (image, used));
            for (image, used) in reel.images.iter().zip(&reel.used).chain(settled) {
                if !used {
                    out.extend(kitty::delete(*image));
                }
            }
        }
    }

    /// The entrance frame sent ahead that `band` shows, or the settled card
    /// sent with them, once: only over the whole card, and never placed
    /// before.
    fn sent_ahead(&mut self, band: &Band) -> Option<u32> {
        let whole = band.first == 0 && band.rows == band.card_rows && band.cols == band.card_cols;
        let reel = self.reels.get_mut(&band.card).filter(|_| whole)?;
        let Some(frame) = frame_of(band) else {
            let (image, used) = reel.settled.as_mut().filter(|(_, used)| !*used)?;
            *used = true;
            return Some(*image);
        };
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
        if let Some(image) = self.sent_ahead(band) {
            let z = self.z;
            self.z = z.saturating_add(1);
            cup(out, band.row, band.col);
            out.extend(kitty::place(image, 1, band.cols, band.rows, z, None));
            return Some(image);
        }
        let png = self.png(band, art)?;
        let cut = crop(band, &png);
        let image = self.ids.take();
        let z = self.z;
        self.z = z.saturating_add(1);
        cup(out, band.row, band.col);
        out.extend(kitty::show_png_over(
            image, &png, band.cols, band.rows, cut, z,
        ));
        Some(image)
    }

    /// What stands for `band`'s card where it moved, in place of `was`, its
    /// copy elsewhere: the band's cut sent ahead, placed once it has been in
    /// the terminal a tick, with `was` replaced; until then `was`, where it
    /// stands, or over the rows or columns `band` leaves. A cut the card no
    /// longer shows once its picture is there goes up as that picture, where
    /// the card stood with that cut. An entrance frame, a copy that waited
    /// past [`LATE`], or a card in more than one band (`alone` false), whose
    /// bands change in one update, goes up with a picture sent now unless
    /// its spare fits.
    fn moved(
        &mut self,
        band: Band,
        mut was: Placed,
        alone: bool,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) -> Placed {
        let cut = (frame_of(&band).unwrap_or(SETTLED), band.first, band.rows);
        let now = self.now;
        let fits = |s: &Spare| s.cut == cut && s.cols == band.cols;
        let ready = |s: &Spare| s.sent.is_some_and(|t| t.saturating_add(TICK) <= now);
        let late = was.waits.is_some_and(|w| w.saturating_add(LATE) <= now);
        let entrance = frame_of(&band).is_some();
        let in_fit = |s: &Spare| fits(s) && s.sent.is_some();
        let spare = self.spares.get(&band.card);
        let image = if band.rows == 0 || band.cols == 0 {
            None
        } else if let Some(spare) = spare.filter(|s| fits(s) && ready(s)) {
            let (image, crop) = (spare.image, spare.crop);
            self.spares.remove(&band.card);
            let z = self.z;
            self.z = z.saturating_add(1);
            cup(out, band.row, band.col);
            out.extend(kitty::place(image, 1, band.cols, band.rows, z, crop));
            Some(image)
        } else if let Some(spare) =
            spare.filter(|s| alone && !entrance && was.waits.is_some() && ready(s))
        {
            // The card's cut changed while its picture was on its way, as
            // it moves past the screen's edge: the picture goes up as it
            // is, where the card stood with that cut, a frame behind and
            // never a picture sent now, which Warp shows only once it has
            // decoded it (ADR-044). The next frame sends the cut it has now.
            let (image, crop, at) = (spare.image, spare.crop, spare.band);
            self.spares.remove(&band.card);
            let z = self.z;
            self.z = z.saturating_add(1);
            cup(out, at.row, at.col);
            out.extend(kitty::place(image, 1, at.cols, at.rows, z, crop));
            self.doomed.extend(Doomed::of(&was));
            return Placed::new(at, Some(image), now);
        } else if alone && !entrance && spare.is_some_and(|s| !ready(s) && (!late || in_fit(s))) {
            // On its way: one picture at a time. One that fits and is in the
            // terminal gets its tick, however late: a slow terminal takes a
            // picture in long after it was sent.
            was.waits.get_or_insert(now);
            return was;
        } else if alone && !entrance && !late && spare.is_none() {
            // The first frame of a move, or of one that waited with its
            // card's other bands.
            self.spare(&band, art, out);
            was.waits = Some(now);
            return was;
        } else {
            self.unspare(band.card, out);
            self.place(&band, art, out)
        };
        // It goes in this update where nothing of its card covers it at
        // its spot, else under the copy there once that one is a tick in.
        self.doomed.extend(Doomed::of(&was));
        Placed::new(band, image, now)
    }

    /// Places each of a card's changed `bands` over the copy of it in `gone`
    /// that stands at its spot and that it covers, or moves it there
    /// ([`Precut::moved`]); `alone` when the card is drawn in one band.
    fn each(
        &mut self,
        bands: &[Band],
        alone: bool,
        gone: &mut Vec<Placed>,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) {
        let now = self.now;
        for band in bands.iter().copied() {
            let old = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| p.band.card == band.card && p.image.is_some())
                .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                .map(|(at, _)| at);
            // The copy it replaces stands elsewhere, or over rows or columns
            // this one leaves: the card is never in two places, nor in two
            // pieces, so that copy goes in the update that places this one,
            // and stays as it was until then.
            if let Some(at) = old.filter(|at| {
                let was = &gone[*at].band;
                (was.row, was.col) != (band.row, band.col)
                    || band.rows < was.rows
                    || band.cols < was.cols
            }) {
                let was = gone.remove(at);
                let stands = self.moved(band, was, alone, art, out);
                self.placed.push(stands);
                continue;
            }
            let image = self.place(&band, art, out);
            // The copy this one takes the place of, nearest first, waits
            // under it until it has been in the terminal a tick.
            let old = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| p.band.card == band.card && p.image.is_some())
                .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                .map(|(at, _)| at);
            if let (Some(at), Some(_)) = (old, image) {
                let old = gone.remove(at);
                self.doomed.extend(Doomed::of(&old));
            }
            self.placed.push(Placed::new(band, image, now));
        }
    }

    /// Sends `band`'s picture ahead, unless it is there: the card's next
    /// place shows it.
    fn spare(&mut self, band: &Band, art: &mut dyn Art, out: &mut Vec<u8>) {
        let cut = (frame_of(band).unwrap_or(SETTLED), band.first, band.rows);
        if let Some(spare) = self
            .spares
            .get_mut(&band.card)
            .filter(|s| s.cut == cut && s.cols == band.cols)
        {
            spare.band = *band;
            return;
        }
        let Some(png) = self.png(band, art) else {
            return;
        };
        let image = self.ids.take();
        out.extend(kitty::transmit_png(image, &png));
        let spare = Spare {
            band: *band,
            cut,
            cols: band.cols,
            image,
            crop: crop(band, &png),
            made: self.now,
            sent: None,
        };
        if let Some(old) = self.spares.insert(band.card, spare) {
            out.extend(kitty::delete(old.image));
        }
    }

    /// When the copy over replaced picture `d` will have been in the
    /// terminal a tick; `None` while none has landed.
    fn covered(&self, d: &Doomed) -> Option<Duration> {
        let over = self.placed.iter().filter(|p| p.covers(d));
        over.filter_map(Placed::shown).min()
    }

    /// Deletes card `card`'s pictures sent ahead.
    fn unspare(&mut self, card: CardId, out: &mut Vec<u8>) {
        if let Some(spare) = self.spares.remove(&card) {
            out.extend(kitty::delete(spare.image));
        }
        self.unset(card, out);
    }

    /// Deletes the pictures sent ahead for card `card`'s bands.
    fn unset(&mut self, card: CardId, out: &mut Vec<u8>) {
        for spare in self.sets.remove(&card).unwrap_or_default() {
            out.extend(kitty::delete(spare.image));
        }
    }

    /// The cards with a picture sent ahead.
    fn spared(&self) -> Vec<CardId> {
        let mut cards: Vec<CardId> = self
            .spares
            .keys()
            .chain(self.sets.keys())
            .copied()
            .collect();
        cards.sort_unstable();
        cards.dedup();
        cards
    }

    /// Card `card`, drawn in more than one band, whose `bands` change and
    /// one of which moves or leaves rows or columns of its copy: its copies
    /// in `gone` stay as they are, the card as the last frame showed it,
    /// while a picture of each band goes ahead; once each has been in the
    /// terminal a tick, they are all placed in one update and those copies
    /// go in it. A band at a time would leave a copy beside the card's new
    /// bands, some of its rows twice. Past [`LATE`], unless every band's
    /// picture is in the terminal and waits only for its tick, a band whose
    /// picture is not in goes up with one sent now.
    fn switch(
        &mut self,
        card: CardId,
        bands: &[Band],
        gone: &mut Vec<Placed>,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) {
        let now = self.now;
        if let Some(spare) = self.spares.remove(&card) {
            out.extend(kitty::delete(spare.image));
        }
        let cut = |b: &Band| (frame_of(b).unwrap_or(SETTLED), b.first, b.rows);
        let fits = |s: &Spare, b: &Band| s.cut == cut(b) && s.cols == b.cols;
        let ready = |s: &Spare| s.sent.is_some_and(|t| t.saturating_add(TICK) <= now);
        let mine = |p: &Placed| p.band.card == card;
        let waits = gone
            .iter()
            .filter(|p| mine(p))
            .filter_map(|p| p.waits)
            .min();
        let late = waits.is_some_and(|w| w.saturating_add(LATE) <= now);
        let mut set = self.sets.remove(&card).unwrap_or_default();
        let all = bands
            .iter()
            .all(|b| set.iter().any(|s| fits(s, b) && ready(s)));
        let in_term = bands
            .iter()
            .all(|b| set.iter().any(|s| fits(s, b) && s.sent.is_some()));
        if all || late && !in_term {
            for band in bands {
                let image = if let Some(at) = set.iter().position(|s| fits(s, band) && ready(s)) {
                    let spare = set.remove(at);
                    let z = self.z;
                    self.z = z.saturating_add(1);
                    cup(out, band.row, band.col);
                    out.extend(kitty::place(
                        spare.image,
                        1,
                        band.cols,
                        band.rows,
                        z,
                        spare.crop,
                    ));
                    Some(spare.image)
                } else {
                    self.place(band, art, out)
                };
                self.placed.push(Placed::new(*band, image, now));
            }
            for spare in set {
                out.extend(kitty::delete(spare.image));
            }
            // Its copies go in this update where no new one covers them.
            let (was, rest): (Vec<Placed>, Vec<Placed>) = gone.drain(..).partition(|p| mine(p));
            *gone = rest;
            self.doomed.extend(was.iter().filter_map(Doomed::of));
            return;
        }
        let mut keep = Vec::new();
        for band in bands {
            if let Some(at) = set.iter().position(|s| fits(s, band)) {
                let mut spare = set.remove(at);
                spare.band = *band;
                keep.push(spare);
                continue;
            }
            let Some(png) = self.png(band, art) else {
                continue;
            };
            let image = self.ids.take();
            out.extend(kitty::transmit_png(image, &png));
            keep.push(Spare {
                band: *band,
                cut: cut(band),
                cols: band.cols,
                image,
                crop: crop(band, &png),
                made: now,
                sent: None,
            });
        }
        for spare in set {
            out.extend(kitty::delete(spare.image));
        }
        self.sets.insert(card, keep);
        let (mut was, rest): (Vec<Placed>, Vec<Placed>) = gone.drain(..).partition(|p| mine(p));
        *gone = rest;
        for p in &mut was {
            p.waits.get_or_insert(now);
        }
        self.placed.extend(was);
    }
}

/// Whether a card's changed `bands` take its copies in `gone` (each band
/// the one at its spot, else the nearest) so that one moves or leaves rows
/// or columns of the copy it takes: then its bands change in one update
/// ([`Precut::switch`]). Never an entrance frame: its frames go ahead
/// already.
fn switches(bands: &[Band], gone: &[Placed]) -> bool {
    if bands.iter().any(|b| frame_of(b).is_some()) {
        return false;
    }
    let card = bands.first().map(|b| b.card);
    let mut left: Vec<&Placed> = gone
        .iter()
        .filter(|p| Some(p.band.card) == card && p.image.is_some())
        .collect();
    bands.iter().any(|band| {
        let at = left
            .iter()
            .enumerate()
            .min_by_key(|(_, p)| (!p.at(band), p.band.row.abs_diff(band.row)))
            .map(|(at, _)| at);
        at.is_some_and(|at| {
            let was = left.remove(at).band;
            (was.row, was.col) != (band.row, band.col)
                || band.rows < was.rows
                || band.cols < was.cols
        })
    })
}

/// Where `band` is another width than its card, the part of `png` it shows:
/// the terminal stretches it to the cells it is placed over.
fn crop(band: &Band, png: &[u8]) -> Option<kitty::Crop> {
    (band.cols < band.card_cols)
        .then(|| image::png_size(png))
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
        })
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
        self.unspare(card, out);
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

    /// A replaced picture goes once a copy of its card at its spot has been
    /// in the terminal a tick: Warp shows no card until it has decoded a
    /// picture, 33 to 100 ms (ADR-044), and a slow terminal takes a frame in
    /// well after it was made. Until then the newest replaced copy there
    /// that was in a tick stays, and those under it go. They go before the
    /// frame, so a slow terminal reads them first.
    fn expired(&mut self, out: &mut Vec<u8>) {
        let now = self.now;
        let shown = |up: Duration| up.saturating_add(TICK) <= now;
        let mut keep = Vec::new();
        for d in &self.doomed {
            let over = |p: &Placed| p.covers(d) && p.shown().is_some_and(|t| t <= now);
            if self.placed.iter().any(over) {
                continue;
            }
            let there = self
                .doomed
                .iter()
                .filter(|e| e.card == d.card && e.spot == d.spot);
            let newest = there.filter(|e| shown(e.up)).max_by_key(|e| e.up);
            keep.push(newest.map_or(d.image, |e| e.image));
        }
        self.doomed.retain(|d| {
            let stays = keep.contains(&d.image);
            if !stays {
                out.extend(kitty::delete(d.image));
            }
            stays
        });
    }

    /// The copies placed and the pictures sent ahead since the last frame
    /// were in the terminal by `at`.
    fn landed(&mut self, at: Duration) {
        for p in self.placed.iter_mut().filter(|p| !p.landed) {
            p.up = p.up.max(at);
            p.landed = true;
        }
        for spare in self
            .spares
            .values_mut()
            .chain(self.sets.values_mut().flatten())
        {
            spare.sent.get_or_insert(at.max(spare.made));
        }
    }

    fn cells(&self, _band: &Band, _row: u16) -> Option<(Colour, String)> {
        None
    }

    fn draw(&mut self, _prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        let now = self.now;
        self.trapped = self
            .doomed
            .iter()
            .filter_map(|d| Some((d.image, self.covered(d)?)))
            .collect();
        // What is on screen comes from this sink's own record: `prev` is
        // another sink's frame after a hand-over or a reset.
        for spare in self
            .spares
            .values_mut()
            .chain(self.sets.values_mut().flatten())
        {
            spare.sent.get_or_insert(now);
        }
        let mut gone = std::mem::take(&mut self.placed);
        let mut fresh = Vec::new();
        for band in next {
            let same = gone.iter().position(|p| p.band == *band && !p.stale);
            match same {
                Some(at) => {
                    let mut kept = gone.remove(at);
                    // Its card came back to it.
                    kept.waits = None;
                    self.placed.push(kept);
                }
                None => fresh.push(*band),
            }
        }
        let mut cards: Vec<CardId> = Vec::new();
        for band in &fresh {
            if !cards.contains(&band.card) {
                cards.push(band.card);
            }
        }
        for card in cards {
            let bands: Vec<Band> = fresh.iter().filter(|b| b.card == card).copied().collect();
            let alone = next.iter().filter(|b| b.card == card).count() == 1;
            if !alone && switches(&bands, &gone) {
                self.switch(card, &bands, &mut gone, art, out);
                continue;
            }
            self.unset(card, out);
            self.each(&bands, alone, &mut gone, art, out);
        }
        // A replaced copy waits only under a copy of its card that covers
        // it: elsewhere it would show the card twice, so it goes in this
        // draw's update, after what replaces it was placed. Never before the
        // frame: the card would show nowhere while the terminal reads it.
        let placed = &self.placed;
        self.doomed.retain(|d| {
            let stays = placed.iter().any(|p| p.covers(d));
            if !stays {
                out.extend(kitty::delete(d.image));
            }
            stays
        });
        // A copy with nothing in its place has nothing to wait for.
        for image in gone.iter().filter_map(|p| p.image) {
            out.extend(kitty::delete(image));
        }
        let cards: Vec<CardId> = next.iter().map(|b| b.card).collect();
        self.cuts.retain(|card, _| cards.contains(card));
        // A picture sent ahead is for a move under way: a card that left,
        // or whose copies no longer wait, has none.
        let moving: Vec<CardId> = self
            .placed
            .iter()
            .filter(|p| p.waits.is_some())
            .map(|p| p.band.card)
            .collect();
        let idle: Vec<CardId> = self
            .spared()
            .into_iter()
            .filter(|card| !moving.contains(card))
            .collect();
        for card in idle {
            self.unspare(card, out);
        }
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

    /// A replaced picture waits for its delete, a card drawn anew to go up,
    /// or a copy where its card no longer is for its replacement.
    fn pending(&self) -> bool {
        !self.doomed.is_empty() || self.placed.iter().any(|p| p.stale || p.waits.is_some())
    }

    /// A card drawn anew, or a copy waiting for its spare, at the tick; a
    /// replaced picture once the copy over it has been in the terminal a
    /// tick, which a slow terminal puts after the tick.
    fn wake(&self, tick: Duration) -> Option<Duration> {
        let drawn = self.placed.iter().any(|p| p.stale || p.waits.is_some());
        let doomed = self.doomed.iter().map(|d| {
            let over = self.placed.iter().filter(|p| p.covers(d));
            over.map(|p| p.shown().unwrap_or(tick))
                .min()
                .unwrap_or(tick)
        });
        drawn.then_some(tick).into_iter().chain(doomed).min()
    }

    fn going(&self) -> bool {
        !self.doomed.is_empty()
    }

    /// Once the copy over each picture replaced before the last draw, as
    /// the terminal stood, has been in it a tick.
    fn holds(&self) -> Option<Duration> {
        self.trapped.iter().map(|t| t.1).max()
    }

    /// Those pictures, as the terminal still stands before the kept frame.
    fn freed(&mut self, out: &mut Vec<u8>) {
        let now = self.now;
        let freed: Vec<u32> = self
            .trapped
            .drain(..)
            .filter(|t| t.1 <= now)
            .map(|t| t.0)
            .collect();
        self.doomed.retain(|d| !freed.contains(&d.image));
        for image in freed {
            out.extend(kitty::delete(image));
        }
    }

    /// Every band goes up again in the next draw, over the copies that may
    /// still be there, which go once it has been in the terminal a tick, or
    /// in that draw where no copy of their card covers them. A picture
    /// sent ahead was cut for the screen before, and goes now.
    fn reset(&mut self, out: &mut Vec<u8>) {
        let shown = std::mem::take(&mut self.placed);
        self.doomed.extend(shown.iter().filter_map(Doomed::of));
        for card in self.spared() {
            self.unspare(card, out);
        }
    }

    fn leave(&mut self, out: &mut Vec<u8>) {
        let shown = self.placed.drain(..).filter_map(|p| p.image);
        for image in shown.chain(self.doomed.drain(..).map(|d| d.image)) {
            out.extend(kitty::delete(image));
        }
        self.cuts.clear();
        for card in self.spared() {
            self.unspare(card, out);
        }
        let cards: Vec<CardId> = self.reels.keys().copied().collect();
        for card in cards {
            self.drop_entrance(card, out);
        }
    }
}
