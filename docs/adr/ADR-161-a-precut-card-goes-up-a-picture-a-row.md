# ADR-161: A pre-cut card goes up a picture a row, and a replaced row waits a tick only under its new card

- Status: Superseded by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter and its cutter thread were removed with the older path in pull request 271, so no card goes up a picture a row; on the composed screen's cut-picture route a replaced picture waits by the rules of [ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md) and [ADR-123](ADR-123-a-cut-card-is-never-in-two-pieces.md). Was: Accepted; amended [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md)'s "a replaced picture goes a tick later" and "a whole card is one picture", and [ADR-126](ADR-126-a-replaced-precut-picture-goes-at-the-first-paint-a-tick-on.md), and [ADR-162](ADR-162-a-precut-cards-parts-are-cut-on-a-thread-of-their-own.md)'s part of a partly visible card's rows: a card's rows are cut whole, once, and asked for as soon as the card is in the cache, and a card shown while its entrance's frames are cut ahead shows settled; amended by [ADR-194](ADR-194-the-precut-painter-follows-each-move-of-lines-that-takes-a-picture-with-its-text.md), under which a row follows its line through a scroll inside the margins, a reverse index, `CSI S`, `T`, `L` and `M`, and `ESC c`
- Date: 2026-12-21
- Decision: On the pre-cut route every picture of a card is one image per card row; a replaced row waits a tick only where a body row of its card's new picture overlaps it, and every other replaced row is deleted in the update that places the new picture

## Context

ADR-044 deletes a replaced pre-cut picture a tick (50 ms) after its replacement, never in the same update. Warp decodes a new picture before it draws it: deleting the old picture in the same update left no card for 33 to 100 ms on 23 of 131 swaps. ADR-126 kept that rule and only deleted the old picture sooner, at the first paint a tick on.

The cost is the edge a move uncovers. When the harness moves a card up, the card is placed again higher. `OpenCode` under the wheel does this: it draws its screen again three rows a step, one paint per update since pull request 144. The old picture stays under the new one for 50 to 100 ms. Its bottom rows, a chart's x-axis labels and bottom border, show over the reply text, a ghost copy of the labels.

A whole picture cannot be cut down to its covered part in Warp. Warp ignores kitty's crop rectangle, and placing an image again keeps the old copy too (ADR-011).

## Decision

- **A picture a row.** On `Route::KittyPrecut` each strip goes up as one image per card row, whether it is a settled card or an entrance frame. Each row is placed over one screen row (`r=1`) at the strip's stacking order. The entrance's frames sent ahead are sent as rows too.
- **Every row cut once, ahead, off the relay.** The cutter thread of ADR-162 cuts a card's PNG, or an entrance frame's, into one PNG a row in one job; every cut is a PNG a row (`Cut`). The painter keeps the rows made and places any run of them, so a moved, scrolled or cut card sends rows already made and asks for no new cut.
  - Once a card is in the cache, the painter asks for its rows and its entrance frames' rows ahead, before its block is typed. The entrance is queued for sending once every frame is cut, each frame encoded as the tick's budget sends it, as on main.
  - A whole card typed before its rows are made goes up at once as one picture of `card.png`, as before this record (`Painter::whole_picture`). `OpenCode` types a card within a millisecond of making it in two of the recordings. At the first tick once its rows are made it goes up again where it stands, a picture a row, and the whole picture goes a tick later, under them (`Painter::split_whole`). A move before that replaces the whole picture under ADR-044/126's tick rule, so its edge shows for a tick, as before.
  - A part of a card typed before its rows are made, as a block growing at the foot of a full screen is, has its rows blanked and goes up at the first paint or tick once they are made, about a tick later, as ADR-162 does for a part.
  - A card first shown while its entrance's frames are still being cut ahead shows settled and never plays its entrance, as a card shown before its entrance was in the terminal did before this record. The cut comes before the sending, so the time in which a card typed soon after it reached the cache loses its entrance grows by the cut of the crisp card and its 8 frames: up to about 39 ms for a card and 135 ms for a dashboard a picture in a debug build, not measured in a release build. The recordings type cards 91 to 283 ms after they reach the cache.
  - A card's made cuts are kept up to 64 a card (`MADE_PER_CARD`, 8 before), enough for its crisp rows and every entrance frame's.
- **A covered row waits; a bare row goes.** When a card is placed again, each row of the old picture is judged by where it shows now.
  - It waits a tick, as ADR-044/126 set, if all of these hold: a row of the new picture stands on its screen row; that new row is a row of the card's body (not its first or last row, the shadow's margins) or the same card row; and the old row's columns overlap the new picture's, even where the old row reaches past them, as when the card is placed again narrower or at another column.
  - Any other old row is deleted in the update that places the new picture, after the placements.
  - A row that waits is judged again at the next move, and deleted then if nothing covers it any more.
  - A card that leaves the screen still takes all its rows at once.
