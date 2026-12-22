# ADR-138: A heading's bar gives back the rows a dashboard is over, so the heading never has it refused

- Status: Accepted; amends "10 px above and below the text" in [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md) where the bar would have the dashboard refused
- Date: 2026-12-08
- Decision: Where a dashboard's heading would take it over the 99 rows a picture may cover, the heading's bar gives back the rows over: its margins and padding narrow first, down to a fifth, and its text is drawn smaller only where that is not enough, never below three fifths of its size; where even that least heading leaves the dashboard over 99, the heading is dropped, not the dashboard, and a dashboard is refused only where its cards alone are over 99

## Context

A picture covers at most 99 rows, and a dashboard taller than that is refused with "the cards stack N rows tall in this terminal, over 99; draw fewer cards in this call". The bar of [ADR-086](ADR-086-the-heading-stands-on-the-cards-surface.md) puts 6 px above the heading, 10 px of padding above and below its text, and 14 px under it, and its padding narrows the width the text wraps in, so a long title or note can wrap to one more line. A dashboard whose cards stood well within 99 rows was refused because of that: three scorecards over 80 columns of 9 by 17 pixels, with the screen's height not told, take 90 rows, and 100 with the heading. The refusal tells the model to draw fewer cards, though the cards were never the cause.

Drawing the whole dashboard smaller was considered, as a card too tall for the window is (`fit_rows`). It resamples every card by a percent or two, which softens hairlines that otherwise land on whole pixels, and changes cards that were not the cause.

## Decision

- **Only where it would be refused.** A dashboard within 99 rows with its heading whole is drawn as before, pixel for pixel, and so is one fitted to a window's rows.
- **The rows over, and no more.** The heading gives back as many rows as the dashboard is over, so it covers exactly 99.
- **The bar first.** Its margins and padding narrow alike, to a fifth at the least. Its box, its border and its text's left edge stay, so it reads on every terminal background as ADR-086 has it.
- **Text smaller before it is cut.** Where the narrowed bar is still over, its title and note are drawn smaller, the largest size that fits, never below three fifths of their size, below which they no longer read well; a smaller size can also undo a wrap the bar's padding caused. Text is never cut.
- **The heading dropped, not the dashboard.** Where even the least heading leaves the dashboard over 99 rows, its cards are drawn without it, and the result tells the model so. Where that heading's note was the build its cards were read from ([ADR-034](ADR-034-warehouse-surface.md)), the build goes on each of those cards with no subtitle instead, as on a lone card, so the picture still shows it, and the result says so too; where the cards with it are over 99 rows, the dashboard is refused. A dashboard is refused only where its cards alone, with any such build, are over 99 rows, in the same words as before, with the rows its cards take, or where every card read from that build has a subtitle of its own, so the build would have nowhere to go, in the words it was refused in before, with the rows it took with its heading whole.
- **Rows as drawn.** The rows given back are counted at the terminal's own cells, so a dashboard its bar brings within 99 rows is drawn with no fit to a window taller than that. Where the bar cannot give that many there, a dashboard fitted to such a window gives back the rows it is over at the cells it was fitted to, the same cards on the same cells under a shorter heading, so it covers exactly 99 there too.

## Consequences

- A dashboard that would be refused is laid out once more with a short heading, once more where it was fitted to a window, and once more where it goes without its heading, with no pixels drawn; only the picture chosen is drawn, once, and drawn once more where its build then goes on its cards.
- A heading has one more golden, `heading-short`, with two rows of its bar given back.
- The 99 rows a refusal names stay the most a picture covers, and what the tool tells the model about them stays true.
