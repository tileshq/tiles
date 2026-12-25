//! The interactive pane's grid on a whole dashboard (ADR-204): the demo's
//! seven cards laid out as the pane lays them out, as columns at a range of
//! widths and as a picture at the width of half a window.
//!
//! The picture is compared with `tests/golden-plain/` in a build from
//! source, which seals the plain theme (ADR-037); `TILES_BLESS=1` rewrites
//! it, for an intended visual change only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::time::Instant;

use skia_safe::{
    AlphaType, Color, ColorType, Data, EncodedImageFormat, Image, ImageInfo, surfaces,
};
use tiles_mcp::card::{Call, EnginePainter, Laid, Look, Query};

/// Largest per-channel difference allowed between machines (ADR-006).
const CHANNEL_TOLERANCE: u8 = 1;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/pane")
        .join(name);
    std::fs::read_to_string(path).expect("the fixture should be readable")
}

/// The demo's seven cards laid out for a pane `cols` columns wide.
fn lay(painter: &EnginePainter, cols: u16) -> (Laid, Look) {
    let (laid, look) = lay_fixture(painter, "seven-cards.json", cols);
    (laid.expect("the fixture should lay out"), look)
}

/// A fixture laid out for a pane `cols` columns wide, on cells of 8 by 16
/// CSS pixels drawn one device pixel each, or why it was refused.
fn lay_fixture(painter: &EnginePainter, name: &str, cols: u16) -> (Result<Laid, String>, Look) {
    let refuse = |_: Query<'_>, _: Instant| -> Result<_, String> {
        Err("the fixture holds its rows".into())
    };
    let call = Call::read(&fixture(name), painter, &refuse).expect("the fixture should read");
    let look = Look {
        theme: tiles_engine::Theme::default(),
        term_cols: cols,
        cell_px: (8.0, 16.0),
        scale: 1.0,
        ..Look::default()
    };
    let laid = call
        .lay_out_pane(&call.intents, painter, &look)
        .map(|(laid, _)| laid)
        .map_err(|e| format!("{e:?}"));
    (laid, look)
}

/// A card on the page: its form, its first column and its columns.
type Card = (String, u16, u16);

/// Each line of the page as its cards.
fn lines(laid: &Laid) -> Vec<Vec<Card>> {
    let mut out: Vec<Vec<Card>> = Vec::new();
    let mut row = None;
    for c in &laid.cards {
        let card = (c.scene.form.clone(), c.at.0, c.cells.0);
        match out.last_mut() {
            Some(line) if row == Some(c.at.1) => line.push(card),
            _ => out.push(vec![card]),
        }
        row = Some(c.at.1);
    }
    out
}

fn card(form: &str, at: u16, cols: u16) -> Card {
    (form.to_string(), at, cols)
}

#[test]
fn half_a_window_keeps_the_two_charts_side_by_side() {
    let painter = EnginePainter::new().unwrap();
    // The split the dashboard was first shown in: 83 columns.
    let (laid, _) = lay(&painter, 83);
    assert_eq!(
        lines(&laid),
        [
            vec![card("heading", 2, 79)],
            vec![card("big-number", 2, 39), card("big-number", 42, 39)],
            vec![card("big-number", 2, 79)],
            vec![card("line", 2, 79)],
            vec![card("bar", 2, 39), card("line", 42, 39)],
            vec![card("table", 2, 79)],
        ]
    );
    // The narrowest pane that keeps them so, and one column under it.
    let (laid, _) = lay(&painter, 75);
    assert_eq!(lines(&laid)[4], [card("bar", 2, 35), card("line", 38, 35)]);
    let (laid, _) = lay(&painter, 74);
    assert!(
        lines(&laid).iter().all(|l| l.len() == 1),
        "at 74 columns every card has its line: {:?}",
        lines(&laid)
    );
}

#[test]
fn every_line_spans_the_pane_and_shares_its_edges_at_every_width() {
    let painter = EnginePainter::new().unwrap();
    for cols in 39..=240 {
        let (laid, _) = lay(&painter, cols);
        let room = cols - 4;
        let page = lines(&laid);
        for line in &page {
            let first = line.first().unwrap();
            let last = line.last().unwrap();
            assert_eq!(first.1, 2, "{cols}: {line:?} begins off the margin");
            assert_eq!(last.1 + last.2, 2 + room, "{cols}: {line:?} ends short");
            for pair in line.windows(2) {
                assert_eq!(
                    pair[0].1 + pair[0].2 + 1,
                    pair[1].1,
                    "{cols}: {line:?} is not one column apart"
                );
            }
            for c in line {
                assert!(c.2 >= 35, "{cols}: {c:?} is under 35 columns");
            }
        }
        // Lines of as many cards share every edge; a line of two shares
        // its middle with the others of two.
        for a in &page {
            for b in &page {
                if a.len() == b.len() {
                    let edges = |l: &Vec<Card>| -> Vec<(u16, u16)> {
                        l.iter().map(|c| (c.1, c.2)).collect()
                    };
                    assert_eq!(edges(a), edges(b), "{cols}: lines of {} differ", a.len());
                }
            }
        }
    }
}

