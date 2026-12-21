# PR 146 clean-room macOS test (`tiles-install-test-no-color`)

## Commit and machine

- Branch resolved: `tiles-install-test-no-color`
- Full commit SHA tested: `17346643b3aa0e7c18cfdc8548ae972a45a37eb1`
- Scratch branch: `scratch/grok-mac-pr146`
- macOS: ProductName macOS, ProductVersion 26.6.2, BuildVersion 25G83
- Kernel: Darwin 25.6.0, arm64 (Apple Silicon)
- Host: Apple-Virtual-Machine-1.local
- Default `HOME`: `/Users/lume`
- VM login environment set `NO_COLOR=1` in both Terminal.app and the agent shell

`git ls-remote origin refs/heads/tiles-install-test-no-color` returned:

```
17346643b3aa0e7c18cfdc8548ae972a45a37eb1	refs/heads/tiles-install-test-no-color
```

The SHA starts with `17346643`. The working tree was checked out at that exact commit.

## Commands

- Command 1: `env -u NO_COLOR sh scripts/test_install.sh`
- Command 2: `NO_COLOR=1 sh scripts/test_install.sh`

All 4 runs were expected to exit 0. All 4 did.

## Terminal.app (real TTY)

Terminal.app opened a real window. The runs used `/dev/ttys004` with `TERM=xterm-256color`, stdin TTY yes, stdout TTY yes.

| Run | Command | Exit code | Log |
| --- | --- | --- | --- |
| Terminal command 1 | `env -u NO_COLOR sh scripts/test_install.sh` | 0 | `logs/terminal-cmd1-no-color-unset.log` |
| Terminal command 2 | `NO_COLOR=1 sh scripts/test_install.sh` | 0 | `logs/terminal-cmd2-no-color-1.log` |

### Terminal command 1 last 20 lines of output

The test printed one line:

```
install.sh: good archive installs, the PATH hint names the startup file of the shell in SHELL, tampered archive refused, SHA256SUMS rewritten under an old signature, signed by another key or namespace, or unsigned is refused in one line (locally and from a release), install.sh pins the release key, docs/install.md pins the key and the script's hash, quarantine removed, a binary that does not run is refused, tiles setup runs in a terminal, piped into sh too, and is named otherwise, curl reads only the releases repository, TILES_RELEASES_REPO or TILES_REPO over HTTPS and gh is never called, and a bad tag or a failed download installs nothing
```

### Terminal command 2 last 20 lines of output

The test printed one line:

```
install.sh: good archive installs, the PATH hint names the startup file of the shell in SHELL, tampered archive refused, SHA256SUMS rewritten under an old signature, signed by another key or namespace, or unsigned is refused in one line (locally and from a release), install.sh pins the release key, docs/install.md pins the key and the script's hash, quarantine removed, a binary that does not run is refused, tiles setup runs in a terminal, piped into sh too, and is named otherwise, curl reads only the releases repository, TILES_RELEASES_REPO or TILES_REPO over HTTPS and gh is never called, and a bad tag or a failed download installs nothing
```

## Non-terminal shell (`TERM=dumb`, non-TTY)

The agent shell reported `tty=not a tty`, `TERM=dumb`, stdin TTY no, stdout TTY no. Each command ran with stdin redirected from `/dev/null` and stdout/stderr redirected to the log.

| Run | Command | Exit code | Log |
| --- | --- | --- | --- |
| Dumb command 1 | `TERM=dumb env -u NO_COLOR sh scripts/test_install.sh` | 0 | `logs/dumb-cmd1-no-color-unset.log` |
| Dumb command 2 | `TERM=dumb NO_COLOR=1 sh scripts/test_install.sh` | 0 | `logs/dumb-cmd2-no-color-1.log` |

### Dumb command 1 last 20 lines of output

The test printed one line:

```
install.sh: good archive installs, the PATH hint names the startup file of the shell in SHELL, tampered archive refused, SHA256SUMS rewritten under an old signature, signed by another key or namespace, or unsigned is refused in one line (locally and from a release), install.sh pins the release key, docs/install.md pins the key and the script's hash, quarantine removed, a binary that does not run is refused, tiles setup runs in a terminal, piped into sh too, and is named otherwise, curl reads only the releases repository, TILES_RELEASES_REPO or TILES_REPO over HTTPS and gh is never called, and a bad tag or a failed download installs nothing
```

### Dumb command 2 last 20 lines of output

The test printed one line:

```
install.sh: good archive installs, the PATH hint names the startup file of the shell in SHELL, tampered archive refused, SHA256SUMS rewritten under an old signature, signed by another key or namespace, or unsigned is refused in one line (locally and from a release), install.sh pins the release key, docs/install.md pins the key and the script's hash, quarantine removed, a binary that does not run is refused, tiles setup runs in a terminal, piped into sh too, and is named otherwise, curl reads only the releases repository, TILES_RELEASES_REPO or TILES_REPO over HTTPS and gh is never called, and a bad tag or a failed download installs nothing
```

## Exit codes

| # | Environment | Command | Exit code |
| --- | --- | --- | --- |
| 1 | Terminal.app TTY | `env -u NO_COLOR sh scripts/test_install.sh` | 0 |
| 2 | Terminal.app TTY | `NO_COLOR=1 sh scripts/test_install.sh` | 0 |
| 3 | `TERM=dumb` non-TTY | `env -u NO_COLOR sh scripts/test_install.sh` | 0 |
| 4 | `TERM=dumb` non-TTY | `NO_COLOR=1 sh scripts/test_install.sh` | 0 |
