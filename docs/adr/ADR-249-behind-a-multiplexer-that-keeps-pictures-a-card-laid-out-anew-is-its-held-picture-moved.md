# ADR-249: Behind a multiplexer that keeps pictures, a card laid out anew is its held picture moved

- Status: Accepted; amends [ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md) and [ADR-123](ADR-123-a-cut-card-is-never-in-two-pieces.md)'s coverage, [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md)'s "the old copy goes in the update that moves the text" and [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md)'s "goes up under a new id" on that route only
- Date: 2027-01-01
- Decision: Where the multiplexer of [ADR-236](ADR-236-pictures-pass-a-multiplexer-that-carries-kitty-graphics-to-a-terminal-its-variables-name.md) that passes kitty graphics on is between Tiles and the terminal, a copy of a card's picture the terminal holds is never sent again while the card is laid out anew: after a resize's clear it is placed again, and where it moves it is taken away with `d=i` and placed again, in the update that moves its text; a band whose picture is not made yet keeps the old copy in sight, moved to where its own card rows now are, until the new one can have been decoded, 150 ms after it came in. Rex, WezTerm, VS Code and Warp are unchanged

## Context

A Mac recording of a chart in that multiplexer showed the card blank for up to 133 ms after the pane was widened, the multiplexer's own frame drawn throughout.

The replay `crates/tiles-term/tests/compose_widen.rs` puts the recordings under `fixtures/compose` with a window widened under a chart through the cut-picture route as it runs behind that multiplexer: in Rex, which cuts a placed picture to its source rectangle (ADR-245) but is not known to move a placement placed again under the same ids through a multiplexer (ADR-248), and in a terminal Tiles does not know, where bands are cut and made away from the loop (ADR-199). It reads the terminal as the kitty graphics protocol describes it, with a 100 ms decode and a 27 ms make.

- **At the resize.** The frame written whole opens with `CSI 2J`, which takes every placement away and keeps the pictures. The card, laid out wider with the same card rows, went up again as a new image, the same picture the terminal held: blank for a decode, 100 ms. A card's picture does not depend on the width it is drawn at (`crates/tiles-term/src/compose/frame.rs`): a narrower window shows it whole and smaller.
- **At the agent's redraw for the new width.** The card showed four more card rows from the same cell. That cut was owed to the maker, and the old copy, which shows other card rows from that cell, was freed in the update that moved the text (ADR-122's cover rule asks for the same first card row). The card was blank for a make and a decode, 127 ms. In Rex the same frame sent the whole picture again under a new id: 100 ms.

In both frames the terminal held a picture that showed the card, decoded.

The multiplexer keeps its screen as a terminal built on libghostty-vt does: the clear takes placements and keeps pictures, `d=i` takes an image's placements away and keeps its picture, and a placement is drawn from a picture it holds. Whether it moves a placement placed again under the same ids is not relied on.

## Decision

- **Behind that multiplexer only.** `route::unplaces` holds where it is between, whatever terminal is behind it, and `Facts::unplaces` carries it to the sink (`Precut::unplaces`).
- **After a resize's clear, nothing is freed for the clear.** As on Rex (ADR-248), the sink keeps its copies, each placed again or replaced in the next draw.
- **A held picture is placed again, not sent again.** A band whose picture a copy in the terminal holds, not drawn anew since (in Rex, its card's whole picture at the band's step; elsewhere, a picture of the band's cut), is placed from that copy at the band's cell, with the band's columns, rows and crop, under the copy's own image id. A copy with a placement is taken away first with `d=i`; after the clear it has none. Nothing is sent, nothing decoded.
- **Otherwise the old copy moves with its rows.** A band whose cut is not held, with a copy of its card whose card rows all lie inside the band's, has that copy taken away and placed again where those rows now are: the band's column and width, the band's row plus the rows the copy starts below the band's first. It stands there while the new cut is made, and until the new copy can have been decoded. It is never over text: it lies inside its band.
- **Coverage by card rows.** On this route a replaced copy waits under a copy of its card that shows every card row it shows, at the same place for each of those rows, over at least its columns; ADR-122's "the same first card row at the same spot" is the case where they start together.
- **Until the new copy can have been decoded.** ADR-122 lets a replaced copy go a tick (50 ms) after its replacement came in. Behind the multiplexer the terminal decodes a picture only once the multiplexer has passed it on, and the recording showed up to about 110 ms, so here a replaced copy waits `HELD`, 150 ms. It waits under its replacement, so waiting longer hides nothing.
- **Before any free.** Every copy placed again goes up before any picture is freed in that draw: kitty frees every picture left unplaced at a `d=I`.
- **Elsewhere unchanged.** Rex with nothing between keeps ADR-248; WezTerm and VS Code keep ADR-245; Warp keeps ADR-199 and ADR-237. Their bytes are as before.

## Consequences

- A pane widened, narrowed or dragged behind that multiplexer, and a redraw that moves a card there, show the card throughout. While a new cut is made, the card shows the rows it held where they now are, and the rows it did not hold are empty until the new picture shows.
- A copy moved with its rows, or replaced where it stands, stays under its replacement for 150 ms after the replacement came in, where ADR-122's replaced copies stay 50 ms.
- A card scrolled past the view's top edge in a terminal Tiles does not know behind the multiplexer is still blank until its new cut is made and decoded (ADR-237): its old copy's top rows are above the screen and the route cannot crop them. The replay's dragged recording, `kitty/opencode-drag-scramble.txt`, scrolls the card so while the window grows, and is left out of that case.
- A run in that multiplexer on a Mac is still to see it: the replay reads the protocol, not the multiplexer.
- Tests: `a_widened_pane_behind_a_multiplexer_never_leaves_a_shown_card_blank` in `crates/tiles-term/tests/compose_widen.rs`; `behind_a_multiplexer_a_reset_places_each_picture_again_first`, `behind_a_multiplexer_a_moved_band_takes_its_copy_away_and_places_it_again`, `behind_a_multiplexer_without_crops_a_widened_band_places_its_picture_again` and `behind_a_multiplexer_without_crops_a_copy_moves_with_its_rows_until_the_new_cut_is_in` in `crates/tiles-term/src/compose/sink/precut_tests.rs`; `unplaces_only_where_a_multiplexer_passes_pictures_on` in `crates/tiles-term/src/compose/route_tests.rs`.
- Related: [ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md), [ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md), [ADR-236](ADR-236-pictures-pass-a-multiplexer-that-carries-kitty-graphics-to-a-terminal-its-variables-name.md), [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md), [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md), [ADR-248](ADR-248-on-rex-a-card-laid-out-anew-is-its-picture-placed-again.md).
