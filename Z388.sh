#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b50r/ws/Z388; R=$G/b50r/rig; O=$G/b50r/out/Z388
mkdir -p $W/cache $O && cd $W
export HOME=$G/b50r/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export T=$G/b50r/bin/388/tiles S=$G/b50r/src/fb4eafd6
tty > tty.txt; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|TERM|TERM_PROGRAM)=' > env.txt
$T pane $S/fixtures/pane/tall-dashboard.json --trace $O/Z388-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
