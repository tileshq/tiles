# GROK-B15: one Grok Mac batch, 23 Dec 2026 (owner-approved, 2x promo usage measure)

Repo https://github.com/tileshq/tiles. Five rows, run **in this order** (merge-blocking first), one Mac, one job after another. Grok hard-stops at 93 % weekly: log Grok's weekly % **before the first row and after each row**; if it reaches 92 %, stop after the row in progress and push what you have.

## Guardrails (every row)

- No sign-in, no account, no keys, no paid model. OpenCode uses only `opencode/flint-v1.1-free`. A "Free limit reached" screen is VOID, never FAIL.
- At any sign-in, log in, sign up, "Continue with", create account, Keychain or permission prompt: do not click or type into it; one still if safe; quit the app by its pid; row VOID. At the first browser window: close Safari by its pid, row VOID.
- Never kill by pattern (no pkill, killall, kill by name); stop only processes you started, by pid.
- **kitty is skipped** (no accelerated pixel format on this VM).
- Push only to `scratch/grok-b15-<row>` branches; never main, never a PR, never tileshq.dev.
- Stills only (no screen recording). Builds are release builds **without** the design pack: label every still and result line **plain build**.
- **Every scratch terminal starts with HERDR_* and WARP_* unset** (PR 168's run failed only because they leaked), plus TMUX, TMUX_PANE, STY. Each row script begins:

```
#!/bin/bash
for v in $(env | sed -n 's/^\(\(HERDR\|WARP\)_[A-Za-z0-9_]*\)=.*/\1/p'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
export TILES_UPDATE_CHECK=off TILES_TRACE=$O/<row>-<b>-trace.txt
```

## Library (pinned)

`scratch/grok-mac-lib` at commit `f2e2261840be117be684fb762922d3cb40f576db`; `grok/lib.sh` sha256 must be `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1` (check before sourcing; mismatch = stop the batch). Use its `co`, `oc`, `cardwait`, `st`, `quit`, `warpready`, `rexready`, `jobdone` and the Warp setup click list it logs: Get started, Next, Next, Skip (on Create an account), Skip for now, nothing else.

## Build (each sha once, reused across rows)

```
git fetch origin <sha> && git checkout --detach <sha>
CARGO_TARGET_DIR=$HOME/b15/target-<sha8> cargo build --release -p tiles-cli
cp $HOME/b15/target-<sha8>/release/tiles $HOME/b15/bin/tiles-<sha8>; tiles-<sha8> --version
```
Log the build wall time per sha. Shas: PR 106 `f36a088c293f59015d32dd74513eaf399067b2e0`, PR 130 `34d9b8ae09917c3e33dfabf15c17719a3d020f16`, PR 182 `8e309b321c68feea9f411f578224162eb85678c0`, main `e72a8c92a203ca8019897082b059226b19214830`. Before building, run `git ls-remote origin refs/heads/main refs/pull/106/head refs/pull/130/head refs/pull/182/head` and log it; if a head differs from the sha above, build the sha above anyway and log the difference.

The prompt (all rows except 7): `Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop.`
The card is drawn when the trace has `whole:` or `drawn in its block`. Wait up to 300 s; no card = VOID.

## Speed numbers every row returns

In `results.txt` of the row's branch: Grok weekly % before and after; row wall time; per build: build time, prompt-to-card seconds (time of the Return keystroke to the trace's first `whole:`/`drawn in its block` line), and the trace's `tiles session` line.

---

## Row A (mac-list 9): PR 106 iTerm2 graphics answers. Merge-blocking.

- https://github.com/tileshq/tiles/pull/106 at `f36a088c293f59015d32dd74513eaf399067b2e0` against main `e72a8c92a203ca8019897082b059226b19214830`. Branch `scratch/grok-b15-A`.
- **The PR head will move when it is rebased after PR 164; if it has moved, this row must be repeated at the final head.** Log the head you ran.
- iTerm2 (log its version). For main, then PR 106: new scratch iTerm2 window running the row script, which ends `exec $HOME/b15/bin/tiles-<sha8> run opencode`. Type the prompt, Return, wait for the card, 3 s more, still `<b>-card`. Then type `hello there`, press Left, Right, Up, Down, then Ctrl-C once at the input; still `<b>-input` after the keys, before Ctrl-C.
- Proof is the stills plus OpenCode's stored user message: copy the newest message files under `~/.local/share/opencode/storage/` written after the keys into the branch, and log `grep -rl '_Gi=' ` over them (expect none) and whether the user text is exactly `hello there`.
- **PASS:** no `_Gi=` / `;OK` text anywhere in PR 106's stills or in its stored user message, the stored message is exactly `hello there`, and the card draws. If main shows `_Gi=0;OK` text, note it (that is the fault the PR fixes); if main shows none either, the result is **PASS (no regression; fix effect not shown)**.
- **FAIL:** any `_Gi` / `OK` answer text in PR 106's input, stills or stored message, or a typed key lost or changed.

