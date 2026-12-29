# GROK-B51: the 29 Dec VOID rows again, with the rig fixed (T388 steps 4-5, S386 124x45 and 81x45, A387i, iTerm2 IO/I106/I218, Rex RD and RO-narrow), whichever VM is free, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **Whichever Grok VM is free** (VM-A or VM-B); close every window first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b51-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

Every job here went VOID in B48, B49R or B50R because of the rig, not the product. Each keeps its old pass rules except where this brief says what changed and why.

| Job (in this order) | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `T388` | `scratch/grok-b51-T388` | https://github.com/tileshq/tiles/pull/388 at `fb4eafd6b43b20666a8aaa5a2f9d4d3b0724311d`: B50R steps 4-5, a click on a row the total adds up, then on the total row | plain, `--profile pane` | Ghostty |
| `S386` | `scratch/grok-b51-S386` | https://github.com/tileshq/tiles/pull/386 at `0a9fae6396d3fe9ae9bbd4b534554332926e2309`: first-screen stills at 124x45 and 81x45 on the 1x screen | plain, `--profile pane` | Ghostty, non-native fullscreen |
| `I0` | `scratch/grok-b51-I0` | iTerm2's presets: no first-run sheet, LANG from the profile, doctor and check | RC v0.4.0 | iTerm2 |
| `A387i` | `scratch/grok-b51-A387i` | https://github.com/tileshq/tiles/pull/387 at `d710fe0c544dd85b94ad0cd776d45cef0c63cf49`: Option sent as Alt (Esc+), Alt-] and then `q` closes the pane | plain, `--profile pane` | iTerm2 |
| `IO` | `scratch/grok-b51-IO` | R-T3: OpenCode in iTerm2, signups line, dashboard, scroll, resize, quit | RC v0.4.0 | iTerm2 |
| `I106` | `scratch/grok-b51-I106` | R-T3 #106: no graphics answer reaches the harness as keys | RC v0.4.0 | iTerm2 |
| `I218` | `scratch/grok-b51-I218` | R-T3 #218/#225: a harness killed inside a synchronized update leaves the terminal clean | RC v0.4.0 | iTerm2 |
| `RD` | `scratch/grok-b51-RD` | Rex: a shell tab by keyboard (the fixed `rexready`), then doctor and check, once | RC v0.4.0 | Rex |
| `RO` (last) | `scratch/grok-b51-RO` | R-T4 #182: the narrow card at 35 rows by 52 columns | RC v0.4.0 | Rex |

Not in this batch: #386's 83x45 (B50R try 1 passed it, recorded by main), #386's Retina still (the owner's 30 Dec line), Warp's and Rex's start cost (WK, RK: GROK-B52), and B49R's RO-line (passed).

