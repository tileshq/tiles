#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
JOB=L36b; export LIB_SHA=7344fb61bc27b5136d2f7191e019025d49b2aeec; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit 7344fb61bc27b5136d2f7191e019025d49b2aeec" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
unset TMUX TMUX_PANE STY; opencode --version; need git cargo opencode osascript screencapture
appready Ghostty ghostty
PS="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then stop."
# PR 36 rebased head 88a12195 at 1x in Ghostty drew no card in L36 although the model said it charted: two tries, with evidence of the tool call and of Tiles' work
co pr36 88a12195bc277d3acc9fbbb47a14f823a55633e3; CD=$HOME/Library/Caches/tiles/cards; DB=$HOME/.local/share/opencode/opencode.db
ev(){ echo "== evidence $1"; ls -la $CD 2>&1 | tail -5; sqlite3 $DB .tables 2>&1 | tr -s ' \n' ' '; echo; strings $DB | grep -oE '"(tool|name)":"[a-zA-Z0-9_.:-]*(chart|tiles)[a-zA-Z0-9_.:-]*"' | sort | uniq -c; strings $DB | grep -oE '"(state|status)":"(error|completed|running)"' | sort | uniq -c; strings $DB | grep -iE 'tiles.{0,80}(error|fail|refus)' | tail -5 | cut -c1-300; ls $O | grep -i mcp; }
for t in 1 2; do T=L36b-pr36-$t; ev before-$t; oc ghostty $T pr36 "$PS" || { quit Ghostty; continue; }
  cardwait $T 150 && { sleep 1; st $T-cardtime; }; sleep 10; st $T-end; ev after-$t; cat $O/$T-trace.txt | head -20; quit Ghostty; done
echo "ALL DONE"
# END-OF-SCRIPT
