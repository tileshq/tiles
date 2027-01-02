# ADR-260: The macOS font baselines are drawn on the CI runner

- Status: Accepted; amends [ADR-157](ADR-157-the-daily-run-fails-while-no-macos-font-baseline-is-checked.md) (its follow-up is done: the daily run compares the baselines) and [ADR-050](ADR-050-macos-system-fonts-behind-inter.md)'s "Neither CI runner does, so a change to how they draw is seen on that Mac, not in CI"
- Date: 2027-01-02
- Decision: `worst-case-macos/fonts.txt` and its images record the fonts and drawings of the Apple-silicon runner `lint and test (macOS)` runs on, and that job redraws them after its tests and keeps the set as the `macos-baselines` artifact whenever it differs from the committed folder, so the set to commit always comes from the runner, never from a laptop

## Context

[ADR-157](ADR-157-the-daily-run-fails-while-no-macos-font-baseline-is-checked.md) fails the daily run while no macOS font baseline is compared, and says it stays red until the runner image has baselines of its own. Those baselines were drawn on one Intel Mac running macOS 13.7.8, whose PingFang SC, Geeza Pro, Apple Color Emoji and Apple SD Gothic Neo differ from the runner's. No macOS CI job ever compared them. The daily run failed on every day its macOS leg reached the test, as on 2027-01-01 on image `macos-15-arm64` 20261215.0602.1 (macOS 15.8.3). Every pull request passed with a `SKIPPED` line, so a change that moved a macOS drawing was seen only when someone ran the test on that Mac.

## Decision

- **The record is the runner's.** `fonts.txt` holds the runner's font digests, and the 39 images are the runner's drawings. Both come from the job's own artifact, not from a Mac at hand.
- **The job redraws them.** After `tests`, whether they passed or failed but not after a cancel, `lint and test (macOS)` runs `worst_cases_beyond_inter_match_their_macos_baselines` again in the same build with `TILES_BLESS=1`. When that changes a file in `worst-case-macos/`, the job summary names the files and the folder is kept as the `macos-baselines` artifact.
- **Two cases use it.** A pull request whose change moves a drawing beyond Inter fails the macOS leg at the comparison, and its artifact holds the new set to commit, with the before, after and difference pictures as for any golden. A new runner image whose fonts differ turns the daily run red by [ADR-157](ADR-157-the-daily-run-fails-while-no-macos-font-baseline-is-checked.md), and that run's artifact holds the set for the new image.

## Consequences

- Every macOS leg whose runner has these fonts compares the system-font goldens, pull requests included. A pull request that changes how a beyond-Inter worst case draws, and whose files reach macOS ([ADR-239](ADR-239-a-pull-requests-macos-leg-runs-on-intel-skips-what-macos-cannot-see-and-refusals-are-re-run.md)), fails until it commits the artifact's set. One whose files do not reach macOS skips the leg, and the daily run catches it.
- A Mac whose fonts differ, the Intel Mac that drew the old set among them, prints `SKIPPED` and passes. A `TILES_BLESS=1` run there would write its own `fonts.txt`, and every CI leg would then skip, so a Mac's local bless of `worst-case-macos/` is not committed.
- While GitHub rolls a new image out, a pull request's leg may land on the old image or the new one. On the one whose fonts differ it passes with `SKIPPED`, as before.
- The redraw costs a few seconds on every macOS leg, since the golden test is already built.
