# GROK-B60: Rex RO-narrow again (R-T4, #182's narrow card at 35x52), the font set by Rex's own menu items, VM-A, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-A only** (VM-B runs GROK-B59); close every window you opened before (leave windows you did not open, log them). No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b60-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `RO` | `scratch/grok-b60-RO` | R-T4 #182: the narrow card at 35 rows by 52 columns, sidebar closed (B51's and B56's RO-narrow) | RC v0.4.0 | Rex |

**Why again:** B56's RD and BM4 passed on VM-A (Rex opens with no dialog once `xattr -dr` takes the quarantine off). B56's RO went VOID (rig) at the font step: the menu's key equivalents, pressed with `press`, did not change `stty size`.

**Time box:** about 40 minutes.

## Files (from `scratch/grok-b60-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b60/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b59's) |
| `b60/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` |
| `b60/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers: `menus`, `menukey`, `press`, the fixed `rexready` |

Copy them to `$G/b60/rig/` and check them. A mismatch stops the batch. `guard.sh` goes to `$G/b60/guard.sh` too (see the push guard).

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729. At 1x a point is a pixel.

| Window | Terminal, font | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols it gives | Rows and cols the check needs |
|---|---|---|---|---|---|---|
| RO, font check | Rex, default (cell 7x14, B56) | `place $PX 1000 690` | 1000 x 690 at 0,30 | x 1000 <= 1280; y 30 + 690 = 720 <= 729 | 42 x 137 (B56) | none |
| RO, split | Rex, reset then three font steps up (column 9 pt, row about 19.9 pt, b18), sidebar closed | `place $PX 1000 698` | 1000 x 698 at 0,30 | x 1000 <= 1280; y 30 + 698 = 728 <= 729 | each pane about 35 x 52 | exactly 35 x 52 in the pane the card runs in |
| RO, no split | as above | `place $PX 510 698` | 510 x 698 at 0,30 | x 510 <= 1280; y 728 <= 729 | 35 x 52 (b18) | exactly 35 x 52 |
| RO, default font | Rex, default (cell 7x14) | `place $PX 405 592` | 405 x 592 at 0,30 | x 405 <= 1280; y 30 + 592 = 622 <= 729 | 35 x 52 (41 + 52 x 7 = 405; 102 + 35 x 14 = 592) | exactly 35 x 52 |

## Step 0: heads, release, screen, auth, Grok %

- **VM:** log that this is VM-A and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main`.
- **Release (route A, `TAG=v0.4.0`):** `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'`; log it. Needed: `isPrerelease` false and the assets `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`, `tiles-$TAG-aarch64-apple-darwin.tar.gz`. No release: RO is NOT RUN.
- **Leftovers:** log the windows and apps you did not open (B56 saw Warp, Device Hub, a Tips banner and a "Dock Tile Extension Added" notification). Do not stop them, click none of them.
- **Screen:** `vis` (expected `screen 1280x800, visible frame 1280x699 at 0,30`); log `sysctl -n hw.ncpu hw.memsize` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b60-token-check` through the guard and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b59-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`, `…/Rex.app/Contents/MacOS/Rex`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b60/rig/guard.sh` to `$G/b60/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b60/guard.sh <clone> $G/b60/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Build:** RO runs the release's own `tiles` (route A); every line says **RC v0.4.0 release binary**. Nothing is built from source in this batch.
- **Folders** (`G` = the VM user's real home): downloads `$G/b60/dl`; the RC binary `$G/b60/bin/rc/tiles`; work folders `$G/b60/ws/<run>`; `HOME=$G/b60/home` (made empty once, before the first job, shared by all jobs); output `$G/b60/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b60; JOB=<job>; . $G/b60/rig/rc1.sh; . $G/b60/rig/b51.sh`. `rc1.sh` sets `O=$G/b60/out/<job>` and builds its Swift helpers into `$G/b60/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, `cardwait`, `ocfree`, and `b51.sh`'s `menus`, `menukey`, `press`, `rexready`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`, nor any older `rexready`.
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `kc 53` Escape; `kc 116` PageUp; `kc 121` PageDown; `chord t "command down"` Cmd+T; `chord c "control down"` Ctrl+C. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`: Rex comes to the front with `open -a /Applications/Rex.app`. Menu items may also be chosen with `mclick "<menu>" "<item>"` (below), which goes through System Events too.
- **Pointer** with `$G/b60/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Rex only if a dialog still comes after step 1 of RO, only when the dialog names that app ("“<App>” is an app downloaded from the Internet. Are you sure you want to open it?"); log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. It does not make a run VOID by itself. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step, after `rm -rf $G/b60/ws/<run>` (keep the first try's stills and trace under `try1-` names).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Cancel**, once, on a Gatekeeper dialog naming **Rex** left on screen from an earlier batch (still first, log it).
- **Don't Allow** on Rex's microphone prompt.
- **Rex:** keys only, through `rexready`, `menus`, `press`, and Rex's own menu bar items chosen with `mclick`. Never a click on Rex's onboarding, its sidebar or its buttons. Rex stays signed out: any sign-in screen: no click, every Rex job VOID.
- **No Automation Allow, ever.**
- **In our own windows:** the hovers and clicks each step names (none here), and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build: the RC binary (once, before RO)

Route A, for RO:

```
mkdir -p $G/b60/dl $G/b60/bin/rc $G/b60/home
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b60/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b60/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b60/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b60/bin/rc \
  TILES_ARCHIVE=$G/b60/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b60/dl/SHA256SUMS \
  sh $G/b60/dl/install.sh 2>&1 | tee $G/b60/out/install.txt
```

Log `$G/b60/bin/rc/tiles --version` (`tiles 0.4.0`), line 2 of `--licence` (`Design pack 3: …`), its `shasum -a 256`, `file` (`Mach-O 64-bit executable arm64`), `xattr -l` (no quarantine), `codesign -dv … 2>&1 | head -5`.

## Row scripts

Every window's row script, `$G/b60/<run>.sh`, starts with these lines, with `<run>`, `<job>` and the binary filled in (`<bin>` = `$G/b60/bin/rc/tiles`):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b60/ws/<run>; R=$G/b60/rig; O=$G/b60/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b60/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/<run>-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
```

Make each executable (`chmod 755`); in Rex type `bash $G/b60/<run>.sh`. Then:


## Job RO: #182's narrow card at 35 rows by 52 columns, in Rex (R-T4; B51's and B56's RO-narrow)

B56's RO went VOID (rig) at the font step: Cmd+0 and three Cmd+`+` presses (Rex's "Reset Font Size" key `0` and "Increase Font Size" key `+`, sent with `press`) left `stty size` at `42 137` in fresh tabs. This time the font is set through the **menu items themselves** (`mclick`), checked in the same tab, and if the font still cannot change, the 35x52 window is made at Rex's default font.

