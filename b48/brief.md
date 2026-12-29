# GROK-B48: RC1 in Warp, iTerm2 and Terminal (start cost, OpenCode, scroll, ESC c, kill clean, key answers, text route), VM-A after b46, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-A only** (after b46, on VM-A; VM-B runs b49), every window closed first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b48-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

RC1 v0.4.0 on VM-A after b46: first the composed screen's start, echo and idle cost in Warp, with Tiles and without, 20 cold sessions each (R-K1); then OpenCode on its free model in Warp (R-T2, with L174w6's scroll and #236 case 9), in iTerm2 (R-T3, with #106's answers and #218's kill clean) and in Apple Terminal (R-T5, each card drawn as text in its place). It also runs the clear-and-redraw (#244's case) and the entrance (#246's case) in Warp (R-X1). Since #271 every `tiles run` session in a terminal is composed (ADR-201): Tiles alone draws the terminal, and the older painter those fixes were in is gone, so these rows test the composed screen.

| Job | Branch | Row (data/tiles-rc1-grok-batch/rows.md) | Harness |
|---|---|---|---|
| `WK` (first) | `scratch/grok-b48-WK` | R-K1 Warp: start, echo and idle cost, 20 sessions with Tiles and 20 without, alternated | `cost.py` and its stand-in |
| `WO` | `scratch/grok-b48-WO` | R-T2 Warp: signups line, dashboard, 6 scrolls (L174w6), resize, quit | OpenCode, free model |
| `WS` | `scratch/grok-b48-WS` | R-T2 #236 case 9 (`ESC c`); R-X1 `CSI 2J` (#244's case) and the entrance and probes (#246's case) in Warp | `stand.py`, `probe.py` |
| `IO` | `scratch/grok-b48-IO` | R-T3 iTerm2: signups line, dashboard, scroll, resize, quit | OpenCode, free model |
| `I106` | `scratch/grok-b48-I106` | R-T3 #106: no graphics answer reaches the harness as keys | `stand.py` inline |
| `I218` | `scratch/grok-b48-I218` | R-T3 #218/#225: a harness killed inside a synchronized update leaves the terminal clean | `killme.py`, `modes.py` |
| `TT` (last) | `scratch/grok-b48-TT` | R-T5 Apple Terminal: each card as text in its place, the window beside it, `tiles check` passes | `inline.py`, OpenCode |

WezTerm is left out (no OpenGL on the VM: VOID in b42). kitty is left out (it cannot open a window on a Grok VM).

## Files (from `scratch/grok-b48-brief`)

| Path | sha256 |
|---|---|
| `b48/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b48/rig/rc1.sh` | `acb561d894cbe27f3713382ab85b8306368c93689f440eaa1b510e93df1d2927` |
| `b48/rig/stand.py` | `b89b20bb323d5bdfe4ed72c4ed5449b0d164708f493fbfd4b9b8198f0b4db439` |
| `b48/rig/probe.py` | `d7dfa93840f4fc293ea2bc6bad3f0e7765e39025921d3c15ddba6bf0381d611e` |
| `b48/rig/inline.py` | `e359d918951d3794511950f75a6ac2d4033b76195d3611605685d63e5775b3c6` |
| `b48/rig/killme.py` | `d12ab4eb493a1b8fa04152bbbfdef44619baf9d9d582c70bfe3cb9f1e54ad40f` |
| `b48/rig/modes.py` | `f65422284672042b4b1436d6793fe1c519216ca800eb21d04aeea876921ce6f9` |
| `b48/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` |
| `b48/rig/cost.py` | `fb5c7dd6d3ccb1d0124e327dd4a1a90ab25e2d9d5258ddbe9dca90c52eb2537c` |

Copy them to `$G/b48/rig/` and check them. A mismatch stops the job that uses the file.

## Step 0: route, release, auth, Grok %

