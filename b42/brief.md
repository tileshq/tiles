# GROK-B42: P236, PR 236's pre-cut edge fix in Warp, VM-A only, 24 Dec 2026

Repo https://github.com/tileshq/tiles. No model, no sign-in to any coding tool, no keys typed into any login. **VM-A only**, every window closed first. **One job `P236`, results on branch `scratch/grok-b42-P236`.** This brief and its rig files come from branch `scratch/grok-b42-brief` at the commit named in the message. Read the files from that commit only, and check every sha256 below before you use a file.

https://github.com/tileshq/tiles/pull/236 fixes the pre-cut route (Warp, Rex, WezTerm). On main, when a harness scrolls text inside scroll margins and then redraws, up to 6 old card rows show over the text for a tick. After `ESC c` with the same screen drawn again, the card never comes back. Warp is the pre-cut terminal on a Mac, so this job counts both faults in Warp, frame by frame, on the head and on main.

| Name | Value |
|---|---|
| PR 236 head | `4f118e9c84b8baa9ba93aaabdc4a8a60b1974f27` |
| Contrast (main) | `e9059431ca2d7c31a643e2e339c65a2729aa970d` (main as the lane chose it; it holds the merge base `1f31a977`, and `crates/tiles-cli/src/wrap` is unchanged between them) |
| Terminal | Warp (from Homebrew Cask), `TILES_SCALE=1`, a window of at least 40 rows |
| Card | `crates/tiles-engine/tests/intents/column.json` (same blob `53f3e2ad` at both shas) |
| Proof | a screen recording of each run, counted by `rig/analyze.py`, plus stills |

Not in this batch: the PR's step 6 (Claude Code's full-screen scroll) needs a signed-in Claude Code, so it stays on the owner's MacBook. kitty is left out (it cannot open a window on a Grok VM).

## Files (from `scratch/grok-b42-brief`)

| Path | sha256 |
|---|---|
| `b42/rig/standin.py` | `209aa7d31ede6b75fb3d3d5bc96bdaf318c2ba623cfa2aa193372dea6fe9708f` |
| `b42/rig/analyze.py` | `db527dbaab035484144781ab0858dcd295c23127077cd6d8923ccd6b2199726b` |
| `b42/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |

`standin.py` is the lane's stand-in (sha256 `a461f7e4`, in the PR body) with one addition: it writes each draw and each move, with its `time.time()`, to `MARGINS_LOG`, plus a `card <rows> <cols> <lines>` line. `analyze.py` lines the recording up with that log and counts the frames. A sha256 mismatch stops P236.

## Step 0: head check, auth, Grok %

- `git ls-remote origin refs/pull/236/head` must print `4f118e9c84b8baa9ba93aaabdc4a8a60b1974f27`. If it moved: P236 is **VOID (head moved to <sha>)**. Push `results.txt` with that line and stop.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b42-p236-token-check` and delete it. If auth cannot be restored: run P236 anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start and at the end (no stop line: the owner lifted it).
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b43-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`; `…/WezTerm.app/Contents/MacOS/wezterm-gui`, `…/Preview.app/Contents/MacOS/Preview`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b42/rig/guard.sh` to `$G/b42/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b42/guard.sh <clone> $G/b42/out/P236-dropped.txt`.
     3. If the list is not empty, append its lines to `results.txt`. They hold file names and pattern numbers only (P1 = the first pattern in the list … P6 = the last), never a pattern itself.
     4. `git add results.txt` and run the guard again.
     5. Commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch. Say so in the chat.
   - If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files. The stills (PNG) are compressed pixels. A byte grep finds nothing real in them, and it would drop real stills by chance. They are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Plain builds** (`TILES_DESIGN_PACK` unset), release, default features; every result line says **plain build**.
