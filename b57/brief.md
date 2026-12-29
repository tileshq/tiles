# GROK-B57: #264's C-P4c again (the offered name cleared first) and #419's held-screen row (OpenCode in Ghostty, narrowed twice while a chart is held), VM-B, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-A runs GROK-B56); close every window you opened before (leave windows you did not open, log them). No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b57-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job (in this order) | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `P4C` | `scratch/grok-b57-P4C` | https://github.com/tileshq/tiles/pull/264 at `46ce99ac51a124f0731dc77c71c56c691b75983a`: C-P4c with the offered name cleared first: a pasted line break is not Enter; a name another dashboard has waits for a second Enter | 264 nightly release build | Ghostty |
| `R419` | `scratch/grok-b57-R419` | https://github.com/tileshq/tiles/pull/419 at `6bd08e94798366e69564c93c97aa9543412c93af`: `tiles run opencode`, a chart held while its block types, the window narrowed to about 100 and then 80 columns: the held screen shows OpenCode's new wrap | 419 release build | Ghostty |

- Why C-P4c again: in B54 the pane reopened as `monday` offered `monday` after `w`, and keys and the paste were added to it (`mondayweek1`, then `mondayweekly` saved). That is how #264 is written. This run clears the offered name first, so the row's two checks (the paste's line break, the second Enter) are reached.
- Not here: #419's Codex half (`tiles run codex` needs a sign-in, which Grok never does): it goes to a person's Mac.

**Time box:** about 50 minutes.

