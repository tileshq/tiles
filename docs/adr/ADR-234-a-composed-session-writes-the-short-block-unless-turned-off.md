# ADR-234: A composed session writes the short block unless `TILES_COMPOSE_SHORT=0`

- Status: Accepted (decided on 29 December 2026, to ship once one live row per harness passes)
- Date: 2026-12-29
- Decision: In a composed session `tiles run` asks its chart server for the short block unless `TILES_COMPOSE_SHORT=0`; a session that is not composed is told nothing, as before

## Context

A card arrives once its block is typed: where the block is held to its last row, the wait is the model typing it. A block's long form is one 19-character token a row, `[tile:5fab86 02/22]`, about 11 model tokens, since the id and the numbers split into many. Measured in recorded sessions, OpenCode types such a row in 57-77 ms and Claude Code in 65-100 ms, so a 22- to 41-row card waits 1.7-2.7 s.

The short block (`tiles_term::block::short_lines`) is already read by the invisible screen and was asked for only behind `TILES_COMPOSE_SHORT=1`: the whole token on the first row, every eighth row after it and the last, and `[t02]` on the others. Only the invisible screen reads it: its memory terminal writes each short row back as the token it stands for (`compose/short.rs`), so the scene, the hold, the card's place and its entrance read one form. A short mark no whole token vouches for is blank, and one alone in text is left alone. Every session in a terminal is composed ([ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)), so every session that draws a card can read it.

The owner asked for the wait to be cut with no compromise on speed, performance, user experience or security, and decided on 29 December that the short block becomes the default together with holding a block to its last row.

## Decision

- **Short by default where the screen is composed.** `tiles_mcp::block_env` sets `TILES_SHORT_ROWS=1` for the server of a composed run unless the person set `TILES_COMPOSE_SHORT=0`; any other value, and unset, is on. A composed run that draws each card as text gets it too: the same memory terminal reads its block.
- **The opt-out stays.** `TILES_COMPOSE_SHORT=0` gives the long block, one whole token a row, and takes back an inherited `TILES_SHORT_ROWS`.
- **Nothing else changes.** A session that is not composed is told nothing and writes the long block with its title, as before. The reading side is untouched: it has always read both forms.

## Consequences

- The model types about half as much. Per block, a composed run's long form against its short form (bytes as typed with each row's newline; tokens an upper bound by pre-tokenisation, since no tokenizer runs on fm-vps): 22 rows, 440 against 188 bytes (−57%) and about 264 against 138 tokens (−48%); 41 rows, 820 against 330 bytes (−60%) and about 492 against 247 tokens (−50%). At the measured rates the 22-row wait goes from 1.25-1.69 s to about 0.66-0.89 s at OpenCode's rate and from 1.43-2.20 s to about 0.75-1.15 s at Claude Code's.
- A model copies `[tNN]` rows where it copied whole tokens. That has been tested only against scripted models, so the change ships only once one live row per harness passes: Claude Code, OpenCode, Codex and Pi, each drawing a chart on this build with `TILES_COMPOSE_SHORT` unset and with it `0`, the card arriving whole and in its place, and the time from the block's first row to its last measured.
- A session that gives up its composed screen shows the harness's own text, a short block's `[tNN]` rows as a long block's tokens before.
- Tests: `a_composed_run_writes_the_short_block_unless_turned_off` and `only_a_composed_run_asks_for_the_bare_block_and_no_run_inherits_it` in `crates/tiles-mcp/src/card/tests.rs`; `crates/tiles-term/tests/compose_short_block.rs`, which types a 22- and a 41-row block a row every 70 ms on Claude Code's, OpenCode's, Codex's and Pi's screens, long and short, under every early-card setting, and holds that the two show the same frames at the same times, and that a short block held to its last row shows no mark and enters whole in its own place; `crates/tiles-term/src/compose/short_tests.rs` for the memory terminal's reading.
- Related: [ADR-052](ADR-052-block-inside-a-tiles-fence-again.md), [ADR-120](ADR-120-a-block-as-tall-as-the-view-is-held-to-its-last-row.md), [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md), [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md).
