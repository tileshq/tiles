#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; W=$G/b50r/ws/A387i; R=$G/b50r/rig; O=$G/b50r/out/A387i
mkdir -p $W/cache $O && cd $W
export HOME=$G/b50r/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off TILES_SCALE=1
export T=$G/b50r/bin/387/tiles S=$G/b50r/src/d710fe0c
tty > tty.txt; tput cols > size.txt; tput lines >> size.txt; env | grep -E '^(TILES_[A-Z_]*|T|S|TERM|TERM_PROGRAM)=' > env.txt
python3 $R/keys.py $W/alt-readback.txt 30
$T pane $S/fixtures/pane/dashboard.json --trace $O/A387i-trace.txt
echo "pane exit $?" | tee $W/exit.txt
exec /bin/bash --noprofile --norc -i