## Files (from `scratch/grok-b57-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b57/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b56's) |
| `b57/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place`, `ocfree` |
| `b57/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers (only sourced here) |

Copy them to `$G/b57/rig/` and check them. A mismatch stops the job. `guard.sh` goes to `$G/b57/guard.sh` too (see the push guard).

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols | Needed |
|---|---|---|---|---|---|---|
| P4C | Ghostty, default (cell 8x17) | 150x39 | 1204 x 699 at 0,30 | x 1204 <= 1280; y 30 + 699 = 729 <= 729 | 39 x 150 | the status line |
| R419 start | Ghostty, default | 140x39 | 140 x 8 + 4 = 1124 by 699, at 0,30 | x 1124 <= 1280; y 729 <= 729 | 39 x 140 | about 40 x 140 (39 is the most rows here) |
| R419 first narrowing | as above | `place $P 804 699` | 804 x 699 at 0,30 | x 804 <= 1280; y 729 <= 729 | 39 x 100 | about 100 columns |
| R419 second narrowing | as above | `place $P 644 699` | 644 x 699 at 0,30 | x 644 <= 1280; y 729 <= 729 | 39 x 80 | about 80 columns |

## Step 0: heads, screen, auth, Grok %

- **VM:** log that this is VM-B and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/264/head refs/pull/419/head`. Build the pinned shas even if a PR head has moved, and log the new sha next to the pinned one; every result line then says `at <pinned sha8>, PR head now <new sha8>`.
- **Leftovers:** log the windows and apps you did not open (B54 saw Warp and Device Hub). Do not stop them.
- **Screen:** `vis`. Log `sysctl -n hw.ncpu` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b57-token-check` through the guard and delete it.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b56-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b57/rig/guard.sh` to `$G/b57/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b57/guard.sh <clone> $G/b57/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Builds:** P4C runs `$G/b57/bin/264n/tiles`; every line of its says **264 release build, nightly**. R419 runs `$G/b57/bin/419/tiles`; every line of its says **419 release build**.
- **Folders** (`G` = the VM user's real home): PR trees `$G/b57/src/<sha8>`; one build folder `$G/b57/target`; binaries `$G/b57/bin/<pr>/tiles`; the #264 project folder `$G/b57/proj`; work folders `$G/b57/ws/<run>`; `HOME=$G/b57/home` (made empty once, before the first job, shared by all jobs); output `$G/b57/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b57; JOB=<job>; . $G/b57/rig/rc1.sh; . $G/b57/rig/b51.sh`. `rc1.sh` sets `O=$G/b57/out/<job>` and builds its Swift helpers into `$G/b57/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, and `ocfree`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`. Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (1.4.0 expected).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `typ "?"` types `?`; `ty "<line>"` types a line and Return; `kc 36` Return; `kc 51` Backspace; `kc 53` Escape; `kc 119` End; `chord v "command down"` Cmd+V. `chord c "control down"` Ctrl+C. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`.
- **Pointer** with `$G/b57/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.
- **Nothing is fetched** in P4C. R419 runs OpenCode on its free model only (no sign-in; `ocfree` picks it).

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, only when the dialog names it; log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step (keep the first try's stills under `try1-` names; for P4C, also remove the files that try saved in `$P` first and log which).
- **Cancel** on SecurityAgent "Keychain Not Found". 
- **In our own windows:** the hovers and clicks each step names (none are clicks on a card here), and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Builds (once, before the first job)

In your existing clone of the repo (full fetch, never `--depth`):

```
mkdir -p $G/b57/bin/264n $G/b57/bin/419 $G/b57/home $G/b57/out/build $G/b57/proj
for N in 264:46ce99ac51a124f0731dc77c71c56c691b75983a 419:6bd08e94798366e69564c93c97aa9543412c93af; do
  P=${N%%:*}; H=${N#*:}
  git fetch origin "+refs/pull/$P/head:refs/remotes/origin/pr/$P"
  git cat-file -e "$H^{commit}" || git fetch origin "$H"
  git worktree add --detach $G/b57/src/${H:0:8} $H
done
cd $G/b57/src/46ce99ac
time env -u TILES_DESIGN_PACK TILES_VERSION=0.4.1-nightly.20270103.1 RUSTFLAGS="$(sh scripts/release-rustflags.sh)" CARGO_TARGET_DIR=$G/b57/target \
  cargo build --release --locked -p tiles-cli --features nightly 2>&1 | tail -3; echo "264 build exit ${PIPESTATUS[0]}"
cp $G/b57/target/release/tiles $G/b57/bin/264n/tiles
cd $G/b57/src/6bd08e94
time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b57/target cargo build --release --locked -p tiles-cli 2>&1 | tail -3; echo "419 build exit ${PIPESTATUS[0]}"
cp $G/b57/target/release/tiles $G/b57/bin/419/tiles
```

Log for each: `git -C $G/b57/src/<sha8> rev-parse HEAD`, wall time and exit code, `--version`, `shasum -a 256`, `file`. The two binaries must differ (sha256); the same: `touch $G/b57/src/6bd08e94/crates/tiles-cli/src/main.rs`, build 419 again and log both. Also `$G/b57/bin/264n/tiles --help | grep -n -w pane` (it must list `tiles pane`). A build that fails: its job is **NOT RUN** (paste the last 30 lines of the error into `results.txt`); the other job goes on.

## Row scripts

Every window's row script, `$G/b57/<run>.sh` (`chmod 755`; Ghostty's `-e` runs it), starts with these lines, with `<run>`, `<job>`, `<bin>` and `<sha8>` filled in (`$G/b57/bin/264n/tiles` and `46ce99ac` for P4C; `$G/b57/bin/419/tiles` and `6bd08e94` for R419):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b57/ws/<run>; R=$G/b57/rig; O=$G/b57/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b57/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> S=$G/b57/src/<sha8> W R O
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|O|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/<run>-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

(`O` is exported, so `$O` typed in the window's own shell names the job's output folder.) Then:

- **P4C's lines:**
  ```
  export P=$G/b57/proj TILES_STATE_DIR=$G/b57/proj/.state PS1='p4$ '
  mkdir -p $P && cd $P
  exec /bin/bash --noprofile --norc -i
  ```
  Commands are typed into that shell with `ty`, **inside single quotes** (`ty '$T pane weekly'`), so the window's shell expands `$T`, `$S`, `$P`, `$O` and `$?`. No typed line holds a double quote.
- **R419's lines:**
  ```
  export TILES_TRACE=$O/<run>-trace.txt
  $T run opencode
  echo "tiles run exit $?" | tee $W/status.txt
  exec /bin/bash --noprofile --norc -i
  ```

## Opening a Ghostty window

```
$G/b57/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> -e $G/b57/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

(In the driver shell `P` is Ghostty's pid; in P4C's window `$P` is the project folder.) `$O/<run>-size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise VOID (size). Before typing, `frontpid` must be `$P` (else one click on the title bar, the pointer back to the menu bar, check again; two misses: VOID). Close with `stopapp $P` once its stills are taken.

## Job P4C: #264 C-P4c with the offered name cleared (Ghostty, 150x39)

In the driver shell first: `printf 'week 1\n' | pbcopy; pbpaste | od -c | head -2` (log it). Open the window (`<run>` = `P4C`). Then type:

1. `$T pane $S/fixtures/pane/dashboard.json --save weekly.tiles`; wait 3 s; `q`. (This makes `weekly.tiles` in this batch's own folder.) Then `$T pane $S/fixtures/pane/dashboard.json`; wait 3 s; `w`; type `monday`; Return; wait 1 s; still `P4C-0-monday`; `q`. Log `ls -l $P`.
2. `$T pane monday`; wait 3 s. Press `w`; still `P4C-1-offered` (log the name shown after `save as`). Press Backspace (`kc 51`) as many times as the offered name has letters, plus 2; still `P4C-2-cleared`: the line must read `save as ▏` with nothing after it.
3. Cmd+V (`chord v "command down"`); wait 1 s; still `P4C-3-paste`. Log the status line as text. Then Escape (`kc 53`); wait 1 s; still `P4C-4-esc`.
4. Press `w`; Backspace as in step 2 (still `P4C-5-cleared`, `save as ▏`); type `weekly`; Return; wait 1 s; still `P4C-6-first-enter`. Return again; wait 1 s; still `P4C-7-second-enter`. `q`; wait 2 s; still `P4C-8-shell`.
5. Type `ls -l $P`; log it.
- **PASS:** the paste puts `week1` in the name (`save as week1`; the space is refused with `a name is letters, digits, - and _, 64 at most`, or dropped), and **nothing is saved** (no `saved as` line; no `week1.tiles` in `ls`), the line break not taken as Return. The first Return on `weekly` says `weekly is another dashboard saved here; Enter again replaces it, Esc keeps it`; the second Return saves (`saved as weekly`).
- **FAIL:** the paste saves a file, or the first Return on `weekly` saves at once with no line.
- Also log, as a fact for the 264 lane: what `w` offered in step 2 (`monday`), and whether typing after it appended (B54) or replaced.

## Job R419: the held screen after narrowing, OpenCode (#419)

1. **OpenCode's free model:** in the driver shell, `( export HOME=$G/b57/home PATH=$G/.opencode/bin:$PATH O=$G/b57/out/R419; ocfree )`. `opencode missing on PATH` or no free model answers: R419 is VOID (quota). Log OpenCode's version and the model.
2. Open the window (`<run>` = `R419`, 140x39). Wait 25 s. Still `R419-1-ready`. Log the first 5 lines of `$O/R419-trace.txt` (they name the route; expected a composed screen, `compose: drawn by …`).
3. **The long reply first (no chart):** type exactly, then Return:
   `Write about 250 words in six short paragraphs on why weekly signups go up and down. No chart, no tools, plain text only.`
   Wait until the reply is finished (no change between two stills 5 s apart, up to 120 s). Still `R419-2-text`.
4. **The chart, held while its block types:** in the driver shell, `n0=$(ls $W/cache/cards/*.json 2>/dev/null | wc -l)` where `W=$G/b57/ws/R419`. Type exactly, then Return:
   `Now draw a bar chart with the chart tool: weekly signups W1 120, W2 180, W3 150, W4 240, W5 210, W6 260. Use made-up example data. Then two short sentences under it.`
   Then, at once in the driver shell, wait for the card's file and narrow:
   ```
   for i in $(seq 1500); do [ "$(ls $W/cache/cards/*.json 2>/dev/null | wc -l)" -gt "$n0" ] && break; sleep 0.2; done; log "card file after $((i/5)) s"
   place $P 804 699; still R419-3-held-100 $P
   sleep 0.5; place $P 644 699; still R419-4-held-80 $P
   for k in 1 2 3 4 5 6; do sleep 1; still R419-5-after-$k $P; done
   ```
   Wait until the reply is finished (as step 3). Still `R419-6-final`.
5. **Count the try:** `grep -n 'hold:' $O/R419-trace.txt` and log every line. The try counts only if a `hold: resized` line comes after the card's file appeared (the narrowing landed while the chart was held). Not counted: `place $P 1124 699`, wait 5 s, type `Draw the same data again as a line chart, then one short sentence.` and do step 4 again (stills `R419-t<n>-…`). Up to 3 tries; none counted: R419 is VOID (timing), with every try's stills and `hold:` lines.
6. Type `/exit` and Return (or Ctrl+C twice, 1 s apart). Log `status.txt`. Close by pid.
- **PASS** (on the counted try): in `R419-3-held-100` and `R419-4-held-80`, the conversation above OpenCode's input box is wrapped at the new width: its paragraph lines break as OpenCode's own lines do at that width (compare with `R419-6-final`, taken at the same 80 columns after the hold), and **no line from the 140-column wrap stays at the top** (no line cut at the window's right edge, no line longer than the new width, no line that `R419-6-final` does not have). The card lands whole in `R419-6-final` (log its size from `$W/cache/cards/<id>.json`: `cols` and `rows`).
- **FAIL:** a held still shows text above the box from before the narrowing (cut at the right edge, or lines OpenCode's own screen no longer has), or the card is cut or missing at the end. Name the still and describe the line.
- Write out, for `R419-3-held-100`, `R419-4-held-80` and `R419-6-final`, the top three text lines above the input box as drawn. fm-vps compares the stills too.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b57/out`, `$G/b57/ws`, `$G/b57/proj` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b57-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b57/push/<job>` (never the build clone, never `$G/b57/out`): copy the job's files into it from `$G/b57/out/<job>`, `$G/b57/ws/<run>` and, for P4C, a listing of `$P` (`ls -la`) and its saved `.tiles` files, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, the doctor file, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and its build line (**264 release build, nightly** or **419 release build**);
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, the trace lines); OpenCode's version and the free model used;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows and every shell or status line as text, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force` each `$G/b57/src/<sha8>`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b57-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b57`, then log `ls -d $G/b57` (it must say `No such file or directory`). After a failed push, delete only `$G/b57/target` and `$G/b57/bin`, keep the rest and log `du -sh $G/b57`. Last line: `B57 DONE`, with the VM, each job's verdict and Grok's weekly %.
