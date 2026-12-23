#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_COMPOSE_EARLY
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b21/ws/C2-main-grow
export HOME=$G/b21/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b21/out/C2-main-grow-trace.txt
export TILES_COMPOSE=1
mkdir -p $W && cd $W
exec /Users/lume/b21/bin/tiles-9b08a38f-compose run codex
