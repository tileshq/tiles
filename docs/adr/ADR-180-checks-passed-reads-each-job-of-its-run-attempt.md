# ADR-180: `checks passed` reads each job of its run attempt, every matrix leg on its own

- Status: Accepted; amends [ADR-101](ADR-101-one-required-check-and-a-private-phase.md)'s one required check; amended by [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md) (2026-12-30 amendment): a `mac-verdict` commit status stands in for a pull request's macOS job GitHub refused a runner; amended by [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md), which also fails a pull request that is not a draft when the macOS job did not run, the plan did not skip it and no `mac-verdict` stands in for its refusal
- Date: 2026-12-23
- Decision: Besides its `needs` results, `checks passed` reads every job of its own run attempt from the GitHub API and fails unless each, matrix legs one by one, finished with `success` or `skipped`; it leaves out only itself and the advisory jobs it lists, and fails when it cannot read the list

## Context

[ADR-101](ADR-101-one-required-check-and-a-private-phase.md) has `checks passed` fail when a job it waits for failed or was cancelled, by testing `contains(needs.*.result, 'failure') || contains(needs.*.result, 'cancelled')`. A matrix job gives `needs` one result for all its legs, and GitHub documents the values of that result but not how a matrix's legs make it.

On #125's run 51232940584, attempt 1, GitHub cancelled the `lint (macOS)` leg at 03:27:41Z with no steps run and no runner (`The job was not acquired by Runner of type hosted even after multiple attempts`, a macOS runner shortage). Every other job passed. `checks passed` started at 03:34:48Z, logged `FAILED: false` and succeeded: `needs.rust-lint.result` did not read `cancelled`. The same happened on #178's run 51116359254, where both macOS legs were cancelled in attempt 1 and `test (macOS)` again in attempt 2, and on #101's run 51189481111 to `lint (macOS)`. So the required check could go green with no macOS lint or tests.

## Decision

- **Each job, from the API.** After its label and `needs` step, unchanged, `checks passed` checks out `scripts/ci-checks-passed.py` and runs it. The script lists `GET /repos/{owner}/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs`, every page, where each matrix leg is a job of its own. It fails, printing one `::error::` line a job, when any job is not `completed` or concluded anything but `success` or `skipped`: `failure`, `cancelled`, `timed_out` and any other value. A re-run attempt lists the jobs it carried over from the attempt before under its own number, so a leg that passed on a re-run clears the check.
- **What it leaves out.** Itself, by the name in `SELF`, and the jobs in `ADVISORY`, now `time budget`, which waits for the same jobs and may still be running beside it, and `bench`, advisory until its noise on a hosted runner is measured ([ADR-181](ADR-181-a-pull-request-is-benched-against-its-base-on-one-runner.md)). `main gate` is not left out: the jobs `checks passed` waits for need it, so it has finished. `CiWorkflow` in `scripts/test_policy_scripts.py` fails when `ADVISORY` is not exactly the jobs `checks passed` does not wait for, besides `main-gate`.
- **Fails closed.** An API error, an answer it cannot read, or a list without `checks passed` itself fails the check: a required check that cannot see the jobs does not pass them.
- **Token.** The job's token reads contents and Actions and writes nothing. A pull request from a fork gets a read-only token with these scopes, so the check works there as on a push, a schedule or a manual run.

## Consequences

- A cancelled or failed matrix leg turns `checks passed` red. When GitHub cancels a leg for want of a runner, re-running the failed jobs once the run is done is the way to green, as for any failed job.
- `checks passed` takes a few seconds more, for a sparse checkout and one or two API calls.
- A new job the check should not wait for, such as an advisory one, joins `ADVISORY` by its name, or `CiWorkflow` fails.
- Tests: `CiChecksPassed` in `scripts/test_policy_scripts.py`, over the recorded job lists in `fixtures/github/ci-checks-passed/` (#125's attempt with the cancelled leg must fail, #114's green run must pass) and edits of them, and the script run as the step runs it against a loopback replay of both.
