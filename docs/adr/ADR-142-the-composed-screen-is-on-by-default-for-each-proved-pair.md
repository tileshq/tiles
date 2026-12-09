# ADR-142: The composed screen is on by default for each harness, terminal and operating system proved live, and releases are built with it

- Status: Proposed; amends [ADR-100](ADR-100-the-invisible-screen.md), whose gate stays the rule for turning a pair on
- Date: 2026-12-08
- Decision: Releases build `tiles-cli` with the `compose` feature; `TILES_COMPOSE=1` composes wherever the terminal can show it, `TILES_COMPOSE=0` or any other value keeps the older path, and with the variable unset a session is composed only where its harness, terminal and operating system are a pair in `route::PROVED` and its route draws with the sink that pair was proved with: today Claude Code in kitty (placeholder cells) and in foot (sixel), on Linux

## Context

[ADR-100](ADR-100-the-invisible-screen.md) built the invisible screen behind the `compose` feature and `TILES_COMPOSE=1`, with no release built with it, and set a gate for turning it on by default: one harness in one terminal at a time, each with a live run of that harness in that terminal on the head that turns it on, and `TILES_COMPOSE=0` read as off before the default changes.

Claude Code with a real model passed that live run in kitty and in foot on Linux: the hold, the reveal, the entrance, a resize, a scroll, quitting, Ctrl-C, Ctrl-Z and `fg`, SIGTERM and `kill -9`, with key echo and start cost no worse than the older path's on a shared machine, which does not count for ADR-100's gate item 6. No other harness, terminal or operating system has. macOS has had faults of its own on the composed path ([ADR-110](ADR-110-the-kernels-pendin-is-not-a-line-setting.md)), so a pair proved on Linux is not taken as proved there. A route the person forces, such as `--route kitty-precut` in kitty, draws with a sink the live run did not cover. A terminal the person names, with `--terminal` or `TILES_TERMINAL`, may be one no live run covered: `--terminal foot` in Konsole draws sixel as foot does.

## Decision

- **The switch.** `TILES_COMPOSE` is read three ways (`route::Switch`): `1` composes wherever [ADR-100](ADR-100-the-invisible-screen.md)'s route can draw, as before; `0`, and any other value, keeps the older path; unset is the default below.
- **The default.** Unset, a session is composed only where `route::PROVED` lists its harness by its name on the command line, its terminal as detected, the operating system the binary runs on (`std::env::consts::OS`) and the sink its route resolves to. The list holds `("claude", kitty, "linux", placeholder cells)` and `("claude", foot, "linux", sixel)`. Every other session, a forced route to another sink included, keeps the older path. So does a session whose terminal is named by `--terminal` or `TILES_TERMINAL` rather than found by Tiles, whatever terminal it names.
- **Asked by the same rule.** Before the terminal answers, the switch and the route the environment names decide whether the session will likely be composed, and only then is the harness asked what a composed session needs; the second round of terminal questions goes only to a session the switch wants. A session that takes the older path asks nothing new.
- **Releases.** The release job and CI's release build build `tiles-cli` with `--features compose`, and the release job runs the suites with and without the feature on the tag before it builds.
- **A pair joins the list one at a time.** A harness, terminal and operating system pair is added to `PROVED` in a change of its own, once it meets ADR-100's gate on that operating system; macOS pairs join this way, one by one, each with the sink it was proved with, once proved live on a Mac.

## Consequences

- Releases are built only for macOS, so a released tiles composes nothing by default until a macOS pair is proved live and added to the list; `TILES_COMPOSE=1` composes there as before. On Linux, a build with the `compose` feature composes Claude Code in kitty and foot by default.
- `TILES_COMPOSE=0` turns the composed screen off for any session, and a build without the feature never composes.
- The release job runs both suites, so its time-out rises from 40 to 60 minutes.
- Tests: `route_tests.rs` checks each value of the switch, that each listed pair is on by default only on its operating system and with its sink, that its route draws it with that sink, that a forced pre-cut route in kitty is not composed by default, that kitty or foot named by `TILES_TERMINAL` is not while the same terminal found by its environment or its own answers is, and that `1` and `0` read the same on Linux and macOS.
