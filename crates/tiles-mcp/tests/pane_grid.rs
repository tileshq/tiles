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
    lay_in(painter, name, cols, None)
}

/// [`lay_fixture`] for a pane with `view` rows for its page.
fn lay_in(
    painter: &EnginePainter,
    name: &str,
    cols: u16,
    view: Option<u16>,
) -> (Result<Laid, String>, Look) {
    lay_json(painter, &fixture(name), cols, view)
}

/// The demo's seven cards with a fourth scorecard in their first row.
fn four_scorecards() -> String {
    let mut call: serde_json::Value = serde_json::from_str(&fixture("seven-cards.json")).unwrap();
    let fourth = serde_json::json!({
        "v": 1,
        "form": "big-number",
        "title": "Net revenue retention reached 108%",
        "claim": {"kind": "trend", "tone": "good"},
        "fields": {"x": "month", "y": "nrr"},
        "unit": "percent",
        "data": {"rows": [
            {"month": "Sep", "nrr": 103}, {"month": "Oct", "nrr": 105},
            {"month": "Nov", "nrr": 106}, {"month": "Dec", "nrr": 108}
        ]}
    });
    call["row"].as_array_mut().unwrap().push(fourth);
    call.to_string()
}

/// [`lay_in`] for a call's own text.
fn lay_json(
    painter: &EnginePainter,
    json: &str,
    cols: u16,
    view: Option<u16>,
) -> (Result<Laid, String>, Look) {
    lay_on(painter, json, cols, view, (8.0, 16.0, 1.0))
}

/// [`lay_json`] on cells of `px.0` by `px.1` device pixels, `px.2` of them
/// to a CSS pixel.
fn lay_on(
    painter: &EnginePainter,
    json: &str,
    cols: u16,
    view: Option<u16>,
    px: (f32, f32, f32),
) -> (Result<Laid, String>, Look) {
    let refuse = |_: Query<'_>, _: Instant| -> Result<_, String> {
        Err("the fixture holds its rows".into())
    };
    let call = Call::read(json, painter, &refuse).expect("the fixture should read");
    let look = Look {
        theme: tiles_engine::Theme::default(),
        term_cols: cols,
        cell_px: (px.0, px.1),
        scale: px.2,
        ..Look::default()
    };
    let laid = call
        .lay_out_pane(&call.intents, painter, &look, view)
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
fn half_a_window_sets_three_scorecards_in_a_line() {
    let painter = EnginePainter::new().unwrap();
    // The split the dashboard was first shown in: 83 columns. As cards the
    // three scorecards needed 107 columns and stood two and one.
    let (laid, _) = lay(&painter, 83);
    assert_eq!(
        lines(&laid),
        [
            vec![card("heading", 2, 79)],
            vec![
                card("big-number", 2, 26),
                card("big-number", 29, 25),
                card("big-number", 55, 26)
            ],
            vec![card("line", 2, 79)],
            vec![card("bar", 2, 39), card("line", 42, 39)],
            vec![card("table", 2, 79)],
        ]
    );
    // Every tile writes its number, its change and what it is against
    // inside its own width.
    for c in laid.cards.iter().filter(|c| c.scene.form == "big-number") {
        let right = c.scene.width;
        for item in &c.scene.items {
            if let tiles_engine::scene::Shape::Text { text, x, style, .. } = &item.shape {
                let end = x + painter.engine().text_width(text, *style);
                assert!(end <= right, "{text:?} ends at {end} of {right}");
            }
        }
    }
    // The narrowest pane that keeps two charts side by side and three
    // scorecards on a line: 72 usable columns. One column under it the
    // pane is narrow: two scorecards to a line and each chart on its own.
    let (laid, _) = lay(&painter, 76);
    let page = lines(&laid);
    assert_eq!(page[1].len(), 3, "{page:?}");
    assert_eq!(page[3].len(), 2, "{page:?}");
    let (laid, _) = lay(&painter, 75);
    let page = lines(&laid);
    assert_eq!(page[1].len(), 2, "{page:?}");
    assert!(page[3..].iter().all(|l| l.len() == 1), "{page:?}");
}

