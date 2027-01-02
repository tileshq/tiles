//! A card that leaves room at its title's right (`Align::title_room`), for the
//! Copy and Download pill over a card in the chat (ADR-247): every line of
//! the title ends that far short of the card's right edge, and a card asked
//! for no room draws as it always has.

use tiles_engine::scene::{Anchor, Part, Shape};
use tiles_engine::{Align, Engine, Options, Scene};
use tiles_intent::Intent;

/// A column card titled `title`.
fn titled(title: &str) -> Intent {
    tiles_intent::parse(&format!(
        r#"{{
  "v": 1, "form": "column", "title": {},
  "fields": {{ "x": "week", "y": "signups" }},
  "data": {{ "rows": [ {{ "week": "W1", "signups": 412 }}, {{ "week": "W2", "signups": 405 }},
    {{ "week": "W3", "signups": 298 }}, {{ "week": "W4", "signups": 431 }} ] }}
}}"#,
        serde_json::to_string(title).unwrap()
    ))
    .unwrap()
}

/// The title's lines: how many, and the right end of the longest, in CSS
/// pixels from the tile's left.
fn title(engine: &Engine, scene: &Scene) -> (usize, f32) {
    let mut lines = 0;
    let mut right = f32::MIN;
    for item in scene.part(Part::Title) {
        if let Shape::Text {
            text,
            x,
            style,
            anchor,
            ..
        } = &item.shape
        {
            let w = engine.text_width(text, *style);
            let end = match anchor {
                Anchor::Start => x + w,
                Anchor::Middle => x + w / 2.0,
                Anchor::End => *x,
            };
            lines += 1;
            right = right.max(end);
        }
    }
    (lines, right)
}

#[test]
fn a_title_leaves_the_room_asked_at_its_right_and_draws_as_before_with_none() {
    let engine = Engine::new().unwrap();
    let words = [
        "Signups", "dipped", "in", "the", "third", "week", "after", "the", "pricing", "page",
        "changed", "its", "layout", "and", "copy", "for", "every", "plan", "on", "offer",
    ];
    let room = Align {
        title_room: 64.0,
        ..Align::default()
    };
    let mut reached = false;
    for width in [420.0_f32, 640.0, 900.0] {
        let opts = Options {
            width,
            ..Options::default()
        };
        // The longest title that still takes one line with no room asked.
        let mut one_line = None;
        for n in 1..=words.len() {
            let intent = titled(&words[..n].join(" "));
            let plain = engine
                .scene_aligned(&intent, &opts, Align::default())
                .unwrap();
            if title(&engine, &plain).0 == 1 {
                one_line = Some(intent);
            } else {
                break;
            }
        }
        let intent = one_line.expect("a short title takes one line");
        let plain = engine
            .scene_aligned(&intent, &opts, Align::default())
            .unwrap();
        let (_, plain_right) = title(&engine, &plain);
        let roomy = engine.scene_aligned(&intent, &opts, room).unwrap();
        let (lines, right) = title(&engine, &roomy);
        assert!(
            right <= roomy.card.right() - 64.0 + 0.5,
            "{width}: the title ends at {right}, the card at {}",
            roomy.card.right()
        );
        // The title ran into the room with none asked, so the room moved it.
        if plain_right > plain.card.right() - 64.0 {
            reached = true;
            assert!(lines >= 2, "{width}: wrapped");
        }
        // Only the title moves: the tile keeps its width.
        assert!((plain.width - roomy.width).abs() < f32::EPSILON);
        // No room asked draws as before.
        let none = Align {
            title_room: 0.0,
            ..Align::default()
        };
        assert_eq!(engine.scene_aligned(&intent, &opts, none).unwrap(), plain);
    }
    assert!(reached, "some title ran into the room with none asked");
}