#[test]
fn a_table_beside_a_chart_is_drawn_at_every_width() {
    // Oracle: a dashboard the pane drew before the 35-column floor is still
    // drawn with it. A table whose columns do not fit side by side is
    // refused (ADR-168), so the floor that lets a chart drop labels would
    // turn this table of five columns away in a pane of 75 to 78 columns.
    // Under 44 columns the pane is too narrow for the table on a line of
    // its own, with the floor or without it.
    let painter = EnginePainter::new().unwrap();
    for cols in 48..=240 {
        let (laid, _) = lay_fixture(&painter, "chart-beside-table.json", cols);
        let laid = laid.unwrap_or_else(|e| panic!("refused at {cols} columns: {e}"));
        let page = lines(&laid);
        let table = page
            .iter()
            .flatten()
            .find(|c| c.0 == "table")
            .expect("the page should hold its table");
        // The table form's own narrowest, or the whole of a narrower pane.
        assert!(
            table.2 >= 56.min(cols - 4),
            "{cols}: the table is {} columns wide",
            table.2
        );
    }
    // In half a window the chart and the table each take a line; with room
    // for the table's narrowest beside a chart's they share one.
    let at = |cols: u16| {
        let (laid, _) = lay_fixture(&painter, "chart-beside-table.json", cols);
        lines(&laid.unwrap())
    };
    assert_eq!(
        at(83)[2..],
        [vec![card("donut", 2, 79)], vec![card("table", 2, 79)]]
    );
    assert_eq!(
        at(95)[2..],
        [vec![card("donut", 2, 91)], vec![card("table", 2, 91)]]
    );
    assert_eq!(at(96)[2].len(), 2, "{:?}", at(96));
}

#[test]
fn a_wide_pane_keeps_the_asked_rows_on_shared_tracks() {
    let painter = EnginePainter::new().unwrap();
    let (laid, _) = lay(&painter, 164);
    assert_eq!(
        lines(&laid),
        [
            vec![card("heading", 2, 160)],
            vec![
                card("big-number", 2, 53),
                card("big-number", 56, 52),
                card("big-number", 109, 53)
            ],
            vec![card("line", 2, 160)],
            vec![card("bar", 2, 80), card("line", 83, 79)],
            vec![card("table", 2, 160)],
        ]
    );
}

fn info(width: i32, height: i32) -> ImageInfo {
    ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    )
}

/// A PNG's size and its pixels as RGBA.
fn decode(png: &[u8]) -> ((i32, i32), Vec<u8>) {
    let image = Image::from_encoded(Data::new_copy(png)).expect("a PNG");
    let (width, height) = (image.width(), image.height());
    let row_bytes = usize::try_from(width).unwrap() * 4;
    let mut rgba = vec![0; row_bytes * usize::try_from(height).unwrap()];
    assert!(
        image.read_pixels(
            &info(width, height),
            &mut rgba,
            row_bytes,
            (0, 0),
            skia_safe::image::CachingHint::Disallow,
        ),
        "skia should read the decoded pixels"
    );
    ((width, height), rgba)
}

/// A picture of cards over the theme's page colour, as the pane shows
/// them: the pane fills its window with that colour under its cards.
fn on_the_page(png: &[u8], page: tiles_engine::color::Rgba) -> Vec<u8> {
    let image = Image::from_encoded(Data::new_copy(png)).expect("a PNG");
    let mut surface = surfaces::raster_n32_premul((image.width(), image.height()))
        .expect("skia should make the page");
    let canvas = surface.canvas();
    canvas.clear(Color::from_rgb(page.r, page.g, page.b));
    canvas.draw_image(&image, (0, 0), None);
    surface
        .image_snapshot()
        .encode(None, EncodedImageFormat::PNG, None)
        .expect("skia should encode the page")
        .as_bytes()
        .to_vec()
}

/// The whole page at 83 columns as one picture: the heading with its row of
/// air and its note under the title, two scorecards and the third, the
/// trend, the bar chart beside the line, and the table.
#[test]
fn the_page_at_83_columns_matches_its_baseline() {
    if tiles_engine::SEAL_SOURCE != "assets" {
        // A build with a design pack draws another look.
        return;
    }
    let painter = EnginePainter::new().unwrap();
    let (laid, look) = lay(&painter, 83);
    let tiles: Vec<tiles_engine::Placed> = laid
        .cards
        .into_iter()
        .map(|c| tiles_engine::Placed {
            scene: c.scene,
            x: c.x,
            y: c.y,
        })
        .collect();
    let board = tiles_engine::Board {
        width: look.width_css(83),
        height: tiles
            .iter()
            .map(|t| t.y + t.scene.height)
            .fold(0.0, f32::max),
        tiles,
    };
    let cards = painter
        .engine()
        .board_png(&board, 1.0)
        .expect("the page should draw");
    let page = painter.engine().tokens().palette(look.theme).page();
    let actual = on_the_page(&cards, page);
    let baseline = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden-plain/pane-seven-cards-83.png");
    if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(baseline.parent().unwrap()).unwrap();
        std::fs::write(&baseline, &actual).expect("the baseline should be writable");
        return;
    }
    let expected = std::fs::read(&baseline)
        .unwrap_or_else(|e| panic!("no baseline at {}: {e}", baseline.display()));
    let (want, got) = (decode(&expected), decode(&actual));
    let worst = if want.0 == got.0 {
        want.1
            .iter()
            .zip(&got.1)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap_or(0)
    } else {
        u8::MAX
    };
    if worst > CHANNEL_TOLERANCE {
        let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("golden-diff");
        std::fs::create_dir_all(&out).unwrap();
        let at = out.join("pane-seven-cards-83.actual.png");
        std::fs::write(&at, &actual).unwrap();
        panic!(
            "the page differs from its baseline: {:?} px against {:?}, worst channel {worst}; the picture drawn is at {}",
            got.0,
            want.0,
            at.display()
        );
    }
}
