//! What `tiles pane` reads and draws beyond a card (ADR-063, ADR-065): the
//! hover overlay, two small pictures, a mark's outline and its tooltip,
//! placed above the card so the card itself is never sent again on hover;
//! the legend entries a click toggles; and a grid of text, the
//! stress scene that prices a table before a table form exists. None of
//! them touches how a card is laid out or drawn.

use skia_safe::Rect;

use crate::Options;
use crate::color::Rgba;
use crate::hit::Hit;
use crate::scene::{Anchor, Corners, Emphasis, Item, Part, Scene, Shape};
use crate::text::{Fonts, Style};
use crate::tokens::Tokens;

/// A pane card's side margin in CSS pixels (ADR-204): two columns and two
/// pixels in on an eight-pixel cell, so two cards side by side stand
/// 2 + 8 + 2 = 12 px apart.
pub const PANE_CARD_MARGIN_X: f32 = 2.0;
/// A pane card's top margin in CSS pixels (ADR-204): four above the box, so
/// two cards one above the other stand 8 + 4 = 12 px apart.
pub const PANE_CARD_MARGIN_TOP: f32 = 4.0;
/// A pane card's bottom margin in CSS pixels (ADR-204).
pub const PANE_CARD_MARGIN_BOTTOM: f32 = 8.0;
/// A pane card's padding inside its border in CSS pixels (ADR-204).
pub const PANE_CARD_PADDING: f32 = 12.0;
/// A pane card's corner radius in CSS pixels (ADR-204).
pub const PANE_CARD_RADIUS: f32 = 10.0;
/// A pane card title's weight (ADR-117, ADR-204), one step under the pane's
/// heading whatever the tokens say.
pub const PANE_CARD_TITLE_WEIGHT: u16 = 500;
/// A pane card title's tracking in em (ADR-117, ADR-204), whatever the
/// tokens say.
pub const PANE_CARD_TITLE_TRACKING_EM: f32 = -0.01;
/// How far a light theme's pane card edge moves from `line` towards `ink`
/// (ADR-204), so the card stands firmer against the page.
pub const PANE_CARD_EDGE_MIX: f32 = 0.05;
/// A light theme pane card's single shadow: its drop in CSS pixels (ADR-204).
pub const PANE_SHADOW_DY: f32 = 1.0;
/// A light theme pane card's single shadow: its blur radius in CSS pixels
/// (ADR-204).
pub const PANE_SHADOW_BLUR: f32 = 2.0;
/// A light theme pane card's single shadow: its black opacity (ADR-204).
pub const PANE_SHADOW_ALPHA: f32 = 0.08;
/// The pane heading's title size in CSS pixels (ADR-117, ADR-204).
pub const PANE_HEADING_SIZE: f32 = 18.0;
/// The pane heading's title line height in CSS pixels (ADR-117, ADR-204).
pub const PANE_HEADING_LINE: f32 = 24.0;
/// The pane heading's title weight (ADR-117, ADR-204).
pub const PANE_HEADING_WEIGHT: u16 = 600;
/// The pane heading's title tracking in em (ADR-117, ADR-204).
pub const PANE_HEADING_TRACKING_EM: f32 = -0.015;
/// The pane heading's note size in CSS pixels (ADR-117, ADR-204).
pub const PANE_NOTE_SIZE: f32 = 12.0;
/// The pane heading's note line height in CSS pixels (ADR-117, ADR-204).
pub const PANE_NOTE_LINE: f32 = 16.0;
/// The pane heading's note weight (ADR-117, ADR-204).
pub const PANE_NOTE_WEIGHT: u16 = 400;
/// A waiting card's words: size, line height and the gap under their title,
/// in CSS pixels, and the weight of what could not be read (ADR-220).
pub const PANE_WAIT_SIZE: f32 = 12.0;
/// A waiting card's line height in CSS pixels (ADR-220).
pub const PANE_WAIT_LINE: f32 = 16.0;
/// The weight of a failed card's `what` line (ADR-220).
pub const PANE_WAIT_WHAT_WEIGHT: u16 = 500;
/// The weight of a waiting card's words and a failed card's `why` (ADR-220).
pub const PANE_WAIT_WEIGHT: u16 = 400;
/// A failed card's dot diameter and its gap before `what`, in CSS pixels
/// (ADR-220).
pub const PANE_WAIT_DOT: f32 = 6.0;
/// The gap between a failed card's dot and its `what`, in CSS pixels
/// (ADR-220).
pub const PANE_WAIT_DOT_GAP: f32 = 6.0;

/// The tokens a pane card is laid out on (ADR-204): the pane's own fixed
/// margins, padding, corner radius and title type, whatever the tokens say.
/// A chat card takes the tokens unchanged.
pub(crate) fn card_tokens(tokens: &Tokens, pane: bool) -> std::borrow::Cow<'_, Tokens> {
    if !pane {
        return std::borrow::Cow::Borrowed(tokens);
    }
    let mut out = tokens.clone();
    out.card.margin_x = PANE_CARD_MARGIN_X;
    out.card.margin_top = PANE_CARD_MARGIN_TOP;
    out.card.margin_bottom = PANE_CARD_MARGIN_BOTTOM;
    out.card.padding = PANE_CARD_PADDING;
    out.card.radius = PANE_CARD_RADIUS;
    out.text.title_weight = PANE_CARD_TITLE_WEIGHT;
    out.text.title_tracking_em = PANE_CARD_TITLE_TRACKING_EM;
    std::borrow::Cow::Owned(out)
}

/// Most tooltip lines drawn.
pub const MAX_TIP_LINES: usize = 6;
/// The tooltip's first line, the mark's name: size and line height.
const TIP_HEAD: (f32, f32) = (12.5, 17.0);
/// Each `name value` line under it.
const TIP_ROW: (f32, f32) = (12.0, 18.0);
/// The hint line at the foot.
const TIP_HINT: (f32, f32) = (11.0, 15.0);
/// Space inside the tooltip's box.
const TIP_PAD: (f32, f32) = (11.0, 9.0);
/// Space above and below the rule under the name.
const TIP_RULE: (f32, f32) = (8.0, 7.0);
/// The swatch before the name, and the space after it.
const TIP_SWATCH: (f32, f32) = (9.0, 7.0);
/// Least space between a name and its value.
const TIP_KV_GAP: f32 = 18.0;
/// Narrowest tooltip.
const TIP_MIN_W: f32 = 168.0;
/// The tooltip's corner radius.
const TIP_RADIUS: f32 = 8.0;
/// Space between the mark's outline and the tooltip.
const TIP_GAP: f32 = 6.0;
/// How far the tooltip's left edge sits left of the pointer.
const TIP_LEAD: f32 = 12.0;
/// The widest and tallest ring box a tooltip could hide whole, a point's:
/// the tooltip leaves such a ring clear before the card's labels.
const TIP_HIDES: f32 = 24.0;
/// How far the ring stands off the mark (ADR-070).
const RING_OUT: f32 = 2.0;
/// The ring's width: one CSS pixel.
const RING: f32 = 1.0;
/// The ring's opacity on a hovered mark that is not focused.
const RING_HOVER: f32 = 0.6;
/// The ring's corner radius round a mark that has none of its own.
const RING_RADIUS: f32 = 3.0;
/// The opacity of the white wash over a hovered mark.
const LIGHTEN: f32 = 0.12;
/// How far a focus moves the other marks towards the card.
const DIM: f32 = 0.3;
/// The tooltip's shadow: drop, spread, opacity.
const SHADOW: (f32, f32, f32) = (4.0, 4.0, 0.3);

