# ADR-204: On the pane a dashboard's cards are tiles set by kind on shared tracks, under a title that stays in view

- Status: Accepted; amends [ADR-070](ADR-070-pane-polish-and-focus-on-click.md), whose pane kept every chart at its form's own narrowest width, filled a line by widening its cards one after another, kept a line of the heading for the focus chip and let the heading scroll away, and [ADR-020](ADR-020-dashboards.md), whose asked rows and 35-column scorecards no longer hold on the pane
- Date: 2026-12-25
- Decision: On the interactive pane each card of a dashboard is a tile with a line, a first track and a span on a grid of 12 tracks, data the layout reads whoever set it; Tiles' own arrangement sets the scorecards first, each its own tile from 160 px wide so three share a line in half a window, then the trend that asks for the most width, then the other charts two to a line from 35 columns each and three in a very wide pane, then the tables at their form's own width, and it is laid out again at every resize; the dashboard's title stays on the view's first rows once the page has left its top; a page within a quarter of fitting the pane's rows has its plots shortened until it fits, no plot under 6 rows and no text smaller; and the heading has one row of air above its title and keeps no line empty for the focus chip

## Context

A dashboard of seven cards was shown in a pane of 83 columns, half a window, and read as "one tile below the other with no structure": two scorecards on a line, the third alone, and every chart on a line of its own, well over twice the pane's 45 rows.

The pane's plan kept each chart at its form's own narrowest width: 44 columns for a bar chart, 48 for a line, 56 for a table. The pane has 79 usable columns at that width, and a bar chart beside a line needs 93, so the asked row of two was split. The grid of the invisible screen ([ADR-100](ADR-100-the-invisible-screen.md)) already lets a chart among others go down to 35 columns; that rule sat behind the `compose` feature and was never used for the pane.

A scorecard among others was never under 35 columns ([ADR-020](ADR-020-dashboards.md)), so three needed 107 usable columns and the third stood alone in half a window. Its number, its change and its small trend need far less: the 35 columns were a chart's floor, not a scorecard's.

The pane kept the rows a call asked for. Those rows are written for the chat, where a model sets cards side by side for a width it does not know; on a pane the same rows gave a bar chart above the trend it explains, or a table between two charts.

A line was fitted to the pane's width by widening its cards one after another, so three scorecards over 196 columns came to 65, 65 and 64, and nothing made the edges of one line fall on those of another.

The heading drew its title on the pane's first row, against the window's bar, kept a line empty for a focus chip that is there only while a value is focused, and scrolled away with the page, so a reader two screens down no longer saw what the dashboard was.

A later change is to let a person move a tile and set its width and height by hand. Where a card stands must therefore be data the layout reads, not a rule inside the layout.

Drawing the whole page smaller, so more fits a screen, was considered and dropped: text on the pane is never drawn smaller than its size, and a split that does not hold the keyboard is already dimmed by the terminal.

## Decision

