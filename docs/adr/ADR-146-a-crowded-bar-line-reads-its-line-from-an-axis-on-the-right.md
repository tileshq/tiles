# ADR-146: A crowded bar-line chart reads its line from an axis on the right

- Status: Accepted; amends [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), whose "no second axis is drawn" now holds only where every value of the line is written
- Date: 2026-12-08
- Decision: Where a bar-line chart's line values do not all fit over their points, the line takes an axis of its own on the right, in its colour, with gridlines across its band; where they all fit, nothing changes

## Context

ADR-143 drew no second axis: every value the line has room for is written over its point, and where the values do not fit side by side, only the named points', the last point's and as many more as fit from the right are written, with hover text for the rest. On a crowded card, such as 24 months or the form's limit of 60 categories, most of the line's points then carry no value and nothing on the card says what they are. A PNG and a terminal card have no hover, so most rates cannot be read at all.

## Decision

- **When.** The line takes an axis on the right exactly when one of its points is left without its value. A card whose line values all fit is drawn as before, pixel for pixel.
- **Ticks.** The ticks read the line's own scale, d3's nice domain of its values, as the left axis reads the columns': spaced as densely as the left axis spaces its own over the columns, never closer than one and a half lines of their type, and never fewer than the two ends of the domain. They are set in the left axis' label type and written with the `line_unit`, in the line's colour, so they read as the line's and not the columns'.
- **Gridlines.** Each tick has a gridline across the line's band, under the line, so a point at the far left reads across to its tick. A gridline breaks where a value is written over it, so it never strikes through one.
- **Room.** The plot gives up the ticks' width on the right, so the ticks never cover a column, a value, the legend or a label. The ticks stand at least 16 px clear of every value written over the line, so the last point's value and the tick beside it never read as one number. The columns' values are then fitted to the narrower plot, as before.
- **Values over the line** stay as ADR-143 places them, over or under their points: the named points', the last point's and as many more as fit from the right and can be told from their neighbours'.

## Consequences

- No golden changes: the bar-line fixture and both worst cases write every line value, so they draw no axis on the right.
- Rule test M22 in `tests/rules.rs` draws 24- and 60-category cards at three widths and reads every point's value back from the ticks on the right, to a twentieth of their span, and checks the ticks keep the line's colour, the left axis' type, the card and clear of every other word and mark.
- Related: [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md).