/// What the pane knows about a hover beyond the mark: where the pointer
/// is across the card, in CSS pixels from the tile's left, which the
/// tooltip starts just left of; and a hint for its foot, such as what a
/// click would do.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cue<'a> {
    /// The pointer's x in CSS pixels from the tile's left.
    pub pointer_x: Option<f32>,
    /// The hint line.
    pub hint: Option<&'a str>,
    /// Whether the mark is the value a click focused, which rings it in
    /// the full accent rather than at [`RING_HOVER`].
    pub focused: bool,
}

/// One picture of a hover overlay in device pixels: where it goes on its
/// card, from the card tile's top left, and its scene, ready to draw at
/// the same scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Left edge, in device pixels from the tile's left.
    pub left: i32,
    /// Top edge, in device pixels from the tile's top.
    pub top: i32,
    /// The picture, its own origin at (`left`, `top`) over the tile.
    pub scene: Scene,
}

/// A hover overlay: the mark's ring and the tooltip as two tight
/// pictures, so the space between them is neither drawn nor sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Overlay {
    /// The ring round the mark.
    pub ring: Piece,
    /// The tooltip.
    pub tip: Piece,
}

/// `items`, drawn in CSS pixels over `card`, as one picture covering
/// `bounds` cut to the tile, at device `scale`.
#[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i32::MAX.
fn piece(card: &Scene, bounds: Rect, scale: f32, items: Vec<Item>) -> Piece {
    let tile = Rect::from_wh(card.width, card.height);
    let mut px = Rect::from_ltrb(
        (bounds.left.max(tile.left) * scale).floor(),
        (bounds.top.max(tile.top) * scale).floor(),
        (bounds.right.min(tile.right) * scale).ceil(),
        (bounds.bottom.min(tile.bottom) * scale).ceil(),
    );
    if px.width() < 1.0 || px.height() < 1.0 {
        px = Rect::from_xywh(px.left, px.top, 1.0, 1.0);
    }
    let (dx, dy) = (px.left / scale, px.top / scale);
    let (width, height) = (px.width() / scale, px.height() / scale);
    Piece {
        left: px.left as i32,
        top: px.top as i32,
        scene: Scene {
            form: "overlay".into(),
            theme: card.theme,
            width,
            height,
            card: Rect::from_wh(width, height),
            boxed: false,
            pane: false,
            plot: Rect::from_wh(width, height),
            y_axis: false,
            fit: None,
            items: items
                .into_iter()
                .map(|mut i| {
                    i.shift(-dx, -dy);
                    i
                })
                .collect(),
        },
    }
}

#[allow(clippy::cast_precision_loss)] // Pixel coordinates far below 2^24.
fn css(px: i32, scale: f32) -> f32 {
    px as f32 / scale
}

/// One tooltip as laid out: the mark's name, its `name value` lines and
/// the hint, with the box they need.
struct Tip<'a> {
    head: &'a str,
    rows: Vec<(&'a str, &'a str)>,
    hint: Option<&'a str>,
    w: f32,
    h: f32,
}

fn head_style() -> Style {
    Style::new(TIP_HEAD.0, 600)
}

fn key_style() -> Style {
    Style::new(TIP_ROW.0, 400)
}

fn value_style() -> Style {
    Style::new(TIP_ROW.0, 600).tabular()
}

fn hint_style() -> Style {
    Style::new(TIP_HINT.0, 400)
}

/// The tooltip for a hit's `name: value` lines: the first line's value
/// names the mark, the rest stand as name and value.
fn tip<'a>(fonts: &Fonts, text: &'a str, hint: Option<&'a str>, card_w: f32) -> Tip<'a> {
    let split = |l: &'a str| l.split_once(": ").unwrap_or((l, ""));
    let mut lines = text.lines().take(MAX_TIP_LINES);
    let head = lines.next().map_or("", |l| {
        let (k, v) = split(l);
        if v.is_empty() { k } else { v }
    });
    let rows: Vec<(&str, &str)> = lines.map(split).collect();
    let head_w = TIP_SWATCH.0 + TIP_SWATCH.1 + fonts.width(head, head_style());
    let row_w = rows
        .iter()
        .map(|(k, v)| fonts.width(k, key_style()) + TIP_KV_GAP + fonts.width(v, value_style()))
        .fold(0.0, f32::max);
    let hint_w = hint.map_or(0.0, |h| fonts.width(h, hint_style()));
    let w = (head_w.max(row_w).max(hint_w) + 2.0 * TIP_PAD.0)
        .max(TIP_MIN_W)
        .min(card_w);
    let mut h = 2.0 * TIP_PAD.1 + TIP_HEAD.1;
    if !rows.is_empty() {
        #[allow(clippy::cast_precision_loss)] // At most MAX_TIP_LINES.
        let n = rows.len() as f32;
        h += TIP_RULE.0 + 1.0 + TIP_RULE.1 + n * TIP_ROW.1;
    }
    if hint.is_some() {
        h += 6.0 + TIP_HINT.1;
    }
    Tip {
        head,
        rows,
        hint,
        w,
        h,
    }
}

/// Whether `item` is a bar, a box or a dot: a shape a ring can follow.
fn ringed(item: &Item) -> bool {
    matches!(item.shape, Shape::Rect { .. } | Shape::Circle { .. })
}

/// `seed` and the bars, boxes and dots of its row whose boxes meet it,
/// directly or through one another, `seed` first: the marks one ring goes
/// round. A row's marks that sit apart, a big number's target bar and its
/// sparkline's last point, a box and its outlier, a dumbbell's two dots,
/// fall in groups of their own.
fn cluster<'a>(card: &'a Scene, seed: &'a Item) -> Vec<&'a Item> {
    let meets = |a: Rect, b: Rect| {
        a.left <= b.right && b.left <= a.right && a.top <= b.bottom && b.top <= a.bottom
    };
    let mut rest: Vec<&Item> = card
        .items
        .iter()
        .filter(|i| i.part == Part::Mark && i.datum.is_some() && i.datum == seed.datum)
        .filter(|i| ringed(i) && !std::ptr::eq(*i, seed))
        .collect();
    let mut group = vec![seed];
    let mut k = 0;
    while k < group.len() {
        let b = group[k].bounds();
        let (near, far): (Vec<&Item>, Vec<&Item>) =
            rest.into_iter().partition(|i| meets(b, i.bounds()));
        group.extend(near);
        rest = far;
        k += 1;
    }
    group
}

/// The one mark a [`cluster`] is ringed and washed by, for focus and hover
/// alike: when every one is a dot, the largest (the first of equals), so a
/// named point's larger dot stands for its smaller one; otherwise one
/// rectangle round all of them, in the largest one's colour, rounded by the
/// largest radius among them and square only at a corner every one of them
/// leaves square, so a range band's inner band and middle dot share its
/// outer band's ring wherever they reach.
fn ring_mark(group: &[&Item]) -> Item {
    let area = |i: &Item| i.bounds().width() * i.bounds().height();
    let largest = group[1..].iter().fold(
        group[0],
        |best, &i| {
            if area(i) > area(best) { i } else { best }
        },
    );
    if group.len() == 1
        || group
            .iter()
            .all(|i| matches!(i.shape, Shape::Circle { .. }))
    {
        return largest.clone();
    }
    let mut bounds = largest.bounds();
    let mut radius: f32 = 0.0;
    let mut round = [false; 4];
    for m in group {
        let b = m.bounds();
        bounds = Rect::from_ltrb(
            bounds.left.min(b.left),
            bounds.top.min(b.top),
            bounds.right.max(b.right),
            bounds.bottom.max(b.bottom),
        );
        let (r, corners) = match m.shape {
            Shape::Rect {
                rect,
                radius,
                corners,
            } => (
                radius.min(rect.width() / 2.0).min(rect.height() / 2.0),
                corners,
            ),
            Shape::Circle { r, .. } => (r, Corners::All),
            _ => continue,
        };
        if r > 0.0 {
            radius = radius.max(r);
            for (k, v) in corner_radii(corners, 1.0, 0.0).into_iter().enumerate() {
                round[k] |= v > 0.0;
            }
        }
    }
    let corners = match round {
        [true, true, false, false] => Corners::Top,
        [false, false, true, true] => Corners::Bottom,
        [false, true, true, false] => Corners::Right,
        [true, false, false, true] => Corners::Left,
        _ => Corners::All,
    };
    let mut mark = largest.clone();
    mark.shape = Shape::Rect {
        rect: bounds,
        radius,
        corners,
    };
    mark
}

