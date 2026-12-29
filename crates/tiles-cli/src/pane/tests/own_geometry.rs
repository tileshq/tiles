//! The pane lays its cards out on its own geometry: its own columns and
//! cell, whatever look it started with, and, for a card laid out again
//! where it stands, the rows it gave that card.

use tiles_mcp::card::Tile;

use super::super::{App, Look, cell_rows};
use super::hidden_colours::{fixture, on_pane, show, unnamed};
use super::{Screen, no_server, seven_cards, with_app};

// A pane opened in a split of a `tiles run` session starts with the look
// that session's environment names: the session's columns and rows, its
// cell, its entrance frames and its name. The pane keeps the theme and
// the scale. Its cards are laid out on its own columns and cell, and the
// look it hands the painter with each card names no rows to fit a card
// to, no entrance and no session, none of which the pane has.
#[test]
fn a_pane_lays_its_cards_out_on_its_own_size_whatever_look_it_started_with() {
    let laid = |look: Look| {
        let tty = Screen::default();
        with_app(&seven_cards(), (45, 83), &no_server(), &tty, |app| {
            app.look = look;
            app.lay_out().unwrap();
            let cards: Vec<_> = app
                .slots
                .iter()
                .map(|s| (s.at, s.cells, s.scene.clone()))
                .collect();
            (cards, app.look)
        })
    };
    let own = Look::default();
    let sessions = Look {
        term_cols: 150,
        term_rows: Some(20),
        cell_px: (9.0, 18.0),
        frames: 10,
        session: Some(7),
        ..own
    };
    let (cards, look) = laid(own);
    // The pane of 83 columns, its cells 16 by 32 pixels.
    let pane = Look {
        term_cols: 83,
        cell_px: (16.0, 32.0),
        ..own
    };
    assert_eq!(look, pane);
    let (in_session, look) = laid(sessions);
    assert_eq!(look, pane, "started with a session's look");
    assert!(in_session == cards, "a session's look moved a card");
}

/// The small multiples fixture with three of its series and none named:
/// three panels, which stand two to a line in a pane of 64 columns, so
/// with one series hidden the two left need one line.
fn three_panels() -> String {
    let mut call = unnamed(fixture("small-multiples"));
    let rows = call["data"]["rows"].as_array_mut().unwrap();
    rows.retain(|r| r["segment"] != "Partner-sourced");
    call.to_string()
}

// A click on a card's legend lays the card out again where it stands, and
// the pane sends that picture over the old one and moves no other card.
// So the card covers the rows it had, though what it now shows needs
// fewer: a shorter picture would leave the old one's last rows on the
// screen.
#[test]
fn a_card_that_needs_fewer_rows_with_a_series_hidden_still_covers_its_rows() {
    on_pane(&three_panels(), (60, 64), |app| {
        let rows = |app: &App<'_>, height: f32| cell_rows(height, app.look.cell_height_css());
        let card = |app: &App<'_>| {
            let slot = app.slots.iter().find(|s| s.intent == Some(0)).unwrap();
            (slot.cells, slot.align.unwrap())
        };
        let (cells, align) = card(app);
        for name in ["SMB", "Mid-market", "Enterprise"] {
            let (scene, intent) = show(app, &[name], None).unwrap();
            // Laid out with no rows to cover, it is a line of panels
            // shorter.
            let tile = Tile {
                intent: &intent,
                cols: cells.0,
                key: "",
            };
            let alone = app.painter.lay_card(&tile, &app.look, align).unwrap();
            assert!(rows(app, alone.height) < cells.1, "without {name}");
            assert_eq!(rows(app, scene.height), cells.1, "without {name}");
            assert_eq!(card(app).0, cells, "without {name}");
            show(app, &[], None).unwrap();
        }
    });
}