// ADR-204: scorecards share their lines evenly, on the fewest lines that
// write every number in full, at most four to a line, and at most two in a
// pane under 76 columns. These three share a line from a pane of 76
// columns, so in half a window, and these four from
// 97, where a quarter of the line holds the widest tile's 23 columns; once
// a width holds them every wider one does.
#[test]
fn scorecards_share_a_line_from_the_width_that_writes_them_in_full() {
    let painter = EnginePainter::new().unwrap();
    // The scorecards on each line of the page, from the top.
    let tiles = |json: &str, cols: u16| -> Vec<usize> {
        let laid = lay_json(&painter, json, cols, None)
            .0
            .expect("the dashboard should lay out");
        for c in laid.cards.iter().filter(|c| c.scene.form == "big-number") {
            for item in &c.scene.items {
                if let tiles_engine::scene::Shape::Text { text, x, style, .. } = &item.shape {
                    let end = x + painter.engine().text_width(text, *style);
                    assert!(end <= c.scene.width, "{cols}: {text:?} ends at {end}");
                }
            }
        }
        lines(&laid)
            .iter()
            .filter(|l| l[0].0 == "big-number")
            .map(Vec::len)
            .collect()
    };
    // The first width from which `n` scorecards stand on one line at
    // every width up to 240 columns.
    let from = |json: &str, n: usize| -> u16 {
        let first = (39..=240)
            .find(|cols| tiles(json, *cols) == [n])
            .expect("a wide pane holds them on a line");
        for cols in first..=240 {
            assert_eq!(tiles(json, cols), [n], "{cols} columns");
        }
        first
    };
    let three = fixture("seven-cards.json");
    let four = four_scorecards();
    let (three_from, four_from) = (from(&three, 3), from(&four, 4));
    assert_eq!((three_from, four_from), (76, 97));
    // Under those widths the lines are as even as can be: two and one,
    // two and two, never three and one.
    assert_eq!(tiles(&three, three_from - 1), [2, 1]);
    assert_eq!(tiles(&four, four_from - 1), [2, 2]);
    assert_eq!(tiles(&four, 83), [2, 2]);
}

// ADR-204, ADR-221: a tile on a pane's page writes what its change is
// against beside the change where the two have the room on one line, and
// under it where they have not; every tile of its line does alike, each
// under the change where one tile has no room.
#[test]
fn a_line_of_scorecards_writes_what_each_change_is_against_alike() {
    let painter = EnginePainter::new().unwrap();
    // Each scorecard's width in columns, and the line saying what its
    // change is against with its baseline from the tile's top.
    let against = |json: &str, cols: u16| -> Vec<Vec<(u16, String, f32)>> {
        let laid = lay_json(&painter, json, cols, None)
            .0
            .expect("the dashboard should lay out");
        let mut out: Vec<Vec<(u16, String, f32)>> = Vec::new();
        let mut row = None;
        for c in laid.cards.iter().filter(|c| c.scene.form == "big-number") {
            let vs = c
                .scene
                .items
                .iter()
                .find_map(|i| match &i.shape {
                    tiles_engine::scene::Shape::Text { text, y, .. }
                        if text.trim_start().starts_with("vs ") =>
                    {
                        Some((c.cells.0, text.clone(), *y))
                    }
                    _ => None,
                })
                .expect("a scorecard of several months says what it is against");
            match out.last_mut() {
                Some(line) if row == Some(c.at.1) => line.push(vs),
                _ => out.push(vec![vs]),
            }
            row = Some(c.at.1);
        }
        out
    };
    // What is under the change begins with "vs"; what is beside it follows
    // a space.
    let under = |line: &[(u16, String, f32)]| line[0].1.starts_with("vs ");
    let (mut unders, mut besides) = (0, 0);
    for cols in 76..=124 {
        for json in [fixture("seven-cards.json"), four_scorecards()] {
            for line in against(&json, cols) {
                for t in &line {
                    assert!(
                        t.1.starts_with("vs ") == under(&line) && (t.2 - line[0].2).abs() < 0.01,
                        "{cols} columns: one way and on one line in every tile: {line:?}"
                    );
                }
                if under(&line) {
                    unders += 1;
                } else {
                    besides += 1;
                }
            }
        }
    }
    assert!(
        unders > 0 && besides > 0,
        "{unders} lines under and {besides} beside"
    );
    // The tiles of half a window have the room beside the change (ADR-221);
    // a fourth scorecard on the line leaves them none.
    let half = against(&fixture("seven-cards.json"), 83);
    assert_eq!(half[0].len(), 3, "{half:?}");
    assert!(!under(&half[0]), "{half:?}");
    let four = against(&four_scorecards(), 108);
    assert_eq!(four[0].len(), 4, "{four:?}");
    assert!(under(&four[0]), "{four:?}");
}

