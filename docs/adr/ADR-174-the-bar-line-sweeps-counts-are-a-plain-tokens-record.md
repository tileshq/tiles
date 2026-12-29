# ADR-174: The bar-line sweep's counts are a plain-tokens record, and a design pack build is held to its invariants

- Status: Accepted; amends the sweep test that [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md) holds its fallback to
- Date: 2026-12-22
- Decision: The M22 bar-line sweep holds every build to its hard invariants and its card count, and holds only a build from source to its written-value floors and residue ceilings, which were measured on the plain tokens

## Context

`tests/bar_line_sweep.rs` judges a sweep of generated bar-line cards under rule M22. It checks two kinds of thing:

- **Invariants**, which must be zero on every card: no written value overlaps another, the line crosses no written value, every line value has its knockout patch, the right-hand axis reads every point back, no gridline strikes a value, no column value overlaps, the left axis appears exactly when a column value is left out, and so on (thirteen of them), and no named value is left out unless beside another named or the last point.
- **Counts**, which guard against a silent regression: at least so many line and column values written, at most so many named values floating or left out and last values left out, and at most so many cards writing fewer line values, column values or category labels than under ADR-143 (the `SAMPLE_*` and `ALL_*` constants).

The counts were measured at the head on the plain tokens ([ADR-037](ADR-037-plain-theme-for-builds-from-source.md)). How many values fit beside a line depends on the size of its marks and the weight of its type, so a design pack whose marks or type differ from plain writes a few fewer values on a few more cards. Such a build failed M22 with every invariant at zero: no value overlapped, crossed or misread, yet the build fell short of counts that belong to another design. The golden tests already met the same split: `tests/golden.rs` compares a build from source with `tests/golden-plain/` and a pack build with `tests/golden/`, choosing by `tiles_engine::SEAL_SOURCE`.

## Decision

- Every build is held to the thirteen invariants, to no named value left out alone, and to the sweep's card and refusal counts.
- A build from source (`SEAL_SOURCE` is `assets`) is also held to the written-value floors and residue ceilings, exactly as before; their numbers do not change.
- A design pack build skips the floors and ceilings and prints one line saying they are a plain-tokens record.
- A design does not supply a measured record of its own. That would need a record file and a reader for it in the test; nothing yet asks for it, and the invariants already hold a pack build to every geometric rule.

## Consequences

- A design pack whose marks or type differ from plain passes M22 when its cards keep every invariant.
- A pack build can now write fewer line or column values in all, have more cards write fewer line values, column values or category labels than under ADR-143, and float more named values or leave out more named or last values, without a test failing: it skips every written-value floor and residue ceiling. Its cards are still checked for every overlap, crossing, knockout, read-back, tick, gridline and column fault, and its goldens still show what it draws.
- No engine behaviour, token or plain count changes.
- Related: [ADR-037](ADR-037-plain-theme-for-builds-from-source.md), [ADR-143](ADR-143-bar-line-draws-columns-and-a-line-on-scales-of-their-own.md), [ADR-159](ADR-159-a-bar-line-draws-its-line-over-its-columns-on-a-right-hand-axis-from-zero.md).
