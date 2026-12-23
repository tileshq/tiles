# ADR-183: The release builds the arm64 binary on GitHub's free Intel runners and checks its architecture

- Status: Accepted; amends [ADR-007](ADR-007-stack-and-delivery.md)'s release runners and the runner [ADR-136](ADR-136-release-builds-ship-macos-homebrew-bottles.md)'s `bottle-tag` job uses
- Date: 2026-12-23
- Decision: Every macOS job of `.github/workflows/release.yml` runs on the free `macos-15-intel` runner, which cross-compiles `aarch64-apple-darwin`; each build checks with `lipo -info` and `file` that its binary is its target's architecture, a binary the runner cannot run has its version read from its bytes, and `.github/workflows/release-dry-run.yml` runs the same steps without secrets on a pull request that changes them

## Context

The v0.3.3 release run's arm64 build job (`runs-on: macos-15`) was cancelled by GitHub twice: "The job was not acquired by Runner of type hosted even after multiple attempts", with an annotation naming macOS arm64 capacity. CI's macOS legs had been cancelled the same way since 22 December ([ADR-180](ADR-180-checks-passed-reads-each-job-of-its-run-attempt.md)). The organisation is on the free plan, which caps it at five macOS jobs at once, and the owner ruled out paid or larger runners for the release. The `bottle-tag` and `sign` jobs also ran on `macos-15`, so moving the build alone would still stall at signing.

Two free routes were open: the `macos-14` arm64 label, which draws on the same arm64 capacity, or cross-compiling on `macos-15-intel`, whose Intel capacity the x86_64 build was already getting. Rust supports `aarch64-apple-darwin` from an Intel Mac with the same Xcode SDK, skia-bindings takes the pinned arm64 Skia archive whatever the host, and `codesign`, `notarytool`, `lipo`, `pkgbuild` and `productbuild` work on Intel for both architectures.

## Decision

- **Intel runners.** `build`'s two legs, `bottle-tag` and `sign` run on `macos-15-intel`. The build installs the target's standard library (`rustup target add`) and passes `--target "$TARGET"`, so every later step reads `target/$TARGET/release/tiles`, the binary built for the matrix target. The scripts the steps run, the bottle tag and the publish and formula jobs are unchanged.
- **Architecture check.** `scripts/check-binary-arch.sh` fails unless `lipo -info` calls the binary a thin binary of the target's architecture (`arm64` for `aarch64-apple-darwin`, `x86_64` for `x86_64-apple-darwin`) and `file` a 64-bit Mach-O executable of it. It runs right after the build, so a build that took the runner's own target fails there instead of shipping an Intel binary as the Apple Silicon one.
- **Version check.** `scripts/check-release-version.sh` runs `tiles --version` when the target is the runner's own, as before. An Intel runner cannot run arm64 code, so for a cross-built binary it checks that the binary's bytes hold the version the build stamped in. That is weaker than running it; the x86_64 binary, built by the same command in the same run, still runs.
- **Tests.** A target the runner can run is tested as before. A cross-built target's tests are built for it with `--no-run`; CI runs the tests on arm64 for every pull request.
- **Dry run.** `.github/workflows/release-dry-run.yml` runs on a pull request that changes a file the release's macOS jobs run. It has the same three jobs, runners, matrix and steps, with a made-up tag, no `environment`, no secret and `contents: read` only, and uploads the unsigned tarballs, the installer package and the bottles as the run's artifacts. Without the design repository's deploy key it builds the plain set and leaves out the pack's leak needles; without the Apple secrets `sign-macos.sh` passes the tarballs through unsigned. One step of its own hands each built binary to the architecture check as the other target, which must refuse it. `ReleaseDryRun` in `scripts/test_policy_scripts.py` fails when a mirrored step differs from release.yml's, or when a script the release's macOS jobs run is missing from the dry run's paths.

## Consequences

- Neither the release nor its dry run executes the arm64 binary: `sign`'s `package-macos.sh` runs the universal binary's x86_64 half. The first run of a released arm64 binary is on an Apple Silicon Mac. To run it before a release, download the `unsigned-aarch64-apple-darwin` artifact of a pull request's dry run onto one.
- Codesigning and notarisation on Intel run only in a real release, because the Apple secrets live in the `release` environment.
- An arm64 runner works again by changing the label: the test and version steps run the binary or its tests whenever the target is the runner's own.
- Both builds and `sign` now share Intel capacity; a release takes three macOS jobs at most at once, under the free plan's five.
- When GitHub retires `macos-15-intel`, the arm64 builds go back to an arm64 label, and the x86_64 one needs the reverse cross-compile.
- Tests: `CheckBinaryArch`, `CheckReleaseVersion` and `ReleaseDryRun` in `scripts/test_policy_scripts.py`, with stand-ins for `lipo`, `file` and `rustc`; the dry run on the pull request that brought this record.
