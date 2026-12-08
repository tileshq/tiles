# ADR-136: Release builds ship prebuilt macOS Homebrew bottles in signed SHA256SUMS and pin the formula's bottle block

- Status: Accepted; amends [ADR-061](ADR-061-release-job-owns-the-formula-bump.md) and [ADR-035](ADR-035-macos-package-and-tiles-setup.md)
- Date: 2026-12-08
- Decision: Starting with v0.3.1, `.github/workflows/release.yml` repacks each signed macOS release tarball into a Homebrew bottle (`tiles-<version>.arm64_big_sur.bottle.tar.gz` and `tiles-<version>.big_sur.bottle.tar.gz`) via `scripts/bottle-macos.sh`, lists both bottles in the signed `SHA256SUMS`, uploads them with the release, and has `scripts/bump-formula.py` rewrite `Formula/tiles.rb`'s `bottle do` block alongside the tarball pins from those signed sums

## Context

On a Mac whose Command Line Tools are missing or out of date, `brew install tileshq/tap/tiles` stops and asks the user to install or update Xcode Command Line Tools even though `Formula/tiles.rb` only unpacks a prebuilt binary with `bin.install "tiles"`. Because the formula had no `bottle do` block, Homebrew treated every install as a build from source and ran its fatal build-from-source developer-tools checks before unpacking the archive.

Moving to a Homebrew cask would change the user's install command, force existing formula users through a trust prompt, and subject unsigned binaries to Gatekeeper quarantine on download. Attaching two prebuilt macOS bottles to each signed release keeps `brew install tileshq/tap/tiles`, `brew upgrade tiles` and `brew uninstall tiles` unchanged, pours directly into the Cellar without running Homebrew's build-from-source checks, and moves existing formula users onto bottles on their next `brew upgrade tiles`.

## Decision

- **Bottle assets and names.** Each final release ships two additional tarballs beside the release tarballs and `.pkg` ([ADR-035](ADR-035-macos-package-and-tiles-setup.md)):
  - `tiles-<version>.arm64_big_sur.bottle.tar.gz` (Apple Silicon, built from `tiles-v<version>-aarch64-apple-darwin.tar.gz`)
  - `tiles-<version>.big_sur.bottle.tar.gz` (Intel, built from `tiles-v<version>-x86_64-apple-darwin.tar.gz`)
  A single hyphen separates `tiles` and `<version>` because Homebrew requests `#{root_url}/#{filename.url_encode}` for any non-GHCR `root_url`. One older macOS tag per architecture (`arm64_big_sur` and `big_sur`) is poured on every newer macOS release of the same architecture.
- **Archive layout and build step.** `scripts/bottle-macos.sh` runs in `.github/workflows/release.yml`'s `sign` job after `scripts/sign-macos.sh`, so when Apple Developer ID signing secrets are present the bottles carry the signed and notarised binaries. No dependency code runs in `sign`. The script verifies each release tarball's `.sha256`, copies only the regular files `tiles` (mode `0755`), `LICENSE` (`0644`) and `LICENSE-design` (`0644`) into `tiles/<version>/bin/tiles` and `tiles/<version>/`, packs with `COPYFILE_DISABLE=1` so macOS emits no `._*` AppleDouble entries, verifies the archive contains only the expected keg entries, and writes each bottle and its `.sha256` atomically after both succeed.
- **Signed sums and upload.** The `publish` job explicitly requires both release tarballs, both bottle tarballs and the `.pkg` (plus each `.sha256`), checks all five with `sha256sum --check --strict` before appending `install.sh`, signs `SHA256SUMS` into `SHA256SUMS.sig` with the release key ([ADR-056](ADR-056-signed-sums-and-weekly-advisories.md)), and uploads the bottles alongside the existing release assets.
- **Formula bump.** `scripts/bump-formula.py` ([ADR-061](ADR-061-release-job-owns-the-formula-bump.md)) now requires exactly one line in `SHA256SUMS` for each release tarball and each macOS bottle before the tap deploy key is read, and rewrites `Formula/tiles.rb`'s `bottle do` block (`root_url "https://github.com/tileshq/tiles/releases/download/v<version>"` and the two aligned `sha256 cellar: :any_skip_relocation` lines for `arm64_big_sur:` and `big_sur:`) alongside the tarball URLs, tarball hashes and test assertion. It accepts both the initial unpopulated `bottle do` block (holding only `root_url`, used before v0.3.1 ships bottles) and a populated two-bottle block, and refuses a missing, duplicate or malformed `bottle do` block, mismatched versions, or missing bottle sums with nothing written.

## Consequences

- `brew install tileshq/tap/tiles` pours a prebuilt bottle on Apple Silicon and Intel Macs running macOS 11 and later without triggering Homebrew's build-from-source Command Line Tools checks.
- Rollout order: this change merges first; then the companion `tileshq/homebrew-tap` change that adds a `bottle do` block holding only `root_url` to `Formula/tiles.rb` merges; only then is v0.3.1 tagged. `scripts/bump-formula.py` refuses a formula without that block, so tagging out of order publishes the release but leaves the tap untouched until the block is added.
- Release assets grow by two small tarballs per release, both covered by the same signed `SHA256SUMS` as the package and architecture tarballs ([install.md](../install.md)).
- Related: [ADR-014](ADR-014-release-integrity.md), [ADR-035](ADR-035-macos-package-and-tiles-setup.md), [ADR-056](ADR-056-signed-sums-and-weekly-advisories.md), [ADR-059](ADR-059-public-cut.md), [ADR-061](ADR-061-release-job-owns-the-formula-bump.md).
