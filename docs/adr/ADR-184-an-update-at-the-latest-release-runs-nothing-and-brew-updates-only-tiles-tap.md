# ADR-184: An update that finds the latest release installed runs nothing, and brew updates only Tiles' tap

- Status: Accepted; amends [ADR-178](ADR-178-one-command-updates-tiles-however-it-was-installed.md)'s "Homebrew runs brew" and [ADR-032](ADR-032-update-command-and-harness-versions.md)'s line for the installed release
- Date: 2026-12-23
- Decision: `install.sh` and `tiles update` read the latest release's tag first, and when the `tiles` they would keep already is that release they print one line and stop, with no `brew`, `gh`, `cargo` or download; when Homebrew's `tiles` is behind, `brew upgrade tileshq/tap/tiles` runs with `HOMEBREW_NO_AUTO_UPDATE=1` once a fast-forward of Tiles' tap alone has brought it up to date

## Context

On 2026-12-23 the owner ran the documented update line, `curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh`, on a work Mac where Homebrew already had Tiles 0.3.3, the latest release. `install.sh` ran `brew upgrade tileshq/tap/tiles` without checking the version. Homebrew first auto-updated, fetching every tap and itself, and only then said `tileshq/tap/tiles 0.3.3 already installed`. The owner said it "was quite slow to do this, it should be done in ms". `tiles update` ran `brew` the same way.

## Decision

- **The latest release first.** With no tag and no archive named, `install.sh` reads the latest tag once, from where `https://github.com/<repo>/releases/latest` redirects, before it looks for Homebrew or downloads anything; the download that follows uses that tag. `tiles update` reads it the same way, with `/usr/bin/curl`, before `gh`, `cargo` or a download. When that read fails, an update in place reads the release from its source as before, and the Homebrew path asks `gh` when it is signed in.
- **Nothing to do, one line.** When the `tiles` a terminal runs (with `TILES_BIN_DIR` set, the one there) prints the latest version, and a `tiles` in `~/.local/bin` (or `TILES_BIN_DIR`) prints it too, `install.sh` prints `tiles at <path> is already <version>, the latest release; nothing to do` and exits 0. `tiles update` prints `tiles is already <version>, the latest release; nothing to do` for its own copy, cargo's or the package's, and `tiles at <path> is already <version>, the latest release; nothing to do` for Homebrew's when no other copy needs moving.
- **No brew for a current Homebrew `tiles`.** When Homebrew's `tiles` already is the latest release but an older copy of Tiles' own is still on `PATH`, neither runs `brew`: the line says `no brew upgrade needed`, and the older copy is moved aside as [ADR-178](ADR-178-one-command-updates-tiles-however-it-was-installed.md) says.
- **Only Tiles' tap is updated.** When Homebrew's `tiles` is older, or the latest release could not be read, both run `git pull --quiet --ff-only --no-rebase` in `$(brew --repository)/Library/Taps/tileshq/homebrew-tap`, and when it succeeds they run `brew upgrade tileshq/tap/tiles` with `HOMEBREW_NO_AUTO_UPDATE=1`, Homebrew's documented switch for its auto-update. Homebrew has no command that updates one tap: `brew update` fetches every tap and Homebrew itself, and `brew update-reset` resets a repository, local commits included. The pull is safe because it works in that one clone and fetches only its own remote, as `brew update` does for that tap, and a fast-forward never rewrites a commit or discards a change. When it fails (a commit of the user's own, no network, no `git`), the tap is left as it was and `brew upgrade` runs as before, with its auto-update.

## Consequences

- An install already at the latest release costs one HTTPS read and a `--version` of each copy. With a stand-in `brew` whose upgrade sleeps 3 s, the already-current Homebrew case took 3023 ms in `install.sh` and 3140 ms in `tiles update` before, and 12 ms and 138 ms after (a debug build, on Linux, with the read answered locally). A real Homebrew is timed only on a Mac.
- `install.sh` beside Homebrew now makes that one read, where it made none; it still downloads nothing there and never calls `gh`.
- Homebrew's own auto-update no longer runs inside a Tiles update; it runs on the user's next `brew` command, as it would have.
- A Homebrew `tiles` newer than the latest release still runs `brew upgrade`, as before.
- No test reaches the network or a real Homebrew. `scripts/test_install.sh` and `tests/update_homebrew.rs` run a stand-in `brew` that logs its calls and Homebrew's auto-update setting and sleeps 3 s, with Tiles' tap and another tap as clones of local repositories; `src/update/tests.rs` serves the release page from a loopback server.
- Related: [ADR-056](ADR-056-signed-sums-and-weekly-advisories.md), [ADR-136](ADR-136-release-builds-ship-macos-homebrew-bottles.md).
