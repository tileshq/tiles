//! The entrance (playbook N1): the card fades in and floats up while its
//! marks grow from their baselines, then its values fade in. Its curves and
//! times are design tokens (`motion` in `tokens.json`); frames are drawn
//! `frame_ms` apart, the spacing a terminal can show, since the wrapper
//! shows at most one frame per 50 ms tick (ADR-030). Under reduce motion
//! (playbook N2) the settled card only fades in.

use crate::tokens::MotionTokens;

/// A CSS `cubic-bezier(x1, y1, x2, y2)` timing function.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bezier(pub f32, pub f32, pub f32, pub f32);

impl Bezier {
    /// CSS `ease`.
    pub const EASE: Bezier = Bezier(0.25, 0.1, 0.25, 1.0);
    /// The marks' grow curve.
    pub const GROW: Bezier = Bezier(0.33, 1.0, 0.68, 1.0);
    /// CSS `ease-out`.
    pub const EASE_OUT: Bezier = Bezier(0.0, 0.0, 0.58, 1.0);

    /// Progress at time fraction `t`, clamped to 0..1.
    #[must_use]
    pub fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            return t;
        }
        let Bezier(x1, y1, x2, y2) = self;
        let curve = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
        // Solve x(s) = t by bisection: monotonic for CSS curves.
        let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
        for _ in 0..40 {
            let mid = f32::midpoint(lo, hi);
            if curve(x1, x2, mid) < t {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        curve(y1, y2, f32::midpoint(lo, hi))
    }
}

impl From<[f32; 4]> for Bezier {
    fn from([x1, y1, x2, y2]: [f32; 4]) -> Self {
        Bezier(x1, y1, x2, y2)
    }
}

/// Where every animated property is at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// Card opacity.
    pub opacity: f32,
    /// How far below its place the card is, in CSS pixels.
    pub lift: f32,
    /// The card's scale about its centre.
    pub scale: f32,
    /// How far the marks have grown, 0 to 1.
    pub grow: f32,
    /// Opacity of value labels and other fading items.
    pub fade: f32,
}

impl Moment {
    /// The settled card.
    pub const FINAL: Moment = Moment {
        opacity: 1.0,
        lift: 0.0,
        scale: 1.0,
        grow: 1.0,
        fade: 1.0,
    };

    /// The state at `ms` into the entrance.
    #[must_use]
    pub fn at(m: &MotionTokens, ms: f32) -> Self {
        let fade = Bezier::from(m.fade_ease);
        let settle = fade.at(ms / m.float_ms);
        Self {
            opacity: fade.at(ms / m.fade_ms),
            lift: m.float_px * (1.0 - settle),
            scale: m.start_scale + (1.0 - m.start_scale) * settle,
            grow: Bezier::GROW.at((ms - m.marks_start_ms) / (m.marks_end_ms - m.marks_start_ms)),
            fade: Bezier::from(m.labels_ease)
                .at((ms - m.labels_start_ms) / (m.labels_end_ms - m.labels_start_ms)),
        }
    }

    /// The state at `ms` into the reduced entrance: the settled card fading
    /// in, with nothing moving or growing.
    #[must_use]
    pub fn reduced(m: &MotionTokens, ms: f32) -> Self {
        Self {
            opacity: Bezier::from(m.reduce_ease).at(ms / m.reduce_ms),
            ..Self::FINAL
        }
    }

    /// The moment of each of the entrance's frames, `frame_ms` apart; the
    /// last is the settled card.
    #[must_use]
    pub fn frames(m: &MotionTokens, entrance: Entrance) -> Vec<Moment> {
        let n = frame_count(entrance.duration_ms(m), m.frame_ms);
        #[allow(clippy::cast_precision_loss)] // A frame index.
        let mut out: Vec<Moment> = (0..n - 1)
            .map(|i| entrance.at(m, m.frame_ms * i as f32))
            .collect();
        out.push(Moment::FINAL);
        out
    }
}

/// Which entrance a card plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Entrance {
    /// The full entrance (playbook N1).
    #[default]
    Full,
    /// Reduce motion (playbook N2): an opacity-only fade.
    Reduced,
    /// The invisible screen's: the card fades and rises as one object, its
    /// marks, axes and values there from the first frame, and a dashboard's
    /// cards together.
    Whole,
}

impl Entrance {
    /// How long it runs, from the first frame to the settled card.
    #[must_use]
    pub fn duration_ms(self, m: &MotionTokens) -> f32 {
        match self {
            Entrance::Full | Entrance::Whole => m.duration_ms,
            Entrance::Reduced => m.reduce_ms,
        }
    }

