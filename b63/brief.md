# GROK-B63: macOS arm64 lint+test legs for 6 commits + one native arm64 build, Wed 30 Dec 2026

Repo https://github.com/tileshq/tiles. **One VM, whichever is free; one job after another, in the order below.** Why: GitHub's Apple-silicon runners refused every macOS job today. No terminal app, no window, no coding tool, no sign-in; never type a password. **Nothing here signs or publishes anything; no secret is used.**

| Job | Commit | What |
|---|---|---|
| `MAIN` | `3661ce66de84b90da821404b1cbd75caae5e277f` | main |
| `P492` | `aa8736f996c1f38a89e9776ecd48ef6d5aba5d7b` | PR 492 |
| `P491` | `16213b91526619ea88a3d2d60c92d16d5c9a9c33` | PR 491 |
| `P489` | `46201f3bb63d6a7ab57b45720fb3ce7dd54a87da` | PR 489 |
| `P488` | `2e7c357f641f040d3d9922970aca079444cc001e` | PR 488 |
| `P493` | `366ec104f22f6005692c98ca575e63b7c9c24093` | PR 493 |
| `BUILD` | `3661ce66de84b90da821404b1cbd75caae5e277f` | native arm64 release build of main |

## Files (from `scratch/grok-b63-brief`)

| Path | sha256 |
|---|---|
| `b63/rig/legs.sh` | `287689d9e3cd2abf4bae0686ac71a25d46ba3aa1516a3ce3130d14520fb6c857` |
| `b63/rig/build.sh` | `b4a305f867af5b733fe0cc7223bbbc518753cdd44d2c9c35d91e099720c17455` |
| `b63/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |

Copy them to `$G/b63/rig/` (`G` = the VM user's real home) and check each sha256; a mismatch stops the batch. Copy `guard.sh` also to `$G/b63/guard.sh`, outside every result branch, never staged.

## Steps

0. **Usage and setup.** Log Grok's weekly usage % at the start (and at the end). If `cargo` is missing, install Rust user-local only: `export RUSTUP_HOME=$G/b63/rustup CARGO_HOME=$G/b63/cargo; curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path; . $CARGO_HOME/env`. Log `uname -m` (must be `arm64`), `sw_vers`, `cargo --version`, and `sysctl -n sysctl.proc_translated` (must be `0`). If the shell is under Rosetta, stop: the batch is VOID.
1. For each job `MAIN P492 P491 P489 P488 P493` in that order: `G=$G bash $G/b63/rig/legs.sh <job> <commit>`. It writes `$G/b63/out/<job>/results.txt` and one log per step (clippy, tests, installer, package). Do not change the script; do not retry a failed step; a failure is a result.
2. `G=$G bash $G/b63/rig/build.sh 3661ce66de84b90da821404b1cbd75caae5e277f` → `$G/b63/out/BUILD/results.txt` (file, lipo, `--version`, Rosetta flag).
3. **Push each job's folder as soon as that job ends**, to its own branch `scratch/grok-b63-<job>`: a fresh orphan branch holding only `$G/b63/out/<job>/` (results.txt and logs; no binaries, no target folder). Before every push: `git add` everything; `$G/b63/guard.sh <clone> $G/b63/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only), `git add results.txt`, run the guard again; then commit and push. If the guard fails twice, do not push that branch; say so.
4. Last line of the batch log: `B63 DONE` with Grok's weekly %. Firstmate judges only the pushed files, never a summary.

## Guardrails

- `ps` only as `ps -axo pid,ppid,tty,comm`; never kill by pattern; stop only what you started, by pid.
- No recordings or video of any kind. Take ONE whole-screen still per job at its end (`screencapture -x $G/b63/out/<job>/end.png`), pushed with its results.
- Never type a password; a password prompt stops the batch (say so).
- Hard stop if Grok's weekly usage passes 90 %: push what is done and stop.
- Delete `$G/b63/target*`, `$G/b63/ws` and `$G/b63/rustup`/`cargo` (if you made them) at the end.
