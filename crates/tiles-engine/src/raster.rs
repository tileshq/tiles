//! Scene to pixels with Skia's CPU raster (ADR-002): the card chrome
//! (playbook C1 to C6), then every item, at an explicit device scale.

use skia_safe::canvas::SaveLayerRec;
use skia_safe::gradient::shaders::linear_gradient;
use skia_safe::gradient::{Colors, Gradient, Interpolation};
use skia_safe::{
    AlphaType, BlendMode, BlurStyle, ClipOp, Color, Color4f, ColorType, EncodedImageFormat, Image,
    ImageInfo, MaskFilter, Matrix, Paint, PaintCap, PaintJoin, PaintStyle, Path, PathBuilder,
    PathEffect, RRect, Rect, TileMode, Vector, surfaces,
};

use crate::color::Rgba;
use crate::motion::Moment;
use crate::scene::{
    Anchor, Board, CAP_WIDTH, Corners, Finish, GLOW_REACH, Grow, Item, Part, PathOp, Scene, Shape,
};
use crate::text::{Fonts, Shaped};
use crate::tokens::{Shadow, Tokens};

fn color(c: Rgba) -> Color {
    Color::from_argb(c.a, c.r, c.g, c.b)
}

fn paint(c: Rgba) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_color(color(c));
    p
}

/// How strong a glowing line's glow is (ADR-256).
const GLOW_OPACITY: f32 = 0.55;

/// The scene with every text outline shaped once, ready to draw any number
/// of frames.
pub(crate) struct Prepared<'a> {
    scene: &'a Scene,
    tokens: &'a Tokens,
    // One entry per item: the shaped text already moved to its anchor.
    text: Vec<Option<Shaped>>,
}

impl<'a> Prepared<'a> {
    pub(crate) fn new(scene: &'a Scene, tokens: &'a Tokens, fonts: &Fonts) -> Self {
        let text = scene
            .items
            .iter()
            .map(|item| match &item.shape {
                Shape::Text {
                    text,
                    x,
                    y,
                    style,
                    anchor,
                } => {
                    let outline = fonts.outline(text, *style);
                    let w = fonts.width(text, *style);
                    let dx = match anchor {
                        Anchor::Start => *x,
                        Anchor::Middle => x - w / 2.0,
                        Anchor::End => x - w,
                    };
                    Some(outline.with_offset((dx, *y)))
                }
                _ => None,
            })
            .collect();
        Self {
            scene,
            tokens,
            text,
        }
    }

    /// Pixel size of the tile at `scale`.
    #[allow(clippy::cast_possible_truncation)] // Card sizes are far below i32::MAX.
    pub(crate) fn size(&self, scale: f32) -> (i32, i32) {
        (
            (self.scene.width * scale).round() as i32,
            (self.scene.height * scale).round() as i32,
        )
    }

    /// Draws the tile at one moment of the entrance and returns
    /// unpremultiplied RGBA pixels.
    pub(crate) fn rgba(&self, scale: f32, moment: Moment) -> Option<Vec<u8>> {
        let (w, h) = self.size(scale);
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
        let mut surface = surfaces::raster(&info, None, None)?;
        self.draw(surface.canvas(), scale, moment);
        let row = usize::try_from(w).ok()? * 4;
        let mut out = vec![0; row * usize::try_from(h).ok()?];
        surface
            .read_pixels(&info, &mut out, row, (0, 0))
            .then_some(out)
    }

    /// Draws the settled tile and encodes it as PNG.
    pub(crate) fn png(&self, scale: f32) -> Option<Vec<u8>> {
        let (w, h) = self.size(scale);
        let mut surface = surfaces::raster_n32_premul((w, h))?;
        self.draw(surface.canvas(), scale, Moment::FINAL);
        encode_png(&surface.image_snapshot(), None)
    }

    fn draw(&self, canvas: &skia_safe::Canvas, scale: f32, m: Moment) {
        canvas.clear(Color::TRANSPARENT);
        self.draw_over(canvas, scale, m);
    }

