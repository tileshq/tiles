#!/usr/bin/env python3
"""Quiet stand-in harness: charts CARD_JSON through `tiles mcp`, prints the
block inline on the main screen, then never draws again on its own and never
on a resize. Keys: r prints the block again below, p prints a prompt line, q quits."""
import json, os, subprocess, sys, termios, tty

if len(sys.argv) > 1 and sys.argv[1] == "--version":
    print("codex-cli 0.163.0")
    sys.exit(0)

T = os.environ["T"]
mcp = subprocess.Popen([T, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                       stderr=open(os.environ["W"] + "/mcp-stderr.txt", "w"), bufsize=0)
req = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
       "params": {"name": "chart", "arguments": json.load(open(os.environ["CARD_JSON"]))}}
mcp.stdin.write((json.dumps(req) + "\n").encode())
mcp.stdin.flush()
reply = json.loads(mcp.stdout.readline())
text = reply["result"]["content"][0]["text"]
open(os.environ["W"] + "/answer.txt", "w").write(text)
def block():
    for ln in text.splitlines():
        if "[tile:" in ln or ln.strip().startswith("```"):
            sys.stdout.write(ln + "\r\n")

sys.stdout.write("stand-in reply\r\n")
block()
sys.stdout.write("after the block; this harness stays quiet\r\n")
sys.stdout.flush()
fd = sys.stdin.fileno()
old = termios.tcgetattr(fd)
try:
    tty.setraw(fd)
    while True:
        b = os.read(fd, 1)
        if not b or b in (b"q", b"\x03"):
            break
        if b == b"p":
            sys.stdout.write("\r\n> prompt\r\n")
            sys.stdout.flush()
        if b == b"r":
            sys.stdout.write("\r\nthe block again:\r\n")
            block()
            sys.stdout.flush()
finally:
    termios.tcsetattr(fd, termios.TCSADRAIN, old)
    mcp.stdin.close()
    mcp.wait(timeout=10)
