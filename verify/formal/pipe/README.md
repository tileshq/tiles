# Composed screen's frame model (TLA+, TLC)

Rerun: `sh verify/formal/pipe/check.sh` runs the CI bounds and checks that they catch one broken variant (Java 11 or newer; the script fetches the pinned `tla2tools.jar` 1.7.4). `sh verify/formal/pipe/check.sh full` runs the full bounds, which take hours, `sh verify/formal/pipe/check.sh cut` runs them each cut to finish, in about four hours, `sh verify/formal/pipe/check.sh liveness` checks the four liveness properties in five small configs, in about two hours, and `sh verify/formal/pipe/check.sh mutants` runs each broken variant below, safety and liveness, for 10 minutes at most, and checks that TLC names the property it breaks; it fails on a variant that breaks nothing or gets no verdict in its time. The mutants and the CI bounds need coreutils' `timeout`. What each gave is under [What TLC gave](#what-tlc-gave).

`Pipe.tla` models the composed screen (ADR-100) from the harness's bytes to the terminal: the wrapper's loop in `crates/tiles-cli/src/wrap/compose/mod.rs` (`run`, `typed`, `pass`, `in_slices`, `Screen::stop`), the pipe in `crates/tiles-term/src/compose/pipe.rs` (`Pipe::frame` with `Body::read`, `due`, `sending`, `upload`, `resize`, `scroll`, `typed`, `touched`, `holding`, `withholds`, `suspend` with `Reveal::Owes`, `resume`, `leave`, `hand_over`), and the scene in `crates/tiles-term/src/compose/scene.rs` (`Scene::arrange` with `torn`, `growing`, `settling`, `reveal`, `hold_tail`, `show_ahead`, `first_ahead`, `hold`, `begin`, `hold_over`, `hold_space`, `interrupt`, `resized`, `show_moved`). Each operator names the function it models.

## Properties