    /// The state at `ms` into it; settled from its end on.
    #[must_use]
    pub fn at(self, m: &MotionTokens, ms: f32) -> Moment {
        if ms >= self.duration_ms(m) {
            return Moment::FINAL;
        }
        let ms = ms.max(0.0);
        match self {
            Entrance::Full => Moment::at(m, ms),
            Entrance::Reduced => Moment::reduced(m, ms),
            Entrance::Whole => Moment {
                grow: 1.0,
                fade: 1.0,
                ..Moment::at(m, ms)
            },
        }
    }
}

/// Frames, the settled card included, for an entrance `duration_ms` long
/// drawn `frame_ms` apart: one per step begun, and the settled card.
#[must_use]
pub fn frame_count(duration_ms: f32, frame_ms: f32) -> usize {
    let steps = (duration_ms / frame_ms.max(1.0)).ceil();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped first.
    let steps = steps.clamp(1.0, 1000.0) as usize;
    steps + 1
}

#[cfg(test)]
mod tests {
    use super::{Bezier, Entrance, Moment, frame_count};
    use crate::tokens::Tokens;

    #[test]
    fn curves_start_at_zero_and_end_at_one() {
        let tokens = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let m = &tokens.motion;
        for b in [
            Bezier::EASE,
            Bezier::GROW,
            Bezier::EASE_OUT,
            Bezier::from(m.fade_ease),
            Bezier::from(m.labels_ease),
            Bezier::from(m.reduce_ease),
        ] {
            assert!(b.at(0.0).abs() < 1e-6);
            assert!((b.at(1.0) - 1.0).abs() < 1e-6);
            assert!(b.at(0.5) > 0.4, "{b:?}");
        }
    }

    #[test]
    fn the_strong_ease_out_lands_most_of_a_fade_in_its_first_frame() {
        // At the first 50 ms tick of a 280 ms fade, CSS ease shows 25% and
        // the strong ease-out 63%. The tokens' fade and label curves are that
        // ease-out, and the tokens alone own it.
        let tokens = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let m = &tokens.motion;
        let t = 50.0 / 280.0;
        assert!((Bezier::EASE.at(t) - 0.247).abs() < 0.01);
        for ease in [m.fade_ease, m.labels_ease] {
            assert!((Bezier::from(ease).at(t) - 0.632).abs() < 0.01, "{ease:?}");
        }
    }

    /// One ease-out for the entrance: the float and the scale settle on
    /// the tokens' fade curve, the strong ease-out, not a hand-typed
    /// near-copy of it (the `settle` curve it replaced, (0.22, 1, 0.36, 1),
    /// stood up to 0.011 from it, 0.11 px of the float).
    #[test]
    fn the_float_and_the_scale_settle_on_the_tokens_fade_curve() {
        let t = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let m = &t.motion;
        assert_eq!(m.fade_ease, [0.23, 1.0, 0.32, 1.0]);
        // Lift and scale at 25, 50, 100 and 150 ms on (0.23, 1, 0.32, 1),
        // from a Python bisection of the curve apart from the engine; the
        // old settle curve stood 0.04 to 0.10 px and 1e-4 to 3e-4 of scale
        // off these.
        for (ms, lift, scale) in [
            (25.0, 6.6171, 0.98015),
            (50.0, 3.9778, 0.98807),
            (100.0, 1.2310, 0.99631),
            (150.0, 0.3402, 0.99898),
        ] {
            let at = Moment::at(m, ms);
            assert!(
                (at.lift - lift).abs() < 1e-3,
                "{ms} ms: lift {} against {lift}",
                at.lift
            );
            assert!(
                (at.scale - scale).abs() < 2e-5,
                "{ms} ms: scale {} against {scale}",
                at.scale
            );
        }
    }

