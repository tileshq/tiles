#!/bin/bash
# S1 stand-in: codex-cli 0.163.0
[ "$1" = --version ] && { echo 'codex-cli 0.163.0'; exit 0; }
for id in $(cat "$TILES_CACHE_DIR/ids"); do f="$TILES_CACHE_DIR/cards/$id.json"
  sed "s/\"session\":null/\"session\":\"$TILES_SESSION\"/" "$f" > "$f.new" && mv "$f.new" "$f"; done
printf 'stand-in reply\r\n'; cat "$TILES_CACHE_DIR/block.txt"; printf 'after the block\r\n'
stty -icanon -echo min 1
n=0
: > "$TILES_CACHE_DIR/typed.txt"
while [ $n -lt 3 ]; do
  dd bs=1 count=1 of="$TILES_CACHE_DIR/typed.byte" 2>/dev/null
  cat "$TILES_CACHE_DIR/typed.byte" >> "$TILES_CACHE_DIR/typed.txt"
  c=$(cat "$TILES_CACHE_DIR/typed.byte")
  # detect Return even if command substitution would strip it
  if [ ! -s "$TILES_CACHE_DIR/typed.byte" ]; then
    n=$((n+1)); printf '\r\n[Return %s]\r\n' $n
  else
    b=$(od -An -tu1 "$TILES_CACHE_DIR/typed.byte" | tr -d ' ')
    if [ "$b" = 13 ] || [ "$b" = 10 ]; then
      n=$((n+1)); printf '\r\n[Return %s]\r\n' $n
    else
      cat "$TILES_CACHE_DIR/typed.byte" | cat -v
    fi
  fi
done
