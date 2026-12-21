# Row 70 regression: v0.3.1 and pre-PR-144 `90196558` vs VM3 `00126bb0`

- Branch: `scratch/grok-mac-v032-rows-vm3b`
- Parent SHA: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- Builds:
  - v0.3.1 release binary from `tileshq/tiles` GitHub Releases. `logs/versions.txt`: `tiles 0.3.1 (intent schema 1)`. Tarball sha256 `385e20692e9e870c1e5dc691e441c72ca50018cd525dbdcd22742d82d7e76da6` (`logs/SHA256SUMS`).
  - Pre-PR-144 main: `cargo build --release` at `90196558ce679019a172fa9d0020eba7d69583da` with `HOME=/Users/lume`. `logs/cargo-build-90196558.log` ends `Finished \`release\` profile [optimized] target(s) in 27.95s` / `EXIT:0`. Binary reports `tiles 0.0.0 (intent schema 1)`.
- Agent: OpenCode 1.19.6. Command: `tiles run opencode --model <model> --auto`.
- Model: `opencode/deepseek-v4.1-flash-free` on v0.3.1 Rex, v0.3.1 Warp, and `90196558` Rex. `90196558` Warp hit the DeepSeek free cap (`stills/pre-warp-cap-dismiss.png`) and used `opencode/hy4-flash-free`. A later clean hy4 rerun also capped (`stills/pre-warp-hy4b-capped.png`). No subscribe.
- Kitty skipped. Stills only. Warp and Rex stayed signed out. No paid keys.
- Fresh scratch HOME per run (`logs/*-home.txt`). `TILES_UPDATE_CHECK=off`.
- Prompt: `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
- Wheel: 10 fast bursts (gap 0.04 s) and 10 slow bursts (gap 0.35 s), up and down, still about every 100 ms. Timing JSON in each burst folder.

## Size

| Run | `stty size` | Trace |
|---|---|---|
| v0.3.1 Rex | `35 52` (`logs/v031-rex-stty.txt`, `stills/v031-rex-stty-before.png`) | `logs/v031-rex-trace.txt`: `35 rows by 52 columns` |
| v0.3.1 Warp | `52 100` (`logs/v031-warp-stty.txt`, `stills/v031-warp-stty-before.png`) | `logs/v031-warp-trace.txt`: started `52 rows by 100 columns`, resized to 104 / 99 / 101, then `resized to 52 by 100` before the card. A later `resized to 52 by 104` is after the bursts |
| `90196558` Rex | `35 52` (`logs/pre-rex-stty.txt`, `stills/pre-rex-stty-tune.png`) | `logs/pre-rex-trace.txt`: `35 rows by 52 columns` |
| `90196558` Warp | `52 100` (`logs/pre-warp-hy4-stty.txt`, live pty `logs/pre-warp-hy4-stty-live.txt`, `stills/pre-warp-hy4-stty-before.png`) | `logs/pre-warp-hy4-trace.txt`: started `52 rows by 100 columns`, resized to 104, restored to 100. Later 104/100 lines are tab switches after the bursts |

VM3 Warp did not reach 52x100. VM3 trace opened `41 rows by 52 columns`, then `resized to 41 by 56`.

## Answers

### 1. In Rex, does the settled card show a column of `5]` (or other stray characters) beside it?

| Build | Answer | Proof |
|---|---|---|
| v0.3.1 | YES. A column of `25]`, not `5]`, sits beside the settled card | `stills/v031-rex-settled.png`, `stills/v031-rex-after-bursts.png`. Card json `logs/cards/cards-6f5be0.json`: `"cols":16,"rows":25` |
| `90196558` | NO. Settled revenue card has no `5]` or `25]` column | `stills/pre-rex-settled.png`, `stills/pre-rex-after-bursts.png`, `stills/pre-rex-back-bottom.png` |
| VM3 `00126bb0` | YES. A column of `5]` sits beside both charts | `stills/vm3-ref/row70-rex-after-slow.png`, `stills/vm3-ref/row70-rex-before-bursts.png` |

Side-by-side: `stills/compare-rex-settled.png`.

### 2. In Warp and Rex, do torn or doubled cards appear during wheel bursts?

| Build | Terminal | Answer | Proof |
|---|---|---|---|
| v0.3.1 | Rex 35x52 | YES | Fast unique frames 6 of 24. `stills/v031-rex-wheel-fast/v031-rex-wheel-fast-002.png` shows three stacked bar charts, a doubled line chart, and the `25]` column. `stills/v031-rex-wheel-fast/v031-rex-wheel-fast-013.png` shows a doubled line chart |
| v0.3.1 | Warp 52x100 | NO, not observed | Fast 24 stills, unique 1. Slow 85 stills, unique 1. Burst hashes match `stills/v031-warp-settled.png`. The 27-row card and reply fit in 52 rows, so the view did not move |
| `90196558` | Rex 35x52 | YES | Fast unique 8 of 23. Slow unique 10 of 85. `stills/pre-rex-wheel-fast/pre-rex-wheel-fast-003.png` shows a torn bar fragment `W1 120` and the revenue card overlapping the signups card |
| `90196558` | Warp 52x100 | NO, not observed during wheel | Fast 23 stills, unique 1. Slow 85 stills, unique 1. Hashes match `stills/pre-warp-settled.png`. Synthetic wheel did not move this Warp view. Page Up did move it: `stills/pre-warp-pageup.png` shows the stacked card intact, with the lower revenue chart clipped by the viewport |
| VM3 `00126bb0` | Rex | YES | `stills/vm3-ref/row70-rex-wheel-fast-002.png`, `stills/vm3-ref/row70-rex-wheel-slow-002.png` |
| VM3 `00126bb0` | Warp at 41x56 | YES | `stills/vm3-ref/row70-warp2-slow-508.png`, `stills/vm3-ref/row70-warp2-keys-fast-004.png` |

Side-by-side: `stills/compare-rex-tear.png`, `stills/compare-warp-tear.png`.

### 3. In Warp and Rex, do stray `W1`–`W4` labels (or stray border/axis rows) land over reply text during bursts?

| Build | Terminal | Answer | Proof |
|---|---|---|---|
| v0.3.1 | Rex | YES | `stills/v031-rex-wheel-slow/v031-rex-wheel-slow-043.png` places an extra bar chart and leftover `Weekly revenue rose to 18 in W4` over the reply. `v031-rex-wheel-fast-013.png` places the lower chart over the reply |
| v0.3.1 | Warp | NO, not observed | Settled and every burst still show the reply under the intact side-by-side card: `stills/v031-warp-settled.png` |
| `90196558` | Rex | YES | `stills/pre-rex-wheel-slow/pre-rex-wheel-slow-047.png` places axis row `W1 W2 W3 W4` and a second small line chart over the reply |
| `90196558` | Warp | NO, not observed during wheel | Burst stills match the settled frame. `stills/pre-warp-settled.png` and `stills/pre-warp-pageup.png` keep the reply under the card |
| VM3 `00126bb0` | Rex | YES | Torn card pieces land over the prompt in `stills/vm3-ref/row70-rex-wheel-fast-002.png` |
| VM3 `00126bb0` | Warp at 41x56 | YES | `stills/vm3-ref/row70-warp2-keys-fast-020.png` shows `W1 W2 W3 W4` on the reply text |

Side-by-side: `stills/compare-rex-stray.png`, `stills/compare-warp-axis.png`.

## Comparison table vs VM3 `00126bb0`

| Build | Terminal | Settled stray column | Torn or doubled during wheel | Stray W labels / axis over reply during bursts |
|---|---|---|---|---|
| v0.3.1 | Rex 35x52 | YES, `25]` (`v031-rex-settled.png`) | YES (`v031-rex-wheel-fast-002.png`) | YES (`v031-rex-wheel-slow-043.png`) |
| v0.3.1 | Warp 52x100 | n/a (Warp). Settled card intact | NO observed; wheel unique 1, view did not move | NO observed |
| `90196558` | Rex 35x52 | NO (`pre-rex-settled.png`) | YES (`pre-rex-wheel-fast-003.png`) | YES (`pre-rex-wheel-slow-047.png`) |
| `90196558` | Warp 52x100 | n/a (Warp). Settled card intact, top clipped | NO observed; wheel unique 1, view did not move. Page Up still intact | NO observed |
| VM3 `00126bb0` | Rex 35x52 | YES, `5]` (`row70-rex-after-slow.png`) | YES (`row70-rex-wheel-fast-002.png`) | YES (torn pieces over the prompt) |
| VM3 `00126bb0` | Warp 41x56, not 52x100 | n/a (Warp) | YES (`row70-warp2-slow-508.png`) | YES (`row70-warp2-keys-fast-020.png`) |

## Notes

- v0.3.1 drew one dashboard card in both terminals. `90196558` Rex drew two separate cards (`896190` signups, `e75e65` revenue). The lower card still sat above the reply. `90196558` Warp drew dashboard `d14131`, 49 cols by 41 rows.
- The completed `90196558` Warp prompt ended with a stray `q`, visible in `stills/pre-warp-pageup.png`. The exact-prompt rerun capped before a card.
- Warp mouse reporting and scroll reporting were checked on during the official bursts. Later View-menu recovery left reporting off; that was after the burst stills.
- No PR. Nothing pushed to `main`. Nothing deployed to tileshq.dev.
