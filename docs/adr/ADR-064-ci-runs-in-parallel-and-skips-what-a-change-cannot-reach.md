# ADR-064: CI runs its gates as parallel jobs, skips what a change cannot reach, and gates outside pull requests on a label

- Status: Accepted; amends [ADR-007](ADR-007-stack-and-delivery.md)'s CI (the `rust` gate runs as two jobs per system, and a push to a branch runs light checks), [ADR-024](ADR-024-security-baseline-in-ci.md)'s `fuzz` job (one job per target) and [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)'s gated jobs (they also skip on the plan below); its required checks and its macOS and daily runs are amended by [ADR-101](ADR-101-one-required-check-and-a-private-phase.md), and its macOS lint and test jobs are one job since [ADR-188](ADR-188-macos-runs-the-rust-gate-in-one-job.md); its plan writes a fourth output, `skip-macos`, since [ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md); its macOS leg also skips on a draft pull request since [ADR-191](ADR-191-a-draft-pull-request-runs-linux-alone-and-a-ready-one-needs-macos.md); its plan writes a fifth output, `skip-frame-model`, which skips the frame model on a pull request that changes none of its inputs, since [ADR-026](ADR-026-formal-verification.md)'s amendment of 2026-12-31; amended 2026-12-31 (below): `fuzz` is one job again, its targets one after another, and a pull request fuzzes the security readers and the targets its changed files reach while main fuzzes every target, whatever [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)'s gate says
- Date: 2026-11-26
- Decision: CI's `rust` gate runs as lint and test jobs per system and `fuzz` as one job per target, at once, under the same required check names; only main saves caches, and every job runs there daily; a `plan` job skips the build, fuzz and formal jobs for docs text alone and fuzz and formal for docs and add-ons alone; an outside pull request runs policy and secrets until a maintainer adds `full-ci`, and a required `full suite` check fails until then; a branch push runs rustfmt, clippy and the add-on tests; a `time budget` job warns about any job over 180 seconds

## Context

The nine pull request runs of `.github/workflows/ci.yml` from 23 October to 1 November 2026 took 347 to 550 seconds from start to finish, median 395. Each job's median and maximum, in seconds:

| Job | Median | Max |
|---|---:|---:|
| `fuzz` | 391 | 394 |
| `rust (macos-15)` | 148 | 171 |
| `formal` | 134 | 143 |
| `rust (ubuntu-24.04)` | 114 | 129 |
| `release-binary` | 93 | 104 |
| `no-network` | 25 | 30 |
| `policy` | 21 | 25 |
| `adapters` | 11 | 21 |
| `secrets` | 7 | 9 |

`fuzz` alone set every run's length. Its one step ran the five targets one after another for 61 seconds each (305 s), after 25 s of building and 21 s compiling cargo-fuzz. In the `rust` job on macOS, clippy took 39 s, building the tests 37 s and running them 43 s, of which `tiles-cli`'s `tests/pty.rs` took 18 s as one binary.

No job restored a cache. Every `Swatinem/rust-cache` step logged "No cache found", and the repository listed no cache. A pull request can restore only caches saved on its own merge ref or on `main`, and since ADR-055 a push to main skips the jobs that build, so main saved none and every pull request built Skia's bindings, every crate and cargo-fuzz from nothing.

The ruleset on `main` requires nine checks by name: `rust (ubuntu-24.04)`, `rust (macos-15)`, `release-binary`, `adapters`, `no-network`, `policy`, `fuzz`, `formal` and `secrets`. A job skipped by its condition reports success to a required check, but a matrix job skipped that way publishes its unexpanded name, such as `rust (${{ matrix.os }})`, so a required check under a system's name never reports and the pull request cannot merge.

## Decision

### Parallel jobs, under the same required names

- The `rust` gate runs as `rust lint (<system>)` (rustfmt and clippy) and `rust test (<system>)` (`cargo test`, and on macOS the installer and package tests) on Ubuntu and macOS at once. Each system runs the same steps it ran before. `rust (<system>)` is a final job that runs whatever its jobs did and fails when either failed or was cancelled. It reads the matrix's combined result, so a failure on one system fails both systems' checks; the `rust lint` and `rust test` checks name the system that failed.
- The fuzz gate runs `fuzz (<target>)` for each target at once, twelve since `pane_line` joined, each still 60 seconds under AddressSanitizer from its seed corpus, keeping a crashing input as `fuzz-crashes-<target>`. `fuzz` is the final job. `CiWorkflow` in `scripts/test_policy_scripts.py` fails when the matrix's list differs from `fuzz/fuzz_targets/`.
- The tests were not split further. A `cargo nextest` partition, or a split by crate, would build every test binary again in each part, 31 to 37 s, to save part of a 34 to 43 s run whose longest binary is 13 to 18 s.

### A cache pull requests can restore

Once a day, and on demand, every job runs on `main` (`schedule` and `workflow_dispatch`) and saves its cache. Every `rust-cache` step saves only on `main`, so pull requests restore that run's caches and do not spend the repository's 10 GB on their own. `rust lint` and `rust test` use the shared keys `clippy` and `test`, and the fuzz targets share `fuzz`, which also keeps cargo-fuzz in `~/.cargo/bin`. The daily run on main also catches a failure that only appears on main, such as a new RustSec advisory or a fuzz crash, within a day.

