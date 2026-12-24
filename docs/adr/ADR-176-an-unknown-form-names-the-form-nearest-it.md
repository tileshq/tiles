# ADR-176: An unknown form is refused with the form nearest it

- Status: Accepted; amends [ADR-003](ADR-003-chart-intent.md)'s refusal of an unknown form
- Date: 2026-12-22
- Decision: A form name Tiles does not have is refused with the one form nearest it and what that form draws, or the form the name spells another way; a name near no form is refused with the list of forms, as before

## Context

The plan for the 1 January release asked for `pie`, `heatmap`, `sankey`, `gantt`, `treemap` and `table`, kinds a model reaches for. `table` is a form ([ADR-168](ADR-168-a-table-shows-a-dozen-rows-sorted-by-the-measure-its-title-names.md)); each of the others was refused with the list of all forms and no word on which is closest, so the model guessed again. The owner's pick for the release (22 December): name the nearest form instead of the whole list.

## Decision

- **An unknown form names the form nearest it.** The refusal's fix names one form and what it draws: `form: "pie" is not a form; use donut, the nearest form: it splits a whole into two to five parts`. The list: pie, doughnut and ring to donut ([ADR-172](ADR-172-a-donut-draws-two-to-five-parts-round-their-total.md)); heatmap and heat-map to calendar-heatmap; cohort to matrix ([ADR-166](ADR-166-a-matrix-writes-every-cell-on-the-heatmap-layout.md)); sankey and alluvial to flow; gantt to timeline (ADR-167); treemap and tree-map to bar; violin to box-plot; bubble to scatter; kpi, number, metric and stat to big-number; sparkline to line.
- **A respelling is told the form it spells.** Case, spaces, underscores, a trailing `chart`, `graph` or `plot` (with or without a hyphen, singular or plural) and a plural `s` are set aside: `Stacked_Bar`, `line chart`, `bars`, `Bar charts` and `scatterplot` are told the form they spell, as in `use stacked-bar, the form that name spells`. A form whose own name ends in the word, such as `box-plot`, is found first, with the hyphen put back: `boxplot` is told `box-plot`.
- **A new form takes its kind off the list.** A kind that becomes a form of its own is found by its name before the list is read, so its entry is dead; a test fails until the new form's change removes it. A listed form missing from the build is skipped. A name in neither is refused with the list of forms, as before.

## Consequences

- `an_unknown_form_is_refused_with_the_nearest_form` in `crates/tiles-engine/tests/rules.rs` checks each name above and the respellings, each refusal's whole line; `intent_rules_refuse_with_one_line_naming_the_fix` checks a name near no form still gets the list.
- `every_nearest_form_is_embedded_and_no_listed_kind_is_a_form` in `crates/tiles-engine/src/forms.rs` checks each target is an embedded form and no listed kind is one; `a_nearest_form_missing_from_the_build_is_skipped` checks a kind whose form is not loaded falls back to the list.
- The MCP and render verify pages expect the nearest form for `pie`.
- Related: [ADR-003](ADR-003-chart-intent.md).
