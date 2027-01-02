//! What each frame of the entrance shows, read from its pixels: main's
//! entrance (ADR-030, variant C), frame for frame. The card fades in over
//! 300 ms on the strong ease-out and floats up 10 px from a 0.985 scale
//! over 400 ms on the settle curve, its marks growing from 100 to 400 ms
//! and its values fading in from 300 to 450 ms; under reduce motion it only
//! fades in, over 150 ms. Engine frame `k` is that entrance `k x 50 ms` in
//! (`k x 50 / split` at 60 fps, ADR-104); the last is the settled card.
//! Main's moments are this file's own: ADR-030's numbers (the tokens,
//! checked to be them) on main's curves, copied here, never the engine's.
//!
//! A frame's card is read by where its ink is: how much of it (the card's
//! opacity, once its size is taken out), where its middle is (how far below
//! and beside its place it floats) and how far it spreads on each axis (its
//! scale), against the settled card's. What fades or grows inside the card
//! moves no ink, so it is read by colour: each bar of the settled card and
//! its value above it are found there. Each bar is read alone, in the
//! settled card's pixels: it has grown by as much of its colour as the
//! frame shows where it stands, up from its base as far as its colour's
//! mean row has risen from there, and it is as wide as its colour spreads
//! across; so bars that fade in at full height, hang from their tops, grow
//! sideways or one after another are each read for what they are. The
//! values have faded in by as much of their colour as the frame shows in
//! their rows. And each frame is nearer the settled card than the one
//! before.
//!
//! The judge reads the frames the server's own painter draws, the frames a
//! terminal is sent on every route; the routes' own replays name each
//! picture a terminal is sent by the frame it carries
//! (`compose::foot_tests`, `compose::route_entrance_tests`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use tiles_engine::tokens::MotionTokens;
use tiles_engine::{Entrance, Moment, Tokens};
use tiles_mcp::cache::Cache;
use tiles_mcp::card::{self, EnginePainter, Fetched, Query};
use tiles_term::image::Rgba;

use crate::wrap::pictures::decode;

/// A one-card chart, the one foot's recorded runs asked for.
pub(crate) const CHART: &str = r#"{"claim":{"kind":"change","tone":"bad"},"data":{"rows":[{"signups":412,"week":"W1"},{"signups":431,"week":"W2"},{"signups":298,"week":"W3"},{"signups":447,"week":"W4"},{"signups":463,"week":"W5"},{"signups":489,"week":"W6"}]},"fields":{"x":"week","y":"signups"},"form":"column","highlight":["W3"],"title":"Signups dipped in W3","v":1}"#;

/// How far a frame's measured card may stand from main's moment: an
/// opacity to 0.03; a scale on either axis to 0.004 (a quarter of the 0.015
/// the card grows by), or to what moves the card's edge on that axis half a
/// pixel of the frame if that is more ([`scale_within`]); a float on either
/// axis to half a pixel of the frame (the engine places the card on whole
/// pixels: at 1x a frame's pixel is 2 CSS px) and a quarter of a CSS px
/// more; each bar's growth, how far up from its base it reaches (as a share
/// of its settled height) and its width (as a share of its settled width),
/// and the values' fade, each to 0.06 (the real frames read within 0.02).
/// Each is under what a person can tell apart in one frame, and well under
/// one of main's 50 ms steps early on.
const OPACITY: f64 = 0.03;
const SCALE: f64 = 0.004;
const GROW: f64 = 0.06;
const REACH: f64 = 0.06;
const WIDTH: f64 = 0.06;
const FADE: f64 = 0.06;

/// The float's tolerance, in CSS px, for frames drawn `px` pixels to a CSS
/// px.
fn lift_within(px: f64) -> f64 {
    0.25 + 0.5 / px
}

/// The scale's tolerance on an axis the settled card's ink spreads `spread`
/// pixels on: the card's edge there, `spread x sqrt 3` from its middle for
/// an even spread, moved half a pixel; never under [`SCALE`].
fn scale_within(spread: f64) -> f64 {
    (0.5 / (spread * 3f64.sqrt())).max(SCALE)
}

/// The engine's motion tokens, checked to be ADR-030's variant C first, so
/// the judge's reference is main's entrance and not whatever the tokens say.
fn tokens() -> Tokens {
    let tokens = Tokens::from_json(&tiles_engine::embedded_tokens().unwrap()).unwrap();
    let m = &tokens.motion;
    let c = (
        m.frame_ms,
        m.duration_ms,
        m.fade_ms,
        m.fade_ease,
        m.float_ms,
        m.float_px,
        m.start_scale,
        (m.marks_start_ms, m.marks_end_ms),
        (m.labels_start_ms, m.labels_end_ms),
        m.labels_ease,
        m.reduce_ms,
        m.reduce_ease,
    );
    assert_eq!(
        c,
        (
            50.0,
            450.0,
            300.0,
            [0.23, 1.0, 0.32, 1.0],
            400.0,
            10.0,
            0.985,
            (100.0, 400.0),
            (300.0, 450.0),
            [0.23, 1.0, 0.32, 1.0],
            150.0,
            [0.0, 0.0, 0.58, 1.0],
        ),
        "the motion tokens are ADR-030's variant C"
    );
    tokens
}

/// A CSS `cubic-bezier(x1, y1, x2, y2)` timing function, solved as main
/// solves it: x by 40 halvings, in f32. The judge's own copy of main's
/// curves (`motion.rs` at 5ddd705e), so a curve changed in the engine is
/// judged, not followed.
#[derive(Debug, Clone, Copy)]
struct Curve(f32, f32, f32, f32);

impl Curve {
    /// Main's settle curve, the float's and the scale's.
    const SETTLE: Curve = Curve(0.22, 1.0, 0.36, 1.0);
    /// Main's grow curve, the marks'.
    const GROW: Curve = Curve(0.33, 1.0, 0.68, 1.0);

