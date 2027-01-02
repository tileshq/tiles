# ADR-253: A pressed card button shows pressed until its action answers

- Status: Accepted; amends [ADR-247](ADR-247-a-card-in-the-chat-shows-copy-and-download-buttons-in-its-top-right-cells-while-the-pointer-is-over-it-and-a-click-there-runs-tiles-copy-or-tiles-save-for-it.md)'s "what the person sees"; revised with ADR-247's pill (2 January 2027): the pressed look is the pill's pressed face, the icon at full ink on a square of ink at 10% behind it, drawn ahead with the pill's other looks, no longer a plate of its own
- Date: 2027-01-01
- Decision: A press on a card's Copy or Download button that asks its action shows that button pressed, the pill's pressed face, in the first frame after the press; the done or failed look replaces it when the action answers

## Context

[ADR-247](ADR-247-a-card-in-the-chat-shows-copy-and-download-buttons-in-its-top-right-cells-while-the-pointer-is-over-it-and-a-click-there-runs-tiles-copy-or-tiles-save-for-it.md) runs a button's action on the hover thread and changes the button to a done or failed look when the action answers. Between the press and that answer nothing on screen changed: a save that takes a moment to write its file, or a copy waiting on the pasteboard, looked like a press that missed. A control should answer a press at once (Emil Kowalski's design-engineering skills, commit f5ea3bc734: "the UI feels like it's truly listening"). On the web that answer is a scale of 0.97 on press; a button here is a picture two cells wide, where a 3% scale moves its edge by under one pixel, so the answer is a plate instead.

## Decision

- **The pressed look.** A fourth state, `Pressed`, beside Ready, Done and Failed: the button's icon at full ink on a rounded square of ink at 10% behind it, one of the pill's looks drawn ahead with the others (ADR-247). It differs from every other look of the pill.
- **When.** Only a press that asks its action (one on a button the last frame written shows there, [ADR-247](ADR-247-a-card-in-the-chat-shows-copy-and-download-buttons-in-its-top-right-cells-while-the-pointer-is-over-it-and-a-click-there-runs-tiles-copy-or-tiles-save-for-it.md)'s click rule) presses it, in the frame after the press, sent again alone over itself as any state change is. It stays pressed while the action runs; the action's answer replaces it with done or failed in the same way.
- **What still takes it away.** Nothing changes there: the pill goes 200 ms after the pointer leaves the card, or at once in the write of any frame that no longer shows the card's band, pressed or not; an answer that comes after shows nothing, and the buttons come back ready.

## Consequences

- One picture more per press, about the size of the done look's.
- Tests: `hover` (a click shows the button pressed in the frame after it and until its action answers, with no clock ending it, then its check or cross; off the card, a late answer changes nothing), `compose::buttons` (the pressed look, then the answer, each send the one pill again).
