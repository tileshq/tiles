# ADR-205: The pane's last row says in plain words what a click does, how many cards are below, and only the keys that do something

- Status: Accepted; amends [ADR-070](ADR-070-pane-polish-and-focus-on-click.md)'s status line, whose left named the pane and the call and whose right always held `q r s d u`, and [ADR-073](ADR-073-agent-opens-the-pane-and-reads-picks.md)'s words for what a click does, for a card being opened and for a card that was not opened
- Date: 2026-12-25
- Decision: The pane's status line names no pane, file or card; it says `click a value to highlight it on every chart`, then at the right `↓ N more cards` while cards end below the pane, `↑↓ scroll` while the page is taller than the pane, `s sort`, `d drill` and `u up` only while the pointer is over a card each acts on, `r reset` once something is picked, and `q close`

## Context

A dashboard of seven cards was opened in a half-window pane on 25 December 2026. Its last row read `tiles pane · card e8d966   click a mark   q quit  r reset  s sort  d drill`. A review of that session found four faults in the one line:

- `card e8d966` is the id the agent opens a card by. It tells the person nothing, and the dashboard already has a title above its cards.
- "Mark" is a chart maker's word for a bar, a point or a segment.
- `s sort` and `d drill` were offered on a dashboard none of whose cards could be sorted or drilled: `s` sorts six forms ([ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md)) and `d` drills only a card drawn from an Omni date field.
- The pane showed three of the seven cards and half of a fourth. Nothing said there were more, and the one key that reaches them was not on the line.

## Decision

- **No name.** The line holds no `tiles pane`, no file name and no card id. While another card's rows are asked for it says `opening another card…`, and for a card the pane could not take `another card was not opened; ask the agent why` (`a card was not opened` where it is narrow). The reason still goes to the agent alone (ADR-073).
- **What a click does, in plain words.** Before anything is picked: `click a value to highlight it on every chart`, on a pane of one card too; `click a value` where it is narrow. ADR-073's three other hints keep their meaning in the same words: `click a value to highlight it, again if nothing happens`, `click the pane, then click a value to highlight it` and `the pane has the keyboard now · click a value to highlight it`. Once a value is picked the line says `1 value highlighted, N cards`; a click on nothing says `no value there`, and where it cleared the pick, `no value there, highlight cleared`. The line no longer says that a legend entry hides its series: one hint is read, two are not.
- **How many cards are below.** `↓ N more cards` counts the cards that end below the pane's last row, whether that row cuts them or they are wholly under it, so a card of which only the top shows is counted. It is `↓ 1 more card` for one and is left out at none. Every scroll writes the line again, so the count is always that of the screen.
- **Only the keys that do something.** `↑↓ scroll` shows while the page is taller than the pane, at its foot too, where the arrows go back up. `s sort` shows while the pointer is over a card `s` sorts, `d drill` over a card whose rows come from an Omni date field with a finer timeframe and whose query has room for it among the fields Omni takes (`state::drills`, the rule `d` itself checks), and `u up` over a drilled card. `r reset` shows once something is picked. `q close` always shows: `q` closes the pane and nothing else. The keys themselves act as before wherever the pointer is, and a key pressed where it does nothing still says why.
- **The line follows the pointer.** A pointer that moves onto a card with other keys, or off it, has the line written again in the same update as its hover. No card is sent for it.
- **Narrow panes.** The hint takes its short form where its long one does not fit beside every key some card of this pane may add, so its words do not change as the pointer moves from card to card. Then the gaps between the keys tighten and the count reads `↓ N more`; then the right side goes, and last the hint. Nothing is cut inside a word, as before.
- **Still no label from a row.** The line names no value of a card's rows (ADR-070): the count is a number of cards, and a sort's or a drill's note names the card by its title as it did.

## Consequences

- The tooltip still says `click to focus` and a value's name, and the agent's `pane_state` still calls a pick a focus. Those words are for a record of their own.
- A hover that changes the keys and every scroll now send the status line, a few hundred bytes of text, where they sent none.
- The pane's tests no longer find the first frame by the words `tiles pane` or `quit`: they wait for the line's own erase and for `close`.
- Tests, in `crates/tiles-cli/src/pane/mod.rs`: `the_status_line_never_holds_a_card_id`, `the_status_line_counts_the_cards_below_the_view`, `the_status_line_offers_sort_only_over_a_card_it_sorts`, `the_status_line_offers_drill_and_up_only_over_a_card_they_act_on`, and the four `..._is_whole_at_every_width` tests, which now hold the new words on a pane of one card and of several. In `crates/tiles-cli/tests/pane.rs`, `a_click_that_picked_nothing_says_why_on_the_status_line` reads the line through the real binary.
