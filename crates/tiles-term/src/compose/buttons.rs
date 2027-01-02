//! The Copy and Download buttons over a card in the chat (ADR-247): one
//! pill in the card plate's top-right corner, Copy, a separator, then
//! Download, shown while the pointer is over the card, where the hover
//! bubble shows ([`super::bubble`], ADR-173).
//!
//! The pill is one picture, a layer of the frame, as the bubble is:
//! [`Layer::draw`] writes it in the frame's own synchronized update, after
//! the bubble, and takes it away in the write of the first frame that no
//! longer shows the band it was laid out for. [`lay`] puts it inside the
//! card's plate, from the plate's place on the card's picture, with pixel
//! offsets into its first cell, and says which cells each button takes
//! for a click: only cells of the band, never the screen's last column
//! (Pi's scrollbar), only on a settled card whose top row is shown.
//!
//! The bytes are kitty graphics only, as the bubble's: a placement at a
//! cell with pixel offsets, above the bubble (`z`), the cursor left where
//! it was (`C=1`); removed with `d=i`.

use std::sync::Arc;

use super::types::Band;
use crate::kitty;

/// The pill's image id. Even, below the placeholder sink's first, beside
/// the bubble's.
pub const ID: u32 = 0x004f_ff08;

/// Above the bubble.
pub const Z: i32 = super::bubble::Z + 1;

/// CSS pixels from the pill's edge to its first and last target.
pub const PAD: f32 = 2.0;
/// One button's target, square, in CSS pixels.
pub const TARGET: f32 = 24.0;
/// CSS pixels between two targets; the separator stands in its middle.
pub const GAP: f32 = 4.0;
/// CSS pixels from the pill's right edge to the card plate's.
pub const INSET_RIGHT: f32 = 8.0;
/// CSS pixels from the card plate's top to the pill's.
pub const INSET_TOP: f32 = 4.0;
/// CSS pixels of picture round the pill, for its shadow.
pub const MARGIN: f32 = 2.0;
/// The separator's height in CSS pixels.
pub const SEPARATOR: f32 = 12.0;

/// A button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// Puts the card's picture on the clipboard (`tiles copy`).
    Copy,
    /// Saves the card's picture to Downloads (`tiles save`).
    Save,
}

/// How a button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    /// As at first.
    Ready,
    /// Pressed; its action runs.
    Pressed,
    /// Its action was done.
    Done,
    /// Its action failed.
    Failed,
}

/// A box in device pixels: left, top, right, bottom, the right and bottom
/// edges outside it.
pub type Px = (i64, i64, i64, i64);

/// The pill's height in CSS pixels on cells `cell_h` CSS pixels tall: two
/// cells less 10, from 22 to 28, so it always fits in two rows.
#[must_use]
pub fn pill_height(cell_h: f32) -> f32 {
    (2.0 * cell_h - 10.0).clamp(22.0, 28.0)
}

/// The pill's width in CSS pixels holding `n` buttons: padding, each
/// target, a gap between two, padding.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn pill_width(n: usize) -> f32 {
    2.0 * PAD + n as f32 * TARGET + (n.saturating_sub(1)) as f32 * GAP
}

/// The pill's picture, wherever it stands: its size, the pill inside it,
/// each button's target and the separator, in the picture's own device
/// pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Geometry {
    /// The picture's width: the pill and [`MARGIN`] each side.
    pub width: u32,
    /// The picture's height.
    pub height: u32,
    /// The pill.
    pub pill: Px,
    /// Each button's target, left to right.
    pub boxes: Vec<(Button, Px)>,
    /// The separator, one device pixel wide, between two targets.
    pub separator: Option<Px>,
}

/// The pill's picture for `buttons`, left to right, at device `scale` on
/// cells `cell` device pixels, width first.
#[must_use]
#[allow(clippy::many_single_char_names)]
pub fn geometry(buttons: &[Button], cell: (u16, u16), scale: f32) -> Geometry {
    #[allow(clippy::cast_precision_loss)]
    #[allow(clippy::cast_possible_truncation)]
    let s = |v: f32| (v * scale).round() as i64;
    let m = s(MARGIN);
    let h = s(pill_height(f32::from(cell.1) / scale));
    let w = s(pill_width(buttons.len()));
    let pill = (m, m, m + w, m + h);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let width = (w + 2 * m) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let height = (h + 2 * m) as u32;
    let t = s(TARGET);
    let pad = s(PAD);
    let gap = s(GAP);
    let top = m + (h - t) / 2;
    #[allow(clippy::cast_possible_wrap)]
    let boxes = buttons
        .iter()
        .enumerate()
        .map(|(i, button)| {
            let left = m + pad + i as i64 * (t + gap);
            (*button, (left, top, left + t, top + t))
        })
        .collect();
    let separator = (buttons.len() >= 2).then(|| {
        let x = m + pad + t + gap / 2;
        let sh = s(SEPARATOR);
        let top = m + (h - sh) / 2;
        (x, top, x + 1, top + sh)
    });
    Geometry {
        width,
        height,
        pill,
        boxes,
        separator,
    }
}

