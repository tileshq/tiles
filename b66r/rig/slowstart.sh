#!/bin/bash
# slowstart.sh <rig dir> <run dir> <block pace s> <opencode home>
# Starts the scripted model (slowmodel.py) in a session of its own (perl setsid, so it outlives the
# command that started it), waits for its port, and points
# OpenCode at it: writes <opencode home>/.config/opencode/opencode.json (provider "loop" on
# 127.0.0.1, model loop/scripted, no key of any real service). Prints the model's pid on its
# last line; stop it later by that pid. Exit 1 (and "VOID: ...") if the model gave no port.
set -u
RIG=${1:?rig dir}; RUN=${2:?run dir}; PACE=${3:?pace}; OH=${4:?opencode home}
mkdir -p "$RUN" "$OH/.config/opencode"
rm -f "$RUN/port" "$RUN/block-start" "$RUN/block-start.rows"
/usr/bin/perl -e 'use POSIX (); defined(POSIX::setsid()) or die "setsid: $!\n"; exec { $ARGV[0] } @ARGV or die "cannot run $ARGV[0]: $!\n"' /usr/bin/python3 -I -B "$RIG/slowmodel.py" "$RIG" "$RUN" "$PACE" > "$RUN/model.log" 2>&1 < /dev/null &
pid=$!
i=0; while [ $i -lt 100 ] && [ ! -s "$RUN/port" ]; do sleep 0.1; i=$((i+1)); done
[ -s "$RUN/port" ] || { echo "VOID: scripted model gave no port"; kill "$pid" 2>/dev/null; exit 1; }
/usr/bin/python3 -I -c '
import json, sys
port = int(sys.argv[2])
cfg = {"$schema": "https://opencode.ai/config.json", "autoupdate": False, "share": "disabled",
       "model": "loop/scripted", "small_model": "loop/scripted", "enabled_providers": ["loop"],
       "provider": {"loop": {"npm": "@ai-sdk/openai-compatible", "name": "loop",
                             "options": {"baseURL": "http://127.0.0.1:%d/v1" % port, "apiKey": "made-up-local-key"},
                             "models": {"scripted": {"name": "scripted", "tool_call": True,
                                                     "limit": {"context": 100000, "output": 8000}}}}}}
json.dump(cfg, open(sys.argv[1], "w"), indent=2)
' "$OH/.config/opencode/opencode.json" "$(cat "$RUN/port")" || { echo "VOID: could not write the OpenCode config"; kill "$pid"; exit 1; }
echo "scripted model pid $pid port $(cat "$RUN/port") pace $PACE"
echo "$pid"
