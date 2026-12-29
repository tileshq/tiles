#!/usr/bin/env python3
# keys.py <out file> [seconds]: GROK-B50's readback of what a terminal sends for a key.
# Puts this terminal in raw mode, writes <out>.ready, then reads what is typed: it stops 1 s after
# the first byte, or after [seconds] (default 20) with nothing. It writes the bytes as hex to <out>
# ("1b 5d" is ESC ], Option sent as Alt; "e2 80 98" is the character Option-] types, no Alt).
import os, select, sys, termios, time, tty
out = sys.argv[1]
secs = float(sys.argv[2]) if len(sys.argv) > 2 else 20.0
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
got = b""
print("keys.py: listening", flush=True)
try:
    tty.setraw(fd)
    open(out + ".ready", "w").close()
    end = time.time() + secs
    while time.time() < end:
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            got += os.read(fd, 64)
            end = min(end, time.time() + 1.0)
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
line = " ".join("%02x" % b for b in got)
with open(out, "w") as f:
    f.write((line or "nothing") + "\n")
print("keys.py: read " + (line or "nothing"), flush=True)
