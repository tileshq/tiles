# big-number form

`tiles render` draws an intent with `"form": "big-number"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/big-number.json` ("Annual recurring revenue reached $4.82M"), with fields `x` = `quarter`, `y` = `arr`, `target` = `goal` and no highlight.

## Sub-features

- `big-number-light` draws the fixture in the light theme.
- `big-number-dark` draws it in the dark theme with the same geometry.
- `big-number-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `big-number-frames` writes the 10-frame entrance ending on the settled card.
- `big-number-headline` covers headline value.
- `big-number-start` covers the sparkline's start label: the first period, or `12 months ago` for `YYYY-MM` rows a year apart, counted from the first period to the last.
- `big-number-target` covers the target line and its progress bar, drawn only when the intent has a `target`.
- `big-number-sparkline` covers sparkline.
- `big-number-highlight-ignored` draws a card with a highlight the same as one without: the big number has nothing to colour, so it ignores the highlight rather than refusing it.
- `big-number-compact` draws a big number among other cards of a `chart` row compact: the one-line title, the number, its change line and a 26 px sparkline under them, no period labels and no default subtitle. A lone big number is the gallery card above. Driven through `mcp-server`'s row.
- `big-number-against` sets a scorecard's change against its first row: with `"against": "first"`, rows from Sep to Dec read `+$44K (+12%) vs Sep` under the number, not `+$13.8K (+3.5%) vs Nov`. A lone big number draws the same with and without the key, and another form refuses it. Driven through `mcp-server`'s row.
- `big-number-thousands` writes a headline between 10,000 and a million with a K step: 262000 reads 262K.
- `big-number-count` writes a headline under 10,000 in full: 1284 reads 1,284, not 1.28K.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `big-number`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> big-number-light render crates/tiles-engine/tests/intents/big-number.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `big-number form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. A large 4.82M (34 px) at the top left, `96% of the 5M target` under it and a 6 px rounded grey track under that, filled 96% in blue. Under the bar a blue sparkline with a light fill rises from `Q1 25` (written in grey under its first point) to a dot at Q3 26, stopping short of the card's right edge where the track above it ends too. No change line and no axis. Without a `target`, the card is the gallery's big number: the number over the sparkline, no target line and no bar.
- **Dark card.** Run the same with name `big-number-dark` and `--theme dark`. The card is near-black with light text; the same mark carries the (lighter) accent and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `big-number-obsidian` and `--theme obsidian`. The transcript names `big-number form, obsidian theme`; the card is graphite with light text, the accent is purple and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `big-number-frames` and `--frames '$OUT/frames' --timings`. `frames/` holds `frame-00.png` to `frame-09.png`; frame 00 is fully transparent, a middle frame shows the card lifting and marks part-grown, and frame 09 matches `card.png`.
- **Highlight ignored.** Add `"highlight": ["Q3 26"]` to the fixture and render it with name `big-number-highlight-ignored`. Exit 0, and `card.png` is byte for byte the light card. Through the MCP server the result text adds `Form big-number has no category to colour, so Tiles ignored highlight.`
- **Thousands.** Change the fixture's `arr` values to 249000 and 262000 (two rows) with `"unit": "usd"`, name `big-number-thousands`. Exit 0; the card reads $262K, with no change line. With 999600 as the last value it reads $1M, not $1,000K.
- **Count.** Run `verify/cli/scripts/drive.sh <run> big-number-count render crates/tiles-engine/tests/intents/big-number-count.json -o '$OUT/card.png' --theme light`. Exit 0; the card reads 1,284 over a sparkline that starts at `11 months ago`, with no K and no change line. With 9999 as the last value it reads 9,999, and with 10000 it reads 10K.
- **Against the first row.** Write a big-number intent titled `MRR` with `"unit": "usd"` and four rows, `Sep` 368000, `Oct` 384400, `Nov` 398200 and `Dec` 412000, a second big-number intent under `row`, and `"dashboard": {"title": "Q4"}`. Drive it with `verify/cli/scripts/drive-mcp.sh <run> big-number-previous <file> TILES_DRAW=block TILES_COLS=200` and open the PNG `cards.txt` names: under $412K the first scorecard reads `+$13.8K (+3.5%) vs Nov`. Add `"against": "first"` to the first intent and drive it with name `big-number-against`: the line reads `+$44K (+12%) vs Sep`, and nothing else on the picture moves. Render the first intent alone with `tiles render`, with and without the key: the two PNGs are byte for byte the same, with no change line. Put `"against": "first"` on the column fixture and render it: exit 1 and `against: form column draws no change against a row; drop against, or use big-number`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
