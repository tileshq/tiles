//! The pictures of a card's Copy and Download buttons (ADR-247), drawn
//! here in code, at the terminal's cell, for
//! [`tiles_term::compose::buttons`] to place.

use tiles_term::compose::buttons::{Button, State};

/// `button`'s picture in `state` at a cell of `cell` pixels, width first:
/// [`tiles_term::compose::buttons::WIDTH`] cells wide and one high, RGBA
/// row by row, zlib-compressed (kitty's `o=z`), as width, height and the
/// compressed bytes. Each button and state looks different, and no picture
/// is clear all over.
#[must_use]
pub fn picture(button: Button, state: State, cell: (u16, u16)) -> (u32, u32, Vec<u8>) {
    let cell_w = u32::from(cell.0.max(1));
    let cell_h = u32::from(cell.1.max(1));
    let (width, height) = (2 * cell_w, cell_h);
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    let plate = match state {
        State::Ready => [32, 32, 36, 220],
        State::Pressed => [64, 64, 72, 240],
        State::Done => [22, 101, 52, 235],
        State::Failed => [127, 29, 29, 235],
    };
    fill_plate(&mut rgba, width, height, plate);
    draw_glyph(&mut rgba, width, height, button, state);

    let zlib = zlib(&rgba);
    (width, height, zlib)
}

/// A rounded plate inset one pixel from the picture's edge.
fn fill_plate(rgba: &mut [u8], width: u32, height: u32, colour: [u8; 4]) {
    let radius = f64::from((height / 5).max(1));
    let left = 1.0;
    let top = 1.0;
    let right = f64::from(width) - 1.0;
    let bottom = f64::from(height) - 1.0;
    for y in 0..height {
        for x in 0..width {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let dx = (left + radius - px).max(0.0).max(px - (right - radius));
            let dy = (top + radius - py).max(0.0).max(py - (bottom - radius));
            if dx * dx + dy * dy <= radius * radius {
                put(rgba, width, x, y, colour);
            }
        }
    }
}

/// The glyph: a centred square of side 0.6*h, lines max(1, h/10) thick.
fn draw_glyph(rgba: &mut [u8], width: u32, height: u32, button: Button, state: State) {
    let side = 0.6 * f64::from(height);
    let x0 = f64::from(width) / 2.0 - side / 2.0;
    let y0 = f64::from(height) / 2.0 - side / 2.0;
    let x1 = x0 + side;
    let y1 = y0 + side;
    let cx = f64::midpoint(x0, x1);
    let cy = f64::midpoint(y0, y1);
    let thick = (height / 10).max(1);
    let ink = [240, 240, 240, 255];

    match state {
        State::Ready | State::Pressed => match button {
            Button::Save => {
                down_arrow(
                    rgba,
                    width,
                    height,
                    (x0, y0, x1, y1 - 0.12 * side),
                    thick,
                    ink,
                );
                line(
                    rgba,
                    width,
                    height,
                    (cx - 0.34 * side, y1),
                    (cx + 0.34 * side, y1),
                    thick,
                    ink,
                );
            }
            Button::Copy => {
                let offset = 0.17 * side;
                let half = 0.24 * side;
                outline(
                    rgba,
                    width,
                    height,
                    (
                        cx - offset - half,
                        cy - offset - half,
                        cx - offset + half,
                        cy - offset + half,
                    ),
                    thick,
                    ink,
                );
                outline(
                    rgba,
                    width,
                    height,
                    (
                        cx + offset - half,
                        cy + offset - half,
                        cx + offset + half,
                        cy + offset + half,
                    ),
                    thick,
                    ink,
                );
            }
        },
        State::Done | State::Failed => {
            let left_half = (x0, y0, cx, y1);
            let right_half = (cx, y0, x1, y1);
            let (main, mark) = match button {
                Button::Copy => (left_half, right_half),
                Button::Save => (right_half, left_half),
            };
            if state == State::Done {
                tick(rgba, width, height, main, thick, ink);
            } else {
                cross(rgba, width, height, main, thick, ink);
            }
            match button {
                Button::Copy => {
                    let (left, top, right, bottom) = mark;
                    let margin = 0.22 * (right - left).min(bottom - top);
                    outline(
                        rgba,
                        width,
                        height,
                        (left + margin, top + margin, right - margin, bottom - margin),
                        thick,
                        ink,
                    );
                }
                Button::Save => down_arrow(rgba, width, height, mark, thick, ink),
            }
        }
    }
}

