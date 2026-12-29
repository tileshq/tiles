#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b53/ws/BM7i; R=$G/b53/rig; O=$G/b53/out/BM7i
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b53/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b53/bin/413n/tiles S=$G/b53/src/bb49a50b W R
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/BM7i-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|TERM|TERM_PROGRAM|LANG|LC_ALL|ITERM_PROFILE)=' > env.txt; cp env.txt $O/BM7i-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
$T pane $S/fixtures/pane/dashboard.json --trace $O/BM7i-trace.txt
echo "pane exit $?" | tee $W/exit.txt
exec /bin/bash --noprofile --norc -i
