#!/bin/bash
# legs.sh <job> <sha>: the macOS CI leg "lint and test (macOS)" for one commit, on a native arm64 Mac.
# Writes $G/b64/out/<job>/results.txt and per-step logs. Exit status is never a pass: read results.txt.
set -u
JOB=${1:?job}; SHA=${2:?sha}; G=${G:?set G to the real home}
O=$G/b64/out/$JOB; W=$G/b64/ws/$JOB; mkdir -p "$O"; rm -rf "$W"
R=$O/results.txt; : > "$R"
say(){ echo "$*" | tee -a "$R"; }
say "job $JOB sha $SHA host $(uname -m) $(sw_vers -productVersion 2>/dev/null) start $(date -u +%FT%TZ)"
git clone -q https://github.com/tileshq/tiles.git "$W" && git -C "$W" fetch -q origin "$SHA" && git -C "$W" checkout -q "$SHA" || { say "VOID: checkout $SHA failed"; exit 0; }
say "checked out $(git -C "$W" rev-parse HEAD)"
cd "$W"
export CARGO_TARGET_DIR=$G/b64/target   # shared by all jobs, one after another
step(){ n=$1; shift; s=$(date +%s); "$@" > "$O/$n.log" 2>&1; rc=$?; say "STEP $n rc=$rc secs=$(( $(date +%s)-s )) tail: $(tail -n 3 "$O/$n.log" | tr '\n' ' ' | cut -c1-300)"; }
step toolchain rustup toolchain install
step clippy cargo clippy --workspace --all-targets --locked -- -D warnings
step tests cargo test --workspace --locked --no-fail-fast
step installer sh scripts/test_install.sh
step package sh scripts/test_package.sh
grep -h -E "^test result:" "$O/tests.log" | awk '{p+=$4; f+=$6} END {print "test totals: passed " p ", failed " f}' | tee -a "$R"
grep -h -E "^test .* FAILED$|^failures:" "$O/tests.log" | head -40 >> "$R"
say "end $(date -u +%FT%TZ)"
