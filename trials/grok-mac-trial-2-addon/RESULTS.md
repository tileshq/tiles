# Grok Mac Trial Run 2 add-on

## PR 142

Claude Code 2.1.348 proved-version checks on `tileshq/tiles` PR 142.

### Environment

| Item | Value |
|---|---|
| Commit | `d6dceace04d6877fea5f4fe87d1cac1af763da06` |
| Branch | `scratch/grok-mac-trial-2-addon` |
| Fetch | `git fetch origin pull/142/head` → `d6dceace04d6877fea5f4fe87d1cac1af763da06` |
| macOS | 26.6.2 (25G83), Darwin 25.6.0, arm64 |
| Chip | Apple M4 Pro (Virtual) |
| CPUs | 6 |
| RAM | 10737418240 bytes (10 GiB) |
| Model | VirtualMac2,1 |
| cargo / rustc | 1.99.1 |
| node / npm | v24.24.0 / 11.21.3 |
| Homebrew | 7.0.10 |
| Scratch HOME | `/tmp/grok-mac-trial-2-addon/home` |
| Scratch workdir | `/tmp/grok-mac-trial-2-addon/work` |

`TILES_UPDATE_CHECK=off` was set for `tiles doctor`, `tiles check`, and the kitty drives so those commands would not contact a non-loopback host.

No sign-in and no API keys were used. No prompt asked for either.

### Setup

| Step | Exit | Time (s) | Notes |
|---|---|---|---|
| `npm install -g @anthropic-ai/claude-code@2.1.348` | 0 | 18.364 | npm warned that the package postinstall was not covered by `allowScripts`. `claude --version` still printed `2.1.348 (Claude Code)`. |
| `cargo build -p tiles-cli` | 0 | 34.800 | First debug build. Binary `target/debug/tiles`, 51244280 bytes. |
| `cargo build --release -p tiles-cli` | 0 | 45.285 | First release build. Binary `target/release/tiles`, 21732480 bytes. One unused-function warning in `serve.rs`. |
| `brew install --cask kitty` | 0 | 33.158 | Installed kitty 0.51.1 at `/Applications/kitty.app/Contents/MacOS/kitty`. |

Logs: `logs/npm-install.*`, `logs/cargo-debug.meta`, `logs/cargo-release.meta`, `logs/brew-kitty.meta`.

### Step 1 — Debug build

Commands ran with:

- `HOME=/tmp/grok-mac-trial-2-addon/home`
- cwd `/tmp/grok-mac-trial-2-addon/work`
- `PATH` starting with `target/debug` so `tiles` was the debug binary
- `TILES_UPDATE_CHECK=off`

#### `claude --version`

- Exit: **0**
- Time: **0.035 s**
- stdout: 22 bytes
- stderr: 0 bytes

```
2.1.348 (Claude Code)
```

#### `tiles doctor`

- Exit: **0**
- Time: **1.170 s**
- stdout: 1333 bytes
- stderr: 0 bytes

Claude Code line:

```
  claude   /opt/homebrew/bin/claude  2.1.348 (proved on 2.1.348)  MCP server per session through tiles run; tiles install adds it for good
```

Full stdout:

```
tiles 0.0.0 (intent schema 1)
terminal: unknown, route text (nothing identified it)
  answers: not asked (stdin and stdout are not terminals)
  cell size: not reported; cards use 16x32 device px
  scale: 2 device px a CSS px, as the terminal proves none
  pictures: none in this terminal, so cards will not draw inline here; Warp, Ghostty, kitty, iTerm2, WezTerm and Rex draw them inline. Here tiles run shows each session's cards in one window beside this terminal (TILES_WINDOW=off keeps it closed).
  overrides: TILES_TERMINAL=unset, TILES_ROUTE=unset, TILES_CELL_PX=unset
motion: on, from default (TILES_MOTION=on|reduce|off)
harnesses:
  pi       not found on PATH
  opencode not found on PATH
  claude   /opt/homebrew/bin/claude  2.1.348 (proved on 2.1.348)  MCP server per session through tiles run; tiles install adds it for good
  codex    not found on PATH
  shell: not wired for zsh: plain sessions get no inline card; run tiles setup
cards: /tmp/grok-mac-trial-2-addon/home/Library/Caches/tiles (0 saved)
omni: not configured: no Omni URL: set TILES_OMNI_URL, OMNI_BASE_URL, or the Keychain item tiles.omni/url (docs/omni.md)
update check: off (TILES_UPDATE_CHECK=off); tiles update still installs a release from tileshq/tiles
network: none, except Omni queries to the host above (ADR-005) and the update check (ADR-032)
```

#### `tiles check --tag v0.0.0`

- Exit: **1**
- Time: **0.059 s**
- stdout: 673 bytes
- stderr: 0 bytes

