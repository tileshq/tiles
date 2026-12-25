//! The painter's part of a card that answers the pointer (ADR-173), on the
//! placeholder route: where each settled card stands, the hover readout
//! placed over a card as two pictures above its cells, and a card's picture
//! sent again under its image id when a legend click hides or shows a
//! series.
//!
//! The readout goes as soon as anything may have moved what is under it:
//! a frame of the harness's that writes any of the card's rows, the card
//! moving or leaving the screen, a switch of screen, a resize, or the card
//! drawn again in another theme. Nothing here writes while the harness's
//! stream is inside a sequence.

use tiles_term::detect::Route;
use tiles_term::kitty;

use super::{Copy, Painter, Pictures, cup};

/// The image ids of the readout's two pictures, the ring and the tooltip,
/// in two pairs used in turn so the new readout is placed before the old
/// one goes. Even, so never a card's ([`kitty::CardImages`]), and below
/// the painter's own ([`super::FIRST_IMAGE`]).
pub(crate) const OVER_IMAGES: [[u32; 2]; 2] = [[0x4f_ff00, 0x4f_ff02], [0x4f_ff04, 0x4f_ff06]];

/// The stacking order of the readout: above the card's placeholder cells.
const OVER_Z: i32 = 2;

/// The readout on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Over {
    /// The card it is over.
    id: String,
    /// The card's copy it was placed over.
    copy: Copy,
    /// Its pictures' image ids.
    images: [u32; 2],
}

/// Where a settled card stands on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// The screen row its first shown row is on.
    pub row: u16,
    /// Its first column.
    pub col: u16,
    /// Its first row shown, from 0.
    pub first: u16,
    /// How many of its rows show.
    pub rows: u16,
    /// How many of its columns show.
    pub cols: u16,
}

impl Standing {
    /// The card's cell under screen cell (`row`, `col`): column and row
    /// from 0.
    #[must_use]
    pub fn cell(&self, row: u16, col: u16) -> Option<(u16, u16)> {
        let inside = (self.row..self.row + self.rows).contains(&row)
            && (self.col..self.col + self.cols).contains(&col);
        inside.then(|| (col - self.col, row - self.row + self.first))
    }
}

/// One picture of the readout, in the card picture's pixels.
#[derive(Debug, Clone, Copy)]
pub struct Piece<'a> {
    /// Left edge.
    pub x: i64,
    /// Top edge.
    pub y: i64,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// RGBA, zlib-compressed.
    pub zlib: &'a [u8],
}

