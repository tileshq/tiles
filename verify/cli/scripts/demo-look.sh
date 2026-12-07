#!/bin/sh
# Shows one chart drawn by main and then by this branch's look, in the
# terminal it runs in (kitty or Ghostty): builds both, then plays the same
# scripted session with each, one after the other. Nothing is recorded and
# nothing is installed; everything it makes stays under target/demo-look.
#
#   sh verify/cli/scripts/demo-look.sh pack
#
# This branch is main (HEAD~2), the look (HEAD~1) and this script (HEAD).
# `pack`: main with design pack 1, the look with design pack 2. Pack 1 comes
# from the private design repository at the commit the release workflow
# seals (or TILES_DEMO_PACK1=<file>); pack 2 is sealed from it here with the
# engine's own pack code, and each build checks its pack against the pinned
# SHA-256 (scripts/design-pack.sha256).
set -eu
kind="${1:?usage: demo-look.sh pack}"
case "$kind" in pack) ;; *) echo "usage: demo-look.sh pack" >&2; exit 2 ;; esac
root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
main="$(git -C "$root" rev-parse HEAD~2)"
look="$(git -C "$root" rev-parse HEAD~1)"
work="${TILES_DEMO_DIR:-$root/target/demo-look}"
cargo="${TILES_DEMO_CARGO:-cargo}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$work/target}"
sum() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
pinned() { awk -v n="$2" '$2 == n { print $1 }' "$1/scripts/design-pack.sha256"; }

rm -rf "$work/main" "$work/look" "$work/pack" "$work/seal" "$work/run" "$work/bin"
mkdir -p "$work/main" "$work/look" "$work/pack" "$work/bin"
git -C "$root" archive "$main" | tar -x -C "$work/main"
git -C "$root" archive "$look" | tar -x -C "$work/look"

# Design pack 1, as the release takes it.
pack1="$work/pack/tiles-design-1.pack"
if [ -n "${TILES_DEMO_PACK1:-}" ]; then
  cp "$TILES_DEMO_PACK1" "$pack1"
else
  commit="$(awk '/^ *DESIGN_COMMIT:/ { print $2; exit }' "$work/main/.github/workflows/release.yml")"
  git init -q "$work/pack/design"
  # Over SSH, then HTTPS, with the person's own access; neither asks
  # anything in the terminal.
  repo=tileshq/tiles-design
  GIT_SSH_COMMAND="${GIT_SSH_COMMAND:-ssh} -o BatchMode=yes" \
    git -C "$work/pack/design" fetch -q --depth 1 "git@github.com:$repo.git" "$commit" 2>/dev/null ||
    GIT_TERMINAL_PROMPT=0 git -C "$work/pack/design" fetch -q --depth 1 "https://github.com/$repo.git" "$commit" 2>/dev/null || {
      echo "design pack 1 could not be fetched from $repo at $commit; give its file as TILES_DEMO_PACK1=<file>" >&2
      exit 1
    }
  git -C "$work/pack/design" show FETCH_HEAD:packs/tiles-design-1.pack > "$pack1"
  rm -rf "$work/pack/design"
fi
[ "$(sum "$pack1")" = "$(pinned "$work/main" tiles-design-1.pack)" ] || { echo "design pack 1 does not have main's pinned SHA-256" >&2; exit 1; }

# Design pack 2: pack 1 with Type A's card titles and values (ADR-117),
# sealed by the engine's own code.
mkdir -p "$work/seal/src"
cp "$work/look/rust-toolchain.toml" "$work/seal/"
printf '[package]\nname = "seal"\nversion = "0.0.0"\nedition = "2024"\npublish = false\n\n[workspace]\n' > "$work/seal/Cargo.toml"
src="$work/look/crates/tiles-engine/src"
cat > "$work/seal/src/main.rs" <<RS
//! seal <pack 1> <out dir>: design pack 2 from pack 1.
#![allow(dead_code)]
#[path = "$src/chacha.rs"]
mod chacha;
#[path = "$src/pack.rs"]
mod pack;
#[path = "$src/sha256.rs"]
mod sha256;

