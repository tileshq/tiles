#!/bin/bash
set -u
JOB=B1
. /Users/lume/b21/harness/common.sh
CELL=8x17
b=pr
T=/Users/lume/b21/bin/tiles-bdc624d5
fresh_home
prep_ws B1 "$b" "$H/s1" /Users/lume/agent/repos/tiles/crates/tiles-engine/tests/intents/line.json 60 "$T"
W=$B21/ws/B1-$b
cat > "$B21/B1-$b.sh" <<EOF
#!/bin/bash
for v in \$(env | awk -F= '/^(HERDR|WARP)_/ {print \$1}'); do unset "\$v"; done
unset TMUX TMUX_PANE STY NO_COLOR TILES_DESIGN_PACK
env | grep -E '^(HERDR|WARP)_' && { echo "VOID row: HERDR/WARP env leaked"; exit 3; }
G=/Users/lume; W=\$G/b21/ws/B1-$b
export HOME=\$G/b21/home PATH=\$W/bin:/usr/bin:/bin:/usr/sbin:/sbin TILES_CACHE_DIR=\$W/cache TILES_UPDATE_CHECK=off TILES_TRACE=\$G/b21/out/B1-$b-trace.txt
mkdir -p \$W && cd \$W
exec $T run codex
EOF
chmod +x "$B21/B1-$b.sh"
rm -f "$W/cache/typed.txt" "$B21/out/B1-$b-trace.txt"
iterm_open
sleep 2
handle_prompts B1
activate_app iTerm
sleep 1
# click into the terminal window so the first character is not lost
/tmp/gk/m c 640 400
sleep 0.4
still "B1-$b-ready"
tyn "bash $B21/B1-$b.sh"
sleep 0.2
key 36
for i in $(seq 50); do
  if [ -f "$B21/out/B1-$b-trace.txt" ] && grep -Eq 'whole:|drawn in its block|shown settled|tiles session' "$B21/out/B1-$b-trace.txt"; then
    echo "card in trace after $i"
    break
  fi
  sleep 0.4
done
sleep 2
still "B1-$b-card"
activate_app iTerm
sleep 0.3
tyn "hello there"
sleep 0.3
key 123
key 124
key 126
key 125
sleep 0.3
key 36
sleep 0.3
key 36
sleep 0.4
still "B1-$b-typed"
key 36
sleep 1.5
still "B1-$b-after"
echo '=== typed.txt ==='
cat "$W/cache/typed.txt" 2>/dev/null || echo 'NO typed.txt'
echo '=== trace ==='
cat "$B21/out/B1-$b-trace.txt" 2>/dev/null | head -20
# stop iTerm and children we started
for p in $STARTED_PIDS; do
  for c in $(pgrep -P $p 2>/dev/null); do note_pid $c; done
done
# also note iTermServer if it belongs to this launch
for p in $(pgrep -f '/Users/lume/Library/Application Support/iTerm2/iTermServer' 2>/dev/null); do note_pid $p; done
for p in $(pgrep -f '/Applications/iTerm.app/Contents/MacOS/ShellLauncher' 2>/dev/null); do note_pid $p; done
stop_started
sleep 1
pgrep -lf 'iTerm|ShellLauncher' || echo 'no iTerm leftovers'
