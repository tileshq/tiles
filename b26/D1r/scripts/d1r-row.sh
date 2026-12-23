#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR_|WARP_|TMUX|TMUX_PANE|STY)'; then
  echo "VOID row"
  exit 3
fi
G=/Users/lume
. $G/b26/harness/d1r-env.sh
W=$ROW_W
T=$ROW_T
FIX=$ROW_FIXTURE
CELL=$ROW_CELL
COLS=$ROW_COLS
export HOME=$G/b26/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$ROW_TRACE
export T W
[ "${ROW_HOVER:-}" = "off" ] && export TILES_HOVER=off
mkdir -p $W/bin $W/cache && cd $W
cp $G/b26/standins/s1-d1 $W/bin/codex
chmod 755 $W/bin/codex
: > $W/cache/typed.txt
sleep 1
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
TILES_COLS=$COLS TILES_CELL_PX=$CELL TILES_DRAW=block $T card "$FIX" > $W/card.json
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
