#!/bin/bash
# grok-mac engine: macOS-font renders of engine PR heads. Run from repo root.
set -u; R=$PWD; O=$R/grok-out/engine; mkdir -p $O; exec > >(tee -a $O/log.txt) 2>&1
sw_vers; uname -m; date -u; git fetch -q origin main
for p in 115:2c6d657b01b1504c693ed358e6b0d75131ae06aa 122:0fb21915c8200f76bb737a1567b1777892b2d45f 126:43e40f6d0a6c3b82c5045795d0838b18aa89edf8 157:5a1fc31871b74fd23b22557408aa0959986a1670 158:e5481f033b2e0396d3eb0186745b93b71f928d75 169:dcc87e8c36460b9cc92548c4f1f19c14e84c8ebd 170:81323c780370f9c087a30effab043f6796ed829f 173:4667ada1fa5f25f787fac52326e602c65b86db36; do
n=${p%%:*}; s=${p#*:}; d=$O/pr$n; mkdir -p $d
git fetch -q origin $s && git checkout -q --detach $s || { echo "pr$n checkout FAIL"; continue; }
echo "== pr$n at $(git rev-parse HEAD)"
cargo build --release -p tiles-cli --locked >$d/build.txt 2>&1; echo "pr$n build exit $?"
I=crates/tiles-engine/tests/intents
F=$(git diff --name-only --diff-filter=AM $(git merge-base origin/main HEAD) HEAD -- "$I/*.json")
[ -z "$F" ] && F="$I/bar.json $I/funnel.json $I/diverging-bar.json $I/small-multiples.json"
for f in $F; do k=$(echo ${f#$I/}|tr / _); k=${k%.json}
for t in dark light; do target/release/tiles render $f -o $d/$k-$t.png --theme $t; echo "pr$n render $k $t exit $?"; done; done
[ $n = 126 ] && { sips -g space -g profile $d/*-dark.png | head -8; cargo test -p tiles-engine --locked --test srgb >$d/srgb.txt 2>&1; echo "pr126 srgb test exit $?"; }
cargo test -p tiles-engine --locked --test golden >$d/golden.txt 2>&1; echo "pr$n golden exit $?"; grep -E "^test result|macOS" $d/golden.txt | head -4
done
echo "ALL DONE"
# END-OF-SCRIPT
