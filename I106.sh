#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b51/ws/I106; R=$G/b51/rig; O=$G/b51/out/I106
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b51/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b51/bin/rc/tiles S=$G/b51/rel W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/I106-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/I106-env.txt
cp $R/stand.py $W/bin/codex && chmod 755 $W/bin/codex
export MODE=inline CARD_JSON=$G/b51/rel/crates/tiles-engine/tests/intents/line.json TILES_TRACE=$O/I106-trace.txt
$T run codex; echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