    /// Draws the tile over what the canvas already holds.
    fn draw_over(&self, canvas: &skia_safe::Canvas, scale: f32, m: Moment) {
        canvas.save();
        canvas.scale((scale, scale));
        let card = self.scene.card;
        // The card floats up and scales about its centre (CSS transform-origin).
        let (cx, cy) = (card.center_x(), card.center_y());
        let mut matrix = Matrix::translate((0.0, m.lift));
        matrix.pre_scale((m.scale, m.scale), Some((cx, cy).into()));
        canvas.concat(&matrix);
        // The tile ends where the picture does, on whole device pixels.
        let (w, h) = self.size(scale);
        #[allow(clippy::cast_precision_loss)] // Card sizes are far below 2^24.
        let tile = Rect::from_wh(w as f32 / scale, h as f32 / scale);
        let tile = matrix.invert().map_or(tile, |back| back.map_rect(tile).0);
        let layer = if m.opacity < 1.0 {
            Some(canvas.save_layer_alpha_f(None, m.opacity))
        } else {
            None
        };
        if self.scene.boxed {
            self.chrome(canvas, tile);
        }
        for lifted in [false, true] {
            let items = self.scene.items.iter().zip(&self.text);
            for (item, text) in items.filter(|(i, _)| i.lifted == lifted) {
                self.item(canvas, item, text.as_ref(), m);
            }
        }
        if let Some(n) = layer {
            canvas.restore_to_count(n);
        }
        canvas.restore();
    }

