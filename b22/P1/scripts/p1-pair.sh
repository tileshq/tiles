#!/bin/bash
# Click pair at screen x,y. Usage: p1-pair.sh <tag> <x> <y> <before-still-name>
set -u
G=/Users/lume
JOB=P1
. $G/b22/harness/common.sh
TAG=$1; X=$2; Y=$3; BEFORE=$4
osascript -e 'tell application "Ghostty" to activate' >/dev/null 2>&1 || true
still_front "P1-$TAG-pre"
click_xy "$X" "$Y"
sleep 0.35
still_front "P1-$TAG-c1"
click_xy "$X" "$Y"
sleep 0.35
still_front "P1-$TAG-c2"
echo "PAIR $TAG at $X,$Y"
echo -n "c1 vs pre: "; pixcmp "$OUT/stills/P1-$TAG-pre.png" "$OUT/stills/P1-$TAG-c1.png"
echo -n "c2 vs pre: "; pixcmp "$OUT/stills/P1-$TAG-pre.png" "$OUT/stills/P1-$TAG-c2.png"
echo -n "c2 vs before: "; pixcmp "$OUT/stills/$BEFORE" "$OUT/stills/P1-$TAG-c2.png"
echo -n "c1 vs before: "; pixcmp "$OUT/stills/$BEFORE" "$OUT/stills/P1-$TAG-c1.png"
