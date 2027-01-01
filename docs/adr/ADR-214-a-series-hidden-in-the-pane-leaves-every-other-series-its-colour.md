# ADR-214: A series hidden in the pane leaves every other series its colour

- Status: Accepted; amends [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md)'s legend toggle, which drew a card with a series hidden as a card of the rows left
- Date: 2026-12-27
- Decision: A card that hides series through its legend is laid out against the card with them all (`Engine::scene_keeping`), so each series left takes its colour by its name among all of them and not by its place among those left, and the series left beside a hidden series the call named keep the look they had beside it

## Context

The pane hides a series by leaving its rows out of the card's intent (`pane::state::without`, [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md)) and lays the card out again. The engine gives each series its colour by its place among the series it is handed: the categorical colours in order where none is named, and the accent for the named one with greys in order for the rest (K1, K6 in [docs/card-rules.md](../card-rules.md)).

So a click on a legend entry changed colours it was not aimed at. With three series and the first hidden, the second took the first's colour and the third the second's. With the named series hidden, the two left, drawn in greys beside it, turned into the first two categorical colours. With another series hidden beside the named one, each grey after it moved up one. A reader who had learned "the teal line is Sales-led" was told something else by the same card a click later, and no value had changed.

## Decision

- **Colour by name.** `Engine::scene_keeping(intent, all, …)` lays `intent` out as `Engine::scene_aligned` does, with `all`, the card drawn with every series. Each series left takes the colour it has on `all`, on its marks, its legend entry, its end label and its tooltip. A bar-line's line, which `all` lists as no series, comes after the series as it does there.
- **The named series hidden.** Where `all` highlights a series that the card hides, the series left keep the look they had beside it: the thin lines and small points of the rest of a spotlight, in their greys, and no title's highlight that `all` did not take. Where `all`'s call names one but a focus has replaced it, as a month focused on a multi-line card, `all` draws no spotlight and neither do the series left; room and targets are still set as beside the named series.
- **What `all` is.** The pane gives the card as it would draw with nothing hidden (`State::whole`): the same drill and sort, and the focus where the card as drawn takes it. A card that hides the focused value takes no focus ([ADR-070](ADR-070-pane-polish-and-focus-on-click.md)) and is laid out against its call's own card. A focus still moves nothing on a card that hides a series ([ADR-078](ADR-078-a-focus-moves-nothing.md)).
- **Both ways a card is laid out.** A click lays the card out against `all` in its slot (`EnginePainter::lay_card_keeping`). When the pane lays every card out again, as at a new size, each card that hides series is laid out once more in the place its row gave it, the same way.
- **A card that kept its picture.** A card that refuses a focus keeps its picture while the state holds the focus ([ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md)). When the pane lays every card out again, the card with every series is focused as each card is shown and not as the state asks (`State::whole_as`), so that card keeps its picture's colours too.
- **No colours from a card that would be refused.** Where the engine would refuse `all`, as a focus on five stacked series is refused when only four can be told apart beside it, the card is laid out as before this record, by the series left.

## Consequences

- A card with nothing hidden, and every card outside the pane, is laid out exactly as before: `Engine::scene_aligned` and `EnginePainter::lay_card` take no `all`.
- Hiding a series still changes what the card has room for: the legend loses an entry and a scale may change. Only colour and the spotlight's look are kept.
- A hidden series leaves the legend, as before, and `r` brings it back.
- When the pane lays every card out again, a card that hides series is laid out twice, once among its row and once against the card with them all.
- Tests: `crates/tiles-cli/src/pane/tests/hidden_colours.rs` (each form whose legend hides a series, with a series named and with none, wide and narrow, after a click and after the pane is laid out again; the first series hidden; the named series hidden; a focus on a value the card shows and on one it hides; a focused month with the named series hidden; a focus moving nothing; a card that kept its picture, with an older focus and with none; a focus the card with every series refuses) `the_card_with_every_series_is_what_a_card_hiding_some_would_draw` in `crates/tiles-cli/src/pane/state.rs`; the five `k6_a_card_…` rules in `crates/tiles-engine/tests/rules.rs` (each colour kept on every form, a card laid out against itself, a title's highlight, a refused card with every series, the targets a bump's or a slope's series left keep beside the named series hidden); and the golden `multi-line-named-hidden`.
