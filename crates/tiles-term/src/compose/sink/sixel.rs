//! Cards as sixel pictures drawn at their cells: foot.
//!
//! What sixel cannot do, and what is done instead:
//! - no picture can be deleted or moved: a picture goes only where text is
//!   written over it, so the encoder writes again every cell a band left
//!   ([`BandSink::erased_by_text`]), and a moved band goes up again whole;
//! - no picture lies under or over another by choice: the newest is drawn
//!   over what is there, so each is made opaque on the colour it sits on,
//!   and an entrance step covers the one before it;
//! - a picture reaching the last row scrolls the screen: the last row is
//!   never drawn on, and a picture is whole sixel rows (6 pixels) inside its
//!   cells, so no row of it spills into the row under it;
//! - there is no animation: each of the entrance's engine frames is a whole
//!   picture sent when main's clock says (ADR-030), laid opaque on the
//!   colour the card sits on, so the card fades in over that colour; there
//!   is no entrance where that colour is not known, for a frame could not
//!   cover the one before;
//! - no picture can go ahead: each is made ahead instead, between frames,
//!   once its card exists, so that a step is only a write (ADR-114), and
//!   made away from the loop where it runs a maker: a frame's text goes at
//!   once and a picture not made yet in a later frame, made in the first
//!   one after its card has waited one make of its own for it, unless the
//!   maker has begun that very picture, so that a card cut anew faster
//!   than a make is not left empty (ADR-144);
//! - nothing is left to take away at the end: the pictures go with the
//!   alternate screen.

use std::collections::BTreeMap;
use std::time::Duration;

use super::{MAX_PICTURE, SETTLED, cup, frame_of, moving};
use crate::compose::facts::Facts;
use crate::compose::types::{Art, Band, BandSink, CardId, Colour, Work};
use crate::image::Rgba;
use crate::sixel;

/// A sixel row is 6 pixels high.
const SIXEL_ROW: u32 = 6;

/// What a band's picture is made of: engine frame, first row, rows, columns
/// and the card's columns, the cell in pixels, and the colour under it.
type Cut = (
    u8,
    u16,
    u16,
    u16,
    u16,
    Option<(u16, u16)>,
    Option<(u8, u8, u8)>,
);

/// Most pictures made ahead at once: a dashboard's entrance is 11, and a
/// card or two may wait for their blocks.
const MOST_AHEAD: usize = 40;
/// Most bytes of pictures made ahead held at once: a card's entrance on
/// foot is 9 pictures of 5 to 35 KB on the encoder's old fixed palette,
/// about 1.4 times that with each picture's own.
const MOST_BYTES: usize = 8 << 20;
/// Longest a card waits for its picture made away before its frame makes
/// it (ADR-144): the frame tick, main's 50 ms, a step of an entrance. A
/// card waits one make of its own, as measured, and no longer than this
/// before any is measured or where a make is slower: a card cut anew faster
/// than a make, the maker busy with a picture of a cut it no longer shows,
/// would otherwise show none for as long as the agent writes.
const OWED_MOST: Duration = Duration::from_millis(50);

/// A band on screen as this sink left it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Placed {
    /// Its picture is there.
    Drawn,
    /// Its picture is there, but its card was drawn anew since.
    Stale,
    /// Its picture is not made yet: a later frame writes it (ADR-144).
    Owed,
}

/// A picture a coming step writes (ADR-114): the band as that step draws
/// it, and its sixel once made ahead.
struct Ahead {
    band: Band,
    /// The card has not shown yet: its place is guessed, the whole card at
    /// its own size, on the colour most of the screen is on when it is made.
    guess: bool,
    made: Option<(Cut, Vec<u8>)>,
}

