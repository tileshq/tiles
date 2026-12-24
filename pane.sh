#!/bin/bash
# $G/b33/pane.sh <run> <raw file>: one pane run's window
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b33/ws/$1
export HOME=$G/b33/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export TILES_SCALE=1 TILES_TRACE_RAW=$2
T=$G/b33/bin/tiles-37ce0cf0-pane
mkdir -p $W/cache $G/b33/out && cd $W
tput cols > $W/size.txt; tput lines >> $W/size.txt
env | grep -E '^TILES_' > $W/env.txt
exec $T pane $G/b33/src/37ce0cf0/fixtures/pane/tall-dashboard.json --trace /tmp/g7.trace
