#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/D2-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }

fresh_home
W=$B21/ws/D2
rm -rf "$W"; mkdir -p "$W/cache"
cp /Users/lume/b21/src/pane/tall-dashboard.json "$W/"
rm -f "$B21/out/D2-ready.txt" "$B21/out/D2-trace.txt" "$B21/out/D2-doctor.txt" "$B21/out/D2-size.txt" "$B21/out/D2-tiles-trace.txt"

log "D2 start $(date)"
log "plain build; PR 190 fa4cb1dd --profile pane"
ghostty_open "$B21/D2.sh" 100 40 || { log "VOID open"; stop_started; exit 1; }
wait_file "$B21/out/D2-ready.txt" 60 || { log "VOID pane not ready"; still D2-void; stop_started; exit 1; }
sleep 1.2
osascript -e 'tell application "System Events" to set frontmost of process "Ghostty" to true' >/dev/null
log "tput:"
cat "$B21/out/D2-size.txt" | tee -a "$RES"
COLS=$(sed -n '1p' "$B21/out/D2-size.txt")
ROWS=$(sed -n '2p' "$B21/out/D2-size.txt")
if [ "$COLS" != 100 ] || [ "$ROWS" != 40 ]; then
  log "VOID size $COLS $ROWS"
  still D2-void-size
  tyn q; sleep 0.3; stop_started
  exit 1
fi
log "doctor:"
cat "$B21/out/D2-doctor.txt" | tee -a "$RES"
log "bounds $(/tmp/wbounds)"

# 3 first frame
still D2-3

# 4 wheel, 5 notches
/tmp/gk/m m 400 400
for i in 1 2 3 4 5; do
  /tmp/gk/m w 400 400 1 -1 80000
  sleep 0.35
  still "D2-4-$i"
done

# 5 Page Down x3, End, Down, End
key 121; sleep 0.35; still D2-5-pd1
key 121; sleep 0.35; still D2-5-pd2
key 121; sleep 0.35; still D2-5-pd3
key 119; sleep 0.35; still D2-5-end
key 125; sleep 0.35; still D2-5-down
key 119; sleep 0.35; still D2-5-end2

# 6 Home, Up
key 115; sleep 0.4; still D2-6-home
key 126; sleep 0.35; still D2-6-up

# 7 hold Down 2 s, stills every 0.2 s
/tmp/gk/hold 125 2000 &
HPID=$!
for i in $(seq -w 1 10); do
  still "D2-7-$i"
  sleep 0.05
done
wait "$HPID" || true
sleep 0.2
still D2-7-end

# 8 click a column after scrolling
# scroll until the Germany orders column is on screen
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
  /tmp/gk/m w 400 400 1 -1 50000
  sleep 0.12
done
sleep 0.3
still D2-8-before
# Germany column centre from the seek still: window 148,500 -> screen y +30
/tmp/gk/m c 148 530
sleep 0.45
still D2-8-click

# 9 Home, then bring the cut Germany column back, hover
key 115; sleep 0.45
still D2-9-home
for i in 1 2 3 4 5 6 7 8 9 10 11 12; do
  /tmp/gk/m w 400 400 1 -1 50000
  sleep 0.12
done
sleep 0.35
still D2-9-cut
/tmp/gk/m m 148 530
sleep 0.45
still D2-9-hover
key 125
sleep 0.4
still D2-9-down
# scroll until the column is whole
for i in 1 2 3 4; do
  /tmp/gk/m w 148 530 1 -1 60000
  sleep 0.2
done
sleep 0.35
still D2-9-whole

# 10 Home, resize to 30 rows and back to 40, End
key 115; sleep 0.4
still D2-10-home
# 40 rows window height 716; 10 rows * 17 = 170
set_front_window_size 804 546
sleep 0.6
still D2-10-30
key 119; sleep 0.4
still D2-10-30-end
set_front_window_size 804 716
sleep 0.6
still D2-10-40
key 119; sleep 0.4
still D2-10-40-end

# 11 quit
tyn q
sleep 0.5
still D2-11-quit
stop_started

log "scroll writes:"
grep 'kind=scroll' "$B21/out/D2-trace.txt" | tee -a "$RES"
log "scroll writes not ending cards=0:"
grep 'kind=scroll' "$B21/out/D2-trace.txt" | grep -v 'cards=0' | tee -a "$RES" || log "none"
END=$(python3 -c 'import time; print(time.time())')
log "D2 wall_s $(python3 -c "print(round($END-$START,1))")"
log "D2 done"
