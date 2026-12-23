# ADR-189: A narrowing that rewraps a placeholder card deletes its picture

- Status: Accepted; amends [ADR-130](ADR-130-each-session-sends-its-cards-under-image-ids-of-its-own.md)'s "the painter never deletes a card's picture"
- Date: 2026-12-23
- Decision: On the placeholder route, when the terminal narrows past a card drawn on the main screen, the wrapper's painter deletes the card's picture until the screen is that wide again; a paint of its block meanwhile sends it again, settled, under a new image id

## Context

On the placeholder route (kitty, Ghostty and iTerm2) a card is text: rows of placeholder cells that name the card's image id, which the terminal fills from the picture. The main screen and its scrollback rewrap when the window narrows. A card row longer than the new width goes on over the rows under it, its right part under its left, and every cell still draws its part of the picture, so the card shows in strips.

`Painter::resize` forgot the card's placements and left the redraw to the harness. The Mac pass of 23 December 2026 (Ghostty, a stand-in harness that never draws again) opened a split beside a 151-column dashboard in a 159-column window. The left pane, about 79 columns, showed each row's right half under its left half until the session ended. An inline harness leaves its scrollback the same way, and a split beside a card made at full width halves it.

ADR-130 kept every card's picture for the session, since the scrollback still shows it. Once a narrowing has rewrapped a card's rows, those copies show strips, not the card.

## Decision

- The painter keeps, for each image id it drew a card's copies under on the main screen, the right edge of the widest copy (`Painter::wide`).
- A resize to fewer columns than that edge deletes the picture (`a=d,d=I`) with the other deletes it owes, at ground (`Painter::rewrap`). The strips stand empty whether or not the harness writes its screen again. Tiles decides; the harness need not.
- The card's entrance, if still to play, is dropped. A later paint of its block sends the card again, settled, under the next of the session's image ids (`kitty::CardImages::forget`), so the strips left in the scrollback, which name the old id, stay empty.
- A resize back to at least that edge, as when the split closes, sends the picture again under its old id (`Painter::withdrawn`): Ghostty and kitty put the rewrapped rows back together, and the card shows where it stood, harness quiet or not. A card drawn again meanwhile (`tiles theme`, [ADR-021](ADR-021-obsidian-default-and-theme-switch.md)) goes up under every id its copies name.
- A card drawn only on the alternate screen keeps its picture: a full-screen harness writes its screen again at a resize, the alternate screen has no scrollback, and the card is placed again with no picture sent.
- The pre-cut and sixel routes are unchanged. Their pictures are placements and pixels, not cells that name a picture; how their terminals treat them on a rewrap was not measured.

## Consequences

- A card cut by a narrowing leaves empty rows, not strips, where the harness does not draw it again.
- Widening again brings a deleted card back only once no copy of it is wider than the screen; a widening short of that leaves the rows empty. A terminal that did not put the rows back together would show the strips again; Ghostty and kitty do.
- Each narrowing past a card on the main screen that the harness then draws again sends the card's picture again, about 180 KB for a dashboard, and each widening back past it sends it once more. A drag across a card's edge sends it once per crossing.
- Tests: `wrap::paint::tests::reflow` rewraps a model terminal's main screen as Ghostty and kitty do and fails when a held picture shows in strips after a narrowing with the harness quiet, when a card drawn again keeps its old id, when a widening back does not show the card again or a widening short of it does, when a theme change misses a copy shown again, and when a narrowing that cuts no card, or cuts only an alternate screen's card, deletes anything.
