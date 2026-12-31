# ADR-113: On the composed screen a late entrance step shows the next of main's frames, and the frames after it are put back

- Status: Accepted; amends [ADR-104](ADR-104-the-composed-entrance-at-60-fps-where-the-terminal-keeps-up.md)'s late steps that skip frames by the clock; amended on foot by [ADR-144](ADR-144-on-foot-no-picture-is-made-on-the-loop.md): a step held in a frame's making, a write that lands late or a loop woken late is put back however long, not gone on by the clock; only a session suspended is the loop away
- Date: 2026-12-02
- Decision: When an entrance step comes later than its time, the composed screen shows the frame after the one shown, never past the next of main's frames, and puts the rest of the entrance back by as much; a step later than the whole entrance goes on by the clock

## Context

[ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md) picks the frame on screen by the clock, `floor(elapsed / 50 ms)`: a late tick skips to the frame for the time passed. [ADR-104](ADR-104-the-composed-entrance-at-60-fps-where-the-terminal-keeps-up.md) kept that on the composed screen, at 60 fps too.

On foot ([ADR-105](ADR-105-foot-plays-mains-entrance-frame-by-frame.md)) each step is a whole sixel made when its time comes. Read from the bytes foot was sent on 2 December (foot 1.16.2 in weston at scale 1 and 2, `OpenCode` and Claude Code with a scripted model, a design-pack release build, a host load of 1.9 to 4.7): every card played main's 9 frames, but the before/after board, main's 11 frames over 500 ms, stepped 63 to 125 ms late in 9 of 20 runs. In one run, Claude Code's main screen at scale 2, the picture after the second frame came 113 ms later and was the fourth: the third was never sent. The agent wrote nothing during the entrance. A debug build at a load of 9 to 10 sent a card 7 of its 9 pictures, 71 to 84 ms apart; the scene held as those steps were plays frames 1, 2, 4, 5, 7 and 8, then the settled card.

The entrance asked for is main's entrance, frame for frame and on time, in every terminal.

## Decision

- **No frame of main's is left out.** Before each frame is arranged, an entrance whose clock has gone past the next frame that must show goes no further than that frame (`Scene::keep_pace`). At 50 ms that is the next frame. At 60 fps, where every frame drawn plays, it is the next of main's, every third, and the frames between may still be skipped (ADR-104). A card that plays main's frames alone at 60 fps keeps each of them. The settled card ends every entrance.
- **The rest keep their time from it.** The frames after the late one are put back by how late it was (`Entering::behind`), so each has its own 50 ms (or 16.7 ms) from it, and the settled card comes after the last moving frame has had its time.
- **A step later than the whole entrance is the loop away, not a late step.** A view held, a session suspended: the entrance goes on by the clock, as ADR-030's late tick does. On foot only a session suspended is ([ADR-144](ADR-144-on-foot-no-picture-is-made-on-the-loop.md)): a loop a busy host woke late, however late, puts the rest back as any late step does.

## Consequences

- An entrance with late steps ends later than main's by as much as its steps were late; an entrance with none is unchanged, frame for frame and on main's times.
- Main's own painter outside the composed screen (`crates/tiles-cli/src/wrap/paint.rs`) is unchanged: its late tick still skips (ADR-030). (Amended by [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md): the painter was removed with the older path in pull request 271, so no path outside the composed screen remains.)
- `crates/tiles-term/tests/compose_entrance.rs` holds the loop as the live runs recorded it, on every route at 50 ms and at 60 fps (`a_late_frame_keeps_every_one_of_mains_frames`). `crates/tiles-term/src/compose/scene_tests.rs` plays a late step frame after frame (`a_late_frame_shows_the_next_frame_and_each_after_it_its_time`); its tests that jumped from a reveal to the settled card now wake at each step, as the pipe's due time does.
