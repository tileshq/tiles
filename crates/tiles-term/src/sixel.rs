//! Sixel, for terminals with sixel and no kitty graphics (ADR-004).
//!
//! Each picture has a palette of its own, its colours at the precision sixel
//! writes them, a whole percent a channel. A mark's colour, one that fills a
//! 2x2 block somewhere in the picture (a bar, a dot, a swatch, a stroke),
//! always gets a register of its own, so it comes back within half a percent
//! of what the engine drew. Any other colour, an anti-aliased shade at an
//! edge, takes the nearest register already given whose every channel is
//! within [`MERGE`] percent of it, else a register of its own. The
//! background goes first (below), then marks, then the rest, the most used
//! first in each, up to [`REGISTERS`]; a colour past the last register takes
//! the nearest. Equal counts and equal
//! distances go to the lower colour and register, so a picture always
//! encodes to the same bytes.
//! Pixels under half opacity are left transparent (P2=1), as foot and
//! Windows Terminal draw them. A terminal that paints them anyway paints
//! them in register 0, as a VT340 does for P2=0 or 2, so register 0 holds
//! the picture's background ([`Census::background`]): a card's clear
//! margin then shows the card's own colour there, never a bar's. iTerm2
//! paints them in some register of the palette whatever P2 says, so for it
//! [`encode_filled`] leaves no pixel clear: every pixel not wholly opaque,
//! a card's margin, its rounded corners and its anti-aliased edge, is laid
//! on the colour under the card where it is known, else on the card's own.
//! The output holds only the DCS introducer, numbers, the sixel data
//! characters `?` to `~`, `#`, `!`, `$`, `-` and the ST terminator.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use crate::image::Rgba;

/// The most colour registers one picture defines.
const REGISTERS: usize = 256;

/// How far, in percent on every channel, a shade that is no mark's colour
/// may be from the register it takes. Edge shades are most of a card's
/// colours; sharing registers keeps the picture small and the terminal's
/// work low, as each register drawn in a band is one more walk across it.
const MERGE: u32 = 2;

/// How many pixels in from a clear margin [`Census::read_inside`] reads a
/// row: past a card's border and its anti-aliased edge, at scale 1 or 2,
/// and short of its content.
const INSET: usize = 4;

/// A channel as the whole percent sixel writes it, rounded to the nearest.
fn percent(v: u8) -> u32 {
    (u32::from(v) * 100 + 127) / 255
}

/// A pixel's colour at sixel's precision, as one number.
fn colour(p: [u8; 4]) -> u32 {
    (percent(p[0]) << 16) | (percent(p[1]) << 8) | percent(p[2])
}

/// A colour's red, green and blue percents.
fn channels(c: u32) -> [u32; 3] {
    [c >> 16, (c >> 8) & 0xff, c & 0xff]
}

/// The register of the colour in `palette` nearest `c` among those within
/// `within` percent of it on every channel, or among all of them.
fn nearest(palette: &[u32], c: u32, within: Option<u32>) -> Option<usize> {
    let want = channels(c);
    // The first of equals: the lower register.
    palette
        .iter()
        .enumerate()
        .filter_map(|(reg, p)| {
            let have = channels(*p);
            let apart: [u32; 3] = std::array::from_fn(|i| want[i].abs_diff(have[i]));
            within
                .is_none_or(|most| apart.iter().all(|&d| d <= most))
                .then(|| (apart.iter().map(|d| d * d).sum::<u32>(), reg))
        })
        .min()
        .map(|(_, reg)| reg)
}

/// A pixel at half opacity or more at sixel's precision; a clear one, none.
fn drawn(p: [u8; 4]) -> Option<u32> {
    (p[3] >= 128).then(|| colour(p))
}

/// `line`, one row of pixels, at sixel's precision by `conv`, into `row`.
/// A card is mostly runs of one colour: each run is converted once.
fn convert(line: &[[u8; 4]], conv: impl Fn([u8; 4]) -> Option<u32>, row: &mut Vec<Option<u32>>) {
    row.clear();
    let mut last: Option<([u8; 4], Option<u32>)> = None;
    row.extend(line.iter().map(|p| match last {
        Some((seen, c)) if seen == *p => c,
        _ => {
            let c = conv(*p);
            last = Some((*p, c));
            c
        }
    }));
}

