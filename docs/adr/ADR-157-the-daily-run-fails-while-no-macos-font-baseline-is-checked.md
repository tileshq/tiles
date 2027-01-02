# ADR-157: The daily run fails while no macOS font baseline is checked

- Status: Accepted; amends [ADR-050](ADR-050-macos-system-fonts-behind-inter.md)'s "Neither CI runner does, so a change to how they draw is seen on that Mac, not in CI"; amended by [ADR-260](ADR-260-the-macos-font-baselines-are-drawn-on-the-ci-runner.md): the baselines and `fonts.txt` are the macOS CI runner's, so the daily run compares them, and the macOS job keeps the runner's redrawn set as an artifact
- Date: 2026-12-14
- Decision: A Mac whose system fonts differ from `worst-case-macos/fonts.txt` prints a `SKIPPED` line naming the fonts that differ, past the test harness's capture and in the GitHub Actions job summary, and CI's scheduled daily run fails on it; pull requests, pushes and local runs still pass with the line

## Context

[ADR-050](ADR-050-macos-system-fonts-behind-inter.md) checks the worst cases holding a character Inter lacks against `worst-case-macos/` only on a Mac whose fonts match `fonts.txt`; any other machine prints a note on stderr and passes. A passing test's output is never shown, so the macOS CI job passed in the scheduled run of 2026-12-13 most likely because the runner's fonts differ from the record, and a stale macOS baseline left by #63 went unnoticed until a run on a Mac found it.

## Decision

- **The skip is shown.** When `worst_cases_beyond_inter_match_their_macos_baselines` (`crates/tiles-engine/tests/golden.rs`) checks nothing because the Mac's fonts differ from the record, it writes one `SKIPPED` line, listing each font line only the record or only the machine has, straight to the process's stderr and appended to `GITHUB_STEP_SUMMARY`. A machine with none of the system fonts, Linux among them, only prints its note, as before.
- **The daily run fails.** When the workflow event (`GITHUB_EVENT_NAME`) is `schedule`, the same skip fails the test with that note. A red daily run sends a failure notice and blocks no merge.
- **Everything else passes.** Pull requests, pushes and runs outside CI pass with the line, so no merge and no local run is blocked by fonts no one pinned.

## Consequences

- The daily run stays red until the macOS runner image has baselines of its own: a `fonts.txt` and `worst-case-macos/` images recorded on that image. That follow-up is how the daily run goes green.
- While the daily run is red, the macOS test job's later steps are skipped on it: the second test pass, the Keychain refusals and both installer checks, and any workspace test binary after tiles-engine's `golden`. A runner image change that breaks one of them is not seen on the daily run; pull requests and pushes still run them all.
- Tests: in `crates/tiles-engine/tests/golden.rs`, `macos_baselines_skipped_for_differing_fonts_say_so_where_a_run_shows_it`, `macos_baselines_skipped_for_differing_fonts_fail_the_daily_run` and `macos_baselines_go_quietly_unchecked_where_there_are_no_system_fonts`.
