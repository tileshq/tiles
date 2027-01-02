# ADR-256: Columns, bars and areas are a soft fill under a firm cap, and the named line glows

- Status: Accepted; amends [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md)'s value over every column for a bar-line whose line the call names, and the area's light fill with no edge stroke (card rule M4)
- Date: 2027-01-02
- Decision: Columns, bars and areas are drawn as their ink at a soft fill opacity under a solid 2 px cap at the value end, the mark the highlight names is drawn full, a thin glow lies under the one line the title or highlight names, and a bar-line whose line the call names writes no column values

## Context

A design review went through three rounds of trial stills of the house palette (1 January 2027) and settled on a rule for marks: hue tells the category, and intensity tells the role. Every category colour is a pair: its full ink for lines and crisp caps, and a translucent fill of the same hue for the body of a bar, a column or an area. The charts stay calm with no per-chart work, and the one mark a card is about stands out by strength, not only by hue.

On the combo card, a bar-line whose line carries the claim, every column wrote its value. Twenty-four values over the columns competed with the line's own values, and the claim is the line's.

## Decision

- **A soft fill under a firm cap.** On column, bar, grouped-bar and bar-line cards, each column or bar the highlight does not name is drawn as its ink at the fill opacity, with a solid cap `CAP_WIDTH` (2 CSS px) deep in the full ink at its value end: the top of a column, the bottom of a negative one, the right end of a bar, the left end of a negative one. The cap is snapped to whole device rows at every scale (M6). An area (the area and labelled-area forms) is its ink at the fill opacity with a firm 2 px edge along its top, whether or not its series is named.
- **The named mark is full.** A column or bar the highlight names, by the title or the call, and on the pane a focused one, is drawn in its full colour, the accent or red on a bad finding, as before. The bad finding's red is unchanged (K2).
- **Where the fill comes from.** The tokens give `marks.fill_opacity`, a number from 0 (not included) to 1, which defaults to 0.25 when a pack written before this record leaves it out; the plain theme sets 0.25. A theme may also give `categorical_fill`, a list of opacities by categorical slot, no longer than `categorical`, each from 0 (not included) to 1: slot `i` takes its own entry where the list reaches it, and the fill opacity otherwise. A mark in `Series(i)` takes slot `i`'s fill, the accent takes the first slot's, and any other role the fill opacity. So a pack can give a hue that a quarter would sink into a dark card a stronger fill in that theme alone. `marks.area_opacity` is no longer read; it stays optional so packs that carry it still load.
- **The fill is the item's finish, not its colour.** Each scene item carries a `Finish`: `Solid`, `Soft(fill)` or `Glow`. A soft item's colour stays its role's full ink, so the rule tests that match each item's colour to its role in every theme still hold; only its finish's fill may differ by theme, and the same test checks it is the role's fill in each.
- **A thin glow on the named line.** The line the highlight names on a line or multi-line card, and a bar-line's line when the highlight names it, is drawn over a thin glow of its own ink: the line's stroke blurred with a Gaussian of `GLOW_REACH / 3` (2 CSS px) at a little over half strength, under the line, gone within `GLOW_REACH` (6 CSS px) of its edge. No other line or mark glows: not a line nothing names, not the lines beside the named one, and not a line drawn red for a bad finding, which stays exactly as it is.
- **A bar-line whose line carries the claim writes no column values.** Where the call's highlight names a bar-line's line, by the title or the call, the columns carry no values: the left value axis reads them, as the fallback of ADR-159 already draws it, and every line value is still placed by ADR-159's rules. The call's naming decides, not a focus on the pane, so a focus on a month or on the line moves no column and adds or removes no value (ADR-078). A bar-line whose line nothing names writes its column values as ADR-159 says.

## Consequences

- A soft fill stands under 3:1 against the card by design (1.3 to 1.9:1 in the trials); the cap, in the full ink, is the part of the mark that meets WCAG 1.4.11. A gridline behind a soft column shows through it faintly.
- Every plain golden of a column, bar, grouped-bar, bar-line, area or labelled-area card changes, as do the bar-line cards whose line is named (no column values, a left axis), the named multi-line cards (a glow) and the pages holding any of them. The `worst-case-macos/` baselines of those forms need a fresh bless on a fonts-matched Mac.
- Histograms, stacked and 100% stacked bars, waterfalls, funnels, bullets, timelines, scorecards' sparklines and every other form keep their solid marks; a later record may extend the finish to them.
- Left for other work: key-point line labels and their collision dodging, sibling line tokens, the context grey at five lines or more, Other in the tonal ramp and rates to one decimal.
- Related: [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-078](ADR-078-a-focus-moves-nothing.md), [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md), [ADR-240](ADR-240-every-series-and-every-bar-takes-its-own-category-colour.md).
