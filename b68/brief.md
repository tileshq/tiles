# GROK-B68: #419's held screen after its stale-width fix (10 head tries, recorded), and #399's known terminal started from a herdr pane, Thu 31 Dec 2026

Repo https://github.com/tileshq/tiles. **VM A only** (both jobs open windows): R419 first, then H399. VM B gets nothing from B68. No sign-in to any coding tool or app; OpenCode runs only on this batch's scripted model; never type a password. **Nothing here signs or publishes anything; no secret is used.** This brief and its one rig file come from branch `scratch/grok-b68-brief` at the commit named in the message; read them from that commit only and check every sha256 below. **Stills only:** never a recording or video of any sort.

| Job | VM | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|---|
| `R419` | A | `scratch/grok-b68-R419` | https://github.com/tileshq/tiles/pull/419 at `72b6a4de631076a82e146801c6fff9ea00874b05` (its new head, the stale-width frame fix): B67's R419 again, **10 counted head tries** and 2 at main `56d60930695a0a138b297b527bc9385683788b81`. Per still: a hit or not (below) | 419 and main release builds | Ghostty |
| `H399` | A | `scratch/grok-b68-H399` | https://github.com/tileshq/tiles/pull/399 at `753625732d13fa8c4d98aea5d321730417385b78`: iTerm2 opened with `open -na` from a shell in a herdr pane is named alone by `tiles doctor`; a real herdr pane still says herdr | 399 build (and main from R419) | Ghostty + herdr, iTerm2 |

## Shared sections: B66, B66R and B67's briefs

Everything not written here is as in these briefs, each read at its commit and checked against its sha256 (a mismatch stops the batch):

| Brief | Branch @ commit | sha256 |
|---|---|---|
| `b66/brief.md` | `scratch/grok-b66-brief` @ `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9` | `89f77c1a844f33af28bb8335c9ffc61a5ff11bad0a489d3e2f40d4617971dded` |
| `b66r/brief.md` | `scratch/grok-b66r-brief` @ `70572eaa3c859a724249cca0e21d448b4f63829e` | `f0607db41aa1d139fe77aa1610ac0f2b7366926a010101fc7eba1f57069cbbc3` |
| `b67/brief.md` | `scratch/grok-b67-brief` @ `61bd95d893017f2262b459269b0f7e82f5fde2ec` | `25ea419a16557f533e29db63aff3b914d514cdf663db5fb5e32c2943f937fa06` |

From B66: "Step 0", "Mandatory: ps and the push guard", "Guardrails", "Allowed clicks", "Build", "Row scripts", "The scripted model", "Opening a Ghostty window", "Job R419" and "Push auth, results and the end". From B66R: its R419 changes. From B67: "Step 0 changes" and "Job R419", as changed below. **Names:** every `$G/b66`/`$G/b67` path becomes `$G/b68` (rig `$G/b68/rig/`, guard `$G/b68/guard.sh`, out `$G/b68/out/<job>`), every `b66`/`b67`/`B66`/`B67` name becomes `b68`/`B68`, and the last line is `B68 DONE`. Jobs those briefs name that this batch does not (T500, PG, PGW, T500R, MCPLIFE, LEGS) are not run.

## Rig files

**Use B67's rig, read from B67's commit:** copy `b67/rig/` from `scratch/grok-b67-brief` @ `61bd95d893017f2262b459269b0f7e82f5fde2ec` to `$G/b68/rig/` (keep `intents/`) and check each file against B67's table (jobs.txt and macleg.sh come along unused). Copy `guard.sh` also to `$G/b68/guard.sh`, outside every result branch, never staged. Then add this batch's file:

| Path (from `scratch/grok-b68-brief`) | sha256 |
|---|---|
| `b68/rig/h399.sh` | `10ec0e7dcd2d7a2b98df707a82f4b3414608bd474b7a65c7233de83f30c0cc1f` |

copied to `$G/b68/rig/h399.sh`. A mismatch anywhere stops the batch.

## Step 0 changes

- **Grok %:** log the weekly % at the start, after each job and at the end. **At 80% or more at the start, run only R419** and write `NOT RUN: Grok budget` for H399. Hard stop at 80% mid-batch as B66 says.
- **Heads:** log `git ls-remote https://github.com/tileshq/tiles.git refs/heads/main refs/pull/419/head refs/pull/399/head`. Both jobs build the pinned shas even if a head has moved; log the new sha next to the pinned one.
- Do not delete `scratch/grok-b26-*` through `scratch/grok-b67w-*`.

## Build (VM A, once, before R419)

