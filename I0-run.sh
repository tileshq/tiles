#!/bin/bash
set -u
G=/Users/lume
B=b54
JOB=I0
. "$G/$B/rig/rc1.sh"
. "$G/$B/rig/b51.sh"
chmod 755 "$G/$B/I0-doctor.sh"
mkdir -p "$O"
echo "I0 wall start $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee "$O/wall.txt"
echo "Grok weekly % at I0 start: 23% (not readable live on this VM)" | tee -a "$O/wall.txt"
vis
prompts_now I0-start || log "I0-start dialog listed"
whole I0-start
echo "iTerm2 $(defaults read /Applications/iTerm.app/Contents/Info.plist CFBundleShortVersionString), already installed"
snap iterm-pre
if grep -q 'iTerm.app/Contents/MacOS/iTerm2' "$O/ps-iterm-pre-before.txt"; then
  log "an iTerm2 not started by this batch is running"
  echo "I0, P4D NOT RUN: an iTerm2 not started by this batch is running" | tee -a "$O/wall.txt"
  exit 0
fi
itermprep | tee "$O/itermprep.txt"
"$G/$B/h/m" m 640 5
snap iterm
OPEN=$(date +%s)
open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8
sleep 8
PI=$(newpid iterm iTerm.app/Contents/MacOS/iTerm2)
log "PI=${PI:-none}"
psrow "${PI:-0}"
prompts_now I0-open || log "I0-open dialog listed"
whole I0-1-open
if [ -z "${PI:-}" ]; then
  log "I0: no iTerm2 pid"
  exit 1
fi
FP=$(frontpid)
log "frontpid $FP want $PI"
if [ "$FP" != "$PI" ]; then
  open -a /Applications/iTerm.app
  sleep 1
  FP=$(frontpid)
  log "frontpid after open -a $FP want $PI"
fi
chord n "command down"
sleep 3
place "$PI" 1000 690
fits "$PI" I0-window || true
whole I0-2-window
FP=$(frontpid)
log "frontpid before doctor $FP want $PI"
ty "bash $G/b54/I0-doctor.sh"
sleep 5
still I0-3-doctor "$PI"
NOW=$(date +%s)
LEFT=$((40 - (NOW - OPEN)))
if [ "$LEFT" -gt 0 ]; then
  log "waiting ${LEFT}s to reach 40s from open"
  sleep "$LEFT"
fi
prompts_now I0-late || log "I0-late dialog listed"
whole I0-4-late
stopapp "$PI"
echo "I0 wall end $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$O/wall.txt"
ps -axo pid,ppid,tty,comm | awk '$4 ~ /iTerm/ {print}'
echo "I0 driver done"