/// The mark `hit` lights at device `scale`: the [`ring_mark`] of the
/// [`cluster`] round the item under the pointer when it is a bar, a box or
/// a dot (a drawn one before an undrawn one at the same place, so a line
/// chart's undrawn point is ringed only where nothing is drawn), else round
/// the row's first bar, box or dot, so a lollipop's stem or a value label
/// lights the head. Never a series line or a stem.
fn mark_item(card: &Scene, hit: &Hit, scale: f32) -> Option<Item> {
    let row = hit.row?;
    let under = || {
        card.items
            .iter()
            .filter(move |i| i.datum == Some(row))
            .filter(move |i| crate::hit::target(i, scale).as_ref() == Some(hit))
    };
    let seed = under()
        .find(|i| i.part == Part::Mark && ringed(i))
        .or_else(|| under().next().filter(|i| ringed(i)))
        .or_else(|| {
            card.items
                .iter()
                .filter(|i| i.part == Part::Mark && i.datum == Some(row))
                .find(|i| ringed(i))
        })?;
    Some(ring_mark(&cluster(card, seed)))
}

/// The colour the card draws `hit`'s mark in, for the tooltip's swatch.
fn mark_colour(card: &Scene, hit: &Hit, scale: f32) -> Option<Rgba> {
    mark_item(card, hit, scale).map(|i| i.color)
}

/// The ring round `item`, [`RING_OUT`] off its edge and following its
/// shape: a circle round a dot, a rectangle round a bar whose rounded
/// corners are the bar's grown by the gap and whose square corners take
/// the gap's radius alone; `None` for a mark of another shape.
fn ring_path(item: &Item) -> Option<Vec<(f32, f32)>> {
    let off = RING_OUT + RING / 2.0;
    match &item.shape {
        Shape::Rect {
            rect,
            radius,
            corners,
        } => {
            let round = radius
                .min(rect.width() / 2.0)
                .min(rect.height() / 2.0)
                .max(0.0)
                + off;
            Some(rounded(
                rect.with_outset((off, off)),
                corner_radii(*corners, round, off),
            ))
        }
        Shape::Circle { cx, cy, r } => Some(circle(*cx, *cy, r + off)),
        _ => None,
    }
}

/// Each corner's radius in Skia's order (top left, top right, bottom
/// right, bottom left): `round` where `corners` rounds it, else `square`.
fn corner_radii(corners: Corners, round: f32, square: f32) -> [f32; 4] {
    let (v, z) = (round, square);
    match corners {
        Corners::Top => [v, v, z, z],
        Corners::Bottom => [z, z, v, v],
        Corners::Right => [z, v, v, z],
        Corners::Left => [v, z, z, v],
        Corners::All => [v, v, v, v],
    }
}

