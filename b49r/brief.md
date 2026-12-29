# GROK-B49R: RC1 in Rex, signed out (start cost, OpenCode, the narrow card, ESC c, the clear-and-redraw and entrance rows), VM-B now, Tue 29 Dec 2026 (B49 with the rig fixed: window sizes that fit the screen)

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-B is free now, after b47; VM-A runs b48), every window closed first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b49r-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

RC1 v0.4.0 in Rex 1.0.x, signed out, on VM-B: the composed screen's start, echo and idle cost in Rex, with Tiles and without, 20 cold sessions each (R-K2); OpenCode on its free model with the signups line and scrolling, then #182's narrow card at 35x52 (R-T4). Also `ESC c` (#236 case 9), the clear-and-redraw (#244's case) and the entrance and probes (#246's case) (R-X1, which is also R-X6). Since #271 every `tiles run` session in a terminal is composed (ADR-201): Tiles alone draws the terminal, and the older painter those fixes were in is gone, so these rows test the composed screen.

| Job | Branch | Row (data/tiles-rc1-grok-batch/rows.md) | Harness |
|---|---|---|---|
| `RD` (first) | `scratch/grok-b49r-RD` | Rex installed, set up signed out, doctor and check | none |
| `RK` | `scratch/grok-b49r-RK` | R-K2 Rex: start, echo and idle cost, 20 sessions with Tiles and 20 without, alternated | `cost.py` and its stand-in |
| `RO` | `scratch/grok-b49r-RO` | R-T4 Rex: signups line, scroll, quit; #182 narrow card at 35x52 | OpenCode, free model |
| `RS` (last) | `scratch/grok-b49r-RS` | #236 case 9 in Rex; R-X1 `CSI 2J` (#244's case) and the entrance and probes (#246's case) | `stand.py`, `probe.py` |

## Files (from `scratch/grok-b49r-brief`)

| Path | sha256 |
|---|---|
| `b49r/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b49r/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` |
| `b49r/rig/stand.py` | `b89b20bb323d5bdfe4ed72c4ed5449b0d164708f493fbfd4b9b8198f0b4db439` |
| `b49r/rig/probe.py` | `d7dfa93840f4fc293ea2bc6bad3f0e7765e39025921d3c15ddba6bf0381d611e` |
| `b49r/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` |
| `b49r/rig/cost.py` | `fb5c7dd6d3ccb1d0124e327dd4a1a90ab25e2d9d5258ddbe9dca90c52eb2537c` |

Copy them to `$G/b49r/rig/` and check them. A mismatch stops the job that uses the file.

## B49R is B49 with its windows fixed (read this first)

B49 was never run. B47 on this VM found two faults in our rig, not in the RC: the screen is too small for the windows the briefs asked for, and a row script that ends `exec tiles run` closes its window on `q`. B49R keeps B49's jobs, their order and their pass rules. It changes only the Rex window sizes and font steps, the rows each step needs, the `exec` wording, and the end of the batch (it now deletes `$G/b49r`). `rc1.sh` gains four helpers for this (`vis`, `fits`, `place`, and the Swift `vf` they use); nothing else in it changed.

**The screen.** The VM's display is 1280x800 points at 1x (B46's and B47's whole-screen stills are 1280x800 pixels). The menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window can use at most 1280x699 pt, from y = 30 to y = 729: B47's Ghostty windows opened at 0,30, and every ask for 40 or 50 rows was given 699 pt (964x699 for 120 columns). B49 asked Rex for 1000x900, 201 pt more than that, and asked 35x52 by size alone, which b18 showed Rex cannot reach at its default font.

**Measure it on the VM.** In each job's driver shell, after sourcing `rc1.sh`, run `vis` once. It logs `screen <SW>x<SH>, visible frame <VW>x<VH> at <VX>,<VY>`; expected `screen 1280x800, visible frame 1280x699 at 0,30`. Put the line in `results.txt`. If the frame is smaller, every size below that does not fit is lowered to fit, and that is logged; no window is ever asked to be larger than the frame.

**Every Rex size goes through `place $PX <w> <h>`.** It moves Rex's window to the frame's top left, sets the size and logs `fits place: …`. It refuses a size the frame cannot hold. After each size change and each new tab, run `fits $PX <tag>`. A line `OVER THE SCREEN …` makes that step VOID (rig), never FAIL. `stty size` in a fresh tab gives the rows and columns; log it each time.

| Step | Rex font | Window (pt) | Rows x columns it gives | Fits 1280x800 (frame 1280x699 at 0,30)? | Rows the check needs, and why |
|---|---|---|---|---|---|
| RD | default | Rex's own first window, 867x558 (b18) | 32x118 (b18) | 867 <= 1280; 558 <= 699 (where Rex opens it: `fits`; if not, `place $PX 867 558`) | none: doctor and check print a few lines |
| RK | default | 1000x690 at 0,30 | at least 39 x 137 (worked below) | x: 0 + 1000 = 1000 <= 1280; y: 30 + 690 = 720 <= 729 | at least 38 rows and 51 columns: cost.py's stand-in echoes each key at row 38 (`ESC [ 38 ; 1 H`, cost.py:50), and its card is 50 columns wide (`TILES_COLS=50`, cost.py:216) |
| RO-line | default | 1000x690 at 0,30 (RK's) | at least 39 x 137 | as RK | at least 30 rows: under `tiles run` a card may take the terminal's rows less 10 (`REPLY_ROWS`, crates/tiles-mcp/src/card/mod.rs:126 and :214), so 30 rows leave the signups card 20 rows above OpenCode's input box |
| RO-narrow | Cmd+0, then Cmd+= three times | 510x698 at 0,30 | 35x52 (b18: this font and size printed `stty size` 35 52) | x: 0 + 510 = 510 <= 1280; y: 30 + 698 = 728 <= 729 | exactly 35x52: #182's case |
| RS | default (Cmd+0) | 1000x690 at 0,30 (RK's) | at least 39 x 137 | as RK | at least 30 rows: stand.py itself makes a run VOID with fewer than the card's rows + 8 (stand.py:143 and :173) |

**The Rex arithmetic.** b18 measured Rex 1.0.1 on a Grok VM (branch `scratch/grok-b18-pr182`, `logs/rex-size-method.txt`): its first window, 867x558, gave `stty size` 32 118; its narrowest window, 480 pt, gave 63 columns. So a column at the default font is (867 - 480) / (118 - 63) = 7.04, i.e. 7 pt, and the side chrome is 867 - 118 x 7 = 41 pt; 1000 pt gives (1000 - 41) / 7 = 137 columns. For rows: 32 rows fit in 558 pt, so 32 c + C <= 558 for a cell c pt tall and top and bottom chrome C. At 690 pt there are (690 - C) / c >= (32 c + 132) / c = 32 + 132 / c rows, at least 39 for any c up to 18 pt (a 7-pt-wide cell is about 15 pt tall). If `stty size` still shows fewer than 38 rows: Cmd+- once (a smaller font), a fresh tab, `stty size` again, up to three steps, each logged; never a taller window. Rex's font does not change what RK judges: its card is made at a fixed 16x32 cell (cost.py:216), and its rules are times, CPU, the picture's send time and trace lines.

Main's order allowed Rex up to 760 pt tall. On this screen the frame leaves 699 pt, so every Rex window here is at most 698 pt tall: 760 pt from y = 30 would end at y = 790, 61 pt into the Dock.

**Keys for Rex's font** (System Events, `rc1.sh`; check `frontpid` is `$PX` first): Cmd+0 `chord 0 "command down"`, Cmd+= `chord = "command down"`, Cmd+- `chord - "command down"`, one second apart.

## Step 0: route, release, auth, Grok %

- **Route and tag** come from the message's `Route` line. This brief is written for **route A**: `TAG=v0.4.0`, the published release, tagged at the freeze commit. Log the line. Routes B and C change only what the section "Routes B and C" at the end says.
- **The release is published:** run `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'` and log it. Route A needs `isPrerelease` false and these 8 assets:
  - `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`;
  - `tiles-$TAG-aarch64-apple-darwin.tar.gz`, `tiles-$TAG-x86_64-apple-darwin.tar.gz`;
  - `tiles-$TAG-macos.pkg`;
  - `tiles-${TAG#v}.arm64_big_sur.bottle.tar.gz`, `tiles-${TAG#v}.big_sur.bottle.tar.gz`.
  - No release at all: stop the batch, push `results.txt` with `RC NOT PUBLISHED` and stop. A missing asset: log it; each job that needs it is NOT RUN (say which), the rest go on.
- **The tag's commit:** `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`). Log `git rev-parse "$TAG^{commit}"` as `REL`. Then `git worktree add --detach $G/b49r/src $REL`. Fixtures are read from there (`F=$G/b49r/src/crates/tiles-engine/tests/intents`). Nothing is built from it on route A.
- **#271 is in the release:** `git merge-base --is-ancestor fafaf4c080c48c9effa9552db89c842c65b96fc9 $REL; echo "271 in RC: $?"` must print 0. Since #271 every `tiles run` session in a terminal is composed (ADR-201), and this brief is written for that. If it prints anything else, stop the batch and push `results.txt` with `RC WITHOUT #271`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b49r-token-check` and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b48-*`, nor `scratch/grok-b49-brief`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b49r/rig/guard.sh` to `$G/b49r/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b49r/guard.sh <clone> $G/b49r/out/<job>-dropped.txt`.
     3. If the list is not empty, append its lines to `results.txt`. They hold file names and pattern numbers only (P1 = the first pattern in the list … P6 = the last), never a pattern itself.
     4. `git add results.txt` and run the guard again.
     5. Commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch. Say so in the chat.
   - If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files. The stills (PNG) are compressed pixels. A byte grep finds nothing real in them, and it would drop real stills by chance. They are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **The RC's own binary.** Every row runs the release's `tiles` (route A). It is never a source build: a plain build cannot show the design pack. Every result line says **RC $TAG release binary**.
- **Folders** (`G` = the VM user's real home):
  - downloads `$G/b49r/dl`, the RC binary `$G/b49r/bin/tiles` (file name exactly `tiles`);
  - work folders `$G/b49r/ws/<run>`, `HOME=$G/b49r/home` (fresh) unless a job names its own;
  - output `$G/b49r/out/<job>`: every still, log and trace of a job goes there, named `<job>-<step>.png`, so each branch holds only its own files.
- **Helpers:** `G=<real home>; B=b49r; JOB=<job>; . $G/b49r/rig/rc1.sh` in the job's driver shell. It builds the lib's four Swift helpers (`m`, `wid`, `dlg`, `br`, the same source as `scratch/grok-mac-lib` f2e22618) plus `wl` (window list) into `$G/b49r/h`. It also defines:
  - keys: `ty`, `typ`, `kc`, `chord`; `frontpid`;
  - `prompts_now`, `snap`/`newpid`/`psrow`, `still`/`whole`, `set_size`/`get_geom`, `stopapp`;
  - `vis`, `fits`, `place` (the screen's visible frame; see "B49R is B49 with its windows fixed"), with the Swift helper `vf`;
  - `cardwait`, `askloop`, `ocfree`.
  Use those, not the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`.
  - `prompts_now <tag>` is the lib's `dlg` plus a full window list, logged to `prompts.txt`.
  - `still <name> <pid>` stills that pid's own window; `whole <name>` stills the screen.
- **Library pinned** (for `rexready` only): `scratch/grok-mac-lib` at `f2e2261840be117be684fb762922d3cb40f576db`, `grok/lib.sh` sha256 `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1`. Log both; a mismatch stops any job that needs Rex.
- **Ghostty's Sparkle defaults off** before the first Ghostty window, and read them back:
  - `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`;
  - `defaults write com.mitchellh.ghostty SUAutomaticallyDownloadUpdates -bool false`;
  - `defaults write com.mitchellh.ghostty SUHasLaunchedBefore -bool true`.
  Log Ghostty's version.
- **Keys** through System Events only (`rc1.sh`). Never `osascript` with `tell application "Ghostty"`, `"Warp"`, `"iTerm"`, `"Terminal"` or `"WezTerm"`.
- **Pointer** with `$G/b49r/h/m` (`m` move, `c` click, `w` wheel). Log each point in screen points and, on a card, as the cell it falls in.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`.
  - A dialog or sheet that the allowed list below does not name makes that job VOID, with that still.
  - Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **OpenCode** uses only a free model, picked by `ocfree` with the scratch `HOME`. `Free limit reached`, or no free model answering, makes that step **VOID (quota)**, never FAIL. Approve a tool call only with the keyboard, once (allow once, never "always").
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on the tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for an app this batch opens, only when the dialog names that app. The apps are Ghostty, Warp, iTerm2 from iterm2.com and Rex. The text is "“<App>” is an app downloaded from the Internet. Are you sure you want to open it?"; log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Warp setup clicks only:** Get started, Next, Next, Skip (on Create an account), Skip for now. Stop and quit Warp by pid at anything naming log in, sign up, "Continue with" or create account. Any Safari window = VOID. Warp's own in-window banners (AI, agent, "Warpify", tips) are not system dialogs: never click them, log them, carry on.
- **Rex setup:** by keyboard only, through the pinned lib's `rexready`. Rex stays signed out. Any sign-in screen, or any Automation prompt ("… wants access to control …"): no click, VOID.
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time, in every job. It never makes a run VOID by itself.
- **Don't Allow** on iTerm2's local-network prompt and on Rex's microphone prompt.
- **Don't Check** on iTerm2's "Check for updates automatically?" sheet.
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change.

## The RC binary (step 1 of every job)

```
mkdir -p $G/b49r/dl $G/b49r/bin $G/b49r/home $G/b49r/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b49r/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b49r/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b49r/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b49r/bin \
  TILES_ARCHIVE=$G/b49r/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b49r/dl/SHA256SUMS \
  sh $G/b49r/dl/install.sh 2>&1 | tee $G/b49r/out/install.txt
T=$G/b49r/bin/tiles
```

Do this once per batch, before the first job. Log these:
- `$T --version`: route A expects `tiles 0.4.0`.
- `$T --licence`: line 2 reads `Design pack <N>: the Tiles Design Licence (LICENSE-design)`. Log N. Route A expects N = 3, the A4 pin (checklist P3). N = 1 means the pin did not land: log it as a finding and carry on. `Design assets (built from source)` on a release binary is a **FAIL** of every A4 row: log it and carry on.
- `shasum -a 256 $T`, `file $T` (`Mach-O 64-bit executable arm64`), `xattr -l $T` (no quarantine), and `codesign -dv $T 2>&1 | head -5`.
- The install's lines: the signature check, the `tiles setup --auto` line, and `Next time: tiles update`.

The A4 colours are judged on fm-vps from the pushed PNGs and stills, so no colour has to be read on the VM.

## Row scripts

Every window's row script starts:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b49r/ws/<run>; R=$G/b49r/rig
mkdir -p $W/bin $W/cache $G/b49r/out/<job> && cd $W
export HOME=$G/b49r/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b49r/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b49r/out/<job>/<run>-trace.txt
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
```

(`/opt/homebrew/bin` is left off PATH, so no Homebrew `tiles` is picked up.) Every row script is typed into a fresh Rex tab as `bash $G/b49r/<run>.sh`. It runs `$T run …` **without `exec`**, and ends `exec /bin/bash --noprofile --norc -i` (a new shell, not `tiles`), so the tab keeps a shell for the checks after a quit. In B47, scripts that ended `exec $T run …` closed their window on `q`, and every quit still showed the desktop.

## Job RD: Rex, signed out (set-up for RO and RS)

1. If `/Applications/Rex.app` is missing: `brew install --cask rex-app 2>&1 | tail -3`. Log Rex's version (`defaults read /Applications/Rex.app/Contents/Info CFBundleShortVersionString`).
2. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. Log the row. Gatekeeper Open for Rex and Don't Allow on its microphone prompt are allowed (allowed list). `vis`, then `fits $PX RD`; if it is not inside the frame, `place $PX 867 558`.
3. First-run setup, by keyboard only, with the pinned lib's `rexready`, in a subshell:
   - The pinned lib, from the VM's tiles clone: `git fetch origin scratch/grok-mac-lib`, then `git show f2e2261840be117be684fb762922d3cb40f576db:grok/lib.sh > $G/b49r/lib.sh`.
   - `shasum -a 256 $G/b49r/lib.sh` must be `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1`. A mismatch: every Rex job is VOID.
   - Then `( cd $G/b49r && JOB=rexready LIB_SHA=f2e2261840be117be684fb762922d3cb40f576db . $G/b49r/lib.sh; rexready ) 2>&1 | tee $G/b49r/out/RD/rexready.txt`. Source it only in that subshell: it sets its own `G`, `R`, `O` and `set -u`.
   - `rex onboarding passed` is needed. A sign-in screen, or an Automation prompt ("… wants access to control …"), makes every Rex job VOID: no click, still `RD-signin`, stop Rex by its pid, push and stop.
   - The lib writes its own stills and log under `grok-out/rexready`; push them too.
4. In Rex's shell type `bash $G/b49r/doctor.sh` = the row header with `<job>` = `RD`, `<run>` = `RD`, then `$T doctor | tee $G/b49r/out/RD/doctor.txt; $T check; echo "check exit $?"`. Then type `stty size`. Still `RD-doctor`. Log the terminal, route, cell and scale lines, and `stty size`. `text` or "inside tmux": every Rex job is VOID (rig).
- Keep this Rex instance open for RK, RO and RS. Each run gets a fresh Rex tab (Cmd+T; `prompts_now` first). Stop `$PX` at the end of RS.

## Job RK: the composed screen's start, echo and idle cost in Rex (R-K2; C72-style)

No RC1 row measured this, and the laptop's batch 4 C72 band row measured Rex's start rule FAIL under load (numbers VOID). `cost.py` (the rig) is a pty relay between Rex and each session it starts: 20 rounds, each one cold session **with Tiles** (`$T run codex`) then one **without** (the stand-in `codex` alone), alternated, 40 sessions. Each session gets a fresh HOME and cache, a card made beforehand by `$T card`, and batch 4's stand-in `codex` byte for byte (it prints READY, the card's block and BLOCKEND, echoes each key at row 38 and quits on `q`). cost.py measures at the relay:
- **start**: its spawn of the session to the read that brings READY; **card**: to BLOCKEND;
- **echo**: 50 keys 150 ms apart, written by cost.py into the session, each to the read that brings it back;
- **idle**: in rounds 1, 8 and 15, the CPU of the session's whole process tree over 60 s (`ps -axo pid,ppid,tty,comm` for the tree, nothing else);
- **load**: the 1-minute load at each session and at the end. It first waits up to 120 s for the load to fall under 2.

It types and clicks nothing itself, and takes about 15 minutes. **Hands off the VM while it runs:** no other app and no typing; only the stills named below.

1. `$G/b49r/RK.sh` = the row header with `<job>` = `RK`, `<run>` = `RK`, then:
   ```
   /usr/bin/python3 -I $R/cost.py --tiles $T --out $G/b49r/out/RK --label RK --rule record; echo "cost exit $?"
   exec /bin/bash --noprofile --norc -i
   ```
   Size: `chord 0 "command down"` (Rex's default font), then `place $PX 1000 690`. In a fresh Rex tab (Cmd+T), `fits $PX RK-tab`, type `stty size` and log it: it must show at least 38 rows and 51 columns (see the table). Fewer than 38 rows: Cmd+- once, a fresh tab, `stty size` again, up to three times (log each); still fewer: RK is VOID (size). `prompts_now RK`, then type `bash $G/b49r/RK.sh` in a fresh Rex tab. Log `sysctl -n vm.loadavg`. After 10 s, still `RK-1-start`.
2. Wait for `$G/b49r/out/RK/RK-result.txt`: check every 60 s, up to 40 minutes, touching nothing else. Then log `sysctl -n vm.loadavg` and take still `RK-2-end`. No result in 40 minutes: still `RK-2-stuck`, RK is VOID (rig); close the tab.
3. Paste `RK-result.txt` whole into `results.txt`. Then `rm -rf $G/b49r/out/RK/RK-lab` (40 labs of cards), and push `RK-result.txt`, `RK-log.txt`, `RK-sessions.jsonl` and the two ON traces with the stills.
- **What the result says.** Its first word is the row's verdict, then each rule's:
  - **idle** PASS: the median idle CPU with Tiles is at most the median without + 0.5 % (C72's rule);
  - **picture** PASS: every card's picture is sent within 1 s of BLOCKEND (C72's rule);
  - **ON traces** PASS: each session with Tiles says its card `whole:`, and none says `compose: gave up`; the route is logged (`kitty-precut` expected);
  - **start** and **echo** are **RECORD**: measured and written, with no verdict on this VM. C72's start and echo rules (with Tiles at most x1.10, start p90 x1.15, echo +1 ms) compared the composed screen with Tiles' older path. #271 removed that path, and against the stand-in alone those rules would charge Tiles' whole start and key path. The verdict on them is P10's, on the owner's M3 Pro, against batch 4's older-path figures on that Mac. Grok's figures are the early read.
  - **load** PASS: every 1-minute load is under 2. At or over 2 makes every rule **VOID (load at or over 2; measured …)** and the row VOID, not FAIL. The numbers are still pushed.
- **RK PASS** = the result's verdict is PASS (idle, picture, ON traces and load PASS; start and echo RECORD). Its FAIL is a FAIL of idle, picture or the traces.

## Job RO: OpenCode in Rex (R-T4)

1. `( export HOME=$G/b49r/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: RO is VOID (quota); go to RS.
2. **Default size:** RK's window, 1000x690 at the default font: if RK took a Cmd+- step, `chord 0 "command down"` first. In a fresh tab, `fits $PX RO-line` and `stty size` (at least 30 rows; fewer: this step is VOID (size)). Then `bash $G/b49r/RO.sh RO-line` (the row header with `<job>` = `RO`; then `$T run opencode; echo "exit $?" > $W/status.txt` without `exec`, then `exec /bin/bash --noprofile --norc -i`). Wait 25 s.
   - The signups line (b47 GO step 3's prompt). `cardwait … 300`; still `RO-1-line`. Log the session and card lines.
   - 3 PageUp/PageDown pairs: `RO-2-up-<k>`, `RO-3-down-<k>`. Ctrl+C, still `RO-4-quit`.
   - **PASS:** the card whole and crisp, clean scroll stills, and nothing left after the quit.
3. **#182, the narrow card, at 35 rows by 52 columns** (mac-list section 7, b18):
   - Size Rex as b18 did: `chord 0 "command down"`, then `chord = "command down"` three times, 1 s apart; then `place $PX 510 698`. In a fresh tab, `fits $PX RO-narrow` and `stty size`: it must print `35 52`.
   - Not `35 52`: change the width by (52 - columns) x 9 pt, and the height by (35 - rows) x 19 pt, never above 698 pt (one column at this font is 9 pt: (510 - 41) / 52 = 9.0; one row is about 19 pt). `place` again, a fresh tab, `stty size` again. Log each size asked, each `fits` line and what `stty size` printed. No `35 52` after 4 tries: this step is VOID (size).
   - `bash $G/b49r/RO.sh RO-narrow-<try>`. Wait 25 s, still `RO-narrow-<try>-ready`. Type exactly:
     `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
   - When the reply is finished, read `cols` and `rows` of each card from `$W/cache/cards/<id>.json`. **The try counts only if a card is 16, 17 or 18 columns wide.** Otherwise press Ctrl+C and try again. Up to 3 tries; none counted is VOID (model).
   - On the counted try, take these stills:
     - `RO-narrow-reply`;
     - `RO-narrow-up` after PageUp and `RO-narrow-down` after PageDown;
     - `RO-narrow-redraw` after typing `ok` and Return, once idle;
     - `RO-narrow-redraw2` after Escape once.
   - Also zoomed crops of the card's right edge, about 12 columns either side: `RO-narrow-reply-crop` and `RO-narrow-redraw-crop`.
   - **PASS:** none of those stills shows a token remnant (`5]`, `15]`, `]` or any `[tile:` text) beside the card. The card is whole on every row, and the reply text under it is intact.
   - **FAIL:** a remnant beside the card in any of them (name the still), a cut card, or overwritten text.
   - Log every try's card widths.

## Job RS: `ESC c`, the clear-and-redraw and the entrance, in Rex (#236 case 9; R-X1)

b48's job WS, in Rex. It uses the same `WS.sh` (as `$G/b49r/RS.sh`, with `b48` read as `b49r` and `<job>` = `RS`) and the same `askloop` with `$PX`. Its steps:
1. **`RS-ris` (always):** `clear RIS`. Stills `RS-ris-<k>-a`, `-c1`..`-c3` and `-b`. **PASS** as WS step 1.
2. **`RS-2j`:** `clear 2J`, **PASS** as WS step 2.
3. **`RS-ent`:** `entrance 2J`, **PASS** as WS step 3.
4. **Probes:** `probe.py delete` and `probe.py keep`, as WS step 4, with stills `RS-keep-k0`..`k3`. These are records, not pass lines.

The full WS steps, for this batch to stand alone:

```
#!/bin/bash
# $G/b49r/RS.sh <run> <mode> <seq>: one stand.py run inside Rex
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; W=$G/b49r/ws/$1; R=$G/b49r/rig; mkdir -p $W/bin $W/cache $G/b49r/out/RS && cd $W
export HOME=$G/b49r/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b49r/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b49r/out/RS/$1-trace.txt MODE=$2 SEQ=$3 REPEATS=3 CARD_JSON=$R/bar.json
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
$T run codex; echo "exit $?" > $W/status.txt
exec /bin/bash --noprofile --norc -i
```

- In the driver shell, before typing `bash $G/b49r/RS.sh <run> <mode> <seq>` into a fresh Rex tab, run `mkdir -p $G/b49r/ws/<run>; askloop $G/b49r/ws/<run> <run> $PX & AL=$!`. Once `res.jsonl` has its last line, or after 60 s, run `touch $G/b49r/ws/<run>/askstop; wait $AL`.
- The window needs at least 30 rows, so the card and its reply lines fit. After RO's 35x52 run: `chord 0 "command down"` (the default font), `place $PX 1000 690`, then in a fresh tab `fits $PX RS` and `stty size` (at least 30 rows; fewer: RS is VOID (size)).
- **`clear` PASS:** in each `-b` (taken 0.6 s after the clear: `res.jsonl`'s `b_s`) the card is back, whole, on its rows. Since #271 the harness's `ESC c` and `CSI 2J` reach Tiles' screen in memory, not Rex, and no trace line says a card is back, so the stills are the proof.
- **`entrance` PASS:** each `-1` (asked 0.15 s after the card's `whole:` line) shows part of the card (not an empty block), and `res.jsonl` has `played: true` and `frames` ≥ 2 (the session's `compose: entrance <n> frames` line).
- Paste `res.jsonl`, `status.txt`, and the trace lines holding `whole:` or `compose:`. fm-vps computes the still differences.
- Stop Rex (`stopapp $PX`) after the last run.

## Routes B and C

- **Route B:** every job runs as written, with `TAG=v0.4.0-rc.<n>`.
- **Route C:** build the freeze sha plain, as b47's route C says, and copy it to `$G/b49r/bin/tiles`. Every job runs on it, and every line says **plain build**.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b49r/out`, `$G/b49r/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b49r-<job>` as soon as that job ends**, through the push guard. Each job's `results.txt` holds:
- step 0's lines: the route line, `REL`, the release's asset list and the "271 in RC" line; the RC binary's `--version`, `--licence`, sha256, `file`, `xattr` and `codesign` lines;
- the lib's sha and lib.sh's sha256 (when used); every rig file's sha256;
- each terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the doctor lines; the `vis` line and every `place` and `fits` line; every window size asked and given (`stty size`, `tput cols`, `tput lines`) and every Rex font step;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid (`stopapp $PX`). `git worktree remove --force $G/b49r/src`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b49r-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b49r` and the lib's `grok-out/rexready` folder (log its path first), then log `ls -d $G/b49r` (it must say `No such file or directory`). After a failed push, keep `$G/b49r` (`out`, `ws` and the stills) and log `du -sh $G/b49r`. Last line: `B49R DONE`, with each job's verdict and Grok's weekly %.
