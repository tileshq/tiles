#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b28/ws/doctor
export HOME=$G/b28/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export TILES_SCALE=1
T=$G/b28/bin/tiles-fa4cb1dd-pane
mkdir -p $W/cache $G/b28/out && cd $W
tput cols > $W/size.txt; tput lines >> $W/size.txt
env | grep -E '^TILES_' > $W/env.txt
$T doctor > $G/b28/out/doctor.txt 2>&1
echo READY > $G/b28/out/doctor-ready.txt
# keep the window open for the still
sleep 180