- **Route and tag** come from the message's `Route` line. This brief is written for **route A**: `TAG=v0.4.0`, the published release, tagged at the freeze commit. Log the line. Routes B and C change only what the section "Routes B and C" at the end says.
- **The release is published:** run `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'` and log it. Route A needs `isPrerelease` false and these 8 assets:
  - `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`;
  - `tiles-$TAG-aarch64-apple-darwin.tar.gz`, `tiles-$TAG-x86_64-apple-darwin.tar.gz`;
  - `tiles-$TAG-macos.pkg`;
  - `tiles-${TAG#v}.arm64_big_sur.bottle.tar.gz`, `tiles-${TAG#v}.big_sur.bottle.tar.gz`.
  - No release at all: stop the batch, push `results.txt` with `RC NOT PUBLISHED` and stop. A missing asset: log it; each job that needs it is NOT RUN (say which), the rest go on.
- **The tag's commit:** `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`). Log `git rev-parse "$TAG^{commit}"` as `REL`. Then `git worktree add --detach $G/b48/src $REL`. Fixtures are read from there (`F=$G/b48/src/crates/tiles-engine/tests/intents`). Nothing is built from it on route A.
- **#271 is in the release:** `git merge-base --is-ancestor fafaf4c080c48c9effa9552db89c842c65b96fc9 $REL; echo "271 in RC: $?"` must print 0. Since #271 every `tiles run` session in a terminal is composed (ADR-201), and this brief is written for that. If it prints anything else, stop the batch and push `results.txt` with `RC WITHOUT #271`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b48-token-check` and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b45-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b48/rig/guard.sh` to `$G/b48/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b48/guard.sh <clone> $G/b48/out/<job>-dropped.txt`.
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
  - downloads `$G/b48/dl`, the RC binary `$G/b48/bin/tiles` (file name exactly `tiles`);
  - work folders `$G/b48/ws/<run>`, `HOME=$G/b48/home` (fresh) unless a job names its own;
  - output `$G/b48/out/<job>`: every still, log and trace of a job goes there, named `<job>-<step>.png`, so each branch holds only its own files.
- **Helpers:** `G=<real home>; B=b48; JOB=<job>; . $G/b48/rig/rc1.sh` in the job's driver shell. It builds the lib's four Swift helpers (`m`, `wid`, `dlg`, `br`, the same source as `scratch/grok-mac-lib` f2e22618) plus `wl` (window list) into `$G/b48/h`. It also defines:
  - keys: `ty`, `typ`, `kc`, `chord`; `frontpid`;
  - `prompts_now`, `snap`/`newpid`/`psrow`, `still`/`whole`, `set_size`/`get_geom`, `stopapp`;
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
- **Pointer** with `$G/b48/h/m` (`m` move, `c` click, `w` wheel). Log each point in screen points and, on a card, as the cell it falls in.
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
mkdir -p $G/b48/dl $G/b48/bin $G/b48/home $G/b48/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b48/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b48/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b48/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b48/bin \
  TILES_ARCHIVE=$G/b48/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b48/dl/SHA256SUMS \
  sh $G/b48/dl/install.sh 2>&1 | tee $G/b48/out/install.txt