    /// The card's chrome; `tile` is where the picture ends, in the card's
    /// own space as the entrance moves and scales it.
    fn chrome(&self, canvas: &skia_safe::Canvas, tile: Rect) {
        let t = &self.tokens.card;
        let pal = self.tokens.palette(self.scene.theme);
        let snap = Snap::of(canvas);
        let card = snap.map_or(self.scene.card, |s| s.rect(self.scene.card));
        let border = snap.map_or(t.border, |s| s.width(t.border, false));
        let outer = RRect::new_rect_xy(card, t.radius, t.radius);
        let px = snap.map_or((1.0, 1.0), |s| (1.0 / s.sx, 1.0 / s.sy));
        let fade = Fade::of(card, tile, &pal.shadows, px);
        let layer = fade
            .any()
            .then(|| canvas.save_layer(&SaveLayerRec::default().bounds(&tile)));
        for s in &pal.shadows {
            let mut p = paint(Rgba::black(s.alpha));
            // A CSS blur radius is twice the Gaussian sigma.
            p.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, s.blur / 2.0, true));
            canvas.draw_rrect(
                RRect::new_rect_xy(card.with_offset((0.0, s.dy)), t.radius, t.radius),
                &p,
            );
        }
        if let Some(n) = layer {
            fade.draw(canvas, card, tile, px);
            canvas.restore_to_count(n);
        }
        canvas.draw_rrect(outer, &paint(pal.line));
        let inner = card.with_inset((border, border));
        let r = t.radius - border;
        canvas.draw_rrect(RRect::new_rect_xy(inner, r, r), &paint(pal.card));
    }

    #[allow(clippy::many_single_char_names, clippy::too_many_lines)] // Geometry: x, y, r, p, m are the usual names; one arm per shape.
    fn item(&self, canvas: &skia_safe::Canvas, item: &Item, text: Option<&Shaped>, m: Moment) {
        if item.part == Part::Hit {
            return;
        }
        let opacity = match item.grow {
            Grow::Fade if item.part == Part::Mark => m.grow,
            Grow::Fade => m.fade,
            _ => 1.0,
        };
        if opacity <= 0.0 {
            return;
        }
        let mut p = paint(item.color.with_opacity(opacity));
        if item.blur > 0.0 {
            p.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, item.blur / 2.0, true));
        }
        let save = canvas.save();
        match item.grow {
            Grow::FromY(base) => {
                // A circle moves from the baseline instead of squashing (below).
                if !matches!(item.shape, Shape::Circle { .. }) {
                    let mut mx = Matrix::new_identity();
                    mx.set_scale((1.0, m.grow), Some((0.0, base).into()));
                    canvas.concat(&mx);
                }
            }
            Grow::FromX(base) => {
                if !matches!(item.shape, Shape::Circle { .. }) {
                    let mut mx = Matrix::new_identity();
                    mx.set_scale((m.grow, 1.0), Some((base, 0.0).into()));
                    canvas.concat(&mx);
                }
            }
            Grow::Wipe if m.grow < 1.0 => {
                let plot = self.scene.plot;
                let reveal = plot.left - 20.0 + (plot.width() + 40.0) * m.grow;
                canvas.clip_rect(
                    Rect::from_ltrb(-1e4, -1e4, reveal, 1e4),
                    ClipOp::Intersect,
                    true,
                );
            }
            _ => {}
        }
        if m.grow <= 0.0 && matches!(item.grow, Grow::FromX(_) | Grow::FromY(_) | Grow::Wipe) {
            canvas.restore_to_count(save);
            return;
        }
        let snap = Snap::of(canvas);
        match &item.shape {
            Shape::Rect {
                rect,
                radius,
                corners,
            } => {
                let rect = snap.map_or(*rect, |s| s.rect(*rect));
                let r = radius
                    .min(rect.width() / 2.0)
                    .min(rect.height() / 2.0)
                    .max(0.0);
                let v = Vector::new(r, r);
                let z = Vector::new(0.0, 0.0);
                // Skia's corner order: top-left, top-right, bottom-right, bottom-left.
                let radii = match corners {
                    Corners::Top => [v, v, z, z],
                    Corners::Bottom => [z, z, v, v],
                    Corners::Right => [z, v, v, z],
                    Corners::Left => [v, z, z, v],
                    Corners::All => [v, v, v, v],
                };
                let rr = RRect::new_rect_radii(rect, &radii);
                if let Finish::Soft(fill) = item.finish {
                    let cap = item.color.with_opacity(opacity);
                    let body = item.color.with_opacity(opacity * fill);
                    soft_rect(canvas, rr, rect, *corners, snap, body, cap);
                } else {
                    canvas.draw_rrect(rr, &p);
                }
            }
            Shape::Circle { cx, cy, r } => {
                let (mut x, mut y) = (*cx, *cy);
                match item.grow {
                    Grow::FromX(base) => x = base + (x - base) * m.grow,
                    Grow::FromY(base) => y = base + (y - base) * m.grow,
                    _ => {}
                }
                canvas.draw_circle((x, y), *r, &p);
            }
            Shape::Line { points, width } => {
                if points.len() > 1 {
                    let butt = item.part != Part::Mark;
                    let (points, width) = match snap {
                        Some(s) => s.stroke(points, *width, butt),
                        None => (points.clone(), *width),
                    };
                    let path = polyline(&points, None);
                    if item.finish == Finish::Glow {
                        draw_glow(canvas, &path, item.color, width, butt, opacity);
                    }
                    stroke_line(canvas, &path, &mut p, width, butt);
                }
            }
            Shape::Dashed {
                points,
                width,
                dash,
                gap,
            } => {
                if points.len() > 1 && *dash > 0.0 && *gap >= 0.0 {
                    let (points, width) = match snap {
                        Some(s) => s.stroke(points, *width, true),
                        None => (points.clone(), *width),
                    };
                    p.set_style(PaintStyle::Stroke);
                    p.set_stroke_width(width);
                    p.set_stroke_join(PaintJoin::Round);
                    p.set_stroke_cap(PaintCap::Butt);
                    p.set_path_effect(PathEffect::dash(&[*dash, *gap], 0.0));
                    canvas.draw_path(&polyline(&points, None), &p);
                }
            }
            Shape::Path { ops } => {
                canvas.draw_path(&outline(ops), &p);
            }
            Shape::Area { points, base } => {
                if points.len() > 1 {
                    let base = snap.map_or(*base, |s| s.y(*base));
                    if let Finish::Soft(fill) = item.finish {
                        let cap = item.color.with_opacity(opacity);
                        let body = item.color.with_opacity(opacity * fill);
                        soft_area(canvas, points, base, body, cap);
                    } else {
                        canvas.draw_path(&polyline(points, Some(base)), &p);
                    }
                }
            }
            Shape::Text { y, .. } => {
                if let Some(shaped) = text {
                    // Glyphs sit on a whole device pixel, as a browser sets them.
                    let dy = snap.map_or(0.0, |s| s.y(*y) - y);
                    if dy == 0.0 {
                        canvas.draw_path(&shaped.outline, &p);
                    } else {
                        canvas.draw_path(&shaped.outline.with_offset((0.0, dy)), &p);
                    }
                    // A colour emoji keeps its own colours and takes only the
                    // item's fade.
                    let mut picture = Paint::default();
                    picture.set_anti_alias(true);
                    picture.set_alpha_f(opacity * f32::from(item.color.a) / 255.0);
                    for run in &shaped.colour {
                        canvas.draw_glyphs_at(
                            &run.glyphs,
                            &run.points[..],
                            (0.0, dy),
                            &run.font,
                            &picture,
                        );
                    }
                }
            }
        }
        canvas.restore_to_count(save);
    }
}