### Skipping what a change cannot reach

A `plan` job runs `scripts/ci-plan.py` over the files a pull request's merge commit changes against main, or a push to main changes against the commit it replaced:

- Every changed file is docs text: `docs/` except `docs/install.md`, which `scripts/test_install.sh` reads, and `README.md`, `CONTRIBUTING.md`, `SECURITY.md` or `TRADEMARKS.md`. The `rust` jobs, `release-binary`, `no-network`, `fuzz` and `formal` skip. `policy`, which checks these files, `adapters` and `secrets` run.
- Every changed file is docs text or under `adapters/`. `fuzz` and `formal` skip. `tiles-cli` embeds the add-ons, so the `rust` jobs, `release-binary` and `no-network` run.
- Anything else, a diff git cannot produce, an empty diff, a scheduled or manual run, runs every job. A job skips only on the output `true`, so a crash of the plan, which leaves no output, runs every job.

`verify/`, `LICENSE`, `fuzz/README.md` and every other path are not in the lists: a Rust test reads `verify/cli/features/`, and a path not shown to be unread runs the jobs.

### Outside pull requests and the `full-ci` label

A pull request is outside when it comes from a fork and its author's association is not `OWNER`, `MEMBER` or `COLLABORATOR`. Without the `full-ci` label it runs `policy` and `secrets` only. A new `full suite` check fails until a maintainer adds the label, and on every run it fails when any job failed or was cancelled; it reads the pull request from the event, not from `plan`, so a broken plan cannot open it. Since a skipped job satisfies a required check, the ruleset must require `full suite` beside the nine. Adding the label starts the full suite, and later pushes run it again. Adding any other label runs every job again, as a push does: a run that skipped would publish skipped checks over the ones it replaced and hide a failure.

### Light checks on a branch push and a time budget

- `.github/workflows/branch.yml` runs rustfmt, clippy and the node tests on Linux on every push to a branch other than main, unless the push changes only docs text. None of its checks is required. It restores main's `clippy` cache and saves none. `claude plugin test` stays in `ci.yml`, whose `adapters` job pins the one Claude Code version `scripts/check-docs.py` checks.
- A `time budget` job runs after the others, writes every job's run time to the run's summary and prints a warning for each job over 180 seconds. It never fails. 180 seconds is above every job measured before this record but `fuzz` (the slowest, `rust (macos-15)`, peaked at 171), so a warning marks a job that has grown and should be split or sped up.

## Consequences

- A pull request's longest chain was `fuzz` at about 390 s. It is now the longest of a fuzz target (about 140 s cold), `formal` (134 s, set by Kani's 111 s), `rust test (macos-15)` and `release-binary` followed by `no-network`, plus the `plan` job's few seconds first and the final jobs' few seconds after.
- A pull request runs 22 jobs instead of 10, and the daily run on main adds one full run a day. The repository is public, so GitHub's standard runners, macOS included, do not bill these minutes; on a private repository the macOS share would cost ten times as much again, as ADR-007 notes.
- A pull request that changes only docs text, or only docs and add-ons, shows the skipped jobs as skipped. ADR-055's gate then does not skip main's push, since it needs every job of the pull request's run to have passed, but `plan` skips the same jobs on main.
- Moving `fuzz`, `formal` or the macOS leg off the pull request, self-hosted runners and batching pull requests would each change what guards a merge or need hardware, and are left to later records.
- The `full-ci` label must exist in the repository before a maintainer can add it.
- Tests: `CiPlan`, `CiBudget` and `CiWorkflow` in `scripts/test_policy_scripts.py`; `CiWorkflow` fails when a required check has no job, when a matrix job behind a required check can skip, when the fuzz matrix misses a target, and when `full suite` or `time budget` does not wait for every job.

## Amendment, 2026-12-31: fuzz is one job, and a pull request runs the targets it reaches

One job per target was faster when runners were free. They are not now: the organisation's plan runs 20 jobs at once, and eleven fuzz legs ask for a runner together on every run. From 28 to 31 December 2026 (352 runs of CI, 3.88 days, from the jobs API, re-run copies removed), pull request runs asked for 784 fuzz jobs a day and used 1,628 runner-minutes on them; pushes to main asked for 153 and used 284; the daily run 11 and 23. A fuzz leg on a pull request waited for a runner a median of 2.2 minutes, 20.6 at p90 and 55.8 at p99, against 0.1 to 0.2 minutes median and 7 to 10 at p90 for the single Linux jobs beside it, and the fan-out from the first leg queued to the last one done took a median of 5.6 minutes, 28.4 at p90. Each leg spent about 26 s setting up, 32 s building `tiles-term` and `tiles-intent` from a warm cache, which every target shares, and 61 s fuzzing.

The maintainer decided on 31 December: fuzz runs as one job, a pull request runs it only for the targets whose code it touches, and the readers of input that comes from outside run on every pull request whatever it changes.

