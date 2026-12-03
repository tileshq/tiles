//! Cards as placeholder cells with a fade of their own: Ghostty.
//!
//! Ghostty does not play kitty's animation, and a step made of another
//! picture's cells costs about 14 KB, too much for 60 a second. Here the
//! card goes up once, settled, and a veil lies over it: a tiny picture of the
//! page's colour, scaled over the card's cells in a layer above, clearer at
//! each step and taken away at the last. The veil's pictures go up once for
//! each page colour; a step is one placed and one taken away.
//!
//! The veil is its own rectangle on the screen, so a card that moves while
//! it fades moves its veil in the same update.

use super::placeholder::Placeholder;
use super::veil_alphas::{BLEND, Pace, opacity, steps};
use super::{Ids, cup};
use crate::compose::facts::Facts;
use crate::compose::fade::{self, Op, Veil};
use crate::compose::types::{Art, Band, BandSink, CardId, Colour};
use crate::kitty;

/// The layer: over the text, so over the card's cells too.
const Z: i32 = 1;
/// Page colours whose veils are kept. An agent that changes its page at
/// every block gets no fade past these.
const COLOURS: usize = 8;
/// First image id of the veils, past every one the cards' own sink takes.
const FIRST_IMAGE: u32 = 0x60_0000;
/// Last one before they wrap.
const LAST_IMAGE: u32 = 0x7f_fffe;

/// A veil's picture and the colour it is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Painted {
    image: u32,
    rgb: (u8, u8, u8),
}

/// The fading placeholder sink.
pub struct Veiled {
    cards: Placeholder,
    /// How the entrance goes; `None` for none.
    pace: Option<Pace>,
    facts: Facts,
    ids: Ids,
    /// The veils' pictures of each page colour, step 1 first.
    colours: Vec<((u8, u8, u8), Vec<u32>)>,
    /// The veils on the screen, and the picture each is.
    veils: Vec<(Veil, Painted)>,
}

impl Veiled {
    /// A sink whose cards fade in at `pace`, `None` for none, on the page
    /// `facts` tells of.
    #[must_use]
    pub fn new(pace: Option<Pace>, facts: &Facts) -> Self {
        Self {
            cards: Placeholder::new(false, 0),
            pace,
            facts: facts.clone(),
            ids: Ids::new(FIRST_IMAGE, FIRST_IMAGE, LAST_IMAGE),
            colours: Vec::new(),
            veils: Vec::new(),
        }
    }

    /// The colour `surround` is drawn in, when it is known.
    fn behind(&self, surround: Colour) -> Option<(u8, u8, u8)> {
        match surround {
            Colour::Rgb(r, g, b) => Some((r, g, b)),
            Colour::Default => self.facts.colours[1],
            Colour::Idx(n) => self
                .facts
                .palette
                .iter()
                .find(|(k, _)| *k == n)
                .map(|(_, rgb)| *rgb)
                .or_else(|| cube(n)),
        }
    }

    /// The picture of step `step` in `rgb`, its colour's pictures sent
    /// first when the terminal does not hold them.
    fn image(&mut self, rgb: (u8, u8, u8), step: u8, out: &mut Vec<u8>) -> Option<u32> {
        if !self.colours.iter().any(|(c, _)| *c == rgb) {
            if self.colours.len() >= COLOURS {
                return None;
            }
            let pace = self.pace?;
            let images = (1..=steps(pace))
                .map(|n| {
                    let image = self.ids.take();
                    // Placed as it is sent, then its placement alone is
                    // taken away: nothing shows in between, for this is all
                    // inside the frame's update.
                    out.extend(kitty::fill(
                        image,
                        fade::pixel(rgb, opacity(BLEND, pace, rgb, n)),
                        1,
                        1,
                        Z,
                    ));
                    out.extend(kitty::delete_placement(image, 1));
                    image
                })
                .collect();
            self.colours.push((rgb, images));
        }
        let (_, images) = self.colours.iter().find(|(c, _)| *c == rgb)?;
        images.get(usize::from(step).checked_sub(1)?).copied()
    }

    /// The bands of `next` that get a veil, each with its colour: one a
    /// card, its highest copy that fades, on a page of a known colour, over a
    /// card that has a picture.
    fn fading(&self, next: &[Band]) -> Vec<(Band, (u8, u8, u8))> {
        let mut out: Vec<(Band, (u8, u8, u8))> = Vec::new();
        for band in next
            .iter()
            .filter(|b| self.pace.is_some() && Veil::of(b).is_some())
        {
            let seen = out.iter().any(|(b, _)| b.card == band.card);
            if seen || self.cards.cells(band, 0).is_none() {
                continue;
            }
            if let Some(rgb) = self.behind(band.surround) {
                out.push((*band, rgb));
            }
        }
        out
    }

