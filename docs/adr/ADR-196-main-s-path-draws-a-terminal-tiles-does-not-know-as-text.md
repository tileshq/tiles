# ADR-196: On main's path a terminal Tiles does not know takes the text route, whatever it answered

- Status: Superseded by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): there is no path outside the composed screen in a terminal. Was: Accepted; amended [ADR-004](ADR-004-surfaces.md)'s best route a terminal's answers support, for a terminal no variable and no name Tiles knows names, on main's path only; [ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md)'s composed session is unchanged
- Date: 2026-12-24
- Decision: Outside the invisible screen, a terminal Tiles does not know, with no multiplexer between and no route forced, takes the text route even when it answers kitty graphics or sixel, so its model is never given a block whose marker text it could show

## Context

On main's path the painter writes the harness's bytes to the terminal and draws over each block once it has read it. A terminal no `TILES_TERMINAL`, no variable and no XTVERSION name Tiles knows was given the route its first answers named: kitty graphics `OK` gave the pre-cut route, sixel alone the sixel route. Konsole is such a terminal: it answers kitty graphics `OK` and sixel, and its name is not one Tiles knows.

There the model is given a block, and the painter passes each marker's text on before it covers it. A terminal Tiles knows on these routes holds a synchronized update until it ends, so the text is never on its screen. Konsole 23.08.5, live under Xvfb on 24 December 2026, gave no answer to `CSI ? 2026 $ p`, and a terminal Tiles does not know is not asked the second round (ADR-103). `OpenCode`'s session recorded in Konsole, played by a stand-in harness through `tiles run` on main 6e5f4733, wrote a marker's text to the terminal 46 times in every run, and 3 to 7 of 200 to 250 frames showed it in each of ten runs.

## Decision

- **Main's path draws no picture in a terminal Tiles does not know.** With no multiplexer between and no route forced, it takes the text route: the model is given the card's summary and the saved file's path, never a block, and no wrapper runs. `tiles doctor` and `tiles check` say so, with `main's path draws no picture in a terminal Tiles does not know` after the reason.
- **For a terminal Tiles does not know, herdr is between only if XTVERSION answered `libghostty`.** When its answers were read, an XTVERSION naming any other terminal, or none at all, means no herdr pane is between, whatever `TERM_PROGRAM`, `HERDR_PANE_ID` or `HERDR_SESSION` say: herdr always answers `libghostty`, and a terminal opened from a shell in a herdr pane keeps that pane's variables (Konsole sets no `TERM_PROGRAM`, so it keeps `TERM_PROGRAM=herdr` too). The variables are not counted, as for Ghostty (`route-detect-stray-herdr`), the terminal takes the text route, and `tiles doctor` and the trace's `tiles session` line say `HERDR_* ignored: a terminal Tiles does not know gave no libghostty XTVERSION answer, which herdr always gives`. With no answers read (`tiles setup`, the pane), herdr is kept as before, and a terminal Tiles knows opened from a herdr pane is detected as before.
- **No new guess.** Nothing more is asked of the terminal and no answer is read as proof of anything more: the text route is the one route that holds for any terminal.
- **Unchanged:** every terminal Tiles knows, by a variable or by its XTVERSION name; herdr, which passes kitty graphics through whatever terminal it runs in, keeps the pre-cut route; a route forced by `TILES_ROUTE` or `--route` is the person's to try; the invisible screen still draws a terminal Tiles does not know by what it answered (ADR-103).

## Consequences

- Konsole and any other terminal Tiles does not know show no picture on main's path until it is named, as Rex was ([ADR-062](ADR-062-rex-is-named-and-stays-pre-cut.md)); on macOS the companion window shows the cards. `TILES_ROUTE=kitty-precut` still draws there.
- Tests: `main_s_path_draws_a_terminal_tiles_does_not_know_as_text_whatever_it_answered` and `a_terminal_tiles_does_not_know_opened_from_a_herdr_pane_is_alone` in `crates/tiles-term/src/detect.rs`; `a_terminal_tiles_does_not_know_never_shows_marker_text` and `a_terminal_tiles_does_not_know_opened_from_a_herdr_pane_never_shows_marker_text` in `crates/tiles-cli/tests/pty.rs`, which play the Konsole recording through `tiles run` in a pseudo-terminal that answers as Konsole did, the second with `TERM_PROGRAM=herdr`, `HERDR_PANE_ID` and `HERDR_SESSION` set.
- Not run: a live Konsole with a live harness and a model; the recorded session was played by a stand-in harness.