/// Every card of a board with its text shaped once, ready to draw the
/// settled picture or any moment of the entrance.
pub(crate) struct PreparedBoard<'a> {
    board: &'a Board,
    tiles: Vec<Prepared<'a>>,
}

impl<'a> PreparedBoard<'a> {
    pub(crate) fn new(board: &'a Board, tokens: &'a Tokens, fonts: &Fonts) -> Self {
        Self {
            board,
            tiles: board
                .tiles
                .iter()
                .map(|t| Prepared::new(&t.scene, tokens, fonts))
                .collect(),
        }
    }

    /// Draws every card at its offset at moment `m` and encodes the picture
    /// as PNG, at zlib level `zlib` when given (else Skia's default).
    /// Offsets are rounded to whole device pixels, so each card's edges stay
    /// as crisp as when it is drawn alone.
    pub(crate) fn png(&self, scale: f32, m: Moment, zlib: Option<i32>) -> Option<Vec<u8>> {
        self.png_at(scale, &vec![m; self.tiles.len()], zlib)
    }

    /// As [`PreparedBoard::png`], with each card at its own moment, in the
    /// board's order.
    pub(crate) fn png_at(&self, scale: f32, at: &[Moment], zlib: Option<i32>) -> Option<Vec<u8>> {
        #[allow(clippy::cast_possible_truncation)] // Board sizes are far below i32::MAX.
        let size = (
            (self.board.width * scale).round() as i32,
            (self.board.height * scale).round() as i32,
        );
        let mut surface = surfaces::raster_n32_premul(size)?;
        let canvas = surface.canvas();
        canvas.clear(Color::TRANSPARENT);
        for ((tile, prepared), m) in self.board.tiles.iter().zip(&self.tiles).zip(at) {
            canvas.save();
            canvas.translate(((tile.x * scale).round(), (tile.y * scale).round()));
            prepared.draw_over(canvas, scale, *m);
            canvas.restore();
        }
        encode_png(&surface.image_snapshot(), zlib)
    }
}

/// Draws every card of `board` at its offset, settled, and encodes the
/// picture as PNG.
pub(crate) fn board_png(
    board: &Board,
    tokens: &Tokens,
    fonts: &Fonts,
    scale: f32,
) -> Option<Vec<u8>> {
    PreparedBoard::new(board, tokens, fonts).png(scale, Moment::FINAL, None)
}

/// A PNG `sRGB` chunk: length 1, type, rendering intent 1 (relative
/// colorimetric) and the CRC of type and intent. The engine's colours are
/// exact sRGB tokens, so a reader should show in-gamut colours as they are
/// rather than remap them as it might a photograph.
const SRGB_CHUNK: [u8; 13] = [
    0, 0, 0, 1, b's', b'R', b'G', b'B', 1, 0xd9, 0xc9, 0x2c, 0x7f,
];

/// Where a PNG's first chunk, `IHDR`, ends: the signature, then the
/// chunk's length, type, 13 bytes of data and CRC.
const IHDR_END: usize = 8 + 4 + 4 + 13 + 4;

/// `image` as PNG with an `sRGB` chunk, at zlib level `zlib` when given
/// (else Skia's default).
///
/// The engine draws sRGB colours into untagged surfaces, so the bytes are
/// sRGB already, but Skia writes no colour-space chunk for an untagged
/// image (it writes `sRGB` only when the image itself is tagged sRGB, and
/// then with the perceptual intent). Adding the chunk here keeps the
/// surfaces untagged and sets the intent to relative colorimetric. If the
/// surfaces are ever tagged sRGB, Skia writes its own chunk and this splice
/// must go; the test for more than one `sRGB` chunk catches that.
///
/// The chunk names that space explicitly. macOS already assumes sRGB for
/// an untagged PNG, so this changes nothing there; it makes readers that
/// only colour-manage tagged images agree with it. It goes right after
/// `IHDR`, ahead of the image data as the PNG spec asks; no pixel changes.
pub(crate) fn encode_png(image: &Image, zlib: Option<i32>) -> Option<Vec<u8>> {
    let data = match zlib {
        None => image.encode(None, EncodedImageFormat::PNG, None)?,
        Some(level) => {
            let mut options = skia_safe::png_encoder::Options::default();
            options.z_lib_level = level;
            options.filter_flags = skia_safe::png_encoder::FilterFlag::SUB;
            skia_safe::png_encoder::encode_image(None, image, &options)?
        }
    };
    let png = data.as_bytes();
    if png.get(8..16)? != b"\0\0\0\x0dIHDR" {
        return None;
    }
    let mut out = Vec::with_capacity(png.len() + SRGB_CHUNK.len());
    out.extend_from_slice(&png[..IHDR_END]);
    out.extend_from_slice(&SRGB_CHUNK);
    out.extend_from_slice(png.get(IHDR_END..)?);
    Some(out)
}