/// A closed circle of radius `r` round `cx`, `cy`, as points.
fn circle(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    const STEPS: usize = 32;
    (0..=STEPS)
        .map(|s| {
            #[allow(clippy::cast_precision_loss)] // A handful of steps.
            let a = (360.0 * s as f32 / STEPS as f32).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Room the ring leaves round a value label it passes.
const LABEL_GAP: f32 = 1.5;

/// `path` cut into the runs that stay outside every box in `holes`, each
/// segment walked a CSS pixel at a time: the ring broken where it would
/// pass under a value label, so it never draws over one (ADR-070).
fn gapped(path: &[(f32, f32)], holes: &[Rect]) -> Vec<Vec<(f32, f32)>> {
    if holes.is_empty() {
        return vec![path.to_vec()];
    }
    let inside = |(x, y): (f32, f32)| {
        holes
            .iter()
            .any(|h| x >= h.left && x <= h.right && y >= h.top && y <= h.bottom)
    };
    let mut runs = Vec::new();
    let mut run: Vec<(f32, f32)> = Vec::new();
    for pair in path.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        // A segment's length in whole pixels: positive, and far below 2^24.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (x1 - x0).hypot(y1 - y0).ceil().clamp(1.0, 10_000.0) as usize;
        for s in 0..=steps {
            #[allow(clippy::cast_precision_loss)] // A few hundred steps.
            let t = s as f32 / steps as f32;
            let p = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
            if inside(p) {
                if run.len() > 1 {
                    runs.push(std::mem::take(&mut run));
                }
                run.clear();
            } else {
                run.push(p);
            }
        }
    }
    if run.len() > 1 {
        runs.push(run);
    }
    runs
}

/// The box round `points`.
fn bounds_of(points: &[(f32, f32)]) -> Rect {
    let (mut l, mut t, mut r, mut b) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(x, y) in points {
        l = l.min(x);
        t = t.min(y);
        r = r.max(x);
        b = b.max(y);
    }
    Rect::from_ltrb(l, t, r, b)
}

/// The box a text item's glyphs cover: from its cap height down to a
/// little under its baseline.
fn text_box(fonts: &Fonts, item: &Item) -> Option<Rect> {
    let Shape::Text {
        text,
        x,
        y,
        style,
        anchor,
    } = &item.shape
    else {
        return None;
    };
    let w = fonts.width(text, *style);
    let left = match anchor {
        Anchor::Start => *x,
        Anchor::Middle => x - w / 2.0,
        Anchor::End => x - w,
    };
    Some(Rect::from_ltrb(
        left,
        y - 0.75 * style.size,
        left + w,
        y + 0.2 * style.size,
    ))
}

/// `card` with a value focused (ADR-070): each mark the highlight names
/// gets a one-pixel ring in the accent, broken round any value label it
/// passes, one per group of a row's marks that meet ([`cluster`]), and
/// every other mark moves a
/// little towards the card. A card whose highlight
/// names no mark is returned as it is.
pub(crate) fn focus(tokens: &Tokens, fonts: &Fonts, card: &Scene) -> Scene {
    if !card
        .items
        .iter()
        .any(|i| i.part == Part::Mark && i.highlighted)
    {
        return card.clone();
    }
    let pal = tokens.palette(card.theme);
    let labels: Vec<Rect> = card
        .items
        .iter()
        .filter(|i| i.part == Part::Value)
        .filter_map(|i| text_box(fonts, i))
        .map(|b| b.with_outset((LABEL_GAP, LABEL_GAP)))
        .collect();
    let mut out = card.clone();
    let mut rings = Vec::new();
    let mut rung: Vec<&Item> = Vec::new();
    for (item, drawn) in card.items.iter().zip(&mut out.items) {
        if item.part != Part::Mark {
            continue;
        }
        if !item.highlighted {
            drawn.color = item.color.mix(pal.card, DIM);
            continue;
        }
        if !ringed(item) || rung.iter().any(|r| std::ptr::eq(*r, item)) {
            continue;
        }
        let group = cluster(card, item);
        if let Some(path) = ring_path(&ring_mark(&group)) {
            for run in gapped(&path, &labels) {
                rings.push(line(run, RING, pal.accent).lifted(true));
            }
        }
        rung.extend(group);
    }
    out.items.extend(rings);
    out
}

/// The boxes a tooltip must leave clear: the card's title and the line
/// under it, and every value label, each with a little room round it.
fn keep_clear(fonts: &Fonts, card: &Scene) -> Vec<Rect> {
    card.items
        .iter()
        .filter(|i| matches!(i.part, Part::Title | Part::Subtitle | Part::Value))
        .filter_map(|i| match &i.shape {
            Shape::Text {
                text,
                x,
                y,
                style,
                anchor,
            } => {
                let w = fonts.width(text, *style);
                let left = match anchor {
                    Anchor::Start => *x,
                    Anchor::Middle => x - w / 2.0,
                    Anchor::End => x - w,
                };
                Some(
                    Rect::from_ltrb(left, y - style.size, left + w, y + 0.3 * style.size)
                        .with_outset((2.0, 2.0)),
                )
            }
            _ => None,
        })
        .collect()
}

/// The box a tooltip at `left`, `top` covers with its hairline and shadow.
fn footprint(left: f32, top: f32, w: f32, h: f32) -> Rect {
    Rect::from_ltrb(
        left - SHADOW.1,
        top - 1.0,
        left + w + SHADOW.1,
        top + h + SHADOW.0 + SHADOW.1,
    )
}

/// Whether `f` meets none of the boxes in `clear`.
fn leaves_clear(clear: &[Rect], f: Rect) -> bool {
    clear
        .iter()
        .all(|c| f.right <= c.left || c.right <= f.left || f.bottom <= c.top || c.bottom <= f.top)
}

/// The inside of `card`'s border, `border` wide, in CSS pixels from the
/// tile's top left: the card itself when it draws no box. A tooltip's
/// picture stays in it (ADR-070).
#[must_use]
pub fn inside(card: &Scene, border: f32) -> Rect {
    if card.boxed {
        card.card.with_inset((border, border))
    } else {
        card.card
    }
}

/// Where on a card a `w` by `h` tooltip's left and top may go, each as a
/// `lo..=hi` range.
struct Room {
    left: (f32, f32),
    top: (f32, f32),
}

impl Room {
    /// Every place on `card` whose [`footprint`], hairline and shadow
    /// included, stays inside the card's border, `border` wide. Along an
    /// axis the card is too small for, a tooltip wider than the card's
    /// inside or taller, the tile's room along it ([`Room::tile`]).
    fn of(card: &Scene, border: f32, (w, h): (f32, f32)) -> Room {
        let inner = inside(card, border);
        let f = footprint(0.0, 0.0, w, h);
        let span = |lo: f32, hi: f32, tile: f32| if lo <= hi { (lo, hi) } else { (0.0, tile) };
        Room {
            left: span(inner.left - f.left, inner.right - f.right, card.width - w),
            top: span(inner.top - f.top, inner.bottom - f.bottom, card.height - h),
        }
    }

    /// Every place on `card` that keeps the tooltip itself inside the tile,
    /// its margin round the card included.
    fn tile(card: &Scene, (w, h): (f32, f32)) -> Room {
        Room {
            left: (0.0, card.width - w),
            top: (0.0, card.height - h),
        }
    }

    /// Whether a tooltip may go at `left`, `top`.
    fn holds(&self, (left, top): (f32, f32)) -> bool {
        (self.left.0..=self.left.1).contains(&left) && (self.top.0..=self.top.1).contains(&top)
    }

    /// `left` moved into the room, or to its low end when there is none.
    fn fit_left(&self, left: f32) -> f32 {
        left.min(self.left.1).max(self.left.0)
    }

    /// `top` moved into the room, or to its low end when there is none.
    fn fit_top(&self, top: f32) -> f32 {
        top.min(self.top.1).max(self.top.0)
    }
}

/// The place in `lo..=hi` nearest `pref`, a pixel at a time, where `free`
/// holds.
fn nearest(lo: f32, hi: f32, pref: f32, free: impl Fn(f32) -> bool) -> Option<f32> {
    if hi < lo {
        return None;
    }
    let pref = pref.clamp(lo, hi);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // A tile's span.
    let steps = (hi - lo).ceil() as usize;
    (0..=steps).find_map(|d| {
        #[allow(clippy::cast_precision_loss)] // At most a tile's span.
        let d = d as f32;
        [pref - d, pref + d]
            .into_iter()
            .find(|at| (lo..=hi).contains(at) && free(*at))
    })
}

/// The clear place for a `w` by `h` tooltip anywhere in `room` nearest
/// `pref`, or `None` when the boxes in `clear` leave none. If any place is
/// clear, one is whose left and top each sit at the room's edge or just
/// past a box's edge (slide a clear tooltip left, then up, until it
/// stops), so only those are tried.
fn anywhere(
    clear: &[Rect],
    room: &Room,
    (w, h): (f32, f32),
    pref: (f32, f32),
    free: impl Fn(f32, f32) -> bool,
) -> Option<(f32, f32)> {
    let lefts = clear
        .iter()
        .flat_map(|c| [c.right + SHADOW.1, c.left - w - SHADOW.1])
        .chain([room.left.0, room.left.1, room.fit_left(pref.0)]);
    let tops: Vec<f32> = clear
        .iter()
        .flat_map(|c| [c.bottom + 1.0, c.top - h - SHADOW.0 - SHADOW.1])
        .chain([room.top.0, room.top.1, room.fit_top(pref.1)])
        .collect();
    lefts
        .flat_map(|l| tops.iter().map(move |&t| (l, t)))
        .filter(|&at| room.holds(at))
        .filter(|&(l, t)| free(l, t))
        .min_by(|a, b| {
            let d = |(l, t): (f32, f32)| (l - pref.0).powi(2) + (t - pref.1).powi(2);
            d(*a).total_cmp(&d(*b))
        })
}

/// Where a `w` by `h` tooltip for the mark `mark`, outlined by `ring`,
/// goes on `card` (ADR-070): inside the card's border, `border` wide
/// ([`Room::of`]), where it leaves the card's title and value labels clear
/// there; else, where only the tile's margin round the card leaves them
/// clear, in the tile ([`Room::tile`]); else inside the border, covering a
/// label either way.
fn place_tip(
    fonts: &Fonts,
    (card, border): (&Scene, f32),
    (mark, ring): (Rect, Rect),
    (w, h): (f32, f32),
    pref_left: f32,
) -> (f32, f32) {
    let clear = keep_clear(fonts, card);
    let free = |(left, top): (f32, f32)| leaves_clear(&clear, footprint(left, top, w, h));
    let place = |room: &Room| place_in(card, &clear, room, (mark, ring), (w, h), pref_left);
    let inside = place(&Room::of(card, border, (w, h)));
    if free(inside) {
        return inside;
    }
    let tile = place(&Room::tile(card, (w, h)));
    if free(tile) { tile } else { inside }
}

/// Where in `room` on `card` a `w` by `h` tooltip for the mark `mark`,
/// outlined by `ring`, goes: below the mark, from `pref_left`; else beside
/// it, on the side with more room, inside the plot's width, from the plot's
/// top down to the axis labels under it; else inside the mark's
/// upper part when the mark is wide and tall enough; else the clear place
/// in the room nearest `pref_left` just below the mark, leaving the ring
/// clear too where some place can; each only where it leaves the boxes in
/// `clear`, the card's title and value labels, clear. A ring no bigger than
/// [`TIP_HIDES`], which the tooltip could hide whole, it then keeps clear
/// before the labels. When none does, below the mark, or above it when the
/// room has none below, or beside it when the room has none for either.
fn place_in(
    card: &Scene,
    clear: &[Rect],
    room: &Room,
    (mark, ring): (Rect, Rect),
    (w, h): (f32, f32),
    pref_left: f32,
) -> (f32, f32) {
    let free = |left: f32, top: f32| leaves_clear(clear, footprint(left, top, w, h));
    let reach = RING + 1.0 + TIP_GAP;
    let below = ring.bottom + reach;
    let fits_below = (room.top.0..=room.top.1).contains(&below);
    if fits_below
        && let Some(left) = nearest(room.left.0, room.left.1, pref_left, |l| free(l, below))
    {
        return (left, below);
    }
    let plot = card.plot;
    let right = ring.right + reach;
    let left = ring.left - reach - w;
    let mut sides = [
        (plot.right - ring.right, right, right + w <= plot.right),
        (ring.left - plot.left, left, left >= plot.left),
    ];
    if sides[1].0 > sides[0].0 {
        sides.swap(0, 1);
    }
    let lo = plot.top.max(room.top.0);
    for (_, left, fits) in sides {
        let fits = fits && (room.left.0..=room.left.1).contains(&left);
        if fits && let Some(top) = nearest(lo, room.top.1, ring.top, |t| free(left, t)) {
            return (left, top);
        }
    }
    let inside = (mark.center_x() - w / 2.0, mark.top + TIP_GAP);
    if mark.width() >= w + 2.0 * TIP_GAP
        && inside.1 + h <= mark.bottom
        && room.holds(inside)
        && free(inside.0, inside.1)
    {
        return inside;
    }
    // Placed anywhere, the tooltip could land on the mark and its ring.
    let ringed = [ring.with_outset((RING + 1.0, RING + 1.0))];
    let small = ringed[0].width() <= TIP_HIDES && ringed[0].height() <= TIP_HIDES;
    let both: Vec<Rect> = clear.iter().chain(&ringed).copied().collect();
    let then: &[Rect] = if small { &ringed } else { clear };
    let search = |boxes: &[Rect]| {
        anywhere(boxes, room, (w, h), (pref_left, below), |l, t| {
            leaves_clear(boxes, footprint(l, t, w, h))
        })
    };
    if let Some(at) = search(&both).or_else(|| search(then)) {
        return at;
    }
    let above = ring.top - reach - h;
    if fits_below {
        (room.fit_left(pref_left), below)
    } else if (room.top.0..=room.top.1).contains(&above) {
        (room.fit_left(pref_left), above)
    } else {
        // A room shorter than the tooltip, a compact scorecard's: beside
        // the ring, on the side with more room, so it stays in sight.
        let left = if card.width - ring.right >= ring.left {
            ring.right + reach
        } else {
            ring.left - reach - w
        };
        (room.fit_left(left), room.fit_top(ring.top))
    }
}

/// The overlay for `hit` on `card`, at device `scale`: the mark under a
/// white wash inside a one-pixel accent ring ([`ring_items`]), and, as a picture of its own, a
/// raised tooltip placed by [`place_tip`], starting just left of the
/// pointer when it sits below the mark, kept inside the card's border
/// (ADR-070).
pub(crate) fn overlay(
    tokens: &Tokens,
    fonts: &Fonts,
    card: &Scene,
    hit: &Hit,
    scale: f32,
    cue: Cue<'_>,
) -> Overlay {
    let pal = tokens.palette(card.theme);
    let mark = Rect::from_ltrb(
        css(hit.left, scale),
        css(hit.top, scale),
        css(hit.right, scale),
        css(hit.bottom, scale),
    );
    let ring = mark.with_outset((RING_OUT, RING_OUT));
    let (ringed, line_box) = ring_items(fonts, pal, card, scale, hit, ring, cue.focused);
    // The ring can circle a mark outside the hit, a lollipop's head for its
    // stem: the ring's box holds both, for the picture and the tooltip.
    let line_box = line_box.with_outset((-RING / 2.0, -RING / 2.0));
    let ring = Rect::from_ltrb(
        ring.left.min(line_box.left),
        ring.top.min(line_box.top),
        ring.right.max(line_box.right),
        ring.bottom.max(line_box.bottom),
    );
    let laid = tip(fonts, &hit.tip, cue.hint, card.width);
    let reach = RING + 1.0;
    let pref_left = cue
        .pointer_x
        .map_or(ring.center_x() - laid.w / 2.0, |px| px - TIP_LEAD);
    let (left, top) = place_tip(
        fonts,
        (card, tokens.card.border),
        (mark, ring),
        (laid.w, laid.h),
        pref_left,
    );
    let tip_box = Rect::from_xywh(left, top, laid.w, laid.h);
    let shadow = tip_box
        .with_offset((0.0, SHADOW.0))
        .with_outset((SHADOW.1, SHADOW.1));
    let ring_piece = piece(card, ring.with_outset((reach, reach)), scale, ringed);
    let mut items = vec![
        rect(shadow, TIP_RADIUS + SHADOW.1, Rgba::black(SHADOW.2)),
        rect(
            tip_box.with_outset((1.0, 1.0)),
            TIP_RADIUS + 1.0,
            pal.raised_line(),
        ),
        rect(tip_box, TIP_RADIUS, pal.raised()),
    ];
    items.extend(tip_text(
        fonts,
        pal,
        &laid,
        tip_box,
        mark_colour(card, hit, scale),
    ));
    let bounds = Rect::from_ltrb(shadow.left, tip_box.top - 1.0, shadow.right, shadow.bottom);
    Overlay {
        ring: ring_piece,
        tip: piece(card, bounds, scale, items),
    }
}

/// The hover ring's picture: a wash of white at [`LIGHTEN`] in the
/// mark's shape, which lightens it and leaves whatever the card draws over
/// it showing through; a one-pixel ring in the accent round it (at
/// [`RING_HOVER`] unless the mark is the focused value); and, above the
/// ring, any value label the ring's box reaches, so no label is ever cut.
/// Also the box round the ring's centre line.
fn ring_items(
    fonts: &Fonts,
    pal: &crate::tokens::Palette,
    card: &Scene,
    scale: f32,
    hit: &Hit,
    ring: Rect,
    focused: bool,
) -> (Vec<Item>, Rect) {
    let mut items = Vec::new();
    let path = match mark_item(card, hit, scale) {
        Some(m) => {
            // An undrawn point has nothing to lighten.
            if m.part == Part::Mark {
                let mut wash = m.clone();
                wash.color = Rgba::white(LIGHTEN);
                wash.part = Part::Guide;
                wash.datum = None;
                wash.tip = None;
                // Under the ring and the labels drawn over it, as on any mark.
                wash.lifted = false;
                items.push(wash);
            }
            ring_path(&m).unwrap_or_else(|| rounded(ring, [RING_RADIUS; 4]))
        }
        None => rounded(ring, [RING_RADIUS; 4]),
    };
    let colour = if focused {
        pal.accent
    } else {
        pal.accent.with_opacity(RING_HOVER)
    };
    let reach = bounds_of(&path).with_outset((RING, RING));
    let labels: Vec<Rect> = card
        .items
        .iter()
        .filter(|i| i.part == Part::Value)
        .filter_map(|i| text_box(fonts, i))
        .filter(|b| Rect::intersects(b, reach))
        .map(|b| b.with_outset((LABEL_GAP, LABEL_GAP)))
        .collect();
    for run in gapped(&path, &labels) {
        items.push(line(run, RING, colour));
    }
    for label in card
        .items
        .iter()
        .filter(|i| i.part == Part::Value)
        .filter(|i| text_box(fonts, i).is_some_and(|b| Rect::intersects(&b, reach)))
    {
        items.push(label.clone());
    }
    (items, bounds_of(&path))
}

/// The tooltip's swatch and text inside `tip_box`: the mark's name after
/// a swatch of its colour, a rule, each name and value, and the hint.
fn tip_text(
    fonts: &Fonts,
    pal: &crate::tokens::Palette,
    laid: &Tip<'_>,
    tip_box: Rect,
    swatch: Option<Rgba>,
) -> Vec<Item> {
    let mut items = Vec::new();
    let left = tip_box.left + TIP_PAD.0;
    let mut at = tip_box.top + TIP_PAD.1;
    let swatch = swatch.unwrap_or(pal.grey);
    let sw_top = at + (TIP_HEAD.1 - TIP_SWATCH.0) / 2.0;
    items.push(rect(
        Rect::from_xywh(left, sw_top, TIP_SWATCH.0, TIP_SWATCH.0),
        2.0,
        swatch,
    ));
    let text_w = tip_box.width() - 2.0 * TIP_PAD.0;
    items.push(text(
        fit(
            fonts,
            laid.head,
            head_style(),
            text_w - TIP_SWATCH.0 - TIP_SWATCH.1,
        ),
        left + TIP_SWATCH.0 + TIP_SWATCH.1,
        at + fonts.baseline_in_line(TIP_HEAD.0, TIP_HEAD.1),
        head_style(),
        Anchor::Start,
        (Emphasis::Ink, pal.ink),
    ));
    at += TIP_HEAD.1;
    if !laid.rows.is_empty() {
        at += TIP_RULE.0;
        items.push(rect(
            Rect::from_xywh(tip_box.left, at, tip_box.width(), 1.0),
            0.0,
            pal.raised_line(),
        ));
        at += 1.0 + TIP_RULE.1;
        for (k, v) in &laid.rows {
            let baseline = at + fonts.baseline_in_line(TIP_ROW.0, TIP_ROW.1);
            let vw = fonts.width(v, value_style()).min(text_w);
            items.push(text(
                fit(fonts, k, key_style(), (text_w - vw - TIP_KV_GAP).max(0.0)),
                left,
                baseline,
                key_style(),
                Anchor::Start,
                (Emphasis::Muted, pal.muted),
            ));
            items.push(text(
                fit(fonts, v, value_style(), text_w),
                tip_box.right - TIP_PAD.0,
                baseline,
                value_style(),
                Anchor::End,
                (Emphasis::Ink, pal.ink),
            ));
            at += TIP_ROW.1;
        }
    }
    if let Some(h) = laid.hint {
        at += 6.0;
        items.push(text(
            fit(fonts, h, hint_style(), text_w),
            left,
            at + fonts.baseline_in_line(TIP_HINT.0, TIP_HINT.1),
            hint_style(),
            Anchor::Start,
            (Emphasis::Muted, pal.muted.with_opacity(0.75)),
        ));
    }
    items
}

/// A closed outline of `r` with its corners rounded by `radii`, in
/// Skia's order (top left, top right, bottom right, bottom left), as
/// points.
fn rounded(r: Rect, radii: [f32; 4]) -> Vec<(f32, f32)> {
    const STEPS: usize = 6;
    let [tl, tr, br, bl] = radii.map(|v| v.min(r.width() / 2.0).min(r.height() / 2.0).max(0.0));
    let corners = [
        (r.right - tr, r.top + tr, tr, -90.0f32),
        (r.right - br, r.bottom - br, br, 0.0),
        (r.left + bl, r.bottom - bl, bl, 90.0),
        (r.left + tl, r.top + tl, tl, 180.0),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1) + 1);
    for (cx, cy, radius, start) in corners {
        for s in 0..=STEPS {
            #[allow(clippy::cast_precision_loss)] // A handful of steps.
            let a = (start + 90.0 * s as f32 / STEPS as f32).to_radians();
            points.push((cx + radius * a.cos(), cy + radius * a.sin()));
        }
    }
    if let Some(&first) = points.first() {
        points.push(first);
    }
    points
}

fn line(points: Vec<(f32, f32)>, width: f32, color: Rgba) -> Item {
    Item::new(
        Part::Guide,
        Shape::Line { points, width },
        Emphasis::Ink,
        color,
    )
}

fn text(
    text: String,
    x: f32,
    y: f32,
    style: Style,
    anchor: Anchor,
    (emphasis, color): (Emphasis, Rgba),
) -> Item {
    Item::new(
        Part::Value,
        Shape::Text {
            text,
            x,
            y,
            style,
            anchor,
        },
        emphasis,
        color,
    )
}

/// The selection a click on a mark made, for the pane's heading: the
/// column and the value (ADR-070).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chip<'a> {
    /// The column, such as `region`.
    pub column: &'a str,
    /// The value, such as `France`.
    pub value: &'a str,
}