/// What a picture's palette is made from, read a row at a time: no buffer
/// as large as the picture is made, as one made and dropped for each
/// picture has the allocator give its heap back to the system and fault it
/// in again for the next.
#[derive(Default)]
struct Census {
    /// How many pixels have each colour.
    count: HashMap<u32, usize>,
    /// The colours that fill a 2x2 block: the marks'.
    marks: HashSet<u32>,
    /// How often each colour is found [`INSET`] pixels in from a row's
    /// drawn part where clear pixels lie beyond it ([`Census::background`]).
    inside: HashMap<u32, usize>,
}

impl Census {
    /// The census of `px`, rows of `w`, each pixel's colour by `conv`.
    fn of(px: &[[u8; 4]], w: usize, conv: impl Fn([u8; 4]) -> Option<u32> + Copy) -> Self {
        let mut census = Self::default();
        let (mut above, mut row) = (Vec::with_capacity(w), Vec::with_capacity(w));
        // The last mark found, as a flat area finds the same one at each pixel.
        let mut last = None;
        for (y, line) in px.chunks_exact(w.max(1)).enumerate() {
            convert(line, conv, &mut row);
            for run in row.chunk_by(|a, b| a == b) {
                if let Some(c) = run[0] {
                    *census.count.entry(c).or_default() += run.len();
                }
            }
            if y > 0 {
                for x in 0..w.saturating_sub(1) {
                    if let Some(c) = above[x]
                        && last != Some(c)
                        && above[x + 1] == Some(c)
                        && row[x] == Some(c)
                        && row[x + 1] == Some(c)
                    {
                        census.marks.insert(c);
                        last = Some(c);
                    }
                }
            }
            census.read_inside(&row);
            std::mem::swap(&mut above, &mut row);
        }
        census
    }

    /// Counts the colours of `row` [`INSET`] pixels in from its drawn part
    /// where clear pixels lie beyond it, inside a card's border. An edge
    /// with no clear pixels beyond it, where a strip is cut through the
    /// card, is not read.
    fn read_inside(&mut self, row: &[Option<u32>]) {
        let (Some(first), Some(last)) = (
            row.iter().position(Option::is_some),
            row.iter().rposition(Option::is_some),
        ) else {
            return;
        };
        if last < first + 2 * INSET {
            return;
        }
        let inside = [
            (first > 0).then_some(first + INSET),
            (last + 1 < row.len()).then_some(last - INSET),
        ];
        for c in inside.into_iter().flatten().filter_map(|x| row[x]) {
            *self.inside.entry(c).or_default() += 1;
        }
    }

    /// The picture's background: the colour most often found inside a
    /// card's border ([`Census::read_inside`]). None where no row has a
    /// clear margin.
    fn background(&self) -> Option<u32> {
        most(&self.inside)
    }

    /// The colour most used.
    fn most_used(&self) -> Option<u32> {
        most(&self.count)
    }
}

/// The colour most counted in `count`, of equals the lower colour.
fn most(count: &HashMap<u32, usize>) -> Option<u32> {
    count
        .iter()
        .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
        .map(|(c, _)| *c)
}

/// `p` laid on `under`, a colour in percents: opaque, at sixel's precision.
/// An opaque pixel keeps its own colour.
fn laid(p: [u8; 4], under: u32) -> u32 {
    if p[3] == u8::MAX {
        return colour(p);
    }
    let a = u32::from(p[3]);
    let under = channels(under).map(|c| u8::try_from((c * 255 + 50) / 100).unwrap_or(u8::MAX));
    let mix = |i: usize| {
        u8::try_from((u32::from(p[i]) * a + u32::from(under[i]) * (255 - a) + 127) / 255)
            .unwrap_or(u8::MAX)
    };
    colour([mix(0), mix(1), mix(2), 255])
}

