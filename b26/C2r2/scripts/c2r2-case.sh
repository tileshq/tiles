#!/bin/bash
# Run one C2r2 case. Usage: c2r2-case.sh <build-tag> <binary> <fixture> <case> <resize-rows...>
set -u
G=/Users/lume
. $G/b26/harness/common.sh
TAG=$1
BIN=$2
FIX=$3
CASE=$4
shift 4
JOBDIR=$G/b26/jobs/C2r2
mkdir -p "$JOBDIR/stills" "$JOBDIR/logs" "$JOBDIR/traces" "$JOBDIR/typed"
W=$G/b26/ws/C2r2-$TAG-$CASE
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache"
TRACE=$G/b26/out/C2r2-$TAG-$CASE-trace.txt
rm -f "$TRACE"
LOG=$JOBDIR/logs/C2r2-$TAG-$CASE.txt
: > "$LOG"
CELL=${CELL:-8x17}
cat > $G/b26/harness/c2r2-env.sh <<EOF
ROW_W=$W
ROW_T=$BIN
ROW_TRACE=$TRACE
ROW_FIXTURE=$FIX
ROW_CELL=$CELL
EOF
PID=$(open_ghostty $G/b26/C2r2-row.sh 80 40 | head -n 1)
echo "pid $PID" | tee -a "$LOG"
[ -n "$PID" ] && note_pid "$PID"
# wait for prerun
gotp=0
for i in $(seq 80); do
  if [ -f "$W/prerun.txt" ]; then gotp=1; break; fi
  if [ -f "$W/prerun-void" ]; then
    echo "VOID prerun" | tee -a "$LOG"
    cat "$W/prerun.txt" 2>/dev/null | tee -a "$LOG"
    still_job C2r2 "C2r2-$TAG-$CASE-void" "$JOBDIR/stills"
    [ -n "$PID" ] && stop_pid "$PID"
    echo VOID > "$JOBDIR/void-$TAG-$CASE"
    exit 0
  fi
  sleep 0.1
done
if [ "$gotp" != 1 ]; then
  echo "VOID prerun.txt never appeared" | tee -a "$LOG"
  still_job C2r2 "C2r2-$TAG-$CASE-void" "$JOBDIR/stills"
  [ -n "$PID" ] && stop_pid "$PID"
  echo VOID > "$JOBDIR/void-$TAG-$CASE"
  exit 0
fi
echo "prerun:" | tee -a "$LOG"
cat "$W/prerun.txt" | tee -a "$LOG"
echo "start size $(cat $W/size.txt 2>/dev/null)" | tee -a "$LOG"
# wait until typed-rows is at least 4
got=0
for i in $(seq 120); do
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
  still_job C2r2 "C2r2-$TAG-$CASE-void" "$JOBDIR/stills"
  [ -n "$PID" ] && stop_pid "$PID"
  echo VOID > "$JOBDIR/void-$TAG-$CASE"
  exit 0
fi
if [ -f "$TRACE" ] && grep -q 'early:' "$TRACE"; then
  echo "early line present; did not resize" | tee -a "$LOG"
  grep 'early:' "$TRACE" | tee -a "$LOG"
  still_job C2r2 "C2r2-$TAG-$CASE-void" "$JOBDIR/stills"
  osascript -e 'tell application "System Events" to keystroke "q"'
  sleep 0.15
  osascript -e 'tell application "System Events" to key code 36'
  sleep 0.3
  [ -n "$PID" ] && stop_pid "$PID"
  echo EARLY > "$JOBDIR/early-$TAG-$CASE"
  cp "$TRACE" "$JOBDIR/traces/" 2>/dev/null || true
  cp "$W/block.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-block.txt" 2>/dev/null || true
  exit 0
fi
echo "no early line; resizing" | tee -a "$LOG"
front_ghostty
START_ROWS=$(awk '{for(i=1;i<=NF;i++) if($i ~ /^rows=/){split($i,a,"="); print a[2]}}' "$W/size.txt")
START_ROWS=${START_ROWS:-39}
echo "resize from start rows $START_ROWS" | tee -a "$LOG"
for rows in "$@"; do
  resize_ghostty_rows "$rows" "$START_ROWS" | tee -a "$LOG"
  sleep 0.15
done
# 20 stills, 0.2 s apart, from the resize (4s)
i=1
while [ $i -le 20 ]; do
  nn=$(printf '%02d' $i)
  still_job C2r2 "C2r2-$TAG-$CASE-$nn" "$JOBDIR/stills"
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
still_job C2r2 "C2r2-$TAG-$CASE-last" "$JOBDIR/stills"
echo "size $(cat $W/size.txt 2>/dev/null)" | tee -a "$LOG"
echo "card $(cat $W/card-meta.txt 2>/dev/null)" | tee -a "$LOG"
if [ -f "$TRACE" ]; then
  for pat in 'hold: resized, as typed' 'hold: resized' 'hold: 4 s' 'hold: stalled' 'early:'; do
    c=$(grep -c "$pat" "$TRACE" || true)
    echo "count [$pat] $c" | tee -a "$LOG"
  done
  grep -E 'early:|hold:' "$TRACE" | tee -a "$LOG" || true
  cp "$TRACE" "$JOBDIR/traces/C2r2-$TAG-$CASE-trace.txt"
fi
cp "$W/block.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-block.txt" 2>/dev/null || true
cp "$W/card-meta.txt" "$JOBDIR/typed/C2r2-$TAG-$CASE-card-meta.txt" 2>/dev/null || true
cp "$W/cache/typed-rows" "$JOBDIR/typed/C2r2-$TAG-$CASE-typed-rows.txt" 2>/dev/null || true
osascript -e 'tell application "System Events" to keystroke "q"'
sleep 0.15
osascript -e 'tell application "System Events" to key code 36'
sleep 0.4
[ -n "$PID" ] && stop_pid "$PID"
echo "done $TAG $CASE" | tee -a "$LOG"
