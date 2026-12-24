#!/bin/bash
# $G/b35/row.sh <run> <build>: one run's window shell; it ends in an interactive bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=/Users/lume; RUN=$1; B=$2; W=$G/b35/ws/$RUN-$B
mkdir -p $W/bin $W/cache $G/b35/out
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked" | tee $W/void.txt; exit 3; }
export HOME=$G/b35/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$RUN-$B\$ "
export R=$G/b35/rig W T=$G/b35/bin/$B/tiles CARD_JSON=$G/b35/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex
cd $W
tput cols > $W/size.txt; tput lines >> $W/size.txt
env | grep -E '^(TILES_[A-Z_]*|T|W|R|CARD_JSON|PATH|HOME|TERM|TERM_PROGRAM)=' > $W/env.txt
exec /bin/bash --noprofile --norc -i
