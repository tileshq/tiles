# GROK-B67: CI's macOS leg for #507, and #419's held screen recorded byte for byte, Thu 31 Dec 2026

Repo https://github.com/tileshq/tiles. **Two VMs if both are free: VM B runs LEGS (no window), VM A runs R419 (windows).** One VM only: LEGS first, then R419. No sign-in to any coding tool or app; OpenCode runs only on this batch's scripted model; never type a password. **Nothing here signs or publishes anything; no secret is used.** This brief and its rig files come from branch `scratch/grok-b67-brief` at the commit named in the message; read them from that commit only and check every sha256 below. **Stills only:** never a recording or video of any sort.

| Job | VM | Branch | What it checks | Build | Terminal |
|---|---|---|---|---|---|
| `LEGS` | B | `scratch/grok-b67-LEGS` | CI's macOS lint and test leg (`macleg.sh`) for https://github.com/tileshq/tiles/pull/507 at `1f679c8db4b445b6747c919b64eff7abd89f1012`: GitHub's own macOS job was cancelled twice for lack of a runner, so this leg stands in for it | macleg's own | none |
| `R419` | A | `scratch/grok-b67-R419` | https://github.com/tileshq/tiles/pull/419 at `21de0a530699a81192943e101697914929ab8f60`: B66R's R419 again, now with Tiles' own byte record (`TILES_COMPOSE_RECORD`) and a burst of stills 0.1 s apart after the second narrowing. **Evidence only: no PASS or FAIL.** Contrast: main at `e80a7868c2256273f5dad2c58749d25fc9b4d86e` | 419 and main release builds | Ghostty |

## Shared sections: B66's brief

Everything not written here is as in `b66/brief.md` at commit `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9` of `scratch/grok-b66-brief` (sha256 `89f77c1a844f33af28bb8335c9ffc61a5ff11bad0a489d3e2f40d4617971dded`; check it): its "Step 0", "Mandatory: ps and the push guard", "Guardrails", "Allowed clicks", "Build", "Row scripts", "The scripted model", "Opening a Ghostty window", "Job LEGS" and "Push auth, results and the end" sections, and its "Job R419" section as changed below. **Use this batch's rig, not B66's:** every `$G/b66` path in those sections becomes `$G/b67` (rig `$G/b67/rig/`, guard `$G/b67/guard.sh`, out `$G/b67/out/<job>`), every `b66`/`B66` name becomes `b67`/`B67`, and the last line is `B67 DONE`. The jobs there that this batch does not name (T500, PG, MCPLIFE) are not run.

## Files (from `scratch/grok-b67-brief`)

| Path | sha256 |
|---|---|
| `b67/rig/b51.sh` | `a14f5d7e0a03aa29572239a19cf988dc8c963db7a745f73d3c5c30458fdddf18` |
| `b67/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |
| `b67/rig/intents/weekly.json` | `0ff26b12d5cdb1066c119c615c62dfb7347ca9b4a25602a7c94da4cf3dd157d9` |
| `b67/rig/jobs.txt` | `91ce52b1d6de3eac49c8d5b2f3f0116c9089e2fac97893477843baa71aa9587f` |
| `b67/rig/macleg.sh` | `ca3e64099518fefc0ef5a71de9a075e640b1881b6fa0e3a8b9bacdb2fc46bd52` |
| `b67/rig/model.py` | `4a73360877a2ca139e4d83acc0ede715f710d6c740783f873f39f124f4533eb3` |
| `b67/rig/rc1.sh` | `d25f68cbe4de98b5b9de9195d5c8bf66765a09759e28f218b87e99b132303606` |
| `b67/rig/slowmodel.py` | `b45a8227023be2207b316e44f87156d150eef2ff49c1c2f06ae98a7e32b22ba2` |
| `b67/rig/slowstart.sh` | `33ea7a2605ca6223e52abe8191d1b8635ed7737ce171b8d1bc5d41f9ecfab2a1` |

Copy `b67/rig/` to `$G/b67/rig/`, keeping `intents/`, and check every sha256; a mismatch stops the batch. Copy `guard.sh` also to `$G/b67/guard.sh`, outside every result branch, never staged. `slowstart.sh` is B66R's (it starts the scripted model in a session of its own with perl `setsid`).

## Step 0 changes

- **Grok %:** log the weekly % at the start, after each job and at the end. **At 80% or more at the start, run only LEGS** and write `NOT RUN: Grok budget` for R419. Hard stop at 80% mid-batch as B66 says.
- **Heads:** log `git ls-remote https://github.com/tileshq/tiles.git refs/heads/main refs/pull/507/head refs/pull/419/head`. R419 builds the pinned shas even if a head has moved (log the new sha next to the pinned one). LEGS: see its job.
- Do not delete `scratch/grok-b26-*` through `scratch/grok-b66r-*`.

