# bar-line form

`tiles render` draws an intent with `"form": "bar-line"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/bar-line.json` ("Trial rate passed 10% in June as trials grew faster than visits"), six months with fields `x` = `month`, `y` = `people`, `series` = `measure`, `line` = `trial rate`, `line_unit` percent and no highlight.

## Sub-features

- `bar-line-light` draws the fixture in the light theme.
- `bar-line-dark` draws it in the dark theme with the same geometry.
- `bar-line-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `bar-line-frames` writes the entrance ending on the settled card.
- `bar-line-one-column` draws one column per category when `series` is left out.
- `bar-line-wide` draws wide rows whose measures are listed in `fields.y` (omitting `series`).
- `bar-line-crowded` reads a crowded line from an axis on the right in its colour.
- `bar-line-two-values` refuses a category whose rows give the line two different values.
- `bar-line-too-many-measures` refuses a `fields.y` list of more measures than colour tells apart, under `fields.y`.
- `bar-line-line-unit-elsewhere` refuses `line_unit` on a form with no line of its own.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `bar-line`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> bar-line-light render crates/tiles-engine/tests/intents/bar-line.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `bar-line form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. Six months, `Jan` to `Jun`, each with a Trials column and a taller Visitors column side by side, every column's value over it (`312` and `4,100` in January, `498` and `4,700` in June) and no value axis. Above the columns, clear of them and their values, a light grey line with a point over each month's pair and its value over each point, from `7.6%` in January to `10.6%` in June. The legend reads `Trials`, `Visitors` and `trial rate`, the last keyed by a short stroke.
- **Dark card.** Run the same with name `bar-line-dark` and `--theme dark`. The card is near-black with light text, the same marks carry the (lighter) series colours, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `bar-line-obsidian` and `--theme obsidian`. The transcript names `bar-line form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `bar-line-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent, a middle frame shows the columns part-grown, and the last frame matches `card.png`.
- **One column per category.** Write the fixture with `series` left out of `fields` and only the Trials rows to `$OUT/../bar-line-one.json` and render it with name `bar-line-one-column`. Exit 0; one column a month, the legend reads `people` and `trial rate`.
- **Wide multi-measure rows.** Write a six-month intent with `"fields": {"x": "month", "y": ["Trials", "Visitors"], "line": "trial rate"}` and one wide object per month (`month`, `Trials`, `Visitors`, `trial rate`) to `$OUT/../bar-line-wide.json` and render it with name `bar-line-wide`. Exit 0; the card draws both column series and the line above them, the legend reads `Trials`, `Visitors` and `trial rate`, and the default subtitle reads `Trials and Visitors by month, with trial rate`.
- **Too many listed measures.** Copy `bar-line-wide.json` to `$OUT/../bar-line-six.json` with four more measure columns, `Signups` to `Renewals`, listed in `fields.y` and given a number in every row, and render it with name `bar-line-too-many-measures`. Exit 1, no card, and `tiles: fields.y: lists 6 measure columns, at most 5 can be told apart; keep at most 5 measure columns in the list, or pick another form`.
- **A crowded line.** Write a 24-month intent with `"fields": {"x": "month", "y": "people", "series": "measure", "line": "rate"}`, `"line_unit": "percent"`, two rows a month (a count near 12,000 with its `rate` between 6 and 9, and a base near 200,000) to `$OUT/../bar-line-crowded.json` and render it with name `bar-line-crowded`. Exit 0; the columns read from a value axis on the left and the points carry their values over or under them with some left out. Right of the plot, in the line's grey and clear of the last value, ticks such as `6%`, `7%`, `8%` and `9%` stand at the heights of faint gridlines across the line's band, which break around the values written over them, unless narrowing the plot for them would cost a month label under it. Then the card keeps the whole plot and draws no ticks on the right. Either way its month labels are those of the same card with `rate` given for the first and last month only (render it with name `bar-line-crowded-ends`). The 24-month card in rule test M22 takes the ticks at 432, 640 (the default) and 856 px.
- **Two values for one month.** Copy the fixture to `$OUT/../bar-line-two.json` with `"trial rate": 9.9` added to January's Visitors row, and render it with name `bar-line-two-values`. Exit 1, no card, and `tiles: data.rows[1]: gives the line "trial rate" a second, different value for its category, and a line takes one value per category; send the line's value once per category, or the same value on each of its rows`.
- **A line unit elsewhere.** Add `"line_unit": "percent"` to the column fixture, write it to `$OUT/../column-line-unit.json` and render it with name `bar-line-line-unit-elsewhere`. Exit 1 and `tiles: line_unit: form column draws no line on a scale of its own; drop line_unit and give the measure's unit in unit, or use bar-line`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
