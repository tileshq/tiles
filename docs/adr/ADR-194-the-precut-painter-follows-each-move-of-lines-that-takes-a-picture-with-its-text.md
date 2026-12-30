# ADR-194: The pre-cut painter follows each move of lines that takes a picture with its text

- Status: Superseded by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the pre-cut painter and its screen model were removed with the older path in pull request 271, so no picture's row follows a move of lines on that route. Was: Accepted; amended [ADR-161](ADR-161-a-precut-card-goes-up-a-picture-a-row.md)'s moves of lines the painter did not count
- Date: 2026-12-24
- Decision: On `Route::KittyPrecut` a picture's row moves with the line of text it stands on for every move of lines the screen model can name (a scroll inside the margins, a reverse index at the top margin, `CSI S`, `T`, `L` and `M`), leaves the screen with it, and is cleared by `ESC c`; only a resize and text that may wrap past the last column on the bottom margin still leave its place unknown

## Context

[ADR-161](ADR-161-a-precut-card-goes-up-a-picture-a-row.md) places a pre-cut card a picture a row, and deletes a replaced row at once where no body row of the new picture covers it. It follows only scrolls of the whole screen up. After any other move of lines, where every older row stands was not known, so every replaced row waited a tick. A card moved after one of these moves showed its old edge over the harness's text for that tick, in Warp, Rex, `WezTerm` and VS Code. ADR-161 left following them to a later change.

The moves are a region scroll (margins set, then a line feed, `IND` or `NEL` on the bottom margin, or `CSI S`), a reverse index at the top margin, `CSI T`, `CSI L`, `CSI M`, `ESC c` and a resize. An inline harness that adds its history lines inside a scroll region makes them. Claude Code's full-screen mode scrolls its transcript with `CSI S` inside margins; two of the recorded sessions (`claude.txt`, `first-row/claude-full.txt`) do.

What terminals do with a picture on such a move:

- The kitty graphics protocol says a picture scrolls with the text. With margins set, an index scrolls only the pictures wholly inside them, deletes one scrolled wholly out and clips one scrolled partly out. A reset clears every picture on the screen.
- kitty follows that for a line feed, `IND`, `NEL`, a reverse index, `CSI S` and `CSI T`. On `CSI L` and `CSI M` it moves the text and leaves its pictures where they are.
- `WezTerm` attaches a picture to the cells it covers. VS Code's terminal (xterm.js) writes a picture's tiles into the cells too. So both move a picture with its cells on every move of lines, `CSI L` and `CSI M` included, and drop it with a line that leaves the margins.
- Warp and Rex are closed. On the moves both rules above share, a scroll inside the margins and a reverse index, they are taken to move pictures as the protocol says, as ADR-161 takes them for a full-screen scroll.
- On a resize, kitty moves its pictures up only when the width stays the same and the main screen loses lines of content, and never on the alternate screen. `WezTerm` and xterm.js rewrap a picture's cells with their text. The screen model does not rewrap as terminals do, so it cannot tell where those lines went.

## Decision

- **A row goes with its line.** The painter keeps the moves of lines it reads, other than whole-screen scrolls up, with the count of whole-screen scroll lines when each came (`Painter::moves`, `Moved`). A strip's stamp records how many moves had come when it went up. A row's place now is its place then, taken through each move since (`Painter::now_at`):
  - A scroll inside the margins (a line feed, `IND` or `NEL` on the bottom margin, `CSI S`) moves the rows from the top margin to the bottom one up. A reverse index on the top margin and `CSI T` move them down. A row outside the margins stays.
  - `CSI L` and `CSI M`, with the cursor inside the margins, move the rows from the cursor's to the bottom margin down or up. With the cursor outside them nothing moves.
  - A reverse index at the top of a screen with no margins, and `CSI T` there, move every row on screen down, and leave the scrollback where it is.
  - A row moved out of the margins is gone (`GONE`), as is every row after `ESC c`. It is deleted at its next judging.
  - A resize, and text that may wrap past the last column and ends on the bottom margin, still leave every older row's place unknown (`Moved::Unknown`). Each replaced row then waits a tick, as before.
