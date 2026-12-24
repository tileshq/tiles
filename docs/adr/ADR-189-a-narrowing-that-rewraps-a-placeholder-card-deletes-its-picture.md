# ADR-189: A narrowing that rewraps a placeholder card deletes its picture

- Status: Accepted; amends [ADR-130](ADR-130-each-session-sends-its-cards-under-image-ids-of-its-own.md)'s "the painter never deletes a card's picture"
- Date: 2026-12-23
- Decision: On the placeholder route, after any change of the terminal's width, the wrapper's screen model forgets every card's rows on the main screen, and a card is drawn again only where the harness writes its block again; a card the narrowing cuts also has its picture deleted, and its place stays blank until the harness writes its block again, which sends it again, settled, under a new image id

## Context

On the placeholder route (kitty, Ghostty and iTerm2) a card is text: rows of placeholder cells that name the card's image id, which the terminal fills from the picture. The main screen and its scrollback rewrap when the window narrows. A card row longer than the new width goes on over the rows under it, its right part under its left, and every cell still draws its part of the picture, so the card shows in strips.

`Painter::resize` forgot the card's placements and left the redraw to the harness. The Mac pass of 23 December 2026 (Ghostty, a stand-in harness that never draws again) opened a split beside a 151-column dashboard in a 159-column window. The left pane, about 79 columns, showed each row's right half under its left half until the session ended. An inline harness leaves its scrollback the same way, and a split beside a card made at full width halves it.

ADR-130 kept every card's picture for the session, since the scrollback still shows it. Once a narrowing has rewrapped a card's rows, those copies show strips, not the card.

## Decision

- The painter keeps, for each image id it drew a card's copies under on the main screen, the right edge of the widest copy, or of the harness's text on its rows when that goes further, as a title beside a narrow card does (`Painter::wide`): a row of text past the new width rewraps too and pushes the card's rows under it apart.
- A resize to fewer columns than that edge deletes the picture (`a=d,d=I`) with the other deletes it owes, at ground (`Painter::rewrap`), so the strips stand empty. Tiles decides; the harness need not.
- The rule, for every card: after any change of width on the placeholder route, the screen model forgets the card's rows on the main screen, and the card is drawn again only where the harness writes its block again. Ghostty and kitty rewrap the main screen at every change of width, both ways, and move every row under the first one they rewrap; the model keeps its rows where they stood (`vt100` cuts each row short, or pads it, and never rewraps it). So the model erases every row holding a card's token, or a half-typed one, at its next ground point on the main screen (`Painter::rewrapped`, `Painter::forget_screen`). Without that, the paint at the harness's next write of any kind, a prompt drawn again or a size question (`CSI 14 t`), drew a card where its block stood before the rewrap, over the rows the terminal had moved its text to, and a card the terminal had moved down showed twice (G6b: a 60-column card under the 151-column dashboard). A card the change of width does not cut keeps its picture and is not sent again: its cells stand where the terminal moved them.
- The card's entrance, if still to play, is dropped. A paint of its block written again sends the card again, settled, under the next of the session's image ids (`kitty::CardImages::forget`), so the strips left in the scrollback, which name the old id, stay empty.
- A card drawn only on the alternate screen keeps its picture: a full-screen harness writes its screen again at a resize, the alternate screen has no scrollback, and the card is placed again with no picture sent.
- The pre-cut and sixel routes are unchanged. Their pictures are placements and pixels, not cells that name a picture; how their terminals treat them on a rewrap was not measured.

## Consequences

- The trade-off: after a narrowing cuts a card, and also after the window widens back (the split closes) and the terminal puts its rows together again, the card's place stays blank until the harness draws its block again. An inline harness that does not write its scrollback again leaves it blank for the session. Nothing is sent at a widening.
- Each narrowing past a card on the main screen that the harness then draws again sends the card's picture again, about 180 KB for a dashboard.
- Tests: `wrap::paint::tests::reflow` rewraps a model terminal's main screen as Ghostty and kitty do and fails when a held picture shows in strips after a narrowing with the harness quiet, when a card drawn again keeps its old id, when a harness write after the narrowing, on the main screen or back from the alternate one, draws a card where its rows stood before the rewrap, the card cut or not (one under a rewrapped dashboard or a rewrapped line, or one written while the split was open once it closes), when a narrowing past the title beside a card leaves its picture, and when a narrowing that cuts no card, or cuts only an alternate screen's card, deletes anything or draws the card again.
