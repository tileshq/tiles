//! A dashboard scrolled to its foot stays there through a zoom. The
//! terminal reports a new font size in two steps: the window's new rows
//! and columns first, which the pane lays out at the cell size it still
//! holds, and the new cell size once the terminal has answered.

use super::super::scroll::{self, Page};
use super::super::{App, Event, Key};
use super::{Screen, first_line, no_server, pane_fixture, with_app};

/// The furthest down the page stands in the pane as laid out.
fn most(app: &App<'_>) -> u16 {
    Page::most(scroll::page_rows(&app.slots), app.card_rows())
}

/// Whether the page is taller than the view and its last row is on the
/// view's last.
fn at_foot(app: &App<'_>) -> bool {
    let most = most(app);
    most > 0
        && app.page()
            == Page {
                offset: most,
                foot: true,
            }
}

// The new cell size alone, as a terminal that keeps its rows and columns
// through a zoom reports it, and as the second step of any other.
#[test]
fn a_new_cell_size_keeps_a_page_at_its_foot() {
    let tty = Screen::default();
    let tall = pane_fixture("tall-dashboard.json");
    with_app(&tall, (30, 160), &no_server(), &tty, |app| {
        first_line(app, &tty);
        app.handle(&[Event::Key(Key::End)]).unwrap();
        assert!(at_foot(app), "End: {:?} of {}", app.page(), most(app));
        for cell in [(14, 28), (12, 24), (16, 32)] {
            app.cell = cell;
            app.resize().unwrap();
            assert!(at_foot(app), "{cell:?}: {:?} of {}", app.page(), most(app));
        }
    });
}

// A zoom out gives the window more rows and columns. Laid out at the old
// cell size they may hold the whole page, which then stands at its top,
// until the new cell size makes it taller than the view again: it is at
// its foot then, as it was before the zoom, not at its top.
#[test]
fn a_zoom_out_that_shows_the_whole_page_for_a_moment_ends_at_its_foot() {
    let tty = Screen::default();
    let tall = pane_fixture("tall-dashboard.json");
    with_app(&tall, (30, 160), &no_server(), &tty, |app| {
        let (size, cell) = (app.size, app.cell);
        let mut shown_whole = Vec::new();
        for by in [2, 4] {
            app.size = size;
            app.cell = cell;
            app.resize().unwrap();
            app.handle(&[Event::Key(Key::End)]).unwrap();
            assert!(at_foot(app), "End: {:?} of {}", app.page(), most(app));
            // The window's new rows and columns, at the old cell size.
            app.size = (size.0 * by, size.1 * by);
            app.lay_out().unwrap();
            let whole = most(app) == 0;
            // The new cell size.
            app.cell = (cell.0 / by, cell.1 / by);
            app.lay_out().unwrap();
            if whole && most(app) > 0 {
                shown_whole.push(by);
                assert!(
                    at_foot(app),
                    "zoomed out {by} times: {:?} of {}",
                    app.page(),
                    most(app)
                );
            }
        }
        assert!(
            !shown_whole.is_empty(),
            "no zoom out showed the whole page for a moment"
        );
    });
}