/// The screen cells one button takes for a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// Which.
    pub button: Button,
    /// Its left column on screen, from 0.
    pub col: u16,
    /// Its top row on screen, from 0.
    pub row: u16,
    /// The columns it takes.
    pub cols: u16,
    /// The rows it takes.
    pub rows: u16,
}

impl Target {
    /// Whether screen cell (`col`, `row`) is one of its.
    #[must_use]
    pub fn contains(&self, col: u16, row: u16) -> bool {
        let (col, row) = (u32::from(col), u32::from(row));
        let (c, r) = (u32::from(self.col), u32::from(self.row));
        c <= col && col < c + u32::from(self.cols) && r <= row && row < r + u32::from(self.rows)
    }
}

/// The pill laid out over a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Laid {
    /// The screen column of the cell its picture starts in, from 0.
    pub col: u16,
    /// The screen row of that cell, from 0.
    pub row: u16,
    /// Pixels into that cell from its left, below a cell's width.
    pub x_px: u16,
    /// Pixels into that cell from its top, below a cell's height.
    pub y_px: u16,
    /// The picture.
    pub geometry: Geometry,
    /// The pill on screen, in device pixels from the screen's top left.
    pub pill: Px,
    /// Each button's cells, left to right.
    pub targets: Vec<Target>,
}

/// The pill for `buttons` over `band`, on a screen `screen_cols` wide with
/// cells `cell` device pixels at device `scale`, where the card's plate is
/// `plate` on the card's picture (device pixels from its top left): its
/// right edge [`INSET_RIGHT`] inside the plate's, its top [`INSET_TOP`]
/// below the plate's. The picture moves left to end a column short of the
/// screen's last where it would reach it. Each button takes the columns
/// the pill covers at least half of that are nearer its target's middle
/// than another's, in the rows the pill covers at least half of. None
/// where the band has not settled, its top row is not shown (`first > 0`),
/// no button is offered, or the pill would start left of the plate or pass
/// the band's last row.
#[must_use]
#[allow(clippy::many_single_char_names)]
pub fn lay(
    band: &Band,
    screen_cols: u16,
    cell: (u16, u16),
    scale: f32,
    plate: Px,
    buttons: &[Button],
) -> Option<Laid> {
    if band.step < band.steps || band.first != 0 || buttons.is_empty() {
        return None;
    }
    let g = geometry(buttons, cell, scale);
    #[allow(clippy::cast_possible_truncation)]
    let s = |v: f32| (v * scale).round() as i64;
    let m = s(MARGIN);
    let (cw, ch) = (i64::from(cell.0.max(1)), i64::from(cell.1.max(1)));
    let w = g.pill.2 - g.pill.0;
    let h = g.pill.3 - g.pill.1;
    let ox = i64::from(band.col) * cw;
    let oy = i64::from(band.row) * ch;
    let right = ox + plate.2 - s(INSET_RIGHT);
    let top = oy + plate.1 + s(INSET_TOP);
    let mut x = right - w - m;
    let y = top - m;
    let band_end = i64::from(band.col) + i64::from(band.cols);
    let screen_end = i64::from(screen_cols).saturating_sub(1);
    let limit = band_end.min(screen_end) * cw;
    let width = i64::from(g.width);
    let height = i64::from(g.height);
    if x + width > limit {
        x = limit - width;
    }
    if x + m < ox + plate.0 || x < ox || y < oy || y + height > oy + i64::from(band.rows) * ch {
        return None;
    }
    let col = u16::try_from(x / cw).ok()?;
    let x_px = u16::try_from(x % cw).ok()?;
    let row = u16::try_from(y / ch).ok()?;
    let y_px = u16::try_from(y % ch).ok()?;
    let pill = (x + m, y + m, x + m + w, y + m + h);
    let first_col = pill.0 / cw;
    let last_col = (pill.2 - 1) / cw;
    let mut got: Vec<(Option<u16>, u16)> = vec![(None, 0); g.boxes.len()];
    for c in first_col..=last_col {
        let overlap = ((c + 1) * cw).min(pill.2) - (c * cw).max(pill.0);
        if overlap * 2 < cw {
            continue;
        }
        let middle = c * cw + cw / 2;
        let mut best = 0;
        let mut best_dist = i64::MAX;
        for (i, (_, (left, _, right, _))) in g.boxes.iter().enumerate() {
            let target_middle = (left + x + right + x) / 2;
            let dist = (target_middle - middle).abs();
            if dist < best_dist {
                best_dist = dist;
                best = i;
            }
        }
        let entry = &mut got[best];
        if entry.0.is_none() {
            entry.0 = u16::try_from(c).ok();
        }
        entry.1 = entry.1.saturating_add(1);
    }
    let covered: Vec<i64> = (pill.1 / ch..=(pill.3 - 1) / ch)
        .filter(|r| (((r + 1) * ch).min(pill.3) - (r * ch).max(pill.1)) * 2 >= ch)
        .collect();
    let target_row = covered.first().and_then(|&r| u16::try_from(r).ok());
    let rows = u16::try_from(covered.len()).ok()?;
    let targets = g
        .boxes
        .iter()
        .zip(got)
        .filter_map(|((button, _), (first, cols))| {
            Some(Target {
                button: *button,
                col: first?,
                row: target_row?,
                cols,
                rows,
            })
        })
        .collect();
    Some(Laid {
        col,
        row,
        x_px,
        y_px,
        geometry: g,
        pill,
        targets,
    })
}

