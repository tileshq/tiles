# GROK-B44: F1n and K6u at main, VM-B only, 24 Dec 2026

Repo https://github.com/tileshq/tiles. No model, no sign-in to any coding tool, no keys typed into any login. **VM-B only**, every window closed first. This brief and its rig files come from branch `scratch/grok-b44-brief` at the commit named in the message. Read the files from that commit only, and check every sha256 below before you use a file. **This is the last Grok batch before the weekly reset: keep it lean, run each step once, retry nothing that is not written here.**

Two confirmations of merged fixes, both at **main `6e5f4733f2e26f972bc9aea8fa925a289f2b5060`**, one build each:

| Job | Branch | Fix it confirms | Terminal | Build |
|---|---|---|---|---|
| `F1n` (first) | `scratch/grok-b44-F1n` | #226 `6d3019bc`: a flow node bar's click focuses **that** node (b37 F1 step 7 failed on it before) | Ghostty 1.4.0, `TILES_SCALE=1`, 160x40 | `--profile pane` |
| `K6u` (second) | `scratch/grok-b44-K6u` | #225 `f22b0e2e`: no card is sent for the frame a harness killed inside a synchronized update held | Warp (pre-cut route), `TILES_SCALE=1` | `--release` |

kitty is left out (it cannot open a window on a Grok VM).

## Files (from `scratch/grok-b44-brief`)

