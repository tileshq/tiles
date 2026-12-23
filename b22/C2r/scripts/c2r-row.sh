#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_COMPOSE_EARLY
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume
. /Users/lume/b22/harness/c2r-env.sh
W=$ROW_W
T=$ROW_T
FIX=$ROW_FIXTURE
export HOME=$G/b22/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$ROW_TRACE
export T W
export TILES_COMPOSE=1
export TILES_COLS=80 TILES_ROWS=32 TILES_CELL_PX=8x17 TILES_DRAW=block
unset TILES_COMPOSE_EARLY TILES_DESIGN_PACK
mkdir -p $W/bin $W/cache && cd $W
cp $G/b22/standins/s4.sh $W/bin/codex
chmod 755 $W/bin/codex
sleep 1
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
$T card "$FIX" > "$W/card.json"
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
if not lines:
    lines = ["```tiles"]
    for line in text.splitlines():
        if line.startswith("[tile:"):
            lines.append(line)
    lines.append("```")
open(os.path.join(w, "cache", "block.txt"), "w").write("\n".join(lines) + "\n")
open(os.path.join(w, "card-meta.txt"), "w").write("%s %sx%s\n" % (cid, d.get("cols"), d.get("rows")))
PY
echo "card $(cat $W/card-meta.txt)"
exec $T run codex
