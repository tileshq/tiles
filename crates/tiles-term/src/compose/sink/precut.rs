//! Cards as pictures cut to what shows of them and placed at their cells:
//! Warp, `WezTerm`, VS Code and Rex.
//!
//! The rules Warp needs:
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
//! VS Code's xterm.js keeps a picture a cell, and a cell of a deleted one
//! draws a hatched pattern until text is written there: the cells a
//! deleted copy leaves with no later picture over them are written again,
//! as the screen stands, in the update that deletes it, before its
//! pictures ([`Precut::per_cell`]). Every other terminal on the route drops
//! a deleted picture whole, and gets no such cell.
//!
//! The entrance is main's (ADR-030): its frames go to the terminal ahead,
//! each a picture of its own sent without a place, and each frame the clock
//! picks is placed over the whole card once; a frame placed once is never
//! placed again, so a card moved or clipped mid-entrance gets its frame's
//! rows cut fresh, and the settled card ends it.
//!
//! A band that is not the whole card, as a card standing in its block from
//! the block's second row (ADR-137), is a picture of its own, decoded, cut
//! and encoded again. With a thread that makes pictures (ADR-199), none is
//! made on the loop but where a card has waited one make of its own: the
//! card's second-row band is made from the moment the card exists, the
//! steps of an entrance under way ahead of their frames, and a band shown
//! in place whose picture is not made yet has its text written at once and
//! its picture placed by the frame after it was made, the copy at its spot
//! standing meanwhile.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{Ids, MAX_PICTURE, SETTLED, cup, frame_of, moving, order, picture};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour, Work};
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
/// Longest a band waits for its picture made away before its frame makes
/// it (ADR-199, as ADR-144's): the frame tick, main's 50 ms. A card waits
/// one make of its own, as measured, and no longer than this before any is
/// measured or where a make is slower: a card cut anew faster than a make
/// would otherwise show none for as long as the agent writes.
const OWED_MOST: Duration = Duration::from_millis(50);
/// Most bytes of pictures made away held at once: a card's entrance at its
/// second row is 9 pictures of 30 KB or so, a dashboard's more.
const MOST_BYTES: usize = 8 << 20;
/// Most cards not shown yet whose second-row band is made ahead: the
/// newest first.
const MOST_UNSHOWN: usize = 4;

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
    /// The band a frame drew here whose picture is not made yet: a later
    /// frame places it once made (ADR-199). Meanwhile this stands for its
    /// card: the copy that was at its spot, or none.
    want: Option<Band>,
    /// Its picture's stacking order: one placed later has a higher one.
    z: i32,
}

impl Placed {
    /// `band`, its picture `image` placed by the draw at `now` at stacking
    /// order `z`.
    fn new(band: Band, image: Option<u32>, now: Duration, z: i32) -> Self {
        Self {
            band,
            image,
            stale: false,
            waits: None,
            up: now,
            landed: false,
            want: None,
            z,
        }
    }

