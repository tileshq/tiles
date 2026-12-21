# Tiles v0.3.2 final pass — VM1 (CI mirror on macOS)

- Repository: https://github.com/tileshq/tiles
- Commit: `da325a47adc7f8e7a4b8098e700043957025aa1f` (main, tag candidate)
- HEAD verified: `da325a47adc7f8e7a4b8098e700043957025aa1f`
- Branch: `scratch/grok-mac-v032-final-vm1`
- Host: macOS, arm64
- HOME: `/Users/lume`
- Toolchain: rustc 1.99.1
- Started: 2026-12-21T19:51:43Z
- Finished: 2026-12-21T20:13:00Z
- Overall: **PASS**

Kitty (NSGL), sign-in, secrets, paid API keys, deploy, and PRs were skipped.

Keychain step used the same command as the earlier VM1 gate run: `TILES_KEYCHAIN_TEST=on-a-throwaway-runner` with `CI=true`, `GITHUB_ACTIONS=true`, `RUNNER_ENVIRONMENT=github-hosted`, then `cargo test --workspace --locked --test keychain -- --ignored --nocapture` and `grep -q "test result: ok. 1 passed"`.

## Steps

| Step | Command | Result | Exit code | Note |
| --- | --- | --- | --- | --- |
| 1 | `cargo fmt --check` | PASS | 0 | rustfmt reported no diffs |
| 2 | `cargo clippy --workspace --all-targets -- -D warnings` | PASS | 0 | warnings denied; finished clean |
| 3 | `cargo clippy --workspace --all-targets --features tiles-cli/compose,tiles-engine/compose -- -D warnings` | PASS | 0 | compose-feature clippy finished clean |
| 4 | `cargo test --workspace` | PASS | 0 | all workspace tests passed |
| 5 | `cargo test -p tiles-cli -p tiles-engine -p tiles-mcp -p tiles-term --features tiles-cli/compose,tiles-engine/compose` | PASS | 0 | compose test set passed |
| 6 | CI keychain: `TILES_KEYCHAIN_TEST=on-a-throwaway-runner cargo test --workspace --locked --test keychain -- --ignored --nocapture` plus CI grep | PASS | 0 | `a_login_the_keychain_refuses_installs_to_ask` ran and passed (`1 passed`) |
| 7 | `scripts/test_install.sh` | PASS | 0 | installer tests passed without `NO_COLOR` |
| 8 | `NO_COLOR=1 scripts/test_install.sh` | PASS | 0 | installer tests passed with `NO_COLOR=1` |
| 9 | `scripts/test_package.sh` | PASS | 0 | package tests passed; bottle codename `big_sur` |

Logs and exit codes: `trials/grok-mac-v032-final-vm1/logs/`.
