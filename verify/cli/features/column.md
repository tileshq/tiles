# column form

`tiles render` draws an intent with `"form": "column"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/column.json` ("Signups dipped in W3"), with fields `x` = `week`, `y` = `signups` and highlight `W3`.

## Sub-features

- `column-light` draws the fixture in the light theme.
- `column-dark` draws it in the dark theme with the same geometry.
- `column-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `column-frames` writes the 10-frame entrance ending on the settled card.
- `column-highlight` covers highlight.
- `column-tone` covers tone bad.
- `column-zero` covers zero baseline.
- `column-values` covers values on bars.
- `column-long-label` covers one long category name, which hides only the labels it would touch (ADR-051).
- `column-cut-label` covers a middle category name too wide for its column, cut with an ellipsis rather than left out (ADR-139).
- `column-target` draws a target rule over the columns.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `column`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> column-light render crates/tiles-engine/tests/intents/column.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `column form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. Six vertical bars W1 to W6 in data order, each with its value above it (412, 431, 298, 447, 463, 489). Only the W3 bar is red, drawn full, and its value 298 is red; the other five each take their own category colour, the theme's slots after the accent in order, none grey and none the accent, with muted values (ADR-240), each a fuller fill, about four fifths of its colour, under a solid 2 px cap at its top: a column chart is not ranked, so the columns beside the named one stay primary (ADR-256, Intensity = Role). No y axis.
- **Dark card.** Run the same with name `column-dark` and `--theme dark`. The card is near-black with light text; the same mark carries the (lighter) accent and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `column-obsidian` and `--theme obsidian`. The transcript names `column form, obsidian theme`; the card is graphite with light text, the accent is purple and the PNG has the same pixel size as the light one.
- **One long name.** Run the light command with name `column-long-label` on `crates/tiles-engine/tests/intents/worst-case/column-worst.json`. Exit 0. Under the six columns, Benachrichtigungseinstellungen sits at the card's left edge, then نور الهدى عبد الرحمن, 🦊 Fox and 👩🏽 Priya are named (empty boxes stand in for the Arabic and emoji glyphs off macOS); only 王秀英 and Aleksandra Wiśniewska-Kowalczyk, which would touch their neighbours, are left out.
- **A middle name cut to its column.** Copy the fixture with every `W3` changed to `Netherlands` and run the light command on the copy with name `column-cut-label` and `--width 329 --scale 1`. Exit 0. All six columns are named: `W1`, `W2`, `Netherl…`, `W4`, `W5`, `W6`, none touching. Run it again with `--width 400`: `Netherlands` is whole, in the room its short neighbours leave.
- **Entrance.** Run the light command with name `column-frames` and `--frames '$OUT/frames' --timings`. `frames/` holds `frame-00.png` to `frame-09.png`; frame 00 is fully transparent, a middle frame shows the card lifting and marks part-grown, and frame 09 matches `card.png`.
- **Target rule.** Run `verify/cli/scripts/drive.sh <run> column-target render crates/tiles-engine/tests/intents/column-target.json -o '$OUT/card.png' --theme light`. Exit 0. A dashed grey rule crosses the plot at 95% with `Target 95%` right of the last column; Thu and Fri are red and sit under it, and the rule breaks around any value written on it.

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- A changed fixture intent changes the expected end state; update this file in the same change.
