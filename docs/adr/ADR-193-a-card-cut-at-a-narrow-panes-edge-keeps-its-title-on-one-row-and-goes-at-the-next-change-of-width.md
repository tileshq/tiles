# ADR-193: A card cut at a narrow pane's edge keeps its title on one row and goes at the next change of width

- Status: Accepted; amends [ADR-189](ADR-189-a-narrowing-that-rewraps-a-placeholder-card-deletes-its-picture.md)'s "Nothing is sent at a widening"; the painter it changed went with [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md), whose composed screen shows a card wider than the conversation whole in the columns the conversation has, down to 30, and draws it again for them, so a split opened beside a card leaves it neither cut at the edge nor blank (`crates/tiles-cli/tests/compose_drag.rs`)
- Date: 2026-12-24
- Decision: On the placeholder route's main screen, a block whose first row the terminal wrapped draws its card's first row on the last row the title goes on to, and a card drawn cut at the screen's right edge has its picture deleted at the next change of width

## Context

On the placeholder route (kitty, Ghostty and iTerm2) a card wider than the conversation shows its left part, cut at the edge ([ADR-020](ADR-020-dashboards.md)). Since ADR-189, a narrowing past a card on the main screen deletes its picture, and the card is drawn again only where the harness writes its block again.

The Mac pass of 24 December 2026 (Ghostty 1.4.0) ran a quiet harness that prints its block again on a key. In a 100-column window with an 82x23 card it opened a split beside the card, then printed the block again into the 49-column left pane. The block's first row, the token and the card's title, 56 columns, went on over the row under it (`...rose ever` / `y month`), and the block's other rows followed. The painter grouped the first row apart from the rest, so the card was drawn from its second row, its left 49 columns, under the two title rows. In a 120-column window (an 88x23 card, a 59-column pane) the title fitted and the card was drawn whole, cut at 59 columns. In both, the cut card stayed after the split closed: a widening deleted nothing, and the terminal moved the card's cells as it put the wrapped rows back together.

## Decision

- The left-part rule stands: a card wider than the pane shows its left part, cut at the pane's edge (ADR-020).
- On the main screen, a first block row that the screen model shows wrapped onto the rows under it is drawn on the last of them (`Painter::under_title`). The card's first row covers the title's end, so the title shows on one row, cut at the edge, and the card stands whole over its block, each of its other rows on its token's row. The wrapped rows count as the title's only when the row under the last of them holds the block's second row, its token in the same column. A harness that writes on past the first row's end wraps that row too, with its own text on the rows under it; there the card's first row stays on its token's row, and the harness's text shows.
- The painter notes each image a copy of which it drew narrower than its card and up to the screen's right edge (`Painter::edge_cut`). At any change of width, a widening too, those pictures are deleted with the deletes ADR-189 makes at a narrowing (`Painter::rewrap`). The model forgets the card's rows as ADR-189 says, so the card is drawn again only where the harness writes its block again, under a new image id.
- A card cut at a side panel or at text beside its block is not noted: it does not reach the screen's edge.
- The alternate screen, the pre-cut route and the sixel route are unchanged.

## Consequences

- In the pane, the title's end past the pane's edge is hidden under the card's first row; after the split closes the title row reads as cut there.
- After the split closes, the cut card's place stays blank until the harness writes its block again, as ADR-189's trade-off already has it for a card a narrowing cut.
- Tests: `wrap::paint::tests::reflow` writes a block again into a 49-column pane of a 100-column window with an 82x23 card, and into a 59-column pane of a 120-column one with an 88x23 card, and fails when the title shows on two rows, when the card is not whole over its block as wide as the pane, and when the cut card stays, or is drawn again, once the window widens back.
- Tests: `wrap::paint::tests::properties` holds a session whose harness writes a line on from the end of a block's first row, and fails when the card's first row covers that line.
