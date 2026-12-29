# GROK-B54: #264's Mac rows at 46ce99ac (saved dashboards, asking first) and #425's 1x first-screen stills at 0c8a174c, VM-B, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-A runs GROK-B53); close every window first. No sign-in to any coding tool or app; no coding tool runs here; never type a password. This brief and its rig files come from branch `scratch/grok-b54-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job (in this order) | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `P4S` | `scratch/grok-b54-P4S` | #264 C-P4a, C-P4b, C-P4c, C-P4i: save a dashboard, by flag and by `w`, a pasted name, reopen by name and path, a folder named like a dashboard | 264 nightly release build | Ghostty |
| `P4Q` | `scratch/grok-b54-P4Q` | #264 C-P4e, C-P4f, C-P4j: plain refusals, asking first for a file Tiles did not save, a chart call with no terminal | 264 nightly | Ghostty |
| `P4K` | `scratch/grok-b54-P4K` | #264 C-P4k, C-P4l: the key list and `w`; which key a narrowing status line gives up | 264 nightly | Ghostty |
| `S425` | `scratch/grok-b54-S425` | #425: the seven-card page at 124x45 and 83x45 on the 1x screen | 425 plain build, `--profile pane` | Ghostty, non-native fullscreen |
| `I0` | `scratch/grok-b54-I0` | iTerm2's presets (B51's I0) | 264 nightly | iTerm2 |
| `P4D` (last) | `scratch/grok-b54-P4D` | #264 C-P4d: C-P4a and C-P4b in iTerm2 | 264 nightly | iTerm2 |

- #264 is https://github.com/tileshq/tiles/pull/264 at `46ce99ac51a124f0731dc77c71c56c691b75983a` (its base is #413's branch).
- #425 is https://github.com/tileshq/tiles/pull/425 at `0c8a174cfb869ad533a1cb44e77dc33cd160613f` (its base is #386's branch).
- Not here: #264's C-P4g and C-P4h (they fetch rows and need a real login on a person's Mac), and #425's Retina still (a person's Mac).

**Time box:** about 80 minutes.

