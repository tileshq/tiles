#!/bin/bash
# Run one C2r2 case. Usage: c2r2-case.sh <build-tag> <binary> <fixture> <case> <resize-rows...>
set -u
G=/Users/lume
. $G/b27/harness/common.sh
TAG=$1
BIN=$2
FIX=$3
CASE=$4
shift 4
JOBDIR=$G/b27/jobs/C2r2
mkdir -p "$JOBDIR/stills" "$JOBDIR/logs" "$JOBDIR/traces" "$JOBDIR/typed"
W=$G/b27/ws/C2r2-$TAG-$CASE
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache"
TRACE=$G/b27/out/C2r2-$TAG-$CASE-trace.txt
rm -f "$TRACE"
LOG=$JOBDIR/logs/C2r2-$TAG-$CASE.txt
: > "$LOG"
CELL=${CELL:-8x17}
CELL_H=${CELL_H:-17}
cat > $G/b27/harness/c2r2-env.sh <<EOF
ROW_W=$W
ROW_T=$BIN
ROW_TRACE=$TRACE
ROW_FIXTURE=$FIX
ROW_CELL=$CELL
EOF
hide_device_hub
PID=$(open_ghostty $G/b27/C2r2-row.sh 80 32 | head -n 1)
echo "pid $PID asked 80x32" | tee -a "$LOG"
[ -n "$PID" ] && note_pid "$PID"
sleep 0.8
front_ghostty
# wait for prerun
gotp=0
for i in $(seq 100); do
  if [ -f "$W/prerun.txt" ]; then gotp=1; break; fi
  if [ -f "$W/prerun-void" ]; then
    echo "VOID prerun" | tee -a "$LOG"
    cat "$W/prerun.txt" 2>/dev/null | tee -a "$LOG"
    still "$JOBDIR/stills/C2r2-$TAG-$CASE-void.png"
    [ -n "$PID" ] && stop_pid "$PID"
    echo VOID > "$JOBDIR/void-$TAG-$CASE"
    exit 0
  fi
  sleep 0.1
done
if [ "$gotp" != 1 ]; then
  echo "VOID prerun.txt never appeared" | tee -a "$LOG"
  still "$JOBDIR/stills/C2r2-$TAG-$CASE-void.png"
  [ -n "$PID" ] && stop_pid "$PID"
  echo VOID > "$JOBDIR/void-$TAG-$CASE"
  exit 0
fi
echo "prerun:" | tee -a "$LOG"
cat "$W/prerun.txt" | tee -a "$LOG"
echo "start size $(cat $W/size.txt 2>/dev/null)" | tee -a "$LOG"
echo "window $(ghostty_size 2>/dev/null)" | tee -a "$LOG"
# wait until typed-rows is at least 4
got=0
for i in $(seq 160); do
  if [ -f "$W/cache/typed-rows" ]; then
    n=$(tr -d ' \n' < "$W/cache/typed-rows")
    if [ "${n:-0}" -ge 4 ]; then
      got=1
      echo "typed-rows $n" | tee -a "$LOG"
      break
    fi
  fi
  sleep 0.05
done
if [ "$got" != 1 ]; then
  echo "VOID typed-rows never reached 4" | tee -a "$LOG"
  still "$JOBDIR/stills/C2r2-$TAG-$CASE-void.png"
  [ -n "$PID" ] && stop_pid "$PID"
  echo VOID > "$JOBDIR/void-$TAG-$CASE"
  exit 0
fi
if [ -f "$TRACE" ] && grep -q 'early:' "$TRACE"; then
  echo "VOID early line present; did not resize" | tee -a "$LOG"
  grep 'early:' "$TRACE" | tee -a "$LOG"
  still "$JOBDIR/stills/C2r2-$TAG-$CASE-void.png"
  osascript -e 'tell application "System Events" to keystroke "q"'
  sleep 0.15
  osascript -e 'tell application "System Events" to key code 36'
  sleep 0.3
  [ -n "$PID" ] && stop_pid "$PID"
  echo EARLY > "$JOBDIR/early-$TAG-$CASE"
  cp "$TRACE" "$JOBDIR/traces/" 2>/dev/null || true
  cp "$W/block.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-block.txt" 2>/dev/null || true
  head -20 "$TRACE" > "$JOBDIR/traces/C2r2-$TAG-$CASE-trace-first20.txt" 2>/dev/null || true
  exit 0
