# ADR-230: After a give-up, the session's later cards take the text route

- Status: Accepted; amends [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)'s giving up, whose pass-through left later blocks' rows raw on the screen
- Date: 2026-12-29
- Decision: When the composed screen gives a session up, `tiles run` leaves a file for that session in the cache, and the session's server answers every later chart on the text route, with no block, the PNG's path and one line telling the model that cards are no longer drawn; the harness's bytes still pass through untouched

## Context

Under [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md), a session the composed screen gives up on is passed through: the harness's bytes reach the terminal untouched and no card is drawn. Its MCP server was never told. It kept the block route (`TILES_DRAW=block`) it started with, so each later chart's result still asked the model to copy a block that "the terminal draws the chart in place of". Nothing drew over it any more, so the reply's ```` ```tiles ```` fence and its `[tile:…]` rows showed on the screen as raw text.

## Decision

- **The wrapper leaves a mark.** As it gives up, before it hands the terminal back, `tiles run` writes `gave-up-<session>` into the session's cache folder, beside the `cols-<session>` file the server already reads ([ADR-020](ADR-020-dashboards.md)). `<session>` is the session's token, `TILES_SESSION`. The file is removed when the session ends.
- **The server reads it on every chart.** A chart made for a session whose mark is there, on the block route, is answered as on the text route: no block, the PNG's path to give, and the text route's reply note, since the person sees no chart. The result's notes open with one line telling the model that Tiles stopped drawing cards in this terminal for the rest of the session, so it writes no ```` ```tiles ```` block for this chart or any later one. That line is the only reason given: the result does not also say the terminal shows no pictures, which is false where a give-up happens. The same holds for `tiles card`, which Pi's extension calls, for `tiles open` run inside the session, and for a card asked for the pane and drawn inline instead ([ADR-203](ADR-203-the-chart-tools-pane-key-draws-straight-into-the-pane.md)). Another session's mark changes nothing, and nor does a server of no session.
- **The pass-through stays untouched.** Nothing is taken out of, or changed in, the harness's bytes after a give-up.

## Consequences

- A chart made after a give-up puts no `[tile:…]` row on the screen. `a_chart_after_a_give_up_puts_no_token_on_the_screen` in `crates/tiles-cli/tests/compose_pty.rs` checks it end to end, `a_chart_after_the_composed_screen_gave_up_takes_the_text_route` in `crates/tiles-mcp/src/server/tests.rs` checks the server's half, and `open_after_the_composed_screen_gave_up_writes_no_block` in `crates/tiles-cli/tests/open.rs` checks `tiles open`.
- **Known limit.** Blocks from before the give-up are left as the harness wrote them. Where the harness draws them again after the give-up, as Claude Code does when it repaints its transcript on a resize, their rows show raw. Hiding them would mean changing the bytes passed through, which this record keeps untouched.
- The instruction the session got at its start still describes the block route. The note on each later result is what tells the model otherwise.
