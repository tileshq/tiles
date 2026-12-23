# ADR-169: A flow draws two to four stages of grey ribbons, the named flow in the accent and every node with its count and share

- Status: Accepted
- Date: 2026-12-22
- Decision: A new `flow` form (a Sankey) draws two to four stages of grey node bars joined by track-grey ribbons on one scale, the flow the highlight names in the accent or red, each node written with its count and its share of the first stage, and every node at least a label block tall so a small node's label sits beside it

## Context

A model asked for a Sankey today gets the list of forms. The plan for 1 January adds one, from mockup 15: CI runs that pass first, fail first, then pass on retry or stay red. A Sankey reads badly when its ribbons are coloured by node, when labels of small nodes pile on each other, and when flows loop or skip a stage. The engine had no curved filled shape until the filled path of the same release.

## Decision

- **Rows.** One row per flow: `x` is the node it leaves, `to` the node it reaches, `y` how many went that way, and an optional `label` names the flow itself. Rows for the same pair are summed. A node nothing enters starts the first stage; every other node sits one stage after the furthest node that feeds it.
- **Refused.** A count below zero, a flow from a node to itself, a loop, a flow that skips a stage, more than four stages, and more than eight nodes in one stage ("group the smaller flows as Other"), each with a one-line fix.
- **Scale.** Every node bar and ribbon is as tall as its count on one scale for the whole card, set so the busiest stage fills the plot. A node's count is what enters it, or what leaves a node nothing enters. Ribbons stack within the nodes they leave and reach, in the order of the nodes at their other ends, and ease in and out of the horizontal with the filled path's curves.
- **Colour (K1, K2).** Ribbons are track grey and nodes grey. A highlight names a flow by its `label`, or by both of its nodes; that ribbon takes the accent, or red for a bad finding. A highlight that names one node colours that node's bar and count. With no highlight the node bars take the accent and the ribbons stay grey. The named flow's count, and its label, is written on its ribbon in whichever of the card colour and ink reads more against it, where it fits clear of the node labels and their patches.
- **Labels.** Each node is written as its name over its count and share of the first stage (`930 · 75%`, `<1%` and `>99%` where a share only rounds to an end, as M12's do). The first stage's labels sit right of their bars and the last stage's right of its bars in a gutter. Every middle stage, in any flow, follows one rule, placed in stage order: it writes on the side of its bars where no named flow runs, right of them where a named flow reaches it (also when one leaves it too, since the gap before the next stage is then its own) and left where a named flow only leaves it; beside no named flow it writes left where every name, count and share then fits whole, and otherwise right, into the gap before the next stage. Counts and shares are cut only where the side this rule picks has no room for them. Each node takes a slot at least one label block tall, so a stage of small nodes spreads out and the plot grows until every label centres on its own node; labels are then also pushed apart in order as a last guard, so no two touch. Names too long for their room keep their start with an ellipsis; where a count and share do not fit, every count of a thousand or more takes the headline's compact form (`1.24K`) while a smaller count keeps its full form (`930`, as the title writes `212`); a stage whose counts and shares still miss their room writes its counts alone, and a name or count that misses its room even so is left to the node's hover, so no line runs into another stage's text or bars at any card width. A label line that would cross the named ribbon sits on a patch of card colour.
- **Hover.** Each node bar carries its count and share; each ribbon carries its row through an undrawn target at its middle.

## Consequences

- `tiles forms`, the MCP tool's form list and its schema grow by one form, to 31; no existing intent changes meaning.
- The form has light and dark goldens in `tests/golden-plain/`, a `flow-worst` case with eight nodes in one stage, seven of them a sliver or nothing, and a `flow-one-row` case, rule M25 in `tests/rules.rs`, a fixture the intent fuzz corpus seeds from, and a check in `verify/cli/features/`. No existing golden changed.
- Ribbons thinner than a pixel draw as nothing, while their nodes still show at two pixels with their counts.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-049](ADR-049-worst-case-cards.md), [ADR-067](ADR-067-funnel-diverging-bump-and-heatmap-forms.md).
