use super::{MERGE, REGISTERS, encode, encode_filled, percent};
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
pub(crate) fn decode(out: &[u8]) -> (usize, Vec<Option<[usize; 3]>>) {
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
pub(crate) fn within_half_a_percent(p: usize, v: u8) -> bool {
    within(p, v, 0)
}

/// Whether `v` comes back as percent `p` within `merged` whole percents
/// plus the half a percent of sixel's own rounding.
pub(crate) fn within(p: usize, v: u8, merged: u32) -> bool {
    (p * 255).abs_diff(usize::from(v) * 100) * 2 <= 255 * (2 * merged as usize + 1)
}

/// A dark card's colours: two cool neutrals, a bluish near-black and a
/// blue-grey (the cube turned both teal), then the plain theme's dark card,
/// ink, muted text and accent.
pub(crate) const DARK: [[u8; 3]; 6] = [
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
fn many_shades_draw_every_pixel_the_same_each_time() {
    let img = card(DARK);
    let out = encode(&img);
    let text = String::from_utf8(out.clone()).unwrap();
    assert!(text.matches(";2;").count() <= REGISTERS);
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
    // 256 marks, each a 2x2 block, every one a register: red, green and
    // blue ramps of whole percents. Then one pixel of 100, 0, 100 percent,
    // far from every register: pure red is the nearest by construction
    // (55 percent blue is further), and the lowest register would be black.
    let mut palette: Vec<[u8; 3]> = (0..=100).map(|p| [at(p), 0, 0]).collect();
    palette.extend((1..=100).map(|p| [0, at(p), 0]));
    palette.extend((1..=55).map(|p| [0, 0, at(p)]));
    assert_eq!(palette.len(), REGISTERS);
    let mut row: Vec<u8> = palette
        .iter()
        .flat_map(|c| [c[0], c[1], c[2], 255].repeat(2))
        .collect();
    row.extend_from_slice(&[at(100), 0, at(100), 255]);
    let mut data = row.clone();
    data.extend_from_slice(&row);
    let w = u32::try_from(row.len() / 4).unwrap();
    let (w, pixels) = decode(&encode(&Rgba::new(w, 2, data).unwrap()));
    assert_eq!(pixels[w - 1], Some([100, 0, 0]));
    assert_eq!(pixels[0], Some([0, 0, 0]), "every mark kept its register");
}

#[test]
fn a_mark_one_percent_from_a_large_area_keeps_its_register() {
    // A field of 50 percent grey with a 2x2 block one percent redder: a
    // mark, so its own register. Beside it one lone pixel one percent
    // greener: an edge shade, so the field's register.
    let field = [at(50), at(50), at(50), 255];
    let mut img = solid(24, 12, field);
    let set = |img: &mut Rgba, x: usize, y: usize, px: [u8; 4]| {
        img.data[(y * 24 + x) * 4..][..4].copy_from_slice(&px);
    };
    for (x, y) in [(4, 4), (5, 4), (4, 5), (5, 5)] {
        set(&mut img, x, y, [at(51), at(50), at(50), 255]);
    }
    set(&mut img, 10, 4, [at(50), at(51), at(50), 255]);
    let (w, pixels) = decode(&encode(&img));
    assert_eq!(pixels[4 * w + 4], Some([51, 50, 50]));
    assert_eq!(pixels[5 * w + 5], Some([51, 50, 50]));
    assert_eq!(pixels[4 * w + 10], Some([50, 50, 50]));
    assert_eq!(pixels[0], Some([50, 50, 50]));
}

/// A blend of `a` over `b` at `cover` of 255, as an anti-aliased edge is.
pub(crate) fn blend(a: [u8; 3], b: [u8; 3], cover: u32) -> [u8; 3] {
    std::array::from_fn(|i| {
        u8::try_from((u32::from(a[i]) * cover + u32::from(b[i]) * (255 - cover) + 127) / 255)
            .unwrap()
    })
}

/// A dark card with three anti-aliased discs, the accent, the blue-grey and
/// the ink, their edges covering a pixel by any amount as a renderer's do,
/// and a line of muted text one pixel wide with anti-aliased shades.
#[allow(clippy::many_single_char_names)] // w, h, x, y, r, g and b name the axes and channels.
fn anti_aliased_card() -> Rgba {
    let [bg, blue_grey, _, ink, muted, accent] = DARK;
    let (w, h) = (400u32, 140u32);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let disc = [(70.0, accent), (200.0, blue_grey), (330.0, ink)]
                .into_iter()
                .find_map(|(cx, c)| {
                    let cover = (60.5 - (fx - cx).hypot(fy - 66.0)).clamp(0.0, 1.0);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let cover = (cover * 255.0).round() as u32;
                    (cover > 0).then_some((c, cover))
                });
            let px = match disc {
                Some((c, cover)) => blend(c, bg, cover),
                None if (10..390).contains(&x) && y == 134 => muted,
                None if (10..390).contains(&x) && (y == 133 || y == 135) => {
                    blend(muted, bg, 40 + x % 5 * 20)
                }
                None => bg,
            };
            data.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    Rgba::new(w, h, data).unwrap()
}

/// Whole percents of `c`, a channel's colour as sixel writes it.
fn percents(c: [u8; 3]) -> [u32; 3] {
    c.map(percent)
}

#[test]
fn an_anti_aliased_card_takes_few_registers_and_keeps_its_colours() {
    let img = anti_aliased_card();
    let [bg, blue_grey, _, ink, muted, accent] = DARK;
    let shades = img
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| percents([p[0], p[1], p[2]]))
        .collect::<std::collections::HashSet<_>>()
        .len();
    // Each register an edge shade takes is more than MERGE percent from the
    // ones before it on some channel. A blend of two colours runs along a
    // line, so its widest channel parts them by about MERGE once rounding to
    // whole percents is taken off: a blend whose widest channel spans S
    // percent holds about S / MERGE + 1 registers, one more for rounding at
    // its ends. Here: the background and four blends. One register a shade,
    // as a palette without sharing gives, is what this saves.
    let span = |a: [u8; 3]| {
        let (a, b) = (percents(a), percents(bg));
        (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap()
    };
    let bound = 1 + [accent, blue_grey, ink, muted]
        .iter()
        .map(|&c| span(c) / MERGE + 2)
        .sum::<u32>();
    let out = encode(&img);
    let registers = String::from_utf8(out.clone())
        .unwrap()
        .matches(";2;")
        .count();
    assert!(
        u32::try_from(registers).unwrap() <= bound && registers < shades,
        "{registers} registers for {shades} shades, at most {bound}"
    );
    let (w, pixels) = decode(&out);
    for (i, px) in img.data.as_chunks::<4>().0.iter().enumerate() {
        let got = pixels[i].expect("every opaque pixel is drawn");
        assert!(
            (0..3).all(|c| within(got[c], px[c], MERGE)),
            "pixel {i} {px:?} came back as {got:?}"
        );
    }
    // The marks, the discs' insides and the background, come back within
    // half a percent; so does the text, whose colour is the most used of
    // its shades and so has a register of its own.
    for (x, y, want) in [
        (70, 66, accent),
        (2, 2, bg),
        (330, 66, ink),
        (100, 134, muted),
    ] {
        let got = pixels[y * w + x].unwrap();
        assert!(
            (0..3).all(|c| within_half_a_percent(got[c], want[c])),
            "{want:?} at {x},{y} came back as {got:?}"
        );
    }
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
fn filled_a_clear_pixel_too_narrow_for_a_background_takes_the_colour_most_used() {
    // Too narrow to read a background in: the clear pixel takes the colour
    // most used, and the band's rows past the picture are not drawn.
    let mut img = solid(2, 7, [0, 0, 0, 255]);
    img.data[3] = 0;
    let out = String::from_utf8(encode_filled(&img, None)).unwrap();
    assert!(out.starts_with("\x1bP0;1;0q\"1;1;2;7#0;2;0;0;0#0"));
    assert_eq!(out.matches('-').count(), 2);
    assert!(out.contains("#0~~-#0@@-"), "{out:?}");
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

/// The colour register 0 is given in `out`, in percents: what a terminal
/// that paints the pixels a picture leaves clear paints them in, as a VT340
/// does for P2=0 or 2 and iTerm2 does whatever P2 says.
fn register_0(out: &[u8]) -> Option<[usize; 3]> {
    let text = std::str::from_utf8(out).ok()?;
    let def = text.split('#').find_map(|d| d.strip_prefix("0;2;"))?;
    let mut n = def.split(';').map(|v| v.parse().ok());
    Some([n.next()??, n.next()??, n.next()??])
}

/// A strip of a card as the wrapper cuts one, rows through its bars: a
/// clear margin each side (shadow under half opacity), the card's border
/// two pixels wide, its background, and between them a bar wider than the
/// background shown, so the bar is the colour most used.
fn strip(card: [u8; 3], border: [u8; 3], bar: [u8; 3]) -> Rgba {
    let (w, h) = (120usize, 12usize);
    let mut data = Vec::with_capacity(w * h * 4);
    for _ in 0..h {
        for x in 0..w {
            let px = match x {
                0..10 | 110.. => [0, 0, 0, 0],
                10..12 | 108..110 => [border[0], border[1], border[2], 255],
                12..24 | 96..108 => [card[0], card[1], card[2], 255],
                _ => [bar[0], bar[1], bar[2], 255],
            };
            data.extend_from_slice(&px);
        }
    }
    Rgba::new(120, 12, data).unwrap()
}

/// `strip` with a card's edge as the engine draws one: two clear rows over
/// it, its top-left corner rounded off (clear), a shadow under half opacity
/// beside its border, and the border's outer pixel anti-aliased, over half.
pub(crate) fn edged_strip(card: [u8; 3], border: [u8; 3], bar: [u8; 3]) -> Rgba {
    let mut img = strip(card, border, bar);
    for y in 0..12 {
        for x in 0..120 {
            let px = &mut img.data[(y * 120 + x) * 4..][..4];
            match (y, x) {
                (0..2, _) | (2..4, 0..14) => px.copy_from_slice(&[0, 0, 0, 0]),
                (_, 8 | 9) => px.copy_from_slice(&[0, 0, 0, 60]),
                (_, 10) => px[3] = 200,
                _ => {}
            }
        }
    }
    img
}

#[test]
fn a_cards_clear_margin_painted_from_register_0_shows_the_cards_background() {
    for (name, theme) in [("dark", DARK), ("light", LIGHT)] {
        // The plain theme's card, muted text as the border, its accent bar.
        let (card, border, bar) = (theme[2], theme[4], theme[5]);
        let out = encode(&strip(card, border, bar));
        let (w, pixels) = decode(&out);
        // The margin is still clear, for the terminals that keep it so.
        assert!(
            pixels
                .chunks(w)
                .all(|row| row[..10].iter().all(Option::is_none))
        );
        let fill = register_0(&out).unwrap_or_else(|| panic!("{name}: no register 0: {out:?}"));
        assert!(
            (0..3).all(|i| within_half_a_percent(fill[i], card[i])),
            "{name}: clear pixels painted {fill:?} percent, the card is {card:?}"
        );
    }
}

/// [`edged_strip`] of the plain theme's dark card as the encoder at commit
/// f0787b4d wrote it, before any pixel was filled: what foot and Windows
/// Terminal are sent, byte for byte. Its margin, rounded corner and shadow
/// are clear.
pub(crate) const FOOT_EDGED: &str = concat!(
    "\x1bP0;1;0q\"1;1;120;12#0;2;13;13;12#1;2;25;79;81#2;2;67;64;60",
    "#0!12?oo!10{!72?!12{$#1!24?!72{$#2!10?oo!96?{{-",
    "#0!12?!12~!72?!12~$#1!24?!72~$#2!10?~~!96?~~-\x1b\\",
);

/// [`edged_strip`] of the plain theme's dark card.
pub(crate) fn dark_edged() -> Rgba {
    edged_strip(DARK[2], DARK[4], DARK[5])
}

#[test]
fn a_cards_margin_corners_and_shadow_stay_clear_byte_for_byte_as_before() {
    let out = encode(&dark_edged());
    assert_eq!(String::from_utf8(out.clone()).unwrap(), FOOT_EDGED);
    let (w, pixels) = decode(&out);
    for (x, y) in [(0, 0), (60, 1), (3, 3), (13, 2), (8, 6), (9, 6), (115, 11)] {
        assert_eq!(pixels[y * w + x], None, "{x},{y} drawn");
    }
}

#[test]
fn filled_a_cards_margin_corners_and_edge_are_painted_in_its_background() {
    for (name, theme) in [("dark", DARK), ("light", LIGHT)] {
        // The plain theme's card, muted text as the border, its accent bar.
        let (card, border, bar) = (theme[2], theme[4], theme[5]);
        let out = encode_filled(&edged_strip(card, border, bar), None);
        let (w, pixels) = decode(&out);
        // Nothing is left to a terminal's own rule for unset pixels.
        let clear = pixels.iter().filter(|p| p.is_none()).count();
        assert_eq!(clear, 0, "{name}: {clear} pixels left clear");
        let px = |x: usize, y: usize| pixels[y * w + x].unwrap();
        // The margin, the rounded-off corner and the rows over the card:
        // the card's colour within sixel's own half a percent.
        for (x, y) in [(0, 0), (60, 1), (3, 3), (13, 2), (5, 7), (115, 11)] {
            let got = px(x, y);
            assert!(
                (0..3).all(|i| within_half_a_percent(got[i], card[i])),
                "{name}: margin at {x},{y} painted {got:?} percent, the card is {card:?}"
            );
        }
        // The shadow and the anti-aliased border laid on the card's colour,
        // as a terminal blends them: within one whole percent more, as the
        // background is held at whole percents and the blend rounds to a
        // byte before sixel's own rounding.
        for (x, cover, over) in [(8, 60, [0, 0, 0]), (10, 200, border)] {
            let want = blend(over, card, cover);
            let got = px(x, 6);
            assert!(
                (0..3).all(|i| within(got[i], want[i], 1)),
                "{name}: edge at {x} painted {got:?} percent, want {want:?}"
            );
        }
        // Register 0 holds the background, for the band's rows past the
        // picture.
        let fill = register_0(&out).unwrap_or_else(|| panic!("{name}: no register 0: {out:?}"));
        assert!(
            (0..3).all(|i| within_half_a_percent(fill[i], card[i])),
            "{name}: register 0 is {fill:?} percent, the card is {card:?}"
        );
    }
}

#[test]
fn filled_on_the_colour_under_the_card_its_margin_and_corners_show_that_colour() {
    let (card, border, bar) = (DARK[2], DARK[4], DARK[5]);
    for under in [[255, 255, 255], [0x0c, 0x10, 0x18]] {
        let out = encode_filled(
            &edged_strip(card, border, bar),
            Some((under[0], under[1], under[2])),
        );
        let (w, pixels) = decode(&out);
        let clear = pixels.iter().filter(|p| p.is_none()).count();
        assert_eq!(clear, 0, "{under:?}: {clear} pixels left clear");
        let px = |x: usize, y: usize| pixels[y * w + x].unwrap();
        for (x, y) in [(0, 0), (60, 1), (3, 3), (13, 2), (5, 7), (115, 11)] {
            let got = px(x, y);
            assert!(
                (0..3).all(|i| within_half_a_percent(got[i], under[i])),
                "{under:?}: margin at {x},{y} painted {got:?} percent"
            );
        }
        for (x, cover, over) in [(8, 60, [0, 0, 0]), (10, 200, border)] {
            let want = blend(over, under, cover);
            let got = px(x, 6);
            assert!(
                (0..3).all(|i| within(got[i], want[i], 1)),
                "{under:?}: edge at {x} painted {got:?} percent, want {want:?}"
            );
        }
        let inside = px(15, 6);
        assert!(
            (0..3).all(|i| within_half_a_percent(inside[i], card[i])),
            "{under:?}: the card painted {inside:?} percent, it is {card:?}"
        );
    }
}

#[test]
fn a_strip_cut_through_the_card_reads_its_background_at_the_clear_edge_only() {
    // The strip's right edge is cut through the bar: no clear pixels there.
    // Light, as its card is the higher colour: reading the cut edge too
    // would tie the bar with it, and the tie goes to the lower colour.
    let (card, bar) = (LIGHT[2], LIGHT[5]);
    let mut img = strip(card, LIGHT[4], bar);
    let keep = 100 * 4;
    img.data = img
        .data
        .chunks(120 * 4)
        .flat_map(|r| &r[..keep])
        .copied()
        .collect();
    img.width = 100;
    let fill = register_0(&encode(&img)).unwrap();
    assert!(
        (0..3).all(|i| within_half_a_percent(fill[i], card[i])),
        "{fill:?}"
    );
}

#[test]
fn output_is_only_sixel_syntax() {
    let data: Vec<u8> = (0..64u32 * 13).flat_map(u32::to_le_bytes).collect();
    let out = encode(&Rgba::new(64, 13, data).unwrap());
    let body = &out[2..out.len() - 2];
    assert!(body.iter().all(|&b| (0x20..0x7f).contains(&b)));
}

/// FNV-1a, 64 bits, over `bytes` from `hash`: a fingerprint of an
/// encoder's bytes.
fn fnv(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// `w` by `h` pixels of xorshift noise from `seed`, each channel a multiple
/// of `step`, alpha too, so clear, half-drawn and drawn pixels mix.
fn noise(w: u32, h: u32, seed: u64, step: u8) -> Rgba {
    let mut s = seed;
    let mut byte = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let b = s.to_le_bytes()[3];
        b - b % step
    };
    let data: Vec<u8> = (0..w * h * 4).map(|_| byte()).collect();
    Rgba::new(w, h, data).unwrap()
}

#[test]
fn the_encoders_bytes_are_pinned() {
    // A change to how the encoder works, such as making it faster, must not
    // change one byte a terminal is sent. A change meant to change them
    // updates these fingerprints and says why. Each is of the picture
    // encoded plain, filled, and filled on a colour, in turn; as the
    // encoder made them before it was made faster.
    let light_edged = edged_strip(LIGHT[2], LIGHT[4], LIGHT[5]);
    let pictures = [
        ("dark card", card(DARK), 0xe375_5ca7_4521_92c0_u64),
        ("light card", card(LIGHT), 0x7c9d_73e4_13b1_7852),
        (
            "anti-aliased card",
            anti_aliased_card(),
            0xeab4_e9eb_8ea3_38cf,
        ),
        ("dark edged strip", dark_edged(), 0x1029_4d66_e8c4_dda6),
        ("light edged strip", light_edged, 0xb235_96cc_ae47_7584),
        (
            "light strip",
            strip(LIGHT[2], LIGHT[4], LIGHT[5]),
            0x625b_6aff_767e_e379,
        ),
        (
            "one pixel",
            solid(1, 1, [9, 200, 30, 255]),
            0xd6a1_68ca_cb93_8213,
        ),
        (
            "a clear column",
            solid(1, 7, [9, 200, 30, 0]),
            0xbdd0_0322_77e9_3a95,
        ),
        ("noise 2x7", noise(2, 7, 1, 1), 0xf8c1_d9f9_0d5b_4ca0),
        ("noise 3x13", noise(3, 13, 2, 64), 0x5bee_e760_3ab8_3aad),
        ("noise 64x13", noise(64, 13, 3, 16), 0x878c_82a5_69a6_a886),
        ("noise 97x37", noise(97, 37, 4, 1), 0xe80d_739b_800e_2b74),
    ];
    for (name, img, want) in pictures {
        let got = [
            encode(&img),
            encode_filled(&img, None),
            encode_filled(&img, Some((12, 16, 24))),
        ]
        .iter()
        .fold(0xcbf2_9ce4_8422_2325, |h, out| fnv(h, out));
        assert_eq!(got, want, "{name}: {got:#x}");
    }
}
