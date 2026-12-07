# ADR-124: Releases from v0.3.0 sign with a new release key, and a statement signed with the old key names it after the release

- Status: Accepted; supersedes [ADR-059](ADR-059-public-cut.md)'s "A new release key" bullet; keeps [ADR-056](ADR-056-signed-sums-and-weekly-advisories.md)'s signing, check and namespace; amended by [ADR-133](ADR-133-release-keys-keep-an-offline-escrow-copy.md): every key made after this one has an offline escrow copy, so a repository move keeps it
- Date: 2026-12-03
- Decision: Releases from v0.3.0 sign `SHA256SUMS` with a new ed25519 key, fingerprint `SHA256:YFAW2h5ejCHXIXfesiMBPviN1ZSHN7OplGiuVal3W3M`, whose private half exists only as `TILES_SIGNING_KEY` in the `release` environment of the repository that publishes them; `install.sh`, `docs/install.md` and `scripts/test_install.sh` pin it, `docs/install.md` says the key changed, and a statement signed with the old key naming the new one follows after the v0.3.0 release

## Context

v0.3.0 is published from a repository other than the one that published v0.2.x. [ADR-059](ADR-059-public-cut.md)'s key is a secret of the old repository's `release` environment, and a secret can be neither read back nor moved: no copy of the key was kept anywhere else ([ADR-056](ADR-056-signed-sums-and-weekly-advisories.md), [ADR-059](ADR-059-public-cut.md)). Keeping the key would have meant a workflow that carries a long-lived signing key from one repository to another through a runner, which is riskier than a new key. The `publish` job stops when `TILES_SIGNING_KEY` does not sign what `install.sh` pins, so the secret and the pinned key change together or not at all.

Which clients read the key:

- `install.sh` pins one key and checks `SHA256SUMS.sig` against it; the documented command downloads the `install.sh` of the latest release, so it carries that release's key.
- `tiles update` checks `SHA256SUMS` but not its signature ([ADR-056](ADR-056-signed-sums-and-weekly-advisories.md)), and a Homebrew formula pins hashes only, so neither reads the key. [ADR-129](ADR-129-tiles-update-checks-the-release-key-signature.md) later has `tiles update` check the signature against the key `install.sh` pins. The job that bumps the formula checks the signature against the `install.sh` of the tag it bumps to.
- A person checking by hand uses the key `docs/install.md` prints.

## Decision

- **The key.** One new ed25519 key, comment `tiles-release`, signature namespace `tiles-release` as before:

  ```text
  ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICTAXI/S0IzAEta5wxbzyV/4h7hXUcz5Db8gD5OnKp5I tiles-release
  ```

  Its private half is `TILES_SIGNING_KEY` in the publishing repository's `release` environment, which only `v*` tags reach; no copy is kept on disk. The design pack's read-only deploy key and the tap's deploy key in that environment are new as well; neither appears in this tree.
- **Where it is pinned.** `scripts/install.sh`'s `signing_key`; `docs/install.md`, with its fingerprint and the new SHA-256 of `install.sh`; and `scripts/test_install.sh`, which fails when `install.sh` pins any other key.
- **What people are told.** `docs/install.md` has a "Key change" section: the key signs releases from v0.3.0, older releases verify with the key of their own `docs/install.md`, and an `install.sh` saved from an older release refuses v0.3.0 in its one line, so use the `install.sh` of the release being installed. The release notes say the same in one sentence.
- **The handover, after the release.** The old key signs, once, a short statement naming the old and new keys with their fingerprints and the first release signed with the new one, in a signature namespace of its own so that no `install.sh` can take it for a signature of `SHA256SUMS`. It is signed before the old repository is archived, since an archived repository runs no workflow; then the old key's secret is deleted. `docs/install.md`'s "Key change" section then says where the statement is and how to check it.

## Consequences

- An `install.sh` saved from v0.2.x refuses v0.3.0 and later with `tiles: SHA256SUMS is not signed by the Tiles release key; not installed`, and installs nothing; it fails closed.
- `tiles update` from v0.2.x and `brew upgrade` see no change; the formula bump checks v0.3.0 against v0.3.0's own `install.sh`.
- Until the handover statement exists, the new key's tie to Tiles rests on the repository that serves `install.sh`, this page and the release, as the one-line install already does.
- Releases before v0.3.0 still verify only with the old key, fingerprint `SHA256:PoJflLMy3GoOM5xsIUXgQFQUn8hCPW4GKA0DTpUNeDQ`.
- A later key change takes the same files together: the secret, `install.sh`, `docs/install.md` and `scripts/test_install.sh`.
- Related: [ADR-014](ADR-014-release-integrity.md), [ADR-056](ADR-056-signed-sums-and-weekly-advisories.md), [ADR-059](ADR-059-public-cut.md), [ADR-061](ADR-061-release-job-owns-the-formula-bump.md).
