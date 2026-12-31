#!/bin/bash
# shellcheck disable=SC2016 # perl and awk programs, and the literal "${{", are single-quoted on purpose
# macleg.sh: a batch of tileshq/tiles macOS CI legs on one Apple-silicon Mac, one job after another.
#
#   bash macleg.sh <job> [<job> ...]     each job is two words (below)
#   bash macleg.sh -f <jobs file>        the same two words per line; blank lines and # comments skipped
#
#   <pr> <sha>    CI's "lint and test (macOS)" leg at a pull request's head. <sha> must be the
#                 head GitHub serves for refs/pull/<pr>/head when the job starts, or the job is VOID.
#   main <sha>    the same leg at a commit of main.
#   build <sha>   a native release build of tiles at <sha>: file, lipo and --version.
#
# The leg's steps are read from .github/workflows/ci.yml at <sha>, job "lint and test (macOS)".
# Only steps this script knows are run, each as CI runs it but `cargo test` gets --no-fail-fast;
# a step it does not know makes the job VOID. Steps that cannot run here are named in results.txt.
#
# Output, under ${MACLEG_HOME:-$HOME/macleg}/out/<batch>/ (batch: $MACLEG_BATCH or a UTC stamp):
#   <job>/results.txt   machine facts, per-step rc, time and tail, test totals, failing tests;
#                       its last line is the job's one verdict line:
#                         MACLEG <pr|main|build> <sha> <arch> PASS|FAIL|VOID
#   <job>/<step>.log    each step's whole output (stays on this Mac)
#   summary.txt         the machine facts and one MACLEG line per job, in order
# <job> is P<pr>-<sha12>, MAIN-<sha12> or BUILD-<sha12>.
#
# Apple silicon only: on x86_64, or under Rosetta (sysctl.proc_translated=1), every job is VOID.
# It uses no secret, signs nothing, opens no window and runs no GUI step; each step runs with
# stdin from /dev/null, a scratch HOME and a clean environment, in a session of its own (no
# terminal), and only the process groups it started are ever stopped, by their id.
# Written for macOS's /bin/bash 3.2.
set -u
set -f   # no file name globbing anywhere: job words and file lists are split on spaces only

VERSION=2
URL=https://github.com/tileshq/tiles.git
JOB_NAME='lint and test (macOS)'
ESC=$(printf '\033')
TAB=$(printf '\t')
TILDE='~'

usage() {
  echo "usage: macleg.sh <pr> <sha> [main <sha>] [build <sha>] ...   or   macleg.sh -f <jobs file>" >&2
  exit 2
}

