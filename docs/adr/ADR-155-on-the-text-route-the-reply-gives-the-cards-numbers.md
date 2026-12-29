# ADR-155: On the plain text route the reply note asks for the card's key numbers

- Status: Accepted (the maintainer's task of 14 December); amends the reply note of [ADR-081](ADR-081-a-row-that-is-no-object.md) and [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md) on the plain text route alone; its note for values kept on this machine amended 24 Dec 2026 by [ADR-195](ADR-195-a-card-that-is-no-object-is-refused-in-plain-words.md): on the plain text route it reads `Reply: 1 own line, none of its numbers, none guessed`, naming no chart; its list of values amended 29 Dec 2026: of more than 12 values a card's result keeps 12: the marks its highlight names first, then the others, and in either group each series' latest value before the newest of the rest; it lists the kept highlighted ones, `… N more` counting those left out, and the other kept ones, each in the card's order, the count first where every kept value is highlighted (`tiles_term::fallback::summary`; `a_long_cards_text_lists_its_newest_values`, `a_long_cards_text_lists_its_highlighted_values_first`, `a_long_cards_text_lists_each_series_latest_value` and `a_long_cards_text_lists_a_short_spotlit_series_and_each_latest` in `crates/tiles-mcp/src/card/tests.rs`)
- Date: 2026-12-14
- Decision: Where no picture is drawn and the model was given the card's values, the reply note reads `Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the user sees no chart` for one card, and `Reply: each card's label with its key number, in 1 short line or a compact list, plus 1 own line of takeaway if the cards share one, since the user sees no chart` for a dashboard or row of cards; every other route keeps its note word for word

## Context

ADR-081 made the result's reply note `Reply after the chart: 1-2 own lines, none of its numbers`, and ADR-121 kept it as the last note to the model. Both assumed the person sees the chart: the numbers are on it, so the reply need not repeat them.

On the plain text route (`TILES_DRAW=text` with no companion window: Terminal.app, Alacritty, GNOME Terminal, tmux) no picture is drawn. The person is told where the PNG is, and the values on the card are listed only in the tool result, which Claude Code does not show in its view (ADR-121). A reply that holds none of the card's numbers leaves the person with a file path and nothing of what the chart says.

## Decision

- **The plain text route asks for the numbers.** With `Draw::Text` and no companion window, and every card's values given to the model, a single card's note reads `Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the user sees no chart`. It still sits just before the two closing lines for the person (ADR-121), and the route's own note, to give the user the PNG's path, is unchanged.
- **A dashboard or row of cards asks for every card's number.** Its cards are titled with a metric's label, such as `Monthly revenue`, not a claim (the session instructions), and the person needs each card's figure, not two in all. So with more than one card the note reads `Reply: each card's label with its key number, in 1 short line or a compact list, plus 1 own line of takeaway if the cards share one, since the user sees no chart`. It asks for no number beyond each card's key one.
- **The picture routes keep their note.** Under `Draw::Image`, `Draw::Block` and the companion window (ADR-046) the person sees the chart, so `Reply after the chart: 1-2 own lines, none of its numbers` stays, byte for byte.
- **Values kept on this machine keep their note on every route.** When a card's rows were fetched and its values stay here (ADR-005), the model has no numbers to state, and asking for them would ask it to guess, so `Reply after the chart: 1 own line, none of its numbers, none guessed` stays. (Amended 24 Dec 2026 by [ADR-195](ADR-195-a-card-that-is-no-object-is-refused-in-plain-words.md): on the plain text route, where there is no chart to reply after, it reads `Reply: 1 own line, none of its numbers, none guessed`.)

## Consequences

- On the plain text route the person reads the chart's point and its one or two figures in the reply, beside the path to the picture; for a dashboard, each card's label and figure.
- The note says why it asks (`since the user sees no chart`), so a harness that shows it shows something plain.
- Whether a real model states the claim and figures, and stops at one or two, is shown only by a real model, as in ADR-081.
- Tests: `only_the_plain_text_route_asks_the_reply_for_the_cards_numbers`, `on_the_plain_text_route_a_dashboard_asks_for_every_cards_number` and `the_image_text_and_the_plain_text_keep_the_path_as_it_was` in `crates/tiles-mcp/src/card/tests.rs`; `the_reply_note_comes_just_before_the_two_lines_for_the_person` in `crates/tiles-mcp/src/server/tests.rs`.
