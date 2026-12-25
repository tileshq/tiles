# ADR-204: On the pane a chart among others may be 35 columns wide, its lines share tracks, and the heading keeps no empty line

- Status: Accepted; amends [ADR-070](ADR-070-pane-polish-and-focus-on-click.md), whose pane kept every chart at its form's own narrowest width, filled a line by widening its cards one after another, and kept a line of the heading for the focus chip
- Date: 2026-12-25
- Decision: On the interactive pane a chart among other cards may be as narrow as 35 columns, the floor the invisible screen's grid already has, so an asked row of two charts stays a row from a pane of 75 columns, while a table keeps its form's own narrowest width; a line's cards span whole tracks, 12 to a line from 108 usable columns and 6 below, so cards on different lines share their edges; and the heading has one row of air above its title, its note directly under the title, and no line kept empty for the focus chip, which stands at the right of the title's first line where the title keeps three fifths of the width beside it and otherwise under the title in the note's place while a value is focused

## Context

A dashboard of seven cards was shown in a pane of 83 columns, half a window, and read as "one tile below the other with no structure": two scorecards on a line, the third alone, and every chart on a line of its own, well over twice the pane's 45 rows.

The pane's plan kept each chart at its form's own narrowest width: 44 columns for a bar chart, 48 for a line, 56 for a table. The pane has 79 usable columns at that width, and a bar chart beside a line needs 93, so the asked row of two was split. The grid of the invisible screen ([ADR-100](ADR-100-the-invisible-screen.md)) already lets a chart among others go down to 35 columns, a scorecard's width; that rule sat behind the `compose` feature and was never used for the pane.

A line was fitted to the pane's width by widening its cards one after another, so three scorecards over 196 columns came to 65, 65 and 64, and a line of two had its middle wherever its cards' own widths put it. Nothing made the edges of one line fall on those of another.

The heading drew its title on the pane's first row, against the window's bar, and wherever the focus chip had no room beside the title, on any pane under about 110 columns, it kept a line empty between the title and the note for a chip that is there only while a value is focused. In half a window the heading took 6 rows, one of them a blank band.

Drawing the whole page smaller, so three scorecards fit in 79 columns, was considered and dropped: text on the pane is never drawn smaller than its size, and a split that does not hold the keyboard is already dimmed by the terminal.

## Decision

- **The floor.** On the pane a chart that stands among other cards may be as narrow as 35 columns where its form's own narrowest width is more. A card alone keeps its form's own widths, and so does the chat's dashboard outside the invisible screen. Two charts take a line from 71 usable columns, three from 107; under that an asked row splits into the fewest lines, as before.
- **A table keeps its width.** A chart short of room drops labels; a table whose columns do not fit side by side is refused ([ADR-168](ADR-168-a-table-shows-a-dozen-rows-sorted-by-the-measure-its-title-names.md)). So a table on the pane is never set narrower than its form's own narrowest, 56 columns, and a table beside a chart shares a line from 92 usable columns.
- **Tracks.** A line of the pane is cut into 12 tracks from 108 usable columns and into 6 below, with one column between cards; a card's columns and the gap after it are its tracks. Thirds, halves and quarters all end on a track, so the cards of a line of three begin where every second card of a line of six would, and a line of two shares its middle with every other line of two.
- **Spans.** Cards that ask for about the same width share their line evenly. A card that asks for far more than the one beside it, such as a twelve-month bar-line beside five bars, spans more tracks, never so many that a neighbour goes under its narrowest width. Where no whole spans fit a line its cards only just fit, the line is filled as before.
- **The asked rows stay.** Tiles does not reorder charts or move one to another row; scorecards go to the top rows as in [ADR-020](ADR-020-dashboards.md).
- **Air above the title.** The heading leaves one row of the pane's cells empty above its title, or the card's top margin where that is more.
- **The note under the title.** The note stands directly under the title's last line, the theme's subtitle gap between them, at every width. The title is in the theme's ink, in the heading's type of [ADR-117](ADR-117-the-house-type-is-inter-medium.md).
- **No line for the chip.** The chip stands at the right of the title's first line where the title keeps three fifths of the width beside the widest chip, as before. Everywhere else, a short title included, the chip stands under the title in the note's place while a value is focused, and the note is drawn again when the focus is cleared.
- **A focus still moves nothing.** The heading is as tall with the chip as without. Where the chip stands under the title and the note is a few pixels shorter than the chip, or there is no note, the heading is as tall as the chip needs.

## Consequences

- In a pane of 83 columns on cells 16 px tall, the seven cards of `fixtures/pane/seven-cards.json` take 90 rows where they took 112, the bar chart and the line side by side, and the heading 4 rows where it took 6.
- A chart beside another in a narrow pane is drawn at 35 to 47 columns, narrower than its form's own least: fewer axis labels, and a title that wraps sooner.
- A line of three over 196 columns is 65, 64 and 65 columns, not 65, 65 and 64.
- Wherever the chip does not stand beside the title, whatever the title's length, the note is not shown while a value is focused, and it is drawn again when the focus is cleared.
- Three scorecards still need 107 columns, so in half a window the third stands alone on its line.
- The pane's page has a baseline picture at 83 columns, `crates/tiles-mcp/tests/golden-plain/pane-seven-cards-83.png`.