- **Folders** (`G` = the VM user's real home): sources `$G/b42/src/<sha8>`, builds `$G/b42/target-<sha8>`, binaries `$G/b42/bin/head/tiles` and `$G/b42/bin/main/tiles` (file name exactly `tiles`), work folders `$G/b42/ws/<run>`, `HOME=$G/b42/home` (fresh), output `O=$G/b42/out`, recordings `$G/b42/rec` (never pushed).
- **Keys** through System Events (`keystroke "bash …"` then `key code 36` for Return). Resize with the lib's `set_front_window_size Warp <w> <h>` (System Events `tell process`). Read the window's place with `osascript -e 'tell application "System Events" to tell process "Warp" to get {position, size} of front window'`. Never `osascript` with `tell application "Warp"` (or `"Ghostty"`, `"iTerm"`, `"WezTerm"`). Never the lib's `iterm`, `terminal`, `quit`, `apppids` or `appclear` routes.
- **Library pinned:** `scratch/grok-mac-lib` at `f2e2261840be117be684fb762922d3cb40f576db`, `grok/lib.sh` sha256 `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1`; log both; a mismatch stops P236.
- **Pre-job check:** `prompts_now` (the lib's `dlg` plus a full window list) logged, and a whole-screen still `P236-start`. A dialog or sheet the list below does not allow makes P236 VOID, with that still. `prompts_now` again before each run; a dialog mid-run makes that run VOID.
- **Allowed clicks, only these** (still and full text first):
  - Gatekeeper **Open** once for Warp itself: only a dialog that reads "“Warp” is an app downloaded from the Internet. Are you sure you want to open it?" (log its "Homebrew Cask downloaded this file …" line). If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID. (WezTerm's own Gatekeeper dialog: only in the optional job W236.)
  - Warp setup clicks only: **Get started, Next, Next, Skip** (on Create an account), **Skip for now** (the lib's `warpready` list). Stop and quit Warp by pid at anything naming log in, sign up, "Continue with" or create account. Any Safari window = VOID.
  - Warp's own in-window banners (AI, agent, "Warpify", tips) are not system dialogs: never click them, log them, carry on.
  - **Cancel** on SecurityAgent "Keychain Not Found"; **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps"; **Don't Check** on iTerm2's "Check for updates automatically?" sheet (only if a leftover iTerm2 shows it). No Automation Allow, no Screen Recording grant.
- **Never type a password.** A password prompt: still `P236-password-prompt`, VOID, stop.
- Never kill by pattern; stop only what you started, by pid. Quit Warp by its pid at the end. **Exit 0 is never a pass.**

## Builds and tools

```
git fetch origin 4f118e9c84b8baa9ba93aaabdc4a8a60b1974f27 e9059431ca2d7c31a643e2e339c65a2729aa970d   # full fetch, never --depth
git worktree add --detach $G/b42/src/4f118e9c 4f118e9c84b8baa9ba93aaabdc4a8a60b1974f27
git worktree add --detach $G/b42/src/e9059431 e9059431ca2d7c31a643e2e339c65a2729aa970d
( cd $G/b42/src/4f118e9c && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b42/target-4f118e9c cargo build --release -p tiles-cli --locked )
( cd $G/b42/src/e9059431 && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b42/target-e9059431 cargo build --release -p tiles-cli --locked )
mkdir -p $G/b42/bin/head $G/b42/bin/main $G/b42/out $G/b42/rec
cp $G/b42/target-4f118e9c/release/tiles $G/b42/bin/head/tiles
cp $G/b42/target-e9059431/release/tiles $G/b42/bin/main/tiles
```

Log each `git rev-parse HEAD`, build wall time and exit code, each binary's `--version` and `shasum -a 256`. If the two sha256 are equal, stop: the contrast is lost.

- **ffmpeg:** if `ffmpeg` and `ffprobe` are not on PATH, `brew install ffmpeg` (log the version; it must be 5.1 or later for `-fps_mode`). If brew asks anything, or the install fails, the frame counts are VOID: run the stills-only fallback below.
- **Warp:** if `/Applications/Warp.app` is missing, `brew install --cask warp`. Pre-job check, then `open -na /Applications/Warp.app`. Gatekeeper and setup only as the allowed list says. Log Warp's version and its pid.
- **Window:** `set_front_window_size Warp 1000 900` (or the largest that fits the screen). It must hold **at least 40 rows**; the doctor run below logs `tput lines`. Fewer: make it taller once; still fewer: P236 VOID: size.

## The run script

Warp's own shell is left as it is (its `WARP_*` variables drive Warp). Each run is a child bash with a clean environment. Write it as `$G/b42/run.sh`:

```
#!/bin/bash
# $G/b42/run.sh <run> <head|main> [cases]: one P236 run inside Warp
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_ROWS TILES_COLS
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY|TILES_ROWS)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b42/ws/$1; S=$G/b42/src/$( [ "$2" = head ] && echo 4f118e9c || echo e9059431 )
rm -rf $W; mkdir -p $W/bin $W/cache && cp $G/b42/rig/standin.py $W/bin/codex && chmod 755 $W/bin/codex
export HOME=$G/b42/home TILES_SCALE=1 TILES_UPDATE_CHECK=off TILES_CACHE_DIR=$W/cache TILES_TRACE=$W/trace.txt
export MARGINS_LOG=$W/moves.log MARGINS_INTENT=$S/crates/tiles-engine/tests/intents/column.json MARGINS_CASES=${3:-}
export PATH=$W/bin:$G/b42/bin/$2:/usr/bin:/bin:/usr/sbin:/sbin
cd $W; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_|MARGINS_|TERM)' > env.txt
[ "$1" = doctor ] && { tiles doctor | tee $G/b42/out/doctor-warp.txt; cat size.txt; exit 0; }
tiles run --terminal warp codex
echo "exit $?" > status.txt
```

`$G/b42/rig/` holds the three files from the brief branch (sha256 checked).

1. **Doctor:** type `bash $G/b42/run.sh doctor head`. The `terminal:` line must name `warp` and the route `kitty-precut`, and `size.txt` must show 40 rows or more. Otherwise stop P236 and report the lines. Still `P236-doctor`.
2. **Recording test:** read the window's `{position, size}` (above) and log it. Run `screencapture -v -x -V 3 -R<x>,<y>,<w>,<h> $G/b42/rec/test.mov`, then `ffprobe -v error -select_streams v:0 -show_entries stream=width,height,avg_frame_rate -of csv=p=0 $G/b42/rec/test.mov` and the frame count. Log both.
   - A dialog, an error, no file or no frames: the frame counts are VOID. Run the stills-only fallback.

## Runs H (head) and M (main), recorded

Run `H` first, then `M`, each in a **fresh Warp tab or window** (Cmd+T; `prompts_now` before each). Each run takes about 6.5 minutes (9 cases × 20 repeats × 2.02 s) and ends with "margins check done".

1. Read the window's place again; it must be the same as the test's.
2. Start the recording in the background and log its pid: `screencapture -v -x -V 430 -R<x>,<y>,<w>,<h> $G/b42/rec/<run>.mov &`. Wait 2 s.
3. Type `bash $G/b42/run.sh <run> <head|main>` and Return.
4. 5 s after the first `draw` line in `$W/moves.log`: still `P236-<run>-1-card` (the card at rest, case 1).
   - "window too short" on the screen: the run is VOID: size. Make the window taller once and redo the run.
5. Wait for `margins check done` (at most 8 minutes) and `status.txt`. Still `P236-<run>-2-end`. Wait until the recording's pid has ended (it stops itself at 430 s).
6. Analyse: `python3 $G/b42/rig/analyze.py $G/b42/rec/<run>.mov $W/moves.log $O/<run>`. It writes `$O/<run>.csv`, `$O/<run>-summary.json` and `$O/<run>-case<N>-worst.png`. Exit 2 means it could not judge: log its line; the counts for that run are VOID.
7. **Look at every `-worst.png` yourself** and log, per case: whether a card row (the dark card fill) lies over `reply line` text or over the `> case` box, and whether a card row is blank where the card stands.
8. Delete `$G/b42/rec/<run>.mov` only after steps 6-7 are logged.

## Reading the counts

`<run>-summary.json` gives the recording's fps and frame time, the card's colour and rows, `first_card_ms` (how long Warp took to show the card the first time, its decode), and per case over its 20 repeats:

- `repeats_with_stale`, `stale_frames`, `max_extra_rows`: frames in the 200 ms after the move where the card covers more rows than at rest. That is an old card row left over text.
- `repeats_with_missing`, `longest_missing_frames`: frames where it covers fewer. That is a card row blank while its block is there.
- `unaligned`: repeats where no move was seen within 50 ms of its log line. More than 2 in a case makes that case VOID (alignment).
- Case 9: `back_never` (repeats where the card did not come back within 1 s) and `back_max_ms`.

The **allowance** `A` is `first_card_ms` in frames (rounded up), Warp's own decode time.

**PASS (head, run H)**, at the recording's frame rate:
- Cases 1, 2, 3, 4, 7 and 8: `stale_frames` 0 in all 20 repeats, and `longest_missing_frames` ≤ A.
- Case 9: `back_never` 0, and `back_max_ms` ≤ `first_card_ms` + one frame time. The case-9 worst still shows the card whole.
- Cases 5 and 6 (`CSI L`, `CSI M`): report the counts only. A stale row for a tick, or a body row blank until the new picture decodes, is the risk the PR names. These counts are not a fail.

**FAIL (head):** any stale frame in cases 1-4, 7 or 8, a missing run longer than A there, or case 9 not back.

**Main (run M) is the contrast, not a pass.** The expected result on main:
- cases 1-8 show stale frames, up to 6 old card rows for about a tick (up to 3 frames at 60 fps);
- in case 9 the card never comes back (`back_never` 20).

Log per case **as expected on main** or **differs**. If main shows no stale frames in cases 1-4, Warp does not take pictures with their text inside margins: say so plainly, as it changes what the head gains.

**Frame rate:** if `median_frame_ms` is over 25 (under 40 fps), say so. A head with 0 stale frames then counts only if main shows stale frames at the same rate. If main shows none either, cases 1-8 are **inconclusive (frame rate)**, not PASS.

## Stills-only fallback (only if the recording or ffmpeg failed)

Run `H` and `M` with `bash $G/b42/run.sh <run> <head|main> 9`. Run each with `MARGINS_REPEATS=5` set in run.sh's export line, and log that change. Watch `$W/moves.log` (`tail -f`). 0.5 s after each `move 9` line, take a still `P236-<run>-9-<k>`.
- PASS (head): the card shows whole in all 5.
- Expected on main: no card in any.

Cases 1-8 are then **NOT RUN (no recording)**.

## Optional: W236, WezTerm `CSI L`/`CSI M` (only after P236 is pushed)

Only if `brew install --cask wezterm` installs with no prompt. One Gatekeeper **Open** for WezTerm itself is allowed, under the same rules as Warp's. Open it with `open -na /Applications/WezTerm.app --args start --always-new-process -- bash $G/b42/run.sh W-head head 5,6`. Then:
- record it as above (`-V 120`, window ≥ 40 rows);
- `analyze.py` into `$O/W-head`;
- doctor first with `run.sh doctor head` (route `kitty-precut` expected; log what it says).

Expected: 0 stale and 0 missing beyond A. Report the counts; this is not a gate. Skip W236 if anything is unclear, and say so.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b42/out`, `$G/b42/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**`results.txt`** on `scratch/grok-b42-P236` holds:
- step 0's line and the shas built; plain build, `--release`; build times;
- each binary's `--version` and sha256; the lib's sha and lib.sh's sha256; the three rig sha256;
- Warp's version and how it was installed; ffmpeg's version; the doctor lines; every window size asked and given, and the `{position, size}` read;
- the test clip's ffprobe line;
- each run's `size.txt`, `env.txt`, `status.txt`, the `card` line of `moves.log`, and the summary JSON pasted whole;
- per case: PASS / FAIL (head) or as expected on main / differs (main), VOID or NOT RUN, with the counts and your reading of the worst still;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at start and end; wall time.

**End:** through the auth step and the guard, push:
- `results.txt`, `run.sh`, the three rig files;
- each run's `moves.log`, `trace.txt`, `size.txt`, `env.txt` and `status.txt`;
- `$O/*.csv`, `$O/*-summary.json`, `$O/*-worst.png`, the doctor file and every still.

Never stage `guard.sh`'s copy outside the rig, a `.mov`, a binary, a `.png` from `cache/` or build output. Then:
- delete `$G/b42/target-*`, `$G/b42/bin` and `$G/b42/rec`;
- `git worktree remove` both worktrees;
- log `du -sh $G/b42` (after a failed push keep `out`, `ws` and the stills).

Close all you opened, by pid. Last line: `B42 P236 DONE`, with Grok's weekly %.
