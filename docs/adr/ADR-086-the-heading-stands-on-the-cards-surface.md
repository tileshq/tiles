# ADR-086: A dashboard's heading stands in a slim bar of the cards' surface

- Status: Accepted; supersedes "text with no card box" in [ADR-020](ADR-020-dashboards.md); its 10 px above and below the text is amended by [ADR-138](ADR-138-a-headings-bar-gives-back-the-rows-a-dashboard-is-over.md) where the bar would have the dashboard refused
- Date: 2026-11-30
- Decision: A dashboard's heading is drawn in a bar with the cards' surface, border, radius and shadow, its title on the cards' title edge and its note at the right of the same line, so its contrast is the cards' own on any terminal background

## Context

The heading was the theme's ink on a transparent picture, so it stood on whatever the terminal showed. With the plain light theme on a terminal of `#1e1e2e` its title had a contrast of 1.1:1, and with the plain dark theme on `#fdf6e3` 1.2:1. A card carries its own surface (card rule C6); the heading did not.

Picking the ink from the terminal's background was considered. `tiles run` reads that background, but a server started without `tiles run` does not know it, a harness can paint a background of its own, the terminal's theme can change after the card is drawn, and on a middle grey neither theme's ink reaches 4.5:1. A plate in the page colour was drawn and dropped: a grey slab in the light theme, and in the dark theme darker than the cards it names.

## Decision

- **The surface.** `Engine::heading` gives a scene with the card's box, so the raster draws the same surface, border, radius and shadow as a card, in every theme, from the tokens a card takes. Its edges are the cards' edges: it starts where they start and ends where the widest line of cards ends, up to the 9600 px a board may be.
- **One line where it fits.** The title starts on the cards' title edge. The note ends on their inner right edge, on the title's baseline, where both fit with 24 px between them. Otherwise the title wraps into balanced lines and the note goes under it, wrapped. A word wider than the line, such as a Japanese sentence, breaks between characters, with closing punctuation kept off the start of a line and opening punctuation off its end. No text is cut. A card's title and subtitle and the pane's heading wrap by the same rule. A long word of another script, such as a German compound or a URL, breaks mid-word with no hyphen, since a hyphen would be read as part of it; Thai, which writes a sentence with no spaces, can break inside a word. Cutting it, or letting it run off the card, would lose text.
- **Slim.** 10 px above and below the text. The bar grows to whole terminal cells and the text is centred in it. The text sizes are ADR-020's.
- **The pane is unchanged.** `Engine::pane_heading` stays text with no box, since the pane fills its window with the theme's page colour ([ADR-070](ADR-070-pane-polish-and-focus-on-click.md)).

## Consequences

- A heading is taller, at cells 16 CSS pixels tall. A one-line title alone takes 5 rows where it took 3. With a note it takes 5 where it took 4, from 60 columns up, and 6 at 40. A title of 82 characters over a note of 66 takes 6 where it took 4 at 120 columns, 7 where it took 5 at 80, 10 where it took 5 at 60, and 11 where it took 9 at 40, since it wraps inside the bar's padding.
- The heading reads on every terminal: ink and muted text on the card are held to 4.5:1 in every theme by `tests/themes.rs`, and `tests/crisp.rs` measures the drawn heading over five backgrounds.
- A heading has goldens, `heading`, `heading-wrapped` and `heading-alone`, in each theme. The house set takes its own when a build with the design pack is next blessed.
