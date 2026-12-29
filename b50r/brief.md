# GROK-B50R: Mac rows of three pane drafts (#387, #388, #386) in Ghostty and iTerm2 at 1x, VM-A now, Tue 29 Dec 2026 (B50 with the rig fixed: every window inside the screen)

Repo https://github.com/tileshq/tiles. **VM-A only, now** (VM-B runs b49r). Close every window first. No model, no sign-in to any app, never type a password. This brief and its rig files come from branch `scratch/grok-b50r-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

Three draft pull requests, each at an exact head, each built from source (plain `--profile pane` build; `tiles pane` exists only in builds with debug assertions):

| Job | Branch | PR and head to build | Row | Terminal |
|---|---|---|---|---|
| `A387g` (first) | `scratch/grok-b50r-A387g` | https://github.com/tileshq/tiles/pull/387 at `d710fe0c544dd85b94ad0cd776d45cef0c63cf49` | Option sent as Alt: Alt-] and then `q` closes the pane | Ghostty, `--macos-option-as-alt=true` |
| `P387g` | `scratch/grok-b50r-P387g` | #387, the same head | A paste with bracketed paste off still types keys | Ghostty |
| `T388` | `scratch/grok-b50r-T388` | https://github.com/tileshq/tiles/pull/388 at `fb4eafd6b43b20666a8aaa5a2f9d4d3b0724311d` | A click on a table's total row says `the total row takes no highlight` and highlights nothing | Ghostty |
| `Z388` | `scratch/grok-b50r-Z388` | #388, the same head | A dashboard scrolled to its end stays there through a font-size change | Ghostty |
| `S386` | `scratch/grok-b50r-S386` | https://github.com/tileshq/tiles/pull/386 at `0a9fae6396d3fe9ae9bbd4b534554332926e2309` | First-screen stills at 83x45, 124x45 and 81x45 on the 1x screen | Ghostty, non-native fullscreen |
| `A387i` (last) | `scratch/grok-b50r-A387i` | #387, the same head | Option sent as Alt (Esc+): Alt-] and then `q` closes the pane | iTerm2 |

Not in this batch: #386's still on a Retina display (the VM's screen is 1x), #389's rows, and the owner's own look at #386.