/// The chip's height and corner radius.
const CHIP_H: f32 = 24.0;
const CHIP_RADIUS: f32 = 7.0;
/// Space inside the chip at each end, and between its parts.
const CHIP_PAD: f32 = 10.0;
const CHIP_GAP: f32 = 7.0;
/// The chip's square dot.
const CHIP_DOT: f32 = 8.0;
/// The chip's text size.
const CHIP_SIZE: f32 = 12.5;
/// The key cap after the chip: height, padding, text size.
const KEY_CAP: (f32, f32, f32) = (18.0, 5.0, 11.5);
/// Space between the chip and the key cap, and after the key cap.
const CHIP_TAIL: (f32, f32) = (14.0, 6.0);
/// What the key cap and the words after it say.
const RESET_KEY: (&str, &str) = ("r", "resets");
/// The least share of the heading's width the title keeps beside the
/// chip; below it the chip takes the note's place under the title.
const INLINE_TITLE: f32 = 0.6;
/// Space between the title and a chip beside it.
const CHIP_CLEAR: f32 = 24.0;
/// Space between the title's last line and a chip under it.
const CHIP_UNDER: f32 = 2.0;

/// Where the chip stands on a heading `inner` CSS pixels wide of a pane
/// `width` wide, for a chip whose frame and reset key take `fixed`: whether
/// beside the title, the most its column and its value may take, and the
/// room the heading's text is laid out in; `focused` says a chip is drawn.
fn chip_room(
    width: f32,
    inner: f32,
    fixed: f32,
    focused: bool,
) -> (bool, (f32, f32), crate::layout::HeadingRoom) {
    use crate::layout::HeadingRoom;
    let caps = (width / 12.0, width / 7.0);
    let beside = inner - fixed - caps.0 - caps.1 - CHIP_CLEAR;
    if beside >= INLINE_TITLE * inner {
        let room = HeadingRoom {
            title_width: beside,
            foot: 0.0,
            note: true,
        };
        (true, caps, room)
    } else {
        let free = inner - fixed;
        let room = HeadingRoom {
            title_width: inner,
            // The chip may stand in the gap that ends the heading.
            foot: CHIP_UNDER + CHIP_H - crate::layout::HEADING_GAP,
            note: !focused,
        };
        (false, (0.4 * free, 0.6 * free), room)
    }
}

