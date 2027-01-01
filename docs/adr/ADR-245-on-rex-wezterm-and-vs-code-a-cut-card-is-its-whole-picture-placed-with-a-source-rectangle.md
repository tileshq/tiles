# ADR-245: On Rex, WezTerm and VS Code a cut card is its whole picture placed with a source rectangle

- Status: Accepted; amends [ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md) and [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md) for terminals that honour a source rectangle; amended by [ADR-248](ADR-248-on-rex-a-card-laid-out-anew-is-its-picture-placed-again.md): on Rex a copy the terminal holds is placed again, not sent again
- Date: 2026-12-31
- Decision: On Rex, WezTerm and VS Code, also behind a multiplexer that passes cut pictures on, a band's picture is its card's whole picture at its step, read as it is and placed over the band's cells with a source rectangle showing its card rows and columns, nothing made and nothing owed, while Warp keeps ADR-199 and ADR-237's cut bands, makes and owed bands

## Context

Rex, Warp, WezTerm and VS Code take the cut-picture route (`crates/tiles-term/src/compose/sink/precut.rs`). A band that is not the whole card, as one cut by the view's top or bottom edge or a card standing in its block from the block's second row (ADR-137), was a cut of the card: its rows decoded, cut and encoded again as a new PNG, off the loop (ADR-199). When a card moved and its cut changed, every wheel step at the view's edge and every line a reply streams under a chart, `Precut::each` had the old copy deleted in that update and placed the new cut only in a later frame, once the maker had made it. Between the two the card's rows showed no picture at all.

Sessions of OpenCode in Rex, plain and behind a multiplexer, showed the chart blink at every wheel step at the view's edge, a blank of about 33 ms each and runs of up to 350 ms while the wheel kept going, and while a reply streamed under a chart. A replay of the same route in kitty measured 26 blanks of 11 to 66 ms over 6 wheel bursts, and 76 to 134 ms at each line streamed under a cut card.

Rex, WezTerm and VS Code honour a kitty placement's source rectangle, the `x`, `y`, `w` and `h` keys of `a=T` and `a=p`, in image pixels. The multiplexer that passes cut pictures on (ADR-236) keeps a placement's source rectangle in its own screen, so the terminal behind it is treated as the terminal itself; no live run behind it has checked that yet. Warp ignores the source rectangle and keeps its rule.

## Decision

- **The terminal's facts say whether it cuts to a source rectangle.** `Facts` gains `source_rect`, set from the terminal: true for Rex, WezTerm and VS Code whatever the multiplexer, false for Warp, which ignores crop rectangles (ADR-004, ADR-011).
- **A band is its card's whole picture placed with a source rectangle.** On those terminals `Precut` reads the card's whole picture at the band's step as it is, nothing made, and places it over the band's columns and rows with a source rectangle showing exactly the band's card rows and columns. The whole picture is kept under the whole cut, so a moved band sends its bytes again without reading them twice; a band whose whole picture's size cannot be read is skipped, never placed squashed. Its rows are cut at the same pixel edges as the cut route's: card row `k` starts at `round(k * height / card_rows)`.
- **Nothing is made and nothing owed.** On those terminals `owes` is false for every band, no second-row band or entrance step is queued ahead, and the maker is asked for nothing. Entrance frames sent ahead are unchanged.
- **Everything else of ADR-237 stays.** A band still moves in the frame that moves its text, goes up under a new id (`a=T`), and its old copy is freed in that same update after the new placement, so a card never stands over text that moved, is never at two places, never in two pieces.
- **Warp is unchanged.** Without the fact, the cut-picture sink makes and owes, cuts and crops exactly as before, byte for byte.

## Consequences

- Warp's bytes and rules are unchanged.
- On terminals that cut a placed picture to its source rectangle, nothing is owed or made: a band's picture goes up in the frame that moves it, with no make and no wait.
- Each move still sends the card's picture under a new id, now the whole picture, so the picture bytes a step can rise; the `zz_report` numbers in `crates/tiles-term/tests/compose_warp_wheel.rs` show Warp's and Rex's side by side.
- Placing the same id again with a new source rectangle, which would send no picture bytes, would need the source rectangle to be updated on the same placement; proving that on Rex is left to a later change. [ADR-248](ADR-248-on-rex-a-card-laid-out-anew-is-its-picture-placed-again.md) places it again under the same image and placement id on Rex only; a run on Rex is still to prove it, and WezTerm and VS Code keep sending it again until each is checked.
- ADR-237's "never over text that moved" holds, since the band still moves in the frame that moves its text.
- Tests: `with_a_maker_a_card_the_frame_shows_never_blinks` and `on_rex_with_a_maker_a_card_never_stands_over_text_that_moved` in `crates/tiles-term/tests/compose_warp_wheel.rs`, with `seen_rex()` and the `zz_report` report; `on_a_terminal_that_cuts_to_a_source_rect_a_top_band_goes_up_whole_at_once`, `on_rex_a_moved_band_places_its_picture_again`, `on_a_terminal_that_cuts_to_a_source_rect_a_band_shows_the_rows_the_cut_route_slices`, `on_a_terminal_that_cuts_to_a_source_rect_a_picture_of_no_size_is_not_placed`, `on_a_terminal_that_cuts_to_a_source_rect_a_card_moved_past_the_top_edge_is_never_blank` (the shape of a live Rex-route run, where main left the card blank for a make at each step past the top edge) and `without_crops_a_band_whose_cut_changed_is_owed_and_its_copy_goes_at_once` in `crates/tiles-term/src/compose/sink/precut_tests.rs`; `source_rect_is_kept_where_the_terminal_cuts_a_picture_to_it` in `crates/tiles-term/src/compose/route_tests.rs`.
- Related: [ADR-004](ADR-004-surfaces.md), [ADR-011](ADR-011-surfaces-v0-1.md), [ADR-137](ADR-137-a-card-stands-in-its-blocks-own-place-from-its-second-row.md), [ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md), [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md).
