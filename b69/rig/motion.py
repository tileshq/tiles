#!/usr/bin/env python3
"""motion.py: the motion judges of the owner-flow suite and the Grok Mac rows (tiles-motion-checks, 31 Dec 2026).

Every frame a terminal that honours synchronized output (DEC 2026) would show is rebuilt from Tiles' own output, timed,
with ofs.py's VT (text cells plus a picture layer: kitty placements, placeholder cells, sixel). Judged from a chart's
arrival to the turn's end:

  ENTRANCE  at least 5 distinct card states over 300-500 ms after the card's first picture (a state: the set of pictures
            on screen, each by its placement and its image's upload count, so a re-upload under one id counts too)
  BLINK     no span of at most 1 s in which a shown card's rows lose their picture while its room (blank rows) stays
  VANISH    no card, or card and room, that leaves and comes back (a span over 1 s, or the room's rows filled meanwhile),
            unless it left by the screen's top or foot edge (a scroll)
  LINE      the text line next to the card (the nearest one above it and the nearest one below it at the settle) keeps
            its distance from the card in every frame both are on screen with the card uncut ("design moves it": text that
            moves the card and the line together keeps the distance)
  COLOUR    (stills only, see colour()) the room's cells beside a card are the harness's background, not a panel grey

Inputs (one of):
  --relay FILE                  the owner-flow suite's relay log (kind, f64 s, u32 length; 'o' out, 'i' in, 'w' size)
  --script-linux OUT TIMING     util-linux `script -T TIMING -O OUT` (classic "<delay> <bytes>" timing)
  --script-mac FILE             macOS `script -r FILE` (records: u64 len, u64 s, u32 us, u32 direction, then data)
Then: --size ROWS COLS [--cell W H] --marks FILE (lines "<t> chart <label>" and "<t> end <label>", t in the stream's
seconds, or epoch seconds when --epoch) [--json OUT]. Prints one verdict line a judge a chart, then PASS/FAIL.

Stdlib only; bash 3.2 / macOS python3 safe. Needs ofs.py next to it."""
import json, os, re, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ofs  # noqa: E402

SYNC = re.compile(rb"(?=\x1b\[\?2026[hl])")


# --- streams -> [(kind, t, bytes)]

def from_relay(path):
    data, out, i = open(path, "rb").read(), [], 0
    while i + 13 <= len(data):
        k = data[i:i + 1]
        t = struct.unpack_from("<d", data, i + 1)[0]
        n = struct.unpack_from("<I", data, i + 9)[0]
        if i + 13 + n > len(data):
            break
        out.append((k, t, data[i + 13:i + 13 + n]))
        i += 13 + n
    return out


def from_script_linux(out_path, timing_path):
    data = open(out_path, "rb").read()
    if data.startswith(b"Script started"):
        data = data[data.index(b"\n") + 1:]
    out, t, off = [], 0.0, 0
    for line in open(timing_path):
        p = line.split()
        if len(p) != 2:
            continue
        t += float(p[0])
        n = int(p[1])
        out.append((b"o", t, data[off:off + n]))
        off += n
    return out


def from_script_mac(path):
    """BSD script(1) -r: struct stamp {u64 scr_len; u64 scr_sec; u32 scr_usec; u32 scr_direction} + scr_len bytes.
    Directions: 's' start, 'i' input, 'o' output, 'e' end. Little-endian on every Mac."""
    data, out, i = open(path, "rb").read(), [], 0
    while i + 24 <= len(data):
        n, sec, usec, d = struct.unpack_from("<QQII", data, i)
        if i + 24 + n > len(data):
            break
        k = bytes([d & 0xff])
        if k in (b"o", b"i"):
            out.append((k, sec + usec / 1e6, data[i + 24:i + 24 + n]))
        i += 24 + n
    return out


# --- frames

