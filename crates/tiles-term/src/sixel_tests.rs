use super::{REGISTERS, encode, percent};
use crate::image::Rgba;

fn solid(w: u32, h: u32, px: [u8; 4]) -> Rgba {
    Rgba::new(w, h, px.repeat((w * h) as usize)).unwrap()
}

/// A number at the front of `s`, and what follows it.
fn number(s: &[u8]) -> (usize, &[u8]) {
    let end = s
        .iter()
        .position(|b| !b.is_ascii_digit())
        .unwrap_or(s.len());
    let n = std::str::from_utf8(&s[..end]).unwrap().parse().unwrap();
    (n, &s[end..])
}

/// A sixel picture read back as a terminal draws it: its width and each
/// pixel's colour, red, green and blue in the percents its register holds,
/// `None` where nothing was drawn.
#[allow(clippy::many_single_char_names)] // w, h, x, y, r, g and b name the axes and channels.
fn decode(out: &[u8]) -> (usize, Vec<Option<[usize; 3]>>) {
    let body = out.strip_prefix(b"\x1bP0;1;0q\"1;1;").unwrap();
    let body = body.strip_suffix(b"\x1b\\").unwrap();
    let (w, rest) = number(body);
    let (h, mut rest) = number(&rest[1..]);
    let mut pixels = vec![None; w * h];
    let mut registers: Vec<Option<[usize; 3]>> = vec![None; REGISTERS];
    let (mut reg, mut x, mut band) = (0, 0, 0);
    while let Some((&b, tail)) = rest.split_first() {
        rest = tail;
        let (data, repeat) = match b {
            b'#' => {
                let (n, tail) = number(rest);
                reg = n;
                rest = tail;
                if let Some(tail) = rest.strip_prefix(b";2;") {
                    let (r, tail) = number(tail);
                    let (g, tail) = number(&tail[1..]);
                    let (bl, tail) = number(&tail[1..]);
                    registers[n] = Some([r, g, bl]);
                    rest = tail;
                }
                continue;
            }
            b'$' => {
                x = 0;
                continue;
            }
            b'-' => {
                (x, band) = (0, band + 1);
                continue;
            }
            b'!' => {
                let (n, tail) = number(rest);
                let (&data, tail) = tail.split_first().unwrap();
                rest = tail;
                (data, n)
            }
            _ => (b, 1),
        };
        for _ in 0..repeat {
            for dy in (0..6).filter(|dy| (data - 63) & (1 << dy) != 0) {
                let y = band * 6 + dy;
                if y < h {
                    pixels[y * w + x] = registers[reg];
                }
            }
            x += 1;
        }
    }
    (w, pixels)
}

/// Whether `v` comes back as percent `p` within the encoder's own step:
/// sixel writes a channel as a whole percent of 255, so rounding to the
/// nearest one moves it at most half a percent, 1.275 of 255.
fn within_half_a_percent(p: usize, v: u8) -> bool {
    (p * 255).abs_diff(usize::from(v) * 100) * 2 <= 255
}

/// A dark card's colours: two cool neutrals, a bluish near-black and a
/// blue-grey (the cube turned both teal), then the plain theme's dark card,
/// ink, muted text and accent.
const DARK: [[u8; 3]; 6] = [
    [20, 26, 38],
    [70, 80, 100],
    [0x22, 0x21, 0x1e],
    [0xeb, 0xe6, 0xdc],
    [0xaa, 0xa4, 0x9a],
    [0x41, 0xca, 0xcf],
];
/// A light card's: two cool neutrals, a blue-black and a light blue-grey,
/// then the plain theme's light card, ink, muted text and accent.
const LIGHT: [[u8; 3]; 6] = [
    [40, 48, 64],
    [150, 160, 178],
    [0xf9, 0xf7, 0xf2],
    [0x2a, 0x27, 0x23],
    [0x6b, 0x66, 0x5e],
    [0x2c, 0x7a, 0x75],
];

/// A card of `theme`'s colours: a stripe of each, 8 rows high, over a
/// field of 32 by 32 shades, each pixel its own, more colours than the
/// registers hold, as a card's anti-aliased edges are.
#[allow(clippy::many_single_char_names)] // w, h, x, y, r, g and b name the axes and channels.
fn card(theme: [[u8; 3]; 6]) -> Rgba {
    let stripes = theme.len() * 8;
    let (w, h) = (64usize, stripes + 32);
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let px = if y < stripes {
                theme[y / 8]
            } else {
                let [r, g, b] = theme[0];
                let (sx, sy) = (
                    u8::try_from(x % 32).unwrap(),
                    u8::try_from(y - stripes).unwrap(),
                );
                [r.wrapping_add(sx * 7), g.wrapping_add(sy * 7), b ^ sx]
            };
            data.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    Rgba::new(64, u32::try_from(h).unwrap(), data).unwrap()
}

