#!/bin/bash
# $G/b33/run.sh <run> <head|main> <card json>: one stand-in run's window
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=$G/b33/ws/$1
mkdir -p $W/bin $W/cache && cp $G/b33/rig/standin.py $W/bin/codex && chmod 755 $W/bin/codex
export HOME=$G/b33/home T=$G/b33/bin/$2/tiles W CARD_JSON=$3 TILES_SCALE=1 TILES_TRACE=$W/trace.txt
export TILES_UPDATE_CHECK=off TILES_CACHE_DIR=$W/cache PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cd $W; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^TILES_' > env.txt
exec $T run codex
