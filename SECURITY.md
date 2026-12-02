# Security

## Report a problem

Use [private vulnerability reporting](https://github.com/tileshq/tiles-next/security/advisories/new). Only you and the maintainers see it.

Include the Tiles version (`tiles --version`), your terminal and coding tool, the steps or input, and what an attacker gains and needs first.

You get an answer within three working days. We agree a date with you, fix in private, release, then publish the advisory with your name if you want it.

## Supported versions

The latest release.

## In scope

- Text from a model, a data row, a file or a terminal reply that reaches your terminal unsanitised.
- A credential or a data value in a log, an error, a tool result or a saved file where [docs/privacy.md](docs/privacy.md) says it is not.
- A connection the list below does not name.
- A release file, checksum or signature that can be replaced.
- A card from one session shown in another.

## Not in scope

- What a model with an unrestricted shell can read as you. Your coding tool's approvals control that.
- Faults in a terminal, a coding tool or a dependency, unless Tiles makes them worse. Report those to their maintainers.
- Code already running as your user.

## What Tiles sends

Nothing but the requests you configure, and one daily update check, an anonymous `GET` to `api.github.com` that `TILES_UPDATE_CHECK=off` stops. No telemetry, no crash reports. CI refuses a crate that would add one.

## Check a download

Each release has `SHA256SUMS` and its signature. [docs/install.md](docs/install.md#checking-a-download-by-hand) shows how to check them.
