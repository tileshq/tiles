# rc1.sh: shell helpers for the RC1 Grok batches (b46-b49, and the 29 Dec rig-fixed b49r, b50r, b47r). bash 3.2 safe.
# Source it in the job's driver shell, after setting G (the VM user's real home), B (the batch, e.g. b46) and JOB:
#   G=<real home>; B=b46; JOB=A1; . $G/$B/rig/rc1.sh
# It sets O=$G/$B/out/$JOB (stills and logs) and H=$G/$B/h (small Swift helpers, built once per batch).
# m, wid, dlg and br are the helpers of scratch/grok-mac-lib f2e22618 grok/lib.sh, the same source text; wl is new.
# 29 Dec (after B47): vf, vis, fits and place keep every window inside the screen's visible frame (menu bar and Dock excluded).
# Nothing here runs ps with arguments shown, pgrep, lsof, killall or pkill, or osascript "tell application" to a terminal.
if [ -z "${G:-}" ] || [ -z "${B:-}" ] || [ -z "${JOB:-}" ]; then echo "rc1.sh: set G, B and JOB first"; return 2; fi
O=$G/$B/out/$JOB; H=$G/$B/h; mkdir -p "$O" "$H"
if [ ! -x "$H/wl" ]; then
  printf 'import CoreGraphics;import Foundation\nlet a=CommandLine.arguments;let s=CGEventSource(stateID:.hidSystemState);let p=CGPoint(x:Double(a[2])!,y:Double(a[3])!)\nCGEvent(mouseEventSource:s,mouseType:.mouseMoved,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)\nif a[1]=="w"{for _ in 0..<Int(a[4])!{CGEvent(scrollWheelEvent2Source:s,units:.line,wheelCount:1,wheel1:Int32(a[5])!,wheel2:0,wheel3:0)?.post(tap:.cghidEventTap);usleep(UInt32(a[6])!)}}\nif a[1]=="c"{for t in [CGEventType.leftMouseDown,CGEventType.leftMouseUp]{CGEvent(mouseEventSource:s,mouseType:t,mouseCursorPosition:p,mouseButton:.left)?.post(tap:.cghidEventTap)}}\n' >$H/m.swift; swiftc -O -o $H/m $H/m.swift; echo "mouse helper exit $?"
  printf 'import CoreGraphics;import AppKit\nlet f=NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { if (w["kCGWindowOwnerPID"] as? Int32)==f && (w["kCGWindowLayer"] as? Int)==0 { print(w["kCGWindowNumber"] as? Int ?? 0); break } }\n' >$H/wid.swift; swiftc -O -o $H/wid $H/wid.swift; echo "window id helper exit $?"
  printf 'import CoreGraphics\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nlet o=["UserNotificationCenter","CoreServicesUIAgent","tccd","SecurityAgent","universalAccessAuthWarn","System Settings"]\nfor w in l { let n=w["kCGWindowOwnerName"] as? String ?? ""; let t=w["kCGWindowName"] as? String ?? ""; if o.contains(n) || t.lowercased().contains("would like to access") { print("\\(n): \\(t)") } }\n' >$H/dlg.swift; swiftc -O -o $H/dlg $H/dlg.swift; echo "dialog helper exit $?"
  printf 'import AppKit\nlet a=CommandLine.arguments\nguard let i=NSImage(contentsOfFile:a[1]),let c=i.cgImage(forProposedRect:nil,context:nil,hints:nil) else {print(-1);exit(0)}\nlet r=NSBitmapImageRep(cgImage:c);let w=Double(c.width),h=Double(c.height);var m=0\nfor y in Int(Double(a[3])!*h)..<Int(Double(a[5])!*h) { for x in Int(Double(a[2])!*w)..<Int(Double(a[4])!*w) { if let p=r.colorAt(x:x,y:y) { let v=Int((p.redComponent+p.greenComponent+p.blueComponent)/3*255); if v>m {m=v} } } }\nprint(m)\n' >$H/br.swift; swiftc -O -o $H/br $H/br.swift; echo "brightness helper exit $?"
  # wl: every on-screen window as "<window id> pid <pid> layer <layer> <owner>: <title>"
  printf 'import CoreGraphics\nlet l=CGWindowListCopyWindowInfo([.optionOnScreenOnly,.excludeDesktopElements],kCGNullWindowID) as? [[String:Any]] ?? []\nfor w in l { let n=w["kCGWindowOwnerName"] as? String ?? ""; let t=w["kCGWindowName"] as? String ?? ""; let p=w["kCGWindowOwnerPID"] as? Int32 ?? 0; let k=w["kCGWindowLayer"] as? Int ?? 0; let i=w["kCGWindowNumber"] as? Int ?? 0; print("\\(i) pid \\(p) layer \\(k) \\(n): \\(t)") }\n' >$H/wl.swift; swiftc -O -o $H/wl $H/wl.swift; echo "window list helper exit $?"
