#!/usr/bin/python3
# cost.py: the RC1 start-cost row (C72-style): the composed screen's start, key echo and idle cost in the terminal it runs
# in, against the same stand-in coding tool with no Tiles. Python 3.9 (macOS's /usr/bin/python3), standard library only.
#
#   /usr/bin/python3 -I cost.py --tiles <tiles binary> --out <folder> --label <row id> [--rule record|ratio|ceiling:SMED,SP90,EMED]
#                               [--control load|bare:SOFF,EOFF]
#
# Run it in the terminal under test, in a window of its own: it is a pty relay between that terminal and each session.
# SESSIONS rounds, each one cold session WITH Tiles (`tiles run codex`) then one WITHOUT (the stand-in alone), alternated.
# Each session has a lab of its own: a fresh HOME and cache, the card made beforehand by `tiles card`, and the stand-in
# `codex` first on PATH. The stand-in is the laptop batch 4/5 C72-band row's, byte for byte (STAND below): it clears the
# screen, prints READY, the card's [tile: block and BLOCKEND in one burst, echoes each key at row 38 and ends on q.
# Measured at the relay, as the C72 band row measured it:
#   start = the relay's spawn of the session to the read that brings READY; card = to the read that brings BLOCKEND;
#   echo  = KEYS keys 150 ms apart written by the relay into the session, each to the read that brings it back;
#   idle  = in rounds IDLE_ROUNDS, CPU of the session's whole process tree over IDLE_SECS s (and bytes sent meanwhile);
#   load  = os.getloadavg()[0] at each session and at the end.
# The pass rules are the C72 band judge's (laptop runner drive.py band_judge): echo median ON <= OFF x1.10 + 1 ms; idle
# median ON <= OFF + 0.5 % CPU; any 1-minute load at or over 2 makes every rule VOID (its measured verdict kept); every ON
# card's picture by 1 s after BLOCKEND; every ON trace says the card whole and nothing gave up. C72's start and echo rules
# were ON <= OFF x1.10 (start median; echo median + 1 ms) and x1.15 (start p90) with OFF = Tiles' older path, which #271
# removed. Against the stand-in alone they would charge Tiles' whole start and its whole key path, so start and echo are
# judged by --rule: `ceiling:SMED,SP90,EMED` (ON's start median and p90 and echo median under those ms: C72's older-path
# figures on that Mac with C72's factors), `ratio` (C72's factors against the stand-in alone), or `record` (measured and
# written, no verdict). Nothing is downloaded; it stops only processes it started, by pid.
# --control (GROK-B52, main's rule (b) of 28 Dec 2026 for Grok's WK/RK/C72 rows; the laptop runner's batch 6r2 cost.py has
# the same rule for its ceiling rule): `load` (the default, as before) makes every rule VOID at a 1-minute load of 2 or more.
# `bare:SOFF,EOFF` takes the stand-in alone (OFF, the other half of each interleaved ON/OFF pair) as the load control
# instead: start is VOID only when OFF's own start median is over SOFF ms, echo only when OFF's own echo median is over
# EOFF ms; otherwise ON is judged by the rule (with `ratio`: against OFF) whatever the load, and the load is recorded, not
# judged. The row is VOID only when such a control is over its ceiling and nothing judged FAILs. The start line also gives
# the median and p90 of the per-pair ratios ON(i)/OFF(i), each ON session against the OFF session that follows it.
import ctypes, ctypes.util, json, os, re, resource, select, signal, subprocess, sys, termios, time, tty

STAND = r'''#!/usr/bin/python3 -I
import os, sys, termios, tty
if sys.argv[1:2] == ["--version"]:
    print("codex-cli 0.163.0"); sys.exit(0)
card = os.environ["COST_CARD"]
m = open(card).read()
open(card, "w").write(m.replace('"session":null', '"session":"%s"' % os.environ.get("TILES_SESSION", "")))
fd = 0; old = termios.tcgetattr(fd); tty.setraw(fd)
w = sys.stdout.buffer
def put(b):
    w.write(b); w.flush()
try:
    put(b"\x1b[2J\x1b[HREADY\r\n")
    put(open(os.environ["COST_BLOCK"], "rb").read().replace(b"\n", b"\r\n") + b"BLOCKEND\r\n")
    while True:
        c = os.read(fd, 1)
        if not c or c == b"q":
            break
        if c == b"F":
            for i in range(3000):
                w.write(b"line %05d the quick brown fox jumps over the lazy dog 0123456789 abcdefghij\r\n" % i)
            put(b"FLOODEND\r\n")
        else:
            put(b"\x1b[38;1H\x1b[2K> " + c)
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
'''
INTENT = {"v": 1, "form": "column", "title": "Signups by week", "fields": {"x": "week", "y": "signups"},
          "data": {"rows": [{"week": "W%d" % i, "signups": v} for i, v in enumerate([320, 410, 365, 480, 455, 530], 1)]}}
