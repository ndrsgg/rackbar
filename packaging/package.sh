#!/usr/bin/env bash
# Builds the code of the committed HEAD (uncommitted changes are not in it),
# with the packaging recipe as it is in the checkout, into
#   rackbar-<version>-<arch>-linux.tar.gz   the binary, the unit, the widget
#   rackbar-<version>-1-<arch>.pkg.tar.zst  the Arch package made from it
# in packaging/dist/, or $RACKBAR_OUT. Needs cargo, git and, for the package,
# makepkg. Install the result with `sudo pacman -U packaging/dist/rackbar-*.pkg.tar.zst`.
#
# The version is the Cargo version on a commit tagged v<version>, and
# <version>.r<commits>.g<hash> anywhere else, which pacman sorts after it.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
out=${RACKBAR_OUT:-$root/packaging/dist}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
commit=$(git -C "$root" rev-parse --short=7 HEAD)
if git -C "$root" tag --points-at HEAD | grep -qx "v$cargo_version"; then
  version=$cargo_version
else
  version=$cargo_version.r$(git -C "$root" rev-list --count HEAD).g$commit
fi
arch=$(uname -m)
name=rackbar-$version

echo "== building $name from $commit"
mkdir -p "$work/src" "$work/$name" "$out"
# One build per folder, so `pacman -U packaging/dist/rackbar-*.pkg.tar.zst` is unambiguous.
rm -f "$out"/rackbar-*
git -C "$root" archive HEAD | tar -x -C "$work/src"
RACKBAR_GIT_COMMIT=$commit CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$root/target} \
  cargo build --release --locked -p rackbar --manifest-path "$work/src/Cargo.toml"

install -m755 "${CARGO_TARGET_DIR:-$root/target}/release/rackbar" "$work/$name/"
install -m644 "$work/src/packaging/systemd/rackbar.service" "$work/src/LICENSE" "$work/src/README.md" "$work/$name/"
cp -r "$work/src/integrations/dms" "$work/$name/dms"
rm "$work/$name/dms/README.md"
tarball=$name-$arch-linux.tar.gz
tar -C "$work" --owner=0 --group=0 -czf "$out/$tarball" "$name"
echo "== $out/$tarball"

command -v makepkg >/dev/null || { echo "no makepkg: the tarball is all there is"; exit 0; }
# makepkg writes into the folder it runs in; the checkout stays untouched.
mkdir "$work/arch"
cp "$root/packaging/arch/PKGBUILD" "$root/packaging/arch/rackbar.install" "$out/$tarball" "$work/arch/"
sed -i -e "s/^pkgver=.*/pkgver=$version/" \
  -e "s/^sha256sums=.*/sha256sums=('$(sha256sum "$out/$tarball" | cut -d' ' -f1)')/" "$work/arch/PKGBUILD"
(cd "$work/arch" && PKGDEST=$out makepkg --noconfirm --force)
echo "== $out/rackbar-$version-1-$arch.pkg.tar.zst"
