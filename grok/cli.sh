#!/bin/bash
# grok-mac cli: headless Mac rows of PRs 114 100 171 154 108. Run from repo root.
set -u; R=$PWD; O=$R/grok-out/cli; mkdir -p $O; exec > >(tee -a $O/log.txt) 2>&1
sw_vers; uname -m; date -u; export TILES_UPDATE_CHECK=off
co(){ git fetch -q origin $2 && git checkout -q --detach $2 && echo "== pr$1 at $(git rev-parse HEAD)" && cargo build --release -p tiles-cli --locked >$O/build-$1.txt 2>&1; echo "pr$1 build exit $?"; T=$R/target/release/tiles; }
r(){ echo "-- $*"; "$@"; echo "exit $?"; }
co 114 a88b3ed5530e1bbe955f667ad3ee6a048e7370ed
r $T --version; r bash scripts/test_install.sh; r bash scripts/test_package.sh
co 100 5b766933047700d9ecf13bc6db9d18cc4c900dd0
r brew install tileshq/tap/tiles; r tiles --version; r tiles check
C=$(ls -d $(brew --prefix)/Cellar/tiles/*/bin/tiles|head -1); echo "cellar $C"
chmod u+w "$C"; cp $T "$C"; r tiles update --check; r tiles update; r sh -c 'tiles doctor | grep -iE "update|brew|available"'
co 171 fb79feedbbab1980f38b0c58b31dcbd1f75ae8a6
cargo test -p tiles-cli --locked --no-run >$O/171-build.txt 2>&1; P=0; F=0
for i in $(seq 100); do cargo test -q -p tiles-cli --locked precut_ >$O/171-run.txt 2>&1 && P=$((P+1)) || { F=$((F+1)); cp $O/171-run.txt $O/171-fail-$i.txt; }; done; echo "pr171 precut_ repeats pass $P fail $F"
co 154 2a8dcd4b31134b151ee0cc09051dd87b789a6446
command -v npm || r brew install node; r npm install -g @earendil-works/pi-coding-agent@1.11.0
r pi --version; r sh -c "$T doctor | grep -i pi"; r sh -c "$T check --tag v0.0.0 | grep -i 'pi '"; r sh -c "$T run --dry-run pi 2>&1 | head -20"
co 108 f77dc5b71d8ba94340500ae91976cb4eb33ab32a
for e in push schedule; do GITHUB_ACTIONS=true GITHUB_EVENT_NAME=$e GITHUB_STEP_SUMMARY=$O/108-summary-$e.md cargo test -p tiles-engine --locked --test golden worst_cases_beyond_inter_match_their_macos_baselines >$O/108-$e.txt 2>&1; echo "pr108 $e exit $?"; done
echo "ALL DONE"
# END-OF-SCRIPT
