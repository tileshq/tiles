#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b51/ws/S386-probe; R=$G/b51/rig; O=$G/b51/out/S386
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b51/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b51/bin/386/tiles S=$G/b51/src/0a9fae63 W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/S386-probe-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/S386-probe-env.txt
$T pane $S/fixtures/pane/seven-cards.json --trace $O/S386-probe-trace.txt
echo "pane exit $?" | tee $W/exit.txt
sleep 600
