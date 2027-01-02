//! Playbook M6: level strokes land on whole device pixels at every scale, so
//! a connector or a gridline draws as solid rows instead of a soft smear of
//! two solid rows and two faint ones. Each test draws in every theme the
//! build carries (ADR-037).

use std::path::PathBuf;

use tiles_engine::color::Rgba;
use tiles_engine::scene::{Part, Shape};
use tiles_engine::{Engine, Entrance, Moment, Options, Scene, Theme};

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

/// How far each device row in column `x` around `y` sits between the card
/// colour (0) and the stroke colour (1).
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::many_single_char_names
)] // Pixel coordinates and channel counts on a small card.
fn coverage(engine: &Engine, scene: &Scene, scale: f32, x: f32, y: f32, ink: Rgba) -> Vec<f32> {
    let frame = engine.frame_at(scene, scale, Moment::FINAL).unwrap();
    let card = engine.tokens().palette(scene.theme).card;
    let px = (x * scale) as i32;
    let cy = (y * scale) as i32;
    let span = (4.0 * scale).ceil() as i32 + 2;
    (cy - span..=cy + span)
        .map(|row| {
            let i = ((row * frame.width + px) * 4) as usize;
            let p = &frame.rgba[i..i + 3];
            let along = |c: usize, a: u8, b: u8| {
                let (a, b) = (f32::from(a), f32::from(b));
                if (b - a).abs() < 1.0 {
                    None
                } else {
                    Some((f32::from(p[c]) - a) / (b - a))
                }
            };
            let parts: Vec<f32> = [(0, card.r, ink.r), (1, card.g, ink.g), (2, card.b, ink.b)]
                .into_iter()
                .filter_map(|(c, a, b)| along(c, a, b))
                .collect();
            parts.iter().sum::<f32>() / parts.len() as f32
        })
        .collect()
}

/// Asserts each row is untouched or solid, and that some row is solid.
fn assert_crisp(what: &str, rows: &[f32]) {
    let soft: Vec<String> = rows
        .iter()
        .filter(|c| **c > 0.08 && **c < 0.92)
        .map(|c| format!("{c:.2}"))
        .collect();
    assert!(
        soft.is_empty(),
        "M6 {what}: half-covered rows {soft:?} in {rows:.2?}"
    );
    assert!(
        rows.iter().any(|c| *c >= 0.92),
        "M6 {what}: the stroke is missing from {rows:.2?}"
    );
}

const SCALES: [f32; 5] = [1.0, 1.5, 2.0, 2.5, 3.0];

#[test]
fn m6_dumbbell_connectors_draw_as_solid_rows_at_every_scale() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        let s = scene(&engine, "dumbbell", theme);
        let mut checked = 0;
        for item in s.part(Part::Guide) {
            let Shape::Line { points, .. } = &item.shape else {
                continue;
            };
            let ((x0, y), (x1, _)) = (points[0], points[points.len() - 1]);
            // Between the two dots, clear of both.
            if (x1 - x0).abs() < 30.0 {
                continue;
            }
            let x = f32::midpoint(x0, x1);
            for scale in SCALES {
                let rows = coverage(&engine, &s, scale, x, y, item.color);
                assert_crisp(&format!("dumbbell connector at {scale}x"), &rows);
            }
            checked += 1;
        }
        assert!(checked > 0, "M6: the dumbbell fixture has a long connector");
    }
}

#[test]
fn m6_gridlines_draw_as_one_solid_row_at_every_scale() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        gridlines_are_solid(&engine, theme);
    }
}

fn gridlines_are_solid(engine: &Engine, theme: Theme) {
    let s = scene(engine, "line", theme);
    let grid = s.part(Part::Grid).nth(1).expect("M6: a gridline");
    let Shape::Line { points, .. } = &grid.shape else {
        panic!("a gridline is a line")
    };
    // Left of the first point, so no data line crosses the sample.
    let (x, y) = (points[0].0 + 2.0, points[0].1);
    for scale in SCALES {
        let rows = coverage(engine, &s, scale, x, y, grid.color);
        assert_crisp(&format!("{theme:?} gridline at {scale}x"), &rows);
        let solid = rows.iter().filter(|c| **c >= 0.92).count();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let want = scale.round().max(1.0) as usize;
        assert_eq!(
            solid, want,
            "M6: a 1 px gridline is {want} device rows at {scale}x"
        );
    }
}

