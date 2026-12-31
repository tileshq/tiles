# GROK-B69: motion rows on the combined try build: every frame of a chart's arrival and scroll, judged, in Rex, Warp, Ghostty and iTerm2 (31 Dec 2026)

Repo https://github.com/tileshq/tiles. **VM A only.** No sign-in to any coding tool or app; OpenCode runs only on B66's
scripted model; never type a password. Nothing here signs or publishes anything; no secret is used.

**What is tested:** the combined try build, branch `try-combined-20261231` pinned at
`da2f2d25cc50d0ec7fd5d0013065b15d1c106bf1` (main `8d6eac3f8` plus fixes for a chart's entrance, the blink while scrolling
on Rex, the grey fill behind a chart, a chart vanishing while OpenCode asks to allow a tool, and a chart shown in reading
order at its block's first row). Main `8d6eac3f8c34845a273bcd0c294a7a5d2cb835e2` (the branch's merge base) is the
baseline. These rows record **Tiles' own output, timed** (`script -r`), and stills of the test window around each chart
and scroll, and judge **every frame** from the chart's arrival to the turn's end with motion.py. They scroll with the
**mouse wheel** (real CGEvent scroll-wheel notches) as well as Page Up/Down.

| Job | VM | Branch | What it checks | Builds | Terminals |
|---|---|---|---|---|---|
| `MR` | A | `scratch/grok-b69-MR` | Two charts, then six wheel bursts and Page Up/Down; judged ENTRANCE, BLINK, VANISH, LINE, COLOUR per chart | `try` (`da2f2d25…`), `main` (`8d6eac3f8…`) | Rex, Warp, Ghostty, iTerm2 |

## Shared sections: B66's brief

Everything not written here is as in `b66/brief.md` at `scratch/grok-b66-brief` @ `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9`
(sha256 `89f77c1a844f33af28bb8335c9ffc61a5ff11bad0a489d3e2f40d4617971dded`): "Step 0", "Mandatory: ps and the push guard",
"Guardrails" (its "Stills only" line included, unchanged), "Allowed clicks", "Build", "Row scripts", "The scripted model",
"Opening a Ghostty window", Job PG's Warp and Rex opening lines, and "Push auth, results and the end". **Names:** every
`$G/b66` path becomes `$G/b69`, `b66`/`B66` names become `b69`/`B69`, the last line is `B69 DONE`. Jobs B66 names that this
batch does not (R419, T500, PG, MCPLIFE, LEGS) are not run. **Heads** in Step 0: log
`git ls-remote https://github.com/tileshq/tiles.git refs/heads/main refs/heads/try-combined-20261231`.
**Grok %:** at 80% or more at the start, run only `MR-rex-try` and `MR-rex-main`; B66's hard stop at 80% mid-batch holds.

## Rig files

Copy B66's `b66/rig/` (B66's table) to `$G/b69/rig/`, then add this batch's files from `scratch/grok-b69-brief`, each
checked against `b69/sha256.txt` (a mismatch stops the batch):

| Path | What it is |
|---|---|
| `b69/rig/motion.py` | the judges over Tiles' timed bytes (ENTRANCE, BLINK, VANISH, LINE) and COLOUR's sampler |
| `b69/rig/ofs.py` | the VT (text cells and a picture layer) that motion.py replays the bytes on |
| `b69/rig/mcolour.py` | COLOUR over the stills |
| `b69/rig/mrow.sh` | driver helpers: `burst_on/off`, `mark`, `wheel`, `wheels`, `pgkeys`, `judge` |
| `b69/rig/slowstart.sh` | B66R's `slowstart.sh` (the scripted model in a session of its own, perl `setsid`), put over B66's |

## Stills

B66's "Stills only" line stands. `MR_NO_STRIP=1` is set in the driver shell before `. mrow.sh` (it is also mrow.sh's
default): `burst_on` takes `screencapture -x -o -t jpg -l <window id>` stills of **our own test window only**, one
moment each, about 5 a second, from just before each run's first chart to the end of its scrolls. No ScreenCaptureKit, no
`screencapture -v`, no video, no other window, no whole screen. ENTRANCE, BLINK, VANISH and LINE judge every frame from
Tiles' recorded bytes, not from the stills; only COLOUR reads the stills.

## Builds (VM A, once, before the first run)

B66's "Build" with these two, in this order: `try:da2f2d25cc50d0ec7fd5d0013065b15d1c106bf1` and
`main:8d6eac3f8c34845a273bcd0c294a7a5d2cb835e2`, each `env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b69/target cargo
build --release --locked -p tiles-cli` (no design pack, no features; `--version` prints `tiles 0.0.0`).

- **Before the try build:** `git -C $G/b69/repo fetch origin try-combined-20261231 main`, then
  `git ls-remote https://github.com/tileshq/tiles.git refs/heads/try-combined-20261231` must print exactly
  `da2f2d25cc50d0ec7fd5d0013065b15d1c106bf1`. **Anything else: do not build it, and do not build any other sha;** every
  `try` run is NOT RUN ("branch moved to <sha>"), run only `MR-rex-main`, push, and say so in the chat.
- After the build, `git -C $G/b69/src/da2f2d25 rev-parse HEAD` must print `da2f2d25cc50d0ec7fd5d0013065b15d1c106bf1`.
- `main` builds the pinned `8d6eac3f8` even if main has moved; log the new head next to it.

## Row scripts (changes to B66's)

Two changes; the rest of B66's row script stays.

1. **Before the doctor line**, the calibration screen the colour judge reads the cell grid from (a full row of blocks on
   the first and last rows, 2 s), and its time:
   ```
   /usr/bin/python3 -c 'import os,sys;c,r=os.get_terminal_size();sys.stdout.write("\033[2J\033[H"+"\u2588"*c+"\n"*(r-2)+"\u2588"*c);sys.stdout.flush()'
   perl -MTime::HiRes=time -e 'printf "%.3f\n", time' > $O/<run>.calib; sleep 2; clear
   ```
