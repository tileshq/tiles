# ADR-148: State-machine properties shrink with proptest, a fixed count on pull requests and more nightly

- Status: Accepted; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter (`crates/tiles-cli/src/wrap/paint.rs`) was removed with the older path in pull request 271, so what this record names of it, its code and its tests, describes no code on main
- Date: 2026-12-14
- Decision: The pane's input and interaction state, the painter around a card drawn again, and the intent round trip are checked as proptest properties that shrink a failure to its smallest case, try a fixed 256 cases from a fixed seed on every pull request and 8,192 from a new seed nightly, and keep each failing seed as a regression case.

## Context

[ADR-024](ADR-024-security-baseline-in-ci.md) chose a seeded xorshift generator for the property tests so they would add no dependency, and a failure names its seed. A seed is a replay, but not an explanation: the session it names is as long and as noisy as the generator made it, and finding the one step that matters is done by hand. The tests also say only that nothing panics; none says what a sequence of clicks and keys must leave on the pane, or that an intent Tiles mended stays mended.

A rebuild of the painter for rows in doubt reported "0 of 18,000 random sessions move a shell line or the cursor" from such a model. That model lives on a branch that was never merged and needs that branch's painter, so main has no copy of it to move.

## Decision

proptest 1.12 is a dev-dependency of `tiles-term`, `tiles-intent` and `tiles-cli`, with its default features off but `std`: no forking and no timeouts, so no `rusty-fork`, `tempfile` or `wait-timeout`. Its crates are MIT or Apache-2.0 and reach no release build.

The properties, each named in plain words in its test:

- `crates/tiles-term/tests/pane_input_properties.rs`: the pane reads the same events however the bytes are split; every report, key and reply is read back as the one sent.
- `crates/tiles-cli/src/pane/state_properties.rs`: over generated dashboards and generated legend clicks, mark clicks and `s` presses, a pane never shows a row twice; a card keeps a series, and showing every series again gives it back; a sort keeps every row and each category's rows together, ranked by their totals.
- `crates/tiles-cli/src/wrap/paint/tests/properties.rs`: whatever the harness prints around a block, and however often its card is drawn again, the cursor and the shell's lines stay where the harness put them.
- `crates/tiles-intent/tests/round_trip.rs`: an intent Tiles accepted, written back, parses the same, and has nothing left to mend.

`PROPTEST_CASES=256` and a fixed `PROPTEST_RNG_SEED` in the test job make a pull request's result independent of the draw. `.github/workflows/properties.yml` runs the same properties nightly with 8,192 cases from a new seed, waits for `PUBLIC` like every scheduled run ([ADR-101](ADR-101-one-required-check-and-a-private-phase.md)), and keeps the regressions files a failure wrote. A failing seed goes into the property's `proptest-regressions` file, which every run replays first. A product fault a property finds is held by an ignored test that names it and is fixed in its own pull request.

The xorshift tests and the seeded session loops stay as they are: they already name their seeds and scale by an environment variable, and moving them would change no coverage.

## Consequences

- A failure arrives shrunk. Ten bugs planted one at a time, one or more per property, each failed at 256 cases and shrank to its core: one card of two rows and one to three `s` presses or legend clicks for the pane's state, one mouse report for its input, one block, with or without a redraw, for the painter, a one-row intent for the round trip. One of them, a cut one character too long, passed until the intent generator also sent a long text with no space to cut at.
- The round trip found a fault on its first run: a note was kept when every highlight value was left out, so no highlighted mark carried it. It was fixed in its own pull request, and the smallest case the round trip found stays as its seed in `crates/tiles-intent/tests/round_trip.proptest-regressions` and as the regression test `a_note_goes_with_highlight_values_that_are_all_left_out` in `crates/tiles-intent/src/tests.rs`.
- The painter's property found a fault at the nightly count before this merged: a paint put a cursor that waited past the last column to wrap back on that column, so the shell's next character overwrote the last cell instead of starting the next row. It is fixed in its own pull request, PR 62: the property checks every session again, the smallest case stays as a seed in `crates/tiles-cli/proptest-regressions/wrap/paint/tests/properties.txt`, and the test `a_paint_keeps_a_cursor_waiting_past_the_last_column_to_wrap` holds it.
- A pull request runs each property's 256 cases in under a second, the painter's in about 5 s; the nightly 8,192 take about 2.5 minutes, nearly all of it the painter's.
- The same facts of the pane's input and state were also written as tear model tests. They caught the same five planted bugs, shrunk to two or three steps, and nothing the properties missed, at about a hundred times the time per case, so the pane's facts are checked once, here, and tear keeps the agent's stream.
- A saved seed replays only while its generator is unchanged; a change to a generator makes old seeds draw other cases. Each fault found so far is also held by an explicit test.
- ADR-024's "no dependency" holds for the release build only; the test build now has proptest's crates.
