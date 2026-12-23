#!/bin/bash
# Open one P1 pane fixture, park pointer, take before still.
# Usage: p1-open.sh <tag> <fixture-abs-path> [binary]
set -u
G=/Users/lume
JOB=P1
. $G/b22/harness/common.sh
TAG=$1
FIX=$2
BIN=${3:-$G/b22/bin/tiles-48a5e960}
W=$G/b22/ws/P1-$TAG
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache"
TRACE=$G/b22/out/P1-$TAG-trace.txt
rm -f "$TRACE"
cat > $G/b22/harness/p1-env.sh <<EOF
ROW_W=$W
ROW_T=$BIN
ROW_TRACE=$TRACE
ROW_FIXTURE=$FIX
EOF
# stop leftover ghostty we started
if [ -f "$OUT/logs/ghostty.pid" ]; then
  old=$(cat "$OUT/logs/ghostty.pid")
  if kill -0 "$old" 2>/dev/null; then
    osascript -e 'tell application "Ghostty" to activate' >/dev/null 2>&1 || true
    osascript -e 'tell application "System Events" to keystroke "q"' >/dev/null 2>&1 || true
    sleep 0.4
    stop_pid "$old"
  fi
fi
ghostty_open $G/b22/harness/p1-row.sh 120 40 || exit 1
# wait for first frame
for i in $(seq 40); do
  if [ -f "$TRACE" ] && grep -q 'kind=first' "$TRACE"; then
    break
  fi
  sleep 0.15
done
sleep 0.4
# park pointer off marks (window origin typically 0,30)
move_xy 30 80
sleep 0.25
still_front "P1-$TAG-before"
echo "opened $TAG pid=$(cat $OUT/logs/ghostty.pid) size=$(cat $W/size.txt 2>/dev/null)"
echo "trace first: $(grep 'kind=first' $TRACE | tail -1)"
