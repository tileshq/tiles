set -u; R=$PWD; O=$R/grok-out/$JOB; G=/tmp/gk; mkdir -p $O $G/ws; exec > >(tee -a $O/log.txt) 2>&1
echo "lib commit ${LIB_SHA:-unknown} file sha256 $(shasum -a 256 "${BASH_SOURCE[0]}" | cut -d' ' -f1)"
sw_vers; uname -m; date -u; M=opencode/flint-v1.1-free; export TILES_UPDATE_CHECK=off
P1="Chart weekly signups W1 120, W2 180, W3 150, W4 240, W5 310, W6 290, W7 360, W8 410 as a line chart, then write 30 short lines about it."
printf 'import CoreGraphics;import Foundation\nlet a=CommandLine.arguments;let s=CGEventSource(stateID:.hidSystemState);let p=CGPoint(x:Double(a[2])!,y:Double(a[3])!)\nCGEvent(mouseEventSource:s,mouseType:.mouseMoved,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)\nif a[1]=="w"{for _ in 0..<Int(a[4])!{CGEvent(scrollWheelEvent2Source:s,units:.line,wheelCount:1,wheel1:Int32(a[5])!,wheel2:0,wheel3:0)?.post(tap:.cghidEventTap);usleep(UInt32(a[6])!)}}\nif a[1]=="c"{for t in [CGEventType.leftMouseDown,CGEventType.leftMouseUp]{CGEvent(mouseEventSource:s,mouseType:t,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)}}\n' >$G/m.swift; swiftc -O -o $G/m $G/m.swift; echo "mouse helper exit $?"
printf 'import CoreGraphics;import Foundation\nlet want=CommandLine.arguments.count>1 ? CommandLine.arguments[1] : ""\nlet opts=CGWindowListOption(arrayLiteral:.optionOnScreenOnly,.excludeDesktopElements)\nguard let info=CGWindowListCopyWindowInfo(opts,kCGNullWindowID) as? [[String:Any]] else { exit(1) }\nfor w in info {\n  let owner=(w[kCGWindowOwnerName as String] as? String) ?? ""\n  let layer=(w[kCGWindowLayer as String] as? Int) ?? 0\n  if layer==0 && (want.isEmpty || owner==want || owner.localizedCaseInsensitiveContains(want)), let num=w[kCGWindowNumber as String] {\n    print(num); exit(0)\n  }\n}\nexit(1)\n' >$G/winid.swift; swiftc -O -o $G/winid $G/winid.swift; echo "window helper exit $?"
FAIL=0; LIVE=0; OC_READY=0; OC_STANDALONE=0; OC_STANDALONE_LOG=false; WIN_APP=; OC_WAIT_CAP=180; OC_WAIT_DEFAULT=30; date +%s >$O/.jobstart
for d in "$HOME/.opencode/bin" "$HOME/.local/bin" /opt/homebrew/bin /usr/local/bin; do [ -x "$d/opencode" ] && PATH="$d:$PATH"; done; export PATH
fail(){ echo "FAIL $*"; FAIL=1; }
need(){
  missing=
  for t in "$@"; do
    command -v "$t" >/dev/null 2>&1 || missing="$missing $t"
  done
  if [ -n "$missing" ]; then
    echo "need: missing on PATH:$missing"
    exit 127
  fi
}
oc_detect_standalone(){
  if opencode --help 2>/dev/null | grep -q -- '--standalone'; then
    OC_STANDALONE=1; OC_STANDALONE_LOG=true
  else
    OC_STANDALONE=0; OC_STANDALONE_LOG=false
  fi
}
oc_write_model(){
  python3 -c '
import json, pathlib, sys
model=sys.argv[1]
p=pathlib.Path.home()/".config/opencode/opencode.json"
p.parent.mkdir(parents=True, exist_ok=True)
data={}
if p.exists() and p.read_text().strip():
    data=json.loads(p.read_text())
    if not isinstance(data, dict):
        raise SystemExit("opencode.json is not a JSON object")
data["model"]=model
p.write_text(json.dumps(data, indent=2)+"\n")
print("wrote", p, "model", model)
' "$1"
}
oc_free_models(){
  python3 -c '
import pathlib,sys
pref=[
  "opencode/flint-v1.1-free",
  "opencode/deepseek-v4.1-flash-free",
  "opencode/mimo-v2.6-flash-free",
  "opencode/nemotron-3.5-super-vl-free",
  "opencode/nemotron-3.5-lightning-free",
  "opencode/iceman-free",
  "opencode/subq-savant-1.4-free",
  "opencode/muse-ember-1.1-free",
]
lines=[ln.strip() for ln in pathlib.Path(sys.argv[1]).read_text(errors="replace").splitlines() if ln.strip()]
ids=[ln.split()[0] for ln in lines if "/" in ln.split()[0]]
seen=set(); out=[]
for m in pref:
    if m in ids and m not in seen:
        out.append(m); seen.add(m)
for m in ids:
    if m not in seen and "free" in m.lower():
        out.append(m); seen.add(m)
print("\n".join(out))
' "$1"
}
oc_retry_after_ms(){
  python3 -c '
import json, pathlib, re, sqlite3, sys
vals=[]
for path in sys.argv[1:]:
    p=pathlib.Path(path)
    if not p.exists():
        continue
    text=p.read_text(errors="replace")
    for m in re.finditer(r"retryAfterMs[\"=: ]+([0-9]+)", text):
        vals.append(int(m.group(1)))
    for m in re.finditer(r"retryAfter[\"=: ]+([0-9]+)", text):
        n=int(m.group(1))
        vals.append(n if n>1000 else n*1000)
db=pathlib.Path.home()/".local/share/opencode/opencode.db"
if db.exists():
    try:
        con=sqlite3.connect(f"file:{db}?mode=ro", uri=True)
        for (data,) in con.execute("SELECT data FROM session_message ORDER BY time_created DESC LIMIT 40"):
            try:
                obj=json.loads(data)
            except Exception:
                continue
            err=obj.get("error") or {}
            n=err.get("retryAfterMs")
            if isinstance(n, int) and n>0:
                vals.append(n)
    except Exception:
        pass
print(min(vals) if vals else "")
' "$@"
}
oc_probe_model(){
  local m=$1 out=$2 ec=0
  oc_write_model "$m" || return 1
  if [ "$OC_STANDALONE" = 1 ]; then
    perl -e 'alarm 90; exec @ARGV' opencode run --standalone --print-logs --model "$m" "Reply with the word pong only" >"$out" 2>&1 || ec=$?
  else
    perl -e 'alarm 90; exec @ARGV' opencode run --print-logs --model "$m" "Reply with the word pong only" >"$out" 2>&1 || ec=$?
  fi
  echo "probe $m exit $ec standalone=$OC_STANDALONE_LOG"
  if grep -Eiq '^[[:space:]]*pong[[:space:]]*$' "$out"; then
    echo "OpenCode model $m answers pong"
    return 0
  fi
  if grep -qiE 'Free usage limit reached|FreeUsageLimitError|provider\.free-limit|HTTP.?429' "$out"; then
    echo "OpenCode model $m hit 429 free-limit; rotating"
    return 2
  fi
  echo "OpenCode model $m did not answer pong"
  return 1
}
prep_oc(){
  [ "$OC_READY" = 1 ] && return 0
  need opencode
  oc_detect_standalone
  echo "prep_oc standalone=$OC_STANDALONE_LOG"
  opencode models >$O/opencode-models.txt 2>$O/opencode-models.err; echo "opencode models exit $?"
  oc_free_models $O/opencode-models.txt >$O/opencode-free-order.txt
  if [ ! -s $O/opencode-free-order.txt ]; then
    fail "no free OpenCode model in opencode models"; return 1
  fi
  echo "OpenCode free-model order:"
  cat $O/opencode-free-order.txt
  waited=0; round=1
  while :; do
    M=; all429=1; n=0
    while IFS= read -r m; do
      [ -n "$m" ] || continue
      n=$((n+1))
      out=$O/opencode-probe-$round-$n.txt
      rc=0
      oc_probe_model "$m" "$out" || rc=$?
      if [ "$rc" = 0 ]; then
        M=$m
        echo "oc_model=$M standalone=$OC_STANDALONE_LOG"
        OC_READY=1
        return 0
      fi
      [ "$rc" = 2 ] || all429=0
    done <$O/opencode-free-order.txt
    if [ "$all429" = 1 ] && [ "$n" -gt 0 ]; then
      retry_ms=$(oc_retry_after_ms $O/opencode-probe-$round-*.txt $HOME/.local/share/opencode/log/opencode.log)
      if [ -n "$retry_ms" ]; then
        sleep_s=$(( (retry_ms + 999) / 1000 ))
        echo "all free models returned 429; shortest retryAfterMs=$retry_ms"
      else
        sleep_s=$OC_WAIT_DEFAULT
        echo "all free models returned 429; no retryAfter logged; using default backoff ${sleep_s}s"
      fi
      remain=$(( OC_WAIT_CAP - waited ))
      if [ "$remain" -le 0 ]; then
        echo "HARNESS FAIL no free OpenCode model answers (quota); 429 backoff cap ${OC_WAIT_CAP}s exhausted; VOID, not a card failure"
        FAIL=1
        return 1
      fi
      [ "$sleep_s" -gt "$remain" ] && sleep_s=$remain
      [ "$sleep_s" -lt 1 ] && sleep_s=1
      echo "429 backoff sleeping ${sleep_s}s (waited ${waited}/${OC_WAIT_CAP}s) before retrying free-model rotation"
      sleep "$sleep_s"
      waited=$((waited+sleep_s))
      round=$((round+1))
      continue
    fi
    echo "HARNESS FAIL no free OpenCode model answers (quota); VOID, not a card failure"
    FAIL=1
    return 1
  done
}
cardseen(){
  local tag tr
  tag=$1; tr=$O/$tag-trace.txt
  [ -f "$tr" ] && grep -Eq ' whole:| drawn in its block| shown settled| entrance starts| sent settled' "$tr"
}
cardok(){
  local tag shot
  tag=$1; shot=$O/$tag-card.png; [ -f "$shot" ] || shot=$O/$tag-crisp.png
  if cardseen "$tag"; then echo "card ok $tag"; else fail "card missing $tag (trace $O/$tag-trace.txt, still $shot)"; fi
}
jobdone(){
  e=$?
  if [ -f $O/log.txt ] && grep -q 'Unrecognized flag: --model' $O/log.txt; then fail "OpenCode rejected --model"; fi
  if [ "$LIVE" = 1 ]; then
    found=0
    for tr in $O/*-trace.txt; do
      [ -f "$tr" ] || continue
      tag=$(basename "$tr" -trace.txt)
      grep -q 'tiles session ' "$tr" || continue
      found=1
      if cardseen "$tag"; then echo "card ok $tag"; else fail "no rendered Tiles card for $tag"; fi
    done
    [ $found = 1 ] || fail "live card job wrote no tiles session trace"
    for shot in $O/*-card.png; do
      [ -f "$shot" ] || continue
      tag=$(basename "$shot" -card.png)
      [ -f $O/$tag-trace.txt ] || fail "card still $tag has no tiles trace"
    done
  fi
  if [ "$e" != 0 ]; then
    [ "$FAIL" != 0 ] && echo "job failed: no rendered card or OpenCode did not run"
    exit $e
  fi
  if [ "$FAIL" != 0 ]; then echo "job failed: no rendered card or OpenCode did not run"; exit 1; fi
  exit 0
}
trap jobdone EXIT
co(){ git fetch -q origin $2 && git checkout -q --detach $2 && echo "== $1 at $(git rev-parse HEAD)" && cargo build --release -p tiles-cli --locked >$O/build-$1.txt 2>&1; echo "$1 build exit $?"; cp target/release/tiles $G/tiles-$1; }
st(){
  local tag wid
  tag=$1; wid=
  if [ -n "${WIN_APP:-}" ] && [ -x $G/winid ]; then
    wid=$($G/winid "$WIN_APP" 2>/dev/null || true)
  fi
  if [ -n "$wid" ]; then
    screencapture -x -l "$wid" $O/$tag.png || screencapture -x $O/$tag.png
    echo "still $tag window=$wid"
  else
    screencapture -x $O/$tag.png
    echo "still $tag"
  fi
}
ty(){ osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'; echo "typed exit $?"; }
fit(){ :; }  # no System Events window moves: no Accessibility grant on these VMs
win(){ cmd=$3
case $cmd in *opencode*) prep_oc; cmd=$(printf '%s\n' "$cmd" | sed -E 's/ --model [^ ]+//g; s/ --auto//g'); LIVE=1;; *tiles-*) LIVE=1;; esac
case $1 in ghostty) WIN_APP=Ghostty;; iterm) WIN_APP=iTerm;; terminal) WIN_APP=Terminal;; *) WIN_APP=$1;; esac
printf '#!/bin/zsh\nunset TMUX TMUX_PANE STY NO_COLOR\ncd %s\nexport PATH="%s:$PATH"\nexport TILES_UPDATE_CHECK=off TILES_TRACE=%s/%s-trace.txt\n%s\n' $G/ws "$PATH" $O $2 "$cmd" >$G/$2.sh; chmod +x $G/$2.sh
case $1 in ghostty) env -u TMUX -u TMUX_PANE -u STY open -na Ghostty --args -e $G/$2.sh;; iterm) osascript -e "tell application \"iTerm\" to create window with default profile command \"$G/$2.sh\"";; terminal) osascript -e "tell application \"Terminal\" to do script \"$G/$2.sh\"";; *) env -u TMUX -u TMUX_PANE -u STY open -a $1; sleep 8; [ "$1" = Rex ] && { rexready || return 1; }; ty "$G/$2.sh";; esac; sleep 6; fit; echo "window $1 $2"; }
rexready(){ local n; for n in 1 2 3; do osascript -e 'tell application "Rex" to activate' >/dev/null 2>&1; osascript -e 'tell application "System Events" to key code 48' -e 'delay 0.3' -e 'tell application "System Events" to key code 49' >/dev/null 2>&1; sleep 1; $G/m c 640 595; sleep 1; osascript -e 'tell application "System Events" to key code 36' >/dev/null 2>&1; sleep 2; done; rm -f $G/rexready; ty "echo rexready-OK > $G/rexready"; for i in $(seq 10); do sleep 1; grep -q rexready-OK $G/rexready 2>/dev/null && break; done; st rex-ready-$RANDOM; if grep -q rexready-OK $G/rexready 2>/dev/null; then echo "rex onboarding passed: a shell in Rex ran the marker"; else echo "HARNESS FAIL rex onboarding: the marker never ran in a Rex shell (not a card failure)"; FAIL=1; return 1; fi; }
nb2(){ :; }  # banners cannot be clicked without an Accessibility grant
landed(){ find $HOME/.local/share/opencode -newer $G/mark -type f 2>/dev/null | xargs grep -lF "$1" 2>/dev/null | grep -q .; }
put(){ local a k n i; case $1 in ghostty) a=Ghostty;; iterm) a=iTerm;; terminal) a=Terminal;; *) a=$1;; esac; k=$(printf %s "$3" | cut -c1-25)
  for n in 1 2; do touch $G/mark; sleep 1; nb2; osascript -e "tell application \"$a\" to activate"; sleep 1; ty "$3"; sleep 2; nb2
    for i in $(seq 15); do sleep 1; landed "$k" && { echo "prompt landed $2 try $n"; return 0; }; done; echo "prompt not seen $2 try $n"; st $2-noprompt-$n; done
  echo "HARNESS FAIL prompt never landed $2 (not a card failure)"; FAIL=1; return 1; }
oc(){ need opencode; oc_detect_standalone; win $1 $2 "$G/tiles-$3 run opencode" || return 1; echo "oc_model=${M:-} standalone=$OC_STANDALONE_LOG row=$2"; sleep 25; put "$1" $2 "$4" || return 1; t0=$(date +%s); for i in $(seq 60); do sleep 2; cardseen $2 && { echo "card first in the trace $(( $(date +%s)-t0 )) s after the prompt ($(date -u +%H:%M:%SZ))"; break; }; done; sleep 3; st $2-card; cardok $2; [ "$1" = terminal ] || inlinechk $2; }
inlinechk(){ local w n; w=$(ps -axww -o command= | grep -c '[o]sascript -l JavaScript -e .* follow'); n=$(grep -c 'window: opened' $O/$1-trace.txt 2>/dev/null); echo "inline check $1: trace window lines ${n:-0}, window processes $w"; [ "${n:-0}" = 0 ] && [ "$w" = 0 ] || fail "card in the window, not inline: $1"; }
quit(){ osascript -e "tell application \"$1\" to quit"; sleep 3; }
