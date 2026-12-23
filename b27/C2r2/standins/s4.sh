#!/bin/bash
# S4 stand-in for C2r: alternate screen, one printf per frame, no ESC[2J after first.
[ "$1" = --version ] && { echo 'codex-cli 0.163.0'; exit 0; }
id=$(cat "$TILES_CACHE_DIR/ids")
f="$TILES_CACHE_DIR/cards/$id.json"
sed "s/\"session\":null/\"session\":\"$TILES_SESSION\"/" "$f" > "$f.new" && mv "$f.new" "$f"

BLOCK=()
if grep -q '```tiles' "$TILES_CACHE_DIR/block.txt" 2>/dev/null; then
  take=0
  while IFS= read -r l || [ -n "$l" ]; do
    case "$l" in
      *'```tiles'*) take=1 ;;
    esac
    if [ "$take" = 1 ]; then
      BLOCK+=("$l")
      case "$l" in
        *'```tiles'*) ;;
        '```'|*'```') take=2 ;;
      esac
    fi
    [ "$take" = 2 ] && break
  done < "$TILES_CACHE_DIR/block.txt"
else
  BLOCK+=('```tiles')
  while IFS= read -r l || [ -n "$l" ]; do
    BLOCK+=("$l")
  done < "$TILES_CACHE_DIR/block.txt"
  BLOCK+=('```')
fi

N=0
FIRST=1
draw() {
  R=$(tput lines)
  fmt=""
  args=()
  add() {
    fmt="${fmt}\033[${1};1H%s\033[K"
    args+=("$2")
  }
  i=1
  while [ $i -le 6 ]; do
    add $i "  line $i"
    i=$((i+1))
  done
  add 7 ""
  add 8 "  Here is the chart."
  r=9
  j=0
  while [ $j -lt $N ]; do
    add $r "  ${BLOCK[$j]}"
    r=$((r+1))
    j=$((j+1))
  done
  while [ $r -lt $((R-4)) ]; do
    add $r ""
    r=$((r+1))
  done
  add $((R-4)) ""
  add $((R-3)) "  ┃"
  add $((R-2)) "  ┃ > input box (${R} rows)"
  add $((R-1)) "  ┃"
  add $R "  ╹▀▀▀▀▀▀▀"
  if [ $FIRST = 1 ]; then
    printf '\033[?1049h'
    FIRST=0
  fi
  # ONE printf for the frame
  printf "$fmt" "${args[@]}"
  printf '\033[%d;7H' $((R-2))
}

trap 'draw' WINCH
draw
echo 0 > "$TILES_CACHE_DIR/typed-rows"
while [ $N -lt ${#BLOCK[@]} ]; do
  sleep 0.15
  N=$((N+1))
  echo $N > "$TILES_CACHE_DIR/typed-rows"
  draw
done
stty -icanon -echo min 1
while :; do
  dd bs=1 count=1 of="$TILES_CACHE_DIR/q.byte" 2>/dev/null
  b=$(od -An -tu1 "$TILES_CACHE_DIR/q.byte" | tr -d ' ')
  if [ "$b" = 113 ]; then
    dd bs=1 count=1 of="$TILES_CACHE_DIR/q.byte" 2>/dev/null
    break
  fi
done
printf '\033[?1049l'
