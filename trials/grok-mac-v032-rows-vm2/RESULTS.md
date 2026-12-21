# Tiles v0.3.2 macOS cloud test VM2 — rows 69, 72, 74

- Repo: https://github.com/tileshq/tiles
- SHA: `00126bb009f297ed59c68fbef5e5876f22bb2e4c`
- VM: macOS 26.6.2 (25G83), arm64
- Main build: `cargo build --release` with default `HOME=/Users/lume`; `tiles --version` printed `tiles 0.0.0 (intent schema 1)`
- Each tiles run used a fresh scratch `HOME`
- No sign-in, no paid keys, kitty skipped, stills only
- Branch for these artifacts: `scratch/grok-mac-v032-rows-vm2`

The VM had no Claude Code, Codex, OpenCode, or Pi on `PATH`. Rows 72 and 69 installed OpenCode with the official installer (`curl -fsSL https://opencode.ai/install | bash`) so `tiles setup` had a harness. Installed OpenCode was `opencode v2.6.6`, whose `--help` lists `--standalone`.

## PASS/FAIL table

| Check | Result | Proof |
| --- | --- | --- |
| HEAD is `00126bb009f297ed59c68fbef5e5876f22bb2e4c` | PASS | `logs/00-build-and-sha.log`: `HEAD=00126bb009f297ed59c68fbef5e5876f22bb2e4c` |
| `cargo build --release` | PASS | `logs/00-build-and-sha.log`; binary ran as `tiles 0.0.0 (intent schema 1)` |
| Row 72: install Tiles v0.3.1 with repo `install.sh` | PASS | `logs/row72/01-install.log`: `Download (v0.3.1)`, `Signature (matches the release key)`, `Checksum (matches SHA256SUMS)`, `Tiles (installed …, tiles 0.3.1 (intent schema 1))`, `install_exit=0` |
| Row 72: put main build in its place on PATH | PASS | `logs/row72/03-replace.log`: `tiles 0.0.0 (intent schema 1)` and `binary matches main build` |
| Row 72: real `tiles setup`, answering `y` | PASS | `logs/row72/04-setup.clean.txt`: `Set up Tiles for zsh? [y/N] y` then `Shell (wired zsh; open a new terminal tab to use it)` |
| Row 72: last line is `Tiles is installed.` | PASS | `logs/row72/04-setup.clean.txt` last line: `Tiles is installed.` Still: `stills/row72-setup-output.png` |
| Row 72: no `Next:` line | PASS | `logs/row72/04-setup.clean.txt` contains no `Next:`. Still: `stills/row72-setup-output.png` |
| Row 69: install OpenCode with official installer | PASS | `logs/row69/01-opencode-install.log`: `opencode_install_exit=0`, `opencode v2.6.6` |
| Row 69: v0.3.0 `tiles setup` writes OpenCode `config.json` | PASS | `logs/row69/03-v030-setup.log`: `OpenCode (configured)`; `logs/row69/config.after-v030.json` contains `"mcp":{"tiles":…}` |
| Row 69: add one custom setting and a comment | PASS | `logs/row69/config.before-main-setup.json` contains `// vm2 custom comment for row 69` and `"model": "vm2-custom-model"` |
| Row 69: OpenCode line says moved aside or removed old tiles server with `.bak` | PASS | `logs/row69/07-main-setup.log`: `OpenCode (removed the old tiles server from /tmp/tiles-vm2/home69.kYHk0P/.config/opencode/config.json, a copy is at /tmp/tiles-vm2/home69.kYHk0P/.config/opencode/config.json.bak; nothing to install: …)` Still: `stills/row69-setup-config-check.png` |
| Row 69: custom setting and comment still present | PASS | `logs/row69/config.after-main-setup.json` still contains `// vm2 custom comment for row 69` and `"model": "vm2-custom-model"` |
| Row 69: second `tiles setup` does not overwrite the backup | PASS | `config.json.bak` sha256 `312449e5cc5d7b8ec9ce829f2372b71f4261fdb1e9494643a7fe502f6322ec06` and mtime `1797870781.7656221` unchanged in `logs/row69/09-backups-after-first.json` and `logs/row69/11-backups-after-second.json` |
| Row 69: `tiles check` prints no `opencode install` line | PASS | `logs/row69/12-check.log` has `pass opencode:` and `pass opencode server:` and no `opencode install` line; `check_exit=0` |
| Row 69 FAIL if `left as it is` with `mv -n` | PASS (absent) | `logs/row69/07-main-setup.log` has neither `left as it is` nor `mv -n` |
| Row 69 FAIL if lost setting | PASS (absent) | custom `model` and comment remain in `config.after-main-setup.json` |
| Row 69 FAIL if overwritten backup | PASS (absent) | bak hash and mtime unchanged after second setup |
| Row 69 FAIL if `fail opencode install:` | PASS (absent) | `logs/row69/12-check.log` has no `fail opencode install:` |
| Row 74: login Keychain holds no tiles item before the test | PASS | `logs/row74/04-keychain-cleanup.log`: `security find-generic-password -s tiles.omni` → item could not be found |
| Row 74: `tiles omni status` prints `tiles: no Omni URL: set TILES_OMNI_URL, OMNI_BASE_URL, or run tiles omni set-key <your Omni URL> (docs/omni.md)` and exits 1 | FAIL | `logs/row74/01-status-before.stderr` is the `tiles omni` usage text; `logs/row74/01-status-before.exit` is `exit=2`. Still: `stills/row74-omni-status-set-key.png`. The expected sentence *does* appear from `tiles omni topics` (`logs/row74/01c-topics.stderr`, exit 1), which was not the command named in the check. |
| Row 74: `tiles omni set-key http://127.0.0.1:9/omni` then `tiles omni status` no longer says no Omni URL | FAIL | `logs/row74/02-set-key.stderr`: `tiles: the Omni URL must start with https://` (`exit=1`). After that, `tiles omni status` still prints usage and exits 2 (`logs/row74/03-status-after.*`). `tiles omni topics` still prints `tiles: no Omni URL: …` (`logs/row74/03b-topics-after.stderr`). Still: `stills/row74-omni-status-set-key.png` |
| Row 74: if macOS shows a Keychain dialog, still and allow for this VM keychain only | PASS | No Keychain dialog appeared; set-key refused the URL before any Keychain write. No tiles item was created. |
| Row 74: remove the Keychain item afterwards and verify it is removed | PASS | `logs/row74/04-keychain-cleanup.log` and `stills/row74-keychain-removed.png`: `security find-generic-password -s tiles.omni` → `The specified item could not be found in the keychain.` |

