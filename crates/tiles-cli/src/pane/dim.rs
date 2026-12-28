//! The pane in a split its terminal dims (ADR-225). Ghostty lays its
//! background colour over a split while another one has the keyboard, the
//! pane's pictures and its last row included, so every contrast the design
//! holds falls: muted text that stands 6.5:1 on its card is shown at 3.9:1.
//! No program can turn that off.
//!
//! So while the pane is such a split it sends, for each colour, the one the
//! terminal shows as the design's (`tiles_term::dim`), and the design's own
//! again once it has the keyboard. It does so only where it knows all of
//! this: Tiles opened it as a split of Ghostty, which it says with
//! `--linked`, and the terminal said that the pane lost the keyboard (mode
//! 1004). Anywhere else, and where the card cannot be shown near its design
//! whatever is sent, the pane sends the design's colours as before.
//!
//! Only the bytes to the terminal change. The painter, the look and the
//! cache hold the design's colours, so a card copied or saved is the
//! design's.

use tiles_engine::color::Rgba;
use tiles_engine::tokens::Palette;
use tiles_engine::{Frame, Moment, Scene};
use tiles_term::detect::Terminal;
use tiles_term::dim::{self, Dim};

use super::App;

/// Names how much of a split without the keyboard the terminal still
/// shows, for a terminal set to another share than Ghostty's own 0.7:
/// Ghostty's `unfocused-split-opacity` as its config has it, or `off` (or
/// 1) where it dims no split, so the pane draws against none.
pub(super) const OPACITY: &str = "TILES_SPLIT_OPACITY";

/// A split its terminal dims while another has the keyboard: what the
/// pane knows of it before it asks the terminal anything.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Split {
    /// How much of the split still shows.
    opacity: f32,
}

impl Split {
    /// The split this pane is: one Tiles opened (`linked`) in Ghostty,
    /// dimmed to what `opacity` says ([`OPACITY`]'s value). `None` for a
    /// pane the user started, one in any other terminal, and one whose
    /// terminal is set to dim no split.
    pub(super) fn of(linked: bool, terminal: Terminal, opacity: Option<&str>) -> Option<Self> {
        if !linked || terminal != Terminal::Ghostty {
            return None;
        }
        dim::opacity(opacity).map(|opacity| Self { opacity })
    }

    /// The colour laid over the split: Ghostty's `unfocused-split-fill` is
    /// its background unless its config names another, so the terminal's
    /// answer where it gave one, else the page, which the pane fills its
    /// window with.
    fn fill(background: Option<[u8; 3]>, palette: &Palette) -> [u8; 3] {
        background.unwrap_or_else(|| rgb(palette.page()))
    }

    /// What to draw against for cards in `palette`'s colours, or `None`
    /// where its card cannot be shown near its design: a light card under
    /// a dark background.
    pub(super) fn dim(self, background: Option<[u8; 3]>, palette: &Palette) -> Option<Dim> {
        Dim::of(
            Self::fill(background, palette),
            self.opacity,
            rgb(palette.card),
        )
    }

    /// The trace's line about it.
    pub(super) fn traced(self, background: Option<[u8; 3]>, palette: &Palette) -> String {
        let [r, g, b] = Self::fill(background, palette);
        format!(
            "opacity={} fill={r:02x}{g:02x}{b:02x} from={} draws={}",
            self.opacity,
            if background.is_some() {
                "terminal"
            } else {
                "page"
            },
            if self.dim(background, palette).is_some() {
                "yes"
            } else {
                "no"
            },
        )
    }
}

fn rgb(c: Rgba) -> [u8; 3] {
    [c.r, c.g, c.b]
}

impl App<'_> {
    /// What the terminal lays over the pane now: its dim, while the
    /// terminal has said that the pane is without the keyboard.
    pub(super) fn dimmed(&self) -> Option<&Dim> {
        self.dim.as_ref().filter(|_| self.focus == Some(false))
    }

    /// The colour to send for `colour` of the theme: itself, or under the
    /// dim the one that is shown as it.
    pub(super) fn sent(&self, colour: Rgba) -> [u8; 3] {
        let colour = rgb(colour);
        self.dimmed().map_or(colour, |dim| dim.send(colour))
    }

    /// `scene`'s picture as the pane sends it: the engine's, or under the
    /// dim the one that is shown as it.
    pub(super) fn frame(&self, scene: &Scene) -> Result<Frame, String> {
        let mut frame = self
            .engine()
            .frame_at(scene, self.look.scale, Moment::FINAL)
            .map_err(|e| e.to_string())?;
        if let Some(dim) = self.dimmed() {
            dim.correct(&mut frame.rgba);
        }
        Ok(frame)
    }
}
