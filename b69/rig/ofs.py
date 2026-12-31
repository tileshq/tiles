"""The owner-flow suite's judges (shared by the runner on the Mac and by the fm-vps rehearsal world).

VT: enough of a terminal to replay what Tiles wrote (the relay log): text cells, the main and alternate screens, scroll
regions, and a picture layer: kitty placements (a=T, a=p, with c= and r= or the image's size), kitty placeholder cells
(U+10EEEE), sixel pictures; deletes (a=d) and ED 2 take placements off. Lines scrolled off the main screen go to `hist`, and
placements scroll with the text, as a kitty-protocol terminal moves them.

The judges work on "frames": a frame is a list of rows (the window's pixel rows on the Mac, each a tuple of column-block
lumas; its text lines in a rehearsal, where a picture cell reads as the block character), and GEO maps cell rows and
columns to frame rows and columns."""
import re, struct, zlib
from collections import Counter

PH = "\U0010eeee"
BLOCK = "\u2593"
TAG = re.compile(r"\[tile:([0-9a-f]{6})")
KITTY = re.compile(r"^G([^;]*)")
BORDER = set("\u2502\u2503\u2551|\u2500\u2501\u2550\u256d\u256e\u256f\u2570\u250c\u2510\u2514\u2518\u251c\u2524\u2588\u258c\u2590\u23ba\u23bd ")


