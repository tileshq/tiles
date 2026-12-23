#!/bin/bash
# b25 A1 mid script sized from this window. TILES_SCALE=1.
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR_|WARP_|TMUX|TMUX_PANE|STY)'; then
  echo "VOID row"
  exit 3
fi
G=/Users/lume
. "$ROW_ENV"
W=$ROW_W
T=$ROW_T
FIX=$ROW_FIXTURE
CELL=$ROW_CELL
export HOME=$G/b26/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$ROW_TRACE
export TILES_SCALE=1
export T W
mkdir -p $W/bin $W/cache && cd $W
cp $G/b26/standins/s1-150.sh $W/bin/codex
chmod 755 $W/bin/codex
$T doctor > $W/doctor.txt 2>&1 || true
C=$(tput cols)
R=$(tput lines)
echo "cols=$C rows=$R" > "$W/size.txt"
# TILES_COLS sized from window: conversation width, card cols ~= TILES_COLS-8
TILES_COLS_USE=$((C > 8 ? C : 80))
TILES_COLS=$TILES_COLS_USE TILES_ROWS=$R TILES_CELL_PX=$CELL TILES_DRAW=block TILES_SCALE=1 $T card "$FIX" > $W/card.json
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
k = int(d.get("rows") or 0)
open(os.path.join(w, "card-meta.txt"), "w").write("%s %sx%s\n" % (cid, d.get("cols"), d.get("rows")))
open(os.path.join(w, "k.txt"), "w").write(str(k) + "\n")
PY
K=$(tr -d ' \n' < $W/k.txt)
R=$(tput lines)
# N = min(15, R-K-4)
N=$(( R - K - 4 ))
[ $N -gt 15 ] && N=15
[ $N -lt 1 ] && N=1
echo "N=$N" > $W/n.txt
echo "window ${R}x$(tput cols) cell $CELL card $(cat $W/card-meta.txt) N=$N" > $W/size-full.txt
i=1
while [ $i -le $N ]; do
  echo "$i"
  i=$((i+1))
done
exec $T run codex
