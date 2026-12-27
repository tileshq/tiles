# ADR-184: The tear-models host runs its own unit tests

- Status: Accepted; amends [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md)'s "`cargo test` and clippy's `--all-targets` compile it but never run it"; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): with the `compose` feature gone, a plain `cargo test` runs them, in CI's `tests` step
- Date: 2026-12-23
- Decision: The `tear-models` example in `crates/tiles-term/Cargo.toml` is built with `test = true`, so `cargo test` with the `compose` feature runs the unit tests in its modules, and CI's "tests with the invisible screen" step runs them on every pull request

## Context

[ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md) made the `tear-models` example the one host of tiles-term's model tests; tear runs it, and `cargo test` only compiled it. The `composed-screen` model (`crates/tiles-term/tear/compose.rs`) masks the faults it found on main as known bugs, and under tear's default each masked failure skips its trial without failing it. A mask that reaches past its own fault would hide another fault in the same property, and no tear run shows that, so the masks need tests of their own that `cargo test` runs.

## Decision

- **The example is a test target.** Its `[[example]]` entry sets `test = true`, so `cargo test` builds it as a test harness and runs each `#[cfg(test)]` module beside `main.rs`. It still needs the `compose` feature, so `cargo test --workspace` without it skips the example as before.
- **CI runs them.** The "tests with the invisible screen" step runs `cargo test` on tiles-term with `tiles-cli/compose`, which turns on `tiles-term/compose`, so those tests run on every pull request and push. The tear runs themselves stay in the `model tests` job ADR-147 describes.

## Consequences

- A test in a model's module runs the model's own code with no `tear` command: in `compose.rs`, `every_seed_holds_to_the_properties` and one test per mask, each showing that the property still fails in another shape or off the frames the mask's cause can reach.
- The example's `main` is not run by `cargo test`; tear still drives it.
- Related: [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md).
