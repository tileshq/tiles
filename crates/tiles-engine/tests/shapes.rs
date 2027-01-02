//! The scene's filled path and dashed stroke (ADR-164): what they cover
//! once drawn, their boxes, and how they move.

use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo, Rect};
use tiles_engine::color::Rgba;
use tiles_engine::hit::hit_map;
use tiles_engine::scene::{Emphasis, Item, Part, PathOp, Shape};
use tiles_engine::{Engine, Scene, Theme};

const INK: Rgba = Rgba {
    r: 40,
    g: 90,
    b: 200,
    a: 255,
};

/// A bare 200 by 100 px scene with no card drawn, holding `items`.
fn scene(items: Vec<Item>) -> Scene {
    Scene {
        form: "shapes".into(),
        theme: Theme::default(),
        width: 200.0,
        height: 100.0,
        card: Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
        boxed: false,
        pane: false,
        plot: Rect::from_xywh(0.0, 0.0, 200.0, 100.0),
        y_axis: false,
        fit: None,
        items,
    }
}

fn mark(shape: Shape) -> Item {
    Item::new(Part::Mark, shape, Emphasis::Accent, INK)
}

/// The scene drawn at `scale`: width and unpremultiplied RGBA pixels.
fn pixels(scene: &Scene, scale: f32) -> (usize, Vec<u8>) {
    let png = Engine::new()
        .expect("the engine loads")
        .png(scene, scale)
        .expect("the scene draws");
    let image = Image::from_encoded(Data::new_copy(&png)).expect("a PNG");
    let (w, h) = (image.width(), image.height());
    let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let row = usize::try_from(w).expect("a width") * 4;
    let mut out = vec![0; row * usize::try_from(h).expect("a height")];
    assert!(image.read_pixels(
        &info,
        &mut out,
        row,
        (0, 0),
        skia_safe::image::CachingHint::Disallow,
    ));
    (usize::try_from(w).expect("a width"), out)
}

/// The alpha of the device pixel at CSS (`x`, `y`) on a scale 1 picture.
fn alpha(drawn: &(usize, Vec<u8>), x: usize, y: usize) -> u8 {
    drawn.1[(y * drawn.0 + x) * 4 + 3]
}

fn ring(cx: f32, cy: f32, outer: f32, inner: f32, start: f32, sweep: f32) -> Vec<PathOp> {
    vec![
        PathOp::Arc {
            cx,
            cy,
            r: outer,
            start,
            sweep,
        },
        PathOp::Arc {
            cx,
            cy,
            r: inner,
            start: start + sweep,
            sweep: -sweep,
        },
        PathOp::Close,
    ]
}

#[test]
fn a_path_fills_inside_its_outline_and_nothing_outside() {
    let triangle = vec![
        PathOp::Move(20.0, 80.0),
        PathOp::Line(100.0, 10.0),
        PathOp::Line(180.0, 80.0),
        PathOp::Close,
    ];
    let drawn = pixels(&scene(vec![mark(Shape::Path { ops: triangle })]), 1.0);
    assert_eq!(alpha(&drawn, 100, 60), 255, "inside the triangle");
    let px = &drawn.1[(60 * drawn.0 + 100) * 4..][..3];
    assert_eq!(px, [INK.r, INK.g, INK.b], "in the item's colour");
    for (x, y) in [(30, 20), (170, 20), (100, 90), (5, 50)] {
        assert_eq!(alpha(&drawn, x, y), 0, "outside the triangle at {x},{y}");
    }
}

#[test]
fn a_curved_ribbon_fills_between_its_edges() {
    // A flow's ribbon: a curve along the top, a straight drop, the same
    // curve back along the bottom 20 px lower.
    let ops = vec![
        PathOp::Move(10.0, 10.0),
        PathOp::Cubic((100.0, 10.0), (100.0, 70.0), (190.0, 70.0)),
        PathOp::Line(190.0, 90.0),
        PathOp::Cubic((100.0, 90.0), (100.0, 30.0), (10.0, 30.0)),
        PathOp::Close,
    ];
    let drawn = pixels(&scene(vec![mark(Shape::Path { ops })]), 1.0);
    assert_eq!(alpha(&drawn, 100, 50), 255, "the ribbon's middle");
    assert_eq!(alpha(&drawn, 15, 20), 255, "its left end");
    assert_eq!(alpha(&drawn, 185, 80), 255, "its right end");
    assert_eq!(alpha(&drawn, 100, 15), 0, "above it at the middle");
    assert_eq!(alpha(&drawn, 100, 85), 0, "below it at the middle");
}

