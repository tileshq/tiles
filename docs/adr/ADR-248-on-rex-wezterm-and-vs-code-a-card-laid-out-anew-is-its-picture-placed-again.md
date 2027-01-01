# ADR-248: On Rex, WezTerm and VS Code a card laid out anew is its picture placed again

- Status: Accepted; amends [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md)'s "goes up under a new id" and [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md)'s "each move sends the card's picture again" for terminals that cut a placed picture to its source rectangle
- Date: 2027-01-01
- Decision: On Rex, WezTerm and VS Code each copy of a card's picture goes up under placement id 1, and a copy whose card the terminal holds at that step, not drawn anew, is placed again under its own image and placement id where the frame lays it out, with its new source rectangle, in the frame that moves it and in the frame written whole after a resize, before any picture that frame frees; no picture is sent again and Warp is unchanged

## Context

A Mac recording of OpenCode in Rex showed a chart blank for about 109 ms after the pane was widened by hiding Rex's sidebar.

A resize is written as one frame whole: it opens with `CSI 2J` (`crates/tiles-term/src/compose/encode.rs`) and `Precut::reset` has every band go up again. The kitty graphics protocol has the screen's clear take every placement away ("The clear screen escape code (usually `<ESC>[2J`) should also clear all images"), and kitty 0.32.2 does so. The card's old copies, which ADR-122 keeps under the new ones for a tick, were gone. Each band went up as a new image carrying the card's whole picture (ADR-245), so the card was blank until the terminal had decoded it. When OpenCode then drew its screen for the new width, the card moved, and ADR-237 sent its picture once more under a new id and freed the old copy in that update: blank again for a decode.

In neither frame had the card changed. The terminal already held its picture, decoded.

The replay `crates/tiles-term/tests/compose_widen.rs` puts the recordings under `fixtures/compose` with a window widened under a chart through the cut-picture route as Rex takes it, into a terminal that follows the protocol, with a 100 ms decode. Main left the card blank for 100 ms at the resize frame of `konsole/opencode.txt` (40x49 to 40x119) and of `foot/opencode.txt` (57x122 to 60x137), and for 100 ms again at OpenCode's redraw after each. No frame after any resize in the recordings drops a card the frame before showed, so the scene keeps the card; the blank is the sink's.

## Decision

- **Placement id 1.** On a terminal with `Facts::source_rect`, every copy goes up under placement id 1: a picture sent with `a=T,…,p=1`, one sent ahead placed with `a=p,…,p=1` as before.
- **Placed again, not sent again.** A band whose card has a copy in the terminal of the same picture, its whole picture at the band's step (ADR-245), its card not drawn anew since, is placed again under that copy's image and placement id at the band's cell, with the band's source rectangle, columns and rows (`a=p`). The protocol moves a placement placed again under the same ids without a flicker. The copy at the band's spot goes first, else the nearest. Nothing is sent, so nothing is decoded and the card stays in sight.
- **After a resize's clear.** The clear takes the placements and keeps the pictures, so the frame written whole places each copy again in this way. It frees no copy that is placed again.
- **Before any free.** In the draw, every copy placed again goes up before any picture is freed: kitty frees every picture left unplaced at a `d=I` (see `Precut::lose_waiting`), and after the clear every picture is unplaced.
- **What is new goes up new.** A card drawn anew, a step not shown before and a band with no copy left to place again go up as before, under a new id.
- **Warp is unchanged.** Warp keeps an old copy of a picture placed again (ADR-004, ADR-030), so without the fact its bytes are the same as before.

## Consequences

- A window widened, narrowed or dragged, and a redraw that moves a card, send no picture bytes for a card already shown on those terminals; the card stays in sight while it is laid out anew.
- A card cut into more bands than it had copies sends a picture for each band more, as before.
- Whether Rex, WezTerm and VS Code move a placement placed again under the same ids, as the protocol says, is for a run in each; ADR-237 and ADR-245 left it unproven. A terminal that added a second placement instead would show the card at its old place too, until its copy there is freed.
- Tests: `a_widened_window_never_leaves_a_shown_card_blank` in `crates/tiles-term/tests/compose_widen.rs`; `on_a_terminal_that_cuts_to_a_source_rect_a_picture_goes_up_as_placement_one`, `on_a_terminal_that_cuts_to_a_source_rect_a_moved_band_places_its_picture_again`, `on_a_terminal_that_cuts_to_a_source_rect_a_reset_places_each_picture_again_first`, `on_a_terminal_that_cuts_to_a_source_rect_a_card_drawn_anew_goes_up_anew` and `on_a_terminal_that_cuts_to_a_source_rect_a_card_placed_from_its_entrance_moves_by_placing_it_again` in `crates/tiles-term/src/compose/sink/precut_tests.rs`. The Rex replays of `crates/tiles-term/tests/compose_warp_wheel.rs` read a placement placed again under the same ids as moved.
- Related: [ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md), [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md), [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md).
