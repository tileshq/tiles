# ADR-158: On the pre-cut route a replaced picture is covered in the conversation's colour until it goes

- Status: Accepted; amends [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md) and [ADR-126](ADR-126-a-replaced-precut-picture-goes-at-the-first-paint-a-tick-on.md): a replaced picture still goes a tick later, with a cover between it and its replacement until then
- Date: 2026-12-14
- Decision: On the pre-cut route a flat picture in the conversation's colour goes up under every replacement, over the old picture's cells but never over the harness's text or another card, and goes right after the old picture

## Context

A recording of Claude Code in Rex, on the pre-cut route, showed a card with a second bottom edge as the reply grew under it: the old card's last row, then two rows, then three, under the moved card, for 25, 67 and 17 ms; the third over the reply's line. It is on main and in v0.2.2.

ADR-044 and ADR-126 delete a replaced picture at the first paint or tick at least 50 ms after its replacement went up, never in the same update, since Warp showed no card for 33 to 100 ms when the old one went in the update that placed the new one. Until then nothing hides the old picture. Where the harness writes its rows again rather than scrolling, the terminal leaves the old picture where it was, so a move leaves:

- the rows of the old card the new one does not reach, below it after a move up and above it after a move down;
- the old card through the new one's see-through parts, its shadow and rounded corners;
- and, at every entrance frame, the frame before under the new one, through its fade, so the entrance's fade, lift and scale run doubled for each frame's tick.

A painter test with a terminal that keeps each picture by its image id, placement id, stacking order and cells shows the recording's rows: 1, 2 and 3 rows below a card moved up, and above one moved down.

Each other way out needs something not known of the terminals that take this route. Placing the old picture again to move it, crop it or put it under the text (`a=p` with its own id) leaves the old copy in Warp; deleting it in the update that places the new one left Warp without a card, and is not measured in Rex; deleting by cell row removes the whole picture. What every pre-cut terminal already does on every move is draw a new picture over an older one.

## Decision

- **A cover under every replacement.** When a pre-cut picture goes up over others it replaces (a moved card, a cut, strips merged, the next entrance frame, a card placed again after the harness erased it), a flat picture in the conversation's colour goes up first, in the same update, over the old pictures' cells: above them in stacking order, below the new one. It is deleted with them, right after them. So the old card shows nowhere: not in the rows the new one leaves, not through its shadow or corners, not under a fading frame.
- **It never hides the harness's text or another card.** Under the new picture it covers every cell, except where the terminal shows a picture only once it has decoded it (Warp): there the cover, which needs no decoding, could show before the new card, so it leaves the new picture's cells alone. Outside it, a row is covered only when every cell of it the old picture covers is empty in the harness's screen, on the cover's colour, not half of a wide character, not inverse and not underlined, and under no other card's picture: a card still being typed reaches rows that are still empty. A row of text the old picture covers keeps the old card's row over it for the tick, as before.
- **Its colour.** The colour the card's blanks take: the background beside the block, else the conversation's colour when the harness paints one, else the terminal's default background as it answered `OSC 11`. None known, there is no cover and nothing changes.
- **Its form.** Three by three pixels of the colour, stretched over the cells (`kitty::fill`, as the pane's page colour, which Rex draws): 150 to 170 bytes, nothing to encode. It goes in the update that places the replacement and leaves with the old picture, so a colour slightly off shows for one tick at most, never as a lasting patch.
- **Not after a resize.** A card placed again after the terminal changed size gets no cover: the terminal may have moved its old picture with its text, to rows the painter does not know.

## Consequences

- Where the colour is known, a moved card leaves no old row on blank rows, and no old card shows through its edge; each entrance frame shows over the conversation, as drawn.
- Left:
  - a row of the old card over a row of the harness's text for one tick, 50 to 100 ms, as the third edge in the Rex recording;
  - after a width change, one row of the old card a row off for a tick, since where the terminal put it is not known;
  - a card still being typed that moves twice in one tick lags its text until the tick (ADR-044's pace);
  - no change where no colour is known.
  These follow once the terminals are measured: deleting the old picture in the update that places the new one, where a terminal is measured to show no frame without either, closes all of them but the last. That is a later record.
- In Warp, which shows a picture only once it has decoded it, a cover goes only where the new card will not be: the rows a move leaves are covered, while the old card stays under the new one's place until the new one shows, so there is never a moment with neither. There the old card still shows through the new one's shadow and corners, and the frame before under a fading frame, for the tick, as before.
- Cost, in painter tests on a 50 by 120 screen with a 22-row card, the unoptimized build: idle and a spinner send nothing, as before; twenty moves send 3,271 bytes more and an 8-frame entrance 1,320, against a real card's 31 to 41 KB a move and 20 to 80 KB a frame; 1 MB of line feeds and 1 MB of whole-screen redraws that each move the card take as long as before, within the runs' spread.
- Seventy-eight recorded sessions, 2,427 s in all, replayed through the painter into that terminal: a card row showed outside its place for 48.0 s against 64.8 s before, an entrance frame over the frame before at 172 points against 2,493, and no cover ever lay over a typed row at its own place or outlived its pictures. What stays is mostly the first item above, an old row over a line of the reply, which the reply streams under a card.
- Tests: `crates/tiles-cli/src/wrap/paint/tests/edges.rs`, against a terminal that draws a picture at once and one that draws a PNG late, a flat colour at once, and keeps old copies.
