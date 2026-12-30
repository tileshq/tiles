# ADR-241: The house themes take six categories, warm ones held apart from the bad red, sealed as design pack 4

- Status: Accepted; supersedes [ADR-163](ADR-163-house-series-use-a-blue-to-violet-palette.md)'s blue-to-violet band and its line over the accent, and [ADR-047](ADR-047-context-greys-and-no-red-category.md)'s rule that no category is red, orange or magenta; moves the release from design pack 3 to design pack 4 ([ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md), [ADR-059](ADR-059-public-cut.md))
- Date: 2026-12-30
- Decision: Obsidian, light and dark carry six categories for [ADR-240](ADR-240-every-series-and-every-bar-takes-its-own-category-colour.md)'s rule: the accent, palette A4's ocean, a warm apricot (a rust on light), a rose, A4's ice and a violet; a category may be warm when it stands at least 15 in CIEDE2000 from the theme's bad red with normal vision and each colour blindness; no house series after the accent is yellow, lime, green or mint; the line of a two-series bar-line stands 60 degrees of hue from both its columns; the colours live only in design pack 4, which official builds now take

## Context

ADR-240 gives every bar and every side-by-side series its own category colour, so each house theme needs as many categories as a card tells apart, six, and the line of a bar-line takes the slot after its columns. Inside [ADR-163](ADR-163-house-series-use-a-blue-to-violet-palette.md)'s band of blue to violet there is no room for six colours that stay 10 apart for colour-blind readers and stand 4.5:1 on the card, and no hue there is far from both the ocean columns and the indigo accent. The owner kept the veto on yellow, lime, green and mint, and picked a warm third and fourth category: a line that stands apart from every column by hue, not by lightness.

Red still means a bad finding (K2). A warm category is allowed only when it cannot be taken for that red, by anyone: it stands at least 15 in CIEDE2000 from the theme's bad colour with normal vision and with deuteranopia, protanopia and tritanopia simulated (Machado 2009, severity 1). At 4.5:1 on a white card the warm categories must be dark, so light's apricot is a rust and its rose a plum.

The house colours are private ([ADR-038](ADR-038-open-core-split.md)): the values live in the private design repository, in its tokens and in design pack 4. This record gives them by slot, rule and measure only.

## Decision

- **Slots.** Series 1 stays each theme's accent; series 2 palette A4's ocean; series 3 a warm apricot (a rust on light), the line of a two-series bar-line; series 4 a rose (an orchid on dark, a plum on light); series 5 A4's ice (a deep teal on light); series 6 a violet.
- **Rules every house series meets.** At least 3:1 on the card as a mark, and 4.5:1 as a value written in its colour for series 2 to 6; every two series at least 10 apart in CIEDE2000 with normal vision, deuteranopia and protanopia, and each replaced series 10 apart from its neighbours with tritanopia; at least 8 from every context grey; no text or axis colour; series 2 to 6 of no CIELCh hue from 78 to 212 degrees unless its chroma is under 10; any category of hue under 78 or over 312 degrees at least 15 from the bad colour, as above; series 3 at least 60 degrees of hue from series 1 and from series 2.
- **No line over the accent.** ADR-163's 2:1 of the line over the accent goes: the line now stands apart from the accent's columns by hue, 114 degrees or more in each house theme.
- **Measures.** Least CIEDE2000 between two series, normal, deuteranopia, protanopia: Obsidian 20.88, 10.06, 10.69; light 18.33, 10.59, 10.81; dark 18.21, 10.12, 10.06. Least from the bad colour of a warm series, over the four visions: Obsidian 15.0, light 15.6, dark 15.0. The line's hue from its columns: 114 to 172 degrees.
- **The pack.** The private design repository seals the new tokens as design pack 4; packs 1 and 3 stay as they were and stay pinned. `scripts/design-pack.sha256` pins pack 4, and `release.yml` fetches it at the design repository's commit `DESIGN_COMMIT` names and builds with it.

## Consequences

- `tests/themes.rs` checks the rules above wherever house tokens are, in the tree or sealed in the pack a build took: slots 2 to 6 of every house theme count as replaced, `no_category_reads_as_the_bad_red` replaces `no_category_is_red_orange_or_magenta` for house and plain themes alike, and the house series keep out of the vetoed hues with the line's gaps. A build with design pack 3 fails these checks, as it should: it has five categories.
- The plain themes keep every check they met; ADR-240 gives each a sixth category inside the old band.
- Cards in a house theme that draw a bar, column, grouped, stacked or bar-line chart change colour in the official build. The house goldens were re-blessed in the design repository.
- Related: [ADR-021](ADR-021-obsidian-default-and-theme-switch.md), [ADR-042](ADR-042-house-greys-meet-three-to-one.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md).
