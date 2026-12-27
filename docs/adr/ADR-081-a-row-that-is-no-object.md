# ADR-081: A row that is no object is refused naming `data.rows` and showing one row, and the result's last line is a note about the reply

- Status: Accepted; the result's last line amended by [ADR-121](ADR-121-a-chart-result-opens-and-ends-with-lines-for-the-person.md), which keeps the reply note as the last word to the model and ends the result with two lines for the person; amended 14 Dec 2026 by [ADR-155](ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md): on the plain text route, where the person sees no chart, the note asks for the title's claim and its key numbers, or each card's label with its key number; amended 24 Dec 2026 by [ADR-195](ADR-195-a-card-that-is-no-object-is-refused-in-plain-words.md): a card that is no object is refused the same way, and on the plain text route the note for a card whose values stay on this machine reads `Reply: 1 own line, none of its numbers, none guessed`, naming no chart
- Date: 2026-11-30
- Decision: A row that is no object is refused naming `data.rows` and showing one made-up row, the same for every call, with the call's column names listed, a list row is never read, and the result's last line is a note about the reply

## Context

On the Mac, Codex (codex-cli 0.172.0) sent `data.rows` as lists, `["W1",90]`, in 2 of 3 turns. The refusal, "invalid type: sequence, expected a map; send v, form, title, claim, fields and data as keys of this object itself", named neither `data.rows` nor what a row should be, so Codex gave up and told the user the chart tool had rejected the dashboard.

Codex also passed the result's last line, "After the chart, add one or two lines of your own; do not repeat the numbers.", on to the user.

## Decision

### Rows

- **A list row is never read.** Nothing in a call says for certain which value is which: a JSON object has no order and a client may reorder `fields`, a first row may hold the column names, a `columns` key may contradict `fields`. Two numeric columns swapped draw a wrong card with nothing to show for it, and a wrong chart is the worst fault (ADR-003).
- **The refusal names the row and shows one.** `data.rows[0]: is a list, but a row is an object, so Tiles drew nothing; send data as {"rows": [{"name": "A", "group": "B", "value": 1}]} with your own rows, each an object keyed by column name; your columns A-Z: "signups", "week"`. In a dashboard the key is the card's, `row[0].data.rows[0]`. `data.rows` that is no list is refused the same way, and so is `data` that is no object, under `data`. Rows beside an `omni` or `warehouse` that is not null keep the refusal of two sources.
- **The example is the same for every call.** It is made up, the schema takes it, and it draws in every form, alone or with a second period where the form needs two, one number column filling every number role. It holds no value of the call, and the list of the call's columns says its order, so neither teaches which of the call's values is which. The columns are each cleaned and quoted whole; those with no room are counted, and the fix stays under 300 characters (the server cuts a whole refusal at 600, as before).
- **The tool asks for objects.** The description says each row is an object, with one short example, the schema's `data.rows` adds "never a list", and the session instruction says "as objects". The schema's shape is as it was.

### The result's last line

It reads `Reply after the chart: 1-2 own lines, none of its numbers`, or, for a card whose values stay on this machine, `Reply after the chart: 1 own line, none of its numbers, none guessed`. It is a note about the reply, not a sentence to anyone, shorter than the one it replaces, and it asks for the same things. (Amended 14 Dec 2026 by [ADR-155](ADR-155-on-the-text-route-the-reply-gives-the-cards-numbers.md): on the plain text route the person sees no chart, so there it reads `Reply: 1-2 own lines stating the title's claim and its 1-2 key numbers, since the user sees no chart`, and for a dashboard or row of cards it asks for each card's label with its key number. Amended 24 Dec 2026 by [ADR-195](ADR-195-a-card-that-is-no-object-is-refused-in-plain-words.md): on the plain text route a card whose values stay on this machine gets `Reply: 1 own line, none of its numbers, none guessed`, since there is no chart to reply after.) Harnesses may show the result text in their own tool row, so it has to be plain to a user too. Weighed and left:

- `[model only] below the chart: 1-2 own lines, no number repeated` is the firmest mark, but reads as jargon in a tool row.
- `Reply: chart, then 1-2 own lines` would ask for a chart in the reply where the terminal shows no pictures.
- `1-2 own lines after the chart, no numbers` does not say what the lines are for, and forbids every number.
- No line at all leaves only the session instruction, which a server started without `tiles run` may not deliver.

## Consequences

- A model that sends lists is refused, and shown a row to send. Whether it then draws the chart is only shown by real models; the laptop check is the proof, as in ADR-045.
- What a user sees with the new last line is shown the same way.
- Tests: `a_row_that_is_no_object_is_refused_naming_it_and_showing_one`, `a_list_row_is_refused_the_same_way_whatever_it_holds`, `a_refused_row_lists_the_calls_columns_bounded_and_safe_to_print` and `a_refused_row_names_the_keys_left_out_and_leaves_two_sources_to_their_refusal` in `crates/tiles-intent/src/tests.rs`; `the_row_a_list_row_refusal_shows_draws_in_every_form` in `crates/tiles-engine/tests/rules.rs`; `the_block_instruction_asks_for_the_block` in `crates/tiles-mcp/src/instructions.rs`; `rows_sent_as_lists_are_refused_naming_data_rows_and_showing_one`, `the_tool_asks_for_object_rows_with_one_example_that_draws` and `the_results_last_line_is_about_the_reply_and_reads_as_no_sentence` in `crates/tiles-mcp/src/server/tests.rs`; `crates/tiles-intent/tests/property.rs` and the `intent` fuzz target hold that no list row is read.
