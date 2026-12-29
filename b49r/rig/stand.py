#!/usr/bin/python3
# The stand-in coding tool of laptop line 1, named `codex` and first on PATH under `tiles run codex`. No model, no network.
# It charts through `tiles mcp` (as b26's S3 did), draws its screen and asks the driver for single stills by file:
# it writes W/want-<name> and waits for W/got-<name>. MODE: clear (PR 244, SEQ=2J; merged #236, SEQ=RIS), entrance (PR 246),
# kill (merged #218/#225), inline (merged #224), pane (PR 197 G7). Results go to W/res.jsonl, one JSON line each.
# Since #271 (every session composed) the trace says a card once, `<id> whole: ...`, when its block is first seen
# whole, and the entrance once a session, `compose: entrance <n> frames, ...`: no line a frame, a clear or a redraw.
import threading, json, os, re, signal, subprocess, sys, termios, time, tty

if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0")
    sys.exit(0)
W, T, MODE = os.environ["W"], os.environ["T"], os.environ["MODE"]
TRACE = os.environ.get("TILES_TRACE", "")
REX = os.environ.get("L1_REX", "")
menv = dict(os.environ)
if os.environ.get("CARD_SCALE"):
    menv["TILES_SCALE"] = os.environ["CARD_SCALE"]