#[test]
fn every_line_spans_the_pane_on_the_grids_tracks_at_every_width() {
    let painter = EnginePainter::new().unwrap();
    for cols in 39..=240 {
        let (laid, _) = lay(&painter, cols);
        let room = cols - 4;
        // Where a track begins, in columns from the pane's left edge.
        let edges: Vec<u16> = (0..=tiles_mcp::grid::UNITS)
            .map(|j| match j {
                0 => 2,
                j => 2 + tiles_mcp::grid::cols(0, j, room) + 1,
            })
            .collect();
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
                // A scorecard is a tile from 20 columns; a chart among
                // others is never under 35.
                let floor = if c.0 == "big-number" { 20 } else { 35 };
                assert!(c.2 >= floor, "{cols}: {c:?} is under {floor} columns");
                assert!(
                    edges.contains(&c.1) && edges.contains(&(c.1 + c.2 + 1)),
                    "{cols}: {c:?} is off the tracks {edges:?}"
                );
            }
        }
        // By kind, whatever the width: the heading, the scorecards, the
        // widest trend, the other charts, the table.
        let kinds: Vec<&str> = page.iter().flatten().map(|c| c.0.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "heading",
                "big-number",
                "big-number",
                "big-number",
                "line",
                "bar",
                "line",
                "table"
            ],
            "at {cols}"
        );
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
    // In half a window the chart and the table each take a line.
    let at = |cols: u16| {
        let (laid, _) = lay_fixture(&painter, "chart-beside-table.json", cols);
        lines(&laid.unwrap())
    };
    assert_eq!(
        at(83)[2..],
        [vec![card("donut", 2, 79)], vec![card("table", 2, 79)]]
    );
    assert_eq!(
        at(109)[2..],
        [vec![card("donut", 2, 105)], vec![card("table", 2, 105)]]
    );
    // From 110 columns a third of the line holds a chart's 35 columns,
    // and the table takes the other two thirds.
    assert_eq!(
        at(110)[2..],
        [vec![card("donut", 2, 35), card("table", 38, 70)]]
    );
    assert_eq!(
        at(111)[2..],
        [vec![card("donut", 2, 35), card("table", 38, 71)]]
    );
}

#[test]
fn a_wide_pane_sets_the_trend_beside_a_chart() {
    let painter = EnginePainter::new().unwrap();
    let (laid, _) = lay(&painter, 124);
    assert_eq!(
        lines(&laid),
        [
            vec![card("heading", 2, 120)],
            vec![
                card("big-number", 2, 39),
                card("big-number", 42, 40),
                card("big-number", 83, 39)
            ],
            vec![card("line", 2, 80), card("bar", 83, 39)],
            vec![card("line", 2, 60), card("table", 63, 59)],
        ]
    );
    // Narrowed again to half a window, the same call is laid out as there:
    // the layout holds nothing from the width before.
    let (wide, _) = lay(&painter, 124);
    let (half, _) = lay(&painter, 83);
    let (again, _) = lay(&painter, 124);
    assert_eq!(lines(&wide), lines(&again));
    assert_eq!(lines(&half).len(), 5);
}

