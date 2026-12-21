# Tiles v0.3.2 release gate VM2 — Terminal.app, Ghostty, iTerm2

- Repo: https://github.com/tileshq/tiles
- Gate commit: `8362d419604de514e265fa05eed4fce12cbcbbda`
- HEAD verified: `git rev-parse HEAD` printed `8362d419604de514e265fa05eed4fce12cbcbbda`
- Build: `HOME=/Users/lume cargo build --release` → `tiles 0.0.0 (intent schema 1)`
- Binary: `/Users/lume/agent/repos/tiles/target/release/tiles`
- Each `tiles` run used a fresh scratch `HOME`
- kitty skipped; no sign-in; no paid keys; stills only
- Branch for this record: `scratch/grok-mac-v032-gate-vm2`

## Environment

| Item | Value |
| --- | --- |
| macOS | 26.6.2 (25G83), Apple Silicon |
| Display | 1280×800 stills via `screencapture` |
| Terminal.app | macOS system Terminal |
| Ghostty | 1.4.0 |
| iTerm2 | 3.7.10 |
| OpenCode | v2.6.6 launcher (`--standalone`) |
| Models | `opencode/deepseek-v4.1-flash-free` hit the daily free cap; live cards used `opencode/hy4-flash-free` until that cap was also reached |

OpenCode 2.6.6 rejects `--model` on the TUI root command:

```
ERROR
  Unrecognized flag: --model in command opencode
```

Still: `stills/ghostty-model-flag-rejected.png`. Live sessions pinned the free model in the scratch HOME `~/.config/opencode/opencode.json` and ran `tiles run opencode --auto`.

## PASS/FAIL table

| Check | Result | Proof |
| --- | --- | --- |
| HEAD is `8362d419604de514e265fa05eed4fce12cbcbbda` | PASS | `logs/00-build-and-sha.log` |
| `cargo build --release` | PASS | `logs/00-build-and-sha.log`; `tiles --version` printed `tiles 0.0.0 (intent schema 1)` |
| Terminal.app `tiles check` | PASS | exit 0; `logs/terminal/check.txt`; still `stills/terminal-check-setup.png` |
| Terminal.app `tiles setup --dry-run` | PASS | exit 0; `logs/terminal/setup-dry-run.txt`; still `stills/terminal-check-setup.png` |
| Ghostty `tiles check` | PASS | exit 0; `logs/ghostty/check.txt`; still `stills/ghostty-check-setup.png` |
| Ghostty `tiles setup --dry-run` | PASS | exit 0; `logs/ghostty/setup-dry-run.txt`; still `stills/ghostty-check-setup.png` |
| iTerm2 `tiles check` | PASS | exit 0; `logs/iterm/check.txt`; still `stills/iterm-check-setup.png` |
| iTerm2 `tiles setup --dry-run` | PASS | exit 0; `logs/iterm/setup-dry-run.txt`; still `stills/iterm-check-setup.png` |
| OpenCode 2.6.6 `--model` on TUI | noted | `Unrecognized flag: --model in command opencode`; still `stills/ghostty-model-flag-rejected.png` |
| DeepSeek free model | capped | still `stills/ghostty-deepseek-free-limit.png`: `You've used today's free messages.` Fell back to `opencode/hy4-flash-free`. No subscribe, no sign-in. |
| Ghostty combo chart at 100 columns | FAIL | Card `09ea92` at `term_cols` 100. Paired columns with values, rate axis on the right from 0%. Month labels written: Jan, Mar, May, Jul, Sep, Nov only. Feb, Apr, Jun, Aug, Oct, Dec missing. Stills `stills/ghostty-combo-chart.png`, `stills/ghostty-combo-chart-scrolled.png`, card `stills/ghostty-combo-card-09ea92.png`. Call `logs/cards/09ea92.call.json`. |
| Ghostty foot card above input box | PASS | After 45 filler lines, small column card `669838` sits above the reply and the input box. Stills `stills/ghostty-foot-card.png`, `stills/ghostty-foot-card-scrolled.png`. Card `stills/ghostty-foot-card-669838.png`. |
| iTerm2 combo chart at 100 columns | FAIL | Session `stty` 36 100, `TILES_COLS=100`. Card `37f706` labels every month Jan–Dec and draws the rate axis on the right from 0%. Contacts values are written (`1.2K` … `2.5K`). Orders columns have no values. Still `stills/iterm-combo-chart.png`; card `stills/iterm-combo-card-37f706.png`; zoom `stills/iterm-combo-card-plot-zoom.png`. Call `logs/cards/37f706.call.json`. |
| iTerm2 foot card above input box | FAIL | After the combo chart and 45 filler lines, `opencode/hy4-flash-free` hit the daily free cap. No foot card was drawn. Stills `stills/iterm-hy4-free-limit.png`, `stills/iterm-hy4-after-dismiss.png`. No subscribe, no sign-in. |

## Terminal.app `tiles check` (verbatim)