/// The sixel sink.
pub struct Sixel {
    steps: u8,
    rows: u16,
    cell: Option<(u16, u16)>,
    /// The terminal's background, for a band on the default colour.
    page: Option<(u8, u8, u8)>,
    /// The 16 named colours as the terminal answered them.
    palette: Vec<(u8, (u8, u8, u8))>,
    /// The terminal paints the pixels a picture leaves clear: none is left
    /// so ([`sixel::encode_filled`]).
    fill: bool,
    /// The bands on screen as this sink left them.
    placed: Vec<(Band, Placed)>,
    /// The last picture of each card, sent again while it moves.
    cuts: BTreeMap<CardId, (Cut, Vec<u8>)>,
    /// The pictures the coming steps write, in the order they are due.
    ahead: Vec<Ahead>,
    /// [`MOST_BYTES`].
    most_bytes: usize,
    /// A band whose picture is not made yet is owed, not made in its frame.
    owing: bool,
    /// The pictures being made away, by key: their card and cut.
    asked: Vec<(u64, CardId, Cut)>,
    /// The last key given.
    key: u64,
    /// The cut last written of each card on screen.
    written: BTreeMap<CardId, Cut>,
    /// The cards a new cut of which was written since [`BandSink::wrote`].
    wrote: Vec<CardId>,
    /// The loop's clock.
    now: Duration,
    /// How long each card's last make away took.
    makes: BTreeMap<CardId, Duration>,
    /// The last make away of any card, for one with none of its own: how
    /// long it took, and of how many pixels.
    last: Option<(Duration, u64)>,
    /// Since when each card whose picture is owed has been, frame after
    /// frame.
    owed_since: BTreeMap<CardId, Duration>,
}

impl Sixel {
    /// A sink for an entrance of `steps` moving engine frames, every one
    /// of them drawn, as main shows them (ADR-030).
    #[must_use]
    pub fn new(steps: u8, facts: &Facts) -> Self {
        Self {
            steps,
            rows: 0,
            cell: facts.cell_px,
            page: facts.colours[1],
            palette: facts.palette.clone(),
            fill: false,
            placed: Vec::new(),
            cuts: BTreeMap::new(),
            ahead: Vec::new(),
            most_bytes: MOST_BYTES,
            owing: false,
            asked: Vec::new(),
            key: 0,
            written: BTreeMap::new(),
            wrote: Vec::new(),
            now: Duration::ZERO,
            makes: BTreeMap::new(),
            last: None,
            owed_since: BTreeMap::new(),
        }
    }

    /// This sink for a terminal that paints the pixels a picture leaves
    /// clear where `fill` ([`crate::detect::Terminal::paints_clear_sixels`]).
    #[must_use]
    pub fn filling(mut self, fill: bool) -> Self {
        self.fill = fill;
        self
    }

    /// `band` cut to the rows above the screen's last.
    fn drawn(&self, band: &Band) -> u16 {
        if self.rows == 0 {
            return band.rows;
        }
        band.rows
            .min(self.rows.saturating_sub(1).saturating_sub(band.row))
    }

    /// The colour `band` sits on, where it is known.
    fn under(&self, band: &Band) -> Option<(u8, u8, u8)> {
        match band.surround {
            Colour::Default => self.page,
            Colour::Rgb(r, g, b) => Some((r, g, b)),
            Colour::Idx(i) if i < 16 => self
                .palette
                .iter()
                .find(|(n, _)| *n == i)
                .map(|(_, rgb)| *rgb),
            Colour::Idx(i) => Some(indexed(i)),
        }
    }

    /// `band` as this sink draws it: the settled card where the colour it
    /// sits on is not known. A step that cannot be made opaque would leave
    /// the one before it showing where the card floated from: its clear
    /// pixels draw nothing in foot and Windows Terminal, and are laid on the
    /// card's own colour for iTerm2 ([`sixel::encode_filled`]).
    fn shown(&self, band: &Band) -> Band {
        match self.under(band) {
            Some(_) => *band,
            None => Band {
                step: band.steps,
                ..*band
            },
        }
    }