/// A board draws each card as the card draws alone, offset by whole device
/// pixels, so a row of cards is as crisp as one card.
#[test]
fn a_board_draws_each_card_as_it_draws_alone() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        board_draws_each_card_alone(&engine, theme);
    }
}

fn board_draws_each_card_alone(engine: &Engine, theme: Theme) {
    let card = scene(engine, "big-number", theme);
    let alone = engine.png(&card, 2.0).unwrap();
    let one = tiles_engine::Board {
        width: card.width,
        height: card.height,
        tiles: vec![tiles_engine::Placed {
            scene: card.clone(),
            x: 0.0,
            y: 0.0,
        }],
    };
    assert_eq!(engine.board_png(&one, 2.0).unwrap(), alone);

    let gap = 16.0;
    let two = tiles_engine::Board {
        width: 2.0 * card.width + gap,
        tiles: vec![
            one.tiles[0].clone(),
            tiles_engine::Placed {
                scene: card.clone(),
                x: card.width + gap,
                y: 0.0,
            },
        ],
        ..one
    };
    let decode = |png: &[u8]| {
        let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(png)).unwrap();
        let info = skia_safe::ImageInfo::new(
            (image.width(), image.height()),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Unpremul,
            None,
        );
        let row = usize::try_from(image.width()).unwrap() * 4;
        let mut px = vec![0u8; row * usize::try_from(image.height()).unwrap()];
        assert!(image.read_pixels(
            &info,
            &mut px,
            row,
            (0, 0),
            skia_safe::image::CachingHint::Allow
        ));
        (row, px)
    };
    let (row, card_px) = decode(&alone);
    let (board_row, board_px) = decode(&engine.board_png(&two, 2.0).unwrap());
    // The right card starts one card and the 16 px gap, at scale 2, along.
    let shift = row + 16 * 2 * 4;
    // Anti-aliasing further right may shift a corner pixel's coverage by a
    // few levels, as where a small corner's shadow meets its border; a card
    // off by a fraction of a pixel moves an edge pixel by a hundred levels
    // or more. The channels compare premultiplied, as they show: a pixel of
    // faint shadow a few levels apart there can be thirty apart
    // unpremultiplied.
    let shown = |px: &[u8]| {
        let a = u16::from(px[3]);
        [px[0], px[1], px[2]].map(|c| (u16::from(c) * a + 127) / 255)
    };
    let near = |a: &[u8], b: &[u8]| {
        a.chunks(4).zip(b.chunks(4)).all(|(p, q)| {
            p[3].abs_diff(q[3]) <= 8
                && shown(p)
                    .iter()
                    .zip(shown(q))
                    .all(|(x, y)| x.abs_diff(y) <= 8)
        })
    };
    for (y, line) in card_px.chunks(row).enumerate() {
        let at = y * board_row;
        assert_eq!(&board_px[at..at + row], line, "left card, row {y}");
        assert!(
            near(&board_px[at + shift..at + shift + row], line),
            "{theme:?}: right card, row {y}"
        );
    }

    // The entrance of the row: the cards one after another, left to right,
    // each frame the board's size, from nothing to almost settled; the
    // settled picture is not among them.
    let frames = engine.board_entrance(&two, 2.0, Entrance::Full).unwrap();
    // 300 ms and one 50 ms stagger, 50 ms apart: 7 frames and the settled
    // picture.
    assert_eq!(engine.board_frame_count(&two, Entrance::Full), 8);
    assert_eq!(frames.len(), 7);
    let (_, first) = decode(&frames[0]);
    assert_eq!(first.len(), board_px.len());
    assert!(first.chunks(4).all(|p| p[3] == 0), "frame 0 is transparent");
    let (_, late) = decode(&frames[6]);
    assert_eq!(late.len(), board_px.len());
    assert_ne!(late, board_px, "the last entrance frame is not yet settled");
    let ink = |px: &[u8]| px.chunks(4).filter(|p| p[3] > 0).count();
    assert!(ink(&late) > ink(&board_px) * 9 / 10, "and is nearly there");
    // The right card starts 50 ms, one frame, after the left: on the second
    // frame the left card shows and the right has not begun.
    assert!((engine.board_entrance_ms(&two, Entrance::Full) - 350.0).abs() < 0.01);
    let alpha = |px: &[u8], left: bool| {
        px.chunks(board_row)
            .map(|line| {
                let half = if left {
                    &line[..row]
                } else {
                    &line[shift..shift + row]
                };
                half.chunks(4).map(|p| u64::from(p[3])).sum::<u64>()
            })
            .sum::<u64>()
    };
    let (_, early) = decode(&frames[1]);
    assert!(
        alpha(&early, true) > alpha(&early, false) * 3 / 2,
        "{} {}",
        alpha(&early, true),
        alpha(&early, false)
    );
}

