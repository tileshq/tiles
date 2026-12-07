# ADR-127: A waterfall's last row that is the sum of the rows before it is drawn as its total

- Status: Accepted
- Date: 2026-12-07
- Decision: When a waterfall's last row equals the sum of the rows before it, and at least two rows come before it, the engine draws that row as the total bar under the row's own name and adds no total of its own

## Context

A waterfall reads each row as a signed step and adds a bar named `Total` at the sum. People write a bridge the way they read it, opening value, the changes, then the closing value: `Last month 120,000`, four changes, `This month 153,000`. The engine drew `This month` as one more rising step and then its own total of 306,000, twice the real figure, on a card that otherwise looked right.

## Decision

- **A closing row is the total.** When the last row's value equals the sum of the rows before it, to within a billionth of the largest value, and at least two rows come before it (a start and one change), the engine draws it as the total: a bar from zero in the total's colour, the row's value written unsigned, the row's own name under it, and the row's own tooltip. No `Total` bar is added.
- **Two rows stay two steps.** With one row before it, a last row equal to it is a second step of the same size, so `+5, +5` still draws a total of 10.
- **Every other last row is a step,** and the engine adds the `Total` bar as before. A closing row that is not the sum of the changes before it is still drawn as a step: the engine does not guess which of the person's figures is wrong.
- **A highlight that names the closing row** colours the total bar as named, as a named step is coloured.

## Consequences

- No golden changes: no fixture, gallery or worst-case waterfall ends on a row that sums the rows before it.
- Steps whose last value happens to equal the sum of all the others, such as `10, 20, 30`, read as a bridge to a total of 30 rather than steps to 60. A sum that matches to a billionth is far more often a closing row than a coincidence, and the bar is named by its row, so the card still says what it shows.
- `a_waterfalls_closing_total_row_is_its_total_not_another_step` in `crates/tiles-engine/tests/rules.rs` checks the closing row, a highlight that names it, a last row off the sum, and two equal rows.
- Related: [ADR-010](ADR-010-engine-v0-1.md), which ships the waterfall form.
