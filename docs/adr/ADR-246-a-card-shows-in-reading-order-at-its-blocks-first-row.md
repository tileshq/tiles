# ADR-246: A card shows in reading order, at its block's first row

- Status: Accepted (31 Dec 2026, the preferred option for fault F5); amends [ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md)'s "When" and "Before the block"
- Date: 2026-12-31
- Decision: In `tiles run`, a due card's place is made on the frame where a row of its block is first on the agent's screen, not at its tool's return. The card shows whole there, with the rows still to come laid ahead, after the words above its block and before the words under it.

## Context

[ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md) shows a card whole at the conversation's end as soon as its chart tool returns. The model then writes the words that go above its block. With `OpenCode` they always come after the tool's return. On OpenCode 2.6.6 with its free model, in 4 charts of 5, the model wrote no words before the tool call. So the place made at the return is a guess, and the card moves each time a line lands over it. In Rex it moved down 2 rows, then 1. Reading order is wanted instead: the words first, then the chart, then the words under it.

Measured on real OpenCode in kitty: a block's first row is typed 13-125 ms after the last word above it. That row is the first sure sign that those words are in place. It comes 3.0-12.9 s after the tool returns (5 free-model charts), which is the model's time to its first token plus its words.

## Decision

- **When.** `Scene::reading_order(true)`: a card that is due (its tool returned) gets no place while no row of its block has been on the agent's screen. On the frame its first row lands, ADR-238's part-typed path makes its place: the card is whole on its block's rows, its rows still to come laid ahead, the room made as ADR-238 makes it. `tiles run` turns it on.
- **Before the block.** Nothing of the card shows and no row is held blank. The agent's own screen stands as it is while the model works and writes the words above.
- **A turn with no block** shows no card. With ADR-238 the card stayed under the line it stood under.
- **Due no more.** A due card none of whose block's rows has been on the agent's screen is due no more once the agent's turn is over with no block: the person pressed Escape before it, the model wrote none, or it typed the block under a misspelled id. Once the agent has shown no sign of working for a second (ADR-238's `TURN_IDLE`), the card leaves the cards due and the cards expected. While the agent shows it is working, as through the model's 3-13 s before its first token, the card stays due; so it does while any agent asks the person to allow a tool (`OpenCode`'s ask on its box's rows, Claude Code's "Do you want to proceed?" or Codex's "Would you like to run the following command?" over its "1. Yes"), its turn going on, and while the view is held off the conversation's end (Tiles' scroll, the agent's scrolled mark, the person's wheel), where the line that shows the agent working may be off the view. So a later turn with no chart reads nothing ahead and holds no row for a card.
- **Off** (`reading_order(false)`, the scene's default): ADR-238's place at the tool's return. The scene's own tests of that path keep it.

## Consequences

- The card shows when the words above its block are in place, 3-13 s after its tool returns on OpenCode's free model, instead of about 0.1 s. Nothing is reserved meanwhile, and this is not the 7-10 s blank of a held block: from its first row on, the block's rows are the card's.
- No line lands over a card after it shows, so the card never moves under the line it first stood under. It still moves with the whole conversation when the agent scrolls, as the words under it come.
- `tests/compose_arrives_whole.rs` `a_card_shows_in_reading_order_and_never_moves_under_its_text` runs an OpenCode-shaped turn (the tool returns, the words stream over the block 2.5 s later, then the block, then words under it) on the kitty placeholder, placeholder steps, pre-cut (Rex, Warp, WezTerm, VS Code) and sixel sinks. On main the card shows 100 ms after its tool returned and slides from 2 to 4 rows under its line. In reading order it shows at its block's first row, whole, and never slides. The judges there read the scene's bands on each sink, and on the pre-cut sink also the frame's bytes: no picture is placed before the block's first row.
- `TILES_ARRIVE_READING=1` runs that file's other judges in reading order.
- `compose/scene_tests.rs` plays each turn with no block, then a turn with no chart, and checks that the card is due and expected no more, no row is read ahead and no blank row or `[` is held (`a_card_whose_turn_is_stopped_before_its_block_is_due_no_more` and its two siblings). `a_card_stays_due_through_a_long_think_before_its_first_token` keeps the card due through a 3 s and a 13 s think, `a_card_stays_due_while_the_view_is_up_in_a_think` through a think with the view scrolled up, and `a_card_stays_due_while_opencode_asks_to_allow_a_tool` and its Claude Code and Codex siblings through a 3 s ask.
- This decision does not change the entrance. Where the entrance plays at a card's first place, that place is now the block's first row.
