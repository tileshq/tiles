# ADR-163: The house series after the accent use a blue-to-violet palette, sealed as design pack 3

- Status: Accepted; changes the house categorical slots 2 to 5 that [ADR-042](ADR-042-house-greys-meet-three-to-one.md) and [ADR-047](ADR-047-context-greys-and-no-red-category.md) set, and moves the release from design pack 1 to design pack 3 ([ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md), [ADR-059](ADR-059-public-cut.md)); its blue-to-violet band and its line over the accent are superseded by [ADR-240](ADR-240-house-series-take-six-categories-with-warm-ones-apart-from-the-bad-red.md), which moves the release to design pack 4
- Date: 2026-12-24
- Decision: Obsidian, light and dark keep the accent as series 1 and use palette A4 for series 2 to 5, with A5 as the fallback if A4 fails a check (blue to violet, hue about 212 to 312 degrees, the line apart from its columns by hue and from the accent by lightness); the colours live only in design pack 3, which official builds now take

## Context

In the official build a chart with several series drew its second series in a mint green and its third in a yellow-lime on Obsidian, the default theme. On a bar-line of contacts and orders by month with the contact rate, the orders columns were mint and the rate line yellow-lime. Series 2 to 5 take no red, orange or magenta (ADR-047), no yellow (hue about 78 to 100 degrees), and no green, lime or mint (about 100 to 210), so the band left is about 212 to 312 degrees, blue to violet. Series colours use palette A4 from that band; A5 is the fallback if A4 fails a check. No hue in that band is far from both the ocean columns and the indigo accent, so the line is told from the accent by lightness.

The house colours are private ([ADR-038](ADR-038-open-core-split.md)): the A4 values live in the private design repository, in its tokens and in design pack 3. This record gives them by slot, rule and measure only.

## Decision

- **Slots.** Series 1 stays each theme's accent. On the bar-line card series 2 draws the second columns, an ocean blue; series 3 the line, its point values and its right-hand axis, a violet-lavender; series 4 and 5 a pale ice blue and a grey-blue, deep shades of the same on light. Palette A4 names no shades for dark, so dark takes shades of its own found by the same search against its card.
- **Rules every house series 2 to 5 meets.** A CIELCh hue from 210 to 312 degrees unless its chroma is under 10 (the floor sits at 210 so the fallback's pale ice series 4 also passes); the line at least 60 degrees of hue from the columns it crosses; at least 3:1 on the card as a mark and 4.5:1 as a value written in its colour, as text is; every two series, accent included, at least 10 apart in CIEDE2000 with normal vision and with deuteranopia, protanopia and tritanopia simulated (Machado 2009, severity 1); at least 8 from every context grey; no text or axis colour.
- **The line over the accent.** On Obsidian and light the line stands at least 2:1 over the accent. Dark's line stands 1.68:1 over its accent, an accepted exception: the only line that reaches 2:1 there is a near-white lilac that reads as text.
- **Measures.** Least CIEDE2000 between two series, normal, deuteranopia, protanopia and tritanopia: Obsidian 11.64, 10.31, 11.41, 11.00; light 10.27, 10.19, 12.06, 10.32. The line over the orders columns: Obsidian 1.80:1 (CIEDE2000 32.9), light 2.13:1 (28.6).
- **The pack.** The private design repository seals the new tokens as design pack 3; pack 1 stays as it was and stays pinned. `scripts/design-pack.sha256` pins pack 3, and `release.yml` fetches it at the design repository's commit `DESIGN_COMMIT` names and builds with it.

## Consequences

- `tests/themes.rs` checks the rules above wherever house tokens are, in the tree or sealed in the pack a build took: slots 2 to 5 of every house theme count as replaced for the tritanopia check, every series meets the 4.5:1 label floor but listed ones (Obsidian's accent at 4.05:1, and plain colours chosen to meet 3:1 as marks), and the house series 2 to 5 keep to the hue band and the line's gaps. A build with design pack 1 fails these checks, as it should.
- A build from source draws as before: the plain themes do not change.
- Cards that draw series 2 to 5 in a house theme change colour in the official build; cards that use only the accent, greys and red do not. The house goldens that draw series 2 were re-blessed in the design repository.
- Related: [ADR-021](ADR-021-obsidian-default-and-theme-switch.md), [ADR-037](ADR-037-plain-theme-for-builds-from-source.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md).
