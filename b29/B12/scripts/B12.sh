#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b29/ws/B12-1
export HOME=$G/b29/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export TILES_SCALE=1
T=$G/b29/bin/tiles-56b1393c-pane
mkdir -p $W/cache $G/b29/out && cd $W
tput cols > $W/size.txt; tput lines >> $W/size.txt
env | grep -E '^TILES_' > $W/env.txt
exec $T pane $G/b29/src/56b1393c/fixtures/pane/tall-dashboard.json --trace $G/b29/out/B12-1-trace.txt
