#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b44/ws/doctor
export HOME=$G/b44/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b44/out/doctor-trace.txt
export T=$G/b44/bin/pane/tiles W TILES_SCALE=1
mkdir -p $W/bin $W/cache $G/b44/out && cd $W
$T doctor | tee $G/b44/out/doctor-ghostty.txt; sleep 600
