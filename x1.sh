#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: env leaked"; exit 3; }
G=/Users/lume; O=$G/b36/x1/out; B=$G/b36/x1/bin/tiles
export HOME=$G/b36/x1/home PATH=/usr/bin:/bin:/usr/sbin:/sbin TILES_UPDATE_CHECK=off TILES_TRACE=$O/X1-trace.txt
mkdir -p $HOME/ws/X1 $O && cd $HOME/ws/X1
"$B" --version 2>&1 | tee $O/X1-version.txt; echo "exit ${PIPESTATUS[0]}" | tee -a $O/X1-version.txt
"$B" doctor    2>&1 | tee $O/X1-doctor.txt;  echo "exit ${PIPESTATUS[0]}" | tee -a $O/X1-doctor.txt
sleep 8
git -C /Users/lume/agent/repos/tiles show 3d9244bbfd5ecd9498e83b4ff542fd59add2b650:crates/tiles-engine/tests/intents/column.json > column.json
git -C /Users/lume/agent/repos/tiles show 3d9244bbfd5ecd9498e83b4ff542fd59add2b650:crates/tiles-engine/tests/intents/line.json > line.json
"$B" render column.json -o $O/X1-column.png --width 600 --scale 2 --timings 2>&1 | tee $O/X1-render-column.txt; echo "exit ${PIPESTATUS[0]}" | tee -a $O/X1-render-column.txt
"$B" render line.json -o $O/X1-line.png --width 600 --scale 2 --theme light --timings 2>&1 | tee $O/X1-render-line.txt; echo "exit ${PIPESTATUS[0]}" | tee -a $O/X1-render-line.txt
sleep 30
