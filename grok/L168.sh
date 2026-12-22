#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=L168; export LIB_SHA=be11f98f3d929777ebe8e29abcfdbd1e419ac08f; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit be11f98f3d929777ebe8e29abcfdbd1e419ac08f" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 168 in Ghostty: hover readout in a still, one legend click, the card's scale
co pr168 a22c43adf510fcddd7a824119a29eca7b8d82a6a; $G/tiles-pr168 doctor 2>&1 | grep -E "scale|cell"; T=L168
oc ghostty $T pr168 "Chart signups by channel W1 to W8 as a multi-line chart, then stop. Paid 180 220 270 330 400 482 530 566. Organic 410 430 445 450 462 470 476 488. Referral 150 160 140 170 180 120 150 160." || exit 1
for y in $(seq 160 20 460); do for x in $(seq 80 60 760); do $G/m m $x $y; sleep 0.06; grep -q hover $O/$T-trace.txt && { sleep 0.15; st $T-hover; break 2; }; done; done
for y in 170 190 210 230; do for x in $(seq 100 60 760); do $G/m c $x $y; sleep 0.8; grep -q legend $O/$T-trace.txt && { sleep 0.3; st $T-legend; break 2; }; done; done
grep -m4 -E "hover|legend" $O/$T-trace.txt; quit Ghostty
echo "ALL DONE"
# END-OF-SCRIPT
