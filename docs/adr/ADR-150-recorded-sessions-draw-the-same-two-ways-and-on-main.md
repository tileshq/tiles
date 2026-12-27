# ADR-150: Recorded sessions are drawn by every path that must agree, and every pull request's frames are compared with main's

- Status: Accepted; amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter is gone, so the harness compares the text sink with each picture sink only, and is compiled for every test build
- Date: 2026-12-14
- Decision: A test-only harness replays each recorded session under `fixtures/compose/` through the composed screen on every sink and the painter on every route, compares the pairs that are defined to draw the same outside the cards' rows, and writes each path's frames; CI's `differential` job runs it on a pull request's head and on main and fails at the first frame that differs, unless a maintainer's `draws-differently` label accepts the change

## Context

Two programs draw a session: the painter, which ships, and the composed screen ([ADR-100](ADR-100-the-invisible-screen.md)), behind a feature. ADR-100's gate asks that "the terminal's own text equals the older path's on those sessions, outside the cards' rows", and nothing checked it. The compose gate builds only `crates/tiles-term`, so a change to the painter leaves it byte for byte the same; a painter change was judged by replaying recordings through it by hand, main against the head, and each such replay found faults the change's own tests passed.

## Decision

`crates/tiles-cli/src/wrap/differential.rs`, compiled only for tests with the `compose` feature, since the painter is private to the crate:

- **Paths.** The composed screen on the text, kitty placeholder, placeholder steps, pre-cut and sixel sinks, and the painter on the text, kitty placeholder (with motion), pre-cut (with motion) and sixel routes: nine. Each is driven as `tiles replay` and the wrapper's loop drive it: the pipe's frames when due, the painter's ticks every 50 ms. Pictures are stand-ins of one colour, and entrances are main's 10 frames 50 ms apart. The keys a log recorded are not played, as `tiles replay` plays none.
- **The terminal.** Each path's bytes go to a `vt100` terminal. A frame is that terminal after one write: every row's text, colours and styles, the cursor, and each picture command with where the cursor stood, its image and placement ids named by the order they came in. A sized text (`OSC 66`) is drawn as its own text, as a terminal that draws them shows it and as the composed screen writes it; `vt100` drops it, and every `OpenCode` session differed by that alone.
- **What agrees.** Eleven pairs: the painter and the composed screen on each of the four protocols, and the text route against each picture route of either path. They are compared at the log's quiet points, 400 ms after a record that no record follows for that long and 2 s after the last, where the composed screen holds nothing back: between two such points each path draws at its own pace. The rows a block's tokens take on the agent's screen, the row over and under each block, and the rows of the composed screen's bands are left out. A difference names the session, the two paths, the quiet point, each path's frame and the rows.
- **Known faults.** A pair that differs on a fixture fails the test unless it is listed in `KNOWN` with its session; a listed fault that no longer shows fails it too, so its fix removes its line.
- **Main against the head.** With `TILES_DIFF_OUT` the test writes each path's frames, each distinct row once and each frame by its rows. The `differential` job runs it on the pull request's merge commit, which also judges the pairs, then on main (the merge commit's first parent) with the head's harness copied in and the head's fixtures named, and `scripts/differential.py` reports, for each session and path, the first frame that differs, its time, the rows, the cursor and the pictures. Any difference fails the job unless a maintainer adds the `draws-differently` label, which keeps the report; a harness that does not build on main fails it the same way.

The text route is compared with the picture routes because the route changes how a card is drawn, never where the conversation stands; the composed text sink writes no card at all.

## Consequences

- The job builds `tiles-cli` with the feature twice, the second time only its own crates, and replays about thirty sessions through nine paths twice.
- A pull request that changes how anything is drawn shows its first differing frame per session and path in the job's summary, and needs the label.
- The fast checks of the harness run in the ordinary suite: a difference planted in one session is found at its quiet point and on its row alone for every pair, a difference under a card is not one, and the frames file holds each row once.
- `TILES_DIFF_LOGS` replays other logs, binary or text, through the same test; recordings outside the repository stay outside it.
- Quiet points are few in a scripted recording, so a difference that shows only while a session is busy is not compared between two paths; it is still caught main against the head, which compares every frame.
- The job sets `TILES_CUT_INLINE=1` on both sides, so the painter's pre-cut route cuts each part where it is asked rather than on the cutter's thread ([ADR-162](ADR-162-a-precut-cards-parts-are-cut-on-a-thread-of-their-own.md)), and replays draw the same every run. The job therefore never sees the thread's ordering: a job refused at the bound, or dropped while waiting when a card moves or goes. Only the cutter's own tests cover that.
- Related: [ADR-026](ADR-026-formal-verification.md), [ADR-055](ADR-055-main-skips-a-tree-its-pull-request-passed.md), [ADR-064](ADR-064-ci-runs-in-parallel-and-skips-what-a-change-cannot-reach.md), [ADR-100](ADR-100-the-invisible-screen.md).
