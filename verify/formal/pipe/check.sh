#!/bin/sh
# Model-checks the composed screen's frame model with TLC (ADR-026,
# ADR-100). Needs a Java 11 or newer runtime and coreutils' timeout;
# fetches the pinned tla2tools.jar.
#
#   sh check.sh          the CI bounds (CI_*.cfg, about 20 minutes on a
#                        4-core machine, 21 to 41 on GitHub's runners),
#                        which CI's frame model job runs, then the one broken
#                        variant CI_two.cfg must catch (room-keeps-old)
#   sh check.sh full     the full bounds (Pipe, Two, Early): hours, run
#                        outside CI; README.md has what each gave
#   sh check.sh cut      the full bounds each cut to finish (CutPipe,
#                        CutTwo, CutEarly), about four hours
#   sh check.sh liveness the four liveness properties in the Live*.cfg
#                        bounds, about two hours,
#                        LiveWheel.cfg most of it
#   sh check.sh mutants  breaks the model the way a code bug would, one
#                        variant at a time, safety and liveness, and checks
#                        that TLC names the property each one breaks
#
# Each broken variant's run stops after $limit. A variant TLC gives no
# verdict on in that time is reported as such, not as one that does not
# break its property, and it fails the script as that would: every
# variant must be shown to break.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
jar="$(sh "$root/scripts/fetch-tla2tools.sh" "$HOME/.cache/tiles-tla")"
states="$(mktemp -d)"
trap 'rm -rf "${states:?}"' EXIT
cd "$here"
limit=10m
# $1 names the run's state directory and $2 its config; any words after them
# are a command java runs under, as timeout.
tlc() {
  meta="$states/$1" conf="$2"
  shift 2
  "$@" java -XX:+UseParallelGC -cp "$jar" tlc2.TLC -workers auto -cleanup \
    -metadir "$meta" -config "$conf" Pipe.tla
}
# Every config runs, and the script fails at the end if one did.
failed=0
case "${1:-}" in
  "") configs="CI_hold.cfg CI_wheel.cfg CI_two.cfg CI_ends.cfg CI_resize.cfg CI_early.cfg"
      only="room-keeps-old" ;;
  full) configs="Pipe.cfg Two.cfg Early.cfg" ;;
  cut) configs="CutPipe.cfg CutTwo.cfg CutEarly.cfg" ;;
  liveness) configs="LiveKeys.cfg LiveEsc.cfg LiveWheel.cfg LiveEarly.cfg LiveResize.cfg" ;;
  mutants) configs="" only="" ;;
  *) echo "usage: sh check.sh [full|cut|liveness|mutants]" >&2; exit 2 ;;
esac
for cfg in $configs; do
  echo "== $cfg"
  tlc "${cfg%.cfg}" "$cfg" || failed=1
done
case "${1:-}" in full | cut | liveness) exit "$failed" ;; esac
# Each line: the broken variant, the config whose bounds it runs in, and the
# property it must break; that property alone is checked.
while read -r bug base kind prop; do
  [ -z "$only" ] || [ "$bug" = "$only" ] || continue
  cfg="$states/$bug.cfg"
  sed -n '/^CONSTANTS/,/^SPECIFICATION/p' "$base" \
    | sed "s/Bug = \"none\"/Bug = \"$bug\"/" >"$cfg"
  case $kind in
    invariant) printf 'INVARIANTS\n    %s\n' "$prop" >>"$cfg"; want="Invariant $prop is violated" ;;
    *) printf 'PROPERTIES\n    %s\n' "$prop" >>"$cfg"; want="(property $prop is violated|Temporal properties were violated)" ;;
  esac
  log="$states/$bug.log"
  status=0
  tlc "mutant-$bug" "$cfg" timeout "$limit" >"$log" 2>&1 || status=$?
  if grep -Eq "$want" "$log"; then
    echo "== $bug breaks $prop ($base): $(grep -Ec '^State [0-9]+:' "$log") states in the trace"
  elif [ "$status" -eq 124 ]; then
    echo "== $bug: no verdict on $prop ($base) within $limit"
    failed=1
  else
    echo "== $bug does NOT break $prop ($base)"
    tail -n 30 "$log"
    failed=1
  fi
done <<'LIST'
keys-past-held Pipe.cfg action KeysSeeHeldLines
keys-mid-reveal Pipe.cfg action KeysSeeHeldLines
stop-drops-reveal CI_ends.cfg action KeysSeeHeldLines
no-torn Pipe.cfg invariant HoldOnWholeScreens
no-reveal-snapshot Two.cfg invariant RevealShowsCard
stale-snapshot Two.cfg invariant CardStays
up-shows-typed Pipe.cfg invariant CardStays
up-shows-held Two.cfg invariant CardStays
room-keeps-old CI_two.cfg invariant CardStays
enter-twice Early.cfg action EntersOnce
no-uploads-of Pipe.cfg invariant PlacedPicturesExist
leave-keeps-kept CI_ends.cfg invariant PlacedPicturesExist
handover-keeps-pictures Pipe.cfg invariant GaveUpCleanly
suspend-keeps-pictures Pipe.cfg invariant TerminalGivenBack
hold-without-end LiveKeys.cfg property HoldEnds
entrance-without-end LiveKeys.cfg property EntranceEnds
settle-without-end LiveKeys.cfg property LinesShow
keys-wait-holding LiveKeys.cfg property KeysGo
LIST
exit "$failed"
