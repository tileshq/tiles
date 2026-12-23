#!/bin/bash
# Run one C2r case. Usage: c2r-case.sh <build-tag> <binary> <fixture> <case> <resize-rows...>
set -u
G=/Users/lume
JOB=C2r
. $G/b22/harness/common.sh
TAG=$1
BIN=$2
FIX=$3
CASE=$4
shift 4
W=$G/b22/ws/C2r-$TAG-$CASE
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache"
TRACE=$G/b22/out/C2r-$TAG-$CASE-trace.txt
rm -f "$TRACE"
LOG=$OUT/logs/C2r-$TAG-$CASE.txt
: > "$LOG"
cat > $G/b22/harness/c2r-env.sh <<EOF
ROW_W=$W
ROW_T=$BIN
ROW_TRACE=$TRACE
ROW_FIXTURE=$FIX
EOF
open -na /Applications/Ghostty.app --args --config-default-files=false --window-width=80 --window-height=40 -e $G/b22/harness/c2r-row.sh
pid=""
for i in $(seq 40); do
  pid=$($H/wins | awk '$3=="Ghostty"{print $1; exit}')
  [ -n "$pid" ] && break
  sleep 0.15
done
echo "pid $pid" | tee -a "$LOG"
[ -n "$pid" ] && note_pid "$pid"
# wait until typed-rows is at least 4
got=0
for i in $(seq 80); do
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
  still "C2r-$TAG-$CASE-void"
  [ -n "$pid" ] && stop_pid "$pid"
  exit 0
fi
if [ -f "$TRACE" ] && grep -q 'early:' "$TRACE"; then
  echo "VOID early line present; did not resize" | tee -a "$LOG"
  grep 'early:' "$TRACE" | tee -a "$LOG"
  still "C2r-$TAG-$CASE-void"
  # quit stand-in
  osascript -e 'tell application "System Events" to keystroke "q"'
  sleep 0.15
  osascript -e 'tell application "System Events" to key code 36'
  sleep 0.3
  [ -n "$pid" ] && stop_pid "$pid"
  echo VOID > "$OUT/void-$TAG-$CASE"
  exit 0
fi
echo "no early line; resizing" | tee -a "$LOG"
for rows in "$@"; do
  bash $G/b22/harness/c2r-resize.sh "$rows" | tee -a "$LOG"
  sleep 0.15
done
# 20 stills, 0.2 s apart, from the resize
i=1
while [ $i -le 20 ]; do
  nn=$(printf '%02d' $i)
  still "C2r-$TAG-$CASE-$nn"
  sleep 0.2
  i=$((i+1))
done
# wait for last block row
last=$(wc -l < "$W/cache/block.txt" | tr -d ' ')
for i in $(seq 80); do
  n=$(tr -d ' \n' < "$W/cache/typed-rows" 2>/dev/null || echo 0)
  if [ "${n:-0}" -ge "$last" ]; then
    break
  fi
  sleep 0.1
done
echo "typed-rows end $(cat $W/cache/typed-rows) block lines $last" | tee -a "$LOG"
still "C2r-$TAG-$CASE-last"
echo "size $(cat $W/size.txt 2>/dev/null)" | tee -a "$LOG"
echo "card $(cat $W/card-meta.txt 2>/dev/null)" | tee -a "$LOG"
if [ -f "$TRACE" ]; then
  for pat in 'hold: resized, as typed' 'hold: resized' 'hold: 4 s' 'hold: stalled' 'early:'; do
    c=$(grep -c "$pat" "$TRACE" || true)
    echo "count [$pat] $c" | tee -a "$LOG"
  done
  grep -E 'early:|hold:' "$TRACE" | tee -a "$LOG" || true
fi
osascript -e 'tell application "System Events" to keystroke "q"'
sleep 0.15
osascript -e 'tell application "System Events" to key code 36'
sleep 0.4
[ -n "$pid" ] && stop_pid "$pid"
echo "done $TAG $CASE" | tee -a "$LOG"
