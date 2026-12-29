# GROK-B52: start, echo and idle cost in Warp and Rex under the 28 Dec load rule (b) (B48 WK, B49R RK again), whichever VM is free, Tue 29 Dec 2026

Repo https://github.com/tileshq/tiles. **Whichever Grok VM is free** (VM-A or VM-B), after GROK-B51 or on the other VM; close every window first. No coding tool's model is used here (a stand-in only); no sign-in to any app; never type a password. This brief and its rig files come from branch `scratch/grok-b52-brief` at the commit named in the message. Read them from that commit only, and check every sha256 below before you use a file. **Stills only:** never a recording or video of any sort (owner rule).

| Job (in this order) | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|
| `WK` | `scratch/grok-b52-WK` | R-K1: the composed screen's start, echo and idle cost in Warp, 20 sessions with Tiles and 20 without, interleaved | RC v0.4.0 | Warp |
| `RK` | `scratch/grok-b52-RK` | R-K2: the same in Rex | RC v0.4.0 | Rex |

## Files (from `scratch/grok-b52-brief`)

| Path | sha256 | What it is |
|---|---|---|
| `b52/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` | the push guard (b44's to b51's) |
| `b52/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` | the RC1 batches' shell helpers, with `vis`, `fits`, `place` |
| `b52/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` | GROK-B51's helpers, the same file: here only its `rexready` (a Rex shell tab by keyboard) |
| `b52/rig/cost.py` | `4b1d0355c31b02bb7b12304ec4d23112847e8503b990f2d8b83eae9f7dcec5b6` | B48's and B49R's `cost.py` with one change: `--control bare:SOFF,EOFF`, rule (b) |

Copy them to `$G/b52/rig/` and check them. A mismatch stops the job that uses the file. `guard.sh` goes to `$G/b52/guard.sh` too (see the push guard).

## What B52 changes (read this first)