#[test]
fn a_cards_colours_come_back_within_half_a_percent_light_and_dark() {
    for (name, theme) in [("dark", DARK), ("light", LIGHT)] {
        let (w, pixels) = decode(&encode(&card(theme)));
        for (i, want) in theme.iter().enumerate() {
            for y in i * 8..i * 8 + 8 {
                for x in 0..w {
                    let got = pixels[y * w + x].expect("every opaque pixel is drawn");
                    assert!(
                        (0..3).all(|c| within_half_a_percent(got[c], want[c])),
                        "{name} colour {i} {want:?} came back as {got:?} percent"
                    );
                }
            }
        }
    }
}

#[test]
fn more_colours_than_registers_draw_every_pixel_the_same_each_time() {
    let img = card(DARK);
    let out = encode(&img);
    let text = String::from_utf8(out.clone()).unwrap();
    assert_eq!(text.matches(";2;").count(), REGISTERS);
    let (_, pixels) = decode(&out);
    assert!(pixels.iter().all(Option::is_some));
    assert_eq!(out, encode(&img), "the same picture, the same bytes");
}

/// A channel at whole percent `p`, as the 8 bits that come back as it.
fn at(p: u8) -> u8 {
    u8::try_from((u32::from(p) * 255 + 50) / 100).unwrap()
}

#[test]
fn a_colour_past_the_last_register_takes_the_nearest() {
    // 256 colours three pixels each, every one a register: red, green and
    // blue ramps of whole percents. Then one pixel of 100, 1, 0 percent:
    // one percent from pure red, which is the nearest by construction
    // (99, 0, 0 and 0, 1, 0 are further), and the lowest register would be
    // black.
    let mut palette: Vec<[u8; 3]> = (0..=100).map(|p| [at(p), 0, 0]).collect();
    palette.extend((1..=100).map(|p| [0, at(p), 0]));
    palette.extend((1..=55).map(|p| [0, 0, at(p)]));
    assert_eq!(palette.len(), REGISTERS);
    let mut data: Vec<u8> = palette
        .iter()
        .flat_map(|c| [c[0], c[1], c[2], 255].repeat(3))
        .collect();
    data.extend_from_slice(&[at(100), at(1), 0, 255]);
    let w = u32::try_from(data.len() / 4).unwrap();
    let (_, pixels) = decode(&encode(&Rgba::new(w, 1, data).unwrap()));
    assert_eq!(pixels.last(), Some(&Some([100, 0, 0])));
}

#[test]
fn a_solid_block_is_one_register_run_length_encoded() {
    let out = String::from_utf8(encode(&solid(10, 6, [255, 0, 0, 255]))).unwrap();
    assert_eq!(out, "\x1bP0;1;0q\"1;1;10;6#0;2;100;0;0#0!10~-\x1b\\");
}

#[test]
fn partial_bands_and_transparency() {
    let mut img = solid(2, 7, [0, 0, 0, 255]);
    img.data[3] = 0;
    let out = String::from_utf8(encode(&img)).unwrap();
    assert!(out.starts_with("\x1bP0;1;0q\"1;1;2;7#0;2;0;0;0#0"));
    assert_eq!(out.matches('-').count(), 2);
    assert!(out.contains("#0}~-#0@@-"));
}

#[test]
fn the_most_used_colour_takes_the_first_register() {
    let mut img = solid(3, 1, [0, 0, 255, 255]);
    img.data[..4].copy_from_slice(&[128, 128, 128, 255]);
    let out = String::from_utf8(encode(&img)).unwrap();
    assert!(out.contains("#0;2;0;0;100#1;2;50;50;50#0"), "{out:?}");
    assert_eq!((percent(0), percent(1), percent(2)), (0, 0, 1));
    assert_eq!((percent(128), percent(255)), (50, 100));
}

#[test]
fn output_is_only_sixel_syntax() {
    let data: Vec<u8> = (0..64u32 * 13).flat_map(u32::to_le_bytes).collect();
    let out = encode(&Rgba::new(64, 13, data).unwrap());
    let body = &out[2..out.len() - 2];
    assert!(body.iter().all(|&b| (0x20..0x7f).contains(&b)));
}