## Row 72 exact setup output

Scratch HOME: `/tmp/tiles-vm2/home72b.OKibSp`

```
Tiles 0.0.0 setup
  Shell          (will wire zsh: opencode typed in a new terminal tab starts through tiles run)
tiles setup --dry-run --verbose lists each change.
Set up Tiles for zsh? [y/N] y

  Tiles on PATH  (installed)
  Terminal       (nothing to set up; tiles check tests how cards draw here)
  Pi             (skipped: not on PATH)
  OpenCode       (nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)
  Claude Code    (skipped: not on PATH)
  Codex          (skipped: not on PATH)
  Shell          (wired zsh; open a new terminal tab to use it)
  Omni           (skipped: no Omni URL in the Keychain, TILES_OMNI_URL or OMNI_BASE_URL)
Tiles is installed.
```

## Row 69 exact configs and backup

Scratch HOME: `/tmp/tiles-vm2/home69.kYHk0P`

v0.3.0 `config.json` after setup: `logs/row69/config.after-v030.json`

Before main setup, after adding the comment and setting: `logs/row69/config.before-main-setup.json`

```
{
  // vm2 custom comment for row 69
  "model": "vm2-custom-model",
  ...
  "mcp":{"tiles":{"command":["/tmp/tiles-vm2/home69.kYHk0P/.local/bin/tiles","mcp"],"enabled":true,"environment":{"TILES_DRAW":"text"},"type":"local"}}
  ...
}
```

After main setup, `config.json`: `logs/row69/config.after-main-setup.json` — comment and `"model": "vm2-custom-model"` remain; `"mcp":{}`.

Backup `config.json.bak`: `logs/row69/backup-config.json.bak` — copy of the pre-cleanup file, including the tiles server, comment, and custom model. mtime `2026-12-21T08:33:01`, size 747.

Main setup OpenCode line:

```
  OpenCode       (removed the old tiles server from /tmp/tiles-vm2/home69.kYHk0P/.config/opencode/config.json, a copy is at /tmp/tiles-vm2/home69.kYHk0P/.config/opencode/config.json.bak; nothing to install: a launcher with a background service, so tiles run opencode gives each session a private server with Tiles)
```

## Row 74 exact command output

Scratch HOME: `/tmp/tiles-vm2/home74.sIorCy`

`tiles omni status` before set-key, exit 2, stderr:

```
usage: tiles omni set-key <https://yourcompany.omniapp.co>
       tiles omni topics
       tiles omni fields <topic>
       tiles omni rows <intent.json | ->
...
```

`tiles omni set-key http://127.0.0.1:9/omni`, exit 1, stderr:

```
tiles: the Omni URL must start with https://
```

`tiles omni status` after set-key, exit 2: same usage text as before.

## Stills

- `stills/row72-setup-output.png`
- `stills/row69-setup-config-check.png`
- `stills/row74-omni-status-set-key.png`
- `stills/row74-keychain-removed.png`
