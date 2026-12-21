# Tiles Grok Mac Trial Run 2

Results for the macOS trial at the requested commit, plus the `tiles-install-test-no-color` add-on. Proof is in the committed logs, stills, and this file.

No API keys, no harness sign-in, and no live harness sessions were used.

## Environment

| Item | Value |
| --- | --- |
| Commit SHA | `958ba53895b64ee988199588ac72e86923ac505c` |
| Branch | `scratch/grok-mac-trial-2` |
| Commit subject | `fix(cli): setup removes an old tiles server from OpenCode config (#133)` |
| macOS | 26.6.2 (25G83) |
| Chip | Apple M4 Pro (Virtual), `arm64` |
| RAM | 10 GB (`10737418240` bytes from `sysctl hw.memsize`) |
| Display | `system_profiler SPDisplaysDataType` returned empty output. Finder desktop bounds `0, 0, 1280, 800`. Fullscreen `screencapture` PNG is 1280×800. |
| Cargo / Rust build cache at start | **Cold.** `~/.cargo` held only `bin`, `env`, and `env.tcsh`. No `~/.cargo/registry`, no `~/.cargo/git`, no `target/`. |
| rustc | `rustc 1.99.1 (58cf8f9c3 2026-10-13)` |
| rust-toolchain.toml | channel `1.99.1`, components `rustfmt`, `clippy` |
| CI env mirrored | `CARGO_TERM_COLOR=always`, `CARGO_INCREMENTAL=0`. `NO_COLOR` unset for CI steps except the explicit `NO_COLOR=1` installer run. Agent shell `TERM=dumb`; GUI terminals kept the `TERM` they set. |
| Keychain test env | `CI=true`, `GITHUB_ACTIONS=true`, `RUNNER_ENVIRONMENT=github-hosted`, `TILES_KEYCHAIN_TEST=on-a-throwaway-runner` |

Raw capture: `logs/environment.txt`.

## Summary

