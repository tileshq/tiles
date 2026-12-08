# ADR-123: A cut card is never in two pieces: a copy goes only under one that covers it whole, and a card in several bands changes them in one update

- Status: Accepted
- Date: 2026-12-03
- Decision: On the composed cut-picture route a replaced picture waits only under a copy of its card at its place that covers all its rows and columns; a card cut shorter where it stands goes as a moved card does, a card drawn in more than one band keeps its copies as they are until a picture of each new band has been in the terminal a tick and then changes them all in one update, and a picture sent ahead is timed from when the loop says the terminal took it in
- Supersedes: [ADR-122](ADR-122-a-replaced-cut-picture-goes-once-what-covers-it-is-in.md)'s "a copy of its card at its row and column" (now: one that covers it whole) and [ADR-115](ADR-115-a-moved-cut-picture-is-never-at-two-places.md)'s spare, timed from the first draw after it was sent

## Context

`tests/compose_warp_wheel.rs` judged a card at two places by row and column only. A judge of what is in sight, the picture stacked highest at each cell, found one of a card's rows shown at two screen rows at once in each of the three wheel scenes and in nine of the fifteen recordings, before this change and on ADR-115's branch alike:

- **At the top edge.** A card leaving past the top keeps its row and column with fewer rows. The shorter picture went up over the taller copy, which stayed a tick: its lower rows showed below the new one, over the text that had moved up, the card's last rows twice. 50 ms a notch under the wheel at 1 GB a second, 114 ms on a trackpad, 134 ms in the Konsole recording at 4 MB a second.
- **A card in several bands**, as Pi's and OpenCode's screens draw one with lines between: one band waited for its picture while another went up at once beside the old whole copy, 50 to 100 ms twice (`wheel/pi.txt`, `foot/opencode.txt`).

On a slow terminal a moved card's picture also came too late to be used: the loop takes 250 ms to write a 185 KB picture at 1 MB a second, so the next draw was past `LATE` before the picture's tick began, and the card went up with a picture sent at that moment, the shape ADR-044 measured as Warp's blink.

## Decision

- **Covered whole.** A replaced copy waits only under a copy of its card at its place over at least its rows and columns (`Placed::covers`); otherwise it goes in the draw's own update, after what replaces it.
- **Shorter where it stands is a move.** A band at its copy's place that does not cover it goes through `Precut::moved`: the copy stays as it is, the band's picture goes ahead, and once that has been in the terminal a tick it is placed in the update that deletes the copy. New bands take the copy at their own place before the nearest one.
- **Several bands change at once** (`Precut::switch`). While any of a card's new bands moves or leaves rows of its copy, the card's copies stay as the last frame left them, and a picture of each new band goes ahead; once each has been in the terminal a tick, they are all placed in one update, which deletes the copies.
- **A picture on its way whose cut changed** goes up as it was sent, where the card stood with that cut, a frame behind, instead of a picture sent at that moment. A picture sent ahead is for a move under way: once its card has left, or its copies no longer wait for it, as when the card comes back to its copy, it is deleted, so it never goes up where the card stood long before.
- **Timed from the terminal.** A picture sent ahead counts its tick from when the loop says the terminal took in the frame that sent it (`BandSink::landed`), never earlier than that draw. One that fits and is in the terminal is placed after its tick even past `LATE`. A reset deletes the pictures sent ahead, cut for the screen before.

## Consequences

- In the replay of the wheel scenes and the seventeen recordings at 1 GB, 4 MB and 1 MB a second: no card row in sight twice anywhere (`a_card_never_shows_one_of_its_rows_twice`), and the judges of ADR-122 still hold.
- The judges of a card at two places and of a row in sight twice read the terminal against every frame of the last 200 ms (`LAG`), not only the last: an agent may show a row of its card twice itself, as `OpenCode` does at rows 10 and 22 of `foot/opencode-moved.txt` while it draws its screen again, and a card the terminal shows as one earlier frame had it is late, not in two places. Copies of two frames at once still fail them.
- A card in several bands whose cut changes at every frame, as when `OpenCode` scrolls the lines over it, stands as an earlier frame showed it until a picture of each band has been in the terminal a tick, or `LATE` has passed and a band's picture is not in: in `foot/opencode-moved.txt` up to 144 ms at 1 GB a second, 82 ms at 4 MB and 178 ms at 1 MB.
- Swaps whose replacement came less than a tick before, ADR-044's blink if Warp has not decoded it, fall from 90 to 69 over those replays, from 7 to 1 on the trackpad wheel at 1 GB a second. They rise where no picture can go ahead: an entrance frame cut fresh in a card in strips (`foot/opencode-live.txt` 0 to 3, `foot/opencode.txt` 1 to 4) and a card that a reset puts up again shorter at its place (`konsole/opencode.txt` 3 to 5, `kitty/opencode-resize-in-update.txt` 3 to 5). Before, those copies stayed under the shorter one, rows twice; now they go in the update that places it, arm C's shape in ADR-122.
- What the probe on Warp changes here: if arm C does not blink, nothing. If it blinks, an entrance frame of a card in strips goes ahead as the bands of a switch do, a step behind; and a reset keeps a card's copies as they stand and moves them as any move, provided a fifth arm shows that Warp keeps a placement across a screen clear (a placement, then `ESC [2J` in an update of its own, the picture watched for 300 ms). If Warp drops it, a reset's copies are gone anyway and only a faster decode helps.
- A card moving past the top edge lags its text by up to a tick and a frame, as a moved card does.
- Tests: `a_card_never_shows_one_of_its_rows_twice` in `crates/tiles-term/tests/compose_warp_wheel.rs`; `a_card_cut_shorter_where_it_stands_replaces_its_copy_in_one_draw`, `a_card_in_two_bands_changes_them_in_one_draw`, `a_moved_cut_picture_that_lands_late_still_goes_ahead`, `a_cut_that_changed_on_the_way_goes_up_as_it_was_sent`, `a_card_that_comes_back_drops_the_picture_sent_for_its_move` and `a_reset_deletes_the_pictures_sent_ahead` in `crates/tiles-term/src/compose/sink/tests.rs`.