    /// What `band`'s picture of its first `rows` rows is made of.
    fn cut(&self, band: &Band, rows: u16) -> Cut {
        (
            frame_of(band).unwrap_or(SETTLED),
            band.first,
            rows,
            band.cols,
            band.card_cols,
            self.cell,
            self.under(band),
        )
    }

    /// The making of `band`'s picture as sixel, its first `rows` rows: its
    /// pixels' source had now, the rest for any thread (ADR-144).
    fn work(&self, band: &Band, rows: u16, art: &mut dyn Art) -> Option<(Cut, Work)> {
        let cut = self.cut(band, rows);
        let (step, under) = (cut.0, cut.6);
        let source = art
            .source(band.card, step, band.first, rows)
            .or_else(|| art.source(band.card, SETTLED, band.first, rows))?;
        let (band, cell, fill) = (*band, self.cell, self.fill);
        let work: Work = Box::new(move || {
            let img = fit(source()?, &band, rows, cell);
            let img = match under {
                Some(c) => opaque(img, c),
                None => img,
            };
            let bytes = if fill {
                sixel::encode_filled(&img, under)
            } else {
                sixel::encode(&img)
            };
            (bytes.len() <= MAX_PICTURE).then_some(bytes)
        });
        Some((cut, work))
    }

    /// `band`'s picture as sixel, its first `rows` rows, made now.
    fn make(&self, band: &Band, rows: u16, art: &mut dyn Art) -> Option<(Cut, Vec<u8>)> {
        let (cut, work) = self.work(band, rows, art)?;
        Some((cut, work()?))
    }

    /// `band`'s picture as sixel, its first `rows` rows: the one sent last
    /// for its card, the one made ahead for it, or one made now. None made
    /// now where it `owes`: a later frame writes it.
    fn picture(
        &mut self,
        band: &Band,
        rows: u16,
        art: &mut dyn Art,
        owes: bool,
    ) -> Option<Vec<u8>> {
        let cut = self.cut(band, rows);
        if let Some((at, bytes)) = self.cuts.get(&band.card)
            && *at == cut
        {
            return Some(bytes.clone());
        }
        let ready = self.ahead.iter().position(|a| {
            a.band.card == band.card && a.made.as_ref().is_some_and(|(at, _)| *at == cut)
        });
        let (cut, bytes) = match ready.and_then(|i| self.ahead.remove(i).made) {
            Some(made) => made,
            None if owes => return None,
            None => self.make(band, rows, art)?,
        };
        self.cuts.insert(band.card, (cut, bytes.clone()));
        Some(bytes)
    }

    /// Whether the picture of `card` cut so is being made away.
    fn asked(&self, card: CardId, cut: &Cut) -> bool {
        self.asked.iter().any(|(_, c, at)| *c == card && at == cut)
    }

    /// How long `band`'s picture takes to make: its card's last make, or
    /// another card's for as many pixels, at most [`OWED_MOST`].
    fn expected(&self, band: &Band) -> Duration {
        let make = match self.makes.get(&band.card) {
            Some(took) => *took,
            None => self.last.map_or(OWED_MOST, |(took, of)| {
                let px = pixels(&self.cut(band, self.drawn(band)));
                let n = took.as_nanos() * u128::from(px) / u128::from(of.max(1));
                Duration::from_nanos(u64::try_from(n).unwrap_or(u64::MAX))
            }),
        };
        make.min(OWED_MOST)
    }

    /// When `band`'s card, owed, has waited one make of its own since it
    /// was first owed, unless the maker has taken its picture cut as `band`
    /// shows it: its frame makes it.
    fn overdue(&self, band: &Band) -> Option<Duration> {
        let since = self.owed_since.get(&band.card)?;
        let cut = self.cut(band, self.drawn(band));
        (!self.asked(band.card, &cut)).then(|| *since + self.expected(band))
    }