/// The palette `census` gives, `first` in register 0, and each colour's
/// register.
fn palette(census: &Census, first: Option<u32>) -> (Vec<u32>, HashMap<u32, usize>) {
    let mut ranked: Vec<(bool, usize, u32)> = census
        .count
        .iter()
        .map(|(c, n)| (census.marks.contains(c), *n, *c))
        .collect();
    ranked.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(a.2.cmp(&b.2)));
    // The background first, register 0: see the module's notes.
    if let Some(at) = first.and_then(|bg| ranked.iter().position(|r| r.2 == bg)) {
        let bg = ranked.remove(at);
        ranked.insert(0, bg);
    }
    let mut palette: Vec<u32> = Vec::new();
    let mut register = HashMap::with_capacity(ranked.len());
    for (mark, _, c) in ranked {
        let shared = (!mark).then(|| nearest(&palette, c, Some(MERGE))).flatten();
        let reg = match shared {
            Some(reg) => reg,
            None if palette.len() < REGISTERS => {
                palette.push(c);
                palette.len() - 1
            }
            None => nearest(&palette, c, None).unwrap_or(0),
        };
        register.insert(c, reg);
    }
    (palette, register)
}

/// The image as one sixel picture, its pixels under half opacity left
/// clear: see the module's notes.
#[must_use]
pub fn encode(img: &Rgba) -> Vec<u8> {
    let census = Census::of(img.data.as_chunks::<4>().0, img.width as usize, drawn);
    let first = census.background();
    picture(img, &census, first, drawn)
}

/// The image as one sixel picture with no pixel left clear, for a terminal
/// that paints them (see the module's notes): each pixel not wholly opaque
/// laid on `under`, the colour the picture sits on, where it is known, else
/// on the picture's background, else on its colour most used.
#[must_use]
pub fn encode_filled(img: &Rgba, under: Option<(u8, u8, u8)>) -> Vec<u8> {
    let (px, w) = (img.data.as_chunks::<4>().0, img.width as usize);
    // The picture as drawn is read only where nothing is known under it.
    let found = under.is_none().then(|| Census::of(px, w, drawn));
    let fill = under
        .map(|(r, g, b)| colour([r, g, b, u8::MAX]))
        .or_else(|| found.as_ref().and_then(Census::background))
        .or_else(|| found.as_ref().and_then(Census::most_used));
    if let Some(fill) = fill {
        let laid = move |p| Some(laid(p, fill));
        return picture(img, &Census::of(px, w, laid), Some(fill), laid);
    }
    // No pixel is drawn: none is laid on anything.
    let census = found.unwrap_or_else(|| Census::of(px, w, drawn));
    picture(img, &census, None, drawn)
}

/// `img` as one sixel picture of the palette `census` gives, `first` in
/// register 0, each pixel's colour by `conv`.
#[allow(clippy::many_single_char_names)] // w, h, r, g and b name the axes and channels.
fn picture(
    img: &Rgba,
    census: &Census,
    first: Option<u32>,
    conv: impl Fn([u8; 4]) -> Option<u32> + Copy,
) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let px = img.data.as_chunks::<4>().0;
    let (palette, register) = palette(census, first);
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
    let mut row = Vec::with_capacity(w);
    for band in 0..h.div_ceil(6) {
        for (dy, y) in (band * 6..(band * 6 + 6).min(h)).enumerate() {
            // A row a run of one colour at a time: its register is looked
            // up once, and its sixels set in one sweep.
            convert(&px[y * w..y * w + w], conv, &mut row);
            let mut x = 0;
            for run in row.chunk_by(|a, b| a == b) {
                let (lo, hi) = (x, x + run.len() - 1);
                x += run.len();
                let Some(c) = run[0] else {
                    continue;
                };
                let reg = register[&c];
                for bits in &mut sixels[reg * w + lo..=reg * w + hi] {
                    *bits |= 1 << dy;
                }
                span[reg] = Some(span[reg].map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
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
pub(crate) mod tests;