- **A row in a known place is judged as ADR-161 judges it.** A row a body row of the new picture covers waits a tick. Any other row goes in the update that places the new picture. A row still waiting is judged again at the next move. ADR-161's rule against Warp's blank is unchanged: a covered row is never deleted in the update that places its cover.
- **A card a reset cleared goes up again.** After `ESC c` each card on screen is placed again at the next paint where its block stands, even where its block stands as it did before, as after a resize (`Painter::resized`).
- **The record is bounded.** The newest 1024 moves are kept (`MOVES_KEPT`). A picture up before the oldest kept stands in a place not known, and its replaced rows wait a tick. A whole-screen scroll up adds no move, as before.
- The other routes read none of this, and draw as before.

## Consequences

- The model terminal in `crates/tiles-cli/src/wrap/paint/tests/edge.rs` now moves pictures as the protocol and the cell-based terminals do: a picture in the margins with its lines, a picture moved out of them deleted, `CSI L` and `CSI M` as `WezTerm` does, `ESC c` clearing all. New tests, each failing on the painter before this record:
  - `precut_a_card_moved_inside_the_margins_leaves_no_picture_over_the_text`: each of eight moves (line feeds on the bottom margin, `CSI S`, reverse indexes on the top margin, `CSI T`, `CSI L`, `CSI M`, and a reverse index and `CSI T` with no margins), then the card drawn again six rows away 20 ms later. Before: up to 6 rows of the card over the text, at 6 to 10 points each.
  - `precut_a_card_moved_after_a_scroll_under_it_leaves_no_picture_over_the_text`: a log line scrolled into margins under the card, then the card moved. Before: 3 rows over the text for a tick.
  - `precut_a_card_drawn_again_after_a_reset_shows_again`: `ESC c` and the same screen in one read. Before: the card was never placed again and stayed blank.
  - `precut_follows_each_move_of_lines_to_where_a_row_stands` pins each move's arithmetic. `precut_keeps_a_bounded_record_of_moves_of_lines` pins the bound.
- The recorded sessions, replayed through the painter with each cut made where it is asked (`TILES_CUT_INLINE=1`), main at `b088d287` against this change:
  - Every frame and every byte of the text, kitty placeholder and sixel routes is the same in all 29 sessions under `fixtures/compose/`. On the pre-cut route 27 are the same. The two that scroll inside margins differ: `claude.txt` takes back the ids of rows it deletes on screen, and `first-row/claude-full.txt` does so and deletes replaced rows no body row of the new picture covers in the update that places it, a tick sooner.
  - Judged by the model terminal of `edge.rs`, extended to many cards, `first-row/claude-full.txt` showed a picture row off its card's place at 41 points over 3 steps of 10 ms with no decode delay, and 39 points over 2 steps with a 40 ms delay. It now shows one at 2 points in 1 step, and none. No session got worse, and no row of a card's body is lost where it was not.
  - The 78 gate sessions hold none of these moves. Their 245 steps with a row off its place with no decode delay, and 132 with a 40 ms one, are unchanged; 74 and 65 of them fall within 300 ms of a resize.
- A resize still leaves the old edge for a tick. Following it would need a model of how each terminal rewraps its lines and its pictures, which the screen model does not have. Text that may wrap on the bottom margin keeps ADR-161's tick too.
- kitty is not on this route, but it keeps its pictures on `CSI L` and `CSI M`. A pre-cut terminal that does the same would show an old row over the text for a tick where the painter took it to have moved. Where the painter took it to have moved under the new picture and it did not, the row goes in the update that places its cover. In Warp, if it decodes late and keeps pictures on `CSI L`/`M`, that row's place shows no card until the new picture decodes. No recorded session uses `CSI L` or `CSI M`.
- Not yet seen in Warp, Rex, `WezTerm` or VS Code. The Mac check, in Warp, owes this: margins set, the card scrolled inside them by line feeds and by `CSI S`, a reverse index at the top margin, `CSI L` and `CSI M` above the card, then the card drawn again elsewhere; each repeated at least 20 times, counting stills with a stale card row over the text and stills with a card row missing.
- Related: [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-126](ADR-126-a-replaced-precut-picture-goes-at-the-first-paint-a-tick-on.md), [ADR-161](ADR-161-a-precut-card-goes-up-a-picture-a-row.md).
