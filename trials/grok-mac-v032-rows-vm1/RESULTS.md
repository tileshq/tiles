# Tiles v0.3.2 macOS cloud test VM1 — rows 68 and 71

- Repo: https://github.com/tileshq/tiles
- SHA: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- Build: `HOME=/Users/lume cargo build --release` → `tiles 0.0.0 (intent schema 1)`
- Binary: `/Users/lume/agent/repos/tiles/target/release/tiles`
- Scratch HOME: a fresh `mktemp` directory for every `tiles` run
- kitty: skipped
- Sign-in: none. Warp stayed signed out via Skip / Skip for now
- Paid keys / secrets: none
- Stills only: no screen recording
- Branch for this record: `scratch/grok-mac-v032-rows-vm1`

## Environment

| Item | Value |
| --- | --- |
| iTerm2 | 3.7.10 |
| Ghostty | 1.4.0 |
| Warp | 0.2026.12.16.08.18.00, signed out |
| Terminal.app | macOS system Terminal |
| OpenCode | v2.6.6 launcher (`--standalone`) |
| Display | 1280×800, iTerm2 `ReportCellSize 1.0 px a point` |

## PASS/FAIL table

| Check | Result | Proof |
| --- | --- | --- |
| HEAD is `00126bb009f297ed59c68fbef5e5876f22bb2e4c` | PASS | `git rev-parse HEAD` printed `00126bb009f297ed59c68fbef5e5876f22bb2e4c` |
| `cargo build --release` | PASS | `target/release/tiles --version` printed `tiles 0.0.0 (intent schema 1)` |
| Row 68 iTerm2 cold launch 01, second `tiles doctor` | PASS | `logs/iterm-01-doctor2.txt`: `answers: XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes, cell 7x17 px, ReportCellSize 1.0 px a point, light background`. Still `stills/iterm-01-doctor2.png` shows that line and no `^[_Gi=31`, `_Gi=31`, or `[?64;` |
| Row 68 iTerm2 cold launch 02, second `tiles doctor` | PASS | `logs/iterm-02-doctor2.txt` same answers line; `stills/iterm-02-doctor2.png` |
| Row 68 iTerm2 cold launch 03, second `tiles doctor` | PASS | `logs/iterm-03-doctor2.txt` same answers line; `stills/iterm-03-doctor2.png` |
| Row 68 iTerm2 cold launch 04, second `tiles doctor` | PASS | `logs/iterm-04-doctor2.txt` same answers line; `stills/iterm-04-doctor2.png` |
| Row 68 iTerm2 cold launch 05, second `tiles doctor` | PASS | `logs/iterm-05-doctor2.txt` same answers line; `stills/iterm-05-doctor2.png` |
| Row 68 iTerm2 cold launch 06, second `tiles doctor` | PASS | `logs/iterm-06-doctor2.txt` same answers line; `stills/iterm-06-doctor2.png` |
| Row 68 iTerm2 cold launch 07, second `tiles doctor` | PASS | `logs/iterm-07-doctor2.txt` same answers line; `stills/iterm-07-doctor2.png` |
| Row 68 iTerm2 cold launch 08, second `tiles doctor` | PASS | `logs/iterm-08-doctor2.txt` same answers line; `stills/iterm-08-doctor2.png` |
| Row 68 iTerm2 cold launch 09, second `tiles doctor` | PASS | `logs/iterm-09-doctor2.txt` same answers line; `stills/iterm-09-doctor2.png` |
| Row 68 iTerm2 cold launch 10, second `tiles doctor` | PASS | `logs/iterm-10-doctor2.txt` same answers line; `stills/iterm-10-doctor2.png` |
| Row 68 iTerm2 cold launch 11, second `tiles doctor` | PASS | `logs/iterm-11-doctor2.txt` same answers line; `stills/iterm-11-doctor2.png` |
| Row 68 iTerm2 cold launch 12, second `tiles doctor` | PASS | `logs/iterm-12-doctor2.txt` same answers line; `stills/iterm-12-doctor2.png` |
| Row 68 iTerm2 cold launch 13, second `tiles doctor` | PASS | `logs/iterm-13-doctor2.txt` same answers line; `stills/iterm-13-doctor2.png` |
| Row 68 iTerm2 cold launch 14, second `tiles doctor` | PASS | `logs/iterm-14-doctor2.txt` same answers line; `stills/iterm-14-doctor2.png` |
| Row 68 iTerm2 cold launch 15, second `tiles doctor` | PASS | `logs/iterm-15-doctor2.txt` same answers line; `stills/iterm-15-doctor2.png` |
| Row 68 iTerm2 cold launch 16, second `tiles doctor` | PASS | `logs/iterm-16-doctor2.txt` same answers line; `stills/iterm-16-doctor2.png` |
| Row 68 iTerm2 cold launch 17, second `tiles doctor` | PASS | `logs/iterm-17-doctor2.txt` same answers line; `stills/iterm-17-doctor2.png` |
| Row 68 iTerm2 cold launch 18, second `tiles doctor` | PASS | `logs/iterm-18-doctor2.txt` same answers line; `stills/iterm-18-doctor2.png` |
| Row 68 iTerm2 cold launch 19, second `tiles doctor` | PASS | `logs/iterm-19-doctor2.txt` same answers line; `stills/iterm-19-doctor2.png` |
| Row 68 iTerm2 cold launch 20, second `tiles doctor` | PASS | `logs/iterm-20-doctor2.txt` same answers line; `stills/iterm-20-doctor2.png` |
| Row 68 iTerm2: no raw reply text on any of the 20 stills | PASS | Vision OCR of `stills/iterm-01-doctor2.png` … `iterm-20-doctor2.png` found `kitty graphics yes`, `XTVERSION iTerm2`, and no `_Gi=31` / `[?64;` |
| Row 68 Ghostty cold start 01 | PASS | `logs/ghostty-01-doctor2.txt`: `terminal: ghostty, route kitty-placeholders (TERM_PROGRAM=ghostty)` and `answers: XTVERSION ghostty 1.4.0, kitty graphics yes, sixel no, cell 8x17 px, dark background`. Still `stills/ghostty-01-doctor2.png` |
| Row 68 Ghostty cold start 02 | PASS | `logs/ghostty-02-doctor2.txt` same terminal/answers; `stills/ghostty-02-doctor2.png` |
| Row 68 Ghostty cold start 03 | PASS | `logs/ghostty-03-doctor2.txt` same terminal/answers; `stills/ghostty-03-doctor2.png` |
| Row 68 Ghostty cold start 04 | PASS | `logs/ghostty-04-doctor2.txt` same terminal/answers; `stills/ghostty-04-doctor2.png` |
| Row 68 Ghostty cold start 05 | PASS | `logs/ghostty-05-doctor2.txt` same terminal/answers; `stills/ghostty-05-doctor2.png` |
| Row 68 Terminal.app cold start 01 | PASS | `logs/terminal-01-doctor2.txt`: `terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal)` and `answers: kitty graphics not asked, sixel no, dark background`. Still `stills/terminal-01-doctor2.png` |
| Row 68 Terminal.app cold start 02 | PASS | `logs/terminal-02-doctor2.txt` same terminal/answers; `stills/terminal-02-doctor2.png` |
| Row 68 Terminal.app cold start 03 | PASS | `logs/terminal-03-doctor2.txt` same terminal/answers; `stills/terminal-03-doctor2.png` |
| Row 68 Terminal.app cold start 04 | PASS | `logs/terminal-04-doctor2.txt` same terminal/answers; `stills/terminal-04-doctor2.png` |
| Row 68 Terminal.app cold start 05 | PASS | `logs/terminal-05-doctor2.txt` same terminal/answers; `stills/terminal-05-doctor2.png` |
| Row 68 Warp signed out via Skip | PASS | `stills/warp-skipped.png` shows Skip; `stills/warp-skip-for-now.png` shows the signed-out session (`New session`) with no account |
| Row 68 Warp cold start 01 | PASS | `logs/warp-01-doctor2.txt`: `terminal: warp, route kitty-precut (TERM_PROGRAM=WarpTerminal or WARP_*)` and `answers: XTVERSION Warp(v0.2026.12.16.08.18.stable_00), kitty graphics yes, sixel no, dark background`. Still `stills/warp-01-doctor2.png` |
| Row 68 Warp cold start 02 | PASS | `logs/warp-02-doctor2.txt` same terminal/answers; `stills/warp-02-doctor2.png` |
| Row 68 Warp cold start 03 | PASS | `logs/warp-03-doctor2.txt` same terminal/answers; `stills/warp-03-doctor2.png` |
| Row 68 Warp cold start 04 | PASS | `logs/warp-04-doctor2.txt` same terminal/answers; `stills/warp-04-doctor2.png` |
| Row 68 Warp cold start 05 | PASS | `logs/warp-05-doctor2.txt` same terminal/answers; `stills/warp-05-doctor2.png` |
| Row 68 Ghostty/Terminal/Warp stills have no raw reply text | PASS | OCR of all 15 `*-0N-doctor2.png` stills found no `_Gi=31` or `[?64;` |
| Row 68 `tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto` | FAIL | OpenCode 2.6.6 TUI rejected the flag. Still `stills/opencode-start.png` shows `ERROR` / `Unrecognized flag: --model in command opencode` |
| Row 68 OpenCode chart card draws in iTerm2 | PASS | After pinning `opencode/deepseek-v4.1-flash-free` in the scratch HOME and running `tiles run opencode --auto`, still `stills/opencode-chart-settled.png` shows the bar card `Signups peaked in W4 at 25, rebounding after a dip in W3`. Card file `stills/opencode-card-39e06e.png` |
| Row 68 OpenCode input box has no reply text | PASS | `stills/opencode-chart-settled.png` shows an empty input box with only the cursor. OCR of that still found no `_Gi=31` or `[?64;` |
| Row 68 `tiles doctor` time 1 in Terminal.app | PASS | `logs/terminal-time-1-time.txt`: `real 0.13` / `user 0.10` / `sys 0.03` |
| Row 68 `tiles doctor` time 2 in Terminal.app | PASS | `logs/terminal-time-2-time.txt`: `real 0.12` / `user 0.10` / `sys 0.02` |
| Row 68 `tiles doctor` time 3 in Terminal.app | PASS | `logs/terminal-time-3-time.txt`: `real 0.12` / `user 0.10` / `sys 0.02` |
| Row 68 `tiles doctor` time 4 in Terminal.app | PASS | `logs/terminal-time-4-time.txt`: `real 0.12` / `user 0.10` / `sys 0.02` |
| Row 68 `tiles doctor` time 5 in Terminal.app | PASS | `logs/terminal-time-5-time.txt`: `real 0.13` / `user 0.10` / `sys 0.02`. Still `stills/terminal-doctor-times.png` shows `real 0.12` and `real 0.13` |
| Row 71 `tiles check` in Terminal.app, terminal line | PASS | `logs/terminal-check.txt`: `pass terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); cards show in a window beside the terminal`. Still `stills/terminal-check.png` |
| Row 71 `tiles check` in Terminal.app, opencode line | PASS | `logs/terminal-check.txt`: `pass opencode: /Users/lume/.opencode/bin/opencode, shown in the window beside the terminal` |
| Row 71 `TILES_WINDOW=off tiles check` terminal line fails with reason | PASS | `logs/terminal-check-window-off.txt`: `fail terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); TILES_WINDOW is off, so replies give each card's file path` |
| Row 71 `TILES_WINDOW=off tiles check` opencode line fails with reason | PASS | `logs/terminal-check-window-off.txt`: `fail opencode: /Users/lume/.opencode/bin/opencode, text only, no card` |
| Row 71 `tiles check` in iTerm2, exact cell-size line | PASS | `logs/iterm-check.txt` and still `stills/iterm-check.png`: `pass cell size: TILES_CELL_PX=7x17, from the terminal's cell-size reply (cell-size reply: 7x17; window size: 7x17 per cell, as device px 7x17)` |

## Notes

- iTerm2 Apple Events from this VM timed out, so iTerm2 was driven with System Events keystrokes after `tell application "iTerm" to activate`. Each of the 20 launches quit iTerm2 fully (`pgrep iTerm2` empty) before the next cold start.
- OpenCode 2.6.6 does not accept `--model` on the TUI root command. The chart session used `tiles run opencode --auto` with `"model": "opencode/deepseek-v4.1-flash-free"` in the scratch HOME config. DeepSeek did not hit a cap, so `opencode/hy4-flash-free` was not needed. The TUI showed `DeepSeek V4.1 Flash 1214 Free`.
- Exact Terminal.app `tiles doctor` wall times: **0.13 s, 0.12 s, 0.12 s, 0.12 s, 0.13 s**.
- iTerm2 `tiles check` cell-size line, verbatim: `pass cell size: TILES_CELL_PX=7x17, from the terminal's cell-size reply (cell-size reply: 7x17; window size: 7x17 per cell, as device px 7x17)`