0. **Rex, no quarantine:** log `xattr -p com.apple.quarantine /Applications/Rex.app 2>&1` and Rex's version. If a quarantine value is printed: `brew reinstall --cask rex-app 2>&1 | tail -5`, then `xattr -dr com.apple.quarantine /Applications/Rex.app; echo "xattr exit $?"`, and log `xattr -p` again (B56 RD's step 1). Missing Rex: `brew install --cask rex-app`, then the same `xattr`. `$G/b60/h/m m 640 5`. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. `prompts_now RO-open`. `vis`, `fits $PX RO`; if not inside, `place $PX 1000 690`. `rexready $PX $G/b60/ws/rexready` (log its lines; no shell tab after 2 tries: RO VOID (rig)).
   Define in the driver shell:
   ```
   mclick(){ osascript -e "tell application \"System Events\" to tell (first process whose unix id is $PX) to click menu item \"$2\" of menu \"$1\" of menu bar 1" 2>&1; log "menu $1 > $2 clicked (exit $?)"; }
   ```
1. `( export HOME=$G/b60/home PATH=$G/.opencode/bin:$PATH; ocfree )`. `opencode missing on PATH` or no free model: RO is VOID (quota).
2. **Rex's menu keys:** `menus $PX $O/rex-menus.txt`. Log the lines `grep -i -E 'sidebar|split|bigger|smaller|zoom|font|actual|reset|new tab' $O/rex-menus.txt` returns. Each key below is pressed with `press <key> <mods>` from those lines, with `frontpid` = `$PX` checked first, and logged with its menu line.
3. **Close the sidebar:** the line `menukey $O/rex-menus.txt 'sidebar'` gives. If its item reads like "Hide Sidebar" or "Toggle Sidebar", press its key, wait 1 s, `still RO-1-sidebar $PX`: the right-hand list ("Onboarding", the sessions) must be gone. If it reads "Show Sidebar", it is already closed: log it. No sidebar item, or no key for it: log that and go on with the sidebar open (the 1240 pt row of the table).
4. **Font:** in a fresh tab, `place $PX 1000 690`, type `stty size` and log it (the default font; B56: `42 137`). Then, in **that same tab**: `mclick "View" "Reset Font Size"`, wait 1 s, and `mclick "View" "Increase Font Size"` three times, 1 s apart; type `stty size` in the same tab and log it; still `RO-2-font $PX`. Then a fresh tab (Cmd+T), `stty size` again, logged.
   - **Font took** (fewer columns and rows than the default, in either tab): use the table's sizes (split first, step 5).
   - **Font did not take** (the same numbers in both tabs; log the `mclick` exit lines): `mclick "View" "Reset Font Size"` once more, and go on at Rex's **default font** (B56: column 7 pt, row 14 pt, chrome about 41 pt across and 102 pt down from `1000x690 -> 42 137`): skip step 5 and in step 6 ask `place $PX <41 + 52 x 7 = 405> <102 + 35 x 14 = 592>` instead of `510 698`, then correct by (52 - columns) x 7 pt and (35 - rows) x 14 pt, up to 4 tries, each with `fits` and `stty size` in a fresh tab. Log in `results.txt`: `RO at Rex's default font (cell 7x14)`.
5. **The split:** `place $PX 1000 698` (sidebar open: `place $PX 1240 698`), wait 2 s, `fits $PX RO-split`, a fresh tab, then the menu's split key whose item says right, vertical or side by side (log the line; no such key: go to step 6). Wait 2 s. In the new pane (the one that has the keys), type `stty size > $G/b60/ws/RO-split-<n>.txt; cat $G/b60/ws/RO-split-<n>.txt`, and still `RO-3-split-<n> $PX`.
   - Not `35 52`: change the window's width by (52 - columns) x 18 pt (two panes share it), never over 1280, and its height by (35 - rows) x 20 pt, never over 698; `place` again (`fits`), wait 2 s, click nothing: the split stays; type the `stty size` line again in the same pane. Log each size asked, each `fits` line and what `stty size` printed. Up to 4 tries; `35 52`: go to step 7 in that pane.
6. **No split, no `35 52` after 4 tries, or the default font:** close that tab's split (if any) by typing `exit` in each of its panes, then `place $PX 510 698`, wait 2 s, `fits $PX RO-narrow`, a fresh tab, `stty size`. `35 52`: go to step 7 in that tab. Otherwise (after up to 4 tries, as in step 5) **RO-narrow VOID (size): it moves to the owner's line**. Log the last `stty size`, `get_geom $PX` and whether the sidebar was closed. Go to step 9.
7. **The run**, in the pane or tab with `35 52`: `$G/b60/RO.sh <run>` = the row header (`<job>` = `RO`, RC binary, `<run>` taken from `$1`: `W=$G/b60/ws/$1`), then `export TILES_TRACE=$O/$1-trace.txt; $T run opencode; echo "tiles run exit $?" | tee $W/status.txt; exec /bin/bash --noprofile --norc -i`. Type `bash $G/b60/RO.sh RO-narrow-<try>`. `$O/RO-narrow-<try>-size.txt` must read 52 and 35. Wait 25 s, still `RO-narrow-<try>-ready $PX`. Type exactly:
   `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
   - When the reply is finished, read `cols` and `rows` of each card from `$G/b60/ws/RO-narrow-<try>/cache/cards/<id>.json`. **The try counts only if a card is 16, 17 or 18 columns wide.** Otherwise Ctrl+C and try again (a new `<try>`, the same pane). Up to 3 tries; none counted is VOID (model). Log every try's card widths.