class MVT(ofs.VT):
    """ofs.VT plus each image's upload count (a re-upload under one id is a new picture state)."""

    def reset(s, rows, cols):
        super().reset(rows, cols)
        s.gen = getattr(s, "gen", {})
        s.virt_i = None

    def kitty(s, k):
        a = k.get("a", "t")
        i = k.get("i") or k.get("I")
        if a in ("t", "T") and i:
            s.gen[i] = s.gen.get(i, 0) + 1
        if a in ("T", "p") and k.get("U") == "1" and i:
            s.virt_i = i
        super().kitty(k)

    def shown(s):
        rs = []
        for (y, x, r, c, key) in s.rects():
            if key.startswith("k"):
                img = key[1:].split(".")[0]
                g = s.gen.get(img, 0)
            elif key.startswith("ph"):
                g = (s.virt_i, s.gen.get(s.virt_i, 0))
            else:
                g = 0
            rs.append((y, x, r, c, key, g))
        return tuple(sorted(rs)), tuple(s.visible())


def frames(recs, rows, cols, cell=(10, 20)):
    """Every state shown, as (t, rects, lines): rects (y, x, rows, cols, key, gen) on screen, lines the readable text.
    A state inside a synchronized update is never shown (one left open over 1 s counts as ended)."""
    vt = MVT(rows, cols, cell)
    out, since, last = [], None, None
    for k, t, b in recs:
        if k == b"w":
            try:
                rr, cc = (int(x) for x in b.split())
                if (rr, cc) != (vt.rows, vt.cols):
                    vt.resize(rr, cc)
            except ValueError:
                pass
            continue
        if k != b"o":
            continue
        for part in SYNC.split(b):
            vt.feed(part, t)
            if vt.sync:
                since = since if since is not None else t
                if t - since <= 1.0:
                    continue
            else:
                since = None
            st = vt.shown()
            if st != last:
                out.append((t, st[0], st[1]))
                last = st
    return out


def shift(pls, ls, lo=0, hi=None):
    """How far the text moved between two frames' lines: the commonest row change of the lines that stand once in both
    (rows lo..hi of the first), or None when no line matches."""
    from collections import Counter
    hi = len(pls) if hi is None else hi
    pa = Counter(l for l in pls if l.strip())
    ca = Counter(l for l in ls if l.strip())
    ys = {l: y for y, l in enumerate(ls)}
    ds = [ys[l] - y for y, l in enumerate(pls) if lo <= y < hi and l.strip() and pa[l] == 1 and ca.get(l) == 1]
    return Counter(ds).most_common(1)[0][0] if ds else None


def rows_of(rects, rows):
    return {y for (y0, x, r, c, k, g) in rects for y in range(y0, y0 + r)}


def card_of(rects):
    """The lowest picture (the newest card is the lowest in a chat)."""
    return max(rects, key=lambda q: (q[0] + q[2], q[2] * q[3])) if rects else None


# --- judges

def arrival(fr, t_ask, t_end):
    before = [f for f in fr if f[0] <= t_ask]
    r0 = before[-1][1] if before else ()
    bot0 = max([y + r for (y, x, r, c, k, g) in r0] or [-1])
    keys0 = {k for (y, x, r, c, k, g) in r0}
    for t, rects, lines in fr:
        if t <= t_ask or t > t_end:
            continue
        if len(rects) > len(r0) or any(y + r > bot0 and k not in keys0 for (y, x, r, c, k, g) in rects):
            return t
    return None


