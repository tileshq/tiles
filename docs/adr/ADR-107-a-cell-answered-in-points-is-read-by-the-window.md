# ADR-107: A cell size a terminal answers in points is read in device pixels from its window

- Status: Accepted; its "no new question is asked" is superseded by [ADR-108](ADR-108-the-scale-is-what-the-terminal-proves.md), which asks kitty's dots per inch and `ReportCellSize` for the display's scale
- Date: 2026-12-02
- Decision: A `CSI 16 t` reply is taken as device pixels unless the window's own pixel cell (`TIOCGWINSZ` over rows and columns) is 1.5 to 4 times as large both ways; then the reply was in points, as iTerm2's on a Retina display, and the cards are drawn for the window's cell, while the terminal's own reply still answers the agent
- Supersedes: [ADR-025](ADR-025-warp-cell-size-rows-and-laptop-check.md)'s rule that the `CSI 16 t` reply is taken as device pixels as it is

## Context

The Mac pass of 2 December ran live iTerm2 3.7.9 on a Retina display. It answers `CSI 16 t` with `ESC[6;13;7t`, a cell of 7 by 13 points, while its window reports 1680 by 1040 device pixels over 120 columns and 40 rows: 14 by 26 a cell. ADR-025 takes the reply as device pixels, and the MCP server reads `TILES_CELL_PX` at scale 2, so it laid every card out for a cell 6.5 CSS pixels tall. A column card came out 80 by 56 cells in a 40-row window, and the compare chart and the four-chart card were refused as taller than 99 rows. Main had the same rule since v0.2. The pty stand-ins answered `6;34;16`, as a terminal in device pixels does, so no test here saw it.

ADR-025's threshold, a cell under 10 CSS pixels tall at scale 2 read as points, cannot be put on the reply: kitty, Konsole and foot answer 9 by 18 device pixels under Xvfb, which it would double. What tells points from pixels is the window. The terminals recorded answering in device pixels (kitty 0.32.2 and 0.51.1, WezTerm 20240203, Konsole 23.08.5, foot 1.16.2, Ghostty 1.4.0 on the Retina Mac) give the same cell in their window; iTerm2 gives its window in device pixels and its reply in points, at the display's backing scale.

## Decision

- **The reply against the window.** `detect::reply_cell` takes the reply as it is, unless the window's cell is at least 1.5 and at most 4 times the reply's, both ways. Then the reply was in points at a backing scale of 2 or 3 (a fractional point cell is answered rounded), and the window's cell is the cell in device pixels. A window larger one way only, or more than four times, says nothing about the reply's unit, and a terminal that reports no window pixels is taken at its word. `detect::cell_px` reads the reply this way, so `tiles run` (`TILES_CELL_PX`), `tiles check`, `tiles doctor` and the pane all get it; `tiles doctor` names the source "the window size in pixels, the CSI 16 t reply being in points".
- **The composed screen.** A reply that comes late, in the second round or once the window's cell changed (another font or monitor), is read the same way for the cell the server is told (`input::drawn_cell`). The screen's own facts keep the terminal's reply as it gave it: they answer the agent's own `CSI 16 t` and `CSI 14 t` and count pixel mouse reports (mode 1016), which the terminal makes in its own unit.
- No new question is asked: iTerm2's `OSC 1337 ; ReportCellSize`, which gives the backing scale, was not recorded from a live iTerm2, and the window already says it.

## Consequences

- On a Retina iTerm2 a card has the rows it has in Ghostty at the same cell: the pty session `tests/compose_points.rs` draws 29 rows where the reply in points drew 57, the first round, a late answer and the answer after a font change alike.
- Every terminal that answers in device pixels draws as before: their recorded first rounds are tests in `detect.rs`.
- On a display of scale 1, iTerm2's points are pixels, the reply and the window agree, and the reply stands. Tiles still assumes a 2x display (`Look::scale`, ADR-025), so there every terminal's card is drawn twice its size; that is not changed here.
- Whether iTerm2's pixel mouse reports are in points or pixels was not recorded; the screen counts them in the reply's unit, as before.