fi
# vf (29 Dec, the rig fix after B47): the main screen and its visible frame (less the menu bar and the Dock), in points,
# top-left origin: "screen <W> <H> visible <x> <y> <w> <h>". No window of a batch may lie outside that frame.
if [ ! -x "$H/vf" ]; then
  printf 'import AppKit\nlet s=NSScreen.screens[0];let f=s.frame;let v=s.visibleFrame\nprint("screen \\(Int(f.width)) \\(Int(f.height)) visible \\(Int(v.minX)) \\(Int(f.maxY-v.maxY)) \\(Int(v.width)) \\(Int(v.height))")\n' >$H/vf.swift; swiftc -O -o $H/vf $H/vf.swift; echo "visible frame helper exit $?"
fi
log(){ echo "$(date -u +%H:%M:%SZ) $*" | tee -a "$O/log.txt"; }
# vis: sets SW SH (the screen) and VX VY VW VH (its visible frame), in points, and logs them.
vis(){ local a; a=$($H/vf 2>/dev/null); set -- $a; [ "$#" -eq 8 ] || { log "vf gave no frame: '$a'"; return 1; }
  SW=$2; SH=$3; VX=$5; VY=$6; VW=$7; VH=$8; log "screen ${SW}x${SH}, visible frame ${VW}x${VH} at ${VX},${VY}"; }
# Keys, through System Events only (never "tell application" to a terminal).
ty(){ osascript -e "tell application \"System Events\" to keystroke \"$1\"" -e 'tell application "System Events" to key code 36'; }
typ(){ osascript -e "tell application \"System Events\" to keystroke \"$1\""; }
kc(){ osascript -e "tell application \"System Events\" to key code $1"; }
chord(){ osascript -e "tell application \"System Events\" to keystroke \"$1\" using {$2}"; }
# The front process's pid (to check a window is ours before typing into it).
frontpid(){ osascript -e 'tell application "System Events" to get unix id of first process whose frontmost is true'; }
# Dialogs and every window on screen; returns 1 when the dialog helper lists anything.
prompts_now(){ local d; d=$($H/dlg 2>/dev/null); { echo "== prompts_now $(date -u +%H:%M:%SZ) ($1)"; echo "dialogs: ${d:-none}"; $H/wl 2>/dev/null; } >> "$O/prompts.txt"; echo "prompts_now $1: dialogs ${d:-none}"; [ -z "$d" ]; }
# ps rows: snap <tag> before an open, newpid <tag> <text> after it: the new row holding <text> (the app binary's path).
snap(){ ps -axo pid,ppid,tty,comm > "$O/ps-$1-before.txt"; }
newpid(){ ps -axo pid,ppid,tty,comm > "$O/ps-$1-after.txt"; awk -v s="$2" 'NR==FNR {seen[$1]=1; next} FNR > 1 && !($1 in seen) && index($0, s) {print $1; exit}' "$O/ps-$1-before.txt" "$O/ps-$1-after.txt"; }
psrow(){ ps -axo pid,ppid,tty,comm | awk -v p="$1" 'NR == 1 || $1 == p'; }
# The first normal window of a pid, and stills: still <name> [pid] (that pid's window, else the front window), whole <name>.
winof(){ $H/wl | awk -v p="$1" '$2 == "pid" && $3 == p && $5 == 0 {print $1; exit}'; }
still(){ local id d; d=$($H/dlg 2>/dev/null | head -2 | tr '\n' ' '); [ -n "$d" ] && { log "DIALOG on screen at still $1: $d"; echo "$1 $d" >> "$O/dialogs-at-stills.txt"; }
  if [ -n "${2:-}" ]; then id=$(winof "$2"); else id=$($H/wid 2>/dev/null); fi
  if [ -n "$id" ] && [ "$id" != 0 ]; then screencapture -x -o -l "$id" "$O/$1.png"; else screencapture -x "$O/$1.png"; fi; log "still $1 (window ${id:-none})"; }