```
pass version: tiles 0.0.0, built from source (no release tag)
pass terminal: apple-terminal, route text (TERM_PROGRAM=Apple_Terminal); cards show in a window beside the terminal
pass graphics: kitty not asked, sixel no; the window beside the terminal needs neither
pass cell size: TILES_CELL_PX=14x30, from the window size, read as points (cell-size reply: none; window size: 7x15 per cell, read as points 14x30)
pass scale: 2 device px per CSS px, the default; the terminal reported no scale
pass rows: the text route needs no TILES_ROWS
pass motion: no entrance on the text route
pass opencode: /Users/lume/.opencode/bin/opencode, shown in the window beside the terminal
pass opencode server: OpenCode 2.6.6 runs as a background service, so tiles run starts it with --standalone to load Tiles in each session; tested with 2.0.32
pass theme: dark, the default, for every coding tool
pass cards: /tmp/tiles-gate-vm2/homes/terminal.AAtlKD/Library/Caches/tiles/cards, 0 saved
```

## Terminal.app `tiles setup --dry-run` (verbatim)

```
Tiles 0.0.0 setup
  Tiles on PATH  (installed)
  Terminal       (apple-terminal: nothing to set up)
  Pictures       (cards will not draw inline here; tiles doctor says how they open)
  Claude Code    (skipped: not on PATH)
  Codex          (skipped: not on PATH)
  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)
  Pi             (skipped: not on PATH)
  Shell          (would add Tiles to zsh: opencode, typed in a new terminal tab, starts with Tiles)
  Omni           (not connected; optional, see tiles omni --help)
Dry run: nothing changed.
```

## Ghostty `tiles check` (verbatim)

```
pass version: tiles 0.0.0, built from source (no release tag)
pass terminal: ghostty, route kitty-placeholders (TERM_PROGRAM=ghostty)
pass graphics: kitty yes, sixel no, for the kitty-placeholders route
pass cell size: TILES_CELL_PX=8x17, from the terminal's cell-size reply (cell-size reply: 8x17; window size: 8x17 per cell, read as points 16x34)
pass scale: 2 device px per CSS px, the default; the terminal reported no scale
pass rows: the kitty-placeholders route scrolls a whole card except Pi's own, which Pi draws within the window, so it needs no TILES_ROWS
pass motion: no entrance on the kitty-placeholders route
pass opencode: /Users/lume/.opencode/bin/opencode, drawn by tiles run
pass opencode server: OpenCode 2.6.6 runs as a background service, so tiles run starts it with --standalone to load Tiles in each session; tested with 2.0.32
pass theme: dark, the default, for every coding tool
pass cards: /tmp/tiles-gate-vm2/homes/ghostty.fEpw2y/Library/Caches/tiles/cards, 0 saved
```

## Ghostty `tiles setup --dry-run` (verbatim)

```
Tiles 0.0.0 setup
  Tiles on PATH  (installed)
  Terminal       (ghostty: nothing to set up)
  Claude Code    (skipped: not on PATH)
  Codex          (skipped: not on PATH)
  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)
  Pi             (skipped: not on PATH)
  Shell          (would add Tiles to zsh: opencode, typed in a new terminal tab, starts with Tiles)
  Omni           (not connected; optional, see tiles omni --help)
Dry run: nothing changed.
```

## iTerm2 `tiles check` (verbatim)

```
pass version: tiles 0.0.0, built from source (no release tag)
pass terminal: iterm2, route kitty-placeholders (TERM_PROGRAM=iTerm.app)
pass graphics: kitty yes, sixel yes, for the kitty-placeholders route
pass cell size: TILES_CELL_PX=7x17, from the terminal's cell-size reply (cell-size reply: 7x17; window size: 7x17 per cell, as device px 7x17)
pass scale: 1 device px per CSS px, from the terminal's ReportCellSize answer
pass rows: the kitty-placeholders route scrolls a whole card except Pi's own, which Pi draws within the window, so it needs no TILES_ROWS
pass motion: no entrance on the kitty-placeholders route
pass opencode: /Users/lume/.opencode/bin/opencode, drawn by tiles run
pass opencode server: OpenCode 2.6.6 runs as a background service, so tiles run starts it with --standalone to load Tiles in each session; tested with 2.0.32
pass theme: dark, the default, for every coding tool
pass cards: /tmp/tiles-gate-vm2/homes/iterm.NjTQSX/Library/Caches/tiles/cards, 0 saved
```

## iTerm2 `tiles setup --dry-run` (verbatim)

```
Tiles 0.0.0 setup
  Tiles on PATH  (installed)
  Terminal       (iterm2: nothing to set up)
  Claude Code    (skipped: not on PATH)
  Codex          (skipped: not on PATH)
  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)
  Pi             (skipped: not on PATH)
  Shell          (would add Tiles to zsh: opencode, typed in a new terminal tab, starts with Tiles)
  Omni           (not connected; optional, see tiles omni --help)
Dry run: nothing changed.
```

## Live OpenCode notes

- Ghostty combo ask: `contacts and orders as columns with contact rate as a line, Jan to Dec 2026`
- Ghostty foot ask, after 45 numbered filler lines: `chart our weekly signups: W1 412, W2 431, W3 298, W4 447, W5 463, W6 489`
- iTerm2 used the same two asks at `stty` 36 100
- Ghostty combo card months in the call were `Jan`…`Dec`, not `2026-01`…`2026-12`
- iTerm2 combo card months were also `Jan`…`Dec`; that card labelled every month
- iTerm2 OpenCode used the light terminal background; the drawn card itself is dark
