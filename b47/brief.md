# GROK-B47: RC1 in Ghostty on the 1x screen (OpenCode, every new form inline, splits, start row), VM-B, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **VM-B only** (VM-A runs b46), every window closed first. No sign-in to any coding tool or app; OpenCode runs only on its free model; never type a password. This brief and its rig files come from branch `scratch/grok-b47-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

RC1 v0.4.0 in Ghostty 1.4.x at 1x on VM-B: doctor's 1x scale (R-T7, #36 case C); OpenCode on its free model with the signups line, a dashboard, scrolling, a split and quit (R-T1); every new form and addition drawn inline by a stand-in (R-F1-R-F7, inline half); a split beside a card wider than the half (#219's case), the start and the quit (#203's case) and a split below (#224's case). Since #271 every `tiles run` session in a terminal is composed (ADR-201): Tiles alone draws the terminal, on its alternate screen, and the older painter those fixes were in is gone, so these rows test the composed screen.

| Job | Branch | Row (data/tiles-rc1-grok-batch/rows.md) | Harness |
|---|---|---|---|
| `GD` (first) | `scratch/grok-b47-GD` | R-T7 doctor and check at 1x, #36 case C | none |
| `GO` | `scratch/grok-b47-GO` | R-T1 OpenCode: signups line, dashboard, scroll, split, quit | OpenCode, free model |
| `GF` | `scratch/grok-b47-GF` | R-F1 to R-F7, inline half: each new form and addition as a live card | `inline.py` stand-in |
| `G219` | `scratch/grok-b47-G219` | R-T1 split beside a wide card (#219's case) on the composed screen | `quiet.py` stand-in |
| `G224` (last) | `scratch/grok-b47-G224` | R-T1 start and quit print (#203's case) and split below (#224's case) on the composed screen | `inline.py` stand-in |

Ghostty only (kitty cannot open a window on a Grok VM; its row is on the MacBook list). `TILES_SCALE=1` in every row script, as b43 and b44 ran.

## Files (from `scratch/grok-b47-brief`)

| Path | sha256 |
|---|---|
| `b47/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b47/rig/rc1.sh` | `acb561d894cbe27f3713382ab85b8306368c93689f440eaa1b510e93df1d2927` |
| `b47/rig/inline.py` | `e359d918951d3794511950f75a6ac2d4033b76195d3611605685d63e5775b3c6` |
| `b47/rig/quiet.py` | `f25410cf2d071b7d634a0fd7df1b3ac41a363bda550e28725588ed78b1dff4b2` |
| `b47/rig/bar.json` | `dd4820c4ec632067fee19c11196ceefe49c7aa47ba5a4257ecd623dca7181dc8` |
| `b47/rig/wide5.json` | `bf92b4c20521b1bdd009a41b411ea1ea33fc6682c0f7838a71f73ceacafc0810` |
| `b47/rig/wide6.json` | `ecb78f767e9cd07d33a6f9245f5d2dda5adc2a29d8ebdea6ab72c2804cc7140b` |

Copy them to `$G/b47/rig/` and check them. A mismatch stops the job that uses the file.


## Cards written from this brief

These small files are part of this brief, so its sha256 covers them. Write each one with its heredoc into `$G/b47/rig/` before the first job, then check its sha256:

`dash3.json` (sha256 `7d523987f46f282e72f1670d76e110ab11b3c708df440b319e55840a9b871f0f`):

```
cat > $G/b47/rig/dash3.json <<'EOF'
{"v": 1, "form": "big-number", "title": "Revenue reached 1.30M in Q2", "claim": {"kind": "trend", "tone": "good"}, "fields": {"x": "quarter", "y": "revenue"}, "unit": "usd", "data": {"rows": [{"quarter": "Q1 25", "revenue": 880000}, {"quarter": "Q2 25", "revenue": 940000}, {"quarter": "Q3 25", "revenue": 1010000}, {"quarter": "Q4 25", "revenue": 1090000}, {"quarter": "Q1 26", "revenue": 1180000}, {"quarter": "Q2 26", "revenue": 1296000}]}, "dashboard": {"title": "Shop, Q2 2026", "note": "Made-up data for the RC1 Grok rows"}, "row": [{"v": 1, "form": "bar", "title": "Germany leads orders by region", "claim": {"kind": "rank", "tone": "good"}, "fields": {"x": "region", "y": "orders"}, "highlight": ["Germany"], "data": {"rows": [{"region": "Germany", "orders": 6900}, {"region": "France", "orders": 5100}, {"region": "Spain", "orders": 3200}, {"region": "Italy", "orders": 2800}, {"region": "Netherlands", "orders": 2100}]}}, {"v": 1, "form": "line", "title": "Weekly signups more than tripled since W1", "claim": {"kind": "trend", "tone": "good"}, "fields": {"x": "week", "y": "signups"}, "data": {"rows": [{"week": "W1", "signups": 120}, {"week": "W2", "signups": 180}, {"week": "W3", "signups": 150}, {"week": "W4", "signups": 240}, {"week": "W5", "signups": 310}, {"week": "W6", "signups": 290}, {"week": "W7", "signups": 360}, {"week": "W8", "signups": 410}]}}]}
EOF
```

`pie.json` (sha256 `8766060f29d828bf47694d49e6f1b4c0d3cd42c1f6c0fc83be9d43d9a498fdd6`):

```
cat > $G/b47/rig/pie.json <<'EOF'
{"v": 1, "form": "pie", "title": "EC2 is two thirds of the bill", "fields": {"x": "service", "y": "spend"}, "unit": "usd", "data": {"rows": [{"service": "EC2", "spend": 6900}, {"service": "RDS", "spend": 1950}, {"service": "S3", "spend": 800}, {"service": "Other", "spend": 650}]}}
EOF
```

`stack5.json` (sha256 `43de766c68c288fb03724fab11720485b8b8f76f497dea1852ed2478ad405665`):

```
cat > $G/b47/rig/stack5.json <<'EOF'
{"v": 1, "form": "stacked-bar", "title": "Enterprise accounts grew every quarter", "fields": {"x": "quarter", "y": "accounts", "series": "plan"}, "data": {"rows": [{"quarter": "Q1", "accounts": 40, "plan": "Enterprise"}, {"quarter": "Q2", "accounts": 44, "plan": "Enterprise"}, {"quarter": "Q3", "accounts": 49, "plan": "Enterprise"}, {"quarter": "Q4", "accounts": 55, "plan": "Enterprise"}, {"quarter": "Q1", "accounts": 80, "plan": "Business"}, {"quarter": "Q2", "accounts": 84, "plan": "Business"}, {"quarter": "Q3", "accounts": 90, "plan": "Business"}, {"quarter": "Q4", "accounts": 95, "plan": "Business"}, {"quarter": "Q1", "accounts": 120, "plan": "Team"}, {"quarter": "Q2", "accounts": 118, "plan": "Team"}, {"quarter": "Q3", "accounts": 125, "plan": "Team"}, {"quarter": "Q4", "accounts": 131, "plan": "Team"}, {"quarter": "Q1", "accounts": 60, "plan": "Starter"}, {"quarter": "Q2", "accounts": 66, "plan": "Starter"}, {"quarter": "Q3", "accounts": 70, "plan": "Starter"}, {"quarter": "Q4", "accounts": 72, "plan": "Starter"}, {"quarter": "Q1", "accounts": 30, "plan": "Free"}, {"quarter": "Q2", "accounts": 34, "plan": "Free"}, {"quarter": "Q3", "accounts": 36, "plan": "Free"}, {"quarter": "Q4", "accounts": 41, "plan": "Free"}]}}
EOF
```

`csvbar.json` (sha256 `4a5223d9818de79d3911519b8acaee4dbc701d2e88b621cdca18653d5cfe172c`):

```
cat > $G/b47/rig/csvbar.json <<'EOF'
{"v": 1, "form": "bar", "title": "Lisbon leads visitors", "fields": {"x": "city", "y": "visitors"}, "data": {"file": {"path": "cities.csv"}}}
EOF
```

`cities.csv` (sha256 `0651fa119a286cbdb096ff5e9d9cfe54fb31c80e681dc8878c10ab873f89d18e`):

```
cat > $G/b47/rig/cities.csv <<'EOF'
city,visitors
Lisbon,410
Porto,260
Braga,120
Faro,180
Coimbra,90
Aveiro,75
EOF
```

## Step 0: route, release, auth, Grok %

- **Route and tag** come from the message's `Route` line. This brief is written for **route A**: `TAG=v0.4.0`, the published release, tagged at the freeze commit. Log the line. Routes B and C change only what the section "Routes B and C" at the end says.
- **The release is published:** run `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'` and log it. Route A needs `isPrerelease` false and these 8 assets:
  - `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`;
  - `tiles-$TAG-aarch64-apple-darwin.tar.gz`, `tiles-$TAG-x86_64-apple-darwin.tar.gz`;
  - `tiles-$TAG-macos.pkg`;
  - `tiles-${TAG#v}.arm64_big_sur.bottle.tar.gz`, `tiles-${TAG#v}.big_sur.bottle.tar.gz`.
  - No release at all: stop the batch, push `results.txt` with `RC NOT PUBLISHED` and stop. A missing asset: log it; each job that needs it is NOT RUN (say which), the rest go on.
- **The tag's commit:** `git fetch origin "refs/tags/$TAG:refs/tags/$TAG"` (full, never `--depth`). Log `git rev-parse "$TAG^{commit}"` as `REL`. Then `git worktree add --detach $G/b47/src $REL`. Fixtures are read from there (`F=$G/b47/src/crates/tiles-engine/tests/intents`). Nothing is built from it on route A.
- **#271 is in the release:** `git merge-base --is-ancestor fafaf4c080c48c9effa9552db89c842c65b96fc9 $REL; echo "271 in RC: $?"` must print 0. Since #271 every `tiles run` session in a terminal is composed (ADR-201), and this brief is written for that. If it prints anything else, stop the batch and push `results.txt` with `RC WITHOUT #271`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b47-token-check` and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b45-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened:
     - take `ps -axo pid,ppid,tty,comm` before and after `open -na`;
     - the new row whose `comm` is the app's binary (`…/Ghostty.app/Contents/MacOS/ghostty`, Warp's, e.g. `…/Warp.app/Contents/MacOS/stable`) is yours.
   - To find what runs on a tty, filter the same output on its `tty` column.
   - Log the rows you used.
2. **Push guard, before every push** (the token-check branch too). Copy `b47/rig/guard.sh` to `$G/b47/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows:
     1. `git add` everything for the push.
     2. Run `$G/b47/guard.sh <clone> $G/b47/out/<job>-dropped.txt`.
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
  - downloads `$G/b47/dl`, the RC binary `$G/b47/bin/tiles` (file name exactly `tiles`);
  - work folders `$G/b47/ws/<run>`, `HOME=$G/b47/home` (fresh) unless a job names its own;
  - output `$G/b47/out/<job>`: every still, log and trace of a job goes there, named `<job>-<step>.png`, so each branch holds only its own files.
- **Helpers:** `G=<real home>; B=b47; JOB=<job>; . $G/b47/rig/rc1.sh` in the job's driver shell. It builds the lib's four Swift helpers (`m`, `wid`, `dlg`, `br`, the same source as `scratch/grok-mac-lib` f2e22618) plus `wl` (window list) into `$G/b47/h`. It also defines:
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
- **Pointer** with `$G/b47/h/m` (`m` move, `c` click, `w` wheel). Log each point in screen points and, on a card, as the cell it falls in.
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
mkdir -p $G/b47/dl $G/b47/bin $G/b47/home $G/b47/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b47/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b47/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b47/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b47/bin \
  TILES_ARCHIVE=$G/b47/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b47/dl/SHA256SUMS \
  sh $G/b47/dl/install.sh 2>&1 | tee $G/b47/out/install.txt
T=$G/b47/bin/tiles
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
G=<real home>; W=$G/b47/ws/<run>; R=$G/b47/rig
mkdir -p $W/bin $W/cache $G/b47/out/<job> && cd $W
export HOME=$G/b47/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export T=$G/b47/bin/tiles W R TILES_SCALE=1 TILES_TRACE=$G/b47/out/<job>/<run>-trace.txt
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
```

(`/opt/homebrew/bin` is left off PATH, so no Homebrew `tiles` is picked up. A stand-in row copies its stand-in to `$W/bin/codex`, mode 755, and ends `exec $T run codex`. An OpenCode row ends `exec $T run opencode`.) In Warp, iTerm2 and Rex the same lines are a script typed as `bash $G/b47/<run>.sh`, ending in `exec /bin/bash --noprofile --norc -i` after `$T run …` so the shell stays for the checks.

## Opening a Ghostty window (every run)

```
snap <run>
open -na /Applications/Ghostty.app --args --config-default-files=false --confirm-close-surface=false --window-width=<cols> --window-height=<rows> -e $G/b47/<run>.sh
sleep 3; P=$(newpid <run> Ghostty.app/Contents/MacOS/ghostty); psrow $P
```

- `--confirm-close-surface=false` keeps Ghostty from asking before Cmd+W closes a split.
- `size.txt` must match the asked size, give or take 2 columns and 1 row; otherwise the run is VOID for size, with a still.
- Before typing, check `frontpid` is `$P`; if not, click once on the window's title bar with `$G/b47/h/m c`, then check again. Two misses: the run is VOID.
- Close the window with `stopapp $P` once its stills are taken.

## Job GD: doctor and check at 1x (R-T7, #36 case C)

`$G/b47/GD.sh` = the row header with `<job>` = `GD`, `<run>` = `GD`, then `unset TILES_SCALE; $T doctor | tee $G/b47/out/GD/doctor.txt; $T check | tee $G/b47/out/GD/check.txt; echo "check exit ${PIPESTATUS[0]}" | tee -a $G/b47/out/GD/check.txt; sleep 600`. (`TILES_SCALE` is unset here alone: with it set, doctor and check report `from TILES_SCALE`, not the displays.)
1. Open it at 100x40. `prompts_now GD-window`, then still `GD-doctor`. Gatekeeper for Ghostty may come here (allowed list).
2. Log the terminal, route, cell and scale lines from both files, and Ghostty's version.
- **PASS:**
  - `ghostty`, route `kitty-placeholders`, cell `8x17`;
  - `scale: 1 device px a CSS px, from the Mac's displays, all of one scale` in doctor, and the same scale line in check;
  - `check exit 0`.
- **VOID (rig, not RC):** `text` route or "inside tmux". Push the doctor file and `env` (names only), and run the rest of the batch anyway with that note.
- Close the window by its pid.

## Job GO: OpenCode in Ghostty (R-T1)

1. **The model:** in the driver shell, `( export HOME=$G/b47/home PATH=$G/.opencode/bin:$PATH; ocfree )`. No free model: GO's OpenCode steps are VOID (quota); go to GF.
2. `$G/b47/GO.sh` = the row header with `<job>` = `GO`, `<run>` = `GO`, ending `exec $T run opencode`. Open it at **120x50**. Wait 25 s for OpenCode's input box. Still `GO-1-ready`.
3. **Signups line:** type with `ty`: `Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop.`
   - `cardwait $G/b47/out/GO/GO-trace.txt 300`; a timeout makes the step VOID, not FAIL. Wait 3 s more, then still `GO-2-line`.
   - Log the trace's `tiles session` line (route, rows, columns), its `compose: drawn by the … sink` line, the card's `<id> whole:` line, and the seconds from Return to it.
   - Log the card's id, `cols` and `rows` from `$W/cache/cards/<id>.json`.
   - **True size (#36 case C):** measure the card's width in the still, in pixels. At 1x it must be `cols` x 8 px, give or take 8; double that is the 2x fault. Log both numbers.
4. **Dashboard:** type `Now make one dashboard of three cards from made-up data: revenue by quarter as a big number, orders by region (Germany 6900, France 5100, Spain 3200) as a bar chart, and the weekly signups above as a line. Then stop.`
   - Wait as in step 3; still `GO-3-dashboard`.
   - The trace or the reply must name a dashboard of 3 cards. A reply that draws them as three separate cards, or none, after one retry, is VOID (model) for this step, not FAIL; say what it drew.
5. **Scroll:** PageUp (key code 116), wait 1 s, still `GO-4-up`. PageDown (key code 121), wait 1 s, still `GO-5-down`. Do it 3 times (`-4-up-<k>`, `-5-down-<k>`).
   - **PASS:** every still shows whole cards or none, with no strip, edge or second copy over OpenCode's text.
5b. **Resize:** log `get_geom $P`. Then `set_size $P 800 600`, wait 3 s, still `GO-5b-small`. Set it back to the logged size, wait 3 s, still `GO-5c-back`. A refused `set_size` makes this step VOID.
   - **PASS:** no stale, doubled or cut card and no strip in either still; OpenCode's text intact.
6. **Split and close:** Cmd+D (`chord d "command down"`), wait 3 s, still `GO-6-split`. Then click into the right pane, Cmd+W, wait 3 s, still `GO-7-closed`.
   - **PASS:** no strip of a card, no `[tile:` text and no card over OpenCode's text in either still. OpenCode redraws its own screen, and its cards come back whole, or stay away until it redraws.
7. **Quit:** Ctrl+C (`chord c "control down"`), twice if OpenCode asks. Wait 3 s, still `GO-8-quit`.
   - **PASS:** the shell prompt is back, and no card, strip or `[tile:` text is left on screen. Log `tiles run`'s exit lines and the trace's last 8 lines.
- **GO PASS** = steps 3, 5, 5b, 6 and 7 PASS, with step 4 PASS or VOID (model). Then, in the driver shell, `env HOME=$G/b47/home TILES_CACHE_DIR=$G/b47/ws/GO/cache TILES_TRACE=$G/b47/out/GO/GO-trace.txt $T check | grep 'trace:'` and log it: since #271 it reads the session's `whole:` lines (`pass trace: … saw all 2 cards whole: …` with the dashboard, or `… saw its 1 card whole: …` if step 4 drew none). Push `results.txt`, the trace, `size.txt`, `env.txt`, the cards' `.json` files (not their PNGs) and every still.

## Job GF: every new form and addition as a live card (R-F1 to R-F7, inline half)

One Ghostty window per card, **120x50**, `inline.py` as `codex`. `$G/b47/GF.sh <run> <card json>` = the row header with `<job>` = `GF`, then:

```
cp $R/inline.py $W/bin/codex && chmod 755 $W/bin/codex; cp $R/cities.csv $W/
export CARD_JSON=$2 AFTER=3
exec $T run codex
```

(`inline.py` charts `CARD_JSON` through `$T mcp`, prints `stand-in reply`, the block and 3 lines, then waits; `q` quits. Its first answer line goes to `$W/answer.txt`.)

The runs, `<run>` = `GF-<name>`:

| Name | Card | Row | PASS (besides a whole, crisp card with no `[tile:` text) |
|---|---|---|---|
| band-line | `$F/band-line.json` | R-F1 | the band, the p50 line in the accent, end labels clear of each other, the `SLO` target rule with its label written |
| matrix | `$F/matrix.json` | R-F2 | every cell writes its value, empty cells empty, the Oct / Month 2 cell ringed |
| timeline | `$F/timeline.json` | R-F3 | one bar per row with its length written; `pane tests` in the accent |
| table | `$F/table.json` | R-F4 | rows sorted by fails, `test_pane_resize` first and in the accent, the total row last |
| table-worst | `$F/worst-case/table-worst.json` | R-F4 | 12 rows fit, nothing cut |
| flow | `$F/flow.json` | R-F5 | `passed on retry` in the accent, node counts and shares written |
| donut | `$F/donut.json` | R-F6 | the total in the hole, every share listed |
| six | `$F/worst-case/donut-six-parts.json` | R-F6 | **no card**: `answer.txt` holds `… keep the 4 largest and group the rest as Other` |
| step | `$F/step-line.json` | R-F7 | steps, not a sloped line; 12:30 named |
| log | `$F/worst-case/line-log-worst.json` | R-F7 | a log axis (powers of ten) |
| bubble | `$F/scatter-bubble.json` | R-F7 | dots sized by requests, the named quadrants written |
| stack5 | `$R/stack5.json` | R-F7 | 5 segments a column, each told apart, totals on top |
| ms | `$F/developer/bar-ms.json` | R-F7 | values written in `ms` / `s` |
| csv | `$R/csvbar.json` | R-F7 | 6 cities from `cities.csv` (`data.file`); Lisbon first |
| pie | `$R/pie.json` | R-F7 | **no card**: `answer.txt` holds `form: "pie" is not a form; use donut, the nearest form …` |
| dash | `$R/dash3.json` | R-T1 | a dashboard `Shop, Q2 2026` of 3 cards in one picture (112x37 cells at 120 columns on fm-vps): the big number, the bar with Germany in the accent, the line |

For each run: open the window, `cardwait <trace> 30` (for the two refusals, wait 5 s instead), still `GF-<name>`. Log `answer.txt`'s first line and the card's `cols` x `rows`. Type `q`, then close the window by its pid.
- **GF PASS:** every card as its line says, and the two refusals in their one line. The A4 look is judged on fm-vps from the stills.
- A card cut, garbled, shown twice or as `[tile:` text: **FAIL** (name the still).

## Job G219: a split beside a card wider than the half (R-T1, #219's case, on the composed screen)

b34's S1, on the RC. `quiet.py` charts the card, prints its block and then never draws on its own. Its keys: `p` prints `> prompt`, `q` quits (`r`, the block again, is not used since #271). `$G/b47/G219.sh <run> <card json>` = the row header with `<job>` = `G219`, then `cp $R/quiet.py $W/bin/codex && chmod 755 $W/bin/codex; export CARD_JSON=$2; exec $T run codex`.

Two runs: `G219-100` (window **100x40**, `$R/wide5.json`, card 82x23) and `G219-120` (window **120x40**, `$R/wide6.json`, card 88x23). Log `answer.txt`'s first line: `… as a bar-line card (id …, 82x23 cells)` (or 88x23). A card no wider than the left pane after Cmd+D makes the run VOID by test design.

Since #271 the session is drawn on the alternate screen by Tiles alone, so Ghostty rewraps nothing of it at a split. At a new width the card is scaled into it and drawn again for it once the size stands still (`crates/tiles-cli/src/wrap/compose/refit.rs`). On fm-vps (a pty, 100 → 50 → 100 columns) the card's placement went from 82 columns to 50 and back to 82, a fresh picture each time.

Steps, per run:
1. Wait for the card (`cardwait … 30`). Still `<run>-1-card`.
2. Cmd+D (split right). Do not type in the left pane. Wait 3 s, still `<run>-2-split`.
   - **PASS:** one card on its block's rows in the left pane, drawn again as wide as the pane (its rows as before), whole and crisp; no strip of the chart and no `[tile:` text anywhere.
3. Click into the left pane on a text row away from the card (log the point), type `p`, wait 2 s, still `<run>-3-prompt`.
   - **PASS:** as step 2, with `> prompt` under the block.
4. Click into the right pane, Cmd+W, wait 3 s, still `<run>-4-closed`.
   - **PASS:** one card on its block, drawn again at its full width, whole; no strip, no second copy, no `[tile:` text.
5. Type `q`, wait 2 s, still `<run>-5-quit`, close the window by its pid.
   - **PASS:** the shell is back, and under its lines the harness's last screen is printed once, the card's rows blank; no picture, strip or `[tile:` text.

Paste every trace line holding `whole:`, `hold:`, `settle:` or `compose:`, with its time.
- **G219 PASS** = steps 2-5 PASS in both runs.

## Job G224: the start and quit, and a split below (R-T1, #203's and #224's cases, on the composed screen)

`inline.py` with `CARD_SCALE=0.5` (the card side alone draws at half scale, so the bar card is 58x11, short enough for a split-down half; b41's gate). `$G/b47/G224.sh <run> <pre>` = the row header with `<job>` = `G224`, then:

```
cp $R/inline.py $W/bin/codex && chmod 755 $W/bin/codex
export CARD_JSON=$R/bar.json CARD_SCALE=0.5 AFTER=3 BLANK=1
case $2 in top) clear;; mid) seq 1 15;; last) seq 1 200;; esac
exec $T run codex
```

1. **Start and quit (#203's case), three runs, window 100x40:** `G224-top`, `G224-mid` and `G224-last`. Each: wait for the card, still `<run>-1-card`, type `p`, wait 1 s, still `<run>-2-typed`, type `q`, still `<run>-3-quit`.
   - Since #271 the session is drawn on the alternate screen: while it runs the window shows the harness's screen from its top row, and the shell's `seq` lines come back when it quits.
   - **PASS:** in `-1-card` and `-2-typed`, the card covers exactly the block's rows, under `stand-in reply`; `after the block 1` to `3` sit right under the card, and `typed` comes under them. In `-3-quit`, the shell's lines are back where they were (`top`: none; `mid`: 1 to 15; `last`: the end of 1 to 200), and under them the harness's last screen is printed once (`stand-in reply`, the card's rows blank, the three `after` lines, `typed`), with no picture and no `[tile:` text.
   - **FAIL:** a card off its block's rows, any overwritten line, or a shell line lost or written over after the quit (#203's case).
   - Close each window by its pid.
2. **Split below (#224's case), window 100x39:** run `G224-split` with `<pre>` = `mid`. Wait for the card, still `G224-split-1-card`.
   - Cmd+Shift+D (`chord d "command down, shift down"`), wait 3 s, still `G224-split-2-below`. Log `tput lines` in the new lower pane (type `tput lines` there) and any trace line holding `hold:` or `settle:`.
   - Click into the upper pane on a text row, type `p`, wait 2 s, still `G224-split-3-typed`.
   - **PASS:** one card on its block in the upper pane, with no second copy and no `[tile:` text. The lines under the block are intact, and `typed` is under them.
   - **FAIL:** two cards, a card one row off its block, or token text.
   - Then click into the lower pane, Cmd+W, wait 3 s, still `G224-split-4-closed`.
   - **PASS:** one card on its block, no second copy, no `[tile:` text. Since #271 the session is on the alternate screen, which Ghostty does not pull back on a close, so #250's main-screen case cannot arise: a stray copy here is a **FAIL**.
   - Type `q`, then close by pid.
- **G224 PASS** = step 1 PASS in all three runs and both of step 2's PASS lines.

## Routes B and C

- **Route B:** every job runs as written, with `TAG=v0.4.0-rc.<n>` from the message (the RC binary prints `tiles 0.4.0-rc.<n>`).
- **Route C:** there is no release. Build the freeze sha plain, as b46's route C says:
  - `( cd $G/b47/src && env -u TILES_DESIGN_PACK TILES_VERSION=0.4.0 RUSTFLAGS="$(sh scripts/release-rustflags.sh)" CARGO_TARGET_DIR=$G/b47/target cargo build --release --locked -p tiles-cli )`;
  - then `mkdir -p $G/b47/bin && cp $G/b47/target/release/tiles $G/b47/bin/tiles`.
  - Every job runs on that binary, and every line says **plain build**. fm-vps judges plain colours instead of A4.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b47/out`, `$G/b47/ws` and the stills on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b47-<job>` as soon as that job ends**, through the push guard. Each job's `results.txt` holds:
- step 0's lines: the route line, `REL`, the release's asset list and the "271 in RC" line; the RC binary's `--version`, `--licence`, sha256, `file`, `xattr` and `codesign` lines;
- the lib's sha and lib.sh's sha256 (when used); every rig file's sha256;
- each terminal's version and how it was installed; the Sparkle defaults read back (Ghostty); the doctor lines; every window size asked and given (`tput cols`, `tput lines`);
- every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; every point;
- per step **PASS / FAIL / VOID / NOT RUN** with what the still shows; the pasted trace lines;
- each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** delete `$G/b47/bin`, `$G/b47/dl` and any build folder; `git worktree remove $G/b47/src`; log `du -sh $G/b47`. After a failed push, keep `out`, `ws` and the stills. Close all you opened, by pid. Last line: `B47 DONE`, with each job's verdict and Grok's weekly %.
