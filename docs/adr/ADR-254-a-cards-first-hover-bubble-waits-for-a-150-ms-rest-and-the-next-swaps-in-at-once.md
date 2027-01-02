# ADR-254: A card's first hover bubble waits for a 150 ms rest, and the next swaps in at once

- Status: Accepted; amends [ADR-173](ADR-173-a-card-in-the-chat-shows-the-value-under-a-resting-pointer-as-one-bubble-inside-its-own-cells.md)'s "while the pointer rests"; revised with ADR-247's pill (2 January 2027): the Copy and Download buttons wait for the same rest, no longer showing at once
- Date: 2027-01-01
- Decision: In the chat, the first bubble over a card's mark is asked only once the pointer has rested 150 ms (`hover::REST`) on one cell; while a bubble is up, a move to another mark asks its bubble at once; anything that takes a bubble away makes the next one wait for a rest again

## Context

[ADR-173](ADR-173-a-card-in-the-chat-shows-the-value-under-a-resting-pointer-as-one-bubble-inside-its-own-cells.md) asked a bubble at every report of the pointer onto a new cell of a settled card, so a pointer crossing a chart on its way elsewhere raised a bubble on each mark it passed. Emil Kowalski's design-engineering skills (commit f5ea3bc734) give tooltips a short delay before the first one shows, so that passing over does not open them, and no delay for the next one once one is open, so that moving along a row of marks reads as one quick look.

## Decision

- **The first bubble.** A report onto a cell of a settled card starts a rest of 150 ms (`hover::REST`); a report on the same cell keeps it, one on another cell starts it again. When the rest ends with the pointer still there, the bubble for that cell is asked. The composed screen's loop wakes at the rest's end, so a pointer that stops sending reports still gets its bubble.
- **The next.** Once a rest has raised a bubble, a move onto another mark of the card asks its bubble at once, across cells with no mark between them too while the pointer keeps moving. A rest of 150 ms that ends on no mark raises nothing, a bubble up before it or not, and the next mark waits for its own rest.
- **Taken away.** As before, at once, in the next write: any key, paste, press, wheel, focus change, resize, a new card, the pointer leaving the card, and every frame that no longer shows the card's band, a bubble up or not. After any of these the next bubble waits for a rest again, and a rest under way ends with nothing shown.
- **The buttons.** The Copy and Download buttons ([ADR-247](ADR-247-a-card-in-the-chat-shows-copy-and-download-buttons-in-its-top-right-cells-while-the-pointer-is-over-it-and-a-click-there-runs-tiles-copy-or-tiles-save-for-it.md)) wait for the same 150 ms rest on the card (`hover::REST`) before they show, and come back with no rest while the pointer returns within the 200 ms they stay after it leaves the card.

## Consequences

- The first bubble comes 150 ms after the pointer stops, plus its drawing (10 to 31 ms, [ADR-173](ADR-173-a-card-in-the-chat-shows-the-value-under-a-resting-pointer-as-one-bubble-inside-its-own-cells.md)); each after it as fast as before.
- Tests: `hover` (no bubble asked before 149 ms of rest, asked at 150, once; a report on the same cell keeps the rest, one on another starts it again; the next mark asked at once, across markless cells too while the pointer moves; a rest on no mark, after a bubble or not, leaves the next to rest; a frame that moves the card after a bubble went on a gap leaves the next to rest; a report straight onto another card takes the bubble away in the next write and leaves that card's cell to rest; each way a bubble goes writes its removal in the next write and leaves the next bubble to rest; a key during a rest ends it), `tests/compose_hover.rs` (the real binary raises the first bubble no sooner than 150 ms after the last report).
