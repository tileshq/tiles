#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
true
JOB=r154; export LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a; git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
unset TMUX TMUX_PANE STY; opencode --version
nb(){ osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 2; osascript -e 'tell application "System Events" to key code 36'; sleep 4; }
# PR 154: the wired zsh really loads Tiles' pi wrapper, and pi passes through it
need git cargo npm zsh; co pr154 2a8dcd4b31134b151ee0cc09051dd87b789a6446; command -v pi || npm install -g @earendil-works/pi-coding-agent@1.11.0
H=$(mktemp -d /tmp/pih.XXXX); printf '# my zshrc\n' >$H/.zshrc; ln -sf $G/tiles-pr154 $G/tiles
r(){ echo "-- $*"; env HOME=$H SHELL=/bin/zsh PATH=$G:$PATH "$@"; echo "exit $?"; }
r tiles setup --yes; r zsh -i -c 'whence -v pi; type pi; functions pi | head -5' </dev/null
for c in "pi --version" "pi list"; do r zsh -i -c "$c" </dev/null; done; r tiles shell off; r zsh -i -c 'whence -v pi' </dev/null
echo "ALL DONE"
# END-OF-SCRIPT
