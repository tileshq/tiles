#!/usr/bin/env python3
"""mcolour.py: motion.py's COLOUR judge over stills (tiles-motion-checks, 31 Dec 2026).

  mcolour.py --stills INDEX --calib PNG --size ROWS COLS (--script-mac REC | --script-linux OUT TIMING | --relay FILE)
             --marks MARKS [--epoch] [--offset S] [--at 1.0,end] [--bg R,G,B] [--cal CW,DX,CH,DY]

INDEX: lines "<epoch s> <path.png>" (a burst's stills, made PNG: sips -s format png on a Mac, convert on Linux).
CALIB: a still of the same window showing a full row of solid blocks on the screen's first and last rows (the row script
prints it before tiles starts), from which the cell grid in the still's pixels is read (ofs.calib).
For each chart of MARKS (as motion.py reads them), the stills nearest each time in --at (seconds after the card's
arrival, or "end" for the window's end) are judged: the room's cells right of the card (its rows, from the picture's
right edge to the text area's) must be the harness's background (BG, else each still's commonest colour); over 20% of
them off it by more than 24 in a channel is a panel fill: FAIL. --offset: seconds added to the stream's times to make
them epoch (Linux script -T has no clock of its own). --cal: the grid given in the stills' pixels, instead of CALIB's
(CALIB is then only read for its width)."""
import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import motion, ofs  # noqa: E402


def luma_frame(png):
    w, h, rows = png
    return ofs.Frame([bytes((r[3 * x] * 3 + r[3 * x + 1] * 6 + r[3 * x + 2]) // 10 for x in range(w)) for r in rows], w, False)


def main(a):
    def opt(n, k=1):
        if n not in a:
            return None
        i = a.index(n)
        return a[i + 1:i + 1 + k] if k > 1 else a[i + 1]
    if opt("--relay"):
        recs = motion.from_relay(opt("--relay"))
    elif opt("--script-linux", 2):
        recs = motion.from_script_linux(*opt("--script-linux", 2))
    else:
        recs = motion.from_script_mac(opt("--script-mac"))
    off = float(opt("--offset") or 0)
    recs = [(k, t + off, b) for k, t, b in recs]
    rows, cols = (int(x) for x in opt("--size", 2))
    fr = motion.frames(recs, rows, cols)
    stills = []
    for l in open(opt("--stills")):
        p = l.split(None, 1)
        if len(p) == 2:
            stills.append((float(p[0]), p[1].strip()))
    stills.sort()
    cal_png = ofs.png_rgb(opt("--calib"))
    cal = tuple(float(x) for x in opt("--cal").split(",")) if opt("--cal") else ofs.calib(luma_frame(cal_png), rows, cols)
    if not cal:
        print("COLOUR NOT RUN: no cell grid read from the calibration still %s" % opt("--calib"))
        return 2
    geo = ofs.Geo(cal, cal_png[0])
    bg = tuple(int(x) for x in opt("--bg").split(",")) if opt("--bg") else None
    ats = (opt("--at") or "1.0,end").split(",")
    marks = [l.split(None, 2) for l in open(opt("--marks")) if l.strip()]
    charts = [(float(m[0]), m[2].strip() if len(m) > 2 else "") for m in marks if m[1] == "chart"]
    ends = [float(m[0]) for m in marks if m[1] == "end"]
    worst = "PASS"
    print("cell grid %.2f x %.2f px at %.0f,%.0f in the stills (%s)" % (cal[0], cal[2], cal[1], cal[3], os.path.basename(opt("--calib"))))
    for j, (ta, lab) in enumerate(charts):
        nxt = [c[0] for c in charts[j + 1:]] + [e for e in ends if e > ta]
        te = min(nxt) if nxt else fr[-1][0]
        t_a = motion.arrival(fr, ta, te)
        if t_a is None:
            print("%-10s COLOUR   NOT RUN no card arrived" % lab)
            continue
        for at in ats:
            want = te - 0.2 if at == "end" else t_a + float(at)
            t, p = min(stills, key=lambda s: abs(s[0] - want))
            st = [f for f in fr if f[0] <= t]
            c = motion.card_of(st[-1][1]) if st and st[-1][1] else None
            if not c:
                print("%-10s COLOUR   NOT RUN %s: no card on the screen at %.3f" % (lab, os.path.basename(p), t))
                continue
            png = ofs.png_rgb(p)
            w = png[0]
            y0, y1 = geo.rows(w, c[0], c[0] + c[2])
            xa, xr = geo.cols(w, c[1], c[1] + c[3])
            x1 = geo.cols(w, 0, cols)[1]
            v, line = motion.colour(png, (xa, y0, x1, y1, xr), bg)
            print("%-10s COLOUR   %-7s %s (%+.3f s after the arrival): %s" % (lab, v, os.path.basename(p), t - t_a, line))
            if v == "FAIL":
                worst = "FAIL"
    print("colour: %s" % worst)
    return 0 if worst == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
