//! Cards as pictures cut to what shows of them and placed at their cells:
//! Warp, `WezTerm`, VS Code and Rex.
//!
//! The rules Warp needs:
//! - a band that moves, clips or steps goes up as a new picture under a new
//!   image id, since Warp ignores crop rectangles and keeps old copies
//!   (ADR-004, ADR-011, ADR-030);
//! - a card stands only where the frame it goes with shows it: a redraw
//!   that moves the agent's text moves or replaces each copy of the card in
//!   the same update, so no copy is left over text that is no longer its
//!   own, not even for a frame (ADR-237);
//! - a copy whose picture shows just what the band shows, its card's rows
//!   cut alike, moves with its band: the picture kept of that cut goes up
//!   at the band's cell under a new id, nothing made, and the old id goes
//!   after it in that update where the card moved, so Warp shows the band
//!   blank until it has decoded it, or waits under it at its own spot;
//! - at its own place, showing the same card rows, a band's new picture
//!   goes up above the copy it replaces, and that one is deleted once a copy
//!   of its card at that row and column has been in the terminal a tick,
//!   counted from when the loop says the terminal took it in, since Warp
//!   shows no card until it has decoded the new one, 33 to 100 ms in a
//!   recording (ADR-122);
//! - every other replaced copy goes in the draw's own update, after what
//!   replaces it was placed, never before the frame: the card would show
//!   nowhere while the terminal reads it;
//! - so a card is never at two places at once, nor in two pieces: its
//!   bands all change in the update that writes the text they go with;
//! - each session numbers its pictures from a place of its own, since Warp
//!   keeps an earlier session's pictures by id in the same tab.
//!
//! The entrance is main's (ADR-030): its frames go to the terminal ahead,
//! each a picture of its own sent without a place, and each frame the clock
//! picks is placed over the whole card once; a frame placed once is never
//! placed again, so a card moved or clipped mid-entrance goes up with its
//! frame's rows under a new id in the draw that moves it, its frame gone in
//! that update, and the settled card ends it. Nothing waits for a picture
//! sent ahead.
//!
//! A band that is not the whole card, as a card standing in its block from
//! the block's second row (ADR-137), is a picture of its own, decoded, cut
//! and encoded again. With a thread that makes pictures (ADR-199), none is
//! made on the loop but where a card has waited one make of its own: the
//! card's second-row band is made from the moment the card exists, the
//! steps of an entrance under way ahead of their frames, and a band shown
//! in place whose picture is not made yet has its text written at once and
//! its picture placed by the frame after it was made, the copy at its spot
//! standing meanwhile. A band whose cut changed as its card moved is owed
//! alike, its old copy gone in the update that moves its text: blank until
//! its picture is made, never over text that moved.
//!
//! On a terminal that cuts a placed picture to its source rectangle, as Rex,
//! `WezTerm` and VS Code do, a band is its card's whole picture placed with a
//! source rectangle: nothing is made and nothing is owed (ADR-245). On Rex,
//! the terminal that moves a placement placed again, a copy of a card's
//! picture the terminal holds, not drawn anew, is placed again under its own
//! image and placement id where the frame lays it out, after a resize's clear
//! too, never sent again (ADR-248). Behind herdr a copy the terminal holds is
//! moved (taken away with `d=i`, placed again), never sent again, and a copy
//! whose rows lie inside a band not made yet stands where its rows are until
//! the new cut can have been decoded, `HELD` after it came in (ADR-249).
//! Warp keeps the rules above.
//!
//! A picture drawn wider than its card's cells, as after a window narrows
//! before the card is drawn for the new width, or an entrance frame of the
//! card's own width once it is, shows at its own scale cut to the band's
//! cells by its source rectangle on Rex, `WezTerm` and VS Code, while the
//! card drawn for its cells is coming; one never drawn again is scaled into
//! them, and Warp keeps its placement over the band's cells (ADR-250).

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
/// How long a replaced picture stays under its replacement.
const TICK: Duration = Duration::from_millis(50);
/// Behind herdr, how long a replaced picture waits under the copy that
/// replaces it after that one came in: the terminal decodes a picture only
/// once herdr has passed it on, up to about 110 ms in a Mac recording
/// (ADR-249).
const HELD: Duration = Duration::from_millis(150);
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
    /// The pixel width and height of its picture where the terminal cuts a
    /// placed picture to its source rectangle (its card's whole picture at
    /// its step), so that it can be placed again with a new source
    /// rectangle; `None` otherwise.
    px: Option<(u32, u32)>,
    /// The card was drawn anew since.
    stale: bool,
    /// When the terminal had its picture: the clock of the draw that placed
    /// it, until the loop says when the terminal took that draw in.
    up: Duration,
    /// The loop said so.
    landed: bool,
    /// The band a frame drew here whose picture is not made yet: a later
    /// frame places it once made (ADR-199). Meanwhile this stands for its
    /// card: the copy that was at its spot, or none.
    want: Option<Band>,
}

impl Placed {
    /// `band`, its picture `image` placed by the draw at `now`.
    fn new(band: Band, image: Option<u32>, now: Duration) -> Self {
        Self {
            band,
            image,
            px: None,
            stale: false,
            up: now,
            landed: false,
            want: None,
        }
    }