# ---------------------------------------------------------------- the jobs
words=()
if [ "${1:-}" = -f ]; then
  [ $# -eq 2 ] && [ -r "$2" ] || usage
  while IFS= read -r line || [ -n "$line" ]; do
    line=${line%%#*}
    # shellcheck disable=SC2086 # split on spaces on purpose (set -f: no globbing)
    for w in $line; do words+=("$w"); done
  done < "$2"
else
  words=("$@")
fi
[ ${#words[@]} -gt 0 ] && [ $((${#words[@]} % 2)) -eq 0 ] || usage
KIND=(); NUM=(); SHAS=(); NAMES=()
i=0
while [ $i -lt ${#words[@]} ]; do
  a=${words[$i]}; s=${words[$((i + 1))]}; i=$((i + 2))
  case $s in (*[!0-9a-f]*|'') echo "not a full lowercase sha: $s" >&2; usage;; esac
  [ ${#s} -eq 40 ] || { echo "not a full 40-character sha: $s" >&2; usage; }
  s12=$(printf '%s' "$s" | cut -c1-12)
  case $a in
    main) KIND+=(main); NUM+=(main); NAMES+=("MAIN-$s12");;
    build) KIND+=(build); NUM+=(build); NAMES+=("BUILD-$s12");;
    *[!0-9]*|''|0*) echo "not a pull request number, main or build: $a" >&2; usage;;
    *) KIND+=(pr); NUM+=("$a"); NAMES+=("P$a-$s12");;
  esac
  SHAS+=("$s")
done
NJOBS=${#KIND[@]}

# ---------------------------------------------------------------- folders and the lock
REAL_HOME=${HOME:-}
TOP=${MACLEG_HOME:-$REAL_HOME/macleg}
case $TOP in (/?*) ;; (*) echo "MACLEG_HOME must be an absolute folder, not /" >&2; exit 2;; esac
TOP=${TOP%/}
BATCH=${MACLEG_BATCH:-b$(date -u +%Y%m%dT%H%M%SZ)}
case $BATCH in (*[!A-Za-z0-9._-]*|''|.*) echo "MACLEG_BATCH: letters, digits, . _ - only" >&2; exit 2;; esac
mkdir -p "$TOP/out" || exit 2
LOCK=$TOP/lock
if ! mkdir "$LOCK" 2>/dev/null; then
  other=$(cat "$LOCK/pid" 2>/dev/null)
  if [ -n "$other" ] && kill -0 "$other" 2>/dev/null; then
    echo "another macleg.sh (pid $other) is running; nothing was started" >&2; exit 3
  fi
  rm -rf "$LOCK"; mkdir "$LOCK" || exit 3
fi
echo $$ > "$LOCK/pid"
BO=$TOP/out/$BATCH
[ ! -e "$BO" ] || { rmdir "$LOCK" 2>/dev/null; rm -rf "$LOCK"; echo "$BO already exists; set MACLEG_BATCH to a new name" >&2; exit 2; }
mkdir -p "$BO"
SUMMARY=$BO/summary.txt; : > "$SUMMARY"
WSROOT=$TOP/ws
FAKE_HOME=$TOP/home
TARGET=$TOP/target
TARGET_BUILD=$TOP/target-build
MIN_FREE_GB=${MACLEG_MIN_FREE_GB:-20}

# ---------------------------------------------------------------- machine facts
OS_S=$(uname -s 2>/dev/null)
ARCH=$(uname -m 2>/dev/null); [ -n "$ARCH" ] || ARCH=unknown
TRANS=$(sysctl -n sysctl.proc_translated 2>/dev/null) || TRANS=
[ -n "$TRANS" ] || TRANS=n/a
NCPU=$(sysctl -n hw.ncpu 2>/dev/null) || NCPU='?'
MEMB=$(sysctl -n hw.memsize 2>/dev/null) || MEMB=0
case $MEMB in (''|*[!0-9]*) MEMB=0;; esac
MODEL=$(sysctl -n hw.model 2>/dev/null) || MODEL='?'
OSV="$(sw_vers -productName 2>/dev/null) $(sw_vers -productVersion 2>/dev/null) ($(sw_vers -buildVersion 2>/dev/null))"
HOST_NAME=$(hostname 2>/dev/null)
HOST_SHORT=${HOST_NAME%%.*}
HOST_HASH=$(printf '%s' "$HOST_NAME" | shasum -a 256 | cut -c1-12)
MACHINE=${MACLEG_MACHINE:-mac-$HOST_HASH}
case $MACHINE in (*[!A-Za-z0-9._-]*|'') echo "MACLEG_MACHINE: letters, digits, . _ - only" >&2; exit 2;; esac
[ ${#MACHINE} -le 40 ] || { echo "MACLEG_MACHINE: at most 40 characters" >&2; exit 2; }
USER_NAME=${USER:-$(id -un 2>/dev/null)}
PERL=$(command -v perl 2>/dev/null)
CARGO_HOME_R=${CARGO_HOME:-$REAL_HOME/.cargo}
RUSTUP_HOME_R=${RUSTUP_HOME:-$REAL_HOME/.rustup}
RUSTUP_BIN=$(command -v rustup 2>/dev/null)
[ -n "$RUSTUP_BIN" ] || { [ -x "$CARGO_HOME_R/bin/rustup" ] && RUSTUP_BIN=$CARGO_HOME_R/bin/rustup; }
BIN_DIR=${RUSTUP_BIN%/*}
SPATH="$BIN_DIR:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
BREW=$(PATH=$SPATH command -v brew 2>/dev/null)

# The environment every step starts from: nothing of the caller's terminal, multiplexer or
# shell, a scratch HOME (macOS keeps the default keychain and its search list under HOME),
# the real TMPDIR (macOS's /var -> /private/var, as on CI), the real rustup and cargo homes.
BASE_ENV=(
  "HOME=$FAKE_HOME" "PATH=$SPATH" "USER=$USER_NAME" "LOGNAME=$USER_NAME" "SHELL=/bin/bash"
  "TMPDIR=${TMPDIR:-/tmp}" "LANG=en_US.UTF-8" "RUSTUP_HOME=$RUSTUP_HOME_R" "CARGO_HOME=$CARGO_HOME_R"
  "GIT_TERMINAL_PROMPT=0"
)

# ---------------------------------------------------------------- output helpers
R=/dev/null; JO=; CUR=; DOG=; JOBI=-1
say() { printf '%s\n' "$*"; printf '%s\n' "$*" >> "$R"; }
# One line of text with no colour codes and no home, user or host name in it.
clean_line() {
  local t
  t=$(sed "s/$ESC\[[0-9;?]*[A-Za-z]//g" | tr '\r\n\t' '   ' | cut -c1-"${1:-400}")
  t=${t//"$TOP"/<macleg>}
  [ -z "$REAL_HOME" ] || t=${t//"$REAL_HOME"/$TILDE}
  [ ${#USER_NAME} -lt 3 ] || t=${t//"$USER_NAME"/<user>}
  [ ${#HOST_SHORT} -lt 3 ] || t=${t//"$HOST_SHORT"/<host>}
  printf '%s' "$t"
}
facts() {
  say "macleg: version $VERSION, batch $BATCH"
  say "machine: $MACHINE"
  say "host-hash: $HOST_HASH"
  say "arch: $ARCH"
  say "rosetta: sysctl.proc_translated=$TRANS"
  say "model: $MODEL"
  say "os: $OSV"
  say "ncpu: $NCPU"
  say "memory-gb: $((MEMB / 1073741824))"
  if [ -n "$PERL" ]; then say "perl: yes"; else say "perl: no (steps share the session of this shell and have no time limit)"; fi
  if [ -n "$BREW" ]; then say "homebrew: yes"; else say "homebrew: no"; fi
}

# ---------------------------------------------------------------- stopping
stop_step() {
  [ -z "$DOG" ] || { kill "$DOG" 2>/dev/null; wait "$DOG" 2>/dev/null; DOG=; }
  if [ -n "$CUR" ]; then
    if [ -n "$PERL" ]; then kill -TERM -- "-$CUR" 2>/dev/null; else kill -TERM "$CUR" 2>/dev/null; fi
    wait "$CUR" 2>/dev/null; CUR=
  fi
}
finish() { stop_step; rm -rf "$LOCK"; }
on_signal() {
  trap '' INT TERM HUP
  stop_step
  local k=$((JOBI + 1))
  if [ "$JOBI" -ge 0 ]; then
    say "void: stopped by a signal"
    verdict VOID
  fi
  while [ $k -lt "$NJOBS" ]; do
    printf 'MACLEG %s %s %s VOID\n' "${NUM[$k]}" "${SHAS[$k]}" "$ARCH" >> "$SUMMARY"; k=$((k + 1))
  done
  printf 'batch: stopped by a signal\n' >> "$SUMMARY"
  rm -rf "$WSROOT" "$FAKE_HOME"
  finish; exit 130
}
trap on_signal INT TERM HUP
trap finish EXIT

# ---------------------------------------------------------------- running one step
# run_step <name> <limit seconds> <cmd...>, in the folder $WS, with STEP_ENV. Sets RC, SECS, TIMED_OUT.
run_step() {
  local n=$1 lim=$2 s mark
  shift 2
  LOG=$JO/$n.log; mark=$JO/.$n.timeout; rm -f "$mark"; s=$(date +%s); TIMED_OUT=0
    # A background job of a non-interactive bash 3.2 (macOS /bin/bash) starts with SIGINT and SIGQUIT ignored, and an exec keeps them ignored; reset both so tests that send INT to a shell stand-in see the default (tiles-fnd-mcp-life-sigint-macos report, 31 Dec).
  if [ -n "$PERL" ]; then
    ( cd "$WS" && exec env -i "${STEP_ENV[@]}" "$PERL" -e \
      '$SIG{INT} = $SIG{QUIT} = "DEFAULT"; use POSIX (); defined(POSIX::setsid()) or die "setsid: $!\n"; exec { $ARGV[0] } @ARGV or die "cannot run $ARGV[0]: $!\n"' \
      "$@" ) < /dev/null > "$LOG" 2>&1 &
    CUR=$!
    "$PERL" -e '($p, $l, $m) = @ARGV; sleep $l; kill(0, $p) or exit 0;
      if (open(my $f, ">", $m)) { close $f } kill("TERM", -$p); sleep 15; kill("KILL", -$p);' \
      "$CUR" "$lim" "$mark" < /dev/null > /dev/null 2>&1 &
    DOG=$!
  else
    ( cd "$WS" && exec env -i "${STEP_ENV[@]}" "$@" ) < /dev/null > "$LOG" 2>&1 &
    CUR=$!
  fi
  wait "$CUR"; RC=$?
  [ -z "$DOG" ] || { kill "$DOG" 2>/dev/null; wait "$DOG" 2>/dev/null; DOG=; }
  # Anything still in the step's own process group, which this script made, is stopped.
  [ -z "$PERL" ] || kill -TERM -- "-$CUR" 2>/dev/null
  CUR=
  [ ! -e "$mark" ] || { TIMED_OUT=1; rm -f "$mark"; }
  SECS=$(( $(date +%s) - s ))
  say "STEP $n rc=$RC secs=$SECS$([ $TIMED_OUT = 1 ] && printf ' TIMEOUT after %ss' "$lim") tail: $(tail -n 3 "$LOG" | clean_line 300)"
}
limit() { # the time limit of a step, in seconds: MACLEG_LIMIT_<STEP> or the default
  local v="MACLEG_LIMIT_$1"
  v=${!v:-$2}
  case $v in (''|*[!0-9]*) v=$2;; esac
  printf '%s' "$v"
}

# ---------------------------------------------------------------- reading ci.yml
# Prints the workflow's steps as tab-separated records:
#   N job name | W - key value | J job key value | S job step key value | R job step line | E job step key value
CI_AWK='
function lead(s) { match(s, /^ */); return RLENGTH }
function key(s) { sub(/:.*/, "", s); return s }
function val(s,   v) {
  v = s; sub(/^[^:]*:[ ]*/, "", v)
  if (substr(v, 1, 1) == "\"") { v = substr(v, 2); sub(/".*$/, "", v); return v }
  if (substr(v, 1, 1) == sq) { v = substr(v, 2); sub(sq ".*$", "", v); return v }
  sub(/[ ]+#.*$/, "", v); sub(/[ ]+$/, "", v); return v
}
{ line = $0; sub(/\r$/, "", line) }
line ~ /^[ ]*$/ { next }
{ i = lead(line); t = substr(line, i + 1) }
t ~ /^#/ && !(sub_ == "run" && i > 8) { next }
i == 0 { top = t; mode = ""; sub_ = ""; if (t == "env:") mode = "wenv"; next }
mode == "wenv" { if (i == 2) print "W\t-\t" key(t) "\t" val(t); next }
top != "jobs:" { next }
i == 2 { job = key(t); mode = ""; sub_ = ""; step = 0; next }
i == 4 { sub_ = ""; mode = ""
         if (key(t) == "name") print "N\t" job "\t" val(t)
         else if (t == "env:") mode = "jenv"
         else if (t == "steps:") mode = "steps"
         next }
mode == "jenv" { if (i == 6) print "J\t" job "\t" key(t) "\t" val(t); next }
mode != "steps" { next }
i == 6 && substr(t, 1, 2) == "- " { step++; sub_ = ""; t = substr(t, 3); i = 8 }
i == 8 { sub_ = ""; k = key(t)
         if (k == "run" && val(t) ~ /^[|>]/) { sub_ = "run"; print "S\t" job "\t" step "\trun\t|"; next }
         if (k == "env" && val(t) == "") { sub_ = "env"; print "S\t" job "\t" step "\tenv\t"; next }
         if (k == "with" && val(t) == "") { sub_ = "with"; print "S\t" job "\t" step "\twith\t"; next }
         print "S\t" job "\t" step "\t" k "\t" val(t); next }
i > 8 && sub_ == "run" { print "R\t" job "\t" step "\t" t; next }
i == 10 && sub_ == "env" { print "E\t" job "\t" step "\t" key(t) "\t" val(t); next }
'

# plan_leg <ci.yml>: reads the leg's steps into PLAN (step names to run, in order) and NOTRUN
# (lines naming what CI runs and this script does not). Returns 1, with VOID_WHY, when a step
# or setting is not one it knows.
plan_leg() {
  local yml=$1 rec jobkey idx k v n uses run1 nrun extra key stepname kind e
  rec=$(awk -v sq="'" "$CI_AWK" "$yml") || { VOID_WHY="cannot read ci.yml"; return 1; }
  jobkey=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$JOB_NAME" '$1 == "N" && $3 == j { print $2; exit }')
  [ -n "$jobkey" ] || { VOID_WHY="ci.yml has no job named '$JOB_NAME'"; return 1; }
  PLAN=(); NOTRUN=(); WENV=(); ENV_BY_STEP=()
  while IFS="$TAB" read -r k v n; do
    case $k in (W|J) ;; (*) continue;; esac
    case $v in (*'${{'*) VOID_WHY="ci.yml sets $n from an expression"; return 1;; esac
    case $n in (''|*[!A-Za-z0-9_]*) VOID_WHY="ci.yml env key '$n' is not a plain name"; return 1;; esac
    WENV+=("$n=$v")
  done <<EOF
$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" '$1 == "W" || ($1 == "J" && $2 == j) { print $1 "\t" $4 "\t" $3 }')
EOF
  idx=1
  while :; do
    stepname=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "S" && $2 == j && $3 == s && $4 == "name" { print $5; exit }')
    uses=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "S" && $2 == j && $3 == s && $4 == "uses" { print $5; exit }')
    run1=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "S" && $2 == j && $3 == s && $4 == "run" && $5 != "|" { print $5; exit } $1 == "R" && $2 == j && $3 == s { print $4; exit }')
    nrun=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "R" && $2 == j && $3 == s { c++ } END { print c + 0 }')
    extra=$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "S" && $2 == j && $3 == s && $4 !~ /^(name|uses|run|env|with|timeout-minutes|shell)$/ { printf "%s ", $4 ": " $5 }')
    [ -n "$stepname$uses$run1" ] || break
    kind=
    if [ -n "$uses" ]; then
      case $uses in
        actions/checkout@*) NOTRUN+=("checkout: the clone at the exact sha does it");;
        Swatinem/rust-cache@*) NOTRUN+=("rust-cache: no cache; the batch's jobs share one target folder, one after another");;
        actions/upload-artifact@*) NOTRUN+=("upload-artifact ($stepname): a failed comparison's images stay in the target folder on this Mac");;
        *) VOID_WHY="ci.yml step '$stepname' uses an action this script does not know: $uses"; return 1;;
      esac
      idx=$((idx + 1)); continue
    fi
    case $run1 in
      'rustup toolchain install') kind=toolchain;;
      'cargo clippy --workspace --all-targets --locked -- -D warnings') kind=clippy;;
      'cargo test --workspace --locked') kind=tests;;
      'sh scripts/test_install.sh') kind=installer;;
      'sh scripts/test_package.sh') kind=package;;
      'cargo test --workspace --locked --test open -- --ignored'*)
        NOTRUN+=("window ($stepname): opens a real tiles open window under osascript and presses its button; no GUI step runs here")
        idx=$((idx + 1)); continue;;
      'cargo test --workspace --locked --test keychain -- --ignored'*)
        NOTRUN+=("keychain ($stepname): makes and locks a throwaway keychain through security(1); CI runs it only on a runner that is thrown away after")
        idx=$((idx + 1)); continue;;
      *) VOID_WHY="ci.yml step '$stepname' runs something this script does not know: $run1"; return 1;;
    esac
    [ "$nrun" -le 1 ] || { VOID_WHY="ci.yml step '$stepname' runs more than one line"; return 1; }
    [ -z "$extra" ] || { VOID_WHY="ci.yml step '$stepname' has settings this script does not know: $extra"; return 1; }
    e=
    while IFS="$TAB" read -r key v; do
      [ -n "$key" ] || continue
      case $v in (*'${{'*) VOID_WHY="ci.yml step '$stepname' sets $key from an expression"; return 1;; esac
      case $key in (*[!A-Za-z0-9_]*) VOID_WHY="ci.yml step '$stepname' env key '$key' is not a plain name"; return 1;; esac
      e="$e$key=$v$TAB"
    done <<EOF
