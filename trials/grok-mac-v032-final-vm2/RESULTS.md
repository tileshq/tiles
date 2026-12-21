# Tiles v0.3.2 final pass (VM2)

- Commit: `da325a47adc7f8e7a4b8098e700043957025aa1f`
- Branch: `scratch/grok-mac-v032-final-vm2`
- Binary: `tiles 0.0.0 (chart schema 1)`, sha256 `cb0fd5394320e0455fb1776015826b51b5f9e9ec9538729d70ac76a02c9f166f`
- OpenCode: v2.6.6. Model pinned in each scratch `HOME` at `.config/opencode/opencode.json`. Launch: `tiles run opencode --auto`.
- Kitty skipped. No sign-in. No paid keys.
- Combo prompt: contacts (1200–1810) and orders (24000–34600) as columns, with contact rate as a line, Jan to Dec 2026.
- Pass checks for combo stills: (a) every contacts column and every orders column shows its value, (b) no left axis, (c) rate axis on the right.
- Size A target: 100 columns, about 12 rows of card space. Size B target: 80 columns, about 6 rows of card space. Size B windows were 16 rows tall, so the combo card often overflowed the viewport; the rendered card PNG is the inspection source when the terminal still is clipped.

DeepSeek `opencode/deepseek-v4.1-flash-free` completed the earlier iTerm and Ghostty 80-col runs, then hit the free limit. Hy4 `opencode/hy4-flash-free` completed Ghostty 100 and Warp 100, then hit the free limit on Warp 80 and the iTerm foot card. Remaining runs used `opencode/iceman-free`, a free model that answered after Hy4 was capped. No subscription and no paid keys.

## PASS/FAIL

| Still | Terminal | Size | Model | Result |
| --- | --- | --- | --- | --- |
| `stills/iterm-a-100-combo.png` | iTerm2 | 100 cols, 38 rows (`stty 38 100`, look `term_cols` 100) | `opencode/deepseek-v4.1-flash-free` | PASS |
| `stills/iterm-b-80-combo.png` | iTerm2 | 80 cols, 16 rows (`stty 16 80`, look `term_cols` 80) | `opencode/deepseek-v4.1-flash-free` | FAIL |
| `stills/ghostty-a-100-combo.png` | Ghostty | 100 cols (`stty` at launch 35 99; look `term_cols` 100) | `opencode/hy4-flash-free` | PASS |
| `stills/ghostty-b-80-combo.png` | Ghostty | 80 cols, 16 rows (`stty 16 80`, look `term_cols` 80) | `opencode/deepseek-v4.1-flash-free` | FAIL |
| `stills/warp-a-100-combo.png` | Warp, signed out | 100 cols, 41 rows (`stty 41 100`; look `term_cols` 104, `term_rows` 41) | `opencode/hy4-flash-free` | PASS |
| `stills/warp-b-80-combo.png` | Warp, signed out | 80 cols, 16 rows (`stty 16 80`; look `term_cols` 84, `term_rows` 16) | `opencode/iceman-free` | FAIL |
| `stills/iterm-foot-card.png` | iTerm2 | 104 cols, 35 rows | `opencode/iceman-free` | PASS |

## Observations

### iTerm2, 100 columns — PASS

Model: DeepSeek V4.1 Flash Free. Card PNG `stills/iterm-a-100-card.png`.

- Contacts values on all 12 columns: 1.2K, 1.2K, 1.3K, 1.3K, 1.4K, 1.4K, 1.5K, 1.5K, 1.6K, 1.6K, 1.7K, 1.8K.
- Orders values on all 12 columns: 24K, 24.6K, 25.8K, 26.6K, 27.4K, 28.3K, 29K, 29.9K, 30.8K, 31.9K, 33.3K, 34.6K.
- No left axis.
- Rate axis on the right, 0% to 7%.
- Terminal still shows the full card above the reply and the input box.

### iTerm2, 80 columns — FAIL

Model: DeepSeek V4.1 Flash Free. Card PNG `stills/iterm-b-80-card.png`. The 16-row window clips the 21-row card; the terminal still shows the lower part of the card.

- Orders values are present on all 12 columns: 24K through 34.6K.
- Contacts columns have no numeric values. The contacts series is only short bars along the baseline.
- Left axis is present, labeled 0, 5k, 10k, 15k, 20k, 25k, 30k, 35k.
- Rate axis is on the right, 0% to 7%.
- Fails (a) and (b). Passes (c).

