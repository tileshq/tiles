#!/bin/sh
# Tests scripts/package-macos.sh and the package's postinstall offline: two
# tarballs of stub binaries, one per Mac, become one package holding a
# universal tiles in /usr/local/bin, signed ad hoc, with the postinstall
# and setup command; a tampered tarball is refused. The postinstall opens
# Terminal on tiles setup --auto as the person at the screen, and otherwise prints
# the next step and still exits 0. Run: sh scripts/test_package.sh (CI job
# `rust`, macOS only).
set -eu
# An exported CDPATH makes `cd` to a relative folder print its path, which
# would end up in `here` below.
unset CDPATH
here="$(cd "$(dirname "$0")" && pwd)"
[ "$(uname -s)" = Darwin ] || { echo "skip: the package builds on macOS only"; exit 0; }
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tag=v1.2.3
mkdir "$work/dist" "$work/src"
printf '#include <stdio.h>\nint main(void){puts("tiles 1.2.3");return 0;}\n' > "$work/src/tiles.c"
for pair in aarch64-apple-darwin:arm64 x86_64-apple-darwin:x86_64; do
  target="${pair%%:*}"
  name="tiles-$tag-$target"
  mkdir "$work/src/$name"
  cc -arch "${pair##*:}" -o "$work/src/$name/tiles" "$work/src/tiles.c"
  echo "licence text" > "$work/src/$name/LICENSE"
  echo "design licence text" > "$work/src/$name/LICENSE-design"
  tar -czf "$work/dist/$name.tar.gz" -C "$work/src" "$name"
  ( cd "$work/dist" && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256" )
done

sh "$here/package-macos.sh" "$work/dist" "$tag" > "$work/out.txt" 2>&1 || { cat "$work/out.txt"; echo "FAIL: package not built"; exit 1; }
pkg="$work/dist/tiles-$tag-macos.pkg"
[ -f "$pkg" ] || { cat "$work/out.txt"; echo "FAIL: no $pkg"; exit 1; }
( cd "$work/dist" && shasum -a 256 -c "tiles-$tag-macos.pkg.sha256" >/dev/null ) || { echo "FAIL: the package's .sha256 does not match it"; exit 1; }
grep -q "ships unsigned" "$work/out.txt" || { cat "$work/out.txt"; echo "FAIL: no unsigned warning"; exit 1; }

pkgutil --expand-full "$pkg" "$work/expanded"
component="$work/expanded/tiles-component.pkg"
bin="$component/Payload/usr/local/bin/tiles"
[ -x "$bin" ] || { find "$work/expanded"; echo "FAIL: no /usr/local/bin/tiles in the payload"; exit 1; }
archs="$(lipo -archs "$bin")"
case " $archs " in *" arm64 "*) ;; *) echo "FAIL: no arm64 slice: $archs"; exit 1 ;; esac
case " $archs " in *" x86_64 "*) ;; *) echo "FAIL: no x86_64 slice: $archs"; exit 1 ;; esac
codesign --verify --strict "$bin" || { echo "FAIL: the universal binary is not signed"; exit 1; }
codesign -dv "$bin" 2>&1 | grep -q "Signature=adhoc" || { codesign -dv "$bin"; echo "FAIL: not signed ad hoc"; exit 1; }
[ "$("$bin" --version)" = "tiles 1.2.3" ] || { echo "FAIL: the packaged tiles does not run"; exit 1; }
[ -x "$component/Payload/usr/local/share/tiles/tiles-setup.command" ] || { echo "FAIL: no setup command"; exit 1; }
# The first run asks nothing: the payload's setup command, with a stub
# that logs its arguments and any line it reads in place of
# /usr/local/bin/tiles and an answer waiting on its input, runs tiles setup
# --auto, which reads nothing (ADR-185).
printf '#!/bin/sh\necho "$*" >> "%s/first-run.log"\nif read -r line; then echo "read: $line" >> "%s/first-run.log"; fi\n' "$work" "$work" > "$work/stub-tiles"
chmod 755 "$work/stub-tiles"
sed "s#/usr/local/bin/tiles#$work/stub-tiles#g" "$component/Payload/usr/local/share/tiles/tiles-setup.command" > "$work/first-run.command"
echo y | sh "$work/first-run.command" > "$work/first-run.txt" 2>&1 || { cat "$work/first-run.txt"; echo "FAIL: the setup command failed"; exit 1; }
[ "$(cat "$work/first-run.log" 2>/dev/null)" = "setup --auto" ] || { cat "$work/first-run.log" 2>/dev/null; echo "FAIL: the first run does not run tiles setup --auto once, reading nothing"; exit 1; }
[ -f "$component/Payload/usr/local/share/tiles/LICENSE" ] || { echo "FAIL: no LICENSE"; exit 1; }
[ -f "$component/Payload/usr/local/share/tiles/LICENSE-design" ] || { echo "FAIL: no LICENSE-design"; exit 1; }
[ -x "$component/Scripts/postinstall" ] || { echo "FAIL: no postinstall"; exit 1; }
cmp -s "$component/Scripts/postinstall" "$here/macos-pkg/postinstall" || { echo "FAIL: postinstall differs from scripts/macos-pkg"; exit 1; }
grep -q 'hostArchitectures="arm64,x86_64"' "$work/expanded/Distribution" || { cat "$work/expanded/Distribution"; echo "FAIL: not for both Macs"; exit 1; }
grep -q '<conclusion file="conclusion.html"' "$work/expanded/Distribution" || { echo "FAIL: no conclusion page"; exit 1; }
grep -q 'tiles setup' "$work/expanded/Resources/conclusion.html" || { echo "FAIL: the last page does not name tiles setup"; exit 1; }

