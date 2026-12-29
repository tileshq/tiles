#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b59/ws/R419; R=$G/b59/rig; O=$G/b59/out/R419
mkdir -p $W/bin $W/cache $O && cd $W
export HOME=$G/b59/home PATH=$W/bin:$G/.opencode/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8 T=$G/b59/bin/419/tiles S=$G/b59/src/6bd08e94 W R O
rm -f size.txt; tput cols > size.txt; tput lines >> size.txt; cp size.txt $O/R419-size.txt
tty > tty.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|W|O|TERM|TERM_PROGRAM|LANG|LC_ALL)=' > env.txt; cp env.txt $O/R419-env.txt
[ "$(basename "$T")" = tiles ] || { echo "VOID row: binary not named tiles"; exit 3; }
export TILES_TRACE=$O/R419-trace.txt
$T run opencode
echo "tiles run exit $?" | tee $W/status.txt
exec /bin/bash --noprofile --norc -i
