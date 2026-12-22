#!/bin/bash
JOB=rerun114; for i in $(seq 60); do L=$(git ls-remote origin 'refs/heads/*grok-mac-lib*' | head -1 | cut -f2); [ -n "$L" ] && break; sleep 30; done
git fetch -q origin "$L" && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; shasum -a 256 /tmp/gk-lib.sh; . /tmp/gk-lib.sh
# PR 114 test_install.sh again with NO_COLOR unset (main's #146 drops it for the pty case; 114's base predates #146)
echo "NO_COLOR in env: ${NO_COLOR-unset}"; env | grep -E '^(NO_COLOR|TERM|CLICOLOR)=' 
git fetch -q origin a88b3ed5530e1bbe955f667ad3ee6a048e7370ed && git checkout -q --detach a88b3ed5530e1bbe955f667ad3ee6a048e7370ed; echo "at $(git rev-parse HEAD)"
cargo build --release -p tiles-cli --locked >$O/build.txt 2>&1; echo "build exit $?"
env -u NO_COLOR bash scripts/test_install.sh >$O/test_install-nocolor-unset.txt 2>&1; echo "test_install NO_COLOR unset exit $?"; tail -3 $O/test_install-nocolor-unset.txt
NO_COLOR=1 bash scripts/test_install.sh >$O/test_install-nocolor-1.txt 2>&1; echo "test_install NO_COLOR=1 exit $?"; tail -3 $O/test_install-nocolor-1.txt
echo "ALL DONE"
# END-OF-SCRIPT
