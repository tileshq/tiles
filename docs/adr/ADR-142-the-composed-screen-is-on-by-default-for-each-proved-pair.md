# ADR-142: The composed screen is on by default for each harness, terminal and operating system proved live, and releases are built with it

- Status: Proposed; amends [ADR-100](ADR-100-the-invisible-screen.md), whose gate stays the rule for turning a pair on
- Date: 2026-12-08
- Decision: Releases build `tiles-cli` with the `compose` feature; `TILES_COMPOSE=1` composes wherever the terminal can show it, `TILES_COMPOSE=0` or any other value keeps the older path, and with the variable unset a session is composed only where its harness, terminal and operating system are a pair in `route::PROVED` and its route draws with the sink that pair was proved with: today Claude Code in kitty (placeholder cells) and in foot (sixel), on Linux

## Context

[ADR-100](ADR-100-the-invisible-screen.md) built the invisible screen behind the `compose` feature and `TILES_COMPOSE=1`, with no release built with it, and set a gate for turning it on by default: one harness in one terminal at a time, each with a live run of that harness in that terminal on the head that turns it on, and `TILES_COMPOSE=0` read as off before the default changes.

Claude Code with a real model passed that live run in kitty and in foot on Linux: the hold, the reveal, the entrance, a resize, a scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`. The composed path's cost against the older path's, from a release build with the feature:

- kitty, on a dedicated quiet machine, one scripted session 20 times a path: start 53.5 ms against 68.3 (medians), key echo 2.12 ms on both, idle CPU 0.0 s against 0.002 s.
- foot, the same way: start 31.4 ms against 33.5 (medians), key echo 2.07 ms on both, idle CPU 0.0 s on both.
- Quitting, which the gate does not time, takes 11.4 ms against 7.8 in kitty and 5.6 against 4.2 in foot.

Claude Code with a real model also passed the live run's actions in Konsole and WezTerm on Linux. Neither is on the list: Konsole's composed start is slower than its older path's (92.6 ms against 68.0 on the same dedicated machine), and about half of its live sessions showed no card, as it draws no picture whose id is above 2^31-1 (pre-cut ids have since been kept under it, not yet run live again); WezTerm's cost was not measured. On macOS, kitty and Ghostty passed quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`, but the hold, the reveal and a resize were judged only from the terminal's text, and the entrance, a Ghostty window resize and Tiles' own scroll were not run. No other harness has had a live run with a real model. macOS has had faults of its own on the composed path ([ADR-110](ADR-110-the-kernels-pendin-is-not-a-line-setting.md)), so a pair proved on Linux is not taken as proved there. A route the person forces, such as `--route kitty-precut` in kitty, draws with a sink the live run did not cover. A terminal the person names, with `--terminal` or `TILES_TERMINAL`, may be one no live run covered: `--terminal foot` in Konsole draws sixel as foot does.

## Decision

- **The switch.** `TILES_COMPOSE` is read three ways (`route::Switch`): `1` composes wherever [ADR-100](ADR-100-the-invisible-screen.md)'s route can draw, as before; `0`, and any other value, keeps the older path; unset is the default below.
- **The default.** Unset, a session is composed only where `route::PROVED` lists its harness by its name on the command line, its terminal as detected, the operating system the binary runs on (`std::env::consts::OS`) and the sink its route resolves to. The list holds `("claude", kitty, "linux", placeholder cells)` and `("claude", foot, "linux", sixel)`. Every other session, a forced route to another sink included, keeps the older path. So does a session whose terminal is named by `--terminal` or `TILES_TERMINAL` rather than found by Tiles, whatever terminal it names.
- **Asked by the same rule.** Before the terminal answers, the switch and the route the environment names decide whether the session will likely be composed, and only then is the harness asked what a composed session needs; the second round of terminal questions goes only to a session the switch wants. A session that takes the older path asks nothing new.
- **Releases.** The release job and CI's release build build `tiles-cli` with `--features compose`. On the tag, before it builds, the release job runs the workspace suite without the feature and, with it, the same packages as CI's macOS step with the feature (`tiles-bench`, `tiles-cli`, `tiles-engine` and `tiles-mcp`); it runs them on the runner's own target and only builds them for a cross-compiled one. `tiles-term`'s suite with the feature, the switch's route tests among it, runs in CI's Linux job, as `tiles-term` has no code of its own for macOS.
- **Each pair joins the list with its own proof.** A harness, terminal and operating system pair is added to `PROVED` with its own live run on that operating system, once it meets ADR-100's gate there, in this change or a later one; macOS pairs join this way, each with the sink it was proved with, once proved live on a Mac.

## Consequences

- Releases are built only for macOS, so a released tiles composes nothing by default until a macOS pair is proved live and added to the list; `TILES_COMPOSE=1` composes there as before. On Linux, a build with the `compose` feature composes Claude Code in kitty and foot by default.
- `TILES_COMPOSE=0` turns the composed screen off for any session, and a build without the feature never composes.
- The release job runs both suites, so its time-out, and the release dry run's, rises from 40 to 120 minutes.
- Quitting a composed session takes a little longer than on the older path: about 3.6 ms in kitty (11.4 ms against 7.8, medians) and 1.4 ms in foot (5.6 against 4.2); the gate does not time it.
- Tests: `route_tests.rs` checks each value of the switch, that each listed pair is on by default only on its operating system and with its sink, that its route draws it with that sink, that a forced pre-cut route in kitty is not composed by default, that kitty or foot named by `TILES_TERMINAL` is not while the same terminal found by its environment or its own answers is, and that `1` and `0` read the same on Linux and macOS.
