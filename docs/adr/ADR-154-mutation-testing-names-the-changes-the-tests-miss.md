# ADR-154: Mutation testing names the changes to the pane, the painter and the intent reading that the tests miss

- Status: Accepted
- Date: 2026-12-14
- Decision: `cargo mutants` (27.1.0) breaks the code `.cargo/mutants.toml` names (the pane's state, the painter, the escape tracker and the functions that read an intent) one change at a time against tiles-cli's library tests; a pull request that changes one of those files runs the mutants in its changed lines and every Sunday all of them run in 32 shards, in a workflow that never blocks a merge; a mutant no behaviour can tell apart is left out in `exclude_re` with its reason; `cargo machete` joins the policy job

## Context

The tests of the painter, the pane and the escape tracker pass, but nothing said which of their lines a test would notice breaking. cargo-mutants makes one small change at a time, such as `<` for `<=`, a `true` for a condition or a default for a function's result, builds, and runs the tests: a change no test fails on (a missed mutant) is code no test holds. It is run on the pane's state (`crates/tiles-cli/src/pane/state.rs`), the painter (`crates/tiles-cli/src/wrap/paint.rs`), and the handling of intents and of the terminal stream.

In tiles-cli the terminal stream is followed by `wrap/escape.rs` (the `Tracker` the painter asks before it writes), and an intent is read by `read_input` and `render` in `lib.rs`, `read_source` in `omni.rs` and `read_call` in `pane/mod.rs`. The intent parser itself and the pane's input parser are in tiles-intent and tiles-term, with fuzz targets of their own ([ADR-024](ADR-024-security-baseline-in-ci.md)).

A first run is a partial baseline: three of 64 slices (`--shard k/64 --sharding slice`) of the set below on main `bc77f363`, 90 mutants of the painter. The library tests caught 71, missed 15, found 3 unviable and timed out on 1. Of the 15, six are equivalent and nine were real gaps: a card with only its first row left on screen, the conversation's colour learnt from a first screen that already holds a block, the choice between two cut copies of a card, and a block typed with more rows than its card. With their tests the same 90 are 80 caught, 3 unviable, 1 timeout and 6 excluded. The weekly run gives the whole set.

## Decision

- **What is mutated.** `.cargo/mutants.toml` names the files (`examine_globs`) and, in `lib.rs`, `omni.rs` and `pane/mod.rs`, the functions (`examine_re`), so `cargo mutants` from the repository root runs the same set everywhere. cargo-mutants 27.1 applies neither `examine_re` nor `exclude_re` to its "delete field" mutants, so the few struct literals elsewhere in `pane/mod.rs` are mutated too.
- **Which tests count.** tiles-cli's library tests (`--lib`), the ones each module keeps beside its code, with the `compose` feature as CI's test job builds them, so the tests of the invisible screen count too. The binary's tests start the binary in a pseudo-terminal and add minutes to every mutant.
- **A missed mutant** gets a test that fails on it, in the module's own tests. A mutant no behaviour can tell apart from the code (an equivalent mutant, such as a bound that only changes which of two equal values is kept) goes into `exclude_re` with a comment that says why. A test that shows a fault in the code is added marked `#[ignore]`, naming the fault, and the fault is fixed in its own pull request.
- **On a pull request.** `.github/workflows/mutants.yml` runs when a pull request changes one of the named files, `.cargo/mutants.toml` or the workflow: `git diff` against the base, then `cargo mutants --in-diff` on it, so only the mutants in the changed lines run. `scripts/mutants-summary.py` writes the counts by file and the missed mutants to the job summary and puts a warning on each missed mutant's line.
- **Every Sunday** (`41 2 * * 0`) and on demand, the whole set runs in 32 shards (`--shard k/32`), each with its own runner, two mutants at a time, and the same summary. About 1,900 mutants make some 60 a shard; a mutant takes five to eight minutes to build and test on four cores, so a shard ends inside its 330 minutes, where eight shards of some 240 would not. The scheduled run waits for `PUBLIC` to be `true`, as [ADR-101](ADR-101-one-required-check-and-a-private-phase.md)'s scheduled runs do.
- **Never blocking, for now.** The workflow is not one of the jobs `checks passed` waits for, and each of its jobs has `continue-on-error`, so a missed mutant shows in the run without stopping a merge. After a week of clean runs it may become blocking; that is a new record.
- **Unused dependencies.** `cargo machete` (0.10.1) found none in any manifest beyond `vt100` and `unicode-width` in `tiles-bench` and `fuzz`, which compile the painter from `crates/tiles-cli/src/wrap/` through `#[path]` where it does not look; those manifests list them under `[package.metadata.cargo-machete] ignored`, so the policy job runs it and fails on any other.

## Consequences

- A pull request that changes the painter shows which of its new or changed lines no test holds, before review. The weekly run shows what a change elsewhere left uncaught.
- A mutant run builds tiles-cli once per mutant: the weekly shards take hours of runner time, which a private repository pays for, hence the `PUBLIC` guard. On the pull request only the changed lines run.
- `exclude_re` grows only with a reason a reader can check; an exclusion without one is a gap left open.
- Tests: `CiWorkflow` in `scripts/test_policy_scripts.py` checks that both jobs of `mutants.yml` continue on error and are not in `ci.yml`, that the weekly job waits for `PUBLIC` and has 32 shards, and that the pull request paths are exactly the files `.cargo/mutants.toml` names plus the two configuration files. `MutantsSummary` checks the counts by file, the warning on each missed mutant's line and that a run without outcome files prints an empty table and exits 0.
- Related: [ADR-024](ADR-024-security-baseline-in-ci.md), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md), [ADR-101](ADR-101-one-required-check-and-a-private-phase.md).
