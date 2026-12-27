# ADR-219: A dot plot far from zero starts near its values and says so

- Status: Accepted
- Date: 2026-12-27
- Decision: A dot plot keeps its scale at zero unless it has two different values, all above zero, the smallest more than half the largest; then its scale starts near them, and one muted line under its rows says `Scale starts at <n>, not zero`

## Context

A dot plot sets its dots from zero, as bars and stems keep the zero baseline [ADR-010](ADR-010-engine-v0-1.md) gives bars and areas, so a dot's distance along its row reads as its value. That serves amounts. It fails values that all sit far from zero, such as body temperatures of 36.4 to 37.9 °C or ratings of 4.1 to 4.8 out of 5: from zero every dot lands in the last tenth of its row, within about 20 px of the others on a 640 px card, and the differences the card is about cannot be seen.

Before that, a dot plot started its scale near its values on every card. A dot plot draws no value axis, so nothing on the card said where the scale started, and two hours could read as a quarter of four.

Box plots, dumbbells, band lines, range bands, small multiples and timelines already start from zero unless their values sit far from it, by one test: the smallest value at or under half the largest, and none below zero. Each draws a value axis, so its start can be read there.

## Decision

- **When.** A dot plot starts its scale near its values when it has two different values, every value is above zero, and the smallest is more than half the largest. Every other dot plot keeps its scale at zero: one row, rows all alike, rows across zero or below it, and rows whose smallest is at or under half the largest.
- **One test.** That threshold is `scale::from_zero`, the test the six forms above used as copies; they now call it too.
- **The scale.** Near its values, the scale is the values' nice domain, from 36.2 to 38 for the temperatures above, so the lowest dot sits a little way along its track rather than at its start.
- **The line that says so.** One line under the last row reads `Scale starts at 36.2, not zero`: the scale's start on the steps its domain takes, in the measure's unit (`$1.2M`, `250 ms`). It is set as a log scale's line is ([ADR-164](ADR-164-developer-data-log-scale-time-and-size-units-iso-periods-and-long-series.md)): label size, weight 500, muted. It starts where the tracks start, under the point it names, and moves left only as far as the card's text edge needs.
- **All-negative values** keep zero. Their values are written at the zero end, away from their dots, which is its own fault to fix first.

## Consequences

- A dot plot that keeps zero draws as before, to the pixel; a dot plot near its values is the line's 15 px taller.
- The form summary says both scales, so a model still sends amounts to a dot plot and no longer keeps temperatures or ratings from it.
- A board never shares a dot plot's scale, so a card near its values beside one from zero cannot be read as on one scale.
- Tests: `m2_a_dot_plot_far_from_zero_starts_near_its_values`, `m2_a_dot_plot_far_from_zero_says_where_its_scale_starts` and `m2_a_dot_plot_keeps_zero_unless_every_value_sits_well_above_it` in `crates/tiles-engine/tests/rules.rs` (temperatures, ratings and long names at every width a card is drawn; one row, equal rows, rows across and below zero and exactly half; the line's text and place at 432 and 640 px), `a_scale_starts_at_zero_unless_its_values_sit_far_from_it` in `crates/tiles-engine/src/scale.rs`, and the goldens `dot-plot-far` and `dot-plot-far-432`.