B66's Build section with these three: `419:72b6a4de631076a82e146801c6fff9ea00874b05`, `main:56d60930695a0a138b297b527bc9385683788b81`, `399:753625732d13fa8c4d98aea5d321730417385b78`. Fetch `+refs/pull/419/head:refs/remotes/origin/pr/419`, `+refs/pull/399/head:refs/remotes/origin/pr/399` and `main`. Log for each what B66 asks. A failed `399` build makes H399 NOT RUN; a failed `419` or `main` build makes R419 NOT RUN.

## Job R419 (VM A): the held screen after narrowing, recorded, 10 head tries (#419)

**Why again:** #419's head moved to `72b6a4de` with a fix for a frame drawn at the old width. In B67, 0 of 5 head tries at the old head showed the fault, and 1 of 2 main tries did, in its first burst still only (`R419-m2-4-b01`, +0.29 s after the narrowing to 80 was asked: the 140-column prose cut at the right edge and mixed with new text). In that try's next still (`-4-b02`) OpenCode's header row `Title … +` stood **twice**, once at the top over blank rows and once lower down. #419 merges only with **0 head hits**.

B67's "Job R419" exactly (with B66's and B66R's sections it uses), with these changes:

1. **Shas:** head bin `419` built at `72b6a4de631076a82e146801c6fff9ea00874b05`; main bin `main` built at `56d60930695a0a138b297b527bc9385683788b81`.
2. **Tries:** head (`R419-h<n>`): **10 counted tries** (at most 13), all of them, not stopping early. Main (`R419-m<n>`): **2 counted tries** (at most 4), after the head's. A try counts as B67 says (`hold: resized` in its trace, `held-100` taken with fewer than 21 rows typed, env shows `TILES_COMPOSE_EARLY=0` and `TILES_COMPOSE_RECORD`).
3. **The burst starts before the narrowing to 80, not after it.** B67's `place` took about 0.29 s, so its first still came 0.29 s after the ask and could miss the frames in between. In step 3, replace B67's three lines from `sleep 0.3; t80=$(now)…` through `burst <run>-4 $P $t80` with:
   ```
   sleep 0.3; t80=$(now); log "narrow to 80 at +$(echo "$t80 - $t0" | bc) rows $(rows $RD)"
   burst <run>-4 $P $t80 & BP=$!
   place $P 644 699; t80b=$(now); log "narrow to 80 placed at +$(echo "$t80b - $t0" | bc) (+$(echo "$t80b - $t80" | bc) after the ask)"
   wait $BP
   ```
   The burst is still 15 stills 0.1 s apart (B67's `burst` function, unchanged), each with its offset after `t80` in `<run>-burst.txt`. Everything else in step 3 is B67's.
4. **What to write per counted try:** B67's item 7, and for **every** still of the try (`-3-held-100`, `-4-b01`…`-4-b15`, `-5-held-80b`, `-6-final`) one word, **HIT** or **clean**, with the reason for a HIT. A still is a **HIT** if, above OpenCode's input box:
   - (a) any text line is cut at the window's right edge, is longer than the window, or mixes text from two wraps (B67's `e oneusers come back…`, `ctivewe k or a month later.`); or
   - (b) OpenCode's header row (`Title` at the left, `+` at its right) shows **more than once** in the window.
   Judge from the PNG, never from a text transcript of it (B67's transcripts wrote 100-column lines that the stills did not show). Then the try's line: `R419-<run>: hits <n> (<first still>…<last still>)` or `R419-<run>: hits 0`.
5. **Count line** in `results.txt` and the last line: `head hits: <tries with a hit> of 10`, `main hits: <n> of 2`. Write no PASS or FAIL for R419: firstmate judges from the stills and `rec.log`s.
6. **Push** (`scratch/grok-b68-R419`) as B67's item 8, every try's `-rec.log` and every still. If the branch would be over 90 MB, keep every still of every try that has a HIT and every main try, and every other burst still (b01, b03, …, b15) of a head try with none, and say so.

## Job H399 (VM A, after R419): a known terminal started from a herdr pane (#399)

**What #399 changes:** when HERDR_* names are in the env but the terminal itself answers XTVERSION with a name Tiles knows, `tiles doctor` now names that terminal alone (no `inside herdr`) with its own picture route, and adds the note `HERDR_* ignored: the terminal answered XTVERSION itself, where herdr answers libghostty`. A shell in a real herdr pane (where herdr answers `libghostty`) must still say herdr. Main says `iterm2 inside herdr` in the first case (expected contrast).

**Before anything, check the tools; do not install any of them:**
- `command -v herdr; ls -l ~/.local/bin/herdr /opt/homebrew/bin/herdr /usr/local/bin/herdr 2>&1`. **No herdr: H399 is VOID (no herdr on the VM).** Write that, push `results.txt`, and go to the end. Do not install herdr. If found, log `herdr --version` and the first 30 lines of `herdr --help`.
- `ls -d /Applications/iTerm.app /Applications/kitty.app 2>&1`; log iTerm2's version (`defaults read /Applications/iTerm.app/Contents/Info CFBundleShortVersionString`). **No iTerm2: H399 is VOID (no iTerm2).**
- **kitty is not opened** in this batch: kitty cannot open a window on a Grok VM (no accelerated pixel format, B33A and B41). Write `kitty: VOID (no kitty window on Grok VMs; owner's Mac)` whether or not kitty.app is there.

**Steps** (driver shell as B66's Guardrails, `JOB=H399`; `prompts_now H399-start` and still `H399-start` first):
1. **Ghostty window with herdr.** Write `$G/b68/H399-g.sh` as a B66 row script header (it unsets HERDR_*, WARP_*, TMUX, TMUX_PANE, STY; `<run>` = `H399-g`, `<bin>` = `$G/b68/bin/399/tiles`) but **keep the real `HOME`** and end it with `exec <herdr path>` (if `herdr --help` shows a session option, start a new session named `b68`; never attach to a session that was there before; log `ls ~/.config/herdr 2>&1` first). Open it as B66's "Opening a Ghostty window" does, at 120x39. Wait 5 s; still `H399-1-herdr`. If herdr shows a first-run screen, sign-in, or anything but a shell prompt in its pane: still, log its text, H399 VOID (herdr), close by pid.
2. **The real herdr pane.** `frontpid` must be the Ghostty pid. `ty "bash $G/b68/rig/h399.sh herdr $G"`; wait 10 s; still `H399-2-herdr-doctor`. `$G/b68/out/H399/herdr-env.txt` must list `HERDR_PANE_ID` (else H399 VOID (rig): not a herdr pane).
3. **iTerm2 from that pane.** `snap iterm`; in the herdr pane `ty "open -na /Applications/iTerm.app"`; `sleep 8`; `PI=$(newpid iterm iTerm.app/Contents/MacOS/)`; `psrow $PI`. Answer only iTerm2's first-run dialogs from B30's iTerm2 list (still and full text first): Gatekeeper **Open** for iTerm2, **Don't Allow** on local networks, **Cancel** on "Enable Python API?" (box unticked), **OK** on the locale sheet with the offered UTF-8 locale, **Don't Check** on "Check for updates automatically?", **Always Deny** on clearing scrollback. Wait until `prompts_now` is empty; still `H399-3-iterm`. `frontpid` must be `$PI`.
4. In iTerm2's window: `ty "bash $G/b68/rig/h399.sh iterm2 $G"`; wait 10 s; still `H399-4-iterm-doctor`. `iterm2-env.txt` must list `HERDR_PANE_ID` and no `TMUX` (else H399 VOID (rig): the env did not carry over; paste it).
5. Close iTerm2 by `$PI` (`stopapp`), then in the herdr pane exit its shell, then close Ghostty by its pid. If a herdr server process you started is still there (`ps -axo pid,ppid,tty,comm`, a new `herdr` row against `snap` from before step 1), stop it by its pid. Log the rows.

**What to write** (no verdict words needed; firstmate judges): for each of `herdr` and `iterm2`, the env file and `-terminal.txt` (the `terminal:` line and the line after it, for `399` and `main`), pasted whole. Push `out/H399/` (every `-env.txt`, `-doctor.txt`, `-terminal.txt`, the stills) and `results.txt`.

**Expected at 399:** `herdr`: the `terminal:` line says herdr. `iterm2`: the `terminal:` line names `iterm2` alone (no `inside herdr`) with a picture route (not `text`), and the `HERDR_* ignored: the terminal answered XTVERSION itself` note shows in the two lines. At main, `iterm2` is expected to say `iterm2 inside herdr`.

## End

Grok % at the start, after each job and at the end. Close everything you opened, by pid. `git worktree remove --force` each `$G/b68/src/<sha8>`. Remove `$G/b68` only as B66's end section says. Last line: `B68 DONE`, with R419's count lines (`head hits n of 10`, `main hits n of 2`), H399's state (ran, or VOID and why; kitty VOID), and Grok's weekly %. Firstmate judges only the pushed files, never a summary.
