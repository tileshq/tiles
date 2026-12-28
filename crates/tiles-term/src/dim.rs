//! A split the terminal dims while it has no keyboard (ADR-225): how
//! Ghostty dims one, and the colour to send for each colour of a picture or
//! of a line of text so that what the terminal shows is the design's.
//!
//! Ghostty lays its `unfocused-split-fill` colour, by default its
//! background, over a split without the keyboard, pictures included, at one
//! minus `unfocused-split-opacity`. A sent colour `s` is shown as `opacity ×
//! s + (1 − opacity) × fill`, each channel in its encoded byte value. So
//! `(c − (1 − opacity) × fill) / opacity` is shown as `c`, wherever a byte
//! holds it.
//!
//! A channel no byte holds is cut to a byte's range, and the colour is then
//! moved towards white or black until it is shown as light as the design's
//! is: it gives up some of its hue and keeps its contrast with everything
//! round it. Where the card itself cannot be shown as designed, every colour
//! keeps its contrast with the card as it is shown; where the card would be
//! shown too far from the design's, there is nothing to draw against
//! ([`Dim::of`]). Nothing here writes to a terminal.

use std::collections::HashMap;

/// Ghostty's `unfocused-split-opacity` where its config sets none.
pub const GHOSTTY_OPACITY: f32 = 0.7;

/// Names how much of a split without the keyboard the terminal still
/// shows, for a terminal set to another share than Ghostty's own 0.7:
/// Ghostty's `unfocused-split-opacity` as its config has it, or `off` (or
/// 1) where it dims no split, so the pane draws against none ([`opacity`]).
pub const OPACITY_ENV: &str = "TILES_SPLIT_OPACITY";

/// The least opacity Ghostty dims a split to: it reads a lower setting as
/// this one.
const LEAST_OPACITY: f32 = 0.15;

/// The most the card may be shown lighter or darker than designed, as a
/// contrast ratio between the two, for a picture to be drawn against the dim.
const NEAR: f32 = 1.1;

/// How near a colour is shown to the lightness asked of it before it is
/// moved: this share of that lightness, as contrast counts it.
const CLOSE: f32 = 0.002;

/// The opacity `value` names for a dimmed split, as [`OPACITY_ENV`] holds
/// it: a number as the terminal's own setting takes it, held to the
/// range Ghostty holds its to; `off`, or 1 and more, for a terminal that
/// dims no split, which is `None`; and [`GHOSTTY_OPACITY`] where it is unset
/// or no number.
#[must_use]
pub fn opacity(value: Option<&str>) -> Option<f32> {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Some(GHOSTTY_OPACITY);
    };
    if value.eq_ignore_ascii_case("off") {
        return None;
    }
    match value.parse::<f32>() {
        Ok(n) if n >= 1.0 => None,
        Ok(n) if n.is_finite() => Some(n.max(LEAST_OPACITY)),
        _ => Some(GHOSTTY_OPACITY),
    }
}

/// An encoded channel, 0 to 255, in linear light, 0 to 1.
fn linear(v: f32) -> f32 {
    let v = v / 255.0;
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// The WCAG relative luminance of a colour whose channels run 0 to 255.
#[must_use]
pub fn luminance(colour: [f32; 3]) -> f32 {
    0.2126 * linear(colour[0]) + 0.7152 * linear(colour[1]) + 0.0722 * linear(colour[2])
}

/// The WCAG contrast ratio between two colours whose channels run 0 to 255:
/// 1 to 21.
#[must_use]
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The nearest byte to `v`, which is within a byte's range.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to 0..=255 first.
fn byte(v: f32) -> u8 {
    v.clamp(0.0, 255.0).round() as u8
}

/// How a terminal dims a split without the keyboard, and the card drawn in
/// it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dim {
    /// The colour laid over the split.
    fill: [f32; 3],
    /// How much of a sent colour still shows.
    opacity: f32,
    /// How much lighter the card is shown than designed, as contrast counts
    /// lightness; `None` where it is shown as designed.
    gain: Option<f32>,
    /// Each channel's byte to send for each designed byte, where a byte
    /// holds it.
    held: Box<[[Option<u8>; 256]; 3]>,
}

