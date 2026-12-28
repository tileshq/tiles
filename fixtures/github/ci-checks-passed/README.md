# CI checks-passed fixtures

GitHub API answers for `scripts/ci-checks-passed.py` (ADR-180), keyed by request path, trimmed to the fields the script reads: each job's name, status and conclusion. `CiChecksPassed` in `scripts/test_policy_scripts.py` replays them and refuses any call a file does not record.

| File | Case | Source |
|---|---|---|
| `cancelled-macos-lint-pr-125.json` | Attempt 1 of #125's run 51232940584: GitHub cancelled `lint (macOS)` before a runner took it, while `checks passed` read every needs result as passing and went green. The check fails | Recorded from this repository on 2026-12-23 |
| `all-passed-pr-114.json` | Attempt 1 of #114's run 51216953505: every job passed but `main gate`, skipped on a pull request. The check passes | Recorded from this repository on 2026-12-23 |
| `rerun-macos-attempt-4-pr-276.json` | Attempt 4 of #276's run 51832112711: GitHub cancelled `lint and test (macOS)` before a runner took it on attempts 1-3, and the rerun of attempt 4 got one and passed. Only attempt 4's list is recorded, so the step must ask for the attempt it runs in. The check passes | Recorded from this repository on 2026-12-28 |

`passes` and `says` are the outcome and a piece of the output the test expects.
