# ADR-127: `tiles setup` installs nothing for the OpenCode launcher

- Status: Accepted; amends [ADR-035](ADR-035-macos-package-and-tiles-setup.md)'s plan for OpenCode, so [ADR-029](ADR-029-opencode-launcher-standalone.md)'s `opencode install:` line has no file to fail on after a fresh setup on a launcher
- Date: 2026-12-07
- Decision: Where `opencode --help` lists `--standalone`, `tiles setup` writes no `~/.config/opencode/config.json`, reads `(nothing to install: ...)` on OpenCode's line and counts OpenCode as set up, so `tiles check` prints no `opencode install:` line there; a tiles server already in that file is named with the `mv` that moves it aside and left

## Context

On 2026-12-04 a fresh install of Tiles on a laptop whose OpenCode is the launcher build (`opencode v2.4.4`, with a background service) failed its own check. `tiles setup` wrote `~/.config/opencode/config.json` with a tiles server, as `tiles install opencode` does, and `tiles check` then failed `opencode install: ... holds a tiles server too, and Tiles has not proved which of the two this OpenCode keeps`. That line is ADR-029's: on sst/opencode the session's `OPENCODE_CONFIG_CONTENT` is merged after the global file, so the session's server wins; on the launcher it was never proved.

Nothing needs the file on the launcher. Its TUI attaches to a background service that loaded its configuration when it started, and a `tiles run opencode` session gets `--standalone`, a private server that loads the session's tiles server with the session's rows and token (ADR-029). A harness typed at a prompt `tiles setup` wired starts through `tiles run` ([ADR-069](ADR-069-shell-starts-a-typed-harness-through-tiles-run.md)).

Read for this record: the text of the 2.4.4 release's binary (`@opencode/cli-linux-x64` 2.4.4 on npm), not run. Its configuration loader takes `opencode.json` and `opencode.jsonc` from the config directory, then `OPENCODE_CONFIG`, the project's files, then `OPENCODE_CONFIG_CONTENT` from the server's environment, then the managed files; it reads `config.json` there only for its update setting. So on 2.4.4 the file `tiles setup` wrote reached no server at all.

## Decision

- **Setup asks `opencode --help`** (as `tiles run` does, at most 5 s) before it plans OpenCode. A launcher's plan is `ByRun`: no steps, no question, the line `OpenCode (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)`, and OpenCode counts as set up in the closing line, so it reads `Next: run tiles check, then start a session with tiles run opencode.` `tiles doctor` passes the command line it already read and prints no `setup:` hint for it.
- **A tiles server already in the file**, from an older setup or `tiles install opencode`, is not removed: setup's line reads `(left as it is: a launcher with a background service, and <file> holds a tiles server from an earlier install, which tiles setup no longer writes for a launcher; run: mv -n <file> <file>.aside)`, and `tiles check` still fails its `opencode install:` line until it is moved. A `config.json` of the user's with no tiles server is left alone and not refused.
- **`tiles check` is unchanged.** On a launcher with no tiles server in that file it prints no `opencode install:` line, so after a fresh setup it prints no `fail opencode` line.
- sst/opencode's CLI, and an `opencode` whose `--help` does not answer, are set up as before.

## Consequences

- A fresh install on the launcher passes its own check, with no `opencode install:` line and no `fail opencode` line, and a second `tiles setup` changes nothing.
- On the launcher, an OpenCode started without `tiles run` (by an editor or a script, not at a wired prompt) gets no Tiles. On 2.4.4 it got none before either, since the launcher never read the file; on the 2.0.32 build of ADR-029 its background service kept whatever tiles server it started with, without the session's rows or token.
- `tiles install opencode` still writes the file when asked; on the launcher its check line fails as before.
- Setup spends up to the `--help` answer's time on OpenCode, 0.3 s for the launcher by ADR-029.
- The live proof is a laptop check: on the launcher, `tiles setup` then `tiles check` in a fresh `HOME` ([laptop-check.md](../laptop-check.md#opencodes-launcher)).
- Tests: `an_opencode_launcher_gets_no_config_file_and_an_old_one_is_named` and `a_launcher_reads_nothing_to_install_and_is_set_up` in `crates/tiles-cli/src/setup/tests.rs`; `the_opencode_lines_name_its_server_and_an_install_beside_it` (no `opencode install:` line on a launcher without one) in `crates/tiles-cli/src/check.rs`; `a_fresh_setup_on_the_opencode_launcher_passes_its_own_check` in `crates/tiles-cli/tests/setup.rs`.
