# ADR-259: On Warp a cut card whose cut changed as it moved is made in the frame that moves it

- Status: Accepted; amends [ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md) and [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md) on terminals that do not cut a placed picture to its source rectangle, as Warp does not
- Date: 2027-01-02
- Decision: On the cut-picture route without source rectangles, a band is owed to the maker only where the copy at its spot shows the same card rows and columns, or where it is a card's second-row band at its first show; any other changed band, as one whose cut changed as its card moved, has its picture made in the frame that moves its text and goes up in that update, the copy it replaces after it

## Context

Warp ignores crop rectangles ([ADR-004](ADR-004-surfaces.md), [ADR-011](ADR-011-surfaces-v0-1.md)), so on the cut-picture route (`crates/tiles-term/src/compose/sink/precut.rs`) each band of a card on screen is a picture of just the card rows it shows, and `route::source_rect` is false for it ([ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md)). Every session runs a thread that makes pictures ([ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md)).

Under [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md), a band whose cut changed as its card moved (a wheel step that cuts the card anew at the view's top or foot edge, or brings it back whole) was owed to that thread: its old copy was freed in the update that moved its text, and its picture went up in a later frame, once made (about 27 ms a make), or once its card had waited one make of its own. Between the two, Tiles' own bytes showed the card's rows with no picture.

The acceptance suite's clean rehearsal of nightly v0.4.1-nightly.20270101.34 (the Linux release build of 3fa99460, stand-in Warp and Claude Code) failed its Warp row on that: M2 blink on 6 of 6 charts, spans of 21 to 97 ms ("scrolled, its copy late" and "room kept"), and M3 vanish on 5 of 6 ("room gone"), all in the wheel's windows. M2 and M3 are judged from Tiles' bytes. The same rows on Rex, whose cut cards are the whole picture placed with a source rectangle and never owed (ADR-245), passed M1 to M4. ADR-237's own measure showed the cost: with the thread, a step's blank at a 33 ms decode was 60 to 68 ms median, a make, a frame and a decode; with the picture made in its frame, 33 ms, the decode alone.

## Decision

- **A band is owed only where no row of it goes without a picture meanwhile.** On a terminal without source rectangles, `Precut::each` owes a band to the maker only where the copy at its spot shows the same card rows and columns (the step before, in an entrance), which stands until the picture comes, or where no copy of its card is on screen and the band is its card's second-row band (its first show, made ahead from the moment the card exists, ADR-199). A shorter copy no longer stands for a taller band: its added rows would have no picture for a make.
- **Any other band goes up in the frame that moves it.** A band whose cut changed as its card moved is placed in that draw under a new id, its picture the cut already made or kept where there is one, else made in that frame, and the copy it replaces is freed after it in the same update, as ADR-237 already did with no thread. The card's rows are never without a picture in Tiles' bytes, and never over text that moved.
- **Nothing else changes.** Rex, WezTerm and VS Code keep ADR-245 (nothing is owed there). The entrance's frames sent ahead ([ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md)), a band whose card has waited one make, a band cut anew after a resize, and the bounds of what is made ahead are unchanged.

## Consequences

- The frame that moves a cut card past the view's edge on Warp makes that cut on the loop, about one make (27 ms in a release build, ADR-199), and writes the card and its text in one update. Only a step that changes a card's cut pays it; a card that moves whole, or with the same cut, still goes up from the picture kept, nothing made.
- On Warp itself the new picture still shows only once decoded, 33 to 100 ms ([ADR-044](ADR-044-precut-card-whole-from-its-first-row.md)); that decode is now the whole blank, where a make and a frame came before it.
- Measured by `zz_report` in `crates/tiles-term/tests/compose_warp_wheel.rs` on 2 January 2027, Warp's route with a maker of 27 ms a picture, at 1 GB a second, main 7b64e2b41 against this change. "No picture" is the longest a card the frame shows had none up in Tiles' bytes; a step's blank is as ADR-237 measures it, a picture showing from the later of its placement and its bytes plus a decode; median and 95th percentile:

| Replay | No picture | Step blank, 33 ms decode | Step blank, 100 ms decode |
|---|---|---|---|
| `notches` (the Claude Code wheel) | 54.2 → 0 ms | 60.2/68.0 → 33.0/33.0 ms | 100.0/127.2 → 100.0/100.0 ms |
| `foot/opencode-wheel.txt` | 27.2 → 0 ms | 68.0/87.0 → 33.0/33.0 ms | 101.3/154.0 → 100.0/100.0 ms |
| `foot/opencode-moved.txt` | 27.5 → 0 ms | 51.9/87.0 → 33.0/33.0 ms | 68.9/154.0 → 64.3/100.0 ms |
| `konsole/opencode-wheel.txt` | 53.3 → 0 ms | 60.1/60.2 → 33.0/33.0 ms | 127.1/127.2 → 100.0/100.0 ms |
| `wezterm/pi-moved.txt` | 46.1 → 0 ms | 60.1/68.1 → 33.0/33.0 ms | 127.1/156.9 → 100.0/107.9 ms |
| `wheel/pi.txt` | 35.1 → 0 ms | 60.1/68.1 → 33.0/33.0 ms | 127.1/135.1 → 100.0/100.0 ms |

- No replay on Warp's route with a maker leaves a card, or a row of one that a frame moved, without a picture. The picture bytes of a step's own frame rise (`notches` median 56 B to 243 KB, `foot/opencode-wheel.txt` 112 B to 56 KB), since the picture now goes in the frame that moves the text rather than a later one; per step they are about what ADR-237 measured with no maker.
- Tests: `a_cut_that_gains_a_row_at_its_spot_goes_up_in_the_frame_that_moves_it` in `crates/tiles-term/tests/compose_precut_band.rs`, which held ADR-237's owed cut as `a_cut_that_gains_a_row_at_its_spot_goes_up_once_made`; `on_warp_with_a_maker_a_card_the_frame_shows_never_blinks` in `crates/tiles-term/tests/compose_warp_wheel.rs`, the byte replay of the Claude Code wheel and of every recording on Warp's route with a maker, failing before this record; in `crates/tiles-term/src/compose/sink/precut_tests.rs`, `without_crops_a_card_moved_past_the_top_edge_is_never_blank` (the Warp twin of ADR-245's Rex test), `a_card_moved_with_its_cut_changed_goes_up_in_the_draw_that_moves_it` and `without_crops_a_band_whose_cut_changed_goes_up_at_once_and_its_copy_after_it`, which replace ADR-237's and ADR-245's tests of the owed band, all failing before this record.
- The acceptance suite's Warp row needs a Mac run to show M2 and M3 green; [docs/laptop-check.md](../laptop-check.md) has the look.
- Related: [ADR-004](ADR-004-surfaces.md), [ADR-011](ADR-011-surfaces-v0-1.md), [ADR-030](ADR-030-entrance-by-the-clock-on-every-route.md), [ADR-044](ADR-044-precut-card-whole-from-its-first-row.md), [ADR-199](ADR-199-on-the-cut-route-a-band-is-made-off-the-loop.md), [ADR-237](ADR-237-a-cut-card-moves-with-its-text-in-the-frame-that-moves-it.md), [ADR-245](ADR-245-on-rex-wezterm-and-vs-code-a-cut-card-is-its-whole-picture-placed-with-a-source-rectangle.md).
