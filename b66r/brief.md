# GROK-B66R: #419's held screen again (cards held to their last row), #500's Arabic-label row, Page Up/Down in Warp, VM A

Repo https://github.com/tileshq/tiles. **VM A only**, after it has finished GROK-B66. It runs GROK-B66's job R419 again with one rig change, then a short Terminal job (T500R) for #500, then B66's PG in Warp only (PGW). Everything not named here is as in `b66/brief.md` at commit `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9` of `scratch/grok-b66-brief` (sha256 `89f77c1a844f33af28bb8335c9ffc61a5ff11bad0a489d3e2f40d4617971dded`): its "Step 0", "Mandatory: ps and the push guard", "Guardrails", "Allowed clicks", "Build", "Row scripts", "The scripted model", "Opening a Ghostty window", "Job R419", "Job T500", "Job PG" and "Push auth, results and the end" sections. Read them there, and check that file's sha256 and the sha256 of each rig file in its table, as B66 did.

**Why again (B66 R419 was VOID, brief error):** since #483 Tiles shows a chart's card whole as soon as its tool returns, ahead of its block, so the block is never held while it is typed, and no narrowing met a hold: none of B66's 9 tries wrote `hold: resized` (B66 still R419-h1-3-held-100: the card already whole with 3 rows typed). #419's change is in the hold that `TILES_COMPOSE_EARLY=0` keeps (a block held to its last row, as before #483), and #419's own tests run that way.

**Rig files of this batch** (table at the end): copy B66's `b66/rig/` from commit `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9` of `scratch/grok-b66-brief` (checked against B66's table) to `$G/b66r/rig/`, then put this batch's `b66r/rig/slowstart.sh` over B66's `slowstart.sh` and add `b66r/rig/intents/arlabels.json`; check both against this brief's table. The new `slowstart.sh` starts the scripted model in a session of its own (perl `setsid`), so it outlives the command that started it: in B66's PG the model died before Warp's prompts (`ECONNREFUSED`). **Before every prompt to a scripted-model run,** check that the model answers: `curl -s -m 3 http://127.0.0.1:$(cat <model folder>/port)/v1/models` must print `{"models": []`…; if it does not, that run is VOID (rig): close it, and run it once more from its first step.

## Changes from B66's job R419

1. **Every R419 row script** adds this line just before `export TILES_TRACE=…`:
   `export TILES_COMPOSE_EARLY=0`
   and its `-env.txt` must show `TILES_COMPOSE_EARLY=0` (else that try is VOID (rig)).
2. **Names:** batch folder `$G/b66r` (every `$G/b66` path in the R419 section and the sections it uses becomes `$G/b66r`, the rig copied to `$G/b66r/rig/`), branch `scratch/grok-b66r-R419`, last line `B66R DONE`. Build `419` (`21de0a530699a81192943e101697914929ab8f60`), `500` (`9bb03a27c2fafa9a8c8b488e3897abc086a318e8`) and `main` (`59ce6387026d16e66f37c6cce3dfc913e65c4db7`) as B66's Build section does; if `$G/b66/bin/<name>/tiles` are still on the VM with the sha256 B66 logged (419 `d8829c36…5d645`, 500 `031808aa…35494`, main `83fcd3e2…abd2`), copy them instead of building, and say so.
3. **The block is 21 rows** on Ghostty (B66), not 15: wait for `rows` ≥ 21 at the end of step 3, and **a try counts** when its trace has `hold: resized` and its `held-100` still was taken with fewer than 21 rows typed.
4. **Expected now:** the card does **not** show while the block is typed (the block's rows stand as held text or blank under the hold), `hold: resized` is in the trace after the narrowing, and the card enters whole after the last row (`whole:` line after the `hold:` lines). If a try's trace again has no `hold:` line at all, log the trace's every line and the env file, and the job is VOID (rig) after 2 such tries (do not run all 5).
5. Head: tries until 3 count (at most 5); main: 2 counted (at most 4), after the head's. PASS, FAIL and the main contrast exactly as B66's R419 says: the head's held stills show OpenCode's new wrap above its input box (no line from the 140-column wrap, none cut at the right edge), the card whole at the end; on main the old wrap is expected to stay in the held stills.

## Job T500R (after R419): #500's Arabic-label chart in Apple Terminal

B66's T500 is judged (PASS). Its optional Arabic row was not what was asked: B66's `arabic.json` had an Arabic **title**, and a title the text card cannot write takes the text route by #500's design (no block). The asked row is a chart with a Latin title and Arabic **labels**. This job uses B66's "Job T500" section with these changes: bin `500` (built or copied as in change 2), folder `$G/b66r`, branch `scratch/grok-b66r-T500`, the rig file `b66r/rig/intents/arlabels.json` (sha256 in the table below) copied into `$G/b66r/rig/intents/`.
1. B66 T500 step 1 (doctor) once; then only step 3, with prompt `chart arlabels please` (scripted model, pace 0.05) in place of `chart arabic please`, stills `T500R-…`. Wait for `whole:` in the trace (60 s), then 5 s, then the whole still and the screen copy. If the copy comes back 0 bytes, wait 2 s and copy once more (B66's first copies were empty), and log both sizes.
2. **PASS:** the card is exactly one row, `▍ Sales by city · in the Tiles window beside this terminal`, with no `?` in it and no row of values under it; the trace has `whole:` and `window: opened with <id>`; the Tiles window shows the three bars with Arabic city names; the scripted reply's text follows under the card row. **FAIL:** a `?` in the row, value rows, `PNG:`, no window, or more than one row. Name the still.

## Job PGW (last): Page Up / Page Down in Warp, main

B66's "Job PG", **Warp only** (Rex passed in B66), bin `main` (built or copied as in change 2), folder `$G/b66r`, branch `scratch/grok-b66r-PGW`, stills `PGW-warp-…`. The model check above before `chart weekly as bars` and before `chart churn as bars`. PASS and FAIL as B66's PG says. Leave Warp's leftover windows from before this batch alone, as B66 did.

## This batch's rig files (from `scratch/grok-b66r-brief`)

| Path | sha256 |
|---|---|
| `b66r/rig/intents/arlabels.json` | `d359411fb34b32bc39c2e8bbc8955c9f778755d82f61a8e97bb96899e2cd1a8a` |
| `b66r/rig/slowstart.sh` | `33ea7a2605ca6223e52abe8191d1b8635ed7737ce171b8d1bc5d41f9ecfab2a1` |

Grok % at the start and end; hard stop at 80 %. No sign-in, no secrets, nothing signed or published, stills only.
