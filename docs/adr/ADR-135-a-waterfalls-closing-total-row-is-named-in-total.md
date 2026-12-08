# ADR-135: A waterfall's closing total row is named in an optional `total` key

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md) with an optional `total` key
- Date: 2026-12-07
- Decision: An intent may name its waterfall's closing total row in `total`; that row is drawn as the total bar under its own name and Tiles adds no total of its own. Without `total`, every row is a step

## Context

A waterfall reads each row as a signed step and adds a bar named `Total` at the sum. People write a bridge the way they read it, opening value, the changes, then the closing value: `Last month 120,000`, four changes, `This month 153,000`. The engine drew `This month` as one more rising step and then its own total of 306,000, twice the real figure, on a card that otherwise looked right.

The engine cannot tell a closing row from a step by its value. A last row equal to the sum of the rows before it is often a step by chance (`Q1 +1, Q2 +2, Q3 +3`), and a closing row from figures rounded on their own often misses the sum (`8.2, 1.1, 0.6, -0.2, -0.5` closing on `9.3`). Only the person, or the model writing for them, knows which they meant.

## Decision

- **`total` names the closing row.** An optional top-level key holding the x value of the waterfall's last row when that row is the closing total, exactly as it appears in the data. A number names the row whose number it is, as a highlight value does (`"total": 2024`). The engine draws that row as the total: a bar from zero in the total's colour, the row's value written unsigned, the row's own name under it, and the row's own tooltip. No `Total` bar is added.
- **The total is the figure written.** The bar stands at the row's own value, even where it differs from the changes' sum, so a rounded closing row is drawn once and never doubled. Where the steps miss it by more than the figures' rounding (half a unit in the last decimal place of the most precise figure written, for each figure on the card; a figure that happens to be whole, such as `8.0`, does not widen it), the card still draws and the result carries a note: `The steps end at 115, but the total row "Closing" says 150; Tiles drew the total as written.` Six figures rounded to 0.1 may miss by 0.1, so `9.3` against a sum of `9.2` draws without a note.
- **Without `total`, every row is a step,** and the engine adds the `Total` bar as before, whatever the values add up to. The engine never guesses from the values.
- **`total` must name the last row.** A `total` that names a row other than the last one holding a number, or no row, is refused with a one-line fix: a closing total drawn anywhere else would leave the steps adding up to a figure the card does not show.
- **Other forms draw no closing total.** They refuse `total`, and the MCP route leaves it out with a note, as it does `axis` (ADR-020).
- **A highlight that names the closing row** colours the total bar as named, as a named step is coloured.
- **The model is told.** The schema describes `total`, the waterfall's form summary says it takes one, and its `y` role says the last row may be the closing total named in `total`.

## Consequences

- No golden changes: no fixture, gallery or worst-case waterfall names a `total`.
- An intent that writes a closing row but leaves out `total` still draws it as a step and adds a Total; the tool description is what keeps models from doing so.
- Where the rows before such a last row sum to it within half a unit in the last decimal place of the most precise figure written (once, not for each figure, so `Q1 3, Q2 -1, Q3 2, Q4 5` gets no note), the MCP result carries a note: `The last row "This month" equals the sum of the rows before it, so Tiles drew it as a step; if it is the closing total, send the chart again with total "This month".` The card is drawn unchanged; steps that sum by chance get the note too. `a_last_row_the_rows_before_sum_to_is_noted_without_total` checks it.
- `a_waterfalls_closing_total_row_is_its_total_not_another_step` in `crates/tiles-engine/tests/rules.rs` checks a named closing row, a highlight that names it, a rounded closing row drawn once, and steps that sum by chance staying steps without `total`; `a_closing_total_must_name_a_waterfalls_last_row` checks the refusals and another form leaving `total` out. `a_closing_total_the_steps_miss_is_noted` checks the note for a bridge that does not add up, and its absence within rounding.
- Related: [ADR-010](ADR-010-engine-v0-1.md), which ships the waterfall form; [ADR-066](ADR-066-distribution-forms-and-an-axis-title.md), whose `axis` key `total` follows.
