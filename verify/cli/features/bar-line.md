# bar-line form

`tiles render` draws an intent with `"form": "bar-line"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/bar-line.json` ("Trial rate passed 10% in June as trials grew faster than visits"), six months with fields `x` = `month`, `y` = `people`, `series` = `measure`, `line` = `trial rate`, `line_unit` percent and no highlight.

## Sub-features

- `bar-line-light` draws the fixture in the light theme.
- `bar-line-dark` draws it in the dark theme with the same geometry.
- `bar-line-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `bar-line-frames` writes the entrance ending on the settled card.
- `bar-line-one-column` draws one column per category when `series` is left out.
- `bar-line-wide` draws wide rows whose measures are listed in `fields.y` (omitting `series`).
- `bar-line-combo` draws the 12-month paired combo fixture (`bar-line-combo.json`) at 120 columns (960 px): its title names the rate line, so the columns write no values and read from a left axis (ADR-256), with the rate line over them and a zero-anchored right axis.
- `bar-line-combo-120` draws the combo under a title that names no measure on a 120-column terminal's card (896 px), every column, point and month carrying its value or label.
- `bar-line-combo-100` draws that combo on a 100-column terminal's card (736 px), every column still carrying its value.
- `bar-line-combo-80` draws that combo on an 80-column terminal's card (576 px), below ADR-159's floors, in its fallback: a left axis and the taller series' values.
- `bar-line-crowded` reads a crowded line from its zero-anchored right-hand axis in the line's series colour.
- `bar-line-two-values` refuses a category whose rows give the line two different values.
- `bar-line-too-many-measures` refuses a `fields.y` list of more measures than colour tells apart beside the line's own colour, under `fields.y`.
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
- **What the card shows.** Open `card.png`. Six months, `Jan` to `Jun`, each with a wide Trials column and a taller Visitors column side by side with a 2 px pair gap and tight group gaps. Each column is a translucent fill of its colour under a solid 2 px cap at its top (ADR-256). The title names the trial rate, so the line carries the claim: no column writes a value, and a value axis on the left (`0` to `5k`) reads the columns. Across the same plot over the columns a firm line in the theme's third category colour (a rust on light, never the accent; ADR-240), with a point over each month's pair and its value in the line's colour on a card-coloured knockout patch, from `7.6%` in January to `10.6%` in June, over a thin glow of its own colour. The Trials columns take the accent and the Visitors columns the theme's second category colour. Right of the plot, in the line's colour, a zero-anchored right-hand axis (`0.0%` to `12.5%`) sits on the columns' shared horizontal gridlines, which break around every written line value. The legend reads `Trials`, `Visitors` and `trial rate`, the last keyed by a short stroke in the line's colour. The intent sends no highlight, so stderr reads `tiles: The title names "trial rate", so Tiles highlighted it.`
- **Dark card.** Run the same with name `bar-line-dark` and `--theme dark`. The card is near-black with light text, the line carries the dark theme's apricot and the columns the (lighter) accent and the dark theme's second category colour, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `bar-line-obsidian` and `--theme obsidian`. The transcript names `bar-line form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `bar-line-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent, a middle frame shows the columns part-grown, and the last frame matches `card.png`.
- **One column per category.** Write the fixture with `series` left out of `fields` and only the Trials rows to `$OUT/../bar-line-one.json` and render it with name `bar-line-one-column`. Exit 0; one column a month, the legend reads `people` and `trial rate`.
- **Wide multi-measure rows.** Write a six-month intent with `"fields": {"x": "month", "y": ["Trials", "Visitors"], "line": "trial rate"}` and one wide object per month (`month`, `Trials`, `Visitors`, `trial rate`) to `$OUT/../bar-line-wide.json` and render it with name `bar-line-wide`. Exit 0; the card draws both column series and the line across them on the right-hand axis, the legend reads `Trials`, `Visitors` and `trial rate`, and the default subtitle reads `Trials and Visitors by month, with trial rate`.
- **12-month combo card.** Run `verify/cli/scripts/drive.sh <run> bar-line-combo render crates/tiles-engine/tests/intents/bar-line-combo.json -o '$OUT/card.png' --width 960`. Exit 0; twelve months, the year written once (`Jan 26`, then `Feb` to `Dec`), paired `contacts` and `orders` columns in the accent and the theme's second category colour, each a translucent fill under a solid cap, with no column value and a left value axis (`0` to `160k`) reading them, and the `contact rate` line, which the title names, across the plot in the theme's third category colour over a thin glow, with all 12 values (`4.91%` to `4.26%`) on knockouts and a zero-anchored `0%` to `8%` right-hand axis on shared gridlines.
- **A combo whose line nothing names.** Copy the combo fixture to `$OUT/../bar-line-combo-columns.json` with its title changed to `Monthly totals for 2026`; the next three steps render that copy.
- **120-column combo card.** Run `verify/cli/scripts/drive.sh <run> bar-line-combo-120 render '$OUT/../bar-line-combo-columns.json' -o '$OUT/card.png' --width 896`. Exit 0; all twelve months labelled, all 24 columns carry a three-figure value (`5.12K`, `104K` to `6.08K`, `143K`) with no left axis, and all 12 line values on knockouts.
- **100-column combo card.** Run the same with name `bar-line-combo-100` and `--width 736`. Exit 0; all twelve months labelled and all 24 columns carry a value with no left axis: the `orders` in three figures (`104K`, `98.6K` to `143K`) and every `contacts` value in two (`5.1K`, `4.9K` to `6.1K`, never `5.12K` beside `5.1K`), as three (`5.12K`) would run into the taller `orders` column beside them; all 12 line values on knockouts.
- **80-column combo card.** Run the same with name `bar-line-combo-80` and `--width 576`. Exit 0; below ADR-159's floors, so its fallback: a value axis on the left (`0` to `160k`), the 12 `orders` columns carrying their three-figure values (`104K` to `143K`) and the `contacts` columns none, 11 line values on knockouts with February's (`4.94%`) left out, and all twelve months labelled (`Jan 26`, then `Feb` to `Dec`).
- **Too many listed measures.** Copy `bar-line-wide.json` to `$OUT/../bar-line-six.json` with four more measure columns, `Signups`, `Demos`, `Upgrades` and `Renewals`, listed in `fields.y` and given a number in every row, and render it with name `bar-line-too-many-measures`. Exit 1, no card, and `tiles: fields.y: lists 6 measure columns, at most 5 can be told apart; keep at most 5 measure columns in the list, or pick another form`: the line takes the sixth colour, named or not (ADR-240). With one measure fewer it draws, the line in a colour no column takes.
- **A crowded line.** Write a 24-month intent with `"fields": {"x": "month", "y": "people", "series": "measure", "line": "rate"}`, `"line_unit": "percent"`, two rows a month (a count near 12,000 with its `rate` between 6 and 9, and a base near 200,000) to `$OUT/../bar-line-crowded.json` and render it with name `bar-line-crowded`. Exit 0; the columns read from a value axis on the left and the points carry their values over or under them on knockouts with crowded ones left out. Right of the plot, in the line's series colour and at least 8 px clear of every line value, zero-anchored ticks (`0%` up past the line's maximum) stand level with the columns' shared horizontal gridlines, which break around every written value.
- **Two values for one month.** Copy the fixture to `$OUT/../bar-line-two.json` with `"trial rate": 9.9` added to January's Visitors row, and render it with name `bar-line-two-values`. Exit 1, no card, and `tiles: data.rows[1]: gives the line "trial rate" a second, different value for its category, and a line takes one value per category; send the line's value once per category, or the same value on each of its rows`.
- **A line unit elsewhere.** Add `"line_unit": "percent"` to the column fixture, write it to `$OUT/../column-line-unit.json` and render it with name `bar-line-line-unit-elsewhere`. Exit 1 and `tiles: line_unit: form column draws no line on a scale of its own; drop line_unit and give the measure's unit in unit, or use bar-line`.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
