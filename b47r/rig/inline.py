#!/usr/bin/env python3
"""Inline stand-in harness: charts CARD_JSON through `tiles mcp`, prints a
reply, the block, AFTER lines and a prompt on the main screen, then stays
quiet. Keys: p writes one prompt line (the harness's next write), q quits.
b43: BLANK=1 prints no prompt, so the cursor rests at column 0 of a blank
row (an agent between lines); p then writes `typed` and a line end."""
import json, os, subprocess, sys, termios, tty

if len(sys.argv) > 1 and sys.argv[1] == "--version":
    print("codex-cli 0.163.0")
    sys.exit(0)

T = os.environ["T"]
# b41: the card side alone draws at CARD_SCALE (TILES_SCALE for `tiles mcp`
# only), so the card is short enough for a split-down half; `tiles run` and
# its painter keep the session's own TILES_SCALE.
menv = dict(os.environ)
menv.pop("TILES_ROWS", None)
if os.environ.get("CARD_SCALE"):
    menv["TILES_SCALE"] = os.environ["CARD_SCALE"]
mcp = subprocess.Popen([T, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                       stderr=open(os.environ["W"] + "/mcp-stderr.txt", "w"), bufsize=0,
                       env=menv)
req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
       "params": {"name": "chart", "arguments": json.load(open(os.environ["CARD_JSON"]))}}
mcp.stdin.write((json.dumps(req) + "\n").encode())
mcp.stdin.flush()
reply = json.loads(mcp.stdout.readline())
text = reply["result"]["content"][0]["text"]
open(os.environ["W"] + "/answer.txt", "w").write(text)
sys.stdout.write("stand-in reply\r\n")
for ln in text.splitlines():
    if "[tile:" in ln:
        sys.stdout.write(ln + "\r\n")
for n in range(int(os.environ.get("AFTER", "6"))):
    sys.stdout.write("after the block %d\r\n" % (n + 1))
BLANK = os.environ.get("BLANK") == "1"
if not BLANK:
    sys.stdout.write("> ")
sys.stdout.flush()
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
try:
    tty.setraw(fd, termios.TCSADRAIN)
    while True:
        b = os.read(fd, 1)
        if not b or b in (b"q", b"\x03"):
            break
        if b == b"p":
            sys.stdout.write("typed\r\n" if BLANK else "typed\r\n> ")
            sys.stdout.flush()
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
    mcp.stdin.close()
    mcp.wait(timeout=10)