    /// Progress at time fraction `t`, clamped to 0..1.
    fn at(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 || t >= 1.0 {
            return t;
        }
        let Curve(x1, y1, x2, y2) = self;
        let curve = |a: f32, b: f32, s: f32| {
            let u = 1.0 - s;
            3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
        };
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

impl From<[f32; 4]> for Curve {
    fn from([x1, y1, x2, y2]: [f32; 4]) -> Self {
        Curve(x1, y1, x2, y2)
    }
}

/// The settled card.
const SETTLED: Moment = Moment {
    opacity: 1.0,
    lift: 0.0,
    scale: 1.0,
    grow: 1.0,
    fade: 1.0,
};

/// Whether `entrance` is main's full one; main's other is reduce motion's.
fn full(entrance: Entrance) -> bool {
    if entrance == Entrance::Full {
        return true;
    }
    assert_eq!(entrance, Entrance::Reduced, "main has no such entrance");
    false
}

/// How long main's `entrance` runs, to the settled card.
fn duration(entrance: Entrance, m: &MotionTokens) -> f32 {
    if full(entrance) {
        m.duration_ms
    } else {
        m.reduce_ms
    }
}

/// Main's moment `ms` into `entrance`: main's `Entrance::at`, the judge's
/// own copy.
fn moment(entrance: Entrance, m: &MotionTokens, ms: f32) -> Moment {
    if ms >= duration(entrance, m) {
        return SETTLED;
    }
    let ms = ms.max(0.0);
    if !full(entrance) {
        return Moment {
            opacity: Curve::from(m.reduce_ease).at(ms / m.reduce_ms),
            ..SETTLED
        };
    }
    let settle = Curve::SETTLE.at(ms / m.float_ms);
    Moment {
        opacity: Curve::from(m.fade_ease).at(ms / m.fade_ms),
        lift: m.float_px * (1.0 - settle),
        scale: m.start_scale + (1.0 - m.start_scale) * settle,
        grow: Curve::GROW.at((ms - m.marks_start_ms) / (m.marks_end_ms - m.marks_start_ms)),
        fade: Curve::from(m.labels_ease)
            .at((ms - m.labels_start_ms) / (m.labels_end_ms - m.labels_start_ms)),
    }
}

/// Main's entrance for one card, `split` frames to each of main's 50 ms:
/// one frame per 50 ms step begun (ADR-030), the moment each shows, and
/// the settled card last.
pub(crate) fn mains(entrance: Entrance, split: u8) -> Vec<Moment> {
    let tokens = tokens();
    let m = &tokens.motion;
    let split = split.max(1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 9 or 3.
    let steps = (duration(entrance, m) / m.frame_ms).ceil() as usize;
    let moving = steps * usize::from(split);
    let mut out: Vec<Moment> = (0..moving)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)] // A frame index.
            let at = m.frame_ms * i as f32 / f32::from(split);
            moment(entrance, m, at)
        })
        .collect();
    out.push(SETTLED);
    out
}

/// A frame's card as its pixels say: its opacity; how far below and to the
/// right of its place it is, in CSS px; its scale across and down; how each
/// bar's colour stands, in the settled card's pixels; how far its values
/// have faded in, 0 to 1.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shown {
    pub opacity: f64,
    pub lift: f64,
    pub beside: f64,
    pub scale: (f64, f64),
    pub bars: Vec<Stand>,
    pub fade: f64,
}

/// How a bar's colour stands in a picture, in the settled card's pixels:
/// how much of it there is (each pixel counts as much of the bar's colour
/// as it shows), the mean row it stands on and how far it spreads across.
/// A bar grown from its base by `g` shows `g` of its settled colour, its
/// mean row `g` as far from its base, its spread across the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stand {
    pub mass: f64,
    pub row: f64,
    pub spread: f64,
}

/// A picture's ink: its alpha's sum, middle and spread.
struct Ink {
    mass: f64,
    middle: (f64, f64),
    spread: (f64, f64),
}

#[allow(clippy::cast_precision_loss)] // Pixel coordinates.
fn ink(px: &Rgba) -> Ink {
    let (mut mass, mut x, mut y, mut xx, mut yy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, p) in px.data.as_chunks::<4>().0.iter().enumerate() {
        let a = f64::from(p[3]) / 255.0;
        if a == 0.0 {
            continue;
        }
        let (px_, py) = (
            (i % px.width as usize) as f64,
            (i / px.width as usize) as f64,
        );
        mass += a;
        x += a * px_;
        y += a * py;
        xx += a * px_ * px_;
        yy += a * py * py;
    }
    if mass == 0.0 {
        return Ink {
            mass,
            middle: (0.0, 0.0),
            spread: (0.0, 0.0),
        };
    }
    let (mx, my) = (x / mass, y / mass);
    Ink {
        mass,
        middle: (mx, my),
        spread: (
            (xx / mass - mx * mx).max(0.0).sqrt(),
            (yy / mass - my * my).max(0.0).sqrt(),
        ),
    }
}

/// A pixel's colour, its alpha left out.
fn rgb(p: [u8; 4]) -> [f64; 3] {
    [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]
}

/// Pixels a window spans on one axis, from and to, ends included; the
/// settled card's pixel numbers, or a frame's.
type Span = (f64, f64);

/// Where a part of the settled card is and the colour it is read by.
#[derive(Debug, Clone, Copy)]
struct Part {
    /// The settled card's columns and rows around it.
    across: Span,
    down: Span,
    /// The way its colour stands from the card's: each of its pixels counts
    /// as far as it lies that way from the card's colour.
    toward: [f64; 3],
    /// How much of it the settled card shows.
    whole: f64,
}

/// The marks and the values of the settled card, and its ink.
pub(crate) struct Parts {
    card: [f64; 3],
    /// The bars, each as [`bars`] found it, in the marks' order, and how
    /// each one's colour stands in the settled card.
    bars: Vec<Bar>,
    stands: Vec<Stand>,
    marks: Vec<Part>,
    values: Vec<Part>,
    ink: Ink,
}

/// The card's colour in `picture`: the commonest colour of its most opaque
/// pixels. A frame's own, since a card drawn at part opacity comes back a
/// level or two off its settled colour.
fn card_colour(picture: &Rgba) -> [f64; 3] {
    let pixels = picture.data.as_chunks::<4>().0;
    let most = pixels.iter().map(|p| p[3]).max().unwrap_or(0);
    let mut counts: BTreeMap<[u8; 4], usize> = BTreeMap::new();
    for p in pixels {
        if p[3] == most && most > 0 {
            *counts.entry(*p).or_default() += 1;
        }
    }
    counts
        .iter()
        .max_by_key(|(_, n)| **n)
        .map_or([0.0; 3], |(c, _)| rgb(*c))
}

/// How much of `toward`'s colour `picture` shows over the card's colour
/// `card` in the window `across` x `down`: each pixel the card covers
/// counts as far as its colour lies that way, unpremultiplied, so the
/// card's own opacity is taken out.
fn amount(picture: &Rgba, card: [f64; 3], toward: [f64; 3], across: Span, down: Span) -> f64 {
    let mut sum = 0.0;
    for y in pixels(down, picture.height) {
        for x in pixels(across, picture.width) {
            sum += toward_of(picture.pixel(x, y), card, toward);
        }
    }
    sum
}

