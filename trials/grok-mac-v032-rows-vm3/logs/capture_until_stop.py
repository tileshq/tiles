#!/usr/bin/env python3
"""Capture a window still about every 100 ms until a stop file appears."""
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone

WINDOW_ID = sys.argv[1]
OUTDIR = sys.argv[2]
PREFIX = sys.argv[3]
STOP = sys.argv[4]

os.makedirs(OUTDIR, exist_ok=True)
stills = []
i = 0
next_t = time.time()
while not os.path.exists(STOP):
    path = os.path.join(OUTDIR, f"{PREFIX}-{i:03d}.png")
    t0 = time.time()
    subprocess.check_call(["screencapture", "-x", "-l", WINDOW_ID, path])
    stills.append({
        "i": i,
        "path": path,
        "t": datetime.now().astimezone().isoformat(timespec="milliseconds"),
        "capture_ms": round((time.time() - t0) * 1000, 1),
    })
    i += 1
    next_t += 0.100
    delay = next_t - time.time()
    if delay > 0:
        time.sleep(delay)
    else:
        next_t = time.time()

log = os.path.join(OUTDIR, f"{PREFIX}-timing.json")
with open(log, "w") as f:
    json.dump({"stills": stills, "count": len(stills)}, f, indent=2)
print(f"{PREFIX}: {len(stills)} stills -> {log}")