## Job LEGS (VM B): CI's macOS lint and test leg for #507

```
MACLEG_HOME=$G/b67 MACLEG_BATCH=b67 MACLEG_MACHINE=grok-vm-b bash $G/b67/rig/macleg.sh -f $G/b67/rig/jobs.txt
```
`jobs.txt` has one line: `507 1f679c8db4b445b6747c919b64eff7abd89f1012`. Output: `$G/b67/out/b67/<job>/` and `$G/b67/out/b67/summary.txt`. Run it from your own terminal shell. Do not change any script; do not retry a failed step; a failure is a result. macleg.sh sets `TILES_BUILT` for `scripts/test_install.sh` itself. If the job comes out `VOID` only because **its PR head moved** (`PR 507 head moved to <sha>` in its `results.txt`), run it once more at the new head, `bash $G/b67/rig/macleg.sh 507 <new sha>` (same env, `MACLEG_BATCH=b67r`), and say so. Push `out/b67/` (and `out/b67r/`) with every `results.txt`, `summary.txt` and step log; no target folder. One whole-screen still at the end (`screencapture -x $G/b67/out/b67/end.png`). In the job's `results.txt`, paste `summary.txt` and the test totals line(s) and every failing test's name.

## Job R419 (VM A): the held screen after narrowing, recorded (#419)

**Why again:** in B66R's R419 (`TILES_COMPOSE_EARLY=0`), 1 of 3 head tries (h2) showed, for about a third of a second after the narrowing to 80, the reply right above OpenCode's input box in the old wrap, cut at the right edge, with lines that mix old and new text. Linux replays could not bring it back, and the trace files hold no bytes. This run brings back the bytes Tiles saw and drew (`rec.log`) and a dense set of stills over that third of a second, for a lane that will look for the cause. **It is evidence, not a verdict: write what is drawn, no PASS or FAIL.**

B66's "Job R419", with every B66R change and these:

1. **Every R419 row script** adds these lines just before `export TILES_TRACE=…`:
   ```
   export TILES_COMPOSE_EARLY=0
   [ -e $W/rec.log ] && { echo "VOID row: rec.log already there"; exit 3; }
   export TILES_COMPOSE_RECORD=$W/rec.log
   ```
   Its `-env.txt` must show `TILES_COMPOSE_EARLY=0` and `TILES_COMPOSE_RECORD=…/rec.log` (else that try is VOID (rig)). Every try is a fresh `<run>` and so a fresh `$W`; never reuse or delete a `$W`.