CHARS = "zjxkvw"


def arg(name, default):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else default


T = os.path.abspath(arg("--tiles", ""))
OUT = os.path.abspath(arg("--out", "."))
LABEL = arg("--label", "cost")
SESSIONS = int(arg("--sessions", "20"))
KEYS = int(arg("--keys", "50"))
IDLE_SECS = float(arg("--idle-secs", "60"))
IDLE_ROUNDS = [int(x) for x in arg("--idle-rounds", "1,8,15").split(",") if x]
SETTLE = float(arg("--settle", "120"))
RULE = arg("--rule", "record")
CEIL = [float(x) for x in RULE.split(":", 1)[1].split(",")] if RULE.startswith("ceiling:") else []
assert RULE in ("record", "ratio") or len(CEIL) == 3, "--rule record, ratio or ceiling:SMED,SP90,EMED"
CONTROL = arg("--control", "load")
CCEIL = [float(x) for x in CONTROL.split(":", 1)[1].split(",")] if CONTROL.startswith("bare:") else []
assert CONTROL == "load" or (len(CCEIL) == 2 and RULE == "ratio"), "--control load, or bare:SOFF,EOFF with --rule ratio"
BARE = CONTROL != "load"
LAB = os.path.join(OUT, LABEL + "-lab")
SPEED = float(os.environ.get("COST_T_SPEED", "1"))  # rehearsal only: scales the waits
LOG = open(os.path.join(OUT, LABEL + "-log.txt"), "a")


def say(s):
    LOG.write(time.strftime("%H:%M:%S ") + s + "\n")
    LOG.flush()