#[test]
fn arcs_make_a_ring_with_its_hole_left_open() {
    let ops = ring(100.0, 50.0, 40.0, 25.0, 0.0, 360.0);
    let drawn = pixels(&scene(vec![mark(Shape::Path { ops })]), 1.0);
    assert_eq!(alpha(&drawn, 100, 50), 0, "the hole");
    for (x, y) in [(132, 50), (68, 50), (100, 18), (100, 82)] {
        assert_eq!(alpha(&drawn, x, y), 255, "the ring at {x},{y}");
    }
    assert_eq!(alpha(&drawn, 145, 50), 0, "outside the ring");
}

#[test]
fn a_part_of_a_ring_covers_only_its_turn() {
    // A quarter from the top, clockwise: the upper right.
    let ops = ring(100.0, 50.0, 40.0, 25.0, -90.0, 90.0);
    let drawn = pixels(&scene(vec![mark(Shape::Path { ops })]), 1.0);
    assert_eq!(alpha(&drawn, 123, 27), 255, "upper right");
    for (x, y) in [(77, 27), (77, 73), (123, 73)] {
        assert_eq!(alpha(&drawn, x, y), 0, "other quarter at {x},{y}");
    }
}

#[test]
fn a_paths_box_holds_its_arcs_and_curves() {
    let item = mark(Shape::Path {
        ops: ring(100.0, 50.0, 40.0, 25.0, 0.0, 360.0),
    });
    let b = item.bounds();
    let close = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(
        close(b.left, 60.0) && close(b.right, 140.0) && close(b.top, 10.0) && close(b.bottom, 90.0),
        "{b:?}"
    );
    let quarter = mark(Shape::Path {
        ops: ring(100.0, 50.0, 40.0, 25.0, -90.0, 90.0),
    });
    let b = quarter.bounds();
    assert!(
        close(b.left, 100.0)
            && close(b.right, 140.0)
            && close(b.top, 10.0)
            && close(b.bottom, 50.0),
        "{b:?}"
    );
}

#[test]
fn a_path_moves_with_its_item() {
    let mut item = mark(Shape::Path {
        ops: vec![
            PathOp::Move(0.0, 0.0),
            PathOp::Cubic((1.0, 2.0), (3.0, 4.0), (5.0, 6.0)),
            PathOp::Arc {
                cx: 10.0,
                cy: 10.0,
                r: 5.0,
                start: 0.0,
                sweep: 90.0,
            },
            PathOp::Close,
        ],
    });
    item.shift(10.0, 20.0);
    assert_eq!(
        item.shape,
        Shape::Path {
            ops: vec![
                PathOp::Move(10.0, 20.0),
                PathOp::Cubic((11.0, 22.0), (13.0, 24.0), (15.0, 26.0)),
                PathOp::Arc {
                    cx: 20.0,
                    cy: 30.0,
                    r: 5.0,
                    start: 0.0,
                    sweep: 90.0,
                },
                PathOp::Close,
            ],
        }
    );
}

/// The runs of drawn and undrawn pixels along row `y` from `x0` to `x1`.
fn runs(drawn: &(usize, Vec<u8>), y: usize, x0: usize, x1: usize) -> Vec<(bool, usize)> {
    let mut out: Vec<(bool, usize)> = Vec::new();
    for x in x0..x1 {
        let on = alpha(drawn, x, y) > 128;
        match out.last_mut() {
            Some((was, n)) if *was == on => *n += 1,
            _ => out.push((on, 1)),
        }
    }
    out
}