## Files (from `scratch/grok-b51-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b51/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b50r's) |
| `b51/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, b49r's and b50r's copy, with `vis`, `fits`, `place` |
| `b51/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | this batch's helpers: `pad` and `repad` (paddings never below 0), `settled` (a pane's settled size), `menus`, `menukey` and `press` (an app's menu keys), the fixed `rexready`, `itermprep` and `itermback` |
| `b51/rig/iterm.json` | `d1ac7e05ddfc6dee95d4dbfa9b8388e47668bf6d93345b71d5c558427601bb72` | iTerm2 dynamic profile `GROK-B51`, Guid `grok-b51`: both Option keys Esc+, locale en_US.UTF-8 |
| `b51/rig/keys.py` | `539073c557ee4f9e011b8af39395eb352ad7647231c8976d169ac2a659edbbeb` | reads what the terminal sends for a key, as hex (B50R's) |
| `b51/rig/total.json` | `5d181840ebb3c693470f6c7b51d5083ff987504441d8b6a804f0043945ca2e63` | a table card with a total row (B50R's) |
| `b51/rig/stand.py` | `b89b20bb323d5bdfe4ed72c4ed5449b0d164708f493fbfd4b9b8198f0b4db439` | B48's stand-in harness (I106) |
| `b51/rig/killme.py` | `d12ab4eb493a1b8fa04152bbbfdef44619baf9d9d582c70bfe3cb9f1e54ad40f` | B48's kill -9 stand-in (I218) |
| `b51/rig/modes.py` | `f65422284672042b4b1436d6793fe1c519216ca800eb21d04aeea876921ce6f9` | B48's terminal-mode reader (I218) |
| `b51/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` | B48's bar card (I218) |

Copy them to `$G/b51/rig/` and check them. A mismatch stops the job that uses the file. `guard.sh` goes to `$G/b51/guard.sh` too (see the push guard).

## What B51 fixes (read this first)

**1. iTerm2's first-run sheets (B48 IO, I106, I218 VOID; B50R A387i VOID).** iTerm2 3.7.10 on these VMs showed "See Tips of the Day?", the locale sheet ("No valid UNIX locale exists …"), "Check for updates automatically?" and, after the locale sheet had stood open in B50R, "Enable Python API?". Now:
- **Presets, before iTerm2 starts** (`itermprep` in `b51.sh`, once, in job I0). Every key is iTerm2 3.7.10's own, read in its source:
  - `NoSyncTipsDisabled` true and `NoSyncPermissionToShowTip` false: the Tips question and Tips never show (`sources/TIps/iTermTipController.m`, `willAskPermission`);
  - `SUEnableAutomaticChecks` false, `SUAutomaticallyUpdate` false, `SUHasLaunchedBefore` true: Sparkle's update sheet never shows;
  - `OpenNoWindowsAtStartup` true: iTerm2 opens no window of its own at start; each job opens its window with Cmd+N, after the dynamic profile has loaded;
  - the dynamic profile `rig/iterm.json`, made the default for new windows with `Default Bookmark Guid` = `grok-b51`, the same Guid as in the file (B50R wrote `grok-b50r-esc-plus` against a file that said `grok-b50-esc-plus`). Its `"Set Local Environment Vars": 2` with `"Custom Locale": "en_US.UTF-8"` makes iTerm2 set `LANG=en_US.UTF-8` itself and never ask (`sources/PTYSession/PTYSession.m`, the locale switch: the sheet comes only from the automatic mode when no locale fits the Mac's language and region).
- **Launch** with `LANG` and `LC_ALL` too: `open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8`, and every iTerm2 row script exports both.
- **Never touch iTerm2's Python API**: no `it2` tool, no script, no AppleScript to iTerm2, and nothing writes `EnableAPIServer` (it is only read and logged). In iTerm2's source the "Enable Python API?" alert comes only when something creates its API helper; a function call that times out while a sheet holds the window is one such path, so **an allowed sheet is answered within 10 s of being seen**, never left open. The alert itself is not on the allowed list: if it shows, no click (see I0).
- **Proof on this VM, in I0**, before any iTerm2 row: no sheet in 40 s from start, `LANG`, `LC_ALL` and `ITERM_PROFILE` read back in the window, doctor and check.
- If a sheet still shows, exactly these clicks are allowed: the locale sheet's **OK** with a UTF-8 locale (English (United States), UTF-8), **No** on Tips, and **Don't Check** on the update sheet. Each is logged as "preset did not hold".
- `itermback` puts iTerm2's defaults back as they were (saved by `defaults export` before any change) after the last iTerm2 job.

**2. Rex (B49R RD and RO-narrow VOID).** Rex 1.0.2 opened on its "Get Started" page; B49R's `rexready` walked it with Tab, Space, a click and Return and typed its marker into an OpenCode pane, never a shell. And with Rex's sidebar open its window would not go under 720 pt, so 35x52 was never reached (4 tries gave 64 columns), and the font steps did not show in `stty size`.
- **`rexready` is fixed in this batch's own `rig/b51.sh`** (the pinned lib `scratch/grok-mac-lib` f2e22618 is not used and not moved): Rex comes to the front with `open -a`, Cmd+T opens a tab, and the marker line also runs `stty size`; it passes only when the marker file holds `rexready-OK` **and** `stty size` wrote two numbers (a shell on a tty). Onboarding is never walked: no Tab, Space, Return or click on it.
- **The sidebar and the split, by keyboard:** `menus $PX <file>` reads Rex's own menu bar (names and key equivalents, through System Events; it clicks nothing). The sidebar's and the split's keys come from there, so nothing is guessed.
- **35x52**: the sidebar closed, then Rex's font steps (checked by `stty size`), then 510 pt wide as b18 did; if Rex will not go that narrow, one vertical split halves the width. Still no 35x52: RO-narrow moves to the owner's 30 Dec line.

**3. Ghostty runs (B50R T388 and S386; B47R).**
- **T388's points:** B50R took still pixel 63,122 for `Germany`, which is the `region` header, and so steps 4-5 judged a click on the header. Germany's row is at still pixel about 63,147, so screen point 63,177 with the window at 0,30. Every point is now checked by its hover before the click (see T388).
- **S386's size:** B50R read the size before the fullscreen window had settled (`size` 33x23, then `winch` 45x83, 30x23, 45x83), so its retry asked a y padding of -85, which Ghostty refused. Now the settled size is judged (`settled`: the last `size` or `winch` line after 3 s with none new), and `repad` never goes below 0.
- `size.txt` is written fresh for every run and every try, and copied at once to `$O/<run>-size.txt`; a retry starts with its work folder removed. Every Ghostty open line has `--window-save-state=never`.
- **A card's true size** is its picture's extent, not its drawn border: the border sits 10 px inside each side of the picture at 1x (the engine's card margin), so a `cols`-column card at cell 8x17 is a `cols x 8` px picture with a `cols x 8 - 20` px border. No job here measures it, but log any card size that way.
- **OpenCode cuts a tall card at its own view's edge, by design** (main's reading of GO in B47R: the trace showed no repaint fault). In IO a card's rows outside OpenCode's view are not drawn; that is not a strip.

**The screen.** The VMs' display is 1280x800 points at 1x. The menu bar takes the top 30 pt and the Dock the bottom 71 pt, so a window has at most 1280x699 pt, from y = 30 to y = 729. Run `vis` once per job (expected `screen 1280x800, visible frame 1280x699 at 0,30`) and `fits <pid> <tag>` after every window opens or changes size: `OVER THE SCREEN` makes that run VOID (rig), never FAIL. At 1x a point is a pixel.

| Window | Terminal, font | Asked | Size (pt = px at 1x) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols it gives | Rows and cols the check needs |
|---|---|---|---|---|---|---|
| T388 | Ghostty, default (cell 8x17) | 150x39 | 150 x 8 + 4 = 1204 by 39 x 17 + 36 = 699, at 0,30 | x 0 + 1204 = 1204 <= 1280; y 30 + 699 = 729 <= 729 | 39 x 150 | the table whole (6 card rows): any |
| S386-probe | as T388 | 100x30 | 804 x 546 | x 804 <= 1280; y 30 + 546 = 576 <= 729 (B50R: at 0,183, inside) | 30 x 100 | none: it reads the cell |
| S386-124 | Ghostty non-native fullscreen, default | paddings x 144, y 17 | the screen, 1280x800 at 0,0; grid 124 x 8 = 992 by 45 x 17 = 765 | it is the screen: 992 + 2 x 144 = 1280, 765 + 2 x 17 = 799 <= 800 | 45 x 124 | exactly 45 x 124 |
| S386-81 | as S386-124 | paddings x 316, y 17 | the screen; grid 81 x 8 = 648 by 765 | 648 + 2 x 316 = 1280, 799 <= 800 | 45 x 81 | exactly 45 x 81 |
| A387i, IO, I106, I218 | iTerm2, its default font (cell about 7x17) | `place $PI 1000 690` | 1000 x 690 at 0,30 | x 0 + 1000 = 1000 <= 1280; y 30 + 690 = 720 <= 729 | about 38 x 137 (`stty size` logs it) | A387i: none; IO: at least 30 (a card gets the rows less 10, `crates/tiles-mcp/src/card/mod.rs:126`); I106: at least 30 (stand.py prints the block and 4 lines); I218: at least 30 (the block and 2 lines). Fewer than 30: Cmd+- once, `stty size` again; still fewer: that job is VOID (size) |
| RD | Rex, default (column 7 pt) | Rex's own first window | 868 x 559 at 206,100 (B49R) | x 206 + 868 = 1074 <= 1280; y 100 + 559 = 659 <= 729 (if not inside: `place $PX 867 558`) | about 32 x 118 (b18) | none: doctor and check |
| RO-narrow, no split | Rex, Cmd+0 then three font steps up (column 9 pt, row about 19.9 pt, b18) | `place $PX 510 698` | 510 x 698 at 0,30 | x 510 <= 1280; y 30 + 698 = 728 <= 729 | 35 x 52 (b18) | exactly 35 x 52 (#182's case) |
| RO-narrow, split | as above, sidebar closed, one vertical split | `place $PX 1000 698` | 1000 x 698 at 0,30 | x 1000 <= 1280; y 728 <= 729 | each pane about 35 x 52: (1000 - 41) / 9 = 106 columns, halved | exactly 35 x 52 in the pane the card runs in |
| RO-narrow, split, sidebar open | as above, sidebar still open (about 240 pt) | `place $PX 1240 698` | 1240 x 698 at 0,30 | x 1240 <= 1280; y 728 <= 729 | each pane about 35 x 53 | exactly 35 x 52 |

Rex's window never goes over 1280 pt wide or 698 pt tall: `place` refuses anything the frame cannot hold.

## Step 0: heads, release, screen, auth, Grok %

- **VM:** log which VM this is (VM-A or VM-B) and `sw_vers`.
- **Heads:** log `git ls-remote origin refs/heads/main refs/pull/386/head refs/pull/387/head refs/pull/388/head`. Build the three pinned shas in the job table even if a PR head has moved, and log the new sha next to the pinned one; every PR result line then says `at <pinned sha8>, PR head now <new sha8>`.
- **Release (route A, `TAG=v0.4.0`):** `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'`; log it. Needed: `isPrerelease` false and the assets `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`, `tiles-$TAG-aarch64-apple-darwin.tar.gz`. No release: the RC jobs (I0, IO, I106, I218, RD, RO) are NOT RUN; T388, S386 and A387i go on. Then `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`), `REL=$(git rev-parse "$TAG^{commit}")`, log it, and `git worktree add --detach $G/b51/rel $REL` (fixtures for I106 come from there).
- **Screen:** log `system_profiler SPDisplaysDataType | grep -E 'Resolution|UI Looks like|Retina|Main Display'` (it may print nothing on these VMs; say so) and `vis`. Write `SW` and `SH` into `results.txt`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b51-token-check` through the guard and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b50r-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, `…/iTerm.app/Contents/MacOS/iTerm2`, `…/Rex.app/Contents/MacOS/Rex`) is yours. Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b51/rig/guard.sh` to `$G/b51/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b51/guard.sh <clone> $G/b51/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Builds:** the RC jobs (I0, IO, I106, I218, RD, RO) run the release's own `tiles` (route A); every line of theirs says **RC v0.4.0 release binary**. T388, S386 and A387i run plain builds of their PR heads (`TILES_DESIGN_PACK` unset); every line of theirs says **plain build, --profile pane**.
- **Folders** (`G` = the VM user's real home): downloads `$G/b51/dl`; the RC binary `$G/b51/bin/rc/tiles`; PR sources `$G/b51/src/<sha8>`, one build folder `$G/b51/target`, PR binaries `$G/b51/bin/<pr>/tiles` (file name exactly `tiles`); the tag's tree `$G/b51/rel`; work folders `$G/b51/ws/<run>`; `HOME=$G/b51/home` (made empty once, before the first job, shared by all jobs); output `$G/b51/out/<job>`: every still, log and trace of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b51; JOB=<job>; . $G/b51/rig/rc1.sh; . $G/b51/rig/b51.sh`. `rc1.sh` sets `O=$G/b51/out/<job>` and builds its Swift helpers into `$G/b51/h` once (`m`, `wid`, `dlg`, `br`, `wl`, `vf`). Use its `log`, `typ`, `ty`, `kc`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `whole`, `set_size`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, `cardwait`, `ocfree`, and `b51.sh`'s `pad`, `repad`, `settled`, `menus`, `menukey`, `press`, `rexready`, `itermprep`, `itermback`. Do not use the lib's `oc`, `win`, `put`, `iterm`, `terminal`, `quit`, `apppids`, `appclear`, `appwait` or `inlinechk`, which use `pgrep` or `ps -axww`, nor the lib's `rexready` (B49R's, replaced here). Also define in the driver shell:
  ```
  paneup(){ local i; for i in $(seq 60); do grep -qE '^[0-9.]+ write update=[0-9]+ kind=first ' "$1" 2>/dev/null && { log "pane drawn after $i s"; return 0; }; sleep 1; done; log "pane not drawn in 60 s"; return 1; }
  ```
- **Ghostty's Sparkle defaults off** before the first Ghostty window, read back and logged: `defaults write com.mitchellh.ghostty SUEnableAutomaticChecks -bool false`, `… SUAutomaticallyDownloadUpdates -bool false`, `… SUHasLaunchedBefore -bool true`. Log Ghostty's version (`defaults read /Applications/Ghostty.app/Contents/Info CFBundleShortVersionString`).
- **Keys** through System Events only (`rc1.sh`): `typ q` types `q`; `kc 119` End; `kc 116` PageUp; `kc 121` PageDown; `chord "]" "option down"` Option-]; `chord t "command down"` Cmd+T; `chord c "control down"` Ctrl+C. Never `osascript` with `tell application "Ghostty"`, `"iTerm"`, `"iTerm2"`, `"Terminal"`, `"Warp"` or `"Rex"`: Rex comes to the front with `open -a /Applications/Rex.app`, iTerm2 with `open -a /Applications/iTerm.app`.
- **Pointer** with `$G/b51/h/m` (`m x y` moves, `c x y` clicks, `w x y <n> <lines> <µs>` wheels), in screen points. A window still from `still <name> <pid>` is the whole window, title bar included, at 1x: its pixel (x, y) is screen point (window x + x, window y + y), with the window's place from `get_geom <pid>`. Log every point both ways.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. Run `prompts_now` again before each window. A dialog mid-run makes that run VOID.
- **OpenCode** uses only a free model, picked by `ocfree` with the scratch `HOME`. `Free limit reached`, or no free model answering, makes that step **VOID (quota)**, never FAIL. Approve a tool call only with the keyboard, once (allow once, never "always").
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting. One still is one `screencapture` of one moment.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). Close each window by its own pid once its stills are taken. **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on the tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Ghostty, iTerm2 from iterm2.com or Rex, only when the dialog names that app ("“<App>” is an app downloaded from the Internet. Are you sure you want to open it?"); log its "… downloaded this file …" line. If the first click does not take, a second click on **the same dialog** is allowed. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps" (the VM's own agent), every time. It does not make a run VOID by itself. After the click, check `frontpid` is the window's pid; if a key or click of the run went to the dialog, that run is VOID and may be run again once, from its first step, after `rm -rf $G/b51/ws/<run>` (keep the first try's stills and trace under `try1-` names).
- **Cancel** on SecurityAgent "Keychain Not Found".
- **Don't Allow** on iTerm2's local-network prompt and on Rex's microphone prompt.
- **iTerm2, only if a preset did not hold** (each within 10 s of seeing it, with a still before and after, logged as "preset did not hold: <sheet>"): the locale sheet's **OK** with English (United States), UTF-8 chosen in its list; **No** on "See Tips of the Day?"; **Don't Check** on "Check for updates automatically?". Any other iTerm2 sheet or alert, "Enable Python API?" included: no click (see I0).
- **Rex:** keys only, through `rexready`, `menus` and `press`. Never a click on Rex's onboarding, its sidebar or its buttons. Rex stays signed out: any sign-in screen or Automation prompt ("… wants access to control …"): no click, every Rex job VOID.
- **In our own windows:** T388's hover and clicks on the card (its points), I218's one click on a text row, and a click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## Build (once, before the first job)

**The RC binary** (route A):

```
mkdir -p $G/b51/dl $G/b51/bin/rc $G/b51/home $G/b51/out $G/b51/src
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b51/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b51/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b51/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b51/bin/rc \
  TILES_ARCHIVE=$G/b51/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b51/dl/SHA256SUMS \
  sh $G/b51/dl/install.sh 2>&1 | tee $G/b51/out/install.txt
```

Log `$G/b51/bin/rc/tiles --version` (`tiles 0.4.0`), line 2 of `--licence` (`Design pack 3: …`), its `shasum -a 256`, `file` (`Mach-O 64-bit executable arm64`), `xattr -l` (no quarantine), `codesign -dv … 2>&1 | head -5`, and the install's signature, `tiles setup --auto` and `Next time: tiles update` lines.

**The three PR heads** (plain, `--profile pane`; `tiles pane` exists only in builds with debug assertions), in your existing clone of the repo:

```
for N in 388:fb4eafd6b43b20666a8aaa5a2f9d4d3b0724311d 386:0a9fae6396d3fe9ae9bbd4b534554332926e2309 387:d710fe0c544dd85b94ad0cd776d45cef0c63cf49; do
  P=${N%%:*}; H=${N#*:}
  git fetch origin "+refs/pull/$P/head:refs/remotes/origin/pr/$P"      # full fetch, never --depth
  git cat-file -e "$H^{commit}" || git fetch origin "$H"               # the pinned sha, if the PR head moved
  git worktree add --detach $G/b51/src/${H:0:8} $H
  ( cd $G/b51/src/${H:0:8} && env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b51/target cargo build --profile pane -p tiles-cli --locked )
  mkdir -p $G/b51/bin/$P && cp $G/b51/target/pane/tiles $G/b51/bin/$P/tiles
done
```

Log for each head: `git -C $G/b51/src/<sha8> rev-parse HEAD` (the pinned sha), the build's wall time and exit code, `$G/b51/bin/<pr>/tiles --version` and its `shasum -a 256`. The three builds share one build folder: a later build that finishes in under a second may have reused the earlier binary, so check its sha256 differs from the one before; if it is the same, `touch $G/b51/src/<sha8>/crates/tiles-cli/src/main.rs`, build again and log both. A head that cannot be fetched or built: its job is **NOT RUN** (say why); the others go on.

## Row scripts

Every window's row script, `$G/b51/<run>.sh`, starts with these lines, with `<run>`, `<job>` and the binary filled in from the job (`<bin>` = `$G/b51/bin/<pr>/tiles` for T388, S386 and A387i, with `S=$G/b51/src/<sha8>`; `<bin>` = `$G/b51/bin/rc/tiles` for the RC jobs, with `S=$G/b51/rel`):

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b51/ws/<run>; R=$G/b51/rig; O=$G/b51/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b51/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=<bin> S=<the tree above> W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/<run>-env.txt
```

Make each executable (`chmod 755`): Ghostty's `-e` runs the file itself; in iTerm2 and Rex type `bash $G/b51/<run>.sh`. A pane run (T388, S386, A387i) then has its pane lines and ends in `sleep 600` (Ghostty) or a shell (iTerm2); a `tiles run` row runs `$T run …` **without `exec`**, writes `echo "tiles run exit $?" | tee $W/status.txt`, and ends `exec /bin/bash --noprofile --norc -i`, so the window keeps a shell after a quit. The RC rows add `export TILES_TRACE=$O/<run>-trace.txt` before `$T run`. A pane run's lines:

```
$T pane <file> --trace $O/<run>-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
```

**The pane's trace** (`--trace`) has one line per event, `<ms> <event> <fields>`: `start terminal=<name> pixels=<yes|no> cell=<w>x<h> scale=<s>`, `size waited_ms=<w> rows=<r> cols=<c>`, `read bytes=<b> reports=<k>`, `escape waited_ms=<w>`, `alt waited_ms=<w>`, `winch size=<rows>x<cols>`, `begin update=<n> kind=<…>`, `write update=<n> kind=<kind> bytes=<b> cards=<k>`. **Every Ghostty pane run** must show `start terminal=ghostty pixels=yes cell=8x17 scale=1` (`cell=8x16` is also fine; log which); anything else makes that run **VOID (rig)**.

## Opening a Ghostty window (T388, S386-probe)

```
$G/b51/h/m m 640 5            # the pointer on the menu bar, off every window
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --window-width=<cols> --window-height=<rows> -e $G/b51/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
fits $P <run>                 # OVER THE SCREEN: the run is VOID (rig)
```

- `$O/<run>-size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise VOID (size), with a still.
- `P` empty: `prompts_now <run>-open`; after any allowed click, `newpid` again (the `snap` file still holds). Still empty after 10 s: VOID.
- Before typing or pointing, check `frontpid` is `$P`; if not, click once on the window's title bar, move the pointer back to the menu bar, check again. Two misses: VOID.
- Stills with `still <run>-<step> $P`; close with `stopapp $P` once its stills are taken.

## Job T388: a row the total adds up, then the total row (#388, B50R steps 4-5)

B50R's steps 1-3 passed (`scratch/grok-b50r-T388`: the table whole; the total row's hover offers no focus; its click says `the total row takes no highlight` and highlights nothing). Steps 4-5 went VOID: their "Germany" point was the `region` header. This job runs the open, then steps 4-5 only.