| Path | sha256 |
|---|---|
| `b44/rig/f1.json` | `cd628d1f5186d16bc6abe48a20e7eee52635a665d4e41824a717111d3e35a630` (b37's f1.json) |
| `b44/rig/killme.py` | `d12ab4eb493a1b8fa04152bbbfdef44619baf9d9d582c70bfe3cb9f1e54ad40f` (b35's) |
| `b44/rig/modes.py` | `f65422284672042b4b1436d6793fe1c519216ca800eb21d04aeea876921ce6f9` (b35's) |
| `b44/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` (b35's) |
| `b44/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |

Copy them to `$G/b44/rig/` and check them. A mismatch stops the job that uses the file.

## Step 0: main check, auth, Grok %

- Log `git ls-remote origin refs/heads/main`. Build `6e5f4733` even if main moved, and log the new sha. Check `git merge-base --is-ancestor f22b0e2e5 6e5f4733` and `git merge-base --is-ancestor 6d3019bc2 6e5f4733` both exit 0; otherwise stop and say so.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b44-token-check` and delete it. If auth cannot be restored: run both jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start and at the end. If it reaches **98%** before K6u starts, skip K6u (write `K6u NOT RUN: Grok budget`), push F1n and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b43-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b44/rig/guard.sh` to `$G/b44/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b44/guard.sh <clone> $G/b44/out/<job>-dropped.txt`.
     3. If the list is not empty, append its lines to `results.txt`. They hold file names and pattern numbers only (P1 = the first pattern in the list … P6 = the last), never a pattern itself.
     4. `git add results.txt` and run the guard again.
     5. Commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch. Say so in the chat.
   - If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files. The stills (PNG) are compressed pixels. A byte grep finds nothing real in them, and it would drop real stills by chance. They are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Plain builds** (`TILES_DESIGN_PACK` unset); every result line says **plain build**.
- **Folders** (`G` = the VM user's real home): source `$G/b44/src/6e5f4733`, build `$G/b44/target-6e5f4733`, binaries `$G/b44/bin/pane/tiles` and `$G/b44/bin/release/tiles` (file name exactly `tiles`), work folders `$G/b44/ws/<run>`, `HOME=$G/b44/home` (fresh), output `$G/b44/out`.
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false; defaults write com.mitchellh.ghostty SUAutomaticallyDownloadUpdates -bool false; defaults write com.mitchellh.ghostty SUHasLaunchedBefore -bool true`. Log Ghostty's version.
- **Pointer** with the lib's CGEvent helper `$G/m` (`m` move, `c` click); log each point in screen points and as the pane cell it falls in. **Keys** through System Events (`keystroke "q"`, no Return; commands as `keystroke "…"` then `key code 36`). Never `osascript` with `tell application "Ghostty"` or `"Warp"`. Never the lib's `iterm`, `terminal`, `quit`, `apppids` or `appclear` routes.
- **Library pinned:** `scratch/grok-mac-lib` at `f2e2261840be117be684fb762922d3cb40f576db`, `grok/lib.sh` sha256 `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1`; log both; a mismatch stops the batch.
- **Pre-job check (each job):** `prompts_now` (the lib's `dlg` plus a full window list) logged, and a whole-screen still `<job>-start`. A dialog or sheet the list below does not allow makes that job VOID, with that still. `prompts_now` again before each window; a dialog mid-run makes that run VOID.
- **Allowed clicks, only these** (still and full text first):
  - Gatekeeper **Open** once for Ghostty itself (it must name Ghostty), and once for Warp itself: only "“Warp” is an app downloaded from the Internet. Are you sure you want to open it?" (log its "Homebrew Cask downloaded this file …" line). If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
  - Warp setup clicks only: **Get started, Next, Next, Skip** (on Create an account), **Skip for now** (the lib's `warpready` list). Stop and quit Warp by pid at anything naming log in, sign up, "Continue with" or create account. Any Safari window = VOID.
  - Warp's own in-window banners (AI, agent, "Warpify", tips) are not system dialogs: never click them, log them, carry on.
  - **Cancel** on SecurityAgent "Keychain Not Found"; **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps"; **Don't Check** on iTerm2's "Check for updates automatically?" sheet (only if a leftover iTerm2 shows it). No Automation Allow.
- **Never type a password.** A password prompt: still `<job>-password-prompt`, VOID, stop.
- Never kill by pattern; stop only what you started, by pid. Close each window by its own pid once its stills are taken. Stills only, no recording. **Exit 0 is never a pass.**

## Build (once, both profiles)

```
git fetch origin 6e5f4733f2e26f972bc9aea8fa925a289f2b5060   # full fetch, never --depth
git worktree add --detach $G/b44/src/6e5f4733 6e5f4733f2e26f972bc9aea8fa925a289f2b5060
( cd $G/b44/src/6e5f4733 && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b44/target-6e5f4733 cargo build --profile pane -p tiles-cli --locked )
( cd $G/b44/src/6e5f4733 && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b44/target-6e5f4733 cargo build --release -p tiles-cli --locked )
mkdir -p $G/b44/bin/pane $G/b44/bin/release $G/b44/out
cp $G/b44/target-6e5f4733/pane/tiles $G/b44/bin/pane/tiles
cp $G/b44/target-6e5f4733/release/tiles $G/b44/bin/release/tiles
```

`tiles pane` exists only in builds with debug assertions; `--profile pane` is release with `debug-assertions = true`. Log `git rev-parse HEAD`, each build's wall time and exit code, each binary's `--version` and `shasum -a 256`.

## Job F1n: a flow node bar's click focuses that node (Ghostty pane)

Every window's script starts:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b44/ws/<job>
export HOME=$G/b44/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b44/out/<job>-trace.txt
export T=$G/b44/bin/pane/tiles W TILES_SCALE=1
mkdir -p $W/bin $W/cache $G/b44/out && cd $W
```

`$G/b44/doctor.sh` = that header with `<job>` = `doctor`, then `$T doctor | tee $G/b44/out/doctor-ghostty.txt; sleep 600`. `$G/b44/F1n.sh` = the header with `<job>` = `F1n`, then:

```
cp $G/b44/rig/f1.json $W/f1.json
sleep 1; echo "cols=$(tput cols) rows=$(tput lines)" > $W/size.txt
exec $T pane $W/f1.json --trace $G/b44/out/F1n-pane-trace.txt
```

1. **Doctor:** `open -na /Applications/Ghostty.app --args --config-default-files=false --window-width=160 --window-height=40 -e $G/b44/doctor.sh`. `prompts_now` empty; still `F1n-doctor`. Expected: `ghostty`, a picture route (not `text`), cell `8x17`, scale 1. `text` or "inside tmux": F1n VOID; push the doctor file and `env` (names only), go to K6u. Close the window by its pid.
2. `open -na /Applications/Ghostty.app --args --config-default-files=false --window-width=160 --window-height=40 -e $G/b44/F1n.sh`. Log the `ps` row and the size given. Park the pointer on the menu bar.
3. Still `F1n-off`. The flow card: `CI runs` on the left; `Passed first try` (top) and `Failed first try` in the middle; `Merged green` and `Stayed red` on the right; the accent ribbon `passed on retry` with `212 passed on retry` on it. Log the flow card's box in px. Refused, cut off or no accent ribbon: F1n VOID (fixture).
4. Rest the pointer on the middle of the **`Failed first try` node bar** (the thin vertical bar of the middle column's lower node, not a ribbon). Wait 1 s. Log the status line and the tooltip. Still `F1n-node-hover`.
   - **PASS:** the status line reads `click to focus Failed first try`.
   - **FAIL:** it names another node (b37 saw `click to focus CI runs`), or it offers no click.
5. Click. Park on the menu bar, wait 1 s, still `F1n-node`. Log the header chip and the trace lines of the click.
   - **PASS:** the focus is `Failed first try` (chip and trace): its bar takes the accent, and no node name, count or share moves (ribbons may change colour; that is the design).
   - **FAIL:** the focus is `CI runs` or another node, or any text moves.
6. Click the same point again, park, still `F1n-node-clear`. **PASS:** the flow card's box against `F1n-off` = 0 px changed (log the count).
7. **A last-stage node:** rest on the middle of the **`Merged green` node bar**, wait 1 s, log the status line and the tooltip, still `F1n-leaf-hover`. Then click, park, wait 1 s, still `F1n-leaf`.
   - **PASS:** the tooltip shows `Merged green`'s values; the status line offers **no** `click to focus`; after the click the flow card's box against `F1n-off` = 0 px changed (no focus).
   - **FAIL:** a click is offered or a focus happens.
8. Type `q`. Close the window by its pid.

**F1n PASS** = steps 4-7 all PASS. Push `results.txt`, `doctor.sh`, `F1n.sh`, `rig/f1.json`, `size.txt`, both traces, the doctor file, every point and every still.

## Job K6u: a harness killed inside a synchronized update, in Warp

- **Warp:** if `/Applications/Warp.app` is missing, `brew install --cask warp`. Pre-job check, then `open -na /Applications/Warp.app`. Gatekeeper and setup only as the allowed list says. Log Warp's version and its pid.
- Warp's own shell is left as it is (its `WARP_*` variables drive Warp). Each run is a child bash. `$G/b44/k6.sh`:

```
#!/bin/bash
# $G/b44/k6.sh <run>: one K6u run inside Warp
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; W=$G/b44/ws/$1; mkdir -p $W/bin $W/cache $G/b44/out
export HOME=$G/b44/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$1\$ "
export R=$G/b44/rig W T=$G/b44/bin/release/tiles CARD_JSON=$G/b44/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex; cd $W
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
[ "$1" = K6u-doctor ] && { $T doctor | tee $G/b44/out/doctor-warp.txt; exec /bin/bash --noprofile --norc -i; }
$T run codex
echo $? | tee $W/status.txt
python3 $R/modes.py --alt > $W/alt.txt; python3 $R/modes.py > $W/main.txt; cat $W/alt.txt $W/main.txt
exec /bin/bash --noprofile --norc -i
```

1. Type `bash $G/b44/k6.sh K6u-doctor`. The `terminal:` line must name `warp` and `kitty-precut`; otherwise stop K6u and report the line. Then type `exit`.
2. Runs `K6u-1`, `K6u-2`, `K6u-3`, each in a fresh Warp tab (Cmd+T; `prompts_now` first). Type `bash $G/b44/k6.sh K6u-<n>`.
   - **The card is up** when `grep -qE 'whole:|drawn in its block|placed settled' $W/trace.txt` holds within 60 s and `$W/pid` exists. Otherwise the run is VOID: still `K6u-<n>-nocard`.
   - Still `K6u-<n>-1-card`. Click into the Warp window once, on a text row, and press `u` (the stand-in opens a synchronized update, writes "half a frame" and kills itself with SIGKILL).
   - Stills `K6u-<n>-2-held-0` at once and `K6u-<n>-3-held-2s` 2 s later. Wait for the `modes.py` lines, still `K6u-<n>-4-modes`.
   - Type `date`, wait 1 s, `date` again. Scroll the window up a page with the lib's wheel helper (log if it does not move). Still `K6u-<n>-5-live`. Type `exit`.
   - Paste into `results.txt`: `status.txt`, `alt.txt`, `main.txt`, `tail -n 8 $W/trace.txt` and `grep -n -E 'placed|ended on signal' $W/trace.txt`.

**K6u PASS** (each of the 3 runs):
- after the death no card, picture or picture strip shows anywhere, the scrollback included;
- `status.txt` reads `137`;
- `alt.txt` and `main.txt` read `kitty key flags: 0` (or `no answer`), `reset` for 1000, 1002, 1006, 1049 and 2026, `set` for 25 (log 2004 as seen);
- each `date` shows as typed (the window keeps updating);
- the trace has `the harness ended on signal 9`, and **no line containing `placed` comes after that line in the file** (file order, not the time stamps: before #225 a `placed settled` line could be written after the signal line).

**FAIL:** a picture or a strip stays, the window stops updating, a status other than 137, a flag other than 0, or a `placed` line after the signal line. A run with no `placed` line at all is still a PASS, but log it: it does not prove the race (timing).

Warp's sticky command header can hide the top rows: judge by the stills and the trace, and say so. Quit Warp by its pid at the end. Push `results.txt`, `k6.sh`, the rig files used, each run's `trace.txt`, `size.txt`, `env.txt`, `status.txt`, `alt.txt`, `main.txt`, the doctor file and every still.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b44/out`, `$G/b44/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Each job's `results.txt`** holds:
- step 0's lines and the sha built; plain build and the profile; build times; each binary's `--version` and sha256;
- the lib's sha and lib.sh's sha256; the rig sha256 used;
- the terminal's version and how it was installed; the Sparkle defaults read back (F1n); the doctor lines; every window size asked and given;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step PASS / FAIL / VOID with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at start and end; wall time.

**End:** delete `$G/b44/target-6e5f4733` and `$G/b44/bin`, `git worktree remove` the worktree, log `du -sh $G/b44` (after a failed push keep `out`, `ws` and the stills). Close all you opened, by pid. Last line: `B44 DONE`, with each job's verdict and Grok's weekly %.
