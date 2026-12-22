#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Rex.app ] || brew install --cask rex-app
JOB=x174c; export LIB_SHA=7a6c0621ce31069b6512a06bdff030af3ba44e90; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit 7a6c0621ce31069b6512a06bdff030af3ba44e90" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 174 at af0ceee7 in Rex: entrance stills, card-time still, wheel stills (main baseline: x174)
co pr174 af0ceee746c239ddb16c258aec0432f6988d3a05; T=x174c
oc Rex $T pr174 "$PS" || exit 1; for i in $(seq 6); do st $T-after-$i; sleep 0.1; done
for k in 20000 250000; do for i in $(seq 6); do $G/m w 640 380 3 -1 $k; st $T-$k-up-$i; $G/m w 640 380 3 1 $k; st $T-$k-dn-$i; done; done
grep -E "tiles session|entrance|whole:" $O/$T-trace.txt | head -6; quit Rex
echo "ALL DONE"
# END-OF-SCRIPT