fn put(rgba: &mut [u8], width: u32, x: u32, y: u32, colour: [u8; 4]) {
    let index = ((y * width + x) * 4) as usize;
    rgba[index..index + 4].copy_from_slice(&colour);
}

#[allow(clippy::too_many_arguments)]
fn line(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    from: (f64, f64),
    to: (f64, f64),
    thick: u32,
    colour: [u8; 4],
) {
    let half = f64::from(thick) / 2.0;
    let (from_x, from_y) = from;
    let (to_x, to_y) = to;
    let (vx, vy) = (to_x - from_x, to_y - from_y);
    let len2 = vx * vx + vy * vy;
    for y in 0..height {
        for x in 0..width {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let t = if len2 == 0.0 {
                0.0
            } else {
                (((px - from_x) * vx + (py - from_y) * vy) / len2).clamp(0.0, 1.0)
            };
            let (dx, dy) = (px - (from_x + t * vx), py - (from_y + t * vy));
            if dx * dx + dy * dy <= half * half {
                put(rgba, width, x, y, colour);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn outline(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    (left, top, right, bottom): (f64, f64, f64, f64),
    thick: u32,
    colour: [u8; 4],
) {
    line(
        rgba,
        width,
        height,
        (left, top),
        (right, top),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (left, bottom),
        (right, bottom),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (left, top),
        (left, bottom),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (right, top),
        (right, bottom),
        thick,
        colour,
    );
}

fn tick(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    (left, top, right, bottom): (f64, f64, f64, f64),
    thick: u32,
    colour: [u8; 4],
) {
    let box_w = right - left;
    let box_h = bottom - top;
    let start = (left + 0.14 * box_w, top + 0.54 * box_h);
    let middle = (left + 0.4 * box_w, bottom - 0.12 * box_h);
    let end = (right - 0.1 * box_w, top + 0.12 * box_h);
    line(rgba, width, height, start, middle, thick, colour);
    line(rgba, width, height, middle, end, thick, colour);
}

fn cross(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    (left, top, right, bottom): (f64, f64, f64, f64),
    thick: u32,
    colour: [u8; 4],
) {
    let box_w = right - left;
    let box_h = bottom - top;
    let (left, top, right, bottom) = (
        left + 0.14 * box_w,
        top + 0.12 * box_h,
        right - 0.14 * box_w,
        bottom - 0.12 * box_h,
    );
    line(
        rgba,
        width,
        height,
        (left, top),
        (right, bottom),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (right, top),
        (left, bottom),
        thick,
        colour,
    );
}

fn down_arrow(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    (left, top, right, bottom): (f64, f64, f64, f64),
    thick: u32,
    colour: [u8; 4],
) {
    let box_w = right - left;
    let box_h = bottom - top;
    let centre = f64::midpoint(left, right);
    let foot = bottom - 0.2 * box_h;
    line(
        rgba,
        width,
        height,
        (centre, top + 0.05 * box_h),
        (centre, foot),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (centre - 0.27 * box_w, foot - 0.3 * box_h),
        (centre, foot),
        thick,
        colour,
    );
    line(
        rgba,
        width,
        height,
        (centre + 0.27 * box_w, foot - 0.3 * box_h),
        (centre, foot),
        thick,
        colour,
    );
}

fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut z = flate2::write::ZlibEncoder::new(
        Vec::with_capacity(data.len() / 8),
        flate2::Compression::default(),
    );
    let _ = z.write_all(data);
    z.finish().unwrap_or_default()
}