2. **`$T run opencode` becomes** `script -q -r $O/<run>.rec $T run opencode` (macOS script: `-r` records every byte the
   program writes, with its time). The window is never resized during a row (macOS script passes the size only at start).
   Also `export TILES_COMPOSE_RECORD=$O/<run>.tlog` next to `TILES_TRACE`.

Row `MR-rex-e0` adds `export TILES_COMPOSE_EARLY=0` before `script`: every card is held to its block's last row and
revealed there (the held path), on the try build.

## Job MR (VM A): motion in Rex, Warp, Ghostty and iTerm2

Driver shell: `G=<real home>; B=b69; JOB=MR; export MR_NO_STRIP=1; . $G/b69/rig/rc1.sh; . $G/b69/rig/b51.sh; . $G/b69/rig/mrow.sh`.
Log mrow.sh's first line (`MR_NO_STRIP='1'`). Scripted model, pace 0.05 (`slowstart.sh … 0.05 $G/b69/home-s`), one model per
run (b69's `slowstart.sh` starts it in a session of its own), stopped by its pid after. **Before each chart's prompt**,
`curl -s -m 3 http://127.0.0.1:$(cat <model folder>/port)/v1/models` must print `{"models": []`…; if it does not, that
run is VOID (rig): close it and run it once more from its first step.

Runs, in this order (`<bin>` = `$G/b69/bin/<Bin>/tiles`):

| Run | Terminal | Bin | Extra |
|---|---|---|---|
| `MR-rex-try` | Rex | `try` | — |
| `MR-rex-main` | Rex | `main` | — (the baseline) |
| `MR-warp-try` | Warp | `try` | — |
| `MR-gh-try` | Ghostty (140x39) | `try` | — |
| `MR-it-try` | iTerm2 | `try` | — (iTerm2 opened `open -na /Applications/iTerm.app`; missing: NOT RUN) |
| `MR-rex-e0` | Rex | `try` | `TILES_COMPOSE_EARLY=0` |

Open each terminal as B66 says (Rex: PG's Rex lines and `rexready`; Warp: PG's Warp lines; Ghostty: "Opening a Ghostty
window"). The doctor line must say `rex`/`warp` and `kitty-precut`, `ghostty` or `iterm2` and their picture route; `route
text` or `inside tmux`: VOID (rig). Then, with `<p>` the window's pid:

1. `burst_on <run> <p>`; type `bash $G/b69/<run>.sh`; wait for `$O/<run>.calib` and 15 s more.
2. `mark <run> chart c1; ty "chart weekly as bars"`; wait for a `whole:` line in the trace (60 s), 6 s more.
3. `mark <run> chart c2; ty "chart churn as bars"`; wait for a second `whole:` line (60 s), 6 s more.
4. `wheels <run> <p>` (six wheel bursts, 1.5 s apart), then `pgkeys <run>` (Page Up x3, Page Down x3), 3 s more.
5. `mark <run> end all; burst_off <run>`; `/exit`, Return; log `status.txt`; `kill $MP`; close the window as B66 says.
6. `judge <run> $(sed -n 2p $O/<run>-size.txt) $(sed -n 1p $O/<run>-size.txt)`: writes `<run>-motion.txt`,
   `<run>-motion.json`, `<run>-colour.txt`. Log their last lines. Push `<run>.rec`, `<run>.marks`, `<run>.calib`, the
   `.tlog`, the trace, the doctor and size files, the `-strip/` folder as `judge` left it (every JPEG and `times.txt`,
   one PNG in ten), and the three judge files.

Wall time: about 4 min a run (2 charts at pace 0.05 about 70 s, wheels and keys 25 s, open/close 60 s, judge 30-60 s),
**about 25 min for the six runs**, plus the two builds (B66's build times: about 6-9 min each on VM A).

## Verdicts (per run, from the judge files; Grok copies them, firstmate judges the pushed files)

- `ENTRANCE` FAIL: fewer than 5 distinct card states over 300-500 ms after the card's first picture.
- `BLINK` FAIL: a span of at most 1 s in which a shown card's rows lose their picture while its room stays.
- `VANISH` FAIL: a card, or card and room, that leaves (not by the screen's edge) and comes back.
- `LINE` FAIL: the text next to the card moves by a different amount than the card between two frames. **As built:**
  every out-of-step step counts, with no exemption for a settle; a card shown in reading order is judged the same way.
- `COLOUR` FAIL: over 20% of the room's cells beside the card off the window's background colour (a panel grey).
- **No R2 judge here.** The owner-flow suite's R2 ("no partial or growing card") is not one of B69's judges; by main's
  call, a partial or growing card in the 600 ms after its first picture is the entrance and fails nothing (only after
  those 600 ms would R2 apply). Do not add a verdict for it.
- A run's verdict is FAIL if any is FAIL; NOT RUN lines say why (no card, no calibration still).
- Expected, from the fixes and the Linux runs (none of this is a pass rule): `MR-rex-main` FAILs ENTRANCE, BLINK and
  LINE (as main did on Linux). On `try`: ENTRANCE, LINE and COLOUR pass on every terminal; BLINK passes in Rex and on the
  placeholder route (Ghostty, iTerm2) and may still FAIL in Warp (the blink fix covers Rex, WezTerm and VS Code, not
  Warp); VANISH has a known open case on the try build (a chart can vanish for a few seconds partway through its
  entrance, seen in kitty). `MR-rex-e0` is the held path on try; its first Mac verdicts are this batch's.