/// The pixels a window spans on an axis `most` pixels long.
fn pixels((from, to): Span, most: u32) -> std::ops::Range<u32> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
    let from = from.ceil().max(0.0) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
    let to = (to.floor().max(-1.0) + 1.0).min(f64::from(most)) as u32;
    from..to.max(from)
}

/// How far pixel `p`'s colour lies `toward`'s way from the card's colour
/// `card`; none where the card does not cover it.
fn toward_of(p: [u8; 4], card: [f64; 3], toward: [f64; 3]) -> f64 {
    if p[3] == 0 {
        return 0.0;
    }
    let c = rgb(p);
    (0..3).map(|i| (c[i] - card[i]) * toward[i]).sum()
}

/// How the colour of the bar whose window is `part` stands in `picture`,
/// whose card's colour is `card` and which [`Place`] puts against the
/// settled card: each pixel of the window, found where `place` puts it, is
/// taken back to the settled card's pixels.
#[allow(clippy::cast_precision_loss)] // Pixel coordinates.
fn stand(picture: &Rgba, card: [f64; 3], part: &Part, place: &Place) -> Stand {
    let (across, down) = (place.across(part.across), place.down(part.down));
    let (mut mass, mut weight, mut row, mut x, mut xx) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for py in pixels(down, picture.height) {
        for px in pixels(across, picture.width) {
            let c = toward_of(picture.pixel(px, py), card, part.toward);
            mass += c;
            // Where the colour stands is read from the pixels that show it.
            let c = c.max(0.0);
            let (sx, sy) = place.settled_at((f64::from(px), f64::from(py)));
            weight += c;
            row += c * sy;
            x += c * sx;
            xx += c * sx * sx;
        }
    }
    if weight == 0.0 {
        return Stand {
            mass,
            row: f64::NAN,
            spread: f64::NAN,
        };
    }
    let middle = x / weight;
    Stand {
        mass: mass / (place.scale.0 * place.scale.1),
        row: row / weight,
        spread: (xx / weight - middle * middle).max(0.0).sqrt(),
    }
}

/// A bar of the settled card: its colour, first and last column, first
/// and last row.
type Bar = ([u8; 4], u32, u32, u32, u32);

/// The bars of `settled`, whose card is `card`'s colour: in each column the
/// longest run of one opaque colour not the card's, a tenth of the picture
/// high or more, joined with its neighbours' of that colour on the same
/// base; four columns wide or more (the card's border is one).
fn bars(settled: &Rgba, card: [f64; 3]) -> Vec<Bar> {
    let (width, height) = (settled.width, settled.height);
    let is_card = |p: [u8; 4]| (0..3).all(|i| (f64::from(p[i]) - card[i]).abs() < 0.5);
    let tall = (height / 10).max(4);
    let mut bars: Vec<Bar> = Vec::new();
    for column in 0..width {
        let mut best: Option<([u8; 4], u32, u32)> = None;
        let mut row = 0;
        while row < height {
            let here = settled.pixel(column, row);
            let mut end = row;
            while end + 1 < height && settled.pixel(column, end + 1) == here {
                end += 1;
            }
            if here[3] == 255
                && !is_card(here)
                && end + 1 - row >= tall
                && best.is_none_or(|(_, top, base)| end - row > base - top)
            {
                best = Some((here, row, end));
            }
            row = end + 1;
        }
        let Some((colour, top, base)) = best else {
            continue;
        };
        match bars.last_mut() {
            Some(bar) if bar.0 == colour && bar.2 + 1 == column && bar.4 == base => {
                bar.2 = column;
                bar.3 = bar.3.min(top);
            }
            _ => bars.push((colour, column, column, top, base)),
        }
    }
    bars.retain(|bar| bar.2 + 1 - bar.1 >= 4);
    bars
}

/// Finds each bar of the settled card ([`bars`]) and its value above it:
/// the first rows of ink over it, past the gap. The window between them is
/// cut halfway across the gap. What is amiss when the picture shows no bar,
/// or a bar no value.
#[allow(clippy::cast_precision_loss)] // Pixel counts.
pub(crate) fn parts(settled: &Rgba) -> Result<Parts, String> {
    let h = settled.height;
    let card = card_colour(settled);
    let bars = bars(settled, card);
    if bars.is_empty() {
        return Err("the last frame, the settled card, shows no bars".into());
    }
    let inked = |x0: u32, x1: u32, y: u32| {
        (x0..=x1).any(|x| {
            let p = settled.pixel(x, y);
            let c = rgb(p);
            p[3] > 0 && (0..3).map(|i| (c[i] - card[i]).abs()).sum::<f64>() > 24.0
        })
    };
    // A bar's cap: the few rows over its fill in one opaque colour of their
    // own, at most 8 (2 CSS px at up to 4 pixels a CSS px; ADR-256), part of
    // the bar, not its value. Only the bar's middle half is read, since the
    // rounded corners blend the cap's ends into the card.
    let capped = |x0: u32, x1: u32, fill_top: u32| {
        let (m0, m1) = (x0 + (x1 - x0) / 4, x1 - (x1 - x0) / 4);
        let mut top = fill_top;
        while top > 0 && fill_top - top < 8 {
            let here = settled.pixel(m0, top - 1);
            let one = here[3] == 255 && (m0..=m1).all(|x| settled.pixel(x, top - 1) == here);
            if !one || (0..3).all(|i| (f64::from(here[i]) - card[i]).abs() < 0.5) {
                break;
            }
            top -= 1;
        }
        top
    };
    let (mut marks, mut values) = (Vec::new(), Vec::new());
    for &(colour, x0, x1, top, base) in &bars {
        let top = capped(x0, x1, top);
        let mut y = top;
        while y > 0 && !inked(x0, x1, y - 1) {
            y -= 1;
        }
        let below = y;
        while y > 0 && inked(x0, x1, y - 1) {
            y -= 1;
        }
        let above = y;
        if below == above || top - below >= h / 8 {
            return Err(format!(
                "the last frame, the settled card, shows no value over the bar at {x0}..{x1}"
            ));
        }
        // Halfway across the gap between the value's last row and the bar's
        // first.
        let cut = f64::midpoint(f64::from(below) - 1.0, f64::from(top));
        let across = (f64::from(x0) - 1.0, f64::from(x1) + 1.0);
        let k = rgb(colour);
        let toward: [f64; 3] = std::array::from_fn(|i| k[i] - card[i]);
        let size = toward.iter().map(|v| v * v).sum::<f64>();
        let (down, toward) = (
            (cut + 0.25, f64::from(base) + 1.0),
            toward.map(|v| v / size),
        );
        marks.push(Part {
            across,
            down,
            toward,
            whole: amount(settled, card, toward, across, down),
        });
        let rows = (f64::from(above) - 1.0, cut - 0.25);
        let mut sum = [0.0; 3];
        for y in above..below {
            for x in x0..=x1 {
                let c = rgb(settled.pixel(x, y));
                for i in 0..3 {
                    sum[i] += c[i] - card[i];
                }
            }
        }
        let size = sum.iter().map(|v| v * v).sum::<f64>().sqrt();
        let toward = sum.map(|v| v / size);
        values.push(Part {
            across,
            down: rows,
            toward,
            whole: amount(settled, card, toward, across, rows),
        });
    }
    let ink = ink(settled);
    let place = Place::of(&ink, &ink);
    let stands = marks
        .iter()
        .map(|mark| stand(settled, card, mark, &place))
        .collect();
    Ok(Parts {
        card,
        bars,
        stands,
        marks,
        values,
        ink,
    })
}

