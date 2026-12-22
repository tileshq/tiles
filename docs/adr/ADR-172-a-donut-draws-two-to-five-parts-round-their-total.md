# ADR-172: A donut draws two to five parts round their total, with each part's amount and share beside it

- Status: Accepted
- Date: 2026-12-22
- Decision: A new form, `donut`, draws two to five parts of a whole as one ring, largest first and clockwise from twelve o'clock, the named part in the accent (red for a bad finding) and the rest in the ordered context greys, or every part in the categorical order when none is named; the total sits in the hole, and beside the ring a list gives each part's swatch, name, amount and share; a sixth part is refused with the fix to keep the four largest and group the rest as Other

## Context

"Spend by service" and "traffic by source" are asked for as a pie or a donut. Tiles had none: the nearest, `stacked-100-bar`, draws one bar per category stacked to 100% (playbook M12), which for a single whole reads as one long bar with its shares cut short inside it. A ring with its total in the centre answers "how big is the whole, and how much of it is this part" in one look, but only for a few parts: past five, the small arcs cannot be compared or labelled. The owner chose a donut for the 1 January release with at most five parts and the total in the centre.

## Decision

- **A new layout, `donut`, with roles `x` (the part) and `y` (its amount).** Rows that repeat a part add up. Parts run largest first, ties in the order sent, clockwise from twelve o'clock, so the ring and the list read in the same order. M12 still governs the share bar; the donut gets its own rule, M28.
- **Two to five parts, or refused.** Fewer than two parts is no split (the fix names `big-number`); more than five is refused with "keep the 4 largest and group the rest as Other". A negative amount (fix: `diverging-bar`) and parts that add up to zero are refused too. A highlight may name one part; two named parts are refused, and the correction pass keeps the first and says so.
- **The named part takes the accent and the rest the context greys.** ADR-047 gives stacks and groups the theme's `neutrals`, but the plain themes carry three, one short of the four parts beside a named one. The four `context` greys are the ones tested to tell four marks apart: each at least 3:1 on the card and 8 apart in CIEDE2000 with normal vision and each colour blindness, loudest first, so the part beside the named one is the loudest grey. The named part leads by hue (the greys carry chroma under 10) and by its row's heavier name and share. With nothing named, the parts take the categorical order (K6), as several series do.
- **Seams and slivers.** Parts are split by a 1.5 px seam of card colour, as the share bar's segments are. A part above zero keeps at least 2 px of arc along the hole's edge past its seams, taken from the other parts in proportion to their size, so a part under 1% still shows; its share reads `<1%`, as M12 writes it. A part of zero has its row but no arc.
- **The total and the list.** The hole writes the parts' sum in the unit sent, whole where it fits 80% of the hole's width, else in short form (`14.6M`), and smaller until it fits, over a muted `Total`. Each row of the list writes the part's name, its amount in one format for all parts, and its share in whole percent; the named row's name and share are set heavier in ink, the rest muted, as a ranked row's value is (K4). Hairlines in the grid colour part the rows. The ring is 38% of the chart's width, between 112 and 184 px across, and gives up width, down to 112 px, before a name is cut.

## Consequences

- The fixture `donut.json` draws the plan's mockup 17 (a December cloud bill by service); the worst case `donut-worst` has five parts with long names, one under 1% and one of zero, and `donut-one-row` and `donut-six-parts` are recorded as refused. Their plain goldens are in the tree; rule M28 in `docs/card-rules.md` is tested in `crates/tiles-engine/tests/rules.rs`.
- The worst case holds CJK and emoji names, so its macOS baseline (`worst-case-macos/`) must be drawn on a Mac with the recorded system fonts, which this change could not do.
- The mockup draws the greys quieter than the context greys. On the light themes the loudest grey is dark, so the part beside the named one is heavier than in the mockup.
- The ring's parts are filled outlines (`Shape::Area`), which the hover map does not answer; hovering a part is left to the inline interactivity work.
- Related: [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-049](ADR-049-worst-case-cards.md), [ADR-051](ADR-051-worst-case-layout-follow-ups.md).
