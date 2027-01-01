//! The pane's cards and what a click does to them (ADR-063, ADR-065,
//! ADR-070): which column a clicked mark selects, or the line it draws,
//! the value focused on every card that highlights by it, and which card,
//! mark and legend entry sit under a pixel.
//! Pure logic, no terminal.

use tiles_engine::hit::Hit;
use tiles_engine::pane::LegendHit;
use tiles_engine::{Form, Scene};
use tiles_intent::{Cell, Intent, Lead, Tone, Total};

/// The roles whose column a click selects by, in the order tried: a
/// series first, since a series is what other cards break down by, then
/// the category or time axis.
const SELECT_ROLES: [&str; 2] = ["series", "x"];

/// What a click selected: a column, the label the clicked row holds in
/// it, and the card clicked. A line a card sets over its columns is
/// selected as the column it draws, under that column's own name: the name
/// a highlight names the line by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// The card clicked, as its intent's index.
    pub card: usize,
    /// The column name.
    pub column: String,
    /// The label, or the column's name again for a line.
    pub value: String,
}

/// One card on the pane: its scene, its hover targets, and where it sits.
#[derive(Debug, Clone)]
pub struct Slot {
    /// The intent it draws, as an index into the call's intents; `None`
    /// for the dashboard's heading and the stress scene.
    pub intent: Option<usize>,
    /// How it lined up with its row, to lay it out again the same way.
    pub align: Option<tiles_engine::Align>,
    /// Its top-left cell: column, row.
    pub at: (u16, u16),
    /// Columns and rows it covers.
    pub cells: (u16, u16),
    /// The scene drawn.
    pub scene: Scene,
    /// Its hover targets, in device pixels from its top left.
    pub hits: Vec<Hit>,
    /// Its legend entries, in device pixels from its top left.
    pub legend: Vec<LegendHit>,
}

/// The column a click on `row` of `intent` selects by: the first of
/// [`SELECT_ROLES`] whose cell is text and whose column another card's
/// table also holds; else the first such text cell its form highlights
/// by, which highlights the card and filters nothing. `None` for a row
/// with no text cell in those roles, such as a scorecard's, and for a
/// table's total row ([`is_total`]).
#[must_use]
pub fn choose(
    intent: &Intent,
    row: usize,
    others: &[&Intent],
    card: usize,
    forms: &[Form],
) -> Option<Selection> {
    if is_total(intent, row, forms) {
        return None;
    }
    let cells = intent.table.rows.get(row)?;
    let mut first = None;
    for role in SELECT_ROLES {
        let Some(name) = intent.fields.get(role) else {
            continue;
        };
        let Some(c) = intent.table.index(name) else {
            continue;
        };
        let Some(Cell::Text(value)) = cells.get(c) else {
            continue;
        };
        let pick = Selection {
            card,
            column: name.clone(),
            value: value.clone(),
        };
        if others.iter().any(|o| o.table.index(name).is_some()) {
            return Some(pick);
        }
        if colours(intent, forms, c) {
            first.get_or_insert(pick);
        }
    }
    first
}

/// What the status line says of a click on a table's total row.
pub const TOTAL_ROW: &str = "the total row takes no highlight";

/// Whether `row` of `intent` is a table's total row (ADR-168): it adds up
/// the rows above it and names none of them, so the table refuses it as a
/// highlight and a click on it selects nothing. A waterfall's closing
/// total is a bar of its own, which a highlight may name.
#[must_use]
pub fn is_total(intent: &Intent, row: usize, forms: &[Form]) -> bool {
    let (Some(Total::Row(total)), Some(x)) = (&intent.total, intent.column("x")) else {
        return false;
    };
    let table = forms
        .iter()
        .find(|f| f.name == intent.form)
        .is_some_and(Form::is_table);
    table
        && intent
            .table
            .rows
            .get(row)
            .and_then(|cells| cells.get(x))
            .is_some_and(|cell| cell.label() == *total)
}

/// Whether the form of `intent`, found in `forms`, colours the values in
/// its column `column` when they are highlighted.
fn colours(intent: &Intent, forms: &[Form], column: usize) -> bool {
    forms
        .iter()
        .find(|f| f.name == intent.form)
        .is_some_and(|f| f.highlight_columns(intent).contains(&column))
}

/// What a click on `row` of card `card` selects, read from `shown`, the
/// intents the cards were last drawn from: a hit's row counts into the
/// card's table as drawn, filtered or not.
#[must_use]
pub fn pick(shown: &[Intent], card: usize, row: usize, forms: &[Form]) -> Option<Selection> {
    let others: Vec<&Intent> = shown
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != card)
        .map(|(_, i)| i)
        .collect();
    choose(shown.get(card)?, row, &others, card, forms)
}