`$G/b51/T388.sh` = the row header (`<run>` = `T388`, `<job>` = `T388`, `<bin>` = `$G/b51/bin/388/tiles`, `S=$G/b51/src/fb4eafd6`), then the pane lines with `<file>` = `$R/total.json` (one table, `Revenue by region`: rows `Germany` 4, `France` 3, `Spain` 2, and the total row `All regions` 9).

1. **Open** at 150x39. `paneup $O/T388-trace.txt`; wait 2 s. Still `T388-1-off`. Log the `start` and `size` lines and `get_geom $P`. A refused or cut-off table: T388 VOID (fixture).
   - **The points**, read from `T388-1-off` (whole window, title bar included): the middle of the `Germany` label and of the `All regions` label, in still pixels, and the `region` header's line. B50R's still had the header at y about 120, `Germany` at about 63,147, `France` 175, `Spain` 203, `All regions` at about 74,231. Log what this still shows, then each point in screen points (+ the window's x and y: with the window at 0,30, `Germany` is screen 63,177 and `All regions` 74,261).
2. **Germany (B50R step 4).** `$G/b51/h/m m <Germany x> <Germany y>`, wait 1 s, still `T388-2-germany-hover`, log the status line (the pane's bottom row).
   - **The point check:** the status line must offer `click to focus Germany` (or a tooltip naming Germany shows). If it does not, the point is off the row: read `T388-2-germany-hover`, move to the label's middle there (log the new point), wait 1 s, still `T388-2b-germany-hover`. Still not `Germany`: T388 VOID (rig), with both points; no click.
   - Then `$G/b51/h/m c` at that same point, `m 640 5` (the pointer to the menu bar), wait 1 s, still `T388-3-germany`. Log the status line and every trace line since step 1.
   - **PASS:** the status line holds `1 value highlighted`, and the `Germany` row takes the accent colour.
3. **The total row again (B50R step 5).** `m` to `All regions`, wait 1 s: the status line must not offer `click to focus` (log it; that is B50R's step 2 again). Click there, `m 640 5`, wait 1 s, still `T388-4-total-clear`. Log the status line and the trace lines of the click.
   - **PASS:** the status line holds `the total row takes no highlight, highlight cleared`, and not `kept its picture`; the `Germany` row is back to its colour in `T388-1-off` (compare by eye; log `no visible change` or what changed; a tooltip left on the card does not count: log it).
   - **FAIL:** `kept its picture`, Germany still in the accent colour, or no words at all.
4. `typ q`. Log `exit.txt`. Close the window by its pid.
- **T388 PASS** = steps 2 and 3 PASS. With B50R's steps 1-3, that is all of #388's total-row row.

## Job S386: first-screen stills at 124x45 and 81x45 on the 1x screen (#386)

A Ghostty window here stops at 39 rows, so these runs open Ghostty in non-native fullscreen (the whole 1280x800 screen, menu bar and Dock hidden) with paddings that leave exactly the grid asked. 83x45 is done (B50R try 1, main checked the still).

`$G/b51/<run>.sh` for `<run>` = `S386-probe`, `S386-124` and `S386-81` = the row header (`<job>` = `S386`, `<bin>` = `$G/b51/bin/386/tiles`, `S=$G/b51/src/0a9fae63`), then the pane lines with `<file>` = `$S/fixtures/pane/seven-cards.json` (a heading and seven cards: three scorecards, a trend, a bar chart, a churn line and a table).

1. **Probe the cell:** open `S386-probe` as a normal window at 100x30. `paneup`, log its `start` line (`cell=<CW>x<CH>`, expected 8 and 17). `typ q`, close by pid. In the S386 driver shell set `SW=<step 0> SH=<step 0> CW=<probe> CH=<probe>` and log `echo $SW $SH $CW $CH`.
2. **Each run**, in this order: `S386-124` (124 45), then `S386-81` (81 45):
   ```
   X=$(pad <cols> 45 $CW $CH $SW $SH); log "<run> try 1 paddings $X"
   $G/b51/h/m m 20 400           # the pointer into what will be the left padding; it does not move again until the window is closed
   snap <run>
   open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-save-state=never --fullscreen=true --macos-non-native-fullscreen=true --window-padding-balance=false $X -e $G/b51/<run>.sh
   sleep 4; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
   log "<run> geometry $(get_geom $P)"   # a fullscreen window is the screen: expect 0, 0, $SW, $SH
   ```
   - `X` must start with `--window-padding-x=` (`too big`: that run is VOID (screen); `usage`: a variable is empty, set it and run the `X=` line again).
   - A Ghostty window listing configuration errors: log its text, no click, close by pid; that run is VOID (rig).
   - Geometry past the screen (x or y below 0, x + width over `SW`, y + height over `SH`): VOID (rig). `fits` does not apply: a fullscreen window is larger than the visible frame by design.
3. `paneup $O/<run>-trace.txt`, then **the settled size:** `Z=$(settled $O/<run>-trace.txt); log "<run> settled $Z"`. Log every `size` and `winch` line. It must read `45 <cols>`. (The first `size` line may be a size the window passed through on its way to fullscreen, as in B50R: only the settled one counts.)
   - If it does not: close the window by its pid; rename this try's files in `$O` to `try1-…`; `rm -rf $G/b51/ws/<run>`; then `X=$(repad <x padding> <y padding> <settled cols> <settled rows> <cols> 45 $CW $CH)` (log it; a padding never goes below 0) and open once more with the same lines. A second miss: that run is VOID (size).
4. Check `frontpid` is `$P` before every key (no title-bar click here: the pointer must not move; a miss is VOID (focus)). Wait 2 s. `whole <run>-1-first`. Log the status line and the trace's `start`, `size`, `winch` and first `write` lines.
5. `kc 119` (End). Wait 1 s. `whole <run>-2-end`. Log every trace line since step 4.
6. `typ q`. `stopapp $P`; the menu bar and Dock come back.
- **PASS, S386-124:** in `-1-first` the heading and all seven cards show, each whole (no card cut at the foot of the view), nothing overlapping, no `↓` in the status line; after End the trace has no new `kind=scroll` update and `-2-end` shows the same screen.
- **PASS, S386-81:** the page is not fitted and scrolls, by design: in `-1-first` the status line shows a `↓ <N>` count (any of its forms; log it), cards are cut only at the view's bottom edge, nothing overlaps; after End the trace has a `kind=scroll` update and `-2-end` shows the page's foot with the table whole.
- **FAIL:** for 124, a card cut off or missing, a `↓`, or a scroll at End; for either, overlapping cards or text. A tooltip or focus in a still: log it (the pointer was not to move); the still counts unless it covers where a card ends.
- **S386 PASS** = both runs PASS. fm-vps compares the stills with the PR's own pictures; Grok takes and describes them.

## Job I0: iTerm2's presets, proved on this VM (step 0 for every iTerm2 job)

1. **iTerm2:** if `/Applications/iTerm.app` is missing, `brew install --cask iterm2`. Log its version (`defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString`; B48 and B50R had 3.7.10). `snap iterm-pre`: a row with `iTerm.app/Contents/MacOS/iTerm2` already there is not yours: log it, leave it, and write `I0, A387i, IO, I106, I218 NOT RUN: an iTerm2 not started by this batch is running` (its preferences are not ours to change).
2. **Presets:** `itermprep`. Log every line it prints (each key read back; `EnableAPIServer` is only read). Expected: `Default Bookmark Guid = grok-b51`, `NoSyncTipsDisabled = 1`, `NoSyncPermissionToShowTip = 0`, `SUEnableAutomaticChecks = 0`, `SUAutomaticallyUpdate = 0`, `SUHasLaunchedBefore = 1`, `OpenNoWindowsAtStartup = 1`, and the profile's `"Guid": "grok-b51"`: the default Guid and the file's must be the same string.
3. **Open:** `$G/b51/h/m m 640 5`. `snap iterm; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2); psrow $PI`. If `open` refuses `--env`, log its message and open without it (the profile still sets `LANG`). `prompts_now I0-open`; whole still `I0-1-open` (no iTerm2 window is expected: `OpenNoWindowsAtStartup`).
4. **A window:** check `frontpid` is `$PI` (else `open -a /Applications/iTerm.app` once, and check again), then `chord n "command down"`. Wait 3 s. `place $PI 1000 690` (it logs `fits place: …`). Whole still `I0-2-window`.
5. Type with `ty`: `bash $G/b51/doctor.sh I0` = the row header (`<run>` = `I0`, `<job>` = `I0`, RC binary), then `echo "LANG=$LANG LC_ALL=$LC_ALL ITERM_PROFILE=$ITERM_PROFILE TERM_PROGRAM=$TERM_PROGRAM" | tee $O/I0-locale.txt; stty size | tee $O/I0-stty.txt; $T doctor | tee $O/doctor.txt; $T check; echo "check exit $?"`, ending `exec /bin/bash --noprofile --norc -i`. Wait 5 s. Still `I0-3-doctor $PI`.
6. **Wait for a late sheet:** 40 s from step 3's `open` in all, `prompts_now I0-late`, whole still `I0-4-late`.
7. `stopapp $PI`. Leave the presets in place for A387i, IO, I106 and I218.
- **Presets PASS:** no sheet, alert or dialog in `I0-1-open`, `I0-2-window`, `I0-3-doctor` or `I0-4-late`; `I0-locale.txt` reads `LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 ITERM_PROFILE=GROK-B51 TERM_PROGRAM=iTerm.app`; the doctor says `terminal: iterm2` and route `kitty-placeholders`; `check exit 0`. Log the doctor's terminal, route, cell and scale lines and `stty size`.
- **A sheet anyway:** the allowed clicks above, each within 10 s, logged "preset did not hold: <sheet>"; then the presets step is FAIL (rig), and the iTerm2 jobs still run, each answering the same sheets the same way.
- **"Enable Python API?":** no click. Still `I0-python-api`, log its full text and when it came, `stopapp $PI`. Open once more (step 3 on). If it comes again: every iTerm2 job (A387i, IO, I106, I218) is VOID (rig); run `itermback` now and go to RD.
- Doctor `text`, or "inside tmux": every iTerm2 job is VOID (rig); push the doctor file and `env.txt`.

## Job A387i: Option sent as Alt (Esc+), Alt-] and then `q`, in iTerm2 (#387)

The profile `GROK-B51` (I0's presets) sends Esc+ for both Option keys, and it is iTerm2's default for new windows.

`$G/b51/A387i.sh` = the row header (`<run>` = `A387i`, `<job>` = `A387i`, `<bin>` = `$G/b51/bin/387/tiles`, `S=$G/b51/src/d710fe0c`), then:

```
python3 $R/keys.py $W/alt-readback.txt 30
$T pane $S/fixtures/pane/dashboard.json --trace $O/A387i-trace.txt
echo "pane exit $?" | tee $W/exit.txt
exec /bin/bash --noprofile --norc -i
```

1. **Open** as I0 steps 3-4: `snap iterm; open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8; sleep 8; PI=$(newpid …)`, `prompts_now A387i-window`, then Cmd+N, `place $PI 1000 690`. The pointer stays on the menu bar for the whole job. Check `frontpid` is `$PI` before every key (a miss: A387i VOID (focus)). Type with `ty`: `bash $G/b51/A387i.sh`.
2. **Readback:** wait for `$G/b51/ws/A387i/alt-readback.txt.ready` (up to 20 s). `chord "]" "option down"`. Wait for `$G/b51/ws/A387i/alt-readback.txt` (up to 10 s), log its line. Still `A387i-1-readback $PI`.
   - Expected `1b 5d` (ESC and `]`: Option sent as Alt). Anything else (`e2 80 98` is the character Option-] types without Esc+; `nothing` is no key): **A387i VOID (setup)**; log `$O/A387i-env.txt`'s `ITERM_PROFILE` and go to step 6.
3. `paneup $O/A387i-trace.txt`; wait 2 s; still `A387i-2-pane $PI`. Log the trace's `start` and `size` lines (`terminal=` names iTerm2; its `pixels` and `cell` are logged only, not judged).
4. `chord "]" "option down"`. Wait 1 s. Still `A387i-3-alt $PI`. Log every trace line since step 3.
5. `typ q`. Wait up to 5 s for `$G/b51/ws/A387i/exit.txt`. Still `A387i-4-q $PI`. Log `exit.txt` and every trace line from step 4 on.
6. `stopapp $PI`.
- **PASS:** `exit.txt` reads `pane exit 0` within 5 s of the `q`; and the trace has, in this order, a `read bytes=2 reports=0` line (ESC and `]`), an `alt waited_ms=<w>` line with `<w>` 40 or more, and a `read bytes=1 reports=0` line (the `q`). ESC and `]` as two `read bytes=1` lines is still the Alt-] read: log it and judge the rest.
- **FAIL:** no `exit.txt` 5 s after the `q` (the pane stopped reading after Alt-]): then `chord c "control down"`, wait 3 s, still `A387i-5-ctrl-c $PI`, and log whether `exit.txt` came. A pane that quits without all the PASS lines (no `alt` line, or `<w>` under 40) is also FAIL: log the lines.

## Job IO: OpenCode in iTerm2 (R-T3, B48's IO)

1. `( export HOME=$G/b51/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: IO is VOID (quota); go to I106.
2. Open iTerm2 as A387i step 1 (`prompts_now IO-window`, Cmd+N, `place $PI 1000 690`, `fits $PI IO`). `$G/b51/IO.sh` = the row header (`<run>` = `IO`, `<job>` = `IO`, RC binary), then `export TILES_TRACE=$O/IO-trace.txt; $T run opencode; echo "tiles run exit $?" | tee $W/status.txt; exec /bin/bash --noprofile --norc -i`. Type `bash $G/b51/IO.sh`. `$O/IO-size.txt` must show at least 30 rows (the table above). Wait 25 s, still `IO-1-ready $PI`.
3. **Signups line:** type with `ty`: `Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop.` `cardwait $O/IO-trace.txt 300` (a timeout: this step is VOID, not FAIL); wait 3 s; still `IO-2-line $PI`. Log the trace's `tiles session` line, its `compose: drawn by …` line, the card's `whole:` line and the seconds from Return; the card's `cols` and `rows` from `$G/b51/ws/IO/cache/cards/<id>.json`.
4. **Dashboard:** type `Now make one dashboard of three cards from made-up data: revenue by quarter as a big number, orders by region (Germany 6900, France 5100, Spain 3200) as a bar chart, and the weekly signups above as a line. Then stop.` Wait as in step 3; still `IO-3-dashboard $PI`. No dashboard after one retry: VOID (model) for this step; say what it drew.
5. **Scroll:** 3 pairs: PageUp (`kc 116`), wait 1 s, still `IO-4-up-<k> $PI`; PageDown (`kc 121`), wait 1 s, still `IO-5-down-<k> $PI`.
6. **Resize:** log `get_geom $PI`; `set_size $PI 800 600`, wait 3 s, `fits $PI IO-small`, still `IO-6-small $PI`; `place $PI 1000 690`, wait 3 s, still `IO-7-back $PI`. A refused `set_size` makes this step VOID.
7. **Quit:** Ctrl+C (`chord c "control down"`, twice if OpenCode asks), wait 3 s, still `IO-8-quit $PI`. Scroll up once over the window with `$G/b51/h/m w <x> <y> 3 5 20000` (a point inside the window), still `IO-9-scrollback $PI`. Log `status.txt` and the trace's last 8 lines. `stopapp $PI`.
- **PASS** (B48's WO/IO rules, with main's reading of B47R GO): step 3 the line card whole and crisp; steps 5 and 6 no edge or strip of a card left over OpenCode's text, no card's row at two places, no stale or doubled card, OpenCode's text intact; a card that OpenCode's view cuts at its top or bottom edge is drawn only for its rows in view (by design, ADR-137, `docs/invisible-screen.md` "The harness's own scroll"); step 7 the shell is back (`bash-3.2$` under `tiles run exit …`) with no picture or strip left, the scrollback included.
- **IO PASS** = steps 3, 5, 6 and 7 PASS, with step 4 PASS or VOID (model). Push the trace, the size and env files, the cards' `.json` (not their PNGs) and every still.

## Job I106: no graphics answer reaches the harness (R-T3, #106, B48's I106)

`$G/b51/I106.sh` = the row header (`<run>` = `I106`, `<job>` = `I106`, RC binary), then:

```
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
export MODE=inline CARD_JSON=$G/b51/rel/crates/tiles-engine/tests/intents/line.json TILES_TRACE=$O/I106-trace.txt
$T run codex; echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
```

1. Open iTerm2 as A387i step 1 (`prompts_now I106-window`, Cmd+N, `place $PI 1000 690`). Type `bash $G/b51/I106.sh`. Wait for `whole:` in the trace (60 s), still `I106-1-card $PI`.
2. Type `hello there` (no Return, with `typ`). Then Left, Right, Up, Down (`kc 123`, `kc 124`, `kc 126`, `kc 125`). Then `p`. Wait 1 s, still `I106-2-typed $PI`. Then `q`.
3. Paste `od -c $G/b51/ws/I106/typed.txt`. `stopapp $PI`.
- **PASS:** `typed.txt` holds `hello there`, the four arrow keys' bytes (`033 [ D`, `C`, `A`, `B`, or `033 O …`), `p` and `q`, and nothing else; no `_G`, `\033_G` or `;OK` bytes anywhere; the card drew.
- **FAIL:** any graphics answer byte, or a lost or changed key.

## Job I218: a harness killed inside a synchronized update, in iTerm2 (R-T3, #218/#225, B48's I218)

`$G/b51/k6.sh`:

```
#!/bin/bash
# $G/b51/k6.sh <run>: one I218 run inside iTerm2
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=<real home>; W=$G/b51/ws/$1; O=$G/b51/out/I218; mkdir -p $W/bin $W/cache $O
export HOME=$G/b51/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$1\$ " LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
export R=$G/b51/rig W T=$G/b51/bin/rc/tiles CARD_JSON=$G/b51/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex; cd $W
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/$1-size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt
$T run codex
echo $? | tee $W/status.txt
python3 $R/modes.py --alt > $W/alt.txt; python3 $R/modes.py > $W/main.txt; cat $W/alt.txt $W/main.txt
exec /bin/bash --noprofile --norc -i
```

Runs `I218-1`, `I218-2`, `I218-3`, each in an iTerm2 of its own (A387i step 1's open, Cmd+N and `place $PI 1000 690`; `stopapp $PI` after the run):
- Type `bash $G/b51/k6.sh I218-<n>`.
- **The card is up** when `grep -q 'whole:' $G/b51/ws/I218-<n>/trace.txt` holds within 60 s and `$G/b51/ws/I218-<n>/pid` exists. Otherwise the run is VOID, with still `I218-<n>-nocard`.
- Still `I218-<n>-1-card $PI`. Click once into the window on a text row (log the point), move the pointer to the menu bar, and press `u` (`typ u`). The stand-in opens a synchronized update, writes "half a frame" and kills itself with SIGKILL.
- Stills `I218-<n>-2-held-0` at once and `I218-<n>-3-held-2s` 2 s later. Wait for the `modes.py` lines, then still `I218-<n>-4-modes`.
- Type `date`, wait 1 s, type `date` again. Scroll up a page with `$G/b51/h/m w <x> <y> 3 5 20000` inside the window, then still `I218-<n>-5-live`.

**PASS** (each run): after the death, no card, picture or strip shows anywhere, the scrollback included; `status.txt` reads `137`; `alt.txt` and `main.txt` read `kitty key flags: 0` (or `no answer`), `reset` for 1000, 1002, 1006, 1049 and 2026, `set` for 25 (log 2004); each `date` shows as typed; the trace has no `compose: gave up` line. Paste its lines after the card's `whole:` line.
- **I218 PASS** = all three runs PASS.
- **After I218** (or after the last iTerm2 job that ran): with no iTerm2 of ours left running, `itermback`, and log its lines.

## Job RD: Rex, a shell tab by keyboard, doctor and check (B49R's RD)

1. If `/Applications/Rex.app` is missing: `brew install --cask rex-app 2>&1 | tail -3`. Log Rex's version (`defaults read /Applications/Rex.app/Contents/Info CFBundleShortVersionString`; B49R had 1.0.2).
2. `$G/b51/h/m m 640 5`. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`. Log the row. Gatekeeper Open for Rex and Don't Allow on its microphone prompt only (allowed list). `vis`, `fits $PX RD`; if it is not inside the frame, `place $PX 867 558`. Whole still `RD-1-open`: log what Rex shows (B49R: "Get Started with Rex"; no click on it, ever).
3. **A shell tab:** `rexready $PX $G/b51/ws/rexready`. Log every line it prints and push its stills (`rexready-<try>.png`).
   - **PASS:** `rexready: a Rex shell tab ran the marker on try <n>; stty size <rows> <cols>`.
   - No shell tab after 2 tries: RD and RO are VOID (rig): push the stills and say what each shows. A sign-in screen or an Automation prompt: no click, still `RD-signin`, every Rex job VOID.
4. In that tab (`frontpid` is `$PX`), type `bash $G/b51/doctor.sh RD` = the row header (`<run>` = `RD`, `<job>` = `RD`, RC binary), then `stty size; $T doctor | tee $O/doctor.txt; $T check; echo "check exit $?"`, ending `exec /bin/bash --noprofile --norc -i`. Wait 5 s. Still `RD-2-doctor $PX`. Log the terminal, route, cell and scale lines, `stty size` and `check exit`.
- **RD PASS** = step 3 PASS, the doctor says `terminal: rex` and route `kitty-precut`, and `check exit 0`. `text` or "inside tmux": every Rex job is VOID (rig).
- Keep this Rex open for RO.

## Job RO: #182's narrow card at 35 rows by 52 columns, in Rex (R-T4; B49R's RO-narrow)

B49R's RO-line passed and is not run again. RO-narrow went VOID (size): with the sidebar open Rex kept 720 pt, 64 columns, and its font steps never showed in `stty size`.

1. `( export HOME=$G/b51/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: RO is VOID (quota).
2. **Rex's menu keys:** `menus $PX $O/rex-menus.txt`. Push the file. Log the lines `grep -i -E 'sidebar|split|bigger|smaller|zoom|font|actual|reset|new tab' $O/rex-menus.txt` returns. Each key below is pressed with `press <key> <mods>` from those lines, with `frontpid` = `$PX` checked first, and logged with its menu line.
3. **Close the sidebar:** the line `menukey $O/rex-menus.txt 'sidebar'` gives. If its item reads like "Hide Sidebar" or "Toggle Sidebar", press its key, wait 1 s, `still RO-1-sidebar $PX`: the right-hand list ("Onboarding", the sessions) must be gone. If it reads "Show Sidebar", it is already closed: log it. No sidebar item, or no key for it: log that and go on with the sidebar open (route C below).
4. **Font:** in a fresh tab (`press` the "New Tab" key, or `chord t "command down"`), type `stty size` and log it (the default font). Then Cmd+0 (or the menu's "Actual Size"/"Reset" key), and three steps up, 1 s apart, with the menu's "Bigger"/"Zoom In"/"Increase Font" key (`chord = "command down"` only if the menu gives none). A fresh tab, `stty size` again, still `RO-2-font $PX`: with the same window, fewer columns and rows than before means the steps took (b18: this font gives 35 rows in 698 pt and 52 columns in 510 pt). The same numbers: the keys went elsewhere; try the menu's keys once more; still the same: RO VOID (rig), with both stills.
5. **Route A, no split:** `place $PX 510 698`, wait 2 s, `fits $PX RO-A` (log the size given), a fresh tab, `stty size`. `35 52`: go to step 8 in that tab.
6. **Route B, one vertical split** (route A gave more than 52 columns because Rex kept a wider window): `place $PX 1000 698` (route C, the sidebar still open: `place $PX 1240 698`), wait 2 s, a fresh tab, then the menu's split key whose item says right, vertical or side by side (log the line; no such key: RO-narrow VOID (rig)). Wait 2 s. In the new pane (the one that has the keys), type `stty size > $G/b51/ws/RO-split-<n>.txt; cat $G/b51/ws/RO-split-<n>.txt`, and still `RO-3-split-<n> $PX`.
   - Not `35 52`: change the window's width by (52 - columns) x 18 pt (two panes share it), never over 1280, and its height by (35 - rows) x 20 pt, never over 698; `place` again (`fits`), wait 2 s, click nothing: the split stays; type the `stty size` line again in the same pane. Log each size asked, each `fits` line and what `stty size` printed. Up to 4 tries.
7. No `35 52` after route B's 4 tries: **RO-narrow VOID (size): it moves to the owner's 30 Dec line**. Log the last `stty size`, `get_geom $PX` and whether the sidebar was closed. Go to step 10.
8. **The run**, in the pane or tab with `35 52`: `$G/b51/RO.sh <run>` = the row header (`<job>` = `RO`, RC binary), then `export TILES_TRACE=$O/<run>-trace.txt; $T run opencode; echo "tiles run exit $?" | tee $W/status.txt; exec /bin/bash --noprofile --norc -i`. Type `bash $G/b51/RO.sh RO-narrow-<try>`. `$O/RO-narrow-<try>-size.txt` must read 52 and 35. Wait 25 s, still `RO-narrow-<try>-ready $PX`. Type exactly:
   `Draw two charts in one reply so a card sits above the reply text. First chart: bar chart of weekly signups W1 120, W2 180, W3 150, W4 240. Second chart: line chart of weekly revenue W1 10, W2 14, W3 12, W4 18. Use made-up example data. Keep the reply text under the cards.`
   - When the reply is finished, read `cols` and `rows` of each card from `$G/b51/ws/RO-narrow-<try>/cache/cards/<id>.json`. **The try counts only if a card is 16, 17 or 18 columns wide.** Otherwise Ctrl+C and try again (a new `<try>`, the same pane). Up to 3 tries; none counted is VOID (model). Log every try's card widths.
9. On the counted try, these stills (`$PX`): `RO-narrow-reply`; `RO-narrow-up` after PageUp and `RO-narrow-down` after PageDown; `RO-narrow-redraw` after typing `ok` and Return, once idle; `RO-narrow-redraw2` after Escape once. Also zoomed crops of the card's right edge, about 12 columns either side: `RO-narrow-reply-crop` and `RO-narrow-redraw-crop`.
   - **PASS:** none of those stills shows a token remnant (`5]`, `15]`, `]` or any `[tile:` text) beside the card. The card is whole on every row, and the reply text under it is intact.
   - **FAIL:** a remnant beside the card in any of them (name the still), a cut card, or overwritten text.
10. Ctrl+C, wait 3 s. `stopapp $PX`.
- **RO PASS** = step 9 PASS. Its stills are judged on fm-vps for the 35x52 card; the split's own divider is not a card edge.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b51/out`, `$G/b51/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b51-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b51/push/<job>` (never the build clone, never `$G/b51/out`): copy the job's files into it from `$G/b51/out/<job>` and `$G/b51/ws/<run>`, then run the guard on that clone, so the guard can only ever drop copies. Push `results.txt`, the row scripts, the rig files the job used, every trace, every `<run>-size.txt` and `<run>-env.txt`, `tty.txt`, `exit.txt`, `status.txt`, `alt-readback.txt`, `typed.txt`, the doctor files, `rex-menus.txt`, `prompts.txt`, `log.txt` and every still. Each job's `results.txt` holds:
- the VM, step 0's lines (heads, release, `REL`, screen, `SW` and `SH`); for a PR job, the head built, `rev-parse`, build time and exit code, `--version` and sha256 of its binary and **plain build, --profile pane**; for an RC job, the RC binary's lines and **RC v0.4.0 release binary**;
- every rig file's sha256; the terminal's version and how it was installed; Ghostty's Sparkle defaults read back; I0's preset lines (in every iTerm2 job's results); the `vis` line and every `fits`, `place` and geometry line; every window size asked and given (`size.txt`, `stty size`, the trace's `size`, `winch` and settled lines); S386's paddings and tries; Rex's menu lines used and every key pressed;
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); the `ps` rows used; every point (still pixels and screen points);
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows, and the job's verdict; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. If `itermback` has not run yet and `itermprep` did, run it now (no iTerm2 of ours running) and log it. `git worktree remove --force` each `$G/b51/src/<sha8>` and `$G/b51/rel`. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b51-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b51`, then log `ls -d $G/b51` (it must say `No such file or directory`). After a failed push, delete only `$G/b51/target`, `$G/b51/bin` and `$G/b51/dl`, keep the rest (`out`, `ws`, `push` and the stills) and log `du -sh $G/b51`. Last line: `B51 DONE`, with the VM, each job's verdict and Grok's weekly %.