    /// The first band on screen whose picture is owed, not being made nor
    /// made and waiting for its frame, and its rows.
    fn first_owed(&self) -> Option<(Band, u16)> {
        self.placed
            .iter()
            .filter(|(_, p)| *p == Placed::Owed)
            .map(|(b, _)| (*b, self.drawn(b)))
            .find(|(b, rows)| {
                let cut = self.cut(b, *rows);
                let made = self.cuts.get(&b.card).is_some_and(|(at, _)| *at == cut);
                !made && !self.asked(b.card, &cut)
            })
    }

    /// Whether `a`'s picture waits to be made: not made, nor being made.
    fn waits(&self, a: &Ahead) -> bool {
        a.made.is_none() && !self.asked(a.band.card, &self.cut(&a.band, self.drawn(&a.band)))
    }

    /// Whether the pictures made ahead hold [`MOST_BYTES`]: none more is
    /// made ahead until one is written.
    fn full(&self) -> bool {
        let held: usize = self
            .ahead
            .iter()
            .filter_map(|a| a.made.as_ref())
            .map(|(_, bytes)| bytes.len())
            .sum();
        held >= self.most_bytes
    }

    /// Gives `work`, for `card` cut so, a key.
    fn ask(&mut self, card: CardId, cut: Cut, work: Work) -> (u64, Work) {
        self.key += 1;
        self.asked.push((self.key, card, cut));
        (self.key, work)
    }

    /// The pictures the steps after `shown`'s write, for each card it
    /// draws: those made ahead for the same cut are kept, the rest go. A
    /// card no longer shown has no step to come, and a settled one none.
    fn queue(&mut self, shown: &[Band]) {
        let mut old = std::mem::take(&mut self.ahead);
        let mut next: Vec<Ahead> = Vec::new();
        for band in shown {
            for step in band.step.saturating_add(1)..=band.steps {
                let band = Band { step, ..*band };
                let cut = self.cut(&band, self.drawn(&band));
                let made = old
                    .iter_mut()
                    .filter(|a| a.band.card == band.card)
                    .find_map(|a| a.made.take_if(|(at, _)| *at == cut));
                next.push(Ahead {
                    band,
                    guess: false,
                    made,
                });
            }
        }
        // Cards not shown yet keep their guesses.
        old.retain(|a| a.guess && !shown.iter().any(|b| b.card == a.band.card));
        next.append(&mut old);
        next.sort_by_key(|a| a.band.step);
        self.ahead = next;
    }
}

/// The colour of entry `i` of the 256 past the 16 named ones.
fn indexed(i: u8) -> (u8, u8, u8) {
    if i >= 232 {
        let v = 8 + 10 * (i - 232);
        return (v, v, v);
    }
    let n = i - 16;
    let level = |l: u8| if l == 0 { 0 } else { 55 + 40 * l };
    (level(n / 36), level(n / 6 % 6), level(n % 6))
}

/// `img`, a card's rows drawn for its own cells, as the band's `rows` rows
/// at the terminal's cell: its left part where the band is narrower than
/// the card, stretched or shrunk to the cells, and as high as whole sixel
/// rows inside them. Without a known cell, the picture's own pixels. A
/// picture that fits already is given back as it is, not copied.
fn fit(img: Rgba, band: &Band, rows: u16, cell: Option<(u16, u16)>) -> Rgba {
    let card_cols = u32::from(band.card_cols.max(1));
    let cols = u32::from(band.cols).min(card_cols);
    let from_w = (img.width * cols).div_ceil(card_cols).min(img.width).max(1);
    let (to_w, to_h) = cell.map_or((from_w, img.height), |(w, h)| {
        (cols * u32::from(w), u32::from(rows) * u32::from(h))
    });
    let to_h = (to_h / SIXEL_ROW * SIXEL_ROW).max(SIXEL_ROW.min(to_h));
    let from_h = img.height.max(1);
    let full_h = cell.map_or(img.height, |(_, h)| u32::from(rows) * u32::from(h));
    if (from_w, to_w, full_h, to_h) == (img.width, img.width, img.height, img.height) {
        return img;
    }
    let mut data = Vec::with_capacity(to_w as usize * to_h as usize * 4);
    for y in 0..to_h {
        // Rows are taken by the cell they are in, so cutting the last sixel
        // row off takes no row from the ones above.
        let sy = scale(y, from_h, full_h).min(from_h - 1);
        for x in 0..to_w {
            let sx = scale(x, from_w, to_w);
            if img.width == 0 || img.height == 0 {
                data.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                data.extend_from_slice(&img.pixel(sx.min(img.width - 1), sy));
            }
        }
    }
    Rgba::new(to_w, to_h, data).unwrap_or(img)
}

