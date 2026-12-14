# ADR-105: On the invisible screen foot plays main's entrance, each engine frame a whole sixel drawn by main's clock

- Status: Proposed, behind the `compose` feature and `TILES_COMPOSE=1`, as [ADR-100](ADR-100-the-invisible-screen.md) is; amends [ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md)'s sixel entrance of at most three whole pictures
- Date: 2026-12-02
- Decision: The sixel pictures play every engine frame of main's entrance (ADR-030), each a whole sixel laid opaque on the colour the card sits on and drawn when main's clock says, a dashboard's own frames included

## Context

[ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md) has every route play the entrance by the clock: the card fades in over 300 ms and floats up from a slightly smaller size over 400 ms, its marks growing, one engine frame each 50 ms from the card's first showing, and the settled card once the moving frames have had their time. On the invisible screen kitty, Ghostty, iTerm2 and the cut route play it so.

[ADR-103](ADR-103-an-unknown-terminal-is-composed-by-its-answers.md) gave foot sixel pictures and an entrance of at most three whole pictures, picked from the session's frames over the same 400 ms. A sixel cannot be named by cells or placed again from a copy the terminal holds, so each step is a whole picture sent; three steps kept the bytes low. Three pictures 133 ms apart do not read as a fade, and a dashboard, longer than one card's entrance, was cut off at one card's length with its later cards jumping in whole.

## Decision

- **Every frame.** The sixel sink draws each moving engine frame of the entrance, frame k at (k - 1) x 50 ms from the card's first showing, and the settled card after the last, as kitty does. Reduce motion plays its own four frames the same way.
- **A dashboard** plays its own frames on its own clock, as on the other routes.
- **The fade** is drawn into each picture: a frame is laid opaque on the colour the card sits on, so a frame at part opacity shows that colour through it, and each covers the one before.
- **Unchanged from ADR-103**: where the colour a card sits on is not known, the card comes whole with no entrance; no picture reaches the last row; pictures are whole sixel rows inside their cells.

## Consequences

- One card's entrance sends eight whole pictures in 400 ms where it sent three, each about as large as the settled card's (16 and 20 KB for two real cards at foot's cells, 7 ms each to encode in a release build). Nothing is sent ahead; each frame is made when its time comes ([ADR-114](ADR-114-foots-sixel-steps-are-made-ahead-between-frames.md) amends this: each is made ahead, between frames, so a step is only a write).
- The fade's colours are the sixel encoder's, as the settled card's are: each picture's own palette at whole percents. A mark's colour (one that fills a 2x2 block) keeps a register of its own; an edge shade shares the nearest register within 2 percent on every channel; 256 registers at most. That palette replaced the encoder's fixed cube and grey ramp, which turned dark cards teal, so the sizes and time above are the cube's. Against the cube, over 60 pictures of 10 card types, light and dark, at foot's scale 1 and 2: a picture is 1.43 times the bytes (1.35 to 1.69) and encodes in 0.84 of the time, and foot takes 1.8 to 2.0 times as long to read it (median over two runs; a DA1 reply timed after each picture, foot 1.16.2 at nice 19 on a heavily loaded host, load 16 to 18): a median of about 2 ms against 1 at scale 1, 9 to 11 against 5 for a card at scale 2, 19 to 20 against 11 to 13 at twice that width; the worst seen 41 to 48 ms, one picture 856 px wide at scale 2, against a step of 50 ms ([ADR-114](ADR-114-foots-sixel-steps-are-made-ahead-between-frames.md) names the next step should a quiet host show it late). foot reads each register a band holds as one more pass across it, so the cost follows registers, not bytes. A 1 px hairline at scale 1 fills no 2x2 block, so it is an edge shade: its tint may move up to 6 levels a channel to a register it shares, its contrast kept.
- `crates/tiles-term/tests/compose_sixel.rs` replays foot's recorded `OpenCode` session and reads each sixel's frame back, full and reduced motion; `compose_entrance.rs` plays one card, a second chart, a dashboard and a slow terminal on foot beside the other routes; `compose_unknown.rs` the same for a terminal answering sixel alone.
- The server draws the frames on the sixel route too: `tiles run` sets `TILES_FRAMES` there as on the kitty and cut routes. Without it the server drew none, every step was the settled card, and a live foot run was sent one sixel, the settled card, while the lab's own cards, which draw any frame asked for, played the whole entrance. `crates/tiles-cli/src/wrap/compose/foot_tests.rs` replays that live `OpenCode` run over the cards the server draws under the environment `tiles run` gives it.
