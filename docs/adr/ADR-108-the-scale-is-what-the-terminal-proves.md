# ADR-108: Cards are drawn at the display scale the terminal proves, and at 2 only where it proves none

- Status: Accepted; amended by [ADR-140](ADR-140-a-late-cell-carries-its-scale.md): a cell answered after the server's start brings the scale it proves; its 2 where the terminal proves none is amended by [ADR-178](ADR-178-the-macs-displays-then-a-saved-setting-give-the-scale.md): there the Mac's displays, when all share one scale, then a scale saved with `tiles setup --scale`, give it first
- Date: 2026-12-02
- Decision: `tiles run` gives the MCP server `TILES_SCALE` from what the terminal proves about its display (kitty's dots per inch, the `ReportCellSize` answer, its `CSI 16 t` reply against its window, or kitty's cell against its font size), so a card on a 1x display is as tall on the screen as on a Retina one; a terminal that proves nothing keeps the server's 2
- Supersedes: [ADR-025](ADR-025-warp-cell-size-rows-and-laptop-check.md)'s assumption of a 2x display everywhere, and [ADR-107](ADR-107-a-cell-answered-in-points-is-read-by-the-window.md)'s "no new question is asked"

## Context

The server lays a card out in CSS pixels and draws it at `Look::scale` device pixels each, 2 unless `TILES_SCALE` says otherwise, and `tiles run` never said otherwise. On a 1x display (a Linux or Windows screen at 100 %, a Mac's external monitor without Retina, an app in low-resolution mode) a terminal's cell is half its Retina size in device pixels, so every card took twice the rows it should and its text was twice the terminal's. Measured on 2 December with `tiles card` at 11 pt: kitty under Xvfb at 96 dpi answers a 9 by 18 cell, and the first column card came out 63 by 41 cells, 738 points tall, where iTerm2's on a Retina Mac (14 by 26 device px a cell, 2 a point) is 61 by 29, 377 points; at scale 1 kitty's is 61 by 21, 378 points. WezTerm's 8 by 16 cell gave 46 rows, 736 points, against 23 at scale 1. The matrix's kitty rows under Xvfb all ran this way (chart 1, 41 rows).

The cell alone cannot tell the scale: kitty answers 18 by 36 in weston at `--scale=2` and the same at 1x with a 22 pt font. What each terminal answered, asked one question at a time at 11 pt under Xvfb at 96 dpi and in weston at `--scale` 1 and 2:

| Terminal | `CSI 16 t` | Window's cell | What else it answers |
|---|---|---|---|
| kitty 0.51.1, X11 / weston 2 | 9x18 / 18x36 | the same | XTGETTCAP `kitty-query-dpi_x` 96 / 192, `os_name` linux, `font_size` 11 |
| kitty 0.32.2, X11 / weston 2 | 9x18 / 18x36 | the same | `font_size` 11 only (`dpi_x` unknown: `0+r`) |
| WezTerm 20240203, X11 | 8x16 | the same | `ReportCellSize=12.0;6.0;1.3`; with `dpi=192` in its config, `6.0;3.0;2.7` |
| Konsole 23.08.5, X11 | 9x18 | the same | `ReportCellSize=18.0;9.0;1.0` |
| foot 1.16.2, weston 1 / 2 | 9x18 / 9x18 | 9x18 / 18x35 | nothing |
| xterm 390, VTE 7600 | none | xterm 9x18, VTE none | nothing; both take the text route |
| iTerm2 3.7.9, Retina (recorded) | 7x13 | 14x26 | (`ReportCellSize` not recorded) |
| Ghostty 1.4.0, Retina (recorded) | 13x29 | the same | nothing recorded |

So kitty states its dots per inch (72 a point's worth on macOS, 96 elsewhere), WezTerm and Konsole answer iTerm2's `ReportCellSize` with pixels a point (WezTerm's points are a 72nd of an inch, so its 96 dpi is 1.3; iTerm2 documents the answer with its backing scale, not recorded here), foot and iTerm2 answer `CSI 16 t` in points beside a window in device pixels, and an older kitty states its font size in points.

## Decision

- **The questions.** The first round (`detect::QUERIES`) also asks XTGETTCAP `kitty-query-dpi_x`, `kitty-query-os_name` and `kitty-query-font_size` and `OSC 1337 ; ReportCellSize`, before DA1, which stays last. A terminal that knows neither answers `0+r` or nothing, as foot, xterm and Konsole did; DCS and OSC strings it does not know it swallows, as it does the kitty graphics question that already comes first.
- **The scale** (`detect::scale`), a whole number from 1 to 4 from the first of: kitty's dots per inch over 96, or over 72 on macOS; `ReportCellSize`'s pixels a point, or three quarters of it when that is the nearer whole number (WezTerm off macOS: 1.3 is 1, 2.7 is 2; iTerm2's 2 and Konsole's 1 stand); a window's cell 1.5 to 4 times the `CSI 16 t` reply, their ratio (ADR-107's case: iTerm2 on Retina, foot in weston at `--scale=2`); in foot, which answers in points, a reply equal to the window's cell is 1 (iTerm2 answers in points too, but no 1x iTerm2 was recorded, so there its `ReportCellSize` decides); in kitty, a cell under twice its font size in points tall is 1, else 2 (18 px for 11 pt at 96 dpi, 36 at 192; a Mac draws 11 pt about 13 px a line at 1x and 26 at 2x).
- **Where it goes.** `run::scale` is `TILES_SCALE` when the person set it, else that proof; `run::look_env` passes a proven scale to the server as `TILES_SCALE`, and `run::cell` reads a window in points (Warp) at it. Where nothing is proved nothing is passed, and the server draws at 2 as before. `tiles doctor` prints `scale: <s> device px a CSS px, from <source>` and `tiles check` a `scale:` line.

## Consequences

- On a 1x display kitty, WezTerm, Konsole and foot draw a card as tall on the screen as a Retina display does (`run::tests::a_card_on_a_1x_display_is_as_tall_on_the_screen_as_on_a_retina_one`); a card's picture there has half the pixels.
- Every 2x answer recorded (kitty and foot in weston at `--scale=2`, iTerm2 and Ghostty on Retina) gives the look and the card's bytes of before (`run::tests::a_card_on_a_2x_display_is_the_card_of_before`), so the design pack's look at 2x is unchanged.
- Ghostty, Warp, VS Code, Windows Terminal and Rex prove no scale that was recorded, so they draw at 2 on any display, as before: on a 1x display their cards are still twice the size. Whether they answer `ReportCellSize` or anything else on a 1x display is for the Mac pass and a Windows one to see.
- A display between whole scales (125 %, 150 %) is drawn at the nearest whole one, or, in kitty, by its font size.
- kitty 0.32.2 answers its configured font size, not one changed with its zoom keys: a 1x kitty zoomed past twice its points a line draws at 2, as before.
- The scale is asked once, at the start: a window dragged to a display of another scale keeps its first scale until `tiles run` starts again.
