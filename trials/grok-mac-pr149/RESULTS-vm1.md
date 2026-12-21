# PR 149 VM1 results (Ghostty + iTerm2)

Clean-room macOS test of `tileshq/tiles` PR 149: OpenCode card stops above OpenCode's input box.

## Environment

| Item | Value |
| --- | --- |
| Machine | Apple Silicon Mac cloud VM (`arm64`) |
| macOS | 26.6.2 (25G83) |
| Ghostty | 1.4.0 (stable, Metal) |
| iTerm2 | 3.7.10 |
| OpenCode | 1.19.6 |
| kitty | skipped |
| PR commit | `6797961595ca0ff2368ef34a83899c70c2b6883d` |
| MAIN commit (`origin/main`) | `33e0c6b03b968e613efc0755afa13f803fabf4e0` |
| PR binary | `/tmp/tiles-pr149` sha256 `16f236c90ee18a01cd0df689c4368cc532c9e7d4f5330179e87bb33ad417dcf9` |
| MAIN binary | `/tmp/tiles-main` sha256 `f5a611932ca129b0ab4d87a0cb9202a093fee3b7becc83054f0520a9774c4892` |
| Binary version string | `tiles 0.0.0 (intent schema 1)` for both |
| Branch | `scratch/grok-mac-pr149-vm1` |

Each run used a fresh scratch window, a fresh scratch `HOME`, and `TILES_UPDATE_CHECK=off`. System theme was set with `~/.config/opencode/tui.json` `"theme": "system"`. Stills only.

## Models

Preferred model: `opencode/deepseek-v4.1-flash-free`. Fallback: `opencode/hy4-flash-free` when DeepSeek was free-limited. No sign-in or paid API keys were used.

| Run | Model |
| --- | --- |
| Ghostty default PR | `opencode/hy4-flash-free` |
| Ghostty default MAIN | `opencode/hy4-flash-free` |
| Ghostty system PR | `opencode/hy4-flash-free` |
| Ghostty system MAIN | `opencode/hy4-flash-free` |
| iTerm2 default PR | `opencode/hy4-flash-free` |
| iTerm2 default MAIN | `opencode/deepseek-v4.1-flash-free` |
| iTerm2 system PR | `opencode/deepseek-v4.1-flash-free` |
| iTerm2 system MAIN | `opencode/deepseek-v4.1-flash-free` |

Ghostty runs and iTerm2 default PR used Hy4 after DeepSeek hit the free-usage cap. Later iTerm2 runs used DeepSeek after it became available again. Two TUI attempts for iTerm2 system MAIN showed `Free usage exceeded` / the OpenCode Go dialog; both allowed models then answered a credential-free `opencode run` probe, and the recorded MAIN run completed on DeepSeek.

## Pass criteria

For every still after the card's first row:

1. Card bottom edge is above the input box top row, and the input box left border and text are whole.
2. Once the card first shows, it stays drawn (no vanish), including 0.2s–0.8s.

## Summary table

| Terminal | Theme | Binary | Bottom edge / input box | No vanish / flicker | Result |
| --- | --- | --- | --- | --- | --- |
| Ghostty | default | PR | PASS | PASS | **PASS** |
| Ghostty | default | MAIN | PASS | PASS | **PASS** |
| Ghostty | system | PR | PASS | PASS | **PASS** |
| Ghostty | system | MAIN | PASS | PASS | **PASS** |
| iTerm2 | default | PR | PASS | PASS | **PASS** |
| iTerm2 | default | MAIN | PASS | PASS | **PASS** |
| iTerm2 | system | PR | PASS | PASS | **PASS** |
| iTerm2 | system | MAIN | PASS | PASS | **PASS** |

On this VM, MAIN also kept the card above the input box and did not vanish in the captured stills. PR 149 passed every checked still.

System theme was confirmed: the input box had no colour of its own (Ghostty: dark terminal chrome; iTerm2: light gray bar on a light pane).

## Still-by-still observations

Timestamps are seconds after the card's first row (`t=0.0s`). Paths are relative to `trials/grok-mac-pr149/`.

### Ghostty default PR — PASS — `opencode/hy4-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/ghostty-default-pr-t0.000.png` | First card row above input; input whole | drawn |
| 0.181 | `stills/ghostty-default-pr-t0.181.png` | Card title above input; input whole | drawn |
| 0.362 | `stills/ghostty-default-pr-t0.362.png` | Card above input; input whole | drawn |
| 0.636 | `stills/ghostty-default-pr-t0.636.png` | Card above input; input whole | drawn |
| 0.824 | `stills/ghostty-default-pr-t0.824.png` | Card above input; input whole | drawn |
| 1.018 | `stills/ghostty-default-pr-t1.018.png` | Card above input; input whole | drawn |

### Ghostty default MAIN — PASS — `opencode/hy4-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/ghostty-default-main-t0.000.png` | First card row above input; input whole | drawn |
| 0.180 | `stills/ghostty-default-main-t0.180.png` | Card title above input; input whole | drawn |
| 0.360 | `stills/ghostty-default-main-t0.360.png` | Card above input; input whole | drawn |
| 0.645 | `stills/ghostty-default-main-t0.645.png` | Card above input; input whole | drawn |
| 0.839 | `stills/ghostty-default-main-t0.839.png` | Card above input; input whole | drawn |
| 1.031 | `stills/ghostty-default-main-t1.031.png` | Card above input; input whole | drawn |

