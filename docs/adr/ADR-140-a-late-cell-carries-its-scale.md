# ADR-140: A cell size answered after the server's start reaches it with the scale the answers prove

- Status: Accepted; amends [ADR-108](ADR-108-the-scale-is-what-the-terminal-proves.md), whose scale reached the server only from the first round
- Date: 2026-12-02
- Decision: On the invisible screen, when the terminal answers its cell size only after the MCP server has started, the session's file gives the server the scale the first round's answers prove with that late cell, beside the cell, so a 1x display whose cell came late draws the card an answer in time draws

## Context

ADR-108 gives the server `TILES_SCALE` from what the terminal proves, worked out from the first round of answers when `tiles run` starts the harness. A terminal whose `CSI 16 t` answer misses the first round has its cell asked again by the invisible screen, which writes the late cell to the session's file (`cols rows WxH`, read by `serve::late_cell`). No scale went with it, and the server had been started with none, so it kept 2. kitty 0.32.2 proves its scale from its cell height against its font size and foot from its reply against its window: both need the cell. So a 1x kitty or foot whose cell came late drew every card twice its size, the fault ADR-108 cures, on the route a slow terminal takes (found by reading the code, 2 December).

## Decision

- `life::CellSize::Late` carries the scale, and the session's file writes it as a fourth field, `cols rows WxH s`, only where it is proved: the server reads the file as before where it is not.
- `Composed::late_scale` is `detect::scale` over the first round's answers with the late reply in place of the missing one and the window's cell, as `tiles run` works it out at the start; none where the server has a scale from its start, the first round's or the person's `TILES_SCALE`.
- **Worked out once.** A later answer, after a font change or on another display (ADR-107), keeps the scale told with the first late cell, as ADR-108's is asked once: kitty 0.32.2 proves it from the font size it answered at the start, which a zoom does not change.
- `serve::late_cell` takes a whole scale from 1 to 4 in the fourth field into the look with the cell.

## Consequences

- kitty 0.32.2's recorded 1x answers with the cell only in the second round draw the first card with the rows of the same answers in time (`crates/tiles-cli/tests/compose_late_scale.rs`).
- A session whose first round proved the scale writes none to the file: its later cells, after a font change or on another display, are drawn at the scale it started with, as before.
- Main's wrapper, without the invisible screen, asks no second round and writes no cell; a terminal whose cell misses its first round there keeps the server's default cell and scale, as before.
