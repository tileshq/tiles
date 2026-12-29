#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b56/ws/BM4; R=$G/b56/rig; O=$G/b56/out/BM4
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b56/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b56/bin/413n/tiles S=$G/b56/src/bb49a50b W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/BM4-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/BM4-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
export CARD_JSON=$S/fixtures/pane/dashboard.json TILES_TRACE=$O/BM4-trace.txt
cp $R/s3.py $W/bin/codex && chmod 755 $W/bin/codex
$T run codex
echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
