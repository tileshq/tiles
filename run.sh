#!/bin/bash
# $G/b42/run.sh <run> <head|main> [cases]: one P236 run inside Warp
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_ROWS TILES_COLS
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY|TILES_ROWS)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b42/ws/$1; S=$G/b42/src/$( [ "$2" = head ] && echo 4f118e9c || echo e9059431 )
rm -rf $W; mkdir -p $W/bin $W/cache && cp $G/b42/rig/standin.py $W/bin/codex && chmod 755 $W/bin/codex
export HOME=$G/b42/home TILES_SCALE=1 TILES_UPDATE_CHECK=off TILES_CACHE_DIR=$W/cache TILES_TRACE=$W/trace.txt
export MARGINS_LOG=$W/moves.log MARGINS_INTENT=$S/crates/tiles-engine/tests/intents/column.json MARGINS_CASES=${3:-}
export PATH=$W/bin:$G/b42/bin/$2:/usr/bin:/bin:/usr/sbin:/sbin
cd $W; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_|MARGINS_|TERM)' > env.txt
[ "$1" = doctor ] && { tiles doctor | tee $G/b42/out/doctor-warp.txt; cat size.txt; exit 0; }
tiles run --terminal warp codex
echo "exit $?" > status.txt
