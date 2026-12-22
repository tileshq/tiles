#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=L127; export LIB_SHA=be11f98f3d929777ebe8e29abcfdbd1e419ac08f; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit be11f98f3d929777ebe8e29abcfdbd1e419ac08f" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 127 head vs main in Ghostty: one card on screen, a split opens below; stills per row tag
co pr127 adb9f6ce679079d169506f08929ff9f744c1a421; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr127 main; do T=L127-$b; oc ghostty $T $b "$PS" || continue
osascript -e 'tell application "Ghostty" to activate' -e 'tell application "System Events" to keystroke "d" using {command down, shift down}'
for i in $(seq 10); do sleep 0.2; st $T-split-$i; done; sleep 3; st $T-settled; grep -E "resized|rows by|drawn|whole" $O/$T-trace.txt | head -6; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
