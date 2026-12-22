#!/bin/bash
# What env and tty does the tiles MCP server see under tiles run opencode, in Ghostty and Warp (TMUX unset), main? One card each.
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty
JOB=warproute2; git fetch -q origin 0912f0a84e6d1cfbc1dce3b25ebb6cd1a0a21ddb && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; need opencode osascript screencapture git cargo lsof; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed; prep_oc
for a in ghostty Warp; do t=wr2-$a; win $a $t "env | grep -E '^(TERM|TERM_PROGRAM|TMUX|WARP_IS)' ; tty; $G/tiles-main doctor 2>&1 | grep -E '^terminal|answers'; $G/tiles-main run opencode"
sleep 30; nb; ty "$P1"; sleep 100; nb; st $t-card
for p in $(ps -axww -o pid=,command= | grep -E 'tiles-main (mcp|run)|opencode' | grep -v grep | cut -c1-6); do echo "### pid $p: $(ps -o command= -ww -p $p | cut -c1-300)"; ps -E -ww -o command= -p $p | tr ' ' '\n' | grep -E '^(TERM|TERM_PROGRAM|TMUX|WARP_IS_LOCAL|TILES_[A-Z_]+)=' | cut -c1-200; lsof -p $p 2>/dev/null | grep -E '/dev/tty|trace' | head -4; done >$O/$t-procs.txt 2>&1
cat $O/$t-trace.txt 2>/dev/null | head -5; find /tmp $HOME/Library/Caches/tiles -name '*trace*' -newer $O/.jobstart 2>/dev/null | head; quit $a; done
echo "ALL DONE"
# END-OF-SCRIPT
