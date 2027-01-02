//! The pane's own surface (ADR-117, ADR-204): a card on the pane's page
//! stands on one grid, with a thin margin, a fixed padding, a radius of its
//! own, no shadow on a dark theme and only the smallest on a light one, a
//! firmer edge on a light page, and a title one weight under the page's
//! heading. The same card in a chat keeps the tokens' own measures.
//!
//! The rules are checked on tokens made like a house design's (a wide
//! margin, a round corner, two shadows and semibold titles), so they hold
//! whatever the build's own tokens are, and on the build's own tokens.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// The measures are whole CSS pixels, so they are compared exactly.
#![allow(clippy::float_cmp_const)]

use std::path::PathBuf;

use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};
use tiles_engine::color::Rgba;
use tiles_engine::pane::Wait;
use tiles_engine::scene::{Part, Shape};
use tiles_engine::text::Style;
use tiles_engine::tokens::{PAGE_DARK, PAGE_LIGHT};
use tiles_engine::{Align, Engine, Options, Scene, Theme};

/// CSS pixels a pane card keeps between its box and its tile's sides.
const SIDE: f32 = 2.0;
/// CSS pixels a pane card keeps above and below its box: twelve between
/// two cards one above the other.
const TOP: f32 = 4.0;
const BOTTOM: f32 = 8.0;
/// CSS pixels between a pane card's border and its text.
const PADDING: f32 = 12.0;
/// A pane card's corner radius in CSS pixels.
const RADIUS: f32 = 10.0;
/// How many house-like engines the tests have made, so each has its own folder.
static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn light() -> Theme {
    Theme::from_name("light").expect("the build carries a light theme")
}

fn dark() -> Theme {
    Theme::from_name("dark").expect("the build carries a dark theme")
}

/// The plain tokens made like a house design's: a chat card's wide margins
/// and padding, a round corner, two shadows in every theme and semibold
/// titles at 17/22 tracked a hair tight.
fn house_like() -> Engine {
    let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/plain");
    let mut tokens: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(assets.join("tokens.json")).unwrap())
            .unwrap();
    tokens["card"] = serde_json::json!({
        "radius": 14, "padding": 18, "border": 1,
        "margin_x": 10, "margin_top": 6, "margin_bottom": 14
    });
    tokens["type"]["title_size"] = 17.into();
    tokens["type"]["title_line"] = 22.into();
    tokens["type"]["title_weight"] = 600.into();
    tokens["type"]["title_tracking_em"] = serde_json::json!(-0.005);
    for theme in tokens["themes"]["list"].as_array_mut().unwrap() {
        let light = theme["name"] == "light";
        let (big, small) = if light { (0.1, 0.08) } else { (0.55, 0.35) };
        theme["shadows"] = serde_json::json!([
            { "dy": 6, "blur": 14, "alpha": big },
            { "dy": 1, "blur": 2, "alpha": small }
        ]);
    }
    // Tests run on threads of one process: each engine gets its own folder.
    let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("tiles-pane-surface-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tokens.json"), tokens.to_string()).unwrap();
    let e = Engine::with_assets(Some(&dir)).expect("the made-up tokens should load");
    let _ = std::fs::remove_dir_all(&dir);
    e
}

/// The engines the rules are checked on: the house-like one and the
/// build's own.
fn engines() -> Vec<(&'static str, Engine)> {
    vec![
        ("house-like", house_like()),
        (
            "own",
            Engine::new().expect("the embedded assets should load"),
        ),
    ]
}

fn intent(form: &str) -> tiles_intent::Intent {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/intents")
        .join(format!("{form}.json"));
    tiles_intent::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// A card as the pane lays out one of several.
fn on_pane() -> Align {
    Align {
        pane: true,
        among: true,
        ..Align::default()
    }
}

/// The same card as a chat lays out one of several.
fn in_chat() -> Align {
    Align {
        among: true,
        ..Align::default()
    }
}

fn opts(theme: Theme) -> Options {
    Options {
        width: 420.0,
        theme,
        cell_height: None,
    }
}

/// The text items of `part` with their styles and left edges.
fn texts(scene: &Scene, part: Part) -> Vec<(String, Style, f32)> {
    scene
        .part(part)
        .filter_map(|i| match &i.shape {
            Shape::Text { text, style, x, .. } => Some((text.clone(), *style, *x)),
            _ => None,
        })
        .collect()
}

/// A PNG's size and its pixels as unpremultiplied RGBA.
fn decode(png: &[u8]) -> (usize, Vec<u8>) {
    let image = Image::from_encoded(Data::new_copy(png)).expect("a PNG");
    let (width, height) = (image.width(), image.height());
    let row_bytes = usize::try_from(width).unwrap() * 4;
    let mut rgba = vec![0; row_bytes * usize::try_from(height).unwrap()];
    let info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    );
    assert!(image.read_pixels(
        &info,
        &mut rgba,
        row_bytes,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    ));
    (usize::try_from(width).unwrap(), rgba)
}