    /// Deletes every veil's picture.
    fn drop_veils(&mut self, out: &mut Vec<u8>) {
        for (veil, painted) in std::mem::take(&mut self.veils) {
            out.extend(kitty::delete_placement(painted.image, veil.card));
        }
        for (_, images) in self.colours.drain(..) {
            for image in images {
                out.extend(kitty::delete(image));
            }
        }
    }
}

/// The 256 colours past the named 16, the same in every terminal.
fn cube(n: u8) -> Option<(u8, u8, u8)> {
    let n = n.checked_sub(16)?;
    if let Some(grey) = n.checked_sub(216) {
        let v = 8 + 10 * grey;
        return Some((v, v, v));
    }
    let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
    Some((level(n / 36), level(n / 6 % 6), level(n % 6)))
}

impl BandSink for Veiled {
    fn name(&self) -> &'static str {
        "placeholder-veil"
    }

    fn steps(&self) -> u8 {
        self.pace.map_or(0, steps)
    }

    fn page(&mut self, background: (u8, u8, u8)) {
        self.facts.colours[1] = Some(background);
    }

    fn fades(&self) -> bool {
        self.pace.is_some()
    }

    fn prepare(&mut self, card: CardId, art: &mut dyn Art, out: &mut Vec<u8>) {
        self.cards.prepare(card, art, out);
    }

    fn cells(&self, band: &Band, row: u16) -> Option<(Colour, String)> {
        self.cards.cells(band, row)
    }

    fn draw(&mut self, prev: &[Band], next: &[Band], art: &mut dyn Art, out: &mut Vec<u8>) {
        self.cards.draw(prev, next, art, out);
        let fading = self.fading(next);
        // A veil whose page changed colour under it is another picture.
        let (same, recoloured): (Vec<_>, Vec<_>) = std::mem::take(&mut self.veils)
            .into_iter()
            .partition(|(veil, was)| {
                !fading
                    .iter()
                    .any(|(b, rgb)| b.card == veil.card && was.rgb != *rgb)
            });
        let shown: Vec<Veil> = same.iter().map(|(veil, _)| *veil).collect();
        let bands: Vec<Band> = fading.iter().map(|(b, _)| *b).collect();
        let (ops, _) = fade::plan(&shown, &bands);
        let mut now = same.clone();
        for op in ops {
            match op {
                Op::Place(veil) => {
                    let rgb = fading.iter().find(|(b, _)| b.card == veil.card);
                    let Some((_, rgb)) = rgb else { continue };
                    let Some(image) = self.image(*rgb, veil.step, out) else {
                        continue;
                    };
                    cup(out, veil.row, veil.col);
                    let (cols, rows) = (veil.cols, veil.rows);
                    out.extend(kitty::place(image, veil.card, cols, rows, Z, Some(MIDDLE)));
                    now.retain(|(v, _)| v.card != veil.card || v.step != veil.step);
                    now.push((veil, Painted { image, rgb: *rgb }));
                }
                Op::Take(veil) => {
                    if let Some(at) = now.iter().position(|(v, _)| *v == veil) {
                        let (_, was) = now.remove(at);
                        out.extend(kitty::delete_placement(was.image, veil.card));
                    }
                }
            }
        }
        for (veil, was) in recoloured {
            out.extend(kitty::delete_placement(was.image, veil.card));
        }
        self.veils = now;
    }

    /// Whether a cleared screen keeps placements and pictures differs by
    /// terminal: all go, and the next draw sends them again.
    fn reset(&mut self, out: &mut Vec<u8>) {
        self.drop_veils(out);
        self.cards.reset(out);
    }

    fn leave(&mut self, out: &mut Vec<u8>) {
        self.drop_veils(out);
        self.cards.leave(out);
    }
}

/// The middle pixel of the three by three [`kitty::fill`] sends: its
/// neighbours are its own colour, so its edges do not fade when scaled.
const MIDDLE: kitty::Crop = kitty::Crop {
    x: 1,
    y: 1,
    w: 1,
    h: 1,
};

#[cfg(test)]
#[path = "veil_tests.rs"]
mod tests;
