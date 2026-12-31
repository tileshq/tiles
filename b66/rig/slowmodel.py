"""slowmodel.py <rig dir> <run dir> <block pace s>: the scripted model on the loopback.
Serves model.py (an OpenAI-compatible chat API for OpenCode) on 127.0.0.1, writes its port
to <run dir>/port and its requests to <run dir>/model.jsonl. A prompt 'say prose please'
gets six paragraphs; 'chart <name> ...' makes one chart with <rig dir>/intents/<name>.json,
then a reply that types the tool's [tile:] block one row every <block pace> s. The first
block row writes <run dir>/block-start (epoch seconds), every row a line in block-start.rows.
No network beyond the loopback, no key, no account. Stop it by its pid."""
import os, sys, time
rig, run, pace = sys.argv[1], sys.argv[2], sys.argv[3]
os.makedirs(run, exist_ok=True)
os.environ["BLOCK_PACE"] = pace
os.environ["MARK"] = os.path.join(run, "block-start")
sys.path.insert(0, rig)
from model import Model
m = Model(os.path.join(rig, "intents"), os.path.join(run, "model.jsonl"))
open(os.path.join(run, "port"), "w").write(str(m.port))
print("slowmodel on 127.0.0.1:%d pace %s" % (m.port, pace), flush=True)
while True:
    time.sleep(3600)
