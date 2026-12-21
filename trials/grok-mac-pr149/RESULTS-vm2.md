# PR 149 VM2 trial (Warp)

Clean-room macOS check of tileshq/tiles PR 149: the OpenCode card should stop above OpenCode's input box from its first frame.

## Environment

| Item | Value |
| --- | --- |
| macOS | 26.6.2 (25G83), Apple Silicon |
| Display | 1280×800 stills via `screencapture` |
| Terminal | Warp 0.2026.12.16.08.18.00 |
| Warp sign-in | Not signed in. Onboarding showed Create an account, then a browser sign-in page after an accidental Continue. No account was used. Skip opened an unsigned-in terminal, and every trial ran in that unsigned-in Warp session. iTerm2 fallback was not used. |
| kitty | Not used |
| OpenCode | 1.19.6 |
| Model | `opencode/deepseek-v4.1-flash-free` (available; no sign-in or API key prompt) |
| Themes | OpenCode default (no `tui.json`) and `system` (`~/.config/opencode/tui.json`) |
| Update check | `TILES_UPDATE_CHECK=off` |
| Scratch HOME | fresh `/tmp/grok-mac-pr149-vm2/<label>/home` per run |

Warp stills: `stills/warp-create-account.png`, `stills/warp-signin-gate.png`, `stills/warp-unsigned-terminal.png`.

## Commits and binaries

| Binary | Commit | Path | sha256 |
| --- | --- | --- | --- |
| PR | `6797961595ca0ff2368ef34a83899c70c2b6883d` | `/tmp/tiles-bins/tiles-pr` | `16f236c90ee18a01cd0df689c4368cc532c9e7d4f5330179e87bb33ad417dcf9` |
| MAIN | `33e0c6b03b968e613efc0755afa13f803fabf4e0` (`origin/main`) | `/tmp/tiles-bins/tiles-main` | `f5a611932ca129b0ab4d87a0cb9202a093fee3b7becc83054f0520a9774c4892` |

Both binaries report `tiles 0.0.0 (intent schema 1)`. Built with `cargo build --release -p tiles-cli` in `/tmp/t-pr149` and `/tmp/t-main`.

## Method

Each run used a new Warp window and a fresh scratch HOME:

1. `<binary> run opencode --model opencode/deepseek-v4.1-flash-free --auto`
2. `Write 60 numbered lines about weekly signups, no tools.`
3. `Chart monthly signups as columns with the conversion rate as a line: Jan 1200 3.1%, Feb 1350 3.4%, Mar 1280 3.0%, Apr 1500 3.8%, May 1620 4.1%, Jun 1700 4.4%`
4. Burst stills after the chart prompt. `t=0.0s` is the first burst frame whose dark-gray card panel jumped above the pre-chart baseline. Later stills are the nearest frames to 0.2, 0.4, 0.6, 0.8, and 1.0s.

Pass criteria applied to every timed still:

- The card's bottom edge stays above the input box's top row, and the input box's left border and text stay whole.
- Once the card first shows, it stays drawn. No timed still loses the card, including 0.2s through 0.8s.

## Pass/fail

| Terminal | Theme | Binary | Bottom edge above input | Input box whole | Card stayed drawn | Result |
| --- | --- | --- | --- | --- | --- | --- |
| Warp | default | PR | yes, all 6 stills | yes | yes | PASS |
| Warp | system | PR | yes, all 6 stills | yes | yes | PASS |
| Warp | default | MAIN | yes, all 6 stills | yes | yes | PASS |
| Warp | system | MAIN | yes, all 6 stills | yes | yes | PASS |

On this Warp session, MAIN also kept the card above the input box in both themes. The PR and MAIN timed stills differ in leftover placeholder text and, on PR, a one-frame duplicate strip under the finished card. Those notes are below. They did not put the card over the input box.

## Timed stills

### PR, default theme

| Target | Actual | Still | Observation |
| --- | --- | --- | --- |
| 0.0s | 0.000s | `stills/pr-default-t0.0s.png` | First card row and leftover `[t`. Bottom above Build and the input box. |
| 0.2s | 0.209s | `stills/pr-default-t0.2s.png` | Card still drawn, still above the input box. |
| 0.4s | 0.415s | `stills/pr-default-t0.4s.png` | Line chart growing. Leftover `[t`. Input box whole. |
| 0.6s | 0.620s | `stills/pr-default-t0.6s.png` | Bars starting. Card bottom above the input box. |
| 0.8s | 0.829s | `stills/pr-default-t0.8s.png` | Nearly full card. Month labels clipped at the card bottom. Input box whole. |
| 1.0s | 1.036s | `stills/pr-default-t1.0s.png` | Full card. A second month-label strip sits just under the card and overlaps the reply line. That strip is still above the input box. |