/// Where a frame's card stands against the settled card: the frame's card
/// is the settled card scaled about its middle and moved, so its ink's
/// middle and spread on each axis say where each of its pixels is.
struct Place {
    middle: (f64, f64),
    settled: (f64, f64),
    scale: (f64, f64),
}

impl Place {
    fn of(now: &Ink, end: &Ink) -> Self {
        Place {
            middle: now.middle,
            settled: end.middle,
            scale: (now.spread.0 / end.spread.0, now.spread.1 / end.spread.1),
        }
    }

    /// The frame's columns for the settled card's `columns`.
    fn across(&self, (a, b): Span) -> Span {
        let at = |v: f64| self.middle.0 + self.scale.0 * (v - self.settled.0);
        (at(a), at(b))
    }

    /// The frame's rows for the settled card's `rows`.
    fn down(&self, (a, b): Span) -> Span {
        let at = |v: f64| self.middle.1 + self.scale.1 * (v - self.settled.1);
        (at(a), at(b))
    }

    /// Where the frame's `at` is on the settled card.
    fn settled_at(&self, at: (f64, f64)) -> (f64, f64) {
        (
            self.settled.0 + (at.0 - self.middle.0) / self.scale.0,
            self.settled.1 + (at.1 - self.middle.1) / self.scale.1,
        )
    }

    /// The settled card's pixel nearest to where the frame's `at` is.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped.
    fn back(&self, at: (f64, f64)) -> (u32, u32) {
        let (x, y) = self.settled_at(at);
        (x.round().max(0.0) as u32, y.round().max(0.0) as u32)
    }
}

/// What `frame` shows of the card whose settled `parts` were read, drawn
/// `px` pixels to a CSS px: each part's window is found in the frame where
/// [`Place`] puts it.
pub(crate) fn measure(frame: &Rgba, parts: &Parts, px: f64) -> Shown {
    let (now, end) = (ink(frame), &parts.ink);
    if now.mass == 0.0 {
        return Shown {
            opacity: 0.0,
            lift: 0.0,
            beside: 0.0,
            scale: (0.0, 0.0),
            bars: Vec::new(),
            fade: 0.0,
        };
    }
    let place = Place::of(&now, end);
    let scale = place.scale;
    // How much of the settled card's `parts` the frame shows, 0 to 1.
    let card = card_colour(frame);
    let shown = |of: &[Part]| {
        let (mut seen, mut whole) = (0.0, 0.0);
        for part in of {
            seen += amount(
                frame,
                card,
                part.toward,
                place.across(part.across),
                place.down(part.down),
            );
            whole += part.whole;
        }
        seen / whole / (scale.0 * scale.1)
    };
    Shown {
        opacity: now.mass / end.mass / (scale.0 * scale.1),
        lift: (now.middle.1 - end.middle.1) / px,
        beside: (now.middle.0 - end.middle.0) / px,
        scale,
        bars: parts
            .marks
            .iter()
            .map(|mark| stand(frame, card, mark, &place))
            .collect(),
        fade: shown(&parts.values),
    }
}

/// How far `frame` is from `settled`: the mean difference of their
/// premultiplied colour and alpha, 0 to 255.
#[allow(clippy::cast_precision_loss)] // Pixel counts.
pub(crate) fn left(frame: &Rgba, settled: &Rgba) -> f64 {
    let pre = |p: &[u8]| {
        let a = u32::from(p[3]);
        [
            u32::from(p[0]) * a / 255,
            u32::from(p[1]) * a / 255,
            u32::from(p[2]) * a / 255,
            a,
        ]
    };
    let w = frame.width.min(settled.width);
    let h = frame.height.min(settled.height);
    let mut sum = 0u64;
    for y in 0..h {
        for x in 0..w {
            let (a, b) = (pre(&frame.pixel(x, y)), pre(&settled.pixel(x, y)));
            sum += a
                .iter()
                .zip(b)
                .map(|(a, b)| u64::from(a.abs_diff(b)))
                .sum::<u64>();
        }
    }
    sum as f64 / (f64::from(w) * f64::from(h) * 4.0).max(1.0)
}

/// Whether two of main's moments differ by what a frame drawn `px` pixels
/// to a CSS px shows: an opacity, growth or values' fade a hundredth apart,
/// a float half a pixel apart, a scale a thousandth apart. Closer moments
/// may draw the same pixels (the last frames at 60 fps, all but settled).
fn apart(a: &Moment, b: &Moment, px: f64) -> bool {
    (a.opacity - b.opacity).abs() > 0.01
        || f64::from((a.lift - b.lift).abs()) * px > 0.5
        || (a.scale - b.scale).abs() > 1e-3
        || (a.grow - b.grow).abs() > 0.01
        || (a.fade - b.fade).abs() > 0.01
}

/// `what` read as `got` where main's is `main`, when it is further from it
/// than `within`; a reading that is no number is off too.
fn off(what: &str, got: f64, main: f64, within: f64) -> Option<String> {
    let near = (got - main).abs() <= within;
    (!near).then(|| format!("{what} {got:.3} (main's {main:.3})"))
}

