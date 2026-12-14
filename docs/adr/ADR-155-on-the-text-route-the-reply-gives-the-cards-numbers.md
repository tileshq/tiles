# ADR-155: On the plain text route the reply note asks for the title's claim and its key numbers

- Status: Accepted (the maintainer's task of 14 December); amends the reply note of [ADR-081](ADR-081-a-row-that-is-no-object.md) and [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md) on the plain text route alone
- Date: 2026-12-14
- Decision: Where no picture is drawn and the model was given the card's values, the reply note reads `Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the user sees no chart`; every other route keeps its note word for word

## Context

ADR-081 made the result's reply note `Reply after the chart: 1-2 own lines, none of its numbers`, and ADR-121 kept it as the last note to the model. Both assumed the person sees the chart: the numbers are on it, so the reply need not repeat them.

On the plain text route (`TILES_DRAW=text` with no companion window: Terminal.app, Alacritty, GNOME Terminal, tmux) no picture is drawn. The person is told where the PNG is, and the values on the card are listed only in the tool result, which Claude Code does not show in its view (ADR-121). A reply that holds none of the card's numbers leaves the person with a file path and nothing of what the chart says.

## Decision

- **The plain text route asks for the numbers.** With `Draw::Text` and no companion window, and every card's values given to the model, the note reads `Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the user sees no chart`. It still sits just before the two closing lines for the person (ADR-121), and the route's own note, to give the user the PNG's path, is unchanged.
- **The picture routes keep their note.** Under `Draw::Image`, `Draw::Block` and the companion window (ADR-046) the person sees the chart, so `Reply after the chart: 1-2 own lines, none of its numbers` stays, byte for byte.
- **Values kept on this machine keep their note on every route.** When a card's rows were fetched and its values stay here (ADR-005), the model has no numbers to state, and asking for them would ask it to guess, so `Reply after the chart: 1 own line, none of its numbers, none guessed` stays.

## Consequences

- On the plain text route the person reads the chart's point and its one or two figures in the reply, beside the path to the picture.
- The note says why it asks (`since the user sees no chart`), so a harness that shows it shows something plain.
- Whether a real model states the claim and figures, and stops at one or two, is shown only by a real model, as in ADR-081.
- Tests: `only_the_plain_text_route_asks_the_reply_for_the_cards_numbers` and `the_image_text_and_the_plain_text_keep_the_path_as_it_was` in `crates/tiles-mcp/src/card/tests.rs`; `the_reply_note_comes_just_before_the_two_lines_for_the_person` in `crates/tiles-mcp/src/server/tests.rs`.