8. On the counted try, these stills (`$PX`): `RO-narrow-reply`; `RO-narrow-up` after PageUp (`kc 116`) and `RO-narrow-down` after PageDown (`kc 121`); `RO-narrow-redraw` after typing `ok` and Return, once idle; `RO-narrow-redraw2` after Escape once. Also crops of the card's right edge, about 12 columns either side, made from those stills with `sips` (`RO-narrow-reply-crop`, `RO-narrow-redraw-crop`; log the crop box).
   - **PASS:** none of those stills shows a token remnant (`5]`, `15]`, `]` or any `[tile:` text) beside the card. The card is whole on every row, and the reply text under it is intact.
   - **FAIL:** a remnant beside the card in any of them (name the still), a cut card, or overwritten text.
9. Ctrl+C, wait 3 s. `stopapp $PX`.
- **RO PASS** = step 8 PASS. Its stills are judged on fm-vps for the 35x52 card; the split's own divider is not a card edge.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b60/out`, `$G/b60/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b60-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b60/push/<job>` (never the build clone, never `$G/b60/out`): copy the job's files into it from `$G/b60/out/<job>` and `$G/b60/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, `status.txt`, `s3-log.txt`, `mcp-stderr.txt`, `state-*.txt`, `typed.txt`, `cmd.sh`, the doctor files, `rex-menus.txt`, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, release, screen); for an RC job, the RC binary's lines and **RC v0.4.0 release binary**;
- every rig file's sha256; the terminal's version and how it was installed; Rex's install and quarantine lines (`xattr -l` and `xattr -p` before and after `xattr -dr`); the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, `stty size`, the trace's `start`, `size` and `winch` lines); Rex's menu lines used and every key pressed;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows, and the job's verdict; each status line as text; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force $G/b60/src/bb49a50b`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b60-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b60`, then log `ls -d $G/b60` (it must say `No such file or directory`). After a failed push, delete only `$G/b60/target`, `$G/b60/bin` and `$G/b60/dl`, keep the rest and log `du -sh $G/b60`. Last line: `B60 DONE`, with the VM, each job's verdict and Grok's weekly %.
