#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Rex.app ] || brew install --cask rex-app
JOB=x174; export LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 174 at af0ceee7 vs main in Rex
need git cargo opencode osascript screencapture
sess(){ need opencode; win $1 $2 "$G/tiles-$3 run opencode"; sleep 25; nb; ty "$4"; t0=$(date +%s); for i in $(seq 90); do sleep 1; grep -q "entrance starts\| whole:\| sent settled" $O/$2-trace.txt 2>/dev/null && break; done; echo "$2 card event +$(( $(date +%s)-t0 ))s"; for i in $(seq 12); do st $2-in-$i; sleep 0.08; done; sleep 3; st $2-crisp; cardok $2; inlinechk $2; }
sc(){ for k in fast slow; do d=20000; [ $k = slow ] && d=250000; for i in $(seq 8); do $G/m w 640 300 3 -1 $d; st $1-$k-up-$i; $G/m w 640 300 3 1 $d; st $1-$k-dn-$i; done; done; }
co pr174 af0ceee746c239ddb16c258aec0432f6988d3a05; co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr174 main; do sess Rex x174-$b $b "$P1"; sc x174-$b; quit Rex; done
echo "ALL DONE"
# END-OF-SCRIPT
