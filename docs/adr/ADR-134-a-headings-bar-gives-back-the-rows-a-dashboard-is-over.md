# ADR-134: A heading's bar gives back the rows a dashboard is over, so the heading never has it refused

- Status: Accepted; amends "10 px above and below the text" in [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md) where the bar would have the dashboard refused
- Date: 2026-12-08
- Decision: Where a dashboard's heading would take it over the 99 rows a picture may cover, the heading's bar gives back the rows over: its margins and padding narrow first, down to a fifth, and its text is drawn smaller only where that is not enough, down to two fifths of its size; the dashboard is refused only where even that least heading leaves it over 99

## Context

A picture covers at most 99 rows, and a dashboard taller than that is refused with "the cards stack N rows tall in this terminal, over 99; draw fewer cards in this call". The bar of [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md) puts 6 px above the heading, 10 px of padding above and below its text, and 14 px under it, and its padding narrows the width the text wraps in, so a long title or note can wrap to one more line. A dashboard whose cards stood well within 99 rows was refused because of that: three scorecards over 80 columns of 9 by 17 pixels, with the screen's height not told, take 90 rows, and 100 with the heading. The refusal tells the model to draw fewer cards, though the cards were never the cause.

Drawing the whole dashboard smaller was considered, as a card too tall for the window is (`fit_rows`). It resamples every card by a percent or two, which softens hairlines that otherwise land on whole pixels, and changes cards that were not the cause.

## Decision

- **Only where it would be refused.** A dashboard within 99 rows with its heading whole is drawn as before, pixel for pixel, and so is one fitted to a window's rows.
- **The rows over, and no more.** The heading gives back as many rows as the dashboard is over, so it covers exactly 99.
- **The bar first.** Its margins and padding narrow alike, to a fifth at the least. Its box, its border and its text's left edge stay, so it reads on every terminal background as ADR-086 has it.
- **Text smaller before it is cut.** Where the narrowed bar is still over, its title and note are drawn smaller, the largest size that fits, never below two fifths of their size; a smaller size can also undo a wrap the bar's padding caused. Text is never cut.
- **Refused only past the least.** Where even the least heading leaves the dashboard over 99 rows, it is refused in the same words as before, with the rows of the heading as drawn whole.

## Consequences

- A dashboard that would be refused is laid out and drawn once more.
- A heading has one more golden, `heading-short`, with two rows of its bar given back.
- The 99 rows a refusal names stay the most a picture covers, and what the tool tells the model about them stays true.
