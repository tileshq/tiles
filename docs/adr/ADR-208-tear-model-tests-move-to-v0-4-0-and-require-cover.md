# ADR-208: The tear model tests move to tear v0.4.0 and require cover of what their pinned faults need

- Status: Accepted; amends [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md)'s pinned commit
- Date: 2026-12-26
- Decision: `tear-host` and the `tear` command are pinned to tear's v0.4.0 release (`5826b5cf4a0fd8bbbca91c3977c6ddde7ec1e434`), and each of the four tear models it then pinned labels, in its `check`, the shapes its pinned faults need and declares them as `cover`, so a run whose trials stop reaching one fails; the two frame-bound models of [ADR-209](ADR-209-frame-bounds-are-model-tested-in-bytes-pictures-cards-and-memory-held.md) declare none yet

## Context

[ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md) pinned tear to `d1cb0933`, the `dev` head on 2026-12-14. tear released v0.4.0 two days later, 39 commits on. Most of them are for its TypeScript, Swift and Kotlin hosts and its browser and Cloudflare runners. Those that reach a Rust host and `tear test` are: the step scheduler keeps its state across the turns of one step; a host refuses a partial round and a send out of order; `-0.0` goes on the wire as `0`; a host's app need not be `Send`; shrinking stops a stream pass after a truncating candidate and keeps guided shrinking within its trials; `--max-steps` past what a replay token can hold is refused; and a test may now collect labels in `check` and declare `cover`.

A pinned token guards the fault it found, replayed step for step. The pull request's budget, 300 trials from seed 1, guards only what those trials reach, and nothing says what they reach. A change to a model's actions, their weights or its start can stop the trials reaching the shape a fault needs (an early card resized, a wide character cut between two reads, a save stamped with the wall clock set back) and every run still passes.

## Decision

**The pin.** `crates/tiles-term/Cargo.toml`, `crates/tiles-cli/Cargo.toml`, Cargo.lock and `TEAR_REV` in `.github/workflows/ci.yml` name `5826b5cf4a0fd8bbbca91c3977c6ddde7ec1e434`, the v0.4.0 tag, a release rather than a branch head. Cargo.lock changes only the `tear-host` and `tear-protocol` sources; they use nothing new.

**Labels and cover.** Each model's host records what a step reached, and its `check` collects it with `World::collect`. Each test's `TestInfo.cover` names the labels its pinned faults need and the share of the passing trials that must reach each. tear reports every label with its count, its share and a witness token that reaches it, and fails the run with exit 1 when a requirement is not met.

| Test | Label required by `cover`: share reached by seed 1's 300 trials, share required |
|---|---|
| `terminal-stream` | `wide-character-cut` 2.3%, once; `agreed-after-a-wide-character-cut` 1.7%, once; `theme-told` 15%, 5% |
| `composed-screen` | `shown-ahead` 71%, 35%; `resized-while-ahead` 51%, 25%; `kept-at-a-resize` 38%, 15%; `given-up-at-the-stall-after-a-resize` 36%, 15%; `redrawn-for-a-new-size` 99.7%, 50%; `wheeled-over-a-block` 99.7%, 50%; `placed-at-its-tools-return` 17% (13% on seed 2), 8%, added by [ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md) |
| `mcp-wire` | `died-with-replies-owed` 12%, 5% |
| `card-relay` | `stamped-set-back` 44%, 20%; `told-new-after-a-set-back` 10%, 5%; `settled-with-a-card` 30%, 15% |

The shares are measured on the labels as narrowed below, at v0.4.0, seed 1, 300 trials, on main `6be42df94`, and are the same on main `45091a40`, the newest main measured here. CI's budget run checks them, and every pinned token, on the main each pull request is merged with, and fails when a share falls under its requirement. Each share required is about half what the pull request's budget reaches; a shape it reaches in a few trials is required once.

Each label counts only the shape its pinned fault needs: a read that ends inside a wide character with autowrap off, and the two sides compared after one; a redraw for a size the agent had not drawn for; a wheel once the agent has begun its block or the fence that opens it; a stall given up after a resize while the card was ahead; an agent that dies, not one gone deaf, with replies owed; a card told new after a save stamped with the clock set back; and a settle whose check had a card of this session due to be listed. The two pinned `mcp-wire` tokens guard the fault of two servers carrying out theme sets in one step: seed 1's 300 trials reach that shape once and seeds 2 to 5 not at all, too rare for cover at the pull request's budget. The labels change no choice, so the trials a seed draws are the ones it drew before them.

