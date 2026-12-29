#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b57/ws/P4C; R=$G/b57/rig; O=$G/b57/out/P4C
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b57/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b57/bin/264n/tiles S=$G/b57/src/46ce99ac W R O
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/P4C-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|O|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/P4C-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
export P=$G/b57/proj TILES_STATE_DIR=$G/b57/proj/.state PS1='p4$ '
mkdir -p $P && cd $P
exec /bin/bash --noprofile --norc -i