2. **The block is 21 rows** on Ghostty: wait for `rows` ≥ 21 at the end of step 3. **A try counts** when its trace has `hold: resized` and its `held-100` still was taken with fewer than 21 rows typed. If a try's trace has no `hold:` line at all, log the trace's every line and the env file; after 2 such tries the job is VOID (rig).
3. **Before every prompt,** check the model answers: `curl -s -m 3 http://127.0.0.1:$(cat $RD/port)/v1/models` must print `{"models": []`…; if not, that try is VOID (rig): close it and run it once more from its first step.
4. **Step 3 changes** (the narrowing timing is B66's; only the stills after the narrowing to 80 change). Define once in the driver shell, after `rc1.sh`:
   ```
   burst(){ local id i t; id=$(winof "$2"); [ -n "$id" ] && [ "$id" != 0 ] || { log "burst $1: no window id"; return 1; }
     : > "$O/$1-burst.txt"; for i in 01 02 03 04 05 06 07 08 09 10 11 12 13 14 15; do t=$(now)
       screencapture -x -o -l "$id" "$O/$1-b$i.png" & echo "$1-b$i $(echo "$t - $3" | bc) rows $(rows $RD)" >> "$O/$1-burst.txt"; sleep 0.1; done
     wait; log "burst $1: 15 stills, window $id"; }
   ```
   Then step 3 is:
   ```
   ty "chart weekly as bars"
   for i in $(seq 1800); do [ -s $RD/block-start ] && break; sleep 0.05; done
   t0=$(cat $RD/block-start); log "block starts at $t0 (waited $((i/20)) s)"
   sleep 0.6; log "narrow to 100 at +$(echo "$(now) - $t0" | bc) rows typed $(rows $RD)"; place $P 804 699
   still <run>-3-held-100 $P; log "held-100 still at +$(echo "$(now) - $t0" | bc) rows $(rows $RD)"
   sleep 0.3; t80=$(now); log "narrow to 80 at +$(echo "$t80 - $t0" | bc) rows $(rows $RD)"; place $P 644 699
   t80b=$(now); log "narrow to 80 placed at +$(echo "$t80b - $t0" | bc)"
   burst <run>-4 $P $t80
   still <run>-5-held-80b $P; log "held-80b still at +$(echo "$(now) - $t0" | bc) rows $(rows $RD)"
   for i in $(seq 60); do [ "$(rows $RD)" -ge 21 ] && break; sleep 0.5; done; sleep 5
   still <run>-6-final $P
   grep -n -E 'hold:|whole:|drawn in its block|settled' $O/<run>-trace.txt
   ```
   `<run>-burst.txt` gives each burst still's start in seconds after `t80` (just before the narrowing to 80 was asked). No `block-start` in 90 s: the try is VOID (model).
5. **After `/exit`** (step 4): `ls -l $W/rec.log; head -c 10 $W/rec.log` (must start `TILESLOG 1`); copy it to `$O/<run>-rec.log`, and the run's `model` folder to `$O/<run>-model/`. A try with no `rec.log` or an empty one: say so, it still counts for the stills.
6. **Tries:** head (`R419-h<n>`, bin `419`): **5 counted tries** (at most 7), all of them, not stopping at 3. Main (`R419-m<n>`, bin `main`, built at `e80a7868c2256273f5dad2c58749d25fc9b4d86e`, the newest main): **2 counted tries** (at most 4), after the head's. Build `419` and `main` as B66's Build section does with these two shas (no `500` build).
7. **What to write per counted try** (no verdict): for `-3-held-100`, every burst still `-4-b01`…`-4-b15`, `-5-held-80b` and `-6-final`, the top three text lines above OpenCode's input box as drawn, and whether any line is cut at the window's right edge, longer than the window, or mixes text from two wraps (as B66R h2 showed: `in thand climbs…`). Then name the first and last burst still that shows such a line, with its offset from `<run>-burst.txt`, or write `none`. Also paste the trace's `hold:`/`whole:` lines and the `narrow`/`placed`/`burst` log lines.
8. **Push** (`scratch/grok-b67-R419`, through the guard as B66 says): for every try, its stills, `-burst.txt`, `-trace.txt`, `-env.txt`, `-doctor.txt`, `-size.txt`, `-rec.log`, `-model/`; plus `log.txt`, `prompts.txt` and `results.txt`. `rec.log` holds NUL bytes, so the guard (text files only) passes it as it is; do not compress or change it. If the branch is over 90 MB, push the stills of tries with no cut or mixed line as every other burst still only, and say so.

## End

Grok % at the start, after each job and at the end. Close everything you opened, by pid. `git worktree remove --force` each `$G/b67/src/<sha8>`. Remove `$G/b67` only as B66's end section says. Last line: `B67 DONE`, with each VM, LEGS' verdict line and test totals, R419's count of tries with a cut or mixed line (head n of 5, main n of 2), and Grok's weekly %. Firstmate judges only the pushed files, never a summary.