**The load rule.** B48's WK and B49R's RK measured, but every rule went **VOID (load at or over 2)**: their 1-minute loads ran 2.00 to 10.83, and a load under 2 cannot be held on these VMs. Main's rule (b) of 28 Dec for Grok's WK, RK and C72 rows replaces that gate: **interleaved ON/OFF pairs, the bare stand-in as the load control, judged by the ratio, no absolute load gate.** In `cost.py` that is `--rule ratio --control bare:400,1.0`:
- each round is one session **with Tiles** (ON, `$T run codex`) then one **without** (OFF, the stand-in alone), so every ON session has an OFF one beside it under the same load;
- **start** PASS: ON's start median <= OFF's x1.10 and ON's p90 <= OFF's x1.15 (C72's factors); **echo** PASS: ON's echo median <= OFF's x1.10 + 1 ms;
- **the load control:** the bare stand-in's own medians. Start is VOID only when OFF's own start median is over **400 ms**, echo only when OFF's own echo median is over **1.0 ms** (B48 WK's and B49R RK's OFF medians were 268.0 and 263.8 ms, 0.06 and 0.07 ms, at loads up to 10.8: a stand-in slower than that means the VM itself was starved);
- **load** is RECORD: measured at each session and at the end, written, never judged;
- idle, picture and the ON traces keep their B48/B49R rules;
- the start line also gives the per-pair ratios ON(i)/OFF(i) (median and p90), for reading only.

`--settle 0`: cost.py no longer waits for the load to fall under 2 before it starts.

**What the old numbers say under this rule** (fm-vps replayed B48 WK's and B49R RK's own `sessions.jsonl` through the new `cost.py`; nothing was rerun there): B49R RK would be **PASS** (start median x1.07, p90 x0.96; echo 0.36 against a limit of 1.07 ms). B48 WK would be **FAIL** on its start p90 alone: x1.16 against x1.15 (median x1.07; echo PASS). Main read both sets as "same as SAI-459, nothing new". So: log the verdict as `cost.py` writes it, and beside it the four figures (start median and p90 ratio, echo ON and OFF median) next to B48 WK's or B49R RK's. A start FAIL on the p90 alone with the median within x1.10 is labelled **"FAIL (p90 only; compare SAI-459)"** in `results.txt`; fm-vps and main judge whether it is new.

**Rex (B49R RD went VOID):** the Rex tab comes from B51's fixed `rexready` (keyboard only: `open -a`, Cmd+T, a marker line that must also write `stty size`). Rex's onboarding is never walked or clicked.

**The screen.** 1280x800 points at 1x; the visible frame is 1280x699 at 0,30. Run `vis` once per job (`screen 1280x800, visible frame 1280x699 at 0,30`) and `fits <pid> <tag>` after every window opens or changes size: `OVER THE SCREEN` makes that run VOID (rig), never FAIL.

| Window | Terminal, font | Asked | Size (pt = px at 1x) | Fit against 1280x800 (frame 1280x699 at 0,30) | Rows x cols it gives | Rows and cols the check needs |
|---|---|---|---|---|---|---|
| WK | Warp, default (cell 8x16 device px) | `place $PW 1000 690` | 1000 x 690 at 0,30 | x 0 + 1000 = 1000 <= 1280; y 30 + 690 = 720 <= 729 | about 40 x 89 (B48 at 1000 x 699: 41 x 89) | at least 38 rows (the stand-in echoes at row 38) and 51 columns |
| RK | Rex, Cmd+0 (column 7 pt, chrome 41 pt) | `place $PX 1000 690` | 1000 x 690 at 0,30 | x 0 + 1000 = 1000 <= 1280; y 30 + 690 = 720 <= 729 | about 45 x 104 (B49R: `size.txt` 104 and 45) | at least 38 rows and 51 columns |

Fewer than 38 rows: Cmd+- once, a fresh tab, `stty size` again, up to three times (log each); still fewer: that job is VOID (size).

## Step 0: release, screen, auth, Grok %

- **VM:** log which VM this is and `sw_vers`.
- **Release (route A, `TAG=v0.4.0`):** `gh release view $TAG -R tileshq/tiles --json tagName,isPrerelease,publishedAt,assets --jq '.tagName, .isPrerelease, .publishedAt, (.assets[].name)'`; log it. Needed: `isPrerelease` false and the assets `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`, `tiles-$TAG-aarch64-apple-darwin.tar.gz`. No release: both jobs are NOT RUN.
- **Screen:** `vis`. Log `sysctl -n hw.ncpu hw.memsize` and `sysctl -n vm.loadavg`.
- **Auth and token check first:** the push auth steps (last section), then push an empty branch `scratch/grok-b52-token-check` through the guard and delete it. If auth cannot be restored, run the jobs anyway, keep every result on the VM, and say so.
- **Grok %:** log the weekly % at the start, after each job and at the end. The hard stop is **99%**. At **98%**, finish the job in progress, push it, write `NOT RUN: Grok budget` for each job left, and stop.
- **Do not delete `scratch/grok-b26-*` through `scratch/grok-b51-*`.**

## Mandatory: ps and the push guard (every job script and every driver step follows this)

1. **`ps` only as `ps -axo pid,ppid,tty,comm`**. Never `ps` with arguments shown (no `-f`, `-o args`, `-o command`, `-ww`, `ps aux`, `ps -t`), and no `pgrep` or `lsof`.
   - To find the pid of an app you opened: take `ps -axo pid,ppid,tty,comm` before and after `open -na` (`snap` and `newpid` in `rc1.sh`); the new row whose `comm` is the app's binary (`…/Warp.app/Contents/MacOS/stable`, `…/Rex.app/Contents/MacOS/Rex`) is yours. Log the rows you used. `cost.py` reads its own sessions' process trees the same way.
2. **Push guard, before every push** (the token-check branch too). Copy `b52/rig/guard.sh` to `$G/b52/guard.sh`, **outside every result branch**, and never stage it. It holds the six patterns P1-P6, each written in two pieces.
   - Run it as follows: `git add` everything for the push; `$G/b52/guard.sh <clone> $G/b52/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only, never a pattern); `git add results.txt` and run the guard again; commit and push **only after a run that exits 0**.
   - If the guard exits non-zero twice, do not push that branch; say so in the chat. If `results.txt` itself is dropped, the job is VOID: say so in the chat, with the dropped list.
   - `-I` skips binary files: the stills (PNG) are compressed pixels, and they are stills of scratch windows only, so take no still of a window that shows a token.
3. A dropped file is not proof. If a row's proof is dropped, that row is VOID.

## Guardrails

- **Build:** both jobs run the release's own `tiles` (route A); every line says **RC v0.4.0 release binary**.
- **Folders** (`G` = the VM user's real home): downloads `$G/b52/dl`; the RC binary `$G/b52/bin/rc/tiles`; work folders `$G/b52/ws/<run>`; `HOME=$G/b52/home` (made empty once, shared by both jobs); output `$G/b52/out/<job>`: every still, log and result of a job goes there, named `<run>-<step>.png`.
- **Helpers:** in each job's driver shell, `G=<real home>; B=b52; JOB=<job>; . $G/b52/rig/rc1.sh; . $G/b52/rig/b51.sh`. `rc1.sh` sets `O=$G/b52/out/<job>` and builds its Swift helpers into `$G/b52/h` once. Use its `log`, `ty`, `typ`, `chord`, `frontpid`, `prompts_now`, `snap`, `newpid`, `psrow`, `still`, `get_geom`, `vis`, `fits`, `place`, `stopapp`, and `b51.sh`'s `rexready` (B49R's lib `rexready` is not used).
- **Keys** through System Events only (`rc1.sh`). Never `osascript` with `tell application "Warp"`, `"Rex"`, `"Ghostty"`, `"iTerm"` or `"Terminal"`: Warp comes to the front with `open -a /Applications/Warp.app`, Rex with `open -a /Applications/Rex.app`.
- **Hands off the VM while `cost.py` runs:** no other app, no typing, no pointer; only the stills named below.
- **Pre-job check (each job):** `prompts_now <job>-start` and a whole-screen still `<job>-start`. A dialog or sheet that the allowed list below does not name makes that job VOID, with that still. A dialog mid-run makes that run VOID.
- **Never type a password.** A password prompt: take still `<job>-password-prompt`, the job is VOID, stop it.
- **Stills only.** No `screencapture -v`, no screen recording, no video, no ffmpeg, no frame counting.
- Never kill by pattern. Stop only what you started, by pid (`stopapp`). **Exit 0 is never a pass.**
- A Gatekeeper or "damaged" prompt **on the tiles binary itself** is a finding, not only a VOID. Take a still, log its full text, stop the batch and push.

## Allowed clicks, only these (still and full text first)

- **Gatekeeper Open**, once, for Warp or Rex, only when the dialog names that app; log its "… downloaded this file …" line. A dialog for any other app or helper: no click, VOID.
- **Don't Allow** on "“anyrun-guest-agent-launcher” would like to access data from other apps", every time; then check `frontpid`. If a key of the run went to the dialog, that run is VOID and may be run again once.
- **Cancel** on SecurityAgent "Keychain Not Found". **Don't Allow** on Rex's microphone prompt.
- **Warp setup clicks only:** Get started, Next, Next, Skip (on Create an account), Skip for now. Stop and quit Warp by pid at anything naming log in, sign up, "Continue with" or create account. Any Safari window = VOID. Warp's own in-window banners (AI, agent, "Warpify", tips, restored tabs) are not system dialogs: never click them, log them, carry on.
- **Rex:** keys only, through `rexready`. Never a click on Rex's onboarding, its sidebar or its buttons. Any sign-in screen or Automation prompt: no click, RK VOID.
- A click on our window's title bar when `frontpid` is wrong (once; two misses: that run is VOID).
- No Automation Allow, no Accessibility or Screen Recording grant, no System Settings change. Any other dialog: no click, that job is VOID.

## The RC binary (once, before the first job)

```
mkdir -p $G/b52/dl $G/b52/bin/rc $G/b52/home $G/b52/out
for f in install.sh SHA256SUMS SHA256SUMS.sig tiles-$TAG-aarch64-apple-darwin.tar.gz; do
  curl --proto '=https' --tlsv1.2 -fsSL -o $G/b52/dl/$f "https://github.com/tileshq/tiles/releases/download/$TAG/$f" || echo "download failed: $f"
done
( cd $G/b52/dl && shasum -a 256 -c SHA256SUMS --ignore-missing )
env -i HOME=$G/b52/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_BIN_DIR=$G/b52/bin/rc \
  TILES_ARCHIVE=$G/b52/dl/tiles-$TAG-aarch64-apple-darwin.tar.gz TILES_SUMS=$G/b52/dl/SHA256SUMS \
  sh $G/b52/dl/install.sh 2>&1 | tee $G/b52/out/install.txt
```

Log `$G/b52/bin/rc/tiles --version` (`tiles 0.4.0`), line 2 of `--licence` (`Design pack 3: …`), its `shasum -a 256`, `file` (`Mach-O 64-bit executable arm64`), `xattr -l` (no quarantine), `codesign -dv … 2>&1 | head -5`.

## Row scripts

Every row script, `$G/b52/<run>.sh`, starts with these lines, with `<run>` and `<job>` filled in:

```
#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=<real home>; W=$G/b52/ws/<run>; R=$G/b52/rig; O=$G/b52/out/<job>
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b52/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b52/bin/rc/tiles W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/<run>-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/<run>-env.txt
```

Type each as `bash $G/b52/<run>.sh` in a fresh tab of the terminal under test. The doctor script `$G/b52/doctor.sh <app>` = the row header with `<run>` = `<app>-doctor` and `<job>` = the job, then `stty size; $T doctor | tee $O/doctor.txt; $T check; echo "check exit $?"`, ending `exec /bin/bash --noprofile --norc -i`. The cost script `$G/b52/<job>.sh` = the row header with `<run>` = `<job>`, then:

```
/usr/bin/python3 -I $R/cost.py --tiles $T --out $O --label <job> --rule ratio --control bare:400,1.0 --settle 0; echo "cost exit $?"
exec /bin/bash --noprofile --norc -i
```

**What `cost.py` does** (B48's and B49R's, unchanged but for the control): a pty relay between the terminal and each session it starts: 20 rounds, each one cold session **with Tiles** (`$T run codex`) then one **without** (the stand-in `codex` alone), 40 sessions. Each session gets a fresh HOME and cache, a card made beforehand by `$T card`, and batch 4's stand-in `codex` byte for byte (it prints READY, the card's block and BLOCKEND, echoes each key at row 38 and quits on `q`). It measures at the relay: **start** (spawn to READY), **card** (to BLOCKEND), **echo** (50 keys 150 ms apart, each to the read that brings it back), **idle** (in rounds 1, 8 and 15, the CPU of the session's process tree over 60 s, with `ps -axo pid,ppid,tty,comm` only), **load** (the 1-minute load at each session and at the end). It types and clicks nothing itself and takes about 17 minutes.

**What the result says.** `<job>-result.txt`'s first word is the row's verdict, then each rule's:
- **start** and **echo**: rule (b) above, PASS, FAIL or VOID (the bare stand-in over its ceiling; measured …);
- **idle** PASS: the median idle CPU with Tiles is at most the median without + 0.5 %;
- **picture** PASS: every card's picture is sent within 1 s of BLOCKEND;
- **ON traces** PASS: each session with Tiles says its card `whole:`, and none says `compose: gave up`; the route is logged (`kitty-precut` expected in both);
- **load** RECORD.
- **Job PASS** = the verdict is PASS. A FAIL names the rule; a start FAIL on the p90 alone with the median within x1.10 is written as `FAIL (p90 only; compare SAI-459)` with the figures (see above). VOID only when the bare stand-in was over its ceiling and nothing FAILed.

## Job WK: Warp (R-K1)

1. If `/Applications/Warp.app` is missing, `brew install --cask warp`. Log Warp's version (`defaults read /Applications/Warp.app/Contents/Info CFBundleShortVersionString`). `snap warp; open -na /Applications/Warp.app; sleep 8; PW=$(newpid warp Warp.app/Contents/MacOS/)`; `psrow $PW`. Gatekeeper and Warp setup only as the allowed list says. `vis`. `place $PW 1000 690` (it logs `fits place: …`). Whole still `WK-1-open`; log Warp's banners (never clicked).
   - Warp's own shell is left as it is (its `WARP_*` variables drive Warp; each row script unsets them for its own child). Each run gets a fresh Warp tab (`chord t "command down"`, `prompts_now` first).
   - The first Warp row of a job has exited in 0.2 s before (mac-list section 3). If a row script exits at once, run it once more under `bash -x` and log the output; a second exit is VOID (rig).
2. **Doctor:** in a fresh tab, `bash $G/b52/doctor.sh warp`. Wait 5 s, still `WK-2-doctor $PW`. Log `stty size`, the terminal, route, cell and scale lines and `check exit`. It must say `warp` and `kitty-precut`, and `stty size` at least 38 rows and 51 columns (the size rule above). `text` or "inside tmux": WK VOID (rig); push the doctor file and `env.txt`.
3. **The run:** a fresh tab, `prompts_now WK`, type `bash $G/b52/WK.sh`. Log `sysctl -n vm.loadavg`. After 10 s, still `WK-3-start $PW`. Then hands off.
4. Wait for `$G/b52/out/WK/WK-result.txt`: check every 60 s, up to 40 minutes, touching nothing else. Then log `sysctl -n vm.loadavg` and take still `WK-4-end $PW`. No result in 40 minutes: still `WK-4-stuck`, WK is VOID (rig); close the tab.
5. Paste `WK-result.txt` whole into `results.txt`, then the labelled line (above) with B48 WK's figures beside it: start median ratio x1.07, p90 x1.16, echo ON 0.34 OFF 0.06 ms. `rm -rf $G/b52/out/WK/WK-lab` (40 labs of cards). `stopapp $PW`. Push `WK-result.txt`, `WK-log.txt`, `WK-sessions.jsonl`, the two ON traces (`WK-s00-on-trace.txt`, `WK-s02-on-trace.txt`), the doctor file, the size and env files and the stills.

## Job RK: Rex (R-K2)

1. If `/Applications/Rex.app` is missing: `brew install --cask rex-app 2>&1 | tail -3`. Log Rex's version. `$G/b52/h/m m 640 5`. `snap rex; open -na /Applications/Rex.app; sleep 8; PX=$(newpid rex Rex.app/Contents/MacOS/)`; `psrow $PX`. Gatekeeper Open for Rex and Don't Allow on its microphone prompt only. `vis`, `fits $PX RK-open`. Whole still `RK-1-open`: log what Rex shows (no click on it, ever).
2. **A shell tab:** `rexready $PX $G/b52/ws/rexready`. Log every line it prints and push its stills (`rexready-<try>.png`). No shell tab after 2 tries: RK is VOID (rig): push the stills and say what each shows.
3. **Size:** `chord 0 "command down"` (Rex's default font), then `place $PX 1000 690`, wait 2 s, `fits $PX RK-tab`. A fresh tab (`chord t "command down"`), `bash $G/b52/doctor.sh rex`. Wait 5 s, still `RK-2-doctor $PX`. Log `stty size` (the size rule above), the terminal, route, cell and scale lines and `check exit`. It must say `rex` and `kitty-precut`. `text` or "inside tmux": RK VOID (rig).
4. **The run:** a fresh tab, `prompts_now RK`, type `bash $G/b52/RK.sh`. Log `sysctl -n vm.loadavg`. After 10 s, still `RK-3-start $PX`. Then hands off.
5. Wait for `$G/b52/out/RK/RK-result.txt` as WK step 4 (stills `RK-4-end` or `RK-4-stuck`).
6. Paste `RK-result.txt` whole into `results.txt`, then the labelled line with B49R RK's figures beside it: start median ratio x1.07, p90 x0.96, echo ON 0.36 OFF 0.07 ms. `rm -rf $G/b52/out/RK/RK-lab`. `stopapp $PX`. Push as WK step 5, with `RK-` names.

## Push auth, results and the end

**Push auth, before every push** (the token-check branch too):
1. `gh auth status` (log only its `Logged in` / error line and the account name; never `--show-token`, never paste a token line).
2. Token invalid or expired: restore it the way this VM normally restores its GitHub auth. Grok types no new credential into any prompt or page and enters no device code. Then `gh auth status` again.
3. Still failing: do not push. Write `push failed: auth` (with the status error line) as the last line of `results.txt`, keep `$G/b52/out` and `$G/b52/ws` on the VM untouched, and say so in the chat with `results.txt` pasted in full.

**Push each job's branch `scratch/grok-b52-<job>` as soon as that job ends**, through the push guard. Each result branch is an orphan branch in a clone of its own, `$G/b52/push/<job>` (never `$G/b52/out`): copy the job's files into it, then run the guard on that clone. Each job's `results.txt` holds: the VM; step 0's lines (release, screen, `hw.ncpu`, `hw.memsize`); the RC binary's lines and **RC v0.4.0 release binary**; every rig file's sha256; the terminal's version and how it was installed; the `vis` line and every `fits`, `place` and geometry line; `size.txt`, `stty size`; every `prompts_now` output and system prompt seen (text, when, what was clicked under which rule); Warp banners seen; the `ps` rows used; the doctor lines; `sysctl -n vm.loadavg` before and after; `<job>-result.txt` whole and the labelled line; each `gh auth status` line; the guard's dropped list or "guard: nothing dropped"; Grok % at the start and end; wall time.

**End:** close all you opened, by pid. Then, **only when every job's branch was pushed and read back** (`git ls-remote origin 'refs/heads/scratch/grok-b52-*'` lists each pushed job), clean the batch folder: `rm -rf $G/b52`, then log `ls -d $G/b52` (it must say `No such file or directory`). After a failed push, delete only `$G/b52/bin` and `$G/b52/dl`, keep the rest and log `du -sh $G/b52`. Last line: `B52 DONE`, with the VM, each job's verdict and Grok's weekly %.