## Files (from `scratch/grok-b54-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b54/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b53's) |
| `b54/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` (b51's and b52's copy) |
| `b54/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers: `pad`, `repad`, `settled`, `itermprep`, `itermback` and others |
| `b54/rig/iterm.json` | `d1ac7e05ddfc6dee95d4dbfa9b8388e47668bf6d93345b71d5c558427601bb72` | iTerm2 dynamic profile `GROK-B51`, Guid `grok-b51` (B51's; locale en_US.UTF-8) |
| `b54/rig/theirs.tiles` | `0d0c5351b102d4ade9760ffd717562c181e6260e4c1a32cd3e3f4fe9aeae80e7` | C-P4f's dashboard file that Tiles did not save on this machine (one card with a query) |
| `b54/rig/call.json` | `4ca6f3cff1e2135220cf77cca620d425e3f9d32ccbc36fe2ac69ef091afab81b` | C-P4j's chart call with one card that has a query (nothing is fetched in this batch) |

Copy them to `$G/b54/rig/` and check them. A mismatch stops the job that uses the file. `guard.sh` goes to `$G/b54/guard.sh` too (see the push guard).

## What is new here (read this first)

- **#264's build is a release build with `--features nightly`** (the build that ships `tiles pane`): `$G/b54/bin/264n/tiles`, named exactly `tiles`. #425's is a plain `--profile pane` build, as #386's S386 rows in B50R and B51: `$G/b54/bin/425/tiles`.
- **A bare `tiles pane` takes its scale from `TILES_SCALE` only** (default 2): every row script exports `TILES_SCALE=1`, as these VMs are 1x.
- **The #264 jobs share one project folder** `$G/b54/proj` (`P`), with `TILES_STATE_DIR=$P/.state`, so nothing is noted in this Mac's own state folder: C-P4a's `weekly.tiles` is used again by C-P4c, C-P4e and C-P4i. Their windows run an interactive shell in `$P`, and each row's commands are typed there with `ty`.
- **S425 uses B51's S386 method:** a Ghostty window here stops at 39 rows, so a 45-row grid needs non-native fullscreen with paddings (`pad`, `settled`, `repad`).
- **No `exec` of tiles anywhere**: a window's script ends in an interactive shell or `sleep 600`.
- **iTerm2:** B51's presets (I0), proven on this VM in B51. Never touch iTerm2's Python API.
- **The frame helpers:** `vis` once per job, and `fits <pid> <tag>` after every window opens or changes size. `OVER THE SCREEN` makes that run VOID (rig), never FAIL. A fullscreen window (S425) is the screen by design; check its geometry instead.

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729. At 1x a point is a pixel.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols it gives | Rows and cols the check needs |
|---|---|---|---|---|---|---|
| P4S, P4Q, P4K | Ghostty, default (cell 8x17) | 150x39 | 150 x 8 + 4 = 1204 by 39 x 17 + 36 = 699, at 0,30 | x 0 + 1204 = 1204 <= 1280; y 30 + 699 = 729 <= 729 | 39 x 150 | C-P4b: at least 110 columns; C-P4k: at least 30 rows |
| P4K's C-P4l steps | as above | `place $P <cols x 8 + 4> 699`, from 150 columns down to 58 in steps of 4 | 1204 down to 468 by 699, at 0,30 | x <= 1204 <= 1280; y 729 <= 729 | 39 x 150 down to 39 x 58 | about 77 and 67 columns pass by |
| S425-probe | Ghostty, default | 100x30 | 804 x 546 | x 804 <= 1280; y 30 + 546 = 576 <= 729 | 30 x 100 | none: it reads the cell |
| S425-124 | Ghostty non-native fullscreen, default | paddings x 144, y 17 | the screen, 1280x800 at 0,0; grid 124 x 8 = 992 by 45 x 17 = 765 | it is the screen: 992 + 2 x 144 = 1280, 765 + 2 x 17 = 799 <= 800 | 45 x 124 | exactly 45 x 124 |
| S425-83 | as S425-124 | paddings x 308, y 17 | the screen; grid 83 x 8 = 664 by 765 | 664 + 2 x 308 = 1280, 799 <= 800 | 45 x 83 | exactly 45 x 83 |
| I0, P4D | iTerm2, its default font (cell about 7x17) | `place $PI 1000 690` | 1000 x 690 at 0,30 | x 0 + 1000 = 1000 <= 1280; y 30 + 690 = 720 <= 729 | about 38 x 137 (`stty size` logs it) | at least 110 columns and 30 rows |

## Step 0: heads, screen, auth, Grok %

- **VM:** log that this is VM-B and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/264/head refs/pull/425/head`. Build the pinned shas even if a PR head has moved, and log the new sha next to the pinned one; every result line then says `at <pinned sha8>, PR head now <new sha8>`.
- **Screen:** log `system_profiler SPDisplaysDataType | grep -E 'Resolution|UI Looks like|Retina|Main Display'` (it may print nothing here; say so) and `vis`. Write `SW` and `SH` into `results.txt`. Log `sysctl -n hw.ncpu hw.memsize` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b54-token-check` through the guard and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b53-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b54/rig/guard.sh` to `$G/b54/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b54/guard.sh <clone> $G/b54/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Builds:** the #264 jobs and I0 run `$G/b54/bin/264n/tiles`; every line of theirs says **264 release build, nightly**. S425 runs `$G/b54/bin/425/tiles`; every line of its says **425 plain build, --profile pane**.
- **Folders** (`G` = the VM user's real home): PR trees `$G/b54/src/<sha8>`; one build folder `$G/b54/target`; binaries `$G/b54/bin/<pr>/tiles`; the #264 project folder `$G/b54/proj` (and `$G/b54/proj-i` for P4D); work folders `$G/b54/ws/<run>`; `HOME=$G/b54/home` (made empty once, before the first job, shared by all jobs); output `$G/b54/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b54; JOB=<job>; . $G/b54/rig/rc1.sh; . $G/b54/rig/b51.sh`. `rc1.sh` sets `O=$G/b54/out/<job>` and builds its Swift helpers into `$G/b54/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, and `b51.sh`'s `pad`, `repad`, `settled`, `itermprep`, `itermback`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`. Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (1.4.0 expected).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `typ "?"` types `?`; `ty "<line>"` types a line and Return; `kc 36` Return; `kc 51` Backspace; `kc 53` Escape; `kc 119` End; `chord v "command down"` Cmd+V. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`; iTerm2 comes to the front with `open -a /Applications/iTerm.app`.
- **Pointer** with `$G/b54/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.
- **Nothing is fetched:** C-P4f and C-P4j are only asked; answer `n` or Enter as the row says, never `y`.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty or iTerm2 from iterm2.com, only when the dialog names that app; log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step (keep the first try's stills under `try1-` names; for a #264 row, also remove the files that try saved in `$P` first and log which).
- **Cancel** on SecurityAgent "Keychain Not Found". **Don't Allow** on iTerm2's local-network prompt.
- **iTerm2, only if a preset did not hold** (each within 10 s of seeing it, with a still before and after, logged as "preset did not hold: <sheet>"): the locale sheet's **OK** with English (United States), UTF-8 chosen in its list; **No** on "See Tips of the Day?"; **Don't Check** on "Check for updates automatically?". Any other iTerm2 sheet or alert, "Enable Python API?" included: no click (see I0).
- **In our own windows:** the hovers and clicks each step names (a legend entry, a bar), and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Builds (once, before the first job)

In your existing clone of the repo (full fetch, never `--depth`):

```
mkdir -p $G/b54/bin/264n $G/b54/bin/425 $G/b54/home $G/b54/out/build $G/b54/proj $G/b54/proj-i
for N in 264:46ce99ac51a124f0731dc77c71c56c691b75983a 425:0c8a174cfb869ad533a1cb44e77dc33cd160613f; do
  P=${N%%:*}; H=${N#*:}
  git fetch origin "+refs/pull/$P/head:refs/remotes/origin/pr/$P"
  git cat-file -e "$H^{commit}" || git fetch origin "$H"
  git worktree add --detach $G/b54/src/${H:0:8} $H
done
cd $G/b54/src/46ce99ac
time env -u TILES_DESIGN_PACK TILES_VERSION=0.4.1-nightly.20270103.1 RUSTFLAGS="$(sh scripts/release-rustflags.sh)" CARGO_TARGET_DIR=$G/b54/target \
  cargo build --release --locked -p tiles-cli --features nightly 2>&1 | tail -3; echo "264 build exit ${PIPESTATUS[0]}"
cp $G/b54/target/release/tiles $G/b54/bin/264n/tiles
cd $G/b54/src/0c8a174c
time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b54/target cargo build --profile pane -p tiles-cli --locked 2>&1 | tail -3; echo "425 build exit ${PIPESTATUS[0]}"
cp $G/b54/target/pane/tiles $G/b54/bin/425/tiles
```

Log for each: `git -C $G/b54/src/<sha8> rev-parse HEAD` (the pinned sha), the build's wall time and exit code, `--version`, `shasum -a 256`, `file`. Also `$G/b54/bin/264n/tiles --help | grep -n -w pane` (the nightly build lists `tiles pane`; none: the build is not the nightly one, every #264 job is NOT RUN). A build that fails: its jobs are **NOT RUN** (paste the last 30 lines of the error into `results.txt`); the other jobs go on.

## Row scripts

Every window's row script, `$G/b54/<run>.sh`, starts with these lines, with `<run>`, `<job>`, `<bin>` and `<sha8>` filled in from the job (`<bin>` = `$G/b54/bin/264n/tiles` and `<sha8>` = `46ce99ac` for the #264 jobs and I0; `$G/b54/bin/425/tiles` and `0c8a174c` for S425):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b54/ws/<run>; R=$G/b54/rig; O=$G/b54/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b54/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> S=$G/b54/src/<sha8> W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|P|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/<run>-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

Make each executable (`chmod 755`): Ghostty's `-e` runs the file itself; in iTerm2 type `bash $G/b54/<run>.sh`. Then:

- **A #264 shell row's lines** (P4S, P4Q, P4K, P4D; `<proj>` = `$G/b54/proj`, or `$G/b54/proj-i` for P4D):
  ```
  export P=<proj> TILES_STATE_DIR=<proj>/.state PS1='p4$ '
  mkdir -p $P && cd $P
  exec /bin/bash --noprofile --norc -i
  ```
  Each row's commands are typed into that shell with `ty`, one line at a time, and the screen is read with stills. **Type them inside single quotes** (`ty '$T pane weekly'`), so the driver shell does not expand `$T`, `$S`, `$P` or `$?` (the window's shell does). `ty` cannot type a double quote, so no typed line here holds one. Wherever this brief says `$T pane …`, type it as written: `$T`, `$S` and `$P` are set in that shell. To record a pane's trace, add `--trace $O/<step>-trace.txt` to a `$T pane` line only where a step says so.
- **A pane row's lines** (S425):
  ```
  $T pane $S/fixtures/pane/seven-cards.json --trace $O/<run>-trace.txt
  echo "pane exit $?" | tee $W/exit.txt
  sleep 600
  ```

**The pane's trace** (`--trace`) has one line per event, `<ms> <event> <fields>`: `start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`, `size waited_ms=<w> rows=<r> cols=<c>`, `winch size=<rows>x<cols>`, `begin update=<n> kind=<…>`, `write update=<n> kind=<kind> bytes=<b> cards=<k>`. **Every Ghostty pane run with a trace** must show `start terminal=ghostty pixels=yes cell=8x17 scale=1` (`cell=8x16` is also fine; log which); anything else (`scale=2` included) makes that run **VOID (rig)**.

## Opening a Ghostty window (P4S, P4Q, P4K, S425-probe)

```
$G/b54/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> -e $G/b54/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

(In the driver shell `P` is Ghostty's pid; in the window's shell `$P` is the project folder.)
- `$O/<run>-size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise VOID (size), with a still.
- `P` empty: `prompts_now <run>-open`; after any allowed click, `newpid` again. Still empty after 10 s: VOID.
- Before typing or pointing, check `frontpid` is `$P`; if not, click once on the window's title bar, move the pointer back to the menu bar, check again. Two misses: VOID.
- Stills with `still <run>-<step> $P`; close with `stopapp $P` once its stills are taken.

**The dashboard** (`$S/fixtures/pane/dashboard.json`, eight cards): three scorecards, then "Germany leads revenue by region" (bars: Germany, France, Netherlands, Spain, Italy), "Germany places the most orders", "Germany's revenue climbs fastest", "Card leads payments in four regions" (stacked bars, its legend Card, iDEAL, PayPal) and "Spain refunds the most orders". Find each mark you click in the step's still first; log the point in still pixels and screen points.

## Job P4S: save, reopen, a pasted name, a folder named like a dashboard (#264 C-P4a, C-P4b, C-P4c, C-P4i)

One Ghostty window at 150x39 running the #264 shell row (`<run>` = `P4S`). Stills `P4S-<row>-<n>`.

**C-P4a:**
1. Type `$T pane $S/fixtures/pane/dashboard.json --save weekly.tiles`. Wait 3 s; still `P4S-a-1`.
2. Click "Card" in the stacked bars' legend; wait 1 s. Click France's bar in "Germany leads revenue by region"; move the pointer to the menu bar; wait 1 s; still `P4S-a-2`. Press `q`; wait 2 s; still `P4S-a-3` (the shell).
3. Type `stat -f %Lp weekly.tiles`. Then `$T pane weekly`; wait 3 s; still `P4S-a-4`; `q`. Then `$T pane $P/weekly.tiles`; wait 3 s; still `P4S-a-5`; `q`; still `P4S-a-6`.
- **PASS:** the shell shows `tiles pane: saved the dashboard to weekly.tiles`, then a list: the heading, eight `card N:` lines each with its typed row count, and `no fetched row, no host and no key`. Mode `600`. Both reopens draw the same eight cards, Card's segments still hidden and France focused, the status line saying `1 hidden`. Neither reopen asks a question.

**C-P4b:**
1. Type `$T pane $S/fixtures/pane/dashboard.json`. Wait 3 s; still `P4S-b-1`: the status line's right shows `w save`, then `? keys`, then `q close` (log it as text).
2. Press `w`; still `P4S-b-2-prompt`: the line reads `save as ▏` with `enter save` and `esc cancel`.
3. Type `mon/day` (`typ "mon/day"`), wait 1 s, still `P4S-b-3-slash`. Then Backspace three times (`kc 51`), then `day`. Then `q`, then Backspace once. Still `P4S-b-4-name`.
4. Return (`kc 36`); wait 1 s; still `P4S-b-5-saved`.
5. `w` again (still `P4S-b-6-offered`: the name `monday` is offered), then Escape. `q`; wait 2 s; still `P4S-b-7-shell`.
6. Type `ls -l monday.tiles`, then `$T pane monday`; wait 3 s; still `P4S-b-8-reopen`; `q`.
- **PASS:** the `/` is not taken and the line says `a name is letters, digits, - and _, 64 at most`; the pane stays open while the name is typed (`q` is a letter there). After Return: `saved as monday; open it again with tiles pane monday`. After `q` the shell lists what `monday.tiles` holds. `-rw-------`. Reopen by name draws the same eight cards.

**C-P4c:**
1. In the driver shell: `printf 'week 1\n' | pbcopy; pbpaste | od -c | head -2` (log it).
2. Type `$T pane monday`; wait 3 s. Press `w`; then Cmd+V (`chord v "command down"`); wait 1 s; still `P4S-c-1-paste`. Escape.
3. Press `w`; type `weekly`; Return; wait 1 s; still `P4S-c-2-first-enter`. Return again; wait 1 s; still `P4S-c-3-second-enter`. `q`; still `P4S-c-4-shell`.
- **PASS:** the paste puts `week1` in the name and saves nothing (the line break is not Return). The first Return on `weekly` says `weekly is another dashboard saved here; Enter again replaces it, Esc keeps it`; the second saves.

**C-P4i:**
1. Type `mkdir weekly; $T pane weekly`; wait 3 s; still `P4S-i-1`; `q`.
2. Type `mkdir onlyfolder; $T pane onlyfolder; echo exit $?`; wait 2 s; still `P4S-i-2`.
- **PASS:** `$T pane weekly` opens the saved dashboard (`weekly.tiles`); the folder does not hide it. `onlyfolder` is refused in one plain line, `exit 1`, the screen never taken.

Then type `ls -la $P` and log it. Close the window by its pid. **P4S PASS** = the four rows PASS (each logged on its own).

## Job P4Q: refusals, asking first, a call with no terminal (#264 C-P4e, C-P4f, C-P4j)

In the driver shell first: `cp $G/b54/rig/theirs.tiles $G/b54/rig/call.json $G/b54/proj/`. One Ghostty window at 150x39 running the #264 shell row (`<run>` = `P4Q`).

**C-P4e:** type each line, wait 2 s after each, still `P4Q-e-<n>` after each:
1. `head -c 300 weekly.tiles > bad.tiles; $T pane bad; echo exit $?`
2. `$T pane bad.tiles; echo exit $?`
3. `$T pane nothere; echo exit $?`
4. `echo hello > notes.tiles; $T pane notes; echo exit $?`
- **PASS:** each is one plain refusal line on the shell, `exit 1`, the screen never taken: (1) `bad.tiles is not a dashboard Tiles saved: arguments: is not JSON (line N, column M) …`; (2) by its path the chart reader refuses it instead: `tiles pane: arguments: not a valid chart: EOF while parsing …`; (3) `cannot open nothere: it is no file, and no dashboard is saved as nothere in this folder`; (4) a line that starts `notes.tiles is not a dashboard Tiles saved:` and then says why. Log each line as text.

**C-P4f** (asking first; nothing is fetched):
1. Type `$T pane theirs`; wait 2 s; still `P4Q-f-1-question`. Type `n` and Return (`ty n`); wait 1 s; type `echo exit $?`; still `P4Q-f-2-n`.
2. Type `$T pane theirs`; wait 2 s; press Return alone (`kc 36`); wait 1 s; type `echo exit $?`; still `P4Q-f-3-enter`.
3. Type `$T pane theirs < /dev/null; echo exit $?`; wait 2 s; still `P4Q-f-4-noterm`.
- **PASS:** before the screen is taken the shell prints `tiles pane: theirs.tiles was not saved by Tiles on this machine.`, a line about your own Omni or warehouse login, `card 1, July was the busiest month: Omni topic orders; fields orders.created_at[month], orders.count; at most 6 rows`, and `Open it and ask for these rows? [y/N]`. `n` and Return alone both print `tiles pane: not opened, and nothing was asked for`, `exit 0`, and the screen is never taken. With no terminal: one refusal line naming 1 query, `exit 1`. Log the question's lines as text.

**C-P4j:**
1. Type `$T pane call.json < /dev/null; echo exit $?`; wait 2 s; still `P4Q-j-1`.
- **PASS:** one line on the shell that names `call.json`, says it is a chart call, names 1 query and says to open it from a terminal; `exit 1`; the screen is never taken and no question is printed.
- **FAIL:** the screen is taken, the question is printed and waits, or `exit 0`.
- If `$T pane call.json` refuses it as no valid chart, log the line whole and mark C-P4j **VOID (fixture)** (the file's shape was read from the code, not run on a Mac); fm-vps then sends a real chart call's arguments.

Close the window by its pid. **P4Q PASS** = the three rows PASS.

## Job P4K: the key list and `w`; the narrowing status line (#264 C-P4k, C-P4l)

One Ghostty window at 150x39 running the #264 shell row (`<run>` = `P4K`).

**C-P4k:**
1. Type `$T pane $S/fixtures/pane/dashboard.json --trace $O/P4K-k-trace.txt`; wait 3 s (`start` line: scale 1). Press `?`; wait 1 s; still `P4K-k-1-keys`.
2. Press `w`; wait 1 s; still `P4K-k-2-w1`. Press `w` again; wait 1 s; still `P4K-k-3-w2`.
3. Type `?` (`typ "?"`); wait 1 s; still `P4K-k-4-qmark`. Then `q`; wait 1 s; still `P4K-k-5-q`. Then Escape.
4. Press `?`; wait 1 s; still `P4K-k-6-keys`. Press `q`; wait 1 s; still `P4K-k-7-q1`. Press `q`; wait 2 s; still `P4K-k-8-shell`.
- **PASS:** `?` shows the title `Keys` and twelve lines; the eighth, after `r`, is `w` with `save the dashboard under a name you type`. The first `w` only brings the cards back: no `save as` on the status line. The second `w` shows `save as ▏`. `?` typed there shows no key list: the line says `a name is letters, digits, - and _, 64 at most`. `q` typed there is a letter (`save as q▏`) and the pane stays. After Escape, `?` shows the keys again, the next `q` only closes them, and the last `q` closes the pane.

**C-P4l:**
1. Type `$T pane $S/fixtures/pane/dashboard.json --trace $O/P4K-l-trace.txt`; the pointer stays on the menu bar (outside the window). Wait 3 s; still `P4K-l-150`; log the right end of the status line.
2. For `c` = 146, 142, 138, … down to 58 (steps of 4 columns): `place $P $((c * 8 + 4)) 699`; wait 1 s; read the trace's last `winch` (log it); still `P4K-l-<c>`; log the right end of the status line as text (`w save`, `? keys`, `q close`, whichever show).
3. At the narrowest width where `? keys` still shows and `w save` does not (log it), press `?` (still `P4K-l-keys`), then `x` (back to the cards), then `w` (still `P4K-l-w`), then Escape. Then `q`.
- **PASS:** wide: `w save   ? keys   q close` at the right. As the window narrows `w save` goes first and `? keys` stays (about 77 columns at Ghostty's default font; the exact column depends on the count and the arrows shown); narrower still `? keys` goes (about 67) and `q close` stays to the end. `w save` never shows without `? keys` beside it. At the width with `? keys` and no `w save`, `?` still lists `w`, and `w` still asks `save as`.
- Log the column at which each word went.

Close the window by its pid. **P4K PASS** = both rows PASS.

## Job S425: the seven-card page at 124x45 and 83x45 on the 1x screen (#425)

As B51's S386, with #425's build. `$G/b54/<run>.sh` for `<run>` = `S425-probe`, `S425-124` and `S425-83` = the row header (`<job>` = `S425`, `<bin>` = `$G/b54/bin/425/tiles`, `<sha8>` = `0c8a174c`), then the pane lines (`seven-cards.json`: a heading and seven cards: three scorecards, a trend, a bar chart, a churn line and a table).

1. **Probe the cell:** open `S425-probe` as a normal window at 100x30. `paneup`, log its `start` line (`cell=<CW>x<CH>`, expected 8 and 17). `typ q`, close by pid. In the S425 driver shell set `SW=<step 0> SH=<step 0> CW=<probe> CH=<probe>` and log `echo $SW $SH $CW $CH`.
2. **Each run**, in this order: `S425-124` (124 45), then `S425-83` (83 45):
   ```
   X=$(pad <cols> 45 $CW $CH $SW $SH); log "<run> try 1 paddings $X"
   $G/b54/h/m m 20 400           # the pointer into what will be the left padding; it does not move again until the window is closed
   snap <run>
   open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --fullscreen=true --macos-non-native-fullscreen=true --window-padding-balance=false $X -e $G/b54/<run>.sh
   sleep 4; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
   log "<run> geometry $(get_geom $P)"   # a fullscreen window is the screen: expect 0, 0, $SW, $SH
   ```
   - `X` must start with `--window-padding-x=` (`too big`: that run is VOID (screen); `usage`: a variable is empty, set it and run the `X=` line again).
   - A Ghostty window listing configuration errors: log its text, no click, close by pid; that run is VOID (rig).
   - Geometry past the screen: VOID (rig).
3. `paneup $O/<run>-trace.txt`, then **the settled size:** `Z=$(settled $O/<run>-trace.txt); log "<run> settled $Z"`. Log every `size` and `winch` line. It must read `45 <cols>`.
   - If it does not: close the window by its pid; rename this try's files in `$O` to `try1-…`; `rm -rf $G/b54/ws/<run>`; then `X=$(repad <x padding> <y padding> <settled cols> <settled rows> <cols> 45 $CW $CH)` (log it) and open once more with the same lines. A second miss: that run is VOID (size).
4. Check `frontpid` is `$P` before every key (the pointer must not move; a miss is VOID (focus)). Wait 2 s. `whole <run>-1-first`. Log the status line and the trace's `start`, `size`, `winch` and first `write` lines.
5. `kc 119` (End). Wait 1 s. `whole <run>-2-end`. Log every trace line since step 4.
6. `typ q`. `stopapp $P`; the menu bar and Dock come back.
- **PASS, S425-83** (the 1x twin of the owner's Retina still): in `-1-first` the heading and all seven cards are on the first screen with no scroll and no `↓` in the status line; each of the three scorecards reads its change and `vs Nov` on one line (`▲ $13.8K (+3.5%) vs Nov`, `▲ 37 (+3%) vs Nov`, `▼ 0.15 pts vs Nov`), the arrow and figure in the accent colour; no text cut at a card's right edge; after End no new `kind=scroll` update.
- **PASS, S425-124:** in `-1-first` all seven cards whole, each change behind its arrow with `vs Nov` beside it, no `↓`; after End no new `kind=scroll` update and `-2-end` shows the same screen.
- **FAIL:** any card below the first screen or cut, a `↓`, a change with a sign (`+` or `−`) and no arrow, `vs Nov` on a line of its own under a change, or a cut word.
- Write out, for each scorecard in each still, the change line exactly as drawn. **S425 PASS** = both runs PASS. fm-vps compares the stills with the PR's own pictures (`crates/tiles-mcp/tests/golden-plain/pane-seven-cards-124x45.png` and `-83x45.png`); Grok takes and describes them.

## Job I0: iTerm2's presets (step 0 for P4D)

As B51's I0 on this VM, with `b54` paths and the 264 nightly binary:
1. **iTerm2:** if `/Applications/iTerm.app` is missing, `brew install --cask iterm2`. Log its version. `snap iterm-pre`: a row with `iTerm.app/Contents/MacOS/iTerm2` already there is not yours: log it, leave it, and write `I0, P4D NOT RUN: an iTerm2 not started by this batch is running`.
2. **Presets:** `itermprep`. Log every line it prints. Expected: `Default Bookmark Guid = grok-b51`, `NoSyncTipsDisabled = 1`, `NoSyncPermissionToShowTip = 0`, `SUEnableAutomaticChecks = 0`, `SUAutomaticallyUpdate = 0`, `SUHasLaunchedBefore = 1`, `OpenNoWindowsAtStartup = 1`, and the profile's `"Guid": "grok-b51"`.
3. **Open:** `$G/b54/h/m m 640 5`. `snap iterm; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2); psrow $PI`. `prompts_now I0-open`; whole still `I0-1-open`.
4. **A window:** check `frontpid` is `$PI` (else `open -a /Applications/iTerm.app` once), then `chord n "command down"`. Wait 3 s. `place $PI 1000 690`. Whole still `I0-2-window`.
5. Type with `ty`: `bash $G/b54/I0-doctor.sh` = the row header (`<run>` = `I0`, `<job>` = `I0`), then `echo "LANG=$LANG LC_ALL=$LC_ALL ITERM_PROFILE=$ITERM_PROFILE TERM_PROGRAM=$TERM_PROGRAM" | tee $O/I0-locale.txt; stty size | tee $O/I0-stty.txt; $T doctor | tee $O/doctor.txt`, ending `exec /bin/bash --noprofile --norc -i`. Wait 5 s. Still `I0-3-doctor $PI`.
6. **Wait for a late sheet:** 40 s from step 3's `open` in all, `prompts_now I0-late`, whole still `I0-4-late`.
7. `stopapp $PI`.
- **Presets PASS:** no sheet, alert or dialog in `I0-1-open` to `I0-4-late`; `I0-locale.txt` reads `LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 ITERM_PROFILE=GROK-B51 TERM_PROGRAM=iTerm.app`; the doctor says `terminal: iterm2`. Log the doctor's terminal, route, cell and scale lines and `stty size`.
- **A sheet anyway:** the allowed clicks above, each within 10 s, logged "preset did not hold: <sheet>"; P4D still runs, answering the same sheets the same way.
- **"Enable Python API?":** no click. Still `I0-python-api`, log its full text, `stopapp $PI`. Open once more (step 3 on). If it comes again: P4D is VOID (rig); run `itermback` now.

## Job P4D: C-P4a and C-P4b in iTerm2 (#264 C-P4d)

`snap P4D; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid P4D iTerm.app/Contents/MacOS/iTerm2)`, `chord n "command down"`, wait 3 s, `place $PI 1000 690`, `fits $PI P4D`. Type `bash $G/b54/P4D.sh` (the #264 shell row with `<proj>` = `$G/b54/proj-i`). `stty size` (in `$O/P4D-size.txt`) must give at least 110 columns and 30 rows; fewer: Cmd+- once and a fresh window; still fewer: VOID (size).

Then C-P4a's steps 1-3 and C-P4b's steps 1-6, as in P4S, with stills `P4D-a-<n>` and `P4D-b-<n>` and the same points found again in this window's stills.
- **PASS:** the same as P4S's C-P4a and C-P4b.
- After P4D, `stopapp $PI`, then `itermback`, and log its lines.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b54/out`, `$G/b54/ws`, `$G/b54/proj*` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b54-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b54/push/<job>` (never the build clone, never `$G/b54/out`): copy the job's files into it from `$G/b54/out/<job>`, `$G/b54/ws/<run>` and, for the #264 jobs, a listing of `$P` (`ls -la`) and the saved `.tiles` files of that job, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, the doctor file, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and its build line (**264 release build, nightly** or **425 plain build, --profile pane**);
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; I0's preset lines (in P4D's results too); the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, `stty size`, the trace's `start`, `size`, `winch` and settled lines); S425's paddings and tries;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows and every shell or status line as text, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. If `itermback` has not run yet and `itermprep` did, run it now (no iTerm2 of ours running) and log it. `git worktree remove --force` each `$G/b54/src/<sha8>`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b54-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b54`, then log `ls -d $G/b54` (it must say `No such file or directory`). After a failed push, delete only `$G/b54/target` and `$G/b54/bin`, keep the rest and log `du -sh $G/b54`. Last line: `B54 DONE`, with the VM, each job's verdict and Grok's weekly %.
