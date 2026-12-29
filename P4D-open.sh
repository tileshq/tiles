#!/bin/bash
set -u
G=/Users/lume
B=b54
JOB=P4D
. "$G/$B/rig/rc1.sh"
. "$G/$B/rig/b51.sh"
chmod 755 "$G/$B/P4D.sh"
mkdir -p "$O" "$G/$B/proj-i/.state"
echo "P4D wall start $(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee "$O/wall.txt"
echo "Grok weekly % at P4D start: 23% (not readable live on this VM)" | tee -a "$O/wall.txt"
vis
prompts_now P4D-start || log "P4D-start dialog listed"
whole P4D-start
"$G/$B/h/m" m 640 5
snap P4D
open -na /Applications/iTerm.app --env LANG=en_US.UTF-8 --env LC_ALL=en_US.UTF-8
sleep 8
PI=$(newpid P4D iTerm.app/Contents/MacOS/iTerm2)
log "PI=${PI:-none}"
psrow "${PI:-0}"
prompts_now P4D-open || log "P4D-open dialog listed"
whole P4D-open
if [ -z "${PI:-}" ]; then log "P4D: no iTerm2 pid"; exit 1; fi
FP=$(frontpid)
log "frontpid $FP want $PI"
if [ "$FP" != "$PI" ]; then
  open -a /Applications/iTerm.app
  sleep 1
  log "frontpid after open -a $(frontpid) want $PI"
fi
chord n "command down"
sleep 3
place "$PI" 1000 690
fits "$PI" P4D || true
echo "$PI" > "$O/P4D-pid.txt"
FP=$(frontpid)
log "frontpid before shell $FP want $PI"
ty "bash $G/b54/P4D.sh"
sleep 3
still P4D-shell "$PI"
ty 'stty size'
sleep 1
still P4D-stty "$PI"
# copy size the shell wrote
cat "$O/P4D-size.txt" || true
echo "P4D open done PI=$PI"
