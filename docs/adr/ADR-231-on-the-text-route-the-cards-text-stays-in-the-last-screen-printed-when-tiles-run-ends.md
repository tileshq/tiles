# ADR-231: On the text route the card's text stays in the last screen printed when `tiles run` ends

- Status: Accepted; amends [ADR-100](ADR-100-the-invisible-screen.md)'s way out, whose print at the exit left every card's rows blank, and [ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)'s card as text, for that print
- Date: 2026-12-29
- Decision: When `tiles run` ends, the print of the harness's last main-screen rows writes each card the text sink drew as its text in its block's place, as the session's last frame showed it; a card drawn as a picture keeps its rows blank, its picture freed as before; a card scrolled above the last screen is still lost with the rest of the conversation

## Context

The composed screen draws on the terminal's alternate screen. When the harness quits, Tiles gives the terminal back and prints the harness's last main-screen rows under the shell's lines ([ADR-100](ADR-100-the-invisible-screen.md): "the harness's last main-screen rows are printed, not the whole of it"). That print wrote every card's rows blank, on every route. This was right for every card when the rule was written (#312, 26 December), because every composed card was a picture. As Tiles leaves, each sink deletes its pictures, so the cells left behind would show nothing, or a picture another session reuses under the same id ([ADR-130](ADR-130-each-session-sends-its-cards-under-image-ids-of-its-own.md)).

[ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md) then composed every session, and a terminal with no pictures (Terminal.app, or any terminal behind tmux, GNU screen or herdr) has each card drawn as text in its block's place: its title, its values and where its picture was saved. The exit print stayed as it was. In the RC1 Grok batch B48 (job TT, 29 December 2026), Terminal.app showed the card as text for the whole session. After `q`, the shell's screen showed the reply and the lines after it, with the card's seven rows blank between them. The same happens on fm-vps inside tmux with `--route text`. On that route the text is the card: blanking it takes the chart out of the terminal, and nothing is freed by doing so.

## Decision

- **The text route.** As Tiles leaves, the print of the harness's last main-screen rows puts each card the text sink drew in its block's place: the lines the frames showed there, cut at the block's columns, a character a column, written as the frames write them ([ADR-201](ADR-201-every-session-in-a-terminal-is-composed.md)'s card as text). Only a card this session's frames found counts. A block of another session's card, or of a card not in the cache, stays blank as before.
- **The picture routes.** Unchanged: a card's rows are blank in the print, and its picture is deleted as Tiles leaves. No placeholder cell is printed.
- **Ctrl-Z.** The stop's print of the rows under the last frame ([ADR-200](ADR-200-on-ctrl-z-the-composed-screen-prints-what-the-harness-wrote-after-its-last-frame.md)) is unchanged, on every route.
- **What stays lost.** Only the last screen is printed (ADR-100). A text card scrolled above it is lost with the rest of the conversation, as before.

## Consequences

- After a session in Terminal.app, tmux, GNU screen or herdr, the terminal and its scrollback keep the cards of the last screen as text: the person can still read the chart's values and the path of its PNG.
- The pipe remembers each card its frames found, by the id typed in its block, for the print.
- Tests in `crates/tiles-term/tests/compose_text.rs`: `a_card_drawn_as_text_stays_in_the_print_as_tiles_run_ends` fails without this change. `a_cards_picture_leaves_its_rows_blank_in_the_print_as_tiles_run_ends` keeps the kitty route's print blank, with no placeholder cell and no word of the card.
- Not run: a live session in Terminal.app with this change. It is owed as a Mac row.
