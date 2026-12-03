//! The entrance as a fade: the page's colour over the card, thinner with
//! each step, where the terminal does not animate a picture by itself. The
//! card's picture is sent once and stays; what changes is which of
//! [`STEPS`] 1 by 1 pictures of the page, scaled over the card's cells, lies
//! on it. Pure: a clock and bands in, what to place and take out.
//!
//! A step is what the clock says and never the one after the last drawn: a
//! late frame skips ahead, and the fade ends on time.

use std::time::Duration;

use super::types::{Band, CardId};

/// How long the fade lasts, reveal to settled card.
pub const LASTS: Duration = Duration::from_millis(240);
/// Between two steps: 60 a second.
pub const TICK: Duration = Duration::from_nanos(16_666_667);
/// Steps before the settled card, the first in the reveal's own frame.
pub const STEPS: u8 = 14;

/// The step shown at `now` by an entrance that began at `since`, from 1, and
/// when the next is due; `None` once it has settled.
#[must_use]
pub fn step_at(now: Duration, since: Duration) -> Option<(u8, Duration)> {
    let passed = now.saturating_sub(since);
    if passed >= LASTS {
        return None;
    }
    let tick = u8::try_from(passed.as_nanos() / TICK.as_nanos()).unwrap_or(STEPS);
    let step = tick.saturating_add(1).min(STEPS);
    let next = if step < STEPS {
        since + TICK * u32::from(step)
    } else {
        since + LASTS
    };
    Some((step, next))
}

/// How much of the page lies over the card at `step`, 255 for all of it. A
/// step shows what the card has reached by its end, so the first, in the
/// reveal's frame, already shows the card; 0 past the last.
#[must_use]
pub fn cover(step: u8) -> u8 {
    if step > STEPS {
        return 0;
    }
    let done = eased(f64::from(step.max(1)) / f64::from(STEPS + 1));
    let left = (255.0 * (1.0 - done)).round();
    // Each step is thinner than the one before and none is nothing yet.
    let least = f64::from(STEPS - step.max(1) + 1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let left = left.max(least) as u8;
    left
}

/// `cubic-bezier(0.23, 1, 0.32, 1)` at `t`, 0 to 1.
#[must_use]
pub fn eased(t: f64) -> f64 {
    const X1: f64 = 0.23;
    const X2: f64 = 0.32;
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let at = |s: f64, a: f64, b: f64| {
        let r = 1.0 - s;
        3.0 * r * r * s * a + 3.0 * r * s * s * b + s * s * s
    };
    // The curve's x only grows: halved to far under an alpha's worth.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let mid = f64::midpoint(low, high);
        if at(mid, X1, X2) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    at(low, 1.0, 1.0)
}

/// The one pixel of a page's overlay, straight alpha.
#[must_use]
pub fn pixel((r, g, b): (u8, u8, u8), alpha: u8) -> [u8; 4] {
    [r, g, b, alpha]
}

/// An overlay on one card's cells. Its step names the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Veil {
    /// The card it lies on.
    pub card: CardId,
    /// 1 to [`STEPS`].
    pub step: u8,
    /// Its top row on screen.
    pub row: u16,
    /// Its left column on screen.
    pub col: u16,
    /// Rows it covers.
    pub rows: u16,
    /// Columns it covers.
    pub cols: u16,
}

impl Veil {
    /// The overlay `band` wants; `None` for a settled or empty one.
    #[must_use]
    pub fn of(band: &Band) -> Option<Self> {
        let enters = band.step < band.steps && band.rows > 0 && band.cols > 0;
        enters.then(|| Self {
            card: band.card,
            step: band.step.clamp(1, STEPS),
            row: band.row,
            col: band.col,
            rows: band.rows,
            cols: band.cols,
        })
    }

    /// Whether `other` is one picture in one place: a placement of the same
    /// picture under the same number moves it.
    fn replaces(&self, other: &Veil) -> bool {
        self.card == other.card && self.step == other.step
    }
}

/// What is written for the overlays of one frame, in order, inside its
/// update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    /// Places the overlay, or moves it when this card has this step's
    /// already.
    Place(Veil),
    /// Takes the placement away; the picture stays for the next card.
    Take(Veil),
}

/// What turns `shown` into the overlays `bands` want, and those. A card has
/// one: its highest copy that enters. The new one lies on the card before
/// the old is taken, so no frame shows the card bare in between.
#[must_use]
pub fn plan(shown: &[Veil], bands: &[Band]) -> (Vec<Op>, Vec<Veil>) {
    let mut next: Vec<Veil> = Vec::new();
    for veil in bands.iter().filter_map(Veil::of) {
        if !next.iter().any(|v| v.card == veil.card) {
            next.push(veil);
        }
    }
    let mut ops = Vec::new();
    for veil in &next {
        if !shown.contains(veil) {
            ops.push(Op::Place(*veil));
        }
    }
    for old in shown {
        if !next.iter().any(|v| v.replaces(old)) {
            ops.push(Op::Take(*old));
        }
    }
    (ops, next)
}

#[cfg(test)]
#[path = "fade_tests.rs"]
mod tests;