- **The painter follows the screen's scrolls.** In a kitty-protocol terminal a full-screen scroll moves the pictures with the text. Full-screen scrolls are a line feed or `IND` at the bottom margin, `NEL`, and `CSI S`.
  - The painter counts scroll lines and keeps, for each strip, the count from when it went up. A row's place now is its place then less the lines scrolled since.
  - Some moves of the lines it does not count: a region scroll, a reverse index at the top, `CSI T`, `L` or `M`, a reset, a resize, and text that may wrap past the last column and ends on the bottom margin. After one of those, where every older row stands is not known, so every replaced row waits a tick, as before, and none is deleted in the update that places its cover.

Warp's blank came from deleting a picture in the same update that placed its cover, and that stays forbidden: a row any body row of the new picture overlaps is never deleted in that update. Only the edge changes: the old rows no new body row overlaps and no new row showing the same card row overlaps. That is the rows no new row overlaps at all, and also those only the new picture's first or last row overlaps, the margins its shadow and corners leave clear, which would show through the card's edge (`keeps` in `Painter::replace`). No new body row ever covered them, so deleting them at once leaves nothing missing.

## Consequences

- A card moved as the painter follows leaves no picture row over the harness's text at any update's end, including each update of a read that holds several, once it stands a picture a row and keeps its width and column.
- The model terminal in `crates/tiles-cli/src/wrap/paint/tests/edge.rs` judges every point a terminal may draw, with a decode delay like Warp's and without one. Its tests:
  - `precut_a_moved_card_leaves_no_picture_over_the_text`
  - `precut_a_card_moved_during_its_entrance_leaves_no_picture_over_the_text`
  - `precut_a_card_moved_in_reads_of_several_updates_leaves_no_picture_over_the_text`
  - `precut_a_moved_card_is_never_blank_where_it_was_drawn`
  - `precut_a_card_typed_and_streamed_under_leaves_no_picture_over_the_text`
  - `precut_a_card_scrolled_by_a_wrapping_line_is_never_blank_where_it_was_drawn`
  - `precut_a_full_width_rule_on_the_last_row_leaves_no_picture_over_the_text`
  - `precut_a_card_placed_again_narrower_or_at_another_column_is_never_blank`

  The first three fail on the painter before this record, with up to 9 rows of the card over the text. With every replaced row deleted at once, the blank tests fail.
- The old one-tick edge remains after a move the painter does not follow, for a card still up as one whole picture, and for a card placed again narrower or at another column. A card moved after any of these still shows its old edge over the text for a tick in Warp, Rex and WezTerm:
  - a region scroll (margins set);
  - a reverse index at the top;
  - `CSI T`, `L` or `M`;
  - `ESC c`;
  - a resize;
  - text that may wrap past the last column and ends on the bottom margin;
  - any move of a whole card typed before its rows are made, before it goes up a picture a row (`Painter::whole_picture`);
  - a card placed again narrower, as when a panel's text right of its tokens bounds it, or at another column: an old row a body row of the new picture overlaps waits a tick, so its part past the new picture's columns shows over the text for that tick. Deleting it at once would leave Warp no card under the new rows until they decode, ADR-044's blank, since Warp ignores the crop that could cut the old row to its covered part.

  A harness that adds its history lines inside a scroll region, as an inline TUI with margins and reverse index does, keeps the old edge. Following region scrolls is left to a later change.
- Replaying the 78 recorded sessions in the gate set through the painter into that model, main at `1736b99d` against this change, with each cut made where it is asked (`TILES_CUT_INLINE=1`):
  - The 10 ms steps showing a picture row off its card's place fell from 1788 to 250 with no decode delay, and from 1701 to 140 with a 40 ms delay. What remains follows the cases above.
  - The steps losing a body row fell from 21 to 7 with no decode delay, and from 59 to 7 with a 40 ms delay.
  - No session got worse on either count.
  - With the cutter on its own thread the counts are 1805 to 250 and 1718 to 140 for the rows off their place, and 20 to 7 and 55 to 7 for the lost rows, again with no session worse.
- The card-arrival cost ADR-162 asks to measure again holds. Release builds were measured with `fixtures/pane/dashboard.json` (152 by 61 cells, 14 frames) and its lead card, typed on a 100 by 160 screen at the top and at the foot. No feed or tick took over 4.7 ms, against at most 7.9 ms on main, and the dashboard's entrance played to its end, as on main. At the foot the card went up on its first row, a read before main. This was measured before a whole card typed ahead of its rows went up whole; that placement sends the card's PNG as it is, with no cut.
- The cost of a picture a row, measured with the painter's own cut and encode over 66 card PNGs (64 goldens and the readme's card and dashboard):
  - The rows' PNGs total 10.7% more bytes than the whole pictures, and 12.8% more on the wire to kitty, from 4.6% to 21.5% a picture. The readme card (1280 by 736 px, 20 rows) goes from 52.5 KB to 58.3 KB a placement, the dashboard (41 rows) from 238.6 KB to 249.7 KB, and grouped and stacked bars cost the most.
  - A move sends N `a=T` placements, one a row, where one was sent; an entrance tick places N frame rows (`a=p`, about 45 bytes each, about 1.8 KB for 41 rows where one was 38 bytes); an entrance sent ahead is 8 × N images, 344 in one tick for a 43-row card.
  - Each card's crisp picture and its 8 entrance frames are each decoded and encoded again as N PNGs on the cutter's thread, about 39 ms for the card and 135 ms for the dashboard a picture in a debug build; a release build was not measured for this.
  - The painter keeps up to 64 cuts a card (`MADE_PER_CARD`, 8 before) for up to 16 cards (`MADE_CARDS`), up to 9 row sets a card: about 30 MB for 16 dashboards.
