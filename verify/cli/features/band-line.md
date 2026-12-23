# band-line form

`tiles render` draws an intent with `"form": "band-line"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/band-line.json` ("p95 latency broke the 300 ms SLO for an hour after the 12:30 deploy"), with 96 rows of 15-minute windows from `2026-12-21T00:00` to `2026-12-21T23:45`, fields `x` = `window`, `y` = `p50`, `lo` = `p5`, `hi` = `p95`, `inner_lo` = `p25`, `inner_hi` = `p75`, a bad tone, `unit` = `ms`, no highlight and `target` = `{"value": 300, "label": "SLO"}`.

## Sub-features

- `band-line-light` draws the fixture in the light theme.
- `band-line-dark` draws it in the dark theme with the same geometry.
- `band-line-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `band-line-frames` writes the entrance ending on the settled card.
- `band-line-computed` draws the bands Tiles computes from one row per value.
- `band-line-good` draws the stretch past the target in the accent, not red, when the claim is not bad.
- `band-line-narrow` keeps the names at the right ends clear of each other and on the card at the form's narrowest width.
- `band-line-order` refuses a row whose bounds are out of order.
- `band-line-one-period` refuses rows that hold one period.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `band-line`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> band-line-light render crates/tiles-engine/tests/intents/band-line.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `band-line form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. A line in the accent runs across the day near 100 inside a darker band and a lighter, wider band, both in the accent at low strength, over a value axis from 0 with faint gridlines. A dashed grey rule crosses the plot at 300 with `SLO 300 ms` at its right end. Between about 12:30 and 13:30 the light band rises past the rule, and the part above the rule is red with `548 ms` written in red over its peak. At the right ends, `p5–p95` sits over the line, `p50` in the accent at the line's end and `p25–p75` under it, none touching.
- **Dark card.** Run the same with name `band-line-dark` and `--theme dark`. The card is near-black with light text, the same marks carry the (lighter) accent or red, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `band-line-obsidian` and `--theme obsidian`. The transcript names `band-line form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `band-line-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent and the last frame matches `card.png`.
- **Computed bands.** Write an intent with fields `x` = `window`, `y` = `ms` and no `lo` or `hi`, and at least five rows per window for two windows, name `band-line-computed`. Exit 0; the right ends read `p5–p95`, `p50` and `p25–p75`, and the line sits at each window's median.
- **A claim that is not bad.** Set the fixture's tone to `neutral`, name `band-line-good`. The stretch past the rule and `548 ms` take the accent; nothing on the card is red.
- **Narrow card.** Run the fixture with `--width 384`, name `band-line-narrow`. The names at the right ends and `SLO 300 ms` are each on one line inside the card, none overlapping another.
- **Bounds out of order.** Set `p25` in the first row above its `p50`, name `band-line-order`. Exit 1 and `tiles: data.rows[0]: inner_lo is above y; send each period's bounds in order, lo up to hi with y between, as the bands nest`.
- **One period.** Keep only the first row, name `band-line-one-period`. Exit 1 and `tiles: data.rows: band-line needs at least two periods in x; add rows for a second period, or use range-bands for one period`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
