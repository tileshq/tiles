# ADR-223: A scorecard's change may be set against its first row

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md) with an optional `against` key, and [ADR-020](ADR-020-dashboards.md)'s scorecard, whose change was always against the row before the last
- Date: 2026-12-28
- Decision: An optional `against` key, with `"first"` as its one value, sets a scorecard's change against its first row instead of the row before the last; only a big number takes it, and a call without it draws as before

## Context

A scorecard among other cards writes one change under its number: the last row less the row before it, as `+$13.8K (+3.5%) vs Nov`. An intent had no key that reached it.

A dashboard was asked for the change over a quarter: monthly recurring revenue from $368K in September to $412K in December, which is +$44K or +12%. The model sent the four months and wrote in the dashboard's note that the scorecards compare September with December. Every scorecard read `vs Nov`, and the revenue card read `+$13.8K (+3.5%)`. The model had no way to ask for the change the person wanted, so the card answered another question and the note beside it was untrue.

## Decision

- **`against` is an optional key of the intent, and `"first"` is its one value.** With it, a scorecard's change is the last row less the first row that holds a number. It is written as the change was before: the signed change, its share of the row it is against, and that row's period, `+$44K (+12%) vs Sep`. A percentage changes in points, `−0.5 pts vs Sep`. A card with no period column writes `vs the first row`.
- **Without the key nothing changes.** The change is against the row before the last, `vs Nov`, or `vs the previous row` with no period column. Every call and saved intent written before the key draws as it did.
- **The rows sent are the span.** The sparkline and the change cover the same rows, so a model asked for the change over a quarter sends that quarter's rows and `"against": "first"`. With two rows the first row is the row before the last, and the key changes nothing.
- **Only a big number takes it.** Another form refuses it with `against: form column draws no change against a row; drop against, or use big-number`, and the MCP route leaves it out with a note, as it does `quadrants` ([ADR-177](ADR-177-a-scatter-takes-a-size-and-named-quadrants.md)).
- **A big number alone draws as before.** It writes no change, with the key or without. It takes the key all the same, since the same intent is a scorecard as soon as it is sent among other cards.
- **Other words are read, not refused.** `first row`, `the first row` and `start` are read as `first`, and `previous`, `previous row`, `the previous row`, `prev`, `none` and an empty text as the row before the last, each with a note. Any other value is left out with a note that names `first`, and the card then says what its change is against, `vs Nov`, so no number on it is wrong ([ADR-020](ADR-020-dashboards.md)).
- **The key is `against`.** It reads as the card's own `vs`. `compare` and `change` are claim kinds already, and one word should not mean two things in one call.

Not decided here: naming any other row by its period, which can be added later as further values of the same key, and an arrow before the change.

## Consequences

- Asked for the change over a quarter, a scorecard can say `+$44K (+12%) vs Sep`, and a dashboard's note about what its scorecards compare can be true.
- A change against the first row depends on which rows are sent: twelve months with `"against": "first"` is the change over the year. The schema, the form's summary and the session text each say to send the span's rows.
- A Tiles from before the key reads a call that carries it as it reads any key it does not take: it leaves the key out, says so in the result, and draws the change against the row before the last.
- The intent schema describes `against` and names `big-number` as the form that takes it; Pi's schema lets it be any value, since Tiles reads or leaves out each ([ADR-102](ADR-102-pi-s-schema-refuses-nothing-the-server-takes.md)). The big-number form's summary, which `tiles forms` and the chart tool's description print, names the key, and the session text says when to send it.
- Tests: `the_row_a_change_is_against_is_read_from_its_words` in `crates/tiles-intent/src/tests.rs`; `a_scorecard_change_is_against_the_row_before_when_nothing_is_said`, `a_scorecard_change_is_against_its_first_row_when_asked` and `only_a_big_number_takes_against` in `crates/tiles-engine/tests/rules.rs`; and the golden `big-number-against-first` in each theme.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-020](ADR-020-dashboards.md), [ADR-204](ADR-204-on-the-pane-a-dashboard-s-cards-are-tiles-set-by-kind-on-shared-tracks-under-a-title-that-stays-in-view.md), [ADR-206](ADR-206-a-big-number-under-10-000-is-written-in-full.md).
