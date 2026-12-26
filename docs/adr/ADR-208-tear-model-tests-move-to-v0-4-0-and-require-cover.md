# ADR-208: The tear model tests move to tear v0.4.0 and require cover of what their pinned faults need

- Status: Accepted; amends [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md)'s pinned commit
- Date: 2026-12-26
- Decision: `tear-host` and the `tear` command are pinned to tear's v0.4.0 release (`5826b5cf4a0fd8bbbca91c3977c6ddde7ec1e434`), and each tear model labels, in its `check`, the shapes its pinned faults need and declares them as `cover`, so a run whose trials stop reaching one fails

## Context

[ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md) pinned tear to `d1cb0933`, the `dev` head on 2026-12-14. tear released v0.4.0 two days later, 39 commits on. Most of them are for its TypeScript, Swift and Kotlin hosts and its browser and Cloudflare runners. Those that reach a Rust host and `tear test` are: the step scheduler keeps its state across the turns of one step; a host refuses a partial round and a send out of order; `-0.0` goes on the wire as `0`; a host's app need not be `Send`; shrinking stops a stream pass after a truncating candidate and keeps guided shrinking within its trials; `--max-steps` past what a replay token can hold is refused; and a test may now collect labels in `check` and declare `cover`.

A pinned token guards the fault it found, replayed step for step. The pull request's budget, 300 trials from seed 1, guards only what those trials reach, and nothing says what they reach. A change to a model's actions, their weights or its start can stop the trials reaching the shape a fault needs (an early card resized, two servers working in one step, a save stamped with the wall clock set back) and every run still passes.

## Decision

**The pin.** `crates/tiles-term/Cargo.toml`, `crates/tiles-cli/Cargo.toml`, Cargo.lock and `TEAR_REV` in `.github/workflows/ci.yml` name `5826b5cf4a0fd8bbbca91c3977c6ddde7ec1e434`, the v0.4.0 tag, a release rather than a branch head. Cargo.lock changes only the `tear-host` and `tear-protocol` sources; they use nothing new.

**Labels and cover.** Each model's host records what a step reached, and its `check` collects it with `World::collect`. Each test's `TestInfo.cover` names the labels its pinned faults need and the share of the passing trials that must reach each. tear reports every label with its count, its share and a witness token that reaches it, and fails the run with exit 1 when a requirement is not met.

| Test | Label required by `cover`: share reached by seed 1's 300 trials, share required |
|---|---|
| `terminal-stream` | `read-inside-a-piece` 100%, 50%; `agreed-after-a-cut` 99%, 50%; `theme-told` 15%, 5% |
| `composed-screen` | `shown-ahead` 71%, 35%; `resized-while-ahead` 51%, 25%; `kept-at-a-resize` 38%, 15%; `given-up-at-the-stall` 56%, 25%; `redrawn-for-a-new-size` 99.7%, 50%; `wheeled` 100%, 50% |
| `mcp-wire` | `servers-at-once` 39%, 20%; `theme-sets-at-once` 1%, once; `cut-off-with-replies-owed` 20%, 10%; `card-answered` 29%, 15% |
| `card-relay` | `stamped-set-back` 44%, 20%; `told-new` 47%, 20%; `told-drawn-again` 2.7%, once; `settled-with-a-card` 30%, 15% (measured on the narrowed label, a card of this session `Due::Now`, at v0.4.0, seed 1, 300 trials) |

Each share required is about half what the pull request's budget reaches; a shape it reaches in a few trials is required once.

Each model collects only the labels its cover names; a `settled-with-a-card` settle is one whose check had a card of this session due to be listed. The labels change no choice, so the trials a seed draws are the ones it drew before them.

## Consequences

- On main `3ec0722ae`, run once under each pin, the 12 tokens then pinned replay on v0.4.0 as on `d1cb0933`, step for step with the same replies and snapshots, and the four budgets of 300 trials take the same steps (12,000, 23,812, 3,294 and 12,000), mask the same trials and end on the same trial. The labels change no choice.
- Nine faults put back one at a time (ADR-147's two, the fixes of #239, #274, #276, #277 and #112 taken out, and two of `mcp-wire`'s own settles taken out) give the same result under both pins: each is caught by the same tokens and budgets with the same failure, or, for #274's fault and the two settles, missed by both. Under v0.4.0 the theme fault also leaves `theme-told` unmet.
- A model change that stops reaching a required shape fails CI's budget run, and the report names the shortfall.
- A requirement is a plain observed share with no statistical slack, so each is set well under what seed 1's 300 trials reach.
- tear's `dev` branch has gone on since v0.4.0; the next move is to its next release, in a pull request of its own that shows the same.
- Related: [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md), [ADR-184](ADR-184-the-tear-models-host-runs-its-own-unit-tests.md).
