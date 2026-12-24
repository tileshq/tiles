#!/bin/bash
# $G/b43/run.sh <run> <head|main>: 60 shell lines, then the stand-in under tiles run
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK TILES_ROWS TILES_COLS
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY|TILES_ROWS)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b43/ws/$1
rm -rf $W; mkdir -p $W/bin $W/cache && cp $G/b43/rig/standin.py $W/bin/codex && chmod 755 $W/bin/codex
export HOME=$G/b43/home T=$G/b43/bin/$2/tiles W CARD_JSON=$G/b43/rig/bar.json AFTER=3 CARD_SCALE=0.5 BLANK=1
export TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off TILES_CACHE_DIR=$W/cache PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cd $W; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_|CARD_|BLANK)' > env.txt
i=1; while [ $i -le 60 ]; do echo "shell line $i"; i=$((i+1)); done; printf '$ '
exec $T run codex
