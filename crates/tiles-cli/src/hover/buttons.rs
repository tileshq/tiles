//! The picture of a card's Copy and Download pill (ADR-247): one rounded
//! bar holding both buttons, drawn with the engine's anti-aliased painter,
//! as the hover bubble is, for [`tiles_term::compose::buttons`] to place.
//! Every look of the pill is drawn ahead, when the card is laid out, so a
//! change of look under the pointer is only a write.

use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::Arc;

use skia_safe::Rect;
use tiles_engine::color::Rgba;
use tiles_engine::scene::{Corners, Emphasis, Item, Part, Scene, Shape};
use tiles_engine::{Engine, Moment, Theme};
use tiles_term::compose::buttons::{Button, Geometry, Px, State};

/// How one button shows in the pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    /// Its icon, quiet.
    Rest,
    /// Under the pointer: the icon brighter on a faint square.
    Hovered,
    /// Pressed: the icon whole on a brighter square.
    Pressed,
    /// Its action done: a green check in the icon's place.
    Done,
    /// Its action failed: a red cross in the icon's place.
    Failed,
}

/// The face of a button in `state`, `hovered` when the pointer is over its
/// cells.
#[must_use]
pub fn face(state: State, hovered: bool) -> Face {
    match state {
        State::Ready if hovered => Face::Hovered,
        State::Ready => Face::Rest,
        State::Pressed => Face::Pressed,
        State::Done => Face::Done,
        State::Failed => Face::Failed,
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

fn line(points: Vec<(f32, f32)>, width: f32, color: Rgba) -> Item {
    Item::new(
        Part::Mark,
        Shape::Line { points, width },
        Emphasis::Ink,
        color,
    )
}

/// Appends a quarter circle of `rad` round (`cx`, `cy`) from angle `a0` to
/// `a1` as four segments, its end included.
fn arc(out: &mut Vec<(f32, f32)>, cx: f32, cy: f32, rad: f32, a0: f32, a1: f32) {
    for i in 1..=4 {
        #[allow(clippy::cast_precision_loss)]
        let a = a0 + (a1 - a0) * (i as f32 / 4.0);
        out.push((cx + rad * a.cos(), cy + rad * a.sin()));
    }
}

/// The outline of the rounded box, clockwise from (`l` + `rad`, `t`), each
/// corner a quarter circle as four segments, ending at its first point.
fn rounded(l: f32, t: f32, r: f32, b: f32, rad: f32) -> Vec<(f32, f32)> {
    let mut pts = vec![(l + rad, t)];
    arc(&mut pts, r - rad, t + rad, rad, -FRAC_PI_2, 0.0);
    arc(&mut pts, r - rad, b - rad, rad, 0.0, FRAC_PI_2);
    arc(&mut pts, l + rad, b - rad, rad, FRAC_PI_2, PI);
    arc(&mut pts, l + rad, t + rad, rad, PI, PI + FRAC_PI_2);
    let first = pts[0];
    if let Some(last) = pts.last_mut() {
        *last = first;
    }
    pts
}

/// The pill laid out by `geometry`, each button in `faces`, left to right,
/// drawn by `engine` for a card in `theme` at device `scale`: RGBA row by
/// row, [`Geometry::width`] by [`Geometry::height`], zlib-compressed
/// (kitty's `o=z`).
///
/// # Errors
///
/// When the engine fails to draw it, or `faces` does not match the
/// geometry's buttons.
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
pub fn picture(
    engine: &Engine,
    theme: Theme,
    scale: f32,
    geometry: &Geometry,
    faces: &[Face],
) -> Result<Vec<u8>, String> {
    if faces.len() != geometry.boxes.len() {
        return Err(format!(
            "{} faces for {} buttons",
            faces.len(),
            geometry.boxes.len()
        ));
    }
    let pal = engine.tokens().palette(theme);
    let on = pal.ink;
    let css = |v: i64| v as f32 / scale;
    let (w, h) = (
        geometry.width as f32 / scale,
        geometry.height as f32 / scale,
    );
    let pill = Rect::from_ltrb(
        css(geometry.pill.0),
        css(geometry.pill.1),
        css(geometry.pill.2),
        css(geometry.pill.3),
    );
    let r = pill.height() / 2.0;
    let hair = 1.0 / scale;
    let mut items = vec![
        rect(
            pill.with_offset((0.0, 1.0)).with_outset((1.0, 1.0)),
            r + 1.0,
            Rgba::black(0.3),
        ),
        rect(
            pill.with_outset((hair, hair)),
            r + hair,
            on.mix(Rgba::black(1.0), 0.15).with_opacity(0.08),
        ),
        rect(pill, r, pal.card.mix(on, 0.06).with_opacity(0.96)),
    ];
    if let Some(s) = geometry.separator {
        items.push(rect(
            Rect::from_ltrb(css(s.0), css(s.1), css(s.2), css(s.3)),
            0.0,
            on.with_opacity(0.10),
        ));
    }
    let green = Rgba::parse("#4CB782").unwrap_or(on);
    let red = Rgba::parse("#EB5757").unwrap_or(on);
    let sw = 1.25_f32.max(1.0 / scale);
    for (i, &(button, b)) in geometry.boxes.iter().enumerate() {
        let (bl, bt, br, bb) = (css(b.0), css(b.1), css(b.2), css(b.3));
        let (cx, cy) = (f32::midpoint(bl, br), f32::midpoint(bt, bb));
        let face = faces[i];
        if matches!(face, Face::Hovered | Face::Pressed) {
            let opacity = if face == Face::Pressed { 0.10 } else { 0.06 };
            items.push(rect(
                Rect::from_xywh(cx - 10.0, cy - 10.0, 20.0, 20.0),
                6.0,
                on.with_opacity(opacity),
            ));
        }
        let color = match face {
            Face::Rest => on.with_opacity(0.60),
            Face::Hovered => on.with_opacity(0.92),
            Face::Pressed => on,
            Face::Done => green,
            Face::Failed => red,
        };
        match face {
            Face::Done => items.push(line(
                vec![
                    (cx - 4.0, cy + 0.5),
                    (cx - 1.5, cy + 3.0),
                    (cx + 4.0, cy - 3.5),
                ],
                sw,
                color,
            )),
            Face::Failed => {
                items.push(line(
                    vec![(cx - 3.5, cy - 3.5), (cx + 3.5, cy + 3.5)],
                    sw,
                    color,
                ));
                items.push(line(
                    vec![(cx + 3.5, cy - 3.5), (cx - 3.5, cy + 3.5)],
                    sw,
                    color,
                ));
            }
            _ => match button {
                Button::Copy => {
                    let (fl, ft) = (cx - 2.75, cy - 2.75);
                    let (fr, fb) = (fl + 8.5, ft + 8.5);
                    items.push(line(rounded(fl, ft, fr, fb, 2.0), sw, color));
                    let mut back = vec![(fl - 1.0, fb - 3.0)];
                    arc(&mut back, fl - 1.0, fb - 5.0, 2.0, FRAC_PI_2, PI);
                    back.push((fl - 3.0, ft - 1.0));
                    arc(&mut back, fl - 1.0, ft - 1.0, 2.0, PI, PI + FRAC_PI_2);
                    back.push((fr - 5.0, ft - 3.0));
                    arc(&mut back, fr - 5.0, ft - 1.0, 2.0, -FRAC_PI_2, 0.0);
                    items.push(line(back, sw, color));
                }
                Button::Save => {
                    items.push(line(vec![(cx, cy - 5.0), (cx, cy + 2.0)], sw, color));
                    items.push(line(
                        vec![(cx - 3.0, cy - 1.0), (cx, cy + 2.0), (cx + 3.0, cy - 1.0)],
                        sw,
                        color,
                    ));
                    items.push(line(
                        vec![
                            (cx - 5.0, cy + 3.0),
                            (cx - 5.0, cy + 5.0),
                            (cx + 5.0, cy + 5.0),
                            (cx + 5.0, cy + 3.0),
                        ],
                        sw,
                        color,
                    ));
                }
            },
        }
    }
    let scene = Scene {
        form: "buttons".into(),
        theme,
        width: w,
        height: h,
        card: Rect::from_wh(w, h),
        boxed: false,
        plot: Rect::from_wh(w, h),
        y_axis: false,
        fit: None,
        items,
    };
    let frame = engine
        .frame_at(&scene, scale, Moment::FINAL)
        .map_err(|e| e.to_string())?;
    Ok(super::card::zlib(&frame.rgba))
}

/// Every look of one card's pill, drawn ahead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pills {
    /// Its geometry.
    pub geometry: Geometry,
    /// Each look, a face per button left to right, and its picture.
    pub pictures: Vec<(Vec<Face>, Arc<Vec<u8>>)>,
}

impl Pills {
    /// Every look of the pill for `buttons` on a card in `theme` at device
    /// `scale`, on cells `cell` device pixels, width first: each button in
    /// each [`Face`].
    ///
    /// # Errors
    ///
    /// When the engine fails to draw one.
    pub fn new(
        engine: &Engine,
        theme: Theme,
        scale: f32,
        cell: (u16, u16),
        buttons: &[Button],
    ) -> Result<Self, String> {
        let geometry = tiles_term::compose::buttons::geometry(buttons, cell, scale);
        let mut looks: Vec<Vec<Face>> = vec![Vec::new()];
        for _ in buttons {
            looks = looks
                .into_iter()
                .flat_map(|look| {
                    [
                        Face::Rest,
                        Face::Hovered,
                        Face::Pressed,
                        Face::Done,
                        Face::Failed,
                    ]
                    .into_iter()
                    .map(move |face| {
                        let mut look = look.clone();
                        look.push(face);
                        look
                    })
                })
                .collect();
        }
        let mut pictures = Vec::with_capacity(looks.len());
        for faces in looks {
            let picture = picture(engine, theme, scale, &geometry, &faces)?;
            pictures.push((faces, Arc::new(picture)));
        }
        Ok(Self { geometry, pictures })
    }

    /// The picture of the look `faces`, if drawn.
    #[must_use]
    pub fn get(&self, faces: &[Face]) -> Option<Arc<Vec<u8>>> {
        self.pictures
            .iter()
            .find(|(look, _)| look.as_slice() == faces)
            .map(|(_, picture)| Arc::clone(picture))
    }
}

/// A card's pill: the card's plate on its picture, the device scale it was
/// drawn at, and every look of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Pill {
    /// The plate, in the picture's device pixels from its top left.
    pub plate: Px,
    /// Device pixels per CSS pixel.
    pub scale: f32,
    /// Its looks.
    pub pills: Arc<Pills>,
}
