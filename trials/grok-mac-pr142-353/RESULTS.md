# Grok macOS clean-room trial: PR 142 (Claude Code 2.1.353)

## Commit and host

| Item | Value |
| --- | --- |
| Repository | `tileshq/tiles` |
| Pull request | [#142](https://github.com/tileshq/tiles/pull/142) |
| Exact commit tested | `529658ab88f2fa62eb60df020a3ba7fff9369d7a` |
| Commit subject | `chore(claude): report 2.1.353 as the proved version` |
| Trial branch | `scratch/grok-mac-pr142-353` (created from that commit) |
| Host | Apple Silicon Mac cloud VM (`arm64`) |
| macOS | 26.6.2 (Build 25G83) |
| Kernel | Darwin 25.6.0 `RELEASE_ARM64_VMAPPLE` |
| rustc | 1.99.1 (58cf8f9c3 2026-10-13) |
| cargo | 1.99.1 (5f94df478 2026-08-27) |
| node | v24.24.0 |
| npm | 11.21.3 |
| Date | 2026-12-21 |

`git fetch origin` and `git fetch origin pull/142/head` both resolved PR 142 to `529658ab88f2fa62eb60df020a3ba7fff9369d7a`. Builds and CLI runs used that HEAD.

No sign-in, API keys, kitty, or paid model calls were used. `tiles doctor` and `tiles check --tag v0.0.0` ran with a scratch `HOME` and `TILES_UPDATE_CHECK=off`.

## Commands, timings, exit codes

| Step | Command | Timing | Exit code | Log |
| --- | --- | --- | --- | --- |
| Install Claude Code | `npm install -g @anthropic-ai/claude-code@2.1.353` | 3.10 s real | 0 | `logs/claude-version.log` |
| Claude version | `claude --version` | < 1 s | 0 | `logs/claude-version.log` |
| Debug build | `cargo build -p tiles-cli` | 22.42 s real (cargo: 22.35 s) | 0 | `logs/cargo-build-debug.log` |
| Release build | `cargo build --release -p tiles-cli` | 29.58 s real (cargo: 29.56 s) | 0 | `logs/cargo-build-release.log` |
| Debug doctor | `target/debug/tiles doctor` | ~1 s | 0 | `logs/debug-doctor.log` |
| Debug check | `target/debug/tiles check --tag v0.0.0` | ~1 s | 0 | `logs/debug-check.log` |
| Release doctor | `target/release/tiles doctor` | ~1 s | 0 | `logs/release-doctor.log` |
| Release check | `target/release/tiles check --tag v0.0.0` | ~1 s | 0 | `logs/release-check.log` |

Binaries:

- Debug: `target/debug/tiles` (51276520 bytes)
- Release: `target/release/tiles` (21732496 bytes)

Scratch homes:

- Debug: `/tmp/grok-mac-pr142-353-scratch/home-debug`
- Release: `/tmp/grok-mac-pr142-353-scratch/home-release`

## Pass/fail checks

| Check | Result | Evidence |
| --- | --- | --- |
| HEAD is `529658ab88f2fa62eb60df020a3ba7fff9369d7a` | PASS | `git rev-parse HEAD` before the trial commit |
| `claude --version` reports `2.1.353` | PASS | `2.1.353 (Claude Code)` |
| Debug `tiles doctor` reports `2.1.353` and `proved on 2.1.353` | PASS | `claude   /opt/homebrew/bin/claude  2.1.353 (proved on 2.1.353)` |
| Release `tiles doctor` reports `2.1.353` and `proved on 2.1.353` | PASS | same line as debug |
| Debug `tiles check --tag v0.0.0` reports `2.1.353` | PASS | `pass claude version: Claude Code 2.1.353, the version Tiles is tested with` |
| Release `tiles check --tag v0.0.0` reports `2.1.353` | PASS | same line as debug |
| No older-version or unproved warning on doctor/check | PASS | no `Tiles was proved on`, no `Tiles is tested with 2.1.` mismatch, no `fail claude version` |
| Every command exits 0 | PASS | install, version, both builds, both doctors, both checks |

### Check wording note

The trial asked that `tiles check --tag v0.0.0` report `2.1.353` and `proved on 2.1.353`. On this commit, `tiles check` does not print the doctor phrase `proved on 2.1.353`. Its proved-version success line is:

```
pass claude version: Claude Code 2.1.353, the version Tiles is tested with
```

That is the designed check wording in `crates/tiles-cli/src/proved.rs`. Both debug and release checks printed that line, named `2.1.353`, and printed no older-version or unproved warning.

## Other observations

- `npm install -g` warned that `@anthropic-ai/claude-code@2.1.353` postinstall (`node install.cjs`) was not covered by `allowScripts`. The installed `claude` binary still ran and reported `2.1.353`.
- The release build emitted one `dead_code` warning: `function own_login is never used` in `crates/tiles-cli/src/serve.rs`. The build still exited 0.
- Doctor reported `terminal: unknown, route text` because stdin and stdout were not terminals. That did not affect the Claude version lines.
- `pi`, `opencode`, and `codex` were not on `PATH`. Only Claude Code was required for this trial.

## Overall

**PASS** for the requested macOS clean-room checks: Claude Code `2.1.353`, both `tiles-cli` builds, and debug/release `doctor` plus `check --tag v0.0.0` all exited 0 and named Claude Code `2.1.353` as the proved / tested version.