## Files (from `scratch/grok-b50r-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b50r/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's and b47's) |
| `b50r/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, b49r's copy: B50's plus `vis`, `fits`, `place` and the Swift `vf` (the screen's visible frame); it works for any batch name in `B` |
| `b50r/rig/keys.py` | `539073c557ee4f9e011b8af39395eb352ad7647231c8976d169ac2a659edbbeb` | reads what the terminal sends for a key and writes it as hex |
| `b50r/rig/pad.sh` | `b53d2a9a5a7497061e1e6969fdedfc7155de8b288168eb6ee763e92a6474bec0` | Ghostty paddings for an exact grid in a fullscreen window |
| `b50r/rig/total.json` | `5d181840ebb3c693470f6c7b51d5083ff987504441d8b6a804f0043945ca2e63` | a table card with a total row (#388's own test table) |
| `b50r/rig/iterm-escplus.json` | `089be9e1fd4ff1c5d0603a82cdfac821ef7ed6767d408646289bb482a1bc21dc` | an iTerm2 dynamic profile whose Option keys send Esc+ |

Copy them to `$G/b50r/rig/` and check them. A mismatch stops the job that uses the file.

## B50R is B50 with its windows fixed (read this first)

B50 was never run. B47 on this VM showed that our rig asked for windows the screen cannot hold. B50R keeps B50's jobs, their order and their pass rules. It changes only the Ghostty window widths (160 columns became 150), adds a check that every window lies inside the screen, and ends by deleting `$G/b50r`. No B50 row script ended in `exec tiles` (the pane runs end `sleep 600`, A387i ends in a shell), so none needed the B47 `exec` fix.

**The screen.** The VM's display is 1280x800 points at 1x. The menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window can use at most 1280x699 pt, from y = 30 to y = 729: B47's Ghostty windows opened at 0,30, and every ask for 40 or 50 rows was given 699 pt. A Ghostty window at its default font (cell 8x17 at 1x) is `cols x 8 + 4` pt wide and `rows x 17 + 36` pt tall (B47: 120x39 was 964x699, 100x39 was 804x699). So B50's 160 columns needed 160 x 8 + 4 = 1284 pt, 4 pt wider than the screen. 39 rows (699 pt) is the tallest window that fits; Ghostty gives no more.

**Measure it on the VM.** In each job's driver shell, after sourcing `rc1.sh`, run `vis` once. It logs `screen <SW>x<SH>, visible frame <VW>x<VH> at <VX>,<VY>`; expected `screen 1280x800, visible frame 1280x699 at 0,30`. Put it in `results.txt`. After every window opens, run `fits $P <run>` (`$PI` for iTerm2). It logs `fits …` or `OVER THE SCREEN …`; a window over the screen makes that run VOID (rig), never FAIL. S386's fullscreen windows are the exception: they are the screen itself (see S386).

| Run | Terminal and font | Asked | Window (pt) | Fits 1280x800 (frame 1280x699 at 0,30)? | Rows the check needs, and why |
|---|---|---|---|---|---|
| A387g | Ghostty, default font (cell 8x17) | 150x39 | 150 x 8 + 4 = 1204 by 39 x 17 + 36 = 699, at 0,30 | x: 0 + 1204 <= 1280; y: 30 + 699 = 729 <= 729 | no count of its own: the pane must draw (its trace's `write … kind=first`); the check reads keys |
| P387g | as A387g | 150x39 | 1204x699 at 0,30 | as A387g | as A387g |
| T388 | as A387g | 150x39 | 1204x699 at 0,30 | as A387g | the table card whole, its total row included (4 rows of `total.json`); step 1 makes a cut table VOID (fixture) |
| Z388 | as A387g | 150x30 | 1204 by 30 x 17 + 36 = 546, at 0,30 | x: 1204 <= 1280; y: 30 + 546 = 576 <= 729 | 30 rows, the rows #388's own test uses (`zoom_at_end.rs:33`, 30x160 at 16x32 cells): the page must be taller than the view at the start; step 1 makes it VOID (size) if not. 150 columns lay the dashboard out narrower than 160, so its page is no shorter |
| S386-probe | as A387g | 100x30 | 804x546 at 0,30 | yes | none: it reads the cell size |
| S386-83, -124, -81 | Ghostty non-native fullscreen, default font | an 83x45, 124x45 or 81x45 grid, by `pad.sh` paddings | the whole screen, 1280x800 at 0,0 (menu bar and Dock hidden) | it is the screen: 83 x 8 = 664, 124 x 8 = 992 and 81 x 8 = 648 <= 1280; 45 x 17 = 765 <= 800 | exactly 45 rows: #386's first-screen case |
| A387i | iTerm2's own new window, default profile font | iTerm2's default size | `fits $PI A387i`; if it is not inside the frame, `place $PI 800 500` | after `place`: 0 + 800 <= 1280; 30 + 500 = 530 <= 729 | no count of its own: as A387g |

150 columns, not 160: 160 is 4 pt too wide, and 150 leaves 76 pt to spare (159 would leave 4). No check here reads the 160th column: A387g, P387g and T388 judge keys, a paste and a click on a card, and Z388 judges where the view stands on its page.

## Step 0: heads, screen, auth, Grok %

- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/387/head refs/pull/388/head refs/pull/386/head`. Build and run the three shas in the table above even if a PR head has moved, and log the new sha next to the pinned one. Every result line then says `at <pinned sha8>, PR head now <new sha8>`.
- **Screen:** log `system_profiler SPDisplaysDataType | grep -E 'Resolution|UI Looks like|Retina|Main Display'`. Expected: one display, `1280 x 800`, no `Retina`. Then `vis` (`rc1.sh`) and log its line: it must agree (`screen 1280x800`). Write the width and height in points as `SW` and `SH` in `results.txt`; S386 sets them as shell variables in its own driver shell. A Retina display: log it; then S386's stills are not 1x stills, so S386 is VOID (screen).
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b50r-token-check` and delete it. If auth cannot be restored: run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b49r-*`, nor `scratch/grok-b50-brief`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`);
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b50r/rig/guard.sh` to `$G/b50r/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b50r/guard.sh <clone> $G/b50r/out/<job>-dropped.txt`.
     3. If the list is not empty, append its lines to `results.txt`. They hold file names and pattern numbers only (P1 = the first pattern in the list … P6 = the last), never a pattern itself.
     4. `git add results.txt` and run the guard again.
     5. Commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch. Say so in the chat.
   - If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files. The stills (PNG) are compressed pixels. A byte grep finds nothing real in them, and it would drop real stills by chance. They are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Plain builds** (`TILES_DESIGN_PACK` unset). Every result line says **plain build, --profile pane**.