| Property | In one sentence | Harm when broken | Broken variant that fails it |
|---|---|---|---|
| `KeysSeeHeldLines` | A key, a paste or a click reaches the harness only once the terminal shows every line a settle held under a whole block, after a stop and `fg` too. | The person answers a question that is not on screen yet, such as `Allow rm -rf ~ ? (y/n)`. | `keys-past-held`: the code before finding F3 (ADR-026), where a key went while the frame that shows the held lines was kept back for a replaced picture; `keys-mid-reveal`: `Pipe::holding` without `Reveal::Shows`, so a key between two slices of that frame goes before it lands; `stop-drops-reveal`: `suspend` without `Reveal::Owes`, so after `fg` a key goes before the frame that shows the lines the stop dropped |
| `HoldOnWholeScreens` | While a hold stands on its held screen, no frame shows a screen the harness had half drawn inside its synchronized update, until the person stops it or answers in its settle, or its time is up (ADR-120). | Half of the next screen and half of the last flash over the conversation. | `no-torn`: `Scene::arrange` without `Scene::torn` |
| `RevealShowsCard` | The frame that reveals a held block shows its card. | The block's rows show for a frame with no card over them. | `no-reveal-snapshot`: a block revealed while the next is typed leaves the old snapshot in place |
| `CardStays` | Every frame of the screen's end drawn from a whole screen shows every card the session has shown. | A card shown once vanishes, or a held screen stands on a conversation without it. | `stale-snapshot`: the snapshot is not taken again from the harness's own grid; `up-shows-typed`: the code before finding F4 (ADR-026), where a view scrolled up showed the card of a block still being typed, which the hold at the screen's end then took away; `up-shows-held`: the code before the second trace of finding F4, where a view scrolled up while a block's hold did not stand showed the card of the block whole, which its settle at the screen's end then took away; `room-keeps-old`: the room kept (`Scene::hold_space`) shows and keeps the snapshot from before it, the model's own step until the fourth `Two.cfg` trace of finding F4 (the code would not lose the card by this alone: its held grid takes the rows above from the harness's own grid) |
| `EntersOnce` | A card's entrance plays once. | A card shown ahead enters a second time when its block ends. | `enter-twice`: `reveal` without its `entered` check |
| `PlacedPicturesExist` | The terminal never shows a card whose picture it does not hold. | The card shows blank, or the terminal refuses the placement. | `no-uploads-of`: `Pipe::frame` without `uploads.of`; `leave-keeps-kept`: `sink_leave` keeps a frame kept back, written after `fg` over pictures deleted at the stop |
| `GaveUpCleanly` | A give-up, after which the session passes through, leaves a cleared screen with no picture of the pipe's, and the harness's main screen back where it has one. | The harness's own screen shows over stale pictures that nothing deletes. | `handover-keeps-pictures`: `hand_over` without `sink_leave` |
| `TerminalGivenBack` | Every end gives the terminal back: modes undone, the alternate screen left, every picture deleted; after `kill -9`, modes and screen. | The shell is left in raw mode or on the alternate screen, or pictures stay in it. | `suspend-keeps-pictures`: `suspend` without `sink_leave` |
| `HoldEnds` | Every hold ends once the person's view is back at the screen's end; while they read above, the held block stays blank, by design (finding F4, ADR-026). | A block stays blank for good. | `hold-without-end`: `hold` without its four seconds |
| `EntranceEnds` | Every entrance settles. | A card keeps moving, and the loop wakes for it for good. | `entrance-without-end`: `entering.retain` keeps an entrance past its length |
| `LinesShow` | Every line the harness writes is shown in the end. | The agent's text is lost. | `settle-without-end`: `settling` without its clock |
| `KeysGo` | Whatever the person sends is taken in the end. | The person's keys never reach the harness. | `keys-wait-holding`: the loop's keys wait whenever `Pipe::holding` is true, which stays so after the frame that shows the lines a settle or a tail held, until the next frame |

## What TLC gave

ADR-100's gate item 2, the frame model's full bounds, has no verdict yet; it is a release test ([ADR-201](../../../docs/adr/ADR-201-every-session-in-a-terminal-is-composed.md)). Safety is checked at the CI bounds only. `Pipe.cfg`, `Two.cfg` and `Early.cfg`, the full bounds, have no verdict on the corrected model: each was cut at two hours with nothing broken. Each cut to finish, by leaving out the wheel, and in Two and Early a resize (Two also Esc), passes: [The full bounds](#the-full-bounds) has which. The four liveness properties, `HoldEnds`, `EntranceEnds`, `LinesShow` and `KeysGo`, hold in five small configs, each of which adds one thing to a base where the person sends only keys, and each of their four broken variants breaks its own: in those bounds, the keys the loop withholds (`Pipe::withholds`, `Input::wait`) go in the end. [Liveness](#liveness) has what the small configs keep and leave out.

Every count below is from TLC (`tla2tools.jar` 1.7.4, `-workers auto`) on a 4-core machine. On GitHub's runners the rate varies by runner, so the same bounds take 21 to 41 minutes there; on the same config one found 238,000 distinct states a minute against 252,000.

### The CI bounds

`sh check.sh` checks the model as it stands, with one narrowing: a state constraint in each `CI_*.cfg` limits what the person sends (`NoWheel`, `NoEsc` or `OnlyKeys` in `Pipe.tla`). The constraint leaves every action as it is and checks fewer behaviours than the full configs. Each config has two-row blocks, no resize unless named, the alternate screen and no end unless named. Every property is checked in each, the end's two only where the session ends.

| Config | Bounds | Distinct states | Time |
|---|---|---|---|
| `CI_hold.cfg` | one block with a line under it; keys and Esc | 296,471 | 1 min 03 s |
| `CI_wheel.cfg` | one block with a line under it; keys and Tiles' wheel | 2,564,388 | 7 min 04 s |
| `CI_two.cfg` | two blocks, no line under them; keys | 2,640,904 | 7 min 56 s |
| `CI_ends.cfg` | one block, no line; every end, the main screen; keys | 176,512 | 38 s |
| `CI_resize.cfg` | one block, no line; one resize; keys | 143,212 | 30 s |
| `CI_early.cfg` | one block, no line, its card shown ahead; keys and Esc | 288,917 | 2 min 32 s |
| `room-keeps-old` in `CI_two.cfg`'s bounds | must break `CardStays` | 23,644 | 7 s, broken |

No property is broken in any of them. Together they take about 20 minutes on a 4-core machine, and 21 to 41 minutes on GitHub's runners. The person's wheel costs the most: one block with a line under it is 296,471 states with keys and Esc, and 2,564,388 with keys and the wheel.

### Wider runs

Run once, outside CI, on this model:

- One block with a line under it, the person sending everything, no end, no resize: no property broken, 7,149,621 distinct states, depth 41, 19 min 01 s.
- One block with no line, on the main screen, the person sending everything, no end, no resize: no property broken, 2,956,085 distinct states, depth 40, 8 min 05 s.
- Cut at 25 minutes with nothing broken so far, the person sending everything: two blocks with a line under each, no resize (5,835,310 distinct states, depth 17); two blocks with no line (6,056,414, depth 18); one block with a line under it and every end (8,104,083, depth 20); the same with one resize and no end (5,718,535, depth 20); one block with no line, every end and the main screen (9,072,606, depth 25); one block with no line, its card shown ahead (2,411,402, depth 20).

### The full bounds

`sh check.sh full` does not finish in the time a CI job has. On the model before the kept-room correction (finding F4's fourth trace, ADR-026), `Pipe.cfg` was cut at 59 minutes with 14,944,353 distinct states, depth 19, and nothing broken; CI's proofs job cut it at 40 minutes with 9,481,653 distinct states. `Early.cfg` without its resize was cut at 55 minutes with 4,400,839 distinct states and nothing broken. `Two.cfg` without its resize broke `CardStays`: that trace is the fourth of finding F4, a fault in the model and not in the code, and it is corrected now. On the corrected model each was cut at two hours with nothing broken: `Pipe.cfg` at 23,204,658 distinct states, depth 20, with 6,528,549 states still to explore; `Two.cfg` at 15,960,158, depth 17, with 7,569,394 to go; `Early.cfg`, with its resize, at 5,508,159, depth 18, with 2,024,626 to go. None of the three has a verdict. A later run of `Pipe.cfg` with no time limit was stopped when its machine ran short of disk, after about six hours: 37,238,993 distinct states, depth 21, 8,347,793 still to explore, nothing broken.

`sh check.sh cut` runs each full config cut so that it ends: the same model and properties, with smaller constants or a state constraint on what the person sends, as in CI's configs. Each passes. Every behaviour of a cut config is one of its full config's, so a property broken there is broken in the model; a pass covers only the cut bounds. Times are from one run on an 8-core machine shared with other work:

| Config | Cut from | Cut | Still covers | No longer reaches | Distinct states | Depth | Time |
|---|---|---|---|---|---|---|---|
| `CutPipe.cfg` | `Pipe.cfg` | `CONSTRAINT NoWheel`: the person sends keys and Esc, never the wheel | one block with a line under it, every end (stop, Ctrl-Z and `fg`, end, failure, kill) on the main screen, one resize, keys and Esc at any point | the wheel together with an end or a resize | 5,729,621 | 34 | 1 h 31 min |
| `CutTwo.cfg` | `Two.cfg` | `Resizes` 1 to 0, `CONSTRAINT OnlyKeys` | two blocks with a line under each: one revealed while the next is typed, a hold over a card already shown; keys at any point | a resize, Esc or the wheel with two blocks | 10,130,448 | 41 | 1 h 53 min |
| `CutEarly.cfg` | `Early.cfg` | `Resizes` 1 to 0, `CONSTRAINT NoWheel` | the card shown ahead of its block's last row with a line under it, its plan, its stop and its tail; keys and Esc at any point | a resize or the wheel while the card is shown ahead | 688,351 | 31 | 16 min 39 s |

The wheel alone, with no end and no resize, is covered by the finished one-block run above (7,149,621 distinct states). The wheel with the card shown ahead is not: `Early.cfg` with no resize, the wheel and Esc kept, was stopped after 4 h 11 min with 7,110,058 distinct states, depth 22, 1,603,799 still to explore and growing, nothing broken. Nor is the wheel with two blocks, an end or a resize.

### Liveness

`sh check.sh liveness` checks the four liveness properties in five configs. `LiveKeys.cfg` has one block of two rows with a line under it, the person sending only keys, no resize and no end; each other config adds one thing to it. Every property holds in each, as `HoldEnds` is stated now (times from one run on an 8-core machine shared with other work):

| Config | Adds | Distinct states | Time |
|---|---|---|---|
| `LiveKeys.cfg` | nothing | 88,906 | 2 min 08 s |
| `LiveEsc.cfg` | Esc and Ctrl-C | 296,471 | 8 min 26 s |
| `LiveWheel.cfg` | Tiles' wheel | 2,564,388 | 1 h 19 min |
| `LiveEarly.cfg` | the card shown ahead | 207,762 | 9 min 50 s |
| `LiveResize.cfg` | one resize | 365,488 | 9 min 16 s |

All the additions at once, the person sending everything with the card ahead and one resize, has no verdict: that config was cut at two hours with 1,681,572 distinct states, depth 15, and nothing broken in TLC's checks of the states found so far. It is left out, and the reason the properties carry over to the additions together is below.

**The fairness, written out.** Under `FairSpec` as it was, the config with every addition showed no progress past its first states in 55 minutes, and a config with one property and one block found about 600 distinct states in 25 minutes. TLC works out `ENABLED` of each fair action in every state, and for `Frame` and `PassKey` that means building the frame again, every choice of it. `FairSpec` now writes `SF_vars(Frame)` out as `<>[]~FrameOn \/ []<>(<<Frame>>_vars)`, which is its definition with `FrameOn` in the place of `ENABLED <<Frame>>_vars`, and `SF_vars(PassKey)` the same way with `PassKeyOn`. The formula is the same as long as each predicate is that `ENABLED`, and it is: each branch of `Frame` only gives each variable its next value, over choices that are never empty, so `Frame` is enabled exactly when `Loop /\ Due` holds; and no `Frame` step leaves every variable as it was. `PassKey` is enabled exactly when its guard holds, and each of its steps changes `key` or keeps a frame back. `Pipe.tla` gives the case for each. TLC compared the two predicates with `ENABLED` itself on the 1,122 distinct states it reached in 20 minutes, to depth 7, with the person sending everything, every end, the card ahead and a resize, and found no difference; that comparison is too slow to take further. With that, `LiveKeys.cfg` ends in under three minutes.

**What the smaller model keeps and drops.** Each `Live*.cfg` is `Pipe.tla` itself, its actions and its fairness unchanged: only its constants are smaller than the full configs', and a state constraint limits what the person sends, as in CI's configs. So every behaviour of a `Live*.cfg` is a behaviour of the whole model. A property broken in one is broken in the model, and one that holds there holds for every behaviour in its bounds. They leave out a second block; every end, since a session that ends takes nothing after it; Ctrl-Z and `fg`, since no clock runs in this model while the session is stopped, so a person who stops it and brings it back for ever would keep a hold's clock from running out, which the code's clock, taken from the time, does not allow; and the additions together, each checked only on its own.

**Why the properties carry over to the additions together.** Each property comes down to a clock that runs out, and the frame that is due then, which the loop draws (strong fairness):

- `HoldEnds`: once the view is back at the screen's end, a hold ends in the first frame read there once its clock is over (`ElapseHold`, or `ElapseSettle` in a settle), or Esc's (`ElapseStop`). A clock starts again only when a hold, a settle or a tail begins, and the harness's blocks, finite in number and each typed once, begin those a bounded number of times.
- `EntranceEnds`: every frame ends an entrance whose length is over, a torn one or one scrolled up included (`entering.retain` comes first in `Scene::arrange`), and a frame is due once that clock runs out.
- `LinesShow`: the frame that reads a line shows it, unless a hold, a settle, a tail, kept room or a kept frame holds it back, and each of those ends by its own clock. A view scrolled up shows the lines as they stand.
- `KeysGo`: what the person sent waits only while `Pipe::withholds` holds, for a kept frame, which goes once its tick has passed (`ElapseKept`), or for the harness's update over a resized screen, which ends at `SYNC_WAIT` (`ElapseSync`); or between two slices of a write, until it lands. Then `PassKey` takes it.

Esc, the wheel, a resize and the card shown ahead each end a hold, a settle or a wait sooner, or leave its clock as it is: none of them arms a clock that does not run out, or keeps a frame that is due from being drawn. So their combinations add behaviours, but no new way to wait for ever.

**What the wheel showed.** The first `LiveWheel.cfg` run broke `HoldEnds` as first written, "every hold ends": a hold under a dialog, the person scrolls the harness's own view up and stays there. `Scene::arrange` shows the harness's lines as they stand while the view is up and leaves its hold as it is, so the held block stays blank there for as long as the person reads above, and its hold ends once the view is back at the end. That is the design finding F4 chose (ADR-026): a card shown above would be taken away by the hold's settle at the end. `a_block_held_under_a_dialog_shows_no_card_above_until_its_reveal` in `crates/tiles-term/tests/compose_card_stays.rs` replays the trace on the code, the person reading above past `LONGEST`: the block stays blank there, and its card shows back at the end and stays. So the code does what the model does, and `HoldEnds` states what the hold is meant to do: it is judged on the behaviours whose view comes back to the end and stays there (`<>[]~grid.up =>`). With no wheel, in every other config, the view never leaves the end, and `HoldEnds` says that every hold ends. `hold-without-end` still breaks it, in `LiveKeys.cfg` and in `LiveWheel.cfg`'s bounds (a 9-state trace that stutters, 5,374 distinct states, 4 s). It leaves out a person who scrolls up and back again for ever: the model may then draw each frame that is due only once the view is up again, though the hold ends in the first frame read at the end once its clock is over.

### The broken variants

Every variant breaks the property named for it on this model, in the bounds `check.sh mutants` gives it. Each variant was run once, outside CI, with a 10-minute limit, on a 4-core machine; the four liveness variants on this model, on the 8-core machine of the liveness runs:

| Variant | Config | Breaks | Trace | Distinct states | Time |
|---|---|---|---|---|---|
| `keys-past-held` | `Pipe.cfg` | `KeysSeeHeldLines` | 11 states | 130,341 | 13 s |
| `keys-mid-reveal` | `Pipe.cfg` | `KeysSeeHeldLines` | 11 | 130,511 | 13 s |
| `stop-drops-reveal` | `CI_ends.cfg` | `KeysSeeHeldLines` | 16 | 90,178 | 20 s |
| `no-torn` | `Pipe.cfg` | `HoldOnWholeScreens` | 8 | 7,694 | 1 s |
| `no-reveal-snapshot` | `Two.cfg` | `RevealShowsCard` | 9 | 15,914 | 3 s |
| `stale-snapshot` | `Two.cfg` | `CardStays` | 9 | 28,249 | 5 s |
| `up-shows-typed` | `Pipe.cfg` | `CardStays` | 10 | 90,947 | 9 s |
| `up-shows-held` | `Two.cfg` | `CardStays` | 12 | 265,576 | 48 s |
| `room-keeps-old` | `CI_two.cfg` | `CardStays` | 11 | 23,644 | 7 s |
| `enter-twice` | `Early.cfg` | `EntersOnce` | 10 | 22,120 | 10 s |
| `no-uploads-of` | `Pipe.cfg` | `PlacedPicturesExist` | 6 | 1,000 | under 1 s |
| `leave-keeps-kept` | `CI_ends.cfg` | `PlacedPicturesExist` | 16 | 72,769 | 21 s |
| `handover-keeps-pictures` | `Pipe.cfg` | `GaveUpCleanly` | 7 | 2,132 | 1 s |
| `suspend-keeps-pictures` | `Pipe.cfg` | `TerminalGivenBack` | 8 | 9,255 | 2 s |
| `hold-without-end` | `LiveKeys.cfg` | `HoldEnds` | 9, stutters | 4,014 | 3 s |
| `entrance-without-end` | `LiveKeys.cfg` | `EntranceEnds` | 11, back to 10 | 87,390 | 37 s |
| `settle-without-end` | `LiveKeys.cfg` | `LinesShow` | 15, stutters | 93,026 | 51 s |
| `keys-wait-holding` | `LiveKeys.cfg` | `KeysGo` | 13, stutters | 82,514 | 36 s |

`stop-drops-reveal` also breaks it in `Pipe.cfg`'s bounds, in 8 min 30 s (3,822,126 distinct states), and `leave-keeps-kept` breaks `PlacedPicturesExist` there in 5 min 56 s (13-state trace, 2,784,632 distinct states): both run in `CI_ends.cfg`'s bounds, which have every end, so that `check.sh mutants` ends well inside its 10 minutes on a slower machine. A liveness variant's trace ends in a loop back to the state it names, or in its last state kept for ever ("stutters"), with nothing due that would end the wait.

## What one step stands for

One action is one step of the loop run to its end, or one thing outside it. `Frame` is `Pipe::frame` when `Pipe::due` has come: a kept frame when its time is up, else the screen read unless the harness's update holds it, arranged, and written at once, in slices, or kept back (`HEAVY` with `BandSink::holds`). `Land` is the last slice of a write in the terminal: the terminal shows a frame only once all of it has landed, as with a synchronized update. `Upload` is a picture sent between frames (`Pipe::sending`). `PassKey` and `PassWheel` are `typed` with the screen and `pass`; `KeyMid` is `typed` between two slices of a write. Bytes that waited for a frame kept back (`key = "waits"`) go through `pass` again, as a key does. The loop takes what the person sent again after the frame and the picture it writes in each turn, so what waited for that frame goes in the turn that writes it, with no other event to wake the loop: that is what the strong fairness on `PassKey` stands for. `turn_end` in `run` is that turn, and the tests hold it to its order: with its last `typed` call removed, or moved before the frame's write, `a_key_waits_for_the_kept_frame_that_shows_the_held_lines`, `a_key_at_the_turns_end_waits_for_a_frame_kept_while_lines_are_held` and `a_key_after_fg_waits_for_the_held_lines_the_stop_dropped` fail, the key that waited never reaching the harness. `Type`, `Line`, `Redraw`, `SyncBegin` and `SyncEnd` are the harness typing a row of a block, a line under it, part of a screen inside its update, and `CSI ? 2026 h` and `l`, fed through `Pipe::feed`. `Arrive` is the card in the cache (`Deck::fresh`). `Press` is the person sending a key, Esc or Ctrl-C, or Tiles' own wheel. The `Elapse` actions are time passing a hold's end (`MOST`, `STEADY`, `LONGEST`, `STALL`, `TEXT_UNDER`), `INTERRUPTED`, a settle's end (`SETTLE`, `TURN`), an entrance's length, `SPACE`, `SYNC_WAIT`, and a replaced picture's tick. `Stop`, `Suspend`, `Fg`, `EndStopped`, `End`, `Fail` and `Kill9` are Ctrl-Z, `Screen::stop`, `fg`, a signal while stopped, the harness's exit or a signal (`Pipe::leave`), the hand-over past `MAX_REBUILDS` (`Pipe::hand_over`), and `kill -9` with the guard.

## Bounds and assumptions

- Blocks, in the full configs: `Pipe.cfg` has one block of two rows with one line under it, and every way the session ends; `Two.cfg` two such blocks, so that one is revealed while the next is typed and a hold stands over a card already shown; `Early.cfg` one block with the card shown ahead of its last row (`TILES_COMPOSE_EARLY`); the `Live*.cfg` configs one block of two rows with a line under it and no end, as [Liveness](#liveness) says. The CI configs are smaller still, and limit what the person sends (above). The harness types its blocks in order, each whole with its lines before the next, inside or outside its updates, and may stop typing or hold its update at any point.
- One resize, between two sizes. A frame is small (it lands at once), large (written in 8 KB slices, the person's keys taken between two), or heavy (kept back while a replaced picture waits, as `HEAVY` with `BandSink::holds`).
- The geometry the code reads from the screen is chosen every way in each frame: a dialog or the person's wheel over the held rows, a block that fills the view, a screen laid out anew in a settle or a tail, room that opens over a card to come, and whether a card shown ahead has a plan. This allows more than the code does, never less.
- An entrance starts for every block revealed whole that was not let go as typed; the code starts one only for a reply's block, a held block or a lone new block, which is fewer.
- Time is abstract. Each clock may run out at any moment once it is armed, which covers every timing of `MOST`, `STEADY`, `LONGEST`, `STALL`, `TEXT_UNDER`, `INTERRUPTED`, `SETTLE`, `TURN`, `SPACE`, `SYNC_WAIT`, the entrance's length and the replaced picture's tick. A settle's quiet window, which starts again with each change under the block, is one clock that may end at any time.
- One thing the person sent waits at a time: a burst of keys acts as one.
- A view the person scrolled up into the harness's own lines shows them as they stand, a block still being typed blank, and the block held at the screen's end blank while it is on the harness's own screen: `CardStays` and `HoldOnWholeScreens` judge only frames of the screen's end, and a card shown in any frame, one scrolled up included, counts as shown. A hold stands over the person's wheel by moving its own view (`Pipe::scroll` with a held screen), and those frames are judged.
- Fairness, for the liveness properties only: strong fairness on a frame that is due and on taking what the person sent, weak fairness on a write landing and on each clock, written out as [Liveness](#liveness) says. The harness may stop typing, or hold its update, for good; the person need not type.

## Left out

What a frame shows inside a row: the cells, marker text and its blanking (`frame::place`), and text within a row. ADR-100's gate checks those on every recorded session (item 3), the `compose_stream` fuzz target throws random output at them, and the `frame` unit tests cover each token shape. Also left out: the encoder's bytes and its damage tracking; each sink's picture format and its entrance steps (ADR-104, ADR-114 making ahead, the fade); the cursor, the mouse reports the harness asks for, theme and cell-size answers; `MAX_SNAPSHOTS` (one snapshot an update stands for any number); a panic inside the pipe other than as the hand-over; a block drawn twice on one screen, a folded block, the harness switching between its main and alternate screens, `away`, `turn_over` and `Wheeled`; blocks typed out of order or shorter again; and two blocks with the card shown ahead.

## When to look again

A change to any function named at the top, to `Input::take`, `Input::wait` or `Input::waited` in `crates/tiles-cli/src/wrap/compose/input.rs`, to where `run` calls `typed`, or to the constants they use. Change the operator that models the function in the same commit, then run the check, `check.sh liveness` when a step a liveness property waits on changes, and `check.sh mutants` when a property or a broken variant changes. To trust a change to the model, add the bug as a `Bug` value and see TLC name the property.

TLC prints a failure as a numbered trace of states. Replay the trace in a unit test beside the code it names, as `a_key_waits_for_the_kept_frame_that_shows_the_held_lines` in `crates/tiles-cli/src/wrap/compose/mod.rs` does. If that test fails, the code has a bug. If it passes, the model allows a step the code cannot take: correct the operator, never the property.
