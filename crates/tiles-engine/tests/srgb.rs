//! Every PNG the engine writes says its pixels are sRGB, with an `sRGB`
//! chunk ahead of the image data. A reader that manages colour (macOS's
//! image decoder, behind iTerm2's inline images and the companion window)
//! reads an untagged PNG as some other space and dulls saturated colours,
//! while a terminal that takes the bytes as sRGB (Ghostty) shows them as
//! drawn. Each test draws in every theme the build carries (ADR-037).

use std::path::PathBuf;

use tiles_engine::{Board, Engine, Entrance, Frame, Options, Placed, Scene, Theme};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The PNG's CRC-32 (ISO 3309, reflected, polynomial `0xedb88320`).
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The PNG's chunks in order, each as its type and its data. Panics on a
/// chunk whose CRC does not match, which a reader would drop or refuse.
fn chunks(png: &[u8]) -> Vec<(String, &[u8])> {
    assert!(png.starts_with(SIGNATURE), "not a PNG");
    let mut out = Vec::new();
    let mut at = SIGNATURE.len();
    while at < png.len() {
        let len = u32::from_be_bytes(png[at..at + 4].try_into().expect("a chunk length"));
        let len = usize::try_from(len).expect("a chunk length fits usize");
        let kind = String::from_utf8_lossy(&png[at + 4..at + 8]).into_owned();
        let crc = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().expect("a CRC"));
        assert_eq!(
            crc32(&png[at + 4..at + 8 + len]),
            crc,
            "{kind}: the CRC does not match"
        );
        out.push((kind, &png[at + 8..at + 8 + len]));
        // Length, type, data, CRC.
        at += 12 + len;
    }
    out
}

/// Panics unless `png` carries one `sRGB` chunk with the relative
/// colorimetric rendering intent before its first `IDAT`, and no `iCCP`
/// beside it.
fn assert_srgb(what: &str, png: &[u8]) {
    let chunks = chunks(png);
    let kinds: Vec<&str> = chunks.iter().map(|(k, _)| k.as_str()).collect();
    let srgb = kinds
        .iter()
        .position(|k| *k == "sRGB")
        .unwrap_or_else(|| panic!("{what}: no sRGB chunk in {kinds:?}"));
    let idat = kinds
        .iter()
        .position(|k| *k == "IDAT")
        .unwrap_or_else(|| panic!("{what}: no IDAT chunk in {kinds:?}"));
    assert!(
        srgb < idat,
        "{what}: sRGB comes after the image data in {kinds:?}"
    );
    assert_eq!(
        kinds.iter().filter(|k| **k == "sRGB").count(),
        1,
        "{what}: more than one sRGB chunk in {kinds:?}"
    );
    assert_eq!(
        chunks[srgb].1,
        [1],
        "{what}: the rendering intent should be relative colorimetric (1)"
    );
    assert!(
        !kinds.contains(&"iCCP"),
        "{what}: an sRGB PNG should not also carry an ICC profile: {kinds:?}"
    );
}

fn scene(engine: &Engine, form: &str, theme: Theme) -> Scene {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{form}.json"));
    let intent = tiles_intent::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let opts = Options {
        theme,
        ..Options::default()
    };
    engine.scene(&intent, &opts).unwrap()
}

/// Two cards side by side.
fn board(card: &Scene) -> Board {
    let gap = 16.0;
    Board {
        width: 2.0 * card.width + gap,
        height: card.height,
        tiles: vec![
            Placed {
                scene: card.clone(),
                x: 0.0,
                y: 0.0,
            },
            Placed {
                scene: card.clone(),
                x: card.width + gap,
                y: 0.0,
            },
        ],
    }
}

#[test]
fn a_card_png_says_it_is_srgb() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        let card = scene(&engine, "bar", theme);
        assert_srgb(
            &format!("card in {}", theme.name()),
            &engine.png(&card, 2.0).unwrap(),
        );
    }
}

#[test]
fn a_board_png_says_it_is_srgb() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        let card = scene(&engine, "bar", theme);
        assert_srgb(
            &format!("board in {}", theme.name()),
            &engine.board_png(&board(&card), 1.0).unwrap(),
        );
    }
}

/// Entrance frames are encoded at another zlib level, through another call.
#[test]
fn every_entrance_frame_says_it_is_srgb() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        let card = scene(&engine, "bar", theme);
        let frames = engine
            .board_entrance(&board(&card), 1.0, Entrance::Full)
            .unwrap();
        assert!(!frames.is_empty(), "an entrance has frames");
        for (n, png) in frames.iter().enumerate() {
            assert_srgb(&format!("frame {n} in {}", theme.name()), png);
        }
    }
}

/// The wrapper re-encodes bands, frames and flat fills from raw pixels.
#[test]
fn a_png_from_raw_pixels_says_it_is_srgb() {
    let (width, height) = (3, 2);
    // A made-up colour, not a theme's.
    let rgba = [12, 200, 90, 255].repeat(width * height);
    let frame = Frame {
        width: i32::try_from(width).unwrap(),
        height: i32::try_from(height).unwrap(),
        rgba,
    };
    assert_srgb("frame_png", &tiles_engine::frame_png(&frame).unwrap());
}

#[test]
fn a_blank_png_says_it_is_srgb() {
    assert_srgb("blank_png", &tiles_engine::blank_png(4, 4).unwrap());
}