/// The sides of a tile where the card's shadow would still show at the
/// tile's edge, its blur reaching past the margin (C5): the picture would
/// end on a straight cut there. Each such side fades the shadow out across
/// its margin; a side the shadow fits in is drawn as it is.
#[derive(Clone, Copy)]
struct Fade {
    /// Left, right, top and bottom.
    sides: [bool; 4],
}

impl Fade {
    /// `px` is one device pixel across and down: each side keeps at least
    /// one clear.
    fn of(card: Rect, tile: Rect, shadows: &[Shadow], px: (f32, f32)) -> Self {
        // How far past the card's edge the shadow reaches, moved `down`
        // times its offset. Skia's blur ends three sigma out, one and a half
        // CSS blur radii; the tail it leaves there is under half a level.
        let reach = |down: f32| {
            shadows
                .iter()
                .map(|s| 1.5 * s.blur + down * s.dy)
                .fold(0.0_f32, f32::max)
        };
        let (across, up, down) = (reach(0.0), reach(-1.0), reach(1.0));
        Self {
            sides: [
                across > card.left - tile.left - px.0,
                across > tile.right - card.right - px.0,
                up > card.top - tile.top - px.1,
                down > tile.bottom - card.bottom - px.1,
            ],
        }
    }

    fn any(self) -> bool {
        self.sides.contains(&true)
    }

    /// Fades what the layer holds on each side that needs it: from the
    /// card's edge to a device pixel short of the tile's by an ease
    /// (smoothstep), so the shadow tapers out with no seam, and clear past
    /// that. A margin thinner than a device pixel is cleared whole. Each
    /// band reaches a device pixel past the tile, so no rounding of the
    /// entrance's moved and scaled edges leaves its last row or column
    /// unfaded; past the tile the layer holds nothing to keep.
    fn draw(self, canvas: &skia_safe::Canvas, card: Rect, tile: Rect, px: (f32, f32)) {
        const STEPS: u8 = 8;
        let pos: Vec<f32> = (0..=STEPS)
            .map(|i| f32::from(i) / f32::from(STEPS))
            .collect();
        let keep: Vec<Color4f> = pos
            .iter()
            .map(|t| Color4f::new(0.0, 0.0, 0.0, 1.0 - t * t * (3.0 - 2.0 * t)))
            .collect();
        let gradient = Gradient::new(
            Colors::new(&keep, Some(&pos), TileMode::Clamp, None),
            Interpolation::default(),
        );
        // Each side: whether it runs across, the card's edge, the tile's
        // edge, and one device pixel in from the tile's edge.
        let sides = [
            (true, card.left, tile.left, px.0),
            (true, card.right, tile.right, -px.0),
            (false, card.top, tile.top, px.1),
            (false, card.bottom, tile.bottom, -px.1),
        ];
        let faded = sides.into_iter().zip(self.sides).filter(|s| s.1);
        for ((across, from, edge, inward), _) in faded {
            let past = edge - inward;
            let (lo, hi) = (from.min(past), from.max(past));
            let band = if across {
                Rect::from_ltrb(lo, tile.top - px.1, hi, tile.bottom + px.1)
            } else {
                Rect::from_ltrb(tile.left - px.0, lo, tile.right + px.0, hi)
            };
            let to = edge + inward;
            let at = |v: f32| if across { (v, 0.0) } else { (0.0, v) };
            let mut p = Paint::default();
            if (from - to) * inward > 0.0 {
                p.set_shader(linear_gradient((at(from), at(to)), &gradient, None));
                p.set_blend_mode(BlendMode::DstIn);
            } else {
                p.set_blend_mode(BlendMode::Clear);
            }
            canvas.draw_rect(band, &p);
        }
    }
}

