#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
if env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)='; then
  echo "VOID row: multiplexer/HERDR/WARP env leaked"
  exit 3
fi
G=/Users/lume
W=/Users/lume/b25/ws/A3i-main
export HOME=$G/b25/home
export PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
export TILES_CACHE_DIR=$W/cache
export TILES_UPDATE_CHECK=off
export TILES_SCALE=1
export TILES_TRACE=/Users/lume/b25/out/A3i-main-trace.txt
export T=/Users/lume/b25/bin/tiles-e518a850
export W
mkdir -p $W/bin $W/cache $G/b25/out && cd $W
# fresh cache files for this row
rm -f $W/cache/after_block $W/cache/typed.txt $W/cache/ids $W/cache/block.txt $W/cache/keybyte
rm -rf $W/cache/cards
mkdir -p $W/cache/cards
cp $G/b25/standins/S1 $W/bin/codex
chmod 755 $W/bin/codex
$T doctor > $W/doctor.txt
CELL=$(awk -F': ' '/cell size:/ {print $2}' $W/doctor.txt | awk '{print $1}')
set -- $(stty size)
R=$1
C=$2
INTENT=/Users/lume/b25/src/e518a850/crates/tiles-engine/tests/intents/line.json
TILES_SCALE=1 TILES_COLS=60 TILES_ROWS=$R TILES_CELL_PX=$CELL TILES_DRAW=block $T card "$INTENT" > $W/card.json
/usr/bin/python3 $G/b25/harness/make_card.py $W/card.json $W/cache | tee $W/card-meta.txt
K=$(tail -1 $W/card-meta.txt)
COLS=$(/usr/bin/python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("cols"))' $W/card.json)
echo "window ${R}x${C} cell $CELL card ${COLS}x$K" > $W/size.txt
echo "NPLACEHOLDER" >/dev/null
if [ "$K" -gt 0 ] 2>/dev/null && [ $((K + 9)) -gt "$R" ]; then
  echo "VOID: card $K rows in an $R-row window" | tee $W/void.txt
  echo "[tiles exited 3]"
  sleep 600
  exit 0
fi
N=$(( R - K - 4 ))
if [ "$N" -gt 15 ]; then N=15; fi
if [ "$N" -lt 0 ]; then N=0; fi
echo "N=$N" | tee $W/n.txt
clear
seq 1 $N
$T run codex; echo "[tiles exited $?]"
sleep 600
