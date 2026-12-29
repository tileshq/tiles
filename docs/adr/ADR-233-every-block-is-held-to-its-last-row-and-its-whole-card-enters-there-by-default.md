# ADR-233: Every block is held to its last row and its whole card enters there, by default

- Status: Accepted; amends [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md) and [ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md)
- Date: 2026-12-29
- Decision: With `TILES_COMPOSE_EARLY` unset, `tiles run` shows no card before its block's last row for any harness: the block is held to that row and the whole card enters there; `1` still shows the card ahead as ADR-137 does

## Context

[ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md) made a card stand in its block's own place from the block's second row, by default for Claude Code, Codex and Pi, so that no block stood blank past [ADR-100](ADR-100-the-invisible-screen.md)'s 0.3 s line. On Claude Code the card then grew from the top down while the agent typed the block, a row at a time where it had no room under the block, as [ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md) has it for a notice. A card growing while it is typed was judged worse than a block held blank and the card arriving whole.

## Decision

`TILES_COMPOSE_EARLY` unset, or any value but `1`, is now `When::Never` for every harness (`early_of` in `tiles-cli/src/wrap/compose/mod.rs`): Claude Code, Codex, Pi and OpenCode. Each block is held to its last row as ADR-100 holds it, and the whole card enters there with its entrance. Nothing else changes: `0` is the same as unset, and `1` tells every agent's screen ahead where it can be told and shows the rest in the block's own place from its second row, as ADR-137 and ADR-141 have it. A person who wants the early card back sets `TILES_COMPOSE_EARLY=1`.

The reason: on Claude Code the card shown from the block's second row grew from the top down while the agent typed the block, and a block held with the card arriving whole is preferred to that. The wait before it is the cost, to be cut by separate work.

## Consequences

- No card grows with its typed rows unless `TILES_COMPOSE_EARLY=1`: ADR-137's card in its block's own place, and ADR-141's rule for a notice the room would move, apply only there.
- The block stays blank until its last row: 1.4 to 2.7 s on recorded first charts (1.39 to 1.45 s, with 33 to 39 of its rows blank, on the four in `tests/compose_first_row.rs`). That is over ADR-100's 0.3 s line, accepted until the separate work to shorten the wait lands.
- The wait is cut by separate work: ADR-234 makes the short block the default, about halving it.
- OpenCode is as it was: held by default before this decision too.
- The recorded-sessions differential holds every block already (it never turns the early card on), so no drawing of it changes.
- Owed: live runs on macOS of the held block and the whole card entering, in Rex with OpenCode, in Warp with Claude Code, and in Ghostty.
