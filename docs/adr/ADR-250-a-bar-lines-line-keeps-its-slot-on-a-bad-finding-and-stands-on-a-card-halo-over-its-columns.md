# ADR-250: A bar-line's line keeps its slot on a bad finding and stands on a card halo over its columns

- Status: Accepted; amends [ADR-240](ADR-240-every-series-and-every-bar-takes-its-own-category-colour.md)'s "A bar-line's line", which drew a line the highlight names red on a bad finding
- Date: 2027-01-01
- Decision: A bar-line's line and its dots keep the line's categorical slot on every finding, a bad one too; a bad finding that names the line writes its change in a red chip beside the subtitle instead; and wherever the line or a dot crosses a column a halo in the card's colour, 1.5 px wide, parts it from the column

## Context

[ADR-240](ADR-240-every-series-and-every-bar-takes-its-own-category-colour.md) gives a bar-line's line a categorical slot of its own, apart in hue from every column, but draws a line the highlight names red on a bad finding. The owner saw a bad-finding bar-line in a before/after: the red line broke up where it crossed the ocean columns, since red and the column colour stand close in lightness, and the line read as pieces rather than one measure. The proposed fix kept the line in its apricot slot with a card-colour halo, and the owner chose it.

A line over a filled column has its edge against the column, not the card, so even a line in its own slot reads at line-against-column contrast there, which is lower than line-against-card contrast in every theme.

## Decision

- **The line's colour.** A bar-line's line and its dots take the line's categorical slot (ADR-240) on every finding: good, neutral or bad, named or not. A named line is still drawn at the named width. A dot the highlight names by its category still takes the named colour, the accent or red on a bad finding, as its column and values do.
- **The change chip.** On a bad finding whose highlight names the line, the bad reading moves from the line's colour into a chip beside the subtitle: the line's change from its first reading to its last, signed, in points for a percent line (`+3.0 pts`) and in the line's own format otherwise, then what it is against (`vs Jan`, a period written short as the axis writes it). It is written in red, at the subtitle's size in a heavier weight, on the subtitle's last line where it fits there, else on a line of its own above the legend, which then moves down by that line. It stands on a plate of red at the largest of a few faint opacities, at most 16%, that keeps the red text at the 4.5:1 text floor on the plate in every theme the build carries, or on none where no opacity does. The line's own values keep the line's text colour, the last one too. A good or neutral finding, and a bad one that names a category rather than the line, write no chip. The chip follows the finding the call sent: a value focused on the pane neither takes it away nor moves the legend or the plot ([ADR-078](ADR-078-a-focus-moves-nothing.md)).
- **The halo.** Where the line or one of its dots crosses a column, a patch in the card's colour lies under it, reaching 1.5 px past the line's edge and 1.5 px past each dot, and no further than the column: the line's edge then reads at line-against-card contrast. Off the columns the card draws as it did; a gridline runs up to the line's own edge. The halo is cut to each column's box, so it never covers a gridline, a value or another column. It enters with the line.

## Consequences

- A bad finding no longer shows in the line's colour; the title and the change chip say it, and a named category's column, dot and values stay red.
- Red stands only 4.7:1 on the plain dark card, so there the plate is very faint: a plate any stronger would bring the red text under the text floor.
- Every bar-line golden whose line or dots cross a column changes on purpose.
- `crates/tiles-engine/tests/rules.rs` checks both: `adr240_a_bar_line_keeps_its_line_slot_and_its_column_colours_when_the_line_is_named` (the bad finding's line and dots keep slot 3), `a_bad_bar_line_carries_its_change_in_a_red_chip_beside_its_subtitle` (the chip's text, colour, place and plate, and no chip on a good finding or a named month), `a_focus_keeps_a_bad_bar_lines_change_chip_and_its_plot_in_place` (a focus keeps the chip's text and place and the plot's) and `a_bar_lines_line_and_dots_wear_a_card_halo_over_its_columns_only` (on the drawn pixels: card colour 0.55 to 1.05 px past the line and the dots over a column, the column's colour 2.45 to 2.95 px past the line, and gridlines off the columns untouched up to the line's edge).
- Related: [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), [ADR-156](ADR-156-the-mark-the-title-names-takes-the-accent.md), [ADR-240](ADR-240-every-series-and-every-bar-takes-its-own-category-colour.md).
