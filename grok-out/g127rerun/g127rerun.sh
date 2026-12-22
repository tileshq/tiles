#!/bin/bash
# PR 127 rerun on Ghostty. Same steps as grok/g127.sh, with FM harness fixes.
export HOME=/Users/lume
export PATH="$HOME/.opencode/bin:$PATH"
command -v opencode || curl -fsSL https://opencode.ai/install | bash
export PATH="$HOME/.opencode/bin:$PATH"
[ -d /Applications/Ghostty.app ] || brew install --cask ghostty

JOB=g127rerun
LIB_SHA=b7d81712f4c5e99c1a64ed9edc8f465178f6ab1a
EXPECT_LIB=7f6159c5ad25758f1a968525aba8434b4c6fd20d2a79b54a8cd1467208bed729
ROOT=/Users/lume/agent/repos/tiles
cd "$ROOT" || exit 2

libsrc="$ROOT/grok/lib.sh"
[ -f "$libsrc" ] || libsrc=/tmp/gk/lib.sh
gotsha=$(shasum -a 256 "$libsrc" | awk '{print $1}')
[ "$gotsha" = "$EXPECT_LIB" ] || { echo "LIB SHA MISMATCH $gotsha"; exit 3; }

mkdir -p /tmp/gk "$ROOT/grok-out/$JOB"
cp "$libsrc" /tmp/gk/lib.sh
cp "$ROOT/grok/g127rerun.sh" /tmp/gk/g127rerun.sh 2>/dev/null || true

mkdir -p "$HOME/.config/ghostty" "$HOME/Library/Application Support/com.mitchellh.ghostty"
cat > "$HOME/.config/ghostty/config" <<'EOF'
auto-update = off
quit-after-last-window-closed = true
EOF
cp "$HOME/.config/ghostty/config" "$HOME/Library/Application Support/com.mitchellh.ghostty/config"

. /tmp/gk/lib.sh
unset TMUX TMUX_PANE STY
need opencode osascript screencapture git cargo
[ -d /Applications/Ghostty.app ] || { echo "need: no Ghostty.app"; exit 127; }

# DeepSeek free quota can be exhausted after earlier Mac jobs. Stay on a free
# OpenCode model; never sign in, never add keys, never pick a paid model.
pick_working_free_model(){
  local cand
  for cand in opencode/deepseek-v4.1-flash-free opencode/mimo-v2.6-flash-free opencode/nemotron-3.5-lightning-free opencode/flint-v1.1-free; do
    if (cd "$G/ws" && opencode run --standalone -m "$cand" "Reply with exactly: pong" 2>/dev/null | grep -q pong); then
      M=$cand
      echo "OpenCode working free model $M"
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
' "$M"
      return 0
    fi
    echo "OpenCode model $cand did not answer"
  done
  fail "no working free OpenCode model"
  return 1
}

if [ ! -x /tmp/gk/ocr ]; then
  cat >/tmp/gk/ocr.swift <<'SWIFT'
import AppKit
import Foundation
import Vision
guard CommandLine.arguments.count >= 2 else { exit(2) }
let path = CommandLine.arguments[1]
guard let img = NSImage(contentsOfFile: path),
      let tiff = img.tiffRepresentation,
      let rep = NSBitmapImageRep(data: tiff),
      let cg = rep.cgImage else { exit(1) }
let req = VNRecognizeTextRequest()
req.recognitionLevel = .accurate
req.usesLanguageCorrection = false
let handler = VNImageRequestHandler(cgImage: cg, options: [:])
try handler.perform([req])
let lines = (req.results ?? []).compactMap { $0.topCandidates(1).first?.string }
print(lines.joined(separator: "\n"))
SWIFT
  swiftc -O -o /tmp/gk/ocr /tmp/gk/ocr.swift
fi
if [ ! -x /tmp/gk/dismiss ]; then
  cat >/tmp/gk/dismiss.swift <<'SWIFT'
