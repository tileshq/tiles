#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
true
JOB=r171; export LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 171: 100 repeats of the precut_ tests at the moved head
need git cargo; git fetch -q origin cd8f5caf9a7c6bd3fdb938e460cfade0bf65d0a2 && git checkout -q --detach cd8f5caf9a7c6bd3fdb938e460cfade0bf65d0a2; echo "at $(git rev-parse HEAD)"
cargo test -p tiles-cli --locked --no-run >$O/build.txt 2>&1; echo "test build exit $?"; P=0; F=0
for i in $(seq 100); do cargo test -q -p tiles-cli --locked precut_ >$O/run.txt 2>&1 && P=$((P+1)) || { F=$((F+1)); cp $O/run.txt $O/fail-$i.txt; }; done
grep "test result" $O/run.txt; echo "precut_ repeats pass $P fail $F"; [ $F = 0 ] || fail "precut_ failed $F of 100"
echo "ALL DONE"
# END-OF-SCRIPT
