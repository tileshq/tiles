# table form

`tiles render` draws an intent with `"form": "table"` as a card PNG. The fixture intent is `crates/tiles-engine/tests/intents/table.json` ("test_pane_resize fails most, and it is getting worse"): six flaky tests and a total row, with fields `x` = `test`, `y` = `fails`, `columns` = `["fail rate %", "p95 s"]`, `trend` = `w1` to `w8`, `chip` = `status`, `total` = `All 6 flaky tests`, a bad tone and `test_pane_resize` highlighted.

## Sub-features

- `table-light` draws the fixture in the light theme.
- `table-dark` draws it in the dark theme with the same geometry.
- `table-obsidian` draws it in Obsidian, the default theme, with the same geometry.
- `table-frames` writes the entrance ending on the settled card.
- `table-narrow` draws the 12-row worst case on a 420 px card, every text cut to its column and none touching another.
- `table-named-leads` draws a named row first though it is not the largest.
- `table-rows` refuses more than 12 rows.
- `table-columns` refuses more than 6 columns.
- `table-total` refuses a total that names no row.

## How a user gets there

- Run `tiles render <intent.json> -o <out.png>` with an intent whose `form` is `table`.
- Cards are drawn in Obsidian unless `--theme light` or `--theme dark` (or a theme saved with `tiles theme`) picks another; add `--frames <dir>` for the entrance.
- Run `tiles forms` to read the roles this form takes.

## Steps

Preconditions:

- `scripts/doctor.sh` passes.
- The run id is new, so `target/verify/<run>/` holds only this run's evidence.

- **Light card.** Run `verify/cli/scripts/drive.sh <run> table-light render crates/tiles-engine/tests/intents/table.json -o '$OUT/card.png' --theme light`. Exit 0; the transcript names `table form, light theme, 1280x` and the PNG is 1280 px wide.
- **What the card shows.** Open `card.png`. A heading row reads `test`, `fails ↓` (in the ink, the rest muted), `fail rate %`, `p95 s`, `w1–w8` and `status`, over a faint rule. Six rows follow, sorted by `fails`, largest first: `test_pane_resize` (14), `test_kitty_reflow` (9), `test_update_sig` (6), `test_omni_replay` (4), `test_setup_dry_run` (3) and `test_theme_switch` (2), each with a bar from one zero and its value just past the bar's end, then its fail rate and p95 right-aligned, a small trend line with a dot on its last week (every row on one scale, so `test_pane_resize` climbs while the others stay nearly flat), and a plain chip (`quarantine`, `watching`, `new`, `ok`) at the row's end. The title names `test_pane_resize` and the tone is bad, so its bar, trend line and dot are red, its name is in the ink at a heavier weight and its values are in the ink; every other bar and trend line is grey and every chip has the same plain fill, whatever it says. Under a faint rule, the total row reads `All 6 flaky tests`, `38` in the ink and `3.2`, with no bar, trend or chip.
- **Dark card.** Run the same with name `table-dark` and `--theme dark`. The card is near-black with light text, the named row's marks red, and the PNG has the same pixel size as the light one.
- **Obsidian card.** Run the same with name `table-obsidian` and `--theme obsidian`. The transcript names `table form, obsidian theme`; the card is graphite with light text and the PNG has the same pixel size as the light one.
- **Entrance.** Run the light command with name `table-frames` and `--frames '$OUT/frames' --timings`. Frame 00 is fully transparent, a middle frame shows the bars part-grown from their zero, and the last frame matches `card.png`.
- **Narrow worst case.** Run `verify/cli/scripts/drive.sh <run> table-narrow render crates/tiles-engine/tests/intents/worst-case/table-worst.json -o '$OUT/card.png' --width 420`. Exit 0; twelve rows and the total, `Benachrichtigungseinstellungen` first in the accent. Long names, the owner column and chips end in `…` within their columns, the trend heading `m1–m12` is whole, the values run from `$12.35M` to `−$1,284` (a minus sign, U+2212), and no text touches another or a bar, trend or chip. At `--width 400` the same intent is refused: exit 1 and `tiles: data.rows: the table's 6 columns do not fit side by side on a 400 px card; send fewer columns, or render the card wider`.
- **Named row leads.** Copy the fixture to `$OUT/../table-omni.json` with the title `test_omni_replay is new and failing more each week` and `highlight` `["test_omni_replay"]`, and render it with name `table-named-leads`. Exit 0; `test_omni_replay` is the first row, in red, then `test_pane_resize`, `test_kitty_reflow` and the rest largest first, all grey.
- **Too many rows.** Copy the fixture to `$OUT/../table-13.json` with seven more rows (`test_more_0` to `test_more_6`, 1 fail each) and render it with name `table-rows`. Exit 1, no card, and `tiles: data.rows: 13 rows is more than a table shows (12); send the 12 rows the title is about, or use bar for a longer ranking`.
- **Too many columns.** Copy the fixture to `$OUT/../table-7.json` with `"owner": "ci"` added to its first row and `fields.columns` set to `["fail rate %", "p95 s", "owner"]`, and render it with name `table-columns`. Exit 1, no card, and `tiles: fields.columns: makes 7 columns with the names, measure, trend and chip, more than a table shows (6); list fewer columns in fields.columns`.
- **A total that names no row.** Copy the fixture to `$OUT/../table-total.json` with `"total": "Everything"` and render it with name `table-total`. Exit 1, no card, and `tiles: total: "Everything" names no row of the table; name the total row's x value exactly as it appears in the data, or drop total`.

## Gotchas

- The table is static in the conversation: it has no search and no rows that open.
- A column in the rows that no role names is not shown; list the ones to show in `fields.columns`, in the order wanted.
- The `unit` is written on the `y` measure only; name another column's unit in its heading, as the fixture's `fail rate %` does.
