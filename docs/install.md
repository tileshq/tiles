# Installing Tiles on a Mac

Each release ships one installer package for every Mac, `tiles-<tag>-macos.pkg`, beside a tarball per architecture (Apple Silicon and Intel), two prebuilt macOS Homebrew bottles (`tiles-<version>.arm64_<codename>.bottle.tar.gz` and `tiles-<version>.<codename>.bottle.tar.gz`, using the oldest macOS 11 or newer codename Homebrew supports, [ADR-136](adr/ADR-136-release-builds-ship-macos-homebrew-bottles.md)), `SHA256SUMS`, its signature `SHA256SUMS.sig` and `install.sh`. The release workflow (`.github/workflows/release.yml`) builds them all when a `v*` tag is pushed. Releases live on this repository's Releases page ([ADR-059](adr/ADR-059-public-cut.md)). The same workflow's last job pins the [Homebrew formula](#homebrew) and its bottle block to each final release ([ADR-061](adr/ADR-061-release-job-owns-the-formula-bump.md), [ADR-136](adr/ADR-136-release-builds-ship-macos-homebrew-bottles.md)). `scripts/install.sh` and `tiles update` read [tileshq/tiles](https://github.com/tileshq/tiles) unless `TILES_RELEASES_REPO=<owner>/<repo>` names another.

`SHA256SUMS` holds the SHA-256 of the package, each tarball, each Homebrew bottle and `install.sh`. The release job signs it with the Tiles release key, whose private half only the release workflow can read, from the repository's `release` environment, so whoever can upload a file to a release still cannot replace it and `SHA256SUMS` together ([ADR-056](adr/ADR-056-signed-sums-and-weekly-advisories.md)). `install.sh` checks that signature before it trusts `SHA256SUMS`, and [Checking a download by hand](#checking-a-download-by-hand) shows how to check it yourself.

## The package: download, open

1. Open the latest release on the Releases page and download `tiles-<tag>-macos.pkg`.
2. Open it from Downloads. The package is not signed yet, so macOS stops it the first time:
   - macOS 15 or later: choose Done, open System Settings > Privacy & Security, choose Open Anyway beside the package's name, then open it again.
   - macOS 14 or earlier: Control-click the package, choose Open, then Open again.
3. Click through the installer and enter an administrator password. It puts `tiles` in `/usr/local/bin`, which is on every Mac's `PATH`.
4. Terminal opens and runs `tiles setup --auto`, which sets Tiles up for every harness on your `PATH` and for your shell without asking anything, and prints one line of what it set up ([ADR-185](adr/ADR-185-install-and-update-set-tiles-up-without-asking.md)). If no window opened, open Terminal and run `tiles setup`.

What the package cannot do yet ([ADR-035](adr/ADR-035-macos-package-and-tiles-setup.md)):

- It needs the Open Anyway step once per downloaded package until releases are signed with a Developer ID and notarised.
- A managed laptop can refuse unsigned installers outright, or its endpoint security software can delete an unsigned binary as it is written. Then ask IT to allow Tiles, or use `install.sh` if the laptop allows that.
- It needs an administrator password. Without one, use `install.sh`, which installs into your home folder.

## `tiles setup`: every harness in one step

`tiles setup` finds each harness Tiles supports on your `PATH` (Claude Code, Codex, OpenCode and Pi), your shell (zsh, bash or fish), the terminal, and the data login it can see without reading a secret, such as an Omni URL in the Keychain, `TILES_OMNI_URL` or `OMNI_BASE_URL`. A login set only in a Claude Code settings file exists only inside Claude Code, so setup in a terminal does not see it; `tiles run claude` does ([omni.md](omni.md)). It names what it would change and asks once; nothing changes unless you answer `y`. Then it prints one line per step ([ADR-060](adr/ADR-060-setup-prints-a-step-list.md)):

```text
Tiles 0.2.0 setup
  Claude Code    (will configure)
  Codex          (will configure)
  Shell          (will add Tiles to zsh: claude, codex or pi, typed in a new terminal tab, starts with Tiles)
tiles setup --dry-run --verbose lists each change.
Set up Tiles for Claude Code and Codex, and add it to zsh? [y/N] y

  Tiles on PATH  (already set up)
  Terminal       (warp: nothing to set up)
  Claude Code    (configured)
  Codex          (configured)
  OpenCode       (skipped: not on PATH)
  Pi             (already set up)
  Shell          (added Tiles to zsh; open a new terminal tab to use it)
  Omni           (the Keychain names acme.omniapp.co but holds no API key for it; to finish: tiles omni set-key https://acme.omniapp.co; then tiles setup again)
Tiles is installed.
```

In a terminal each line starts with a mark: a green check for a finished step, a dot for a pending one, `-` for a skipped one, `!` for one left to you and a red cross for a failure. Piped, or with `NO_COLOR` set, the words stay the same and the marks go. `tiles setup --verbose` adds each path and each change under its step, and shows what each harness's own command prints; `tiles doctor` shows the paths as well.

On `y` it runs, for each harness, the steps `tiles install <harness>` runs (none for an OpenCode launcher, [surfaces.md](surfaces.md#permanent-install)), and wires the shell: from the next terminal tab, `claude`, `codex`, `opencode` and `pi` typed at the prompt start through `tiles run`, which draws the cards inline ([surfaces.md](surfaces.md#from-your-shell), [ADR-069](adr/ADR-069-shell-starts-a-typed-harness-through-tiles-run.md)). The shell runs the `tiles` that ran setup by its full path. When the folder that holds that `tiles`, such as `~/.local/bin`, is not on `PATH`, setup also writes a small file of its own that puts it there, read by two lines of their own, so `tiles` runs by name from the next terminal tab, and `tiles shell off` leaves them. When that folder is not on your `PATH` as setup runs, its `Shell` line says so before the question (`it also adds /Users/<you>/.local/bin to PATH`), the `Tiles on PATH` line reads `added /Users/<you>/.local/bin to PATH; open a new terminal tab`, and setup still ends `Tiles is installed.`. If you answer `n`, the `Tiles on PATH` line names the line that adds the folder to the startup file of your `$SHELL` instead (`~/.zshrc` for zsh, or the `.zshrc` in `$ZDOTDIR` when that is set; for bash the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile` you have, else `~/.bash_profile`; `fish_add_path` for fish; no file for another shell). Each harness on your `PATH` gets a function, except a `pi` whose `--version` answers as another program, which is left alone; after installing another harness, run `tiles setup` again. A data source's line names the commands that finish it, which need a key or a choice only you have, such as `tiles omni set-key https://<host>` ([omni.md](omni.md)). After those, run `tiles setup` again so each harness gets the data tools and asks before each Tiles tool call; a harness may already ask because of an Omni login Tiles could not read ([omni.md](omni.md#approving-omni-calls)).

Running it again changes nothing and prints the same list with `(already set up)` and `Shell (already set up in zsh)`. `tiles setup --dry-run` prints the list and changes nothing; `tiles setup --yes` answers for a script. `tiles setup --auto` changes what `--yes` changes, reads nothing from the keyboard, and prints one line of what it set up in place of the list, after a line for any step that failed or was left to you; `install.sh`, `tiles update` and the package run it, so installing or updating asks nothing ([ADR-185](adr/ADR-185-install-and-update-set-tiles-up-without-asking.md)). A harness installed later shows up in `tiles doctor` as `setup: Tiles is not set up, or is out of date, for <harness>; run tiles setup`; for Claude Code, doctor reads its registration from `~/.claude.json`, or from `.claude.json` in `CLAUDE_CONFIG_DIR` when that is set, and starts nothing. `tiles setup` leaves alone an OpenCode `config.json` or a Codex approval setting of your own, as `tiles install` does, and says so.

When Claude Code already has a user-scope `tiles` server that runs another `tiles`, such as `~/.local/bin/tiles` from an earlier `install.sh`, its line reads `Claude Code (set up with another tiles, /Users/<you>/.local/bin/tiles; Tiles will replace it)`, and on `y` setup runs `claude mcp remove tiles --scope user` and then `claude mcp add` ([ADR-039](adr/ADR-039-setup-replaces-a-stale-claude-code-server.md)). If the remove fails it adds nothing and its line names the two commands to run yourself. A `tiles` server in a project's or a folder's Claude Code config, or one that sets variables of your own, is named with the commands that replace it and left as it is.

An earlier `install.sh` leaves its own copy in `~/.local/bin`, and when that folder comes first on your `PATH` a terminal keeps running the old `tiles`. `tiles setup` gives every other `tiles` on your `PATH` a line with its version, and offers to move one that comes before it aside ([ADR-035](adr/ADR-035-macos-package-and-tiles-setup.md)):

```text
Tiles 0.2.0 setup
  Claude Code    (will configure)
  Other tiles    (/Users/<you>/.local/bin/tiles, version 0.1.2, is older than this one and ahead of it on PATH; Tiles will move it aside, to tiles-0.1.2-old beside it)
tiles setup --dry-run --verbose lists each change.
Set up Tiles for Claude Code? [y/N] y
Move /Users/<you>/.local/bin/tiles aside, to /Users/<you>/.local/bin/tiles-0.1.2-old? [y/N] y

  Tiles on PATH  (already set up)
  Other tiles    (moved /Users/<you>/.local/bin/tiles aside, to /Users/<you>/.local/bin/tiles-0.1.2-old; open a new terminal tab to run this one)
  ...
```

It renames the old copy and never deletes it; delete `tiles-0.1.2-old` yourself once the new one works. It offers only for a copy older than itself, or one whose version it cannot read; a newer copy that comes first is named as newer and left. A file called `tiles` that cannot run is passed over, as your shell does. It asks only in a terminal and only for a file you own: without a terminal, with `--yes` or `--dry-run`, or when you answer `n`, it prints the `mv -n` command to run yourself, and a copy owned by another user is named with `sudo mv -n`. While that copy stays ahead, the closing line reads `Not yet: see the Other tiles line, then ...`. `tiles doctor` prints the same command on one line while the old copy comes first. When the `tiles` you run is the older one and a newer one is later on your `PATH`, `tiles setup` and `tiles doctor` say so and name the command that brings the newer one forward, `run: <newer path> setup`.

## `install.sh`: no administrator, or a script

`install.sh` installs `tiles` to `~/.local/bin`. When that folder is not on your `PATH` and your `$SHELL` is zsh, bash or fish, it says so in one line, `PATH (~/.local/bin is not on PATH yet; tiles setup below adds it)`, and the `tiles setup --auto` it runs next adds it; for another shell it says to add the folder in your shell's startup file. It needs only `curl` and the `ssh-keygen` every Mac ships: it finds the latest release, downloads the tarball for this Mac's architecture, `SHA256SUMS` and `SHA256SUMS.sig` over HTTPS, checks the signature against the release key it pins, and then checks the tarball against `SHA256SUMS`. Each download gives up when it has not connected in 10 seconds or has moved less than 1 KB a second for 30 seconds, and the small files (the latest release's tag, `SHA256SUMS` and its signature) also when they take longer than 2 minutes in all, so a stalled connection ends the script with a line that says what it could not read or download; the release list and the tarball have no total limit, so a slow but steady link finishes them. Download `install.sh` from the latest release, check it as [below](#checking-a-download-by-hand), then:

```sh
sh install.sh
```

Or pipe it from the latest release, which skips checking the script itself; it still checks the signature and the tarball, and asks nothing:

```sh
curl -fsSL https://github.com/tileshq/tiles/releases/latest/download/install.sh | sh
```

Run again, the same line first reads the latest release's tag, once. When the `tiles` a terminal runs already is that release, and so is either Homebrew's `tiles`, with Homebrew's `bin` on your `PATH` and no `~/.local/bin/tiles` of your own beside it, or, with no Homebrew `tiles`, a `~/.local/bin/tiles` beside it, it prints one line, `tiles at <path> is already <version>, the latest release; nothing to do`, and stops: no download, no `brew` and no setup, so it touches no shell line ([ADR-186](adr/ADR-186-an-update-at-the-latest-release-runs-nothing-and-brew-updates-only-tiles-tap.md)). Otherwise it updates Tiles: it replaces `~/.local/bin/tiles` in place and its `Tiles` line says from which version, as in `Tiles (updated /Users/<you>/.local/bin/tiles from 0.3.1, tiles 0.3.2 ...)`. It writes the new binary beside the old one first and puts it over the old one only once it runs and prints the release's version, so when macOS stops the new one, or the disk fills, your old `tiles` is kept as it was and the script says so. Stopped with Ctrl-C before the new one is in place, it also leaves your old `tiles` as it was, with nothing beside it. A `tiles` there newer than the latest release is kept byte for byte, `Tiles (kept <path>, tiles <version>, newer than the latest release <release>; nothing was replaced)`; an older release you name with a tag or `TILES_ARCHIVE` is installed, and the line says `Tiles (downgraded <path> from <version> to <release>, the older release you named)`, never `updated`. When Homebrew has Tiles (`brew install tileshq/tap/tiles`) and Homebrew's `bin` is on your `PATH`, it installs nothing beside it: unless Homebrew's `tiles` already is the latest release, it brings Tiles' tap alone up to date and runs `brew upgrade tileshq/tap/tiles` with Homebrew's own auto-update off, then moves an older `~/.local/bin/tiles` of yours aside, renamed `tiles-<version>-old` and never deleted, and names the `tiles` a terminal now runs, so one `tiles` is left on your `PATH`. One newer than Homebrew's means Homebrew's tap is behind the release: it stays, so two are left until the tap has that release, the line says so and that `brew upgrade tileshq/tap/tiles` then brings Homebrew's level, and setup runs with the `tiles` a terminal runs ([ADR-178](adr/ADR-178-one-command-updates-tiles-however-it-was-installed.md)). It never needs `gh` or a GitHub account. Every run ends with the one command for next time, `Next time: tiles update`.

Pass a tag to pin one: `sh install.sh v0.1.0`; a tag, `TILES_BIN_DIR` or `TILES_ARCHIVE` installs that `tiles` in place even when Homebrew has Tiles. `TILES_RELEASES_REPO=<owner>/<repo>` reads another GitHub repository's releases. To install from files you downloaded, download `tiles-<tag>-aarch64-apple-darwin.tar.gz` (Apple Silicon) or `tiles-<tag>-x86_64-apple-darwin.tar.gz` (Intel), `SHA256SUMS`, `SHA256SUMS.sig` and `install.sh` from the release page in a browser, then:

```sh
TILES_ARCHIVE=~/Downloads/tiles-v0.1.0-aarch64-apple-darwin.tar.gz \
TILES_SUMS=~/Downloads/SHA256SUMS sh ~/Downloads/install.sh
```

The script reads the signature from `SHA256SUMS.sig` beside `SHA256SUMS`. Whenever the signature does not check out, it prints one line and installs nothing. With no `SHA256SUMS.sig` beside `SHA256SUMS` it prints `tiles: no signature <path> for <sums>; download SHA256SUMS.sig from the same release beside it; not installed`; when a release has no `SHA256SUMS.sig` to download, `tiles: cannot download <url>/SHA256SUMS.sig, the signature of SHA256SUMS, so its checksums cannot be trusted; not installed`; and for a signature the release key did not make, one for another namespace, or a `SHA256SUMS` changed after signing, `tiles: SHA256SUMS is not signed by the Tiles release key; not installed`. It has no switch to skip the check. Releases published before signing began have no `SHA256SUMS.sig`; install one of those with the `install.sh` from its own release. The script refuses an archive whose checksum does not match. It removes the quarantine flag a browser download carries from the binary it installs, and says `installed` only when `tiles --version` runs and prints a version. When macOS stops the binary anyway, it says so, names Gatekeeper and endpoint security software, and points to System Settings > Privacy & Security. Then, once it installed, updated or upgraded Tiles, in a terminal or from a script, piped from curl or not, it runs `tiles setup --auto` with nothing to read: it sets Tiles up for every harness on your `PATH` and for zsh, bash or fish as `tiles setup --yes` would, asks nothing, and prints one line of what it set up and what it pointed at the new `tiles`, such as `Set up Tiles for Pi, and in zsh and bash; pointed Claude Code at /opt/homebrew/bin/tiles; open a new terminal tab to use it.`, or `Nothing to set up: ...` when everything already was ([ADR-185](adr/ADR-185-install-and-update-set-tiles-up-without-asking.md)). A harness not on your `PATH` gets nothing. `tiles shell off` takes the shell lines out again and keeps them out: after it, `tiles setup --auto` sets the harnesses up but adds no shell line, and its line ends `The shell stays off, as tiles shell off left it; tiles shell on wires it.`, so no run of this line puts them back until `tiles shell on` ([ADR-192](adr/ADR-192-tiles-shell-off-stays-off-until-tiles-shell-on.md)). A `tiles` from before `--auto`, from an older tag, runs `tiles setup --yes`. It prints one line per step, as `tiles setup` does ([ADR-060](adr/ADR-060-setup-prints-a-step-list.md)).

## Homebrew

```sh
brew install tileshq/tap/tiles
tiles setup
```

From v0.3.1 on, each release attaches two prebuilt macOS Homebrew bottles (`tiles-<version>.arm64_<codename>.bottle.tar.gz` for Apple Silicon and `tiles-<version>.<codename>.bottle.tar.gz` for Intel, using the oldest macOS 11 or newer tag Homebrew supports at release time) and lists them in the signed `SHA256SUMS` ([ADR-136](adr/ADR-136-release-builds-ship-macos-homebrew-bottles.md)). The formula in [tileshq/homebrew-tap](https://github.com/tileshq/homebrew-tap) pours the bottle for this Mac's architecture instead of building from source, so it skips Homebrew's checks for outdated Command Line Tools, while keeping the architecture tarballs and their SHA-256s for `--build-from-source` or when no bottle tag matches. The release workflow takes both tarball hashes and both bottle hashes from the release's `SHA256SUMS` after checking its signature and confirming the bottles are present on the release, rewrites the formula and its `bottle do` block, and pushes the update as its last job ([ADR-061](adr/ADR-061-release-job-owns-the-formula-bump.md)), so `brew upgrade tileshq/tap/tiles` moves existing Homebrew installs onto prebuilt bottles with no extra step. A prerelease tag never moves the formula.

On Apple Silicon, pouring the bottle needs neither Xcode nor Command Line Tools. On Intel Macs, Homebrew still requires Command Line Tools to be installed for `codesign` on any install, bottle or not, so install them with `xcode-select --install` if Homebrew asks; its build-from-source check for outdated Command Line Tools does not apply to a bottle.

## Checking a download by hand

The release key's public half, also pinned in `install.sh`:

```text
ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICTAXI/S0IzAEta5wxbzyV/4h7hXUcz5Db8gD5OnKp5I tiles-release
```

Its fingerprint is `SHA256:YFAW2h5ejCHXIXfesiMBPviN1ZSHN7OplGiuVal3W3M`. With `SHA256SUMS`, `SHA256SUMS.sig` and the files you downloaded in one folder, run, with nothing to install first:

```sh
cd ~/Downloads
printf 'tiles-release namespaces="tiles-release" %s\n' \
  'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICTAXI/S0IzAEta5wxbzyV/4h7hXUcz5Db8gD5OnKp5I tiles-release' > tiles-release.allowed
ssh-keygen -Y verify -f tiles-release.allowed -I tiles-release -n tiles-release -s SHA256SUMS.sig < SHA256SUMS
shasum -a 256 -c --ignore-missing SHA256SUMS
```

`ssh-keygen` prints one line that starts `Good "tiles-release" signature for tiles-release` and ends with the fingerprint above; anything else means `SHA256SUMS` did not come from the release workflow, so delete the downloads. `shasum` prints `<file>: OK` for each file you have; a `FAILED` line means that file changed after the release was made. This covers `tiles-<tag>-macos.pkg` too, which `install.sh` never reads.

`install.sh` runs before anything has checked it, so check it first. The `install.sh` this page describes has this SHA-256, which `shasum -a 256 install.sh` prints:

```text
389dd411b2993db3c50053a9281552d9a12869aba441fed727592fb9a2362441
```

The signed `SHA256SUMS` lists it as well, so the commands above check it the same way for any release.

### Key change

The key above signs releases from v0.3.0 on ([ADR-124](adr/ADR-124-releases-from-v0-3-0-sign-with-a-new-key.md)). Releases before v0.3.0 were signed with an earlier key, fingerprint `SHA256:PoJflLMy3GoOM5xsIUXgQFQUn8hCPW4GKA0DTpUNeDQ`; check one of those with the key that release's own `docs/install.md` prints. An `install.sh` saved from a release before v0.3.0 pins the earlier key, so it refuses v0.3.0 and later with `tiles: SHA256SUMS is not signed by the Tiles release key; not installed` and installs nothing: use the `install.sh` of the release you install. A statement signed with the earlier key and naming this one follows after the v0.3.0 release; this section will say where to find it and how to check it.

### Where the key is kept

The key's private half is a secret of the release workflow, which only release tags reach. The key above has no other copy, so a move of the repository that publishes Tiles would still change it. From the next key on, one maintainer also keeps an offline copy of each key, so the key stays the same when that repository moves ([ADR-133](adr/ADR-133-release-keys-keep-an-offline-escrow-copy.md)). When a key does change, this section names the new key; when the old key was not exposed, it signs a statement naming the new one, and when it was, this section names it as withdrawn.

## Then

```sh
tiles --version     # tiles 0.1.1: the release tag, without its v
tiles check         # one pass or fail line per check of how cards draw here
tiles doctor        # terminal, route, harnesses and their versions, Omni setup, the update check
```

Then open a new terminal tab and type `claude`, `codex`, `opencode` or `pi` as usual; `tiles run pi` starts the same session in a shell `tiles setup` did not wire.

The release job stamps the tag into the binary and stops when `tiles --version` does not print it ([ADR-025](adr/ADR-025-warp-cell-size-rows-and-laptop-check.md)); a build made outside the release job prints 0.0.0.

## Updating

One command updates Tiles, however it was installed: `tiles update` ([ADR-178](adr/ADR-178-one-command-updates-tiles-however-it-was-installed.md)). A `tiles` from v0.3.2 or earlier has an older `tiles update`; update it once with the `install.sh` line above, which does the same, and from then on run `tiles update`.

`tiles update` first reads the latest release's tag from where the public release page redirects, once. A `tiles` that already is that release prints one line, `tiles is already <version>, the latest release; nothing to do`, or, for Homebrew's, `tiles at <path> is already <version>, the latest release; nothing to do`, and runs nothing else: no `gh`, `brew`, `cargo` or download. When another copy of Tiles' own still needs moving aside, the line ends `no update needed` (`no brew upgrade needed` for Homebrew's) instead, and a line names each copy moved ([ADR-186](adr/ADR-186-an-update-at-the-latest-release-runs-nothing-and-brew-updates-only-tiles-tap.md)).

When Homebrew has Tiles, running or later on your `PATH`, and its `tiles` is older than the latest release, `tiles update` runs `brew upgrade tileshq/tap/tiles` in your terminal instead of writing a second copy to `~/.local/bin`, and says which version Homebrew's `tiles` is then. It first brings Tiles' tap alone up to date, a fast-forward of that one clone, and turns Homebrew's own auto-update off for the upgrade, so `brew` fetches no other tap and does not update itself; the pull's `ssh`, unless `GIT_SSH_COMMAND`, the tap's `core.sshCommand` or `GIT_SSH` names your own, is `ssh -o BatchMode=yes`, so it fails at once rather than ask for a passphrase; a tap with a commit of your own, or one whose pull fails or takes longer than a minute, is left as it is, and `brew` then updates as it always does. Tiles tells Homebrew's `tiles` by where it really is, in Homebrew's Cellar. `tiles update --check` and the daily notice name that command, as in `Tiles v0.1.5 is available; run brew upgrade tileshq/tap/tiles`. Homebrew installs the latest release only, so a tag is refused there; `TILES_BIN_DIR` names a folder of your own to update in place instead.

Then it leaves one `tiles` on your `PATH`. Another copy at `~/.local/bin/tiles` (or `$TILES_BIN_DIR/tiles`), the place `install.sh` writes, that is your file and prints a `tiles` version, is moved aside, renamed `tiles-<version>-old` beside itself and never deleted, once the `tiles` it keeps is on your `PATH`. Any other copy, such as Homebrew's while you update in place, cargo's, one in a folder Tiles never writes, or one owned by another user, is named with the command that takes it off your `PATH`. The last line names the `tiles` a terminal runs:

```text
Homebrew keeps this machine's tiles, /opt/homebrew/bin/tiles; running brew upgrade tileshq/tap/tiles
...
tiles at /opt/homebrew/bin/tiles is version 0.3.3
moved the other tiles, /Users/<you>/.local/bin/tiles, version 0.3.1, aside to /Users/<you>/.local/bin/tiles-0.3.1-old
a terminal runs /opt/homebrew/bin/tiles, version 0.3.3
open a new terminal tab, or run hash -r, so the shell forgets the old one
```

When Homebrew's tap is behind the release, so `brew upgrade` leaves Homebrew's `tiles` older than the copy at `~/.local/bin/tiles`, that copy stays and keeps running, the line says Homebrew's is behind it and that `brew upgrade tileshq/tap/tiles` brings it level once the tap has that release, and nothing is pointed at the older one. Until then `tiles check` and `tiles doctor` say the same, never `brew uninstall`: once the tap has that release, `brew upgrade tileshq/tap/tiles`, or `tiles update`, which runs it, brings Homebrew's level, and `tiles update` then leaves one. When `tiles update` installs nothing and runs from a folder off your `PATH`, beside another `~/.local/bin/tiles`, it leaves the copies and Tiles' shell scripts as they are.

When it installed a release, moved a copy aside or ran from another `tiles` than the one it keeps, it then runs the kept one's `tiles setup --auto`, which sets every harness on your `PATH` and your shell up with it, points a harness still set up with the old one at it, asks nothing and reads nothing, and its one line comes last ([ADR-185](adr/ADR-185-install-and-update-set-tiles-up-without-asking.md)). With nothing to install it sets up only a harness found since, one on your `PATH` that Tiles is not set up for, such as Codex installed after Tiles, which it tells from the harnesses' own files without starting them: it runs `tiles setup --auto --tools`, which sets the harnesses up, prints one line such as `Set up Tiles for Codex.`, and never adds the shell lines back, so lines you took out, by hand or with `tiles shell off`, stay out across such updates. An update that installs a release, moves a copy aside or runs from another `tiles` runs `tiles setup --auto`, as `install.sh` does when it installs or upgrades Tiles and as the package's first run does: that adds back lines you took out by hand, but not after `tiles shell off`, which keeps them out until `tiles shell on` ([ADR-192](adr/ADR-192-tiles-shell-off-stays-off-until-tiles-shell-on.md)). With nothing new it runs no setup and prints nothing more. `tiles check` fails a `tiles on PATH:` line while another `tiles` is on your `PATH`, naming the one a terminal runs and, for a copy `tiles update` would leave, the command that moves it; `tiles doctor` names each other copy.

A `tiles` cargo installed, at `~/.cargo/bin/tiles` (or `$CARGO_HOME/bin/tiles`, or under a `cargo install --root`), updates with cargo. `tiles update` run from it finds the release (the tag you name, else the latest) and, unless this `tiles` already reports it, runs `TILES_VERSION=X.Y.Z cargo install --locked --force --git https://github.com/tileshq/tiles --tag vX.Y.Z --root <root> tiles-cli` in your terminal with the `cargo` on your `PATH`, where `<root>` is cargo's home (`$CARGO_HOME`, by default `~/.cargo`) for a `tiles` in its `bin`, even a `bin` that links elsewhere, and the folder that holds the `bin` of a `cargo install --root` copy, so the build reports that release and replaces that same copy, then prints `tiles at <path> is version X.Y.Z` and leaves one `tiles` on your `PATH` as above, keeping cargo's. It writes nothing to `~/.local/bin`, so no second copy appears. When `cargo` is not on your `PATH`, cannot start or fails, nothing else changes and it exits 1 with one line naming that command, and when cargo finishes but that copy does not then report the release it exits 1 saying so and naming the same commands: that command, or, to switch to the release build, `TILES_BIN_DIR=~/.local/bin tiles update vX.Y.Z` (with `--allow-older` when that release is older than this `tiles`), which installs that release build in `~/.local/bin` from this `tiles`, then `cargo uninstall --root <root> tiles-cli`, so a `tiles` is left once cargo's is gone. A `cargo install --root ~/.local` copy is the very `~/.local/bin/tiles` the release build goes to, and `cargo uninstall` deletes it whatever it then holds, so for it the switch is `cargo uninstall --root <root> tiles-cli` first, then `curl -fsSL https://github.com/tileshq/tiles/releases/download/vX.Y.Z/install.sh | sh -s vX.Y.Z`. A release archive downloaded by hand that it would install is refused with nothing changed, since cargo's `tiles` rebuilds with cargo: unset `TILES_ARCHIVE` and `TILES_SUMS` to rebuild it with cargo, or also set `TILES_BIN_DIR=~/.local/bin` to install the archive there, then run `cargo uninstall --root <root> tiles-cli` (for a `~/.local` root, `cargo uninstall --root <root> tiles-cli` first, then that release's `install.sh` piped to `TILES_ARCHIVE=<archive> TILES_SUMS=<sums> sh`); one of the release this `tiles` already is reads `tiles is already X.Y.Z; nothing to do`. On a machine Tiles ships no release build for, such as Linux, it runs the same cargo command, those lines name only that command, and `TILES_ARCHIVE` is refused because there is no release archive to install. `tiles update --check` and the daily notice say `run tiles update`. When another `tiles` is cargo's, `tiles update`, `tiles check` and `tiles doctor` name `cargo uninstall --root <root> tiles-cli` for it, never an `mv` of a file cargo keeps a record of.

A `tiles` the package installed updates by the next package: download `tiles-<tag>-macos.pkg` from the latest release and open it. `tiles update` run from `/usr/local/bin/tiles` says so instead of writing a second copy to `~/.local/bin`, or, when it already is the latest release, prints `tiles is already <version>, the latest release; nothing to do`; `tiles update --check` and the daily notice name the package, as in `Tiles v0.1.5 is available; download tiles-v0.1.5-macos.pkg from its release and open it`.

A `tiles` that `install.sh` installed updates in place:

```sh
tiles update --check   # Tiles v0.1.5 is available; run tiles update
tiles update           # updated tiles from 0.1.4 to 0.1.5 at /Users/<you>/.local/bin/tiles
tiles update v0.1.4 --allow-older   # one tag, older than the installed one
```

`tiles update` needs no account. It downloads the latest release, or the tag you name, from the public Releases page over HTTPS with macOS's own `/usr/bin/curl`, at the URLs `install.sh` uses; with `gh` signed in, it downloads through `gh` instead. When neither can reach the release, such as on a network that blocks GitHub, it prints the steps for a download by hand: open the release page in a browser, download the archive for this Mac, `SHA256SUMS` and `SHA256SUMS.sig` into one folder, then run

```sh
TILES_ARCHIVE=~/Downloads/tiles-v0.1.5-aarch64-apple-darwin.tar.gz \
TILES_SUMS=~/Downloads/SHA256SUMS tiles update
```

Either way it first checks `SHA256SUMS.sig` against the release key `install.sh` pins, with macOS's own `/usr/bin/ssh-keygen`, then the archive against `SHA256SUMS` ([ADR-129](adr/ADR-129-tiles-update-checks-the-release-key-signature.md)). By hand it reads the signature from `SHA256SUMS.sig` beside `SHA256SUMS`. A missing signature, one the release key did not make, or a mismatch refuses the update in one line, with nothing run and nothing replaced: `tiles: SHA256SUMS is not signed by the Tiles release key; nothing was replaced`. It has no switch to skip the check. Once both checks pass, it removes the quarantine flag a browser download carries, so no `xattr` step is needed. A `tiles` from v0.3.0 or earlier does not check the signature; to be sure of a release before updating one of those, check its `SHA256SUMS` as [above](#checking-a-download-by-hand). It writes the new binary beside `~/.local/bin/tiles` (or `$TILES_BIN_DIR/tiles`), runs its `--version`, and renames it over in one step. It refuses an older release unless you pass `--allow-older`, and tells you when `~/.local/bin` is not on your `PATH`, with the line for your shell's startup file (`~/.zshrc` for zsh, or the `.zshrc` in `$ZDOTDIR` when that is set; for bash the first of `~/.bash_profile`, `~/.bash_login` and `~/.profile` that exists, else `~/.bash_profile`; `fish_add_path` for fish; for another shell, only that it goes in your shell's startup file). When the shell scripts `tiles setup` wrote run a `tiles` at another path, it points them at the one it wrote and says so. After an update, the first harness you start through Tiles, or `tiles doctor`, brings a script an older Tiles wrote up to date, for the same harnesses, so a new terminal tab finds `tiles`. `TILES_RELEASES_REPO=<owner>/<repo>` reads releases from another repository, for `tiles update`, the daily check and `install.sh`.

At most once a day, `tiles run` and `tiles doctor` ask GitHub whether a newer release exists and print one line before the harness starts and again after it exits: `Tiles v0.1.5 is available; run tiles update`. A harness typed at a wired prompt does not wait for that answer; the line shows on a later launch once the check has saved it. The check is one anonymous request to `api.github.com` carrying only `User-Agent: tiles/<version>` and `Accept: application/json` ([ADR-032](adr/ADR-032-update-command-and-harness-versions.md)). `TILES_UPDATE_CHECK=off` (or `0`, `false`, `no`) turns the check off, and `tiles doctor` shows the value it read and how long ago the check last ran. Tiles never updates itself; only `tiles update`, `brew upgrade tileshq/tap/tiles` or a newer package replaces the binary.

`tiles run` also names a harness version Tiles was not proved on, before the harness starts and again after it exits: `Tiles was proved on Claude Code 2.1.354, and this is 2.2.0; if a card misdraws, run tiles check`. From a wired prompt it prints that line only when the harness has already answered `--version`, so the harness never waits on it. `tiles check` fails that harness's `version:` line, and `tiles doctor` prints each harness's version beside the newest one Tiles was proved on.

## Nightly builds

Besides releases, the release workflow publishes nightly builds of `main`, for testing what comes next. Until `install.sh` on `main` pins the nightly key, no nightly is published, and `tiles update --channel nightly` finds nothing newer than the latest release. A nightly is a prerelease named `v<X.Y.Z>-nightly.<date>.<run>`, where X.Y.Z is the patch after the latest release, so it sorts above that release and below the next one. One is made after each merge to `main`, once that commit's Linux checks pass; its macOS tests may still be running then, and a nightly they fail is withdrawn, the next one superseding it ([release.md](release.md#nightly)). Nightlies carry what is not in a release yet, may break, and are only for a `tiles` that `install.sh` installed; the newest 20 are kept.

Nothing reaches a nightly unless you ask for it: `tiles update`, `install.sh` and the daily notice never name a nightly on the stable track. To follow nightlies, with a `tiles` that `install.sh` installed:

```sh
tiles update --channel nightly   # installs the newest nightly, and follows nightlies from then on
tiles update                      # then: the newest nightly, or a release newer than it
tiles update --channel stable    # back to the latest release, even when it is older than the nightly
```

or install one straight away with `curl -fsSL https://github.com/tileshq/tiles/releases/download/<tag>/install.sh | sh -s nightly`, where `<tag>` is any nightly's name from the [releases page](https://github.com/tileshq/tiles/releases): a nightly's own `install.sh` pins the nightly key, which the latest release's may not yet. The track is kept in `update-track` in Tiles' state folder (`$TILES_STATE_DIR`, else `$XDG_STATE_HOME/tiles`, else `~/.local/state/tiles`), and `tiles doctor` says when you are on it. A `tiles` from Homebrew, cargo or the package refuses the nightly track and names the commands that switch it to an `install.sh` install first, ending with that line. A `tiles` or `install.sh` from a release made before nightlies existed knows neither `--channel` nor `nightly`, and one from a release whose `install.sh` pins no nightly key refuses every nightly, since it cannot check one's signature; until a newer release ships, take a nightly with the `install.sh` on that nightly's own release page, as above. Such a `tiles` on the nightly track says so, with that line for the nightly filled in, `curl -fsSL https://github.com/tileshq/tiles/releases/download/v<nightly>/install.sh | sh -s v<nightly>`, or `tiles update --channel stable` for the latest release (`install.sh` with no tag), in its daily notice and `tiles update --check`, and when `tiles update` or `install.sh` refuses the nightly; a newer release is still announced with `run tiles update`.

Each nightly's `SHA256SUMS` is signed with the Tiles nightly key under the namespace `tiles-nightly`, a key of its own that `install.sh` pins beside the release key. A nightly signed with the release key, or a release signed with the nightly key, is refused. `tiles update` and `install.sh` check it the same way as a release's; to check one by hand, run the commands [above](#checking-a-download-by-hand) with `tiles-nightly` in place of `tiles-release` and the nightly key's public half from `install.sh`'s `nightly_signing_key` line.

Once nightlies are published, a release made by the current release workflow is a fresh build of the commit of a nightly that was run first ([release.md](release.md), [ADR-229](adr/ADR-229-nightly-builds-are-opt-in-prereleases-and-a-release-promotes-one-that-ran.md)).

## Removing it

First run `tiles shell off`, which takes the two lines `tiles setup` added for the harnesses out of your shell's startup files and deletes Tiles' shell scripts. It leaves what keeps `tiles` on your `PATH`: if `tiles setup` put its folder there, delete the two lines that start `# Added by tiles setup to put tiles on PATH` from those startup files, and `~/.config/tiles/path.sh` and `~/.config/fish/conf.d/tiles-path.fish`. For a Homebrew install: `brew uninstall tiles`. For a package install: `sudo rm /usr/local/bin/tiles && sudo rm -r /usr/local/share/tiles && sudo pkgutil --forget io.github.tileshq.tiles`. For an `install.sh` install: `rm ~/.local/bin/tiles`. Then remove Tiles from each harness: `claude mcp remove tiles --scope user`, `codex mcp remove tiles`, and the files [surfaces.md](surfaces.md) lists for Pi and OpenCode.
