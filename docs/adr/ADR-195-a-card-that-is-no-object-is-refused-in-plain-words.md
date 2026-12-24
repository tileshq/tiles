# ADR-195: A card that is no object is refused in plain words, and the plain text route's note for values kept here names no chart

- Status: Accepted (the maintainer's task of 30 November, from the reviews of [ADR-081](ADR-081-a-row-that-is-no-object.md)'s change); amends [ADR-155](ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md)'s note for values kept on this machine on the plain text route alone
- Date: 2026-12-24
- Decision: A card that is a list, text, a number, true or false, or null is refused as `is a list, but a card is an object, so Tiles drew nothing` with one fixed fix that says where cards and their rows go, never read by position and never repeating a value; on the plain text route a card whose values stay here gets `Reply: 1 own line, none of its numbers, none guessed`

## Context

ADR-081 refused a row that is no object, but not a card that is no object. A model that put a card's rows under the call's own `rows`, `"rows": [["W1", 90]]`, had `"W1"` read as a dashboard card, and was refused as `rows[0][0]: not a valid chart: invalid type: string "W1", expected struct RawIntent`. That names an internal type and repeats a value of the call. A number, `true` or `null` under `row` was refused the same way. A card sent as a list was worse: serde reads a struct from a list by its fields' order, so `["column", "Signups dipped in W3", ...]` was read as a card's keys, and the refusal, `invalid type: map, expected a string`, said nothing the model could act on. The call's own arguments were already refused when they are no object, before any card is read.

The same reviews found that on the plain text route, where no picture is drawn, a card whose rows were fetched and whose values stay on this machine kept the reply note `Reply after the chart: 1 own line, none of its numbers, none guessed`. There is no chart to reply after. ADR-155 changed the plain text route's note where the model has the card's numbers and kept this one word for word.

## Decision

- **A card is read only as an object.** Every card, the call's own and each one under `row` and `rows`, is checked before its keys are read. One that is a list, text, a number, true or false, or null is refused under its place, such as `rows[0][0]` or `row[1]`: `is text, but a card is an object, so Tiles drew nothing; send each card as an object of its own keys, such as form, title, claim, fields and data; row is a list of such cards, rows a list of lists of them, and a card's own rows go under its data.rows`.
- **The fix is the same for every call.** It says what a card is, where cards go in a dashboard, and where a card's rows go, so it answers rows sent as the call's `rows` and cards sent a level too deep alike. It names no type of the server and holds no value of the call: the only word of the card itself is what kind of value it was, in the words ADR-081's row refusal uses.
- **A list is never read as a card.** As with rows (ADR-081), nothing in a list says which value is which key, and a wrong chart is the worst fault (ADR-003).
- **On the plain text route a note for values kept here names no chart.** With `Draw::Text` and no companion window, a card or dashboard any of whose values stay on this machine (ADR-005) ends its notes with `Reply: 1 own line, none of its numbers, none guessed`. It asks what the old note asked, without the chart the person does not see. Every other route keeps `Reply after the chart: 1 own line, none of its numbers, none guessed` word for word, and the notes of ADR-155 for values the model was given are unchanged.

## Consequences

- A model that sends data rows or a list where a card goes is told, in one sentence, what a card is and where its rows go. Whether it then draws the card is shown only by real models, as in ADR-081.
- `tiles render` of a file that holds no object is refused the same way, under the file's name.
- Tests: `a_card_that_is_no_object_is_refused_in_plain_words` in `crates/tiles-intent/src/tests.rs`; `a_card_that_is_no_object_is_refused_in_plain_words_on_every_route` and `the_reply_note_comes_just_before_the_two_lines_for_the_person` in `crates/tiles-mcp/src/server/tests.rs`; `only_the_plain_text_route_asks_the_reply_for_the_cards_numbers` and `on_the_plain_text_route_a_dashboard_asks_for_every_cards_number` in `crates/tiles-mcp/src/card/tests.rs`.
