# ADR-162: A pre-cut card's parts are cut on a thread of their own and go up a tick later

- Status: Superseded by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter and its cutter thread were removed with the older path in pull request 271, so no card's part is cut on a thread of its own. Was: Accepted; amended [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md)'s partly visible card, sent as a new picture of its visible rows in the paint that shows it, and [ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md)'s entrance by the clock on the pre-cut route, whose clock stood while a frame's part was cut; its part of a partly visible card's rows was amended by [ADR-161](ADR-161-a-precut-card-goes-up-a-picture-a-row.md): a card's rows were cut whole, a PNG a row, once, and asked for as soon as the card was in the cache; a whole card typed before they were made went up whole at once; a card shown while its entrance's frames were cut ahead showed settled
- Date: 2026-12-21
- Decision: On the pre-cut route every part of a card's picture or of an entrance frame that has to be cut out (read, decoded, cut and encoded) is made on a thread of its own, the cutter; the paint asks for it and places it at the first paint or tick once it is made, about a tick later, and no feed or tick waits for it

## Context

The painter runs on the relay's thread. What the harness writes reaches the terminal only once the painter's feed or tick has returned, so whatever a paint does, the coding tool waits for. Since ADR-044 the pre-cut route (Warp, Rex, WezTerm, VS Code, herdr) sends a card shown in part, cut at the screen's edge, at a harness's input box or by a viewport like `OpenCode`'s, as a new picture of its visible rows. The paint cut it: it decoded the card's PNG, cut the rows and encoded them again. For an entrance frame shown in part it also read the frame's file first. A whole card or a whole frame needs no cut: its own PNG goes as it is.

A dashboard's part takes hundreds of milliseconds to cut. The fix for a moved card's stale edge (ADR-161, on a branch of its own, not yet merged) sends every picture one image a card row, so every card and every entrance frame is cut. Measured with that fix at card arrival, release build, `TILES_SCALE=2`: the largest single tick was 908 ms for a dashboard (main 9.5 ms) and 50 ms for a single card (main 1.1 ms), over the 16 ms budget for one step.

On 21 December it was decided to move the cutting onto a worker thread, as the composed route makes its pictures on a thread of its own (ADR-144), as its own change first, with the stale-edge fix on top: "A card about one tick later is acceptable; going over the 16 ms budget is not."

## Decision

- **The cutter.** One thread (`wrap::cutter`), started at the first cut, so a session that cuts nothing has none. The paint asks for a part with what is cheap to have now (`Pictures::cut_work`): the card's geometry, already read, which file and which rows. The thread reads the frame's file, decodes the picture, cuts its rows as the paint did and encodes them as one PNG. The files keep the limits they had: 16 MiB a file, 16384 pixels a side and 2^26 pixels.
- **Bounded, owed first.** At most 16 parts wait; an ask past that is refused and the paint asks again later. A part a card on screen waits for goes before any part cut ahead. A card's new owed part takes the place of its owed parts still waiting, and of its parts ahead still waiting for other rows; a part it now waits for that was asked ahead, as an entrance's next frame is, becomes owed. So a card moved again before its part is cut waits only for the part for where it stands, behind at most the part being cut, and an entrance moved by output goes on a frame a cut or so once the output stops, never behind the parts asked ahead for places it has left.
- **Placed once made.** The paint asks and goes on. The rows the part covers are blanked as before, and the card's pictures already on screen stay where they are, until the first paint or tick once the part is made. Each tick takes what the cutter has made. A part made once is kept (8 a card, 16 cards) and sent again as it is while the card only moves, as ADR-044's band was.
- **A part that grows.** A card typed at the foot of a full screen grows a row at a time, often faster than its part is cut. Until the part of all its rows is made, the newest part made from the same first row goes up, and the rows under it come as a strip of their own once cut, as a strip under a card's strips did before. Once the part of all its rows is made, it goes up as one picture. A card still being typed is placed again at most once a tick (ADR-044); one that waits for the tick asks for its part at once, so the tick has it.
- **The entrance waits.** An entrance frame whose part is being cut holds the entrance's clock from that frame's first paint until it goes up, as an owed card's entrance waits on the composed route (ADR-144), so every frame still shows its 50 ms and none is skipped. Each frame's part asks for the next frame's same rows ahead. With the first frame's part, the crisp card's same part is cut ahead too, so an entrance dropped because its part is too large to send in a tick shows the crisp card at once.
- **Never placed.** A part of a card that leaves the screen while it is cut, or is drawn again (`tiles theme`), is never placed: a part waiting is dropped, and one being cut comes back under a ticket no longer asked for and is thrown away. A card drawn again forgets every part made of its old picture.
- **Failures.** A part that panics, or whose file is gone or no picture, gives nothing, as a picture that cannot be had did: a part of the crisp card leaves its rows blank, and an entrance frame's part drops the entrance, whose clock no longer stands, and shows the crisp card. If the thread cannot be started, each part is cut where it is asked, as before.
- **Shutdown.** The painter's end closes the cutter's queue and joins its thread, which ends the part it is on first.
- **Unchanged.** A whole card and a whole entrance frame go as their own PNG, at once. Every other route is unchanged.