# The bottle codename read from the real Homebrew is macOS 11 (Big Sur, the
# first release with an arm64 bottle tag) or newer and no older than the oldest
# macOS that Homebrew allows, never a retired release such as catalina (ADR-136).
codename="$(sh "$here/homebrew-bottle-tag.sh" 2> "$work/tag.txt")" || { cat "$work/tag.txt"; echo "FAIL: no bottle codename from Homebrew"; exit 1; }
case "$codename" in
  catalina | mojave | high_sierra | sierra | el_capitan | yosemite | mavericks | "")
    echo "FAIL: the bottle codename \"$codename\" is a retired macOS"; exit 1 ;;
esac
HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 brew ruby -e "require \"macos_version\"; v = MacOSVersion.new(MacOSVersion::SYMBOLS.fetch(:$codename)); oldest = defined?(HOMEBREW_MACOS_OLDEST_ALLOWED) ? HOMEBREW_MACOS_OLDEST_ALLOWED : ENV[\"HOMEBREW_MACOS_OLDEST_ALLOWED\"]; exit(v >= MacOSVersion.new(\"11\") && (oldest.nil? || v >= MacOSVersion.new(oldest.to_s)) ? 0 : 1)" \
  || { echo "FAIL: the bottle codename $codename is older than macOS 11 or Homebrew's oldest allowed macOS"; exit 1; }
echo "bottle codename from Homebrew: $codename"