#[test]
fn a_dashed_stroke_alternates_dashes_and_gaps() {
    let rule = Shape::Dashed {
        points: vec![(20.0, 50.0), (180.0, 50.0)],
        width: 2.0,
        dash: 4.0,
        gap: 4.0,
    };
    let drawn = pixels(
        &scene(vec![Item::new(Part::Guide, rule, Emphasis::Muted, INK)]),
        1.0,
    );
    let row = runs(&drawn, 50, 20, 180);
    let dashes: Vec<usize> = row.iter().filter(|r| r.0).map(|r| r.1).collect();
    let gaps: Vec<usize> = row.iter().filter(|r| !r.0).map(|r| r.1).collect();
    assert_eq!(dashes.len(), 20, "160 px of 4 on, 4 off: {row:?}");
    assert!(dashes.iter().all(|n| *n == 4), "{row:?}");
    assert!(gaps.iter().all(|n| *n == 4), "{row:?}");
    assert!(row[0].0, "it starts with a dash: {row:?}");
    assert_eq!(alpha(&drawn, 100, 40), 0, "nothing beside the rule");
}

#[test]
fn a_dashed_stroke_lands_on_whole_pixels_at_any_scale() {
    // A level rule 1 px wide at a half pixel snaps to one full row at
    // scale 2, as a gridline does, rather than two faint ones.
    let rule = Shape::Dashed {
        points: vec![(20.0, 50.25), (180.0, 50.25)],
        width: 1.0,
        dash: 6.0,
        gap: 3.0,
    };
    let drawn = pixels(
        &scene(vec![Item::new(Part::Guide, rule, Emphasis::Muted, INK)]),
        2.0,
    );
    let full: Vec<usize> = (96..106)
        .filter(|y| drawn.1[(y * drawn.0 + 41) * 4 + 3] == 255)
        .collect();
    assert_eq!(full.len(), 2, "two device rows, fully drawn: {full:?}");
    let faint = (96..106).filter(|y| {
        let a = drawn.1[(y * drawn.0 + 41) * 4 + 3];
        a > 0 && a < 255
    });
    assert_eq!(faint.count(), 0, "no half-drawn row");
}

#[test]
fn a_dashed_upright_stroke_runs_down_the_card() {
    let rule = Shape::Dashed {
        points: vec![(100.0, 10.0), (100.0, 90.0)],
        width: 2.0,
        dash: 5.0,
        gap: 5.0,
    };
    let drawn = pixels(
        &scene(vec![Item::new(Part::Guide, rule, Emphasis::Muted, INK)]),
        1.0,
    );
    let column: Vec<bool> = (10..90).map(|y| alpha(&drawn, 100, y) > 128).collect();
    let on = column.iter().filter(|b| **b).count();
    assert_eq!(on, 40, "half of 80 px is dashes");
    assert!(column[..5].iter().all(|b| *b) && column[5..10].iter().all(|b| !*b));
}

#[test]
fn a_dashed_stroke_has_a_box_moves_and_takes_a_hover_target() {
    let mut item = Item::new(
        Part::Mark,
        Shape::Dashed {
            points: vec![(20.0, 50.0), (180.0, 50.0)],
            width: 2.0,
            dash: 4.0,
            gap: 4.0,
        },
        Emphasis::Accent,
        INK,
    )
    .datum(0, "target: 300 ms".into());
    item.shift(5.0, -10.0);
    assert_eq!(item.bounds(), Rect::from_ltrb(25.0, 40.0, 185.0, 40.0));
    let hits = hit_map(&scene(vec![item]), 1.0);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].contains(100, 40), "{:?}", hits[0]);
    assert_eq!(hits[0].tip, "target: 300 ms");
}

#[test]
fn a_dashed_stroke_with_no_dash_draws_nothing() {
    let rule = Shape::Dashed {
        points: vec![(20.0, 50.0), (180.0, 50.0)],
        width: 2.0,
        dash: 0.0,
        gap: 4.0,
    };
    let drawn = pixels(
        &scene(vec![Item::new(Part::Guide, rule, Emphasis::Muted, INK)]),
        1.0,
    );
    assert!(drawn.1.chunks(4).all(|p| p[3] == 0));
}