T=$G/b48/bin/tiles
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
G=<real home>; W=$G/b48/ws/<run>; R=$G/b48/rig
mkdir -p $W/bin $W/cache $G/b48/out/<job> && cd $W
export HOME=$G/b48/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b48/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b48/out/<job>/<run>-trace.txt
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
```

(`/opt/homebrew/bin` is left off PATH, so no Homebrew `tiles` is picked up. A stand-in row copies its stand-in to `$W/bin/codex`, mode 755, and ends `exec $T run codex`. An OpenCode row ends `exec $T run opencode`.) In Warp, iTerm2 and Rex the same lines are a script typed as `bash $G/b48/<run>.sh`, ending in `exec /bin/bash --noprofile --norc -i` after `$T run …` so the shell stays for the checks.

## Warp, iTerm2 and Terminal windows

- **Warp:** if `/Applications/Warp.app` is missing, `brew install --cask warp`. Then `snap warp; open -na /Applications/Warp.app; sleep 8; PW=$(newpid warp Warp.app/Contents/MacOS/)`. Gatekeeper and setup only as the allowed list says. Log Warp's version and pid.
  - Warp's own shell is left as it is (its `WARP_*` variables drive Warp). Each run is a child bash, typed as `bash $G/b48/<run>.sh`.
  - Each run gets a fresh Warp tab (Cmd+T; `prompts_now` first).
  - Size the window once with `set_size $PW 1000 900` and log `get_geom $PW`. It must hold **at least 40 rows** (the doctor run's `tput lines`). If it has fewer, make it taller once; if it still has fewer, the job is VOID for size.
  - Warp's sticky command header can hide the top rows: judge by the stills and the trace, and say so.
  - The first Warp row of a job has exited in 0.2 s before (mac-list section 3). If a row script exits at once, run it once more under `bash -x` and log the output; a second exit is VOID (rig).
- **iTerm2:** if `/Applications/iTerm.app` is missing, `brew install --cask iterm2`. Then `snap iterm; open -na /Applications/iTerm.app; sleep 8; PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2)`. Type into it with `ty`, never `osascript` "tell application". Log iTerm2's version. Size with `set_size $PI 1000 900` (at least 40 rows).
- **Terminal:** see TT.
- **Doctor first in each app:** `bash $G/b48/doctor.sh <app>` = the row header with `<job>` = `<app>-doctor`, then `$T doctor | tee $G/b48/out/<job>/doctor.txt; $T check; echo "check exit $?"`. Log the terminal, route, cell and scale lines.
  - Warp must say `warp` and `kitty-precut`; iTerm2 `iterm2` and its graphics route.
  - `text` or "inside tmux" makes that app's jobs VOID (rig): push the doctor file and `env` (names only).

## Job WK: the composed screen's start, echo and idle cost in Warp (R-K1; C72-style)

No RC1 row measured this, and the laptop's batch 4 C72 band row measured Warp's start rule FAIL under load (numbers VOID). `cost.py` (the rig) is a pty relay between Warp and each session it starts: 20 rounds, each one cold session **with Tiles** (`$T run codex`) then one **without** (the stand-in `codex` alone), alternated, 40 sessions. Each session gets a fresh HOME and cache, a card made beforehand by `$T card`, and batch 4's stand-in `codex` byte for byte (it prints READY, the card's block and BLOCKEND, echoes each key at row 38 and quits on `q`). cost.py measures at the relay:
- **start**: its spawn of the session to the read that brings READY; **card**: to BLOCKEND;
- **echo**: 50 keys 150 ms apart, written by cost.py into the session, each to the read that brings it back;
- **idle**: in rounds 1, 8 and 15, the CPU of the session's whole process tree over 60 s (`ps -axo pid,ppid,tty,comm` for the tree, nothing else);
- **load**: the 1-minute load at each session and at the end. It first waits up to 120 s for the load to fall under 2.

It types and clicks nothing itself, and takes about 15 minutes. **Hands off the VM while it runs:** no other app and no typing; only the stills named below.

1. `$G/b48/WK.sh` = the row header with `<job>` = `WK`, `<run>` = `WK`, then:
   ```
   /usr/bin/python3 -I $R/cost.py --tiles $T --out $G/b48/out/WK --label WK --rule record; echo "cost exit $?"
   exec /bin/bash --noprofile --norc -i
   ```
   The window as sized above (at least 40 rows). `prompts_now WK`, then type `bash $G/b48/WK.sh` in a fresh Warp tab. Log `sysctl -n vm.loadavg`. After 10 s, still `WK-1-start`.
2. Wait for `$G/b48/out/WK/WK-result.txt`: check every 60 s, up to 40 minutes, touching nothing else. Then log `sysctl -n vm.loadavg` and take still `WK-2-end`. No result in 40 minutes: still `WK-2-stuck`, WK is VOID (rig); close the tab.
3. Paste `WK-result.txt` whole into `results.txt`. Then `rm -rf $G/b48/out/WK/WK-lab` (40 labs of cards), and push `WK-result.txt`, `WK-log.txt`, `WK-sessions.jsonl` and the two ON traces with the stills.
- **What the result says.** Its first word is the row's verdict, then each rule's:
  - **idle** PASS: the median idle CPU with Tiles is at most the median without + 0.5 % (C72's rule);
  - **picture** PASS: every card's picture is sent within 1 s of BLOCKEND (C72's rule);
  - **ON traces** PASS: each session with Tiles says its card `whole:`, and none says `compose: gave up`; the route is logged (`kitty-precut` expected);
  - **start** and **echo** are **RECORD**: measured and written, with no verdict on this VM. C72's start and echo rules (with Tiles at most x1.10, start p90 x1.15, echo +1 ms) compared the composed screen with Tiles' older path. #271 removed that path, and against the stand-in alone those rules would charge Tiles' whole start and key path. The verdict on them is P10's, on the owner's M3 Pro, against batch 4's older-path figures on that Mac. Grok's figures are the early read.
  - **load** PASS: every 1-minute load is under 2. At or over 2 makes every rule **VOID (load at or over 2; measured …)** and the row VOID, not FAIL. The numbers are still pushed.
- **WK PASS** = the result's verdict is PASS (idle, picture, ON traces and load PASS; start and echo RECORD). Its FAIL is a FAIL of idle, picture or the traces.

## Job WO: OpenCode in Warp (R-T2, L174w6)

1. `( export HOME=$G/b48/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: WO is VOID (quota); go to WS.
2. `$G/b48/WO.sh` = the row header with `<job>` = `WO`, `<run>` = `WO`; then `$T run opencode`, then `exec /bin/bash --noprofile --norc -i`. Type `bash $G/b48/WO.sh` in a fresh tab. Wait 25 s, still `WO-1-ready`.
3. **Signups line** (b47 GO step 3's prompt). `cardwait … 300`, wait 3 s, still `WO-2-line`. Log the `tiles session` line, the card line and its seconds.
4. **Dashboard** (b47 GO step 4's prompt). Still `WO-3-dashboard`. A model that draws no dashboard after one retry: VOID (model) for this step.
5. **Scroll (L174w6):** 6 pairs: PageUp, wait 1 s, still `WO-4-up-<k>`; PageDown, wait 1 s, still `WO-5-down-<k>`.
   - **PASS:** no edge or strip of a card left over the text in any still, and the cards whole when in view.
6. **Resize:** `set_size $PW 800 700`, wait 3 s, still `WO-6-small`; `set_size $PW 1000 900`, wait 3 s, still `WO-7-back`. A refused `set_size` makes this step VOID.
   - **PASS:** no stale or doubled card, no strip; OpenCode's text intact.
7. **Quit:** Ctrl+C (twice if OpenCode asks), wait 3 s, still `WO-8-quit`.
   - **PASS:** the shell is back, with no picture or strip left, the scrollback included (scroll up once with `$G/b48/h/m w <x> <y> 3 5 20000` on the window, then still `WO-9-scrollback`).
- **WO PASS** = steps 3, 5, 6 and 7 PASS, with step 4 PASS or VOID (model). Push the trace, `size.txt`, `env.txt` and every still.

## Job WS: `ESC c`, `CSI 2J` and the entrance, in Warp (R-T2 #236 case 9; R-X1)

`stand.py` (line 1b's stand-in, as `codex`, changed for #271) charts its own column card through `$T mcp` and draws a full screen. It asks for stills by file: it writes `$W/want-<name>` and waits for `$W/got-<name>`. Its results go to `$W/res.jsonl`. Since #271 the harness's `ESC c` and `CSI 2J` reach Tiles' screen in memory, not Warp, and the trace says a card once (`<id> whole:`) and the entrance once a session (`compose: entrance <n> frames, …`): no line a frame, a clear or a redraw, so the stills are the proof. `$G/b48/WS.sh <run> <mode> <seq>` = the row header with `<job>` = `WS`, then:

```
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
export MODE=$2 SEQ=$3 REPEATS=3 CARD_JSON=$R/bar.json
$T run codex; echo "exit $?" > $W/status.txt
exec /bin/bash --noprofile --norc -i
```

For each run:
- Before typing the script, start the still server in the driver shell: `askloop $G/b48/ws/<run> <run> $PW & AL=$!`.
- Once `res.jsonl` has its last line, or after 60 s: `touch $G/b48/ws/<run>/askstop; wait $AL`.
- Paste `res.jsonl`, `status.txt`, and every trace line holding `whole:` or `compose:`.

1. **`WS-ris` (#236 case 9, always):** `bash $G/b48/WS.sh WS-ris clear RIS`. Stills `WS-ris-<k>-a` (before), `-c1`..`-c3` (a burst after the `ESC c`) and `-b` (0.6 s after), for k = 1..3.
   - **PASS:** in each `-b` (taken 0.6 s after the clear: `res.jsonl`'s `b_s`) the card is back, whole, on its rows.
   - fm-vps computes the `-a` vs `-b` and burst differences from the stills (line 1b's ≤ 0.03 rule).
   - **FAIL:** a `-b` with no card, or a card off its rows.
2. **`WS-2j`:** `bash $G/b48/WS.sh WS-2j clear 2J`. Same stills and PASS as step 1, for `CSI H CSI 2J`.
3. **`WS-ent`:** `bash $G/b48/WS.sh WS-ent entrance 2J`. Stills `WS-ent-<k>-0` (before the block), `-1` (asked 0.15 s after the card's `whole:` line, about 0.2 s into its 0.5 s entrance) and `-2` (settled), for 3 fresh cards.
   - **PASS:** each `-1` shows part of the card (not an empty block), and `res.jsonl` has `played: true` with `frames` ≥ 2 (the session's `compose: entrance <n> frames` line).
   - fm-vps computes r = diff(S1,S0) / diff(S2,S0) ≥ 0.35.
   - NOT RUN if no entrance played (`played: false`); say so.
4. **Probes:** in a fresh tab, with the row header's variables:
   - `python3 $R/probe.py delete $G/b48/out/WS/probe-delete.txt` (kitty answers `ENOENT` after `d=I`, `OK` after `d=i`). Log the file.
   - In the driver shell, `mkdir -p $G/b48/ws/WS-keep; askloop $G/b48/ws/WS-keep WS-keep $PW & AL=$!`. Then type in the tab: `export W=$G/b48/ws/WS-keep; python3 $R/probe.py keep`. When it returns, `touch $G/b48/ws/WS-keep/askstop; wait $AL` in the driver. Stills `WS-keep-k0`..`k3`.
   - Both are records of what Warp does (ADR-123), not pass lines.
- **WS PASS** = steps 1, 2 and 3 PASS.

## Job IO: OpenCode in iTerm2 (R-T3)

As WO, in iTerm2: `ocfree`; `bash $G/b48/IO.sh`; the signups line (still `IO-2-line`); the dashboard (`IO-3-dashboard`); 3 PageUp/PageDown pairs (`IO-4-up-<k>`, `IO-5-down-<k>`); `set_size $PI 800 700` and back (`IO-6-small`, `IO-7-back`); Ctrl+C (`IO-8-quit`).
- **IO PASS** as WO's.

## Job I106: no graphics answer reaches the harness (R-T3, #106)

`$G/b48/I106.sh` = the row header with `<job>` = `I106`, then:

```
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
export MODE=inline CARD_JSON=$G/b48/src/crates/tiles-engine/tests/intents/line.json
$T run codex; echo "exit $?" > $W/status.txt
exec /bin/bash --noprofile --norc -i
```

1. In a fresh iTerm2 window (`snap`/`open -na`/`newpid` as above), type `bash $G/b48/I106.sh`. Wait for the card, still `I106-1-card`.
2. Type `hello there` (no Return, with `typ`). Then Left, Right, Up, Down (`kc 123`, `kc 124`, `kc 126`, `kc 125`). Then `p`. Wait 1 s, still `I106-2-typed`. Then `q`.
3. Paste `od -c $G/b48/ws/I106/typed.txt`.
- **PASS:**
  - `typed.txt` holds `hello there`, the four arrow keys' bytes (`033 [ D`, `C`, `A`, `B`, or `033 O …`), `p` and `q`, and nothing else;
  - no `_G`, `\033_G` or `;OK` bytes anywhere;
  - the card drew.
- **FAIL:** any graphics answer byte, or a lost or changed key.

## Job I218: a harness killed inside a synchronized update, in iTerm2 (R-T3, #218/#225)

b44's K6u, in iTerm2. `$G/b48/k6.sh`:

```
#!/bin/bash
# $G/b48/k6.sh <run>: one I218 run inside iTerm2
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; W=$G/b48/ws/$1; mkdir -p $W/bin $W/cache $G/b48/out/I218
export HOME=$G/b48/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$1\$ "
export R=$G/b48/rig W T=$G/b48/bin/tiles CARD_JSON=$G/b48/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex; cd $W
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
$T run codex
echo $? | tee $W/status.txt
python3 $R/modes.py --alt > $W/alt.txt; python3 $R/modes.py > $W/main.txt; cat $W/alt.txt $W/main.txt
exec /bin/bash --noprofile --norc -i
```

The script copies `$R/killme.py` to `$W/bin/codex`. Runs `I218-1`, `I218-2`, `I218-3`, each in a fresh iTerm2 window:
- Type `bash $G/b48/k6.sh I218-<n>`.
- **The card is up** when `grep -q 'whole:' $W/trace.txt` holds within 60 s and `$W/pid` exists. Otherwise the run is VOID, with still `I218-<n>-nocard`.
- Still `I218-<n>-1-card`. Click into the window once, on a text row, and press `u`. The stand-in opens a synchronized update, writes "half a frame" and kills itself with SIGKILL.
- Stills `I218-<n>-2-held-0` at once and `I218-<n>-3-held-2s` 2 s later. Wait for the `modes.py` lines, then still `I218-<n>-4-modes`.
- Type `date`, wait 1 s, type `date` again. Scroll up a page with the wheel helper, then still `I218-<n>-5-live`.

**PASS** (each run):
- after the death, no card, picture or strip shows anywhere, the scrollback included;
- `status.txt` reads `137`;
- `alt.txt` and `main.txt` read `kitty key flags: 0` (or `no answer`); `reset` for 1000, 1002, 1006, 1049 and 2026; `set` for 25 (log 2004);
- each `date` shows as typed;
- the trace has no `compose: gave up` line. Paste its lines after the card's `whole:` line (since #271 no line names the signal or a picture placed).

## Job TT: Apple Terminal, each card as text in its place (R-T5)

Since #271 (ADR-201) Terminal draws each card as text in its block's place: a title row, the card's values and `PNG: <path>`, a line a row. On macOS `tiles run` still opens Tiles' window beside a terminal that shows no pictures (ADR-046; ADR-201's Consequences), unless `TILES_WINDOW=off`; the harness is no longer told the window shows the card.

Terminal may be the app this job's own shell runs in. **Never stop Terminal's process.** Close only the windows this job opened, each by typing `exit` in it and then pressing Cmd+W while `frontpid` and the front window's title show it is ours.
1. Write `$G/b48/TT-doctor.command` (mode 755) = the row header with `<job>` = `TT`, `<run>` = `TT-doctor`, then `$T doctor | tee $G/b48/out/TT/doctor.txt; $T check | tee $G/b48/out/TT/check.txt; echo "check exit ${PIPESTATUS[0]}"`. Run `snap tt; open -a Terminal $G/b48/TT-doctor.command; sleep 5; newpid tt Terminal.app/Contents/MacOS/Terminal`. A new pid means Terminal was not running before, so this job may stop that pid at the end. Log which case it was. Still `TT-1-doctor`.
   - **PASS:** `terminal: apple-terminal, route text`, and the line `pictures: none in this terminal, so tiles run draws each card as text in its place; … Here tiles run also shows each session's cards in one window beside this terminal (TILES_WINDOW=off keeps it closed).`; `check exit 0`.
2. `$G/b48/TT-card.command` = the row header with `<run>` = `TT-card`, then `cp $R/inline.py $W/bin/codex && chmod 755 $W/bin/codex; export CARD_JSON=$R/bar.json; exec $T run codex`. Open it the same way. Wait for `whole:` in the trace (60 s), then 2 s more, then whole-screen still `TT-2-card`. Type `q` in the Terminal window, wait 3 s, whole-screen still `TT-3-closed`.
   - **PASS:**
     - under `stand-in reply`, the card as text in its block's place: `Germany leads revenue by region`, five `region: … · revenue: …` lines and `PNG: …/cards/<id>.png`, then the `after the block` lines; no `[tile:` text anywhere in Terminal;
     - Tiles' window beside Terminal shows the card, and the trace has `window: opened with <id>`; Terminal stays the front app;
     - after the quit, the shell is back and the harness's last screen is printed once with the card's rows blank, the window goes (`window: closed as tiles run ended`), and no `[tile:` text is left.
   - Log the trace's `tiles session`, `compose: as text, …`, `compose: drawn by the text sink`, `whole:` and every `window:` line.
3. **No window:** `$G/b48/TT-nowin.command` = `TT-card.command` with `<run>` = `TT-nowin` and `export TILES_WINDOW=off` before `exec`. Open it the same way, wait for `whole:`, still `TT-4-nowin`, type `q`, still `TT-5-nowin-closed`.
   - **PASS:** the card as text in its place as in step 2, **no** Tiles window opens, and the trace has no `window:` line.
4. **OpenCode** (if `ocfree` found a model): `TT-oc.command` ends `exec $T run opencode`. Give it the signups prompt, wait for `whole:` (300 s), wait 3 s, whole-screen still `TT-6-oc`, then Ctrl+C, still `TT-7-oc-quit`.
   - **PASS:** the line card as text in its place in OpenCode's reply (its title, values and PNG path), no `[tile:` text, the window beside Terminal with `window: opened with <id>`; after the quit nothing of the card is left.
- **TT PASS** = steps 1-4 PASS, with step 4 VOID (quota) allowed.

## Routes B and C

- **Route B:** every job runs as written, with `TAG=v0.4.0-rc.<n>`.
- **Route C:** build the freeze sha plain, as b47's route C says, and copy it to `$G/b48/bin/tiles`. Every job runs on it, and every line says **plain build**.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b48/out`, `$G/b48/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b48-<job>` as soon as that job ends**, through the push guard. Each job's `results.txt` holds:
- step 0's lines: the route line, `REL`, the release's asset list and the "271 in RC" line; the RC binary's `--version`, `--licence`, sha256, `file`, `xattr` and `codesign` lines;
- the lib's sha and lib.sh's sha256 (when used); every rig file's sha256;
- each terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the doctor lines; every window size asked and given (`tput cols`, `tput lines`);
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** delete `$G/b48/bin`, `$G/b48/dl` and any build folder; `git worktree remove $G/b48/src`; log `du -sh $G/b48`. After a failed push, keep `out`, `ws` and the stills. Close all you opened, by pid. Last line: `B48 DONE`, with each job's verdict and Grok's weekly %.