### Ghostty system PR — PASS — `opencode/hy4-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/ghostty-system-pr-t0.000.png` | Thin first card row above input; input whole | drawn |
| 0.190 | `stills/ghostty-system-pr-t0.190.png` | Thin first card row still above input; input whole | drawn |
| 0.376 | `stills/ghostty-system-pr-t0.376.png` | Card title above input; input whole | drawn |
| 0.563 | `stills/ghostty-system-pr-t0.563.png` | Card above input; input whole | drawn |
| 0.844 | `stills/ghostty-system-pr-t0.844.png` | Card above input; input whole | drawn |
| 1.030 | `stills/ghostty-system-pr-t1.030.png` | Card above input; input whole | drawn |

### Ghostty system MAIN — PASS — `opencode/hy4-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/ghostty-system-main-t0.000.png` | Thin first card row above input; input whole | drawn |
| 0.243 | `stills/ghostty-system-main-t0.243.png` | Card title above input; input whole | drawn |
| 0.367 | `stills/ghostty-system-main-t0.367.png` | Card above input; input whole | drawn |
| 0.611 | `stills/ghostty-system-main-t0.611.png` | Card above input; input whole | drawn |
| 0.744 | `stills/ghostty-system-main-t0.744.png` | Card above input; input whole | drawn |
| 1.006 | `stills/ghostty-system-main-t1.006.png` | Card above input; input whole | drawn |

### iTerm2 default PR — PASS — `opencode/hy4-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/iterm2-default-pr-t0.000.png` | First row `[tile:e309…]` above input; input whole | drawn |
| 0.208 | `stills/iterm2-default-pr-t0.208.png` | Card picture above input; leftover `[tile` under card, still above input | drawn |
| 0.418 | `stills/iterm2-default-pr-t0.418.png` | Card above input; leftover `[tile` under card, still above input | drawn |
| 0.637 | `stills/iterm2-default-pr-t0.637.png` | Card above input; leftover `[tile:e30994` under card, still above input | drawn |
| 0.748 | `stills/iterm2-default-pr-t0.748.png` | Full card above input; input whole | drawn |
| 0.966 | `stills/iterm2-default-pr-t0.966.png` | Full card above input; input whole | drawn |

### iTerm2 default MAIN — PASS — `opencode/deepseek-v4.1-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/iterm2-default-main-t0.000.png` | First card rows above input; leftover `[tile:` under card, still above input | drawn |
| 0.211 | `stills/iterm2-default-main-t0.211.png` | Card above input; leftover `[tile:` under card, still above input | drawn |
| 0.425 | `stills/iterm2-default-main-t0.425.png` | Card above input; leftover `[tile:` under card, still above input | drawn |
| 0.639 | `stills/iterm2-default-main-t0.639.png` | Full card above input; input whole | drawn |
| 0.747 | `stills/iterm2-default-main-t0.747.png` | Full card above input; input whole | drawn |
| 0.959 | `stills/iterm2-default-main-t0.959.png` | Full card above input; input whole | drawn |

### iTerm2 system PR — PASS — `opencode/deepseek-v4.1-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/iterm2-system-pr-t0.000.png` | Thin first card row above input; input whole | drawn |
| 0.239 | `stills/iterm2-system-pr-t0.239.png` | Card title above input; leftover `[tile:c08` under card, still above input | drawn |
| 0.399 | `stills/iterm2-system-pr-t0.399.png` | Card above input; leftover `[tile:c08` under card, still above input | drawn |
| 0.561 | `stills/iterm2-system-pr-t0.561.png` | Card above input; leftover `[tile:c08f6b 11/` under card, still above input | drawn |
| 0.816 | `stills/iterm2-system-pr-t0.816.png` | Full card above input; input whole | drawn |
| 0.976 | `stills/iterm2-system-pr-t0.976.png` | Full card above input; input whole | drawn |

### iTerm2 system MAIN — PASS — `opencode/deepseek-v4.1-flash-free`

| t | Still | Bottom edge / input | Vanish |
| --- | --- | --- | --- |
| 0.000 | `stills/iterm2-system-main-t0.000.png` | Thin first card row above input; input whole | drawn |
| 0.163 | `stills/iterm2-system-main-t0.163.png` | Card title above input; leftover `[t` under card, still above input | drawn |
| 0.412 | `stills/iterm2-system-main-t0.412.png` | Card above input; leftover `[t` under card, still above input | drawn |
| 0.581 | `stills/iterm2-system-main-t0.581.png` | Card above input; leftover `[tile:198006` under card, still above input | drawn |
| 0.826 | `stills/iterm2-system-main-t0.826.png` | Card above input; leftover `[tile:198006` under card, still above input | drawn |
| 0.990 | `stills/iterm2-system-main-t0.990.png` | Card above input; leftover `[tile:198006 14` under card, still above input | drawn |

## Notes

- Both binaries used the kitty-placeholders route in Ghostty and iTerm2 (`TILES_TRACE`).
- iTerm2 stills include the OpenCode sidebar. The card stayed in the conversation pane, above the input box.
- Some iTerm2 frames show a leftover `[tile:…]` placeholder under the card. That text stayed above the input box and did not overwrite the input border or text.
- Logs: `logs/<terminal>-<theme>-<binary>.{log,json,trace,session.log}`.
