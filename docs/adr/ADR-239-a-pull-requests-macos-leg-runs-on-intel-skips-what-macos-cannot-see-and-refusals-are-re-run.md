# ADR-239: A pull request's macOS leg runs on Intel and skips what macOS cannot see, and a run GitHub refused a runner is re-run

- Status: Accepted; amends [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md) (the job's runner and limit on a pull request), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md) (the plan's fourth output) and [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md) (a push to main runs the macOS job whatever the main gate finds); amended by [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md): the leg also skips on a draft pull request, and `checks passed` takes a skip on a pull request that is not a draft only from the plan
- Date: 2026-12-30
- Decision: On a pull request, `lint and test (macOS)` runs on `macos-15-intel` and skips when no changed file can build or test differently on macOS, while a push to main, the daily run and a run by hand keep `macos-15`; a new workflow re-runs a CI macOS job GitHub cancelled for want of a runner, on a run still at its branch's head, up to three times a run, 20 minutes apart

## Context

From 23 to 29 December 2026 GitHub turned away 43% of the decided requests for its free Apple-silicon runners (`macos-15`: 527 of 1,216) and 5% of those for Intel (`macos-15-intel`: 9 of 172), in the same organization and week. A refused job waits at least 15 minutes (median 22, at most 156), is cancelled with "The job was not acquired by Runner of type hosted even after multiple attempts", and its record shows `runner_id` 0 and no step. The organization's own limit of five macOS jobs at once was reached 6% of the time, and 90% of refusals came with room under it, so the shortage is in GitHub's pool, not ours.

A refused `lint and test (macOS)` turns `checks passed` red ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)) until it is re-run. 30% of CI's macOS test-job requests that week were re-runs, made by hand under one rule: a job cancelled with no runner and no step, up to three times per pull request head, at least 20 minutes apart. Only 90 of 188 pushes to main got a macOS verdict.

The leg on a pull request catches real macOS-only bugs (a pane close route that read 900 bytes on macOS alone, a pseudo-terminal hang in `Pane::finish`), so it stays. Most of them sit in code that names macOS: `tiles-cli` and `tiles-omni` hold the Keychain, window, display and update code; `tiles-engine`'s font fallback and `worst-case-macos/` baselines; tests in `tiles-mcp` with a `target_os` cfg. A change to another crate builds and tests the same on both systems.

The nightly bar ([ADR-229](ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md)) reads the macOS verdict of main, on Apple silicon, the machine most users run.

All three moves below cost nothing: the repository is public, so GitHub's standard runners are free.

## Decision

### Intel on a pull request

- `rust-macos` runs on `${{ github.event_name == 'pull_request' && 'macos-15-intel' || 'macos-15' }}`. A pull request gets Intel; a push to main, the daily run and a dispatch keep Apple silicon. The steps are the same on both.
- Its limit is 90 minutes on a pull request and stays 75 elsewhere. The release dry run's Intel build with the tests took 38 minutes at the median and 70 at p90, against about 32 for the CI job on Apple silicon, and the Intel job starts with no cache: main saves its `test` cache from Apple silicon, whose key holds the host triple.
- A push to main runs the job even when the main gate ([ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)) would skip the other heavy jobs, since the pull request's run was on Intel and main's verdict is Apple silicon's. So the gate no longer reads the pull request's macOS job: one the path filter skipped still lets main skip the other heavy jobs, as long as the pull request's run concluded `success`.

### A path filter on a pull request

`scripts/ci-plan.py` writes a fourth output, `skip-macos`, and the job skips when it is `true`:

- It is `true` on a pull request when the diff lists files and none of them reaches macOS, and whenever `skip-build` is `true`. On any other event it is `false` unless `skip-build` is `true`. A plan that fails writes nothing, and the job runs.
- A file reaches macOS unless it is docs text (as ADR-064 counts it). It does when it is under `crates/tiles-cli/`, `crates/tiles-omni/`, `adapters/` (which `tiles-cli` embeds), `fixtures/`, `scripts/` (the installer and package tests and their inputs among them), `.github/` or `.cargo/`; when it is `docs/install.md` (the installer test reads it), `rust-toolchain.toml`, `rust-toolchain` or `deny.toml`; when its name is `Cargo.toml`, `Cargo.lock` or `build.rs` anywhere in the tree; and when its path or its text, before or after the pull request, holds `macos`, `darwin`, `apple`, `target_os`, `target_vendor` or `consts::OS`, in any case. A file git cannot show reaches macOS.
- A skipped job passes `checks passed`, as every skipped job does; when it runs, `checks passed` still waits for it and reads it from the API.

Over the 245 pull requests merged from 16 to 29 December, 7 changed docs text alone; of the other 238 the filter would have skipped the macOS leg on 60.

### Re-running a refusal

`.github/workflows/macos-rerun.yml` runs `scripts/ci-macos-rerun.py` every 10 minutes, and on a dispatch, over CI's runs of the last 24 hours that finished without passing. It re-runs a run's failed jobs only when all of these hold:

- The run comes from a branch of this repository, not a fork, concluded `failure`, and is on its first, second or third attempt, so it is re-run at most three times. A person's cancel, or a newer push's through the concurrency group, cancels the whole run, which then concludes `cancelled` and is left alone; a refusal leaves the run concluding `failure` through `checks passed`.
- A macOS job of its newest attempt was refused: cancelled with no runner (`runner_id` 0) and no step, at least 14 minutes after it was queued. A cancel with a runner is a timeout, and a sooner cancel is a newer push's or a person's.
- No other job failed or was cancelled, but `checks passed`, which only reads the others, and the advisory `time budget` and `bench`, which `checks passed` ignores too. So "re-run failed jobs" re-runs the refused job, the jobs waiting for it and a failed advisory job, and never a real failure.
- The run is still its branch's head: its commit is the head of an open pull request (or the tip of its branch, for a push, the daily run or a dispatch), and no newer CI run exists for that branch and event.
- A run re-run before has its newest attempt at least 20 minutes old. Younger ones are left to the next sweep.

The workflow starts on a schedule, not on a run's completion (`workflow_run`), and checks out main's script alone, so no pull request's event starts it and no pull request's code runs in it; its token holds `contents: read` and `actions: write` and no secret. It waits for `PUBLIC` ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)), one sweep runs at a time, and any API error leaves the run alone and the job green.

## Consequences

- About 5% of pull request macOS requests should be refused, not 43%, and a refusal is re-run without a person. Pull requests no longer test on Apple silicon before they merge; a fault on Apple silicon alone shows on main's push or the daily run, where the nightly bar reads it.
- A pull request's macOS leg takes about twice as long. Longer jobs make the limit of five macOS jobs at once more likely to bind.
- GitHub's Intel macOS images are due to end in 2027; this record's first move ends with them.
- A macOS-only fault in a file the filter passes, one that names no platform and sits outside the listed folders, reaches main untested on macOS and is caught there.
- A pull request that changes a public item in another crate can break macOS-only code in `tiles-cli` or `tiles-omni` that it does not touch; the leg skips, and main's Apple-silicon run is where it shows.
- The re-run counts every attempt, a re-run by hand included, toward its three. A refused run with another job failed is left for a person.
- A schedule runs the workflow file on main, so the re-runs start once this record's change is merged. A refusal waits up to 10 minutes, and as long again as GitHub delays a scheduled run, before its re-run.
- Tests: `CiPlan` in `scripts/test_policy_scripts.py` checks each kind of file the filter runs or skips, the content check, and that only a pull request skips; `CiMacosRerun` checks each condition above against recorded job shapes; `CiMainGate` checks that a skipped macOS job on the pull request still lets main skip; `CiWorkflow` checks the job's runner, limit and condition per event, and the re-run workflow's triggers, token and checkout.
