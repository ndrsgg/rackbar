#!/usr/bin/env bash
# Publishes what build-and-test.sh left in a folder for the tag v<version>:
# the tarball and the package on the release of that tag, and the signed
# pacman repository on the release "repo", which then holds this version only.
#
#   packaging/ci/publish.sh <tag> <folder>
#
# Needs gh with GH_TOKEN and GITHUB_REPOSITORY set, as in GitHub Actions.
set -euo pipefail

tag=$1
dir=$(cd "$2" && pwd)
version=${tag#v}
repo=${GITHUB_REPOSITORY:?}
arch=$(uname -m)
package=rackbar-$version-1-$arch.pkg.tar.zst
tarball=rackbar-$version-$arch-linux.tar.gz

[[ $tag == v* ]] || { echo "not a release tag: $tag" >&2; exit 1; }
for file in "$package" "$package.sig" "$tarball" rackbar.db rackbar.db.sig rackbar.files rackbar.files.sig; do
  [[ -f $dir/$file ]] || { echo "missing $file: was the commit tagged $tag built?" >&2; exit 1; }
done

echo "== release $tag"
gh release create "$tag" -R "$repo" --verify-tag --title "Rackbar $version" --generate-notes \
  "$dir/$tarball" "$dir/$package" "$dir/$package.sig"

echo "== pacman repository"
if ! gh release view repo -R "$repo" >/dev/null 2>&1; then
  gh release create repo -R "$repo" --target "${GITHUB_SHA:?}" --latest=false --title "pacman repository" \
    --notes "The signed pacman repository; see the README for how to add it. Every release replaces these files."
fi
old=$(gh release view repo -R "$repo" --json assets -q '.assets[].name')
# The package first, then the database that points at it, then the packages
# nothing points at any more: a sync in between never finds a dangling entry.
gh release upload repo -R "$repo" --clobber "$dir/$package" "$dir/$package.sig"
gh release upload repo -R "$repo" --clobber \
  "$dir/rackbar.db" "$dir/rackbar.db.sig" "$dir/rackbar.files" "$dir/rackbar.files.sig"
while read -r asset; do
  [[ $asset == *.pkg.tar.zst* && $asset != "$package" && $asset != "$package.sig" ]] || continue
  gh release delete-asset repo "$asset" -R "$repo" --yes
done <<<"$old"
echo "== published $tag"
