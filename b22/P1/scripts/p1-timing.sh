#!/bin/bash
# P1 step 6: replay dashboard step 5 under --trace for one binary.
set -u
G=/Users/lume
BIN=$1
TAG=$2
TRACE=$G/b22/out/P1-dash-$TAG.trace
W=$G/b22/ws/P1-dash-$TAG
rm -rf "$W"
mkdir -p "$W/bin" "$W/cache"
rm -f "$TRACE"
cat > $G/b22/harness/p1-env.sh <<EOF
ROW_W=$W
ROW_T=$BIN
ROW_TRACE=$TRACE
ROW_FIXTURE=$G/b22/src/48a5e960/fixtures/pane/dashboard.json
export TILES_SCALE=1
EOF
open -na /Applications/Ghostty.app --args --config-default-files=false --adjust-cell-height=-30% --window-width=155 --window-height=56 -e $G/b22/harness/p1-row.sh
# wait for first frame
for i in $(seq 40); do
  if [ -f "$TRACE" ] && grep -q 'kind=first' "$TRACE"; then
    break
  fi
  sleep 0.2
done
sleep 0.6
# France twice, Germany bar, Germany column, France focus, s on columns, r
$G/b22/helpers/m c 267 447
sleep 0.35
$G/b22/helpers/m c 267 447
sleep 0.35
$G/b22/helpers/m c 333 398
sleep 0.35
$G/b22/helpers/m c 712 480
sleep 0.35
$G/b22/helpers/m c 267 447
sleep 0.35
$G/b22/helpers/m m 712 480
sleep 0.25
osascript -e 'tell application "System Events" to keystroke "s"'
sleep 0.45
osascript -e 'tell application "System Events" to keystroke "r"'
sleep 0.45
screencapture -x -o -l $($G/b22/helpers/wid) $G/b22/jobs/P1/stills/P1-dash-$TAG.png
osascript -e 'tell application "System Events" to keystroke "q"'
sleep 0.4
pid=$($G/b22/helpers/wins | awk '$3=="Ghostty"{print $1; exit}')
if [ -n "$pid" ]; then kill "$pid" 2>/dev/null || true; fi
echo "timing $TAG size=$(cat $W/size.txt 2>/dev/null) clicks=$(grep -c 'kind=click' $TRACE)"
