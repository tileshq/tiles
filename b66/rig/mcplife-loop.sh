#!/bin/bash
# mcplife-loop.sh <label> <sha> <n> <mode> [<patch file>]
# Builds tiles-cli's mcp_life test binary at <sha> (after `git apply <patch file>` if given) and runs
# ONE test <n> times, one after another, from crates/tiles-cli. Writes $G/b66/out/MCPLIFE-<label>/
# results.txt and run.log. Exit status is never a pass: read results.txt.
#   <mode> fg      each run in this script's foreground (as CI's runner and B64's legs.sh ran tests)
#          leg     each run launched as macleg.sh's run_step launches a step (bash 3.2 background
#                  subshell + perl setsid + exec): SIGINT and SIGQUIT arrive ignored
#          legdfl  as leg, but perl sets INT and QUIT back to the default before its exec
# Test env: MCPLIFE_EXE=<test binary> and MCPLIFE_WS=<checkout> skip the clone and build.
set -u
L=${1:?label}; SHA=${2:?sha}; N=${3:?count}; MODE=${4:?mode}; PATCH=${5:-}; G=${G:?set G to the real home}
T='no_tiles_mcp_outlives_its_agent_however_the_agent_ends'
O=$G/b66/out/MCPLIFE-$L; W=${MCPLIFE_WS:-$G/b66/ws/MCPLIFE-$L}; mkdir -p "$O"
R=$O/results.txt; : > "$R"; say(){ echo "$*" | tee -a "$R"; }
say "job MCPLIFE-$L sha $SHA mode $MODE patch ${PATCH:+$(basename "$PATCH")} host $(uname -m) translated=$(sysctl -n sysctl.proc_translated 2>/dev/null) bash $BASH_VERSION start $(date -u +%FT%TZ)"
if [ -z "${MCPLIFE_EXE:-}" ]; then
  rm -rf "$W"
  git clone -q https://github.com/tileshq/tiles.git "$W" && git -C "$W" fetch -q origin "$SHA" && git -C "$W" checkout -q "$SHA" || { say "VOID: checkout $SHA failed"; exit 0; }
  say "checked out $(git -C "$W" rev-parse HEAD)"
  if [ -n "$PATCH" ]; then git -C "$W" apply "$PATCH" || { say "VOID: patch did not apply"; exit 0; }; say "patched: $(git -C "$W" diff --stat | tail -1)"; fi
  cd "$W" || exit 0; export CARGO_TARGET_DIR=$G/b66/target-mcplife
  rustup toolchain install > "$O/toolchain.log" 2>&1
  cargo test -p tiles-cli --test mcp_life --locked --no-run --message-format=json > "$O/build.json" 2> "$O/build.log"
  say "build rc=$?"
  EXE=$(grep '"executable":"[^"]' "$O/build.json" | grep '/mcp_life-' | sed 's/.*"executable":"\([^"]*\)".*/\1/' | tail -1)
  rm -f "$O/build.json"
else
  EXE=$MCPLIFE_EXE
fi
[ -x "$EXE" ] || { say "VOID: no mcp_life test executable"; exit 0; }
cd "$W/crates/tiles-cli" || { say "VOID: no crates/tiles-cli"; exit 0; }
# What each run inherits: ps's mask of ignored signals (hex; SIGINT is 2, SIGQUIT 4).
probe() { ps -o ignored= -p $$ | tr -d ' '; }
say "this script's ignored mask: $(probe)"
run_one() {
  case $MODE in
    fg) sh -c 'ps -o ignored= -p $$' > "$O/mask.txt" 2>&1
        "$EXE" --exact "$T" --test-threads=1 ;;
    leg|legdfl)
        reset=; [ "$MODE" = legdfl ] && reset='$SIG{INT} = $SIG{QUIT} = "DEFAULT";'
        ( exec env -i PATH="$PATH" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" perl -e "$reset"'use POSIX (); defined(POSIX::setsid()) or die "setsid: $!\n"; exec { $ARGV[0] } @ARGV or die "cannot run $ARGV[0]: $!\n"' \
            sh -c 'ps -o ignored= -p $$ > "$1"; shift; exec "$@"' sh "$O/mask.txt" "$EXE" --exact "$T" --test-threads=1 ) < /dev/null > "$O/one.log" 2>&1 &
        wait $!; rc=$?; cat "$O/one.log"; return $rc ;;
    *) echo "unknown mode $MODE"; return 2 ;;
  esac
}
pass=0; fail=0; : > "$O/run.log"; : > "$O/masks.txt"
i=1
while [ $i -le "$N" ]; do
  echo "=== run $i" >> "$O/run.log"
  if run_one >> "$O/run.log" 2>&1; then pass=$((pass+1)); else fail=$((fail+1)); echo "=== run $i FAILED" >> "$O/run.log"; fi
  tr -d ' ' < "$O/mask.txt" >> "$O/masks.txt"
  i=$((i+1))
done
say "runs $N pass $pass fail $fail"
say "ignored masks the runs inherited (count mask): $(sort "$O/masks.txt" | uniq -c | tr -s ' \n' ' ')"
say "panic lines: $(grep -c 'panicked at' "$O/run.log")"
grep -h -A1 'panicked at' "$O/run.log" | grep -v '^--$' | grep -v 'panicked at' | sed 's/ still runs [0-9.]*s after/ still runs <t> after/; s/: [0-9]* [0-9]* .*//; s/process ([0-9]*)/process (<pid>)/' | sort | uniq -c | head -20 >> "$R"
grep -h -A1 'panicked at' "$O/run.log" | head -6 >> "$R"
say "end $(date -u +%FT%TZ)"
