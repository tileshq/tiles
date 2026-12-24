#!/usr/bin/env python3
"""b42 analyze.py VIDEO MOVES_LOG OUT_PREFIX

Counts, for each move the stand-in logged, the recording's frames in the
200 ms after it where the card covers MORE pixel rows than at rest (stale:
an old card row left over text) or FEWER (missing: a card row blank), and
for case 9 how long the card takes to come back. ffmpeg does the pixel work;
this file only reads one grey byte per half pixel row per frame.

Writes OUT_PREFIX.csv (one line per move), OUT_PREFIX-summary.json and
OUT_PREFIX-case<N>-worst.png (the worst frame of each case). Exit 2 when it
cannot judge (no card colour, no alignment): the counts are then VOID.
"""
import json
import statistics as st
import subprocess
import sys
from bisect import bisect_right
from collections import Counter

video, logf, out = sys.argv[1], sys.argv[2], sys.argv[3]


def run(a):
    return subprocess.run(a, capture_output=True, check=True).stdout.decode()


def die(msg):
    print("VOID counts: " + msg)
    json.dump({"void": msg}, open(out + "-summary.json", "w"), indent=1)
    sys.exit(2)


w, h = [int(x) for x in run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries",
                             "stream=width,height", "-of", "csv=p=0", video]).strip().split(",")[:2]]
pts = []
for x in run(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "frame=pts_time",
              "-of", "csv=p=0", video]).split():
    x = x.strip().rstrip(",")
    if x and x != "N/A":
        pts.append(float(x))
if len(pts) < 100:
    die(f"only {len(pts)} frames")
gaps = [b - a for a, b in zip(pts, pts[1:])]
fps = 1 / st.median(gaps)

