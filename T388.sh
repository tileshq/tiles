#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b55/ws/T388; R=$G/b55/rig; O=$G/b55/out/T388
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b55/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b55/bin/388/tiles S=$G/b55/src/faa9deb0 W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/T388-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/T388-env.txt
$T pane $R/total.json --trace $O/T388-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
