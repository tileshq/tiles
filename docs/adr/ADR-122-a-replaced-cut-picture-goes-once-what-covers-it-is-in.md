# ADR-122: A replaced cut picture goes once the copy of its card at its place has been in the terminal a tick, and never before a frame that shows its card elsewhere

- Status: Accepted; its "a copy of its card at its row and column" is superseded by [ADR-123](ADR-123-a-cut-card-is-never-in-two-pieces.md): only a copy that covers all its rows and columns keeps a replaced picture, and a card cut shorter where it stands or drawn in several bands changes in one update
- Date: 2026-12-03
- Decision: On the composed cut-picture route a replaced picture is deleted once a copy of its card at its row and column has been in the terminal a tick, counted from when the loop says the terminal took that copy in; where nothing of its card stays at its place it is deleted in the draw's own update after what replaces it was placed; a heavy frame made while such a delete must wait is kept until it may go, a tick at most, and written after it
- Supersedes: [ADR-115](ADR-115-a-moved-cut-picture-is-never-at-two-places.md)'s "a copy replaced at its own place goes a tick later, before the next frame's pictures, or before a heavy frame" and its immediate delete of a replaced copy whose card has no band at its place

## Context

A fresh reading of ADR-115's branch found two faults by bytes, replayed through the pre-cut sink at a terminal reading 1 GB, 4 MB and 1 MB a second (`tests/compose_warp_wheel.rs`):

- **A blank after a resize.** `Precut::reset` marks every copy replaced. The rule that deletes a replaced copy whose card is no longer at its place set it due at once. `Pipe::expired_first` then wrote that delete in an update of its own, before the heavy frame with the new picture. In the replay of a recorded Konsole session (`fixtures/compose/konsole/opencode.txt`), the card had no picture at all for 167 µs, 42 ms and 167 ms at those rates.
- **Early deletes.** Before a frame of 64 KB or more, the copies replaced by an earlier frame went "a little before their tick", and a tick counted from the draw's clock, not from when the terminal had read the replacement. Copies went with nothing older covering their place, down to 11 µs after their replacement was read. Warp shows no card until it has decoded a picture, 33 to 100 ms (ADR-044).

## Decision

- **Coverage, not a timer.** A replaced copy goes once a copy of its card at its row and column has been in the terminal a tick. The tick counts from when the loop says the terminal took that copy in (`BandSink::landed`, after the frame's write). Until then the newest replaced copy there that was in a tick stays, and those under it go.
- **The spot rule goes inside the frame.** A replaced copy where nothing of its card stays is deleted in the draw's own update, after what replaces it was placed, never before the frame. A moved copy's old picture joins the replaced ones at its place (`Precut::moved`), so it goes in that update unless another copy of its card is still settling there.
- **Deletes go first, as the terminal stands.** The pipe asks the sink for the deletes that may go before it draws (`BandSink::expired`). They are written at the start of a light frame's update, or in an update of their own before a heavy frame.
- **A heavy frame waits for them.** A frame of `HEAVY` bytes or more made while a replaced copy cannot go yet is kept until it can, a tick at most (`BandSink::holds`). It is written after that delete (`BandSink::freed`), and nothing is uploaded meanwhile. A slow terminal would otherwise read the delete only after the whole frame.
- **The pipe wakes when a replaced copy may go** (`BandSink::wake`), not a fixed tick after the last frame, and sends no upload while one waits (`BandSink::going`).

## Consequences

- In the replay, over the wheel scenes and every recording at three rates: no card at two places, no card the frame shows without a picture, no picture taken away while every copy at its place came in an earlier update less than a tick before, every delete inside a synchronized update, every replaced copy under the wheel gone within 100 ms.
- A replaced copy stands under its replacement longer on a slow terminal: until the terminal has read the frame with its replacement, plus a tick. In the Konsole resize this is 208 ms at 1 MB a second and 84 ms at 4 MB, where ADR-115's branch left the card blank instead. Nothing judges how long a replaced copy stands on the recordings. foot's recordings show copies standing 1 to 2.7 s, as they did before this change; that is open.
- A heavy frame may go up to a tick later than it was made.
- The swap stays: a moved card's spare is placed with `a=p`, and the old copy is deleted in the same update. Whether Warp shows the new copy at once is not proven. A probe on Warp decides it, a few hundred times in each of four arms: A, this swap (sent with `a=t` a tick or more before, then placed and the old copy deleted in one update); B, the control, the old copy deleted a tick later in an update of its own (ADR-044's measured shape); C, a positive control, a picture sent and placed with `a=T` and the old copy deleted in one update, which should blink; D, the spare placed under the old copy a tick ahead, then placed at the new spot with that placement and the old copy deleted in one update. What each outcome changes:
  - A and B do not blink and C does: the swap is safe and this record stands as it is.
  - A blinks and B and D do not: Warp decodes a picture when it is first placed, not when it is sent. A moved card's spare is then placed under the old copy a tick ahead, D's shape, after a failing test in which the replay counts a picture's first `a=p` as a decode, as it counts `a=T`.
  - A and D blink and B does not: Warp decodes at every placement. A moved card then avoids either standing at two places for a tick or a blink, not both; which it keeps is a product decision, recorded in a new record that supersedes ADR-115 or this one.
  - C does not blink, or B does: the probe does not tell the arms apart; it runs again with a shorter frame before anything is concluded.
- Three paths still place a picture sent at that moment (`a=T`) and delete the copy it replaces in the same update: a card moved mid-entrance, a copy that waited past `LATE`, and a cut the card no longer shows once its spare is ready. That is arm C's shape. If C blinks on Warp, those paths blink too, and each needs the shape the probe proves safe.
- Tests: `a_card_is_never_at_two_places_at_once`, `a_card_the_frame_shows_is_never_without_its_picture`, `a_picture_is_taken_away_only_once_what_replaces_it_was_up_a_tick`, `a_replaced_picture_goes_within_100_ms_however_slow_the_terminal` and `a_picture_taken_away_goes_in_a_synchronized_update` in `crates/tiles-term/tests/compose_warp_wheel.rs`.
