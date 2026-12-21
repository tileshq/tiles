#!/usr/bin/env python3
"""PageUp/PageDown burst with stills about every 100 ms."""
import json
import os
import subprocess
import sys
import threading
import time
from datetime import datetime

WINDOW_ID = sys.argv[1]
OUTDIR = sys.argv[2]
PREFIX = sys.argv[3]
SPEED = sys.argv[4]  # fast or slow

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


def key(code):
    subprocess.check_call([
        "osascript", "-e",
        'tell application "Warp" to activate\n'
        'tell application "System Events" to tell process "Warp" to key code %d' % code,
    ])


def main():
    subprocess.check_call(["osascript", "-e", 'tell application "Warp" to activate'])
    time.sleep(0.15)
    th = threading.Thread(target=capturer, daemon=True)
    th.start()
    time.sleep(0.12)
    gap = 0.04 if SPEED == "fast" else 0.35
    for _ in range(10):
        key(116)  # PageUp
        time.sleep(gap)
    time.sleep(0.15)
    for _ in range(10):
        key(121)  # PageDown
        time.sleep(gap)
    time.sleep(0.25)
    stop.set()
    th.join(timeout=2)
    log = os.path.join(OUTDIR, f"{PREFIX}-{SPEED}-timing.json")
    with open(log, "w") as f:
        json.dump({"speed": SPEED, "gap_s": gap, "stills": stills}, f, indent=2)
    print(f"{SPEED}: {len(stills)} stills -> {log}")


if __name__ == "__main__":
    main()
