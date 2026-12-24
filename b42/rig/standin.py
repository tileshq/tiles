#!/usr/bin/env python3
"""b42 copy of the lane's stand-in (sha256 a461f7e4) plus MARGINS_LOG.
Stand-in harness for PR 236's Warp check, named `codex` and first on PATH.

Run from the repository root:
  PATH="$PWD/standin:$PWD/target/release:$PATH" target/release/tiles run --terminal warp codex
It makes a card with `tiles card`, prints its block in a reply inside scroll
margins (rows 1 to H-4) under a 4-row box, and for each case below, REPEATS
times: draws the screen, waits 1 s, makes the move, and 20 ms later draws
the screen again with the block 6 rows away (inside the 50 ms tick). The box
names the case and repeat on screen, so every frame of a recording says
which case it shows.
"""
import json
import os
import subprocess
import sys
import time

if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0")
    sys.exit(0)

INTENT = os.environ.get("MARGINS_INTENT", "crates/tiles-engine/tests/intents/column.json")
REPEATS = int(os.environ.get("MARGINS_REPEATS", "20"))
ONLY = os.environ.get("MARGINS_CASES", "")  # e.g. "2,9": run those cases alone
# b42: MARGINS_LOG gets one line per write, "<draw|move> <case> <k> <time.time()>",
# so a screen recording can be lined up with each move (analyze.py).
LOG = open(os.environ.get("MARGINS_LOG", "moves.log"), "a", buffering=1)


def mark(what, case, k):
    LOG.write(f"{what} {case} {k} {time.time():.4f}\n")

card = json.loads(subprocess.run(["tiles", "card", INTENT], capture_output=True, check=True).stdout)
block = [l for l in card["text"].splitlines() if l.startswith("[tile:")]
n = len(block)
W, H = os.get_terminal_size(sys.stdout.fileno())
BOTTOM = H - 4  # the bottom margin, 1-based
if BOTTOM < n + 14:
    print(f"window too short: {H} rows for a {n}-row card; make it {n + 18} rows or more")
    time.sleep(5)
    sys.exit(1)
LOG.write(f"card {n} {W} {H}\n")


def out(s):
    os.write(1, s.encode())


def screen(top, label):
    """The whole screen in one synchronized update, the block from row `top` (0-based)."""
    s = ["\x1b[?2026h"]
    for y in range(H):
        s.append(f"\x1b[{y + 1};1H")
        r = y - top
        if y >= BOTTOM:
            s.append({0: "-" * (W - 1), 1: f"> case {label}", 2: "-" * (W - 1)}.get(y - BOTTOM, ""))
        elif 0 <= r < n:
            s.append(block[r])
        else:
            s.append(f"reply line {r}")
        s.append("\x1b[K")
    s.append("\x1b[?2026l")
    return "".join(s)


M = f"\x1b[1;{BOTTOM}r"
NONE = "\x1b[r"
CASES = [
    # name, margins, move, row the block is at after the move (from row 4)
    ("1 line feeds at the bottom margin", M, f"\x1b[{BOTTOM};1H\n\n\n", 1),
    ("2 CSI 3 S inside the margins", M, "\x1b[3S", 1),
    ("3 reverse indexes at the top margin", M, "\x1b[1;1H\x1bM\x1bM\x1bM", 7),
    ("4 CSI 3 T inside the margins", M, "\x1b[3T", 7),
    ("5 CSI 3 L above the block", M, "\x1b[2;1H\x1b[3L", 7),
    ("6 CSI 3 M above the block", M, "\x1b[2;1H\x1b[3M", 1),
    ("7 reverse indexes, no margins", NONE, "\x1b[1;1H\x1bM\x1bM\x1bM", 7),
    ("8 CSI 3 T, no margins", NONE, "\x1b[3T", 7),
    ("9 ESC c, the same screen drawn again", NONE, "\x1bc", None),
]
FROM = 4
for name, margins, move, to in CASES:
    if ONLY and name.split()[0] not in ONLY.split(","):
        continue
    for k in range(1, REPEATS + 1):
        label = f"{name}  {k}/{REPEATS}"
        mark("draw", name.split()[0], k)
        out(NONE + margins + screen(FROM, label))
        time.sleep(1.0)
        mark("move", name.split()[0], k)
        if to is None:
            # The reset and the same screen in one write: the card must come back.
            out(move + screen(FROM, label))
        else:
            out(move)
            time.sleep(0.02)
            again = to + 6 if to < FROM else to - 6
            out(screen(again, label))
        time.sleep(1.0)
    time.sleep(1.0)
out(NONE + "\x1b[2J\x1b[H")
print("margins check done")
time.sleep(1)
