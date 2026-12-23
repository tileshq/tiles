#!/bin/bash
set -u
. /Users/lume/b21/harness/common.sh
RES=$B21/out/D1-recheck.txt
: > "$RES"
log() { echo "$*" | tee -a "$RES"; }
T=$B21/bin/tiles-2136bcfb
tag=pr2
fresh_home
W=$B21/ws/D1-$tag
rm -rf "$W"; mkdir -p "$W/bin" "$W/cache/cards"
cp "$H/s1-d1" "$W/bin/codex"; chmod 755 "$W/bin/codex"
TILES_CACHE_DIR=$W/cache TILES_COLS=80 TILES_CELL_PX=8x17 TILES_DRAW=block \
  "$T" card /Users/lume/b21/src/mline.json > "$W/card.json"
python3 - "$W" <<'PY'
import json,sys,os
W=sys.argv[1]
card=json.load(open(os.path.join(W,"card.json")))
cid=card["card"]
open(os.path.join(W,"cache","ids"),"w").write(cid+"\n")
rows=[ln for ln in card["text"].splitlines() if "[tile:" in ln]
open(os.path.join(W,"cache","block.txt"),"w").write("\n".join(rows)+"\n")
print("card", cid, card["cols"], "x", card["rows"])
PY
cat > "$B21/D1-$tag.sh" <<EOS
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/D1-$tag
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/D1-$tag-trace.txt
mkdir -p \$W && cd \$W
exec $T run codex
EOS
chmod +x "$B21/D1-$tag.sh"
rm -f "$B21/out/D1-$tag-trace.txt" "$W/cache/typed.txt"
/tmp/gk/m m 900 200
ghostty_open "$B21/D1-$tag.sh" 120 40 || { log "VOID open"; stop_started; exit 1; }
wait_grep "$B21/out/D1-$tag-trace.txt" "answers the pointer" 80 || log "WARN no answers the pointer"
sleep 0.8
osascript -e 'tell application "System Events" to set frontmost of process "Ghostty" to true' >/dev/null
log "bounds: $(/tmp/wbounds)"
# window-relative label centres from the first run's plain card, plus live origin
read WX WY WW WH <<EOF
$(/tmp/wbounds | awk '/Ghostty/{print $3,$4,$5,$6; exit}')
EOF
log "origin $WX $WY size $WW $WH"
# still pixels are window pixels
PAIDX=$((WX+440)); PAIDY=$((WY+150))
ORGX=$((WX+442)); ORGY=$((WY+220))
REFX=$((WX+450)); REFY=$((WY+506))
OFFX=$((WX+700)); OFFY=$((WY+400))
log "clicks paid $PAIDX,$PAIDY org $ORGX,$ORGY ref $REFX,$REFY off $OFFX,$OFFY"
/tmp/gk/m m $OFFX $OFFY; sleep 0.4
still "D1-$tag-card"
/tmp/gk/m c $PAIDX $PAIDY; sleep 0.6
still "D1-$tag-paid"
/tmp/gk/m c $PAIDX $PAIDY; sleep 0.6
still "D1-$tag-paid2"
/tmp/gk/m c $ORGX $ORGY; sleep 0.6
still "D1-$tag-org"
/tmp/gk/m c $REFX $REFY; sleep 0.6
still "D1-$tag-ref"
/tmp/gk/m c $ORGX $ORGY; sleep 0.6
still "D1-$tag-org2"
# now Paid and Referral hidden? restore both then hide Paid and Referral, click Organic last
/tmp/gk/m c $ORGX $ORGY; sleep 0.5
/tmp/gk/m c $PAIDX $PAIDY; sleep 0.5
still "D1-$tag-restored"
/tmp/gk/m c $PAIDX $PAIDY; sleep 0.5
still "D1-$tag-hidepaid"
/tmp/gk/m c $REFX $REFY; sleep 0.5
still "D1-$tag-hideref"
/tmp/gk/m c $ORGX $ORGY; sleep 0.5
still "D1-$tag-last"
log "trace:"
cat "$B21/out/D1-$tag-trace.txt" | tee -a "$RES"
log "typed:"
cat "$W/cache/typed.txt" 2>/dev/null | tee -a "$RES" || log "no typed"
key 36; key 36; key 36; sleep 0.4
stop_started
log "recheck done"
