#!/bin/bash
export PATH="$HOME/.opencode/bin:$PATH"; command -v opencode || curl -fsSL https://opencode.ai/install | bash; export PATH="$HOME/.opencode/bin:$PATH"
command -v opencode || { echo "NO OPENCODE"; exit 2; }; opencode --version
JOB=ocprobe2; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# Does OpenCode itself answer with its free model from config and no key? (exit codes are opencode's own)
env | grep -ciE 'OPENCODE_API|API_KEY'; ls ~/.local/share/opencode/auth.json 2>&1
prep_oc || exit 1; cat ~/.config/opencode/opencode.json
cd $G/ws; for k in config m; do a=""; [ $k = m ] && a="-m $M"; opencode run $a "Reply with the word pong only" </dev/null >$O/run-$k.txt 2>&1 & p=$!; (sleep 180; kill $p 2>/dev/null) & w=$!; wait $p; e=$?; kill $w 2>/dev/null
echo "opencode run ($k) exit $e"; head -20 $O/run-$k.txt; grep -qi pong $O/run-$k.txt && echo "PONG ($k)" || fail "no pong ($k)"; done; cd $R
echo "ALL DONE"
# END-OF-SCRIPT