/// The sizes of a scene's texts, in hundredths of a CSS pixel.
// ADR-204: in a pane wide enough for a third of the line to keep each
// chart at its form's own narrowest width, three charts share a line, on
// the tracks the trend's line ends its two thirds on.
#[test]
fn a_very_wide_pane_sets_three_charts_to_a_line() {
    let painter = EnginePainter::new().unwrap();
    let (laid, _) = lay_fixture(&painter, "dashboard.json", 200);
    let page = lines(&laid.expect("the dashboard should lay out"));
    assert_eq!(page.len(), 4, "{page:?}");
    assert_eq!(page[1].len(), 3, "{page:?}");
    assert_eq!(page[2], [card("multi-line", 2, 130), card("bar", 133, 65)]);
    assert_eq!(
        page[3],
        [
            card("column", 2, 65),
            card("stacked-bar", 68, 64),
            card("lollipop", 133, 65)
        ]
    );
    // 124 columns hold two to a line: a third there is 39 columns, under
    // a bar chart's 44.
    let (laid, _) = lay_fixture(&painter, "dashboard.json", 124);
    let page = lines(&laid.expect("the dashboard should lay out"));
    assert!(page[3..].iter().all(|l| l.len() <= 2), "{page:?}");
}

fn text_sizes(scene: &tiles_engine::Scene) -> Vec<u32> {
    let mut sizes: Vec<u32> = scene
        .items
        .iter()
        .filter_map(|i| match &i.shape {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            tiles_engine::scene::Shape::Text { style, .. } => {
                Some((style.size * 100.0).round() as u32)
            }
            _ => None,
        })
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    sizes
}

// ADR-221: a page of several cards too tall for its pane's rows has its
// plots shortened until it fits, however far it is over: a row at a time
// off the tallest line, no plot under 4 rows and no text smaller. A page
// its plots cannot bring to fit is left whole.
#[test]
fn a_page_too_tall_for_its_pane_shortens_its_plots_until_it_fits() {
    let painter = EnginePainter::new().unwrap();
    let at = |view: Option<u16>| {
        lay_in(&painter, "seven-cards.json", 83, view)
            .0
            .expect("the fixture should lay out")
    };
    let whole = at(None);
    let rows = whole.cells.1;
    // With room for the whole page, or more, nothing is shortened.
    assert_eq!(at(Some(rows)), whole);
    assert_eq!(at(Some(rows + 9)), whole);
    let line_rows = |page: &Laid| -> Vec<u16> {
        let mut out: Vec<(u16, u16)> = Vec::new();
        for c in &page.cards {
            match out.last_mut() {
                Some((top, rows)) if *top == c.at.1 => *rows = (*rows).max(c.cells.1),
                _ => out.push((c.at.1, c.cells.1)),
            }
        }
        out.into_iter().map(|(_, r)| r).collect()
    };
    let mut gave = Vec::new();
    for short in 1..rows {
        let view = rows - short;
        let page = at(Some(view));
        if page == whole {
            continue;
        }
        gave.push(short);
        assert_eq!(
            page.cells.1, view,
            "{short} rows short: the page fits its rows"
        );
        let (mut shortened, mut kept) = (0, 0);
        for (a, b) in page.cards.iter().zip(&whole.cards) {
            assert_eq!(
                (&a.scene.form, a.at.0, a.cells.0),
                (&b.scene.form, b.at.0, b.cells.0),
                "{short} rows short: a card moved or changed its width"
            );
            assert_eq!(
                text_sizes(&a.scene),
                text_sizes(&b.scene),
                "{short}: text sizes"
            );
            if a.scene.plot.height() + 0.5 < b.scene.plot.height() {
                shortened += 1;
                assert!(
                    a.scene.plot.height() >= 4.0 * 16.0 - 0.5,
                    "{short} rows short: a {} plot is {} px",
                    a.scene.form,
                    a.scene.plot.height()
                );
                assert!(
                    ["line", "bar"].contains(&a.scene.form.as_str()),
                    "{short} rows short: a {} was shortened",
                    a.scene.form
                );
            } else {
                kept += 1;
            }
        }
        assert!(
            shortened > 0 && kept >= 5,
            "{short} rows short: {shortened} shortened"
        );
        // A row at a time off the tallest line: no line gave two rows
        // more than another that could give.
        let (now, was) = (line_rows(&page), line_rows(&whole));
        let given: Vec<u16> = was.iter().zip(&now).map(|(w, n)| w - n).collect();
        assert_eq!(
            given.iter().sum::<u16>(),
            short,
            "{short} rows short: {given:?}"
        );
        assert_eq!(given[0], 0, "the heading gives nothing");
    }
    // Every shortfall from one row up to the most the plots can give fits.
    let most = *gave.last().expect("some shortfall fits");
    assert_eq!(gave, (1..=most).collect::<Vec<_>>());
    assert!(
        most > rows / 4 && rows - most <= 44,
        "the plots give the page of {rows} rows {most}"
    );
}

