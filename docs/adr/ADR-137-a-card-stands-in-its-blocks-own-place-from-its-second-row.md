# ADR-137: Where no layout is told ahead, a card stands in its block's own place from the block's second row

- Status: Proposed, behind the `compose` feature and `TILES_COMPOSE=1`, as [ADR-100](ADR-100-the-invisible-screen.md) is; amends its hold and reveal; its rule for a notice under the block amended by [ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md)
- Date: 2026-12-08
- Decision: On the invisible screen, a block whose layout cannot be told ahead but that stands whole in view shows its card from its second typed row in the block's own place as the agent lays it out, instead of being held to its last row; by default for Claude Code, Codex and Pi, and for every agent with `TILES_COMPOSE_EARLY=1`

## Context

[ADR-100](ADR-100-the-invisible-screen.md) holds a block while it is typed and opens its rows with the card when its last row lands. The card shown at a block's first row lays the card out at its final place, but only where that place can be told ahead: by default for OpenCode alone, and never for Claude Code, whose input box and status line stand under the block on either screen. That early card was also off unless `TILES_COMPOSE_EARLY=1`.

In recordings of scripted models in kitty, every other agent's first chart left 33 to 39 rows of the conversation blank for 1.39 to 1.45 s before its card (its longest stretch with two or more of the block's rows blank): Claude Code on its main screen and on its alternate screen, Codex and Pi. Blank space over 0.3 s before the first chart is a failure.

## Decision

Where the plan is refused for the screen around a block that still stands whole in view, one of its kind with its card known (a region it cannot tell, a pinned row, a clipped view, an agent not proved for it, a screen that changed), the card shows from the block's second typed row in the block's own place as the agent lays it out (`Scene::first_loose` over `scene::loose`): its typed rows, and as many of the rows to come as the blank room under the block takes. Nothing is foretold, so nothing goes up before the agent takes it there: where there is not room enough, the card stops at the agent's last typed row, over the agent's own lines, and rises with the agent's own scroll. The card enters once, at that first frame. A card whose layout is told ahead keeps it.

The first row alone still waits, because text can yet come beside its token. A block refused for anything else (two blocks of one card, a copy, an unknown card, a block cut by the screen, a scrolled view, a resize, a side panel beside it) is held as before. On a full-screen agent, a notice of the agent's over a line the rows to come would move keeps the block held: the card would otherwise grow with the rows as they are typed ([ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md) shows it so instead). A notice that comes there once the card shows is never moved either: from that frame the card grows with its typed rows alone, over the agent's own screen, and is not given the room under it again.

`TILES_COMPOSE_EARLY` unset now shows Claude Code's, Codex's and Pi's cards in this place. OpenCode's blocks stay held to their last row by default, as before: its card at the first row has known faults with Escape, a drag and the wheel, and its default follows once they are fixed. `1` tells every agent's screen ahead where it can be told and shows the rest in this place; `0` holds every block to its last row, as unset did before.

## Consequences

- On the recorded first charts (Claude Code on both screens, Codex, Pi; `tests/compose_first_row.rs`) no row of the block stands blank, and the card shows 25 to 153 ms after the block's first row. The gate of recorded blocks gives the same counts as before in both modes; its blocks are all OpenCode's and none takes this path, so it shows only that the layout told ahead is unchanged.
- A card taller than the room under it shows only as far as the agent has typed it until the agent scrolls.
- Where the room for the rows to come puts the agent's box lower than the agent has it, as Claude Code's on its main screen, a block that stops short (the person's Escape, or the agent's stall) keeps the box on that row: the card is cut at its typed rows, the agent's own lines take the room as they come, and the box moves with the agent's only once they have taken it all, through the next block's hold and its card too (`Scene::keep_room`, `Scene::keep_box`). A box that grows down into the blank rows under it ends the room: it moves once, to where the agent has it.
- After a resize, the lines that come under a block that ends within 500 ms of the first look at the new size settle as [docs/invisible-screen.md](../invisible-screen.md) has it for a card shown ahead, where the agent's box stands: it stayed on its row when the block last took a row, as a box the agent pins to the foot does (Pi's). The agent's screen drawn for the new size has that box on another row, and shows from that drawing, so the settle's end moves nothing. A box that went down with that row, as Claude Code's with rows free under it, tells that each line under the block moves it: there the settle holds as with no resize (`Stand` in `tiles-term/src/compose/scene.rs`).
- OpenCode by default is as before this decision: every block blank until its last row, over the 0.3 s limit until its early card's faults are fixed.
- OpenCode beside its side panel (over 120 columns), with `1`, still keeps its block blank until its last row, as before this decision. It fails the 0.3 s limit and is follow-up work.
- A full-screen agent's notice over a line under the block, at the block's second row, still keeps that block blank until its last row, as before this decision. It fails the 0.3 s limit; [ADR-141](ADR-141-a-notice-the-room-would-move-makes-the-card-grow-with-its-typed-rows.md) grows the card with its typed rows instead.
- A full-screen agent's notice that comes over such a line once the card shows stops the room under it: the card grows row by row from then on.
- Proved on recordings of scripted models; live runs are owed before the gate of ADR-100 counts it.