# Homebrew bottles built on macOS carry each arch's binary in tiles/<version>/bin/tiles
# with no AppleDouble entries, tagged with that codename, and matching .sha256
# files (ADR-136).
sh "$here/bottle-macos.sh" "$work/dist" "$tag" "$codename" > "$work/bottle.txt" 2>&1 || { cat "$work/bottle.txt"; echo "FAIL: bottles not built"; exit 1; }
for pair in "arm64_$codename:arm64" "$codename:x86_64"; do
  bottle_tag="${pair%%:*}"
  arch="${pair##*:}"
  bottle="tiles-${tag#v}.$bottle_tag.bottle.tar.gz"
  [ -f "$work/dist/$bottle" ] || { cat "$work/bottle.txt"; echo "FAIL: no $bottle"; exit 1; }
  ( cd "$work/dist" && shasum -a 256 -c "$bottle.sha256" >/dev/null ) || { echo "FAIL: $bottle.sha256 does not match"; exit 1; }
  ! tar -tzf "$work/dist/$bottle" | grep -q '/\._\|^\._' || { tar -tzf "$work/dist/$bottle"; echo "FAIL: AppleDouble entry in $bottle"; exit 1; }
  mkdir -p "$work/bottle-$bottle_tag"
  tar -xzf "$work/dist/$bottle" -C "$work/bottle-$bottle_tag"
  keg="$work/bottle-$bottle_tag/tiles/${tag#v}"
  [ -x "$keg/bin/tiles" ] || { echo "FAIL: no bin/tiles in $bottle"; exit 1; }
  [ "$(lipo -archs "$keg/bin/tiles")" = "$arch" ] || { echo "FAIL: $bottle holds $(lipo -archs "$keg/bin/tiles"), not $arch"; exit 1; }
  [ -f "$keg/LICENSE" ] && [ -f "$keg/LICENSE-design" ] || { echo "FAIL: missing licences in $bottle"; exit 1; }
done

