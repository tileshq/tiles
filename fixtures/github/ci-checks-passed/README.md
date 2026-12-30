# CI checks-passed fixtures

GitHub API answers for `scripts/ci-checks-passed.py` (ADR-180), keyed by request path, trimmed to the fields the script reads: each job's name, status and conclusion, and in `refused-macos-carried-pr-434.json` also each job's labels, a macOS job's runner, steps and times, the run's event, head branch, head commit, workflow id, `created_at` and `run_started_at`, and the head commit's statuses (ADR-239, amended 2026-12-30). `CiChecksPassed` and `CiChecksPassedMacVerdict` in `scripts/test_policy_scripts.py` replay them and refuse any call a file does not record.

| File | Case | Source |
|---|---|---|
| `cancelled-macos-lint-pr-125.json` | Attempt 1 of #125's run 51232940584: GitHub cancelled `lint (macOS)` before a runner took it, while `checks passed` read every needs result as passing and went green. The check fails | Recorded from this repository on 2026-12-23 |
| `refused-macos-carried-pr-434.json` | Attempt 2 of #434's run 52446258119: GitHub refused `lint and test (macOS)` a runner in attempt 1, and attempt 2 re-ran only `lint (Linux)` and `checks passed`, so it lists the refused job again with attempt 2's `created_at` and attempt 1's `completed_at`. No status is set on the head. The check fails; the tests add a `mac-verdict` status, and stand-in answers for the open pull request and the branch's newest run, which were not recorded | Recorded from this repository on 2026-12-30 |
| `all-passed-pr-114.json` | Attempt 1 of #114's run 51216953505: every job passed but `main gate`, skipped on a pull request. The check passes | Recorded from this repository on 2026-12-23 |

`passes` and `says` are the outcome and a piece of the output the test expects.
