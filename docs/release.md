# Releases and nightlies

The release workflow, `.github/workflows/release.yml`, has two channels ([ADR-229](adr/ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md)). Neither runs until the repository variable `PUBLIC` is `true`.

Both wait on the nightly key. Until `scripts/install.sh` on `main` pins its public half as `nightly_signing_key`, the `gate` job builds no nightly and logs a notice saying so, and a release is any pushed `vX.Y.Z` tag, plain or annotated, as before: `git tag v0.4.1 && git push origin v0.4.1`. The commit that pins the key on `main` turns on the nightlies and the promotion below. The gate reads that pin from `main` through the API, never from the tagged commit, so from then on a tag on a commit that carries this gate needs a promotion, even when that commit's own `install.sh` pins no key. A pushed tag runs the release workflow of the commit it tags: a tag on a commit from before this gate, such as a hotfix branch cut from v0.4.0, or on one whose `release.yml` or `scripts/nightly-gate.py` was changed, runs its own workflow and is not held by this rule.

## Nightly

Each merge to `main` dispatches a nightly: once the push's CI run passed its Linux checks, its `dispatch a nightly` job starts the release workflow with `channel=nightly`. Every 30 minutes the schedule also starts a run, as a fallback. Either way the run's first job, `gate` (`scripts/nightly-gate.py`), holds no secret and decides whether there is a nightly to build. It makes one only when:

- `main`'s head is the commit the run started at;
- that commit's CI run on `main` passed its Linux checks: lint, the Linux tests, the release build, no network, add-ons, licences and advisories, secrets, every fuzz target, the model tests, the proofs and the frame model, each passed or skipped;
- the macOS job has not failed on it; it may still be running, and is not waited for;
- it is ahead of the newest nightly;
- on the schedule only, the newest nightly and the newest failed nightly run are at least 6 hours old, and no dispatched run of the release workflow is queued, waiting or in progress. A tick and a merge's nightly build one commit only in the minute or so between main's last Linux check and the dispatch, at the cost of one extra prerelease;
- `install.sh` on `main` pins a nightly key.

Otherwise every other job is skipped, and the gate's log says why. The tag is `v<X.Y.Z>-nightly.<YYYYMMDD>.<run>`, X.Y.Z being the patch after the latest release.

A nightly builds both macOS binaries with the cargo feature `nightly`, as a release does: each on a runner of its own architecture, arm64 on Apple silicon and x86_64 on Intel, and the `sign` job runs on Apple silicon. No job moves to Intel on its own when GitHub refuses an Apple silicon runner; the run fails until its failed jobs are re-run ([ADR-243](adr/ADR-243-every-macos-job-but-the-intel-build-runs-on-apple-silicon-and-a-refused-one-is-re-run.md)). For a nightly only, a dispatch by hand with `arm64_on_intel` set (`gh workflow run release.yml -f channel=nightly -f arm64_on_intel=true`) cross-builds the arm64 binary and signs on Intel instead; that binary is not run before it ships, and the nightly's notes say so. A release always builds arm64 on Apple silicon.

The `sign` job checks both tarball hashes. With all six Apple credentials it signs and notarises both binaries. With none it passes the tarballs through unsigned. A partial set stops the job.

A nightly uses a cache of `main`'s own nightly builds, restored only on `main`, and skips the tests that `main`'s CI runs. A release runs the test step for both targets first and builds with no cache. The nightly feature turns on what is in nightly builds before a release has it; the leak check then lets the commands a release leaves out through. It makes no installer package and no Homebrew bottle, and moves no formula. Its jobs use the `nightly` environment, which only `main` can deploy to: the nightly signing key and a second read-only deploy key for the design pack.

On Ubuntu, `publish-nightly` signs `SHA256SUMS` with the nightly key under the namespace `tiles-nightly`. The job stops when that key does not match the one `install.sh` pins. The prerelease is never marked the latest release, so nothing on the stable track sees it. The newest 20 nightlies are kept, with any a release promotes.

To build one now, even inside the 6 hours, such as for a fix:

```sh
gh workflow run release.yml -f channel=nightly
```

Dispatched nightlies, by hand or by a merge, have a concurrency group of their own, apart from scheduled ones, so a schedule tick never replaces a dispatch that waits behind a running nightly. Within a group GitHub keeps one running and one pending run, and a newer pending run replaces an older one; a running nightly is never cancelled.

When the macOS job fails on a commit after its nightly was built, or times out, which GitHub reports as cancelled, that nightly is turned back into a draft whose notes start `BAD:` and name the failed job: CI's `mark a failed nightly` job does it, or the release workflow's `prune-nightly` job when the failure came before the nightly was published. No install reads a draft and none can be promoted; the next nightly supersedes it.

## Pausing nightlies and pulling a bad one

1. `gh variable set PAUSE_NIGHTLY --body true` stops scheduled runs and the dispatch after each merge; a dispatch by hand still builds.
2. `gh release delete <tag> --cleanup-tag --yes` pulls the nightly. The nightly track reads the release list, so nothing else needs mending, and a pulled nightly can never be promoted.
3. Fix forward: merge the fix, dispatch a nightly, then `gh variable delete PAUSE_NIGHTLY`. Testers move on at their next `tiles update`; to go back at once, one runs `tiles update --channel nightly --allow-older <a good nightly tag>` or `tiles update --channel stable`.

## Release

Once `install.sh` on `main` pins the nightly key, a release promotes a nightly that was run. On the Mac that ran it:

```sh
tiles update --channel nightly v0.4.1-nightly.20260106.1480   # if it is not the one installed
sh scripts/promote-nightly.sh v0.4.1-nightly.20260106.1480 v0.4.1
```

The script checks that `tiles --version` prints that nightly, that the nightly is a published prerelease whose `SHA256SUMS.sig` verifies with the nightly key, that its commit is on `main`, and that `v0.4.1` is newer and not yet a tag. It then pushes the annotated tag `v0.4.1` at the nightly's commit, with the message `Promotes v0.4.1-nightly.20260106.1480; run here as tiles 0.4.1-nightly.20260106.1480 on <date>`. `TILES_PROMOTE_DRY_RUN=1` checks without tagging.

The pushed tag starts the release. Its `gate` job checks again that the tag is annotated, names a nightly that is still a published prerelease at the tag's commit, and is newer than it; anything else, a lightweight tag or a tag with a dash among them, makes no release. The release is a fresh build of that commit without the `nightly` feature, signed with the release key in the `release` environment, as before: package, bottles, `SHA256SUMS`, and the formula moved last. For a tag on a commit that carries this gate there is no route to a release that skips a nightly; for a fix, merge it, run the nightly its merge dispatched, and promote it.