/// The pane's heading (ADR-070, ADR-204): a row of air, the dashboard's
/// title in the theme's ink and its note directly under it, as text with no
/// box, and, when a click selected a value, its chip, `column value ×`,
/// then the key that clears it. No line is kept empty for the chip.
///
/// The chip sits at the right of the title's first line wherever the
/// title keeps at least [`INLINE_TITLE`] of the width beside the widest
/// chip, the title wrapping short of the chip there whether a value is
/// focused or not. On a narrower pane, whatever the title's length, the
/// chip stands under the title in the note's place while a value is
/// focused, the note not drawn until the focus is cleared. Either way
/// focusing a value never changes the heading's height: where the note is
/// shorter than the chip, by a few pixels, or there is none, the heading is
/// as tall as the chip under its title needs.
pub(crate) fn heading(
    tokens: &Tokens,
    fonts: &Fonts,
    title: &str,
    note: Option<&str>,
    chip: Option<Chip<'_>>,
    opts: &Options,
) -> Scene {
    let pal = tokens.palette(opts.theme);
    let key = Style::new(CHIP_SIZE, 400);
    let value = Style::new(CHIP_SIZE, 500);
    let cap = Style::new(KEY_CAP.2, 500);
    let words = Style::new(CHIP_SIZE, 400);
    let frame = 2.0 * CHIP_PAD + CHIP_DOT + 3.0 * CHIP_GAP + fonts.width("×", value);
    let cap_w = fonts.width(RESET_KEY.0, cap) + 2.0 * KEY_CAP.1;
    let tail_w = CHIP_TAIL.0 + cap_w + CHIP_TAIL.1 + fonts.width(RESET_KEY.1, words);
    let side = PANE_CARD_MARGIN_X;
    let (inline, (column_max, value_max), room) = chip_room(
        opts.width,
        opts.width - 2.0 * side,
        frame + tail_w,
        chip.is_some(),
    );
    let mut scene = crate::layout::heading_in(tokens, fonts, title, note, room, opts);
    let Some(chip) = chip else {
        return scene;
    };
    let name = tiles_intent::text::drawable(chip.column);
    let column = fit(fonts, &name, key, column_max);
    let value_text = fit(fonts, chip.value, value, value_max);
    let chip_w = frame + fonts.width(&column, key) + fonts.width(&value_text, value);
    let title_line = PANE_HEADING_LINE;
    let top = crate::layout::heading_air(opts);
    let (x, mid) = if inline {
        (opts.width - side, top + title_line / 2.0)
    } else {
        let lines = f32::from(u16::try_from(scene.part(Part::Title).count()).unwrap_or(u16::MAX));
        (
            side + chip_w + tail_w,
            top + lines * title_line + CHIP_UNDER + CHIP_H / 2.0,
        )
    };
    let mut row = Leftward {
        fonts,
        x,
        mid,
        items: std::mem::take(&mut scene.items),
    };
    row.put(RESET_KEY.1, words, (Emphasis::Muted, pal.muted));
    row.x -= CHIP_TAIL.1;
    let cap_box = Rect::from_xywh(row.x - cap_w, mid - KEY_CAP.0 / 2.0, cap_w, KEY_CAP.0);
    row.items.push(rect(cap_box, 4.0, pal.grid));
    row.x -= KEY_CAP.1;
    row.put(RESET_KEY.0, cap, (Emphasis::Ink, pal.ink));
    row.x -= KEY_CAP.1 + CHIP_TAIL.0;
    let chip_box = Rect::from_xywh(row.x - chip_w, mid - CHIP_H / 2.0, chip_w, CHIP_H);
    let soft = (Emphasis::Accent, pal.accent.mix(pal.ink, 0.45));
    let page = pal.page();
    row.items
        .push(rect(chip_box, CHIP_RADIUS, page.mix(pal.accent, 0.45)));
    row.items.push(rect(
        chip_box.with_inset((1.0, 1.0)),
        CHIP_RADIUS - 1.0,
        page.mix(pal.accent, 0.16),
    ));
    row.x -= CHIP_PAD;
    row.put("×", value, soft);
    row.x -= CHIP_GAP;
    row.put(
        &value_text,
        value,
        (Emphasis::Accent, pal.accent.mix(pal.ink, 0.8)),
    );
    row.x -= CHIP_GAP;
    row.put(&column, key, soft);
    row.x -= CHIP_GAP + CHIP_DOT;
    let dot = Rect::from_xywh(row.x, mid - CHIP_DOT / 2.0, CHIP_DOT, CHIP_DOT);
    row.items.push(rect(dot, 2.0, pal.accent));
    scene.items = row.items;
    scene
}