| Step | Command | Exit | Start UTC | End UTC | Wall (s) | Test totals |
| --- | --- | --- | --- | --- | --- | --- |
| a | `rustup toolchain install` | 0 | 2026-12-21T12:24:32Z | 2026-12-21T12:24:33Z | 0.93 | n/a |
| b | `cargo fmt --all --check` | 0 | 2026-12-21T12:24:33Z | 2026-12-21T12:24:34Z | 1.677 | n/a |
| c | `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 | 2026-12-21T12:24:36Z | 2026-12-21T12:25:01Z | 24.367 | n/a |
| d | compose clippy | 0 | 2026-12-21T12:25:01Z | 2026-12-21T12:25:05Z | 4.729 | n/a |
| e | `cargo test --workspace --locked` | 0 | 2026-12-21T12:25:08Z | 2026-12-21T12:30:05Z | 296.737 | 1279 passed; 0 failed; 2 ignored; 0 filtered out (74 suites) |
| f | compose-feature tests | 0 | 2026-12-21T12:34:32Z | 2026-12-21T12:44:38Z | 606.136 | 1978 passed; 0 failed; 27 ignored; 0 filtered out (66 suites) |
| g | keychain ignored test | 0 | 2026-12-21T12:46:44Z | 2026-12-21T12:46:56Z | 11.364 | 1 passed; 0 failed; 0 ignored; 1 filtered out (1 suite) |
| h1 | `env -u NO_COLOR sh scripts/test_install.sh` | 0 | 2026-12-21T12:46:59Z | 2026-12-21T12:47:03Z | 3.467 | n/a |
| h2 | `NO_COLOR=1 sh scripts/test_install.sh` | 1 | 2026-12-21T12:47:03Z | 2026-12-21T12:47:04Z | 1.288 | n/a |
| i | `sh scripts/test_package.sh` | 0 | 2026-12-21T12:47:04Z | 2026-12-21T12:47:06Z | 2.346 | n/a |

Steps a–g, h1, and i exited 0. Step h2 exited 1.

### Step notes

- **a.** `rustup toolchain install` used the already installed `1.99.1` toolchain.
- **e.** Workspace tests: 1279 passed, 0 failed, 2 ignored.
- **f.** Compose-feature tests: 1978 passed, 0 failed, 27 ignored.
- **g.** Output includes `test result: ok. 1 passed`. Login keychain default and search list were unchanged before and after. See `logs/step-g-keychain.txt`.
- **h1.** With `NO_COLOR` unset, `scripts/test_install.sh` passed.
- **h2.** With `NO_COLOR=1`, the test failed at `FAIL: no check mark in a terminal`. `scripts/install.sh` prints check marks only when stdout is a terminal and `NO_COLOR` is unset (`[ -z "${NO_COLOR+set}" ]`). The inner `NO_COLOR=1` case of the test is meant to strip marks, but the earlier TTY case still requires a check mark, so a parent environment with `NO_COLOR=1` fails the suite. Full output is in `logs/step-h-nocolor-1.log`.
- **i.** `sh scripts/test_package.sh` passed. `GITHUB_ACTIONS` was unset, so the CI-only Homebrew pour block was skipped, matching Run 1 on this VM.

## Harnesses

Installed on `PATH` with no sign-in and no sessions:

| Binary | Path | Version |
| --- | --- | --- |
| `claude` | `/opt/homebrew/bin/claude` | 2.1.353 |
| `opencode` | `/opt/homebrew/bin/opencode` | 1.19.6 |
| `codex` | `/opt/homebrew/bin/codex` | 0.179.0 |
| `pi` | `/opt/homebrew/bin/pi` | 1.10.0 |

`npm i -g @anthropic-ai/claude-code opencode-ai @openai/codex`. The Tiles README at this commit names Pi and gives no install command. Pi was installed with `npm i -g --ignore-scripts @earendil-works/pi-coding-agent`, the package the Tiles docs name.

## Published release

`brew install tileshq/tap/tiles` poured `tiles 0.3.1 (intent schema 1)` to `/opt/homebrew/bin/tiles`.

Casks installed: Ghostty 1.4.0, iTerm2 3.7.10, kitty 0.51.1. Terminal.app is built in.

### `tiles check` with published 0.3.1

| Terminal | Exit | Harness drawing lines | Other fails | Still |
| --- | --- | --- | --- | --- |
| Terminal.app | 1 | fail: text only, no card | `fail terminal` / `fail graphics` (text route); `fail codex version` 0.179.0 vs proved 0.174.0 | `stills/release-terminal-tiles-check.png` |
| Ghostty | 1 | pass pi, opencode, claude, codex | `fail codex version` 0.179.0 vs proved 0.174.0 | `stills/release-ghostty-tiles-check.png` |
| iTerm2 | 1 | pass pi, opencode, claude, codex | `fail codex version` 0.179.0 vs proved 0.174.0 | `stills/release-iterm-tiles-check.png` |
| kitty | n/a | n/a | Window did not open: `NSGL: Failed to find a suitable pixel format` | none |

This `tiles check` prints one line per harness rather than a single `harnesses:` line. Ghostty and iTerm2 passed every harness drawing line. The remaining fail on those terminals is Codex 0.179.0, which is newer than the proved 0.174.0. Terminal.app is the text route, so cards do not draw inline there.

Full output: `logs/release-*-tiles-check.txt`, `logs/kitty-nsgl.txt`.

## Build from `958ba53`

`TILES_VERSION=0.3.1 cargo build --release --locked -p tiles-cli` exited 0 in 25.836s. `./target/release/tiles --version` printed `tiles 0.3.1 (intent schema 1)`.

### `tiles check` with the built binary

| Terminal | Exit | Notes | Still |
| --- | --- | --- | --- |
| Terminal.app | 1 | Same text-route fails as the release; theme `dark` (source build); Claude Code proved-on line says 2.1.347 | `stills/built-terminal-tiles-check.png` |
| Ghostty | 1 | Harness drawing lines pass; `fail codex version`; theme `dark`; Claude proved-on 2.1.347 | `stills/built-ghostty-tiles-check.png` |
| iTerm2 | 1 | Harness drawing lines pass; `fail codex version`; theme `dark`; Claude proved-on 2.1.347 | `stills/built-iterm-tiles-check.png` |
| kitty | n/a | Same NSGL failure; skipped | none |

Release vs built differences on this VM: published 0.3.1 reports theme `obsidian` and Claude Code proved on `2.1.346`; the source build reports theme `dark` and Claude Code proved on `2.1.347`. Both fail Codex 0.179.0 against proved 0.174.0.

Full output: `logs/built-*-tiles-check.txt`.

## `tiles setup --dry-run --verbose`

Run with published `/opt/homebrew/bin/tiles`. No stills. All three working terminals exited 0 and printed `Dry run: nothing changed.` No authentication or key prompt appeared. Dry-run files were not written.

| Terminal | Exit | Terminal line | Log |
| --- | --- | --- | --- |
| Terminal.app | 0 | `apple-terminal: nothing to set up`; pictures will not draw inline | `logs/setup-terminal-dry-run.txt` |
| Ghostty | 0 | `ghostty: nothing to set up` | `logs/setup-ghostty-dry-run.txt` |
| iTerm2 | 0 | `iterm2: nothing to set up` | `logs/setup-iterm-dry-run.txt` |
| kitty | n/a | skipped after NSGL failure | `logs/setup-kitty-dry-run.txt` |

Each dry run listed Pi, OpenCode, Claude Code, Codex, and zsh as `(would configure)` / `(would wire zsh: ...)`.

## Add-on: `tiles-install-test-no-color`

`git fetch origin tiles-install-test-no-color` failed: `couldn't find remote ref tiles-install-test-no-color`. GitHub returned 404 for that branch. The branch is **not on GitHub yet**. FM's local commit was noted as `69188902`; there is no pushed head SHA. The add-on tests were not run. See `logs/addon-tiles-install-test-no-color.txt`.

## Key findings

1. CI steps a–g and i passed on a cold cache at `958ba53`.
2. Installer tests pass with `NO_COLOR` unset and fail with `NO_COLOR=1` at `FAIL: no check mark in a terminal`.
3. Published `tiles` 0.3.1 and the source build both run `tiles check` in Terminal.app, Ghostty, and iTerm2. Ghostty and iTerm2 pass harness drawing; every terminal fails Codex 0.179.0 against proved 0.174.0.
4. kitty 0.51.1 cannot open a window on this virtualized Mac (`NSGL: Failed to find a suitable pixel format`).
5. `tiles setup --dry-run --verbose` exited 0 in Terminal.app, Ghostty, and iTerm2 and changed nothing.
6. `tiles-install-test-no-color` is not on GitHub.
