#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=w62; export LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 62 inline in Warp and Ghostty
need git cargo opencode osascript screencapture
sess(){ need opencode; win $1 $2 "$G/tiles-$3 run opencode"; sleep 25; nb; ty "$4"; t0=$(date +%s); for i in $(seq 90); do sleep 1; grep -q "entrance starts\| whole:\| sent settled" $O/$2-trace.txt 2>/dev/null && break; done; echo "$2 card event +$(( $(date +%s)-t0 ))s"; for i in $(seq 12); do st $2-in-$i; sleep 0.08; done; sleep 3; st $2-crisp; cardok $2; inlinechk $2; }
sc(){ for k in fast slow; do d=20000; [ $k = slow ] && d=250000; for i in $(seq 8); do $G/m w 640 300 3 -1 $d; st $1-$k-up-$i; $G/m w 640 300 3 1 $d; st $1-$k-dn-$i; done; done; }
co pr62 57074464ae19f68e4aa5d88b1208a4a0b0e45aa1
for a in Warp ghostty; do sess $a w62-$a pr62 "$P1"; ty "Now chart W1 120, W2 180, W3 150, W4 240 as columns, then 15 short lines"; sleep 60; nb; st w62-$a-2; [ $a = Warp ] && quit Warp || quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
