# GROK-B49: RC1 in Rex, signed out (start cost, OpenCode, the narrow card, ESC c, the clear-and-redraw and entrance rows), VM-B after b47, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (after b47, on VM-B; VM-A runs b48), every window closed first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b49-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

RC1 v0.4.0 in Rex 1.0.x, signed out, on VM-B after b47: the composed screen's start, echo and idle cost in Rex, with Tiles and without, 20 cold sessions each (R-K2); OpenCode on its free model with the signups line and scrolling, then #182's narrow card at 35x52 (R-T4). Also `ESC c` (#236 case 9), the clear-and-redraw (#244's case) and the entrance and probes (#246's case) (R-X1, which is also R-X6). Since #271 every `tiles run` session in a terminal is composed (ADR-201): Tiles alone draws the terminal, and the older painter those fixes were in is gone, so these rows test the composed screen.

| Job | Branch | Row (data/tiles-rc1-grok-batch/rows.md) | Harness |
|---|---|---|---|
| `RD` (first) | `scratch/grok-b49-RD` | Rex installed, set up signed out, doctor and check | none |
| `RK` | `scratch/grok-b49-RK` | R-K2 Rex: start, echo and idle cost, 20 sessions with Tiles and 20 without, alternated | `cost.py` and its stand-in |
| `RO` | `scratch/grok-b49-RO` | R-T4 Rex: signups line, scroll, quit; #182 narrow card at 35x52 | OpenCode, free model |
| `RS` (last) | `scratch/grok-b49-RS` | #236 case 9 in Rex; R-X1 `CSI 2J` (#244's case) and the entrance and probes (#246's case) | `stand.py`, `probe.py` |

## Files (from `scratch/grok-b49-brief`)

| Path | sha256 |
|---|---|
| `b49/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b49/rig/rc1.sh` | `acb561d894cbe27f3713382ab85b8306368c93689f440eaa1b510e93df1d2927` |
| `b49/rig/stand.py` | `b89b20bb323d5bdfe4ed72c4ed5449b0d164708f493fbfd4b9b8198f0b4db439` |
| `b49/rig/probe.py` | `d7dfa93840f4fc293ea2bc6bad3f0e7765e39025921d3c15ddba6bf0381d611e` |
| `b49/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` |
| `b49/rig/cost.py` | `fb5c7dd6d3ccb1d0124e327dd4a1a90ab25e2d9d5258ddbe9dca90c52eb2537c` |

Copy them to `$G/b49/rig/` and check them. A mismatch stops the job that uses the file.

## Step 0: route, release, auth, Grok %

- **Route and tag** come from the message's `Route` line. This brief is written for **route A**: `TAG=v0.4.0`, the published release, tagged at the freeze commit. Log the line. Routes B and C change only what the section "Routes B and C" at the end says.
- **The release is published:** run `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'` and log it. Route A needs `isPrerelease` false and these 8 assets:
  - `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`;
  - `tiles-$TAG-aarch64-apple-darwin.tar.gz`, `tiles-$TAG-x86_64-apple-darwin.tar.gz`;
  - `tiles-$TAG-macos.pkg`;
  - `tiles-${TAG#v}.arm64_big_sur.bottle.tar.gz`, `tiles-${TAG#v}.big_sur.bottle.tar.gz`.
  - No release at all: stop the batch, push `results.txt` with `RC NOT PUBLISHED` and stop. A missing asset: log it; each job that needs it is NOT RUN (say which), the rest go on.
- **The tag's commit:** `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`). Log `git rev-parse "$TAG^{commit}"` as `REL`. Then `git worktree add --detach $G/b49/src $REL`. Fixtures are read from there (`F=$G/b49/src/crates/tiles-engine/tests/intents`). Nothing is built from it on route A.
- **#271 is in the release:** `git merge-base --is-ancestor fafaf4c080c48c9effa9552db89c842c65b96fc9 $REL; echo "271 in RC: $?"` must print 0. Since #271 every `tiles run` session in a terminal is composed (ADR-201), and this brief is written for that. If it prints anything else, stop the batch and push `results.txt` with `RC WITHOUT #271`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b49-token-check` and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b45-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b49/rig/guard.sh` to `$G/b49/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b49/guard.sh <clone> $G/b49/out/<job>-dropped.txt`.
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
  - downloads `$G/b49/dl`, the RC binary `$G/b49/bin/tiles` (file name exactly `tiles`);
  - work folders `$G/b49/ws/<run>`, `HOME=$G/b49/home` (fresh) unless a job names its own;
  - output `$G/b49/out/<job>`: every still, log and trace of a job goes there, named `<job>-<step>.png`, so each branch holds only its own files.
- **Helpers:** `G=<real home>; B=b49; JOB=<job>; . $G/b49/rig/rc1.sh` in the job's driver shell. It builds the lib's four Swift helpers (`m`, `wid`, `dlg`, `br`, the same source as `scratch/grok-mac-lib` f2e22618) plus `wl` (window list) into `$G/b49/h`. It also defines:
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
- **Pointer** with `$G/b49/h/m` (`m` move, `c` click, `w` wheel). Log each point in screen points and, on a card, as the cell it falls in.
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
mkdir -p $G/b49/dl $G/b49/bin $G/b49/home $G/b49/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b49/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b49/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b49/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b49/bin \
  TILES_ARCHIVE=$G/b49/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b49/dl/SHA256SUMS \
  sh $G/b49/dl/install.sh 2>&1 | tee $G/b49/out/install.txt
T=$G/b49/bin/tiles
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
G=<real home>; W=$G/b49/ws/<run>; R=$G/b49/rig
mkdir -p $W/bin $W/cache $G/b49/out/<job> && cd $W
export HOME=$G/b49/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b49/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b49/out/<job>/<run>-trace.txt
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
```

(`/opt/homebrew/bin` is left off PATH, so no Homebrew `tiles` is picked up. A stand-in row copies its stand-in to `$W/bin/codex`, mode 755, and ends `exec $T run codex`. An OpenCode row ends `exec $T run opencode`.) In Warp, iTerm2 and Rex the same lines are a script typed as `bash $G/b49/<run>.sh`, ending in `exec /bin/bash --noprofile --norc -i` after `$T run …` so the shell stays for the checks.

## Job RD: Rex, signed out (set-up for RO and RS)

1. If `/Applications/Rex.app` is missing: `brew install --cask rex-app 2>&1 | tail -3`. Log Rex's version (`defaults read /Applications/Rex.app/Contents/Info CFBundleShortVersionString`).
2. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. Log the row. Gatekeeper Open for Rex and Don't Allow on its microphone prompt are allowed (allowed list).
3. First-run setup, by keyboard only, with the pinned lib's `rexready`, in a subshell:
   - The pinned lib, from the VM's tiles clone: `git fetch origin scratch/grok-mac-lib`, then `git show f2e2261840be117be684fb762922d3cb40f576db:grok/lib.sh > $G/b49/lib.sh`.
   - `shasum -a 256 $G/b49/lib.sh` must be `e16ea2d755a89ec0068a5d12f340be654b502b7fc649bcb8c786557de61e71d1`. A mismatch: every Rex job is VOID.
   - Then `( cd $G/b49 && JOB=rexready LIB_SHA=f2e2261840be117be684fb762922d3cb40f576db . $G/b49/lib.sh; rexready ) 2>&1 | tee $G/b49/out/RD/rexready.txt`. Source it only in that subshell: it sets its own `G`, `R`, `O` and `set -u`.
   - `rex onboarding passed` is needed. A sign-in screen, or an Automation prompt ("… wants access to control …"), makes every Rex job VOID: no click, still `RD-signin`, stop Rex by its pid, push and stop.
   - The lib writes its own stills and log under `grok-out/rexready`; push them too.
4. In Rex's shell type `bash $G/b49/doctor.sh` = the row header with `<job>` = `RD`, `<run>` = `RD`, then `$T doctor | tee $G/b49/out/RD/doctor.txt; $T check; echo "check exit $?"`. Still `RD-doctor`. Log the terminal, route, cell and scale lines. `text` or "inside tmux": every Rex job is VOID (rig).
- Keep this Rex instance open for RK, RO and RS. Each run gets a fresh Rex tab (Cmd+T; `prompts_now` first). Stop `$PX` at the end of RS.

## Job RK: the composed screen's start, echo and idle cost in Rex (R-K2; C72-style)

No RC1 row measured this, and the laptop's batch 4 C72 band row measured Rex's start rule FAIL under load (numbers VOID). `cost.py` (the rig) is a pty relay between Rex and each session it starts: 20 rounds, each one cold session **with Tiles** (`$T run codex`) then one **without** (the stand-in `codex` alone), alternated, 40 sessions. Each session gets a fresh HOME and cache, a card made beforehand by `$T card`, and batch 4's stand-in `codex` byte for byte (it prints READY, the card's block and BLOCKEND, echoes each key at row 38 and quits on `q`). cost.py measures at the relay:
- **start**: its spawn of the session to the read that brings READY; **card**: to BLOCKEND;
- **echo**: 50 keys 150 ms apart, written by cost.py into the session, each to the read that brings it back;
- **idle**: in rounds 1, 8 and 15, the CPU of the session's whole process tree over 60 s (`ps -axo pid,ppid,tty,comm` for the tree, nothing else);
- **load**: the 1-minute load at each session and at the end. It first waits up to 120 s for the load to fall under 2.

It types and clicks nothing itself, and takes about 15 minutes. **Hands off the VM while it runs:** no other app and no typing; only the stills named below.

1. `$G/b49/RK.sh` = the row header with `<job>` = `RK`, `<run>` = `RK`, then:
   ```
   /usr/bin/python3 -I $R/cost.py --tiles $T --out $G/b49/out/RK --label RK --rule record; echo "cost exit $?"
   exec /bin/bash --noprofile --norc -i
   ```
   `set_size $PX 1000 900` and log `get_geom $PX` (at least 40 rows). `prompts_now RK`, then type `bash $G/b49/RK.sh` in a fresh Rex tab. Log `sysctl -n vm.loadavg`. After 10 s, still `RK-1-start`.
2. Wait for `$G/b49/out/RK/RK-result.txt`: check every 60 s, up to 40 minutes, touching nothing else. Then log `sysctl -n vm.loadavg` and take still `RK-2-end`. No result in 40 minutes: still `RK-2-stuck`, RK is VOID (rig); close the tab.
3. Paste `RK-result.txt` whole into `results.txt`. Then `rm -rf $G/b49/out/RK/RK-lab` (40 labs of cards), and push `RK-result.txt`, `RK-log.txt`, `RK-sessions.jsonl` and the two ON traces with the stills.
- **What the result says.** Its first word is the row's verdict, then each rule's:
  - **idle** PASS: the median idle CPU with Tiles is at most the median without + 0.5 % (C72's rule);
  - **picture** PASS: every card's picture is sent within 1 s of BLOCKEND (C72's rule);
  - **ON traces** PASS: each session with Tiles says its card `whole:`, and none says `compose: gave up`; the route is logged (`kitty-precut` expected);
  - **start** and **echo** are **RECORD**: measured and written, with no verdict on this VM. C72's start and echo rules (with Tiles at most x1.10, start p90 x1.15, echo +1 ms) compared the composed screen with Tiles' older path. #271 removed that path, and against the stand-in alone those rules would charge Tiles' whole start and key path. The verdict on them is P10's, on the owner's M3 Pro, against batch 4's older-path figures on that Mac. Grok's figures are the early read.
  - **load** PASS: every 1-minute load is under 2. At or over 2 makes every rule **VOID (load at or over 2; measured …)** and the row VOID, not FAIL. The numbers are still pushed.
- **RK PASS** = the result's verdict is PASS (idle, picture, ON traces and load PASS; start and echo RECORD). Its FAIL is a FAIL of idle, picture or the traces.

## Job RO: OpenCode in Rex (R-T4)

1. `( export HOME=$G/b49/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: RO is VOID (quota); go to RS.
2. **Default size:** `bash $G/b49/RO.sh RO-line` (the row header with `<job>` = `RO`; then `$T run opencode`, then `exec /bin/bash --noprofile --norc -i`). Wait 25 s.
   - The signups line (b47 GO step 3's prompt). `cardwait … 300`; still `RO-1-line`. Log the session and card lines.
   - 3 PageUp/PageDown pairs: `RO-2-up-<k>`, `RO-3-down-<k>`. Ctrl+C, still `RO-4-quit`.
   - **PASS:** the card whole and crisp, clean scroll stills, and nothing left after the quit.
3. **#182, the narrow card, at 35 rows by 52 columns** (mac-list section 7, b18):
   - Size Rex's window with `set_size $PX <w> <h>` so `stty size` in a fresh tab prints `35 52`. Log each size asked and what `stty size` printed. No `35 52` after 4 tries: this step is VOID (size).
   - `bash $G/b49/RO.sh RO-narrow-<try>`. Wait 25 s, still `RO-narrow-<try>-ready`. Type exactly:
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

b48's job WS, in Rex. It uses the same `WS.sh` (as `$G/b49/RS.sh`, with `b48` read as `b49` and `<job>` = `RS`) and the same `askloop` with `$PX`. Its steps:
1. **`RS-ris` (always):** `clear RIS`. Stills `RS-ris-<k>-a`, `-c1`..`-c3` and `-b`. **PASS** as WS step 1.
2. **`RS-2j`:** `clear 2J`, **PASS** as WS step 2.
3. **`RS-ent`:** `entrance 2J`, **PASS** as WS step 3.
4. **Probes:** `probe.py delete` and `probe.py keep`, as WS step 4, with stills `RS-keep-k0`..`k3`. These are records, not pass lines.

The full WS steps, for this batch to stand alone:

```
#!/bin/bash
# $G/b49/RS.sh <run> <mode> <seq>: one stand.py run inside Rex
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; W=$G/b49/ws/$1; R=$G/b49/rig; mkdir -p $W/bin $W/cache $G/b49/out/RS && cd $W
export HOME=$G/b49/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b49/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b49/out/RS/$1-trace.txt MODE=$2 SEQ=$3 REPEATS=3 CARD_JSON=$R/bar.json
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
$T run codex; echo "exit $?" > $W/status.txt
exec /bin/bash --noprofile --norc -i
```

- In the driver shell, before typing `bash $G/b49/RS.sh <run> <mode> <seq>` into a fresh Rex tab, run `mkdir -p $G/b49/ws/<run>; askloop $G/b49/ws/<run> <run> $PX & AL=$!`. Once `res.jsonl` has its last line, or after 60 s, run `touch $G/b49/ws/<run>/askstop; wait $AL`.
- The window needs at least 30 rows, so the card and its reply lines fit. Size Rex back up with `set_size` after RO's 35x52 run, and log `tput lines`.
- **`clear` PASS:** in each `-b` (taken 0.6 s after the clear: `res.jsonl`'s `b_s`) the card is back, whole, on its rows. Since #271 the harness's `ESC c` and `CSI 2J` reach Tiles' screen in memory, not Rex, and no trace line says a card is back, so the stills are the proof.
- **`entrance` PASS:** each `-1` (asked 0.15 s after the card's `whole:` line) shows part of the card (not an empty block), and `res.jsonl` has `played: true` and `frames` ≥ 2 (the session's `compose: entrance <n> frames` line).
- Paste `res.jsonl`, `status.txt`, and the trace lines holding `whole:` or `compose:`. fm-vps computes the still differences.
- Stop Rex (`stopapp $PX`) after the last run.

## Routes B and C

- **Route B:** every job runs as written, with `TAG=v0.4.0-rc.<n>`.
- **Route C:** build the freeze sha plain, as b47's route C says, and copy it to `$G/b49/bin/tiles`. Every job runs on it, and every line says **plain build**.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b49/out`, `$G/b49/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b49-<job>` as soon as that job ends**, through the push guard. Each job's `results.txt` holds:
- step 0's lines: the route line, `REL`, the release's asset list and the "271 in RC" line; the RC binary's `--version`, `--licence`, sha256, `file`, `xattr` and `codesign` lines;
- the lib's sha and lib.sh's sha256 (when used); every rig file's sha256;
- each terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the doctor lines; every window size asked and given (`tput cols`, `tput lines`);
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** delete `$G/b49/bin`, `$G/b49/dl` and any build folder; `git worktree remove $G/b49/src`; log `du -sh $G/b49`. After a failed push, keep `out`, `ws` and the stills. Close all you opened, by pid. Last line: `B49 DONE`, with each job's verdict and Grok's weekly %.
