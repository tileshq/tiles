#!/bin/bash
# Count page rows: from Home, Down until a Down adds no kind=scroll. Cap 80.
set -u
. /Users/lume/b28/harness/common.sh
TRACE=$1
SIZE=$2
LOG=$3
front_ghostty
key 115
sleep 0.4
before=$(grep -c 'kind=scroll' "$TRACE" || true)
moved=0
n=0
while [ "$n" -lt 80 ]; do
  n=$((n+1))
  prev=$(grep -c 'kind=scroll' "$TRACE" || true)
  key 125
  sleep 0.3
  now=$(grep -c 'kind=scroll' "$TRACE" || true)
  if [ "$now" -le "$prev" ]; then
    echo "Down $n added no kind=scroll; stop" | tee -a "$LOG"
    break
  fi
  moved=$((moved+1))
done
lines=$(sed -n '2p' "$SIZE")
page=$(( (lines - 1) + moved ))
echo "M=$moved lines=$lines page_rows=$page" | tee -a "$LOG"
echo "$moved" > /Users/lume/b28/logs/count-M.txt
echo "$page" > /Users/lume/b28/logs/count-page.txt
key 115
sleep 0.4