impl<P: Pictures> Painter<P> {
    /// Each card on screen that has settled, on the placeholder route:
    /// placed in its block, its entrance over or dropped.
    #[must_use]
    pub fn standing(&self) -> Vec<(String, Standing)> {
        if self.route != Route::KittyPlaceholders || self.broken {
            return Vec::new();
        }
        let mut out: Vec<(String, Standing)> = self
            .visible
            .iter()
            .filter(|(id, _)| {
                self.shown.contains(*id) && !self.early.contains_key(*id) && !self.playing(id)
            })
            .map(|(id, (c, width))| {
                (
                    id.clone(),
                    Standing {
                        row: c.y,
                        col: c.col,
                        first: c.lo - 1,
                        rows: c.hi - c.lo + 1,
                        cols: *width,
                    },
                )
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Whether the harness asked for mouse reports in the SGR encoding
    /// (mode 1006), the only one the wrapper reads.
    #[must_use]
    pub fn sgr_mouse(&self) -> bool {
        let screen = self.parser.screen();
        screen.mouse_protocol_mode() != vt100::MouseProtocolMode::None
            && screen.mouse_protocol_encoding() == vt100::MouseProtocolEncoding::Sgr
    }

    /// The card the readout is over, if one is.
    #[must_use]
    pub fn over_card(&self) -> Option<&str> {
        self.over.as_ref().map(|o| o.id.as_str())
    }

    /// Places `pieces`, the hover readout over settled card `id`, each
    /// picture at its place on the card, whose cells are `cell_px` of the
    /// picture's pixels, above the card's cells; then takes away the
    /// readout shown before. Nothing is written while the harness's stream
    /// is inside a sequence, or when a piece would not fall wholly on the
    /// card's cells on screen: then only the old readout goes.
    pub fn place_over(&mut self, id: &str, pieces: &[Piece<'_>], cell_px: (f64, f64)) -> Vec<u8> {
        if !self.tracker.ground() {
            return Vec::new();
        }
        let standing = self.standing().into_iter().find(|(c, _)| c == id);
        let images = match &self.over {
            Some(o) if o.images == OVER_IMAGES[0] => OVER_IMAGES[1],
            _ => OVER_IMAGES[0],
        };
        let mut body = Vec::new();
        let placed = standing.and_then(|(_, s)| {
            for (piece, image) in pieces.iter().zip(images) {
                body.extend(Self::piece_bytes(&s, piece, image, cell_px)?);
            }
            let copy = self.visible.get(id)?.0;
            Some(Over {
                id: id.to_string(),
                copy,
                images,
            })
        });
        if placed.is_none() {
            body.clear();
        }
        if let Some(o) = &placed {
            // Ids placed again: their data, sent anew, is not freed later.
            for image in o.images {
                self.unfreed.remove(&image);
            }
        }
        let old = std::mem::replace(&mut self.over, placed);
        if let Some(old) = old {
            for image in old.images {
                self.delete_image(&mut body, image);
            }
        }
        if let Some(o) = &self.over {
            let bytes = body.len();
            let card = o.id.clone();
            self.note(|| format!("{card} hover readout placed, {bytes} bytes"));
        }
        self.wrapped(body)
    }

    /// Takes the hover readout away, if one is shown. Nothing is written
    /// while the harness's stream is inside a sequence: the readout stays
    /// until asked again.
    pub fn clear_over(&mut self) -> Vec<u8> {
        if !self.tracker.ground() {
            return Vec::new();
        }
        let mut body = Vec::new();
        self.drop_over(&mut body);
        self.wrapped(body)
    }

    /// Sends settled card `id`'s picture again as `png` under its image id,
    /// with its virtual placement, so every placeholder copy of it shows
    /// the new picture in the same cells; the hover readout goes first.
    /// Nothing is written while the harness's stream is inside a sequence,
    /// and `false` says so.
    pub fn resend(&mut self, id: &str, png: &[u8]) -> (Vec<u8>, bool) {
        if !self.tracker.ground() || !self.standing().iter().any(|(c, _)| c == id) {
            return (Vec::new(), false);
        }
        let Some(card) = self.pictures.card(id) else {
            return (Vec::new(), false);
        };
        let mut body = Vec::new();
        self.drop_over(&mut body);
        body.extend(kitty::virtual_png(
            self.cards.id(id),
            png,
            card.cols,
            card.rows,
        ));
        let bytes = body.len();
        self.note(|| format!("{id} sent again for its legend, {bytes} bytes"));
        (self.wrapped(body), true)
    }

    /// Cards drawn again under their id ([`Painter::swap`]) since the last
    /// call: a theme switch, which a surface over them starts again from.
    pub fn take_swapped(&mut self) -> Vec<String> {
        std::mem::take(&mut self.swapped)
    }

    /// The readout's deletes into `out`, if one is shown.
    pub(super) fn drop_over(&mut self, out: &mut Vec<u8>) {
        if let Some(o) = self.over.take() {
            for image in o.images {
                self.delete_image(out, image);
            }
            let id = o.id;
            self.note(|| format!("{id} hover readout taken away"));
        }
    }

    /// At the end of a paint: the readout goes when a row of its card was
    /// written (`touched`), or its card moved or left the screen.
    pub(super) fn check_over(&mut self, out: &mut Vec<u8>, touched: bool) {
        if self.over.is_none() {
            return;
        }
        let stays = self
            .over
            .as_ref()
            .is_some_and(|o| !touched && self.visible.get(&o.id).map(|v| v.0) == Some(o.copy));
        if !stays {
            self.drop_over(out);
        }
    }

    /// The rows the harness wrote since the last paint, taken: whether
    /// any is a row of the card the readout is over.
    pub(super) fn take_written(&mut self) -> bool {
        let under = self
            .over
            .as_ref()
            .map_or(0..0, |o| o.copy.y..o.copy.y + (o.copy.hi - o.copy.lo + 1));
        let mut touched = false;
        for y in std::mem::take(&mut self.written) {
            touched |= under.contains(&y);
            self.painted.remove(&y);
        }
        touched
    }

    /// `body` in a synchronized update unless the harness holds one, with
    /// the harness's cursor put back; nothing when `body` is empty.
    fn wrapped(&self, body: Vec<u8>) -> Vec<u8> {
        if body.is_empty() {
            return body;
        }
        let sync = !self.tracker.harness_sync;
        let mut out = Vec::with_capacity(body.len() + 32);
        if sync {
            out.extend_from_slice(b"\x1b[?2026h");
        }
        out.extend(body);
        let screen = self.parser.screen();
        let (y, x) = screen.cursor_position();
        cup(&mut out, y, x.min(screen.size().1.saturating_sub(1)));
        if sync {
            out.extend_from_slice(b"\x1b[?2026l");
        }
        out
    }

    /// The bytes that place `piece` as image `image` over card `s`, or
    /// `None` when it would not fall wholly on the card's cells on screen.
    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    // Card coordinates are far below 2^24.
    fn piece_bytes(
        s: &Standing,
        piece: &Piece<'_>,
        image: u32,
        (cw, ch): (f64, f64),
    ) -> Option<Vec<u8>> {
        if cw < 1.0 || ch < 1.0 {
            return None;
        }
        let (x, y) = (piece.x as f64, piece.y as f64);
        let col = (x / cw).floor();
        let row = (y / ch).floor();
        let last_col = ((x + f64::from(piece.width)) / cw).ceil();
        let last_row = ((y + f64::from(piece.height)) / ch).ceil();
        let first = f64::from(s.first);
        if x < 0.0
            || y < 0.0
            || row < first
            || last_row > first + f64::from(s.rows)
            || last_col > f64::from(s.cols)
        {
            return None;
        }
        let x_px = u16::try_from((x - col * cw).floor() as i64).ok()?;
        let y_px = u16::try_from((y - row * ch).floor() as i64).ok()?;
        let screen_row = u16::try_from(row as i64 - i64::from(s.first)).ok()? + s.row;
        let screen_col = u16::try_from(col as i64).ok()? + s.col;
        let mut out = Vec::new();
        cup(&mut out, screen_row, screen_col);
        out.extend(kitty::show_rgba_zlib(
            image,
            piece.width,
            piece.height,
            piece.zlib,
            kitty::Placement {
                placement: 1,
                x_px,
                y_px,
                z: OVER_Z,
            },
        ));
        Some(out)
    }
}
