# ADR-101: One required check, Linux alone while the repository is private, and a checked pull request text

- Status: Accepted; amends [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)'s required checks and its macOS and daily runs, and [ADR-040](ADR-040-licence-cla-and-trademark-files.md)'s contribution rules; its required check is amended by [ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md), which also reads each job of the run attempt, every matrix leg on its own, since a matrix's `needs` result can read success with a leg cancelled, and by [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md), under which `checks passed` fails a run for a pull request that is not a draft unless macOS ran and passed or the plan skipped it, so a private phase fails it
- Date: 2026-12-01
- Decision: `checks passed` is the one required check; macOS, scheduled and release jobs run only while the repository variable `PUBLIC` is `true`; CI checks each pull request's title and description; the guides for people live in `docs/` and `verify/cli/`

## Context

The ruleset required ten checks by name, so renaming a job broke merging, and two jobs existed only to keep those names. The repository starts private, where GitHub bills runner minutes and macOS minutes at ten times the Linux rate. Titles and descriptions had written rules that nothing checked.

## Decision

- **One required check.** The job `checks passed` waits for every other job and fails when one failed or was cancelled, or when a pull request from a fork lacks `full-ci`. The `rust` and `fuzz` jobs that only gathered results are gone. `CiWorkflow` in `scripts/test_policy_scripts.py` fails when a job is missing from its list. `checks passed` does not wait for `bench`, which is advisory until its noise on a hosted runner is measured ([ADR-181](ADR-181-a-pull-request-is-benched-against-its-base-on-one-runner.md)). `bench` is named in the `ADVISORY` list that `checks passed` reads ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)), so a bench still running, failed or cancelled does not fail it.
- **A private phase.** While `PUBLIC` is not `true`, the lint and test jobs run on Linux, the scheduled runs of `ci.yml` and `advisories.yml` skip, and `release.yml` stops at its first job. Setting the variable turns all of it on without a commit.
- **Pull request text.** `scripts/check_pr.py` checks the title and the description against [the rules](../commit-and-title-rules.md). Private words to refuse come from the secret `PR_DENY_WORDS`. A run on a fork does not receive it.
- **Guides.** `docs/development.md` says how to build and check, and `verify/cli/` holds the steps to check each feature by hand. The rule test that wants a page per form reads `verify/cli/features/`.
- **Security reports** go through GitHub's private vulnerability reporting alone. GitHub offers it on public repositories.

## Consequences

- macOS is not built by CI during the private phase. A fault that shows only there is found when `PUBLIC` is set, so a full run on both systems comes before the first public release.
- After a description is edited, `pull-request.yml` checks it at once, and a re-run of `title and description` clears the required check.
