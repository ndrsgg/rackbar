#!/usr/bin/env bash
# The package as a clean machine gets it: a fresh Arch Linux container
# builds the committed HEAD (uncommitted changes are not in it), installs the
# package and runs the smoke test. The package lands in packaging/dist/.
#
#   packaging/test-in-container.sh                               # build HEAD and test it
#   packaging/test-in-container.sh dist/rackbar-git-….pkg.tar.zst # test a given package
#
# Uses podman, or docker; CONTAINER_ENGINE picks one. RACKBAR_SMOKE_NETWORK=0
# skips the one request to Hetzner.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
engine=${CONTAINER_ENGINE:-$(command -v podman || command -v docker || true)}
[[ -n $engine ]] || { echo "needs podman or docker" >&2; exit 1; }
image=${RACKBAR_IMAGE:-docker.io/archlinux/archlinux:latest}

mkdir -p "$root/packaging/dist"
args=(run --rm
  -v "$root:/src:ro"
  -v "$root/packaging/dist:/out"
  -e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)"
  -e RACKBAR_SMOKE_NETWORK="${RACKBAR_SMOKE_NETWORK:-1}")
if [[ $# -gt 0 ]]; then
  package=$(realpath "$1")
  args+=(-v "$package:/pkg/$(basename "$package"):ro" -e RACKBAR_PACKAGE="/pkg/$(basename "$package")")
fi
[[ -n $(git -C "$root" status --porcelain --untracked-files=no) ]] \
  && echo "note: uncommitted changes are not part of the package" >&2

exec "$engine" "${args[@]}" "$image" bash /src/packaging/ci/build-and-test.sh
