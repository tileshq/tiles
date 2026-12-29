#!/bin/sh
# Makes a release of a nightly you ran: the annotated tag vX.Y.Z at that
# nightly's commit, whose message names it, pushed to origin. Once
# install.sh on main pins the nightly key, the release workflow's gate, on a
# commit that carries it, builds a release only from such a tag, and checks
# again that the nightly is still a published prerelease at the same commit.
#
#   sh scripts/promote-nightly.sh <nightly tag> vX.Y.Z
#
# Run it on the Mac that ran the nightly, from a clone of the repository
# with gh signed in. It refuses unless all of these hold:
#   - install.sh on main, as fetched from the remote, pins a nightly key;
#   - `tiles --version` on your PATH prints exactly that nightly, which is
#     how the tag records that the nightly ran here;
#   - the nightly is a published prerelease;
#   - its SHA256SUMS.sig verifies with the nightly key main's install.sh pins;
#   - its commit is on main;
#   - vX.Y.Z is newer than the nightly and is not a tag already.
# TILES_PROMOTE_DRY_RUN=1 checks all of it and prints the tag it would push.
set -eu
usage="usage: sh scripts/promote-nightly.sh <nightly tag> vX.Y.Z"
nightly="${1:?$usage}"
release="${2:?$usage}"
[ $# -eq 2 ] || { echo "$usage" >&2; exit 64; }
repo="${TILES_RELEASES_REPO:-tileshq/tiles}"
remote="${TILES_PROMOTE_REMOTE:-origin}"

fail() {
  echo "promote-nightly: $*" >&2
  exit 1
}

echo "$nightly" | grep -Eqx 'v[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}-nightly\.[0-9]{8}\.[0-9]{1,9}' ||
  fail "$nightly is not a nightly tag, vX.Y.Z-nightly.<date>.<run>"
echo "$release" | grep -Eqx 'v[0-9]{1,9}\.[0-9]{1,9}\.[0-9]{1,9}' ||
  fail "$release is not vX.Y.Z"

# A nightly sorts below its own X.Y.Z, so vX.Y.Z is newer when its X.Y.Z is
# at least the nightly's.
core="${nightly%%-*}"
newer="$(printf '%s\n%s\n' "${core#v}" "${release#v}" | awk -F. '
  NR == 1 { a = $1; b = $2; c = $3 }
  NR == 2 { print ($1 > a || ($1 == a && ($2 > b || ($2 == b && $3 >= c)))) ? "yes" : "no" }')"
[ "$newer" = yes ] || fail "$release is not newer than $nightly"

ran="$(tiles --version 2>/dev/null || true)"
[ "$ran" = "tiles ${nightly#v}" ] ||
  fail "tiles --version prints \"$ran\", not \"tiles ${nightly#v}\"; run tiles update --channel nightly $nightly and use it first"

state="$(gh release view "$nightly" --repo "$repo" --json isDraft,isPrerelease --jq '"\(.isDraft) \(.isPrerelease)"' 2>/dev/null)" ||
  fail "$nightly is not a release of $repo; a pulled nightly cannot be promoted"
[ "$state" = "false true" ] || fail "$nightly is not a published prerelease"

git fetch --quiet "$remote" "refs/heads/main" "refs/tags/$nightly:refs/tags/$nightly"
main="$(git rev-parse "FETCH_HEAD^{commit}")"
commit="$(git rev-parse "refs/tags/$nightly^{commit}")"
key="$(git show "$main:scripts/install.sh" | sed -n "s/^nightly_signing_key='\(.*\)'\$/\1/p")"
[ -n "$key" ] ||
  fail "install.sh on main pins no nightly key, so no nightly ships to promote; until it pins one, a pushed $release tag releases without one"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
gh release download "$nightly" --repo "$repo" --dir "$work" --pattern SHA256SUMS --pattern SHA256SUMS.sig
printf 'tiles-nightly namespaces="tiles-nightly" %s\n' "$key" > "$work/allowed"
ssh-keygen -Y verify -f "$work/allowed" -I tiles-nightly -n tiles-nightly -s "$work/SHA256SUMS.sig" < "$work/SHA256SUMS" >/dev/null 2>&1 ||
  fail "$nightly's SHA256SUMS is not signed by the Tiles nightly key"

git merge-base --is-ancestor "$commit" "$main" || fail "$nightly's commit $commit is not on main"
if git ls-remote --exit-code --tags "$remote" "refs/tags/$release" >/dev/null 2>&1; then
  fail "$release is a tag already"
fi

message="Promotes $nightly; run here as $ran on $(date -u +%Y-%m-%d)"
if [ "${TILES_PROMOTE_DRY_RUN:-}" = 1 ]; then
  echo "would tag $release at $commit: $message"
  exit 0
fi
git tag -a "$release" "$commit" -m "$message"
git push "$remote" "refs/tags/$release"
echo "pushed $release at $commit; the release workflow builds it from that commit"
