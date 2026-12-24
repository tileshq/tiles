#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b37/ws/F2
export HOME=$G/b37/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=$G/b37/out/F2-trace.txt
export T=$G/b37/bin/9debfaad/tiles W TILES_SCALE=1
mkdir -p $W/bin $W/cache $G/b37/out && cd $W
cp $G/b37/rig/f2.json $W/f2.json
sleep 1; echo "cols=$(tput cols) rows=$(tput lines)" > $W/size.txt
exec $T pane $W/f2.json --trace $G/b37/out/F2-pane-trace.txt
