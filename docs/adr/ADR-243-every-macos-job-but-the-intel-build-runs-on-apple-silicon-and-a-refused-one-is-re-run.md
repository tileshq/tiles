# ADR-243: Every macOS job but the Intel build runs on Apple silicon, and a job refused a runner is re-run, never moved to Intel

- Status: Accepted; amends [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md) (a pull request's macOS leg goes back to Apple silicon; its path filter and its re-runs stay), [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md) (one runner and one 75-minute limit on every event) and [ADR-229](ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md) (a nightly's arm64 binary and `sign` are native again); supersedes [ADR-183](ADR-183-release-builds-arm64-on-free-intel-runners.md)'s `RELEASE_ARM64_CROSS` switch and its amendment of 2026-12-30, while its architecture and version checks and the release dry run stay
- Date: 2026-12-30
- Decision: CI's `lint and test (macOS)` runs on `macos-15` for every event, and `release.yml` builds each target on a runner of its own architecture and runs `bottle-tag`, `sign` and `package` on `macos-15`, for a release and a nightly alike; the repository variable `RELEASE_ARM64_CROSS` and every runner expression that read it or the channel are gone, so a job GitHub refuses a runner waits for a re-run and never moves to Intel

## Context

[ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md) moved a pull request's macOS leg to Intel, and the 2026-12-30 amendment of [ADR-183](ADR-183-release-builds-arm64-on-free-intel-runners.md) made every nightly cross-build its arm64 binary and sign on Intel, both because GitHub's free Apple silicon pool turned many jobs away. Each move cost something:

- On Intel a pull request's leg found no cache and took 62 to 75 minutes against about 30 on Apple silicon, and the tests ran on the architecture fewer users have.
- A cross-built nightly shipped an arm64 binary that nothing ran before it shipped; its tests were built with `--no-run` and its version was read from a marker in its bytes.
- Three route expressions, a repository variable and a dry run of the route taken only in a pinch kept two ways to build each release.

The maintainer chose one route: every macOS job that is not the Intel build runs on Apple silicon, where most users run Tiles, and a refusal is handled by running the job again, in CI by [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)'s re-runs and for a release or a nightly by its maintainer, who may also run the same checks on a Mac outside GitHub.

## Decision

- **CI.** `rust-macos` runs on `macos-15` with a limit of 75 minutes, for a pull request, a push to main, the daily run and a dispatch. A pull request's leg still skips when no changed file reaches macOS, a push to main still runs it whatever the main gate finds, and `macos-rerun.yml` still re-runs a refused leg. `scripts/nightly-gate.py`'s `AFTER_TIMEOUT_MINUTES` stays 75, the push leg's limit.
- **Release and nightly.** The `aarch64-apple-darwin` build leg, `bottle-tag`, `sign` and `package` run on `macos-15`; the `x86_64-apple-darwin` leg on `macos-15-intel`. A nightly builds, tests nothing again ([ADR-229](ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md)), checks the architecture and runs `tiles --version` on each binary on a runner of its own architecture, and signs on Apple silicon. Its notes no longer say the arm64 build is cross-built.
- **No switch.** `RELEASE_ARM64_CROSS` is read by no workflow. A refused build or `sign` leaves the run failed until its failed jobs are re-run; no route moves it to Intel.
- **Dry run.** `release-dry-run.yml` takes release.yml's runners, now the same for both channels: arm64 build, `bottle-tag`, `sign` and `package` on Apple silicon, the Intel build on Intel.

Resolved runner per event, after this record:

- pull request: `lint and test (macOS)` on `macos-15`, limit 75; the release dry run, when its paths change, arm64 build, `bottle-tag`, `sign` and `package` on `macos-15`, Intel build on `macos-15-intel`.
- push to main, daily run, dispatch of CI: `lint and test (macOS)` on `macos-15`, limit 75.
- nightly: arm64 build and `sign` on `macos-15`, Intel build on `macos-15-intel`.
- release tag: arm64 build, `bottle-tag`, `sign` and `package` on `macos-15`, Intel build on `macos-15-intel`.

## Consequences

- Refusals come back: in the week before ADR-239 GitHub turned away 43% of decided `macos-15` requests, and 4 of 10 after it. A refused CI leg is re-run by `macos-rerun.yml`, up to three times a run. A refused nightly build or `sign` publishes no nightly until its failed jobs are re-run, and the schedule waits 6 hours after a failed nightly run, so a dispatch by hand or a re-run is the way back; a refused release waits for its maintainer to re-run it, as v0.3.3's and v0.4.0's did.
- Every arm64 binary that ships ran its version check on Apple silicon, and a release's arm64 tests run there before it ships.
- A pull request's macOS leg starts from main's Apple silicon cache again, about 30 minutes instead of 60 to 75.
- `scripts/check-release-version.sh` keeps its path for a binary the runner cannot run, and the build step keeps `--no-run` for such a target; no route takes them now, and their tests stay.
- When GitHub retires `macos-15-intel` in 2027, the x86_64 build needs a cross-compile from Apple silicon or another Intel runner.
- Tests: `ReleaseRunners` in `scripts/test_policy_scripts.py` (in place of `ReleaseArm64Switch`) resolves release.yml's runner expressions for both channels and fails unless each target builds natively and the rest run on Apple silicon, with `RELEASE_ARM64_CROSS` unset, `true` or `false`; `ReleaseDryRun` checks the dry run's runners against both channels, with that variable unset or `true`; `CiWorkflow` checks the macOS leg's runner and limit; the nightly publish test checks that the notes claim no cross build.