$(printf '%s\n' "$rec" | awk -F "$TAB" -v j="$jobkey" -v s=$idx '$1 == "E" && $2 == j && $3 == s { print $4 "\t" $5 }')
EOF
    PLAN+=("$kind"); ENV_BY_STEP+=("$e")
    idx=$((idx + 1))
  done
  [ ${#PLAN[@]} -gt 0 ] || { VOID_WHY="ci.yml job '$JOB_NAME' has no step this script runs"; return 1; }
  return 0
}

# ---------------------------------------------------------------- verdicts
verdict() {
  say "end: $(date -u +%FT%TZ)"
  say "MACLEG ${NUM[$JOBI]} ${SHAS[$JOBI]} $ARCH $1"
  printf 'MACLEG %s %s %s %s\n' "${NUM[$JOBI]}" "${SHAS[$JOBI]}" "$ARCH" "$1" >> "$SUMMARY"
  case $1 in (PASS) NPASS=$((NPASS + 1));; (FAIL) NFAIL=$((NFAIL + 1));; (*) NVOID=$((NVOID + 1));; esac
  JOBI=-1
}
void_now() { say "void: $*"; verdict VOID; }

# ---------------------------------------------------------------- one job
# The files a step not run here tests: a pull request that changes one is VOID, not PASS.
covers() {
  case $1:$2 in
    window:crates/tiles-cli/src/window*|window:crates/tiles-cli/src/companion*|window:crates/tiles-cli/tests/open.rs) return 0;;
    keychain:crates/tiles-cli/tests/keychain.rs|keychain:crates/tiles-omni/src/secret.rs|keychain:crates/tiles-cli/src/login.rs|keychain:crates/tiles-cli/src/login/*) return 0;;
    pour:scripts/bump-formula.py|pour:fixtures/homebrew/*|pour:scripts/bottle-macos.sh|pour:scripts/test_package.sh) return 0;;
    package:scripts/test_package.sh|package:scripts/package-macos.sh|package:scripts/bottle-macos.sh|package:scripts/homebrew-bottle-tag.sh|package:scripts/macos-pkg/*) return 0;;
  esac
  return 1
}

clone_at() { # clone_at <sha> <kind> <pr>: a fresh clone in $WS checked out at <sha>; 1 on failure (VOID_WHY)
  local sha=$1 kind=$2 pr=$3 got
  rm -rf "$WS"
  GIT_TERMINAL_PROMPT=0 git -c credential.helper= clone -q --filter=blob:none --no-checkout "$URL" "$WS" > "$JO/clone.log" 2>&1 \
    || { VOID_WHY="clone failed: $(tail -n 2 "$JO/clone.log" | clean_line 200)"; return 1; }
  case $kind in
    pr) GIT_TERMINAL_PROMPT=0 git -C "$WS" -c credential.helper= fetch -q origin "refs/pull/$pr/head" >> "$JO/clone.log" 2>&1 \
          || { VOID_WHY="fetch of refs/pull/$pr/head failed"; return 1; }
        got=$(git -C "$WS" rev-parse FETCH_HEAD)
        [ "$got" = "$sha" ] || { VOID_WHY="PR $pr head moved to $got while cloning"; return 1; };;
    main) git -C "$WS" merge-base --is-ancestor "$sha" origin/main 2>/dev/null \
          || { VOID_WHY="$sha is not a commit of main"; return 1; };;
    build) git -C "$WS" cat-file -e "$sha^{commit}" 2>/dev/null \
          || GIT_TERMINAL_PROMPT=0 git -C "$WS" -c credential.helper= fetch -q origin "$sha" >> "$JO/clone.log" 2>&1 \
          || { VOID_WHY="fetch of $sha failed"; return 1; };;
  esac
  git -C "$WS" -c advice.detachedHead=false checkout -q "$sha" >> "$JO/clone.log" 2>&1 \
    || { VOID_WHY="checkout of $sha failed"; return 1; }
  got=$(git -C "$WS" rev-parse HEAD)
  [ "$got" = "$sha" ] || { VOID_WHY="checked out $got, not $sha"; return 1; }
  say "checked-out: $got"
  return 0
}

pr_head() { # the sha GitHub serves for refs/pull/<pr>/head now, or nothing
  GIT_TERMINAL_PROMPT=0 git -c credential.helper= ls-remote "$URL" "refs/pull/$1/head" 2>/dev/null | awk 'NR == 1 { print $1 }'
}

tests_summary() { # reads the tests log; says the totals and the failing tests; sets T_PASSED T_FAILED
  local clean=$JO/tests.plain.log line
  sed "s/$ESC\[[0-9;?]*[A-Za-z]//g" "$JO/tests.log" | tr -d '\r' > "$clean"
  line=$(awk '/^test result:/ { b++; p += $4; f += $6; ig += $8 } END { printf "%d %d %d %d", b, p, f, ig }' "$clean")
  # shellcheck disable=SC2086 # four numbers, split on purpose
  set -- $line
  T_PASSED=$2; T_FAILED=$3
  say "tests: binaries=$1 passed=$2 failed=$3 ignored=$4"
  grep -E '^test .* \.\.\. FAILED$' "$clean" | sed -e 's/^test //' -e 's/ \.\.\. FAILED$//' | sort -u | head -60 \
    | while IFS= read -r line; do say "failed: $(printf '%s' "$line" | clean_line 200)"; done
  # A test binary that died (a signal, a panic outside a test) has no "test result" line.
  grep -E '^error: |^    `-p ' "$clean" | head -30 \
    | while IFS= read -r line; do say "cargo: $(printf '%s' "$line" | clean_line 200)"; done
}

run_leg() { # the CI leg at ${SHAS[$JOBI]}
  local kind=${KIND[$JOBI]} pr=${NUM[$JOBI]} sha=${SHAS[$JOBI]} head base changed f k p s why
  local -a extra
  if [ "$kind" = pr ]; then
    head=$(pr_head "$pr")
    [ -n "$head" ] || { void_now "cannot read refs/pull/$pr/head from GitHub"; return; }
    [ "$head" = "$sha" ] || { void_now "PR $pr head is $head, not $sha"; return; }
    say "pr-head: $head (refs/pull/$pr/head, git ls-remote)"
  fi
  clone_at "$sha" "$kind" "$pr" || { void_now "$VOID_WHY"; return; }
  say "ci-yml: $(git -C "$WS" rev-parse "$sha:.github/workflows/ci.yml" 2>/dev/null)"
  plan_leg "$WS/.github/workflows/ci.yml" || { void_now "$VOID_WHY"; return; }
  [ -n "$BREW" ] || NOTRUN+=("package: no Homebrew on this Mac; scripts/test_package.sh needs brew ruby")
  NOTRUN+=("pour: test_package.sh's Homebrew bottle pour runs only under GITHUB_ACTIONS (it installs into Homebrew); not here")
  say "plan: ${PLAN[*]} (from ci.yml job '$JOB_NAME'; cargo test with --no-fail-fast)"
  for f in "${NOTRUN[@]}"; do say "not-run: $f"; done
  # A pull request that changes what a step not run here tests cannot pass here.
  why=
  if [ "$kind" = pr ]; then
    base=$(git -C "$WS" merge-base origin/main "$sha" 2>/dev/null)
    changed=$(git -C "$WS" diff --name-only "$base" "$sha" 2>/dev/null)
    say "diff: $(printf '%s\n' "$changed" | grep -c .) files against main (merge base ${base:0:12})"
    for k in window keychain pour package; do
      [ $k != package ] || [ -z "$BREW" ] || continue
      # shellcheck disable=SC2086 # one path per word (set -f: no globbing)
      for f in $changed; do covers $k "$f" && why="$why $k:$f"; done
    done
    say "uncovered:${why:- none}"
  else
    say "uncovered: not judged for a commit of main"
  fi
  mkdir -p "$FAKE_HOME"
  s=0
  for p in "${PLAN[@]}"; do
    STEP_ENV=("${BASE_ENV[@]}" "CARGO_TARGET_DIR=$TARGET" ${WENV[@]+"${WENV[@]}"})
    IFS="$TAB" read -r -a extra <<< "${ENV_BY_STEP[$s]}"
    STEP_ENV+=(${extra[@]+"${extra[@]}"})
    s=$((s + 1))
    case $p in
      toolchain) run_step toolchain "$(limit TOOLCHAIN 1800)" rustup toolchain install
                 say "cargo: $(cd "$WS" && env -i "${STEP_ENV[@]}" cargo --version 2>&1 | clean_line 120)";;
      clippy) run_step clippy "$(limit CLIPPY 3600)" cargo clippy --workspace --all-targets --locked -- -D warnings;;
      tests) run_step tests "$(limit TESTS 10800)" cargo test --workspace --locked --no-fail-fast
             tests_summary;;
      installer) STEP_ENV+=("TILES_BUILT=$TARGET/debug/tiles")
                 run_step installer "$(limit INSTALLER 1800)" sh scripts/test_install.sh;;
      package) [ -n "$BREW" ] || { say "STEP package not run: no Homebrew"; continue; }
               run_step package "$(limit PACKAGE 1800)" sh scripts/test_package.sh;;
    esac
    if [ "$TIMED_OUT" = 1 ]; then void_now "step $p passed its time limit; a hang or a slow Mac, not a verdict"; return; fi
    if [ "$RC" != 0 ]; then
      [ "$p" != toolchain ] || { void_now "the pinned toolchain did not install"; return; }
      after_head "$kind" "$pr" "$sha"; say "fail: step $p rc=$RC (CI stops at a failed step; so does this)"; verdict FAIL; return
    fi
    if [ "$p" = tests ] && [ "$T_FAILED" != 0 ]; then
      after_head "$kind" "$pr" "$sha"; say "fail: $T_FAILED tests failed"; verdict FAIL; return
    fi
    if [ "$p" = tests ] && [ "$T_PASSED" = 0 ]; then void_now "cargo test passed no test"; return; fi
  done
  after_head "$kind" "$pr" "$sha"
  [ -z "$why" ] || { void_now "the PR changes what a step not run here tests:$why"; return; }
  verdict PASS
}
after_head() { # notes whether the pull request moved while its leg ran; the verdict stays this sha's
  [ "$1" = pr ] || return 0
  local now; now=$(pr_head "$2")
  if [ "$now" = "$3" ]; then say "head-at-end: same"; else say "head-at-end: ${now:-unreadable} (moved; this verdict is for $3 only)"; fi
}

run_build() { # a native release build at ${SHAS[$JOBI]}
  local sha=${SHAS[$JOBI]} bin archs ver
  clone_at "$sha" build "" || { void_now "$VOID_WHY"; return; }
  mkdir -p "$FAKE_HOME"
  STEP_ENV=("${BASE_ENV[@]}" "CARGO_TARGET_DIR=$TARGET_BUILD")
  run_step toolchain "$(limit TOOLCHAIN 1800)" rustup toolchain install
  [ "$TIMED_OUT" = 0 ] && [ "$RC" = 0 ] || { void_now "the pinned toolchain did not install"; return; }
  say "cargo: $(cd "$WS" && env -i "${STEP_ENV[@]}" cargo --version 2>&1 | clean_line 120)"
  run_step build "$(limit BUILD 5400)" cargo build --release --locked --bin tiles
  [ "$TIMED_OUT" = 0 ] || { void_now "the build passed its time limit"; return; }
  [ "$RC" = 0 ] || { say "fail: cargo build rc=$RC"; verdict FAIL; return; }
  bin=$TARGET_BUILD/release/tiles
  say "file: $(file "$bin" 2>&1 | clean_line 200)"
  archs=$(lipo -archs "$bin" 2>&1)
  say "lipo: $(printf '%s' "$archs" | clean_line 100)"
  ver=$(cd "$FAKE_HOME" && env -i "${STEP_ENV[@]}" TILES_UPDATE_CHECK=off "$bin" --version < /dev/null 2>&1 | head -n 1)
  say "version: $(printf '%s' "$ver" | clean_line 200)"
  [ "$archs" = arm64 ] || { say "fail: lipo says '$archs', not arm64"; verdict FAIL; return; }
  case $ver in (tiles\ *) ;; (*) say "fail: --version printed no 'tiles <version>' line"; verdict FAIL; return;; esac
  verdict PASS
}

# ---------------------------------------------------------------- the batch
NPASS=0; NFAIL=0; NVOID=0
R=$SUMMARY
facts
say "jobs: $NJOBS"
say "start: $(date -u +%FT%TZ)"
NOT_HERE=
[ "$OS_S" = Darwin ] || NOT_HERE="not macOS ($OS_S)"
[ -n "$NOT_HERE" ] || [ "$ARCH" = arm64 ] || NOT_HERE="arch $ARCH: Apple silicon (arm64) only"
[ -n "$NOT_HERE" ] || [ "$TRANS" = 0 ] || NOT_HERE="sysctl.proc_translated=$TRANS: under Rosetta or unknown, not native arm64"
[ -n "$NOT_HERE" ] || [ -n "$RUSTUP_BIN" ] || NOT_HERE="rustup not found (PATH or \$CARGO_HOME/bin)"
[ -n "$NOT_HERE" ] || command -v git > /dev/null 2>&1 || NOT_HERE="git not found"

j=0
while [ $j -lt "$NJOBS" ]; do
  JOBI=$j
  JO=$BO/${NAMES[$j]}; mkdir -p "$JO"; R=$JO/results.txt; : > "$R"
  WS=$WSROOT/${NAMES[$j]}
  say "job: ${NAMES[$j]} (${KIND[$j]} ${NUM[$j]} ${SHAS[$j]})"
  facts
  say "start: $(date -u +%FT%TZ)"
  if [ -n "$NOT_HERE" ]; then
    void_now "$NOT_HERE"
  else
    free=$(df -Pk "$TOP" 2>/dev/null | awk 'NR == 2 { print $4 }')
    case $free in (''|*[!0-9]*) free=0;; esac
    if [ "$free" -lt $((MIN_FREE_GB * 1048576)) ]; then
      void_now "less than $MIN_FREE_GB GB free under $(printf '%s' "$TOP" | clean_line 100)"
    elif [ "${KIND[$j]}" = build ]; then
      run_build
    else
      run_leg
    fi
  fi
  rm -rf "$WS"
  j=$((j + 1))
done
JOBI=-1
R=$SUMMARY
rm -rf "$WSROOT" "$FAKE_HOME"
[ "${MACLEG_KEEP_TARGET:-0}" = 1 ] || rm -rf "$TARGET" "$TARGET_BUILD"
say "end: $(date -u +%FT%TZ)"
say "batch: $NJOBS jobs, $NPASS PASS, $NFAIL FAIL, $NVOID VOID"
