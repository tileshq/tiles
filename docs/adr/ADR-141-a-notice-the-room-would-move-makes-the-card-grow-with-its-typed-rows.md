# ADR-141: A notice the room under a card would move makes the card grow with its typed rows, never hold its block blank

- Status: Accepted; amends [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md); amended by [ADR-238](ADR-238-a-card-stands-whole-at-the-conversations-end-when-its-chart-tool-returns.md): a card shown from its tool's return never grows with its typed rows
- Date: 2026-12-08
- Decision: Where the room a card with no plan takes for its rows to come would move a full-screen agent's notice, at the card's first frame, at the frame its plan fails or at any frame after, the card grows with its block's typed rows alone from that frame on, over the agent's own screen; the block is never held blank for it

## Context

[ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md) shows a card in its block's own place from the block's second row where no layout is told ahead: the block's typed rows, and the rows to come in the blank room under it. On a full-screen agent a notice of the agent's at the right of a line under the block, as on a status line, would move down with that line and stand rows below where the agent drew it. ADR-137 held such a block blank to its last row instead. In a scripted sequence of a full-screen agent with a notice under the block, the block stood blank for 900 ms, three times the 0.3 s limit.

A card shown ahead whose plan then fails is laid out the older way: the rows to come under the block, and the conversation lifted for the rest. That layout was never checked for a notice. In a scripted OpenCode sequence, a notice at the right of the line under the block was drawn 17 rows below where OpenCode drew it, from the frame it came to the block's last row.

## Decision

Every layout of a card no plan is shown for is checked for a notice of the agent's that it would move from the line the agent drew it over (`moves_notice`): the card's first frame in its block's own place, the frame its plan fails, and every frame after. Where one would move, the card grows with the block's typed rows alone from that frame on, over the agent's own screen, and is not given the room again: no row of the block is blank past its first, and the notice stays where the agent drew it. The card enters once, at its first frame, as before. The check is on full-screen agents alone: on the main screen a line's text moves with the line.

## Consequences

- A block with a notice under it at its second row shows its card on its typed rows from that row, as every other block of ADR-137 does; it is no longer held to its last row.
- Such a card grows row by row while its block is typed, rather than standing whole in room taken under it.
- A card whose plan failed shrinks to its typed rows in the frame a notice would be moved, and the conversation the older layout had lifted goes back to where the agent has it. The card is whole again at its last row.
- A notice over a row of the block itself parts the block: the card is drawn round that row, the agent's, as at its last row.
- The gate of recorded blocks and the synthetic logs give the same counts as before in both modes, and the recorded first charts (Claude Code on both screens, Codex, Pi) and OpenCode's recordings are unchanged: none has a notice that the room would move.