### Ghostty, 100 columns — PASS

Model: Hy4 flash Free, after DeepSeek hit the free limit (`stills/ghostty-a-100-deepseek-cap.png`). Card PNG `stills/ghostty-a-100-card.png`.

- Contacts values on all 12 columns: 1.2K, 1.3K, 1.2K, 1.3K, 1.4K, 1.4K, 1.5K, 1.6K, 1.5K, 1.7K, 1.7K, 1.8K.
- Orders values on all 12 columns: 24K, 24.8K, 25.5K, 26.3K, 27.1K, 26.9K, 28.2K, 29.1K, 29.6K, 31.2K, 32.8K, 34.6K.
- No left axis.
- Rate axis on the right, 0% to 7%.
- Terminal still shows the full card.

### Ghostty, 80 columns — FAIL

Model: DeepSeek V4.1 Flash Free. Card PNG `stills/ghostty-b-80-card.png`. The 16-row terminal still is scrolled to the prompt and does not show the card; the card PNG is the rendered chart.

- Orders values are present on all 12 columns: 24K, 24.8K, 25.7K, 26.6K, 27.5K, 28.4K, 29.4K, 30.4K, 31.4K, 32.4K, 33.5K, 34.6K.
- Contacts columns have no numeric values.
- Left axis is present, labeled 0 through 35k.
- Rate axis is on the right, 0% to 7%.
- Fails (a) and (b). Passes (c).

### Warp, 100 columns — PASS

Model: Hy4 flash Free. Status bar confirmed `Hy4 flash Free` before the prompt (`stills/warp-a-100-hy4c-start.png`). Card PNG `stills/warp-a-100-card.png`. Warp was signed out.

- Contacts values on all 12 columns: 1.2K, 1.4K, 1.4K, 1.5K, 1.5K, 1.6K, 1.6K, 1.7K, 1.7K, 1.8K, 1.8K, 1.8K.
- Orders values on all 12 columns: 24K, 25.2K, 26.1K, 27.3K, 26.8K, 28.2K, 27.9K, 30.1K, 31.5K, 32.6K, 33.8K, 34.6K.
- No left axis.
- Rate axis on the right, 0% to 7%.
- Terminal still shows the full card. A Warp clipboard banner sits over the top-right chrome and does not cover the plotted values.
- `stty` was 41 100. The card call recorded `term_cols` 104.

### Warp, 80 columns — FAIL

Model: Iceman Free. Hy4 and Flint 1.1 Free both hit the free-limit modal on this window before a card was drawn. Status bar confirmed `Iceman Free` before the prompt (`stills/warp-b-80-iceman-start.png`). Card PNG `stills/warp-b-80-card.png`. `stty` was 16 80. The short window produced an 8-row card.

- Orders values are present on all 12 columns: 24K, 25K, 26K, 27K, 28K, 29K, 30K, 30.9K, 31.8K, 32.7K, 33.7K, 34.6K.
- Contacts columns have no numeric values. Contacts appear only as short cyan bars at the baseline.
- Left axis is present, labeled 0, 5k, 10k, 15k, 20k, 25k, 30k, 35k.
- Rate axis is on the right, 0% to 7%.
- Fails (a) and (b). Passes (c).
- The terminal still, after scrolling up, shows the small card in the viewport. The clipboard banner covers the top of that card, so the card PNG is the value and axis inspection.

### iTerm2 foot card — PASS

Model: Iceman Free. Hy4 hit the free-limit modal before a card (`stills/iterm-foot-hy4-start.png` shows Hy4 pinned; the follow-up prompt hit the cap). Status bar confirmed `Iceman Free` (`stills/iterm-foot-iceman-start.png`).

- Prompt asked for a small card typed at the foot of the window saying Foot check.
- The still shows a small dark card titled Foot check, with value 1, fully drawn.
- The card sits above the reply line and cleanly above the input box. The card does not overlap or clip the input box.
- Card render: `stills/iterm-foot-card-render.png`.

## Summary

- 100-column combo cards in iTerm2, Ghostty, and Warp: PASS. Every contacts value and every orders value is labeled, there is no left axis, and the rate axis is on the right.
- 80-column combo cards in iTerm2, Ghostty, and Warp: FAIL. Each rendered card keeps a left axis and drops the contacts value labels. Orders values remain labeled, and the rate axis stays on the right.
- iTerm2 foot card: PASS. The small card sits cleanly above the input box.
