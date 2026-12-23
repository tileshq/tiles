#!/bin/bash
set -u
. /Users/lume/b28/harness/common.sh
TRACE=/Users/lume/b28/out/Q2b-trace.txt
BACK=/Users/lume/b28/stills/Q2b-back.png
LOG=/Users/lume/b28/logs/Q2b-checks.txt
: > "$LOG"
RECT=$(window_rect)
set -- $RECT
WX=$1; WY=$2; WW=$3; WH=$4
echo "window rect $WX $WY $WW $WH" | tee -a "$LOG"
CX=220; CY=220
# Place the pointer on a card before the post-resize still, so later stills
# are compared with the same cursor position.
move_xy "$CX" "$CY"
sleep 0.4
still "$BACK"
echo "last begin after resize:" | tee -a "$LOG"
grep 'begin update=' "$TRACE" | tail -1 | tee -a "$LOG"
scroll_after_resize=$(awk 'f && /kind=scroll/{c++} /kind=resize/{f=1} END{print c+0}' "$TRACE")
# Use the last resize update number from the trace.
LAST_RESIZE=$(grep 'begin update=.* kind=resize' "$TRACE" | tail -1 | sed -n 's/.*begin update=\([0-9][0-9]*\) kind=resize.*/\1/p')
echo "last resize update=$LAST_RESIZE" | tee -a "$LOG"
scroll_after_resize=$(awk -v u="$LAST_RESIZE" 'f && /kind=scroll/{c++} $0 ~ ("begin update=" u " kind=resize"){f=1} END{print c+0}' "$TRACE")
echo "kind=scroll lines after resize update $LAST_RESIZE, before checks: $scroll_after_resize" | tee -a "$LOG"

k=0
run_step() {
  local name=$1
  k=$((k+1))
  sleep 0.5
  still /Users/lume/b28/stills/Q2b-still-$k.png
  local px sc
  px=$(px_changed "$BACK" /Users/lume/b28/stills/Q2b-still-$k.png "$WX" "$WY" "$WW" "$WH")
  sc=$(awk -v u="$LAST_RESIZE" 'f && /kind=scroll/{c++} $0 ~ ("begin update=" u " kind=resize"){f=1} END{print c+0}' "$TRACE")
  echo "still $k $name px_vs_back=$px kind=scroll_after_resize=$sc" | tee -a "$LOG"
  echo "  last trace: $(tail -3 "$TRACE" | tr '\n' ' | ')" | tee -a "$LOG"
}

front_ghostty
wheel_down "$CX" "$CY"; run_step wheel-down-1
wheel_down "$CX" "$CY"; run_step wheel-down-2
wheel_down "$CX" "$CY"; run_step wheel-down-3
key 125; run_step Down
key 121; run_step PageDown
key 119; run_step End
wheel_up "$CX" "$CY"; run_step wheel-up
key 126; run_step Up
key 115; run_step Home

echo "===== trace after checks ====="
awk -v u="$LAST_RESIZE" 'f{print} $0 ~ ("begin update=" u " kind=resize"){f=1}' "$TRACE"