    /// `band`, drawn by the draw at `now` where no copy of its card stood,
    /// its picture not made yet.
    fn owed(band: Band, now: Duration) -> Self {
        Self {
            want: Some(band),
            ..Self::new(band, None, now)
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
    /// from the same card row, over at least its rows and columns. A shorter
    /// copy over a taller one leaves the taller one's lower rows in sight,
    /// the card twice; one cut from another card row shows rows under it
    /// that are no longer the card's there, until the terminal shows the
    /// new one.
    fn covers(&self, d: &Doomed) -> bool {
        self.shows(d.card, d.spot)
            && self.band.first == d.first
            && self.band.rows >= d.size.0
            && self.band.cols >= d.size.1
    }

    /// Whether it hides replaced picture `d` whole, row for row: its card
    /// shown from the same card origin row and column, over every card row `d`
    /// shows and at least its columns (ADR-249).
    fn covers_rows(&self, d: &Doomed) -> bool {
        self.image.is_some()
            && self.band.card == d.card
            && self.band.col == d.spot.1
            && i32::from(self.band.row) - i32::from(self.band.first)
                == i32::from(d.spot.0) - i32::from(d.first)
            && self.band.first <= d.first
            && u32::from(self.band.first) + u32::from(self.band.rows)
                >= u32::from(d.first) + u32::from(d.size.0)
            && self.band.cols >= d.size.1
    }

    /// Whether it hides replaced picture `d`: row for row where `rows`, as
    /// behind herdr (ADR-249), else whole at its spot.
    fn hides(&self, d: &Doomed, rows: bool) -> bool {
        if rows {
            self.covers_rows(d)
        } else {
            self.covers(d)
        }
    }

    /// Whether its picture shows just what `band` shows, so that it moves
    /// with it: a picture of `band`'s card, not drawn anew since, cut from
    /// the same rows and the same step, over as many columns.
    fn moves_to(&self, band: &Band) -> bool {
        self.image.is_some()
            && !self.stale
            && self.band.card == band.card
            && cut_of(&self.band) == cut_of(band)
            && self.band.cols == band.cols
            && self.band.card_cols == band.card_cols
    }

    /// When it will have been in the terminal `wait`; `None` while the loop
    /// has not said the terminal took it in.
    fn shown(&self, wait: Duration) -> Option<Duration> {
        self.landed.then(|| self.up.saturating_add(wait))
    }
}

/// A replaced picture: it goes once a copy of its card at its spot has been
/// in the terminal a tick, [`HELD`] behind herdr.
struct Doomed {
    image: u32,
    card: CardId,
    /// Its screen row and column.
    spot: (u16, u16),
    /// The first card row it shows.
    first: u16,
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
            first: was.band.first,
            size: (was.band.rows, was.band.cols),
            up: was.up,
        })
    }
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

/// The cut `band`'s picture is kept under: the card's whole picture where
/// the terminal cuts a placed picture to its source rectangle, else the
/// band's own cut.
fn kept_cut(crops: bool, band: &Band) -> Cut {
    if crops {
        (frame_of(band).unwrap_or(SETTLED), 0, band.card_rows)
    } else {
        cut_of(band)
    }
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
    /// Each frame's PNG, kept to send it again if a free takes it unplaced.
    pngs: Vec<Vec<u8>>,
    /// The settled card, sent ahead with them, whether it was placed, and
    /// its PNG: the frame that ends the entrance places it, and sends none.
    settled: Option<(u32, bool, Vec<u8>)>,
    /// A free took the pictures sent ahead and not placed.
    lost: bool,
    /// Those of them to free by their ids once the entrance ends: a card not
    /// shown yet may have them queued behind that free.
    left: Vec<u32>,
}

impl Reel {
    /// Whether a picture sent ahead here is still unplaced.
    fn waiting(&self) -> bool {
        self.used.iter().any(|used| !*used)
            || self.settled.as_ref().is_some_and(|(_, used, _)| !*used)
    }

    /// The pictures sent ahead here and not placed.
    fn unplaced(&self) -> Vec<u32> {
        let settled = self.settled.iter().map(|(image, used, _)| (image, used));
        let all = self.images.iter().zip(&self.used).chain(settled);
        all.filter(|(_, used)| !**used)
            .map(|(image, _)| *image)
            .collect()
    }
}

/// A picture sent ahead, now placed or lost with its PNG to send again; a
/// placed one carries its PNG's pixel size for its source rectangle.
enum Sent {
    Ahead(u32, Option<(u32, u32)>),
    Lost(Vec<u8>),
}