- A picture a row would spend an image id a row at every move, 23 to 61 where one was spent, about a thousand a second while `OpenCode` scrolls, and each id a session spends is one an earlier session's card in Warp's scrollback may hold (ADR-044). So a row deleted while it stands on screen gives its id back, whether it was replaced, its card left the screen, or the alternate screen it stood on was left, and so does an entrance frame sent ahead and never placed; the painter takes such ids again from the next write on, before any new one (`Painter::delete_row`, `Painter::take_image_id`). A row deleted where it may stand in the scrollback or in the main screen's history, or whose place is not known, keeps its id spent, since Warp repaints every placement of an id sent again. An entrance cut as it is placed takes its ids then, and none ahead. A whole card's one picture is retired under the tick rule with no row to judge, so its id stays spent: one id a card's arrival, and one a move before its rows are made. The ids given back in a write are taken again lowest first, and cards leaving together are deleted in card order, so the ids a write takes follow from what it deletes, not from a hash map's order, and a recorded session replays the same ids every run (`precut_ids_given_back_on_leaving_the_alternate_screen_are_taken_lowest_first`). A session's ids are then bounded by the rows on screen at once and the cards it shows, not by its moves: over a 10-row card, `precut_a_long_scroll_of_a_moved_card_takes_a_bounded_run_of_ids` turns the wheel 300 steps and sends 32 ids, where a new id a row placed sent 2730, and `precut_a_card_scrolled_off_and_back_takes_a_bounded_run_of_ids` takes the card off the screen and back 75 times and sends 20, where 538 went with ids of cards that left spent; each allows 40, four times the card's rows.
- Each row is cut from the card's pixels at whole pixel rows: of a picture `H` pixels high and `n` rows, row `k` (from 0) takes `round(k × H / n)` to `round((k + 1) × H / n)`, so no pixel row is lost when `H` is not a multiple of `n`. Whether Warp, Rex, WezTerm or VS Code shows a seam between rows is not proved. ADR-044's open question about a seam between strips now applies to every row boundary.
- A strip placed short of its copy is no longer placed again once a fuller part is made: rows are cut whole, so no strip is short for want of a cut.
- Two copies of a body row still overlap for one tick while a card moves. They sit under the new picture, where they cannot be seen.
- Test changes:
  - `precut_no_update_deletes_a_picture_it_replaces` now checks every row: no update deletes a covered row it replaces.
  - `precut_a_card_typed_before_its_rows_are_cut_goes_up_whole_at_once` types a card whose rows the cutter holds and finds it whole in that write, then a picture a row; ADR-162's `precut_a_card_gone_while_its_part_is_cut_is_never_placed` is now `precut_a_card_gone_while_its_rows_are_cut_never_places_them`, its card placed whole first.
  - `precut_a_card_typed_while_its_frames_are_cut_ahead_stays_settled` takes the place of ADR-162's `precut_an_entrance_waits_for_its_frames_part_and_loses_no_frame`: such a card shows settled.
  - `precut_a_whole_card_moved_before_its_rows_are_cut_leaves_its_edge_one_tick` moves a card placed whole while the cutter holds its rows: it goes up whole again, and the old picture goes at the next tick, with nothing placed again there. `precut_a_whole_card_at_a_panel_goes_up_cropped` keeps main's crop at a side panel.
  - `precut_an_entrance_dropped_with_frames_unsent_gives_their_ids_back` and `precut_a_whole_card_with_rows_off_screen_keeps_its_id_spent` pin which ids go back.
  - The model terminal's runs let the cutter make what it was asked within each tick, as a release build does, so a card placed whole splits before the wheel turns; the composed test of main's two routes cuts the card's frames before its block is typed; `warp_draws_a_placed_picture_without_placeholders` allows the whole card before its rows.
  - The Warp pseudo-terminal tests `warp_draws_a_placed_picture_without_placeholders` and `warp_sends_the_entrance_ahead_and_ends_on_the_crisp_card` expect a picture a row.
- Not yet seen in Warp. The Mac check plays the same card swaps from the painter before this record, from this one, and from one that deletes every replaced row at once. It counts blank and stale stills over at least 100 swaps of each.
- Related: [ADR-011](ADR-011-surfaces-v0-1.md), [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-126](ADR-126-a-replaced-precut-picture-goes-at-the-first-paint-a-tick-on.md), [ADR-162](ADR-162-a-precut-cards-parts-are-cut-on-a-thread-of-their-own.md).