/// Every way the bars of `shown`, a frame read against the settled card's
/// `parts`, are not grown as main's are at growth `grow`: each bar alone
/// grown by `grow`, up from its base and as wide as it settles.
fn bars_off(shown: &Shown, parts: &Parts, grow: f64) -> Vec<String> {
    let mut wrong = Vec::new();
    for (i, (now, end)) in shown.bars.iter().zip(&parts.stands).enumerate() {
        let bar = i + 1;
        let base = f64::from(parts.bars[i].4) + 0.5;
        // The settled bar's height, in the frame's pixels: where a grown bar
        // is under a pixel tall, where it stands and how wide it is cannot
        // be read.
        let tall = 2.0 * (base - end.row) * shown.scale.1;
        let grown = now.mass / end.mass;
        let reach = (base - now.row) / (base - end.row);
        let width = now.spread / end.spread;
        wrong.extend(off(&format!("bar {bar} grown"), grown, grow, GROW));
        if grow * tall >= 1.0 {
            wrong.extend(off(
                &format!("bar {bar} grown up from its base"),
                reach,
                grow,
                REACH,
            ));
            wrong.extend(off(&format!("bar {bar} as wide"), width, 1.0, WIDTH));
        }
    }
    wrong
}

/// Every way `frames`, an entrance drawn `px` pixels to a CSS px with the
/// settled card last, is not main's `moments`: each frame's card at its
/// moment's opacity, float (down and across) and scale (on each axis), each
/// of its bars grown by its moment's growth, up from its base and as wide
/// as it settles, and its values faded in by its moment's fade; frame 0
/// empty; each frame nearer the settled card than the one before wherever
/// main's moments differ, and none the settled card before main's is.
/// Empty when it is main's, frame for frame.
pub(crate) fn judge(frames: &[Rgba], moments: &[Moment], px: f64) -> Vec<String> {
    let mut faults = Vec::new();
    if frames.len() != moments.len() {
        faults.push(format!(
            "{} frames where main's entrance has {}",
            frames.len(),
            moments.len()
        ));
        return faults;
    }
    let Some(settled) = frames.last() else {
        return faults;
    };
    let parts = match parts(settled) {
        Ok(parts) => parts,
        Err(fault) => {
            faults.push(fault);
            return faults;
        }
    };
    let mut before: Option<(f64, &Moment)> = None;
    for (k, (frame, moment)) in frames.iter().zip(moments).enumerate() {
        if (frame.width, frame.height) != (settled.width, settled.height) {
            faults.push(format!("frame {k} is not the settled card's size"));
            continue;
        }
        let shown = measure(frame, &parts, px);
        if moment.opacity == 0.0 {
            if shown.opacity != 0.0 {
                faults.push(format!("frame {k} shows ink where main's is empty"));
            }
        } else {
            let want = Shown {
                opacity: f64::from(moment.opacity),
                lift: f64::from(moment.lift),
                beside: 0.0,
                scale: (f64::from(moment.scale), f64::from(moment.scale)),
                bars: Vec::new(),
                fade: f64::from(moment.fade),
            };
            let mut wrong: Vec<String> = [
                off("opacity", shown.opacity, want.opacity, OPACITY),
                off("float down", shown.lift, want.lift, lift_within(px)),
                off("float across", shown.beside, want.beside, lift_within(px)),
                off(
                    "scale across",
                    shown.scale.0,
                    want.scale.0,
                    scale_within(parts.ink.spread.0),
                ),
                off(
                    "scale down",
                    shown.scale.1,
                    want.scale.1,
                    scale_within(parts.ink.spread.1),
                ),
                off("values faded in", shown.fade, want.fade, FADE),
            ]
            .into_iter()
            .flatten()
            .collect();
            wrong.extend(bars_off(&shown, &parts, f64::from(moment.grow)));
            if !wrong.is_empty() {
                faults.push(format!("frame {k}: {}", wrong.join(", ")));
            }
        }
        let gone = left(frame, settled);
        if k + 1 < frames.len() && gone == 0.0 && apart(moment, &SETTLED, px) {
            faults.push(format!("frame {k} is the settled card before its time"));
        }
        if let Some((was, prev)) = before
            && apart(prev, moment, px)
            && gone >= was
        {
            faults.push(format!(
                "frame {k} is no nearer the settled card than frame {} ({gone:.3} after {was:.3})",
                k - 1
            ));
        }
        before = Some((gone, moment));
    }
    faults
}

/// A card the server's painter drew, as a terminal is sent it: each
/// entrance frame and the crisp card, decoded, and its rows. The crisp card
/// and the rows name the pictures the composed screen's routes are sent.
#[derive(Clone)]
pub(crate) struct Painted {
    pub frames: Vec<Rgba>,
    pub crisp: Rgba,
    pub rows: u64,
}

/// The cards folder of a fresh cache of this test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tiles-entrance-judge-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `card`'s entrance frames and crisp picture as the cache at `cards`
/// holds them.
pub(crate) fn read(cards: &Path, card: &str) -> Painted {
    let meta: serde_json::Value =
        serde_json::from_slice(&std::fs::read(cards.join(format!("{card}.json"))).unwrap())
            .unwrap();
    let n = meta["frames"].as_u64().unwrap();
    let frames = (0..n)
        .map(|i| {
            let png = std::fs::read(cards.join(format!("{card}-anim-{i:02}.png"))).unwrap();
            decode(&png).unwrap()
        })
        .collect();
    let crisp = decode(&std::fs::read(cards.join(format!("{card}.png"))).unwrap()).unwrap();
    let rows = meta["rows"].as_u64().unwrap();
    Painted {
        frames,
        crisp,
        rows,
    }
}

/// `chart` drawn by the server's painter under `env`, as `tiles run` hands
/// it its environment, into a cache at `dir`: its id and what it drew.
pub(crate) fn painted_into(
    chart: &str,
    env: &BTreeMap<String, String>,
    dir: &Path,
) -> (String, Painted) {
    let look = tiles_mcp::look_from_env(&|k| env.get(k).cloned());
    let painter = EnginePainter::new().unwrap();
    let fetch = |_: Query<'_>, _: Instant| -> Result<Fetched, String> { Err("no fetch".into()) };
    let cache = Cache::open(dir).unwrap();
    let made = card::make(chart, &painter, &fetch, &cache, &look).unwrap();
    let out = read(&dir.join("cards"), &made.id);
    (made.id, out)
}

