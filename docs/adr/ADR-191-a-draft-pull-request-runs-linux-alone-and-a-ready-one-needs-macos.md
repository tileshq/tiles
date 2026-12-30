# ADR-191: A draft pull request runs Linux alone, and a ready one needs macOS

- Status: Accepted; amends [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md)'s macOS job, [ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)'s required check, [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)'s skip of the macOS leg and [ADR-101](ADR-101-one-required-check-and-a-private-phase.md)'s private phase
- Date: 2026-12-30
- Decision: On a draft pull request CI runs every job but `lint and test (macOS)`; marking the pull request ready starts a run with every job; on a pull request that is not a draft, `checks passed` fails unless that job ran and passed or the plan skipped it

## Context

The macOS rust gate ([ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md)) is CI's longest job and waits for one of GitHub's free hosted macOS runners, which GitHub often refuses to give ([ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)). Branches that are still being worked on are pushed many times. Each push starts a run with a macOS job, and the push after it cancels that run (the workflow's `concurrency` group). In the 57 pull request runs from 23 December 12:01Z to 24 December 00:17Z, 39 of the 100 macOS jobs were cancelled: 27 never got a runner, 11 were cancelled by a newer push to the same pull request, and 1 ran out of time. A macOS job for a push that is not yet meant to merge waits in the same queue as the jobs of pull requests that are.

The owner's rule for CI stands: macOS checks stay mandatory on pull requests, with no move to main alone or to a nightly run.

A pull request that is still a draft cannot be merged. Its macOS result is not needed until it is ready.

## Decision

- **Draft: Linux alone.** `lint and test (macOS)`'s condition adds `!(github.event_name == 'pull_request' && github.event.pull_request.draft)`, so it skips on a pull request event whose pull request is a draft and runs on a push, the daily run and a run by hand, whose events hold no pull request. A `ready_for_review` event's pull request is not a draft, so marking a pull request ready runs macOS. Every Linux job runs on a draft as on any pull request. The plan ([ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md), [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)) is unchanged and still skips the macOS leg on its own grounds.
- **Ready: the full suite.** The workflow's `pull_request` types add `ready_for_review`, so marking a pull request ready starts a run with every job, macOS included. A pull request opened as ready, not as a draft, runs macOS on every push, as before.
- **The required check fails closed for its own run.** `checks passed` now also gives `scripts/ci-checks-passed.py` the event name, the event's draft state, the plan's `skip-macos` output and the macOS job's name. On a `pull_request` event the script fails unless `lint and test (macOS)` is in the run attempt's job list and did not conclude `skipped`; a failed, cancelled or unfinished macOS job already fails it ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)). The macOS job may skip only:
  - when the event's draft state is the literal `true`. The check reads that state from the event itself, not from the plan, and a state it cannot read, empty or anything else, needs macOS;
  - when the plan's `skip-macos` is the literal `true`: docs text alone ([ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)), or no changed file macOS can build or test differently ([ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)). An outside pull request also has that output, and `checks passed` fails it until a maintainer adds `full-ci`, as before.

  Any other reason fails a run whose event says the pull request is not a draft: `PUBLIC` not `true`, a plan crash, a changed condition, a renamed job.
- **Main.** A push to main, the daily run and a run by hand keep their rules: the macOS job runs on Apple silicon whatever the main gate finds ([ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)).
- **Concurrency is unchanged.** A newer push to the same pull request still cancels the older run. A draft's run holds no macOS job, so a push that supersedes it cancels Linux jobs alone; marking a draft ready cancels its run, if still going, and starts the full one. Nothing about a ready pull request's runs changes.

## Consequences

- A draft that is pushed many times uses no macOS runner. Its first macOS job runs when it is marked ready, so a macOS-only failure shows then, not on the draft's pushes. The macOS re-run workflow ([ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)) re-runs only a macOS job GitHub refused a runner, so it has nothing to re-run on a draft's run.
- The merge gate is unchanged: `checks passed` is still the one required check ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)).
- ADR-101's private phase, where `PUBLIC` is not `true` and macOS never runs, now fails every pull request that is not a draft, unless the plan skips macOS. The repository is public; going back to a private phase needs a new decision.
- A green `checks passed` from a draft run can stand on a ready pull request until the ready run's own `checks passed` finishes. It happens two ways:
  1. A draft that passed is marked ready with no new push. The draft run's green check stays on the commit until the ready run's check is created, after its macOS job, since a job is created only when the jobs it needs have finished.
  2. An old draft run is re-run after the pull request is ready. A re-run replays the draft event, so it skips macOS again and writes a new green check on the now-ready pull request; being in the same concurrency group, it also cancels the ready run if that run is still going.

  In both, the pull request reads as passing without macOS, and the ruleset lets it merge. Until a check closes these windows, a pull request marked ready merges only once its ready run's own `checks passed` has passed, with `lint and test (macOS)` passed or skipped by the plan.
- Tests: `CiChecksPassedMacos` and `CiDraftWorkflow` in `scripts/test_policy_scripts.py`: a draft with macOS skipped passes; a pull request that is not a draft fails with macOS skipped, cancelled or missing from the job list; a draft state that cannot be read needs macOS; the plan's skip still skips it; the macOS job's condition, evaluated as GitHub reads it, skips on a draft pull request event alone; no other job's condition reads the draft state; the check reads the draft state from the event. `CiWorkflow` lists the macOS job's conjuncts.