impl Dim {
    /// The dim that lays `fill` over a split at one minus `opacity`, for
    /// pictures on a card of colour `card`. `None` where nothing can be
    /// drawn against it: at an `opacity` of 1 or more, which dims nothing,
    /// and where the card would be shown too far from its design whatever is
    /// sent, as a light card under a dark fill is. There a colour sent to
    /// make up for the dim reads worse than the design's own does.
    #[must_use]
    pub fn of(fill: [u8; 3], opacity: f32, card: [u8; 3]) -> Option<Self> {
        if opacity.is_nan() || opacity >= 1.0 {
            return None;
        }
        let mut dim = Self {
            fill: fill.map(f32::from),
            opacity: opacity.max(LEAST_OPACITY),
            gain: None,
            held: Box::new([[None; 256]; 3]),
        };
        let held: [[Option<u8>; 256]; 3] = std::array::from_fn(|ch| {
            std::array::from_fn(|v| {
                let ideal = dim.ideal(ch, u8::try_from(v).unwrap_or(u8::MAX));
                (-0.5..=255.5).contains(&ideal).then(|| byte(ideal))
            })
        });
        *dim.held = held;
        if dim.straight(card).is_none() {
            let shown = dim.shown(dim.cut(card).map(byte));
            let gain = (luminance(shown) + 0.05) / (luminance(card.map(f32::from)) + 0.05);
            if !(1.0 / NEAR..=NEAR).contains(&gain) {
                return None;
            }
            dim.gain = Some(gain);
        }
        Some(dim)
    }

    /// What channel `ch` would have to be sent as for the terminal to show
    /// `v`: a byte holds it only from 0 to 255.
    fn ideal(&self, ch: usize, v: u8) -> f32 {
        (f32::from(v) - (1.0 - self.opacity) * self.fill[ch]) / self.opacity
    }

    /// [`Dim::ideal`] of each channel of `colour`, cut to a byte's range.
    fn cut(&self, colour: [u8; 3]) -> [f32; 3] {
        std::array::from_fn(|ch| self.ideal(ch, colour[ch]).clamp(0.0, 255.0))
    }

