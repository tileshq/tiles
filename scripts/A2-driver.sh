#!/bin/bash
for v in $(env | awk -F= '/^(HERDR|WARP)_/ {print $1}'); do unset "$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_|^(TMUX|TMUX_PANE|STY)=' && { echo "VOID row: multiplexer/HERDR/WARP env leaked"; exit 3; }
G=/Users/lume
W=$G/b23/ws/A2
export HOME=$G/b23/home PATH=$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=$W/cache TILES_UPDATE_CHECK=off
export W
mkdir -p $W/bin $W/cache $G/b23/out $G/b23/jobs/A2/traces
cp $G/b23/standins/S1t $W/bin/codex
chmod 755 $W/bin/codex
cd $W
CSV=$G/b23/jobs/A2/A2-times.csv
echo "n,build,start,total" > "$CSV"
LOG=$G/b23/jobs/A2/logs/driver.log
: > "$LOG"

launch() {
  local build=$1 sha8=$2 counted=$3 n=$4
  local T=$G/b23/bin/tiles-$sha8
  local tag="A2-${build}-${n}"
  [ "$counted" = warm ] && tag="A2-${build}-warm${n}"
  export T
  export TILES_TRACE=$G/b23/out/${tag}-trace.txt
  rm -f "$W/t1" "$TILES_TRACE"
  clear
  t0=$(/usr/bin/perl -MTime::HiRes=time -e 'print time')
  $T run codex
  rc=$?
  t2=$(/usr/bin/perl -MTime::HiRes=time -e 'print time')
  t1=$(cat "$W/t1" 2>/dev/null || echo "")
  start=""
  total=""
  if [ -n "$t1" ]; then
    start=$(/usr/bin/perl -e "print $t1 - $t0")
    total=$(/usr/bin/perl -e "print $t2 - $t0")
  fi
  echo "$tag counted=$counted rc=$rc t0=$t0 t1=$t1 t2=$t2 start=$start total=$total" | tee -a "$LOG"
  if [ "$counted" = yes ]; then
    echo "$n,$build,$start,$total" >> "$CSV"
  fi
  [ -f "$TILES_TRACE" ] && cp "$TILES_TRACE" $G/b23/jobs/A2/traces/${tag}-trace.txt
}

# 2 warm-ups per build, uncounted
launch main e518a850 warm 1
launch main e518a850 warm 2
launch pr abd973be warm 1
launch pr abd973be warm 2

# 20 launches per build, interleaved main, pr, main, pr, ...
i=1
while [ "$i" -le 20 ]; do
  launch main e518a850 yes "$i"
  launch pr abd973be yes "$i"
  i=$((i+1))
done

echo DONE > $G/b23/jobs/A2/logs/driver-done
echo "A2 driver finished"
sleep 600