/// \`"key": <value>\` with \`value\` in place of the old one.
fn set(text: &str, key: &str, value: &str) -> String {
    let at = format!("\"{key}\": ");
    let from = text.find(&at).expect("key") + at.len();
    let to = from + text[from..].find([',', '\n']).expect("end");
    format!("{}{value}{}", &text[..from], &text[to..])
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let one = std::fs::read(&a[0]).expect("pack 1");
    let text = pack::Pack::from_bytes(&one).expect("open").open(pack::TOKENS).expect("tokens");
    let text = set(&text, "title_weight", "500");
    let text = set(&text, "title_tracking_em", "-0.01");
    let text = set(&text, "value_weight", "500");
    let dir = std::path::Path::new(&a[1]);
    let tokens = dir.join("tokens.json");
    std::fs::write(&tokens, text).expect("write");
    let sealed = pack::seal(2, pack::read(&tokens, None).expect("read"));
    std::fs::remove_file(&tokens).expect("remove");
    std::fs::write(dir.join(sealed.file_name()), sealed.to_bytes()).expect("write");
}
RS
(cd "$work/seal" && CARGO_TARGET_DIR="$CARGO_TARGET_DIR/demo-seal" $cargo run -q --release -- "$pack1" "$work/pack")
pack2="$work/pack/tiles-design-2.pack"
[ "$(sum "$pack2")" = "$(pinned "$work/look" tiles-design-2.pack)" ] || { echo "design pack 2 does not have the look's pinned SHA-256" >&2; exit 1; }

# Both builds, one target folder.
build() {
  (cd "$work/$1" && TILES_DESIGN_PACK="$2" $cargo build --release --locked -p tiles-cli)
  cp "$CARGO_TARGET_DIR/release/tiles" "$work/bin/tiles-$1"
}
build main "$pack1"
build look "$pack2"

# The chart: a four-card dashboard, made-up numbers.
cat > "$work/chart.json" <<'JSON'
{"dashboard": {"title": "Growth, last five weeks"},
 "form": "column", "title": "Signups rose to 310", "subtitle": "signups by week",
 "claim": {"kind": "change", "tone": "good"}, "fields": {"x": "week", "y": "signups"},
 "data": {"rows": [{"week": "W1", "signups": 120}, {"week": "W2", "signups": 180}, {"week": "W3", "signups": 150}, {"week": "W4", "signups": 240}, {"week": "W5", "signups": 310}]},
 "highlight": ["W5"],
 "row": [{"form": "column", "title": "Trials rose to 96", "subtitle": "trials by week",
   "claim": {"kind": "change", "tone": "good"}, "fields": {"x": "week", "y": "trials"},
   "data": {"rows": [{"week": "W1", "trials": 40}, {"week": "W2", "trials": 55}, {"week": "W3", "trials": 48}, {"week": "W4", "trials": 70}, {"week": "W5", "trials": 96}]},
   "highlight": ["W5"]}],
 "rows": [[{"form": "column", "title": "Orders rose to 81", "subtitle": "orders by week",
   "claim": {"kind": "change", "tone": "good"}, "fields": {"x": "week", "y": "orders"},
   "data": {"rows": [{"week": "W1", "orders": 30}, {"week": "W2", "orders": 42}, {"week": "W3", "orders": 55}, {"week": "W4", "orders": 60}, {"week": "W5", "orders": 81}]},
   "highlight": ["W5"]},
  {"form": "column", "title": "Refunds fell to 4", "subtitle": "refunds by week",
   "claim": {"kind": "change", "tone": "good"}, "fields": {"x": "week", "y": "refunds"},
   "data": {"rows": [{"week": "W1", "refunds": 14}, {"week": "W2", "refunds": 11}, {"week": "W3", "refunds": 9}, {"week": "W4", "refunds": 6}, {"week": "W5", "refunds": 4}]},
   "highlight": ["W5"]}]]}
JSON

# One scripted session: a stand-in coding tool, wrapped by `tiles run` as a
# real one is, makes the card and types its block under a short reply.
session() {
  name="$1"; label="$2"; dir="$work/run/$name"
  mkdir -p "$dir/bin" "$dir/home" "$dir/cache" "$dir/config" "$dir/state"
  cat > "$dir/bin/codex" <<SH
#!/bin/sh
[ "\${1:-}" = --version ] && { echo "codex-cli 0.174.0"; exit 0; }
printf '\033[2J\033[H'
printf '  %s\r\n\r\n' "$label"
printf '  > chart our growth over the last five weeks\r\n\r\n'
"$work/bin/tiles-$name" card "$work/chart.json" > "$dir/card.json"
sleep 1
printf '  Here is the dashboard:\r\n'
python3 -I -c 'import json,sys; print("\n".join(l for l in json.load(open(sys.argv[1]))["text"].splitlines() if l.startswith("[tile:")))' "$dir/card.json" |
  while IFS= read -r line; do printf '  %s\r\n' "\$line"; sleep 0.06; done
printf '\r\n  Press Enter to go on. '
read -r _ < /dev/tty
SH
  chmod +x "$dir/bin/codex"
  HOME="$dir/home" PATH="$dir/bin:$PATH" TILES_CACHE_DIR="$dir/cache" TILES_CONFIG_DIR="$dir/config" \
    TILES_STATE_DIR="$dir/state" "$work/bin/tiles-$name" run codex
}
session main "1 of 2: main, design pack 1"
session look "2 of 2: this branch, design pack 2"
printf '\033[2J\033[H'
echo "Done: main ($main) and the look ($look)."