Claude Code version line:

```
pass claude version: Claude Code 2.1.348, proved on 2.1.348 (ADR-032)
```

Full stdout:

```
pass version: tiles 0.0.0 is release v0.0.0
fail terminal: unknown, route text (nothing identified it)
fail graphics: not asked; stdin and stdout are not terminals
fail cell size: none found, so cards use 16x32 device px; CSI 16 t reply none; window size none
pass scale: 2 device px a CSS px, as the terminal proves none
pass rows: the text route needs no TILES_ROWS
pass motion: no entrance on the text route
fail claude: /opt/homebrew/bin/claude, text only, no card
pass claude version: Claude Code 2.1.348, proved on 2.1.348 (ADR-032)
pass theme: dark for every harness, from the default
pass cards: /tmp/grok-mac-trial-2-addon/home/Library/Caches/tiles/cards, 0 saved
```

The check exit is 1 because this agent session has no terminal (`fail terminal`, `fail graphics`, `fail cell size`) and the text route reports `fail claude: ... text only, no card`. The Claude Code version line itself passed.

#### Version verification

| Surface | Reports `2.1.348` | Reports `proved on 2.1.348` |
|---|---|---|
| `claude --version` | yes (`2.1.348 (Claude Code)`) | n/a |
| `tiles doctor` Claude line | yes | yes |
| `tiles check --tag v0.0.0` | yes | yes |

### Step 2 — Release build + kitty

`TILES_KITTY=/Applications/kitty.app/Contents/MacOS/kitty`

#### `verify/cli/scripts/drive-kitty.sh claude348 kitty-placement kitty`

- Exit: **1**
- Time: **6.373 s**
- stdout: 62 bytes
- stderr: 0 bytes
- Still: `stills/drive-kitty-placement.png` (1373620 bytes, sha256 `2a2886974ae89719093e94c0f8e8437f9f57c64f31cb03303a9533ad68b001ac`)

```
no kitty window titled tiles-verify-claude348-kitty-placement
```

The script did not write `target/verify/claude348/kitty-placement/window.png`. The still is a full-screen capture after the failed drive: desktop only, no kitty window.

A first attempt of the same command also exited 1 in 7.309 s with the same stdout.

#### `verify/cli/scripts/drive-kitty.sh claude348 warp-placement warp`

- Exit: **1**
- Time: **6.223 s**
- stdout: 61 bytes
- stderr: 0 bytes
- Still: `stills/drive-warp-placement.png` (1373620 bytes, sha256 `ffd9fdb4192b0e0343e5b7d302ee943fb88de4bd261a1ff8cc6c90e0d1777e87`)

```
no kitty window titled tiles-verify-claude348-warp-placement
```

The script did not write `target/verify/claude348/warp-placement/window.png`. The still is a full-screen capture after the failed drive: desktop only, no kitty window.

#### Why kitty did not open

Launching the same kitty binary with the drive script flags printed:

```
[0.178] [glfw error 65545]: NSGL: Failed to find a suitable pixel format
[0.188] Traceback (most recent call last):
  File "lib/python3.14/kitty/main.py", line 698, in main
  File "lib/python3.14/kitty/main.py", line 682, in kitty_main
  File "lib/python3.14/kitty/main.py", line 413, in __call__
  File "lib/python3.14/kitty/main.py", line 361, in _run_app
OSError: Failed to create GLFWwindow with error: NSGL: Failed to find a suitable pixel format. This usually happens because of old/broken OpenGL drivers. kitty requires working OpenGL 3.3 drivers.
```

OpenGL probe on this VM:

```
accelerated_core32=no
any_core32=yes
any_legacy=yes
accel_core32 pixel_format=no
any_core32 pixel_format=yes context=yes vendor=Apple Inc. renderer=Apple Software Renderer version=4.1 APPLE-23.1.1
legacy pixel_format=yes context=yes vendor=Apple Inc. renderer=Apple Software Renderer version=2.1 APPLE-23.1.1
```

Metal reports `Apple Paravirtual device`. Accelerated NSOpenGL pixel formats are unavailable, so kitty 0.51.1 cannot create a window here. Placement of the card in kitty or warp was not observed.

### Summary

- PR 142 commit `d6dceace04d6877fea5f4fe87d1cac1af763da06` built in debug and release.
- Claude Code 2.1.348 is installed. `tiles doctor` printed `2.1.348 (proved on 2.1.348)`. `tiles check --tag v0.0.0` printed `pass claude version: Claude Code 2.1.348, proved on 2.1.348 (ADR-032)`.
- `tiles check` exited 1 for missing terminal graphics, not for the Claude Code version line.
- Both kitty drive scripts exited 1 because kitty could not create a window on this VM's OpenGL stack. Stills show the desktop with no kitty window.
