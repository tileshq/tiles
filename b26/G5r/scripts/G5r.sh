#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR_|WARP_|TMUX|TMUX_PANE|STY)'; then
  echo "VOID row"
  exit 3
fi
G=/Users/lume
W=$G/b26/ws/G5r
T=$G/b26/bin/tiles-cd23093d
CELL=${CELL:-7x17}
export HOME=$G/b26/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b26/out/G5r-trace.txt
export T W
export TILES_COLS=80 TILES_CELL_PX=$CELL TILES_DRAW=block
mkdir -p $W/bin $W/cache && cd $W
cp $G/b26/standins/s1-d1 $W/bin/codex
chmod 755 $W/bin/codex
sleep 1
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
$T card $G/b26/src/cd23093d/crates/tiles-engine/tests/intents/multi-line.json > $W/card.json
python3 - <<'PY'
import json, os
w = os.environ["W"]
d = json.load(open(os.path.join(w, "card.json")))
cid = str(d["card"])
open(os.path.join(w, "cache", "ids"), "w").write(cid + "\n")
text = d.get("text") or ""
lines = []
take = False
for line in text.splitlines():
    if line.strip() == "```tiles":
        take = True
    if take:
        lines.append(line)
    if take and line.strip() == "```" and "```tiles" not in line:
        break
open(os.path.join(w, "cache", "block.txt"), "w").write("\n".join(lines) + "\n")
open(os.path.join(w, "block.txt"), "w").write("\n".join(lines) + "\n")
open(os.path.join(w, "card-meta.txt"), "w").write("%s %sx%s\n" % (cid, d.get("cols"), d.get("rows")))
PY
echo "card $(cat $W/card-meta.txt)"
exec $T run codex