# On macOS CI only, never on a person's Mac: Homebrew itself pours this Mac's
# bottle from the formula bump-formula.py writes, served from a file:// root_url
# in a throwaway tap, and uninstalls it again (ADR-136). No brew test, which
# needs Command Line Tools.
if [ -n "${GITHUB_ACTIONS:-}" ]; then
  export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_ENV_HINTS=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_INSTALLED_DEPENDENTS_CHECK=1
  brew_prefix="$(brew --prefix)"
  pour_user="$(brew --repository)/Library/Taps/tiles-ci-test"
  pour_tap="$pour_user/homebrew-bottle-pour"
  [ ! -e "$pour_user" ] || { echo "FAIL: $pour_user already exists"; exit 1; }
  trap 'brew uninstall --formula tiles-ci-test/bottle-pour/tiles >/dev/null 2>&1 || true; rm -rf "$pour_user" "$work"' EXIT
  ( cd "$work/dist" && cat tiles-*.tar.gz.sha256 "tiles-$tag-macos.pkg.sha256" > SHA256SUMS )
  ( cd "$here" && shasum -a 256 install.sh ) >> "$work/dist/SHA256SUMS"
  cp "$here/../fixtures/homebrew/tiles.rb" "$work/tiles.rb"
  python3 "$here/bump-formula.py" "$tag" "$work/dist/SHA256SUMS" "$work/tiles.rb" || { echo "FAIL: bump-formula.py did not write the formula"; exit 1; }
  mkdir -p "$pour_tap/Formula"
  sed "s|^\( *root_url \)\".*\"\$|\1\"file://$work/dist\"|" "$work/tiles.rb" > "$pour_tap/Formula/tiles.rb"
  grep -q "root_url \"file://$work/dist\"" "$pour_tap/Formula/tiles.rb" || { cat "$pour_tap/Formula/tiles.rb"; echo "FAIL: root_url not pointed at the local bottles"; exit 1; }
  case "$(uname -m)" in
    arm64) runner_bottle_tag="arm64_$codename" ;;
    *) runner_bottle_tag="$codename" ;;
  esac
  brew install --formula tiles-ci-test/bottle-pour/tiles > "$work/pour.txt" 2>&1 || { cat "$work/pour.txt"; echo "FAIL: brew install did not pour the bottle"; exit 1; }
  poured="$(grep -m 1 "Pouring tiles-*${tag#v}\.$runner_bottle_tag\.bottle" "$work/pour.txt")" || { cat "$work/pour.txt"; echo "FAIL: brew did not pour tiles ${tag#v} $runner_bottle_tag"; exit 1; }
  [ "$("$brew_prefix/bin/tiles" --version)" = "tiles 1.2.3" ] || { echo "FAIL: the poured tiles does not run"; exit 1; }
  echo "Homebrew poured this Mac's bottle: $poured"
  brew uninstall --formula tiles-ci-test/bottle-pour/tiles > "$work/unpour.txt" 2>&1 || { cat "$work/unpour.txt"; echo "FAIL: brew uninstall failed"; exit 1; }
  [ ! -e "$brew_prefix/Cellar/tiles/${tag#v}" ] && [ ! -e "$brew_prefix/bin/tiles" ] || { echo "FAIL: brew uninstall left tiles behind"; exit 1; }
  rm -rf "$pour_user"
  [ ! -e "$pour_user" ] || { echo "FAIL: the throwaway tap is still there"; exit 1; }
  rm "$work/dist/SHA256SUMS"
fi

# A tarball that does not match its hash is refused.
printf 'tampered' >> "$work/dist/tiles-$tag-x86_64-apple-darwin.tar.gz"
rm "$pkg"
if sh "$here/package-macos.sh" "$work/dist" "$tag" > "$work/out2.txt" 2>&1; then
  echo "FAIL: tampered tarball packaged"; exit 1
fi
[ ! -e "$pkg" ] || { echo "FAIL: tampered package written"; exit 1; }
grep -q "does not match its hash" "$work/out2.txt" || { cat "$work/out2.txt"; echo "FAIL: no mismatch message"; exit 1; }
for bad in v1.2 v1.2.3.4 main v1..2; do
  if sh "$here/package-macos.sh" "$work/dist" "$bad" > "$work/out3.txt" 2>&1; then
    echo "FAIL: the tag $bad packaged"; exit 1
  fi
  grep -q "is not a vX.Y.Z tag" "$work/out3.txt" || { cat "$work/out3.txt"; echo "FAIL: $bad: no tag message"; exit 1; }
done

# The postinstall, with stub stat, id and launchctl first on PATH.
mkdir "$work/fakebin"
cat > "$work/fakebin/stat" <<EOF
#!/bin/sh
cat "$work/console"
EOF
cat > "$work/fakebin/id" <<'EOF'
#!/bin/sh
[ "$1" = -u ] && [ "$2" = alice ] && echo 501
EOF
cat > "$work/fakebin/launchctl" <<EOF
#!/bin/sh
echo "\$*" >> "$work/launchctl.log"
[ ! -e "$work/launchctl-fails" ]
EOF
chmod +x "$work/fakebin/"*
postinstall() { # <console user> <target volume> [VAR=value...]
  printf '%s' "$1" > "$work/console"
  target="$2"
  shift 2
  : > "$work/launchctl.log"
  env PATH="$work/fakebin:/usr/bin:/bin" "$@" sh "$here/macos-pkg/postinstall" /tmp/tiles.pkg / "$target" > "$work/post.txt" 2>&1 \
    || { cat "$work/post.txt"; echo "FAIL: postinstall exited non-zero"; exit 1; }
}
postinstall alice /
[ "$(cat "$work/launchctl.log")" = "asuser 501 sudo -u alice open -a Terminal /usr/local/share/tiles/tiles-setup.command" ] \
  || { cat "$work/launchctl.log"; echo "FAIL: Terminal not opened on tiles setup as alice"; exit 1; }
no_terminal() { # <what the case is>
  [ ! -s "$work/launchctl.log" ] || { echo "FAIL: Terminal opened with $1"; exit 1; }
  grep -q "open Terminal and run tiles setup" "$work/post.txt" || { cat "$work/post.txt"; echo "FAIL: no next step with $1"; exit 1; }
}
postinstall root /; no_terminal "root at the screen"
postinstall loginwindow /; no_terminal "no one signed in"
postinstall "" /; no_terminal "no console user"
postinstall alice /Volumes/Other; no_terminal "another volume"
postinstall alice / COMMAND_LINE_INSTALL=1; no_terminal "a command-line install"
: > "$work/launchctl-fails"
postinstall alice /
grep -q "could not open Terminal; open Terminal and run tiles setup" "$work/post.txt" || { cat "$work/post.txt"; echo "FAIL: no next step when Terminal fails"; exit 1; }
echo "package-macos.sh: one universal package, signed ad hoc, a tampered tarball refused; postinstall opens Terminal on tiles setup --auto, which asks nothing, or prints the next step"
