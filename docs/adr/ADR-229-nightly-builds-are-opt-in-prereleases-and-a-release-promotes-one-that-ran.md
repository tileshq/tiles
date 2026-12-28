# ADR-229: Nightly builds of main are opt-in prereleases signed with a key of their own, and a release promotes a nightly that was run

- Status: Accepted; amends [ADR-216](ADR-216-release-jobs-that-run-dependency-code-hold-no-secret.md) (a secret-free gate job comes first and publish-nightly holds the nightly key), [ADR-178](ADR-178-one-command-updates-tiles-however-it-was-installed.md) (`tiles update --channel`) and [ADR-129](ADR-129-tiles-update-checks-the-release-key-signature.md) (a second pinned key, for nightlies only)
- Date: 2026-12-28
- Decision: `release.yml` also builds nightlies of main, on a 30-minute schedule gated by `scripts/nightly-gate.py` (green CI on main's head, ahead of the last nightly, 6 h since the last nightly or failed nightly run, `PAUSE_NIGHTLY`), as prereleases never marked latest, signed with a new ed25519 key under the namespace `tiles-nightly` held only in a `nightly` environment that only main may deploy to; installs reach them only by `tiles update --channel nightly` or `install.sh nightly`, and only for an in-place install; a release is an annotated `vX.Y.Z` tag, pushed by `scripts/promote-nightly.sh`, that names a published nightly at the same commit, which the gate checks again

## Context

Releases have shipped faults that only showed on a real Mac after the tag. A nightly of main, run by the maintainer before it is promoted, catches those before a release, without a release candidate per change.

## Decision

- **Channels.** One workflow. A pushed `vX.Y.Z` tag is a release; a tag with a dash starts nothing. A schedule or dispatch is a nightly. Concurrency is per channel and never cancels.
- **Gate.** The first job holds no secret and reads GitHub with the run's read-only token. The release's promotion check sits here, not in `preflight`, because [ADR-216](ADR-216-release-jobs-that-run-dependency-code-hold-no-secret.md) keeps `preflight` to one step that only asks whether each secret is set, with no checkout and no code of the repository's; the gate runs before it, so the check is the same and comes earlier. For a nightly it requires main's head to be the run's commit, to have a green CI run on push, and to be ahead of the newest nightly; on the schedule the newest nightly and the newest failed nightly run must be 6 h old, and `PAUSE_NIGHTLY` set to `true` stops it. For a release it requires an annotated tag whose message starts `Promotes <nightly tag>`, that nightly still a published prerelease at the tag's commit, and the release newer than it.
- **Tag.** `v<X.Y.Z+1>-nightly.<YYYYMMDD>.<run number>`, X.Y.Z the latest release. Tiles orders it below X.Y.Z+1 and above X.Y.Z; `Version::parse` still reads only `X.Y.Z`, so nothing on the stable track takes one.
- **Build.** The same build, sign and leak check as a release, with the cargo feature `nightly`, under which the leak check (`--nightly`) lets the commands a release leaves out through. No package, no bottle, no formula. The newest 20 nightlies are kept, with any a release promotes.
- **Key.** A new ed25519 key, escrowed per [ADR-133](ADR-133-release-keys-keep-an-offline-escrow-copy.md), held only in the `nightly` environment; `TILES_SIGNING_KEY` is never reused. `install.sh` pins it as `nightly_signing_key` beside the release key. An archive named as a nightly is checked with the nightly key under `tiles-nightly`, anything else with the release key under `tiles-release`, so neither key's signature passes for the other channel. The job stops when the secret does not match the pinned key.
- **Track.** `<state dir>/update-track` holds `nightly`, owner-only. `tiles update --channel nightly` installs the newest non-draft release from the release list and keeps the track; `--channel stable` installs the latest release, even when older, and removes the file. A nightly build updated in place is on the nightly track. Homebrew, cargo and package installs refuse the nightly track and name the commands that switch. The daily check and `tiles doctor` follow the track; on the stable track they never name a nightly.
- **Promotion.** Run on the Mac that ran the nightly, `scripts/promote-nightly.sh <nightly> vX.Y.Z` checks that `tiles --version` prints that nightly, that it is a published prerelease signed with the nightly key with its commit on main, then pushes the annotated release tag at that commit with the message `Promotes <nightly>; run here as tiles <version> on <date>`. That message is the record that it ran. The release is a fresh build of that commit with the release key and without the `nightly` feature.

## Consequences

- Every release has been run as a nightly of its commit; a fix reaches a release by a dispatched nightly, with no route that skips one.
- Anything merged to main can read the `nightly` environment at the next tick, which is why that environment has a key of its own: a compromise can sign only nightlies, which only opted-in installs accept.
- Nightlies are unsigned by Developer ID until it exists, like releases; each new nightly may ask once for the Omni key's Keychain item.
- Homebrew users who want nightlies switch to an `install.sh` install first.