## Row B (mac-list 1): L130g, PR 130 against main in Ghostty.

- https://github.com/tileshq/tiles/pull/130 at `34d9b8ae09917c3e33dfabf15c17719a3d020f16` against main `e72a8c92a203ca8019897082b059226b19214830`. Branch `scratch/grok-b15-B`.
- For PR 130 then main: `open -na /Applications/Ghostty.app --args --config-default-files=false -e $HOME/b15/B-<b>.sh` (row script ends `exec ... run opencode`); wait ~25 s; prompt; card; 3 s; still `<b>-card`. Then 4 cycles: PageUp (key code 116), 8 stills as fast as `screencapture -x -o -l <wid>` allows (`<b>-up<k>-1..8`), 1 s, PageDown (key code 121), 8 stills (`<b>-dn<k>-1..8`), 1 s. Log the trace's `tiles session`, `whole:`, swap, cover and retire lines. Ctrl+C, close the window by its Ghostty pid.
- **PASS:** a main still shows the replaced picture's old cells (stale edge or a second copy) and none of PR 130's 64 burst stills does. **FAIL:** any PR 130 still shows a stale or doubled picture. **NOT SEPARATED:** neither build shows it; report with the trace lines.

## Row C (mac-list 2): L130et, PR 130 against main in Warp (no regression).

- Same shas as row B. Branch `scratch/grok-b15-C`.
- `warpready` first (allowed clicks only). For PR 130 then main: new scratch Warp window, type `bash $HOME/b15/C-<b>.sh`, Return; prompt; card; still `<b>-card`. Then 12 pairs of PageUp / PageDown (the wheel does not move OpenCode in Warp on these VMs), still `<b>-up-<i>` / `<b>-dn-<i>` after each. Ctrl+C, close that Warp window by pid.
- **PASS:** every scroll still shows the card moving with the text, no stale, cut or doubled picture, on both builds. A fault only on PR 130 = FAIL; on both = not a regression (report with stills).

## Row D (mac-list 3): L174w6, merged PR 174 in Warp, on main `e72a8c92`.

- Main `e72a8c92a203ca8019897082b059226b19214830` only (log it). Branch `scratch/grok-b15-D`.
- Steps as row C, one build. Run D **after** C in the same Warp session so it is not Warp's first row of the job (the first Warp row of a job exited non-zero in 0.2 s with no output twice). If the row script still exits at once: print the script (`cat`), then run it under `bash -x` in a plain shell outside Warp for 15 s and push that output.
- **PASS:** no edge or strip of the card is left over the text in any scroll still.

## Row E (mac-list 7): PR 182 Rex before/after stills. ONLY IF KEYBOARD-ONLY WORKS.

- https://github.com/tileshq/tiles/pull/182 at `8e309b321c68feea9f411f578224162eb85678c0` against main `e72a8c92a203ca8019897082b059226b19214830`. Branch `scratch/grok-b15-E`.
- **Gate:** open Rex and reach its shell using keystrokes and Return only (no mouse click, no CGEvent click). Rex's microphone prompt may be closed with "Don't Allow"; every Rex step ends with that prompt closed. If any step needs a click, or Rex shows any sign-in, stop: row **SKIPPED (needs a click)** with a still.
- Rex window 35 rows by 52 columns. For main then PR 182: in Rex's shell, `bash $HOME/b15/E-<b>.sh` (ends `exec ... run opencode`), then the PR body's prompt, exactly: `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.` The run counts only if the reply drew one stacked card narrower than 19 columns (log `cols` from the newest `cards/<id>.json` in the tiles cache; `tiles check` names the cache folder). A reply with two wide cards proves nothing: run the prompt again, at most twice more.
- Stills: `<b>-card` after the reply; `<b>-scrolled` after PageUp then PageDown; `<b>-redraw` after the window is resized by keystroke-free means only if possible (else skip that still and say so).
- **PASS (before/after):** main shows a `5]` or `25]` column beside the card; PR 182 shows no column beside the card in any still, the card whole on every row, the reply text under it intact. A main still with no stray column = fault not shown; report it.

---

## End of batch

Push each row's branch with `results.txt`, the traces, the row scripts and the stills. Last line of the batch's own log: `B15 DONE`, with Grok's weekly % at the end. Close every window and app you opened, by pid; Rex's microphone prompt closed.
