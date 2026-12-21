# PR 144 scroll-tear trial (macOS, Grok)

Clean-room live check of [tileshq/tiles PR 144](https://github.com/tileshq/tiles/pull/144) (`fix(cli): paint every harness frame that ends in one read`) on an Apple Silicon Mac cloud VM.

- Commit tested: `ec176f12c5b33e4d60317e934fbb7579ada98e34`
- Branch: `scratch/grok-mac-pr144`
- kitty: skipped (NSGL fails on this virtualized Mac VM)
- Sign-in / paid API keys: none used

## Environment

| Item | Value |
|---|---|
| macOS | 26.6.2 (25G83), Darwin 25.6.0 arm64 |
| Hardware | Apple Virtual Machine 1, Apple M4 Pro (Virtual), 6 cores, 10 GB RAM |
| Display | 1280×800 (screencapture) |
| tiles binary | `/Users/lume/agent/repos/tiles/target/debug/tiles` |
| tiles version | `tiles 0.0.0 (intent schema 1)` (debug build, `cargo build -p tiles-cli`) |
| OpenCode | 1.19.6 (`npm i -g opencode-ai`) |
| Free model | `opencode/deepseek-v4.1-flash-free` (no sign-in, 0 credentials) |
| Ghostty | 1.4.0 |
| iTerm2 | 3.7.10 |
| Scratch HOME / workdir | `/tmp/grok-mac-pr144/{ghostty,iterm}-{home,work}` |
| Env | `TILES_UPDATE_CHECK=off` |

Both terminals identified the session as the **kitty-placeholders** route:

- Ghostty: `tiles session 18e3cdbd5d259820 on the kitty-placeholders route, 39 rows by 140 columns`
- iTerm2: `tiles session 18eb9e0f4f9ec698 on the kitty-placeholders route, 38 rows by 167 columns`

## Method

For each terminal, in a fresh scratch window:

1. Ran the debug binary: `tiles run opencode --model opencode/deepseek-v4.1-flash-free --auto`
2. Asked: `Chart our weekly signups: W1 120, W2 180, W3 150, W4 240, W5 310`
3. Asked for a numbered reply of 24 lines so the conversation scrolled
4. Scrolled up and down with the mouse wheel over the chart, fast and slow, for about 10 seconds
5. Captured stills only (no screen recording): 12 mid-scroll stills and 1 still after scrolling stopped

Pass criteria checked on every still:

- No copy of the card's old bottom border below the card
- No chart row (such as x-axis labels) drawn over reply text
- No literal `[tile:` text visible
- Each mid-scroll still shows the chart card in one place only

## Ghostty — PASS

The chart card drew inline. After the 24-line reply, the conversation scrolled. A 10-second mixed-speed wheel scroll produced 12 mid-scroll stills and one settled still.

Ghostty's card was 45 rows tall in a 39-row window, so the card was often clipped by the viewport. That clipping is expected. No tear artifacts appeared.

| Still | Verdict | Notes |
|---|---|---|
| `stills/ghostty-midscroll-01.png` | PASS | Card title and bars in one place; no ghost border, no `[tile:` |
| `stills/ghostty-midscroll-02.png` | PASS | Bars only, one card; no leftover rows |
| `stills/ghostty-midscroll-03.png` | PASS | X-axis labels W1–W5 sit above the reply, not over it |
| `stills/ghostty-midscroll-04.png` | PASS | Card bottom and reply both visible; labels stay inside the card |
| `stills/ghostty-midscroll-05.png` | PASS | Card leaving the top of the view; remaining sliver is the live card, not a second copy |
| `stills/ghostty-midscroll-06.png` | PASS | Reply only; no leftover card rows or `[tile:` |
| `stills/ghostty-midscroll-07.png` | PASS | Reply only; no leftover card rows or `[tile:` |
| `stills/ghostty-midscroll-08.png` | PASS | Reply only; no leftover card rows or `[tile:` |
| `stills/ghostty-midscroll-09.png` | PASS | X-axis labels and card bottom above the reply, one card |
| `stills/ghostty-midscroll-10.png` | PASS | Card bottom and reply; labels not drawn over text |
| `stills/ghostty-midscroll-11.png` | PASS | Bars and x-axis in one card |
| `stills/ghostty-midscroll-12.png` | PASS | Card title and upper bars, one card |
| `stills/ghostty-after-scroll.png` | PASS | Settled card with x-axis labels and reply below; no tear |

Also saved: `stills/ghostty-before-scroll.png` (pre-scroll park at the top of the conversation).

Logs:

- `logs/ghostty-session.log`
- `logs/ghostty-trace.txt`
- `logs/ghostty-scroll.log`
- `logs/ghostty-opencode.log`
- `logs/ghostty-tiles-stderr.log`
- `logs/ghostty-cards/`

## iTerm2 — PASS

iTerm2 opened a window after first-launch Gatekeeper, local-network, and locale prompts. The chart card drew inline. After the 24-line reply, a 10-second mixed-speed wheel scroll produced 12 mid-scroll stills and one settled still.

| Still | Verdict | Notes |
|---|---|---|
| `stills/iterm-midscroll-01.png` | PASS | Full card and reply; one card; labels inside the card |
| `stills/iterm-midscroll-02.png` | PASS | Full card and reply; one card |
| `stills/iterm-midscroll-03.png` | PASS | Full card, reply, and later prompt; one card |
| `stills/iterm-midscroll-04.png` | PASS | Card top clipped by the viewport; remaining card is one piece |
| `stills/iterm-midscroll-05.png` | PASS | Card further clipped; x-axis labels stay with the card, not over reply text |
| `stills/iterm-midscroll-06.png` | PASS | Lower half of the card plus reply; one card |
| `stills/iterm-midscroll-07.png` | PASS | Card foot and x-axis labels above the reply; no ghost border |
| `stills/iterm-midscroll-08.png` | PASS | Same region as 06 after reverse; one card |
| `stills/iterm-midscroll-09.png` | PASS | Same region as 05 after reverse; one card |
| `stills/iterm-midscroll-10.png` | PASS | Card top clipped; one card; reply intact |
| `stills/iterm-midscroll-11.png` | PASS | Full card and reply; one card |
| `stills/iterm-midscroll-12.png` | PASS | Full card at the top of the conversation; one card |
| `stills/iterm-after-scroll.png` | PASS | Settled card with x-axis labels and reply below; no tear |

Also saved: `stills/iterm-before-scroll.png`.

Logs:

- `logs/iterm-session.log`
- `logs/iterm-trace.txt`
- `logs/iterm-scroll.log`
- `logs/iterm-opencode.log`
- `logs/iterm-tiles-stderr.log`
- `logs/iterm-cards/`

## Other logs

- `logs/environment.txt`
- `logs/cargo-build.log`
- `logs/opencode-install.log`
- `logs/brew-terminals.log`

## Verdict

**PASS** on Ghostty 1.4.0 and iTerm2 3.7.10. Across 24 mid-scroll stills and 2 settled stills, the chart card stayed in one place, x-axis labels were not drawn over reply text, no old bottom border was copied below the card, and no literal `[tile:` text appeared.

kitty was not tested.