**The frame-bound models.** `screen-frames` and `pane-frames` ([ADR-209](ADR-209-frame-bounds-are-model-tested-in-bytes-pictures-cards-and-memory-held.md)) came to main under `d1cb0933`. Here they take only v0.4.0's new `TestInfo` field, as `cover: None`, and collect no labels. The shapes their planted faults need have not been measured, and `pane-frames` runs 60 trials on a pull request, so a share required of it would rest on a few trials; their cover is left to a change of its own.

## Consequences

- On main `3ec0722ae`, run once under each pin, the 12 tokens then pinned replay on v0.4.0 as on `d1cb0933`, step for step with the same replies and snapshots, and the four budgets of 300 trials take the same steps (12,000, 23,812, 3,294 and 12,000), mask the same trials and end on the same trial. The labels change no choice.
- Nine faults put back one at a time (ADR-147's two, the fixes of #239, #274, #276, #277 and #112 taken out, and two of `mcp-wire`'s own settles taken out) give the same result under both pins: each is caught by the same tokens and budgets with the same failure, or, for #274's fault and the two settles, missed by both. Under v0.4.0 the theme fault also leaves `theme-told` unmet.
- On main `6be42df94`, with the labels as narrowed here, the 23 tokens then pinned (19 in `replays.txt`, 4 in `mcp-replays.txt`) replay on v0.4.0, and the four budgets meet every requirement with the shares in the table, in 12,000, 23,812, 3,300 and 12,000 steps, `held-box-from-the-old-size` masked three times as before. `mcp-wire` takes 3,300 steps, not 3,294, because #291 gave its chart-row message a title.
- On that main the nine faults and #308's, put back one at a time on v0.4.0 (the fixes of #274, #276 and #277 taken out by one line each, as their code now stands), give: ADR-147's two caught as before (the wide-character one by its token and the budget, the theme one by the budget), #239's by its two tokens and the budget, #276's by two tokens, #277's by five tokens, #112's by its token and #308's by its three tokens; #274's and the two settles are missed, as before. #277's fault no longer fails the budget, and it does not under `d1cb0933` either: same tokens, same 23,812 steps.
- On main `45091a40`, which brought ADR-209's `screen-frames` and `pane-frames` and their 17 tokens under `d1cb0933`, the 40 tokens then pinned (28 in `replays.txt`, 12 in `mcp-replays.txt`) replay on v0.4.0, and the five budgets pass: the four above with the shares in the table in the same steps, `screen-frames` in 18,000 steps and `pane-frames`, at 60 trials, in 1,440, as both take under `d1cb0933`.
- ADR-209's eleven faults kept in its lab, put back one at a time on that main, fail the same fact in seed 1's budget and the same pinned tokens under both pins: A `a-rewritten-row-writes-a-row` (three tokens), B `memory-held` (one), K `kept-lines` (one), S1 `a-scroll-asks-for-no-row-in-view` (one), C `a-held-tile-frame-draws-nothing` (one), D `a-frame-draws-only-cards-in-view` (five), E `memory-held` (one), W1 `a-frame-draws-only-what-changed-or-came-into-view` (one), P1 `card-bytes` (two), P2 `frame-bytes` (all eight) and L `a-new-width-changes-only-its-line` (four). Its cut-protocol fault was planted by hand and not kept; its token replays.
- A model change that stops reaching a required shape fails CI's budget run, and the report names the shortfall.
- A requirement is a plain observed share with no statistical slack, so each is set well under what seed 1's 300 trials reach.
- tear's `dev` branch has gone on since v0.4.0; the next move is to its next release, in a pull request of its own that shows the same.
- Related: [ADR-147](ADR-147-model-tests-run-under-tear-pinned-to-one-commit.md), [ADR-184](ADR-184-the-tear-models-host-runs-its-own-unit-tests.md), [ADR-209](ADR-209-frame-bounds-are-model-tested-in-bytes-pictures-cards-and-memory-held.md).