/// `v * num / den`, rounded down.
fn scale(v: u32, num: u32, den: u32) -> u32 {
    let n = u64::from(v) * u64::from(num) / u64::from(den.max(1));
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The pixels a picture cut so holds.
fn pixels(cut: &Cut) -> u64 {
    let (w, h) = cut.5.unwrap_or((1, 1));
    u64::from(cut.2) * u64::from(cut.3) * u64::from(w) * u64::from(h)
}

/// Whether two bands' cells meet.
fn meet(a: &Band, b: &Band) -> bool {
    let span = |at: u16, n: u16| (u32::from(at), u32::from(at) + u32::from(n));
    let ((ay, ay2), (by, by2)) = (span(a.row, a.rows), span(b.row, b.rows));
    let ((ax, ax2), (bx, bx2)) = (span(a.col, a.cols), span(b.col, b.cols));
    ay < by2 && by < ay2 && ax < bx2 && bx < ax2
}

/// Whether `a` and `b` cover the same cells with the same rows of a card.
fn same_place(a: &Band, b: &Band) -> bool {
    (a.card, a.row, a.col, a.rows, a.cols, a.first)
        == (b.card, b.row, b.col, b.rows, b.cols, b.first)
}

/// `img` laid on `under`: every pixel opaque. In place: a copy as large as
/// the picture, made and dropped for each, is one more the allocator may
/// give back to the system and fault in again for the next.
fn opaque(mut img: Rgba, under: (u8, u8, u8)) -> Rgba {
    let (r, g, b) = under;
    for px in img.data.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        let mix = |c: u8, u: u8| {
            u8::try_from((u32::from(c) * a + u32::from(u) * (255 - a) + 127) / 255).unwrap_or(255)
        };
        px[0] = mix(px[0], r);
        px[1] = mix(px[1], g);
        px[2] = mix(px[2], b);
        px[3] = 255;
    }
    img
}