/// What a click on the mark `hit` of card `card` selects, read from
/// `shown` as [`pick`] reads it: the card's line where the mark draws it,
/// as a column selects its series, else what the mark's row selects. A
/// point of the line and a column of the same category may draw one row,
/// so the row alone does not tell them apart. `None` for a mark that
/// draws no row.
#[must_use]
pub fn pick_mark(shown: &[Intent], card: usize, hit: &Hit, forms: &[Form]) -> Option<Selection> {
    let row = hit.row?;
    if hit.line
        && let Some(line) = line_name(shown.get(card)?, forms)
    {
        return Some(Selection {
            card,
            column: line.to_string(),
            value: line.to_string(),
        });
    }
    pick(shown, card, row, forms)
}

/// The name a selection focuses `intent`'s line by, where its form, found
/// in `forms`, sets a line over its columns: the column the line draws.
fn line_name<'a>(intent: &'a Intent, forms: &[Form]) -> Option<&'a str> {
    forms
        .iter()
        .find(|f| f.name == intent.form)
        .and_then(|f| f.line_name(intent))
}

/// `intent` with `value` as its only highlight, drawn in the accent
/// whatever the card's claim, when its form, found in `forms`,
/// highlights by `column` and its rows hold `value` there, or `column`
/// is the one its line draws and `value` that column's name. A
/// value its form cannot colour, such as the month column a drilled card
/// of weeks still holds, or a stacked bar's x, highlights nothing: the
/// engine would refuse the card.
///
/// The tone is neutral, which draws a highlight in the accent and says
/// neither good nor bad of a value the user picked. The call's note stays
/// beside the mark the call named, through the lead [`apply`] keeps
/// (ADR-078).
#[must_use]
pub fn highlighted(intent: &Intent, forms: &[Form], column: &str, value: &str) -> Intent {
    let mut out = intent.clone();
    if takes(intent, forms, column, value) {
        out.highlight = vec![value.to_string()];
        out.claim.tone = Tone::Neutral;
    }
    out
}

/// Whether `intent` takes `value` as its highlight ([`highlighted`]): its
/// form, found in `forms`, highlights by `column` and a row other than a
/// table's total row ([`is_total`]) holds `value` there, or its line draws
/// `column` and `value` is that column's name ([`pick_mark`]).
#[must_use]
pub fn takes(intent: &Intent, forms: &[Form], column: &str, value: &str) -> bool {
    if column == value && line_name(intent, forms) == Some(column) {
        return true;
    }
    intent.table.index(column).is_some_and(|c| {
        colours(intent, forms, c)
            && intent.table.rows.iter().enumerate().any(|(i, r)| {
                r.get(c).is_some_and(|v| v.label() == value) && !is_total(intent, i, forms)
            })
    })
}

/// The intents a selection draws, from the call's own `base` (ADR-070):
/// every card keeps all its rows, and each that highlights by the
/// selected column and holds the value focuses it in the accent; the rest
/// stay as they are. A focused card keeps what the call named as its lead,
/// which orders it and leaves its room, so a focus moves nothing (ADR-078).
#[must_use]
pub fn apply(base: &[Intent], selection: Option<&Selection>, forms: &[Form]) -> Vec<Intent> {
    let Some(s) = selection else {
        return base.to_vec();
    };
    base.iter()
        .map(|intent| {
            let mut out = highlighted(intent, forms, &s.column, &s.value);
            if out != *intent {
                out.lead = Some(Lead {
                    highlight: intent.highlight.clone(),
                    tone: intent.claim.tone,
                });
            }
            out
        })
        .collect()
}

/// How many of `shown`, the cards as drawn, focus `value`.
#[must_use]
pub fn focused(shown: &[Intent], value: &str) -> usize {
    shown
        .iter()
        .filter(|i| i.highlight.len() == 1 && i.highlight[0] == value)
        .count()
}

/// The slot under device pixel `x`, `y` of the view with cells `cell`
/// pixels in size, when the page stands `offset` rows down (ADR-063's
/// scroll), and the pixel inside it.
#[must_use]
pub fn slot_at(
    slots: &[Slot],
    cell: (u16, u16),
    offset: u16,
    x: u32,
    y: u32,
) -> Option<(usize, (i32, i32))> {
    let (cw, ch) = (u32::from(cell.0), u32::from(cell.1));
    let y = y.saturating_add(u32::from(offset) * ch);
    slots.iter().enumerate().find_map(|(i, s)| {
        let left = u32::from(s.at.0) * cw;
        let top = u32::from(s.at.1) * ch;
        let right = left + u32::from(s.cells.0) * cw;
        let bottom = top + u32::from(s.cells.1) * ch;
        ((left..right).contains(&x) && (top..bottom).contains(&y)).then(|| {
            let dx = i32::try_from(x - left).unwrap_or(i32::MAX);
            let dy = i32::try_from(y - top).unwrap_or(i32::MAX);
            (i, (dx, dy))
        })
    })
}

