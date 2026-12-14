# ADR-156: The mark the title names takes the accent, read from the title when no highlight is sent

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md)'s `highlight` key, [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md)'s bar-line highlight, and [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md)'s line in a series colour of its own where the highlight names the line
- Date: 2026-12-14
- Decision: A multi-series card sent with no highlight highlights the series, or on bar-line the line, that its title names first, and says so; a bar-line highlight may name the line, which then takes the accent beside grey columns; a dumbbell's faded rows keep a faded accent on their second dot

## Context

A design review drew every card type and found the accent on the wrong mark in three forms, so the subject the title names was drawn grey (K1, M10):

- **grouped-bar**, "Every region but South closed more deals in 2026", sent with no highlight: the series take the categorical order, whose first colour is the accent, so 2025 took the accent and 2026, the year the title is about, was grey.
- **bar-line**, "Trial rate passed 10% in June as trials grew faster than visits": the same rule accented the Trials columns, slivers under the Visitors columns, while the trial rate the title leads with was a thin muted line. A highlight could not name the line at all. ADR-159 has since drawn the line over the columns in a series colour of its own, but that colour is still not the accent, and the columns beside it keep their categorical colours.
- **dumbbell**, "Routing got faster in every queue, most in Billing", highlighting Billing: the other rows faded both dots to the same grey, so they no longer showed which way each queue moved, though the title says every queue got faster.

The rule that picked the accented series was the categorical order: with nothing named, the first series takes the first categorical colour, which is the accent. A model that leaves `highlight` out of a multi-series card is not asking for its first series to lead, and ADR-003 already defines `highlight` as "the values the title names".

ADR-003 moved the bad tone off a regular expression over the title's words, because a word list guesses at meaning. Naming a series is not a guess at meaning: the title either holds the series' own label or the line's own column name, or it does not.

## Decision

- **The title's subject is read when no highlight is sent.** On a form with series (and on bar-line, its line), if the intent sends no highlight, the engine looks for each series' label and the line's column name in the title, as a whole word with case ignored. The one the title names first takes the highlight, and the longer one wins where two start together. Where the title names none, the series keep the categorical order (K6). The card's notes say what was read ("The title names "2026", so Tiles highlighted it."), on the model's route through `mend` and on `tiles render` through `read_notes`. Naming it is skipped where it would leave two series drawn alike, so this never turns a card that draws into a refusal.
- **A bar-line highlight may name the line.** A highlight equal to the `line` column's name highlights the line. A named line takes the accent, or red for a bad finding, at the named line width, still drawn over the columns on ADR-159's right-hand axis from zero, and every clearance its values and the column values keep from it is taken from that width; its points, its values and its axis' ticks take its colour, and the legend keys it so. The column series beside it take the neutrals in place of their categorical colours, as series beside a named series do, so they stay told apart without competing with it, and their values stay muted. Validation counts the named line as the accent, not as a series colour, so beside it a bar-line tells as many measures apart as there are neutrals. An unnamed line keeps the series colour of its own ADR-159 gives it, and the card draws as ADR-159 draws it.
- **A dumbbell's faded rows keep their direction.** When a finding that is not bad names rows, the named rows lead as before, and every other row's second dot keeps the accent at 45% opacity over the card instead of turning the first dot's grey. Each row still reads from its grey first value to its second.

## Consequences

- The grouped-bar fixture's 2026 bars now take the accent and 2025 the first neutral. The bar-line fixture's line takes the accent, firm, over neutral columns. The dumbbell fixture's and its worst case's unnamed rows show a faded accent second dot. Their light and dark goldens change; no other golden does.
- Rule tests for each form check that the title's subject takes the accent and the other marks do not, in light and dark. The tests that need a card with nothing named now also give it a title that names no mark.
- A title that happens to name a series it is not about, such as "Unlike 2025, every region grew", accents that series. The note tells the model, which can send a highlight to choose another.
- The schema's `highlight` description says that a missing highlight is read from the title and that a bar-line highlight may name the line.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-020](ADR-020-dashboards.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md).
