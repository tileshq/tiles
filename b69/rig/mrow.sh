# mrow.sh: the motion rows' driver helpers (GROK-B69, tiles-motion-checks, 31 Dec 2026; main's calls applied 23:00Z). bash 3.2 safe.
# Source it after rc1.sh in a job's driver shell (G, B=b69, JOB set; rc1.sh has set O and H and built $H/m and $H/wl).
#   burst_on <run> <pid>   screencapture -l stills of that pid's window only (one still = one screencapture -x -o -t jpg
#                          -l <id> of one moment, about 5 a second) into $O/<run>-strip/fNNNNN.jpg + times.txt, until
#                          burst_off. MR_NO_STRIP=1 is the default (main's call 1: no ScreenCaptureKit); the strip helper
#                          is used only if MR_NO_STRIP is set empty AND $G/$B/rig/strip.swift exists (it is not in B69).
#                          ENTRANCE, BLINK, VANISH and LINE read Tiles' timed bytes, not the stills; COLOUR reads the stills.
#   burst_off <run>
#   mark <run> chart|end <label>   one line "<epoch s> <kind> <label>" in $O/<run>.marks (motion.py's marks)
#   wheel <pid> up|down <n>        n real scroll-wheel notches (CGEvent, one line each) over the window's middle, 80 ms apart
#   wheels <run> <pid>             the six bursts: up 5, down 5, up 3, down 3, up 8, down 8, 1.5 s apart (marks each)
#   pgkeys <run>                   Page Up x3, Page Down x3, one a second (System Events key codes 116/121)
#   calib                          (in the row script, before tiles) the two block rows the colour judge reads the grid from
#   judge <run> <rows> <cols>      motion.py over $O/<run>.rec (the row's script -r file) and mcolour.py over the strip
#                                  frames: writes $O/<run>-motion.txt, $O/<run>-colour.txt, $O/<run>-motion.json
# Nothing here runs ps with arguments shown, pgrep, lsof, killall or pkill, or osascript "tell application" to a terminal.
now(){ /usr/bin/python3 -c 'import time;print("%.3f"%time.time())'; }
MR_NO_STRIP=${MR_NO_STRIP-1}
if [ -z "$MR_NO_STRIP" ] && [ -f "$G/$B/rig/strip.swift" ] && [ ! -x "$H/strip" ]; then swiftc -O -o "$H/strip" "$G/$B/rig/strip.swift" > "$O/strip-build.txt" 2>&1; log "strip helper exit $?"; fi
log "mrow.sh: MR_NO_STRIP='$MR_NO_STRIP' ($([ -n "$MR_NO_STRIP" ] && echo 'screencapture -l stills only' || echo 'strip helper if built'))"
burst_on(){ local id d=$O/$1-strip; id=$(winof "$2"); rm -rf "$d"; mkdir -p "$d"
  if [ -z "$id" ]; then log "burst $1: no window id for pid $2: no stills (COLOUR NOT RUN for this run)"; return 1; fi
  if [ -z "${MR_NO_STRIP:-}" ] && [ -x "$H/strip" ]; then
    "$H/strip" "$id" 300 "$d" "$d/stop" 1400 > "$d/strip.out" 2>&1 & echo $! > "$d/pid"; sleep 1.5
    if [ -s "$d/times.txt" ] || grep -q started "$d/strip.out"; then log "burst $1: ScreenCaptureKit frames of window $id ($(head -1 "$d/strip.out"))"; return 0; fi
    log "burst $1: the strip helper did not start ($(tr '\n' ' ' < "$d/strip.out" | cut -c1-160)); screencapture stills instead"
  fi
  ( n=0; while [ ! -e "$d/stop" ] && [ $n -lt 3000 ]; do f=$(printf 'f%05d.jpg' $n); t=$(now)
      screencapture -x -o -t jpg -l "$id" "$d/$f" 2>/dev/null && echo "$t $f" >> "$d/times.txt"; n=$((n+1)); done ) & echo $! > "$d/pid"
  log "burst $1: screencapture -l stills of window $id (about 5 a second: the colour judge runs, frame timing comes from the bytes)"; }
burst_off(){ local d=$O/$1-strip; touch "$d/stop"; sleep 1; kill "$(cat "$d/pid")" 2>/dev/null; log "burst $1 off: $(wc -l < "$d/times.txt" 2>/dev/null | tr -d ' ') stills, $(du -sk "$d" | cut -f1) KB"; }
mark(){ echo "$(now) $2 ${3:-x}" >> "$O/$1.marks"; log "mark $1 $2 ${3:-}"; }
wheel(){ local g x y w h; g=$(get_geom "$1" | tr -d ' '); IFS=, read -r x y w h <<< "$g"
  "$H/m" w $((x + w / 2)) $((y + h / 2)) "$3" "$([ "$2" = up ] && echo 1 || echo -1)" 80000; }
wheels(){ local s; for s in "up 5" "down 5" "up 3" "down 3" "up 8" "down 8"; do set -- "$1" "$2" $s; mark "$1" wheel "$3$4"; wheel "$2" "$3" "$4"; sleep 1.5; done; }
pgkeys(){ local i; for i in 1 2 3; do mark "$1" key pgup; kc 116; sleep 1; done; for i in 1 2 3; do mark "$1" key pgdn; kc 121; sleep 1; done; }
judge(){ local d=$O/$1-strip cal
  /usr/bin/python3 -I "$G/$B/rig/motion.py" --script-mac "$O/$1.rec" --size "$2" "$3" --marks "$O/$1.marks" --epoch --json "$O/$1-motion.json" > "$O/$1-motion.txt" 2>&1
  log "motion $1 exit $?: $(tail -1 "$O/$1-motion.txt")"
  # colour: the frames nearest each chart's arrival + 1 s and its window's end, made PNG by sips (the strip writes JPEG)
  : > "$d/png.txt"
  while read -r t f; do case "$f" in *.jpg) sips -s format png "$d/$f" --out "$d/${f%.jpg}.png" >/dev/null 2>&1 && echo "$t $d/${f%.jpg}.png" >> "$d/png.txt";; *) echo "$t $d/$f" >> "$d/png.txt";; esac; done < "$d/times.txt"
  # the calibration frame: the first one at least 0.3 s after the row script showed its two block rows ($O/<run>.calib)
  cal=$(awk -v c="$(cat "$O/$1.calib" 2>/dev/null || echo 0)" '$1 >= c + 0.3 {print $2; exit}' "$d/png.txt")
  /usr/bin/python3 -I "$G/$B/rig/mcolour.py" --stills "$d/png.txt" --calib "$cal" --size "$2" "$3" --script-mac "$O/$1.rec" --marks "$O/$1.marks" --epoch > "$O/$1-colour.txt" 2>&1
  log "colour $1 exit $?: $(tail -1 "$O/$1-colour.txt")"
  # keep the pushed folder small: the PNGs the judges read stay as one in ten, every JPEG stays (they are small)
  awk 'NR % 10 != 1 {print $2}' "$d/png.txt" | while read -r p; do rm -f "$p"; done; rm -f "$d"/*.gray; }
