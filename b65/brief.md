# GROK-B65: arm64 proof for two pull requests, Thu 31 Dec 2026

Repo https://github.com/tileshq/tiles. GitHub's free Apple-silicon pool refuses jobs, so these Apple-silicon results stand in. **One VM, or both if both are free (VM A: jobs 1-2; VM B: jobs 3-4); one job after another on each.** No terminal app, no window, no coding tool, no sign-in; never type a password. **Nothing here signs or publishes anything; no secret is used.**

| # | Job | Commit | What |
|---|---|---|---|
| 1 | `LOOP-HEAD` | `9276a4659b68414b15e10e358ff1ce0273dedab7` | PR 495 head: one test run 200 times |
| 2 | `LOOP-BASE` | `898c44dd46f246aab259aa8c45341430562803d4` | PR 495 base: the same 200 runs |
| 3 | `P495` | `9276a4659b68414b15e10e358ff1ce0273dedab7` | PR 495: CI's macOS lint and test leg |
| 4 | `P491` | `5e9807b49ccf6b0caefbee566cf9b089043775c7` | PR 491: CI's macOS lint and test leg |

## Files (from `scratch/grok-b65-brief`)

| Path | sha256 |
|---|---|
| `b65/rig/loop.sh` | `a76e8c9610bed34255cd9f54d56beaa9eb33bbd8c2a7fda4031609b11cf16c4d` |
| `b65/rig/macleg.sh` | `6dd59b666f29ff734780cb9cf49331ce95c53e3422fd6d1e1554d352bd978d10` |
| `b65/rig/jobs.txt` | `4c616e336539b2e2f8d9e59fcb405d3af7b1fd965845215c4d8b3621cd637750` |
| `b65/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |

Copy them to `$G/b65/rig/` (`G` = the VM user's real home) and check each sha256; a mismatch stops the batch. Copy `guard.sh` also to `$G/b65/guard.sh`, outside every result branch, never staged.

## Steps

0. **Usage and setup.** Log Grok's weekly usage % at the start (and at the end). If `cargo` is missing, install Rust user-local only: `export RUSTUP_HOME=$G/b65/rustup CARGO_HOME=$G/b65/cargo; curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path; . $CARGO_HOME/env`. Log `uname -m` (must be `arm64`), `sw_vers`, `cargo --version`, and `sysctl -n sysctl.proc_translated` (must be `0`). Under Rosetta, stop: the batch is VOID.
1. `G=$G bash $G/b65/rig/loop.sh HEAD 9276a4659b68414b15e10e358ff1ce0273dedab7 200` → `$G/b65/out/LOOP-HEAD/`.
2. `G=$G bash $G/b65/rig/loop.sh BASE 898c44dd46f246aab259aa8c45341430562803d4 200` → `$G/b65/out/LOOP-BASE/`.
3+4. `MACLEG_HOME=$G/b65 MACLEG_BATCH=b65 bash $G/b65/rig/macleg.sh -f $G/b65/rig/jobs.txt` → `$G/b65/out/b65/<job>/` and `$G/b65/out/b65/summary.txt`. (If two VMs: VM B runs only this step.)
   Do not change any script; do not retry a failed step or run; a failure is a result. Do not stop the 200 runs early.
5. **Push each job's folder as soon as that job ends**, to its own branch `scratch/grok-b65-<job>` (`LOOP-HEAD`, `LOOP-BASE`, and for step 3+4 one branch `scratch/grok-b65-LEGS` holding `out/b65/`): a fresh orphan branch holding only that folder (results.txt, logs, summary; no binaries, no target folder, no build.json). Before every push: `git add` everything; `$G/b65/guard.sh <clone> $G/b65/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only), `git add results.txt`, run the guard again; then commit and push. If the guard fails twice, do not push that branch; say so.
6. Last line of the batch log: `B65 DONE` with Grok's weekly %. Firstmate judges only the pushed files, never a summary.

## Guardrails

- `ps` only as `ps -axo pid,ppid,tty,comm`; never kill by pattern; stop only what you started, by pid.
- No recordings or video. One whole-screen still per job at its end (`screencapture -x <job folder>/end.png`), pushed with its results.
- Never type a password; a password prompt stops the batch (say so).
- Hard stop if Grok's weekly usage reaches 80 %: push what is done and stop.
- Delete `$G/b65/target*`, `$G/b65/ws`, `$G/macleg` scratch and `$G/b65/rustup`/`cargo` (if you made them) at the end.