whole(){ screencapture -x "$O/$1.png"; log "whole-screen still $1"; }
# Resize the front window of a pid we started, in points (System Events; a failure makes that step VOID, not FAIL).
set_size(){ osascript -e "tell application \"System Events\" to tell (first process whose unix id is $1) to set size of front window to {$2, $3}" && log "asked size $2x$3 pt of pid $1"; }
get_geom(){ osascript -e "tell application \"System Events\" to tell (first process whose unix id is $1) to get {position, size} of front window"; }
# fits <pid> [tag]: logs the pid's front window and returns 0 only when it lies inside the visible frame (else logs OVER THE SCREEN).
fits(){ local g x y w h; [ -n "${VH:-}" ] || vis || return 1; g=$(get_geom "$1" | tr -d ' '); IFS=, read -r x y w h <<< "$g"
  case "$x$y$w$h" in ''|*[!0-9-]*) log "fits ${2:-}: no geometry for pid $1 ('$g')"; return 1;; esac
  if [ "$x" -ge "$VX" ] && [ "$y" -ge "$VY" ] && [ $((x + w)) -le $((VX + VW)) ] && [ $((y + h)) -le $((VY + VH)) ]; then
    log "fits ${2:-}: window ${w}x${h} at ${x},${y}, inside the visible frame ${VW}x${VH} at ${VX},${VY}"; return 0; fi
  log "OVER THE SCREEN ${2:-}: window ${w}x${h} at ${x},${y}, visible frame ${VW}x${VH} at ${VX},${VY}"; return 1; }
# place <pid> <w> <h>: the pid's front window to the visible frame's top left, then that size; refuses a size the frame cannot hold.
place(){ [ -n "${VH:-}" ] || vis || return 1
  if [ "$2" -gt "$VW" ] || [ "$3" -gt "$VH" ]; then log "place refused: ${2}x${3} pt is larger than the visible frame ${VW}x${VH}"; return 1; fi
  osascript -e "tell application \"System Events\" to tell (first process whose unix id is $1) to set position of front window to {$VX, $VY}" && set_size "$1" "$2" "$3" && fits "$1" place; }
# Stop only a pid this job started.
stopapp(){ local i; kill -0 "$1" 2>/dev/null || { log "pid $1 already gone"; return 0; }; kill "$1"; for i in 1 2 3 4 5; do sleep 1; kill -0 "$1" 2>/dev/null || { log "stopped pid $1"; return 0; }; done; kill -9 "$1"; log "pid $1 needed kill -9"; }
# Wait for a card line in a trace (placeholder, pre-cut, sixel and window routes); prints the seconds waited.
cardwait(){ local i; for i in $(seq "${2:-300}"); do grep -qE 'whole:|drawn in its block|placed settled|shown settled|sent settled|entrance starts|window: opened' "$1" 2>/dev/null && { log "card line in $1 after ${i} s"; return 0; }; sleep 1; done; log "no card line in $1 after ${2:-300} s"; return 1; }
# Serve stand.py's and probe.py's still asks: for each W/want-<n> with no W/got-<n>, take still <prefix>-<n> of <pid>'s window.
# Run it in the background (askloop W prefix pid &), and stop it with: touch W/askstop (then wait for its pid).
askloop(){ local f n; while [ ! -e "$1/askstop" ]; do for f in "$1"/want-*; do [ -e "$f" ] || continue; n=${f##*/want-}; [ -e "$1/got-$n" ] && continue; still "$2-$n" "$3"; touch "$1/got-$n"; done; sleep 0.02; done; }
# OpenCode's free model: as the lib's prep_oc/ocpick, minus every ps and pgrep. Needs HOME = the scratch home.
ocfree(){ local m r cands; command -v opencode >/dev/null || { log "opencode missing on PATH"; return 1; }
  opencode models > "$O/opencode-models.txt" 2> "$O/opencode-models.err"; log "opencode models exit $? ($(opencode --version 2>&1 | head -1))"
  cands=""; for f in flint deepseek mimo nemotron iceman subq muse; do cands="$cands $(awk '{print $1}' "$O/opencode-models.txt" | grep -i free | grep -i "$f")"; done
  for m in $cands; do r=$(perl -e 'alarm 90; exec @ARGV' opencode --standalone run -m "$m" "Reply with the word pong only" 2>&1 | tail -3)
    if printf %s "$r" | grep -qi pong; then OCM=$m; mkdir -p "$HOME/.config/opencode"; python3 -c 'import json,pathlib,sys;p=pathlib.Path.home()/".config/opencode/opencode.json";d=json.loads(p.read_text()) if p.exists() and p.read_text().strip() else {};d["model"]=sys.argv[1];p.write_text(json.dumps(d,indent=2)+"\n")' "$m"; log "OpenCode free model $m answers pong"; return 0; fi
    log "OpenCode model $m: no pong ($(printf %s "$r" | tail -1 | cut -c1-80))"; done
  log "no free OpenCode model answers: every OpenCode step of this job is VOID (quota), not FAIL"; return 1; }