// ADR-221: a card's foot stands on a whole pixel, so on cells that are not
// a whole number of CSS pixels tall (39 device pixels at two to one) a plot
// shorter by the rows its line is to lose can leave the line a row over.
// The line is then laid out again with its plots a row shorter, so every
// shortfall the plots can give still fits, no plot under 4 rows.
#[test]
fn a_line_left_a_row_over_is_laid_out_again_a_row_shorter() {
    let painter = EnginePainter::new().unwrap();
    let json = fixture("seven-cards.json");
    let cell = 39.0 / 2.0;
    let at = |view: Option<u16>| {
        lay_on(&painter, &json, 83, view, (18.0, 39.0, 2.0))
            .0
            .expect("the fixture should lay out")
    };
    let whole = at(None);
    let rows = whole.cells.1;
    let (mut gave, mut again) = (Vec::new(), Vec::new());
    for short in 1..rows {
        let view = rows - short;
        let page = at(Some(view));
        if page == whole {
            continue;
        }
        gave.push(short);
        assert_eq!(
            page.cells.1, view,
            "{short} rows short: the page fits its rows"
        );
        let mut longer = false;
        for (a, b) in page.cards.iter().zip(&whole.cards) {
            if a.scene.plot.height() + 0.5 < b.scene.plot.height() {
                assert!(
                    a.scene.plot.height() >= 4.0 * cell - 0.5,
                    "{short} rows short: a {} plot is {} px",
                    a.scene.form,
                    a.scene.plot.height()
                );
            }
            // A plot asked to be shorter by more than the rows its card
            // lost: its line was laid out a second time.
            let lost = f32::from(b.cells.1.saturating_sub(a.cells.1)) * cell;
            longer |= a.align.is_some_and(|align| align.shorter > lost + 0.5);
        }
        if longer {
            again.push(short);
        }
    }
    // Every shortfall from one row up to the most the plots can give fits.
    let most = *gave.last().expect("some shortfall fits");
    assert_eq!(gave, (1..=most).collect::<Vec<_>>());
    assert!(
        !again.is_empty(),
        "no line of this page lands a row over, so nothing here is laid out again"
    );
}

