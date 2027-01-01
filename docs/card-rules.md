# Card rules

Every card Tiles draws meets these rules, whatever theme it is drawn in. Each row gives the rule's id, the rule in one line and the test that enforces it. The sizes and colours that realise a rule are the design tokens' (`crates/tiles-engine/assets/plain/tokens.json` in a build from source, the design pack's in an official build; ADR-036, ADR-037), so this page carries no values.

A rule test reads its values from the tokens and fails with the rule's id. `crates/tiles-engine/tests/themes.rs` checks every theme's colours: each categorical colour and each text colour meets a contrast floor on the card, every two categorical colours stay apart for readers with deuteranopia or protanopia, no category is red, orange or magenta, no category but the slots a theme lists as `near_context` in its tokens sits near a context grey, no series takes a text or axis colour, a value written in a series colour reads as text does but in the slots listed beside the check, and the house series after the accent keep to a band of hues, the line apart from its columns by hue and on Obsidian and light from the accent by lightness (ADR-163). `scripts/check-docs.py` fails CI when a row names no test or a test that does not exist, when a row carries a value, and, while `docs/playbook.md` is present, when the two pages list different rule ids.

## Card

| # | Rule | Checked by |
|---|---|---|
| C1 | The card has round corners | test `crates/tiles-engine/tests/golden.rs` |
| C2 | Content sits inside even padding | test `crates/tiles-engine/tests/golden.rs` |
| C3 | A hairline border draws the card's edge | test `crates/tiles-engine/tests/golden.rs` |
| C4 | A shadow lifts the card | test `crates/tiles-engine/tests/golden.rs` |
| C5 | Margins leave room for the shadow, which fades out inside the tile wherever it would reach past them, so no picture ends on a cut shadow; the tile snaps to whole terminal cells | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/tests/golden.rs` |
| C6 | The card has a solid background | test `crates/tiles-engine/tests/golden.rs` |

## Type

| # | Rule | Checked by |
|---|---|---|
| T1 | Inter, bundled in the binary, for every character it has; on macOS PingFang SC, Geeza Pro, Apple Color Emoji and Apple SD Gothic Neo for the rest, and no other system font (ADR-050) | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/src/text.rs` |
| T2 | The title states the finding, wrapped into balanced lines | test `crates/tiles-engine/tests/rules.rs` |
| T3 | The subtitle says what is measured, and defaults to "y by x" | test `crates/tiles-engine/tests/rules.rs` |
| T4 | Labels are small and quiet; values are small and firm | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/tests/golden.rs` |
| T5 | The chart starts a fixed distance below the text | test `crates/tiles-engine/tests/golden.rs` |
| T6 | Numbers are easy to read and compare: thousands separators, tabular figures, no value far below the chart's compact step reads as zero (ADR-049), and a big number under 10,000 is written in full, with its change, its target and its tooltips (ADR-206) | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/src/format.rs` |
| T7 | Numbers carry what the measure counts, the intent's unit on every value, tick and tooltip | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/src/format.rs` |
| T8 | Monthly periods read as time, thinned to an even calendar step on a point-based axis that keeps the most months the title or highlighted points name, a highlighted month before a title month and the earlier on a tie; a named month off that step is left off the axis, where a highlighted point keeps its own label | test `crates/tiles-engine/tests/rules.rs` |
| T9 | A value axis along the bottom carries the intent's axis title under its ticks, and a form without one refuses it (ADR-066) | test `crates/tiles-engine/tests/rules.rs` |
| T10 | The dashboard heading and every card title are set in the bundled static Inter Medium, the heading one step above the titles and both tracked a hair tight; values are set in Medium too (ADR-117), except that a heading ADR-138 shortens to keep a dashboard within 99 rows may be drawn as small as three fifths of its size, which can sit below the card titles | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/tests/golden.rs` |

## Colour

| # | Rule | Checked by |
|---|---|---|
| K1 | The accent goes only on what the title names; every other mark is grey, and the lines beside a named line take ordered greys so each can be told apart; a grouped-bar or bar-line card sent with no highlight takes the line its title names, else the one series its title names (ADR-156). A highlight the title does not name is dropped, and the card draws as an overview (ADR-003, amended 2026-12-21) | test `crates/tiles-engine/tests/rules.rs` |
| K2 | A bad finding colours its highlighted mark red instead of the accent, chosen by the intent's tone, and red means nothing else | test `crates/tiles-engine/tests/rules.rs` |
| K3 | A single-series chart with no highlight uses the accent on every mark; a waterfall's falls take a lighter tint of it that can still be seen on the card, and its first row before a closing total is written unsigned in the total's muted colour (ADR-175) | test `crates/tiles-engine/tests/rules.rs` |
| K4 | Value labels take their mark's emphasis | test `crates/tiles-engine/tests/rules.rs` |
| K5 | Gridlines are faint and horizontal only; no axis lines, no ticks | test `crates/tiles-engine/tests/rules.rs` |
| K6 | Categories follow one fixed order; on the model's route, more series than a form tells apart keep every series named by the highlight or the title and the largest of the rest, refused where the named alone do not fit with a fix to name fewer in the title, stacked bars summing the rest as Other, drawn last, a series named Other or Others in any case joining it, and grouped bars and lines leaving the rest out, never reordering the periods, with a note, and a refusal's fix on grouped bars and lines leaving the rest out rather than grouping it as Other (ADR-171) | test `crates/tiles-engine/tests/rules.rs` |

## Marks

| # | Rule | Checked by |
|---|---|---|
| M1 | Bars carry their values, so a bar chart has no y axis | test `crates/tiles-engine/tests/rules.rs` |
| M2 | Bars start at zero and have softened ends | test `crates/tiles-engine/tests/rules.rs` |
| M3 | No axis title repeats a field name, and x labels stay flat | test `crates/tiles-engine/tests/golden.rs` |
| M4 | Lines are firm with points; areas are light and start at zero; a step line holds each value level until the next and marks only the periods the title names (ADR-165); a line card's value axis is rounded to the ticks it draws, so its lowest and highest tick stand at or beyond the data (no line runs past the top or bottom gridline) | test `crates/tiles-engine/tests/rules.rs` |
| M5 | The plot has no frame | test `crates/tiles-engine/tests/golden.rs` |
| M6 | Hairlines and edges are crisp at every scale | test `crates/tiles-engine/tests/crisp.rs` |
| M7 | A long run of columns gets a light axis, and only the named values are written | test `crates/tiles-engine/tests/rules.rs` |
| M8 | Several lines are named at their ends, with a legend only when the names cannot fit, and a series focused on the pane moves none of them (ADR-078) | test `crates/tiles-engine/tests/rules.rs` |
| M9 | A note sits beside the mark it is about, clear of every other text and line, or is refused, and a value focused on the pane leaves it there (ADR-078) | test `crates/tiles-engine/tests/rules.rs` |
| M10 | The exception the title names leads, and a value focused on the pane moves no row (ADR-078); a dot plot sets its dots from zero | test `crates/tiles-engine/tests/rules.rs` |
| M11 | A bullet grades its target | test `crates/tiles-engine/tests/rules.rs` |
| M12 | Shares stack across one full bar, a share that only rounds to 0 or 100 reads `<1` or `>99` (ADR-051), and a series focused on the pane leaves the rows in order (ADR-078) | test `crates/tiles-engine/tests/rules.rs` |
| M13 | A lollipop marks the average the intent sends, or the rows' mean when it has two or more rows, and no value label crosses it (ADR-051) | test `crates/tiles-engine/tests/rules.rs` |
| M14 | A histogram counts every value in touching bins, and a threshold falls on a bin edge so the share past it is exact, or is refused (ADR-066) | test `crates/tiles-engine/tests/rules.rs` |
| M15 | A box plot draws each group's quartiles and median on one scale, whiskers to the furthest values within Tukey's fences, and a dot for each value past them | test `crates/tiles-engine/tests/rules.rs` |
| M16 | Range bands nest the inner band and the middle dot inside the outer band, one row per category with its bounds in order; a band line nests its line inside its darker inner band inside its lighter outer band at every period, from bounds sent in order or computed from one row per value as a box plot's quartiles are, and names the line and bands at their right ends clear of each other on a narrow card, and rounds its value axis to the ticks it draws, so its lowest and highest tick stand at or beyond its bands (ADR-165) | test `crates/tiles-engine/tests/rules.rs` |
| M17 | A funnel keeps its steps in the order sent, each over a ghost of the step before and written with its share of it | test `crates/tiles-engine/tests/rules.rs` |
| M18 | A bump chart ranks each period largest first, the named line firm and the rest in ordered greys, and names the lines still ranked in the last period beside their lanes at the right edge | test `crates/tiles-engine/tests/rules.rs` |
| M19 | Diverging bars meet at a zero rule, largest first, each value signed and written past its bar's end | test `crates/tiles-engine/tests/rules.rs` |
| M20 | A heatmap never shades a larger value lighter, writes the named cells' values, and keys its shades from zero, or the lowest value when one is below zero, to the highest | test `crates/tiles-engine/tests/rules.rs` |
| M21 | Small multiples share one scale, a named panel per series, each over the others in faint grey | test `crates/tiles-engine/tests/rules.rs` |
| M22 | A bar-line chart draws wide paired columns carrying their values (full numbers where they fit, compact headline form otherwise, one precision per series, two figures where three do not fit all its values, or per-label with a left axis on a narrow card) with a line of a second measure in a series colour of its own, which no column shares (one series fewer than grouped columns) drawn across the same plot on a zero-anchored right-hand axis sharing the columns' horizontal gridlines, one line value per category, each point labelled on a card-coloured knockout patch clear of column values, other line values, dots, the line and both value axes, nearer its own point than any other unless named, a named value left out only beside another named or the last point, with horizontal gridlines breaking around every written value; every column value, line value and month label written with no left axis at ADR-159's floors, which a lone card holds in columns on every terminal's cell (ADR-159's amendment of 21 December), two column values side by side as far apart as two line values (ADR-159's amendment of 28 December), and below them column values, line values and labels left out by its stated fallback (ADR-159); when the title names the line, it takes the accent beside neutral columns (ADR-156) | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/tests/bar_line_sweep.rs` · test `crates/tiles-mcp/src/card/tests.rs` |
| M23 | A matrix writes every cell's value in ink, readable on every cell, when every value fits its cell, else the named cells' values over a key, in the headline's two figures where the full value does not fit (a named cell too small for those is ringed, and the key reads its shade); leaves a cell no row fills empty, without its track; rings the named cell, a highlight of a row then a column naming the one cell where they meet, in ink or red for a bad finding; never shades a larger value lighter; and its cells take what its tile is rounded up by, so its card ends its margin under its last row of cells at every cell height (ADR-166) | test `crates/tiles-engine/tests/rules.rs` |
| M24 | A table shows at most 12 rows and 6 columns, sorted by the measure the title is about, largest first, with the rows the title names leading; each of that measure's values carries a bar from one zero, every text is cut to its column and touches no other, every chip is plain whatever it says, and every trend line shares one scale, and a total row sits last under a rule with no bar, trend or chip (ADR-168) | test `crates/tiles-engine/tests/rules.rs` |
| M25 | A flow draws two to four stages in order, node bars and ribbons on one scale with the ribbons stacked within their nodes, every node written with its count and its share of the first stage beside its own bar and clear of every other label and bar at every card width, no label ever covering the named flow (labels never move to dodge it: a node whose label, level with its node, would cross a named flow, or would be pushed off its own bar, is left to the node's hover; where they miss their room, counts of a thousand and over in the headline's compact form while smaller ones stay full, then a stage's counts alone, and a line that still misses its room left to hover), and the named flow alone in the accent, drawn over the track-grey ribbons it crosses (ADR-169) | test `crates/tiles-engine/tests/rules.rs` |
| M26 | A target is a muted dashed rule at its value across the plot, broken around written values, with its label and value right of the plot; past it, a band line's outer band is marked, red only for a bad finding (ADR-165) | test `crates/tiles-engine/tests/rules.rs` |
| M27 | A timeline draws one bar per row in the order sent, from its start to its end on one axis, its length written past its end; a progress share fills a bar from its start over a track, and a dashed today rule named over the rows breaks round any length it would cross | test `crates/tiles-engine/tests/rules.rs` |
| M28 | A donut draws two to five parts round one ring, largest first and clockwise from twelve o'clock, each arc its share of the whole (a part above zero at least a sliver, a part of zero none), the named part in the accent or red for a bad finding and the rest in the ordered context greys, or the categorical order when none is named; it writes the total in the hole and lists each part beside the ring (under it on a narrow card) in the same order with its swatch, amount and share (`<1` or `>99` as M12 writes them); a sixth part is refused with the fix to group the rest as Other (ADR-172) | test `crates/tiles-engine/tests/rules.rs` |
| M29 | A scatter sized by a third measure draws each point's area in proportion to its size from zero, the largest at the top radius and none below a floor kept to see and hover; the points the title does not name are grey at part strength, drawn largest first so overlaps read and none hides a smaller one, under the named point in the accent or red; quadrants draw two dashed rules across the gridlines at the x and y values sent, on scales that reach them, and each quarter's name sits quietly in its quarter's top corner away from the upright rule, cut to its quarter, left out where the quarter has no room for it, and giving way to any point drawn over it, and to a named point's label it would cross; a named point's label stays inside the plot, cut where neither side holds it; its value axis is rounded to the ticks it draws, so no point stands above the top gridline or below the bottom one; and a one-line muted key under the x tick labels names the size column and the largest size, starting where the title starts and cut to the card's text width, alone or on a board (ADR-177) | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/tests/golden.rs` |

## Motion

| # | Rule | Checked by |
|---|---|---|
| N1 | The card enters once and settles; dashboard cards start one after another | test `crates/tiles-engine/tests/rules.rs` · test `crates/tiles-engine/src/motion.rs` · test `crates/tiles-term/src/compose/scene_tests.rs` |
| N2 | Reduce motion is gentler, not zero | test `crates/tiles-engine/src/motion.rs` · test `crates/tiles-cli/src/motion.rs` |
