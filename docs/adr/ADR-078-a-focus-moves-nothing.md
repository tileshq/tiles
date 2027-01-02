# ADR-078: A value focused on the pane changes a card's colours, weights and written values, and never its order, its room, its note or a mark's hover target

- Status: Accepted; amended by [ADR-257](ADR-257-a-bar-lines-line-writes-its-key-values-end-names-dodge-round-the-named-one-and-colour-roles-take-their-own-tokens.md)
- Date: 2026-11-30
- Decision: What the call named orders and spaces a card and what the user focused on the pane colours it: `Intent::lead` keeps the call's highlight and tone while a value is focused, so a focus moves no mark, row, axis label, note or target on any form, and a focused mark is painted above the rest without changing which mark a click picks
- Amends: [ADR-070](ADR-070-pane-polish-and-focus-on-click.md), whose focus replaced the card's highlight and so laid the card out again by the focused value

## Context

A click on the pane focuses its value (ADR-070) by making it the card's only highlight. The layouts use the highlight for more than colour: a dumbbell puts the rows it names first, as the gallery's does (ADR-015, card rule M10). In a check on macOS a clicked dumbbell row jumped to the top of its card, so a second click at the same place, which clears a focus, hit another row and focused that one instead.

Reading every form's layout for what else follows the highlight found the same fault in others:

- A 100% bar sorts its rows by the named series' share.
- A dumbbell writes its two period names over the first accented row with room for them, and draws a legend when no row has it. The choice follows the highlight and the claim's tone, and a legend moves every row down.
- A column chart of more than eight columns leaves room above its plot for the named values it writes.
- A slope chart's and a calendar heatmap's label room is measured at the named labels' heavier weight.
- A slope chart's end dots and a bump chart's points change size, and a line's named point gains a second, larger dot.
- A note stands beside the first named mark, so a focus took it along: on a dumbbell "Still 52 min" moved to a row that took 9, and where it fitted nowhere beside the focused mark the engine refused the card.
- A multi-line or bump chart's end name is set heavier when named, so the box a click on it hides its series by grew and shrank with the focus.
- A line, slope, bump or scatter chart stacks its named marks last. Of two marks the same size at one place the first in the stack takes the click, so the stacking decides which row a click picks.

No form leaves a row out by the highlight. The other forms take only colour, weight and which values are written from it.

## Decision

**The line.** What the call named orders and spaces the card. What the user focused colours it. `Intent` keeps both: while a value is focused, `highlight` and the claim's tone hold the focus, as before, and the new `Intent::lead` holds the call's highlight and tone. `lead` is `None` on every parsed intent, no key of a call sets it, and only the pane's `board::apply` fills it. A layout asks `leads` for order, stacking, room, target size and the note, and `is_highlight` for colour and weight. With nothing focused the two answer the same, so every card outside the pane draws as it did.

The line runs through the intent rather than through the engine's options because the pane plans, lays out, hides series, sorts and drills through intents alone: one value carries the call's highlight through all of them, a hidden series still leaves the lead, and nothing in the chart tool changes. The other choice, to leave `highlight` as the call's and give the layouts a focus to colour by, would touch every colour rule in every form to protect the few places that order or measure.

**Targets.** A focused card's hover and click targets are the unfocused card's, in the same places, sizes and order. A focused slope or bump line is drawn firm with the larger points of a named one, and the line the call named with the smaller points of the rest, while `Item::reach` keeps each point's target the size the call gave it. A point that a focus on a line enlarges gains no target, and a point the call named keeps its larger target while another value is focused. A legend entry's click box is measured at the heavier weight whatever weight it is drawn in, so it is the same focused or not.

**Paint.** A mark a focus names is still painted above the others. `Item::lifted` paints it there without moving it in the list that decides a click, and the focus ring is painted above it. A scatter point's name is lifted with it. A focused period's points on a line are lifted too, so a note's knockout never cuts one. A call's own card lifts nothing.

