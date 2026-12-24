#!/bin/bash
# $G/b32/replay.sh <run> <pre or -> <resize>: one replay window; waits for $W/go, then cats
for v in $(env | awk -F= '/^(HERDR|WARP|TILES)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR
env | grep -E '^(HERDR|WARP|TILES)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b32/ws/$1; P=$G/b32/replay
mkdir -p $W && cd $W
now() { perl -MTime::HiRes=time -e 'printf "%.3f\n", time'; }
while [ ! -e $W/go ]; do stty size > $W/size-now.txt; sleep 0.1; done
tput cols > $W/size.txt; tput lines >> $W/size.txt
stty -echo
echo "start $(now)" > $W/times.txt
if [ "$2" != - ]; then cat $P/$2; echo "pre-done $(now)" >> $W/times.txt; sleep 10; fi
echo "resize-cat $(now)" >> $W/times.txt
cat $P/$3
echo "resize-done $(now)" >> $W/times.txt
sleep 30
