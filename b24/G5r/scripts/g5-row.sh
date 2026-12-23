#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume
W=$G/b22/ws/G5
T=$G/b22/bin/tiles-2136bcfb
export HOME=$G/b22/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b22/out/G5-trace.txt
export T W
export TILES_COLS=80 TILES_CELL_PX=8x17 TILES_DRAW=block
mkdir -p $W/bin $W/cache && cd $W
cp $G/b22/standins/s1-163.sh $W/bin/codex
chmod 755 $W/bin/codex
sleep 1
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
$T card $G/b22/src/2136bcfb/crates/tiles-engine/tests/intents/multi-line.json > $W/card.json
python3 - <<'PY'
import json, os
w = os.environ["W"]
d = json.load(open(os.path.join(w, "card.json")))
cid = str(d["card"])
open(os.path.join(w, "cache", "ids"), "w").write(cid + "\n")
lines = [ln for ln in (d.get("text") or "").splitlines() if ln.startswith("[tile:")]
open(os.path.join(w, "cache", "block.txt"), "w").write("\n".join(lines) + "\n")
open(os.path.join(w, "card-meta.txt"), "w").write("%s %sx%s\n" % (cid, d.get("cols"), d.get("rows")))
PY
echo "card $(cat $W/card-meta.txt)"
exec $T run codex
