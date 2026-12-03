//! How opaque the veil is at each step: the numbers to change by eye, alone
//! in a file. [`BLEND`] is the one word to change first.
//!
//! A terminal lays a half clear picture over another either by its colour
//! values as they are ([`Blend::Plain`], as the engine's own fade does) or in
//! linear light ([`Blend::Linear`], as kitty does: page (10, 11, 12) at
//! opacity 126 over (200, 100, 40) reads (147, 73, 29) there, plain (106,
//! 56, 26)). The same opacity then shows more of the card, so a fade by
//! [`PLAIN`] would open too soon. [`LINEAR_DARK`] and [`LINEAR_LIGHT`] read as
//! [`PLAIN`] does there, over a dark and over a light page.

use crate::compose::fade::STEPS;

/// How Ghostty lays the veil over the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// By the colour values as they are.
    Plain,
    /// In linear light.
    Linear,
}

/// How an entrance goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pace {
    /// The whole one, 240 ms.
    Full,
    /// Reduced motion's: the same fade and nothing that moves, 150 ms.
    Reduced,
}

/// Ghostty's: to be read off a live screen on the Mac.
pub const BLEND: Blend = Blend::Plain;

/// 255 is all page, the first step to the last: the curve from where 0.706
/// of the page is left, so the reveal frame shows the card, to where 0.02 is,
/// evenly in time.
pub const PLAIN: [u8; 14] = [180, 145, 115, 90, 69, 53, 41, 31, 23, 18, 13, 10, 7, 5];
/// [`PLAIN`] over a dark page in linear light.
pub const LINEAR_DARK: [u8; 14] = [230, 206, 178, 150, 121, 97, 77, 60, 45, 36, 26, 20, 14, 10];
/// [`PLAIN`] over a light page in linear light.
pub const LINEAR_LIGHT: [u8; 14] = [146, 104, 73, 51, 35, 24, 17, 12, 8, 6, 4, 3, 2, 1];

/// Reduced motion's, CSS `ease-out` over eight of nine steps of 16.7 ms.
pub const REDUCED: [u8; 8] = [210, 168, 130, 96, 66, 40, 19, 5];
/// [`REDUCED`] over a dark page in linear light.
pub const REDUCED_LINEAR_DARK: [u8; 8] = [244, 223, 193, 157, 117, 76, 38, 10];
/// [`REDUCED`] over a light page in linear light.
pub const REDUCED_LINEAR_LIGHT: [u8; 8] = [186, 131, 88, 56, 33, 16, 6, 1];

/// The steps of `pace` before the settled card.
#[must_use]
pub fn steps(pace: Pace) -> u8 {
    match pace {
        Pace::Full => STEPS,
        Pace::Reduced => 8,
    }
}

/// The veil's opacity at `step`, from 1, over a page of colour `rgb`; 0 past
/// the last.
#[must_use]
pub fn opacity(blend: Blend, pace: Pace, rgb: (u8, u8, u8), step: u8) -> u8 {
    let (r, g, b) = rgb;
    let grey = (u32::from(r) * 54 + u32::from(g) * 183 + u32::from(b) * 19) / 256;
    let table: &[u8] = match (pace, blend, grey < 128) {
        (Pace::Full, Blend::Plain, _) => &PLAIN,
        (Pace::Full, Blend::Linear, true) => &LINEAR_DARK,
        (Pace::Full, Blend::Linear, false) => &LINEAR_LIGHT,
        (Pace::Reduced, Blend::Plain, _) => &REDUCED,
        (Pace::Reduced, Blend::Linear, true) => &REDUCED_LINEAR_DARK,
        (Pace::Reduced, Blend::Linear, false) => &REDUCED_LINEAR_LIGHT,
    };
    table
        .get(usize::from(step.max(1)) - 1)
        .copied()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{Blend, Pace, opacity, steps};
    use crate::compose::fade::STEPS;

    #[test]
    fn every_table_grows_clearer_at_each_step_and_never_shows_the_bare_card_early() {
        for blend in [Blend::Plain, Blend::Linear] {
            for page in [(10, 11, 12), (250, 250, 250)] {
                let all: Vec<u8> = (1..=STEPS)
                    .map(|n| opacity(blend, Pace::Full, page, n))
                    .collect();
                assert!(
                    all.windows(2).all(|w| w[1] < w[0]),
                    "{blend:?} {page:?} {all:?}"
                );
                assert!(all.iter().all(|a| *a > 0));
                assert_eq!(opacity(blend, Pace::Full, page, STEPS + 1), 0);
            }
        }
    }

    /// The reveal frame shows the card, so the first step is already past
    /// the curve's steep start, and none is spent where nothing shows.
    #[test]
    fn the_first_step_shows_the_card_and_the_last_is_still_seen() {
        let all: Vec<u8> = (1..=STEPS)
            .map(|n| opacity(Blend::Plain, Pace::Full, (10, 11, 12), n))
            .collect();
        // 0.706 of 255, and 0.02 of it.
        assert!((170..=190).contains(&all[0]), "{all:?}");
        assert!(all.iter().all(|a| *a >= 5), "{all:?}");
        // No jump of more than a step is: the fade is even to the eye.
        assert!(all.windows(2).all(|w| w[0] - w[1] <= 40), "{all:?}");
    }

    /// In linear light, the bent tables read as the plain one does, within
    /// what one table for every card can do.
    #[test]
    fn the_bent_tables_read_as_the_plain_one_in_linear_light() {
        let up = |v: f64| {
            let v = v / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let down = |v: f64| {
            255.0
                * if v <= 0.003_130_8 {
                    v * 12.92
                } else {
                    1.055 * v.powf(1.0 / 2.4) - 0.055
                }
        };
        for page in [10_u8, 255] {
            for card in (40_u8..=220).step_by(30) {
                for step in 1..=STEPS {
                    let rgb = (page, page, page);
                    let (p, c) = (f64::from(page), f64::from(card));
                    let a = f64::from(opacity(Blend::Plain, Pace::Full, rgb, step)) / 255.0;
                    let b = f64::from(opacity(Blend::Linear, Pace::Full, rgb, step)) / 255.0;
                    let plain = p * a + c * (1.0 - a);
                    let bent = down(up(p) * b + up(c) * (1.0 - b));
                    assert!(
                        (plain - bent).abs() < 30.0,
                        "{page} {card} {step}: {plain} {bent}"
                    );
                }
            }
        }
    }

    /// Reduced motion: the fade alone, over at once by 150 ms.
    #[test]
    fn reduced_motion_is_eight_steps_from_0_82_to_0_02_and_none_moves() {
        assert_eq!(steps(Pace::Full), STEPS);
        assert_eq!(steps(Pace::Reduced), 8);
        for blend in [Blend::Plain, Blend::Linear] {
            for page in [(10, 11, 12), (250, 250, 250)] {
                let all: Vec<u8> = (1..=8)
                    .map(|n| opacity(blend, Pace::Reduced, page, n))
                    .collect();
                assert!(
                    all.windows(2).all(|w| w[1] < w[0]),
                    "{blend:?} {page:?} {all:?}"
                );
                assert_eq!(opacity(blend, Pace::Reduced, page, 9), 0);
            }
        }
        let first = opacity(Blend::Plain, Pace::Reduced, (10, 11, 12), 1);
        assert_eq!(first, 210);
    }
}