def median(v):
    v = sorted(v)
    n = len(v)
    return None if not n else (v[n // 2] if n % 2 else (v[n // 2 - 1] + v[n // 2]) / 2.0)


def pct(v, p):
    v = sorted(v)
    if not v:
        return None
    k = (len(v) - 1) * p
    f = int(k)
    return v[f] + (v[min(f + 1, len(v) - 1)] - v[f]) * (k - f)


# ---- CPU of a process, by pid: libproc on macOS (units checked against this process's own getrusage), /proc on Linux
class RU(ctypes.Structure):
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(n, ctypes.c_uint64) for n in (
        "user", "system", "idle_wkups", "intr_wkups", "pageins", "wired", "resident", "footprint", "start", "exit")]


LIBPROC = None
if sys.platform == "darwin":
    for name in (ctypes.util.find_library("proc"), "/usr/lib/libproc.dylib", None):
        try:
            LIBPROC = ctypes.CDLL(name)
            LIBPROC.proc_pid_rusage
            break
        except (OSError, AttributeError):
            LIBPROC = None
UNIT = [1e-9]


def raw_cpu(pid):
    """(cpu in the source's own units, idle wakeups or None), or None when the pid cannot be read."""
    if LIBPROC is not None:
        ru = RU()
        if LIBPROC.proc_pid_rusage(int(pid), 0, ctypes.byref(ru)) != 0:
            return None
        return ru.user + ru.system, ru.idle_wkups
    try:
        f = open("/proc/%d/stat" % pid).read().rsplit(")", 1)[1].split()
        return (int(f[11]) + int(f[12])) / float(os.sysconf("SC_CLK_TCK")) / UNIT[0], None
    except (OSError, IndexError, ValueError):
        return None


def calibrate():
    """Seconds per libproc unit, from this process's own CPU: nanoseconds on some Macs, Mach ticks on Apple silicon."""
    if LIBPROC is None:
        return "Linux /proc (clock ticks)"
    r0, g0 = raw_cpu(os.getpid()), resource.getrusage(resource.RUSAGE_SELF)
    x, end = 0, time.process_time() + 0.3
    while time.process_time() < end:
        x += 1
    r1, g1 = raw_cpu(os.getpid()), resource.getrusage(resource.RUSAGE_SELF)
    secs = (g1.ru_utime + g1.ru_stime) - (g0.ru_utime + g0.ru_stime)
    if r0 and r1 and r1[0] > r0[0] and secs > 0:
        got = secs / float(r1[0] - r0[0])
        UNIT[0] = min((1e-9, 125e-9 / 3), key=lambda u: abs(u / got - 1))
        return "libproc, %.3g s a unit measured, %.3g used" % (got, UNIT[0])
    return "libproc, not checked: nanoseconds assumed"


def tree(root):
    """root and every process under it, from `ps -axo pid,ppid,tty,comm` (the only ps form the Grok rules allow)."""
    try:
        out = subprocess.run(["/bin/ps", "-axo", "pid,ppid,tty,comm"], capture_output=True, text=True, timeout=10).stdout
    except (OSError, subprocess.TimeoutExpired):
        return {root: "?"}
    kids, comm = {}, {}
    for l in out.splitlines()[1:]:
        f = l.split(None, 3)
        if len(f) >= 3 and f[0].isdigit() and f[1].isdigit():
            kids.setdefault(int(f[1]), []).append(int(f[0]))
            comm[int(f[0])] = f[3] if len(f) > 3 else "?"
    seen, todo = {}, [root]
    while todo:
        p = todo.pop()
        if p not in seen:
            seen[p] = comm.get(p, "?")
            todo += kids.get(p, [])
    return seen


def tree_cpu(pids):
    tot, wk = {}, 0
    for p in pids:
        c = raw_cpu(p)
        if c:
            tot[p] = c[0] * UNIT[0]
            wk += c[1] or 0
    return tot, wk


# ---- the bytes a session sends: printable text, with every escape sequence and string (pictures) left out
class Text:
    def __init__(self):
        self.st = 0  # 0 text, 1 after ESC, 2 CSI, 3 string (APC, DCS, OSC, PM, SOS), 4 ESC inside a string

    def feed(self, b):
        out = bytearray()
        for c in b:
            s = self.st
            if s == 0:
                if c == 0x1b:
                    self.st = 1
                elif c >= 0x20 and c != 0x7f:
                    out.append(c)
            elif s == 1:
                self.st = 2 if c == 0x5b else 3 if c in (0x5f, 0x50, 0x5d, 0x5e, 0x58) else 0
            elif s == 2:
                if 0x40 <= c <= 0x7e:
                    self.st = 0
            elif s == 3:
                if c == 0x1b:
                    self.st = 4
                elif c == 0x07:
                    self.st = 0
            else:
                self.st = 0 if c == 0x5c else 3
        return bytes(out)


PIC = re.compile(rb"\x1b_G(?:[^;\x1b]*,)?a=[Tp]|\x1bP[0-9;]*q")


def lab(n):
    d = os.path.join(LAB, "s%02d" % n)
    os.makedirs(d + "/bin", exist_ok=True)
    env = {k: v for k, v in os.environ.items() if not k.startswith("TILES_")}
    env.update(HOME=d, TILES_CACHE_DIR=d + "/cache", TILES_COLS="50", TILES_CELL_PX="16x32", TILES_DRAW="block", TILES_UPDATE_CHECK="off")
    json.dump(INTENT, open(d + "/column.json", "w"))
    p = subprocess.run([T, "card", d + "/column.json"], capture_output=True, text=True, timeout=60, env=env, stdin=subprocess.DEVNULL)
    try:
        card = json.loads(p.stdout)
        block = [l for l in card["text"].splitlines() if l.startswith("[tile:")]
        assert block
    except (ValueError, KeyError, TypeError, AssertionError):
        raise SystemExit("tiles card made no card (exit %d): %s" % (p.returncode, " ".join((p.stderr or p.stdout).split())[:300]))
    open(d + "/block.txt", "w").write("assistant reply\n" + "\n".join(l + "\x1b[0m" for l in block) + "\ndone\n")
    open(d + "/bin/codex", "w").write(STAND)
    os.chmod(d + "/bin/codex", 0o755)
    env = {k: v for k, v in os.environ.items() if not k.startswith("TILES_")}
    env.update(HOME=d, PATH=d + "/bin:" + os.environ.get("PATH", "/usr/bin:/bin"), TILES_CACHE_DIR=d + "/cache", TILES_UPDATE_CHECK="off",
               COST_BLOCK=d + "/block.txt", COST_CARD="%s/cache/cards/%s.json" % (d, card["card"]))
    return d, env, card["card"], len(block)


def session(n, on, idle):
    d, env, cid, rows = lab(n)
    s = {"n": n, "path": "ON" if on else "OFF", "card": cid, "rows": rows, "load": round(os.getloadavg()[0], 2)}
    if on:
        env["TILES_TRACE"] = d + "/trace.txt"
    argv = [T, "run", "codex"] if on else [d + "/bin/codex"]
    ws = None
    try:
        import fcntl
        ws = fcntl.ioctl(0, termios.TIOCGWINSZ, b"\0" * 8)
    except OSError:
        pass
    old = termios.tcgetattr(0)
    tty.setraw(0)
    rec, text = [], Text()  # rec: (t, kind, bytes); kinds o (to the terminal), i (from it), k (a key the relay sent)
    t0 = time.monotonic()
    pid, fd = os.forkpty()
    if pid == 0:
        try:
            if ws:
                import fcntl
                fcntl.ioctl(0, termios.TIOCSWINSZ, ws)
            os.chdir(d)
            os.execve(argv[0], argv, env)
        finally:
            os._exit(127)
    s["pid"] = pid
    marks, keys = {}, []
    seen = {}
    st = {"done": False, "tail": b""}

    def pump(limit):
        r, _, _ = select.select([fd, 0], [], [], limit)
        now = time.monotonic()
        if fd in r:
            try:
                b = os.read(fd, 65536)
            except OSError:
                b = b""
            if not b:
                st["done"] = True
            else:
                rec.append((now, "o", b))
                os.write(1, b)
                return now, b
        if 0 in r:
            b = os.read(0, 4096)
            if b:
                rec.append((now, "i", b))
                try:
                    os.write(fd, b)
                except OSError:
                    pass
        return now, None

    def run_until(test, limit):
        end = time.monotonic() + limit
        while not st["done"] and time.monotonic() < end:
            now, b = pump(min(0.02, max(0, end - time.monotonic())))
            if b is not None:
                txt = text.feed(b)
                st["tail"] = (st["tail"] + txt)[-4096:]
                for tok in (b"READY", b"BLOCKEND"):
                    if tok not in marks and tok in st["tail"]:
                        marks[tok] = now
            if test():
                return True
        return test()

    run_until(lambda: b"BLOCKEND" in marks, 30)
    s["start_ms"] = None if b"READY" not in marks else round((marks[b"READY"] - t0) * 1000, 1)
    s["card_ms"] = None if b"BLOCKEND" not in marks else round((marks[b"BLOCKEND"] - t0) * 1000, 1)
    if b"BLOCKEND" in marks and not st["done"]:
        run_until(lambda: False, 1.5 * SPEED)
        for i in range(KEYS):
            ch = CHARS[i % len(CHARS)].encode()
            at = time.monotonic()
            try:
                os.write(fd, ch)
            except OSError:
                break
            rec.append((at, "k", ch))
            keys.append((at, ch))
            run_until(lambda: False, max(0, 0.15 * SPEED - (time.monotonic() - at)))
        run_until(lambda: False, 1.0 * SPEED)
        if idle and not st["done"]:
            pids = tree(pid)
            seen.update(pids)
            c0, w0 = tree_cpu(pids)
            a, n0 = time.monotonic(), len(rec)
            run_until(lambda: False, IDLE_SECS * SPEED)
            c1, w1 = tree_cpu(pids)
            b = time.monotonic()
            s["idle_cpu"] = round(100.0 * sum(c1[p] - c0[p] for p in c0 if p in c1) / (b - a), 3)
            s["idle_wakeups"] = w1 - w0 if LIBPROC is not None else None
            s["idle_bytes"] = sum(len(x[2]) for x in rec[n0:] if x[1] == "o")
            s["idle_procs"] = sorted(set(os.path.basename(v) for v in pids.values()))
        seen.update(tree(pid))
        try:
            os.write(fd, b"q")
        except OSError:
            pass
    else:
        seen.update(tree(pid))
    run_until(lambda: st["done"], 10)
    s["quit"] = "ended on q" if st["done"] else "still ran 10 s after q; ended by its pid"
    if not st["done"]:
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
        run_until(lambda: st["done"], 5)
    try:
        os.close(fd)
    except OSError:
        pass
    try:
        s["status"] = os.waitpid(pid, 0)[1]
    except OSError:
        pass
    termios.tcsetattr(0, termios.TCSADRAIN, old)
    time.sleep(0.2)
    left = []
    for p, c in seen.items():  # a process of this session that outlived it: ended by its own pid
        if p != pid and c != "?" and tree(p).get(p) == c:
            try:
                os.kill(p, signal.SIGTERM)
                left.append(os.path.basename(c))
            except OSError:
                pass
    if left:
        s["left"] = left
    # echo: each key to the first read after it that brings its letter back
    lat, miss, tx = [], 0, Text()
    plain = []
    for t, k, b in rec:
        if k == "o":
            plain.append((t, tx.feed(b)))
    for at, ch in keys:
        hit = next((t for t, p in plain if t >= at and ch in p), None)
        if hit is not None and hit - at < 1.5:
            lat.append(round((hit - at) * 1000, 3))
        else:
            miss += 1
    if keys:
        s["echo_ms"], s["echo_missed"] = lat, miss
    if on:
        pic = next((t for t, k, b in rec if k == "o" and PIC.search(b)), None)
        s["pic_after_ms"] = None if pic is None or b"BLOCKEND" not in marks else round((pic - marks[b"BLOCKEND"]) * 1000, 1)
        try:
            tr = open(d + "/trace.txt", errors="replace").read()
        except OSError:
            tr = ""
        s["trace_whole"] = bool(re.search(r"%s whole:" % cid, tr))
        s["trace_gave_up"] = "compose: gave up" in tr
        s["route"] = (re.search(r"on the ([\w-]+) route", tr) or [None, "?"])[1]
        if n < 4:  # the first two ON sessions (0 and 2)
            open(os.path.join(OUT, "%s-s%02d-on-trace.txt" % (LABEL, n)), "w").write(tr[-100000:])
    return s


def verdict(ok, busy):
    return ("PASS" if ok else "FAIL") if not busy else "VOID (load at or over 2; measured %s)" % ("PASS" if ok else "FAIL")


def controlled(ok, off, ceil, what):
    """Rule (b): the bare stand-in (OFF) is the load control. VOID only when OFF's own median is over its ceiling."""
    if off > ceil:
        return "VOID (the bare stand-in's own %s median %.2f ms is over its ceiling %.2f ms; measured %s)" % (what, off, ceil, "PASS" if ok else "FAIL")
    return "PASS" if ok else "FAIL"


def judge(ss, end_load):
    f = lambda v: "-" if v is None else "%.1f" % v
    by = {k: [s for s in ss if s["path"] == k] for k in ("ON", "OFF")}
    loads = [s["load"] for s in ss] + [end_load]
    busy = max(loads) >= 2 and not BARE
    lines = []
    st = {k: [s["start_ms"] for s in v if s.get("start_ms") is not None] for k, v in by.items()}
    cd = {k: [s["card_ms"] for s in v if s.get("card_ms") is not None] for k, v in by.items()}
    if st["ON"] and st["OFF"]:
        mo, mf, po, pf = median(st["ON"]), median(st["OFF"]), pct(st["ON"], .9), pct(st["OFF"], .9)
        ev = "start ms median ON %s OFF %s (Tiles adds %s), p90 ON %s OFF %s, over %d+%d sessions; card ms median ON %s OFF %s; C72's ratio against the stand-in alone: median x%.2f (C72 rule <= x1.10), p90 x%.2f (<= x1.15)" % (
            f(mo), f(mf), f(mo - mf), f(po), f(pf), len(st["ON"]), len(st["OFF"]), f(median(cd["ON"])), f(median(cd["OFF"])), mo / mf, po / pf)
        if RULE.startswith("ceiling:"):
            cm, cp = CEIL[0], CEIL[1]
            lines.append(("start", verdict(mo <= cm and po <= cp, busy), ev + "; rule ON median <= %.1f and p90 <= %.1f ms (C72's older-path start on this Mac x1.10 / x1.15)" % (cm, cp)))
        elif RULE == "ratio" and BARE:
            pr = [a["start_ms"] / b["start_ms"] for a, b in zip(ss[0::2], ss[1::2])
                  if a["path"] == "ON" and b["path"] == "OFF" and a.get("start_ms") is not None and b.get("start_ms")]
            ev += "; per-pair ratio ON(i)/OFF(i) median x%.2f, p90 x%.2f over %d pairs" % (median(pr), pct(pr, .9), len(pr)) if pr else "; no whole pair"
            lines.append(("start", controlled(mo <= mf * 1.10 and po <= pf * 1.15, mf, CCEIL[0], "start"), ev + "; rule (b): C72's factors against the stand-in alone (median ON <= OFF x1.10, p90 ON <= OFF x1.15); load control: the bare stand-in's start median %.1f against %.1f" % (mf, CCEIL[0])))
        elif RULE == "ratio":
            lines.append(("start", verdict(mo <= mf * 1.10 and po <= pf * 1.15, busy), ev + "; rule C72's factors against the stand-in alone"))
        else:
            lines.append(("start", "RECORD" if not busy else "RECORD (load at or over 2)", ev + "; no verdict here (no older-path figure for this machine): compare with P10"))
    else:
        lines.append(("start", "NOT RUN", "no READY seen in %s" % ("ON" if not st["ON"] else "OFF")))
    ec = {k: [e for s in v for e in s.get("echo_ms", [])] for k, v in by.items()}
    if ec["ON"] and ec["OFF"]:
        mo, mf = median(ec["ON"]), median(ec["OFF"])
        ev = "echo ms median ON %.2f OFF %.2f (Tiles adds %.2f), p90 ON %.2f OFF %.2f, %d+%d keys, %d missed; C72's rule against the stand-in alone: ON <= %.2f" % (
            mo, mf, mo - mf, pct(ec["ON"], .9), pct(ec["OFF"], .9), len(ec["ON"]), len(ec["OFF"]), sum(s.get("echo_missed", 0) for s in ss), mf * 1.10 + 1.0)
        if RULE.startswith("ceiling:"):
            lines.append(("echo", verdict(mo <= CEIL[2], busy), ev + "; rule ON median <= %.2f ms (C72's older-path echo on this Mac x1.10 + 1 ms)" % CEIL[2]))
        elif RULE == "ratio" and BARE:
            lines.append(("echo", controlled(mo <= mf * 1.10 + 1.0, mf, CCEIL[1], "echo"), ev + "; rule (b): C72's against the stand-in alone; load control: the bare stand-in's echo median %.2f against %.2f" % (mf, CCEIL[1])))
        elif RULE == "ratio":
            lines.append(("echo", verdict(mo <= mf * 1.10 + 1.0, busy), ev + "; rule C72's against the stand-in alone"))
        else:
            lines.append(("echo", "RECORD" if not busy else "RECORD (load at or over 2)", ev + "; no verdict here (no older-path figure for this machine): compare with P10"))
    else:
        lines.append(("echo", "NOT RUN", "no echo measured"))
    idl = {k: [s["idle_cpu"] for s in v if s.get("idle_cpu") is not None] for k, v in by.items()}
    if idl["ON"] and idl["OFF"]:
        ok = median(idl["ON"]) <= median(idl["OFF"]) + 0.5
        wk = {k: [s["idle_wakeups"] for s in v if s.get("idle_wakeups") is not None] for k, v in by.items()}
        lines.append(("idle", verdict(ok, busy), "idle CPU %% of the session's process tree over %d s, median ON %.2f OFF %.2f (rule ON <= OFF + 0.5, C72), %d+%d sessions; bytes sent while idle ON %s OFF %s%s" % (
            IDLE_SECS, median(idl["ON"]), median(idl["OFF"]), len(idl["ON"]), len(idl["OFF"]),
            sum(s.get("idle_bytes", 0) for s in by["ON"]), sum(s.get("idle_bytes", 0) for s in by["OFF"]),
            "; idle wakeups median ON %s OFF %s" % (median(wk["ON"]), median(wk["OFF"])) if wk["ON"] and wk["OFF"] else "")))
    else:
        lines.append(("idle", "NOT RUN", "no idle measured"))
    late = [(s["n"], s.get("pic_after_ms")) for s in by["ON"] if s.get("card_ms") is not None and (s.get("pic_after_ms") is None or s["pic_after_ms"] > 1000)]
    pa = [s["pic_after_ms"] for s in by["ON"] if s.get("pic_after_ms") is not None]
    lines.append(("picture", ("FAIL" if late else "PASS") if pa else "NOT RUN", "first picture write (kitty a=T/a=p or sixel) after BLOCKEND, ms median %s, max %s; late (over 1 s) or missing: %s" % (
        f(median(pa)), f(max(pa) if pa else None), ", ".join("#%d (%s)" % (n, "none" if v is None else "%.0f ms" % v) for n, v in late) or "none")))
    nw = [s["n"] for s in by["ON"] if not s.get("trace_whole")]
    gu = [s["n"] for s in by["ON"] if s.get("trace_gave_up")]
    lines.append(("ON traces", ("FAIL" if nw or gu else "PASS") if by["ON"] else "NOT RUN", "%d ON traces, route %s; the card's 'whole:' line missing in %s; 'compose: gave up' in %s" % (
        len(by["ON"]), "/".join(sorted(set(s.get("route", "?") for s in by["ON"]))), nw or "none", gu or "none")))
    other = []
    if any(s.get("left") for s in ss):
        other.append("%d sessions left a process (ended by pid)" % sum(1 for s in ss if s.get("left")))
    if any(s.get("quit") != "ended on q" for s in ss):
        other.append("%d did not end on q" % sum(1 for s in ss if s.get("quit") != "ended on q"))
    if BARE:
        lines.append(("load", "RECORD", "1-minute load at each session %.2f to %.2f, at the end %.2f (recorded, not judged: the bare stand-in is the load control, rule (b))%s" % (min(loads), max(loads), end_load, ("; " + "; ".join(other)) if other else "")))
    else:
        lines.append(("load", "VOID (load at or over 2)" if busy else "PASS", "1-minute load at each session %.2f to %.2f, at the end %.2f%s" % (min(loads), max(loads), end_load, ("; " + "; ".join(other)) if other else "")))
    subs = [v for k, v, e in lines]
    if any(v == "FAIL" for v in subs):
        row = "FAIL"
    elif busy:
        row = "VOID (load at or over 2)"
    elif any(v.startswith("VOID") for v in subs):
        row = "VOID (the bare stand-in over its ceiling)"
    elif any(v == "NOT RUN" for v in subs):
        row = "NOT RUN"
    else:
        row = "PASS" if all(v in ("PASS", "RECORD") for v in subs) else "FAIL"
    return row, lines


def main():
    if not os.isatty(0) or not os.isatty(1):
        raise SystemExit("cost.py runs in the terminal under test: its input and output must be that terminal")
    if not os.access(T, os.X_OK):
        raise SystemExit("no tiles at %s" % T)
    os.makedirs(LAB, exist_ok=True)
    say("cost.py %s: tiles %s; cpu %s; %d rounds of ON then OFF, %d keys each, idle %d s in rounds %s; start rule %s; control %s; TERM_PROGRAM %s; size %s" % (
        LABEL, T, calibrate(), SESSIONS, KEYS, IDLE_SECS, IDLE_ROUNDS, RULE, CONTROL, os.environ.get("TERM_PROGRAM", "-"), os.get_terminal_size(0)))
    end = time.monotonic() + SETTLE
    while os.getloadavg()[0] >= 2 and time.monotonic() < end:
        time.sleep(5)
    say("settle: 1-minute load %.2f after %.0f s (waits up to %d s for under 2)" % (os.getloadavg()[0], SETTLE - max(0, end - time.monotonic()), SETTLE))
    ss = []
    with open(os.path.join(OUT, LABEL + "-sessions.jsonl"), "w") as jl:
        for i in range(SESSIONS):
            for on in (True, False):
                s = session(len(ss), on, i in IDLE_ROUNDS)
                ss.append(s)
                jl.write(json.dumps(s) + "\n")
                jl.flush()
                ln = "#%d %s: start %s ms, card %s ms, picture %s ms after BLOCKEND, echo median %s ms%s, load %.2f, %s%s" % (
                    s["n"], s["path"], s.get("start_ms"), s.get("card_ms"), s.get("pic_after_ms", "-"),
                    "%.2f" % median(s["echo_ms"]) if s.get("echo_ms") else "-", ", idle %.2f %%" % s["idle_cpu"] if s.get("idle_cpu") is not None else "",
                    s["load"], s["quit"], ", left " + " ".join(s["left"]) if s.get("left") else "")
                say(ln)
                os.write(1, ("\x1b[H\x1b[2J" + LABEL + " " + ln + "\r\n").encode())
                time.sleep(0.3)
    row, lines = judge(ss, round(os.getloadavg()[0], 2))
    text = "%s | %s | %s\n" % (LABEL, row, "; ".join("%s %s (%s)" % (k, v, e) for k, v, e in lines))
    open(os.path.join(OUT, LABEL + "-result.txt"), "w").write(text)
    say(text.strip())
    os.write(1, (text.replace("\n", "\r\n")).encode())


if __name__ == "__main__":
    main()
