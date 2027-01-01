# ADR-232: A pointer known only to its cell answers for the mark the cell holds

- Status: Accepted; amends [ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md)'s "Without 1016 a report's cell is read as its middle pixel", which holds only where that pixel is on a mark or a legend entry, or the cell holds no part of one
- Date: 2026-12-29
- Decision: In a terminal with no pixel mouse reports, a hover or a click in a cell is read at the cell's middle pixel where a mark or a legend entry is under it, and else at the pixel nearest the middle on the mark or legend entry the cell holds most of, so a click on the edge of a mark is not a click beside it

## Context

The pane turns on pixel mouse reports (mode 1016) where the terminal knows them, and reads the pointer to the pixel. Where it does not, as in iTerm2, a report names the pointer's cell, and [ADR-063](ADR-063-interactive-pane-in-the-skia-engine.md) read the cell as its middle pixel.

A mark is drawn to the pixel, not to the cell. Seen on 29 December 2026 in iTerm2 3.7.10, in a window of 38 rows and 139 columns with cells of 7 by 17 pixels, on `fixtures/pane/dashboard.json`: France's bar in the bar chart is 28 pixels tall, and a click 4 pixels under its top edge answered `no value there`, while clicks on the bars above and below it highlighted them. The click was in a cell that holds the bar's first 6 rows of pixels, and the cell's middle is 3 pixels above the bar. In Ghostty, which reports pixels, the same click highlighted France.

The same reading left smaller marks out of reach. A line chart's points answer in a box 9 pixels wide and tall, and a legend entry is 15 pixels tall: a cell 17 pixels tall can hold all of one with its middle beside it, and no pixel of that cell could then pick it.

## Decision

- **The middle first.** Where the cell's middle pixel is on a mark or a legend entry, the pointer is read there, as before. So every hover and click that answered before answers the same.
- **Else the most held.** Where it is on none, the pointer is read at the pixel nearest the middle on the mark or legend entry the cell holds the most pixels of, the smaller of two it holds alike. A cell that holds no part of one is read at its middle, and a click there still says `no value there`.
- **One reading for all.** The pixel is found once, where a report is read (`App::pixel` in `crates/tiles-cli/src/pane/mod.rs`, with `board::point_in_cell`), so the tooltip, the click, the legend and the keys that act at the pointer agree on what is under it.
- **Pixel reports are untouched.** A terminal that reports pixels is read to the pixel.

## Consequences

- A click near a mark, in a cell the mark reaches into, picks the mark; it used to clear a highlight. The pointer's place inside a cell is not known, so the pane takes the mark that is there over the gap beside it.
- Where a cell's middle is on one mark and the cell also holds a thin mark beside it, such as a narrow segment of a stacked bar, the middle's mark still answers. Such a segment can stay out of reach of a terminal with no pixel reports.
- Tests: `a_cell_stands_for_the_target_it_covers_when_its_middle_is_on_none` in `crates/tiles-cli/src/pane/board.rs`; `a_click_in_a_cell_a_bar_only_partly_fills_highlights_the_bar`, with the window, cells and click of the report above, and `every_cell_that_holds_part_of_a_target_answers_for_one` in `crates/tiles-cli/src/pane/mod.rs`.
