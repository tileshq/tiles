# ADR-211: A card takes an asked height in its plot, within its form's limits

- Status: Accepted
- Date: 2026-12-26
- Decision: The engine lays a card out at a height asked of it by growing or shrinking the one measure its form names (a plot's height, the step between rows, a ring), within that form's limits, and the scene says whether the height was met or which limit stopped it; a card asked for no height draws as before

## Context

A card's height comes from its width and its rows ([ADR-016](ADR-016-card-width-and-rows.md)). The only way to make one taller was a least height, which a row of cards uses to end on one line: it leaves the chart as it is and adds empty room under it. Nothing could make a card shorter.

A dashboard whose tiles a person resizes needs more than that. A tile dragged taller should show a taller chart, not a chart over a blank band, and a tile dragged shorter should still be a whole chart. That is engine work that stands apart from the pane: every form has to say what a height changes in it, and how far.

## Decision

- **A height can be asked of a card.** `Align::height` is the tile's height in CSS pixels, margins included, before it is rounded up to whole cells. It lands the way a least height does: on whole pixels at or under it, so a height that is a whole number of cells is drawn at exactly those cells. With none asked the layout is the one it was, to the byte.
- **Each form names one measure that the height changes.** Everything else on the card keeps its size: the title, the legend, the axis labels, the text. No text is scaled.
  - *A plot of a set height* (column, grouped and stacked bars, waterfall, line and area, slope, scatter, bar-line, band-line, histogram, bump, flow): the plot's height, in whole pixels so a plot that starts on a pixel ends on one. The value axis gets its ticks from the new height, as it does from any.
  - *Rows that step* (bar, lollipop, dot plot, bullet, 100% stacked bar, timeline, dumbbell, range bands, box plot, funnel, diverging bar): the step between rows. Marks whose thickness is a share of the step grow with it.
  - *Cells* (calendar heatmap, matrix): the cells' height.
  - *A table*: the height of its rows.
  - *A big number*: the foot of its sparkline's chart; among other cards, the sparkline's height. A shorter chart's line drops its top as far as keeps its highest point clear under a target bar. A number with no sparkline has nothing that changes.
  - *Small multiples*: the height of each panel's plot, the same for all.
  - *A donut*: the ring. Beside its list the taller of the two sets the card's height, so a taller card is one whose ring fills it.
- **Each form has a least and a most.**
  - A plot is drawn from half its own height to four times it. A bump chart's ranks stay 22 px apart at least.
  - Rows stand no closer than the closest the form sets them when it has many (the tokens' row step, or the form's own), and up to four times as far apart as they stand at their own height.
  - A cell is never shorter than a number written in it needs, so a matrix never trades its numbers for a key because it was asked to be short.
  - A table's rows stand no closer than they do, and at most twice as far apart: a table has rows to read, not a plot to fill.
  - A donut's ring is no smaller than the least a donut draws, and grows only into width the card has to spare: beside its list, what the whole names leave. It never moves the list under or beside it.
- **Outside the limits the card is the limit's card, and the scene says so.** `Scene::fit` is `Met`, `Least` (the form draws no shorter; the card is taller than asked) or `Most` (it draws no taller; the card is shorter than asked), and `None` when no height was asked. Every height under a form's least draws one and the same card, and so does every height over its most. A least height still adds room under a card that stopped at its most, as it always has.
- **A height no plot lands on is met with a few pixels of room.** A plot's surroundings can change with its height: one more tick, a different step on the axis, a value's room above. The layout is run again until the chart lands on the height, at most ten times; where two neighbouring plot heights step over it, the card takes the shorter and leaves the difference, a few pixels, under the chart.
- **A height the form cannot draw at is passed over.** If a layout that draws at its own height is refused at another (a note that no longer fits beside its mark), the refused measure bounds the search: from above when it is over the tallest chart drawn under the height, else from below. The search halves the span between it and that chart, or the shortest chart over the height when none is under it, and the card is drawn at the nearest height that draws on that side. A card that stops under a measure it is refused at is `Most`, and one that stops over it is `Least`, though a measure past the refused one may still draw: `Most` there says the search stopped short, not that no taller card exists, and a card asked to be shorter can be `Most` too when the step back up from a chart under the height is refused. Asking for a height never refuses a card that draws without one.
- **Nothing asks yet.** No call key, command or pane control sets a height; this record is the engine half of resizing a tile.

## Consequences

- A card at an asked height is laid out at least twice: once at its own height, to learn what the chart needs around its plot, then at the height asked for. A pane that resizes a tile pays that once per step of the drag.
- A taller card of rows has thicker bars, since a bar is a share of its row. A reader who wanted the same bars with more air between them does not get that.
- The limits are shares of what each form draws today, not sizes a designer chose for each form at each height. A form whose short or tall card reads badly gets its own least or most where it names its measure.
- Some heights carry up to a few pixels of empty room under the chart, as above. The property test bounds it at 8 px.
- Tests: `crates/tiles-engine/tests/height.rs` asks every form's fixture, the gallery's, the developer cases and the worst cases for their least and most, for heights between, under and over them, at four widths, and for a random height on rows mutated at random; it holds a big number's sparkline under its target bar at every shorter height, and a line whose note does not fit at some heights to the nearest that draws, shorter and taller; a unit test in `crates/tiles-engine/src/layout/mod.rs` holds the search to the tallest chart under the height when a step overshoots and the step back is refused; `a_form_of_each_family_matches_its_baselines_at_an_asked_height` in `crates/tiles-engine/tests/golden.rs` holds a short and a tall picture of one form from each family. The baselines of every card drawn at its own height are unchanged.