/// A dashboard's heading stands in a bar of the cards' own surface, with
/// the cards' edges, at a whole number of cells (ADR-086).
#[test]
fn a_heading_stands_on_the_cards_surface() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        for cell in [15.0, 16.0, 17.0, 19.0, 21.0] {
            let opts = Options {
                width: 600.0,
                theme,
                cell_height: Some(cell),
            };
            let heading = engine.heading("Business, last 12 months", Some("Example data"), &opts);
            let card = scene(&engine, "column", theme).card;
            assert!(heading.boxed);
            assert_eq!(heading.height % cell, 0.0, "whole cells");
            assert_eq!((heading.card.left, heading.card.top), (card.left, card.top));
            assert_eq!(heading.card.right, 600.0 - card.left);
            let frame = engine.frame_at(&heading, 2.0, Moment::FINAL).unwrap();
            let surface = engine.tokens().palette(theme).card;
            // Between the title and the note, inside the border.
            let i = usize::try_from(frame.width * 40 + 600).unwrap() * 4;
            assert_eq!(
                frame.rgba[i..i + 4],
                [surface.r, surface.g, surface.b, 255],
                "{theme:?} at {cell}"
            );
        }
    }
}

/// A heading reads on every terminal background: its letters stand at least
/// 4.5:1 against what is behind them, light theme on a dark terminal and dark
/// theme on a light one included.
#[test]
fn a_heading_reads_on_any_terminal_background() {
    let engine = Engine::new().unwrap();
    let mut failures = Vec::new();
    for &theme in Theme::all() {
        for hex in ["#000000", "#1e1e2e", "#282c34", "#fdf6e3", "#ffffff"] {
            let behind = Rgba::parse(hex).unwrap();
            // Whole, and with all its bar can give back (ADR-138).
            for give in [0.0, f32::MAX] {
                for (part, ratio) in heading_contrast(&engine, theme, behind, give) {
                    if ratio < 4.5 {
                        failures.push(format!(
                            "{theme:?} on {hex}: {part:?} at {ratio:.1}:1, {give} px given back"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// The least heading a dashboard keeps (ADR-138) draws its title and its
/// note at no less than three fifths of the whole heading's size, as
/// measured in its pixels: each one's ink as wide and as tall, within the
/// one device pixel an antialiased edge can add or take on either side.
#[test]
fn a_least_headings_text_is_drawn_at_three_fifths_its_size_at_least() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        let opts = Options {
            width: 1000.0,
            theme,
            cell_height: Some(16.0),
        };
        let ink = |give| {
            let scene = engine.short_heading(
                "Business, last 12 months",
                Some("Example data"),
                give,
                &opts,
            );
            heading_ink(&engine, &scene, 4.0)
        };
        let (whole, least) = (ink(0.0), ink(f32::MAX));
        for (part, (w, h), (lw, lh)) in
            [("title", whole[0], least[0]), ("note", whole[1], least[1])]
        {
            for (what, full, kept) in [("wide", w, lw), ("tall", h, lh)] {
                assert!(
                    kept + 2.0 >= full * 0.6,
                    "{theme:?}: the least {part} is {kept} px {what}, the whole one {full}"
                );
                assert!(
                    kept < full * 0.95,
                    "{theme:?}: the {part} was not drawn smaller"
                );
            }
        }
    }
}

/// The width and height in device pixels of the ink of a heading's title
/// and of its note beside it, drawn at `scale`: what differs from the bar's
/// surface inside its border, split at the widest run of columns with none.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Pixel coordinates on a small picture.
fn heading_ink(engine: &Engine, scene: &Scene, scale: f32) -> [(f32, f32); 2] {
    let frame = engine.frame_at(scene, scale, Moment::FINAL).unwrap();
    let surface = engine.tokens().palette(scene.theme).card;
    let inset = engine.tokens().card.border + 1.0;
    let px = |v: f32| (v * scale) as usize;
    let (left, right) = (px(scene.card.left + inset), px(scene.card.right - inset));
    let (top, bottom) = (px(scene.card.top + inset), px(scene.card.bottom - inset));
    let width = frame.width as usize;
    let inked = |x: usize, y: usize| {
        let p = &frame.rgba[(y * width + x) * 4..][..4];
        let off = |c: u8, s: u8| i32::from(c.abs_diff(s));
        off(p[0], surface.r) + off(p[1], surface.g) + off(p[2], surface.b) > 48
    };
    let columns: Vec<usize> = (left..right)
        .filter(|x| (top..bottom).any(|y| inked(*x, y)))
        .collect();
    let split = columns
        .windows(2)
        .max_by_key(|w| w[1] - w[0])
        .map(|w| w[1])
        .unwrap();
    let extent = |xs: &[usize]| {
        let rows: Vec<usize> = (top..bottom)
            .filter(|y| xs.iter().any(|x| inked(*x, *y)))
            .collect();
        (
            (xs[xs.len() - 1] - xs[0] + 1) as f32,
            (rows[rows.len() - 1] - rows[0] + 1) as f32,
        )
    };
    let at = columns.iter().position(|x| *x == split).unwrap();
    [extent(&columns[..at]), extent(&columns[at..])]
}

/// The contrast of a heading's title and of its note, drawn over a terminal
/// background of `behind`: the pixel that stands out most in each line
/// against the line's commonest pixel, which is what the letters sit on.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)] // Pixel coordinates and channel counts on a small picture.
fn heading_contrast(engine: &Engine, theme: Theme, behind: Rgba, give: f32) -> Vec<(Part, f32)> {
    let opts = Options {
        width: 600.0,
        theme,
        cell_height: Some(16.0),
    };
    let heading = engine.short_heading(
        "Business, last 12 months",
        Some("Example data"),
        give,
        &opts,
    );
    let scale = 2.0;
    let frame = engine.frame_at(&heading, scale, Moment::FINAL).unwrap();
    let over = |p: &[u8]| {
        let a = f32::from(p[3]) / 255.0;
        let on = |c: u8, b: u8| (f32::from(c) * a + f32::from(b) * (1.0 - a)).round() as u8;
        Rgba {
            r: on(p[0], behind.r),
            g: on(p[1], behind.g),
            b: on(p[2], behind.b),
            a: 255,
        }
    };
    [Part::Title, Part::Subtitle]
        .into_iter()
        .map(|part| {
            let Shape::Text { y, style, .. } = &heading.part(part).next().unwrap().shape else {
                panic!("a heading's {part:?} is text");
            };
            let rows = ((y - style.size * 0.7) * scale) as usize..(y * scale) as usize;
            let width = frame.width as usize;
            let line: Vec<Rgba> = rows
                .flat_map(|r| frame.rgba[r * width * 4..(r + 1) * width * 4].chunks(4))
                .map(over)
                .collect();
            let mut counts = std::collections::HashMap::new();
            for p in &line {
                *counts.entry((p.r, p.g, p.b)).or_insert(0) += 1;
            }
            let (&(r, g, b), _) = counts.iter().max_by_key(|(_, n)| **n).unwrap();
            let under = Rgba { r, g, b, a: 255 };
            (
                part,
                line.iter().map(|p| p.contrast(under)).fold(0.0, f32::max),
            )
        })
        .collect()
}

/// The reduced entrance (playbook N2): every card of a board fades in at
/// once over 150 ms, already settled in its place.
#[test]
fn reduce_motion_fades_a_board_in_place() {
    let engine = Engine::new().unwrap();
    for &theme in Theme::all() {
        reduced_board_fades_in_place(&engine, theme);
    }
}

fn reduced_board_fades_in_place(engine: &Engine, theme: Theme) {
    let card = scene(engine, "column", theme);
    let two = tiles_engine::Board {
        tiles: vec![
            tiles_engine::Placed {
                scene: card.clone(),
                x: 0.0,
                y: 0.0,
            },
            tiles_engine::Placed {
                scene: card.clone(),
                x: card.width + 16.0,
                y: 0.0,
            },
        ],
        width: card.width * 2.0 + 16.0,
        height: card.height,
    };
    assert_eq!(engine.board_frame_count(&two, Entrance::Reduced), 4);
    let frames = engine.board_entrance(&two, 1.0, Entrance::Reduced).unwrap();
    assert_eq!(frames.len(), 3);

    // The invisible screen's: one entrance for the whole row, no stagger.
    {
        assert_eq!(engine.board_frame_count(&two, Entrance::Whole), 7);
        let frames = engine.board_entrance(&two, 1.0, Entrance::Whole).unwrap();
        assert_eq!(frames.len(), 6);
        // Both cards show as much as each other from the first frame shown.
        let image = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&frames[1])).unwrap();
        let (w, h) = (image.width(), image.height());
        let info = skia_safe::ImageInfo::new(
            (w, h),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Unpremul,
            None,
        );
        let row = usize::try_from(w).unwrap() * 4;
        let mut px = vec![0u8; row * usize::try_from(h).unwrap()];
        assert!(image.read_pixels(
            &info,
            &mut px,
            row,
            (0, 0),
            skia_safe::image::CachingHint::Allow
        ));
        let half = |left: bool| {
            px.chunks(row)
                .map(|line| {
                    let (a, b) = line.split_at(row / 8 * 4);
                    let side = if left { a } else { b };
                    side.chunks(4).map(|p| u64::from(p[3])).sum::<u64>()
                })
                .sum::<u64>()
        };
        let (left, right) = (half(true), half(false));
        assert!(
            left.abs_diff(right) * 20 < left.max(right),
            "{left} {right}"
        );
    }
}

/// Dashboard starts fall on whole 50 ms frames, 50 ms apart and at most
/// 100 ms after the first, so each one shows on a wrapper tick and a board
/// of any size has entered within 400 ms.
#[test]
fn board_starts_are_whole_ticks_within_100_ms() {
    let engine = Engine::new().unwrap();
    assert_eq!(engine.start_ms(0, 1), 0.0);
    let two: Vec<f32> = (0..2).map(|k| engine.start_ms(k, 2)).collect();
    assert_eq!(two, [0.0, 50.0]);
    let three: Vec<f32> = (0..3).map(|k| engine.start_ms(k, 3)).collect();
    assert_eq!(three, [0.0, 50.0, 100.0]);
    let five: Vec<f32> = (0..5).map(|k| engine.start_ms(k, 5)).collect();
    assert_eq!(five, [0.0, 0.0, 50.0, 50.0, 100.0]);
    let nine: Vec<f32> = (0..9).map(|k| engine.start_ms(k, 9)).collect();
    assert_eq!(nine, [0.0, 0.0, 0.0, 0.0, 50.0, 50.0, 50.0, 50.0, 100.0]);
    let card = scene(&engine, "column", Theme::default());
    let board = |n: usize| tiles_engine::Board {
        tiles: (0..n)
            .map(|k| tiles_engine::Placed {
                scene: card.clone(),
                #[allow(clippy::cast_precision_loss)] // A card index.
                x: 700.0 * k as f32,
                y: 0.0,
            })
            .collect(),
        width: 700.0 * 9.0,
        height: 400.0,
    };
    for (n, ms) in [(1, 300.0), (2, 350.0), (3, 400.0), (9, 400.0)] {
        assert!(
            (engine.board_entrance_ms(&board(n), Entrance::Full) - ms).abs() < 0.01,
            "{n} cards"
        );
    }
}

/// At 60 fps (ADR-104) a board's entrance is drawn three frames to each of
/// main's 50 ms, over main's time: every third frame is main's own, byte for
/// byte, so the terminal can be sent main's first and play them alone.
#[test]
fn an_entrance_at_60_fps_holds_mains_frames_byte_for_byte() {
    let engine = Engine::new().unwrap();
    let card = scene(&engine, "column", Theme::default());
    let two = tiles_engine::Board {
        tiles: vec![
            tiles_engine::Placed {
                scene: card.clone(),
                x: 0.0,
                y: 0.0,
            },
            tiles_engine::Placed {
                scene: card.clone(),
                x: card.width + 16.0,
                y: 0.0,
            },
        ],
        width: card.width * 2.0 + 16.0,
        height: card.height,
    };
    for entrance in [Entrance::Full, Entrance::Reduced] {
        let main = engine.board_entrance(&two, 1.0, entrance).unwrap();
        let count = engine.board_frame_count(&two, entrance);
        assert_eq!(main.len(), count - 1);
        assert_eq!(
            engine.board_frame_count_paced(&two, entrance, 3),
            (count - 1) * 3 + 1,
            "{entrance:?}: three to each of main's frames"
        );
        let fine = engine.board_entrance_paced(&two, 1.0, entrance, 3).unwrap();
        assert_eq!(fine.len(), (count - 1) * 3, "{entrance:?}");
        for (k, frame) in main.iter().enumerate() {
            assert!(fine[k * 3] == *frame, "{entrance:?}: main's frame {k}");
        }
        assert!(fine[1] != fine[0] && fine[1] != fine[3], "{entrance:?}");
        let one = engine.board_entrance_paced(&two, 1.0, entrance, 1).unwrap();
        assert!(one == main, "{entrance:?}: split 1 is main's");
    }
}
