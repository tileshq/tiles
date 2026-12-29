# GROK-B62: VS Code with images off and on (SAI-496), on #468's head and on main as the control, VM-B, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-A runs GROK-B61); close every window you opened before (leave windows you did not open, log them). **No sign-in of any kind** (no GitHub, Microsoft or Copilot account in VS Code, no coding tool); never type a password. This brief and its rig files come from branch `scratch/grok-b62-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job (in this order) | Branch | Build | VS Code `terminal.integrated.enableImages` | Expected |
|---|---|---|---|---|
| `V1F` | `scratch/grok-b62-V1F` | #468 head | `false` (VS Code's default) | each card drawn **as text**, no blank block |
| `V1M` | `scratch/grok-b62-V1M` | main (control) | `false` | blank blocks (the fault #468 fixes) |
| `V2F` | `scratch/grok-b62-V2F` | #468 head | `true` | cards drawn as pictures at their true cell size; no grey hatched area |
| `V2M` | `scratch/grok-b62-V2M` | main (control) | `true` | pictures (on this 1x screen at the same size as V2F, see the limit) |

- #468 is https://github.com/tileshq/tiles/pull/468 at `2771c55894ee4797d49d888f1d56b76a431757af` ("show VS Code cards as text with images off, at the true cell"). Main is `d597246b63bc4796d7fd205eedbb6c08a899b878`.
- **The limit, on this VM:** the screen is 1x, so VS Code's cell reply in CSS pixels equals device pixels. The 2x half of the fault (a card laid out half as wide and stretched on a Retina Mac) **cannot show here**: V2F and V2M are expected to give the same card size. V2 here checks that cards draw at a cell that matches the window (no stretch), and the hatched area. The Retina check goes to a person's Mac.
- Each row draws two cards with the stand-in S3 (no model): a line chart (`line.json`), then the 8-card dashboard (`fixtures/pane/dashboard.json`), under `tiles run codex` (S3 is put on PATH as `codex`).

**Time box:** about 70 minutes.

## Files (from `scratch/grok-b62-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b62/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b61's) |
| `b62/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` |
| `b62/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers (sourced only) |
| `b62/rig/s3.py` | `ab5a9643a5897701a7d3a757fbd83c5cfd2a806b8780401c67001b52f5586941` | stand-in S3 (b26's): runs `$T mcp`, calls `chart` with `$CARD_JSON`, prints the block, then reads keys (`q` = quit); logs to `$W/s3-log.txt`, writes `$W/card-id.txt` |
| `b62/rig/line.json` | `bd94581fa783dac0489bbc22851bb1da9412d101fc113eb873fb082663b93e4e` | a line chart of 8 weeks (made-up data) for S3 |

Copy them to `$G/b62/rig/` and check them. A mismatch stops the batch. `guard.sh` goes to `$G/b62/guard.sh` too (see the push guard).

**The screen.** 1280x800 points at 1x; the menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729.

| Window | App | Asked | Size (pt) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols | Needed |
|---|---|---|---|---|---|---|
| every row | VS Code, terminal in the editor area | `place $PV 1280 699` | 1280 x 699 at 0,30 | x 0 + 1280 = 1280 <= 1280; y 30 + 699 = 729 <= 729 | about 40 x 170 (logged by `tput`) | at least 30 rows and 100 columns |

## Step 0: heads, screen, auth, Grok %

- **VM:** log that this is VM-B and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/468/head`. Build the pinned shas even if a head has moved, and log the new sha next to the pinned one; every result line then says `at <pinned sha8>, head now <new sha8>`.
- **Leftovers:** log the windows and apps you did not open (Warp, Device Hub, Tips). Do not stop them.
- **Screen:** `vis`. Log `sysctl -n hw.ncpu` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b62-token-check` through the guard and delete it.
- **Grok %:** log the weekly % at the start, after each job and at the end. **The hard stop is 90%.** At 89%, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b61-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Visual Studio Code.app/Contents/MacOS/…`, `…/iTerm.app/Contents/MacOS/iTerm2`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b62/rig/guard.sh` to `$G/b62/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b62/guard.sh <clone> $G/b62/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Builds:** V1F and V2F run `$G/b62/bin/468/tiles` (**468 plain release build**); V1M and V2M run `$G/b62/bin/main/tiles` (**main plain release build**). Neither has a design pack (plain look).
- **Folders** (`G` = the VM user's real home): trees `$G/b62/src/<sha8>`; one build folder `$G/b62/target`; binaries `$G/b62/bin/<468|main>/tiles`; VS Code profiles `$G/b62/vsc/<job>/data` and `$G/b62/vsc/<job>/ext` (a fresh pair per job; never VS Code's real profile); an empty folder to open `$G/b62/vsc/<job>/folder`; work folders `$G/b62/ws/<run>`; `HOME=$G/b62/home` (made empty once); output `$G/b62/out/<job>`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b62; JOB=<job>; . $G/b62/rig/rc1.sh; . $G/b62/rig/b51.sh`. Use `rc1.sh`'s `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`. Also define:
  ```
  cardup(){ local i; for i in $(seq 60); do [ -s "$1/card-id.txt" ] && { log "S3 card $(cat "$1/card-id.txt") after $i s"; return 0; }; sleep 1; done; log "S3 printed no card in 60 s"; return 1; }
  ctrltick(){ osascript -e 'tell application "System Events" to key code 50 using control down'; log "Ctrl+backtick sent"; }
  ```
- **Keys** through System Events only: `typ q`, `ty "<line>"`, `kc 36` Return, `kc 53` Escape, `ctrltick` (Ctrl+backtick, a new terminal). Never `osascript` with `tell application "Visual Studio Code"`, `"Code"`, `"Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still.
- **Never type a password.** **Stills only.** Never kill by pattern; stop only what you started, by pid (`stopapp`). **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on a tiles binary itself** is a finding: still, full text, stop the batch and push.
- **Nothing is fetched by Tiles** here: S3 draws from files; no model, no Omni.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for VS Code only if a dialog still comes after `xattr -dr` (see install), only when it names "Visual Studio Code"; if the first click does not take, a second click on **the same dialog**. Any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps", every time; then check `frontpid`.
- **Cancel** on SecurityAgent "Keychain Not Found", and on a keychain prompt about "Code Safe Storage" or "Visual Studio Code Safe Storage" (never type a password).
- **VS Code's own UI:** no click on any sign-in, Copilot, chat, account, "Trust", extension or notification button. Close a VS Code notification toast only with Escape. A trust dialog for the empty folder: Escape only (the setting below turns trust off; if one still comes, log it).
- **In our own windows:** none needed; a click on our window's title bar when `frontpid` is wrong (once; two misses: VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Builds and VS Code (once, before the first job)

```
mkdir -p $G/b62/bin/468 $G/b62/bin/main $G/b62/home $G/b62/out/build
for N in 468:2771c55894ee4797d49d888f1d56b76a431757af main:d597246b63bc4796d7fd205eedbb6c08a899b878; do
  P=${N%%:*}; H=${N#*:}
  [ "$P" = 468 ] && git fetch origin "+refs/pull/468/head:refs/remotes/origin/pr/468"
  git cat-file -e "$H^{commit}" || git fetch origin "$H"
  git worktree add --detach $G/b62/src/${H:0:8} $H
  cd $G/b62/src/${H:0:8}
  time env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b62/target cargo build --release --locked -p tiles-cli 2>&1 | tail -3; echo "$P build exit ${PIPESTATUS[0]}"
  cp $G/b62/target/release/tiles $G/b62/bin/$P/tiles
done
```
Log for each: `rev-parse HEAD`, wall time and exit code, `--version`, `shasum -a 256`, `file`. The two binaries must differ (sha256). A build that fails: its two jobs are **NOT RUN** (last 30 lines of the error in `results.txt`).

**VS Code:** `ls -d "/Applications/Visual Studio Code.app"`; missing: `brew install --cask visual-studio-code 2>&1 | tail -5` (this Homebrew has no `--no-quarantine`). Then log `xattr -l "/Applications/Visual Studio Code.app" 2>&1`, run `xattr -dr com.apple.quarantine "/Applications/Visual Studio Code.app"; echo "xattr exit $?"`, and log `xattr -l` again (no `com.apple.quarantine` line expected). Log the version: `defaults read "/Applications/Visual Studio Code.app/Contents/Info" CFBundleShortVersionString`.

## Row scripts and VS Code's settings

**Each job's row script** `$G/b62/<job>.sh` (`chmod 755`), with `<job>` and `<bin>` filled in (`$G/b62/bin/468/tiles` for V1F/V2F, `$G/b62/bin/main/tiles` for V1M/V2M):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; R=$G/b62/rig; O=$G/b62/out/<job>; T=<bin>
mkdir -p $O && cd $G/b62
export HOME=$G/b62/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T R O
tput cols > $O/<job>-size.txt; tput lines >> $O/<job>-size.txt; tty > $O/<job>-tty.txt
env | grep -E '^(TILES_[A-Z_]*|TERM|TERM_PROGRAM|TERM_PROGRAM_VERSION|LANG|LC_ALL)=' > $O/<job>-env.txt
$T doctor > $O/<job>-doctor.txt 2>&1; $T check > $O/<job>-check.txt 2>&1; echo "check exit $?" >> $O/<job>-check.txt
for c in line:$R/line.json dash:$G/b62/src/2771c558/fixtures/pane/dashboard.json; do
  n=${c%%:*}; export W=$G/b62/ws/<job>-$n CARD_JSON=${c#*:}
  mkdir -p $W/bin $W/cache; cp $R/s3.py $W/bin/codex; chmod 755 $W/bin/codex
  export PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_TRACE=$O/<job>-$n-trace.txt TILES_COMPOSE_RECORD=$O/<job>-$n.rec
  echo "== <job> $n"; $T run codex; echo "tiles run exit $?" | tee $W/status.txt
done
exec /bin/bash --noprofile --norc -i
```

**Each job's VS Code profile**, written before VS Code starts: `$G/b62/vsc/<job>/data/User/settings.json`:
```
{
  "terminal.integrated.enableImages": <false for V1F and V1M, true for V2F and V2M>,
  "terminal.integrated.defaultLocation": "editor",
  "terminal.integrated.profiles.osx": { "grok": { "path": "/bin/bash", "args": ["<real home>/b62/<job>.sh"] } },
  "terminal.integrated.defaultProfile.osx": "grok",
  "terminal.integrated.shellIntegration.enabled": false,
  "terminal.integrated.gpuAcceleration": "auto",
  "workbench.startupEditor": "none",
  "workbench.tips.enabled": false,
  "update.mode": "none",
  "telemetry.telemetryLevel": "off",
  "security.workspace.trust.enabled": false,
  "extensions.ignoreRecommendations": true,
  "extensions.autoCheckUpdates": false,
  "chat.disableAIFeatures": true,
  "window.zoomLevel": 0,
  "window.restoreWindows": "none"
}
```
Log the file (`cat`) in `results.txt`.

## Each job (V1F, V1M, V2F, V2M, in that order)

1. `$G/b62/h/m m 640 5`. `snap <job>; open -na "/Applications/Visual Studio Code.app" --args --user-data-dir $G/b62/vsc/<job>/data --extensions-dir $G/b62/vsc/<job>/ext --new-window $G/b62/vsc/<job>/folder; sleep 10; PV=$(newpid <job> "Visual Studio Code.app/Contents/MacOS/")`; log the row (the main process: its `ppid` is 1). `prompts_now <job>-open`. `place $PV 1280 699`, `fits $PV <job>`. Whole still `<job>-0-open`.
2. `frontpid` must be `$PV`. `ctrltick`. The terminal opens in the editor area and runs the row script. Wait for the line card: `cardup $G/b62/ws/<job>-line`, then 4 s. Whole still `<job>-1-line`. Log `cat $O/<job>-size.txt` and the first 8 lines of `$O/<job>-doctor.txt`, and `grep -E 'fail|pass graphics|route' $O/<job>-check.txt`.
3. `typ q` (S3 quits; the dashboard run starts). `cardup $G/b62/ws/<job>-dash`, then 4 s. Whole still `<job>-2-dash`. If the dashboard is taller than the view, also a still after `kc 116` (Page Up) `<job>-2-dash-up` and after `kc 121` `<job>-2-dash-down` (in VS Code's terminal these scroll the agent's screen only if S3 is still running; log what they did).
4. `typ q`. Wait 3 s. Whole still `<job>-3-shell` (the shell after both runs). Log the trace files' first 6 lines each, and each card's `cols` and `rows` from `$G/b62/ws/<job>-<line|dash>/cache/cards/<id>.json`.
5. `stopapp $PV` (and by pid any VS Code helper rows this job started whose ppid is `$PV`, if they are still there after 5 s; log them).

**What each job reports, as text and with its stills:**
- The doctor's `terminal:` line, its route, the `cell size:` line, the `answers:` line, and the check's `graphics` line (V1: expected `kitty no, sixel no`; V2: `kitty yes`).
- For each card: how it shows in `-1-line` and `-2-dash`: **a picture**, **text** (the card's title and values as characters), or **a blank block** (empty rows where the card should be). For a picture: its size in the still (pixels) against the card's `cols x rows` times the cell (from the doctor), whether it looks stretched (every other x label, soft text) or not, and whether all 8 weeks are labelled on the line card. For the dashboard in V2: **is there a grey hatched area** anywhere (say where, in still pixels, and its size), or none.
- **V1F PASS:** both cards as text, no blank block; the doctor names the text route and the setting. **V1F FAIL:** a blank block or a picture.
- **V1M (control):** expected blank blocks (the fault). If V1M shows text, say so plainly: then the control does not show the fault on this VM.
- **V2F PASS:** both cards as pictures, not stretched, the card's pixel size = its `cols x rows` x the doctor's cell; no hatched area. **V2F FAIL:** stretched or half-size, a blank block, or a hatched area (name the still).
- **V2M (control):** pictures; log the same numbers. On this 1x screen V2M is expected to match V2F (see the limit); a difference is a finding: say what differs.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b62/out`, `$G/b62/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b62-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b62/push/<job>` (never the build clone, never `$G/b62/out`): copy the job's files into it from `$G/b62/out/<job>`, `$G/b62/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, the doctor file, `prompts.txt`, `log.txt`, the `ps-*` files and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, screen, `SW` and `SH`); the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and its build line (**468 plain release build** or **main plain release build**);
- every rig file's sha256; the terminal's version and how it was installed; VS Code's version, how it was installed, `xattr -l` before and after; each row's `settings.json`; the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, the trace lines); every `.rec` file;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per row and step **PASS / FAIL / VOID / NOT RUN** with what the still shows and every shell or status line as text, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. `git worktree remove --force` each `$G/b62/src/<sha8>`. Leave VS Code installed (log that it is). Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b62-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b62`, then log `ls -d $G/b62` (it must say `No such file or directory`). After a failed push, delete only `$G/b62/target` and `$G/b62/bin`, keep the rest and log `du -sh $G/b62`. Last line: `B62 DONE`, with the VM, each job's verdict and Grok's weekly %.
