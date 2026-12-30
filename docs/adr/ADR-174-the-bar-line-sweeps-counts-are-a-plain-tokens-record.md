# ADR-174: The bar-line sweep's counts are a plain-tokens record, and a design pack build is held to its invariants

- Status: Accepted; amends the sweep test that [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md) holds its fallback to; amended 28 December 2026 (below): a design pack build is also held to a coarse floor around the plain record
- Date: 2026-12-22
- Decision: The M22 bar-line sweep holds every build to its hard invariants and its card count, and holds only a build from source to its written-value floors and residue ceilings, which were measured on the plain tokens; a design pack build is held to a coarse margin around them instead

## Context

`tests/bar_line_sweep.rs` judges a sweep of generated bar-line cards under rule M22. It checks two kinds of thing:

- **Invariants**, which must be zero on every card: no written value overlaps another, the line crosses no written value, every line value has its knockout patch, the right-hand axis reads every point back, no gridline strikes a value, no column value overlaps, the left axis appears exactly when a column value is left out, and so on (thirteen of them), and no named value is left out unless beside another named or the last point.
- **Counts**, which guard against a silent regression: at least so many line and column values written, at most so many named values floating or left out and last values left out, and at most so many cards writing fewer line values, column values or category labels than under ADR-143 (the `SAMPLE_*` and `ALL_*` constants).

The counts were measured at the head on the plain tokens ([ADR-037](ADR-037-plain-theme-for-builds-from-source.md)). How many values fit beside a line depends on the size of its marks and the weight of its type, so a design pack whose marks or type differ from plain writes a few fewer values on a few more cards. Such a build failed M22 with every invariant at zero: no value overlapped, crossed or misread, yet the build fell short of counts that belong to another design. The golden tests already met the same split: `tests/golden.rs` compares a build from source with `tests/golden-plain/` and a pack build with `tests/golden/`, choosing by `tiles_engine::SEAL_SOURCE`.

## Decision

- Every build is held to the thirteen invariants, to no named value left out alone, and to the sweep's card and refusal counts.
- A build from source (`SEAL_SOURCE` is `assets`) is also held to the written-value floors and residue ceilings, exactly as before; their numbers do not change.
- A design pack build is not held to the exact floors and ceilings. Since 28 December it is held to a coarse floor around them instead (below), and prints one line saying the exact numbers are a plain-tokens record.
- A design does not supply a measured record of its own. That would need a record file and a reader for it in the test; nothing yet asks for it, and the invariants already hold a pack build to every geometric rule.

## Consequences

- A design pack whose marks or type differ from plain passes M22 when its cards keep every invariant.
- A pack build can write a few fewer line or column values, on a few more cards, and float or leave out more named and last values, without a test failing: the residue ceilings (named values floating, named values left out, last values left out) bind it not at all, and the written-value floors and the counts of cards writing fewer line values, column values or category labels bind it only within the margin below. Its cards are still checked for every overlap, crossing, knockout, read-back, tick, gridline and column fault, and its goldens still show what it draws.
- No engine behaviour, token or plain count changes.
- Related: [ADR-037](ADR-037-plain-theme-for-builds-from-source.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md).

## Amended 28 Dec 2026: a coarse floor for a design pack build

As first decided, M22 held a design pack build to no count at all. Planted in a public test pack (the plain tokens with larger dots and a thicker line), an engine fault that writes only the named line values dropped nine in ten line values (1,552 written in the sample, against 20,143 on the same pack without it) and wrote fewer line values on all 1,628 cards, and M22 still passed on that build, with only its skip line printed. Only another test file caught it, on its base fixture.

So, before it skips the exact floors and ceilings, the sweep now holds a design pack build to the plain record within a stated margin:

- at least nine tenths of the recorded line values and of the recorded column values are written (`PACK_WRITTEN_TENTHS`);
- the cards writing fewer line values, fewer column values or fewer category labels than under ADR-143 are each at most the recorded number plus one card in twenty of the sweep (`PACK_MORE_CARDS_PER`): 81 more in the 1,628-card sample and 570 more in the whole sweep.

The margin is a sanity floor, not a measurement. It is wide enough for a design whose marks or type differ from plain: in the public test packs, larger dots and a thicker line wrote 0.6 % fewer line values with 74, 58 and 407 cards writing fewer (against 69, 64 and 407), and larger dots alone wrote 3.4 % fewer with 93, 41 and 407; over the whole sweep they wrote 140,956 and 137,105 line values against 141,898, with at most 635 cards writing fewer line values against a bound of 1,056. It is narrow enough that a collapse fails, as the planted fault above now does. Whether the house design pack fits within it has not been measured here; a pack build that falls outside it fails M22 and needs either a fix or a record of its own. The residue ceilings stay a plain-tokens record and do not bind a pack build. A build from source is held to the exact record as before, and no number in it changes.
