//! Sixel, for terminals with sixel and no kitty graphics (ADR-004).
//!
//! Each picture has a palette of its own: its colours at the precision sixel
//! writes them, a whole percent a channel, the most used first, up to
//! [`REGISTERS`]. A card's colours are flat, so each keeps a register of its
//! own and comes back within half a percent of what the engine drew; a
//! colour past the last register, a rare anti-aliased shade at an edge,
//! takes the nearest register. Equal counts and equal distances go to the
//! lower colour and register, so a picture always encodes to the same bytes.
//! Pixels under half opacity are left transparent.
//! The output holds only the DCS introducer, numbers, the sixel data
//! characters `?` to `~`, `#`, `!`, `$`, `-` and the ST terminator.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::image::Rgba;

/// The most colour registers one picture defines.
const REGISTERS: usize = 256;

/// A channel as the whole percent sixel writes it, rounded to the nearest.
fn percent(v: u8) -> u32 {
    (u32::from(v) * 100 + 127) / 255
}

/// A pixel's colour at sixel's precision, as one number.
fn colour(p: [u8; 4]) -> u32 {
    percent(p[0]) << 16 | percent(p[1]) << 8 | percent(p[2])
}

/// A colour's red, green and blue percents.
fn channels(c: u32) -> [u32; 3] {
    [c >> 16, c >> 8 & 0xff, c & 0xff]
}

/// The register of the colour in `palette` nearest `c`.
fn nearest(palette: &[u32], c: u32) -> usize {
    let [r, g, b] = channels(c);
    let distance = |p: &u32| {
        let [pr, pg, pb] = channels(*p);
        r.abs_diff(pr).pow(2) + g.abs_diff(pg).pow(2) + b.abs_diff(pb).pow(2)
    };
    // The first of equals: the lower register.
    palette
        .iter()
        .enumerate()
        .min_by_key(|(_, p)| distance(p))
        .map_or(0, |(i, _)| i)
}

/// The palette of `pixels`, the most used colour first, and each colour's
/// register.
fn palette(pixels: &[Option<u32>]) -> (Vec<u32>, HashMap<u32, usize>) {
    let mut count: HashMap<u32, usize> = HashMap::new();
    for run in pixels.chunk_by(|a, b| a == b) {
        if let Some(c) = run[0] {
            *count.entry(c).or_default() += run.len();
        }
    }
    let mut ranked: Vec<(u32, usize)> = count.into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let palette: Vec<u32> = ranked.iter().take(REGISTERS).map(|(c, _)| *c).collect();
    let register = ranked
        .iter()
        .enumerate()
        .map(|(i, (c, _))| {
            let reg = if i < REGISTERS {
                i
            } else {
                nearest(&palette, *c)
            };
            (*c, reg)
        })
        .collect();
    (palette, register)
}

/// The image as one sixel picture.
#[must_use]
#[allow(clippy::many_single_char_names)] // w, h, r, g and b name the axes and channels.
pub fn encode(img: &Rgba) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let pixels: Vec<Option<u32>> = img
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| (p[3] >= 128).then(|| colour(*p)))
        .collect();
    let (palette, register) = palette(&pixels);
    let mut regs: Vec<Option<usize>> = Vec::with_capacity(pixels.len());
    for run in pixels.chunk_by(|a, b| a == b) {
        let reg = run[0].map(|c| register[&c]);
        regs.extend(std::iter::repeat_n(reg, run.len()));
    }
    let mut out = String::new();
    let _ = write!(out, "\x1bP0;1;0q\"1;1;{w};{h}");
    for (reg, c) in palette.iter().enumerate() {
        let [r, g, b] = channels(*c);
        let _ = write!(out, "#{reg};2;{r};{g};{b}");
    }
    // Each register's sixels across the band, one row of `w` a register, and
    // the first and last columns it draws in: the columns past them are
    // never read, as a register's leading gap is one run and its trailing
    // gap is not sent.
    let mut sixels = vec![0u8; palette.len() * w];
    let mut span: Vec<Option<(usize, usize)>> = vec![None; palette.len()];
    for band in 0..h.div_ceil(6) {
        for (dy, y) in (band * 6..(band * 6 + 6).min(h)).enumerate() {
            for (x, reg) in regs[y * w..y * w + w].iter().enumerate() {
                if let Some(reg) = *reg {
                    sixels[reg * w + x] |= 1 << dy;
                    span[reg] = Some(span[reg].map_or((x, x), |(lo, hi)| (lo.min(x), hi.max(x))));
                }
            }
        }
        let mut first = true;
        for reg in 0..palette.len() {
            let Some((lo, hi)) = span[reg].take() else {
                continue;
            };
            if !first {
                out.push('$');
            }
            first = false;
            let _ = write!(out, "#{reg}");
            let mut run: Option<(u8, usize)> = (lo > 0).then_some((0, lo));
            for bits in &mut sixels[reg * w + lo..=reg * w + hi] {
                let bits = std::mem::take(bits);
                run = match run {
                    Some((b, n)) if b == bits => Some((b, n + 1)),
                    Some((b, n)) => {
                        push_run(&mut out, b, n);
                        Some((bits, 1))
                    }
                    None => Some((bits, 1)),
                };
            }
            if let Some((b, n)) = run
                && b != 0
            {
                push_run(&mut out, b, n);
            }
        }
        out.push('-');
    }
    out.push_str("\x1b\\");
    out.into_bytes()
}

fn push_run(out: &mut String, bits: u8, n: usize) {
    let c = char::from(63 + bits);
    if n > 3 {
        let _ = write!(out, "!{n}{c}");
    } else {
        for _ in 0..n {
            out.push(c);
        }
    }
}

#[cfg(test)]
#[path = "sixel_tests.rs"]
mod tests;
