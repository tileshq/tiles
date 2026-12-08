# ADR-119: On foot no picture is made on the loop: a frame's text goes at once, and a picture not made yet comes in a later frame, its entrance waiting for it

- Status: Proposed, behind the `compose` feature and `TILES_COMPOSE=1` with [ADR-100](ADR-100-the-invisible-screen.md); amends [ADR-114](ADR-114-foots-sixel-steps-are-made-ahead-between-frames.md)'s pictures made on the loop between frames and its reveal made in its own frame, and on foot [ADR-113](ADR-113-a-late-entrance-step-shows-the-next-of-mains-frames.md)'s step later than the whole entrance, which a write that landed late no longer is
- Date: 2026-12-03
- Decision: `tiles run` makes every sixel picture on a thread of its own, and a frame makes none: its text is written at once, and a band whose picture is not made yet gets it in the frame after the maker hands it back, its card's entrance waiting until then

## Context

[ADR-114](ADR-114-foots-sixel-steps-are-made-ahead-between-frames.md) made foot's pictures ahead, between frames, on the loop, so that a step is only a write. Two waits were left, each one of what the agent wrote waiting for a picture to be made:

- A cut card's reveal. Its place is known only with the write that reveals it, the agent's line under its block, which moves the cut card, so its picture was made in the frame that showed it, about 30 ms at scale 1. Live, Claude Code on its main screen in foot 1.16.2 at scale 1: the agent's next line came 16 ms after the before/after board's reveal was read and showed 34 ms after it (ADR-114's open fault).
- A picture made ahead: a write that landed while it was made waited for its end, one make at most.

The entrance asked for is main's, every frame on time, and the agent's text is never held behind a picture.

## Decision

- **A maker.** `tiles run` starts one thread, the maker. The pipe gives each picture to make as a `Job` (`Pipe::ahead`): on the loop only what is cheap is had, which file and which rows (`Art::source`); the maker reads and decodes it, fits it to foot's cells, lays it on the colour under the card and encodes it, and hands it back as an event (`Pipe::made`). One picture at a time.
- **A frame makes none** (`Pipe::owing`). On the sixel route a band whose picture is not made yet is owed: the frame writes its text, the band's cells empty, and the maker makes an owed picture before any picture ahead. The frame after it came back writes it where the band is then. A picture made of a cut or a drawing the band no longer shows is not written; the band owes the one it shows.
- **The entrance waits.** While a card's picture is owed its entrance is put back by as long (`Scene::wait`), the settled card too, so its first frame shows from when its picture is written and every step has its 50 ms on screen. The wait counts from each frame's making, however long that took; the reveal's write puts no owed card's entrance back a second time.
- **A step that lands late waits too.** Each step on foot is a whole picture, and foot may take one in slowly. The time a frame's write takes to land puts every entrance begun back by as long (`Scene::stalled`), but an owed card's, whose wait already counts it. A step that lands later than the whole entrance is no loop away ([ADR-113](ADR-113-a-late-entrance-step-shows-the-next-of-mains-frames.md)): no step is lost to it.
- **A frame that cannot be read** where the maker reads it, gone or broken since it was looked for, gives the settled card's pixels, as a frame not there does and as a picture made in its frame did.
- **A make that panics** is counted; none is made away again, and each picture is made in its frame, as before this record.
- **Every other route is unchanged**: their pictures go ahead to the terminal and they have nothing to make. The maker thread waits idle there.

## Consequences

- What the agent writes reaches the terminal in the next frame, whatever pictures are being made.
- A cut card's reveal writes its text first and its picture a make later (about 30 ms at scale 1). The first frame of the entrance is nearly the colour under the card, so the wait shows as the card's cells empty for that make.
- A card that moves or is re-cut while shown leaves its old cells at once, written over as text, and is drawn at its new place a make later; between, its cells are empty. Before, the agent's text waited for that make. A picture is never written where its card no longer is.
- One more thread in a composed session.
- Tests: `crates/tiles-term/tests/compose_foot_cut.rs` replays foot's live Claude Code run whose board's reveal was made in its frame (`fixtures/compose/foot/claude-board-cut.txt`) through the loop and one maker on the log's clock, 30 ms a picture, the screen read back from the bytes: no write of the agent's waits for a picture, the agent's own and a write every 5 ms from the board's card on, each framed no later than with pictures free; no frame makes one, no picture stands where its card is not, and every moving step of both entrances is on screen 50 ms, give or take a 60 Hz frame, however often the card moved meanwhile. `crates/tiles-term/tests/compose_entrance.rs` holds an owed card's wait, its own entrance alone and counted from each frame's making however long that or its write took (`an_owed_picture_waits_from_each_frames_making_however_long_it_takes`), a step whose write lands late, longer than the whole entrance too (`on_foot_a_step_that_lands_late_puts_the_entrance_back_and_none_is_lost`), and a picture that panics as it is made away; `crates/tiles-term/src/compose/sink/sixel_tests.rs` owed pictures, pictures of what a band no longer shows, and makes that gave none; `crates/tiles-cli/src/wrap/compose/mod.rs` the loop handing pictures to the maker and making none; `crates/tiles-cli/src/wrap/pictures.rs` and `crates/tiles-cli/src/wrap/compose/art.rs` the sources giving a card's pixels on another thread, the settled card's where a frame gives none; `crates/tiles-cli/tests/compose_foot.rs` runs `tiles run` composed on foot through a pseudo-terminal: every step of an entrance reaches the terminal, each its own picture, and a card cut anew writes its text first and its picture after.
