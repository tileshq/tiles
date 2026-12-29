#!/bin/bash
# $G/b51/k6.sh <run>: one I218 run inside iTerm2
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
G=/Users/lume; W=$G/b51/ws/$1; O=$G/b51/out/I218; mkdir -p $W/bin $W/cache $O
export HOME=$G/b51/home TILES_CACHE_DIR=$W/cache HISTFILE=$W/history BASH_SILENCE_DEPRECATION_WARNING=1 PS1="$1\$ " LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
export R=$G/b51/rig W T=$G/b51/bin/rc/tiles CARD_JSON=$G/b51/rig/bar.json TILES_SCALE=1 TILES_TRACE=$W/trace.txt TILES_UPDATE_CHECK=off PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin
cp $R/killme.py $W/bin/codex && chmod 755 $W/bin/codex; cd $W
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/$1-size.txt; env | grep -E '^(TILES_[A-Z_]*|T|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt
$T run codex
echo $? | tee $W/status.txt
python3 $R/modes.py --alt > $W/alt.txt; python3 $R/modes.py > $W/main.txt; cat $W/alt.txt $W/main.txt
exec /bin/bash --noprofile --norc -i
