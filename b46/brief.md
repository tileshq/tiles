# GROK-B46: RC1 install, update, Homebrew, package, pane-off and every form rendered, VM-A, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-A only** (VM-B runs b47), every window closed first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b46-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

RC1 v0.4.0 release checks on VM-A: install.sh on a fresh scratch HOME (R-A1), tiles update from v0.3.3 (R-A3), pane off (R-P1), all 32 forms and the additions rendered dark and light (R-F1-R-F8, render half), a card copied and saved (R-CS, only if https://github.com/tileshq/tiles/pull/344 is in the tag), the .pkg inspected (R-A5, no install), then Homebrew install and upgrade from 0.3.3 (R-A4, last).

| Job | Branch | Row (data/tiles-rc1-grok-batch/rows.md) | Needs |
|---|---|---|---|
| `A1` (first) | `scratch/grok-b46-A1` | R-A1 fresh install with the release's install line | `install.sh`, the arm64 tarball |
| `A3` | `scratch/grok-b46-A3` | R-A3 `tiles update` from an installed v0.3.3 | v0.3.3's release, then the RC |
| `P1` | `scratch/grok-b46-P1` | R-P1 the pane is off in the RC | the RC binary |
| `F` | `scratch/grok-b46-F` | R-F1 to R-F8, render half: every fixture, dark and light | the RC binary, the tag's fixtures |
| `CS` | `scratch/grok-b46-CS` | R-CS copy and save a card, and the `tiles open` window's buttons (only if https://github.com/tileshq/tiles/pull/344 is in the tag) | the RC binary |
| `PK` | `scratch/grok-b46-PK` | R-A5 Grok half: the `.pkg` read, not installed | `tiles-$TAG-macos.pkg` |
| `HB` (last) | `scratch/grok-b46-HB` | R-A4 Homebrew: install 0.3.3, upgrade to the RC, fresh install | the tap, both bottles |

No terminal app is opened in A1-PK: they run in this job shell (CS opens only `tiles open`'s own window). HB uses the VM's own Homebrew and leaves it as it found it.

**`tiles check` in A1, A3 and HB.** Each runs in a clean `env -i` shell (that is what proves a clean install), with `TERM_PROGRAM` set to this job shell's own and exactly one coding tool on PATH: `$G/b46/rig/inline.py` (b47's and b48's stand-in) as `codex` in `$A/agent`. Here it only answers `codex --version` with `codex-cli 0.163.0`, a version Tiles is tested with, and is never run as an agent. It goes on PATH **after** the install or update, because `tiles setup --auto` runs `codex mcp add …`, which the stand-in cannot answer. This job shell is not a terminal app Tiles draws in, so `tiles check` legitimately fails its `terminal:`, `graphics:` and `cell size:` lines here and exits 1. These rows therefore assert named lines, not exit 0 (the **check lines** below). Log the exit anyway, as `${PIPESTATUS[0]}`, never tee's.

**The check lines.** All five of these, in order:
- `pass version: tiles <V>, from release v<V>`, where `<V>` is the RC's own version (route A and C: `tiles 0.4.0, from release v0.4.0`; route B: `0.4.0-rc.<n>`);
- `pass codex: <that shell's agent dir>/codex, …`;
- `pass codex version: Codex 0.163.0, the version Tiles is tested with`;
- `pass theme: …`;
- `pass cards: …`.

Also, every line that starts `fail ` begins `fail terminal:`, `fail graphics:` or `fail cell size:`. Any other `fail` line is a FAIL: quote it.

## Files (from `scratch/grok-b46-brief`)

| Path | sha256 |
|---|---|
| `b46/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b46/rig/rc1.sh` | `acb561d894cbe27f3713382ab85b8306368c93689f440eaa1b510e93df1d2927` |
| `b46/rig/mcpcall.py` | `c368379e2e23bf1aa334092d401a68a4a39027d63386b351cfca15e07ee9752e` |
| `b46/rig/inline.py` | `e359d918951d3794511950f75a6ac2d4033b76195d3611605685d63e5775b3c6` |
| `b46/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` |
| `b46/rig/pie.json` | `8766060f29d828bf47694d49e6f1b4c0d3cd42c1f6c0fc83be9d43d9a498fdd6` |
| `b46/rig/stack5.json` | `43de766c68c288fb03724fab11720485b8b8f76f497dea1852ed2478ad405665` |
| `b46/rig/csvbar.json` | `4a5223d9818de79d3911519b8acaee4dbc701d2e88b621cdca18653d5cfe172c` |
| `b46/rig/cities.csv` | `0651fa119a286cbdb096ff5e9d9cfe54fb31c80e681dc8878c10ab873f89d18e` |

Copy them to `$G/b46/rig/` and check them. A mismatch stops the job that uses the file.

## Step 0: route, release, auth, Grok %

- **Route and tag** come from the message's `Route` line. This brief is written for **route A**: `TAG=v0.4.0`, the published release, tagged at the freeze commit. Log the line. Routes B and C change only what the section "Routes B and C" at the end says.
- **The release is published:** run `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'` and log it. Route A needs `isPrerelease` false and these 8 assets:
  - `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`;
  - `tiles-$TAG-aarch64-apple-darwin.tar.gz`, `tiles-$TAG-x86_64-apple-darwin.tar.gz`;
  - `tiles-$TAG-macos.pkg`;
  - `tiles-${TAG#v}.arm64_big_sur.bottle.tar.gz`, `tiles-${TAG#v}.big_sur.bottle.tar.gz`.
  - No release at all: stop the batch, push `results.txt` with `RC NOT PUBLISHED` and stop. A missing asset: log it; each job that needs it is NOT RUN (say which), the rest go on.
- **The tag's commit:** `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`). Log `git rev-parse "$TAG^{commit}"` as `REL`. Then `git worktree add --detach $G/b46/src $REL`. Fixtures are read from there (`F=$G/b46/src/crates/tiles-engine/tests/intents`). Nothing is built from it on route A.
- **#271 is in the release:** `git merge-base --is-ancestor fafaf4c080c48c9effa9552db89c842c65b96fc9 $REL; echo "271 in RC: $?"` must print 0. Since #271 every `tiles run` session in a terminal is composed (ADR-201), and this brief is written for that. If it prints anything else, stop the batch and push `results.txt` with `RC WITHOUT #271`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b46-token-check` and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b45-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b46/rig/guard.sh` to `$G/b46/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b46/guard.sh <clone> $G/b46/out/<job>-dropped.txt`.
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
  - downloads `$G/b46/dl`, the RC binary `$G/b46/bin/tiles` (file name exactly `tiles`);
  - work folders `$G/b46/ws/<run>`, `HOME=$G/b46/home` (fresh) unless a job names its own;
  - output `$G/b46/out/<job>`: every still, log and trace of a job goes there, named `<job>-<step>.png`, so each branch holds only its own files.
- **Helpers:** `G=<real home>; B=b46; JOB=<job>; . $G/b46/rig/rc1.sh` in the job's driver shell. It builds the lib's four Swift helpers (`m`, `wid`, `dlg`, `br`, the same source as `scratch/grok-mac-lib` f2e22618) plus `wl` (window list) into `$G/b46/h`. It also defines:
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
- **Pointer** with `$G/b46/h/m` (`m` move, `c` click, `w` wheel). Log each point in screen points and, on a card, as the cell it falls in.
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
mkdir -p $G/b46/dl $G/b46/bin $G/b46/home $G/b46/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b46/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b46/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b46/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b46/bin \
  TILES_ARCHIVE=$G/b46/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b46/dl/SHA256SUMS \
  sh $G/b46/dl/install.sh 2>&1 | tee $G/b46/out/install.txt
T=$G/b46/bin/tiles
```

Do this once per batch, before the first job. Log these:
- `$T --version`: route A expects `tiles 0.4.0`.
- `$T --licence`: line 2 reads `Design pack <N>: the Tiles Design Licence (LICENSE-design)`. Log N. Route A expects N = 3, the A4 pin (checklist P3). N = 1 means the pin did not land: log it as a finding and carry on. `Design assets (built from source)` on a release binary is a **FAIL** of every A4 row: log it and carry on.
- `shasum -a 256 $T`, `file $T` (`Mach-O 64-bit executable arm64`), `xattr -l $T` (no quarantine), and `codesign -dv $T 2>&1 | head -5`.
- The install's lines: the signature check, the `tiles setup --auto` line, and `Next time: tiles update`.

The A4 colours are judged on fm-vps from the pushed PNGs and stills, so no colour has to be read on the VM.

## Job A1: a fresh install with the release's own line (R-A1)

1. Before anything, log `ls -la $G/.local/bin` and `command -v -a tiles` in a plain shell of the VM's real home (they must be the same at the end of the batch). Log `ls -l /opt/homebrew/bin/tiles /usr/local/bin/tiles 2>&1` too.
2. Fresh scratch home: `A=$G/b46/homeA; rm -rf $A; mkdir -p $A $A/agent`. In a child shell with only these: `env -i HOME=$A PATH=$A/agent:$A/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin TERM=xterm-256color TERM_PROGRAM="$TERM_PROGRAM" TILES_UPDATE_CHECK=off bash --noprofile --norc` (the job shell expands `$TERM_PROGRAM`; log `echo "$TERM_PROGRAM"` in the child). `$A/agent` stays empty until step 3:
   - Route A: `time sh -c 'curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh' 2>&1 | tee $G/b46/out/A1/install.txt` (the README's line).
   - The install must say the signature checked out, name `0.4.0`, print the `tiles setup --auto` line and end with `Next time: tiles update`.
3. In the same child shell, put the one coding tool on PATH: `cp $G/b46/rig/inline.py $A/agent/codex && chmod 755 $A/agent/codex`. Then log each of these:
   - `time tiles --version` (the first, cold launch) and `time tiles --version` again;
   - `tiles --licence`;
   - `command -v -a tiles` (exactly one, `$A/.local/bin/tiles`);
   - `file`, `shasum -a 256`, `xattr -l` and `codesign -dv` of it; its sha256 must equal the arm64 tarball's `tiles`, the one step 1 of "The RC binary" installed;
   - `tiles check 2>&1 | tee $G/b46/out/A1/check.txt; echo "check exit ${PIPESTATUS[0]}"` and `tiles doctor`.
4. What `tiles setup --auto` wrote: `find $A -type f -newer $G/b46/out/A1/install.txt -o -type f -name '*.json' | sort` and `ls -la $A` (`agent/codex` is the stand-in, not setup's). Paste the files' names, not their contents.
5. `prompts_now A1-end`.
- **PASS:**
  - `tiles --version` = `tiles 0.4.0` and `--licence` line 2 = `Design pack 3: …` (log N anyway);
  - exactly one `tiles` on that PATH, arm64, with no quarantine;
  - `tiles check` prints the **check lines** (above), with `pass codex: $A/agent/codex`; its exit is logged, not asserted;
  - no prompt of any kind;
  - the real `~/.local/bin` is untouched.
- **FAIL:** any of these not met (quote the output). A Gatekeeper prompt on `tiles` is a finding: still, stop the batch.

## Job A3: `tiles update` from an installed v0.3.3 (R-A3, mac-list section 8)

1. Fresh `A=$G/b46/homeU` (`rm -rf $A; mkdir -p $A $A/agent`), and the same child shell as A1, with `$A/agent` empty until step 5. Install v0.3.3 by its own script and tag:
   - `curl -fsSL -o $G/b46/dl/install-v0.3.3.sh https://github.com/tileshq/tiles/releases/download/v0.3.3/install.sh`;
   - `sh $G/b46/dl/install-v0.3.3.sh v0.3.3 2>&1 | tee $G/b46/out/A3/install-033.txt`.
   - `tiles --version` must print `tiles 0.3.3 (chart schema 1)`; otherwise A3 is VOID.
2. A saved card for `tiles check` to read: `cd $G/b46/ws/A3 && python3 $G/b46/rig/mcpcall.py $(command -v tiles) $G/b46/rig/bar.json` (log its line). This is v0.3.3's own card, in its default cache under `$A`.
3. `time tiles update 2>&1 | tee $G/b46/out/A3/update.txt` (no `gh` on this PATH; v0.3.3 updates by curl).
4. Log: `tiles --version`, `--licence`, `command -v -a tiles`, `file`, `shasum -a 256` (it must equal A1's), `ls -la $A/.local/bin`.
5. `cp $G/b46/rig/inline.py $A/agent/codex && chmod 755 $A/agent/codex`. Then `tiles check 2>&1 | tee $G/b46/out/A3/check.txt; echo "check exit ${PIPESTATUS[0]}"`. If it asks for `tiles cache clear`, run it once and run `tiles check` again the same way, into `check-2.txt`; log both. Then `tiles doctor`.
- **PASS:**
  - `--version` = `tiles 0.4.0`, and `update.txt` says the signature checked out;
  - one `tiles` on PATH;
  - `tiles check` prints the **check lines** (with `pass codex: $A/agent/codex`), on its first run or on its second after one `tiles cache clear`; its exit is logged, not asserted;
  - no prompt;
  - log the update's wall time.
- **FAIL:** an update that refuses, leaves 0.3.3, or leaves two copies; a check that misses the check lines twice.

## Job P1: the pane is off in the RC (R-P1)

With `T` from "The RC binary", in the scratch home `$G/b46/home`:
1. `$T pane $G/b46/src/fixtures/pane/dashboard.json; echo "exit $?"`. **PASS:** `unknown command "pane"` and a non-zero exit. **FAIL:** a pane opens, or any other answer (still `P1-pane`, then press `q` if a pane opened).
2. `$T --help | grep -n -i pane; echo "lines: $?"` and `$T pane --help; echo "exit $?"`. **PASS:** no help line names `pane` (grep exits 1), and `pane --help` answers `unknown command "pane"` with a non-zero exit, as step 1. (A development build lists `tiles pane … (dev builds)` here; the release must not.)
3. The MCP tools: `printf '{"jsonrpc":"2.0","id":1,"method":"tools/list"}\n' | $T mcp | python3 -c 'import json,sys; print([t["name"] for t in json.loads(sys.stdin.readline())["result"]["tools"]])'`. **PASS:** the list has no `pane_open` and no `pane_state`. Log the list (on main at 3efd9c8d it was `['chart', 'theme']`).
4. Setup files: `grep -rIl -e pane_open -e pane_state $G/b46/homeA $G/b46/homeU $G/b46/home 2>/dev/null; echo "files: $?"`. **PASS:** no file.
- **P1 PASS** = steps 1-4 PASS.

## Job F: every form rendered, dark and light, with the RC binary (R-F1 to R-F8, render half)

Work in `$G/b46/ws/F` with `HOME=$G/b46/home`. Copy in `$G/b46/rig/cities.csv` and `csvbar.json`, `pie.json` and `stack5.json`.
1. `$T forms > $G/b46/out/F/forms.txt`. Log the count of forms (`grep -cE '^[a-z]'`): **32**. List their names. Then log `echo "342 in RC: $(grep -c 'measured from zero' $G/b46/src/crates/tiles-engine/assets/forms/dot-plot.json)"` (1 when https://github.com/tileshq/tiles/pull/342, dots set from zero, is in the tag; 0 when not) and `grep '^dot-plot' $G/b46/out/F/forms.txt`.
2. Every top-level fixture, both themes: `for f in $F/*.json; do n=$(basename $f .json); $T render $f -o $G/b46/out/F/$n-dark.png --timings 2> $G/b46/out/F/$n-dark.txt; echo "$n dark exit $?"; $T render $f -o $G/b46/out/F/$n-light.png --theme light 2> $G/b46/out/F/$n-light.txt; echo "$n light exit $?"; done`. Log every exit status. There were 40 fixtures, covering all 32 forms, at main 12e791f3; log the count at the tag. Each one must exit 0.
3. The rows' extra cases, dark only, each with its stderr kept:
   - `$F/worst-case/table-worst.json` (R-F4), `$F/worst-case/flow-worst.json` and `$F/worst-case/flow-one-row.json` (R-F5);
   - `$F/worst-case/line-log-worst.json`, `$F/developer/scatter-log.json`, `$F/developer/bar-ms.json` (log scale and `ms`);
   - `stack5.json` (5 series, no highlight), `csvbar.json` (`data.file` from `cities.csv`, run in this folder);
   - what main gained after #271, for fm-vps's contact sheet: `$F/worst-case/timeline-worst.json` (its Arabic title set right to left, #324), `$F/worst-case/multi-line-rtl.json` (names past the lines' ends, #339), `$F/worst-case/bump-worst.json` (#340), `$F/worst-case/big-number-worst.json` (#335) and `$F/worst-case/dot-plot-worst.json` (#336);
   - two at the narrowest card, 432 px at scale 1: `$T render $F/calendar-heatmap.json -o $G/b46/out/F/calendar-heatmap-432.png --width 432 --scale 1` (#338) and the same for `$F/bump.json` as `bump-432.png` (#340);
   - only if step 1 logged `342 in RC: 1`: `$F/dot-plot.json` at 432 px as `dot-plot-432.png` (`--width 432 --scale 1`), the narrow card https://github.com/tileshq/tiles/pull/342 re-blessed;
   - and two that must refuse: `$F/worst-case/donut-six-parts.json` and `pie.json`.
4. Each refusal's one line, pasted whole. **PASS:**
   - six parts: `… 6 parts is more than donut draws (5); keep the 4 largest and group the rest as Other`, non-zero exit, no PNG;
   - pie: `form: "pie" is not a form; use donut, the nearest form: …`, non-zero exit, no PNG.
5. `ls -la $G/b46/out/F/*.png | wc -l` and each PNG's pixel size (`sips -g pixelWidth -g pixelHeight`). Push every PNG and every `.txt`.
- **F PASS:**
  - 32 forms listed;
  - every fixture renders in both themes, and every extra case draws;
  - the two refusals give their one line.
  - The A4 look and the contact sheet (R-F8) are judged on fm-vps from these PNGs. Write nothing about colours.
- **FAIL:** a crash, a non-zero exit on a fixture, an empty PNG, or a refusal with another text.

## Job CS: copy and save a card, and the window's two buttons (R-CS; ADR-217)

Runs only if https://github.com/tileshq/tiles/pull/344 is in the tag: `[ -e $G/b46/src/crates/tiles-cli/src/picture.rs ]; echo "344 in RC: $?"`. A non-zero answer makes CS **NOT RUN (344 not in the tag)**, which is not a FAIL. Copying writes the VM's own general pasteboard; saving writes only under the scratch `HOME`.

Work in `$G/b46/ws/CS`, in a child shell with `HOME=$G/b46/homeC` (fresh: `rm -rf` it, then `mkdir -p`), `TILES_CACHE_DIR=$G/b46/ws/CS/cache` and `TILES_UPDATE_CHECK=off`. Copy in `bar.json`, `csvbar.json` and `cities.csv`. Log `ls -la $G/Downloads` (the VM's real one) before and after the job: it must not change.
1. **Two cards:** `$T card bar.json > bar.out; sleep 1; $T card csvbar.json > csv.out`. Log each card's id (`python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["card"])' bar.out`) as `A` and `C`, and each result's one `text` line that names `tiles copy`.
   - **PASS:** A's line is ``If the user asks to copy or save this chart, run `tiles copy A` or `tiles save A` yourself; do not mention them otherwise.``; C's (rows from a file) is ``If the user asks to copy or save this chart, tell them to run `tiles copy C` or `tiles save C` in their own terminal; do not mention them otherwise.``
2. **Help:** `$T --help | sed -n '/^Cards/,/^$/p'`. **PASS:** it lists `tiles copy` and `tiles save`. P1's `$T --help | grep -n -i pane` still finds nothing.
3. **Save:** `$T save; echo "exit $?"` (no id: the newest card, C), then `$T save $A; echo "exit $?"` twice. **PASS:** `Saved card C to $G/b46/homeC/Downloads/lisbon-leads-visitors-C.png`, then `Saved card A to …/germany-leads-revenue-by-region-A.png`, then the same name with `-2.png`; each exit 0; `cmp` of each file with `cache/cards/<id>.png` says they are equal.
4. **Copy:** `$T copy $A; echo "exit $?"`. **PASS:** `Copied card A's picture to the clipboard.` and exit 0. Then read it back: `osascript -l JavaScript -e "ObjC.import('AppKit'); \$.NSPasteboard.generalPasteboard.dataForType('public.png').length"` prints the byte size of `cache/cards/$A.png` (`stat -f %z`).
   - CS's own allowance, besides the list above: a prompt that asks to let `osascript` paste from other apps gets **Don't Allow** (still and full text first); the readback is then VOID (privacy), not FAIL.
5. **Withheld in a session's shell:** `TILES_RUN=1 $T save $C; echo "exit $?"` and `TILES_RUN=1 $T copy $C; echo "exit $?"`, then `TILES_RUN=1 $T save $A`. **PASS:** the first two exit 1 with one line each, `tiles: card C shows values fetched from Omni, a warehouse or a file, which stay out of the model's reach, so run tiles save C in your own terminal` (`tiles copy C` in the second), and no file is added; the third saves A as `-3.png`.
6. **The window's buttons:** `snap cs; $T open $A & OP=$!; sleep 3; P=$(newpid cs osascript)`; log the rows (the window is `tiles open`'s own `osascript`). `prompts_now CS-window`, then still `CS-1-window` of `$P`. With `frontpid` = `$P`: `chord s "command down"`, wait 1 s, still `CS-2-saved`; `chord c "command down"`, wait 1 s, still `CS-3-copied`. Then `chord w "command down"`; if `$P` still runs, `stopapp $P`.
   - **PASS:** a bar under the card with Copy and Download at its right; after Cmd-S the bar's left shows `Saved card A to ~/Downloads/germany-leads-revenue-by-region-A-4.png` and that file exists; after Cmd-C it shows `Copied card A's picture to the clipboard.`
- **CS PASS** = steps 1-6 PASS, with step 4's readback PASS or VOID (privacy). Push the `.out` files, every still, and `ls -la $G/b46/homeC/Downloads` (names only; not the PNGs).

## Job PK: the installer package, read and not installed (R-A5, Grok half)

The `.pkg` puts `tiles` in `/usr/local/bin`, which needs an admin password: Grok never types one, so it is **not installed here** (macbook-rows.md R-A5 installs it).
1. `curl --proto '=https' -fsSL -o $G/b46/dl/tiles-$TAG-macos.pkg "https://github.com/tileshq/tiles/releases/download/$TAG/tiles-$TAG-macos.pkg"`. Then `( cd $G/b46/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )`: the `.pkg` line must say OK.
2. `pkgutil --check-signature $G/b46/dl/tiles-$TAG-macos.pkg; echo "exit $?"` and `spctl --assess --type install -vv $G/b46/dl/tiles-$TAG-macos.pkg 2>&1; echo "exit $?"`. Log both whole. v0.3.x shipped unsigned, so `no signature` / `rejected` is expected and is not a FAIL (checklist C2). Log it as **unsigned** or **signed by <name>**.
3. `pkgutil --expand $G/b46/dl/tiles-$TAG-macos.pkg $G/b46/ws/PK/x`, then `ls -R $G/b46/ws/PK/x | head -40`. The payload: `mkdir $G/b46/ws/PK/root && ( cd $G/b46/ws/PK/root && cat ../x/*.pkg/Payload | gunzip -dc | cpio -i 2>&1 | tail -1 )`.
4. `lipo -archs $G/b46/ws/PK/root/usr/local/bin/tiles` (expect `x86_64 arm64`), then that binary's `--version` and `--licence`. Also `ls -la $G/b46/ws/PK/root/usr/local/share/tiles`. Paste `x/*.pkg/Scripts/postinstall` whole (it opens Terminal on `tiles setup --auto`). **Do not run it.**
- **PK PASS:** the sum matches; both arches; `tiles 0.4.0`; the same `Design pack <N>` line as A1; the postinstall present. **FAIL:** otherwise.

## Job HB: Homebrew, install 0.3.3, upgrade to the RC, fresh install (R-A4, last; route A only)

Homebrew is the VM's own, at `/opt/homebrew`. Run `brew` with the VM's real `HOME` and with `HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ANALYTICS=1` on every call. Run `tiles` with the scratch `HOME=$G/b46/homeB`.
1. **Before:** `brew --version`, `brew tap`, `brew list --formula --versions tiles; echo "exit $?"`, `ls -l /opt/homebrew/bin/tiles 2>&1`.
   - If Homebrew already has `tiles`, HB is **NOT RUN (Homebrew already had tiles <version>)**: someone else installed it, so it is not ours to remove.
   - Log whether `tileshq/tap` was already tapped (`TAPPED_BEFORE=yes|no`).
2. **0.3.3 from the tap's own history:**
   - `brew tap tileshq/tap` (if not tapped), then `TAP=$(brew --repository tileshq/tap)`.
   - `git -C $TAP fetch origin` and `git -C $TAP checkout --detach 46da8ff324b7a1c2e7881f4094a1179a8028b092`: the tap commit "tiles 0.3.3", 23 Dec 10:55Z.
   - `brew install tileshq/tap/tiles 2>&1 | tee $G/b46/out/HB/install-033.txt`. It must say `Pouring tiles--0.3.3.arm64_big_sur.bottle.tar.gz`, or name the bottle in its own words; log that line.
   - `/opt/homebrew/bin/tiles --version` must print 0.3.3; else HB is VOID.
3. **The tap moved by the release:**
   - `git -C $TAP checkout main && git -C $TAP pull --ff-only`;
   - log `git -C $TAP log -1 --format='%h %s %cI'`, which must read `tiles 0.4.0`;
   - log `grep -E 'url|sha256|root_url' $TAP/Formula/tiles.rb`.
4. **What 0.3.3 says:** `env -i HOME=$G/b46/homeB PATH=/opt/homebrew/bin:/usr/bin:/bin TILES_UPDATE_CHECK=off /opt/homebrew/bin/tiles update; echo "exit $?"`. Log it whole. v0.3.3 is expected to name `brew upgrade tileshq/tap/tiles`.
5. **Upgrade:**
   - `brew upgrade tileshq/tap/tiles 2>&1 | tee $G/b46/out/HB/upgrade.txt` (a pour of `tiles--0.4.0.arm64_big_sur.bottle.tar.gz`);
   - then, with `PATH=/opt/homebrew/bin:/usr/bin:/bin`: `tiles --version`, `tiles --licence`, `command -v -a tiles` (exactly one), `brew list --versions tiles`;
   - `shasum -a 256 /opt/homebrew/opt/tiles/bin/tiles`. The bottle's binary should equal A1's; if it differs, log both.
   - Then the check, in a clean shell with the stand-in as the one coding tool: `mkdir -p $G/b46/homeB/agent && cp $G/b46/rig/inline.py $G/b46/homeB/agent/codex && chmod 755 $G/b46/homeB/agent/codex`, then `env -i HOME=$G/b46/homeB PATH=$G/b46/homeB/agent:/opt/homebrew/bin:/usr/bin:/bin TERM=xterm-256color TERM_PROGRAM="$TERM_PROGRAM" TILES_UPDATE_CHECK=off bash --noprofile --norc -c 'tiles check 2>&1 | tee '$G'/b46/out/HB/check.txt; echo "check exit ${PIPESTATUS[0]}"; tiles doctor'`.
6. **Fresh install:** `brew uninstall tiles`, then `brew install tileshq/tap/tiles 2>&1 | tee $G/b46/out/HB/install-rc.txt`, then `tiles --version` again.
7. **Leave it as found:** `brew uninstall tiles`. If `TAPPED_BEFORE=no`, also `brew untap tileshq/tap`. Log `brew list --formula --versions tiles` (none) and `ls -l /opt/homebrew/bin/tiles` (gone).
- **HB PASS:**
  - 0.3.3 pours from its bottle;
  - the tap's head is `tiles 0.4.0`;
  - `brew upgrade` pours the 0.4.0 bottle (no build from source);
  - `tiles --version` = `tiles 0.4.0`, one `tiles` on that PATH, and `tiles check` prints the **check lines** (with `pass codex: $G/b46/homeB/agent/codex`); its exit is logged, not asserted;
  - the fresh install pours the bottle too;
  - Homebrew is left as found.
- **FAIL:** a build from source, a failed pour, a wrong version, two `tiles` on PATH, or a check that misses the check lines.

## Routes B and C

- **Route B** (the message says `Route B, tag v0.4.0-rc.<n>`): the release is a prerelease, so `releases/latest` still points at v0.3.3.
  - A1 installs with the tag named: `curl -fsSL https://github.com/tileshq/tiles/releases/download/$TAG/install.sh | sh -s $TAG`. It expects `tiles 0.4.0-rc.<n>`.
  - A3 is **NOT RUN**: v0.3.3's `tiles update` takes only `vX.Y.Z` tags and reads `latest`.
  - HB is **NOT RUN**: a prerelease never moves the tap.
  - P1, F, CS and PK run as written, with the rc tag in the file names.
- **Route C** (the message says `Route C, freeze <sha>`): no release exists on 29 Dec.
  - A1, A3, PK and HB are **NOT RUN**.
  - P1, F and CS run on a plain build of the freeze sha: `( cd $G/b46/src && env -u TILES_DESIGN_PACK TILES_VERSION=0.4.0 RUSTFLAGS="$(sh scripts/release-rustflags.sh)" CARGO_TARGET_DIR=$G/b46/target cargo build --release --locked -p tiles-cli )`, then `T=$G/b46/target/release/tiles`. Log the build's wall time and exit code.
  - Every line then says **plain build**, and `--licence` reads `Design assets (built from source)`. That is expected on C and is not a FAIL; fm-vps judges plain colours instead of A4.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b46/out`, `$G/b46/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b46-<job>` as soon as that job ends**, through the push guard. Each job's `results.txt` holds:
- step 0's lines: the route line, `REL`, the release's asset list and the "271 in RC" line; the RC binary's `--version`, `--licence`, sha256, `file`, `xattr` and `codesign` lines;
- the lib's sha and lib.sh's sha256 (when used); every rig file's sha256;
- each terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the doctor lines; every window size asked and given (`tput cols`, `tput lines`);
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** delete `$G/b46/bin`, `$G/b46/dl` and any build folder; `git worktree remove $G/b46/src`; log `du -sh $G/b46`. After a failed push, keep `out`, `ws` and the stills. Close all you opened, by pid. Last line: `B46 DONE`, with each job's verdict and Grok's weekly %.
