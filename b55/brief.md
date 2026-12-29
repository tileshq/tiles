# GROK-B55: #388's total-row Mac row at its new head faa9deb0 (T388 steps 2-5), whichever VM is free, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **The VM the message names**; close every window you opened before (leave windows you did not open, log them). No sign-in to any coding tool or app; no coding tool runs here; never type a password. This brief and its rig files come from branch `scratch/grok-b55-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `T388` | `scratch/grok-b55-T388` | https://github.com/tileshq/tiles/pull/388 at `faa9deb05769af350c10fe28d6f6480405791838`: B50R's steps 2-5, the total row, then a row it adds up (pointer on the row's NAME), then the total row again | plain, `--profile pane` | Ghostty |

Why again: in B51 the pointer on the `Germany` label offered no focus. That was a real gap (only a row's bar was a hover target); #388's new head makes a row's name answer the pointer as its bar does. This job runs B50R's steps 2-5 as written, at the new head.

**Time box:** about 25 minutes.

## Files (from `scratch/grok-b55-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b55/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b54's) |
| `b55/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` |
| `b55/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers (only sourced here) |
| `b55/rig/total.json` | `5d181840ebb3c693470f6c7b51d5083ff987504441d8b6a804f0043945ca2e63` | the table card with a total row (B50R's and B51's) |

Copy them to `$G/b55/rig/` and check them. A mismatch stops the job. `guard.sh` goes to `$G/b55/guard.sh` too (see the push guard).

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols | Needed |
|---|---|---|---|---|---|---|
| T388 | Ghostty, default (cell 8x17) | 150x39 | 150 x 8 + 4 = 1204 by 39 x 17 + 36 = 699, at 0,30 | x 0 + 1204 = 1204 <= 1280; y 30 + 699 = 729 <= 729 | 39 x 150 | the whole table |

## Step 0: heads, screen, auth, Grok %

- **VM:** log which VM this is and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/388/head`. Build the pinned sha even if the PR head has moved, and log the new sha next to it; the result line then says `at faa9deb0, PR head now <new sha8>`.
- **Leftovers:** log the windows and apps you did not open (on VM-A: Warp, Device Hub, a Tips banner, and the Rex Gatekeeper dialog left by B53's RD; see the allowed clicks). Do not stop them.
- **Screen:** `vis`. Log `sysctl -n hw.ncpu` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b55-token-check` through the guard and delete it.
- **Grok %:** log the weekly % at the start and the end. **The hard stop is 90%.** At 89%: do not start; write `NOT RUN: Grok budget` and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b54-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b55/rig/guard.sh` to `$G/b55/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b55/guard.sh <clone> $G/b55/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Build:** T388 runs `$G/b55/bin/388/tiles`; every line of its says **388 plain build, --profile pane**.
- **Folders** (`G` = the VM user's real home): PR trees `$G/b55/src/<sha8>`; one build folder `$G/b55/target`; binaries `$G/b55/bin/<pr>/tiles`; work folders `$G/b55/ws/<run>`; `HOME=$G/b55/home` (made empty once, before the first job, shared by all jobs); output `$G/b55/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b55; JOB=<job>; . $G/b55/rig/rc1.sh; . $G/b55/rig/b51.sh`. `rc1.sh` sets `O=$G/b55/out/<job>` and builds its Swift helpers into `$G/b55/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `kc`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `get_geom`, `vis`, `fits`, `stopapp`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`. Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (1.4.0 expected).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `typ "?"` types `?`; `ty "<line>"` types a line and Return; `kc 36` Return; `kc 51` Backspace; `kc 53` Escape; `kc 119` End; `chord v "command down"` Cmd+V. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`.
- **Pointer** with `$G/b55/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, only when the dialog names it; log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step (keep the first try's stills under `try1-` names).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Cancel**, once, on the Gatekeeper dialog that names **Rex** ("“Rex” is an app downloaded from the Internet…") if it is still on screen from GROK-B53's RD: take still `step0-rex-dialog` first, click Cancel, then still `step0-after-cancel`, and log both. Never its Open. If it does not go away, leave it, log it and go on (it is not in our window).
- **In our own window:** the hovers and clicks each step names (the `Germany` and `All regions` labels), and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build (once)

In your existing clone of the repo (full fetch, never `--depth`):

```
mkdir -p $G/b55/bin/388 $G/b55/home $G/b55/out/build
git fetch origin "+refs/pull/388/head:refs/remotes/origin/pr/388"
H=faa9deb05769af350c10fe28d6f6480405791838
git cat-file -e "$H^{commit}" || git fetch origin "$H"
git worktree add --detach $G/b55/src/faa9deb0 $H
cd $G/b55/src/faa9deb0
time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b55/target cargo build --profile pane -p tiles-cli --locked 2>&1 | tail -3; echo "388 build exit ${PIPESTATUS[0]}"
cp $G/b55/target/pane/tiles $G/b55/bin/388/tiles
```

Log `git -C $G/b55/src/faa9deb0 rev-parse HEAD`, the build's wall time and exit code, `--version`, `shasum -a 256`, `file`. A failed build: T388 is **NOT RUN** (paste the last 30 lines of the error into `results.txt`).

## The row script

`$G/b55/T388.sh` (`chmod 755`):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b55/ws/T388; R=$G/b55/rig; O=$G/b55/out/T388
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b55/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b55/bin/388/tiles S=$G/b55/src/faa9deb0 W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/T388-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/T388-env.txt
$T pane $R/total.json --trace $O/T388-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
```

No `exec` of tiles: the window keeps `sleep 600` after `q`. **The pane's trace** has one line per event (`start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`, `size …`, `write update=<n> kind=<kind> …`). The run must show `start terminal=ghostty pixels=yes cell=8x17 scale=1` (`cell=8x16` is also fine; log which); anything else (`scale=2` included) makes it **VOID (rig)**. `paneup` is defined in the driver shell (Guardrails).

## Job T388: the total row, a row it adds up (by its name), the total row again (#388)

Open the window (Ghostty, 150x39):

```
$G/b55/h/m m 640 5
snap T388
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=150 --window-height=39 -e $G/b55/T388.sh
sleep 3; P=$(newpid T388 Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P T388                  # OVER THE SCREEN: VOID (rig)
```

`$O/T388-size.txt` must read 150 and 39 (give or take 2 columns and 1 row); otherwise VOID (size). Before every pointer move check `frontpid` is `$P` (else one click on its title bar, the pointer back to the menu bar, check again; two misses: VOID).

1. `paneup $O/T388-trace.txt`; wait 2 s. Still `T388-1-off`. Log the `start` and `size` lines and `get_geom $P`. A refused or cut-off table: VOID (fixture).
   - **The points**, from `T388-1-off` (whole window, title bar included): the middle of the `Germany` label and of the `All regions` label, in still pixels, and the `region` header's line. In B50R and B51 the header sat at y about 120, `Germany` at about 63,147, `France` 175, `Spain` 203, `All regions` about 74,231 (still pixels). Log what this still shows, then each point in screen points (+ the window's x and y: at 0,30, `Germany` is screen 63,177, `All regions` 74,261).
2. **Hover the total row:** `$G/b55/h/m m <All regions x> <y>`. Wait 1 s. Still `T388-2-total-hover`. Log the status line (the pane's bottom row) and any tooltip.
   - **PASS:** the status line offers no `click to focus`.
3. **Click it:** `$G/b55/h/m c` at the same point, then `m 640 5`, wait 1 s. Still `T388-3-total-click`. Log the status line and the trace lines of the click.
   - **PASS:** the status line holds `the total row takes no highlight`, and neither `kept its picture` nor `highlighted`; no row takes the accent colour (compare with `T388-1-off` by eye; log `no visible change` or what changed; a tooltip left on the card does not count: log it).
4. **A row the total adds up, by its name:** `m` to the middle of the `Germany` label (on the word, not its bar), wait 1 s, still `T388-4-germany-hover`, log the status line.
   - **The point check:** if the tooltip or status line names `France` or the `region` header, the point is off the row: move to the word's middle as this still shows it (log the new point), wait 1 s, still `T388-4b-germany-hover`. Still another row: VOID (rig), with both points; no click. (On the word `Germany` with nothing offered is a FAIL of this head, not a VOID: log the point and the still.)
   - **PASS (hover):** the status line offers `click to focus Germany` (or a tooltip naming Germany shows).
   - Then `c` at that same point, `m 640 5`, wait 1 s, still `T388-5-germany`. Log the status line.
   - **PASS (click):** the status line holds `1 value highlighted`, and the `Germany` row takes the accent colour.
5. **The total row again:** `m` to `All regions`, `c`, `m 640 5`, wait 1 s. Still `T388-6-total-clear`. Log the status line and the trace lines of the click.
   - **PASS:** the status line holds `the total row takes no highlight, highlight cleared`, and not `kept its picture`; the `Germany` row is back to its colour in `T388-1-off`.
   - **FAIL:** `kept its picture`, Germany still in the accent colour, or no words at all.
6. `typ q`. Log `exit.txt`. Close the window by its pid.
- **T388 PASS** = steps 2-5 PASS. Write out each status line as text.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b55/out`, `$G/b55/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b55-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b55/push/<job>` (never the build clone, never `$G/b55/out`): copy the job's files into it from `$G/b55/out/<job>`, `$G/b55/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and its build line (**388 plain build, --profile pane**);
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; the `vis` line and every `fits` and geometry line; the window size asked and given (`size.txt`, the trace's `start` and `size` lines);
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows and every shell or status line as text, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force` each `$G/b55/src/<sha8>`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b55-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b55`, then log `ls -d $G/b55` (it must say `No such file or directory`). After a failed push, delete only `$G/b55/target` and `$G/b55/bin`, keep the rest and log `du -sh $G/b55`. Last line: `B55 DONE`, with the VM, each job's verdict and Grok's weekly %.
