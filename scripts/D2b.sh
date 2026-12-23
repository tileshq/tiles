#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b21/ws/D2
export HOME=$G/b21/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b21/out/D2b-tiles-trace.txt
mkdir -p $W/cache && cd $W
T=$G/b21/bin/tiles-fa4cb1dd-pane
$T doctor > $G/b21/out/D2b-doctor.txt 2>&1
tput cols > $G/b21/out/D2b-size.txt
tput lines >> $G/b21/out/D2b-size.txt
echo READY > $G/b21/out/D2b-ready.txt
exec $T pane $W/tall-dashboard.json --trace $G/b21/out/D2b-trace.txt
