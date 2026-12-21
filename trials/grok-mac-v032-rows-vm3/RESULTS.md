# Tiles v0.3.2 macOS cloud test VM3

- Repo: `https://github.com/tileshq/tiles`
- Source SHA: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- Build: `cargo build --release` with `HOME=/Users/lume` (`logs/cargo-build.log`, Finished release in 46.74s)
- Agent: OpenCode 1.19.6, model `opencode/deepseek-v4.1-flash-free` (DeepSeek did not hit a cap; hy4 fallback unused)
- Command: `tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto`
- Kitty: skipped
- Capture: stills only
- Branch: `scratch/grok-mac-v032-rows-vm3`

## Check table

| # | Check | Result | Proof |
|---|---|---|---|
| 1 | HEAD is `00126bb009f297ed59c68fbef5e5876f22bb2e4c` | PASS | Source checkout used for the build and this branch parent is `00126bb009f297ed59c68fbef5e5876f22bb2e4c` |
| 2 | Release build with default HOME | PASS | `logs/cargo-build.log` ends `Finished \`release\` profile [optimized] target(s) in 46.74s` / `EXIT:0` |
| 3 | Fresh scratch HOME for each tiles run | PASS | Row 70 Warp: `logs/row70-warp2-home.txt` = `/tmp/tiles-vm3/scratch/row70-warp-zQ7IQW`. Row 70 Rex: `logs/row70-rex-home.txt` = `/tmp/tiles-vm3/scratch/row70-rex-COfz3U`. Row 77 Warp: `logs/row77-warp-home.txt` = `/tmp/tiles-vm3/scratch/row77-warp-WdAMsL` |
| 4 | Warp stayed signed out (Skip) | PASS | `stills/warp-after-skip.png` shows dialog `Continue without signing in?` with `Skip for now` |
| 5 | No paid keys and no secrets | PASS | Status line `Build auto · DeepSeek V4.1 Flash Free OpenCode` in `stills/row70-warp2-before-keys.png` and `stills/row77-warp-barline.png`. No API keys were entered |
| 6 | Kitty skipped | PASS | No kitty install or kitty session in this run. Traces name the Tiles `kitty-precut` route, not the kitty app |
| 7 | Stills only, no screen recording | PASS | Trial folder contains `.png` stills and timing `.json` only. No `.mp4` / `.mov` |
| 8 | OpenCode free DeepSeek model | PASS | `stills/row70-warp2-launch.png` and `stills/row77-warp-dashboard.png` show `DeepSeek V4.1 Flash Free` |
| 9 | Row 70 Warp sized to 52x100 | FAIL | `logs/row70-warp2-trace.txt` opens `tiles session 18c6af0a03552168 on the kitty-precut route, 41 rows by 52 columns`, then `410.5 resized to 41 by 56`. The card and scroll bursts ran at 41 rows by 56 columns. 100 rows were not reached |
| 10 | Row 70 Warp: two charts in one reply, card above reply text | PASS | `stills/row70-warp2-before-keys.png` shows bar chart `Weekly signups` and line chart `Weekly revenue` above `Both charts use made-up example data. Run tiles open 90e8f5 to view the dashboard in its own window.` Card json `logs/row70-warp2-cache/cards/90e8f5.json`: `"cols":31,"rows":31` |
| 11 | Row 70 Warp: mouse-wheel 10 fast and 10 slow over the card, still every 100 ms | PASS | Fast: `stills/row70-warp2-wheel-fast2/` 392 stills, median interval 100 ms. Slow: `stills/row70-warp2-wheel-slow/` 1401 stills, median interval 100 ms. Timing files in those folders |
| 12 | Row 70 Warp: card moves whole | FAIL | `stills/row70-warp2-wheel-slow/row70-warp2-slow-508.png` shows a torn card: leftover `Weekly signups` header, overlapping title `Signups and revenue both peaked in W4`, and a stray line fragment. `stills/row70-warp2-keys/row70-warp2-keys-fast-004.png` shows two stacked title cards. Fast wheel unique frames: 2 of 392. Slow wheel unique frames: 3 of 1401 |
| 13 | Row 70 Warp: no stray card border or x-axis row over the reply text | FAIL | `stills/row70-warp2-keys/row70-warp2-keys-fast-020.png` shows x-axis labels `W1 W2 W3 W4` sitting on the reply text `Both charts use made-up example data. Run tiles open 90e8f5...` |
| 14 | Row 70 Warp: no `[tile:` text in any still | PASS | OCR of every unique Warp burst frame (fast, slow, and PageUp/PageDown) found 0 occurrences of `[tile:` |
| 15 | Row 70 Warp overall | FAIL | Checks 9, 12, and 13 failed |
| 16 | Rex installable without an account | PASS | `logs/brew-rex.log`: `Cask rex-app (1.0.1,2429)` and `rex-app was successfully installed!`. `stills/rex-after-skip.png` shows `Skip for now`. `stills/rex-52cols.png` shows `stty size` = `35 52` |
| 17 | Row 70 Rex: two charts, card above reply text | PASS | `stills/row70-rex-before-bursts.png` shows bar chart `Signups peaked at 240 in W4` and line chart `Revenue peaked at 18 in W4` above `Made-up example data. Run tiles open 68bdf8 to see it in its own window.` Trace `logs/row70-rex-trace.txt`: `35 rows by 52 columns`. Card json `cols: 17`. Settled stills also show a column of `5]` glyphs beside the card |
| 18 | Row 70 Rex: mouse-wheel 10 fast and 10 slow over the card, still every 100 ms | PASS | Fast: `stills/row70-rex-wheel-fast/` 23 stills, median interval 102 ms. Slow: `stills/row70-rex-wheel-slow/` 84 stills, median interval 100 ms |
| 19 | Row 70 Rex: card moves whole | FAIL | `stills/row70-rex-wheel-fast/row70-rex-wheel-fast-002.png` and `stills/row70-rex-wheel-slow/row70-rex-wheel-slow-002.png` show duplicated/torn card pieces over the prompt. `stills/row70-rex-wheel-slow/row70-rex-wheel-slow-042.png` shows leftover `5]` and `Weekly …` above the card |
| 20 | Row 70 Rex: no stray card border or x-axis row over the reply text | FAIL | Burst stills `row70-rex-wheel-fast-002.png` and `row70-rex-wheel-slow-002.png` place torn card pieces over the prompt text. Settled still `stills/row70-rex-after-slow.png` has the reply below the line chart, with `5]` glyphs beside the card |
| 21 | Row 70 Rex: no `[tile:` text in any still | PASS | OCR of every unique Rex burst frame plus settled stills found 0 occurrences of `[tile:`. OCR did see `tiles_chart [form=bar, title=Signup` and `Run tiles open 68bdf8` |
| 22 | Row 70 Rex overall | FAIL | Checks 19 and 20 failed |
| 23 | Row 77 Warp at 160 columns | PASS | `stills/row77-warp-160cols.png` shows `stty size` = `59 160`. Trace `logs/row77-warp-trace.txt`: `tiles session 18a0e219a8266520 on the kitty-precut route, 59 rows by 160 columns` then `resized to 60 by 160` |
| 24 | Row 77: asked for contacts/orders columns with contact rate line, Jan to Dec 2026 | PASS | `stills/row77-warp-key36.png` shows the prompt `contacts and orders as columns with contact rate as a line, Jan to Dec 2026` |
| 25 | Row 77: report card `cols` | PASS | `logs/row77-warp-cache/cards/9a2969.json`: `"cols":110,"rows":25`. Trace writes the card `from column 5 over 110 columns` |
| 26 | Row 77: whether OpenCode sidebar affected live conversation width | PASS | Terminal width 160. Live conversation width `logs/row77-warp-cache/cols-18a0e219a8266520` = `118 60`. Call json `look.term_cols: 118`. Sidebar is visible in `stills/row77-warp-barline.png` (`Context`, `MCP`, `LSP`, `Getting started`). Sidebar reduced live width from 160 to 118 |
| 27 | Row 77: every bar value written | PASS | Card PNG `logs/row77-warp-cache/cards/9a2969.png` contacts: `41.2K 39.8K 44.6K 45.2K 47.8K 46.1K 48.5K 49.3K 47.1K 50.4K 55.2K 58.3K`. Orders: `4.94K 4.78K 5.8K 6.1K 6.69K 6.45K 7.08K 7.3K 7.21K 8.06K 9.38K 10.1K` |
| 28 | Row 77: every line point value written | PASS | Same card PNG: `12.0% 12.0% 13.0% 13.5% 14.0% 14.0% 14.6% 14.8% 15.3% 16.0% 17.0% 17.4%` |
| 29 | Row 77: every month Jan to Dec written | PASS | Same card PNG x-axis: `Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec` |
| 30 | Row 77: dashboard of 3 charts, one of them the bar-line | PASS | `stills/row77-warp-dashboard.png` and card `logs/row77-warp-cache/cards/f49e6a.png`. Dashboard title `Contacts, orders and contact rate, 2026`. Cells: bar-line `Contacts, orders, contact rate`, column `Monthly orders`, line `Contact rate`. Json `f49e6a.json`: `"cols":110,"rows":49` |
| 31 | Row 77: bar-line cell keeps values, months, and right-hand rate axis | PASS | `stills/row77-warp-dashboard.png` and `logs/row77-warp-cache/cards/f49e6a.png`: bar-line cell still shows the contact/order values, line percents, `Jan`–`Dec`, and right-hand axis `0%` `5%` `10%` `15%` `20%` `25%` `30%` |
| 32 | Row 77 overall | PASS | Checks 23–31 passed. Note: the first model reply printed raw `[tile:bar-line]{...}` text (`stills/row77-warp-wait.png`); a follow-up asked OpenCode to call `tiles_chart`, after which the card rendered. That leftover JSON is still visible above the card in `stills/row77-warp-barline.png` |

## Notes

- Row 70 Warp mouse reporting was enabled. Wheel events over the card moved the conversation only intermittently. PageUp/PageDown also moved it. Both paths produced torn frames.
- Rex was installed with `brew install --cask rex-app` and used with `Skip for now`. No Rex account was created.
- Row 77 first reply did not call `tiles_chart`. The follow-up `Draw that chart now with the tiles_chart tool as a bar-line card` produced card `9a2969`.
- No PR was opened. Nothing was pushed to `main`. Nothing was deployed to tileshq.dev.
