# GROK-B53: #413's Mac rows at bb49a50b (the pane in nightly builds, its openers and the key list), then Rex RD and RO-narrow again, VM-A, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-A only** (VM-B runs GROK-B54); close every window first. No sign-in to any coding tool or app; OpenCode runs only on its free model (RO only); never type a password. This brief and its rig files come from branch `scratch/grok-b53-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job (in this order) | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `BM1` | `scratch/grok-b53-BM1` | #413 B-M1: help, both release checks each way, `tools/list`, `pane x`, both builds | 413 nightly and stable release builds | none (the driver shell) |
| `BM7` | `scratch/grok-b53-BM7` | #413 B-M7: the key list at full window, 30 columns and 8 rows | 413 nightly | Ghostty |
| `BM7r` | `scratch/grok-b53-BM7r` | #413 B-M7r (1x half): no card left under the keys; cards back in place after `x` | 413 nightly | Ghostty |
| `BM9` | `scratch/grok-b53-BM9` | #413 B-M9: the `Leave` arm with two splits | 413 nightly | Ghostty |
| `BM2` | `scratch/grok-b53-BM2` | #413 B-M2: `pane_open` splits Ghostty (stand-in S3 under `tiles run codex`) | 413 nightly | Ghostty |
| `I0` | `scratch/grok-b53-I0` | iTerm2's presets (B51's I0), the step 0 of every iTerm2 job | RC v0.4.0 | iTerm2 |
| `BM7i` | `scratch/grok-b53-BM7i` | #413 B-M7i: B-M7's full-window part in iTerm2 | 413 nightly | iTerm2 |
| `BM5` | `scratch/grok-b53-BM5` | #413 B-M5: `pane_open` splits iTerm2 | 413 nightly | iTerm2 |
| `RD` | `scratch/grok-b53-RD` | Rex: install without quarantine, a shell tab by keyboard, doctor and check (B51's RD) | RC v0.4.0 | Rex |
| `BM4` | `scratch/grok-b53-BM4` | #413 B-M4: Rex gets the command, no split, `rex` never run; the command by hand draws the cards | 413 nightly | Rex |
| `RO` (last) | `scratch/grok-b53-RO` | R-T4 #182: the narrow card at 35 rows by 52 columns, sidebar closed, split (B51's RO-narrow) | RC v0.4.0 | Rex |

#413 is https://github.com/tileshq/tiles/pull/413 at `bb49a50b23942a426a9aa747604bac55009f4093`. Not here (they need a person's Mac or another machine): B-M6 (WezTerm), B-M9k (kitty 0.42+), B-M3 and B-M8 (kitty on Linux), B-M7r's Retina half.

**Time box:** about 100 minutes. If the batch's wall time has passed 120 minutes when RO would start, RO is `NOT RUN: time` (it goes to the next batch).

## Files (from `scratch/grok-b53-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b53/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b52's) |
| `b53/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` (b51's and b52's copy) |
| `b53/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers: `pad`, `repad`, `settled`, `menus`, `menukey`, `press`, the fixed `rexready`, `itermprep`, `itermback` |
| `b53/rig/iterm.json` | `d1ac7e05ddfc6dee95d4dbfa9b8388e47668bf6d93345b71d5c558427601bb72` | iTerm2 dynamic profile `GROK-B51`, Guid `grok-b51` (B51's; locale en_US.UTF-8) |
| `b53/rig/s3.py` | `ab5a9643a5897701a7d3a757fbd83c5cfd2a806b8780401c67001b52f5586941` | stand-in S3 (b26's, used by b27 and b36): a Python agent that runs `$T mcp`, calls `chart` with `$CARD_JSON`, prints the block, then reads keys: `o` = `pane_open`, `s` = `pane_state`, `q` = quit; it logs to `$W/s3-log.txt` |

Copy them to `$G/b53/rig/` and check them. A mismatch stops the job that uses the file. `guard.sh` goes to `$G/b53/guard.sh` too (see the push guard).

## What is new here (read this first)

- **The build under test is a release build.** #413 puts `tiles pane` in builds made with `--features nightly` and keeps it out of the stable release build. A debug or `--profile pane` build proves nothing here. Both builds use the release flags (`scripts/release-rustflags.sh`) and `TILES_VERSION=0.4.1-nightly.20270103.1`. The nightly binary is `$G/b53/bin/413n/tiles`, the stable one `$G/b53/bin/413s/tiles`; each file is named exactly `tiles` (`pane_open` finds its terminal only through a `tiles run` whose binary is named `tiles`).
- **A bare `tiles pane` takes its scale from `TILES_SCALE` only** (default 2): every row script exports `TILES_SCALE=1`, as these VMs are 1x. `pane_open` passes it on to the pane it starts.
- **No `exec` of tiles anywhere** (a window whose script hands its shell over to tiles closes on `q`, and its stills then show the desktop). A `tiles run` row runs `$T run codex` and then `echo "tiles run exit $?"` and `exec /bin/bash --noprofile --norc -i`; a pane row ends `sleep 600`.
- **Rex** (B51's RD and RO went VOID on the other VM because Gatekeeper's Open did not take): Rex is installed or reinstalled with `brew install --cask --no-quarantine rex-app` (see RD). On this VM, B52's RK opened Rex with no Gatekeeper sheet. RO goes to the split first (Rex keeps a window wider than 510 pt), with the sidebar closed.
- **iTerm2:** B51's presets (I0), proven on the other VM. Never touch iTerm2's Python API.
- **The frame helpers:** `vis` once per job, and `fits <pid> <tag>` after every window opens or changes size. `OVER THE SCREEN` makes that run VOID (rig), never FAIL.

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729. At 1x a point is a pixel.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols it gives | Rows and cols the check needs |
|---|---|---|---|---|---|---|
| BM7-full, BM7r, BM9, BM2 | Ghostty, default (cell 8x17) | 150x39 | 150 x 8 + 4 = 1204 by 39 x 17 + 36 = 699, at 0,30 | x 0 + 1204 = 1204 <= 1280; y 30 + 699 = 729 <= 729 | 39 x 150 | BM7, BM7r: the whole dashboard page in view is not needed; BM9 and BM2: two splits of about 75 columns each |
| BM7-30 | Ghostty, default | 30x39 | 30 x 8 + 4 = 244 by 699 | x 244 <= 1280; y 729 <= 729 | 39 x 30 | exactly 30 columns (give or take 2) |
| BM7-8 | Ghostty, default | 150x8 | 1204 by 8 x 17 + 36 = 172 | x 1204 <= 1280; y 30 + 172 = 202 <= 729 | 8 x 150 | exactly 8 rows |
| BM7i, BM5 | iTerm2, its default font (cell about 7x17) | `place $PI 1000 690` | 1000 x 690 at 0,30 | x 0 + 1000 = 1000 <= 1280; y 30 + 690 = 720 <= 729 | about 38 x 137 (`stty size` logs it) | at least 30 rows |
| RD, BM4 | Rex, default (column 7 pt) | Rex's own first window | 868 x 559 at 206,100 (B49R) | x 206 + 868 = 1074 <= 1280; y 100 + 559 = 659 <= 729 (if not inside: `place $PX 867 558`) | about 32 x 118 | none (RD); BM4: two splits, any size |
| RO, split | Rex, Cmd+0 then three font steps up (column 9 pt, row about 19.9 pt, b18), sidebar closed | `place $PX 1000 698` | 1000 x 698 at 0,30 | x 1000 <= 1280; y 30 + 698 = 728 <= 729 | each pane about 35 x 52: (1000 - 41) / 9 = 106 columns, halved | exactly 35 x 52 in the pane the card runs in |
| RO, no split | as above | `place $PX 510 698` | 510 x 698 at 0,30 | x 510 <= 1280; y 728 <= 729 | 35 x 52 (b18) | exactly 35 x 52 |
| RO, split, sidebar open | as above, sidebar still open (about 240 pt) | `place $PX 1240 698` | 1240 x 698 at 0,30 | x 1240 <= 1280; y 728 <= 729 | each pane about 35 x 53 | exactly 35 x 52 |

## Step 0: heads, release, screen, auth, Grok %

- **VM:** log that this is VM-A and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/413/head`. Build the pinned sha `bb49a50b23942a426a9aa747604bac55009f4093` even if the PR head has moved, and log the new sha next to it; every 413 result line then says `at bb49a50b, PR head now <new sha8>`.
- **Release (route A, `TAG=v0.4.0`):** `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'`; log it. Needed: `isPrerelease` false and the assets `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`, `tiles-$TAG-aarch64-apple-darwin.tar.gz`. No release: I0, RD and RO are NOT RUN (I0's doctor then uses the 413 nightly binary instead; say so); the 413 jobs go on.
- **Screen:** `vis` (expected `screen 1280x800, visible frame 1280x699 at 0,30`); log `sysctl -n hw.ncpu hw.memsize` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b53-token-check` through the guard and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b52-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`, `…/Rex.app/Contents/MacOS/Rex`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b53/rig/guard.sh` to `$G/b53/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b53/guard.sh <clone> $G/b53/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Builds:** the 413 jobs run `$G/b53/bin/413n/tiles` (nightly) and, in BM1 only, `$G/b53/bin/413s/tiles` (stable); every line of theirs says **413 release build, nightly** (or **stable**). I0, RD and RO run the release's own `tiles` (route A); every line of theirs says **RC v0.4.0 release binary**.
- **Folders** (`G` = the VM user's real home): downloads `$G/b53/dl`; the RC binary `$G/b53/bin/rc/tiles`; the PR tree `$G/b53/src/bb49a50b`; one build folder `$G/b53/target`; work folders `$G/b53/ws/<run>`; `HOME=$G/b53/home` (made empty once, before the first job, shared by all jobs); output `$G/b53/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b53; JOB=<job>; . $G/b53/rig/rc1.sh; . $G/b53/rig/b51.sh`. `rc1.sh` sets `O=$G/b53/out/<job>` and builds its Swift helpers into `$G/b53/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, `cardwait`, `ocfree`, and `b51.sh`'s `menus`, `menukey`, `press`, `rexready`, `itermprep`, `itermback`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`, nor any older `rexready`. Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  s3up(){ local i; for i in $(seq 60); do [ -s "$1/card-id.txt" ] && { log "S3 card $(cat "$1/card-id.txt") after $i s"; return 0; }; sleep 1; done; log "S3 printed no card in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (`defaults read /Applications/Ghostty.app/Contents/Info CFBundleShortVersionString`; 1.4.0 expected).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `typ "?"` types `?`; `kc 53` Escape; `chord d "command down"` Cmd+D; `chord "[" "command down"` Cmd+[; `chord t "command down"` Cmd+T; `chord c "control down"` Ctrl+C. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`: Rex comes to the front with `open -a /Applications/Rex.app`, iTerm2 with `open -a /Applications/iTerm.app`. (Tiles' own `pane_open` sends Apple events to the terminal: that is the product under test, not the driver.)
- **Pointer** with `$G/b53/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, iTerm2 from iterm2.com or Rex, only when the dialog names that app ("“<App>” is an app downloaded from the Internet. Are you sure you want to open it?"); log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. It does not make a run VOID by itself. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step, after `rm -rf $G/b53/ws/<run>` (keep the first try's stills and trace under `try1-` names).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Don't Allow** on iTerm2's local-network prompt and on Rex's microphone prompt.
- **iTerm2, only if a preset did not hold** (each within 10 s of seeing it, with a still before and after, logged as "preset did not hold: <sheet>"): the locale sheet's **OK** with English (United States), UTF-8 chosen in its list; **No** on "See Tips of the Day?"; **Don't Check** on "Check for updates automatically?". Any other iTerm2 sheet or alert, "Enable Python API?" included: no click (see I0).
- **Rex:** keys only, through `rexready`, `menus` and `press`. Never a click on Rex's onboarding, its sidebar or its buttons. Rex stays signed out: any sign-in screen: no click, every Rex job VOID.
- **No Automation Allow, ever.** A prompt "“<app>” wants access to control “<app>”" (`pane_open` sends Apple events to the terminal): still `<run>-automation`, its full text and the seconds since `o`, no click, that run is VOID (rig). B26, B27 and B36 saw none: the events go from inside the terminal app to itself.
- **In our own windows:** the hovers and clicks each step names (on a card, a bar or the other split's text area), and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build (once, before the first job)

**The 413 release builds**, in your existing clone of the repo (full fetch, never `--depth`):

```
H=bb49a50b23942a426a9aa747604bac55009f4093
git fetch origin "+refs/pull/413/head:refs/remotes/origin/pr/413"
git cat-file -e "$H^{commit}" || git fetch origin "$H"
git worktree add --detach $G/b53/src/bb49a50b $H
mkdir -p $G/b53/bin/413n $G/b53/bin/413s $G/b53/out/build
cd $G/b53/src/bb49a50b
RF="$(sh scripts/release-rustflags.sh)"
time env -u TILES_DESIGN_PACK TILES_VERSION=0.4.1-nightly.20270103.1 RUSTFLAGS="$RF" CARGO_TARGET_DIR=$G/b53/target \
  cargo build --release --locked -p tiles-cli --features nightly 2>&1 | tail -3; echo "nightly build exit ${PIPESTATUS[0]}"
cp $G/b53/target/release/tiles $G/b53/bin/413n/tiles
time env -u TILES_DESIGN_PACK TILES_VERSION=0.4.1-nightly.20270103.1 RUSTFLAGS="$RF" CARGO_TARGET_DIR=$G/b53/target \
  cargo build --release --locked -p tiles-cli 2>&1 | tail -3; echo "stable build exit ${PIPESTATUS[0]}"
cp $G/b53/target/release/tiles $G/b53/bin/413s/tiles
```

Log `git -C $G/b53/src/bb49a50b rev-parse HEAD`, each build's wall time and exit code, each binary's `--version` (both `tiles 0.4.1-nightly.20270103.1`), `shasum -a 256` and `file`. The two binaries must differ (sha256); if they are the same, `touch crates/tiles-cli/src/main.rs`, build the stable one again and log both. A build that fails: every job using that binary is **NOT RUN** (paste the last 30 lines of the error into `results.txt`); the RC jobs go on.

**The RC binary** (route A), for I0, RD and RO:

```
mkdir -p $G/b53/dl $G/b53/bin/rc $G/b53/home
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b53/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b53/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b53/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b53/bin/rc \
  TILES_ARCHIVE=$G/b53/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b53/dl/SHA256SUMS \
  sh $G/b53/dl/install.sh 2>&1 | tee $G/b53/out/install.txt
```

Log `$G/b53/bin/rc/tiles --version` (`tiles 0.4.0`), line 2 of `--licence` (`Design pack 3: …`), its `shasum -a 256`, `file` (`Mach-O 64-bit executable arm64`), `xattr -l` (no quarantine), `codesign -dv … 2>&1 | head -5`.

## Row scripts

Every window's row script, `$G/b53/<run>.sh`, starts with these lines, with `<run>`, `<job>` and the binary filled in (`<bin>` = `$G/b53/bin/413n/tiles` for the 413 jobs, `$G/b53/bin/rc/tiles` for I0, RD and RO; `S=$G/b53/src/bb49a50b` for all):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b53/ws/<run>; R=$G/b53/rig; O=$G/b53/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b53/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> S=$G/b53/src/bb49a50b W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/<run>-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

Make each executable (`chmod 755`): Ghostty's `-e` runs the file itself; in iTerm2 and Rex type `bash $G/b53/<run>.sh`. Then:

- **A pane row's lines** (BM7, BM7r, BM9, BM7i):
  ```
  $T pane $S/fixtures/pane/dashboard.json --trace $O/<run>-trace.txt
  echo "pane exit $?" | tee $W/exit.txt
  sleep 600
  ```
  (iTerm2: end with `exec /bin/bash --noprofile --norc -i` in place of `sleep 600`.)
- **An S3 row's lines** (BM2, BM5, BM4):
  ```
  export CARD_JSON=$S/fixtures/pane/dashboard.json TILES_TRACE=$O/<run>-trace.txt
  cp $R/s3.py $W/bin/codex && chmod 755 $W/bin/codex
  $T run codex
  echo "tiles run exit $?" | tee $W/status.txt
  exec /bin/bash --noprofile --norc -i
  ```
  S3 prints its block and the line `after the block (card <id>): o = pane_open, s = pane_state, q = quit`, and writes `$W/card-id.txt`; each answer goes to `$W/s3-log.txt` (`tool=`, `elapsed_s=`, `answer=`), each `pane_state` answer also to `$W/state-<n>.txt`, the keys it read to `$W/cache/typed.txt`.

**The pane's trace** (`--trace`) has one line per event, `<ms> <event> <fields>`: `start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`, `size waited_ms=<w> rows=<r> cols=<c>`, `winch size=<rows>x<cols>`, `begin update=<n> kind=<…>`, `write update=<n> kind=<kind> bytes=<b> cards=<k>`. **Every Ghostty pane run** must show `start terminal=ghostty pixels=yes cell=8x17 scale=1` (`cell=8x16` is also fine; log which); iTerm2's `terminal=iterm2` with its own cell; anything else (`scale=2` included) makes that run **VOID (rig)**.

## Opening a Ghostty window (BM7, BM7r, BM9, BM2)

```
$G/b53/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> -e $G/b53/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

- `$O/<run>-size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise VOID (size), with a still.
- `P` empty: `prompts_now <run>-open`; after any allowed click, `newpid` again (the `snap` file still holds). Still empty after 10 s: VOID.
- Before typing or pointing, check `frontpid` is `$P`; if not, click once on the window's title bar, move the pointer back to the menu bar, check again. Two misses: VOID.
- Stills with `still <run>-<step> $P`; close with `stopapp $P` once its stills are taken.
- **Finding a bar:** in the first still of a run, find the card with horizontal or vertical bars (`dashboard.json` has a bar chart card, "Germany leads revenue by region", Germany's bar the longest) and pick the middle of one bar. Log the point in still pixels and screen points. A hover there must bring a tooltip or a `click to …` offer on the status line (the pane's last row) within 1 s; if not, move to the bar's middle once more (log it); still nothing: that run is VOID (rig).

## Job BM1: both builds, no window (#413 B-M1)

In the driver shell, with `unset TMUX TMUX_PANE`; `N=$G/b53/bin/413n/tiles; ST=$G/b53/bin/413s/tiles; SRC=$G/b53/src/bb49a50b; cd $SRC`. Every command's output and exit code goes to `$O/BM1-<step>.txt` and into `results.txt`.

1. **Help:** `$N --help > $O/BM1-help-n.txt; $ST --help > $O/BM1-help-s.txt`. Log `grep -n -w pane` of each and the `Cards` section of the nightly one (the lines from `Cards` to the next blank line).
2. **The release checks, each way:**
   ```
   python3 scripts/check-release-binary.py $N --forbid "$SRC" --forbid "$G" --nightly; echo "n --nightly exit $?"
   python3 scripts/check-release-binary.py $N --forbid "$SRC" --forbid "$G"; echo "n plain exit $?"
   python3 scripts/check-release-binary.py $ST --forbid "$SRC" --forbid "$G"; echo "s plain exit $?"
   python3 scripts/check-release-binary.py $ST --forbid "$SRC" --forbid "$G" --nightly; echo "s --nightly exit $?"
   ```
   (stdout and stderr both, `2>&1`, whole into the step file.)
3. **`tools/list`** from each:
   ```
   for b in $N $ST; do printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | env HOME=$G/b53/home TILES_UPDATE_CHECK=off $b mcp | python3 -c 'import json,sys; print(" ".join(t["name"] for t in json.loads(sys.stdin.readline())["result"]["tools"]))'; done
   ```
4. **`pane x`:** `( cd $G/b53/home && env HOME=$G/b53/home TILES_UPDATE_CHECK=off $ST pane x; echo "s pane x exit $?" ) 2>&1` and the same with `$N` (`n pane x exit …`).
- **PASS, nightly:** the help lists `tiles pane          show a card as an interactive dashboard` under "Cards", after `tiles save`; the check with `--nightly` exits 0 and ends `; the pane is in it.`, and without it exits non-zero with `4 leaks`; `tools/list` names `pane_open` and `pane_state` (with `chart` and `theme`); `pane x` exits 1 with `tiles pane: cannot open x: …`.
- **PASS, stable:** no word `pane` in the help; the plain check exits 0 and ends `no source path and no readable form, token or colour.`; the `--nightly` one exits non-zero naming 4 missing (`nightly command … is missing from the binary`, then `a nightly build must carry the pane`); `tools/list` is exactly `chart theme`; `pane x` exits 2 as an unknown command.
- **BM1 PASS** = both PASS lines hold.

## Job BM7: the key list at full window, 30 columns and 8 rows, in Ghostty (#413 B-M7)

Three runs, each its own Ghostty window, each the pane row (`<job>` = `BM7`, nightly).

**`BM7-full` at 150x39:**
1. `paneup $O/BM7-full-trace.txt`; wait 2 s. Still `BM7-full-1-cards`. Log the status line; its right end must read `?  keys   q  close`.
2. Point at a bar (above); wait 1 s; still `BM7-full-2-tooltip` (a tooltip up). Press `?` (`typ "?"`); wait 1 s; still `BM7-full-3-keys`.
3. Move the pointer to another point on the page and click once there (`c`); wait 1 s; still `BM7-full-4-moved`.
4. Press `s`; wait 1 s; still `BM7-full-5-s`.
5. Press `?`; wait 1 s; still `BM7-full-6-keys`; press `q`; wait 1 s; still `BM7-full-7-q`. `$W/exit.txt` must not exist yet.
6. Press `q`; wait 2 s; log `exit.txt`; still `BM7-full-8-quit`. Close by pid.
- **PASS:** `-3-keys`: the cards and the tooltip are gone; `Keys` on the second row and 11 key lines on the page colour, keys as key caps in one column; the last row reads `press any key to go back to the cards`. `-4-moved` is the same as `-3-keys` (moving and clicking change nothing). `-5-s`: the cards are back with nothing sorted (as `-1-cards`). `-7-q`: the keys are closed and the cards show (the first `q` did not quit); `exit.txt` reads `pane exit 0` only after the second `q`.

**`BM7-30` at 30x39** (the pointer stays on the menu bar): `paneup`; wait 2 s; still `BM7-30-1-cards` (log the status line: it has no `?`). Press `?`; wait 1 s; still `BM7-30-2-keys`. Press `x`; wait 1 s; press `q`. Close by pid.
- **PASS:** the narrow status line has no `?`; in `-2-keys` lines are cut with `…` at the edge, nothing wraps, and the last row reads `any key goes back`.

**`BM7-8` at 150x8** (pointer on the menu bar): the same steps, stills `BM7-8-1-cards`, `BM7-8-2-keys`.
- **PASS:** in `-2-keys` there is no title, 7 key lines from the first row, and the status line on the last row; `-1-cards`'s status line has no `?` if it is narrow (log it either way).
- **BM7 PASS** = the three runs PASS. Log each status line as text.

## Job BM7r: nothing left under the keys at 1x (#413 B-M7r, the 1x half)

`BM7r` at 150x39, the pointer on the menu bar the whole run. `paneup`; wait 2 s; still `BM7r-1-cards`. Press `?`; wait 1 s; still `BM7r-2-keys`. Press `x`; wait 1 s; still `BM7r-3-back`. Press `q`; close by pid. Log the trace's `write` lines after the `?` and after the `x`.
- **PASS:** in `-2-keys` the key caps and text sit on whole cells with no picture left: no part of a card or tooltip shows under the keys. In `-3-back` every card is drawn whole at the same place and size as in `-1-cards`.
- **FAIL:** any card fragment under the keys, or a card at another place or scale after `x`.

## Job BM9: the `Leave` arm with two splits, in Ghostty (#413 B-M9)

`BM9` at 150x39 (the pane row).
1. `paneup`; wait 2 s. `chord d "command down"` (Ghostty's new split to the right; the new split has a shell and the keyboard). Wait 2 s. `chord "[" "command down"` (back to the previous split, the pane, by keyboard). Wait 2 s. Still `BM9-1-split`. Log the trace's last `winch` (about `39x75`).
2. Point at a bar in the pane (left split); wait 1 s; still `BM9-2-tooltip`. Press `?`; wait 1 s; still `BM9-3-keys`.
3. **Away:** click once on a text cell of the right split (the shell); do not move the pointer after that. Wait 1 s; still `BM9-4-away`.
4. **Back by keyboard only:** `chord "[" "command down"`; wait 1 s; still `BM9-5-back`. Press `x`; wait 1 s; still `BM9-6-x`. Press `s`; wait 1 s; still `BM9-7-s`.
5. **Pointer back:** move the pointer to the same bar as in step 2; wait 1 s; still `BM9-8-pointer-back`.
6. Press `q`. Log every trace line from step 2 on. Close by pid.
- **PASS:** `-4-away` shows the keys unchanged by the click away (the right split's shell is dimmed or not, Ghostty's own look). `-6-x`: the cards are back with no tooltip. `-7-s`: still no tooltip on the bar the pointer was on. `-8-pointer-back`: a tooltip on that bar.
- **FAIL:** the keys change at the click away; a tooltip in `-6-x` or `-7-s`; none in `-8-pointer-back`.

## Job BM2: `pane_open` splits Ghostty (#413 B-M2)

`BM2` at 150x39, the S3 row (nightly binary).
1. `s3up $G/b53/ws/BM2`; still `BM2-1-card`. Log the `ps -axo pid,ppid,tty,comm` rows of our tiles and Python processes (the wrapper's `comm` ends `/413n/tiles` on Ghostty's tty; S3 is on an inner tty).
2. Check `frontpid` is `$P`, then type `o`. Wait until `s3-log.txt` has its second `answer=` line (up to 30 s; log the seconds). Still `BM2-2-split` at once and `whole BM2-2w-front`. Log `frontpid`, the answer line whole, and the new `tiles` row in `ps` (the pane's; its tty).
3. Point at a bar in the right split (the pane); wait 1 s; still `BM2-3-hover`. Click it; wait 1 s; still `BM2-4-click`.
4. Press `q` (the click gave the pane the keyboard); wait 2 s; still `BM2-5-after-q`. Log `ps` (no pane row left).
5. Press `q` once more (S3 quits); wait 3 s; log `status.txt`. Close by pid.
- **PASS:** one split opens on the right, page colour then the cards (`-2-split`); the answer is `The pane is open on card <id>, in a split to the right in Ghostty.` with the S3 card's id; `-3-hover` has a tooltip and `-4-click` a focus (the bar in the accent colour, or the status line naming it); after `q` the split is gone and no dead split is left (`-5-after-q` shows S3's side alone, the full width); Ghostty is not raised with another app in front (`-2w-front`: our window in front, `frontpid` = `$P`).
- **FAIL:** no split, a split on the wrong side, a new window or tab, a refusal ("could not split"), a dead split after `q`.

## Job I0: iTerm2's presets, proved on this VM (step 0 for every iTerm2 job)

As B51's I0, with `b53` paths:
1. **iTerm2:** if `/Applications/iTerm.app` is missing, `brew install --cask iterm2`. Log its version (`defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString`). `snap iterm-pre`: a row with `iTerm.app/Contents/MacOS/iTerm2` already there is not yours: log it, leave it, and write `I0, BM7i, BM5 NOT RUN: an iTerm2 not started by this batch is running`.
2. **Presets:** `itermprep`. Log every line it prints. Expected: `Default Bookmark Guid = grok-b51`, `NoSyncTipsDisabled = 1`, `NoSyncPermissionToShowTip = 0`, `SUEnableAutomaticChecks = 0`, `SUAutomaticallyUpdate = 0`, `SUHasLaunchedBefore = 1`, `OpenNoWindowsAtStartup = 1`, and the profile's `"Guid": "grok-b51"`.
3. **Open:** `$G/b53/h/m m 640 5`. `snap iterm; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2); psrow $PI`. If `open` refuses `--env`, log its message and open without it. `prompts_now I0-open`; whole still `I0-1-open` (no iTerm2 window is expected).
4. **A window:** check `frontpid` is `$PI` (else `open -a /Applications/iTerm.app` once, and check again), then `chord n "command down"`. Wait 3 s. `place $PI 1000 690`. Whole still `I0-2-window`.
5. Type with `ty`: `bash $G/b53/I0-doctor.sh` = the row header (`<run>` = `I0`, `<job>` = `I0`, RC binary), then `echo "LANG=$LANG LC_ALL=$LC_ALL ITERM_PROFILE=$ITERM_PROFILE TERM_PROGRAM=$TERM_PROGRAM" | tee $O/I0-locale.txt; stty size | tee $O/I0-stty.txt; $T doctor | tee $O/doctor.txt; $T check; echo "check exit $?"`, ending `exec /bin/bash --noprofile --norc -i`. Wait 5 s. Still `I0-3-doctor $PI`.
6. **Wait for a late sheet:** 40 s from step 3's `open` in all, `prompts_now I0-late`, whole still `I0-4-late`.
7. `stopapp $PI`. Leave the presets in place for BM7i and BM5.
- **Presets PASS:** no sheet, alert or dialog in `I0-1-open` to `I0-4-late`; `I0-locale.txt` reads `LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 ITERM_PROFILE=GROK-B51 TERM_PROGRAM=iTerm.app`; the doctor says `terminal: iterm2` and route `kitty-placeholders`. Log the doctor's terminal, route, cell and scale lines, `stty size` and `check exit`.
- **A sheet anyway:** the allowed clicks above, each within 10 s, logged "preset did not hold: <sheet>"; then the presets step is FAIL (rig), and the iTerm2 jobs still run, each answering the same sheets the same way.
- **"Enable Python API?":** no click. Still `I0-python-api`, log its full text and when it came, `stopapp $PI`. Open once more (step 3 on). If it comes again: BM7i and BM5 are VOID (rig); run `itermback` now and go to RD.
- Doctor `text`, or "inside tmux": BM7i and BM5 are VOID (rig).

**Each iTerm2 job's window:** `snap <run>; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid <run> iTerm.app/Contents/MacOS/iTerm2)`, `chord n "command down"`, wait 3 s, `place $PI 1000 690`, `fits $PI <run>`, then type `bash $G/b53/<run>.sh` with `ty`. `stty size` is in `$O/<run>-size.txt`: fewer than 30 rows: Cmd+- once and a fresh window; still fewer: VOID (size). `stopapp $PI` at the end of the run.

## Job BM7i: B-M7's full-window part in iTerm2 (#413 B-M7i)

`BM7i` (the pane row, iTerm2's ending): B-M7's `BM7-full` steps 1-6, stills `BM7i-1-cards` to `BM7i-8-quit`. The trace's `start` line must say `terminal=iterm2`.
- **PASS:** as `BM7-full`.

## Job BM5: `pane_open` splits iTerm2 (#413 B-M5)

`BM5` (the S3 row) in iTerm2: BM2's steps 1-5, stills `BM5-1-card` to `BM5-5-after-q` and `whole BM5-2w-front`. Before `o`, check `frontpid` is `$PI`.
- **PASS:** as BM2, with the answer `The pane is open on card <id>, in a split to the right in iTerm2.` and the split to the right **in the same tab**.
- **VOID (rig):** an Automation prompt for iTerm (no click, see the allowed list).
- **FAIL:** a new tab or window, no split, a refusal.
- **After BM5** (with no iTerm2 of ours left running): `itermback`, and log its lines.

## Job RD: Rex installed without quarantine, a shell tab by keyboard, doctor and check

1. **Install:**
   - Rex missing: `brew install --cask --no-quarantine rex-app 2>&1 | tail -5`.
   - Rex there: log `xattr -p com.apple.quarantine /Applications/Rex.app 2>&1`. If it prints a value (quarantined), `brew reinstall --cask --no-quarantine rex-app 2>&1 | tail -5` and log `xattr -p …` again (expected `No such xattr`).
   - If brew refuses the flag (an "invalid option", "disabled" or "deprecated" line), log that line whole and go on with Rex as it is; Gatekeeper's Open is then allowed as above (twice on the same dialog). If Open does not take: RD, BM4 and RO are VOID (rig).
   - Log Rex's version (`defaults read /Applications/Rex.app/Contents/Info CFBundleShortVersionString`; B52 had 1.0.2) and how it was installed.
2. `$G/b53/h/m m 640 5`. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. Log the row. `prompts_now RD-open`. Gatekeeper Open for Rex and Don't Allow on its microphone prompt only. `vis`, `fits $PX RD`; if it is not inside the frame, `place $PX 867 558`. Whole still `RD-1-open`: log what Rex shows (B52: "Get Started with Rex", Continue, Skip for now; no click on it, ever).
3. **A shell tab:** `rexready $PX $G/b53/ws/rexready`. Log every line it prints and push its stills (`rexready-<try>.png`).
   - **PASS:** `rexready: a Rex shell tab ran the marker on try <n>; stty size <rows> <cols>`.
   - No shell tab after 2 tries: RD, BM4 and RO are VOID (rig): push the stills and say what each shows.
4. In that tab (`frontpid` is `$PX`), type `bash $G/b53/RD-doctor.sh` = the row header (`<run>` = `RD`, `<job>` = `RD`, RC binary), then `stty size; $T doctor | tee $O/doctor.txt; $T check; echo "check exit $?"`, ending `exec /bin/bash --noprofile --norc -i`. Wait 5 s. Still `RD-2-doctor $PX`. Log the terminal, route, cell and scale lines, `stty size` and `check exit`, and the check's FAIL lines if any.
- **RD PASS** = step 3 PASS, the doctor says `terminal: rex` and route `kitty-precut`, and `check exit 0`. A check FAIL that names only `coding tools` (none on PATH) is logged as `check: coding tools only` and does not fail RD; any other FAIL line does. `text` or "inside tmux": every Rex job is VOID (rig).
- Keep this Rex open for BM4 and RO.

## Job BM4: Rex gets the command, no split, `rex` never run (#413 B-M4)

1. A fresh tab (`chord t "command down"`, `frontpid` = `$PX` first). `snap BM4-pre`. Type `bash $G/b53/BM4.sh` (the S3 row, nightly binary). `s3up $G/b53/ws/BM4`; still `BM4-1-card $PX`.
2. Type `o`. Wait until `s3-log.txt` has its second `answer=` line (up to 30 s). Still `BM4-2-answer $PX`. `ps -axo pid,ppid,tty,comm > $O/ps-BM4-post.txt` and log every row whose `comm`'s last part is exactly `rex` (`awk '{n=$4; sub(".*/", "", n)} n == "rex"' $O/ps-BM4-post.txt`): there must be none.
3. **The command, by hand:** write it to a file and log it:
   ```
   python3 -c 'import re,sys; t=open(sys.argv[1]).read(); m=re.search(r"exactly as written:\n\n(.*?)\n\nOnce it runs", t, re.S); print(m.group(1) if m else "")' $G/b53/ws/BM4/s3-log.txt > $G/b53/ws/BM4/cmd.sh; cat $G/b53/ws/BM4/cmd.sh
   ```
   Empty: step 3 is VOID (the answer had no command; paste the answer). Otherwise `menus $PX $O/rex-menus.txt` and log `grep -i -E 'split|pane|new tab' $O/rex-menus.txt`. Press the split key whose item says right, vertical or side by side (`press`, `frontpid` = `$PX` first; log the menu line). Wait 2 s. In the new split (it has the keyboard), type `bash $G/b53/ws/BM4/cmd.sh`. Wait 8 s; still `BM4-3-pane $PX`.
4. Click the middle of one bar in the cards of that split (log the point); wait 1 s; still `BM4-4-click $PX`. Click once on a text row of S3's split (the one with `after the block`) so it has the keyboard, and type `s`. Wait 3 s; still `BM4-5-state $PX`. Log `state-1.txt` whole.
5. Type `q` in S3's split (S3 quits). Wait 3 s. In the pane's split press `q`. Log `status.txt`. Close the two splits' shells with `exit` (typed), not Rex.
- **PASS:** NO split opened by Tiles. The answer starts `Tiles could not split Rex: Tiles does not open a split in it by itself yet. Ask the user to open a split beside this one and run this command there, exactly as written:` then the command; no `rex` process; the command typed in our own Rex split draws the cards (`-3-pane`), and `state-1.txt` reads the click (the card's id and the bar picked).
- **FAIL:** Tiles opens a split or runs `rex`, another answer, or the command draws nothing; a `pane_state` with no pick.

## Job RO: #182's narrow card at 35 rows by 52 columns, in Rex (R-T4; B51's RO-narrow)

B49R's RO-line passed and is not run again. B49R's and B51's RO-narrow went VOID (size, then Gatekeeper). This time: the sidebar closed, the font steps checked by `stty size`, and **the split first**.

1. `( export HOME=$G/b53/home PATH=$G/.opencode/bin:$PATH; ocfree )`. `opencode missing on PATH` or no free model: RO is VOID (quota).
2. **Rex's menu keys:** `menus $PX $O/rex-menus.txt` (again, if BM4 did not leave it). Log the lines `grep -i -E 'sidebar|split|bigger|smaller|zoom|font|actual|reset|new tab' $O/rex-menus.txt` returns. Each key below is pressed with `press <key> <mods>` from those lines, with `frontpid` = `$PX` checked first, and logged with its menu line.
3. **Close the sidebar:** the line `menukey $O/rex-menus.txt 'sidebar'` gives. If its item reads like "Hide Sidebar" or "Toggle Sidebar", press its key, wait 1 s, `still RO-1-sidebar $PX`: the right-hand list ("Onboarding", the sessions) must be gone. If it reads "Show Sidebar", it is already closed: log it. No sidebar item, or no key for it: log that and go on with the sidebar open (the 1240 pt row of the table).
4. **Font:** in a fresh tab, type `stty size` and log it (the default font). Then Cmd+0 (or the menu's "Actual Size"/"Reset" key), and three steps up, 1 s apart, with the menu's "Bigger"/"Zoom In"/"Increase Font" key (`chord = "command down"` only if the menu gives none). A fresh tab, `stty size` again, still `RO-2-font $PX`: with the same window, fewer columns and rows than before means the steps took. The same numbers: try the menu's keys once more; still the same: RO VOID (rig), with both stills.
5. **The split:** `place $PX 1000 698` (sidebar open: `place $PX 1240 698`), wait 2 s, `fits $PX RO-split`, a fresh tab, then the menu's split key whose item says right, vertical or side by side (log the line; no such key: go to step 6). Wait 2 s. In the new pane (the one that has the keys), type `stty size > $G/b53/ws/RO-split-<n>.txt; cat $G/b53/ws/RO-split-<n>.txt`, and still `RO-3-split-<n> $PX`.
   - Not `35 52`: change the window's width by (52 - columns) x 18 pt (two panes share it), never over 1280, and its height by (35 - rows) x 20 pt, never over 698; `place` again (`fits`), wait 2 s, click nothing: the split stays; type the `stty size` line again in the same pane. Log each size asked, each `fits` line and what `stty size` printed. Up to 4 tries; `35 52`: go to step 7 in that pane.
6. **No split, or no `35 52` after 4 tries:** close that tab's split by typing `exit` in each of its panes, then `place $PX 510 698`, wait 2 s, `fits $PX RO-narrow`, a fresh tab, `stty size`. `35 52`: go to step 7 in that tab. Otherwise **RO-narrow VOID (size): it moves to the owner's line**. Log the last `stty size`, `get_geom $PX` and whether the sidebar was closed. Go to step 9.
7. **The run**, in the pane or tab with `35 52`: `$G/b53/RO.sh <run>` = the row header (`<job>` = `RO`, RC binary, `<run>` taken from `$1`: `W=$G/b53/ws/$1`), then `export TILES_TRACE=$O/$1-trace.txt; $T run opencode; echo "tiles run exit $?" | tee $W/status.txt; exec /bin/bash --noprofile --norc -i`. Type `bash $G/b53/RO.sh RO-narrow-<try>`. `$O/RO-narrow-<try>-size.txt` must read 52 and 35. Wait 25 s, still `RO-narrow-<try>-ready $PX`. Type exactly:
   `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
   - When the reply is finished, read `cols` and `rows` of each card from `$G/b53/ws/RO-narrow-<try>/cache/cards/<id>.json`. **The try counts only if a card is 16, 17 or 18 columns wide.** Otherwise Ctrl+C and try again (a new `<try>`, the same pane). Up to 3 tries; none counted is VOID (model). Log every try's card widths.
8. On the counted try, these stills (`$PX`): `RO-narrow-reply`; `RO-narrow-up` after PageUp (`kc 116`) and `RO-narrow-down` after PageDown (`kc 121`); `RO-narrow-redraw` after typing `ok` and Return, once idle; `RO-narrow-redraw2` after Escape once. Also crops of the card's right edge, about 12 columns either side, made from those stills with `sips` (`RO-narrow-reply-crop`, `RO-narrow-redraw-crop`; log the crop box).
   - **PASS:** none of those stills shows a token remnant (`5]`, `15]`, `]` or any `[tile:` text) beside the card. The card is whole on every row, and the reply text under it is intact.
   - **FAIL:** a remnant beside the card in any of them (name the still), a cut card, or overwritten text.
9. Ctrl+C, wait 3 s. `stopapp $PX`.
- **RO PASS** = step 8 PASS. Its stills are judged on fm-vps for the 35x52 card; the split's own divider is not a card edge.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b53/out`, `$G/b53/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b53-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b53/push/<job>` (never the build clone, never `$G/b53/out`): copy the job's files into it from `$G/b53/out/<job>` and `$G/b53/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, `status.txt`, `s3-log.txt`, `mcp-stderr.txt`, `state-*.txt`, `typed.txt`, `cmd.sh`, the doctor files, `rex-menus.txt`, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, release, screen); for a 413 job, the head built, `rev-parse`, each build's time and exit code, `--version` and sha256 of both binaries and **413 release build, nightly** (or stable); for an RC job, the RC binary's lines and **RC v0.4.0 release binary**;
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; I0's preset lines (in every iTerm2 job's results); the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, `stty size`, the trace's `start`, `size` and `winch` lines); Rex's menu lines used and every key pressed;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows, and the job's verdict; each status line as text; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. If `itermback` has not run yet and `itermprep` did, run it now (no iTerm2 of ours running) and log it. `git worktree remove --force $G/b53/src/bb49a50b`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b53-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b53`, then log `ls -d $G/b53` (it must say `No such file or directory`). After a failed push, delete only `$G/b53/target`, `$G/b53/bin` and `$G/b53/dl`, keep the rest and log `du -sh $G/b53`. Last line: `B53 DONE`, with the VM, each job's verdict and Grok's weekly %.
