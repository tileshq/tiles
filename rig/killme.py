#!/usr/bin/env python3
"""Full-screen stand-in harness for the kill -9 rows: charts CARD_JSON
through `tiles mcp`, goes to the alternate screen with mouse reports
(1000, 1002, 1006), kitty keys (CSI > 1 u) and a hidden cursor, prints the
block and waits. It writes its own pid to $W/pid, so the job shell can
`kill -9 $(cat $W/pid)`. Keys: k kills itself with SIGKILL, t with
SIGTERM, u opens a synchronized update (CSI ? 2026 h) and then kills
itself with SIGKILL, q quits normally after undoing everything it set.
With KILLME_INLINE=1 it stays on the main screen (no CSI ? 1049 h/l), as
an inline harness such as Codex or Claude Code draws."""
import json, os, signal, subprocess, sys, termios, tty

if len(sys.argv) > 1 and sys.argv[1] == "--version":
    print("codex-cli 0.163.0")
    sys.exit(0)

W = os.environ["W"]
INLINE = os.environ.get("KILLME_INLINE") == "1"
open(W + "/pid", "w").write(str(os.getpid()))
mcp = subprocess.Popen([os.environ["T"], "mcp"], stdin=subprocess.PIPE,
                       stdout=subprocess.PIPE,
                       stderr=open(W + "/mcp-stderr.txt", "w"), bufsize=0)
req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
       "params": {"name": "chart",
                  "arguments": json.load(open(os.environ["CARD_JSON"]))}}
mcp.stdin.write((json.dumps(req) + "\n").encode())
mcp.stdin.flush()
text = json.loads(mcp.stdout.readline())["result"]["content"][0]["text"]
mcp.stdin.close()
mcp.wait(timeout=10)
open(W + "/answer.txt", "w").write(text)

out = sys.stdout
out.write(("" if INLINE else "\x1b[?1049h\x1b[H\x1b[2J")
          + "\x1b[>1u\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?25l")
out.write(("inline" if INLINE else "full-screen") + " stand-in: k = kill -9, t = SIGTERM, u = kill -9 inside an update, q = quit\r\n")
for ln in text.splitlines():
    if "[tile:" in ln:
        out.write(ln + "\r\n")
out.write("after the block\r\n")
out.flush()
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
tty.setraw(fd, termios.TCSANOW)
while True:
    b = os.read(fd, 1)
    if not b or b == b"q":
        break
    if b == b"k":
        os.kill(os.getpid(), signal.SIGKILL)
    if b == b"t":
        signal.signal(signal.SIGTERM, signal.SIG_DFL)
        os.kill(os.getpid(), signal.SIGTERM)
    if b == b"u":
        out.write("\x1b[?2026hhalf a frame")
        out.flush()
        os.kill(os.getpid(), signal.SIGKILL)
termios.tcsetattr(fd, termios.TCSADRAIN, old)
out.write("\x1b[<u\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?25h" + ("" if INLINE else "\x1b[?1049l"))
out.flush()