    #[test]
    fn the_entrance_has_7_frames_50_ms_apart_over_300_ms_and_ends_settled() {
        let t = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let m = &t.motion;
        assert_eq!((m.frame_ms, m.duration_ms), (50.0, 300.0));
        assert_eq!((m.fade_ms, m.float_ms, m.float_px), (300.0, 300.0, 10.0));
        assert_eq!((m.marks_start_ms, m.marks_end_ms), (70.0, 270.0));
        assert_eq!((m.labels_start_ms, m.labels_end_ms), (200.0, 300.0));
        let frames = Moment::frames(m, Entrance::Full);
        assert_eq!(frames.len(), 7);
        let first = frames[0];
        assert_eq!(first.opacity, 0.0);
        assert!((first.lift - 10.0).abs() < 1e-4);
        assert!((first.scale - 0.97).abs() < 1e-6, "{}", first.scale);
        assert_eq!(first.grow, 0.0);
        assert_eq!(*frames.last().unwrap(), Moment::FINAL);
        // The first frame a 50 ms route shows is as far faded in as before
        // (the fade keeps its 300 ms), and most of the float is behind it.
        assert!(
            (frames[1].opacity - 0.60).abs() < 0.01,
            "{}",
            frames[1].opacity
        );
        assert!(frames[1].lift < 4.5, "{}", frames[1].lift);
        // Faded and floated in by 300 ms; the marks start at 70 ms and land
        // before the values have faded in.
        assert!((Moment::at(m, 299.9).opacity - 1.0).abs() < 1e-3);
        assert!(Moment::at(m, 299.9).lift.abs() < 1e-3);
        assert_eq!(Moment::at(m, 70.0).grow, 0.0);
        assert_eq!(Moment::at(m, 200.0).fade, 0.0);
        assert!(Moment::at(m, 200.0).grow > 0.9);
        assert!((Moment::at(m, 300.0).fade - 1.0).abs() < 1e-6);
        // Each of the five frames between shows something moving: the card
        // floats in frames 1 to 4 and the values fade in frame 5.
        for (k, f) in frames.iter().enumerate().take(5).skip(1) {
            assert!(f.lift > 0.0 || f.grow < 1.0, "frame {k}");
        }
        assert!(
            frames[5].fade > 0.5 && frames[5].fade < 1.0,
            "{}",
            frames[5].fade
        );
        for w in frames.windows(2) {
            assert!(w[1].opacity >= w[0].opacity && w[1].grow >= w[0].grow);
            assert!(w[1].fade >= w[0].fade && w[1].lift <= w[0].lift);
        }
    }

    #[test]
    fn reduce_motion_is_4_frames_over_150_ms_that_only_fade() {
        let t = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let frames = Moment::frames(&t.motion, Entrance::Reduced);
        assert_eq!(frames.len(), 4);
        assert_eq!(frames[0].opacity, 0.0);
        for f in &frames {
            assert_eq!((f.lift, f.scale, f.grow, f.fade), (0.0, 1.0, 1.0, 1.0));
        }
        assert!(frames.windows(2).all(|w| w[1].opacity > w[0].opacity));
        assert_eq!(frames[3], Moment::FINAL);
        // The first visible frame is half faded in, not most of the way:
        // the reduced fade is gentler than the entrance's strong curve.
        assert!(
            (0.4..0.6).contains(&frames[1].opacity),
            "{}",
            frames[1].opacity
        );
        assert!(frames[2].opacity < 0.9, "{}", frames[2].opacity);
    }

    #[test]
    fn frames_are_counted_by_the_50_ms_steps_an_entrance_takes() {
        assert_eq!(frame_count(300.0, 50.0), 7);
        assert_eq!(frame_count(450.0, 50.0), 10, "the 450 ms entrance before");
        assert_eq!(frame_count(150.0, 50.0), 4);
        assert_eq!(frame_count(540.0, 50.0), 12, "N1 resampled at 50 ms");
        assert_eq!(frame_count(350.0, 50.0), 8, "variant B");
        assert_eq!(frame_count(400.0, 50.0), 9, "a dashboard of three or more");
    }

    /// The invisible screen's: one entrance a container, the data on the
    /// card from its first frame.
    #[test]
    fn the_whole_entrance_moves_the_card_and_nothing_inside_it() {
        let t = Tokens::from_json(&crate::embedded_tokens().unwrap()).unwrap();
        let m = &t.motion;
        let frames = Moment::frames(m, Entrance::Whole);
        let full = Moment::frames(m, Entrance::Full);
        assert_eq!(frames.len(), full.len());
        assert_eq!(*frames.last().unwrap(), Moment::FINAL);
        for (whole, full) in frames.iter().zip(&full) {
            assert_eq!((whole.grow, whole.fade), (1.0, 1.0));
            assert_eq!(whole.opacity, full.opacity, "the card's own fade");
            assert_eq!((whole.lift, whole.scale), (full.lift, full.scale));
        }
        for w in frames.windows(2) {
            assert!(w[1].opacity >= w[0].opacity && w[1].lift <= w[0].lift);
        }
        // The first frame shown already has the card's marks and values.
        assert!(frames[1].opacity > 0.2);
        assert_eq!(Entrance::Whole.duration_ms(m), m.duration_ms);
    }
}