impl BandSink for Sixel {
    fn name(&self) -> &'static str {
        "sixel"
    }

    fn steps(&self) -> u8 {
        self.steps
    }

    fn page(&mut self, background: (u8, u8, u8)) {
        self.page = Some(background);
    }

    fn screen(&mut self, rows: u16, _cols: u16, cell: Option<(u16, u16)>) {
        self.rows = rows;
        if cell.is_some() {
            self.cell = cell;
        }
    }

    fn erased_by_text(&self) -> bool {
        true
    }

    /// Nothing goes ahead: a sixel is drawn where it is sent. A card drawn
    /// anew goes up again in the next draw. A card not on screen yet has
    /// its entrance's pictures made ahead, between frames (ADR-114), its
    /// place guessed: the whole card at its own size.
    fn prepare(&mut self, card: CardId, art: &mut dyn Art, _out: &mut Vec<u8>) {
        self.cuts.remove(&card);
        self.ahead.retain(|a| a.band.card != card);
        // What is being made was made of the card as it was.
        self.asked.retain(|(_, c, _)| *c != card);
        let mut shown = false;
        for (band, placed) in &mut self.placed {
            if band.card == card && *placed == Placed::Drawn {
                *placed = Placed::Stale;
            }
            shown |= band.card == card;
        }
        let moving = moving(art, card, self.steps);
        let Some((cols, rows)) = art.size(card).filter(|_| !shown && moving > 0) else {
            return;
        };
        let steps = moving.saturating_add(1);
        // The newest card first: older guesses go where there is no room.
        if self.ahead.len() + usize::from(steps) > MOST_AHEAD {
            self.ahead.retain(|a| !a.guess);
        }
        if self.ahead.len() + usize::from(steps) > MOST_AHEAD {
            return;
        }
        for step in 1..=steps {
            self.ahead.push(Ahead {
                band: Band {
                    card,
                    row: 0,
                    col: 0,
                    rows,
                    cols,
                    first: 0,
                    card_rows: rows,
                    card_cols: cols,
                    step,
                    steps,
                    surround: Colour::Default,
                },
                guess: true,
                made: None,
            });
        }
        self.ahead.sort_by_key(|a| a.band.step);
    }

    /// The first picture not made yet: a picture on screen owes first,
    /// then the next its card shows, or a later one. None but owed ones
    /// while the pictures made hold [`MOST_BYTES`]; none being made already.
    fn making(&self) -> Option<bool> {
        if self.first_owed().is_some() {
            return Some(true);
        }
        if self.full() {
            return None;
        }
        let at = self.ahead.iter().position(|a| self.waits(a))?;
        let card = self.ahead[at].band.card;
        Some(self.ahead.iter().position(|a| a.band.card == card) == Some(at))
    }

    fn ahead(&mut self, art: &mut dyn Art, ground: Colour) -> Option<(u64, Work)> {
        if let Some((band, rows)) = self.first_owed() {
            let Some((cut, work)) = self.work(&band, rows, art) else {
                // There is none to make: it shows as it would have.
                for (b, placed) in &mut self.placed {
                    if *b == band {
                        *placed = Placed::Drawn;
                    }
                }
                return None;
            };
            return Some(self.ask(band.card, cut, work));
        }
        if self.full() {
            return None;
        }
        let at = self.ahead.iter().position(|a| self.waits(a))?;
        if self.ahead[at].guess {
            self.ahead[at].band.surround = ground;
        }
        let band = self.ahead[at].band;
        let rows = self.drawn(&band);
        // A step where the colour under the card is not known shows the
        // settled card: there is none to make.
        let shows = band.step >= band.steps || self.under(&band).is_some();
        let Some((cut, work)) = (rows > 0 && band.cols > 0 && shows)
            .then(|| self.work(&band, rows, art))
            .flatten()
        else {
            self.ahead.remove(at);
            return None;
        };
        Some(self.ask(band.card, cut, work))
    }

    fn made(&mut self, key: u64, bytes: Option<Vec<u8>>) -> bool {
        let Some(at) = self.asked.iter().position(|(k, ..)| *k == key) else {
            // Made of a card drawn anew since, or after the screen went.
            return false;
        };
        let (_, card, cut) = self.asked.remove(at);
        let owed: Vec<usize> = (0..self.placed.len())
            .filter(|&i| {
                let (b, placed) = &self.placed[i];
                *placed == Placed::Owed && b.card == card && self.cut(b, self.drawn(b)) == cut
            })
            .collect();
        if !owed.is_empty() {
            let Some(bytes) = bytes else {
                // None can be made: it shows as it would have.
                for i in owed {
                    self.placed[i].1 = Placed::Drawn;
                }
                return false;
            };
            self.cuts.insert(card, (cut, bytes));
            return true;
        }
        let ahead = self.ahead.iter().position(|a| {
            a.band.card == card && a.made.is_none() && self.cut(&a.band, self.drawn(&a.band)) == cut
        });
        if let Some(i) = ahead {
            match bytes {
                Some(bytes) => self.ahead[i].made = Some((cut, bytes)),
                None => {
                    self.ahead.remove(i);
                }
            }
        }
        false
    }

    fn owing(&mut self, on: bool) {
        self.owing = on;
    }

    fn at(&mut self, now: Duration) {
        self.now = now;
    }

    fn took(&mut self, key: u64, make: Duration) {
        if let Some((_, card, cut)) = self.asked.iter().find(|(k, ..)| *k == key) {
            self.makes.insert(*card, make);
            self.last = Some((make, pixels(cut)));
        }
    }

    /// When an owed card has waited one make of its own for a picture the
    /// maker has not taken: that frame makes it.
    fn wake(&self, _tick: Duration) -> Option<Duration> {
        self.placed
            .iter()
            .filter(|(b, p)| {
                *p == Placed::Owed
                    && self
                        .cuts
                        .get(&b.card)
                        .is_none_or(|(at, _)| *at != self.cut(b, self.drawn(b)))
            })
            .filter_map(|(b, _)| self.overdue(b))
            .min()
    }

    fn owed(&self) -> Vec<CardId> {
        let mut out: Vec<CardId> = Vec::new();
        for (b, placed) in &self.placed {
            if *placed == Placed::Owed && !out.contains(&b.card) {
                out.push(b.card);
            }
        }
        out
    }

    fn wrote(&mut self) -> Vec<CardId> {
        std::mem::take(&mut self.wrote)
    }

    /// Each step writes a whole picture, as the reveal does, and a reveal's
    /// may be made in the frame that shows it.
    fn whole_late(&self) -> bool {
        true
    }

    fn cells(&self, _band: &Band, _row: u16) -> Option<(Colour, String)> {
        None
    }

    fn draw(&mut self, _prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        // What is on screen comes from this sink's own record: `prev` is
        // another sink's frame after a hand-over or a reset.
        let was = std::mem::take(&mut self.placed);
        // The encoder wrote again the cells of a band that left: a picture
        // still standing there lost them.
        let left: Vec<&Band> = was
            .iter()
            .map(|(b, _)| b)
            .filter(|b| !next.iter().any(|n| same_place(n, b)))
            .collect();
        let shown: Vec<Band> = next.iter().map(|b| self.shown(b)).collect();
        for &band in &shown {
            let kept = was.iter().any(|(b, p)| *b == band && *p == Placed::Drawn)
                && !left.iter().any(|gone| meet(gone, &band));
            let rows = self.drawn(&band);
            let mut placed = Placed::Drawn;
            if !kept && rows > 0 && band.cols > 0 {
                let owes = self.owing && self.overdue(&band).is_none_or(|t| t > self.now);
                match self.picture(&band, rows, art, owes) {
                    Some(bytes) => {
                        cup(out, band.row, band.col);
                        out.extend(bytes);
                        let cut = self.cut(&band, rows);
                        if self.written.insert(band.card, cut) != Some(cut) {
                            self.wrote.push(band.card);
                        }
                    }
                    // Its text goes now, its picture once made (ADR-144).
                    None if owes => placed = Placed::Owed,
                    None => {}
                }
            }
            self.placed.push((band, placed));
        }
        let owed = self.owed();
        self.owed_since.retain(|card, _| owed.contains(card));
        for card in owed {
            self.owed_since.entry(card).or_insert(self.now);
        }
        let cards: Vec<CardId> = next.iter().map(|b| b.card).collect();
        self.cuts.retain(|card, _| cards.contains(card));
        self.written.retain(|card, _| cards.contains(card));
        self.queue(&shown);
        let ahead = &self.ahead;
        self.makes
            .retain(|card, _| cards.contains(card) || ahead.iter().any(|a| a.band.card == *card));
    }

    /// The screen was cleared, and every sixel on it: all go up again.
    fn reset(&mut self, _out: &mut Vec<u8>) {
        self.placed.clear();
    }

    /// A sixel has no delete; the pictures go with the alternate screen.
    fn leave(&mut self, _out: &mut Vec<u8>) {
        self.placed.clear();
        self.cuts.clear();
        self.written.clear();
        self.ahead.clear();
        self.asked.clear();
        self.owed_since.clear();
        self.makes.clear();
    }
}

#[cfg(test)]
#[path = "sixel_tests.rs"]
mod tests;