fi
echo "no early line; resizing" | tee -a "$LOG"
front_ghostty
START_ROWS=$(awk '{for(i=1;i<=NF;i++) if($i ~ /^rows=/){split($i,a,"="); print a[2]}}' "$W/size.txt")
START_ROWS=${START_ROWS:-32}
echo "resize from start rows $START_ROWS" | tee -a "$LOG"
BEFORE_H=$(ghostty_size 2>/dev/null | awk -F'[x ]' '{print $2}')
echo "height before resize $BEFORE_H" | tee -a "$LOG"
LANDED=1
PREV_H=$BEFORE_H
STEP=0
for rows in "$@"; do
  STEP=$((STEP+1))
  resize_ghostty_rows "$rows" | tee -a "$LOG"
  sleep 0.2
  NOW_H=$(ghostty_size 2>/dev/null | awk -F'[x ]' '{print $2}')
  echo "height after step $STEP asked_rows=$rows given_h=$NOW_H" | tee -a "$LOG"
  if [ "$CASE" = "up" ] && [ "$STEP" = 1 ]; then
    if [ -n "$PREV_H" ] && [ -n "$NOW_H" ] && [ "$PREV_H" = "$NOW_H" ]; then
      echo "VOID up resize did not land (height unchanged $NOW_H)" | tee -a "$LOG"
      LANDED=0
    fi
  elif [ "$CASE" != "up" ]; then
    if [ -n "$BEFORE_H" ] && [ -n "$NOW_H" ] && [ "$BEFORE_H" = "$NOW_H" ]; then
      echo "VOID resize did not land (height unchanged $NOW_H)" | tee -a "$LOG"
      LANDED=0
    fi
  fi
  PREV_H=$NOW_H
done
AFTER_H=$(ghostty_size 2>/dev/null | awk -F'[x ]' '{print $2}')
echo "height after resize $AFTER_H" | tee -a "$LOG"
# for up-and-back, last asked is back to start; check intermediate by logging both
# 20 stills, 0.2 s apart, from the resize (4s)
i=1
while [ $i -le 20 ]; do
  nn=$(printf '%02d' $i)
  still "$JOBDIR/stills/C2r2-$TAG-$CASE-$nn.png"
  sleep 0.2
  i=$((i+1))
done
last=$(wc -l < "$W/cache/block.txt" | tr -d ' ')
for i in $(seq 80); do
  n=$(tr -d ' \n' < "$W/cache/typed-rows" 2>/dev/null || echo 0)
  if [ "${n:-0}" -ge "$last" ]; then
    break
  fi
  sleep 0.1
done
echo "typed-rows end $(cat $W/cache/typed-rows 2>/dev/null) block lines $last" | tee -a "$LOG"
still "$JOBDIR/stills/C2r2-$TAG-$CASE-last.png"
echo "size start $(cat $W/size.txt 2>/dev/null)" | tee -a "$LOG"
echo "window end $(ghostty_size 2>/dev/null)" | tee -a "$LOG"
echo "card $(cat $W/card-meta.txt 2>/dev/null)" | tee -a "$LOG"
if [ -f "$TRACE" ]; then
  for pat in 'hold: resized, as typed' 'hold: resized' 'hold: 4 s' 'hold: stalled' 'hold: turn over' 'early:'; do
    c=$(grep -c "$pat" "$TRACE" || true)
    echo "count [$pat] $c" | tee -a "$LOG"
  done
  grep -E 'early:|hold:' "$TRACE" | tee -a "$LOG" || true
  cp "$TRACE" "$JOBDIR/traces/C2r2-$TAG-$CASE-trace.txt"
  if [ "$LANDED" != 1 ]; then
    head -20 "$TRACE" > "$JOBDIR/traces/C2r2-$TAG-$CASE-trace-first20.txt"
    echo VOID > "$JOBDIR/void-$TAG-$CASE"
  fi
fi
cp "$W/block.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-block.txt" 2>/dev/null || true
cp "$W/block.txt" "$JOBDIR/block.txt" 2>/dev/null || true
cp "$W/card-meta.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-card-meta.txt" 2>/dev/null || true
cp "$W/cache/typed-rows" "$JOBDIR/typed/C2r2-$TAG-$CASE-typed-rows.txt" 2>/dev/null || true
cp "$W/prerun.txt" "$JOBDIR/logs/C2r2-$TAG-$CASE-prerun.txt" 2>/dev/null || true
osascript -e 'tell application "System Events" to keystroke "q"'
sleep 0.15
osascript -e 'tell application "System Events" to key code 36'
sleep 0.4
[ -n "$PID" ] && stop_pid "$PID"
echo "done $TAG $CASE landed=$LANDED" | tee -a "$LOG"
