# ADR-166: A matrix form writes every cell on the heatmap layout, leaves a missing cell empty and rings the named cell

- Status: Accepted
- Date: 2026-12-22
- Decision: A new form, `matrix`, draws the heatmap layout as a table: column names above, every cell's value written in ink when every value fits its cell (else the named cells' values over a key), no track under a cell no row fills, and a ring round the named cell, in ink or red for a bad finding; its shades run from the heatmap's floor to the strongest accent on which ink still reads at 4.5:1 in every theme, so no larger value is lighter and every number reads

## Context

Two jobs a developer or analyst asks for had no form: the cohort triangle (the share of each signup month still active at month 0, 1, 2 and on) and the pivot (counts by two categories). `calendar-heatmap` draws the same grid but writes only the named cells' values, since a calendar's dozens of small cells are read by shade. In a cohort triangle or a pivot every number is read, and the cells a cohort has not reached yet are not zero but absent: the calendar heatmap draws them as tracks, which reads as a row of zeros. The heatmap layout and its M20 shades exist and are tested, so the risk of a new layout is not needed.

## Decision

- **One form on the existing layout.** `matrix` takes the heatmap's roles (`x`, `row`, `y`), its row limit (31), its sums (rows that fall in one cell add up, which is the pivot) and its scale (M20: from zero, or the lowest value when one is below zero, to the highest, the accent's opacity over the track, never lighter for a larger value). A form option, `matrix`, selects the table drawing; `calendar-heatmap` draws as before, and its goldens do not change.
- **Shades every number reads on.** Every value is written in ink, as a table writes its numbers. On a ramp from the track to the full accent, a middle shade reads neither ink nor the card's colour at the 4.5:1 floor text keeps on the card: picking the better of the two per cell left the worst cell at 3.6 to 4.3:1 across the plain and house themes. So the matrix's shades stop at the strongest opacity of the accent on which ink reads at 4.5:1 in every theme the build carries, and lay no ink over the top end as the calendar heatmap does. Every theme takes the same opacities, so a card is laid out alike in each. The key, where one is drawn, shows the same shades.
- **Every value, or only the named.** The cells are wider than the calendar's squares, up to 28 px tall, 4 px apart. When every value, set in the heavier weight a named cell takes, fits inside its cell with 2 px each side, every cell writes its value and the card has no key, since the numbers say what the key would. When one does not, a table with some numbers missing would read as missing data, so only the named cells write theirs, as the calendar heatmap does, over its key.
- **A missing cell stays empty.** A cell no row fills draws nothing, not even the track, so a cohort triangle reads as a triangle.
- **The named cell is ringed.** Where the highlight names a row and a column, the cell where they meet keeps its shade, writes its value in the heavier weight, and takes a square 1.5 px ring 1 px outside it. The ring is ink, which stands out from every shade of the accent; for a bad finding it is the theme's red (K2), the only red on the card. The named row's and column's names are bold ink, the rest muted, as on the calendar heatmap.
- **Column names above.** A table is read from its header, so the column names sit above the grid, each within its column, cut with an ellipsis where too long.

## Consequences

- The cohort fixture `matrix.json` and the worst cases `matrix-worst` and `matrix-one-row` have plain goldens; rule M23 in `docs/card-rules.md` is tested in `crates/tiles-engine/tests/rules.rs`. The worst case's macOS baseline (`worst-case-macos/`) is drawn on a Mac with the recorded system fonts, which this change could not do.
- The shades spread less than the calendar heatmap's: the house themes stop at a little over half the accent's opacity, the plain themes lower. The numbers carry the reading; the shade shows the pattern.
- The mockup the plan drew shades a cohort's month 0 as the track with muted text. That breaks M20 (100% would be lighter than 61%), so the matrix shades month 0 as the strongest column. A model that wants month 0 quiet can leave it out.
- The mockup's `Accounts` column (each cohort's size beside its name) is not drawn: it needs a second measure per row and a header naming its field, which M3 does not allow; the subtitle can carry it.
- Counts or row share as a view switch, which the plan pairs with the pivot, belongs to inline interactivity and is not part of this form.
- Related: [ADR-047](ADR-047-context-greys-and-no-red-category.md), [ADR-049](ADR-049-worst-case-cards.md).
