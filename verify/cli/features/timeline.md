# timeline form

`tiles render` draws an intent with `"form": "timeline"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/timeline.json` ("Pane tests take 9m 40s, more than half of a 16-minute CI run"), with fields `x` = `job`, `start` = `started`, `end` = `finished` in seconds from the run's start, `unit` = `s`, highlight `pane tests` and a bad tone. The second fixture, `crates/tiles-engine/tests/intents/timeline-today.json` ("Four lanes run at once until the freeze on 28 December"), runs on ISO dates from 22 December to 1 January and adds `progress` = `done` and `today` = `2026-12-25`.

## Sub-features

- `timeline-light` draws the fixture in the light theme.
- `timeline-dark` draws it in the dark theme with the same geometry.
- `timeline-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `timeline-frames` writes the entrance ending on the settled card.
- `timeline-today` draws the second fixture: a date axis, progress fills and a dashed today rule.
- `timeline-order` refuses a row whose end is before its start.
- `timeline-progress` refuses a progress share outside 0 to 1.
- `timeline-mixed` refuses starts and ends that mix numbers and dates.
- `timeline-today-elsewhere` refuses `today` on another form.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `timeline`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> timeline-light render crates/tiles-engine/tests/intents/timeline.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `timeline form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. Eight jobs in the order sent (lint first, release check last), each on a faint row line, each a bar from its start to its end over an axis along the bottom from `0 s`. Each bar's length is written just past its end in seconds (`62 s`, `580 s`). The pane tests bar is red and its length is in ink; every other bar is grey with its length muted. No bar takes any other colour.
- **Dark card.** Run the same with name `timeline-dark` and `--theme dark`. The card is near-black with light text, the pane tests bar is the dark theme's red, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `timeline-obsidian` and `--theme obsidian`. The transcript names `timeline form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `timeline-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent and the last frame matches `card.png`.
- **Progress and today.** Run the light command on `timeline-today.json` with name `timeline-today`. Exit 0. The axis names every other day from `22 Dec 26` to `1 Jan 27`, the year written as the span crosses one, and each length is written in days (`3 days`, `1 day`). Nothing is named, so each bar's done part is in the accent from its start and the rest of it is a quiet track; the Release bar, sent no progress beside rows that are, is all quiet track with no accent, so it does not read as finished. A dashed rule stands at today's place on the axis, from just over the first row to under the last, named `today` over the rows, with a gap wherever it would cross a written length.
- **End before start.** Swap `started` and `finished` in the fixture's second row, name `timeline-order`. Exit 1 and `tiles: data.rows[1]: end is before start; send the earlier value in start and the later in end`.
- **Progress outside 0 to 1.** In `timeline-today.json` set the first row's `done` to 40, name `timeline-progress`. Exit 1 and `tiles: data.rows[0]: progress is outside 0 to 1; send progress as the share done, from 0 to 1, such as 0.4 for 40%`.
- **Numbers and dates mixed.** In `timeline-today.json` set the first row's `to` to 3, name `timeline-mixed`. Exit 1 and `tiles: data.rows[0]: mixes numbers and dates; send every start and end, and today, as numbers, or every one as an ISO date such as 2026-12-22`.
- **Today on another form.** Add `"today": 3` to `crates/tiles-engine/tests/intents/column.json`, name `timeline-today-elsewhere`. Exit 1 and `tiles: today: form column draws no today rule; drop today, or use timeline`. Through the MCP server the card draws, and the result text adds `Form column draws no today rule, so Tiles left today out.`

## Gotchas

- The golden images in `crates/tiles-engine/tests/golden-plain/` are scale 1; the CLI draws scale 2 by default, so compare against the description above, not against a golden by size.
- Rows keep the order sent: a timeline reads down in time, so the named row is told by its colour, not moved to the top.
- A changed fixture intent changes the expected end state; update this file in the same change.
