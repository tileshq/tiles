# GROK-B59: #419's held-screen row again (OpenCode in Ghostty, narrowed while a chart's block is typing), VM-B, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-A runs GROK-B56); close every window you opened before (leave windows you did not open, log them). No sign-in to any coding tool or app; OpenCode runs only on its free models; never type a password. This brief and its rig files come from branch `scratch/grok-b59-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `R419` | `scratch/grok-b59-R419` | https://github.com/tileshq/tiles/pull/419 at `6bd08e94798366e69564c93c97aa9543412c93af`: `tiles run opencode`, the window narrowed to about 100 and then 80 columns **while the chart's block is being typed**: the held screen shows OpenCode's new wrap, and the card lands whole | 419 release build | Ghostty |

**Why again (B57's R419 was VOID):** the free model (Flint 1.1) made the chart (a card file each try) but never typed the chart's block in its reply: it wrote "(two short sentences under the chart)" where the block belongs. With no block there is no hold, so the trace never said `hold: resized` and no card was drawn. Also B57 narrowed the moment the card file appeared, which comes seconds before the block (OpenCode types the block only after a second model round). This run:
1. first checks, with a short chart and no narrowing, that the model types the block (the trace shows the card drawn); if not, it switches to the next free model;
2. narrows when the **trace** first shows the card's block, not when the card file appears.

**Time box:** about 45 minutes.

## Files (from `scratch/grok-b59-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b59/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b58's) |
| `b59/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place`, `ocfree` |
| `b59/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers (only sourced here) |

Copy them to `$G/b59/rig/` and check them. A mismatch stops the job. `guard.sh` goes to `$G/b59/guard.sh` too (see the push guard).

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols | Needed |
|---|---|---|---|---|---|---|
| R419 start | Ghostty, default | 140x39 | 140 x 8 + 4 = 1124 by 699, at 0,30 | x 1124 <= 1280; y 729 <= 729 | 39 x 140 | about 40 x 140 (39 is the most rows here) |
| R419 narrowings | as above | `place $P 804 699`, then `place $P 644 699`; back with `place $P 1124 699` | 804, 644 or 1124 x 699 at 0,30 | x <= 1124 <= 1280; y 729 <= 729 | 39 x 100, 39 x 80, 39 x 140 | about 100 and 80 columns |

## Step 0: heads, screen, auth, Grok %

- **VM:** log that this is VM-B and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/419/head`. Build the pinned shas even if a PR head has moved, and log the new sha next to the pinned one; every result line then says `at <pinned sha8>, PR head now <new sha8>`.
- **Leftovers:** log the windows and apps you did not open (B57 saw Warp and Device Hub). Do not stop them.
- **Screen:** `vis`. Log `sysctl -n hw.ncpu` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b59-token-check` through the guard and delete it.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b58-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b59/rig/guard.sh` to `$G/b59/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b59/guard.sh <clone> $G/b59/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Build:** R419 runs `$G/b59/bin/419/tiles`; every line says **419 release build**.
- **Folders** (`G` = the VM user's real home): PR trees `$G/b59/src/<sha8>`; one build folder `$G/b59/target`; binaries `$G/b59/bin/<pr>/tiles`; work folders `$G/b59/ws/<run>`; `HOME=$G/b59/home` (made empty once, before the first job, shared by all jobs); output `$G/b59/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b59; JOB=<job>; . $G/b59/rig/rc1.sh; . $G/b59/rig/b51.sh`. `rc1.sh` sets `O=$G/b59/out/<job>` and builds its Swift helpers into `$G/b59/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, and `ocfree`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`. Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (1.4.0 expected).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `typ "?"` types `?`; `ty "<line>"` types a line and Return; `kc 36` Return; `kc 51` Backspace; `kc 53` Escape; `kc 119` End; `chord v "command down"` Cmd+V. `chord c "control down"` Ctrl+C. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`.
- **Pointer** with `$G/b59/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.
- R419 runs OpenCode on its free model only (no sign-in; `ocfree` picks it).

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, only when the dialog names it; log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step (keep the first try's stills under `try1-` names).
- **Cancel** on SecurityAgent "Keychain Not Found". 
- **In our own windows:** the hovers and clicks each step names and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build (once, before the job)

In your existing clone of the repo (full fetch, never `--depth`):

```
mkdir -p $G/b59/bin/419 $G/b59/home $G/b59/out/build
H=6bd08e94798366e69564c93c97aa9543412c93af
git fetch origin "+refs/pull/419/head:refs/remotes/origin/pr/419"
git cat-file -e "$H^{commit}" || git fetch origin "$H"
git worktree add --detach $G/b59/src/6bd08e94 $H
cd $G/b59/src/6bd08e94
time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b59/target cargo build --release --locked -p tiles-cli 2>&1 | tail -3; echo "419 build exit ${PIPESTATUS[0]}"
cp $G/b59/target/release/tiles $G/b59/bin/419/tiles
```

Log `git -C $G/b59/src/6bd08e94 rev-parse HEAD`, wall time and exit code, `--version`, `shasum -a 256`, `file`. A failed build: R419 is **NOT RUN** (paste the last 30 lines of the error into `results.txt`).

## Row scripts

Every window's row script, `$G/b59/<run>.sh` (`chmod 755`; Ghostty's `-e` runs it), starts with these lines, with `<run>` and `<job>` filled in, `<bin>` = `$G/b59/bin/419/tiles` and `<sha8>` = `6bd08e94`:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b59/ws/<run>; R=$G/b59/rig; O=$G/b59/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b59/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> S=$G/b59/src/<sha8> W R O
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|O|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/<run>-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

(`O` is exported, so `$O` typed in the window's own shell names the job's output folder.) Then:

- **R419's lines:**
  ```
  export TILES_TRACE=$O/<run>-trace.txt
  $T run opencode
  echo "tiles run exit $?" | tee $W/status.txt
  exec /bin/bash --noprofile --norc -i
  ```

## Opening a Ghostty window

```
$G/b59/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> -e $G/b59/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

(In the driver shell `P` is Ghostty's pid.) `$O/<run>-size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise VOID (size). Before typing, `frontpid` must be `$P` (else one click on the title bar, the pointer back to the menu bar, check again; two misses: VOID). Close with `stopapp $P` once its stills are taken.

## Job R419: the held screen after narrowing, OpenCode (#419)

1. **OpenCode's free model:** in the driver shell, `( export HOME=$G/b59/home PATH=$G/.opencode/bin:$PATH O=$G/b59/out/R419; ocfree )`. Log OpenCode's version and the model. `opencode missing on PATH` or no free model answers: R419 is VOID (quota). Keep the list of free models from `$G/b59/out/R419/opencode-models.txt`.
2. Open the window (`<run>` = `R419`, 140x39). Wait up to 30 s for OpenCode's prompt. Still `R419-1-ready`. Log the trace's first 5 lines (expected `compose: drawn by …`).
3. **Does this model type the block? (no narrowing)** Type exactly, then Return:
   `Draw a bar chart with the chart tool: weekly signups W1 120, W2 180, W3 150. Made-up example data. Put the block the tool returns in your reply exactly as written, every line.`
   Wait until the reply is finished (no change between two stills 5 s apart, up to 120 s). Still `R419-2-check`. Then `grep -n -E 'drawn in its block|whole:|placed settled|shown settled|sent settled|hold:' $O/R419-trace.txt` and log it.
   - **A card line** (`drawn in its block`, `whole:` or `… settled`) and the card on the still: the model types blocks. Go on.
   - **None:** this model does not type the block. `/exit` (Return), `stopapp $P`, and in the driver shell write the next free model into `$G/b59/home/.config/opencode/opencode.json` (`"model": "<id>"`), in this order of those listed: `opencode/deepseek-v4.1-flash-free`, `opencode/mimo-v2.6-flash-free`, `opencode/nemotron-3.5-lightning-free`; first check it with `perl -e 'alarm 90; exec @ARGV' opencode --standalone run -m <id> 'Reply with the word pong only'` (HOME = `$G/b59/home`). Then step 2 and 3 again (stills `R419-m<n>-…`). Up to 3 models; none types the block: R419 is **VOID (model)**, with every still and grep.
4. **The long reply (no chart):** type exactly, then Return:
   `Write about 250 words in six short paragraphs on why weekly signups go up and down. No chart, no tools, plain text only.`
   Wait until it is finished (as step 3). Still `R419-3-text`.
5. **The chart, narrowed while its block is typed.** In the driver shell, `W=$G/b59/ws/R419; TR=$O/R419-trace.txt; c0=$(grep -c -E 'drawn in its block|whole:|settled|hold:|entrance starts' $TR)`. Type exactly, then Return:
   `Now draw a bar chart with the chart tool: weekly signups W1 120, W2 180, W3 150, W4 240, W5 210, W6 260. Made-up example data. Put the block the tool returns in your reply exactly as written, every line, then two short sentences.`
   Then at once:
   ```
   for i in $(seq 3000); do [ "$(grep -c -E 'drawn in its block|whole:|settled|hold:|entrance starts' $TR)" -gt "$c0" ] && break; sleep 0.05; done
   log "first new card line after $((i/20)) s: $(grep -E 'drawn in its block|whole:|settled|hold:|entrance starts' $TR | tail -1)"
   place $P 804 699; log "trace lines $(wc -l < $TR)"; still R419-4-held-100 $P
   sleep 0.4; place $P 644 699; log "trace lines $(wc -l < $TR)"; still R419-5-held-80 $P
   for k in 1 2 3 4 5 6; do sleep 1; still R419-6-after-$k $P; done
   ```
   Wait until the reply is finished (as step 3). Still `R419-7-final` (still at 80 columns). Log `grep -n -E 'hold:|whole:|drawn in its block|settled' $TR` in full.
6. **Count the try:** it counts only if a `hold: resized` line was written after the step-5 chart prompt (that is, a narrowing landed while the block was held). If the first new card line was already `whole:` (the block ended before the narrowing), or no `hold: resized` came: not counted. Then `place $P 1124 699`, wait 5 s, and do step 5 again with the prompt `Draw the same data again as a line chart. Put the block the tool returns in your reply exactly as written, every line, then one short sentence.` (stills `R419-t<n>-…`). On tries 3 and 4, also try narrowing **1.5 s** after the first new card line (`sleep 1.5` before the first `place`). Up to 4 tries; none counted: R419 is **VOID (timing)**, with every try's stills and grep lines.
7. Type `/exit` and Return. Log `status.txt`. Close by pid; stop by pid any `opencode` row this job started (as B57 did).
- **PASS** (on the counted try): in `R419-4-held-100` and `R419-5-held-80`, the conversation above OpenCode's input box is wrapped at the new width, as OpenCode's own lines are at that width (compare with `R419-7-final`, taken at 80 columns after the hold), and **no line from the 140-column wrap stays at the top** (no line cut at the window's right edge, no line longer than the new width, no line that `R419-7-final` does not have). The card lands whole in `R419-7-final` (log its `cols` and `rows` from `$W/cache/cards/<id>.json`).
- **FAIL:** a held still shows text above the box from before the narrowing (cut at the right edge, or lines OpenCode's own screen no longer has), or the card is cut or missing at the end. Name the still and describe the line.
- Write out, for `R419-4-held-100`, `R419-5-held-80` and `R419-7-final`, the top three text lines above the input box as drawn. fm-vps compares the stills too.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b59/out`, `$G/b59/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b59-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b59/push/<job>` (never the build clone, never `$G/b59/out`): copy the job's files into it from `$G/b59/out/<job>`, `$G/b59/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, the doctor file, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and its build line (**419 release build**);
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, the trace lines); OpenCode's version and the free model used;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows and every shell or status line as text, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force` each `$G/b59/src/<sha8>`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b59-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b59`, then log `ls -d $G/b59` (it must say `No such file or directory`). After a failed push, delete only `$G/b59/target` and `$G/b59/bin`, keep the rest and log `du -sh $G/b59`. Last line: `B59 DONE`, with the VM, each job's verdict and Grok's weekly %.
