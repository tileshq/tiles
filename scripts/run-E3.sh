#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
START=$(python3 -c 'import time; print(time.time())')
RES=$B21/out/E3-results-work.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }
EXPECT=0916f93f8dee797d9ab682f14e7c00bce3e4298975041afa300e8a9dd56a3a7e
URL=https://github.com/tileshq/tiles/releases/download/v0.3.3/tiles-v0.3.3-aarch64-apple-darwin.tar.gz
log "E3 start $(date)"
log "plain published v0.3.3 aarch64; no model"
fresh_home
i=1
while [ $i -le 10 ]; do
  D=$B21/rel/e3-$i
  rm -rf "$D"
  mkdir -p "$D"
  curl -fsSL -o "$D/tiles-v0.3.3-aarch64-apple-darwin.tar.gz" "$URL"
  SUM=$(shasum -a 256 "$D/tiles-v0.3.3-aarch64-apple-darwin.tar.gz" | awk '{print $1}')
  log "run $i sha $SUM"
  if [ "$SUM" != "$EXPECT" ]; then
    log "VOID checksum $i"
    exit 1
  fi
  log "xattr tarball:"
  xattr -l "$D/tiles-v0.3.3-aarch64-apple-darwin.tar.gz" | tee -a "$RES" || true
  tar -xzf "$D/tiles-v0.3.3-aarch64-apple-darwin.tar.gz" -C "$D"
  BIN=$D/tiles-v0.3.3-aarch64-apple-darwin/tiles
  log "xattr binary:"
  xattr -l "$BIN" | tee -a "$RES" || true
  # first launch
  T0=$(python3 -c 'import time; print(time.time())')
  OUT1=$("$BIN" --version 2>&1)
  RC1=$?
  T1=$(python3 -c 'import time; print(time.time())')
  FIRST=$(python3 -c "print(round($T1-$T0, 4))")
  # second launch
  T2=$(python3 -c 'import time; print(time.time())')
  OUT2=$("$BIN" --version 2>&1)
  RC2=$?
  T3=$(python3 -c 'import time; print(time.time())')
  SECOND=$(python3 -c "print(round($T3-$T2, 4))")
  log "run $i first $FIRST s rc $RC1 [$OUT1] second $SECOND s rc $RC2 [$OUT2]"
  DLG=$(/tmp/gk/dlg 2>/dev/null || true)
  if [ -n "$DLG" ]; then
    log "PROMPT $DLG"
    still "E3-prompt-$i"
    exit 1
  fi
  i=$((i+1))
done
python3 - <<'PY' | tee -a "$RES"
import statistics
first=[]; second=[]
for ln in open("/Users/lume/b21/out/E3-results-work.txt"):
    if ln.startswith("run ") and " first " in ln:
        parts=ln.split()
        # run N first X s
        first.append(float(parts[parts.index("first")+1]))
        second.append(float(parts[parts.index("second")+1]))
def show(name, xs):
    s=sorted(xs)
    print(name, "min", s[0], "median", statistics.median(s), "max", s[-1])
show("first", first)
show("second", second)
print("first > 2s", sum(1 for x in first if x>2))
print("first > 5s", sum(1 for x in first if x>5))
PY
END=$(python3 -c 'import time; print(time.time())')
log "E3 wall_s $(python3 -c "print(round($END-$START,1))")"
log "E3 done"
