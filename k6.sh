#!/bin/bash
# $G/b35/k6.sh <run>: one K6 run inside Warp
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=/Users/lume; W=$G/b35/ws/$1-head; mkdir -p $W/bin $W/cache $G/b35/out
export HOME=$G/b35/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$1\$ "
export R=$G/b35/rig W T=$G/b35/bin/head/tiles CARD_JSON=$G/b35/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex; cd $W
tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM)=' > env.txt
[ "$1" = K6-doctor ] && { $T doctor | tee $G/b35/out/doctor-warp-head.txt; exec /bin/bash --noprofile --norc -i; }
$T run codex
echo $? | tee $W/status.txt
python3 $R/modes.py --alt > $W/alt.txt; python3 $R/modes.py > $W/main.txt; cat $W/alt.txt $W/main.txt
exec /bin/bash --noprofile --norc -i