**Room.** A focused value is written where the form writes a named one. The label room stays the call's: a focused slope or heatmap label takes the heavier weight where that room holds it and keeps its own weight, in the focused colour, where it does not. A focused value on a long column chart stands in the gap already under the header. A dumbbell's period names stay over the row they stood over. A bar-line ([ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md)) places its column and line values clear of the line at the width the call drew it, and writes first the line values of the periods the call named, so a focus that names the line, takes the accent off it or names a period moves no value. A donut ([ADR-172](ADR-172-a-donut-draws-two-to-five-parts-round-their-total.md)) already measures every name at the named weight, so a focus only recolours it. A table ([ADR-168](ADR-168-a-table-shows-a-dozen-rows-sorted-by-the-measure-its-title-names.md)) puts first the rows the call named, so a focused row keeps its place and takes only the colour and weight. A scatter's quarter names ([ADR-177](ADR-177-a-scatter-takes-a-size-and-named-quadrants.md)) give way to the points the call named and their labels, focused or not, and a label only a focus writes is left out where it would cross a name that stands.

Where the call sent no highlight and the title names a grouped bar's or bar-line's series or line ([ADR-156](ADR-156-the-mark-the-title-names-takes-the-accent.md)), that series or line is what the call named, focused or not.

**The note.** A note stays beside the mark the call named, the first one where the call named several, in its own type and colour. Its text, its line breaks, its place and whether it fits are the call's own card's: a focused card takes the note's items from that card, laid out once more with nothing focused, because a focus changes the marks and texts a note's place is chosen clear of. A focused value nearer to the note than a note may sit to any text (M9) is left out; the mark and its tooltip still show it. A sort moves the marks, so after one the note stands beside the first named mark in the sorted order, focused or not.

`board::highlighted` says what a focus does to the highlight and the tone, and leaves the note as it was. It is unchanged: the lead is kept where `board::apply` calls it. Were it to drop the note while another mark is focused, the anchor above would still hold: a note would then be left only where the focus is the one value the call named.

## Consequences

- Where a click focuses a value, a click at the same pixel clears it, whichever card it is on. A click selects only through a text cell in `series` or `x`, so a scatter point, a histogram bin, a scorecard and a column whose x is a number focus nothing. A form can refuse a focus, such as a bar of five stacks with three greys for the other four; that card keeps its picture and the status line says so.
- Of two marks at one place, the one a focus from another card names is painted on top, and a click there still picks the first in the call's stacking, so it focuses that one instead of clearing.
- A card whose call names a row still leads with it, in grey, while another row is focused.
- A form added later fails the tests below where a focus changes a mark's target, the place of an axis label, a legend text, an end name or the note, or the plot's or card's size. A value label that only a focus writes is held to the card and clear of the note, and to no place.
- Intent v1 is unchanged: `lead` is no key of it.
- A focused card with a note is laid out twice, once a focus.
- Tests: `a_focus_moves_no_mark_on_any_form`, `a_focus_moves_no_note_on_any_form`, `a_focus_moves_no_mark_on_a_sorted_card`, `a_second_click_at_the_same_pixel_clears_the_focus_on_every_card` and `a_focus_on_a_row_the_card_leaves_out_moves_nothing` in `crates/tiles-cli/src/pane/state.rs`; `a_second_click_without_moving_clears_the_focus_on_a_dumbbell_and_a_100_bar` through a pseudo-terminal in `crates/tiles-cli/tests/pane.rs`; `m9_a_focus_leaves_the_note_by_the_mark_the_call_names`, `m9_a_focused_columns_value_is_left_out_where_it_would_meet_the_note`, `m9_a_focused_point_by_the_note_is_drawn_whole`, `m10_a_focus_leaves_the_row_the_call_names_first`, `m12_a_focused_series_leaves_the_shares_in_the_calls_order`, `a_focus_keeps_the_size_of_a_target_larger_than_the_least`, `a_focused_line_is_painted_over_the_lines_that_cross_it`, `a_focus_ring_is_painted_over_a_neighbouring_focused_dot`, `a_focused_periods_dot_is_painted_over_a_later_lines_dot`, `the_hover_wash_stays_under_the_ring_on_a_focused_dot`, `m8_a_focused_line_takes_the_large_points_and_every_target_stays`, `a_focused_point_is_painted_over_its_neighbours_and_keeps_its_click` and `a_focus_leaves_the_quarter_names_the_call_drew` in `crates/tiles-engine/tests/rules.rs`; `a_dots_reach_is_its_target_and_the_drawn_radius_is_no_reach` in `crates/tiles-engine/src/hit.rs`; `a_focused_value_moves_no_target_of_a_mutated_card` in `crates/tiles-engine/tests/property.rs`.
- Related: [ADR-003](ADR-003-chart-intent.md), [ADR-015](ADR-015-parity-round-2.md), [ADR-065](ADR-065-pane-ships-with-fetched-rows-and-one-interaction-state.md).
