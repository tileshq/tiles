# matrix form

`tiles render` draws an intent with `"form": "matrix"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/matrix.json` ("The Oct cohort keeps 58% at month 2, the best this half"), a cohort triangle of the share of accounts still active by signup month, with fields `x` = `month`, `row` = `cohort`, `y` = `active`, unit `percent`, highlight `Oct` and `Month 2` and a good tone.

## Sub-features

- `matrix-light` draws the fixture in the light theme.
- `matrix-dark` draws it in the dark theme with the same geometry.
- `matrix-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `matrix-frames` writes the entrance ending on the settled card.
- `matrix-rows` refuses more than 31 rows.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `matrix`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> matrix-light render crates/tiles-engine/tests/intents/matrix.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `matrix form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. `Month 0` to `Month 5` are named above six columns and `Jul` to `Dec` beside six rows. The cells form a triangle: Jul has six, each later month one fewer, Dec only `Month 0`; the cells below the triangle are empty card, with no track. Every cell writes its value in ink (`100%`, `61%`, `48%` and so on), each easy to read on its cell. Each cell is the track's shade with the accent over it by value, so the `100%` column is the strongest and no larger value is lighter than a smaller one; the strongest shade stays light enough on a light card, and dark enough on a dark one, for ink to read. The `Oct`, `Month 2` cell reads `58%` inside a square ink ring; `Oct` and `Month 2` are bold ink, the other names muted. There is no key, since every value is written.
- **Dark card.** Run the same with name `matrix-dark` and `--theme dark`. The card is near-black with light text, the ring is light ink, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `matrix-obsidian` and `--theme obsidian`. The transcript names `matrix form, obsidian theme`; the card is graphite with light text, the accent is purple and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `matrix-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent and the last frame matches `card.png`.
- **Too many rows.** Write 32 distinct `cohort` values to `$OUT/../matrix-32.json` and render it with name `matrix-rows`. Exit 1 and the refusal says `more than 31 distinct rows, more than form matrix draws`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- With more columns than leave room for every value, the card writes only the named cells' values, in the headline's two figures where the full value does not fit, and draws a key of its shades under the grid instead; a named cell too small for those is ringed with no number, and the key reads its shade; the worst case `crates/tiles-engine/tests/intents/worst-case/matrix-worst.json` writes every value at the card's default width.
- A changed fixture intent changes the expected end state; update this file in the same change.