import Cocoa
import ApplicationServices
func axCopy(_ el: AXUIElement, _ attr: String) -> AnyObject? {
    var v: AnyObject?
    let err = AXUIElementCopyAttributeValue(el, attr as CFString, &v)
    return err == .success ? v : nil
}
func point(of el: AXUIElement) -> CGPoint? {
    guard let pos = axCopy(el, kAXPositionAttribute as String) else { return nil }
    var p = CGPoint.zero
    AXValueGetValue(pos as! AXValue, .cgPoint, &p)
    return p
}
func size(of el: AXUIElement) -> CGSize? {
    guard let sz = axCopy(el, kAXSizeAttribute as String) else { return nil }
    var s = CGSize.zero
    AXValueGetValue(sz as! AXValue, .cgSize, &s)
    return s
}
func walk(_ el: AXUIElement, _ visit: (AXUIElement, String, String, CGPoint?, CGSize?) -> Void) {
    let role = axCopy(el, kAXRoleAttribute as String) as? String ?? ""
    let desc = (axCopy(el, kAXDescriptionAttribute as String) as? String)
        ?? (axCopy(el, kAXTitleAttribute as String) as? String) ?? ""
    visit(el, role, desc, point(of: el), size(of: el))
    if let kids = axCopy(el, kAXChildrenAttribute as String) as? [AXUIElement] {
        for k in kids { walk(k, visit) }
    }
}
var closed = 0
for app in NSWorkspace.shared.runningApplications where (app.bundleIdentifier ?? "") == "com.apple.notificationcenterui" {
    let root = AXUIElementCreateApplication(app.processIdentifier)
    var banners: [AXUIElement] = []
    walk(root) { el, role, desc, pos, sz in
        guard role == "AXGroup", let pos, let sz else { return }
        if pos.x >= 850 && sz.width >= 280 && sz.width <= 420 && sz.height >= 40 && sz.height <= 140 && !desc.isEmpty {
            banners.append(el)
        }
    }
    for el in banners {
        var actionNames: CFArray?
        AXUIElementCopyActionNames(el, &actionNames)
        let names = (actionNames as? [String]) ?? []
        if let close = names.first(where: { $0.lowercased().contains("close") }) {
            let err = AXUIElementPerformAction(el, close as CFString)
            if err == .success { closed += 1 }
        }
        usleep(120_000)
    }
}
print("dismissed \(closed) banners")
SWIFT
  swiftc -O -o /tmp/gk/dismiss /tmp/gk/dismiss.swift
fi

nb(){
  osascript -e 'tell application "System Events" to tell process "NotificationCenter" to repeat with w in windows' -e 'repeat with b in (buttons of w whose description is "Close" or name is "Close")' -e 'click b' -e 'end repeat' -e 'end repeat' >/dev/null 2>&1
  /tmp/gk/dismiss >/dev/null 2>&1 || true
  osascript >/dev/null 2>&1 <<'EOF' || true
tell application "System Events"
  if exists process "Ghostty" then
    tell process "Ghostty"
      repeat with w in windows
        repeat with b in buttons of w
          set d to ""
          set n to ""
          try
            set d to description of b as text
          end try
          try
            set n to name of b as text
          end try
          if d is in {"Don't Enable", "Dont Enable", "Not Now", "Later"} or n is in {"Don't Enable", "Don't Allow", "Not Now", "Later"} then
            click b
          end if
        end repeat
      end repeat
    end tell
  end if
end tell
EOF
}

click_ghostty_prompt(){
  python3 - <<'PY' || true
import subprocess, time
script = """
tell application "System Events"
  tell process "Ghostty"
    if (count of windows) is 0 then return "no-window"
    set w to front window
    set p to position of w
    set s to size of w
    return (item 1 of p as text) & "," & (item 2 of p as text) & "," & (item 1 of s as text) & "," & (item 2 of s as text)
  end tell
end tell
"""
try:
    out = subprocess.check_output(["osascript", "-e", script], text=True).strip()
except Exception as e:
    print("focus click skipped", e)
    raise SystemExit(0)
if (not out) or out == "no-window":
    raise SystemExit(0)
x, y, w, h = [float(v) for v in out.split(",")]
cx = x + w * 0.50
cy = y + h * 0.62
subprocess.call(["/tmp/gk/m", "c", str(int(cx)), str(int(cy))])
time.sleep(0.2)
PY
}

focus_ghostty(){
  nb
  osascript -e 'tell application "Ghostty" to activate' >/dev/null 2>&1 || true
  osascript -e 'tell application "System Events" to tell process "Ghostty" to set frontmost to true' >/dev/null 2>&1 || true
  sleep 0.4
  click_ghostty_prompt
  local front
  front=$(osascript -e 'tell application "System Events" to get name of first process whose frontmost is true' 2>/dev/null || echo unknown)
  echo "focused frontmost=$front"
}

