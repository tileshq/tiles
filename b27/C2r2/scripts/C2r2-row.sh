#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume
. /Users/lume/b27/harness/c2r2-env.sh
W=$ROW_W
T=$ROW_T
FIX=$ROW_FIXTURE
CELL=$ROW_CELL
export HOME=$G/b27/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$ROW_TRACE
export T W
export TILES_COMPOSE=1
export TILES_COMPOSE_EARLY=0
unset TILES_DESIGN_PACK TILES_BARE_BLOCK TILES_COLS TILES_ROWS TILES_CELL_PX TILES_DRAW
mkdir -p $W/bin $W/cache $G/b27/out && cd $W
cp $G/b27/standins/s4.sh $W/bin/codex
chmod 755 $W/bin/codex
sleep 1.2
echo "cols=$(tput cols) rows=$(tput lines)" > "$W/size.txt"
TILES_BARE_BLOCK=1 TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_ROWS=22 TILES_CELL_PX=$CELL TILES_DRAW=block $T card "$FIX" > $W/card.json
python3 - <<'PY'
import json, os, re, sys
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
ok = True
reasons = []
nn = None
cols = d.get("cols")
rows_card = d.get("rows")
size = open(os.path.join(w, "size.txt")).read().strip()
R = None
mR = re.search(r"rows=(\d+)", size)
if mR:
    R = int(mR.group(1))
if len(lines) < 2:
    ok = False
    reasons.append("block has fewer than 2 lines")
else:
    line2 = lines[1]
    m = re.fullmatch(r"\[tile:(\S+) 01/(\d+)\]", line2)
    if not m or len(line2) != 19:
        ok = False
        reasons.append("line2 not exact 19-char token: %r len=%d" % (line2, len(line2)))
    else:
        nn = int(m.group(2))
        if len(lines) != nn + 2:
            ok = False
            reasons.append("block lines %d != NN+2 (%d)" % (len(lines), nn+2))
if cols is None or int(cols) < 19:
    ok = False
    reasons.append("cols %s < 19" % cols)
if nn is None or R is None or R < nn + 19:
    ok = False
    reasons.append("fit R=%s NN=%s need R>=NN+19" % (R, nn))
open(os.path.join(w, "prerun.txt"), "w").write(
    "ok=%s\nline2=%s\nlines=%d\ncols=%s rows=%s\nNN=%s R=%s\nfirst3=\n%s\nreasons=%s\n" % (
        ok, lines[1] if len(lines)>1 else "", len(lines), cols, rows_card, nn, R,
        "\n".join(lines[:3]), "; ".join(reasons)
    )
)
print("prerun", open(os.path.join(w, "prerun.txt")).read())
if not ok:
    sys.exit(4)
PY
pre_ec=$?
echo "card $(cat $W/card-meta.txt)"
if [ $pre_ec -ne 0 ]; then
  echo "VOID prerun check failed"
  echo VOID > "$W/prerun-void"
  exit 4
fi
unset TILES_BARE_BLOCK TILES_COLS TILES_ROWS TILES_CELL_PX TILES_DRAW
echo "compose env before exec:"
env | grep '^TILES_COMPOSE' || true
exec $T run codex
