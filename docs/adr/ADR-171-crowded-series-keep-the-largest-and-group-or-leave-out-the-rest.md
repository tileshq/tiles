# ADR-171: Crowded series keep the named and the largest, stacked bars sum the rest as Other and grouped bars and lines leave it out

- Status: Accepted; amends [ADR-020](ADR-020-dashboards.md)'s corrections
- Date: 2026-12-22
- Decision: On the model's route, more series than a stacked, grouped or multi-line card tells apart keep the named series and the largest of the rest; stacked bars sum the others into one series, Other, drawn last, grouped bars and multi-line leave them out, and a note says how many, naming none

## Context

The plan for the 1 January release drew cloud spend by five services as a stacked bar naming Compute. It was refused: "4 series outside the highlight, at most 3 can be told apart". Six lines with nothing named were refused the same way at five. The refusal's own fix says "keep the top 3 and group the rest as Other", work the model must then do by hand and send again, after the person has waited for a card that never came.

The owner's pick for the release (22 December): keep the largest and group the tail as Other, with a note in the result, as slips are corrected today (ADR-020). For lines and grouped bars, the rule is different: they are often rates or averages, whose sum is a figure nobody measured, so a multi-line or grouped-bar chart keeps the named and largest series and leaves the rest out rather than summing them.

## Decision

- **The named and the largest are kept.** On stacked-bar, stacked-100-bar, grouped-bar and multi-line, where the series are more than the form tells apart, `mend` keeps every named series, and on a grouped-bar sent with no highlight the one series its title names (ADR-156), then the largest of the rest by the sum of their values' sizes, as many as the form can then tell apart.
- **Stacked bars sum the rest as Other.** On stacked-bar and stacked-100-bar the parts add up to a measured whole, so every other series' rows become one series, `Other`, one colour going to it. The form sums rows that share a period and series, so Other is the tail's sum in each period and no value is lost from a stack. Other's rows move after the rest so it is drawn last, unless that would change the order the periods first appear in; then the rows stay in data order. A series already named `Other` joins the group.
- **Grouped bars and lines leave the rest out.** Grouped bars set values side by side rather than adding them up, and like lines they are often rates or averages, so a grouped-bar or multi-line chart drops the other series' rows, keeping every kept series' values as sent. A series named `Other` is a series like any other. Where the kept rows would show the periods in another order than sent, the chart is refused as before rather than drawn with its axis reordered.
- **The note says how many and names none.** `Form stacked-bar tells at most 4 series apart, so Tiles kept the named series and the 2 largest besides and summed the other 2 as one series, "Other".` and `Form multi-line tells at most 5 lines apart, so Tiles kept the 5 largest and left out 1 line; lines are not summed, since they may be rates or averages.` A grouped-bar says `series` and `grouped bars are not summed`. Where the series a grouped-bar title names is kept for the accent, a second note says the title names it, as ADR-156's does. A card drawn from fetched rows keeps them on the machine ([ADR-013](ADR-013-data-stays-local.md)).
- **What is not mended is refused as before.** A list of measure columns in `fields.y` (different measures, not parts of one), a highlight naming `Other` on stacked bars, grouped bars and lines whose kept rows would reorder the periods, slope, bump, small multiples and bar-line keep their refusals, and `tiles render`, which corrects nothing, refuses five services as it did.

## Consequences

- No golden changes: no fixture draws more series than its form tells apart.
- In `crates/tiles-engine/tests/rules.rs`, `more_series_than_a_form_tells_apart_group_their_tail_as_other` checks the cloud-spend stacked bar draws after `mend` with Other last and summed, no value lost and the note naming no series, and series that fit are left alone; `crowded_lines_leave_the_rest_out_and_a_titled_bar_is_kept` checks six lines draw five with their own values and the smallest left out, a line named Other is left out like any other, and six grouped bars leave their tail out, summing nothing, while the small series their title names is kept and takes the accent though the title also says "other"; `crowded_series_never_reorder_the_periods` checks rows sorted by series keep the months in the order sent on a stacked bar and leave lines that would reorder them refused. `five_services_in_a_stacked_bar_draw_with_the_tail_as_other_and_said` in `crates/tiles-mcp/src/card/tests.rs` checks the note reaches the model's result.
- Related: [ADR-020](ADR-020-dashboards.md), [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-156](ADR-156-the-mark-the-title-names-takes-the-accent.md).