/// The index of the hover target under `x`, `y`: the one
/// [`tiles_engine::hit::hit_at`] picks.
#[must_use]
pub fn hit_index(hits: &[Hit], x: i32, y: i32) -> Option<usize> {
    let found = tiles_engine::hit::hit_at(hits, x, y)?;
    hits.iter().position(|h| std::ptr::eq(h, found))
}

/// The index of the legend entry under `x`, `y`.
#[must_use]
pub fn legend_index(legend: &[LegendHit], x: i32, y: i32) -> Option<usize> {
    legend.iter().position(|l| l.contains(x, y))
}

/// Where a pointer is taken to be when the terminal names only its cell
/// (no mode 1016): `middle`, the cell's middle pixel, when a hover target
/// or a legend entry is under it; else the pixel nearest `middle` on the
/// one the cell covers most of, the smaller where it covers two alike;
/// and `middle` when the cell touches none. `cell` is the cell's left,
/// top, right and bottom, in device pixels from the card's top left as
/// the targets are.
#[must_use]
pub fn point_in_cell(
    hits: &[Hit],
    legend: &[LegendHit],
    cell: [i32; 4],
    middle: (i32, i32),
) -> (i32, i32) {
    let (x, y) = middle;
    if hit_index(hits, x, y).is_some() || legend_index(legend, x, y).is_some() {
        return middle;
    }
    let area = |b: &[i32; 4]| i64::from(b[2] - b[0]) * i64::from(b[3] - b[1]);
    // The part of a box that is in the cell, where any is.
    let within = |b: [i32; 4]| {
        let part = [
            b[0].max(cell[0]),
            b[1].max(cell[1]),
            b[2].min(cell[2]),
            b[3].min(cell[3]),
        ];
        (part[0] < part[2] && part[1] < part[3]).then_some((part, b))
    };
    let marks = hits.iter().map(|h| [h.left, h.top, h.right, h.bottom]);
    let entries = legend.iter().map(|l| [l.left, l.top, l.right, l.bottom]);
    marks
        .chain(entries)
        .filter_map(within)
        .max_by_key(|(part, b)| (area(part), std::cmp::Reverse(area(b))))
        .map_or(middle, |(part, _)| {
            (x.clamp(part[0], part[2] - 1), y.clamp(part[1], part[3] - 1))
        })
}

#[cfg(test)]
mod tests {
    use super::{
        Selection, Slot, apply, choose, focused, hit_index, legend_index, pick, pick_mark,
        point_in_cell, slot_at, takes,
    };
    use tiles_engine::Form;
    use tiles_engine::hit::Hit;
    use tiles_intent::Intent;

    fn intent(json: &str) -> Intent {
        tiles_intent::parse(json).unwrap()
    }

    fn forms() -> Vec<Form> {
        tiles_engine::forms::load(None).unwrap()
    }

