#!/bin/sh
MAIN=/tmp/t-main/target/release/tiles
PR=/tmp/t-pr/target/release/tiles
export TILES_UPDATE_CHECK=off
LOG="${LATE_DA_LOG:-/tmp/late-da-current.log}"
{
echo "== first: main"
"$MAIN" doctor 2>&1 | grep -E '^terminal|answers:'
echo "== second: pr"
"$PR" doctor 2>&1 | grep -E '^terminal|answers:'
echo "== third: pr"
"$PR" doctor 2>&1 | grep -E '^terminal|answers:'
echo "== end"
} | tee "$LOG"
