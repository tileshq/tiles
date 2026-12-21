# v0.3.2 final pass — Rex

- Commit: `da325a47adc7f8e7a4b8098e700043957025aa1f`
- Binary: `tiles 0.0.0 (chart schema 1)`, `cargo build --release`
- Terminal: Rex, stills only. Kitty was not used.
- Each run used a fresh scratch `HOME`. No sign-in, no paid keys.
- OpenCode on this Mac is 1.19.6. The model was pinned in the scratch `HOME` config (`$HOME/.config/opencode/opencode.json`). Launch command: `tiles run opencode --auto`.
- Target model: `opencode/deepseek-v4.1-flash-free`. Size B hit the free usage cap, so that run switched to `opencode/hy4-flash-free`. Nothing was subscribed.

Card space is `max(term_rows - 10, term_rows / 2)`. 12 rows of card space needs 22 terminal rows. 6 rows of card space needs 12 terminal rows.

## PASS/FAIL

| Still | Model | Result |
| --- | --- | --- |
| Combo, 100 columns, 12 rows of card space | `opencode/deepseek-v4.1-flash-free` | **PASS** |
| Combo, 80 columns, 6 rows of card space | `opencode/hy4-flash-free` | **FAIL** |
| Foot card | `opencode/deepseek-v4.1-flash-free` | **PASS** |

## 1. Combo at 100 columns and 12 rows of card space — PASS

- Scratch `HOME`: `/tmp/tiles-final-rex/scratch/a-hZNavG`
- Live pty: `22 100` (`logs/a-stty-live.txt`). Trace: `22 rows by 100 columns`.
- Card space: 12. Card `deb849` is 43 columns by 12 rows.
- Prompt: contacts and orders as columns, contact rate as a line, January to December 2026. Contacts 1200–1810, orders 24000–34600, made-up example data.
- Window still: `stills/a-combo-100x12.png`
- Rendered card: `cards/a-deb849.png`

Checks, from the window still and the card PNG:

- **a) PASS.** Every contacts column shows a value: 1.2K, 1.2K, 1.3K, 1.4K, 1.4K, 1.5K, 1.5K, 1.6K, 1.7K, 1.7K, 1.8K, 1.8K. Every orders column shows a value: 24K, 24.8K, 26.1K, 27.4K, 28.6K, 29.8K, 30.7K, 31.7K, 32.5K, 33.2K, 33.9K, 34.6K.
- **b) PASS.** No left axis. The plot starts at the contacts bars.
- **c) PASS.** The rate axis is on the right, labeled 0% through 7%.
- **d) PASS.** No stray border or column artifact such as `5]`.

The window still clips the card title. The trace ends with `deb849 whole: rows 3 to 12 from screen row 0`, so rows 1–2 of the 12-row card are above the top of the pane. The plot, both value series, and the right rate axis are on screen. The card PNG shows the full title, `Orders climb to 34,600 in December, contact rate steady near 5%`.

## 2. Combo at 80 columns and 6 rows of card space — FAIL

Requested geometry was 80 columns and 6 rows of card space (12 terminal rows). Rex clamps window height at 526. On this 1280-wide display, a font large enough for 12 rows drops the full-width column count below 80. The run kept 80 columns at the closest height that still held 80 columns.

- DeepSeek attempt: scratch `HOME` `/tmp/tiles-final-rex/scratch/b-ebyUmj`, pty `14 80`. After submit, OpenCode showed `Free limit reached` and `Subscribe to OpenCode Go for reliable access to the best open-source models for $10/month.` (`logs/deepseek-cap.txt`, `stills/b-deepseek-capped.png`). Did not subscribe.
- Hy4 run: scratch `HOME` `/tmp/tiles-final-rex/scratch/b-hy4-hj9gYH`, model `opencode/hy4-flash-free`.
- Live pty: `14 80` (`logs/b-hy4-stty-live.txt`). Trace: `14 rows by 80 columns`.
- Card space at 14 rows: `max(4, 7) = 7`, not 6. Card `028eca` is 20 columns by 7 rows. Call look: `term_cols` 80, `term_rows` 14.
- The submitted prompt picked up a trailing ` x` from a refresh keystroke. The card still used the requested ranges: contacts 1200–1810, orders 24000–34600, contact rate, January–December 2026.
- Window still: `stills/b-combo-80x6.png`
- Rendered card: `cards/b-028eca.png`

Checks, from the window still and the card PNG:

- **a) FAIL.** None of the 12 contacts columns shows a value. The cyan contacts bars are unlabeled. The card PNG shows every orders value: 24K, 25.2K, 26.5K, 25.8K, 27.8K, 29.1K, 28.4K, 30.5K, 31.8K, 31.2K, 33.2K, 34.6K. The window still clips the top of the card (`028eca whole: rows 4 to 7 from screen row 0`), so some orders labels are cut off in the pane. The contacts labels are absent in both images.
- **b) FAIL.** A left axis is drawn: 0, 5k, 10k, 15k, 20k, 25k, 30k, 35k on the card PNG. The window still shows the lower part of that axis (0 through 20k).
- **c) PASS.** The rate axis is on the right, 0% through 7% on the card PNG. The window still shows the lower right labels, 0% through 4%.
- **d) PASS.** No stray border or column artifact such as `5]` on the card PNG or the window still.

Overall **FAIL**: contacts values are missing and a left axis is present. The requested 6 rows of card space was also not reachable together with 80 columns.

## 3. Foot card — PASS

- Scratch `HOME`: `/tmp/tiles-final-rex/scratch/foot-lw6jaE`
- Model: `opencode/deepseek-v4.1-flash-free` (this run completed; the earlier size-B cap did not repeat).
- Live pty: `42 152` (`logs/foot-stty-live.txt`). Trace: `42 rows by 152 columns`. The call look records `term_cols` 110 because the OpenCode sidebar narrows the pane.
- Prompt: a small card at the foot of the window showing weekly signups W1 120, W2 180, W3 150, W4 240, made-up example data.
- Window still: `stills/foot-card.png` (full screen: `stills/foot-card-full.png`)
- Rendered card: `cards/foot-875f40.png`

The still shows the full card: title `Weekly signups climbed to 240 in W4`, values 120, 180, 150, and 240, weeks W1–W4. Under the card is the reply `tiles open 875f40 opens it in its own window.` and the Build status line. The OpenCode input box is below that, fully visible. The card does not overlap, cover, or cut the input box. **PASS.**

## Files

- `stills/` — Rex window captures, including geometry checks and the DeepSeek cap.
- `logs/` — traces, pty sizes, launch scripts, and card caches.
- `cards/` — the three rendered card PNGs and their call records.
