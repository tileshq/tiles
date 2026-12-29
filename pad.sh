#!/bin/bash
# pad.sh <cols> <rows> <cell w> <cell h> <screen w> <screen h>: GROK-B50's Ghostty paddings.
# Prints the --window-padding-x/-y (points; on a 1x screen points are pixels) that leave a grid of
# exactly <cols> x <rows> cells in a window of the screen's whole size (Ghostty non-native fullscreen):
# the grid is floor((screen - 2 * padding) / cell), and each padding here leaves 0 or 1 spare point.
[ $# -eq 6 ] || { echo "usage: pad.sh <cols> <rows> <cell w> <cell h> <screen w> <screen h>"; exit 2; }
c=$1 r=$2 cw=$3 ch=$4 sw=$5 sh=$6
px=$(( (sw - c * cw) / 2 )); py=$(( (sh - r * ch) / 2 ))
if [ "$px" -lt 0 ] || [ "$py" -lt 0 ]; then echo "too big: ${c}x${r} cells of ${cw}x${ch} need more than ${sw}x${sh}"; exit 1; fi
echo "--window-padding-x=$px --window-padding-y=$py"
