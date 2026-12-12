#!/usr/bin/env bash
# The package as a clean machine gets it: a fresh Arch Linux container builds
# the committed HEAD (uncommitted changes are not in it), signs it into a
# pacman repository, installs it from there and runs the smoke test. The
# repository lands in packaging/dist/.
#
#   packaging/test-in-container.sh            # build HEAD and test it
#   packaging/test-in-container.sh <url>      # test a published repository
#
# Uses podman, or docker; CONTAINER_ENGINE picks one. RACKBAR_SMOKE_NETWORK=0
# skips the one request to Hetzner.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
engine=${CONTAINER_ENGINE:-$(command -v podman || command -v docker || true)}
[[ -n $engine ]] || { echo "needs podman or docker" >&2; exit 1; }
image=${RACKBAR_IMAGE:-docker.io/archlinux/archlinux:latest}

# The folder holds this run's repository, nothing from an earlier one.
rm -rf "$root/packaging/dist"
mkdir -p "$root/packaging/dist"
args=(run --rm
  -v "$root:/src:ro"
  -v "$root/packaging/dist:/out"
  -e HOST_UID="$(id -u)" -e HOST_GID="$(id -g)"
  -e RACKBAR_SMOKE_NETWORK="${RACKBAR_SMOKE_NETWORK:-1}")
[[ $# -gt 0 ]] && args+=(-e RACKBAR_REPO="$1")
[[ -n $(git -C "$root" status --porcelain --untracked-files=no) ]] \
  && echo "note: uncommitted code is not part of the package" >&2

exec "$engine" "${args[@]}" "$image" bash /src/packaging/ci/build-and-test.sh
