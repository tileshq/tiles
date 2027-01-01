# ADR-157: The daily run fails while no macOS font baseline is checked

- Status: Accepted; amends [ADR-050](ADR-050-macos-system-fonts-behind-inter.md)'s "Neither CI runner does, so a change to how they draw is seen on that Mac, not in CI"; amended 2026-12-28 (below): a Mac that loads none of the system fonts says SKIPPED and fails the daily run too, and the test that reads the run's event is tested
- Date: 2026-12-14
- Decision: A Mac whose system fonts differ from `worst-case-macos/fonts.txt` prints a `SKIPPED` line naming the fonts that differ, past the test harness's capture and in the GitHub Actions job summary, and CI's scheduled daily run fails on it; pull requests, pushes and local runs still pass with the line

## Context

[ADR-050](ADR-050-macos-system-fonts-behind-inter.md) checks the worst cases holding a character Inter lacks against `worst-case-macos/` only on a Mac whose fonts match `fonts.txt`; any other machine prints a note on stderr and passes. A passing test's output is never shown, so the macOS CI job passed in the scheduled run of 2026-12-13 most likely because the runner's fonts differ from the record, and a stale macOS baseline left by #63 went unnoticed until a run on a Mac found it.

## Decision

- **The skip is shown.** When `worst_cases_beyond_inter_match_their_macos_baselines` (`crates/tiles-engine/tests/golden.rs`) checks nothing because the Mac's fonts differ from the record, it writes one `SKIPPED` line, listing each font line only the record or only the machine has, straight to the process's stderr and appended to `GITHUB_STEP_SUMMARY`. A machine other than a Mac with none of the system fonts, Linux among them, only prints its note, as before; a Mac that loads none of them writes the `SKIPPED` line (amendment of 2026-12-28).
- **The daily run fails.** When the workflow event (`GITHUB_EVENT_NAME`) is `schedule`, the same skip fails the test with that note. A red daily run sends a failure notice and blocks no merge.
- **Everything else passes.** Pull requests, pushes and runs outside CI pass with the line, so no merge and no local run is blocked by fonts no one pinned.

## Amendment, 2026-12-28: a Mac with no system fonts is a skip, and the event read is tested

Two gaps let the daily run pass with no macOS baseline compared.

- **A Mac that loads none of the fonts says so.** This record let any machine with none of the system fonts pass quietly, Linux among them. On macOS, the engine loads only the fonts the font manager finds under their own names, so a Skia or macOS change that finds none of them gave a macOS job that compared nothing and passed, also on the daily run. Now only a machine other than a Mac passes quietly. A Mac that loads none writes the `SKIPPED` line, naming each font in `fonts.txt` as missing, and fails the daily run, also when `fonts.txt` is missing.
- **The event read is tested.** The test's own reading of `GITHUB_EVENT_NAME` and `GITHUB_STEP_SUMMARY`, and its failing on the daily run's error, had no test: swallowing the error, or reading another variable, turned the daily failure off with every test still passing. That reading is now one function that takes the environment as an argument, and a test drives it as the daily run and as a pull request's run.
- Tests: in `crates/tiles-engine/tests/golden.rs`, `a_mac_that_loads_no_system_fonts_fails_the_daily_run` and `macos_baselines_skipped_fail_the_test_on_the_daily_run_its_environment_names`.

## Consequences

- The daily run stays red until the macOS runner image has baselines of its own: a `fonts.txt` and `worst-case-macos/` images recorded on that image. That follow-up is how the daily run goes green.
- While the daily run is red, the macOS test job's later steps are skipped on it: the second test pass, the Keychain refusals and both installer checks, and any workspace test binary after tiles-engine's `golden`. A runner image change that breaks one of them is not seen on the daily run; pull requests and pushes still run them all.
- Tests: in `crates/tiles-engine/tests/golden.rs`, `macos_baselines_skipped_for_differing_fonts_say_so_where_a_run_shows_it`, `macos_baselines_skipped_for_differing_fonts_fail_the_daily_run` and `macos_baselines_go_quietly_unchecked_where_there_are_no_system_fonts`.