/// The canvas's current transform when it only scales and moves, used to
/// put edges and hairlines on whole device pixels at any scale, so a 1 px
/// gridline draws as one solid row instead of two faint ones.
#[derive(Clone, Copy)]
struct Snap {
    sx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
}

impl Snap {
    fn of(canvas: &skia_safe::Canvas) -> Option<Self> {
        let m = canvas.local_to_device_as_3x3();
        let plain = !m.has_perspective() && m.skew_x() == 0.0 && m.skew_y() == 0.0;
        (plain && m.scale_x() > 0.0 && m.scale_y() > 0.0).then(|| Self {
            sx: m.scale_x(),
            sy: m.scale_y(),
            tx: m.translate_x(),
            ty: m.translate_y(),
        })
    }

    /// `x` moved to the nearest device pixel edge.
    fn x(self, x: f32) -> f32 {
        ((x * self.sx + self.tx).round() - self.tx) / self.sx
    }

    /// `y` moved to the nearest device pixel edge.
    fn y(self, y: f32) -> f32 {
        ((y * self.sy + self.ty).round() - self.ty) / self.sy
    }

    /// A stroke width rounded to whole device pixels, at least one.
    fn width(self, w: f32, vertical: bool) -> f32 {
        let s = if vertical { self.sx } else { self.sy };
        (w * s).round().max(1.0) / s
    }

    /// The centre of a stroke `w` device pixels wide across `v`, so both of
    /// its edges land on pixel edges.
    fn centre(v: f32, scale: f32, shift: f32, w: f32) -> f32 {
        let d = v * scale + shift;
        #[allow(clippy::cast_possible_truncation)] // A device stroke width of a few pixels.
        let odd = (w.round() as i64) % 2 == 1;
        let c = if odd { d.floor() + 0.5 } else { d.round() };
        (c - shift) / scale
    }

    /// Every edge of a box on a device pixel edge; a box thinner than a
    /// pixel keeps one pixel rather than vanishing.
    fn rect(self, r: Rect) -> Rect {
        let (mut l, mut t, mut rr, mut b) = (
            self.x(r.left),
            self.y(r.top),
            self.x(r.right),
            self.y(r.bottom),
        );
        if r.width() > 0.0 && rr <= l {
            rr = l + 1.0 / self.sx;
        }
        if r.height() > 0.0 && b <= t {
            b = t + 1.0 / self.sy;
        }
        if r.width() < 0.0 {
            std::mem::swap(&mut l, &mut rr);
        }
        if r.height() < 0.0 {
            std::mem::swap(&mut t, &mut b);
        }
        Rect::from_ltrb(l, t, rr, b)
    }

    /// A polyline made only of level and upright runs (gridlines, guides,
    /// connectors, stems) with its width in whole device pixels and centred
    /// so both edges land on pixel edges; butt ends move to pixel edges too.
    /// A sloped line is a data line and stays where the data puts it.
    #[allow(clippy::float_cmp)] // A level run's ends are built from one y, so they are equal exactly.
    fn stroke(self, points: &[(f32, f32)], w: f32, butt: bool) -> (Vec<(f32, f32)>, f32) {
        let level = points.windows(2).all(|p| p[0].1 == p[1].1);
        let upright = points.windows(2).all(|p| p[0].0 == p[1].0);
        if !(level || upright) {
            return (points.to_vec(), w);
        }
        let width = self.width(w, upright && !level);
        let out = points
            .iter()
            .map(|&(x, y)| {
                if level {
                    let y = Self::centre(y, self.sy, self.ty, width * self.sy);
                    (if butt { self.x(x) } else { x }, y)
                } else {
                    let x = Self::centre(x, self.sx, self.tx, width * self.sx);
                    (x, if butt { self.y(y) } else { y })
                }
            })
            .collect();
        (out, width)
    }
}

