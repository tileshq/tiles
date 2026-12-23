# CI checks-passed fixtures

GitHub API answers for `scripts/ci-checks-passed.py` (ADR-180), keyed by request path, trimmed to the fields the script reads: each job's name, status and conclusion. `CiChecksPassed` in `scripts/test_policy_scripts.py` replays them and refuses any call a file does not record.

| File | Case | Source |
|---|---|---|
| `cancelled-macos-lint-pr-125.json` | Attempt 1 of #125's run 51232940584: GitHub cancelled `lint (macOS)` before a runner took it, while `checks passed` read every needs result as passing and went green. The check fails | Recorded from this repository on 2026-12-23 |
| `all-passed-pr-114.json` | Attempt 1 of #114's run 51216953505: every job passed but `main gate`, skipped on a pull request. The check passes | Recorded from this repository on 2026-12-23 |

`passes` and `says` are the outcome and a piece of the output the test expects.