# 1. The card's colour: the second commonest colour of 1 fps samples (the
#    commonest is the terminal's background), from 160-px-wide nearest copies.
sw = 160
sh = max(2, (h * sw // w) // 2 * 2)
raw = subprocess.run(["ffmpeg", "-v", "error", "-i", video, "-vf", f"fps=1,scale={sw}:{sh}:flags=neighbor",
                      "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], capture_output=True, check=True).stdout
fs = sw * sh * 3
tot, per, sums = Counter(), [], {}
for i in range(0, len(raw) - fs + 1, fs):
    f = raw[i:i + fs]
    c = Counter()
    for j in range(0, fs, 3):
        k = (f[j] >> 3, f[j + 1] >> 3, f[j + 2] >> 3)
        c[k] += 1
        s = sums.setdefault(k, [0, 0, 0, 0])
        s[0] += f[j]; s[1] += f[j + 1]; s[2] += f[j + 2]; s[3] += 1
    per.append(c)
    tot.update(c)
bg = tot.most_common(1)[0][0]


def share(k):
    v = sorted(c[k] / (sw * sh) for c in per)
    return v[int(len(v) * 0.75)]


card = max((k for k, _ in tot.most_common(12) if k != bg), key=share)
if share(card) < 0.03:
    die(f"no card colour (best share {share(card):.3f})")
mean = lambda k: tuple(round(sums[k][i] / sums[k][3]) for i in range(3))
cc, bc = mean(card), mean(bg)
dist = (sum((a - b) ** 2 for a, b in zip(cc, bc)) / 3) ** 0.5 / 255
if dist < 0.03:
    die(f"card {cc} too close to background {bc}")
sim = min(0.025, 0.4 * dist)
hexc = "%02X%02X%02X" % cc

# 2. Per frame, per half pixel row, the share of card-coloured pixels.
H2 = h // 2
p = subprocess.Popen(["ffmpeg", "-v", "error", "-i", video, "-vf",
                      f"format=rgba,colorkey=0x{hexc}:{sim:.4f}:0,alphaextract,format=gray,scale=1:{H2}:flags=area",
                      "-fps_mode", "passthrough", "-pix_fmt", "gray", "-f", "rawvideo", "-"],
                     stdout=subprocess.PIPE)
prof = []
while True:
    b = p.stdout.read(H2)
    if len(b) < H2:
        break
    prof.append([1 - v / 255 for v in b])
p.wait()
if abs(len(prof) - len(pts)) > 2:
    die(f"{len(prof)} profiles for {len(pts)} frames")
m = min(len(prof), len(pts))
prof, pts = prof[:m], pts[:m]
level = sorted(max(r) for r in prof)[int(m * 0.9)]
thr = 0.4 * level
cnt, ext = [], []
for r in prof:
    rows = [y for y, v in enumerate(r) if v > thr]
    cnt.append(len(rows))
    ext.append((rows[0], rows[-1]) if rows else None)
C = Counter(c for c in cnt if c).most_common(1)[0][0] if any(cnt) else 0
if not C:
    die("the card never shows")

# 3. The log, and the line-up: the first frame where the card's extent moves
#    after it first rests is the first logged move.
log = [l.split() for l in open(logf) if l.strip()]
card_line = next((l for l in log if l[0] == "card"), None)
n = int(card_line[1]) if card_line else 0
cell = C / n if n else C / 12
moves = [(l[1], int(l[2]), float(l[3])) for l in log if l[0] == "move"]
draws = [(l[1], int(l[2]), float(l[3])) for l in log if l[0] == "draw"]
if not moves:
    die("no moves in the log")
at = lambda t: max(0, bisect_right(pts, t) - 1)
first = next((i for i, c in enumerate(cnt) if c >= C - cell / 2), None)
if first is None:
    die("the card never shows whole")
rest = at(pts[first] + 0.3)


def moved(a, b):
    return a is None or b is None or abs(a[0] - b[0]) > cell / 2 or abs(a[1] - b[1]) > cell / 2


anchor = next((i for i in range(rest, m) if moved(ext[i], ext[rest])), None)
if anchor is None:
    die("no move seen")
off = pts[anchor] - moves[0][2]
dur = [min(0.05, g) for g in gaps] + [1 / fps]

rowsout, cases = [], {}
for case, k, t in moves:
    tv = t + off
    R = st.median(cnt[at(tv + d)] for d in (-0.6, -0.4, -0.2))
    S = st.median(cnt[at(tv + d)] for d in (0.5, 0.7, 0.9))
    hi, lo = max(R, S) + cell / 2, min(R, S) - cell / 2
    F = [i for i in range(at(tv), m) if pts[i] < tv + 0.2]
    F = [i for i in F if pts[i] >= tv - 0.004] or F[:1]
    stale = [i for i in F if cnt[i] > hi]
    miss = [i for i in F if cnt[i] < lo]
    run_, best = 0, 0
    for i in F:
        run_ = run_ + 1 if cnt[i] < lo else 0
        best = max(best, run_)
    pre = ext[at(tv - 0.1)]
    ch = next((i for i in range(at(tv), m) if pts[i] < tv + 0.3 and moved(ext[i], pre)), None)
    back = None
    if case == "9":
        back = next((pts[i] - tv for i in range(at(tv), m) if pts[i] < tv + 1.0 and pts[i] >= tv - 0.004
                     and cnt[i] >= C - cell / 2), None)
    worst = max(F, key=lambda i: cnt[i]) if stale else (min(F, key=lambda i: cnt[i]) if miss else F[0])
    row = dict(case=case, k=k, t_video=round(tv, 3), rest_rows=round(R / cell, 1), settled_rows=round(S / cell, 1),
               frames=len(F), stale_frames=len(stale), stale_ms=round(1000 * sum(dur[i] for i in stale)),
               max_extra_rows=round(max(0, max(cnt[i] for i in F) - max(R, S)) / cell, 1),
               missing_frames=len(miss), missing_ms=round(1000 * sum(dur[i] for i in miss)), longest_missing=best,
               move_seen_ms=None if ch is None else round(1000 * (pts[ch] - tv)),
               back_ms=None if back is None else round(1000 * back), worst_pts=round(pts[worst], 4),
               worst_score=cnt[worst] - (hi if stale else lo))
    rowsout.append(row)
    cases.setdefault(case, []).append(row)

with open(out + ".csv", "w") as f:
    keys = list(rowsout[0])
    f.write(",".join(keys) + "\n")
    for r in rowsout:
        f.write(",".join("" if r[x] is None else str(r[x]) for x in keys) + "\n")

d0 = draws[0][2] + off if draws else None
summary = dict(video=dict(width=w, height=h, frames=m, fps=round(fps, 1), median_frame_ms=round(1000 / fps, 1)),
               card_colour="#" + hexc, background="#%02X%02X%02X" % bc, colour_distance=round(dist, 3),
               card_rows_logged=n, card_pixel_rows=C, cell_pixel_rows=round(cell, 1), offset_s=round(off, 3),
               first_card_ms=None if d0 is None else round(1000 * (pts[first] - d0)), cases={})
for case, rs in sorted(cases.items()):
    s = dict(repeats=len(rs), repeats_with_stale=sum(r["stale_frames"] > 0 for r in rs),
             stale_frames=sum(r["stale_frames"] for r in rs), max_extra_rows=max(r["max_extra_rows"] for r in rs),
             repeats_with_missing=sum(r["missing_frames"] > 0 for r in rs),
             longest_missing_frames=max(r["longest_missing"] for r in rs),
             unaligned=sum(r["move_seen_ms"] is None or abs(r["move_seen_ms"]) > 50 for r in rs))
    if case == "9":
        b = [r["back_ms"] for r in rs]
        s.update(back_never=sum(x is None for x in b), back_max_ms=max((x for x in b if x is not None), default=None))
    wr = max(rs, key=lambda r: (r["stale_frames"] + r["missing_frames"], abs(r["worst_score"])))
    s["worst"] = dict(k=wr["k"], pts=wr["worst_pts"])
    png = f"{out}-case{case}-worst.png"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-ss", str(wr["worst_pts"]), "-i", video, "-frames:v", "1", png])
    s["worst"]["png"] = png
    summary["cases"][case] = s
json.dump(summary, open(out + "-summary.json", "w"), indent=1)
print(json.dumps(summary, indent=1))
