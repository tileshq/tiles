# Row 70 Warp `41 56`: v0.3.1, `90196558`, and main `8362d419`

- Branch: `scratch/grok-mac-v032-rows-vm3c`
- Terminal: Warp, signed out. Mouse reporting and scroll reporting checked on (`stills/warp-view-menu.png`).
- Size: `stty size` printed `41 56` before each tiles run. Live OpenCode pty stayed `41 56` during each card and burst.
- Builds:
  - v0.3.1 release binary. `logs/versions.txt`: `tiles 0.3.1 (intent schema 1)`.
  - `90196558ce679019a172fa9d0020eba7d69583da` release binary. `tiles 0.0.0 (intent schema 1)`.
  - Main `8362d419604de514e265fa05eed4fce12cbcbbda`, `cargo build --release` with `HOME=/Users/lume`. `logs/cargo-build-8362d419.log` ends `Finished \`release\` profile [optimized] target(s) in 34.03s`. Binary reports `tiles 0.0.0 (intent schema 1)`.
- Agent: OpenCode 1.19.6. Command: `tiles run opencode --model <model> --auto`.
- Prompt: `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
- Input: 10 fast and 10 slow mouse-wheel bursts, then PageUp/PageDown, over the card. Still about every 100 ms. Fast gap 0.04 s, slow gap 0.35 s.
- Fresh scratch HOME per tiles run (`logs/*-home.txt`). `TILES_UPDATE_CHECK=off`. Kitty skipped. Stills only. No sign-in, no paid keys.

## Model

The same free model could not be used for all three builds. `opencode/deepseek-v4.1-flash-free` completed the v0.3.1 run, then capped on the first `90196558` attempt. Exact cap text in `logs/deepseek-cap.txt`:

`Free usage exceeded, subscribe to Go [retrying in ... attempt #1]`

Dialog: `Free limit reached. Subscribe to OpenCode Go for reliable access to the best open-source models for $10/month. https://opencode.ai/go`

Did not subscribe. `90196558` and main `8362d419` then used `opencode/hy4-flash-free`.

## Size

| Run | Shell `stty size` | Live pty | Trace |
|---|---|---|---|
| v0.3.1 | `41 56` (`logs/v031-stty.txt`, `stills/v031-stty-before.png`) | `41 56` (`logs/v031-stty-live.txt`) | `logs/v031-trace.txt`: started `41 rows by 56 columns`, resized to 60, restored `resized to 41 by 56` before the prompt |
| `90196558` hy4 | `41 56` (`logs/pre-hy4-stty.txt`, `stills/pre-hy4-stty-before.png`) | `41 56` (`logs/pre-hy4-stty-live.txt`) | `logs/pre-hy4-trace.txt`: started `41 rows by 56 columns`, resized to 60, restored `resized to 41 by 56` |
| `8362d419` | `41 56` (`logs/main-stty.txt`, `stills/main-stty-before.png`) | `41 56` before bursts (`logs/main-stty-before-bursts.txt`) and after (`logs/main-stty-after-bursts.txt`) | `logs/main-trace.txt`: started `41 rows by 56 columns`, resized to 60, restored `resized to 41 by 56` |

Shell `stty size` `41 56` was taken with the Warp file panel open at window width 740. OpenCode launch widened the pty to 60 columns. Window width 708 restored the live OpenCode pty to `41 56`.

## Side-by-side comparison

| Question | v0.3.1 | `90196558` | main `8362d419` |
|---|---|---|---|
| Torn or doubled cards during bursts | yes. `stills/v031-page-slow/v031-page-slow-043.png` shows a second partial bar chart and leftover `W1 W2 W3 W4` over a torn reply | yes. `stills/pre-page-fast/pre-page-fast-002.png` shows overlapping bar charts and a second `Signups peaked in W4` | yes. `stills/main-page-slow/main-page-slow-045.png` shows a second partial revenue chart under the revenue card. `stills/main-page-slow/main-page-slow-049.png` shows leftover chart rows and a second `W1 W2 W3 W4` axis |
| `W1`–`W4` or other card rows drawn over reply text | yes. `stills/v031-page-fast/v031-page-fast-013.png` shows leftover axis row `W1 W2 W3 W4` over the reply | yes. `stills/pre-page-fast/pre-page-fast-012.png` shows leftover bar `W1 120` drawn over the reply | yes. `stills/main-page-slow/main-page-slow-049.png` shows leftover revenue rows `10` and `W1 W2 W3 W4` over the torn reply. `stills/main-page-fast/main-page-fast-003.png` shows `[tile:89501f 08/2` over the reply |
| View actually moved | wheel: no. PageUp/PageDown: yes | wheel: no. PageUp/PageDown: yes | wheel: no. PageUp/PageDown: yes |
| Card `cols` from the card `.json` | 29 (`logs/cards/v031/4b021b.json`) | 31 (`logs/cards/pre-hy4/770e85.json`) | 47 and 48 (`logs/cards/main/e8b861.json` signups, `logs/cards/main/89501f.json` revenue) |
| Model used | `opencode/deepseek-v4.1-flash-free` | `opencode/hy4-flash-free` after the DeepSeek cap | `opencode/hy4-flash-free` |

## Burst counts

| Build | Wheel fast | Wheel slow | Page fast | Page slow |
|---|---|---|---|---|
| v0.3.1 | 23 stills, unique 1 | 83 stills, unique 1 | 22 stills, unique 4 | 85 stills, unique 6 |
| `90196558` | 24 stills, unique 1 | 86 stills, unique 1 | 19 stills, unique 5 | 82 stills, unique 4 |
| `8362d419` | 23 stills, unique 1 | 86 stills, unique 1 | 9 stills, unique 4 | 84 stills, unique 9 |

Wheel hashes matched each settled still: v0.3.1 `stills/v031-settled.png`, `90196558` `stills/pre-hy4-settled.png`, main `stills/main-settled.png`. After PageUp/PageDown the view returned to the settled frame on all three builds.

v0.3.1 wheel was retried after focusing the card (`stills/v031-wheel-fast2/`, 24 stills, unique 1). The view still did not move.

## Notes

- v0.3.1 and `90196558` each drew one dashboard card above the reply. Main `8362d419` drew two cards, `e8b861` (signups, 47 cols) and `89501f` (revenue, 48 cols). The settled main still shows the revenue card above the reply, with the signups card scrolled above the viewport.
- Call look on all three completed runs: `term_cols` 56, `term_rows` 41.
- Tears and card rows over reply text were observed on PageUp/PageDown frames. Wheel bursts left every still identical to the settled frame.
- No PR. Nothing pushed to `main`. Nothing deployed to tileshq.dev.
