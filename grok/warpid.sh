#!/bin/bash
# Does Warp get identified by tiles run at main, PR 130, 174, 62 heads? No model used.
JOB=warpid; git fetch -q origin 0912f0a84e6d1cfbc1dce3b25ebb6cd1a0a21ddb && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
need git cargo osascript screencapture; defaults read /Applications/Warp.app/Contents/Info CFBundleShortVersionString
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat'; echo "banners close exit $?"; }
for b in main:ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed pr130:34d9b8ae09917c3e33dfabf15c17719a3d020f16 pr174:887dcc6567c68fe8fecab8a59ef6cd572756653c pr62:57074464ae19f68e4aa5d88b1208a4a0b0e45aa1; do co ${b%%:*} ${b#*:}; done
for b in main pr130 pr174 pr62; do
win Warp id-$b "{ env | grep -E '^(TERM|TERM_PROGRAM|TERM_PROGRAM_VERSION|WARP[A-Z_]*)='; $G/tiles-$b doctor; $G/tiles-$b run --dry-run opencode 2>&1 | head -4; } >$O/id-$b.txt 2>&1"
sleep 25; nb; st id-$b; grep -E "^terminal|route|TERM_PROGRAM=" $O/id-$b.txt | head -4; done
osascript -e 'tell application "Warp" to quit'; sleep 2; osascript -e 'tell application "System Events" to key code 36'
echo "ALL DONE"
# END-OF-SCRIPT
