#!/bin/bash
# build.sh <sha>: native arm64 release build of tiles at <sha>; version and arch check. Never signs anything.
set -u
SHA=${1:?sha}; G=${G:?set G to the real home}
O=$G/b64/out/BUILD; W=$G/b64/ws/BUILD; mkdir -p "$O"; rm -rf "$W"
R=$O/results.txt; : > "$R"; say(){ echo "$*" | tee -a "$R"; }
say "job BUILD sha $SHA host $(uname -m) start $(date -u +%FT%TZ)"
git clone -q https://github.com/tileshq/tiles.git "$W" && git -C "$W" fetch -q origin "$SHA" && git -C "$W" checkout -q "$SHA" || { say "VOID: checkout failed"; exit 0; }
cd "$W"; export CARGO_TARGET_DIR=$G/b64/target-build
cargo build --release --locked --bin tiles > "$O/build.log" 2>&1; say "build rc=$? tail: $(tail -n 2 "$O/build.log" | tr '\n' ' ' | cut -c1-200)"
T=$CARGO_TARGET_DIR/release/tiles
say "file: $(file "$T")"
say "lipo: $(lipo -archs "$T" 2>&1)"
say "version: $("$T" --version 2>&1 | head -1)"
say "rosetta: sysctl.proc_translated of this shell = $(sysctl -n sysctl.proc_translated 2>/dev/null || echo n/a)"
say "end $(date -u +%FT%TZ)"
