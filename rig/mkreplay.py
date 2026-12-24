#!/usr/bin/env python3
"""Makes the six b31 replay files from a tiles pane build, in a pty, as Ghostty 1x (cell 8x17).

Usage: python3 -I mkreplay.py <tiles binary> <tall-dashboard.json> <out dir>
Run 1 (s10): End, then 100x39 -> 100x20. Run 2 (s10b): End, Up x5, then the same shrink.
<name>-pre.bin is all the pane wrote before the shrink, less the probe queries and mouse-mode sets;
<name>-resize.bin is the first resize update, from TILES_TRACE_RAW. No terminal draws anything here.
"""
import fcntl, os, pty, select, shutil, struct, sys, termios, time

BIN, FIX, OUT = sys.argv[1:4]
CW, CH = 8, 17
CODES = {"end": b"\x1b[F", "up": b"\x1b[A"}
DROP = [b"\x1b[?1016$p", b"\x1b[16t", b"\x1b[c", b"\x1b[?1003h", b"\x1b[?1006h", b"\x1b[?1016h"]


def winsize(fd, rows, cols):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, cols * CW, rows * CH))


def run(name, keys):
    work = os.path.join(OUT, "work-" + name)
    shutil.rmtree(work, ignore_errors=True)
    for d in ("home", "config", "cache"):
        os.makedirs(os.path.join(work, d))
    trace, raw = os.path.join(work, "trace.txt"), os.path.join(work, "raw.bin")
    pid, fd = pty.fork()
    if pid == 0:
        winsize(0, 39, 100)
        env = {"PATH": "/usr/bin:/bin", "HOME": os.path.join(work, "home"),
               "XDG_CONFIG_HOME": os.path.join(work, "config"), "TILES_CACHE_DIR": os.path.join(work, "cache"),
               "TILES_UPDATE_CHECK": "off", "TILES_SCALE": "1", "TERM": "xterm-ghostty",
               "TERM_PROGRAM": "ghostty", "TILES_TRACE_RAW": raw}
        os.execve(BIN, [BIN, "pane", FIX, "--trace", trace], env)
    seen = bytearray()
    st = {"answered": False, "cells": 0}

    def pump(secs):
        end = time.time() + secs
        while time.time() < end:
            r, _, _ = select.select([fd], [], [], 0.05)
            if r:
                try:
                    b = os.read(fd, 1 << 16)
                except OSError:
                    return
                if not b:
                    return
                seen.extend(b)
            if not st["answered"] and b"\x1b[c" in seen:
                os.write(fd, b"\x1b[?1016;2$y\x1b[6;17;8t\x1b[?62;22c")
                st["answered"] = True
            n = seen.count(b"\x1b[16t")
            while st["cells"] < n:
                os.write(fd, b"\x1b[6;17;8t")
                st["cells"] += 1

    def tr():
        try:
            return open(trace).read()
        except OSError:
            return ""

    def until(pred, secs=120):
        end = time.time() + secs
        while time.time() < end:
            pump(0.1)
            if pred():
                return
        raise SystemExit(name + ": timed out; trace:\n" + tr())

    until(lambda: tr().count(" write ") >= 1)
    for k in keys:
        os.write(fd, CODES[k])
        pump(1.0)
    mark = len(seen)
    winsize(fd, 20, 100)
    until(lambda: " raw " in tr())
    pump(1.0)
    os.write(fd, b"q")
    pump(2.0)
    os.waitpid(pid, 0)
    pre = bytes(seen[:mark])
    for d in DROP:
        pre = pre.replace(d, b"")
    open(os.path.join(OUT, name + "-pre.bin"), "wb").write(pre)
    shutil.copyfile(raw, os.path.join(OUT, name + "-resize.bin"))
    shutil.copyfile(trace, os.path.join(OUT, name + "-trace.txt"))
    return pre


os.makedirs(OUT, exist_ok=True)
pre = run("s10", ["end"])
run("s10b", ["end"] + ["up"] * 5)
open(os.path.join(OUT, "s10-pre-cursor-last-row.bin"), "wb").write(pre + b"\x1b[39;1H")
open(os.path.join(OUT, "s10-pre-no-placements.bin"), "wb").write(pre + b"\x1b_Ga=d,d=a,q=2\x1b\\")
print("made", sorted(f for f in os.listdir(OUT) if f.endswith(".bin")))