/// Text set right to left along a line centred on `mid`, from `x`.
struct Leftward<'a> {
    fonts: &'a Fonts,
    x: f32,
    mid: f32,
    items: Vec<Item>,
}

impl Leftward<'_> {
    /// Sets `s` ending at `x` and moves `x` past it.
    fn put(&mut self, s: &str, style: Style, ink: (Emphasis, Rgba)) {
        self.x -= self.fonts.width(s, style);
        self.items.push(text(
            s.to_string(),
            self.x,
            self.mid + style.size * 0.36,
            style,
            Anchor::Start,
            ink,
        ));
    }
}

fn rect(r: Rect, radius: f32, color: Rgba) -> Item {
    Item::new(
        Part::Guide,
        Shape::Rect {
            rect: r,
            radius,
            corners: Corners::All,
        },
        Emphasis::Ink,
        color,
    )
}

/// One legend entry a click can toggle: its swatch and label in device
/// pixels from the card's top left, and the label as drawn, which a long
/// name ends with an ellipsis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegendHit {
    /// Left edge in device pixels.
    pub left: i32,
    /// Top edge in device pixels.
    pub top: i32,
    /// Right edge in device pixels.
    pub right: i32,
    /// Bottom edge in device pixels.
    pub bottom: i32,
    /// The label as drawn.
    pub label: String,
}

impl LegendHit {
    /// Whether a device pixel falls inside.
    #[must_use]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// The legend entries of `card` at device `scale`: each legend label's box,
/// widened to the swatch drawn just before it. A line chart's direct labels
/// count, since they are its legend. Each is measured at the weight of a
/// named one, for which the layouts leave room, so a focus, which sets its
/// name heavier, changes no box (ADR-078).
#[allow(clippy::cast_possible_truncation)] // Card coordinates are far below i32::MAX.
pub(crate) fn legend(fonts: &Fonts, card: &Scene, scale: f32) -> Vec<LegendHit> {
    let mut out = Vec::new();
    let mut swatch: Option<Rect> = None;
    for item in &card.items {
        if item.part != Part::Legend {
            swatch = None;
            continue;
        }
        let Shape::Text {
            text,
            x,
            y,
            style,
            anchor,
        } = &item.shape
        else {
            swatch = Some(item.bounds());
            continue;
        };
        let w = fonts.width(text, style.with_weight(600));
        let left = match anchor {
            Anchor::Start => *x,
            Anchor::Middle => x - w / 2.0,
            Anchor::End => x - w,
        };
        let mut b = Rect::from_ltrb(left, y - style.size, left + w, y + style.size * 0.3);
        if let Some(s) = swatch.take() {
            b = Rect::from_ltrb(
                b.left.min(s.left),
                b.top.min(s.top),
                b.right.max(s.right),
                b.bottom.max(s.bottom),
            );
        }
        out.push(LegendHit {
            left: (b.left * scale).floor() as i32,
            top: (b.top * scale).floor() as i32,
            right: (b.right * scale).ceil() as i32,
            bottom: (b.bottom * scale).ceil() as i32,
            label: text.clone(),
        });
    }
    out
}

/// Space between a grid's rows, in CSS pixels.
const GRID_ROW: f32 = 20.0;
/// A grid's text size.
const GRID_SIZE: f32 = 12.0;

/// A card holding `header` over `rows` of text in equal columns, each cell
/// cut with an ellipsis to its column: the table stress scene.
pub(crate) fn text_grid(
    tokens: &Tokens,
    fonts: &Fonts,
    header: &[String],
    rows: &[Vec<String>],
    opts: &Options,
) -> Scene {
    let t = &tokens.card;
    let pal = tokens.palette(opts.theme);
    let inset = t.margin_x + t.border + t.padding;
    let width = opts.width;
    let inner = (width - 2.0 * inset).max(1.0);
    #[allow(clippy::cast_precision_loss)] // A handful of columns.
    let col_w = inner / header.len().max(1) as f32;
    let mut items = Vec::new();
    let top = t.margin_top + t.border + t.padding;
    let line = |rows_down: f32| top + rows_down * GRID_ROW;
    let mut push_row = |cells: &[String], y: f32, style: Style, emphasis: Emphasis, color: Rgba| {
        for (c, cell) in cells.iter().take(header.len()).enumerate() {
            #[allow(clippy::cast_precision_loss)] // A handful of columns.
            let x = inset + c as f32 * col_w;
            items.push(Item::new(
                Part::Value,
                Shape::Text {
                    text: fit(fonts, cell, style, col_w - 8.0),
                    x,
                    y,
                    style,
                    anchor: Anchor::Start,
                },
                emphasis,
                color,
            ));
        }
    };
    let baseline = fonts.baseline_in_line(GRID_SIZE, GRID_ROW);
    push_row(
        header,
        line(0.0) + baseline,
        Style::new(GRID_SIZE, 600),
        Emphasis::Muted,
        pal.muted,
    );
    for (r, row) in rows.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)] // Tens of rows.
        let y = line(1.0 + r as f32) + baseline;
        push_row(
            row,
            y,
            Style::new(GRID_SIZE, 400).tabular(),
            Emphasis::Ink,
            pal.ink,
        );
    }
    items.push(Item::new(
        Part::Grid,
        Shape::Rect {
            rect: Rect::from_xywh(inset, line(1.0) - 1.0, inner, 1.0),
            radius: 0.0,
            corners: Corners::All,
        },
        Emphasis::Grid,
        pal.grid,
    ));
    #[allow(clippy::cast_precision_loss)] // Tens of rows.
    let bottom = line(1.0 + rows.len() as f32) + t.padding + t.border;
    let mut height = bottom + t.margin_bottom;
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        height = (height / cell - 0.01).ceil() * cell;
    }
    let card = Rect::from_ltrb(t.margin_x, t.margin_top, width - t.margin_x, bottom);
    Scene {
        form: "text-grid".into(),
        theme: opts.theme,
        width,
        height,
        card,
        boxed: true,
        pane: false,
        plot: card.with_inset((t.padding, t.padding)),
        y_axis: false,
        fit: None,
        items,
    }
}

