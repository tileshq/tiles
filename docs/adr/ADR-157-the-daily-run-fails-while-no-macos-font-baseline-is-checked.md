# ADR-157: The daily run fails while no macOS font baseline is checked

- Status: Accepted; amends [ADR-050](ADR-050-macos-system-fonts-behind-inter.md)'s "Neither CI runner does, so a change to how they draw is seen on that Mac, not in CI"
- Date: 2026-12-14
- Decision: A Mac whose system fonts differ from `worst-case-macos/fonts.txt`, or that has none of them, writes its skip note, naming the fonts that differ, to the GitHub Actions job summary, and CI's scheduled daily run fails on it; pull requests, pushes and local runs still pass with the note

## Context

[ADR-050](ADR-050-macos-system-fonts-behind-inter.md) checks the worst cases holding a character Inter lacks against `worst-case-macos/` only on a Mac whose fonts match `fonts.txt`; any other machine prints a note on stderr and passes. A passing test's output is never shown, so the macOS CI job passed in the scheduled run of 2026-12-13 most likely because the runner's fonts differ from the record, and a stale macOS baseline left by #63 went unnoticed until a run on a Mac found it.

## Decision

- **The skip is named in the job summary.** When `worst_cases_beyond_inter_match_their_macos_baselines` (`crates/tiles-engine/tests/golden.rs`) checks nothing on a Mac, it appends its note to `GITHUB_STEP_SUMMARY` under "macOS font baselines not checked", listing each font line only the record or only the machine has. Off macOS it only prints the note, as before.
- **The daily run fails.** When the workflow event (`GITHUB_EVENT_NAME`) is `schedule`, the same skip fails the test with that note. A red daily run sends a failure notice and blocks no merge.
- **Everything else passes.** Pull requests, pushes and runs outside CI pass with the note, so no merge and no local run is blocked by fonts no one pinned.

## Consequences

- The daily run stays red until the macOS runner image has baselines of its own: a `fonts.txt` and `worst-case-macos/` images recorded on that image. That follow-up is how the daily run goes green.
- While the daily run is red, the macOS test job's later steps are skipped on it: the second test pass, the Keychain refusals and both installer checks, and any workspace test binary after tiles-engine's `golden`. A runner image change that breaks one of them is not seen on the daily run; pull requests and pushes still run them all.
- Tests: in `crates/tiles-engine/tests/golden.rs`, `macos_baselines_left_unchecked_are_named_in_the_job_summary`, `macos_baselines_left_unchecked_fail_the_daily_run` and `macos_baselines_left_unchecked_pass_a_push_and_a_local_run`.
