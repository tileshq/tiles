# ADR-239: A pull request's macOS leg runs on Intel and skips what macOS cannot see, and a run GitHub refused a runner is re-run

- Status: Accepted; amends [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md) (the job's runner and limit on a pull request), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md) (the plan's fourth output) and [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md) (a push to main runs the macOS job whatever the main gate finds); amended 2026-12-30 (below): on a pull request, a `mac-verdict` commit status set on the run's own head commit after a batch on an Apple-silicon Mac passed stands in for a macOS job GitHub refused a runner, and for nothing else, which amends [ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md); amended by [ADR-243](ADR-243-every-macos-job-but-the-intel-build-runs-on-apple-silicon-and-a-refused-one-is-re-run.md): the leg runs on `macos-15` for every event again, with a 75-minute limit; its path filter and re-runs stay; amended by [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md): the leg also skips on a draft pull request, and `checks passed` takes a skip on a pull request that is not a draft only from the plan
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

## Amendment, 2026-12-30: a Mac verdict stands in for a refused macOS job

Intel lowered the refusals but did not end them, and a pull request whose macOS job GitHub keeps turning away waits hours for a verdict, with three re-runs spent. On 30 December the maintainer decided that the Apple-silicon Macs the project runs CI's macOS steps on by hand, cloud Mac machines and a work MacBook, are legitimate Mac machines: when GitHub refuses a pull request's macOS runner, the required `checks passed` accepts a `mac-verdict` commit status in place of the refused GitHub macOS leg. There is no waiver and no automatic pass.

What the maintainer's side does before it sets the status, outside CI:

- It sets the status only after judging the logs the batch pushed back, never from an agent's summary of them.
- The batch checked out the pull request's exact head commit and checked it with `git rev-parse`.
- The machine is Apple silicon: a batch on x86_64 or under Rosetta is VOID. It ran clippy with warnings as errors and `cargo test --workspace` with `--no-fail-fast`. It does not run the macOS job's other steps, `tiles open window`, `Keychain refusals`, `installer` and `installer package`, whose window and Keychain tests are for a throwaway runner, not a personal Mac; those run only on GitHub's macOS job.
- The status's description names the machine, its arch and the batch id, as `<machine> arm64 batch <id>`.

What `checks passed` does (`scripts/ci-checks-passed.py`):

- A cancelled job passes only when all of these hold. It is a macOS job that GitHub refused a runner, as `scripts/ci-macos-rerun.py`'s test of a refusal tells it, which the gate loads: cancelled with no runner and no step, at least 14 minutes after it was queued. The run is a pull request's. Before it reads a status, the gate checks with `scripts/ci-macos-rerun.py`'s test of a run at its head that the run is still its open pull request's newest run: an open pull request from this repository's branch has the run's commit at its head, and no newer run of CI exists for that branch and event. The newest commit status with the context `mac-verdict` on the run's own head commit, as the API's record of the run gives it, is `success`. That status was set by a person's account: its creator's type is `User`, so neither a workflow's token (`github-actions[bot]`, which no run of CI may use to pass itself) nor any other GitHub App that can write statuses, nor a status with no creator, stands in. It was set no earlier than the run was created, by the `created_at` of the API's record of the run, which a re-run attempt keeps, so a status set after the refusal still stands in on the re-run of `checks passed`. Its description reads `<machine> arm64 batch <id>` and names no x86_64, Intel or Rosetta. A run or a status that names no `created_at` fails. Anything else, a status that cannot be read among them, fails the check, and the job's error says which condition failed; a status that stood in is named in a notice.
- A macOS job that ran is never replaced: one that failed, timed out, or was cancelled after a runner took it fails the check whatever status is set, and so does a cancel sooner than a refusal comes, a person's or a newer push's.
- A re-run that leaves out the refused job lists it again under the new attempt, with the new attempt's `created_at` and its first `completed_at`, so its own times no longer show the wait. For such a record the gate reads the earlier attempts and judges the record with the same name and `completed_at`, as seen on #434's run 52446258119.
- Any later push clears it: a status belongs to one commit, and a push makes a new head whose run reads that head's statuses alone. A status on any other commit is never read. A push back to an older commit, by a reset or a dropped rebase, does not revive a status set on it before: that status was set before the new run was created. Nor does a re-run of an older run's `checks passed` at that commit, whose `created_at` comes before the status: a newer run of the branch exists, so the older run reads no status.
- GitHub's macOS still runs first: the status is read only when the run's macOS job was queued and refused. A job the path filter skipped passes as before, and `macos-rerun.yml` re-runs a refusal as before.
- The first step's `needs` check reads `toJSON(needs)` and no longer fails on the macOS job's `cancelled`, which it leaves to the step above; any other job failed or cancelled, or the macOS job failed, still fails it.
- The job's token gains `statuses: read` and `pull-requests: read`, and nothing that writes.

Re-evaluation is a re-run of `checks passed` alone, once the status is set: `gh run rerun <run id> --job <checks passed job id in the newest attempt>`, on the pull request's newest run. A re-run of the failed jobs would queue the macOS job again. A run whose macOS job is still queued needs nothing: its `checks passed` reads the status when it runs. A `status` event trigger was not added: it would start a workflow with `actions: write` on every status of every commit, where one documented command does the same. After that one-job re-run, `macos-rerun.yml` leaves the run alone, since the carried record of the macOS job does not show a refusal by its own times.

Consequences:

- A pull request can merge with no GitHub macOS run at its head; its macOS verdict is the maintainer's Mac's, on Apple silicon, while main's push still runs GitHub's macOS job. For such a pull request the window, Keychain and installer checks run on macOS only on main's push.
- A person with write access to the repository can set the status, and the check trusts them as it trusts them to merge; an app installed with `statuses: write` cannot, since a status it sets names a `Bot` creator. The check cannot tell a person from a program that holds a person's token: judging the batch's logs is the person's step, not the code's. A fork's run has a read-only token, and a fork's pull request, whose branch is not this repository's, never passes this way.
- Tests: `CiChecksPassedMacVerdict` in `scripts/test_policy_scripts.py` replays #434's recorded run and checks a refusal with a `success` status, with none, with `failure`, `error` and `pending`, with the status on another commit or another context, set by a workflow, by another app (a `Bot` creator) or with no creator, set before the run was created (as after a push back to an older commit) or with no time, on a run with no `created_at`, on a run that is no longer its open pull request's newest run at its head (a newer run of the branch exists, the pull request's head moved on, or no pull request is open), set after the run was created but before a re-run attempt started (which passes), or with a description that is not `<machine> arm64 batch <id>`; a macOS job that ran and failed, timed out or was cancelled with a runner, with a `success` status; a run of another event; the first step's `needs` check; and the step as CI runs it.