## Consequences

- No feed or tick of the pre-cut route decodes or encodes a picture. Measured at card arrival in the setup above, a row every 20 ms and a tick every 50 ms, median of 3 runs:

Each step in ms:
- main is 00126bb0;
- "this change" is this branch's cutter, with an entrance sent ahead encoded when it is queued, as here.

Release build, `TILES_SCALE=2`, a 16x34 px cell, 160 columns, 100x160 screen, the first row 2 s after the card is in the cache. "Foot" is a block typed at the foot of a full screen, where parts are cut. "Top" is one with room on screen, where the whole card goes up uncut.

| Card | Where | Build | Largest feed | Largest tick |
|---|---|---|---|---|
| Dashboard (152x61) | foot | main | 233 | 135 |
| Dashboard (152x61) | foot | this change | 2.95 | 7.30 |
| Dashboard (152x61) | top | main | 2.6 | 7.1 |
| Dashboard (152x61) | top | this change | 2.66 | 8.21 |
| Single card (38x15) | foot | main | 6.3 | 6.7 |
| Single card (38x15) | foot | this change | 1.43 | 1.31 |
| Single card (38x15) | top | main | 1.4 | 1.2 |
| Single card (38x15) | top | this change | 1.33 | 1.14 |

The largest single step in any run of this change was 8.97 ms, under the 16 ms budget. The later queue changes (a card's newest owed part, a part asked ahead promoted to owed, its stale parts ahead dropped) were not timed again: they only move entries in the queue. The stale-edge fix on top was measured only with an entrance sent ahead encoded a frame at a time; with every frame encoded when queued, as here, its dashboard's first tick took 15 to 20 ms, so that encoding lands with ADR-161, which must measure it again.

On main, the dashboard typed at the foot was last placed 6.4 s after its first row, as the relay fell behind the harness. With this change it is last placed 1.2 s after its first row, as soon as its last row is typed.

- A part of a card shows about a tick (50 ms) after the paint that called for it, longer when the cutter is on a dashboard, whose part takes it 100 ms or more. Meanwhile the rows the card will take stand blank: a card shown in part from its first row shows its first row's part a tick later; an entrance frame shown in part waits for it and plays on from there. A whole card shows at once, as before.
- A card scrolled faster than its part is cut, as a dashboard shown in part that the harness's output scrolls a row a line, keeps its last part where it was placed while it moves, and its new rows stand blank. Once the output pauses it catches up one cut later: it goes up where it stands within the part being cut then, its own part and a tick, as each move drops the parts still waiting for places it has left. With parts that take 100 ms and 150 ms to cut, it goes up about 200 ms after the output stops; cutting every place it passed in turn took 1.6 s and 2.6 s. Typing stays smooth all the while: no feed or tick on the output path waits on a cut.
- One more thread in a pre-cut session that cuts.
- Tests: in `crates/tiles-cli/src/wrap/paint/tests.rs`, `precut_a_card_arriving_at_the_foot_is_never_cut_on_the_relay_thread` types a card with an entrance at the foot of a full screen and fails while any cut runs on the relay's thread (on main 19 of 19 did); `precut_a_card_gone_while_its_part_is_cut_is_never_placed`, `precut_a_card_drawn_again_while_its_part_is_cut_shows_only_its_new_picture` and `precut_an_entrance_waits_for_its_frames_part_and_loses_no_frame`, `precut_an_entrance_whose_frames_part_cannot_be_had_shows_the_crisp_card`, `precut_a_card_scrolled_by_output_goes_up_one_cut_after_the_output_stops`, which scrolls a 23-row card 20 rows with parts that take 150 ms and fails while the card waits for the parts of places it left, and `precut_an_entrance_scrolled_by_output_goes_on_a_frame_a_cut_after_the_output_stops`, which scrolls the same card during its entrance and fails while its next frame waits behind the parts asked ahead for places it left. The tests that placed a part in the paint that called for it now place it at the tick once it is cut (`cut_by`), and the `OpenCode` replays allow a typed row blank until that tick. In `crates/tiles-cli/src/wrap/cutter.rs`: the thread, owed before ahead, a card's new owed part in place of those waiting, a part asked ahead that a card now waits for made owed and its parts ahead for other rows dropped, the bound, forgotten parts never cut, a panic giving nothing, and the join at the end. In `crates/tiles-cli/src/wrap/pictures.rs`: `a_cut_made_on_another_thread_is_the_cut_made_here`, `a_cut_of_what_is_not_there_gives_nothing` and `a_cut_is_read_decoded_and_encoded_only_by_its_work`, which writes a frame's file again between the ask and the work and finds the card's pixels decoded only once its work runs.
- Not yet seen in Warp. The Mac check looks at a card arriving: its rows blank for about a tick, then the card, with no stale edge, no flicker and the entrance at its pace.
- Related: [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-126](ADR-126-a-replaced-precut-picture-goes-at-the-first-paint-a-tick-on.md), [ADR-144](ADR-144-on-foot-no-picture-is-made-on-the-loop.md), [ADR-145](ADR-145-inline-card-shows-from-the-foot-without-a-blank-hole.md).
