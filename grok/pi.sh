#!/bin/bash
JOB=pi; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# PR 154 Pi 1.11.0 section 5 without a model (shell wiring), on grok/lib.sh
co pr154 2a8dcd4b31134b151ee0cc09051dd87b789a6446; T=$G/tiles-pr154
command -v npm || brew install node; npm install -g @earendil-works/pi-coding-agent@1.11.0; echo "pi install exit $?"
H=$(mktemp -d /tmp/pih.XXXX); printf '# my zshrc\nexport KEEP=1\n' >$H/.zshrc; cp $H/.zshrc $O/zshrc-before.txt
r(){ echo "-- $*"; env HOME=$H SHELL=/bin/zsh PATH=$G:$PATH "$@"; echo "exit $?"; }
ln -sf $T $G/tiles; r tiles setup --yes; cp $H/.zshrc $O/zshrc-after-setup.txt
for c in "pi --version" "pi list" "pi auth"; do k=$(echo $c|tr ' ' _); r zsh -i -c "$c" </dev/null >$O/wired-$k.txt 2>&1; echo "$c exit $?"; head -5 $O/wired-$k.txt; done
for c in "pi --version" "pi list"; do echo "-- plain $c"; $c 2>&1 | head -5; done
r tiles shell off; cp $H/.zshrc $O/zshrc-after-off.txt
cmp $O/zshrc-before.txt $O/zshrc-after-off.txt && echo "ZSHRC RESTORED BYTE FOR BYTE" || echo "ZSHRC DIFFERS"
echo "ALL DONE"
# END-OF-SCRIPT
