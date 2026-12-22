# ADR-175: A waterfall reads its opening value plainly and draws its falls in a tint of the accent

- Status: Accepted; amends [ADR-135](ADR-135-a-waterfall-draws-its-closing-total-row-once.md)'s bridge
- Date: 2026-12-22
- Decision: A waterfall whose last row is its closing total writes its first row's figure unsigned, the row otherwise a step; every waterfall draws its falls in a lighter tint of the accent, at least 3:1 on the card, red only on a bad claim

## Context

The plan for the 1 January release drew a bundle-size waterfall written as a bridge, opening size, four changes, closing size, as the model writes one (ADR-135). Its opening value read `+1,840`, a rise of 1,840 KB from nothing, in the rise's colour. And every waterfall drew every fall in red, whatever the claim, so a bundle that shrank, or churn that expansion more than covered, read as a bad finding, against K2's "red means nothing else".

The owner's pick for the release (22 December): the opening value read plainly, decreases in a lighter accent tint, red only on a bad claim.

## Decision

- **The first row before a closing total is written unsigned.** When the last row is drawn as the closing total, named in `total` or read from the values (ADR-135), and at least two rows come before it, the first row's figure is written unsigned (`1,840`, `412`), and the row otherwise stays a step: the rise's accent, the fall's tint or red, grey or the named colour under a highlight, as any other step takes. A bridge's opening level and a first change from zero draw the same bar, from zero to the figure, and nothing tells them apart: the rows before a closing total add up to it either way, and `total` names a closing row whether or not a level opens the chart. So only the sign goes, which is wrong for neither: a bridge's `1,840` no longer reads as a rise from nothing, and a first movement such as New `412` still reads as a rise by its colour. A waterfall with no closing row is steps from zero, and its first step keeps its sign.
- **Falls take a lighter tint of the accent.** With nothing named, rises take the accent and falls the accent moved 45% of the way to the card, as `bad_soft` is red's, so they read as the same quantity going the other way at less weight. Where 45% would leave the tint under 3:1 against the card, the floor for a mark that must be seen (WCAG 1.4.11), it moves only as far as keeps 3:1. Each fall's figure is written in the accent itself. On a bad claim the falls are red as before. A named step takes the accent, or red on a bad claim, whichever way it moves (K1, K2). On the dark themes the tint sits nearer the card, so it is darker there and paler on the light ones.

## Consequences

- The waterfall fixture's falls, Contraction and Churn, and its worst case's falls draw in the tint, not red: the fixture's light and dark goldens and the worst case's golden change, and no other golden here does. No fixture or worst case is a bridge. The design repository's own waterfall goldens change as well, and the 3:1 check on its themes runs there when its pinned version moves past this change (ADR-143).
- Rule tests: `a_waterfall_reads_its_opening_value_plainly_and_tints_its_falls` checks the bundle bridge with its total named and read in each tone, the ARR movements to a closing row named and read, and steps with no closing row; `a_waterfalls_named_step_alone_takes_the_accent` checks a named step on the model's route; `a_waterfalls_fall_tint_keeps_three_to_one_on_the_card_in_every_theme` checks the floor, and that the tint sits nearer the card than the accent, in every theme the build carries. The bridge tests of ADR-135 now expect an unsigned first figure on a step's colour.
- The waterfall's form summary, which the model reads, says falls are a lighter tint of the accent, red only on a bad claim; what it says of `total` is unchanged.
- Related: [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-135](ADR-135-a-waterfall-draws-its-closing-total-row-once.md).