/// What a card says under its title while the pane has no rows to draw it
/// from ([`crate::Engine::pane_waiting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait<'a> {
    /// Its rows are being asked for, in these words.
    Loading(&'a str),
    /// Its rows were not to be had: what could not be read, and why in plain
    /// words.
    Failed {
        /// What could not be read, such as `Could not read signups.json`.
        what: &'a str,
        /// Why, in plain words.
        why: &'a str,
    },
}

/// A text item of a waiting card, starting at `x` on baseline `y`.
fn waiting_text(
    items: &mut Vec<Item>,
    text: String,
    x: f32,
    y: f32,
    part: Part,
    style: Style,
    ink: (Emphasis, Rgba),
) {
    items.push(Item::new(
        part,
        Shape::Text {
            text,
            x,
            y,
            style,
            anchor: Anchor::Start,
        },
        ink.0,
        ink.1,
    ));
}

/// A card that waits for its rows, or was left without them: its title as a
/// pane card writes it and, under it, what [`Wait`] says, in the muted ink
/// while it loads and, once it failed, a dot in the bad colour before what
/// could not be read in the ink and why in the muted ink. It is at least
/// `min_height` CSS pixels tall, so a page of waiting cards stands roughly
/// where its charts will, and it ends on whole cells with the rest inside
/// its box, as a card does.
#[allow(clippy::too_many_lines)] // One card's two states, read in order.
pub(crate) fn waiting(
    tokens: &Tokens,
    fonts: &Fonts,
    title: &str,
    wait: Wait<'_>,
    min_height: f32,
    opts: &Options,
) -> Scene {
    let tokens = card_tokens(tokens, true);
    let t = tokens.as_ref();
    let pal = t.palette(opts.theme);
    let inset = t.card.border + t.card.padding;
    let left = t.card.margin_x + inset;
    let width = (opts.width - 2.0 * left).max(1.0);
    let mut items = Vec::new();
    let title_style = Style {
        tracking_em: t.text.title_tracking_em,
        ..Style::new(t.text.title_size, t.text.title_weight)
    }
    .running_as(title);
    let mut y = t.card.margin_top + inset;
    for line in fonts.wrap_balanced(title, title_style, width) {
        let baseline = y + fonts.baseline_in_line(t.text.title_size, t.text.title_line);
        waiting_text(
            &mut items,
            line,
            left,
            baseline,
            Part::Title,
            title_style,
            (Emphasis::Ink, pal.ink),
        );
        y += t.text.title_line;
    }
    match wait {
        Wait::Loading(says) => {
            let says_style = Style::new(PANE_WAIT_SIZE, PANE_WAIT_WEIGHT).running_as(says);
            let lines = fonts.wrap_balanced(says, says_style, width);
            if !lines.is_empty() {
                y += t.text.subtitle_gap;
            }
            for line in lines {
                let baseline = y + fonts.baseline_in_line(PANE_WAIT_SIZE, PANE_WAIT_LINE);
                waiting_text(
                    &mut items,
                    line,
                    left,
                    baseline,
                    Part::Subtitle,
                    says_style,
                    (Emphasis::Muted, pal.muted),
                );
                y += PANE_WAIT_LINE;
            }
        }
        Wait::Failed { what, why } => {
            let what_style = Style::new(PANE_WAIT_SIZE, PANE_WAIT_WHAT_WEIGHT).running_as(what);
            let why_style = Style::new(PANE_WAIT_SIZE, PANE_WAIT_WEIGHT).running_as(why);
            let indent = PANE_WAIT_DOT + PANE_WAIT_DOT_GAP;
            let room = (width - indent).max(1.0);
            let what_lines = fonts.wrap_balanced(what, what_style, room);
            let why_lines = fonts.wrap_balanced(why, why_style, room);
            if !what_lines.is_empty() || !why_lines.is_empty() {
                y += t.text.subtitle_gap;
            }
            let cy = y + PANE_WAIT_LINE / 2.0;
            items.push(Item::new(
                Part::Legend,
                Shape::Circle {
                    cx: left + PANE_WAIT_DOT / 2.0,
                    cy,
                    r: PANE_WAIT_DOT / 2.0,
                },
                Emphasis::Bad,
                pal.bad,
            ));
            for line in what_lines {
                let baseline = y + fonts.baseline_in_line(PANE_WAIT_SIZE, PANE_WAIT_LINE);
                waiting_text(
                    &mut items,
                    line,
                    left + indent,
                    baseline,
                    Part::Subtitle,
                    what_style,
                    (Emphasis::Ink, pal.ink),
                );
                y += PANE_WAIT_LINE;
            }
            for line in why_lines {
                let baseline = y + fonts.baseline_in_line(PANE_WAIT_SIZE, PANE_WAIT_LINE);
                waiting_text(
                    &mut items,
                    line,
                    left + indent,
                    baseline,
                    Part::Subtitle,
                    why_style,
                    (Emphasis::Muted, pal.muted),
                );
                y += PANE_WAIT_LINE;
            }
        }
    }
    let mut height = (y + inset + t.card.margin_bottom).max(min_height).ceil();
    if let Some(cell) = opts.cell_height.filter(|c| *c > 0.0) {
        height = (height / cell - 0.01).ceil() * cell;
    }
    let card = Rect::from_ltrb(
        t.card.margin_x,
        t.card.margin_top,
        opts.width - t.card.margin_x,
        height - t.card.margin_bottom,
    );
    Scene {
        form: "waiting".into(),
        theme: opts.theme,
        width: opts.width,
        height,
        card,
        boxed: true,
        pane: true,
        plot: Rect::from_ltrb(left, y, left + width, card.bottom - inset),
        y_axis: false,
        fit: None,
        items,
    }
}

/// `text` cut with an ellipsis to `max` CSS pixels.
pub(crate) fn fit(fonts: &Fonts, text: &str, style: Style, max: f32) -> String {
    if fonts.width(text, style) <= max {
        return text.to_string();
    }
    let all: Vec<char> = text.chars().collect();
    let mut n = all.len();
    while n > 0 {
        n = crate::text::cut(&all, 0, n - 1);
        let cut: String = all[..n].iter().chain(std::iter::once(&'…')).collect();
        if fonts.width(&cut, style) <= max {
            return cut;
        }
    }
    String::new()
}
