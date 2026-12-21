#!/usr/bin/env python3
"""Scroll over a Rex card with wheel events and capture stills about every 100 ms."""
import json
import os
import subprocess
import sys
import threading
import time
from datetime import datetime

WHEEL = "/tmp/tiles-vm3/wheel"
WINDOW_ID = sys.argv[1]
OUTDIR = sys.argv[2]
PREFIX = sys.argv[3]
X = sys.argv[4]
Y = sys.argv[5]
SPEED = sys.argv[6]  # fast or slow

os.makedirs(OUTDIR, exist_ok=True)
stop = threading.Event()
stills = []


def stamp():
    return datetime.now().astimezone().isoformat(timespec="milliseconds")


def capturer():
    i = 0
    next_t = time.time()
    while not stop.is_set():
        path = os.path.join(OUTDIR, f"{PREFIX}-{SPEED}-{i:03d}.png")
        t0 = time.time()
        subprocess.check_call(["screencapture", "-x", "-l", WINDOW_ID, path])
        stills.append({"i": i, "path": path, "t": stamp(), "capture_ms": round((time.time() - t0) * 1000, 1)})
        i += 1
        next_t += 0.100
        delay = next_t - time.time()
        if delay > 0:
            time.sleep(delay)
        else:
            next_t = time.time()


def scroll(dy):
    subprocess.check_call([WHEEL, X, Y, str(dy)])


def main():
    subprocess.check_call(["osascript", "-e", 'tell application "Rex" to activate'])
    time.sleep(0.15)
    subprocess.check_call(["/tmp/tiles-vm3/gui", "move", X, Y])
    time.sleep(0.1)
    th = threading.Thread(target=capturer, daemon=True)
    th.start()
    time.sleep(0.12)
    gap = 0.04 if SPEED == "fast" else 0.35
    for _ in range(10):
        scroll(3)
        time.sleep(gap)
    time.sleep(0.15)
    for _ in range(10):
        scroll(-3)
        time.sleep(gap)
    time.sleep(0.25)
    stop.set()
    th.join(timeout=2)
    log = os.path.join(OUTDIR, f"{PREFIX}-{SPEED}-timing.json")
    with open(log, "w") as f:
        json.dump({"speed": SPEED, "gap_s": gap, "x": X, "y": Y, "stills": stills}, f, indent=2)
    print(f"{SPEED}: {len(stills)} stills -> {log}")


if __name__ == "__main__":
    main()
