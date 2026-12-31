# ADR-126: A replaced pre-cut picture goes at the first paint or tick a tick after its replacement

- Status: Accepted; amends [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md)'s rule that a replaced picture goes at the first tick at least 50 ms later; amended by [ADR-161](ADR-161-a-precut-card-goes-up-a-picture-a-row.md), now superseded by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): only a replaced row a body row of its new card overlaps waits; every other replaced row is deleted in the update that places the new picture; a replaced row deleted on screen gives its image id back, taken again from the next write on, so the copies placed at every step of a scroll spend a bounded run of ids; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter (`crates/tiles-cli/src/wrap/paint.rs`) was removed with the older path in pull request 271, so what this record names of it, its code and its tests, describes no code on main
- Date: 2026-12-04
- Decision: On the pre-cut route a picture replaced by another is deleted in the first paint or tick at least one tick (50 ms) after its replacement went up, still never in the update that places the replacement

## Context

ADR-044 deletes a replaced pre-cut picture a tick after its replacement, because Warp showed no card while it decoded the new picture when both went in one update. It deleted them only on the painter's own tick, which runs every 50 ms, so a replaced picture stayed 50 to 100 ms.

`OpenCode` scrolls by drawing its screen again, three rows to a wheel step, 17 to 58 ms apart. Each step places the card again a step higher or lower. In a recording of Tiles 0.3.0 with `OpenCode` in Rex on 2026-12-04, three copies of a card, three rows apart, showed at once during a scroll (14458 ms, frame 413), which read as the card stretched and dragged. The extra copies cleared about 50 ms after the scroll stopped.

## Decision

- The replaced pictures whose time has come are deleted at the start of every pre-cut paint as well as on the tick (`Painter::bury`, called from `Painter::paint`).
- A replaced picture still has at least one tick on screen after its replacement went up, and is never deleted in the update that places the replacement, so Warp keeps the rule ADR-044 proved.

## Consequences

- During a scroll, the harness's own output paints every step, so a replaced copy goes at the first step or tick after its 50 ms instead of only at a tick, up to 50 ms later than that. Fewer copies overlap; how many show at once still depends on how fast the steps come.
- Two copies a step apart can still show for 50 ms while a card moves. Only a terminal that shows a new picture in the update that places it could delete the old one at once; whether Rex does is untested, as is the placeholder route in Rex ([ADR-062](ADR-062-rex-is-named-and-stays-pre-cut.md)).
- `precut_a_replaced_picture_goes_at_the_first_paint_a_tick_on` in `crates/tiles-cli/src/wrap/paint/tests.rs` checks the timing, and `precut_no_update_deletes_a_picture_it_replaces` still checks that no update deletes the picture it replaces.
- Related: [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-057](ADR-057-precut-fence-resize-and-waiting-rows.md), [ADR-062](ADR-062-rex-is-named-and-stays-pre-cut.md).