    /// What the terminal shows where `sent` is sent, channels 0 to 255.
    fn shows(&self, sent: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|ch| self.opacity * sent[ch] + (1.0 - self.opacity) * self.fill[ch])
    }

    /// What the terminal shows where the colour `sent` is sent: `sent` under
    /// the fill, channels 0 to 255.
    #[must_use]
    pub fn shown(&self, sent: [u8; 3]) -> [f32; 3] {
        self.shows(sent.map(f32::from))
    }

    /// The colour to send for `colour` where the card is shown as designed
    /// and a byte holds every channel: the one shown as `colour` itself.
    fn straight(&self, colour: [u8; 3]) -> Option<[u8; 3]> {
        if self.gain.is_some() {
            return None;
        }
        Some([
            self.held[0][usize::from(colour[0])]?,
            self.held[1][usize::from(colour[1])]?,
            self.held[2][usize::from(colour[2])]?,
        ])
    }

    /// The colour to send for `colour` where no byte holds one of its
    /// channels or the card is not shown as designed: each channel cut to a
    /// byte's range, then the colour moved towards white or black, the
    /// least that shows it at the design's contrast with the card as shown,
    /// or white or black where none does.
    fn fitted(&self, colour: [u8; 3]) -> [u8; 3] {
        let cut = self.cut(colour);
        let designed = luminance(colour.map(f32::from));
        let want = ((designed + 0.05) * self.gain.unwrap_or(1.0) - 0.05).max(0.0);
        let light = |sent: [f32; 3]| luminance(self.shows(sent));
        let dark = light(cut) < want;
        if (light(cut) - want).abs() <= CLOSE * (want + 0.05) {
            return cut.map(byte);
        }
        let toward = if dark { 255.0 } else { 0.0 };
        let at = |t: f32| cut.map(|v| v + (toward - v) * t);
        let (mut near, mut far) = (0.0_f32, 1.0_f32);
        for _ in 0..16 {
            let mid = f32::midpoint(near, far);
            if (light(at(mid)) < want) == dark {
                near = mid;
            } else {
                far = mid;
            }
        }
        at(far).map(byte)
    }

    /// The colour to send so that the terminal shows `colour`, or the
    /// nearest to it that keeps its contrast with the card.
    #[must_use]
    pub fn send(&self, colour: [u8; 3]) -> [u8; 3] {
        self.straight(colour).unwrap_or_else(|| self.fitted(colour))
    }

    /// Makes every pixel of `rgba`, four bytes a pixel with the colour not
    /// multiplied by the alpha, the one to send for it ([`Dim::send`]). The
    /// alpha stays: what shows through a pixel is sent for the dim too, and
    /// the dim lies over both alike.
    pub fn correct(&self, rgba: &mut [u8]) {
        let mut fitted: HashMap<[u8; 3], [u8; 3]> = HashMap::new();
        // A picture is mostly runs of one colour.
        let mut last: Option<([u8; 3], [u8; 3])> = None;
        for px in rgba.as_chunks_mut::<4>().0 {
            let colour = [px[0], px[1], px[2]];
            let sent = match last {
                Some((was, sent)) if was == colour => sent,
                _ => self.straight(colour).unwrap_or_else(|| {
                    *fitted.entry(colour).or_insert_with(|| self.fitted(colour))
                }),
            };
            last = Some((colour, sent));
            px[..3].copy_from_slice(&sent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Dim, GHOSTTY_OPACITY, contrast, opacity};

    /// Ghostty's own background where its config sets none.
    const GHOSTTY: [u8; 3] = [0x28, 0x2c, 0x34];
    /// The plain dark theme's card, the page behind it, and colours on it.
    const CARD: [u8; 3] = [0x22, 0x21, 0x1e];
    const PAGE: [u8; 3] = [0x17, 0x16, 0x14];
    const INK: [u8; 3] = [0xeb, 0xe6, 0xdc];
    const MUTED: [u8; 3] = [0xaa, 0xa4, 0x9a];
    const ACCENT: [u8; 3] = [0x41, 0xca, 0xcf];
    const BAD: [u8; 3] = [0xfc, 0x49, 0x26];
    const BLUE: [u8; 3] = [0x34, 0x8e, 0xdc];
    /// The plain light theme's card and page, and colours on it.
    const LIGHT_CARD: [u8; 3] = [0xf9, 0xf7, 0xf2];
    const LIGHT_PAGE: [u8; 3] = [0xf1, 0xee, 0xe7];
    const LIGHT_INK: [u8; 3] = [0x2a, 0x27, 0x23];
    const LIGHT_MUTED: [u8; 3] = [0x6b, 0x66, 0x5e];
    const LIGHT_ACCENT: [u8; 3] = [0x2c, 0x7a, 0x75];

    fn dim(fill: [u8; 3], card: [u8; 3]) -> Dim {
        Dim::of(fill, GHOSTTY_OPACITY, card).unwrap()
    }

    /// The contrast of `colour` on `card`, each as designed.
    fn designed(colour: [u8; 3], card: [u8; 3]) -> f32 {
        contrast(colour.map(f32::from), card.map(f32::from))
    }

    /// The contrast of `colour` on `card`, each as the terminal shows what
    /// `dim` sends for it.
    fn seen(dim: &Dim, colour: [u8; 3], card: [u8; 3]) -> f32 {
        contrast(dim.shown(dim.send(colour)), dim.shown(dim.send(card)))
    }

    #[test]
    fn the_contrast_maths_matches_the_published_ends() {
        assert!((contrast([255.0; 3], [0.0; 3]) - 21.0).abs() < 1e-4);
        assert!((contrast([119.0; 3], [119.0; 3]) - 1.0).abs() < 1e-6);
    }

    // The reason for all of it: sent as designed, muted text that stands
    // 6.5:1 on its card is shown at 3.9:1 in a split dimmed to 70%, under
    // the 4.5:1 that text needs.
    #[test]
    fn a_colour_sent_as_designed_loses_its_contrast_under_the_dim() {
        assert!((designed(MUTED, CARD) - 6.51).abs() < 0.01);
        let d = dim(PAGE, CARD);
        let dimmed = contrast(d.shown(MUTED), d.shown(CARD));
        assert!((dimmed - 3.89).abs() < 0.01, "{dimmed}");
    }

    #[test]
    fn a_colour_a_byte_holds_is_shown_as_designed() {
        let mut held = 0;
        for fill in [PAGE, GHOSTTY, [0, 0, 0]] {
            let d = dim(fill, CARD);
            for v in u8::MIN..=u8::MAX {
                let colour = [v, v.wrapping_add(40), v.wrapping_mul(3)];
                // What each channel would be sent as, were there no bytes.
                let ideal: [f32; 3] = std::array::from_fn(|ch| {
                    (f32::from(colour[ch]) - 0.3 * f32::from(fill[ch])) / GHOSTTY_OPACITY
                });
                if ideal.iter().any(|v| !(0.0..=255.0).contains(v)) {
                    continue;
                }
                held += 1;
                let shown = d.shown(d.send(colour));
                for (shown, designed) in shown.iter().zip(colour) {
                    // Half a byte sent is 0.35 of one shown.
                    let off = (shown - f32::from(designed)).abs();
                    assert!(off <= 0.36, "{fill:?} {colour:?}: {shown}");
                }
            }
        }
        assert!(held > 150, "{held}");
        let d = dim(PAGE, CARD);
        assert_eq!(d.send(CARD), [0x27, 0x26, 0x22]);
        assert_eq!(d.send(MUTED), [0xe9, 0xe1, 0xd3]);
        assert!((seen(&d, MUTED, CARD) - designed(MUTED, CARD)).abs() < 0.05);
    }

    // A channel past a byte's range is not just cut: the red below, cut,
    // would be shown at 3.1:1 where the design has 4.7:1, and so under the
    // 4.5:1 of text.
    #[test]
    fn a_colour_no_byte_holds_keeps_its_contrast_with_the_card() {
        for fill in [PAGE, GHOSTTY] {
            let d = dim(fill, CARD);
            for colour in [ACCENT, BAD, BLUE] {
                let (want, got) = (designed(colour, CARD), seen(&d, colour, CARD));
                assert!(
                    (got - want).abs() < 0.1,
                    "{fill:?} {colour:?}: {got} for {want}"
                );
            }
        }
        let d = dim(PAGE, CARD);
        let bad = d.send(BAD);
        assert_eq!(bad[0], 255);
        // Cut alone it would be sent as ff5f2e.
        assert!(bad[1] > 0x5f && bad[2] > 0x2e, "{bad:?}");
        let cut = contrast(d.shown([0xff, 0x5f, 0x2e]), d.shown(d.send(CARD)));
        assert!(cut < 4.5 && seen(&d, BAD, CARD) > 4.6, "{cut}");
    }

    // Ink at 13:1 has nowhere to go past white, which is shown at 8:1,
    // still well over what text needs.
    #[test]
    fn a_colour_out_of_reach_is_sent_as_white_or_black() {
        let d = dim(PAGE, CARD);
        assert_eq!(d.send(INK), [255; 3]);
        assert!(seen(&d, INK, CARD) > 8.0);
        let light = dim(LIGHT_PAGE, LIGHT_CARD);
        assert_eq!(light.send(LIGHT_INK), [0; 3]);
        assert!(seen(&light, LIGHT_INK, LIGHT_CARD) > 8.0);
    }

    // A white card under a page a little darker is shown a little darker
    // than white whatever is sent; every colour on it then keeps its
    // contrast with the card as it is shown.
    #[test]
    fn a_card_shown_near_its_design_keeps_every_contrast() {
        let (card, page) = ([255; 3], [0xf2; 3]);
        let d = dim(page, card);
        assert_eq!(d.send(card), [255; 3]);
        for colour in [LIGHT_MUTED, LIGHT_ACCENT, [0xac, 0x18, 0x25]] {
            let (want, got) = (designed(colour, card), seen(&d, colour, card));
            assert!((got - want).abs() < 0.1, "{colour:?}: {got} for {want}");
        }
    }

    #[test]
    fn a_card_that_cannot_be_shown_near_its_design_is_drawn_against_no_dim() {
        // A light card under Ghostty's dark fill, a dark one under white.
        assert_eq!(Dim::of(GHOSTTY, GHOSTTY_OPACITY, LIGHT_CARD), None);
        assert_eq!(Dim::of([255; 3], GHOSTTY_OPACITY, CARD), None);
        // And a split that is not dimmed.
        assert_eq!(Dim::of(PAGE, 1.0, CARD), None);
        assert_eq!(Dim::of(PAGE, f32::NAN, CARD), None);
        assert!(Dim::of(PAGE, 0.85, CARD).is_some());
        assert!(Dim::of(LIGHT_PAGE, GHOSTTY_OPACITY, LIGHT_CARD).is_some());
    }

    #[test]
    fn every_pixel_of_a_picture_is_the_colour_to_send_and_keeps_its_alpha() {
        let d = dim(GHOSTTY, CARD);
        let colours = [CARD, ACCENT, CARD, CARD, INK, BAD, BAD];
        let mut rgba: Vec<u8> = Vec::new();
        for (i, c) in colours.iter().enumerate() {
            rgba.extend([c[0], c[1], c[2], [255, 128, 0][i % 3]]);
        }
        let before = rgba.clone();
        d.correct(&mut rgba);
        assert_ne!(rgba, before);
        for (px, was) in rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(before.as_chunks::<4>().0)
        {
            assert_eq!(px[..3], d.send([was[0], was[1], was[2]]));
            assert_eq!(px[3], was[3]);
        }
    }

    #[test]
    fn the_opacity_is_the_terminals_own_setting_or_ghosttys_default() {
        assert_eq!(opacity(None), Some(GHOSTTY_OPACITY));
        assert_eq!(opacity(Some("")), Some(GHOSTTY_OPACITY));
        assert_eq!(opacity(Some("dim")), Some(GHOSTTY_OPACITY));
        assert_eq!(opacity(Some(" 0.85 ")), Some(0.85));
        assert_eq!(opacity(Some("0.01")), Some(0.15));
        assert_eq!(opacity(Some("-3")), Some(0.15));
        for off in ["off", "OFF", "1", "1.0", "2", "inf"] {
            assert_eq!(opacity(Some(off)), None, "{off}");
        }
        assert_eq!(opacity(Some("NaN")), Some(GHOSTTY_OPACITY));
    }
}