/// A soft rectangle: its body at the fill, then its cap clipped to the same
/// rounded rectangle in full ink at the value end (ADR-256).
fn soft_rect(
    canvas: &skia_safe::Canvas,
    rr: RRect,
    rect: Rect,
    corners: Corners,
    snap: Option<Snap>,
    body: Rgba,
    cap: Rgba,
) {
    canvas.draw_rrect(rr, &paint(body));
    let depth = |s: f32| (CAP_WIDTH * s).round().max(1.0) / s;
    let (sx, sy) = snap.map_or((1.0, 1.0), |s| (s.sx, s.sy));
    let band = match corners {
        Corners::Top | Corners::All => {
            let d = depth(sy).min(rect.height().max(0.0));
            Rect::from_ltrb(rect.left, rect.top, rect.right, rect.top + d)
        }
        Corners::Bottom => {
            let d = depth(sy).min(rect.height().max(0.0));
            Rect::from_ltrb(rect.left, rect.bottom - d, rect.right, rect.bottom)
        }
        Corners::Right => {
            let d = depth(sx).min(rect.width().max(0.0));
            Rect::from_ltrb(rect.right - d, rect.top, rect.right, rect.bottom)
        }
        Corners::Left => {
            let d = depth(sx).min(rect.width().max(0.0));
            Rect::from_ltrb(rect.left, rect.top, rect.left + d, rect.bottom)
        }
    };
    canvas.save();
    canvas.clip_rrect(rr, ClipOp::Intersect, true);
    canvas.draw_rect(band, &paint(cap));
    canvas.restore();
}

/// A soft area: its body at the fill, then its top edge stroked firm
/// (ADR-256).
fn soft_area(canvas: &skia_safe::Canvas, points: &[(f32, f32)], base: f32, body: Rgba, cap: Rgba) {
    canvas.draw_path(&polyline(points, Some(base)), &paint(body));
    let mut edge = paint(cap);
    edge.set_style(PaintStyle::Stroke);
    edge.set_stroke_width(CAP_WIDTH);
    edge.set_stroke_cap(PaintCap::Butt);
    edge.set_stroke_join(PaintJoin::Round);
    // The edge sits inside the area along its top, from the polyline down.
    let top: Vec<(f32, f32)> = points
        .iter()
        .map(|&(x, y)| (x, y + CAP_WIDTH / 2.0))
        .collect();
    canvas.draw_path(&polyline(&top, None), &edge);
}

/// Strokes `path` as a line with the mark's cap and join.
fn stroke_line(canvas: &skia_safe::Canvas, path: &Path, paint: &mut Paint, width: f32, butt: bool) {
    paint.set_style(PaintStyle::Stroke);
    paint.set_stroke_width(width);
    paint.set_stroke_join(PaintJoin::Round);
    paint.set_stroke_cap(if butt {
        PaintCap::Butt
    } else {
        PaintCap::Round
    });
    canvas.draw_path(path, paint);
}

/// The glow under a glowing line: its path blurred in its own ink (ADR-256).
fn draw_glow(
    canvas: &skia_safe::Canvas,
    path: &Path,
    color: Rgba,
    width: f32,
    butt: bool,
    opacity: f32,
) {
    let mut glow = paint(color.with_opacity(opacity * GLOW_OPACITY));
    glow.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, GLOW_REACH / 3.0, true));
    stroke_line(canvas, path, &mut glow, width, butt);
}

/// A [`Shape::Path`]'s outline as a Skia path, filled by the nonzero rule.
fn outline(ops: &[PathOp]) -> Path {
    let mut b = PathBuilder::new();
    for op in ops {
        match *op {
            PathOp::Move(x, y) => {
                b.move_to((x, y));
            }
            PathOp::Line(x, y) => {
                b.line_to((x, y));
            }
            PathOp::Cubic(c1, c2, to) => {
                b.cubic_to(c1, c2, to);
            }
            PathOp::Arc {
                cx,
                cy,
                r,
                start,
                sweep,
            } => {
                // Skia reads a sweep modulo a whole turn, so a full ring
                // is drawn in halves, as is any arc past a half turn.
                let oval = Rect::from_ltrb(cx - r, cy - r, cx + r, cy + r);
                let pieces = (sweep.abs() / 180.0).ceil().max(1.0);
                let step = sweep / pieces;
                let mut at = start;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                // A few half turns.
                for _ in 0..(pieces as u32).min(8) {
                    b.arc_to(oval, at, step, false);
                    at += step;
                }
            }
            PathOp::Close => {
                b.close();
            }
        }
    }
    b.detach()
}

fn polyline(points: &[(f32, f32)], base: Option<f32>) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(points[0]);
    for pt in &points[1..] {
        b.line_to(*pt);
    }
    if let Some(base) = base {
        let last = points[points.len() - 1];
        b.line_to((last.0, base));
        b.line_to((points[0].0, base));
        b.close();
    }
    b.detach()
}
