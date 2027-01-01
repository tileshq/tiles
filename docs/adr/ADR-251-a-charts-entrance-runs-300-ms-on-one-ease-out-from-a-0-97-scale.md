# ADR-251: A chart's entrance runs 300 ms on one ease-out curve, from a 0.97 scale

- Status: Accepted; amends [ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md)'s timings
- Date: 2027-01-01
- Decision: The full entrance keeps its parts and their order but runs 300 ms instead of 450 ms: the card fades in over 300 ms and floats up 10 px from a 0.97 scale over 300 ms, both on the tokens' strong ease-out, its marks grow from 70 to 270 ms and its values fade in from 200 to 300 ms; a dashboard's start cap scales from 200 to 100 ms, so its cards start on whole 50 ms frames, the last at most 100 ms after the first, and a board has entered within 400 ms

## Context

Tiles' motion follows Emil Kowalski's animation skills (`emilkowalski/skills` at f5ea3bc734, `improve-animations` and `emil-design-eng`). A review of the entrance against them found three gaps:

- **Length.** UI motion stays under 300 ms, and a group finishes in about 300 ms. One card took 450 ms and a board of five or more 650 ms. The last 100 ms moved nothing but the values, and the float was under 1 px after 150 ms.
- **One curve.** Curves are shared tokens, and hand-typed near-copies of one are a finding. The float and the scale settled on a constant, (0.22, 1, 0.36, 1), within 0.011 of the tokens' strong ease-out, (0.23, 1, 0.32, 1), which the fade and the values already used.
- **Start scale.** An entrance starts from a scale of 0.9 to 0.97. The card started from 0.985, a quarter of the float's work.

The full entrance stays (the marks grow, then the values fade in), now in 300 ms.

## Decision

- **The tokens** (`motion` in `tokens.json`): `duration_ms` 300, `fade_ms` 300, `float_ms` 300, `float_px` 10, `start_scale` 0.97, `marks_start_ms` 70, `marks_end_ms` 270, `labels_start_ms` 200, `labels_end_ms` 300. The fade already fit in 300 ms and keeps its length, so the first frame a 50 ms route shows is as far faded in as before. The float is cut to the new length. The marks' and the values' spans are two thirds of what they were, so they keep their order: the marks have grown more than nine tenths before the values begin.
- **One curve.** The float and the scale settle on the tokens' `fade_ease`. The engine keeps no settle constant. The marks keep their own grow curve: changing it would change how they look, and that was not asked.
- **A board.** Only the cap on the starts scales: the last card starts at most 100 ms after the first, where it was 200 ms. The start order and each card's own entrance are as before, and starts stay on whole 50 ms frames. So on a board of up to three tiles they are 50 ms apart as before (0, 50, 100 ms), and on four or more neighbouring tiles share a start (a heading and four cards: 0, 0, 50, 50, 100 ms).
- Reduce motion's 150 ms fade, the frame spacing and the 60 fps split ([ADR-104](ADR-104-the-composed-entrance-at-60-fps-where-the-terminal-keeps-up.md)) stay as they are.

## Consequences

- One card's entrance is 7 frames 50 ms apart: the blank first, 5 moving, and the settled card. At 60 fps it is 19. A board's is at most 9, or 25 at 60 fps. Fewer frames are made and sent for each card.
- At 50 ms frames the first frame shown is at 0.60 opacity, as before, 4.0 px low (was 5.2) and at 0.988 scale (was 0.992). The marks start in the second frame shown, and the values fade in the fifth. At 60 fps the first frame shown is at 0.23 opacity, 7.7 px low.
- `tiles check` says `7 frames at 50 ms`, and `tiles run` passes `TILES_FRAMES=7`.
- The design pack carries its own `tokens.json` ([ADR-036](ADR-036-design-pack-seam-and-deterministic-seal.md)), so a build that takes a pack plays the pack's motion values until the pack carries these.
- Tests: `motion::tests` in `tiles-engine` checks the tokens, the 7 frames and that the float and the scale follow `fade_ease`; `tests/crisp.rs` checks the board's starts and lengths; `wrap/entrance_tests.rs` in `tiles-cli` reads each drawn frame's pixels against these moments, computed apart from the engine.
