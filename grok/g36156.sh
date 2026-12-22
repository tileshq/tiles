#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=g36156; git fetch -q origin 0912f0a84e6d1cfbc1dce3b25ebb6cd1a0a21ddb && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; need opencode osascript screencapture git cargo; [ -d /Applications/Ghostty.app ] || { echo "need: no Ghostty.app"; exit 127; }
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
oc(){ need opencode; win $1 $2 "$G/tiles-$3 run opencode"; sleep 25; nb; ty "$4"; for i in $(seq 75); do sleep 2; grep -qE ' whole:| shown settled| sent settled| drawn in its block' $O/$2-trace.txt 2>/dev/null && break; done; sleep 3; nb; st $2-card; grep -E "tiles session|window: opened" $O/$2-trace.txt | head -2; cardok $2; }
# PR 36 card height in Ghostty at the VM's 1x display; PR 156 chart from a CSV file
co pr36 93400eeffae5ef1b9c9112ea048d8439419b5b2d; win ghostty 36-doctor "$G/tiles-pr36 doctor >$O/36-doctor.txt 2>&1; sleep 20"; sleep 8; nb; st 36-doctor; quit Ghostty; grep -E "^terminal|scale|cell" $O/36-doctor.txt
oc ghostty 36-oc pr36 "$P1"; quit Ghostty
co pr156 1cf90fd4d7b49e5c11c7170cfa5c8c1d49d4fd7b; printf 'week,signups\nW1,120\nW2,180\nW3,150\nW4,240\nW5,310\n' >$G/ws/signups.csv
oc ghostty 156-oc pr156 "Chart the rows of the file $G/ws/signups.csv as a column chart, passing the file path to the chart tool"; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