// ADR-221: a line laid out again has its plots a row shorter, and never
// under their fewest rows. The demo's page on cells of 19.5 CSS pixels (39
// device pixels at two to one), 14 rows short of its whole, is fitted with
// its plots at their shortest: the plain theme's plot of 220 px less 4 rows
// of 19.5, 142 px shorter. A line laid out again a row shorter there stops
// at that, where a whole row more would ask 156.
#[test]
fn a_line_laid_out_again_keeps_its_plots_fewest_rows() {
    let painter = EnginePainter::new().unwrap();
    let json = fixture("seven-cards.json");
    let cell = 39.0 / 2.0;
    let at = |view: Option<u16>| {
        lay_on(&painter, &json, 83, view, (18.0, 39.0, 2.0))
            .0
            .expect("the fixture should lay out")
    };
    let whole = at(None);
    let view = whole.cells.1 - 14;
    let page = at(Some(view));
    assert_eq!(page.cells.1, view, "the page fits its rows");
    let most = 220.0 - 4.0 * cell;
    let asked: Vec<f32> = page
        .cards
        .iter()
        .filter_map(|c| c.align.map(|a| a.shorter))
        .collect();
    assert!(
        asked.iter().any(|s| (s - most).abs() < 0.5),
        "no plot asked {most} px shorter: {asked:?}"
    );
    assert!(
        asked.iter().all(|s| *s <= most + 0.5),
        "a plot asked more than {most} px shorter: {asked:?}"
    );
    for c in &page.cards {
        let plot = c.scene.plot.height();
        assert!(
            c.align.is_none_or(|a| a.shorter < 0.5) || plot >= 4.0 * cell - 0.5,
            "a {} plot is {plot} px, under 4 rows of {cell}",
            c.scene.form
        );
    }
}

// ADR-221: a card that stands alone on its page keeps the single fit of
// ADR-204. The demo's bar chart alone is 12 rows on cells of 28.5 CSS
// pixels (57 device pixels at two to one); a row short of that, its plot
// shorter by the row leaves it a row over, so it is left whole and scrolls.
#[test]
fn a_card_alone_a_row_over_after_its_fit_is_left_whole() {
    let painter = EnginePainter::new().unwrap();
    let call: serde_json::Value = serde_json::from_str(&fixture("seven-cards.json")).unwrap();
    let bar = call["rows"][1][0].to_string();
    let at = |view: Option<u16>| {
        lay_on(&painter, &bar, 83, view, (18.0, 57.0, 2.0))
            .0
            .expect("the card should lay out")
    };
    let whole = at(None);
    assert_eq!(whole.cards[0].scene.form, "bar");
    assert_eq!(whole.cells.1, 12, "the bar chart alone");
    let page = at(Some(11));
    assert_eq!(page.cells.1, 12, "a row short, it stays 12 rows");
    assert_eq!(page, whole, "a row short, it is left whole");
}

// ADR-204: a card that stands alone on its page is on a card's own
// measures, and is fitted only where it is within a quarter of fitting,
// its plot never under 6 rows.
#[test]
fn a_card_alone_on_its_page_is_fitted_only_within_a_quarter() {
    let painter = EnginePainter::new().unwrap();
    let call: serde_json::Value = serde_json::from_str(&fixture("seven-cards.json")).unwrap();
    let alone = call["rows"][0][0].to_string();
    let at = |view: Option<u16>| {
        lay_json(&painter, &alone, 83, view)
            .0
            .expect("the card should lay out")
    };
    let whole = at(None);
    assert_eq!(whole.cards.len(), 1);
    let rows = whole.cells.1;
    let mut gave = Vec::new();
    for short in 1..rows {
        let view = rows - short;
        let page = at(Some(view));
        if page == whole {
            continue;
        }
        gave.push(short);
        assert!(
            short <= view / 4,
            "{short} rows short of {view} is over a quarter"
        );
        assert_eq!(page.cells.1, view, "{short} rows short");
        let plot = page.cards[0].scene.plot.height();
        assert!(plot >= 6.0 * 16.0 - 0.5, "{short} rows short: {plot} px");
        // Shortened only, as ADR-204 fits it: no height is asked of it.
        let card = &page.cards[0];
        assert!(
            card.align.is_some_and(|a| a.height.is_none()) && card.scene.fit.is_none(),
            "{short} rows short: asked {:?}, fit {:?}",
            card.align.map(|a| a.height),
            card.scene.fit
        );
    }
    let most = *gave.last().expect("some shortfall fits");
    assert_eq!(gave, (1..=most).collect::<Vec<_>>());
    // The same card on a page of several stands on closer measures.
    let among = lay_in(&painter, "seven-cards.json", 83, None).0.unwrap();
    let line = among.cards.iter().find(|c| c.scene.form == "line").unwrap();
    assert!(
        line.cells.1 < rows,
        "{} rows among others, {rows} alone",
        line.cells.1
    );
}

