# ADR-238: A card stands whole at the conversation's end when its chart tool returns

- Status: Accepted; amends [ADR-100](ADR-100-the-invisible-screen.md)'s hold and reveal, [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md) and [ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md), whose card shown as its block is typed no longer runs by default, and [ADR-017](ADR-017-early-card-and-entrance.md)'s card shown from its block's first row: it shows before its block
- Date: 2026-12-29
- Decision: On the composed screen, when a chart tool's card comes to the cache, `tiles run` makes the card's place at the conversation's end and shows the whole card there with its entrance, the rows its block will take laid out ahead of the model typing it; the block, typed, takes that place

## Context

A chart tool returns its card to the cache in well under a second. The card could be drawn only on its block's rows, which the model types in its next turn: after its time to the first token, its words before the block, and the block itself. Real OpenCode turns kept the block blank for 7 to 10 s (held to its last row by default). Claude Code, Codex and Pi showed the card from the block's second row ([ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md)), and with the input box at the foot, as in any long chat, it grew from the top down as its rows were typed ([ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md)). The plan told ahead (`predict.rs`) drew the whole card at the block's first row, still a model's turn after the tool returned, and was refused for Claude Code.

A chart asked for in a conversation is to show as the whole card no more than 500 ms after the tool returns, in the conversation's flow, for the first chart and every chart after it in a long chat, on every harness: never growing from the top down, never over text. No wait tied to the block can meet that.

## Decision

The card is placed from its tool's return, not from its block.

- **When.** `tiles run` looks at the card cache every 100 ms (`Pipe::look`, `pipe::POLL`), and at each frame. A card that came is expected (`Scene::expect`) and due: its place is made on the next frame, while the model has written nothing yet.
- **Where.** Each frame, the first due card's place is made on a grid arranged from the agent's own (`compose/ahead.rs`, `Scene::make_ahead`), as the plan told ahead and the held screen already arrange one. The place is under the conversation's last line, over what the agent shows only while it works: Claude Code's spinner and tip lines and its hint over the box, Codex's and Pi's working lines, OpenCode's line under the message it writes (the card stands over it), and the input box. Its rows are the block's rows to come, between the blank rows the agent lays around a block, learned from the agent's last block (`Lay`). Pi draws the block's fence shut as soon as the model opens it; the rows go inside it.
- **Room.** The rows come from the blank rows under the place, then from the blank rows at the screen's foot, then from moving the conversation up, its top lines leaving the view as the agent's own scroll will take them. No row of text is ever covered, and the agent's box and the lines under the place keep their order.
- **Before the block.** The place is made again from the agent's grid every frame: what the agent writes at the conversation's end goes over the card, and the card stays at the end. A turn that ends with no block (Escape, or a model that writes none) leaves the card under the line it stood under, once the agent has shown no sign of working for a second; what comes next goes under it, and the card scrolls away with that line.
- **The block.** A block part typed takes its rows to come under its typed rows; once the block is whole, the agent's own grid is shown, the card on its rows. The entrance plays once, at the first frame.
- **Refused.** Where the place cannot be told, no place is made, the trace says `ahead: <why>`, and the block is held to its last row and shown whole, as `TILES_COMPOSE_EARLY=0` holds every block. The reasons: the agent's view is scrolled up (Tiles' own scroll, or Claude Code's "Jump to bottom", Codex's "Back to bottom"), no input box of a known shape, two blocks typed at once, a copy of the card on the screen, or a screen under 6 rows. A card whose line went off the top is no longer due.
- **Side panel.** OpenCode's side panel over 120 columns stands right of the conversation's edge: only the rows left of it move, and its own cells stay on their rows.
- **Switches.** `TILES_COMPOSE_EARLY` unset or `1`: the place is made at the tool's return for every agent. `0`: every block held to its last row and shown whole. Neither runs [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md)'s card grown with its typed rows any more.

## Consequences

- On recorded sessions of every agent (`tests/compose_arrives_whole.rs`), each with its block typed at once and 7 s after the tool returned, every card is whole within 500 ms of its tool's return, and no frame shows a card in part, over a line of text, a line twice, or a card that moves without the lines over it.
- The text over a card moves up ahead of the agent's own scroll: the conversation's top lines leave the view a turn earlier than the agent would take them. Tiles' scroll memory (Claude Code on its main screen) keeps them, in order.
- A block typed where the place was not, as when the model's words are taller than the room, makes the conversation settle once around the card; the card keeps its rows.
- A wrong guess of a harness's layout costs a settle of the text, never a covered line: every placement is checked against the agent's grid each frame.
- On the 78 recorded `OpenCode` sessions of the composed-screen gate (`TILES_ARRIVE_LOGS`), every card is whole within 100 ms of its record, none over text, none shown twice, none jumping; the frames in part and off their row left there are the same frames main shows, from a jump planted in the agent's screen, a card taller than a shrunk view, or one scrolled past the top.
- A block row typed whole with the agent's text beside it stays the text's (ADR-100), the card's rows to come go under it, and a row half typed under it is the next row, so the card stands where it will once the block is typed.
- tear's composed-screen model places a card at its tool's return in a share of its trials (`placed-at-its-tools-return`, [ADR-208](ADR-208-tear-model-tests-move-to-v0-4-0-and-require-cover.md)), and pins the first fault it found: a card shown twice when the block's first row was half typed through a resize.
- Live runs on a Mac (OpenCode in a plain tab and behind a terminal multiplexer, Claude Code in four terminals) are owed before this is called done.
