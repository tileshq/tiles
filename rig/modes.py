#!/usr/bin/env python3
"""Asks the terminal it runs in for the modes a killed harness may leave on
and prints the answers, one per line: kitty key flags (CSI ? u; want 0),
then DECRQM for 1000, 1002, 1006 (mouse), 2004 (paste), 25 (cursor shown),
1049 (alternate screen) and 2026 (synchronized output). DECRQM answers
CSI ? <mode> ; <n> $ y: 1 set, 2 reset, 0 not known. Ends at the device
attributes answer, or after 2 s. With --alt it asks on the alternate
screen (CSI ? 1049 h first, CSI ? 1049 l after), as the next full-screen
program would: kitty keeps key flags for each screen, so "kitty key flags"
then reads the alternate screen's stack (and mode 1049 reads set). It
writes its questions to the terminal on stdin, so `> file` keeps the lines."""
import os, re, select, sys, termios, time, tty

ALT = "--alt" in sys.argv[1:]

fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd)
modes = [1000, 1002, 1006, 2004, 25, 1049, 2026]
try:
    q = ("\x1b[?1049h" if ALT else "") + "\x1b[?u" + "".join(f"\x1b[?{m}$p" for m in modes) + "\x1b[c"
    os.write(fd, q.encode())
    got = b""
    end = time.time() + 2
    while time.time() < end and not re.search(rb"\x1b\[\?[0-9;]*c", got):
        r, _, _ = select.select([fd], [], [], 0.1)
        if r:
            got += os.read(fd, 1024)
finally:
    if ALT:
        os.write(fd, b"\x1b[?1049l")
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
text = got.decode("latin-1")
m = re.search(r"\x1b\[\?(\d+)u", text)
print("kitty key flags" + (" (alternate screen)" if ALT else "") + ":", m.group(1) if m else "no answer")
for mode in modes:
    m = re.search(r"\x1b\[\?%d;(\d)\$y" % mode, text)
    state = {"1": "set", "2": "reset", "0": "not known"}.get(m.group(1), m.group(1)) if m else "no answer"
    print(f"mode {mode}: {state}")
print("raw:", repr(text))
