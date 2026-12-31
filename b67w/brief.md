# GROK-B67W: CI's "tiles open window" step for #507, VM A, Thu 31 Dec 2026

Repo https://github.com/tileshq/tiles. **VM A only** (it has a screen). One short job, `WIN`, branch `scratch/grok-b67w-WIN`. B67's LEGS ran CI's macOS leg for https://github.com/tileshq/tiles/pull/507 at `1f679c8db4b445b6747c919b64eff7abd89f1012`, and every step that can run without a screen passed. This job runs the one step that needs a screen, exactly as CI's job "lint and test (macOS)" runs it (ci.yml lines 253-262 at that sha). **No full leg, no other test.** No sign-in, no secret, nothing signed or published. Stills only, no video.

The rules not written here are as in `b66/brief.md` at commit `a06e8579cf8618ce3f3c14f5c54d7b41f27e48d9` of `scratch/grok-b66-brief` (sha256 `89f77c1a844f33af28bb8335c9ffc61a5ff11bad0a489d3e2f40d4617971dded`). Use its "Mandatory: ps and the push guard", "Allowed clicks" and "Push auth, results and the end" sections, with `$G/b67w` in place of `$G/b66`. The guard is `b67/rig/guard.sh` at commit `61bd95d893017f2262b459269b0f7e82f5fde2ec` of `scratch/grok-b67-brief` (sha256 `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e`). Copy it to `$G/b67w/guard.sh`, check its sha256, and never stage it.

## Step 0

- Log the Grok weekly %. At 80% or more, write `NOT RUN: Grok budget` and stop.
- Log `uname -m` (must be `arm64`), `sw_vers`, `sysctl -n sysctl.proc_translated` (must be `0`) and `cargo --version`. If cargo is missing, install it as B66's Step 0 says, with `$G/b67w`.
- Log `git ls-remote https://github.com/tileshq/tiles.git refs/pull/507/head`. If it is not `1f679c8db4b445b6747c919b64eff7abd89f1012`, run at the new head and write `PR head moved to <sha>` in `results.txt`.

## Job WIN

```
mkdir -p $G/b67w/out/WIN; O=$G/b67w/out/WIN; H=1f679c8db4b445b6747c919b64eff7abd89f1012
git clone https://github.com/tileshq/tiles.git $G/b67w/repo; cd $G/b67w/repo
git fetch origin "+refs/pull/507/head:refs/remotes/origin/pr/507"; git checkout --detach $H; git rev-parse HEAD | tee $O/rev.txt
env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b67w/target cargo test --workspace --locked --test open --no-run > $O/build.log 2>&1; echo "build exit $?" | tee -a $O/build.log
( for i in $(seq -w 1 40); do screencapture -x $O/WIN-$i.png; sleep 1; [ -e $O/done ] && break; done ) &
SP=$!
env -u TILES_DESIGN_PACK CARGO_TARGET_DIR=$G/b67w/target TILES_WINDOW_TEST=on-a-throwaway-runner PROPTEST_CASES=256 PROPTEST_RNG_SEED=20261214 \
  cargo test --workspace --locked --test open -- --ignored --exact the_real_window_saves_the_card_when_its_download_button_is_pressed --nocapture 2>&1 | tee $O/window.txt
echo "test exit ${PIPESTATUS[0]}" | tee -a $O/window.txt; touch $O/done; wait $SP
grep -q "test result: ok. 1 passed" $O/window.txt && echo "CI check: ok. 1 passed" || echo "CI check: NOT ok"
```

- Run it from the VM's own terminal shell, in the logged-in screen session, once, with no retry. The test makes its own throwaway HOME. The window presses its own Download button. **Click nothing in it.**
- A dialog under "Allowed clicks" is handled as that section says, and you log it. Any other dialog, or an Automation, Accessibility or Screen Recording ask: take a still, click nothing, and the job is VOID. Write the dialog's full text.
- If the build fails, the job is NOT RUN. Paste the last 30 lines of `build.log`.
- **PASS:** `window.txt` has `test the_real_window_saves_the_card_when_its_download_button_is_pressed ... ok` and `test result: ok. 1 passed; 0 failed`, plus the line `the window was up after <t>`. Name one still in which the Tiles window is up and say what it shows.
- **FAIL:** any panic or `FAILED`. Paste the panic text.

**Push** `out/WIN` through the guard (rev.txt, build.log, window.txt, every still, results.txt) on `scratch/grok-b67w-WIN`. Never push target or repo. `results.txt` holds Step 0's lines, `rev.txt`, the test's lines, the verdict, any dialog seen, `gh auth status` (the `Logged in` line only), the guard result and the Grok % at the start and end. End: `rm -rf $G/b67w` only after the branch is pushed and `git ls-remote` lists it. Last line: `B67W DONE <verdict> 1 passed|failed`.
