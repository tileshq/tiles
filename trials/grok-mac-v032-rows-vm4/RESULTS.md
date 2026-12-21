# Tiles v0.3.2 macOS cloud test VM4 (iTerm2 rows 77 and 70)

Live check of [tileshq/tiles](https://github.com/tileshq/tiles) at main SHA `00126bb009f297ed59c68fbef5e5876f22bb2e4c` on an Apple Silicon Mac cloud VM, iTerm2 only.

- SHA tested: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- Branch: `scratch/grok-mac-v032-rows-vm4`
- Pushed commit: `5981d37c5939e618ee3e064254dec1616f28e630`
- kitty: skipped
- Sign-in / paid API keys / secrets: none used
- Screen recording: none (stills only)
- Agent: OpenCode 1.19.6, model `opencode/deepseek-v4.1-flash-free` (DeepSeek did not hit its cap; Hy4 fallback unused)
- Command: `tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto`

## Environment

| Item | Value |
|---|---|
| macOS | 26.6.2 (25G83), Darwin 25.6.0 arm64 |
| Display | 1280×800 |
| iTerm2 | 3.7.10 |
| OpenCode | 1.19.6 (`/Users/lume/.local/bin/opencode`) |
| Binary | `target/release/tiles` from `cargo build --release` at `00126bb` with `HOME=/Users/lume` |
| tiles version | `tiles 0.0.0 (intent schema 1)` (source build) |
| Build HOME | `/Users/lume` |
| Run HOME | fresh scratch dir per `tiles run` |
| Env | `TILES_UPDATE_CHECK=off`, `TILES_TRACE`, `TILES_CACHE_DIR` under the scratch HOME |

`tiles doctor` does not print a column count. Window width was set with AppleScript. `stty size` and `TILES_TRACE` confirmed the session size.

| Case | Window width | `stty size` | TRACE | Model |
|---|---|---|---|---|
| Row 77, 100 columns | 728 px | 38 rows × **100 columns** | `38 rows by 100 columns` | `opencode/deepseek-v4.1-flash-free` |
| Row 77, 80 columns | 593 px | 38 rows × **80 columns** | `38 rows by 80 columns` | `opencode/deepseek-v4.1-flash-free` |
| Row 70 scroll | 728 px | 38 rows × **100 columns** | same 100-column session as Row 77 | `opencode/deepseek-v4.1-flash-free` |

TRACE on both drawn cards: `sent settled` (`318e91 sent settled, 72697 bytes`; `7f1cc8 sent settled, 56600 bytes`). Card JSON for the 80-column card has `"frames":0`. The 0.0–0.3 s stills therefore show the settled card being revealed from its first row, not a grow-from-base motion entrance.

An earlier 100-column attempt used a smaller font (5×13 px cells) and was discarded. The scored runs used the default font.

## Verdict

**Row 77 at 100 columns FAILS** the settled-card criterion `paired columns with numbers`. The 12-month card draws paired contacts and orders columns, writes a number over every orders column (`7.84K` … `11.2K`), writes a number at every line point (`20.7%` … `11.2%`), labels Jan through Dec, and draws the rate axis on the right from `0%`. The contacts columns have no numbers. A left value axis (`0` … `12k`) is drawn instead. Zoomed crops `stills/row77-100-card-leftbottom-x4.png` and `stills/row77-100-card-bottom-x3.png` show the cyan contacts columns unlabelled. OCR of `stills/row77-100-card.png` (`logs/ocr-cards.txt`) finds the orders values and the twelve rate labels, and finds no contacts values such as `1.6K`.

**Row 77 at 80 columns PASSES.** The 6-month card writes both series (`12.4K`/`62.4K` through `17.8K`/`80.6K`), a number at every line point (`19.9%` … `22.1%`), Jan through Jun, and a right-hand rate axis from `0%`.

**Row 70 PASSES.** Scroll bursts moved the card as a whole. Partial frames clip the card at the viewport edge. Reply text under the card stays clear of stray borders or axis rows. OCR of all 41 Row 70 stills found `HIT COUNT 0` for `[tile:`.

Entrance stills at 0.0, 0.1, 0.2 and 0.3 s on both widths show the card arriving settled and being revealed from the top. Month labels are not yet on screen in those four frames. No bar is drawn over a month label. Settled stills show the labels clear of the columns.

## Pass/fail table

Times are relative to the card's first visible row. Paths are under `trials/grok-mac-v032-rows-vm4/`.

### Shared setup

| Check | Verdict | Proof |
|---|---|---|
| HEAD is `00126bb009f297ed59c68fbef5e5876f22bb2e4c` | PASS | `git rev-parse HEAD` = `00126bb009f297ed59c68fbef5e5876f22bb2e4c`; `logs/environment.txt` `sha: 00126bb009f297ed59c68fbef5e5876f22bb2e4c` |
| `cargo build --release` with default HOME | PASS | `logs/cargo-build.log`: `HOME=/Users/lume`, `Finished release profile` |
| Fresh scratch HOME for each `tiles run` | PASS | `logs/row77-100-driver.log`: `scratch HOME /tmp/tiles-row77-100-home-giGh`; `logs/row77-80-driver.log`: `scratch HOME /tmp/tiles-row77-80-home-45iH` |
| No sign-in | PASS | Settled stills show OpenCode TUI with `DeepSeek V4.1 Flash Free`; no login screen |
| No paid keys and no secrets | PASS | Free OpenCode models only; `logs/` has no key material |
| Skip kitty | PASS | Both traces: `on the kitty-placeholders route` inside iTerm2; kitty was not launched |
| Stills only | PASS | Deliverables are PNG stills; no recording files |
| iTerm2 | PASS | Window title `iTerm2` on every terminal still; `logs/environment.txt` `iterm2: 3.7.10` |
| Command `tiles run opencode --model … --auto` | PASS | Driver logs launch `/Users/lume/agent/repos/tiles/target/release/tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto` |
| DeepSeek free model, Hy4 fallback if capped | PASS | Both result JSON files: `"model": "opencode/deepseek-v4.1-flash-free"`; no cap dialog |

### Row 77 — iTerm2 at 100 columns, Jan to Dec 2026

Prompt: `contacts and orders as columns with contact rate as a line, Jan to Dec 2026`

Card cache: `318e91.png`. Call: `form` `bar-line`, `fields.y` `["contacts","orders"]`, `fields.line` `contact_rate`, `look.term_cols` 100.

The card arrived settled (`318e91 sent settled, 72697 bytes`) and was revealed from its first row.

| Check | Verdict | Proof |
|---|---|---|
| Terminal is 100 columns | PASS | `stills/row77-100-size.png` OCR `38 100`; trace `38 rows by 100 columns` |
| Entrance still at 0.0 s | PASS | `stills/row77-100-t0.0s.png` at rel 0.000: first card row is the title `Orders climb every month while contact rate falls to 11.2% in Dec`. Card arrived settled and is revealed from the top. |
| Entrance still at 0.1 s | PASS | `stills/row77-100-t0.1s.png` at rel 0.098: title, subtitle, legend. Month labels not yet on screen. |
| Entrance still at 0.2 s | PASS | `stills/row77-100-t0.2s.png` at rel 0.188: upper plot, orders values `7.84K` … `11.2K`, right axis `30%`/`25%`/`20%`. Month labels not yet on screen. No bar over labels. |
| Entrance still at 0.3 s | PASS | `stills/row77-100-t0.3s.png` at rel 0.283: line and rate labels `20.7%` … `11.2%`. Reveal edge clips the current bottom of the card. Month labels not yet on screen. No bar over labels. |
| Settled still captured | PASS | `stills/row77-100-settled.png`: full card above reply `Figures are illustrative since no dataset was attached…` |
| Paired columns with numbers | FAIL | `stills/row77-100-card.png` and `stills/row77-100-settled.png`: paired cyan contacts and gray orders columns. Orders carry `7.84K`, `8.12K`, `8.46K`, `8.79K`, `9.02K`, `9.31K`, `9.54K`, `9.76K`, `10.1K`, `10.5K`, `10.9K`, `11.2K`. Contacts columns carry no numbers. Left axis `0`/`2k`/`4k`/`6k`/`8k`/`10k`/`12k`. Zoom: `stills/row77-100-card-leftbottom-x4.png`. OCR: `logs/ocr-cards.txt` lists orders values and no contacts values. |
| A number at every line point | PASS | Same card: `20.7%`, `18.6%`, `18.9%`, `16.7%`, `17.0%`, `15.3%`, `14.5%`, `14.9%`, `13.5%`, `13.4%`, `12.1%`, `11.2%` on knockout patches. OCR lists all twelve. |
| Jan to Dec all labelled | PASS | `stills/row77-100-card.png`: `Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec`. OCR lists all twelve. |
| Rate axis on the right from 0% | PASS | Right axis `0%`, `5%`, `10%`, `15%`, `20%`, `25%`, `30%`. Settled still and card PNG. |
| No bar over the month labels during any entrance | PASS | t0.0–t0.3 stills have no month labels on screen yet. `stills/row77-100-burst/b026.png` still clips above the label row. Settled still: labels sit below the columns with a clear gap. |
| Row 77 at 100 columns overall | FAIL | Failed `paired columns with numbers`. Other 100-column criteria passed. |

### Row 77 — iTerm2 at 80 columns, Jan to Jun 2026

Prompt: `contacts and orders as columns with contact rate as a line, Jan to Jun 2026`

Card cache: `7f1cc8.png`. Call: `form` `bar-line`, `fields.y` `["Contacts","Orders"]`, `fields.line` `Contact rate`, `look.term_cols` 80. Sidecar: `"frames":0`, `"cols":72`, `"rows":24`.

The card arrived settled (`7f1cc8 sent settled, 56600 bytes`) and was revealed from its first row.

| Check | Verdict | Proof |
|---|---|---|
| Terminal is 80 columns | PASS | `stills/row77-80-size.png` OCR `38 80`; trace `38 rows by 80 columns` |
| Entrance still at 0.0 s | PASS | `stills/row77-80-t0.0s.png` at rel 0.000: first card row is the title `Contacts grew faster than orders,`. Card arrived settled and is revealed from the top. |
| Entrance still at 0.1 s | PASS | `stills/row77-80-t0.1s.png` at rel 0.102: title and subtitle `Contacts and Orders by Month, with Contact rate`. |
| Entrance still at 0.2 s | PASS | `stills/row77-80-t0.2s.png` at rel 0.196: title, subtitle, legend. Month labels not yet on screen. |
| Entrance still at 0.3 s | PASS | `stills/row77-80-t0.3s.png` at rel 0.293: tops of the last columns `75.9K` / `80.6K` and right axis `40%`. Month labels not yet on screen. No bar over labels. |
| Settled still captured | PASS | `stills/row77-80-settled.png`: full card above reply `The chart pairs contacts and orders as columns with contact rate as the overlaid line.` |
| Paired columns with numbers | PASS | `stills/row77-80-card.png` and zoom `stills/row77-80-card-bottom-x2.png`: contacts `12.4K`, `13.1K`, `14.2K`, `15.1K`, `16.4K`, `17.8K` and orders `62.4K`, `65.8K`, `69.2K`, `71.8K`, `75.9K`, `80.6K`. OCR `logs/ocr-cards.txt` lists all twelve column values. No left value axis. |
| A number at every line point | PASS | `19.9%`, `19.9%`, `20.5%`, `21.0%`, `21.6%`, `22.1%` on knockout patches. OCR lists all six. |
| Jan to Jun all labelled | PASS | `Jan Feb Mar Apr May Jun` on the card PNG and settled still. |
| Rate axis on the right from 0% | PASS | Right axis `0%`, `10%`, `20%`, `30%`, `40%`. |
| No bar over the month labels during any entrance | PASS | t0.0–t0.3 stills have no month labels on screen yet. `stills/row77-80-burst/b026.png` shows column tops only. Settled still: labels sit below the columns with a clear gap. |
| Row 77 at 80 columns overall | PASS | All six 80-column criteria passed. |

### Row 70 — scroll bursts in iTerm2

Setup: 100-column session after the Row 77 card settled, card sitting above reply text `Figures are illustrative since no dataset was attached-send your actual monthly totals and I'll redraw it.` Cursor over the card at `(372, 323)`. Wheel: 10 fast up, 10 fast down, 10 slow up, 10 slow down. Stills every ~100 ms while scrolling. Metadata: `logs/row70-scroll.json`.

| Check | Verdict | Proof |
|---|---|---|
| Card sitting above reply text before scroll | PASS | `stills/row70/row70-before.png`: full card, then `Figures are illustrative since no dataset was attached-send your actual monthly totals and I'll redraw it.` |
| 10 fast scrolls up, still every 100 ms | PASS | `stills/row70/row70-fast-up-000.png` … `003.png`; `row70-scroll.json` frames `fast-up` rel 0.059, 0.220, 0.388, 0.557 |
| 10 fast scrolls down, still every 100 ms | PASS | `stills/row70/row70-fast-down-000.png` … `003.png`; rel 0.058, 0.225, 0.387, 0.553 |
| 10 slow scrolls up, still every 100 ms | PASS | `stills/row70/row70-slow-up-000.png` … `012.png`; 13 frames spanning rel 0.055 to 2.102 |
| 10 slow scrolls down, still every 100 ms | PASS | `stills/row70/row70-slow-down-000.png` … `013.png`; 14 frames spanning rel 0.055 to 2.199 |
| Card moves whole | PASS | `row70-before.png` shows the card fully. `row70-slow-up-001.png` and `row70-slow-up-002.png` show the same intact card shifted up, reply text still below. `row70-fast-up-003.png` and `row70-slow-up-005.png` show the card clipped at the viewport bottom as one picture. `row70-after-fast-up.png` shows the card scrolled fully off. `row70-slow-down-002.png` shows the card returning from its title row. `row70-after-fast-down.png` and `row70-after.png` show the intact card back above the reply. |
| No stray border or axis row over the reply text | PASS | `row70-slow-up-001.png`, `row70-slow-down-010.png`, `row70-after-fast-down.png`, `row70-after.png`: reply text sits under the card with no leftover axis, border, or month-label row. When the card is fully scrolled off (`row70-after-fast-up.png`), the transcript is plain text. |
| No `[tile:` text in any still | PASS | `logs/ocr-row70.txt`: `HIT COUNT 0` across all 41 Row 70 PNGs. Tool rows read `tiles_chart [title=Orders climb every month…]`, which is not `[tile:`. |
| Row 70 overall | PASS | All three Row 70 criteria passed. |

## Logs

- `logs/environment.txt`
- `logs/cargo-build.log`
- `logs/row77-100-driver.log`, `logs/row77-100-result.json`, `logs/row77-100-trace.txt`, `logs/row77-100-burst.json`
- `logs/row77-80-driver.log`, `logs/row77-80-result.json`, `logs/row77-80-trace.txt`, `logs/row77-80-burst.json`
- `logs/row77-100-cards/318e91.{png,json,call.json}`
- `logs/row77-80-cards/7f1cc8.{png,json,call.json}`
- `logs/row70-driver.log`, `logs/row70-scroll.json`
- `logs/ocr-cards.txt`, `logs/ocr-row70.txt`
