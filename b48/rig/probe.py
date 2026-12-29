#!/usr/bin/python3
# Asks the terminal it runs in, raw, with a time limit, and never types what it hears. Two questions:
#   probe.py delete OUT: how a=d,d=I and a=d,d=i treat sent-ahead images with no placement (PR 246; the live kitty 0.32.2 probe of
#     data/tiles-precut-blank-after-place/kitty-probe, ids moved out of Tiles' way). kitty answers ENOENT after d=I, OK after d=i.
#   probe.py keep: whether a placement stays across a lone CSI 2J in a synchronized update of its own (ADR-123's fifth arm for
#     Warp): a solid block placed, then 2J; stills asked of the driver before, at once, 0.3 s after, and once the image is deleted.
#   probe.py modes [--alt]: kitty key flags and DECRQM of the modes a killed harness may leave on (b44's modes.py).
import os, re, select, sys, termios, time, tty

fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd, termios.TCSANOW)


def w(s):
    os.write(fd, s.encode())


def read(t, until=None):
    buf, end = b"", time.time() + t
    while time.time() < end and not (until and re.search(until, buf)):
        r, _, _ = select.select([fd], [], [], 0.05)
        if r:
            buf += os.read(fd, 4096)
    return buf


try:
    if sys.argv[1] == "delete":
        px, log = "AAAA", []
        for case, d in (("upper", "I"), ("lower", "i")):
            a = 7100 if d == "I" else 7200
            b, c = a + 1, a + 2
            w("\x1b[2J\x1b[2;1H\x1b_Ga=T,q=2,f=24,s=1,v=1,t=d,i=%d,c=4,r=2,C=1;%s\x1b\\" % (a, px))
            w("\x1b_Ga=t,q=2,f=24,s=1,v=1,t=d,i=%d;%s\x1b\\\x1b_Ga=t,q=2,f=24,s=1,v=1,t=d,i=%d;%s\x1b\\" % (b, px, c, px))
            read(0.3)
            w("\x1b_Ga=d,d=%s,q=2,i=%d\x1b\\" % (d, a))
            read(0.3)
            w("\x1b[5;1H\x1b_Ga=p,i=%d,c=4,r=2,C=1\x1b\\\x1b_Ga=p,i=%d,c=4,r=2,C=1\x1b\\\x1b[c" % (b, c))
            got = read(2.0, rb"\x1b\[\?[0-9;]*c")
            ans = re.findall(rb"\x1b_Gi=(\d+);([A-Z]+)", got)
            log.append("%s d=%s: %s" % (case, d, " ".join("%s=%s" % (i.decode(), s.decode()) for i, s in ans) or "no answer"))
            w("\x1b_Ga=d,d=I,q=2,i=%d\x1b\\\x1b_Ga=d,d=I,q=2,i=%d\x1b\\\x1b_Ga=d,d=I,q=2,i=%d\x1b\\" % (a, b, c))
            read(0.3)
        w("\x1b[2J\x1b[H")
        open(sys.argv[2], "w").write("\n".join(log) + "\n")
    elif sys.argv[1] == "keep":
        W = os.environ["W"]

        def ask(name, block=True):
            t = time.time()
            open(W + "/want-" + name, "w").close()
            while block and time.time() - t < 12 and not os.path.exists(W + "/got-" + name):
                time.sleep(0.02)
            return t
        import base64
        px = base64.b64encode(bytes([230, 40, 160]) * 64).decode()
        w("\x1b[?25l\x1b[H\x1b[2Jprobe: a placed picture, then a lone CSI 2J\x1b[4;6H\x1b_Ga=T,q=2,f=24,s=8,v=8,i=7301,c=40,r=10,C=1;%s\x1b\\" % px)
        time.sleep(0.8)
        ask("k0")
        t2j = time.time()
        w("\x1b[?2026h\x1b[2J\x1b[?2026l")
        ask("k1", False)
        time.sleep(max(0, 0.3 - (time.time() - t2j)))
        ask("k2")
        w("\x1b_Ga=d,d=I,q=2,i=7301\x1b\\\x1b[2J")
        time.sleep(0.4)
        ask("k3")
        w("\x1b[H\x1b[?25h")
        open(W + "/keep.txt", "w").write("%.3f\n" % t2j)
    else:
        alt = "--alt" in sys.argv
        modes = [1000, 1002, 1006, 2004, 25, 1049, 2026]
        w(("\x1b[?1049h" if alt else "") + "\x1b[?u" + "".join("\x1b[?%d$p" % m for m in modes) + "\x1b[c")
        text = read(2.0, rb"\x1b\[\?[0-9;]*c").decode("latin-1")
        if alt:
            w("\x1b[?1049l")
        m = re.search(r"\x1b\[\?(\d+)u", text)
        print("kitty key flags%s: %s" % (" (alternate screen)" if alt else "", m.group(1) if m else "no answer"))
        for mode in modes:
            m = re.search(r"\x1b\[\?%d;(\d)\$y" % mode, text)
            print("mode %d: %s" % (mode, {"1": "set", "2": "reset", "0": "not known"}.get(m.group(1), m.group(1)) if m else "no answer"))
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