### PR, system theme

| Target | Actual | Still | Observation |
| --- | --- | --- | --- |
| 0.0s | 0.000s | `stills/pr-system-t0.0s.png` | First title row and leftover `[tile:813c`. Above the input box. |
| 0.2s | 0.201s | `stills/pr-system-t0.2s.png` | Card growing. Leftover `[tile:813c13 08/`. Input box whole. |
| 0.4s | 0.404s | `stills/pr-system-t0.4s.png` | Line chart. Leftover `[t`. Card above the input box. |
| 0.6s | 0.617s | `stills/pr-system-t0.6s.png` | Bars starting. Leftover `[tile:813c`. Input box whole. |
| 0.8s | 0.785s | `stills/pr-system-t0.8s.png` | Nearly full card. Leftover `[tile:813c13 20/`. Bottom above the input box. |
| 1.0s | 1.012s | `stills/pr-system-t1.0s.png` | Full card, plus a duplicate bar strip under the card overlapping `Open the`. The strip stays above the input box. Later neighborhood frames are clean (`stills/pr-system-99-settled.png`). |

### MAIN, default theme

| Target | Actual | Still | Observation |
| --- | --- | --- | --- |
| 0.0s | 0.000s | `stills/main-default-t0.0s.png` | First card row and leftover `[t`. Above the input box. |
| 0.2s | 0.194s | `stills/main-default-t0.2s.png` | Title and legend. Leftover `[tile:a3ea`. Input box whole. |
| 0.4s | 0.406s | `stills/main-default-t0.4s.png` | Line chart. Leftover `[tile:a3ea06 11/`. Card above the input box. |
| 0.6s | 0.612s | `stills/main-default-t0.6s.png` | Bars growing. Leftover `[tile`. Input box whole. |
| 0.8s | 0.826s | `stills/main-default-t0.8s.png` | Nearly full card. Leftover `[tile:a3ea06`. Bottom above the input box. |
| 1.0s | 0.979s | `stills/main-default-t1.0s.png` | Full card with month labels. Leftover `[tile:a3ea06 24/25`. Input box whole. |

### MAIN, system theme

The first MAIN system attempt drew no card inside the 18s burst. OpenCode retried `tiles_chart` and the card appeared only after that burst (`stills/main-system-attempt1/`). The scored run below used a 50s burst. The model again retried `tiles_chart` several times; `t=0.0s` is the first frame of the successful card.

| Target | Actual | Still | Observation |
| --- | --- | --- | --- |
| 0.0s | 0.000s | `stills/main-system-t0.0s.png` | First card row and leftover `[tile:c66b`. Above the input box. |
| 0.2s | 0.215s | `stills/main-system-t0.2s.png` | Title and a partial line. Leftover `[tile:c66b`. Input box whole. |
| 0.4s | 0.385s | `stills/main-system-t0.4s.png` | Line chart. Leftover `[tile:c66b3f 13/25`. Card above the input box. |
| 0.6s | 0.603s | `stills/main-system-t0.6s.png` | Bars drawn, month labels not yet. Leftover `[tile:c66b`. Input box whole. |
| 0.8s | 0.817s | `stills/main-system-t0.8s.png` | Full card. Reply starting below it. Input box whole. |
| 1.0s | 1.025s | `stills/main-system-t1.0s.png` | Full card and finished reply. Input box whole. |

Neighborhood frame `logs/main-system-burst-neighborhood/f0532.png` (+0.054s) still shows the card. The card did not vanish between the timed stills.

## Other observations

- After the fill prompt, lines 30–60 sat just above the input box in every scored run, so the next card started near the input box.
- macOS notifications covered the top-right of Warp. OpenCode's Getting started panel covered the right side. Neither covered the input box.
- OpenCode logged `MCP error -32602: "$1" is not a theme; use dark, light` on startup. The chart runs still completed.
- Settled cards for all four scored runs sit above an intact input box: `stills/pr-system-99-settled.png`, `stills/main-default-99-settled.png`, `stills/main-system-99-settled.png`. PR default has no separate settled still; `stills/pr-default-t1.0s.png` is the last timed frame.

## Logs

- `logs/environment.txt`
- `logs/cargo-build-pr.log`, `logs/cargo-build-main.log`
- `logs/brew-warp.log`, `logs/opencode-install.log`
- Per run: `logs/<label>-timeline.txt`, `logs/<label>-opencode.log`, `logs/<label>-stills.json`, `logs/<label>-tiles-cache/`
