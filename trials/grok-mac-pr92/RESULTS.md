# Tiles PR 92 Mac iTerm2 trial

Clean-room test of [PR 92](https://github.com/tileshq/tiles/pull/92) (`ee8b378d7aad3cbfc611f3bf6e8dc75721a2ecbb`, late terminal device-attributes reply in iTerm2) on this Apple Silicon Mac cloud VM.

No pull request was opened. Nothing was pushed to `main`. No sign-in and no paid API keys were used. Kitty was skipped.

## Environment

| Item | Value |
| --- | --- |
| macOS | 26.6.2 (25G83) |
| Chip | Apple M4 Pro (Virtual), `arm64` |
| iTerm2 | 3.7.10 (`/Applications/iTerm.app`) |
| MAIN | `origin/main` `0771379a849091b0fe0c3d12a447e53cfad46fa0` (`/tmp/t-main/target/release/tiles`) |
| PR | `ee8b378d7aad3cbfc611f3bf6e8dc75721a2ecbb` (`/tmp/t-pr/target/release/tiles`) |
| Branch | `scratch/grok-mac-pr92` |
| rustc / cargo | 1.99.1 |
| `TILES_UPDATE_CHECK` | `off` |
| Display | 1280×800 stills via `screencapture` |

iTerm2 opened a window on this VM. First launch asked for a UNIX locale (set to English (United States), UTF-8) and for local-network access (Don't Allow). Those prompts were dismissed before the test runs.

The requested launch line `tell application "iTerm2" to create window with default profile command "..."` failed to compile on this Mac (`A class name can't go after this identifier`). The same command succeeded with application name `iTerm`, which is the name iTerm2 3.7.10 answers to. Cold launches used that working form.

Raw environment: `logs/environment.txt`. Builds: `logs/cargo-build-main.log`, `logs/cargo-build-pr.log`.

## Summary

| Step | Result |
| --- | --- |
| A. Cold iTerm2, MAIN first (5 runs) | **Pass** |
| A runs whose MAIN first doctor line showed `sixel no` | **0 of 5** |
| B. Cold iTerm2, PR first (5 runs) | **Pass** |
| C. Warm iTerm2, type `ls` while `$PR doctor` runs | **Pass** |
| D. Usual `$PR run` chart in iTerm2 | **Pass** (OpenCode free model; Claude and Pi asked for sign-in) |

## A. Cold iTerm2, MAIN first

Each run: quit iTerm2 fully, launch cold with `/tmp/late-da.sh`, wait for `== end`, still, quit.

Pass criteria: second and third (PR) blocks show `kitty graphics yes` and `XTVERSION iTerm2 ...`; no `^[_Gi=31`, `^[P>|iTerm2`, or `[?64;` in the window.

| Run | MAIN first answers | PR second | PR third | Echo text | Still | Log |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes` | same, kitty yes, XTVERSION iTerm2 | same | none | `stills/A-run1.png` | `logs/A-run1.log` |
| 2 | `XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes` | same | same | none | `stills/A-run2.png` | `logs/A-run2.log` |
| 3 | `XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes` | same | same | none | `stills/A-run3.png` | `logs/A-run3.log` |
| 4 | `XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes` | same | same | none | `stills/A-run4.png` | `logs/A-run4.log` |
| 5 | `XTVERSION iTerm2 3.7.10, kitty graphics yes, sixel yes` | same | same | none | `stills/A-run5.png` | `logs/A-run5.log` |

**MAIN `sixel no` count: 0 of 5.** The race under test (MAIN stopping before iTerm2's slow DA reply, so the next doctor reads `sixel no`) did not appear on this VM. Every MAIN first line already had `sixel yes` and `kitty graphics yes`. PR second and third blocks met the pass criteria on every run. Window dumps: `logs/A-run{1..5}-windows.txt`.

## B. Cold iTerm2, PR first

Same cold procedure. Script: `logs/late-da-B.sh`. PR doctor may still say `sixel no`; what matters is that nothing echoes after it. MAIN may show `kitty graphics no` and echoed text.

| Run | PR first | MAIN second | PR third | Echo after PR | Still | Log |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | kitty yes, XTVERSION iTerm2 3.7.10, sixel yes | same | same | none | `stills/B-run1.png` | `logs/B-run1.log` |
| 2 | kitty yes, XTVERSION iTerm2 3.7.10, sixel yes | same | same | none | `stills/B-run2.png` | `logs/B-run2.log` |
| 3 | kitty yes, XTVERSION iTerm2 3.7.10, sixel yes | same | same | none | `stills/B-run3.png` | `logs/B-run3.log` |
| 4 | kitty yes, XTVERSION iTerm2 3.7.10, sixel yes | same | same | none | `stills/B-run4.png` | `logs/B-run4.log` |
| 5 | kitty yes, XTVERSION iTerm2 3.7.10, sixel yes | same | same | none | `stills/B-run5.png` | `logs/B-run5.log` |

Nothing echoed after the PR doctor on any of the 5 runs. MAIN also reported kitty yes / sixel yes on these warm-after-PR queries. Window dumps: `logs/B-run{1..5}-windows.txt`.

## C. Warm iTerm2 type-ahead

In an already-open iTerm2 window: `$PR doctor`, then type `ls` while it asked the terminal.

The report ended with:

```text
tiles: the keys typed while Tiles asked the terminal were not kept; type them again
```

No DA/kitty answer text showed. The next prompt was empty (`ls` was not left on the line). Still: `stills/C-warm-typeahead.png`. Session: `logs/C-warm-typeahead-session.txt`.

Earlier attempts that typed `ls` too late left `ls` on the next prompt and did not print the keys-not-kept line (`stills/C-attempt-late-keys.png`). Those are not the official C result.

## D. Usual `$PR run` in iTerm2

Unsigned-in Claude Code 2.1.353 stopped at **Select login method** (`1. Claude account with subscription`, `2. Anthropic Console account · API usage billing`, `3. 3rd-party platform`). No login was chosen. Still: `stills/D-claude-signin.png`. Session: `logs/D-claude-signin-session.txt`.

Unsigned-in Pi 1.10.0 printed: `Warning: No models available. Use /login to log into a provider via OAuth or API key.` No login was done. Still: `stills/D-pi-unsigned.png`.

OpenCode 1.19.6 with free model `opencode/deepseek-v4.1-flash-free` ran under `$PR run` with no credentials (`$0.00 spent`). Probe: `logs/D-opencode-free-probe.txt`.

First chart request called `tiles_chart` and saved card `097055`, but the model replied `Run tiles open 097055 to view it on its own` and did not paste the ` ```tiles ` fence, so the card did not draw inline (`stills/D-opencode-chart.png` from that turn still showed no card). A follow-up in the same session asked it to paste the fence. The column card then drew inline: title `W3 signups dipped to 298 during the outage`, W3 highlighted. The input box was empty, with no `_Gi=31;OK` or `[?64;`.

Still: `stills/D-usual-run.png`. Saved card: `stills/D-card-097055.png`. Session: `logs/D-usual-run-session.txt`.

## Notes

- Cold iTerm2 also opened a default `-zsh` window beside the command window. Stills show both; the command window holds the doctor output.
- After quit, iTerm2 was not left running. Dock recents were hidden so a quit iTerm icon did not stay in the Dock for the measured runs.
- Source builds report `tiles 0.0.0 (intent schema 1)` and draw the plain/dark card theme.
