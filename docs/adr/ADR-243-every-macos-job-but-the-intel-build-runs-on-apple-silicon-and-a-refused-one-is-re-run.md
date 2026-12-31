# ADR-243: Every macOS job but the Intel build runs on Apple silicon, and a job refused a runner is re-run, never moved to Intel

- Status: Accepted; amends [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md) (a pull request's macOS leg goes back to Apple silicon; its path filter and its re-runs stay), [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md) (one runner and one 75-minute limit on every event) and [ADR-229](ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md) (a nightly's arm64 binary and `sign` are native again); supersedes [ADR-183](ADR-183-release-builds-arm64-on-free-intel-runners.md)'s `RELEASE_ARM64_CROSS` switch and its amendment of 2026-12-30, while its architecture and version checks and the release dry run stay; amended 2026-12-31 (below): a nightly dispatched by hand with `arm64_on_intel` cross-builds its arm64 binary and signs on Intel, and a release never does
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

## Amendment, 2026-12-31: a nightly may be dispatched to build arm64 on Intel

The manual nightly dispatched at 15:21Z on 2026-12-31 (run 52989671195, main 56d609306) waited for an Apple silicon runner for its `aarch64-apple-darwin` build, and its `sign` job waits on the same pool. The maintainer accepted a way out for nightlies alone, on the condition that every production release is still built on Apple silicon.

- **An input, for a dispatched nightly alone.** `release.yml`'s `workflow_dispatch` takes a boolean `arm64_on_intel`, false by default. When it is true and the gate's channel is `nightly`, the arm64 build leg and `sign` run on `macos-15-intel`, and the arm64 binary is cross-compiled there with `--target aarch64-apple-darwin`, the same RUSTFLAGS, the cargo feature `nightly` and design pack 3, as before this record. Every expression that reads the input also needs the nightly channel, so a release, which only a `v*` tag push starts, has no input and builds arm64 on Apple silicon whatever happens; the schedule and `ci.yml`'s dispatch, which pass no `arm64_on_intel`, take the native route as before.
- **Nothing runs the cross-built binary.** Its architecture is checked by `lipo -info` and `file`, and `scripts/check-release-version.sh` reads its release marker instead of running `tiles --version`; a step on that leg alone says so in a notice. A nightly runs no tests again, so none are skipped.
- **The notes say so.** That nightly's notes say its `aarch64-apple-darwin` tarball, for Apple silicon Macs, was cross-built for arm64 on an Intel Mac runner and not run before it shipped. Signing, the nightly key, the `nightly` environment, the gate and the concurrency groups are unchanged.
- **No variable comes back.** `RELEASE_ARM64_CROSS` stays unread; the route is chosen per dispatch, by hand.

Consequences:

- A refused Apple silicon runner no longer has to hold a nightly: a maintainer cancels the waiting run and dispatches one with `arm64_on_intel` (a dispatched nightly waits behind any dispatched one still running, in its concurrency group).
- An arm64 nightly built this way ships unrun, as nightlies did under [ADR-183](ADR-183-release-builds-arm64-on-free-intel-runners.md)'s 2026-12-30 amendment.
- The arm64 leg's nightly build cache is keyed by the host rustc as well, so a cross-built run finds no native cache and may build cold.
- Tests: `ReleaseRunners` in `scripts/test_policy_scripts.py` also resolves the runners with the input absent, false and true: a release on a push resolves every runner and build target to its own architecture, keeping every job but the Intel build on Apple silicon, whatever the input, and a nightly dispatched with it runs its arm64 build and `sign` on Intel with the notice on that leg alone; `ReleaseDryRun` checks the version step on the cross-built leg; the nightly publish test checks the notes with and without it.
