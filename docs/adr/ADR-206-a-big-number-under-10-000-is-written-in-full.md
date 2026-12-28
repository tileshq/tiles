# ADR-206: A big number under 10,000 is written in full

- Status: Accepted; amends [ADR-016](ADR-016-card-width-and-rows.md)'s three significant figures for a headline and its change, for a big number under 10,000; the sign before a scorecard's change is amended by [ADR-228](ADR-228-a-scorecards-change-stands-behind-an-arrow-for-the-way-it-went.md), which writes an arrow in its place
- Date: 2026-12-25
- Decision: A big number whose headline rounds to under 10,000 is written in full with a thousands separator, and so are its change, its target and its tooltips; from 10,000 it keeps its compact step

## Context

ADR-016 writes a big number and its change to three significant figures on a K, M or B step. A scorecard of 1,284 active customers so read `1.28K`. A review of a live dashboard found it: the person had given the exact count, and the card gave back a rounded one. A count this small is read whole. The short form drops its last digit and saves nothing, since `1.28K` and `1,284` are both five characters.

The step exists for numbers too long to take in at a glance: 262,000 reads 262K and 4,820,000 reads 4.82M. Under 10,000 a number has at most four whole digits, and a title already writes it in full ("Active merchants passed 2,900").

## Decision

- **Under 10,000, in full.** A big number whose headline, the last row's value, rounds to under 10,000 is written with every whole digit and a thousands separator: 1,284, 9,999, −1,284. From 1,000 it has no decimals, so 1,284.56 reads 1,285. Under 1,000 nothing changes: 431, 12.3 and 0.042 keep their three significant figures.
- **From 10,000, as before.** 10,000 reads 10K, 23,600 reads 23.6K beside a change of +0.7K, and 999,600 reads 1M (ADR-016). 9,999.6 rounds to 10,000 and reads 10K, never 10,000. A half rounds two ways: in full it rounds to even, so 1,284.5 reads 1,284, while the 10,000 cut-off rounds away from zero, so 9,999.5 reads 10K.
- **The numbers beside it follow the headline.** Under a headline in full, the change, the target and every tooltip are in full too: `+53 (+4.3%)`, `−2,200`, `92% of the 1,400 target`. One of them that reaches 10,000 takes its own step, 12K or −2M, so no line grows long. The headline decides, not the largest row: rows that fell from 12,000 to 9,800 read 9,800.
- **Money and shares follow; times and sizes keep their steps.** $9,240 and €1,284 are in full. A time and a size are written on the step that reads best (ADR-164), which is no count's step: 1,284 ms reads 1.28 s and 1,840 bytes 1.84 KB.
- **Only the big number.** It holds lone and as a scorecard among other cards. The value over a bar-line's column (ADR-159), a flow's node, a heatmap's cell and a donut's total keep the headline format of ADR-016: each takes the short form only where the full number has no room.

## Consequences

- A scorecard of a count under 10,000 shows the count that was sent. The longest headline is no longer than before: `−$9,999` and `−$9.99K` are both seven characters, so the narrowest scorecard still holds it.
- A round number is longer than it was: 2,000 read 2K and now reads 2,000.
- A card whose rows cross 10,000 changes its form with them: 9,800 one month, 10.2K the next.
- Tests: `a_big_number_under_ten_thousand_is_written_in_full` in `crates/tiles-engine/src/format.rs`, rule T6's `t6_a_big_number_under_ten_thousand_is_written_in_full` in `crates/tiles-engine/tests/rules.rs` (lone and among others: headline, tooltip and change), and the golden `big-number-count` in each theme.
