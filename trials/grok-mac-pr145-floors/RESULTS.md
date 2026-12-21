# PR 145 Warp width-floor and entrance trial (macOS, Grok)

Follow-up live check of [tileshq/tiles PR 145](https://github.com/tileshq/tiles/pull/145) in signed-out Warp. Reuses the same release binaries as the earlier Ghostty trial.

- PR SHA tested: `61d59774aab566664b4d1231c1a1b15310619be1`
- MAIN SHA tested: `e7d2d41b0e74bdb40fbf8aa8802b69a3b44c3cb5`
- Branch: `scratch/grok-mac-pr145-floors`
- kitty: not used
- Sign-in / paid API keys: none. Warp stayed signed out (Skip / Skip for now).
- Screen recording: none (stills only)

## Environment

| Item | Value |
|---|---|
| macOS | 26.6.2 (25G83), Darwin 25.6.0 arm64 |
| Display | 1280×800 |
| Warp | 0.2026.12.16.08.18 (`brew install --cask warp`) |
| OpenCode | 1.19.6 |
| PR binary | `/tmp/t-pr145/target/release/tiles` (`tiles 0.0.0`, built at `61d59774`) |
| MAIN binary | `/tmp/t-main/target/release/tiles` (`tiles 0.0.0`, built at `e7d2d41b`) |
| Env | `TILES_UPDATE_CHECK=off`, fresh scratch `HOME` per run |
| Doctor | `terminal: warp, route kitty-precut`, `motion: on` |

Warp font was reduced (Cmd+- twice) so 52 rows fit. Each run recorded `stty size` in the Warp shell before `tiles run opencode`. Command: `<binary> run opencode --model <model> --auto`.

### Window size

Doctor-time `stty size` matched the named column count on every run.

| Case | Target cols | `stty size` (rows × cols) | TRACE after TUI start | Conversation `cols-<session>` |
|---|---|---|---|---|
| Run 1 PR | 100 | **52 × 100** | start 100, then 104 | 104 52 |
| Run 1 MAIN | 100 | **52 × 100** | start 100, then 104 | 104 52 |
| Run 2 first attempts | 120 | **52 × 120** | start 120, then 124 | DeepSeek 120 52 (no card); hy4 **82 52** |
| Run 2 live 120 | 120 | **52 × 120** | 120 → 124 → held at **120** | **120 52** |
| Run 3 | 80 | **52 × 80** | start 80, then 84 | 84 52 |
| Run 4 first attempt | 120 | **52 × 120** | start 120, then 124 | **82 52** |
| Run 4 live 120 | 120 | **52 × 120** | 120 → 124 → held at **120** | **120 52** |

Warp’s OpenCode TUI grew four columns shortly after session start (100→104, 80→84, 120→124). OpenCode opens a 42-column sidebar when the terminal is **wider than 120**, so the first 120-column TUI at 124 columns drew cards against conversation width 82. Those first 120-column cards are kept under `run2-pr-120-hy4` and `run4-pr-120-signups`. The judged 120-column runs (`*-live120*`) sized the shell to `stty` 52×120, then held the live TUI at 120 columns so the sidebar stayed closed. Call JSON `look.term_cols` is 120 on those judged runs.

## Verdict

**PR meets the settled-card pass criteria on Warp** at 100 columns (12 months), 120 columns (12 months, live conversation 120), and 80 columns (6 months).

**Run 1 PR card JSON `frames` is 10, which is greater than 0.** TRACE queued an 8-frame entrance on the kitty-precut route and placed frames 1–8, then the settled card. Entrance stills show bars growing up from their base and remaining above the month labels.

MAIN at 100 columns still draws the old layout: rate line in a band above the columns, left axis, no values over the columns.

## Pass/fail table

Judged on the saved card PNG, with the settled Warp still as the on-screen check. Paths are under `trials/grok-mac-pr145-floors/`.

| Run | Build | `stty` | Model | Card `cols` / `rows` / `frames` | Verdict |
|---|---|---|---|---|---|
| 1 PR, 12 months | PR `61d59774` | 52 × 100 | `opencode/deepseek-v4.1-flash-free` | 96 / 25 / **10** | **PASS** |
| 1 MAIN, 12 months | MAIN `e7d2d41b` | 52 × 100 | `opencode/deepseek-v4.1-flash-free` | 72 / 25 / 10 | comparison: old layout |
| 2 PR, 12 months | PR `61d59774` | 52 × 120 | DeepSeek capped; judged run `opencode/hy4-flash-free` | 112 / 25 / 10 | **PASS** |
| 3 PR, 6 months | PR `61d59774` | 52 × 80 | `opencode/deepseek-v4.1-flash-free` | 76 / 25 / 10 | **PASS** |
| 4 PR, signups | PR `61d59774` | 52 × 120 | `opencode/deepseek-v4.1-flash-free` | 88 / 25 / 10 | informational |

### Criterion detail (Runs 1–3)

| Criterion | Run 1 PR | Run 2 PR | Run 3 PR |
|---|---|---|---|
| Two paired columns per month, each with its value | PASS (`5.1K`/`104K` … `6.1K`/`143K`) | PASS (`5.12K`/`104K` … `6.08K`/`143K`) | PASS (`5.12K`/`104K` … `4.58K`/`108K`) |
| No left axis | PASS | PASS | PASS |
| Value at every line point | PASS | PASS | PASS |
| Every month labelled | PASS (Jan–Dec) | PASS (Jan–Dec) | PASS (Jan–Jun) |
| Rate on a right-hand axis from zero | PASS (`0%`…) | PASS (`0%`…) | PASS (`0%`…) |
| Legend | PASS | PASS | PASS |
| Entrance: bars grow from base, never below/over month labels | PASS | n/a | n/a |

## Run 1 — 100 columns, 12 months

Prompt: contacts and orders as columns with contact rate as a line, Jan–Dec 2026.

### PR

- Model: `opencode/deepseek-v4.1-flash-free`
- `stty size`: `52 100`
- Card: `logs/run1-pr-100-cards/b9ab3e.png`, `.call.json`, `.json`
- Card JSON: `{"cols":96,"frame_ms":50,"frames":10,"rows":25,...}`
- **`frames` is 10, greater than 0.**
- TRACE: `logs/run1-pr-100-trace.txt` — kitty-precut, entrance of 8 frames queued, frames 1–8 placed, then settled
- Settled still: `stills/run1-pr-100-settled.png` (2026-12-21T07:53:16.302-08:00)
- Saved card: paired contacts/orders columns with K values over each bar, no left axis, rate line on the same plot with a value at every point, right axis from `0%`, every month labelled, legend `contacts` / `orders` / `rate`

Entrance stills, timed from the card’s first visible row:

| Still | Rel | Timestamp | Notes |
|---|---|---|---|
| `stills/run1-pr-100-t0.000.png` | 0.000 s | 2026-12-21T07:53:08.360-08:00 | Bars short, growing up from the baseline. Month labels already visible. No bar below or over the labels. |
| `stills/run1-pr-100-t0.1s.png` | 0.070 s | 2026-12-21T07:53:08.431-08:00 | Bars taller, still growing from the base. Labels clear. |
| `stills/run1-pr-100-t0.2s.png` | 0.216 s | 2026-12-21T07:53:08.582-08:00 | Bars at full height, values appearing. Labels clear. |
| `stills/run1-pr-100-t0.3s.png` | 0.292 s | 2026-12-21T07:53:08.655-08:00 | Settled drawing. Labels clear. |
| `stills/run1-pr-100-t0.4s.png` | 0.365 s | 2026-12-21T07:53:08.729-08:00 | Settled drawing. Labels clear. |

### MAIN (comparison)

- Model: `opencode/deepseek-v4.1-flash-free`
- `stty size`: `52 100`
- Card: `logs/run1-main-100-cards/06b905.png`, `.call.json`, `.json` (`cols` 72, `frames` 10, `rows` 25)
- TRACE: `logs/run1-main-100-trace.txt`
- Settled still: `stills/run1-main-100-settled.png` (2026-12-21T07:56:33.256-08:00)
- Draws the old layout: rate line in a band above the columns, left axis `0`…`160k`, no values over the columns, no right-hand rate axis.

## Run 2 — 120 columns, 12 months (PR)

Same 12-month prompt as Run 1.

First attempts at shell `stty` 52×120:

- DeepSeek: **Free limit reached**, no card. `stills/run2-pr-120-settled.png`
- hy4: card drawn, but TUI width 124 opened OpenCode’s sidebar; conversation width 82; card used a left axis and omitted contacts values. That card is below the 12-month floor because the conversation was 82 columns, not 120.

Judged run, live TUI held at 120 columns:

- Model: DeepSeek capped again after drawing a cache card that never appeared on screen (`stills/run2-pr-120-live120-settled.png`). Fallback **`opencode/hy4-flash-free`**
- `stty size`: `52 120`
- Conversation: `120 52`; call `term_cols` 120
- Card: `logs/run2-pr-120-live120-hy4-cards/03ef55.png`, `.call.json`, `.json`
- Card JSON: `{"cols":112,"frame_ms":50,"frames":10,"rows":25,...}`
- TRACE: `logs/run2-pr-120-live120-hy4-trace.txt` — start 120, TUI 124, held at 120, entrance of 8 frames, settled
- Settled still: `stills/run2-pr-120-live120-hy4-settled.png` (2026-12-21T08:13:20.961-08:00)
- **PASS:** paired columns with three-figure values over every bar, no left axis, every line point labelled, every month labelled, right axis from `0%`, legend

## Run 3 — 80 columns, 6 months (PR)

Prompt: first six months (Jan–Jun) of the contacts/orders/rate series.

- Model: `opencode/deepseek-v4.1-flash-free`
- `stty size`: `52 80`
- Card: `logs/run3-pr-80-cards/cb6bf6.png`, `.call.json`, `.json`
- Card JSON: `{"cols":76,"frame_ms":50,"frames":10,"rows":25,...}`
- TRACE: `logs/run3-pr-80-trace.txt`
- Settled still: `stills/run3-pr-80-settled.png` (2026-12-21T08:01:38.873-08:00)
- **PASS:** paired columns with values over each bar, no left axis, every line point labelled, Jan–Jun labelled, right axis from `0%`, legend

## Run 4 — 120 columns, signups (PR, informational)

Prompt: monthly signups as columns with conversion rate as a line, 12 months.

First attempt at shell `stty` 52×120 drew against conversation width 82 after the TUI grew to 124. Judged informational run held the live TUI at 120.

- Model: `opencode/deepseek-v4.1-flash-free`
- `stty size`: `52 120`
- Conversation: `120 52`; call `term_cols` 120
- Card: `logs/run4-pr-120-signups-live120-cards/cead72.png`, `.call.json`, `.json`
- Card JSON: `{"cols":88,"frame_ms":50,"frames":10,"rows":25,...}`
- TRACE: `logs/run4-pr-120-signups-live120-trace.txt`
- Settled still: `stills/run4-pr-120-signups-live120-settled.png` (2026-12-21T08:09:55.849-08:00)

What it draws: one signup column per month with the full signup count over each column (`1,200` … `2,400`); conversion as a line on the same plot with a value at every point (`3.1%` … `5.8%`); right-hand percent axis from `0%`; every month labelled; legend `signups` / `rate`; no left axis. December is highlighted.

## Artifact index

Each successful judged run has:

- settled still and saved card PNG under `stills/`
- TRACE, `stty`, doctor, conversation `cols`, result JSON under `logs/`
- cache card PNG, `.call.json`, card `.json`, and entrance anim frames under `logs/<case>-cards/`

Run 1 PR also has entrance stills `stills/run1-pr-100-t0.000.png` and `t0.1s` … `t0.4s`.
