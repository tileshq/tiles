# Tiles v0.3.2 release gate — VM1 (CI mirror on macOS)

- Repository: https://github.com/tileshq/tiles
- Gate commit: `8362d419604de514e265fa05eed4fce12cbcbbda`
- HEAD verified: `8362d419604de514e265fa05eed4fce12cbcbbda`
- Branch: `scratch/grok-mac-v032-gate-vm1`
- Host: macOS 26.6.2 (Darwin 25.6.0), arm64
- HOME: `/Users/lume`
- Toolchain: rustc 1.99.1 (from `rust-toolchain.toml`)
- Started: 2026-12-21T17:01:01Z
- Finished: 2026-12-21T17:18:36Z
- Overall: **PASS**

Kitty proofs, sign-in, secrets, paid API keys, deploy, and PRs were skipped as instructed.

Keychain step matched CI (`.github/workflows/ci.yml`): `TILES_KEYCHAIN_TEST=on-a-throwaway-runner` plus the GitHub-hosted runner variables the test requires (`CI=true`, `GITHUB_ACTIONS=true`, `RUNNER_ENVIRONMENT=github-hosted`), then `cargo test --workspace --locked --test keychain -- --ignored --nocapture` and `grep -q "test result: ok. 1 passed"`.

## Steps

| Step | Command | Result | Exit code | Note |
| --- | --- | --- | --- | --- |
| 1 | `cargo fmt --check` | PASS | 0 | rustfmt reported no diffs |
| 2 | `cargo clippy --workspace --all-targets -- -D warnings` | PASS | 0 | warnings denied; finished clean |
| 3 | `cargo clippy --workspace --all-targets --features tiles-cli/compose,tiles-engine/compose -- -D warnings` | PASS | 0 | compose-feature clippy finished clean |
| 4 | `cargo test --workspace` | PASS | 0 | all workspace tests passed; ignored keychain test left ignored |
| 5 | `cargo test -p tiles-cli -p tiles-engine -p tiles-mcp -p tiles-term --features tiles-cli/compose,tiles-engine/compose` | PASS | 0 | compose test set passed |
| 6 | CI keychain: `TILES_KEYCHAIN_TEST=on-a-throwaway-runner cargo test --workspace --locked --test keychain -- --ignored --nocapture` plus CI grep | PASS | 0 | `a_login_the_keychain_refuses_installs_to_ask` ran and passed (`1 passed`) |
| 7 | `scripts/test_install.sh` | PASS | 0 | installer tests passed without `NO_COLOR` |
| 8 | `NO_COLOR=1 scripts/test_install.sh` | PASS | 0 | installer tests passed with `NO_COLOR=1` |
| 9 | `scripts/test_package.sh` | PASS | 0 | package tests passed; bottle codename `big_sur` |

Logs: `trials/grok-mac-v032-gate-vm1/logs/`.