    /// `band`, drawn by the draw at `now` where no copy of its card stood,
    /// its picture not made yet.
    fn owed(band: Band, now: Duration) -> Self {
        Self {
            want: Some(band),
            ..Self::new(band, None, now, 0)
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
    /// Its stacking order.
    z: i32,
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
            z: was.z,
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

/// A picture made away from the loop (ADR-199), by its cut: none where
/// none could be made.
type MadeAway = (Cut, Option<Vec<u8>>);

/// `band`'s cut.
fn cut_of(band: &Band) -> Cut {
    (frame_of(band).unwrap_or(SETTLED), band.first, band.rows)
}

/// Whether `band` shows the whole card's rows: its picture is the card's
/// own, read and sent as it is, and nothing is made.
fn whole_rows(band: &Band) -> bool {
    band.first == 0 && band.rows >= band.card_rows
}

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
    /// A band whose picture is not made yet is owed, not made in its frame
    /// (ADR-199): a thread makes pictures away from the loop.
    owing: bool,
    /// Pictures made away, each card's by cut; `None` where none could be.
    made: BTreeMap<CardId, Vec<MadeAway>>,
    /// The pictures to make ahead, in order: a card not shown yet its
    /// second-row band's first, an entrance under way its coming steps'.
    ahead: Vec<(CardId, Cut)>,
    /// The pictures being made away, by key.
    asked: Vec<(u64, CardId, Cut)>,
    /// The last key given.
    key: u64,
    /// The cards made ahead that have not shown yet, oldest first.
    unshown: Vec<CardId>,
    /// Since when each card a band of which is owed has been, frame after
    /// frame.
    owed_since: BTreeMap<CardId, Duration>,
    /// How long each card's last make away took, and the last of any card.
    makes: BTreeMap<CardId, Duration>,
    last_make: Option<Duration>,
    /// The terminal keeps a picture a cell, and shows a deleted one's cells
    /// as a pattern until text is written there: xterm.js, VS Code's.
    per_cell: bool,
    /// The cells the last draw's deleted pictures left with nothing over
    /// them, a span a row: row, first column, end.
    bare: Vec<(u16, u16, u16)>,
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
            owing: false,
            made: BTreeMap::new(),
            ahead: Vec::new(),
            asked: Vec::new(),
            key: 0,
            unshown: Vec::new(),
            owed_since: BTreeMap::new(),
            makes: BTreeMap::new(),
            last_make: None,
            per_cell: false,
            bare: Vec::new(),
        }
    }

    /// The same sink for entrances drawn `split` frames to each of main's
    /// (ADR-104): main's go ahead first, the ones between them after.
    #[must_use]
    pub fn paced(mut self, split: u8) -> Self {
        self.split = split.max(1);
        self
    }

