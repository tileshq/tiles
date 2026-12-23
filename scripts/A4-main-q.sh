#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=/Users/lume/b23/ws/A4-main-q
export HOME=$G/b23/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=/Users/lume/b23/out/A4-main-q-trace.txt
export T=/Users/lume/b23/bin/tiles-e518a850 W
mkdir -p $W/bin $W/cache $G/b23/out && cd $W
CELL=8x17
cp /Users/lume/b23/standins/S1 $W/bin/codex
chmod 755 $W/bin/codex
INTENT=/Users/lume/b23/src/e518a850/crates/tiles-engine/tests/intents/line.json
TILES_CACHE_DIR=$W/cache TILES_COLS=60 TILES_CELL_PX=$CELL TILES_DRAW=block $T card "$INTENT" > $W/card.json
/usr/bin/python3 /Users/lume/b23/harness/make-card.py $W/card.json $W/cache | tee $W/card-meta.txt
clear; seq 1 15
echo "type now"
sleep 3
$T run codex; echo "[tiles exited $?]"
sleep 600