// The half-window split the dashboard is opened in: 83 columns by 45 rows,
// 44 of them for the page over the status line. The demo's seven cards and
// their heading are all on that first screen, on the cells of a display of
// two device pixels to one and of one to one, so nothing is left to scroll
// to.
#[test]
fn half_a_window_of_45_rows_opens_on_all_seven_cards() {
    let painter = EnginePainter::new().unwrap();
    let json = fixture("seven-cards.json");
    for cell in [(16.0, 32.0, 2.0), (8.0, 17.0, 1.0), (8.0, 16.0, 1.0)] {
        let (laid, _) = lay_on(&painter, &json, 83, Some(44), cell);
        let laid = laid.expect("the fixture should lay out");
        let kinds: Vec<&str> = laid.cards.iter().map(|c| c.scene.form.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "heading",
                "big-number",
                "big-number",
                "big-number",
                "line",
                "bar",
                "line",
                "table"
            ],
            "on cells of {cell:?}"
        );
        let foot = laid
            .cards
            .iter()
            .map(|c| c.at.1 + c.cells.1)
            .max()
            .unwrap_or(0);
        assert!(
            foot <= 44 && laid.cells.1 <= 44,
            "on cells of {cell:?} the page is {} rows, its last card ending on row {foot}, in a view of 44",
            laid.cells.1
        );
    }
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

/// The whole page as one picture at the widths of half a window, of the
/// first wide pane and of a wide one: the heading with its row of air and
/// its note under the title, the three scorecards in a line, the trend, the
/// other charts and the table. Then the first screen of half a window and
/// of a wide one, 45 rows with 44 for the page: every card on it, its
/// plots shortened to fit (ADR-221).
#[test]
fn the_page_matches_its_baselines_at_83_108_and_124_columns() {
    if tiles_engine::SEAL_SOURCE != "assets" {
        // A build with a design pack draws another look.
        return;
    }
    let painter = EnginePainter::new().unwrap();
    let mut differ = Vec::new();
    let pages = [
        (83u16, None, "83"),
        (108, None, "108"),
        (124, None, "124"),
        (83, Some(44), "83x45"),
        (124, Some(44), "124x45"),
    ];
    for (cols, view, size) in pages {
        let (laid, look) = lay_in(&painter, "seven-cards.json", cols, view);
        let laid = laid.expect("the fixture should lay out");
        assert!(
            view.is_none_or(|v| laid.cells.1 <= v),
            "{size}: {} rows",
            laid.cells.1
        );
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
            width: look.width_css(cols),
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
        let name = format!("pane-seven-cards-{size}");
        let baseline = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden-plain")
            .join(format!("{name}.png"));
        if std::env::var("TILES_BLESS").is_ok_and(|v| v == "1") {
            std::fs::create_dir_all(baseline.parent().unwrap()).unwrap();
            std::fs::write(&baseline, &actual).expect("the baseline should be writable");
            continue;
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
            let at = out.join(format!("{name}.actual.png"));
            std::fs::write(&at, &actual).unwrap();
            differ.push(format!(
                "{name}: {:?} px against {:?}, worst channel {worst}; drawn at {}",
                got.0,
                want.0,
                at.display()
            ));
        }
    }
    assert!(
        differ.is_empty(),
        "the page differs from its baseline: {differ:#?}"
    );
}
