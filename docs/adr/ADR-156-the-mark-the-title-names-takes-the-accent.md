# ADR-156: The mark the title names takes the accent, read from the title when no highlight is sent

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md)'s `highlight` key and [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md)'s light line
- Date: 2026-12-14
- Decision: A grouped-bar or bar-line card sent with no highlight highlights the line its title names, or else the one series its title names, and says so; a title naming several series infers nothing; a bar-line highlight may name the line, which then takes the accent beside grey columns; a dumbbell's faded rows keep a faded accent on their second dot

## Context

A design review drew every card type and found the accent on the wrong mark in three forms, so the subject the title names was drawn grey (K1, M10):

- **grouped-bar**, "Every region but South closed more deals in 2026", sent with no highlight: the series take the categorical order, whose first colour is the accent, so 2025 took the accent and 2026, the year the title is about, was grey.
- **bar-line**, "Trial rate passed 10% in June as trials grew faster than visits": the same rule accented the Trials columns, slivers under the Visitors columns, while the trial rate the title leads with was a thin muted line. A highlight could not name the line at all.
- **dumbbell**, "Routing got faster in every queue, most in Billing", highlighting Billing: the other rows faded both dots to the same grey, so they no longer showed which way each queue moved, though the title says every queue got faster.

The rule that picked the accented series was the categorical order: with nothing named, the first series takes the first categorical colour, which is the accent. A model that leaves `highlight` out of a multi-series card is not asking for its first series to lead, and ADR-003 already defines `highlight` as "the values the title names".

ADR-003 moved the bad tone off a regular expression over the title's words, because a word list guesses at meaning. Naming a series is not a guess at meaning: the title either holds the series' own label or the line's own column name, or it does not.

## Decision

- **The title's subject is read when no highlight is sent, on grouped-bar and bar-line only.** If a grouped-bar or bar-line intent sends no highlight, the engine looks for each series' label and, on bar-line, the line's column name in the title, as a whole word with case ignored, except that a label of one or two characters ("A", "US") must appear as written, so the article "a" or the pronoun "us" names no series. Tiles never guesses between series: on bar-line, a line the title names takes the highlight whatever series it names too (the line is the second measure the title leads with, the columns its context); otherwise a series takes it only when it is the one series the title names. Where the title names no series, or two or more and not the line ("Deals rose from 2025 to 2026"), nothing is read: the series keep the categorical order (K6) and no note is written. Every other form with series (stacked, 100% stacked, slope, bump, small multiples, multi-line) reads nothing from its title and draws as before. The card's notes say what was read ("The title names "2026", so Tiles highlighted it."), on the model's route through `mend` and on `tiles render` through `read_notes`. Naming it is skipped where it would leave two series drawn alike, so this never turns a card that draws into a refusal.
- **A bar-line highlight may name the line.** A highlight equal to the `line` column's name highlights the line. A named line takes the accent, or red for a bad finding, at the named line width; its points and values take its colour, and the legend keys it so. The column series beside it take the neutrals, as series beside a named series do, so they stay told apart without competing with it. An unnamed line stays light, as ADR-143 draws it.
- **A dumbbell's faded rows keep their direction.** When a finding that is not bad names rows, the named rows lead as before, and every other row's second dot keeps the accent at 45% opacity over the card instead of turning the first dot's grey. Each row still reads from its grey first value to its second.

## Consequences

- The grouped-bar fixture's 2026 bars now take the accent and 2025 the first neutral. The region its title names as the exception, South, is still unmarked: South is a category, not a series, and marking a named exception inside an accented series is a separate design decision. The bar-line fixture's line takes the accent, firm, over neutral columns. The dumbbell fixture's and its worst case's unnamed rows show a faded accent second dot. Their light and dark goldens change; no other golden does.
- Rule tests for each form check that the title's subject takes the accent and the other marks do not, in light and dark; others check that a grouped-bar title naming two series, and a stacked-bar title naming one, read nothing. The tests that need a card with nothing named now also give it a title that names no mark.
- A title that names two series, such as "Unlike 2025, every region closed more deals in 2026" or "Deals rose from 2025 to 2026 in every region", reads nothing, since the order the title names them in does not say which it is about. A title that names one series only to set it aside still accents that series; the note tells the model, which can send a highlight to choose another.
- The schema's `highlight` description says that a missing highlight is read from the title and that a bar-line highlight may name the line.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-020](ADR-020-dashboards.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md).
