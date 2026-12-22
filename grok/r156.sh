#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=r156; export LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 156 at its moved head ee5e0978 in Ghostty: chart from a CSV file
need git cargo opencode osascript screencapture; co pr156 ee5e0978f9eb6471fc66a1cca77c1c6260956aab
printf 'week,signups\nW1,120\nW2,180\nW3,150\nW4,240\nW5,310\n' > $G/ws/signups.csv
oc ghostty r156 pr156 "Chart the file signups.csv in this folder as a column chart, then stop."; grep -E "tiles session|drawn in|sent settled" $O/r156-trace.txt | head -3; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
