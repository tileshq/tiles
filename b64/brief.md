# GROK-B64: macOS arm64 lint+test legs + one native arm64 build of the clean nightly commit, Wed 30 Dec 2026

Repo https://github.com/tileshq/tiles. **One VM, whichever is free; one job after another.** Why: GitHub's free Apple-silicon pool refuses jobs; this is the owner's clean build. No terminal app, no window, no coding tool, no sign-in; never type a password. **Nothing here signs or publishes anything; no secret is used.**

| Job | Commit | What |
|---|---|---|
| `MAIN` | `898c44dd46f246aab259aa8c45341430562803d4` | main after #492 (the clean nightly) |
| `BUILD` | `898c44dd46f246aab259aa8c45341430562803d4` | native arm64 release build of that commit |

## Files (from `scratch/grok-b64-brief`)

| Path | sha256 |
|---|---|
| `b64/rig/legs.sh` | `c161b192481c9a712b08ea57a41ea0ed4f5bd6262a1f8a777c58354d80734cc4` |
| `b64/rig/build.sh` | `1166e307b3d3d8f360db1513f858ddf52265425ad008b139844679e5ffa50292` |
| `b64/rig/guard.sh` | `24f9b4d445e2136b2e71f0745733f5e81c14031cd3a5345d90993a770469b07e` |

Copy them to `$G/b64/rig/` (`G` = the VM user's real home) and check each sha256; a mismatch stops the batch. Copy `guard.sh` also to `$G/b64/guard.sh`, outside every result branch, never staged.

## Steps

0. **Usage and setup.** Log Grok's weekly usage % at the start (and at the end). If `cargo` is missing, install Rust user-local only: `export RUSTUP_HOME=$G/b64/rustup CARGO_HOME=$G/b64/cargo; curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path; . $CARGO_HOME/env`. Log `uname -m` (must be `arm64`), `sw_vers`, `cargo --version`, and `sysctl -n sysctl.proc_translated` (must be `0`). If the shell is under Rosetta, stop: the batch is VOID.
1. `G=$G bash $G/b64/rig/legs.sh MAIN 898c44dd46f246aab259aa8c45341430562803d4`. It writes `$G/b64/out/<job>/results.txt` and one log per step (clippy, tests, installer, package). Do not change the script; do not retry a failed step; a failure is a result.
2. `G=$G bash $G/b64/rig/build.sh 898c44dd46f246aab259aa8c45341430562803d4` → `$G/b64/out/BUILD/results.txt` (file, lipo, `--version`, Rosetta flag).
3. **Push each job's folder as soon as that job ends**, to its own branch `scratch/grok-b64-<job>`: a fresh orphan branch holding only `$G/b64/out/<job>/` (results.txt and logs; no binaries, no target folder). Before every push: `git add` everything; `$G/b64/guard.sh <clone> $G/b64/out/<job>-dropped.txt`; if the list is not empty, append its lines to `results.txt` (file names and pattern numbers only), `git add results.txt`, run the guard again; then commit and push. If the guard fails twice, do not push that branch; say so.
4. Last line of the batch log: `B64 DONE` with Grok's weekly %. Firstmate judges only the pushed files, never a summary.

## Guardrails

- `ps` only as `ps -axo pid,ppid,tty,comm`; never kill by pattern; stop only what you started, by pid.
- No recordings or video of any kind. Take ONE whole-screen still per job at its end (`screencapture -x $G/b64/out/<job>/end.png`), pushed with its results.
- Never type a password; a password prompt stops the batch (say so).
- Hard stop if Grok's weekly usage reaches 80 %: push what is done and stop.
- Delete `$G/b64/target*`, `$G/b64/ws` and `$G/b64/rustup`/`cargo` (if you made them) at the end.
