#!/usr/bin/env python3
"""S3 stand-in for G6b/G7: MCP chart + pane_open/pane_state key loop."""
import json
import os
import sys
import termios
import time
import tty
import subprocess

if len(sys.argv) > 1 and sys.argv[1] == "--version":
    print("codex-cli 0.163.0")
    sys.exit(0)

W = os.environ["W"]
T = os.environ["T"]
CARD_JSON = os.environ["CARD_JSON"]
cache = os.environ.get("TILES_CACHE_DIR", os.path.join(W, "cache"))
os.makedirs(cache, exist_ok=True)
log_path = os.path.join(W, "s3-log.txt")
typed_path = os.path.join(cache, "typed.txt")
stderr_path = os.path.join(W, "mcp-stderr.txt")

mcp_err = open(stderr_path, "w")
mcp = subprocess.Popen(
    [T, "mcp"],
    stdin=subprocess.PIPE,
    stdout=subprocess.PIPE,
    stderr=mcp_err,
    bufsize=0,
)
next_id = 1


def log(msg):
    with open(log_path, "a") as f:
        f.write(msg)
        if not msg.endswith("\n"):
            f.write("\n")


def call(name, args):
    global next_id
    req = {
        "jsonrpc": "2.0",
        "id": next_id,
        "method": "tools/call",
        "params": {"name": name, "arguments": args},
    }
    next_id += 1
    t0 = time.time()
    line = json.dumps(req, separators=(",", ":")) + "\n"
    mcp.stdin.write(line.encode("utf-8"))
    mcp.stdin.flush()
    raw = mcp.stdout.readline()
    elapsed = time.time() - t0
    try:
        reply = json.loads(raw.decode("utf-8"))
    except Exception as e:
        reply = {"parse_error": str(e), "raw": raw.decode("utf-8", "replace")}
    text = ""
    try:
        text = reply["result"]["content"][0]["text"]
    except Exception:
        text = json.dumps(reply)
    log("tool=%s" % name)
    log("arguments=%s" % json.dumps(args))
    log("elapsed_s=%.3f" % elapsed)
    log("answer=%s" % text)
    log("raw=%s" % (raw.decode("utf-8", "replace").rstrip("\n")))
    log("---")
    return text, reply, elapsed


def restore_tty(fd, old):
    try:
        termios.tcsetattr(fd, termios.TCSADRAIN, old)
    except Exception:
        pass


def main():
    open(log_path, "w").write("S3 start %s\n" % time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()))
    with open(CARD_JSON) as f:
        intent = json.load(f)
    text, reply, elapsed = call("chart", intent)
    marker = "(id "
    if marker not in text:
        log("VOID: chart answer missing '(id '")
        sys.stdout.write(text + "\n")
        sys.stdout.flush()
        mcp.stdin.close()
        try:
            mcp.wait(timeout=10)
        except Exception:
            mcp.kill()
        sys.exit(4)
    cid = text.split(marker, 1)[1][:6]
    with open(os.path.join(W, "card-id.txt"), "w") as f:
        f.write(cid + "\n")
    # print block lines from chart text
    sys.stdout.write("stand-in reply\r\n")
    for ln in text.splitlines():
        if "[tile:" in ln or ln.strip().startswith("```"):
            sys.stdout.write(ln + "\r\n")
    sys.stdout.write("after the block (card %s): o = pane_open, s = pane_state, q = quit\r\n" % cid)
    sys.stdout.flush()

    fd = sys.stdin.fileno()
    old = termios.tcgetattr(fd)
    state_n = 0
    try:
        tty.setraw(fd)
        with open(typed_path, "wb") as typed:
            while True:
                b = os.read(fd, 1)
                if not b:
                    break
                typed.write(b)
                typed.flush()
                if b in (b"q", b"\x03"):
                    break
                if b == b"o":
                    ans, _, _ = call("pane_open", {"card": cid})
                    sys.stdout.write("\r\n" + ans.replace("\n", "\r\n") + "\r\n")
                    sys.stdout.flush()
                elif b == b"s":
                    state_n += 1
                    ans, _, _ = call("pane_state", {"card": cid})
                    with open(os.path.join(W, "state-%d.txt" % state_n), "w") as sf:
                        sf.write(ans)
                    tail = ans[-600:]
                    sys.stdout.write("\r\n" + tail.replace("\n", "\r\n") + "\r\n")
                    sys.stdout.flush()
    finally:
        restore_tty(fd, old)
        try:
            mcp.stdin.close()
        except Exception:
            pass
        try:
            mcp.wait(timeout=10)
        except Exception:
            mcp.kill()
        mcp_err.close()


if __name__ == "__main__":
    main()