def j_entrance(fr, t_a):
    """States counted only while the card's foot and left edge stand where its first picture stood (a move is no
    entrance step)."""
    win = [f for f in fr if t_a <= f[0] <= t_a + 0.6 and f[1]]
    if not win:
        return "FAIL", "no picture in the 600 ms after the arrival"
    c0 = card_of(win[0][1])
    win = [f for f in win if card_of(f[1])[0] + card_of(f[1])[2] == c0[0] + c0[2] and card_of(f[1])[1] == c0[1]]
    sigs, firsts = [], []
    for t, rects, lines in win:
        sig = tuple((k, g) for (y, x, r, c, k, g) in rects)
        if sig not in sigs:
            sigs.append(sig)
            firsts.append(t)
    span = (firsts[-1] - firsts[0]) if firsts else 0.0
    ok = len(sigs) >= 5 and span >= 0.3
    return ("PASS" if ok else "FAIL"), "%d distinct card states in the 600 ms after the first picture, over %.0f ms (need 5 over 300-500 ms)" % (len(sigs), span * 1000)


def drops(fr, t_a, t_end, rows):
    """Spans in which the picture rows on screen fall to half or less of the level just before (a level of 4 rows or
    more), until they come back to over half. Each: (t0, t1 or None, rows before, the card rect before, the frame lines
    during, edge) - edge when the card before stood against the screen's top or foot (a scroll took it off)."""
    out, cur, prev = [], None, None
    for t, rects, lines in fr:
        if t < t_a or t > t_end:
            prev = (t, rects, lines)
            continue
        n = len(rows_of(rects, rows))
        if cur is None and prev is not None:
            n0 = len(rows_of(prev[1], rows))
            if n0 >= 4 and n <= n0 // 2:
                c = card_of(prev[1])
                edge = c is not None and (c[0] == 0 or c[0] + c[2] >= rows)
                d = shift(prev[2], lines)
                if c is not None and d and (c[0] + d + c[2] <= 1 or c[0] + d >= rows - 1 or abs(d) >= c[2] // 2):
                    edge = True  # the text moved far enough to take the card off (a page scroll): not a blink
                cur = [t, None, n0, c, [lines], edge]
        elif cur is not None:
            if n > cur[2] // 2:
                cur[1] = t
                out.append(cur)
                cur = None
            else:
                cur[4].append(lines)
        prev = (t, rects, lines)
    if cur is not None:
        out.append(cur)
    return out


def room_kept(c, lines_list):
    """Whether the card's room stayed: in every frame of the span a blank band of the card's columns, at least 80% of
    its rows tall, stands within 8 rows of its place (text that scrolled in the span moves the room with it)."""
    if c is None:
        return True
    y0, x, r, cc = c[0], c[1], c[2], c[3]
    for lines in lines_list:
        run = best = 0
        for y in range(max(0, y0 - 8), min(len(lines), y0 + r + 8)):
            cells = lines[y][x:x + cc]
            if sum(1 for ch in cells if ch != " ") <= 0.1 * max(1, len(cells)):
                run += 1
                best = max(best, run)
            else:
                run = 0
        if best < 0.8 * min(r, len(lines) - 1):
            return False
    return True


def j_blink_vanish(fr, t_a, t_end, rows):
    bl, va = [], []
    for t0, t1, n0, c, ls, edge in drops(fr, t_a, t_end, rows):
        if t1 is None:
            continue  # it never came back in the window: a card that left is not judged here
        if edge:
            continue  # left by the screen's edge: a scroll
        kept = room_kept(c, ls)
        d = (t1 - t0) * 1000
        if d <= 1000 and kept:
            bl.append("%+.3f to %+.3f s %.0f ms (%d rows, room kept)" % (t0 - t_a, t1 - t_a, d, n0))
        else:
            va.append("%+.3f to %+.3f s %.0f ms (%d rows, %s)" % (t0 - t_a, t1 - t_a, d, n0, "room kept" if kept else "room gone"))
    b = ("FAIL" if bl else "PASS"), "%d blink spans%s" % (len(bl), (": " + "; ".join(bl[:6])) if bl else "")
    v = ("FAIL" if va else "PASS"), "%d vanish-and-return spans%s" % (len(va), (": " + "; ".join(va[:6])) if va else "")
    return b, v


def settle_card(fr, t_a, t_end):
    """The arriving card at the settle: the last frame in the window holding a picture at or below the arrival's
    lowest picture place, and that frame's index."""
    best = None
    for i, (t, rects, lines) in enumerate(fr):
        if t_a <= t <= t_end and rects:
            best = (i, card_of(rects))
    return best


def neighbours(lines, c):
    """The nearest non-blank text lines above and below card C (within 4 rows), each (row, text); a line on the screen's
    first two rows (a harness's header) is not taken."""
    y0, r = c[0], c[2]
    up = dn = None
    for y in range(y0 - 1, max(1, y0 - 5), -1):
        if lines[y].strip():
            up = (y, lines[y].strip())
            break
    for y in range(y0 + r, min(len(lines), y0 + r + 4)):
        if lines[y].strip():
            dn = (y, lines[y].strip())
            break
    return up, dn


def j_line(fr, t_a, t_end, rows, near=6):
    """The text next to the card moves with it. Between each two frames of the window that both show the card (its foot on
    the screen, so a card cut at its top still counts; a card cut at its foot by a harness's box moves by its top, so
    either edge moving with the text is in step), the text lines within NEAR rows of the card that are in both frames
    (each once) are matched; when they moved by one amount and the card by another, the text next to the card moved
    without it (or the card without its text): a jump. A harness's fixed lines (a (row, text) in 80% or more of the
    window's frames: a header, the input box) are not read. A design move keeps both together and passes."""
    win = [f for f in fr if t_a <= f[0] <= t_end]
    if not win:
        return "NOT RUN", "no frame in the window"
    from collections import Counter
    cnt = Counter((y, l) for t, r, ls in win for y, l in enumerate(ls) if l.strip())
    chrome = {k for k, n in cnt.items() if n >= 0.8 * len(win)}
    moves, seen = [], 0
    prev = None
    for t, rects, ls in win:
        c = card_of(rects)
        if not c or c[0] + c[2] >= rows:
            prev = None
            continue
        if prev is not None:
            pt, pc, pls = prev
            dc = (c[0] + c[2]) - (pc[0] + pc[2])
            dt = c[0] - pc[0]  # a card cut at its foot (by a harness's box) moves by its top
            ca = Counter(l for y, l in enumerate(ls) if l.strip() and (y, l) not in chrome)
            pa = Counter(l for y, l in enumerate(pls) if l.strip() and (y, l) not in chrome)
            ys = {l: y for y, l in enumerate(ls)}
            pys = {l: y for y, l in enumerate(pls)}
            lo, hi = pc[0] - near, pc[0] + pc[2] + near
            ds = [ys[l] - pys[l] for l in pa if pa[l] == 1 and ca.get(l) == 1 and lo <= pys[l] < hi]
            if ds and pc[0] + pc[2] >= rows:
                ds = []  # the card before stood against the foot: its foot was not its own
            if ds:
                seen += 1
                d = Counter(ds).most_common(1)[0][0]
                if d != dc and d != dt:
                    moves.append("%+.3f s the card's foot %+d rows and top %+d, the text by it %+d" % (t - t_a, dc, dt, d))
        prev = (t, c, ls)
    return ("FAIL" if moves else "PASS"), "%d of %d frame steps read with the card and the text next to it out of step%s" % (
        len(moves), seen, (": " + "; ".join(moves[:5])) if moves else "")


def colour(png, rect_px, bg=None, tol=24):
    """COLOUR on one still. PNG: (w, h, rows) as ofs.png_rgb gives it (each row 3 bytes a pixel). RECT_PX: (x0, y0, x1, y1,
    xr) in the still's pixels: the card's rows y0..y1, the text area's right edge x1, the card's picture's right edge xr.
    The room's cells right of the picture (xr .. x1) are sampled and compared with BG (else the still's commonest colour,
    the harness's background). A fill: over 20% of those samples off BG by more than TOL in a channel. (verdict, line)."""
    w, h, rows = png
    x0, y0, x1, y1, xr = rect_px
    from collections import Counter
    px = lambda x, y: tuple(rows[y][3 * x:3 * x + 3])
    if bg is None:
        bg = Counter(px(x, y) for y in range(0, h, 7) for x in range(0, w, 7)).most_common(1)[0][0]
    samp = [px(x, y) for y in range(max(0, y0), min(h, y1), 3) for x in range(max(0, xr + 2), min(w, x1), 3)]
    if not samp:
        return "NOT RUN", "no room beside the card to sample"
    off = [q for q in samp if max(abs(q[j] - bg[j]) for j in range(3)) > tol]
    grey = [q for q in off if max(q) - min(q) <= 24]
    share = len(off) / float(len(samp))
    common = Counter(off).most_common(1)[0][0] if off else None
    return ("FAIL" if share > 0.2 else "PASS"), "%.0f%% of %d samples of the room beside the card off the background %s (%d of them grey; commonest %s)" % (
        share * 100, len(samp), bg, len(grey), common)


def main(a):
    def opt(n, k=1):
        if n not in a:
            return None
        i = a.index(n)
        return a[i + 1:i + 1 + k] if k > 1 else a[i + 1]
    if opt("--relay"):
        recs = from_relay(opt("--relay"))
    elif opt("--script-linux", 2):
        recs = from_script_linux(*opt("--script-linux", 2))
    elif opt("--script-mac"):
        recs = from_script_mac(opt("--script-mac"))
    else:
        sys.exit(__doc__)
    rows, cols = (int(x) for x in opt("--size", 2))
    cell = tuple(int(x) for x in (opt("--cell", 2) or (10, 20)))
    t0 = recs[0][1] if recs else 0.0
    epoch = "--epoch" in a
    fr = frames(recs, rows, cols, cell)
    marks = []
    for l in open(opt("--marks")):
        p = l.split(None, 2)
        if len(p) >= 2:
            marks.append((float(p[0]) - (0 if not epoch else 0), p[1], p[2].strip() if len(p) > 2 else ""))
    if not epoch:
        fr = [(t - t0, r, l) for t, r, l in fr]  # stream seconds from its first record
    charts = [m for m in marks if m[1] == "chart"]
    ends = [m for m in marks if m[1] == "end"]
    res, worst = [], "PASS"
    for j, (ta, _, lab) in enumerate(charts):
        nxt = [m[0] for m in charts[j + 1:]] + [m[0] for m in ends if m[0] > ta]
        te = min(nxt) if nxt else (fr[-1][0] if fr else ta)
        t_a = arrival(fr, ta, te)
        row = {"chart": lab, "ask": ta, "end": te}
        if t_a is None:
            row["arrival"] = None
            row["verdicts"] = {"ENTRANCE": ("NOT RUN", "no card arrived between %.3f and %.3f" % (ta, te))}
        else:
            row["arrival"] = t_a
            print("%-10s arrival  at %.3f s (ask at %.3f, window to %.3f)" % (lab, t_a, ta, te))
            b, v = j_blink_vanish(fr, t_a, te, rows)
            row["verdicts"] = {"ENTRANCE": j_entrance(fr, t_a), "BLINK": b, "VANISH": v, "LINE": j_line(fr, t_a, te, rows)}
        res.append(row)
        for k, (vv, line) in row["verdicts"].items():
            print("%-10s %-8s %-7s %s" % (lab, k, vv, line))
            if vv == "FAIL":
                worst = "FAIL"
    print("times are seconds after each chart's arrival (its first new picture)")
    print("frames %d (states a sync-honouring terminal shows), charts %d: %s" % (len(fr), len(charts), worst))
    if opt("--json"):
        json.dump({"frames": len(fr), "charts": res, "verdict": worst}, open(opt("--json"), "w"), indent=1)
    return 0 if worst == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