    fn stacked() -> Intent {
        intent(
            r#"{"v":1,"form":"stacked-bar","title":"Germany grows","claim":{"kind":"compare","tone":"good"},
            "fields":{"x":"month","y":"revenue","series":"region"},
            "data":{"rows":[{"month":"Jan","region":"Germany","revenue":1},{"month":"Jan","region":"France","revenue":1},
            {"month":"Feb","region":"Germany","revenue":2},{"month":"Feb","region":"France","revenue":1}]}}"#,
        )
    }

    fn months() -> Intent {
        intent(
            r#"{"v":1,"form":"line","title":"Revenue climbs","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"month","y":"revenue"},
            "data":{"rows":[{"month":"Jan","revenue":2},{"month":"Feb","revenue":3}]}}"#,
        )
    }

    fn by_region() -> Intent {
        intent(
            r#"{"v":1,"form":"bar","title":"Germany leads","claim":{"kind":"rank","tone":"good"},
            "fields":{"x":"region","y":"revenue"},"highlight":["Germany"],
            "data":{"rows":[{"region":"Germany","revenue":4},{"region":"France","revenue":3}]}}"#,
        )
    }

    fn by_month() -> Intent {
        intent(
            r#"{"v":1,"form":"multi-line","title":"Germany climbs","claim":{"kind":"compare","tone":"good"},
            "fields":{"x":"month","y":"revenue","series":"region"},"highlight":["Germany"],
            "data":{"rows":[{"month":"Jan","region":"Germany","revenue":1},{"month":"Feb","region":"Germany","revenue":2},
            {"month":"Jan","region":"France","revenue":1},{"month":"Feb","region":"France","revenue":1}]}}"#,
        )
    }

    fn quarters() -> Intent {
        intent(
            r#"{"v":1,"form":"big-number","title":"Revenue","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"quarter","y":"revenue"},
            "data":{"rows":[{"quarter":"Q1","revenue":1},{"quarter":"Q2","revenue":2}]}}"#,
        )
    }

    #[test]
    fn a_click_selects_by_the_column_other_cards_share() {
        let forms = forms();
        let (bars, lines, kpi) = (by_region(), by_month(), quarters());
        let s = choose(&bars, 1, &[&lines, &kpi], 0, &forms).unwrap();
        assert_eq!((s.column.as_str(), s.value.as_str()), ("region", "France"));
        // On the lines the series is shared, not the month.
        let s = choose(&lines, 0, &[&bars, &kpi], 1, &forms).unwrap();
        assert_eq!((s.column.as_str(), s.value.as_str()), ("region", "Germany"));
        // A column nobody shares still selects, to highlight.
        let s = choose(&bars, 1, &[&kpi], 0, &forms).unwrap();
        assert_eq!((s.column.as_str(), s.value.as_str()), ("region", "France"));
        // A scorecard highlights nothing, so its unshared column selects
        // nothing either.
        assert_eq!(choose(&kpi, 1, &[&bars], 2, &forms), None);
        assert_eq!(choose(&kpi, 9, &[&bars], 2, &forms), None);
    }

    #[test]
    fn a_selection_focuses_its_value_on_every_card_that_holds_it() {
        let base = vec![by_region(), by_month(), quarters()];
        let s = Selection {
            card: 0,
            column: "region".into(),
            value: "France".into(),
        };
        let forms = forms();
        let out = apply(&base, Some(&s), &forms);
        assert_eq!(out[0].highlight, ["France"]);
        assert_eq!(
            out[0].table.rows.len(),
            2,
            "the clicked card keeps its rows"
        );
        // The lines keep every row and name France in the accent, though
        // the card's own claim is about Germany.
        assert_eq!(out[1].table.rows, base[1].table.rows);
        assert_eq!(out[1].highlight, ["France"]);
        assert_eq!(out[1].claim.tone, tiles_intent::Tone::Neutral);
        assert_eq!(out[2], base[2]);
        assert_eq!(focused(&out, "France"), 2);
        assert_eq!(apply(&base, None, &forms), base);
    }

    #[test]
    fn the_clicked_card_highlights_only_through_the_selected_column() {
        use super::highlighted;
        let forms = forms();
        let bars = by_region();
        assert_eq!(
            highlighted(&bars, &forms, "region", "France").highlight,
            ["France"]
        );
        // The value in a column that fills no category role, or in no row,
        // leaves the highlight as it was.
        assert_eq!(
            highlighted(&bars, &forms, "revenue", "4").highlight,
            ["Germany"]
        );
        assert_eq!(
            highlighted(&bars, &forms, "region", "Spain").highlight,
            ["Germany"]
        );
        let weeks = intent(
            r#"{"v":1,"form":"column","title":"August by week","claim":{"kind":"trend","tone":"good"},
            "fields":{"x":"week","y":"orders"},
            "data":{"rows":[{"month":"2026-08-01","week":"2026-08-03","orders":4},
            {"month":"2026-08-01","week":"2026-08-10","orders":5}]}}"#,
        );
        // A drilled card of weeks still holds the month it was drilled from.
        assert_eq!(
            highlighted(&weeks, &forms, "month", "2026-08-01").highlight,
            Vec::<String>::new()
        );
        assert_eq!(
            highlighted(&weeks, &forms, "week", "2026-08-10").highlight,
            ["2026-08-10"]
        );
    }

    #[test]
    fn a_stacked_card_clicked_by_its_shared_x_draws_unhighlighted() {
        let forms = forms();
        let engine = tiles_engine::Engine::new().unwrap();
        let base = vec![stacked(), months()];
        // Only the line shares a column, the month, so the click selects it.
        let s = pick(&base, 0, 2, &forms).unwrap();
        assert_eq!((s.column.as_str(), s.value.as_str()), ("month", "Feb"));
        let out = apply(&base, Some(&s), &forms);
        // A stacked bar colours only its series, so the month is no highlight.
        assert_eq!(out[0].highlight, Vec::<String>::new());
        let opts = tiles_engine::Options::default();
        assert!(engine.scene(&out[0], &opts).is_ok());
        assert_eq!(out[1].table.rows, base[1].table.rows);
        // Alone, the stack selects and highlights its series.
        let s = pick(&base[..1], 0, 2, &forms).unwrap();
        assert_eq!((s.column.as_str(), s.value.as_str()), ("region", "Germany"));
        assert_eq!(
            apply(&base[..1], Some(&s), &forms)[0].highlight,
            ["Germany"]
        );
    }

    #[test]
    fn a_click_on_a_focused_card_reads_the_row_it_drew() {
        let base = vec![by_region(), by_month(), quarters()];
        let forms = forms();
        let france = pick(&base, 0, 1, &forms).unwrap();
        assert_eq!(france.value, "France");
        let shown = apply(&base, Some(&france), &forms);
        // The lines keep every row; their first is still Germany, Jan.
        let s = pick(&shown, 1, 0, &forms).unwrap();
        assert_eq!(
            (s.card, s.column.as_str(), s.value.as_str()),
            (1, "region", "Germany")
        );
        let past = shown[1].table.rows.len();
        assert_eq!(pick(&shown, 1, past, &forms), None, "past the drawn rows");
        assert_eq!(pick(&shown, 9, 0, &forms), None);
    }

    fn slot(at: (u16, u16), cells: (u16, u16)) -> Slot {
        Slot {
            intent: None,
            align: None,
            at,
            cells,
            scene: tiles_engine::Engine::new().unwrap().heading(
                "t",
                None,
                &tiles_engine::Options::default(),
            ),
            hits: Vec::new(),
            legend: Vec::new(),
        }
    }

    #[test]
    fn a_pixel_finds_its_slot_and_the_place_inside_it() {
        let slots = [slot((0, 0), (10, 4)), slot((11, 0), (10, 4))];
        assert_eq!(slot_at(&slots, (8, 16), 0, 5, 5), Some((0, (5, 5))));
        assert_eq!(slot_at(&slots, (8, 16), 0, 88, 63), Some((1, (0, 63))));
        assert_eq!(slot_at(&slots, (8, 16), 0, 80, 5), None, "the gutter");
        assert_eq!(slot_at(&slots, (8, 16), 0, 5, 64), None, "below");
    }

    #[test]
    fn a_pixel_on_a_scrolled_page_finds_the_slot_drawn_under_it() {
        // A slot four rows tall at row 6, under one at row 0; cells of 8 by
        // 16 pixels.
        let slots = [slot((0, 0), (10, 4)), slot((0, 6), (10, 4))];
        // At the top, view row 6 is the second slot's first row.
        assert_eq!(slot_at(&slots, (8, 16), 0, 5, 6 * 16), Some((1, (5, 0))));
        // Five rows down, the same slot's second row is at view row 2, the
        // gap between the slots at view row 0, and the first slot above
        // the view.
        assert_eq!(
            slot_at(&slots, (8, 16), 5, 5, 2 * 16 + 3),
            Some((1, (5, 16 + 3)))
        );
        assert_eq!(slot_at(&slots, (8, 16), 5, 5, 0), None);
        assert_eq!(slot_at(&slots, (8, 16), 6, 5, 0), Some((1, (5, 0))));
        assert_eq!(slot_at(&slots, (8, 16), 6, 5, 16), Some((1, (5, 16))));
        // Past the last slot's foot is no slot, and no offset overflows.
        assert_eq!(slot_at(&slots, (8, 16), 5, 5, 5 * 16), None);
        assert_eq!(slot_at(&slots, (8, 16), u16::MAX, 5, u32::MAX), None);
    }

    #[test]
    fn the_smallest_target_under_the_pointer_wins() {
        let hit = |left, top, right, bottom| Hit {
            left,
            top,
            right,
            bottom,
            row: Some(0),
            tip: String::new(),
            line: false,
        };
        let hits = [hit(0, 0, 100, 100), hit(40, 40, 50, 50)];
        assert_eq!(hit_index(&hits, 45, 45), Some(1));
        assert_eq!(hit_index(&hits, 5, 5), Some(0));
        assert_eq!(hit_index(&hits, 200, 5), None);
    }

    #[test]
    fn a_pixel_finds_its_legend_entry() {
        let entry = |left, label: &str| tiles_engine::pane::LegendHit {
            left,
            top: 0,
            right: left + 40,
            bottom: 20,
            label: label.into(),
        };
        let legend = [entry(0, "Espresso"), entry(50, "Filter")];
        assert_eq!(legend_index(&legend, 60, 10), Some(1));
        assert_eq!(legend_index(&legend, 45, 10), None, "between entries");
    }

    // Without pixel reports a pointer is known only to its cell: its middle
    // stands for it where a target is there, and else the pixel nearest
    // the middle on the target or legend entry the cell covers most of.
    #[test]
    fn a_cell_stands_for_the_target_it_covers_when_its_middle_is_on_none() {
        let hit = |left, top, right, bottom| Hit {
            left,
            top,
            right,
            bottom,
            row: Some(0),
            tip: String::new(),
            line: false,
        };
        // Two bars 28 px tall, 16 px apart, and cells of 7 by 17 px.
        let bars = [hit(103, 69, 236, 97), hit(103, 113, 195, 141)];
        let cell = |col: i32, row: i32| [col * 7, row * 17, col * 7 + 7, row * 17 + 17];
        let middle = |col: i32, row: i32| (col * 7 + 3, row * 17 + 8);
        let at = |hits: &[Hit], legend: &[_], col, row| {
            point_in_cell(hits, legend, cell(col, row), middle(col, row))
        };
        // The middle is on the first bar: the middle it is.
        assert_eq!(at(&bars, &[], 20, 5), (143, 93));
        // Rows 102 to 118 hold the second bar's first 6 rows, and the
        // middle, row 110, is above it: the bar's first row, same column.
        assert_eq!(hit_index(&bars, 143, 110), None);
        assert_eq!(at(&bars, &[], 20, 6), (143, 113));
        assert_eq!(hit_index(&bars, 143, 113), Some(1));
        // Columns 98 to 104 hold the bars' first 2 columns: the nearest.
        assert_eq!(at(&bars, &[], 14, 7), (103, 127));
        // A cell that holds a corner of a bar: the corner's pixel.
        assert_eq!(at(&bars, &[], 14, 8), (103, 140));
        // No part of a bar: the middle, on nothing.
        assert_eq!(at(&bars, &[], 13, 7), (94, 127));
        assert_eq!(at(&bars, &[], 20, 9), (143, 161));
        assert_eq!(at(&[], &[], 20, 6), (143, 110));

        // Rows 80 to 96 hold 8 rows of the first box and 7 of the second,
        // so the first; and of boxes it holds alike, the smallest.
        let near = [hit(0, 40, 50, 88), hit(0, 90, 50, 130)];
        assert_eq!(point_in_cell(&near, &[], [0, 80, 7, 97], (3, 88)), (3, 87));
        let alike = [hit(0, 0, 50, 3), hit(0, 14, 7, 30), hit(0, 14, 90, 40)];
        assert_eq!(point_in_cell(&alike, &[], [0, 0, 7, 17], (3, 8)), (3, 14));
        assert_eq!(hit_index(&alike, 3, 14), Some(1));

        // By pixels held, not by width or height alone: one column of 17
        // rows is less than four columns of 5.
        let shapes = [hit(16, 0, 40, 17), hit(10, 12, 14, 40)];
        let held = point_in_cell(&shapes, &[], [10, 0, 17, 17], (13, 8));
        assert_eq!(held, (13, 12));
        // The middle comes first, though the cell holds more of another.
        let under = [hit(0, 8, 7, 10), hit(0, 11, 7, 30)];
        assert_eq!(point_in_cell(&under, &[], [0, 0, 7, 17], (3, 8)), (3, 8));
        // A box that ends where the cell starts, or starts where it ends,
        // is no part of it; and one left of the middle is met at its last
        // column.
        let beside = [hit(7, 0, 20, 17), hit(0, 17, 7, 30), hit(-9, -9, 0, 0)];
        assert_eq!(point_in_cell(&beside, &[], [0, 0, 7, 17], (3, 8)), (3, 8));
        let left = [hit(-5, 0, 2, 17)];
        assert_eq!(point_in_cell(&left, &[], [0, 0, 7, 17], (3, 8)), (1, 8));

        // A legend entry is found the same way, beside a mark: whichever
        // the cell holds more of.
        let entry = tiles_engine::pane::LegendHit {
            left: 34,
            top: 55,
            right: 73,
            bottom: 70,
            label: "Card".into(),
        };
        let legend = [entry];
        assert_eq!(at(&[], &legend, 6, 4), (45, 69));
        assert_eq!(legend_index(&legend, 45, 69), Some(0));
        assert_eq!(at(&[], &legend, 6, 3), (45, 59), "its middle is on it");
        let mark = [hit(40, 72, 60, 100)];
        assert_eq!(at(&mark, &legend, 6, 4), (45, 76), "its middle is on it");
        let (entrys, marks) = ([42, 62, 49, 79], [42, 63, 49, 80]);
        assert_eq!(point_in_cell(&mark, &legend, entrys, (45, 70)), (45, 69));
        assert_eq!(point_in_cell(&mark, &legend, marks, (45, 71)), (45, 72));
        // The middle on an entry comes first too, though the cell holds
        // more of the mark under it.
        let thin = [tiles_engine::pane::LegendHit {
            left: 45,
            top: 55,
            right: 46,
            bottom: 70,
            label: "Card".into(),
        }];
        let low = [hit(42, 63, 49, 100)];
        let on_entry = point_in_cell(&low, &thin, [42, 53, 49, 70], (45, 61));
        assert_eq!(on_entry, (45, 61));
    }

    /// `form` with the rows W1 to W5, the values `named` highlighted, and
    /// the note "Outage" on it.
    fn noted(form: &str, named: &[&str], tone: &str) -> Intent {
        let rows: Vec<serde_json::Value> = [("W1", 9), ("W2", 6), ("W3", 2), ("W4", 7), ("W5", 8)]
            .into_iter()
            .map(|(w, n)| {
                if form == "dumbbell" {
                    serde_json::json!({ "week": w, "before": n, "after": n + 5 })
                } else {
                    serde_json::json!({ "week": w, "orders": n })
                }
            })
            .collect();
        let fields = if form == "dumbbell" {
            serde_json::json!({ "x": "week", "lo": "before", "hi": "after" })
        } else {
            serde_json::json!({ "x": "week", "y": "orders" })
        };
        intent(
            &serde_json::json!({
                "v": 1, "form": form, "title": "Orders fell in W3",
                "claim": { "kind": "compare", "tone": tone }, "fields": fields,
                "highlight": named, "note": "Outage", "data": { "rows": rows },
            })
            .to_string(),
        )
    }

    /// Two lines over three months, the `named` value highlighted, and the
    /// note "Outage" on it.
    fn noted_lines(named: &str) -> Intent {
        let rows: Vec<serde_json::Value> = ["Jan", "Feb", "Mar"]
            .into_iter()
            .zip(1..)
            .flat_map(|(m, n)| {
                [("Germany", n), ("France", 9 - n)]
                    .map(|(r, v)| serde_json::json!({ "month": m, "region": r, "revenue": v }))
            })
            .collect();
        intent(
            &serde_json::json!({
                "v": 1, "form": "multi-line", "title": "Germany had an outage",
                "claim": { "kind": "compare", "tone": "bad" },
                "fields": { "x": "month", "y": "revenue", "series": "region" },
                "highlight": [named], "note": "Outage", "data": { "rows": rows },
            })
            .to_string(),
        )
    }

    /// What the engine draws of `intent`.
    fn drawn(intent: &Intent) -> tiles_engine::Scene {
        let engine = tiles_engine::Engine::new().unwrap();
        engine
            .scene(intent, &tiles_engine::Options::default())
            .unwrap()
    }

    // A focus makes the value picked the card's one highlight, named twice
    // or not; a value the card does not colour by changes nothing.
    #[test]
    fn a_focus_highlights_only_the_value_picked() {
        use super::highlighted;
        let forms = forms();
        for form in [
            "column",
            "bar",
            "lollipop",
            "dot-plot",
            "line",
            "area",
            "area-labelled",
            "dumbbell",
        ] {
            let card = noted(form, &["W3", "W5"], "bad");
            for value in ["W1", "W3", "W5"] {
                let focus = highlighted(&card, &forms, "week", value);
                assert_eq!(focus.highlight, [value], "{form}");
            }
            assert_eq!(highlighted(&card, &forms, "orders", "2"), card, "{form}");
            assert_eq!(highlighted(&card, &forms, "week", "W9"), card, "{form}");
            let twice = noted(form, &["W3", "W3"], "bad");
            let focus = highlighted(&twice, &forms, "week", "W3");
            assert_eq!(focus.highlight, ["W3"], "{form}");
        }
        let lines = noted_lines("Germany");
        for (column, value) in [("region", "France"), ("month", "Feb")] {
            let focus = highlighted(&lines, &forms, column, value);
            assert_eq!(focus.highlight, [value]);
        }
    }

    // Focusing a value is the user's pick, so it takes no side: never the
    // call's bad red on a mark the call did not call bad, and never good.
    #[test]
    fn a_focus_claims_neither_good_nor_bad() {
        use super::highlighted;
        use tiles_engine::scene::{Emphasis, Part};
        use tiles_intent::Tone;
        let forms = forms();
        let mut tried = 0;
        for form in &forms {
            let example = match form.name.as_str() {
                "multi-line" => noted_lines("Germany"),
                "column" | "bar" | "lollipop" | "dot-plot" | "line" | "area" | "area-labelled"
                | "dumbbell" => noted(&form.name, &["W3"], "bad"),
                _ => continue,
            };
            tried += 1;
            let (column, value) = if form.name == "multi-line" {
                ("region", "France")
            } else {
                ("week", "W5")
            };
            let focus = highlighted(&example, &forms, column, value);
            assert_eq!(focus.claim.tone, Tone::Neutral, "{}", form.name);
            assert_eq!(focus.claim.kind, example.claim.kind);
            let scene = drawn(&focus);
            let marks: Vec<_> = scene
                .items
                .iter()
                .filter(|i| i.part == Part::Mark)
                .collect();
            assert!(marks.iter().any(|i| i.highlighted), "{}", form.name);
            assert!(
                scene.items.iter().all(|i| i.emphasis != Emphasis::Bad),
                "{}: red",
                form.name
            );
            // Drawn in the accent, as ADR-070 has it: what a good tone draws.
            let mut good = focus.clone();
            good.claim.tone = Tone::Good;
            assert_eq!(drawn(&good).items, scene.items, "{}", form.name);
        }
        assert_eq!(tried, 9);
    }

    // A point of a bar-line's line selects the line, by the column it
    // draws, though a column of the first series draws the same row; a
    // column selects its series as it did. The selection focuses the line
    // on its card, in a neutral tone with the call's own highlight kept as
    // the lead, and on no card that draws no such line.
    #[test]
    fn a_line_point_selects_the_line_and_a_column_its_series() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = forms();
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents");
        let card = intent(&std::fs::read_to_string(root.join("bar-line.json")).unwrap());
        let series = card.column("series").unwrap();
        let scene = engine
            .scene(&card, &tiles_engine::Options::default())
            .unwrap();
        let hits = tiles_engine::hit::hit_map(&scene, 2.0);
        let shown = std::slice::from_ref(&card);
        let (mut points, mut columns) = (0, 0);
        for hit in &hits {
            let Some(row) = hit.row else { continue };
            let picked = pick_mark(shown, 0, hit, &forms).map(|s| (s.column, s.value));
            if hit.line {
                points += 1;
                assert_eq!(
                    picked,
                    Some(("trial rate".to_string(), "trial rate".to_string())),
                    "{}",
                    hit.tip
                );
                assert!(
                    hits.iter().any(|h| !h.line && h.row == hit.row),
                    "{}: a column draws its row too",
                    hit.tip
                );
            } else {
                columns += 1;
                let label = card.table.rows[row][series].label();
                assert_eq!(picked, Some(("measure".to_string(), label)), "{}", hit.tip);
                assert_eq!(
                    pick(shown, 0, row, &forms).map(|s| (s.column, s.value)),
                    picked,
                    "{}",
                    hit.tip
                );
            }
        }
        assert_eq!((points, columns), (6, 12), "six months, two series");

        let line = Selection {
            card: 0,
            column: "trial rate".into(),
            value: "trial rate".into(),
        };
        let base = vec![card.clone(), by_month()];
        let out = apply(&base, Some(&line), &forms);
        assert_eq!(out[0].highlight, ["trial rate"]);
        assert_eq!(out[0].claim.tone, tiles_intent::Tone::Neutral);
        assert_eq!(
            out[0].lead.as_ref().map(|l| l.highlight.clone()),
            Some(card.highlight.clone())
        );
        assert_eq!(out[0].table, card.table, "the card keeps its rows");
        assert_eq!(out[1], base[1], "a card with no such line");
        assert_eq!(focused(&out, "trial rate"), 1);
        assert!(
            engine
                .scene(&out[0], &tiles_engine::Options::default())
                .is_ok()
        );
        // Only the line's own column, under its own name, names the line.
        assert!(takes(&card, &forms, "trial rate", "trial rate"));
        assert!(!takes(&card, &forms, "trial rate", "7.6"));
        assert!(!takes(&card, &forms, "people", "people"));
        assert!(!takes(&by_month(), &forms, "revenue", "revenue"));
    }

    // A click on a flow's node bar focuses that node, the one its hover
    // hint names, never the node a flow into it comes from. A node no
    // flow leaves, the last stage's, has no row the pane can select it
    // by, so it keeps its hover text and offers no click.
    #[test]
    fn a_flow_node_bar_focuses_its_own_node_or_nothing() {
        let engine = tiles_engine::Engine::new().unwrap();
        let forms = forms();
        let root =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tiles-engine/tests/intents");
        for name in ["flow", "worst-case/flow-worst", "worst-case/flow-one-row"] {
            let text = std::fs::read_to_string(root.join(format!("{name}.json"))).unwrap();
            let flow = intent(&text);
            let (x, to) = (flow.column("x").unwrap(), flow.column("to").unwrap());
            let label = |r: &Vec<tiles_intent::Cell>, c: usize| r[c].label();
            let mut nodes: Vec<String> = flow
                .table
                .rows
                .iter()
                .flat_map(|r| [label(r, x), label(r, to)])
                .collect();
            nodes.sort();
            nodes.dedup();
            let leaves = |n: &str| flow.table.rows.iter().any(|r| label(r, x) == n);
            for width in [280.0, 448.0, 640.0, 900.0] {
                let opts = tiles_engine::Options {
                    width,
                    ..tiles_engine::Options::default()
                };
                let scene = engine.scene(&flow, &opts).unwrap();
                let hits = tiles_engine::hit::hit_map(&scene, 2.0);
                for node in &nodes {
                    let at = format!("{name} at {width}, node {node}");
                    let bar: Vec<&Hit> = hits
                        .iter()
                        .filter(|h| h.tip.starts_with(&format!("{node}: ")))
                        .collect();
                    assert_eq!(bar.len(), 1, "{at}: one node bar");
                    let row = bar[0].row;
                    if !leaves(node) {
                        assert_eq!(row, None, "{at}: a last-stage node offers no click");
                        continue;
                    }
                    let picked = row.and_then(|r| pick(std::slice::from_ref(&flow), 0, r, &forms));
                    assert_eq!(
                        picked.map(|s| (s.column, s.value)),
                        Some((flow.fields["x"].clone(), node.clone())),
                        "{at}: hover and click name the node itself"
                    );
                }
            }
        }
    }
}
