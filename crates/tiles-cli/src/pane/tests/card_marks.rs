//! A card the pane opens from a file shows what the file names: the mark
//! its highlight names, that mark's value, and its note, as `tiles render`
//! draws them from the same file.

use tiles_engine::scene::Part;
use tiles_engine::{Options, RenderError, Scene};
use tiles_intent::Intent;

use super::super::App;
use super::{Screen, no_server, with_app};

/// The engine's fixture `name`.
fn fixture(name: &str) -> String {
    let path = format!(
        "{}/../tiles-engine/tests/intents/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(path).unwrap()
}

/// What a card shows of the values its call names.
#[derive(Debug, PartialEq, Eq)]
struct Marks {
    /// The hover text of each mark the highlight names.
    highlight: Vec<String>,
    /// Each value written beside its mark.
    values: Vec<String>,
    /// The note, where the card draws it.
    note: Option<String>,
}

/// What `scene` shows of them; `note` is the note its call sends.
fn marks(scene: &Scene, note: Option<&str>) -> Marks {
    let highlight = scene
        .items
        .iter()
        .filter(|i| i.part == Part::Mark && i.highlighted)
        .filter_map(|i| i.tip.clone())
        .collect();
    let mut values: Vec<String> = scene
        .part(Part::Value)
        .filter_map(|i| i.text().map(str::to_string))
        .collect();
    // A note's lines are set as values: the run of them that spells it.
    let note = note.and_then(|note| {
        let (from, to) = (0..values.len())
            .flat_map(|a| (a + 1..=values.len()).map(move |b| (a, b)))
            .find(|&(a, b)| values[a..b].join(" ") == note)?;
        values.drain(from..to);
        Some(note.to_string())
    });
    Marks {
        highlight,
        values,
        note,
    }
}

/// `intent` as the engine lays it out in the room the pane gave its first
/// card, a note that finds no room there left out as the pane leaves it
/// out.
fn rendered(app: &App<'_>, intent: &Intent) -> Scene {
    let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
    let opts = Options {
        width: slot.scene.width,
        theme: slot.scene.theme,
        cell_height: Some(app.look.cell_height_css()),
    };
    let align = slot.align.unwrap();
    match app.engine().scene_aligned(intent, &opts, align) {
        Err(RenderError::Intent(e)) if e.key == "note" => {
            let bare = Intent {
                note: None,
                ..intent.clone()
            };
            app.engine().scene_aligned(&bare, &opts, align).unwrap()
        }
        other => other.unwrap(),
    }
}

/// The pane's first card as it stands on screen.
fn shown<'a>(app: &'a App<'_>) -> &'a Scene {
    &app.slots
        .iter()
        .find(|s| s.intent == Some(0))
        .unwrap()
        .scene
}

/// Checks that the pane shows what `engine.scene` draws from the fixture
/// `name` of the mark its highlight names, at every window size the pane
/// draws the card at.
fn keeps_its_marks(name: &str) {
    let json = fixture(name);
    let intent = tiles_intent::parse(&json).unwrap();
    let note = intent.note.as_deref();
    with_app(&json, (42, 176), &no_server(), &Screen::default(), |app| {
        let mut drawn = 0;
        for rows in [12, 24, 42, 60] {
            for cols in 20..=200 {
                app.size = (rows, cols);
                app.lay_out().unwrap();
                if app.narrow.is_some() {
                    continue;
                }
                drawn += 1;
                let at = format!("{name} at {rows} rows, {cols} columns");
                let want = marks(&rendered(app, &intent), note);
                assert!(!want.highlight.is_empty(), "{at}");
                assert_eq!(marks(shown(app), note), want, "{at}");
            }
        }
        assert!(drawn > 400, "{name} was drawn at {drawn} sizes");
    });
}

// The gallery's twelve-month column card names November: its column takes
// the accent, its value is written above it and its note stands beside it.
// Its title spells the month out where its rows write `Nov`.
#[test]
fn a_column_card_keeps_its_highlight_its_value_and_its_note() {
    keeps_its_marks("gallery/column-highlight");
}

// The two area cards name June the same way, "June" over rows of `Jun`.
#[test]
fn an_area_card_keeps_the_month_its_title_spells_out() {
    keeps_its_marks("area");
    keeps_its_marks("area-labelled");
}
