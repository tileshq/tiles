# ADR-228: A scorecard's change stands behind an arrow for the way it went

- Status: Accepted; amends [ADR-206](ADR-206-a-big-number-under-10-000-is-written-in-full.md)'s written change, `+53 (+4.3%)`, whose leading sign is now an arrow
- Date: 2026-12-28
- Decision: A scorecard among other cards writes its change behind `▲` for a rise or `▼` for a fall, in place of its sign and in the colour of its claim; a change written as nothing takes no arrow

## Context

A scorecard among other cards writes one change under its number, with a sign: `+$13.8K (+3.5%) vs Nov`. The line takes the colour of the card's claim: the accent for good news, the bad colour for bad news, grey for neither.

A review of a live dashboard found three scorecards that read alike. Revenue had risen, customers had risen and churn had fallen, each of them good news, so each change was a short line in the accent. Only a `+` or a `−` told a rise from a fall: one thin character at 12.5 px, the smallest text on the card. Which way a number went is the first thing a person reads off a scorecard, and it was the hardest thing on it to see.

## Decision

- **An arrow in place of the sign.** A rise reads `▲ $13.8K (+3.5%) vs Nov` and a fall `▼ 0.2 pts vs Nov`. The arrow is a filled triangle with one space after it, and the figure behind it has no sign.
- **The arrow says which way, the colour says good or bad.** The arrow is part of the change and takes its colour, which comes from the claim as before. Churn that fell as good news is `▼` in the accent; refunds that rose as bad news are `▲` in the bad colour. The two cues do not depend on each other, and no colour is added.
- **The share in brackets keeps its sign.** `(+3.5%)` and `(−2%)` read as they did. The share is a second figure further along the line, and a bare `(3.5%)` would lean on an arrow that stands before another number.
- **No change, no arrow.** A change written as `0`, `$0 (0%)` or `0 pts` points nowhere. The arrow follows the figure as it is written, not the difference before rounding, so the arrow and the figure never disagree.
- **The arrow is text, set in the bundled Inter.** `▲` (U+25B2) and `▼` (U+25BC) are glyphs of every Inter weight Tiles carries, so they draw the same on every machine and wait for no system font ([ADR-050](ADR-050-macos-system-fonts-behind-inter.md)). As part of the change's text the arrow counts in the width a tile asks for ([ADR-204](ADR-204-on-the-pane-a-dashboard-s-cards-are-tiles-set-by-kind-on-shared-tracks-under-a-title-that-stays-in-view.md)).
- **Only a scorecard's change.** A big number alone writes no change. A waterfall's steps and a diverging bar's values keep their signs, since their bars already show the way.

Not decided here: how well a change reads when a terminal dims the pane it is in, and which row a change is set against.

## Consequences

- A rise and a fall read apart at a glance, by shape and without colour. Good and bad are still told by colour alone, as before.
- Every scorecard among other cards draws differently, on a dashboard in the chat and in the pane alike. A change line is wider by the arrow and its space less the sign, a few pixels, and a tile as narrow as its lines grows with it.
- ADR-206's examples of a change now read `▲ 53 (+4.3%)` and `▼ 2,200`; its rule for the figures is unchanged.
- Tests: `an_arrowed_change_points_the_way_it_went_in_place_of_its_sign` in `crates/tiles-engine/src/format.rs`; `a_scorecards_change_starts_with_an_arrow_for_the_way_it_went` and rule T6's `t6_a_big_number_under_ten_thousand_is_written_in_full` in `crates/tiles-engine/tests/rules.rs`; and the goldens `big-number-fall-good` and `big-number-rise-bad` in each theme.
- Related: [ADR-020](ADR-020-dashboards.md), [ADR-204](ADR-204-on-the-pane-a-dashboard-s-cards-are-tiles-set-by-kind-on-shared-tracks-under-a-title-that-stays-in-view.md), [ADR-206](ADR-206-a-big-number-under-10-000-is-written-in-full.md).