/// The cut-picture sink.
#[allow(clippy::struct_excessive_bools)] // Independent facts of the terminal and the frame.
pub struct Precut {
    ids: Ids,
    /// The stacking order of the next picture, above every one before it.
    z: i32,
    placed: Vec<Placed>,
    /// Pictures replaced, each under a copy of its card at its spot.
    doomed: Vec<Doomed>,
    /// The loop's clock.
    now: Duration,
    /// The picture of each cut of each card on screen, by its cut: sent
    /// again where its band moves, each band of a card in several its own.
    cuts: BTreeMap<CardId, Vec<(Cut, Vec<u8>)>>,
    /// One card's entrance frames sent ahead, engine frames 1 to this one;
    /// a card with a count of its own, a dashboard, sends its own.
    steps: u8,
    /// Each card's entrance in the terminal.
    reels: BTreeMap<CardId, Reel>,
    /// The replaced pictures before the last draw, and when the copy over
    /// each, as the terminal stood, came in: a frame kept until that copy
    /// has been in a tick first deletes those whose copy has been in as long
    /// as they wait ([`BandSink::freed`]).
    trapped: Vec<(u32, Duration)>,
    /// Pictures to free once no entrance under way holds a picture sent
    /// ahead unplaced: covered copies and unplaced entrance frames.
    waiting: Vec<u32>,
    /// Engine frames drawn to each of main's (ADR-104).
    split: u8,
    /// The terminal cuts a placed picture to its source rectangle: a band
    /// is its card's whole picture at its step placed with one (ADR-245).
    crops: bool,
    /// The terminal moves a placement placed again under the same image and
    /// placement id, as Rex does: a copy it holds is placed again, not sent
    /// again (ADR-248).
    again: bool,
    /// The multiplexer between takes a placement away with `d=i` and keeps
    /// its picture, as herdr does (ADR-249).
    unplaces: bool,
    /// The screen was cleared for a frame written whole: every placement
    /// went and every picture stayed, so each copy on screen is placed again
    /// or freed in the next draw (ADR-248).
    cleared: bool,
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
            trapped: Vec::new(),
            waiting: Vec::new(),
            split: 1,
            crops: false,
            again: false,
            unplaces: false,
            cleared: false,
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
        }
    }

    /// The same sink for entrances drawn `split` frames to each of main's
    /// (ADR-104): main's go ahead first, the ones between them after.
    #[must_use]
    pub fn paced(mut self, split: u8) -> Self {
        self.split = split.max(1);
        self
    }

    /// The same sink where the terminal cuts a placed picture to its source
    /// rectangle: no band is cut or made, its card's whole picture goes up
    /// with a source rectangle (ADR-245).
    #[must_use]
    pub fn crops(mut self, on: bool) -> Self {
        self.crops = on;
        self
    }

    /// The same sink where the terminal moves a placement placed again under
    /// the same image and placement id, as Rex does: with [`Precut::crops`],
    /// a copy it holds is placed again where it moves, not sent again
    /// (ADR-248).
    #[must_use]
    pub fn places_again(mut self, on: bool) -> Self {
        self.again = on;
        self
    }

    /// The same sink where a multiplexer between takes a placement away with
    /// `d=i` and keeps its picture, as herdr does: a copy the terminal holds is
    /// moved, never sent again, and stands where its rows are until a new cut is
    /// in (ADR-249).
    #[must_use]
    pub fn unplaces(mut self, on: bool) -> Self {
        self.unplaces = on;
        self
    }

    /// Whether a copy the terminal holds is placed again (ADR-248).
    fn replaces(&self) -> bool {
        self.crops && self.again
    }

    /// How long a replaced copy waits under its replacement: [`HELD`] behind
    /// herdr, else [`TICK`].
    fn wait(&self) -> Duration {
        if self.unplaces { HELD } else { TICK }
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
            (image, false, png)
        });
        let used = vec![false; images.len()];
        self.reels.insert(
            card,
            Reel {
                images,
                used,
                pngs,
                settled,
                lost: false,
                left: Vec::new(),
            },
        );
    }

    /// Whether an entrance under way holds a picture sent ahead and not
    /// placed: only a reel whose card is on screen waits, a lost one holds
    /// none since it sends each again as it is placed, and a card not shown
    /// yet holds no free back.
    fn reel_waiting(&self) -> bool {
        self.reels.iter().any(|(card, r)| {
            !r.lost && r.waiting() && self.placed.iter().any(|p| p.band.card == *card)
        })
    }

    /// Marks every reel not lost with a picture unplaced lost, freeing the
    /// pictures it sent ahead by their ids: a free takes every unplaced one.
    /// A card not shown yet frees them when its entrance ends, since its
    /// pictures may still be queued behind this free.
    fn lose_waiting(&mut self, out: &mut Vec<u8>) {
        let placed = &self.placed;
        for (card, reel) in &mut self.reels {
            if reel.lost || !reel.waiting() {
                continue;
            }
            reel.lost = true;
            let unplaced = reel.unplaced();
            if placed.iter().any(|p| p.band.card == *card) {
                for image in unplaced {
                    out.extend(kitty::delete(image));
                }
            } else {
                reel.left = unplaced;
            }
        }
    }

    /// Frees card `card`'s entrance frames not placed: those placed go
    /// with their placements. While an entrance under way waits, its frames
    /// wait too; a lost reel's went when it was lost, or go now if left.
    fn drop_entrance(&mut self, card: CardId, out: &mut Vec<u8>) {
        let Some(reel) = self.reels.remove(&card) else {
            return;
        };
        let unused = if reel.lost {
            reel.left
        } else {
            reel.unplaced()
        };
        if self.reel_waiting() {
            self.waiting.extend(unused);
        } else if !unused.is_empty() {
            for image in unused {
                out.extend(kitty::delete(image));
            }
            self.lose_waiting(out);
        }
    }

    /// Whether pictures wait to be freed and none sent ahead waits now.
    fn freeable(&self) -> bool {
        !self.waiting.is_empty() && !self.reel_waiting()
    }

    /// Frees the pictures waiting once no entrance under way holds one sent
    /// ahead unplaced.
    fn flush_waiting(&mut self, out: &mut Vec<u8>) {
        if self.reel_waiting() {
            return;
        }
        let mut wrote = false;
        for image in self.waiting.drain(..) {
            out.extend(kitty::delete(image));
            wrote = true;
        }
        if wrote {
            self.lose_waiting(out);
        }
    }

    /// Frees `image` now, and every picture waiting with it: a free takes
    /// every unplaced picture, so reels still waiting lose theirs and free
    /// the pictures they sent ahead by their ids.
    fn free_now(&mut self, image: u32, out: &mut Vec<u8>) {
        out.extend(kitty::delete(image));
        for waiting in self.waiting.drain(..) {
            out.extend(kitty::delete(waiting));
        }
        self.lose_waiting(out);
    }

    /// The entrance frame sent ahead that `band` shows, or the settled card
    /// sent with them, once: only over the whole card, and never placed
    /// before. A placed picture carries its PNG's pixel size, kept in the
    /// card's reel, for its source rectangle (ADR-250).
    fn sent_ahead(&mut self, band: &Band) -> Option<Sent> {
        let whole = band.first == 0 && band.rows == band.card_rows && band.cols == band.card_cols;
        let crops = self.crops || self.unplaces;
        let reel = self.reels.get_mut(&band.card).filter(|_| whole)?;
        let lost = reel.lost;
        let Some(frame) = frame_of(band) else {
            let (image, used, png) = reel.settled.as_mut()?;
            if *used {
                return None;
            }
            *used = true;
            return Some(if lost {
                Sent::Lost(png.clone())
            } else {
                let px = crops.then(|| image::png_size(png)).flatten();
                Sent::Ahead(*image, px)
            });
        };
        let at = usize::from(frame.checked_sub(1)?);
        if *reel.used.get(at)? {
            return None;
        }
        reel.used[at] = true;
        let image = *reel.images.get(at)?;
        let png = reel.pngs.get(at)?;
        Some(if lost {
            Sent::Lost(png.clone())
        } else {
            let px = crops.then(|| image::png_size(png)).flatten();
            Sent::Ahead(image, px)
        })
    }

    /// `band`'s picture as PNG: its entrance step's, else the settled
    /// card's. On a terminal that cuts a placed picture to its source
    /// rectangle it is its card's whole picture at its step (ADR-245).
    fn png(&mut self, band: &Band, art: &mut dyn Art) -> Option<Vec<u8>> {
        let cut = kept_cut(self.crops, band);
        let (first, rows) = if self.crops {
            (0, band.card_rows)
        } else {
            (band.first, band.rows)
        };
        if let Some(png) = self.kept(band.card, cut) {
            return Some(png.to_vec());
        }
        // Made away from the loop (ADR-199): the same bytes.
        let png = if self.is_made(band.card, cut) {
            self.take_made(band.card, cut)?
        } else {
            picture(art, band.card, cut.0, first, rows)
                .or_else(|| picture(art, band.card, SETTLED, first, rows))?
        };
        let cuts = self.cuts.entry(band.card).or_default();
        cuts.push((cut, png.clone()));
        Some(png)
    }

    /// Card `card`'s picture cut so, kept from a band on screen.
    fn kept(&self, card: CardId, cut: Cut) -> Option<&[u8]> {
        let cuts = self.cuts.get(&card)?;
        cuts.iter()
            .find(|(at, _)| *at == cut)
            .map(|(_, png)| png.as_slice())
    }

    /// The columns `band`'s picture `w` pixels wide was drawn for, where
    /// they are more than its card's cells and the card's settled picture
    /// is, or will be, drawn for its cells: on a terminal that cuts a placed
    /// picture to its source rectangle it then shows at its own scale
    /// (ADR-250). An entrance frame's are read against the settled
    /// picture's pixels, as a card drawn again for the window keeps its
    /// entrance frames of its own width.
    fn wider(&self, band: &Band, art: &mut dyn Art, w: u32) -> Option<u16> {
        if !self.crops {
            return None;
        }
        let (cols, _) = art.size(band.card)?;
        let cols = if frame_of(band).is_some() {
            let settled = self
                .kept(band.card, (SETTLED, 0, band.card_rows))
                .and_then(image::png_size)
                .or_else(|| {
                    picture(art, band.card, SETTLED, 0, band.card_rows)
                        .and_then(|png| image::png_size(&png))
                })?;
            let at = (u64::from(w) * u64::from(cols) + u64::from(settled.0) / 2)
                / u64::from(settled.0.max(1));
            u16::try_from(at).ok()?
        } else {
            cols
        };
        (cols > band.card_cols && art.settles_at(band.card, band.card_cols)).then_some(cols)
    }

    /// Sends `band`'s picture at its cell, and its image id and, on a
    /// terminal that cuts to a source rectangle, the picture's pixel size.
    /// There a picture drawn wider than the card's cells while the card
    /// drawn for them is coming is placed at its own scale, cut to the
    /// band's cells by its source rectangle (ADR-250).
    fn place(
        &mut self,
        band: &Band,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) -> Option<(u32, Option<(u32, u32)>)> {
        if band.rows == 0 || band.cols == 0 {
            return None;
        }
        match self.sent_ahead(band) {
            Some(Sent::Ahead(image, px)) => {
                let cut =
                    px.and_then(|px| whole_crop(band, px, Some(self.wider(band, art, px.0)?)));
                let z = self.z;
                self.z = z.saturating_add(1);
                cup(out, band.row, band.col);
                out.extend(kitty::place(image, 1, band.cols, band.rows, z, cut));
                return Some((image, px));
            }
            Some(Sent::Lost(png)) => {
                let own =
                    image::png_size(&png).and_then(|px| Some((px, self.wider(band, art, px.0)?)));
                let cut = match own {
                    Some((px, own)) => whole_crop(band, px, Some(own)),
                    None => crop(band, &png),
                };
                let px = (self.crops || self.unplaces)
                    .then(|| image::png_size(&png))
                    .flatten();
                let image = self.ids.take();
                let z = self.z;
                self.z = z.saturating_add(1);
                cup(out, band.row, band.col);
                if self.replaces() {
                    out.extend(kitty::show_png_placed(
                        image, 1, &png, band.cols, band.rows, cut, z,
                    ));
                } else {
                    out.extend(kitty::show_png_over(
                        image, &png, band.cols, band.rows, cut, z,
                    ));
                }
                return Some((image, px));
            }
            None => {}
        }
        let png = self.png(band, art)?;
        let cut = if self.crops {
            let px = image::png_size(&png)?;
            Some(whole_crop(band, px, self.wider(band, art, px.0))?)
        } else {
            crop(band, &png)
        };
        let px = (self.crops || self.unplaces)
            .then(|| image::png_size(&png))
            .flatten();
        let image = self.ids.take();
        let z = self.z;
        self.z = z.saturating_add(1);
        cup(out, band.row, band.col);
        if self.replaces() {
            out.extend(kitty::show_png_placed(
                image, 1, &png, band.cols, band.rows, cut, z,
            ));
        } else {
            out.extend(kitty::show_png_over(
                image, &png, band.cols, band.rows, cut, z,
            ));
        }
        Some((image, px))
    }

    /// Whether copy `p` holds `band`'s picture, so that it is placed again
    /// rather than sent again (ADR-248): on Rex, its card's whole picture at
    /// `band`'s step, not drawn anew.
    fn holds_picture_of(&self, p: &Placed, band: &Band) -> bool {
        self.replaces() && self.holds_here(p, band)
    }

    /// Places copy `was`'s picture again at `band`'s cell, under its own image
    /// and placement id with `band`'s source rectangle: nothing is sent, and the
    /// terminal moves the placement (ADR-248). Its image id, or `None` where it
    /// cannot be.
    fn place_again(
        &mut self,
        was: &Placed,
        band: &Band,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) -> Option<u32> {
        if band.rows == 0 || band.cols == 0 {
            return None;
        }
        let image = was.image?;
        let (w, h) = was.px?;
        let crop = whole_crop(band, (w, h), self.wider(band, art, w))?;
        let z = self.z;
        self.z = z.saturating_add(1);
        cup(out, band.row, band.col);
        out.extend(kitty::place(image, 1, band.cols, band.rows, z, Some(crop)));
        Some(image)
    }

    /// On Rex, for each band in `fresh`, places again a copy in `gone` that
    /// holds its picture, the one at its spot first, else the nearest, and
    /// pushes it to `self.placed`; a band with no such copy, or one whose copy
    /// cannot be placed again, stays in the returned list with its copy left
    /// in `gone`.
    fn place_held(
        &mut self,
        fresh: Vec<Band>,
        gone: &mut Vec<Placed>,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) -> Vec<Band> {
        let now = self.now;
        let mut left = Vec::new();
        for band in fresh {
            let found = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| self.holds_picture_of(p, &band))
                .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                .map(|(at, _)| at);
            if let Some(at) = found {
                let was = gone.remove(at);
                if let Some(image) = self.place_again(&was, &band, art, out) {
                    self.placed.push(Placed {
                        px: was.px,
                        ..Placed::new(band, Some(image), now)
                    });
                } else {
                    gone.insert(at, was);
                    left.push(band);
                }
            } else {
                left.push(band);
            }
        }
        left
    }

    /// Whether copy `p` holds `band`'s picture behind herdr (ADR-249): with
    /// crops, its card's whole picture at the band's step; without, a picture
    /// of the band's cut.
    fn holds_here(&self, p: &Placed, band: &Band) -> bool {
        p.image.is_some()
            && p.px.is_some()
            && !p.stale
            && p.want.is_none()
            && p.band.card == band.card
            && if self.crops {
                kept_cut(true, &p.band) == kept_cut(true, band)
            } else {
                cut_of(&p.band) == cut_of(band)
            }
    }

    /// Places copy `was`'s picture again at `band`'s cell behind herdr, taking
    /// its placement away first with `d=i` unless the clear took it: nothing
    /// is sent, and nothing is freed (ADR-249).
    fn move_here(
        &mut self,
        was: &Placed,
        band: &Band,
        art: &mut dyn Art,
        cleared: bool,
        out: &mut Vec<u8>,
    ) -> Option<u32> {
        let image = was.image?;
        let (w, h) = was.px?;
        let crop = if self.crops {
            Some(whole_crop(band, (w, h), self.wider(band, art, w))?)
        } else {
            crop_sized(band, w, h)
        };
        if !cleared {
            out.extend(kitty::unplace(image));
        }
        let z = self.z;
        self.z = z.saturating_add(1);
        cup(out, band.row, band.col);
        out.extend(kitty::place(image, 1, band.cols, band.rows, z, crop));
        Some(image)
    }

    /// Without crops, moves a copy in `gone` of `band`'s card whose card rows
    /// lie inside `band`'s with its rows: its placement taken away with
    /// `d=i` unless the clear took it, then placed again where those rows now
    /// are, at the band's column and width. The copy stays in `gone`, moved.
    fn move_rows(
        &mut self,
        gone: &mut [Placed],
        band: &Band,
        cleared: bool,
        out: &mut Vec<u8>,
    ) -> bool {
        let found = gone
            .iter()
            .enumerate()
            .filter(|(_, p)| {
                p.image.is_some()
                    && p.px.is_some()
                    && !p.stale
                    && p.band.card == band.card
                    && p.band.first >= band.first
                    && u32::from(p.band.first) + u32::from(p.band.rows)
                        <= u32::from(band.first) + u32::from(band.rows)
            })
            .min_by_key(|(_, p)| p.band.row.abs_diff(band.row))
            .map(|(at, _)| at);
        let Some(at) = found else {
            return false;
        };
        let p = &gone[at];
        let (Some(image), Some(px)) = (p.image, p.px) else {
            return false;
        };
        let row = band.row + (p.band.first - band.first);
        let rows = p.band.rows;
        if cleared || row != p.band.row || band.col != p.band.col || band.cols != p.band.cols {
            if !cleared {
                out.extend(kitty::unplace(image));
            }
            let crop = crop_sized(band, px.0, px.1);
            let z = self.z;
            self.z = z.saturating_add(1);
            cup(out, row, band.col);
            out.extend(kitty::place(image, 1, band.cols, rows, z, crop));
        }
        let p = &mut gone[at];
        p.band.row = row;
        p.band.col = band.col;
        p.band.cols = band.cols;
        p.band.card_cols = band.card_cols;
        p.want = None;
        true
    }

    /// Behind herdr, for each band in `fresh`, moves a copy in `gone` the
    /// terminal holds to where the band's rows are, never sending it again:
    /// a copy of the band's cut is placed again at the band's cell, and else,
    /// without crops, a copy whose card rows lie inside the band's moves with
    /// its rows and stays in `gone` for the band's new cut. A band with neither
    /// stays in the returned list (ADR-249).
    fn move_held(
        &mut self,
        fresh: Vec<Band>,
        gone: &mut Vec<Placed>,
        art: &mut dyn Art,
        cleared: bool,
        out: &mut Vec<u8>,
    ) -> Vec<Band> {
        let mut left = Vec::new();
        for band in fresh {
            let held = (band.rows > 0 && band.cols > 0)
                .then(|| {
                    gone.iter()
                        .enumerate()
                        .filter(|(_, p)| self.holds_here(p, &band))
                        .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                        .map(|(at, _)| at)
                })
                .flatten();
            if let Some(at) = held {
                let was = gone.remove(at);
                if let Some(image) = self.move_here(&was, &band, art, cleared, out) {
                    self.placed.push(Placed {
                        px: was.px,
                        ..Placed::new(band, Some(image), self.now)
                    });
                } else {
                    gone.insert(at, was);
                    left.push(band);
                }
                continue;
            }
            if !self.crops {
                self.move_rows(gone, &band, cleared, out);
            }
            left.push(band);
        }
        left
    }

    /// Shows each of a card's changed `bands` in this draw: a copy of it in
    /// `gone` whose picture shows just what a band shows, that picture
    /// kept, moves to it as a new picture under a new id, the copy gone in
    /// this update unless it stands at the band's spot, where the new one
    /// covers it a tick (ADR-122); every other band goes up over the copy at its spot, or
    /// the nearest, which goes in this update unless the new one covers it,
    /// or is owed with that copy gone, unless it stands for it (ADR-237).
    fn each(
        &mut self,
        bands: &[Band],
        gone: &mut Vec<Placed>,
        art: &mut dyn Art,
        out: &mut Vec<u8>,
    ) {
        let now = self.now;
        // Each copy that shows just a band, the one at its spot first, else
        // the nearest, goes up where the band is from the picture kept of
        // that cut, under a new id since Warp keeps the old copy of a
        // picture placed again (ADR-004), and goes after it in this update
        // where its card moved, or a tick after it at its own spot (ADR-122),
        // before any band takes a copy to go up over. Nothing is made.
        let mut rest = Vec::new();
        for band in bands.iter().copied() {
            let kept = self.kept(band.card, kept_cut(self.crops, &band)).is_some();
            let same = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| kept && p.moves_to(&band))
                .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                .map(|(at, _)| at);
            match same {
                Some(at) => {
                    let was = gone.remove(at);
                    let (image, px) = self
                        .place(&band, art, out)
                        .map_or((None, None), |(image, px)| (Some(image), px));
                    if was.at(&band) {
                        self.doomed.extend(Doomed::of(&was));
                    } else if let Some(old) = was.image {
                        self.free_now(old, out);
                    }
                    self.placed.push(Placed {
                        px,
                        ..Placed::new(band, image, now)
                    });
                }
                None => rest.push(band),
            }
        }
        for band in rest {
            let old = gone
                .iter()
                .enumerate()
                .filter(|(_, p)| p.band.card == band.card && p.image.is_some())
                .min_by_key(|(_, p)| (!p.at(&band), p.band.row.abs_diff(band.row)))
                .map(|(at, _)| at);
            // The copy at its spot may stand for it while its picture is
            // made only where it shows the same card rows there and no row
            // or column more: anything else of it would stand over text that
            // is no longer the card's.
            let stands_in = old.is_some_and(|at| {
                let was = &gone[at].band;
                if self.unplaces {
                    was.col == band.col
                        && i32::from(was.row) - i32::from(was.first)
                            == i32::from(band.row) - i32::from(band.first)
                        && was.first >= band.first
                        && u32::from(was.first) + u32::from(was.rows)
                            <= u32::from(band.first) + u32::from(band.rows)
                        && band.cols >= was.cols
                } else {
                    (was.row, was.col) == (band.row, band.col)
                        && was.first == band.first
                        && band.rows >= was.rows
                        && band.cols >= was.cols
                }
            });
            // With no copy of its card left at its spot while a replaced
            // one still stands, as after a resize that cuts the card anew,
            // its frame makes it: owed, its new copy would stand without
            // a picture, and the replaced one would go with nothing over
            // it, the card blank for a make (ADR-199).
            let bare = old.is_none() && self.doomed.iter().any(|d| d.card == band.card);
            if !bare && self.owes(&band) {
                // Its text goes now, its picture once made (ADR-199): the
                // copy at its spot, a step before or a shorter cut, stands
                // meanwhile; any other goes in this update, its band blank
                // until then rather than over text that moved; and none is
                // made on the loop.
                let stands = match old {
                    Some(at) if stands_in => {
                        let mut copy = gone.remove(at);
                        copy.want = Some(band);
                        copy
                    }
                    Some(at) => {
                        let was = gone.remove(at);
                        if let Some(image) = was.image {
                            self.free_now(image, out);
                        }
                        Placed::owed(band, now)
                    }
                    None => Placed::owed(band, now),
                };
                self.placed.push(stands);
                continue;
            }
            let (put, px) = self
                .place(&band, art, out)
                .map_or((None, None), |(image, px)| (Some(image), px));
            // The copy this one takes the place of, nearest first, waits
            // under it until it has been in the terminal a tick where it
            // covers it, and goes in this update where it does not.
            if let (Some(at), Some(_)) = (old, put) {
                let old = gone.remove(at);
                self.doomed.extend(Doomed::of(&old));
            }
            self.placed.push(Placed {
                px,
                ..Placed::new(band, put, now)
            });
        }
    }

    /// When the copy over replaced picture `d` came into the terminal;
    /// `None` while none has landed.
    fn covered(&self, d: &Doomed) -> Option<Duration> {
        let over = self.placed.iter().filter(|p| p.hides(d, self.unplaces));
        over.filter_map(|p| p.shown(Duration::ZERO)).min()
    }

    /// Whether `band`'s picture is owed: a thread makes pictures, the
    /// band is a cut of its card not made yet, and its card has not waited
    /// one make of its own for it (ADR-199).
    fn owes(&self, band: &Band) -> bool {
        if self.crops || !self.owing || band.rows == 0 || band.cols == 0 || whole_rows(band) {
            return false;
        }
        !self.had(band.card, cut_of(band)) && self.overdue(band).is_none_or(|t| t > self.now)
    }

    /// Whether card `card`'s picture cut so is had: kept from a band on
    /// screen, or made away.
    fn had(&self, card: CardId, cut: Cut) -> bool {
        self.kept(card, cut).is_some() || self.is_made(card, cut)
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
        if self.crops {
            self.ahead.clear();
            return;
        }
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

/// Where `band` is another width than its card, the part of `png` it shows:
/// the terminal stretches it to the cells it is placed over.
fn crop(band: &Band, png: &[u8]) -> Option<kitty::Crop> {
    (band.cols < band.card_cols)
        .then(|| image::png_size(png))
        .flatten()
        .and_then(|(w, h)| crop_sized(band, w, h))
}

/// [`crop`] for a picture `w` by `h` pixels.
fn crop_sized(band: &Band, w: u32, h: u32) -> Option<kitty::Crop> {
    if band.cols >= band.card_cols {
        return None;
    }
    let cols = u64::from(band.card_cols.max(1));
    let w = (u64::from(w) * u64::from(band.cols)).div_ceil(cols);
    Some(kitty::Crop {
        x: 0,
        y: 0,
        w: u32::try_from(w).unwrap_or(u32::MAX).max(1),
        h,
    })
}

/// The source rectangle of `band` in its card's whole picture of pixel size
/// `(w, h)`: its rows and, where it is narrower than its card or its
/// picture shows at its own scale, drawn for `own` columns, its columns
/// (ADR-245, ADR-250).
fn whole_crop(band: &Band, (w, h): (u32, u32), own: Option<u16>) -> Option<kitty::Crop> {
    let card_rows = u64::from(band.card_rows);
    if card_rows == 0 {
        return None;
    }
    let h = u64::from(h);
    let edge = |k: u16| (2 * u64::from(k).min(card_rows) * h + card_rows) / (2 * card_rows);
    let part = |cols: u16| {
        (u64::from(w) * u64::from(band.cols))
            .div_ceil(u64::from(cols.max(1)))
            .max(1)
    };
    let w = match own {
        Some(own) => part(own),
        None if band.cols < band.card_cols => part(band.card_cols),
        None => u64::from(w),
    };
    let y = edge(band.first);
    let height = edge(band.first.saturating_add(band.rows)) - y;
    Some(kitty::Crop {
        x: 0,
        y: u32::try_from(y).unwrap_or(u32::MAX),
        w: u32::try_from(w).unwrap_or(u32::MAX),
        h: u32::try_from(height).unwrap_or(u32::MAX),
    })
}

impl BandSink for Precut {
    fn bubbles(&self) -> bool {
        true
    }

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
            let size = art.size(card).filter(|(_, rows)| *rows >= 2);
            // The newest card first.
            if size.is_some() && self.unshown.len() >= MOST_UNSHOWN {
                let old = self.unshown.remove(0);
                self.ahead.retain(|(c, _)| *c != old);
                self.made.remove(&old);
                self.drop_entrance(old, out);
            }
            self.send_entrance(card, art, out);
            let step = if moving(art, card, self.steps) > 0 {
                1
            } else {
                SETTLED
            };
            if !self.crops
                && let Some((_, rows)) = size
            {
                self.unshown.push(card);
                self.ahead.push((card, (step, 1, rows - 1)));
            }
        }
    }

    /// A band owed first, then the next picture ahead; none ahead past
    /// [`MOST_BYTES`] held, and none at all without a thread to make them.
    fn making(&self) -> Option<bool> {
        if !self.owing || self.crops {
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
        if !self.owing || self.crops {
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
        let wait = self.wait();
        let shown = |up: Duration| up.saturating_add(TICK) <= now;
        let mut keep = Vec::new();
        for d in &self.doomed {
            let over =
                |p: &Placed| p.hides(d, self.unplaces) && p.shown(wait).is_some_and(|t| t <= now);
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
        let waiting = self.reel_waiting();
        let mut gone = Vec::new();
        self.doomed.retain(|d| {
            let stays = keep.contains(&d.image);
            if !stays {
                gone.push(d.image);
            }
            stays
        });
        let mut wrote = false;
        for image in gone {
            if waiting {
                self.waiting.push(image);
            } else {
                out.extend(kitty::delete(image));
                wrote = true;
            }
        }
        if wrote {
            self.lose_waiting(out);
        }
        // Before a frame, not in the one that ends the entrance: a slow
        // terminal would show that frame late by its deletes.
        self.flush_waiting(out);
    }

    /// The copies placed since the last frame were in the terminal by
    /// `at`.
    fn landed(&mut self, at: Duration) {
        for p in self.placed.iter_mut().filter(|p| !p.landed) {
            p.up = p.up.max(at);
            p.landed = true;
        }
    }

    fn cells(&self, _band: &Band, _row: u16) -> Option<(Colour, String)> {
        None
    }

    fn draw(&mut self, _prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        let now = self.now;
        let cleared = std::mem::take(&mut self.cleared);
        self.trapped = if cleared {
            Vec::new()
        } else {
            self.doomed
                .iter()
                .filter_map(|d| Some((d.image, self.covered(d)?)))
                .collect()
        };
        // What is on screen comes from this sink's own record: `prev` is
        // another sink's frame after a hand-over or a reset.
        let mut gone = std::mem::take(&mut self.placed);
        let mut fresh = Vec::new();
        for band in next {
            // A band owed with no copy under it is drawn again until its
            // picture is placed.
            let same = gone.iter().position(|p| {
                !cleared && p.band == *band && !p.stale && (p.image.is_some() || p.want.is_none())
            });
            match same {
                Some(at) => {
                    let mut kept = gone.remove(at);
                    kept.want = None;
                    self.placed.push(kept);
                }
                None => fresh.push(*band),
            }
        }
        if self.replaces() {
            fresh = self.place_held(fresh, &mut gone, art, out);
        } else if self.unplaces {
            fresh = self.move_held(fresh, &mut gone, art, cleared, out);
        }
        let mut cards: Vec<CardId> = Vec::new();
        for band in &fresh {
            if !cards.contains(&band.card) {
                cards.push(band.card);
            }
        }
        for card in cards {
            let bands: Vec<Band> = fresh.iter().filter(|b| b.card == card).copied().collect();
            self.each(&bands, &mut gone, art, out);
        }
        // A replaced copy waits only under a copy of its card that covers
        // it: elsewhere it would show the card twice, so it goes in this
        // draw's update, after what replaces it was placed. Never before the
        // frame: the card would show nowhere while the terminal reads it.
        let (placed, rows) = (&self.placed, self.unplaces);
        let mut leave = Vec::new();
        self.doomed.retain(|d| {
            let stays = placed.iter().any(|p| p.hides(d, rows));
            if !stays {
                leave.push(d.image);
            }
            stays
        });
        for image in leave {
            self.free_now(image, out);
        }
        // A copy with nothing in its place has nothing to wait for.
        for image in gone.iter().filter_map(|p| p.image) {
            self.free_now(image, out);
        }
        let cards: Vec<CardId> = next.iter().map(|b| b.card).collect();
        // A cut no band on screen shows goes.
        let shown: Vec<(CardId, Cut)> = self
            .placed
            .iter()
            .map(|p| (p.band.card, kept_cut(self.crops, &p.band)))
            .collect();
        self.cuts.retain(|card, cuts| {
            cuts.retain(|(cut, _)| shown.contains(&(*card, *cut)));
            !cuts.is_empty()
        });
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

    /// A replaced picture waits for its delete, a picture kept for an
    /// entrance may be freed, or a card drawn anew to go up.
    fn pending(&self) -> bool {
        !self.doomed.is_empty() || self.freeable() || self.placed.iter().any(|p| p.stale)
    }

    /// A card drawn anew at the tick; a replaced picture once the copy over
    /// it has been in the terminal a tick, which a slow terminal puts after
    /// the tick.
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
        let drawn = self.placed.iter().any(|p| p.stale);
        let wait = self.wait();
        let doomed = self.doomed.iter().map(|d| {
            let over = self.placed.iter().filter(|p| p.hides(d, self.unplaces));
            over.map(|p| p.shown(wait).unwrap_or(tick))
                .min()
                .unwrap_or(tick)
        });
        (drawn || self.freeable())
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
    /// the terminal stood, has been in it a tick: a tick at most, behind
    /// herdr too, where the picture itself waits longer (ADR-249).
    fn holds(&self) -> Option<Duration> {
        self.trapped.iter().map(|t| t.1.saturating_add(TICK)).max()
    }

    /// Those pictures, as the terminal still stands before the kept frame,
    /// whose copy over them has been in their wait: behind herdr, one it has
    /// not stays under it until [`BandSink::expired`] takes it (ADR-249).
    fn freed(&mut self, out: &mut Vec<u8>) {
        let now = self.now;
        let wait = self.wait();
        let freed: Vec<u32> = self
            .trapped
            .drain(..)
            .filter(|t| t.1.saturating_add(wait) <= now)
            .map(|t| t.0)
            .collect();
        self.doomed.retain(|d| !freed.contains(&d.image));
        let waiting = self.reel_waiting();
        let mut wrote = false;
        for image in freed {
            if waiting {
                self.waiting.push(image);
            } else {
                out.extend(kitty::delete(image));
                wrote = true;
            }
        }
        if wrote {
            self.lose_waiting(out);
        }
        self.flush_waiting(out);
    }

    /// Every band goes up again in the next draw, over the copies that may
    /// still be there, which go once it has been in the terminal a tick, or
    /// in that draw where no copy of their card covers them. On Rex, and
    /// behind herdr, the screen's clear took every placement and kept every
    /// picture, so each copy on screen is placed again or replaced in the next
    /// draw (ADR-248, ADR-249).
    fn reset(&mut self, _out: &mut Vec<u8>) {
        if self.replaces() || self.unplaces {
            self.cleared = true;
            return;
        }
        let shown = std::mem::take(&mut self.placed);
        self.doomed.extend(shown.iter().filter_map(Doomed::of));
    }

    fn leave(&mut self, out: &mut Vec<u8>) {
        self.cleared = false;
        let shown = self.placed.drain(..).filter_map(|p| p.image);
        for image in shown.chain(self.doomed.drain(..).map(|d| d.image)) {
            out.extend(kitty::delete(image));
        }
        self.cuts.clear();
        for (_, reel) in std::mem::take(&mut self.reels) {
            let unused = if reel.lost {
                reel.left
            } else {
                reel.unplaced()
            };
            for image in unused {
                out.extend(kitty::delete(image));
            }
        }
        for image in self.waiting.drain(..) {
            out.extend(kitty::delete(image));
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
