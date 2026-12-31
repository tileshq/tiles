# GROK-B66: #419's held screen, #500 in Terminal, the mcp_life loop, CI's macOS leg for #503, #505 and #491, Page Up/Down in Warp and Rex, Thu 31 Dec 2026

Repo https://github.com/tileshq/tiles. **Two VMs if both are free: VM A runs the window jobs (R419, T500, PG), VM B the jobs with no window (MCPLIFE, LEGS).** One VM only: run R419, T500, LEGS, MCPLIFE, PG in that order. No sign-in to any coding tool or app; OpenCode runs only on its free models or on this batch's scripted model; never type a password. **Nothing here signs or publishes anything; no secret is used.** This brief and its rig files come from branch `scratch/grok-b66-brief` at the commit named in the message; read them from that commit only and check every sha256 below. **Stills only:** never a recording or video of any sort.

| Job | VM | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|---|
| `R419` | A | `scratch/grok-b66-R419` | https://github.com/tileshq/tiles/pull/419 at `21de0a530699a81192943e101697914929ab8f60`: the window narrowed **while a chart's block is still being typed** (the scripted model types it slowly), so the held screen must show OpenCode's new wrap; contrast main | 419 and main release builds | Ghostty |
| `T500` | A | `scratch/grok-b66-T500` | https://github.com/tileshq/tiles/pull/500 at `9bb03a27c2fafa9a8c8b488e3897abc086a318e8`: in Apple Terminal a chart is ONE row, `▍ <title> · in the Tiles window beside this terminal`, the window beside Terminal shows the card, the reply goes on right under it | 500 release build | Terminal |
| `PG` (last on A) | A | `scratch/grok-b66-PG` | Page Up / Page Down with two cards on screen, in Warp and in Rex, on main `59ce6387026d16e66f37c6cce3dfc913e65c4db7`: no torn card piece | main release build | Warp, Rex |
| `MCPLIFE` | B | `scratch/grok-b66-MCPLIFE` | main `59ce6387026d16e66f37c6cce3dfc913e65c4db7`: one test (`mcp_life`'s INT case) 200 times in the foreground, 10 times under the old launch, 200 times under the fixed launch | debug test build | none |
| `LEGS` | B | `scratch/grok-b66-LEGS` | CI's macOS lint and test leg (`macleg.sh`, INT/QUIT fix in) for #503 at `912ceec72a8598429f4bcb5d27e66373fff532e4`, #505 at `c97ec8386e7a1e8dd43d22c6caa219675502475b`, #491 at `aa6b2b44ce5edda51893c169c6393c6ef8ced05a` | macleg's own | none |

## Files (from `scratch/grok-b66-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b66/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` |
| `b66/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b66/rig/intents/arabic.json` | `a8d1cc623131e9e3de4101ef235e8f427889acd43d8dbb03d50842d25a92701b` |
| `b66/rig/intents/churn.json` | `d61acc87f4ed71f6f02ef41720d782c8d3b9bf7a8d7a7ce32e52609ca631cd73` |
| `b66/rig/intents/weekly.json` | `0ff26b12d5cdb1066c119c615c62dfb7347ca9b4a25602a7c94da4cf3dd157d9` |
| `b66/rig/jobs.txt` | `0bd95d6ba0e3327be6039ca19b0c0c187170ed52d4d839c6fdf8eed003da1b03` |
| `b66/rig/macleg.sh` | `ca3e64099518fefc0ef5a71de9a075e640b1881b6fa0e3a8b9bacdb2fc46bd52` |
| `b66/rig/mcplife-loop.sh` | `b25b52349614273da42014414c092bff62757630d935d0b079438b07d3e34c1f` |
| `b66/rig/model.py` | `4a73360877a2ca139e4d83acc0ede715f710d6c740783f873f39f124f4533eb3` |
| `b66/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` |
| `b66/rig/slowmodel.py` | `b45a8227023be2207b316e44f87156d150eef2ff49c1c2f06ae98a7e32b22ba2` |
| `b66/rig/slowstart.sh` | `449e38074d405430bd00401eaf91502e43c8de99ade51271db79292c16da63fb` |

Copy `b66/rig/` to `$G/b66/rig/` (`G` = the VM user's real home), keeping `intents/`, and check every sha256; a mismatch stops the batch. Copy `guard.sh` also to `$G/b66/guard.sh`, outside every result branch, never staged.

## Step 0 (each VM): usage, setup, heads

- **Grok %:** log the weekly % at the start, after each job and at the end. **At 80% or more at the start, run only R419, T500 and LEGS's #503 and #505 lines** (drop the #491 line from `jobs.txt` on the VM and say so). **Hard stop at 80% mid-batch:** finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, stop.
- Log the VM (A or B), `uname -m` (must be `arm64`), `sw_vers`, `sysctl -n sysctl.proc_translated` (must be `0`; under Rosetta the batch is VOID), `sysctl -n hw.ncpu`, `sysctl -n vm.loadavg`, `/bin/bash --version | head -1`, `/usr/bin/python3 --version`.
- **OpenCode (VM A):** expected at `$G/.opencode/bin/opencode` (B57-B61 used it). Missing: install it for this user only with OpenCode's own installer, `curl -fsSL https://opencode.ai/install | bash` (into `~/.opencode`, no sudo). Log `opencode --version`.
- **Rust:** if `cargo` is missing, install it user-local only: `export RUSTUP_HOME=$G/b66/rustup CARGO_HOME=$G/b66/cargo; curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path; . $CARGO_HOME/env`. Log `cargo --version`.
- **Heads:** log `git ls-remote https://github.com/tileshq/tiles.git refs/heads/main refs/pull/419/head refs/pull/500/head refs/pull/503/head refs/pull/505/head refs/pull/491/head`. R419, T500 and PG build the pinned shas even if a head has moved; log the new sha next to the pinned one, and every result line then says `at <pinned sha8>, PR head now <new sha8>`. LEGS: see its job.
- **Push auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b66-token-check` through the guard and delete it.
- **Leftovers:** log windows and apps you did not open; do not stop them. Do not delete `scratch/grok-b26-*` through `scratch/grok-b65-*`.

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`. The one exception is inside `mcplife-loop.sh`: its `ps -o ignored= -p $$` prints only the signal mask of its own shell.
   - To find the pid of an app you opened: `snap <name>` before and `newpid <name> <binary path part>` after `open -na` (`rc1.sh`); log the rows you used.
2. **Push guard, before every push** (the token-check branch too). It holds the six patterns P1-P6, each written in two pieces.
   - `git add` everything for the push; `$G/b66/guard.sh <clone> $G/b66/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern), `git add results.txt`, run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat with the dropped list.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Folders:** one full clone `$G/b66/repo` (never `--depth`); trees `$G/b66/src/<sha8>` (git worktree); one build folder `$G/b66/target`; binaries `$G/b66/bin/<name>/tiles`; work folders `$G/b66/ws/<run>`; output `$G/b66/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers (VM A):** in each job's driver shell, `G=<real home>; B=b66; JOB=<job>; . $G/b66/rig/rc1.sh; . $G/b66/rig/b51.sh`. `rc1.sh` sets `O=$G/b66/out/<job>` and builds its Swift helpers into `$G/b66/h` once. Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, `ocfree`, and `b51.sh`'s `menus`, `menukey`, `press`, `rexready`. Never the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`. Also define in the driver shell:
  ```
  now(){ perl -MTime::HiRes=time -e 'printf "%.3f\n", time'; }
  rows(){ [ -f "$1/block-start.rows" ] && wc -l < "$1/block-start.rows" | tr -d ' ' || echo 0; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version.
- **Keys** through System Events only (`rc1.sh`): `ty "<line>"` types a line and Return; `typ q` types `q`; `kc 36` Return; `kc 53` Escape; `kc 116` Page Up; `kc 121` Page Down; `chord t "command down"` Cmd+T. Shift+Page Up: `osascript -e 'tell application "System Events" to key code 116 using {shift down}'` (121 for Shift+Page Down). Never `osascript` with `tell application "Ghostty"`, `"Terminal"`, `"Warp"`, `"iTerm2"` or `"Rex"`.
- **Pre-job check:** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog the allowed list does not name makes that job VOID, with that still. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp` or `kill <pid>`). **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding: still, full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, Warp or Rex, only when the dialog names that app; log its "… downloaded this file …" line. A second click on **the same dialog** is allowed if the first does not take. Any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. Then check `frontpid` is our window's pid; if a key went to the dialog, that run is VOID and may be run again once from its first step (first try's stills kept under `try1-` names).
- **Don't Allow** on Rex's microphone prompt and on any "Rex Server would like to access files in your Documents folder" prompt (B61 saw it).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **In our own windows:** the keys each step names, and one click on our window's title bar when `frontpid` is wrong (two misses: that run is VOID). Rex: keys only, never a click on its onboarding, sidebar or buttons; any sign-in screen: no click, Rex VOID. Warp: any account or sign-in screen: no click, Warp VOID.
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change.

## Build (VM A, once, before R419)

```
mkdir -p $G/b66/bin $G/b66/out/build
git clone https://github.com/tileshq/tiles.git $G/b66/repo   # or reuse an existing full clone: git fetch origin
cd $G/b66/repo
git fetch origin "+refs/pull/419/head:refs/remotes/origin/pr/419" "+refs/pull/500/head:refs/remotes/origin/pr/500" main
for p in 419:21de0a530699a81192943e101697914929ab8f60 500:9bb03a27c2fafa9a8c8b488e3897abc086a318e8 main:59ce6387026d16e66f37c6cce3dfc913e65c4db7; do
  n=${p%%:*}; H=${p#*:}
  git cat-file -e "$H^{commit}" || git fetch origin "$H"
  git worktree add --detach $G/b66/src/${H:0:8} $H
  ( cd $G/b66/src/${H:0:8} && time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b66/target cargo build --release --locked -p tiles-cli 2>&1 | tail -3; echo "$n build exit ${PIPESTATUS[0]}" )
  mkdir -p $G/b66/bin/$n && cp $G/b66/target/release/tiles $G/b66/bin/$n/tiles
done
```

Log for each: `git -C $G/b66/src/<sha8> rev-parse HEAD`, wall time, exit code, `--version`, `shasum -a 256`, `file` (`Mach-O 64-bit executable arm64`). A failed build makes the jobs that use it **NOT RUN** (paste the last 30 lines of the error into their `results.txt`).

## Row scripts (VM A)

Every window's row script `$G/b66/<run>.sh` (`chmod 755`) starts with these lines, with `<run>`, `<job>`, `<bin>` (`$G/b66/bin/<name>/tiles`) filled in:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b66/ws/<run>; R=$G/b66/rig; O=$G/b66/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> W R O
export OPENCODE_DISABLE_MODELS_FETCH=1 OPENCODE_DISABLE_AUTOUPDATE=1 OPENCODE_DISABLE_LSP_DOWNLOAD=1 OPENCODE_DISABLE_SHARE=1
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

Then the job's own lines. **Model homes:** a row that runs OpenCode on its **free model** sets `export HOME=$G/b66/home XDG_CONFIG_HOME=$G/b66/home/.config`; a row on the **scripted model** sets `export HOME=$G/b66/home-s XDG_CONFIG_HOME=$G/b66/home-s/.config`. Make both folders once, empty, before the first job. Every row ends:

```
$T doctor > $O/<run>-doctor.txt 2>&1; grep -E '^ *terminal:' $O/<run>-doctor.txt
tput cols > $W/size.txt; tput lines >> $W/size.txt; cp $W/size.txt $O/<run>-size.txt
env | grep -E '^(TILES_[A-Z_]*|T|W|O|TERM|TERM_PROGRAM|HOME|LANG)=' > $O/<run>-env.txt
export TILES_TRACE=$O/<run>-trace.txt
$T run opencode
echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
```

A doctor `terminal:` line that says `route text` where a picture route is expected (Ghostty, Warp, Rex), or `inside tmux`: that run is VOID (rig); push the doctor file.

**The scripted model** (`slowmodel.py`, `model.py`): an OpenAI-compatible chat API on 127.0.0.1, no key, no account, no network. Start it in the driver shell before the window, one per run, and stop it by its pid after:
`MP=$(bash $G/b66/rig/slowstart.sh $G/b66/rig $G/b66/ws/<run>/model <pace> $G/b66/home-s | tail -1); log "model pid $MP"`. It points OpenCode (in `home-s`) at itself. Prompt `say prose please` gets six paragraphs of plain text; `chart weekly as bars` makes one bar chart (`intents/weekly.json`) and a reply that types the chart's 15-row block **one row every `<pace>` seconds**, then two sentences; `chart churn as bars` and `chart arabic please` do the same with `churn.json` and `arabic.json`. The first block row writes `$G/b66/ws/<run>/model/block-start`, and each row a line in `block-start.rows`. Push the `model` folder (`model.jsonl`, `block-start*`, `model.log`) with each run.

## Opening a Ghostty window

```
$G/b66/h/m m 640 5
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=140 --window-height=39 -e $G/b66/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>
```

The screen is 1280x800 at 1x, a window at most 1280x699 pt from y = 30. 140x39 is 1124 x 699 pt at 0,30. `$O/<run>-size.txt` must say 140 and 39 (give or take 2 columns, 1 row), else VOID (size). `frontpid` must be `$P` before typing. Close with `stopapp $P` once its stills are taken.

## Job R419 (VM A): the held screen after narrowing (#419)

**Why the scripted model:** B57 and B59 used a live model, which types the whole block in one go, so no narrowing ever landed while the block was held, and the hold was never tested. Here the scripted model types the block one row every **0.5 s** (15 rows, about 7.5 s), and the driver narrows **0.6 s and 1.5 s after the block's first row**, as the fm-vps replay that reached `hold: resized` did.

One **try** = one fresh window and one fresh model. `<run>` = `R419-h<n>` (head, bin `419`) or `R419-m<n>` (main, bin `main`). For each try:
1. `RD=$G/b66/ws/<run>/model; MP=$(bash $G/b66/rig/slowstart.sh $G/b66/rig $RD 0.5 $G/b66/home-s | tail -1)`. Then open the Ghostty window on `<run>.sh` (scripted-model home). Wait 15 s; still `<run>-1-ready $P`; log the trace's first 3 lines (`tiles session … on the kitty-placeholders route`, `compose: drawn by …`).
2. `ty "say prose please"`; wait 10 s; still `<run>-2-prose $P`.
3. The chart, narrowed while its block is typed:
   ```
   ty "chart weekly as bars"
   for i in $(seq 1800); do [ -s $RD/block-start ] && break; sleep 0.05; done
   t0=$(cat $RD/block-start); log "block starts at $t0 (waited $((i/20)) s)"
   sleep 0.6; log "narrow to 100 at +$(echo "$(now) - $t0" | bc) rows typed $(rows $RD)"; place $P 804 699
   still <run>-3-held-100 $P; log "held-100 still at +$(echo "$(now) - $t0" | bc) rows $(rows $RD)"
   sleep 0.3; log "narrow to 80 at +$(echo "$(now) - $t0" | bc) rows $(rows $RD)"; place $P 644 699
   still <run>-4-held-80 $P; log "held-80 still at +$(echo "$(now) - $t0" | bc) rows $(rows $RD)"
   sleep 1; still <run>-5-held-80b $P; log "held-80b still rows $(rows $RD)"
   for i in $(seq 60); do [ "$(rows $RD)" -ge 15 ] && break; sleep 0.5; done; sleep 5
   still <run>-6-final $P
   grep -n -E 'hold:|whole:|drawn in its block|settled' $O/<run>-trace.txt
   ```
   No `block-start` in 90 s: the try is VOID (model); log `tail -5 $RD/model.jsonl`.
4. Type `/exit`, Return. Log `status.txt`. `stopapp $P`; `kill $MP`.
- **A try counts** only if its trace has a `hold: resized` line and the `held-100` still was taken with fewer than 15 rows typed. Head: tries until **3 count**, at most 5. Main: **2 counted tries** (at most 4), after the head's.
- For each held still and the final one, write the top three text lines above OpenCode's input box as drawn, and say whether any line is longer than the window or cut at its right edge.
- **PASS (head)**: in every counted head try, `-3-held-100`, `-4-held-80` and `-5-held-80b` show the conversation above OpenCode's input box wrapped at the new width, as OpenCode's own lines are at that width (compare `-6-final`, which is at 80 columns after the hold): no line from the 140-column wrap stays (no line cut at the right edge, no line longer than the window, none that `-6-final` lacks); and the card lands whole in `-6-final` (log `cols` and `rows` from `$W/cache/cards/<id>.json`).
- **FAIL (head)**: a held still shows text from before the narrowing (cut at the right edge, or lines OpenCode's screen no longer has), or the card is cut or missing at the end. Name the still and the line.
- **Main (contrast, no verdict of its own):** say for each counted main try whether the held stills keep the 140-column wrap (expected on main) or show the new wrap.
- **VOID (timing)** if fewer than 3 head tries count.

## Job T500 (VM A): Apple Terminal, a chart as one row (#500)

Terminal may be the app this job's own shell runs in. **Never stop Terminal's process.** Close only the windows this job opened: type `exit`, then Cmd+W while `frontpid` and the window's title show it is ours. Each run is a `.command` file opened with `snap tt-<n>; open -a Terminal $G/b66/<run>.command; sleep 5; newpid tt-<n> Terminal.app/Contents/MacOS/Terminal` (a new pid means Terminal was not running before; log which case). Each `.command` is the row header with bin `500`, then `printf '\033[8;40;140t'; sleep 1` (Terminal sizes the window to 40 x 140), then the ending above. `size.txt` must say 140 and 40 (give or take 2, 1), else VOID (size).

1. **Doctor:** `$G/b66/T500-doctor.command` = the row header, then `$T doctor | tee $O/doctor.txt; $T check | tee $O/check.txt; echo "check exit ${PIPESTATUS[0]}"`. Whole still `T500-1-doctor`. Expected `terminal: apple-terminal, route text` and the line that tiles run shows each session's cards in a window beside this terminal. Log both lines.
2. **Live model:** in the driver shell `( export HOME=$G/b66/home XDG_CONFIG_HOME=$G/b66/home/.config PATH=$G/.opencode/bin:$PATH; ocfree )`; log OpenCode's version and the model. Open `T500-oc.command` (free-model home). Wait 20 s; whole still `T500-2-ready`. Type exactly, then Return:
   `Draw a bar chart with the chart tool: weekly signups W1 120, W2 180, W3 150. Made-up example data. Put the block the tool returns in your reply exactly as written, every line, then two short sentences.`
   Wait for `whole:` or `window: opened` in the trace (up to 300 s), then until the reply is finished (two whole stills 5 s apart are the same: `cmp`; up to 120 s). Whole still `T500-3-card` (Terminal and the Tiles window beside it). Then, with `frontpid` = Terminal: `chord a "command down"; chord c "command down"; sleep 1; pbpaste > $O/T500-3-screen.txt`. Log `grep -n -E '▍|PNG:|/Users/|\[tile:' $O/T500-3-screen.txt` and the 6 lines from the `▍` line on (`grep -n -A5 '▍' $O/T500-3-screen.txt`). Log every `window:` line of the trace.
   - **Does the model type the block?** No `whole:`/`window: opened` line and no `▍` line: this model does not. Type `/exit`, close the window, write the next free model into `$G/b66/home/.config/opencode/opencode.json` (`"model": "<id>"`, the order `ocfree` tried), check it with `perl -e 'alarm 90; exec @ARGV' opencode --standalone run -m <id> 'Reply with the word pong only'`, and run step 2 again (stills `T500-m<n>-…`). Up to 3 models. None types the block: run step 2 on the **scripted model** instead (`MP=$(bash $G/b66/rig/slowstart.sh $G/b66/rig $G/b66/ws/T500-s/model 0.05 $G/b66/home-s | tail -1)`, `.command` with the scripted-model home, prompt `chart weekly as bars`, stills `T500-s-…`), and every result line says **scripted reply**.
3. **Arabic (optional, scripted model):** `MP=$(bash $G/b66/rig/slowstart.sh $G/b66/rig $G/b66/ws/T500-ar/model 0.05 $G/b66/home-s | tail -1)`; open `T500-ar.command` (scripted-model home); wait 15 s; `ty "chart arabic please"`; wait for `whole:` or `window: opened` (60 s) and 5 s more; whole still `T500-4-arabic`; copy the screen as in step 2 to `$O/T500-4-screen.txt`; log `grep -n -A3 '▍' $O/T500-4-screen.txt` and `grep -c '?' $O/T500-4-screen.txt`. `/exit`, close, `kill $MP`.
- **PASS** (step 2's counted run): the card is **exactly one row** on the screen and in `-screen.txt`: `▍ ` + the chart's title + ` · in the Tiles window beside this terminal`; no value rows under it (no `W1`… or `signups: …` lines from the card), no `PNG:` and no `/Users/` anywhere on Terminal's screen, no `[tile:` text; the trace has `window: opened with <id>` and the Tiles window beside Terminal shows the card (bars) on `T500-3-card`; and the reply's own text goes on right under the card row (the next non-blank line is the model's sentence).
- **FAIL:** value rows, a `PNG:` line, a `/Users/` path, `[tile:` text, a card of more than one row, no Tiles window, or no reply text under it. Name the still and quote the lines.
- **Arabic PASS (optional):** one row starting `▍ المبيعات حسب المدينة`, no `?` in it. Say what is drawn either way; it is not part of T500's verdict.
- Close every window this job opened; stop any OpenCode or model process it started, by pid.

## Job PG (VM A, last): Page Up / Page Down in Warp and Rex, main

A finding from the old painter (Grok vm3, v0.3.x): Page Up / Page Down in Warp and Rex tore a card (an old card's header over the new card's title, an axis row over the reply text). This checks the composed screen on main. Bin `main`, scripted model (fixed cards, no live-model variance), pace 0.05.

**Warp:** if `/Applications/Warp.app` is missing, `brew install --cask warp`. `snap warp; open -na /Applications/Warp.app; sleep 8; PW=$(newpid warp Warp.app/Contents/MacOS/)`. Log Warp's version and pid. `set_size $PW 1000 690`, log `get_geom $PW`. New tab: Cmd+T (`prompts_now` first). Start the model (`MP=$(bash $G/b66/rig/slowstart.sh $G/b66/rig $G/b66/ws/PG-warp/model 0.05 $G/b66/home-s | tail -1)`), then type `bash $G/b66/PG-warp.sh` (scripted-model home). The doctor line must say `warp` and `kitty-precut`.
**Rex:** if `/Applications/Rex.app` is missing, `brew install --cask rex-app`; `xattr -dr com.apple.quarantine /Applications/Rex.app` (log `xattr -p com.apple.quarantine /Applications/Rex.app` before and after). `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. `fits $PX PG`; if not inside, `place $PX 867 558`. `rexready $PX $G/b66/ws/rexready` (log every line; it must say `a Rex shell tab ran the marker`). Start the model as for Warp (folder `PG-rex`), then type `bash $G/b66/PG-rex.sh`. The doctor line must say `rex` and `kitty-precut`.

In each terminal (`<t>` = `warp` or `rex`, `<p>` = `$PW` or `$PX`):
1. Wait 15 s. `ty "chart weekly as bars"`; wait for one `whole:` line in the trace (60 s), 3 s more. `ty "chart churn as bars"`; wait for a second `whole:` line (60 s), 3 s more. Still `PG-<t>-1-two-cards <p>` (the first card is above the window, or partly).
2. Page Up three times, one press a second, a still after each (`PG-<t>-2-up<n> <p>`); then Page Down three times the same way (`PG-<t>-3-down<n>`).
3. Shift+Page Up once, still `PG-<t>-4-shift-up`; Shift+Page Down once, still `PG-<t>-5-shift-down`.
4. `/exit`, Return; log `status.txt`; `kill $MP`. Warp: close the tab with `exit`; at the end `stopapp $PW`. Rex: `exit` in its tab; at the end `stopapp $PX`.
- Log the trace's `hold:`, `whole:` and `scroll` lines for each terminal.
- **PASS** (per terminal): in every still each card is whole where its block is, or not drawn where its block is off screen; no card piece (a header, an axis row, a band) stands over reply text or over the other card's title; after the last Page Down the screen matches `-1-two-cards`. **FAIL:** any torn piece; name the still and the press. If the keys move nothing, say so: the row still passes or fails on what is drawn.

## Job MCPLIFE (VM B): the mcp_life INT case, 200 runs at main

B65's two macOS legs failed `no_tiles_mcp_outlives_its_agent_however_the_agent_ends` at `mcp_life.rs:135` ("INT, /bin/sh, try 0 … still runs 20 s"): macleg.sh started tests as a background job of macOS's `/bin/bash` 3.2, which leaves SIGINT ignored. This batch's macleg.sh resets INT and QUIT before its exec. `mcplife-loop.sh` checks both. Run each from your own terminal shell, with **`/bin/bash`** (not a Homebrew bash), one after another, and never stop a loop early:

```
M=59ce6387026d16e66f37c6cce3dfc913e65c4db7
G=$G /bin/bash $G/b66/rig/mcplife-loop.sh FG $M 200 fg
EXE=$(for f in $(ls -t $G/b66/target-mcplife/debug/deps/mcp_life-*); do [ -f "$f" ] && [ -x "$f" ] && { echo "$f"; break; }; done); echo "exe $EXE"
G=$G MCPLIFE_EXE=$EXE MCPLIFE_WS=$G/b66/ws/MCPLIFE-FG /bin/bash $G/b66/rig/mcplife-loop.sh LEG $M 10 leg
G=$G MCPLIFE_EXE=$EXE MCPLIFE_WS=$G/b66/ws/MCPLIFE-FG /bin/bash $G/b66/rig/mcplife-loop.sh LEGDFL $M 200 legdfl
```

| Loop | PASS means |
|---|---|
| `MCPLIFE-FG` (how CI runs it) | `runs 200 pass 200 fail 0`, and the masks line shows no INT bit (2): e.g. `200 0` |
| `MCPLIFE-LEG` (the old launch: proves the cause on this Mac) | expected `runs 10 pass 0 fail 10`, each panic `INT, /bin/sh, try 0 … still runs <t> after it was told to end`, masks with the INT bit (`6`). Report what happens; any pass or another failure is the finding |
| `MCPLIFE-LEGDFL` (the fixed launch, as this batch's macleg.sh) | `runs 200 pass 200 fail 0`, masks without the INT bit |

Paste each `results.txt` in full in the job's `results.txt`. Push `out/MCPLIFE-*` (results, `run.log`, `masks.txt`, `build.log`; no `target`, no `ws`).

## Job LEGS (VM B): CI's macOS lint and test leg

```
MACLEG_HOME=$G/b66 MACLEG_BATCH=b66 MACLEG_MACHINE=grok-vm-b bash $G/b66/rig/macleg.sh -f $G/b66/rig/jobs.txt
```
→ `$G/b66/out/b66/<job>/` and `$G/b66/out/b66/summary.txt`. Do not change any script; do not retry a failed step; a failure is a result. macleg.sh sets `TILES_BUILT` for `scripts/test_install.sh` itself. A job that comes out `VOID` only because **its PR head moved** (`PR <n> head moved to <sha>` in its `results.txt`): run that one job once more at the new head, `bash $G/b66/rig/macleg.sh <n> <new sha>` (same env, `MACLEG_BATCH=b66r`), and say so. Push `out/b66/` (and `out/b66r/`) with every `results.txt`, `summary.txt` and step log; no target folder. One whole-screen still at the end (`screencapture -x $G/b66/out/b66/end.png`).

## Push auth, results and the end

**Push auth, before every push:** `gh auth status` (log only its `Logged in` or error line and the account name; never `--show-token`). If the login is invalid, restore it the way this VM normally does; type no new credential and enter no device code. Still failing: do not push; write `push failed: auth` as the last line of `results.txt`, keep `$G/b66/out` on the VM, and paste `results.txt` in the chat.

**Push each job's branch `scratch/grok-b66-<job>` as soon as that job ends**, through the push guard: a fresh orphan branch in a clone of its own, `$G/b66/push/<job>` (never the build clone, never `$G/b66/out`); copy the job's files in, run the guard on that clone, then commit and push. No binaries, no `target`, no `build.json`. Each job's `results.txt` holds: the VM and step 0's lines; for built jobs the sha built, `rev-parse`, build time and exit code, `--version`, sha256 and the build line; every rig file's sha256; the terminal's version; every window size asked and given; OpenCode's version and the model used (free model id, or **scripted**); every `prompts_now` output and dialog seen (text, when, what was clicked under which rule); the `ps` rows used; per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows, the trace lines pasted, and the job's verdict; `gh auth status` lines; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close everything you opened, by pid. `git worktree remove --force` each `$G/b66/src/<sha8>`. Only when every job's branch was pushed and read back (`git ls-remote origin 'refs/heads/scratch/grok-b66-*'` lists each), `rm -rf $G/b66` and log `ls -d $G/b66` (must say `No such file or directory`); after a failed push delete only `$G/b66/target*`, `$G/b66/bin`, `$G/b66/ws` and log `du -sh $G/b66`. Last line: `B66 DONE`, with each VM, each job's verdict and Grok's weekly %. Firstmate judges only the pushed files, never a summary.
