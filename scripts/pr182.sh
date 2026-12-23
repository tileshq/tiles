#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b20/ws/pr182
export HOME=$G/b20/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_CELL_PX=9x17 TILES_SCALE=2 TILES_ROWS=35 TILES_DISPLAYS=off TILES_UPDATE_CHECK=off TILES_TRACE=$G/b20/out/pr182-trace.txt
cd $W && exec $G/b20/bin/tiles-28068c7f run codex
