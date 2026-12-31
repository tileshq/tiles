# ADR-103: On the invisible screen a terminal Tiles does not know is composed by what it answered, and foot draws cards as sixel

- Status: Accepted; amends ADR-100's rule that unknown terminals and sixel keep the older path; its sixel entrance of at most three whole pictures is amended by [ADR-105](ADR-105-foot-plays-mains-entrance-frame-by-frame.md): every engine frame of main's entrance is a whole sixel drawn by main's clock; its 600 ms for the first answers is amended by [ADR-109](ADR-109-a-slow-terminal-is-waited-for.md): every session waits for the device attributes reply up to 10 s from a terminal Tiles names, 3 s from one it cannot
- Date: 2026-12-02
- Decision: A terminal no variable or version names is composed by its own answers to the questions every session asks first (kitty graphics gives cut pictures, sixel alone gives sixel pictures, neither gives the cards as text), refused when those answers have not ended in time, and asked nothing more; foot draws cards as sixel pictures, and Windows Terminal keeps the older path until it is tried

## Context

ADR-100 kept unknown terminals and sixel on the older path, where the painter guesses what the harness writes next. There, recorded `OpenCode` sessions with a scripted model showed marker text while the model typed: in Konsole, a terminal Tiles does not know, and in foot, in 54 of 1,034 frames.

Every session already asks the terminal the same few questions before the harness starts: kitty graphics, its name (XTVERSION), the cell size, the background colour and the device attributes, last, which every terminal answers. Konsole 23.08.5 answers the kitty graphics query `OK`, gives its name, which Tiles does not know, and lists sixel. foot 1.16.2 lists sixel and has no kitty graphics.

One still each, under a private display: in Konsole a kitty picture holds where it is placed and goes by its id, and a sixel is not erased by text written over it; in foot, text written over a sixel takes those cells out of it.

## Decision

A terminal that no `TILES_TERMINAL`, no variable and no XTVERSION name Tiles knows, with no multiplexer between and no route forced:

| Its first answers | The session |
|---|---|
| kitty graphics `OK` (sixel or not) | Composed on cut pictures (Konsole) |
| sixel, and no kitty graphics | Composed on sixel pictures |
| neither | Composed with no picture: the agent writes each card as text, its summary and the saved file's path, as on the text route |
| not ended within the 600 ms every session waits | Refused: the rest of the answers could reach the agent as keys |

- **Asked nothing more.** The second round of questions goes only to a terminal Tiles knows: a question an unknown one does not know could be printed on its screen, and main asks it nothing more. The agent is answered from the first round: the background colour, the cell size and the name; device attributes as a VT220's, sixel taken out; what was not asked is not answered.
- **A forced route** (`TILES_ROUTE`, `--route`) is still the person's to try, asked both rounds as before.
- **A leftover variable names no terminal that set its own `TERM_PROGRAM`** (amended 2026-12-31). `GHOSTTY_RESOURCES_DIR`, `WARP_*`, `ITERM_SESSION_ID` and `WEZTERM_PANE` name a terminal only when `TERM_PROGRAM` is empty or names tmux, GNU screen or the multiplexer that passes kitty graphics. A terminal opened from another's shell, such as Zed from Ghostty or Hyper from iTerm2, keeps them beside a `TERM_PROGRAM` Tiles does not know, and is drawn by its own answers as this table says (`a_leftover_variable_names_no_terminal_whose_term_program_tiles_does_not_know`, `doctor_names_no_terminal_by_another_terminals_leftover_variable`).
- **foot** is composed on sixel pictures; Windows Terminal is refused, "sixel pictures are not tried in Windows Terminal yet".
- **The sixel pictures** (`crates/tiles-term/src/compose/sink/sixel.rs`): sixel has no delete, no move and no order of pictures, so the cells a card leaves are written again as text, which takes the picture out; each picture is laid opaque on the colour it sits on, so the newest covers the one before; no picture reaches the screen's last row, where it would scroll the screen, and each is whole sixel rows inside its cells; the entrance is at most three whole pictures, and none where the colour the card sits on is not known, for a picture with clear pixels would leave the one before it showing.

## Consequences

- Konsole and a terminal answering sixel alone are replayed from their answers in `crates/tiles-term/tests/compose_unknown.rs`, and foot in `compose_sixel.rs`: no frame with marker text, and in foot no picture on the last row.
- A terminal that answers sixel alone and, like Konsole, does not erase a sixel by text would keep a moved card's old picture. foot is the only such terminal tried; Konsole takes kitty graphics.
- A sixel card has no fade, and its last 1 to 5 pixels may not be drawn where the cell's height is not a whole number of sixel rows: [invisible-screen.md](../invisible-screen.md#what-you-may-see) lists them.
- ADR-100's decision line says the older path stays where no picture can be drawn. For a terminal Tiles does not know that answers neither protocol, the session is composed instead, with no picture: what it gains is ADR-100's, the harness's bytes never reaching the terminal as written.
- Not run: foot, Konsole or another unknown terminal with the composed path and a live harness; replays of recordings on main's path only.