confirm_ghostty_quit(){
  osascript >/dev/null 2>&1 <<'EOF' || true
tell application "System Events"
  if exists process "Ghostty" then
    tell process "Ghostty"
      set frontmost to true
      repeat with w in windows
        try
          repeat with s in sheets of w
            if exists (button "Terminate" of s) then click button "Terminate" of s
          end repeat
        end try
        try
          if exists (button "Terminate" of w) then click button "Terminate" of w
        end try
      end repeat
    end tell
  end if
end tell
EOF
}

ghostty_running(){
  osascript -e 'tell application "System Events" to (name of processes) contains "Ghostty"' 2>/dev/null | grep -qi true
}

quit(){
  local app=$1
  osascript -e "tell application \"$app\" to quit" >/dev/null 2>&1 &
  local i
  for i in 1 2 3 4 5 6 7 8 9 10; do
    sleep 1
    confirm_ghostty_quit
    ghostty_running || break
  done
  sleep 2
}

newest_session_has_prompt(){
  local out=$1
  local sid
  (cd "$G/ws" && opencode session list >"$out.sessions.txt" 2>"$out.sessions.err") || return 1
  sid=$(awk 'NR==1 {print $1}' "$out.sessions.txt")
  [ -n "$sid" ] || return 1
  (cd "$G/ws" && opencode session export "$sid" >"$out.session.json" 2>/dev/null) || return 1
  grep -q "Chart weekly signups" "$out.session.json"
}

prompt_landed(){
  local tag=$1
  local shot="$O/${tag}-promptcheck"
  screencapture -x "$shot.png"
  /tmp/gk/ocr "$shot.png" >"$shot.ocr.txt" 2>/dev/null || true
  if grep -qi "Chart weekly signups" "$shot.ocr.txt" 2>/dev/null; then
    echo "prompt landed on screen for $tag"
    return 0
  fi
  if newest_session_has_prompt "$shot"; then
    echo "prompt landed in OpenCode session for $tag"
    return 0
  fi
  echo "prompt not yet visible for $tag"
  return 1
}

wait_prompt(){
  local tag=$1
  local i
  for i in $(seq 15); do
    prompt_landed "$tag" && return 0
    sleep 1
  done
  return 1
}

type_prompt(){
  local prompt=$1
  focus_ghostty
  ty "$prompt"
}

oc(){
  local term=$1 tag=$2 build=$3 prompt=$4
  need opencode
  win "$term" "$tag" "$G/tiles-$build run opencode"
  sleep 25
  nb
  focus_ghostty
  type_prompt "$prompt"
  if wait_prompt "$tag"; then
    echo "prompt landed first try $tag"
  else
    echo "prompt missed first try $tag; re-focus Ghostty and retry typing once"
    nb
    focus_ghostty
    type_prompt "$prompt"
    if wait_prompt "$tag"; then
      echo "prompt landed after retry $tag"
    else
      fail "prompt text never landed in OpenCode for $tag"
      st "$tag-prompt-miss"
      return 1
    fi
  fi
  local t0 i
  t0=$(date +%s)
  for i in $(seq 90); do
    sleep 2
    cardseen "$tag" && { echo "card first in the trace $(( $(date +%s)-t0 )) s after the prompt ($(date -u +%H:%M:%SZ))"; break; }
  done
  sleep 3
  nb
  st "$tag-card"
  grep -E "tiles session|window: opened" "$O/$tag-trace.txt" | head -2
  cardok "$tag"
  [ "$term" = terminal ] || inlinechk "$tag"
}

echo "g127rerun start $(date -u +%Y-%m-%dT%H:%M:%SZ) lib $LIB_SHA"
prep_oc
pick_working_free_model
co pr127 adb9f6ce679079d169506f08929ff9f744c1a421
co main ce07e7f1e35b89494f33d04fb0b8ac780dcf23ed
for b in pr127 main; do
  oc ghostty 127-$b $b "$P1"
  focus_ghostty
  osascript -e 'tell application "System Events" to keystroke "d" using {command down, shift down}'
  for i in $(seq 10); do sleep 0.2; st 127-$b-split-$i; done
  sleep 3
  nb
  st 127-$b-settled
  quit Ghostty
done
echo "ALL DONE"
git checkout -q scratch/grok-mac-g127rerun || true
# END-OF-SCRIPT
