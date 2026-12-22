#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
true
JOB=v130m; export LIB_SHA=c825a19942ef25f1f1782c3abafce3dbeaa2f7a5; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit c825a19942ef25f1f1782c3abafce3dbeaa2f7a5" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 130's comparison run: main only in Warp, on a free model that still answers (MiMo first, else DeepSeek); wheel stills as in w130
prep_oc; for m in opencode/mimo-v2.6-flash-free opencode/deepseek-v4.1-flash-free; do python3 -c 'import json,pathlib,sys;p=pathlib.Path.home()/".config/opencode/opencode.json";d=json.loads(p.read_text()) if p.exists() else {};d["model"]=sys.argv[1];p.write_text(json.dumps(d))' $m; perl -e "alarm 120; exec @ARGV" opencode run "Reply with the word pong only" 2>&1 | tail -1 | grep -qi pong && { echo "model $m answers"; break; }; echo "model $m did not answer"; done
co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed; n=v130m-main; oc Warp $n main "$PS" || exit 1
for k in 20000 250000; do for i in $(seq 8); do $G/m w 640 300 3 -1 $k; st $n-$k-up-$i; $G/m w 640 300 3 1 $k; st $n-$k-dn-$i; done; done; quit Warp
echo "ALL DONE"
# END-OF-SCRIPT
