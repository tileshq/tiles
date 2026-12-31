# ADR-160: A card stops above OpenCode's input box from its first frame, whatever the box's colour

- Status: Accepted; supersedes [ADR-145](ADR-145-inline-card-shows-from-the-foot-without-a-blank-hole.md)'s footer test (a box border or a background of its own within the card's columns) and its foot-of-screen reach over blank cells, and [ADR-017](ADR-017-early-card-and-entrance.md)'s early placement stopping at a footer only from the third row under the typed row; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter (`crates/tiles-cli/src/wrap/paint.rs`) was removed with the older path in pull request 271, so what this record names of it, its code and its tests, describes no code on main
- Date: 2026-12-21
- Decision: A harness footer row is one with a box border or a background of its own within the card's columns or a box border left of them; a block typed at the foot of the screen stops before such a row as well as before any non-blank cell, and kitty's early placement looks for it from the row right under the typed rows

## Context

In a trial of 15 December in `OpenCode`, read frame by frame on the Mac, a card's first frames drew over `OpenCode`'s pinned input box for 0.23 s, the card vanished for 0.37 s, and it then drew again above the box and grew a row each ~209 ms as the model typed. ADR-145 says a card stops above a pinned footer.

`OpenCode` marks its input box with a left border (`┃` on each row, `╹` on its last) two columns left of the conversation's text, a bottom edge of `▀` (U+2580, outside the box-drawing block `U+2500..=U+257F`), and, under its default theme, a background of its own. The wrapper painter (`crates/tiles-cli/src/wrap/paint.rs`) looked for a footer only within the card's columns: a box-drawing character or a background other than the conversation's. Three gaps followed:

- **A box without a colour of its own.** Under a theme whose input box takes the conversation's colour, nothing in the card's columns marks the box. On the pre-cut route (Warp, Rex, `WezTerm`, VS Code) a block with room on screen placed its whole card from row 1 over the box; in kitty the early placement covered the box and its hints to the foot of the screen.
- **A block typed at the foot.** A block started without room for its whole card (`Typing::foot`) reached past its typed rows over any blank cells in the card's columns. The box's blank rows count as blank even in their own colour, so when no other line sat between the block and the box (`OpenCode`'s `▣ Build` line under the message is the only one), the card covered the box down to its prompt line.
- **Kitty's early placement** looked for the footer from the third row under the typed row, so a box one or two rows under the block (the conversation scrolled to the block's last row) was covered.

On a 31-row `OpenCode` screen typed a row each 209 ms (the tests below), main covered the box from the card's first frame (209 ms) for 2.9 to 3.3 s on the pre-cut route and in kitty whenever one of the three gaps applied, and never on the placeholder route without early placement (Ghostty, `iTerm2`) or on sixel, which draw only typed rows.

The 0.37 s gap was not reproduced: in the screen model main keeps the card drawn from its first frame on every route, on the synthetic screens and in the recorded `OpenCode` sessions. The likely cause is the terminal dropping or hiding a picture that sat over cells `OpenCode` kept writing; with the card kept off the box that cannot happen. It stays a check for a real terminal.

## Decision

- **A box border left of the card is a footer.** `footer` counts a row as the harness's footer when it holds a box-drawing character (`U+2500..=U+257F`) left of the card's first column, as well as a box-drawing character or a background other than the conversation's and the default within the card's columns. Rows the painter scans for a footer are those under a block still being typed, where only the harness's own lines sit. `pinned_footer` keeps its rule that a footer with more than two blank rows under it floats (Pi's editor under a short conversation) and is covered by the whole card as [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md) set.
- **A block typed at the foot stops before a box.** `Painter::reach_limit` stops a `Typing::foot` block's card before the first row under its typed rows that holds a non-blank cell in the card's columns or is a footer row by `footer`, floating or pinned, so the blank rows of a box stay the box's.
- **Kitty's early placement looks from the row under the typed rows.** `Painter::place_early` looks for the footer from the row right under the block's last typed row, not the third.

## Consequences

- On the `OpenCode` screens of the tests below (full and short conversations, with and without the `▣ Build` line, the box with and without a colour of its own), the card is drawn above the input box from its first frame on every route and no typed row is ever left blank: over-box time falls from 2.9 to 3.3 s to 0 on the pre-cut route and in kitty.
- The 78 recorded gate sessions replay through the changed painter on all four routes without a fault.
- Only a real terminal can show that the trial's 0.37 s gap is gone with the overlap; the steps are a live check for the final pass.
- Tests in `crates/tiles-cli/src/wrap/paint/tests.rs`: `opencode_card_lands_above_its_input_box_from_its_first_frame` (each of the three gaps planted back fails it) and `opencode_card_never_leaves_a_typed_row_blank_once_it_shows` (a fix that withheld a card reaching the box instead of stopping it there fails it).
