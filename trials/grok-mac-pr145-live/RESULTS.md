# PR 145 live combo-chart trial (macOS, Grok)

Clean-room live check of [tileshq/tiles PR 145](https://github.com/tileshq/tiles/pull/145) (`feat(engine,mcp): draw a bar-line's rate over its labelled columns`) on an Apple Silicon Mac cloud VM.

- PR SHA tested: `61d59774aab566664b4d1231c1a1b15310619be1`
- MAIN SHA tested: `e7d2d41b0e74bdb40fbf8aa8802b69a3b44c3cb5`
- Branch: `scratch/grok-mac-pr145-live`
- kitty: skipped
- Sign-in / paid API keys: none used
- Screen recording: none (stills only)

## Environment

| Item | Value |
|---|---|
| macOS | 26.6.2 (25G83), Darwin 25.6.0 arm64 |
| Display | 1280×800 |
| Ghostty | 1.4.0 |
| OpenCode | 1.19.6 (`npm i -g opencode-ai`) |
| PR binary | `/tmp/t-pr145/target/release/tiles` (`cargo build --release -p tiles-cli` at `61d59774`) |
| MAIN binary | `/tmp/t-main/target/release/tiles` (`cargo build --release -p tiles-cli` at `e7d2d41b`) |
| tiles version | `tiles 0.0.0 (intent schema 1)` (source build, plain theme) |
| Env | `TILES_UPDATE_CHECK=off`, fresh scratch `HOME` per run |

`tiles doctor` does not print a column count. Each run recorded `stty size` in the same Ghostty window as `tiles doctor`, and `TILES_TRACE` confirmed the session size.

| Case | Window | `stty size` | TRACE | Model |
|---|---|---|---|---|
| PR normal | default/normal width | 39 rows × **99 columns** | `39 rows by 99 columns` | `opencode/deepseek-v4.1-flash-free` |
| MAIN normal | default/normal width | 39 rows × **99 columns** | `39 rows by 99 columns` | `opencode/deepseek-v4.1-flash-free` |
| PR ~80 | `--window-width=80` | 39 rows × **80 columns** | `39 rows by 80 columns` | `opencode/deepseek-v4.1-flash-free` |
| MAIN ~80 | `--window-width=80` | 39 rows × **80 columns** | `39 rows by 80 columns` | DeepSeek hit **Free limit reached**; fallback `opencode/hy4-flash-free` |

Doctor on every successful run: `terminal: ghostty, route kitty-placeholders`, `motion: on`. TRACE on every drawn card: `sent settled` (card JSON `"frames":0`). The 0.1–0.4 s stills therefore show the card being revealed from its first row, not a grow-from-base entrance animation.

The 1280×800 display clamped Ghostty to 39 rows. Combo cards were 48 rows tall, so settled terminal stills clip the card in the viewport. The saved card PNGs show the full card.

## Prompt

```
Chart monthly signups as columns with the conversion rate as a line: Jan 1200 3.1%, Feb 1350 3.4%, Mar 1280 3.0%, Apr 1500 3.8%, May 1620 4.1%, Jun 1700 4.4%, Jul 1820 4.6%, Aug 1790 4.5%, Sep 1950 4.9%, Oct 2100 5.2%, Nov 2240 5.5%, Dec 2400 5.8%
```

Command: `<binary> run opencode --model <model> --auto`

## Verdict

**PR does not meet the settled-card pass criteria** at 99 or 80 columns.

What PR did change versus MAIN:

- Rate line runs across the same plot as the columns, with a right-hand percent axis.
- Legend is present (`signups`, `conversion`).
- Month labels sit on the x-axis.
- Entrance/reveal stills show bars growing up from their base; no bar is drawn below or over the month labels.

What PR missed against the stated pass criteria:

- No value is written over each column. Both widths use a left signup axis (`0`…`2,000`) instead.
- Not every line point has a value. 99-column card shows most rates; 80-column card shows a subset (`3.4%`, `3.0%`, `4.6%`, `4.5%`, `5.8%`).
- Not every month is labelled. 99-column cards label `Jan Mar May Jul Sep Nov`. 80-column cards label `Jan Apr Jul Oct`.
- Columns are a single signup series (the prompt asked for one column measure plus a rate line), drawn as wide columns rather than paired columns.

MAIN still draws the old layout: the rate line sits in a band above the columns, with no right-hand axis and no column values.

## Pass/fail table

Times are relative to the card's first visible row. Paths are under `trials/grok-mac-pr145-live/`.

### PR, normal width (99 columns) — DeepSeek

| Still | Rel | Timestamp | Verdict | Notes |
|---|---|---|---|---|
| `stills/pr-normal-t0.000.png` | 0.000 s | 2026-12-21T07:34:03.802-08:00 | PASS | First card row: title, legend, tops of the last bars. No month labels yet. No bar below labels. |
| `stills/pr-normal-t0.1s.png` | 0.125 s | 2026-12-21T07:34:03.929-08:00 | PASS | More of the plot revealed. Bars grow up from the current base. |
| `stills/pr-normal-t0.2s.png` | 0.189 s | 2026-12-21T07:34:03.992-08:00 | PASS | Same; line has not fully appeared. |
| `stills/pr-normal-t0.3s.png` | 0.312 s | 2026-12-21T07:34:04.116-08:00 | PASS | Line and some rate labels appear. Reveal edge clips the current bottom of the card; month labels are not on screen yet. |
| `stills/pr-normal-t0.4s.png` | 0.376 s | 2026-12-21T07:34:04.180-08:00 | PASS | Bars remain above the still-unrevealed label row. |
| `stills/pr-normal-settled.png` | 8.083 s | 2026-12-21T07:34:11.885-08:00 | FAIL | Viewport shows the lower card: line on the plot, right axis, month labels, no column values. Top of the 48-row card is off-screen. |
| `stills/pr-normal-card.png` | settled PNG | cache `ee33e0.png` | FAIL | Full card: paired? no, one series. No value over each column. Line on same plot, right axis, legend, odd-month labels. Card edges are not clipped. |

### MAIN, normal width (99 columns) — DeepSeek

| Still | Rel | Timestamp | Verdict | Notes |
|---|---|---|---|---|
| `stills/main-normal-t0.000.png` | 0.000 s | 2026-12-21T07:35:43.491-08:00 | comparison | First row shows title, legend, line band, and bar tops. |
| `stills/main-normal-t0.1s.png` | 0.129 s | 2026-12-21T07:35:43.624-08:00 | comparison | Line remains in a band above the columns. |
| `stills/main-normal-t0.2s.png` | 0.197 s | 2026-12-21T07:35:43.686-08:00 | comparison | Same old layout. |
| `stills/main-normal-t0.3s.png` | 0.323 s | 2026-12-21T07:35:43.814-08:00 | comparison | Bars grow up; no month labels yet. |
| `stills/main-normal-t0.4s.png` | 0.387 s | 2026-12-21T07:35:43.880-08:00 | comparison | Full columns visible; line still above the plot. |
| `stills/main-normal-settled.png` | 8.009 s | 2026-12-21T07:35:51.436-08:00 | comparison | Viewport shows columns and month labels; line band is mostly scrolled off. |
| `stills/main-normal-card.png` | settled PNG | cache `50bab7.png` | comparison | Line in a band above columns, no right axis, no column values, legend, odd-month labels. Legend text `conversion_r…` is truncated. |

### PR, ~80 columns — DeepSeek

| Still | Rel | Timestamp | Verdict | Notes |
|---|---|---|---|---|
| `stills/pr-80-t0.000.png` | 0.000 s | 2026-12-21T07:36:36.574-08:00 | PASS | First rows include title, legend, bars, right axis, and `5.8%`. No month labels yet. |
| `stills/pr-80-t0.1s.png` | 0.127 s | 2026-12-21T07:36:36.702-08:00 | PASS | Line and a few rate labels. Bars stay above the reveal edge. |
| `stills/pr-80-t0.2s.png` | 0.192 s | 2026-12-21T07:36:36.767-08:00 | PASS | Same. |
| `stills/pr-80-t0.3s.png` | 0.320 s | 2026-12-21T07:36:36.895-08:00 | PASS | More of the plot; still no month labels on screen. |
| `stills/pr-80-t0.4s.png` | 0.384 s | 2026-12-21T07:36:36.959-08:00 | PASS | Bars grow up from the base; no bar over labels. |
| `stills/pr-80-settled.png` | 7.971 s | 2026-12-21T07:36:44.481-08:00 | FAIL | Lower card: labels `Jan Apr Jul Oct`, right axis, no column values. Top of card off-screen. |
| `stills/pr-80-card.png` | settled PNG | cache `5a48a1.png` | FAIL | Full card unclipped at the PNG edge. No column values. Subset of line values. Sparse month labels. Legend present. Right-hand axis present. |

### MAIN, ~80 columns — DeepSeek capped, Hy4 fallback

DeepSeek attempt: `stills/main-80-timeout-last.png` at 2026-12-21T07:39:21-08:00 shows **Free limit reached** / subscribe dialog. No sign-in or API key was entered. Fallback run used `opencode/hy4-flash-free`.

| Still | Rel | Timestamp | Verdict | Notes |
|---|---|---|---|---|
| `stills/main-80-hy4-t0.000.png` | 0.000 s | 2026-12-21T07:40:17.149-08:00 | comparison | First rows: title, legend, line band, bar tops. |
| `stills/main-80-hy4-t0.1s.png` | 0.067 s | 2026-12-21T07:40:17.216-08:00 | comparison | Closest frame to +0.1 s. Line still above columns. |
| `stills/main-80-hy4-t0.2s.png` | 0.199 s | 2026-12-21T07:40:17.345-08:00 | comparison | Same old layout. |
| `stills/main-80-hy4-t0.3s.png` | 0.337 s | 2026-12-21T07:40:17.484-08:00 | comparison | Columns growing; line band above. |
| `stills/main-80-hy4-t0.4s.png` | 0.402 s | 2026-12-21T07:40:17.548-08:00 | comparison | Full columns; no month labels yet. |
| `stills/main-80-hy4-settled.png` | 8.045 s | 2026-12-21T07:40:25.127-08:00 | comparison | Viewport shows columns, month labels, and the bottom of the line band. |
| `stills/main-80-hy4-card.png` | settled PNG | cache `71280d.png` | comparison | Line in a band above columns, no right axis, no column values, legend, odd-month labels. |

## Logs

- `logs/environment.txt`
- `logs/cargo-pr145.log`, `logs/cargo-main.log`
- `logs/brew-ghostty.log`, `logs/opencode-install.log`
- Per case: `*-doctor.txt`, `*-trace.txt`, `*-driver.log`, `*-result.json`, `*-frames.json`, `*-tiles-session.log`, `*-cards/`
- DeepSeek cap on MAIN 80: `logs/main-80-deepseek-*.txt`, `stills/main-80-timeout-last.png`
- The MAIN 80 DeepSeek `script` capture is gzipped as `logs/main-80-tiles-session.log.gz` because the free-limit retry loop wrote ~102 MB of TUI bytes.