/// [`painted_into`] a cache of this test's own, removed after.
pub(crate) fn painted(chart: &str, env: &BTreeMap<String, String>, name: &str) -> Painted {
    let dir = scratch(name);
    let (_, out) = painted_into(chart, env, &dir);
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// Pixels to a CSS px in the entrance frames of a card drawn at `scale`:
/// they are drawn at half its resolution, never under 0.5.
pub(crate) fn frame_px(scale: f32) -> f64 {
    f64::from((scale / 2.0).max(0.5))
}

/// The environment `tiles run` gives the server for an entrance of
/// `motion` at `scale`, `split` frames to each of main's.
fn env(scale: &str, motion: crate::motion::Motion, split: u8) -> BTreeMap<String, String> {
    let (frames, _) = motion.frames().unwrap();
    let fps = (split == 3).then(|| (tiles_mcp::FPS_ENV, "60".to_string()));
    [
        ("TILES_COLS", "80".to_string()),
        ("TILES_SCALE", scale.to_string()),
        ("TILES_FRAMES", frames.to_string()),
        ("TILES_MOTION", motion.name().to_string()),
    ]
    .into_iter()
    .chain(fps)
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// The splits the composed screen draws: 50 ms and 60 fps.
fn splits() -> &'static [u8] {
    &[1, 3]
}

/// The server's painter draws main's entrance, frame for frame, at 1x and
/// at 2x, full and reduced, at 50 ms and at 60 fps: what each frame shows,
/// read from its pixels.
#[test]
fn the_painters_frames_are_mains_entrance_frame_for_frame() {
    use crate::motion::Motion;
    // Every look is judged, and every one not main's named.
    let mut wrong = BTreeMap::new();
    for scale in ["1", "2"] {
        for motion in [Motion::On, Motion::Reduce] {
            for &split in splits() {
                let name = format!("{scale}x-{}-split{split}", motion.name());
                let drawn = painted(CHART, &env(scale, motion, split), &name);
                let moments = mains(motion.entrance().unwrap(), split);
                let faults = judge(&drawn.frames, &moments, frame_px(scale.parse().unwrap()));
                if !faults.is_empty() {
                    wrong.insert(name, faults);
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "not main's entrance: {:?}\n{wrong:#?}",
        wrong.keys().collect::<Vec<_>>()
    );
}

/// The judge's own bar: the server's real frames, put out of main's order
/// in each way a painter could, fail it; as drawn, they pass.
#[test]
fn the_judge_fails_an_entrance_out_of_order() {
    use crate::motion::Motion;
    for scale in ["1", "2"] {
        let px = frame_px(scale.parse().unwrap());
        let drawn = painted(CHART, &env(scale, Motion::On, 1), &format!("bar-{scale}"));
        let moments = mains(Entrance::Full, 1);
        let real = drawn.frames;
        assert!(judge(&real, &moments, px).is_empty(), "{scale}x as drawn");
        let n = real.len();
        let mut wrong: Vec<(&str, Vec<Rgba>)> = Vec::new();
        // The moving frames reversed: the card fading out, then snapping in
        // (the fresh reader's `reverse`).
        let mut reversed = real.clone();
        reversed[1..n - 1].reverse();
        wrong.push(("moving frames reversed", reversed));
        // Every frame after the first visible one reversed, the settled one
        // among them (`reverse` as the reader's painter mutant does it).
        let mut tail = real.clone();
        tail[1..].reverse();
        wrong.push(("frames after the first reversed", tail));
        // One frame shown twice, the next lost.
        let mut repeated = real.clone();
        repeated[3] = real[2].clone();
        wrong.push(("a frame repeated", repeated));
        // Two frames swapped, early and late.
        let mut early = real.clone();
        early.swap(2, 3);
        wrong.push(("two early frames swapped", early));
        let mut late = real.clone();
        late.swap(n - 3, n - 2);
        wrong.push(("two late frames swapped", late));
        // The entrance ending on a moving frame, not the settled card.
        let mut unsettled = real.clone();
        unsettled[n - 1] = real[n - 3].clone();
        wrong.push(("the last frame not the settled card", unsettled));
        // The settled card shown early, at main's 350 ms (at 400 ms main's
        // frame is the settled card to within 0.7% of its values' fade).
        let mut snapped = real.clone();
        snapped[n - 3] = real[n - 1].clone();
        wrong.push(("the settled card shown early", snapped));
        for (what, frames) in wrong {
            assert!(
                !judge(&frames, &moments, px).is_empty(),
                "{scale}x: {what} passes the judge"
            );
        }
    }
}

/// Main's moments are ADR-030's numbers on main's own curves, as computed
/// apart from this file and from the engine (a Python bisection of the
/// same curves); and the engine's own entrance is them.
#[test]
fn mains_moments_are_adr_030_on_mains_curves() {
    // Every 50 ms: opacity, float, scale, marks grown, values faded in.
    let every_50: [[f32; 5]; 10] = [
        [0.0, 10.0, 0.985, 0.0, 0.0],
        [0.6022, 5.1821, 0.9922, 0.0, 0.0],
        [0.8769, 2.3514, 0.9965, 0.0, 0.0],
        [0.9660, 0.9927, 0.9985, 0.4218, 0.0],
        [0.9928, 0.3862, 0.9994, 0.7018, 0.0],
        [0.9993, 0.1287, 0.9998, 0.8722, 0.0],
        [1.0, 0.0311, 1.0, 0.9612, 0.0],
        [1.0, 0.0032, 1.0, 0.9950, 0.8769],
        [1.0, 0.0, 1.0, 1.0, 0.9928],
        [1.0, 0.0, 1.0, 1.0, 1.0],
    ];
    let numbers = |m: &Moment| [m.opacity, m.lift, m.scale, m.grow, m.fade];
    let near =
        |got: [f32; 5], want: [f32; 5]| got.iter().zip(want).all(|(g, w)| (g - w).abs() < 5e-4);
    let full = mains(Entrance::Full, 1);
    assert_eq!(
        full.len(),
        10,
        "one frame per 50 ms step begun, and the settled card"
    );
    for (k, (got, want)) in full.iter().zip(every_50).enumerate() {
        assert!(near(numbers(got), want), "{} ms: {got:?}", k * 50);
    }
    // At 60 fps, three frames to each of main's: every third is main's.
    let fine = mains(Entrance::Full, 3);
    assert_eq!(fine.len(), 28);
    for k in 0..9 {
        assert_eq!(fine[3 * k], full[k], "{} ms", k * 50);
    }
    assert!(near(numbers(&fine[1]), [0.2319, 8.1896, 0.9877, 0.0, 0.0]));
    assert!(near(
        numbers(&fine[7]),
        [0.9186, 1.7763, 0.9973, 0.1586, 0.0]
    ));
    assert!(near(numbers(&fine[19]), [1.0, 0.0169, 1.0, 0.9773, 0.4362]));
    // Reduce motion: the settled card fading in over 150 ms on ease-out.
    let reduced = |split: u8, opacities: &[f32]| {
        let got = mains(Entrance::Reduced, split);
        assert_eq!(got.len(), opacities.len() + 1, "split {split}");
        for (m, o) in got.iter().zip(opacities) {
            assert!(near(numbers(m), [*o, 0.0, 1.0, 1.0, 1.0]), "{m:?}");
        }
        assert_eq!(numbers(&got[opacities.len()]), [1.0, 0.0, 1.0, 1.0, 1.0]);
    };
    reduced(1, &[0.0, 0.4883, 0.8438]);
    reduced(
        3,
        &[
            0.0, 0.1776, 0.3397, 0.4883, 0.6230, 0.7422, 0.8438, 0.9245, 0.9792,
        ],
    );
    // The engine's own entrance, the one it draws, is main's.
    let tokens = tokens();
    for entrance in [Entrance::Full, Entrance::Reduced] {
        for split in [1u8, 3] {
            let ours = mains(entrance, split);
            for (k, m) in ours.iter().enumerate().take(ours.len() - 1) {
                #[allow(clippy::cast_precision_loss)] // A frame index.
                let at = 50.0 * k as f32 / f32::from(split);
                let engine = entrance.at(&tokens.motion, at);
                assert!(
                    near(numbers(&engine), numbers(m)),
                    "{entrance:?} at {at} ms: the engine draws {engine:?}, main {m:?}"
                );
            }
        }
    }
}

/// `frame` with each of `which` parts' windows, found in it as the judge
/// finds them, painted over: with the card's colour (`from` none), or
/// with what the settled card `from` shows there.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Colours 0 to 255.
fn painted_over(frame: &Rgba, parts: &Parts, which: &[Part], from: Option<&Rgba>) -> Rgba {
    let place = Place::of(&ink(frame), &parts.ink);
    let mut out = frame.clone();
    for part in which {
        let (across, down) = (place.across(part.across), place.down(part.down));
        for y in 0..out.height {
            for x in 0..out.width {
                let (fx, fy) = (f64::from(x), f64::from(y));
                if fx < across.0 || fx > across.1 || fy < down.0 || fy > down.1 {
                    continue;
                }
                let alpha = out.pixel(x, y)[3];
                let colour = match from {
                    None => parts.card.map(|c| c as u8),
                    Some(settled) => {
                        let (sx, sy) = place.back((fx, fy));
                        let p =
                            settled.pixel(sx.min(settled.width - 1), sy.min(settled.height - 1));
                        [p[0], p[1], p[2]]
                    }
                };
                let i = ((y * out.width + x) * 4) as usize;
                out.data[i..i + 4].copy_from_slice(&[colour[0], colour[1], colour[2], alpha]);
            }
        }
    }
    out
}

/// `frame` moved `dx` pixels to the right.
fn slid(frame: &Rgba, dx: u32) -> Rgba {
    let mut out = frame.clone();
    out.data.fill(0);
    for y in 0..frame.height {
        for x in dx..frame.width {
            let i = ((y * frame.width + x) * 4) as usize;
            out.data[i..i + 4].copy_from_slice(&frame.pixel(x - dx, y));
        }
    }
    out
}

/// `frame` scaled across by `by` about its ink's middle, the nearest pixel
/// taken.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // In the picture.
fn squashed(frame: &Rgba, by: f64) -> Rgba {
    let middle = ink(frame).middle.0;
    let mut out = frame.clone();
    for y in 0..frame.height {
        for x in 0..frame.width {
            let from = (middle + (f64::from(x) - middle) / by).round();
            let p = if (0.0..f64::from(frame.width)).contains(&from) {
                frame.pixel(from as u32, y)
            } else {
                [0; 4]
            };
            let i = ((y * frame.width + x) * 4) as usize;
            out.data[i..i + 4].copy_from_slice(&p);
        }
    }
    out
}

/// The judge's own bar inside the card and beside it: the server's real
/// frames with their values or marks taken out, put in early or halved,
/// the card moved across or squashed on one axis, each fail it.
#[test]
fn the_judge_fails_an_entrance_wrong_inside_the_card_or_across() {
    use crate::motion::Motion;
    for scale in ["1", "2"] {
        let px = frame_px(scale.parse().unwrap());
        let drawn = painted(
            CHART,
            &env(scale, Motion::On, 1),
            &format!("inside-{scale}"),
        );
        let moments = mains(Entrance::Full, 1);
        let real = drawn.frames;
        assert!(judge(&real, &moments, px).is_empty(), "{scale}x as drawn");
        let n = real.len();
        let settled = &real[n - 1];
        let parts = parts(settled).unwrap();
        assert_eq!(parts.marks.len(), 6, "{scale}x: the card's six bars");
        let mut wrong: Vec<(&str, Vec<Rgba>)> = Vec::new();
        let mut with = |what, k: usize, frame: Rgba| {
            let mut frames = real.clone();
            frames[k] = frame;
            wrong.push((what, frames));
        };
        // The values popping in with the settled card: none at 350 ms.
        with(
            "values missing at 350 ms",
            n - 3,
            painted_over(&real[n - 3], &parts, &parts.values, None),
        );
        // The values in before the marks have grown: at 100 ms.
        with(
            "values in at 100 ms",
            2,
            painted_over(&real[2], &parts, &parts.values, Some(settled)),
        );
        // The marks not grown at 200 ms, then popping in.
        with(
            "marks missing at 200 ms",
            4,
            painted_over(&real[4], &parts, &parts.marks, None),
        );
        // The marks grown in full at 100 ms, before they start.
        with(
            "marks grown at 100 ms",
            2,
            painted_over(&real[2], &parts, &parts.marks, Some(settled)),
        );
        // Half the marks at 150 ms: grown on another curve.
        let halves: Vec<Part> = parts.marks.iter().step_by(2).copied().collect();
        with(
            "half the marks at 150 ms",
            3,
            painted_over(&real[3], &parts, &halves, None),
        );
        // The card floating in on a slant: as far across as up at 50 ms.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A few pixels.
        let dx = (f64::from(moments[1].lift) * px).round() as u32;
        with("the card beside its place at 50 ms", 1, slid(&real[1], dx));
        // The card scaled across only, by twice main's shrink at 50 ms.
        let s = f64::from(moments[1].scale);
        with(
            "the card squashed across at 50 ms",
            1,
            squashed(&real[1], (2.0 * s - 1.0) / s),
        );
        for (what, frames) in wrong {
            let faults = judge(&frames, &moments, px);
            assert!(!faults.is_empty(), "{scale}x: {what} passes the judge");
        }
    }
}

/// How the marks of a frame come in: main's way, each bar grown up from its
/// base, or another.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Arrival {
    /// Main's: each bar grown up from its base by the moment's growth.
    Grown,
    /// Every bar at its full height, faded in by the growth: no growth.
    Faded,
    /// Each bar grown down from its top.
    FromTop,
    /// Each bar grown sideways about its middle, at its full height.
    Across,
    /// The left half of the bars grown over the first half of the time, the
    /// right half over the second.
    Staggered,
    /// The bars uncovered left to right, as a line is drawn in.
    Wiped,
}

/// `frame` with each bar of the card repainted as `arrival` shows it once
/// main's marks have grown by `grow`: each pixel of a bar's window, found in
/// the frame as the judge finds it, takes the settled card's colour where
/// the arrival puts it (the bar's, the card's where it puts none), at the
/// frame's own opacity.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // In the picture.
fn arrived(frame: &Rgba, settled: &Rgba, parts: &Parts, grow: f64, arrival: Arrival) -> Rgba {
    let place = Place::of(&ink(frame), &parts.ink);
    let card = card_colour(frame);
    let n = parts.bars.len();
    // The bars' first and last columns, where a wipe starts and ends.
    let from = f64::from(parts.bars[0].1);
    let to = f64::from(parts.bars[n - 1].2) + 1.0;
    let mut out = frame.clone();
    for (i, (&(_, x0, x1, top, base), part)) in parts.bars.iter().zip(&parts.marks).enumerate() {
        let (left, right) = (f64::from(x0), f64::from(x1) + 1.0);
        let (top, base) = (f64::from(top), f64::from(base) + 1.0);
        let middle = f64::midpoint(left, right);
        let grow = match arrival {
            Arrival::Staggered if 2 * i < n => (2.0 * grow).min(1.0),
            Arrival::Staggered => (2.0 * grow - 1.0).max(0.0),
            _ => grow,
        };
        let (across, down) = (place.across(part.across), place.down(part.down));
        // The window's pixels, as `amount` takes them.
        let span = |(a, b): Span, most: u32| {
            let a = a.ceil().max(0.0) as u32;
            a..((b.floor().max(-1.0) + 1.0).min(f64::from(most)) as u32).max(a)
        };
        for y in span(down, out.height) {
            for x in span(across, out.width) {
                let (fx, fy) = (f64::from(x), f64::from(y));
                // The settled card's point under this pixel's middle.
                let sx = place.settled.0 + (fx + 0.5 - place.middle.0) / place.scale.0;
                let sy = place.settled.1 + (fy + 0.5 - place.middle.1) / place.scale.1;
                // Where the arrival takes this point's colour from, and how
                // much of it.
                let (sx, sy, much) = match arrival {
                    Arrival::Grown | Arrival::Staggered if grow > 0.0 => {
                        (sx, base - (base - sy) / grow, 1.0)
                    }
                    Arrival::Grown | Arrival::Staggered => (sx, f64::NAN, 1.0),
                    Arrival::Faded => (sx, sy, grow),
                    Arrival::FromTop if grow > 0.0 => (sx, top + (sy - top) / grow, 1.0),
                    Arrival::Across if grow > 0.0 => (middle + (sx - middle) / grow, sy, 1.0),
                    Arrival::FromTop | Arrival::Across => (f64::NAN, sy, 1.0),
                    Arrival::Wiped => {
                        let reveal = from + (to - from) * grow;
                        (if sx < reveal { sx } else { f64::NAN }, sy, 1.0)
                    }
                };
                let inside = (left..right).contains(&sx) && (top..base).contains(&sy);
                let colour: [f64; 3] = if inside {
                    let bar = rgb(settled.pixel(sx as u32, sy as u32));
                    std::array::from_fn(|c| card[c] + much * (bar[c] - card[c]))
                } else {
                    card
                };
                let alpha = out.pixel(x, y)[3];
                let i = ((y * out.width + x) * 4) as usize;
                out.data[i..i + 4].copy_from_slice(&[
                    colour[0].round() as u8,
                    colour[1].round() as u8,
                    colour[2].round() as u8,
                    alpha,
                ]);
            }
        }
    }
    out
}

/// The judge's own bar for the marks: the server's real frames with every
/// bar repainted as it would stand had the marks come in another way, each
/// fail it, at 1x and 2x, at 50 ms and 60 fps; repainted main's way, they
/// pass.
#[test]
fn the_judge_fails_marks_that_arrive_another_way() {
    use crate::motion::Motion;
    // Every look and every arrival is tried, and each that passes named.
    let mut passed = Vec::new();
    for scale in ["1", "2"] {
        let px = frame_px(scale.parse().unwrap());
        for &split in splits() {
            let look = format!("{scale}x split {split}");
            let drawn = painted(
                CHART,
                &env(scale, Motion::On, split),
                &format!("arrive-{scale}-{split}"),
            );
            let moments = mains(Entrance::Full, split);
            let real = drawn.frames;
            let settled = &real[real.len() - 1];
            let parts = parts(settled).unwrap();
            let frames = |arrival| -> Vec<Rgba> {
                real.iter()
                    .zip(&moments)
                    .map(|(frame, m)| {
                        if m.opacity == 0.0 || m.grow >= 1.0 {
                            frame.clone()
                        } else {
                            arrived(frame, settled, &parts, f64::from(m.grow), arrival)
                        }
                    })
                    .collect()
            };
            let faults = judge(&frames(Arrival::Grown), &moments, px);
            assert!(
                faults.is_empty(),
                "{look}: main's growth, repainted: {faults:#?}"
            );
            for arrival in [
                Arrival::Faded,
                Arrival::FromTop,
                Arrival::Across,
                Arrival::Staggered,
                Arrival::Wiped,
            ] {
                if judge(&frames(arrival), &moments, px).is_empty() {
                    passed.push(format!("{look}: marks {arrival:?}"));
                }
            }
        }
    }
    assert!(passed.is_empty(), "these pass the judge: {passed:#?}");
}
