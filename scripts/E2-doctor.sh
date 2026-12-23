#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b21/ws/E2
export HOME=$G/b21/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b21/out/E2-doctor-trace.txt
mkdir -p $W/cache && cd $W
$G/b21/bin/tiles-9b08a38f doctor > $G/b21/out/E2-main-doctor.txt 2>&1
$G/b21/bin/tiles-9b08a38f check > $G/b21/out/E2-main-check.txt 2>&1
$G/b21/bin/tiles-v032 doctor > $G/b21/out/E2-v032-doctor.txt 2>&1
$G/b21/bin/tiles-v032 check > $G/b21/out/E2-v032-check.txt 2>&1
echo DONE > $G/b21/out/E2-doctor-done.txt
sleep 30
