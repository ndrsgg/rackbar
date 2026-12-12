#!/usr/bin/env bash
# Turns the packages in a folder into a signed pacman repository named
# "rackbar": a detached signature per package, and a signed database.
#
#   packaging/ci/repo.sh <folder>
#
# RACKBAR_SIGNING_KEY holds the armored secret key. It must be the key in
# packaging/arch/rackbar.asc, so a release cannot go out under another one.
# Without it, RACKBAR_EPHEMERAL_KEY=1 signs with a key made for this run,
# which is how CI tests the repository before there is a release.
# The public key used ends up in <folder>/rackbar.asc.
set -euo pipefail

root=$(cd "$(dirname "$0")/../.." && pwd)
repo=$(cd "$1" && pwd)
GNUPGHOME=$(mktemp -d)
export GNUPGHOME
trap 'rm -rf "$GNUPGHOME"' EXIT

if [[ -n ${RACKBAR_SIGNING_KEY:-} ]]; then
  gpg --batch --quiet --import <<<"$RACKBAR_SIGNING_KEY"
  key=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')
  expected=$(gpg --batch --with-colons --show-keys "$root/packaging/arch/rackbar.asc" | awk -F: '$1 == "fpr" { print $10; exit }')
  [[ $key == "$expected" ]] || { echo "the signing key $key is not the one in packaging/arch/rackbar.asc ($expected)" >&2; exit 1; }
elif [[ ${RACKBAR_EPHEMERAL_KEY:-} == 1 ]]; then
  gpg --batch --quiet --pinentry-mode loopback --passphrase '' --quick-gen-key 'Rackbar test packages' ed25519 sign 1d
  key=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')
else
  echo "no RACKBAR_SIGNING_KEY, and RACKBAR_EPHEMERAL_KEY=1 is not set" >&2
  exit 1
fi

shopt -s nullglob
packages=("$repo"/*.pkg.tar.zst)
(( ${#packages[@]} )) || { echo "no packages in $repo" >&2; exit 1; }
for package in "${packages[@]}"; do
  gpg --batch --yes --local-user "$key" --detach-sign "$package"
done
repo-add --quiet --sign --key "$key" "$repo/rackbar.db.tar.gz" "${packages[@]}"
gpg --batch --armor --export "$key" >"$repo/rackbar.asc"
echo "== signed repository in $repo with key $key"
