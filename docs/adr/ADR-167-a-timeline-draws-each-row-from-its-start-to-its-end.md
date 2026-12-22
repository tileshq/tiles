# ADR-167: A timeline draws each row from its start to its end, and intent v1 takes a today key

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md)'s key table with `today`
- Date: 2026-12-22
- Decision: A `timeline` form draws one bar per row, in the order sent, from its start to its end on one axis along the bottom, numbers or ISO dates, its length written past its end, with an optional progress fill and a dashed today rule; the row the title names takes the accent or red and every other row is grey, with no colour for a row's state

## Context

The 1 January plan's gap list named the Gantt chart: the jobs of a CI run, or the work to a release, each a span from a start to an end. No form drew one. A dumbbell joins two values per row but sorts its rows by the gap between them and marks each end with a dot, so it reads as a change, not a span of time. A floating bar from `range-bands` has no length written and no place for progress.

The owner's scope for the release keeps status colours out ([ADR-047](ADR-047-context-greys-and-no-red-category.md)'s colour rules): the reference app colours each task by its state (done, late, at risk), which would give red a second meaning beside a bad finding (K2) and the accent to rows the title does not name (K1).

## Decision

**timeline** (`x`, `start`, `end`, optional `progress`) is a form file in `assets/forms/` on a new layout. Sizes the tokens do not carry are named constants in the layout, as the other forms' are.

- **Rows keep the order sent.** A timeline reads down in time, so the row the title names is told by its colour and not moved to the top (M10 governs forms that rank). Each row is one bar; a name sent twice is refused (`send one row per name`), since adding spans together would draw a span that never happened. A row missing its start or end is a gap, as on every form, and a card with no whole row is refused.
- **Numbers or dates.** `start` and `end` take numbers, such as seconds from a run's start, or ISO 8601 dates and times, read by [ADR-164](ADR-164-developer-data-log-scale-time-and-size-units-iso-periods-and-long-series.md)'s parser. Their roles are category roles so a date's text is not mended into a number; the layout refuses text that is neither (`start is neither a number nor an ISO date`) and numbers mixed with dates, naming the row.
- **One axis along the bottom.** Numbers run on a nice domain as a dumbbell's do, from zero when the rows start at or near it, so a CI run's jobs read from the run's start, and their ticks and lengths take `unit` (ADR-164's `s` writes `580 s`). Dates run from the first start to the last end, ticked at the smallest round step (a clock step, a day, two days, a week from a Monday, months) that puts at most seven ticks across the plot, written as ADR-164 writes dates (`22 Dec`, with the year when the span crosses one); a step of days counts from the first day, so a ten-day plan reads 22, 24, 26 December. The axis takes `axis` as its title.
- **The length is written past each bar's end,** as a ranked bar writes its value: regular weight, muted, the named row's in ink. On a date axis it is written in days (`3 days`, `1 day`), or with clock times in its two largest units (`1h 30m`, `9m 40s`). The scale narrows so every length stays on the card. A row that starts and ends together keeps a 2 px bar.
- **Colour follows K1 to K3 alone.** The row the title names takes the accent, or red on a bad finding, and every other bar is grey; with nothing named, every bar takes the accent. No colour stands for a row's state.
- **Progress** is the share done, from 0 to 1. It fills the bar from its start in the row's colour; the rest of the bar is a track. A share outside 0 to 1 is refused, naming the row (`such as 0.4 for 40%`), since a model may send 40 for 40%.
- **today** is a new optional top-level key, a number or an ISO date, sent as `start` and `end` are; one sent the other way is refused. It draws a dashed rule in the lollipop average's quiet grey from just over the first row to under the last, named `today` over the rows, and is in the axis's range. Where the rule would cross a written length it breaks round it. A form other than timeline refuses `today` in one line (`today: form column draws no today rule; drop today, or use timeline`), and on the MCP route the correction pass leaves it out with a note, as it does `axis`.
- Hover text on a bar names its row, start, end, length and the share done.

## Consequences

- `tiles forms`, the MCP tool's form list and its schema grow by one form, to 28, and the schema by `today`; no existing intent changes meaning.
- The form has light and dark goldens in `tests/golden-plain/` for the CI run fixture and for a second fixture with progress and today, a `-worst` and a `-one-row` worst case, rule test M27 in `tests/rules.rs`, a fixture the intent fuzz corpus seeds from, and a check in `verify/cli/features/`. No existing golden changed.
- The worst case holds characters beyond Inter; its macOS baseline in `tests/golden-plain/worst-case-macos/` is drawn on a Mac whose fonts match `worst-case-macos/fonts.txt`, and until then that Mac's test reports it missing.
- The house goldens live in the design repository, whose `scripts/test-house.sh` runs this repository's tests at a pinned public tag; the form's house goldens join it when that tag moves past this change.
- Seconds on a number axis are written as ADR-164 writes them (`580 s`, `3,600 s`); a minute step for its `s` unit, which would write the plan mockup's `9m 40s`, is ADR-164's to take.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-020](ADR-020-dashboards.md), [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-049](ADR-049-worst-case-cards.md), [ADR-164](ADR-164-developer-data-log-scale-time-and-size-units-iso-periods-and-long-series.md), [ADR-066](ADR-066-distribution-forms-and-an-axis-title.md).