/// The pill to show over one card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buttons {
    /// The band it was laid out for: it shows only while a frame shows
    /// that very band, settled.
    pub band: Band,
    /// Where it stands and what each button takes.
    pub laid: Laid,
    /// Its pixels, [`Geometry::width`] by [`Geometry::height`], RGBA row
    /// by row, zlib-compressed (kitty's `o=z`).
    pub zlib: Arc<Vec<u8>>,
}

/// The pill wanted and the one on screen. Pure.
#[derive(Debug, Default)]
pub struct Layer {
    want: Option<Buttons>,
    placed: Option<Buttons>,
}

impl Layer {
    /// Wants `buttons` shown, or none: `true` when that changes what a
    /// frame writes.
    pub fn want(&mut self, buttons: Option<Buttons>) -> bool {
        if buttons == self.want {
            return false;
        }
        self.want = buttons;
        self.owes()
    }

    /// Whether a frame owes the terminal a change of the pill.
    #[must_use]
    pub fn owes(&self) -> bool {
        self.want != self.placed
    }

    /// The pill on screen.
    #[must_use]
    pub fn shown(&self) -> Option<&Buttons> {
        self.placed.as_ref()
    }

    /// Whether a pill is wanted or on screen: neither once a whole repaint
    /// cleared it.
    #[must_use]
    pub fn any(&self) -> bool {
        self.want.is_some() || self.placed.is_some()
    }

    /// Writes the pill's change for a frame that shows `bands`: the one
    /// wanted, placed at its cell, where its band is in `bands` and
    /// settled; the one placed and no longer wanted, or whose band is
    /// gone, taken away.
    pub fn draw(&mut self, bands: &[Band], out: &mut Vec<u8>) {
        if let Some(b) = &self.want
            && (b.band.step < b.band.steps || !bands.contains(&b.band))
        {
            self.want = None;
        }
        if !self.owes() {
            return;
        }
        let old = self.placed.take();
        if let Some(b) = &self.want {
            out.extend_from_slice(
                format!("\x1b[{};{}H", b.laid.row + 1, b.laid.col + 1).as_bytes(),
            );
            out.extend(kitty::show_rgba_zlib(
                ID,
                b.laid.geometry.width,
                b.laid.geometry.height,
                &b.zlib,
                kitty::Placement {
                    placement: 1,
                    x_px: b.laid.x_px,
                    y_px: b.laid.y_px,
                    z: Z,
                },
            ));
            self.placed = Some(b.clone());
        } else if old.is_some() {
            out.extend(kitty::unplace(ID));
        }
    }

    /// The screen was cleared for a whole repaint: none stands, and none is
    /// placed again until asked.
    pub fn cleared(&mut self, out: &mut Vec<u8>) {
        self.want = None;
        if self.placed.take().is_some() {
            out.extend(kitty::unplace(ID));
        }
    }

    /// The terminal is given back: the pill goes.
    pub fn leave(&mut self, out: &mut Vec<u8>) {
        self.cleared(out);
    }
}

#[cfg(test)]
#[path = "buttons_tests.rs"]
mod tests;