/// The pixel at CSS pixel (`x`, `y`) of a picture drawn at scale 1.
fn pixel((width, rgba): &(usize, Vec<u8>), x: f32, y: f32) -> [u8; 4] {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Pixels in the picture.
    let (x, y) = (x as usize, y as usize);
    let at = (y * width + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

// ADR-204: a card on the pane's page keeps 2 px at its sides, 4 above and 8
// below, so two cards side by side stand 2 + 8 + 2 = 12 px apart on cells
// 8 px wide, two one above the other 8 + 4 = 12 px apart, and the outer
// edge is two columns and 2 px in; its text stands 12 px in from its
// border. A chat card keeps the tokens' margins and padding.
#[test]
fn a_pane_card_stands_on_the_panes_grid() {
    for (name, e) in engines() {
        let t = e.tokens().card.clone();
        for theme in [dark(), light()] {
            for form in ["bar", "line", "big-number", "table"] {
                let intent = intent(form);
                let pane = e.scene_aligned(&intent, &opts(theme), on_pane()).unwrap();
                let card = pane.card;
                assert_eq!(card.left, SIDE, "{name} {form}");
                assert_eq!(pane.width - card.right, SIDE, "{name} {form}");
                assert_eq!(card.top, TOP, "{name} {form}");
                assert_eq!(pane.height - card.bottom, BOTTOM, "{name} {form}");
                let titles = texts(&pane, Part::Title);
                assert!(!titles.is_empty(), "{name} {form}");
                for (text, _, x) in &titles {
                    assert_eq!(*x, SIDE + t.border + PADDING, "{name} {form}: {text}");
                }
                let chat = e.scene_aligned(&intent, &opts(theme), in_chat()).unwrap();
                assert_eq!(chat.card.left, t.margin_x, "{name} {form}");
                assert_eq!(chat.card.top, t.margin_top, "{name} {form}");
                for (text, _, x) in texts(&chat, Part::Title) {
                    assert_eq!(
                        x,
                        t.margin_x + t.border + t.padding,
                        "{name} {form}: {text}"
                    );
                }
            }
        }
    }
}

// ADR-117: a pane card's title is 15 px at weight 500,
// tracked -0.01 em, under the page's heading at 18 px and weight 600. A
// chat card's title keeps the tokens' weight and tracking: it is that
// card's headline.
#[test]
fn a_pane_card_title_stands_under_the_heading() {
    for (name, e) in engines() {
        let text = e.tokens().text.clone();
        for form in ["bar", "line", "big-number"] {
            let intent = intent(form);
            let pane = e.scene_aligned(&intent, &opts(dark()), on_pane()).unwrap();
            for (t, style, _) in texts(&pane, Part::Title) {
                assert_eq!(style.size, 15.0, "{name} {form}: {t}");
                assert_eq!(style.weight, 500, "{name} {form}: {t}");
                assert!(
                    (style.tracking_em + 0.01).abs() < 1e-6,
                    "{name} {form}: {t}"
                );
            }
            let chat = e.scene_aligned(&intent, &opts(dark()), in_chat()).unwrap();
            for (t, style, _) in texts(&chat, Part::Title) {
                assert_eq!(style.size, text.title_size, "{name} {form}: {t}");
                assert_eq!(style.weight, text.title_weight, "{name} {form}: {t}");
                assert!(
                    (style.tracking_em - text.title_tracking_em).abs() < 1e-6,
                    "{name} {form}: {t}"
                );
            }
        }
    }
}

// ADR-117: a pane card's title is 15 px on a 19 px line whatever size and
// line the tokens give it, here 17/22, so a title that wraps steps down 19
// px a line; the same card in a chat keeps the tokens' 17/22.
#[test]
fn a_pane_card_title_keeps_its_size_whatever_the_tokens() {
    let e = house_like();
    let text = e.tokens().text.clone();
    assert_eq!((text.title_size, text.title_line), (17.0, 22.0));
    let narrow = Options {
        width: 280.0,
        ..opts(dark())
    };
    let baselines = |scene: &Scene| -> Vec<(f32, f32)> {
        scene
            .part(Part::Title)
            .filter_map(|i| match &i.shape {
                Shape::Text { style, y, .. } => Some((style.size, *y)),
                _ => None,
            })
            .collect()
    };
    let intent = intent("bar");
    for (align, size, line) in [(on_pane(), 15.0, 19.0), (in_chat(), 17.0, 22.0)] {
        let scene = e.scene_aligned(&intent, &narrow, align).unwrap();
        let titles = baselines(&scene);
        assert!(titles.len() > 1, "the title wraps: {titles:?}");
        for (s, _) in &titles {
            assert_eq!(*s, size, "{titles:?}");
        }
        for pair in titles.windows(2) {
            assert!(
                (pair[1].1 - pair[0].1 - line).abs() < 1e-3,
                "{line} px a line: {titles:?}"
            );
        }
    }
}

// ADR-117: the pane's heading is 18/24 at weight 600,
// tracked -0.015 em, its left edge on the cards' outer edge; its note is
// 12/16 at weight 400. The title kept at the top of a scrolled page is in
// the same type. A chat dashboard's heading keeps its own.
#[test]
fn the_pane_heading_leads_its_cards() {
    const LONG: &str = "Revenue grew in every region this quarter, led by the Nordics and Iberia";
    for (name, e) in engines() {
        let narrow = Options {
            width: 260.0,
            theme: dark(),
            cell_height: Some(17.0),
        };
        let heading = e.pane_heading(LONG, Some("Acme Cloud · Q4 2026"), None, &narrow);
        let titles = texts(&heading, Part::Title);
        assert!(
            titles.len() >= 2,
            "{name}: the long title wraps: {titles:?}"
        );
        for (t, style, x) in &titles {
            assert_eq!(style.size, 18.0, "{name}: {t}");
            assert_eq!(style.weight, 600, "{name}: {t}");
            assert!((style.tracking_em + 0.015).abs() < 1e-6, "{name}: {t}");
            assert_eq!(*x, SIDE, "{name}: {t}");
        }
        let baselines: Vec<f32> = heading
            .part(Part::Title)
            .filter_map(|i| match &i.shape {
                Shape::Text { y, .. } => Some(*y),
                _ => None,
            })
            .collect();
        assert_eq!(
            baselines[1] - baselines[0],
            24.0,
            "{name}: the heading's line"
        );
        let notes = texts(&heading, Part::Subtitle);
        assert!(!notes.is_empty(), "{name}");
        for (t, style, x) in &notes {
            assert_eq!(style.size, 12.0, "{name}: {t}");
            assert_eq!(style.weight, 400, "{name}: {t}");
            assert_eq!(*x, SIDE, "{name}: {t}");
        }
        let kept = e.pane_title(LONG, &narrow);
        for (t, style, x) in texts(&kept, Part::Title) {
            assert_eq!((style.size, style.weight), (18.0, 600), "{name}: {t}");
            assert_eq!(x, SIDE, "{name}: {t}");
        }
        // A chat dashboard's heading is not the pane's.
        let chat = e.heading("Orders this year", Some("Acme"), &opts(dark()));
        for (t, style, _) in texts(&chat, Part::Title) {
            assert_eq!((style.size, style.weight), (16.0, 500), "{name}: {t}");
        }
    }
}

// ADR-204: on a dark theme a pane card casts no shadow, and on a light one
// only a small one, 1 px down with a 2 px blur at 8%; its corner is 10 px round; a light theme's edge is
// the line moved 5% towards the ink, firmer against the page, and a dark
// theme's is the line. A chat card keeps every shadow and the line.
#[test]
fn a_pane_card_draws_the_panes_frame() {
    for (name, e) in engines() {
        for theme in [dark(), light()] {
            let pal = e.tokens().palette(theme).clone();
            let intent = intent("bar");
            let scene = e.scene_aligned(&intent, &opts(theme), on_pane()).unwrap();
            let png = decode(&e.png(&scene, 1.0).unwrap());
            let card = scene.card;
            let (mid_x, mid_y) = (card.center_x(), card.center_y());
            let edge = if theme.is_light() {
                pal.line.mix(pal.ink, 0.05)
            } else {
                pal.line
            };
            let [r, g, b, a] = pixel(&png, card.left, mid_y);
            assert_eq!(
                (r, g, b, a),
                (edge.r, edge.g, edge.b, 255),
                "{name} {}: the edge",
                theme.name()
            );
            // Under the card: nothing on dark; on light the small shadow
            // right under it and nothing of the long one further down.
            let near = pixel(&png, mid_x, card.bottom + 1.0)[3];
            let far = pixel(&png, mid_x, card.bottom + 6.0)[3];
            assert_eq!(far, 0, "{name} {}: no long shadow", theme.name());
            if theme.is_light() {
                assert!(near > 0, "{name} light: the small shadow");
            } else {
                assert_eq!(near, 0, "{name} dark: no shadow");
                // Beside the card's corner, where a 14 px round shows the
                // page and an 8 px one the edge.
                let out = pixel(&png, card.left + 2.0, card.top + 2.0)[3];
                let inside = pixel(&png, card.left + 3.0, card.top + 3.0)[3];
                assert!(
                    out < 64 && inside > 192,
                    "{name}: radius {RADIUS}: {out} {inside}"
                );
            }
            // The chat card keeps its theme's shadows and the line.
            let chat = e.scene_aligned(&intent, &opts(theme), in_chat()).unwrap();
            let png = decode(&e.png(&chat, 1.0).unwrap());
            let [r, g, b, _] = pixel(&png, chat.card.left, chat.card.center_y());
            assert_eq!(
                (r, g, b),
                (pal.line.r, pal.line.g, pal.line.b),
                "{name} {}: the chat card's edge",
                theme.name()
            );
        }
    }
}

// ADR-204: on cells 16 px tall the heading is as tall at the widths of 83
// and 108 columns, where a focused value's chip stands under the title, as
// at 124, where it stands beside it, so the cards start the same distance
// under it at every width. With a value focused the chip under the title
// clears the title's descenders (Inter's descender is under a quarter of
// an em), replaces the note, and ends inside the heading, above the cards.
#[test]
fn the_heading_keeps_no_row_for_a_chip_under_its_title() {
    let e = Engine::new().expect("the embedded assets should load");
    let (title, note) = ("Subscription health", Some("Acme Cloud · Q4 2026"));
    let chip = tiles_engine::pane::Chip {
        column: "plan",
        value: "Enterprise",
    };
    let at = |width: f32| Options {
        width,
        theme: dark(),
        cell_height: Some(16.0),
    };
    let mut heights = Vec::new();
    for (width, under) in [(632.0, true), (832.0, true), (960.0, false)] {
        let plain = e.pane_heading(title, note, None, &at(width));
        let focused = e.pane_heading(title, note, Some(chip), &at(width));
        assert_eq!(
            focused.height, plain.height,
            "{width}: a focus moves nothing"
        );
        heights.push((width, plain.height));
        let chip_box = focused
            .items
            .iter()
            .filter(|i| !plain.items.contains(i) && i.text().is_none())
            .map(tiles_engine::scene::Item::bounds)
            .reduce(|a, b| {
                skia_safe::Rect::from_ltrb(
                    a.left.min(b.left),
                    a.top.min(b.top),
                    a.right.max(b.right),
                    a.bottom.max(b.bottom),
                )
            })
            .expect("the chip is drawn");
        let title_foot = focused
            .part(Part::Title)
            .filter_map(|i| match &i.shape {
                Shape::Text { y, style, .. } => Some(y + 0.25 * style.size),
                _ => None,
            })
            .fold(0.0, f32::max);
        assert!(
            chip_box.bottom <= focused.height,
            "{width}: the chip {chip_box:?} reaches under the heading, {}",
            focused.height
        );
        if under {
            assert!(
                chip_box.top >= title_foot,
                "{width}: the chip {chip_box:?} meets the title, whose ink ends at {title_foot}"
            );
            assert_eq!(focused.part(Part::Subtitle).count(), 0, "{width}");
        } else {
            assert!(
                chip_box.top < title_foot,
                "{width}: the chip is beside the title"
            );
        }
    }
    for (_, h) in &heights {
        assert_eq!(
            *h, heights[2].1,
            "the cards stand as far under the heading at every width: {heights:?}"
        );
    }
}

// ADR-220 with ADR-204: a waiting card on the pane stands in the pane's
// frame and grid, says what it waits for in 12/16 muted, and a card left
// without rows says in words alone what could not be read in the ink at
// weight 500 and why under it in the muted ink, both from the card's text
// edge, with no dot or other mark.
#[test]
fn a_waiting_card_says_in_plain_words() {
    for (name, e) in engines() {
        let pal = e.tokens().palette(dark()).clone();
        let wait = e.pane_waiting(
            "Signups by week",
            Wait::Loading("Reading rows from signups.json…"),
            0.0,
            &opts(dark()),
        );
        assert_eq!(wait.card.left, SIDE, "{name}");
        for (t, style, _) in texts(&wait, Part::Subtitle) {
            assert_eq!((style.size, style.weight), (12.0, 400), "{name}: {t}");
        }
        assert!(
            wait.part(Part::Subtitle).all(|i| i.color == pal.muted),
            "{name}"
        );
        let failed = e.pane_waiting(
            "Signups by week",
            Wait::Failed {
                what: "Could not read signups.json",
                why: "The card names a column “week”; the file has “n” and “wk”.",
            },
            0.0,
            &opts(dark()),
        );
        let edge = SIDE + e.tokens().card.border + PADDING;
        let said: Vec<(String, u16, Rgba)> = failed
            .items
            .iter()
            .filter(|i| i.part != Part::Title)
            .map(|i| match &i.shape {
                Shape::Text { text, style, x, .. } => {
                    assert_eq!(*x, edge, "{name}: {text}");
                    assert_eq!(style.size, 12.0, "{name}: {text}");
                    (text.clone(), style.weight, i.color)
                }
                other => panic!("{name}: a failed card draws words alone, not {other:?}"),
            })
            .collect();
        let what = said
            .iter()
            .find(|(t, _, _)| t.contains("Could not read"))
            .unwrap_or_else(|| panic!("{name}: {said:?}"));
        assert_eq!((what.1, what.2), (500, pal.ink), "{name}");
        let why = said
            .iter()
            .find(|(t, _, _)| t.contains("week"))
            .unwrap_or_else(|| panic!("{name}: {said:?}"));
        assert_eq!((why.1, why.2), (400, pal.muted), "{name}");
        assert!(
            !failed.items.iter().any(|i| i.color == pal.bad),
            "{name}: a failed card draws nothing in the bad colour"
        );
    }
}

// ADR-204: the page behind the pane's cards is named in every theme: the
// theme's own `page` where its tokens give one, else the card moved
// [`PAGE_DARK`] of the way to black on a dark theme and [`PAGE_LIGHT`] on
// a light one, a third and a twentieth, so a design pack that names none
// draws the page it always has.
#[test]
fn the_page_is_named_in_every_theme() {
    assert!((PAGE_DARK - 1.0 / 3.0).abs() < 1e-6);
    assert!((PAGE_LIGHT - 0.05).abs() < 1e-6);
    for (name, e) in engines() {
        let tokens: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/plain/tokens.json"),
            )
            .unwrap(),
        )
        .unwrap();
        for &theme in Theme::all() {
            let pal = e.tokens().palette(theme);
            let own = pal.page;
            let derived = pal.card.mix(
                Rgba::black(1.0),
                if pal.card.is_light() {
                    PAGE_LIGHT
                } else {
                    PAGE_DARK
                },
            );
            assert_eq!(
                pal.page(),
                own.unwrap_or(derived),
                "{name} {}",
                theme.name()
            );
            let mut bare = pal.clone();
            bare.page = None;
            assert_eq!(bare.page(), derived, "{name} {}", theme.name());
        }
        // The plain themes name their page in their tokens.
        for theme in tokens["themes"]["list"].as_array().unwrap() {
            assert!(theme["page"].is_string(), "{name}: {}", theme["name"]);
        }
    }
}