- **Folders** (`G` = the VM user's real home): sources `$G/b50r/src/<sha8>`, one build folder `$G/b50r/target`, binaries `$G/b50r/bin/<pr>/tiles` (file name exactly `tiles`), work folders `$G/b50r/ws/<run>`, `HOME=$G/b50r/home` (made empty once, before the first job, and shared by all jobs), output `$G/b50r/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in the job's driver shell, `G=<real home>; B=b50r; JOB=<job>; . $G/b50r/rig/rc1.sh`. It sets `O=$G/b50r/out/<job>` and builds its Swift helpers into `$G/b50r/h` once (`m`, `wid`, `dlg`, `br`, `wl`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `get_geom`, `vis`, `fits`, `place` and `stopapp` (it also builds `vf` for `vis`). Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`. Also define this one in the driver shell:

  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, and read them back:
  - `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`;
  - `defaults write com.mitchellh.ghostty SUAutomaticallyDownloadUpdates -bool false`;
  - `defaults write com.mitchellh.ghostty SUHasLaunchedBefore -bool true`.
  Log Ghostty's version (`defaults read /Applications/Ghostty.app/Contents/Info CFBundleShortVersionString`).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `kc 119` is End; `chord "]" "option down"` is Option-]; `chord "-" "command down"` and `chord "=" "command down"` are Cmd+- and Cmd+=; `chord v "command down"` is Cmd+V. Never `osascript` with `tell application "Ghostty"`, `"iTerm"` or `"Terminal"`.
- **Pointer** with `$G/b50r/h/m` (`m x y` moves, `c x y` clicks), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point in screen points.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty or for iTerm2 from iterm2.com, only when the dialog names that app ("“<App>” is an app downloaded from the Internet. Are you sure you want to open it?"); log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time, in every job. It does not make a run VOID by itself. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog instead of the window, that run is VOID and may be run again once, from its first step, after `rm -rf $G/b50r/ws/<run>` (so no file of the first try is read again; keep the first try's stills and trace under new names).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Don't Allow** on iTerm2's local-network prompt; **Don't Check** on iTerm2's "Check for updates automatically?" sheet.
- **iTerm2's first-run sheets:** if its locale sheet shows, click **OK** with a UTF-8 locale (en_US.UTF-8); if "Tips of the Day" shows, click **No**. Those two clicks are allowed; log each with a still before and after. Any other sheet: VOID (rig), no click.
- A prompt that asks to let a process paste from, or read, other apps' data in P387g: **Don't Allow**; P387g is then VOID (privacy), not FAIL.
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build (once, before the first job)

```
mkdir -p $G/b50r/src $G/b50r/bin $G/b50r/home $G/b50r/out
for N in 387:d710fe0c544dd85b94ad0cd776d45cef0c63cf49 388:fb4eafd6b43b20666a8aaa5a2f9d4d3b0724311d 386:0a9fae6396d3fe9ae9bbd4b534554332926e2309; do
  P=${N%%:*}; H=${N#*:}
  git fetch origin "+refs/pull/$P/head:refs/remotes/origin/pr/$P"      # full fetch, never --depth
  git cat-file -e "$H^{commit}" || git fetch origin "$H"               # the pinned sha, if the PR head moved
  git worktree add --detach $G/b50r/src/${H:0:8} $H
  ( cd $G/b50r/src/${H:0:8} && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b50r/target cargo build --profile pane -p tiles-cli --locked )
  mkdir -p $G/b50r/bin/$P && cp $G/b50r/target/pane/tiles $G/b50r/bin/$P/tiles
done
```

Run it in your existing clone of the repo. Log for each head: `git -C $G/b50r/src/<sha8> rev-parse HEAD` (it must be the pinned sha), the build's wall time and exit code, `$G/b50r/bin/<pr>/tiles --version` and `shasum -a 256 $G/b50r/bin/<pr>/tiles`. A head that cannot be fetched or built: its jobs are **NOT RUN** (say why); the other heads go on. The three builds share one build folder, so the second and third are quick.

## Row scripts

Every window's row script, `$G/b50r/<run>.sh`, starts with these lines, with `<run>`, `<job>`, `<pr>` and `<sha8>` filled in from the job:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b50r/ws/<run>; R=$G/b50r/rig; O=$G/b50r/out/<job>
mkdir -p $W/cache $O && cd $W
export HOME=$G/b50r/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export T=$G/b50r/bin/<pr>/tiles S=$G/b50r/src/<sha8>
tty > tty.txt; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|TERM|TERM_PROGRAM)=' > env.txt
```

Make each row script executable (`chmod 755 $G/b50r/<run>.sh`): Ghostty's `-e` runs the file itself. Each job below gives the lines that follow. A pane run's lines end like this, so `exit.txt` appears only when the pane has ended:

```
$T pane <file> --trace $O/<run>-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
```

`TILES_SCALE=1` because the VM's screen is 1x and a bare `tiles pane` takes its scale only from `TILES_SCALE`.

**The pane's trace** (`--trace`) has one line per event, `<ms> <event> <fields>`: `start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`, `size waited_ms=<w> rows=<r> cols=<c>`, `read bytes=<b> reports=<k>`, `paste bytes=<b> cut=<yes|no>`, `escape waited_ms=<w>`, `alt waited_ms=<w>`, `winch size=<rows>x<cols>`, `begin update=<n> kind=<first|hover|click|resize|scroll|…>` and `write update=<n> kind=<kind> bytes=<b> cards=<k>`.

**Every Ghostty pane run** must show `start terminal=ghostty pixels=yes cell=8x17 scale=1` (`cell=8x16` is also fine; log which). Any other `terminal`, `pixels=no`, or another cell size makes that run **VOID (rig)**: push the trace and `env.txt`.

## Opening a Ghostty window (A387g, P387g, T388, Z388)

```
$G/b50r/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> <extra> -e $G/b50r/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

- `size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise the run is VOID (size), with a still. (On this 1280x800 screen a Ghostty window stops at 39 rows and 159 columns; no normal window here asks for more than 150x39.)
- If `P` is empty (the app was slow, or a dialog came first), run `prompts_now <run>-open`; after any allowed click, run `P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty)` again (the `snap` file still holds). Still empty after 10 s: the run is VOID.
- Before typing, check `frontpid` is `$P`; if not, click once on the window's title bar with `$G/b50r/h/m c <x> <y>`, move the pointer back to the menu bar, and check again. Two misses: the run is VOID.
- Take window stills with `still <run>-<step> $P`. Close the window with `stopapp $P` once its stills are taken.

## Job A387g: Option sent as Alt, Alt-] and then `q`, in Ghostty (#387)

`$G/b50r/A387g.sh` = the row header (`<run>` = `A387g`, `<job>` = `A387g`, `<pr>` = `387`, `<sha8>` = `d710fe0c`), then:

```
python3 $R/keys.py $W/alt-readback.txt 30
$T pane $S/fixtures/pane/dashboard.json --trace $O/A387g-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
```

1. Open it at 150x39 with `<extra>` = `--macos-option-as-alt=true`. `prompts_now A387g-window`.
2. **Readback:** wait for `$G/b50r/ws/A387g/alt-readback.txt.ready` (up to 20 s). Check `frontpid`, then `chord "]" "option down"`. Wait for `$G/b50r/ws/A387g/alt-readback.txt` (up to 10 s) and log its line. Still `A387g-1-readback`.
   - Expected `1b 5d` (ESC and `]`: Option is sent as Alt).
   - Anything else (`e2 80 98` is the character Option-] types without Alt; `nothing` is no key): **A387g VOID (setup)**. Close the window by its pid and go to P387g.
3. `paneup $O/A387g-trace.txt`; then wait 2 s. Still `A387g-2-pane`. Log the trace's `start` and `size` lines (the Ghostty rule above).
4. `chord "]" "option down"`. Wait 1 s. Still `A387g-3-alt`. Log every trace line written since step 3.
5. `typ q`. Wait up to 5 s for `$G/b50r/ws/A387g/exit.txt`. Still `A387g-4-q`. Log `exit.txt` and every trace line from step 4 on.
- **PASS:** `exit.txt` reads `pane exit 0` within 5 s of the `q`; and the trace has, in this order, a `read bytes=2 reports=0` line (step 4's ESC and `]`), an `alt waited_ms=<w>` line with `<w>` 40 or more, and a `read bytes=1 reports=0` line (the `q`). If ESC and `]` came as two `read bytes=1` lines, that is still the Alt-] read: log it and judge the rest.
- **FAIL:** no `exit.txt` 5 s after the `q` (the pane stopped reading after Alt-]). Then press Control-C (`chord c "control down"`), wait 3 s, still `A387g-5-ctrl-c`, and log whether `exit.txt` came (main's fault reads again after Control-C). Any other outcome where the pane quits but the PASS lines are not all there (no `alt` line, or `<w>` under 40) is also FAIL: log the lines.
- Close the window by its pid.

## Job P387g: a paste with bracketed paste off still types keys, in Ghostty (#387)

Bracketed paste (mode 2004) is on while the pane runs. To turn it off as a terminal without it would be, the driver writes `ESC [ ? 2004 l` to the pane's own terminal, which Ghostty reads as if the pane had sent it. The paste is then a real Cmd+V paste of the text `q`, which the pane must read as the key `q` and quit.

`$G/b50r/P387g.sh` = the row header (`<run>` = `P387g`, `<job>` = `P387g`, `<pr>` = `387`, `<sha8>` = `d710fe0c`), then:

```
$T pane $S/fixtures/pane/dashboard.json --trace $O/P387g-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
```

1. In the driver shell: `printf q | pbcopy; log "pbcopy exit $?"`. Never run `pbpaste`. A privacy prompt here: Don't Allow (allowed list), P387g VOID (privacy).
2. Open it at 150x39 (`<extra>` empty). `paneup $O/P387g-trace.txt`; wait 2 s. Still `P387g-1-pane`. Log the `start` and `size` lines.
3. **Bracketed paste on** (as the pane set it): check `frontpid`, `chord v "command down"`. Wait 2 s. Still `P387g-2-paste-on`. Log every trace line since step 2.
   - **PASS (on):** a `paste bytes=1 cut=no` line, and no `exit.txt`: the paste was one event and dropped whole.
   - A `paste` line with another byte count: the pasteboard did not hold `q`. P387g VOID (rig).
   - `exit.txt` here: the paste was typed as keys with bracketed paste on. Log it as **FAIL (on)**, skip step 4, close the window.
4. **Bracketed paste off:** in the driver shell, `TT=$(cat $G/b50r/ws/P387g/tty.txt); printf '\033[?2004l' > "$TT"; rc=$?; log "2004l to $TT exit $rc"` (a non-zero `rc`: P387g VOID (rig)). Do not touch the window in between. Wait 1 s. Check `frontpid`, then `chord v "command down"`. Wait up to 5 s for `exit.txt`. Still `P387g-3-paste-off`. Log `exit.txt` and every trace line from step 3 on.
   - **PASS (off):** `exit.txt` reads `pane exit 0` within 5 s, and the trace after step 3's `paste` line has a `read bytes=1 reports=0` line and no second `paste` line: the pasted `q` was read as the key `q`.
   - **VOID (rig):** a second `paste bytes=1` line, whatever the pane did next (bracketed paste was still on). If the pane is still open, type `q` to close it. A Ghostty paste-warning window also makes it VOID: log its text, close the window by its pid.
   - **FAIL:** no `paste` line and no `exit.txt` 5 s after the Cmd+V (the paste was lost), or another effect. Type `q`, log what happened.
- **P387g PASS** = PASS (on) and PASS (off). Close the window by its pid.

## Job T388: a click on a table's total row (#388)

`$G/b50r/T388.sh` = the row header (`<run>` = `T388`, `<job>` = `T388`, `<pr>` = `388`, `<sha8>` = `fb4eafd6`), then the pane lines with `<file>` = `$R/total.json` (one table, `Revenue by region`: rows `Germany` 4, `France` 3, `Spain` 2, and the total row `All regions` 9).

1. Open it at 150x39. `paneup $O/T388-trace.txt`; wait 2 s. Still `T388-1-off`. Log the `start` and `size` lines, and the table card's box in still pixels. A refused or cut-off table: T388 VOID (fixture).
2. **Hover the total row:** rest the pointer on the middle of the `All regions` row's label (`$G/b50r/h/m m <x> <y>`). Wait 1 s. Log the status line (the pane's bottom row) and any tooltip. Still `T388-2-total-hover`.
   - **PASS:** the status line offers no `click to focus`.
3. **Click it:** `$G/b50r/h/m c <x> <y>` at the same point, then move the pointer to the menu bar (`m 640 5`), wait 1 s. Still `T388-3-total-click`. Log the status line and the trace lines of the click.
   - **PASS:** the status line holds `the total row takes no highlight`, and holds neither `kept its picture` nor `highlighted`; no row of the table takes the accent colour. Compare the table card with `T388-1-off` by eye and log `no visible change` or what changed (a tooltip left on the card does not count: log it).
   - **FAIL:** a focus (a row in the accent colour, or `1 value highlighted`), `kept its picture`, or no words at all.
4. **A row the total adds up:** rest on the middle of the `Germany` row's label, wait 1 s, log the status line (expected `click to focus Germany`), still `T388-4-germany-hover`. Click there, move to the menu bar, wait 1 s, still `T388-5-germany`. Log the status line.
   - **PASS:** the status line holds `1 value highlighted`, and the `Germany` row takes the accent colour.
5. **The total row again:** rest on `All regions`, click, move to the menu bar, wait 1 s. Still `T388-6-total-clear`. Log the status line.
   - **PASS:** the status line holds `the total row takes no highlight, highlight cleared`, and not `kept its picture`; the `Germany` row is back to its colour in `T388-1-off` (compare by eye; log `no visible change` or what changed).
6. `typ q`. Close the window by its pid.
- **T388 PASS** = steps 2-5 PASS.

## Job Z388: End stays at End through a font-size change (#388)

`$G/b50r/Z388.sh` = the row header (`<run>` = `Z388`, `<job>` = `Z388`, `<pr>` = `388`, `<sha8>` = `fb4eafd6`), then the pane lines with `<file>` = `$S/fixtures/pane/tall-dashboard.json`. The pointer stays on the menu bar for the whole job.

The status line counts the cards below the view as `↓ <N> more cards` (`↓ 1 more card`; on a narrow pane it shortens to `↓ <N> more` or `↓ <N>`). A page at its foot, or one shown whole, shows no `↓`.

1. Open it at 150x30. `paneup $O/Z388-trace.txt`; wait 2 s. Still `Z388-1-top`. Log the status line. Expected a `↓ <N>` count. No `↓` at all: the page fits the window; Z388 VOID (size), with `size.txt`.
2. `kc 119` (End). Wait 1 s. Still `Z388-2-end`. **PASS:** no `↓` in the status line, and the page's last card ends on the last row above the status line.
3. **One step:** `chord "-" "command down"` once, wait 2 s, still `Z388-3-down1`; then `chord "=" "command down"` once, wait 2 s, still `Z388-4-up1`.
4. **Three steps:** `kc 119` (End) once more, then `chord "-" "command down"` three times, 1 s apart; wait 2 s; still `Z388-5-down3`. Then `chord "=" "command down"` three times, 1 s apart; wait 2 s; still `Z388-6-up3`.
5. Log every `winch`, `begin update=<n> kind=resize` and `kind=scroll` line of steps 3-4, and the status line of each still. Run `fits $P Z388-font` after step 4: a font step must not grow the window over the screen (OVER THE SCREEN: Z388 VOID (rig)).
- **PASS:** in each of `-3` to `-6`, either the page is taller than its view and the view is at its foot (no `↓` in the status line, and the last card ends on the last row above it), or the page fits whole at that font size (no `↓`, the first card at the top; say so). `-4-up1` and `-6-up3` are back at the start size (the last `winch` reads `size=30x150`, give or take as `size.txt`) and show the same cards as `-2-end`, with no `↓`.
- **FAIL:** any of `-3` to `-6` with a `↓ <N>` count in the status line, or the view at the page's top while the page is taller than its view.
- **Z388 PASS** = step 2 PASS and the PASS line above for `-3` to `-6`.
- `typ q`. Close the window by its pid.

## Job S386: first-screen stills at 83x45, 124x45 and 81x45 on the 1x screen (#386)

A Ghostty window on this screen stops at about 39 rows, so these runs open Ghostty in non-native fullscreen (the whole 1280x800 screen, menu bar and Dock hidden) with window paddings that leave exactly the grid asked. The pane sees only the grid and its cell size, so the first screen is the one an 83x45 window would show.

`$G/b50r/<run>.sh` for `<run>` = `S386-probe`, `S386-83`, `S386-124` and `S386-81` = the row header (`<job>` = `S386`, `<pr>` = `386`, `<sha8>` = `0a9fae63`), then the pane lines with `<file>` = `$S/fixtures/pane/seven-cards.json` (a heading and seven cards: three scorecards, a trend, a bar chart, a churn line and a table).

1. **Probe the cell:** open `S386-probe` as a normal window at 100x30 (the Ghostty steps above). `paneup`, then log its `start` line: `cell=<CW>x<CH>`. Log `CW` and `CH` (expected 8 and 17). `typ q`, close by pid. Then, in the S386 driver shell, set all four as shell variables: `SW=<from step 0> SH=<from step 0> CW=<from the probe> CH=<from the probe>`, and log `echo $SW $SH $CW $CH`.
2. **Each run**, in this order: `S386-83` (83 45), `S386-124` (124 45), `S386-81` (81 45):
   ```
   X=$(bash $G/b50r/rig/pad.sh <cols> <rows> $CW $CH $SW $SH); log "<run> paddings $X"
   $G/b50r/h/m m 20 400           # the pointer into what will be the left padding; do not move it again until the window is closed
   snap <run>
   open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --fullscreen=true --macos-non-native-fullscreen=true --window-padding-balance=false $X -e $G/b50r/<run>.sh
   sleep 4; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
   log "<run> geometry $(get_geom $P)"   # a fullscreen window is the screen: expect 0, 0, $SW, $SH
   ```
   - Run the `X=` line first and check `pad.sh` exited 0 and `X` starts with `--window-padding-x=` before the `open`. `too big`: that run is VOID (screen). A `usage` line: a variable is empty; set it and run the `X=` line again.
   - A Ghostty window listing configuration errors: log its text; every S386 run is VOID (rig).
   - Log the geometry line (expected `0, 0, 1280, 800`, the screen). A window that reaches past the screen (x or y below 0, or x + width over `SW`, or y + height over `SH`) makes that run VOID (rig). `fits` does not apply here: a fullscreen window hides the menu bar and the Dock, so it is larger than the visible frame by design.
3. `paneup $O/<run>-trace.txt`. The trace's `size` line must read `rows=45 cols=<cols>` exactly (and `size.txt` the same).
   - If it does not, close the window by its pid and open it once more (the same `snap`, `open` and `newpid` lines) with each padding changed by half a cell per row or column of difference, rounded away from zero: x padding + (got cols − asked cols) × `CW` / 2, y padding + (got rows − asked rows) × `CH` / 2 (a positive difference makes the padding larger, a negative one smaller; for example one row short on 17 px cells is y padding − 9). Log both tries. A second miss: that run is VOID (size).
4. Check `frontpid` is `$P` before every key of this run. The title-bar click of the Ghostty steps does not apply here (a fullscreen window has no title bar, and the pointer must not move): a miss makes that run VOID (focus). Wait 2 s. `whole <run>-1-first`. Log the status line, and the trace's `start`, `size` and first `write` lines.
5. `kc 119` (End). Wait 1 s. `whole <run>-2-end`. Log every trace line written since step 4.
6. `typ q`. Close the window by its pid (`stopapp $P`); the menu bar and Dock come back.
- **PASS, S386-83 and S386-124:** in `-1-first`, the heading and all seven cards show, each whole (no card cut at the foot of the view), nothing overlapping, and no `↓` in the status line; after End the trace has no new `kind=scroll` update and `-2-end` shows the same screen.
- **PASS, S386-81:** at 81 columns the page is not fitted to the screen and scrolls, by design. In `-1-first` the status line shows a `↓ <N>` count (in any of its forms; log it), and cards are cut only at the view's bottom edge; nothing overlaps. After End the trace has a `kind=scroll` update, and `-2-end` shows the page's foot with the table whole.
- **FAIL:** for 83 or 124, a card cut off or missing on the first screen, a `↓` in the status line, or a scroll at End; for any run, overlapping cards or text.
- If a tooltip or a focus shows in a still (the pointer was not to move), log it; the still still counts unless the tooltip covers where a card ends.
- **S386 PASS** = all three runs PASS. fm-vps compares the stills with the PR's own pictures; Grok only takes and describes them.

## Job A387i: Option sent as Alt (Esc+), Alt-] and then `q`, in iTerm2 (#387)

iTerm2's Option key types characters unless its profile says Esc+. This job adds a dynamic profile with both Option keys on Esc+, makes it the default for new windows, and takes both away again at the end.

1. **iTerm2:** if `/Applications/iTerm.app` is missing, `brew install --cask iterm2`. Log its version (`defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString`). `snap iterm-pre`: if a row with `iTerm.app/Contents/MacOS/iTerm2` is already there, it is not yours: log it, leave it alone, and write `A387i NOT RUN: an iTerm2 not started by this job is running` (its preferences would not be ours to change).
2. **The profile:**
   ```
   D="$G/Library/Application Support/iTerm2/DynamicProfiles"; mkdir -p "$D"
   cp $G/b50r/rig/iterm-escplus.json "$D/grok-b50r-escplus.json"
   defaults read com.googlecode.iterm2 "Default Bookmark Guid" > $O/default-guid-before.txt 2>&1; log "default guid before: $(cat $O/default-guid-before.txt)"
   defaults write com.googlecode.iterm2 "Default Bookmark Guid" -string grok-b50r-esc-plus
   log "default guid now: $(defaults read com.googlecode.iterm2 'Default Bookmark Guid')"
   ```
3. **Open:** `$G/b50r/h/m m 640 5` (the pointer on the menu bar for the whole job); `snap iterm; open -na /Applications/iTerm.app; sleep 8; PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2); psrow $PI`. `prompts_now A387i-window` (the iTerm2 sheets in the allowed list). Wait 5 s, then `chord n "command down"` for a fresh window, opened after the dynamic profile has loaded. Wait 3 s; `fits $PI A387i`, and if it is not inside the frame, `place $PI 800 500` (log both). Check `frontpid` is `$PI` (and again before every key of the job); a miss makes A387i VOID (focus), since the pointer stays on the menu bar. Type with `ty`: `bash $G/b50r/A387i.sh`.
   `$G/b50r/A387i.sh` = the row header (`<run>` = `A387i`, `<job>` = `A387i`, `<pr>` = `387`, `<sha8>` = `d710fe0c`), then:
   ```
   python3 $R/keys.py $W/alt-readback.txt 30
   $T pane $S/fixtures/pane/dashboard.json --trace $O/A387i-trace.txt
   echo "pane exit $?" | tee $W/exit.txt
   exec /bin/bash --noprofile --norc -i
   ```
4. **Readback:** as A387g step 2, with `A387i` in place of `A387g` in every path and still name (`$G/b50r/ws/A387i/alt-readback.txt.ready`, then `…/alt-readback.txt`; `still A387i-1-readback $PI`). Expected `1b 5d`. Anything else: **A387i VOID (setup)**: go to step 7.
5. `paneup $O/A387i-trace.txt`; wait 2 s; still `A387i-2-pane`. Log the trace's `start` and `size` lines (`terminal=` names iTerm2; its `pixels` and `cell` are logged only, not judged).
6. As A387g steps 4 and 5: `chord "]" "option down"`, wait 1 s, still `A387i-3-alt`; `typ q`, wait up to 5 s for `$G/b50r/ws/A387i/exit.txt`, still `A387i-4-q`. Log the trace lines. **PASS** and **FAIL** exactly as A387g.
7. **Put iTerm2 back**, whatever the verdict: `stopapp $PI`; `rm "$D/grok-b50r-escplus.json"`; if `default-guid-before.txt` held a guid, `defaults write com.googlecode.iterm2 "Default Bookmark Guid" -string <that guid>`, otherwise `defaults delete com.googlecode.iterm2 "Default Bookmark Guid"`. Log the read-back value (or its "does not exist" line).

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b50r/out`, `$G/b50r/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b50r-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b50r/push/<job>` (never the build clone, never `$G/b50r/out`): copy the job's files into it from `$G/b50r/out/<job>` and `$G/b50r/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the job's row scripts, the rig files it used, every trace, `size.txt`, `env.txt`, `tty.txt`, `exit.txt`, `alt-readback.txt`, `prompts.txt`, `log.txt` and every still. Each job's `results.txt` holds:
- step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary; **plain build, --profile pane**;
- every rig file's sha256;
- the terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, the trace's `size` line); S386's paddings and tries; A387i's profile and default-guid lines;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force` each `$G/b50r/src/<sha8>`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b50r-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b50r`, then log `ls -d $G/b50r` (it must say `No such file or directory`). After a failed push, delete only `$G/b50r/target` and `$G/b50r/bin`, keep the rest (`out`, `ws`, `push` and the stills) and log `du -sh $G/b50r`. Last line: `B50R DONE`, with each job's verdict and Grok's weekly %.
