#!/usr/bin/env python3
# mcpcall.py <tiles> <intent.json>...: one `chart` call per file through `<tiles> mcp`; prints each answer's first line.
import json, subprocess, sys, os
T = sys.argv[1]
p = subprocess.Popen([T, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, bufsize=0)
for i, f in enumerate(sys.argv[2:], 1):
    a = json.load(open(f))
    p.stdin.write((json.dumps({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":"chart","arguments":a}})+"\n").encode()); p.stdin.flush()
    r = json.loads(p.stdout.readline())
    t = r.get("result", {}).get("content", [{}])[0].get("text", json.dumps(r)[:300])
    print("== %s: %s" % (os.path.basename(f), t.splitlines()[0][:220] if t else t))
p.stdin.close(); p.wait()
