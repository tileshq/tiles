#!/bin/bash
# loop.sh <label> <sha> <n>: build tiles-cli's lib test binary at <sha> and run ONE test <n> times,
# one after another, from crates/tiles-cli. Writes $G/b65/out/LOOP-<label>/results.txt and run.log.
# Exit status is never a pass: read results.txt.
set -u
L=${1:?label}; SHA=${2:?sha}; N=${3:?count}; G=${G:?set G to the real home}
T='motion::tests::a_slow_read_is_waited_for_no_longer_than_its_deadline_and_killed'
O=$G/b65/out/LOOP-$L; W=$G/b65/ws/LOOP-$L; mkdir -p "$O"; rm -rf "$W"
R=$O/results.txt; : > "$R"; say(){ echo "$*" | tee -a "$R"; }
say "job LOOP-$L sha $SHA host $(uname -m) translated=$(sysctl -n sysctl.proc_translated 2>/dev/null) start $(date -u +%FT%TZ)"
git clone -q https://github.com/tileshq/tiles.git "$W" && git -C "$W" fetch -q origin "$SHA" && git -C "$W" checkout -q "$SHA" || { say "VOID: checkout $SHA failed"; exit 0; }
say "checked out $(git -C "$W" rev-parse HEAD)"
cd "$W"; export CARGO_TARGET_DIR=$G/b65/target-loop-$L
rustup toolchain install > "$O/toolchain.log" 2>&1
say "rustc: $(rustc -vV | grep -E '^host')"
cargo test -p tiles-cli --lib --locked --no-run --message-format=json > "$O/build.json" 2> "$O/build.log"
say "build rc=$?"
EXE=$(grep '"executable":"[^"]' "$O/build.json" | grep '"kind":\["lib"\]' | sed 's/.*"executable":"\([^"]*\)".*/\1/' | tail -1)
[ -x "$EXE" ] || { say "VOID: no lib test executable"; exit 0; }
say "exe $(basename "$EXE") $(file -b "$EXE" | cut -c1-60)"
cd crates/tiles-cli
pass=0; fail=0; : > "$O/run.log"
i=1
while [ $i -le "$N" ]; do
  echo "=== run $i" >> "$O/run.log"
  if "$EXE" --exact "$T" --test-threads=1 >> "$O/run.log" 2>&1; then pass=$((pass+1)); else fail=$((fail+1)); echo "=== run $i FAILED" >> "$O/run.log"; fi
  i=$((i+1))
done
say "runs $N pass $pass fail $fail"
say "panic lines: $(grep -c 'panicked at' "$O/run.log")"
grep -h 'panicked at' "$O/run.log" | sed 's/^.*panicked at //' | sort | uniq -c | head -20 >> "$R"
grep -h -A2 'panicked at' "$O/run.log" | head -30 >> "$R"
say "end $(date -u +%FT%TZ)"
