# ADR-191: A draft pull request runs Linux alone, and a ready one cannot pass without macOS

- Status: Accepted; amends [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)'s plan, [ADR-101](ADR-101-one-required-check-and-a-private-phase.md)'s private phase, [ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)'s required check and [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md)'s macOS job
- Date: 2026-12-24
- Decision: On a draft pull request CI runs every job but `lint and test (macOS)`; marking the pull request ready starts a run with every job; `checks passed` fails on a pull request that is not a draft, and in the merge queue, unless that job ran and passed, whatever skipped it, but for the plan's skip of every build job for docs text alone

## Context

The macOS rust gate ([ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md)) is CI's longest job, about half an hour, and waits for one of GitHub's hosted macOS runners, which were scarce on 22 to 24 December 2026. Branches that are still being worked on are pushed many times. Each push starts a run with a macOS job, and the push after it cancels that run (the workflow's `concurrency` group). In the 57 pull request runs from 23 December 12:01Z to 24 December 00:17Z, 39 of the 100 macOS jobs were cancelled: 27 never got a runner, 11 were cancelled by a newer push to the same pull request, and 1 ran out of time. A macOS job for a push that is not yet meant to merge waits in the same queue as the jobs of pull requests that are.

The owner's rule for CI stands: macOS checks stay mandatory on pull requests and in the merge queue, with no move to main alone or to a nightly run, and nothing is given up in quality, speed, performance or security.

A pull request that is still a draft cannot be merged. Its macOS result is not needed until it is ready.

## Decision

- **Draft: Linux alone.** The `plan` job reads the event's draft state (`github.event.pull_request.draft`) and action, and writes `skip-macos=true` only when the event is `pull_request`, its draft state is the literal `true`, and the action is not `ready_for_review` (`skips_macos` in `scripts/ci-plan.py`). `lint and test (macOS)` skips on that output. Every Linux job runs on a draft as on any pull request.
- **Ready: the full suite.** The workflow's `pull_request` types add `ready_for_review`, so marking a pull request ready starts a run with every job, macOS included. A pull request opened as ready, not as a draft, runs macOS on every push, as before.
- **The required check fails closed.** `checks passed` now also gives `scripts/ci-checks-passed.py` the event name, the event's draft state, the plan's `skip-build` output and the macOS job's name. On a `pull_request` or `merge_group` event the script fails unless `lint and test (macOS)` is in the run attempt's job list and did not conclude `skipped`; a failed, cancelled or unfinished macOS job already fails it ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)). The macOS job may skip only:
  - on a `pull_request` event whose draft state is the literal `true`. The check reads that state from the event itself, not from the plan, and a state it cannot read, empty or anything else, needs macOS;
  - when the plan skipped every build job, on Linux and macOS alike, for docs text alone (`skip-build` is the literal `true`, [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)). An outside pull request also has that output, and `checks passed` fails it until a maintainer adds `full-ci`, as before.

  Any other reason fails a pull request that is not a draft: `PUBLIC` not `true`, a plan crash, a changed condition, a renamed job.
- **Merge queue.** A `merge_group` event has no draft state, so its run needs macOS. The plan writes `skip-macos=false` for any event but `pull_request`.
- **Main.** A push to main and the daily run keep their rules: the macOS job runs unless the main gate proves the tree was tested ([ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)). That proof needs every job of the pull request's newest run to have succeeded, none skipped, so a draft's run, whose macOS job skipped, never lets main skip.
- **Concurrency is unchanged.** A newer push to the same pull request still cancels the older run. A draft's run holds no macOS job, so a push that supersedes it cancels Linux jobs alone; marking a draft ready cancels its run, if still going, and starts the full one. Nothing about a ready pull request's runs changes.

## Consequences

- A draft that is pushed many times uses no macOS runner. Its first macOS job runs when it is marked ready, so a macOS-only failure shows then, not on the draft's pushes.
- The merge gate is unchanged: `checks passed` is still the one required check ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)), and no pull request that is not a draft can pass it without a passing macOS job.
- ADR-101's private phase, where `PUBLIC` is not `true` and macOS never runs, now fails every pull request that is not a draft, outside docs text alone. The repository is public; going back to a private phase needs a new decision.
- When a draft that passed is marked ready with no new push, the draft run's green `checks passed` stays on the same commit until the ready run's `checks passed` finishes, which is after its macOS job, since a job is created only when the jobs it needs have finished. In that time the pull request reads as passing without macOS. The merge queue closes this, since its own run needs macOS (ADR-190). So this change lands only after main's ruleset requires the merge queue, and a pull request marked ready merges only after its ready run's `checks passed` has passed.
- Tests: `CiPlan`, `CiChecksPassedMacos` and `CiDraftWorkflow` in `scripts/test_policy_scripts.py`: a draft with macOS skipped passes; a pull request that is not a draft fails with macOS skipped, cancelled or missing from the job list; a draft state that cannot be read plans macOS and needs it; the `ready_for_review` event plans macOS; the merge queue needs macOS; docs text alone still skips it; the plan and the check read the draft state from the event; only the macOS job reads `skip-macos`. `CiMainGate`'s skipped-job case covers main.