    /// The same sink for a terminal that keeps a picture a cell, `per_cell`
    /// (xterm.js): the cells a deleted picture leaves bare are written
    /// again in the update that deletes it ([`BandSink::bare`]).
    #[must_use]
    pub fn per_cell(mut self, per_cell: bool) -> Self {
        self.per_cell = per_cell;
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
        // Made away from the loop (ADR-199): the same bytes.
        if self.is_made(band.card, cut) {
            let png = self.take_made(band.card, cut)?;
            self.cuts.insert(band.card, (cut, png.clone()));
            return Some(png);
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
        // A copy that moves stands for its card as the spares say.
        was.want = None;
        let fits = |s: &Spare| s.cut == cut && s.cols == band.cols;
        let ready = |s: &Spare| s.sent.is_some_and(|t| t.saturating_add(TICK) <= now);
        let late = was.waits.is_some_and(|w| w.saturating_add(LATE) <= now);
        let entrance = frame_of(&band).is_some();
        let in_fit = |s: &Spare| fits(s) && s.sent.is_some();
        let spare = self.spares.get(&band.card);
        // The stacking order of the picture this places, if it places one.
        let z = self.z;
        let image = if band.rows == 0 || band.cols == 0 {
            None
        } else if let Some(spare) = spare.filter(|s| fits(s) && ready(s)) {
            let (image, crop) = (spare.image, spare.crop);
            self.spares.remove(&band.card);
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
            self.z = z.saturating_add(1);
            cup(out, at.row, at.col);
            out.extend(kitty::place(image, 1, at.cols, at.rows, z, crop));
            self.doomed.extend(Doomed::of(&was));
            return Placed::new(at, Some(image), now, z);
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
        Placed::new(band, image, now, z)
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
            // With no copy of its card left at its spot while a replaced
            // one still stands, as after a resize that cuts the card anew,
            // its frame makes it: owed, its new copy would stand without
            // a picture, and the replaced one would go with nothing over
            // it, the card blank for a make (ADR-199).
            let bare = old.is_none() && self.doomed.iter().any(|d| d.card == band.card);
            let same = old.is_none_or(|at| gone[at].band.first == band.first);
            if !bare && same && self.owes(&band) {
                // Its text goes now, its picture once made (ADR-199): the
                // copy at its spot, a step before or a shorter cut, stands
                // meanwhile, and none is made on the loop.
                let stands = match old {
                    Some(at) => {
                        let mut copy = gone.remove(at);
                        copy.want = Some(band);
                        copy
                    }
                    None => Placed::owed(band, now),
                };
                self.placed.push(stands);
                continue;
            }
            let z = self.z;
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
            self.placed.push(Placed::new(band, image, now, z));
        }
    }

    /// Deletes the replaced copies no copy of their card covers and the
    /// copies in `gone`, and notes the cells they leave bare.
    fn free(&mut self, gone: &[Placed], out: &mut Vec<u8>) {
        // A replaced copy waits only under a copy of its card that covers
        // it: elsewhere it would show the card twice, so it goes in this
        // draw's update, after what replaces it was placed. Never before the
        // frame: the card would show nowhere while the terminal reads it.
        let placed = &self.placed;
        let mut freed: Vec<Doomed> = Vec::new();
        let (stay, go): (Vec<Doomed>, Vec<Doomed>) = std::mem::take(&mut self.doomed)
            .into_iter()
            .partition(|d| placed.iter().any(|p| p.covers(d)));
        self.doomed = stay;
        freed.extend(go);
        // A copy with nothing in its place has nothing to wait for.
        freed.extend(gone.iter().filter_map(Doomed::of));
        for d in &freed {
            out.extend(kitty::delete(d.image));
        }
        self.bare = if self.per_cell {
            bare(&freed, &self.placed)
        } else {
            Vec::new()
        };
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
        // Its copies stand for it as the set says.
        for p in gone.iter_mut().filter(|p| mine(p)) {
            p.want = None;
        }
        let all = bands
            .iter()
            .all(|b| set.iter().any(|s| fits(s, b) && ready(s)));
        let in_term = bands
            .iter()
            .all(|b| set.iter().any(|s| fits(s, b) && s.sent.is_some()));
        if all || late && !in_term {
            for band in bands {
                let z = self.z;
                let image = if let Some(at) = set.iter().position(|s| fits(s, band) && ready(s)) {
                    let spare = set.remove(at);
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
                self.placed.push(Placed::new(*band, image, now, z));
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
    /// Whether `band`'s picture is owed: a thread makes pictures, the
    /// band is a cut of its card not made yet, and its card has not waited
    /// one make of its own for it (ADR-199).
    fn owes(&self, band: &Band) -> bool {
        if !self.owing || band.rows == 0 || band.cols == 0 || whole_rows(band) {
            return false;
        }
        !self.had(band.card, cut_of(band)) && self.overdue(band).is_none_or(|t| t > self.now)
    }

    /// Whether card `card`'s picture cut so is had: the last one placed,
    /// or one made away.
    fn had(&self, card: CardId, cut: Cut) -> bool {
        self.cuts.get(&card).is_some_and(|(at, _)| *at == cut) || self.is_made(card, cut)
    }

    /// Whether card `card`'s picture cut so was made away.
    fn is_made(&self, card: CardId, cut: Cut) -> bool {
        self.made
            .get(&card)
            .is_some_and(|m| m.iter().any(|(at, _)| *at == cut))
    }

    /// Whether card `card`'s picture cut so is being made away.
    fn asked(&self, card: CardId, cut: Cut) -> bool {
        self.asked.iter().any(|(_, c, at)| *c == card && *at == cut)
    }

    /// Card `card`'s picture cut so, made away, for its frame: none where
    /// none could be made, which stays known as made. Taken: the frame
    /// keeps it as the card's last picture.
    fn take_made(&mut self, card: CardId, cut: Cut) -> Option<Vec<u8>> {
        let made = self.made.get_mut(&card)?;
        let at = made
            .iter()
            .position(|(c, png)| *c == cut && png.is_some())?;
        made.remove(at).1
    }

    /// How long card `card`'s picture takes to make: its last make, or any
    /// card's, at most [`OWED_MOST`].
    fn expected(&self, card: CardId) -> Duration {
        let make = self.makes.get(&card).copied().or(self.last_make);
        make.unwrap_or(OWED_MOST).min(OWED_MOST)
    }

    /// When `band`'s card, owed, has waited one make of its own since it
    /// was first owed, unless its picture cut as `band` shows it is being
    /// made: its frame makes it.
    fn overdue(&self, band: &Band) -> Option<Duration> {
        let since = self.owed_since.get(&band.card)?;
        (!self.asked(band.card, cut_of(band))).then(|| *since + self.expected(band.card))
    }

    /// The first band on screen whose picture is owed, not made, nor
    /// being made: its card and cut.
    fn first_owed(&self) -> Option<(CardId, Cut)> {
        self.placed
            .iter()
            .filter_map(|p| p.want)
            .map(|b| (b.card, cut_of(&b)))
            .find(|(card, cut)| !self.had(*card, *cut) && !self.asked(*card, *cut))
    }

    /// The next picture to make ahead, not made nor being made.
    fn next_ahead(&self) -> Option<(CardId, Cut)> {
        self.ahead
            .iter()
            .find(|(card, cut)| !self.had(*card, *cut) && !self.asked(*card, *cut))
            .copied()
    }

    /// Whether the pictures made away hold [`MOST_BYTES`]: none more is
    /// made ahead until one is placed.
    fn full(&self) -> bool {
        let held: usize = self
            .made
            .values()
            .flatten()
            .filter_map(|(_, png)| png.as_ref().map(Vec::len))
            .sum();
        held >= MOST_BYTES
    }

    /// The making of card `card`'s picture cut so, as [`Precut::png`] makes
    /// it in a frame: its step's, else the settled card's, past
    /// [`MAX_PICTURE`] none. `None` where there is none to make.
    fn work(card: CardId, (step, first, rows): Cut, art: &mut dyn Art) -> Option<Work> {
        let own = art.png_work(card, step, first, rows);
        let settled = if step == SETTLED {
            None
        } else {
            art.png_work(card, SETTLED, first, rows)
        };
        if own.is_none() && settled.is_none() {
            return None;
        }
        Some(Box::new(move || {
            let fits = |png: &Vec<u8>| png.len() <= MAX_PICTURE;
            own.and_then(|w| w())
                .filter(fits)
                .or_else(|| settled.and_then(|w| w()).filter(fits))
        }))
    }

    /// Keeps what the making of card `card`'s picture cut so gave, for a
    /// card on screen or still to show.
    fn keep_made(&mut self, card: CardId, cut: Cut, png: Option<Vec<u8>>) {
        let ours = self.unshown.contains(&card) || self.placed.iter().any(|p| p.band.card == card);
        if !ours {
            return;
        }
        let made = self.made.entry(card).or_default();
        made.retain(|(at, _)| *at != cut);
        made.push((cut, png));
    }

    /// The pictures the coming steps of each entrance under way in `shown`
    /// show, at the cut it is shown at, in order: those made already are
    /// kept, those of cuts no longer to come go. A card not shown yet keeps
    /// its second-row band's.
    fn queue(&mut self, shown: &[Band]) {
        let mut next: Vec<(CardId, Cut)> = Vec::new();
        for band in shown {
            if whole_rows(band) || band.rows == 0 || band.cols == 0 || frame_of(band).is_none() {
                continue;
            }
            for step in band.step.saturating_add(1)..=band.steps {
                let cut = cut_of(&Band { step, ..*band });
                if !next.contains(&(band.card, cut)) {
                    next.push((band.card, cut));
                }
            }
        }
        let unshown = &self.unshown;
        next.extend(
            self.ahead
                .iter()
                .filter(|(card, _)| unshown.contains(card))
                .copied(),
        );
        self.ahead = next;
        // A picture made away no step and no owed band will show goes.
        let (ahead, placed) = (&self.ahead, &self.placed);
        let wanted = |card: CardId, cut: &Cut| {
            ahead.contains(&(card, *cut))
                || placed
                    .iter()
                    .filter_map(|p| p.want)
                    .any(|b| b.card == card && cut_of(&b) == *cut)
        };
        for (card, made) in &mut self.made {
            made.retain(|(cut, png)| png.is_none() || wanted(*card, cut));
        }
        let cards: Vec<CardId> = shown.iter().map(|b| b.card).collect();
        self.made.retain(|card, made| {
            !made.is_empty() && (cards.contains(card) || unshown.contains(card))
        });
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

/// The cells of the pictures `freed` deleted that no copy in `placed`
/// placed after it stands over, a span a row: row, first column, end. In a
/// terminal that keeps a picture a cell, a cell under a later picture shows
/// that one, and every other cell of a deleted picture shows its pattern
/// until text is written there.
fn bare(freed: &[Doomed], placed: &[Placed]) -> Vec<(u16, u16, u16)> {
    let mut out = Vec::new();
    for d in freed {
        let ((row, col), (rows, cols), z) = (d.spot, d.size, d.z);
        for y in row..row.saturating_add(rows) {
            let mut spans = vec![(col, col.saturating_add(cols))];
            let over = placed.iter().filter(|p| {
                let b = &p.band;
                p.image.is_some() && p.z > z && (b.row..b.row.saturating_add(b.rows)).contains(&y)
            });
            for p in over {
                let (from, to) = (p.band.col, p.band.col.saturating_add(p.band.cols));
                spans = spans
                    .into_iter()
                    .flat_map(|(a, b)| [(a, b.min(from)), (a.max(to), b)])
                    .filter(|(a, b)| a < b)
                    .collect();
            }
            out.extend(spans.into_iter().map(|(a, b)| (y, a, b)));
        }
    }
    // Two pictures over the same cells: each cell once.
    out.sort_unstable();
    let mut merged: Vec<(u16, u16, u16)> = Vec::with_capacity(out.len());
    for (y, a, b) in out {
        match merged.last_mut() {
            Some(last) if last.0 == y && a <= last.2 => last.2 = last.2.max(b),
            _ => merged.push((y, a, b)),
        }
    }
    merged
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

    /// A card not shown yet has its second-row band made ahead, away from
    /// the loop (ADR-199): where nothing is told ahead its card stands in
    /// its block from the block's second row, a band of its own (ADR-137),
    /// its entrance's first step's or, with none, the settled card's.
    fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        self.later.clear();
        self.cuts.remove(&card);
        self.unspare(card, out);
        // What is made or being made was made of the card as it was.
        self.made.remove(&card);
        self.asked.retain(|(_, c, _)| *c != card);
        self.ahead.retain(|(c, _)| *c != card);
        self.unshown.retain(|c| *c != card);
        let shown = self.placed.iter().any(|p| p.band.card == card);
        for placed in self.placed.iter_mut().filter(|p| p.band.card == card) {
            placed.stale = true;
        }
        self.drop_entrance(card, out);
        if !shown {
            self.send_entrance(card, art, out);
            let step = if moving(art, card, self.steps) > 0 {
                1
            } else {
                SETTLED
            };
            if let Some((_, rows)) = art.size(card).filter(|(_, rows)| *rows >= 2) {
                // The newest card first.
                if self.unshown.len() >= MOST_UNSHOWN {
                    let old = self.unshown.remove(0);
                    self.ahead.retain(|(c, _)| *c != old);
                    self.made.remove(&old);
                }
                self.unshown.push(card);
                self.ahead.push((card, (step, 1, rows - 1)));
            }
        }
    }

    /// A band owed first, then the next picture ahead; none ahead past
    /// [`MOST_BYTES`] held, and none at all without a thread to make them.
    fn making(&self) -> Option<bool> {
        if !self.owing {
            return None;
        }
        if self.first_owed().is_some() {
            return Some(true);
        }
        if self.full() {
            return None;
        }
        let (card, cut) = self.next_ahead()?;
        let first = self.ahead.iter().find(|(c, _)| *c == card);
        Some(first == Some(&(card, cut)))
    }

    fn ahead(&mut self, art: &mut dyn Art, _ground: Colour) -> Option<(u64, Work)> {
        if !self.owing {
            return None;
        }
        let (card, cut) = match self.first_owed() {
            Some(owed) => owed,
            None if self.full() => return None,
            None => self.next_ahead()?,
        };
        let Some(work) = Self::work(card, cut, art) else {
            // There is none to make: it shows as it would have.
            self.keep_made(card, cut, None);
            self.ahead.retain(|a| *a != (card, cut));
            return None;
        };
        self.key += 1;
        self.asked.push((self.key, card, cut));
        Some((self.key, work))
    }

    fn took(&mut self, key: u64, make: Duration) {
        if let Some((_, card, _)) = self.asked.iter().find(|(k, ..)| *k == key) {
            self.makes.insert(*card, make);
            self.last_make = Some(make);
        }
    }

    /// Kept for its frame; `true` where a band on screen owes it.
    fn made(&mut self, key: u64, bytes: Option<Vec<u8>>) -> bool {
        let Some(at) = self.asked.iter().position(|(k, ..)| *k == key) else {
            // Made of a card drawn anew since, or after the screen went.
            return false;
        };
        let (_, card, cut) = self.asked.remove(at);
        self.keep_made(card, cut, bytes);
        self.placed
            .iter()
            .filter_map(|p| p.want)
            .any(|b| b.card == card && cut_of(&b) == cut)
    }

    fn owing(&mut self, on: bool) {
        self.owing = on;
    }

    fn owed(&self) -> Vec<CardId> {
        let mut out: Vec<CardId> = Vec::new();
        for b in self.placed.iter().filter_map(|p| p.want) {
            if !out.contains(&b.card) {
                out.push(b.card);
            }
        }
        out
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

    fn bare(&mut self) -> Vec<(u16, u16, u16)> {
        std::mem::take(&mut self.bare)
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
            // A band owed with no copy under it is drawn again until its
            // picture is placed.
            let same = gone.iter().position(|p| {
                p.band == *band && !p.stale && (p.image.is_some() || p.want.is_none())
            });
            match same {
                Some(at) => {
                    let mut kept = gone.remove(at);
                    // Its card came back to it.
                    kept.waits = None;
                    kept.want = None;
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
        self.free(&gone, out);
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
        let owed = self.owed();
        self.owed_since.retain(|card, _| owed.contains(card));
        for card in owed {
            self.owed_since.entry(card).or_insert(now);
        }
        self.unshown.retain(|card| !cards.contains(card));
        self.queue(next);
        let (ahead, unshown) = (&self.ahead, &self.unshown);
        self.makes.retain(|card, _| {
            cards.contains(card) || unshown.contains(card) || ahead.iter().any(|a| a.0 == *card)
        });
    }

    /// A replaced picture waits for its delete, a card drawn anew to go up,
    /// or a copy where its card no longer is for its replacement.
    fn pending(&self) -> bool {
        !self.doomed.is_empty() || self.placed.iter().any(|p| p.stale || p.waits.is_some())
    }

    /// A card drawn anew, or a copy waiting for its spare, at the tick; a
    /// replaced picture once the copy over it has been in the terminal a
    /// tick, which a slow terminal puts after the tick.
    /// A band owed whose picture is not being made, once its card has
    /// waited one make of its own: that frame makes it (ADR-199).
    fn wake(&self, tick: Duration) -> Option<Duration> {
        let owed = self
            .placed
            .iter()
            .filter_map(|p| p.want)
            .filter(|b| !self.had(b.card, cut_of(b)))
            .filter_map(|b| self.overdue(&b))
            .min();
        let drawn = self.placed.iter().any(|p| p.stale || p.waits.is_some());
        let doomed = self.doomed.iter().map(|d| {
            let over = self.placed.iter().filter(|p| p.covers(d));
            over.map(|p| p.shown().unwrap_or(tick))
                .min()
                .unwrap_or(tick)
        });
        drawn
            .then_some(tick)
            .into_iter()
            .chain(doomed)
            .chain(owed)
            .min()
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
        self.made.clear();
        self.ahead.clear();
        self.asked.clear();
        self.unshown.clear();
        self.owed_since.clear();
        self.makes.clear();
    }
}

#[cfg(test)]
#[path = "precut_tests.rs"]
mod tests;