mcp = subprocess.Popen([T, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(W + "/mcp-stderr.txt", "w"), bufsize=0, env=menv)
N = [0]


def res(**k):
    k["t"] = round(time.time(), 3)
    with open(W + "/res.jsonl", "a") as f:
        f.write(json.dumps(k) + "\n")


def call(name, args):
    N[0] += 1
    t0 = time.time()
    mcp.stdin.write((json.dumps({"jsonrpc": "2.0", "id": N[0], "method": "tools/call", "params": {"name": name, "arguments": args}}) + "\n").encode())
    mcp.stdin.flush()
    raw = mcp.stdout.readline().decode("utf-8", "replace")
    try:
        text = json.loads(raw)["result"]["content"][0]["text"]
    except Exception:
        text = raw.strip()[:400]
    with open(W + "/s3-log.txt", "a") as f:
        f.write("tool=%s\nelapsed_s=%.3f\nanswer=%s\n---\n" % (name, time.time() - t0, text))
    return text, time.time() - t0


def chart(intent):
    text, _ = call("chart", intent)
    m = re.search(r"\(id ([0-9a-f]{6})", text)
    if not m:
        res(k="void", why="the chart call gave no card: " + text[:160])
        sys.exit(4)
    return m.group(1), [l for l in text.splitlines() if "[tile:" in l]


def out(s):
    os.write(1, s.encode())


def ask_now(name):
    """A still asked for without waiting for it (a burst); returns the time it was asked."""
    open(W + "/want-" + name, "w").close()
    return time.time()


def ask(name, limit=12):
    """A still of its own window, taken by the driver; returns when it is taken or after `limit` s."""
    open(W + "/want-" + name, "w").close()
    end = time.time() + limit
    while time.time() < end and not os.path.exists(W + "/got-" + name):
        time.sleep(0.03)
    if REX:  # Rex can say what its screen holds: kept beside the still
        try:
            p = subprocess.run([REX, "capture", "-b", os.environ.get("REX_BLOCK", "")], capture_output=True, text=True, timeout=5, env={**os.environ, "HOME": os.environ.get("L1_HOME", "")})
            open(W + "/text-" + name + ".txt", "w").write(p.stdout[-20000:])
        except Exception:
            pass


def trace_from(pos):
    try:
        with open(TRACE, "rb") as f:
            f.seek(pos)
            return f.read().decode("utf-8", "replace")
    except OSError:
        return ""


def tsize():
    try:
        return os.path.getsize(TRACE)
    except OSError:
        return 0


def watch(pos, pat, limit):
    """Wall seconds until a trace line after `pos` matches `pat`, and that line; None if none in `limit` s."""
    t0 = time.time()
    while time.time() - t0 < limit:
        m = re.search(pat, trace_from(pos), re.M)
        if m:
            return time.time() - t0, m.group(0)
        time.sleep(0.01)
    return None, ""


def ms(line):
    m = re.match(r"\s*([0-9.]+) ", line)
    return float(m.group(1)) if m else None


def intent(k, title):
    rows = [{"week": "W%d" % i, "signups": 300 + 37 * ((i * 7 + k * 5) % 9)} for i in range(1, 7)]
    return {"v": 1, "form": "column", "title": title, "fields": {"x": "week", "y": "signups"}, "data": {"rows": rows}}


H, Wd = 24, 80
try:
    Wd, H = os.get_terminal_size(1)
except OSError:
    pass


def screen(block, top, label, H=H):
    s = ["\x1b[?2026h"]
    for y in range(H):
        s.append("\x1b[%d;1H" % (y + 1))
        r = y - top
        if y == H - 1:
            s.append("> " + label)
        elif block and 0 <= r < len(block):
            s.append(block[r])
        else:
            s.append("reply line %d" % y)
        s.append("\x1b[K")
    return "".join(s) + "\x1b[?2026l"


PLACED = r"^\s*[0-9.]+ %s whole:.*$"
ENTRANCE = r"^compose: entrance (\d+) frames.*$"


def clear_mode():
    seq = {"2J": "\x1b[H\x1b[2J", "RIS": "\x1bc"}[os.environ.get("SEQ", "2J")]
    cid, block = chart(intent(int(time.time()) % 97, "Signups dipped in W3"))
    if H < len(block) + 8:
        res(k="void", why="window %d rows, card %d rows" % (H, len(block)))
        return
    pos = tsize()
    out("\x1b[?25l" + screen(block, 3, "first draw"))
    got, line = watch(pos, PLACED % cid, 25)
    if got is None:
        res(k="void", why="the card was never whole in 25 s")
        return
    for k in range(1, int(os.environ.get("REPEATS", "3")) + 1):
        time.sleep(1.0)
        ask("%d-a" % k)
        time.sleep(0.3)
        out(seq + "\x1b[?25l" + screen(block, 3, "redrawn %d" % k))
        tc = time.time()
        for j in range(1, 4):  # a burst for a blink: as fast as the driver takes stills
            ask_now("%d-c%d" % (k, j))
            time.sleep(0.09)
        rest = 0.6 - (time.time() - tc)
        if rest > 0:
            time.sleep(rest)
        tb = time.time()
        ask("%d-b" % k)
        # No trace line says the card is back (#271): the -b still at b_s after the clear is the proof.
        res(k="clear", n=k, card=cid, t_clear=round(tc, 3), b_s=round(tb - tc, 3))


def entrance_mode():
    for k in range(1, int(os.environ.get("REPEATS", "3")) + 1):
        cid, block = chart(intent(k * 11 + int(time.time()) % 50, "Signups run %d at %s" % (k, time.strftime("%H%M%S"))))
        if H < len(block) + 8:
            res(k="void", why="window %d rows, card %d rows" % (H, len(block)))
            return
        out("\x1b[H\x1b[2J\x1b[?25l" + screen([], 3, "before card %d" % k))
        time.sleep(0.8)
        ask("%d-0" % k)
        pos = tsize()
        out(screen(block, 3, "card %d" % k))
        dt, first = watch(pos, PLACED % cid, 10)
        if dt is None:
            res(k="void", why="card %d was never whole in 10 s" % k)
            return
        m = re.search(ENTRANCE, trace_from(0), re.M)
        frames = int(m.group(1)) if m else 0
        if frames < 2:
            res(k="entrance", n=k, card=cid, played=False, frames=frames, line=first.strip()[:120])
            time.sleep(1)
            continue
        time.sleep(0.15)
        t1 = time.time()
        ask("%d-1" % k)
        took = time.time() - t1
        time.sleep(1.5)
        ask("%d-2" % k)
        # frames: the session's own entrance line, the same for every card of it.
        res(k="entrance", n=k, card=cid, played=True, frames=frames, whole_s=round(dt, 3), still_s=round(took, 3))


def kill_mode():
    cid, block = chart(json.load(open(os.environ["CARD_JSON"])))
    open(W + "/pid", "w").write(str(os.getpid()))
    pos = tsize()
    out("\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[>1u\x1b[?25l\x1b[H\x1b[2J" + screen(block, 2, "full screen"))
    got, _ = watch(pos, PLACED % cid, 25)
    res(k="kill", card=cid, placed=got is not None)
    ask("1-card")
    out("\x1b[?2026h\x1b[%d;1Hhalf a frame" % (H // 2))
    os.kill(os.getpid(), signal.SIGKILL)


def keys(on):
    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    try:
        tty.setraw(fd, termios.TCSANOW)
        with open(W + "/typed.txt", "ab") as typed:
            while True:
                b = os.read(fd, 1)
                if not b:
                    break
                typed.write(b)
                typed.flush()
                if b in (b"q", b"\x03"):
                    break
                on(b)
    finally:
        termios.tcsetattr(fd, termios.TCSADRAIN, old)


def inline_mode():
    cid, block = chart(json.load(open(os.environ["CARD_JSON"])))
    out("stand-in reply\r\n" + "".join(l + "\r\n" for l in block) + "".join("after the block %d\r\n" % (n + 1) for n in range(3)))
    pos = tsize()
    got, _ = watch(0, PLACED % cid, 25)
    res(k="inline", card=cid, placed=got is not None, rows=len(block), size=[H, Wd])
    open(W + "/card-id.txt", "w").write(cid)
    keys(lambda b: out("typed\r\n") if b == b"p" else None)


def pane_mode():
    cid, block = chart(json.load(open(os.environ["CARD_JSON"])))
    open(W + "/card-id.txt", "w").write(cid)
    out("stand-in reply\r\n" + "".join(l + "\r\n" for l in block))
    out("after the block (card %s): o = pane_open, s = pane_state, q = quit\r\n" % cid)
    st = [0]

    def on(b):
        if b == b"o":
            a, took = call("pane_open", {"card": cid})
            res(k="pane_open", answer=a[:400], took_s=round(took, 3))
            out("\r\n" + a.replace("\n", "\r\n") + "\r\n")
        elif b == b"s":
            st[0] += 1
            a, _ = call("pane_state", {"card": cid})
            open(W + "/state-%d.txt" % st[0], "w").write(a)
            res(k="pane_state", n=st[0], answer=a[:1500])
            out("\r\n" + a[-300:].replace("\n", "\r\n") + "\r\n")
    keys(on)


try:
    {"clear": clear_mode, "entrance": entrance_mode, "kill": kill_mode, "inline": inline_mode, "pane": pane_mode}[MODE]()
finally:
    try:
        mcp.stdin.close()
        mcp.wait(timeout=10)
    except Exception:
        mcp.kill()
    if MODE in ("clear", "entrance"):
        out("\x1b[?25h\x1b[H\x1b[2J")
