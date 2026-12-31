# ADR-188: macOS runs the rust gate in one job

- Status: Accepted; amends [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md)'s lint and test jobs on macOS; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): with the `compose` feature gone the job runs one clippy command and one test pass, which runs tiles-term's tests on macOS too, and its limit is 75 minutes; amended by [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md): on a pull request it runs on `macos-15-intel` with a 90-minute limit and skips when no changed file reaches macOS; amended by [ADR-243](ADR-243-every-macos-job-but-the-intel-build-runs-on-apple-silicon-and-a-refused-one-is-re-run.md): it runs on `macos-15` with a 75-minute limit for every event again; amended by [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md): it skips on a draft pull request until the pull request is marked ready
- Date: 2026-12-23
- Decision: On macOS, CI runs clippy, the tests, the Keychain refusals and the installer tests in one job, `lint and test (macOS)`, so a run waits for one macOS runner instead of two; rustfmt runs on Linux alone, and Linux keeps its two jobs

## Context

ADR-064 split the rust gate into a lint job and a test job on each system, run at once. On macOS that asks GitHub for two `macos-15` runners per run. On 22 and 23 December 2026 GitHub's hosted macOS runners were scarce: about half the macOS jobs were cancelled with "The job was not acquired by Runner of type hosted even after multiple attempts", often after waiting more than an hour, and each run's two macOS jobs lost or won a runner separately. A run whose lint job got a runner still had to wait for its test job's, and either one cancelled turns `checks passed` red ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)) until it is re-run.

Once a runner is found the macOS lint job ran for about a minute, and the test job for about half an hour, so running clippy first in the test job's runner adds little to the run's longest job.

## Decision

- `rust-macos`, named `lint and test (macOS)`, runs on `macos-15` while `PUBLIC` is `true`, on the same conditions as the Linux rust jobs. It runs, in order, both clippy commands, both test passes, keeps a failed comparison's images as `golden-diff-macOS`, the Keychain refusals and the installer and package tests: every step the two macOS jobs ran but rustfmt.
- rustfmt runs on Linux alone. It reads the same files on every system and does not compile them.
- The macOS pass with the invisible screen leaves out tiles-term, about 9 of the job's 30 minutes. tiles-term has no macOS code (no `target_os`) and its tests start no process or pseudo-terminal, so `test (Linux)` runs them alone; on macOS its compose code is still built through `tiles-cli/compose` and linted by the compose clippy step, and its plain tests still run.
- `lint (Linux)` and `test (Linux)` run the commands they ran before. Their matrix lists Linux alone, and the Keychain step, which never ran on Linux, moved to the macOS job.
- The job restores main's macOS `test` cache, the larger build of the two; clippy builds its own outputs on top. On main the job saves under that key.
- `checks passed` and `time budget` wait for the job. It is not a matrix, so its `needs` result reads `cancelled` when GitHub cancels it, and `scripts/ci-checks-passed.py` still reads it from the API as before. The one required check is still `checks passed` ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)), so no required check changes name.

## Consequences

- A run needs one macOS runner. A cancelled macOS job needs one re-run, not up to two.
- A clippy warning on macOS now shows only after the job's runner is found, as before, but in the same job as the tests; a clippy failure stops the job before the tests run, as a failed test pass stops the next.
- The job's limit is 60 minutes, the test job's 45 plus room for clippy.
- A fault in tiles-term's invisible-screen tests that shows only on macOS, such as a timing difference in a test that reads the clock, would be caught on Linux or not at all.
- Tests: `CiWorkflow` in `scripts/test_policy_scripts.py` fails when `checks passed` or `time budget` does not wait for the job, and when a job that names a macOS runner does not wait for `PUBLIC`.
