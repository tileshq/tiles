#!/bin/bash
# Tiles update-path proof kit (fm-vps). Usage from the repo root: bash updkit.sh <path 1|2|3|4|5|7> <head sha>
# Every step logs the command, its exit, which -a tiles and tiles --version, before and after. No OpenCode.
P=$1; H=$2; JOB=upd$P; export LIB_SHA=7344fb61bc27b5136d2f7191e019025d49b2aeec
git fetch -q origin $LIB_SHA && git show FETCH_HEAD:grok/lib.sh >/tmp/gk-lib.sh || { echo "NO LIB"; exit 3; }; . /tmp/gk-lib.sh
grep -q "lib commit $LIB_SHA" $O/log.txt || { echo "VOID: lib line missing"; exit 4; }
need git cargo curl brew shasum python3; echo "path $P head $H"
GH=$(command -v gh); [ -n "$GH" ] && { echo "gh at $GH: moved aside for this job"; mv "$GH" "$GH.hidden-by-job"; }; hash -r
command -v gh && { echo "gh still on PATH"; exit 4; }; echo "PROOF no gh: command -v gh failed"
case $H in v*) git fetch -q origin tag $H && git checkout -q --detach $H || exit 1; echo "release mode at $H $(git rev-parse HEAD)"; mkdir -p $G/rel; TILES_BIN_DIR=$G/rel sh scripts/install.sh $H </dev/null; HB=$G/rel/tiles; HB8=$HB;;
 *) co head $H || exit 1; HB=$G/tiles-head; sed -i '' 's/^version = "0.0.0"/version = "0.3.3"/' Cargo.toml; cargo build --release -p tiles-cli >$O/build-head033.txt 2>&1; echo "head as 0.3.3 build exit $?"; cp target/release/tiles $G/tiles-head033; git checkout -q -- Cargo.toml Cargo.lock; HB8=$G/tiles-head033;; esac
$HB --version; $HB8 --version
export PATH="$HOME/.local/bin:/opt/homebrew/bin:$PATH"
fp(){ hash -r; echo "  which -a: $(which -a tiles | tr '\n' ' ')"; for t in $(which -a tiles); do echo "  $t -> $(readlink -f $t) $(shasum -a 256 $t | cut -c1-12) $($t --version 2>&1 | head -1)"; done; echo "  ~/.local/bin: $(ls $HOME/.local/bin 2>/dev/null | grep tiles | tr '\n' ' ')"; echo "  tiles --version: $(tiles --version 2>&1 | head -1)"; }
s(){ echo "### $*"; echo " before:"; fp; "$@" </dev/null; e=$?; echo " exit $e: $*"; echo " after:"; fp; return 0; }
clean(){ brew uninstall --force tileshq/tap/tiles >/dev/null 2>&1; rm -f $HOME/.local/bin/tiles $HOME/.local/bin/tiles-*-old; hash -r; echo "clean: $(which -a tiles 2>/dev/null | wc -l | tr -d ' ') tiles on PATH"; }
brewpin(){ local R f c; brew tap tileshq/tap >/dev/null 2>&1; R=$(brew --repo tileshq/tap); f=$(git -C $R ls-files | grep -m1 'tiles\.rb$'); c=$(git -C $R log --format=%H -G"v$1" -- $f | tail -1); echo "tap formula for $1: $f at ${c:-none}"; [ -n "$c" ] || return 1; git -C $R show $c:$f > $R/$f; HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_FROM_API=1 s brew install tileshq/tap/tiles; git -C $R checkout -q -- $f; }
lag(){ local a b; a=$(shasum -a 256 $HOME/.local/bin/tiles | cut -c1-16); s tiles update | tee $O/lag-update.txt; b=$(shasum -a 256 $HOME/.local/bin/tiles | cut -c1-16)
  [ "$a" = "$b" ] && echo "LAG OK newer copy kept" || echo "LAG FAIL ~/.local/bin/tiles changed"; ls $HOME/.local/bin | grep -q 'tiles-.*-old' && echo "LAG FAIL newer copy moved aside" || echo "LAG OK nothing moved aside"
  grep -q "brew upgrade tileshq/tap/tiles" $O/lag-update.txt && echo "LAG OK update names brew upgrade" || echo "LAG FAIL update does not name brew upgrade"
  s tiles check | tee $O/lag-check.txt; s tiles doctor | tee $O/lag-doctor.txt; for f in check doctor; do grep -q "brew uninstall" $O/lag-$f.txt && echo "LAG FAIL $f says brew uninstall" || echo "LAG OK $f no brew uninstall"; grep -q "brew upgrade tileshq/tap/tiles" $O/lag-$f.txt && echo "LAG OK $f names brew upgrade" || echo "LAG FAIL $f does not name brew upgrade"; done; }
cellar(){ readlink -f "$(brew --prefix)/bin/tiles"; }
tamper(){ D=$(mktemp -d /tmp/tt.XXXX); A=tiles-v0.3.2-aarch64-apple-darwin.tar.gz; U=https://github.com/tileshq/tiles/releases/download/v0.3.2
  for f in $A SHA256SUMS SHA256SUMS.sig; do curl -fsSL -o $D/$f $U/$f || echo "download $f failed"; done
  python3 -c 'import sys;p=sys.argv[1];b=bytearray(open(p,"rb").read());b[len(b)//2]^=1;open(p,"wb").write(b)' $D/$A; echo "flipped one byte of $A"
  s env TILES_ARCHIVE=$D/$A TILES_SUMS=$D/SHA256SUMS sh scripts/install.sh v0.3.2
  s env TILES_ARCHIVE=$D/$A TILES_SUMS=$D/SHA256SUMS $HB update; }
for NC in unset 1; do echo "======== NO_COLOR=$NC"; if [ $NC = unset ]; then unset NO_COLOR; else export NO_COLOR=1; fi; clean
case $P in
1) s sh scripts/install.sh;;
2) s brew install tileshq/tap/tiles; s tiles check;;
3) s sh scripts/install.sh v0.3.1; s sh scripts/install.sh; clean; s sh scripts/install.sh v0.3.1; s cp $HB $HOME/.local/bin/tiles; s tiles update;;
4) s brew install tileshq/tap/tiles; s cp $HB "$(cellar)"; s tiles update; brew info tileshq/tap/tiles | head -2;;
5) s sh scripts/install.sh v0.3.1; s brew install tileshq/tap/tiles; s sh scripts/install.sh; s tiles check
   clean; s sh scripts/install.sh v0.3.1; s brew install tileshq/tap/tiles; s cp $HB $HOME/.local/bin/tiles; s tiles update; s tiles check;;
7) s sh scripts/install.sh v0.3.2; tamper;;
8) case $H in v*) brewpin ${BEHIND:-0.3.2}; s env TILES_BIN_DIR=$HOME/.local/bin sh scripts/install.sh $H;; *) brewpin ${BEHIND:-0.3.2}; mkdir -p $HOME/.local/bin; s cp $HB8 $HOME/.local/bin/tiles;; esac; lag;;
esac; done
clean; [ -n "$GH" ] && mv "$GH.hidden-by-job" "$GH"; echo "ALL DONE"
# END-OF-SCRIPT