- `fuzz` is one job on one runner. It builds every target (`cargo fuzz build`), so a change that breaks one fails even when that target does not run, then fuzzes each target it is given for 60 seconds under AddressSanitizer from its seed corpus, one after another. A crash fails the job after the other targets ran, and the crashing inputs are kept in one `fuzz-crashes` artifact, a folder per target. Every target takes about 13 minutes, about 15 from a cold cache, under a 30-minute limit.
- The `plan` job writes a sixth output, `fuzz-targets`. On a pull request it names the security readers, whatever the pull request changes, and every target a changed file reaches. `FUZZ_TARGETS` in `scripts/ci-plan.py` lists what each target compiles, read from its source: every target links `crates/tiles-intent/`, directly or through `tiles-term`, which reads it; the six that name `tiles_term` also read `crates/tiles-term/`; `pane_line`, `update_release` and `wrap_input` compile `crates/tiles-cli/src/pane/wire.rs`, `update/release.rs` and `wrap/compose/input.rs` through `#[path]`; each reads its own source and `fuzz/corpus/<target>/`. Every target runs for any other file under `fuzz/` or `.cargo/`, the root `Cargo.toml`, whose package, dependency and lint settings the two crates inherit, the toolchain files, `ci.yml` and `scripts/ci-plan.py`, and for a target the plan does not know. The root `Cargo.lock` is not an input: the fuzz workspace has its own.
- The security readers are `update_release` (what a release says of itself before `tiles update` trusts it), `terminal_replies` (the terminal's answers to Tiles' queries), `warehouse_rows` (the rows and names a warehouse or Omni sends back) and `file_rows` (a CSV or JSON file the person points Tiles at). The last two read data from outside this machine, or a file anyone could have written, as the first two do. `warehouse_source` is not one: it reads the SQL the model writes, as `intent` reads the intent it writes, and runs whenever `tiles-intent` changes.
- A push to main, the daily run and a run by hand fuzz every target, and so does a pull request whose diff cannot be listed. An empty output, as a crashed plan leaves, runs every target. Only an outside pull request without `full-ci`, which runs policy and secrets alone, skips the job; a change to docs text alone no longer does, since the security readers run on every pull request.
- `time budget` holds `fuzz` to a budget of its own, its measured time with about a tenth more: 90 seconds for what it spends whatever it runs (about 26 of setup, 32 to build `tiles-term` and `tiles-intent` and 22 to link all eleven targets, since `cargo fuzz build` links every one), and 68 for each target the plan's `fuzz-targets` output gave it, which takes about 61 to fuzz, so 362 seconds for the four security readers (measured about 324), 702 for the nine a change to `tiles-term` reaches (about 629) and 838 for all eleven (about 751); an empty output counts every target in `fuzz/fuzz_targets/`, as the job does. Every other job keeps 180 seconds. A `fuzz` over its budget still warns, naming the budget it was held to, so the warning still marks a job that has grown, whichever targets it ran.
- `fuzz` leaves [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md)'s gated jobs: a push to main fuzzes every target whatever the main gate says, since the pull request's run may have fuzzed only some. `checks passed` and the nightly's gate read `fuzz` as one job; a skipped job passes as before.

Planned effect, from the same runs, with each pull request run's head diffed against main: 151 of 278 runs would fuzz the four security readers alone (about 5.4 minutes), 85 would add the five targets that read `tiles-term`, 3 one other target, and 39 would fuzz all eleven; the mean is 8.0 runner-minutes a run. A day's fuzz then asks for about 91 jobs instead of 948 (72 for pull requests, 18 for pushes, 1 daily) and uses about 815 runner-minutes instead of 1,935 (574, 228 and 13). Pushes cost less too, 228 minutes a day against 284, though every push now fuzzes all eleven where the main gate and the plan left a push 8.5 legs on average. A pull request's fuzz verdict comes after one queue wait, then 5 to 13 minutes, where the fan-out's p90 was 28 minutes.

- Each target still gets 60 seconds wherever it runs, so a pull request fuzzes less in total than before: the targets its change does not reach run on main once it merges. A crash found there fails main's run and holds the nightly, as a crash on the daily run did before (ADR-024).
- A file that a target reads and the list misses would let a pull request skip that target. `CiPlan` in `scripts/test_policy_scripts.py` derives each target's inputs from its source, the `tiles_*` crates it names, the crates their manifests read in turn and the files it compiles through `#[path]`, and fails when the list leaves one out or lists a target that is not in `fuzz/fuzz_targets/`; the build of every target still catches a change that breaks one.
- Tests: `CiPlan` checks that a pull request reaching no fuzzed file runs the four security readers alone, that a file of a target's runs it, that a file every target reads runs them all, and that a push, the daily run and a run by hand run all eleven; `CiBudget` checks the fuzz job's budget for four, nine and every target, an empty output among them, and that every other job keeps 180 seconds; `CiWorkflow` evaluates the job's condition for an outside pull request, a skipped or failed plan and a push, and runs its steps with a stand-in `cargo` to check that it builds every target first, fuzzes the plan's targets in order, keeps going past a crash and fails at the end, and fuzzes every listed target on an empty output.
