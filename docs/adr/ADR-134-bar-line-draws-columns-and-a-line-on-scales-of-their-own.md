# ADR-134: A bar-line chart draws columns and a line on scales of their own, and intent v1 takes a line unit

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md)'s key table with `line_unit`
- Date: 2026-12-07
- Decision: A `bar-line` form draws one or more column series side by side per category and, in a band of its own above them, a light line of a second measure on its own scale with every value written; intent v1 takes an optional `line_unit` for the line's values

## Context

People asked for a chart of a count and its base as columns with their rate as a line: per month, two columns side by side with their values, and the rate as a light line with its percentages above them. The request was for a chart kind any data can use, not a template for one measure: any number of column series per category, and a line of another measure on a scale of its own, with its own labels.

No form drew it. `grouped-bar` puts every series on one scale, and a rate of 8% beside a base of 4,000 would lie flat on the floor; `multi-line` draws lines only. Intent v1 carries one `unit`, written on the `y` measure, so a count and a percentage on one card could not both be written right.

## Decision

**bar-line** (`x`, `y`, optional `series`, `line`) is a form file in `assets/forms/` on a new layout, so its roles, validation and `tiles forms` text come from one definition (ADR-003). Sizes the tokens do not carry are named constants in the layout, as the other new forms' are, since design pack 1 is pinned and a new token field would refuse it.

- **The columns** are grouped-bar's: side by side per category, one per series, from a zero baseline that negative values hang below, each value written over its column, or under it below zero, when every value fits its column, and a value axis on the left instead when one does not. Without `series`, each category has one column, coloured as a column chart's. A highlight names a category or a series, as on grouped-bar, and the series take the categorical colours, or the accent and the neutrals beside a named one, up to the palette's limit.
- **The line** runs in a band of its own above the columns, a quarter of the plot high, so it never crosses a column or its value. Its scale is d3's nice domain of its own values, as a line chart's, so a small change does not fill the band. It is drawn light, in the muted colour at the thin line width, so the columns lead; a named category's point is larger and takes the accent, or red for a bad finding. Each point's value is written over it in the line's colour, raised where a steep side of the line would run through it; where the values do not fit side by side, the named points', the last point's and as many more as fit from the right are written, and hover text gives the rest.
- **No second axis is drawn.** Every value the line has room for is written over its point, as the column forms write theirs instead of an axis (playbook M1), so ticks would only repeat them.
- **The legend** names each column series, or the `y` column without `series`, and the line by its column, keyed by a short stroke.
- **One line value per category.** A rate cannot be added up, so the line takes the one value its category's rows give: on any one of them, or repeated on several, which must agree. Two different values for one category are refused, naming the row. A row may give only the line's value; it adds no column series.
- Hover text on a column names its category, series, value and the line's value; on a point, its category and the line's value. The form draws no note and takes no `axis`.

**line_unit** is an optional top-level key with `unit`'s values (percent, eur, usd, gbp), written on every value of the `line` measure as `unit` is on `y`. It is read leniently as `unit` is (a sign or a word for a unit is that unit, an empty or unknown one is none, each noted), a percent line given as fractions of 1 is refused as [ADR-048](ADR-048-percent-fractions-refused.md) refuses a percent measure, and a percent line that reaches 1,000 is drawn as a count with a note. A form without a `line` role refuses it in one line (`line_unit: form column draws no line on a scale of its own; ...`), and on the MCP route the correction pass leaves it out with a note, as it does `axis` ([ADR-020](ADR-020-dashboards.md)).

## Consequences

- `tiles forms`, the MCP tool's form list and its schema grow by one form, to 26, and the schema by `line_unit`; no existing intent changes meaning.
- The form has light and dark goldens in `tests/golden-plain/`, a `-worst` and a `-one-row` worst case, rule test M22 in `tests/rules.rs`, a fixture the intent fuzz corpus seeds from, and a check in `verify/cli/features/`. No existing golden changed; the legend's swatch drawing gained the stroke without moving a pixel of any other form.
- In the pane, a legend click hides a column series as on grouped-bar; a hidden series' rows that carry the line's value keep it, so the line stays whole, and the card keeps its own order.
- Both worst cases' characters beyond Inter have macOS baselines in `tests/golden-plain/worst-case-macos/` (`bar-line-worst-dark.png` and `bar-line-one-row-dark.png`), drawn on a Mac whose fonts match `worst-case-macos/fonts.txt`.
- Rows from an Omni topic or a warehouse query come with one column per measure, so this form draws one column series from them until `fields` can name several measures as columns, which follows in its own change.
- The house goldens live in the design repository, whose `scripts/test-house.sh` runs this repository's tests at a pinned public tag; the form's Obsidian, light and dark house goldens join it when that tag moves past this change.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-020](ADR-020-dashboards.md), [ADR-048](ADR-048-percent-fractions-refused.md), [ADR-049](ADR-049-worst-case-cards.md), [ADR-066](ADR-066-distribution-forms-and-an-axis-title.md).