- **A tile has a place and a span.** Each card on the pane is a tile: its line, the track it begins on and the tracks it spans, of 12 to a line (`board::Spot`). The layout (`board::lines_of`) sets a tile as wide as its tracks whoever chose them. Today only Tiles' own arrangement (`board::arrange_pane`) chooses them. Moving a tile, resizing one, sections and typed section titles are not part of this record.
- **Tracks.** A line of the pane is cut into 12 tracks with one column between cards; a card's columns and the gap after it are its tracks. Thirds, halves and quarters all end on a track, so cards on different lines share their edges. Under 108 usable columns Tiles' own arrangement gives a chart an even number of tracks, so a medium pane reads as 6.
- **Scorecards are tiles.** A scorecard among other cards on the pane is its own tile, as narrow as its own lines allow: its headline number, its change and its target each whole on a line, and never under 160 px. In a tile under 280 px wide, what the change is against stands on a line of its own under the change. Scorecards come first and share their lines evenly, on the fewest lines that write every number in full, at most four to a line. The chat's scorecards keep their 35 columns.
- **Order by kind.** After the scorecards comes the main trend: of the cards drawn over time (line, small multiples, band-line, bar-line), the one that asks for the most width, the first of equals. Then the other charts in the order asked, then the tables in the order asked. The rows a call asked for are not kept on the pane; they still set the chat's dashboard.
- **The main trend.** It takes a whole line. From 108 usable columns it takes 8 tracks beside the next chart on 4, where both keep their narrowest width.
- **Three or two to a line.** The other charts and the tables stand three to a line where a third of the line keeps each at its form's own narrowest width, four left going two and two; else two to a line wherever two fit on whole tracks at their narrowest, and a line each where they do not. A chart among others may be as narrow as 35 columns where its form's own narrowest is more. A chart short of room drops labels; a table whose columns do not fit is refused ([ADR-168](ADR-168-a-table-shows-a-dozen-rows-sorted-by-the-measure-its-title-names.md)), so a table is never set narrower than its form's own narrowest, 56 columns. A card alone keeps its form's own widths.
- **A resize lays it out again.** The open pane lays the same cards out for its new size at every resize; nothing is reopened or asked for again.
- **The title stays.** Once the page has left its top, the title is drawn alone on the view's first rows in the heading's place: one line, in the heading's type and ink and at its left edge, in the middle of its rows, cut with an ellipsis where it is too long. The heading is not shown under it, so the title is on the view once. The cards show from under it, and a pointer on it is on no card. It is a picture of its own, so where the terminal places a held picture again a scroll sends no pixels for it after the first. A pane under 24 rows, or one too narrow for its cards, has no rows to spare, and its heading scrolls away.
- **A page that nearly fits is fitted.** Where the page is taller than the pane's rows by a quarter of them or less, its plots are shortened a row at a time, each time off the tallest line that still has a row to give, every plot of a line by the same. No plot goes under 6 rows or 96 px, and no text is drawn smaller. Only a form drawn on a plot of the theme's height gives rows; a scorecard, a table and a form that sizes its own plot do not. A page further from fitting, or one its plots cannot bring to fit, is left whole and scrolls.
- **Air above the title.** The heading leaves one row of the pane's cells empty above its title, or the card's top margin where that is more.
- **The note under the title.** The note stands directly under the title's last line, the theme's subtitle gap between them, at every width. The title is in the theme's ink, in the heading's type of [ADR-117](ADR-117-the-house-type-is-inter-medium.md).
- **No line for the chip.** The chip stands at the right of the title's first line where the title keeps three fifths of the width beside the widest chip, as before. Everywhere else, a short title included, the chip stands under the title in the note's place while a value is focused, and the note is drawn again when the focus is cleared.
- **A focus still moves nothing.** The heading is as tall with the chip as without. Where the chip stands under the title and the note is a few pixels shorter than the chip, or there is no note, the heading is as tall as the chip needs.

## Consequences

- In a pane of 83 columns on cells 16 px tall, the seven cards of `fixtures/pane/seven-cards.json` take 81 rows where they took 112: the three scorecards on one line, the weekly trend on the next, the bar chart beside the churn line, then the table. At 108 columns they take 80 rows where they took 91, at 124 columns 60 where they took 77, the trend beside the bar chart and the churn line beside the table.
- That page is still taller than a pane of 45 rows, so it scrolls, under its title. With every plot at 6 rows it would take about 65, so all seven cards on one screen of 45 rows would need smaller cards, which this record does not make.
- Those three scorecards share a line from a pane of 74 columns, where they needed 111. With a fourth they share a line from 97 columns, where a quarter of the line holds the widest tile's 23 columns, and stand two and two under that.
- A scorecard on the pane is narrower than the same card in the chat, with what its change is against on a line of its own.
- The rows a call asks for no longer shape the pane. A call that set a table above its charts, or a bar chart above the trend, is shown scorecards first, then the trend, the other charts and the tables.
- A chart beside another in a narrow pane is drawn at 35 to 47 columns, narrower than its form's own least: fewer axis labels, and a title that wraps sooner.
- A table stands beside a chart from 106 usable columns, 35 for the chart and 70 for the table; under that it has a line to itself.
- Three bar charts share a line from 134 usable columns, 44 each; four charts left go two and two.
- While the page is scrolled the title covers the view's first two rows on cells 16 px tall, and a page key moves by the rows left under it.
- A focus chip that stands in the heading is not in view while the page is scrolled: the kept title shows the title alone. The status line still counts what is focused.
- Wherever the chip does not stand beside the title, the note is not shown while a value is focused, and it is drawn again when the focus is cleared.
- The pane's page has baseline pictures at 83, 108 and 124 columns, `crates/tiles-mcp/tests/golden-plain/pane-seven-cards-83.png`, `-108.png` and `-124.png`.