class VT:
    """A screen with a picture layer. pics: key -> [y, x, rows, cols, alt, t_placed] (y screen row, may go negative as
    the text scrolls up)."""

    def __init__(s, rows, cols, cell_px=(16, 32)):
        s.cell_px = cell_px
        s.reset(rows, cols)
        s.hist = []
        s.images = {}  # kitty image id -> (pixel width, pixel height)
        s.n = 0
        s.t = 0.0

    def reset(s, rows, cols):
        s.rows, s.cols = rows, cols
        s.main = s.blank()
        s.alt = None
        s.y = s.x = 0
        s.saved = (0, 0)
        s.top, s.bot = 0, rows - 1
        s.state, s.buf = "text", ""
        s.dec = __import__("codecs").getincrementaldecoder("utf-8")("replace")
        s.pics = {}
        s.virt_t = None  # when the newest virtual placement (placeholder cells) was made
        s.wrap = False
        s.sync = False

    def blank(s):
        return [[" "] * s.cols for _ in range(s.rows)]

    @property
    def g(s):
        return s.alt if s.alt is not None else s.main

    def resize(s, rows, cols):
        for name in ("main", "alt"):
            g = getattr(s, name)
            if g is None:
                continue
            g = [(r + [" "] * cols)[:cols] for r in g]
            while len(g) > rows:
                line = g.pop(0)
                if name == "main":
                    s.hist.append("".join(line).rstrip())
                    s.shift_pics(-1, False, 0, s.rows - 1)
            while len(g) < rows:
                g.append([" "] * cols)
            setattr(s, name, g)
        s.rows, s.cols = rows, cols
        s.top, s.bot = 0, rows - 1
        s.y, s.x = min(s.y, rows - 1), min(s.x, cols - 1)

    def shift_pics(s, dy, alt, top, bot):
        for k, p in list(s.pics.items()):
            if p[4] == alt and top <= p[0] <= bot or (p[4] == alt and dy < 0 and top == 0 and p[0] < 0):
                p[0] += dy

    def scroll(s, n=1):
        for _ in range(n):
            g = s.g
            line = g.pop(s.top)
            if s.alt is None and s.top == 0:
                s.hist.append("".join(line).rstrip())
                if len(s.hist) > 4000:
                    del s.hist[:1000]
            g.insert(s.bot, [" "] * s.cols)
            alt = s.alt is not None
            for k, p in list(s.pics.items()):
                if p[4] != alt:
                    continue
                if s.top == 0 and s.bot == s.rows - 1 and not alt:
                    p[0] -= 1  # a full-screen scroll of the main screen: the picture goes up with the text, into the history
                elif s.top <= p[0] <= s.bot:
                    p[0] -= 1
                    if p[0] < s.top:
                        del s.pics[k]  # scrolled out of a region: gone

    def rscroll(s, n=1):
        for _ in range(n):
            g = s.g
            g.insert(s.top, [" "] * s.cols)
            del g[s.bot + 1]
            alt = s.alt is not None
            for k, p in list(s.pics.items()):
                if p[4] == alt and s.top <= p[0] <= s.bot:
                    p[0] += 1
                    if p[0] > s.bot:
                        del s.pics[k]

    def lf(s):
        if s.y == s.bot:
            s.scroll()
        elif s.y < s.rows - 1:
            s.y += 1

    def put(s, ch):
        if __import__("unicodedata").combining(ch) and s.x > 0 and not s.wrap:
            s.g[s.y][s.x - 1] += ch
            return
        if __import__("unicodedata").combining(ch) and s.wrap:
            s.g[s.y][s.cols - 1] += ch
            return
        if s.wrap:
            s.x, s.wrap = 0, False
            s.lf()
        s.g[s.y][s.x] = ch
        if s.x == s.cols - 1:
            s.wrap = True
        else:
            s.x += 1

    def feed(s, data, t=0.0):
        s.t = t
        for ch in s.dec.decode(data):
            st = s.state
            if st == "text":
                if ch == "\x1b":
                    s.state, s.buf = "esc", ""
                elif ch == "\r":
                    s.x, s.wrap = 0, False
                elif ch == "\n" or ch == "\x0b" or ch == "\x0c":
                    s.wrap = False
                    s.lf()
                elif ch == "\b":
                    s.x, s.wrap = max(0, s.x - 1), False
                elif ch == "\t":
                    s.x = min(s.cols - 1, (s.x // 8 + 1) * 8)
                elif ch >= " " and ch != "\x7f":
                    s.put(ch)
            elif st == "esc":
                s.wrap = False
                if ch == "[":
                    s.state, s.buf = "csi", ""
                elif ch in "]P_^X":
                    s.state, s.kind, s.buf = "str", ch, ""
                elif ch in "()#%":
                    s.state = "skip1"
                elif ch == "7":
                    s.saved, s.state = (s.y, s.x), "text"
                elif ch == "8":
                    (s.y, s.x), s.state = s.saved, "text"
                elif ch == "c":
                    s.reset(s.rows, s.cols)
                elif ch == "M":
                    if s.y == s.top:
                        s.rscroll()
                    else:
                        s.y = max(0, s.y - 1)
                    s.state = "text"
                elif ch == "D":
                    s.lf()
                    s.state = "text"
                elif ch == "E":
                    s.x = 0
                    s.lf()
                    s.state = "text"
                else:
                    s.state = "text"
            elif st == "skip1":
                s.state = "text"
            elif st == "str":
                if ch == "\x07":
                    s.string(s.kind, s.buf)
                    s.state = "text"
                elif ch == "\x1b":
                    s.state = "strend"
                else:
                    if len(s.buf) < 4096:  # a picture's data is not kept: only its keys are read
                        s.buf += ch
            elif st == "strend":
                if ch == "\\":
                    s.string(s.kind, s.buf)
                    s.state = "text"
                else:
                    s.state = "str"
            elif st == "csi":
                if "\x40" <= ch <= "\x7e":
                    s.csi(s.buf, ch)
                    s.state = "text"
                else:
                    s.buf += ch
        s.n += 1

    def keys(s, head):
        return dict(kv.split("=", 1) for kv in head.split(",") if "=" in kv)

    def string(s, kind, buf):
        if kind == "_":
            m = KITTY.match(buf)
            if m:
                s.kitty(s.keys(m.group(1)))
        elif kind == "P":
            m = re.match(r"[0-9;]*q\"(\d+);(\d+);(\d+);(\d+)", buf)
            if m or re.match(r"[0-9;]*q", buf):
                w, h = (int(m.group(3)), int(m.group(4))) if m else (s.cell_px[0] * 10, s.cell_px[1] * 5)
                r, c = -(-h // s.cell_px[1]), -(-w // s.cell_px[0])
                s.pics["sixel-%d" % s.n] = [s.y, s.x, r, c, s.alt is not None, s.t]

    def kitty(s, k):
        a = k.get("a", "t")
        i, p = k.get("i", "0"), k.get("p", "0")
        if a in ("t", "T") and k.get("s") and k.get("v"):
            s.images[i] = (int(k["s"]), int(k["v"]))
        if a in ("T", "p"):
            if k.get("U") == "1":
                s.virt_t = s.t
                return  # a virtual placement: its cells are the placeholder characters
            w, h = s.images.get(i, (0, 0))
            c = int(k.get("c", 0)) or (-(-w // s.cell_px[0]) if w else 0)
            r = int(k.get("r", 0)) or (-(-h // s.cell_px[1]) if h else 0)
            if not (c and r):
                return
            s.pics["k%s.%s" % (i, p)] = [s.y, s.x, r, c, s.alt is not None, s.t]
            if k.get("C") != "1":
                s.x = min(s.cols - 1, s.x + c)
                for _ in range(r - 1):
                    s.lf()
        elif a == "d":
            d = k.get("d", "a")
            if d in ("a", "A"):
                s.pics = {kk: v for kk, v in s.pics.items() if not kk.startswith("k")}
            elif d in ("i", "I"):
                for kk in [kk for kk in s.pics if kk.startswith("k%s." % i) and (p == "0" or kk == "k%s.%s" % (i, p))]:
                    del s.pics[kk]
                if d == "I":
                    s.images.pop(i, None)
            elif d in ("c", "C", "p", "P"):
                for kk, v in list(s.pics.items()):
                    if v[0] <= s.y < v[0] + v[2] and v[1] <= s.x < v[1] + v[3]:
                        del s.pics[kk]
            else:
                pass

    def csi(s, p, f):
        priv = p[:1] in "?<>=" and p[:1] or ""
        body = p[len(priv):].rstrip(" $!\"'")
        a = [int(x) if x.isdigit() else 0 for x in re.split("[;:]", body)] if body else []
        n = lambda i=0, d=1: (a[i] if len(a) > i and a[i] else d)
        s.wrap = False
        if priv == "?" and f in "hl" and 2026 in a:
            s.sync = f == "h"  # a synchronized update: a terminal that honours it shows nothing of it until it ends
        if priv == "?" and f in "hl":
            if 1049 in a or 47 in a or 1047 in a:
                if f == "h" and s.alt is None:
                    s.saved = (s.y, s.x)
                    s.alt = s.blank()
                    s.pics = {k: v for k, v in s.pics.items() if not v[4]}
                elif f == "l" and s.alt is not None:
                    s.alt = None
                    s.y, s.x = s.saved
                    s.pics = {k: v for k, v in s.pics.items() if not v[4]}
            return
        if priv:
            return
        if f in "Hf":
            s.y, s.x = min(s.rows, n(0)) - 1, min(s.cols, n(1)) - 1
        elif f == "A":
            s.y = max(s.top if s.y >= s.top else 0, s.y - n())
        elif f == "B":
            s.y = min(s.bot if s.y <= s.bot else s.rows - 1, s.y + n())
        elif f == "C":
            s.x = min(s.cols - 1, s.x + n())
        elif f == "D":
            s.x = max(0, s.x - n())
        elif f == "E":
            s.y, s.x = min(s.rows - 1, s.y + n()), 0
        elif f == "F":
            s.y, s.x = max(0, s.y - n()), 0
        elif f in "G`":
            s.x = min(s.cols, n()) - 1
        elif f == "d":
            s.y = min(s.rows, n()) - 1
        elif f == "J":
            m, g = n(0, 0), s.g
            rows = range(s.y + 1, s.rows) if m == 0 else range(0, s.y) if m == 1 else range(s.rows)
            for r in rows:
                g[r] = [" "] * s.cols
            if m == 0:
                g[s.y][s.x:] = [" "] * (s.cols - s.x)
            elif m == 1:
                g[s.y][:s.x + 1] = [" "] * (s.x + 1)
            if m in (2, 3):  # an erase of the whole screen takes the real placements off it (kitty)
                alt = s.alt is not None
                s.pics = {k: v for k, v in s.pics.items() if v[4] != alt or not k.startswith("k")}
        elif f == "K":
            m, r = n(0, 0), s.g[s.y]
            if m == 0:
                r[s.x:] = [" "] * (s.cols - s.x)
            elif m == 1:
                r[:s.x + 1] = [" "] * (s.x + 1)
            else:
                r[:] = [" "] * s.cols
        elif f == "X":
            k = min(n(), s.cols - s.x)
            s.g[s.y][s.x:s.x + k] = [" "] * k
        elif f == "r":
            s.top, s.bot = n(0) - 1, min(s.rows, n(1, s.rows)) - 1
            s.y = s.x = 0
        elif f == "S":
            s.scroll(n())
        elif f == "T":
            s.rscroll(n())
        elif f in "LM":
            if s.top <= s.y <= s.bot:
                top0 = s.top
                s.top = s.y
                if f == "L":
                    s.rscroll(n())
                else:
                    for _ in range(n()):
                        g = s.g
                        del g[s.y]
                        g.insert(s.bot, [" "] * s.cols)
                        alt = s.alt is not None
                        for k, pp in list(s.pics.items()):
                            if pp[4] == alt and s.y <= pp[0] <= s.bot:
                                pp[0] -= 1
                                if pp[0] < s.y:
                                    del s.pics[k]
                s.top = top0
        elif f == "P":
            r = s.g[s.y]
            k = min(n(), s.cols - s.x)
            del r[s.x:s.x + k]
            r += [" "] * k
        elif f == "@":
            r = s.g[s.y]
            for _ in range(min(n(), s.cols - s.x)):
                r.insert(s.x, " ")
                r.pop()

    # --- what the screen shows

    def rects(s):
        """Every picture on the screen in view: (top row, left col, rows, cols, key), placeholder runs included, cut to the
        screen (a placement scrolled partly up shows its lower part)."""
        alt = s.alt is not None
        out = []
        for k, (y, x, r, c, a, t) in s.pics.items():
            if a != alt:
                continue
            y0, y1 = max(0, y), min(s.rows, y + r)
            if y1 > y0 and x < s.cols:
                out.append((y0, x, y1 - y0, min(c, s.cols - x), k))
        for (y0, x0, r, c) in s.ph_rects():
            out.append((y0, x0, r, c, "ph%d.%d" % (y0, x0)))
        return out

    def ph_rects(s):
        """Placeholder cells joined into rectangles: runs on a row, runs that line up on the rows under them."""
        runs = []
        for y, row in enumerate(s.g):
            x = 0
            while x < s.cols:
                if row[x][:1] == PH:
                    x0 = x
                    while x < s.cols and row[x][:1] == PH:
                        x += 1
                    runs.append((y, x0, x - x0))
                else:
                    x += 1
        out = []
        for y, x0, w in runs:
            for o in out:
                if o[1] == x0 and o[3] == w and o[0] + o[2] == y:
                    o[2] += 1
                    break
            else:
                out.append([y, x0, 1, w])
        return [tuple(o) for o in out]

    def covered(s):
        cov = set()
        for y0, x0, r, c, _ in s.rects():
            for yy in range(y0, y0 + r):
                for xx in range(x0, x0 + c):
                    cov.add((yy, xx))
        return cov

    def line(s, y):
        return "".join(ch[:1] for ch in s.g[y])

    def faults(s):
        """What a person would see wrong on this screen: a block row's tag in view (a raw row), and harness text under a
        picture (a card over text). Each: (kind, row, text)."""
        cov = s.covered()
        out = []
        for y in range(s.rows):
            ln = s.line(y)
            vis = "".join(ch if (y, x) not in cov else " " for x, ch in enumerate(ln))
            if TAG.search(vis):
                out.append(("raw", y, vis.strip()[:120]))
            under = "".join(ch for x, ch in enumerate(ln) if (y, x) in cov and ch != PH)
            if TAG.search(ln):
                continue  # a block row under its card: the tag is what the card hides
            bad = "".join(ch for ch in under if ch not in BORDER)
            if bad:
                out.append(("over", y, "".join(ch if (y, x) in cov else "." for x, ch in enumerate(ln)).strip(".")[:120]))
        return out

    def visible(s):
        """The harness text a person can read: each screen line with every cell under a picture blanked."""
        cov = s.covered()
        return ["".join(" " if (y, x) in cov or ch[:1] == PH else ch[:1] for x, ch in enumerate(s.g[y])) for y in range(s.rows)]

    def render(s, view=0, fixed=False, partial=None):
        """The rehearsal world's frame: the text in view (VIEW lines up into the history), a picture cell drawn as the block
        character. FIXED: pictures drawn where they were at view 0 (a terminal that leaves them while the text scrolls).
        PARTIAL: a function key -> rows of the picture to draw (None: all)."""
        hist = s.hist if s.alt is None else []
        view = min(view, len(hist))
        lines = [list(h.ljust(s.cols)[:s.cols]) for h in hist[len(hist) - view:]] + [[ch[:1] for ch in r] for r in s.g]
        lines = lines[:s.rows]
        alt = s.alt is not None
        for k, (y, x, r, c, a, t) in s.pics.items():
            if a != alt:
                continue
            rr = r if partial is None else partial(k, r, t)
            fx = fixed(k, t) if callable(fixed) else fixed
            for yy in range(y, y + rr):
                vy = yy + (0 if fx else view)
                if 0 <= vy < s.rows:
                    for xx in range(x, min(s.cols, x + c)):
                        lines[vy][xx] = BLOCK
        if partial is not None and s.virt_t is not None:
            # placeholder cells: the lowest run of rows that hold them is the newest card; PARTIAL gives its rows to draw
            ys = [y for y, ln in enumerate(lines) if PH in ln]
            if ys:
                y1 = ys[-1]
                y0 = y1
                while y0 - 1 in ys:
                    y0 -= 1
                rr = partial("virt", y1 - y0 + 1, s.virt_t)
                for y in range(y0 + rr, y1 + 1):
                    lines[y] = [" " if ch == PH else ch for ch in lines[y]]
        return "\n".join("".join(BLOCK if ch == PH else ch for ch in ln).rstrip() for ln in lines)


def replay(recs, times, rows, cols, cell_px):
    """Tiles' bytes (relay records: kind, epoch s, bytes; a 'w' record is the pty's size) replayed; at each of TIMES
    (sorted) the screen's picture rects and faults, as a terminal that honours synchronized output (DEC 2026) shows them:
    a state inside an update is never shown, so a time inside one takes the state at its start (an update left open over
    1 s counts as ended, as terminals time it out). The bytes are fed a record at a time, and inside a record cut at each
    2026 switch. Returns [(t, rects, faults, rows, visible text lines)]."""
    vt = VT(rows, cols, cell_px)
    out, i = [], 0
    recs = [r for r in recs if r[0] in (b"o", b"w")]
    shown = (vt.rects(), vt.faults(), vt.rows, vt.visible())
    since = None
    for t in times:
        while i < len(recs) and recs[i][1] <= t:
            k, tt, b = recs[i]
            if k == b"w":
                try:
                    rr, cc = (int(x) for x in b.split())
                    if (rr, cc) != (vt.rows, vt.cols):
                        vt.resize(rr, cc)
                except ValueError:
                    pass
            else:
                for part in re.split(rb"(?=\x1b\[\?2026[hl])", b):
                    vt.feed(part, tt)
                    if not vt.sync:
                        since = None
                    elif since is None:
                        since = tt
            if not vt.sync or (since is not None and tt - since > 1.0):
                shown = (vt.rects(), vt.faults(), vt.rows, vt.visible())
            i += 1
        out.append((t, shown[0], shown[1], shown[2], shown[3]))
    return out


# --- frames

def diff(a, b, reh):
    """The share of a band's samples that differ: luma by more than 32 on the Mac, characters in a rehearsal."""
    n = max(len(a), len(b))
    if not n:
        return 0.0
    if reh:
        return sum(1 for x, y in zip(a.ljust(n), b.ljust(n)) if x != y) / float(n)
    return (sum(1 for x, y in zip(a, b) if abs(x - y) > 32) + abs(len(a) - len(b))) / float(n)


class Geo:
    """Cells to frame units. Mac: CW, DX, CH, DY (cell width, left pad, cell height, top pad, in points), WIN_W the window's
    width in points; a frame's scale is its width in pixels over WIN_W. Rehearsal: one unit a cell."""

    def __init__(s, cal=None, win_w=None, reh=False):
        s.reh = reh
        s.cal, s.win_w = cal, win_w

    def rows(s, frame_w, y0, y1):
        if s.reh:
            return y0, y1
        cw, dx, ch, dy = s.cal
        sc = frame_w / float(s.win_w)
        return int((dy + y0 * ch) * sc), int((dy + y1 * ch) * sc)

    def cols(s, frame_w, x0, x1):
        if s.reh:
            return x0, x1
        cw, dx, ch, dy = s.cal
        sc = frame_w / float(s.win_w)
        return int((dx + x0 * cw) * sc), int((dx + x1 * cw) * sc)

    def unit_h(s, frame_w):
        """One cell row's height in frame rows."""
        if s.reh:
            return 1.0
        return s.cal[2] * frame_w / float(s.win_w)


class Frame:
    """A frame: W (width in units) and its rows; a band is the rows [y0, y1) cut to the columns [x0, x1)."""

    def __init__(s, rows, w, reh):
        s.rows, s.w, s.reh = rows, w, reh

    def band(s, y0, y1, x0=0, x1=None):
        x1 = s.w if x1 is None else x1
        if s.reh:
            return "".join((s.rows[y] if 0 <= y < len(s.rows) else "").ljust(s.w)[x0:x1] for y in range(y0, y1))
        out = []
        for y in range(max(0, y0), min(len(s.rows), y1)):
            out.extend(s.rows[y][x0:x1])
        return out

    def cell_band(s, geo, y, x0, x1):
        """Cell row Y, cells [x0, x1), the band's top and bottom pixel row left out (the line between cells)."""
        a, b = geo.rows(s.w, y, y + 1)
        c0, c1 = geo.cols(s.w, x0, x1)
        if not s.reh and b - a > 2:
            a, b = a + 1, b - 1
        return s.band(a, b, c0, c1)


def text_frame(txt):
    """A rehearsal frame from a still's text (gate shot): its screen lines."""
    scr = txt.split("--screen--\n", 1)[1] if "--screen--\n" in txt else txt
    lines = [l.replace(PH, BLOCK) for l in scr.splitlines()]
    return Frame(lines, max([len(l) for l in lines] + [1]), True)


def gray_frame(path):
    """A frame of strip.swift's luminance file ("G W H" then W*H bytes, top row first)."""
    b = open(path, "rb").read()
    nl = b.index(b"\n")
    tag, w, h = b[:nl].split()
    w, h = int(w), int(h)
    px = b[nl + 1:nl + 1 + w * h]
    if tag != b"G" or len(px) < w * h:
        return None
    return Frame([px[y * w:(y + 1) * w] for y in range(h)], w, False)


def calib(fr, rows, cols):
    """The cell grid in a frame that shows a full row of solid blocks on the screen's first and last rows (the test shell's
    tcal): (cw, dx, ch, dy) in the frame's units, or None. The background is the frame's commonest value; a row is ink
    when 80% of its middle half differs from it by more than 40. The bottom band is the lowest run of ink rows, the top band
    the run above it of the nearest height (a title bar or tab bar is never as tall as a cell and is not blocks)."""
    if fr.reh:
        return None
    w, h = fr.w, len(fr.rows)
    hist = [0] * 256
    for r in fr.rows[h // 4:3 * h // 4:3]:
        for v in r[::5]:
            hist[v] += 1
    bg = max(range(256), key=lambda v: hist[v])
    a, b = w // 4, 3 * w // 4

    def ink(r):
        seg = r[a:b:2]
        return seg and sum(1 for v in seg if abs(v - bg) > 40) >= 0.8 * len(seg)
    runs, y = [], 0
    while y < h:
        if ink(fr.rows[y]):
            y0 = y
            while y < h and ink(fr.rows[y]):
                y += 1
            runs.append((y0, y))
        else:
            y += 1
    if len(runs) < 2:
        return None
    bot = runs[-1]
    hb = bot[1] - bot[0]
    tops = [r for r in runs[:-1] if abs((r[1] - r[0]) - hb) <= max(2, hb * 0.2)]
    if not tops:
        return None
    top = tops[0]
    ch = (bot[1] - top[0]) / float(rows)
    if not (0.6 * hb <= ch <= 1.6 * hb + 2):
        return None
    mid = fr.rows[(top[0] + top[1]) // 2]
    xs = [x for x, v in enumerate(mid) if abs(v - bg) > 40]
    if not xs:
        return None
    x0, x1 = xs[0], xs[-1] + 1
    cw = (x1 - x0) / float(cols)
    return (cw, float(x0), ch, float(top[0]))


# --- R1 and R2: the card's arrival

def arrival(frames, geo, states, t_ret, pre_t, settle_t, full_rows, latency=0.1):
    """FRAMES: [(t, Frame)] sorted. STATES: replay() at every frame time and the settle time (a dict t -> (rects, rows)).
    The card is the lowest picture on the screen (the newest message is at the foot). Its template is the settled frame's
    rows at its settled place. For each frame from PRE_T: each row of the card's place at that time, how far it went from
    the pre frame's same row (0) to the template's row (1). Returns T_vis (every usable row >= 0.5), the partial frames (some
    rows >= 0.5 and some <= 0.15, or fewer rows placed than the card has while not cut by the window's top) and a line a
    frame."""
    reh = geo.reh

    def lowest(t):
        rects, _ = states.get(t, ([], 0))
        rects = [r for r in rects if r[2] >= 1 and r[3] >= 4]
        return max(rects, key=lambda r: (r[0] + r[2], r[2] * r[3])) if rects else None
    st = [f for f in frames if f[0] <= settle_t]
    if not st:
        return {"why": "no frame by the settle time"}
    sf = st[-1]
    card = lowest(settle_t)
    if not card:
        return {"why": "no picture on the screen at the settle time (Tiles' bytes)"}
    y0, x0, nr, nc, _ = card
    tmpl = [sf[1].cell_band(geo, y, x0, x0 + nc) for y in range(y0, y0 + nr)]
    full = max(full_rows or 0, nr)
    pre = [f for f in frames if f[0] <= pre_t]
    pf = (pre[-1] if pre else frames[0])[1]
    res = {"t_vis": None, "partial": [], "lines": [], "rect": card, "settle": sf[0], "full": full, "template_rows": nr}
    blank_base = None
    for t, fr in frames:
        if t < pre_t or t > settle_t + 0.05:
            continue
        # the place the bytes give at this frame's time, or up to LATENCY before (a terminal draws a little after)
        cands = [lowest(tt) for tt in states if t - latency <= tt <= t + (0.1 if reh else 0.0)]
        cands = [c for c in cands if c] or [None]
        best = None
        for c in cands:
            if c is None:
                prog, rows_placed = [], 0
            else:
                cy, cx, cr, ccols, _ = c
                rows_placed = cr
                prog = []
                k0 = nr - cr if cy == 0 and cr < nr else 0  # cut by the window's top: its lower rows
                for i in range(cr):
                    ti = k0 + i
                    if ti >= nr:
                        break
                    fb = fr.cell_band(geo, cy + i, x0, x0 + nc)
                    pb = pf.cell_band(geo, cy + i, x0, x0 + nc)
                    # a rehearsal draws every picture cell as one glyph, so a card cannot be told from the card before it
                    # by its cells: a row there is shown when it reads as the settled row (Tiles' bytes give its place)
                    base = 1.0 if reh else diff(pb, tmpl[ti], reh)
                    if base <= 0.03:
                        continue
                    prog.append(max(0.0, min(1.0, 1 - diff(fb, tmpl[ti], reh) / base)))
            shown = [p >= 0.5 for p in prog]
            grow = c is not None and rows_placed < full and c[0] > 0
            part = (any(shown) and any(p <= 0.15 for p in prog)) or (grow and any(shown))
            score = (0 if part else 1, sum(shown))
            if best is None or score > best[0]:
                best = (score, prog, part, c, rows_placed)
        _, prog, part, c, rows_placed = best
        whole = bool(prog) and all(p >= 0.5 for p in prog) and c is not None and (rows_placed >= full or c[0] == 0)
        if whole and res["t_vis"] is None:
            res["t_vis"] = t
        if part and t >= t_ret - 0.05:  # before the tool returned, no row of this card can be on the screen yet
            res["partial"].append(t)
        res["lines"].append("%+7.3f s  %s%s" % (t - t_ret, "".join(str(min(9, int(p * 10))) for p in prog) or "-", " partial" if part else ""))
    return res


# --- R3 (frames): the card and the text beside it move together during a scroll

def find(fr, tmpl, near, span, reh, h):
    """The frame row where band TMPL (a list of rows) fits best, within SPAN rows of NEAR (all rows when NEAR is None):
    (row, quality 0..1), or None. An exact match of every row is tried first (frames are uncompressed, and a terminal
    scrolls whole pixel rows); else the closest, its quality 1 - mismatches / the template's ink (its samples that are not
    the template's own background), so a blank row never fits a short text row well."""
    n = len(tmpl)
    if n == 0 or len(fr.rows) < n:
        return None
    lo, hi = (0, len(fr.rows) - n) if near is None else (max(0, near - span), min(len(fr.rows) - n, near + span))
    if hi < lo:
        return None
    key = [bytes(r) if not reh else r for r in tmpl]
    rows = fr.rows
    for y in sorted(range(lo, hi + 1), key=lambda y: abs(y - near) if near is not None else 0):
        if all((rows[y + i] if not reh else rows[y + i].rstrip()) == (key[i] if not reh else key[i].rstrip()) for i in range(n)):
            return y, 1.0
    step = 1 if reh or n < 12 else 2
    idx = range(0, n, step)
    if reh:
        ink = sum(len(tmpl[i].strip()) for i in idx) or 1
    else:
        ink = 0
        for i in idx:
            r = tmpl[i]
            if r:
                med = sorted(r[::7])[len(r[::7]) // 2]
                ink += sum(1 for v in r[::3] if abs(v - med) > 32) * 3
        ink = ink or 1
    best = None
    for y in range(lo, hi + 1):
        d = 0
        for i in idx:
            row = rows[y + i]
            if reh:
                a, b = row.ljust(fr.w), tmpl[i].ljust(fr.w)
                d += sum(1 for x, z in zip(a, b) if x != z)
            else:
                d += sum(1 for x, z in zip(row[::3], tmpl[i][::3]) if abs(x - z) > 32) * 3
            if best is not None and d >= best[1]:
                break
        if best is None or d < best[1]:
            best = (y, d)
    return best[0], max(0.0, 1 - best[1] / float(ink))


def bands_of(fr, geo, card, cols_hint=None):
    """In the settled frame: the card's top and bottom two cell rows, and the nearest non-blank text row above and below
    it (within 4 rows): {name: (first frame row, rows)}."""
    y0, x0, nr, nc, _ = card
    h = geo.unit_h(fr.w)
    out = {}

    def rows_of(cy0, cy1):
        a, b = geo.rows(fr.w, cy0, cy1)
        return [fr.rows[y] for y in range(max(0, a), min(len(fr.rows), b))], a

    def blank(cy):
        r, _ = rows_of(cy, cy + 1)
        if not r:
            return True
        if geo.reh:
            return not "".join(r).strip() or BLOCK in "".join(r)
        vals = [v for row in r for v in row]
        return max(vals) - min(vals) < 40 if vals else True
    out["card_top"] = rows_of(y0, y0 + min(2, nr))
    out["card_bot"] = rows_of(y0 + nr - min(2, nr), y0 + nr)
    for name, rng in (("text_above", range(y0 - 1, max(-1, y0 - 5), -1)), ("text_below", range(y0 + nr, y0 + nr + 4))):
        for cy in rng:
            if 0 <= cy and not blank(cy):
                out[name] = rows_of(cy, cy + 1)
                break
    return {k: (v[1], v[0]) for k, v in out.items() if v[0]}


def scroll_check(frames, geo, settled, card, row_h_units=None):
    """FRAMES: the scroll window's [(t, Frame)]. SETTLED: the settled Frame; CARD: the card's settled rect. Each pair
    (card top, text above) and (card bottom, text below) must keep its settled distance, within half a cell row, in every
    frame where both are found. Returns {"off": [(t, pair, delta in rows)], "seen": frames where any pair was read,
    "moved": frames where the view moved, "why": ...}."""
    reh = geo.reh
    b = bands_of(settled, geo, card)
    h = geo.unit_h(settled.w)
    pairs = [(a, c) for a, c in (("card_top", "text_above"), ("card_bot", "text_below")) if a in b and c in b]
    res = {"off": [], "seen": 0, "moved": 0, "pairs": [p for p in pairs], "why": "" if pairs else "no text row next to the card to track"}
    if not pairs:
        return res
    last = {k: v[0] for k, v in b.items()}
    for t, fr in frames:
        got = {}
        for k, (y, tm) in b.items():
            f = find(fr, tm, last.get(k), int(6 * h) + 4, reh, h)
            if f and f[1] < 0.85 and last.get(k) is not None:
                f = find(fr, tm, None, 0, reh, h)
            if f and f[1] >= 0.85:
                got[k] = f[0]
                last[k] = f[0]
        if any(abs(got.get(k, b[k][0]) - b[k][0]) > h * 0.5 for k in got):
            res["moved"] += 1
        any_pair = False
        for a, c in pairs:
            if a in got and c in got:
                any_pair = True
                d0 = b[a][0] - b[c][0]
                d1 = got[a] - got[c]
                if abs(d1 - d0) > 0.5 * h:
                    res["off"].append((t, "%s/%s" % (a, c), (d1 - d0) / h))
        res["seen"] += any_pair
    return res


def over_text(frames, geo, settled, card, texts, latency=0.15):
    """R3 by frames, against Tiles' bytes: in each frame of the scrolls, a cell row that shows a row of the card (one of
    the settled card's rows, matched in the card's columns) where, at that time and for LATENCY before it, Tiles' bytes
    put readable harness text in those columns (not under any picture). FRAMES: [(t, Frame)]; TEXTS: {t: visible lines}.
    A frame counts only when the frame before or after it disagrees too (two frames, about 100 ms): the frame clock and
    the relay's clock can differ by a frame, so one lone frame is returned in "lone", not "off".
    Returns {"off": [(t, row, text)], "lone": [...], "seen": frames read, "rows": card rows that could be told from text}."""
    import bisect
    y0, x0, nr, nc, _ = card
    tm = [settled.cell_band(geo, y, x0, x0 + nc) for y in range(y0, y0 + nr)]
    blank = lambda b: (not b.strip()) if geo.reh else (max(b) - min(b) < 40 if b else True)
    keyset = {bytes(b) if not geo.reh else b for b in tm if not blank(b)}
    tsorted = sorted(texts)
    res = {"off": [], "lone": [], "seen": 0, "rows": len(keyset)}
    if not keyset:
        return res

    def is_card(b):
        k = bytes(b) if not geo.reh else b
        if k in keyset:
            return True
        if geo.reh or not b:
            return False
        return any(diff(b, t, False) < 0.06 for t in tm if t and len(t) == len(b))
    per = []
    for t, fr in frames:
        lo, hi = bisect.bisect_left(tsorted, t - latency), bisect.bisect_right(tsorted, t)
        cand = [texts[x] for x in tsorted[lo:hi]] or ([texts[tsorted[hi - 1]]] if hi else [])
        if not cand:
            per.append(None)
            continue
        res["seen"] += 1
        hits = []
        for y in range(len(cand[0])):
            seg = [c[y][x0:x0 + nc] if y < len(c) else "" for c in cand]
            if not all(sg.strip() and any(ch not in BORDER for ch in sg.strip()) for sg in seg):
                continue
            if is_card(fr.cell_band(geo, y, x0, x0 + nc)):
                hits.append((t, y, seg[-1].strip()[:60]))
        per.append(hits)
    for i, hits in enumerate(per):
        if hits:
            near = (i > 0 and per[i - 1]) or (i + 1 < len(per) and per[i + 1])
            res["off" if near else "lone"].extend(hits)
    return res


# --- PR 506: a line card's line stays between its top and bottom gridlines (read from the card's own PNG)


def png_rgb(path):
    """A PNG's pixels as rows of (r, g, b) bytes: 8-bit RGB or RGBA, not interlaced (what Tiles writes). Alpha is dropped."""
    d = open(path, "rb").read()
    if d[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    i, idat, w = 8, [], None
    while i < len(d):
        n, kind = struct.unpack(">I4s", d[i:i + 8])
        body = d[i + 8:i + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ctype, _, _, inter = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype not in (2, 6) or inter:
                raise ValueError("PNG depth %d colour type %d interlace %d" % (depth, ctype, inter))
            bpp = 3 if ctype == 2 else 4
        elif kind == b"IDAT":
            idat.append(body)
        elif kind == b"IEND":
            break
        i += 12 + n
    raw = zlib.decompress(b"".join(idat))
    stride = w * bpp
    prev = bytearray(stride)
    rows = []
    p = 0
    for y in range(h):
        f = raw[p]
        cur = bytearray(raw[p + 1:p + 1 + stride])
        p += 1 + stride
        if f == 1:
            for x in range(bpp, stride):
                cur[x] = (cur[x] + cur[x - bpp]) & 255
        elif f == 2:
            for x in range(stride):
                cur[x] = (cur[x] + prev[x]) & 255
        elif f == 3:
            for x in range(stride):
                cur[x] = (cur[x] + ((cur[x - bpp] if x >= bpp else 0) + prev[x]) // 2) & 255
        elif f == 4:
            for x in range(stride):
                a = cur[x - bpp] if x >= bpp else 0
                b = prev[x]
                c = prev[x - bpp] if x >= bpp else 0
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                cur[x] = (cur[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(cur) if bpp == 3 else bytes(b for k, b in enumerate(cur) if k % 4 != 3))
        prev = cur
    return w, h, rows


def line_inside(path):
    """PR 506's line-card rule, read from the card's own picture: the plotted line stays between the top and bottom
    gridlines. Gridlines: pixel rows holding one grey run over 40% of the card's width (merged when adjacent); the line:
    coloured pixels (channel spread >= 60) between the gridlines' left and right ends. Returns a dict: grid (y list),
    gap, top/bottom of the line, over/under in px and in steps, or why it could not be read."""
    w, h, rows = png_rgb(path)
    cnt = Counter()
    for y in range(0, h, 7):
        r = rows[y]
        for x in range(0, w, 7):
            cnt[r[3 * x:3 * x + 3]] += 1
    bg = cnt.most_common(1)[0][0]

    def dist(a, b):
        return max(abs(a[0] - b[0]), abs(a[1] - b[1]), abs(a[2] - b[2]))
    runs = []
    for y in range(h):
        r = rows[y]
        c = Counter(r[3 * x:3 * x + 3] for x in range(0, w, 2))
        for px, n in c.most_common(3):
            if dist(px, bg) >= 4 and max(px) - min(px) <= 40 and 2 * n >= 0.4 * w:
                xs = [x for x in range(0, w, 2) if dist(r[3 * x:3 * x + 3], px) <= 3]
                runs.append((y, xs[0], xs[-1]))
                break
    # the gridlines share their left and right ends (the plot's); the card's own edges and other rules do not
    runs = [(y, a, b) for y, a, b in runs if b - a < 0.93 * w]  # the card's own edges and its clear margin span it all
    ends = Counter((a // 4, b // 4) for y, a, b in runs)
    if not ends:
        return {"why": "no gridline found"}
    ea, eb = ends.most_common(1)[0][0]
    runs = [(y, a, b) for y, a, b in runs if abs(a // 4 - ea) <= 1 and abs(b // 4 - eb) <= 1]
    grid = []
    for y, a, b in runs:
        if grid and y - grid[-1][-1][0] <= 2:
            grid[-1].append((y, a, b))
        else:
            grid.append([(y, a, b)])
    if len(grid) < 3:
        return {"why": "%d gridlines found (need 3)" % len(grid)}
    gy = [sum(g[0] for g in G) / float(len(G)) for G in grid]
    x0 = sorted(G[0][1] for G in grid)[len(grid) // 2]
    x1 = sorted(G[0][2] for G in grid)[len(grid) // 2]
    gaps = sorted(b - a for a, b in zip(gy, gy[1:]))
    gap = gaps[len(gaps) // 2]
    lo, hi = gy[0] - 1.5 * gap, gy[-1] + 1.5 * gap
    ys = []
    for y in range(max(0, int(lo)), min(h, int(hi) + 1)):
        r = rows[y]
        n = 0
        for x in range(x0, x1):
            px = r[3 * x:3 * x + 3]
            if max(px) - min(px) >= 60 and dist(px, bg) >= 40:
                n += 1
                if n >= 2:
                    ys.append(y)
                    break
    if not ys:
        return {"why": "no coloured line between the gridlines' ends", "grid": gy}
    top, bot = min(ys), max(ys)
    return {"grid": [round(g, 1) for g in gy], "gap": round(gap, 1), "top": top, "bottom": bot, "x": (x0, x1),
            "over": round(gy[0] - top, 1), "under": round(bot - gy[-1], 1), "size": (w, h)}
